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
    h.get_by_label("本編と並べる");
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
    click(&mut h, "本編と並べる");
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
    scroll_click(&mut h, "送る絵を確認");
    let start = Instant::now();
    while h
        .query_by_label("選んだ物の周りも含め、この絵を送る")
        .is_none()
    {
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
    scroll_click(&mut h, "キーの絵を確認する");
    let start = Instant::now();
    let label = "選んだ物の周りも含め、この絵を送る";
    while h.query_by_label(label).is_none() {
        assert!(start.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(10));
        h.step();
    }
    let first = h.get_by_label("0.000秒").rect();
    let last = h.get_by_label("1.000秒").rect();
    assert!(first.right() <= last.left());
    assert_eq!(doc(&h).editor.project().workspace.time, 0.4);
    scroll_click(&mut h, label);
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
    h.get_by_label("本編と並べる");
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
    click(&mut h, "自動で本編に採用");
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
    h.get_by_label("本編と並べる");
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
    scroll_click(&mut h, "送るものを選ぶ");
    scroll_click(&mut h, "普段の会話に渡す文をコピー");
    h.state_mut().doc.as_mut().unwrap().state.compare.ask.answer =
        r#"{"edits":[{"op":"set","target":"m1","field":"pixels","value":[[160,100,0,0,255,255],[0,0,255,0,0,255]],"seconds":null}]}"#.into();
    h.step();
    scroll_click(&mut h, "返事を案にする");
    click(&mut h, "本編と並べる");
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
