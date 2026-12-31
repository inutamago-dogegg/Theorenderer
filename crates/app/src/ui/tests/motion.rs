use super::*;
use theo_core::{Curve, Id as Target, Item, Kind, Op, Value};

#[test]
fn play_then_export_the_stopped_frame_from_a_blank_picture() {
    let path = root();
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/play");
    fs::create_dir_all(&out).unwrap();
    let state = p0::screen_state();
    let mut h = Harness::builder()
        .with_step_dt(1. / 30.)
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            state.clone(),
        ))
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(path.join("config"), path.join("projects"), Some(state)),
        );
    h.state_mut().capture_location = true;
    h.step();
    click(&mut h, "新しい作品");
    h.event(Event::Text("動く球".into()));
    h.state_mut().width = 160;
    h.state_mut().height = 100;
    h.run_steps(4);
    click(&mut h, "「動く球」を作成");
    wait(&mut h, |s| s.doc.is_some());
    key(&mut h, Key::W);
    click(&mut h, "追加");
    click(&mut h, "球");
    let height = doc(&h).selection()[0].at("position.y");
    click(&mut h, "タイムライン");
    click(&mut h, "高さのキーを足す");
    for _ in 0..15 {
        h.key_press(Key::ArrowRight);
        h.step();
    }
    let at = h.get_by_label("高さ").rect().center();
    drag(&mut h, at, at + vec2(14., 0.));
    assert_eq!(doc(&h).editor.project().keys(&height).len(), 2);
    key(&mut h, Key::Home);
    drawing::save_for_reopen(&mut h);
    for (w, ht) in [(1280., 800.), (860., 600.)] {
        h.set_size(vec2(w, ht));
        h.hover_at(pos2(1., 1.));
        h.state_mut().doc.as_mut().unwrap().saved_at = "2026/01/01 09:00".into();
        h.run_steps(4);
        let play = h.get_by_label("再生").rect();
        assert!(
            play.is_positive() && Rect::from_min_size(Pos2::ZERO, vec2(w, ht)).contains_rect(play)
        );
        drain(&h);
        h.render()
            .unwrap()
            .save(out.join(format!("play-{w}.png")))
            .unwrap();
    }
    click(&mut h, "再生");
    assert!(doc(&h).state.playing);
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().editor.project().workspace.time > 0.
    });
    click(&mut h, "停止");
    assert!(!doc(&h).state.playing);
    let time = doc(&h).editor.project().workspace.time;
    h.set_size(vec2(1280., 800.));
    h.run_steps(4);
    assert_eq!(doc(&h).editor.project().workspace.time, time);
    let dir = doc(&h).path.clone();
    let saved = storage::open(&dir).unwrap();
    let renderer = render::Renderer::new().unwrap();
    let expected = renderer.frame(&saved, time).unwrap();
    assert!(expected != renderer.frame(&saved, 0.).unwrap());
    click(&mut h, "書き出す");
    click(&mut h, "一枚");
    click(&mut h, "書き出す");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().export.label() == "書き出し完了"
    });
    let image = image::open(exported_still(&dir)).unwrap();
    assert!(image.into_rgba8().into_raw() == expected);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().keys(&height).len(), 1);
}

// 揺れを途中で見直し、元を変えて固定し直し、手で直した位置を一枚に残す。
#[test]
fn freeze_spring_edit_one_key_and_export() {
    use theo_core::eval::dynamics::range;
    let path = root();
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/motion-fixed");
    fs::create_dir_all(&out).unwrap();
    let id = Target(Kind::Node, 1);
    let ball = Target(Kind::Object, 1);
    let addr = id.at("fixedValue");
    for (w, height) in [(1280., 800.), (860., 600.)] {
        let state = p0::screen_state();
        let mut app = Studio::new(
            path.join(format!("config{w}")),
            path.clone(),
            Some(state.clone()),
        );
        let dir = path.join(format!("揺れ{w}"));
        let mut d = Doc::new(
            dir.clone(),
            Project::new("揺れ".into(), 160, 100).unwrap(),
            false,
        );
        let stage = d.editor.project().selected_stage();
        ball_scene(&mut d, ball, stage);
        d.editor
            .manual(vec![
                Op::Create(
                    Item::new(id, Some(stage))
                        .with("op", Value::Choice("spring".into()))
                        .with("input", Value::Number(1.)),
                ),
                Op::Create(
                    Item::new(Target(Kind::Wire, 1), Some(stage))
                        .with("from", Value::Address(id.at("out")))
                        .with("to", Value::Address(ball.at("position.x"))),
                ),
                Op::Set(stage.at("duration"), Value::Time(1.0.into())),
            ])
            .unwrap();
        storage::Writer::new(dir.clone())
            .submit(d.editor.project(), Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        app.open(dir.clone());
        let mut h = Harness::builder()
            .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                state.clone(),
            ))
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(vec2(w, height))
            .build_ui_state(studio_ui, app);
        h.step();
        click(&mut h, "タイムライン");
        crate::ui::motion::seek(h.state_mut().doc.as_mut().unwrap(), 0.5);
        h.step();
        let menu = |h: &mut H| {
            h.get_by_label("揺れ 1").click_secondary();
            h.run_steps(3);
        };
        if w > 1000. {
            // 計算の受け取り前に入力を変えても、前の揺れで固定されない。
            let d = h.state_mut().doc.as_mut().unwrap();
            crate::ui::motion::fixed::start(d, id);
            d.apply_ops(vec![Op::Set(id.at("input"), Value::Number(2.))]);
            h.step();
            let until = Instant::now() + Duration::from_secs(5);
            while h.query_by_label("中止").is_some() {
                assert!(Instant::now() < until);
                h.step();
            }
            assert!(
                range::status(doc(&h).editor.project(), id)
                    .unwrap()
                    .is_none()
            );
        }
        menu(&mut h);
        click(&mut h, "固定");
        wait(&mut h, |s| {
            range::status(s.doc.as_ref().unwrap().editor.project(), id)
                .unwrap()
                .is_some()
        });
        let d = h.state_mut().doc.as_mut().unwrap();
        d.apply_ops(vec![Op::Set(id.at("input"), Value::Number(-1.))]);
        assert!(
            range::status(d.editor.project(), id)
                .unwrap()
                .unwrap()
                .stale
        );
        d.saved_at = "2026/01/01 09:00".into();
        h.hover_at(pos2(1., 1.));
        h.step();
        drain(&h);
        h.render()
            .unwrap()
            .save(out.join(format!("spring-{w}.png")))
            .unwrap();
        click(&mut h, "揺れ 1");
        wait(&mut h, |s| {
            range::status(s.doc.as_ref().unwrap().editor.project(), id)
                .unwrap()
                .is_some_and(|v| !v.stale)
        });
        if w < 1000. {
            continue;
        }
        {
            let rect = h.get_by_label("揺れ 1").rect();
            let edge = rect.left_center() + vec2(rect.width() * 59. / 60., 0.);
            h.hover_at(edge);
            h.step();
            h.drag_at(edge);
            h.step();
            h.hover_at(edge + (rect.center() - edge) * 0.5);
            h.step();
            // 離した直後にカーソルが消えても、最後の座標で範囲を決める。
            h.input_mut().events.extend([
                Event::PointerButton {
                    pos: rect.center(),
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
                Event::PointerGone,
            ]);
            h.step();
            wait(&mut h, |s| {
                range::status(s.doc.as_ref().unwrap().editor.project(), id)
                    .unwrap()
                    .is_some_and(|v| (29..=30).contains(&v.range.end))
            });
            crate::ui::motion::fixed::start(h.state_mut().doc.as_mut().unwrap(), id);
            wait(&mut h, |s| {
                range::status(s.doc.as_ref().unwrap().editor.project(), id)
                    .unwrap()
                    .is_some_and(|v| v.range.end == theo_core::eval::dynamics::HZ as usize - 1)
            });
        }
        menu(&mut h);
        click(&mut h, "キーにする");
        let count = doc(&h).displayed().keys(&addr).len();
        assert!(count > 2);
        assert!(doc(&h).editor.project().keys(&addr).is_empty());
        click(&mut h, "キーにする");
        let d = h.state_mut().doc.as_mut().unwrap();
        assert_eq!(d.editor.project().keys(&addr).len(), count);
        let value = |h: &H| {
            let p = doc(h).editor.project();
            theo_core::evaluate(p, stage, 0.5.into(), &mut Default::default())
                .unwrap()
                .values[&id.at("out")]
                .value
                .number()
                .unwrap()
        };
        let before = value(&h);
        let at = h.get_by_label("揺れ 1").rect().center() + vec2(0., 25.);
        h.hover_at(at);
        h.step();
        h.drag_at(at);
        h.step();
        h.drop_at(at);
        let start = Instant::now();
        while h.query_by_label("キーの位置").is_none() {
            assert!(start.elapsed() < Duration::from_secs(5));
            h.step();
        }
        let handle = h.get_by_label("キーの位置").rect().center();
        drag(&mut h, handle, handle + vec2(55., 0.));
        let edited = value(&h);
        assert_ne!(edited, before);
        menu(&mut h);
        click(&mut h, "固定した動きに戻す");
        assert_eq!(value(&h), before);
        menu(&mut h);
        click(&mut h, "キーを使う");
        assert_eq!(value(&h), edited);
        menu(&mut h);
        click(&mut h, "固定を外す");
        let p = doc(&h).editor.project();
        assert!(range::status(p, id).unwrap().is_none());
        assert_eq!(p.keys(&addr).len(), count);
        command(&mut h, "固定　揺れ 1");
        wait(&mut h, |s| {
            range::status(s.doc.as_ref().unwrap().editor.project(), id)
                .unwrap()
                .is_some()
        });
        menu(&mut h);
        click(&mut h, "キーを使う");
        assert_eq!(value(&h), edited);
        let p = doc(&h).editor.project();
        let expected = render::Renderer::new()
            .unwrap()
            .frame_at(p, stage, 0.5.into())
            .unwrap();
        click(&mut h, "書き出す");
        click(&mut h, "一枚");
        click(&mut h, "書き出す");
        wait(&mut h, |s| {
            s.doc.as_ref().unwrap().export.label() == "書き出し完了"
        });
        let image = image::open(
            dir.join("書き出し/作品-001")
                .join(format!("{}.png", doc(&h).editor.project().name)),
        )
        .unwrap()
        .into_rgba8();
        assert!(image.into_raw() == expected);
        let d = h.state_mut().doc.as_mut().unwrap();
        let ops = range::use_keys(d.editor.project(), id, false).unwrap();
        d.apply_ops(ops);
        check_motion_variant(&mut h, 0.5);
    }
}
fn quick_drag(h: &mut H, a: Pos2, b: Pos2) {
    h.hover_at(a);
    h.step();
    h.drag_at(a);
    h.step();
    h.hover_at(a + (b - a) * 0.5);
    h.step();
    h.drop_at(b);
    h.step();
}

