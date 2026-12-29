use super::*;

#[test]
fn feature_registration() {
    use registry::{Command as Entry, Mark, Tool};
    let mut r = Registry::default();
    r.pane(doc::Tab::Extra("test.side".into()), "試験", |d, _| {
        d.state.playing = true
    });
    r.screen("test", "試験", |d, _| {
        assert!(d.state.playing);
        assert_eq!(d.editor.project().workspace.time, 2.);
        assert_eq!(d.selection().len(), 2);
        assert_eq!(d.state.groups.len(), 1)
    });
    r.tool(Tool {
        id: "test",
        name: "試験",
        key: Key::F,
        aliases: "",
        activate: |d| d.editor.workspace().time = 2.,
    });
    let cmd = |id, screen| Entry {
        id,
        name: "操作",
        screen: Some(screen),
        key: Some(KeyboardShortcut::new(Modifiers::NONE, Key::A)),
        run: |d| {
            d.state
                .groups
                .push(theo_core::Id(theo_core::Kind::Object, 1))
        },
    };
    r.command(cmd("a", "canvas"));
    r.command(cmd("b", "test"));
    r.validate();
    r.command(cmd("c", "test"));
    assert!(std::panic::catch_unwind(|| r.validate()).is_err());
    for (id, order) in [("front", 2), ("back", 1)] {
        r.mark(Mark {
            id,
            order,
            paint: |_, _, _| {},
            hit: |_, _, _| true,
            input: |d, _, g| d.status = format!("{g:?}"),
        });
    }
    assert_eq!(r.marks[0].id, "back");
    r.marks[0].input = |_, _, _| panic!("奥の印に入力が届いた");
    r.marks[1].hit = |_, rect, pos| rect.contains(pos);
    r.row_action("key", |d, _, row| {
        assert!(row.mixed);
        assert_eq!(row.source, "置いた値");
        d.set_row(row, theo_core::Value::Number(80.))
    });
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    d.add_layer();
    let ids: Vec<_> = d
        .editor
        .project()
        .layers()
        .iter()
        .map(|l| l.uid())
        .collect();
    d.select(ids);
    d.editor
        .manual(vec![theo_core::Op::Set(
            d.selection()[0].at("opacity"),
            theo_core::Value::Number(30.),
        )])
        .unwrap();
    d.activate(&r.tools[0]);
    (r.commands[0].run)(d);
    let row = d
        .rows()
        .into_iter()
        .find(|x| x.field.name == "opacity")
        .unwrap();
    let _ = Harness::builder().build_ui(|ui| {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(50.));
        let outside = pos2(100., 100.);
        assert!(d.marks(&r.marks, ui.painter(), rect, true, true, rect.center()));
        assert!(d.status.starts_with("Start"));
        assert!(d.marks(&r.marks, ui.painter(), rect, false, true, outside));
        assert!(d.status.starts_with("Move"));
        d.cancel();
        assert_eq!(d.status, "Cancel");
        assert!(!d.marks(&r.marks, ui.painter(), rect, false, false, outside));
        d.marks(&r.marks, ui.painter(), rect, true, true, rect.center());
        d.marks(&r.marks, ui.painter(), rect, false, false, outside);
        assert!(d.status.starts_with("End"));
        assert!(d.state.owner.is_none());
        (r.panes[0].draw)(d, ui);
        (r.screens[0].1)(d, ui);
        (r.actions[0].1)(d, ui, &row)
    });
    assert!(d.editor.project().layers().iter().all(|l| l.opacity == 80));
    d.history(true);
    assert_eq!(d.editor.project().layers()[0].opacity, 30);
}

#[test]
fn reopen_layers_after_loading_an_empty_layout_in_a_narrow_window() {
    let mut h = ready();
    h.set_size(vec2(860., 600.));
    let mut project = doc(&h).editor.project().clone();
    let empty = egui_dock::DockState::<doc::Tab>::new(Vec::new());
    project.workspace.layout = serde_json::json!({"dock": empty});
    h.state_mut().doc = Some(Doc::new(root(), project, false));
    h.step();
    let tab = doc::Tab::Layers;
    let path = doc(&h).dock.find_tab(&tab).unwrap();
    h.state_mut().doc.as_mut().unwrap().dock.remove_tab(path);
    h.step();
    command(&mut h, "レイヤーを表示");
    assert!(doc(&h).layer_rows_rect.is_positive());
    assert!(
        doc(&h)
            .layer_rows_rect
            .contains(h.get_by_label("レイヤー1").rect().center())
    );
}

