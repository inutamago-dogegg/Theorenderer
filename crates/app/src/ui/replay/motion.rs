//! 白紙から、空、紋章、球、光を重ね、動きと色を直して開き直す。
use super::*;
use theo_core::{Content, Kind};

type Seen = Vec<(String, Rect)>;
struct Labels;
impl eframe::egui::Plugin for Labels {
    fn debug_name(&self) -> &'static str {
        "replay-labels"
    }
    fn output_hook(&mut self, c: &Context, out: &mut FullOutput) {
        let Some(tree) = &out.platform_output.accesskit_update else {
            return;
        };
        let text = |n: &eframe::egui::accesskit::Node| n.label().or(n.value()).map(str::to_owned);
        let mut seen: Seen = vec![];
        // 隣の言葉で名前が付いたつまみや数値は、言葉そのものより先に選ぶ。
        for named in [false, true] {
            for (_, n) in &tree.nodes {
                let by = n.labelled_by().first();
                if n.is_disabled() || by.is_some() != named {
                    continue;
                }
                let label = match by {
                    Some(id) => tree
                        .nodes
                        .iter()
                        .find(|(i, _)| i == id)
                        .and_then(|(_, n)| text(n)),
                    None => text(n),
                };
                if let (Some(label), Some(b)) = (label, n.bounds()) {
                    let [a, b] = [[b.x0, b.y0], [b.x1, b.y1]].map(|v| v.map(|n| n as f32));
                    seen.push((label, Rect::from_min_max(a.into(), b.into())));
                }
            }
        }
        c.data_mut(|d| d.insert_temp(Id::unique("replay-labels"), std::sync::Arc::new(seen)));
    }
}
pub(super) fn listen(c: &Context) {
    c.add_plugin(Labels);
    c.enable_accesskit();
}
pub(super) fn find(c: &Context, name: &str) -> Option<Rect> {
    let seen = c.data_mut(|d| d.get_temp::<std::sync::Arc<Seen>>(Id::unique("replay-labels")))?;
    let screen = c.content_rect();
    // 道具と同じ名前のレイヤーがある時は、左の帯にある方を押す。
    if let Some(name) = name.strip_prefix("道具　") {
        return seen
            .iter()
            .filter(|(label, r)| label == name && r.is_positive() && r.right() < 90.)
            .map(|(_, r)| *r)
            .next();
    }
    seen.iter()
        .rev()
        .find(|(label, r)| label == name && r.is_positive() && screen.contains(r.center()))
        .map(|(_, r)| *r)
}
/// 言葉と、その場所。
pub(super) fn places(c: &Context) -> String {
    c.data_mut(|d| d.get_temp::<std::sync::Arc<Seen>>(Id::unique("replay-labels")))
        .map(|seen| {
            seen.iter()
                .map(|(label, r)| format!("{label}@{:.0},{:.0}\n", r.center().x, r.center().y))
                .collect()
        })
        .unwrap_or_default()
}
/// 止まった時に、画面に出ていた言葉を残す。
pub(super) fn words(c: &Context) -> Vec<String> {
    c.data_mut(|d| d.get_temp::<std::sync::Arc<Seen>>(Id::unique("replay-labels")))
        .map(|seen| seen.iter().map(|(label, _)| label.clone()).collect())
        .unwrap_or_default()
}
pub(super) fn material(name: &str) -> Vec<u8> {
    if name.ends_with("svg") {
        return br##"<svg xmlns="http://www.w3.org/2000/svg" width="480" height="360"><path fill="#1652cf" d="M0 0H480V180Q240 340 0 180Z"/><path fill="#ec3620" fill-rule="evenodd" d="M60 40H420V190H60Z M160 80H320V150H160Z"/></svg>"##.to_vec();
    }
    // 片側だけ明るい空。金属の映り込みで向きが分かる。
    let mut data = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 32 +X 64\n".to_vec();
    for y in 0..32 {
        for x in 0..64 {
            data.extend(if (8..18).contains(&y) && (20..32).contains(&x) {
                [255, 150, 70, 132]
            } else {
                [40, 60, 120, 128]
            });
        }
    }
    data
}
fn kinds(d: &Doc, test: fn(&Content) -> bool) -> usize {
    let p = d.editor.project();
    p.layers().iter().filter(|l| test(&l.content)).count()
}
fn keys(d: &Doc) -> usize {
    let p = d.editor.project();
    p.items(Kind::Object)
        .map(|b| p.keys(&b.id.at("position.y")).len())
        .sum()
}
/// 空、立体の筆跡、HDRを重ねた絵を再生した時の、コマの間隔。
pub(super) fn pace(times: &[Instant]) -> String {
    let mut gaps: Vec<_> = times
        .windows(2)
        .map(|t| (t[1] - t[0]).as_secs_f64() * 1000.)
        .collect();
    gaps.sort_by(f64::total_cmp);
    let at = |k: f64| {
        gaps.get((gaps.len() as f64 * k) as usize)
            .copied()
            .unwrap_or(0.)
    };
    format!(
        "再生 {}コマ 中央値{:.1}ms 95%{:.1}ms",
        gaps.len(),
        at(0.5),
        at(0.95)
    )
}

