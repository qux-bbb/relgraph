use super::*;
use gpui_kit::component::input::{InputState, TextareaState};
use relgraph_core::{
    Gender, LifeStatus, NewParentLink, NewParentsPartner, NewRelationship, ParentInput, PartialDate,
    PartnerInput, PartnerStatus, Period, PersonInput, PersonRef, RelationInput, export::clean_title,
};

const SAMPLE_TITLE: &str = "示例 · 张氏一家";
const SAMPLE_EXPORT: &str = include_str!("../../assets/sample.relgraph.json");

fn endpoint_person(
    existing: Option<PersonId>,
    draft: Option<&DraftPersonRaw>,
    label: &str,
) -> Result<PersonRef, String> {
    match (existing, draft) {
        (Some(id), None) => Ok(PersonRef::Existing(id)),
        (None, Some(raw)) => Ok(PersonRef::New(draft_person_input(raw, label)?)),
        (Some(_), Some(_)) => Err(format!("{label}同时指定了已有人物和新人物，请只保留一种")),
        (None, None) => Err(format!("请选择或新建{label}")),
    }
}

fn draft_person_input(raw: &DraftPersonRaw, label: &str) -> Result<PersonInput, String> {
    let name = raw.name.trim();
    if name.is_empty() {
        return Err(format!("请填写{label}姓名，或改选已有人物"));
    }
    let birth = parse_optional_date(&raw.birth, &format!("{label}出生日期"))?;
    let death = parse_optional_date(&raw.death, &format!("{label}去世日期"))?;
    Ok(PersonInput {
        name: name.to_owned(),
        aliases: split_aliases(&raw.aliases),
        gender: raw.gender,
        life_status: raw.life_status,
        birth_date: birth,
        death_date: death,
        notes: raw.notes.trim().to_owned(),
    })
}

fn parse_optional_date(raw: &str, label: &str) -> Result<Option<PartialDate>, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    raw.parse::<PartialDate>()
        .map(Some)
        .map_err(|err| format!("{label}：{err}"))
}

fn split_aliases(raw: &str) -> Vec<String> {
    raw.split([',', '，', '、', ';', '；'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

fn import_stem(path: &std::path::Path) -> String {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("导入的资料库");
    let lower = name.to_lowercase();
    for suffix in [".relgraph.json", ".json"] {
        if lower.ends_with(suffix) && name.len() > suffix.len() {
            return name[..name.len() - suffix.len()].to_owned();
        }
    }
    name.to_owned()
}

// Unit tests live next to the parsing helpers they cover; production helpers
// and form workflows continue below this module.
#[allow(clippy::items_after_test_module)]
#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn optional_dates_accept_partial_iso_forms_and_reject_bad_calendar_dates() {
        assert_eq!(super::parse_optional_date("  ", "出生日期").unwrap(), None);
        assert_eq!(
            super::parse_optional_date("1987", "出生日期")
                .unwrap()
                .unwrap()
                .to_string(),
            "1987"
        );
        assert_eq!(
            super::parse_optional_date("1987-06", "出生日期")
                .unwrap()
                .unwrap()
                .to_string(),
            "1987-06"
        );
        assert_eq!(
            super::parse_optional_date("1987-06-15", "出生日期")
                .unwrap()
                .unwrap()
                .to_string(),
            "1987-06-15"
        );
        let error = super::parse_optional_date("1987-02-30", "出生日期").unwrap_err();
        assert!(error.starts_with("出生日期："), "{error}");
        let error = super::parse_optional_date("昨天", "去世日期").unwrap_err();
        assert!(error.starts_with("去世日期："), "{error}");
    }

    #[test]
    fn aliases_split_on_ascii_and_chinese_separators_without_empty_entries() {
        assert_eq!(
            super::split_aliases(" 三儿, 阿丰，丰哥、小张; 老张；  "),
            vec!["三儿", "阿丰", "丰哥", "小张", "老张"]
        );
        assert!(super::split_aliases(" , ，、; ").is_empty());
    }

    #[test]
    fn import_stem_removes_only_known_backup_suffixes() {
        assert_eq!(
            super::import_stem(Path::new("C:/backup/张家.relgraph.json")),
            "张家"
        );
        assert_eq!(super::import_stem(Path::new("C:/backup/张家.json")), "张家");
        assert_eq!(super::import_stem(Path::new("C:/backup/张家")), "张家");
        assert_eq!(super::import_stem(Path::new("C:/backup/.json")), ".json");
    }

    #[test]
    fn avatar_palette_is_deterministic_and_never_out_of_range() {
        for _ in 0..64 {
            let id = relgraph_core::PersonId::new();
            assert_eq!(crate::theme::avatar_palette(id), crate::theme::avatar_palette(id));
        }
    }
}

impl PersonForm {
    pub(super) fn read_raw(&self, cx: &App) -> PersonRaw {
        PersonRaw {
            name: self.name.read(cx).value().to_string(),
            aliases: self.aliases.read(cx).value().to_string(),
            gender: self.gender,
            life_status: self.life_status,
            birth: self.birth.read(cx).value().to_string(),
            death: self.death.read(cx).value().to_string(),
            notes: self.notes.read(cx).value().to_string(),
        }
    }
}

impl DraftPersonForm {
    pub(super) fn new(window: &mut Window, cx: &mut Context<RelGraphApp>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("新人物姓名（必填）"));
        let aliases = cx.new(|cx| InputState::new(window, cx).placeholder("别名，多个用逗号分隔（可选）"));
        let birth =
            cx.new(|cx| InputState::new(window, cx).placeholder("出生日期，如 1965 或 1965-06（可选）"));
        let death = cx.new(|cx| InputState::new(window, cx).placeholder("去世日期，如 2020-03（可选）"));
        let notes = cx.new(|cx| InputState::new(window, cx).placeholder("备注（可选）"));
        Self {
            name,
            aliases,
            gender: Gender::Unknown,
            life_status: LifeStatus::Unknown,
            birth,
            death,
            notes,
            optional_open: false,
        }
    }

    pub(super) fn read_raw(&self, cx: &App) -> DraftPersonRaw {
        DraftPersonRaw {
            name: self.name.read(cx).value().to_string(),
            aliases: self.aliases.read(cx).value().to_string(),
            gender: self.gender,
            life_status: self.life_status,
            birth: self.birth.read(cx).value().to_string(),
            death: self.death.read(cx).value().to_string(),
            notes: self.notes.read(cx).value().to_string(),
        }
    }
}

