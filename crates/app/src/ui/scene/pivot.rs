use super::*;

pub(super) fn mode(p: &Project, ids: &[Obj]) -> &'static str {
    for name in ["placed", "each"] {
        if !ids.is_empty() && ids.iter().all(|id| matches!(p.read_value(&id.at("pivot.mode")), Ok(Value::Choice(s)) if s == name)) {
            return name;
        }
    }
    "center"
}
pub(super) fn set_mode(id: Obj, name: &str) -> Op {
    Op::Set(id.at("pivot.mode"), Value::Choice(name.into()))
}
fn local(p: &Project, id: Obj) -> Option<Vec3> {
    let n = |k| {
        p.read_value(&id.at(k))
            .ok()?
            .number()
            .ok()
            .map(|v| v as f32)
    };
    Some(Vec3::new(
        n("pivot.x")?,
        n("pivot.y")?,
        n("pivot.z").unwrap_or_default(),
    ))
}
pub(super) fn placed(p: &Project, f: &theo_core::Frame, ids: &[Obj]) -> Option<Vec3> {
    let sum = ids.iter().try_fold(Vec3::ZERO, |sum, &id| {
        Some(sum + world(f, id).transform_point3(local(p, id)?))
    })?;
    Some(sum / ids.len().max(1) as f32)
}
const MODES: [(&str, &str); 3] = [
    ("center", "共通の中心"),
    ("each", "各原点"),
    ("placed", "指定した点"),
];
pub(super) fn choices(d: &Doc, out: &mut commands::Choices, ids: &[Obj]) {
    let current = mode(d.displayed(), ids);
    for (name, label) in MODES {
        if name == current
            || name == "placed" && !ids.iter().all(|&id| local(d.displayed(), id).is_some())
        {
            continue;
        }
        let ids = ids.to_vec();
        out.selected(label, "回す 大きさ 軸 支点 pivot", move |d| {
            d.apply_ops(ids.iter().map(|&id| set_mode(id, name)).collect())
        });
    }
}
pub(in crate::ui) fn switch(d: &mut Doc, ui: &mut Ui, ids: &[Obj]) {
    let current = mode(d.displayed(), ids);
    let saved = ids.iter().all(|&id| local(d.displayed(), id).is_some());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.;
        ui.spacing_mut().button_padding.x = 4.;
        for (name, label) in MODES {
            // 一つだけなら、共通の中心と同じになる。
            if name == "each" && ids.len() == 1 && current != name {
                continue;
            }
            if ui
                .add_enabled(
                    name != "placed" || saved,
                    Button::new(label)
                        .selected(current == name)
                        .corner_radius(0),
                )
                .clicked()
                && current != name
            {
                d.apply_ops(ids.iter().map(|&id| set_mode(id, name)).collect());
            }
        }
    });
}
pub(super) fn mark(p: &Painter, o: Pos2) {
    p.circle_filled(o, 6., Color32::WHITE);
    p.circle_stroke(o, 6., (1.5, Color32::BLACK));
    p.circle_filled(o, 3., RED);
}

pub(in crate::ui) fn layers(d: &Doc) -> Option<Vec<Obj>> {
    let ids = d.selection();
    let p = d.displayed();
    (!ids.is_empty()
        && ids.iter().all(|&id| {
            id.0 == Kind::Layer
                && p.layer(id).is_ok_and(|l| {
                    !l.fixed
                        && (l.is_gradient()
                            || matches!(l.content, Content::Raster | Content::Vector(_)))
                        && !l.values.contains_key("mechanism")
                        && !l.values.contains_key("part_layer")
                        && !p.items(Kind::Paint).any(|i| i.link("layer") == Some(id))
                })
        }))
    .then_some(ids)
}

