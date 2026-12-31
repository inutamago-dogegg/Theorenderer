use super::*;
use theo_core::{
    Content, Id as Object, Layer, Value,
    layout::{self, Flow, Layout as Rules, Part, Pin, Plan, Rect as Box2},
};

type Dimensions = (u32, u32);
#[derive(Default)]
pub(super) struct Fitting {
    ratio: Option<Dimensions>,
    drag: Option<Drag>,
}
#[derive(Clone, Copy)]
enum Handle {
    Edge(usize),
    Pad(Object, usize),
    Gap(Object, usize),
    Group(Object),
    Move(Object, Object, usize),
}
struct Drag {
    handle: Handle,
    start: Pos2,
    scale: f32,
    original: Rules,
    current: Rules,
    size: Dimensions,
    initial: Dimensions,
}
impl Fitting {
    pub(super) fn trial(&self) -> bool {
        self.ratio.is_some()
    }
    pub(super) fn size(&self) -> Option<Dimensions> {
        self.ratio.or_else(|| self.drag.as_ref().map(|d| d.size))
    }
    pub(super) fn cancel(&mut self) -> bool {
        self.drag.take().is_some() || self.ratio.take().is_some()
    }
    pub(super) fn view(&self, p: &Project) -> Option<Project> {
        let size = self.size()?;
        if let Some(d) = &self.drag {
            p.layout_view(size, &d.current).ok()
        } else {
            p.layout_view(size, &rules(p)).ok()
        }
    }
}

fn dimensions((w, h): Dimensions) -> [f64; 2] {
    [w as f64, h as f64]
}
fn bounds(l: &Layer, canvas: [f64; 2]) -> Box2 {
    let n = |k: &str, d: f64| l.values.get(k).and_then(|v| v.number().ok()).unwrap_or(d);
    let mut at = [n("position.x", 0.), n("position.y", 0.)];
    let mut size = [n("width", canvas[0]), n("height", canvas[1])];
    match &l.content {
        Content::Text => {
            let font = n("size", 58.).clamp(2., 2048.);
            size = [font, font];
            let word =
                super::panels::active(l).then(|| Value::Text(layout::panel_number(&l.values)));
            if let Some(Value::Text(s)) = word.as_ref().or_else(|| l.values.get("text")) {
                for (i, line) in s.split('\n').enumerate() {
                    size[0] = size[0].max(
                        font + line.chars().count().saturating_sub(1) as f64
                            * (font + n("tracking", 0.)).max(1.),
                    );
                    size[1] = font + i as f64 * (font + n("leading", 6.)).max(1.);
                }
            }
            if matches!(l.values.get("vertical"), Some(Value::Bool(true))) {
                size.swap(0, 1);
            }
        }
        Content::Shape => {
            for a in 0..2 {
                at[a] -= size[a] / 2.;
            }
        }
        Content::Vector(_) | Content::Raster => {
            let mut min = [f64::INFINITY; 2];
            let mut max = [f64::NEG_INFINITY; 2];
            let mut include = |xy: [f64; 2], r: f64| {
                for a in 0..2 {
                    min[a] = min[a].min(xy[a] - r);
                    max[a] = max[a].max(xy[a] + r);
                }
            };
            if let Content::Vector(lines) = &l.content {
                for line in lines {
                    for pt in &line.points {
                        include(pt.xy, pt.width / 2.);
                    }
                }
            } else {
                for (&key, tile) in l.tiles() {
                    for (i, pixel) in tile.iter().enumerate() {
                        if pixel[3] != 0 {
                            include(
                                [
                                    (key as u32 as usize * 64 + i % 64) as f64 + 0.5,
                                    ((key >> 32) as usize * 64 + i / 64) as f64 + 0.5,
                                ],
                                0.5,
                            );
                        }
                    }
                }
            }
            if min[0].is_finite() {
                at = min;
                size = std::array::from_fn(|a| max[a] - min[a]);
            }
        }
        _ => {}
    }
    Box2 {
        at,
        size: size.map(|v| v.clamp(1., 65536.)),
    }
}

