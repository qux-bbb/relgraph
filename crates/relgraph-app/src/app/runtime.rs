use super::*;
use gpui_kit::{
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta, ScrollEvent,
};
use relgraph_core::LayoutInput;

fn edge_exists(library: &Library, edge: EdgeRef) -> bool {
    match edge.kind {
        EdgeKind::Parent => library.parent_facts.contains_key(&edge.id),
        EdgeKind::Partner => library.partner_facts.contains_key(&edge.id),
        EdgeKind::Relation(_) => library.relation_facts.contains_key(&edge.id),
    }
}

fn selection_is_valid(selection: Selection, library: &Library) -> bool {
    match selection {
        Selection::None => true,
        Selection::Person(id) => library.people.contains_key(&id),
        Selection::Edge(edge) => edge_exists(library, edge),
    }
}

fn find_new_edge(old: &Library, new: &Library) -> Option<EdgeRef> {
    for id in new.parent_facts.keys() {
        if !old.parent_facts.contains_key(id) {
            return Some(EdgeRef {
                kind: EdgeKind::Parent,
                id: *id,
            });
        }
    }
    for id in new.partner_facts.keys() {
        if !old.partner_facts.contains_key(id) {
            return Some(EdgeRef {
                kind: EdgeKind::Partner,
                id: *id,
            });
        }
    }
    for (id, fact) in &new.relation_facts {
        if !old.relation_facts.contains_key(id) {
            return Some(EdgeRef {
                kind: EdgeKind::Relation(fact.category),
                id: *id,
            });
        }
    }
    None
}

