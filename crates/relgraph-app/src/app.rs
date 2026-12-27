use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};

use gpui_kit::{
    component::input::{InputEvent, InputState, TextareaState},
    *,
};
use relgraph_core::{
    Command, EdgeKind, EdgeRef, FactId, GraphFilter, GraphGeometry, GraphProjection, HitTarget, LayoutKind,
    Library, ParentNature, PartnerNature, PartnerStatus, PersonId, Point as WorldPoint, RelationCategory,
    RelationDirection, Size2, Viewport,
};
use relgraph_store::{CommitOutcome, OpenedLibrary, StoreClient, StoreEvent, StoreRequest, WorkerError};

use crate::settings::AppSettings;

mod actions;
mod paint;
mod render;
mod runtime;
#[cfg(test)]
mod tests;

pub(super) const TOPBAR_HEIGHT: f32 = 62.0;
pub(super) const STATUSBAR_HEIGHT: f32 = 28.0;
pub(super) const LEFT_PANEL_WIDTH: f32 = 264.0;
pub(super) const RIGHT_PANEL_WIDTH: f32 = 360.0;
pub(super) const GRAPH_PADDING: f64 = 46.0;

pub struct RelGraphApp {
    pub(super) store: StoreClient,
    pub(super) settings: AppSettings,
    pub(super) library: Option<LoadedUi>,
    pub(super) next_request: u64,
    pub(super) pending: HashMap<u64, PendingOp>,
    pub(super) form: Option<FormState>,
    pub(super) form_error: Option<String>,
    pub(super) form_submitting: bool,
    pub(super) dialog: Option<DialogState>,
    pub(super) selection: Selection,
    pub(super) filter: GraphFilter,
    pub(super) layout_kind: LayoutKind,
    pub(super) positions: BTreeMap<PersonId, WorldPoint>,
    pub(super) viewport: Viewport,
    pub(super) graph_size: Size2,
    pub(super) hover: Option<HitTarget>,
    pub(super) drag: Option<DragState>,
    pub(super) modal: Option<Modal>,
    pub(super) search_input: Entity<InputState>,
    pub(super) search_query: String,
    pub(super) people_scroll: ScrollHandle,
    pub(super) right_scroll: ScrollHandle,
    pub(super) modal_scroll: ScrollHandle,
    pub(super) graph_focus: FocusHandle,
    pub(super) modal_focus: FocusHandle,
    pub(super) layout_sender: Sender<LayoutDone>,
    pub(super) layout_receiver: Receiver<LayoutDone>,
    pub(super) layout_generation: u64,
    pub(super) layout_signal: Arc<AtomicU64>,
    pub(super) in_flight_layout: Option<u64>,
    pub(super) pending_fit: bool,
    pub(super) pending_focus: Option<FocusAfter>,
    pub(super) toast: Option<Toast>,
    pub(super) quit_when_idle: bool,
    pub(super) worker_failed: bool,
    pub(super) persist_settings: bool,
    /// Root directory for the built-in sample copy. Production uses the same
    /// Documents\RelGraph root as new libraries; tests can redirect it.
    pub(super) sample_root: PathBuf,
    pub(super) subscriptions: Vec<Subscription>,
}

