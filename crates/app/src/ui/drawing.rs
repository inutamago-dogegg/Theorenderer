mod brushes;
mod fill;
mod gradient;
mod lettering;
mod svg;
pub(super) use lettering::place_photo_asset;
pub(super) use svg::place_svg;
mod region;
#[derive(Clone, Copy)]
pub(super) enum LayerAction {
    Folder,
    Clip,
    Mask,
}

use super::*;
use crate::ui::widgets::Choices as _;
mod apart;
mod frame;
mod pick;
pub(super) use brushes::{wheel, wheel_rgb};
mod canal;
mod cels;
pub(super) mod face;
mod follow;
mod parts;
pub(super) mod reel;
mod sequence;
pub(super) fn register(r: &mut Registry) {
    svg::register();
    r.sample(registry::Sample {
        name: "潮見の水路",
        build: canal::build,
    });
    r.receiver(incoming::Receiver {
        target: incoming::Target::Screen("canvas"),
        kind: incoming::Kind::Image,
        run: lettering::place,
    });
    for (id, name, key, aliases, activate) in [
        (
            "brush",
            "筆",
            Key::B,
            "ブラシ brush",
            (|d: &mut Doc| d.tool(Key::B)) as registry::Run,
        ),
        (
            "sample_color",
            "スポイト",
            Key::I,
            "色を拾う",
            |d| {
                d.tool(Key::B);
                d.state.drawing.mode = "sample_color";
            },
        ),
        ("eraser", "消しゴム", Key::E, "eraser", |d| {
            d.tool(Key::E)
        }),
        (
            "fill",
            "塗りつぶし",
            Key::K,
            "バケツ fill bucket",
            |d| d.draw_tool("fill"),
        ),
        (
            "gradient",
            "グラデーション",
            Key::G,
            "gradient",
            |d| d.draw_tool("gradient"),
        ),
        ("grid", "ドット", Key::P, "ドット", |d| {
            d.draw_tool("grid")
        }),
        ("長方形", "長方形", Key::R, "長方形", |d| {
            d.draw_tool("長方形")
        }),
        ("楕円", "楕円", Key::O, "楕円", |d| {
            d.draw_tool("楕円")
        }),
        ("多角形", "多角形", Key::U, "多角形", |d| {
            d.draw_tool("多角形")
        }),
        ("直線", "直線", Key::L, "直線", |d| {
            d.draw_tool("直線")
        }),
        ("曲線", "曲線", Key::C, "曲線", |d| {
            d.draw_tool("曲線")
        }),
        ("文字", "文字", Key::T, "題 字幕", |d| {
            d.draw_tool("文字")
        }),
        ("選択", "選択", Key::V, "選択", |d| {
            d.draw_tool("選択")
        }),
        ("囲む", "囲む", Key::Q, "範囲選択 投げ縄", |d| {
            d.draw_tool("囲む")
        }),
        ("hand", "表示を移動", Key::H, "手のひら pan", |d| {
            d.tool(Key::H)
        }),
    ] {
        r.tool(registry::Tool {
            id,
            name,
            key,
            aliases,
            activate,
        })
    }
}

use theo_core::{
    Content, Ink, Kind, Layer, Line, Op, Value,
    drawing::{self as geo, Erase, XY},
};
#[derive(Default)]
pub(super) struct State {
    pub(super) svg_notice: Option<(std::time::Instant, String)>,
    pub(super) gradient_drag: Option<(XY, Option<usize>)>,
    gradient_stop: usize,
    hold: Option<frame::Hold>,
    /// 引いている形の角と、押した所。
    stretch: Option<(usize, XY)>,
    painted: Option<frame::Painted>,
    pub(super) drag_stop: Option<usize>,
    one_frame: bool,
    /// 次に描く閉じた形を、塗らずに線だけにする。
    pub(super) hollow: bool,
    edit_cel: Option<u64>,
    pub(super) also_selected: Vec<(u64, u64)>,
    pub surface: face::Surface,
    channel: &'static str,
    /// 光を描き始める前の筆の色と、代わりに置いた色。
    lit: Option<([u8; 3], [u8; 3])>,
    matte: bool,
    raised: bool,
    new_surface: Option<u64>,
    sheet: Option<sequence::Sheet>,
    caption: Option<cels::Caption>,
    caption_drafts: Vec<cels::Caption>,
    area: region::Area,
    sample_at: Option<(u32, u32)>,
    fill_at: Option<(u32, u32)>,
    /// 塗りつぶしで同じ所とみなす色の差。
    pub(super) tolerance: Option<u8>,
    lettering: lettering::State,
    shelf: brushes::Shelf,
    show_brushes: bool,
    detail: Option<Detail>,
    pub mode: &'static str,
    pub drag: Option<Drag>,
    pub(super) moving: Option<(u64, Vec2, arrange::Snap)>,
    pub(super) selected: Option<(u64, u64)>,
    erase: Erase,
}
pub(super) fn closes(mode: &str) -> bool {
    matches!(mode, "長方形" | "楕円" | "多角形")
}
pub(super) struct Drag {
    layer: u64,
    start: XY,
    last: XY,
    lines: Vec<Line>,
    action: Action,
    snap: Option<arrange::Snap>,
    toggle: Option<(u64, u64)>,
}
enum Action {
    Draw,
    Move(Option<(usize, usize)>),
    Erase,
}
fn group(l: &Layer) -> Option<&Value> {
    l.values
        .get("drawing_group")
        .filter(|v| matches!(v,Value::Text(s) if !s.is_empty()))
}
fn line_width(ui: &mut Ui, width: &mut f64) -> bool {
    ui.add(crate::ui::widgets::number(
        "線幅",
        DragValue::new(width).prefix("線幅 ").range(0.0..=300.),
    ))
    .changed()
}

pub(super) fn animated_layer(layer: &Layer) -> bool {
    // つないだ場面の長さは、キャンバスの帯で変える。
    !layer.is_cut() && (layer.values.contains_key("start") || layer.values.contains_key("frames"))
}

fn over_animation(p: &theo_core::Project, index: usize) -> bool {
    let layer = &p.layers()[index];
    if p.reel_of(layer).is_some() {
        return false;
    }
    (animated_layer(layer)
        || matches!(layer.content, Content::Vector(_))
        || layer.content == Content::Raster
            && layer.dot_size(p.size()).is_none()
            && !layer.values.contains_key("text")
            && !geo::moving(layer))
        && p.layers()[..=index]
            .iter()
            .any(|l| l.stage == layer.stage && p.reel_of(l).is_none() && animated_layer(l))
}

pub(super) fn vector(l: &Layer) -> Option<&Vec<Line>> {
    if let Content::Vector(v) = &l.content {
        Some(v)
    } else {
        None
    }
}

