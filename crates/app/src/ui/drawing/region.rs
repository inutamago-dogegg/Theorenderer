use super::*;
use crate::ui::widgets::Choices as _;
use theo_core::{
    Blend,
    region::{Region, Warp},
};

#[derive(Default)]
pub(super) struct Area {
    shape: &'static str,
    combine: &'static str,
    tolerance: u8,
    path: Vec<XY>,
    outline: Vec<[XY; 2]>,
    action: &'static str,
    trial: Option<Trial>,
    confirm: bool,
    previous: Option<Trial>,
}
#[derive(Clone)]
struct Trial {
    source: Layer,
    area: Region,
    warp: Warp,
    base: Warp,
    revision: u64,
    center: XY,
    r: XY,
    moved: Option<Region>,
}
impl Trial {
    fn update(&mut self, action: &str, a: XY, b: XY) {
        let [dx, dy] = geo::sub(b, a);
        let [rx, ry] = self.r;
        let mut w = self.base;
        match action {
            "大きさ" => {
                w.scale[0] += dx / rx;
                w.scale[1] += dy / ry;
            }
            "回す" => {
                let angle = |p: XY| {
                    let [x, y] = geo::sub(p, geo::add(self.center, w.shift));
                    y.atan2(x)
                };
                w.angle += angle(b) - angle(a);
            }
            "傾ける" => w.skew += dx / ry,
            "遠近変形" => w.perspective = (w.perspective + dx / rx).clamp(-0.85, 0.85),
            "曲げる" => {
                let p = geo::sub(a, geo::add(self.center, w.shift));
                let [u, v] = [0, 1].map(|i| (p[i] / self.r[i] + 1.).round().clamp(0., 2.) as usize);
                let d = &mut w.bends[u + 3 * v];
                *d = geo::add(*d, [dx, dy]);
            }
            _ => w.shift = geo::add(w.shift, [dx, dy]),
        }
        self.warp = w;
    }
}
fn polygon(size: (u32, u32), path: &[XY]) -> Region {
    contours(size, &[path])
}