impl ParentForm {
    pub(super) fn read_raw(&self, cx: &App) -> ParentRaw {
        ParentRaw {
            parent: self.parent,
            second_parent: self.second_parent,
            child: self.child,
            new_parent: self.new_parent.as_ref().map(|draft| draft.read_raw(cx)),
            new_second_parent: self.new_second_parent.as_ref().map(|draft| draft.read_raw(cx)),
            new_child: self.new_child.as_ref().map(|draft| draft.read_raw(cx)),
            nature: self.nature,
            note: self.note.read(cx).value().to_string(),
            add_partner: self.add_partner,
        }
    }
}

impl PartnerForm {
    pub(super) fn read_raw(&self, cx: &App) -> PartnerRaw {
        PartnerRaw {
            a: self.a,
            b: self.b,
            new_a: self.new_a.as_ref().map(|draft| draft.read_raw(cx)),
            new_b: self.new_b.as_ref().map(|draft| draft.read_raw(cx)),
            nature: self.nature,
            status: self.status,
            start: self.start.read(cx).value().to_string(),
            end: self.end.read(cx).value().to_string(),
            note: self.note.read(cx).value().to_string(),
        }
    }
}

impl RelationForm {
    pub(super) fn read_raw(&self, cx: &App) -> RelationRaw {
        RelationRaw {
            from: self.from,
            to: self.to,
            new_from: self.new_from.as_ref().map(|draft| draft.read_raw(cx)),
            new_to: self.new_to.as_ref().map(|draft| draft.read_raw(cx)),
            category: self.category,
            label: self.label.read(cx).value().to_string(),
            direction: self.direction,
            start: self.start.read(cx).value().to_string(),
            end: self.end.read(cx).value().to_string(),
            note: self.note.read(cx).value().to_string(),
        }
    }
}

impl FormState {
    pub(super) fn is_dirty(&self, cx: &App) -> bool {
        match self {
            Self::Person(form) => form.read_raw(cx) != form.initial,
            Self::Parent(form) => form.read_raw(cx) != form.initial,
            Self::Partner(form) => form.read_raw(cx) != form.initial,
            Self::Relation(form) => form.read_raw(cx) != form.initial,
        }
    }

    pub(super) fn is_new(&self) -> bool {
        match self {
            Self::Person(form) => form.edit.is_none(),
            Self::Parent(form) => form.edit.is_none(),
            Self::Partner(form) => form.edit.is_none(),
            Self::Relation(form) => form.edit.is_none(),
        }
    }
}

impl RelGraphApp {
    pub(super) fn request(
        &mut self,
        action: ProtectedAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.guard_form(action, window, cx) {
            return false;
        }
        self.perform_protected(action, window, cx);
        true
    }

    fn guard_form(&mut self, action: ProtectedAction, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(form) = self.form.as_ref() else {
            return true;
        };
        if self.form_submitting {
            self.error_toast("正在保存，请稍候…");
            cx.notify();
            return false;
        }
        if form.is_dirty(cx) {
            self.modal = Some(Modal::ConfirmDiscard { action });
            self.modal_focus.focus(window, cx);
            cx.notify();
            return false;
        }
        self.form = None;
        self.form_error = None;
        true
    }

    fn perform_protected(&mut self, action: ProtectedAction, window: &mut Window, cx: &mut Context<Self>) {
        self.modal = None;
        match action {
            ProtectedAction::SelectPerson(id) => {
                if self.selection != Selection::Person(id) {
                    self.change_selection(Selection::Person(id), true, cx);
                }
            }
            ProtectedAction::SelectPersonInPlace(id) => {
                if self.selection != Selection::Person(id) {
                    self.change_selection(Selection::Person(id), false, cx);
                }
            }
            ProtectedAction::SelectEdge(edge) => {
                if self.selection != Selection::Edge(edge) {
                    self.change_selection(Selection::Edge(edge), false, cx);
                }
            }
            ProtectedAction::ClearSelection => {
                self.change_selection(Selection::None, false, cx);
            }
            ProtectedAction::BeginNewPerson => self.open_person_form(None, window, cx),
            ProtectedAction::BeginEditPerson(id) => self.open_person_form(Some(id), window, cx),
            ProtectedAction::BeginNewRelation => {
                self.modal = Some(Modal::RelationKind {
                    prefer: self.selected_person(),
                });
                self.modal_focus.focus(window, cx);
            }
            ProtectedAction::BeginEditFact(edge) => self.open_fact_form(edge, window, cx),
            ProtectedAction::CancelForm => {}
            ProtectedAction::OpenNewLibrary => self.open_new_library_modal(window, cx),
            ProtectedAction::OpenLibrary => self.pick_and_open_library(cx),
            ProtectedAction::ImportLibrary => self.pick_and_import_library(cx),
            ProtectedAction::OpenSample => self.open_sample(cx),
            ProtectedAction::CloseLibrary => self.close_current_library(cx),
            ProtectedAction::QuitWindow => {
                self.quit_when_idle = true;
                if !self.has_pending_apply() {
                    cx.quit();
                }
            }
        }
        cx.notify();
    }