struct Detail {
    key: (u64, u64, Rect, Rect, f32),
    texture: TextureHandle,
}
impl Doc {
    pub(super) fn sample_art(&mut self, x: u32, y: u32) {
        let p = self.editor.project();
        if p.layers()
            .iter()
            .any(|l| l.visible && matches!(l.content, Content::Image | Content::Text))
        {
            self.state.drawing.sample_at = Some((x, y));
        } else if let Some(rgb) = p.sample(x, y) {
            self.use_sample(rgb);
        }
    }

    pub(super) fn finish_sample(&mut self, gpu: Option<&Gpu>, ctx: &Context) {
        if let Some((x, y)) = self.state.drawing.sample_at.take()
            && let Some(g) = gpu
        {
            let p = self.editor.project();
            let (w, h) = p.size();
            if x < w && y < h {
                let Some(result) = g.renderer.try_frame(p, p.workspace.time) else {
                    self.state.drawing.sample_at = Some((x, y));
                    ctx.request_repaint();
                    return;
                };
                match result {
                    Ok(frame) => {
                        let i = 4 * (y as usize * w as usize + x as usize);
                        if frame[i + 3] != 0 {
                            self.use_sample([frame[i], frame[i + 1], frame[i + 2]]);
                        }
                    }
                    Err(_) => self.error = "色を拾えませんでした。".into(),
                }
            }
        }
    }

    fn use_sample(&mut self, rgb: [u8; 3]) {
        self.editor.workspace().brush.color = rgb;
        if self.state.drawing.mode == "sample_color" {
            self.state.drawing.mode = "";
        }
    }

