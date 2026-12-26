use super::*;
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
    pub panes: Vec<Pane>,
    pub screens: Vec<(&'static str, Draw)>,
    pub tools: Vec<Tool>,
    pub commands: Vec<Command>,
    pub marks: Vec<Mark>,
    pub actions: Vec<(&'static str, Action)>,
}
#[cfg_attr(not(test), allow(dead_code))]
impl Registry {
    pub fn pane(&mut self, tab: Tab, name: &'static str, draw: Draw) {
        assert!(!self.panes.iter().any(|p| p.tab == tab));
        self.panes.push(Pane { tab, name, draw })
    }
    pub fn screen(&mut self, id: &'static str, draw: Draw) {
        assert!(!self.screens.iter().any(|p| p.0 == id));
        self.screens.push((id, draw))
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
    pub fn validate(&self) {
        let mut keys: Vec<(Option<&'static str>, KeyboardShortcut)> = vec![];
        let mut bind = |scope: Option<&'static str>, mut k: KeyboardShortcut| {
            if !cfg!(target_os = "macos") && k.modifiers.ctrl {
                k.modifiers.ctrl = false;
                k.modifiers.command = true
            }
            assert!(
                !keys
                    .iter()
                    .any(|(s, x)| *x == k && (s.is_none() || scope.is_none() || *s == scope)),
                "キーが重複しています {k:?}"
            );
            keys.push((scope, k))
        };
        for k in [Key::K, Key::S, Key::Z, Key::Y] {
            bind(None, KeyboardShortcut::new(Modifiers::COMMAND, k))
        }
        for k in [
            Key::Space,
            Key::Tab,
            Key::Escape,
            Key::OpenBracket,
            Key::CloseBracket,
        ]
        .into_iter()
        .chain(self.tools.iter().map(|t| t.key))
        {
            bind(None, KeyboardShortcut::new(Modifiers::NONE, k))
        }
        for c in &self.commands {
            if let Some(k) = c.key {
                bind(c.screen, k)
            }
        }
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
    r.validate();
    r
});
#[derive(Default)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct View {
    pub screen: Option<&'static str>,
    pub tool: Option<&'static str>,
    pub(super) selection: Vec<Item>,
    pub groups: Vec<Item>,
    pub playing: bool,
    pub owner: Option<(MarkInput, Rect)>,
    cache: theo_core::Cache,
}
impl Doc {
    pub fn screen_id(&self) -> &'static str {
        self.state.screen.unwrap_or("canvas")
    }
    pub fn activate(&mut self, t: &Tool) {
        self.state.tool = Some(t.id);
        (t.activate)(self)
    }
    pub fn registered_key(&mut self, ctx: &Context) -> bool {
        for c in &REG.commands {
            if c.screen.is_none_or(|s| s == self.screen_id())
                && let Some(k) = c.key
                && ctx.input_mut(|i| i.consume_shortcut(&k))
            {
                (c.run)(self);
                return true;
            }
        }
        if let Some(t) = REG.tools.iter().find(|t| {
            ctx.input(|i| !i.modifiers.command && !i.modifiers.ctrl && i.key_pressed(t.key))
        }) {
            self.activate(t);
            return true;
        }
        false
    }
    pub fn select(&mut self, ids: impl IntoIterator<Item = Item>) {
        let mut seen = std::collections::BTreeSet::new();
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
            vec![Item(Kind::Layer, self.editor.project().workspace.selected)]
        } else {
            self.state.selection.clone()
        }
    }
    pub fn cancel_mark(&mut self) {
        if let Some((input, image)) = self.state.owner.take() {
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
        for m in marks {
            (m.paint)(self, painter, image)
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
    pub mixed: bool,
    pub source: &'static str,
}
fn source(s: &Source) -> &'static str {
    match s {
        Source::Placed => "置いた値",
        Source::Shared(_) => "共有",
        Source::Keys(_) => "キー",
        Source::Wire(..) | Source::Node(_) => "計算",
        Source::Correction(_) => "手で補正",
    }
}
impl Doc {
    pub fn rows(&mut self) -> Vec<Row> {
        let ids = self.selection();
        let Some(&first) = ids.first() else {
            return vec![];
        };
        let p = self.editor.project();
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
            .filter_map(|field| {
                let mut values = ids.iter().map(|id| frame.values.get(&id.at(field.name)));
                let v = values.next()??;
                let mut mixed = false;
                let mut stage = source(&v.source);
                for other in values {
                    let other = other?;
                    mixed |= v.value != other.value;
                    if stage != source(&other.source) {
                        stage = "複数の段"
                    }
                }
                Some(Row {
                    field,
                    ids: ids.clone(),
                    value: v.value.clone(),
                    mixed,
                    source: stage,
                })
            })
            .collect()
    }
    pub fn set_row(&mut self, row: &Row, value: Value) {
        let ops = row
            .ids
            .iter()
            .map(|id| Op::Set(id.at(row.field.name), value.clone()))
            .collect();
        let rev = self.editor.project().revision;
        match self.editor.manual(ops) {
            Err(e) => self.error = e.into(),
            Ok(()) if self.editor.project().revision != rev => self.changed(),
            _ => {}
        }
    }
    pub fn field_rows(&mut self, ui: &mut Ui) {
        if self.state.selection.is_empty() && REG.actions.is_empty() {
            return;
        }
        for row in self.rows() {
            ui.push_id(row.field.name, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(row.field.label);
                    if row.mixed {
                        ui.label("値が異なります");
                    }
                    let mut value = row.value.clone();
                    let changed = match &mut value {
                        Value::Number(x) => {
                            let mut drag = DragValue::new(x).suffix(row.field.unit);
                            if let Some((a, b)) = row.field.range {
                                drag = drag.range(a..=b)
                            }
                            ui.add(drag).changed()
                        }
                        Value::Int(x) => ui.add(DragValue::new(x).suffix(row.field.unit)).changed(),
                        Value::Bool(x) => ui
                            .add(Checkbox::without_text(x).indeterminate(row.mixed))
                            .changed(),
                        Value::Text(s) => ui.text_edit_singleline(s).changed(),
                        Value::Choice(s) => {
                            if let theo_core::fields::Type::Choice(options) = row.field.ty {
                                ComboBox::from_id_salt("choice")
                                    .selected_text(s.as_str())
                                    .show_ui(ui, |ui| {
                                        for &o in options {
                                            ui.selectable_value(s, o.to_string(), o);
                                        }
                                    });
                            }
                            value != row.value
                        }
                        Value::Vec2(x) => components(ui, x),
                        Value::Vec3(x) => components(ui, x),
                        Value::Color(x) => components(ui, x),
                        _ => false,
                    };
                    if changed {
                        self.set_row(&row, value)
                    }
                    ui.weak(row.source);
                    for (_, action) in &REG.actions {
                        action(self, ui, &row)
                    }
                })
            });
        }
    }
}
fn components(ui: &mut Ui, x: &mut [f64]) -> bool {
    let mut changed = false;
    for n in x {
        changed |= ui.add(DragValue::new(n).speed(0.01)).changed()
    }
    changed
}