pub(super) fn steps(steps: &mut Vec<Step>) {
    new_work(steps);
    steps.extend([
        AskSize(1280, 800),
        Click("hex"),
        Press(Key::A),
        Text("183C78"),
        Press(Key::Enter),
        Color("183C78"),
        Tap("グラデーション"),
        Line((0, -400), (0, 400)),
        Check("空の色", |d| {
            d.editor
                .project()
                .layers()
                .iter()
                .any(|l| l.values.contains_key("gradient_end"))
        }),
        Shot("start"),
        Bring("紋章.svg"),
        Check("紋章を形で置く", |d| {
            kinds(d, |c| matches!(c, Content::Vector(l) if l.len() == 3)) == 1
        }),
        Tap("表示を変える"),
        Shot("guides"),
        Tap("三分割"),
        Press(Key::Escape),
        Shot("svg"),
        Tap("効果"),
        Tap("色を調整"),
        Check("色の調整", |d| {
            let p = d.editor.project();
            !d.previewing() && p.items(Kind::Effect).count() == 1
        }),
        Slide("色相", 40.),
        Check("色相を変える", |d| {
            let p = d.editor.project();
            p.items(Kind::EffectUse)
                .any(|e| e.values.get("hue").and_then(|v| v.number().ok()) > Some(5.))
        }),
        Shot("grade"),
        Tap("追加"),
        Tap("球"),
        Check("球", |d| {
            d.editor.project().items(Kind::Object).count() == 1
        }),
        Slide("左右", 20.),
        Check("紋章の横へ", |d| {
            let p = d.editor.project();
            p.items(Kind::Object).any(|b| {
                p.read_value(&b.id.at("position.x"))
                    .is_ok_and(|v| v.number().is_ok_and(|x| x > 1.))
            })
        }),
        Bring("夕方.hdr"),
        Check("HDRの空", |d| {
            let p = d.editor.project();
            d.jobs.is_empty() && p.items(Kind::Asset).count() == 2
        }),
        Shot("hdr"),
        Tap("追加するレイヤーを選ぶ"),
        Tap("立体に描く"),
        Tap("つや"),
        Line((380, -20), (500, 20)),
        Check("つやを描く", |d| {
            ready(d) && d.editor.project().items(Kind::Paint).count() >= 1
        }),
        Shot("gloss"),
        Tap("効果"),
        Tap("光"),
        Line((400, 60), (480, -60)),
        Check("光を描く", |d| {
            ready(d) && d.editor.project().items(Kind::Paint).count() >= 2
        }),
        Shot("light"),
        Tap("球"),
        Click("タイムライン"),
        Tap("印を付ける"),
        Press(Key::Enter),
        Shot("mark"),
        Tap("高さのキーを足す"),
        Check("最初のキー", |d| keys(d) == 1),
    ]);
    steps.extend([Press(Key::ArrowRight); 20]);
    steps.extend([
        Slide("高さ", 14.),
        Check("球を持ち上げる", |d| keys(d) == 2),
        Press(Key::Home),
        Tap("再生"),
        Check("再生", |d| {
            d.state.playing && d.editor.project().workspace.time > 2.
        }),
        Tap("停止"),
        Tap("前の印"),
        Check("最初の印", |d| d.editor.project().workspace.time == 0.),
        Press(Key::S),
        Check("保存", ready),
        Keep,
        Click("‹ 作品一覧"),
        Home,
        Click("作品1"),
        ProjectName("作品1"),
        Same,
        Shot("reopened"),
        Close,
    ]);
}
