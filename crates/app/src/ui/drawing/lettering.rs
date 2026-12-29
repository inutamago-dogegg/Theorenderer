use super::*;
use render::lettering as art;
use std::collections::BTreeMap;
use theo_core::{Id, Item};
type Values = BTreeMap<String, Value>;
#[derive(Default)]
pub(super) struct State {
    edit: Option<(u64, String)>,
    finish: bool,
    save: bool,
    pending: Option<(Layer, usize)>,
    focus: bool,
    range: Option<(u64, [f64; 2])>,
    moving: Option<(u64, [f64; 2])>,
}
fn num(v: &Values, k: &str, d: f64) -> f64 {
    v.get(k).and_then(|v| v.number().ok()).unwrap_or(d)
}
fn string(v: &Values, k: &str) -> String {
    match v.get(k) {
        Some(Value::Text(s)) => s.clone(),
        _ => String::new(),
    }
}
fn pair(v: &Values, k: &str) -> [f64; 2] {
    match v.get(k) {
        Some(Value::Vec2(p)) => *p,
        _ => [0.; 2],
    }
}
fn xy(v: &mut Values, p: [f64; 2]) {
    for (k, n) in ["position.x", "position.y"].into_iter().zip(p) {
        v.insert(k.into(), Value::Number(n));
    }
}
fn setup(l: &mut Layer, (w, h): (u32, u32), point: [f64; 2]) {
    xy(&mut l.values, point);
    l.values
        .insert("pin_base".into(), Value::Vec2([w as f64, h as f64]));
    l.values.insert("pin".into(), Value::Vec2([0.; 2]));
}
fn picture(mut layer: Layer, id: Id, size: (u32, u32), (w, h): (u32, u32)) -> Layer {
    let ratio = (size.0 as f64 / w as f64)
        .min(size.1 as f64 / h as f64)
        .min(1.);
    let (width, height) = (w as f64 * ratio, h as f64 * ratio);
    setup(
        &mut layer,
        size,
        [(size.0 as f64 - width) / 2., (size.1 as f64 - height) / 2.],
    );
    layer.values.insert("image".into(), Value::Ref(Some(id)));
    layer.values.insert("width".into(), Value::Number(width));
    layer.values.insert("height".into(), Value::Number(height));
    layer
}
pub(super) fn place(d: &mut Doc, input: incoming::Input, _: Pos2) {
    let index = d.selected_index();
    let p = d.editor.project();
    let size = p.size();
    let layer = Layer::screen(
        p.next_id(Kind::Layer).1,
        p.layers()[index].stage,
        "写真".into(),
        Content::Image,
    );
    match input {
        incoming::Input::Asset(id) => {
            let Some(dim) = p.asset_file(id).ok().and_then(art::dimensions) else {
                d.error = "写真を開けません。PNGかJPEGを選んでください。".into();
                return;
            };
            d.apply_ops(p.drawing_ops(picture(layer, id, size, dim), index + 1));
            d.draw_tool("選択");
        }
        incoming::Input::Image(img) => {
            let root = d.path.clone();
            let id = p.next_id(Kind::Asset);
            let [width, height] = img.resolution();
            let dim = (width as u32, height as u32);
            let placement = p.drawing_ops(picture(layer, id, size, dim), index + 1);
            d.draw_tool("選択");
            d.start_job("写真の貼り付け", move |_| {
                static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let path = root.join(format!(
                    ".paste-{}-{}.png",
                    std::process::id(),
                    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                ));
                let rgba: Vec<_> = img
                    .pixels()
                    .iter()
                    .flat_map(|p| p.to_srgba_unmultiplied())
                    .collect();
                let error = "写真の貼り付けに失敗しました。";
                art::encode(&path, dim.0, dim.1, &rgba).map_err(|_| error.to_owned())?;
                let item = Item::new(id, None)
                    .with("type", Value::Choice("image".into()))
                    .with("name", Value::Text("貼り付けた写真.png".into()));
                let op = storage::import_asset(&root, &path, item).and_then(|task| task.finish());
                let _ = std::fs::remove_file(path);
                let mut ops = vec![op.map_err(|_| error.to_owned())?];
                ops.extend(placement);
                Ok(ops)
            });
        }
        _ => {}
    }
}
const SWITCHES: [(&str, &str); 3] = [("bold", "太字"), ("vertical", "縦書き"), ("shadow", "影")];
type NumberField = (
    &'static str,
    &'static str,
    f64,
    std::ops::RangeInclusive<f64>,
);
const NUMBERS: [NumberField; 11] = [
    ("size", "大きさ", 58., 2.0..=2048.),
    ("leading", "行間", 6., -100.0..=500.),
    ("tracking", "字間", 0., -100.0..=500.),
    ("stroke", "縁取り", 0., 0.0..=32.),
    ("width", "幅", 1., 1.0..=65536.),
    ("height", "高さ", 1., 1.0..=65536.),
    ("rotation", "回転（度）", 0., -360.0..=360.),
    ("lightness", "明るさ", 0., -255.0..=255.),
    ("saturation", "鮮やかさ", 1., 0.0..=3.),
    ("position.x", "左右", 0., -65536.0..=65536.),
    ("position.y", "上下", 0., -65536.0..=65536.),
];
fn number(ui: &mut Ui, v: &mut Values, (k, label, default, range): NumberField) {
    let mut n = num(v, k, default);
    ui.horizontal(|ui| {
        ui.label(label);
        let r = ui.add(
            DragValue::new(&mut n)
                .speed(if k == "saturation" { 0.01 } else { 0.5 })
                .range(range),
        );
        commands::focus_field(&r);
        if r.changed() {
            v.insert(k.into(), Value::Number(n));
        }
    });
}
fn check(ui: &mut Ui, v: &mut Values, k: &str, label: &str) {
    let mut b = matches!(v.get(k), Some(Value::Bool(true)));
    if ui.checkbox(&mut b, label).changed() {
        v.insert(k.into(), Value::Bool(b));
    }
}
fn fill(ui: &mut Ui, v: &mut Values, k: &str, label: &str) {
    let mut rgb = match v.get(k) {
        Some(Value::Color([r, g, b, _])) => [*r, *g, *b].map(|x| (x * 255.).round() as u8),
        _ => [0; 3],
    };
    ui.horizontal(|ui| {
        ui.label(label);
        if ui.color_edit_button_srgb(&mut rgb).changed() {
            let [r, g, b] = rgb.map(|n| n as f64 / 255.);
            v.insert(k.into(), Value::Color([r, g, b, 1.]));
        }
    });
}
fn face_label(name: &str) -> &str {
    match name {
        "YuGothM.ttc" => "游ゴシック Medium",
        "YuGothR.ttc" => "游ゴシック Regular",
        "YuGothB.ttc" => "游ゴシック Bold",
        "YuGothL.ttc" => "游ゴシック Light",
        "meiryo.ttc" => "メイリオ",
        "msgothic.ttc" => "ＭＳ ゴシック",
        _ => name,
    }
}

