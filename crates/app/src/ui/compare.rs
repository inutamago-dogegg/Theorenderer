use super::*;
use crate::ui::widgets::Choices as _;
use std::collections::{BTreeMap, BTreeSet};
use theo_core::{Addr, Grant, Id as Object, Item, Kind, Op, Origin, Value, fields};
mod ask;
pub(super) mod past;
mod pictures;
pub(super) use ask::{ask_frame, consult};
mod view;
type Picks = BTreeMap<Object, BTreeSet<u64>>;

const PIN: &str = "先頭に固定";

fn pin_mark() -> eframe::egui::Atom<'static> {
    eframe::egui::Atom::paint([14., 16.], |ui, args| {
        let c = args.rect.center();
        let pen = Stroke::new(1.6, args.fallback_text_color);
        let at = |x, y| c + vec2(x, y);
        ui.painter().add(Shape::line(
            vec![
                at(-4., -6.),
                at(4., -6.),
                at(3., -4.),
                at(3., -1.),
                at(5., 2.),
                at(-5., 2.),
                at(-3., -1.),
                at(-3., -4.),
                at(-4., -6.),
            ],
            pen,
        ));
        ui.painter().line_segment([at(0., 2.), at(0., 7.)], pen);
    })
}

#[derive(Default)]
pub(super) struct State {
    pub(in crate::ui) ask: ask::Ask,
    pub(super) view: view::View,
    play: bool,
    drag: Option<(Object, u64, Project, Op)>,
    previews: u64,
    rows: Option<(Object, u64, Vec<theo_assist::Difference>)>,
    operations: BTreeSet<u64>,
    overlay: Option<(Object, u64, Project)>,
    active: Option<Object>,
    menu_requested: bool,
    picks: Picks,
    pictures: pictures::Pictures,
    focus: Option<Addr>,
    hovered: Option<Addr>,
}
impl State {
    pub(super) fn leave_stage(&mut self) {
        self.active = None;
        self.drag = None;
        self.overlay = None;
        self.rows = None;
        self.operations.clear();
        self.focus = None;
        self.hovered = None;
    }
}
pub(super) fn register(r: &mut Registry) {
    r.screen("compare", "案を比べる", show);
    r.command(registry::Command {
        id: "compare.new",
        name: "別の案を作る",
        screen: Some("compare"),
        key: None,
        run: |d| {
            let p = d.editor.project().clone();
            let mut state = std::mem::take(&mut d.state.compare);
            state.create_variant(d, &p);
            d.state.compare = state;
        },
    });
    r.command(registry::Command {
        id: "compare.overlay",
        name: "重ねて切り替え",
        screen: Some("compare"),
        key: None,
        run: |d| d.state.compare.overlay(),
    });
    r.command(registry::Command {
        id: "compare.pair",
        name: "左右に並べる",
        screen: Some("compare"),
        key: None,
        run: |d| d.state.compare.pictures.side_by_side(),
    });
    r.command(registry::Command {
        id: "compare.wipe",
        name: "境目を動かす",
        screen: Some("compare"),
        key: None,
        run: |d| d.state.compare.pictures.boundary(),
    });
    r.command(registry::Command {
        id: "compare.ask",
        name: "AIに頼む",
        screen: Some("compare"),
        key: None,
        run: |d| d.state.compare.ask.open = true,
    });
    r.command(registry::Command {
        id: "compare.menu",
        name: "案の名前・印・写し・削除",
        screen: Some("compare"),
        key: None,
        run: |d| d.state.compare.menu_requested = true,
    });
    r.command(registry::Command {
        id: "compare.discard",
        name: "案を捨てる",
        screen: Some("compare"),
        key: Some(KeyboardShortcut::new(Modifiers::NONE, Key::Delete)),
        run: discard,
    });
    r.screen("past", "前の形", past::show);
}
pub(super) fn name(p: &Project, id: Object) -> String {
    let owner = || {
        let item = p.item(id).ok()?;
        item.link("object").or_else(|| item.link("layer"))
    };
    match p.read_value(&id.at("name")) {
        Ok(Value::Text(t)) if !t.trim().is_empty() => t,
        // 名前のない材質と効果は、付いている物の名前で呼ぶ。
        _ if matches!(id.0, Kind::Binding | Kind::EffectUse)
            && let Some(owner) = owner() =>
        {
            let part = if id.0 == Kind::Binding {
                "材質"
            } else {
                "効果"
            };
            format!("{}の{part}", name(p, owner))
        }
        _ => format!(
            "{} {}",
            match id.0 {
                Kind::Variant => "案",
                Kind::Stage => "キャンバス",
                Kind::Light => "光",
                Kind::Camera => "カメラ",
                Kind::Sky => "空",
                Kind::Object => "物体",
                Kind::Material | Kind::Binding => "材質",
                _ => "項目",
            },
            id.1
        ),
    }
}
fn discard(d: &mut Doc) {
    if let Some(id) = d.state.compare.current(d.editor.project())
        && !d.state.compare.dragging()
    {
        d.apply_ops(vec![Op::Remove(id)]);
    }
}
pub(super) fn pinned(p: &Project, id: Object) -> bool {
    p.read_value(&id.at("pinned")) == Ok(Value::Bool(true))
}
fn show(d: &mut Doc, ui: &mut Ui) {
    let mut s = std::mem::take(&mut d.state.compare);
    Frame::new().inner_margin(10).show(ui, |ui| s.draw(d, ui));
    d.state.compare = s;
}
const COPY: &str = "写しを作る";
pub(super) fn choices(d: &Doc, out: &mut commands::Choices) {
    if matches!(d.screen_id(), "canvas" | "scene" | "compare" | "references") {
        ask::choices_for(d, out);
    }
    if d.screen_id() != "compare" {
        return;
    }
    let Some(id) = d.state.compare.current(d.editor.project()) else {
        return;
    };
    let p = d.editor.project();
    if p.variant(id).is_err() {
        return;
    }
    let state = &d.state.compare;
    if state.drag.is_none()
        && state
            .rows
            .as_ref()
            .is_some_and(|(key, rev, _)| *key == id && *rev == d.revision + state.previews)
        && (!state.picks.is_empty() || !state.operations.is_empty())
    {
        let (label, picks) = state.adoption(id);
        out.selected(label, "案 採る 現在の作品", move |d| {
            let mut state = std::mem::take(&mut d.state.compare);
            state.accept_changes(d, picks);
            d.state.compare = state;
        });
    }
    let pin = pinned(p, id);
    out.selected(
        if pin { "印を外す" } else { PIN },
        "案の印 先頭に固定 ピン pin",
        move |d| d.apply_ops(vec![Op::Set(id.at("pinned"), Value::Bool(!pin))]),
    );
    out.selected(COPY, "案 複製 copy", move |d| {
        let p = d.editor.project().clone();
        let mut state = std::mem::take(&mut d.state.compare);
        state.copy_variant(d, &p, id);
        d.state.compare = state;
    });
    out.edit(
        "案の名前",
        "案の名前を変更 rename",
        move |d, ui, focus| {
            let mut title = match d.editor.project().read_value(&id.at("name")) {
                Ok(Value::Text(t)) => t,
                _ => String::new(),
            };
            ui.label("案の名前");
            let r = ui.text_edit_singleline(&mut title);
            if focus {
                creation::select(&r, title.chars().count())
            }
            if r.changed() {
                d.apply_ops(vec![Op::Set(id.at("name"), Value::Text(title))]);
            }
        },
    );
}
impl State {
    fn copy_variant(&mut self, d: &mut Doc, p: &Project, id: Object) {
        let Ok(variant) = p.variant(id) else { return };
        let copy = p.next_id(Kind::Variant);
        let meta = Item::new(copy, Some(p.selected_stage()))
            .with("name", Value::Text(format!("{}の写し", name(p, id))));
        let ops = variant.batch.ops.iter().map(|(_, op)| op.clone()).collect();
        match d
            .editor
            .propose(meta, p.batch(Origin::Screen, ops), &Grant::manual())
        {
            Ok(()) => {
                self.active = Some(copy);
                self.focus = None;
                d.changed();
            }
            Err(e) => d.error = e.into(),
        }
    }

