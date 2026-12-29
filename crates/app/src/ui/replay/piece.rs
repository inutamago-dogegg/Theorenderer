//! 白紙から短い動く作品を一つ描き、動画に書き出す。操作は tests/piece.txt に並べる。
use super::*;

pub(super) fn steps(steps: &mut Vec<Step>) {
    new_work(steps);
    let text = env::var("REPLAY_STEPS").map_or_else(
        |_| include_str!("../../../../../tests/piece.txt").to_owned(),
        |file| fs::read_to_string(file).unwrap(),
    );
    // 台本は終わりまで使うので、言葉を片付けない。
    for line in String::leak(text).lines() {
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
                ready(d) && d.jobs.is_empty() && !d.state.references.busy()
            })),
            "書き出しを待つ" => steps.push(Check("動画を書き出す", |d| {
                d.export.label() == "書き出し完了"
                    && craft::exported(&d.path, "mp4").is_some()
                    && d.export.film_ready()
            })),
            _ => panic!("{line}"),
        }
    }
    steps.push(Close);
}
