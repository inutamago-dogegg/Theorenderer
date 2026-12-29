use super::*;

fn apply(d: &mut Doc, ops: Vec<Op>) {
    let play = ops
        .iter()
        .any(|op| matches!(op,Op::Set(a,Value::Number(v)) if a.1=="motionHold"&&*v<0.));
    d.apply_ops(ops);
    if play && !d.state.playing {
        crate::ui::motion::play(d);
    }
}
pub(super) fn choices(d: &Doc, out: &mut commands::Choices, id: Obj) {
    let Some(info) = d
        .state
        .scene
        .picture
        .as_ref()
        .and_then(|p| p.scene.motions.get(&id))
    else {
        return;
    };
    let p = d.displayed();
    let Ok(item) = p.item(id) else { return };
    let read = |k: &str, fallback: f64| {
        item.values
            .get(k)
            .and_then(|v| v.number().ok())
            .unwrap_or(fallback)
    };
    let clip = read("motionClip", 0.).round() as usize;
    let hold = read("motionHold", -1.);
    let now = p.workspace.time;
    let start = read("motionStart", 0.);

    for (i, (name, _)) in info.clips.iter().enumerate() {
        if i != clip {
            out.selected(&format!("動き　{name}"), "animation clip", move |d| {
                apply(
                    d,
                    vec![
                        Op::Set(id.at("motionClip"), Value::Number(i as f64)),
                        Op::Set(id.at("motionStart"), Value::Number(now)),
                        Op::Set(id.at("motionHold"), Value::Number(-1.)),
                    ],
                )
            });
        }
    }
    let Some((_, end)) = info.clips.get(clip) else {
        return;
    };
    let end = f64::from(*end);
    if end <= 0. {
        return;
    }
    let elapsed = if hold >= 0. { hold } else { now - start }.clamp(0., end);
    out.edit("姿勢", "pose", move |d, ui, focus| {
        let mut t = d
            .displayed()
            .item(id)
            .ok()
            .and_then(|i| i.values.get("motionHold"))
            .and_then(|v| v.number().ok())
            .filter(|&v| v >= 0.)
            .unwrap_or(elapsed);
        ui.label("姿勢");
        let r = ui.add(
            DragValue::new(&mut t)
                .range(0.0..=end)
                .suffix(" 秒")
                .update_while_editing(false),
        );
        if focus {
            r.request_focus()
        }
        if r.changed() {
            apply(d, vec![Op::Set(id.at("motionHold"), Value::Number(t))]);
        }
    });
    if elapsed < end && hold < 0. {
        out.selected("この姿勢で止める", "pause", move |d| {
            apply(
                d,
                vec![Op::Set(id.at("motionHold"), Value::Number(elapsed))],
            )
        });
    }
    for (name, at) in [("ここから動かす", now - elapsed), ("最初から動かす", now)] {
        if name == "ここから動かす" && (elapsed >= end || hold < 0.) {
            continue;
        }
        out.selected(name, "play", move |d| {
            apply(
                d,
                vec![
                    Op::Set(id.at("motionStart"), Value::Number(at)),
                    Op::Set(id.at("motionHold"), Value::Number(-1.)),
                ],
            )
        });
    }
}
pub(super) fn panel(d: &mut Doc, ui: &mut Ui, id: Obj) {
    let Some(info) = d
        .state
        .scene
        .picture
        .as_ref()
        .and_then(|p| p.scene.motions.get(&id))
        .cloned()
    else {
        return;
    };
    if !info.warnings.is_empty() {
        let open = d.state.scene.warning == Some(id);
        if open {
            d.state.scene.warning = None;
        }
        let header = CollapsingHeader::new("読み込めなかった部分")
            .open(open.then_some(true))
            .show(ui, |ui| {
                for w in &info.warnings {
                    if w == "KHR_materials_unlit" {
                        ui.label("光の影響を受けない材質").on_hover_text(w);
                    } else {
                        ui.add(Label::new(w).wrap());
                    }
                }
            });
        if open {
            header.header_response.scroll_to_me(None);
        }
    }
    if crate::ui::motion::bands::list(d, ui, id) || info.clips.is_empty() {
        return;
    }
    let p = d.editor.project();
    let Ok(item) = p.item(id) else { return };
    let read = |k: &str, fallback: f64| {
        item.values
            .get(k)
            .and_then(|v| v.number().ok())
            .unwrap_or(fallback)
    };
    let clip = read("motionClip", 0.).round() as usize;
    let hold = read("motionHold", -1.);
    let now = p.workspace.time;
    let start = read("motionStart", 0.);
    // 合成の上限を越えるモデルでも、元の単独再生を選べるようにする。
    if crate::ui::motion::bands::prepare(d).is_none() {
        let mut chosen = None;
        let mut rows = |ui: &mut Ui| {
            for (i, (name, _)) in info.clips.iter().enumerate() {
                if ui
                    .add(Button::selectable(i == clip, name.as_str()).wrap())
                    .clicked()
                {
                    chosen = Some(i);
                }
            }
        };
        if info.clips.len() <= 3 {
            ui.horizontal_wrapped(|ui| {
                ui.label("動き");
                rows(ui);
            });
        } else {
            ComboBox::from_id_salt(("motion", id))
                .width(ui.available_width())
                .wrap()
                .selected_text(info.clips.get(clip).map_or("動きを選ぶ", |c| c.0.as_str()))
                .show_ui(ui, rows);
        }
        if let Some(i) = chosen {
            d.apply_ops(vec![
                Op::Set(id.at("motionClip"), Value::Number(i as f64)),
                Op::Set(id.at("motionStart"), Value::Number(now)),
                Op::Set(id.at("motionHold"), Value::Number(-1.)),
            ]);
            if !d.state.playing {
                crate::ui::motion::play(d)
            }
            return;
        }
    }
    let ops = controls(ui, &info.clips, id, clip, hold, now, start);
    if let Some((_, end)) = info.clips.get(clip)
        && *end > 0.
    {
        let mut pose = if hold >= 0. { hold } else { now - start }.clamp(0., f64::from(*end));
        ui.spacing_mut().slider_width = ui.available_width();
        let slider = ui.add(Slider::new(&mut pose, 0.0..=f64::from(*end)).show_value(false));
        if slider.changed() {
            let change = vec![Op::Set(id.at("motionHold"), Value::Number(pose))];
            if slider.dragged() {
                d.preview_ops(change)
            } else {
                d.apply_ops(change)
            }
        }
    }
    if !ops.is_empty() {
        apply(d, ops);
    }
}

