use super::*;
use Value::{Bool, Number, Ref, Text};
use eframe::egui::{Button, DragValue};
use render::effects::{NAMES, kind, stack};

const SCOPES: [&str; 3] = ["絵全体", "層", "物"];
const GROUPS: [(&str, &[usize]); 5] = [
    ("光", &[21, 13, 2, 18]),
    ("色", &[4, 15, 14, 1, 3, 19]),
    ("空気", &[22, 23, 24, 25, 17]),
    ("動き", &[8, 6, 7, 16, 5, 20]),
    ("映り込みと陰", &[9, 11, 12, 10]),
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
fn remove_effect(p: &Project, ids: &[Obj]) -> Vec<Op> {
    let mut action = vec![];
    for &id in ids {
        for field in theo_core::fields::fields_for(id.0) {
            action.extend(p.keys(&id.at(field.name)).iter().map(|k| Op::DropKey(k.id)));
        }
        action.push(Op::Remove(id));
    }
    action
}
fn strength_ops(ids: &[Obj], v: f64) -> Vec<Op> {
    ids.iter()
        .map(|i| Op::Set(i.at("strength"), Number(v / 100.)))
        .collect()
}
pub(super) fn choices(d: &Doc, out: &mut commands::Choices, mut objects: Vec<Obj>) {
    let p = d.editor.project();
    let stage = p.selected_stage();
    objects.retain(|id| id.0 == Kind::Object);
    for (i, name) in SCOPES.into_iter().enumerate() {
        out.run(&format!("効果　{name}"), "scope", move |d| {
            d.state.scene.scope = i;
            d.state.scene.panel = 4;
        });
    }
    let (scope, owners) = match d.state.scene.scope {
        1 => (
            "層",
            p.layers_in(stage)
                .filter(|l| l.id == p.workspace.selected)
                .map(|l| l.uid())
                .collect::<Vec<_>>(),
        ),
        2 => ("物", objects),
        _ => ("絵全体", vec![stage]),
    };
    if owners.is_empty() {
        return;
    }
    for (group, keys) in GROUPS {
        for &k in keys {
            let label = format!("{scope}の効果　{}", NAMES[k]);
            let ids: Vec<_> = owners
                .iter()
                .flat_map(|&id| stack(p, id))
                .filter(|i| kind(p, i) == Some(k))
                .map(|i| i.id)
                .collect();
            if ids.len() < owners.len() {
                let targets = owners.clone();
                out.run(&format!("{label}を追加"), group, move |d| {
                    let ops = add(d.editor.project(), &targets, k);
                    finish(d, ops, None, None);
                });
            }
            if ids.is_empty() {
                continue;
            }
            let targets = ids.clone();
            let on = ids.iter().all(|&id| {
                p.item(id)
                    .is_ok_and(|i| i.values.get("enabled") != Some(&Bool(false)))
            });
            out.selected(
                &format!("{label}を{}", if on { "隠す" } else { "表示" }),
                group,
                move |d| {
                    finish(
                        d,
                        targets
                            .iter()
                            .map(|id| Op::Set(id.at("enabled"), Bool(!on)))
                            .collect(),
                        None,
                        None,
                    );
                },
            );
            for (delta, name) in [(-1, "先にかける"), (1, "後にかける")] {
                if !reorder(p, &owners, k, delta).is_empty() {
                    let targets = owners.clone();
                    out.selected(&format!("{label}を{name}"), group, move |d| {
                        let ops = reorder(d.editor.project(), &targets, k, delta);
                        finish(d, ops, None, None);
                    });
                }
            }
            let targets = ids.clone();
            out.selected(&format!("{label}を外す"), group, move |d| {
                let ops = remove_effect(d.editor.project(), &targets);
                finish(d, ops, None, None);
            });
            let name = format!("{label}の強さ");
            out.edit(
                &name,
                "strength intensity つよさ",
                move |d, ui, focus| {
                    let p = d.editor.project();
                    let mut value = p
                        .item(ids[0])
                        .ok()
                        .and_then(|i| i.values.get("strength"))
                        .and_then(|v| v.number().ok())
                        .unwrap_or(1.)
                        * 100.;
                    ui.label(&label);
                    let r = ui
                        .add(
                            DragValue::new(&mut value)
                                .range(0.0..=100.)
                                .suffix("%")
                                .update_while_editing(false),
                        )
                        .accessible_name("強さ");
                    if focus {
                        r.request_focus()
                    }
                    if r.changed() {
                        finish(d, strength_ops(&ids, value), None, None);
                    }
                },
            );
        }
    }
}
pub(super) fn panel(d: &mut Doc, ui: &mut Ui, mut objects: Vec<Obj>) {
    objects.retain(|o| o.0 == Kind::Object);
    let p = d.editor.project();
    let stage = p.selected_stage();
    let layer = p.layers_in(stage).find(|l| l.id == p.workspace.selected);
    ui.horizontal_wrapped(|ui| {
        for (i, name) in SCOPES.into_iter().enumerate() {
            ui.selectable_value(&mut d.state.scene.scope, i, name);
        }
    });
    let owners = match d.state.scene.scope {
        1 => {
            let Some(l) = layer else {
                if d.state.scene.audition.take().is_some() {
                    d.cancel_preview();
                }
                ui.label("レイヤーを選ぶ");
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
                ui.label("物を選ぶ");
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
                ui.label("効果の表示に失敗しました。");
            }
        }
    }
    let mut action = vec![];
    let mut hover = None;
    let mut drag = None;
    ui.spacing_mut().item_spacing.y = 3.;
    let mut rows = vec![];
    let mut dropped = None;
    for k in keys {
        let uses = owners
            .iter()
            .flat_map(|o| stack(p, *o))
            .filter(|i| kind(p, i) == Some(k))
            .collect::<Vec<_>>();
        let ids = uses.iter().map(|i| i.id).collect::<Vec<_>>();
        ui.push_id(k, |ui| {
            let enabled = |i: &&Item| i.values.get("enabled") != Some(&Bool(false));
            let on = uses.iter().all(enabled);
            let partial = !on && uses.iter().any(enabled);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                ui.spacing_mut().button_padding.x = 1.;
                let eye = doc::layers::icon(ui, doc::layers::Icon::Eye(on), NAMES[k], true);
                let toggle = if partial {
                    "一部だけ表示"
                } else if on {
                    "隠す"
                } else {
                    "表示"
                };
                let width = (ui.available_width() - 119.).clamp(35., 106.);
                let text = fitted(ui, NAMES[k], width, 13.);
                let (rect, name) =
                    ui.allocate_exact_size(vec2(width, 23.), Sense::click_and_drag());
                ui.painter().text(
                    rect.left_center(),
                    Align2::LEFT_CENTER,
                    text,
                    FontId::proportional(13.),
                    DARK,
                );
                let name = name.on_hover_text(NAMES[k]);
                rows.push((k, name.rect.center().y));
                if name.drag_stopped()
                    && let Some(at) = ui.input(|i| i.pointer.latest_pos())
                    && ui.clip_rect().contains(at)
                {
                    dropped = Some((k, at.y));
                }
                if eye.on_hover_text(toggle).clicked() || name.clicked() {
                    action = ids
                        .iter()
                        .map(|i| Op::Set(i.at("enabled"), Bool(!on)))
                        .collect();
                }
                let strength = |i: &Item| {
                    i.values
                        .get("strength")
                        .and_then(|v| v.number().ok())
                        .unwrap_or(1.)
                };
                let mut v = strength(d.displayed().item(ids[0]).unwrap_or(uses[0])) * 100.;
                let mixed = uses.iter().any(|i| strength(i) != strength(uses[0]));
                let mut field = DragValue::new(&mut v)
                    .range(0.0..=100.)
                    .speed(1.)
                    .suffix("%");
                if mixed {
                    field = field.custom_formatter(|_, _| "—".into());
                }
                let r = ui.add(field).accessible_name("強さ");
                if r.changed() {
                    let ops = strength_ops(&ids, v);
                    if r.dragged() {
                        drag = Some(ops);
                    } else {
                        action = ops;
                    }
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
                if ui
                    .small_button("×")
                    .accessible_name("外す")
                    .on_hover_text("外す")
                    .clicked()
                {
                    action = remove_effect(p, &ids);
                }
            });
            if ids.len() != owners.len() {
                ui.weak(format!("{} / {} 個", ids.len(), owners.len()));
            }
        });
        ui.separator();
    }
    if let Some((source, y)) = dropped
        && let Some(&(target, _)) = rows
            .iter()
            .min_by(|a, b| (a.1 - y).abs().total_cmp(&(b.1 - y).abs()))
        && source != target
    {
        for &owner in &owners {
            let mut list = stack(p, owner);
            if let (Some(from), Some(to)) = (
                list.iter().position(|i| kind(p, i) == Some(source)),
                list.iter().position(|i| kind(p, i) == Some(target)),
            ) {
                let item = list.remove(from);
                list.insert(to, item);
                action.extend(
                    list.iter()
                        .enumerate()
                        .filter(|(j, i)| i.order != *j as i64)
                        .map(|(j, i)| Op::Move(i.id, None, j as i64)),
                );
            }
        }
    }
    if d.state.scene.side && ui.button("完成画面で効果を見る").clicked() {
        d.state.scene.side = false;
        d.state.scene.last = None;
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
                let r = look::tile(d, ui, Obj(Kind::Effect, k as u64), &ops, NAMES[k]);
                if r.clicked() {
                    action = ops
                } else if !d.state.scene.side
                    && r.hovered()
                    && ui.input(|i| i.focused && !i.key_down(Key::Escape))
                {
                    hover = Some((Audition::Effect(k), ops))
                }
            }
        });
    }
    finish(d, action, drag, hover);
}

pub(super) fn finish(
    d: &mut Doc,
    action: Vec<Op>,
    drag: Option<Vec<Op>>,
    hover: Option<(Audition, Vec<Op>)>,
) {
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