    pub(super) fn close_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.modal = None;
        self.graph_focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn open_library_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.library.is_none() {
            return;
        }
        self.modal = Some(Modal::Library);
        self.modal_focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn open_new_library_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("资料库名称")
                .default_value("我的家族")
        });
        let title_focus = title.clone();
        self.modal = Some(Modal::NewLibrary {
            title,
            location: crate::settings::default_library_root(),
            error: None,
        });
        title_focus.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    pub(super) fn choose_new_library_location(&mut self, cx: &mut Context<Self>) {
        let current = match &self.modal {
            Some(Modal::NewLibrary { location, .. }) => Some(location.clone()),
            _ => None,
        };
        let Some(current) = current else {
            return;
        };
        self.begin_dialog(cx, move || {
            let mut dialog = rfd::FileDialog::new().set_title("选择 RelGraph 资料库保存位置");
            if current.exists() {
                dialog = dialog.set_directory(&current);
            }
            DialogOutcome::NewLibraryLocation(dialog.pick_folder())
        });
    }

    /// Starts a blocking native dialog on its own thread. The dialog's nested
    /// Windows message loop must never run inside a GPUI entity update: the
    /// foreground ticker would try to borrow the app again and panic.
    pub(super) fn begin_dialog<F>(&mut self, cx: &mut Context<Self>, open: F)
    where
        F: FnOnce() -> DialogOutcome + Send + 'static,
    {
        if self.dialog.is_some() {
            self.info_toast("请先完成当前的文件选择窗口。");
            cx.notify();
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("relgraph-dialog".to_owned())
            .spawn(move || {
                let outcome = open();
                let _ = sender.send(outcome);
            });
        match spawned {
            Ok(_) => self.dialog = Some(DialogState { receiver }),
            Err(err) => self.error_toast(format!("无法打开文件选择窗口：{err}")),
        }
        cx.notify();
    }

    pub(super) fn finish_dialog(&mut self, outcome: DialogOutcome, cx: &mut Context<Self>) {
        match outcome {
            DialogOutcome::NewLibraryLocation(Some(folder)) => {
                if let Some(Modal::NewLibrary { location, error, .. }) = &mut self.modal {
                    *location = folder;
                    *error = None;
                }
            }
            DialogOutcome::OpenLibrary(Some(path)) => self.open_library_path(path, cx),
            DialogOutcome::ImportLibrary(Some(source)) => self.import_backup_from_path(source, cx),
            DialogOutcome::ExportBackup(Some(path)) => self.export_backup_to_path(path, cx),
            _ => {}
        }
        cx.notify();
    }

    pub(super) fn confirm_new_library(&mut self, cx: &mut Context<Self>) {
        if self.has_pending_open() {
            return;
        }
        let data = match &self.modal {
            Some(Modal::NewLibrary { title, location, .. }) => {
                Some((title.read(cx).value().to_string(), location.clone()))
            }
            _ => None,
        };
        let Some((raw_title, location)) = data else {
            return;
        };
        let title_clean = match clean_title(&raw_title) {
            Ok(title) => title,
            Err(err) => {
                if let Some(Modal::NewLibrary { error, .. }) = &mut self.modal {
                    *error = Some(err.to_string());
                }
                cx.notify();
                return;
            }
        };
        let path = crate::settings::library_path_for(&location, &title_clean);
        if path.exists() {
            let message = format!("该位置已有同名资料库：{}。请更换名称或位置。", path.display());
            if let Some(Modal::NewLibrary { error, .. }) = &mut self.modal {
                *error = Some(message);
            }
            cx.notify();
            return;
        }
        let id = self.next_request_id();
        match self.store.send(StoreRequest::Create {
            id,
            path,
            title: title_clean,
        }) {
            Ok(()) => {
                self.pending.insert(id, PendingOp::Open);
            }
            Err(err) => {
                if let Some(Modal::NewLibrary { error, .. }) = &mut self.modal {
                    *error = Some(err.message);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn pick_and_open_library(&mut self, cx: &mut Context<Self>) {
        self.begin_dialog(cx, || {
            DialogOutcome::OpenLibrary(
                rfd::FileDialog::new()
                    .set_title("打开 RelGraph 资料库")
                    .pick_folder(),
            )
        });
    }

    pub(super) fn open_library_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.has_pending_open() {
            return;
        }
        let id = self.next_request_id();
        match self.store.send(StoreRequest::Open { id, path }) {
            Ok(()) => {
                self.pending.insert(id, PendingOp::Open);
            }
            Err(err) => self.error_toast(err.message),
        }
        cx.notify();
    }

    pub(super) fn pick_and_import_library(&mut self, cx: &mut Context<Self>) {
        self.begin_dialog(cx, || {
            DialogOutcome::ImportLibrary(
                rfd::FileDialog::new()
                    .set_title("导入 RelGraph 备份，新建资料库")
                    .add_filter("RelGraph 备份", &["json"])
                    .pick_file(),
            )
        });
    }

    fn import_backup_from_path(&mut self, source: PathBuf, cx: &mut Context<Self>) {
        if self.has_pending_open() {
            return;
        }
        let root = crate::settings::default_library_root();
        let target = crate::settings::unique_library_path(&root, &import_stem(&source));
        let id = self.next_request_id();
        match self.store.send(StoreRequest::ImportNew { id, source, target }) {
            Ok(()) => {
                self.pending.insert(id, PendingOp::Import);
            }
            Err(err) => self.error_toast(err.message),
        }
        cx.notify();
    }

    /// Opens the embedded example library. The first use imports the embedded
    /// export into a normal `.relgraph` folder under `sample_root`, so the
    /// example obeys all validation and persistence rules just like a user
    /// library. Later clicks open that existing copy again.
    pub(super) fn open_sample(&mut self, cx: &mut Context<Self>) {
        if self.has_pending_open() {
            return;
        }
        let target = crate::settings::library_path_for(&self.sample_root, SAMPLE_TITLE);
        if target.exists() {
            self.open_library_path(target, cx);
            return;
        }

        let source =
            std::env::temp_dir().join(format!("relgraph-sample-{}.relgraph.json", uuid::Uuid::now_v7()));
        if let Err(err) = std::fs::write(&source, SAMPLE_EXPORT) {
            self.error_toast(format!("无法准备内置示例：{err}"));
            cx.notify();
            return;
        }
        let id = self.next_request_id();
        match self.store.send(StoreRequest::ImportNew {
            id,
            source: source.clone(),
            target,
        }) {
            Ok(()) => {
                self.pending.insert(id, PendingOp::Sample { source });
            }
            Err(err) => {
                let _ = std::fs::remove_file(&source);
                self.error_toast(err.message);
            }
        }
        cx.notify();
    }

    pub(super) fn export_backup(&mut self, cx: &mut Context<Self>) {
        let Some(loaded) = self.library.as_ref() else {
            return;
        };
        let suggested = relgraph_store::manifest::backup_file_name(&loaded.title);
        self.begin_dialog(cx, move || {
            DialogOutcome::ExportBackup(
                rfd::FileDialog::new()
                    .set_title("导出 RelGraph 备份")
                    .set_file_name(&suggested)
                    .add_filter("RelGraph JSON 备份", &["json"])
                    .save_file(),
            )
        });
    }

    fn export_backup_to_path(&mut self, mut path: PathBuf, cx: &mut Context<Self>) {
        if self.library.is_none() {
            self.error_toast("资料库已关闭，未导出备份。");
            cx.notify();
            return;
        }
        let lower = path.to_string_lossy().to_lowercase();
        if !lower.ends_with(".json") {
            let mut name = path
                .file_name()
                .map(|name| name.to_os_string())
                .unwrap_or_default();
            name.push(".relgraph.json");
            path.set_file_name(name);
        }
        let id = self.next_request_id();
        match self.store.send(StoreRequest::ExportBackup {
            id,
            path: path.clone(),
        }) {
            Ok(()) => {
                self.pending.insert(id, PendingOp::Backup);
            }
            Err(err) => self.error_toast(err.message),
        }
        cx.notify();
    }

    fn close_current_library(&mut self, cx: &mut Context<Self>) {
        let id = self.next_request_id();
        let _ = self.store.send(StoreRequest::Close { id });
        self.pending.insert(id, PendingOp::Close);
        self.library = None;
        self.selection = Selection::None;
        self.filter = GraphFilter::default();
        self.layout_kind = LayoutKind::Family;
        self.positions.clear();
        self.viewport = Viewport::default();
        self.form = None;
        self.form_error = None;
        self.form_submitting = false;
        self.modal = None;
        self.drag = None;
        self.hover = None;
        self.invalidate_layout_tasks();
        self.in_flight_layout = None;
        self.pending_fit = false;
        self.pending_focus = None;
        cx.notify();
    }

    pub(super) fn ask_delete_person(&mut self, id: PersonId, window: &mut Window, cx: &mut Context<Self>) {
        if self.library().and_then(|library| library.person(id)).is_none() {
            return;
        }
        self.modal = Some(Modal::ConfirmDeletePerson { id });
        self.modal_focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn ask_delete_fact(&mut self, edge: EdgeRef, window: &mut Window, cx: &mut Context<Self>) {
        self.modal = Some(Modal::ConfirmDeleteFact { edge });
        self.modal_focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn confirm_delete_person(&mut self, id: PersonId, cx: &mut Context<Self>) {
        self.modal = None;
        self.send_apply(Command::DeletePerson { id }, AfterApply::DeletePerson, cx);
        cx.notify();
    }

    pub(super) fn confirm_delete_fact(&mut self, edge: EdgeRef, cx: &mut Context<Self>) {
        self.modal = None;
        let command = match edge.kind {
            EdgeKind::Parent => Command::DeleteParent { id: edge.id },
            EdgeKind::Partner => Command::DeletePartner { id: edge.id },
            EdgeKind::Relation(_) => Command::DeleteRelation { id: edge.id },
        };
        self.send_apply(command, AfterApply::DeleteFact { edge }, cx);
        cx.notify();
    }

    pub(super) fn confirm_clear_pins(&mut self, cx: &mut Context<Self>) {
        self.modal = None;
        let layout = self.layout_kind;
        self.send_apply(
            Command::ClearLayoutPins { layout },
            AfterApply::ClearPins { fit: true },
            cx,
        );
        cx.notify();
    }

    pub(super) fn confirm_discard(
        &mut self,
        action: ProtectedAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.form = None;
        self.form_error = None;
        self.form_submitting = false;
        self.modal = None;
        let _ = self.request(action, window, cx);
    }

    fn open_person_form(&mut self, edit: Option<PersonId>, window: &mut Window, cx: &mut Context<Self>) {
        let values = if let Some(id) = edit {
            let Some(person) = self.library().and_then(|library| library.person(id)).cloned() else {
                self.error_toast("该人物已不存在");
                return;
            };
            PersonRaw {
                name: person.name,
                aliases: person.aliases.join("，"),
                gender: person.gender,
                life_status: person.life_status,
                birth: person.birth_date.map(|date| date.to_string()).unwrap_or_default(),
                death: person.death_date.map(|date| date.to_string()).unwrap_or_default(),
                notes: person.notes,
            }
        } else {
            PersonRaw {
                name: String::new(),
                aliases: String::new(),
                gender: Gender::Unknown,
                life_status: LifeStatus::Unknown,
                birth: String::new(),
                death: String::new(),
                notes: String::new(),
            }
        };
        let initial = values.clone();
        let name = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("姓名（必填）")
                .default_value(values.name.clone())
        });
        let aliases = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("别名，多个用逗号分隔")
                .default_value(values.aliases.clone())
        });
        let birth = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("例如 1987 或 1987-06（可留空）")
                .default_value(values.birth.clone())
        });
        let death = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("例如 2020-03（可留空）")
                .default_value(values.death.clone())
        });
        let notes = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("可选：职业、生平、居住地或其他想记下的事…")
                .default_value(values.notes.clone())
        });
        let focus_target = name.clone();
        self.form = Some(FormState::Person(PersonForm {
            edit,
            name,
            aliases,
            gender: values.gender,
            life_status: values.life_status,
            birth,
            death,
            notes,
            initial,
        }));
        self.form_error = None;
        self.form_submitting = false;
        self.modal = None;
        self.right_scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
        focus_target.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    fn open_parent_form(
        &mut self,
        edit: Option<FactId>,
        parent: Option<PersonId>,
        child: Option<PersonId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let values = if let Some(id) = edit {
            let Some(fact) = self
                .library()
                .and_then(|library| library.parent_facts.get(&id))
                .cloned()
            else {
                self.error_toast("这条亲子关系已不存在");
                return;
            };
            ParentRaw {
                parent: Some(fact.parent),
                second_parent: None,
                child: Some(fact.child),
                new_parent: None,
                new_second_parent: None,
                new_child: None,
                nature: fact.nature,
                note: fact.note,
                add_partner: false,
            }
        } else {
            ParentRaw {
                parent,
                second_parent: None,
                child,
                new_parent: None,
                new_second_parent: None,
                new_child: None,
                nature: ParentNature::Biological,
                note: String::new(),
                add_partner: false,
            }
        };
        let initial = values.clone();
        let note = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("可选：补充说明")
                .default_value(values.note.clone())
        });
        self.form = Some(FormState::Parent(ParentForm {
            edit,
            parent: values.parent,
            second_parent: values.second_parent,
            child: values.child,
            new_parent: None,
            new_second_parent: None,
            new_child: None,
            nature: values.nature,
            note,
            existing_parent_locked: false,
            add_partner: values.add_partner,
            initial,
        }));
        self.form_error = None;
        self.form_submitting = false;
        self.modal = None;
        self.right_scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
        cx.notify();
    }

    fn open_partner_form(
        &mut self,
        edit: Option<FactId>,
        a: Option<PersonId>,
        b: Option<PersonId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let values = if let Some(id) = edit {
            let Some(fact) = self
                .library()
                .and_then(|library| library.partner_facts.get(&id))
                .cloned()
            else {
                self.error_toast("这条伴侣关系已不存在");
                return;
            };
            PartnerRaw {
                a: Some(fact.a),
                b: Some(fact.b),
                new_a: None,
                new_b: None,
                nature: fact.nature,
                status: fact.status,
                start: fact.period.start.map(|date| date.to_string()).unwrap_or_default(),
                end: fact.period.end.map(|date| date.to_string()).unwrap_or_default(),
                note: fact.note,
            }
        } else {
            PartnerRaw {
                a,
                b,
                new_a: None,
                new_b: None,
                nature: PartnerNature::Marriage,
                status: PartnerStatus::Ongoing,
                start: String::new(),
                end: String::new(),
                note: String::new(),
            }
        };
        let initial = values.clone();
        let start = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("开始于，例如 2010-05（可留空）")
                .default_value(values.start.clone())
        });
        let end = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("结束于（可留空）")
                .default_value(values.end.clone())
        });
        let note = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("可选：补充说明")
                .default_value(values.note.clone())
        });
        self.form = Some(FormState::Partner(PartnerForm {
            edit,
            a: values.a,
            b: values.b,
            new_a: None,
            new_b: None,
            nature: values.nature,
            status: values.status,
            start,
            end,
            note,
            initial,
        }));
        self.form_error = None;
        self.form_submitting = false;
        self.modal = None;
        self.right_scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
        cx.notify();
    }

    fn open_relation_form(
        &mut self,
        edit: Option<FactId>,
        from: Option<PersonId>,
        to: Option<PersonId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let values = if let Some(id) = edit {
            let Some(fact) = self
                .library()
                .and_then(|library| library.relation_facts.get(&id))
                .cloned()
            else {
                self.error_toast("这条人际关系已不存在");
                return;
            };
            RelationRaw {
                from: Some(fact.from),
                to: Some(fact.to),
                new_from: None,
                new_to: None,
                category: fact.category,
                label: fact.label,
                direction: fact.direction,
                start: fact.period.start.map(|date| date.to_string()).unwrap_or_default(),
                end: fact.period.end.map(|date| date.to_string()).unwrap_or_default(),
                note: fact.note,
            }
        } else {
            RelationRaw {
                from,
                to,
                new_from: None,
                new_to: None,
                category: RelationCategory::Social,
                label: String::new(),
                direction: RelationDirection::Symmetric,
                start: String::new(),
                end: String::new(),
                note: String::new(),
            }
        };
        let initial = values.clone();
        let label = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("例如：朋友、同事、导师（必填）")
                .default_value(values.label.clone())
        });
        let start = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("开始于（可留空）")
                .default_value(values.start.clone())
        });
        let end = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("结束于（可留空）")
                .default_value(values.end.clone())
        });
        let note = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("可选：补充说明")
                .default_value(values.note.clone())
        });
        let label_focus = label.clone();
        self.form = Some(FormState::Relation(RelationForm {
            edit,
            from: values.from,
            to: values.to,
            new_from: None,
            new_to: None,
            category: values.category,
            label,
            direction: values.direction,
            start,
            end,
            note,
            initial,
        }));
        self.form_error = None;
        self.form_submitting = false;
        self.modal = None;
        self.right_scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
        label_focus.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    fn open_fact_form(&mut self, edge: EdgeRef, window: &mut Window, cx: &mut Context<Self>) {
        let Some(library) = self.library() else {
            return;
        };
        match edge.kind {
            EdgeKind::Parent => {
                let Some(fact) = library.parent_facts.get(&edge.id).cloned() else {
                    self.error_toast("这条亲子关系已不存在");
                    return;
                };
                self.open_parent_form(Some(edge.id), Some(fact.parent), Some(fact.child), window, cx);
            }
            EdgeKind::Partner => {
                let Some(fact) = library.partner_facts.get(&edge.id).cloned() else {
                    self.error_toast("这条伴侣关系已不存在");
                    return;
                };
                self.open_partner_form(Some(edge.id), Some(fact.a), Some(fact.b), window, cx);
            }
            EdgeKind::Relation(_) => {
                let Some(fact) = library.relation_facts.get(&edge.id).cloned() else {
                    self.error_toast("这条人际关系已不存在");
                    return;
                };
                self.open_relation_form(Some(edge.id), Some(fact.from), Some(fact.to), window, cx);
            }
        }
    }

    pub(super) fn choose_relation_kind(
        &mut self,
        kind: RelationKindChoice,
        prefer: Option<PersonId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.modal = None;
        match kind {
            RelationKindChoice::Parent => self.open_parent_form(None, None, None, window, cx),
            RelationKindChoice::Partner => self.open_partner_form(None, prefer, None, window, cx),
            RelationKindChoice::Relation => self.open_relation_form(None, prefer, None, window, cx),
        }
    }

    pub(super) fn quick_add_parent(&mut self, person: PersonId, window: &mut Window, cx: &mut Context<Self>) {
        self.open_parent_form(None, None, Some(person), window, cx);
        self.activate_draft(PersonField::ParentParent, window, cx);
    }

    pub(super) fn quick_add_child(&mut self, person: PersonId, window: &mut Window, cx: &mut Context<Self>) {
        self.open_parent_form(None, Some(person), None, window, cx);
        self.activate_draft(PersonField::ParentChild, window, cx);
    }

    pub(super) fn complete_second_parent(
        &mut self,
        child: PersonId,
        existing_parent: PersonId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_parent_form(None, Some(existing_parent), Some(child), window, cx);
        if let Some(FormState::Parent(form)) = self.form.as_mut() {
            form.existing_parent_locked = true;
        }
        self.activate_draft(PersonField::ParentSecond, window, cx);
    }

    pub(super) fn quick_add_partner(
        &mut self,
        person: PersonId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_partner_form(None, Some(person), None, window, cx);
        self.activate_draft(PersonField::PartnerB, window, cx);
    }

    pub(super) fn quick_add_relation(
        &mut self,
        person: PersonId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_relation_form(None, Some(person), None, window, cx);
        self.activate_draft(PersonField::RelationTo, window, cx);
    }

    pub(super) fn open_picker(&mut self, field: PersonField, window: &mut Window, cx: &mut Context<Self>) {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("输入姓名或别名筛选…"));
        let subscription = cx.subscribe_in(
            &query,
            window,
            |_this: &mut RelGraphApp, _input, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        );
        self.subscriptions.push(subscription);
        let focus_target = query.clone();
        self.modal = Some(Modal::PickPerson { field, query });
        self.modal_scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
        focus_target.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    /// Switch one endpoint of a new relationship form from "pick existing" to
    /// an inline new-person name. The person is only written when the whole
    /// form is submitted, so cancelling leaves the library untouched.
    pub(super) fn activate_draft(&mut self, field: PersonField, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.form.as_ref().filter(|form| form.is_new()) else {
            if self.form.is_some() {
                self.error_toast("编辑已有关系时不能替换为新人物");
                cx.notify();
            }
            return;
        };
        let existing_name = match (form, field) {
            (FormState::Parent(form), PersonField::ParentParent) => {
                form.new_parent.as_ref().map(|draft| draft.name.clone())
            }
            (FormState::Parent(form), PersonField::ParentSecond) => {
                form.new_second_parent.as_ref().map(|draft| draft.name.clone())
            }
            (FormState::Parent(form), PersonField::ParentChild) => {
                form.new_child.as_ref().map(|draft| draft.name.clone())
            }
            (FormState::Partner(form), PersonField::PartnerA) => {
                form.new_a.as_ref().map(|draft| draft.name.clone())
            }
            (FormState::Partner(form), PersonField::PartnerB) => {
                form.new_b.as_ref().map(|draft| draft.name.clone())
            }
            (FormState::Relation(form), PersonField::RelationFrom) => {
                form.new_from.as_ref().map(|draft| draft.name.clone())
            }
            (FormState::Relation(form), PersonField::RelationTo) => {
                form.new_to.as_ref().map(|draft| draft.name.clone())
            }
            _ => return,
        };
        let name = match existing_name {
            Some(name) => name,
            None => {
                let draft = DraftPersonForm::new(window, cx);
                let name = draft.name.clone();
                let Some(form) = self.form.as_mut() else {
                    return;
                };
                match (form, field) {
                    (FormState::Parent(form), PersonField::ParentParent) => {
                        form.parent = None;
                        form.new_parent = Some(draft);
                        if form.initial.new_parent.is_none() {
                            form.initial.new_parent = Some(DraftPersonRaw::empty());
                        }
                    }
                    (FormState::Parent(form), PersonField::ParentSecond) => {
                        form.second_parent = None;
                        form.new_second_parent = Some(draft);
                        if form.initial.new_second_parent.is_none() {
                            form.initial.new_second_parent = Some(DraftPersonRaw::empty());
                        }
                    }
                    (FormState::Parent(form), PersonField::ParentChild) => {
                        form.child = None;
                        form.new_child = Some(draft);
                        if form.initial.new_child.is_none() {
                            form.initial.new_child = Some(DraftPersonRaw::empty());
                        }
                    }
                    (FormState::Partner(form), PersonField::PartnerA) => {
                        form.a = None;
                        form.new_a = Some(draft);
                        if form.initial.new_a.is_none() {
                            form.initial.new_a = Some(DraftPersonRaw::empty());
                        }
                    }
                    (FormState::Partner(form), PersonField::PartnerB) => {
                        form.b = None;
                        form.new_b = Some(draft);
                        if form.initial.new_b.is_none() {
                            form.initial.new_b = Some(DraftPersonRaw::empty());
                        }
                    }
                    (FormState::Relation(form), PersonField::RelationFrom) => {
                        form.from = None;
                        form.new_from = Some(draft);
                        if form.initial.new_from.is_none() {
                            form.initial.new_from = Some(DraftPersonRaw::empty());
                        }
                    }
                    (FormState::Relation(form), PersonField::RelationTo) => {
                        form.to = None;
                        form.new_to = Some(draft);
                        if form.initial.new_to.is_none() {
                            form.initial.new_to = Some(DraftPersonRaw::empty());
                        }
                    }
                    _ => return,
                }
                name
            }
        };
        self.form_error = None;
        name.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    pub(super) fn draft_for_field_mut(&mut self, field: PersonField) -> Option<&mut DraftPersonForm> {
        let form = self.form.as_mut()?;
        match (form, field) {
            (FormState::Parent(form), PersonField::ParentParent) => form.new_parent.as_mut(),
            (FormState::Parent(form), PersonField::ParentSecond) => form.new_second_parent.as_mut(),
            (FormState::Parent(form), PersonField::ParentChild) => form.new_child.as_mut(),
            (FormState::Partner(form), PersonField::PartnerA) => form.new_a.as_mut(),
            (FormState::Partner(form), PersonField::PartnerB) => form.new_b.as_mut(),
            (FormState::Relation(form), PersonField::RelationFrom) => form.new_from.as_mut(),
            (FormState::Relation(form), PersonField::RelationTo) => form.new_to.as_mut(),
            _ => None,
        }
    }

    pub(super) fn picker_start_new(
        &mut self,
        field: PersonField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.form.as_ref().is_none_or(|form| !form.is_new()) {
            return;
        }
        self.modal = None;
        self.activate_draft(field, window, cx);
    }

    pub(super) fn picker_choose(&mut self, id: PersonId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Modal::PickPerson { field, .. }) = self.modal.take() else {
            return;
        };
        match (&mut self.form, field) {
            (Some(FormState::Parent(form)), PersonField::ParentParent) => {
                form.parent = Some(id);
                form.new_parent = None;
            }
            (Some(FormState::Parent(form)), PersonField::ParentSecond) => {
                form.second_parent = Some(id);
                form.new_second_parent = None;
            }
            (Some(FormState::Parent(form)), PersonField::ParentChild) => {
                form.child = Some(id);
                form.new_child = None;
            }
            (Some(FormState::Partner(form)), PersonField::PartnerA) => {
                form.a = Some(id);
                form.new_a = None;
            }
            (Some(FormState::Partner(form)), PersonField::PartnerB) => {
                form.b = Some(id);
                form.new_b = None;
            }
            (Some(FormState::Relation(form)), PersonField::RelationFrom) => {
                form.from = Some(id);
                form.new_from = None;
            }
            (Some(FormState::Relation(form)), PersonField::RelationTo) => {
                form.to = Some(id);
                form.new_to = None;
            }
            _ => return,
        }
        self.form_error = None;
        self.graph_focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn submit_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form_submitting {
            return;
        }
        let result = match self.form.as_ref() {
            Some(FormState::Person(_)) => self.build_person_command(cx),
            Some(FormState::Parent(_)) => self.build_parent_command(cx),
            Some(FormState::Partner(_)) => self.build_partner_command(cx),
            Some(FormState::Relation(_)) => self.build_relation_command(cx),
            None => return,
        };
        let (command, after) = match result {
            Ok(value) => value,
            Err(message) => {
                self.form_error = Some(message);
                cx.notify();
                return;
            }
        };
        self.form_error = None;
        if self.send_apply(command, AfterApply::FormSave(after), cx) {
            self.form_submitting = true;
        }
        let _ = window;
        cx.notify();
    }

    fn build_person_command(&self, cx: &App) -> Result<(Command, AfterSave), String> {
        let Some(FormState::Person(form)) = self.form.as_ref() else {
            return Err("没有可保存的人物表单".to_owned());
        };
        let raw = form.read_raw(cx);
        if raw.name.trim().is_empty() {
            return Err("姓名不能为空".to_owned());
        }
        let birth = parse_optional_date(&raw.birth, "出生日期")?;
        let death = parse_optional_date(&raw.death, "去世日期")?;
        let input = PersonInput {
            name: raw.name.trim().to_owned(),
            aliases: split_aliases(&raw.aliases),
            gender: raw.gender,
            life_status: raw.life_status,
            birth_date: birth,
            death_date: death,
            notes: raw.notes.trim().to_owned(),
        };
        let (command, after) = match form.edit {
            Some(id) => (
                Command::UpdatePerson { id, input },
                AfterSave::Person { edit: Some(id) },
            ),
            None => (Command::CreatePerson(input), AfterSave::Person { edit: None }),
        };
        Ok((command, after))
    }

    fn build_parent_command(&self, cx: &App) -> Result<(Command, AfterSave), String> {
        let Some(FormState::Parent(form)) = self.form.as_ref() else {
            return Err("没有可保存的亲子关系表单".to_owned());
        };
        let raw = form.read_raw(cx);
        let note = raw.note.trim().to_owned();
        if let Some(id) = form.edit {
            let parent = endpoint_person(raw.parent, raw.new_parent.as_ref(), "父母")?;
            let child = endpoint_person(raw.child, raw.new_child.as_ref(), "子女")?;
            if let (PersonRef::Existing(parent), PersonRef::Existing(child)) = (&parent, &child)
                && parent == child
            {
                return Err("父母和子女不能是同一个人".to_owned());
            }
            if matches!(parent, PersonRef::New(_)) || matches!(child, PersonRef::New(_)) {
                return Err("编辑已有亲子关系时不能替换为新人物".to_owned());
            }
            let (PersonRef::Existing(parent), PersonRef::Existing(child)) = (parent, child) else {
                return Err("请选择已有的父母与子女".to_owned());
            };
            let input = ParentInput {
                parent,
                child,
                nature: raw.nature,
                note,
            };
            return Ok((
                Command::UpdateParent { id, input },
                AfterSave::Fact {
                    edit: Some(EdgeRef {
                        kind: EdgeKind::Parent,
                        id,
                    }),
                },
            ));
        }

        let first = if form.existing_parent_locked {
            if raw.new_parent.is_some() {
                return Err("已记录的父母一不能替换为新人物".to_owned());
            }
            let parent = raw.parent.ok_or_else(|| "缺少已记录的父母一".to_owned())?;
            NewParentLink {
                parent: PersonRef::Existing(parent),
                record_fact: false,
                nature: raw.nature,
                note: String::new(),
            }
        } else {
            NewParentLink {
                parent: endpoint_person(raw.parent, raw.new_parent.as_ref(), "父母一")?,
                record_fact: true,
                nature: raw.nature,
                note: note.clone(),
            }
        };
        let second = if raw.second_parent.is_some() || raw.new_second_parent.is_some() {
            Some(NewParentLink {
                parent: endpoint_person(raw.second_parent, raw.new_second_parent.as_ref(), "父母二")?,
                record_fact: true,
                nature: raw.nature,
                note: note.clone(),
            })
        } else {
            None
        };
        if form.existing_parent_locked && second.is_none() {
            return Err("请填写另一位父母".to_owned());
        }
        let child = endpoint_person(raw.child, raw.new_child.as_ref(), "子女")?;
        let first_existing = match &first.parent {
            PersonRef::Existing(id) => Some(*id),
            PersonRef::New(_) => None,
        };
        let second_existing = second.as_ref().and_then(|link| match &link.parent {
            PersonRef::Existing(id) => Some(*id),
            PersonRef::New(_) => None,
        });
        if let (Some(first), Some(second)) = (first_existing, second_existing)
            && first == second
        {
            return Err("父母一和父母二不能是同一个人".to_owned());
        }
        let child_existing = match &child {
            PersonRef::Existing(id) => Some(*id),
            PersonRef::New(_) => None,
        };
        if child_existing.is_some() && (first_existing == child_existing || second_existing == child_existing)
        {
            return Err("父母和子女不能是同一个人".to_owned());
        }
        if raw.add_partner && second.is_none() {
            return Err("勾选“同时记录为伴侣”时请先添加父母二".to_owned());
        }
        let partner = raw.add_partner.then_some(NewParentsPartner {
            nature: PartnerNature::Marriage,
            status: PartnerStatus::Ongoing,
            period: Period {
                start: None,
                end: None,
            },
            note: String::new(),
        });
        Ok((
            Command::CreateRelationship {
                relationship: NewRelationship::Parents {
                    first: Box::new(first),
                    second: second.map(Box::new),
                    child,
                    partner: partner.map(Box::new),
                },
            },
            AfterSave::ParentGroup {
                child: child_existing,
            },
        ))
    }

    fn build_partner_command(&self, cx: &App) -> Result<(Command, AfterSave), String> {
        let Some(FormState::Partner(form)) = self.form.as_ref() else {
            return Err("没有可保存的伴侣关系表单".to_owned());
        };
        let raw = form.read_raw(cx);
        let a = endpoint_person(raw.a, raw.new_a.as_ref(), "第一位伴侣")?;
        let b = endpoint_person(raw.b, raw.new_b.as_ref(), "第二位伴侣")?;
        if let (PersonRef::Existing(a), PersonRef::Existing(b)) = (&a, &b)
            && a == b
        {
            return Err("伴侣双方不能是同一个人".to_owned());
        }
        let start = parse_optional_date(&raw.start, "开始日期")?;
        let end = parse_optional_date(&raw.end, "结束日期")?;
        if raw.status == PartnerStatus::Ongoing && end.is_some() {
            return Err("填写了结束日期时，请把状态改为“已结束”或“未知”".to_owned());
        }
        let period = Period { start, end };
        let note = raw.note.trim().to_owned();
        if let Some(id) = form.edit {
            if matches!(a, PersonRef::New(_)) || matches!(b, PersonRef::New(_)) {
                return Err("编辑已有伴侣关系时不能替换为新人物".to_owned());
            }
            let (PersonRef::Existing(a), PersonRef::Existing(b)) = (a, b) else {
                return Err("请选择已有的伴侣双方".to_owned());
            };
            let input = PartnerInput {
                a,
                b,
                nature: raw.nature,
                status: raw.status,
                period,
                note,
            };
            return Ok((
                Command::UpdatePartner { id, input },
                AfterSave::Fact {
                    edit: Some(EdgeRef {
                        kind: EdgeKind::Partner,
                        id,
                    }),
                },
            ));
        }
        let has_new = matches!(a, PersonRef::New(_)) || matches!(b, PersonRef::New(_));
        if has_new {
            return Ok((
                Command::CreateRelationship {
                    relationship: NewRelationship::Partner {
                        a,
                        b,
                        nature: raw.nature,
                        status: raw.status,
                        period,
                        note,
                    },
                },
                AfterSave::NewPeopleAndFact,
            ));
        }
        let (PersonRef::Existing(a), PersonRef::Existing(b)) = (a, b) else {
            return Err("请选择已有的伴侣双方".to_owned());
        };
        let input = PartnerInput {
            a,
            b,
            nature: raw.nature,
            status: raw.status,
            period,
            note,
        };
        Ok((Command::CreatePartner(input), AfterSave::Fact { edit: None }))
    }

    fn build_relation_command(&self, cx: &App) -> Result<(Command, AfterSave), String> {
        let Some(FormState::Relation(form)) = self.form.as_ref() else {
            return Err("没有可保存的人际关系表单".to_owned());
        };
        let raw = form.read_raw(cx);
        let from = endpoint_person(raw.from, raw.new_from.as_ref(), "关系起点")?;
        let to = endpoint_person(raw.to, raw.new_to.as_ref(), "关系终点")?;
        if let (PersonRef::Existing(from), PersonRef::Existing(to)) = (&from, &to)
            && from == to
        {
            return Err("关系的两端不能是同一个人".to_owned());
        }
        if raw.label.trim().is_empty() {
            return Err("关系标签不能为空".to_owned());
        }
        let start = parse_optional_date(&raw.start, "开始日期")?;
        let end = parse_optional_date(&raw.end, "结束日期")?;
        let period = Period { start, end };
        let label = raw.label.trim().to_owned();
        let note = raw.note.trim().to_owned();
        if let Some(id) = form.edit {
            if matches!(from, PersonRef::New(_)) || matches!(to, PersonRef::New(_)) {
                return Err("编辑已有关系时不能替换为新人物".to_owned());
            }
            let (PersonRef::Existing(from), PersonRef::Existing(to)) = (from, to) else {
                return Err("请选择已有的关系两端".to_owned());
            };
            let input = RelationInput {
                from,
                to,
                category: raw.category,
                label,
                direction: raw.direction,
                period,
                note,
            };
            return Ok((
                Command::UpdateRelation { id, input },
                AfterSave::Fact {
                    edit: Some(EdgeRef {
                        kind: EdgeKind::Relation(raw.category),
                        id,
                    }),
                },
            ));
        }
        let has_new = matches!(from, PersonRef::New(_)) || matches!(to, PersonRef::New(_));
        if has_new {
            return Ok((
                Command::CreateRelationship {
                    relationship: NewRelationship::Relation {
                        from,
                        to,
                        category: raw.category,
                        label,
                        direction: raw.direction,
                        period,
                        note,
                    },
                },
                AfterSave::NewPeopleAndFact,
            ));
        }
        let (PersonRef::Existing(from), PersonRef::Existing(to)) = (from, to) else {
            return Err("请选择已有的关系两端".to_owned());
        };
        let input = RelationInput {
            from,
            to,
            category: raw.category,
            label,
            direction: raw.direction,
            period,
            note,
        };
        Ok((Command::CreateRelation(input), AfterSave::Fact { edit: None }))
    }
}
