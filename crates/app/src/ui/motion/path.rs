use super::*;
use registry::Gesture;
use theo_core::Id as Target;

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub(super) struct View {
    pub open: bool,
    pub side: bool,
    pub(super) ghosts: bool,
    pub(super) count: u32,
    pub(super) step: u32,
    pub(super) fade: f32,
    /// 上端を引いて広げた分。
    pub(super) tall: f32,
    #[serde(skip)]
    drag: Option<(Pos2, Grip)>,
    /// 立体の道筋でつまんだ点と、その置き場所。
    #[serde(skip)]
    pub(super) space: Option<(Pos2, Grip, glam::Vec3)>,
}
impl Default for View {
    fn default() -> Self {
        Self {
            open: false,
            side: false,
            ghosts: false,
            count: 4,
            step: 4,
            fade: 0.65,
            tall: 0.,
            drag: None,
            space: None,
        }
    }
}
type Axes = [&'static str; 2];
fn axes(d: &Doc, id: Target) -> Axes {
    [
        if id.0 == Kind::Object && d.state.motion.view.open && d.state.motion.view.side {
            "position.z"
        } else {
            "position.x"
        },
        "position.y",
    ]
}
pub(in crate::ui) const BLUE: Color32 = Color32::from_rgb(16, 105, 151);
pub(in crate::ui) const GOLD: Color32 = Color32::from_rgb(206, 85, 26);
fn target_id(d: &Doc) -> Option<Target> {
    let ids = d.selection();
    match ids.as_slice() {
        [id] if matches!(id.0, Kind::Layer | Kind::Object) => Some(*id),
        _ => None,
    }
}
const FACTORS: [(&str, &str, f64); 5] = [
    ("motion.x", "左右", 0.),
    ("motion.y", "上下", 0.),
    ("motion.z", "奥行き", 0.),
    ("motion.size", "大きさ", 1.),
    ("motion.speed", "速さ", 1.),
];
pub(super) fn choices(d: &Doc, out: &mut commands::Choices) {
    let Some(id) = target_id(d) else { return };
    if id.0 == Kind::Object {
        out.selected("横から見る", "移動経路 side", |d| {
            let v = &mut d.state.motion.view;
            v.side = !v.side;
        });
    }
    for (key, label, base) in FACTORS {
        if id.0 == Kind::Layer && key == "motion.z" {
            continue;
        }
        let name = format!("動き全体の{label}");
        out.edit(&name, key, move |d, ui, focus| {
            let mut v = d.displayed().motion_factor(id, key);
            ui.label(label);
            let r = ui.add(
                DragValue::new(&mut v)
                    .range(if base == 1. { 0.01..=100. } else { -1e6..=1e6 })
                    .update_while_editing(false),
            );
            if focus {
                r.request_focus()
            }
            if r.changed() {
                d.apply_ops(vec![Op::Set(id.at(key), Value::Number(v))]);
            }
        });
        if d.displayed().motion_factor(id, key) != base {
            out.selected(&format!("{name}を戻す"), "reset", move |d| {
                d.apply_ops(vec![Op::Set(id.at(key), Value::Number(base))])
            });
        }
    }
    out.run("前後の残像", "オニオンスキン onion skin", |d| {
        let v = &mut d.state.motion.view;
        v.ghosts = !v.ghosts;
    });
    if d.state.motion.view.ghosts {
        for (i, label) in ["片側", "間隔", "薄れ方"].into_iter().enumerate() {
            out.edit(
                &format!("残像の{label}"),
                "onion skin",
                move |d, ui, focus| {
                    let v = &mut d.state.motion.view;
                    ui.label(label);
                    let drag = match i {
                        0 => DragValue::new(&mut v.count).range(1..=16),
                        1 => DragValue::new(&mut v.step).range(1..=120),
                        _ => DragValue::new(&mut v.fade).range(0.0..=1.0).speed(0.01),
                    };
                    let r = ui.add(drag.update_while_editing(false));
                    if focus {
                        r.request_focus()
                    }
                },
            );
        }
    }
}
pub(super) fn tools(d: &mut Doc, ui: &mut Ui) {
    let Some(id) = target_id(d) else {
        ui.label("動かす物体かレイヤーを一つ選ぶ");
        return;
    };
    ui.horizontal_wrapped(|ui| {
        if id.0 == Kind::Object && d.screen_id() != "scene" {
            ui.checkbox(&mut d.state.motion.view.side, "横から見る");
            ui.separator();
        }
        ui.strong("動き全体");
        for (key, label, base) in FACTORS {
            if id.0 == Kind::Layer && key == "motion.z" {
                continue;
            }
            let mut v = d.displayed().motion_factor(id, key);
            let unit = if base == 1. {
                "倍"
            } else if id.0 == Kind::Layer {
                "px"
            } else {
                "m"
            };
            ui.label(label);
            let r = ui.add(crate::ui::widgets::number(
                label,
                DragValue::new(&mut v)
                    .speed(if unit == "px" { 1. } else { 0.02 })
                    .suffix(unit)
                    .range(if base == 1. { 0.01..=100. } else { -1e6..=1e6 }),
            ));
            ui.ctx()
                .accesskit_node_builder(r.id, |n| n.set_label(format!("動き全体の{label}")));
            if r.changed() {
                d.preview_ops(vec![Op::Set(id.at(key), Value::Number(v))]);
            }
            if v != base && ui.button(format!("{label}を戻す")).clicked() {
                d.apply_ops(vec![Op::Set(id.at(key), Value::Number(base))]);
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        let m = &mut d.state.motion.view;
        ui.checkbox(&mut m.ghosts, "前後の残像");
        if m.ghosts {
            ui.label("片側");
            ui.add(crate::ui::widgets::number(
                "枚数",
                DragValue::new(&mut m.count).range(1..=16).suffix("枚"),
            ));
            ui.label("間隔");
            ui.add(crate::ui::widgets::number(
                "間隔",
                DragValue::new(&mut m.step).range(1..=120).suffix("コマ"),
            ));
            ui.label("薄れ方");
            ui.add(Slider::new(&mut m.fade, 0.0..=1.0).show_value(false));
            ui.colored_label(BLUE, "前");
            ui.colored_label(GOLD, "後");
        }
    });
}
pub(super) fn times(p: &Project, id: Target, xy: &[&str]) -> Vec<Time> {
    let mut v: Vec<_> = xy
        .iter()
        .flat_map(|a| p.keys(&id.at(a)))
        .map(|k| k.time)
        .collect();
    v.sort_by(|a, b| a.seconds().total_cmp(&b.seconds()));
    v.dedup_by(|a, b| a.seconds() == b.seconds());
    v
}
fn units(p: &Project, id: Target, r: Rect) -> Vec2 {
    if id.0 == Kind::Object {
        vec2(1., -1.) * r.height() / 8.
    } else {
        r.size() / vec2(p.size().0 as f32, p.size().1 as f32)
    }
}
pub(super) fn number(p: &Project, a: &Addr, t: Time) -> f64 {
    match p.animated_at(a, t) {
        Ok(Value::Number(v)) => v,
        _ => 0.,
    }
}
fn position(p: &Project, id: Target, t: Time, xy: Axes) -> Vec2 {
    vec2(
        (number(p, &id.at(xy[0]), t)
            + p.motion_factor(
                id,
                if xy[0] == "position.x" {
                    "motion.x"
                } else {
                    "motion.z"
                },
            )) as f32,
        (number(p, &id.at(xy[1]), t) + p.motion_factor(id, "motion.y")) as f32,
    )
}
fn pivot(p: &Project, id: Target) -> Vec2 {
    p.layer(id)
        .ok()
        .and_then(theo_core::drawing::pivot)
        .map_or(Vec2::ZERO, |[x, y]| vec2(x as f32, y as f32))
}
pub(in crate::ui) fn layer_point(p: &Project, layer: &theo_core::Layer, point: Vec2) -> [f32; 2] {
    if layer.values.contains_key("pivot.rotation") {
        return theo_core::drawing::pose(p, layer, None)
            .local([point.x.into(), point.y.into()])
            .map(|v| v as f32);
    }
    let id = layer.uid();
    let t = (p.workspace.time * p.motion_factor(id, "motion.speed")).into();
    let center = vec2(p.size().0 as f32, p.size().1 as f32) * 0.5;
    let offset = position(p, id, t, ["position.x", "position.y"]);
    let scale = ["scale.x", "scale.y"]
        .map(|k| (number(p, &id.at(k), t) * p.motion_factor(id, "motion.size")) as f32);
    let local = center + (point - center - offset) / Vec2::from(scale);
    theo_core::drawing::pose(p, layer, None)
        .local([local.x.into(), local.y.into()])
        .map(|x| x as f32)
}
#[derive(Clone, Copy)]
pub(super) struct Grip {
    pub pos: Pos2,
    pub time: Time,
    pub handle: Option<(Time, usize)>,
}
pub(super) fn segment(
    p: &Project,
    id: Target,
    a: Time,
    b: Time,
    field: &str,
) -> (Point, f64, f64, [[f64; 2]; 2]) {
    let addr = id.at(field);
    let x = number(p, &addr, a);
    let y = number(p, &addr, b);
    let key = p
        .keys(&addr)
        .iter()
        .find(|k| k.time.compare(a).is_eq())
        .cloned()
        .unwrap_or_else(|| Point::new(0, addr, a, Value::Number(x)));
    let curve = match key.curve {
        Curve::Bezier(c) => c,
        _ => [
            [1. / 3., if x == y { 0. } else { 1. / 3. }],
            [2. / 3., if x == y { 0. } else { 2. / 3. }],
        ],
    };
    (key, x, if x == y { 1. } else { y - x }, curve)
}
fn grips(p: &Project, id: Target, r: Rect, ts: &[Time], xy: Axes) -> Vec<Grip> {
    let unit = units(p, id, r);
    let start = r.center() + pivot(p, id) * unit;
    let at = |t| start + position(p, id, t, xy) * unit;
    let mut v: Vec<_> = ts
        .iter()
        .map(|&time| Grip {
            pos: at(time),
            time,
            handle: None,
        })
        .collect();
    let now: Time = (p.workspace.time * p.motion_factor(id, "motion.speed")).into();
    if xy.iter().any(|field| {
        p.keys(&id.at(field)).iter().any(|k| {
            k.accent
                .as_ref()
                .is_some_and(|ac| !ac.muted && (ac.amounts[0].is_some() || ac.amounts[3].is_some()))
        })
    }) && !ts.contains(&now)
    {
        v.insert(
            0,
            Grip {
                pos: at(now),
                time: now,
                handle: None,
            },
        );
    }
    for pair in ts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let parts = [0, 1].map(|i| segment(p, id, a, b, xy[i]));
        for h in 0..2 {
            let [x, y] = parts
                .each_ref()
                .map(|(_, _, span, c)| (span * c[h][1]) as f32);
            v.push(Grip {
                pos: at(a) + vec2(x, y) * unit,
                time: a,
                handle: Some((b, h)),
            });
        }
    }
    v
}
fn nearest(d: &Doc, r: Rect, pos: Pos2) -> Option<Grip> {
    if !d.state.motion.open || !d.state.motion.view.open {
        return None;
    }
    let id = target_id(d)?;
    let p = d.editor.project();
    let xy = axes(d, id);
    let ts = times(p, id, &xy);
    grips(p, id, r, &ts, xy)
        .into_iter()
        .filter(|g| g.pos.distance(pos) < 9.)
        .min_by(|a, b| a.pos.distance(pos).total_cmp(&b.pos.distance(pos)))
}
pub(super) fn hit(d: &Doc, r: Rect, pos: Pos2) -> bool {
    nearest(d, r, pos).is_some()
}
/// つまんだ点を動かした分だけ、キーか曲がり方を直す。
pub(super) fn change(p: &Project, id: Target, g: Grip, xy: &[&str], delta: &[f64]) -> Vec<Op> {
    let mut ops = vec![];
    for (axis, k) in xy.iter().enumerate() {
        let addr = id.at(k);
        let diff = delta[axis];
        if diff == 0. {
            continue;
        }
        let mut anchors = times(p, id, xy);
        if let Some((end, h)) = g.handle {
            let (mut key, _, span, mut curve) = segment(p, id, g.time, end, k);
            curve[h][1] += diff / span;
            key.curve = Curve::Bezier(curve);
            ops.push(Op::PutKey(key));
            // Keep the next segment fixed when this axis had no key at the join.
            anchors.retain(|t| *t == end);
        } else {
            if let Some(key) = p.retouch(
                &addr,
                g.time,
                number(p, &addr, g.time) + diff,
                6. * p.motion_factor(id, "motion.speed") / fps(p),
            ) {
                ops.push(Op::PutKey(key));
                continue;
            }
            let mut key = segment(p, id, g.time, g.time, k).0;
            key.value = Value::Number(number(p, &addr, g.time) + diff);
            ops.push(Op::PutKey(key));
            let i = anchors.partition_point(|t| t.seconds() < g.time.seconds());
            anchors = anchors[i.saturating_sub(1)..(i + 2).min(anchors.len())].to_vec();
            anchors.retain(|t| t.seconds() != g.time.seconds());
        }
        for t in anchors {
            if !p.keys(&addr).iter().any(|k| k.time.compare(t).is_eq()) {
                ops.push(Op::PutKey(Point::new(
                    0,
                    addr.clone(),
                    t,
                    Value::Number(number(p, &addr, t)),
                )))
            }
        }
    }
    ops
}
pub(super) fn input(d: &mut Doc, r: Rect, event: Gesture) {
    let pos = match event {
        Gesture::Start(pos) => {
            d.state.motion.view.drag = nearest(d, r, pos).map(|g| (pos, g));
            d.state.playing = false;
            return;
        }
        Gesture::Cancel => {
            d.state.motion.view.drag = None;
            d.cancel_preview();
            return;
        }
        Gesture::Move(pos) | Gesture::End(pos) => pos,
    };
    let Some((start, g)) = d.state.motion.view.drag else {
        return;
    };
    let Some(id) = target_id(d) else { return };
    let p = d.editor.project();
    let delta = (pos - start) / units(p, id, r);
    let xy = axes(d, id);
    let ops = change(p, id, g, &xy, &[delta.x.into(), delta.y.into()]);
    if ops.is_empty() {
        d.cancel_preview()
    } else {
        d.preview_ops(ops)
    }
    if matches!(event, Gesture::End(_)) {
        d.state.motion.view.drag = None;
        d.commit_preview()
    }
}
fn wrap(t: f64, offset: i32, f: f64, [a, b]: [f64; 2]) -> f64 {
    a + ((t - a) * f + offset as f64).rem_euclid(((b - a) * f - 1e-9).ceil().max(1.)) / f
}

pub(super) fn paint(d: &Doc, g: &Painter, r: Rect, ghosts: bool) {
    let view = &d.state.motion.view;
    if !(view.open || ghosts && d.state.motion.open && d.state.motion.beats)
        || (ghosts && !view.ghosts)
    {
        return;
    }
    let Some(id) = target_id(d) else { return };
    let p = timeline(d);
    let xy = axes(d, id);
    let ts = times(p, id, &xy);
    if ts.is_empty()
        && (!ghosts
            || ["scale.x", "scale.y", "size", "opacity", "visible"]
                .iter()
                .all(|k| p.keys(&id.at(k)).is_empty()))
    {
        return;
    }
    let unit = units(p, id, r);
    let speed = p.motion_factor(id, "motion.speed");
    let f = fps(p);
    let start = r.center() + pivot(p, id) * unit;
    let at = |t| start + position(p, id, t, xy) * unit;
    if ghosts {
        let range = d
            .state
            .motion
            .range
            .filter(|[a, b]| *b <= duration(p) && (*a..*b).contains(&p.workspace.time))
            .unwrap_or([0., duration(p)]);
        for n in (1..=view.count.min(16)).rev() {
            for (sign, color) in [(-1, BLUE), (1, GOLD)] {
                let t: Time = (wrap(
                    p.workspace.time,
                    sign * (n * view.step.min(120)) as i32,
                    f,
                    range,
                ) * speed)
                    .into();
                if matches!(p.original_at(&id.at("visible"), t), Ok(Value::Bool(false))) {
                    continue;
                }
                let opacity = 0.42 * (1. - view.fade * (n - 1) as f32 / view.count as f32);
                let scale = ["scale.x", "scale.y"]
                    .map(|k| (number(p, &id.at(k), t) * p.motion_factor(id, "motion.size")) as f32);
                let center = at(t);
                if let Ok(l) = p.layer(id) {
                    let alpha = number(p, &id.at("opacity"), t) as f32 / 255.;
                    for (&key, data) in l.tiles() {
                        let side = theo_core::SIDE;
                        let xy = vec2(
                            (key as u32 * side) as f32,
                            ((key >> 32) as u32 * side) as f32,
                        );
                        let s = vec2(scale[0], scale[1]);
                        let min = center + ((xy - pivot(p, id)) * unit - r.size() * 0.5) * s;
                        let max = min + unit * side as f32 * s;
                        let rect = Rect::from_two_pos(min, max);
                        if !g.clip_rect().intersects(rect) {
                            continue;
                        }
                        let cache = Id::unique(("残像", id.1, key));
                        let stored = g.ctx().data_mut(|m| {
                            m.get_temp::<(std::sync::Arc<Vec<[u8; 4]>>, TextureHandle)>(cache)
                        });
                        let texture = if let Some((old, tex)) = stored
                            && std::sync::Arc::ptr_eq(&old, data)
                        {
                            tex
                        } else {
                            let image = ColorImage::from_rgba_unmultiplied(
                                [side as usize; 2],
                                data.as_flattened(),
                            );
                            let tex = g.ctx().load_texture("残像", image, TextureOptions::LINEAR);
                            g.ctx()
                                .data_mut(|m| m.insert_temp(cache, (data.clone(), tex.clone())));
                            tex
                        };
                        let flip = vec2((scale[0] < 0.) as u8 as f32, (scale[1] < 0.) as u8 as f32);
                        g.image(
                            texture.id(),
                            rect,
                            Rect::from_min_max(Pos2::ZERO + flip, pos2(1., 1.) - flip),
                            color.gamma_multiply(alpha * opacity),
                        );
                    }
                } else {
                    let size = match p.original_at(&id.at("size"), t) {
                        Ok(Value::Vec3(v)) => v[0] as f32,
                        _ => 1.,
                    };
                    g.circle_filled(
                        center,
                        (unit.x * size * scale[0] * 0.5).abs(),
                        color.gamma_multiply(opacity),
                    );
                }
            }
        }
        return;
    }
    let start = ts[0].seconds();
    let end = ts.last().unwrap().seconds();
    let step = speed / f;
    let first = (start / step).ceil();
    let count = ((end / step).floor() - first + 1.).max(0.) as usize;
    let dots: Vec<_> = (0..count)
        .step_by(count.div_ceil(4096).max(1))
        .map(|i| at(((first + i as f64) * step).into()))
        .collect();
    let mut line = vec![at(ts[0])];
    line.extend_from_slice(&dots);
    line.push(at(*ts.last().unwrap()));
    g.add(Shape::line(line, Stroke::new(1.3, BLUE)));
    for pos in dots {
        g.circle_filled(pos, 1.8, BLUE);
    }
    let grips = grips(p, id, r, &ts, xy);
    for grip in grips.iter().rev() {
        if let Some((b, h)) = grip.handle {
            g.line_segment(
                [at(if h == 0 { grip.time } else { b }), grip.pos],
                Stroke::new(1., GOLD),
            );
            g.circle(grip.pos, 4., WHITE, Stroke::new(1.6, GOLD));
        } else {
            let color = if (grip.time.seconds() - p.workspace.time * speed).abs() < 1e-7 {
                RED
            } else {
                BLUE
            };
            g.circle(grip.pos, 5., color, Stroke::new(1.5, WHITE));
        }
    }
}
#[test]
fn loop_positions() {
    assert!((wrap(1., -1, 30., [1., 3.]) - 89. / 30.).abs() < 1e-9);
    assert!((wrap(89. / 30., 1, 30., [1., 3.]) - 1.).abs() < 1e-9);
    assert!((wrap(1., -13, 30., [1., 1.2]) - 35. / 30.).abs() < 1e-9);
}

#[test]
fn leaving_during_a_path_drag_keeps_the_point_on_the_original_layer() {
    let p = Project::new("光".into(), 320, 200).unwrap();
    let id = p.layers()[0].uid();
    let addr = id.at("position.x");
    let mut d = Doc::new(crate::ui::tests::root().join("光"), p, false);
    d.apply_ops(vec![Op::PutKey(Point::new(
        0,
        addr.clone(),
        0.0.into(),
        Value::Number(0.),
    ))]);
    d.state.motion.open = true;
    d.state.motion.view.open = true;
    let r = Rect::from_min_size(Pos2::ZERO, vec2(320., 200.));
    let at = grips(d.editor.project(), id, r, &[0.0.into()], axes(&d, id))[0].pos;
    d.state.owner = Some((input, r));
    input(&mut d, r, Gesture::Start(at));
    input(&mut d, r, Gesture::Move(at + vec2(20., 0.)));
    d.visit("compare");
    assert_eq!(d.editor.project().keys(&addr)[0].value, Value::Number(20.));
    d.history(true);
    assert_eq!(d.editor.project().keys(&addr)[0].value, Value::Number(0.));
}
