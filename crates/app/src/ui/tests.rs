use super::*;
use egui_kittest::kittest::NodeT as _;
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
        .with_step_dt(1. / 30.)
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
            start.elapsed() < Duration::from_secs(60),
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
fn rename_first(h: &mut H) {
    let p = h.get_by_label("レイヤー1").rect().center();
    for _ in 0..2 {
        h.hover_at(p);
        h.step();
        h.drag_at(p);
        h.step();
        h.drop_at(p);
        h.step();
    }
    h.run_steps(3);
    assert!(doc(h).renaming);
}
fn command(h: &mut H, name: &str) {
    ctrl(h, Key::K);
    h.event(Event::Text(name.into()));
    h.run_steps(4);
    click(h, name);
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
    h.key_press_modifiers(
        if cfg!(target_os = "macos") {
            Modifiers::COMMAND
        } else {
            Modifiers::CTRL
        },
        key,
    );
    h.run_steps(4)
}
#[test]
fn management_create_and_missing() {
    let path = root();
    let mut h = harness(&path);
    click(&mut h, "新しい作品");
    h.event(Event::Text("あさ".into()));
    h.run_steps(2);
    click(&mut h, "透明");
    click(&mut h, "「あさ」を作成");
    wait(&mut h, |s| s.doc.is_some());
    assert!(!doc(&h).editor.project().white);
    assert_eq!(doc(&h).editor.project().name, "あさ");
    click(&mut h, "‹ 作品一覧");
    wait(&mut h, |s| s.doc.is_none());
    click(&mut h, "新しい作品");
    h.event(Event::Text("あさ".into()));
    h.run_steps(2);
    wait(&mut h, |s| s.form.pending.is_none());
    assert!(h.state().error.contains("同じ名前"));
    click(&mut h, "「あさ」を作成");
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
    assert!(h.state().error.contains("見つかりません"));
    h.state_mut().picker.answers.push_back(Some(new.clone()));
    click(&mut h, "「あさ」の場所を指定し直す");
    assert_eq!(h.state().recent.len(), 1);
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
    click(&mut h, "『レイヤー1』を隠す");
    stroke(&mut h);
    assert!(doc(&h).error.contains("非表示"));
    click(&mut h, "『レイヤー1』を表示");
    click(&mut h, "レイヤーを追加");
    assert_eq!(doc(&h).editor.project().layers().len(), 2);
    command(&mut h, "『レイヤー2』を一つ下へ");
    assert_eq!(doc(&h).editor.project().layers()[0].id, 2);
    click(&mut h, "『レイヤー2』を削除");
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
    idle(&mut h);
    let lock = fs::File::options()
        .write(true)
        .open(path.join(".write.lock"))
        .unwrap();
    lock.lock().unwrap();
    ctrl(&mut h, Key::S);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    assert!(doc(&h).dirty && doc(&h).error.contains("「試験」を保存できません"));
    assert_eq!(doc(&h).editor.project().layers()[0].pixel(160, 100)[3], 255);

    click(&mut h, "‹ 作品一覧");
    wait(&mut h, |s| s.dialog == Some(Dialog::Blocked));
    assert!(doc(&h).error.contains("自動保存"));
    click(&mut h, "編集に戻る");
    assert!(doc(&h).dirty);
    click(&mut h, "‹ 作品一覧");
    wait(&mut h, |s| s.dialog == Some(Dialog::Blocked));
    let parent = path.with_file_name("別の場所");
    fs::create_dir(&parent).unwrap();
    let copy = parent.join("試験 のコピー");
    h.state_mut().picker.answers.push_back(None);
    click(&mut h, "別の場所にコピーを保存");
    assert_eq!(h.state().dialog, Some(Dialog::Blocked));
    assert_eq!(pixel(&h), 255);
    h.state_mut().picker.answers.push_back(Some(parent));
    click(&mut h, "別の場所にコピーを保存");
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
    click(&mut h, "新しい作品");
    wait(&mut h, |s| s.dialog == Some(Dialog::New));
    h.event(Event::Text("あさ".into()));
    h.run_steps(2);
    click(&mut h, "「あさ」を作成");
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
    let label = doc(&h).restore_label();
    click(&mut h, &label);
    assert_eq!(pixel(&h), 255);
    ctrl(&mut h, Key::Z);
    idle(&mut h);
    assert_eq!(pixel(&h), 0);
    let label = doc(&h).restore_label();
    click(&mut h, &label);
    h.state_mut().leave(Exit::Quit);
    wait(&mut h, |s| s.quit);
    let mut h = harness(path.parent().unwrap());
    h.state_mut().open(path.clone());
    h.run_steps(4);
    assert_eq!(pixel(&h), 255);
    ctrl(&mut h, Key::Z);
    idle(&mut h);
    assert_eq!(pixel(&h), 0);
    drop(h);
    fs::write(path.join("recovery.json"), "{").unwrap();
    let mut h = harness(path.parent().unwrap());
    h.state_mut().open(path);
    assert_eq!(pixel(&h), 255);
    assert!(doc(&h).error.contains("保存後の変更を復元できません"));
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
        && start.elapsed() < Duration::from_secs(60)
        && child.try_wait().unwrap().is_none()
    {
        std::thread::sleep(Duration::from_millis(25))
    }
    let busy = storage::Writer::open(dir.clone()).err().map(|e| e.kind());
    if child.try_wait().unwrap().is_none() {
        child.kill().unwrap()
    }
    child.wait().unwrap();
    assert_eq!(busy, Some(std::io::ErrorKind::WouldBlock));
    assert!(path.join("ready").exists());
    let mut h = harness(&path);
    h.state_mut().open(dir.clone());
    h.run_steps(5);
    assert_eq!(h.state().dialog, None);
    h.get_by_label(&doc(&h).restore_label());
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
            if name == "home" {
                wait(&mut h, |s| s.recent[0].preview.is_some())
            }
            if name == "work" {
                wait(&mut h, |s| {
                    s.doc
                        .as_ref()
                        .is_some_and(|d| d.thumbs.images.len() == d.editor.project().layers().len())
                });
            }
            h.check_accessibility();
            if name == "empty" {
                let heading = h.get_by_label("最近開いた作品").rect().left();
                let empty = h.get_by_label("最近開いた作品はありません").rect().left();
                assert_eq!(heading, empty);
                println!("scale={scale} heading={heading} empty={empty}");
            }
            let image = h.render().unwrap();
            if name == "work" {
                for label in ["ブラシの太さ", "ブラシの不透明度", "レイヤーの不透明度"]
                {
                    let r = h
                        .query_all_by_role(accesskit::Role::Slider)
                        .find(|n| n.accesskit_node().label().as_deref() == Some(label))
                        .unwrap()
                        .rect();
                    let pixel = |x: f32, y: f32| {
                        image
                            .get_pixel(
                                ((r.left() + x) * scale) as u32,
                                ((r.center().y + y) * scale) as u32,
                            )
                            .0
                    };
                    let bg = pixel(20., -8.);
                    let fill = pixel(20., 0.);
                    let rail = pixel(120., 0.);
                    println!("{label} {scale}: {r:?} {bg:?} {fill:?} {rail:?}");
                    assert!(contrast(bg, fill) >= 3.);
                    if label == "ブラシの太さ" {
                        assert!(contrast(bg, rail) >= 3.);
                        assert!(contrast(rail, fill) >= 3.);
                    }
                }
            }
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
    command(&mut h, "画面配置をリセット");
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
    h.state_mut().open(path);
    h.run_steps(3);
    assert!(doc(&h).hand);
    assert!(doc(&h).dock.find_tab(&doc::Tab::Tools).is_none());
}
#[test]
fn text_field_and_window_close() {
    let mut h = ready();
    let r = doc(&h).rect;
    rename_first(&mut h);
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
    click(&mut h, "作品フォルダを開く");
    assert!(h.state().dialog.is_none());
    h.state_mut().picker.answers.push_back(Some(path.clone()));
    click(&mut h, "作品フォルダを開く");
    assert!(h.state().error.contains("作品がありません"));
    click(&mut h, "キャンセル");
    click(&mut h, "新しい作品");
    assert_eq!(h.state().location, path.join("projects"));
    h.state_mut().picker.answers.push_back(None);
    click(&mut h, "保存先を変更");
    assert_eq!(h.state().location, path.join("projects"));
    h.state_mut().picker.answers.push_back(Some(path.clone()));
    click(&mut h, "保存先を変更");
    assert_eq!(h.state().location, path);
    h.state_mut().name = "海".into();
    h.run_steps(3);
    click(&mut h, "「海」を作成");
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

#[test]
fn review_exclusive() {
    let mut a = ready();
    let path = doc(&a).path.clone();
    let mut b = harness(&root());
    b.state_mut().open(path.clone());
    b.run_steps(4);
    stroke(&mut a);
    idle(&mut a);
    if b.state().doc.is_some() {
        click(&mut b, "レイヤーを追加");
        idle(&mut b);
    }
    assert_eq!(
        storage::resume(&path).unwrap().project.layers()[0].pixel(160, 100)[3],
        255
    );
    assert!(b.state().doc.is_none());
    assert!(b.state().error.contains("別のウィンドウ"));
}
#[test]
fn review_external() {
    let mut h = ready();
    let path = doc(&h).path.join("project.json");
    let mut bytes = fs::read(&path).unwrap();
    bytes.push(b' ');
    fs::write(&path, &bytes).unwrap();
    stroke(&mut h);
    ctrl(&mut h, Key::S);
    idle(&mut h);
    assert!(fs::read(&path).unwrap() == bytes);
    assert!(doc(&h).failed);
    assert_eq!(h.state().dialog, Some(Dialog::Blocked));
    h.get_by_label("別の場所にコピーを保存");
    let dest = root();
    h.state_mut().picker.answers.push_back(Some(dest.clone()));
    click(&mut h, "別の場所にコピーを保存");
    wait(&mut h, |s| s.doc.is_none());
    assert_eq!(
        storage::resume(&dest.join("試験 のコピー"))
            .unwrap()
            .project
            .layers()[0]
            .pixel(160, 100)[3],
        255
    );
    assert!(fs::read(&path).unwrap() == bytes);
}
#[test]
fn review_opacity() {
    let mut h = ready();
    let r = h
        .query_all_by_label("レイヤーの不透明度")
        .find(|n| n.rect().width() >= 99.)
        .unwrap()
        .rect();

    drag(
        &mut h,
        r.left_center() + vec2(82., 0.),
        r.left_center() + vec2(20., 0.),
    );
    let value = doc(&h).editor.project().layers()[0].opacity;
    assert!(value < 255);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, 255);
    assert!(!doc(&h).editor.can_undo());
    ctrl(&mut h, Key::Y);
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, value);
}
#[test]
fn review_cards() {
    let base = root();
    let mut e = Editor::new(Project::new("4K".into(), 3840, 2160).unwrap());
    e.begin([300., 200.]).unwrap();
    e.line([350., 250.]).unwrap();
    e.finish(false);
    for scale in [1., 1.5] {
        let state = screen_state();
        let mut app = Studio::new(base.join("config"), base.clone(), Some(state.clone()));
        for i in 0..36 {
            let path = base.join(i.to_string());
            if !path.exists() {
                storage::Writer::new(path.clone())
                    .submit(e.project(), Mode::Create)
                    .recv()
                    .unwrap()
                    .unwrap();
            }
            app.recent.push(Recent {
                name: format!("card{i}"),
                path,
                opened: String::new(),
                preview: None,
                unavailable: false,
            });
        }
        let mut h = Harness::builder()
            .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                state.clone(),
            ))
            .with_pixels_per_point(scale)
            .with_size(vec2(1280., 800.))
            .with_context_setup(style)
            .build_ui_state(studio_ui, app);
        let mut first = None;
        for n in 0..3 {
            if n > 0 {
                h.hover_at(pos2(450., 450.));
                h.step();
                h.event(Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    phase: TouchPhase::Move,
                    source: MouseWheelSource::Wheel,
                    delta: vec2(0., if n == 1 { -1100. } else { -5000. }),
                    modifiers: Modifiers::NONE,
                });
                h.run_steps(40);
            }
            h.run_steps(4);
            wait(&mut h, |s| s.load.is_none());
            h.render().unwrap();
            let ids: Vec<_> = h
                .state()
                .recent
                .iter()
                .enumerate()
                .filter_map(|(i, r)| r.preview.as_ref().map(|t| (i, t.id())))
                .collect();
            let renderer = state.renderer.read();
            let mut bytes = 0;
            for (_, id) in &ids {
                let t = renderer.texture(id).unwrap().texture.as_ref().unwrap();
                assert_eq!(t.width(), (344. * scale) as u32);
                assert_eq!(t.height(), (193.5 * scale).ceil() as u32);
                bytes += t.width() * t.height() * 4;
            }
            println!(
                "scale={scale} step={n} cards={} bytes={bytes} range={:?}",
                ids.len(),
                ids.iter().map(|v| v.0).collect::<Vec<_>>()
            );
            assert!(!ids.is_empty() && ids.len() <= 12);
            if n == 0 {
                assert_eq!(ids[0].0, 0);
                first = Some(ids[0].1);
            } else {
                assert!(renderer.texture(&first.unwrap()).is_none());
            }
            if n == 2 {
                assert_eq!(ids.last().unwrap().0, 35);
            }
        }
    }
}
#[test]
fn review_card_edges() {
    let mut e = Editor::new(Project::new("edge".into(), 64, 64).unwrap());
    e.workspace().brush.color = [255, 0, 0];
    e.workspace().brush.diameter = 1.;
    e.begin([0.5, 0.5]).unwrap();
    e.line([63.5, 63.5]).unwrap();
    e.finish(false);
    let im = preview::thumbnail(e.project(), [8, 8]);
    for i in 0..8 {
        let c = im.pixels()[i * 9];
        assert!(c.a() > 0 && c.a() < 128);
        assert_eq!(c.r(), c.a());
        assert_eq!(c.g(), 0);
    }
}

