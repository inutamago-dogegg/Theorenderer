use super::*;
use theo_core::Content;
fn drag(h: &mut H, a: Vec2, b: Vec2) {
    let c = doc(h).rect.center();
    h.hover_at(c + a);
    h.step();
    h.drag_at(c + a);
    h.step();
    h.hover_at(c + b);
    h.step();
    h.drop_at(c + b);
    h.run_steps(4);
}
fn count(h: &H) -> usize {
    let d = doc(h);
    let layer = &d.editor.project().layers()[d.selected_index()];
    let Content::Vector(lines) = &layer.content else {
        panic!("{} {:?}", d.error, layer.content)
    };
    lines.len()
}
#[test]
fn drawing_cancel_and_edit() {
    let mut h = ready();
    key(&mut h, Key::R);
    let c = doc(&h).rect.center();
    h.drag_at(c);
    h.step();
    h.hover_at(c + vec2(40., 40.));
    h.step();
    key(&mut h, Key::Escape);
    h.drop_at(c + vec2(40., 40.));
    h.run_steps(3);
    assert_eq!(doc(&h).editor.project().layers().len(), 1);
    drag(&mut h, vec2(-50., -40.), vec2(50., 40.));
    assert_eq!(count(&h), 1);
    key(&mut h, Key::V);
    let before = doc(&h).editor.project().layers()[1].content.clone();
    drag(&mut h, vec2(-48., -40.), vec2(-48., -40.));
    assert_eq!(doc(&h).editor.project().layers()[1].content, before);
    drag(&mut h, vec2(-50., -40.), vec2(-30., -20.));
    assert_ne!(doc(&h).editor.project().layers()[1].content, before);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers()[1].content, before);
}
#[test]
fn drawing_sample_and_release_with_alt() {
    let mut h = ready();
    key(&mut h, Key::L);
    let c = doc(&h).rect.center();
    let color = doc(&h).editor.project().workspace.brush.color;
    h.hover_at(c);
    h.step();
    h.drag_at(c);
    h.step();
    h.hover_at(c + vec2(60., 0.));
    h.step();
    h.event(Event::ModifiersChanged(Modifiers::ALT));
    h.event(Event::PointerButton {
        pos: c + vec2(60., 0.),
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::ALT,
    });
    h.run_steps(2);
    assert_eq!(count(&h), 1);
    p0::sample_at(&mut h, c + vec2(0., 40.));
    assert_eq!(doc(&h).editor.project().workspace.brush.color, [255; 3]);
    p0::sample_at(&mut h, c + vec2(30., 0.));
    assert_eq!(doc(&h).editor.project().workspace.brush.color, color);
}
#[test]
fn narrow_layer_actions_fit_one_row() {
    let mut h = ready();
    h.set_size(vec2(1280., 800.) / 1.5);
    h.run_steps(5);
    let add = h.get_by_label("＋ 線や形を描く").rect();
    for name in ["複製", "一緒に直す複製"] {
        let button = h.get_by_label(name).rect();
        assert!(add.y_range().contains(button.center().y));
    }
    click(&mut h, "一緒に直す複製");
    assert_eq!(doc(&h).editor.project().layers().len(), 2);
}
#[test]
fn drawing_linked_grid_undo() {
    let mut h = ready();
    click(&mut h, "一緒に直す複製");
    key(&mut h, Key::P);
    stroke(&mut h);
    let layers = doc(&h).editor.project().layers();
    assert!(!layers[0].tiles().is_empty());
    assert_eq!(layers[0].tiles(), layers[1].tiles());
    ctrl(&mut h, Key::Z);
    assert!(
        doc(&h)
            .editor
            .project()
            .layers()
            .iter()
            .all(|l| l.tiles().is_empty())
    );
}
#[test]
fn drawing_workflow() {
    let mut h = ready();
    key(&mut h, Key::P);
    stroke(&mut h);
    key(&mut h, Key::R);
    drag(&mut h, vec2(-60., -48.), vec2(60., 48.));
    assert_eq!(count(&h), 1);
    key(&mut h, Key::O);
    drag(&mut h, vec2(-25., -25.), vec2(25., 25.));
    assert_eq!(count(&h), 2);
    click(&mut h, "くり抜く");
    key(&mut h, Key::L);
    stroke(&mut h);
    assert_eq!(count(&h), 3);
    key(&mut h, Key::E);
    stroke(&mut h);
    assert_eq!(count(&h), 2);
    ctrl(&mut h, Key::Z);
    assert_eq!(count(&h), 3);
    click(&mut h, "一緒に直す複製");
    key(&mut h, Key::C);
    stroke(&mut h);
    assert_eq!(count(&h), 4);
    assert_eq!(
        doc(&h).editor.project().layers()[1].content,
        doc(&h).editor.project().layers()[2].content
    );
    click(&mut h, "切り離す");
    key(&mut h, Key::B);
    stroke(&mut h);
    assert_eq!(count(&h), 5);
    assert_ne!(
        doc(&h).editor.project().layers()[1].content,
        doc(&h).editor.project().layers()[2].content
    );
    idle(&mut h);
    let path = doc(&h).path.clone();
    let copy = doc(&h).editor.project().layers()[2].content.clone();
    drop(h);
    let mut h = harness(path.parent().unwrap());
    h.state_mut().open(path);
    h.run_steps(6);
    assert_eq!(doc(&h).editor.project().layers()[2].content, copy);
}
#[test]
fn drawing_images() {
    let dir = env::var_os("THEO_DRAW_IMAGES")
        .map(PathBuf::from)
        .unwrap_or_else(root);
    fs::create_dir_all(&dir).unwrap();
    for (name, size) in [("normal", vec2(1280., 800.)), ("narrow", vec2(900., 650.))] {
        let path = root();
        let state = p0::screen_state();
        let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
        let mut app = Studio::new(path.join("config"), path.clone(), Some(state));
        let mut e = Editor::new(Project::new("水辺の灯り".into(), 480, 320).unwrap());
        for (x, y, width, color) in [
            (240., 160., 600., [34, 59, 75]),
            (240., 300., 250., [46, 94, 107]),
            (295., 112., 98., [247, 181, 101]),
        ] {
            e.workspace().brush.color = color;
            e.workspace().brush.diameter = width;
            e.begin([x, y]).unwrap();
            e.finish(false);
        }
        e.workspace().brush.diameter = 5.;
        e.workspace().brush.color = [252, 213, 147];
        let folder = path.join("水辺の灯り");
        storage::Writer::new(folder.clone())
            .submit(e.project(), Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        app.open(folder);
        let mut h = Harness::builder()
            .renderer(gpu)
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(size)
            .build_ui_state(studio_ui, app);
        h.run_steps(6);
        for (tool, a, b) in [
            (Key::R, [-130., -90.], [130., 95.]),
            (Key::L, [-130., 35.], [130., 35.]),
            (Key::C, [-100., 72.], [88., 46.]),
        ] {
            key(&mut h, tool);
            drag(&mut h, a.into(), b.into());
        }
        assert_eq!(count(&h), 3);
        key(&mut h, Key::V);
        idle(&mut h);
        h.render()
            .unwrap()
            .save(dir.join(format!("{name}.png")))
            .unwrap();
    }
}

fn save_for_reopen(h: &mut H) {
    h.state_mut().doc.as_mut().unwrap().write(Mode::Save);
    idle(h);
    let d = doc(h);
    assert!(!d.dirty && d.error.is_empty(), "{}", d.error);
}

#[test]
fn drawing_canal_images() {
    use theo_core::{Kind, Value, drawing as geo};
    let dir = env::var_os("THEO_DRAW_IMAGES")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/images/drawing")
        });
    fs::create_dir_all(&dir).unwrap();
    for (name, size) in [
        ("canal", vec2(1280., 800.)),
        ("canal-narrow", vec2(900., 650.)),
    ] {
        let path = root();
        let state = p0::screen_state();
        let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
        let app = Studio::new(path.join("config"), path.clone(), Some(state));
        let mut h = Harness::builder()
            .renderer(gpu)
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(size)
            .build_ui_state(studio_ui, app);
        h.run_steps(5);
        click(&mut h, "見本");
        click(&mut h, "潮見の水路");
        wait(&mut h, |s| s.doc.is_some());
        h.run_steps(5);
        click(&mut h, "錆を描く");
        let scale = doc(&h).rect.width() / 1280.;
        let at = |x: f32, y: f32| vec2(x - 640., y - 360.) * scale;
        h.state_mut()
            .doc
            .as_mut()
            .unwrap()
            .editor
            .workspace()
            .brush
            .color = [195, 91, 47];
        drag(&mut h, at(743., 319.), at(803., 319.));
        drag(&mut h, at(790., 321.), at(790., 350.));
        let p = doc(&h).editor.project();
        let rust = &p.layers()[doc(&h).selected_index()];
        assert!(!rust.tiles().is_empty());
        let gate = geo::base(p, rust).uid();
        let rust = rust.uid();
        click(&mut h, "番号を描く");
        h.state_mut()
            .doc
            .as_mut()
            .unwrap()
            .editor
            .workspace()
            .brush
            .color = [255, 239, 182];
        drag(&mut h, at(588., 350.), at(633., 350.));
        drag(&mut h, at(633., 350.), at(602., 399.));
        assert_eq!(count(&h), 2);
        click(&mut h, "はみ出し可");
        let p = doc(&h).editor.project();
        let number = p.layers()[doc(&h).selected_index()].uid();
        assert_eq!(
            p.read_value(&number.at("spill")).unwrap(),
            Value::Bool(true)
        );
        let ops = p
            .layers()
            .iter()
            .filter(|l| l.values.contains_key("mechanism"))
            .map(|l| theo_core::Op::Set(l.uid().at("opening"), Value::Number(68.)))
            .collect();
        h.state_mut().doc.as_mut().unwrap().apply_ops(ops);
        h.run_steps(5);
        save_for_reopen(&mut h);
        h.render()
            .unwrap()
            .save(dir.join(format!("{name}.png")))
            .unwrap();
        let folder = doc(&h).path.clone();
        drop(h);
        let p = storage::open(&folder).unwrap();
        for id in [number, rust] {
            let l = p.layer(id).unwrap();
            assert_eq!(geo::base(&p, l).uid(), gate);
            assert!((geo::pose(&p, l, None).screen([640., 400.])[1] - 277.6).abs() < 1e-6);
        }
        assert!(!p.layer(rust).unwrap().tiles().is_empty());
        assert!(matches!(&p.layer(number).unwrap().content,Content::Vector(v) if v.len()==2));
        let wheel = p.layers().iter().find(|l| l.name == "歯車").unwrap();
        let pose = geo::pose(&p, wheel, None);
        let a = [710., 216.];
        assert!(geo::len(geo::sub(pose.local(pose.screen(a)), a)) < 1e-8);
        assert_eq!(p.items(Kind::Paint).count(), 0);
    }
}

