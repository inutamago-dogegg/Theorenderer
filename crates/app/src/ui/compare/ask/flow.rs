use super::*;
use theo_assist::{Answer, Failure, Progress, Provider, Request};
struct Fake(std::sync::mpsc::Receiver<()>, bool);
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
            activity: "返事を作っています",
            elapsed: Duration::ZERO,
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
    a.words = "夕方の光に合わせて、少し淡くして".into();
    click(&mut h, "AIに頼む");
    let shots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/images/compare");
    fs::create_dir_all(&shots).unwrap();
    let capture = |h: &mut H, name: &str| {
        for (width, height, suffix) in [(860., 600., "-narrow"), (1280., 800., "")] {
            h.set_size(vec2(width, height));
            h.run_steps(8);
            assert!(doc(h).state.compare.ask.open);
            let name = format!("{name}{}", if hide_layer { "-two-edits" } else { "" });
            let file = shots.join(format!("{name}{suffix}.png"));
            let before = shots.join(format!("{name}{suffix}-before.png"));
            if file.exists() && !before.exists() {
                fs::copy(&file, before).unwrap();
            }
            let image = h.render().unwrap();
            image.save(file).unwrap();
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
    h.state_mut().doc.as_mut().unwrap().add_layer();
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
    capture(&mut h, "ask-reply");
    click(&mut h, "保存した返事");
    h.run_steps(12);
    capture(&mut h, "ask-history");
    click(&mut h, "保存した返事");
    let mut page = String::from(
        r#"<!doctype html><meta charset="utf-8"><title>AIに頼む間の絵</title>
<style>body{background:#292824;color:white;font:16px sans-serif}section{display:flex;gap:8px}figure{margin:0;flex:1;min-width:0}img{width:100%}</style>"#,
    );
    for (suffix, size) in [("", "1280×800"), ("-narrow", "860×600")] {
        for (step, label) in [
            ("ask", "頼む"),
            ("ask-wait", "待つ"),
            ("ask-reply", "返事を見る"),
        ] {
            page.push_str(&format!("<h2>{label}　{size}</h2><section>"));
            for (end, caption) in [("-before", "変更前"), ("", "変更後")] {
                page.push_str(&format!(
                    "<figure><figcaption>{caption}</figcaption><img src='{step}{suffix}{end}.png'></figure>"
                ));
            }
            page.push_str("</section>");
        }
    }
    if !hide_layer {
        fs::write(shots.join("ask-comparison.html"), page).unwrap();
    }
    click(&mut h, "本編と並べる");
    let extra = if hide_layer { "-two-edits" } else { "" };
    click(&mut h, "レイヤー1　不透明度　100% → 60%");
    wait(&mut h, |s| s.doc.as_ref().unwrap().state.compare.ready());
    for (width, height, suffix) in [(860., 600., "-narrow"), (1280., 800., "")] {
        h.set_size(vec2(width, height));
        h.run_steps(8);
        h.render()
            .unwrap()
            .save(shots.join(format!("ask-selected{extra}{suffix}.png")))
            .unwrap();
    }
    click(&mut h, "選んだ所を採る");
    let layer = doc(&h).editor.project().layer(p.layers()[0].uid()).unwrap();
    assert_eq!(layer.opacity, 153);
    assert!(layer.visible);
    if !hide_layer {
        for (width, height, suffix) in [(860., 600., "-narrow"), (1280., 800., "")] {
            h.set_size(vec2(width, height));
            h.run_steps(8);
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
    h.get_by_label(Failure::Missing.message());
    capture(&mut h, "ask-missing");
    scroll_click(&mut h, "普段の会話に渡す文をコピー");
    h.get_by_label("返事を貼り付ける");
    capture(&mut h, "ask-paste");
    click(&mut h, "依頼に戻る");
    scroll_click(&mut h, "今の絵を確認する");
    let start = Instant::now();
    while h
        .query_by_label("選んだ物の周りも含め、この絵を送る")
        .is_none()
    {
        assert!(start.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(10));
        h.step();
    }
    capture(&mut h, "ask-picture");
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
    scroll_click(&mut h, "動きの節目を並べる");
    let start = Instant::now();
    let label = "選んだ物の周りも含め、この絵を送る";
    while h.query_by_label(label).is_none() {
        assert!(start.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(10));
        h.step();
    }
    assert_eq!(doc(&h).editor.project().workspace.time, 0.4);
    click(&mut h, label);
    let shots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/images/compare");
    fs::create_dir_all(&shots).unwrap();
    for (w, height, suffix) in [(860., 600., "-narrow"), (1280., 800., "")] {
        h.set_size(vec2(w, height));
        h.run_steps(8);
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
        _: &mut dyn FnMut(Progress),
    ) -> Result<Answer, Failure> {
        Err(if self.0 {
            Failure::SignIn
        } else {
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
        scroll_click(&mut h, "Codex に頼む");
        let message = format!("{} 依頼文は残っています。", error.message());
        let start = Instant::now();
        // 同じ文が下部にも出るので、依頼画面の中で確認する。
        while !h
            .query_all_by_label("別の案を頼む")
            .any(|window| window.query_by_label(message.as_str()).is_some())
        {
            assert!(start.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(10));
            h.step();
        }
        assert_eq!(doc(&h).state.compare.ask.words, words);
    }
    scroll_click(&mut h, "普段の会話に渡す文をコピー");
    h.state_mut().doc.as_mut().unwrap().state.compare.ask.answer = "途中".into();
    h.run_steps(4);
    scroll_click(&mut h, "返事を案にする");
    h.get_by_label("返事を貼り付ける");
    h.state_mut().doc.as_mut().unwrap().state.compare.ask.answer =
        r#"{"edits":[{"op":"set","target":"m1","field":"opacity","value":153,"seconds":null}]}"#
            .into();
    h.run_steps(4);
    scroll_click(&mut h, "返事を案にする");
    h.get_by_label("本編と並べる");
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, 255);
}

#[test]
fn automatic_reply_can_be_undone() {
    let mut h = ready();
    let (tx, rx) = std::sync::mpsc::channel();
    let ask = &mut h.state_mut().doc.as_mut().unwrap().state.compare.ask;
    ask.words = "夕方の光に合わせて".into();
    ask.fake = Some(Box::new(Fake(rx, true)));
    click(&mut h, "AIに頼む");
    click(&mut h, "自動で本編に採る");
    click(&mut h, "Codex に頼む");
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
