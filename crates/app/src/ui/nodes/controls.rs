use super::*;
use theo_core::{Frame as Stage, placement::CopyPose};

pub(super) const LAYOUTS: [(&str, &str); 3] =
    [("曲線", "curve"), ("格子", "grid"), ("円", "circle")];

fn set(d: &mut Doc, id: Obj, k: &str, v: Value) {
    change(d, vec![Op::Set(id.at(k), v)], false)
}
pub(super) fn change(d: &mut Doc, ops: Vec<Op>, dragging: bool) {
    let Some(ops) = motion::transform(d, ops) else {
        return;
    };
    if ops.is_empty() {
        d.cancel_preview()
    } else if dragging {
        d.preview_ops(ops)
    } else {
        d.apply_ops(ops)
    }
}
pub(super) fn text_size(d: &mut Doc, ui: &mut Ui, f: &Stage, id: Obj) {
    if d.solo || d.settings_hidden || d.color_open || d.state.motion.open {
        field(d, ui, f, id, "size", "大きさ");
    } else if d.selected_letters().is_some_and(|[a, b]| a < b) {
        field(d, ui, f, id, "size", "全文の大きさ");
    }
}
pub(super) fn field(d: &mut Doc, ui: &mut Ui, f: &Stage, id: Obj, k: &str, label: &str) {
    let a = id.at(k);
    let spec = theo_core::fields::lookup(&a).unwrap();
    let mut x = number(f, id, k);
    let integer = matches!(k, "copies" | "columns" | "sides" | "branches");
    let mut drag = DragValue::new(&mut x).speed(
        if integer || id.0 == Kind::Layer || matches!(k, "turn" | "bend") {
            1.
        } else {
            0.02
        },
    );
    if let Some((min, max)) = spec.range {
        drag = drag.range(min..=max)
    }
    if k == "size" {
        drag = drag.range(1.0..=512.)
    }
    if matches!(k, "width" | "height") {
        drag = drag.range(1.0..=100000.)
    }
    if integer {
        drag = drag.fixed_decimals(0)
    } else if matches!(k, "spread" | "spacing" | "bend" | "turn") {
        drag = drag.custom_formatter(|v, _| {
            let rounded = format!("{:.2}", if v.abs() < 0.005 { 0. } else { v });
            rounded
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
        });
    }
    let (label, unit) = crate::ui::widgets::unit(label);
    let r = crate::ui::widgets::setting(ui, label, |ui, _| {
        ui.add(crate::ui::widgets::number(label, drag.suffix(unit)))
    });
    if matches!(
        k,
        "length" | "thickness" | "sides" | "branches" | "faceDepth" | "sizeVariation"
    ) {
        r.context_menu(|ui| super::button(d, ui, a.clone()));
    }
    if r.changed() && !ui.input(|i| i.key_pressed(Key::Escape)) {
        let op = Op::Set(a, Value::Number(if integer { x.round() } else { x }));
        change(d, vec![op], r.dragged())
    }
}
fn choice<'a>(f: &'a Stage, id: Obj, k: &str) -> &'a str {
    match value(f, id, k) {
        Some(Value::Choice(s)) => s,
        _ => "",
    }
}
pub(super) fn edit(
    d: &mut Doc,
    ui: &mut Ui,
    f: &Stage,
    id: Obj,
    node: Obj,
    poses: &[CopyPose],
    (slot, section): (&mut i64, Option<&str>),
) {
    let layout = choice(f, node, "layout");
    let count = poses.len();
    let start = poses[0].slot;

    if section == Some("並べ方") {
        ui.strong("並べ方");
        ui.vertical(|ui| {
            ui.horizontal_wrapped(|ui| {
                for (label, kind) in LAYOUTS {
                    if ui.choice(layout == kind, label).clicked() {
                        if layout == "surface" {
                            d.apply_ops(vec![
                                Op::Set(node.at("scatterFace"), Value::Ref(None)),
                                Op::Set(node.at("layout"), Value::Choice(kind.into())),
                            ]);
                        } else {
                            set(d, node, "layout", Value::Choice(kind.into()))
                        }
                    }
                }
            });
            if id.0 == Kind::Object {
                let faces: Vec<_> = d
                    .displayed()
                    .items(Kind::Object)
                    .filter(|o| o.stage == Some(f.stage) && o.id != id)
                    .filter_map(|o| {
                        let source = placement::generator(f, o.id);
                        if matches!(choice(f, o.id, "shape"), "" | "group")
                            || source
                                .is_some_and(|n| n == node || choice(f, n, "layout") == "surface")
                        {
                            return None;
                        }
                        let Some(Value::Text(name)) = value(f, o.id, "name") else {
                            return None;
                        };
                        Some((o.id, name))
                    })
                    .collect();
                if !faces.is_empty() || layout == "surface" {
                    let selected = value(f, node, "scatterFace").and_then(Value::id);
                    let current = faces.iter().find(|(source, _)| Some(*source) == selected);
                    let label = if layout == "surface" {
                        current.map_or("面を選び直す", |(_, name)| name.as_str())
                    } else {
                        "面にばらまく"
                    };
                    let choice = ComboBox::from_id_salt(("scatter", node))
                        .selected_text(label)
                        .show_ui(ui, |ui| {
                            for &(source, name) in &faces {
                                if ui
                                    .choice(
                                        layout == "surface" && Some(source) == selected,
                                        name.as_str(),
                                    )
                                    .clicked()
                                {
                                    d.apply_ops(vec![
                                        Op::Set(node.at("scatterFace"), Value::Ref(Some(source))),
                                        Op::Set(
                                            node.at("wholeSurface"),
                                            Value::Bool(
                                                !placement::generator(f, source)
                                                    .is_some_and(|n| f.outlines.contains_key(&n)),
                                            ),
                                        ),
                                        Op::Set(node.at("layout"), Value::Choice("surface".into())),
                                    ]);
                                    ui.close();
                                }
                            }
                        });
                    ui.ctx().accesskit_node_builder(choice.response.id, |n| {
                        n.set_label("面にばらまく")
                    });
                }
            }
            if layout == "surface" && id.0 == Kind::Object {
                let whole = value(f, node, "wholeSurface") == Some(&Value::Bool(true));
                if value(f, node, "scatterFace")
                    .and_then(Value::id)
                    .and_then(|i| placement::generator(f, i))
                    .is_some_and(|n| f.outlines.contains_key(&n))
                {
                    ui.horizontal_wrapped(|ui| {
                        for (on, name) in [(false, "上面"), (true, "立体全体")] {
                            if ui.choice(whole == on, name).clicked() {
                                set(d, node, "wholeSurface", Value::Bool(on));
                            }
                        }
                    });
                }
                if whole {
                    field(d, ui, f, node, "sizeVariation", "大きさのばらつき %");
                }
                let mut seed = match value(f, node, "seed") {
                    Some(Value::Int(i)) => *i,
                    _ => 0,
                };
                let r = crate::ui::widgets::setting(ui, "種", |ui, _| {
                    ui.add(crate::ui::widgets::number("種", DragValue::new(&mut seed)))
                });
                if r.changed() {
                    change(
                        d,
                        vec![Op::Set(node.at("seed"), Value::Int(seed))],
                        r.dragged(),
                    )
                }
            }
            field(d, ui, f, node, "copies", "数");
            ui.horizontal_wrapped(|ui| {
                if count < 10000 && ui.button("先頭に追加").clicked() {
                    change(
                        d,
                        vec![
                            Op::Set(node.at("first"), Value::Int(start - 1)),
                            Op::Set(node.at("copies"), Value::Number((count + 1) as f64)),
                        ],
                        false,
                    )
                }
                if count > 1 && ui.button("末尾を減らす").clicked() {
                    set(d, node, "copies", Value::Number((count - 1) as f64))
                }
            });
            if layout != "surface" {
                field(
                    d,
                    ui,
                    f,
                    node,
                    "spacing",
                    if id.0 == Kind::Object {
                        "間隔 m"
                    } else {
                        "間隔 px"
                    },
                );
            }
            if layout == "curve" {
                field(d, ui, f, node, "bend", "隣との角度 °")
            }
            if layout == "grid" {
                field(d, ui, f, node, "columns", "列数")
            }
            field(d, ui, f, node, "turn", "回転角 °");
            if layout != "surface" {
                let spread = if id.0 == Kind::Object {
                    "位置のずれ m"
                } else {
                    "位置のずれ px"
                };
                field(d, ui, f, node, "spread", spread);
            }
            if !matches!(layout, "grid" | "surface") {
                let mut follow = value(f, node, "followPath") == Some(&Value::Bool(true));
                if crate::ui::widgets::toggle(ui, "道に沿わせる", &mut follow).changed() {
                    set(d, node, "followPath", Value::Bool(follow))
                }
            }
        });
        if id.0 == Kind::Layer {
            ui.vertical(|ui| {
                ui.label("列の起点");
                if let Some(Value::Color(c)) = value(f, id, "color") {
                    let text = d.editor.project().keeps_seen_color(&id.at("color"));
                    let mut rgb = if text {
                        letters::shown(*c)
                    } else {
                        c.map(|x| x as f32)
                    };
                    crate::ui::widgets::setting(ui, "全体の色", |ui, _| {
                        if crate::ui::widgets::swatch(ui, "全体の色", &mut rgb).changed() {
                            let c = if text {
                                letters::kept(rgb)
                            } else {
                                rgb.map(f64::from)
                            };
                            set(d, id, "color", Value::Color(c))
                        }
                    });
                }
                field(d, ui, f, id, "position.x", "左右");
                field(d, ui, f, id, "position.y", "上下");
            });
        }
    }
    if section == Some("一つだけ直す") {
        let fixes = placement::fixes(f, node);
        ui.separator();
        ui.vertical(|ui| {
            individual(d, ui, f, id, node, poses, (slot, false));
        });
        for (&missing, &fix) in &fixes {
            if !(start..start + count as i64).contains(&missing) {
                ui.push_id(fix, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("行き先がない直し　元の{}番目", missing - start + 1));
                        if ui
                            .add_enabled(
                                !fixes.contains_key(slot),
                                eframe::egui::Button::new("選んだものに付け直す"),
                            )
                            .clicked()
                        {
                            set(d, fix, "element", Value::Element(node, slot.to_string()))
                        }
                    });
                });
            }
        }
    }
    if id.0 == Kind::Object || section != Some("並べた物の形") {
        return;
    }
    if d.displayed()
        .layer(id)
        .is_ok_and(|l| l.content == Content::Text)
    {
        ui.vertical(|ui| {
            if ui.button("文字を打ち替える").clicked() {
                d.edit_arranged_text(id);
            }
            if ui.button("一字ずつ").clicked() {
                set(d, node, "textUnit", Value::Choice("letter".into()));
            }
            text_size(d, ui, f, id);
        });
    } else {
        ui.horizontal_wrapped(|ui| {
            for (label, s) in [("四角", "rect"), ("丸", "circle")] {
                if ui
                    .choice(
                        matches!(value(f,id,"shape"),Some(Value::Text(t)) if t==s),
                        label,
                    )
                    .clicked()
                {
                    set(d, id, "shape", Value::Text(s.into()))
                }
            }
        });
        field(d, ui, f, id, "width", "幅");
        field(d, ui, f, id, "height", "高さ");
    }
}
pub(in crate::ui) fn shape_settings(d: &mut Doc, ui: &mut Ui, id: Obj) {
    let mut cache = theo_core::Cache::default();
    let p = d.displayed();
    let Ok(f) = theo_core::evaluate(p, p.selected_stage(), p.workspace.time.into(), &mut cache)
    else {
        return;
    };
    let generator = placement::generator(f, id);
    let node = generator.unwrap_or_else(|| d.editor.project().next_id(Kind::Node));

    let active = d.state.nodes.faces == Some(id);
    let push = ui.choice(active, "面を押し出す");
    #[cfg(feature = "replay")]
    crate::ui::replay::mark("面を押し出す", &push);
    if push.clicked() {
        if active {
            end_faces(d)
        } else {
            d.state.nodes.faces = Some(id)
        }
    }
    if matches!(value(f,node,"pickedFaces"),Some(Value::Text(s)) if !s.is_empty()) {
        field(d, ui, f, node, "faceDepth", "押し出す長さ m");
    }
    let other = value(f, node, "operand").and_then(Value::id);
    let candidates: Vec<_> = d
        .displayed()
        .items(Kind::Object)
        .filter(|o| {
            o.stage == Some(f.stage)
                && o.id != id
                && choice(f, o.id, "shape") != "group"
                && placement::generator(f, o.id) != Some(node)
        })
        .map(|o| {
            (
                o.id,
                match value(f, o.id, "name") {
                    Some(Value::Text(s)) if !s.is_empty() => s.clone(),
                    _ => "物体".into(),
                },
            )
        })
        .collect();
    if !candidates.is_empty() || other.is_some() {
        ui.strong("形の足し引き");
        let combo = ComboBox::from_id_salt(("operand", node))
            .selected_text(
                candidates
                    .iter()
                    .find(|(i, _)| Some(*i) == other)
                    .map_or("相手の形", |(_, s)| s.as_str()),
            )
            .show_ui(ui, |ui| {
                for (i, name) in &candidates {
                    if ui.choice(Some(*i) == other, name.as_str()).clicked() {
                        shape_change(d, f, id, "operand", Value::Ref(Some(*i)));
                        ui.close();
                    }
                }
            });
        ui.ctx()
            .accesskit_node_builder(combo.response.id, |n| n.set_label("相手の形"));
        if other.is_some() {
            ui.horizontal_wrapped(|ui| {
                for (k, name) in [
                    ("none", "別々に戻す"),
                    ("union", "合わせる"),
                    ("cut", "抜く"),
                    ("common", "重なりだけ残す"),
                ] {
                    if ui.choice(choice(f, node, "combine") == k, name).clicked() {
                        set(d, node, "combine", Value::Choice(k.into()));
                    }
                }
            });
        }
    }

    let original = matches!(choice(f, node, "form"), "" | "original");
    let size = match value(f, id, "size") {
        Some(Value::Vec3(v)) => Some(*v),
        _ if original && choice(f, id, "shape") == "box" => Some([1.; 3]),
        _ => None,
    };
    if let Some(mut dims) = size
        && registry::applies(d.displayed(), id, "size")
    {
        for (i, name) in ["幅", "高さ", "奥行き"].into_iter().enumerate() {
            let response = widgets::setting(ui, name, |ui, _| {
                ui.add(widgets::number(
                    name,
                    DragValue::new(&mut dims[i])
                        .speed(0.01)
                        .suffix(" m")
                        .update_while_editing(false),
                ))
            });
            if response.changed() && !ui.input(|i| i.key_pressed(Key::Escape)) {
                change(
                    d,
                    vec![Op::Set(id.at("size"), Value::Vec3(dims))],
                    response.dragged(),
                );
            }
        }
    }
    for row in d.rows_for(vec![id]) {
        if original
            && matches!(row.field.name, "cornerRadius" | "detail")
            && registry::applies(d.displayed(), id, row.field.name)
        {
            d.show_row(ui, &row, &REG);
        }
    }
    if choice(f, id, "shape") != "glb" || !original {
        forms(d, ui, f, id, node);
    }
}