#[test]
fn review_paths_and_copy() {
    fn copy(src: &std::path::Path, dst: &std::path::Path) {
        fs::create_dir(dst).unwrap();
        for f in fs::read_dir(src).unwrap() {
            let f = f.unwrap();
            let dest = dst.join(f.file_name());
            if f.path().is_dir() {
                copy(&f.path(), &dest)
            } else {
                fs::copy(f.path(), dest).unwrap();
            }
        }
    }
    let a = ready();
    let path = doc(&a).path.clone();
    let base = path.parent().unwrap();
    let duplicate = base.join("Copy");
    copy(&path, &duplicate);
    let mut b = harness(&root());
    b.state_mut().open(duplicate.clone());
    b.run_steps(4);
    stroke(&mut b);
    idle(&mut b);
    let alias = base.join("alias");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&path, &alias).unwrap();
    #[cfg(windows)]
    assert!(
        Command::new("cmd.exe")
            .args(["/d", "/c", "mklink", "/J"])
            .arg(&alias)
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let relative = PathBuf::from("../../target/tmp")
        .join(base.file_name().unwrap())
        .join("試験");
    for same in [
        path.join(""),
        relative,
        #[cfg(windows)]
        PathBuf::from(path.to_str().unwrap().to_uppercase()),
        alias,
    ] {
        b.state_mut().open(same.clone());
        assert!(
            b.state().error.contains("別のウィンドウ"),
            "{same:?} {}",
            b.state().error
        );
        assert_eq!(doc(&b).path, duplicate);
        assert_eq!(pixel(&b), 255);
    }
    assert_eq!(pixel(&a), 0);
}
#[test]
fn review_cancel_noop_tools() {
    let mut h = ready();
    let r = h
        .query_all_by_label("レイヤーの不透明度")
        .find(|n| n.rect().width() >= 99.)
        .unwrap()
        .rect();
    let left = r.left_center() + vec2(10., 0.);
    let right = r.right_center() - vec2(3., 0.);
    h.hover_at(right);
    h.step();
    h.drag_at(right);
    h.step();
    h.hover_at(left);
    h.step();
    assert!(doc(&h).opacity.is_some());
    key(&mut h, Key::Escape);
    h.drop_at(left);
    h.run_steps(4);
    assert!(!doc(&h).editor.can_undo());
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, 255);
    drag(&mut h, left, right);
    assert!(!doc(&h).editor.can_undo());
    let size = h
        .query_all_by_label("ブラシの太さ")
        .find(|n| n.rect().width() >= 99.)
        .unwrap()
        .rect();
    drag(&mut h, size.left_center(), size.center());
    assert_ne!(doc(&h).editor.project().workspace.brush.diameter, 12.);
    assert!(!doc(&h).editor.can_undo());
}
#[test]
fn review_keyboard_numeric() {
    let mut h = ready();
    let slider = h
        .query_all_by_label("レイヤーの不透明度")
        .find(|n| n.rect().width() >= 99.)
        .unwrap();
    slider.focus();
    h.run_steps(2);
    key(&mut h, Key::ArrowLeft);
    let alpha = |h: &H| doc(h).editor.project().layers()[0].opacity;
    assert!(alpha(&h) < 255);
    ctrl(&mut h, Key::Z);
    assert_eq!(alpha(&h), 255);
    let r = h
        .query_all_by_label("レイヤーの不透明度")
        .find(|n| n.rect().width() >= 99.)
        .unwrap()
        .rect();
    let num = r.right_center() + vec2(24., 0.);
    h.hover_at(num);
    h.step();
    h.drag_at(num);
    h.step();
    h.drop_at(num);
    h.run_steps(3);
    ctrl(&mut h, Key::A);
    h.event(Event::Text("3".into()));
    h.step();
    h.event(Event::Text("5".into()));
    h.step();
    assert_eq!(alpha(&h), 255);
    key(&mut h, Key::Enter);
    assert_eq!(alpha(&h), 89);
    ctrl(&mut h, Key::Z);
    assert_eq!(alpha(&h), 255);
    assert!(!doc(&h).editor.can_undo());
}
#[test]
fn review_name_order_visibility() {
    let mut h = ready();
    rename_first(&mut h);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(2);
    for t in ["A", "B"] {
        h.event(Event::Text(t.into()));
        h.step();
    }
    key(&mut h, Key::Enter);
    assert_eq!(doc(&h).editor.project().layers()[0].name, "AB");
    ctrl(&mut h, Key::Z);
    assert!(!doc(&h).editor.can_undo());
    click(&mut h, "『レイヤー1』を隠す");
    assert!(!doc(&h).editor.project().layers()[0].visible);
    ctrl(&mut h, Key::Z);
    assert!(doc(&h).editor.project().layers()[0].visible);
    click(&mut h, "レイヤーを追加");
    command(&mut h, "『レイヤー2』を一つ下へ");
    assert_eq!(doc(&h).editor.project().layers()[0].id, 2);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers()[1].id, 2);
}

