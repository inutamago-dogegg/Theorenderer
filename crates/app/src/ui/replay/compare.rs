use super::*;

pub(super) fn steps(steps: &mut Vec<Step>) {
    new_work(steps);
    steps.extend([
        Stroke(0),
        Check("線を描く", |d| ready(d) && ink(d, 0)),
        Click("AIに頼む"),
        Check("依頼欄", |d| d.state.compare.ask.open),
        Click("依頼文"),
        Text("線を薄くして"),
        Check("依頼を入力", |d| {
            d.state.compare.ask.words == "線を薄くして"
        }),
        Click("Codex に頼む"),
        Check("本編を残す", |d| {
            let p = d.editor.project();
            p.items(theo_core::Kind::Variant).count() == 1 && p.layers()[0].opacity == 255
        }),
        Click("本編と並べる"),
        Check("左右で比較", |d| {
            d.state.screen == Some("compare")
                && !d.state.compare.ask.open
                && d.state.compare.ready()
        }),
        Shot("start"),
        Click("この案を全部採る"),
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
        _: &mut dyn FnMut(theo_assist::Progress),
    ) -> Result<theo_assist::Answer, theo_assist::Failure> {
        assert!(request.prompt().contains("線を薄くして"));
        let answer = theo_assist::Answer {
            thread: None,
            text: r#"{"edits":[{"op":"set","target":"m1","field":"opacity","value":153,"seconds":null}]}"#.into(),
        };
        fs::write(archive, serde_json::to_vec(&answer).unwrap())?;
        Ok(answer)
    }
}
