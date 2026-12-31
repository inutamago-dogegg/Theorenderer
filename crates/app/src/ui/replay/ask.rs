//! 本物のCodexに、描いた線の囲み、線の直し、球の動きを一度ずつ頼む。
use super::*;
use theo_core::{Kind, Value};

const LINE: &str = "この線を、うっすら見えるくらいまで薄くして";
const BALL: &str = "この球を、上から床に落として、二回弾んで止まるように動かして";

const RING: &str = "紺色の太い線の輪郭";

/// 頼んだ囲みと、描いた線がどれだけ重なるか。1で完全に一致する。
fn overlap(d: &Doc) -> Option<f64> {
    let p = d.editor.project();
    let area = d.editor.selection.as_ref()?;
    let (w, h) = p.size();
    let (mut both, mut either) = (0u32, 0u32);
    for y in 0..h {
        for x in 0..w {
            let a = area.at(x, y) > 127;
            let b = p.layers()[0].pixel(x, y)[3] > 127;
            both += u32::from(a && b);
            either += u32::from(a || b);
        }
    }
    Some(f64::from(both) / f64::from(either.max(1)))
}

fn keys(d: &Doc) -> usize {
    d.selection()
        .first()
        .map_or(0, |id| d.editor.project().keys(&id.at("position.y")).len())
}

fn record(name: &str, value: impl std::fmt::Display) {
    use std::io::Write;
    let path = PathBuf::from(env::var_os("THEORENDERER_REPLAY").unwrap()).join("ask.txt");
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    writeln!(file, "{name} {value}").unwrap();
}

/// 返事を待つ。案にならずに終わった時は、画面に出た理由で止める。
fn answered(d: &Doc) -> bool {
    static SENT: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    let mut sent = SENT.lock().unwrap();
    let (waiting, message) = d.state.compare.ask.replay_state();
    if waiting {
        sent.get_or_insert_with(Instant::now);
        return false;
    }
    let Some(start) = *sent else { return false };
    if d.editor.project().items(Kind::Variant).count() == 0 {
        assert!(message.is_empty(), "案になりませんでした {message}");
        return false;
    }
    record("返事までのミリ秒", start.elapsed().as_millis());
    if !message.is_empty() {
        record("画面の文", message);
    }
    *sent = None;
    true
}

/// 案か手順になるまで待つ。前に作った案は数えず、画面に出た文を記録する。
pub(super) fn replied(d: &Doc) -> bool {
    static SENT: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    let mut sent = SENT.lock().unwrap();
    let (waiting, message) = d.state.compare.ask.replay_state();
    if waiting {
        sent.get_or_insert_with(Instant::now);
        return false;
    }
    let Some(start) = *sent else { return false };
    record("返事までのミリ秒", start.elapsed().as_millis());
    record("画面の文", message);
    *sent = None;
    true
}

pub(super) fn steps(steps: &mut Vec<Step>) {
    new_work(steps);
    steps.extend([
        AskSize(1280, 800),
        Press(Key::B),
        Click("hex"),
        Press(Key::A),
        Text("183C78"),
        Press(Key::Enter),
        Color("183C78"),
        Stroke(0),
        Check("線を描く", |d| ready(d) && ink(d, 0)),
        Press(Key::Q),
        Click("AIに囲んでもらう"),
        Click("依頼文"),
        Text(RING),
        Check("囲む物を入力", |d| {
            d.state.compare.ask.confirmed_picture() == Some(true)
        }),
        Click("Codex に頼む"),
        Check("囲みの候補", |d| {
            let (waiting, message) = d.state.compare.ask.replay_state();
            assert!(message.is_empty(), "囲めませんでした {message}");
            !waiting && d.state.compare.ask.contours_ready()
        }),
        Shot("contour"),
        Click("この囲みを使う"),
        Check("囲みを確定", |d| {
            let Some(n) = overlap(d) else { return false };
            record("線と囲みの重なり", n);
            true
        }),
        Press(Key::Z),
        Check("囲みを戻す", |d| d.editor.selection.is_none()),
        Press(Key::B),
    ]);
    request(steps, LINE);
    steps.extend([
        Shot("line"),
        Click("すべて採用"),
        Check("線が薄くなる", |d| {
            let l = &d.editor.project().layers()[0];
            if l.opacity == 255 && l.values.get("opacity") == Some(&Value::Number(255.)) {
                return false;
            }
            record("線の不透明度", l.opacity);
            true
        }),
        Click("作品に戻る"),
        Click("追加"),
        Click("球"),
        Check("球を選択", |d| {
            ready(d) && d.selection().first().is_some_and(|id| id.0 == Kind::Object)
        }),
    ]);
    request(steps, BALL);
    steps.extend([
        Shot("ball"),
        Click("すべて採用"),
        Check("球が動く", |d| {
            let n = keys(d);
            if n < 4 {
                return false;
            }
            record("球の高さのキー", n);
            true
        }),
        Click("作品に戻る"),
        // 資料の一枚から作り方を聞き、試せる手順で案を作る。
        Press(Key::Num2),
        Bring("夕方の空.png"),
        Check("資料の絵", |d| d.state.references.picture_ready()),
        Tap("AIに頼む"),
        Tap("今の資料の絵を添える"),
        Check("資料の絵を添える", |d| {
            d.state.compare.ask.confirmed_picture() == Some(true)
        }),
        Tap("作り方を手順ごとに聞く"),
        Shot("steps-ask"),
        Tap("Codex に頼む"),
        Check("作り方の返事", |d| {
            let (waiting, message) = d.state.compare.ask.replay_state();
            assert!(
                waiting || message.is_empty(),
                "手順になりませんでした {message}"
            );
            d.state.compare.ask.steps_ready()
        }),
        Shot("steps"),
        Tap("この手順で案を作る"),
        Check("手順の案", |d| {
            d.editor.project().items(Kind::Variant).count() > 0
        }),
        Tap("現在の作品と並べる"),
        Check("手順の案を並べる", |d| {
            d.state.screen == Some("compare") && (d.state.playing || d.state.compare.ready())
        }),
        Shot("steps-pair"),
        Tap("すべて採用"),
        Click("作品に戻る"),
        Press(Key::S),
        Check("保存", |d| ready(d) && !d.dirty),
        Shot("done"),
        Close,
    ]);
}

fn request(steps: &mut Vec<Step>, words: &'static str) {
    steps.extend([
        Click("AIに頼む"),
        Check("依頼欄", |d| d.state.compare.ask.open),
    ]);
    if words == BALL {
        steps.push(Click("次の案を頼む"));
    }
    steps.extend([
        Click("依頼文"),
        Text(words),
        Check("依頼を入力", |d| {
            [LINE, BALL].contains(&d.state.compare.ask.words.as_str())
        }),
        Click("Codex に頼む"),
        Check("返事", answered),
        Click("現在の作品と並べる"),
        Check("左右で比較", |d| {
            // 動きの案は、開くとそのまま再生される。
            d.state.screen == Some("compare")
                && if d.state.playing {
                    d.state.compare.showing() && d.editor.project().workspace.time > 0.8
                } else {
                    d.state.compare.ready()
                }
        }),
    ]);
}

/// ネットの資料が届き終わるまで待ち、数だけを記録する。何が届いたかは書かない。
pub(super) fn found(d: &Doc) -> bool {
    static SENT: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    let mut sent = SENT.lock().unwrap();
    let start = *sent.get_or_insert_with(Instant::now);
    let Some(report) = d.state.references.net_report() else {
        return false;
    };
    record("届き終わるまでのミリ秒", start.elapsed().as_millis());
    record("ネットの資料", report);
    *sent = None;
    true
}