#[test]
fn review_changed_recovery() {
    let mut h = ready();
    stroke(&mut h);
    idle(&mut h);
    let path = doc(&h).path.join("recovery.json");
    let mut changed: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    changed["project"]["name"] = serde_json::json!("別の続き");
    let bytes = serde_json::to_vec(&changed).unwrap();
    fs::write(&path, &bytes).unwrap();
    assert_eq!(
        storage::resume(&doc(&h).path).unwrap().project.name,
        "別の続き"
    );
    click(&mut h, "レイヤーを追加");
    idle(&mut h);
    assert_eq!(h.state().dialog, Some(Dialog::Blocked));
    assert!(doc(&h).error.contains(storage::CONFLICT));
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(doc(&h).editor.project().layers().len(), 2);
}
#[test]
fn review_unchanged_history() {
    let mut e = Editor::new(Project::new("no-op".into(), 5, 5).unwrap());
    let first = e.project().layers()[0].clone();
    e.edit(Edit::Visible(false)).unwrap();
    e.undo();
    for v in [
        Edit::Move(0),
        Edit::Rename(first.name),
        Edit::Opacity(first.opacity),
        Edit::Visible(first.visible),
    ] {
        e.edit(v).unwrap();
    }
    e.workspace().brush.color = [90, 50, 10];
    assert!(!e.can_undo() && e.can_redo());
    e.redo();
    assert_eq!(e.project().workspace.brush.color, [90, 50, 10]);
}

