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
        let mut centers = None;
        let whole = |n| {
            matches!(value(f,n,"layout"),Some(Value::Choice(s)) if s=="surface")
                && value(f, n, "wholeSurface") == Some(&Value::Bool(true))
        };
        if let Some(node) =
            placement::generator(f, id).filter(|n| Some(*n) == d.state.nodes.faces || whole(*n))
        {
            let stamp = (f.render_stamp(), f.time.seconds().to_bits());
            if d.state
                .nodes
                .face_job
                .as_ref()
                .is_some_and(std::thread::JoinHandle::is_finished)
            {
                match d.state.nodes.face_job.take().unwrap().join() {
                    Ok((s, Ok(scene))) if s == stamp => {
                        d.state.nodes.face_scene = Some((s, scene));
                        d.state.nodes.face_error = None;
                    }
                    Ok((s, Err(_))) => d.state.nodes.face_error = Some(s),
                    Err(_) => d.state.nodes.face_error = Some(stamp),
                    _ => {}
                }
            }
            let current = d
                .state
                .nodes
                .face_scene
                .as_ref()
                .is_some_and(|(s, _)| *s == stamp);
            if !current && d.state.nodes.face_error != Some(stamp) {
                if d.state.nodes.face_job.is_none() {
                    let project = d.displayed().clone();
                    let frame = f.clone();
                    d.state.nodes.face_job = Some(std::thread::spawn(move || {
                        (stamp, render::scene::surface::scene(&project, &frame))
                    }));
                }
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(16));
            }
            if d.state.nodes.face_error == Some(stamp) {
                d.error = "面を読み込めません。形を選び直してください。".into();
            }
            let Some((_, scene)) = &d.state.nodes.face_scene else {
                return;
            };

            if Some(node) != d.state.nodes.faces {
                centers = Some((scene.view_projection(), scene.copy_centers(id)));
            } else {
                let painter = ui.painter_at(image);
                let project = |v| {
                    let p = scene.view_projection().project_point3(v);
                    image.center() + vec2(p.x, -p.y) * image.size() * 0.5
                };
                let mut knob = None;
                let q = ui.input(|i| i.pointer.interact_pos()).unwrap_or(image.min);
                let start = ui.input(|i| i.pointer.press_origin()).unwrap_or(q);
                for tri in scene.face_triangles(f, id, node) {
                    let points = tri.map(project);
                    let center = project((tri[0] + tri[1] + tri[2]) / 3.);
                    if image.contains(center) {
                        painter.add(Shape::convex_polygon(
                            points.to_vec(),
                            Color32::from_rgba_unmultiplied(255, 120, 40, 88),
                            Stroke::new(1., RED),
                        ));
                        if knob.is_none() {
                            knob = Some(center);
                        }
                    }
                }
                if let Some(center) = knob {
                    let tip = center - vec2(0., 30.);
                    painter.line_segment([center, tip], Stroke::new(2., RED));
                    painter.circle_filled(tip, 6., RED);
                    let mark = ui.interact(
                        Rect::from_center_size(tip, vec2(18., 18.)),
                        key.with("depth"),
                        Sense::hover(),
                    );
                    ui.ctx()
                        .accesskit_node_builder(mark.id, |n| n.set_label("面を押し出す"));
                    mark.on_hover_text("面を押し出す");
                    if current && response.drag_started() && start.distance(tip) < 12. {
                        d.state.nodes.face_drag = Some((node, start, number(f, node, "faceDepth")));
                    }
                }
                if ui.input(|i| i.key_pressed(Key::Escape)) {
                    if d.state.nodes.face_drag.take().is_some() {
                        d.cancel_preview()
                    } else {
                        d.state.nodes.faces = None
                    }
                } else if let Some((n, from, base)) = d.state.nodes.face_drag
                    && n == node
                {
                    if response.dragged() || response.drag_stopped() {
                        controls::change(
                            d,
                            vec![Op::Set(
                                node.at("faceDepth"),
                                Value::Number(
                                    (base + f64::from(from.y - q.y) * 0.01).clamp(-10000., 10000.),
                                ),
                            )],
                            true,
                        );
                    }
                    if response.drag_stopped() {
                        d.state.nodes.face_drag = None;
                        d.commit_preview();
                    }
                } else if current && response.clicked() {
                    let uv = (q - image.min) / image.size();
                    if let Some(face) = scene.pick_face(id, uv.x, uv.y) {
                        let mut faces = Set::new();
                        if ui.input(|i| i.modifiers.shift)
                            && let Some(Value::Text(old)) = value(f, node, "pickedFaces")
                        {
                            faces.extend(old.split_whitespace().map(str::to_owned));
                        }
                        faces.insert(face);
                        d.apply_ops(vec![Op::Set(
                            node.at("pickedFaces"),
                            Value::Text(faces.into_iter().collect::<Vec<_>>().join(" ")),
                        )]);
                    }
                }
                return;
            }
        }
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
            } else if let Some((view, points)) = &centers {
                let Some(center) = points.get(&pose.slot) else {
                    continue;
                };
                let q = *view * center.extend(1.);
                if q.w <= 0. {
                    continue;
                }
                image.center() + vec2(q.x, -q.y) * image.size() / (2. * q.w)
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