#[test]
fn drawing_turn_replace_and_pin() {
    use theo_core::{FIRST, Id as Obj, Item, Kind, Layer, Op, Value};
    let path = root();
    let folder = path.join("球");
    let mut e = Editor::new(Project::new("球".into(), 320, 200).unwrap());
    let cam = Obj(Kind::Camera, 1);
    let ball = Obj(Kind::Object, 1);
    e.manual(vec![
        Op::Create(Item::new(cam, Some(FIRST)).with("position.z", Value::Number(4.))),
        Op::Set(FIRST.at("camera"), Value::Ref(Some(cam))),
        Op::Create(
            Item::new(ball, Some(FIRST))
                .with("shape", Value::Choice("sphere".into()))
                .with("size", Value::Vec3([2.; 3])),
        ),
        Op::Layer(
            Box::new(Layer::screen(2, FIRST, "球".into(), Content::Scene3D)),
            1,
        ),
    ])
    .unwrap();
    storage::Writer::new(folder.clone())
        .submit(e.project(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let dir = env::var_os("THEO_DRAW_IMAGES")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/images/drawing")
        });
    fs::create_dir_all(&dir).unwrap();
    let state = p0::screen_state();
    let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
    let mut h = Harness::builder()
        .renderer(gpu)
        .with_step_dt(1. / 30.)
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(path.join("config"), path.join("projects"), Some(state)),
        );
    let capture = |h: &mut H, name: &str| {
        for (suffix, size) in [("", vec2(1280., 800.)), ("-narrow", vec2(900., 650.))] {
            h.set_size(size);
            h.run_steps(5);
            h.render()
                .unwrap()
                .save(dir.join(format!("{name}{suffix}.png")))
                .unwrap();
        }
        h.set_size(vec2(1280., 800.));
        h.run_steps(5);
    };
    h.state_mut().open(folder.clone());
    h.run_steps(6);
    if doc(&h).screen_id() == "scene" {
        click(&mut h, "重なり");
    }
    click(&mut h, "立体に描く");
    assert_eq!(doc(&h).screen_id(), "canvas");
    drag(&mut h, Vec2::ZERO, Vec2::ZERO);
    drag(&mut h, vec2(-5., 0.), vec2(5., 0.));
    let p = doc(&h).editor.project();
    let paint = p.items(Kind::Paint).next().unwrap();
    let ink = paint.link("layer").unwrap();
    let paint = paint.id;
    assert!(!p.layer(ink).unwrap().tiles().is_empty());
    capture(&mut h, "surface");
    click(&mut h, "複製");
    let d = h.state_mut().doc.as_mut().unwrap();
    let p = d.editor.project();
    let copy = p.layers()[d.selected_index()].uid();
    assert_ne!(ink, copy);
    assert!(
        p.items(Kind::Paint)
            .any(|i| i.link("layer") == Some(copy) && i.link("object") == Some(ball))
    );
    d.editor.edit(theo_core::Edit::Delete).unwrap();
    assert_eq!(d.editor.project().items(Kind::Paint).count(), 1);
    d.editor.undo();
    assert_eq!(d.editor.project().items(Kind::Paint).count(), 2);
    d.editor.redo();
    d.editor.workspace().selected = ink.1;
    d.apply_ops(vec![Op::Set(ball.at("rotation.y"), Value::Number(180.))]);
    h.run_steps(4);
    key(&mut h, Key::V);
    drag(&mut h, Vec2::ZERO, Vec2::ZERO);
    assert_eq!(doc(&h).editor.project().items(Kind::Paint).count(), 1);
    key(&mut h, Key::B);
    drag(&mut h, Vec2::ZERO, vec2(5., 0.));
    let d = h.state_mut().doc.as_mut().unwrap();
    assert_eq!(d.editor.project().items(Kind::Paint).count(), 2);
    d.editor.workspace().selected = ink.1;
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .apply_ops(vec![Op::Set(ball.at("shape"), Value::Choice("box".into()))]);
    h.run_steps(4);
    assert_eq!(
        doc(&h)
            .editor
            .project()
            .read_value(&paint.at("detached"))
            .unwrap(),
        Value::Bool(true)
    );
    capture(&mut h, "detached");
    click(&mut h, "付け直す");
    capture(&mut h, "reattach");
    drag(&mut h, Vec2::ZERO, Vec2::ZERO);
    click(&mut h, "目印を置く");
    drag(&mut h, Vec2::ZERO, Vec2::ZERO);
    assert_eq!(count(&h), 1);
    drag(&mut h, vec2(18., -8.), vec2(18., 8.));
    assert_eq!(count(&h), 2);
    capture(&mut h, "pin");
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .apply_ops(vec![Op::Set(ball.at("rotation.y"), Value::Number(205.))]);
    capture(&mut h, "pin-turned");
    save_for_reopen(&mut h);
    drop(h);
    let p = storage::open(&folder).unwrap();
    assert_eq!(
        p.read_value(&paint.at("detached")).unwrap(),
        Value::Bool(false)
    );
    assert!(!p.layer(ink).unwrap().tiles().is_empty());
    assert!(
        p.items(Kind::Paint)
            .any(|i| i.link("object") == Some(ball) && i.values.contains_key("pin"))
    );
    let pin = p
        .items(Kind::Paint)
        .find(|i| i.values.contains_key("pin"))
        .unwrap();
    assert!(
        matches!(&p.layer(pin.link("layer").unwrap()).unwrap().content,
        Content::Vector(lines) if lines.len() == 2)
    );
}