    pub(super) fn drawing_detail(&mut self, painter: &Painter, image: Rect, revision: u64) -> bool {
        let scale = painter.ctx().pixels_per_point();
        let p = self.editor.project();
        let zoom = image.width() * scale / p.size().0 as f32;
        let clip = image.intersect(painter.clip_rect());
        if p.layers().iter().any(theo_core::sparks::enabled)
            || p.screen_layout().ok().flatten().is_some()
            || p.layers().iter().any(geo::moving)
            || p.layers()
                .iter()
                .any(|l| l.values.contains_key("followView") || l.values.contains_key("followRest"))
            || p.items(Kind::Paint).next().is_some()
            || self.previewing()
            || self.editing_letters()
            || zoom <= 1.001
            || self.painting
            || !clip.is_positive()
            || !p.layers().iter().any(|l| vector(l).is_some())
        {
            self.state.drawing.detail = None;
            return false;
        }
        let key = (revision, p.workspace.time.to_bits(), image, clip, scale);
        if self
            .state
            .drawing
            .detail
            .as_ref()
            .is_none_or(|d| d.key != key)
        {
            let offset = (clip.min - image.min) * scale;
            let size = (clip.size() * scale).round();
            let [w, h] = [size.x as u32, size.y as u32];
            if w == 0 || h == 0 {
                return false;
            }
            let Some(pixels) =
                geo::magnify(p, [offset.x as f64, offset.y as f64], zoom as f64, w, h)
            else {
                return false;
            };
            let img =
                ColorImage::from_rgba_unmultiplied([w as usize, h as usize], pixels.as_flattened());
            self.state.drawing.detail = Some(Detail {
                key,
                texture: painter
                    .ctx()
                    .load_texture("drawing_detail", img, TextureOptions::NEAREST),
            });
        }
        let texture = &self.state.drawing.detail.as_ref().unwrap().texture;
        painter.image(
            texture.id(),
            clip,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
        true
    }
}

impl Doc {
    pub(super) fn draw_tool(&mut self, mode: &'static str) {
        self.tool(Key::B);
        self.state.drawing.mode = mode;
    }
    fn new_vector(&mut self, lines: Vec<Line>) {
        let i = self.selected_index();
        let p = self.editor.project();
        let l = Layer::screen(
            p.next_id(Kind::Layer).1,
            p.layers()[i].stage,
            "線と形".into(),
            Content::Vector(lines),
        );
        let ops = if matches!(&l.content, Content::Vector(v) if v.is_empty()) {
            vec![Op::Layer(Box::new(l), i + 1)]
        } else {
            let old = &p.layers()[i];
            if p.reel_of(old).is_some() && old.content == Content::Raster && !p.reusable_drawing(i)
            {
                return self.ink_picture(l);
            }
            p.drawing_ops(l, i + 1)
        };
        self.apply_ops(ops);
    }
    pub(super) fn duplicate_drawing(&mut self, linked: bool) {
        if self.duplicate_reel() {
            return;
        }
        let i = self.selected_index();
        let p = self.editor.project();
        let source = &p.layers()[i];
        let mut copy = source.clone();
        copy.id = p.next_id(Kind::Layer).1;
        let copy_id = copy.uid();
        copy.name.push_str(" コピー");
        let mut ops = vec![];
        if linked {
            let id = group(source)
                .cloned()
                .unwrap_or_else(|| Value::Text(copy.id.to_string()));
            copy.values.insert("drawing_group".into(), id.clone());
            ops.push(Op::Set(source.uid().at("drawing_group"), id));
        } else {
            copy.values.remove("drawing_group");
        }
        if copy.content == Content::Raster {
            copy.clear_pixels();
            let uid = copy.uid();
            ops.push(Op::Layer(Box::new(copy), i + 1));
            ops.push(Op::PatchTiles(uid, source.tiles().clone()));
        } else {
            ops.push(Op::Layer(Box::new(copy), i + 1));
        }
        if matches!(source.content, Content::Vector(_))
            || !render::effects::stack(p, source.uid()).is_empty()
        {
            let inputs = super::transfer::Inputs::capture(
                p,
                std::iter::empty(),
                std::slice::from_ref(source),
            );
            let mut ids = std::collections::HashMap::from([(source.uid(), copy_id)]);
            inputs.place(p, &mut ids, &mut ops);
            if let Some(Value::Ref(Some(rule))) = source.values.get("pattern")
                && let Some(&new) = ids.get(rule)
            {
                ops.push(Op::Set(copy_id.at("pattern"), Value::Ref(Some(new))));
            }
        }
        if let Some(item) = p
            .items(Kind::Paint)
            .find(|i| i.link("layer") == Some(source.uid()) && i.values.contains_key("view"))
        {
            let mut paint = item.clone();
            paint.id = p.next_id(Kind::Paint);
            paint
                .values
                .insert("layer".into(), Value::Ref(Some(copy_id)));
            ops.push(Op::Create(paint));
        }
        if source.values.contains_key("pivot.x") || source.values.contains_key("pivot.rotation") {
            for name in ["position.x", "position.y", "rotation", "scale.x", "scale.y"] {
                for k in p.keys(&source.uid().at(name)) {
                    let mut key = k.clone();
                    key.id = 0;
                    key.target = copy_id;
                    ops.push(Op::PutKey(key));
                }
            }
        }
        self.apply_ops(ops)
    }
    fn save_lines(&mut self, lines: Vec<Line>) {
        let layers = self.editor.project().layers();
        let current = &layers[self.selected_index()];
        let mut colors = std::collections::BTreeMap::new();
        for l in &lines {
            if l.style.stroke_name.is_empty() && l.style.fill_name.is_empty() {
                continue;
            }
            let old = vector(current).and_then(|v| v.iter().find(|s| s.id == l.id));
            if !l.style.stroke_name.is_empty()
                && old.is_none_or(|o| {
                    o.ink.color != l.ink.color || o.style.stroke_name != l.style.stroke_name
                })
            {
                colors.insert(l.style.stroke_name.clone(), l.ink.color);
            }
            if let Some(c) = l.fill
                && !l.style.fill_name.is_empty()
                && old.is_none_or(|o| o.fill != l.fill || o.style.fill_name != l.style.fill_name)
            {
                colors.insert(l.style.fill_name.clone(), c);
            }
        }
        let mut ops = vec![];
        for layer in layers {
            let Some(old) = vector(layer) else { continue };
            let linked = layer.id == current.id
                || group(current).is_some() && group(current) == group(layer);
            if !linked && colors.is_empty() {
                continue;
            }
            let mut next = if linked { lines.clone() } else { old.clone() };
            for line in &mut next {
                if let Some(c) = colors.get(&line.style.stroke_name) {
                    line.ink.color = *c
                }
                if line.fill.is_some()
                    && let Some(c) = colors.get(&line.style.fill_name)
                {
                    line.fill = Some(*c)
                }
            }
            if *old != next {
                ops.push(Op::Lines(layer.uid(), next))
            }
        }
        if !ops.is_empty() {
            self.apply_ops(ops)
        }
    }
    pub(super) fn add_drawing_layer(&mut self, vector: bool) {
        self.insert_drawing_layer(vector, false);
    }
    pub(super) fn new_paint_layer(&mut self, light: bool) {
        if light || self.screen_id() == "scene" {
            self.insert_drawing_layer(false, light);
        } else {
            self.add_layer();
        }
    }
    fn insert_drawing_layer(&mut self, vector: bool, light: bool) {
        let p = self.editor.project();
        let old = p.workspace.selected;
        let count = p.layers().len();
        let scene = self.screen_id() == "scene";
        let objects = scene.then(|| self.state.selection.clone());
        // 物を選んでも、直前に描いた層が3Dの下に残っていることがある。
        if scene
            && let Some(layer) = p.layers()[self.selected_index()..]
                .iter()
                .find(|l| l.stage == p.selected_stage() && l.content == Content::Scene3D)
        {
            self.editor.workspace().selected = layer.id;
        }
        if vector {
            self.new_vector(vec![]);
        } else if light {
            let p = self.editor.project();
            let i = self.selected_index();
            let mut layer = Layer::screen(
                p.next_id(Kind::Layer).1,
                p.layers()[i].stage,
                "光".into(),
                Content::Raster,
            );
            layer.blend = theo_core::Blend::Add;
            self.apply_ops(vec![Op::Layer(Box::new(layer), i + 1)]);
            self.reveal = true;
        } else {
            self.add_layer();
        }
        if self.editor.project().layers().len() == count {
            self.editor.workspace().selected = old;
            return;
        }
        if let Some(objects) = objects {
            self.state.scene.previous = objects;
        }
        self.state.screen = None;
        self.state.selection.clear();
        self.tool(Key::B);
    }
    pub(super) fn layer_add_menu(&mut self, ui: &mut Ui) {
        ui.set_width(188.);
        let add = ui.button("レイヤーを追加");
        #[cfg(feature = "replay")]
        replay::mark("add", &add);
        if add.clicked() {
            self.new_paint_layer(false);
            ui.close();
        }
        if ui.button("加算のレイヤーを追加").clicked() {
            self.new_paint_layer(true);
            ui.close();
        }
        let is_vec = vector(&self.editor.project().layers()[self.selected_index()]).is_some();
        if ui
            .button(if is_vec {
                "＋ 筆で描く"
            } else {
                "＋ 線と形のレイヤー"
            })
            .clicked()
        {
            self.add_drawing_layer(!is_vec);
            ui.close();
        }
        self.panel_menu(ui);
        self.spark_menu(ui);
        self.place_photo_button(ui);
        self.part_add(ui);
        self.cel_add(ui);
    }
    pub(super) fn layer_shortcuts(&mut self, ui: &mut Ui) {
        use super::doc::layers::{Icon, icon};
        if self.screen_id() == "scene" && !super::scene::roots(self).is_empty() {
            for (kind, title, key) in [
                (Icon::Duplicate, "物を複製", "duplicate"),
                (Icon::Trash, "物を削除", "delete"),
            ] {
                let hint = bindings::hint(ui.ctx(), title, key);
                if icon(ui, kind, &hint, true).clicked() {
                    super::scene::copies(self, key == "delete");
                }
            }
            return;
        }
        let layer = &self.editor.project().layers()[self.selected_index()];
        let can_copy =
            layer.content == Content::Raster || vector(layer).is_some() || layer.is_reel();
        let can_delete = self.editor.project().layers().len() > 1;
        if icon(ui, Icon::Duplicate, "選んだレイヤーを複製", can_copy).clicked() && can_copy
        {
            self.duplicate_drawing(false);
        }
        if icon(ui, Icon::Trash, "選んだレイヤーを削除", can_delete).clicked() && can_delete
        {
            self.edit(Edit::Delete);
        }
    }
    pub(super) fn layer_choices(&self, out: &mut commands::Choices) {
        arrange::choices(self, out);
        if self.can_join() {
            out.run(
                "キャンバスを順につなぐ",
                "カット 場面 シーン 編集 一本の映像 結合",
                |d| d.join(),
            );
        }
        let layer = &self.editor.project().layers()[self.selected_index()];
        let id = layer.uid();
        let raster = layer.content == Content::Raster;
        if let Some(source) = layer
            .extra
            .get("psdSource")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            && let Some(group) = layer.extra.get("psdGroup").and_then(|v| v.as_u64())
        {
            let path = PathBuf::from(source);
            out.selected("読み直す", "PSD 再読込", move |d| {
                d.import_psd(path, Some(group))
            });
        }
        if raster || vector(layer).is_some() {
            out.selected(
                "複製",
                "選んだレイヤーを複製 層 コピー duplicate",
                |d| d.duplicate_drawing(false),
            );
            if group(layer).is_some() {
                out.selected("切り離す", "リンク解除 unlink", move |d| {
                    d.apply_ops(vec![Op::Set(
                        id.at("drawing_group"),
                        Value::Text(String::new()),
                    )])
                });
            } else if !(raster && layer.values.contains_key("text")) {
                out.selected(
                    "一緒に直す複製",
                    "linked duplicate リンク複製",
                    |d| d.duplicate_drawing(true),
                );
            }
        }
    }
    pub(super) fn layer_actions(&mut self, ui: &mut Ui) {
        if ui.button("名前を変える").clicked() {
            self.rename_layer();
            ui.close();
        }
        crate::ui::scene::effect_menu(self, ui);
        if self.follow_menu(ui) || self.sequence_menu(ui) {
            return;
        }
        let layer = &self.editor.project().layers()[self.selected_index()];
        let id = layer.id;
        let delete =
            (self.editor.project().layers().len() > 1).then(|| format!("『{}』を削除", layer.name));
        let mut choices = commands::Choices::default();
        self.layer_choices(&mut choices);
        let align = choices.split(|name| name.ends_with("そろえる") || name.ends_with("等間隔"));
        choices
            .split(|name| name.ends_with("複製"))
            .buttons(self, ui);
        choices.buttons(self, ui);
        if !align.is_empty() {
            ui.menu_button("そろえる", |ui| align.buttons(self, ui));
        }
        super::nodes::button(self, ui, theo_core::Id(Kind::Layer, id).at("opacity"));
        self.reattach_button(ui);
        if ui.button(ASK_LAYER).clicked() {
            self.state.compare.ask.open = true;
            ui.close();
        }
        if let Some(label) = delete {
            ui.separator();
            if ui.button(label).clicked() {
                self.edit(Edit::Delete);
                ui.close();
            }
        }
    }
    pub(super) fn editing_line(&self) -> bool {
        let layer = &self.editor.project().layers()[self.selected_index()];
        !self.state.drawing.mode.is_empty()
            && self.state.drawing.mode != "gradient"
            && self.state.drawing.selected.is_some_and(|(l, n)| {
                l == layer.id
                    && vector(layer).is_some_and(|lines| lines.iter().any(|item| item.id == n))
            })
    }
    pub(super) fn selected_face_settings(&mut self, ui: &mut Ui) -> bool {
        self.state
            .drawing
            .surface
            .object
            .is_some_and(|id| self.state.selection.as_slice() == [id])
            && self.face_properties(ui)
    }
    pub(super) fn drawing_properties(&mut self, ui: &mut Ui) -> bool {
        if self.face_properties(ui) {
            return true;
        }
        if self.entering_title() {
            self.letter_settings(ui);
            return true;
        }
        let layer = &self.displayed().layers()[self.displayed_index()];
        if layer.is_gradient() {
            let id = layer.uid();
            ScrollArea::vertical()
                .id_salt("gradient")
                .show(ui, |ui| self.gradient_settings(ui, id));
            return true;
        }
        if matches!(layer.content, Content::Image | Content::Text) {
            self.letter_settings(ui);
            return true;
        }
        let id = layer.id;
        let Some(_) = vector(layer) else {
            return false;
        };
        if self.displayed().workspace.brush.erase {
            ui.horizontal_wrapped(|ui| {
                for (m, label) in [
                    (Erase::Whole, "一本"),
                    (Erase::Crossing, "交点まで"),
                    (Erase::Touch, "なぞった所"),
                ] {
                    ui.choose(&mut self.state.drawing.erase, m, label);
                }
            });
            return true;
        }
        if self.editing_line() {
            ScrollArea::vertical()
                .id_salt("shape_settings")
                .show(ui, |ui| self.shape_settings(ui, id));
            return true;
        }
        false
    }
    fn change_line(&mut self, change: impl FnOnce(&mut Line), delta: isize) {
        let Some((layer_id, line_id)) = self.state.drawing.selected else {
            return;
        };
        let layer = &self.editor.project().layers()[self.selected_index()];
        if layer.id != layer_id || layer.fixed {
            return;
        }
        let Some(lines) = vector(layer) else { return };
        let Some(n) = lines.iter().position(|l| l.id == line_id) else {
            return;
        };
        let Some(dest) = n.checked_add_signed(delta).filter(|&i| i < lines.len()) else {
            return;
        };
        let mut next = lines.clone();
        change(&mut next[n]);
        next.swap(n, dest);
        self.save_lines(next);
    }
    pub(super) fn shape_choices(&self, out: &mut commands::Choices) {
        if self.editing_line() && self.state.drawing.mode != "囲む" {
            out.selected("次の線の色と太さ", "線幅", |d| {
                d.state.drawing.selected = None;
                d.show_pane(doc::Tab::Settings);
            });
        }
        let Some((layer_id, line_id)) = self.state.drawing.selected else {
            return;
        };
        let p = self.editor.project();
        let layer = &p.layers()[self.selected_index()];
        if layer.id != layer_id || layer.fixed {
            return;
        }
        let Some(lines) = vector(layer) else { return };
        let Some(n) = lines.iter().position(|l| l.id == line_id) else {
            return;
        };
        let l = &lines[n];
        if l.points.is_empty() {
            return;
        }
        for (name, delta) in [("背面へ", -1), ("前面へ", 1)] {
            if n.checked_add_signed(delta).is_some_and(|i| i < lines.len()) {
                out.selected(name, "図形 order", move |d| d.change_line(|_| {}, delta));
            }
        }
        if l.closed {
            out.selected("くり抜く", "cut", |d| {
                d.change_line(
                    |l| {
                        l.style.cut = !l.style.cut;
                        l.style.unite = false;
                    },
                    0,
                )
            });
            if n > 0 && lines[n - 1].closed && !lines[n - 1].style.cut {
                out.selected("下の形と一色に合成", "unite", |d| {
                    d.change_line(
                        |l| {
                            l.style.unite = !l.style.unite;
                            l.style.cut = false;
                        },
                        0,
                    )
                });
            }
        }
        let [lo, hi] = geo::bounds(&l.points);
        let size = geo::sub(hi, lo);
        for (i, name) in ["幅", "高さ", "角丸", "線幅"].into_iter().enumerate() {
            if (i < 2 && size[i] <= 0.)
                || (i == 2 && l.style.rectangle.is_none())
                || (i == 3 && (l.style.cut || l.style.unite))
            {
                continue;
            }
            out.edit(&format!("図形の{name}"), "shape", move |d, ui, focus| {
                let layer = &d.editor.project().layers()[d.selected_index()];
                let Some(l) =
                    vector(layer).and_then(|lines| lines.iter().find(|l| l.id == line_id))
                else {
                    return;
                };
                let [lo, hi] = geo::bounds(&l.points);
                let mut size = geo::sub(hi, lo);
                let mut v = match i {
                    0 | 1 => size[i],
                    2 => l.style.rectangle.unwrap_or_default(),
                    _ => l.points[0].width,
                };
                let min = if i < 2 { 0.1 } else { 0. };
                let max = if i == 3 { 300. } else { 65536. };
                let r = ui.add(
                    DragValue::new(&mut v)
                        .prefix(name)
                        .range(min..=max)
                        .update_while_editing(false),
                );
                if focus {
                    r.request_focus()
                }
                if r.changed() {
                    d.change_line(
                        |l| match i {
                            0 | 1 => {
                                size[i] = v;
                                resize_line(l, size, false);
                            }
                            2 => {
                                l.style.rectangle = Some(v);
                                resize_line(l, size, true);
                            }
                            _ => {
                                for pt in &mut l.points {
                                    pt.width = v;
                                }
                            }
                        },
                        0,
                    )
                }
            });
        }
        if !l.style.cut && !l.style.unite {
            out.selected("四角い筆で描く", "square", |d| {
                d.change_line(|l| l.style.square = !l.style.square, 0)
            });
            let [r, g, b] = p.workspace.brush.color;
            if l.closed {
                let color = p
                    .layers()
                    .iter()
                    .filter_map(vector)
                    .flatten()
                    .filter(|item| {
                        !item.style.fill_name.is_empty()
                            && item.style.fill_name == l.style.fill_name
                    })
                    .filter_map(|item| item.fill)
                    .next_back()
                    .unwrap_or([r, g, b, 255]);
                out.selected("塗り", "図形 fill", move |d| {
                    d.change_line(|l| l.fill = l.fill.is_none().then_some(color), 0)
                });
            }
            for (fill, name) in [(false, "線"), (true, "塗り")] {
                if fill && l.fill.is_none() {
                    continue;
                }
                out.selected(&format!("{name}を描画色に"), "color", move |d| {
                    d.change_line(
                        |l| {
                            let c = if fill {
                                l.fill.as_mut().unwrap()
                            } else {
                                &mut l.ink.color
                            };
                            c[..3].copy_from_slice(&[r, g, b]);
                        },
                        0,
                    )
                });
            }
        }
    }
    pub(super) fn line_controls(&mut self, ui: &mut Ui) {
        let Some((_, id)) = self.state.drawing.selected else {
            return;
        };
        let layer = &self.editor.project().layers()[self.selected_index()];
        let Some(lines) = vector(layer) else { return };
        let Some(n) = lines.iter().position(|l| l.id == id) else {
            return;
        };
        let line = &lines[n];
        if line.style.cut || line.style.unite || line.points.is_empty() {
            return;
        }
        ui.label("線");
        let mut color = line.ink.color;
        crate::ui::widgets::swatch(ui, "線の色", &mut color);
        let mut width = line.points[0].width;
        let resized = line_width(ui, &mut width);
        let mut fill = line.fill;
        if line.closed {
            let mut on = fill.is_some();
            if ui.checkbox(&mut on, "塗り").changed() {
                fill = on.then_some(color);
            }
            if let Some(c) = &mut fill {
                let plain = c[..3] == color[..3];
                // 線と塗りが同じ色の形は、一つの色として変える。
                if widgets::swatch(ui, "塗りの色", c).changed() && plain {
                    color[..3].copy_from_slice(&c[..3]);
                }
            }
        }
        if resized || color != line.ink.color || fill != line.fill {
            let toggled = fill.is_some() != line.fill.is_some();
            // 最後に決めた色を、次に描く色にする。
            let picked = if color != line.ink.color {
                Some(color)
            } else {
                fill.filter(|_| fill != line.fill && !toggled)
            };
            let mut next = lines.clone();
            next[n].ink.color = color;
            next[n].fill = fill;
            if resized {
                for point in &mut next[n].points {
                    point.width = width;
                }
            }
            self.save_lines(next);
            if toggled {
                self.state.drawing.hollow = fill.is_none();
            }
            if let Some([r, g, b, _]) = picked {
                self.editor.workspace().brush.color = [r, g, b];
            }
        }
    }