#[test]
fn layer_drag_and_history() {
    let mut h = ready();
    assert!(h.query_by_label("『レイヤー1』を削除").is_none());
    click(&mut h, "レイヤーを追加");
    let a = h.get_by_label("レイヤー2").rect().center();
    let b = h.get_by_label("レイヤー1").rect().center_bottom() - vec2(0., 4.);
    assert!(a.y < b.y);
    click(&mut h, "レイヤー1");
    assert_eq!(doc(&h).selected_index(), 0);
    h.hover_at(a);
    h.step();
    h.drag_at(a);
    h.step();
    h.hover_at(b);
    h.step();
    key(&mut h, Key::Escape);
    h.drop_at(b);
    h.run_steps(3);
    assert_eq!(doc(&h).editor.project().layers()[1].id, 2);
    drag(&mut h, a, b);
    assert_eq!(doc(&h).editor.project().layers()[0].id, 2);
    assert_eq!(doc(&h).selected_index(), 0);
    click(&mut h, shortcut!("元に戻す ", "Z"));
    assert_eq!(doc(&h).editor.project().layers()[1].id, 2);
    click(&mut h, shortcut!("やり直す ", "Y"));
    assert_eq!(doc(&h).editor.project().layers()[0].id, 2);
    ctrl(&mut h, Key::Z);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers().len(), 1);
    assert!(!doc(&h).editor.can_undo());
}
#[test]
fn layer_edge_scroll() {
    let mut h = ready();
    for _ in 0..10 {
        click(&mut h, "レイヤーを追加");
    }
    h.run_steps(12);
    let a = h.get_by_label("レイヤー11").rect().center();
    let b = pos2(a.x, 758.);
    h.hover_at(a);
    h.step();
    h.drag_at(a);
    h.step();
    h.hover_at(b);
    h.run_steps(46);
    h.drop_at(b);
    h.run_steps(4);
    println!("drag {:?} {:?} index {}", a, b, doc(&h).selected_index());
    assert_eq!(doc(&h).editor.project().layers()[0].id, 11);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers()[10].id, 11);
}
#[test]
fn rename_composition_shortcuts() {
    let mut h = ready();
    rename_first(&mut h);
    key(&mut h, Key::CloseBracket);
    assert_eq!(doc(&h).editor.project().workspace.brush.diameter, 12.);
    h.event(Event::Ime(ImeEvent::Preedit {
        text: "そら".into(),
        active_range_chars: None,
    }));
    h.step();
    for k in [Key::Enter, Key::Escape] {
        key(&mut h, k);
        assert!(doc(&h).renaming);
        assert!(!doc(&h).editor.can_undo());
    }
    h.event(Event::Ime(ImeEvent::Commit("空".into())));
    h.run_steps(2);
    key(&mut h, Key::Escape);
    assert!(!doc(&h).renaming);
    assert_eq!(doc(&h).editor.project().layers()[0].name, "レイヤー1");
    assert!(!doc(&h).editor.can_undo());
    key(&mut h, Key::CloseBracket);
    assert_eq!(doc(&h).editor.project().workspace.brush.diameter, 14.);
    key(&mut h, Key::OpenBracket);
    assert_eq!(doc(&h).editor.project().workspace.brush.diameter, 12.);
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .editor
        .workspace()
        .brush
        .diameter = 300.;
    key(&mut h, Key::CloseBracket);
    assert_eq!(doc(&h).editor.project().workspace.brush.diameter, 325.);
}
#[test]
fn thumbnails_only_changed() {
    let mut h = ready();
    click(&mut h, "レイヤーを追加");
    wait(&mut h, |s| s.doc.as_ref().unwrap().thumbs.images.len() == 2);
    let ids = |h: &H| [1, 2].map(|id| doc(h).thumbs.images[&id].id());
    let before = ids(&h);
    let pos = doc(&h).rect.center();
    h.hover_at(pos);
    h.step();
    h.drag_at(pos);
    h.run_steps(5);
    assert!(doc(&h).painting);
    assert_eq!(ids(&h), before);
    h.drop_at(pos);
    h.step();
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().thumbs.images[&2].id() != before[1]
    });
    let after = ids(&h);
    assert_eq!(after[0], before[0]);
    click(&mut h, "『レイヤー2』を隠す");
    h.run_steps(4);
    assert_eq!(ids(&h), after);
    ctrl(&mut h, Key::Z);
    ctrl(&mut h, Key::Z);
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().thumbs.images[&2].id() != after[1]
    });
    assert_eq!(ids(&h)[0], before[0]);
}
fn sample_at(h: &mut H, at: Pos2) {
    h.hover_at(at);
    h.step();
    h.event(Event::ModifiersChanged(Modifiers::ALT));
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::ALT,
        });
        h.step();
    }
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(2);
}
#[test]
fn pick_and_recent_colors() {
    let mut h = ready();
    let path = doc(&h).path.clone();
    let tint = |h: &mut H, c| {
        h.state_mut()
            .doc
            .as_mut()
            .unwrap()
            .editor
            .workspace()
            .brush
            .color = c
    };
    tint(&mut h, [255, 0, 0]);
    stroke(&mut h);
    click(&mut h, "レイヤーを追加");
    tint(&mut h, [0, 0, 255]);
    stroke(&mut h);
    h.state_mut().doc.as_mut().unwrap().edit(Edit::Opacity(128));
    idle(&mut h);
    let at = doc(&h).rect.center();
    tint(&mut h, [255, 255, 255]);
    sample_at(&mut h, at);
    let ws = &doc(&h).editor.project().workspace;
    assert_eq!(ws.brush.color, [127, 0, 128]);
    assert_eq!(ws.colors, [[0, 0, 255], [255, 0, 0]]);
    click(&mut h, "『レイヤー2』を隠す");
    sample_at(&mut h, at);
    assert_eq!(doc(&h).editor.project().workspace.brush.color, [255, 0, 0]);
    click(&mut h, "『レイヤー2』を表示");
    stroke(&mut h);
    assert_eq!(
        doc(&h).editor.project().workspace.colors,
        [[255, 0, 0], [0, 0, 255]]
    );
    key(&mut h, Key::E);
    stroke(&mut h);
    key(&mut h, Key::B);
    click(&mut h, "‹ 作品一覧");
    wait(&mut h, |s| s.doc.is_none());
    h.state_mut().open(path);
    h.run_steps(4);
    assert_eq!(
        doc(&h).editor.project().workspace.colors,
        [[255, 0, 0], [0, 0, 255]]
    );
    click(&mut h, "#0000FF を描画色にする");
    assert_eq!(doc(&h).editor.project().workspace.brush.color, [0, 0, 255]);
    let p = Project::new("透明".into(), 320, 200).unwrap();
    h.state_mut().doc.as_mut().unwrap().editor = Editor::new(p);
    tint(&mut h, [20, 40, 60]);
    sample_at(&mut h, at);
    assert_eq!(doc(&h).editor.project().workspace.brush.color, [20, 40, 60]);
    assert!(!doc(&h).editor.can_undo());
}
#[test]
fn narrow_tools_and_header() {
    for scale in [1., 1.5] {
        let mut h = ready();
        h.set_pixels_per_point(scale);
        h.run_steps(4);
        let original = doc(&h).rect;
        let start = original.left_center() - vec2(3., 0.);
        drag(&mut h, start, start + vec2(45., 0.));
        let expanded = doc(&h).rect;
        assert!(expanded.left() > original.left() + 30.);
        let from = expanded.left_center() - vec2(3., 0.);
        drag(&mut h, from, from - vec2(90., 0.));
        println!(
            "scale {scale} tools boundary {} -> {}",
            expanded.left(),
            doc(&h).rect.left()
        );
        assert!(
            doc(&h).rect.left() < expanded.left() - 30.
                && doc(&h).rect.left() <= original.left() + 0.5
        );
        assert!(
            h.query_all_by_role(accesskit::Role::ScrollBar)
                .all(|n| n.rect().left() > doc(&h).rect.left()
                    || n.rect().height() > n.rect().width())
        );
        h.get_by_label("道具").click_secondary();
        h.run_steps(4);
        click(&mut h, "画面配置をリセット");
        assert!((doc(&h).rect.left() - original.left()).abs() < 2.);
        key(&mut h, Key::E);
        assert!(h.query_by_label("色を選ぶ").is_none());
        assert!(h.query_all_by_label("消しゴムの太さ").count() > 0);
        key(&mut h, Key::H);
        assert!(h.query_by_label("消しゴムの太さ").is_none());
        h.check_accessibility();
    }
}
fn form(h: &mut H) {
    click(h, "新しい作品");
    wait(h, |s| s.form.pending.is_none());
}
fn enter_text(h: &mut H, s: &str) {
    h.event(Event::Text(s.into()));
    h.run_steps(3);
}
#[test]
fn new_enter_and_number() {
    let base = root();
    let dir = base.join("projects");
    for i in [1, 3] {
        fs::create_dir_all(dir.join(format!("作品{i}"))).unwrap();
    }
    let mut h = harness(&base);
    form(&mut h);
    assert_eq!(h.state().name, "作品2");
    key(&mut h, Key::Enter);
    wait(&mut h, |s| s.doc.is_some());
    let d = doc(&h);
    assert_eq!(d.path, dir.join("作品2"));
    assert_eq!(d.editor.project().size(), (1920, 1080));
    assert!(d.editor.project().white);
    stroke(&mut h);
    assert!(doc(&h).editor.can_undo());
}
#[test]
fn new_locations() {
    let base = root();
    let mut h = harness(&base);
    form(&mut h);
    let a = base.join("a");
    fs::create_dir_all(a.join("作品1")).unwrap();
    h.state_mut().picker.answers.push_back(Some(a.clone()));
    click(&mut h, "保存先を変更");
    wait(&mut h, |s| s.form.pending.is_none());
    assert_eq!(h.state().name, "作品2");
    drop(h);
    let mut h = harness(&base);
    form(&mut h);
    assert_eq!(h.state().location, a);
    enter_text(&mut h, "CON");
    assert_eq!(h.state().name, "CON");
    h.state_mut().picker.answers.push_back(Some(base.clone()));
    click(&mut h, "保存先を変更");
    wait(&mut h, |s| s.form.pending.is_none());
    assert_eq!(h.state().name, "CON");
    key(&mut h, Key::Enter);
    wait(&mut h, |s| s.doc.is_some());
    assert_eq!(doc(&h).path, base.join("_CON"));
    assert_eq!(doc(&h).editor.project().name, "CON");
    for name in ["ab:cd.", "..", "a/b", "COM1.png", "LPT¹", "PRN"] {
        let clean = creation::folder_name(name);
        assert_ne!(name, clean);
        assert!(!clean.ends_with('.'));
        assert!(!clean.contains(['/', ':']));
    }
}
#[test]
fn new_validation() {
    let base = root();
    let mut h = harness(&base);
    form(&mut h);
    let a = base.join("a");
    fs::create_dir(&a).unwrap();
    h.state_mut().picker.answers.push_back(Some(a.clone()));
    click(&mut h, "保存先を変更");
    wait(&mut h, |s| s.form.pending.is_none());
    drop(h);
    fs::remove_dir(&a).unwrap();
    let mut h = harness(&base);
    form(&mut h);
    assert!(h.state().error.contains("見つかりません"));
    assert!(!a.exists());
    fs::write(&a, "file").unwrap();
    key(&mut h, Key::Escape);
    form(&mut h);
    assert!(h.state().error.contains("保存できません"));
    h.state_mut().picker.answers.push_back(Some(base.clone()));
    click(&mut h, "保存先を変更");
    wait(&mut h, |s| s.form.pending.is_none());
    h.state_mut().width = 99999;
    h.run_steps(3);
    assert!(h.state().form.size);
    h.state_mut().width = 1920;
    h.run_steps(3);
    assert!(!h.state().form.size);
    let dest = base.join("作品1");
    fs::create_dir(&dest).unwrap();
    fs::write(dest.join("keep"), "ok").unwrap();
    key(&mut h, Key::Enter);
    wait(&mut h, |s| s.form.duplicate);
    assert_eq!(fs::read(dest.join("keep")).unwrap(), b"ok");
    assert_eq!(h.state().name, "作品1");
    assert!(h.state().doc.is_none());
    click(&mut h, "「作品2」を使う");
    wait(&mut h, |s| s.form.pending.is_none());
    assert_eq!(h.state().name, "作品2");
    assert!(h.state().error.is_empty());
}
#[test]
fn new_composing() {
    let base = root();
    let mut h = harness(&base);
    form(&mut h);
    h.event(Event::Ime(ImeEvent::Preedit {
        text: "そら".into(),
        active_range_chars: None,
    }));
    h.step();
    key(&mut h, Key::Enter);
    key(&mut h, Key::Escape);
    h.event(Event::Ime(ImeEvent::Commit("空".into())));
    key(&mut h, Key::Enter);
    assert_eq!(h.state().dialog, Some(Dialog::New));
    assert!(h.state().creating.is_none());
    key(&mut h, Key::Escape);
    assert!(h.state().dialog.is_none());
}
fn double_title(h: &mut H, label: &str) {
    let p = h.get_by_label(label).rect().center();
    for _ in 0..2 {
        h.hover_at(p);
        h.step();
        h.drag_at(p);
        h.step();
        h.drop_at(p);
        h.step();
    }
    h.run_steps(3);
    assert!(
        h.state().title.editing.is_some(),
        "{label}, doc={},error={}",
        h.state().doc.is_some(),
        h.state().error
    );
}
#[test]
fn new_title_roundtrip() {
    let mut h = ready();
    let dir = doc(&h).path.clone();
    let base = dir.parent().unwrap();
    stroke(&mut h);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    double_title(&mut h, "試験");
    enter_text(&mut h, "破棄");
    key(&mut h, Key::Escape);
    assert_eq!(doc(&h).editor.project().name, "試験");
    command(&mut h, "作品名を変更");
    enter_text(&mut h, "冬");
    key(&mut h, Key::Enter);
    wait(&mut h, |s| !s.title.busy());
    assert_eq!(doc(&h).editor.project().name, "冬");
    ctrl(&mut h, Key::Z);
    assert_eq!(pixel(&h), 0);
    ctrl(&mut h, Key::Y);
    click(&mut h, "‹ 作品一覧");
    wait(&mut h, |s| s.doc.is_none());
    let before = fs::read(dir.join("project.json")).unwrap();
    let cont = fs::read(dir.join("recovery.json")).unwrap();
    double_title(&mut h, "冬");
    enter_text(&mut h, "春");
    h.drag_at(pos2(30., 100.));
    h.step();
    h.drop_at(pos2(30., 100.));
    h.run_steps(3);
    wait(&mut h, |s| !s.title.busy());
    assert_eq!(h.state().recent[0].name, "春");
    assert_eq!(fs::read(dir.join("project.json")).unwrap(), before);
    assert_eq!(fs::read(dir.join("recovery.json")).unwrap(), cont);
    drop(h);
    let mut h = harness(base);
    assert_eq!(h.state().recent[0].name, "春");
    let lock = storage::Writer::open(dir.clone()).unwrap();
    double_title(&mut h, "春");
    enter_text(&mut h, "夏");
    key(&mut h, Key::Enter);
    wait(&mut h, |s| !s.title.busy());
    assert!(h.state().error.contains("別のウィンドウ"));
    drop(lock);
    let moved = base.join("別名");
    fs::rename(&dir, &moved).unwrap();
    h.state_mut().open(moved);
    assert_eq!(doc(&h).editor.project().name, "春");
    assert_eq!(pixel(&h), 255);
}

