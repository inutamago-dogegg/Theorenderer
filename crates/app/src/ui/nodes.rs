use super::*;
use crate::ui::widgets::Choices as _;
use std::collections::{BTreeMap as Map, BTreeSet as Set};
use theo_core::{
    Addr, Id as KeyId, Item, Kind as K, Op, Value as V,
    fields::{lookup, wire_scale},
};
mod controls;
pub(super) use controls::shape_settings;
pub(super) use direct::face_input;

pub(super) fn end_faces(d: &mut Doc) {
    d.state.nodes.faces = None;
    if d.state.nodes.face_drag.take().is_some() {
        d.cancel_preview();
    }
}

fn shape_change(d: &mut Doc, f: &theo_core::Frame, id: Obj, k: &str, v: Value) {
    if let Some(node) = placement::generator(f, id) {
        controls::change(d, vec![Op::Set(node.at(k), v)], false);
    } else {
        let node = d.editor.project().next_id(Kind::Node);
        let ops = shape_ops(f, id, node, vec![Op::Set(node.at(k), v)]);
        d.apply_ops(ops);
    }
}

fn shape_ops(f: &theo_core::Frame, id: Obj, node: Obj, mut ops: Vec<Op>) -> Vec<Op> {
    if placement::generator(f, id).is_none() {
        let rule = pattern(node, f.stage, "grid", 1.).with("copies", Value::Number(1.));
        ops.insert(0, Op::Create(rule));
        ops.push(Op::Set(id.at("pattern"), Value::Ref(Some(node))));
    }
    ops
}
mod letters;
#[cfg(test)]
mod settings_tests;
pub(super) use letters::delay_band;
pub(super) use letters::delay_node;
mod direct;
use theo_core::{
    Content, Id as Obj, Kind, Layer, Value,
    placement::{self, number, value},
};
mod canvas;
#[cfg(test)]
pub(super) fn pasted_pattern(p: &Project, id: Obj, node: Obj) -> Project {
    let clip = canvas::copy_selected(&Set::from([node]), p);
    let mut changes = Changes::new(p, p.selected_stage());
    let copy = *changes.paste(&clip, vec2(0., 160.)).first().unwrap();
    changes
        .ops
        .push(Op::Set(id.at("pattern"), Value::Ref(Some(copy))));
    let mut editor = Editor::new(p.clone());
    editor.manual(changes.ops).unwrap();
    editor.project().clone()
}
mod dynamics;
mod gate;
mod hand;
mod inspect;
#[cfg(test)]
pub(super) use hand::save_by_typing;
mod purpose;
pub(super) fn tab() -> doc::Tab {
    doc::Tab::Extra("nodes.graph".into())
}
pub(super) fn register(r: &mut Registry) {
    r.screen("nodes", "並べて複製", arrangement);
    r.sample(registry::Sample {
        name: "水門",
        build: gate::build,
    });
    r.row_action("nodes.drive", drive);
    r.command(registry::Command {
        id: "nodes.shelf",
        name: "棚に入れる",
        screen: None,
        key: None,
        run: |d| {
            if let Some(id) = d
                .state
                .nodes
                .selected
                .first()
                .copied()
                .filter(|_| d.state.nodes.rect.is_some())
            {
                calculations::save(d, id);
            } else if let Some(id) = calculations::source(d, &d.selection()) {
                calculations::save(d, id);
            }
        },
    });
    r.pane(tab(), "計算で動かす", draw);
}
pub(super) fn drive(d: &mut Doc, ui: &mut Ui, row: &registry::Row) {
    super::scene::effect_menu(d, ui);
    if row.ids.len() != 1 || !row.field.wire || !matches!(row.value, V::Number(_) | V::Color(_)) {
        return;
    }
    let object = row.ids[0];
    button(d, ui, object.at(row.field.name));
    if object.0 == Kind::Object && row.field.name == "position.y" {
        let (label, wire) = wave_action(d, object);
        if ui.button(label).clicked() {
            toggle_wave(d, object, wire);
            ui.close();
        }
    }
}
pub(super) fn wave_action(d: &Doc, object: Obj) -> (&'static str, Option<Obj>) {
    let p = d.displayed();
    let a = object.at("position.y");
    if let Some(w) = p.items(Kind::Wire).find(|w| w.address("to") == Ok(&a)) {
        let wave = w
            .address("from")
            .is_ok_and(|addr| p.read_value(&addr.0.at("op")) == Ok(Value::Choice("wave".into())));
        (
            if wave {
                "波で動かすのをやめる"
            } else {
                "高さの連動をやめる"
            },
            Some(w.id),
        )
    } else {
        ("高さを波で動かす", None)
    }
}
pub(super) fn toggle_wave(d: &mut Doc, object: Obj, wire: Option<Obj>) {
    let ops = match wire {
        Some(id) => vec![Op::Remove(id)],
        None => connect(d.displayed(), object, None),
    };
    d.apply_ops(ops);
}
pub(super) fn button(d: &mut Doc, ui: &mut Ui, a: Addr) {
    let linked = d
        .editor
        .project()
        .items(K::Wire)
        .any(|w| w.address("to") == Ok(&a));
    let open = if linked {
        ui.button("計算を見る")
    } else {
        ui.button("計算で動かす")
    };
    if linked {
        let source = d
            .editor
            .project()
            .items(K::Wire)
            .find(|w| w.address("to") == Ok(&a))
            .and_then(|w| w.address("from").ok())
            .map(|a| a.0);
        if let Some(id) = source {
            calculations::menu(d, ui, id);
        }
        let mut edits = vec![];
        let p = d.displayed();
        for correction in p
            .items(K::Correction)
            .filter(|i| i.address("target") == Ok(&a))
        {
            let id = correction.id;
            let mut enabled = p.read_value(&id.at("enabled")) == Ok(V::Bool(true));
            if let Ok(delta) = p.read_value(&id.at("delta")) {
                let text = match delta {
                    V::Number(x) => canvas::percent(&a, x)
                        .map_or_else(|| format!("{x:+.3}"), |x| format!("{x:+.0}%")),
                    V::Color(c) => c
                        .iter()
                        .map(|v| format!("{v:+.2}"))
                        .collect::<Vec<_>>()
                        .join(" "),
                    _ => continue,
                };
                if ui
                    .checkbox(&mut enabled, text)
                    .on_hover_text("手直しを加える")
                    .changed()
                {
                    edits.push(Op::Set(id.at("enabled"), V::Bool(enabled)));
                }
            }
        }
        if !edits.is_empty() {
            d.apply_ops(edits);
        }
    }
    if open.clicked() {
        open_target(d, a);
        ui.close();
    }
}
pub(super) fn open_target(d: &mut Doc, a: Addr) {
    let p = d.editor.project();
    let purpose = purpose::of_target(p, &a);
    if a.0.0 == K::Node {
        d.state.screen = Some("canvas");
    }
    d.state.nodes.switch(purpose);
    d.state.nodes.editing = None;
    if let Some(node) = p
        .items(K::Wire)
        .find(|w| w.address("to") == Ok(&a))
        .and_then(|w| w.address("from").ok())
        .map(|from| from.0)
    {
        d.state.nodes.selected.clear();
        d.state.nodes.selected.insert(node);
        d.state.nodes.fit = true;
    }
    d.state.nodes.target = Some(a);
    d.state.nodes.pending = true;
}
pub(super) fn open_pending(d: &mut Doc) {
    if !std::mem::take(&mut d.state.nodes.drawn) {
        d.state.nodes.probe.close();
        d.state.nodes.rect = None;
        d.state.nodes.action = None;
        d.state.nodes.quick_add = None;
        d.state.nodes.checking = None;
        d.state.nodes.baking = None;
        d.state.nodes.cancel_drag();
        d.state.nodes.search = None;
    }
    if std::mem::take(&mut d.state.nodes.pending) {
        if d.dock.find_tab(&tab()).is_none() {
            d.fit();
        }
        d.show_pane(tab());
        d.state.nodes.fit = true;
    }
}
type FaceJob = std::thread::JoinHandle<((u64, u64), std::io::Result<render::scene::Scene>)>;
#[derive(Default)]
pub(super) struct State {
    probe: inspect::Probe,
    pub(super) faces: Option<Obj>,
    face_scene: Option<((u64, u64), render::scene::Scene)>,
    face_job: Option<FaceJob>,
    face_error: Option<(u64, u64)>,
    face_drag: Option<(Obj, Pos2, f64)>,
    pub(super) action: Option<(String, Pos2)>,
    rect: Option<Rect>,
    purpose: usize,
    views: Map<usize, purpose::View>,
    pub(super) drafts: Map<KeyId, String>,
    shaders: Map<KeyId, hand::Draft>,
    checking: Option<purpose::Check>,
    baking: Option<dynamics::Job>,
    editing: Option<KeyId>,
    drawn: bool,
    pending: bool,
    target: Option<Addr>,
    pan: Vec2,
    zoom: f32,
    fit: bool,
    selected: Set<KeyId>,
    save: Option<KeyId>,
    selected_wire: Option<KeyId>,
    can_paste: bool,
    drag: Option<Drag>,
    before_drag: Option<(Set<KeyId>, Vec2)>,
    search: Option<Search>,
    ends: usize,
    quick_add: Option<&'static Spec>,
    pub(super) cache: theo_core::Cache,
    message: String,
    #[cfg(test)]
    pub(super) socket: Option<Pos2>,
    #[cfg(test)]
    pub(super) first_output: Option<Pos2>,
}
enum Drag {
    Link(Port),
    Move(Pos2, Vec2),
    Box(Pos2),
    Pan,
}
#[derive(Clone)]
struct Port {
    addr: Addr,
    out: bool,
    color: bool,
}
struct Search {
    at: Pos2,
    start: Option<Port>,
    text: String,
    index: usize,
    focus: bool,
}
struct Spec(
    &'static str,
    &'static str,
    &'static str,
    &'static [&'static str],
);
const SPECS: &[Spec] = &[
    Spec(
        "wave",
        "波",
        "中心の上下を往復",
        &["clock", "input", "period", "phase", "offset"],
    ),
    Spec(
        "cycle",
        "周期・開度",
        "閉じてから開き、また閉じる",
        &["clock", "period", "input", "offset", "phase"],
    ),
    Spec(
        "noise",
        "雑音・ゆらぎ",
        "同じ時刻で同じ揺れ",
        &["clock", "input", "speed", "seed", "offset"],
    ),
    Spec(
        "spring",
        "ばね",
        "目標を行き過ぎて揺れ戻る",
        &["input", "offset"],
    ),
    Spec("flow", "流れ", "速さを毎コマ足す", &["input", "offset"]),
    Spec("hlsl", "HLSL 関数", "入力 x を自分の式で変える", &["input"]),
    Spec("time", "時間", "今の秒数", &[]),
    Spec("constant", "数", "一つの値を何か所にも", &["input"]),
    Spec("color", "色", "一色を共有", &["color"]),
    Spec("add", "足す", "二つの数の和", &["input", "other"]),
    Spec(
        "subtract",
        "引く",
        "値から引く数を引く",
        &["input", "other"],
    ),
    Spec("multiply", "掛ける", "大きさを変える", &["input", "other"]),
    Spec(
        "divide",
        "割る",
        "割る数がゼロならゼロ",
        &["input", "other"],
    ),
    Spec(
        "range",
        "範囲を変える",
        "上下限を別の幅へ",
        &["input", "low", "high", "min", "max"],
    ),
    Spec(
        "curve",
        "曲線・なめらかに",
        "入りと抜きを緩やかに",
        &["input", "low", "high"],
    ),
    Spec(
        "if",
        "条件",
        "条件の値で二つの数を切り替える",
        &["ratio", "input", "other"],
    ),
    Spec(
        "mix",
        "混ぜる",
        "二つの数の間を割合で選ぶ",
        &["ratio", "input", "other"],
    ),
    Spec(
        "gradient",
        "色の間",
        "二色を割合で混ぜる",
        &["ratio", "color", "end"],
    ),
    Spec("gray", "灰色に変える", "数を白黒の濃さへ", &["input"]),
    Spec("brightness", "明るさ", "色から明るさを取り出す", &["color"]),
    Spec("coordinate", "座標", "選んだ物体の位置を読む", &["input"]),
    Spec("base", "元の値", "線をつなぐ前の値", &[]),
];
fn spec(i: &Item) -> &'static Spec {
    SPECS
        .iter()
        .find(|s| matches!(i.values.get("op"),Some(V::Choice(v)) if v==s.0))
        .unwrap_or(&SPECS[0])
}
fn colored(s: &Spec) -> bool {
    matches!(s.0, "gradient" | "gray" | "color")
}
fn input(s: &Spec, color: bool) -> Option<&'static str> {
    s.3.iter()
        .copied()
        .find(|&k| k != "seed" && matches!(k, "color" | "end") == color)
}
fn pos(i: &Item) -> Pos2 {
    let get = |k| match i.values.get(k) {
        Some(V::Number(n)) => *n as f32,
        _ => 0.,
    };
    pos2(get("x"), get("y"))
}
fn located(i: Item, p: Pos2) -> Item {
    i.with("x", V::Number(p.x.into()))
        .with("y", V::Number(p.y.into()))
}
fn edges(p: &Project) -> impl Iterator<Item = (KeyId, &Addr, &Addr)> {
    p.items(K::Wire)
        .filter_map(|w| Some((w.id, w.address("from").ok()?, w.address("to").ok()?)))
}
struct Changes<'a> {
    p: &'a Project,
    stage: KeyId,
    ops: Vec<Op>,
    purpose: usize,
    node: KeyId,
    wire: KeyId,
}
impl<'a> Changes<'a> {
    fn new(p: &'a Project, stage: KeyId) -> Self {
        Self {
            p,
            stage,
            ops: vec![],
            purpose: 0,
            node: p.next_id(K::Node),
            wire: p.next_id(K::Wire),
        }
    }
    fn add(&mut self, op: &str, at: Pos2, base: f64) -> KeyId {
        let id = self.node;
        self.node.1 += 1;
        let mut i = located(
            Item::new(id, Some(self.stage)).with("op", V::Choice(op.into())),
            at,
        );
        i = i.with("purpose", V::Choice(purpose::KEYS[self.purpose].into()));
        if op == "hlsl" {
            i = i
                .with("source", V::Text(theo_core::formula::INITIAL.into()))
                .with("input", V::Number(base))
        }
        for (k, n) in match op {
            "wave" | "noise" => vec![
                ("input", 1.),
                ("offset", base),
                ("period", 3.),
                ("speed", 2.),
            ],
            "spring" => vec![("input", base + 1.), ("offset", base)],
            "flow" => vec![("input", 1.), ("offset", base)],
            "cycle" => vec![("input", 1.), ("period", 6.)],
            "curve" => vec![("low", 0.)],
            "constant" => vec![("input", base)],
            _ => vec![("other", 1.)],
        } {
            i = i.with(k, V::Number(n))
        }
        if matches!(op, "gradient" | "color") {
            i = i
                .with("color", V::Color([1., 0.18, 0.095, 1.]))
                .with("end", V::Color([0.227, 0.61, 0.753, 1.]))
        }
        if op == "noise" {
            i = i.with("seed", V::Int(1))
        }
        self.ops.push(Op::Create(i));
        id
    }
    fn link(&mut self, from: Addr, to: Addr) {
        if let Some((id, _, _)) = edges(self.p).find(|(_, _, b)| **b == to) {
            self.ops.push(Op::Remove(id))
        }
        self.ops.push(Op::Create(
            Item::new(self.wire, Some(self.stage))
                .with("from", V::Address(from))
                .with("to", V::Address(to)),
        ));
        self.wire.1 += 1;
    }
    fn delete(&mut self, ids: &Set<KeyId>) {
        let wires: Map<_, _> = edges(self.p).map(|(id, a, b)| (b, (id, a))).collect();
        for (&to, &(w, from)) in &wires {
            if ids.contains(&to.0) {
                self.ops.push(Op::Remove(w));
                continue;
            }
            if !ids.contains(&from.0) {
                continue;
            }
            let mut prev = from;
            while ids.contains(&prev.0) {
                let Ok(i) = self.p.item(prev.0) else {
                    break;
                };
                let Some((_, a)) = spec(i)
                    .3
                    .iter()
                    .filter_map(|k| wires.get(&i.id.at(k)))
                    .find(|(_, a)| {
                        let color = self
                            .p
                            .item(a.0)
                            .is_ok_and(|v| v.id.0 == K::Node && colored(spec(v)));
                        color == colored(spec(i))
                    })
                else {
                    break;
                };
                prev = a;
            }
            if ids.contains(&prev.0) {
                self.ops.push(Op::Remove(w))
            } else {
                self.link(prev.clone(), to.clone())
            }
        }
        self.ops.extend(ids.iter().copied().map(Op::Remove))
    }
    fn paste(&mut self, clip: &[Item], delta: Vec2) -> Set<KeyId> {
        let mut ids = Map::new();
        for old in clip.iter().filter(|i| i.id.0 == K::Node) {
            let mut i = located(old.clone(), pos(old) + delta)
                .with("purpose", V::Choice(purpose::KEYS[self.purpose].into()));
            i.stage = Some(self.stage);
            i.id = self.node;
            self.node.1 += 1;
            ids.insert(old.id, i.id);
            self.ops.push(Op::Create(i))
        }
        for w in clip.iter().filter(|i| i.id.0 == K::Wire) {
            let mut a = w.address("from").unwrap().clone();
            let mut b = w.address("to").unwrap().clone();
            if let Some(&id) = ids.get(&a.0) {
                a.0 = id;
            } else if !self.p.item(a.0).is_ok_and(|item| {
                item.stage == Some(self.stage)
                    && matches!(item.values.get("op"),Some(V::Choice(op)) if op=="adjust")
            }) {
                continue;
            }
            b.0 = ids[&b.0];
            self.link(a, b)
        }
        ids.into_values().collect()
    }
}
fn copy_values(d: &mut Doc, ui: &mut Ui) {
    let Some(id) = d.selection().first().copied() else {
        return;
    };
    let p = d.displayed();
    if p.fixed().contains(&id) || p.stage_of(id).ok().flatten() != Some(p.selected_stage()) {
        return;
    }
    if !p
        .read_value(&id.at("pattern"))
        .ok()
        .is_some_and(|v| v.id().is_some())
        && !p
            .layer(id)
            .is_ok_and(|l| matches!(l.content, Content::Vector(_)))
    {
        return;
    }
    let mut cache = theo_core::Cache::default();
    let Ok(f) = theo_core::evaluate(p, p.selected_stage(), p.workspace.time.into(), &mut cache)
    else {
        return;
    };
    let (node, poses, label) = if let Some(node) = placement::generator(f, id) {
        if placement::text_unit(f, node).is_some() {
            return;
        }
        (
            node,
            render::scene::arranged_poses(f, id, node),
            "複製ごとの値",
        )
    } else if let Ok(layer) = p.layer(id)
        && matches!(layer.content, Content::Vector(_))
    {
        (id, placement::point_poses(f, layer), "点ごとの値")
    } else {
        return;
    };
    let Some(first) = poses.first() else { return };
    let key = Id::unique(("placement-slot", &p.project_id, id));
    let mut slot = ui
        .data(|m| {
            m.get_temp::<i64>(key.with("values"))
                .or_else(|| m.get_temp::<i64>(key))
        })
        .filter(|s| poses.iter().any(|p| p.slot == *s))
        .unwrap_or(first.slot);
    ui.push_id((id, node), |ui| {
        ui.collapsing(label, |ui| {
            ScrollArea::vertical().max_height(144.).show(ui, |ui| {
                let before = slot;
                controls::individual(d, ui, f, id, node, &poses, (&mut slot, true));
                if before != slot {
                    ui.data_mut(|m| m.insert_temp(key.with("values"), slot));
                }
            });
        });
    });
}

