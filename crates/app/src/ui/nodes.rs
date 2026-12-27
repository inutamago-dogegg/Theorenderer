use super::*;
use theo_core::{Id as Target, Item, Kind, Op, Value};

pub(super) fn connect(p: &Project, object: Target, wave: Option<Target>) -> Vec<Op> {
    let stage = p.selected_stage();
    let mut ops = Vec::new();
    let node = wave.unwrap_or_else(|| {
        let id = p.next_id(Kind::Node);
        ops.push(Op::Create(
            Item::new(id, Some(stage))
                .with("op", Value::Choice("wave".into()))
                .with("input", Value::Number(1.))
                .with("period", Value::Number(2.)),
        ));
        id
    });
    let target = object.at("position.y");
    let from = Value::Address(node.at("out"));
    if let Some(w) = p
        .items(Kind::Wire)
        .find(|w| w.address("to").ok() == Some(&target))
    {
        ops.push(Op::Set(w.id.at("from"), from));
    } else {
        ops.push(Op::Create(
            Item::new(p.next_id(Kind::Wire), Some(stage))
                .with("from", from)
                .with("to", Value::Address(target)),
        ));
    }
    ops
}

pub(super) fn height(d: &mut Doc, ui: &mut Ui, row: &registry::Row) {
    let [object] = row.ids.as_slice() else { return };
    if object.0 != Kind::Object || row.field.name != "position.y" {
        return;
    }
    let target = object.at("position.y");
    let p = d.displayed();
    let wire = p
        .items(Kind::Wire)
        .find(|w| w.address("to").ok() == Some(&target))
        .and_then(|w| Some((w.id, w.address("from").ok()?.0)));
    let corrections: Vec<_> = p
        .items(Kind::Correction)
        .filter(|i| i.address("target").ok() == Some(&target))
        .map(|i| i.id)
        .collect();
    if let Some(ops) = CollapsingHeader::new("高さを波で動かす")
        .default_open(wire.is_some() || !corrections.is_empty())
        .show(ui, |ui| {
            let mut edits = vec![];
            let adjusted = corrections
                .iter()
                .any(|id| p.read_value(&id.at("enabled")) == Ok(Value::Bool(true)));
            if let Some((_, node)) = wire
                && p.read_value(&node.at("op")) == Ok(Value::Choice("wave".into()))
            {
                for (key, label) in [
                    ("input", "振れ幅"),
                    ("period", "周期（秒）"),
                    ("phase", "ずれ（度）"),
                ] {
                    if let Ok(Value::Number(mut v)) = p.read_value(&node.at(key)) {
                        ui.horizontal(|ui| {
                            ui.label(label);
                            let mut control = DragValue::new(&mut v).speed(0.05);
                            if key == "period" {
                                control = control.range(0.01..=86400.);
                            }
                            let response = ui.add(control);
                            if key == "phase" {
                                let key = response.id.with("height");
                                let height = ui.clip_rect().height().round();
                                let previous = ui.data_mut(|m| {
                                    let old = m.get_temp::<(f32, bool)>(key);
                                    m.insert_temp(
                                        key,
                                        (height, ui.clip_rect().contains(response.rect.center())),
                                    );
                                    old
                                });
                                if previous.is_some_and(|(old, visible)| visible && height < old)
                                    && response.rect.bottom() > ui.clip_rect().bottom()
                                {
                                    response.scroll_to_me_animation(
                                        None,
                                        style::ScrollAnimation::none(),
                                    );
                                }
                            }
                            if response.changed() && !ui.input(|i| i.key_pressed(Key::Escape)) {
                                edits.push(Op::Set(node.at(key), Value::Number(v)));
                            }
                        });
                    }
                }
            }
            for id in corrections {
                let mut on = p.read_value(&id.at("enabled")) == Ok(Value::Bool(true));
                if ui
                    .push_id(id, |ui| ui.checkbox(&mut on, "手直しを加える"))
                    .inner
                    .changed()
                {
                    edits.push(Op::Set(id.at("enabled"), Value::Bool(on)));
                }
            }
            if let Some((id, node)) = wire {
                let wave = p.read_value(&node.at("op")) == Ok(Value::Choice("wave".into()));
                ui.horizontal_wrapped(|ui| {
                    ui.label(if adjusted && !p.keys(&target).is_empty() {
                        "キーの動きと手直しは残ります"
                    } else if adjusted {
                        "元の高さに手直しを残します"
                    } else if p.keys(&target).is_empty() {
                        "元の高さに戻ります"
                    } else {
                        "キーの動きに戻ります"
                    });
                    if ui
                        .button(if wave {
                            "波で動かすのをやめる"
                        } else {
                            "高さの連動をやめる"
                        })
                        .clicked()
                    {
                        edits.push(Op::Remove(id));
                    }
                });
            }
            for (i, n) in p
                .items(Kind::Node)
                .filter(|n| {
                    n.stage == Some(p.selected_stage())
                        && n.values.get("op") == Some(&Value::Choice("wave".into()))
                })
                .enumerate()
            {
                let active = wire.is_some_and(|(_, id)| id == n.id);
                if ui
                    .selectable_label(active, format!("波 {} で上下させる", i + 1))
                    .clicked()
                    && !active
                {
                    edits = connect(p, *object, Some(n.id));
                }
            }
            if ui.button("新しい波をつなぐ").clicked() {
                edits = connect(p, *object, None);
            }
            edits
        })
        .body_returned
        .filter(|ops| !ops.is_empty())
    {
        if ui.input(|i| i.pointer.primary_down()) {
            d.preview_ops(ops)
        } else {
            d.apply_ops(ops)
        }
    }
}
