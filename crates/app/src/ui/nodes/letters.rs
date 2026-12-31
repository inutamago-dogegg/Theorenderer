use super::*;
use controls::field;
use theo_core::{Frame as Stage, placement::CopyPose, typography::Settings};

pub(in crate::ui) fn delay_node(d: &Doc) -> Option<Obj> {
    let id = *d.selection().first()?;
    let p = d.displayed();
    let layer = p.layer(id).ok()?;
    if layer.content != Content::Text || p.fixed().contains(&id) {
        return None;
    }
    let node = layer.values.get("pattern")?.id()?;
    matches!(p.item(node).ok()?.values.get("textUnit"),Some(Value::Choice(v)) if matches!(v.as_str(),"letter"|"word"|"line")).then_some(node)
}

pub(in crate::ui) fn delay_band(d: &mut Doc, ui: &mut Ui, node: Obj) {
    let p = d.displayed();
    let end = motion::duration(p).clamp(0.001, 3600.);
    let addr = node.at("textDelay");
    let delay = p
        .read_value(&addr)
        .ok()
        .and_then(|x| x.number().ok())
        .unwrap_or(0.);
    ui.horizontal(|ui| {
        ui.label(format!("始まりの差　{delay:.3} 秒"));
        let (rect, r) = ui.allocate_exact_size(
            vec2(ui.available_width().max(24.), 24.),
            Sense::click_and_drag(),
        );
        r.widget_info(|| WidgetInfo::labeled(Role::Slider, true, "始まりの差"));
        let track = rect.shrink2(vec2(4., 6.));
        let x = track.left() + track.width() * (delay / end).min(1.) as f32;
        ui.painter().rect_filled(track, 3, PANEL);
        ui.painter().rect_filled(
            Rect::from_min_max(track.min, pos2(x, track.bottom())),
            3,
            DARK,
        );
        ui.painter()
            .circle_filled(pos2(x, track.center().y), 6., DARK);
        if (r.dragged() || r.clicked())
            && !ui.input(|i| i.key_pressed(Key::Escape))
            && let Some(pos) = r.interact_pointer_pos()
        {
            let seconds = f64::from(((pos.x - track.left()) / track.width()).clamp(0., 1.)) * end;
            controls::change(d, vec![Op::Set(addr, Value::Number(seconds))], r.dragged());
        }
    });
}

pub(super) const LAYOUTS: [(&str, &str); 2] = [("線", "curve"), ("円", "circle")];

pub(super) fn rule(item: Item, size: f64) -> Item {
    item.with("textUnit", Value::Choice("letter".into()))
        .with("bend", Value::Number(0.))
        .with("spacing", Value::Number((size * 1.15).clamp(1., 100000.)))
}

fn choices(d: &mut Doc, ui: &mut Ui, f: &Stage, node: Obj, key: &str, items: &[(&str, &str)]) {
    let current = match value(f, node, key) {
        Some(Value::Choice(v)) => v.as_str(),
        _ => items[0].1,
    };
    ui.horizontal_wrapped(|ui| {
        for &(label, kind) in items {
            if ui.choice(current == kind, label).clicked() {
                d.apply_ops(vec![Op::Set(node.at(key), Value::Choice(kind.into()))]);
            }
        }
    });
}