pub(super) struct LoadedUi {
    pub title: String,
    pub path: PathBuf,
    pub library: Library,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Selection {
    None,
    Person(PersonId),
    Edge(EdgeRef),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FocusAfter {
    Node(PersonId),
    Edge(EdgeRef),
}

pub(super) struct LayoutDone {
    pub generation: u64,
    pub positions: BTreeMap<PersonId, WorldPoint>,
}

pub(super) enum PendingOp {
    Open,
    Import,
    Sample { source: PathBuf },
    Apply(AfterApply),
    Backup,
    Close,
}

/// Result delivered from a native file dialog running on its own thread.
pub(super) enum DialogOutcome {
    NewLibraryLocation(Option<PathBuf>),
    OpenLibrary(Option<PathBuf>),
    ImportLibrary(Option<PathBuf>),
    ExportBackup(Option<PathBuf>),
}

pub(super) struct DialogState {
    pub receiver: Receiver<DialogOutcome>,
}

pub(super) enum AfterApply {
    None,
    FormSave(AfterSave),
    PinSet,
    DeletePerson,
    DeleteFact { edge: EdgeRef },
    ClearPins { fit: bool },
}

pub(super) enum AfterSave {
    Person {
        edit: Option<PersonId>,
    },
    Fact {
        edit: Option<EdgeRef>,
    },
    /// A new relationship whose form also created one or both endpoints.
    NewPeopleAndFact,
    /// A new parent group; after saving, select the child so both parents can
    /// be seen together.
    ParentGroup {
        child: Option<PersonId>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RelationKindChoice {
    Parent,
    Partner,
    Relation,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum DragState {
    Pan {
        start: WorldPoint,
        start_offset: WorldPoint,
        moved: bool,
    },
    Node {
        person: PersonId,
        start_local: WorldPoint,
        origin: WorldPoint,
        moved: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PersonField {
    ParentParent,
    ParentSecond,
    ParentChild,
    PartnerA,
    PartnerB,
    RelationFrom,
    RelationTo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ProtectedAction {
    SelectPerson(PersonId),
    SelectPersonInPlace(PersonId),
    SelectEdge(EdgeRef),
    ClearSelection,
    BeginNewPerson,
    BeginEditPerson(PersonId),
    BeginNewRelation,
    BeginEditFact(EdgeRef),
    CancelForm,
    OpenNewLibrary,
    OpenLibrary,
    ImportLibrary,
    OpenSample,
    CloseLibrary,
    QuitWindow,
}

pub(super) enum Modal {
    Library,
    NewLibrary {
        title: Entity<InputState>,
        location: PathBuf,
        error: Option<String>,
    },
    PickPerson {
        field: PersonField,
        query: Entity<InputState>,
    },
    RelationKind {
        prefer: Option<PersonId>,
    },
    ConfirmDeletePerson {
        id: PersonId,
    },
    ConfirmDeleteFact {
        edge: EdgeRef,
    },
    ConfirmClearPins,
    ConfirmDiscard {
        action: ProtectedAction,
    },
}

pub(super) struct Toast {
    pub message: String,
    pub is_error: bool,
    pub expires_at: Option<Instant>,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct PersonRaw {
    pub name: String,
    pub aliases: String,
    pub gender: relgraph_core::Gender,
    pub life_status: relgraph_core::LifeStatus,
    pub birth: String,
    pub death: String,
    pub notes: String,
}

pub(super) struct PersonForm {
    pub edit: Option<PersonId>,
    pub name: Entity<InputState>,
    pub aliases: Entity<InputState>,
    pub gender: relgraph_core::Gender,
    pub life_status: relgraph_core::LifeStatus,
    pub birth: Entity<InputState>,
    pub death: Entity<InputState>,
    pub notes: Entity<TextareaState>,
    pub initial: PersonRaw,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct DraftPersonRaw {
    pub name: String,
    pub aliases: String,
    pub gender: relgraph_core::Gender,
    pub life_status: relgraph_core::LifeStatus,
    pub birth: String,
    pub death: String,
    pub notes: String,
}

impl DraftPersonRaw {
    pub(super) fn empty() -> Self {
        Self {
            name: String::new(),
            aliases: String::new(),
            gender: relgraph_core::Gender::Unknown,
            life_status: relgraph_core::LifeStatus::Unknown,
            birth: String::new(),
            death: String::new(),
            notes: String::new(),
        }
    }
}

/// The editable draft of a person created together with a relationship.
/// Only the name is mandatory; the optional fields follow the normal person
/// form and are written atomically with the relationship.
pub(super) struct DraftPersonForm {
    pub name: Entity<InputState>,
    pub aliases: Entity<InputState>,
    pub gender: relgraph_core::Gender,
    pub life_status: relgraph_core::LifeStatus,
    pub birth: Entity<InputState>,
    pub death: Entity<InputState>,
    pub notes: Entity<InputState>,
    pub optional_open: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct ParentRaw {
    pub parent: Option<PersonId>,
    pub second_parent: Option<PersonId>,
    pub child: Option<PersonId>,
    pub new_parent: Option<DraftPersonRaw>,
    pub new_second_parent: Option<DraftPersonRaw>,
    pub new_child: Option<DraftPersonRaw>,
    pub nature: ParentNature,
    pub note: String,
    pub add_partner: bool,
}

pub(super) struct ParentForm {
    pub edit: Option<FactId>,
    pub parent: Option<PersonId>,
    pub second_parent: Option<PersonId>,
    pub child: Option<PersonId>,
    pub new_parent: Option<DraftPersonForm>,
    pub new_second_parent: Option<DraftPersonForm>,
    pub new_child: Option<DraftPersonForm>,
    pub nature: ParentNature,
    pub note: Entity<InputState>,
    pub existing_parent_locked: bool,
    pub add_partner: bool,
    pub initial: ParentRaw,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct PartnerRaw {
    pub a: Option<PersonId>,
    pub b: Option<PersonId>,
    pub new_a: Option<DraftPersonRaw>,
    pub new_b: Option<DraftPersonRaw>,
    pub nature: PartnerNature,
    pub status: PartnerStatus,
    pub start: String,
    pub end: String,
    pub note: String,
}

pub(super) struct PartnerForm {
    pub edit: Option<FactId>,
    pub a: Option<PersonId>,
    pub b: Option<PersonId>,
    pub new_a: Option<DraftPersonForm>,
    pub new_b: Option<DraftPersonForm>,
    pub nature: PartnerNature,
    pub status: PartnerStatus,
    pub start: Entity<InputState>,
    pub end: Entity<InputState>,
    pub note: Entity<InputState>,
    pub initial: PartnerRaw,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct RelationRaw {
    pub from: Option<PersonId>,
    pub to: Option<PersonId>,
    pub new_from: Option<DraftPersonRaw>,
    pub new_to: Option<DraftPersonRaw>,
    pub category: RelationCategory,
    pub label: String,
    pub direction: RelationDirection,
    pub start: String,
    pub end: String,
    pub note: String,
}

pub(super) struct RelationForm {
    pub edit: Option<FactId>,
    pub from: Option<PersonId>,
    pub to: Option<PersonId>,
    pub new_from: Option<DraftPersonForm>,
    pub new_to: Option<DraftPersonForm>,
    pub category: RelationCategory,
    pub label: Entity<InputState>,
    pub direction: RelationDirection,
    pub start: Entity<InputState>,
    pub end: Entity<InputState>,
    pub note: Entity<InputState>,
    pub initial: RelationRaw,
}

pub(super) enum FormState {
    Person(PersonForm),
    Parent(ParentForm),
    Partner(PartnerForm),
    Relation(RelationForm),
}

impl RelGraphApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = crate::settings::load_settings();
        Self::new_with_settings(window, cx, settings, true)
    }

    pub(super) fn new_with_settings(
        window: &mut Window,
        cx: &mut Context<Self>,
        settings: AppSettings,
        persist_settings: bool,
    ) -> Self {
        let store = relgraph_store::spawn_surreal_worker();
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("搜索姓名或别名…"));
        let search_subscription = cx.subscribe_in(
            &search_input,
            window,
            |this: &mut RelGraphApp, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.search_query = input.read(cx).value().trim().to_owned();
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.on_search_enter(window, cx),
                _ => {}
            },
        );
        let graph_focus = cx.focus_handle();
        let modal_focus = cx.focus_handle();
        let (layout_sender, layout_receiver) = mpsc::channel();

        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |this, cx| this.on_window_should_close(window, cx))
                .unwrap_or(true)
        });

        let mut app = Self {
            store,
            settings,
            library: None,
            next_request: 1,
            pending: HashMap::new(),
            form: None,
            form_error: None,
            form_submitting: false,
            dialog: None,
            selection: Selection::None,
            filter: GraphFilter::default(),
            layout_kind: LayoutKind::Family,
            positions: BTreeMap::new(),
            viewport: Viewport::default(),
            graph_size: Self::graph_area_size_for_window(window),
            hover: None,
            drag: None,
            modal: None,
            search_input,
            search_query: String::new(),
            people_scroll: ScrollHandle::new(),
            right_scroll: ScrollHandle::new(),
            modal_scroll: ScrollHandle::new(),
            graph_focus,
            modal_focus,
            layout_sender,
            layout_receiver,
            layout_generation: 0,
            layout_signal: Arc::new(AtomicU64::new(0)),
            in_flight_layout: None,
            pending_fit: false,
            pending_focus: None,
            toast: None,
            quit_when_idle: false,
            worker_failed: false,
            persist_settings,
            sample_root: crate::settings::default_library_root(),
            subscriptions: vec![search_subscription],
        };

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(35)).await;
                if this.update(cx, |this, cx| this.poll_background(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        // Registering the handler borrows app mutably for clarity; keep clippy
        // from flagging the initial binding as unused on early-return paths.
        app.pending.reserve(0);
        app
    }

    pub(super) fn next_request_id(&mut self) -> u64 {
        let id = self.next_request;
        self.next_request = self.next_request.wrapping_add(1).max(1);
        id
    }

    pub(super) fn graph_area_size_for_window(window: &Window) -> Size2 {
        let viewport = window.viewport_size();
        Size2 {
            width: (viewport.width.as_f32() - LEFT_PANEL_WIDTH - RIGHT_PANEL_WIDTH).max(1.0) as f64,
            height: (viewport.height.as_f32() - TOPBAR_HEIGHT - STATUSBAR_HEIGHT).max(1.0) as f64,
        }
    }

    pub(super) fn library(&self) -> Option<&Library> {
        self.library.as_ref().map(|library| &library.library)
    }

    pub(super) fn selected_person(&self) -> Option<PersonId> {
        match self.selection {
            Selection::Person(id) => Some(id),
            _ => None,
        }
    }

    pub(super) fn projection(&self) -> GraphProjection {
        self.library()
            .map(|library| library.project(&self.filter, self.selected_person()))
            .unwrap_or_default()
    }

    pub(super) fn geometry(&self) -> GraphGeometry {
        let projection = self.projection();
        GraphGeometry::build_in_layout(&projection, &self.positions, self.layout_kind)
    }

    pub(super) fn has_pending_apply(&self) -> bool {
        self.pending.values().any(|op| matches!(op, PendingOp::Apply(_)))
    }

    pub(super) fn has_pending_open(&self) -> bool {
        self.pending
            .values()
            .any(|op| matches!(op, PendingOp::Open | PendingOp::Import | PendingOp::Sample { .. }))
    }

    pub(super) fn error_toast(&mut self, message: impl Into<String>) {
        self.toast = Some(Toast {
            message: message.into(),
            is_error: true,
            expires_at: None,
        });
    }

    pub(super) fn info_toast(&mut self, message: impl Into<String>) {
        self.toast = Some(Toast {
            message: message.into(),
            is_error: false,
            expires_at: Some(Instant::now() + Duration::from_millis(4500)),
        });
    }

    pub(super) fn search_people(&self, library: &Library) -> Vec<PersonId> {
        let query = self.search_query.trim().to_lowercase();
        let mut people: Vec<_> = library
            .people
            .values()
            .filter(|person| {
                query.is_empty()
                    || person.name.to_lowercase().contains(&query)
                    || person
                        .aliases
                        .iter()
                        .any(|alias| alias.to_lowercase().contains(&query))
            })
            .collect();
        people.sort_by(|left, right| left.name.cmp(&right.name).then_with(|| left.id.cmp(&right.id)));
        people.into_iter().map(|person| person.id).collect()
    }
}
