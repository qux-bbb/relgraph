//! Headless GPUI tests: a real window-backed view, the real SurrealDB worker
//! and real background layouts, driven through the same state transitions the
//! click handlers use. No window is shown on the desktop.

// `DirectResultExt::unwrap` is called on unit-returning `Entity::update_in`
// closures throughout this test; Clippy's unit-argument lint is expected here.
#![allow(clippy::unit_arg)]

use super::{
    AfterApply, DialogOutcome, FormState, LEFT_PANEL_WIDTH, Modal, PartnerNature, PersonField,
    ProtectedAction, RelGraphApp, Selection, TOPBAR_HEIGHT,
};
use crate::settings::AppSettings;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    Entity, Modifiers, MouseButton, ScrollDelta, ScrollEvent, ScrollSource, TestAppContext, TouchPhase,
    VisualTestContext, point, px, size,
};
use relgraph_core::{
    Command, EdgeKind, Gender, GraphFilter, HitTarget, LayoutKind, LifeStatus, ParentInput, ParentNature,
    PersonId, PersonInput, Point as WorldPoint, Viewport,
};
use std::{
    thread,
    time::{Duration, Instant},
};

/// GPUI 0.3's `Entity::update` / `update_in` / `read_with` return their value
/// directly rather than a `Result`. The test keeps the familiar `.unwrap()`
/// style from older examples; inherent `Option::unwrap` still takes priority
/// whenever the closure actually returns an `Option`.
trait DirectResultExt {
    fn unwrap(self) -> Self;
}

impl<T> DirectResultExt for T {
    fn unwrap(self) -> Self {
        self
    }
}

fn draw(view: &Entity<RelGraphApp>, cx: &mut VisualTestContext) {
    let _ = view;
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
}

fn wait_until(
    view: &Entity<RelGraphApp>,
    cx: &mut VisualTestContext,
    timeout: Duration,
    mut ready: impl FnMut(&RelGraphApp) -> bool,
) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        let is_ready = view
            .update(cx, |app, cx| {
                app.poll_background(cx);
                ready(app)
            })
            .unwrap();
        if is_ready {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn wait_layout(view: &Entity<RelGraphApp>, cx: &mut VisualTestContext) -> bool {
    wait_until(view, cx, Duration::from_secs(15), |app| {
        app.in_flight_layout.is_none()
    })
}

fn person_count(app: &RelGraphApp) -> usize {
    app.library().map(|library| library.people.len()).unwrap_or(0)
}

fn create_person(
    view: &Entity<RelGraphApp>,
    cx: &mut VisualTestContext,
    name: &str,
    birth: &str,
) -> PersonId {
    let before = view.read_with(cx, |app, _| person_count(app)).unwrap();
    view.update_in(cx, |app, window, cx| {
        assert!(app.request(ProtectedAction::BeginNewPerson, window, cx));
        let Some(FormState::Person(form)) = app.form.as_mut() else {
            panic!("new-person form was not opened");
        };
        form.name
            .update(cx, |input, cx| input.set_value(name, window, cx));
        form.aliases
            .update(cx, |input, cx| input.set_value("小测，测试君", window, cx));
        form.gender = Gender::Male;
        form.life_status = LifeStatus::Living;
        form.birth
            .update(cx, |input, cx| input.set_value(birth, window, cx));
        form.notes.update(cx, |input, cx| {
            input.set_value("由界面集成测试添加。", window, cx)
        });
        assert!(app.form.as_ref().is_some_and(|form| form.is_dirty(cx)));
        app.submit_form(window, cx);
        assert!(app.form_submitting, "submit should wait for the store thread");
    })
    .unwrap();
    draw(view, cx);
    assert!(
        wait_until(view, cx, Duration::from_secs(30), |app| {
            !app.form_submitting && app.form.is_none() && person_count(app) == before + 1
        }),
        "creating {name} should finish successfully and close the form"
    );
    let id = view
        .read_with(cx, |app, _| app.selected_person())
        .expect("the new person should be selected");
    let matches = view
        .read_with(cx, |app, _| {
            app.library()
                .and_then(|library| library.person(id))
                .is_some_and(|person| {
                    person.name == name
                        && person.aliases == ["小测", "测试君"]
                        && person.birth_date.map(|date| date.to_string()).as_deref() == Some(birth)
                        && person.notes == "由界面集成测试添加。"
                })
        })
        .unwrap();
    assert!(matches, "form fields should persist through the store");
    assert!(
        wait_until(view, cx, Duration::from_secs(15), |app| {
            app.in_flight_layout.is_none()
                && app.positions.contains_key(&id)
                && app.positions.len() == before + 1
        }),
        "layout should place the new person"
    );
    draw(view, cx);
    id
}

#[gpui_kit::test]
fn app_creates_library_edits_relations_pins_filters_and_renders_each_state(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let (view, cx) = cx.add_window_view(|window, cx| {
        RelGraphApp::new_with_settings(window, cx, AppSettings::default(), false)
    });
    cx.simulate_resize(size(px(1440.), px(900.)));
    draw(&view, cx);
    assert!(
        view.read_with(cx, |app, _| app.library.is_none() && app.modal.is_none())
            .unwrap()
    );

    // Welcome -> new-library modal -> created library, exactly as the toolbar
    // button paths do it.
    view.update_in(cx, |app, window, cx| {
        app.open_new_library_modal(window, cx);
        if let Some(Modal::NewLibrary { title, location, .. }) = &mut app.modal {
            *location = temp.path().to_path_buf();
            title.update(cx, |input, cx| input.set_value("测试家族", window, cx));
        } else {
            panic!("new-library modal was not opened");
        }
    })
    .unwrap();
    draw(&view, cx);
    view.update_in(cx, |app, _window, cx| {
        app.confirm_new_library(cx);
        assert!(app.has_pending_open());
    })
    .unwrap();
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            app.library.is_some() && !app.has_pending_open()
        }),
        "new library should open; last toast: {:?}",
        view.read_with(cx, |app, _| app.toast.as_ref().map(|toast| toast.message.clone()))
            .unwrap()
    );
    let (library_dir, title) = view
        .read_with(cx, |app, _| {
            let loaded = app.library.as_ref().unwrap();
            (loaded.path.clone(), loaded.title.clone())
        })
        .unwrap();
    assert_eq!(title, "测试家族");
    assert!(library_dir.join("manifest.json").is_file());
    wait_layout(&view, cx);
    draw(&view, cx);

    // Two people through the real form + worker round trip.
    let alice = create_person(&view, cx, "张测试", "1990-05");
    let bob = create_person(&view, cx, "王测试", "1992-11-03");

    // Relation type chooser modal renders, then is dismissed.
    view.update_in(cx, |app, window, cx| {
        assert!(app.request(ProtectedAction::BeginNewRelation, window, cx));
        assert!(matches!(app.modal, Some(Modal::RelationKind { prefer: Some(id) }) if id == bob));
    })
    .unwrap();
    draw(&view, cx);
    view.update_in(cx, |app, window, cx| app.close_modal(window, cx))
        .unwrap();
    draw(&view, cx);

    // Partner form with the person-picker modal in the middle.
    view.update_in(cx, |app, window, cx| {
        app.quick_add_partner(alice, window, cx);
        assert!(matches!(app.form, Some(FormState::Partner(_))));
        app.open_picker(PersonField::PartnerB, window, cx);
        assert!(matches!(
            app.modal,
            Some(Modal::PickPerson {
                field: PersonField::PartnerB,
                ..
            })
        ));
    })
    .unwrap();
    draw(&view, cx);
    view.update_in(cx, |app, window, cx| {
        app.picker_choose(bob, window, cx);
        let Some(FormState::Partner(form)) = app.form.as_mut() else {
            panic!("partner form should still be open after choosing a person");
        };
        assert_eq!(form.b, Some(bob));
        form.nature = PartnerNature::Partnership;
        form.start
            .update(cx, |input, cx| input.set_value("2021-06", window, cx));
        app.submit_form(window, cx);
        assert!(app.form_submitting);
    })
    .unwrap();
    draw(&view, cx);
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            !app.form_submitting
                && app.form.is_none()
                && app
                    .library()
                    .is_some_and(|library| library.partner_facts.len() == 1)
        }),
        "partner fact should be committed; form error: {:?}",
        view.read_with(cx, |app, _| app.form_error.clone()).unwrap()
    );
    let partner_edge = view.read_with(cx, |app, _| app.selection).unwrap();
    assert!(matches!(partner_edge, Selection::Edge(edge) if edge.kind == EdgeKind::Partner));
    let partner_is_saved = view
        .read_with(cx, |app, _| {
            let library = app.library().unwrap();
            library.partner_facts.values().next().is_some_and(|fact| {
                ((fact.a == alice && fact.b == bob) || (fact.a == bob && fact.b == alice))
                    && fact.nature == PartnerNature::Partnership
                    && fact.period.start.map(|date| date.to_string()).as_deref() == Some("2021-06")
            })
        })
        .unwrap();
    assert!(
        partner_is_saved,
        "canonicalized partner fact should carry form values"
    );
    assert!(wait_layout(&view, cx));
    draw(&view, cx);

    // Third person, then a parent fact through the picker.
    let carol = create_person(&view, cx, "李测试", "1965");
    view.update_in(cx, |app, window, cx| {
        app.quick_add_child(carol, window, cx);
        app.open_picker(PersonField::ParentChild, window, cx);
        app.picker_choose(alice, window, cx);
        app.submit_form(window, cx);
        assert!(app.form_submitting);
    })
    .unwrap();
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            !app.form_submitting
                && app.form.is_none()
                && app
                    .library()
                    .is_some_and(|library| library.parent_facts.len() == 1)
        }),
        "parent fact should commit; form error: {:?}",
        view.read_with(cx, |app, _| app.form_error.clone()).unwrap()
    );
    assert_eq!(
        view.read_with(cx, |app, _| app.selection).unwrap(),
        Selection::Person(alice),
        "saving a parent form should select the child so every parent is visible"
    );
    let parent_edge = view
        .read_with(cx, |app, _| {
            let fact = *app.library().unwrap().parent_facts.keys().next().unwrap();
            relgraph_core::EdgeRef {
                kind: EdgeKind::Parent,
                id: fact,
            }
        })
        .unwrap();
    assert!(wait_layout(&view, cx));
    draw(&view, cx);

    // Delete-fact confirmation modal renders; cancel leaves the fact intact.
    view.update_in(cx, |app, window, cx| {
        assert!(app.request(ProtectedAction::SelectEdge(parent_edge), window, cx));
        app.ask_delete_fact(parent_edge, window, cx);
    })
    .unwrap();
    draw(&view, cx);
    view.update_in(cx, |app, window, cx| app.close_modal(window, cx))
        .unwrap();
    assert!(
        view.read_with(cx, |app, _| app.library().unwrap().parent_facts.len() == 1)
            .unwrap()
    );

    // Editing an existing person keeps their identity and persists the change.
    view.update_in(cx, |app, window, cx| {
        app.change_selection(Selection::Person(alice), true, cx);
        assert!(app.request(ProtectedAction::BeginEditPerson(alice), window, cx));
        let Some(FormState::Person(form)) = app.form.as_mut() else {
            panic!("edit-person form was not opened");
        };
        form.name
            .update(cx, |input, cx| input.set_value("张测试改", window, cx));
        app.submit_form(window, cx);
    })
    .unwrap();
    draw(&view, cx);
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            !app.form_submitting && app.form.is_none() && person_count(app) == 3
        }),
        "editing a person should commit"
    );
    assert!(
        view.read_with(cx, |app, _| {
            app.library()
                .and_then(|library| library.person(alice))
                .is_some_and(|person| person.name == "张测试改")
        })
        .unwrap()
    );
    draw(&view, cx);

    // A cyclic parent attempt is rejected by the worker; the draft stays open
    // with an error, and cancelling it prompts before discarding.
    view.update_in(cx, |app, window, cx| {
        app.quick_add_child(alice, window, cx);
        app.open_picker(PersonField::ParentChild, window, cx);
        app.picker_choose(carol, window, cx);
        app.submit_form(window, cx);
        assert!(app.form_submitting);
    })
    .unwrap();
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            !app.form_submitting && app.form.is_some() && app.form_error.is_some()
        }),
        "cycle should be rejected and keep the draft"
    );
    assert!(
        view.read_with(cx, |app, _| app.library().unwrap().parent_facts.len() == 1)
            .unwrap(),
        "rejected command must not change committed facts"
    );
    draw(&view, cx);
    view.update_in(cx, |app, window, cx| {
        assert!(!app.request(ProtectedAction::CancelForm, window, cx));
        assert!(matches!(
            app.modal,
            Some(Modal::ConfirmDiscard {
                action: ProtectedAction::CancelForm
            })
        ));
    })
    .unwrap();
    draw(&view, cx);
    view.update_in(cx, |app, window, cx| {
        app.confirm_discard(ProtectedAction::CancelForm, window, cx);
        assert!(app.form.is_none());
    })
    .unwrap();
    draw(&view, cx);

    // Deleting a person shows impact and removes incident facts.
    view.update_in(cx, |app, window, cx| {
        app.ask_delete_person(bob, window, cx);
        assert!(matches!(app.modal, Some(Modal::ConfirmDeletePerson { id }) if id == bob));
    })
    .unwrap();
    draw(&view, cx);
    view.update_in(cx, |app, _window, cx| app.confirm_delete_person(bob, cx))
        .unwrap();
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            !app.has_pending_apply()
                && app.library().is_some_and(|library| {
                    library.people.len() == 2
                        && !library.people.contains_key(&bob)
                        && library.partner_facts.is_empty()
                })
        }),
        "deleting bob should also remove the partner fact"
    );
    assert!(wait_layout(&view, cx));
    draw(&view, cx);

    // Free layout, a saved pin, relayout confirmation and pin clearing.
    view.update_in(cx, |app, _window, cx| {
        if app.selection != Selection::Person(alice) {
            app.change_selection(Selection::Person(alice), true, cx);
        }
        app.change_layout_kind(LayoutKind::Force, cx);
    })
    .unwrap();
    assert!(wait_layout(&view, cx));
    draw(&view, cx);
    view.update_in(cx, |app, _window, cx| {
        assert!(app.send_apply(
            Command::SetPin {
                layout: LayoutKind::Force,
                person: alice,
                x: 140.0,
                y: -30.0
            },
            AfterApply::PinSet,
            cx
        ));
    })
    .unwrap();
    assert!(wait_until(&view, cx, Duration::from_secs(30), |app| {
        !app.has_pending_apply() && app.library().is_some_and(|library| library.pins.len() == 1)
    }));
    draw(&view, cx);
    view.update_in(cx, |app, window, cx| app.relayout_or_confirm(window, cx))
        .unwrap();
    assert!(view.read_with(cx, |app, _| app.modal.is_some()).unwrap());
    assert!(
        view.read_with(cx, |app, _| matches!(&app.modal, Some(Modal::ConfirmClearPins)))
            .unwrap()
    );
    draw(&view, cx);
    view.update_in(cx, |app, _window, cx| app.confirm_clear_pins(cx))
        .unwrap();
    assert!(wait_until(&view, cx, Duration::from_secs(30), |app| {
        !app.has_pending_apply() && app.library().is_some_and(|library| library.pins.is_empty())
    }));
    assert!(wait_layout(&view, cx));
    draw(&view, cx);

    // Filtering hides the only edge and all non-selected people while keeping
    // the selected person; resetting brings everyone back.
    view.update_in(cx, |app, _window, cx| {
        app.set_filter(
            GraphFilter {
                show_parents: false,
                ..GraphFilter::default()
            },
            cx,
        );
    })
    .unwrap();
    assert!(wait_layout(&view, cx));
    draw(&view, cx);
    assert_eq!(
        view.read_with(cx, |app, _| app.projection().nodes).unwrap(),
        vec![alice],
        "active filter keeps only the selected person when no edge is visible"
    );
    view.update_in(cx, |app, _window, cx| app.reset_filter(cx))
        .unwrap();
    assert!(wait_layout(&view, cx));
    draw(&view, cx);

    // Closing the window with a dirty form is interrupted by a confirmation.
    let blocked = view
        .update_in(cx, |app, window, cx| {
            assert!(app.request(ProtectedAction::BeginNewPerson, window, cx));
            if let Some(FormState::Person(form)) = app.form.as_mut() {
                form.name
                    .update(cx, |input, cx| input.set_value("尚未保存", window, cx));
            }
            app.on_window_should_close(window, cx)
        })
        .unwrap();
    assert!(!blocked, "dirty form must block window close until confirmed");
    draw(&view, cx);
    let should_quit = view
        .read_with(cx, |app, _| {
            matches!(
                app.modal,
                Some(Modal::ConfirmDiscard {
                    action: ProtectedAction::QuitWindow
                })
            )
        })
        .unwrap();
    assert!(should_quit);
    view.update_in(cx, |app, window, cx| app.close_modal(window, cx))
        .unwrap();
    draw(&view, cx);
}

