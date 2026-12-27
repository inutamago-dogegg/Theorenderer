use super::*;
use Value::{Bool, Number, Ref, Text};
use eframe::egui::{Button, Checkbox, Slider};
use render::effects::{NAMES, kind, stack};

const GROUPS: [(&str, &[usize]); 5] = [
    ("光をどう見せる？", &[21, 13, 2, 18]),
    ("色を絞るなら？", &[4, 15, 14, 1, 3, 19]),
    ("どんな空気にする？", &[22, 23, 24, 25, 17]),
    ("動きをどう残す？", &[8, 6, 7, 16, 5, 20]),
    ("映り込みや陰を足す？", &[9, 11, 12, 10]),
];
pub(super) fn add(p: &Project, owners: &[Obj], k: usize) -> Vec<Op> {
    let mut ops = vec![];
    let t = Text(NAMES[k].into());
    let def = p
        .items(Kind::Effect)
        .find(|i| i.values.get("type") == Some(&t))
        .map(|i| i.id)
        .unwrap_or_else(|| p.next_id(Kind::Effect));
    let mut id = p.next_id(Kind::EffectUse);
    for &o in owners {
        let list = stack(p, o);
        if list.iter().any(|i| kind(p, i) == Some(k)) {
            continue;
        }
        if ops.is_empty() && p.item(def).is_err() {
            ops.push(Op::Create(
                Item::new(def, None)
                    .with("name", t.clone())
                    .with("type", t.clone()),
            ));
        }
        let mut i = Item::new(id, Some(p.selected_stage()))
            .with("effect", Ref(Some(def)))
            .with("phase", Value::Choice("image".into()))
            .with("strength", Number(1.))
            .with("enabled", Bool(true));
        if o.0 != Kind::Stage {
            i = i.with(
                if o.0 == Kind::Layer {
                    "layer"
                } else {
                    "object"
                },
                Ref(Some(o)),
            )
        }
        i.order = list.last().map_or(0, |e| e.order.saturating_add(1));
        ops.push(Op::Create(i));
        id.1 += 1;
    }
    ops
}
pub(super) fn reorder(p: &Project, owners: &[Obj], k: usize, delta: isize) -> Vec<Op> {
    let mut ops = vec![];
    for &o in owners {
        let mut list = stack(p, o);
        if let Some(n) = list.iter().position(|i| kind(p, i) == Some(k))
            && let Some(m) = n.checked_add_signed(delta)
            && m < list.len()
        {
            list.swap(n, m);
            ops.extend(
                list.iter()
                    .enumerate()
                    .filter(|(j, i)| i.order != *j as i64)
                    .map(|(j, i)| Op::Move(i.id, None, j as i64)),
            );
        }
    }
    ops
}
pub(super) fn panel(d: &mut Doc, ui: &mut Ui, mut objects: Vec<Obj>) {
    objects.retain(|o| o.0 == Kind::Object);
    let p = d.editor.project();
    let stage = p.selected_stage();
    let layer = p.layers_in(stage).find(|l| l.id == p.workspace.selected);
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut d.state.scene.scope, 0, "絵全体");
        ui.selectable_value(&mut d.state.scene.scope, 1, "層");
        ui.selectable_value(&mut d.state.scene.scope, 2, "物");
    });
    let owners = match d.state.scene.scope {
        1 => {
            let Some(l) = layer else {
                if d.state.scene.audition.take().is_some() {
                    d.cancel_preview();
                }
                ui.label("「重なり」で層を選ぶ");
                return;
            };
            ui.label(&l.name);
            vec![l.uid()]
        }
        2 => {
            if objects.is_empty() {
                if d.state.scene.audition.take().is_some() {
                    d.cancel_preview();
                }
                ui.label("絵か「物の一覧」で選ぶ");
                return;
            }
            ui.label(
                objects
                    .iter()
                    .filter_map(|o| p.item(*o).ok().map(name))
                    .collect::<Vec<_>>()
                    .join("、"),
            );
            objects
        }
        _ => vec![stage],
    };
    let mut keys = vec![];
    for &o in &owners {
        for i in stack(p, o) {
            if let Some(k) = kind(p, i) {
                if !keys.contains(&k) {
                    keys.push(k)
                }
            } else {
                ui.label("この効果は表示できません。設定は残っています。");
            }
        }
    }
    let mut action = vec![];
    let mut hover = None;
    let mut drag = None;
    ui.spacing_mut().item_spacing.y = 3.;
    for k in keys {
        let uses = owners
            .iter()
            .flat_map(|o| stack(p, *o))
            .filter(|i| kind(p, i) == Some(k))
            .collect::<Vec<_>>();
        let ids = uses.iter().map(|i| i.id).collect::<Vec<_>>();
        ui.push_id(k, |ui| {
            let enabled = |i: &&Item| i.values.get("enabled") != Some(&Bool(false));
            let mut on = uses.iter().all(enabled);
            let partial = !on && uses.iter().any(enabled);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 3.;
                if ui
                    .add(Checkbox::new(&mut on, NAMES[k]).indeterminate(partial))
                    .changed()
                {
                    action = ids
                        .iter()
                        .map(|i| Op::Set(i.at("enabled"), Bool(on)))
                        .collect();
                }
                if ids.len() != owners.len() {
                    ui.label(format!("{} / {} 個", ids.len(), owners.len()));
                }
                for (delta, label) in [(-1, "↑"), (1, "↓")] {
                    let ops = reorder(p, &owners, k, delta);
                    if ui
                        .add_enabled(!ops.is_empty(), Button::new(label))
                        .on_hover_text(if delta < 0 {
                            "先にかける"
                        } else {
                            "後にかける"
                        })
                        .clicked()
                    {
                        action = ops
                    }
                }
                if ui.button("外す").clicked() {
                    for &id in &ids {
                        for field in theo_core::fields::fields_for(id.0) {
                            action.extend(
                                p.keys(&id.at(field.name)).iter().map(|k| Op::DropKey(k.id)),
                            );
                        }
                        action.push(Op::Remove(id));
                    }
                }
            });
            let strength = |i: &Item| {
                i.values
                    .get("strength")
                    .and_then(|v| v.number().ok())
                    .unwrap_or(1.)
            };
            let mut v = strength(d.displayed().item(ids[0]).unwrap_or(uses[0])) * 100.;
            let mixed = uses.iter().any(|i| strength(i) != strength(uses[0]));
            if mixed {
                ui.label("強さはそれぞれ違います");
            }
            ui.spacing_mut().slider_width = (ui.available_width() - 108.).clamp(40., 140.);
            let r = ui.add(
                Slider::new(&mut v, 0.0..=100.)
                    .suffix("%")
                    .text("強さ")
                    .show_value(!mixed),
            );
            if r.changed() {
                let ops = ids
                    .iter()
                    .map(|i| Op::Set(i.at("strength"), Number(v / 100.)))
                    .collect();
                if r.dragged() {
                    drag = Some(ops)
                } else {
                    action = ops
                }
            }
        });
        ui.separator();
    }
    if d.state.scene.side {
        if ui.button("完成画面で効果を見る").clicked() {
            d.state.scene.side = false;
            d.state.scene.last = None;
        }
    } else {
        ui.label("カーソルで試し、押して重ねる");
    }
    for (title, group) in GROUPS {
        let choices = group
            .iter()
            .map(|&k| (k, add(p, &owners, k)))
            .filter(|(_, ops)| !ops.is_empty())
            .collect::<Vec<_>>();
        if choices.is_empty() {
            continue;
        }
        ui.strong(title);
        ui.horizontal_wrapped(|ui| {
            for (k, ops) in choices {
                let r = ui.button(NAMES[k]);
                if r.clicked() {
                    action = ops
                } else if !d.state.scene.side
                    && r.hovered()
                    && ui.input(|i| i.focused && !i.key_down(Key::Escape))
                {
                    hover = Some((k, ops))
                }
            }
        });
        if group.contains(&11) {
            ui.label("画面の外や物の裏は映りません。");
        }
    }
    if !action.is_empty() {
        d.cancel_preview();
        d.state.scene.audition = None;
        d.apply_ops(action);
    } else if let Some(ops) = drag {
        d.state.scene.audition = None;
        d.preview_ops(ops)
    } else if let Some((k, ops)) = hover {
        if d.state.scene.audition != Some(k) || !d.previewing() {
            d.preview_ops(ops);
            d.state.scene.audition = d.previewing().then_some(k);
        }
    } else if d.state.scene.audition.take().is_some() {
        d.cancel_preview();
    }
}
