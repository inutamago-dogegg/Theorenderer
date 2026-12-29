use super::*;
use std::time::Instant;
use theo_assist::{Answer, Failure, Progress, Provider, Request};
pub(super) struct Fake(pub(super) std::sync::mpsc::Receiver<()>, pub(super) bool);
impl Provider for Fake {
    fn run(
        &self,
        r: &Request,
        path: &std::path::Path,
        _: &std::sync::atomic::AtomicBool,
        notify: &mut dyn FnMut(Progress),
    ) -> Result<Answer, Failure> {
        assert!(r.prompt().contains("夕方の光"));
        notify(Progress {
            activity: "返事を書いています",
            elapsed: Duration::ZERO,
            part: None,
            received: Some("途中".into()),
        });
        self.0.recv_timeout(Duration::from_secs(30)).unwrap();
        let text = if self.1 {
            r#"{"edits":[{"op":"set","target":"m1","field":"opacity","value":153,"seconds":null},{"op":"set","target":"m1","field":"visible","value":false,"seconds":null}]}"#
        } else {
            r#"{"edits":[{"op":"set","target":"m1","field":"opacity","value":153,"seconds":null}]}"#
        };
        let answer = Answer {
            thread: None,
            text: text.into(),
        };
        fs::write(path, serde_json::to_vec(&answer).unwrap())?;
        Ok(answer)
    }
}
#[test]
fn ask_for_another_picture() {
    ask_landscape(false);
}

#[test]
fn take_only_opacity_from_two_changes() {
    ask_landscape(true);
}