fn draw(d: &mut Doc, ui: &mut Ui) {
    copy_values(d, ui);
    // 再生と配線の操作が折り返しても、下に値を読む場所を残す。
    ui.spacing_mut().item_spacing = vec2(5., 3.);
    ui.spacing_mut().interact_size.y = 24.;
    ui.spacing_mut().button_padding.y = 2.;
    let mut s = std::mem::take(&mut d.state.nodes);
    s.drawn = true;
    let mut playing = d.state.playing;
    let show_play = !d.state.motion.open
        && !d.state.compare.view.mode().active()
        && d.screen_id() != "compare"
        && !(d.screen_id() == "scene" && d.state.scene.has_motion())
        && !playing;
    let p = d.displayed();
    let stage = p.selected_stage();
    if ui.input(|i| i.key_pressed(Key::Escape) || !i.focused) {
        s.cancel_drag();
        s.search = None;
        s.message.clear();
    }
    if s.cache.last().is_some_and(|f| f.stage != stage) {
        s.views.clear();
        s.editing = None;
        s.checking = None;
        s.selected_wire = None;
        s.cancel_drag();
        s.search = None;
        s.selected.clear();
        s.fit = true;
    }
    let mut seek = None;
    let mut changes = Changes::new(p, stage);
    if s.zoom == 0. {
        s.zoom = 1.;
        s.fit = true
    }
    if s.target.as_ref().is_some_and(|a| {
        p.read_value(a).is_err()
            || p.stage_of(a.0)
                .ok()
                .flatten()
                .is_some_and(|owner| owner != stage)
    }) {
        s.target = None
    }
    s.selected
        .retain(|id| p.item(*id).is_ok_and(|i| i.stage == Some(stage)));
    let mut cache = std::mem::take(&mut s.cache);
    if let Ok(frame) = theo_core::evaluate(p, stage, p.workspace.time.into(), &mut cache) {
        purpose::bar(ui, &mut s, &mut changes, frame);
        changes.purpose = s.purpose;
        if !purpose::editor(ui, &mut s, &mut changes, frame) {
            seek = dynamics::bar(
                ui,
                &mut s,
                &mut changes,
                frame.render_stamp(),
                &mut playing,
                show_play,
            );
            canvas::show(ui, &mut s, &mut changes, frame);
        }
    } else {
        playing = false;
        if let Some(a) = &cache.counts.failed_at {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!("{}で計算が止まりました", inspect::name(p, a)),
            );
        } else {
            ui.label("この時刻の計算に失敗しました。");
        }
        if action(ui, "先頭へ") {
            seek = Some(0.)
        }
    }
    s.cache = cache;
    if !changes.ops.is_empty() {
        let ops = changes.ops;
        let applying = s.editing.filter(
            |id| matches!(ops.as_slice(), [Op::Set(a, V::Text(_))] if *a == id.at("source")),
        );
        if applying.is_none()
            && !crate::ui::widgets::color_open(ui.ctx())
            && ui.input(|i| i.pointer.primary_down())
            && ops
                .iter()
                .all(|o| matches!(o, Op::Set(a, _) if a.1 != "bake"))
        {
            d.preview_ops(ops);
            d.state.nodes = s;
            return;
        }
        match d.editor.manual(ops) {
            Ok(()) => {
                if let Some(id) = applying {
                    s.drafts.remove(&id);
                    s.editing = None;
                }
                s.message.clear();
                d.changed()
            }
            Err(_) => s.message = "計算の変更に失敗しました。".into(),
        }
        ui.ctx().request_repaint();
    }
    if playing && !d.state.playing {
        d.state.screen = Some("canvas");
    }
    d.state.playing = playing && seek.is_none();
    if let Some(t) = seek {
        d.editor.workspace().time = t;
        d.refresh = true;
        ui.ctx().request_repaint();
    }
    if let Some(id) = s.save.take() {
        calculations::save(d, id);
    }
    d.state.nodes = s;
}

