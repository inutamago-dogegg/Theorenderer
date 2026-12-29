use super::*;

type Marks = Vec<(f64, String)>;

pub(super) struct Edit {
    stage: theo_core::Id,
    at: f64,
    name: String,
    focus: bool,
}

fn read(p: &Project) -> Marks {
    match p.read_value(&p.selected_stage().at("markers")) {
        Ok(Value::Text(s)) if !s.is_empty() => serde_json::from_str(&s).unwrap_or_default(),
        _ => vec![],
    }
}

pub(super) fn snap(p: &Project, at: f64, px: f32) -> f64 {
    nearest(read(p).into_iter().map(|m| m.0), at, px)
}

fn nearest(times: impl Iterator<Item = f64>, at: f64, px: f32) -> f64 {
    times
        .filter(|t| (t - at).abs() * f64::from(px) <= 7.)
        .min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()))
        .unwrap_or(at)
}

fn save(d: &mut Doc, mut marks: Marks) {
    let stage = d.editor.project().selected_stage();
    marks.sort_by(|a, b| a.0.total_cmp(&b.0));
    d.apply_ops(vec![Op::Set(
        stage.at("markers"),
        Value::Text(serde_json::to_string(&marks).unwrap()),
    )]);
}

pub(super) fn finish(d: &mut Doc) {
    if let Some(e) = d.state.motion.marker.take()
        && e.stage == d.editor.project().selected_stage()
    {
        let mut marks = read(d.editor.project());
        marks.retain(|m| m.0 != e.at);
        marks.push((e.at, e.name.trim().into()));
        save(d, marks);
    }
}