fn forms(d: &mut Doc, ui: &mut Ui, f: &Stage, id: Obj, node: Obj) {
    let form = choice(f, node, "form");
    ui.horizontal_wrapped(|ui| {
        for (label, k) in [
            ("元の形", "original"),
            ("街灯", "lamp"),
            ("管", "tube"),
            ("押し出し", "extrude"),
            ("回転", "lathe"),
            ("分岐", "branch"),
        ] {
            if ui
                .choice(form == k || (form.is_empty() && k == "original"), label)
                .clicked()
                && k != form
                && !(k == "original" && form.is_empty())
            {
                shape_change(d, f, id, "form", Value::Choice(k.into()))
            }
        }
    });
    let outline = matches!(form, "face" | "solid");
    let mut picked = None;
    let mut invalid = false;
    let selection = value(f, node, "outlineLayer").and_then(Value::id);
    let line = value(f, node, "outlineLine");
    let selected_line = selection.and_then(|id| {
        let layer = d.displayed().layer(id).ok()?;
        let Content::Vector(lines) = &layer.content else {
            return None;
        };
        let Some(Value::Text(key)) = line else {
            return None;
        };
        let stroke = key.parse::<u64>().ok()?;
        let index = lines.iter().position(|l| l.id == stroke)?;
        Some(format!("{}　{}本目", layer.name, index + 1))
    });
    let label = if outline {
        selected_line.as_deref().unwrap_or("線を選び直す")
    } else {
        "線から面を作る"
    };
    let choice = ComboBox::from_id_salt(("outline", node))
        .selected_text(label)
        .show_ui(ui, |ui| {
            let mut found = false;
            for layer in d.displayed().layers_in(f.stage) {
                let Content::Vector(lines) = &layer.content else {
                    continue;
                };
                for (index, stroke) in lines.iter().enumerate() {
                    found = true;
                    let key = Value::Text(stroke.id.to_string());
                    let active = outline && selection == Some(layer.uid()) && line == Some(&key);
                    if ui
                        .choice(active, format!("{}　{}本目", layer.name, index + 1))
                        .clicked()
                    {
                        if let Some(shape) = placement::Outline::from_line(stroke) {
                            picked = Some((layer.uid(), key, shape.points));
                        } else {
                            invalid = true;
                        }
                        ui.close();
                    }
                }
            }
            if !found {
                ui.label("線がありません");
            }
        });
    ui.ctx()
        .accesskit_node_builder(choice.response.id, |n| n.set_label("線から面を作る"));
    if invalid {
        d.error = "線から面を作れません。交差のない閉じた線を選んでください".into();
    }
    if let Some((layer, key, points)) = picked {
        d.apply_ops(shape_ops(
            f,
            id,
            node,
            vec![
                Op::Set(node.at("outlineLayer"), Value::Ref(Some(layer))),
                Op::Set(node.at("outlineLine"), key),
                Op::Set(node.at("outlinePoints"), Value::Points(points)),
                Op::Set(
                    node.at("form"),
                    Value::Choice(if form == "solid" { "solid" } else { "face" }.into()),
                ),
            ],
        ));
    }
    if outline {
        if f.broken_outlines.contains(&node) {
            ui.label("線から面を作れません。輪郭を選び直してください");
        }
        ui.horizontal_wrapped(|ui| {
            for (k, title) in [("face", "面"), ("solid", "輪郭を押し出す")] {
                if ui.choice(form == k, title).clicked() {
                    set(d, node, "form", Value::Choice(k.into()));
                }
            }
        });
    }
    if !matches!(form, "" | "original") {
        if form != "face" {
            field(d, ui, f, node, "length", "長さ m");
        }
        field(
            d,
            ui,
            f,
            node,
            "thickness",
            if outline {
                "輪郭の半径 m"
            } else {
                "半径 m"
            },
        );
        if !outline {
            field(d, ui, f, node, "sides", "断面の辺");
        }
        if form == "branch" {
            field(d, ui, f, node, "branches", "枝の数")
        }
        ui.collapsing("点と面を確かめる", |ui| {
            if let Some(g) = render::scene::procedural::geometry(f, node) {
                let key = ui.make_persistent_id("faces");
                let mut face = ui.data(|m| m.get_temp::<bool>(key)).unwrap_or(false);
                ui.horizontal_wrapped(|ui| {
                    ui.choose(&mut face, false, "点の位置");
                    ui.choose(&mut face, true, "面の向き");
                    ui.label("左右　高さ　奥行き");
                });
                ui.data_mut(|m| m.insert_temp(key, face));
                let rows = if face { g.faces.len() } else { g.points.len() };
                ScrollArea::vertical()
                    .id_salt(face)
                    .max_height(126.)
                    .show_rows(
                        ui,
                        ui.text_style_height(&TextStyle::Body),
                        rows,
                        |ui, range| {
                            for i in range {
                                let v = if face { g.normal(i) } else { g.points[i] };
                                ui.monospace(format!(
                                    "{:4}   {:7.3}   {:7.3}   {:7.3}",
                                    i + 1,
                                    v.x,
                                    v.y,
                                    v.z
                                ));
                            }
                        },
                    );
            }
        });
    }
}

