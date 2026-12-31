use super::*;
use crate::ui::widgets::Choices as _;
use doc::Tab;
use theo_core::{
    Id as Item, Kind, Op, Source, Time, Value,
    fields::{Field, fields_for},
};
pub type Draw = fn(&mut Doc, &mut Ui);
pub type Run = fn(&mut Doc);
type MarkInput = fn(&mut Doc, Rect, Gesture);
type Action = fn(&mut Doc, &mut Ui, &Row);
pub struct Pane {
    pub tab: Tab,
    pub name: &'static str,
    pub draw: Draw,
}
pub struct Tool {
    pub id: &'static str,
    pub name: &'static str,
    pub key: Key,
    pub aliases: &'static str,
    pub activate: Run,
}
#[cfg_attr(not(test), allow(dead_code))]
pub struct Command {
    pub id: &'static str,
    pub name: &'static str,
    pub screen: Option<&'static str>,
    pub key: Option<KeyboardShortcut>,
    pub run: Run,
}
#[cfg_attr(not(test), allow(dead_code))]
pub struct Mark {
    pub id: &'static str,
    pub order: i32,
    pub paint: fn(&Doc, &Painter, Rect),
    pub hit: fn(&Doc, Rect, Pos2) -> bool,
    pub input: MarkInput,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Gesture {
    Start(Pos2),
    Move(Pos2),
    End(Pos2),
    Cancel,
}
#[derive(Default)]
pub struct Registry {
    pub samples: Vec<Sample>,
    pub receivers: Vec<incoming::Receiver>,
    sections: Vec<(Kind, &'static str, &'static [&'static str])>,
    pub panes: Vec<Pane>,
    pub screens: Vec<(&'static str, Draw, &'static str)>,
    pub tools: Vec<Tool>,
    pub commands: Vec<Command>,
    pub marks: Vec<Mark>,
    pub actions: Vec<(&'static str, Action)>,
}
#[cfg_attr(not(test), allow(dead_code))]
impl Registry {
    pub fn sample(&mut self, s: Sample) {
        assert!(!self.samples.iter().any(|x| x.name == s.name));
        self.samples.push(s)
    }
    pub fn receiver(&mut self, r: incoming::Receiver) {
        assert!(
            !self
                .receivers
                .iter()
                .any(|x| x.target == r.target && x.kind == r.kind)
        );
        self.receivers.push(r)
    }
    pub fn section(&mut self, kind: Kind, title: &'static str, names: &'static [&'static str]) {
        assert!(
            !self
                .sections
                .iter()
                .any(|(k, t, ns)| *k == kind
                    && (*t == title || names.iter().any(|n| ns.contains(n))))
        );
        self.sections.push((kind, title, names))
    }
    pub fn pane(&mut self, tab: Tab, name: &'static str, draw: Draw) {
        assert!(!self.panes.iter().any(|p| p.tab == tab));
        self.panes.push(Pane { tab, name, draw })
    }
    pub fn screen(&mut self, id: &'static str, name: &'static str, draw: Draw) {
        assert!(!self.screens.iter().any(|p| p.0 == id));
        self.screens.push((id, draw, name))
    }
    pub fn tool(&mut self, t: Tool) {
        assert!(!self.tools.iter().any(|p| p.id == t.id));
        self.tools.push(t)
    }
    pub fn command(&mut self, c: Command) {
        assert!(!self.commands.iter().any(|p| p.id == c.id));
        self.commands.push(c)
    }
    pub fn mark(&mut self, m: Mark) {
        assert!(!self.marks.iter().any(|p| p.id == m.id));
        self.marks.push(m);
        self.marks.sort_by_key(|m| m.order)
    }
    pub fn row_action(&mut self, id: &'static str, a: Action) {
        assert!(!self.actions.iter().any(|p| p.0 == id));
        self.actions.push((id, a))
    }
    #[cfg(test)]
    pub fn validate(&self) {
        theocore::keys::Keys::open(&tests::root(), "theorenderer", bindings::table(self)).unwrap();
    }
}
pub static REG: std::sync::LazyLock<Registry> = std::sync::LazyLock::new(|| {
    let mut r = Registry::default();
    doc::register(&mut r);
    scene::register(&mut r);
    drawing::register(&mut r);
    motion::register(&mut r);
    nodes::register(&mut r);
    references::register(&mut r);
    compare::register(&mut r);
    r
});
#[derive(Default)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct View {
    pub return_scene: bool,
    pub references: references::State,
    pub scene: scene::State,
    pub sparks: sparks::State,
    pub drawing: drawing::State,
    pub compare: compare::State,
    pub nodes: nodes::State,
    pub(super) calculations: calculations::State,
    // 各機能はここに pub scene: scene::State, のように一行追加する。State は機能内で Default を実装する。
    pub screen: Option<&'static str>,
    pub tool: Option<&'static str>,
    pub(super) selection: Vec<Item>,
    pub groups: Vec<Item>,
    pub playing: bool,
    pub motion: motion::State,
    pub owner: Option<(MarkInput, Rect)>,
    typing_number: Option<Id>,
    preview: Option<Preview>,
    cache: theo_core::Cache,
}
impl View {
    pub(super) fn for_project(p: &Project) -> Self {
        Self {
            selection: serde_json::from_value::<Vec<Item>>(p.workspace.layout["selection"].clone())
                .unwrap_or_default()
                .into_iter()
                .filter(|id| {
                    p.stage_of(*id)
                        .is_ok_and(|s| s.is_none_or(|s| s == p.selected_stage()))
                })
                .collect(),
            screen: p.workspace.layout["scene"]
                .as_bool()
                .unwrap_or_else(|| {
                    p.layers().iter().any(|l| {
                        l.id == p.workspace.selected
                            && matches!(l.content, theo_core::Content::Scene3D)
                    })
                })
                .then_some("scene"),
            ..Self::default()
        }
    }
}
pub(super) fn moves(p: &Project, id: Item) -> bool {
    p.motion_keys().iter().any(|k| k.target == id)
        || p.items(Kind::Wire)
            .any(|w| w.address("to").is_ok_and(|to| to.0 == id))
}
// 選んだ層の絵が変わる項目だけを出す。名前や重ね方は層の一覧で直す。
pub(super) fn applies(p: &Project, id: Item, name: &str) -> bool {
    use theo_core::Content;
    if id.0 == Kind::EffectUse && render::effects::ADJUST_FIELDS.contains(&name) {
        return p
            .item(id)
            .is_ok_and(|i| render::effects::kind(p, i) == Some(render::effects::ADJUST));
    }
    if id.0 == Kind::EffectUse && name == "spread" {
        return p
            .item(id)
            .is_ok_and(|i| render::effects::kind(p, i).is_some_and(render::effects::spreads));
    }
    if name == "channel" {
        return id.0 == Kind::Paint
            && p.item(id).is_ok_and(|i| {
                i.values.contains_key("view")
                    && !i.values.contains_key("pin")
                    && !i.values.contains_key("faceLines")
            });
    }
    if name == "size" && id.0 == Kind::Object {
        return p
            .item(id)
            .is_ok_and(|i| matches!(i.values.get("shape"),Some(Value::Choice(s)) if s!="group"));
    }
    if matches!(name, "cornerRadius" | "detail") {
        return id.0 == Kind::Object && p.item(id).is_ok_and(|i|
            matches!(i.values.get("shape"), Some(Value::Choice(shape)) if shape == if name == "cornerRadius" { "box" } else { "coast" }));
    }
    // 二色は写真枠の中の景色だけに効く。
    if id.0 == Kind::Object && matches!(name, "duotone" | "dark" | "bright") {
        return p.item(id).is_ok_and(
            |i| matches!(i.values.get("part"), Some(Value::Text(part)) if part == "写真枠"),
        );
    }
    // 並べ方は「並べて複製」で直す。ここには直す所がない。
    if id.0 == Kind::Object && name == "pattern" {
        return false;
    }
    if id.0 == Kind::Object && name == "useMorph" {
        return p
            .item(id)
            .is_ok_and(|i| matches!(i.values.get("shape"), Some(Value::Choice(s)) if s == "glb"));
    }
    // 動き全体の調整は、動きが付いてから出す。控えはタイムラインで使う。
    if id.0 == Kind::Object && name.starts_with("motion.") {
        return name != "motion.poses" && moves(p, id);
    }
    if id.0 != Kind::Layer {
        return true;
    }
    let Some(l) = p.layers().iter().find(|l| l.uid() == id) else {
        return true;
    };
    if l.is_gradient() {
        return matches!(
            name,
            "visible"
                | "opacity"
                | "blend"
                | "rotation"
                | "position.x"
                | "position.y"
                | "scale.x"
                | "scale.y"
                | "gradient_start"
                | "gradient_end"
                | "gradient_circle"
        ) || theo_core::gradient::STOPS.iter().any(|&(on, color, pos)| {
            (name == color || name == pos) && l.values.get(on) == Some(&Value::Bool(true))
        });
    }
    if matches!(name, "mirror_x" | "mirror_y") {
        return matches!(l.content, Content::Text | Content::Image);
    }
    if panels::active(l) {
        return matches!(name, "visible" | "opacity" | "blend")
            || (matches!(name, "rotation" | "position.x" | "position.y")
                && l.content != Content::Folder)
            || panels::field(l, name);
    }
    match name {
        "faceDepth" | "pickedFaces" | "operand" | "combine" | "wholeSurface" | "sizeVariation" => {
            false
        }
        "visible" | "opacity" | "blend" | "rotation" => true,
        _ if name.starts_with("position.") || name.starts_with("scale.") => true,
        "width" | "height" => matches!(l.content, Content::Text | Content::Shape | Content::Image),
        "text" | "font" | "align" | "ruby" | "vertical" | "bold" | "shadow" | "accent_bold"
        | "accent_color" | "leading" | "shift" | "tracking" | "size" => l.content == Content::Text,
        "color" | "outline" | "stroke" => matches!(l.content, Content::Text | Content::Shape),
        "radius" => l.content == Content::Shape,
        "image" | "lightness" | "saturation" | "frame_rate" | "frame_offset" => {
            l.content == Content::Image
        }
        "svg_source" => {
            matches!(l.content, Content::Vector(_) | Content::Image) && l.values.contains_key(name)
        }
        "holdLast" => l.stage_source().is_some(),
        "opening" => l.values.contains_key("mechanism"),
        _ if name.starts_with("spark_") => l.values.contains_key("spark_origin"),
        _ if name.starts_with("follow") => l.values.contains_key("follow"),
        _ => false,
    }
}

impl Doc {
    pub(super) fn visit(&mut self, id: &'static str) {
        self.finish_field_change();
        self.finish_stroke();
        self.commit_opacity();
        if !self.composing {
            self.commit_name();
            self.finish_letters();
        }
        if id == "past" {
            self.past.open();
        }
        if self.fitting.cancel() {
            self.refresh = true;
        }
        self.cancel_mark();
        self.cancel_region();
        nodes::end_faces(self);
        self.cancel_preview();
        if id == "references" && self.state.playing {
            motion::play(self);
        }
        if matches!(self.screen_id(), "scene" | "canvas") {
            self.state.return_scene = self.screen_id() == "scene";
        }
        if self.screen_id() == "references" && id != "references" {
            self.state.references.leave();
        }
        self.state.screen = Some(if id == "canvas" && self.state.return_scene {
            "scene"
        } else {
            id
        });
    }
    pub fn screen_id(&self) -> &'static str {
        self.state.screen.unwrap_or("canvas")
    }
    pub fn activate(&mut self, t: &Tool) {
        self.finish_field_change();
        self.state.scene.layer_mode = None;
        if self.screen_id() == "scene" {
            self.cancel_preview();
            self.state.screen = None;
            self.state.scene.previous = std::mem::take(&mut self.state.selection);
            let target = match self.state.scene.previous.as_slice() {
                [id] => Some(*id),
                _ => None,
            };
            self.face_target(target);
            if let Some(i) = self.displayed().layers().iter().position(|l| {
                l.content == theo_core::Content::Scene3D
                    && l.stage == self.displayed().selected_stage()
            }) {
                // 3Dの層を選び直した時も、切り抜きの土台ではなく元の線へ戻る。
                let resume = self.state.scene.resume_drawing;
                let p = self.displayed();
                if self.selected_index() <= i {
                    let scene = p.layers()[i].id;
                    let layer = p.layers()[i..]
                        .iter()
                        .filter(|l| {
                            matches!(
                                l.content,
                                theo_core::Content::Raster | theo_core::Content::Vector(_)
                            ) && l.stage == p.selected_stage()
                                && l.visible
                                && !l.fixed
                                && !drawing::face::backing(p, l)
                        })
                        .min_by_key(|l| resume != Some((scene, l.id)))
                        .map(|l| l.id);
                    self.editor.workspace().selected = layer.unwrap_or(p.layers()[i].id);
                }
            }
        }
        self.state.tool = Some(t.id);
        (t.activate)(self)
    }
    pub fn select(&mut self, ids: impl IntoIterator<Item = Item>) {
        self.finish_field_change();
        self.finish_stroke();
        self.commit_opacity();
        if !self.composing {
            self.commit_name();
        }
        self.cancel_preview();
        let mut seen = std::collections::BTreeSet::new();
        self.face_target(None);
        self.state.selection = ids.into_iter().filter(|id| seen.insert(*id)).collect();
        if let Some(Item(Kind::Layer, id)) = self.state.selection.first().copied()
            && self.editor.project().layers().iter().any(|l| l.id == id)
        {
            self.editor.workspace().selected = id;
            if self.state.selection.len() == 1 {
                self.state.selection.clear();
            }
        }
    }
    pub fn selection(&self) -> Vec<Item> {
        if self.state.selection.is_empty() {
            // 一枚ずつ描いた絵は、動かす時も効果を足す時も全体で扱う。
            vec![
                self.reel()
                    .unwrap_or(Item(Kind::Layer, self.editor.project().workspace.selected)),
            ]
        } else {
            self.state.selection.clone()
        }
    }
    pub fn cancel_mark(&mut self) {
        if let Some((input, image)) = self.state.owner.take() {
            self.cancel_preview();
            input(self, image, Gesture::Cancel)
        }
    }
    pub fn marks(
        &mut self,
        marks: &[Mark],
        painter: &Painter,
        image: Rect,
        pressed: bool,
        down: bool,
        pos: Pos2,
    ) -> bool {
        if !self.state.compare.view.mode().active() {
            for m in marks {
                (m.paint)(self, painter, image)
            }
        }
        if self.state.owner.is_none()
            && pressed
            && !self.painting
            && let Some(i) = marks.iter().rposition(|m| (m.hit)(self, image, pos))
        {
            self.state.owner = Some((marks[i].input, image));
            (marks[i].input)(self, image, Gesture::Start(pos));
            if down {
                return true;
            }
        }
        if let Some((input, start)) = self.state.owner {
            if !down {
                self.state.owner = None
            }
            input(
                self,
                start,
                if down {
                    Gesture::Move(pos)
                } else {
                    Gesture::End(pos)
                },
            );
            return true;
        }
        false
    }
}
pub struct Row {
    pub field: &'static Field,
    pub ids: Vec<Item>,
    pub value: Value,
    pub(super) values: Vec<Value>,
    pub(super) different: [bool; 4],
    pub mixed: bool,
    pub source: &'static str,
}
fn source(s: &Source) -> &'static str {
    match s {
        Source::Placed => "置いた値",
        Source::Shared(_) => "共有",
        Source::Keys(_) => "キー",
        Source::Wire(..) | Source::Node(_) => "計算",
        Source::Correction(_) => "手直し",
    }
}
impl Doc {
    pub fn rows(&mut self) -> Vec<Row> {
        self.rows_for(self.selection())
    }
    pub(super) fn rows_for(&mut self, ids: Vec<Item>) -> Vec<Row> {
        let Some(&first) = ids.first() else {
            return vec![];
        };
        let p = self
            .state
            .preview
            .as_ref()
            .map_or_else(|| self.editor.project(), |v| &v.project);
        let stage = p
            .stage_of(first)
            .ok()
            .flatten()
            .unwrap_or(p.layers()[self.selected_index()].stage);
        let Ok(frame) = theo_core::evaluate(
            p,
            stage,
            Time::Seconds {
                seconds: p.workspace.time,
            },
            &mut self.state.cache,
        ) else {
            return vec![];
        };
        fields_for(first.0)
            .filter(|field| !field.name.starts_with("pivot."))
            .filter_map(|field| {
                let mut values = ids.iter().map(|id| frame.values.get(&id.at(field.name)));
                let v = values.next()??;
                let mut mixed = false;
                let mut all = vec![v.value.clone()];
                let mut different = [false; 4];
                let label = |value: &theo_core::Resolved| {
                    if value
                        .steps
                        .iter()
                        .any(|s| s.active && matches!(s.source, Source::Correction(_)))
                    {
                        match value.source {
                            Source::Wire(..) => "計算＋手直し",
                            Source::Keys(_) => "キー＋手直し",
                            _ => "手直し",
                        }
                    } else {
                        source(&value.source)
                    }
                };
                let mut stage = label(v);
                for other in values {
                    let other = other?;
                    mixed |= v.value != other.value;
                    let mut next = other.value.clone();
                    for (i, (a, b)) in parts(&mut all[0]).iter().zip(parts(&mut next)).enumerate() {
                        different[i] |= a != b
                    }
                    all.push(next);
                    if stage != label(other) {
                        stage = "決まり方が異なります"
                    }
                }
                Some(Row {
                    field,
                    ids: ids.clone(),
                    value: v.value.clone(),
                    mixed,
                    values: all,
                    different,
                    source: stage,
                })
            })
            .collect()
    }
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn set_row(&mut self, row: &Row, value: Value) {
        self.apply_ops(row.ops(value))
    }
    pub(super) fn apply_ops(&mut self, mut ops: Vec<Op>) {
        // 新しいレイヤーは、動く絵の中ではなく上に置く。
        if let Some(reel) = self.reel()
            && let Some(top) = self
                .editor
                .project()
                .layers()
                .iter()
                .position(|l| l.uid() == reel)
        {
            for op in &mut ops {
                if let Op::Layer(l, n) = op
                    && l.parent != Some(reel)
                    && *n > 0
                    && *n <= top
                {
                    *n = top + 1;
                }
            }
        }
        let rev = self.editor.project().revision;
        match self.editor.manual(ops) {
            Err(e) => self.error = e.into(),
            Ok(()) if self.editor.project().revision != rev => self.changed(),
            _ => {}
        }
    }
    pub fn field_rows(&mut self, ui: &mut Ui) {
        self.show_fields(ui, &REG)
    }
    pub(super) fn show_fields(&mut self, ui: &mut Ui, reg: &Registry) {
        if self.state.selection.is_empty()
            && !self.state.motion.open
            && reg
                .actions
                .iter()
                .all(|a| matches!(a.0, "motion" | "nodes.drive"))
            && reg.sections.is_empty()
        {
            return;
        }
        let mut rows = self.rows();
        let p = self.displayed();
        rows.retain(|r| {
            r.field.name != "holdLast"
                && (r.source != "置いた値" || r.ids.iter().all(|&id| applies(p, id, r.field.name)))
        });
        if self.state.motion.open {
            motion::prepare(&mut rows, self.state.scene.layer_mode);
            rows.sort_by_key(|r| r.field.name != "panel_value");
        }
        if reg.sections.is_empty()
            && !rows.is_empty()
            && rows.iter().all(|r| r.field.kind == Kind::Object)
        {
            scene::transform_rows(self, ui, &mut rows);
            self.object_fields(ui, &rows, reg);
            return;
        }
        for &(kind, title, names) in &reg.sections {
            let mut section = rows
                .iter()
                .filter(|r| r.field.kind == kind && names.contains(&r.field.name))
                .peekable();
            if section.peek().is_some() {
                CollapsingHeader::new(title)
                    .default_open(true)
                    .show(ui, |ui| {
                        for row in section {
                            self.show_row(ui, row, reg)
                        }
                    });
            }
        }
        for row in &rows {
            if !reg
                .sections
                .iter()
                .any(|(k, _, names)| *k == row.field.kind && names.contains(&row.field.name))
            {
                self.show_row(ui, row, reg)
            }
        }
    }
    pub(super) fn object_fields(&mut self, ui: &mut Ui, rows: &[Row], reg: &Registry) {
        for (title, prefix) in [
            ("位置", "position."),
            ("回転", "rotation."),
            ("大きさ", "scale."),
        ] {
            let mut axes = rows
                .iter()
                .filter(|r| r.field.name.starts_with(prefix))
                .peekable();
            if axes.peek().is_some() {
                ui.strong(title);
                for row in axes {
                    self.show_row(ui, row, reg);
                }
            }
        }
        for title in ["写真枠の色", "動きの調整", "その他"] {
            let mut section = rows
                .iter()
                .filter(|r| {
                    let name = r.field.name;
                    if scene::axis(name).is_some() {
                        return false;
                    }
                    let group = match name {
                        "bright" | "dark" | "duotone" | "color" => "写真枠の色",
                        name if name.starts_with("motion.") => "動きの調整",
                        "detail" | "size" | "cornerRadius" => return false,
                        _ => "その他",
                    };
                    group == title
                })
                .peekable();
            if section.peek().is_some() {
                let open = self.state.scene.sections.contains(title);
                let header = CollapsingHeader::new(title)
                    .open(Some(open))
                    .show(ui, |ui| {
                        for row in section {
                            self.show_row(ui, row, reg);
                        }
                    });
                if self.state.scene.reveal == Some(title) {
                    header.header_response.scroll_to_me(Some(Align::Min));
                    self.state.scene.reveal = None;
                }
                if header.header_response.clicked() {
                    if open {
                        self.state.scene.sections.remove(title);
                    } else {
                        self.state.scene.sections.insert(title.to_owned());
                    }
                }
            }
        }
    }
    pub(super) fn transform_row(&mut self, ui: &mut Ui, title: &str, rows: [&Row; 3]) {
        // 狭い欄では見出しを上に置き、三つの向きを必ず横に並べる。
        let narrow = ui.available_width() < 220.;
        if narrow {
            ui.label(title);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = if narrow { 1. } else { 2. };
            ui.spacing_mut().button_padding.x = if narrow { 0. } else { 1. };
            let key = if narrow { 16. } else { 24. };
            ui.spacing_mut().interact_size = vec2(key, 24.);
            if narrow {
                ui.style_mut().override_font_id = Some(FontId::proportional(11.));
            } else {
                ui.add_sized([40., 24.], Label::new(title).wrap());
            }
            // 軸の名前、記録のボタン、すき間を除いた残りを数値に使う。
            let gap = ui.spacing().item_spacing.x;
            // 右端はスクロールバーと重ねない。
            let room = ui.available_width() - ui.spacing().scroll.floating_width - 2.;
            let cell = ((room + gap) / 3. - 9. - key - 3. * gap)
                .floor()
                .clamp(16., 70.);
            for (axis, row) in ["X", "Y", "Z"].into_iter().zip(rows) {
                ui.push_id((&row.ids, row.field.name), |ui| {
                    let Value::Number(mut value) = row.value else {
                        return;
                    };
                    let label = ui
                        .add_sized([9., 24.], Label::new(axis))
                        .on_hover_text(row.field.label);
                    ui.ctx()
                        .accesskit_node_builder(label.id, |n| n.set_value(row.field.label));
                    let mut dragging = false;
                    let speed = match row.field.unit {
                        "m" => 0.1,
                        "度" => 1.,
                        _ => 0.01,
                    };
                    if number(
                        ui,
                        &mut value,
                        row,
                        row.mixed,
                        speed,
                        (label.id, self, cell),
                        &mut dragging,
                    ) && !ui.input(|i| i.key_pressed(Key::Escape))
                    {
                        self.change_field(row, row.ops(Value::Number(value)), dragging);
                    }
                    for (name, action) in &REG.actions {
                        if *name == "motion" {
                            action(self, ui, row);
                        }
                    }
                });
            }
        });
    }
    fn change_field(&mut self, row: &Row, ops: Vec<Op>, dragging: bool) {
        if nodes::correct(self, &ops, dragging) {
            return;
        }
        let change = if matches!(
            row.field.name,
            "rotation"
                | "rotation.x"
                | "rotation.y"
                | "rotation.z"
                | "scale.x"
                | "scale.y"
                | "scale.z"
        ) {
            scene::pivot::numeric(self, &row.ids, &ops)
        } else {
            None
        };
        let Some(ops) = (if let Some(change) = change {
            motion::transform(self, change)
        } else {
            motion::record(self, row, ops)
        }) else {
            return;
        };
        if dragging {
            self.preview_ops(ops)
        } else {
            self.apply_ops(ops)
        }
    }
    pub(super) fn show_row(&mut self, ui: &mut Ui, row: &Row, reg: &Registry) {
        ui.push_id((&row.ids, row.field.name), |ui| {
            widgets::setting(ui, row.field.label, |ui, title| {
                let axis = matches!(row.field.kind, Kind::Object | Kind::Light | Kind::Camera)
                    && scene::axis(row.field.name).is_some();
                if row.field.wire && matches!(row.value, Value::Number(_) | Value::Color(_)) {
                    title.context_menu(|ui| nodes::drive(self, ui, row));
                }
                let label = title.id;
                let mut value = self
                    .editor
                    .project()
                    .light_color(&row.ids[0].at(row.field.name), row.value.clone());
                let first = value.clone();
                let mut part = None;
                let mut dragging = false;
                let changed = match &mut value {
                    Value::Number(x)
                        if row.field.name == "panel_value"
                            && row.ids.len() == 1
                            && self
                                .displayed()
                                .layer(row.ids[0])
                                .is_ok_and(|l| l.values.contains_key("panel_max")) =>
                    {
                        let limit = self
                            .rows_for(row.ids.clone())
                            .into_iter()
                            .find(|r| r.field.name == "panel_max")
                            .and_then(|r| r.value.number().ok())
                            .unwrap_or(100.)
                            .max(1.);
                        ui.spacing_mut().slider_width =
                            (ui.available_width() - 80.).clamp(36., 100.);
                        let mut shown = x.clamp(0., limit);
                        let rail = ui
                            .add(Slider::new(&mut shown, 0.0..=limit).show_value(false))
                            .labelled_by(label);
                        if rail.changed() {
                            *x = shown;
                        }
                        let edited =
                            number(ui, x, row, false, 1., (label, self, 60.), &mut dragging);
                        dragging |= rail.dragged();
                        rail.changed() || edited
                    }
                    Value::Number(x)
                        if row.field.kind == Kind::EffectUse
                            && (row.field.name == "spread"
                                || render::effects::ADJUST_FIELDS.contains(&row.field.name))
                            && row.field.range.is_some() =>
                    {
                        let edited =
                            number(ui, x, row, row.mixed, 1., (label, self, 60.), &mut dragging);
                        let (low, high) = row.field.range.unwrap();
                        ui.spacing_mut().slider_width =
                            (ui.available_size_before_wrap().x - 34.).clamp(36., 110.);
                        let mut shown = *x;
                        let rail = ui
                            .add(Slider::new(&mut shown, low..=high).show_value(false))
                            .labelled_by(label);
                        if rail.changed() {
                            *x = shown;
                        }
                        dragging |= rail.dragged();
                        rail.changed() || edited
                    }
                    Value::Number(x) => {
                        let speed = match (row.field.kind, row.field.name) {
                            _ if self.state.motion.open && row.field.unit == "m" => 0.1,
                            (Kind::Layer, "spark_life" | "spark_drag") => 0.01,
                            (Kind::Sky, "fog") => 0.001,
                            (Kind::EffectUse, "strength" | "paintX" | "paintU" | "paintV") => 0.01,
                            (Kind::Material | Kind::Binding | Kind::Sky | Kind::Light, _) => 0.01,
                            _ => 1.,
                        };
                        number(
                            ui,
                            x,
                            row,
                            row.mixed,
                            speed,
                            (label, self, 70.),
                            &mut dragging,
                        )
                    }
                    Value::Int(x) => {
                        number(ui, x, row, row.mixed, 1., (label, self, 70.), &mut dragging)
                    }
                    Value::Ref(id) if matches!(row.field.name, "panel_fill" | "panel_border") => {
                        panels::drawing(self.displayed(), ui, row.ids[0], id, label)
                    }
                    Value::Ref(id) if row.field.name == "image" => motion::image(self, ui, id),
                    Value::Bool(x) => ui
                        .add(Checkbox::without_text(x).indeterminate(row.mixed))
                        .labelled_by(label)
                        .changed(),
                    Value::Text(s) => draft(
                        ui,
                        s,
                        |ui, s| {
                            ui.add(TextEdit::singleline(s).hint_text(if row.mixed {
                                "—"
                            } else {
                                ""
                            }))
                            .labelled_by(label)
                        },
                        row.mixed,
                    ),
                    Value::Choice(s) => {
                        let mut chosen = false;
                        if let theo_core::fields::Type::Choice(options) = row.field.ty {
                            ComboBox::from_id_salt("choice")
                                .selected_text(if row.mixed { "—" } else { s.as_str() })
                                .show_ui(ui, |ui| {
                                    for &o in options {
                                        if ui.choice(!row.mixed && s == o, o).clicked() {
                                            *s = o.into();
                                            chosen = true;
                                        }
                                    }
                                })
                                .response
                                .labelled_by(label);
                        }
                        chosen
                    }
                    Value::Color(c) => {
                        let mut rgba = c.map(|x| x as f32);
                        let before = rgba;
                        let response = crate::ui::widgets::swatch(ui, row.field.label, &mut rgba)
                            .labelled_by(label);
                        if row.mixed {
                            ui.weak("混在");
                        }
                        if response.changed() {
                            dragging = false;
                            // 見えない色を選び直した時は、選んだ色がすぐ見えるようにする。
                            if rgba[3] == 0. && before[3] == 0. {
                                rgba[3] = 1.;
                            }
                            for i in 0..4 {
                                if rgba[i] != before[i] {
                                    c[i] = f64::from(rgba[i]);
                                }
                            }
                        }
                        response.changed()
                    }
                    _ => {
                        let labels = ["X", "Y", "Z", ""];
                        for (i, x) in parts(&mut value).iter_mut().enumerate() {
                            // 狭い設定欄では、文字と数値を離さず次の段へ送る。
                            if i > 0 && ui.available_size_before_wrap().x < 92. {
                                ui.end_row();
                            }
                            let axis = ui.label(labels[i]).id;
                            if ui
                                .push_id(i, |ui| {
                                    number(
                                        ui,
                                        x,
                                        row,
                                        row.different[i],
                                        0.01,
                                        (axis, self, 70.),
                                        &mut dragging,
                                    )
                                })
                                .inner
                            {
                                part = Some(i);
                            }
                        }
                        part.is_some()
                    }
                };
                if changed && !ui.input(|i| i.key_pressed(Key::Escape)) {
                    let ops = if let (Value::Color(before), Value::Color(after)) = (&first, &value)
                    {
                        let p = self.editor.project();
                        row.ids
                            .iter()
                            .zip(&row.values)
                            .filter_map(|(id, old)| {
                                let a = id.at(row.field.name);
                                let Value::Color(mut color) = p.light_color(&a, old.clone()) else {
                                    return None;
                                };
                                for i in 0..4 {
                                    if before[i] != after[i] {
                                        color[i] = after[i];
                                    }
                                }
                                let color = p.kept_color(&a, Value::Color(color));
                                Some(Op::Set(a, color))
                            })
                            .collect()
                    } else if let Some(i) = part {
                        row.component_ops(i, parts(&mut value)[i])
                    } else {
                        row.ops(value)
                    };
                    self.change_field(row, ops, dragging);
                }
                if !axis
                    && row.source != "置いた値"
                    && !(self.state.motion.open && row.source == "キー")
                {
                    let source = if row.field.kind == Kind::Object && row.field.name == "position.y"
                    {
                        match row.source {
                            "計算＋手直し" => "動きに手直しあり",
                            "計算" => "動きに合わせる",
                            "キー＋手直し" => "キーの動きを手直し",
                            other => other,
                        }
                    } else {
                        row.source
                    };
                    ui.label(source);
                }
                for (name, action) in &reg.actions {
                    if *name != "nodes.drive" {
                        action(self, ui, row)
                    }
                }
            });
            nodes::height(self, ui, row);
        });
    }
}
fn parts(v: &mut Value) -> &mut [f64] {
    match v {
        Value::Vec2(a) => a,
        Value::Vec3(a) => a,
        Value::Color(a) => a,
        _ => &mut [],
    }
}
impl Row {
    fn ops(&self, value: Value) -> Vec<Op> {
        self.ids
            .iter()
            .map(|id| Op::Set(id.at(self.field.name), value.clone()))
            .collect()
    }
    pub(super) fn component_ops(&self, i: usize, x: f64) -> Vec<Op> {
        self.ids
            .iter()
            .zip(&self.values)
            .map(|(id, v)| {
                let mut v = v.clone();
                parts(&mut v)[i] = x;
                Op::Set(id.at(self.field.name), v)
            })
            .collect()
    }
}
fn number<T: emath::Numeric + Send + Sync + Default>(
    ui: &mut Ui,
    x: &mut T,
    row: &Row,
    mixed: bool,
    speed: f64,
    (label, doc, width): (Id, &mut Doc, f32),
    dragging: &mut bool,
) -> bool {
    let opacity = row.field.kind == Kind::Layer && row.field.name == "opacity";
    let ratio = row.field.kind == Kind::Material && row.field.unit == "比率";
    let strength = row.field.kind == Kind::EffectUse && row.field.name == "strength";
    let original = x.to_f64();
    let compact = width < 46. && scene::axis(row.field.name).is_some();
    let mut drag = DragValue::new(x)
        .speed(speed)
        .suffix(if opacity || ratio || strength {
            "%"
        } else if compact {
            ""
        } else if row.field.name == "fog" {
            " /m"
        } else {
            row.field.unit
        })
        .update_while_editing(true);
    if strength {
        drag = drag
            .range(0.0..=1.)
            .custom_formatter(|v, _| format!("{:.0}", v * 100.));
    } else if ratio {
        drag = drag.custom_formatter(|v, _| format!("{:.0}", v * 100.));
    } else if row.field.name == "fog" {
        drag = drag.custom_formatter(|v, _| format!("{v:.3}"));
    } else if opacity {
        drag = drag.custom_formatter(|v, _| format!("{:.0}", v * 100. / 255.));
    }
    if let Some((a, b)) = row
        .field
        .range
        .or_else(|| matches!(row.field.ty, theo_core::fields::Type::Color).then_some((0., 1.)))
    {
        drag = drag.range(a..=b)
    }
    if mixed
        && !ui.data(|d| {
            d.get_temp::<bool>(ui.unique_id().with("active"))
                .unwrap_or(false)
        })
    {
        drag = drag.custom_formatter(|_, _| "—".into())
    }
    // 先頭と同じ値を明示的に入力した場合も、残りの選択に反映する。
    let parsed = std::cell::Cell::new(false);
    if mixed || opacity || ratio || strength {
        drag = drag.custom_parser(|s| {
            let n = s
                .trim()
                .trim_end_matches('%')
                .trim()
                .replace('−', "-")
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())?;
            parsed.set(mixed);
            Some(if ratio {
                if !mixed && n == (original * 100.).round() {
                    original
                } else {
                    n / 100.
                }
            } else if strength {
                n / 100.
            } else if !opacity {
                n
            } else if !mixed && n == (original * 100. / 255.).round() {
                original
            } else {
                n * 255. / 100.
            })
        });
    }
    let mut response = if matches!(row.field.kind, Kind::Object | Kind::Light | Kind::Camera)
        && scene::axis(row.field.name).is_some()
    {
        ui.add_sized([width, 24.], widgets::number(row.field.label, drag))
    } else {
        ui.add(widgets::number(row.field.label, drag))
    };
    if parsed.get() {
        response.mark_changed()
    }
    commands::focus_field(&response);
    let r = response.labelled_by(label);
    let r = if compact {
        r.on_hover_text(format!("{original} {}", row.field.unit))
    } else {
        r
    };
    if row.field.wire && matches!(row.value, Value::Number(_) | Value::Color(_)) {
        r.context_menu(|ui| nodes::drive(doc, ui, row));
    }
    *dragging |= r.dragged() || r.has_focus();
    if r.has_focus() && r.changed() {
        doc.state.typing_number = Some(r.id);
    }
    let active = r.dragged() || r.has_focus();
    ui.data_mut(|d| {
        d.insert_temp(ui.unique_id().with("active"), active);
    });
    r.changed()
}
// 確定まで入力欄だけに保持する。Esc 後はボタンを放すまで同じドラッグを無視する。
pub(super) fn draft<T: Clone + Send + Sync + 'static + Default>(
    ui: &mut Ui,
    x: &mut T,
    draw: impl FnOnce(&mut Ui, &mut T) -> Response,
    empty: bool,
) -> bool {
    let id = ui.unique_id().with("draft");
    let (mut v, mut dirty, mut cancelled) = ui
        .data_mut(|d| d.remove_temp::<(T, bool, bool)>(id))
        .unwrap_or_else(|| (if empty { T::default() } else { x.clone() }, false, false));
    if cancelled {
        v = x.clone()
    }
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        v = x.clone();
    }
    let r = draw(ui, &mut v);
    commands::focus_field(&r);
    dirty |= r.changed();
    cancelled |= ui.input(|i| i.key_pressed(Key::Escape));
    let active = r.dragged() || r.has_focus();
    ui.data_mut(|d| {
        d.insert_temp(ui.unique_id().with("active"), active);
        if active {
            d.insert_temp(id, (v.clone(), dirty, cancelled));
        }
    });
    if !active && dirty && !cancelled {
        *x = v;
        true
    } else {
        false
    }
}