fn guide(d: &mut Doc, ui: &mut Ui, f: &Stage, node: Obj) {
    let path = value(f, node, "textPath").and_then(Value::id);
    let line = match value(f, node, "textLine") {
        Some(Value::Text(s)) => s.as_str(),
        _ => "",
    };
    let mut lines = Vec::new();
    for l in d.displayed().layers_in(f.stage) {
        if let Content::Vector(paths) = &l.content {
            for (i, stroke) in paths.iter().enumerate() {
                if stroke.points.len() >= 2 {
                    lines.push((
                        l.uid(),
                        stroke.id.to_string(),
                        format!("{}　{}本目", l.name, i + 1),
                    ));
                }
            }
        }
    }
    ui.horizontal_wrapped(|ui| {
        for (label, kind) in LAYOUTS {
            let active = path.is_none()
                && matches!(value(f,node,"layout"),Some(Value::Choice(v)) if v==kind);
            if ui.choice(active, label).clicked() {
                d.apply_ops(vec![
                    Op::Set(node.at("layout"), Value::Choice(kind.into())),
                    Op::Set(node.at("textPath"), Value::Ref(None)),
                ]);
            }
        }
        let label = lines
            .iter()
            .find(|(id, key, _)| Some(*id) == path && key == line)
            .map_or(
                if path.is_some() {
                    "線を選び直す"
                } else {
                    "描いた線"
                },
                |x| x.2.as_str(),
            );
        ui.add_enabled_ui(!lines.is_empty(), |ui| {
            let combo = ComboBox::from_id_salt("text_path")
                .selected_text(label)
                .width(108.)
                .show_ui(ui, |ui| {
                    for (id, key, title) in &lines {
                        if ui
                            .choice(Some(*id) == path && key == line, title.as_str())
                            .clicked()
                        {
                            d.apply_ops(vec![
                                Op::Set(node.at("textPath"), Value::Ref(Some(*id))),
                                Op::Set(node.at("textLine"), Value::Text(key.clone())),
                            ]);
                        }
                    }
                });
            ui.ctx()
                .accesskit_node_builder(combo.response.id, |n| n.set_label("沿わせる線"));
        });
    });
    if path.is_none() {
        field(d, ui, f, node, "spacing", "間隔 px");
        if matches!(value(f,node,"layout"),Some(Value::Choice(v)) if v=="curve") {
            field(d, ui, f, node, "bend", "隣との角度 °");
        }
    }
    let mut follow = value(f, node, "followPath") == Some(&Value::Bool(true));
    if ui.checkbox(&mut follow, "線に沿って傾ける").changed() {
        d.apply_ops(vec![Op::Set(node.at("followPath"), Value::Bool(follow))]);
    }
    field(d, ui, f, node, "turn", "回転角 °");
}

fn settings(d: &Doc, id: Obj) -> Option<Settings> {
    Settings::read(&d.displayed().layer(id).ok()?.values).ok()
}

fn save(d: &mut Doc, id: Obj, s: Settings, drag: bool) {
    match s.op(id) {
        Ok(op) if drag => d.preview_ops(vec![op]),
        Ok(op) => d.apply_ops(vec![op]),
        Err(_) => d.error = "文字の調整を保存できません。本文を分けてください".into(),
    }
}

pub(super) fn move_letter(d: &mut Doc, id: Obj, slot: i64, delta: [f32; 3]) {
    let Some(mut s) = settings(d, id) else { return };
    let fix = s.fixes.entry(slot as usize).or_default();
    for (x, dx) in fix.offset.iter_mut().zip(delta) {
        *x = (*x + f64::from(dx)).clamp(-100000., 100000.);
    }
    save(d, id, s, true);
}

fn individual(d: &mut Doc, ui: &mut Ui, f: &Stage, id: Obj, poses: &[CopyPose], slot: &mut i64) {
    let Some(mut s) = settings(d, id) else { return };
    let Some(i) = poses.iter().position(|p| p.slot == *slot) else {
        return;
    };
    let mut index = i + 1;
    ui.horizontal(|ui| {
        ui.label("一字だけ直す");
        ui.add(widgets::number(
            "何番目",
            DragValue::new(&mut index)
                .range(1..=poses.len())
                .suffix(" 番目"),
        ));
    });
    *slot = poses[index - 1].slot;
    let key = *slot as usize;
    let old = s.fixes.get(&key).cloned().unwrap_or_default();
    let mut fix = old.clone();
    let mut drag = false;
    let [x, y] = &mut fix.offset;
    for (label, v) in [("左右", x), ("上下", y), ("大きさ", &mut fix.scale)] {
        let mut field = DragValue::new(v);
        field = if label == "大きさ" {
            field.range(0.01..=10.).speed(0.01).suffix(" 倍")
        } else {
            field.range(-100000.0..=100000.).suffix(" px")
        };
        ui.horizontal(|ui| {
            ui.label(label);
            drag |= ui.add(widgets::number(label, field)).dragged();
        });
    }
    let rgb = fix.color.unwrap_or_else(|| match value(f, id, "color") {
        Some(Value::Color(c)) => *c,
        _ => [0., 0., 0., 1.],
    });
    let mut rgb = shown(rgb);
    ui.horizontal(|ui| {
        ui.label("色");
        if crate::ui::widgets::swatch(ui, "一字の色", &mut rgb).changed() {
            fix.color = Some(kept(rgb));
        }
        if s.fixes.contains_key(&key) && ui.button("この一つの変更を戻す").clicked() {
            fix = Default::default();
        }
    });
    if fix != old && !ui.input(|i| i.key_pressed(Key::Escape)) {
        if fix == Default::default() {
            s.fixes.remove(&key);
        } else {
            s.fixes.insert(key, fix);
        }
        save(d, id, s, drag);
    }
}

