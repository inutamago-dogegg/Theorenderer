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
    let r = crate::ui::widgets::setting(ui, label, |ui, _| {
        ui.add(crate::ui::widgets::number(label, drag))
    });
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

    if section.is_none() || section == Some("並べ方") {
        ui.strong("並べ方");
        ui.vertical(|ui| {
            ui.horizontal_wrapped(|ui| {
                for (label, kind) in LAYOUTS {
                    if ui.choice(layout == kind, label).clicked() {
                        set(d, node, "layout", Value::Choice(kind.into()))
                    }
                }
            });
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
            if layout == "curve" {
                field(d, ui, f, node, "bend", "隣との角度 °")
            }
            if layout == "grid" {
                field(d, ui, f, node, "columns", "列数")
            }
            field(d, ui, f, node, "turn", "回転角 °");
            let spread = if id.0 == Kind::Object {
                "位置のずれ m"
            } else {
                "位置のずれ px"
            };
            field(d, ui, f, node, "spread", spread);
            if layout != "grid" {
                let mut follow = value(f, node, "followPath") == Some(&Value::Bool(true));
                if crate::ui::widgets::toggle(ui, "向きを道に沿わせる", &mut follow).changed()
                {
                    set(d, node, "followPath", Value::Bool(follow))
                }
            }
        });
        if id.0 == Kind::Layer {
            ui.vertical(|ui| {
                ui.label("列の起点");
                if let Some(Value::Color(c)) = value(f, id, "color") {
                    let mut rgb = c.map(|x| x as f32);
                    crate::ui::widgets::setting(ui, "全体の色", |ui, _| {
                        if crate::ui::widgets::swatch(ui, "全体の色", &mut rgb).changed() {
                            set(d, id, "color", Value::Color(rgb.map(f64::from)))
                        }
                    });
                }
                field(d, ui, f, id, "position.x", "左右");
                field(d, ui, f, id, "position.y", "上下");
            });
        }
    }
    if section.is_none() || section == Some("一つだけ直す") {
        let fixes = placement::fixes(f, node);
        ui.separator();
        ui.vertical(|ui| {
            ui.strong("一つだけ直す");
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
            let old = fixes.get(slot).copied();
            let mut change = |key: &str, v: Value, drag: bool| {
                let mut changes = vec![(key, v)];
                if key == "color" {
                    changes.push(("tinted", Value::Bool(true)))
                }
                let ops = direct::adjustment(d, f, node, *slot, changes);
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
            ] {
                if key == "lift" && id.0 == Kind::Layer {
                    continue;
                }
                let mut x = old.map_or(0., |i| number(f, i, key));
                let r = crate::ui::widgets::setting(ui, label, |ui, _| {
                    ui.add(crate::ui::widgets::number(
                        label,
                        DragValue::new(&mut x)
                            .speed(if id.0 == Kind::Layer { 1. } else { 0.01 })
                            .suffix(if id.0 == Kind::Layer { " px" } else { " m" })
                            .custom_formatter(|v, _| {
                                format!("{:.2}", if v.abs() < 0.005 { 0. } else { v })
                            }),
                    ))
                });
                if r.changed() && !ui.input(|i| i.key_pressed(Key::Escape)) {
                    change(key, Value::Number(x), r.dragged())
                }
            }
            let pose = &poses[(*slot - start) as usize];
            let mut rgb = pose
                .color
                .unwrap_or_else(|| match value(f, id, "color") {
                    Some(Value::Color(c)) => *c,
                    _ if !matches!(choice(f, node, "form"), "" | "original") => {
                        [0.13, 0.24, 0.32, 1.]
                    }
                    _ => [1.; 4],
                })
                .map(|v| v as f32);
            crate::ui::widgets::setting(ui, "色", |ui, _| {
                if crate::ui::widgets::swatch(ui, "色", &mut rgb).changed() {
                    change("color", Value::Color(rgb.map(f64::from)), false)
                }
            });
            let red = eframe::egui::Button::new("")
                .min_size(eframe::egui::vec2(28., 24.))
                .fill(eframe::egui::Color32::from_rgb(235, 18, 5));
            if ui
                .add(red)
                .accessible_name("朱色")
                .on_hover_text("朱色")
                .clicked()
            {
                change("color", Value::Color([0.92, 0.07, 0.018, 1.]), false)
            }
            if let Some(i) = old
                && ui.button("この一つの変更を戻す").clicked()
            {
                d.apply_ops(vec![Op::Remove(i)])
            }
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
    if section.is_some_and(|name| name != "並べた物の形") {
        return;
    }
    ui.separator();
    ui.strong("形");
    if id.0 == Kind::Object {
        forms(d, ui, f, node)
    } else if d
        .displayed()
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
fn forms(d: &mut Doc, ui: &mut Ui, f: &Stage, node: Obj) {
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
            {
                set(d, node, "form", Value::Choice(k.into()))
            }
        }
    });
    if !matches!(form, "" | "original") {
        field(d, ui, f, node, "length", "長さ");
        field(d, ui, f, node, "thickness", "半径");
        field(d, ui, f, node, "sides", "断面の辺");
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