// 縁の点は、囲みが覆う広さだけ薄く取る。縦は一行を4本に分け、横は長さで量る。
fn contours(size: (u32, u32), paths: &[&[XY]]) -> Region {
    const LINES: usize = 4;
    let (w, h) = (size.0 as usize, size.1 as usize);
    let mut crossings = vec![Vec::new(); h * LINES];
    for (&[a, b], &[c, d]) in paths
        .iter()
        .flat_map(|path| path.iter().zip(path.iter().cycle().skip(1)))
    {
        // 線の高さは、行の中を等しく分けた真ん中。
        let first = |y: f64| {
            (y * LINES as f64 - 0.5)
                .ceil()
                .clamp(0., (h * LINES) as f64) as usize
        };
        let (top, bottom) = (first(b.min(d)), first(b.max(d)));
        for (i, line) in crossings[top..bottom].iter_mut().enumerate() {
            let y = ((top + i) as f64 + 0.5) / LINES as f64;
            line.push(((c - a) * (y - b) / (d - b) + a).clamp(0., w as f64));
        }
    }
    let mut row = vec![0.; w];
    Region::make(size, |x, y| {
        if x == 0 {
            row.fill(0.);
            for line in &mut crossings[y as usize * LINES..][..LINES] {
                line.sort_unstable_by(f64::total_cmp);
                for pair in line.as_chunks::<2>().0 {
                    let (from, to) = (pair[0], pair[1]);
                    for (i, v) in row[from as usize..(to.ceil() as usize)]
                        .iter_mut()
                        .enumerate()
                    {
                        let left = (from as usize + i) as f64;
                        *v += to.min(left + 1.) - from.max(left);
                    }
                }
            }
        }
        (row[x as usize] / LINES as f64 * 255.).round() as u8
    })
}
fn ellipse(size: (u32, u32), a: XY, b: XY) -> Region {
    let path: Vec<XY> = (0..720)
        .map(|i| {
            let (sin, cos) = (f64::from(i) * std::f64::consts::PI / 360.).sin_cos();
            [
                (a[0] + b[0] + (b[0] - a[0]) * cos) / 2.,
                (a[1] + b[1] + (b[1] - a[1]) * sin) / 2.,
            ]
        })
        .collect();
    polygon(size, &path)
}
const WARPS: [&str; 6] = ["移す", "大きさ", "回す", "傾ける", "遠近変形", "曲げる"];
impl Doc {
    pub(in crate::ui) fn region_scope(&self) -> Option<&'static str> {
        let area = &self.state.drawing.area;
        if self.screen_id() != "canvas" || self.state.drawing.mode != "囲む" {
            None
        } else if area.trial.is_some() {
            Some("warp")
        } else if area.shape == "多角形" && area.path.len() >= 3 {
            Some("polygon")
        } else {
            None
        }
    }
    pub(in crate::ui) fn confirm_region(&mut self) {
        self.state.drawing.area.confirm = true;
    }
    pub(in crate::ui) fn warping(&self) -> bool {
        self.state.drawing.area.trial.is_some()
    }
    pub(in crate::ui) fn cancel_region(&mut self) {
        let a = &mut self.state.drawing.area;
        a.confirm = false;
        a.path.clear();
        if let Some(t) = a.trial.take() {
            if let Some(previous) = a.previous.as_ref()
                && previous.revision != t.revision
            {
                a.previous = None;
            }
            a.outline = self
                .editor
                .selection
                .as_ref()
                .map(Region::outline)
                .unwrap_or_default();
            self.cancel_preview();
        }
    }
    /// 直前に移した所を取り消す時は、囲みも元の場所へ戻す。
    pub(in crate::ui) fn moved_from(&self) -> Option<Region> {
        let t = self.state.drawing.area.previous.as_ref()?;
        (t.revision == self.editor.project().revision).then(|| t.area.clone())
    }
    pub(in crate::ui) fn return_area(&mut self, area: Region) {
        self.set_area(Some(area));
    }
    fn check_area_size(&mut self) {
        if self
            .editor
            .selection
            .as_ref()
            .is_some_and(|r| r.size() != self.editor.project().size())
        {
            self.cancel_region();
            self.set_area(None);
        }
    }
    fn set_area(&mut self, area: Option<Region>) {
        self.editor.selection = area;
        self.refresh_area();
    }
    pub(in crate::ui) fn refresh_area(&mut self) {
        let a = &mut self.state.drawing.area;
        a.previous = None;
        a.outline = self
            .editor
            .selection
            .as_ref()
            .map(Region::outline)
            .unwrap_or_default();
    }
    pub(in crate::ui) fn deselect(&mut self) {
        self.cancel_region();
        self.set_area(None);
    }
    pub(in crate::ui) fn accept_contours(&mut self, paths: &[Vec<XY>]) -> bool {
        let area = contours(
            self.editor.project().size(),
            &paths.iter().map(Vec::as_slice).collect::<Vec<_>>(),
        );
        if area.bounds().is_none() || self.warping() || self.painting || self.previewing() {
            return false;
        }
        self.cancel_region();
        self.editor.accept_selection(area);
        self.refresh_area();
        true
    }
    fn enclose(&mut self, shift: bool) {
        let index = self.selected_index();
        let a = &mut self.state.drawing.area;
        let path = std::mem::take(&mut a.path);
        let Some(&start) = path.first() else { return };
        let end = *path.last().unwrap();
        let p = self.editor.project();
        let l = &p.layers()[index];
        let color = l.screen_pixel(p.size(), start[0] as u32, start[1] as u32);
        let region = if matches!(a.shape, "自由" | "多角形") {
            if path.len() < 3 {
                return;
            }
            polygon(p.size(), &path)
        } else if a.shape == "楕円" {
            ellipse(p.size(), start, end)
        } else {
            Region::make(p.size(), |x, y| {
                let pt = [x as f64 + 0.5, y as f64 + 0.5];
                let [u, v] = [0, 1]
                    .map(|i| (2. * pt[i] - start[i] - end[i]) / (end[i] - start[i]).abs().max(1.));
                let yes = match a.shape {
                    "近い色" => l
                        .screen_pixel(p.size(), x, y)
                        .into_iter()
                        .zip(color)
                        .all(|(v, c)| v.abs_diff(c) <= a.tolerance),
                    _ => u.abs() <= 1. && v.abs() <= 1.,
                };
                if yes { 255 } else { 0 }
            })
        };
        let op = if shift { "足す" } else { a.combine };
        if let Some(mut old) = self.editor.selection.take() {
            old.combine(&region, op);
            self.set_area(Some(old));
        } else if !matches!(op, "引く" | "重なり") {
            self.set_area(Some(region));
        }
    }
    pub(in crate::ui) fn reflect_region(&mut self, axis: usize) {
        self.decide_warp();
        self.state.drawing.area.previous = None;
        self.start_warp("移す");
        let Some(t) = self.state.drawing.area.trial.as_mut() else {
            return;
        };
        t.warp.reflected[axis] = true;
        let (op, moved) = t.warp.apply(&t.source, &t.source, &t.area);
        t.moved = Some(moved);
        self.preview_ops(vec![op]);
        self.decide_warp();
    }
    fn start_warp(&mut self, action: &'static str) {
        let p = self.editor.project();
        let l = &p.layers()[self.selected_index()];
        let a = &mut self.state.drawing.area;
        a.action = action;
        a.path.clear();
        if a.trial.is_some() {
            return;
        }
        if let Some(mut t) = a
            .previous
            .as_ref()
            .filter(|t| t.revision == p.revision && t.source.id == l.id)
            .cloned()
        {
            t.base = t.warp;
            a.trial = Some(t);
            return;
        }
        let Some(area) = self.editor.selection.as_ref() else {
            return;
        };
        let Some([lo, hi]) = area.bounds() else {
            return;
        };
        let r = [0, 1].map(|i| (hi[i] - lo[i]) * 0.5);
        a.trial = Some(Trial {
            source: l.clone(),
            area: area.clone(),
            center: geo::add(lo, r),
            r,
            warp: Warp::default(),
            base: Warp::default(),
            revision: p.revision,
            moved: None,
        });
    }
    pub(in crate::ui) fn decide_warp(&mut self) {
        if !self.previewing() {
            self.cancel_region();
            return;
        }
        let Some(mut t) = self.state.drawing.area.trial.take() else {
            return;
        };
        self.commit_preview();
        if self.editor.project().revision != t.revision {
            t.revision = self.editor.project().revision;
            self.set_area(t.moved.take());
            self.state.drawing.area.previous = Some(t);
        } else {
            self.state.drawing.area.outline = self
                .editor
                .selection
                .as_ref()
                .map(Region::outline)
                .unwrap_or_default();
        }
        self.state.drawing.area.path.clear();
    }
    pub(super) fn region_input(
        &mut self,
        painter: &Painter,
        image: Rect,
        pos: Pos2,
        pressed: bool,
        down: bool,
        map: &render::scene::surface::follow::Projection,
    ) -> bool {
        self.check_area_size();
        let i = self.selected_index();
        let p = self.editor.project();
        let layer = &p.layers()[i];
        let zoom = image.width() / p.size().0 as f32;
        let view = self.state.compare.view.mode();
        let pt = <[f32; 2]>::from((view.point(image, pos) - image.min) / zoom).map(f64::from);
        let pressed = pressed && map.visible(pt);
        let pt = map.local(pt);
        let screen = |p: XY| {
            let p = map.screen(p);
            view.point(image, image.min + vec2(p[0] as f32, p[1] as f32) * zoom)
        };
        let a = &mut self.state.drawing.area;
        let line = |x: XY, y: XY| {
            let seg = [screen(x), screen(y)];
            painter.line_segment(seg, Stroke::new(2.5, Color32::BLACK));
            painter.line_segment(seg, Stroke::new(1., WHITE));
        };
        if !(self.state.compare.ask.open && self.state.compare.ask.whole) {
            for &[x, y] in &a.outline {
                line(x, y);
            }
        }
        if self.state.drawing.mode != "囲む" {
            return false;
        }
        let enter = std::mem::take(&mut a.confirm);
        if let Some(t) = &mut a.trial {
            if t.source.id != layer.id || t.revision != p.revision {
                self.cancel_region();
                return true;
            }
            if enter {
                self.decide_warp();
                return true;
            }
            if a.action == "曲げる" {
                for n in 0..9 {
                    let xy = [0, 1].map(|i| {
                        t.center[i]
                            + t.warp.shift[i]
                            + t.r[i] * ((if i == 0 { n % 3 } else { n / 3 }) as f64 - 1.)
                            + t.warp.bends[n][i]
                    });
                    painter.circle_filled(screen(xy), 4., RED);
                }
            }
            if pressed {
                a.path = vec![pt];
                t.base = t.warp;
            }
            if let Some(&start) = a.path.first() {
                if a.path.last() != Some(&pt) {
                    a.path.truncate(1);
                    a.path.push(pt);
                    t.update(a.action, start, pt);
                    let (op, moved) = t.warp.apply(&t.source, layer, &t.area);
                    a.outline = moved.outline();
                    t.moved = Some(moved);
                    if !down {
                        a.path.clear()
                    }
                    self.preview_ops(vec![op]);
                } else if !down {
                    a.path.clear();
                }
            }
            return true;
        }
        if pressed {
            if a.shape != "多角形" {
                a.path.clear()
            }
            a.path.push(pt)
        }
        let Some(&start) = a.path.first() else {
            return true;
        };
        let poly = a.shape == "多角形";
        if !poly && a.path.last() != Some(&pt) {
            if a.shape != "自由" {
                a.path.truncate(1)
            }
            a.path.push(pt);
        }
        match a.shape {
            "多角形" | "自由" => {
                for pair in a.path.windows(2) {
                    line(pair[0], pair[1])
                }
                line(*a.path.last().unwrap(), pt);
                line(pt, start);
            }
            "近い色" => {}
            "楕円" => {
                let edge = |i: f64| {
                    let (s, c) = (i * std::f64::consts::TAU / 64.).sin_cos();
                    [
                        start[0] + (pt[0] - start[0]) * (1. + c) / 2.,
                        start[1] + (pt[1] - start[1]) * (1. + s) / 2.,
                    ]
                };
                for i in 0..64 {
                    line(edge(i as f64), edge((i + 1) as f64))
                }
            }
            _ => {
                let b = [start[0], pt[1]];
                let c = [pt[0], start[1]];
                line(start, b);
                line(b, pt);
                line(pt, c);
                line(c, start);
            }
        }
        if (!poly && !down)
            || (poly
                && a.path.len() >= 3
                && (enter || (pressed && screen(start).distance(pos) < 6.)))
        {
            self.enclose(painter.ctx().input(|i| i.modifiers.shift));
        }
        true
    }

    pub(in crate::ui) fn region_settings(&mut self, ui: &mut Ui) -> bool {
        if self.state.drawing.mode != "囲む" {
            return false;
        }
        self.check_area_size();
        ScrollArea::vertical().id_salt("囲み").show(ui, |ui| {
            let i = self.selected_index();
            let l = &self.editor.project().layers()[i];
            let raster = l.content == Content::Raster;
            let can_mask = raster || l.is_gradient() || matches!(l.content, Content::Vector(_));
            let masked = l.mask.is_some();
            let off = l.values.get("mask_off") == Some(&Value::Bool(true));
            let id = l.uid();
            if !self.warping() {
                let selected = self.editor.selection.is_some();
                let a = &mut self.state.drawing.area;
                if !selected && matches!(a.combine, "引く" | "重なり") {
                    a.combine = "新しく";
                }
                if a.shape.is_empty() {
                    a.shape = "矩形";
                    a.combine = "新しく";
                    a.tolerance = 24;
                }
                if !raster && a.shape == "近い色" {
                    a.shape = "矩形";
                    a.path.clear();
                }
                ui.horizontal_wrapped(|ui| {
                    for shape in SHAPES {
                        if shape == "近い色" && !raster {
                            continue;
                        }
                        if ui.choose(&mut a.shape, shape, shape).changed() {
                            a.path.clear();
                        }
                    }
                });
                let ask = ui.add_enabled(
                    self.state.compare.ask.can_enclose(),
                    Button::new("AIに囲んでもらう"),
                );
                #[cfg(feature = "replay")]
                crate::ui::replay::mark("AIに囲んでもらう", &ask);
                if ask.clicked() {
                    self.state.compare.ask.enclose();
                }
                if a.shape == "近い色" {
                    ui.add(Slider::new(&mut a.tolerance, 0..=255).text("色の差"));
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.;
                    for (index, (op, label)) in COMBINE.into_iter().enumerate() {
                        let r = ui
                            .add_enabled(
                                selected || index < 2,
                                Button::new("")
                                    .min_size(vec2(32., 28.))
                                    .corner_radius(0)
                                    .selected(a.combine == op),
                            )
                            .accessible_name(label)
                            .on_hover_text(label)
                            .on_disabled_hover_text(label);
                        if r.clicked() {
                            a.combine = op;
                        }
                        let ink = ui.visuals().text_color();
                        let ink = if r.enabled() {
                            ink
                        } else {
                            ink.gamma_multiply(0.4)
                        };
                        let center = r.rect.center();
                        let first = Rect::from_center_size(center - vec2(3., 3.), Vec2::splat(12.));
                        let second = first.translate(vec2(6., 6.));
                        let painter = ui.painter();
                        if index == 0 {
                            painter.rect_filled(
                                Rect::from_center_size(center, Vec2::splat(14.)),
                                0.,
                                ink,
                            );
                        } else {
                            for rect in [first, second] {
                                painter.rect_stroke(
                                    rect,
                                    0.,
                                    Stroke::new(1., ink),
                                    StrokeKind::Inside,
                                );
                            }
                            match index {
                                1 => {
                                    painter.rect_filled(first, 0., ink);
                                    painter.rect_filled(second, 0., ink);
                                }
                                2 => {
                                    painter.rect_filled(
                                        Rect::from_min_max(first.min, first.max - vec2(0., 6.)),
                                        0.,
                                        ink,
                                    );
                                    painter.rect_filled(
                                        Rect::from_min_max(first.min, first.max - vec2(6., 0.)),
                                        0.,
                                        ink,
                                    );
                                }
                                _ => {
                                    painter.rect_filled(first.intersect(second), 0., ink);
                                }
                            }
                        }
                    }
                });
                if self.editor.selection.is_some() {
                    ui.separator();
                    if self.state.drawing.area.outline.is_empty() {
                        ui.label("選択範囲を囲み直してください。");
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("塗りつぶす").clicked()
                                && let Some(area) = self.editor.selection.clone()
                            {
                                self.pour(&area, None);
                            }
                            if raster && ui.button("選択内に描く").clicked() {
                                self.tool(Key::B)
                            }
                            if !can_mask {
                                return;
                            }
                            for restore in [false, true] {
                                if restore && !masked {
                                    continue;
                                }
                                if ui
                                    .button(if restore {
                                        "隠した所を戻す"
                                    } else {
                                        "選択内を隠す"
                                    })
                                    .clicked()
                                {
                                    let ops = self.editor.selection.as_ref().unwrap().mask_ops(
                                        self.editor.project(),
                                        i,
                                        restore,
                                    );
                                    self.apply_ops(ops);
                                    self.editor.workspace().selected = id.1;
                                }
                            }
                        });
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("選択解除").clicked() {
                            self.set_area(None);
                            return;
                        }
                        for action in EDGES {
                            if ui.button(action).clicked() {
                                self.modify_area(action);
                            }
                        }
                    });
                }
                if can_mask
                    && masked
                    && ui
                        .button(if off {
                            "マスクを使う"
                        } else {
                            "マスクを無効にする"
                        })
                        .clicked()
                {
                    self.apply_ops(vec![Op::Set(id.at("mask_off"), Value::Bool(!off))]);
                }
            }
            if raster && (self.warping() || !self.state.drawing.area.outline.is_empty()) {
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    for action in WARPS {
                        if ui
                            .choice(
                                self.warping() && self.state.drawing.area.action == action,
                                action,
                            )
                            .clicked()
                        {
                            self.start_warp(action)
                        }
                    }
                });
                if self.warping() {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button("決定")
                            .on_hover_text(bindings::hint(ui.ctx(), "決定 ", "confirm-warp"))
                            .clicked()
                        {
                            self.decide_warp()
                        }
                        if ui
                            .button("取り消し")
                            .on_hover_text("取り消し Esc")
                            .clicked()
                        {
                            self.cancel_region()
                        }
                    });
                }
            }
        });
        true
    }
    pub(in crate::ui) fn layer_action_name(&self, action: LayerAction) -> &'static str {
        let l = &self.editor.project().layers()[self.selected_index()];
        match action {
            LayerAction::Folder => "新しいフォルダ",
            LayerAction::Clip if l.clip => "切り抜きを解除",
            LayerAction::Clip => "下のレイヤーで切り抜く",
            LayerAction::Mask if self.editor.selection.is_some() => "選択範囲をマスクで隠す",
            LayerAction::Mask if l.mask.is_none() => "マスク",
            LayerAction::Mask if l.values.get("mask_off") == Some(&Value::Bool(true)) => {
                "マスクを有効にする"
            }
            LayerAction::Mask => "マスクを無効にする",
        }
    }
    pub(in crate::ui) fn layer_enabled(&self, action: LayerAction) -> bool {
        let p = self.editor.project();
        let i = self.selected_index();
        let l = &p.layers()[i];
        let paint = l.is_gradient() || matches!(l.content, Content::Raster | Content::Vector(_));
        match action {
            LayerAction::Folder => true,
            LayerAction::Clip => {
                paint
                    && (l.clip
                        || p.layers()[..i]
                            .iter()
                            .rev()
                            .find(|b| b.stage == l.stage && b.parent == l.parent)
                            .is_some_and(|b| {
                                b.is_gradient()
                                    || matches!(b.content, Content::Raster | Content::Vector(_))
                            }))
            }
            LayerAction::Mask => {
                paint
                    && !self.warping()
                    && (if self.editor.selection.is_some() {
                        !self.state.drawing.area.outline.is_empty()
                    } else {
                        l.mask.is_some()
                    })
            }
        }
    }
    pub(in crate::ui) fn run_layer_action(&mut self, action: LayerAction) {
        if !self.layer_enabled(action) {
            return;
        }
        let p = self.editor.project();
        let i = self.selected_index();
        let l = &p.layers()[i];
        let id = l.uid();
        let ops = match action {
            LayerAction::Folder => {
                let name = (1..)
                    .map(|n| format!("フォルダ{n}"))
                    .find(|name| !p.layers().iter().any(|l| l.name == *name))
                    .unwrap();
                let mut folder =
                    Layer::screen(p.next_id(Kind::Layer).1, l.stage, name, Content::Folder);
                folder.parent = l.parent;
                vec![Op::Layer(Box::new(folder), i + 1)]
            }
            LayerAction::Clip => vec![Op::Set(id.at("clip"), Value::Bool(!l.clip))],
            LayerAction::Mask => {
                if let Some(area) = &self.editor.selection {
                    area.mask_ops(p, i, false)
                } else {
                    let off = l.values.get("mask_off") == Some(&Value::Bool(true));
                    vec![Op::Set(id.at("mask_off"), Value::Bool(!off))]
                }
            }
        };
        self.apply_ops(ops);
        if matches!(action, LayerAction::Mask) {
            self.editor.workspace().selected = id.1;
        }
        self.reveal = true;
    }
    fn modify_area(&mut self, action: &str) {
        let mut r = self.editor.selection.take().unwrap();
        if action == "反転" {
            r.invert()
        } else {
            r.edge(action)
        }

        self.set_area(Some(r));
    }
    pub(in crate::ui) fn region_choices(&self, out: &mut commands::Choices) {
        if self.editor.selection.is_some() {
            out.selected("選択解除", "deselect せんたくかいじょ", |d| {
                d.set_area(None)
            });
            for action in EDGES {
                out.selected(&format!("選択範囲　{action}"), "selection", move |d| {
                    d.modify_area(action)
                });
            }
        }
        if self.state.drawing.mode == "囲む"
            && (self.warping() || !self.state.drawing.area.outline.is_empty())
            && self.displayed().layers()[self.displayed_index()].content == Content::Raster
        {
            for action in WARPS {
                out.selected(
                    &format!("選択範囲　{action}"),
                    "変形 transform",
                    move |d| d.start_warp(action),
                );
            }
            if self.warping() {
                out.selected("変形を戻す", "cancel Esc", |d| d.cancel_region());
            }
        }
        if self.state.drawing.mode != "囲む" || self.warping() {
            return;
        }
        let layer = &self.displayed().layers()[self.displayed_index()];
        if self.editor.selection.is_some() && !self.state.drawing.area.outline.is_empty() {
            out.selected("選択内を塗りつぶす", "fill 塗り", |d| {
                if let Some(area) = d.editor.selection.clone() {
                    d.pour(&area, None);
                }
            });
            if layer.content == Content::Raster {
                out.selected("選択内に描く", "選択範囲", |d| d.tool(Key::B));
            }
            if layer.is_gradient() || matches!(layer.content, Content::Raster | Content::Vector(_))
            {
                for (restore, name) in [(false, "選択内を隠す"), (true, "隠した所を戻す")]
                {
                    if restore && layer.mask.is_none() {
                        continue;
                    }
                    let id = layer.id;
                    out.selected(name, "選択範囲 マスク", move |d| {
                        let Some(area) = &d.editor.selection else {
                            return;
                        };
                        let ops = area.mask_ops(d.editor.project(), d.selected_index(), restore);
                        d.apply_ops(ops);
                        d.editor.workspace().selected = id;
                    });
                }
            }
        }
        for shape in SHAPES {
            if shape == "近い色" && layer.content != Content::Raster {
                continue;
            }
            out.run(&format!("選択範囲　{shape}"), "selection", move |d| {
                let a = &mut d.state.drawing.area;
                if a.shape != shape {
                    a.shape = shape;
                    a.path.clear();
                }
            });
        }
        if self.state.drawing.area.shape == "近い色" {
            out.edit("色の差", "tolerance 許容値", |d, ui, focus| {
                ui.label("色の差");
                let r = ui.add(
                    DragValue::new(&mut d.state.drawing.area.tolerance)
                        .range(0..=255)
                        .update_while_editing(false),
                );
                if focus {
                    r.request_focus()
                }
            });
        }
        for (op, label) in COMBINE {
            if self.editor.selection.is_some() || !matches!(op, "引く" | "重なり") {
                out.run(label, &format!("選択範囲 {op} selection"), move |d| {
                    d.state.drawing.area.combine = op
                });
            }
        }
    }
    fn mix_options(&self, mut pick: impl FnMut(&str, Mix) -> bool) -> Vec<Op> {
        let p = self.editor.project();
        let i = self.selected_index();
        let l = &p.layers()[i];
        let id = l.uid();
        let mut ops = vec![];
        if !l.is_gradient()
            && !matches!(
                l.content,
                Content::Raster | Content::Vector(_) | Content::Folder
            )
        {
            return ops;
        }
        if l.content != Content::Folder {
            for (mode, name) in MODES {
                if pick(name, Mix::Mode(mode == l.blend)) {
                    ops.push(Op::Set(id.at("blend"), Value::Choice(format!("{mode:?}"))));
                }
            }
            let below = p.layers()[..i]
                .iter()
                .rev()
                .find(|b| b.stage == l.stage && b.parent == l.parent);
            let below = below.filter(|b| {
                b.is_gradient() || matches!(b.content, Content::Raster | Content::Vector(_))
            });
            if let Some(b) = below
                && pick("下のレイヤーとまとめる", Mix::Button)
            {
                let folder = p.next_id(Kind::Layer);
                let mut f = Layer::screen(folder.1, l.stage, "グループ".into(), Content::Folder);
                f.parent = l.parent;
                ops.push(Op::Layer(Box::new(f), i + 1));
                for target in [id, b.uid()] {
                    ops.push(Op::Set(target.at("parent"), Value::Ref(Some(folder))))
                }
            }
            if l.content == Content::Raster {
                let protect = l.protect_alpha;
                if pick("透明部分を保護", Mix::Check(protect)) {
                    ops.push(Op::Set(id.at("protect_alpha"), Value::Bool(!protect)))
                }
            }
            if let Some(parent) = l.parent {
                if pick("グループから外す", Mix::Button) {
                    ops.push(Op::Set(id.at("parent"), Value::Ref(None)))
                }
                if let Ok(f) = p.layer(parent) {
                    pick(&format!("グループ　{}", f.name), Mix::Label);
                }
            }
            for f in p.layers().iter().filter(|f| {
                f.stage == l.stage && f.content == Content::Folder && Some(f.uid()) != l.parent
            }) {
                if pick(&format!("「{}」に入れる", f.name), Mix::Button) {
                    ops.push(Op::Set(id.at("parent"), Value::Ref(Some(f.uid()))))
                }
            }
        } else {
            for member in p.layers().iter().filter(|b| b.parent == Some(id)) {
                pick(&member.name, Mix::Label);
            }
            if pick("グループを解除", Mix::Button) {
                for b in p.layers().iter().filter(|b| b.parent == Some(id)) {
                    ops.push(Op::Set(b.uid().at("parent"), Value::Ref(l.parent)))
                }
                ops.push(Op::Remove(id));
            }
        }

        ops
    }
    pub(in crate::ui) fn mix_choices(&self, out: &mut commands::Choices) {
        let mut index = 0;
        self.mix_options(|name, style| {
            if !matches!(style, Mix::Label) {
                let target = index;
                index += 1;
                out.selected(
                    name,
                    "重ね方 組 グループ フォルダ blend",
                    move |d| {
                        let mut n = 0;
                        let ops = d.mix_options(|_, style| {
                            if matches!(style, Mix::Label) {
                                return false;
                            }
                            n += 1;
                            n == target + 1
                        });
                        d.apply_ops(ops);
                    },
                );
            }
            false
        });
    }
    pub(in crate::ui) fn layer_mix(&mut self, ui: &mut Ui) {
        let p = self.editor.project();
        let i = self.selected_index();
        let l = &p.layers()[i];
        if !l.is_gradient()
            && !matches!(
                l.content,
                Content::Raster | Content::Vector(_) | Content::Folder
            )
        {
            return;
        }
        let label = MODES.iter().find(|m| m.0 == l.blend).unwrap().1;
        let mut ops = vec![];
        let mix = ui
            .button(label)
            .accessible_name(format!("重ね方・グループ　{label}"))
            .on_hover_text("重ね方・グループ");
        Popup::menu(&mix).id(Id::unique("layer-mix")).show(|ui| {
            ops = self.mix_options(|name, style| match style {
                Mix::Mode(on) => ui.selectable_label(on, name).clicked(),
                Mix::Check(mut on) => ui.checkbox(&mut on, name).changed(),
                Mix::Button => ui.button(name).clicked(),
                Mix::Label => {
                    ui.label(name);
                    false
                }
            });
            if !ops.is_empty() {
                ui.close()
            }
        });
        if !ops.is_empty() {
            self.apply_ops(ops)
        }
    }
}

