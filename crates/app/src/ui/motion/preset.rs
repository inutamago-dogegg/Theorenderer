//! 選んだ物に、よくある動きを見本から付ける。付いた後は普通のキーとして直せる。
use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Side,
    Up,
    /// 3Dでは縦の軸で回し、平面の絵はその場で回す。
    Spin,
    Tilt,
    Size,
    Fade,
}
use Part::*;
const IN: Curve = Curve::Bezier([[0.42, 0.], [1., 1.]]);
const OUT: Curve = Curve::Bezier([[0., 0.], [0.58, 1.]]);
const SOFT: Curve = Curve::Bezier([[0.42, 0.], [0.58, 1.]]);
/// 時刻、今の値からの差(大きさと濃さは倍率)、次のキーまでの緩急。
type Keys = Vec<(f64, f64, Curve)>;

pub(in crate::ui) const NAMES: [&str; 10] = [
    "現れる",
    "消える",
    "横から入る",
    "落ちて弾む",
    "飛び出す",
    "漂う",
    "回る",
    "揺れる",
    "寄る",
    "離れる",
];
/// 見本を一回りさせる秒数。
const CYCLE: [f64; 10] = [1., 1., 1., 1.2, 0.7, 3., 4., 2., 3., 3.];

fn cycles(span: f64, period: f64, one: &[(f64, f64)]) -> Keys {
    // 作品の終わりでちょうど一回りが終わるように、速さをわずかに合わせる。
    let count = (span / period).round().max(1.) as usize;
    let period = span / count as f64;
    let mut keys: Keys = (0..count)
        .flat_map(|i| {
            one.iter()
                .map(move |&(t, v)| ((i as f64 + t) * period, v, SOFT))
        })
        .collect();
    keys.push((count as f64 * period, one[0].1, SOFT));
    keys
}
fn tracks(name: &str, span: f64) -> Vec<(Part, Keys)> {
    match name {
        "現れる" => vec![(Fade, vec![(0., 0., OUT), (1., 1., SOFT)])],
        "消える" => vec![(Fade, vec![(0., 1., IN), (1., 0., SOFT)])],
        "横から入る" => vec![
            (Side, vec![(0., -2., OUT), (1., 0., SOFT)]),
            (Fade, vec![(0., 0., OUT), (0.5, 1., SOFT)]),
        ],
        "落ちて弾む" => vec![(
            Up,
            vec![
                (0., 2., IN),
                (0.45, 0., OUT),
                (0.65, 0.5, IN),
                (0.85, 0., OUT),
                (0.95, 0.12, IN),
                (1.05, 0., SOFT),
            ],
        )],
        "飛び出す" => vec![(
            Size,
            vec![(0., 0.01, OUT), (0.35, 1.15, SOFT), (0.55, 1., SOFT)],
        )],
        "漂う" => vec![(Up, cycles(span, 3., &[(0., 0.), (0.5, 0.25)]))],
        "回る" => vec![(
            Spin,
            vec![(0., 0., Curve::Linear), (span, 90. * span, Curve::Linear)],
        )],
        "揺れる" => vec![(Tilt, cycles(span, 2., &[(0., 0.), (0.25, 8.), (0.75, -8.)]))],
        // 残りの時間をかけて、ゆっくり大きさを変える。
        "寄る" => vec![(Size, vec![(0., 1., Curve::Linear), (span, 1.15, SOFT)])],
        "離れる" => vec![(Size, vec![(0., 1.15, Curve::Linear), (span, 1., SOFT)])],
        _ => vec![],
    }
}
fn fields(part: Part, id: theo_core::Id, has: impl Fn(&str) -> bool) -> &'static [&'static str] {
    let solid = id.0 == Kind::Object;
    match part {
        Side => &["position.x"],
        Up => &["position.y"],
        Spin if solid => &["rotation.y"],
        Tilt if solid => &["rotation.z"],
        Spin | Tilt => &["rotation"],
        Fade if has("opacity") => &["opacity"],
        // 濃さの無い立体は、大きさで出入りする。
        Fade | Size if solid => &["scale.x", "scale.y", "scale.z"],
        Fade | Size => &["scale.x", "scale.y"],
    }
}
/// 見本から付いたままのキーの印。
const SAMPLE: &str = "sample";
/// 見本の動きを付けた物を動かした時は、動きの形を残して、置いた所ごと移す。
/// 自分でキーを足した動きは、そのコマのキーとして残す。
pub(super) fn shift(p: &theo_core::Project, a: &Addr, v: &Value) -> Option<Vec<Op>> {
    let keys = p.keys(a);
    let place = a.1.starts_with("position.") || a.1.starts_with("rotation");
    let size = a.1.starts_with("scale.");
    if !place && !size || keys.is_empty() || keys.iter().any(|k| !k.extra.contains_key(SAMPLE)) {
        return None;
    }
    let time = p.workspace.time.into();
    let mut cache = theo_core::Cache::default();
    let frame = theo_core::evaluate(p, p.selected_stage(), time, &mut cache).ok()?;
    let now = &frame.values.get(a)?.value;
    let (new, now) = (v.number().ok()?, now.number().ok()?);
    if size && now.abs() < 1e-3 {
        return None;
    }
    keys.iter()
        .map(|k| {
            let mut k = k.clone();
            let old = k.value.number().ok()?;
            k.value = Value::Number(if size {
                old * new / now
            } else {
                old + new - now
            });
            Some(Op::PutKey(k))
        })
        .collect()
}
fn ops(d: &Doc, rows: &[Row], name: &str) -> Vec<Op> {
    let p = d.editor.project();
    let start = p.workspace.time;
    // 最後のコマで終える。終わりの時刻に置くと、作品が一コマ延びる。
    let whole = duration(p);
    let unit = f64::from(p.size().1) / 6.;
    let value = |a: &Addr| {
        rows.iter()
            .filter(|r| r.field.key && r.field.name == a.1)
            .find_map(|r| {
                r.ids
                    .iter()
                    .position(|id| *id == a.0)
                    .and_then(|i| r.values[i].number().ok())
            })
    };
    let mut out = vec![];
    for id in d.selection() {
        // つないだ場面は、その場面の終わりまでに収める。
        let end = p.layer(id).ok().filter(|l| l.is_cut());
        let end = end.and_then(|l| l.exposure()).map_or(whole, |[_, b]| b);
        let end = if end > start { end } else { whole };
        let span = (end - start - 1. / fps(p)).max(1. / fps(p));
        for (part, mut keys) in tracks(name, span) {
            let length = keys.last().unwrap().0;
            if length > span && length < span * 3. {
                for key in &mut keys {
                    key.0 *= span / length;
                }
            }
            for field in fields(part, id, |f| value(&id.at(f)).is_some()) {
                let a = id.at(field);
                let Some(now) = value(&a) else { continue };
                if driven(p, &a) {
                    continue;
                }
                let end = start + keys.last().unwrap().0;
                // 同じ値に付いていた動きは、重なる所だけ入れ替える。
                let old: Vec<_> = p
                    .keys(&a)
                    .iter()
                    .filter(|k| (start - 1e-6..=end + 1e-6).contains(&key_time(p, k)))
                    .collect();
                // 見本を続けて試しても、消えた瞬間や跳ねた高さを元の値と取り違えない。
                let mut values = old.iter().filter_map(|k| k.value.number().ok());
                let (low, high) = values
                    .clone()
                    .fold((f64::MAX, 0f64), |(a, b), n| (a.min(n), b.max(n)));
                let now = match part {
                    // 寄る動きは小さい方、飛び出す動きは落ち着いた所が元の大きさ。
                    Size if !old.is_empty() && low * 2. > high => low,
                    Size if !old.is_empty() => {
                        values.next_back().filter(|n| n * 2. > high).unwrap_or(high)
                    }
                    Size | Fade => values.fold(now, f64::max),
                    Spin => values.next().unwrap_or(now),
                    _ => values.next_back().unwrap_or(now),
                };
                out.extend(old.iter().map(|k| Op::DropKey(k.id)));
                let turned = matches!(part, Spin | Tilt);
                for &(t, x, curve) in &keys {
                    let v = match part {
                        Size | Fade => now * x,
                        Up if id.0 != Kind::Object => now - x * unit,
                        Side if id.0 != Kind::Object => now + x * unit,
                        _ if turned || id.0 == Kind::Object => now + x,
                        _ => now,
                    };
                    let mut key = Point::new(0, a.clone(), (start + t).into(), Value::Number(v));
                    key.curve = curve;
                    key.extra.insert(SAMPLE.into(), true.into());
                    out.push(Op::PutKey(key));
                }
            }
        }
    }
    out
}
pub(in crate::ui) fn apply(d: &mut Doc, name: &str) {
    // 流れている絵のたまたまの時刻ではなく、見始めた所から動かす。
    if d.state.playing {
        seek(d, d.state.motion.from);
    }
    let rows = d.rows();
    let ops = ops(d, &rows, name);
    if ops.is_empty() {
        return;
    }
    let time = d.editor.project().workspace.time;
    let before: std::collections::HashSet<u64> = d
        .editor
        .project()
        .motion_keys()
        .iter()
        .map(|k| k.id)
        .collect();
    let revision = d.editor.project().revision;
    // 同じレイヤーに描いたほかの形まで動かさない。
    let apart = d.apart();
    d.apply_apart(apart, ops);
    if d.editor.project().revision == revision {
        return;
    }
    d.state.motion.open = true;
    d.state.motion.graph = 0;
    d.state.motion.retouch = None;
    // 続けて引けば、付けた動きがまとめてずれる。
    let keys = d.editor.project().motion_keys().iter().map(|k| k.id);
    d.state.motion.selected = keys.filter(|id| !before.contains(id)).collect();
    // 付けた動きを、その場で見せる。
    seek(d, time);
    if !d.state.playing {
        play(d);
    }
}
fn at(keys: &Keys, t: f64) -> f64 {
    let i = keys.partition_point(|k| k.0 <= t);
    if i == 0 {
        return keys[0].1;
    }
    let (from, a, curve) = keys[i - 1];
    let Some(&(to, b, _)) = keys.get(i) else {
        return a;
    };
    let x = (t - from) / (to - from);
    let y = match curve {
        Curve::Bezier([p, q]) => {
            let axis = |s: f64, j: usize| {
                let u = 1. - s;
                3. * u * s * (u * p[j] + s * q[j]) + s * s * s
            };
            let (mut lo, mut hi) = (0., 1.);
            for _ in 0..20 {
                let s = (lo + hi) / 2.;
                if axis(s, 0) < x { lo = s } else { hi = s }
            }
            axis(lo, 1)
        }
        _ => x,
    };
    a + (b - a) * y
}
/// 小さな四角を実際に動かして見せる。
fn tile(ui: &mut Ui, i: usize) -> Response {
    let name = NAMES[i];
    let (rect, hit) = ui.allocate_exact_size(vec2(66., 62.), Sense::click());
    hit.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), name));
    #[cfg(feature = "replay")]
    crate::ui::replay::mark(name, &hit);
    if hit.hovered() || hit.has_focus() {
        ui.painter().rect_filled(rect, 3, PANEL);
    }
    let stage = Rect::from_min_size(rect.min + vec2(5., 3.), vec2(56., 38.));
    let paint = ui.painter_at(stage);
    paint.rect_filled(stage, 2, SURROUND);
    let time = ui.input(|i| i.time);
    // 出入りする見本は、終わりで少し止めてから繰り返す。
    let rest = if !(5..=7).contains(&i) { 0.7 } else { 0. };
    let t = time.rem_euclid(CYCLE[i] + rest);
    let (mut move_by, mut turn, mut size, mut fade) = (Vec2::ZERO, 0f32, 1f32, 1f32);
    for (part, keys) in tracks(name, CYCLE[i]) {
        let v = at(&keys, t) as f32;
        match part {
            Side => move_by.x = v * 12.,
            Up => move_by.y = -v * 14.,
            Spin | Tilt => turn = v.to_radians(),
            // 小さな見本でも分かるように、ゆっくりした変化は大きめに見せる。
            Size if i > 7 => size = 1. + (v - 1.) * 5.,
            Size => size = v,
            Fade => fade = v,
        }
    }
    let c = stage.center() + vec2(0., 5.) + move_by;
    let (s, k) = turn.sin_cos();
    let corners = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(x, y): (f32, f32)| {
        let v = vec2(x, y) * 7. * size;
        c + vec2(v.x * k - v.y * s, v.x * s + v.y * k)
    });
    paint.add(Shape::convex_polygon(
        corners.to_vec(),
        WHITE.gamma_multiply(fade.clamp(0., 1.)),
        Stroke::NONE,
    ));
    ui.painter().text(
        rect.center_bottom() - vec2(0., 3.),
        Align2::CENTER_BOTTOM,
        name,
        FontId::proportional(12.),
        DARK,
    );
    hit
}
pub(in crate::ui) fn menu(d: &mut Doc, ui: &mut Ui) {
    let button = ui.button("動き");
    #[cfg(feature = "replay")]
    crate::ui::replay::mark("動き", &button);
    Popup::menu(&button)
        .id(Id::unique("motion-preset"))
        .show(|ui| {
            ui.set_width(274.);
            let rows = d.rows();
            for line in [0..4, 4..8, 8..10] {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.;
                    for i in line {
                        let ready = !ops(d, &rows, NAMES[i]).is_empty();
                        let hit = ui.add_enabled_ui(ready, |ui| tile(ui, i)).inner;
                        if hit.clicked() {
                            apply(d, NAMES[i]);
                            ui.close();
                        }
                    }
                });
            }
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        });
}
