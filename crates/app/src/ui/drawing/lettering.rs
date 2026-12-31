use super::*;
use crate::ui::widgets::Choices as _;
use render::lettering as art;
use std::collections::BTreeMap;
use theo_core::{Id, Item};
pub(super) type Values = BTreeMap<String, Value>;
#[derive(Default)]
pub(super) struct State {
    edit: Option<(u64, String)>,
    settings: Option<Settings>,
    preview: Option<Project>,
    selecting: bool,
    settings_rect: Option<Rect>,
    wrap: Option<(u64, u32)>,
    finish: bool,
    save: bool,
    pending: Option<(Layer, usize)>,
    /// 置いた所の絵を見て、埋もれる色なら替える。
    backdrop: Option<[f64; 2]>,
    focus: bool,
    range: Option<(u64, [f64; 2])>,
    moving: Option<(u64, [f64; 2])>,
    snap: Option<arrange::Snap>,
}
pub(super) fn num(v: &Values, k: &str, d: f64) -> f64 {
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
/// 前に置いた文字と同じ書き方から始める。初めてなら作品の大きさに合わせる。
fn beginning(p: &Project) -> Values {
    let mut out = Values::from([
        ("font".into(), Value::Text(art::fallback().into())),
        ("align".into(), Value::Text("先頭".into())),
    ]);
    let (w, h) = p.size();
    let size = (f64::from(w.min(h)) / 12.).round().clamp(12., 2048.);
    out.insert("size".into(), Value::Number(size));
    let last = p
        .layers()
        .iter()
        .filter(|l| l.content == Content::Text && !super::super::panels::active(l))
        .max_by_key(|l| l.id);
    if let Some(last) = last {
        for key in [
            "font", "size", "align", "tracking", "leading", "bold", "vertical",
        ] {
            if let Some(v) = last.values.get(key) {
                out.insert(key.into(), v.clone());
            }
        }
    }
    out
}
fn luminance(rgb: [f64; 3]) -> f64 {
    let [r, g, b] = rgb.map(|x| {
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}
/// 後ろの絵に埋もれる色の時だけ、白か黒を返す。3はWCAGが大きい文字に求める差。
fn readable(ink: [f64; 3], behind: f64) -> Option<[f64; 3]> {
    let contrast = |a: f64| (a.max(behind) + 0.05) / (a.min(behind) + 0.05);
    (contrast(luminance(ink)) < 3.).then(|| {
        if contrast(1.) > contrast(0.) {
            [1.; 3]
        } else {
            [0.; 3]
        }
    })
}
pub(super) fn picture(mut layer: Layer, id: Id, size: (u32, u32), (w, h): (u32, u32)) -> Layer {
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
/// 取り込んだファイルの名前から、拡張子を除いた物。
pub(super) fn file_title(ops: &[Op]) -> Option<String> {
    let name = ops.iter().find_map(|op| match op {
        Op::Imported(item, _) => item.values.get("name"),
        _ => None,
    });
    let Some(Value::Text(name)) = name else {
        return None;
    };
    let stem = std::path::Path::new(name).file_stem()?.to_string_lossy();
    (!stem.is_empty()).then(|| stem.into_owned())
}
pub(in crate::ui) fn place_photo_asset(
    d: &mut Doc,
    anchor: Id,
    mut ops: Vec<Op>,
    id: Id,
    dim: (u32, u32),
    svg: Option<Id>,
) {
    let p = d.editor.project();
    let Some(index) = p.layers().iter().position(|l| l.uid() == anchor) else {
        d.error = "置き先のレイヤーを選び直してください。".into();
        return;
    };
    let stage = p.layers()[index].stage;
    let background = stage != p.selected_stage();
    let selected = p.workspace.selected;
    let size = p.stage_size(stage);
    let layer = Layer::screen(
        p.next_id(Kind::Layer).1,
        stage,
        file_title(&ops).unwrap_or_else(|| "写真".into()),
        Content::Image,
    );
    let placed = layer.uid();
    let mut layer = picture(layer, id, size, dim);
    if let Some(source) = svg {
        layer
            .values
            .insert("svg_source".into(), Value::Ref(Some(source)));
    }
    ops.extend(p.drawing_ops(layer, index + 1));
    d.apply_ops(ops);
    if background {
        d.editor.workspace().selected = selected;
        return;
    }
    let p = d.editor.project();
    if p.layer(placed).is_ok() {
        if p.layer(anchor).is_err() {
            d.replace_photo_anchor(anchor, placed);
        }
        d.draw_tool("選択");
    }
}

pub(super) fn place(d: &mut Doc, input: incoming::Input, _: Pos2) {
    let p = d.editor.project();
    let anchor = p.layers()[d.selected_index()].uid();
    let (tx, dimensions) = std::sync::mpsc::channel();
    let action = jobs::Import::Photo(anchor, dimensions);
    match input {
        incoming::Input::File(path) if incoming::is_svg(&path) => {
            super::svg::import(d, path, anchor)
        }
        incoming::Input::File(path) if incoming::is_psd(&path) => d.import_psd(path, None),
        incoming::Input::File(path) => {
            let source = path.clone();
            d.import_checked(path, "image", action, move |file| {
                let Some(size) = art::dimensions(file) else {
                    return Err(incoming::refused(
                        &source,
                        Some(incoming::Kind::Image),
                        None,
                    ));
                };
                tx.send(Some(size)).map_err(|_| "中止".to_owned())
            });
        }
        incoming::Input::Image(img) => {
            let root = d.path.clone();
            let id = p.next_id(Kind::Asset);
            let [width, height] = img.resolution();
            let dim = (width as u32, height as u32);
            d.draw_tool("選択");
            d.enqueue("写真の貼り付け", Some(action), move |_| {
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
                tx.send(Some(dim)).map_err(|_| error.to_owned())?;
                Ok(vec![op.map_err(|_| error.to_owned())?])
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
pub(super) const COVER: &str = "画面いっぱいに広げる";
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
/// 時間の項目として上に出ている値は、下の書式に重ねて出さない。
fn listed(ui: &Ui, k: &str) -> bool {
    ui.data(|d| d.get_temp::<std::sync::Arc<Vec<&'static str>>>(listed_id()))
        .is_some_and(|keys| keys.contains(&k))
}
fn listed_id() -> eframe::egui::Id {
    eframe::egui::Id::unique("letter-listed-fields")
}
fn number(ui: &mut Ui, v: &mut Values, (k, label, default, range): NumberField) {
    if listed(ui, k) {
        return;
    }
    let mut n = num(v, k, default);
    crate::ui::widgets::setting(ui, label, |ui, _| {
        let r = ui.add(crate::ui::widgets::number(
            label,
            DragValue::new(&mut n)
                .max_decimals(if k == "saturation" { 2 } else { 1 })
                .speed(if k == "saturation" { 0.01 } else { 0.5 })
                .range(range),
        ));
        commands::focus_field(&r);
        if r.changed() {
            v.insert(k.into(), Value::Number(n));
        }
    });
}
fn check(ui: &mut Ui, v: &mut Values, k: &str, label: &str) {
    let mut b = matches!(v.get(k), Some(Value::Bool(true)));
    if crate::ui::widgets::toggle(ui, label, &mut b).changed() {
        v.insert(k.into(), Value::Bool(b));
    }
}
fn fill(ui: &mut Ui, v: &mut Values, k: &str, label: &str) {
    if listed(ui, k) {
        return;
    }
    let mut rgb = match v.get(k) {
        Some(Value::Color([r, g, b, _])) => [*r, *g, *b].map(|x| (x * 255.).round() as u8),
        _ => [0; 3],
    };
    crate::ui::widgets::setting(ui, label, |ui, _| {
        let name = if k == "color" { "塗りの色" } else { label };
        if crate::ui::widgets::swatch(ui, name, &mut rgb).changed() {
            let [r, g, b] = rgb.map(|n| n as f64 / 255.);
            v.insert(k.into(), Value::Color([r, g, b, 1.]));
        }
    });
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
use std::ops::Range;
use theo_core::typography::{Latin, Settings, Span, Style as LetterStyle, characters};

fn effective(v: &Values, s: &Settings, i: usize) -> Values {
    let mut out = Values::new();
    for (k, default) in [
        ("font", Value::Text(text_choices(v).0)),
        ("size", Value::Number(58.)),
        ("bold", Value::Bool(false)),
        ("color", Value::Color([0., 0., 0., 1.])),
        ("tracking", Value::Number(0.)),
        ("shift", Value::Number(0.)),
        ("ruby", Value::Text(String::new())),
    ] {
        if k == "ruby" {
            out.insert(k.into(), default);
        } else {
            out.insert(k.into(), v.get(k).cloned().unwrap_or(default));
        }
    }
    for span in s.spans.iter().filter(|x| x.range.contains(&i)) {
        let t = &span.style;
        for (k, val) in [
            ("font", t.font.clone().map(Value::Text)),
            ("size", t.size.map(|n| Value::Number(n.into()))),
            ("bold", t.bold.map(Value::Bool)),
            (
                "color",
                t.color.map(|c| Value::Color(c.map(|n| n as f64 / 255.))),
            ),
            ("tracking", t.tracking.map(|n| Value::Number(n.into()))),
            ("shift", t.shift.map(|n| Value::Number(n.into()))),
            ("ruby", t.ruby.clone().map(Value::Text)),
        ] {
            if let Some(x) = val {
                out.insert(k.into(), x);
            }
        }
    }
    out
}

fn change_span(s: &mut Settings, r: Range<usize>, key: &str, value: Option<&Value>) {
    if r.is_empty() {
        return;
    }
    let mut next = vec![];
    for span in s.spans.drain(..) {
        let a = span.range.start.max(r.start);
        let b = span.range.end.min(r.end);
        if a >= b {
            next.push(span);
            continue;
        }
        let mut style = span.style.clone();
        match key {
            "font" => style.font = None,
            "size" => style.size = None,
            "color" => style.color = None,
            "bold" => style.bold = None,
            "tracking" => style.tracking = None,
            "shift" => style.shift = None,
            "ruby" => style.ruby = None,
            _ => style = LetterStyle::default(),
        }
        if style == span.style {
            next.push(span);
            continue;
        }
        for part in [span.range.start..a, a..b, b..span.range.end] {
            if part.is_empty() {
                continue;
            }
            let mut t = if part.start == a {
                style.clone()
            } else {
                span.style.clone()
            };
            if let Some(reading) = &t.ruby {
                let at =
                    |i| (i - span.range.start) * characters(reading).count() / span.range.len();
                let first = at(part.start);
                t.ruby = Some(
                    characters(reading)
                        .skip(first)
                        .take(at(part.end) - first)
                        .collect(),
                );
            }
            if t != LetterStyle::default() {
                next.push(Span {
                    range: part,
                    style: t,
                });
            }
        }
    }
    s.spans = next;
    let mut t = LetterStyle::default();
    match (key, value) {
        ("font", Some(Value::Text(x))) => t.font = Some(x.clone()),
        ("ruby", Some(Value::Text(x))) if !x.is_empty() => t.ruby = Some(x.clone()),
        ("color", Some(Value::Color(x))) => t.color = Some(x.map(|n| (n * 255.).round() as u8)),
        ("size", Some(Value::Number(x))) => t.size = Some(*x as f32),
        ("tracking", Some(Value::Number(x))) => t.tracking = Some(*x as f32),
        ("shift", Some(Value::Number(x))) => t.shift = Some(*x as f32),
        ("bold", Some(Value::Bool(x))) => t.bold = Some(*x),
        _ => return,
    }
    s.spans.push(Span { range: r, style: t });
}

/// 一覧に出す名前。長い文は一行目の頭だけにする。
fn title(text: &str) -> String {
    let line: String = text
        .trim()
        .lines()
        .next()
        .unwrap_or("")
        .chars()
        .take(20)
        .collect();
    if line.is_empty() {
        "文字".into()
    } else {
        line
    }
}
fn format_text(ui: &mut Ui, v: &mut Values, selection: Option<[f64; 2]>) {
    let Ok(mut s) = Settings::read(v) else { return };
    let before = s.value();
    let len = characters(s.text()).count();
    let range = selection
        .map(|[a, b]| a as usize..(b as usize).min(len))
        .filter(|r| !r.is_empty());
    let mut vertical = v.get("vertical") == Some(&Value::Bool(true));
    let old_vertical = vertical;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.;
        ui.choose(&mut vertical, false, "横書き");
        ui.choose(&mut vertical, true, "縦書き");
    });
    if vertical != old_vertical {
        v.insert("vertical".into(), Value::Bool(vertical));
    }
    if vertical {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            ui.spacing_mut().button_padding.x = 3.;
            for (choice, label) in [
                (Latin::Upright, "立てる"),
                (Latin::Sideways, "寝かせる"),
                (Latin::Pair, "縦中横"),
            ] {
                ui.choose(&mut s.latin, choice, label);
            }
        });
    }
    let mut part = effective(v, &s, range.as_ref().map_or(len, |r| r.start));
    let mut mixed = std::collections::BTreeSet::new();
    if let Some(r) = &range {
        for i in s
            .spans
            .iter()
            .flat_map(|x| [x.range.start, x.range.end])
            .filter(|i| r.contains(i))
        {
            for (k, x) in effective(v, &s, i) {
                if part.get(&k) != Some(&x) {
                    mixed.insert(k);
                }
            }
        }
    } else if let Some(t) = s
        .spans
        .iter()
        .rev()
        .find(|x| x.range == (0..len) && x.style.ruby.is_some())
    {
        part.insert(
            "ruby".into(),
            Value::Text(t.style.ruby.clone().unwrap_or_default()),
        );
    }
    let mut original = part.clone();
    let (_, mut align) = text_choices(v);
    let font = string(&part, "font");
    if !mixed.contains("font") && !font.is_empty() && !art::fonts().any(|n| n == font) {
        ui.label(format!(
            "「{font}」の代わりに{}で表示中",
            art::font_title(art::fallback())
        ));
    }
    crate::ui::widgets::setting(ui, "書体", |ui, _| {
        let face = ComboBox::from_id_salt("face")
            .width(ui.available_width())
            .selected_text(if mixed.contains("font") {
                "—"
            } else {
                art::font_title(&font)
            })
            .show_ui(ui, |ui| {
                for &name in art::fonts_by_title() {
                    if ui
                        .choice(
                            !mixed.contains("font") && name == font,
                            art::font_title(name),
                        )
                        .clicked()
                    {
                        part.insert("font".into(), Value::Text(name.into()));
                        original.remove("font");
                    }
                }
            });
        ui.ctx()
            .accesskit_node_builder(face.response.id, |n| n.set_label("文字の書体"));
    });
    if mixed.contains("color") {
        ui.horizontal(|ui| {
            ui.label("塗り");
            ui.menu_button("—", |ui| {
                fill(ui, &mut part, "color", "塗り");
            });
        });
    } else {
        fill(ui, &mut part, "color", "塗り");
    }
    for (k, label, limits) in [
        ("size", "大きさ", 2.0..=2048.),
        ("tracking", "字間", -100.0..=500.),
        ("shift", "上下のずらし", -2048.0..=2048.),
    ] {
        if listed(ui, k) {
            continue;
        }
        let mut n = num(&part, k, 0.);
        crate::ui::widgets::setting(ui, label, |ui, _| {
            let mut drag = DragValue::new(&mut n)
                .max_decimals(1)
                .speed(0.5)
                .range(limits);
            if mixed.contains(k) {
                drag = drag.custom_formatter(|_, _| "—".into());
            }
            if ui.add(crate::ui::widgets::number(label, drag)).changed() {
                part.insert(k.into(), Value::Number(n));
                original.remove(k);
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        if mixed.contains("bold") {
            if ui.button("太字　—").clicked() {
                part.insert("bold".into(), Value::Bool(true));
                original.remove("bold");
            }
        } else {
            check(ui, &mut part, "bold", "太字");
        }
        check(ui, v, "shadow", "影");
    });
    ui.label("ふりがな");
    let mut ruby = if mixed.contains("ruby") {
        String::new()
    } else {
        string(&part, "ruby")
    };
    let reading = ui.add(
        TextEdit::singleline(&mut ruby).hint_text(if mixed.contains("ruby") { "—" } else { "" }),
    );
    ui.ctx()
        .accesskit_node_builder(reading.id, |n| n.set_label("ふりがなの入力"));
    if reading.changed() {
        part.insert("ruby".into(), Value::Text(ruby));
        original.remove("ruby");
    }
    for (k, x) in part {
        if original.get(&k) == Some(&x) {
            continue;
        }
        if range.is_some() || k == "ruby" {
            change_span(&mut s, range.clone().unwrap_or(0..len), &k, Some(&x));
        } else {
            v.insert(k, x);
        }
    }
    if !s.spans.is_empty() && ui.button("全体と同じに戻す").clicked() {
        change_span(&mut s, range.unwrap_or(0..len), "", None);
    }
    if let Ok(value) = s.value()
        && (before.as_ref().ok() != Some(&value) || vertical != old_vertical)
    {
        v.insert("typesetting".into(), value);
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 3.;
        ui.spacing_mut().button_padding.x = 4.;
        let labels = alignment(v);
        for (label, caption) in ["先頭", "中央", "末尾"].into_iter().zip(labels) {
            if ui.choose(&mut align, label.into(), caption).changed() {
                v.insert("align".into(), Value::Text(align.clone()));
            }
        }
    });
    number(ui, v, NUMBERS[1].clone());
    number(ui, v, NUMBERS[3].clone());
    fill(ui, v, "outline", "縁の色");
}
fn format_photo(ui: &mut Ui, v: &mut Values) {
    let sides = ["width", "height"].map(|k| num(v, k, 1.).max(1.));
    let lock = eframe::egui::Id::unique("photo-ratio-free");
    let mut keep = !ui.data(|d| d.get_temp(lock).unwrap_or(false));
    for (a, k) in ["width", "height"].into_iter().enumerate() {
        number(ui, v, NUMBERS[4 + a].clone());
        let n = num(v, k, 1.);
        if keep && n != sides[a] && v.contains_key(k) {
            let other = (sides[1 - a] * n / sides[a]).clamp(1., 65536.);
            v.insert(["height", "width"][a].into(), Value::Number(other));
        }
    }
    if crate::ui::widgets::toggle(ui, "縦横の比を保つ", &mut keep).changed() {
        ui.data_mut(|d| d.insert_temp(lock, !keep));
    }
    number(ui, v, NUMBERS[6].clone());
    number(ui, v, NUMBERS[7].clone());
    number(ui, v, NUMBERS[8].clone());
    ui.label("切り抜き（％）");
    let mut rect = match v.get("crop") {
        Some(Value::Points(p)) if p.len() == 2 => p.clone(),
        _ => vec![[0., 0.], [1., 1.]],
    };
    for (i, label) in ["左", "上", "右", "下"].into_iter().enumerate() {
        let (side, axis) = (i / 2, i % 2);
        let mut n = 100. * (rect[side][axis] - side as f64).abs();
        let max = (100. * (rect[1 - side][axis] - side as f64).abs() - 0.1).max(0.);
        if crate::ui::widgets::slider(ui, label, &mut n, 0.0..=max, "").changed() {
            rect[side][axis] = (side as f64 - n / 100.).abs();
            v.insert("crop".into(), Value::Points(rect.clone()));
        }
    }
    if ui.button("切り抜きを戻す").clicked() {
        v.insert("crop".into(), Value::Points(vec![[0., 0.], [1., 1.]]));
    }
}

/// 動いている字は、今の時刻に見えている位置と大きさで枠を出す。
pub(super) fn moved(p: &theo_core::Project, l: &Layer) -> Values {
    let mut v = l.values.clone();
    let keys = [
        "position.x",
        "position.y",
        "size",
        "tracking",
        "leading",
        "width",
        "height",
        "rotation",
        "scale.x",
        "scale.y",
    ];
    if keys.iter().any(|k| {
        let a = l.uid().at(k);
        !p.keys(&a).is_empty() || crate::ui::motion::driven(p, &a)
    }) {
        let mut cache = theo_core::Cache::default();
        if let Ok(f) = theo_core::evaluate(p, l.stage, p.workspace.time.into(), &mut cache) {
            for k in keys {
                if let Some(r) = f.values.get(&l.uid().at(k)) {
                    v.insert(k.into(), r.value.clone());
                }
            }
        }
    }
    v
}
/// 字の大きさと、それに合わせる間隔、折り返し、一部だけの書式をまとめて何倍かにする。
pub(super) fn enlarge(v: &Values, id: Id, k: f64) -> Vec<Op> {
    let mut ops = vec![Op::Set(
        id.at("size"),
        Value::Number((num(v, "size", 58.) * k).clamp(2., 2048.)),
    )];
    for (key, range) in [
        ("leading", -100.0..=500.),
        ("tracking", -100.0..=500.),
        ("stroke", 0.0..=32.),
    ] {
        let now = num(v, key, 0.);
        if now != 0. {
            let next = (now * k).clamp(*range.start(), *range.end());
            ops.push(Op::Set(id.at(key), Value::Number(next)));
        }
    }
    if let Ok(mut s) = Settings::read(v)
        && (s.wrap > 0 || !s.spans.is_empty() || !s.fixes.is_empty())
    {
        if s.wrap > 0 {
            s.wrap = (f64::from(s.wrap) * k).round().clamp(1., 65536.) as u32;
        }
        let k = k as f32;
        for span in &mut s.spans {
            let style = &mut span.style;
            style.size = style.size.map(|n| (n * k).clamp(2., 2048.));
            style.tracking = style.tracking.map(|n| (n * k).clamp(-100., 500.));
            style.shift = style.shift.map(|n| n * k);
        }
        for fix in s.fixes.values_mut() {
            fix.offset = fix.offset.map(|n| n * f64::from(k));
        }
        ops.extend(s.op(id));
    }
    ops
}
fn boxes(v: &Values, size: (u32, u32), image: Rect) -> Vec<Rect> {
    let z = image.width() / size.0 as f32;
    art::letter_boxes(v, size)
        .into_iter()
        .map(|[x, y, w, h]| Rect::from_min_size(image.min + vec2(x, y) * z, vec2(w, h) * z))
        .collect()
}
fn word(body: &str, i: usize) -> Range<usize> {
    let class = |g: &str| match g.chars().next().unwrap_or_default() {
        'ぁ'..='ゖ' => 0,
        'ァ'..='ヺ' | 'ー' => 1,
        '一'..='鿿' | '々' => 2,
        c if c.is_alphanumeric() => 3,
        _ => 4,
    };
    let list: Vec<_> = characters(body).map(class).collect();
    let mut r = i..i + 1;
    if list[i] != 4 {
        while r.start > 0 && list[r.start - 1] == list[i] {
            r.start -= 1;
        }
        while r.end < list.len() && list[r.end] == list[i] {
            r.end += 1;
        }
    }
    r
}
fn cursor(body: &str, n: usize) -> text::CCursor {
    text::CCursor::new(
        characters(body)
            .take(n)
            .map(|g| g.chars().count())
            .sum::<usize>(),
    )
}
fn index_at(body: &str, n: usize) -> usize {
    let mut end = 0;
    characters(body)
        .take_while(|g| {
            end += g.chars().count();
            end <= n
        })
        .count()
}
fn corners(rect: Rect, project: &impl Fn(Pos2) -> Pos2) -> Vec<Pos2> {
    [rect.min, rect.right_top(), rect.max, rect.left_bottom()]
        .map(project)
        .to_vec()
}
fn paint_range(
    ui: &Ui,
    image: Rect,
    rects: &[Rect],
    r: Range<usize>,
    project: &impl Fn(Pos2) -> Pos2,
) {
    let painter = ui.painter().with_clip_rect(image.intersect(ui.clip_rect()));
    for rect in rects.iter().skip(r.start).take(r.len()) {
        painter.add(Shape::convex_polygon(
            corners(*rect, project),
            ui.visuals().selection.bg_fill.gamma_multiply(0.38),
            Stroke::NONE,
        ));
    }
}
impl Doc {
    pub(in crate::ui) fn selected_letters(&self) -> Option<[f64; 2]> {
        let id = self.editor.project().layers()[self.selected_index()].id;
        self.state
            .drawing
            .lettering
            .range
            .filter(|(n, _)| *n == id)
            .map(|(_, r)| r)
    }
    pub(in crate::ui) fn letter_preview(&self) -> Option<&Project> {
        self.state.drawing.lettering.preview.as_ref()
    }
    fn refresh_letters(&mut self) {
        let state = &mut self.state.drawing.lettering;
        let p = self.editor.project();
        let Some((id, _)) = &state.edit else {
            return;
        };
        let ops = if let Some((l, i)) = &state.pending {
            if string(&l.values, "text").is_empty() {
                state.preview = None;
                self.refresh = true;
                return;
            }
            p.drawing_ops(l.clone(), *i)
        } else {
            let Some(s) = &state.settings else { return };
            let Ok(ops) = s.edit_ops(Id(Kind::Layer, *id)) else {
                return;
            };
            ops
        };
        let mut trial = Editor::new(p.clone());
        match trial.manual(ops) {
            Ok(()) => {
                state.preview = Some(trial.project().clone());
                self.refresh = true;
            }
            Err(e) => self.error = e.into(),
        }
    }

    pub(in crate::ui) fn finish_backdrop(&mut self, gpu: Option<&Gpu>, ctx: &Context) {
        let Some([x, y]) = self.state.drawing.lettering.backdrop.take() else {
            return;
        };
        let (Some(gpu), Some((l, _))) = (gpu, &self.state.drawing.lettering.pending) else {
            return;
        };
        let p = self.editor.project();
        let [r, g, b] = p.workspace.brush.color.map(|n| f64::from(n) / 255.);
        if l.values.get("color") != Some(&Value::Color([r, g, b, 1.])) {
            return;
        }
        let Some(frame) = gpu.renderer.try_frame(p, p.workspace.time) else {
            self.state.drawing.lettering.backdrop = Some([x, y]);
            ctx.request_repaint();
            return;
        };
        // 絵を読めない時は、選んでいる色のまま打てる。
        let Ok(frame) = frame else { return };
        let (w, h) = p.size();
        let size = num(&l.values, "size", 58.);
        let (long, short) = (size * 4., size);
        let (wide, high) = if l.values.get("vertical") == Some(&Value::Bool(true)) {
            (short, long)
        } else {
            (long, short)
        };
        let (mut sum, mut seen) = (0., 0.);
        for i in 0..16 {
            for j in 0..16 {
                let x = x + wide * f64::from(i) / 15.;
                let y = y + high * f64::from(j) / 15.;
                if x < 0. || y < 0. || x >= f64::from(w) || y >= f64::from(h) {
                    continue;
                }
                let at = 4 * (y as usize * w as usize + x as usize);
                let alpha = f64::from(frame[at + 3]) / 255.;
                sum += alpha * luminance([0, 1, 2].map(|k| f64::from(frame[at + k]) / 255.));
                seen += alpha;
            }
        }
        if seen > 0.
            && let Some([r, g, b]) = readable([r, g, b], sum / seen)
            && let Some((l, _)) = &mut self.state.drawing.lettering.pending
        {
            l.values.insert("color".into(), Value::Color([r, g, b, 1.]));
            self.refresh_letters();
            ctx.request_repaint();
        }
    }

    pub(in crate::ui) fn moving_letters(&self) -> bool {
        self.state.drawing.lettering.moving.is_some()
    }
    pub(in crate::ui) fn editing_letters(&self) -> bool {
        self.state.drawing.lettering.edit.is_some()
    }
    pub(in crate::ui) fn edit_arranged_text(&mut self, id: Id) {
        let Ok(layer) = self.editor.project().layer(id) else {
            return;
        };
        if layer.fixed || super::super::panels::active(layer) || layer.content != Content::Text {
            return;
        }
        let text = string(&layer.values, "text");
        self.state.drawing.lettering.edit = Some((id.1, text));
        self.state.drawing.lettering.focus = true;
    }
    pub(in crate::ui) fn letter_action(&mut self, id: &str) {
        let s = &mut self.state.drawing.lettering;
        s.finish = id == "finish-text";
        s.save = id == "save";
    }
    pub(in crate::ui) fn typing(&self) -> bool {
        self.state.drawing.lettering.edit.is_some()
            || self.state.drawing.mode == "文字"
                && self.displayed().layers()[self.displayed_index()].content == Content::Text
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
        state.selecting = false;
        let settings = state.settings.take();
        if state.preview.take().is_some() {
            self.refresh = true;
        }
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
            layer.name = title(&draft);
            layer.values.insert("text".into(), Value::Text(draft));
            let index = index.min(p.layers().len());
            self.apply_ops(p.drawing_ops(layer, index));
        } else if let Some(target) = p.layers().iter().find(|l| l.id == id)
            && draft != string(&target.values, "text")
        {
            // 名前を自分で付けていなければ、打ち替えた文字に合わせる。
            let name = (target.name == title(&string(&target.values, "text")))
                .then(|| Op::Set(target.uid().at("name"), Value::Text(title(&draft))));
            let mut ops = settings
                .and_then(|s| s.edit_ops(target.uid()).ok())
                .unwrap_or_else(|| vec![Op::Set(target.uid().at("text"), Value::Text(draft))]);
            ops.extend(name);
            self.apply_ops(ops);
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
            .add_filter("画像", &["png", "jpg", "jpeg", "psd", "psb", "svg"])
            .pick_file()
        {
            place(self, incoming::Input::File(path), Pos2::ZERO);
        }
    }
    pub(in crate::ui) fn letter_choices(&self, out: &mut commands::Choices) {
        let l = &self.editor.project().layers()[self.selected_index()];
        if l.fixed
            || super::super::panels::active(l)
            || !matches!(l.content, Content::Text | Content::Image)
        {
            return;
        }
        let id = l.uid();
        let text = l.content == Content::Text;
        let group = if text { "文字" } else { "画像" };
        let (w, h) = self.editor.project().size();
        if w != h {
            out.selected(
                if w > h {
                    "作品を縦長にする"
                } else {
                    "作品を横長にする"
                },
                "縦横",
                Doc::swap_axes,
            );
        }
        out.edit(
            "画面の基準位置",
            "留める 左右 上下 中央",
            |d, ui, _| d.letter_settings(ui),
        );
        let range = self
            .state
            .drawing
            .lettering
            .range
            .filter(|(n, _)| *n == l.id);
        if text && range.is_some() {
            out.edit(
                "選んだ文字だけ変える",
                "文字の大きさ 書体 色 太字 字間 上下のずらし ふりがな ルビ",
                |d, ui, _| d.letter_settings(ui),
            );
        }
        if text
            && let Ok(mut settings) = Settings::read(&l.values)
            && !settings.spans.is_empty()
        {
            let len = characters(settings.text()).count();
            let span = range.map_or(0..len, |(_, [a, b])| a as usize..(b as usize).min(len));
            if settings
                .spans
                .iter()
                .any(|s| s.range.start < span.end && s.range.end > span.start)
            {
                change_span(&mut settings, span, "", None);
                if let Ok(value) = settings.value() {
                    out.selected("全体と同じに戻す", "文字 書式", move |d| {
                        d.apply_ops(vec![Op::Set(id.at("typesetting"), value)])
                    });
                }
            }
        }
        for field in NUMBERS {
            if range.is_some() && matches!(field.0, "size" | "tracking") {
                continue;
            }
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
            if range.is_none() {
                for &font in art::fonts_by_title() {
                    let name = font.to_owned();
                    out.selected(
                        &format!("書体　{}", art::font_title(font)),
                        "font",
                        move |d| d.apply_ops(vec![Op::Set(id.at("font"), Value::Text(name))]),
                    );
                }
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
                if range.is_some() && key == "bold" {
                    continue;
                }
                let enabled = l.values.get(key) == Some(&Value::Bool(true));
                out.selected(label, key, move |d| {
                    d.apply_ops(vec![Op::Set(id.at(key), Value::Bool(!enabled))])
                });
            }
            if range.is_none() {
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
            }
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
            out.edit("切り抜き", "画像 左 上 右 下", |d, ui, _| {
                d.letter_settings(ui)
            });
            if l.values.contains_key("width") {
                out.selected(COVER, "画像 全体 覆う 背景 fill cover", Doc::cover_picture);
            }
            out.selected("切り抜きを戻す", "crop reset", move |d| {
                d.apply_ops(vec![Op::Set(
                    id.at("crop"),
                    Value::Points(vec![[0., 0.], [1., 1.]]),
                )])
            });
        }
    }
    /// 時間を開いている間、動かせる項目の下に、書体や切り抜きなど残りの設定を出す。
    pub(in crate::ui) fn still_settings(&mut self, ui: &mut Ui) {
        let p = self.editor.project();
        let layer = &p.layers()[self.selected_index()];
        if self.screen_id() != "canvas"
            || layer.is_gradient()
            || self.selection().as_slice() != [layer.uid()]
            || super::super::panels::active(layer)
            || !(matches!(layer.content, Content::Image | Content::Text) || self.editing_line())
        {
            return;
        }
        let mut rows = self.rows();
        crate::ui::motion::prepare(&mut rows, self.state.scene.layer_mode);
        let keys: Vec<_> = rows.iter().map(|r| r.field.name).collect();
        ui.data_mut(|d| d.insert_temp(listed_id(), std::sync::Arc::new(keys)));
        ui.separator();
        self.drawing_properties(ui);
        ui.data_mut(|d| d.remove_temp::<std::sync::Arc<Vec<&'static str>>>(listed_id()));
    }
    pub(super) fn letter_settings(&mut self, ui: &mut Ui) {
        let p = self.editor.project();
        let pending = self.state.drawing.lettering.pending.as_ref();
        let layer = pending.map_or_else(|| &p.layers()[self.selected_index()], |(l, _)| l);
        let id = layer.uid();
        let is_text = layer.content == Content::Text;
        let size = p.size();
        let mut old = layer.values.clone();
        if let Some(s) = self.state.drawing.lettering.settings.as_ref().filter(|_| {
            self.state
                .drawing
                .lettering
                .edit
                .as_ref()
                .is_some_and(|(n, _)| *n == id.1)
        }) {
            old.insert("text".into(), Value::Text(s.text().into()));
            if let Ok(val) = s.value() {
                old.insert("typesetting".into(), val);
            }
        }
        let mut v = old.clone();
        let mut edit = false;
        let selection = self
            .state
            .drawing
            .lettering
            .range
            .filter(|(n, _)| *n == layer.id)
            .map(|(_, r)| r);
        let arranged = old.get("pattern").and_then(|v| v.id()).is_some();
        let max = ui.available_height();
        let panel = ScrollArea::vertical()
            .id_salt(("letter", id.1))
            .max_height(max)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if layer.fixed {
                    ui.disable();
                }
                if is_text {
                    format_text(ui, &mut v, selection);
                    // 打つ間は無いボタンなので下に置く。上に置くと、押そうとした色の見本がずれる。
                    // 並べた文字は、並べ方の欄に同じボタンがある。
                    if pending.is_none() && !arranged {
                        edit = ui.button("文字を打ち替える").clicked();
                    }
                } else {
                    format_photo(ui, &mut v);
                }
                if pending.is_some() {
                    return;
                }
                number(ui, &mut v, NUMBERS[9].clone());
                number(ui, &mut v, NUMBERS[10].clone());
                if layer.parent.is_some() {
                    return;
                }
                ui.label("画面の基準位置");
                let mut pin = pair(&v, "pin");
                let before = pin;
                for (i, names) in [["左", "中央", "右"], ["上", "中央", "下"]]
                    .into_iter()
                    .enumerate()
                {
                    ui.horizontal_wrapped(|ui| {
                        for (j, label) in names.into_iter().enumerate() {
                            ui.choose(&mut pin[i], j as f64 / 2., label);
                        }
                    });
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
        self.state.drawing.lettering.settings_rect = Some(panel.inner_rect);
        if pending.is_some() {
            if v != old {
                let state = &mut self.state.drawing.lettering;
                state.settings = Settings::read(&v).ok();
                if let Some((l, _)) = &mut state.pending {
                    l.values = v;
                }
                state.focus = !self.composing
                    && state.range.is_none()
                    && !crate::ui::widgets::color_open(ui.ctx());
                self.refresh_letters();
            }
            return;
        }
        if v != old && self.editing_letters() {
            self.finish_letters();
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
        let arranging = self.screen_id() == "nodes";
        let state = &mut self.state.drawing.lettering;
        if state.edit.is_none()
            && !matches!(layer.content, Content::Image | Content::Text)
            && mode != "文字"
        {
            return false;
        }
        let target = state.pending.as_ref().map_or(layer, |(l, _)| l);
        let Some(map) = render::scene::surface::follow::projection(p, target) else {
            return false;
        };
        let press_at = pointer;
        let pressed = pressed && map.visible(pointer);
        let pointer = map.local(pointer);
        let to_pos = |xy: [f64; 2]| image.min + vec2(xy[0] as f32, xy[1] as f32) * zoom;
        let pos = to_pos(pointer);
        let project =
            |at: Pos2| to_pos(map.screen(<[f32; 2]>::from((at - image.min) / zoom).map(f64::from)));
        if !down && !pressed && state.wrap.is_some_and(|(n, _)| n != layer.id) {
            state.wrap = None;
        }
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
            let mut v = target.values.clone();
            let mut settings = state
                .settings
                .take()
                .unwrap_or_else(|| Settings::read(&v).unwrap_or_default());
            v.insert("text".into(), Value::Text(draft.clone()));
            if let Ok(value) = settings.value() {
                v.insert("typesetting".into(), value);
            }
            let vertical = v.get("vertical") == Some(&Value::Bool(true));
            let rects = boxes(&v, size, image);
            let origin = art::origin(&v, size);
            let at = image.min + vec2(origin[0] as f32, origin[1] as f32) * zoom;
            let widget = eframe::egui::Id::unique(("type_on_art", id));
            let mut input = TextEdit::load_state(ui.ctx(), widget).unwrap_or_default();
            // 変換中に書式を押しても、未確定の文字と変換範囲を保つ。
            let formatting = self.composing
                && state.settings_rect.is_some_and(|rect| {
                    ui.input(|i| {
                        i.focused
                            && (i.pointer.primary_down() || i.pointer.primary_released())
                            && i.pointer.interact_pos().is_some_and(|p| rect.contains(p))
                    })
                });
            if state.focus {
                state.range = None;
                input.clear_undoer();
                input
                    .cursor
                    .set_char_range(Some(text::CCursorRange::one(cursor(&draft, rects.len()))));
                ui.memory_mut(|m| m.request_focus(widget));
            }
            let old = input
                .cursor
                .char_range()
                .unwrap_or_else(|| text::CCursorRange::one(cursor(&draft, 0)));
            let mut head = index_at(&draft, old.primary.index.0);
            let mut anchor = index_at(&draft, old.secondary.index.0);
            let double = ui.input(|i| i.pointer.button_double_clicked(PointerButton::Primary));
            if pressed {
                state.selecting = true;
            }
            let selecting = state.selecting;
            if selecting
                && !self.composing
                && let Some((i, r)) = rects.iter().enumerate().min_by(|(_, a), (_, b)| {
                    a.distance_sq_to_pos(pos)
                        .total_cmp(&b.distance_sq_to_pos(pos))
                })
            {
                head = i + usize::from(if vertical {
                    pos.y > r.center().y
                } else {
                    pos.x > r.center().x
                });
                if (pressed || state.focus) && !ui.input(|i| i.modifiers.shift) {
                    anchor = head;
                }
                if double {
                    let w = word(&draft, i);
                    anchor = w.start;
                    head = w.end;
                }
                input.cursor.set_char_range(Some(text::CCursorRange::two(
                    cursor(&draft, anchor),
                    cursor(&draft, head),
                )));
            }
            if !down {
                state.selecting = false;
            }
            if !self.composing && ui.memory(|m| m.has_focus(widget)) {
                ui.input_mut(|i| {
                    i.events.retain(|event| {
                        let Event::Key {
                            key,
                            pressed: true,
                            modifiers,
                            ..
                        } = event
                        else {
                            return true;
                        };
                        if modifiers.command || modifiers.alt {
                            return true;
                        }
                        let forward = match (vertical, key) {
                            (true, Key::ArrowDown) | (false, Key::ArrowRight) => true,
                            (true, Key::ArrowUp) | (false, Key::ArrowLeft) => false,
                            _ => return true,
                        };
                        head = if !modifiers.shift && head != anchor {
                            if forward {
                                head.max(anchor)
                            } else {
                                head.min(anchor)
                            }
                        } else if forward {
                            (head + 1).min(rects.len())
                        } else {
                            head.saturating_sub(1)
                        };
                        if !modifiers.shift {
                            anchor = head;
                        }
                        input.cursor.set_char_range(Some(text::CCursorRange::two(
                            cursor(&draft, anchor),
                            cursor(&draft, head),
                        )));
                        false
                    })
                });
            }
            input.store(ui.ctx(), widget);
            let finish = std::mem::take(&mut state.finish);
            let save = std::mem::take(&mut state.save);
            let rect = Rect::from_min_size(project(at), vec2(96., 28.));
            // 入力欄の外を押すと変換が終わるので、書式を押す間だけ入力先を手放さない。
            let release = ui.options(|o| o.input_options.surrender_focus_on);
            if formatting {
                ui.options_mut(|o| {
                    o.input_options.surrender_focus_on = eframe::egui::SurrenderFocusOn::Never
                });
            }
            let output = ui
                .scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                    ui.set_clip_rect(Rect::NOTHING);
                    TextEdit::multiline(&mut draft)
                        .id(widget)
                        .desired_width(f32::INFINITY)
                        .desired_rows(1)
                        .show(ui)
                })
                .inner;
            ui.options_mut(|o| o.input_options.surrender_focus_on = release);
            if state.focus
                || selecting
                || (state.pending.is_some()
                    && draft.is_empty()
                    && !ui.memory(|m| m.focused().is_some()))
            {
                output.response.request_focus();
                state.focus = state.pending.is_some() && down;
            }
            #[cfg(feature = "replay")]
            crate::ui::replay::field("絵の文字", &output.response, &draft);
            let changed = draft != settings.text();
            if changed {
                let old_chars: Vec<_> = characters(settings.text()).collect();
                let new_chars: Vec<_> = characters(&draft).collect();
                let prefix = old_chars
                    .iter()
                    .zip(&new_chars)
                    .take_while(|(a, b)| a == b)
                    .count()
                    .min(anchor.min(head))
                    .min(
                        output
                            .cursor_range
                            .as_ref()
                            .map_or(new_chars.len(), |c| index_at(&draft, c.primary.index.0)),
                    );
                let suffix = old_chars[prefix..]
                    .iter()
                    .rev()
                    .zip(new_chars[prefix..].iter().rev())
                    .take_while(|(a, b)| a == b)
                    .count()
                    .min(old_chars.len() - head.max(anchor));
                let end = old_chars.len() - suffix;
                if settings
                    .replace(
                        prefix..end,
                        &new_chars[prefix..new_chars.len() - suffix].concat(),
                    )
                    .is_err()
                {
                    self.error = "文字数を減らしてください。".into();
                    draft = settings.text().into();
                }
                v.insert("text".into(), Value::Text(draft.clone()));
                if let Ok(value) = settings.value() {
                    v.insert("typesetting".into(), value);
                }
                if let Some((l, _)) = &mut state.pending {
                    l.values = v.clone();
                }
            }
            let rects = if changed {
                boxes(&v, size, image)
            } else {
                rects
            };
            if let Some(c) = output.cursor_range {
                let r = c.as_sorted_char_range();
                let r = index_at(&draft, r.start.0)..index_at(&draft, r.end.0);
                if output.response.has_focus() || selecting {
                    state.range = (!r.is_empty()).then_some((id, [r.start as f64, r.end as f64]));
                }
                paint_range(ui, image, &rects, r, &project);
                let n = index_at(&draft, c.primary.index.0);
                let cell = rects
                    .get(n)
                    .copied()
                    .or_else(|| {
                        rects.last().map(|b| {
                            b.translate(if vertical {
                                vec2(0., b.height())
                            } else {
                                vec2(b.width(), 0.)
                            })
                        })
                    })
                    .unwrap_or_else(|| {
                        Rect::from_min_size(at, Vec2::splat(num(&v, "size", 58.) as f32 * zoom))
                    });
                let end = if vertical {
                    cell.right_top()
                } else {
                    cell.left_bottom()
                };
                ui.painter()
                    .with_clip_rect(image.intersect(ui.clip_rect()))
                    .line_segment(
                        [project(cell.min), project(end)],
                        Stroke::new(1.5, ui.visuals().selection.stroke.color),
                    );
                if output.response.has_focus() {
                    ui.output_mut(|o| {
                        o.ime = Some(eframe::egui::output::IMEOutput {
                            purpose: IMEPurpose::Normal,
                            rect: image,
                            cursor_rect: Rect::from_two_pos(project(cell.min), project(end))
                                .expand(1.),
                            should_interrupt_composition: false,
                        })
                    });
                }
            }
            state.settings = Some(settings);
            let leave = ui.input(|i| i.key_pressed(Key::Escape));
            // 新しく打った字は、Escで抜けても残す。要らなければ一度で取り消せる。
            let cancel = leave && (state.pending.is_none() || draft.is_empty());
            if !leave
                && (mode == "文字" || arranging)
                && (state.pending.is_some() || layer.id == id)
                && (output.response.has_focus()
                    || (state.pending.is_some()
                        && (draft.is_empty() || crate::ui::widgets::color_open(ui.ctx()))))
                && !finish
                && !save
            {
                state.edit = Some((id, draft));
                if changed {
                    self.refresh_letters();
                }
                return true;
            }
            ui.memory_mut(|m| m.surrender_focus(widget));
            if cancel {
                state.pending = None;
                state.settings = None;
                state.preview = None;
                self.refresh = true;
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
        if layer.content == Content::Text
            && !super::super::panels::active(layer)
            && layer.visible
            && !layer.fixed
            && matches!(mode, "文字" | "選択")
        {
            let values = moved(p, layer);
            let rects = boxes(&values, size, image);
            if let Some((_, [a, b])) = state.range.filter(|(id, _)| *id == layer.id) {
                paint_range(ui, image, &rects, a as usize..b as usize, &project);
            }
            let vertical = layer.values.get("vertical") == Some(&Value::Bool(true));
            let [x, y] = art::origin(&values, size);
            let start = image.min + vec2(x as f32, y as f32) * zoom;
            if let Ok(mut settings) = Settings::read(&layer.values)
                && !rects.is_empty()
            {
                let bounds = rects.iter().copied().fold(Rect::NOTHING, Rect::union);
                let axis = |p: Pos2| if vertical { p.y } else { p.x };
                let mut edge = if vertical {
                    bounds.center_bottom()
                } else {
                    bounds.right_center()
                };
                let align = match string(&layer.values, "align").as_str() {
                    "中央" => 0.5,
                    "末尾" => 1.,
                    _ => 0.,
                };
                let extent = state
                    .wrap
                    .filter(|(id, _)| *id == layer.id)
                    .map_or(settings.wrap, |(_, w)| w);
                if extent > 0 {
                    let end = axis(start) + extent as f32 * zoom * (1. - align);
                    if vertical {
                        edge.y = end;
                    } else {
                        edge.x = end;
                    }
                }
                if align == 1. {
                    edge = if vertical {
                        bounds.center_top()
                    } else {
                        bounds.left_center()
                    };
                }
                let handle = Rect::from_center_size(
                    edge,
                    if vertical {
                        vec2(18., 5.)
                    } else {
                        vec2(5., 18.)
                    },
                );
                let painter = ui.painter().with_clip_rect(image.intersect(ui.clip_rect()));
                // 選択の道具では、角と丸の付いた枠が先に出ている。
                if mode == "文字" || map.attached() {
                    painter.add(Shape::closed_line(
                        corners(bounds, &project),
                        Stroke::new(1., ui.visuals().selection.stroke.color),
                    ));
                }
                painter.add(Shape::convex_polygon(
                    corners(handle, &project),
                    ui.visuals().selection.stroke.color,
                    Stroke::NONE,
                ));
                if handle.expand(4.).contains(pos) {
                    ui.ctx().set_cursor_icon(if vertical {
                        CursorIcon::ResizeVertical
                    } else {
                        CursorIcon::ResizeHorizontal
                    });
                    if pressed {
                        state.wrap = Some((layer.id, settings.wrap));
                    }
                }
                if let Some((id, _)) = state.wrap
                    && id == layer.id
                {
                    let width = ((axis(pos) - axis(start)).abs() / zoom
                        * if align == 0.5 { 2. } else { 1. })
                    .round()
                    .clamp(1., 65536.) as u32;
                    if down {
                        state.wrap = Some((id, width));
                    } else {
                        state.wrap = None;
                        settings.wrap = width;
                        if let Ok(op) = settings.op(layer.uid()) {
                            self.apply_ops(vec![op]);
                        }
                    }
                    return true;
                }
                if mode == "文字" && pressed && rects.iter().any(|r| r.contains(pos)) {
                    state.edit = Some((layer.id, string(&layer.values, "text")));
                    state.focus = true;
                    state.selecting = true;
                    return true;
                }
            }
        }
        if mode == "文字" {
            if pressed {
                let mut l = Layer::screen(
                    p.next_id(Kind::Layer).1,
                    layer.stage,
                    "文字".into(),
                    Content::Text,
                );
                setup(&mut l, size, press_at);
                let [r, g, b] = p.workspace.brush.color.map(|x| x as f64 / 255.);
                l.values.extend(beginning(p));
                for (k, v) in [
                    ("stroke", Value::Number(0.)),
                    ("color", Value::Color([r, g, b, 1.])),
                    ("outline", Value::Color([1.; 4])),
                ] {
                    l.values.insert(k.into(), v);
                }
                state.range = None;
                state.edit = Some((l.id, String::new()));
                state.focus = true;
                state.pending = Some((l, index + 1));
                state.backdrop = Some(press_at);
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
                if map.attached() {
                    let inside = if layer.content == Content::Text {
                        boxes(&moved(p, layer), size, image)
                            .iter()
                            .any(|r| r.contains(pos))
                    } else {
                        art::frame_pixels(layer, p, p.workspace.time).is_some_and(|pixels| {
                            pixels
                                .get_pixel_checked(pointer[0] as u32, pointer[1] as u32)
                                .is_some_and(|px| px[3] != 0)
                        })
                    };
                    if !inside {
                        return true;
                    }
                }
                state.snap = if map.attached() {
                    None
                } else {
                    arrange::Snap::new(p, layer, self.state.compare.view.guides, None)
                };
                state.moving = Some((id.1, pointer));
            }
            if let Some((n, start)) = state.moving
                && n == id.1
            {
                let delta = [pointer[0] - start[0], pointer[1] - start[1]];
                if let Some(snap) = &state.snap {
                    let offset = snap.offset(
                        ui.painter(),
                        image,
                        zoom,
                        Vec2::from(delta.map(|v| v as f32)),
                    );
                    if !down {
                        state.moving = None;
                        state.snap = None;
                    }
                    arrange::drag(self, index, offset, down);
                    return true;
                }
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
                        let word = if super::super::panels::active(layer) {
                            art::panel_number(&layer.values)
                        } else {
                            string(&layer.values, "text")
                        };
                        vec2(s * word.chars().count() as f32, s)
                    };
                    let mut outline = Rect::from_min_size(at, extent * zoom);
                    let mut angle = 0.;
                    if map.attached() {
                        if layer.content == Content::Text {
                            let bounds = boxes(&layer.values, size, image)
                                .into_iter()
                                .fold(Rect::NOTHING, Rect::union);
                            if bounds.is_positive() {
                                outline =
                                    bounds.translate(vec2(delta[0] as f32, delta[1] as f32) * zoom);
                            }
                        } else {
                            angle = num(&layer.values, "rotation", 0.).to_radians() as f32;
                        }
                    }
                    let rotation = eframe::egui::emath::Rot2::from_angle(angle);
                    ui.painter().add(Shape::closed_line(
                        corners(outline, &|q| {
                            project(outline.center() + rotation * (q - outline.center()))
                        }),
                        Stroke::new(1., RED),
                    ));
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

#[cfg(test)]
#[test]
fn text_and_photo_numbers_share_a_column() {
    let h = egui_kittest::Harness::builder()
        .with_size(vec2(242., 1400.))
        .with_context_setup(crate::ui::style)
        .build_ui(|ui| {
            format_text(ui, &mut Values::new(), None);
            format_photo(ui, &mut Values::new());
        });
    crate::ui::tests::aligned_numbers(
        &h,
        &[
            "大きさ",
            "行間",
            "字間",
            "縁取り",
            "幅",
            "高さ",
            "回転（度）",
            "明るさ",
            "鮮やかさ",
            "上",
            "下",
        ],
    );
}