/// 文字の色は画面で見える値で残す。色見本には、明るさに比例した値を渡す。
pub(super) fn shown(c: [f64; 4]) -> [f32; 4] {
    light(Value::Color(c)).map(|x| x as f32)
}
pub(super) fn light(c: Value) -> [f64; 4] {
    match theo_core::fields::light(c) {
        Value::Color(c) => c,
        _ => [0., 0., 0., 1.],
    }
}
pub(super) fn kept(c: [f32; 4]) -> [f64; 4] {
    match theo_core::fields::seen(Value::Color(c.map(f64::from))) {
        Value::Color(c) => c,
        _ => [0., 0., 0., 1.],
    }
}
pub(super) fn controls(
    d: &mut Doc,
    ui: &mut Ui,
    f: &Stage,
    id: Obj,
    node: Obj,
    poses: &[CopyPose],
    slot: &mut i64,
) {
    ui.spacing_mut().interact_size.y = 24.;
    if ui.button("文字を打ち替える").clicked() {
        d.edit_arranged_text(id);
    }
    choices(
        d,
        ui,
        f,
        node,
        "textUnit",
        &[
            ("一字ずつ", "letter"),
            ("語ごと", "word"),
            ("行ごと", "line"),
        ],
    );
    guide(d, ui, f, node);
    controls::text_size(d, ui, f, id);
    ui.separator();
    ui.label("始まる順");
    choices(
        d,
        ui,
        f,
        node,
        "textOrder",
        &[
            ("前から", "forward"),
            ("後ろから", "reverse"),
            ("真ん中から", "center"),
            ("ばらばら", "random"),
        ],
    );
    ui.collapsing("動き始めの姿", |ui| {
        for (k, label) in [
            ("textStart", "開始 秒"),
            ("textDuration", "動く時間 秒"),
            ("textX", "左右 px"),
            ("textY", "上下 px"),
            ("textScale", "大きさ %"),
            ("textTurn", "回転 °"),
            ("textAlpha", "不透明度 %"),
        ] {
            field(d, ui, f, node, k, label);
        }
        let mut tint = value(f, node, "textTint") == Some(&Value::Bool(true));
        ui.horizontal(|ui| {
            if ui.checkbox(&mut tint, "初めの色").changed() {
                d.apply_ops(vec![Op::Set(node.at("textTint"), Value::Bool(tint))]);
            }
            if tint && let Some(Value::Color(c)) = value(f, node, "textColor") {
                let mut rgb = shown(*c);
                if crate::ui::widgets::swatch(ui, "動き始めの色", &mut rgb).changed() {
                    d.apply_ops(vec![Op::Set(node.at("textColor"), Value::Color(kept(rgb)))]);
                }
            }
        });
    });
    ui.separator();
    individual(d, ui, f, id, poses, slot);
}

pub(super) fn input(
    d: &mut Doc,
    ui: &mut Ui,
    selection: &direct::Selection,
    response: &Response,
    image: Rect,
) -> bool {
    let id = selection.id;
    if !d
        .displayed()
        .layer(id)
        .is_ok_and(|l| l.content == Content::Text)
    {
        return false;
    }
    if !d.editing_letters() {
        return false;
    }
    d.letter_input(
        ui,
        image,
        response.hover_pos().unwrap_or(image.center()),
        false,
        false,
    )
}
