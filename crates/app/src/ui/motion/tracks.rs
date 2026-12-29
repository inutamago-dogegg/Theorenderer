use super::*;
pub(super) const EASE: Curve = Curve::Bezier([[0.33, 0.], [0.67, 1.]]);
pub(super) enum Drag {
    Box(Pos2, Vec<u64>),
    Move(Pos2, Option<f64>, bool),
    Beat(Pos2, u64),
    Scrub,
}
impl State {
    pub fn load(layout: &serde_json::Value) -> Self {
        let range = serde_json::from_value::<[f64; 2]>(layout["repeat"].clone())
            .ok()
            .filter(|[a, b]| *a >= 0. && b > a);
        let (beat_name, pose_name) =
            serde_json::from_value(layout["motionNames"].clone()).unwrap_or_default();
        Self {
            beat_name,
            pose_name,
            view: serde_json::from_value(layout["motionView"].clone()).unwrap_or_default(),
            range,
            ..Self::default()
        }
    }
}
pub(super) fn points(p: &Project) -> impl Iterator<Item = &Point> {
    let stage = p.selected_stage();
    p.motion_keys().iter().filter(move |k| {
        p.stage_of(k.target)
            .is_ok_and(|s| s.is_none_or(|s| s == stage))
    })
}
pub(super) fn selected(d: &Doc) -> Vec<Point> {
    points(d.editor.project())
        .filter(|k| d.state.motion.selected.contains(&k.id))
        .cloned()
        .collect()
}
const COLLISION: &str = "キーを空いているコマへ移してください。";
fn clear_collision(d: &mut Doc) {
    if d.error == COLLISION {
        d.error.clear();
    }
}
pub(super) fn delete(d: &mut Doc) {
    clear_collision(d);
    let ops = selected(d).iter().map(|k| Op::DropKey(k.id)).collect();
    d.apply_ops(ops);
    d.state.motion.selected.clear()
}
pub(super) fn curve(d: &mut Doc, c: Curve) {
    let p = d.editor.project();
    let mut ops = vec![];
    for k in points(p).filter(|k| interpolates(&k.value)) {
        let keys = p.keys(&k.addr());
        let i = keys.partition_point(|x| x.time.compare(k.time).is_le());
        let Some(next) = keys.get(i) else { continue };
        let left = d.state.motion.selected.contains(&k.id);
        let right = d.state.motion.selected.contains(&next.id);
        if !left && !right {
            continue;
        }
        let mut k = k.clone();
        k.curve = if let Curve::Bezier([a, b]) = c {
            let [u, v] = match k.curve {
                Curve::Bezier(x) => x,
                _ => [[0.33, 0.33], [0.67, 0.67]],
            };
            Curve::Bezier([if left { a } else { u }, if right { b } else { v }])
        } else {
            c
        };
        ops.push(Op::PutKey(k))
    }
    if !ops.is_empty() {
        d.apply_ops(ops)
    }
}
pub(super) fn bounds(p: &Project, keys: &[Point]) -> (f64, f64) {
    keys.iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), k| {
            (lo.min(key_time(p, k)), hi.max(key_time(p, k)))
        })
}
fn named(k: &Point) -> bool {
    k.accent.as_ref().is_some_and(|a| !a.name.is_empty())
}

// 元の列で、動くキーと残るキーの境目だけを調べる。端数のある間隔も保つ。
fn beat_delta(p: &Project, keys: &[Point], delta: f64) -> f64 {
    let f = fps(p);
    let moving: std::collections::BTreeSet<_> = keys.iter().map(|k| k.id).collect();
    let mut frames = (delta * f).round();
    let mut previous: Option<(Addr, f64, bool)> = None;
    for k in points(p) {
        let t = key_time(p, k);
        let moves = moving.contains(&k.id);
        if moves {
            frames = frames.max(-(t * f + 1e-9).floor());
        }
        if let Some((addr, time, moved)) = previous
            && addr == k.addr()
            && moves != moved
        {
            let gap = (((t - time) * f - 1e-9_f64).ceil() - 1.).max(0.);
            frames = if moves {
                frames.max(-gap)
            } else {
                frames.min(gap)
            };
        }
        previous = Some((k.addr(), t, moves));
    }
    // 名前のある時点は、同じ対象の別の列にあっても順序を保つ。
    let anchor = &keys[0];
    let start = key_time(p, anchor);
    for k in points(p).filter(|k| k.target == anchor.target && named(k) && !moving.contains(&k.id))
    {
        let distance = (key_time(p, k) - start) * f;
        let limit = ((distance.abs() - 1e-9).ceil() - 1.).max(0.);
        if distance < 0. {
            frames = frames.max(-limit);
        } else if distance > 0. {
            frames = frames.min(limit);
        }
    }
    frames / f
}