impl State {
    pub(super) fn searching(&self) -> bool {
        self.search.is_some()
    }
    pub(super) fn available(&self, id: &str) -> bool {
        match id {
            "copy" | "duplicate" => !self.selected.is_empty(),
            "delete" => self.selected_wire.is_some() || !self.selected.is_empty(),
            "paste" => self.can_paste,
            _ => true,
        }
    }
    pub(super) fn under_pointer(&self, ui: &Context) -> bool {
        self.rect
            .is_some_and(|r| ui.input(|i| i.pointer.hover_pos().is_some_and(|p| r.contains(p))))
    }

    fn cancel_drag(&mut self) {
        self.drag = None;
        if let Some((selected, pan)) = self.before_drag.take() {
            self.selected = selected;
            self.pan = pan;
        }
    }
}

pub(super) fn correct(d: &mut Doc, ops: &[Op], dragging: bool) -> bool {
    let [Op::Set(a, v)] = ops else { return false };
    let p = d.editor.project();
    if !motion::driven(p, a) {
        return false;
    }
    controls::change(d, vec![Op::Set(a.clone(), v.clone())], dragging);
    true
}
fn pattern(id: Obj, stage: Obj, layout: &str, spacing: f64) -> Item {
    Item::new(id, Some(stage))
        .with("op", Value::Choice("array".into()))
        .with("layout", Value::Choice(layout.into()))
        .with("spacing", Value::Number(spacing))
}
fn create(d: &mut Doc, name: &str) {
    let p = d.editor.project();
    let stage = p.selected_stage();
    let node = p.next_id(Kind::Node);
    if name == "街灯" {
        let item = Item::new(p.next_id(Kind::Object), Some(stage))
            .with("name", Value::Text(name.into()))
            .with("shape", Value::Choice("cylinder".into()))
            .with("pattern", Value::Ref(Some(node)))
            .with("position.x", Value::Number(-1.8))
            .with("position.y", Value::Number(-0.9));
        let rule = pattern(node, stage, "curve", 0.72).with("form", Value::Choice("lamp".into()));
        scene::insert_generated(d, item, vec![Op::Create(rule)]);
        d.state.screen = Some("nodes");
        return;
    }
    let (w, h) = p.size();
    let width = w as f64;
    let id = p.next_id(Kind::Layer);
    let mut l = Layer::screen(
        id.1,
        stage,
        name.into(),
        if name == "文字" {
            Content::Text
        } else {
            Content::Shape
        },
    );
    let size = (width / 18.).clamp(8., 72.);
    for (key, v) in [
        ("pattern", Value::Ref(Some(node))),
        ("position.x", Value::Number(width * 0.15)),
        ("position.y", Value::Number(h as f64 * 0.3)),
        ("width", Value::Number(size * 0.42)),
        ("height", Value::Number(size)),
        ("size", Value::Number(size)),
        ("text", Value::Text("灯".into())),
        ("shape", Value::Text("rect".into())),
        ("color", Value::Color([0.04, 0.22, 0.34, 1.])),
    ] {
        l.values.insert(key.into(), v);
    }
    let mut rule = pattern(node, stage, "curve", width / 8.);
    if name == "文字" {
        rule = letters::rule(rule, size);
    }
    d.apply_ops(vec![
        Op::Create(rule),
        Op::Layer(Box::new(l), p.layers().len()),
    ]);
    if d.editor.project().layer(id).is_ok() {
        d.select([id]);
    }
}
fn action(ui: &mut Ui, label: &str) -> bool {
    let response = ui.button(label);
    #[cfg(feature = "replay")]
    replay::mark(label, &response);
    response.clicked()
}
const SOURCES: [&str; 3] = ["街灯", "図形", "文字"];
pub(super) fn choices(d: &Doc, out: &mut commands::Choices, ctx: &Context) {
    let state = &d.state.nodes;
    if state.rect.is_some() && state.editing.is_none() && d.screen_id() != "references" {
        let p = d.displayed();
        for spec in SPECS {
            if !canvas::available(spec, p, state) {
                continue;
            }
            out.run(
                &format!("計算を追加　{}", spec.1),
                &format!("{} {}", spec.0, spec.2),
                move |d| d.state.nodes.quick_add = Some(spec),
            );
        }
        canvas::choices(state, p, out);
    }
    if d.screen_id() == "nodes" {
        scene::shape_choice(d, out);
    }
    if d.screen_id() != "nodes" && state.rect.is_none() {
        return;
    }
    for (i, name) in purpose::PURPOSES.into_iter().enumerate() {
        out.run(&format!("計算　{name}"), purpose::KEYS[i], move |d| {
            d.state.nodes.switch(i)
        });
    }
    if d.screen_id() != "nodes" {
        return;
    }
    placement_choices(d, out, ctx);
    for name in SOURCES {
        out.run(&format!("{name}を追加"), "並べる", move |d| {
            create(d, name)
        });
    }
}
fn sources(d: &mut Doc, ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        let p = d.displayed();
        let stage = p.selected_stage();
        let selected = d.selection().first().copied();
        let mut list = Vec::new();
        for item in p.items(Kind::Object).filter(|i| i.stage == Some(stage)) {
            if matches!(item.values.get("shape"),Some(Value::Choice(s)) if s!="group") {
                let name = match item.values.get("name") {
                    Some(Value::Text(t)) if !t.is_empty() => t.clone(),
                    _ => "物体".into(),
                };
                list.push((item.id, name))
            }
        }
        list.extend(
            p.layers_in(stage)
                .filter(|l| {
                    matches!(
                        l.content,
                        Content::Text | Content::Shape | Content::Vector(_)
                    )
                })
                .map(|l| (l.uid(), l.name.clone())),
        );
        if !list.is_empty() {
            let label = list
                .iter()
                .find(|(i, _)| Some(*i) == selected)
                .map_or("並べるものを選ぶ", |(_, name)| name.as_str());
            let combo = ComboBox::from_id_salt("sources")
                .selected_text(label)
                .width(148.)
                .show_ui(ui, |ui| {
                    for (id, name) in list {
                        if ui.choice(Some(id) == selected, name).clicked() {
                            d.select([id]);
                        }
                    }
                });
            ui.ctx()
                .accesskit_node_builder(combo.response.id, |n| n.set_label("並べる物"));
        }
        for name in SOURCES {
            let add = ui.button(format!("{name}を追加"));
            #[cfg(feature = "replay")]
            replay::mark(name, &add);
            if add.clicked() {
                create(d, name)
            }
        }
    });
}