pub(super) fn row(d: &mut Doc, ui: &mut Ui, rect: Rect, origin: f32, px: f32, total: f64) {
    let p = d.editor.project();
    let stage = p.selected_stage();
    let now = p.workspace.time;
    let mut marks = read(p);
    let edit = &mut d.state.motion.marker;
    if edit.as_ref().is_some_and(|e| e.stage != stage) {
        *edit = None;
    }
    let mut changed = false;
    let mut jump = None;
    let mut remove = None;
    let mut moved = None;
    let left = rect.left() + 175.;
    let controls = Rect::from_min_size(rect.min, vec2(166., 24.));
    let escape = ui.input(|i| i.key_pressed(Key::Escape));
    if let Some(e) = edit {
        let response = ui.place(
            controls,
            TextEdit::singleline(&mut e.name).hint_text("印の名前"),
        );
        let response = response.accessible_name("印の名前");
        if e.focus {
            response.request_focus();
            e.focus = false;
        } else if escape || response.lost_focus() {
            if !escape {
                marks.retain(|m| m.0 != e.at);
                marks.push((e.at, e.name.trim().into()));
                changed = true;
            }
            *edit = None;
        }
    } else {
        for (offset, label, dir) in [
            (0., "前の印", -1),
            (48., "印を付ける", 0),
            (120., "次の印", 1),
        ] {
            let dest = if dir < 0 {
                marks.iter().rev().find(|m| m.0 < now)
            } else {
                marks.iter().find(|m| m.0 > now)
            };
            let area = Rect::from_min_size(
                controls.min + vec2(offset, 0.),
                vec2(if dir == 0 { 70. } else { 46. }, 24.),
            );
            let mut child = ui.new_child(UiBuilder::new().max_rect(area));
            child.spacing_mut().button_padding.x = 2.;
            if dir != 0 && dest.is_none() {
                child.disable();
            }
            let hit = child.put(area, Button::new(RichText::new(label).size(12.)));
            if hit.clicked() {
                if dir == 0 {
                    let name = marks
                        .iter()
                        .find(|m| m.0 == now)
                        .map(|m| m.1.clone())
                        .unwrap_or_default();
                    *edit = Some(Edit {
                        stage,
                        at: now,
                        name,
                        focus: true,
                    });
                    ui.ctx().request_repaint();
                } else {
                    jump = dest.map(|m| m.0);
                }
            }
        }
    }
    let clip = Rect::from_min_max(pos2(left - 8., rect.top()), rect.max);
    let g = ui.painter_at(clip);
    let draft = edit
        .as_ref()
        .filter(|e| !marks.iter().any(|m| m.0 == e.at))
        .map(|e| (e.at, e.name.clone()));
    for (index, (at, name)) in marks.iter().chain(draft.iter()).enumerate() {
        let x = origin + *at as f32 * px;
        let y = rect.center().y;
        let area = Rect::from_center_size(pos2(x + 4., y), vec2(24., 24.)).intersect(clip);
        if !area.is_positive() {
            continue;
        }
        let id = ui.scope_id().with(("flag", stage, at.to_bits()));
        let hit = ui.interact(area, id, Sense::click_and_drag());
        let label = format!("時間の印 {at:.3}秒 {name}");
        hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
        let hit = hit.on_hover_text(label);
        let mut flag = x;
        if index < marks.len() {
            if hit.clicked() {
                jump = Some(*at);
            }
            hit.context_menu(|ui| {
                if ui.button("名前を変える").clicked() {
                    *edit = Some(Edit {
                        stage,
                        at: *at,
                        name: name.clone(),
                        focus: true,
                    });
                    ui.close();
                }
                if ui.button("印を消す").clicked() {
                    remove = Some(index);
                    ui.close();
                }
            });
            if hit.drag_started() {
                let grab = ui
                    .input(|i| i.pointer.press_origin())
                    .map_or(0., |start| start.x - x);
                ui.data_mut(|s| {
                    s.insert_temp(id, false);
                    s.insert_temp(id.with("grab"), grab);
                });
            }
            if escape {
                ui.data_mut(|s| s.insert_temp(id, true));
            }
            if (hit.dragged_by(PointerButton::Primary)
                || hit.drag_stopped_by(PointerButton::Primary))
                && !ui.data(|s| s.get_temp::<bool>(id).unwrap_or(false))
                && let Some(q) = hit.interact_pointer_pos()
            {
                let grab = ui.data(|s| s.get_temp::<f32>(id.with("grab")).unwrap_or(0.));
                let t = ((f64::from((q.x - grab - origin) / px) * fps(p)).round() / fps(p))
                    .clamp(0., total);
                flag = origin + t as f32 * px;
                if hit.drag_stopped() && !marks.iter().any(|m| m.0 == t) {
                    moved = Some((index, t));
                }
            }
        }
        let color = if hit.dragged() || *at == now {
            RED
        } else {
            DARK
        };
        if hit.hovered() {
            g.rect_filled(area, 2, RED.gamma_multiply(0.15));
        }
        g.vline(flag, y - 8. ..=y + 9., Stroke::new(1.5, color));
        g.add(Shape::convex_polygon(
            vec![pos2(flag, y - 8.), pos2(flag + 11., y - 4.), pos2(flag, y)],
            color,
            Stroke::NONE,
        ));
        let end = marks
            .get(index + 1)
            .map_or(clip.right(), |m| origin + m.0 as f32 * px - 3.);
        if end > flag + 14. {
            g.with_clip_rect(Rect::from_min_max(
                pos2(flag + 13., rect.top()),
                pos2(end, rect.bottom()),
            ))
            .text(
                pos2(flag + 14., y),
                Align2::LEFT_CENTER,
                name,
                FontId::proportional(12.),
                color,
            );
        }
    }
    if let Some(i) = remove {
        marks.remove(i);
        changed = true;
    }
    if let Some((i, t)) = moved {
        marks[i].0 = t;
        changed = true;
    }
    if changed {
        save(d, marks);
    }
    if let Some(t) = jump {
        d.state.playing = false;
        seek(d, t);
        d.state.motion.reveal = Some(stage.at("markers"));
    }
}

#[test]
fn drag_snaps_to_the_closest_visible_flag_only_within_reach() {
    let times = [1., 1.1];
    assert_eq!(nearest(times.into_iter(), 1.06, 100.), 1.1);
    assert_eq!(nearest(times.into_iter(), 1.06, 200.), 1.06);
}
