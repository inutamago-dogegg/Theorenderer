use super::*;

pub(super) fn steps(steps: &mut Vec<Step>) {
    new_work(steps);
    steps.extend([
        AskSize(1280, 800),
        // 返事の縮小図で、薄くなった青い線と白地を見分ける。
        Press(Key::B),
        Click("hex"),
        Press(Key::A),
        Text("183C78"),
        Press(Key::Enter),
        Color("183C78"),
        Stroke(0),
        Check("線を描く", |d| ready(d) && ink(d, 0)),
        Shot("ask-before"),
        Click("AIに頼む"),
        Check("依頼欄", |d| d.state.compare.ask.open),
        Click("依頼文"),
        Text("線を薄くして"),
        Check("依頼を入力", |d| {
            d.state.compare.ask.words == "線を薄くして"
        }),
        Shot("ask"),
        AskSize(960, 600),
        Shot("ask-narrow"),
        AskSize(1280, 800),
        Click("Codex に頼む"),
        Check("返事の途中", |d| {
            d.state.compare.ask.answer == "線の濃さを調整中"
        }),
        Shot("ask-wait"),
        AskSize(960, 600),
        Shot("ask-wait-narrow"),
        Check("現在の作品を残す", |d| {
            let p = d.editor.project();
            p.items(theo_core::Kind::Variant).count() == 1
                && p.layers()[0].opacity == 255
                && d.state.compare.ask.history_thumbnail_ready()
        }),
        Shot("ask-reply-narrow"),
        AskSize(1280, 800),
        Shot("ask-reply"),
        Click("現在の作品と並べる"),
        Check("左右で比較", |d| {
            d.state.screen == Some("compare")
                && !d.state.compare.ask.open
                && d.state.compare.ready()
        }),
        Shot("start"),
        AskSize(960, 600),
        Shot("ask-pair-narrow"),
        AskSize(1280, 800),
        Click("すべて採用"),
        Check("採用", |d| d.editor.project().layers()[0].opacity == 153),
        Press(Key::Z),
        Check("一度で戻す", |d| {
            ready(d) && d.editor.project().layers()[0].opacity == 255
        }),
        Close,
    ]);
}

#[cfg(not(test))]
pub(in crate::ui) struct Reply;

#[cfg(not(test))]
impl theo_assist::Provider for Reply {
    fn run(
        &self,
        request: &theo_assist::Request,
        archive: &std::path::Path,
        _: &std::sync::atomic::AtomicBool,
        notify: &mut dyn FnMut(theo_assist::Progress),
    ) -> Result<theo_assist::Answer, theo_assist::Failure> {
        // 台本の通り道だけを確かめる時は、用意した返事を順に返す。
        if let Some(dir) = env::var_os("REPLAY_ANSWERS").map(PathBuf::from) {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            fs::write(dir.join(format!("{n}.txt")), request.prompt())?;
            std::thread::sleep(Duration::from_millis(300));
            let answer = theo_assist::Answer {
                thread: Some("replay".into()),
                text: fs::read_to_string(dir.join(format!("{n}.json")))?,
            };
            fs::write(archive, serde_json::to_vec(&answer).unwrap())?;
            return Ok(answer);
        }
        assert!(request.prompt().contains("線を薄くして"));
        notify(theo_assist::Progress {
            activity: "返事を書いています",
            elapsed: Duration::ZERO,
            part: None,
            received: Some("線の濃さを調整中".into()),
        });
        let root = PathBuf::from(env::var_os("THEORENDERER_REPLAY").unwrap());
        let start = Instant::now();
        while !root.join("compare-ask-wait-narrow.png").exists() {
            assert!(start.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(20));
        }
        let answer = theo_assist::Answer {
            thread: None,
            text: r#"{"edits":[{"op":"set","target":"m1","field":"opacity","value":153,"seconds":null}]}"#.into(),
        };
        fs::write(archive, serde_json::to_vec(&answer).unwrap())?;
        Ok(answer)
    }
}