fn text_choices(v: &Values) -> (String, String) {
    let mut font = string(v, "font");
    if font.is_empty() {
        font = art::fallback().into();
    }
    let mut align = string(v, "align");
    if align.is_empty() {
        align = "先頭".into();
    }
    (font, align)
}

fn alignment(v: &Values) -> [&'static str; 3] {
    if v.get("vertical") == Some(&Value::Bool(true)) {
        ["上揃え", "中央", "下揃え"]
    } else {
        ["左揃え", "中央", "右揃え"]
    }
}
fn format_text(ui: &mut Ui, v: &mut Values, selection: Option<[f64; 2]>) {
    let (mut font, mut align) = text_choices(v);
    if !font.is_empty() && !art::fonts().any(|n| n == font) {
        ui.label(format!(
            "「{font}」の代わりに{}で表示中",
            face_label(art::fallback())
        ));
    }
    ui.label("書体");
    ComboBox::from_id_salt("face")
        .width(ui.available_width())
        .selected_text(if font.is_empty() {
            "書体を読み込めません"
        } else {
            face_label(&font)
        })
        .show_ui(ui, |ui| {
            for name in art::fonts() {
                if ui
                    .selectable_label(name == font, face_label(name))
                    .clicked()
                {
                    font = name.into();
                    v.insert("font".into(), Value::Text(font.clone()));
                }
            }
        });
    ui.horizontal_wrapped(|ui| {
        for (key, label) in SWITCHES {
            check(ui, v, key, label);
        }
    });
    number(ui, v, NUMBERS[0]);
    fill(ui, v, "color", "塗り");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 3.;
        ui.spacing_mut().button_padding.x = 4.;
        let labels = alignment(v);
        for (label, caption) in ["先頭", "中央", "末尾"].into_iter().zip(labels) {
            if ui
                .selectable_value(&mut align, label.into(), caption)
                .changed()
            {
                v.insert("align".into(), Value::Text(align.clone()));
            }
        }
    });
    number(ui, v, NUMBERS[1]);
    number(ui, v, NUMBERS[2]);
    number(ui, v, NUMBERS[3]);
    fill(ui, v, "outline", "縁の色");
    if let Some(range) = selection
        && ui.button("選んだ文字だけ変える").clicked()
    {
        v.insert("accent_range".into(), Value::Vec2(range));
        v.insert("accent_bold".into(), Value::Bool(true));
        let ink = v
            .get("color")
            .cloned()
            .unwrap_or(Value::Color([0., 0., 0., 1.]));
        v.insert("accent_color".into(), ink);
    }
    let [a, b] = pair(v, "accent_range");
    if a < b {
        let part: String = string(v, "text")
            .chars()
            .skip(a as usize)
            .take((b - a) as usize)
            .collect();
        ui.label(format!("「{part}」"));
        check(ui, v, "accent_bold", "ここだけ太字");
        fill(ui, v, "accent_color", "ここの色");
        if ui.button("全体と同じに戻す").clicked() {
            v.insert("accent_range".into(), Value::Vec2([0.; 2]));
        }
    }
    ui.label("ふりがな");
    let mut ruby = string(v, "ruby");
    if ui.text_edit_singleline(&mut ruby).changed() {
        v.insert("ruby".into(), Value::Text(ruby));
    }
}
fn format_photo(ui: &mut Ui, v: &mut Values) {
    number(ui, v, NUMBERS[4]);
    number(ui, v, NUMBERS[5]);
    number(ui, v, NUMBERS[6]);
    number(ui, v, NUMBERS[7]);
    number(ui, v, NUMBERS[8]);
    ui.label("切り抜き（％）");
    let mut rect = match v.get("crop") {
        Some(Value::Points(p)) if p.len() == 2 => p.clone(),
        _ => vec![[0., 0.], [1., 1.]],
    };
    for (i, label) in ["左", "上", "右", "下"].into_iter().enumerate() {
        let (side, axis) = (i / 2, i % 2);
        let mut n = 100. * (rect[side][axis] - side as f64).abs();
        let max = (100. * (rect[1 - side][axis] - side as f64).abs() - 0.1).max(0.);
        if ui.add(Slider::new(&mut n, 0.0..=max).text(label)).changed() {
            rect[side][axis] = (side as f64 - n / 100.).abs();
            v.insert("crop".into(), Value::Points(rect.clone()));
        }
    }
    if ui.button("切り抜きを戻す").clicked() {
        v.insert("crop".into(), Value::Points(vec![[0., 0.], [1., 1.]]));
    }
}