#[gpui_kit::test]
fn welcome_recent_opens_existing_library_and_renders(cx: &mut TestAppContext) {
    use relgraph_store::{StoreEvent, StoreRequest};

    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("打开测试.relgraph");
    let client = relgraph_store::spawn_surreal_worker();
    client
        .send(StoreRequest::Create {
            id: 1,
            path: path.clone(),
            title: "打开测试".to_owned(),
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let opened = loop {
        match client.try_next().unwrap() {
            Some(StoreEvent::LibraryOpened {
                id: 1,
                result: Ok(opened),
            }) => break opened,
            Some(StoreEvent::LibraryOpened { result: Err(err), .. }) => {
                panic!("seed library should open: {}", err.message)
            }
            Some(_) => {}
            None if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            None => panic!("timed out creating seed library"),
        }
    };
    drop(client);
    assert_eq!(opened.path, path);

    let settings = AppSettings {
        recent: vec![crate::settings::RecentLibrary {
            path: opened.path.clone(),
            title: opened.title.clone(),
        }],
    };
    let (view, cx) =
        cx.add_window_view(move |window, cx| RelGraphApp::new_with_settings(window, cx, settings, false));
    cx.simulate_resize(size(px(1280.), px(820.)));
    draw(&view, cx);
    assert!(
        view.read_with(cx, |app, _| {
            app.library.is_none() && app.settings.recent.len() == 1 && app.modal.is_none()
        })
        .unwrap()
    );

    // This is the action behind clicking a recent-library row.
    view.update(cx, |app, cx| app.open_library_path(opened.path.clone(), cx))
        .unwrap();
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            app.library.is_some() && !app.has_pending_open()
        }),
        "existing library should open from the welcome screen"
    );
    assert!(wait_layout(&view, cx));
    draw(&view, cx);
    let loaded = view
        .read_with(cx, |app, _| {
            let loaded = app.library.as_ref().expect("opened library");
            (
                loaded.path.clone(),
                loaded.title.clone(),
                loaded.library.people.len(),
            )
        })
        .unwrap();
    assert_eq!(loaded.0, opened.path);
    assert_eq!(loaded.1, "打开测试");
    assert_eq!(loaded.2, 0);
    assert_eq!(
        view.read_with(cx, |app, _| app.settings.recent.len()).unwrap(),
        1,
        "opening a recent library should not duplicate its entry"
    );
}

fn named_person(name: &str) -> PersonInput {
    PersonInput {
        name: name.to_owned(),
        aliases: Vec::new(),
        gender: Gender::Unknown,
        life_status: LifeStatus::Living,
        birth_date: None,
        death_date: None,
        notes: String::new(),
    }
}

fn wait_store(client: &relgraph_store::StoreClient, id: u64) -> relgraph_store::StoreEvent {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match client.try_next().expect("worker channel") {
            Some(event) if event.id() == id => return event,
            Some(_) => {}
            None if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            None => panic!("timed out waiting for store event {id}"),
        }
    }
}

fn canvas_point(app: &RelGraphApp, id: PersonId) -> (f32, f32) {
    let geometry = app.geometry();
    let node = geometry
        .nodes
        .iter()
        .find(|node| node.id == id)
        .unwrap_or_else(|| panic!("node {id} should be laid out"));
    let screen = app.viewport.world_to_screen(node.center);
    (
        LEFT_PANEL_WIDTH + screen.x as f32,
        TOPBAR_HEIGHT + screen.y as f32,
    )
}