pub struct Sample {
    pub name: &'static str,
    pub build: fn(&str) -> Result<Project, String>,
}
impl Studio {
    pub(super) fn copy_sample(&mut self, s: &Sample) -> Result<(), String> {
        fs::create_dir_all(&self.projects).map_err(|e| e.to_string())?;
        let mut name = s.name.to_owned();
        let mut n = 1;
        while self
            .projects
            .join(creation::folder_name(&name))
            .try_exists()
            .map_err(|e| e.to_string())?
        {
            n += 1;
            name = format!("{} {n}", s.name);
        }
        let p = (s.build)(&name)?;
        let mut d = Doc::new(self.projects.join(creation::folder_name(&name)), p, false);
        d.fit();
        d.write(Mode::Create);
        self.creating = Some(d);
        Ok(())
    }
    pub(super) fn samples(&mut self, ui: &mut Ui, reg: &Registry) {
        if reg.samples.is_empty() {
            return;
        }
        let button = dark_button(ui, "見本");
        Popup::menu(&button).show(|ui| {
            ui.visuals_mut().override_text_color = None;
            for s in &reg.samples {
                if ui.button(s.name).clicked() {
                    ui.close();
                    if let Err(e) = self.copy_sample(s) {
                        self.error = format!("見本を開けません。{e}");
                    }
                }
            }
        });
    }
}
impl Doc {
    pub(super) fn switch_screen(&mut self, ui: &mut Ui, reg: &Registry) {
        if reg.screens.len() < 2 {
            return;
        }
        for &(id, _, name) in reg.screens.iter().rev() {
            if matches!(id, "scene" | "past")
                || (id == "canvas" && matches!(self.screen_id(), "canvas" | "scene"))
            {
                continue;
            }
            let name = if id == "canvas" && self.screen_id() == "past" {
                "比較を閉じる"
            } else if id == "canvas" {
                "作品に戻る"
            } else {
                name
            };
            let active = self.screen_id() == id;
            let screen = if active {
                ui.choice(true, name)
            } else {
                dark_button(ui, name)
            };
            #[cfg(feature = "replay")]
            replay::mark(id, &screen);
            if !active && screen.clicked() {
                self.visit(id);
            }
        }
    }
}
// 仮の値は描画と評価だけが読む。保存・履歴は常に本体の Editor を使う。
struct Preview {
    project: Project,
    ops: Vec<Op>,
}
impl Doc {
    pub fn displayed(&self) -> &Project {
        if let Some(p) = &self.state.calculations.trial {
            return p;
        }
        if let Some(p) = self.letter_preview() {
            return p;
        }
        self.state.preview.as_ref().map_or_else(
            || super::motion::pose(self).unwrap_or_else(|| self.editor.project()),
            |p| &p.project,
        )
    }
    pub fn preview_ops(&mut self, ops: Vec<Op>) {
        let mut trial = Editor::new(self.editor.project().clone());
        match trial.manual(ops.clone()) {
            Ok(()) => {
                self.state.preview = Some(Preview {
                    project: trial.project().clone(),
                    ops,
                });
                self.refresh = true;
            }
            Err(e) => {
                self.cancel_preview();
                self.error = e.into();
            }
        }
    }
    pub fn cancel_preview(&mut self) {
        self.state.typing_number = None;
        if self.state.preview.take().is_some() {
            self.refresh = true;
        }
    }
    pub fn commit_preview(&mut self) {
        self.state.typing_number = None;
        if let Some(p) = self.state.preview.take() {
            self.refresh = true;
            self.apply_ops(p.ops);
        }
    }
    pub(super) fn previewing_range(&self) -> bool {
        self.state.preview.as_ref().is_some_and(|p| {
            matches!(p.ops.as_slice(),
            [Op::Set(addr, _)] if addr.1 == "exportRange")
        })
    }
    pub fn previewing(&self) -> bool {
        self.state.preview.is_some()
    }
    pub(super) fn finish_field_change(&mut self) {
        if self.state.scene.audition.is_some() {
            return;
        }
        if self.warping() {
            self.decide_warp();
        } else {
            self.commit_preview();
        }
        self.cancel_mark();
        scene::end_drag(self);
    }
    pub(super) fn finish_field_drag(&mut self, ctx: &Context) {
        if self.state.scene.audition.is_some() {
            if ctx.input(|i| !i.focused || i.key_pressed(Key::Escape))
                || self.screen_id() != "scene"
            {
                self.state.scene.audition = None;
                self.cancel_preview();
            }
            return;
        }
        if self.state.drawing.gradient_drag.is_some() || self.state.sparks.drag.is_some() {
            // 面の判定を含めてキャンバス側で一度だけ確定する。
            return;
        }
        if self.previewing() && self.state.owner.is_none() && !self.warping() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.cancel_preview();
                ctx.stop_dragging();
            } else if ctx.input(|i| !i.focused) {
                self.finish_field_change();
                ctx.stop_dragging();
            } else if ctx.input(|i| !i.pointer.primary_down())
                && !self.state.typing_number.is_some_and(|id| {
                    ctx.memory(|m| m.has_focus(id)) && ctx.read_response(id).is_some()
                })
            {
                self.commit_preview()
            }
        }
    }
}
