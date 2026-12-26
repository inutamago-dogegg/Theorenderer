use super::*;
use theo_assist::{Answer, Failure, Progress, Provider, Request};
struct Fake(std::sync::mpsc::Receiver<()>);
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
        let answer=Answer{thread:None,text:r#"{"edits":[{"op":"set","target":"m1","field":"opacity","value":153,"seconds":null},{"op":"set","target":"m1","field":"visible","value":false,"seconds":null}]}"#.into()};
        fs::write(path, serde_json::to_vec(&answer).unwrap())?;
        Ok(answer)
    }
}
#[test]
fn ask_for_another_picture() {
    let path = root();
    let dir = path.join("夕暮れの岬");
    let p = super::compare::landscape();
    storage::Writer::new(dir.clone())
        .submit(&p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
        egui_kittest::wgpu::create_render_state(setup(), egui_wgpu::RendererOptions::PREDICTABLE),
    );
    let mut h = Harness::builder()
        .renderer(gpu)
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(path.join("config"), path.join("projects"), None),
        );
    h.state_mut().open(dir.clone());
    h.run_steps(6);
    let (tx, rx) = std::sync::mpsc::channel();
    let a = &mut h.state_mut().doc.as_mut().unwrap().state.compare.ask;
    a.fake = Some(Box::new(Fake(rx)));
    a.words = "夕方の光に合わせて、少し淡くして".into();
    click(&mut h, "AIに頼む");
    let shots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/images/compare");
    fs::create_dir_all(&shots).unwrap();
    let capture = |h: &mut H, name: &str| {
        for (width, height, suffix) in [(860., 600., "-narrow"), (1280., 800., "")] {
            h.set_size(vec2(width, height));
            h.run_steps(8);
            assert!(doc(h).state.compare.ask.open);
            h.render()
                .unwrap()
                .save(shots.join(format!("{name}{suffix}.png")))
                .unwrap();
        }
    };
    capture(&mut h, "ask");
    click(&mut h, "Codex に頼む");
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
    capture(&mut h, "ask-reply");
    click(&mut h, "本編と並べる");
    click(&mut h, "レイヤー1　不透明度　100% → 60%");
    click(&mut h, "選んだ所を採る");
    let layer = doc(&h).editor.project().layer(p.layers()[0].uid()).unwrap();
    assert_eq!(layer.opacity, 153);
    assert!(layer.visible);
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
    ctrl(&mut h, Key::S);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    h.state_mut().open(dir);
    h.run_steps(6);
    assert!(doc(&h).state.compare.ask.answer.contains("opacity"));
    click(&mut h, "AIに頼む");
    h.state_mut().doc.as_mut().unwrap().state.compare.ask.words = "夕方の光を残して".into();
    h.run_steps(4);
    click(&mut h, "Codex に頼む");
    h.get_by_label(Failure::Missing.message());
    capture(&mut h, "ask-missing");
    click(&mut h, "普段の会話に渡す文をコピー");
    h.get_by_label("返事を貼り付ける");
    capture(&mut h, "ask-paste");
    click(&mut h, "依頼に戻る");
    click(&mut h, "今の絵を確認する");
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