pub(super) fn drag(h: &mut H, a: Pos2, b: Pos2) {
    h.hover_at(a);
    h.step();
    h.drag_at(a);
    h.step();
    h.hover_at(a + (b - a) * 0.5);
    h.step();
    h.hover_at(b);
    h.run_steps(2);
    h.drop_at(b);
    h.run_steps(3)
}
fn ball_scene(d: &mut Doc, id: Target, stage: Target) {
    use theo_core::{Content, Layer};
    let cam = Target(Kind::Camera, 1);
    d.editor
        .manual(vec![
            Op::Create(Item::new(cam, Some(stage)).with("position.z", Value::Number(8.))),
            Op::Set(stage.at("camera"), Value::Ref(Some(cam))),
            Op::Create(
                Item::new(id, Some(stage))
                    .with("name", Value::Text("球".into()))
                    .with("shape", Value::Choice("sphere".into()))
                    .with("size", Value::Vec3([1.5; 3])),
            ),
            Op::Layer(
                Box::new(Layer::screen(2, stage, "3D".into(), Content::Scene3D)),
                1,
            ),
        ])
        .unwrap();
}

fn delete_selected_keys(h: &mut H) {
    // 物の「削除」と区別し、キーの「コピー」と同じグループから選ぶ。
    let tools = h.get_by_label("コピー").parent().unwrap();
    tools.get_by_label("削除").click();
    h.run_steps(4);
}

#[test]
fn first_height_key_from_empty_value_timeline() {
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    let id = Target(Kind::Object, 1);
    let stage = d.editor.project().selected_stage();
    ball_scene(d, id, stage);
    d.select([id]);
    click(&mut h, "タイムライン");
    click(&mut h, "値");
    click(&mut h, "高さにキーを追加");
    assert!(h.query_by_label("左右にキーを追加").is_none());
    let p = doc(&h).editor.project();
    let keys = p.keys(&id.at("position.y"));
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].time.seconds(), p.workspace.time);
    // 高さを残したまま、別の項目にも今の値で動きを付ける。
    click(&mut h, "動きを追加");
    click(&mut h, "球　左右");
    let p = doc(&h).editor.project();
    assert_eq!(p.keys(&id.at("position.y")).len(), 1);
    assert_eq!(p.keys(&id.at("position.x")).len(), 1);
}

#[test]
fn motion_screen() {
    let path = root();
    let make_state = || {
        egui_kittest::wgpu::create_render_state(setup(), egui_wgpu::RendererOptions::PREDICTABLE)
    };
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/motion");
    fs::create_dir_all(&dir).unwrap();
    for (w, height) in [(1280., 800.), (960., 600.)] {
        let state = make_state();
        let mut app = Studio::new(
            path.join(format!("config{w}")),
            path.clone(),
            Some(state.clone()),
        );
        let p = Project::new("朝の光".into(), 320, 200).unwrap();
        let mut d = Doc::new(path.join(format!("朝の光{w}")), p, false);
        let id = Target(Kind::Object, 1);
        let a = id.at("position.y");
        let stage = d.editor.project().selected_stage();
        ball_scene(&mut d, id, stage);
        let project = d.editor.project().clone();
        let project_path = path.join(format!("saved{w}"));
        storage::Writer::new(project_path.clone())
            .submit(&project, Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        app.open(project_path);
        app.doc.as_mut().unwrap().select([id]);
        let mut h = Harness::builder()
            .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                state.clone(),
            ))
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(vec2(w, height))
            .build_ui_state(studio_ui, app);
        h.run_steps(5);
        click(&mut h, "タイムライン");
        let save = |h: &mut H, tag: &str| {
            h.state_mut().doc.as_mut().unwrap().saved_at = "2026/01/01 09:00".into();
            h.step();
            drain(h);
            h.render()
                .unwrap()
                .save(dir.join(format!("{tag}-{w}.png")))
                .unwrap()
        };
        save(&mut h, "settings");
        click(&mut h, "値");
        save(&mut h, "curve-empty");
        let record = "高さのキーを足す";
        h.get_by_label(record).scroll_to_me();
        h.run_steps(15);
        h.get_by_label(record).hover();
        h.run_steps(2);
        let button = h.get_by_label(record).rect();
        let clip = doc(&h).height_record_clip;
        assert!(
            clip.contains(button.center()),
            "{w}×{height} 高さの記録ボタン {button:?} 設定欄 {clip:?}"
        );
        click(&mut h, record);
        assert_eq!(
            doc(&h).editor.project().keys(&a).len(),
            1,
            "{w}×{height} 高さの記録開始時 {button:?}: {}",
            doc(&h).error
        );
        key(&mut h, Key::End);
        save(&mut h, "record");
        click(&mut h, "値");
        save(&mut h, "curve-one-key");
        click(&mut h, "キー");
        let at = h.get_by_label("高さ").rect().center();
        drag(&mut h, at, at + vec2(20., 0.));
        assert_eq!(
            doc(&h).editor.project().keys(&a).len(),
            2,
            "{}",
            doc(&h).error
        );
        assert!(
            doc(&h)
                .editor
                .project()
                .keys(&id.at("position.x"))
                .is_empty()
        );
        key(&mut h, Key::J);
        assert_eq!(doc(&h).editor.project().workspace.time, 0.);
        assert!(!doc(&h).state.compare.view.mode().active());
        key(&mut h, Key::Space);
        assert!(doc(&h).editor.project().workspace.time > 0.);
        key(&mut h, Key::Space);
        key(&mut h, Key::K);
        assert_eq!(doc(&h).editor.project().workspace.time, 179. / 30.);
        let base = h.get_by_label("保持").rect().bottom();
        drag(&mut h, pos2(172., base + 26.), pos2(w - 7., base + 54.));
        key(&mut h, Key::F9);
        assert!(matches!(
            doc(&h).editor.project().keys(&a)[0].curve,
            Curve::Bezier(_)
        ));
        save(&mut h, "keys");
        click(&mut h, "値");
        save(&mut h, "curve");
        let old = doc(&h).editor.project().keys(&a)[0].curve;
        let at = pos2(28. + (w - 56.) * 0.33, height - 20.);
        quick_drag(&mut h, at, at + vec2(34., -22.));
        assert_ne!(doc(&h).editor.project().keys(&a)[0].curve, old);
        let Curve::Bezier(handles) = doc(&h).editor.project().keys(&a)[0].curve else {
            panic!()
        };
        assert!((handles[0][0] - 0.33 - 34. / f64::from(w - 56.)).abs() < 0.006);
        click(&mut h, "速さ");
        save(&mut h, "speed");
        click(&mut h, "キー");
        let y = h.get_by_label("保持").rect().bottom() + 36.;
        let left = 181.;
        let span = w - 199.;
        let end = left + span * 179. / 180.;
        drag(&mut h, pos2(end, y - 15.), pos2(end - span / 2., y - 15.));
        assert_eq!(
            doc(&h).editor.project().keys(&a)[1].time.seconds(),
            89. / 30.
        );
        quick_drag(&mut h, pos2(left, y), pos2(left + span / 6., y));
        let keys = doc(&h).editor.project().keys(&a);
        assert_eq!(keys[0].time.seconds(), 1.);
        assert_eq!(keys[1].time.seconds(), 119. / 30.);
        click(&mut h, "長さと繰り返し");
        click(&mut h, "選択区間をループ再生");
        assert_eq!(doc(&h).editor.project().workspace.time, 1.);
        let mut layout = serde_json::json!({});
        crate::ui::motion::save(doc(&h), &mut layout);
        let range: [f64; 2] = serde_json::from_value(layout["repeat"].clone()).unwrap();
        assert_eq!(range[0], 1.);
        assert!((range[1] - 4.).abs() < 1e-9);
        save(&mut h, "selected-range");
        wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
        ctrl(&mut h, Key::S);
        wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
        assert!(doc(&h).error.is_empty(), "{}", doc(&h).error);
        let dir = doc(&h).path.clone();
        let saved = storage::resume(&dir).unwrap().project;
        assert_eq!(saved.keys(&a), doc(&h).editor.project().keys(&a));
        let reopened = Doc::new(dir, saved, false);
        let mut restored = serde_json::json!({});
        crate::ui::motion::save(&reopened, &mut restored);
        assert_eq!(restored["repeat"], layout["repeat"]);
        click(&mut h, "区間を繰り返す");
        click(&mut h, "長さと繰り返し");
        click(&mut h, "コピー");
        key(&mut h, Key::Home);
        click(&mut h, "貼り付け");
        assert_eq!(doc(&h).editor.project().keys(&a).len(), 4);
        let before = doc(&h).editor.project().motion_keys().to_vec();
        click(&mut h, "貼り付け");
        assert_eq!(doc(&h).editor.project().motion_keys(), before);
        assert!(doc(&h).error.contains("空いているコマ"));
        delete_selected_keys(&mut h);
        assert_eq!(doc(&h).editor.project().keys(&a).len(), 2);
        ctrl(&mut h, Key::Z);
        assert_eq!(doc(&h).editor.project().keys(&a).len(), 4);
        click(&mut h, "長さと繰り返し");
        click(&mut h, "区間を繰り返す");
        assert!(!doc(&h).error.contains("空いているコマ"));
        save(&mut h, "range");
        let y = h.get_by_label("区間を繰り返す").rect().center().y;
        let rate = pos2(99., y);
        let old_rate = doc(&h).editor.project().fps;
        drag(&mut h, rate, rate + vec2(12., 0.));
        assert_ne!(doc(&h).editor.project().fps, old_rate);
        ctrl(&mut h, Key::Z);
        assert_eq!(doc(&h).editor.project().fps, old_rate);
        let length = pos2(46., y);
        let duration = stage.at("duration");
        let old_len = doc(&h).editor.project().read_value(&duration);
        drag(&mut h, length, length - vec2(30., 0.));
        assert_ne!(doc(&h).editor.project().read_value(&duration), old_len);
        key(&mut h, Key::K);
        key(&mut h, Key::K);
        key(&mut h, Key::K);
        assert_eq!(doc(&h).editor.project().workspace.time, 119. / 30.);
        ctrl(&mut h, Key::Z);
        assert_eq!(doc(&h).editor.project().read_value(&duration), old_len);

        click(&mut h, "キー");
        key(&mut h, Key::Home);
        let other = Target(Kind::Object, 2);
        let d = h.state_mut().doc.as_mut().unwrap();
        d.apply_ops(vec![Op::Create(Item::new(other, Some(stage)))]);
        d.select([id, other]);
        h.run_steps(4);
        let original = doc(&h).editor.project().keys(&a).to_vec();
        assert_eq!(original[0].time.seconds(), 0.);
        scroll_click(&mut h, "高さのキーを足す");
        let other_height = other.at("position.y");
        assert_eq!(doc(&h).editor.project().keys(&other_height).len(), 1);
        delete_selected_keys(&mut h);
        assert!(doc(&h).editor.project().keys(&other_height).is_empty());
        assert_eq!(doc(&h).editor.project().keys(&a), original);
        ctrl(&mut h, Key::Z);
        assert_eq!(doc(&h).editor.project().keys(&other_height).len(), 1);
    }
}