impl Doc {
    pub(in crate::ui) fn editing_letters(&self) -> bool {
        self.state.drawing.lettering.edit.is_some()
    }
    pub(in crate::ui) fn letter_action(&mut self, id: &str) {
        let s = &mut self.state.drawing.lettering;
        s.finish = id == "finish-text";
        s.save = id == "save";
    }
    pub(super) fn entering_title(&self) -> bool {
        self.state.drawing.lettering.pending.is_some()
    }

    pub(in crate::ui) fn finish_letters(&mut self) {
        let state = &mut self.state.drawing.lettering;
        let Some((id, draft)) = state.edit.take() else {
            return;
        };
        state.focus = false;
        let p = self.editor.project();
        if let Some((mut layer, index)) = state.pending.take() {
            if draft.is_empty() {
                state.range = None;
                return;
            }
            layer.id = p.next_id(Kind::Layer).1;
            if let Some((n, _)) = &mut state.range {
                *n = layer.id;
            }
            layer.values.insert("text".into(), Value::Text(draft));
            let index = index.min(p.layers().len());
            self.apply_ops(p.drawing_ops(layer, index));
        } else if let Some(target) = p.layers().iter().find(|l| l.id == id)
            && draft != string(&target.values, "text")
        {
            self.apply_ops(vec![Op::Set(
                Id(Kind::Layer, id).at("text"),
                Value::Text(draft),
            )]);
        }
    }

