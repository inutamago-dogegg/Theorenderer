use super::*;

pub(super) fn steps(steps: &mut Vec<Step>) {
    picture(steps, include_str!("../../../../../tests/night.txt"));
}
pub(super) fn picture(steps: &mut Vec<Step>, script: &'static str) {
    let mut lines = script.lines();
    let title = lines.next().unwrap().strip_prefix("new ").unwrap();
    steps.extend([
        Click("新しい作品"),
        New,
        Text(title),
        Press(Key::Enter),
        ProjectName(title),
        Check("白紙", |d| d.editor.project().layers().len() == 1),
        Shot("start"),
    ]);
    for line in lines {
        let (op, value) = line.split_once(' ').unwrap();
        match op {
            "stage" => steps.push(Shot(value)),
            "click" => steps.push(Click(value)),
            "move" => {
                let (x, y) = value.split_once(' ').unwrap();
                steps.push(Line((0, 0), (x.parse().unwrap(), y.parse().unwrap())));
            }
            "key" => steps.push(Press(Key::from_name(value).unwrap())),
            "color" => steps.extend([
                Click("hex"),
                Press(Key::A),
                Text(value),
                Press(Key::Enter),
                Color(value),
            ]),
            "ink" => steps.push(Ink(value)),
            _ => panic!("{line}"),
        }
    }
    steps.extend([
        Click("案を比べる"),
        Shot("before-pair"),
        Click("別の案を作る"),
        Click("案の濃さ"),
        Check("現在の作品と薄い案", |d| {
            let p = d.displayed();
            d.state.compare.ready()
                && p.items(theo_core::Kind::Variant)
                    .any(|v| p.variant(v.id).is_ok_and(|v| !v.batch.ops.is_empty()))
        }),
        Shot("pair"),
        Press(Key::K),
        Text("案を捨てる"),
        Press(Key::Enter),
        Shot("discarded"),
        Click("作品に戻る"),
        Check("現在の作品を残す", |d| {
            d.screen_id() == "canvas"
                && d.displayed()
                    .items(theo_core::Kind::Variant)
                    .next()
                    .is_none()
        }),
        Press(Key::S),
        Check("絵を保存", |d| {
            ready(d)
                && d.editor.project().layers().iter().any(
                    |l| matches!(&l.content,theo_core::Content::Vector(lines) if lines.len()>25),
                )
        }),
        Shot("picture"),
        Click("‹ 作品一覧"),
        Home,
        Shot("gallery"),
        Click(title),
        ProjectName(title),
        Check("保存した絵を開く", |d| d.screen_id() == "canvas"),
        Shot("reopened"),
        Close,
    ]);
}