#[test]
fn motion_values_and_storage() {
    use theo_core::{Key as Point, Time};
    let mut e = Editor::new(Project::new("光の変化".into(), 64, 64).unwrap());
    let stage = e.project().selected_stage();
    let layer = e.project().layers()[0].uid();
    let camera = Target(Kind::Camera, 1);
    let light = Target(Kind::Light, 1);
    let effect = Target(Kind::Effect, 1);
    let applied = Target(Kind::EffectUse, 1);
    e.manual(vec![
        Op::Create(Item::new(camera, Some(stage))),
        Op::Set(stage.at("camera"), Value::Ref(Some(camera))),
        Op::Create(Item::new(light, Some(stage))),
        Op::Create(
            Item::new(effect, None)
                .with("source", Value::Text("float f(float x){return x;}".into())),
        ),
        Op::Create(
            Item::new(applied, Some(stage))
                .with("effect", Value::Ref(Some(effect)))
                .with("layer", Value::Ref(Some(layer))),
        ),
        Op::Set(stage.at("duration"), Value::Time(8.0.into())),
    ])
    .unwrap();
    let mut ops = vec![];
    let cases = [
        (
            applied.at("strength"),
            Value::Number(0.),
            Value::Number(1.),
            Value::Number(0.5),
        ),
        (
            layer.at("opacity"),
            Value::Number(20.),
            Value::Number(120.),
            Value::Number(70.),
        ),
        (
            layer.at("text"),
            Value::Text("朝".into()),
            Value::Text("昼".into()),
            Value::Text("朝".into()),
        ),
        (
            layer.at("visible"),
            Value::Bool(true),
            Value::Bool(false),
            Value::Bool(true),
        ),
        (
            light.at("intensity"),
            Value::Number(0.),
            Value::Number(2.),
            Value::Number(1.),
        ),
        (
            camera.at("fov"),
            Value::Number(30.),
            Value::Number(60.),
            Value::Number(45.),
        ),
        (
            light.at("color"),
            Value::Color([0.; 4]),
            Value::Color([1.; 4]),
            Value::Color([0.5; 4]),
        ),
    ];
    for (a, v, w, _) in &cases {
        for (t, x) in [(0., v), (2., w)] {
            ops.push(Op::PutKey(Point::new(0, a.clone(), t.into(), x.clone())))
        }
    }
    e.manual(ops).unwrap();
    e.set_fps(Time::fraction(24000, 1001).unwrap()).unwrap();
    let dir = root().join("光");
    storage::Writer::new(dir.clone())
        .submit(e.project(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let p = storage::resume(&dir).unwrap().project;
    assert_eq!(p.fps, e.project().fps);
    assert_eq!(p.motion_keys(), e.project().motion_keys());
    let mut cache = theo_core::Cache::default();
    let frame = theo_core::evaluate(&p, stage, 1.0.into(), &mut cache).unwrap();
    for (addr, _, _, mid) in cases {
        assert_eq!(frame.values[&addr].value, mid)
    }
    e.manual(vec![Op::Stop(layer.at("opacity"), 1.0.into())])
        .unwrap();
    assert_eq!(e.project().value(1, "opacity", 2.), Some(70.));
    e.undo();
    assert_eq!(e.project().value(1, "opacity", 2.), Some(120.));
}
#[test]
fn timeline_shortcuts_only_edit_motion_keys() {
    for remove in [Key::Delete, Key::Backspace] {
        let mut h = ready();
        click(&mut h, "タイムライン");
        let layer = doc(&h).editor.project().layers()[0].uid();
        let opacity = layer.at("opacity");
        click(&mut h, "不透明度のキーを足す");
        let center = doc(&h).rect.center();
        h.hover_at(center);
        h.step();
        assert!(doc(&h).state.motion.selected_keys());
        listed_key(&mut h, "全体を表示", "fit");
        h.state_mut().doc.as_mut().unwrap().editor.workspace().pan = [30., 20.];
        h.key_press_modifiers(Modifiers::SHIFT, Key::Num1);
        h.run_steps(3);
        assert_eq!(doc(&h).editor.project().workspace.pan, [0.; 2]);
        assert!(doc(&h).state.motion.selected_keys());
        listed_key(&mut h, "コピー", "copy");
        ctrl(&mut h, Key::C);
        assert!(doc(&h).state.motion.can_paste());
        listed_key(&mut h, "貼り付け", "paste");
        key(&mut h, Key::ArrowRight);
        ctrl(&mut h, Key::V);
        assert_eq!(doc(&h).editor.project().keys(&opacity).len(), 2);
        let before = doc(&h).revision;
        ctrl(&mut h, Key::D);
        assert_eq!(doc(&h).revision, before);
        listed_key(&mut h, "選んだ時間のキーを削除", "delete");
        h.hover_at(center);
        h.step();
        key(&mut h, remove);
        assert_eq!(doc(&h).editor.project().keys(&opacity).len(), 1);
        ctrl(&mut h, Key::Z);
        assert_eq!(doc(&h).editor.project().keys(&opacity).len(), 2);
        assert_eq!(doc(&h).editor.project().layers()[0].uid(), layer);
    }
}

#[test]
fn recording_during_playback_keeps_the_frame_being_edited() {
    let mut h = ready();
    click(&mut h, "タイムライン");
    click(&mut h, "自動記録");
    let a = doc(&h).editor.project().layers()[0].uid().at("opacity");
    key(&mut h, Key::Space);
    assert!(doc(&h).state.playing);
    let at = h.get_by_label("不透明度のキーを足す").rect().left_center() - vec2(24., 0.);
    h.hover_at(at);
    h.step();
    h.drag_at(at);
    h.step();
    h.hover_at(at - vec2(25., 0.));
    h.step();
    let time = doc(&h).editor.project().workspace.time;
    assert!(doc(&h).previewing());
    h.hover_at(at - vec2(35., 0.));
    h.step();
    h.drop_at(at - vec2(35., 0.));
    h.step();
    let keys = doc(&h).editor.project().keys(&a);
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[1].time.seconds(), time);
}

#[test]
fn timeline_can_seek_with_ten_thousand_keys_on_a_thousand_objects() {
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    let stage = d.editor.project().selected_stage();
    let mut ops = Vec::new();
    for i in 1..=1000 {
        let id = Target(Kind::Object, i);
        ops.push(Op::Create(Item::new(id, Some(stage))));
        for j in 0..10 {
            ops.push(Op::PutKey(theo_core::Key::new(
                0,
                id.at("position.x"),
                (f64::from(j) / 2.).into(),
                Value::Number(f64::from(j)),
            )));
        }
    }
    d.editor.manual(ops).unwrap();
    assert_eq!(d.editor.project().motion_keys().len(), 10_000);
    let start = Instant::now();
    click(&mut h, "タイムライン");
    key(&mut h, Key::K);
    assert_eq!(doc(&h).editor.project().workspace.time, 0.5);
    eprintln!("時間を開いて次のキーへ {:?}", start.elapsed());
}

#[test]
fn motion_recording() {
    let mut h = ready();
    click(&mut h, "タイムライン");
    let id = doc(&h).editor.project().layers()[0].uid();
    let a = id.at("opacity");
    let at = h.get_by_label("不透明度のキーを足す").rect().left_center() - vec2(24., 0.);
    drag(&mut h, at, at - vec2(30., 0.));
    assert!(doc(&h).editor.project().keys(&a).is_empty());
    assert!(doc(&h).editor.project().layers()[0].opacity < 255);
    click(&mut h, "タイムラインを閉じる");
    assert!(h.query_by_label("自動記録").is_none());
    click(&mut h, "タイムライン");
    click(&mut h, "自動記録");
    assert!(h.query_by_label("タイムラインを閉じる").is_some());
    key(&mut h, Key::ArrowLeft);
    assert_eq!(doc(&h).editor.project().workspace.time, 179. / 30.);
    let before = doc(&h).editor.project().read_value(&a).unwrap();
    drag(&mut h, at, at - vec2(30., 0.));
    // 変える前の値が先頭に残り、そこから今のコマまで動く。一度で取り消せる。
    let keys = doc(&h).editor.project().keys(&a).to_vec();
    assert_eq!(keys.len(), 2);
    assert_eq!((keys[0].time.seconds(), &keys[0].value), (0., &before));
    assert_ne!(keys[1].value, before);
    ctrl(&mut h, Key::Z);
    assert!(doc(&h).editor.project().keys(&a).is_empty());
    ctrl(&mut h, Key::Y);
    key(&mut h, Key::ArrowRight);
    assert_eq!(doc(&h).editor.project().workspace.time, 0.);
    click(&mut h, "不透明度のキーを消す");
    click(&mut h, "値");
    click(&mut h, "タイムラインでキーを選ぶ");
    // 菱形は、今のコマのキーだけを足し引きする。
    let last = doc(&h).editor.project().keys(&a).to_vec();
    click(&mut h, "不透明度のキーを足す");
    assert_eq!(doc(&h).editor.project().keys(&a).len(), 2);
    click(&mut h, "不透明度のキーを消す");
    assert_eq!(doc(&h).editor.project().keys(&a), last);
    // 最後の一つを消すと、見えている値で止まる。
    let seen = last[0].value.clone();
    key(&mut h, Key::ArrowLeft);
    click(&mut h, "不透明度のキーを消す");
    assert!(doc(&h).editor.project().keys(&a).is_empty());
    assert_eq!(doc(&h).editor.project().read_value(&a), Ok(seen));
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().keys(&a).len(), 1);
}

