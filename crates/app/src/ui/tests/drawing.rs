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