struct Drawing {
    id: Obj,
    origin: Vec2,
    scale: Vec2,
    angle: f64,
    start: f64,
    pivot: Vec2,
    /// 絵の上で、回す時に動かさない点。
    hold: Vec2,
    /// 支点をそこへ移してよい。回転や大きさの動きを付けた後は、元の支点を保つ。
    free: bool,
}
/// 支点から見た、作品の中央だった点のずれ。
fn swing(v: Vec2, scale: Vec2, turn: f64) -> Vec2 {
    v - rotate(v * scale, turn)
}
fn rotate(v: Vec2, degrees: f64) -> Vec2 {
    let (s, c) = degrees.to_radians().sin_cos();
    vec2(
        c as f32 * v.x - s as f32 * v.y,
        s as f32 * v.x + c as f32 * v.y,
    )
}
impl Drawing {
    fn read(p: &Project, f: &theo_core::Frame, id: Obj) -> Self {
        let n = |k: &str, fallback| {
            f.values
                .get(&id.at(k))
                .and_then(|v| v.value.number().ok())
                .unwrap_or(fallback)
        };
        let angle = n("rotation", 0.);
        let start = n("pivot.rotation", angle);
        let scale = vec2(n("scale.x", 1.) as f32, n("scale.y", 1.) as f32);
        let stored = p
            .layer(id)
            .ok()
            .and_then(theo_core::drawing::pivot)
            .map(|[x, y]| vec2(x as f32, y as f32));
        let pivot = stored.unwrap_or_default();
        Self {
            id,
            angle,
            start,
            origin: vec2(n("position.x", 0.) as f32, n("position.y", 0.) as f32)
                + swing(pivot, scale, angle - start),
            scale,
            pivot,
            hold: pivot,
            free: stored.is_none()
                || ["rotation", "scale.x", "scale.y"]
                    .iter()
                    .all(|k| p.keys(&id.at(k)).is_empty()),
        }
    }
    /// 自分で点を決めていなければ、描いた物の中央で回す。
    fn grip(p: &Project, f: &theo_core::Frame, id: Obj, active: &str) -> Self {
        let mut b = Self::read(p, f, id);
        if active != "placed"
            && b.free
            && let Ok(l) = p.layer(id)
            && let Some(c) = super::super::arrange::middle(p, l)
        {
            let (w, h) = p.size();
            b.hold = c.to_vec2() - vec2(w as f32, h as f32) * 0.5;
        }
        b
    }
    fn map(&self, v: Vec2) -> Vec2 {
        self.origin + rotate(v * self.scale, self.angle - self.start)
    }
    fn change(&self, p: &Project, pivot: Vec2, angle: f64, scale: Vec2) -> Vec<Op> {
        if (angle, scale) == (self.angle, self.scale) {
            return vec![];
        }
        let v = rotate(pivot - self.origin, self.start - self.angle) / self.scale;
        if self.free && (v - self.pivot).length() > 0.001 {
            let mut ops = self.place(p, pivot);
            for (k, old, new) in [
                ("rotation", self.angle, angle),
                ("scale.x", self.scale.x as f64, scale.x as f64),
                ("scale.y", self.scale.y as f64, scale.y as f64),
            ] {
                if old != new {
                    ops.push(Op::Set(self.id.at(k), Value::Number(new)));
                }
            }
            return ops;
        }
        let local = rotate(pivot - self.origin, self.start - self.angle) / self.scale;
        let origin = pivot - rotate(local * scale, angle - self.start);
        // 記録するのは支点の位置。支点で回す間は動かないので、途中のコマでも支点がずれない。
        let place =
            |origin: Vec2, scale, angle| origin - swing(self.pivot, scale, angle - self.start);
        let old = place(self.origin, self.scale, self.angle);
        let new = place(origin, scale, angle);
        let new = if (new - old).length() < 0.001 {
            old
        } else {
            new
        };
        let mut ops = vec![];
        for (k, old, new) in [
            ("rotation", self.angle, angle),
            ("scale.x", self.scale.x as f64, scale.x as f64),
            ("scale.y", self.scale.y as f64, scale.y as f64),
            ("position.x", old.x as f64, new.x as f64),
            ("position.y", old.y as f64, new.y as f64),
        ] {
            if old != new {
                ops.push(Op::Set(self.id.at(k), Value::Number(new)));
            }
        }
        if !ops.is_empty() {
            ops.push(Op::Set(
                self.id.at("pivot.rotation"),
                Value::Number(self.start),
            ));
        }
        ops
    }
}

