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
                "{}をこのコマだけずらす",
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
fn binding(p: &Project, id: theo_core::Id) -> Option<theo_core::Id> {
    p.items(Kind::Binding)
        .find(|b| {
            b.link("object") == Some(id) && b.values.get("detached") != Some(&Value::Bool(true))
        })
        .map(|b| b.id)
}

fn appearance(p: &Project, id: theo_core::Id, field: &str) -> Option<Addr> {
    match field {
        "material.color" => Some(binding(p, id)?.at("color")),
        "visible" | "opacity" | "color" | "outline" | "radius" | "stroke" | "rotation"
        | "rotation.x" | "rotation.y" | "rotation.z" | "motionHold" | "motionClip" | "dark"
        | "bright" | "shape" | "part" => Some(id.at(field)),
        _ => None,
    }
}

fn look_ops(
    p: &Project,
    id: theo_core::Id,
    values: &[(String, Value)],
    timed: bool,
    ops: &mut Vec<Op>,
) -> Result<(), &'static str> {
    for (field, value) in values {
        let Some(a) = appearance(p, id, field) else {
            continue;
        };
        let keys = p.keys(&a);
        let time: Time = (p.workspace.time * p.motion_factor(a.0, "motion.speed")).into();
        let Ok(current) = p.animated_at(&a, time) else {
            continue;
        };
        if current == *value && (!timed || !keys.is_empty() && field.starts_with("rotation")) {
            continue;
        }
        if !timed && keys.is_empty() {
            ops.push(Op::Set(a, value.clone()));
            continue;
        }
        if !lookup(&a).is_ok_and(|f| f.key) {
            if current != *value {
                return Err("この形はコマごとに替えられません。別のポーズを選んでください。");
            }
            continue;
        }
        if keys.is_empty() && time.seconds() > 0. {
            let mut first = Point::new(0, a.clone(), 0.0.into(), current);
            first.curve = Curve::Hold;
            ops.push(Op::PutKey(first));
        }
        let mut key = keys
            .iter()
            .find(|k| k.time.compare(time).is_eq())
            .cloned()
            .unwrap_or_else(|| Point::new(0, a, time, value.clone()));
        key.value = value.clone();
        key.curve = Curve::Hold;
        ops.push(Op::PutKey(key));
    }
    Ok(())
}
fn end_pose(d: &mut Doc) {
    d.state.motion.pose = None;
    d.refresh = true;
}
fn capture(p: &Project, id: theo_core::Id) -> Vec<(String, Value)> {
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
    let time = p.workspace.time;
    let mut extra = Vec::new();
    if id.0 == Kind::Object {
        if let Ok(item) = p.item(id) {
            if item.link("model").is_some() {
                extra.extend(["motionClip", "motionHold"]);
            } else {
                extra.push("shape");
                if matches!(item.values.get("shape"), Some(Value::Choice(shape)) if shape == "coast")
                {
                    extra.extend(["part", "dark", "bright"]);
                }
            }
            extra.push("material.color");
        }
    } else if let Ok(layer) = p.layer(id) {
        extra.extend(
            ["shape", "color", "outline", "radius", "stroke"]
                .into_iter()
                .filter(|s| layer.values.contains_key(*s)),
        );
    }
    for field in extra {
        if let Some(a) = appearance(p, id, field)
            && let Ok(v) = p.animated_at(&a, (time * p.motion_factor(a.0, "motion.speed")).into())
        {
            values.push((field.into(), v));
        }
    }
    values
}
fn poses(d: &mut Doc, ui: &mut Ui) {
    let ids = d.selection();
    let Some(&id) = ids.first() else { return };
    if ids
        .iter()
        .any(|i| !matches!(i.0, Kind::Object | Kind::Layer))
    {
        return;
    }
    let p = d.editor.project();
    let mut books = Vec::new();
    for &target in &ids {
        let book: Poses = match p.read_value(&target.at("motion.poses")) {
            Ok(Value::Text(s)) if !s.is_empty() => match serde_json::from_str(&s) {
                Ok(saved) => saved,
                Err(_) => {
                    ui.label("ポーズを読み取れません。");
                    return;
                }
            },
            _ => Poses::new(),
        };
        books.push((target, book));
    }
    let poses = &books[0].1;
    ui.separator();
    let name = &mut d.state.motion.pose_name;
    let save = ui
        .scope(|ui| {
            ui.add(
                TextEdit::singleline(name)
                    .desired_width(72.)
                    .hint_text("ポーズ名"),
            )
            .accessible_name("ポーズ名");
            ui.button("ポーズを残す").clicked()
        })
        .inner;
    if save {
        let free = (1..)
            .map(|n| format!("ポーズ{n}"))
            .find(|n| books.iter().all(|(_, book)| !book.contains_key(n)))
            .expect("番号は尽きない");
        let label = match name.trim() {
            "" => free.as_str(),
            typed => typed,
        };
        if books.iter().any(|(_, book)| book.contains_key(label)) {
            d.error = "同じ名前のポーズがあります。別の名前を付けてください。".into();
            return;
        }
        let mut ops = Vec::new();
        for (target, mut book) in books {
            book.insert(label.into(), capture(p, target));
            ops.push(Op::Set(
                target.at("motion.poses"),
                Value::Text(serde_json::to_string(&book).unwrap()),
            ));
        }
        name.clear();
        d.apply_ops(ops);
        return;
    }
    let common: Vec<_> = poses
        .keys()
        .filter(|label| books.iter().all(|(_, b)| b.contains_key(*label)))
        .collect();
    if !common.is_empty() {
        let mut action = None;
        ui.menu_button("ポーズを替える", |ui| {
            ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                for label in common {
                    ui.horizontal(|ui| {
                        if ui
                            .button(label.as_str())
                            .accessible_name(format!("{label}に替える"))
                            .clicked()
                        {
                            action = Some((label, false));
                            ui.close();
                        }
                        if ui
                            .button("このコマから")
                            .accessible_name(format!("{label}をこのコマから"))
                            .clicked()
                        {
                            action = Some((label, true));
                            ui.close();
                        }
                    });
                }
            });
        });
        if let Some((label, timed)) = action {
            let mut ops = Vec::new();
            for (target, book) in &books {
                if let Err(e) = look_ops(p, *target, &book[label], timed, &mut ops) {
                    d.error = e.into();
                    return;
                }
            }
            if !ops.is_empty() {
                d.apply_ops(ops);
            }
            return;
        }
    }
    if books.len() > 1 {
        return;
    }
    if pose(d).is_some() && ui.button("元のポーズに戻す").clicked() {
        d.state.motion.pose = None;
        d.refresh = true;
    }
    for (label, values) in books.remove(0).1 {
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
                let Some(a) = appearance(p, id, &s).or_else(|| match s.as_str() {
                    "position.x" | "position.y" | "position.z" | "scale.x" | "scale.y"
                    | "scale.z" | "size" => Some(id.at(&s)),
                    _ => None,
                }) else {
                    continue;
                };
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
    let span = ac.span(dt);
    ac.remove_fix(dt);
    if v != 0. {
        if let Some(width) = span {
            ac.spans.push((dt, width));
        }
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
        out.edit("ポーズを残す", "ポーズの名前", |d, ui, _| {
            poses(d, ui)
        });
    }
    if d.state.motion.pose.is_some() && pose(d).is_some() {
        out.selected("元のポーズに戻す", "ポーズ", end_pose);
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

#[test]
fn paste_two_layers_as_one_change_of_visibility() {
    use theo_core::{Content, Id as Target, Layer};
    let mut p = Project::new("重なり".into(), 32, 32).unwrap();
    let stage = p.selected_stage();
    let front = p.layers()[0].uid();
    let back = Target(Kind::Layer, 2);
    p.workspace.time = 0.5;
    let mut d = Doc::new(crate::ui::tests::root(), p, false);
    d.editor
        .manual(vec![
            Op::Layer(
                Box::new(Layer::screen(2, stage, "奥".into(), Content::Raster)),
                1,
            ),
            Op::Set(back.at("visible"), Value::Bool(false)),
        ])
        .unwrap();
    let mut ops = Vec::new();
    for (id, visible) in [(front, false), (back, true)] {
        look_ops(
            d.editor.project(),
            id,
            &[("visible".into(), Value::Bool(visible))],
            true,
            &mut ops,
        )
        .unwrap();
    }
    d.apply_ops(ops);
    d.state.motion.selected = d
        .editor
        .project()
        .motion_keys()
        .iter()
        .map(|k| k.id)
        .collect();
    keyboard(&mut d, "copy");
    seek(&mut d, 1.);
    keyboard(&mut d, "paste");
    let p = d.editor.project();
    for (id, visible) in [(front, false), (back, true)] {
        let a = id.at("visible");
        assert_eq!(
            p.animated_at(&a, 1.0.into()).unwrap(),
            Value::Bool(!visible)
        );
        assert_eq!(p.animated_at(&a, 1.5.into()).unwrap(), Value::Bool(visible));
    }
    d.editor.undo();
    assert_eq!(
        d.editor
            .project()
            .animated_at(&front.at("visible"), 1.0.into())
            .unwrap(),
        Value::Bool(false)
    );
}
