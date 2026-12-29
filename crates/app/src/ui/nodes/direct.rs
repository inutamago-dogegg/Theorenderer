use super::*;
use theo_core::{Frame as Stage, placement::CopyPose};

pub(super) fn adjustment(
    d: &Doc,
    f: &Stage,
    node: Obj,
    slot: i64,
    changes: Vec<(&str, Value)>,
) -> Vec<Op> {
    if let Some(&id) = placement::fixes(f, node).get(&slot)
        && d.editor.project().item(id).is_ok()
    {
        changes
            .into_iter()
            .map(|(k, v)| Op::Set(id.at(k), v))
            .collect()
    } else {
        let mut item = Item::new(d.editor.project().next_id(Kind::Node), Some(f.stage))
            .with("op", Value::Choice("adjust".into()))
            .with("element", Value::Element(node, slot.to_string()));
        for (k, v) in changes {
            item = item.with(k, v)
        }
        vec![Op::Create(item)]
    }
}

pub(super) struct Selection {
    pub key: Id,
    pub id: Obj,
    pub slot: i64,
    pub poses: Vec<CopyPose>,
    pub cache: theo_core::Cache,
}
impl Selection {
    pub fn interact(&self, d: &mut Doc, ui: &Ui, response: &Response, image: Rect) {
        let f = self.cache.last().unwrap();
        let (w, h) = d.displayed().size();
        let scale = image.width() / w as f32;
        if scale <= 0. {
            return;
        }
        let id = self.id;
        let key = self.key;
        let projection = render::scene::projection_for(f, id, w, h);
        let origin = vec2(
            number(f, id, "position.x") as f32,
            number(f, id, "position.y") as f32,
        );
        let painter = ui.painter_at(image);
        let pointer = if response.drag_started() {
            ui.input(|i| i.pointer.press_origin())
        } else {
            response.hover_pos()
        };
        let mut nearest = 22.;
        let mut hit = None;
        for pose in &self.poses {
            if pointer.is_none() && pose.slot != self.slot {
                continue;
            }
            let [x, y, z] = pose.offset.map(|v| v as f32);
            let pos = if id.0 == Kind::Layer {
                let origin = f
                    .copy_layers
                    .get(&(id, pose.slot))
                    .map_or(origin, |v| vec2(v[0] as f32, v[1] as f32));
                image.min + (origin + vec2(x, y)) * scale
            } else if let Some(m) = projection {
                let world = |rows: &[[f64; 4]; 4]| {
                    glam::Mat4::from_cols_array_2d(&rows.map(|r| r.map(|v| v as f32))).transpose()
                };
                let m = match (
                    f.transforms.get(&id),
                    f.copy_transforms.get(&(id, pose.slot)),
                ) {
                    (Some(now), Some(then)) => m * world(now).inverse() * world(then),
                    _ => m,
                };
                let q = m * glam::Vec4::new(x, z, y, 1.);
                if q.w <= 0. {
                    continue;
                }
                image.center() + vec2(q.x, -q.y) * image.size() / (2. * q.w)
            } else {
                continue;
            };
            if !image.contains(pos) {
                continue;
            }
            if pose.slot == self.slot {
                painter.circle_stroke(pos, 9., Stroke::new(3., Color32::WHITE));
                painter.circle_stroke(pos, 9., Stroke::new(1.5, RED));
            }
            if let Some(p) = pointer
                && pos.distance(p) < nearest
            {
                nearest = pos.distance(p);
                hit = Some((pose.slot, pos))
            }
        }
        let drag_id = key.with("drag");
        if response.drag_started() {
            ui.data_mut(|m| m.remove::<i64>(drag_id))
        }
        if let Some((slot, pos)) = hit {
            painter.circle_stroke(pos, 6., Stroke::new(1.5, RED));
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
            if response.clicked() || response.drag_started_by(PointerButton::Primary) {
                ui.data_mut(|data| data.insert_temp(key, slot));
                if response.drag_started() {
                    ui.data_mut(|m| m.insert_temp(drag_id, slot));
                }
                ui.ctx().request_repaint();
            }
        }
        if response.dragged_by(PointerButton::Primary)
            && !ui.input(|i| i.key_pressed(Key::Escape))
            && let Some(slot) = ui.data(|m| m.get_temp::<i64>(drag_id))
            && let Some(pose) = self.poses.iter().find(|p| p.slot == slot)
        {
            let delta = response.drag_delta();
            if delta == Vec2::ZERO {
                return;
            }
            let movement = if let Some(m) = projection {
                let [x, y, z] = pose.offset.map(|v| v as f32);
                let p = glam::Vec3::new(x, z, y);
                let q = m.project_point3(p);
                let v = m.inverse().project_point3(
                    q + glam::Vec3::new(
                        2. * delta.x / image.width(),
                        -2. * delta.y / image.height(),
                        0.,
                    ),
                ) - p;
                [v.x, v.z, v.y]
            } else {
                [delta.x / scale, delta.y / scale, 0.]
            };
            let node = placement::generator(f, id).unwrap();
            if id.0 == Kind::Layer && placement::text_unit(f, node).is_some() {
                letters::move_letter(d, id, slot, movement);
                return;
            }
            let old = placement::fixes(f, node).get(&slot).copied();
            let changes = ["shiftX", "shiftY", "lift"]
                .into_iter()
                .zip(movement)
                .filter(|(k, _)| id.0 == Kind::Object || *k != "lift")
                .map(|(k, v)| {
                    (
                        k,
                        Value::Number(old.map_or(0., |i| number(f, i, k)) + f64::from(v)),
                    )
                })
                .collect();
            d.preview_ops(adjustment(d, f, node, slot, changes));
        }
    }
}