    pub(super) fn current(&self, p: &Project) -> Option<Object> {
        self.active.filter(|&id| {
            p.item(id)
                .is_ok_and(|v| v.stage == Some(p.selected_stage()))
        })
    }
    pub(super) fn has_variant(&self) -> bool {
        self.active.is_some()
    }
    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some() || self.pictures.drag.is_some()
    }
    pub(super) fn open_variant(&mut self, id: Object) {
        self.active = Some(id);
        self.focus = None;
        self.pictures.side_by_side();
    }
    /// 動きを足した案は、動いている所から見比べる。
    fn play_changes(&mut self, d: &mut Doc) {
        if !std::mem::take(&mut self.play) {
            return;
        }
        let start = self
            .rows
            .iter()
            .flat_map(|(_, _, rows)| rows)
            .filter_map(|row| Some(point(row.after.as_ref())?.time.seconds()))
            .min_by(f64::total_cmp);
        if let Some(start) = start {
            motion::seek(d, start);
            d.state.playing = true;
        }
    }
    pub(super) fn fit(&mut self) {
        self.pictures.zoom = 1.;
        self.pictures.pan = Vec2::ZERO;
    }
    pub(super) fn zoom(&self) -> f32 {
        if self.pictures.zoom == 0. {
            1.
        } else {
            self.pictures.zoom
        }
    }
    fn create_variant(&mut self, d: &mut Doc, p: &Project) {
        let id = p.next_id(Kind::Variant);
        let meta = Item::new(id, Some(p.selected_stage()));
        match d
            .editor
            .propose(meta, p.batch(Origin::Screen, vec![]), &Grant::manual())
        {
            Ok(()) => {
                d.changed();
                self.active = Some(id);
                self.focus = None;
            }
            Err(e) => d.error = e.into(),
        }
    }
    fn overlay(&mut self) {
        self.pictures.side_by_side();
        self.pictures.flip = true;
        self.pictures.original_only = false;
    }
    pub(super) fn toolbar(&mut self, ui: &mut Ui) {
        if self.active.is_some() {
            self.pictures.review(self.view.reviewing());
            self.pictures.controls(ui, self.view.mode().small());
            if ui.choice(self.pictures.flip, "重ねて切り替え").clicked() {
                self.overlay();
            }
            if self.pictures.flip {
                ui.choose(&mut self.pictures.original_only, true, "現在の作品");
                ui.choose(&mut self.pictures.original_only, false, "案");
            }
        }
    }
    fn draw(&mut self, d: &mut Doc, ui: &mut Ui) {
        if let Some((id, start, _, _)) = &self.drag {
            if *start != d.revision
                || Some(*id) != self.active
                || ui.input(|i| !i.focused || i.key_pressed(Key::Escape))
            {
                self.drag = None;
                self.previews += 1;
                ui.ctx().stop_dragging();
            } else if !ui.input(|i| i.pointer.primary_down())
                && let Some((id, _, _, op)) = self.drag.take()
            {
                revise(d, id, op);
                self.previews += 1;
            }
        }
        let revision = d.revision + self.previews;
        let p = self
            .drag
            .as_ref()
            .map_or_else(|| d.editor.project().clone(), |(_, _, p, _)| p.clone());
        let stage = p.selected_stage();
        let mut ids = p
            .items(Kind::Variant)
            .filter(|x| x.stage == Some(stage))
            .map(|x| x.id)
            .collect::<Vec<_>>();
        ids.sort_by_key(|&id| !pinned(&p, id));
        self.picks.retain(|id, set| {
            ids.contains(id) && p.variant(*id).is_ok_and(|v| v.required(set).is_ok())
        });
        if self.active.is_none() {
            self.active = ids.first().copied()
        }
        ui.horizontal(|ui| {
            if ui.button("AIに頼む").clicked() {
                self.ask.open = true;
            }
            if self.active.is_some() && !d.state.motion.open {
                if ui
                    .button(if d.state.playing { "停止" } else { "再生" })
                    .clicked()
                {
                    motion::play(d);
                }
                let mut time = d.editor.project().workspace.time;
                if ui
                    .add(crate::ui::widgets::number(
                        "時刻",
                        DragValue::new(&mut time)
                            .range(0.0..=86400.)
                            .speed(0.01)
                            .fixed_decimals(2)
                            .suffix(" 秒"),
                    ))
                    .changed()
                {
                    motion::seek(d, time);
                }
            }
            ScrollArea::horizontal().id_salt("variants").show(ui, |ui| {
                ui.horizontal(|ui| {
                    for &id in &ids {
                        let title = name(&p, id);
                        let selected = self.active == Some(id);
                        let is_pinned = pinned(&p, id);
                        let tab = if is_pinned {
                            ui.choice(selected, (pin_mark(), title)).on_hover_text(PIN)
                        } else {
                            ui.choice(selected, title)
                        };
                        if selected {
                            ui.painter().rect_stroke(
                                tab.rect,
                                3,
                                Stroke::new(1.5, ui.visuals().text_color()),
                                StrokeKind::Inside,
                            );
                        }
                        let menu_id = Popup::default_response_id(&tab);
                        let rename = selected && std::mem::take(&mut self.menu_requested);
                        if rename {
                            tab.scroll_to_me(None);
                            Popup::open_id(ui.ctx(), menu_id);
                        }
                        let mut menu = Popup::context_menu(&tab);
                        if Popup::is_id_open(ui.ctx(), menu_id)
                            && Popup::position_of_id(ui.ctx(), menu_id).is_none()
                        {
                            menu = menu.at_position(tab.rect.left_bottom());
                        }
                        menu.show(|ui| {
                            let mut title = match p.read_value(&id.at("name")) {
                                Ok(Value::Text(t)) => t,
                                _ => String::new(),
                            };
                            let label = ui.label("案の名前");
                            let field = ui
                                .add(
                                    TextEdit::singleline(&mut title)
                                        .hint_text(format!("案 {}", id.1))
                                        .desired_width(136.)
                                        .id_salt(id),
                                )
                                .labelled_by(label.id);
                            if rename {
                                field.request_focus();
                            }
                            if field.changed() {
                                d.apply_ops(vec![Op::Set(id.at("name"), Value::Text(title))]);
                            }
                            let mut pin = is_pinned;
                            if ui.checkbox(&mut pin, (pin_mark(), PIN)).changed() {
                                d.apply_ops(vec![Op::Set(id.at("pinned"), Value::Bool(pin))]);
                            }
                            if ui.button(COPY).clicked() {
                                self.copy_variant(d, &p, id);
                                ui.close();
                            }
                            let discard = ui.add(Button::new("捨てる"));
                            #[cfg(feature = "replay")]
                            replay::mark("捨てる", &discard);
                            if discard.clicked() {
                                d.apply_ops(vec![Op::Remove(id)]);
                            }
                        });
                        if tab.clicked() {
                            self.active = Some(id);
                            self.focus = None;
                        }
                    }
                    let create = ui.button("＋").on_hover_text("別の案を作る");
                    ui.ctx()
                        .accesskit_node_builder(create.id, |n| n.set_label("別の案を作る"));
                    #[cfg(feature = "replay")]
                    replay::mark("別の案を作る", &create);
                    if create.clicked() {
                        self.create_variant(d, &p);
                    }
                })
            });
        });
        let show_original = |ui: &mut Ui| {
            if let Some(texture) = d.texture.filter(|_| !d.refresh) {
                let (w, h) = p.size();
                let size = vec2(w as f32, h as f32);
                let (area, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
                let scale = (area.width() / size.x).min(area.height() / size.y);
                ui.painter().rect_filled(area, 3., SURROUND);
                ui.painter().image(
                    texture,
                    Rect::from_center_size(area.center(), size * scale),
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
            }
        };
        let Some(id) = self.active else {
            show_original(ui);
            return;
        };
        let Some(v) = p.variant(id).ok().filter(|_| ids.contains(&id)) else {
            show_original(ui);
            return;
        };
        if self
            .overlay
            .as_ref()
            .is_none_or(|(i, r, _)| (*i, *r) != (id, revision))
        {
            self.overlay = v.overlay().ok().map(|right| (id, revision, right));
        }
        let Some((_, _, right)) = &self.overlay else {
            ui.label("案を表示できません。別の案を選んでください。");
            return;
        };
        let right = right.clone();
        let editable = v.history.is_empty() && v.batch.origin == Origin::Screen;
        if self
            .rows
            .as_ref()
            .is_none_or(|(i, r, _)| (*i, *r) != (id, revision))
        {
            self.rows = theo_assist::compare(&p, stage, None, Some(id))
                .ok()
                .map(|rows| (id, revision, rows));
            self.operations = self
                .rows
                .iter()
                .flat_map(|(_, _, rows)| rows.iter())
                .flat_map(|row| row.operations.iter().copied())
                .collect();
            if self.drag.is_none() {
                self.focus = self.focus.take().filter(|a| {
                    self.rows
                        .as_ref()
                        .is_some_and(|(_, _, rows)| rows.iter().any(|row| row.address == *a))
                });
            }
        }
        self.play_changes(d);
        let hovered = self.hovered.take();
        self.pictures.lines = self.rows.as_ref().map_or(0, |(_, _, rows)| {
            rows.chunk_by(|a, b| a.address.0 == b.address.0).count()
        });
        self.pictures.show(
            ui,
            (
                &p,
                d.texture.filter(|_| {
                    !d.refresh && p.workspace.time == d.editor.project().workspace.time
                }),
            ),
            &right,
            (
                pictures::Source::Item(id),
                revision,
                d.editor.project().workspace.time,
            ),
            ["現在の作品".into(), name(&p, id)],
            hovered.as_ref().or(self.focus.as_ref()),
            &mut self.view,
        );
        if self.view.mode().active() && !self.view.panels {
            return;
        }
        ui.add_space(6.);
        if editable {
            ui.horizontal_top(|ui| {
                let size = vec2(
                    (ui.available_width() * 0.38).min(344.),
                    ui.available_height(),
                );
                ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
                    ScrollArea::vertical()
                        .id_salt("edit")
                        .show(ui, |ui| self.edit(d, ui, id, &right, stage));
                });
                ui.separator();
                ui.vertical(|ui| self.changes(d, ui, &p, &right, id));
            });
        } else {
            self.changes(d, ui, &p, &right, id);
        }
    }
}
fn revise(d: &mut Doc, id: Object, op: Op) {
    let rev = d.editor.project().revision;
    match d.editor.revise_variant(id, op) {
        Ok(()) if rev != d.editor.project().revision => d.changed(),
        Ok(()) => {}
        Err(e) => d.error = e.into(),
    }
}
impl State {
    fn edit(&mut self, d: &mut Doc, ui: &mut Ui, id: Object, p: &Project, stage: Object) {
        let mut target = d.selection()[0];
        // 案を作った後に足した物は、案の側に名前がない。
        let missing = p.item(target).is_err() && p.layer(target).is_err();
        let title = name(if missing { d.editor.project() } else { p }, target);
        ui.horizontal_wrapped(|ui| {
            ui.strong("案の対象");
            ComboBox::from_id_salt("target")
                .selected_text(title)
                .show_ui(ui, |ui| {
                    for x in p.layers_in(stage).map(|l| l.uid()).chain(
                        [
                            Kind::Object,
                            Kind::Light,
                            Kind::Camera,
                            Kind::Sky,
                            Kind::Material,
                            Kind::Effect,
                        ]
                        .into_iter()
                        .flat_map(|k| p.items(k))
                        .filter(|x| x.stage.is_none() || x.stage == Some(stage))
                        .map(|x| x.id),
                    ) {
                        if ui.choose(&mut target, x, name(p, x)).clicked() {
                            d.select([x]);
                        }
                    }
                });
        });
        if missing {
            ui.label("この案にはない");
            return;
        }
        if p.fixed().contains(&target) || d.editor.project().fixed().contains(&target) {
            ui.label("固定中");
            return;
        }
        let dragging =
            !crate::ui::widgets::color_open(ui.ctx()) && ui.input(|i| i.pointer.primary_down());
        let mut apply = |op: Op| {
            if dragging {
                let mut trial = Editor::new(d.editor.project().clone());
                match trial.revise_variant(id, op.clone()) {
                    Ok(()) => {
                        self.drag = Some((id, d.revision, trial.project().clone(), op));
                        self.previews += 1;
                    }
                    Err(e) => d.error = e.into(),
                }
            } else {
                revise(d, id, op)
            }
        };
        let mut rows: Vec<_> = fields::fields_for(target.0).collect();
        rows.sort_by_key(|f| match f.name {
            "opacity" => 0,
            "visible" => 1,
            "color" => 2,
            _ => 3,
        });
        for f in rows {
            let a = target.at(f.name);
            if matches!(f.name, "fixed" | "name")
                || (target.0 == Kind::Layer
                    && f.name == "clip"
                    && p.layers_in(stage).next().is_some_and(|l| l.uid() == target))
            {
                continue;
            }
            let Ok(mut value) = p.read_value(&a) else {
                continue;
            };
            if target.0 == Kind::Layer
                && !matches!(f.name, "opacity" | "visible" | "blend" | "clip")
                && !p.layer(target).is_ok_and(|l| l.values.contains_key(f.name))
            {
                continue;
            }
            ui.push_id(&a, |ui| {
                if p.keys(&a).is_empty() {
                    value = p.light_color(&a, value);
                    if control(ui, f, &mut value, f.label)
                        && let value = p.kept_color(&a, value)
                        && p.read_value(&a).as_ref() != Ok(&value)
                    {
                        apply(Op::Set(a.clone(), value));
                    }
                } else {
                    for k in p.keys(&a) {
                        let mut key = k.clone();
                        key.value = p.light_color(&a, key.value);
                        if control(
                            ui,
                            f,
                            &mut key.value,
                            &format!("{}  {:.2} 秒", f.label, k.time.seconds()),
                        ) && let value = p.kept_color(&a, key.value.clone())
                            && value != k.value
                        {
                            key.value = value;
                            key.manual = true;
                            apply(Op::PutKey(key));
                        }
                    }
                }
            });
        }
    }
}
fn control(ui: &mut Ui, f: &fields::Field, v: &mut Value, title: &str) -> bool {
    ui.horizontal_wrapped(|ui| match v {
        Value::Bool(x) => ui.checkbox(x, title).changed(),
        Value::Number(x) if f.name == "opacity" && f.kind == Kind::Layer => {
            let mut percent = (*x * 100. / 255.).round();
            let label = ui.label(title);
            let slider = ui
                .add(Slider::new(&mut percent, 0.0..=100.).integer().suffix("%"))
                .labelled_by(label.id);
            #[cfg(feature = "replay")]
            replay::mark("案の濃さ", &slider);
            let changed = slider.changed();
            if changed {
                *x = (percent * 255. / 100.).round()
            }
            changed
        }
        Value::Number(x) => {
            let label = ui.label(title);
            let mut drag = DragValue::new(x).speed(0.05);
            if let Some((a, b)) = f.range {
                drag = drag.range(a..=b)
            }
            ui.add(crate::ui::widgets::number(title, drag))
                .labelled_by(label.id)
                .changed()
        }
        Value::Color(x) => {
            ui.label(title);
            let mut rgba = x.map(|n| n as f32);
            if crate::ui::widgets::swatch(ui, title, &mut rgba).changed() {
                *x = rgba.map(f64::from);
                true
            } else {
                false
            }
        }
        Value::Vec2(x) => axes(ui, title, x),
        Value::Vec3(x) => axes(ui, title, x),
        Value::Choice(x) if f.name == "blend" => {
            ui.label(title);
            let mut changed = false;
            for (key, text) in [
                ("Normal", "通常"),
                ("Add", "加算"),
                ("Multiply", "乗算"),
                ("Screen", "スクリーン"),
            ] {
                let selected = x == key;
                if ui.choice(selected, text).clicked() {
                    *x = key.into();
                    changed = true
                }
            }
            changed
        }
        _ => false,
    })
    .inner
}
fn axes(ui: &mut Ui, title: &str, x: &mut [f64]) -> bool {
    ui.label(title);
    let mut changed = false;
    for (n, axis) in x.iter_mut().zip(["X", "Y", "Z"]) {
        changed |= ui
            .add(crate::ui::widgets::number(
                format!("{title} {axis}"),
                DragValue::new(n).prefix(axis).speed(0.05),
            ))
            .changed();
    }
    changed
}
#[test]
fn describe_sky_color_like_the_reference_palette() {
    let sky = Object(Kind::Sky, 1).at("top");
    let color = serde_json::json!([
        0.10449956357479095,
        0.1781381368637085,
        0.28932276368141174,
        1.0
    ]);
    assert_eq!(describe(Some(&color), &sky), "#5B7592");
    let translucent = serde_json::json!([1.0, 0.0, 0.0, 0.5]);
    assert_eq!(
        describe(Some(&translucent), &sky),
        "#FF0000（不透明度 50.0%）"
    );
}

