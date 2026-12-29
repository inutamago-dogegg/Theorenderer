use super::*;
use theo_core::{Frame as Stage, placement::CopyPose};

pub(super) fn adjustment(
    d: &Doc,
    f: &Stage,
    node: Obj,
    slot: i64,
    changes: Vec<(&str, Value)>,
) -> Vec<Op> {
    batch(d, f, node, &[slot], changes, false)
}

pub(super) fn batch(
    d: &Doc,
    f: &Stage,
    node: Obj,
    slots: &[i64],
    changes: Vec<(&str, Value)>,
    relative: bool,
) -> Vec<Op> {
    let fixes = placement::fixes(f, node);
    let p = d.editor.project();
    let mut next = p.next_id(Kind::Node);
    let mut ops = vec![];
    let mut changes = changes;
    if relative {
        for (k, v) in &mut changes {
            if let Value::Number(x) = v {
                let read = |s: &i64| {
                    fixes.get(s).map_or_else(
                        || {
                            if matches!(*k, "copyScale" | "copyAlpha") {
                                100.
                            } else {
                                0.
                            }
                        },
                        |&i| number(f, i, k),
                    )
                };
                *x -= read(&slots[0]);
                if let Some((lo, hi)) = lookup(&next.at(k)).unwrap().range {
                    let (min, max) = slots
                        .iter()
                        .map(read)
                        .fold((hi, lo), |(a, b), v| (a.min(v), b.max(v)));
                    if lo - min <= hi - max {
                        *x = x.clamp(lo - min, hi - max);
                    }
                }
            }
        }
    }
    for &slot in slots {
        let old = fixes.get(&slot).copied();
        let mut item = Item::new(next, Some(f.stage))
            .with("op", Value::Choice("adjust".into()))
            .with("element", Value::Element(node, slot.to_string()));
        let existing = old.filter(|&id| p.item(id).is_ok());
        for &(k, ref v) in &changes {
            let mut v = v.clone();
            if relative && let Value::Number(x) = &mut v {
                *x += old.map_or_else(
                    || {
                        if matches!(k, "copyScale" | "copyAlpha") {
                            100.
                        } else {
                            0.
                        }
                    },
                    |i| number(f, i, k),
                );
                if let Some((lo, hi)) = lookup(&next.at(k)).unwrap().range {
                    *x = x.clamp(lo, hi);
                }
            }
            if let Some(id) = existing {
                ops.push(Op::Set(id.at(k), v));
            } else {
                item = item.with(k, v);
            }
        }
        if existing.is_none() {
            ops.push(Op::Create(item));
            next.1 += 1;
        }
    }
    ops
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
                let uv = (q - image.min) / image.size();
                let hover = if current
                    && (response.hovered() || response.clicked())
                    && d.state.nodes.face_drag.is_none()
                {
                    scene.pick_face(id, uv.x, uv.y)
                } else {
                    None
                };
                let mut fill = Mesh::default();
                let mut paint_triangle = |points: [Pos2; 3], color: Color32| {
                    if points.iter().all(|p| p.is_finite()) {
                        let base = fill.vertices.len() as u32;
                        for p in points {
                            fill.colored_vertex(p, color);
                        }
                        fill.add_triangle(base, base + 1, base + 2);
                    }
                };
                if let Some((_, tris)) = &hover {
                    for &tri in tris {
                        paint_triangle(
                            tri.map(project),
                            Color32::from_rgba_unmultiplied(40, 170, 255, 100),
                        );
                    }
                }
                let missing = scene.missing_face(node);
                if current && let Some(message) = &missing {
                    d.error = message.clone();
                }
                for tri in scene.face_triangles(f, id, node) {
                    let points = tri.map(project);
                    let center = project((tri[0] + tri[1] + tri[2]) / 3.);
                    paint_triangle(points, Color32::from_rgba_unmultiplied(255, 120, 40, 88));
                    if image.contains(center) && knob.is_none() {
                        knob = Some(center);
                    }
                }
                if !fill.vertices.is_empty() {
                    painter.add(Shape::mesh(fill));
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
                } else if response.clicked()
                    && let Some((face, _)) = hover
                {
                    let old = match value(f, node, "pickedFaces") {
                        Some(Value::Text(old))
                            if missing.is_none() && ui.input(|i| i.modifiers.shift) =>
                        {
                            old.as_str()
                        }
                        _ => "",
                    };
                    if missing.as_ref() == Some(&d.error) {
                        d.error.clear();
                    }
                    d.apply_ops(vec![Op::Set(
                        node.at("pickedFaces"),
                        Value::Text(toggle_face(old, &face)),
                    )]);
                }
                return;
            }
        }
        let projection = render::scene::projection_for(f, id, w, h);
        let node = placement::generator(f, id).unwrap_or(id);
        let points = node == id;
        let multi = placement::text_unit(f, node).is_none();
        let group = key.with("group");
        let mut selected = ui
            .data(|m| m.get_temp::<Set<i64>>(group))
            .unwrap_or_default();
        selected.insert(self.slot);
        let shift = ui.input(|i| i.modifiers.shift);
        let area_id = key.with("area");
        if response.drag_started() || ui.input(|i| i.key_pressed(Key::Escape)) {
            ui.data_mut(|m| {
                m.remove::<Pos2>(area_id);
                m.remove::<i64>(key.with("drag"));
            });
        }
        let area = ui
            .data(|m| m.get_temp::<Pos2>(area_id))
            .zip(ui.input(|i| i.pointer.interact_pos()))
            .map(|(a, b)| Rect::from_two_pos(a, b));
        let mut inside = Set::new();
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
        let mut nearest = if points { 9. } else { 22. };
        let mut hit = None;
        for pose in &self.poses {
            if !points && area.is_none() && pointer.is_none() && !selected.contains(&pose.slot) {
                continue;
            }
            let [x, y, z] = pose.offset.map(|v| v as f32);
            let pos = if points {
                image.min + vec2(x, y) * scale
            } else if id.0 == Kind::Layer {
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
            if points {
                painter.circle_filled(pos, 3., Color32::WHITE);
                painter.circle_stroke(pos, 3., Stroke::new(1., RED));
            }
            if area.is_some_and(|r| r.contains(pos)) {
                inside.insert(pose.slot);
            }
            if selected.contains(&pose.slot) || inside.contains(&pose.slot) {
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
        if let Some(r) = area {
            painter.rect_stroke(r, 0., Stroke::new(1., RED), StrokeKind::Inside);
            if response.drag_stopped() {
                ui.data_mut(|m| m.remove::<Pos2>(area_id));
                if let Some(&slot) = inside.first() {
                    if !shift {
                        selected.clear();
                    }
                    selected.extend(inside);
                    ui.data_mut(|m| {
                        m.insert_temp(group, selected);
                        m.insert_temp(key, slot);
                    });
                }
            }
            return;
        }
        if multi
            && hit.is_none()
            && response.drag_started_by(PointerButton::Primary)
            && let Some(a) = pointer
        {
            ui.data_mut(|m| m.insert_temp(area_id, a));
        }
        if let Some((slot, pos)) = hit {
            painter.circle_stroke(pos, 6., Stroke::new(1.5, RED));
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
            if response.clicked() || response.drag_started_by(PointerButton::Primary) {
                if !multi || !(shift || response.drag_started() && selected.contains(&slot)) {
                    selected.clear();
                }
                selected.insert(slot);
                ui.data_mut(|data| {
                    data.insert_temp(key, slot);
                    data.insert_temp(group, selected.clone());
                });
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
            let movement = if points {
                let p = d.displayed();
                let tr = theo_core::drawing::pose(p, p.layer(id).unwrap(), Some(f));
                let [x, y] = tr.local([0., 0.]);
                let [u, v] = tr.local([(delta.x / scale) as f64, (delta.y / scale) as f64]);
                [(u - x) as f32, (v - y) as f32, 0.]
            } else if let Some(m) = projection {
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
            selected.remove(&slot);
            let slots = std::iter::once(slot)
                .chain(selected)
                .filter(|s| self.poses.binary_search_by_key(s, |p| p.slot).is_ok())
                .collect::<Vec<_>>();
            d.preview_ops(batch(d, f, node, &slots, changes, true));
        }
    }
}

fn toggle_face(old: &str, face: &str) -> String {
    // 以前の作品には部品番号と三角形番号だけが入っている。
    fn key(s: &str) -> (&str, &str) {
        let mut fields = s.split(':');
        (
            fields.next().unwrap_or_default(),
            fields.next().unwrap_or_default(),
        )
    }
    let mut all: Map<_, _> = old.split_whitespace().map(|s| (key(s), s)).collect();
    let remove = face.split_whitespace().all(|s| all.contains_key(&key(s)));
    for s in face.split_whitespace() {
        if remove {
            all.remove(&key(s));
        } else {
            all.insert(key(s), s);
        }
    }
    all.into_values().collect::<Vec<_>>().join(" ")
}

#[test]
fn shift_adds_and_removes_a_whole_side_even_after_opening_an_old_selection() {
    let side = "0:0:12 0:1:12";
    let added = toggle_face("0:0 0:4", side);
    assert_eq!(added, "0:0:12 0:1:12 0:4");
    assert_eq!(toggle_face(&added, side), "0:4");
}