#[test]
fn motion_path_screen() {
    let path = root();
    let make_state = || {
        egui_kittest::wgpu::create_render_state(setup(), egui_wgpu::RendererOptions::PREDICTABLE)
    };
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/motion");
    fs::create_dir_all(&dir).unwrap();
    for (w, height) in [(1280., 800.), (960., 600.)] {
        let state = make_state();
        let mut app = Studio::new(path.join("config"), path.clone(), Some(state.clone()));
        let p = Project::new("朝の光".into(), 320, 200).unwrap();
        let mut d = Doc::new(path.join(format!("朝の光{w}")), p, false);
        let id = Target(Kind::Object, 1);
        let a = id.at("position.y");
        let stage = d.editor.project().selected_stage();
        d.editor
            .manual(vec![Op::Create(
                Item::new(id, Some(stage))
                    .with("name", Value::Text("球".into()))
                    .with("shape", Value::Choice("sphere".into())),
            )])
            .unwrap();
        let mut ops = vec![];
        for (t, x) in [(0., -3.), (0.6, 0.), (1.2, 3.)] {
            ops.push(Op::PutKey(theo_core::Key::new(
                0,
                id.at("position.x"),
                t.into(),
                Value::Number(x),
            )))
        }
        d.editor.manual(ops).unwrap();
        let layer = d.editor.project().layers()[0].uid();
        d.editor.workspace().brush.color = [23, 126, 109];
        d.editor.begin([151., 106.]).unwrap();
        d.editor.line([160., 94.]).unwrap();
        d.editor.line([169., 106.]).unwrap();
        d.editor.finish(false);
        d.editor
            .manual(
                [(0., -75.), (0.6, 0.), (1.2, 75.)]
                    .into_iter()
                    .map(|(t, v)| {
                        Op::PutKey(theo_core::Key::new(
                            0,
                            layer.at("position.x"),
                            t.into(),
                            Value::Number(v),
                        ))
                    })
                    .collect(),
            )
            .unwrap();
        let project = d.editor.project().clone();
        let project_path = path.join(format!("saved{w}"));
        storage::Writer::new(project_path.clone())
            .submit(&project, Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        app.open(project_path);
        app.doc.as_mut().unwrap().select([id]);
        let mut h = Harness::builder()
            .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                state.clone(),
            ))
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(vec2(w, height))
            .build_ui_state(studio_ui, app);
        h.run_steps(5);
        click(&mut h, "タイムライン");
        let save = |h: &mut H, tag: &str| {
            h.state_mut().doc.as_mut().unwrap().saved_at = "2026/01/01 09:00".into();
            h.step();
            h.render()
                .unwrap()
                .save(dir.join(format!("{tag}-{w}.png")))
                .unwrap()
        };

        click(&mut h, "移動経路");
        click(&mut h, "前後の残像");
        let center = doc(&h).rect.center();
        let unit = doc(&h).editor.project().workspace.zoom * 25.;
        h.hover_at(center);
        h.step();
        h.drag_at(center);
        h.step();
        h.hover_at(center - vec2(0., unit));
        h.run_steps(2);
        assert_eq!(doc(&h).displayed().keys(&a).len(), 3);
        key(&mut h, Key::Escape);
        h.drop_at(center - vec2(0., unit));
        h.run_steps(3);
        assert!(doc(&h).displayed().keys(&a).is_empty());
        quick_drag(&mut h, center, center - vec2(0., unit * 1.6));
        let keys = doc(&h).editor.project().keys(&a);
        assert_eq!(keys.len(), 3, "{}", doc(&h).error);
        assert_eq!(keys[0].value, Value::Number(0.));
        assert_eq!(keys[2].value, Value::Number(0.));
        assert!((keys[1].value.number().unwrap() - 1.6).abs() < 0.01);
        let handle = center - vec2(2., 1.6 / 3.) * unit;
        quick_drag(&mut h, handle, handle - vec2(0., unit));
        assert!(matches!(
            doc(&h).editor.project().keys(&a)[0].curve,
            Curve::Bezier(_)
        ));
        let before = doc(&h).editor.project().motion_keys().to_vec();
        let pos = h.get_by_label("動き全体の左右").rect().center();
        drag(&mut h, pos, pos + vec2(20., 0.));
        assert_ne!(doc(&h).editor.project().motion_factor(id, "motion.x"), 0.);
        click(&mut h, "左右を戻す");
        assert_eq!(doc(&h).editor.project().motion_factor(id, "motion.x"), 0.);
        assert_eq!(doc(&h).editor.project().motion_keys(), before);
        key(&mut h, Key::K);
        h.run_steps(4);
        save(&mut h, "path");
        for (key, label) in [("motion.size", "大きさ"), ("motion.speed", "速さ")] {
            let pos = h
                .get_by_label(&format!("動き全体の{label}"))
                .rect()
                .center();
            drag(&mut h, pos, pos + vec2(15., 0.));
            assert!(doc(&h).editor.project().motion_factor(id, key) > 1.);
            click(&mut h, &format!("{label}を戻す"));
            assert_eq!(doc(&h).editor.project().motion_factor(id, key), 1.);
        }
        click(&mut h, "横から見る");
        drag(
            &mut h,
            center - vec2(0., unit * 1.6),
            center - vec2(unit, unit * 1.6),
        );
        assert_eq!(doc(&h).editor.project().keys(&id.at("position.z")).len(), 3);
        ctrl(&mut h, Key::Z);
        click(&mut h, "横から見る");
        h.state_mut().doc.as_mut().unwrap().select([layer]);
        h.run_steps(4);
        drag(&mut h, center, center + vec2(0., 40.));
        let keys = doc(&h).editor.project().keys(&layer.at("position.y"));
        assert_eq!(keys.len(), 3);
        assert_eq!(keys[1].value, Value::Number(40.));
        let handle = center + vec2(-50., 40. / 3.);
        drag(&mut h, handle, handle + vec2(0., 26.));
        assert!(matches!(
            doc(&h).editor.project().keys(&layer.at("position.y"))[0].curve,
            Curve::Bezier(_)
        ));
        h.hover_at(center + vec2(115., 70.));
        h.run_steps(4);
        save(&mut h, "path-layer");
        ctrl(&mut h, Key::Z);
        assert_eq!(
            doc(&h).editor.project().keys(&layer.at("position.y"))[0].curve,
            Curve::Linear
        );
    }
}
#[test]
fn motion_path_storage() {
    let mut e = Editor::new(Project::new("跳ねる".into(), 64, 64).unwrap());
    let id = e.project().layers()[0].uid();
    let a = id.at("position.x");
    let mut ops = vec![];
    for (t, x) in [(0., 0.), (1., 10.), (2., 0.)] {
        ops.push(Op::PutKey(theo_core::Key::new(
            0,
            a.clone(),
            t.into(),
            Value::Number(x),
        )))
    }
    e.manual(ops).unwrap();
    let original = e.project().motion_keys().to_vec();
    e.manual(vec![
        Op::Set(id.at("motion.x"), Value::Number(3.)),
        Op::Set(id.at("motion.size"), Value::Number(1.5)),
        Op::Set(id.at("motion.speed"), Value::Number(2.)),
    ])
    .unwrap();
    let dir = root().join("跳ねる");
    storage::Writer::new(dir.clone())
        .submit(e.project(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let p = storage::resume(&dir).unwrap().project;
    assert_eq!(p.motion_keys(), original);
    let mut cache = theo_core::Cache::default();
    for (t, x) in [(0., 3.), (0.5, 13.), (0.75, 8.), (1., 3.)] {
        let frame = theo_core::evaluate(&p, p.selected_stage(), t.into(), &mut cache).unwrap();
        assert_eq!(frame.values[&a].value, Value::Number(x));
        assert_eq!(frame.values[&id.at("scale.x")].value, Value::Number(1.5));
    }
    let mut e = Editor::new(p);
    e.workspace().time = 0.5;
    assert_eq!(
        crate::ui::motion::layer_point(e.project(), e.project().layer(id).unwrap(), vec2(48., 35.)),
        [34., 34.]
    );
    e.manual(vec![Op::Stop(a.clone(), 0.5.into())]).unwrap();
    assert!(e.project().keys(&a).is_empty());
    assert_eq!(e.project().read_value(&a), Ok(Value::Number(10.)));
    e.undo();
    assert_eq!(e.project().motion_keys(), original);
    e.manual(vec![
        Op::PutKey(theo_core::Key::new(
            0,
            id.at("visible"),
            0.0.into(),
            Value::Bool(true),
        )),
        Op::PutKey(theo_core::Key::new(
            0,
            id.at("visible"),
            1.0.into(),
            Value::Bool(false),
        )),
    ])
    .unwrap();
    assert!(!crate::ui::motion::visible(e.project(), id.1, true));
}

#[test]
fn motion_beats_screen() {
    let path = root();
    let make_state = || {
        egui_kittest::wgpu::create_render_state(setup(), egui_wgpu::RendererOptions::PREDICTABLE)
    };
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/motion");
    fs::create_dir_all(&dir).unwrap();
    for (w, height) in [(1280., 800.), (960., 600.)] {
        let state = make_state();
        let mut app = Studio::new(path.join("config"), path.clone(), Some(state.clone()));
        let p = Project::new("朝の光".into(), 320, 200).unwrap();
        let mut d = Doc::new(path.join(format!("朝の光{w}")), p, false);
        let id = Target(Kind::Object, 1);
        let a = id.at("position.y");
        let stage = d.editor.project().selected_stage();
        ball_scene(&mut d, id, stage);
        use theo_core::Key as Point;
        let x = id.at("position.x");
        d.editor
            .manual(vec![
                Op::PutKey(Point::new(0, a.clone(), 0.0.into(), Value::Number(-1.))),
                Op::PutKey(Point::new(0, a.clone(), 1.0.into(), Value::Number(1.))),
                Op::PutKey(Point::new(0, x.clone(), 1.0.into(), Value::Number(0.))),
            ])
            .unwrap();
        let project = d.editor.project().clone();
        let project_path = path.join(format!("saved{w}"));
        storage::Writer::new(project_path.clone())
            .submit(&project, Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        app.open(project_path);
        app.doc.as_mut().unwrap().select([id]);
        let mut h = Harness::builder()
            .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                state.clone(),
            ))
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(vec2(w, height))
            .build_ui_state(studio_ui, app);
        h.run_steps(5);
        click(&mut h, "タイムライン");
        let save = |h: &mut H, tag: &str| {
            h.state_mut().doc.as_mut().unwrap().saved_at = "2026/01/01 09:00".into();
            h.step();
            h.render()
                .unwrap()
                .save(dir.join(format!("{tag}-{w}.png")))
                .unwrap()
        };

        let y = h.get_by_label("保持").rect().bottom() + 36.;
        let at = pos2(181. + (w - 199.) / 6., y + 25.);
        h.hover_at(at);
        h.step();
        h.drag_at(at);
        h.step();
        h.drop_at(at);
        h.run_steps(4);
        click(&mut h, "キーとポーズ");
        click(&mut h, "ポーズを残す");
        click(&mut h, "節目にする");
        key(&mut h, Key::K);
        click(&mut h, "ポーズを残す");
        click(&mut h, "ポーズ1");
        save(&mut h, "pose-closed");
        assert_eq!(
            doc(&h).displayed().read_value(&a).unwrap(),
            Value::Number(-1.)
        );
        assert_eq!(doc(&h).editor.project().keys(&a).len(), 2);
        assert!(doc(&h).displayed().keys(&a).is_empty(), "{}", doc(&h).error);
        click(&mut h, "ポーズ2");
        save(&mut h, "pose-open");
        assert_eq!(
            doc(&h).displayed().read_value(&a).unwrap(),
            Value::Number(1.)
        );
        key(&mut h, Key::Space);
        assert!(doc(&h).state.playing);
        assert_eq!(doc(&h).displayed().keys(&a).len(), 2);
        click(&mut h, "ポーズ1");
        assert!(!doc(&h).state.playing);
        assert_eq!(
            doc(&h).displayed().read_value(&a).unwrap(),
            Value::Number(-1.)
        );
        click(&mut h, "元のポーズに戻す");
        key(&mut h, Key::Home);
        key(&mut h, Key::K);
        for label in [
            "揺れて収まる",
            "予備動作",
            "オーバーシュート",
            "遅れて追従",
            "前後の残像",
        ] {
            click(&mut h, label)
        }
        key(&mut h, Key::ArrowRight);
        let pos = h.get_by_label("揺れて収まるの強さ").rect().center();
        drag(&mut h, pos, pos + vec2(12., 0.));
        let pos = h.get_by_label("このコマの手直し").rect().center();
        drag(&mut h, pos, pos + vec2(10., 0.));
        save(&mut h, "beats");
        let k = &doc(&h).editor.project().keys(&a)[1];
        let ac = k.accent.as_ref().unwrap();
        assert_eq!(ac.fixes.len(), 1);
        assert_ne!(ac.amounts[0], Some(1.));
        click(&mut h, "補正を外す");
        assert!(
            doc(&h).editor.project().keys(&a)[1]
                .accent
                .as_ref()
                .unwrap()
                .muted
        );
        click(&mut h, "補正を戻す");
        let y = h.get_by_label("このコマの手直し").rect().bottom() + 36.;
        h.hover_at(pos2(at.x, y));
        h.step();
        h.drag_at(pos2(at.x, y));
        h.step();
        h.drop_at(pos2(at.x, y));
        h.run_steps(4);
        click(&mut h, "止まる に合わせる");
        click(&mut h, "遅れて追従");
        let p = doc(&h).editor.project();
        let Value::Number(v) = p.animated_at(&x, 1.0.into()).unwrap() else {
            panic!()
        };
        assert!((v - 1.8).abs() < 1e-6);
        click(&mut h, "節目にする");
        h.hover_at(pos2(at.x, y + 25.));
        h.step();
        h.drag_at(pos2(at.x, y + 25.));
        h.step();
        h.drop_at(pos2(at.x, y + 25.));
        h.run_steps(4);
        click(&mut h, "止まる に合わせる");
        assert!(doc(&h).error.contains("一周"), "{}", doc(&h).error);
        let flag = Target(Kind::Object, 2);
        let flag_x = flag.at("position.x");
        let flag_y = flag.at("position.y");
        let editor = &mut h.state_mut().doc.as_mut().unwrap().editor;
        let mut mark = Point::new(0, flag_x.clone(), 0.5.into(), Value::Number(1.));
        mark.accent = Some(Box::new(theo_core::Accent {
            name: "旗が上がる".into(),
            ..Default::default()
        }));
        editor
            .manual(vec![
                Op::Create(
                    Item::new(flag, Some(stage))
                        .with("name", Value::Text("旗".into()))
                        .with("shape", Value::Choice("sphere".into())),
                ),
                Op::PutKey(mark),
            ])
            .unwrap();
        let mut child = Point::new(0, flag_y.clone(), 0.7.into(), Value::Number(2.));
        child.accent = Some(Box::new(theo_core::Accent {
            after: Some(editor.project().keys(&flag_x)[0].id),
            ..Default::default()
        }));
        editor.manual(vec![Op::PutKey(child)]).unwrap();
        let unrelated = editor.project().keys(&flag_y).to_vec();
        h.run_steps(4);
        click(&mut h, "再生位置へ移す");
        assert_eq!(doc(&h).editor.project().keys(&flag_y), unrelated);
        click(&mut h, "ポーズ1");
        assert!(doc(&h).displayed().keys(&a).is_empty());
        assert_eq!(doc(&h).displayed().keys(&flag_y), unrelated);
        click(&mut h, "元のポーズに戻す");
        let p = doc(&h).editor.project();
        assert_eq!(p.keys(&a)[1].time.seconds(), 31. / 30.);
        assert_eq!(p.keys(&x)[0].time.seconds(), 31. / 30.);
        assert_eq!(p.keys(&a)[0].time.seconds(), 0.);
        let moved = p.keys(&a)[1].accent.clone();
        h.state_mut().doc.as_mut().unwrap().editor.undo();
        let p = doc(&h).editor.project();
        assert_eq!(p.keys(&a)[1].time.seconds(), 1.);
        assert_eq!(p.keys(&x)[0].time.seconds(), 1.);
        assert_eq!(p.keys(&a)[1].accent, moved);
        h.state_mut().doc.as_mut().unwrap().editor.redo();
        let p = doc(&h).editor.project();
        assert_eq!(p.keys(&x)[0].time.seconds(), 31. / 30.);
        let dir = root().join("節目");
        storage::Writer::new(dir.clone())
            .submit(p, Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        let restored = storage::resume(&dir).unwrap().project;
        assert_eq!(restored.motion_keys(), p.motion_keys());
        assert_eq!(
            restored.read_value(&id.at("motion.poses")),
            p.read_value(&id.at("motion.poses"))
        );
    }
}

#[test]
fn motion_beat_drag_screen() {
    let path = root();
    let make_state = || {
        egui_kittest::wgpu::create_render_state(setup(), egui_wgpu::RendererOptions::PREDICTABLE)
    };
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/motion");
    fs::create_dir_all(&dir).unwrap();
    for (w, height) in [(1280., 800.), (960., 600.)] {
        let state = make_state();
        let mut app = Studio::new(path.join("config"), path.clone(), Some(state.clone()));
        let p = Project::new("朝の光".into(), 320, 200).unwrap();
        let mut d = Doc::new(path.join(format!("朝の光{w}")), p, false);
        let id = Target(Kind::Object, 1);
        let a = id.at("position.y");
        let stage = d.editor.project().selected_stage();
        ball_scene(&mut d, id, stage);
        use theo_core::Key as Point;
        let other = d.editor.project().layers()[0].uid();
        let opacity = other.at("opacity");
        let follow = other.at("position.x");
        let length = stage.at("duration");
        let mut ops = vec![Op::PutKey(Point::new(
            0,
            opacity.clone(),
            2.0.into(),
            Value::Number(180.),
        ))];
        for (t, v, name) in [
            (0.5, -1., "落ちる"),
            (1., -2., "止まる"),
            (1.5, -2., "跳ねる"),
            (2., 2., ""),
            (5.9, 0., ""),
        ] {
            let mut k = Point::new(0, a.clone(), t.into(), Value::Number(v));
            if !name.is_empty() {
                k.accent = Some(Box::new(theo_core::Accent {
                    name: name.into(),
                    ..Default::default()
                }));
            }
            ops.push(Op::PutKey(k));
        }
        d.editor.manual(ops).unwrap();
        let mut child = Point::new(0, follow.clone(), 1.1.into(), Value::Number(0.));
        child.accent = Some(Box::new(theo_core::Accent {
            after: Some(d.editor.project().keys(&a)[1].id),
            amounts: [Some(0.3), None, None, Some(1.)],
            fixes: vec![(0.7, 2.)],
            ..Default::default()
        }));
        d.editor.manual(vec![Op::PutKey(child)]).unwrap();
        d.editor.workspace().zoom = if w > 1000. { 2. } else { 1.35 };
        d.editor.workspace().time = 1.8;
        let project = d.editor.project().clone();
        let project_path = path.join(format!("saved{w}"));
        storage::Writer::new(project_path.clone())
            .submit(&project, Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        app.open(project_path);
        app.doc.as_mut().unwrap().select([id]);
        let mut h = Harness::builder()
            .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                state.clone(),
            ))
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(vec2(w, height))
            .build_ui_state(studio_ui, app);
        h.run_steps(5);
        click(&mut h, "タイムライン");
        let save = |h: &mut H, tag: &str| {
            h.state_mut().doc.as_mut().unwrap().saved_at = "2026/01/01 09:00".into();
            h.step();
            drain(h);
            let image = h.render().unwrap();
            image.save(dir.join(format!("{tag}-{w}.png"))).unwrap();
            image
        };

        let y = h.get_by_label("保持").rect().bottom() + 36.;
        let px = (w - 199.) / 6.;
        let at = |t: f32| pos2(181. + px * t, y);
        let begin = |h: &mut H, from: f32, to: f32| {
            h.hover_at(at(from));
            h.step();
            h.drag_at(at(from));
            h.step();
            h.hover_at(at(to));
            h.run_steps(3);
        };
        let shift = |h: &mut H, on: bool| {
            h.event(Event::ModifiersChanged(if on {
                Modifiers::SHIFT
            } else {
                Modifiers::NONE
            }));
            h.run_steps(3);
        };
        let times = |p: &Project| {
            p.keys(&a)
                .iter()
                .map(|k| (k.time.seconds() * 30.).round() as i32)
                .collect::<Vec<_>>()
        };
        let before = doc(&h).editor.project().clone();
        let original = times(&before);
        assert_eq!(original, [15, 30, 45, 60, 177]);
        begin(&mut h, 1., 1.2);
        assert_eq!(times(doc(&h).displayed()), [15, 36, 51, 66, 183]);
        let height_at_cursor = |p: &Project| p.animated_at(&a, 1.8.into()).unwrap();
        assert_ne!(
            height_at_cursor(doc(&h).displayed()),
            height_at_cursor(&before)
        );
        let together = save(&mut h, "beat-drag");
        shift(&mut h, true);
        let single = save(&mut h, "beat-drag-shift");
        // 時間の帯や設定欄の差だけでは、球が動いたことにならない。
        assert!(
            together.enumerate_pixels().any(|(x, y, pixel)| {
                x > 100
                    && x < together.width() * 3 / 4
                    && y > 120
                    && y < together.height() - 210
                    && pixel != single.get_pixel(x, y)
            }),
            "Shiftを押しても作品の絵が変わっていません"
        );
        assert_eq!(times(doc(&h).displayed()), [15, 36, 45, 60, 177]);
        assert_eq!(
            height_at_cursor(doc(&h).displayed()),
            height_at_cursor(&before)
        );
        assert!((doc(&h).displayed().keys(&follow)[0].time.seconds() - 1.3).abs() < 1e-8);
        assert_eq!(
            doc(&h).displayed().read_value(&length),
            before.read_value(&length)
        );
        shift(&mut h, false);
        assert_eq!(times(doc(&h).displayed()), [15, 36, 51, 66, 183]);
        key(&mut h, Key::Escape);
        h.drop_at(at(1.2));
        h.run_steps(3);
        assert_eq!(doc(&h).displayed().motion_keys(), before.motion_keys());
        assert_eq!(
            doc(&h).editor.project().read_value(&length),
            before.read_value(&length)
        );
        begin(&mut h, 1., 1.2);
        h.drop_at(at(1.2));
        h.run_steps(3);
        let p = doc(&h).editor.project();
        assert_eq!(times(p), [15, 36, 51, 66, 183]);
        assert_eq!(p.keys(&opacity), before.keys(&opacity));
        assert!((p.keys(&follow)[0].time.seconds() - 1.3).abs() < 1e-8);
        assert_eq!(p.keys(&follow)[0].accent, before.keys(&follow)[0].accent);
        for addr in [&a, &follow] {
            for t in [1.7, 1.8, 1.9] {
                let Value::Number(old) = before.animated_at(addr, t.into()).unwrap() else {
                    panic!()
                };
                let Value::Number(new) = p.animated_at(addr, (t + 0.2).into()).unwrap() else {
                    panic!()
                };
                assert!((old - new).abs() < 1e-6);
            }
        }
        let Value::Time(len) = p.read_value(&length).unwrap() else {
            panic!()
        };
        assert!(len.seconds() > 6.2);
        let saved = path.join(format!("節目{w}"));
        storage::Writer::new(saved.clone())
            .submit(p, Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        let restored = storage::resume(&saved).unwrap().project;
        assert_eq!(restored.motion_keys(), p.motion_keys());
        assert_eq!(restored.read_value(&length), p.read_value(&length));
        ctrl(&mut h, Key::Z);
        assert_eq!(doc(&h).editor.project().motion_keys(), before.motion_keys());
        assert_eq!(
            doc(&h).editor.project().read_value(&length),
            before.read_value(&length)
        );
        begin(&mut h, 1., 0.8);
        assert_eq!(times(doc(&h).displayed()), [15, 24, 39, 54, 171]);
        shift(&mut h, true);
        assert_eq!(times(doc(&h).displayed()), [15, 24, 45, 60, 177]);
        assert!((doc(&h).displayed().keys(&follow)[0].time.seconds() - 0.9).abs() < 1e-8);
        shift(&mut h, false);
        h.drop_at(at(0.8));
        h.run_steps(3);
        let earlier = doc(&h).editor.project();
        assert_eq!(times(earlier), [15, 24, 39, 54, 171]);
        assert!((earlier.keys(&follow)[0].time.seconds() - 0.9).abs() < 1e-8);
        assert_eq!(earlier.keys(&opacity), before.keys(&opacity));
        assert_eq!(earlier.read_value(&length), before.read_value(&length));
        ctrl(&mut h, Key::Z);
        assert_eq!(doc(&h).editor.project().motion_keys(), before.motion_keys());
        begin(&mut h, 1., 0.1);
        assert_eq!(times(doc(&h).displayed()), [15, 16, 31, 46, 163]);
        shift(&mut h, true);
        h.hover_at(at(2.));
        h.run_steps(3);
        assert_eq!(times(doc(&h).displayed()), [15, 44, 45, 60, 177]);
        h.hover_at(at(1.2));
        h.run_steps(3);
        h.drop_at(at(1.2));
        h.run_steps(3);
        shift(&mut h, false);
        assert_eq!(times(doc(&h).editor.project()), [15, 36, 45, 60, 177]);
        drag(&mut h, at(2.), at(2.2));
        assert_eq!(times(doc(&h).editor.project()), [15, 36, 45, 66, 177]);

        // 追従を「落ちる」に結び直す。追従の印は残り、末尾の遅れまで収まる。
        let editor = &mut h.state_mut().doc.as_mut().unwrap().editor;
        let mut stationary = editor.project().keys(&follow)[0].clone();
        stationary.accent.as_mut().unwrap().after = Some(editor.project().keys(&a)[0].id);
        editor.manual(vec![Op::PutKey(stationary.clone())]).unwrap();
        h.run_steps(3);
        begin(&mut h, 1.2, 1.4);
        let preview = doc(&h).displayed();
        assert_eq!(preview.keys(&follow)[0], stationary);
        let Value::Time(end) = preview.read_value(&length).unwrap() else {
            panic!()
        };
        assert!((end.seconds() - 187. / 30.).abs() < 1e-8);
        h.hover_at(at(1.2));
        h.run_steps(3);
        key(&mut h, Key::Escape);
        h.hover_at(at(1.4));
        h.run_steps(3);
        h.drop_at(at(1.4));
        h.run_steps(3);
        assert_eq!(times(doc(&h).editor.project()), [15, 36, 45, 66, 177]);
    }
}

#[test]
fn dragging_frame_number_moves_the_picture_in_whole_frames() {
    let mut h = ready();
    click(&mut h, "タイムライン");
    let seconds = h.get_by_label("現在の時刻").rect();
    let frame = h.get_by_label("現在のコマ").rect();
    assert!(seconds.right() <= frame.left());
    assert_eq!(seconds.height(), frame.height());
    drag(&mut h, frame.center(), frame.center() + vec2(12., 0.));
    let frames = doc(&h).editor.project().workspace.time * 30.;
    assert!(frames > 0. && (frames.round() - frames).abs() < 1e-8);
}

#[test]
fn end_matches_the_last_exported_frame() {
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    let stage = d.editor.project().selected_stage();
    d.apply_ops(vec![theo_core::Op::Set(
        stage.at("duration"),
        theo_core::Value::Time((31. / 30.).into()),
    )]);
    click(&mut h, "タイムライン");
    key(&mut h, Key::End);
    assert_eq!(doc(&h).displayed().workspace.time, 1.);
    key(&mut h, Key::ArrowRight);
    assert_eq!(doc(&h).displayed().workspace.time, 0.);
    key(&mut h, Key::ArrowLeft);
    assert_eq!(doc(&h).displayed().workspace.time, 1.);
    click(&mut h, "書き出す");
    for format in ["動画", "連番"] {
        click(&mut h, format);
        h.get_by_label("31 枚");
    }
}

#[test]
fn switch_shape_on_a_frame_keep_the_path_and_export() {
    use theo_core::Key as Point;
    let path = root();
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/looks");
    fs::create_dir_all(&out).unwrap();
    let id = Target(Kind::Object, 1);
    let x = id.at("position.x");
    let shape = id.at("shape");
    for (w, height) in [(1280., 800.), (860., 600.)] {
        let state = p0::screen_state();
        let mut app = Studio::new(
            path.join(format!("config{w}")),
            path.clone(),
            Some(state.clone()),
        );
        let dir = path.join(format!("入れ替え{w}"));
        let mut d = Doc::new(
            dir.clone(),
            Project::new("入れ替え".into(), 160, 100).unwrap(),
            false,
        );
        let stage = d.editor.project().selected_stage();
        ball_scene(&mut d, id, stage);
        d.editor
            .manual(vec![
                Op::PutKey(Point::new(0, x.clone(), 0.0.into(), Value::Number(-1.))),
                Op::PutKey(Point::new(0, x.clone(), 1.0.into(), Value::Number(1.))),
            ])
            .unwrap();
        storage::Writer::new(dir.clone())
            .submit(d.editor.project(), Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        app.open(dir);
        app.doc.as_mut().unwrap().select([id]);
        let mut h = Harness::builder()
            .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                state.clone(),
            ))
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(vec2(w, height))
            .build_ui_state(studio_ui, app);
        h.step();
        click(&mut h, "タイムライン");
        click(&mut h, "キーとポーズ");
        click(&mut h, "ポーズを残す");
        let d = h.state_mut().doc.as_mut().unwrap();
        d.apply_ops(vec![Op::Set(shape.clone(), Value::Choice("box".into()))]);
        crate::ui::motion::seek(d, 0.5);
        d.saved_at = "2026/01/01 09:00".into();
        h.step();
        click(&mut h, "ポーズを替える");
        let button = h.get_by_label("ポーズ1をこのコマから").rect();
        assert!(
            button.left() >= 0.
                && button.right() <= w
                && button.bottom() <= height
                && button.top() >= 0.
        );
        h.hover_at(button.center());
        h.step();
        drain(&h);
        h.render()
            .unwrap()
            .save(out.join(format!("looks-{w}.png")))
            .unwrap();
        click(&mut h, "ポーズ1をこのコマから");
        let p = doc(&h).editor.project();
        assert_eq!(
            p.animated_at(&shape, 0.49.into()).unwrap(),
            Value::Choice("box".into())
        );
        assert_eq!(
            p.animated_at(&shape, 0.5.into()).unwrap(),
            Value::Choice("sphere".into()),
            "{}",
            doc(&h).error
        );
        if w < 1000. {
            continue;
        }
        assert_eq!(p.animated_at(&x, 0.75.into()).unwrap(), Value::Number(0.5));
        let renderer = render::Renderer::new().unwrap();
        let expected = renderer.frame(p, 0.5).unwrap();
        let d = h.state_mut().doc.as_mut().unwrap();
        d.editor.undo();
        assert!(d.editor.project().keys(&shape).is_empty());
        assert_ne!(renderer.frame(d.editor.project(), 0.5).unwrap(), expected);
        d.editor.redo();
        d.changed();
        drawing::save_for_reopen(&mut h);
        let saved = storage::open(&doc(&h).path).unwrap();
        let png = render::png(&saved, 0.5).unwrap();
        assert!(
            image::load_from_memory(&png)
                .unwrap()
                .into_rgba8()
                .into_raw()
                == expected
        );
        check_motion_variant(&mut h, 0.5);
    }
}

#[test]
fn retouch_ball_on_path_then_reopen_and_export() {
    let root = root();
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/retouch");
    fs::create_dir_all(&out).unwrap();
    for (w, height) in [(1280., 800.), (860., 600.)] {
        let state = p0::screen_state();
        let mut app = Studio::new(
            root.join(format!("config{w}")),
            root.clone(),
            Some(state.clone()),
        );
        let dir = root.join(format!("球{w}"));
        let mut d = Doc::new(
            dir.clone(),
            Project::new("球".into(), 160, 100).unwrap(),
            false,
        );
        let id = Target(Kind::Object, 1);
        let stage = d.editor.project().selected_stage();
        ball_scene(&mut d, id, stage);
        let y = id.at("position.y");
        let mut point = theo_core::Key::new(0, y.clone(), 0.0.into(), Value::Number(0.));
        point.accent = Some(Box::new(theo_core::Accent {
            amounts: [Some(3.), None, None, Some(1.)],
            ..Default::default()
        }));
        d.editor.manual(vec![Op::PutKey(point)]).unwrap();
        let t = 0.3;
        if w < 1000. {
            let point = d.editor.project().retouch(&y, t.into(), 1., 0.2).unwrap();
            d.editor.manual(vec![Op::PutKey(point)]).unwrap();
        }
        storage::Writer::new(dir.clone())
            .submit(d.editor.project(), Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        app.open(dir);
        app.doc.as_mut().unwrap().select([id]);
        let mut h = Harness::builder()
            .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                state.clone(),
            ))
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(vec2(w, height))
            .build_ui_state(studio_ui, app);
        h.run_steps(3);
        click(&mut h, "タイムライン");
        click(&mut h, "移動経路");
        crate::ui::motion::seek(h.state_mut().doc.as_mut().unwrap(), t);
        h.step();
        let value = |h: &H| {
            doc(h)
                .editor
                .project()
                .animated_at(&y, t.into())
                .unwrap()
                .number()
                .unwrap()
        };
        if w > 1000. {
            let initial = value(&h);
            let rect = doc(&h).rect;
            // 8 m離れたカメラの画角は45度。
            let unit = rect.height() / (16. * 22.5_f32.to_radians().tan());
            let at = rect.center() - vec2(0., initial as f32 * unit);
            drag(&mut h, at, at - vec2(0., unit));
            assert!((value(&h) - initial - 1.).abs() < 0.01, "{}", doc(&h).error);
        }
        let mark = h.get_by_label("手直し").rect();
        assert!(mark.left() >= 0. && mark.right() <= w && mark.bottom() <= height);
        crate::ui::motion::seek(h.state_mut().doc.as_mut().unwrap(), 0.);
        h.step();
        click(&mut h, "手直し");
        assert!((doc(&h).editor.project().workspace.time - t).abs() < 1e-7);
        h.state_mut().doc.as_mut().unwrap().saved_at = "2026/01/01 09:00".into();
        h.hover_at(pos2(1., 1.));
        h.step();
        drain(&h);
        h.render()
            .unwrap()
            .save(out.join(format!("retouch-{w}.png")))
            .unwrap();
        if w < 1000. {
            continue;
        }
        let span = |h: &H| {
            doc(h).editor.project().keys(&y)[0]
                .accent
                .as_ref()
                .unwrap()
                .spans[0]
        };
        let original = span(&h);
        let edge = h
            .get_all_by_label("つなぐ長さ")
            .map(|node| node.rect().center())
            .find(|at| at.x > mark.center().x)
            .unwrap();
        drag(&mut h, edge, edge + vec2(24., 0.));
        assert!(span(&h).1 > original.1);
        ctrl(&mut h, Key::Z);
        assert_eq!(span(&h), original);
        drag(&mut h, mark.center(), mark.center() + vec2(40., 0.));
        assert!(span(&h).0 > original.0);
        ctrl(&mut h, Key::Z);
        assert_eq!(span(&h), original);
        click(&mut h, "手直し");
        let renderer = render::Renderer::new().unwrap();
        let p = doc(&h).editor.project();
        let expected = renderer.frame(p, t).unwrap();
        for frame in 0..=9 {
            let picture = renderer.frame(p, f64::from(frame) / 30.).unwrap();
            if frame == 9 {
                assert!(picture == expected);
            }
        }
        ctrl(&mut h, Key::C);
        key(&mut h, Key::ArrowRight);
        ctrl(&mut h, Key::V);
        let count = |h: &H| {
            doc(h).editor.project().keys(&y)[0]
                .accent
                .as_ref()
                .unwrap()
                .fixes
                .len()
        };
        assert_eq!(count(&h), 2);
        key(&mut h, Key::Delete);
        assert_eq!(count(&h), 1);
        ctrl(&mut h, Key::Z);
        assert_eq!(count(&h), 2);
        ctrl(&mut h, Key::Y);
        assert_eq!(count(&h), 1);
        drawing::save_for_reopen(&mut h);
        let saved = storage::open(&doc(&h).path).unwrap();
        let png = render::png(&saved, t).unwrap();
        assert!(
            image::load_from_memory(&png)
                .unwrap()
                .into_rgba8()
                .into_raw()
                == expected
        );
    }
}