fn number(value: &str) -> bool {
    value.trim_end_matches('%').parse::<f64>().is_ok()
}
pub(super) fn proposed_text(a: &Addr, v: &Value) -> String {
    let text = describe(serde_json::to_value(v).ok().as_ref(), a);
    change_text(
        a,
        fields::lookup(a).map_or("変更", |f| f.label),
        &text,
        false,
    )
}
fn point(x: Option<&serde_json::Value>) -> Option<theo_core::Key> {
    serde_json::from_value(x?.clone()).ok()
}
/// 同じ項目に並ぶキーは、一つの動きとしてまとめて選ぶ。
struct Track {
    addr: Addr,
    keys: usize,
    from: f64,
    to: f64,
    manual: bool,
    removed: bool,
    operations: std::collections::BTreeSet<u64>,
}
fn tracks(group: &[theo_assist::Difference]) -> Vec<Track> {
    let mut out: Vec<Track> = vec![];
    for row in group {
        let (old, new) = (point(row.before.as_ref()), point(row.after.as_ref()));
        let manual = old.as_ref().is_some_and(|k| k.manual);
        let removed = new.is_none();
        let Some(k) = new.or(old) else { continue };
        let addr = k.addr();
        let t = k.time.seconds();
        if let Some(track) = out
            .iter_mut()
            .find(|x| x.addr == addr && x.removed == removed)
        {
            track.keys += 1;
            track.from = track.from.min(t);
            track.to = track.to.max(t);
            track.manual |= manual;
            track.operations.extend(&row.operations);
        } else {
            out.push(Track {
                addr,
                keys: 1,
                from: t,
                to: t,
                manual,
                removed,
                operations: row.operations.clone(),
            });
        }
    }
    out.retain(|x| x.keys > 2);
    out
}
/// 足した物に初めから付く値か。並べても、何が増えたかは分からない。
fn plain(row: &theo_assist::Difference) -> bool {
    let a = &row.address;
    let after = describe(row.after.as_ref(), a);
    matches!(a.1.as_str(), "$order" | "$content" | "name" | "fixed")
        // 付いている物の名前は、見出しに出ている。
        || matches!(a.0.0, Kind::Binding | Kind::EffectUse)
            && matches!(a.1.as_str(), "object" | "layer" | "effect")
        // 色が並べば、使う色も分かる。
        || a.1.starts_with("gradient_on")
        || a.1 == "gradient_circle" && after == "オフ"
        || after == "通常"
        // 内部の種類の名前は、画面では使わない。
        || after.starts_with(|c: char| c.is_ascii_lowercase())
        || fields::lookup(a).is_ok_and(|f| {
            f.initial.as_ref().is_some_and(|v| {
                describe(serde_json::to_value(v).ok().as_ref(), a) == after
            })
        })
}
fn change_text(a: &Addr, title: &str, after: &str, removed: bool) -> String {
    match a.1.as_str() {
        "$exists" => if removed { "削除" } else { "追加" }.into(),
        "$order" => format!("重なり順 {after}"),
        "$content" => "内容を変更".into(),
        s if s.starts_with("$tile.") => if removed {
            "描画を消す"
        } else {
            "描画を変更"
        }
        .into(),
        _ if removed => format!("{title}を削除"),
        "visible" if after == "オフ" || after == "オン" => {
            let action = if after == "オン" {
                "表示する"
            } else {
                "非表示にする"
            };
            if title == "表示" {
                action.into()
            } else {
                format!("{title} {action}")
            }
        }
        _ => format!("{title} {after}"),
    }
}
fn color_chip(value: &str) -> Option<Color32> {
    let hex = value.strip_prefix('#')?.get(..6)?;
    let [r, g, b] = [0, 2, 4].map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok());
    Some(Color32::from_rgb(r?, g?, b?))
}

