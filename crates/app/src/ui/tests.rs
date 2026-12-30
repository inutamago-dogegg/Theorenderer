use super::*;
use egui_kittest::kittest::NodeT as _;
use egui_kittest::{Harness, kittest::Queryable};
use std::{
    process::{Command, Stdio},
    time::Instant,
};
type H = Harness<'static, Studio>;

pub(super) fn buoy() -> Editor {
    use theo_core::{FIRST, Id as Target, Item, Kind, Op, Value};
    let mut e = Editor::new(Project::new("浮標".into(), 320, 200).unwrap());
    let cam = Target(Kind::Camera, 1);
    let ball = Target(Kind::Object, 1);
    let sky = Target(Kind::Sky, 1);
    let mat = Target(Kind::Material, 1);
    let slot = Target(Kind::Binding, 1);
    e.manual(vec![
        Op::Create(Item::new(cam, Some(FIRST)).with("position.z", Value::Number(4.))),
        Op::Set(FIRST.at("camera"), Value::Ref(Some(cam))),
        Op::Create(
            Item::new(sky, Some(FIRST))
                .with("name", Value::Text("夕方".into()))
                .with("top", Value::Color([0.1, 0.3, 0.6, 1.])),
        ),
        Op::Set(FIRST.at("sky"), Value::Ref(Some(sky))),
        Op::Create(
            Item::new(ball, Some(FIRST))
                .with("name", Value::Text("浮標".into()))
                .with("shape", Value::Choice("sphere".into()))
                .with("size", Value::Vec3([2.; 3])),
        ),
        Op::Create(Item::new(mat, None).with("color", Value::Color([0.2, 0.6, 0.7, 1.]))),
        Op::Create(
            Item::new(slot, Some(FIRST))
                .with("object", Value::Ref(Some(ball)))
                .with("material", Value::Ref(Some(mat))),
        ),
        Op::Layer(
            Box::new(theo_core::Layer::screen(
                2,
                FIRST,
                "球".into(),
                theo_core::Content::Scene3D,
            )),
            1,
        ),
    ])
    .unwrap();
    e
}

pub(super) fn reveal(h: &mut H, label: &str, bounds: Rect) {
    let visible = (0..120).any(|_| {
        if h.query_all_by_label(label).next().is_some() {
            return true;
        }
        h.step();
        false
    });
    assert!(visible, "{label} が現れません");
    let rect = |h: &H| h.query_all_by_label(label).next().expect(label).rect();
    h.query_all_by_label(label)
        .next()
        .expect(label)
        .scroll_to_me();
    h.step();
    settle(h, label, bounds, rect);
}

