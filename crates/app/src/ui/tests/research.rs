use super::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use theo_core::{Kind, Value};
use theocore::assist::{self, Event, State};

// 依頼欄だけを描画時の切り抜き範囲で特定。絵や背後の設定の文は混ぜない。
fn record_words(h: &H, dir: &std::path::Path, stage: &str) {
    let shapes = &h.output().shapes;
    let clip = shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == "Codex でWeb検索" => Some(s.clip_rect),
            _ => None,
        })
        .expect("検索の欄");
    let words = shapes
        .iter()
        .filter_map(|s| match &s.shape {
            Shape::Text(t) if s.clip_rect == clip => Some(t.galley.text()),
            _ => None,
        })
        .collect::<Vec<_>>();
    fs::write(dir.join(format!("{stage}.txt")), words.join("\n")).unwrap();
    let table = include_str!("../../../../../docs/Screen-Words.md");
    for word in words {
        if [
            "細い光",
            "細い光の間隔",
            "架空の縞屋根",
            "架空の紙の橋",
            "架空の灯り",
            "仮の工房",
            "隙間を細くして遠くを暗くする",
            "橋脚の間を詰める",
            "影を重ねる",
        ]
        .contains(&word)
        {
            continue;
        }
        assert!(
            table.contains(word.trim_end_matches("　studio.example")),
            "文の表にない表示 {word}"
        );
    }
}

#[derive(Default)]
struct Reply {
    calls: AtomicUsize,
    finish: AtomicBool,
}
impl assist::Provider for Reply {
    fn run(&self, r: &assist::Request, link: &assist::Link) -> Result<(), assist::Failure> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        assert!(r.research && r.images.is_empty());
        assert_eq!(r.conversation, assist::Conversation::Once);
        assert_eq!(r.prompt, "細い光の間隔");
        link.send(Event::State(State::Opening(
            "https://studio.example/arch".into(),
        )));
        while !self.finish.load(Ordering::Acquire) && !link.cancelled() {
            std::thread::park_timeout(Duration::from_millis(10));
        }
        link.send(Event::Reply(serde_json::json!({"examples":[
            {"title":"架空の縞屋根","author":"仮の工房","why":"隙間を細くして遠くを暗くする","url":"https://studio.example/arch","official":true},
            {"title":"架空の紙の橋","author":"仮の工房","why":"橋脚の間を詰める","url":"https://studio.example/paper","official":true},
            {"title":"架空の灯り","author":"仮の工房","why":"影を重ねる","url":"http://studio.example/light","official":true}
        ]}).to_string()));
        Ok(())
    }
}