// 見本から付けた動きは普通のキーになり、続けて試しても元の値を見失わず、一度で取り消せる。
#[test]
fn a_sample_motion_becomes_keys_and_can_be_tried_again() {
    let mut h = ready();
    stroke(&mut h);
    let id = doc(&h).editor.project().layers()[0].uid();
    let keys = |h: &H, field: &str| doc(h).editor.project().keys(&id.at(field)).to_vec();
    let number = |k: &theo_core::Key| k.value.number().unwrap();
    let rest = doc(&h)
        .editor
        .project()
        .read_value(&id.at("opacity"))
        .unwrap()
        .number()
        .unwrap();
    for _ in 0..2 {
        click(&mut h, "動き");
        click(&mut h, "現れる");
        assert!(doc(&h).state.playing);
        key(&mut h, Key::Space);
        key(&mut h, Key::Home);
        let made = keys(&h, "opacity");
        assert_eq!(made.len(), 2);
        assert_eq!([number(&made[0]), number(&made[1])], [0., rest]);
    }
    click(&mut h, "動き");
    click(&mut h, "落ちて弾む");
    key(&mut h, Key::Space);
    let fall = keys(&h, "position.y");
    assert!(number(&fall[0]) < 0. && number(fall.last().unwrap()) == 0.);
    ctrl(&mut h, Key::Z);
    assert!(keys(&h, "position.y").is_empty());
    assert_eq!(keys(&h, "opacity").len(), 2);
}

