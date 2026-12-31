//! 白紙から短い動く作品を一つ描き、動画に書き出す。操作は tests/piece.txt に並べる。
use super::*;

pub(super) fn steps(steps: &mut Vec<Step>) {
    new_work(steps);
    let text = env::var("REPLAY_STEPS").map_or_else(
        |_| include_str!("../../../../../tests/piece.txt").to_owned(),
        |file| fs::read_to_string(file).unwrap(),
    );
    read(steps, String::leak(text));
    steps.push(Close);
}
/// 台本は終わりまで使うので、言葉を片付けない。
pub(super) fn read(steps: &mut Vec<Step>, text: &'static str) {
    for line in text.lines() {
        let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
        let numbers = || {
            rest.split_whitespace()
                .filter_map(|n| n.parse().ok())
                .collect::<Vec<i32>>()
        };
        match verb {
            "" | "#" => {}
            "押す" => steps.push(Tap(rest)),
            "右で押す" => steps.push(Right(rest)),
            "ずらす" => {
                let (name, by) = rest.rsplit_once(' ').unwrap();
                steps.push(Slide(name, by.parse().unwrap()));
            }
            "引く" => {
                let [a, b, c, d] = numbers()[..] else {
                    panic!("{line}")
                };
                steps.push(Line((a, b), (c, d)));
            }
            // 窓の中の位置で押して引く。「回る」は右ボタンで引く。
            "点" | "回る" => {
                let [a, b, c, d] = numbers()[..] else {
                    panic!("{line}")
                };
                let button = if verb == "点" {
                    PointerButton::Primary
                } else {
                    PointerButton::Secondary
                };
                steps.push(Point(
                    pos2(a as f32, b as f32),
                    pos2(c as f32, d as f32),
                    button,
                ));
            }
            "なぞる" => steps.push(Ink(rest)),
            // 今の色を消して打ち直す。
            "色" => steps.extend([
                Tap("色を選ぶ"),
                Tap("色"),
                Press(Key::A),
                Text(rest),
                Press(Key::Enter),
                Color(rest),
            ]),
            "打つ" => steps.extend([Press(Key::A), Text(rest), Press(Key::Enter)]),
            "字" => steps.push(Text(rest)),
            "鍵" => {
                let (name, count) = rest.split_once(' ').unwrap_or((rest, "1"));
                let key = Key::from_name(name).expect(line);
                for _ in 0..count.parse().unwrap() {
                    steps.push(Press(key));
                }
            }
            // 描き上げた状態を、再生の計測で開けるように残す。
            "保存" => steps.extend([Press(Key::S), Check("保存", |d| ready(d) && !d.dirty)]),
            "撮る" => steps.push(Shot(rest)),
            "落とす" => steps.push(Bring(rest)),
            "待つ" => steps.push(Check("描き終わり", |d| {
                // 案と並べた時は、左右の絵が出そろうまで待つ。
                let pair = d.state.screen != Some("compare")
                    || d.state.playing
                    || d.editor
                        .project()
                        .items(theo_core::Kind::Variant)
                        .next()
                        .is_none()
                    || d.state.compare.ready();
                ready(d) && d.jobs.is_empty() && !d.state.references.busy() && pair
            })),
            // 本物のCodexの返事を待つ。台本はREPLAY_CODEX=1で動かす。
            #[cfg(not(test))]
            "返事を待つ" => steps.push(Check("返事", ask::replied)),
            // ネットの資料が届き終わるまで待つ。台本はREPLAY_NET=1で動かす。
            #[cfg(not(test))]
            "見つかるのを待つ" => steps.push(Check("ネットの資料", ask::found)),
            "書き出しを待つ" => steps.push(Check("動画を書き出す", |d| {
                d.export.label() == "書き出し完了"
                    && craft::exported(&d.path, "mp4").is_some()
                    && d.export.film_ready()
            })),
            _ => panic!("{line}"),
        }
    }
}
/// 手元で台本を書く時、書き足した行を窓を開いたまま続ける。「終わり」で閉じる。
pub(super) fn follow(from: &mut usize) -> Option<Vec<Step>> {
    let file = env::var("REPLAY_FOLLOW").ok()?;
    let text = fs::read_to_string(file).unwrap_or_default();
    let whole = &text[..text.rfind('\n').map_or(0, |n| n + 1)];
    let more = whole.get(*from..).unwrap_or_default();
    *from = whole.len();
    let mut steps = vec![];
    if more.lines().any(|l| l == "終わり") {
        return None;
    }
    read(&mut steps, String::leak(more.to_owned()));
    Some(steps)
}