#[gpui_kit::test]
fn graph_mouse_click_wheel_drag_and_keyboard_events_drive_selection_zoom_and_pins(cx: &mut TestAppContext) {
    use relgraph_store::{StoreEvent, StoreRequest};

    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("交互测试.relgraph");
    let client = relgraph_store::spawn_surreal_worker();
    client
        .send(StoreRequest::Create {
            id: 1,
            path: path.clone(),
            title: "交互测试".to_owned(),
        })
        .unwrap();
    assert!(matches!(
        wait_store(&client, 1),
        StoreEvent::LibraryOpened { result: Ok(_), .. }
    ));
    client
        .send(StoreRequest::Apply {
            id: 2,
            command: Command::CreatePerson(named_person("甲")),
        })
        .unwrap();
    let parent = match wait_store(&client, 2) {
        StoreEvent::CommandApplied {
            result: Ok(outcome), ..
        } => outcome.library.people.values().next().unwrap().id,
        other => panic!("creating 甲 failed: {other:?}"),
    };
    client
        .send(StoreRequest::Apply {
            id: 3,
            command: Command::CreatePerson(named_person("乙")),
        })
        .unwrap();
    let child = match wait_store(&client, 3) {
        StoreEvent::CommandApplied {
            result: Ok(outcome), ..
        } => {
            outcome
                .library
                .people
                .values()
                .find(|person| person.id != parent)
                .unwrap()
                .id
        }
        other => panic!("creating 乙 failed: {other:?}"),
    };
    client
        .send(StoreRequest::Apply {
            id: 4,
            command: Command::CreateParent(ParentInput {
                parent,
                child,
                nature: ParentNature::Biological,
                note: String::new(),
            }),
        })
        .unwrap();
    assert!(matches!(
        wait_store(&client, 4),
        StoreEvent::CommandApplied {
            result: Ok(outcome),
            ..
        } if outcome.library.parent_facts.len() == 1
    ));
    drop(client);

    let settings = AppSettings {
        recent: vec![crate::settings::RecentLibrary {
            path: path.clone(),
            title: "交互测试".to_owned(),
        }],
    };
    let (view, cx) =
        cx.add_window_view(move |window, cx| RelGraphApp::new_with_settings(window, cx, settings, false));
    cx.simulate_resize(size(px(1440.), px(900.)));
    draw(&view, cx);
    view.update(cx, |app, cx| app.open_library_path(path.clone(), cx))
        .unwrap();
    assert!(wait_until(&view, cx, Duration::from_secs(30), |app| {
        app.library.is_some() && !app.has_pending_open()
    }));
    assert!(wait_layout(&view, cx));
    draw(&view, cx);

    let (child_x, child_y) = view.read_with(cx, |app, _| canvas_point(app, child)).unwrap();
    cx.simulate_click(point(px(child_x), px(child_y)), Modifiers::default());
    assert_eq!(
        view.read_with(cx, |app, _| app.selection).unwrap(),
        Selection::Person(child),
        "clicking a node on the canvas should select it"
    );

    // Pointer-anchored wheel zoom: the world point under the cursor must stay
    // put while the scale grows.
    let (before_viewport, before_scale) = view
        .read_with(cx, |app, _| (app.viewport, app.viewport.scale))
        .unwrap();
    cx.simulate_event(ScrollEvent {
        position: point(px(child_x), px(child_y)),
        delta: ScrollDelta::Pixels(point(px(0.), px(35.))),
        modifiers: Modifiers::default(),
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    });
    let after_scroll = view.read_with(cx, |app, _| app.viewport).unwrap();
    assert!(
        after_scroll.scale > before_scale * 1.02,
        "wheel up should zoom in: {before_scale} -> {}",
        after_scroll.scale
    );
    let local = WorldPoint::new(
        child_x as f64 - f64::from(LEFT_PANEL_WIDTH),
        child_y as f64 - f64::from(TOPBAR_HEIGHT),
    );
    let world_before: WorldPoint = before_viewport.screen_to_world(local);
    let world_after = after_scroll.screen_to_world(local);
    assert!(
        (world_before.x - world_after.x).abs() < 0.05 && (world_before.y - world_after.y).abs() < 0.05,
        "zoom should keep the cursor's world anchor fixed: {world_before:?} vs {world_after:?}"
    );

    // Keyboard zoom and fit while the graph has focus.
    let scale_before_keys = after_scroll.scale;
    cx.simulate_keystrokes("=");
    let scale_after_plus = view.read_with(cx, |app, _| app.viewport.scale).unwrap();
    assert!(
        scale_after_plus > scale_before_keys * 1.15,
        "'=' should zoom in when the graph is focused: {scale_before_keys} -> {scale_after_plus}"
    );
    cx.simulate_keystrokes("0");
    let fitted = view.read_with(cx, |app, _| app.viewport).unwrap();
    let nodes = view.read_with(cx, |app, _| app.projection().nodes).unwrap();
    let positions = view.read_with(cx, |app, _| app.positions.clone()).unwrap();
    let graph_size = view.read_with(cx, |app, _| app.graph_size).unwrap();
    let expected_fit = Viewport::fit(
        relgraph_core::content_bounds(&nodes, &positions),
        graph_size,
        super::GRAPH_PADDING,
    );
    assert!(
        (fitted.scale - expected_fit.scale).abs() < 1e-9,
        "'0' should fit the graph: {} vs {}",
        fitted.scale,
        expected_fit.scale
    );
    draw(&view, cx);

    // Drag the child node by a screen-space delta; that should persist a pin
    // for the active layout at the node's new world position.
    let (drag_x, drag_y) = view.read_with(cx, |app, _| canvas_point(app, child)).unwrap();
    let (origin_position, drag_scale) = view
        .read_with(cx, |app, _| (app.positions[&child], app.viewport.scale))
        .unwrap();
    let delta_screen = (36.0_f32, 24.0_f32);
    cx.simulate_mouse_down(
        point(px(drag_x), px(drag_y)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.simulate_mouse_move(
        point(px(drag_x + delta_screen.0), px(drag_y + delta_screen.1)),
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.simulate_mouse_up(
        point(px(drag_x + delta_screen.0), px(drag_y + delta_screen.1)),
        MouseButton::Left,
        Modifiers::default(),
    );
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            !app.has_pending_apply() && app.library().is_some_and(|library| library.pins.len() == 1)
        }),
        "drag release should commit a pin through the store worker"
    );
    let expected_x = origin_position.x + f64::from(delta_screen.0) / drag_scale;
    let expected_y = origin_position.y + f64::from(delta_screen.1) / drag_scale;
    let (pin_x, pin_y, pin_person, pin_layout) = view
        .read_with(cx, |app, _| {
            let pin = app.library().unwrap().pins.values().next().expect("saved pin");
            (pin.x, pin.y, pin.person, pin.layout)
        })
        .unwrap();
    assert_eq!(pin_person, child);
    assert_eq!(pin_layout, LayoutKind::Family);
    assert!(
        (pin_x - expected_x).abs() < 0.6 && (pin_y - expected_y).abs() < 0.6,
        "pin should be saved at the dragged world position: expected ({expected_x}, {expected_y}), got ({pin_x}, {pin_y})"
    );
    draw(&view, cx);

    // Arrow-key navigation moves selection to the only visible neighbour.
    cx.simulate_keystrokes("right");
    assert_eq!(
        view.read_with(cx, |app, _| app.selection).unwrap(),
        Selection::Person(parent),
        "right arrow should select the visible parent"
    );
    draw(&view, cx);
}

#[gpui_kit::test]
fn real_clicks_open_modals_focus_inputs_and_save_a_new_person(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let (view, cx) = cx.add_window_view(|window, cx| {
        RelGraphApp::new_with_settings(window, cx, AppSettings::default(), false)
    });
    cx.simulate_resize(size(px(1440.), px(900.)));
    draw(&view, cx);

    cx.update(|window, cx| window.click("welcome-new-library", cx));
    draw(&view, cx);
    assert!(
        view.read_with(cx, |app, _| matches!(&app.modal, Some(Modal::NewLibrary { .. })))
            .unwrap(),
        "clicking the welcome button should open the new-library modal"
    );

    view.update_in(cx, |app, _window, _cx| {
        if let Some(Modal::NewLibrary { location, .. }) = &mut app.modal {
            *location = temp.path().to_path_buf();
        } else {
            panic!("new-library modal must be open");
        }
    })
    .unwrap();
    draw(&view, cx);
    cx.update(|window, cx| window.click("new-library-confirm", cx));
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            app.library.is_some() && !app.has_pending_open()
        }),
        "clicking the modal's create button should create and open the library"
    );
    assert!(wait_layout(&view, cx));
    draw(&view, cx);
    assert_eq!(view.read_with(cx, |app, _| person_count(app)).unwrap(), 0);

    cx.update(|window, cx| window.click("toolbar-new-person", cx));
    draw(&view, cx);
    assert!(
        view.read_with(cx, |app, _| app.form.is_some()).unwrap(),
        "clicking 新增人物 should open the person form"
    );

    // This is the path a real user takes: click the toolbar button and start
    // typing immediately, without clicking the name field first.
    cx.update(|window, cx| window.input("Alice", cx));
    cx.run_until_parked();
    let typed = view
        .read_with(cx, |app, cx| {
            let Some(FormState::Person(form)) = app.form.as_ref() else {
                return String::new();
            };
            form.name.read(cx).value().to_string()
        })
        .unwrap();
    assert_eq!(
        typed, "Alice",
        "the name input should hold focus and receive typed text"
    );

    draw(&view, cx);
    cx.update(|window, cx| window.click("form-save", cx));
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            !app.form_submitting
                && app.form.is_none()
                && app
                    .library()
                    .is_some_and(|library| library.people.values().any(|person| person.name == "Alice"))
        }),
        "clicking 保存人物 should save and close the form; form error: {:?}",
        view.read_with(cx, |app, _| app.form_error.clone()).unwrap()
    );
    assert!(wait_layout(&view, cx));
    draw(&view, cx);
    let alice = view
        .read_with(cx, |app, _| {
            app.library().and_then(|library| {
                library
                    .people
                    .values()
                    .find(|person| person.name == "Alice")
                    .map(|person| person.id)
            })
        })
        .expect("Alice should be saved");

    // Create a second person with real clicks and typing too.
    cx.update(|window, cx| window.click("toolbar-new-person", cx));
    draw(&view, cx);
    cx.update(|window, cx| window.input("Bob", cx));
    cx.run_until_parked();
    draw(&view, cx);
    cx.update(|window, cx| window.click("form-save", cx));
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            !app.form_submitting
                && app.form.is_none()
                && app
                    .library()
                    .is_some_and(|library| library.people.values().any(|person| person.name == "Bob"))
        }),
        "clicking through a second person should save Bob; form error: {:?}",
        view.read_with(cx, |app, _| app.form_error.clone()).unwrap()
    );
    assert!(wait_layout(&view, cx));
    draw(&view, cx);
    let bob = view
        .read_with(cx, |app, _| app.selected_person())
        .expect("Bob is selected");

    cx.update(|window, cx| window.click("toolbar-new-relation", cx));
    draw(&view, cx);
    assert!(
        view.read_with(cx, |app, _| matches!(
            &app.modal,
            Some(Modal::RelationKind { .. })
        ))
        .unwrap(),
        "clicking 新增关系 should open the relation type chooser"
    );
    let partner_option = cx
        .debug_bounds("hit-relation-kind-partner")
        .expect("relation-kind option should render")
        .center();
    cx.simulate_click(partner_option, Modifiers::default());
    draw(&view, cx);
    assert!(
        view.read_with(cx, |app, _| {
            matches!(
                &app.form,
                Some(FormState::Partner(form)) if form.a == Some(bob) && app.modal.is_none()
            )
        })
        .unwrap(),
        "clicking 伴侣关系 in the chooser should open a partner form prefilled with Bob"
    );

    // Pick the other endpoint using the real picker button and clickable row.
    cx.update(|window, cx| window.click("pick-PartnerB", cx));
    draw(&view, cx);
    assert!(
        view.read_with(cx, |app, _| matches!(
            &app.modal,
            Some(Modal::PickPerson {
                field: PersonField::PartnerB,
                ..
            })
        ))
        .unwrap(),
        "clicking the endpoint button should open the person picker"
    );
    let alice_row = cx
        .debug_bounds(Box::leak(format!("hit-picker-person-{alice}").into_boxed_str()))
        .expect("Alice's picker row should render")
        .center();
    cx.simulate_click(alice_row, Modifiers::default());
    draw(&view, cx);
    assert!(
        view.read_with(cx, |app, _| {
            matches!(&app.form, Some(FormState::Partner(form)) if form.b == Some(alice) && app.modal.is_none())
        })
        .unwrap(),
        "clicking Alice in the picker should fill the second partner endpoint"
    );
    cx.update(|window, cx| window.click("form-save", cx));
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            !app.form_submitting
                && app.form.is_none()
                && app
                    .library()
                    .is_some_and(|library| library.partner_facts.len() == 1)
        }),
        "saving the partner form through the real button should commit; error: {:?}",
        view.read_with(cx, |app, _| app.form_error.clone()).unwrap()
    );
    let partner_saved = view
        .read_with(cx, |app, _| {
            let library = app.library().unwrap();
            library
                .partner_facts
                .values()
                .next()
                .is_some_and(|fact| (fact.a == bob && fact.b == alice) || (fact.a == alice && fact.b == bob))
        })
        .unwrap();
    assert!(partner_saved, "the partner fact should contain Alice and Bob");
    assert!(wait_layout(&view, cx));
    draw(&view, cx);

    // Clear the form error / any previous state to keep this test focused.
    assert!(
        view.read_with(cx, |app, _| app.form_error.is_none() && app.form.is_none())
            .unwrap()
    );
}