// 見本を付けても作品の長さは延びず、寄る動きを二度付けても大きくなり続けない。
#[test]
fn sample_motions_end_inside_the_work() {
    use crate::ui::motion::{duration, key_time, preset};
    let mut h = ready();
    stroke(&mut h);
    let id = doc(&h).editor.project().layers()[0].uid();
    let d = h.state_mut().doc.as_mut().unwrap();
    let end = duration(d.editor.project());
    for from in [0., end * 0.4] {
        for name in preset::NAMES {
            d.state.playing = false;
            d.editor.workspace().time = from;
            preset::apply(d, name);
            let p = d.editor.project();
            assert!(!p.motion_keys().is_empty(), "{name}");
            for k in p.motion_keys() {
                assert!(key_time(p, k) < end - 1e-6, "{name} {from}");
            }
            d.editor.undo();
        }
    }
    for _ in 0..2 {
        d.state.playing = false;
        d.editor.workspace().time = 0.;
        preset::apply(d, "寄る");
        let sizes: Vec<_> = d
            .editor
            .project()
            .keys(&id.at("scale.x"))
            .iter()
            .map(|k| k.value.number().unwrap())
            .collect();
        assert_eq!(sizes, [1., 1.15]);
    }
}

// 家の中に描いた窓だけに動きを付けても、家は動かず、絵も重なりも変わらない。
/// 流しながら題字を押して動きを付けても、題字は手を離した所に留まり、動きは見始めた所から付く。
#[test]
fn a_motion_added_while_playing_starts_where_playback_began() {
    use super::drawing::drag;
    use theo_core::{Content, Layer};
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    let stage = d.editor.project().selected_stage();
    let mut title = Layer::screen(2, stage, "題字".into(), Content::Text);
    for (k, v) in [("size", 20.), ("position.x", 60.), ("position.y", 40.)] {
        title.values.insert(k.into(), Value::Number(v));
    }
    title
        .values
        .insert("text".into(), Value::Text("灯り".into()));
    d.apply_ops(vec![Op::Layer(Box::new(title), 1)]);
    d.editor.workspace().selected = 2;
    d.draw_tool("選択");
    let place = |h: &H| {
        let l = doc(h).editor.project().layers()[1].clone();
        (
            l.values["position.x"].clone(),
            l.values["position.y"].clone(),
        )
    };
    let before = place(&h);
    let at = {
        let d = doc(&h);
        let r = crate::ui::arrange::bounds(d.editor.project(), &d.editor.project().layers()[1]);
        let (w, height) = d.editor.project().size();
        r.unwrap().center() - pos2(w as f32 / 2., height as f32 / 2.)
    };
    key(&mut h, Key::Space);
    assert!(doc(&h).state.playing);
    let zoom = doc(&h).follow_image.width() / doc(&h).editor.project().size().0 as f32;
    drag(&mut h, at * zoom, at * zoom);
    for _ in 0..5 {
        h.step();
    }
    click(&mut h, "動き");
    click(&mut h, "横から入る");
    let p = doc(&h).editor.project();
    let first = p
        .motion_keys()
        .iter()
        .map(|k| crate::ui::motion::key_time(p, k))
        .fold(9., f64::min);
    assert_eq!(first, 0.);
    // 付けた直後は、その動きのキーがまとめて選ばれている。
    assert!(doc(&h).state.motion.selected_keys());
    key(&mut h, Key::Space);
    drag(&mut h, vec2(-20., -20.), vec2(-20., -20.));
    assert_eq!(place(&h), before);
}