fn tail(p: &Project, k: &Point) -> f64 {
    let speed = p.motion_factor(k.target, "motion.speed");
    let mut end = key_time(p, k);
    if let Some(a) = k.accent.as_ref().filter(|a| !a.muted) {
        let [shake, _, over, _] = a.amounts;
        let mut offset = if shake.unwrap_or_default() != 0. {
            1.
        } else if over.unwrap_or_default() != 0. {
            0.4
        } else {
            0.
        };
        for &(dt, _) in &a.fixes {
            offset = f64::max(offset, dt);
        }
        end += offset / speed;
    }
    end
}

fn motion_end(p: &Project, moved: &[Point]) -> f64 {
    let mut end = if moved.is_empty() {
        points(p).map(|k| tail(p, k)).fold(0., f64::max)
    } else {
        moved.iter().map(|k| tail(p, k)).fold(0., f64::max)
    };
    // 先の節目に結んだ追従も、移した列の末尾まで続く。
    let by_id: std::collections::BTreeMap<_, _> = moved.iter().map(|k| (k.id, k)).collect();
    for k in points(p) {
        let Some(a) = k
            .accent
            .as_ref()
            .filter(|a| !a.muted && a.amounts[3].unwrap_or_default() != 0.)
        else {
            continue;
        };
        let source = a
            .after
            .and_then(|id| points(p).find(|v| v.id == id))
            .unwrap_or(k);
        if let Some(last) = p.keys(&source.addr()).last()
            && let Some(new_last) = by_id
                .get(&last.id)
                .copied()
                .or_else(|| moved.is_empty().then_some(last))
        {
            end = end
                .max((new_last.time.seconds() + 0.1) / p.motion_factor(k.target, "motion.speed"));
        }
    }
    end
}

pub(in crate::ui) fn picture_end(p: &Project) -> f64 {
    use theo_core::eval::dynamics::{HZ, saved};
    let stage = p.selected_stage();
    let f = fps(p);
    // キーと固定した動きは最後のコマを含む。層の終了時刻はその次の境界。
    let mut last = motion_end(p, &[]);
    let mut end = duration(p);
    for layer in p.layers_in(stage) {
        if let Some(Value::Time(t)) = layer.values.get("end") {
            end = end.max(t.seconds());
        }
        if let Some(Value::Time(t)) = layer.values.get("start") {
            last = last.max(t.seconds());
        }
        if let Some(Value::Frames(frames)) = layer.values.get("frames") {
            let start = match layer.values.get("start") {
                Some(Value::Time(t)) => t.seconds(),
                _ => 0.,
            };
            end = end.max(start + frames.iter().map(|(_, t)| t.seconds()).sum::<f64>());
        }
    }
    for kind in [Kind::Object, Kind::Paint, Kind::Cell, Kind::Node] {
        for i in p.items(kind).filter(|i| i.stage.is_none_or(|s| s == stage)) {
            if let Some(Value::Time(t)) = i.values.get("end") {
                end = end.max(t.seconds());
            }
            if let Some(Value::Time(t)) = i.values.get("start") {
                last = last.max(t.seconds());
            }
            last = last.max(saved(i, "bake").len().saturating_sub(1) as f64 / HZ);
            if let Some([_, end]) = saved(i, "fixedRange").first() {
                last = last.max(*end / HZ);
            }
        }
    }
    end.max(((last * f + 1e-9).floor() + 1.) / f)
}