fn placement_choices(d: &Doc, out: &mut commands::Choices, ctx: &Context) {
    let Some(id) = d.selection().first().copied() else {
        return;
    };
    let p = d.displayed();
    if p.fixed().contains(&id) || p.stage_of(id).ok().flatten() != Some(p.selected_stage()) {
        return;
    }
    let mut cache = theo_core::Cache::default();
    let Ok(f) = theo_core::evaluate(p, p.selected_stage(), p.workspace.time.into(), &mut cache)
    else {
        return;
    };
    let Some(node) = placement::generator(f, id) else {
        return;
    };
    let poses = render::scene::arranged_poses(f, id, node);
    // 一字ずつ並べた文字は、並べる画面の専用の欄で直す。
    if poses.is_empty() || placement::text_unit(f, node).is_some() {
        return;
    }
    let key = Id::unique(("placement-slot", &p.project_id, id));
    let shape = if p.layer(id).is_ok_and(|l| l.content == Content::Text) {
        "文字 文字サイズ"
    } else {
        "図形 四角 丸 幅 高さ"
    };
    for (label, words) in [
        ("並べた物の形", shape),
        (
            "一つだけ直す",
            "何番目 最後を選ぶ 位置 左右 上下 高さ 奥行き 向き 色 大きさ 濃さ 時間のずれ 計算 直しを外す 選んだものに付け直す",
        ),
        (
            "並べ方",
            "数 間隔 向き ばらつき 曲がり 列数 曲線 格子 円 面にばらまく 道に沿う 先頭に追加 末尾を減らす",
        ),
    ] {
        if label == "一つだけ直す"
            && !ctx
                .data(|m| m.get_temp::<i64>(key))
                .is_some_and(|slot| poses.iter().any(|v| v.slot == slot))
        {
            continue;
        }
        if label == "並べた物の形" && id.0 == Kind::Object {
            continue;
        }
        out.edit(label, words, move |d, ui, _| {
            if d.selection().first() != Some(&id) {
                return;
            }
            let p = d.displayed();
            let mut cache = theo_core::Cache::default();
            let Ok(f) =
                theo_core::evaluate(p, p.selected_stage(), p.workspace.time.into(), &mut cache)
            else {
                return;
            };
            if placement::generator(f, id) != Some(node) {
                return;
            }
            let poses = render::scene::arranged_poses(f, id, node);
            if poses.is_empty() {
                return;
            }
            ScrollArea::vertical().max_height(320.).show(ui, |ui| {
                edit_placement(d, ui, f, id, node, &poses, (key, Some(label)));
            });
        });
    }
}
fn edit_placement(
    d: &mut Doc,
    ui: &mut Ui,
    f: &theo_core::Frame,
    id: Obj,
    node: Obj,
    poses: &[theo_core::placement::CopyPose],
    (key, section): (Id, Option<&str>),
) -> i64 {
    let picked = ui
        .data(|data| data.get_temp::<i64>(key))
        .filter(|slot| poses.iter().any(|v| v.slot == *slot));
    let mut slot = picked.unwrap_or(poses[0].slot);
    if section != Some("一つだけ直す") {
        controls::edit(
            d,
            ui,
            f,
            id,
            node,
            poses,
            (&mut slot, section.or(Some("並べ方"))),
        );
        if section.is_none() && id.0 == Kind::Layer {
            controls::edit(d, ui, f, id, node, poses, (&mut slot, Some("並べた物の形")));
        }
    }
    if picked.is_some() && (section.is_none() || section == Some("一つだけ直す")) {
        controls::edit(d, ui, f, id, node, poses, (&mut slot, Some("一つだけ直す")));
        ui.data_mut(|data| data.insert_temp(key, slot));
    } else if picked.is_none() {
        ui.data_mut(|data| {
            data.remove::<i64>(key);
            data.remove::<Set<i64>>(key.with("group"));
        });
    }
    slot
}
fn arrangement(d: &mut Doc, ui: &mut Ui) {
    let width = ui.available_width();
    let mut focus = None;
    let panel = Panel::right("placement-settings")
        .default_size(248.)
        .size_range(180. ..=(width * 0.45).max(180.))
        .resizable(true);
    panel.show(ui, |ui| {
        ScrollArea::vertical().show(ui, |ui| {
            sources(d, ui);
            let Some(id) = d.selection().first().copied() else {
                return;
            };
            let p = d.displayed();
            if !p.stage_of(id).is_ok_and(|stage| stage == Some(p.selected_stage())) {
                return;
            }
            if id.0 == Kind::Object {
                if !matches!(p.item(id).ok().and_then(|i| i.values.get("shape")), Some(Value::Choice(s)) if s != "group") {
                    return;
                }
            } else if !p.layer(id).is_ok_and(|l| matches!(l.content, Content::Text | Content::Shape | Content::Vector(_))) {
                return;
            }
            if p.fixed().contains(&id) {
                ui.label("固定中");
                return;
            }
            let mut cache = theo_core::Cache::default();
            let Ok(f) =
                theo_core::evaluate(p, p.selected_stage(), p.workspace.time.into(), &mut cache)
            else {
                ui.label(
                    "並びの計算に失敗しました。",
                );
                return;
            };
            if let Ok(layer)=p.layer(id) && matches!(layer.content,Content::Vector(_)){
let mut poses=placement::point_poses(f,layer);
if poses.is_empty(){return;}
let pose=theo_core::drawing::pose(p,layer,Some(f));
for point in &mut poses{
let [x,y]=pose.screen([point.offset[0],point.offset[1]]);
point.offset=[x,y,0.];
}
let key=Id::unique(("placement-slot",&p.project_id,id));
let slot=edit_placement(d,ui,f,id,id,&poses,(key,Some("一つだけ直す")));
focus=Some(direct::Selection{key,id,slot,poses,cache});
return;
}
let generator = placement::generator(f, id);
            let is_text = p.layer(id).is_ok_and(|l| l.content == Content::Text);
            let move_y = if is_text {
                "文字全体を上下に揺らす"
            } else if generator.is_some() {
                "列全体を上下に揺らす"
            } else if id.0 == Kind::Object {
                "立体を上下に揺らす"
            } else {
                "図形を上下に揺らす"
            };
            if action(ui, move_y) {
                let target=id.at("position.y");
                let purpose=purpose::of_target(p,&target); d.state.nodes.switch(purpose);
                d.state.nodes.target=Some(target);
                d.state.nodes.pending=true;
                d.state.nodes.editing=None;
                d.state.screen=Some("canvas");
                return;
            }
            let key = Id::unique(("placement-slot",&p.project_id,id));
            if let Some(node) = generator {
                let letters = is_text && placement::text_unit(f,node).is_some();
                let poses = if letters {
                    render::lettering::letter_positions(p,f,id)
                } else { render::scene::arranged_poses(f, id, node) };
                let slot = if letters {
                    let mut slot = ui
                        .data(|data| data.get_temp::<i64>(key))
                        .filter(|slot| poses.iter().any(|v| v.slot == *slot))
                        .unwrap_or_else(|| poses.first().map_or(0, |p| p.slot));
                    letters::controls(d,ui,f,id,node,&poses,&mut slot);
                    ui.data_mut(|data| data.insert_temp(key, slot));
                    slot
                } else {
                    edit_placement(d,ui,f,id,node,&poses,(key,None))
                };
                focus = Some(direct::Selection {
                    key,
                    id,
                    slot,
                    poses,
                    cache,
                });
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.label("並べ方");
                    let layouts = if is_text { &letters::LAYOUTS[..] } else { &controls::LAYOUTS[..] };
                    for &(label, layout) in layouts {
                        if ui.button(label).clicked() {
                            let p = d.editor.project();
                            let node = p.next_id(Kind::Node);
                            let step = if id.0 == Kind::Layer {
                                p.size().0 as f64 / 8.
                            } else {
                                1.
                            };
                            let mut rule = pattern(node, p.selected_stage(), layout, step);
                            if is_text {
                                rule = letters::rule(rule, number(f,id,"size"));
                            }
                            d.apply_ops(vec![
                                Op::Create(rule),
                                Op::Set(id.at("pattern"), Value::Ref(Some(node))),
                            ]);
                        }
                    }
                });
            }
        });
    });
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    d.rect = rect;
    let (w, h) = d.displayed().size();
    let size = vec2(w as f32, h as f32);
    let scale = (rect.width() / size.x).min(rect.height() / size.y);
    let image = Rect::from_center_size(rect.center(), size * scale);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0., DARK);
    if let Some(tex) = d.view_texture(ui) {
        painter.image(
            tex,
            image,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
    }
    if let Some(selection) = focus
        && !letters::input(d, ui, &selection, &response, image)
    {
        selection.interact(d, ui, &response, image)
    }
}