#[gpui_kit::test]
fn embedded_sample_click_opens_builtin_library_and_reuses_the_local_copy(cx: &mut TestAppContext) {
    let imported = relgraph_core::import_json(include_str!("../../assets/sample.relgraph.json")).unwrap();
    assert_eq!(imported.title, "示例 · 张氏一家");
    assert_eq!(imported.library.people.len(), 9);
    assert_eq!(imported.library.parent_facts.len(), 10);
    assert_eq!(imported.library.partner_facts.len(), 3);
    assert_eq!(imported.library.relation_facts.len(), 0);

    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let sample_root = temp.path().join("samples");
    let expected_path = crate::settings::library_path_for(&sample_root, "示例 · 张氏一家");
    let (view, cx) = cx.add_window_view(|window, cx| {
        RelGraphApp::new_with_settings(window, cx, AppSettings::default(), false)
    });
    view.update_in(cx, |app, _window, _cx| app.sample_root = sample_root.clone())
        .unwrap();
    cx.simulate_resize(size(px(1440.), px(900.)));
    draw(&view, cx);

    cx.update(|window, cx| window.click("welcome-open-sample", cx));
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            app.library.is_some() && !app.has_pending_open() && app.pending.is_empty()
        }),
        "clicking 打开内置示例 should import and open the embedded sample"
    );
    assert!(wait_layout(&view, cx));
    draw(&view, cx);
    let loaded = view
        .read_with(cx, |app, _| {
            let loaded = app.library.as_ref().expect("sample library opened");
            (
                loaded.title.clone(),
                loaded.path.clone(),
                loaded.library.people.len(),
                loaded.library.parent_facts.len(),
                loaded.library.partner_facts.len(),
                loaded.library.relation_facts.len(),
                app.positions.len(),
                app.geometry().nodes.len(),
                app.geometry().edges.len(),
                app.settings.recent.len(),
            )
        })
        .unwrap();
    assert_eq!(loaded.0, "示例 · 张氏一家");
    assert_eq!(loaded.1, expected_path);
    assert_eq!(
        (loaded.2, loaded.3, loaded.4, loaded.5),
        (9, 10, 3, 0),
        "the opened sample should contain the complete example dataset"
    );
    assert_eq!(
        (loaded.6, loaded.7, loaded.8),
        (9, 9, 13),
        "the sample should be laid out and show all facts on the graph"
    );
    assert_eq!(loaded.9, 1, "the opened sample should be remembered once");
    assert!(expected_path.exists(), "sample copy should be persisted on disk");

    let places = view
        .read_with(cx, |app, _| {
            let library = app.library().unwrap();
            library
                .people
                .values()
                .map(|person| (person.name.clone(), app.positions[&person.id]))
                .collect::<std::collections::BTreeMap<_, _>>()
        })
        .unwrap();
    let at = |name: &str| {
        places
            .get(name)
            .copied()
            .unwrap_or_else(|| panic!("missing {name}"))
    };
    let close = |left: f64, right: f64| (left - right).abs() < 1e-6;
    assert!(close(at("张建国").y, at("李秀兰").y));
    assert!(close(at("张伟").y, at("王芳").y));
    assert!(close(at("张伟").y, at("张敏").y));
    assert!(close(at("张敏").y, at("陈晨").y));
    assert!(at("张建国").y < at("张伟").y - 100.0);
    assert!(close(at("张一凡").y, at("张思雨").y));
    assert!(close(at("张一凡").y, at("陈星").y));
    assert!(at("张伟").y < at("张一凡").y - 100.0);
    assert!(at("张建国").x < at("李秀兰").x);
    assert!(at("张伟").x < at("王芳").x);
    assert!(at("王芳").x < at("张敏").x);
    assert!(at("张敏").x < at("陈晨").x);
    let root_center = (at("张建国").x + at("李秀兰").x) * 0.5;
    let left_parents = (at("张伟").x + at("王芳").x) * 0.5;
    let right_parents = (at("张敏").x + at("陈晨").x) * 0.5;
    assert!(left_parents < right_parents);
    assert!(close(root_center, (left_parents + right_parents) * 0.5));
    let left_children = (at("张一凡").x + at("张思雨").x) * 0.5;
    assert!(close(left_children, left_parents));
    assert!(close(at("陈星").x, right_parents));
    assert!(at("张一凡").x < at("张思雨").x);
    assert!(at("张一凡").x > at("张伟").x && at("张思雨").x < at("王芳").x);

    let (parents, parent_routes, partners, partner_routes) = view
        .read_with(cx, |app, _| {
            let geometry = app.geometry();
            let parents: Vec<_> = geometry
                .edges
                .iter()
                .filter(|edge| edge.kind == EdgeKind::Parent)
                .collect();
            let partners: Vec<_> = geometry
                .edges
                .iter()
                .filter(|edge| edge.kind == EdgeKind::Partner)
                .collect();
            (
                parents.len(),
                parents.iter().all(|edge| edge.route.is_some()),
                partners.len(),
                partners.iter().all(|edge| edge.route.is_none()),
            )
        })
        .unwrap();
    assert_eq!(
        (parents, parent_routes, partners, partner_routes),
        (10, true, 3, true),
        "sample parent facts should use family-tree routes and partner facts stay straight"
    );

    cx.update(|window, cx| window.click("library-menu-button", cx));
    draw(&view, cx);
    assert!(
        view.read_with(cx, |app, _| matches!(&app.modal, Some(Modal::Library)))
            .unwrap(),
        "the explicit top-bar 资料库菜单 button should open the library actions"
    );
    cx.update(|window, cx| window.click("library-modal-done", cx));
    draw(&view, cx);
    assert!(
        view.read_with(cx, |app, _| app.modal.is_none()).unwrap(),
        "完成 should close the library menu"
    );

    // Clicking the horizontal rail of a family-tree branch must select the
    // parent fact through the same geometry that paints the route.
    let (rail_screen, expected_hit) = view
        .read_with(cx, |app, _| {
            let geometry = app.geometry();
            let edge = geometry
                .edges
                .iter()
                .find(|edge| {
                    edge.kind == EdgeKind::Parent && edge.route.as_ref().is_some_and(|route| route.len() == 4)
                })
                .expect("sample should have a routed parent edge");
            let route = edge.route.as_ref().unwrap();
            let on_rail = (route[1] + route[2]) * 0.5;
            let screen = app.viewport.world_to_screen(on_rail);
            let hit = geometry.hit_test(&app.viewport, screen, 7.0);
            (screen, hit)
        })
        .unwrap();
    let expected_edge = match expected_hit {
        Some(HitTarget::Edge(edge)) => edge,
        other => panic!("family-tree rail should hit an edge, got {other:?}"),
    };
    cx.simulate_click(
        point(
            px(LEFT_PANEL_WIDTH + rail_screen.x as f32),
            px(TOPBAR_HEIGHT + rail_screen.y as f32),
        ),
        Modifiers::default(),
    );
    assert_eq!(
        view.read_with(cx, |app, _| app.selection).unwrap(),
        Selection::Edge(expected_edge),
        "clicking the routed branch should select its parent fact"
    );
    draw(&view, cx);

    // Closing and opening again must reuse the same locally created sample
    // folder rather than trying to import over it.
    let marker = expected_path.join("user-marker.txt");
    std::fs::write(&marker, "keep my copy").unwrap();
    view.update_in(cx, |app, window, cx| {
        assert!(app.request(ProtectedAction::CloseLibrary, window, cx));
    })
    .unwrap();
    assert!(wait_until(&view, cx, Duration::from_secs(30), |app| {
        app.library.is_none() && app.pending.is_empty()
    }));
    draw(&view, cx);
    cx.update(|window, cx| window.click("welcome-open-sample", cx));
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            app.library.is_some() && !app.has_pending_open() && app.pending.is_empty()
        }),
        "opening the sample a second time should succeed by opening the existing copy"
    );
    assert!(wait_layout(&view, cx));
    assert!(marker.exists(), "existing sample copy must not be overwritten");
    assert_eq!(
        view.read_with(cx, |app, _| {
            (
                app.library.as_ref().map(|loaded| loaded.path.clone()),
                app.library.as_ref().map(|loaded| loaded.library.people.len()),
                app.settings.recent.len(),
            )
        })
        .unwrap(),
        (Some(expected_path), Some(9), 1),
        "the sample should reopen from its remembered path without extra recents"
    );
    draw(&view, cx);
}