#[test]
fn unavailable_pane_keeps_its_place() {
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    let tab = doc::Tab::Extra("missing".into());
    d.show_pane(tab.clone());
    let mut p = d.editor.project().clone();
    p.workspace.layout = serde_json::json!({"dock":d.dock});
    let mut restored = Doc::new(root(), p, false);
    assert!(restored.dock.find_tab(&tab).is_none());
    restored.show_pane(tab.clone());
    assert!(restored.dock.find_tab(&tab).is_some());
}

#[test]
fn registered_inputs_and_sample() {
    use incoming::{Input, Kind, Receiver, Target};
    let mut r = Registry::default();
    let mut h = harness(&root());
    r.sample(registry::Sample {
        name: "海岸",
        build: |name| Project::new(name.into(), 320, 200).map_err(String::from),
    });
    h.state_mut().copy_sample(&r.samples[0]).unwrap();
    wait(&mut h, |s| s.doc.is_some());
    let first = doc(&h).editor.project().project_id.clone();
    h.state_mut().leave(Exit::Home);
    wait(&mut h, |s| s.doc.is_none());
    h.state_mut().copy_sample(&r.samples[0]).unwrap();
    wait(&mut h, |s| s.doc.is_some());
    let d = h.state_mut().doc.as_mut().unwrap();
    assert_ne!(first, d.editor.project().project_id);
    assert_eq!(d.editor.project().name, "海岸 2");
    let dir = root();
    fs::write(dir.join("a.GLB"), triangle_glb()).unwrap();
    for file in ["a.mov", "a.png"] {
        fs::write(dir.join(file), file).unwrap();
    }
    for (kind, item) in [
        (Kind::Glb, Input::File(dir.join("a.GLB"))),
        (Kind::Video, Input::File(dir.join("a.mov"))),
        (Kind::Image, Input::File(dir.join("a.png"))),
        (Kind::Folder, Input::File(root())),
        (Kind::Text, Input::Text("abc".into())),
    ] {
        r.receiver(Receiver {
            target: Target::Screen("canvas"),
            kind,
            run: |d, item, pos| {
                assert_eq!(pos, pos2(1., 2.));
                if let Input::Text(s) = item {
                    assert_eq!(s, "abc")
                }
                d.status.push('受');
            },
        });
        assert!(r.route(d, &Target::Screen("canvas"), item, pos2(1., 2.)));
    }
    // 自動保存の完了通知が status を上書きする前に、受け取りを全件確認する。
    let start = Instant::now();
    let ctx = Context::default();
    while !d.jobs.is_empty() {
        assert!(start.elapsed() < Duration::from_secs(60));
        d.poll_jobs(&ctx);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(d.status.ends_with("受受受受受"), "{} {}", d.status, d.error);
    let image = Input::Image(Arc::new(ColorImage::filled([1, 1], Color32::WHITE)));
    if let Input::Image(i) = &image {
        assert_eq!(i.width(), 1);
    }
    assert!(!r.route(d, &Target::Pane(doc::Tab::Layers), image, Pos2::ZERO));
}
#[test]
fn registered_job_history_conflict_and_close() {
    use theo_core::{Id, Kind, Op, Value};
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    let id = Id(Kind::Layer, d.editor.project().workspace.selected);
    let original = d.editor.project().layers()[0].name.clone();
    let work = move |p: jobs::Progress| {
        p.report("名前を変更", Some(0.5));
        Ok(vec![Op::Set(id.at("name"), Value::Text("変更後".into()))])
    };
    d.start_job("変更", work);
    wait(&mut h, |s| s.doc.as_ref().unwrap().jobs.is_empty());
    assert_eq!(doc(&h).editor.project().layers()[0].name, "変更後");
    let d = h.state_mut().doc.as_mut().unwrap();
    d.history(true);
    assert_eq!(d.editor.project().layers()[0].name, original);
    d.start_job("変更", work);
    d.add_layer();
    wait(&mut h, |s| s.doc.as_ref().unwrap().jobs.is_empty());

    let d = h.state_mut().doc.as_mut().unwrap();
    assert_eq!(d.editor.project().layers()[0].name, "変更後");
    d.history(true);
    assert_eq!(d.editor.project().layers()[0].name, original);
    assert_eq!(d.editor.project().layers().len(), 2);
    let removed = d.editor.project().layers()[1].uid();
    d.start_job("削除済み", move |_| {
        Ok(vec![
            Op::Set(id.at("name"), Value::Text("途中".into())),
            Op::Set(removed.at("name"), Value::Text("消失".into())),
        ])
    });
    d.editor.workspace().selected = removed.1;
    d.edit(Edit::Delete);
    wait(&mut h, |s| s.doc.as_ref().unwrap().jobs.is_empty());
    assert!(!doc(&h).error.is_empty());
    assert!(
        doc(&h)
            .editor
            .project()
            .layers()
            .iter()
            .all(|layer| layer.uid() != removed)
    );
    assert_eq!(doc(&h).editor.project().layers()[0].name, original);
    let d = h.state_mut().doc.as_mut().unwrap();
    d.start_job("別作品", work);
    let mut other = ready();
    other.state_mut().doc.as_mut().unwrap().jobs = std::mem::take(&mut d.jobs);
    wait(&mut other, |s| s.doc.as_ref().unwrap().jobs.is_empty());
    assert!(doc(&other).error.contains("別の作品"));
    assert_eq!(doc(&h).editor.project().layers()[0].name, original);
    assert_eq!(doc(&other).editor.project().layers()[0].name, original);
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .start_job("失敗例", |_| Err("読み取れません".into()));
    wait(&mut h, |s| s.doc.as_ref().unwrap().jobs.is_empty());
    assert!(doc(&h).error.contains("読み取れません"));
    assert_eq!(doc(&h).editor.project().layers()[0].name, original);
    let (tx, rx) = std::sync::mpsc::channel();
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .start_job("待機", move |p| {
            while !p.cancelled() {
                std::thread::sleep(Duration::from_millis(5))
            }
            tx.send(()).unwrap();
            Ok(vec![])
        });
    h.state_mut().leave(Exit::Home);
    assert_eq!(h.state().dialog, Some(Dialog::Jobs));
    h.run_steps(4);
    click(&mut h, "処理を取りやめて閉じる");
    rx.recv_timeout(Duration::from_secs(60)).unwrap();
    wait(&mut h, |s| s.doc.is_none());
}

#[test]
fn registered_screen_sections_and_components() {
    use theo_core::{Id, Kind, Op, Value};
    let mut r = Registry::default();
    doc::register(&mut r);
    r.section(Kind::Layer, "見た目", &["opacity"]);
    r.screen("test", "資料", |_, _| {});
    let d = Doc::new(
        root(),
        Project::new("試験".into(), 320, 200).unwrap(),
        false,
    );
    let mut h = Harness::builder().with_context_setup(style).build_ui_state(
        move |ui, d: &mut Doc| {
            d.switch_screen(ui, &r);
            d.show_fields(ui, &r);
        },
        d,
    );
    h.get_by_label("見た目");
    assert!(h.query_by_label("置いた値").is_none());
    h.get_by_label("資料").click();
    h.run_steps(3);
    assert_eq!(h.state().screen_id(), "test");
    let row = registry::Row {
        field: theo_core::fields::lookup(&Id(Kind::Object, 1).at("size")).unwrap(),
        ids: vec![Id(Kind::Object, 1), Id(Kind::Object, 2)],
        value: Value::Vec3([1., 2., 3.]),
        mixed: true,
        different: [true, false, true, false],
        values: vec![Value::Vec3([1., 2., 3.]), Value::Vec3([4., 2., 5.])],
        source: "置いた値",
    };
    let ops = row.component_ops(0, 7.);
    assert!(matches!(&ops[0],Op::Set(_,Value::Vec3(v)) if *v==[7.,2.,3.]));
    assert!(matches!(&ops[1],Op::Set(_,Value::Vec3(v)) if *v==[7.,2.,5.]));
}
#[test]
fn registered_draft_drag() {
    let mut h = Harness::builder().with_context_setup(style).build_ui_state(
        |ui, s: &mut (i32, usize, Pos2)| {
            if registry::draft(
                ui,
                &mut s.0,
                |ui, v| {
                    let label = ui.label("数値");
                    let r = ui
                        .add(DragValue::new(v).speed(1.).range(0..=15))
                        .labelled_by(label.id);
                    s.2 = r.rect.center();
                    r
                },
                false,
            ) {
                s.1 += 1;
            }
        },
        (1, 0, Pos2::ZERO),
    );
    for cancel in [true, false] {
        let a = h.state().2;
        h.hover_at(a);
        h.step();
        h.drag_at(a);
        h.step();
        for x in [10., 20., 30.] {
            h.hover_at(a + vec2(x, 0.));
            h.step();
            assert_eq!(h.state().1, 0);
        }
        if cancel {
            h.key_press(Key::Escape);
            h.step();
        }
        h.drop_at(a + vec2(30., 0.));
        h.run_steps(3);
        assert_eq!(h.state().0, if cancel { 1 } else { 15 });
        assert_eq!(h.state().1, usize::from(!cancel));
    }
}

#[test]
fn registered_text_commit() {
    let mut h = Harness::builder().with_context_setup(style).build_ui_state(
        |ui, s: &mut (String, usize)| {
            let label = ui.label("名称");
            if registry::draft(
                ui,
                &mut s.0,
                |ui, v| ui.text_edit_singleline(v).labelled_by(label.id),
                false,
            ) {
                s.1 += 1;
            }
        },
        (String::new(), 0),
    );
    h.get_by_label("名称").click();
    h.run_steps(3);
    for t in ["A", "B"] {
        h.event(Event::Text(t.into()));
        h.step();
        assert_eq!(h.state().1, 0);
    }
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state(), &("AB".to_owned(), 1));
}