// 初回は子の外接矩形を組の基準にする。保存後は文字が伸びても基準を取り直さない。
fn rules(p: &Project) -> Rules {
    let mut r = p.screen_layout().ok().flatten().unwrap_or_else(|| Rules {
        canvas: dimensions(p.size()),
        root: Default::default(),
        parts: vec![],
    });
    r.parts
        .retain(|part| p.layer(part.id).is_ok_and(|l| l.parent == part.parent));
    let mut boxes = std::collections::BTreeMap::new();
    for l in p.layers().iter().filter(|l| {
        l.stage == p.selected_stage() && (l.parent.is_some() || l.content == Content::Folder)
    }) {
        if !r.parts.iter().any(|v| v.id == l.uid()) {
            boxes.insert(l.uid(), bounds(l, r.canvas));
        }
    }
    if boxes.is_empty() {
        return r;
    }
    if let Ok(plan) = r.solve(r.canvas, &Default::default()) {
        boxes.extend(plan.original);
    }
    for _ in 0..32 {
        let mut changed = false;
        for l in p
            .layers()
            .iter()
            .filter(|l| l.content == Content::Folder && boxes.contains_key(&l.uid()))
            .collect::<Vec<_>>()
        {
            if r.parts.iter().any(|v| v.id == l.uid()) {
                continue;
            }
            let mut children = p
                .layers()
                .iter()
                .filter(|c| c.parent == Some(l.uid()))
                .filter_map(|c| boxes.get(&c.uid()).copied());
            if let Some(mut b) = children.next() {
                for child in children {
                    for a in 0..2 {
                        let end = (b.at[a] + b.size[a]).max(child.at[a] + child.size[a]);
                        b.at[a] = b.at[a].min(child.at[a]);
                        b.size[a] = (end - b.at[a]).clamp(1., 65536.);
                    }
                }
                if boxes[&l.uid()] != b {
                    boxes.insert(l.uid(), b);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    for l in p.layers() {
        let Some(mut b) = boxes.get(&l.uid()).copied() else {
            continue;
        };
        if r.parts.iter().any(|v| v.id == l.uid()) {
            continue;
        }
        if let Some(parent) = l.parent.and_then(|id| boxes.get(&id)) {
            for a in 0..2 {
                b.at[a] -= parent.at[a];
            }
        }
        let mut part = Part::new(l.uid(), l.parent, b);
        if l.content == Content::Folder {
            part.group = Some(if l.values.contains_key("panel_kind") {
                layout::Group {
                    flow: Flow::Row,
                    ..Default::default()
                }
            } else {
                Default::default()
            });
        }
        r.parts.push(part);
    }
    r
}
fn plan(p: &Project, r: &Rules, size: Dimensions) -> Option<Plan> {
    let mut cache = theo_core::Cache::default();
    let f = theo_core::evaluate(p, p.selected_stage(), p.workspace.time.into(), &mut cache).ok()?;
    r.preview(p, f, dimensions(size)).ok()
}
fn pin_square(ui: &mut Ui, part: &mut Part, span: [f64; 2]) {
    let (area, _) = ui.allocate_exact_size(Vec2::splat(56.), Sense::hover());
    let square = area.shrink(7.);
    let pins = [layout::pin(part, 0, span[0]), layout::pin(part, 1, span[1])];
    for (i, label) in ["左", "上", "右", "下"].into_iter().enumerate() {
        let a = i % 2;
        let end = if i < 2 { Pin::Start } else { Pin::End };
        let mut line = square;
        if i < 2 {
            line.max[a] = line.min[a];
        } else {
            line.min[a] = line.max[a];
        }
        let response = ui
            .interact(
                line.expand(6.),
                ui.unique_id().with(("pin", i)),
                Sense::click(),
            )
            .on_hover_text(label);
        let active = matches!(pins[a], Pin::Stretch) || pins[a] == end;
        ui.painter().line_segment(
            [line.min, line.max],
            Stroke::new(
                if active { 3. } else { 1. },
                if active || response.hovered() {
                    RED
                } else {
                    DARK
                },
            ),
        );
        if response.clicked() {
            part.pins[a] = match pins[a] {
                Pin::Stretch => {
                    if i < 2 {
                        Pin::End
                    } else {
                        Pin::Start
                    }
                }
                Pin::Center => end,
                v if v == end => Pin::Center,
                _ => Pin::Stretch,
            };
        }
    }
    let mid = square.shrink(10.);
    if ui
        .interact(mid, ui.unique_id().with("center-pin"), Sense::click())
        .on_hover_text("中央")
        .clicked()
    {
        part.pins = [Pin::Center; 2];
    }
    for a in 0..2 {
        let mut v = Vec2::ZERO;
        v[1 - a] = 7.;
        ui.painter().line_segment(
            [mid.center() - v, mid.center() + v],
            Stroke::new(2., if pins[a] == Pin::Center { RED } else { DARK }),
        );
    }
}
fn value(ui: &mut Ui, name: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>) {
    ui.horizontal(|ui| {
        ui.label(name);
        ui.add(DragValue::new(v).range(range).max_decimals(1));
    });
}
impl Doc {
    pub(super) fn fit_target(&self) -> Option<Object> {
        let selection = self.selection();
        let [id] = selection.as_slice() else {
            return None;
        };
        let id = *id;
        let l = self.editor.project().layer(id).ok()?;
        (!l.is_reel() && (l.parent.is_some() || l.content == Content::Folder)).then_some(id)
    }
    fn save_rules(&mut self, r: &Rules) {
        match self.editor.set_screen_layout(Some(r)) {
            Ok(()) => self.changed(),
            Err(e) => self.error = e.into(),
        }
    }
    pub(super) fn fit_settings(&mut self, ui: &mut Ui) {
        let Some(id) = self.fit_target() else { return };
        let mut r = self
            .fitting
            .drag
            .as_ref()
            .map(|d| d.current.clone())
            .unwrap_or_else(|| rules(self.editor.project()));
        let Some(i) = r.parts.iter().position(|v| v.id == id) else {
            return;
        };
        let span = r
            .parts
            .iter()
            .find(|v| Some(v.id) == r.parts[i].parent)
            .map_or(r.canvas, |v| v.base.size);
        let part = &mut r.parts[i];
        let before = part.clone();
        ui.push_id(("fit", id), |ui| {
            if let Some(g) = &mut part.group {
                ui.horizontal_wrapped(|ui| {
                    ui.label("並び");
                    ui.spacing_mut().item_spacing.x = 0.;
                    for (flow, label) in [
                        (Flow::Free, "自由"),
                        (Flow::Row, "横"),
                        (Flow::Column, "縦"),
                    ] {
                        ui.selectable_value(&mut g.flow, flow, label);
                    }
                });
                if g.flow != Flow::Free {
                    value(ui, "間", &mut g.gap, 0.0..=65536.);
                    ui.horizontal_wrapped(|ui| {
                        ui.label("余白");
                        for (v, label) in g.padding.iter_mut().zip(["左", "上", "右", "下"]) {
                            ui.add(
                                DragValue::new(v)
                                    .range(0.0..=65536.)
                                    .prefix(label)
                                    .max_decimals(1),
                            );
                        }
                    });
                }
            }
            ui.horizontal(|ui| {
                ui.label("付く所");
                pin_square(ui, part, span);
            });
            ui.collapsing("その他", |ui| {
                if let Some(g) = &mut part.group
                    && g.flow != Flow::Free
                {
                    ui.checkbox(&mut g.wrap, "折り返し");
                }
                ui.label("中身に合わせる");
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut part.hug[0], "幅");
                    ui.checkbox(&mut part.hug[1], "高さ");
                });
                for (a, label) in ["幅", "高さ"].into_iter().enumerate() {
                    value(
                        ui,
                        &format!("最小の{label}"),
                        &mut part.min[a],
                        1.0..=part.max[a],
                    );
                    value(
                        ui,
                        &format!("最大の{label}"),
                        &mut part.max[a],
                        part.min[a]..=65536.,
                    );
                }
            });
        });
        if *part != before {
            self.save_rules(&r);
        }
    }
    pub(super) fn fit_menu(&mut self, ui: &mut Ui) {
        let (w, h) = self.editor.project().size();
        let label = self.fitting.size().map_or_else(
            || "画面の比率".to_owned(),
            |(x, y)| format!("画面の比率 {x} × {y}"),
        );
        ui.menu_button(label, |ui| {
            ui.label("試す");
            for (name, a, b) in [("21:9", 21u32, 9u32), ("4:3", 4, 3), ("縦長", 9, 16)] {
                let unit = (w.max(h) / a.max(b)).max(1);
                let size = (unit * a, unit * b);
                if ui
                    .selectable_label(self.fitting.ratio == Some(size), name)
                    .clicked()
                {
                    self.fitting.ratio = if self.fitting.ratio == Some(size) {
                        None
                    } else {
                        Some(size)
                    };
                    self.refresh = true;
                    ui.close();
                }
            }
        });
    }

    pub(super) fn fit_handles(
        &mut self,
        ui: &Ui,
        painter: &Painter,
        image: Rect,
        pressed: bool,
        down: bool,
        pos: Pos2,
    ) -> bool {
        let p = self.editor.project();
        let size = self.fitting.size().unwrap_or_else(|| p.size());
        let scale = image.width() / size.0 as f32;
        if scale <= 0. {
            return false;
        }
        if let Some(drag) = &mut self.fitting.drag {
            if !ui.input(|i| i.focused) {
                self.fitting.drag = None;
                self.refresh = true;
                return true;
            }
            drag.update(p, pos, ui.input(|i| i.modifiers.ctrl));
            self.refresh = true;
            ui.ctx().request_repaint();
            if !down {
                let Some(done) = self.fitting.drag.take() else {
                    return true;
                };
                if done.size != done.initial {
                    match self.editor.resize_screen(done.size, &done.current) {
                        Ok(()) => self.changed(),
                        Err(e) => self.error = e.into(),
                    }
                } else if done.current != done.original {
                    self.save_rules(&done.current);
                }
                return true;
            }
        }
        let selected = self.fit_target();
        let trial = self.fitting.trial();
        let mut hit = None;
        let edge = |r: Rect, i: usize, width: f32| {
            let mut band = r;
            let a = i % 2;
            if i < 2 {
                band.max[a] = band.min[a] + width;
            } else {
                band.min[a] = band.max[a] - width;
            }
            band
        };
        // 筆や形を端から描き始めた時に、作品の大きさを変えない。
        if !trial
            && !self.painting
            && self.state.owner.is_none()
            && self.state.drawing.mode == "選択"
        {
            for i in 0..4 {
                let line = edge(image.expand(5.), i, 6.);
                if line.contains(pos) {
                    hit = Some(Handle::Edge(i));
                }
            }
        }
        let saved = p.screen_layout().ok().flatten();
        if trial
            || saved.is_some()
            || selected.is_some()
            || hit.is_some()
            || self.fitting.drag.is_some()
        {
            let r = self
                .fitting
                .drag
                .as_ref()
                .map(|d| d.current.clone())
                .unwrap_or_else(|| rules(p));
            let Some(result) = plan(p, &r, size) else {
                return trial;
            };
            let screen = |b: Box2| {
                Rect::from_min_size(
                    image.min + vec2(b.at[0] as f32, b.at[1] as f32) * scale,
                    vec2(b.size[0] as f32, b.size[1] as f32) * scale,
                )
            };
            let mut bands = Vec::new();
            for parent in &r.parts {
                let Some(g) = &parent.group else { continue };
                if !p
                    .layer(parent.id)
                    .is_ok_and(|l| l.stage == p.selected_stage() && l.visible)
                {
                    continue;
                }
                let outer = screen(result.rects[&parent.id]);
                let show = selected == Some(parent.id);
                if show {
                    painter.rect_stroke(outer, 0, Stroke::new(1., DARK), StrokeKind::Inside);
                }
                let move_group = show
                    && !trial
                    && p.layer(parent.id)
                        .is_ok_and(|l| !l.fixed && super::panels::active(l));
                if move_group && outer.contains(pos) {
                    hit = Some(Handle::Group(parent.id));
                }
                if g.flow == Flow::Free {
                    continue;
                }
                let a = usize::from(g.flow == Flow::Column);
                let mut previous: Option<Rect> = None;
                for part in r.parts.iter().filter(|v| v.parent == Some(parent.id)) {
                    let b = screen(result.rects[&part.id]);
                    if !trial
                        && b.contains(pos)
                        && (show || selected == Some(part.id))
                        && !self.editing_letters()
                        && p.layer(part.id).is_ok_and(|l| l.visible && !l.fixed)
                    {
                        hit = Some(if move_group {
                            Handle::Group(parent.id)
                        } else {
                            Handle::Move(part.id, parent.id, a)
                        });
                    }
                    if part.detached {
                        continue;
                    }
                    if show
                        && let Some(prev) = previous
                        && b.min[a] >= prev.max[a] - 0.1
                    {
                        let mut gap = prev.union(b);
                        gap.min[a] = prev.max[a];
                        gap.max[a] = b.min[a].max(gap.min[a] + 2.);
                        bands.push((gap, Handle::Gap(parent.id, a)));
                    }
                    previous = Some(b);
                }
                if show {
                    for (i, pad) in g.padding.iter().enumerate() {
                        bands.push((
                            edge(
                                outer,
                                i,
                                (*pad as f32 * scale).max(2.).min(outer.size()[i % 2]),
                            ),
                            Handle::Pad(parent.id, i),
                        ));
                    }
                }
            }
            for (band, handle) in bands {
                let hover = band.expand(2.).contains(pos);
                painter.rect_filled(
                    band,
                    0,
                    DARK.gamma_multiply(if hover { 0.38 } else { 0.16 }),
                );
                if hover && !trial && !matches!(hit, Some(Handle::Edge(_))) {
                    hit = Some(handle);
                }
            }
            for id in result.overflow {
                let b = screen(result.rects[&id]);
                painter.rect_stroke(b, 0, Stroke::new(2., RED), StrokeKind::Inside);
            }
            if self.fitting.drag.is_some() || trial {
                return true;
            }
            if let Some(handle) = hit
                && painter.clip_rect().contains(pos)
            {
                ui.ctx().set_cursor_icon(match handle {
                    Handle::Move(..) | Handle::Group(_) => CursorIcon::Grab,
                    Handle::Gap(_, a) | Handle::Pad(_, a) | Handle::Edge(a) if a % 2 == 0 => {
                        CursorIcon::ResizeHorizontal
                    }
                    _ => CursorIcon::ResizeVertical,
                });
                if pressed && !ui.input(|i| i.modifiers.alt || i.modifiers.shift) {
                    self.fitting.drag = Some(Drag {
                        handle,
                        start: pos,
                        scale,
                        original: r.clone(),
                        current: r,
                        size,
                        initial: size,
                    });
                    return true;
                }
            }
        }
        false
    }
}
impl Drag {
    fn update(&mut self, p: &Project, pos: Pos2, ctrl: bool) {
        let delta = (pos - self.start) / self.scale;
        self.current.clone_from(&self.original);
        let r = &mut self.current;
        match self.handle {
            Handle::Group(id) => {
                if let Some(part) = r.parts.iter_mut().find(|v| v.id == id) {
                    for (axis, offset) in part.offset.iter_mut().enumerate() {
                        *offset = (*offset + f64::from(delta[axis])).clamp(-65536., 65536.);
                    }
                }
            }
            Handle::Edge(i) => {
                let a = i % 2;
                let mut size = dimensions(self.initial);
                size[a] = (size[a] + f64::from(delta[a]) * if i < 2 { -2. } else { 2. })
                    .round()
                    .clamp(1., 16384.);
                self.size = (size[0] as u32, size[1] as u32);
            }
            Handle::Gap(id, i) | Handle::Pad(id, i) => {
                let Some(g) = r
                    .parts
                    .iter_mut()
                    .find(|v| v.id == id)
                    .and_then(|v| v.group.as_mut())
                else {
                    return;
                };
                let v = if matches!(self.handle, Handle::Gap(..)) {
                    &mut g.gap
                } else {
                    &mut g.padding[i]
                };
                *v = (*v + f64::from(delta[i % 2]) * if i < 2 { 1. } else { -1. })
                    .round()
                    .clamp(0., 65536.);
            }
            Handle::Move(id, parent, a) => {
                if delta == Vec2::ZERO {
                    return;
                }
                let Some(original) = plan(p, r, self.initial) else {
                    return;
                };
                let outer = original.rects[&parent];
                let b = original.rects[&id];
                let Some(index) = r.parts.iter().position(|v| v.id == id) else {
                    return;
                };
                let target: [f64; 2] = std::array::from_fn(|i| b.at[i] + f64::from(delta[i]));
                let outside = (0..2).any(|i| {
                    let mid = target[i] + b.size[i] / 2.;
                    mid < outer.at[i] || mid > outer.at[i] + outer.size[i]
                });
                if ctrl || outside || r.parts[index].detached {
                    r.parts[index].detached = true;
                    if let Some(free) = plan(p, r, self.initial) {
                        for (i, t) in target.into_iter().enumerate() {
                            r.parts[index].offset[i] += t - free.rects[&id].at[i];
                        }
                    }
                } else {
                    let moving = r.parts.remove(index);
                    let mut insert = index;
                    for (i, other) in r.parts.iter().enumerate() {
                        if other.parent != Some(parent) || other.detached {
                            continue;
                        }
                        let next = original.rects[&other.id];
                        let cross = 1 - a;
                        let y = target[cross] + b.size[cross] / 2.;
                        if y < next.at[cross]
                            || (y <= next.at[cross] + next.size[cross]
                                && target[a] + b.size[a] / 2. < next.at[a] + next.size[a] / 2.)
                        {
                            insert = i;
                            break;
                        }
                        insert = i + 1;
                    }
                    r.parts.insert(insert, moving);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use theo_core::{FIRST, Kind, Op};

    #[test]
    fn separating_a_vertical_group_keeps_the_positions_and_undo_restores_the_group() {
        let (mut e, mut drag) = row();
        let group = Object(Kind::Layer, 2);
        let r = &mut drag.current;
        let g = r
            .parts
            .iter_mut()
            .find(|v| v.id == group)
            .unwrap()
            .group
            .as_mut()
            .unwrap();
        g.flow = Flow::Column;
        g.gap = 4.;
        e.set_screen_layout(Some(r)).unwrap();
        let before = plan(e.project(), r, (160, 90)).unwrap();
        e.separate_screen_group(group).unwrap();
        let after = plan(e.project(), &rules(e.project()), (160, 90)).unwrap();
        for n in 3..=5 {
            let child = Object(Kind::Layer, n);
            assert_eq!(before.rects[&child], after.rects[&child]);
            assert_eq!(before.original[&child], after.original[&child]);
            assert!(e.project().layer(child).unwrap().parent.is_none());
        }
        e.undo();
        assert_eq!(
            e.project().layer(Object(Kind::Layer, 3)).unwrap().parent,
            Some(group)
        );
    }

    fn row() -> (Editor, Drag) {
        let mut e = Editor::new(Project::new("配置".into(), 160, 90).unwrap());
        let folder = Layer::screen(2, FIRST, "組".into(), Content::Folder);
        let parent = folder.uid();
        let mut ops = vec![Op::Layer(Box::new(folder), 1)];
        for n in 3..=5 {
            let mut l = Layer::screen(n, FIRST, format!("印{n}"), Content::Text);
            l.parent = Some(parent);
            l.values.insert("text".into(), Value::Text("丸".into()));
            l.values.insert("size".into(), Value::Number(10.));
            l.values.insert(
                "position.x".into(),
                Value::Number(120. + (n - 3) as f64 * 10.),
            );
            ops.push(Op::Layer(Box::new(l), ops.len() + 1));
        }
        e.manual(ops).unwrap();
        let mut r = rules(e.project());
        r.parts
            .iter_mut()
            .find(|v| v.id == parent)
            .unwrap()
            .group
            .as_mut()
            .unwrap()
            .flow = Flow::Row;
        e.set_screen_layout(Some(&r)).unwrap();
        (
            e,
            Drag {
                handle: Handle::Move(Object(Kind::Layer, 3), parent, 0),
                start: Pos2::ZERO,
                scale: 1.,
                original: r.clone(),
                current: r,
                size: (160, 90),
                initial: (160, 90),
            },
        )
    }

    #[test]
    fn right_edge_follows_the_drag_and_one_undo_restores_the_picture() {
        let (mut e, mut drag) = row();
        let before = e.project().clone();
        drag.handle = Handle::Edge(2);
        drag.update(&before, pos2(20., 0.), false);
        let mark = Object(Kind::Layer, 5);
        let preview = plan(&before, &drag.current, drag.size).unwrap();
        assert_eq!(preview.rects[&mark].at[0], 180.);
        assert_eq!(e.project().size(), (160, 90));
        e.resize_screen(drag.size, &drag.current).unwrap();
        assert_eq!(e.project().size(), (200, 90));
        e.undo();
        assert!(before.same_art(e.project()));
    }

    #[test]
    fn moving_past_a_neighbour_swaps_the_marks_without_changing_layer_order() {
        let (mut e, mut drag) = row();
        drag.update(e.project(), pos2(12., 0.), false);
        e.set_screen_layout(Some(&drag.current)).unwrap();
        let p = e.project();
        let result = plan(p, &p.screen_layout().unwrap().unwrap(), p.size()).unwrap();
        assert_eq!(result.rects[&Object(Kind::Layer, 3)].at[0], 130.);
        assert_eq!(result.rects[&Object(Kind::Layer, 4)].at[0], 120.);
        assert_eq!(p.layers()[2].id, 3);
    }

    #[test]
    fn a_free_mark_keeps_its_group_and_leaves_no_hole_in_the_row() {
        let (e, mut drag) = row();
        for (x, ctrl) in [(6., true), (-30., false)] {
            drag.update(e.project(), pos2(x, 0.), ctrl);
            let result = plan(e.project(), &drag.current, drag.size).unwrap();
            assert_eq!(
                result.rects[&Object(Kind::Layer, 3)].at[0],
                120. + f64::from(x)
            );
            assert_eq!(result.rects[&Object(Kind::Layer, 4)].at[0], 120.);
            assert_eq!(
                e.project().layer(Object(Kind::Layer, 3)).unwrap().parent,
                Some(Object(Kind::Layer, 2))
            );
        }
    }
}