#[test]
fn a_motion_on_one_drawn_shape_leaves_the_others_still() {
    use super::drawing::drag;
    let mut h = ready();
    key(&mut h, Key::R);
    let shapes = [
        (vec2(-26., -20.), vec2(20., 22.)),
        (vec2(-10., -14.), vec2(0., 14.)),
        (vec2(6., -14.), vec2(14., 14.)),
    ];
    for (a, b) in shapes {
        drag(&mut h, a, b);
    }
    let picture = |h: &H, time: f64| {
        let mut p = doc(h).editor.project().clone();
        p.workspace.time = time;
        let mut cache = Default::default();
        let f = theo_core::evaluate(&p, p.selected_stage(), time.into(), &mut cache);
        let f = f.unwrap();
        let mut all = vec![];
        for l in p.layers() {
            let n = f.values[&l.uid().at("opacity")].value.number().unwrap();
            all.push((
                l.name.clone(),
                crate::ui::drawing::vector(l).unwrap().len(),
                n,
            ));
        }
        all
    };
    let lines = |h: &H| {
        let p = doc(h).editor.project();
        let all = p.layers().iter().filter_map(crate::ui::drawing::vector);
        all.flatten().cloned().collect::<Vec<_>>()
    };
    let before = lines(&h);
    assert_eq!(before.len(), 3);
    // 真ん中の窓を選ぶ。
    key(&mut h, Key::V);
    drag(&mut h, vec2(-10., 0.), vec2(-10., 0.));
    click(&mut h, "動き");
    click(&mut h, "現れる");
    key(&mut h, Key::Space);
    key(&mut h, Key::Home);
    assert_eq!(lines(&h), before);
    let start = picture(&h, 0.);
    assert_eq!(start.iter().map(|l| l.1).collect::<Vec<_>>(), [1, 1, 1]);
    assert_eq!(
        start.iter().map(|l| l.2).collect::<Vec<_>>(),
        [255., 0., 255.],
        "{start:?}"
    );
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers().len(), 1);
    assert_eq!(lines(&h), before);
    // 自動記録中に引くと、その時刻の位置になる。
    drag(&mut h, vec2(-10., 0.), vec2(-10., 0.));
    click(&mut h, "自動記録");
    for _ in 0..12 {
        key(&mut h, Key::ArrowRight);
    }
    drag(&mut h, vec2(-10., 0.), vec2(-10., -12.));
    let d = doc(&h);
    let p = d.editor.project();
    let id = theo_core::Id(Kind::Layer, p.workspace.selected);
    assert_eq!(lines(&h), before);
    let keys = p.keys(&id.at("position.y"));
    assert_eq!(keys.len(), 2, "{}", d.error);
    assert_eq!(keys[0].value.number().unwrap(), 0.);
    assert!(keys[1].value.number().unwrap() < -5.);
}

// 時間の欄は上端を引いて広げられ、開き直しても残る。
#[test]
fn dragging_the_top_edge_makes_room_for_more_rows() {
    let mut h = ready();
    click(&mut h, "タイムライン");
    let edge = |h: &H| h.get_by_label("タイムラインの高さを変える").rect();
    let before = edge(&h);
    let start = before.center();
    drag(&mut h, start, start - vec2(0., 60.));
    h.run_steps(2);
    let after = edge(&h);
    assert!(before.center().y - after.center().y > 40.);
    click(&mut h, "タイムラインを閉じる");
    click(&mut h, "タイムライン");
    h.run_steps(2);
    assert_eq!(edge(&h), after);
}