#[test]
fn new_size_choices() {
    let base = root();
    let mut h = harness(&base);
    form(&mut h);
    let p = h.get_by_value("1920 × 1080 px").rect().center();
    h.hover_at(p);
    h.step();
    h.drag_at(p);
    h.step();
    h.drop_at(p);
    h.run_steps(5);
    click(&mut h, "1080 × 1920 px");
    assert_eq!((h.state().width, h.state().height), (1080, 1920));
    h.state_mut().height = 1210;
    h.run_steps(3);
    h.get_by_value("指定した大きさ");
    h.state_mut().height = 1080;
    h.run_steps(3);
    h.get_by_value("1080 × 1080 px");
}

#[test]
fn new_tab_order() {
    let base = root();
    let mut h = harness(&base);
    form(&mut h);
    for label in [
        "保存先を変更",
        "大きさ",
        "幅（px）",
        "高さ（px）",
        "白",
        "透明",
        "「作品1」を作成",
        "キャンセル",
    ] {
        key(&mut h, Key::Tab);
        assert!(
            h.query_all_by_label(label).any(|n| n.is_focused()),
            "{label}"
        );
    }
}

#[test]
fn near_yellows() {
    let mut h = ready();
    let at = doc(&h).rect.center();
    for blue in [188, 187, 188] {
        let rgb = [255, 242, blue];
        h.state_mut()
            .doc
            .as_mut()
            .unwrap()
            .editor
            .workspace()
            .brush
            .color = rgb;
        stroke(&mut h);
        h.state_mut()
            .doc
            .as_mut()
            .unwrap()
            .editor
            .workspace()
            .brush
            .color = [0; 3];
        sample_at(&mut h, at);
        let p = doc(&h).editor.project();
        assert_eq!(p.workspace.brush.color, rgb);
        assert_eq!(p.sample(160, 100), Some(rgb));
    }
    assert_eq!(
        doc(&h).editor.project().workspace.colors,
        [[255, 242, 188], [255, 242, 187]]
    );
}
#[test]
fn audit_eye_and_hidden() {
    let mut h = ready();
    click(&mut h, "レイヤーを追加");
    click(&mut h, "『レイヤー1』を隠す");
    assert_eq!(doc(&h).selected_index(), 1);
    stroke(&mut h);
    assert_eq!(pixel(&h), 0);
    assert_eq!(doc(&h).editor.project().layers()[1].pixel(160, 100)[3], 255);
    ctrl(&mut h, Key::Z);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).selected_index(), 1);
    assert!(doc(&h).editor.project().layers()[0].visible);
    click(&mut h, "『レイヤー2』を隠す");
    stroke(&mut h);
    assert!(doc(&h).error.contains("レイヤー2"));
    click(&mut h, "表示する");
    stroke(&mut h);
    assert_eq!(doc(&h).editor.project().layers()[1].pixel(160, 100)[3], 255);
}
#[test]
fn audit_band() {
    for scale in [1., 1.5] {
        let mut h = ready();
        h.set_pixels_per_point(scale);
        h.run_steps(5);
        let fixed = |h: &H| {
            [
                shortcut!("元に戻す ", "Z"),
                shortcut!("やり直す ", "Y"),
                "全体を表示",
            ]
            .map(|s| h.get_by_label(s).rect())
        };
        let positions = fixed(&h);
        for (key_code, name) in [
            (Key::B, "ブラシ"),
            (Key::E, "消しゴム"),
            (Key::H, "表示を移動"),
        ] {
            key(&mut h, key_code);
            assert_eq!(positions, fixed(&h));
            assert_eq!(
                h.query_all_by_label("不透明度").count(),
                usize::from(key_code != Key::H)
            );
            assert!(h.query_by_label("制作").is_none());
            assert_eq!(h.query_by_label("色を選ぶ").is_some(), key_code == Key::B);
            for tool in ["ブラシ", "消しゴム"] {
                for prop in ["太さ", "不透明度"] {
                    let label = format!("{tool}の{prop}");
                    let sliders = h
                        .query_all_by_role(accesskit::Role::Slider)
                        .filter(|n| n.accesskit_node().label().as_deref() == Some(label.as_str()))
                        .collect::<Vec<_>>();
                    assert_eq!(sliders.len(), usize::from(tool == name), "{label}");
                    for r in sliders {
                        let rect = r.rect();
                        assert!(
                            rect.left() > positions[2].right()
                                && rect.right() <= 1280. / scale
                                && rect.bottom() < 90.,
                            "{rect:?}"
                        );
                    }
                }
            }
        }
    }
}
#[test]
fn audit_tool_memory() {
    let mut h = ready();
    let path = doc(&h).path.clone();
    for (k, x, a) in [(Key::B, 26., 103), (Key::E, 70., 187)] {
        key(&mut h, k);
        let b = &mut h.state_mut().doc.as_mut().unwrap().editor.workspace().brush;
        b.diameter = x;
        b.opacity = a;
    }
    click(&mut h, "‹ 作品一覧");
    wait(&mut h, |s| s.doc.is_none());
    h.state_mut().open(path);
    h.run_steps(5);
    for (k, x, a) in [(Key::B, 26., 103), (Key::E, 70., 187)] {
        key(&mut h, k);
        let b = &doc(&h).editor.project().workspace.brush;
        assert_eq!((b.diameter, b.opacity), (x, a));
    }
}
fn close_pane(h: &mut H, t: doc::Tab) {
    let path = doc(h).dock.find_tab(&t).unwrap();
    h.state_mut().doc.as_mut().unwrap().dock.remove_tab(path);
    h.run_steps(4);
}
#[test]
fn audit_color_and_panes() {
    use doc::Tab;
    let mut h = ready();
    let border = doc(&h).rect.right_center() + vec2(3., 0.);
    drag(&mut h, border, border - vec2(60., 0.));
    let orig = doc(&h).rect;
    close_pane(&mut h, Tab::Settings);
    assert!(h.query_by_label("色相").is_none());
    click(&mut h, "色を選ぶ");
    assert_eq!(doc(&h).rect, orig);
    let bar = h.get_by_label("色相").rect();
    drag(&mut h, bar.left_center() + vec2(2., 0.), bar.center());
    let plane = h.get_by_label("色の鮮やかさと明るさ").rect();
    drag(&mut h, plane.min + vec2(4., 4.), plane.center());
    let rgb = doc(&h).editor.project().workspace.brush.color;
    assert!(rgb[1] > rgb[0] && rgb[2] > rgb[0]);
    assert!(doc(&h).editor.project().workspace.colors.is_empty());
    stroke(&mut h);
    stroke(&mut h);
    assert_eq!(doc(&h).editor.project().workspace.colors, [rgb]);
    assert_eq!(doc(&h).editor.project().sample(160, 100), Some(rgb));
    close_pane(&mut h, Tab::Layers);
    click(&mut h, "表示");
    click(&mut h, "レイヤーを表示");
    assert_eq!(doc(&h).rect, orig);
    close_pane(&mut h, Tab::Tools);
    command(&mut h, "道具を表示");
    assert_eq!(doc(&h).rect, orig);
}
#[test]
fn audit_commands() {
    fn command(h: &mut H, name: &str) {
        ctrl(h, Key::K);
        enter_text(h, name);
        key(h, Key::Enter);
    }
    let mut h = ready();
    command(&mut h, "レイヤーを追加");
    assert_eq!(doc(&h).selected_index(), 1);
    ctrl(&mut h, Key::K);
    enter_text(&mut h, "Undo");
    key(&mut h, Key::Enter);
    assert_eq!(doc(&h).editor.project().layers().len(), 1);
    ctrl(&mut h, Key::K);
    enter_text(&mut h, "Redo");
    key(&mut h, Key::Enter);
    command(&mut h, "『レイヤー2』を隠す");
    assert!(!doc(&h).editor.project().layers()[1].visible);
    command(&mut h, "『レイヤー2』を削除");
    assert_eq!(doc(&h).editor.project().layers().len(), 1);
    ctrl(&mut h, Key::K);
    key(&mut h, Key::ArrowDown);
    assert_eq!(h.state().choice, 1);
    key(&mut h, Key::ArrowUp);
    assert_eq!(h.state().choice, 0);
    enter_text(&mut h, "見つからない語");
    h.get_by_label("「見つからない語」に一致する操作はありません");
    key(&mut h, Key::Escape);
    ctrl(&mut h, Key::K);
    h.event(Event::Ime(ImeEvent::Preedit {
        text: "ぶらし".into(),
        active_range_chars: None,
    }));
    h.step();
    h.event(Event::Ime(ImeEvent::Commit("ブラシ".into())));
    key(&mut h, Key::Enter);
    assert_eq!(h.state().dialog, Some(Dialog::Commands));
}
#[test]
fn audit_home() {
    let base = root();
    let mut h = harness(&base);
    h.state_mut().search = "海".into();
    h.run_steps(3);
    h.get_by_label("「海」に一致する作品はありません");
    let config = base.join("config");
    fs::create_dir_all(&config).unwrap();
    fs::write(config.join("recent.json"), b"bad").unwrap();
    let mut h = harness(&base);
    h.run_steps(3);
    h.get_by_label("最近開いた作品の一覧を読み込めません。作品フォルダを開いてください。");
    assert!(h.query_by_label("最近開いた作品はありません").is_none());
    assert_eq!(fs::read(config.join("recent.json")).unwrap(), b"bad");
}
#[test]
fn audit_names_and_status() {
    let mut h = ready();
    click(&mut h, "レイヤーを追加");
    click(&mut h, "レイヤーを追加");
    click(&mut h, "レイヤー2");
    click(&mut h, "『レイヤー2』を削除");
    click(&mut h, "レイヤーを追加");
    let p = doc(&h).editor.project();
    assert_eq!(
        p.layers()
            .iter()
            .map(|l| l.name.clone())
            .collect::<std::collections::HashSet<_>>()
            .len(),
        3
    );
    ctrl(&mut h, Key::S);
    idle(&mut h);
    let label = doc(&h).restore_label();
    assert!(label.contains(&date()[..10]));
    stroke(&mut h);
    h.get_by_label(&label);
    idle(&mut h);
    assert!(doc(&h).status.is_empty());
    h.state_mut().doc.as_mut().unwrap().clock = Some(Instant::now());
    click(&mut h, &label);
    idle(&mut h);
    h.get_by_label(shortcut!("", "Zで続きに戻れます"));
    ctrl(&mut h, Key::Z);
    assert!(
        h.query_by_label(shortcut!("", "Zで続きに戻れます"))
            .is_none()
    );
    key(&mut h, Key::Tab);
    h.get_by_label("Tabで戻す");
    key(&mut h, Key::Tab);
    assert!(h.query_by_label("Tabで戻す").is_none());
}