impl Drawing {
    /// 支点を置き直す。今のコマの絵は動かさない。
    fn place(&self, p: &Project, target: Vec2) -> Vec<Op> {
        let turn = self.angle - self.start;
        let v = rotate(target - self.origin, -turn) / self.scale;
        let shift = swing(self.pivot, self.scale, turn) - swing(v, self.scale, turn);
        let mut ops = vec![
            Op::Set(self.id.at("pivot.x"), Value::Number(v.x as f64)),
            Op::Set(self.id.at("pivot.y"), Value::Number(v.y as f64)),
            Op::Set(self.id.at("pivot.rotation"), Value::Number(self.start)),
        ];
        for (name, shift) in [("position.x", shift.x), ("position.y", shift.y)] {
            if shift.abs() < 0.001 {
                continue;
            }
            let a = self.id.at(name);
            if p.keys(&a).is_empty() {
                let base = p.read_value(&a).ok().and_then(|v| v.number().ok());
                ops.push(Op::Set(a, Value::Number(base.unwrap_or(0.) + shift as f64)));
                continue;
            }
            for key in p.keys(&a) {
                let mut key = key.clone();
                if let Value::Number(n) = &mut key.value {
                    *n += shift as f64;
                }
                ops.push(Op::PutKey(key));
            }
        }
        ops
    }
}

pub(in crate::ui) struct LayerDrag {
    base: Vec<Drawing>,
    center: Vec2,
    start: Pos2,
    placing: bool,
}

pub(in crate::ui) fn canvas(d: &mut Doc, ui: &Ui, response: &Response, image: Rect) -> bool {
    let Some(tool) = d.state.scene.layer_mode else {
        return false;
    };
    let Some(ids) = layers(d) else { return false };
    let p = d.displayed();
    let mut cache = Default::default();
    let Ok(f) = theo_core::evaluate(p, p.selected_stage(), p.workspace.time.into(), &mut cache)
    else {
        return true;
    };
    let zoom = image.width() / p.size().0 as f32;
    let active = mode(p, &ids);
    let base: Vec<_> = ids
        .iter()
        .map(|&id| Drawing::grip(p, f, id, active))
        .collect();
    let center = layer_center(&base);
    let Ok(layer) = p.layer(ids[0]) else {
        return false;
    };
    let Some(map) = render::scene::surface::follow::projection(p, layer) else {
        return true;
    };
    let half = image.size() / (2. * zoom);
    let xy = map.screen(<[f32; 2]>::from(center + half).map(f64::from));
    if !map.visible(xy) && d.state.scene.layer_drag.is_none() {
        return true;
    }
    let o = image.min + Vec2::from(xy.map(|v| v as f32)) * zoom;
    let paint = ui.painter_at(response.rect);
    mark(&paint, o);
    let end = o + vec2(54., 0.);
    if tool == 1 {
        paint.circle_stroke(o, 54., (1.5, AXES[2]));
    } else {
        paint.line_segment([o, end], (1.5, AXES[2]));
        paint.rect_filled(Rect::from_center_size(end, Vec2::splat(8.)), 0., AXES[2]);
    }
    let Some(q) = response.interact_pointer_pos() else {
        return true;
    };
    if response.drag_started_by(PointerButton::Primary) {
        let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(q);
        let placing = start.distance(o) < 8.;
        let hit = if tool == 1 {
            (start.distance(o) - 54.).abs() < 6.
        } else {
            start.distance(end) < 8.
        };
        if (placing || hit)
            && map.visible(<[f32; 2]>::from((start - image.min) / zoom).map(f64::from))
            && base.iter().all(|b| b.scale.x != 0. && b.scale.y != 0.)
        {
            d.state.scene.layer_drag = Some(LayerDrag {
                base,
                center,
                start,
                placing,
            });
        }
    }
    if let Some(drag) = &d.state.scene.layer_drag {
        let mut ops = vec![];
        let p = d.displayed();
        if drag.placing {
            let cursor = Vec2::from(
                map.local(<[f32; 2]>::from((q - image.min) / zoom).map(f64::from))
                    .map(|v| v as f32),
            ) - half;
            let mut target = cursor;
            let mut distance = 7. / zoom;
            let mut snap = |v: Vec2| {
                let gap = (v - cursor).length();
                if gap < distance {
                    distance = gap;
                    target = v;
                }
            };

            for l in p.layers_in(p.selected_stage()).filter(|l| l.visible) {
                let b = Drawing::read(p, f, l.uid());
                snap(b.map(b.pivot));
                for x in [-half.x, 0., half.x] {
                    for y in [-half.y, 0., half.y] {
                        snap(b.map(vec2(x, y)));
                    }
                }
                if let Content::Vector(lines) = &l.content {
                    for line in lines {
                        for pt in &line.points {
                            snap(b.map(vec2(pt.xy[0] as f32, pt.xy[1] as f32) - half));
                        }
                    }
                }
            }
            for b in &drag.base {
                ops.push(set_mode(b.id, "placed"));
                ops.extend(b.place(d.editor.project(), target));
            }
            d.preview_ops(ops);
        } else {
            let delta = q - drag.start;
            let mut amount = delta.x - delta.y;
            if ui.input(|i| i.modifiers.ctrl) {
                let step = if tool == 1 { 15. } else { 10. };
                amount = (amount / step).round() * step;
            }
            for b in &drag.base {
                let anchor = if active == "each" {
                    b.map(b.hold)
                } else {
                    drag.center
                };
                let (angle, scale) = if tool == 1 {
                    (b.angle + amount as f64, b.scale)
                } else {
                    (b.angle, b.scale * (1. + amount / 100.).max(0.01))
                };
                ops.extend(b.change(d.editor.project(), anchor, angle, scale));
            }
            if ops.is_empty() {
                d.cancel_preview();
            } else if let Some(ops) = super::super::motion::transform(d, ops) {
                d.preview_ops(ops);
            }
        }
    }
    if response.drag_stopped() && d.state.scene.layer_drag.take().is_some() {
        d.commit_preview();
    }
    true
}