pub(super) fn connect(p: &Project, object: Obj, wave: Option<Obj>) -> Vec<Op> {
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
    // つなぐ波がまだない時は、「動き」から付ける方が早い。
    if wire.is_none()
        && corrections.is_empty()
        && !p.items(Kind::Node).any(|n| {
            n.stage == Some(p.selected_stage())
                && n.values.get("op") == Some(&Value::Choice("wave".into()))
        })
    {
        return;
    }
    if let Some(ops) = CollapsingHeader::new(if wire.is_some() {
        "高さの動き"
    } else {
        "上下の動きを付ける"
    })
    .default_open(wire.is_some() || !corrections.is_empty())
    .show(ui, |ui| {
        let mut edits = vec![];
        let adjusted = corrections
            .iter()
            .any(|id| p.read_value(&id.at("enabled")) == Ok(Value::Bool(true)));
        if let Some((_, node)) = wire
            && !p
                .item(node)
                .is_ok_and(|i| i.values.contains_key("shelfControls"))
            && p.read_value(&node.at("op")) == Ok(Value::Choice("wave".into()))
        {
            for (key, label) in [
                ("input", "振れ幅"),
                ("period", "周期（秒）"),
                ("phase", "ずれ（度）"),
            ] {
                if let Ok(Value::Number(mut v)) = p.read_value(&node.at(key)) {
                    widgets::setting(ui, label, |ui, caption| {
                        let mut control = DragValue::new(&mut v).speed(0.05);
                        if key == "period" {
                            control = control.range(0.01..=86400.);
                        }
                        let response = ui
                            .add(widgets::number(label, control))
                            .labelled_by(caption.id);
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
                                response
                                    .scroll_to_me_animation(None, style::ScrollAnimation::none());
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
                    "解除後　キーの動き＋手直し"
                } else if adjusted {
                    "解除後　元の高さ＋手直し"
                } else if p.keys(&target).is_empty() {
                    "解除後　元の高さ"
                } else {
                    "解除後　キーの動き"
                });
                if ui
                    .button(if wave {
                        "波を外す"
                    } else {
                        "連動を外す"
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
                .choice(active, format!("波 {} で上下させる", i + 1))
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