#[gpui_kit::test]
fn native_dialog_runs_off_the_gpui_thread_and_applies_its_result_when_polled(cx: &mut TestAppContext) {
    use relgraph_store::{StoreEvent, StoreRequest};

    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let library_path = temp.path().join("对话框打开测试.relgraph");
    let client = relgraph_store::spawn_surreal_worker();
    client
        .send(StoreRequest::Create {
            id: 1,
            path: library_path.clone(),
            title: "对话框打开测试".to_owned(),
        })
        .unwrap();
    assert!(matches!(
        wait_store(&client, 1),
        StoreEvent::LibraryOpened { result: Ok(_), .. }
    ));
    drop(client);

    let (view, cx) = cx.add_window_view(|window, cx| {
        RelGraphApp::new_with_settings(window, cx, AppSettings::default(), false)
    });
    cx.simulate_resize(size(px(1440.), px(900.)));
    draw(&view, cx);

    // Simulate a native dialog that stays open until this test releases it.
    // Starting the dialog must return immediately instead of blocking inside
    // the GPUI entity update; the result arrives through the background poll.
    let (release_tx, release_rx) = std::sync::mpsc::channel::<std::path::PathBuf>();
    view.update_in(cx, |app, _window, cx| {
        app.begin_dialog(cx, move || {
            let path = release_rx.recv_timeout(Duration::from_secs(2)).ok();
            DialogOutcome::OpenLibrary(path)
        });
    })
    .unwrap();
    assert!(
        view.read_with(cx, |app, _| app.dialog.is_some() && app.library.is_none())
            .unwrap(),
        "the dialog worker should be pending while the GPUI thread is free"
    );

    // Let GPUI's foreground ticker run while the simulated dialog is blocked.
    // Before dialogs were off-thread, the ticker panicked on the re-entrant
    // App borrow; keeping the UI responsive here is the core regression check.
    thread::sleep(Duration::from_millis(120));
    draw(&view, cx);
    assert!(
        !wait_until(&view, cx, Duration::from_millis(120), |app| {
            app.dialog.is_none()
        }),
        "the dialog must still be pending before its worker produces a result"
    );

    release_tx.send(library_path).unwrap();
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            app.library.is_some() && app.dialog.is_none() && app.pending.is_empty()
        }),
        "the polled dialog result should open the selected library"
    );
    assert!(wait_layout(&view, cx));
    assert!(
        view.read_with(cx, |app, _| {
            app.library
                .as_ref()
                .is_some_and(|loaded| loaded.title == "对话框打开测试")
        })
        .unwrap()
    );
    draw(&view, cx);

    // The 更改位置 dialog has no open-window argument and applies its folder
    // to the new-library modal when the result is polled.
    view.update_in(cx, |app, window, cx| app.open_new_library_modal(window, cx))
        .unwrap();
    let chosen_location = temp.path().join("新的保存位置");
    let target_for_dialog = chosen_location.clone();
    view.update_in(cx, |app, _window, cx| {
        app.begin_dialog(cx, move || {
            DialogOutcome::NewLibraryLocation(Some(target_for_dialog.clone()))
        });
    })
    .unwrap();
    assert!(wait_until(&view, cx, Duration::from_secs(5), |app| {
        app.dialog.is_none()
    }));
    assert!(
        view.read_with(cx, |app, _| {
            matches!(
                &app.modal,
                Some(Modal::NewLibrary { location, error: None, .. }) if location == &chosen_location
            )
        })
        .unwrap(),
        "the chosen folder should update the new-library location"
    );
}

#[gpui_kit::test]
fn quick_add_and_picker_create_new_people_together_with_their_relations(cx: &mut TestAppContext) {
    use relgraph_store::{StoreEvent, StoreRequest};

    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("同时加人.relgraph");
    let client = relgraph_store::spawn_surreal_worker();
    client
        .send(StoreRequest::Create {
            id: 1,
            path: path.clone(),
            title: "同时加人测试".to_owned(),
        })
        .unwrap();
    assert!(matches!(
        wait_store(&client, 1),
        StoreEvent::LibraryOpened { result: Ok(_), .. }
    ));
    client
        .send(StoreRequest::Apply {
            id: 2,
            command: Command::CreatePerson(named_person("张三")),
        })
        .unwrap();
    let anchor = match wait_store(&client, 2) {
        StoreEvent::CommandApplied {
            result: Ok(outcome), ..
        } => outcome.library.people.values().next().unwrap().id,
        other => panic!("seed person failed: {other:?}"),
    };
    drop(client);

    let (view, cx) = cx.add_window_view(|window, cx| {
        RelGraphApp::new_with_settings(window, cx, AppSettings::default(), false)
    });
    cx.simulate_resize(size(px(1440.), px(900.)));
    draw(&view, cx);
    view.update(cx, |app, cx| app.open_library_path(path.clone(), cx))
        .unwrap();
    assert!(wait_until(&view, cx, Duration::from_secs(30), |app| {
        app.library.is_some() && !app.has_pending_open()
    }));
    assert!(wait_layout(&view, cx));
    draw(&view, cx);

    // Select the anchor by clicking its graph node; the right detail panel
    // must show the three round quick-add entries like the sketch.
    let (node_x, node_y) = view.read_with(cx, |app, _| canvas_point(app, anchor)).unwrap();
    cx.simulate_click(point(px(node_x), px(node_y)), Modifiers::default());
    draw(&view, cx);
    assert_eq!(
        view.read_with(cx, |app, _| app.selection).unwrap(),
        Selection::Person(anchor)
    );
    let parent_entry = cx
        .debug_bounds("hit-quick-add-parent")
        .expect("quick-add parent entry should render")
        .center();
    let _ = cx
        .debug_bounds("hit-quick-add-partner")
        .expect("quick-add partner entry should render");
    let _ = cx
        .debug_bounds("hit-quick-add-child")
        .expect("quick-add child entry should render");

    // Clicking the parent plus opens the parent form with the anchor as child
    // and an already-focused inline new-person name instead of an empty picker.
    cx.simulate_click(parent_entry, Modifiers::default());
    draw(&view, cx);
    let (focused_parent_is_draft, initial_parent_raw) = view
        .read_with(cx, |app, cx| {
            let Some(FormState::Parent(form)) = app.form.as_ref() else {
                panic!("quick-add parent should open the parent form");
            };
            assert_eq!(form.child, Some(anchor));
            assert_eq!(form.parent, None);
            assert!(form.new_parent.is_some());
            assert!(form.new_child.is_none());
            assert_eq!(
                form.read_raw(cx).new_parent.map(|draft| draft.name),
                Some(String::new())
            );
            (form.new_parent.is_some(), form.read_raw(cx))
        })
        .unwrap();
    assert!(focused_parent_is_draft);
    assert_eq!(initial_parent_raw.parent, None);
    cx.update(|window, cx| window.input("李四", cx));
    let typed_parent = view
        .read_with(cx, |app, cx| {
            let Some(FormState::Parent(form)) = app.form.as_ref() else {
                panic!("parent form should still be open");
            };
            form.new_parent
                .as_ref()
                .unwrap()
                .name
                .read(cx)
                .value()
                .to_string()
        })
        .unwrap();
    assert_eq!(
        typed_parent, "李四",
        "the inline new-person input should receive typing"
    );
    cx.update(|window, cx| window.click("form-save", cx));
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            !app.form_submitting
                && app.form.is_none()
                && app
                    .library()
                    .is_some_and(|library| library.people.len() == 2 && library.parent_facts.len() == 1)
        }),
        "saving the quick-add parent should create person and relation together; error: {:?}",
        view.read_with(cx, |app, _| app.form_error.clone()).unwrap()
    );
    let (parent_new_id, parent_selection) = view
        .read_with(cx, |app, _| {
            let library = app.library().unwrap();
            let new_id = library.people.keys().copied().find(|id| *id != anchor).unwrap();
            assert_eq!(library.people[&new_id].name, "李四");
            assert_eq!(library.people[&new_id].gender, Gender::Unknown);
            let fact = library.parent_facts.values().next().unwrap();
            assert_eq!(fact.parent, new_id);
            assert_eq!(fact.child, anchor);
            (new_id, app.selection)
        })
        .unwrap();
    assert_eq!(
        parent_selection,
        Selection::Person(anchor),
        "quick-add parent should leave the child selected"
    );
    assert!(wait_layout(&view, cx));
    assert!(
        view.read_with(cx, |app, _| {
            app.positions.len() == 2 && app.positions.contains_key(&parent_new_id)
        })
        .unwrap()
    );
    draw(&view, cx);

    // Quick-add partner again starts with a new-person draft. Switching it to
    // an existing person must clear the draft and save without creating anyone.
    view.update_in(cx, |app, window, cx| {
        assert!(app.request(ProtectedAction::SelectPerson(anchor), window, cx));
    })
    .unwrap();
    draw(&view, cx);
    let partner_entry = cx.debug_bounds("hit-quick-add-partner").unwrap().center();
    cx.simulate_click(partner_entry, Modifiers::default());
    draw(&view, cx);
    view.read_with(cx, |app, _| {
        let Some(FormState::Partner(form)) = app.form.as_ref() else {
            panic!("quick-add partner should open the partner form");
        };
        assert_eq!(form.a, Some(anchor));
        assert_eq!(form.b, None);
        assert!(form.new_b.is_some());
        assert!(form.new_a.is_none());
    })
    .unwrap();
    cx.update(|window, cx| window.click("pick-existing-PartnerB", cx));
    draw(&view, cx);
    assert!(view.read_with(cx, |app, _| app.modal.is_some()).unwrap());
    let existing_row = cx
        .debug_bounds(Box::leak(
            format!("hit-picker-person-{parent_new_id}").into_boxed_str(),
        ))
        .expect("existing person row should be listed")
        .center();
    cx.simulate_click(existing_row, Modifiers::default());
    draw(&view, cx);
    view.read_with(cx, |app, _| {
        let Some(FormState::Partner(form)) = app.form.as_ref() else {
            panic!("partner form should remain open after picking an existing person");
        };
        assert_eq!(form.b, Some(parent_new_id));
        assert!(
            form.new_b.is_none(),
            "picking existing must clear the new-person draft"
        );
        assert_eq!(person_count(app), 2);
    })
    .unwrap();
    cx.update(|window, cx| window.click("form-save", cx));
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            !app.form_submitting
                && app.form.is_none()
                && app
                    .library()
                    .is_some_and(|library| library.people.len() == 2 && library.partner_facts.len() == 1)
        }),
        "saving the existing-person partner form should not create another person; error: {:?}",
        view.read_with(cx, |app, _| app.form_error.clone()).unwrap()
    );
    let first_partner_id = view
        .read_with(cx, |app, _| {
            let library = app.library().unwrap();
            assert_eq!(
                library.people.len(),
                2,
                "existing selection must not add a person"
            );
            let fact = library.partner_facts.values().next().unwrap();
            assert!(
                (fact.a == anchor && fact.b == parent_new_id)
                    || (fact.a == parent_new_id && fact.b == anchor)
            );
            assert!(matches!(
                app.selection,
                Selection::Edge(edge) if edge.kind == EdgeKind::Partner
            ));
            fact.id
        })
        .unwrap();
    assert!(wait_layout(&view, cx));
    draw(&view, cx);

    // With nobody selected, the toolbar relation form has both endpoints
    // empty. Each endpoint picker can switch into inline creation without
    // leaving the form, and both new people are committed with the partner fact.
    view.update_in(cx, |app, window, cx| {
        assert!(app.request(ProtectedAction::ClearSelection, window, cx));
    })
    .unwrap();
    draw(&view, cx);
    cx.update(|window, cx| window.click("toolbar-new-relation", cx));
    draw(&view, cx);
    let partner_option = cx
        .debug_bounds("hit-relation-kind-partner")
        .expect("relation kind chooser should render")
        .center();
    cx.simulate_click(partner_option, Modifiers::default());
    draw(&view, cx);
    view.read_with(cx, |app, _| {
        let Some(FormState::Partner(form)) = app.form.as_ref() else {
            panic!("partner chooser should open a partner form");
        };
        assert_eq!(form.a, None);
        assert_eq!(form.b, None);
        assert!(form.new_a.is_none() && form.new_b.is_none());
    })
    .unwrap();
    cx.update(|window, cx| window.click("pick-PartnerA", cx));
    draw(&view, cx);
    assert!(
        view.read_with(cx, |app, _| matches!(
            &app.modal,
            Some(Modal::PickPerson {
                field: PersonField::PartnerA,
                ..
            })
        ))
        .unwrap()
    );
    cx.update(|window, cx| window.click("picker-new-person", cx));
    draw(&view, cx);
    view.read_with(cx, |app, _| {
        let Some(FormState::Partner(form)) = app.form.as_ref() else {
            panic!("form should stay open when choosing new person in picker");
        };
        assert!(app.modal.is_none());
        assert_eq!(form.a, None);
        assert!(form.new_a.is_some());
    })
    .unwrap();
    cx.update(|window, cx| window.input("赵六", cx));
    cx.update(|window, cx| window.click("pick-PartnerB", cx));
    draw(&view, cx);
    assert!(
        view.read_with(cx, |app, _| matches!(
            &app.modal,
            Some(Modal::PickPerson {
                field: PersonField::PartnerB,
                ..
            })
        ))
        .unwrap()
    );
    cx.update(|window, cx| window.click("picker-new-person", cx));
    draw(&view, cx);
    cx.update(|window, cx| window.input("钱七", cx));
    view.read_with(cx, |app, cx| {
        let Some(FormState::Partner(form)) = app.form.as_ref() else {
            panic!("partner form should stay open with two drafts");
        };
        assert!(form.new_a.is_some() && form.new_b.is_some());
        assert_eq!(form.new_a.as_ref().unwrap().name.read(cx).value(), "赵六");
        assert_eq!(form.new_b.as_ref().unwrap().name.read(cx).value(), "钱七");
    })
    .unwrap();
    cx.update(|window, cx| window.click("form-save", cx));
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            !app.form_submitting
                && app.form.is_none()
                && app
                    .library()
                    .is_some_and(|library| library.people.len() == 4 && library.partner_facts.len() == 2)
        }),
        "saving with two picker-created people should commit both plus the fact; error: {:?}",
        view.read_with(cx, |app, _| app.form_error.clone()).unwrap()
    );
    let (first_new, second_new) = view
        .read_with(cx, |app, _| {
            let library = app.library().unwrap();
            let second_partner = library
                .partner_facts
                .values()
                .find(|fact| fact.id != first_partner_id)
                .unwrap();
            let first = library
                .people
                .values()
                .find(|person| person.name == "赵六")
                .unwrap()
                .id;
            let second = library
                .people
                .values()
                .find(|person| person.name == "钱七")
                .unwrap()
                .id;
            assert!(
                (second_partner.a == first && second_partner.b == second)
                    || (second_partner.a == second && second_partner.b == first)
            );
            assert!(matches!(
                app.selection,
                Selection::Edge(edge)
                    if edge.kind == EdgeKind::Partner && edge.id == second_partner.id
            ));
            (first, second)
        })
        .unwrap();
    assert_ne!(first_new, second_new);
    assert!(wait_layout(&view, cx));
    assert!(
        view.read_with(cx, |app, _| {
            app.positions.len() == 4
                && app.positions.contains_key(&first_new)
                && app.positions.contains_key(&second_new)
        })
        .unwrap()
    );
    draw(&view, cx);

    // A relation draft kept after a failed save must not create a person.
    // Fixing the missing label then commits "周八" and the relation together.
    view.update_in(cx, |app, window, cx| {
        assert!(app.request(ProtectedAction::SelectPerson(anchor), window, cx));
    })
    .unwrap();
    draw(&view, cx);
    cx.update(|window, cx| window.click("quick-add-relation", cx));
    draw(&view, cx);
    view.read_with(cx, |app, _| {
        let Some(FormState::Relation(form)) = app.form.as_ref() else {
            panic!("quick-add other relation should open the relation form");
        };
        assert_eq!(form.from, Some(anchor));
        assert_eq!(form.to, None);
        assert!(form.new_to.is_some());
    })
    .unwrap();
    cx.update(|window, cx| window.input("周八", cx));
    cx.update(|window, cx| window.click("form-save", cx));
    draw(&view, cx);
    view.read_with(cx, |app, _| {
        assert!(
            app.form.is_some(),
            "validation failure must keep the form and draft"
        );
        assert!(!app.form_submitting);
        assert!(
            app.form_error
                .as_deref()
                .is_some_and(|error| error.contains("关系标签"))
        );
        let library = app.library().unwrap();
        assert_eq!(
            library.people.len(),
            4,
            "failed save must not create the new person"
        );
        assert_eq!(library.relation_facts.len(), 0);
    })
    .unwrap();
    view.update_in(cx, |app, window, cx| {
        let Some(FormState::Relation(form)) = app.form.as_mut() else {
            panic!("relation form should still be open");
        };
        assert_eq!(form.new_to.as_ref().unwrap().name.read(cx).value(), "周八");
        form.label
            .update(cx, |input, cx| input.set_value("朋友", window, cx));
    })
    .unwrap();
    cx.update(|window, cx| window.click("form-save", cx));
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            !app.form_submitting
                && app.form.is_none()
                && app
                    .library()
                    .is_some_and(|library| library.people.len() == 5 && library.relation_facts.len() == 1)
        }),
        "fixed relation form should create its draft person and fact together; error: {:?}",
        view.read_with(cx, |app, _| app.form_error.clone()).unwrap()
    );
    let relation_new_id = view
        .read_with(cx, |app, _| {
            let library = app.library().unwrap();
            let newcomer = library
                .people
                .values()
                .find(|person| person.name == "周八")
                .unwrap()
                .id;
            let fact = library.relation_facts.values().next().unwrap();
            assert_eq!(fact.label, "朋友");
            assert!(
                (fact.from == anchor && fact.to == newcomer) || (fact.from == newcomer && fact.to == anchor)
            );
            assert_eq!(app.selection, Selection::Person(newcomer));
            newcomer
        })
        .unwrap();
    assert!(wait_layout(&view, cx));
    assert!(
        view.read_with(cx, |app, _| {
            app.positions.len() == 5 && app.positions.contains_key(&relation_new_id)
        })
        .unwrap()
    );
    draw(&view, cx);
}

