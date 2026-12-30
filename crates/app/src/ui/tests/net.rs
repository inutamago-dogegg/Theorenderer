use super::references::picture_window;
use super::*;
use eframe::egui::Event as Input;
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use theo_core::{Kind, Value};
use theocore::assist::{self, Provider};

#[derive(Default)]
struct Asked(AtomicUsize, AtomicBool);
impl Provider for Asked {
    fn run(&self, _: &assist::Request, link: &assist::Link) -> Result<(), assist::Failure> {
        self.0.fetch_add(1, Ordering::SeqCst);
        while self.1.load(Ordering::SeqCst) && !link.cancelled() {
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }
}
/// 番地ごとに違う、架空の景色。
fn scenery(url: &str) -> Vec<u8> {
    let seed = url
        .bytes()
        .fold(7u32, |n, b| n.wrapping_mul(31) + u32::from(b));
    let (w, h) = [(640, 400), (420, 560), (560, 560)][seed as usize % 3];
    let ground = f64::from(h) * (0.55 + f64::from(seed % 7) / 30.);
    let tint = [
        (214, 120, 70),
        (70, 120, 190),
        (90, 150, 110),
        (150, 90, 160),
    ][seed as usize % 4];
    let picture = image::RgbaImage::from_fn(w, h, |x, y| {
        let line = ground + 24. * (f64::from(x) / 60. + f64::from(seed % 9)).sin();
        let light = f64::from(y) / f64::from(h);
        let k = if f64::from(y) > line {
            0.35
        } else {
            0.7 + light * 0.45
        };
        let c = |v: i32| (f64::from(v) * k + 30.).clamp(0., 255.) as u8;
        image::Rgba([c(tint.0), c(tint.1), c(tint.2), 255])
    });
    let mut out = std::io::Cursor::new(vec![]);
    picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}
fn state(h: &mut H) -> &mut crate::ui::references::State {
    &mut h.state_mut().doc.as_mut().unwrap().state.references
}
fn row(n: usize, medium: &str, title: &str, author: &str, site: &str) -> serde_json::Value {
    let id = std::process::id();
    json!({"url":format!("https://{site}.example/{id}/{n}"),"medium":medium,"title":title,
        "author":author,"site":site,"cover":format!("https://{site}.example/{id}/{n}.png"),
        "near":if n == 0 {"低い光が、手前の草だけに当たる"} else {""}})
}
fn window() -> (H, Arc<Asked>) {
    let mut h = picture_window(&super::compare::landscape());
    let asked = Arc::new(Asked::default());
    let provider = asked.clone();
    state(&mut h).pose_net(
        provider,
        Arc::new(|url, _, _| Some(("png".into(), scenery(url)))),
    );
    (h, asked)
}
fn found(h: &mut H) {
    let rows = rows();
    state(h).pose_found(&rows, &[rows[4].clone(), rows[6].clone()]);
    settle(h);
}
fn settle(h: &mut H) {
    h.run_steps(4);
    wait(h, |a| a.doc.as_ref().unwrap().state.references.net_idle());
}
fn rows() -> [serde_json::Value; 7] {
    [
        row(0, "picture", "架空の丘の夕方", "霧野しずく", "kiri-gallery"),
        row(
            1,
            "video",
            "架空の峠を歩く四分間",
            "仮の映像室",
            "tohge-video",
        ),
        row(
            2,
            "picture",
            "とても長い題を付けた、存在しない湖のほとりの習作 その一",
            "",
            "kiri-gallery",
        ),
        row(3, "page", "架空の光の描き方", "仮の工房", "kobo"),
        row(4, "picture", "架空の灯台", "霧野しずく", "kiri-gallery"),
        row(5, "comic", "架空の旅の記録", "雨宮うつろ", "manga-dana"),
        row(6, "picture", "架空の雪原", "雨宮うつろ", "kiri-gallery"),
    ]
}
fn count(h: &H) -> usize {
    doc(h).editor.project().items(Kind::Reference).count()
}
fn shot(h: &mut H, name: &str) {
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/net");
    fs::create_dir_all(&out).unwrap();
    h.hover_at(pos2(2., 2.));
    h.run_steps(6);
    wait(h, |a| a.doc.as_ref().unwrap().state.references.net_idle());
    drain(h);
    h.render()
        .unwrap()
        .save(out.join(format!("{name}.png")))
        .unwrap();
}
fn type_words(h: &mut H, words: &str) {
    h.get_by_label("資料を探す").focus();
    h.run_steps(3);
    ctrl(h, Key::A);
    h.event(Input::Text(words.into()));
    h.run_steps(4);
}

#[test]
fn a_found_picture_is_only_looked_at_until_it_is_put_into_the_work() {
    let (mut h, asked) = window();
    assert!(h.query_by_label("ネットで探す").is_none());
    type_words(&mut h, "夕方の丘");
    h.get_by_label("ネットで探す");
    // 打っただけでは、外へ出さない。
    assert_eq!(asked.0.load(Ordering::SeqCst), 0);
    key(&mut h, Key::Enter);
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.net_idle()
    });
    assert!(asked.0.load(Ordering::SeqCst) > 0);
    found(&mut h);
    let before = doc(&h).editor.project().clone();
    shot(&mut h, "wide-list");
    click(&mut h, "架空の丘の夕方");
    h.get_by_label("低い光が、手前の草だけに当たる");
    shot(&mut h, "wide-picture");
    assert_eq!(doc(&h).editor.project(), &before);

    // 残すと、棚に入り、開いている作品からも指す。見ている所は変わらない。
    let old = count(&h);
    click(&mut h, "資料に残す");
    wait(&mut h, |a| {
        let p = a.doc.as_ref().unwrap().editor.project();
        p.items(Kind::Reference).count() == old + 1
    });
    h.run_steps(4);
    h.get_by_label("資料にあります");
    h.get_by_label("低い光が、手前の草だけに当たる");
    let kept = storage::clips::open_shelf().unwrap().list().unwrap().items;
    let kept = kept
        .iter()
        .filter(|i| i.title.as_deref() == Some("架空の丘の夕方"));
    assert_eq!(kept.count(), 1);

    // 一枚の絵と、元のページと作者の両方が残る。
    let made = |h: &H, name: &str| {
        let p = doc(h).editor.project();
        let name = Value::Text(name.into());
        let mut items = p.items(Kind::Reference);
        items
            .find(|i| i.values.get("name") == Some(&name))
            .unwrap()
            .clone()
    };
    let picture = made(&h, "架空の丘の夕方");
    assert!(picture.link("asset").is_some());
    assert_eq!(picture.values["author"], Value::Text("霧野しずく".into()));
    let Value::Text(source) = &picture.values["source"] else {
        panic!()
    };
    assert!(source.starts_with("https://kiri-gallery.example/"));

    // 動画は中身を写さず、ページを指す資料として入る。
    click(&mut h, "‹ 見つかった物");
    click(&mut h, "架空の峠を歩く四分間");
    shot(&mut h, "wide-video");
    click(&mut h, "資料に残す");
    wait(&mut h, |a| {
        let p = a.doc.as_ref().unwrap().editor.project();
        p.items(Kind::Reference).count() == old + 2
    });
    let video = made(&h, "架空の峠を歩く四分間");
    // 残した物は手元の側に一度だけ出て、「ネット」の並びからは外れる。
    let start = Instant::now();
    while h.query_all_by_label("架空の峠を歩く四分間").count() != 2 {
        // 並びの一行と、右側の題。
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(20));
        h.step();
    }
    assert_eq!(h.query_all_by_label("架空の丘の夕方").count(), 1);
    assert_eq!(video.values["type"], Value::Choice("web".into()));
    assert!(video.link("asset").is_none());
    shot(&mut h, "wide-taken-video");
    ctrl(&mut h, Key::S);
    idle(&mut h);
    assert!(doc(&h).error.is_empty(), "{}", doc(&h).error);
    let again = storage::open(&doc(&h).path).unwrap();
    let names: Vec<_> = again
        .items(Kind::Reference)
        .map(|i| i.values["name"].clone())
        .collect();
    for name in ["架空の丘の夕方", "架空の峠を歩く四分間"] {
        assert!(names.contains(&Value::Text(name.into())), "{names:?}");
    }
    ctrl(&mut h, Key::Z);
    assert_eq!(count(&h), old + 1);
}