    fn shape_settings(&mut self, ui: &mut Ui, id: u64) {
        let Some((layer_id, line_id)) = self.state.drawing.selected else {
            return;
        };
        if id != layer_id {
            return;
        }
        let p = self.editor.project();
        let Some(lines) = vector(&p.layers()[self.selected_index()]) else {
            return;
        };
        let Some(n) = lines.iter().position(|l| l.id == line_id) else {
            return;
        };
        if lines[n].points.is_empty() {
            return;
        }
        let mut l = lines[n].clone();
        let had_fill = l.fill.is_some();
        let mut order = n;
        let brush = p.workspace.brush.color;
        let mut palette = std::collections::BTreeMap::new();
        for item in p.layers().iter().filter_map(vector).flatten() {
            if !item.style.stroke_name.is_empty() {
                palette.insert(&item.style.stroke_name, item.ink.color);
            }
            if let Some(c) = item.fill
                && !item.style.fill_name.is_empty()
            {
                palette.insert(&item.style.fill_name, c);
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(n > 0, Button::new("背面へ")).clicked() {
                order -= 1
            }
            if ui
                .add_enabled(n + 1 < lines.len(), Button::new("前面へ"))
                .clicked()
            {
                order += 1
            }
        });
        if l.closed {
            let cut = widgets::toggle(ui, "くり抜く", &mut l.style.cut);
            #[cfg(feature = "replay")]
            replay::mark("くり抜く", &cut);
            if cut.changed() {
                l.style.unite = false
            }
            if n > 0
                && lines[n - 1].closed
                && !lines[n - 1].style.cut
                && widgets::toggle(ui, "下の形と一色に合成", &mut l.style.unite).changed()
            {
                l.style.cut = false
            }
        }
        let [lo, hi] = geo::bounds(&l.points);
        let size = geo::sub(hi, lo);
        let mut new_size = size;
        for (i, label) in ["幅", "高さ"].into_iter().enumerate() {
            if size[i] > 0. {
                widgets::setting(ui, label, |ui, _| {
                    ui.add(widgets::number(
                        label,
                        DragValue::new(&mut new_size[i]).range(0.1..=65536.),
                    ));
                });
            }
        }
        if let Some(r) = &mut l.style.rectangle {
            widgets::setting(ui, "角丸", |ui, _| {
                ui.add(widgets::number(
                    "角丸",
                    DragValue::new(r).range(0.0..=65536.),
                ));
            });
        }
        let rounded = lines[n].style.rectangle != l.style.rectangle;
        resize_line(&mut l, new_size, rounded);
        if !l.style.cut && !l.style.unite {
            {
                widgets::toggle(ui, "角ばった線", &mut l.style.square);
                if l.closed {
                    let mut fill = l.fill.is_some();
                    let filled = widgets::toggle(ui, "塗り", &mut fill);
                    #[cfg(feature = "replay")]
                    replay::mark("塗り", &filled);
                    if filled.changed() {
                        l.fill = fill.then(|| {
                            palette
                                .get(&l.style.fill_name)
                                .copied()
                                .unwrap_or([brush[0], brush[1], brush[2], 255])
                        });
                    }
                }
            }
            let color = |ui: &mut Ui, label: &str, c: &mut [u8; 4], name: &mut String| {
                widgets::setting(ui, label, |ui, _| {
                    if label == "塗り" {
                        widgets::swatch(ui, label, c);
                    }
                    if ui.button("描画色を使う").clicked() {
                        c[..3].copy_from_slice(&brush)
                    }
                    if ui
                        .add(
                            TextEdit::singleline(name)
                                .desired_width(96.)
                                .hint_text("色の名前"),
                        )
                        .changed()
                        && let Some(v) = palette.get(name)
                    {
                        *c = *v
                    }
                });
            };
            color(ui, "線", &mut l.ink.color, &mut l.style.stroke_name);
            if let Some(c) = &mut l.fill {
                let old = *c;
                color(ui, "塗り", c, &mut l.style.fill_name);
                if *c != old && old[..3] == l.ink.color[..3] && l.style.stroke_name.is_empty() {
                    l.ink.color[..3].copy_from_slice(&c[..3]);
                }
            }
        }
        if l != lines[n] || order != n {
            let mut next = lines.clone();
            next[n] = l;
            let filled = next[n].fill.is_some();
            next.swap(n, order);
            self.save_lines(next);
            if filled != had_fill {
                self.state.drawing.hollow = !filled;
            }
        }
    }