pub(super) fn transform(
    d: &mut Doc,
    mut keys: Vec<Point>,
    delta: f64,
    pivot: Option<f64>,
    copy: bool,
    preview: bool,
    shift: bool,
) {
    clear_collision(d);
    let p = d.editor.project();
    let f = fps(p);
    let beat = !copy && pivot.is_none() && keys.len() == 1 && named(&keys[0]);
    if beat && !shift {
        let target = keys[0].target;
        let start = key_time(p, &keys[0]);
        keys.extend(
            points(p)
                .filter(|k| k.target == target && key_time(p, k) > start)
                .cloned(),
        );
    }
    if !copy && pivot.is_none() {
        loop {
            let n = keys.len();
            for k in points(p) {
                if let Some(parent) = k.accent.as_ref().and_then(|a| a.after)
                    && keys.iter().any(|x| x.id == parent)
                    && !keys.iter().any(|x| x.id == k.id)
                {
                    keys.push(k.clone())
                }
            }
            if n == keys.len() {
                break;
            }
        }
    }
    let delta = if beat {
        beat_delta(p, &keys, delta)
    } else {
        delta
    };
    if beat && delta == 0. {
        d.cancel_preview();
        return;
    }
    let linked = keys
        .iter()
        .any(|k| k.accent.as_ref().is_some_and(|a| a.after.is_some()))
        && pivot.is_none()
        && !copy;
    let moving: Vec<_> = keys.iter().map(|k| k.id).collect();
    let (lo, hi) = bounds(p, &keys);
    let span = if pivot == Some(lo) { hi - lo } else { lo - hi };
    let scale = if pivot.is_some() {
        (1. + delta / span).max(0.)
    } else {
        1.
    };
    let mut taken = std::collections::BTreeSet::new();
    for k in &mut keys {
        let t = key_time(p, k);
        let at = pivot.map_or(t + delta, |a| a + (t - a) * scale);
        let frame = (at * f).round();
        let time = if beat || linked {
            t + (delta * f).round() / f
        } else {
            frame / f
        } * p.motion_factor(k.target, "motion.speed");
        if time < 0.
            || !taken.insert((k.addr(), time.to_bits()))
            || p.keys(&k.addr())
                .iter()
                .any(|x| x.time.seconds() == time && (copy || !moving.contains(&x.id)))
        {
            d.cancel_preview();
            d.error = COLLISION.into();
            return;
        }
        k.time = time.into();
        if copy {
            if let Some(a) = &mut k.accent {
                a.name.clear();
                a.after = None;
            }
            k.id = 0
        }
    }
    keys.sort_by(|a, b| a.time.compare(b.time));
    if delta > 0. {
        keys.reverse()
    }
    let mut ops = vec![];
    if beat && delta > 0. {
        let end = motion_end(p, &keys);
        let len = ((end * f + 1e-9).floor() + 1.) / f;
        if len > duration(p) + 1e-9 {
            ops.push(Op::Set(
                p.selected_stage().at("duration"),
                Value::Time(len.into()),
            ));
        }
    }
    ops.extend(keys.into_iter().map(Op::PutKey));
    if preview {
        d.preview_ops(ops)
    } else {
        d.apply_ops(ops)
    }
}
fn curve_button(ui: &mut Ui, label: &str, curve: &Curve) -> bool {
    let hit = ui.allocate_response(vec2(26., 23.), Sense::click());
    hit.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    if hit.hovered() {
        ui.painter().rect_filled(hit.rect, 3, PANEL);
    }
    let at = |x: f32, y: f32| hit.rect.center() + vec2(16. * x - 8., 7. - 14. * y);
    let path = match curve {
        Curve::Hold => vec![at(0., 0.), at(1., 0.), at(1., 1.)],
        Curve::Bezier([a, b]) => (0..=16)
            .map(|i| {
                let t = i as f32 / 16.;
                let u = 1. - t;
                let axis = |j: usize| 3. * u * t * (u * a[j] as f32 + t * b[j] as f32) + t * t * t;
                at(axis(0), axis(1))
            })
            .collect(),
        Curve::Linear => vec![at(0., 0.), at(1., 1.)],
    };
    ui.painter().add(Shape::line(path, Stroke::new(1.6, DARK)));
    hit.on_hover_text(label).clicked()
}

const BASIC_FIELDS: &[&str] = &[
    "position.x",
    "position.y",
    "position.z",
    "rotation",
    "rotation.x",
    "rotation.y",
    "rotation.z",
    "scale.x",
    "scale.y",
    "scale.z",
    "opacity",
];

pub(in crate::ui) fn additions(d: &mut Doc) -> Vec<(theo_core::Id, &'static str, String)> {
    let available = d.rows();
    let p = d.editor.project();
    let mut items = Vec::new();
    for row in available.iter().filter(|row| row.field.key) {
        for &id in &row.ids {
            let a = id.at(row.field.name);
            if p.keys(&a).is_empty() {
                items.push((id, row.field.name, name(p, &a)));
            }
        }
    }
    items.sort_by_key(|(_, field, _)| {
        BASIC_FIELDS
            .iter()
            .position(|f| f == field)
            .unwrap_or(usize::MAX)
    });
    items
}

pub(in crate::ui) fn add_motion(d: &mut Doc, a: Addr) {
    let available = d.rows();
    start(d, &available, a);
}