#[test]
fn audit_card_names() {
    let mut h = ready();
    let path = doc(&h).path.clone();
    click(&mut h, "‹ 作品一覧");
    wait(&mut h, |s| s.doc.is_none());
    let name = "とても長い名前の作品に同じ名前を付けたときに保存先を確認できることを調べる";
    h.state_mut().recent[0].name = name.into();
    h.run_steps(4);
    let label = h.get_by_label(name).rect();
    let date = h.get_by_label(&h.state().recent[0].opened).rect();
    assert_eq!(label.left(), date.left());
    assert!(label.width() < 345.);
    let at = label.left_top() + vec2(50., -50.);
    h.hover_at(at);
    h.run_steps(30);
    h.get_by_role(accesskit::Role::Tooltip)
        .get_by_value(&format!("{}\n{}", name, path.display()));
}
#[test]
fn audit_width_and_focus() {
    let mut h = ready();
    let base = doc(&h).rect.left();
    assert!(base <= 72.);
    h.set_pixels_per_point(1.5);
    h.run_steps(5);
    h.set_pixels_per_point(1.);
    h.run_steps(5);
    assert!((doc(&h).rect.left() - base).abs() <= 1.);
    let edge = doc(&h).rect.left_center() - vec2(3., 0.);
    drag(&mut h, edge, edge + vec2(50., 0.));
    let wide = doc(&h).rect.left();
    assert!(wide > base + 30.);
    close_pane(&mut h, doc::Tab::Settings);
    command(&mut h, "設定を表示");
    assert_eq!(wide, doc(&h).rect.left());
}

