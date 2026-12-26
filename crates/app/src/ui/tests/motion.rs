use super::*;
use theo_core::{Curve, Id as Target, Item, Kind, Op, Value};
fn drag(h: &mut H, a: Pos2, b: Pos2) {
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
#[test]
fn motion_screen() {
    let path = root();
    let make_state = || {
        egui_kittest::wgpu::create_render_state(setup(), egui_wgpu::RendererOptions::PREDICTABLE)
    };
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/images/motion");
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
        click(&mut h, "時間");
        let save = |h: &mut H, tag: &str| {
            h.render()
                .unwrap()
                .save(dir.join(format!("{tag}-{w}.png")))
                .unwrap()
        };
        save(&mut h, "settings");
        click(&mut h, "高さをここから記録");
        assert_eq!(doc(&h).editor.project().keys(&a).len(), 1);
        key(&mut h, Key::End);
        let at = h.get_by_label("高さ").rect().center();
        save(&mut h, "record");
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
        drag(&mut h, at, at + vec2(34., -22.));
        assert_ne!(doc(&h).editor.project().keys(&a)[0].curve, old);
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
        drag(&mut h, pos2(left, y), pos2(left + span / 6., y));
        let keys = doc(&h).editor.project().keys(&a);
        assert_eq!(keys[0].time.seconds(), 1.);
        assert_eq!(keys[1].time.seconds(), 119. / 30.);
        click(&mut h, "コピー");
        key(&mut h, Key::Home);
        click(&mut h, "貼り付け");
        assert_eq!(doc(&h).editor.project().keys(&a).len(), 4);
        let before = doc(&h).editor.project().motion_keys().to_vec();
        click(&mut h, "貼り付け");
        assert_eq!(doc(&h).editor.project().motion_keys(), before);
        assert!(doc(&h).error.contains("空いているコマ"));
        click(&mut h, "削除");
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
fn motion_recording() {
    let mut h = ready();
    click(&mut h, "時間");
    let id = doc(&h).editor.project().layers()[0].uid();
    let a = id.at("opacity");
    let at = h
        .get_by_label("不透明度をここから記録")
        .rect()
        .left_center()
        - vec2(24., 0.);
    drag(&mut h, at, at - vec2(30., 0.));
    assert!(doc(&h).editor.project().keys(&a).is_empty());
    assert!(doc(&h).editor.project().layers()[0].opacity < 255);
    click(&mut h, "自動記録");
    key(&mut h, Key::ArrowLeft);
    assert_eq!(doc(&h).editor.project().workspace.time, 179. / 30.);
    drag(&mut h, at, at - vec2(30., 0.));
    assert_eq!(doc(&h).editor.project().keys(&a).len(), 1);
    key(&mut h, Key::ArrowRight);
    assert_eq!(doc(&h).editor.project().workspace.time, 0.);
    click(&mut h, "不透明度を今の値で固定して全キーを削除");
    assert!(doc(&h).editor.project().keys(&a).is_empty());
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().keys(&a).len(), 1);
}