    pub(super) fn place_photo_button(&mut self, ui: &mut Ui) {
        if ui.button("画像を配置").clicked() {
            self.place_photo();
            ui.close();
        }
    }
    pub(in crate::ui) fn place_photo(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("写真", &["png", "jpg", "jpeg"])
            .pick_file()
        {
            self.import_file(path, "image", place, Pos2::ZERO);
        }
    }
    pub(in crate::ui) fn letter_choices(&self, out: &mut commands::Choices) {
        let l = &self.editor.project().layers()[self.selected_index()];
        if l.fixed || !matches!(l.content, Content::Text | Content::Image) {
            return;
        }
        let id = l.uid();
        let text = l.content == Content::Text;
        let group = if text { "文字" } else { "画像" };
        for field in NUMBERS {
            let (key, label, _, _) = field;
            if !key.starts_with("position.")
                && text != matches!(key, "size" | "tracking" | "leading" | "stroke")
            {
                continue;
            }
            out.edit(&format!("{group}の{label}"), key, move |d, ui, focus| {
                let Ok(l) = d.editor.project().layer(id) else {
                    return;
                };
                let mut v = l.values.clone();
                if focus {
                    ui.data_mut(|data| {
                        data.insert_temp(eframe::egui::Id::unique("search-field-focus"), true)
                    });
                }
                number(ui, &mut v, field.clone());
                if let Some(value) = v.get(key)
                    && l.values.get(key) != Some(value)
                {
                    d.apply_ops(vec![Op::Set(id.at(key), value.clone())]);
                }
            });
        }
        if text {
            for font in art::fonts() {
                let name = font.to_owned();
                out.selected(
                    &format!("書体　{}", face_label(font)),
                    "font",
                    move |d| d.apply_ops(vec![Op::Set(id.at("font"), Value::Text(name))]),
                );
            }
            for (key, label) in ["先頭", "中央", "末尾"]
                .into_iter()
                .zip(alignment(&l.values))
            {
                out.selected(&format!("文字　{label}"), "align", move |d| {
                    d.apply_ops(vec![Op::Set(id.at("align"), Value::Text(key.into()))])
                });
            }
            for (key, label) in SWITCHES {
                let enabled = l.values.get(key) == Some(&Value::Bool(true));
                out.selected(label, key, move |d| {
                    d.apply_ops(vec![Op::Set(id.at(key), Value::Bool(!enabled))])
                });
            }
            out.edit("ふりがな", "ruby ルビ", move |d, ui, focus| {
                let Ok(l) = d.editor.project().layer(id) else {
                    return;
                };
                let mut ruby = string(&l.values, "ruby");
                ui.label("ふりがな");
                let r = ui.text_edit_singleline(&mut ruby);
                if focus {
                    creation::select(&r, ruby.chars().count());
                }
                if r.changed() {
                    d.apply_ops(vec![Op::Set(id.at("ruby"), Value::Text(ruby))]);
                }
            });
            out.selected("文字を打ち替える", "text", move |d| {
                let Ok(l) = d.editor.project().layer(id) else {
                    return;
                };
                let value = string(&l.values, "text");
                d.draw_tool("文字");
                d.state.drawing.lettering.edit = Some((id.1, value));
                d.state.drawing.lettering.focus = true;
            });
        } else {
            out.selected("切り抜きを戻す", "crop reset", move |d| {
                d.apply_ops(vec![Op::Set(
                    id.at("crop"),
                    Value::Points(vec![[0., 0.], [1., 1.]]),
                )])
            });
        }
    }
    pub(super) fn letter_settings(&mut self, ui: &mut Ui) {
        let p = self.editor.project();
        let layer = &p.layers()[self.selected_index()];
        let id = layer.uid();
        let is_text = layer.content == Content::Text;
        let size = p.size();
        let old = layer.values.clone();
        let mut v = old.clone();
        let mut edit = false;
        let mut swap = false;
        let selection = self
            .state
            .drawing
            .lettering
            .range
            .filter(|(n, _)| *n == layer.id)
            .map(|(_, r)| r);
        let max = ui.available_height();
        ScrollArea::vertical()
            .id_salt(("letter", id.1))
            .max_height(max)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if layer.fixed {
                    ui.disable();
                }
                if is_text {
                    edit = ui.button("文字を打ち替える").clicked();
                    format_text(ui, &mut v, selection);
                } else {
                    format_photo(ui, &mut v);
                }
                number(ui, &mut v, NUMBERS[9]);
                number(ui, &mut v, NUMBERS[10]);
                ui.label("画面のどこに留める？");
                let mut pin = pair(&v, "pin");
                let before = pin;
                for (i, names) in [["左", "中央", "右"], ["上", "中央", "下"]]
                    .into_iter()
                    .enumerate()
                {
                    ui.horizontal_wrapped(|ui| {
                        for (j, label) in names.into_iter().enumerate() {
                            ui.selectable_value(&mut pin[i], j as f64 / 2., label);
                        }
                    });
                }
                if size.0 != size.1 {
                    swap = ui
                        .button(if size.0 > size.1 {
                            "作品を縦長にする"
                        } else {
                            "作品を横長にする"
                        })
                        .clicked();
                }
                if before != pin {
                    let point = art::origin(&v, size);
                    xy(&mut v, point);
                    v.insert("pin".into(), Value::Vec2(pin));
                    v.insert(
                        "pin_base".into(),
                        Value::Vec2([size.0 as f64, size.1 as f64]),
                    );
                }
            });
        if swap {
            match self.editor.swap_canvas_axes() {
                Ok(()) => {
                    self.fit();
                    self.changed();
                }
                Err(e) => self.error = e.into(),
            }
        }
        if edit {
            self.draw_tool("文字");
            self.state.drawing.lettering.edit = Some((id.1, string(&old, "text")));
            self.state.drawing.lettering.focus = true;
        }
        let ops: Vec<_> = v
            .into_iter()
            .filter(|(k, x)| old.get(k) != Some(x))
            .map(|(k, x)| Op::Set(id.at(&k), x))
            .collect();
        if !ops.is_empty() {
            self.apply_ops(ops);
        }
    }
    pub(in crate::ui) fn letter_input(
        &mut self,
        ui: &mut Ui,
        image: Rect,
        pos: Pos2,
        pressed: bool,
        down: bool,
    ) -> bool {
        let p = self.editor.project();
        let size = p.size();
        let zoom = image.width() / size.0 as f32;
        let pointer = <[f32; 2]>::from((pos - image.min) / zoom).map(f64::from);
        let index = self.selected_index();
        let layer = &p.layers()[index];
        let mode = self.state.drawing.mode;
        let state = &mut self.state.drawing.lettering;
        if mode != "選択" || ui.input(|i| i.key_pressed(Key::Escape) || !i.focused) {
            state.moving = None;
        }
        if let Some((id, mut draft)) = state.edit.take() {
            let Some(target) = state
                .pending
                .as_ref()
                .map(|(l, _)| l)
                .or_else(|| p.layers().iter().find(|l| l.id == id))
            else {
                return true;
            };
            let origin = art::origin(&target.values, size);
            let at = image.min + vec2(origin[0] as f32, origin[1] as f32) * zoom;
            let visible = ui.clip_rect().intersect(image);
            let font = (num(&target.values, "size", 58.) as f32 * zoom).clamp(14., 96.);
            let at = pos2(
                at.x.max(visible.left())
                    .min((visible.right() - 96.).max(visible.left())),
                at.y.max(visible.top())
                    .min((visible.bottom() - font * 1.6 - 12.).max(visible.top())),
            );
            let rect = Rect::from_min_size(
                at,
                vec2((visible.right() - at.x).max(96.), (font * 2.6).max(55.)),
            );
            let widget = eframe::egui::Id::unique(("type_on_art", id));
            if state.focus {
                state.range = None;
                ui.memory_mut(|m| m.request_focus(widget));
            }
            let finish = std::mem::take(&mut state.finish);
            let save = std::mem::take(&mut state.save);
            let output = ui
                .scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                    TextEdit::multiline(&mut draft)
                        .id(widget)
                        .font(FontId::proportional(font))
                        .desired_width(rect.width())
                        .desired_rows(1)
                        .hint_text("文字を入力")
                        .show(ui)
                })
                .inner;
            if state.focus {
                // 置き始めのクリックはキャンバス宛て。離した時に egui が
                // 入力欄の外をクリックしたと判定するので、判定後に戻す。
                output.response.request_focus();
                state.focus = state.pending.is_some() && down;
            }
            if output.response.has_focus() && !self.composing {
                state.range = output.cursor_range.filter(|r| !r.is_empty()).map(|range| {
                    let r = range.as_sorted_char_range();
                    (id, [r.start.0 as f64, r.end.0 as f64])
                });
            }
            let cancel = ui.input(|i| i.key_pressed(Key::Escape));
            if !cancel
                && mode == "文字"
                && (state.pending.is_some() || layer.id == id)
                && output.response.has_focus()
                && !finish
                && !save
            {
                state.edit = Some((id, draft));
                return true;
            }
            ui.memory_mut(|m| m.surrender_focus(widget));
            if cancel {
                state.pending = None;
                state.range = None;
            } else {
                state.edit = Some((id, draft));
                self.finish_letters();
                if save {
                    self.write(Mode::Save);
                }
            }
            return true;
        }
        if state.moving.is_none() && ui.input(|i| i.modifiers.alt) {
            return false;
        }
        if mode == "文字" {
            if pressed {
                let mut l = Layer::screen(
                    p.next_id(Kind::Layer).1,
                    layer.stage,
                    "文字".into(),
                    Content::Text,
                );
                setup(&mut l, size, pointer);
                let [r, g, b] = p.workspace.brush.color.map(|x| x as f64 / 255.);
                for (k, v) in [
                    ("font", Value::Text(art::fallback().into())),
                    ("size", Value::Number(58.)),
                    ("stroke", Value::Number(0.)),
                    ("align", Value::Text("先頭".into())),
                    ("color", Value::Color([r, g, b, 1.])),
                    ("outline", Value::Color([1.; 4])),
                ] {
                    l.values.insert(k.into(), v);
                }
                state.edit = Some((l.id, String::new()));
                state.focus = true;
                state.pending = Some((l, index + 1));
            }
            return true;
        }
        if mode == "選択"
            && matches!(layer.content, Content::Image | Content::Text)
            && layer.visible
            && !layer.fixed
        {
            let id = layer.uid();
            if pressed {
                state.moving = Some((id.1, pointer));
            }
            if let Some((n, start)) = state.moving
                && n == id.1
            {
                let delta = [pointer[0] - start[0], pointer[1] - start[1]];
                if down {
                    let [x, y] = art::origin(&layer.values, size);
                    let at = image.min + vec2((x + delta[0]) as f32, (y + delta[1]) as f32) * zoom;
                    let extent = if layer.content == Content::Image {
                        vec2(
                            num(&layer.values, "width", 1.) as f32,
                            num(&layer.values, "height", 1.) as f32,
                        )
                    } else {
                        let s = num(&layer.values, "size", 58.) as f32;
                        vec2(s * string(&layer.values, "text").chars().count() as f32, s)
                    };
                    ui.painter().rect_stroke(
                        Rect::from_min_size(at, extent * zoom),
                        0,
                        Stroke::new(1., RED),
                        StrokeKind::Outside,
                    );
                } else {
                    state.moving = None;
                    let ops = ["position.x", "position.y"]
                        .into_iter()
                        .zip(delta)
                        .map(|(k, d)| {
                            Op::Set(id.at(k), Value::Number(num(&layer.values, k, 0.) + d))
                        })
                        .collect();
                    if delta != [0.; 2] {
                        self.apply_ops(ops);
                    }
                }
            }
            return true;
        }
        false
    }
}

#[test]
fn repeated_letters_show_render_defaults_without_changing_the_layer() {
    let mut values = Values::new();
    assert_eq!(
        text_choices(&values),
        (art::fallback().into(), "先頭".into())
    );
    assert!(values.is_empty());
    values.insert("font".into(), Value::Text("指定書体".into()));
    values.insert("align".into(), Value::Text("末尾".into()));
    assert_eq!(text_choices(&values), ("指定書体".into(), "末尾".into()));
}