fn ask_landscape(hide_layer: bool) {
    let path = root();
    let dir = path.join("夕暮れの岬");
    let p = super::compare::landscape();
    storage::Writer::new(dir.clone())
        .submit(&p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let state =
        egui_kittest::wgpu::create_render_state(setup(), egui_wgpu::RendererOptions::PREDICTABLE);
    let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
    let mut h = Harness::builder()
        .renderer(gpu)
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(path.join("config"), path.join("projects"), Some(state)),
        );
    h.state_mut().open(dir.clone());
    h.run_steps(6);
    let (tx, rx) = std::sync::mpsc::channel();
    let a = &mut h.state_mut().doc.as_mut().unwrap().state.compare.ask;
    a.fake = Some(Box::new(Fake(rx, hide_layer)));
    let canvas = doc(&h).rect;
    click(&mut h, "AIに頼む");
    assert_eq!(doc(&h).rect, canvas);
    let words = "夕方の光に合わせて、少し淡くして";
    h.event(eframe::egui::Event::Text(words.into()));
    h.step();
    assert_eq!(doc(&h).state.compare.ask.words, words);
    h.event(eframe::egui::Event::Ime(ImeEvent::Preedit {
        text: "そら".into(),
        active_range_chars: None,
    }));
    h.step();
    assert!(doc(&h).state.compare.ask.words.contains("そら"));
    // 変換を取り消すと、窓からは空の変換中だけが届く。
    h.event(eframe::egui::Event::Ime(ImeEvent::Preedit {
        text: String::new(),
        active_range_chars: None,
    }));
    h.step();
    assert!(doc(&h).state.compare.ask.open);
    assert_eq!(doc(&h).state.compare.ask.words, words);
    let send = h.get_by_label("Codex に頼む").rect();
    assert!(send.top() >= 0. && send.bottom() <= 800. && send.right() <= 1280.);
    let shots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/compare");
    fs::create_dir_all(&shots).unwrap();
    let capture = |h: &mut H, name: &str| {
        for (width, height, suffix) in [(860., 600., "-narrow"), (1280., 800., "")] {
            h.set_size(vec2(width, height));
            h.run_steps(8);
            assert!(doc(h).state.compare.ask.open);
            if name == "ask" {
                let header = h.get_by_label("送る物を選ぶ").rect();
                let input = h.get_by_label("どう変えてみたい？").rect();
                let send = h.get_by_label("Codex に頼む").rect();
                let window = Rect::from_min_size(Pos2::ZERO, vec2(width, height));
                assert!(
                    [header, input, send]
                        .iter()
                        .all(|r| window.contains_rect(*r))
                );
                assert!(header.bottom() <= input.top() && input.bottom() <= send.top());
            }
            let name = format!("{name}{}", if hide_layer { "-two-edits" } else { "" });
            let file = shots.join(format!("{name}{suffix}.png"));
            drain(h);
            let image = h.render().unwrap();
            if !hide_layer || !matches!(name.as_str(), "ask-two-edits" | "ask-wait-two-edits") {
                image.save(file).unwrap();
            }
            let rect = doc(h).rect.shrink(12.);
            let mut sea = 0;
            let mut sun = 0;
            for y in rect.top() as u32..rect.bottom() as u32 {
                for x in rect.left() as u32..rect.right() as u32 {
                    let [r, g, b, _] = image.get_pixel(x, y).0;
                    sea += usize::from(b > 85 && r < 75 && g > 65);
                    sun += usize::from(r > 235 && g > 210 && b < 180);
                }
            }
            assert!(sea > 100 && sun > 100, "{name}{suffix} 海 {sea} 夕日 {sun}");
        }
    };
    capture(&mut h, "ask");
    scroll_click(&mut h, "Codex に頼む");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().state.compare.ask.answer == "途中"
    });
    let previous = doc(&h).selection();
    let before = doc(&h).editor.project().layers().len();
    h.run_steps(5);
    click(&mut h, "「別の案を頼む」を閉じる");
    assert!(!doc(&h).state.compare.ask.open);
    click(&mut h, "追加するレイヤーを選ぶ");
    click(&mut h, "レイヤーを追加");
    click(&mut h, "依頼を見る");
    assert_eq!(doc(&h).editor.project().layers().len(), before + 1);
    let added = doc(&h).selection();
    assert_ne!(added, previous);
    capture(&mut h, "ask-wait");
    tx.send(()).unwrap();
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .unwrap()
            .editor
            .project()
            .items(theo_core::Kind::Variant)
            .count()
            == 1
    });
    h.run_steps(5);
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .unwrap()
            .state
            .compare
            .ask
            .history_thumbnail_ready()
    });
    assert!(h.query_by_label("Codex に頼む").is_none());
    assert_eq!(doc(&h).selection(), added);
    h.get_by_label("現在の作品と並べる");
    capture(&mut h, "ask-reply");
    click(&mut h, "保存した返事");
    h.run_steps(12);
    capture(&mut h, "ask-history");
    click(&mut h, "保存した返事");
    if !hide_layer {
        click(&mut h, "次の案を頼む");
        h.run_steps(4);
        h.get_by_label("Codex に頼む");
        capture(&mut h, "ask-next");
    }
    click(&mut h, "現在の作品と並べる");
    let extra = if hide_layer { "-two-edits" } else { "" };
    if hide_layer {
        let hide = h.get_by_label("レイヤー1　非表示にする").rect();
        let opacity = h.get_by_label("レイヤー1　不透明度 60%").rect();
        assert!(hide.y_range().intersects(opacity.y_range()) && !hide.intersects(opacity));
        h.get_by_label("（元は100%）");
    }
    click(&mut h, "レイヤー1　不透明度 60%");
    wait(&mut h, |s| s.doc.as_ref().unwrap().state.compare.ready());
    for (width, height, suffix) in [(860., 600., "-narrow"), (1280., 800., "")] {
        h.set_size(vec2(width, height));
        h.run_steps(8);
        drain(&h);
        h.render()
            .unwrap()
            .save(shots.join(format!("ask-selected{extra}{suffix}.png")))
            .unwrap();
    }
    click(&mut h, "選択した変更を採用");
    let layer = doc(&h).editor.project().layer(p.layers()[0].uid()).unwrap();
    assert_eq!(layer.opacity, 153);
    assert!(layer.visible);
    if !hide_layer {
        for (width, height, suffix) in [(860., 600., "-narrow"), (1280., 800., "")] {
            h.set_size(vec2(width, height));
            h.run_steps(8);
            drain(&h);
            h.render()
                .unwrap()
                .save(shots.join(format!("ask-applied{suffix}.png")))
                .unwrap();
        }
    }
    ctrl(&mut h, Key::Z);
    assert_eq!(
        doc(&h)
            .editor
            .project()
            .layer(p.layers()[0].uid())
            .unwrap()
            .opacity,
        255
    );
    if hide_layer {
        return;
    }
    ctrl(&mut h, Key::S);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    h.state_mut().leave(Exit::Home);
    wait(&mut h, |s| s.doc.is_none());
    h.state_mut().open(dir);
    h.run_steps(6);
    assert!(doc(&h).state.compare.ask.answer.contains("opacity"));
    click(&mut h, "AIに頼む");
    h.state_mut().doc.as_mut().unwrap().state.compare.ask.words = "夕方の光を残して".into();
    h.run_steps(4);
    scroll_click(&mut h, "Codex に頼む");
    h.get_by_label("Codex が見つかりません。「依頼文をコピー」を押してください。");
    capture(&mut h, "ask-missing");
    scroll_click(&mut h, "依頼文をコピー");
    h.get_by_label("AIの返事を貼り付ける");
    capture(&mut h, "ask-paste");
    click(&mut h, "依頼文を編集");
    scroll_click(&mut h, "送る物を選ぶ");
    capture(&mut h, "ask-options");
    scroll_click(&mut h, "今の絵を添える");
    let start = Instant::now();
    while h.query_by_label("絵を外す").is_none() {
        assert!(start.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(10));
        h.step();
    }
    scroll_click(&mut h, "送る物を閉じる");
    capture(&mut h, "ask-picture");
    scroll_click(&mut h, "絵を外す");
    h.run_steps(3);
    assert!(h.query_by_label("絵を外す").is_none());
}

