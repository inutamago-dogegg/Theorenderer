use super::*;
use crate::ui::transfer::{Inputs, effect_links, remap};
use Value::{Bool, Number, Ref, Text};
use eframe::egui::{Button, DragValue};
use render::effects::{ADJUST, ADJUST_FIELDS, NAMES, kind, spreads, stack};

const SCOPES: [&str; 3] = ["絵全体", "レイヤー", "物"];
const GROUPS: [(&str, &[usize]); 6] = [
    ("後ろに掛ける", &[26, 27, 28]),
    ("光", &[21, 13, 2, 18]),
    ("色", &[ADJUST, 4, 15, 14, 1, 3, 19, 29]),
    ("空気", &[22, 23, 24, 25, 17]),
    ("動き", &[8, 6, 7, 16, 5, 20]),
    ("映り込みと陰", &[9, 11, 12, 10]),
];
pub(in crate::ui) fn add(p: &Project, owners: &[Obj], k: usize) -> Vec<Op> {
    let mut ops = vec![];
    let t = Text((if k == 29 { "fade" } else { NAMES[k] }).into());
    let def = p
        .items(Kind::Effect)
        .find(|i| i.values.get("type") == Some(&t))
        .map(|i| i.id)
        .unwrap_or_else(|| p.next_id(Kind::Effect));
    let mut id = p.next_id(Kind::EffectUse);
    for &o in owners {
        let list = stack(p, o);
        if !render::effects::supports(o, k) || list.iter().any(|i| kind(p, i) == Some(k)) {
            continue;
        }
        if ops.is_empty() && p.item(def).is_err() {
            ops.push(Op::Create(
                Item::new(def, None)
                    .with("name", Text(NAMES[k].into()))
                    .with("type", t.clone()),
            ));
        }
        let mut i = Item::new(id, Some(p.selected_stage()))
            .with("effect", Ref(Some(def)))
            .with("phase", Value::Choice("image".into()))
            .with("strength", Number(if k == 29 { 0.5 } else { 1. }))
            .with("enabled", Bool(true));
        if spreads(k) {
            i = i.with("spread", Number(if k == 21 { 48. } else { 8. }));
        }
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
        for target in effect_links(p, id).map(|i| i.id).chain([id]) {
            for field in theo_core::fields::fields_for(target.0) {
                action.extend(
                    p.keys(&target.at(field.name))
                        .iter()
                        .map(|k| Op::DropKey(k.id)),
                );
            }
            action.push(Op::Remove(target));
        }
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
            "レイヤー",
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
struct Copied {
    kind: usize,
    usage: Item,
    keys: Vec<theo_core::Key>,
    links: Vec<Item>,
}
fn copy_stack(p: &Project, owner: Obj) -> Vec<Copied> {
    stack(p, owner)
        .into_iter()
        .map(|i| {
            let links: Vec<_> = effect_links(p, i.id).cloned().collect();
            let keys = p
                .motion_keys()
                .iter()
                .filter(|key| key.target == i.id || links.iter().any(|l| l.id == key.target))
                .cloned()
                .collect();
            Copied {
                kind: kind(p, i).unwrap_or(usize::MAX),
                usage: i.clone(),
                keys,
                links,
            }
        })
        .collect()
}
#[cfg(test)]
mod transfer_tests;

fn paste_stack(p: &Project, owners: &[Obj], copied: &[Copied], inputs: Option<&Inputs>) -> Vec<Op> {
    let mut ops = vec![];
    let mut ids = HashMap::new();
    if let Some(inputs) = inputs {
        if !inputs.fits(p, owners) || owners.is_empty() {
            return vec![];
        }
        inputs.bind_points(&mut ids, owners[0]);
        inputs.place(p, &mut ids, &mut ops);
    }
    let mut usage = p.next_id(Kind::EffectUse);
    let mut wire = p.next_id(Kind::Wire);
    wire.1 += ids.keys().filter(|id| id.0 == Kind::Wire).count() as u64;
    let mut correction = p.next_id(Kind::Correction);
    correction.1 += ids.keys().filter(|id| id.0 == Kind::Correction).count() as u64;
    for &owner in owners {
        let existing = stack(p, owner);
        let mut order = existing.last().map_or(0, |e| e.order.saturating_add(1));
        for c in copied {
            let k = c.kind;
            if k == usize::MAX || !render::effects::supports(owner, k) {
                continue;
            }
            let mut item = c.usage.clone();
            item.stage = Some(p.selected_stage());
            remap(&mut item, &ids);
            if (inputs.is_none() || k < render::effects::PAINT)
                && let Some(old) = existing.iter().find(|e| kind(p, e) == Some(k))
            {
                ops.extend(remove_effect(p, &[old.id]));
                item.order = old.order;
            } else {
                item.order = order;
                order = order.saturating_add(1);
            }
            // 消した番号は使い直せないので、置き換える時も新しい番号を付ける。
            let id = usage;
            item.id = id;
            usage.1 += 1;
            item.values.remove("layer");
            item.values.remove("object");
            let field = if owner.0 == Kind::Layer {
                "layer"
            } else {
                "object"
            };
            if owner.0 != Kind::Stage {
                item.values.insert(field.into(), Ref(Some(owner)));
            }
            if k >= render::effects::PAINT {
                let phase = if owner.0 == Kind::Object {
                    "surface"
                } else {
                    "image"
                };
                item.values
                    .insert("phase".into(), Value::Choice(phase.into()));
            }
            ops.push(Op::Create(item));
            let mut targets = HashMap::from([(c.usage.id, id)]);
            for link in &c.links {
                let mut link = link.clone();
                remap(&mut link, &ids);
                let (next, field) = if link.id.0 == Kind::Wire {
                    (&mut wire, "to")
                } else {
                    (&mut correction, "target")
                };
                targets.insert(link.id, *next);
                link.id = *next;
                next.1 += 1;
                link.stage = Some(p.selected_stage());
                if let Some(Value::Address(a)) = link.values.get_mut(field) {
                    a.0 = id;
                }
                ops.push(Op::Create(link));
            }
            for key in &c.keys {
                let mut key = key.clone();
                key.target = targets[&key.target];
                key.id = 0;
                ops.push(Op::PutKey(key));
            }
        }
    }
    ops
}
pub(super) fn clipboard(d: &mut Doc, ui: &mut Ui) {
    let owners: Vec<_> = d
        .selection()
        .into_iter()
        .filter(|id| matches!(id.0, Kind::Layer | Kind::Object))
        .collect();
    stack_menu(d, ui, &owners);
}

fn stack_menu(d: &mut Doc, ui: &mut Ui, owners: &[Obj]) {
    let Some(&owner) = owners.first() else { return };
    let p = d.editor.project();
    let key = eframe::egui::Id::unique("effect-stack");
    if ui
        .add_enabled(!stack(p, owner).is_empty(), Button::new("効果を写す"))
        .clicked()
    {
        let copied = copy_stack(p, owner);
        let inputs = Inputs::capture(
            p,
            copied
                .iter()
                .flat_map(|c| std::iter::once(&c.usage).chain(&c.links)),
            &[],
        );
        let clip = std::sync::Arc::new((p.project_id.clone(), copied, inputs));
        ui.ctx().data_mut(|data| data.insert_temp(key, clip));
        if owner.0 != Kind::Stage {
            ui.close();
        }
    }
    type Clip = std::sync::Arc<(String, Vec<Copied>, Inputs)>;
    let clip = ui.ctx().data(|data| data.get_temp::<Clip>(key));
    let available = clip.as_deref().filter(|(project_id, copied, inputs)| {
        let fixed = p.fixed();
        let local = project_id == &p.project_id
            && copied
                .iter()
                .all(|c| c.usage.stage == Some(p.selected_stage()));
        !copied.is_empty()
            && owners.iter().all(|o| !fixed.contains(o))
            && (local || inputs.fits(p, owners))
            && copied.iter().all(|c| {
                c.kind != usize::MAX && owners.iter().all(|&o| render::effects::supports(o, c.kind))
            })
    });
    if ui
        .add_enabled(available.is_some(), Button::new("効果を貼る"))
        .clicked()
        && let Some((project_id, copied, inputs)) = available
    {
        let foreign =
            project_id != &p.project_id || copied[0].usage.stage != Some(p.selected_stage());
        if foreign && let Err(e) = inputs.check_paint() {
            d.error = e;
            return;
        }
        let ops = paste_stack(p, owners, copied, foreign.then_some(inputs));
        finish(d, ops, None, None);
        if owner.0 != Kind::Stage {
            ui.close();
        }
    }
}

pub(super) fn paint_fields(d: &mut Doc, ui: &mut Ui, ids: &[Obj]) {
    let p = d.editor.project();
    let Some(Text(source)) = ids
        .first()
        .and_then(|&id| p.item(id).ok())
        .and_then(|i| i.link("effect"))
        .and_then(|id| p.item(id).ok())
        .and_then(|i| i.values.get("source"))
    else {
        return;
    };
    let uses = |key: &str| {
        source
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .any(|token| token == key)
    };
    let (number, color, point) = (uses("x"), uses("paintColor"), uses("paintPoint"));
    for row in d.rows_for(ids.to_vec()) {
        if match row.field.name {
            "paintX" => number,
            "color" => color,
            "paintU" | "paintV" => point,
            _ => false,
        } {
            ui.push_id((ids, row.field.name), |ui| d.show_row(ui, &row, &REG));
        }
    }
}
pub(super) fn panel(d: &mut Doc, ui: &mut Ui, mut objects: Vec<Obj>) {
    objects.retain(|o| o.0 == Kind::Object);
    let p = d.editor.project();
    let stage = p.selected_stage();
    let scene = d.screen_id() == "scene";
    let layer = p.layers_in(stage).find(|l| l.id == p.workspace.selected);
    if !scene && d.state.scene.scope == 2 {
        d.state.scene.scope = 1;
    }
    ui.horizontal_wrapped(|ui| {
        for (i, name) in SCOPES
            .into_iter()
            .enumerate()
            .take(if scene { 3 } else { 2 })
        {
            ui.choose(&mut d.state.scene.scope, i, name);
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
    // 時間を開いて欄が低い時は、足せる効果を種類ごとの一覧に畳む。
    let short = ui.clip_rect().height() < 220.;
    super::super::calculations::paint_menu(d, ui, &owners);
    if owners == [stage] {
        ui.horizontal_wrapped(|ui| stack_menu(d, ui, &owners));
    }
    let mut action = vec![];
    let mut hover = None;

    ui.spacing_mut().item_spacing.y = 3.;
    let mut rows = vec![];
    let mut dropped = None;
    for k in keys {
        let p = d.editor.project();
        let uses = owners
            .iter()
            .flat_map(|o| stack(p, *o))
            .filter(|i| kind(p, i) == Some(k))
            .collect::<Vec<_>>();
        let ids = uses.iter().map(|i| i.id).collect::<Vec<_>>();
        let title = NAMES
            .get(k)
            .copied()
            .or_else(|| {
                let def = p.item(uses.first()?.link("effect")?).ok()?;
                Some(name(def))
            })
            .unwrap_or("式");
        ui.push_id(k, |ui| {
            let enabled = |i: &&Item| i.values.get("enabled") != Some(&Bool(false));
            let on = uses.iter().all(enabled);
            let partial = !on && uses.iter().any(enabled);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                ui.spacing_mut().button_padding.x = 1.;
                let offset = crate::ui::widgets::name_width(ui) + 4.;
                let eye = doc::layers::icon(ui, doc::layers::Icon::Eye(on), title, true);
                let toggle = if partial {
                    "一部だけ表示"
                } else if on {
                    "隠す"
                } else {
                    "表示"
                };
                let width = offset - eye.rect.width() - 4.;
                let clicked = eye.on_hover_text(toggle).clicked();
                let name = ui
                    .allocate_ui_with_layout(vec2(width, 23.), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(width);
                        ui.add(Label::new(title).wrap().sense(Sense::click_and_drag()))
                    })
                    .inner;
                rows.push((k, name.rect.center().y));
                if name.drag_stopped()
                    && let Some(at) = ui.input(|i| i.pointer.latest_pos())
                    && ui.clip_rect().contains(at)
                {
                    dropped = Some((k, at.y));
                }
                if clicked || name.clicked() {
                    action = ids
                        .iter()
                        .map(|i| Op::Set(i.at("enabled"), Bool(!on)))
                        .collect();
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
        look::fields(d, ui, &ids, &["strength"]);
        if spreads(k) {
            look::fields(d, ui, &ids, &["spread"]);
        }
        if k == ADJUST {
            look::fields(d, ui, &ids, &ADJUST_FIELDS);
        }
        if k >= render::effects::PAINT {
            paint_fields(d, ui, &ids);
        }
        ui.separator();
    }
    let p = d.editor.project();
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
    if scene && d.state.scene.side && ui.button("完成画面で効果を見る").clicked() {
        d.state.scene.side = false;
        d.state.scene.last = None;
    }
    let mut list = |ui: &mut Ui| {
        for (title, group) in GROUPS {
            let choices = group
                .iter()
                .map(|&k| (k, add(d.editor.project(), &owners, k)))
                .filter(|(_, ops)| !ops.is_empty())
                .collect::<Vec<_>>();
            if choices.is_empty() {
                continue;
            }
            let buttons = |ui: &mut Ui| {
                for (k, ops) in choices {
                    let r = if short || owners[0].0 == Kind::Layer || !scene {
                        ui.button(NAMES[k])
                    } else {
                        look::tile(d, ui, Obj(Kind::Effect, k as u64), &ops, NAMES[k])
                    };
                    if r.clicked() {
                        action = ops;
                        if short {
                            ui.close();
                        }
                    } else if (!scene || !d.state.scene.side)
                        && r.hovered()
                        && ui.input(|i| i.focused && !i.key_down(Key::Escape))
                    {
                        hover = Some((Audition::Effect(k), ops))
                    }
                }
            };
            if short {
                ui.menu_button(title, buttons);
            } else {
                ui.strong(title);
                ui.horizontal_wrapped(buttons);
            }
        }
    };
    if short {
        ui.strong("効果を足す");
        ui.horizontal_wrapped(list);
    } else {
        list(ui);
    }
    finish(d, action, None, hover);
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

#[test]
fn paste_preserves_animated_strength_and_undo_leaves_source() {
    let mut e = theo_core::Editor::new(Project::new("窓".into(), 64, 32).unwrap());
    e.edit(theo_core::Edit::Add("上".into())).unwrap();
    let src = e.project().layers()[0].uid();
    let dst = e.project().layers()[1].uid();
    e.manual(add(e.project(), &[src], 26)).unwrap();
    let a = stack(e.project(), src)[0].id.at("strength");
    e.manual(vec![Op::PutKey(theo_core::Key::new(
        0,
        a.clone(),
        0.5.into(),
        Number(0.25),
    ))])
    .unwrap();
    let copied = copy_stack(e.project(), src);
    e.manual(paste_stack(e.project(), &[dst], &copied, None))
        .unwrap();
    let b = stack(e.project(), dst)[0].id.at("strength");
    assert_eq!(e.project().keys(&b)[0].value, Number(0.25));
    assert_ne!(e.project().keys(&b)[0].id, e.project().keys(&a)[0].id);
    e.undo();
    assert!(stack(e.project(), dst).is_empty());
    assert_eq!(e.project().keys(&a)[0].value, Number(0.25));
}

#[test]
fn paste_replaces_animation_and_calculation_on_selected_objects_in_one_undo() {
    let mut e = theo_core::Editor::new(Project::new("光".into(), 64, 32).unwrap());
    let stage = e.project().selected_stage();
    let [src, first, second] = [1, 2, 3].map(|n| Obj(Kind::Object, n));
    e.manual(
        [src, first, second]
            .map(|id| Op::Create(Item::new(id, Some(stage))))
            .to_vec(),
    )
    .unwrap();
    e.manual(add(e.project(), &[src, first], 15)).unwrap();
    e.manual(add(e.project(), &[first], 19)).unwrap();
    let source = stack(e.project(), src)[0].id;
    let old = stack(e.project(), first)[0].id;
    let kept = stack(e.project(), first)[1].id;
    let node = e.project().next_id(Kind::Node);
    let wire = e.project().next_id(Kind::Wire);
    let correction = e.project().next_id(Kind::Correction);
    let old_correction = Obj(Kind::Correction, correction.1 + 1);
    let old_wire = Obj(Kind::Wire, wire.1 + 1);
    let key = |id: Obj, field: &str, time: f64, value| {
        Op::PutKey(theo_core::Key::new(
            0,
            id.at(field),
            time.into(),
            Number(value),
        ))
    };
    e.manual(vec![
        Op::Set(source.at("strength"), Number(0.4)),
        key(source, "strength", 0.5, 0.25),
        key(old, "strength", 0., 0.75),
        Op::Create(
            Item::new(node, Some(stage))
                .with("op", Value::Choice("constant".into()))
                .with("input", Number(0.6)),
        ),
        Op::Create(
            Item::new(wire, Some(stage))
                .with("from", Value::Address(node.at("out")))
                .with("to", Value::Address(source.at("strength"))),
        ),
        Op::Create(
            Item::new(correction, Some(stage))
                .with("target", Value::Address(source.at("strength")))
                .with("delta", Number(0.)),
        ),
        key(correction, "delta", 0.5, 0.1),
        Op::Create(
            Item::new(old_wire, Some(stage))
                .with("from", Value::Address(node.at("out")))
                .with("to", Value::Address(old.at("strength"))),
        ),
        Op::Create(
            Item::new(old_correction, Some(stage))
                .with("target", Value::Address(old.at("strength")))
                .with("delta", Number(0.)),
        ),
        key(old_correction, "delta", 0., 0.2),
    ])
    .unwrap();
    let copied = copy_stack(e.project(), src);
    e.manual(paste_stack(e.project(), &[first, second], &copied, None))
        .unwrap();
    let p = e.project();
    assert_eq!(stack(p, first).len(), 2);
    assert_eq!(stack(p, first)[1].id, kept);
    assert_eq!(stack(p, second).len(), 1);
    for owner in [first, second] {
        let effect = stack(p, owner)[0];
        assert_eq!(effect.values.get("strength"), Some(&Number(0.4)));
        let keys = p.keys(&effect.id.at("strength"));
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].value, Number(0.25));
        let mut links = effect_links(p, effect.id);
        assert_eq!(links.next().unwrap().address("from"), Ok(&node.at("out")));
        let delta = links.next().unwrap().id.at("delta");
        assert_eq!(p.keys(&delta)[0].value, Number(0.1));
        assert!(links.next().is_none());
    }
    e.undo();
    let p = e.project();
    assert!(stack(p, second).is_empty());
    assert_eq!(p.keys(&old.at("strength"))[0].value, Number(0.75));
    assert_eq!(p.items(Kind::Wire).count(), 2);
    assert_eq!(p.items(Kind::Correction).count(), 2);
    assert_eq!(p.keys(&old_correction.at("delta"))[0].value, Number(0.2));
}