fn layer_center(base: &[Drawing]) -> Vec2 {
    base.iter()
        .map(|b| b.map(b.hold))
        .fold(Vec2::ZERO, |a, b| a + b)
        / base.len() as f32
}

// 数値欄のドラッグも、押した時点の絵から毎回計算する。
pub(in crate::ui) fn numeric(d: &Doc, ids: &[Obj], ops: &[Op]) -> Option<Vec<Op>> {
    let p = d.editor.project();
    let active = mode(p, ids);
    let mut cache = Default::default();
    let f = theo_core::evaluate(p, p.selected_stage(), p.workspace.time.into(), &mut cache).ok()?;
    let mut result = vec![];
    let mut center = None;
    let mut shared = None;
    for op in ops {
        let Op::Set(a, Value::Number(value)) = op else {
            return None;
        };
        let id = a.0;
        if id.0 == Kind::Layer {
            if center.is_none() {
                layers(d)?;
                let base: Vec<_> = ids
                    .iter()
                    .map(|&i| Drawing::grip(p, f, i, active))
                    .collect();
                center = Some(layer_center(&base));
            }
            let b = Drawing::grip(p, f, id, active);
            if b.scale.x == 0. || b.scale.y == 0. {
                return None;
            }
            let anchor = if active == "each" {
                b.map(b.hold)
            } else {
                center?
            };
            let mut scale = b.scale;
            let mut angle = b.angle;
            match a.1.as_str() {
                "rotation" => angle = *value,
                "scale.x" => scale.x = *value as f32,
                "scale.y" => scale.y = *value as f32,
                _ => return None,
            }
            result.extend(b.change(p, anchor, angle, scale));
        } else if id.0 == Kind::Object && active == "placed" {
            if shared.is_none() {
                shared = Some(placed(p, f, ids)?);
            }
            let inv = parent(p, id).map_or(Mat4::IDENTITY, |up| world(f, up).inverse());
            let before = inv * world(f, id);
            let anchor = inv.transform_point3(shared?);
            let v = if ids.len() == 1 {
                local(p, id)?
            } else {
                before.inverse().transform_point3(anchor)
            };
            if !v.is_finite() {
                return None;
            }
            let read = |keys: [&str; 3]| {
                Vec3::from_array(keys.map(|k| {
                    if k == a.1 {
                        *value as f32
                    } else {
                        f.values
                            .get(&id.at(k))
                            .and_then(|r| r.value.number().ok())
                            .unwrap_or(1.) as f32
                    }
                }))
            };
            let angles = read(ROT) * std::f32::consts::PI / 180.;
            let rot = Quat::from_euler(EulerRot::ZYX, angles.z, angles.y, angles.x);
            let next = anchor - rot * (read(SCALE) * v);
            result.push(op.clone());
            for (i, k) in POS.into_iter().enumerate() {
                if (next[i] - before.w_axis[i]).abs() > 1e-6 {
                    result.push(Op::Set(id.at(k), Value::Number(next[i] as f64)));
                }
            }
        } else {
            return None;
        }
    }
    Some(result)
}