#[gpui_kit::test]
fn inline_new_person_accepts_optional_profile_data_and_rejects_bad_dates_without_residue(
    cx: &mut TestAppContext,
) {
    use relgraph_store::{StoreEvent, StoreRequest};

    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("新人可选资料.relgraph");
    let client = relgraph_store::spawn_surreal_worker();
    client
        .send(StoreRequest::Create {
            id: 1,
            path: path.clone(),
            title: "新人可选资料测试".to_owned(),
        })
        .unwrap();
    assert!(matches!(
        wait_store(&client, 1),
        StoreEvent::LibraryOpened { result: Ok(_), .. }
    ));
    client
        .send(StoreRequest::Apply {
            id: 2,
            command: Command::CreatePerson(named_person("孩子")),
        })
        .unwrap();
    let anchor = match wait_store(&client, 2) {
        StoreEvent::CommandApplied {
            result: Ok(outcome), ..
        } => outcome.library.people.values().next().unwrap().id,
        other => panic!("seed person failed: {other:?}"),
    };
    drop(client);

    let (view, cx) = cx.add_window_view(|window, cx| {
        RelGraphApp::new_with_settings(window, cx, AppSettings::default(), false)
    });
    // The expanded optional profile fields make the draft taller than the
    // default test viewport; use a tall window so form-save stays visible.
    cx.simulate_resize(size(px(1440.), px(1320.)));
    draw(&view, cx);
    view.update(cx, |app, cx| app.open_library_path(path.clone(), cx))
        .unwrap();
    assert!(wait_until(&view, cx, Duration::from_secs(30), |app| {
        app.library.is_some() && !app.has_pending_open()
    }));
    assert!(wait_layout(&view, cx));
    draw(&view, cx);
    view.update_in(cx, |app, window, cx| {
        assert!(app.request(ProtectedAction::SelectPerson(anchor), window, cx));
    })
    .unwrap();
    draw(&view, cx);

    // The inline draft starts with only the name being mandatory and all
    // optional profile fields at their neutral defaults.
    let parent_entry = cx
        .debug_bounds("hit-quick-add-parent")
        .expect("quick-add parent entry should render")
        .center();
    cx.simulate_click(parent_entry, Modifiers::default());
    draw(&view, cx);
    view.read_with(cx, |app, cx| {
        let Some(FormState::Parent(form)) = app.form.as_ref() else {
            panic!("quick-add parent should open a parent form");
        };
        let draft = form
            .new_parent
            .as_ref()
            .expect("parent endpoint should be a draft");
        assert_eq!(draft.gender, Gender::Unknown);
        assert_eq!(draft.life_status, LifeStatus::Unknown);
        assert!(!draft.optional_open);
        let raw = draft.read_raw(cx);
        assert_eq!(raw.name, "");
        assert_eq!(raw.aliases, "");
        assert_eq!(raw.birth, "");
        assert_eq!(raw.death, "");
        assert_eq!(raw.notes, "");
    })
    .unwrap();
    cx.update(|window, cx| window.input("李奶奶", cx));

    // Expanding "补充资料" must reveal the optional fields and keep the values
    // in the same inline draft.
    let more = cx
        .debug_bounds("hit-draft-more-ParentParent")
        .expect("more-details toggle should render")
        .center();
    cx.simulate_click(more, Modifiers::default());
    draw(&view, cx);
    assert!(
        view.read_with(cx, |app, cx| {
            let Some(FormState::Parent(form)) = app.form.as_ref() else {
                panic!("parent form should remain open");
            };
            let draft = form.new_parent.as_ref().unwrap();
            assert!(draft.optional_open);
            assert_eq!(draft.death.read(cx).value(), "");
            assert_eq!(draft.aliases.read(cx).value(), "");
            assert_eq!(draft.notes.read(cx).value(), "");
            true
        })
        .unwrap()
    );

    // Gender and life status are chosen through the real inline chips.
    let female = cx
        .debug_bounds("hit-draft-gender-ParentParent-female")
        .expect("draft gender chip should render")
        .center();
    cx.simulate_click(female, Modifiers::default());
    draw(&view, cx);
    let deceased = cx
        .debug_bounds("hit-draft-life-ParentParent-deceased")
        .expect("draft life-status chip should render")
        .center();
    cx.simulate_click(deceased, Modifiers::default());
    draw(&view, cx);
    view.read_with(cx, |app, _| {
        let Some(FormState::Parent(form)) = app.form.as_ref() else {
            panic!("parent draft should remain active");
        };
        let draft = form.new_parent.as_ref().unwrap();
        assert_eq!(draft.gender, Gender::Female);
        assert_eq!(draft.life_status, LifeStatus::Deceased);
    })
    .unwrap();

    view.update_in(cx, |app, window, cx| {
        let draft = app
            .draft_for_field_mut(PersonField::ParentParent)
            .expect("parent draft should exist while editing");
        draft
            .birth
            .update(cx, |input, cx| input.set_value("1965-13", window, cx));
        draft
            .death
            .update(cx, |input, cx| input.set_value("2024-03-12", window, cx));
        draft
            .aliases
            .update(cx, |input, cx| input.set_value("阿四，李老师", window, cx));
        draft
            .notes
            .update(cx, |input, cx| input.set_value("  退休教师  ", window, cx));
    })
    .unwrap();
    draw(&view, cx);

    // An invalid optional birth date rejects the whole draft: no person is
    // created, the form stays open, and all typed data is retained.
    cx.update(|window, cx| window.click("form-save", cx));
    draw(&view, cx);
    view.read_with(cx, |app, cx| {
        let Some(FormState::Parent(form)) = app.form.as_ref() else {
            panic!("invalid birth date must keep the form open");
        };
        assert!(!app.form_submitting);
        let error = app.form_error.as_deref().expect("date error should be shown");
        assert!(error.contains("出生日期"), "unexpected error: {error}");
        let draft = form.new_parent.as_ref().unwrap();
        let raw = draft.read_raw(cx);
        assert_eq!(raw.name, "李奶奶");
        assert_eq!(raw.gender, Gender::Female);
        assert_eq!(raw.life_status, LifeStatus::Deceased);
        assert_eq!(raw.birth, "1965-13");
        assert_eq!(raw.death, "2024-03-12");
        assert_eq!(raw.aliases, "阿四，李老师");
        assert_eq!(raw.notes, "  退休教师  ");
        let library = app.library().unwrap();
        assert_eq!(
            library.people.len(),
            1,
            "the invalid draft must not create a person"
        );
        assert_eq!(library.parent_facts.len(), 0);
    })
    .unwrap();

    // Fixing the date and collapsing "补充资料" still submits the retained
    // optional values together with the parent relationship.
    view.update_in(cx, |app, window, cx| {
        let draft = app.draft_for_field_mut(PersonField::ParentParent).unwrap();
        draft
            .birth
            .update(cx, |input, cx| input.set_value("1965-06", window, cx));
    })
    .unwrap();
    draw(&view, cx);
    let more = cx
        .debug_bounds("hit-draft-more-ParentParent")
        .expect("more-details toggle should remain clickable after validation error")
        .center();
    cx.simulate_click(more, Modifiers::default());
    draw(&view, cx);
    assert!(
        view.read_with(cx, |app, _| {
            let Some(FormState::Parent(form)) = app.form.as_ref() else {
                panic!("parent form should remain open");
            };
            !form.new_parent.as_ref().unwrap().optional_open
        })
        .unwrap()
    );
    cx.update(|window, cx| window.click("form-save", cx));
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            !app.form_submitting
                && app.form.is_none()
                && app
                    .library()
                    .is_some_and(|library| library.people.len() == 2 && library.parent_facts.len() == 1)
        }),
        "corrected optional profile data should save with the new parent; error: {:?}",
        view.read_with(cx, |app, _| app.form_error.clone()).unwrap()
    );
    let parent_id = view
        .read_with(cx, |app, _| {
            let library = app.library().unwrap();
            let parent = library
                .people
                .values()
                .find(|person| person.name == "李奶奶")
                .expect("new parent should be stored");
            assert_eq!(parent.gender, Gender::Female);
            assert_eq!(parent.life_status, LifeStatus::Deceased);
            assert_eq!(
                parent.birth_date.map(|date| date.to_string()).as_deref(),
                Some("1965-06")
            );
            assert_eq!(
                parent.death_date.map(|date| date.to_string()).as_deref(),
                Some("2024-03-12")
            );
            assert_eq!(parent.aliases, vec!["阿四", "李老师"]);
            assert_eq!(parent.notes, "退休教师");
            let fact = library.parent_facts.values().next().unwrap();
            assert_eq!(fact.parent, parent.id);
            assert_eq!(fact.child, anchor);
            assert_eq!(app.selection, Selection::Person(anchor));
            parent.id
        })
        .unwrap();
    assert!(wait_layout(&view, cx));
    assert!(
        view.read_with(cx, |app, _| {
            app.positions.len() == 2 && app.positions.contains_key(&parent_id)
        })
        .unwrap()
    );
    draw(&view, cx);
}