struct SheetReply;
impl Provider for SheetReply {
    fn run(
        &self,
        r: &Request,
        path: &std::path::Path,
        _: &std::sync::atomic::AtomicBool,
        _: &mut dyn FnMut(Progress),
    ) -> Result<Answer, Failure> {
        assert_eq!(r.images().len(), 1);
        assert!(r.prompt().contains("左上から順に0.000、1.000秒"));
        let mut reader = png::Decoder::new(std::io::Cursor::new(&r.images()[0]))
            .read_info()
            .unwrap();
        let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut bytes).unwrap();
        assert_eq!((info.width, info.height), (964, 300));
        assert!(
            bytes
                .as_chunks::<{ 964 * 4 }>()
                .0
                .iter()
                .any(|line| line[..480 * 4] != line[484 * 4..])
        );
        let answer = Answer{thread:None,text:r#"{"edits":[{"op":"set","target":"m1","field":"visible","value":false,"seconds":null}]}"#.into()};
        fs::write(path, serde_json::to_vec(&answer).unwrap())?;
        Ok(answer)
    }
}

#[test]
fn motion_sheet_after_reopen() {
    use theo_core::{Key as MotionKey, Op, Value};
    let path = root();
    let dir = path.join("岬");
    let mut editor = Editor::new(super::compare::landscape());
    let id = editor.project().layers()[0].uid();
    editor
        .manual(vec![
            Op::PutKey(MotionKey::new(
                0,
                id.at("opacity"),
                0.0.into(),
                Value::Number(255.),
            )),
            Op::PutKey(MotionKey::new(
                0,
                id.at("opacity"),
                1.0.into(),
                Value::Number(70.),
            )),
        ])
        .unwrap();
    storage::Writer::new(dir.clone())
        .submit(editor.project(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let state =
        egui_kittest::wgpu::create_render_state(setup(), egui_wgpu::RendererOptions::PREDICTABLE);
    let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
    let mut h = Harness::builder()
        .renderer(gpu)
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(path.join("config"), path.join("projects"), Some(state)),
        );
    h.state_mut().open(dir);
    h.run_steps(6);
    let d = h.state_mut().doc.as_mut().unwrap();
    d.editor.workspace().time = 0.4;
    d.state.compare.ask.words = "消える間を見て".into();
    d.state.compare.ask.fake = Some(Box::new(SheetReply));
    click(&mut h, "AIに頼む");
    scroll_click(&mut h, "送る物を選ぶ");
    scroll_click(&mut h, "動きのコマを添える");
    let start = Instant::now();
    let label = "絵を外す";
    while h.query_by_label(label).is_none() {
        assert!(start.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(10));
        h.step();
    }
    let first = h.get_by_label("0.000秒").rect();
    let last = h.get_by_label("1.000秒").rect();
    assert!(first.right() <= last.left());
    assert_eq!(doc(&h).editor.project().workspace.time, 0.4);
    scroll_click(&mut h, "送る物を閉じる");
    let shots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/compare");
    fs::create_dir_all(&shots).unwrap();
    for (w, height, suffix) in [(860., 600., "-narrow"), (1280., 800., "")] {
        h.set_size(vec2(w, height));
        h.run_steps(8);
        drain(&h);
        h.render()
            .unwrap()
            .save(shots.join(format!("ask-motion{suffix}.png")))
            .unwrap();
    }
    scroll_click(&mut h, "Codex に頼む");
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .unwrap()
            .editor
            .project()
            .items(theo_core::Kind::Variant)
            .count()
            == 1
    });
    assert!(doc(&h).editor.project().layer(id).unwrap().visible);
}