#[test]
fn registered_live_field_drag() {
    use theo_core::{Kind, Value};
    let mut r = Registry::default();
    r.section(Kind::Layer, "見た目", &["opacity"]);
    let mut setup = ready();
    let d = setup.state_mut().doc.take().unwrap();
    let mut h = Harness::builder()
        .with_context_setup(style)
        .with_size(vec2(900., 900.))
        .build_ui_state(
            move |ui, d: &mut Doc| {
                d.show_fields(ui, &r);
                d.finish_field_drag(ui.ctx());
            },
            d,
        );
    for cancel in [true, false] {
        let a = h.get_by_label("不透明度").rect().center();
        h.hover_at(a);
        h.step();
        h.drag_at(a);
        h.step();
        let mut last = 255;
        for dx in [12., 24., 36.] {
            h.hover_at(a - vec2(dx, 0.));
            h.step();
            let d = h.state_mut();
            let current = d.displayed().layers()[0].opacity;
            assert!(current < last, "{current} / {last} {}", d.error);
            last = current;
            let row = d
                .rows()
                .into_iter()
                .find(|r| r.field.name == "opacity")
                .unwrap();
            assert_eq!(row.value, Value::Number(f64::from(current)));
            assert_eq!(d.editor.project().layers()[0].opacity, 255);
            assert!(!d.editor.can_undo() && !d.needs_write);
        }
        let d = h.state_mut();
        if cancel {
            d.write(Mode::Save);
        }
        if cancel {
            h.key_press(Key::Escape);
            h.step();
            assert_eq!(h.state().displayed().layers()[0].opacity, 255);
            h.hover_at(a - vec2(45., 0.));
            h.step();
            assert!(!h.state().previewing());
        }
        h.drop_at(a - vec2(36., 0.));
        h.run_steps(3);
        let d = h.state_mut();
        assert!(!d.previewing());
        assert_eq!(
            d.editor.project().layers()[0].opacity,
            if cancel { 255 } else { last }
        );
        if !cancel {
            d.history(true);
        }
        assert!(!d.editor.can_undo());
        assert_eq!(d.editor.project().layers()[0].opacity, 255);
        let start = Instant::now();
        while d.waiting() {
            assert!(start.elapsed() < Duration::from_secs(60));
            d.poll(&Context::default());
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(storage::open(&d.path).unwrap().layers()[0].opacity, 255);
    }
}
#[test]
fn leaving_a_field_keeps_the_last_opacity_and_allows_undo() {
    use theo_core::{Op, Value};
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    let id = d.editor.project().layers()[0].uid();
    d.preview_ops(vec![Op::Set(id.at("opacity"), Value::Number(90.))]);
    d.visit("compare");
    assert_eq!(d.editor.project().layers()[0].opacity, 90);
    d.history(true);
    assert_eq!(d.editor.project().layers()[0].opacity, 255);
}

#[test]
fn closing_during_a_field_drag_resumes_with_the_visible_opacity() {
    use theo_core::{Op, Value};
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    let path = d.path.clone();
    let id = d.editor.project().layers()[0].uid();
    d.preview_ops(vec![Op::Set(id.at("opacity"), Value::Number(82.))]);
    d.flush(None);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    assert_eq!(
        storage::resume(&path).unwrap().project.layers()[0].opacity,
        82
    );
}

#[test]
fn registered_preview_components() {
    use theo_core::{Op, Value};
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    d.add_layer();
    let ids: Vec<_> = d
        .editor
        .project()
        .layers()
        .iter()
        .map(|l| l.uid())
        .collect();
    d.select(ids.clone());
    d.editor
        .manual(vec![Op::Set(
            ids[1].at("color"),
            Value::Color([0.1, 0.2, 0.3, 0.4]),
        )])
        .unwrap();
    let colors = |d: &mut Doc| {
        d.rows()
            .into_iter()
            .find(|r| r.field.name == "color")
            .unwrap()
    };
    let before = colors(d);
    for x in [0.5, 0.7] {
        d.preview_ops(before.component_ops(0, x));
        assert_eq!(
            colors(d).values,
            vec![
                Value::Color([x, 1., 1., 1.]),
                Value::Color([x, 0.2, 0.3, 0.4])
            ]
        );
    }
    d.cancel_preview();
    assert_eq!(colors(d).values, before.values);
    d.preview_ops(before.component_ops(0, 0.6));
    d.commit_preview();
    assert_eq!(colors(d).values[1], Value::Color([0.6, 0.2, 0.3, 0.4]));
    d.history(true);
    assert_eq!(colors(d).values, before.values);
}
#[test]
fn registered_drop_assets_while_editing() {
    use incoming::{Input, Kind, Receiver, Target};
    use std::io::Read;
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    let mut r = Registry::default();
    let target = Target::Screen("canvas");
    let a = root().join("同名.mov");
    let b = root().join("同名.mov");
    fs::write(&a, b"abc").unwrap();
    fs::write(&b, b"def").unwrap();
    let layers = Target::Pane(doc::Tab::Layers);
    assert!(!r.route(d, &layers, Input::File(a.clone()), Pos2::ZERO));
    assert!(d.jobs.is_empty());
    r.receiver(Receiver {
        kind: Kind::Video,
        target: Target::Screen("canvas"),
        run: |d, item, _| {
            let Input::Asset(id) = item else {
                panic!("取り込み前に通知")
            };
            d.editor.project().asset_file(id).unwrap();
            d.state.groups.push(id);
        },
    });
    for file in [&a, &b, &a] {
        assert!(r.route(d, &target, Input::File(file.clone()), Pos2::ZERO));
    }
    d.add_layer();
    wait(&mut h, |s| s.doc.as_ref().unwrap().jobs.is_empty());
    let ids = doc(&h).state.groups.clone();
    assert_eq!(ids.len(), 3, "{}", doc(&h).error);
    assert_ne!(ids[0], ids[1]);
    assert_ne!(ids[1], ids[2]);
    ctrl(&mut h, Key::S);
    idle(&mut h);
    let p = storage::open(&doc(&h).path).unwrap();
    assert_eq!(p.layers().len(), 2);
    assert!(p.asset_issues().is_empty());
    let mut contents = vec![];
    for id in ids {
        let mut data = String::new();
        p.asset_file(id)
            .unwrap()
            .open_verified()
            .unwrap()
            .read_to_string(&mut data)
            .unwrap();
        contents.push(data);
    }
    contents.sort();
    assert_eq!(contents, ["abc", "abc", "def"]);
}

#[test]
fn hiding_a_number_before_enter_keeps_the_typed_percentage() {
    let mut r = Registry::default();
    r.section(theo_core::Kind::Layer, "見た目", &["opacity"]);
    let d = ready().state_mut().doc.take().unwrap();
    let mut h = Harness::builder().with_context_setup(style).build_ui_state(
        move |ui, d: &mut Doc| {
            if d.screen_id() == "canvas" {
                d.show_fields(ui, &r);
            }
            d.finish_field_drag(ui.ctx());
        },
        d,
    );
    h.get_by_label("不透明度").click();
    h.run();
    h.event(Event::Text("40".into()));
    h.step();
    let d = h.state_mut();
    d.visit("compare");
    assert_eq!(d.editor.project().layers()[0].opacity, 102);
    d.history(true);
    assert_eq!(d.editor.project().layers()[0].opacity, 255);
}
