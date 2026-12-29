use super::*;
pub(super) fn tools(d: &mut Doc, ui: &mut Ui) {
    let keys = selected(d);
    ui.horizontal_wrapped(|ui| {
        if ui.button("キーの編集に戻る").clicked() {
            d.state.motion.beats = false;
        }
        ui.checkbox(&mut d.state.motion.view.ghosts, "前後の残像");
        poses(d, ui);
    });
    let [key] = keys.as_slice() else {
        return;
    };
    let shown = timeline(d)
        .keys(&key.addr())
        .iter()
        .find(|x| x.id == key.id)
        .unwrap_or(key)
        .clone();
    let shown_time = key_time(timeline(d), &shown);
    let mut k = shown.clone();
    let ac = k.accent.get_or_insert_with(Default::default);
    let p = d.editor.project();
    let f = fps(p);
    let t = key_time(p, key);
    let mut shift = None;
    let mut preview = false;
    ui.horizontal_wrapped(|ui| {
        if ac.name.is_empty() {
            if d.state.motion.beat_name.is_empty()
                && !ui.memory(|m| m.has_focus(ui.scope_id().with("beat")))
            {
                d.state.motion.beat_name = "止まる".into()
            }
            ui.add(
                TextEdit::singleline(&mut d.state.motion.beat_name)
                    .id(ui.scope_id().with("beat"))
                    .desired_width(85.),
            );
            if ui
                .add_enabled(
                    !d.state.motion.beat_name.trim().is_empty(),
                    Button::new("節目にする"),
                )
                .clicked()
            {
                ac.name = d.state.motion.beat_name.trim().into();
            }
        } else {
            ui.strong(&ac.name);
            let mut frame = (shown_time * f).round();
            let r = ui.add(crate::ui::widgets::number(
                "コマ",
                DragValue::new(&mut frame)
                    .range(0.0..=f64::INFINITY)
                    .suffix(" コマ"),
            ));
            if r.changed() || r.dragged() {
                shift = Some(frame / f - t);
                preview = r.dragged();
            }
            if ui.button("再生位置へ移す").clicked() {
                shift = Some(p.workspace.time - t);
            }
        }
        if ac.after.is_some() && ui.button("結び付きを外す").clicked() {
            ac.after = None
        }
        for other in points(p).filter(|x| x.id != key.id) {
            if let Some(b) = &other.accent
                && !b.name.is_empty()
                && ui
                    .choice(ac.after == Some(other.id), format!("{} に合わせる", b.name))
                    .clicked()
            {
                ac.after = Some(other.id)
            }
        }
    });
    if matches!(k.value, Value::Number(_)) {
        ui.horizontal_wrapped(|ui| {
            for (i, label) in ACCENTS.iter().enumerate() {
                let amount = &mut ac.amounts[i];
                if ui.choice(amount.is_some(), *label).clicked() {
                    toggle_amount(amount);
                    ac.muted = false;
                }
                if let Some(v) = amount {
                    let r = ui.add(crate::ui::widgets::number(
                        format!("{label}の強さ"),
                        DragValue::new(v).speed(0.02).fixed_decimals(2),
                    ));
                    let mid = r.rect.center_bottom() - vec2(0., 2.);
                    let span = (r.rect.width() - 4.) * 0.5;
                    let offset = (*v / (1. + v.abs())) as f32 * span;
                    let g = ui.painter();
                    g.line_segment(
                        [mid - vec2(span, 0.), mid + vec2(span, 0.)],
                        Stroke::new(1., Color32::GRAY),
                    );
                    g.line_segment([mid, mid + vec2(offset, 0.)], Stroke::new(3., DARK));
                    g.line_segment([mid, mid - vec2(0., 4.)], Stroke::new(1., DARK));
                    preview |= r.dragged();
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            let dt = (p.workspace.time - t) * p.motion_factor(k.target, "motion.speed");
            let mut v = ac
                .fixes
                .iter()
                .find(|(at, _)| (*at - dt).abs() < 1e-7)
                .map_or(0., |x| x.1);
            ui.label(format!(
                "このコマの加算値（{}）",
                tracks::name(p, &key.addr())
            ));
            let r = ui.add(crate::ui::widgets::number(
                "このコマの手直し",
                DragValue::new(&mut v).speed(0.02),
            ));
            if r.changed() {
                fix(ac, dt, v);
                preview |= r.dragged();
            }
            if (!ac.fixes.is_empty() || ac.amounts.iter().any(Option::is_some))
                && ui.button(mute_label(ac.muted)).clicked()
            {
                ac.muted = !ac.muted;
            }
        });
    }
    if let Some(delta) = shift {
        if d.error.starts_with("結べません。") {
            d.error.clear();
        }
        tracks::transform(
            d,
            keys,
            delta,
            None,
            false,
            preview,
            ui.input(|i| i.modifiers.shift),
        )
    } else if k != shown
        && (key.accent.is_some() || k.accent.as_deref() != Some(&theo_core::Accent::default()))
    {
        if preview {
            d.preview_ops(vec![Op::PutKey(k)])
        } else {
            d.apply_ops(vec![Op::PutKey(k)])
        }
    }
}
type Poses = std::collections::BTreeMap<String, Vec<(String, Value)>>;
fn end_pose(d: &mut Doc) {
    d.state.motion.pose = None;
    d.refresh = true;
}
fn poses(d: &mut Doc, ui: &mut Ui) {
    let [id] = d.selection()[..] else { return };
    if !matches!(id.0, Kind::Object | Kind::Layer) {
        return;
    }
    let p = d.editor.project();
    let addr = id.at("motion.poses");
    let mut poses: Poses = match p.read_value(&addr) {
        Ok(Value::Text(s)) if !s.is_empty() => match serde_json::from_str(&s) {
            Ok(saved) => saved,
            Err(_) => {
                ui.label("姿勢を読み取れません。");
                return;
            }
        },
        _ => Poses::new(),
    };
    ui.separator();
    let name = &mut d.state.motion.pose_name;
    let save = ui
        .scope(|ui| {
            ui.add(
                TextEdit::singleline(name)
                    .desired_width(72.)
                    .hint_text("姿勢名"),
            )
            .accessible_name("姿勢名");
            ui.button("姿勢を残す").clicked()
        })
        .inner;
    if save {
        let label = if name.trim().is_empty() {
            if poses.is_empty() { "閉" } else { "開" }
        } else {
            name.trim()
        };
        if poses.contains_key(label) {
            d.error = "同じ名前の姿勢があります。別の名前を付けてください。".into();
            return;
        }
        let mut values = vec![];
        for s in [
            "position.x",
            "position.y",
            "position.z",
            "rotation",
            "size",
            "rotation.x",
            "rotation.y",
            "rotation.z",
            "scale.x",
            "scale.y",
            "scale.z",
            "visible",
            "opacity",
        ] {
            let a = id.at(s);
            if let Ok(v) = p.animated_at(
                &a,
                (p.workspace.time * p.motion_factor(id, "motion.speed")).into(),
            ) {
                values.push((s.to_owned(), v))
            }
        }
        poses.insert(label.into(), values);
        name.clear();
        d.apply_ops(vec![Op::Set(
            addr,
            Value::Text(serde_json::to_string(&poses).unwrap()),
        )]);
        return;
    }

    if pose(d).is_some() && ui.button("元の姿勢に戻す").clicked() {
        d.state.motion.pose = None;
        d.refresh = true;
    }
    for (label, values) in poses {
        let active = d
            .state
            .motion
            .pose
            .as_ref()
            .is_some_and(|p| p.name == label);
        if ui.choice(active, label.as_str()).clicked() {
            // 試写で列を固定するときも、作品側の結び付きは残す。
            let mut ops = vec![];
            for k in p.motion_keys() {
                if k.accent
                    .as_ref()
                    .and_then(|a| a.after)
                    .is_some_and(|parent| {
                        p.motion_keys().iter().any(|source| {
                            source.id == parent
                                && source.target == id
                                && values.iter().any(|(s, _)| *s == source.property)
                        })
                    })
                {
                    let mut tmp = k.clone();
                    tmp.accent.as_mut().unwrap().after = None;
                    ops.push(Op::PutKey(tmp));
                }
            }
            for (s, v) in values {
                let a = id.at(&s);
                if !p.keys(&a).is_empty() {
                    ops.push(Op::Stop(a.clone(), p.workspace.time.into()));
                }
                ops.push(Op::Set(a, v));
            }
            let mut trial = Editor::new(p.clone());
            match trial.manual(ops) {
                Ok(()) => {
                    d.state.playing = false;
                    d.state.motion.pose = Some(PosePreview {
                        revision: p.revision,
                        time: p.workspace.time,
                        target: id,
                        name: label,
                        project: trial.project().clone(),
                    });
                    d.refresh = true;
                }
                Err(e) => d.error = e.into(),
            }
            return;
        }
    }
}

const ACCENTS: [&str; 4] = ["揺れて収まる", "予備動作", "オーバーシュート", "遅れて追従"];
fn toggle_amount(v: &mut Option<f64>) {
    *v = if v.is_some() { None } else { Some(1.) };
}
fn mute_label(muted: bool) -> &'static str {
    if muted {
        "補正を戻す"
    } else {
        "補正を外す"
    }
}
fn fix(ac: &mut theo_core::Accent, dt: f64, v: f64) {
    ac.fixes.retain(|(at, _)| (*at - dt).abs() >= 1e-7);
    if v != 0. {
        ac.fixes.push((dt, v))
    }
    ac.muted = false;
}
fn change(d: &mut Doc, edit: impl FnOnce(&mut theo_core::Accent)) {
    let keys = selected(d);
    let [key] = keys.as_slice() else { return };
    let mut k = key.clone();
    edit(k.accent.get_or_insert_with(Default::default));
    if &k != key {
        d.apply_ops(vec![Op::PutKey(k)])
    }
}
pub(super) fn choices(d: &Doc, out: &mut commands::Choices) {
    if let [id] = d.selection()[..]
        && matches!(id.0, Kind::Object | Kind::Layer)
    {
        out.edit("姿勢を残す", "姿勢の名前", |d, ui, _| {
            poses(d, ui)
        });
    }
    if d.state.motion.pose.is_some() && pose(d).is_some() {
        out.selected("元の姿勢に戻す", "姿勢", end_pose);
    }
    let keys = selected(d);
    let [key] = keys.as_slice() else { return };
    let p = d.editor.project();
    let t = key_time(p, key);
    let ac = key.accent.as_deref().cloned().unwrap_or_default();
    if ac.name.is_empty() {
        out.edit(
            "節目にする",
            "節目の名前 marker",
            |d, ui, focus| {
                let name = &mut d.state.motion.beat_name;
                if focus && name.is_empty() {
                    *name = "止まる".into();
                }
                let r = ui.text_edit_singleline(name);
                if focus {
                    r.request_focus()
                }
                if !name.trim().is_empty()
                    && (ui.button("節目にする").clicked()
                        || r.lost_focus() && ui.input(|i| i.key_pressed(eframe::egui::Key::Enter)))
                {
                    let name = name.trim().to_owned();
                    change(d, |a| a.name = name);
                }
            },
        );
    } else {
        out.selected("再生位置へ移す", "節目 playhead", move |d| {
            let delta = d.editor.project().workspace.time - t;
            let keys = selected(d);
            tracks::transform(d, keys, delta, None, false, false, false);
        });
        out.edit("節目のコマ", "frame", |d, ui, focus| {
            let keys = selected(d);
            let [key] = keys.as_slice() else { return };
            let p = d.editor.project();
            let t = key_time(p, key);
            let f = fps(p);
            let mut frame = (t * f).round();
            let r = ui.add(
                DragValue::new(&mut frame)
                    .range(0.0..=f64::INFINITY)
                    .suffix(" コマ")
                    .update_while_editing(false),
            );
            if focus {
                r.request_focus()
            }
            if r.changed() {
                tracks::transform(d, keys, frame / f - t, None, false, false, false);
            }
        });
    }
    if ac.after.is_some() {
        out.selected("結び付きを外す", "節目", |d| {
            change(d, |a| a.after = None)
        });
    }
    for other in points(p).filter(|x| x.id != key.id) {
        if let Some(b) = &other.accent
            && !b.name.is_empty()
        {
            let id = other.id;
            out.selected(&format!("{} に合わせる", b.name), "節目", move |d| {
                change(d, |a| a.after = Some(id))
            });
        }
    }
    if !matches!(key.value, Value::Number(_)) {
        return;
    }
    for (i, label) in ACCENTS.into_iter().enumerate() {
        out.selected(label, "節目 補正", move |d| {
            change(d, |a| {
                toggle_amount(&mut a.amounts[i]);
                a.muted = false;
            })
        });
        if ac.amounts[i].is_some() {
            out.edit(
                &format!("{label}の強さ"),
                "節目",
                move |d, ui, focus| {
                    let Some(mut v) = selected(d)
                        .first()
                        .and_then(|k| k.accent.as_ref()?.amounts[i])
                    else {
                        return;
                    };
                    let r = ui.add(
                        DragValue::new(&mut v)
                            .speed(0.02)
                            .prefix("強さ ")
                            .update_while_editing(false),
                    );
                    if focus {
                        r.request_focus()
                    }
                    if r.changed() {
                        change(d, |a| a.amounts[i] = Some(v))
                    }
                },
            );
        }
    }
    let dt = (p.workspace.time - t) * p.motion_factor(key.target, "motion.speed");
    out.edit(
        "このコマの手直し",
        "節目 補正",
        move |d, ui, focus| {
            let mut v = selected(d)
                .first()
                .and_then(|k| {
                    k.accent
                        .as_ref()?
                        .fixes
                        .iter()
                        .find(|(at, _)| (*at - dt).abs() < 1e-7)
                        .map(|x| x.1)
                })
                .unwrap_or(0.);
            let r = ui.add(
                DragValue::new(&mut v)
                    .speed(0.02)
                    .update_while_editing(false),
            );
            if focus {
                r.request_focus()
            }
            if r.changed() {
                change(d, |a| fix(a, dt, v))
            }
        },
    );
    if !ac.fixes.is_empty() || ac.amounts.iter().any(Option::is_some) {
        out.selected(mute_label(ac.muted), "節目", |d| {
            change(d, |a| a.muted = !a.muted)
        });
    }
}