#[test]
fn drawing_glb_without_uv() {
    use render::scene::surface;
    use theo_core::{Cache, Kind, Op, Value, evaluate};
    let mut h = ready();
    let file = root().join("三角.glb");
    fs::write(&file, triangle_glb()).unwrap();
    let d = h.state_mut().doc.as_mut().unwrap();
    assert!(REG.route(
        d,
        &incoming::Target::Screen("scene"),
        incoming::Input::File(file),
        Pos2::ZERO
    ));
    wait(&mut h, |s| {
        s.doc.as_ref().is_some_and(|d| {
            d.editor
                .project()
                .items(Kind::Object)
                .any(|i| i.link("model").is_some())
        })
    });
    let d = h.state_mut().doc.as_mut().unwrap();
    let p = d.editor.project();
    let obj = p
        .items(Kind::Object)
        .find(|i| i.link("model").is_some())
        .unwrap()
        .id;
    let cam = p.item(p.selected_stage()).unwrap().link("camera").unwrap();
    let mut ops = vec![];
    for id in [cam, obj] {
        for axis in ["x", "y", "z"] {
            ops.push(Op::Set(
                id.at(&format!("rotation.{axis}")),
                Value::Number(0.),
            ));
            let pos = if id == cam {
                if axis == "z" { 3. } else { 0.25 }
            } else {
                0.
            };
            ops.push(Op::Set(
                id.at(&format!("position.{axis}")),
                Value::Number(pos),
            ));
        }
    }
    d.apply_ops(ops);
    let p = d.editor.project();
    let mut cache = Cache::default();
    let f = evaluate(p, p.selected_stage(), 0.0.into(), &mut cache).unwrap();
    let scene = surface::scene(p, f).unwrap();
    assert_eq!(scene.pick(0.5, 0.5), Some(obj));
    assert!(surface::pin(&scene, f, obj, p.size(), [160, 100]).is_some());
    let item = theo_core::Item::new(theo_core::Id(Kind::Paint, 1), Some(p.selected_stage()))
        .with("object", Value::Ref(Some(obj)))
        .with("view", surface::capture(&scene, f, obj).unwrap());
    let mut src = vec![[0; 4]; 320 * 200];
    src[32160] = [123, 86, 42, 255];
    let dst = surface::project(
        &render::Input {
            project: p,
            frame: f,
            draft: false,
            layer: None,
        },
        &item,
        &src,
    )
    .unwrap();
    assert_eq!(dst[32160], src[32160]);
}
