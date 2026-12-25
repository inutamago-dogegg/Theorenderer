use super::*;
use egui_kittest::{Harness, kittest::Queryable};
use std::{
    process::{Command, Stdio},
    time::Instant,
};
type H = Harness<'static, Studio>;
fn root() -> PathBuf {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/tmp")
        .join(format!(
            "ui-{}-{:?}-{}",
            std::process::id(),
            std::thread::current().id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir_all(&path).unwrap();
    path.canonicalize().unwrap()
}
fn harness(path: &std::path::Path) -> H {
    Harness::builder()
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            |ui, s: &mut Studio| s.show(ui),
            Studio::new(path.join("config"), path.join("projects"), None),
        )
}
fn click(h: &mut H, name: &str) {
    h.get_by_label(name).click();
    h.run_steps(4);
}
fn wait(h: &mut H, done: impl Fn(&Studio) -> bool) {
    let start = Instant::now();
    while !done(h.state()) {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{} {:?}",
            h.state().error,
            h.state().dialog
        );
        std::thread::sleep(Duration::from_millis(10));
        h.step();
    }
    h.run_steps(3);
}
fn ready() -> H {
    let path = root();
    let mut h = harness(&path);
    let mut p = Project::new("試験".into(), 320, 200).unwrap();
    p.white = true;
    let dir = path.join("試験");
    storage::Writer::new(dir.clone())
        .submit(&p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    h.state_mut().open(dir, None);
    h.run_steps(5);
    h
}
fn doc(h: &H) -> &Doc {
    h.state().doc.as_ref().unwrap()
}
fn stroke(h: &mut H) {
    let pos = doc(h).rect.center();
    h.hover_at(pos);
    h.step();
    h.drag_at(pos);
    h.step();
    h.hover_at(pos + vec2(40., 0.));
    h.step();
    h.drop_at(pos + vec2(40., 0.));
    h.run_steps(2);
}
fn key(h: &mut H, key: Key) {
    h.key_press(key);
    h.run_steps(3)
}
fn ctrl(h: &mut H, key: Key) {
    h.key_press_modifiers(Modifiers::CTRL, key);
    h.run_steps(4)
}
#[test]
fn management_create_and_missing() {
    let path = root();
    let mut h = harness(&path);
    click(&mut h, "新規作成");
    h.event(Event::Text("あさ".into()));
    h.run_steps(2);
    click(&mut h, "透明");
    click(&mut h, "作成");
    wait(&mut h, |s| s.doc.is_some());
    assert!(!doc(&h).editor.project().white);
    assert_eq!(doc(&h).editor.project().name, "あさ");
    click(&mut h, "‹ 作品一覧");
    wait(&mut h, |s| s.doc.is_none());
    click(&mut h, "新規作成");
    h.event(Event::Text("あさ".into()));
    h.run_steps(2);
    click(&mut h, "作成");
    assert!(h.state().error.contains("同じ名前"));
    click(&mut h, "キャンセル");
    let old = h.state().recent[0].path.clone();
    let new = path.join("移動先");
    fs::rename(&old, &new).unwrap();
    let pos = h.get_by_label("あさ").rect().center();
    h.hover_at(pos);
    h.step();
    h.drag_at(pos);
    h.step();
    h.drop_at(pos);
    h.run_steps(4);
    assert!(h.state().error.contains("場所"));
    h.state_mut().location = new.display().to_string();
    click(&mut h, "この作品を開く");
    assert_eq!(doc(&h).path, new);
}
#[test]
fn stroke_layers_and_keys() {
    let mut h = ready();
    stroke(&mut h);
    assert_eq!(doc(&h).editor.project().layers()[0].pixel(160, 100)[3], 255);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers()[0].pixel(160, 100)[3], 0);
    ctrl(&mut h, Key::Y);
    key(&mut h, Key::E);
    stroke(&mut h);
    assert_eq!(doc(&h).editor.project().layers()[0].pixel(160, 100)[3], 0);
    key(&mut h, Key::B);
    let pos = doc(&h).rect.center();
    h.hover_at(pos);
    h.step();
    h.drag_at(pos);
    h.step();
    key(&mut h, Key::Escape);
    h.drop_at(pos);
    h.step();
    assert_eq!(doc(&h).editor.project().layers()[0].pixel(160, 100)[3], 0);
    click(&mut h, "表示");
    stroke(&mut h);
    assert!(doc(&h).error.contains("非表示"));
    click(&mut h, "表示");
    click(&mut h, "追加");
    assert_eq!(doc(&h).editor.project().layers().len(), 2);
    click(&mut h, "下へ");
    assert_eq!(doc(&h).editor.project().layers()[0].id, 2);
    click(&mut h, "削除");
    assert_eq!(doc(&h).editor.project().layers().len(), 1);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers().len(), 2);
}
#[test]
fn zoom_pan_layout_commands_ime() {
    let mut h = ready();
    assert!(doc(&h).rect.width() > 700.);
    let center = doc(&h).rect.center();
    let p = center + vec2(42., 16.);
    h.hover_at(p);
    h.step();
    h.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        delta: vec2(0., 60.),
        modifiers: Modifiers::NONE,
    });
    h.run_steps(5);
    let w = &doc(&h).editor.project().workspace;
    assert!(w.zoom > 1.);
    assert!(((p - center - Vec2::from(w.pan)) / w.zoom - (p - center)).length() < 0.1);
    key(&mut h, Key::H);
    h.drag_at(p);
    h.step();
    h.hover_at(p + vec2(80., 0.));
    h.step();
    h.drop_at(p + vec2(80., 0.));
    h.step();
    assert!(doc(&h).editor.project().workspace.pan[0] > 10.);
    click(&mut h, "全体を表示");
    assert_eq!(doc(&h).editor.project().workspace.pan, [0.; 2]);
    key(&mut h, Key::Tab);
    assert!(doc(&h).solo);
    key(&mut h, Key::Tab);
    assert!(!doc(&h).solo);
    ctrl(&mut h, Key::K);
    assert_eq!(h.state().dialog, Some(Dialog::Commands));
    h.event(Event::Text("消し".into()));
    h.run_steps(3);
    h.get_by_label("消しゴム    E");
    key(&mut h, Key::Escape);
    assert_eq!(h.state().dialog, None);
    h.event(Event::Ime(ImeEvent::Preedit {
        text: "え".into(),
        active_range_chars: None,
    }));
    key(&mut h, Key::E);
    assert!(doc(&h).hand);
    h.event(Event::Ime(ImeEvent::Commit("え".into())));
    h.step();
    key(&mut h, Key::E);
    assert!(doc(&h).editor.project().workspace.brush.erase);
}
#[test]
fn save_failure_and_reopen() {
    let mut h = ready();
    stroke(&mut h);
    let path = doc(&h).path.clone();
    let lock = fs::File::options()
        .write(true)
        .open(path.join(".write.lock"))
        .unwrap();
    lock.lock().unwrap();
    ctrl(&mut h, Key::S);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    assert!(doc(&h).dirty && doc(&h).error.contains("失敗"));
    assert_eq!(doc(&h).editor.project().layers()[0].pixel(160, 100)[3], 255);
    drop(lock);
    click(&mut h, "‹ 作品一覧");
    click(&mut h, "キャンセル");
    assert!(doc(&h).dirty);
    click(&mut h, "‹ 作品一覧");
    click(&mut h, "保存");
    wait(&mut h, |s| s.doc.is_none());
    let saved = storage::open(&path).unwrap();
    assert_eq!(saved.layers()[0].pixel(160, 100)[3], 255);
    assert!(!saved.workspace.layout.is_null());
    h.state_mut().open(path, None);
    h.run_steps(4);
    assert_eq!(doc(&h).editor.project(), &saved);
    stroke(&mut h);
    h.state_mut().leave(Exit::Quit);
    h.run_steps(4);
    assert_eq!(h.state().dialog, Some(Dialog::Confirm));
    click(&mut h, "保存しない");
    assert!(h.state().quit);
}
#[test]
fn crash_and_recover() {
    const FLAG: &str = "THEORENDERER_TEST_CHILD";
    if let Some(path) = env::var_os(FLAG) {
        let path = PathBuf::from(path);
        let mut h = harness(&path);
        h.state_mut().open(path.join("作品"), None);
        h.run_steps(5);
        stroke(&mut h);
        wait(&mut h, |s| {
            s.doc
                .as_ref()
                .is_some_and(|d| d.dirty && d.recover_at.is_none() && !d.waiting())
        });
        fs::write(path.join("ready"), []).unwrap();
        loop {
            std::thread::park()
        }
    }
    let path = root();
    let dir = path.join("作品");
    let p = Project::new("原画".into(), 320, 200).unwrap();
    storage::Writer::new(dir.clone())
        .submit(&p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let mut child = Command::new(env::current_exe().unwrap())
        .args(["--exact", "ui::tests::crash_and_recover"])
        .env(FLAG, &path)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while !path.join("ready").exists()
        && start.elapsed() < Duration::from_secs(20)
        && child.try_wait().unwrap().is_none()
    {
        std::thread::sleep(Duration::from_millis(25))
    }
    if child.try_wait().unwrap().is_none() {
        child.kill().unwrap()
    }
    child.wait().unwrap();
    assert!(path.join("ready").exists());
    let mut h = harness(&path);
    h.state_mut().open(dir.clone(), None);
    h.run_steps(5);
    click(&mut h, "最後の保存版を開く");
    assert_eq!(doc(&h).editor.project(), &p);
    h.state_mut().open(dir.clone(), None);
    h.run_steps(5);
    click(&mut h, "続きを開く");
    assert_eq!(doc(&h).editor.project().layers()[0].pixel(160, 100)[3], 255);
    assert_eq!(storage::open(&dir).unwrap(), p);
}
#[test]
fn shots() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/shots");
    fs::create_dir_all(&dir).unwrap();
    let path = root();
    let project = path.join("朝の湖");
    let mut p = Project::new("朝の湖".into(), 800, 500).unwrap();
    p.white = true;
    let mut e = Editor::new(p);
    for (name, color, diameter, points) in [
        ("空", [249, 212, 164], 540., vec![[0., 250.], [800., 250.]]),
        ("太陽", [222, 84, 54], 138., vec![[525., 171.]]),
        (
            "山",
            [89, 118, 127],
            155.,
            vec![
                [0., 235.],
                [165., 191.],
                [380., 309.],
                [700., 211.],
                [800., 250.],
            ],
        ),
        ("湖", [44, 75, 89], 260., vec![[0., 426.], [800., 426.]]),
        (
            "光",
            [245, 184, 119],
            9.,
            vec![
                [465., 339.],
                [571., 339.],
                [490., 363.],
                [547., 363.],
                [508., 388.],
            ],
        ),
    ] {
        if name == "空" {
            e.edit(Edit::Rename(name.into())).unwrap()
        } else {
            e.edit(Edit::Add(name.into())).unwrap()
        }
        e.workspace().brush.color = color;
        e.workspace().brush.diameter = diameter;
        e.begin(points[0]).unwrap();
        for point in &points[1..] {
            e.line(*point).unwrap()
        }
        e.finish(false);
    }
    storage::Writer::new(project.clone())
        .submit(e.project(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    for scale in [1., 1.5] {
        let state = egui_kittest::wgpu::create_render_state(
            setup(),
            egui_wgpu::RendererOptions::PREDICTABLE,
        );
        let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
        let mut app = Studio::new(path.join("config"), path.clone(), Some(state));
        app.open(project.clone(), None);
        app.finish_leave();
        let mut h = Harness::builder()
            .renderer(gpu)
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_pixels_per_point(scale)
            .with_size(vec2(1280., 800.))
            .build_ui_state(|ui, s: &mut Studio| s.show(ui), app);
        for name in ["home", "work"] {
            if name == "work" {
                h.state_mut().open(project.clone(), None)
            }
            h.run_steps(5);
            let image = h.render().unwrap();
            assert_eq!(
                image.dimensions(),
                ((1280. * scale) as u32, (800. * scale) as u32)
            );
            image
                .save(dir.join(format!("{name}-{}.png", (scale * 100.) as u32)))
                .unwrap();
        }
    }
}

fn drag(h: &mut H, from: Pos2, to: Pos2) {
    h.hover_at(from);
    h.run_steps(2);
    h.drag_at(from);
    h.step();
    for i in 1..=8 {
        h.hover_at(from + (to - from) * (i as f32 / 8.));
        h.step()
    }
    h.event(Event::PointerButton {
        pos: to,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(3);
}
#[test]
fn dock_and_session() {
    let mut h = ready();
    let path = doc(&h).path.clone();
    let original = fs::read(path.join("project.json")).unwrap();
    let old = doc(&h).rect;
    let border = pos2(old.right() + 6., old.center().y);
    drag(&mut h, border, border - vec2(75., 0.));
    assert!(
        doc(&h).rect.width() < old.width() - 40.,
        "{old:?} {:?}",
        doc(&h).rect
    );
    let tab = doc(&h).tools_rect.left_center() + vec2(16., 0.);
    let canvas = doc(&h).rect;
    drag(&mut h, tab, canvas.center());
    assert_eq!(
        doc(&h).dock.find_tab(&doc::Tab::Tools).unwrap().node,
        doc(&h).dock.find_tab(&doc::Tab::Canvas).unwrap().node
    );
    click(&mut h, "配置を初期状態に戻す");
    assert!((doc(&h).rect.width() - old.width()).abs() < 2.);
    let close = doc(&h).tools_rect.right_center() - vec2(10., 0.);
    println!("tab {:?} close {:?}", doc(&h).tools_rect, close);
    h.hover_at(close);
    h.step();
    h.drag_at(close);
    h.step();
    h.drop_at(close);
    h.run_steps(5);
    assert!(doc(&h).dock.find_tab(&doc::Tab::Tools).is_none());
    key(&mut h, Key::H);
    click(&mut h, "‹ 作品一覧");
    wait(&mut h, |s| s.doc.is_none());
    assert_eq!(fs::read(path.join("project.json")).unwrap(), original);
    h.state_mut().open(path, None);
    h.run_steps(3);
    assert!(doc(&h).hand);
    assert!(doc(&h).dock.find_tab(&doc::Tab::Tools).is_none());
}
#[test]
fn text_field_and_window_close() {
    let mut h = ready();
    let r = doc(&h).rect;
    let p = r.right_top() + vec2(60., 40.);
    drag(&mut h, p, p);
    h.event(Event::Text("海".into()));
    key(&mut h, Key::E);
    assert!(!doc(&h).editor.project().workspace.brush.erase);
    drag(&mut h, r.center(), r.center());
    assert!(doc(&h).editor.project().layers()[0].name.contains("海"));
    h.input_mut()
        .viewports
        .get_mut(&ViewportId::ROOT)
        .unwrap()
        .events
        .push(ViewportEvent::Close);
    h.run_steps(4);
    assert_eq!(h.state().dialog, Some(Dialog::Confirm));
    click(&mut h, "キャンセル");
    assert!(!h.state().quit);
}

#[test]
fn search_and_workspace_roundtrip() {
    let mut h = ready();
    let path = doc(&h).path.clone();
    click(&mut h, "追加");
    key(&mut h, Key::E);
    {
        let w = h.state_mut().doc.as_mut().unwrap().editor.workspace();
        w.brush.diameter = 24.;
        w.brush.opacity = 87;
        w.brush.color = [122, 34, 216];
        w.pan = [10., -25.];
        w.zoom = 1.5;
        w.time = 2.25;
    }
    let before = doc(&h).editor.project().workspace.clone();
    ctrl(&mut h, Key::S);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    assert!(!doc(&h).dirty);
    click(&mut h, "‹ 作品一覧");
    wait(&mut h, |s| s.doc.is_none());
    h.state_mut().search = "別の作品".into();
    h.run_steps(2);
    assert!(h.query_by_label("試験").is_none());
    h.state_mut().search = "試".into();
    h.run_steps(2);
    assert!(h.query_by_label("試験").is_some());
    let mut restored = harness(path.parent().unwrap());
    assert_eq!(restored.state().recent[0].path, path);
    restored.state_mut().open(path, None);
    restored.run_steps(3);
    let w = &doc(&restored).editor.project().workspace;
    assert_eq!(w.brush, before.brush);
    assert_eq!(w.selected, before.selected);
    assert_eq!(w.zoom, before.zoom);
    assert_eq!(w.pan, before.pan);
    assert_eq!(w.time, before.time);
}