#[test]
fn links_kept_elsewhere_are_found_by_their_author_and_open_as_pages() {
    use theocore::references::{Body, Medium, Reference, keep};
    let (mut h, _) = window();
    let shelf = storage::clips::open_shelf().unwrap();
    let text = |s: &str| Some(s.to_owned());
    let r = Reference {
        url: text("https://tohge-video.example/kept"),
        medium: Some(Medium::Video),
        title: text("架空の港の朝"),
        author: text("灰原みなも"),
        site: text("tohge-video"),
        cover: text("https://tohge-video.example/kept.png"),
        memo: text("水面の反射が細かい"),
        ..Default::default()
    };
    keep(&shelf, &r, Body::Link).unwrap();
    state(&mut h).read_shelf();
    for words in ["灰原", "水面"] {
        type_words(&mut h, words);
        let start = Instant::now();
        while h.query_by_label("架空の港の朝").is_none() {
            assert!(start.elapsed() < Duration::from_secs(20), "{words}");
            std::thread::sleep(Duration::from_millis(20));
            h.step();
        }
    }
    let old = count(&h);
    click(&mut h, "架空の港の朝");
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.reading_ready()
    });
    h.get_by_label("水面の反射が細かい");
    h.get_by_label("ページを開く");
    shot(&mut h, "kept-link");
    click(&mut h, "この作品でも使う");
    wait(&mut h, |a| {
        let p = a.doc.as_ref().unwrap().editor.project();
        p.items(Kind::Reference).count() == old + 1
    });
}