impl RelGraphApp {
    pub(super) fn on_search_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal.is_some() {
            return;
        }
        let Some(library) = self.library() else {
            return;
        };
        let first = self.search_people(library).into_iter().next();
        if let Some(id) = first {
            let _ = self.request(ProtectedAction::SelectPerson(id), window, cx);
        }
    }

    fn local_point(&self, window_point: gpui_kit::Point<Pixels>) -> WorldPoint {
        WorldPoint::new(
            f64::from(window_point.x.as_f32() - LEFT_PANEL_WIDTH),
            f64::from(window_point.y.as_f32() - TOPBAR_HEIGHT),
        )
    }

    fn inside_graph(&self, local: WorldPoint) -> bool {
        local.x >= 0.0
            && local.y >= 0.0
            && local.x <= self.graph_size.width
            && local.y <= self.graph_size.height
    }

    pub(super) fn graph_center(&self) -> WorldPoint {
        WorldPoint::new(self.graph_size.width * 0.5, self.graph_size.height * 0.5)
    }

    pub(super) fn invalidate_layout_tasks(&mut self) {
        self.layout_generation = self.layout_generation.wrapping_add(1).max(1);
        self.layout_signal.store(self.layout_generation, Ordering::SeqCst);
        self.in_flight_layout = None;
        self.pending_fit = false;
        self.pending_focus = None;
    }

    pub(super) fn schedule_layout(&mut self, fit: bool, focus: Option<FocusAfter>, cx: &mut Context<Self>) {
        let Some(loaded) = self.library.as_ref() else {
            self.positions.clear();
            self.in_flight_layout = None;
            self.pending_fit = false;
            self.pending_focus = None;
            return;
        };
        let projection = loaded.library.project(&self.filter, self.selected_person());
        let pinned = loaded.library.pinned_points(self.layout_kind);
        let input = LayoutInput::from_projection(
            &projection,
            pinned,
            self.positions.clone(),
            relgraph_core::DEFAULT_LAYOUT_SEED,
        );
        let generation = self.layout_generation.wrapping_add(1).max(1);
        self.layout_generation = generation;
        self.layout_signal.store(generation, Ordering::SeqCst);
        self.in_flight_layout = Some(generation);
        self.pending_fit = fit;
        self.pending_focus = focus;

        if input.nodes.is_empty() {
            self.accept_layout_done(LayoutDone {
                generation,
                positions: BTreeMap::new(),
            });
            return;
        }

        let kind = self.layout_kind;
        let sender = self.layout_sender.clone();
        let signal = self.layout_signal.clone();
        let spawn = std::thread::Builder::new()
            .name("relgraph-layout".to_owned())
            .spawn(move || {
                // Coalesce bursts of clicks (for example toggling several
                // filters) into the latest generation.
                std::thread::sleep(Duration::from_millis(40));
                if signal.load(Ordering::SeqCst) != generation {
                    return;
                }
                let positions = relgraph_core::layout::layout(kind, &input);
                let _ = sender.send(LayoutDone {
                    generation,
                    positions,
                });
            });
        if let Err(err) = spawn {
            self.error_toast(format!("无法启动布局线程：{err}"));
            self.in_flight_layout = None;
            self.pending_fit = false;
            self.pending_focus = None;
        }
        let _ = cx;
    }

    pub(super) fn accept_layout_done(&mut self, done: LayoutDone) -> bool {
        if self.in_flight_layout != Some(done.generation) {
            return false;
        }
        self.in_flight_layout = None;
        self.positions = done.positions;
        let fit = std::mem::take(&mut self.pending_fit);
        let focus = self.pending_focus.take();
        if fit {
            self.fit_graph();
        }
        if let Some(focus) = focus {
            self.focus_after(focus);
        }
        true
    }

    pub(super) fn fit_graph(&mut self) {
        let projection = self.projection();
        let bounds = relgraph_core::content_bounds(&projection.nodes, &self.positions);
        self.viewport = Viewport::fit(bounds, self.graph_size, GRAPH_PADDING);
    }

    fn focus_after(&mut self, focus: FocusAfter) {
        match focus {
            FocusAfter::Node(id) => self.center_on_person(id),
            FocusAfter::Edge(edge) => {
                if let Some(anchor) = self
                    .geometry()
                    .find_edge(edge)
                    .map(|geometry| geometry.label_anchor)
                {
                    let scale = self.viewport.scale.clamp(0.86, 1.2);
                    self.viewport = Viewport {
                        scale,
                        offset: self.graph_center() - anchor * scale,
                    };
                } else {
                    self.fit_graph();
                }
            }
        }
    }

    pub(super) fn center_on_person(&mut self, id: PersonId) {
        let Some(point) = self.positions.get(&id).copied() else {
            return;
        };
        let scale = self.viewport.scale.clamp(0.88, 1.2);
        self.viewport = Viewport {
            scale,
            offset: self.graph_center() - point * scale,
        };
    }

    pub(super) fn center_on_selection(&mut self) {
        match self.selection {
            Selection::Person(id) => self.center_on_person(id),
            Selection::Edge(edge) => {
                if let Some(anchor) = self
                    .geometry()
                    .find_edge(edge)
                    .map(|geometry| geometry.label_anchor)
                {
                    let scale = self.viewport.scale.clamp(0.86, 1.2);
                    self.viewport = Viewport {
                        scale,
                        offset: self.graph_center() - anchor * scale,
                    };
                }
            }
            Selection::None => {}
        }
    }

    pub(super) fn zoom_by(&mut self, factor: f64, cx: &mut Context<Self>) {
        if self.viewport.zoom_at(self.graph_center(), factor) {
            cx.notify();
        }
    }

    pub(super) fn change_layout_kind(&mut self, kind: LayoutKind, cx: &mut Context<Self>) {
        if self.layout_kind == kind || self.library.is_none() {
            return;
        }
        self.layout_kind = kind;
        self.schedule_layout(true, None, cx);
        cx.notify();
    }

    pub(super) fn set_filter(&mut self, filter: GraphFilter, cx: &mut Context<Self>) {
        if self.filter == filter {
            return;
        }
        self.filter = filter;
        if self.form.is_none()
            && let Selection::Edge(edge) = self.selection
        {
            let still_visible = self.projection().edges.iter().any(|item| item.edge_ref() == edge);
            if !still_visible {
                self.selection = Selection::None;
            }
        }
        self.schedule_layout(true, None, cx);
        cx.notify();
    }

    pub(super) fn reset_filter(&mut self, cx: &mut Context<Self>) {
        self.set_filter(GraphFilter::default(), cx);
    }

    pub(super) fn relayout_or_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(library) = self.library() else {
            return;
        };
        let has_pins = library.pins.values().any(|pin| pin.layout == self.layout_kind);
        if has_pins {
            self.modal = Some(Modal::ConfirmClearPins);
            self.modal_focus.focus(window, cx);
            cx.notify();
        } else {
            self.schedule_layout(true, None, cx);
            cx.notify();
        }
    }

    pub(super) fn change_selection(&mut self, selection: Selection, center: bool, cx: &mut Context<Self>) {
        if self.selection == selection {
            if center {
                self.center_on_selection();
            }
            return;
        }
        let old_nodes = self.projection().nodes;
        self.selection = selection;
        let new_nodes = self.projection().nodes;
        self.right_scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
        if old_nodes != new_nodes {
            let focus = match selection {
                Selection::Person(id) => Some(FocusAfter::Node(id)),
                Selection::Edge(edge) => Some(FocusAfter::Edge(edge)),
                Selection::None => None,
            };
            self.schedule_layout(false, focus, cx);
        } else if center {
            self.center_on_selection();
        }
        cx.notify();
    }

    pub(super) fn send_apply(&mut self, command: Command, after: AfterApply, cx: &mut Context<Self>) -> bool {
        let id = self.next_request_id();
        match self.store.send(StoreRequest::Apply { id, command }) {
            Ok(()) => {
                self.pending.insert(id, PendingOp::Apply(after));
                true
            }
            Err(err) => {
                self.error_toast(err.message);
                cx.notify();
                false
            }
        }
    }

    fn install_library(&mut self, opened: OpenedLibrary, cx: &mut Context<Self>) {
        let title = opened.title.clone();
        self.settings.remember(&opened.path, &title);
        let mut settings_error = None;
        if self.persist_settings
            && let Err(err) = crate::settings::save_settings(&self.settings)
        {
            settings_error = Some(format!("资料库已打开，但最近列表保存失败：{err}"));
        }
        self.library = Some(LoadedUi {
            title: title.clone(),
            path: opened.path,
            library: opened.library,
        });
        self.selection = Selection::None;
        self.filter = GraphFilter::default();
        self.layout_kind = LayoutKind::Family;
        self.positions.clear();
        self.viewport = Viewport::default();
        self.hover = None;
        self.drag = None;
        self.form = None;
        self.form_error = None;
        self.form_submitting = false;
        self.modal = None;
        self.quit_when_idle = false;
        self.invalidate_layout_tasks();
        if let Some(message) = settings_error {
            self.error_toast(message);
        } else {
            self.info_toast(format!("已打开资料库「{title}」"));
        }
        self.schedule_layout(true, None, cx);
    }

    fn finish_form_save(&mut self, after: AfterSave, old_library: Option<Library>, cx: &mut Context<Self>) {
        self.form = None;
        self.form_error = None;
        self.form_submitting = false;
        self.modal = None;
        let Some(new_library) = self.library().cloned() else {
            return;
        };
        match after {
            AfterSave::Person { edit: Some(id) } => {
                self.selection = Selection::Person(id);
            }
            AfterSave::Person { edit: None } => {
                let new_id = old_library.as_ref().and_then(|old| {
                    new_library
                        .people
                        .keys()
                        .find(|id| !old.people.contains_key(id))
                        .copied()
                });
                if let Some(id) = new_id {
                    self.selection = Selection::Person(id);
                    self.schedule_layout(false, Some(FocusAfter::Node(id)), cx);
                } else {
                    self.error_toast("已保存，但没有找到新建的人物");
                }
            }
            AfterSave::Fact { edit: Some(edge) } => {
                self.selection = Selection::Edge(edge);
                self.schedule_layout(false, Some(FocusAfter::Edge(edge)), cx);
            }
            AfterSave::Fact { edit: None } => {
                let new_edge = old_library
                    .as_ref()
                    .and_then(|old| find_new_edge(old, &new_library));
                if let Some(edge) = new_edge {
                    self.selection = Selection::Edge(edge);
                    self.schedule_layout(false, Some(FocusAfter::Edge(edge)), cx);
                } else {
                    self.error_toast("已保存，但没有找到新建的关系");
                }
            }
            AfterSave::NewPeopleAndFact => {
                let new_people: Vec<PersonId> = new_library
                    .people
                    .keys()
                    .filter(|id| {
                        old_library
                            .as_ref()
                            .is_none_or(|old| !old.people.contains_key(id))
                    })
                    .copied()
                    .collect();
                let new_edge = old_library
                    .as_ref()
                    .and_then(|old| find_new_edge(old, &new_library));
                if let [id] = new_people.as_slice() {
                    let name = new_library
                        .people
                        .get(id)
                        .map(|person| person.name.clone())
                        .unwrap_or_else(|| "新人物".to_owned());
                    self.selection = Selection::Person(*id);
                    self.schedule_layout(false, Some(FocusAfter::Node(*id)), cx);
                    self.info_toast(format!("已新建人物「{name}」并建立关系"));
                } else if let Some(edge) = new_edge {
                    self.selection = Selection::Edge(edge);
                    self.schedule_layout(false, Some(FocusAfter::Edge(edge)), cx);
                    if !new_people.is_empty() {
                        self.info_toast(format!("已新建 {} 位人物并建立关系", new_people.len()));
                    }
                } else {
                    self.error_toast("已保存，但没有找到新建的关系或人物");
                }
            }
            AfterSave::ParentGroup { child } => {
                let target_child = child.or_else(|| {
                    old_library.as_ref().and_then(|old| {
                        new_library
                            .parent_facts
                            .values()
                            .find(|fact| !old.parent_facts.contains_key(&fact.id))
                            .map(|fact| fact.child)
                    })
                });
                if let Some(child) = target_child {
                    self.selection = Selection::Person(child);
                    self.schedule_layout(false, Some(FocusAfter::Node(child)), cx);
                    self.info_toast("已保存父母关系");
                } else {
                    self.error_toast("已保存，但没有找到对应的子女");
                }
            }
        }
    }

    fn handle_apply_success(&mut self, after: AfterApply, new_library: Library, cx: &mut Context<Self>) {
        let old_library = self.library.as_ref().map(|loaded| loaded.library.clone());
        let Some(loaded) = self.library.as_mut() else {
            return;
        };
        loaded.library = new_library;
        match after {
            AfterApply::None | AfterApply::PinSet => {}
            AfterApply::FormSave(after_save) => self.finish_form_save(after_save, old_library, cx),
            AfterApply::DeletePerson => {
                self.form = None;
                self.form_error = None;
                self.form_submitting = false;
                self.modal = None;
                if let Some(library) = self.library()
                    && !selection_is_valid(self.selection, library)
                {
                    self.selection = Selection::None;
                }
                self.schedule_layout(false, None, cx);
                self.info_toast("已删除人物及其关联记录");
            }
            AfterApply::DeleteFact { edge } => {
                self.form = None;
                self.form_error = None;
                self.form_submitting = false;
                self.modal = None;
                if self.selection == Selection::Edge(edge) {
                    self.selection = Selection::None;
                }
                if let Some(library) = self.library()
                    && !selection_is_valid(self.selection, library)
                {
                    self.selection = Selection::None;
                }
                self.schedule_layout(false, None, cx);
                self.info_toast("已删除这条关系记录");
            }
            AfterApply::ClearPins { fit } => {
                self.modal = None;
                self.schedule_layout(fit, None, cx);
                self.info_toast("已清除当前布局的手工位置");
            }
        }
    }

    fn handle_apply_error(&mut self, after: AfterApply, error: WorkerError, cx: &mut Context<Self>) {
        match after {
            AfterApply::FormSave(_) => {
                self.form_submitting = false;
                self.form_error = Some(error.message);
            }
            AfterApply::PinSet => {
                self.error_toast(format!("固定位置保存失败：{}", error.message));
                self.schedule_layout(false, None, cx);
            }
            AfterApply::DeletePerson | AfterApply::DeleteFact { .. } => {
                self.modal = None;
                self.form_submitting = false;
                self.error_toast(format!("删除失败，数据没有改变：{}", error.message));
            }
            AfterApply::ClearPins { .. } => {
                self.modal = None;
                self.error_toast(format!("清除手工位置失败：{}", error.message));
            }
            AfterApply::None => self.error_toast(error.message),
        }
        cx.notify();
    }

    fn handle_store_event(&mut self, event: StoreEvent, cx: &mut Context<Self>) {
        match event {
            StoreEvent::LibraryOpened { id, result } => {
                if let Some(PendingOp::Sample { source }) = self.pending.remove(&id) {
                    // The worker has finished reading the import source before
                    // emitting this event, so the staged file can be removed
                    // whether the import succeeded or failed.
                    let _ = std::fs::remove_file(source);
                }
                match result {
                    Ok(opened) => self.install_library(opened, cx),
                    Err(err) => {
                        self.form_submitting = false;
                        if let Some(Modal::NewLibrary { error, .. }) = &mut self.modal {
                            *error = Some(err.message);
                        } else {
                            self.error_toast(err.message);
                        }
                    }
                }
            }
            StoreEvent::CommandApplied { id, result } => {
                let after = match self.pending.remove(&id) {
                    Some(PendingOp::Apply(after)) => after,
                    _ => AfterApply::None,
                };
                match result {
                    Ok(CommitOutcome { library }) => self.handle_apply_success(after, library, cx),
                    Err(err) => self.handle_apply_error(after, err, cx),
                }
            }
            StoreEvent::BackupExported { id, result } => {
                self.pending.remove(&id);
                match result {
                    Ok(path) => self.info_toast(format!("已导出备份：{}", path.display())),
                    Err(err) => self.error_toast(format!("导出备份失败：{}", err.message)),
                }
            }
            StoreEvent::LibraryClosed { id, result } => {
                self.pending.remove(&id);
                if let Err(err) = result {
                    self.error_toast(format!("关闭资料库时出错：{}", err.message));
                }
            }
        }
    }

    pub(super) fn poll_background(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        if self.poll_dialog(cx) {
            changed = true;
        }
        loop {
            match self.store.try_next() {
                Ok(Some(event)) => {
                    self.handle_store_event(event, cx);
                    changed = true;
                }
                Ok(None) => break,
                Err(err) => {
                    if !self.worker_failed {
                        self.worker_failed = true;
                        self.pending.clear();
                        self.form_submitting = false;
                        self.error_toast(err.message);
                        changed = true;
                    }
                    break;
                }
            }
        }
        while let Ok(done) = self.layout_receiver.try_recv() {
            if self.accept_layout_done(done) {
                changed = true;
            }
        }
        if let Some(toast) = &self.toast
            && toast
                .expires_at
                .is_some_and(|deadline| Instant::now() >= deadline)
        {
            self.toast = None;
            changed = true;
        }
        if self.quit_when_idle && !self.has_pending_apply() {
            cx.quit();
            return;
        }
        if changed {
            cx.notify();
        }
    }

    fn poll_dialog(&mut self, cx: &mut Context<Self>) -> bool {
        let received = self.dialog.as_ref().map(|state| state.receiver.try_recv());
        match received {
            None => false,
            Some(Ok(outcome)) => {
                self.dialog = None;
                self.finish_dialog(outcome, cx);
                true
            }
            Some(Err(std::sync::mpsc::TryRecvError::Empty)) => false,
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.dialog = None;
                self.error_toast("文件选择窗口异常关闭，请重试。");
                true
            }
        }
    }

    pub(super) fn on_window_should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.quit_when_idle {
            return true;
        }
        if let Some(form) = self.form.as_ref()
            && form.is_dirty(cx)
        {
            self.modal = Some(Modal::ConfirmDiscard {
                action: ProtectedAction::QuitWindow,
            });
            self.modal_focus.focus(window, cx);
            cx.notify();
            return false;
        }
        if self.has_pending_apply() {
            self.quit_when_idle = true;
            self.info_toast("正在完成保存，随后关闭…");
            cx.notify();
            return false;
        }
        true
    }

    pub(super) fn on_graph_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left || self.modal.is_some() || self.library.is_none() {
            return;
        }
        let local = self.local_point(event.position);
        if !self.inside_graph(local) {
            return;
        }
        self.graph_focus.focus(window, cx);
        let hit = self.geometry().hit_test(&self.viewport, local, 7.0);
        match hit {
            Some(HitTarget::Node(id)) => {
                if self.selection != Selection::Person(id)
                    && !self.request(ProtectedAction::SelectPersonInPlace(id), window, cx)
                {
                    return;
                }
                if self.selected_person() == Some(id)
                    && let Some(origin) = self.positions.get(&id).copied()
                {
                    self.drag = Some(DragState::Node {
                        person: id,
                        start_local: local,
                        origin,
                        moved: false,
                    });
                    self.hover = Some(HitTarget::Node(id));
                }
            }
            Some(HitTarget::Edge(edge)) => {
                if self.selection != Selection::Edge(edge) {
                    let _ = self.request(ProtectedAction::SelectEdge(edge), window, cx);
                }
                self.drag = None;
            }
            None => {
                self.drag = Some(DragState::Pan {
                    start: local,
                    start_offset: self.viewport.offset,
                    moved: false,
                });
            }
        }
        cx.notify();
    }

    pub(super) fn on_root_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.modal.is_some() {
            return;
        }
        let local = self.local_point(event.position);
        if let Some(drag) = self.drag {
            match drag {
                DragState::Pan {
                    start,
                    start_offset,
                    moved,
                } => {
                    let delta = local - start;
                    let moved = moved || delta.length() > 4.0;
                    self.viewport.offset = start_offset + delta;
                    self.hover = None;
                    self.drag = Some(DragState::Pan {
                        start,
                        start_offset,
                        moved,
                    });
                }
                DragState::Node {
                    person,
                    start_local,
                    origin,
                    moved,
                } => {
                    let delta = local - start_local;
                    let moved = moved || delta.length() > 4.0;
                    self.positions
                        .insert(person, origin + delta * (1.0 / self.viewport.scale.max(1e-9)));
                    self.hover = Some(HitTarget::Node(person));
                    self.drag = Some(DragState::Node {
                        person,
                        start_local,
                        origin,
                        moved,
                    });
                }
            }
            cx.notify();
            return;
        }
        if !self.inside_graph(local) || self.library.is_none() {
            if self.hover.take().is_some() {
                cx.notify();
            }
            return;
        }
        let hit = self.geometry().hit_test(&self.viewport, local, 7.0);
        if hit != self.hover {
            self.hover = hit;
            cx.notify();
        }
    }

    pub(super) fn on_root_mouse_up(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button != MouseButton::Left {
            return;
        }
        let Some(drag) = self.drag.take() else {
            return;
        };
        match drag {
            DragState::Pan { moved: false, .. } => {
                if self.selection != Selection::None {
                    let _ = self.request(ProtectedAction::ClearSelection, window, cx);
                }
            }
            DragState::Pan { moved: true, .. } => {}
            DragState::Node {
                person, moved: true, ..
            } => {
                if let Some(point) = self.positions.get(&person).copied() {
                    self.invalidate_layout_tasks();
                    let sent = self.send_apply(
                        Command::SetPin {
                            layout: self.layout_kind,
                            person,
                            x: point.x,
                            y: point.y,
                        },
                        AfterApply::PinSet,
                        cx,
                    );
                    if !sent {
                        self.schedule_layout(false, None, cx);
                    }
                }
            }
            DragState::Node { moved: false, .. } => {}
        }
        cx.notify();
    }

    pub(super) fn on_graph_scroll(
        &mut self,
        event: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.modal.is_some() || self.library.is_none() {
            return;
        }
        let local = self.local_point(event.position);
        if !self.inside_graph(local) {
            return;
        }
        let delta_y = match event.delta {
            ScrollDelta::Pixels(delta) => f64::from(delta.y.as_f32()),
            ScrollDelta::Lines(delta) => f64::from(delta.y) * 32.0,
        };
        let factor = (delta_y * 0.0015).exp();
        if self.viewport.zoom_at(local, factor) {
            self.hover = None;
            cx.notify();
        }
    }

    fn visible_neighbors(&self, person: PersonId) -> Vec<PersonId> {
        let projection = self.projection();
        let Some(library) = self.library() else {
            return Vec::new();
        };
        let mut neighbors = BTreeSet::new();
        for edge in &projection.edges {
            if edge.from == person {
                neighbors.insert(edge.to);
            } else if edge.to == person {
                neighbors.insert(edge.from);
            }
        }
        let mut neighbors: Vec<PersonId> = neighbors.into_iter().collect();
        neighbors.sort_by(|left, right| {
            let left_name = library
                .people
                .get(left)
                .map(|person| person.name.as_str())
                .unwrap_or("");
            let right_name = library
                .people
                .get(right)
                .map(|person| person.name.as_str())
                .unwrap_or("");
            left_name.cmp(right_name).then_with(|| left.cmp(right))
        });
        neighbors
    }

    fn step_graph_selection(&mut self, step: i32, window: &mut Window, cx: &mut Context<Self>) {
        let action = match self.selection {
            Selection::None => self
                .projection()
                .nodes
                .first()
                .copied()
                .map(ProtectedAction::SelectPerson),
            Selection::Person(id) => {
                let neighbors = self.visible_neighbors(id);
                if neighbors.is_empty() {
                    None
                } else {
                    let current = neighbors.iter().position(|neighbor| *neighbor == id);
                    let length = neighbors.len() as i32;
                    let next = match current {
                        Some(index) => neighbors[(index as i32 + step).rem_euclid(length) as usize],
                        None if step >= 0 => neighbors[0],
                        None => neighbors[neighbors.len() - 1],
                    };
                    (next != id).then_some(ProtectedAction::SelectPerson(next))
                }
            }
            Selection::Edge(edge) => self
                .geometry()
                .find_edge(edge)
                .map(|geometry| geometry.from)
                .or_else(|| self.geometry().find_edge(edge).map(|geometry| geometry.to))
                .map(ProtectedAction::SelectPerson),
        };
        if let Some(action) = action {
            let _ = self.request(action, window, cx);
        }
    }

    pub(super) fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        if self.modal.is_some() {
            if key == "escape" {
                self.close_modal(window, cx);
                window.prevent_default();
                cx.stop_propagation();
                return;
            }
            if key == "enter" {
                let modal_kind = match &self.modal {
                    Some(Modal::PickPerson { .. }) => Some(1),
                    Some(Modal::NewLibrary { .. }) => Some(2),
                    _ => None,
                };
                if modal_kind == Some(1) {
                    let (query, field) = match &self.modal {
                        Some(Modal::PickPerson { query, field }) => {
                            (query.read(cx).value().to_string(), *field)
                        }
                        _ => unreachable!(),
                    };
                    if let Some(library) = self.library() {
                        let query = query.trim().to_lowercase();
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
                        people.sort_by(|left, right| {
                            left.name.cmp(&right.name).then_with(|| left.id.cmp(&right.id))
                        });
                        if let Some(person) = people.first() {
                            let id = person.id;
                            let _ = field;
                            self.picker_choose(id, window, cx);
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    }
                } else if modal_kind == Some(2) {
                    self.confirm_new_library(cx);
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }
            return;
        }

        if key == "escape" {
            if self.form.is_some() {
                let _ = self.request(ProtectedAction::CancelForm, window, cx);
                window.prevent_default();
                cx.stop_propagation();
            } else if self.drag.take().is_some() {
                cx.notify();
            }
            return;
        }

        let control = modifiers.control || modifiers.platform;
        if control && !modifiers.alt {
            let lower = key.to_ascii_lowercase();
            match lower.as_str() {
                "f" => {
                    let focus = self.search_input.clone();
                    focus.update(cx, |input, cx| input.focus(window, cx));
                }
                "n" if modifiers.shift => {
                    if self.library.is_some() {
                        let _ = self.request(ProtectedAction::BeginNewRelation, window, cx);
                    }
                }
                "n" => {
                    if self.library.is_some() {
                        let _ = self.request(ProtectedAction::BeginNewPerson, window, cx);
                    } else {
                        let _ = self.request(ProtectedAction::OpenNewLibrary, window, cx);
                    }
                }
                "o" => {
                    let _ = self.request(ProtectedAction::OpenLibrary, window, cx);
                }
                _ => return,
            }
            window.prevent_default();
            cx.stop_propagation();
            return;
        }

        if !self.graph_focus.is_focused(window) {
            return;
        }
        match key {
            "right" | "down" => {
                self.step_graph_selection(1, window, cx);
                window.prevent_default();
                cx.stop_propagation();
            }
            "left" | "up" => {
                self.step_graph_selection(-1, window, cx);
                window.prevent_default();
                cx.stop_propagation();
            }
            "+" | "=" => {
                self.zoom_by(1.2, cx);
                window.prevent_default();
                cx.stop_propagation();
            }
            "-" | "_" => {
                self.zoom_by(1.0 / 1.2, cx);
                window.prevent_default();
                cx.stop_propagation();
            }
            "0" => {
                self.fit_graph();
                cx.notify();
                window.prevent_default();
                cx.stop_propagation();
            }
            "enter" => {
                let action = match self.selection {
                    Selection::Person(id) => Some(ProtectedAction::BeginEditPerson(id)),
                    Selection::Edge(edge) => Some(ProtectedAction::BeginEditFact(edge)),
                    Selection::None => self
                        .projection()
                        .nodes
                        .first()
                        .copied()
                        .map(ProtectedAction::SelectPerson),
                };
                if let Some(action) = action {
                    let _ = self.request(action, window, cx);
                }
                window.prevent_default();
                cx.stop_propagation();
            }
            _ => {}
        }
    }
}