    pub(super) fn draw_input(
        &mut self,
        painter: &Painter,
        image: Rect,
        pos: Pos2,
        pressed: bool,
        down: bool,
        (pressure, map): (
            Option<f32>,
            Option<&render::scene::surface::follow::Projection>,
        ),
    ) -> bool {
        if self.state.drawing.mode == "follow" {
            if pressed {
                let xy = self.follow_xy(image, pos);
                let id = self.editor.project().workspace.selected;
                match self.follow_at(id, xy, None) {
                    Ok(()) => self.draw_tool("選択"),
                    Err(e) => self.error = e,
                }
            }
            return true;
        }
        if matches!(self.state.drawing.mode, "surface" | "pin" | "reattach") {
            if pressed {
                let zoom = image.width() / self.editor.project().size().0 as f32;
                let source = self.state.compare.view.mode().point(image, pos);
                let xy = <[f32; 2]>::from((source - image.min) / zoom).map(f64::from);
                let painting = self.state.drawing.mode == "surface";
                match self.attach_point(xy) {
                    Ok(()) if painting => return false,
                    Ok(()) => {}
                    Err(e) => self.error = e,
                }
            }
            return true;
        }
        if pressed {
            let p = self.editor.project();
            if self.state.drawing.mode == "選択" {
                let zoom = image.width() / p.size().0 as f32;
                let source = self.state.compare.view.mode().point(image, pos);
                let xy = <[f32; 2]>::from((source - image.min) / zoom).map(f64::from);
                let part = p.layers().iter().rev().find(|l| {
                    l.stage == p.selected_stage()
                        && l.visible
                        && l.values.contains_key("mechanism")
                        && vector(l).is_some_and(|lines| {
                            let lines =
                                geo::at_frame(lines, geo::frame_number(p, p.workspace.time));
                            render::scene::surface::follow::projection(p, l).is_some_and(|m| {
                                m.visible(xy)
                                    && geo::pixel(&lines, geo::pose(p, l, None).local(m.local(xy)))
                                        [3]
                                        > 0
                            })
                        })
                });
                if let Some(l) = part
                    && geo::base(p, &p.layers()[self.selected_index()]).id != l.id
                {
                    let selected = l.id;
                    self.editor.workspace().selected = selected;
                    self.reveal = true;
                    return true;
                }
            }
            let id = theo_core::Id(Kind::Layer, p.workspace.selected);
            let paint = p
                .items(Kind::Paint)
                .find(|i| i.link("layer") == Some(id) && i.values.contains_key("view"))
                .cloned();
            if let Some(item) = paint {
                if item.values.get("detached") == Some(&Value::Bool(true)) {
                    self.error = "絵を付け直す立体を選んでください。".into();
                    return true;
                }
                if !render::scene::surface::same_view(p, &item) {
                    if item.values.contains_key("pin")
                        || p.workspace.brush.erase
                        || !self.state.drawing.mode.is_empty()
                        || p.layers()[self.selected_index()].fixed
                        || !p.layers()[self.selected_index()].visible
                    {
                        self.error = "描いた向きに戻すか、絵を付け直してください。".into();
                        return true;
                    }
                    let zoom = image.width() / p.size().0 as f32;
                    let source = self.state.compare.view.mode().point(image, pos);
                    let xy = <[f32; 2]>::from((source - image.min) / zoom).map(f64::from);
                    if let Err(e) = self.attach_point(xy) {
                        self.error = e;
                        return true;
                    }
                }
            }
        }
        let Some(map) = map else {
            return true;
        };
        if self.region_input(painter, image, pos, pressed, down, map) {
            return true;
        }
        let project = self.editor.project();
        let index = self.selected_index();
        let layer = &project.layers()[index];
        let frame = geo::frame_number(project, project.workspace.time);
        let animated = over_animation(project, index);
        let overlay = animated
            && self.state.drawing.mode != "grid"
            && self.state.drawing.edit_cel != Some(layer.id)
            && !project.workspace.brush.erase
            && self.editor.selection.is_none()
            && matches!(layer.content, Content::Image | Content::Raster);
        if pressed
            && !overlay
            && (matches!(layer.content, Content::Image | Content::Text)
                || theo_core::sparks::enabled(layer))
            && matches!(self.state.drawing.mode, "" | "grid")
        {
            if project.workspace.brush.erase {
                self.error = "線を描いたレイヤーを選んでください。".into();
                return true;
            }
            self.add_layer();
            return false;
        }
        if pressed
            && layer.values.contains_key("text")
            && layer.content == Content::Raster
            && matches!(self.state.drawing.mode, "" | "grid")
        {
            if project.workspace.brush.erase {
                self.error = "「文字を直す」を選んでください。".into();
                return true;
            }
            self.add_layer();
            return false;
        }
        if self.state.drawing.mode == "選択"
            && matches!(layer.content, Content::Raster | Content::Shape)
            && !map.attached()
            && !layer.fixed
            && layer.visible
            && self.editor.selection.is_none()
        {
            let zoom = image.width() / project.size().0 as f32;
            let pointer = (pos - image.min) / zoom;
            if pressed
                && let Some(snap) =
                    arrange::Snap::new(project, layer, self.state.compare.view.guides, None)
                && snap.rect.contains(pointer.to_pos2())
            {
                self.state.drawing.moving = Some((layer.id, pointer, snap));
            }
            if let Some((id, start, snap)) = &self.state.drawing.moving
                && *id == layer.id
            {
                let delta = snap.offset(painter, image, zoom, pointer - *start);
                if !down {
                    self.state.drawing.moving = None;
                }
                arrange::drag(self, index, delta, down);
            }
            return true;
        }
        let brush = &project.workspace.brush;
        let lines = vector(layer);
        let state = &mut self.state.drawing;
        let mode = state.mode;
        if pressed
            && matches!(mode, "" | "grid")
            && !brush.erase
            && lines.is_some_and(|v| v.is_empty())
            && !animated
            && project.reusable_drawing(index)
        {
            return false;
        }
        if mode == "grid" {
            if (lines.is_some() || layer.content == Content::Scene3D) && pressed {
                self.add_layer()
            }
            return false;
        }
        if !overlay && mode.is_empty() && lines.is_none() && layer.content != Content::Scene3D {
            return false;
        }
        let zoom = image.width() / project.size().0 as f32;
        let view = self.state.compare.view.mode();
        let xy = <[f32; 2]>::from((view.point(image, pos) - image.min) / zoom).map(f64::from);
        let pose = geo::pose(project, layer, None);
        let visible = map.visible(xy);
        let xy = pose.local(map.local(xy));
        let screen = |p: XY| {
            let p = map.screen(pose.screen(p));
            view.point(image, image.min + vec2(p[0] as f32, p[1] as f32) * zoom)
        };
        let shown_lines = state
            .drag
            .as_ref()
            .filter(|d| d.layer == layer.id)
            .map(|d| &d.lines)
            .or(lines);
        let selected = state.selected.and_then(|(id, n)| {
            shown_lines?
                .iter()
                .find(|l| id == layer.id && l.id == n && l.style.frame.is_none_or(|f| f == frame))
        });
        let ask = &self.state.compare.ask;
        if ask.open
            && !ask.whole
            && self.editor.selection.is_none()
            && let Some(line) = selected
        {
            let points: Vec<_> = geo::flatten(line).iter().map(|p| screen(p.xy)).collect();
            painter.add(Shape::line(points.clone(), Stroke::new(3., Color32::BLACK)));
            painter.add(Shape::line(points, Stroke::new(1., WHITE)));
        }
        if mode == "選択"
            && let Some(lines) = lines
        {
            for line in lines.iter().filter(|l| {
                state.also_selected.contains(&(layer.id, l.id))
                    && l.style.frame.is_none_or(|n| n == frame)
            }) {
                for pt in &line.points {
                    painter.circle_filled(screen(pt.xy), 4., WHITE);
                    painter.circle_stroke(screen(pt.xy), 4., Stroke::new(1.5, RED));
                }
            }
        }
        let mut handle = None;
        if mode == "選択"
            && let Some(l) = selected
        {
            for (i, pt) in l.points.iter().enumerate() {
                if !map.visible(map.screen(pose.screen(pt.xy))) {
                    continue;
                }
                let a = screen(pt.xy);
                for (j, v) in pt.handles.iter().enumerate() {
                    if *v == [0.; 2] {
                        continue;
                    }
                    if !map.visible(map.screen(pose.screen(geo::add(pt.xy, *v)))) {
                        continue;
                    }
                    let b = screen(geo::add(pt.xy, *v));
                    painter.line_segment([a, b], Stroke::new(1., RED));
                    painter.circle_filled(b, 3., RED);
                    if b.distance(pos) < 7. {
                        handle = Some((i, j));
                    }
                }
                #[cfg(test)]
                painter
                    .ctx()
                    .data_mut(|data| data.insert_temp(Id::unique(("line-point", layer.id, i)), a));
                painter.circle_filled(a, 4., WHITE);
                painter.circle_stroke(a, 4., Stroke::new(1.5, RED));
                if a.distance(pos) < 7. {
                    handle = Some((i, 2));
                }
            }
        }
        if pressed {
            if !visible {
                return true;
            }
            if layer.content == Content::Scene3D && brush.erase {
                self.error = "線を描いたレイヤーを選んでください。".into();
                return true;
            }
            if layer.fixed || !layer.visible {
                self.error = "表示中で固定していないレイヤーを選んでください。".into();
                return true;
            }
            let mut list = lines.cloned().unwrap_or_default();
            let mut toggle = None;
            let action = if brush.erase {
                Action::Erase
            } else if mode == "選択" {
                let target = if handle.is_some() {
                    selected
                } else {
                    lines.and_then(|v| {
                        v.iter().rev().find(|l| {
                            l.style.frame.is_none_or(|f| f == frame)
                                && geo::hit(l, xy, 5. / zoom as f64)
                        })
                    })
                };
                if painter
                    .ctx()
                    .input(|i| i.modifiers.ctrl || i.modifiers.command)
                    && let Some(target) = target
                {
                    toggle = Some((layer.id, target.id));
                } else {
                    state.also_selected.clear();
                    state.selected = target.map(|l| (layer.id, l.id));
                }
                if target.is_none() {
                    return true;
                }
                Action::Move(handle)
            } else {
                let id = geo::line_ids(&list).next().unwrap();
                let [r, g, b] = brush.color;
                let mut line = Line {
                    id,
                    points: vec![geo::point(
                        xy,
                        brush.diameter as f64 * pressure.unwrap_or(1.) as f64,
                    )],
                    closed: closes(mode),
                    fill: (!state.hollow && closes(mode)).then_some([r, g, b, brush.opacity]),
                    ink: Ink {
                        version: 1,
                        tip: "round".into(),
                        image: None,
                        color: [r, g, b, brush.opacity],
                        spacing: 1.,
                        pressure: vec![],
                        scatter: 0.,
                        mix: 0.,
                        seed: 0,
                    },
                    style: Default::default(),
                };
                if mode == "長方形" {
                    line.style.rectangle = Some(0.)
                }
                if state.one_frame && (animated || list.iter().any(|l| l.style.frame.is_some())) {
                    line.style.frame = Some(frame);
                }
                list.push(line);
                Action::Draw
            };
            let snap = if matches!(action, Action::Move(None)) && !map.attached() {
                list.iter()
                    .find(|line| Some((layer.id, line.id)) == toggle.or(state.selected))
                    .and_then(|line| {
                        arrange::Snap::new(
                            project,
                            layer,
                            self.state.compare.view.guides,
                            Some(arrange::shape(line, pose)),
                        )
                    })
            } else {
                None
            };
            state.drag = Some(Drag {
                snap,
                toggle,
                layer: layer.id,
                start: xy,
                last: xy,
                lines: list,
                action,
            })
        }
        let Some(d) = state.drag.as_mut() else {
            return true;
        };
        if layer.id != d.layer {
            self.finish_vector();
            return true;
        }
        if let Some(key) = d.toggle {
            if xy == d.start {
                if !down {
                    if state.selected == Some(key) {
                        state.selected = state.also_selected.pop()
                    } else if state.also_selected.contains(&key) {
                        state.also_selected.retain(|k| *k != key)
                    } else if let Some(old) = state.selected.replace(key)
                        && old.0 == layer.id
                    {
                        state.also_selected.push(old)
                    }
                    state.drag = None;
                }
                return true;
            }
            state.selected = Some(key);
            state.also_selected.clear();
            d.toggle = None;
        }
        let xy = if let Some(snap) = &d.snap {
            let start = pose.screen(d.start);
            let delta = Vec2::from(geo::sub(pose.screen(xy), start).map(|v| v as f32));
            let offset = snap.offset(painter, image, zoom, delta);
            if offset == delta {
                xy
            } else {
                pose.local(geo::add(start, <[f32; 2]>::from(offset).map(f64::from)))
            }
        } else {
            xy
        };
        let delta = geo::sub(xy, d.last);
        let mut preview = None;
        match d.action {
            Action::Draw => {
                let l = d.lines.last_mut().unwrap();
                if mode.is_empty() {
                    if xy != d.last {
                        l.points.push(geo::point(
                            xy,
                            brush.diameter as f64 * pressure.unwrap_or(1.) as f64,
                        ));
                        geo::smooth_last_join(&mut l.points);
                    }
                } else {
                    l.points = geo::outline(mode, d.start, xy, brush.diameter as f64, 0.);
                }
                preview = Some(l);
            }
            Action::Move(part) => {
                if let Some(l) = d
                    .lines
                    .iter_mut()
                    .find(|l| Some((layer.id, l.id)) == state.selected)
                {
                    if let Some((i, j)) = part
                        && xy != d.last
                    {
                        l.style.rectangle = None;
                        let pt = &mut l.points[i];
                        if j == 2 {
                            pt.xy = if map.attached() {
                                xy
                            } else {
                                geo::add(pt.xy, delta)
                            }
                        } else {
                            pt.handles[j] = if map.attached() {
                                geo::sub(xy, pt.xy)
                            } else {
                                geo::add(pt.handles[j], delta)
                            }
                        }
                    } else {
                        for pt in &mut l.points {
                            pt.xy = geo::add(pt.xy, delta)
                        }
                    }
                    preview = Some(l);
                }
            }
            Action::Erase => {
                let r = brush.diameter as f64 / 2.;
                let steps = (geo::len(delta) / r.max(0.5)).ceil().clamp(1., 2048.) as usize;
                if pressed || xy != d.last {
                    for j in 1..=steps {
                        geo::erase_at(
                            &mut d.lines,
                            geo::add(d.last, delta.map(|x| x * j as f64 / steps as f64)),
                            r,
                            state.erase,
                            Some(frame),
                        )
                    }
                }
                painter.circle_stroke(pos, r as f32 * zoom, Stroke::new(1., RED));
            }
        }
        d.last = xy;
        if let Some(l) = preview {
            let [r, g, b, _] = l.ink.color;
            let points = geo::flatten(l).iter().map(|p| screen(p.xy)).collect();
            painter.add(Shape::line(
                points,
                Stroke::new(
                    (l.points[0].width as f32 * zoom).max(1.),
                    Color32::from_rgb(r, g, b),
                ),
            ));
        }
        if !down {
            self.finish_vector();
        }
        true
    }