pub(super) fn individual(
    d: &mut Doc,
    ui: &mut Ui,
    f: &Stage,
    id: Obj,
    node: Obj,
    poses: &[CopyPose],
    (slot, values): (&mut i64, bool),
) {
    let fixes = placement::fixes(f, node);
    let start = poses[0].slot;
    let count = poses.len();
    let group = Id::unique(("placement-slot", &d.displayed().project_id, id)).with("group");
    let mut selected = ui
        .data(|m| m.get_temp::<Set<i64>>(group))
        .unwrap_or_default();
    selected.retain(|i| (start..start + count as i64).contains(i));
    let previous = *slot;
    if !values {
        ui.strong(if selected.len() > 1 {
            format!("{}個を選択", selected.len())
        } else if node == id {
            "点".into()
        } else {
            "一つだけ直す".into()
        });
    }
    let mut index = *slot - start + 1;
    crate::ui::widgets::setting(ui, "何番目", |ui, _| {
        if ui
            .add(crate::ui::widgets::number(
                "何番目",
                DragValue::new(&mut index)
                    .range(1..=count as i64)
                    .suffix(" 番目"),
            ))
            .changed()
        {
            *slot = start + index - 1
        }
    });
    if ui.button("最後を選ぶ").clicked() {
        *slot = start + count as i64 - 1
    }
    if previous != *slot {
        selected.clear();
        ui.data_mut(|m| m.remove::<Set<i64>>(group));
    }
    selected.remove(slot);
    let slots = std::iter::once(*slot).chain(selected).collect::<Vec<_>>();
    let old = fixes.get(slot).copied();
    let candidate = old.unwrap_or_else(|| d.editor.project().next_id(Kind::Node));
    let mut calculate = None;
    let mut name = match old.and_then(|i| value(f, i, "copyName")) {
        Some(Value::Text(s)) => s.clone(),
        _ => String::new(),
    };
    let mut extras: Map<i64, Vec<Obj>> = Map::new();
    for (a, r) in &f.values {
        if a.1 == "element"
            && let Value::Element(owner, key) = &r.value
            && *owner == node
            && let Some((index, _)) = key.split_once(':')
            && let Ok(index) = index.parse::<i64>()
        {
            extras.entry(index).or_default().push(a.0);
        }
    }
    let named = extras.remove(slot).unwrap_or_default();
    let read_name = |i| match value(f, i, "copyName") {
        Some(Value::Text(n)) => n.clone(),
        _ => String::new(),
    };
    let text = d.editor.project().keeps_seen_color(&id.at("color"));
    let mut change = |key: &str, v: Value, drag: bool| {
        let mut changes = vec![(key, v)];
        if key == "color" {
            changes.push(("tinted", Value::Bool(true)))
        }
        let ops = direct::batch(d, f, node, &slots, changes, drag);
        if drag {
            d.preview_ops(ops)
        } else {
            d.apply_ops(ops)
        }
    };
    for (key, label) in [
        ("shiftX", "左右"),
        (
            "shiftY",
            if id.0 == Kind::Object {
                "奥行き"
            } else {
                "上下"
            },
        ),
        ("lift", "高さ"),
        ("copyTurn", "回転 °"),
        ("copyScale", "大きさ %"),
        ("copyAlpha", "濃さ %"),
        ("copyDelay", "時間のずれ 秒"),
        ("copyValue", "値"),
    ] {
        if values != (key == "copyValue") {
            continue;
        }
        if (key == "lift" && id.0 == Kind::Layer) || (key == "copyTurn" && node == id) {
            continue;
        }
        if key == "copyValue" && slots.len() > 1 {
            continue;
        }
        if key == "copyValue" {
            ui.push_id((node, *slot), |ui| {
                let r = crate::ui::widgets::setting(ui, "値の名前", |ui, label| {
                    ui.add(eframe::egui::TextEdit::singleline(&mut name).desired_width(90.))
                        .labelled_by(label.id)
                });
                if r.changed() && !named.iter().any(|&i| read_name(i).trim() == name.trim()) {
                    change("copyName", Value::Text(name.clone()), false);
                }
            });
        }
        let label = if key == "copyValue" && !name.trim().is_empty() {
            name.as_str()
        } else {
            label
        };
        let (label, unit) = crate::ui::widgets::unit(label);
        let initial = if matches!(key, "copyScale" | "copyAlpha") {
            100.
        } else {
            0.
        };
        let mut x = old.map_or(initial, |i| number(f, i, key));
        let mixed = slots
            .iter()
            .any(|s| fixes.get(s).map_or(initial, |&i| number(f, i, key)) != x);
        let r = crate::ui::widgets::setting(ui, label, |ui, _| {
            let speed = match key {
                "copyDelay" | "copyValue" => 0.01,
                "copyScale" | "copyAlpha" | "copyTurn" => 1.,
                _ if id.0 == Kind::Layer => 1.,
                _ => 0.01,
            };
            let mut drag =
                DragValue::new(&mut x)
                    .speed(speed)
                    .suffix(if mixed { "" } else { unit });
            if let Some((lo, hi)) = lookup(&candidate.at(key)).unwrap().range {
                drag = drag.range(lo..=hi);
            }
            if matches!(key, "shiftX" | "shiftY" | "lift") {
                drag = drag
                    .suffix(match id.0 {
                        _ if mixed => "",
                        Kind::Layer => " px",
                        _ => " m",
                    })
                    .custom_formatter(|v, _| {
                        format!("{:.2}", if v.abs() < 0.005 { 0. } else { v })
                    });
            }
            if mixed {
                drag = drag.custom_formatter(|_, _| "異なる値".into());
            }
            ui.add(crate::ui::widgets::number(
                label,
                drag.update_while_editing(false),
            ))
        });
        if r.changed() && !ui.input(|i| i.key_pressed(Key::Escape)) {
            change(key, Value::Number(x), r.dragged())
        }
        r.context_menu(|ui| {
            if ui.button("計算で動かす").clicked() {
                calculate = Some(key);
                ui.close();
            }
        });
    }
    let pose = &poses[(*slot - start) as usize];
    let mut rgb = pose
        .color
        .unwrap_or_else(|| match value(f, id, "color").cloned() {
            Some(c) if text => letters::light(c),
            Some(Value::Color(c)) => c,
            _ if !matches!(choice(f, node, "form"), "" | "original") => [0.13, 0.24, 0.32, 1.],
            _ => [1.; 4],
        })
        .map(|v| v as f32);
    if !values {
        crate::ui::widgets::setting(ui, "色", |ui, _| {
            if slots
                .iter()
                .any(|&s| poses[(s - start) as usize].color != pose.color)
            {
                ui.label("異なる値");
            }
            let swatch = crate::ui::widgets::swatch(ui, "色", &mut rgb);
            swatch.context_menu(|ui| {
                if ui.button("計算で動かす").clicked() {
                    calculate = Some("color");
                    ui.close();
                }
            });
            if swatch.changed() {
                change("color", Value::Color(rgb.map(f64::from)), false)
            }
        });
    }
    if let Some(key) = calculate {
        let fix = candidate;
        if key == "color" && old.is_none_or(|i| value(f, i, "tinted") != Some(&Value::Bool(true))) {
            change("color", Value::Color(rgb.map(f64::from)), false);
        } else if old.is_none() {
            d.apply_ops(direct::adjustment(d, f, node, *slot, vec![]));
        }
        super::open_target(d, fix.at(key));
    }
    let remove = |d: &mut Doc, ids: &[Obj]| {
        let mut ops: Vec<_> = edges(d.editor.project())
            .filter(|(_, a, b)| ids.contains(&a.0) || ids.contains(&b.0))
            .map(|(w, _, _)| Op::Remove(w))
            .collect();
        ops.extend(ids.iter().copied().map(Op::Remove));
        d.apply_ops(ops);
    };
    if values && slots.len() > 1 {
        let mut common = Map::new();
        for &s in &slots {
            for i in fixes.get(&s).copied().into_iter().chain(
                if s == *slot {
                    named.as_slice()
                } else {
                    extras.get(&s).map_or(&[][..], Vec::as_slice)
                }
                .iter()
                .copied(),
            ) {
                let n = read_name(i);
                if !n.trim().is_empty() {
                    common
                        .entry(n.trim().to_owned())
                        .or_insert_with(Vec::new)
                        .push(i);
                }
            }
        }
        for (n, ids) in common {
            if ids.len() != slots.len() {
                continue;
            }
            let first = number(f, ids[0], "copyValue");
            let mut x = first;
            let r = crate::ui::widgets::setting(ui, &n, |ui, _| {
                let mut drag = DragValue::new(&mut x)
                    .speed(0.01)
                    .update_while_editing(false);
                if ids.iter().any(|&i| number(f, i, "copyValue") != first) {
                    drag = drag.custom_formatter(|_, _| "異なる値".into());
                }
                ui.add(crate::ui::widgets::number(&n, drag))
            });
            if r.changed() && !ui.input(|v| v.key_pressed(Key::Escape)) {
                let ops = ids
                    .iter()
                    .map(|&i| {
                        let v = if r.dragged() {
                            number(f, i, "copyValue") + x - first
                        } else {
                            x
                        };
                        Op::Set(i.at("copyValue"), Value::Number(v))
                    })
                    .collect();
                if r.dragged() {
                    d.preview_ops(ops)
                } else {
                    d.apply_ops(ops)
                }
            }
        }
    }
    if values && slots.len() == 1 {
        if let Some(i) = old
            && !name.is_empty()
            && ui.button("この数を削除").clicked()
        {
            let addr = i.at("copyValue");
            let mut ops: Vec<_> = edges(d.editor.project())
                .filter(|(_, a, b)| *a == &addr || *b == &addr)
                .map(|(w, _, _)| Op::Remove(w))
                .collect();
            ops.extend([
                Op::Set(i.at("copyName"), Value::Text(String::new())),
                Op::Set(addr, Value::Number(0.)),
            ]);
            d.apply_ops(ops);
        }
        for &i in &named {
            ui.push_id(i, |ui| {
                let mut n = read_name(i);
                let r = crate::ui::widgets::setting(ui, "値の名前", |ui, label| {
                    ui.add(eframe::egui::TextEdit::singleline(&mut n).desired_width(90.))
                        .labelled_by(label.id)
                });
                if r.changed()
                    && !n.trim().is_empty()
                    && n.trim() != name.trim()
                    && !named
                        .iter()
                        .any(|&j| i != j && read_name(j).trim() == n.trim())
                {
                    d.apply_ops(vec![Op::Set(i.at("copyName"), Value::Text(n.clone()))]);
                }
                let mut x = number(f, i, "copyValue");
                let r = crate::ui::widgets::setting(ui, &n, |ui, _| {
                    ui.add(crate::ui::widgets::number(
                        &n,
                        DragValue::new(&mut x)
                            .speed(0.01)
                            .update_while_editing(false),
                    ))
                });
                if r.changed() && !ui.input(|v| v.key_pressed(Key::Escape)) {
                    let ops = vec![Op::Set(i.at("copyValue"), Value::Number(x))];
                    if r.dragged() {
                        d.preview_ops(ops)
                    } else {
                        d.apply_ops(ops)
                    }
                }
                r.context_menu(|ui| {
                    if ui.button("計算で動かす").clicked() {
                        super::open_target(d, i.at("copyValue"));
                        ui.close();
                    }
                });
                if ui.button("この数を削除").clicked() {
                    remove(d, &[i]);
                }
            });
        }
        if ui.button("数を追加").clicked() {
            let i = d.editor.project().next_id(Kind::Node);
            let n = (1..)
                .map(|j| format!("数{j}"))
                .find(|n| {
                    name.trim() != n.as_str()
                        && !named.iter().any(|&j| read_name(j).trim() == n.as_str())
                })
                .unwrap();
            d.apply_ops(vec![Op::Create(
                Item::new(i, Some(f.stage))
                    .with("op", Value::Choice("adjust".into()))
                    .with(
                        "element",
                        Value::Element(node, format!("{}:{}", *slot, i.1)),
                    )
                    .with("copyName", Value::Text(n))
                    .with("copyValue", Value::Number(0.)),
            )]);
        }
    }
    if !values
        && let Some(i) = old
        && slots.len() == 1
        && ui.button("この一つの変更を戻す").clicked()
    {
        let mut ids = named;
        ids.push(i);
        remove(d, &ids);
    }
}