#[gpui_kit::test]
fn parent_form_adds_two_parents_optional_partner_and_completes_single_parent(cx: &mut TestAppContext) {
    use relgraph_store::{StoreEvent, StoreRequest};

    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("两位父母.relgraph");
    let client = relgraph_store::spawn_surreal_worker();
    client
        .send(StoreRequest::Create {
            id: 1,
            path: path.clone(),
            title: "两位父母测试".to_owned(),
        })
        .unwrap();
    assert!(matches!(
        wait_store(&client, 1),
        StoreEvent::LibraryOpened { result: Ok(_), .. }
    ));
    client
        .send(StoreRequest::Apply {
            id: 2,
            command: Command::CreatePerson(named_person("男A")),
        })
        .unwrap();
    let a = match wait_store(&client, 2) {
        StoreEvent::CommandApplied {
            result: Ok(outcome), ..
        } => outcome.library.people.values().next().unwrap().id,
        other => panic!("seed A failed: {other:?}"),
    };
    client
        .send(StoreRequest::Apply {
            id: 3,
            command: Command::CreatePerson(named_person("小D")),
        })
        .unwrap();
    let d = match wait_store(&client, 3) {
        StoreEvent::CommandApplied {
            result: Ok(outcome), ..
        } => {
            outcome
                .library
                .people
                .values()
                .find(|person| person.name == "小D")
                .unwrap()
                .id
        }
        other => panic!("seed D failed: {other:?}"),
    };
    client
        .send(StoreRequest::Apply {
            id: 4,
            command: Command::CreateParent(ParentInput {
                parent: a,
                child: d,
                nature: ParentNature::Biological,
                note: "已有单亲".into(),
            }),
        })
        .unwrap();
    assert!(matches!(
        wait_store(&client, 4),
        StoreEvent::CommandApplied { result: Ok(_), .. }
    ));
    drop(client);

    let (view, cx) = cx.add_window_view(|window, cx| {
        RelGraphApp::new_with_settings(window, cx, AppSettings::default(), false)
    });
    cx.simulate_resize(size(px(1440.), px(1320.)));
    draw(&view, cx);
    view.update(cx, |app, cx| app.open_library_path(path.clone(), cx))
        .unwrap();
    assert!(wait_until(&view, cx, Duration::from_secs(30), |app| {
        app.library.is_some() && !app.has_pending_open()
    }));
    assert!(wait_layout(&view, cx));
    draw(&view, cx);
    view.update_in(cx, |app, window, cx| {
        assert!(app.request(ProtectedAction::SelectPerson(a), window, cx));
    })
    .unwrap();
    draw(&view, cx);

    // From A's "＋ 子女": parent one is prefilled with A, the child draft is
    // focused, and "添加另一位父母" opens a second focused draft for B.
    let child_entry = cx
        .debug_bounds("hit-quick-add-child")
        .expect("quick-add child entry should render")
        .center();
    cx.simulate_click(child_entry, Modifiers::default());
    draw(&view, cx);
    view.read_with(cx, |app, _| {
        let Some(FormState::Parent(form)) = app.form.as_ref() else {
            panic!("quick-add child should open a parent form");
        };
        assert_eq!(form.parent, Some(a));
        assert!(form.new_parent.is_none());
        assert_eq!(form.child, None);
        assert!(form.new_child.is_some());
        assert_eq!(form.second_parent, None);
        assert!(form.new_second_parent.is_none());
        assert!(!form.add_partner);
        assert!(!form.existing_parent_locked);
    })
    .unwrap();
    cx.update(|window, cx| window.input("小C", cx));
    cx.update(|window, cx| window.click("parent-add-second", cx));
    draw(&view, cx);
    view.read_with(cx, |app, cx| {
        let Some(FormState::Parent(form)) = app.form.as_ref() else {
            panic!("parent form should stay open after adding a second parent");
        };
        assert_eq!(form.parent, Some(a));
        assert!(form.new_child.is_some());
        assert_eq!(form.second_parent, None);
        assert!(form.new_second_parent.is_some());
        assert_eq!(form.new_child.as_ref().unwrap().name.read(cx).value(), "小C");
    })
    .unwrap();
    cx.update(|window, cx| window.click("parent-remove-second", cx));
    draw(&view, cx);
    view.read_with(cx, |app, _| {
        let Some(FormState::Parent(form)) = app.form.as_ref() else {
            panic!("parent form should stay open after removing the optional second slot");
        };
        assert_eq!(form.parent, Some(a));
        assert_eq!(form.second_parent, None);
        assert!(form.new_second_parent.is_none());
        assert!(!form.add_partner);
        assert!(form.new_child.is_some());
    })
    .unwrap();
    cx.update(|window, cx| window.click("parent-add-second", cx));
    draw(&view, cx);
    view.read_with(cx, |app, cx| {
        let Some(FormState::Parent(form)) = app.form.as_ref() else {
            panic!("parent form should stay open after re-adding the second slot");
        };
        assert!(form.new_second_parent.is_some());
        assert_eq!(form.new_child.as_ref().unwrap().name.read(cx).value(), "小C");
    })
    .unwrap();
    cx.update(|window, cx| window.input("女B", cx));
    let partner_toggle = cx
        .debug_bounds("hit-parent-add-partner")
        .expect("optional partner checkbox should render with a second parent")
        .center();
    cx.simulate_click(partner_toggle, Modifiers::default());
    draw(&view, cx);
    view.read_with(cx, |app, cx| {
        let Some(FormState::Parent(form)) = app.form.as_ref() else {
            panic!("parent form should remain open");
        };
        assert!(form.add_partner);
        assert_eq!(form.new_child.as_ref().unwrap().name.read(cx).value(), "小C");
        assert_eq!(
            form.new_second_parent.as_ref().unwrap().name.read(cx).value(),
            "女B"
        );
    })
    .unwrap();
    cx.update(|window, cx| window.click("form-save", cx));
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            !app.form_submitting
                && app.form.is_none()
                && app.library().is_some_and(|library| {
                    library.people.len() == 4
                        && library.parent_facts.len() == 3
                        && library.partner_facts.len() == 1
                })
        }),
        "saving A, B and new C should commit both parent facts and the optional partner; error: {:?}",
        view.read_with(cx, |app, _| app.form_error.clone()).unwrap()
    );
    let (b, c) = view
        .read_with(cx, |app, _| {
            let library = app.library().unwrap();
            let b = library
                .people
                .values()
                .find(|person| person.name == "女B")
                .unwrap()
                .id;
            let c = library
                .people
                .values()
                .find(|person| person.name == "小C")
                .unwrap()
                .id;
            let c_parents: Vec<PersonId> = library
                .parent_facts
                .values()
                .filter(|fact| fact.child == c)
                .map(|fact| fact.parent)
                .collect();
            assert_eq!(c_parents.len(), 2);
            assert!(c_parents.contains(&a) && c_parents.contains(&b));
            let partner = library.partner_facts.values().next().unwrap();
            assert!((partner.a == a && partner.b == b) || (partner.a == b && partner.b == a));
            assert_eq!(app.selection, Selection::Person(c));
            (b, c)
        })
        .unwrap();
    assert!(wait_layout(&view, cx));
    assert!(
        view.read_with(cx, |app, _| {
            app.positions.len() == 4 && app.positions.contains_key(&b) && app.positions.contains_key(&c)
        })
        .unwrap()
    );
    draw(&view, cx);

    // D has exactly one recorded parent (A): the quick card offers the
    // completion shortcut, locks A and D, and only adds E as another parent
    // (plus the optional A–E partner) without duplicating A → D.
    view.update_in(cx, |app, window, cx| {
        assert!(app.request(ProtectedAction::SelectPerson(d), window, cx));
    })
    .unwrap();
    draw(&view, cx);
    cx.update(|window, cx| window.click("quick-complete-parent", cx));
    draw(&view, cx);
    view.read_with(cx, |app, _| {
        let Some(FormState::Parent(form)) = app.form.as_ref() else {
            panic!("completion shortcut should open the parent form");
        };
        assert!(form.existing_parent_locked);
        assert_eq!(form.parent, Some(a));
        assert_eq!(form.child, Some(d));
        assert!(form.new_parent.is_none() && form.new_child.is_none());
        assert!(form.new_second_parent.is_some());
        assert!(!form.add_partner);
    })
    .unwrap();
    assert!(
        cx.debug_bounds("locked-first-parent").is_some(),
        "existing first parent should be displayed as recorded and locked"
    );
    cx.update(|window, cx| window.input("女E", cx));
    let partner_toggle = cx
        .debug_bounds("hit-parent-add-partner")
        .expect("partner checkbox should render for completion")
        .center();
    cx.simulate_click(partner_toggle, Modifiers::default());
    draw(&view, cx);
    cx.update(|window, cx| window.click("form-save", cx));
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            !app.form_submitting
                && app.form.is_none()
                && app.library().is_some_and(|library| {
                    library.people.len() == 5
                        && library.parent_facts.len() == 4
                        && library.partner_facts.len() == 2
                })
        }),
        "completion should add E and A–E partner without duplicating A → D; error: {:?}",
        view.read_with(cx, |app, _| app.form_error.clone()).unwrap()
    );
    let e = view
        .read_with(cx, |app, _| {
            let library = app.library().unwrap();
            let e = library
                .people
                .values()
                .find(|person| person.name == "女E")
                .unwrap()
                .id;
            let d_parents: Vec<_> = library
                .parent_facts
                .values()
                .filter(|fact| fact.child == d)
                .collect();
            assert_eq!(d_parents.len(), 2, "existing A → D must remain a single fact");
            assert!(
                d_parents
                    .iter()
                    .any(|fact| fact.parent == a && fact.note == "已有单亲")
            );
            assert!(d_parents.iter().any(|fact| fact.parent == e));
            assert!(
                library
                    .partner_facts
                    .values()
                    .any(|fact| { (fact.a == a && fact.b == e) || (fact.a == e && fact.b == a) })
            );
            assert_eq!(app.selection, Selection::Person(d));
            e
        })
        .unwrap();
    assert!(wait_layout(&view, cx));
    assert!(
        view.read_with(cx, |app, _| {
            app.positions.len() == 5 && app.positions.contains_key(&e) && app.positions.contains_key(&d)
        })
        .unwrap()
    );
    draw(&view, cx);

    // Second parent can also be an existing person: create F from A's card,
    // choose existing B through the ParentSecond picker, and leave the partner
    // checkbox off so no extra partner fact is created.
    view.update_in(cx, |app, window, cx| {
        assert!(app.request(ProtectedAction::SelectPerson(a), window, cx));
    })
    .unwrap();
    draw(&view, cx);
    let child_entry = cx.debug_bounds("hit-quick-add-child").unwrap().center();
    cx.simulate_click(child_entry, Modifiers::default());
    draw(&view, cx);
    cx.update(|window, cx| window.input("小F", cx));
    cx.update(|window, cx| window.click("parent-add-second", cx));
    draw(&view, cx);
    cx.update(|window, cx| window.click("pick-existing-ParentSecond", cx));
    draw(&view, cx);
    assert!(
        view.read_with(cx, |app, _| matches!(
            &app.modal,
            Some(Modal::PickPerson {
                field: PersonField::ParentSecond,
                ..
            })
        ))
        .unwrap()
    );
    let row = cx
        .debug_bounds(Box::leak(format!("hit-picker-person-{b}").into_boxed_str()))
        .expect("existing second parent should be selectable")
        .center();
    cx.simulate_click(row, Modifiers::default());
    draw(&view, cx);
    view.read_with(cx, |app, _| {
        let Some(FormState::Parent(form)) = app.form.as_ref() else {
            panic!("parent form should remain open after choosing existing second parent");
        };
        assert_eq!(form.parent, Some(a));
        assert_eq!(form.second_parent, Some(b));
        assert!(form.new_second_parent.is_none());
        assert!(!form.add_partner);
        assert!(form.new_child.is_some());
    })
    .unwrap();
    cx.update(|window, cx| window.click("form-save", cx));
    assert!(
        wait_until(&view, cx, Duration::from_secs(30), |app| {
            !app.form_submitting
                && app.form.is_none()
                && app.library().is_some_and(|library| {
                    library.people.len() == 6
                        && library.parent_facts.len() == 6
                        && library.partner_facts.len() == 2
                })
        }),
        "saving existing second parent B with new child F should add two parent facts and no partner; error: {:?}",
        view.read_with(cx, |app, _| app.form_error.clone()).unwrap()
    );
    let f = view
        .read_with(cx, |app, _| {
            let library = app.library().unwrap();
            let f = library
                .people
                .values()
                .find(|person| person.name == "小F")
                .unwrap()
                .id;
            let f_parents: Vec<PersonId> = library
                .parent_facts
                .values()
                .filter(|fact| fact.child == f)
                .map(|fact| fact.parent)
                .collect();
            assert_eq!(f_parents.len(), 2);
            assert!(f_parents.contains(&a) && f_parents.contains(&b));
            assert_eq!(app.selection, Selection::Person(f));
            assert!(
                library
                    .parent_facts
                    .values()
                    .filter(|fact| fact.child == d)
                    .count()
                    == 2
            );
            assert!(library.partner_facts.len() == 2);
            f
        })
        .unwrap();
    assert!(wait_layout(&view, cx));
    assert!(
        view.read_with(cx, |app, _| {
            app.positions.len() == 6 && app.positions.contains_key(&f) && app.positions.contains_key(&c)
        })
        .unwrap()
    );
    draw(&view, cx);
}