struct Unavailable(bool);
impl Provider for Unavailable {
    fn run(
        &self,
        _: &Request,
        _: &std::path::Path,
        _: &std::sync::atomic::AtomicBool,
        notify: &mut dyn FnMut(Progress),
    ) -> Result<Answer, Failure> {
        Err(if self.0 {
            Failure::SignIn
        } else {
            notify(Progress {
                elapsed: Duration::ZERO,
                activity: "返事を書いています",
                part: Some(r#"{"edits":[{"op":"set","#.into()),
                received: None,
            });
            Failure::Quota(None)
        })
    }
}

#[test]
fn retry_and_paste_after_service_failure() {
    let mut h = ready();
    click(&mut h, "AIに頼む");
    let words = "夕方の光に合わせて";
    h.state_mut().doc.as_mut().unwrap().state.compare.ask.words = words.into();
    for (login, error) in [(true, Failure::SignIn), (false, Failure::Quota(None))] {
        h.state_mut().doc.as_mut().unwrap().state.compare.ask.fake =
            Some(Box::new(Unavailable(login)));
        h.run_steps(4);
        if login {
            h.event(eframe::egui::Event::Ime(ImeEvent::Preedit {
                text: "そら".into(),
                active_range_chars: None,
            }));
            h.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
            h.step();
            assert!(doc(&h).state.compare.ask.words.contains("そら"));
            h.event(eframe::egui::Event::Ime(ImeEvent::Preedit {
                text: String::new(),
                active_range_chars: None,
            }));
            h.run_steps(2);
            h.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
            h.step();
        } else {
            scroll_click(&mut h, "Codex に頼む");
        }
        wait(&mut h, |s| {
            let ask = &s.doc.as_ref().unwrap().state.compare.ask;
            ask.stopped_with(error.message())
        });
        let ask = &doc(&h).state.compare.ask;
        assert_eq!(ask.words, words);
        assert!(ask.answer.is_empty());
        h.run_steps(2);
        assert!(h.query_by_label("返事を貼り付ける").is_none());
    }
    scroll_click(&mut h, "依頼文をコピー");
    h.state_mut().doc.as_mut().unwrap().state.compare.ask.answer = "途中".into();
    h.run_steps(4);
    scroll_click(&mut h, "返事から案を作る");
    h.get_by_label("AIの返事を貼り付ける");
    h.state_mut().doc.as_mut().unwrap().state.compare.ask.answer =
        r#"{"edits":[{"op":"set","target":"m1","field":"opacity","value":153,"seconds":null}]}"#
            .into();
    h.run_steps(4);
    scroll_click(&mut h, "返事から案を作る");
    h.get_by_label("現在の作品と並べる");
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, 255);
}

#[test]
fn narrow_request_can_remove_one_of_many_layers_from_the_count() {
    use theo_core::{Content, FIRST, Id, Kind, Layer, Op};
    let mut h = ready();
    h.set_size(vec2(860., 600.));
    h.run_steps(5);
    let d = h.state_mut().doc.as_mut().unwrap();
    for (index, title) in ["遠くの海に映る光", "手前の波に映る光", "砂浜に落ちる影"]
        .into_iter()
        .enumerate()
    {
        let layer = Layer::screen(
            index as u64 + 2,
            FIRST,
            title.into(),
            Content::Vector(Vec::new()),
        );
        d.apply_ops(vec![Op::Layer(Box::new(layer), index + 1)]);
    }
    d.select((1..=4).map(|n| Id(Kind::Layer, n)));
    h.run_steps(3);
    click(&mut h, "AIに頼む");
    let title = h.get_by_label("送る物を選ぶ").rect();
    let count = h.get_by_label("ほか3つ").rect();
    assert!(title.right() <= count.left() && count.right() <= 860.);
    assert!(title.y_range().contains(count.center().y));
    click(&mut h, "ほか3つ");
    h.get_by_role_and_label(accesskit::Role::CheckBox, "砂浜に落ちる影")
        .scroll_to_me();
    h.run_steps(15);
    h.get_by_role_and_label(accesskit::Role::CheckBox, "砂浜に落ちる影")
        .click();
    h.run_steps(4);
    scroll_click(&mut h, "送る物を閉じる");
    h.get_by_label("ほか2つ");
    assert_eq!(doc(&h).selection().len(), 4);
}

#[test]
fn automatic_reply_can_be_undone() {
    let mut h = ready();
    let (tx, rx) = std::sync::mpsc::channel();
    let ask = &mut h.state_mut().doc.as_mut().unwrap().state.compare.ask;
    ask.words = "夕方の光に合わせて".into();
    ask.fake = Some(Box::new(Fake(rx, true)));
    click(&mut h, "AIに頼む");
    scroll_click(&mut h, "送る物を選ぶ");
    click(&mut h, "自動で現在の作品に採用");
    scroll_click(&mut h, "Codex に頼む");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().state.compare.ask.answer == "途中"
    });
    tx.send(()).unwrap();
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().editor.project().layers()[0].opacity == 153
    });
    assert!(!doc(&h).editor.project().layers()[0].visible);
    ctrl(&mut h, Key::Z);
    let layer = &doc(&h).editor.project().layers()[0];
    assert!(layer.visible);
    assert_eq!(layer.opacity, 255);
}

/// 書いている途中でやめても、書き終わった変更は案として残る。
struct Halfway;
impl Provider for Halfway {
    fn run(
        &self,
        _: &Request,
        _: &std::path::Path,
        cancel: &std::sync::atomic::AtomicBool,
        notify: &mut dyn FnMut(Progress),
    ) -> Result<Answer, Failure> {
        notify(Progress {
            activity: "返事を書いています",
            elapsed: Duration::ZERO,
            part: Some(
                r#"{"edits":[{"op":"set","target":"m1","field":"opacity","value":153,"seconds":null},{"op":"set","target":"m1","fie"#
                    .into(),
            ),
            received: None,
        });
        while !cancel.load(std::sync::atomic::Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(5));
        }
        Err(Failure::Cancelled)
    }
}