pub(super) fn tools(d: &mut Doc, ui: &mut Ui) {
    ui.horizontal(|ui| {
        if d.state.motion.fixed.computing() && ui.button("中止").clicked() {
            fixed::run(d, fixed::Action::Stop);
        }
        ui.menu_button("＋", |ui| {
            ScrollArea::vertical().max_height(300.).show(ui, |ui| {
                for (id, field, label) in additions(d) {
                    if ui.button(label).clicked() {
                        add_motion(d, id.at(field));
                        ui.close();
                        break;
                    }
                }
            });
        })
        .response
        .accessible_name("動きを追加")
        .on_hover_text("動きを追加");
        ui.separator();
        if ui.add(Button::new("節目と姿勢").frame(false)).clicked() {
            d.state.motion.beats = true;
            d.state.motion.graph = 0;
        }
        if points(d.editor.project()).next().is_none() && d.state.motion.copy.is_empty() {
            zoom(d, ui);
            return;
        }
        let selection = selected(d);
        if let [key] = selection.as_slice()
            && key.property == "fixedValue"
            && let Value::Number(mut value) = key.value
        {
            let response = ui
                .add(DragValue::new(&mut value).speed(0.02).prefix("位置 "))
                .accessible_name("キーの位置");
            if response.changed() {
                let mut changed = key.clone();
                changed.value = Value::Number(value);
                let ops = vec![Op::PutKey(changed)];
                if response.dragged() {
                    d.preview_ops(ops)
                } else {
                    d.apply_ops(ops)
                }
            }
        }
        let continuous = selection
            .iter()
            .any(|k| interpolates(&k.value) && d.editor.project().keys(&k.addr()).len() > 1);
        ui.add_enabled_ui(continuous, |ui| {
            let ease = bindings::hint(ui.ctx(), "緩急  ", "ease");
            for (label, c) in curves(&ease) {
                if curve_button(ui, label, &c) {
                    curve(d, c)
                }
            }
        });
        ui.separator();
        ui.add_enabled_ui(!selection.is_empty(), |ui| {
            if ui
                .button("コピー")
                .on_hover_text(bindings::label(ui.ctx(), "copy"))
                .clicked()
            {
                copy_selected(d);
            }
            if ui
                .button("削除")
                .on_hover_text(bindings::label(ui.ctx(), "delete"))
                .clicked()
            {
                delete(d)
            }
        });
        if ui
            .add_enabled(!d.state.motion.copy.is_empty(), Button::new("貼り付け"))
            .on_hover_text(bindings::label(ui.ctx(), "paste"))
            .clicked()
        {
            paste(d)
        }
        ui.separator();
        zoom(d, ui);
    });
}
fn zoom(d: &mut Doc, ui: &mut Ui) {
    let m = &mut d.state.motion;
    m.zoom = m.zoom.max(1.);
    let lens = ui.allocate_response(vec2(18., 23.), Sense::hover());
    let center = lens.rect.center() - vec2(2., 2.);
    let pen = Stroke::new(1.5, DARK);
    ui.painter().circle_stroke(center, 5., pen);
    ui.painter()
        .line_segment([center + vec2(3.5, 3.5), center + vec2(8., 8.)], pen);
    lens.on_hover_text("時間軸を拡大");
    ui.add(
        Slider::new(&mut m.zoom, 1.0..=64.)
            .logarithmic(true)
            .show_value(false),
    )
    .accessible_name("時間軸を拡大")
    .on_hover_text("時間軸を拡大");
    if ui.button("全体").clicked() {
        m.zoom = 1.;
        m.offset = 0.;
    }
}
fn name(p: &Project, a: &Addr) -> String {
    let title = match p.read_value(&a.0.at("name")) {
        Ok(Value::Text(s)) if !s.is_empty() => s,
        _ => format!(
            "{} {}",
            match a.0.0 {
                Kind::Object => "物体",
                Kind::Light => "光",
                Kind::Camera => "カメラ",
                Kind::Layer => "レイヤー",
                Kind::Material => "材質",
                _ => "項目",
            },
            a.0.1
        ),
    };
    format!("{}　{}", title, lookup(a).map_or("値", |f| f.label))
}
fn start(d: &mut Doc, available: &[Row], a: Addr) {
    if let Some(value) = available.iter().find_map(|row| {
        row.ids
            .iter()
            .zip(&row.values)
            .find(|(id, _)| id.at(row.field.name) == a)
            .map(|(_, value)| value.clone())
    }) {
        let op = put(d.editor.project(), a.clone(), value);
        d.apply_ops(vec![op]);
        let keys = d.editor.project().keys(&a);
        if !keys.is_empty() {
            d.state.motion.open = true;
            d.state.motion.selected = keys.iter().map(|k| k.id).collect();
            d.state.motion.reveal = Some(a);
        }
    }
}
pub(super) fn draw(d: &mut Doc, ui: &mut Ui) {
    let available = if points(d.editor.project()).next().is_none() {
        d.rows()
    } else {
        Vec::new()
    };
    let p = d.editor.project();
    let mut rows: Vec<_> = points(p).map(Point::addr).collect();
    rows.dedup();
    if !rows.is_empty()
        && d.state.motion.graph > 0
        && !points(p)
            .any(|k| d.state.motion.selected.contains(&k.id) && p.keys(&k.addr()).len() == 1)
    {
        graph(d, ui);
        return;
    }
    let keyed = rows.len();
    for &field in BASIC_FIELDS {
        if let Some(row) = available
            .iter()
            .find(|row| row.field.key && row.field.name == field)
        {
            for id in &row.ids {
                rows.push(id.at(field));
            }
        }
    }
    let bands = fixed::targets(p);
    rows.splice(0..0, bands.iter().map(|(id, _)| id.at("out")));
    let original = duration(p).max(points(p).map(|k| key_time(p, k)).fold(0., f64::max));
    let total = original.max(duration(timeline(d)));
    let f = fps(p);
    let m = &mut d.state.motion;
    let (r, res) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let left = r.left() + 175.;
    let w = (r.right() - left - 12.).max(1.);
    if res.dragged_by(PointerButton::Secondary) {
        m.offset -= res.drag_delta().x;
    }
    m.offset = m.offset.clamp(0., w * (m.zoom.max(1.) - 1.));
    let px = w * m.zoom.max(1.) / total as f32;
    let drag_px = w * m.zoom.max(1.) / original as f32;
    let reveal = m.reveal.take();
    if reveal.is_some() {
        let now = p.workspace.time as f32 * px;
        if now < m.offset || now > m.offset + w {
            m.offset = (now - w / 2.).clamp(0., w * (m.zoom.max(1.) - 1.));
        }
    }
    let origin = left - m.offset;
    let x = |t: f64| origin + t as f32 * px;
    let painter = ui.painter_at(r);
    let body = Rect::from_min_max(pos2(left - 8., r.top()), r.max);
    let g = ui.painter_at(body);
    if let Some([start, end]) = m.range.filter(|[_, end]| *end <= duration(p)) {
        let band = Rect::from_min_max(pos2(x(start), r.top()), pos2(x(end), r.bottom()));
        g.rect_filled(band, 0, DARK.linear_multiply(0.07));
        g.hline(band.x_range(), r.top() + 1., Stroke::new(2., DARK));
    }
    let font = FontId::proportional(12.);
    let y = r.top() + 21.;
    let step = (total / (w / 70.) as f64 / m.zoom.max(1.) as f64 * f)
        .ceil()
        .max(1.)
        / f;
    for i in 0..=(w / 60.) as usize + 2 {
        let t = ((m.offset / px) as f64 / step).ceil() * step + i as f64 * step;
        if t > total || x(t) > r.right() - 38. {
            break;
        }
        let xx = x(t);
        g.vline(xx, r.y_range(), Stroke::new(1., PANEL));
        g.text(
            pos2(xx + 3., r.top()),
            Align2::LEFT_TOP,
            format!("{t:.2}"),
            font.clone(),
            DARK,
        );
    }
    let mut hits = vec![];
    let mut names = vec![];

    let scroll_id = res.id.with("rows");
    let mut scroll = ui.data(|s| s.get_temp::<f32>(scroll_id).unwrap_or(0.));
    if let Some(i) = reveal.and_then(|a| rows.iter().position(|row| *row == a)) {
        let top = i as f32 * 25.;
        scroll = scroll.min(top).max(top + 25. - (r.bottom() - y));
    }
    if res.hovered() {
        scroll -= ui.input(|i| i.smooth_scroll_delta.y)
    }
    scroll = scroll.clamp(0., (rows.len() as f32 * 25. - r.height() + 21.).max(0.));
    ui.data_mut(|s| s.insert_temp(scroll_id, scroll));
    let mut clip = r;
    clip.min.y = y;
    let labels = painter.with_clip_rect(clip);
    let tracks = g.with_clip_rect(clip.intersect(body));
    let cursor = x(p.workspace.time);
    g.vline(cursor, y..=r.bottom(), Stroke::new(1.5, DARK));
    let moving_beat = match &d.state.motion.drag {
        Some(Drag::Beat(_, id)) => Some(*id),
        _ => None,
    };
    let mut select = None;
    let mut start_key = None;
    let mut command = None;
    for (i, a) in rows.iter().enumerate() {
        let cy = y + i as f32 * 25. + 12. - scroll;
        if cy < y - 12. || cy > r.bottom() + 12. {
            continue;
        }
        labels.hline(r.x_range(), cy - 12., Stroke::new(1., PANEL));
        if let Some((id, label)) = bands.get(i) {
            labels
                .with_clip_rect(
                    clip.intersect(Rect::from_min_max(r.min, pos2(left - 10., r.bottom()))),
                )
                .text(
                    pos2(r.left() + 25., cy),
                    Align2::LEFT_CENTER,
                    label,
                    font.clone(),
                    DARK,
                );
            let rect =
                Rect::from_min_max(pos2(left, cy - 8.), pos2(left + w, cy + 8.)).intersect(clip);
            if rect.is_positive() {
                command = command.or_else(|| {
                    fixed::Band {
                        p,
                        revision: d.revision,
                        label,
                        id: *id,
                        rect,
                        origin,
                        px,
                    }
                    .show(ui, &mut d.state.motion.fixed)
                });
            }
            continue;
        }
        let i = i - bands.len();
        if i >= keyed && cy >= y && cy <= r.bottom() {
            let rect = Rect::from_center_size(pos2(r.left() + 12., cy), vec2(23., 23.));
            let hit = ui.interact(
                rect.intersect(clip),
                res.id.with(("record", i)),
                Sense::click(),
            );
            let title = format!("{}にキーを追加", lookup(a).map_or("値", |f| f.label));
            hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, &title));
            labels.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "◇",
                font.clone(),
                DARK,
            );
            if hit.on_hover_text(title).clicked() {
                start_key = Some(a.clone());
            }
        }
        let label = name(p, a);
        labels
            .with_clip_rect(clip.intersect(Rect::from_min_max(r.min, pos2(left - 10., r.bottom()))))
            .text(
                pos2(r.left() + 25., cy),
                Align2::LEFT_CENTER,
                &label,
                font.clone(),
                if i < keyed {
                    DARK
                } else {
                    DARK.linear_multiply(0.62)
                },
            );
        if res.clicked()
            && res
                .interact_pointer_pos()
                .is_some_and(|q| q.x < left - 8. && (q.y - cy).abs() < 12.)
        {
            select = Some(a.0)
        }
        let keys = timeline(d).keys(a);
        let grabbed = moving_beat.and_then(|id| keys.iter().position(|k| k.id == id));
        let mut label_end = body.left();
        for (index, k) in keys.iter().enumerate() {
            let c = pos2(x(key_time(p, k)), cy);
            if !body.contains(c) {
                continue;
            }
            hits.push((k.id, c));
            if let Some(ac) = &k.accent {
                if !ac.name.is_empty() {
                    let text = tracks.layout_no_wrap(ac.name.clone(), font.clone(), DARK);
                    let width = text.size().x;
                    let prev = index
                        .checked_sub(1)
                        .map_or(body.left(), |i| x(key_time(p, &keys[i])) + 10.);
                    let next = keys
                        .get(index + 1)
                        .map_or(body.right(), |k| x(key_time(p, k)) - 10.);
                    let before = c.x - 10. - width;
                    let after = c.x + 10.;
                    let fits_left = before >= prev.max(label_end);
                    let fits_right = after + width <= next.min(body.right());
                    // 引いている印の左に名前を置き、矢印と現在位置の線を避ける。
                    let prefer_left = grabbed.is_some_and(|i| index <= i)
                        || (after..=after + width).contains(&cursor);
                    let left_edge = if fits_left && (prefer_left || !fits_right) {
                        Some(before)
                    } else if fits_right {
                        Some(after)
                    } else {
                        None
                    };
                    if let Some(start) = left_edge {
                        let rect =
                            Rect::from_min_size(pos2(start, cy - text.size().y * 0.5), text.size());
                        names.push((k.id, rect.intersect(clip)));

                        tracks.rect_filled(rect.expand(1.), 2, PAPER);
                        tracks.galley(rect.min, text, DARK);
                        label_end = rect.right() + 4.;
                    } else if grabbed == Some(index)
                        || res.hover_pos().is_some_and(|q| q.distance(c) < 9.)
                    {
                        painter
                            .with_clip_rect(Rect::from_min_max(r.min, pos2(left - 8., y)))
                            .galley(r.min + vec2(5., 2.), text, DARK);
                        if width > left - r.left() - 13. {
                            res.clone().on_hover_text_at_pointer(ac.name.as_str());
                        }
                    }
                }
                if ac.after.is_some() {
                    tracks.circle_stroke(c, 9., Stroke::new(1.5, RED));
                }
            }
            let color = if d.state.motion.selected.contains(&k.id) {
                RED
            } else {
                DARK
            };
            tracks.add(Shape::convex_polygon(
                vec![
                    c - vec2(6., 0.),
                    c - vec2(0., 7.),
                    c + vec2(6., 0.),
                    c + vec2(0., 7.),
                ],
                color,
                Stroke::NONE,
            ));
        }
    }
    #[cfg(test)]
    {
        d.state.motion.beat_label = names
            .iter()
            .find(|(id, _)| d.state.motion.selected.contains(id))
            .map(|(_, rect)| rect.center());
    }
    if let Some(action) = command {
        fixed::run(d, action);
        ui.ctx().request_repaint();
        return;
    }
    let (lo, hi) = bounds(p, &selected(d));
    // 秒数にかからない位置に置き、伸縮の取っ手と重なるときは取っ手を優先する。
    if lo >= hi || [lo, hi].iter().all(|&t| (x(t) - cursor).abs() >= 8.) {
        g.circle_filled(pos2(cursor, y - 3.), 3., DARK);
    }
    if lo < hi {
        for t in [lo, hi] {
            g.rect_filled(
                Rect::from_center_size(pos2(x(t), y - 3.), vec2(8., 7.)),
                1,
                RED,
            );
        }
    }
    let menu_key = res.id.with("curve-key");
    if res.secondary_clicked() {
        let id = res.interact_pointer_pos().and_then(|q| {
            hits.iter()
                .find(|(_, c)| clip.contains(q) && c.distance(q) < 9.)
                .map(|v| v.0)
        });
        ui.data_mut(|data| data.insert_temp(menu_key, id));
    }
    if let Some(id) = ui
        .data(|data| data.get_temp::<Option<u64>>(menu_key))
        .flatten()
        && points(p).any(|k| k.id == id)
    {
        let mut choice = None;
        res.context_menu(|ui| {
            let ease = bindings::hint(ui.ctx(), "緩急  ", "ease");
            for (name, shape) in curves(&ease) {
                if ui.button(name).clicked() {
                    choice = Some(shape);
                    ui.close();
                }
            }
        });
        if let Some(shape) = choice {
            if !d.state.motion.selected.contains(&id) {
                d.state.motion.selected = vec![id];
            }
            curve(d, shape);
            return;
        }
    }
    if let Some(a) = start_key {
        start(d, &available, a);
        return;
    }
    if let Some(id) = select {
        d.select([id]);
        return;
    }
    let m = &mut d.state.motion;
    if res.drag_stopped() || ui.input(|i| !i.focused || i.key_pressed(Key::Escape)) {
        m.drag = None
    }
    let Some(q) = res.interact_pointer_pos() else {
        return;
    };
    if res.clicked() || res.drag_started_by(PointerButton::Primary) {
        let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(q);
        let mods = ui.input(|i| i.modifiers);
        let hit = hits
            .iter()
            .filter(|(_, c)| clip.contains(start) && c.distance(start) < 9.)
            .min_by(|(_, a), (_, b)| a.distance(start).total_cmp(&b.distance(start)))
            .map(|v| v.0)
            .or_else(|| names.iter().find(|(_, r)| r.contains(start)).map(|v| v.0));
        let edge = [(lo, hi), (hi, lo)].into_iter().find(|(t, _)| {
            hit.is_none()
                && lo < hi
                && (x(*t) - start.x).abs() < 7.
                && (start.y - y + 3.).abs() < 6.
        });
        m.drag = Some(if let Some((_, pivot)) = edge {
            Drag::Move(start, Some(pivot), false)
        } else if hit.is_none() && start.y < y {
            Drag::Scrub
        } else if let Some(id) = hit
            && !res.clicked()
            && !mods.alt
            && points(p).any(|k| k.id == id && named(k))
        {
            if m.selected.len() <= 1 {
                m.selected = vec![id];
            }
            Drag::Beat(start, id)
        } else if let Some(id) = hit {
            if !m.selected.contains(&id) {
                if !mods.shift {
                    m.selected.clear()
                }
                m.selected.push(id)
            } else if mods.shift && res.clicked() {
                m.selected.retain(|x| *x != id)
            } else if res.clicked() {
                m.selected = vec![id]
            }
            Drag::Move(start, None, mods.alt)
        } else {
            if !mods.shift {
                m.selected.clear()
            }
            Drag::Box(start, m.selected.clone())
        });
    }
    if res.dragged_by(PointerButton::Primary) || res.clicked() {
        match &m.drag {
            Some(Drag::Scrub) => seek(d, (((q.x - origin) / px) as f64 * f).round() / f),
            Some(Drag::Box(start, old)) => {
                let area = Rect::from_two_pos(*start, q);
                g.rect_filled(area, 0, RED.gamma_multiply(0.14));
                m.selected = old.clone();
                for (id, c) in hits {
                    if area.contains(c) && !m.selected.contains(&id) {
                        m.selected.push(id)
                    }
                }
            }
            Some(Drag::Beat(start, id)) => {
                let delta = ((q.x - start.x) / drag_px) as f64;
                let key = points(p).find(|k| k.id == *id).cloned();
                if let Some(key) = key {
                    transform(
                        d,
                        vec![key],
                        delta,
                        None,
                        false,
                        true,
                        ui.input(|i| i.modifiers.shift),
                    );
                }
            }
            Some(Drag::Move(start, pivot, copy)) if !res.clicked() => {
                let args = (((q.x - start.x) / drag_px) as f64, *pivot, *copy);
                transform(
                    d,
                    selected(d),
                    args.0,
                    args.1,
                    args.2,
                    true,
                    ui.input(|i| i.modifiers.shift),
                )
            }
            _ => {}
        }
    }
}

