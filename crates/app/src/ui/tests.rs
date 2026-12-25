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
// egui_kittest が外側に足す 8pt を除き、実際のウィンドウと同じ面積にする。
fn studio_ui(ui: &mut Ui, s: &mut Studio) {
    let rect = ui.max_rect().expand(8.);
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect);
        s.show(ui);
    });
}
fn harness(path: &std::path::Path) -> H {
    Harness::builder()
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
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
    h.state_mut().open(dir);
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
    click(&mut h, "作品を新しく作る");
    h.event(Event::Text("あさ".into()));
    h.run_steps(2);
    click(&mut h, "透明");
    click(&mut h, "「あさ」を作る");
    wait(&mut h, |s| s.doc.is_some());
    assert!(!doc(&h).editor.project().white);
    assert_eq!(doc(&h).editor.project().name, "あさ");
    click(&mut h, "‹ 作品一覧に戻る");
    wait(&mut h, |s| s.doc.is_none());
    click(&mut h, "作品を新しく作る");
    h.event(Event::Text("あさ".into()));
    h.run_steps(2);
    click(&mut h, "「あさ」を作る");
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
    h.state_mut().picker.answers.push_back(Some(new.clone()));
    click(&mut h, "作品フォルダを選ぶ");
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
    click(&mut h, "レイヤーを追加");
    assert_eq!(doc(&h).editor.project().layers().len(), 2);
    click(&mut h, "「レイヤー2」を下へ");
    assert_eq!(doc(&h).editor.project().layers()[0].id, 2);
    click(&mut h, "「レイヤー2」を削除");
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
    click(&mut h, "作品全体を表示");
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
    idle(&mut h);
    let lock = fs::File::options()
        .write(true)
        .open(path.join(".write.lock"))
        .unwrap();
    lock.lock().unwrap();
    ctrl(&mut h, Key::S);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    assert!(doc(&h).dirty && doc(&h).error.contains("失敗"));
    assert_eq!(doc(&h).editor.project().layers()[0].pixel(160, 100)[3], 255);

    click(&mut h, "‹ 作品一覧に戻る");
    wait(&mut h, |s| s.dialog == Some(Dialog::Blocked));
    assert!(doc(&h).error.contains("残せません"));
    click(&mut h, "作品に戻る");
    assert!(doc(&h).dirty);
    click(&mut h, "‹ 作品一覧に戻る");
    wait(&mut h, |s| s.dialog == Some(Dialog::Blocked));
    let parent = path.with_file_name("別の場所");
    fs::create_dir(&parent).unwrap();
    let copy = parent.join("試験 のコピー");
    h.state_mut().picker.answers.push_back(None);
    click(&mut h, "別の場所に保存");
    assert_eq!(h.state().dialog, Some(Dialog::Blocked));
    assert_eq!(pixel(&h), 255);
    h.state_mut().picker.answers.push_back(Some(parent));
    click(&mut h, "別の場所に保存");
    wait(&mut h, |s| s.doc.is_none());
    drop(lock);
    assert_eq!(
        storage::open(&path).unwrap().layers()[0].pixel(160, 100)[3],
        0
    );
    h.state_mut().open(copy.clone());
    h.run_steps(4);
    assert_eq!(pixel(&h), 255);
    ctrl(&mut h, Key::S);
    idle(&mut h);
    let saved = storage::open(&copy).unwrap();
    assert_eq!(saved.layers()[0].pixel(160, 100)[3], 255);
    assert!(!saved.workspace.layout.is_null());
    assert_eq!(doc(&h).editor.project(), &saved);
}
fn idle(h: &mut H) {
    wait(h, |s| {
        s.doc
            .as_ref()
            .is_some_and(|d| !d.needs_write && !d.waiting())
    })
}
fn pixel(h: &H) -> u8 {
    doc(h).editor.project().layers()[0].pixel(160, 100)[3]
}
#[test]
fn switch_and_create_resume() {
    let mut h = ready();
    let first = doc(&h).path.clone();
    let second = first.with_file_name("夜");
    storage::Writer::new(second.clone())
        .submit(&Project::new("夜".into(), 320, 200).unwrap(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    stroke(&mut h);
    h.state_mut().open(second.clone());
    wait(&mut h, |s| s.doc.as_ref().unwrap().path == second);
    assert_eq!(pixel(&h), 0);
    h.state_mut().open(first.clone());
    wait(&mut h, |s| s.doc.as_ref().unwrap().path == first);
    assert_eq!(pixel(&h), 255);
    key(&mut h, Key::E);
    stroke(&mut h);
    click(&mut h, "作品を新しく作る");
    wait(&mut h, |s| s.dialog == Some(Dialog::New));
    h.event(Event::Text("あさ".into()));
    h.run_steps(2);
    click(&mut h, "「あさ」を作る");
    wait(&mut h, |s| s.doc.is_some());
    assert_eq!(doc(&h).editor.project().name, "あさ");
    h.state_mut().open(first.clone());
    wait(&mut h, |s| s.doc.as_ref().unwrap().path == first);
    assert_eq!(pixel(&h), 0);
}
#[test]
fn quit_drains_old_writes_and_last_stroke() {
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    let path = d.path.clone();
    for x in [10., 60., 110.] {
        d.editor.begin([x, 100.]).unwrap();
        d.editor.finish(false);
        d.changed();
        d.write(Mode::Recovery);
    }
    d.editor.begin([160., 100.]).unwrap();
    d.painting = true;
    h.state_mut().leave(Exit::Quit);
    wait(&mut h, |s| s.quit);
    let mut reopened = harness(path.parent().unwrap());
    reopened.state_mut().open(path.clone());
    for x in [10, 60, 110, 160] {
        assert_eq!(
            doc(&reopened).editor.project().layers()[0].pixel(x, 100)[3],
            255
        );
    }
    assert_eq!(
        storage::open(&path).unwrap().layers()[0].pixel(160, 100)[3],
        0
    );
}
#[test]
fn restore_undo_even_after_exit_and_corrupt_fallback() {
    let mut h = ready();
    let path = doc(&h).path.clone();
    stroke(&mut h);
    ctrl(&mut h, Key::S);
    idle(&mut h);
    key(&mut h, Key::E);
    stroke(&mut h);
    idle(&mut h);
    assert_eq!(pixel(&h), 0);
    click(&mut h, "保存した時点に戻す");
    assert_eq!(pixel(&h), 255);
    ctrl(&mut h, Key::Z);
    idle(&mut h);
    assert_eq!(pixel(&h), 0);
    click(&mut h, "保存した時点に戻す");
    h.state_mut().leave(Exit::Quit);
    wait(&mut h, |s| s.quit);
    let mut h = harness(path.parent().unwrap());
    h.state_mut().open(path.clone());
    h.run_steps(4);
    assert_eq!(pixel(&h), 255);
    ctrl(&mut h, Key::Z);
    idle(&mut h);
    assert_eq!(pixel(&h), 0);
    fs::write(path.join("recovery.json"), "{").unwrap();
    let mut h = harness(path.parent().unwrap());
    h.state_mut().open(path);
    assert_eq!(pixel(&h), 255);
    assert!(doc(&h).error.contains("保存した後の変更"));
}
#[test]
fn crash_and_recover() {
    const FLAG: &str = "THEORENDERER_TEST_CHILD";
    if let Some(path) = env::var_os(FLAG) {
        let path = PathBuf::from(path);
        let mut h = harness(&path);
        h.state_mut().open(path.join("作品"));
        h.run_steps(5);
        stroke(&mut h);
        wait(&mut h, |s| {
            s.doc
                .as_ref()
                .is_some_and(|d| d.dirty && !d.needs_write && !d.waiting())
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
    h.state_mut().open(dir.clone());
    h.run_steps(5);
    assert_eq!(h.state().dialog, None);
    h.get_by_label("保存した時点に戻す");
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
        let state = screen_state();
        let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
        let mut app = Studio::new(path.join("config"), path.clone(), Some(state));
        app.recent.clear();
        let mut h = Harness::builder()
            .renderer(gpu)
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_pixels_per_point(scale)
            .with_size(vec2(1280., 800.))
            .build_ui_state(studio_ui, app);
        for name in ["empty", "home", "new", "work", "commands", "blocked"] {
            match name {
                "home" => {
                    h.state_mut().open(project.clone());
                    h.state_mut().finish_leave();
                }
                "new" => {
                    h.state_mut().new_dialog();
                    h.state_mut().name = "朝の湖と山の向こうから昇る太陽の絵・第二稿".into();
                }
                "work" => {
                    key(&mut h, Key::Escape);
                    h.state_mut().open(project.clone())
                }
                "commands" => ctrl(&mut h, Key::K),
                "blocked" => {
                    key(&mut h, Key::Escape);
                    let lock = fs::File::options()
                        .write(true)
                        .open(project.join(".write.lock"))
                        .unwrap();
                    lock.lock().unwrap();
                    h.state_mut()
                        .doc
                        .as_mut()
                        .unwrap()
                        .edit(Edit::Rename("光の反射と水面に映り込む太陽の光".into()));
                    h.state_mut().leave(Exit::Home);
                    wait(&mut h, |s| s.dialog == Some(Dialog::Blocked));
                    drop(lock);
                }
                _ => {}
            }
            h.run_steps(5);
            h.check_accessibility();
            if name == "empty" {
                let heading = h.get_by_label("最近開いた作品").rect().left();
                let empty = h.get_by_label("まだ作品はありません").rect().left();
                assert_eq!(heading, empty);
                println!("scale={scale} heading={heading} empty={empty}");
            }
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
    click(&mut h, "‹ 作品一覧に戻る");
    wait(&mut h, |s| s.doc.is_none());
    assert_eq!(fs::read(path.join("project.json")).unwrap(), original);
    h.state_mut().open(path);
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
    wait(&mut h, |s| s.quit);
    assert!(
        storage::resume(&h.state().recent[0].path)
            .unwrap()
            .project
            .layers()[0]
            .name
            .contains("海")
    );
}

#[test]
fn search_and_workspace_roundtrip() {
    let mut h = ready();
    let path = doc(&h).path.clone();
    click(&mut h, "レイヤーを追加");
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
    click(&mut h, "‹ 作品一覧に戻る");
    wait(&mut h, |s| s.doc.is_none());
    h.state_mut().search = "別の作品".into();
    h.run_steps(2);
    assert!(h.query_by_label("試験").is_none());
    h.state_mut().search = "試".into();
    h.run_steps(2);
    assert!(h.query_by_label("試験").is_some());
    let mut restored = harness(path.parent().unwrap());
    assert_eq!(restored.state().recent[0].path, path);
    restored.state_mut().open(path);
    restored.run_steps(3);
    let w = &doc(&restored).editor.project().workspace;
    assert_eq!(w.brush, before.brush);
    assert_eq!(w.selected, before.selected);
    assert_eq!(w.zoom, before.zoom);
    assert_eq!(w.pan, before.pan);
    assert_eq!(w.time, before.time);
}

#[test]
fn folder_cancel_invalid_and_create() {
    let path = root();
    let mut h = harness(&path);
    h.state_mut().picker.answers.push_back(None);
    click(&mut h, "作品を開く");
    assert!(h.state().dialog.is_none());
    h.state_mut().picker.answers.push_back(Some(path.clone()));
    click(&mut h, "作品を開く");
    assert!(h.state().error.contains("作品がありません"));
    click(&mut h, "キャンセル");
    click(&mut h, "作品を新しく作る");
    assert_eq!(h.state().location, path.join("projects"));
    h.state_mut().picker.answers.push_back(None);
    click(&mut h, "保存先を選ぶ");
    assert_eq!(h.state().location, path.join("projects"));
    h.state_mut().picker.answers.push_back(Some(path.clone()));
    click(&mut h, "保存先を選ぶ");
    assert_eq!(h.state().location, path);
    h.state_mut().name = "海".into();
    h.run_steps(3);
    click(&mut h, "「海」を作る");
    wait(&mut h, |s| s.doc.is_some());
    assert_eq!(doc(&h).path, path.join("海"));
}

// egui の手動補間は拡大用の指定しか見ないため、実画面と同じサンプラーを使う。
fn screen_state() -> egui_wgpu::RenderState {
    let options = egui_wgpu::RendererOptions {
        predictable_texture_filtering: false,
        ..egui_wgpu::RendererOptions::PREDICTABLE
    };
    let state = egui_kittest::wgpu::create_render_state(setup(), options);
    if render::warp_only() {
        assert!(render::is_warp(&state.adapter));
    }
    println!("egui {}", state.device.adapter_info().name);
    state
}
#[test]
fn canvas_physical_pixels() {
    let path = root();
    let mut p = Project::new("縞".into(), 64, 64).unwrap();
    p.white = true;
    let mut e = Editor::new(p);
    e.workspace().brush.diameter = 1.;
    for x in (0..64).step_by(2) {
        let x = x as f32 + 0.5;
        e.begin([x, 0.5]).unwrap();
        e.line([x, 63.5]).unwrap();
        e.finish(false);
    }
    for scale in [1., 1.5] {
        let state = screen_state();
        let mut app = Studio::new(path.join("config"), path.clone(), Some(state.clone()));
        let frame = app
            .gpu
            .as_ref()
            .unwrap()
            .renderer
            .frame(e.project(), 0.)
            .unwrap();
        let mut d = Doc::new(path.join("縞"), e.project().clone(), false);
        d.editor.workspace().pan = [0.25, 0.5];
        app.doc = Some(d);
        let mut h = Harness::builder()
            .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                state.clone(),
            ))
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_pixels_per_point(scale)
            .with_size(vec2(960., 600.))
            .build_ui_state(studio_ui, app);
        for (zoom, n) in [(1., 64u32), (0.5, 32), (2., 128)] {
            h.state_mut().doc.as_mut().unwrap().editor.workspace().zoom = zoom;
            h.run_steps(5);
            h.check_accessibility();
            for label in ["道具の幅を変える", "作品の幅を変える", "設定の高さを変える"]
            {
                h.get_by_label(label);
            }
            let image = h.render().unwrap();
            let origin = ((doc(&h).rect.center() + vec2(0.25, 0.5)) * scale
                - Vec2::splat(n as f32 * 0.5))
            .round();
            for y in 0..n {
                for x in 0..n {
                    let pixel = image.get_pixel(origin.x as u32 + x, origin.y as u32 + y).0;
                    if n == 32 {
                        assert!(
                            pixel[..3].iter().all(|c| (127..=128).contains(c)) && pixel[3] == 255,
                            "{scale} {x} {y} {pixel:?}"
                        );
                    } else {
                        let stride = n / 64;
                        let i = (((y / stride) * 64 + x / stride) * 4) as usize;
                        assert_eq!(pixel, &frame[i..i + 4], "{scale} {zoom} {x} {y}");
                    }
                }
            }
        }
    }
}

#[test]
fn command_search_executes() {
    let mut h = ready();
    ctrl(&mut h, Key::K);
    h.event(Event::Text("消し".into()));
    h.run_steps(3);
    h.check_accessibility();
    click(&mut h, "消しゴム    E");
    assert!(h.state().dialog.is_none());
    assert!(doc(&h).editor.project().workspace.brush.erase);
}
