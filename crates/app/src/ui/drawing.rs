use super::*;
mod canal;
mod parts;
pub(super) fn register(r: &mut Registry) {
    r.sample(registry::Sample {
        name: "潮見の水路",
        build: canal::build,
    });
    for (id, name, key, aliases, activate) in [
        (
            "brush",
            "ブラシ",
            Key::B,
            "筆 brush",
            (|d: &mut Doc| d.tool(Key::B)) as registry::Run,
        ),
        ("eraser", "消しゴム", Key::E, "eraser", |d| {
            d.tool(Key::E)
        }),
        ("grid", "ドット", Key::P, "ドット", |d| {
            d.draw_tool("grid")
        }),
        ("長方形", "長方形", Key::R, "長方形", |d| {
            d.draw_tool("長方形")
        }),
        ("楕円", "楕円", Key::O, "楕円", |d| {
            d.draw_tool("楕円")
        }),
        ("多角形", "多角形", Key::G, "多角形", |d| {
            d.draw_tool("多角形")
        }),
        ("直線", "直線", Key::L, "直線", |d| {
            d.draw_tool("直線")
        }),
        ("曲線", "曲線", Key::C, "曲線", |d| {
            d.draw_tool("曲線")
        }),
        ("選択", "選択", Key::V, "選択", |d| {
            d.draw_tool("選択")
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
    detail: Option<Detail>,
    pub mode: &'static str,
    pub drag: Option<Drag>,
    selected: Option<(u64, u64)>,
    erase: Erase,
}
pub(super) struct Drag {
    layer: u64,
    start: XY,
    last: XY,
    lines: Vec<Line>,
    action: Action,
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
fn vector(l: &Layer) -> Option<&Vec<Line>> {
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
    pub(super) fn drawing_detail(&mut self, painter: &Painter, image: Rect, revision: u64) -> bool {
        let scale = painter.ctx().pixels_per_point();
        let p = self.editor.project();
        let zoom = image.width() * scale / p.size().0 as f32;
        let clip = image.intersect(painter.clip_rect());
        if p.layers().iter().any(geo::moving)
            || p.items(Kind::Paint).next().is_some()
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
    fn draw_tool(&mut self, mode: &'static str) {
        self.tool(Key::B);
        self.state.drawing.mode = mode;
    }
    fn new_vector(&mut self, lines: Vec<Line>) {
        let i = self.selected_index();
        let p = self.editor.project();
        let l = Layer::screen(
            p.next_id(Kind::Layer).1,
            p.layers()[i].stage,
            "ベクター".into(),
            Content::Vector(lines),
        );
        self.apply_ops(vec![Op::Layer(Box::new(l), i + 1)]);
    }
    fn duplicate_drawing(&mut self, linked: bool) {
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
    pub(super) fn drawing_settings(&mut self, ui: &mut Ui) {
        self.part_settings(ui);
        let i = self.selected_index();
        let layer = &self.editor.project().layers()[i];
        let id = layer.id;
        let linked = group(layer).is_some();
        let is_vec = vector(layer).is_some();
        let raster = layer.content == Content::Raster;
        let erase = self.editor.project().workspace.brush.erase;
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(if is_vec {
                    "＋ ラスター"
                } else {
                    "＋ ベクター"
                })
                .clicked()
            {
                if is_vec {
                    self.add_layer()
                } else {
                    self.new_vector(vec![])
                }
                self.tool(Key::B)
            }
            if (raster || is_vec) && ui.button("複製").clicked() {
                self.duplicate_drawing(false)
            }
            if is_vec || raster {
                if linked {
                    if ui.button("切り離す").clicked() {
                        self.apply_ops(vec![Op::Set(
                            theo_core::Id(Kind::Layer, id).at("drawing_group"),
                            Value::Text(String::new()),
                        )])
                    }
                } else if ui.button("連動複製").clicked() {
                    self.duplicate_drawing(true)
                }
            }
        });
        if !is_vec {
            return;
        }
        if erase {
            ui.horizontal_wrapped(|ui| {
                for (m, label) in [
                    (Erase::Whole, "一本"),
                    (Erase::Crossing, "交点まで"),
                    (Erase::Touch, "なぞった所"),
                ] {
                    ui.selectable_value(&mut self.state.drawing.erase, m, label);
                }
            });
            return;
        }
        let max_height = ((ui.available_height() - 122.) / 33.).floor().max(2.) * 33. - 3.;
        ScrollArea::vertical()
            .id_salt("shape_settings")
            .max_height(max_height)
            .auto_shrink([false, true])
            .show(ui, |ui| self.shape_settings(ui, id));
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
            if l.closed {
                if ui.checkbox(&mut l.style.cut, "くり抜く").changed() {
                    l.style.unite = false
                }
                if n > 0
                    && lines[n - 1].closed
                    && !lines[n - 1].style.cut
                    && ui
                        .checkbox(&mut l.style.unite, "下の形と一色に合成")
                        .changed()
                {
                    l.style.cut = false
                }
            }
        });
        let [lo, hi] = geo::bounds(&l.points);
        let size = geo::sub(hi, lo);
        let mut new_size = size;
        ui.horizontal_wrapped(|ui| {
            for (i, label) in ["幅 ", "高さ "].into_iter().enumerate() {
                if size[i] > 0. {
                    ui.add(
                        DragValue::new(&mut new_size[i])
                            .prefix(label)
                            .range(0.1..=65536.),
                    );
                }
            }
            if let Some(r) = &mut l.style.rectangle {
                ui.add(DragValue::new(r).prefix("角丸 ").range(0.0..=65536.));
            }
        });
        if let Some(r) = l.style.rectangle
            && (Some(r) != lines[n].style.rectangle || size != new_size)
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
        if !l.style.cut && !l.style.unite {
            ui.horizontal_wrapped(|ui| {
                let mut width = l.points[0].width;
                if ui
                    .add(DragValue::new(&mut width).prefix("線幅 ").range(0.0..=300.))
                    .changed()
                {
                    for pt in &mut l.points {
                        pt.width = width
                    }
                }
                ui.checkbox(&mut l.style.square, "角形の筆先");
                if l.closed {
                    let mut fill = l.fill.is_some();
                    if ui.checkbox(&mut fill, "塗り").changed() {
                        l.fill = fill.then(|| {
                            palette
                                .get(&l.style.fill_name)
                                .copied()
                                .unwrap_or([brush[0], brush[1], brush[2], 255])
                        });
                    }
                }
            });
            let color = |ui: &mut Ui, label: &str, c: &mut [u8; 4], name: &mut String| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(label);
                    ui.color_edit_button_srgba_unmultiplied(c);
                    if ui.button("描画色に").clicked() {
                        c[..3].copy_from_slice(&brush)
                    }
                    if ui
                        .add(
                            TextEdit::singleline(name)
                                .desired_width(70.)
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
                color(ui, "塗り", c, &mut l.style.fill_name)
            }
        }
        if l != lines[n] || order != n {
            let mut next = lines.clone();
            next[n] = l;
            next.swap(n, order);
            self.save_lines(next)
        }
    }

    pub(super) fn draw_input(
        &mut self,
        painter: &Painter,
        image: Rect,
        pos: Pos2,
        pressed: bool,
        down: bool,
        pressure: Option<f32>,
    ) -> bool {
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
                            geo::pixel(lines, geo::pose(p, l, None).local(xy))[3] > 0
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
                    self.error = "絵は残っています。「付け直す」で立体を選んでください。".into();
                    return true;
                }
                if !render::scene::surface::same_view(p, &item) {
                    if item.values.contains_key("pin")
                        || p.workspace.brush.erase
                        || !self.state.drawing.mode.is_empty()
                        || p.layers()[self.selected_index()].fixed
                        || !p.layers()[self.selected_index()].visible
                    {
                        self.error =
                            "描いた向きに戻すか、「付け直す」で場所を選んでください。".into();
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
        let project = self.editor.project();
        let layer = &project.layers()[self.selected_index()];
        let brush = &project.workspace.brush;
        let lines = vector(layer);
        let state = &mut self.state.drawing;
        let mode = state.mode;
        if mode == "grid" {
            if lines.is_some() && pressed {
                self.add_layer()
            }
            return false;
        }
        if mode.is_empty() && lines.is_none() {
            return false;
        }
        let zoom = image.width() / project.size().0 as f32;
        let view = self.state.compare.view.mode();
        let xy = <[f32; 2]>::from((view.point(image, pos) - image.min) / zoom).map(f64::from);
        let pose = geo::pose(project, layer, None);
        let xy = pose.local(xy);
        let screen = |p: XY| {
            let p = pose.screen(p);
            view.point(image, image.min + vec2(p[0] as f32, p[1] as f32) * zoom)
        };
        let selected = state
            .selected
            .and_then(|(id, n)| lines?.iter().find(|l| id == layer.id && l.id == n));
        let mut handle = None;
        if mode == "選択"
            && let Some(l) = selected
        {
            for (i, pt) in l.points.iter().enumerate() {
                let a = screen(pt.xy);
                for (j, v) in pt.handles.iter().enumerate() {
                    if *v == [0.; 2] {
                        continue;
                    }
                    let b = screen(geo::add(pt.xy, *v));
                    painter.line_segment([a, b], Stroke::new(1., RED));
                    painter.circle_filled(b, 3., RED);
                    if b.distance(pos) < 7. {
                        handle = Some((i, j));
                    }
                }
                painter.circle_filled(a, 4., WHITE);
                painter.circle_stroke(a, 4., Stroke::new(1.5, RED));
                if a.distance(pos) < 7. {
                    handle = Some((i, 2));
                }
            }
        }
        if pressed {
            if layer.fixed || !layer.visible {
                self.error = "表示中の固定していないレイヤーを選んでください。".into();
                return true;
            }
            let mut list = lines.cloned().unwrap_or_default();
            let action = if brush.erase {
                Action::Erase
            } else if mode == "選択" {
                let target = if handle.is_some() {
                    selected
                } else {
                    lines.and_then(|v| v.iter().rev().find(|l| geo::hit(l, xy, 5. / zoom as f64)))
                };
                state.selected = target.map(|l| (layer.id, l.id));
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
                    closed: matches!(mode, "長方形" | "楕円" | "多角形"),
                    fill: None,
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
                list.push(line);
                Action::Draw
            };
            state.drag = Some(Drag {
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
            state.drag = None;
            return true;
        }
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
                        ))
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
                            pt.xy = geo::add(pt.xy, delta)
                        } else {
                            pt.handles[j] = geo::add(pt.handles[j], delta)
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
                        geo::erase(
                            &mut d.lines,
                            geo::add(d.last, delta.map(|x| x * j as f64 / steps as f64)),
                            r,
                            state.erase,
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
            let d = state.drag.take().unwrap();
            if matches!(d.action, Action::Draw) && !mode.is_empty() && d.start == xy {
                return true;
            }
            let selected = matches!(d.action, Action::Draw).then(|| d.lines.last().unwrap().id);
            if lines.is_some() {
                self.save_lines(d.lines)
            } else {
                self.new_vector(d.lines)
            }
            if let Some(id) = selected {
                self.state.drawing.selected = Some((self.editor.project().workspace.selected, id))
            }
        }
        true
    }
}