fn interpolates(value: &Value) -> bool {
    matches!(
        value,
        Value::Number(_) | Value::Vec2(_) | Value::Vec3(_) | Value::Color(_)
    )
}

fn graph(d: &mut Doc, ui: &mut Ui) {
    let p = timeline(d);
    let Some(k) = points(p).find(|k| d.state.motion.selected.contains(&k.id)) else {
        if ui.button("時間軸でキーを選ぶ").clicked() {
            d.state.motion.graph = 0;
        }
        return;
    };
    let keys = p.keys(&k.addr());
    if keys.len() < 2 {
        return;
    }
    let index = keys
        .iter()
        .position(|v| v.id == k.id)
        .unwrap()
        .min(keys.len() - 2);
    let mut start = keys[index].clone();
    let end = &keys[index + 1];
    let speed = d.state.motion.graph == 2;
    let mut h = match start.curve {
        Curve::Bezier(h) => h,
        _ => [[0.33, 0.33], [0.67, 0.67]],
    };
    let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    let mut plot = rect.shrink2(vec2(22., 14.));
    plot.min.y += 9.;
    let g = ui.painter_at(rect);
    g.rect_filled(rect, 3, WHITE);
    for n in 0..=4 {
        g.hline(
            plot.x_range(),
            plot.top() + plot.height() * n as f32 / 4.,
            Stroke::new(1., PANEL),
        );
    }
    let at = |x: f64, y: f64| {
        pos2(
            plot.left() + plot.width() * x as f32,
            plot.bottom() - plot.height() * y as f32,
        )
    };
    let coord = |t: f64, i: usize| {
        let u = 1. - t;
        let a = h[0][i];
        let b = h[1][i];
        (
            3. * u * u * t * a + 3. * u * t * t * b + t * t * t,
            3. * (u * u * a + 2. * u * t * (b - a) + t * t * (1. - b)),
        )
    };
    let discrete = !interpolates(&start.value);
    let line = if discrete || start.curve == Curve::Hold {
        vec![at(0., 0.), at(1., 0.), at(1., 1.)]
    } else {
        (0..=160)
            .map(|i| {
                let t = i as f64 / 160.;
                let (x, dx) = coord(t, 0);
                let (y, dy) = coord(t, 1);
                at(x, if speed { dy / (3. * dx.max(0.001)) } else { y })
            })
            .collect()
    };
    g.add(Shape::line(line, Stroke::new(2.5, DARK)));
    g.text(
        rect.left_top() + vec2(6., 2.),
        Align2::LEFT_TOP,
        format!(
            "{}　{:.2} → {:.2} 秒{}",
            name(p, &k.addr()),
            key_time(p, &start),
            key_time(p, end),
            if discrete {
                "　切り替え"
            } else if speed {
                "　平均の速さを1とした倍率（上端は3倍）"
            } else {
                ""
            }
        ),
        FontId::proportional(12.),
        DARK,
    );
    if discrete || speed || start.curve == Curve::Hold {
        return;
    }
    for i in 0..2 {
        let c = at(h[i][0], h[i][1]);
        g.line_segment([at(i as f64, i as f64), c], Stroke::new(1., RED));
        g.circle_filled(c, 5., RED);
        let r = ui.interact(
            Rect::from_center_size(c, vec2(20., 20.)),
            ui.scope_id().with(("handle", i)),
            Sense::drag(),
        );
        if r.dragged()
            && let Some(q) = r.interact_pointer_pos()
        {
            let x = ((q.x - plot.left()) / plot.width()).clamp(0., 1.) as f64;
            h[i] = [
                if i == 0 {
                    x.min(h[1][0])
                } else {
                    x.max(h[0][0])
                },
                ((plot.bottom() - q.y) / plot.height()).clamp(0., 1.) as f64,
            ];
            start.curve = Curve::Bezier(h);
            d.preview_ops(vec![Op::PutKey(start)]);
            return;
        }
    }
}
pub(super) fn copy_selected(d: &mut Doc) -> bool {
    let keys = selected(d);
    if keys.is_empty() {
        return false;
    }
    d.state.motion.copy = keys;
    true
}
pub(super) fn paste(d: &mut Doc) {
    let keys = d.state.motion.copy.clone();
    let delta = d.editor.project().workspace.time - bounds(d.editor.project(), &keys).0;
    transform(d, keys, delta, None, true, false, false)
}

fn curves(ease: &str) -> impl IntoIterator<Item = (&str, Curve)> {
    [
        ("保持", Curve::Hold),
        ("直線", Curve::Linear),
        (ease, EASE),
        ("ゆっくり出る", Curve::Bezier([[0.42, 0.], [1., 1.]])),
        ("ゆっくり止まる", Curve::Bezier([[0., 0.], [0.58, 1.]])),
    ]
}
pub(super) fn curve_choices(d: &Doc, out: &mut commands::Choices) {
    if !selected(d)
        .iter()
        .any(|k| interpolates(&k.value) && d.editor.project().keys(&k.addr()).len() > 1)
    {
        return;
    }
    for (name, shape) in curves("緩急") {
        if name == "緩急" {
            continue;
        }
        out.selected(
            &format!("緩急　{name}"),
            "easing interpolation",
            move |d| curve(d, shape),
        );
    }
}