fn controls(
    ui: &mut Ui,
    clips: &[(String, f32)],
    id: Obj,
    clip: usize,
    hold: f64,
    now: f64,
    start: f64,
) -> Vec<Op> {
    let set = |k: &str, v| Op::Set(id.at(k), Value::Number(v));
    let mut ops = vec![];
    let current = clips.get(clip);
    let end = current.map_or(0., |c| f64::from(c.1));
    let elapsed = if hold >= 0. { hold } else { now - start }.clamp(0., end);
    ui.spacing_mut().item_spacing.y = 3.;
    if current.is_none() || end <= 0. {
        return ops;
    }
    ui.horizontal_wrapped(|ui| {
        if elapsed < end && hold < 0. {
            if ui.button("この姿勢で止める").clicked() {
                ops = vec![set("motionHold", elapsed)]
            }
        } else if elapsed < end && ui.button("ここから動かす").clicked() {
            ops = vec![set("motionStart", now - elapsed), set("motionHold", -1.)];
        }
        if ui.button("最初から動かす").clicked() {
            ops = vec![set("motionStart", now), set("motionHold", -1.)];
        }
    });
    ui.label(format!("姿勢　{elapsed:.2} / {end:.2} 秒"));
    ops
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};
    #[test]
    fn pause_then_resume() {
        let id = Obj(Kind::Object, 1);
        for width in [180., 320.] {
            let mut h = Harness::builder()
                .with_size(vec2(width, 250.))
                .with_context_setup(crate::ui::style)
                .build_ui_state(
                    |ui, s: &mut (f64, f64, f64)| {
                        for op in controls(ui, &[("歩く".into(), 3.)], id, 0, s.0, s.1, s.2) {
                            if let Op::Set(a, Value::Number(v)) = op {
                                match a.1.as_str() {
                                    "motionHold" => s.0 = v,
                                    "motionStart" => s.2 = v,
                                    _ => unreachable!(),
                                }
                            }
                        }
                    },
                    (-1., 0.75, 0.),
                );
            h.run_steps(3);
            h.get_by_label("この姿勢で止める").click();
            h.run_steps(3);
            assert_eq!(h.state().0, 0.75);
            h.state_mut().1 = 2.;
            h.get_by_label("ここから動かす").click();
            h.run_steps(3);
            assert_eq!(*h.state(), (-1., 2., 1.25));
        }
    }
}