#[test]
fn stopping_keeps_finished_changes_as_an_idea() {
    let mut h = ready();
    let ask = &mut h.state_mut().doc.as_mut().unwrap().state.compare.ask;
    ask.words = "夕方の光に合わせて".into();
    ask.fake = Some(Box::new(Halfway));
    click(&mut h, "AIに頼む");
    scroll_click(&mut h, "Codex に頼む");
    wait(&mut h, |s| {
        !s.doc.as_ref().unwrap().state.compare.ask.answer.is_empty()
    });
    h.run_steps(2);
    assert!(h.query_by_label_contains("変更1つ").is_some());
    click(&mut h, "依頼をやめる");
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .unwrap()
            .editor
            .project()
            .items(theo_core::Kind::Variant)
            .count()
            == 1
    });
    h.run_steps(3);
    h.get_by_label("現在の作品と並べる");
    // 作品には触らず、案として選べる。
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, 255);
}

#[test]
fn connection_choices_are_reachable_from_the_request_without_connecting() {
    let root = root();
    let path = root.join("空");
    let p = Project::new("空".into(), 240, 150).unwrap();
    storage::Writer::new(path.clone())
        .submit(&p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let state = p0::screen_state();
    let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
    let mut h = Harness::builder()
        .renderer(gpu)
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(root.join("config"), root.clone(), Some(state)),
        );
    h.state_mut().open(path);
    wait(&mut h, |s| s.doc.is_some());
    h.step();
    click(&mut h, "AIに頼む");
    click(&mut h, "送る物を選ぶ");
    click(&mut h, "外部AIの接続設定");
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/look");
    fs::create_dir_all(&dir).unwrap();
    for (w, height) in [(1280., 800.), (860., 600.)] {
        h.set_size(vec2(w, height));
        h.step();
        settle(
            &mut h,
            "MCP設定をコピー",
            Rect::from_min_size(Pos2::ZERO, vec2(w, height)),
            |h| h.get_by_label("MCP設定をコピー").rect(),
        );
        for label in [
            "選んだ物だけ",
            "作品全体",
            "この作品をつなぐ",
            "MCP設定をコピー",
        ] {
            let rect = h.get_by_label(label).rect();
            assert!(
                Rect::from_min_size(Pos2::ZERO, vec2(w, height)).contains_rect(rect),
                "{label}"
            );
        }
        assert!(!doc(&h).outside.connected());
        drain(&h);
        h.render()
            .unwrap()
            .save(dir.join(format!("connect-{w}.png")))
            .unwrap();
    }
}

#[test]
fn enclose_ask_and_adopt_without_painting_outside() {
    ask_for_point(None);
}

#[test]
fn enclose_and_limit_time_then_compare_and_adopt() {
    ask_for_point(Some([0., 1.]));
}

fn ask_for_point(range: Option<[f64; 2]>) {
    let mut h = ready();
    h.state_mut().doc.as_mut().unwrap().state.motion.range = range;
    key(&mut h, Key::Q);
    drawing::drag(&mut h, vec2(-30., -30.), vec2(30., 30.));
    let area = doc(&h).editor.selection.as_ref().unwrap();
    assert_ne!(area.at(160, 100), 0);
    assert_eq!(area.at(0, 0), 0);
    click(&mut h, "AIに頼む");
    h.event(eframe::egui::Event::Text("囲んだ所に青い点".into()));
    h.step();
    scroll_click(&mut h, "送る物を選ぶ");
    scroll_click(&mut h, "依頼文をコピー");
    h.state_mut().doc.as_mut().unwrap().state.compare.ask.answer =
        r#"{"edits":[{"op":"set","target":"m1","field":"pixels","value":[[160,100,0,0,255,255],[0,0,255,0,0,255]],"seconds":null}]}"#.into();
    h.step();
    scroll_click(&mut h, "返事から案を作る");
    click(&mut h, "現在の作品と並べる");
    wait(&mut h, |s| s.doc.as_ref().unwrap().state.compare.ready());
    h.get_by_label("範囲外を除外");
    click(&mut h, "すべて採用");
    let p = doc(&h).editor.project();
    let inside = p.with_pixels_at(0.);
    if range.is_some() {
        assert_eq!(p.layers()[0].pixel(160, 100), [0; 4]);
        assert!(p.with_pixels_at(1.).is_none());
    }
    let layer = &inside.as_ref().unwrap_or(p).layers()[0];
    assert_eq!(layer.pixel(160, 100), [0, 0, 255, 255]);
    assert_eq!(layer.pixel(0, 0), [0; 4]);
}

