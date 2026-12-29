use super::*;
use std::collections::{BTreeMap, BTreeSet};
use theo_core::{Addr, Grant, Id as Object, Item, Kind, Op, Origin, Value, fields};
mod ask;
pub(super) mod past;
mod pictures;
pub(super) use ask::consult;
mod view;
type Picks = BTreeMap<Object, BTreeSet<u64>>;

fn choice_text(selected: bool, label: impl Into<String>) -> RichText {
    let text = RichText::new(label);
    if selected {
        text.color(Color32::WHITE)
    } else {
        text
    }
}

#[derive(Default)]
pub(super) struct State {
    pub(in crate::ui) ask: ask::Ask,
    pub(super) view: view::View,
    drag: Option<(Object, u64, Project, Op)>,
    previews: u64,
    rows: Option<(Object, u64, Vec<theo_assist::Difference>)>,
    operations: BTreeSet<u64>,
    overlay: Option<(Object, u64, Project)>,
    active: Option<Object>,
    new_requested: bool,
    menu_requested: bool,
    picks: Picks,
    pictures: pictures::Pictures,
    focus: Option<Addr>,
    hovered: Option<Addr>,
}
pub(super) fn register(r: &mut Registry) {
    r.screen("compare", "案を比べる", show);
    let actions: &[(&str, &str, registry::Run)] = &[
        ("compare.create", "別の案を作る", |d| {
            d.state.compare.new_requested = true
        }),
        (
            "compare.menu",
            "案の名前・印を付ける・写しを作る・案を捨てる",
            |d| d.state.compare.menu_requested = true,
        ),
        ("compare.pair", "左右に並べる", |d| {
            d.state.compare.pictures.side_by_side()
        }),
        ("compare.wipe", "境目を動かす", |d| {
            d.state.compare.pictures.boundary()
        }),
        ("compare.flip", "重ねて切り替え", |d| {
            d.state.compare.flip_variants()
        }),
        ("compare.ask", "AIに頼む", |d| {
            d.state.compare.ask.open = true
        }),
    ];
    for &(id, name, run) in actions {
        r.command(registry::Command {
            id,
            name,
            run,
            screen: Some("compare"),
            key: None,
        });
    }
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
fn pinned(p: &Project, id: Object) -> bool {
    p.read_value(&id.at("pinned")) == Ok(Value::Bool(true))
}
fn show(d: &mut Doc, ui: &mut Ui) {
    let mut s = std::mem::take(&mut d.state.compare);
    Frame::new().inner_margin(10).show(ui, |ui| s.draw(d, ui));
    d.state.compare = s;
}
impl State {
    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some() || self.pictures.drag.is_some()
    }
    pub(super) fn open_variant(&mut self, id: Object) {
        self.active = Some(id);
        self.focus = None;
        self.pictures.side_by_side();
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
    fn flip_variants(&mut self) {
        self.pictures.side_by_side();
        self.pictures.flip = true;
        self.pictures.original_only = false;
    }
    pub(super) fn toolbar(&mut self, ui: &mut Ui) {
        if self.active.is_some() {
            self.pictures.review(self.view.reviewing());
            self.pictures.controls(ui, self.view.mode().small());
            if ui
                .selectable_label(self.pictures.flip, "重ねて切り替え")
                .clicked()
            {
                self.flip_variants();
            }
            if self.pictures.flip {
                ui.selectable_value(&mut self.pictures.original_only, true, "本編");
                ui.selectable_value(&mut self.pictures.original_only, false, "案");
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
            ScrollArea::horizontal().id_salt("variants").show(ui, |ui| {
                ui.horizontal(|ui| {
                    for &id in &ids {
                        let mut title = name(&p, id);
                        if pinned(&p, id) {
                            title = format!("★ {title}")
                        }
                        if let Some(set) = self.picks.get(&id) {
                            title += &format!("  ({})", set.len())
                        }
                        let selected = self.active == Some(id);
                        let tab = ui.selectable_label(selected, choice_text(selected, title));
                        let popup = if selected && std::mem::take(&mut self.menu_requested) {
                            tab.scroll_to_me(None);
                            Popup::open_id(ui.ctx(), Popup::default_response_id(&tab));
                            Popup::menu(&tab)
                        } else {
                            Popup::context_menu(&tab)
                        }
                        .anchor(tab.rect);
                        popup.show(|ui| {
                            let mut title = match p.read_value(&id.at("name")) {
                                Ok(Value::Text(t)) => t,
                                _ => String::new(),
                            };
                            let label = ui.label("案の名前");
                            if ui
                                .add(
                                    TextEdit::singleline(&mut title)
                                        .hint_text(format!("案 {}", id.1))
                                        .desired_width(136.)
                                        .id_salt(id),
                                )
                                .labelled_by(label.id)
                                .changed()
                            {
                                d.apply_ops(vec![Op::Set(id.at("name"), Value::Text(title))]);
                            }
                            let mut pin = pinned(&p, id);
                            if ui.checkbox(&mut pin, "印を付ける").changed() {
                                d.apply_ops(vec![Op::Set(id.at("pinned"), Value::Bool(pin))]);
                            }
                            if ui.button("写しを作る").clicked()
                                && let Ok(variant) = p.variant(id)
                            {
                                let copy = p.next_id(Kind::Variant);
                                let meta = Item::new(copy, Some(stage))
                                    .with("name", Value::Text(format!("{}の写し", name(&p, id))));
                                let ops =
                                    variant.batch.ops.iter().map(|(_, op)| op.clone()).collect();
                                match d.editor.propose(
                                    meta,
                                    p.batch(Origin::Screen, ops),
                                    &Grant::manual(),
                                ) {
                                    Ok(()) => {
                                        self.active = Some(copy);
                                        self.focus = None;
                                        d.changed();
                                    }
                                    Err(e) => d.error = e.into(),
                                }
                                ui.close();
                            }
                            let discard = ui.button("案を捨てる");
                            #[cfg(feature = "replay")]
                            replay::mark("案を捨てる", &discard);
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
                    if std::mem::take(&mut self.new_requested) || create.clicked() {
                        let id = p.next_id(Kind::Variant);
                        let meta = Item::new(id, Some(stage));
                        match d.editor.propose(
                            meta,
                            p.batch(Origin::Screen, vec![]),
                            &Grant::manual(),
                        ) {
                            Ok(()) => {
                                d.changed();
                                self.active = Some(id);
                                self.focus = None;
                            }
                            Err(e) => d.error = e.into(),
                        }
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
                ui.painter().rect_filled(area, 3., DARK);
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
        ui.horizontal_wrapped(|ui| {
            ui.strong(if editable {
                "案を編集中"
            } else {
                "案を表示中"
            });
            if !d.state.motion.open {
                if ui
                    .button(if d.state.playing { "停止" } else { "再生" })
                    .clicked()
                {
                    motion::play(d);
                }
                let mut time = d.editor.project().workspace.time;
                if ui
                    .add(
                        DragValue::new(&mut time)
                            .range(0.0..=86400.)
                            .speed(0.01)
                            .fixed_decimals(2)
                            .suffix(" 秒"),
                    )
                    .changed()
                {
                    motion::seek(d, time);
                }
            }
        });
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
        let hovered = self.hovered.take();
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
            ["本編".into(), name(&p, id)],
            hovered.as_ref().or(self.focus.as_ref()),
            &mut self.view,
        );
        if self.view.mode().active() && !self.view.panels {
            return;
        }
        ui.add_space(6.);
        if editable {
            ui.columns(2, |cols| {
                ScrollArea::vertical()
                    .id_salt("edit")
                    .show(&mut cols[0], |ui| self.edit(d, ui, id, &right, stage));
                self.changes(d, &mut cols[1], &p, &right, id);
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
        ui.horizontal_wrapped(|ui| {
            ui.strong("案で変える");
            ComboBox::from_id_salt("target")
                .selected_text(name(p, target))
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
                        if ui.selectable_value(&mut target, x, name(p, x)).clicked() {
                            d.select([x]);
                        }
                    }
                });
        });
        if p.fixed().contains(&target) || d.editor.project().fixed().contains(&target) {
            ui.label("固定中");
            return;
        }
        let dragging = ui.input(|i| i.pointer.primary_down());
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
                    if control(ui, f, &mut value, f.label)
                        && p.read_value(&a).as_ref() != Ok(&value)
                    {
                        apply(Op::Set(a.clone(), value));
                    }
                } else {
                    for k in p.keys(&a) {
                        let mut key = k.clone();
                        if control(
                            ui,
                            f,
                            &mut key.value,
                            &format!("{}  {:.2} 秒", f.label, k.time.seconds()),
                        ) && key.value != k.value
                        {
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
            ui.add(drag).labelled_by(label.id).changed()
        }
        Value::Color(x) => {
            ui.label(title);
            let mut rgba = x.map(|n| n as f32);
            if ui.color_edit_button_rgba_unmultiplied(&mut rgba).changed() {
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
                if ui
                    .selectable_label(selected, choice_text(selected, text))
                    .clicked()
                {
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
        changed |= ui.add(DragValue::new(n).prefix(axis).speed(0.05)).changed();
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
            ui.strong("変えた所");
            if ui
                .add_enabled(!self.picks.is_empty(), Button::new("選んだ所を採る"))
                .clicked()
            {
                take = Some(self.picks.clone())
            }
            let accept = ui.add_enabled(!all.is_empty(), Button::new("この案を全部採る"));
            #[cfg(feature = "replay")]
            crate::ui::replay::mark("この案を全部採る", &accept);
            if accept.clicked() {
                take = Some(Picks::from([(id, all.clone())]))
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
        ScrollArea::vertical().id_salt(("changes", id)).show_rows(
            ui,
            height,
            rows.len(),
            |ui, range| {
                ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
                for row in &rows[range] {
                    let a = &row.address;
                    let label = fields::lookup(a)
                        .map(|f| f.label)
                        .unwrap_or(match a.1.as_str() {
                            "$order" => "重なり順",
                            "$exists" => "有無",
                            "$content" => "内容",
                            s if s.starts_with("$key.") => "キー",
                            _ => "描画",
                        });
                    let obj = if right.read_value(&a.0.at("name")).is_ok() {
                        right
                    } else {
                        p
                    };
                    let mut title = format!("{}　{}", name(obj, a.0), label);
                    let key = row
                        .after
                        .as_ref()
                        .or(row.before.as_ref())
                        .and_then(|x| serde_json::from_value::<theo_core::Key>(x.clone()).ok());
                    if row
                        .before
                        .as_ref()
                        .and_then(|x| serde_json::from_value::<theo_core::Key>(x.clone()).ok())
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
                    let value_addr = key.as_ref().map(|k| k.addr()).unwrap_or_else(|| a.clone());
                    let text = format!(
                        "{title}　{} → {}",
                        describe(row.before.as_ref(), &value_addr),
                        describe(row.after.as_ref(), &value_addr)
                    );
                    let mut checked = self
                        .picks
                        .get(&id)
                        .is_some_and(|set| row.operations.is_subset(set))
                        && !row.operations.is_empty();
                    let response = ui.horizontal(|ui| {
                        let before = describe(row.before.as_ref(), &value_addr);
                        let after = describe(row.after.as_ref(), &value_addr);
                        let colors = if fields::lookup(&value_addr)
                            .is_ok_and(|f| matches!(f.ty, fields::Type::Color))
                        {
                            [before.as_str(), after.as_str()].map(color_chip)
                        } else {
                            [None, None]
                        };
                        let label = if colors.iter().all(Option::is_some) {
                            &title
                        } else {
                            &text
                        };
                        if value_addr.1 == "visible" {
                            for (index, value) in [&before, &after].into_iter().enumerate() {
                                if index == 1 {
                                    ui.label("→");
                                }
                                let (r, _) = ui.allocate_exact_size(vec2(18., 16.), Sense::hover());
                                let c = r.center();
                                let stroke = Stroke::new(1.3, ui.visuals().text_color());
                                ui.painter().add(Shape::closed_line(
                                    vec![
                                        c - vec2(8., 0.),
                                        c - vec2(0., 5.),
                                        c + vec2(8., 0.),
                                        c + vec2(0., 5.),
                                    ],
                                    stroke,
                                ));
                                ui.painter().circle_filled(c, 2., stroke.color);
                                if value == "オフ" {
                                    ui.painter()
                                        .line_segment([r.left_bottom(), r.right_top()], stroke);
                                }
                            }
                        }
                        let response = if row.operations.is_empty() {
                            let selected = self.focus.as_ref() == Some(a);
                            ui.selectable_label(selected, choice_text(selected, label.as_str()))
                        } else {
                            ui.checkbox(&mut checked, label.as_str())
                        };
                        if let [Some(old), Some(new)] = colors {
                            for (index, color) in [old, new].into_iter().enumerate() {
                                if index == 1 {
                                    ui.label("→");
                                }
                                let (r, _) = ui.allocate_exact_size(vec2(24., 14.), Sense::hover());
                                ui.painter().rect_filled(r, 2., color);
                            }
                        }
                        response
                    });
                    if response.response.hovered() {
                        self.hovered = Some(a.clone());
                    }
                    let clicked = response.inner.on_hover_text(text).clicked();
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
            },
        );
        if let Some(choices) = take {
            d.keep_before_ai(choices.keys().copied());
            match d.editor.accept_together(&choices) {
                Ok(()) => {
                    d.changed();
                    self.picks.clear();
                    self.focus = None;
                    d.status.clear();
                }
                Err(e) => d.error = e.to_string(),
            }
        }
    }
}