#[test]
fn polygon_keeps_concave_gap_and_clips_off_canvas() {
    let path = [
        [-2., -1.],
        [6., -1.],
        [6., 5.],
        [4., 5.],
        [4., 2.],
        [2., 2.],
        [2., 5.],
        [-2., 5.],
    ];
    let area = polygon((8, 6), &path);
    for y in 0..6 {
        for x in 0..8 {
            assert_eq!(
                area.at(x, y) != 0,
                x < 6 && y < 5 && (y < 2 || !(2..4).contains(&x))
            );
        }
    }
}

const MODES: [(Blend, &str); 5] = [
    (Blend::Normal, "通常"),
    (Blend::Multiply, "乗算"),
    (Blend::Screen, "スクリーン"),
    (Blend::Overlay, "オーバーレイ"),
    (Blend::Add, "加算"),
];

const SHAPES: [&str; 5] = ["矩形", "楕円", "自由", "多角形", "近い色"];
const COMBINE: [(&str, &str); 4] = [
    ("新しく", "新しく選択"),
    ("足す", "選択に追加"),
    ("引く", "選択から除く"),
    ("重なり", "重なりだけ選択"),
];
const EDGES: [&str; 4] = ["ぼかす", "広げる", "縮める", "反転"];
enum Mix {
    Mode(bool),
    Check(bool),
    Button,
    Label,
}
