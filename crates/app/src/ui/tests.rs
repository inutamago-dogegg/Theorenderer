use super::*;
use egui_kittest::kittest::NodeT as _;
use egui_kittest::{Harness, kittest::Queryable};
use std::{
    process::{Command, Stdio},
    time::Instant,
};
type H = Harness<'static, Studio>;
pub(super) fn root() -> PathBuf {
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
fn scroll_click(h: &mut H, name: &str) {
    h.get_by_label(name).scroll_to_me();
    h.run_steps(15);
    click(h, name);
}
pub(super) fn wait(h: &mut H, done: impl Fn(&Studio) -> bool) {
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

mod base;
mod compare;
#[path = "compare/ask/flow.rs"]
mod compare_ask_flow;
mod drawing;
#[path = "export/ui_tests.rs"]
mod export_flow;
mod motion;
mod nodes;
mod p0;
mod references;
mod scene;

fn drain(h: &H) {
    h.state()
        .gpu
        .as_ref()
        .unwrap()
        .state
        .device
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
}

fn idle(h: &mut H) {
    wait(h, |s| {
        s.doc
            .as_ref()
            .is_some_and(|d| !d.needs_write && !d.waiting())
    })
}

pub(super) fn triangle_glb() -> Vec<u8> {
    let mut json = br#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],"buffers":[{"byteLength":36}],"bufferViews":[{"buffer":0,"byteLength":36}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}]}"#.to_vec();
    while !json.len().is_multiple_of(4) {
        json.push(32)
    }
    let n = json.len() as u32;
    let mut glb: Vec<_> = [0x46546c67, 2, n + 64, n, 0x4e4f534a]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    glb.extend(json);
    glb.extend([36, 0x004e4942].into_iter().flat_map(u32::to_le_bytes));
    glb.extend(
        [0., 0., 0., 1., 0., 0., 0., 1., 0.]
            .into_iter()
            .flat_map(f32::to_le_bytes),
    );
    glb
}

mod walkthrough;
