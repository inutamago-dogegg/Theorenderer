use super::*;
use theo_core::{Curve, Id as Target, Item, Kind, Op, Value};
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
        click(&mut h, "値");
        save(&mut h, "curve-empty");
        click(&mut h, "高さをここから記録");
        assert_eq!(doc(&h).editor.project().keys(&a).len(), 1);
        key(&mut h, Key::End);
        let at = h.get_by_label("高さ").rect().center();
        save(&mut h, "record");
        click(&mut h, "値");
        save(&mut h, "curve-one-key");
        click(&mut h, "キー");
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
        click(&mut h, "長さと繰り返し");
        click(&mut h, "選んだキーを繰り返す");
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

        click(&mut h, "キー");
        key(&mut h, Key::Home);
        let other = Target(Kind::Object, 2);
        let d = h.state_mut().doc.as_mut().unwrap();
        d.apply_ops(vec![Op::Create(Item::new(other, Some(stage)))]);
        d.select([id, other]);
        h.run_steps(4);
        let original = doc(&h).editor.project().keys(&a).to_vec();
        assert_eq!(original[0].time.seconds(), 0.);
        click(&mut h, "高さをここから記録");
        let other_height = other.at("position.y");
        assert_eq!(doc(&h).editor.project().keys(&other_height).len(), 1);
        click(&mut h, "削除");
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
    click(&mut h, "値");
    click(&mut h, "時間軸でキーを選ぶ");
    click(&mut h, "不透明度を今の値で固定して全キーを削除");
    assert!(doc(&h).editor.project().keys(&a).is_empty());
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().keys(&a).len(), 1);
}

#[test]
fn motion_path_screen() {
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
        click(&mut h, "時間");
        let save = |h: &mut H, tag: &str| {
            h.render()
                .unwrap()
                .save(dir.join(format!("{tag}-{w}.png")))
                .unwrap()
        };

        click(&mut h, "道筋");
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
        drag(&mut h, center, center - vec2(0., unit * 1.6));
        let keys = doc(&h).editor.project().keys(&a);
        assert_eq!(keys.len(), 3, "{}", doc(&h).error);
        assert_eq!(keys[0].value, Value::Number(0.));
        assert_eq!(keys[2].value, Value::Number(0.));
        let handle = center - vec2(2., 1.6 / 3.) * unit;
        drag(&mut h, handle, handle - vec2(0., unit));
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
        click(&mut h, "時間");
        let save = |h: &mut H, tag: &str| {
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
        click(&mut h, "節目と姿勢");
        click(&mut h, "姿勢を残す");
        click(&mut h, "節目にする");
        key(&mut h, Key::K);
        click(&mut h, "姿勢を残す");
        click(&mut h, "閉");
        save(&mut h, "pose-closed");
        assert_eq!(
            doc(&h).displayed().read_value(&a).unwrap(),
            Value::Number(-1.)
        );
        assert_eq!(doc(&h).editor.project().keys(&a).len(), 2);
        assert!(doc(&h).displayed().keys(&a).is_empty(), "{}", doc(&h).error);
        click(&mut h, "開");
        save(&mut h, "pose-open");
        assert_eq!(
            doc(&h).displayed().read_value(&a).unwrap(),
            Value::Number(1.)
        );
        key(&mut h, Key::Space);
        assert!(doc(&h).state.playing);
        assert_eq!(doc(&h).displayed().keys(&a).len(), 2);
        click(&mut h, "閉");
        assert!(!doc(&h).state.playing);
        assert_eq!(
            doc(&h).displayed().read_value(&a).unwrap(),
            Value::Number(-1.)
        );
        click(&mut h, "試写を終える");
        key(&mut h, Key::Home);
        key(&mut h, Key::K);
        for label in ["揺れて収まる", "溜め", "行き過ぎ", "後を追う", "前後の残像"]
        {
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
        click(&mut h, "後を追う");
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
        click(&mut h, "ここへ移す");
        assert_eq!(doc(&h).editor.project().keys(&flag_y), unrelated);
        click(&mut h, "閉");
        assert!(doc(&h).displayed().keys(&a).is_empty());
        assert_eq!(doc(&h).displayed().keys(&flag_y), unrelated);
        click(&mut h, "試写を終える");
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