    pub(super) fn finish_vector(&mut self) {
        let Some(d) = self.state.drawing.drag.take() else {
            return;
        };
        if matches!(d.action, Action::Draw)
            && !self.state.drawing.mode.is_empty()
            && d.start == d.last
        {
            return;
        }
        if matches!(d.action, Action::Move(None))
            && d.layer == self.editor.project().workspace.selected
        {
            let p = self.editor.project();
            let pose = geo::pose(p, &p.layers()[self.selected_index()], None);
            let by = geo::sub(pose.screen(d.last), pose.screen(d.start));
            if by != [0.; 2] && self.record_shape_move(by) {
                return;
            }
        }
        let Some(layer) = self
            .editor
            .project()
            .layers()
            .iter()
            .find(|l| l.id == d.layer)
        else {
            return;
        };
        let existing = vector(layer).is_some();
        let previous = self.editor.project().workspace.selected;
        self.editor.workspace().selected = d.layer;
        let selected = matches!(d.action, Action::Draw).then(|| d.lines.last().unwrap().id);
        if existing {
            self.save_lines(d.lines)
        } else {
            self.new_vector(d.lines)
        }
        if let Some(id) = selected {
            // 描いた形の設定を、色の欄で隠さない。
            self.color_open = false;
            self.state.drawing.also_selected.clear();
            self.state.drawing.selected = Some((self.editor.project().workspace.selected, id))
        }
        if previous != d.layer {
            self.editor.workspace().selected = previous;
        }
    }
}

impl State {
    pub(super) fn window_open(&self) -> bool {
        self.show_brushes || self.caption.is_some() || self.sheet.is_some()
    }
}

pub(super) const ASK_LAYER: &str = "このレイヤーの案を頼む";

fn resize_line(l: &mut Line, new_size: [f64; 2], rounded: bool) {
    let [lo, hi] = geo::bounds(&l.points);
    let size = geo::sub(hi, lo);
    if let Some(r) = l.style.rectangle
        && (rounded || size != new_size)
    {
        l.points = geo::outline("長方形", lo, geo::add(lo, new_size), l.points[0].width, r)
    } else if size != new_size {
        for pt in &mut l.points {
            for i in 0..2 {
                if size[i] > 0. {
                    let k = new_size[i] / size[i];
                    pt.xy[i] = lo[i] + (pt.xy[i] - lo[i]) * k;
                    for h in &mut pt.handles {
                        h[i] *= k
                    }
                }
            }
        }
    }
}

#[cfg(test)]
pub(super) use brushes::setting_names;