fn describe(x: Option<&serde_json::Value>, a: &Addr) -> String {
    let Some(x) = x else { return "なし".into() };
    if a.1.starts_with("$tile.") {
        return "描画あり".into();
    }
    if let Some(y) = x.get("value") {
        return describe(Some(y), a);
    }
    if let Some(o) = x.as_object()
        && o.len() == 1
    {
        return describe(o.values().next(), a);
    }
    match x {
        serde_json::Value::Bool(b) => if *b { "オン" } else { "オフ" }.into(),
        serde_json::Value::Number(n) if a.1 == "opacity" => {
            format!("{:.0}%", n.as_f64().unwrap_or_default() / 2.55)
        }
        serde_json::Value::String(s) => match s.as_str() {
            "Normal" => "通常",
            "Multiply" => "乗算",
            "Screen" => "スクリーン",
            "Add" => "加算",
            _ => s,
        }
        .into(),
        serde_json::Value::Number(n) => n.to_string().trim_end_matches(".0").into(),
        serde_json::Value::Array(xs)
            if xs.len() == 4
                && xs.iter().all(serde_json::Value::is_number)
                && fields::lookup(a).is_ok_and(|f| matches!(f.ty, fields::Type::Color)) =>
        {
            let [r, g, b] = [0, 1, 2].map(|i| {
                eframe::egui::ecolor::gamma_u8_from_linear_f32(xs[i].as_f64().unwrap() as f32)
            });
            let alpha = xs[3].as_f64().unwrap();
            let mut color = format!("#{r:02X}{g:02X}{b:02X}");
            if alpha != 1. {
                color += &format!("（不透明度 {:.1}%）", alpha * 100.);
            }
            color
        }
        serde_json::Value::Array(xs) => xs
            .iter()
            .map(|x| describe(Some(x), a))
            .collect::<Vec<_>>()
            .join("、"),
        _ => "変更あり".into(),
    }
}
impl State {
    fn accept_changes(&mut self, d: &mut Doc, choices: Picks) {
        match d.adopt(&choices) {
            Ok(()) => {
                d.changed();
                self.picks.clear();
                self.focus = None;
                d.status.clear();
            }
            Err(e) => d.error = e.to_string(),
        }
    }
    fn adoption(&self, id: Object) -> (&'static str, Picks) {
        if self.picks.is_empty() {
            ("すべて採用", Picks::from([(id, self.operations.clone())]))
        } else {
            ("選択した変更を採用", self.picks.clone())
        }
    }
    fn changes(&mut self, d: &mut Doc, ui: &mut Ui, p: &Project, right: &Project, id: Object) {
        let Some((_, _, rows)) = &self.rows else {
            ui.label("差を読み取れません。別の案を選んでください。");
            return;
        };
        let all = &self.operations;
        // ドラッグ中に元の値を通過しても、確定するまでは選択を保つ。
        if self.drag.is_none()
            && let Some(set) = self.picks.get_mut(&id)
        {
            set.retain(|n| all.contains(n));
            if set.is_empty() {
                self.picks.remove(&id);
            }
        }
        let mut take = None;
        ui.horizontal_wrapped(|ui| {
            ui.strong("変更点");
            if p.item(id).is_ok_and(|item| {
                item.extra.get("outsideOmitted").and_then(|v| v.as_bool()) == Some(true)
            }) {
                ui.label("範囲外を除外");
            }
            let selected = !self.picks.is_empty();
            let label = if selected {
                "選択した変更を採用"
            } else {
                "すべて採用"
            };
            let accept = ui.add_enabled(
                selected || !all.is_empty(),
                crate::ui::widgets::primary_button(label).min_size(vec2(96., 28.)),
            );
            #[cfg(feature = "replay")]
            crate::ui::replay::mark(label, &accept);
            if accept.clicked() {
                take = Some(self.adoption(id).1);
            }
        });
        for (&other, set) in &self.picks {
            if other != id {
                ui.label(format!("「{}」からも{}件選択中", name(p, other), set.len()));
            }
        }
        let height = ui
            .spacing()
            .interact_size
            .y
            .max(ui.text_style_height(&TextStyle::Button));
        let groups: Vec<_> = rows.chunk_by(|a, b| a.address.0 == b.address.0).collect();
        // 続きがある時は、触る前から送れることが分かるようにする。
        ui.spacing_mut().scroll = eframe::egui::style::ScrollStyle::solid();
        ScrollArea::both().id_salt(("changes", id)).show_rows(
            ui,
            height,
            groups.len(),
            |ui, range| {
                ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
                for group in &groups[range] {
                    let target = group[0].address.0;
                    let title_of =
                        |id| name(if right.stage_of(id).is_ok() { right } else { p }, id);
                    let object = title_of(target);
                    ui.horizontal(|ui| {
                        ui.strong(&object);
                        let moves = tracks(group);
                        for track in &moves {
                            let label = fields::lookup(&track.addr).map_or("", |f| f.label);
                            let mut text = format!(
                                "{label}のキー{}　{}個　{:.2}〜{:.2} 秒",
                                if track.removed { "を削除" } else { "" },
                                track.keys,
                                track.from,
                                track.to
                            );
                            if track.manual {
                                text += "　手で付けたキー";
                            }
                            let mut checked = !track.operations.is_empty()
                                && self
                                    .picks
                                    .get(&id)
                                    .is_some_and(|set| track.operations.is_subset(set));
                            let response = if track.operations.is_empty() {
                                ui.choice(self.focus.as_ref() == Some(&track.addr), &text)
                            } else {
                                ui.checkbox(&mut checked, &text)
                            };
                            ui.ctx().accesskit_node_builder(response.id, |n| {
                                n.set_label(format!("{object}　{text}"))
                            });
                            if response.hovered() {
                                self.hovered = Some(track.addr.clone());
                            }
                            if response.clicked() {
                                d.select([track.addr.0]);
                                motion::seek(d, track.from);
                                let set = self.picks.entry(id).or_default();
                                if checked {
                                    set.extend(&track.operations)
                                } else {
                                    set.retain(|n| !track.operations.contains(n))
                                }
                                if set.is_empty() {
                                    self.picks.remove(&id);
                                }
                            }
                        }
                        let whole = group.iter().find(|r| r.address.1 == "$exists");
                        for row in whole
                            .into_iter()
                            .chain(group.iter().filter(|r| r.address.1 != "$exists"))
                        {
                            // 足す物と消す物は一つの変更で、中の項目は別々に選べない。
                            // 足す時だけ、初めの値から変えてある項目を添える。
                            if let Some(whole) = whole
                                && row.address != whole.address
                                && row.operations.is_subset(&whole.operations)
                                && (whole.after.is_none() || plain(row))
                            {
                                continue;
                            }
                            if point(row.after.as_ref().or(row.before.as_ref())).is_some_and(|k| {
                                moves
                                    .iter()
                                    .any(|t| t.addr == k.addr() && t.removed == row.after.is_none())
                            }) {
                                continue;
                            }
                            let a = &row.address;
                            // 移動や回転に伴って付く内部の値で、選ぶ物ではない。
                            if row.operations.is_empty() && a.1.starts_with("pivot.") {
                                continue;
                            }
                            let label =
                                fields::lookup(a)
                                    .map(|f| f.label)
                                    .unwrap_or(match a.1.as_str() {
                                        "$order" => "重なり順",
                                        "$exists" => "有無",
                                        "$content" => "内容",
                                        s if s.starts_with("$key.") => "キー",
                                        _ => "描画",
                                    });
                            let mut title = label.to_owned();
                            let key = row.after.as_ref().or(row.before.as_ref()).and_then(|x| {
                                serde_json::from_value::<theo_core::Key>(x.clone()).ok()
                            });
                            if row
                                .before
                                .as_ref()
                                .and_then(|x| {
                                    serde_json::from_value::<theo_core::Key>(x.clone()).ok()
                                })
                                .is_some_and(|k| k.manual)
                            {
                                title += "　手で付けたキー";
                            }
                            if let Some(k) = &key {
                                title += &format!(
                                    "　{} {:.2} 秒",
                                    fields::lookup(&k.addr()).map_or("", |f| f.label),
                                    k.time.seconds()
                                )
                            }
                            let value_addr =
                                key.as_ref().map(|k| k.addr()).unwrap_or_else(|| a.clone());
                            let shown = |x: Option<&serde_json::Value>| match x
                                .and_then(|x| serde_json::from_value(x.clone()).ok())
                            {
                                Some(Value::Ref(Some(id))) => title_of(id),
                                Some(v @ Value::Color(_)) => {
                                    let v = right.light_color(&value_addr, v);
                                    describe(serde_json::to_value(v).ok().as_ref(), &value_addr)
                                }
                                _ => describe(x, &value_addr),
                            };
                            let before = shown(row.before.as_ref());
                            let after = shown(row.after.as_ref());
                            let text =
                                change_text(&value_addr, &title, &after, row.after.is_none());
                            let chip = fields::lookup(&value_addr)
                                .ok()
                                .filter(|f| matches!(f.ty, fields::Type::Color))
                                .and_then(|_| color_chip(&after));
                            let caption = if chip.is_some() {
                                title.clone()
                            } else {
                                text.clone()
                            };
                            let previous = ((a.1 == "$order"
                                || fields::lookup(&value_addr).is_ok_and(|f| {
                                    matches!(f.ty, fields::Type::Number | fields::Type::Int)
                                }))
                                && number(&before)
                                && number(&after)
                                && before != after)
                                .then_some(before);
                            if whole.is_some_and(|w| {
                                row.address != w.address && row.operations.is_subset(&w.operations)
                            }) {
                                ui.weak(caption);
                                if let Some(color) = chip {
                                    let (r, _) =
                                        ui.allocate_exact_size(vec2(24., 14.), Sense::hover());
                                    ui.painter().rect_filled(r, 2., color);
                                }
                                continue;
                            }
                            let mut checked = self
                                .picks
                                .get(&id)
                                .is_some_and(|set| row.operations.is_subset(set))
                                && !row.operations.is_empty();
                            let response = if row.operations.is_empty() {
                                let selected = self.focus.as_ref() == Some(a);
                                ui.choice(selected, caption.as_str())
                            } else {
                                ui.checkbox(&mut checked, caption.as_str())
                            };
                            ui.ctx().accesskit_node_builder(response.id, |n| {
                                n.set_label(format!("{object}　{text}"))
                            });
                            let response = if let Some(color) = chip {
                                let (r, hit) =
                                    ui.allocate_exact_size(vec2(24., 14.), Sense::click());
                                ui.painter().rect_filled(r, 2., color);
                                if hit.clicked() && !row.operations.is_empty() {
                                    checked = !checked;
                                }
                                response.union(hit)
                            } else {
                                response
                            }
                            .on_hover_text(format!("{object}　{text}"));
                            if let Some(old) = previous {
                                ui.weak(RichText::new(format!("（元は{old}）")).small());
                            }
                            if response.hovered() {
                                self.hovered = Some(a.clone());
                            }
                            let clicked = response.clicked();
                            if clicked {
                                self.focus = if self.focus.as_ref() == Some(a) {
                                    None
                                } else {
                                    Some(a.clone())
                                };
                                d.select([a.0]);
                                if let Some(k) = key {
                                    d.state.playing = false;
                                    motion::seek(d, k.time.seconds())
                                }
                                let set = self.picks.entry(id).or_default();
                                if checked {
                                    set.extend(&row.operations)
                                } else {
                                    set.retain(|n| !row.operations.contains(n))
                                }
                                if set.is_empty() {
                                    self.picks.remove(&id);
                                }
                            }
                        }
                    });
                }
            },
        );
        if let Some(choices) = take {
            self.accept_changes(d, choices);
        }
    }
}