#[gpui_kit::test]
fn relationship_network_is_compact_shows_full_names_and_hides_idle_edge_labels(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let temp = tempfile::tempdir().unwrap();
    let sample_root = temp.path().join("samples");
    let (view, cx) = cx.add_window_view(|window, cx| {
        RelGraphApp::new_with_settings(window, cx, AppSettings::default(), false)
    });
    view.update_in(cx, |app, _window, _cx| app.sample_root = sample_root)
        .unwrap();
    cx.simulate_resize(size(px(1440.), px(900.)));
    draw(&view, cx);
    cx.update(|window, cx| window.click("welcome-open-sample", cx));
    assert!(wait_until(&view, cx, Duration::from_secs(30), |app| {
        app.library.is_some() && !app.has_pending_open() && app.pending.is_empty()
    }));
    assert!(wait_layout(&view, cx));
    draw(&view, cx);

    view.update_in(cx, |app, _window, cx| {
        app.change_layout_kind(LayoutKind::Force, cx);
    })
    .unwrap();
    assert!(wait_layout(&view, cx));
    draw(&view, cx);

    let (scale, people, geometry) = view
        .read_with(cx, |app, _| {
            let geometry = app.geometry();
            let people: Vec<_> = app.library().unwrap().people.values().cloned().collect();
            (app.viewport.scale, people, geometry)
        })
        .unwrap();
    assert!(
        scale >= 0.55,
        "the 9-person relationship network should fit compactly, got {scale:.3}"
    );
    for (index, node) in geometry.nodes.iter().enumerate() {
        for other in &geometry.nodes[index + 1..] {
            assert!(
                node.center.distance(other.center) >= 110.0,
                "relationship-network nodes overlap: {:?} vs {:?}",
                node.center,
                other.center
            );
        }
    }
    let positions: std::collections::BTreeMap<PersonId, WorldPoint> =
        geometry.nodes.iter().map(|node| (node.id, node.center)).collect();
    let library = view
        .read_with(cx, |app, _| app.library().unwrap().clone())
        .unwrap();
    for fact in library.parent_facts.values() {
        assert!(
            positions[&fact.child].y > positions[&fact.parent].y + 65.0,
            "child should render below parent in the relationship network"
        );
    }
    for fact in library.partner_facts.values() {
        assert!(
            positions[&fact.a].distance(positions[&fact.b]) < 260.0,
            "partners should stay close in the relationship network"
        );
    }
    for person in &people {
        let selector: &'static str = Box::leak(format!("graph-name-{}", person.id).into_boxed_str());
        assert!(
            cx.debug_bounds(selector).is_some(),
            "full name label for {} should be visible at fit zoom",
            person.name
        );
    }
    for edge in &geometry.edges {
        let selector: &'static str =
            Box::leak(format!("graph-edge-label-{:?}-{}", edge.kind, edge.id).into_boxed_str());
        assert!(
            cx.debug_bounds(selector).is_none(),
            "idle relationship-network edges must not render label pills"
        );
    }

    let selected_edge = geometry
        .edges
        .iter()
        .find(|edge| edge.kind == EdgeKind::Partner)
        .expect("sample has a partner edge")
        .edge_ref();
    view.update_in(cx, |app, _window, cx| {
        app.change_selection(Selection::Edge(selected_edge), false, cx);
    })
    .unwrap();
    draw(&view, cx);
    let selected_label: &'static str =
        Box::leak(format!("graph-edge-label-{:?}-{}", selected_edge.kind, selected_edge.id).into_boxed_str());
    assert!(
        cx.debug_bounds(selected_label).is_some(),
        "the selected relationship should show its label"
    );
}