#[test]
fn only_the_chosen_example_joins_the_shelf_while_drawing_and_exporting() {
    let root = root();
    let dir = root.join("projects/作品1");
    let shots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/research");
    fs::create_dir_all(&shots).unwrap();
    let state = p0::screen_state();
    let mut h = Harness::builder()
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            state.clone(),
        ))
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(root.join("config"), root.join("projects"), Some(state)),
        );
    click(&mut h, "新しい作品");
    wait(&mut h, |s| s.form.pending.is_none());
    h.state_mut().width = 160;
    h.state_mut().height = 100;
    key(&mut h, Key::Enter);
    wait(&mut h, |s| s.doc.is_some());
    assert_eq!(doc(&h).path, dir);
    assert!(doc(&h).editor.project().white);
    let fake = Arc::new(Reply::default());
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .state
        .compare
        .ask
        .research
        .fake = Some(fake.clone());
    key(&mut h, Key::Num2);
    key(&mut h, Key::Escape);
    click(&mut h, "AIに頼む");
    h.event(eframe::egui::Event::Text("細い光".into()));
    h.step();
    click(&mut h, "別分野の例を探す");
    record_words(&h, &shots, "query");
    ctrl(&mut h, Key::A);
    h.event(eframe::egui::Event::Text("細い光の間隔".into()));
    h.step();
    assert_eq!(fake.calls.load(Ordering::SeqCst), 0);
    click(&mut h, "Codex でWeb検索");
    wait(&mut h, |_| fake.calls.load(Ordering::SeqCst) == 1);
    click(&mut h, "「別分野の例を探す」を閉じる");
    key(&mut h, Key::B);
    let revision = doc(&h).revision;
    stroke(&mut h);
    assert!(doc(&h).revision > revision);
    let before = doc(&h).editor.project().clone();
    click(&mut h, "依頼を見る");
    fake.finish.store(true, Ordering::Release);
    wait(&mut h, |s| {
        !s.doc.as_ref().unwrap().state.compare.ask.research.busy()
    });
    assert_eq!(doc(&h).editor.project().items(Kind::Reference).count(), 0);
    record_words(&h, &shots, "results");
    assert_eq!(h.query_all_by_label("架空の灯り").count(), 0);
    h.get_by_label("公式ページ　架空の縞屋根");
    assert_eq!(h.query_all_by_label("棚に入れる").count(), 2);
    for (w, height) in [(1280., 800.), (860., 600.)] {
        h.set_size(vec2(w, height));
        h.hover_at(pos2(4., 4.));
        h.run_steps(3);
        let bounds = Rect::from_min_size(Pos2::ZERO, vec2(w, height));
        settle(&mut h, "Codex でWeb検索", bounds, |h| {
            h.get_by_label("Codex でWeb検索").rect()
        });
        // www. へ転送された候補の絵から、どちらの幅でも出所を開ける。
        assert!(bounds.contains_rect(h.get_by_label("公式ページ　架空の縞屋根").rect()));
        assert_eq!(h.query_all_by_label("公式ページ　架空の紙の橋").count(), 0);
        assert!(bounds.contains_rect(h.query_all_by_label("棚に入れる").next().unwrap().rect()));
        drain(&h);
        h.render()
            .unwrap()
            .save(shots.join(format!("examples-{w}.png")))
            .unwrap();
    }
    h.set_size(vec2(1280., 800.));
    h.run_steps(6);
    h.query_all_by_label("棚に入れる").next().unwrap().click();
    h.step();
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .unwrap()
            .editor
            .project()
            .items(Kind::Reference)
            .count()
            == 1
    });
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().items(Kind::Reference).count(), 0);
    h.query_all_by_label("棚に入れる").next().unwrap().click();
    h.step();
    click(&mut h, "「別分野の例を探す」を閉じる");
    ctrl(&mut h, Key::S);
    idle(&mut h);
    let saved = storage::open(&dir).unwrap();
    let mut refs = saved.items(Kind::Reference);
    let item = refs.next().unwrap();
    assert!(refs.next().is_none());
    assert_eq!(item.values["name"], Value::Text("架空の縞屋根".into()));
    assert_eq!(
        item.values["source"],
        Value::Text("https://studio.example/arch".into())
    );
    assert_eq!(
        item.values["insight"],
        Value::Text("隙間を細くして遠くを暗くする".into())
    );
    let clip = storage::clips::clip_id(&saved, item).unwrap();
    let (shelf_image, _) = storage::clips::preview_source(&clip).unwrap();
    let file = saved.asset_file(item.link("asset").unwrap()).unwrap();
    let img = image::open(file.path()).unwrap().into_rgba8();
    assert_eq!(image::open(shelf_image).unwrap().into_rgba8(), img);
    assert_ne!(
        img.get_pixel(0, 0),
        img.get_pixel(img.width() / 2, img.height() / 2)
    );
    click(&mut h, "‹ 作品一覧");
    wait(&mut h, |s| {
        s.doc.is_none() && s.recent.iter().any(|r| r.preview.is_some())
    });
    click(&mut h, "『作品1』を開く");
    wait(&mut h, |s| s.doc.is_some());
    click(&mut h, "AIに頼む");
    click(&mut h, "別分野の例を探す");
    record_words(&h, &shots, "reopened");
    h.get_by_label("棚にあります");
    assert_eq!(h.query_all_by_label("公式ページ　架空の縞屋根").count(), 0);
    h.get_by_label("架空の紙の橋");
    assert_eq!(fake.calls.load(Ordering::SeqCst), 1);
    click(&mut h, "「別分野の例を探す」を閉じる");
    click(&mut h, "書き出す");
    click(&mut h, "書き出す");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().export.label() == "書き出し完了"
    });
    let image = image::open(exported_still(&dir)).unwrap().into_rgba8();
    let expected = render::Renderer::new()
        .unwrap()
        .frame_at(
            &before,
            before.selected_stage(),
            before.workspace.time.into(),
        )
        .unwrap();
    assert!(image.into_raw() == expected);
}