// 欄送りは次のコマから始まることがあるので、続けて動かなくなるまで待つ。
pub(super) fn settle(h: &mut H, label: &str, bounds: Rect, rect: impl Fn(&H) -> Rect) {
    let mut last = rect(h);
    let mut still = 0;
    for _ in 0..120 {
        h.step();
        let current = rect(h);
        still = if current == last && bounds.contains_rect(current) {
            still + 1
        } else {
            0
        };
        if still >= 4 {
            return;
        }
        last = current;
    }
    panic!("{label} が表示範囲に収まらないか、移動中です {last:?}");
}
// 試験の作品は落ちた時に見るため残し、一時間より前の回の分は次の回が消す。
fn sweep() {
    let target = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let profile = env::current_exe().ok().and_then(|exe| {
        let mut dir = exe.parent()?;
        while dir.parent()?.file_name()? != "target" {
            dir = dir.parent()?;
        }
        Some(dir.to_owned())
    });
    let scenes = target.join("scene-tests");
    for dir in [
        Some(target.join("tmp")),
        Some(scenes.clone()),
        Some(target),
        profile,
    ]
    .into_iter()
    .flatten()
    {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let ours = name.to_str().is_some_and(|name| {
                dir == scenes
                    || [
                        "ui-",
                        "test-clips-",
                        "placement-",
                        "motion-spring-",
                        "motion-flow-",
                        "range-",
                        "psd-render-",
                        "psd-flat-",
                        "coast-project-",
                        "assist-private-project-",
                        "assist-saved-",
                        "assist-cli-",
                        "writes-",
                    ]
                    .iter()
                    .filter_map(|prefix| name.strip_prefix(prefix))
                    .any(|run| {
                        run.split('-')
                            .next()
                            .is_some_and(|pid| pid.parse::<u32>().is_ok())
                    })
            });
            let old = entry
                .metadata()
                .ok()
                .filter(|m| m.is_dir())
                .and_then(|m| m.modified().ok()?.elapsed().ok())
                .is_some_and(|age| age > Duration::from_secs(3600));
            if ours && old {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
}
pub(super) fn root() -> PathBuf {
    static SWEEP: std::sync::Once = std::sync::Once::new();
    SWEEP.call_once(sweep);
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
#[track_caller]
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
// 静止画は作品の名前で一枚だけ残る。
pub(super) fn exported_still(work: &std::path::Path) -> PathBuf {
    exported(work, "png")
}
pub(super) fn exported(work: &std::path::Path, extension: &str) -> PathBuf {
    let name = storage::open(work).unwrap().name;
    work.join("書き出し/作品-001")
        .join(format!("{name}.{extension}"))
}
pub(super) fn aligned_numbers<S>(h: &Harness<'_, S>, names: &[&str]) {
    let fields = names.iter().map(|name| {
        h.query_all_by_label(name)
            .filter(|n| n.accesskit_node().role() == accesskit::Role::SpinButton)
            .map(|n| n.rect())
            .max_by(|a, b| a.left().total_cmp(&b.left()))
            .unwrap_or_else(|| panic!("{name} の数値欄がありません"))
    });
    aligned_rects(fields);
}

pub(super) fn aligned_rects(rects: impl IntoIterator<Item = Rect>) {
    let mut rects = rects.into_iter();
    let first = rects.next().unwrap();
    let mut compared = false;
    for r in rects {
        assert!(
            (r.left() - first.left()).abs() < 1.,
            "数値欄の左端 {first:?} {r:?}"
        );
        compared = true;
    }
    assert!(compared);
}

fn doc(h: &H) -> &Doc {
    h.state().doc.as_ref().unwrap()
}
// 動きのある絵を案で薄くし、採用・保存・再読込・PNG出力で同じコマを比べる。
pub(super) fn check_motion_variant(h: &mut H, time: f64) {
    use theo_core::{Grant, Item, Kind, Op, Origin, Value};
    let d = h.state_mut().doc.as_mut().unwrap();
    let p = d.editor.project();
    let id = p.next_id(Kind::Variant);
    let stage = p.selected_stage();
    let layer = p.layers().last().unwrap().uid();
    let batch = p.batch(
        Origin::Screen,
        vec![Op::Set(layer.at("opacity"), Value::Number(170.))],
    );
    d.editor
        .propose(Item::new(id, Some(stage)), batch, &Grant::manual())
        .unwrap();
    let trial = d.editor.project().variant(id).unwrap().overlay().unwrap();
    let renderer = render::Renderer::new().unwrap();
    let expected = renderer.frame(&trial, time).unwrap();
    d.editor
        .accept_together(&[(id, [1].into())].into())
        .unwrap();
    assert!(renderer.frame(d.editor.project(), time).unwrap() == expected);
    d.changed();
    drawing::save_for_reopen(h);
    let saved = storage::open(&doc(h).path).unwrap();
    assert!(renderer.frame(&saved, time).unwrap() == expected);
    let png = render::png(&saved, time).unwrap();
    assert!(
        image::load_from_memory(&png)
            .unwrap()
            .into_rgba8()
            .into_raw()
            == expected
    );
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
fn listed_key(h: &mut H, name: &str, id: &str) {
    ctrl(h, Key::K);
    h.event(Event::Text(name.into()));
    h.run_steps(3);
    let row = h
        .state()
        .bindings
        .rows()
        .iter()
        .find(|r| r.id == id)
        .unwrap();
    let keys = row
        .keys
        .iter()
        .map(|k| k.label.as_str())
        .collect::<Vec<_>>()
        .join(" / ");
    assert!(!keys.is_empty());
    h.get_by_label(&format!("{name}    {keys}"));
    key(h, Key::Escape);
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
            // 本物の窓から届くCtrlと同じ組。
            Modifiers::CTRL | Modifiers::COMMAND
        },
        key,
    );
    h.run_steps(4)
}

mod arrangement;
mod base;
mod calculation_shelf;
mod clicks;
mod compare;
#[path = "compare/ask/flow.rs"]
mod compare_ask_flow;
mod drawing;
#[path = "export/ui_tests.rs"]
mod export_flow;
mod fitting;
mod look;
mod motion;
mod net;
mod nodes;
mod p0;
mod panels;
mod past;
mod psd;
mod references;
mod research;
mod scene;
mod sequence;
mod svg;
mod works_ui;

pub(super) fn drain(h: &H) {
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

mod walk;
mod walkthrough;

#[test]
fn keys_follow_the_front_screen() {
    let mut h = ready();
    key(&mut h, Key::E);
    assert!(doc(&h).editor.project().workspace.brush.erase);
    key(&mut h, Key::B);
    ctrl(&mut h, Key::K);
    key(&mut h, Key::E);
    ctrl(&mut h, Key::N);
    assert_eq!(h.state().dialog, Some(Dialog::Commands));
    assert!(!doc(&h).editor.project().workspace.brush.erase);
    key(&mut h, Key::Escape);
    click(&mut h, "追加");
    click(&mut h, "球");
    let ball = doc(&h).selection()[0];
    key(&mut h, Key::E);
    assert_eq!(doc(&h).state.scene.mode, 1);
    h.event(Event::Ime(ImeEvent::Preedit {
        text: "あ".into(),
        active_range_chars: None,
    }));
    key(&mut h, Key::Delete);
    assert!(doc(&h).editor.project().item(ball).is_ok());
    h.event(Event::Ime(ImeEvent::Commit("あ".into())));
    h.run_steps(2);
    let button = h.get_by_label("全体を表示").rect().center();
    h.hover_at(button);
    h.step();
    key(&mut h, Key::Backspace);
    assert!(doc(&h).editor.project().item(ball).is_ok());
    key(&mut h, Key::Delete);
    assert!(doc(&h).editor.project().item(ball).is_err());
    ctrl(&mut h, Key::Z);
    assert!(doc(&h).editor.project().item(ball).is_ok());
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.run_steps(3);
    assert!(doc(&h).editor.project().item(ball).is_err());
}
#[test]
fn backspace_removes_only_the_duplicate_and_undo_restores_it() {
    let mut h = ready();
    click(&mut h, "追加");
    click(&mut h, "球");
    let ball = doc(&h).selection()[0];
    let canvas = doc(&h).rect.center();
    h.hover_at(canvas);
    h.step();
    ctrl(&mut h, Key::D);
    let copy = doc(&h).selection()[0];
    assert_ne!(copy, ball);
    key(&mut h, Key::Backspace);
    assert!(doc(&h).editor.project().item(copy).is_err());
    assert!(doc(&h).editor.project().item(ball).is_ok());
    ctrl(&mut h, Key::Z);
    assert!(doc(&h).editor.project().item(copy).is_ok());
}

#[test]
fn composition_keeps_command_choice_and_dialog() {
    let mut h = ready();
    ctrl(&mut h, Key::K);
    h.event(Event::Ime(ImeEvent::Preedit {
        text: "か".into(),
        active_range_chars: None,
    }));
    key(&mut h, Key::ArrowDown);
    assert_eq!(h.state().choice, 0);
    key(&mut h, Key::Enter);
    assert_eq!(h.state().dialog, Some(Dialog::Commands));
    h.event(Event::Ime(ImeEvent::Commit("か".into())));
    h.run_steps(2);
    assert!(h.state().command.contains('か'));
    key(&mut h, Key::Escape);
    ctrl(&mut h, Key::K);
    h.event(Event::Text("元に戻す".into()));
    h.run_steps(3);
    key(&mut h, Key::Enter);
    assert_eq!(h.state().dialog, Some(Dialog::Commands));
    assert_eq!(h.state().command, "元に戻す");
}

#[test]
fn change_command_key_in_search() {
    let mut h = ready();
    ctrl(&mut h, Key::K);
    h.event(Event::Text("作品だけを表示".into()));
    h.run_steps(4);
    click(&mut h, "Tab");
    key(&mut h, Key::Escape);
    assert_eq!(h.state().dialog, Some(Dialog::Commands));
    click(&mut h, "Tab");
    key(&mut h, Key::F8);
    h.get_by_label("作品だけを表示    F8");
    assert_eq!(h.state().command, "作品だけを表示");
    key(&mut h, Key::Escape);
    key(&mut h, Key::Tab);
    assert!(!doc(&h).solo);
    key(&mut h, Key::F8);
    assert!(doc(&h).solo);
}

#[test]
fn replace_and_reset_command_key() {
    let mut h = ready();
    ctrl(&mut h, Key::K);
    h.event(Event::Text("消しゴム".into()));
    h.run_steps(4);
    key(&mut h, Key::F2);
    key(&mut h, Key::Tab);
    h.get_by_label("Tab　「作品だけを表示」");
    let label = |h: &H, id: &str| {
        h.state()
            .bindings
            .rows()
            .iter()
            .find(|r| r.id == id)
            .unwrap()
            .keys
            .first()
            .map(|k| k.label.clone())
    };
    assert_eq!(label(&h, "eraser").as_deref(), Some("E"));
    assert_eq!(label(&h, "solo").as_deref(), Some("Tab"));
    click(&mut h, "置き換える");
    assert_eq!(label(&h, "eraser").as_deref(), Some("Tab"));
    assert_eq!(label(&h, "solo"), None);
    click(&mut h, "Tab");
    click(&mut h, "初めのキーに戻す");
    h.get_by_label("消しゴム    E");
}

#[test]
fn keys_fit_new_and_compare() {
    let mut h = ready();
    h.state_mut().doc.as_mut().unwrap().editor.workspace().pan = [30., 20.];
    h.key_press_modifiers(Modifiers::SHIFT, Key::Num1);
    h.run_steps(3);
    assert_eq!(doc(&h).editor.project().workspace.pan, [0.; 2]);
    click(&mut h, "案を比べる");
    key(&mut h, Key::N);
    assert!(doc(&h).state.compare.view.mode().small());
    ctrl(&mut h, Key::N);
    wait(&mut h, |s| s.dialog == Some(Dialog::New));
}

#[test]
fn layer_row_does_not_receive_object_shortcuts() {
    let mut h = ready();
    stroke(&mut h);
    click(&mut h, "レイヤー1");
    let before = doc(&h).revision;
    for k in [Key::Delete, Key::Backspace] {
        key(&mut h, k);
    }
    for k in [Key::C, Key::V, Key::D] {
        ctrl(&mut h, k);
    }
    assert_eq!(doc(&h).revision, before);
    listed_key(&mut h, "全体を表示", "fit");
    h.state_mut().doc.as_mut().unwrap().editor.workspace().pan = [30., 20.];
    h.key_press_modifiers(Modifiers::SHIFT, Key::Num1);
    h.run_steps(3);
    assert_eq!(doc(&h).editor.project().workspace.pan, [0.; 2]);
    listed_key(&mut h, "元に戻す", "undo");
    ctrl(&mut h, Key::Z);
    assert!(doc(&h).editor.can_redo());
}

#[test]
fn text_field_keeps_editing_keys() {
    let mut h = ready();
    stroke(&mut h);
    rename_first(&mut h);
    let before = doc(&h).revision;
    for k in [Key::E, Key::Space, Key::Backspace, Key::Delete] {
        key(&mut h, k);
    }
    for k in [Key::C, Key::V, Key::D, Key::Z] {
        ctrl(&mut h, k);
    }
    h.key_press_modifiers(Modifiers::SHIFT, Key::Num1);
    h.run_steps(3);
    assert!(doc(&h).renaming);
    assert_eq!(doc(&h).revision, before);
    assert!(!doc(&h).state.playing);
    assert!(!doc(&h).editor.project().workspace.brush.erase);
}

#[test]
fn changed_tool_binding_in_search_and_canvas() {
    let mut h = ready();
    let place = h.state().config.join("Theo");
    fs::create_dir_all(&place).unwrap();
    fs::write(
        place.join("keys.json"),
        r#"{"version":1,"tools":{"theorenderer":{"eraser":["F8"]}}}"#,
    )
    .unwrap();
    h.state_mut().bindings.refresh_focus(false);
    h.run_steps(2);
    ctrl(&mut h, Key::K);
    h.event(Event::Text("消しゴム".into()));
    h.run_steps(3);
    h.get_by_label("消しゴム    F8");
    assert!(h.query_by_label("消しゴム    E").is_none());
    key(&mut h, Key::Escape);
    key(&mut h, Key::E);
    assert!(!doc(&h).editor.project().workspace.brush.erase);
    key(&mut h, Key::F8);
    assert!(doc(&h).editor.project().workspace.brush.erase);
}

#[test]
fn tool_keys_and_timeline_change_the_document_view() {
    let mut h = ready();
    for tool in &REG.tools {
        let label = bindings::label(&h.ctx, tool.id);
        // グラデーションのように、最初はキーを割り当てていない道具もある。
        if label.is_empty() {
            continue;
        }
        key(&mut h, Key::from_name(&label).unwrap());
        let d = doc(&h);
        match tool.id {
            "eraser" => assert!(d.editor.project().workspace.brush.erase),
            "hand" => assert!(d.hand),
            "brush" => assert!(!d.hand && !d.editor.project().workspace.brush.erase),
            "sample_color" => assert_eq!(d.state.drawing.mode, "sample_color"),
            id => assert_eq!(d.state.drawing.mode, id),
        }
    }
    key(&mut h, Key::ArrowRight);
    assert!(doc(&h).editor.project().workspace.time > 0.);
    key(&mut h, Key::Home);
    assert_eq!(doc(&h).editor.project().workspace.time, 0.);
    key(&mut h, Key::Space);
    assert!(doc(&h).state.playing);
    key(&mut h, Key::Space);
    assert!(!doc(&h).state.playing);
}

// 保存が押している間に終わり、未保存の丸が消えても、押したボタンは効く。
#[test]
fn header_press_survives_the_end_of_a_save() {
    let mut h = ready();
    stroke(&mut h);
    assert!(doc(&h).dirty);
    let at = h.get_by_label("書き出す").rect().center();
    h.hover_at(at);
    h.step();
    h.drag_at(at);
    h.step();
    h.state_mut().doc.as_mut().unwrap().dirty = false;
    h.step();
    h.drop_at(at);
    h.run_steps(2);
    assert!(doc(&h).export.open);
}

// 書き出しとAIの欄を続けて開いても、後の欄だけが出て、前の欄へ戻る釦が残る。
#[test]
fn the_right_column_shows_only_the_panel_opened_last() {
    let mut h = ready();
    stroke(&mut h);
    for (label, export) in [("書き出す", true), ("AIに頼む", false), ("書き出す", true)]
    {
        h.get_by_label(label).click();
        h.run_steps(3);
        assert_eq!(doc(&h).export.settings_open(), export, "{label}");
        assert_eq!(doc(&h).state.compare.ask.open, !export, "{label}");
    }
}

// 全体が見えていた絵は、タイムラインを開いても切れず、閉じると元の大きさに戻る。
#[test]
fn whole_picture_stays_visible_when_the_timeline_opens() {
    let mut h = ready();
    let zoom = |h: &H| doc(h).editor.project().workspace.zoom;
    let whole = |h: &H| {
        let p = doc(h).editor.project();
        let (w, hh) = p.size();
        let area = doc(h).rect.size();
        w as f32 * zoom(h) <= area.x && hh as f32 * zoom(h) <= area.y
    };
    h.state_mut().doc.as_mut().unwrap().fit();
    h.run_steps(4);
    let fitted = zoom(&h);
    click(&mut h, "タイムライン");
    h.run_steps(4);
    assert!(whole(&h) && zoom(&h) < fitted);
    click(&mut h, "タイムラインを閉じる");
    h.run_steps(4);
    assert!((zoom(&h) - fitted).abs() < 1e-3);
    // 自分で決めた倍率も、閉じれば戻る。拡大して一部だけ見ている時は動かさない。
    for (own, moves) in [(fitted * 0.95, true), (fitted * 3., false)] {
        h.state_mut().doc.as_mut().unwrap().editor.workspace().zoom = own;
        h.run_steps(4);
        click(&mut h, "タイムライン");
        h.run_steps(4);
        assert_eq!(whole(&h), moves);
        assert_eq!(zoom(&h) != own, moves);
        click(&mut h, "タイムラインを閉じる");
        h.run_steps(4);
        assert_eq!(zoom(&h), own);
    }
}