#[test]
fn a_moving_answer_plays_beside_the_work_and_is_taken_as_one_motion() {
    let mut h = ready();
    stroke(&mut h);
    click(&mut h, "AIに頼む");
    h.event(eframe::egui::Event::Text("この線を弾ませて".into()));
    h.step();
    scroll_click(&mut h, "送る物を選ぶ");
    scroll_click(&mut h, "依頼文をコピー");
    let edits: Vec<_> = (0..9)
        .map(|i| {
            serde_json::json!({"op":"key","target":"m1","field":"position.y",
                "value":if i % 2 == 0 { -40. } else { 30. },"seconds":0.5 + i as f64 * 0.25})
        })
        .collect();
    h.state_mut().doc.as_mut().unwrap().state.compare.ask.answer =
        serde_json::json!({"edits":edits}).to_string();
    h.step();
    scroll_click(&mut h, "返事から案を作る");
    click(&mut h, "現在の作品と並べる");
    wait(&mut h, |s| s.doc.as_ref().unwrap().state.compare.showing());
    let d = doc(&h);
    assert!(d.state.playing && d.editor.project().workspace.time >= 0.5);
    h.render()
        .unwrap()
        .save(crate::ui::tests::root().join("moving-answer.png"))
        .unwrap();
    click(&mut h, "停止");
    click(&mut h, "レイヤー1　上下のキー　9個　0.50〜2.50 秒");
    click(&mut h, "選択した変更を採用");
    let p = doc(&h).editor.project();
    let id = p.layers()[0].uid();
    assert_eq!(p.keys(&id.at("position.y")).len(), 9);
}

struct Disconnected;
impl Provider for Disconnected {
    fn run(
        &self,
        request: &Request,
        _: &std::path::Path,
        _: &std::sync::atomic::AtomicBool,
        _: &mut dyn FnMut(Progress),
    ) -> Result<Answer, Failure> {
        assert!(request.images().is_empty());
        Err(Failure::Offline)
    }
}

struct ConversationReply {
    target: theo_core::Id,
    release: Option<std::sync::mpsc::Receiver<()>>,
}

impl Provider for ConversationReply {
    fn run(
        &self,
        request: &Request,
        path: &std::path::Path,
        _: &std::sync::atomic::AtomicBool,
        notify: &mut dyn FnMut(Progress),
    ) -> Result<Answer, Failure> {
        assert_eq!(request.marks().len(), 1);
        assert_eq!(request.marks()["m1"], self.target);
        if let Some(release) = &self.release {
            assert!(request.prompt().contains("こちらも薄く"));
            assert_eq!(request.images().len(), 1);
            let pixels = image::load_from_memory(&request.images()[0])
                .unwrap()
                .into_rgba8();
            // 前の線は中央、頼み直した線は右だけにある。
            assert_eq!(pixels.get_pixel(160, 100)[3], 0);
            assert!(
                pixels
                    .enumerate_pixels()
                    .any(|(x, _, p)| x > 160 && p[3] > 0)
            );
            notify(Progress {
                activity: "返事を書いています",
                elapsed: Duration::ZERO,
                part: None,
                received: Some("途中".into()),
            });
            release.recv_timeout(Duration::from_secs(20)).unwrap();
        }
        let answer = Answer {
            thread: Some("test-conversation".into()),
            text: r#"{"edits":[{"op":"set","target":"m1","field":"opacity","value":153,"seconds":null}]}"#.into(),
        };
        fs::write(path, serde_json::to_vec(&answer).unwrap())?;
        Ok(answer)
    }
}