fn contrast(a: [u8; 4], b: [u8; 4]) -> f32 {
    let luminance = |rgba: [u8; 4]| {
        let [r, g, b, _] = rgba.map(|v| {
            let v = v as f32 / 255.;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(feature = "replay")]
#[test]
fn diameter_input_target() {
    let mut h = ready();
    for (tool, value) in [(Key::B, "14"), (Key::E, "180"), (Key::B, "320")] {
        key(&mut h, tool);
        let pos = replay::click_position(&h.ctx, "diameter", Some(doc(&h))).unwrap();
        h.hover_at(pos);
        h.step();
        h.drag_at(pos);
        h.step();
        h.drop_at(pos);
        h.run_steps(3);
        ctrl(&mut h, Key::A);
        enter_text(&mut h, value);
        key(&mut h, Key::Enter);
        let b = &doc(&h).editor.project().workspace.brush;
        assert_eq!(b.erase, tool == Key::E);
        assert_eq!(b.diameter, value.parse::<f32>().unwrap());
    }
}
#[test]
fn escape_restores_brush_sliders_until_release() {
    let mut h = ready();
    for label in ["ブラシの太さ", "ブラシの不透明度"] {
        let rect = h
            .query_all_by_role(accesskit::Role::Slider)
            .find(|n| n.accesskit_node().label().as_deref() == Some(label))
            .unwrap()
            .rect();
        let read = |h: &H| {
            let b = &doc(h).editor.project().workspace.brush;
            (b.diameter, b.opacity)
        };
        let before = read(&h);
        let pos = rect.left_center() + vec2(15., 0.);
        h.hover_at(pos);
        h.step();
        h.drag_at(pos);
        h.step();
        h.hover_at(rect.center());
        h.step();
        assert_ne!(before, read(&h));
        key(&mut h, Key::Escape);
        assert_eq!(before, read(&h));
        h.hover_at(pos);
        h.step();
        h.drop_at(pos);
        h.run_steps(3);
        assert_eq!(before, read(&h));
    }
}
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
    for file in ["a.GLB", "a.mov", "a.png"] {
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
    assert!(doc(&h).error.contains("対象を確認"), "{}", doc(&h).error);
    assert_eq!(doc(&h).editor.project().layers()[0].name, original);
    let d = h.state_mut().doc.as_mut().unwrap();
    d.start_job("別作品", work);
    let mut other = ready();
    other.state_mut().doc.as_mut().unwrap().jobs = std::mem::take(&mut d.jobs);
    wait(&mut other, |s| s.doc.as_ref().unwrap().jobs.is_empty());
    assert!(doc(&other).error.contains("別の作品"));
    assert_eq!(doc(&other).editor.project().layers()[0].name, original);
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .start_job("失敗例", |_| Err("読み取れません".into()));
    wait(&mut h, |s| s.doc.as_ref().unwrap().jobs.is_empty());
    assert!(doc(&h).error.contains("読み取れません"));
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
    assert!(!r.route(d, &target, Input::File(a.clone()), Pos2::ZERO));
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