#[test]
fn results_beside_the_canvas_and_in_a_narrow_window() {
    let (mut h, asked) = window();
    key(&mut h, Key::Num2);
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .show_pane(crate::ui::references::tab());
    h.run_steps(6);
    type_words(&mut h, "夕方の丘");
    shot(&mut h, "side-typed");
    asked.1.store(true, Ordering::SeqCst);
    click(&mut h, "ネットで探す");
    h.get_by_label("やめる");
    drain(&h);
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/net");
    h.render()
        .unwrap()
        .save(out.join("side-searching.png"))
        .unwrap();
    asked.1.store(false, Ordering::SeqCst);
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.net_idle()
    });
    found(&mut h);
    shot(&mut h, "side-list");
    // 送りも選びもしていなければ、合う物を先に出す。
    assert_eq!(
        state(&mut h).net_titles()[..2],
        ["架空の灯台", "架空の雪原"]
    );
    scroll_click(&mut h, "架空の灯台");
    // 見始めた後に選び終わった物は、押すまで上げない。
    let titles = state(&mut h).net_titles();
    state(&mut h).pose_found(&[], &rows()[5..6]);
    h.run_steps(4);
    assert_eq!(state(&mut h).net_titles(), titles);
    shot(&mut h, "side-late");
    click(&mut h, "合う物1件を上へ");
    assert_eq!(state(&mut h).net_titles()[2], "架空の旅の記録");
    // 絵を見ても、描いている画面から離れない。
    assert_eq!(doc(&h).screen_id(), "canvas");
    shot(&mut h, "side-picture");
    // 絞り込みと見比べの間は、ネットの物を混ぜない。
    type_words(&mut h, "非表示");
    assert!(
        h.query_by_label("架空の灯台")
            .is_none_or(|n| n.rect().height() < 40.)
    );
    type_words(&mut h, "夕方の丘");
    click(&mut h, "資料一覧");
    h.set_size(vec2(620., 800.));
    h.run_steps(8);
    if h.query_by_label("資料を探す").is_none() {
        click(&mut h, "資料と記録を探す");
        h.run_steps(15);
    }
    shot(&mut h, "narrow");
}