// 117　選び直した線だけを同じ会話で直し、待つ間に別の線へ戻っても採用先は変わらない。
#[test]
fn continue_with_the_new_layer_from_blank_to_export() {
    let root = root();
    let dir = root.join("二本の線");
    let p = Project::new("二本の線".into(), 320, 200).unwrap();
    storage::Writer::new(dir.clone())
        .submit(&p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let state = p0::screen_state();
    let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
    let mut h = Harness::builder()
        .renderer(gpu)
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(root.join("config"), root.join("projects"), Some(state)),
        );
    h.state_mut().open(dir.clone());
    wait(&mut h, |s| s.doc.is_some());
    h.run_steps(4);
    key(&mut h, Key::B);
    stroke(&mut h);
    let first = doc(&h).selection()[0];
    assert_ne!(
        doc(&h)
            .editor
            .project()
            .layer(first)
            .unwrap()
            .pixel(160, 100)[3],
        0
    );
    click(&mut h, "AIに頼む");
    h.event(eframe::egui::Event::Text("薄く".into()));
    h.step();
    click(&mut h, "送る物を選ぶ");
    scroll_click(&mut h, "新しく始める");
    h.state_mut().doc.as_mut().unwrap().state.compare.ask.fake =
        Some(Box::new(ConversationReply {
            target: first,
            release: None,
        }));
    scroll_click(&mut h, "Codex に頼む");
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .unwrap()
            .state
            .compare
            .ask
            .history_thumbnail_ready()
    });
    click(&mut h, "「別の案を頼む」を閉じる");
    // 資料の画面から開くと、前の案を閉じなくても次を頼める。
    key(&mut h, Key::Num2);
    click(&mut h, "AIに頼む");
    h.get_by_label("Codex に頼む");
    assert!(h.query_by_label("次の案を頼む").is_none());
    click(&mut h, "「別の案を頼む」を閉じる");
    click(&mut h, "作品に戻る");
    click(&mut h, "追加するレイヤーを選ぶ");
    click(&mut h, "レイヤーを追加");
    let second = doc(&h).selection()[0];
    assert_ne!(first, second);
    key(&mut h, Key::B);
    drawing::drag(&mut h, vec2(55., 0.), vec2(88., 0.));
    click(&mut h, "AIに頼む");
    h.event(eframe::egui::Event::Text("こちらも薄く".into()));
    h.step();
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .unwrap()
            .state
            .compare
            .ask
            .confirmed_picture()
            == Some(true)
    });
    let ask = &doc(&h).state.compare.ask;
    assert_eq!(ask.words, "こちらも薄く");
    assert_eq!(
        ask.conversation(),
        Some(theo_assist::Conversation::Resume(
            "test-conversation".into()
        ))
    );
    let shots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/compare");
    fs::create_dir_all(&shots).unwrap();
    for (w, height) in [(860., 600.), (1280., 800.)] {
        h.set_size(vec2(w, height));
        h.run_steps(4);
        let bounds = Rect::from_min_size(Pos2::ZERO, vec2(w, height));
        reveal(&mut h, "絵を外す", bounds);
        drain(&h);
        h.render()
            .unwrap()
            .save(shots.join(format!("continue-{w}.png")))
            .unwrap();
        reveal(&mut h, "Codex に頼む", bounds);
    }
    // 送信後に切断されても、外した絵を戻さず同じ文で再試行できる。
    scroll_click(&mut h, "絵を外す");
    h.state_mut().doc.as_mut().unwrap().state.compare.ask.fake = Some(Box::new(Disconnected));
    scroll_click(&mut h, "Codex に頼む");
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .unwrap()
            .state
            .compare
            .ask
            .stopped_with(Failure::Offline.message())
    });
    scroll_click(&mut h, "送る物を選ぶ");
    scroll_click(&mut h, "今の絵を添える");
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .unwrap()
            .state
            .compare
            .ask
            .confirmed_picture()
            == Some(true)
    });
    scroll_click(&mut h, "送る物を閉じる");
    let ask = &doc(&h).state.compare.ask;
    assert_eq!(ask.words, "こちらも薄く");
    assert_eq!(
        ask.conversation(),
        Some(theo_assist::Conversation::Resume(
            "test-conversation".into()
        ))
    );
    let (tx, rx) = std::sync::mpsc::channel();
    h.state_mut().doc.as_mut().unwrap().state.compare.ask.fake =
        Some(Box::new(ConversationReply {
            target: second,
            release: Some(rx),
        }));
    scroll_click(&mut h, "Codex に頼む");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().state.compare.ask.answer == "途中"
    });
    click(&mut h, "「別の案を頼む」を閉じる");
    click(&mut h, "レイヤー1");
    assert_eq!(doc(&h).selection(), vec![first]);
    click(&mut h, "依頼を見る");
    tx.send(()).unwrap();
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .unwrap()
            .state
            .compare
            .ask
            .history_thumbnail_ready()
    });
    assert_eq!(doc(&h).editor.project().layer(second).unwrap().opacity, 255);
    click(&mut h, "現在の作品と並べる");
    wait(&mut h, |s| s.doc.as_ref().unwrap().state.compare.ready());
    click(&mut h, "レイヤー2　不透明度 60%");
    click(&mut h, "選択した変更を採用");
    let check = |p: &Project, opacity: u8| {
        assert_eq!(p.layer(first).unwrap().opacity, 255);
        assert_eq!(p.layer(second).unwrap().opacity, opacity);
    };
    check(doc(&h).editor.project(), 153);
    ctrl(&mut h, Key::Z);
    check(doc(&h).editor.project(), 255);
    ctrl(&mut h, Key::Y);
    check(doc(&h).editor.project(), 153);
    ctrl(&mut h, Key::S);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    h.state_mut().leave(Exit::Home);
    wait(&mut h, |s| s.doc.is_none());
    h.state_mut().open(dir.clone());
    wait(&mut h, |s| s.doc.is_some());
    h.run_steps(4);
    check(doc(&h).editor.project(), 153);
    click(&mut h, "書き出す");
    click(&mut h, "書き出す");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().export.label() == "書き出し完了"
    });
    let png = image::open(exported_still(&dir)).unwrap().into_rgba8();
    assert_eq!(png.dimensions(), (320, 200));
    assert_ne!(png.get_pixel(160, 100), png.get_pixel(0, 0));
}

struct ContourReply(Vec<u8>);

impl Provider for ContourReply {
    fn run(
        &self,
        request: &Request,
        path: &std::path::Path,
        _: &std::sync::atomic::AtomicBool,
        _: &mut dyn FnMut(Progress),
    ) -> Result<Answer, Failure> {
        assert_eq!(request.images(), std::slice::from_ref(&self.0));
        assert!(request.marks().is_empty());
        assert!(request.prompt().contains("赤い輪"));
        let answer = Answer {
            thread: None,
            text: r#"{"edits":[
                {"op":"set","target":"1","field":"contour","seconds":null,"value":[[150,90],[170,90],[170,110],[150,110]]},
                {"op":"set","target":"2","field":"contour","seconds":null,"value":[[120,60],[200,60],[200,140],[120,140]]},
                {"op":"set","target":"2","field":"contour","seconds":null,"value":[[150,90],[170,90],[170,110],[150,110]]}
            ]}"#.into(),
        };
        std::thread::sleep(Duration::from_millis(400));
        fs::write(path, serde_json::to_vec(&answer).unwrap())?;
        Ok(answer)
    }
}

// 140　白紙に描いた赤い円の縁だけを塗り替え、穴と外側の赤を残す。
#[test]
fn recolor_only_the_chosen_ring_from_blank_to_export() {
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    let dir = d.path.clone();
    d.editor.workspace().brush.color = [220, 30, 20];
    d.editor.workspace().brush.diameter = 120.;
    d.editor.begin([160., 100.]).unwrap();
    d.editor.finish(false);
    d.changed();
    let before = render::png(d.editor.project(), 0.).unwrap();
    d.state.compare.ask.fake = Some(Box::new(ContourReply(before)));
    key(&mut h, Key::Q);
    drawing::drag(&mut h, vec2(-6., -6.), vec2(6., 6.));
    let previous = doc(&h).editor.selection.clone().unwrap();
    click(&mut h, "AIに囲んでもらう");
    h.event(eframe::egui::Event::Text("赤い輪".into()));
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .unwrap()
            .state
            .compare
            .ask
            .confirmed_picture()
            == Some(true)
    });
    click(&mut h, "Codex に頼む");
    // 閉じて描いている間に届いても、開けばすぐ候補が見える。
    h.state_mut().doc.as_mut().unwrap().state.compare.ask.open = false;
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().state.compare.ask.contours_ready()
    });
    h.run_steps(3);
    h.state_mut().doc.as_mut().unwrap().editor.workspace().time = 0.5;
    click(&mut h, "囲みの候補を見る");
    assert!(h.query_by_label("この囲みを使う").is_none());
    assert_eq!(doc(&h).editor.selection.as_ref(), Some(&previous));
    click(&mut h, "頼んだ時の 0.00 秒へ戻る");
    h.run_steps(3);
    click(&mut h, "候補2");
    click(&mut h, "候補1");
    let rect = doc(&h).follow_image;
    let at = rect.center() + vec2(rect.width() / 16., 0.);
    h.hover_at(at);
    h.step();
    h.drag_at(at);
    h.step();
    h.drop_at(at);
    h.step();
    assert_eq!(doc(&h).editor.selection.as_ref(), Some(&previous));
    click(&mut h, "この囲みを使う");
    let area = doc(&h).editor.selection.as_ref().unwrap();
    assert_eq!((area.at(160, 100), area.at(180, 100)), (0, 255));
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.selection.as_ref(), Some(&previous));
    ctrl(&mut h, Key::Y);
    scroll_click(&mut h, "選択内に描く");
    let d = h.state_mut().doc.as_mut().unwrap();
    d.editor.workspace().brush.color = [20, 40, 220];
    d.editor.begin([160., 100.]).unwrap();
    d.editor.finish(false);
    d.changed();
    drawing::save_for_reopen(&mut h);
    drop(h);
    let mut h = harness(dir.parent().unwrap());
    h.state_mut().open(dir);
    wait(&mut h, |s| {
        s.doc.as_ref().is_some_and(|d| d.rect.is_positive())
    });
    let png = image::load_from_memory(&render::png(doc(&h).editor.project(), 0.).unwrap())
        .unwrap()
        .into_rgba8();
    for (x, blue) in [(160, false), (180, true), (205, false)] {
        let [r, _, b, _] = png.get_pixel(x, 100).0;
        assert!(if blue { b > r } else { r > b }, "x={x} r={r} b={b}");
    }
}