#[test]
fn a_reference_already_on_the_shelf_is_listed_once() {
    use theocore::references::{Body, Medium, Reference, keep};
    let (mut h, _) = window();
    key(&mut h, Key::Num2);
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .show_pane(crate::ui::references::tab());
    h.run_steps(4);
    let old = &rows()[0];
    let text = |k: &str| old[k].as_str().map(str::to_owned);
    let r = Reference {
        url: text("url"),
        medium: Some(Medium::Picture),
        title: text("title"),
        author: text("author"),
        site: text("site"),
        cover: text("cover"),
        ..Default::default()
    };
    let bytes = scenery(old["cover"].as_str().unwrap());
    let body = Body::Bytes {
        ext: "png",
        bytes: &bytes,
    };
    keep(&storage::clips::open_shelf().unwrap(), &r, body).unwrap();
    state(&mut h).read_shelf();
    type_words(&mut h, "夕方の丘");
    let start = Instant::now();
    while h.query_by_label("架空の丘の夕方").is_none() {
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(20));
        h.step();
    }
    click(&mut h, "ネットで探す");
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.net_idle()
    });
    found(&mut h);
    shot(&mut h, "side-kept");
    assert_eq!(h.query_all_by_label("架空の丘の夕方").count(), 1);
    // 広く並べた方では、絵の位置を動かさず、持っている物だと分かるようにする。
    key(&mut h, Key::Num2);
    h.run_steps(4);
    assert_eq!(h.query_all_by_label("架空の丘の夕方").count(), 2);
    shot(&mut h, "wide-kept");
}

#[test]
fn a_past_search_opens_again_without_asking() {
    let (mut h, asked) = window();
    let words = format!("前に探した丘{}", std::process::id());
    type_words(&mut h, &words);
    key(&mut h, Key::Enter);
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.net_idle()
    });
    found(&mut h);
    let titles = state(&mut h).net_titles();
    assert_eq!(titles.len(), 7);
    // 閉じる時にも書く。
    state(&mut h).pose_unsaved();
    drop(h);
    let times = asked.0.load(Ordering::SeqCst);
    let (mut h, again) = window();
    click(&mut h, "前に探した言葉");
    h.run_steps(4);
    shot(&mut h, "past");
    click(&mut h, &words);
    h.run_steps(4);
    assert_eq!(state(&mut h).net_titles(), titles);
    assert_eq!(
        asked.0.load(Ordering::SeqCst) + again.0.load(Ordering::SeqCst),
        times
    );
}

#[test]
fn deciding_japanese_words_does_not_search() {
    use eframe::egui::ImeEvent;
    let (mut h, asked) = window();
    let preedit = |text: &str| {
        Input::Ime(ImeEvent::Preedit {
            text: text.into(),
            active_range_chars: None,
        })
    };
    h.get_by_label("資料を探す").focus();
    h.run_steps(3);
    // 変換を決めた Enter が、文字と同じ時にも先にも届きうる。
    for early in [false, true] {
        h.event(preedit("ゆうがた"));
        h.run_steps(3);
        if early {
            key(&mut h, Key::Enter);
        }
        h.event(preedit(""));
        h.event(Input::Ime(ImeEvent::Commit("夕方".into())));
        if !early {
            h.key_press(Key::Enter);
        }
        h.run_steps(6);
        assert_eq!(asked.0.load(Ordering::SeqCst), 0, "{early}");
        assert!(h.get_by_label("資料を探す").is_focused());
    }
    h.get_by_label("ネットで探す");
    key(&mut h, Key::Enter);
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.net_idle()
    });
    assert!(asked.0.load(Ordering::SeqCst) > 0);
}
