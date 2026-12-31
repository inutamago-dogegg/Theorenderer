//! 置いた画像、文字、筆の絵、形を囲む枠。角で大きさを、上の丸で向きを変える。
use super::lettering::{Values, moved, num};
use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Grip {
    Corner(usize),
    Turn,
}
pub(super) struct Hold {
    layer: u64,
    grip: Grip,
    start: XY,
}
/// 中心、幅と高さの半分、向き。
struct Shown {
    center: XY,
    half: XY,
    turn: f64,
    /// 位置の値が指す点。
    origin: XY,
}
impl Shown {
    /// 文字が一つもない時は枠を出さない。
    fn read(v: &Values, size: (u32, u32)) -> Option<Self> {
        let origin = render::lettering::origin(v, size);
        let [x, y, w, h] = if v.contains_key("text") {
            let all = render::lettering::letter_boxes(v, size)
                .into_iter()
                .map(|[x, y, w, h]| Rect::from_min_size(pos2(x, y), vec2(w, h)))
                .reduce(Rect::union)?;
            [all.min.x, all.min.y, all.width(), all.height()].map(f64::from)
        } else {
            let [w, h] = ["width", "height"].map(|k| num(v, k, 1.).max(1.));
            [origin[0], origin[1], w, h]
        };
        let scale = ["scale.x", "scale.y"].map(|k| num(v, k, 1.).abs());
        Some(Self {
            center: [x + w / 2., y + h / 2.],
            half: [w * scale[0] / 2., h * scale[1] / 2.],
            turn: num(v, "rotation", 0.),
            origin,
        })
    }
    fn at(&self, [x, y]: XY) -> XY {
        let (s, c) = self.turn.to_radians().sin_cos();
        [
            self.center[0] + x * c - y * s,
            self.center[1] + x * s + y * c,
        ]
    }
    fn corners(&self) -> [XY; 4] {
        let [w, h] = self.half;
        [[-w, -h], [w, -h], [w, h], [-w, h]].map(|p| self.at(p))
    }
}
/// 調べたレイヤーと作品の版、その時の範囲。
pub(super) type Painted = ((u64, u64), Option<[XY; 2]>);
/// 筆で描いた絵の、動かす前の範囲。
fn painted(layer: &Layer) -> Option<[XY; 2]> {
    let side = theo_core::SIDE as usize;
    let mut r = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for (&key, tile) in layer.tiles() {
        let (x, y) = (key as u32 as usize * side, (key >> 32) as usize * side);
        for (j, row) in tile.chunks_exact(side).enumerate() {
            let Some(left) = row.iter().position(|c| c[3] > 0) else {
                continue;
            };
            let right = row.iter().rposition(|c| c[3] > 0).unwrap() + 1;
            r[0] = r[0].min((x + left) as f64);
            r[1] = r[1].min((y + j) as f64);
            r[2] = r[2].max((x + right) as f64);
            r[3] = r[3].max((y + j + 1) as f64);
        }
    }
    (r[0] < r[2]).then_some([[r[0], r[1]], [r[2], r[3]]])
}
/// 描いた範囲を、今の位置、向き、大きさで囲む。
fn around([lo, hi]: [XY; 2], pose: geo::Pose) -> Shown {
    let mid = [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.];
    let center = pose.screen(mid);
    let [right, below] = [[hi[0], mid[1]], [mid[0], hi[1]]].map(|q| {
        let q = pose.screen(q);
        [q[0] - center[0], q[1] - center[1]]
    });
    Shown {
        center,
        half: [right[0].hypot(right[1]), below[0].hypot(below[1])],
        turn: right[1].atan2(right[0]).to_degrees(),
        origin: center,
    }
}
impl Doc {
    fn painted(&mut self) -> Option<[XY; 2]> {
        let p = self.editor.project();
        let layer = &p.layers()[self.selected_index()];
        let linked = |i: &theo_core::Item| i.link("layer") == Some(layer.uid());
        if self.state.drawing.mode != "選択"
            || layer.content != Content::Raster
            || layer.is_gradient()
            || layer.dot_size(p.size()).is_some()
            || layer.is_reel()
            || p.reel_of(layer).is_some()
            || layer.values.contains_key("mechanism")
            || self.editor.selection.is_some()
            || p.items(Kind::Paint).any(linked)
        {
            return None;
        }
        let key = (layer.id, p.revision);
        if self.state.drawing.painted.is_none_or(|(old, _)| old != key) {
            self.state.drawing.painted = Some((key, painted(layer)));
        }
        self.state.drawing.painted.and_then(|(_, area)| area)
    }
    /// 枠の印を押すか引いている間はtrue。
    pub(in crate::ui) fn picture_frame(
        &mut self,
        ui: &Ui,
        painter: &Painter,
        image: Rect,
        pos: Pos2,
        pressed: bool,
        down: bool,
    ) -> bool {
        let area = self.painted();
        let p = self.editor.project();
        let size = p.size();
        let layer = &p.layers()[self.selected_index()];
        let id = layer.uid();
        if self.state.drawing.mode != "選択"
            || !match layer.content {
                Content::Image => layer.values.contains_key("width"),
                Content::Text => !self.editing_letters(),
                _ => area.is_some(),
            }
            || !layer.visible
            || layer.fixed
            || super::super::panels::active(layer)
            || render::scene::surface::follow::owner(p, layer).is_some()
            || self.state.playing && self.state.drawing.hold.is_none()
        {
            self.state.drawing.hold = None;
            return false;
        }
        let zoom = f64::from(image.width()) / f64::from(size.0);
        let to = |q: XY| image.min + Vec2::from(q.map(|n| (n * zoom) as f32));
        let from = |q: Pos2| <[f32; 2]>::from(q - image.min).map(|n| f64::from(n) / zoom);
        let shown = self.displayed();
        let read = |p: &Project, l: &Layer| match area {
            Some(area) => Some(around(area, geo::pose(p, l, None))),
            None => Shown::read(&moved(p, l), size),
        };
        let now = shown
            .layer(id)
            .map_or_else(|_| read(p, layer), |l| read(shown, l));
        let Some(now) = now else {
            self.state.drawing.hold = None;
            return false;
        };
        let corners = now.corners().map(to);
        let top = corners[0].lerp(corners[1], 0.5);
        let up = Vec2::angled((now.turn as f32 - 90.).to_radians());
        // 端まで広げた写真でも、回す印は見えている所に置く。
        let view = painter.clip_rect().shrink(10.);
        let out = top + up * 24.;
        let knob = if view.contains(out) {
            out
        } else {
            let middle = to(now.center);
            (0..=20)
                .map(|i| top.lerp(middle, i as f32 / 20.))
                .find(|&q| view.contains(q) && view.contains(q + up * 24.))
                .unwrap_or(out)
        };
        let hit = |q: Pos2, r: f32| q.distance(pos) <= r;
        // 小さな題字でも、真ん中を引けば動かせる。
        let short = corners[0]
            .distance(corners[1])
            .min(corners[0].distance(corners[3]));
        let reach = (short * 0.3).clamp(4., 9.);
        let grip = if hit(knob, 9.) {
            Some(Grip::Turn)
        } else {
            corners
                .iter()
                .position(|&q| hit(q, reach))
                .map(Grip::Corner)
        };
        let held = self.state.drawing.hold.as_ref().map(|h| h.grip);
        let color = ui.visuals().selection.stroke.color;
        // 白い紙の上でも暗い絵の上でも見えるように、暗い縁を敷く。
        let edge = Color32::from_black_alpha(150);
        painter.add(Shape::closed_line(corners.to_vec(), Stroke::new(3., edge)));
        painter.line_segment([top, knob], Stroke::new(3., edge));
        painter.circle_filled(knob, 7., edge);
        for q in corners {
            painter.rect_filled(Rect::from_center_size(q, Vec2::splat(10.)), 0., edge);
        }
        painter.add(Shape::closed_line(corners.to_vec(), Stroke::new(1., color)));
        painter.line_segment([top, knob], Stroke::new(1., color));
        let active = held.or(grip);
        for (i, q) in corners.into_iter().enumerate() {
            let fill = if active == Some(Grip::Corner(i)) {
                RED
            } else {
                WHITE
            };
            let r = Rect::from_center_size(q, Vec2::splat(9.));
            painter.rect(r, 0., fill, Stroke::new(1.5, edge), StrokeKind::Middle);
        }
        let fill = if active == Some(Grip::Turn) {
            RED
        } else {
            WHITE
        };
        painter.circle(knob, 5., fill, Stroke::new(1.5, edge));
        match active {
            Some(Grip::Turn) => ui.ctx().set_cursor_icon(CursorIcon::Grab),
            Some(Grip::Corner(i)) => {
                let away = corners[i] - to(now.center);
                ui.ctx().set_cursor_icon(if away.x * away.y > 0. {
                    CursorIcon::ResizeNwSe
                } else {
                    CursorIcon::ResizeNeSw
                });
            }
            None => {}
        }
        if pressed && let Some(grip) = grip {
            self.state.drawing.hold = Some(Hold {
                layer: id.1,
                grip,
                start: from(pos),
            });
        }
        let Some(hold) = &self.state.drawing.hold else {
            return false;
        };
        if hold.layer != id.1 || ui.input(|i| !i.focused || i.key_pressed(Key::Escape)) {
            self.state.drawing.hold = None;
            self.cancel_preview();
            return true;
        }
        let p = self.editor.project();
        let layer = &p.layers()[self.selected_index()];
        let values = moved(p, layer);
        let base = match area {
            Some(area) => Some(around(area, geo::pose(p, layer, None))),
            None => Shown::read(&values, size),
        };
        let Some(base) = base else {
            return false;
        };
        // 画面の上で動かさない点と、その描いた時の位置。
        let mut fixed = area.map(|[lo, hi]| {
            let mid = [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.];
            (base.center, mid)
        });
        let (at, start) = (from(pos), hold.start);
        let set = |k: &str, n: f64| Op::Set(id.at(k), Value::Number(n));
        let ops = match hold.grip {
            _ if at == start => vec![],
            Grip::Turn => {
                let angle = |q: XY| {
                    (q[1] - base.center[1])
                        .atan2(q[0] - base.center[0])
                        .to_degrees()
                };
                let mut turn = num(&values, "rotation", 0.) + angle(at) - angle(start);
                if ui.input(|i| i.modifiers.shift) {
                    turn = (turn / 15.).round() * 15.;
                }
                vec![set("rotation", (turn + 180.).rem_euclid(360.) - 180.)]
            }
            Grip::Corner(i) => {
                let corners = base.corners();
                let (o, c) = (corners[(i + 2) % 4], corners[i]);
                let across = [c[0] - o[0], c[1] - o[1]];
                let q = [
                    c[0] + at[0] - start[0] - o[0],
                    c[1] + at[1] - start[1] - o[1],
                ];
                let k = (q[0] * across[0] + q[1] * across[1]) / across[0].hypot(across[1]).powi(2);
                if let Some([lo, hi]) = area {
                    let far = [
                        [hi[0], hi[1]],
                        [lo[0], hi[1]],
                        [lo[0], lo[1]],
                        [hi[0], lo[1]],
                    ];
                    fixed = Some((o, far[i]));
                }
                let (k, mut ops) = if area.is_some() {
                    let now = ["scale.x", "scale.y"].map(|k| (k, num(&values, k, 1.)));
                    let k = k.clamp(0.02, 50.);
                    (k, now.map(|(name, n)| set(name, n * k)).to_vec())
                } else if layer.content == Content::Text {
                    let size = num(&values, "size", 58.);
                    let k = k.clamp(2. / size, 2048. / size);
                    (k, super::lettering::enlarge(&values, id, k))
                } else {
                    let [w, h] = ["width", "height"].map(|k| num(&values, k, 1.).max(1.));
                    let k = k.clamp(4. / w.min(h).max(4.), 65536. / w.max(h));
                    (k, vec![set("width", w * k), set("height", h * k)])
                };
                // 向かいの角を留めたまま広げる。
                let places = ["position.x", "position.y"].into_iter().enumerate();
                for (a, place) in places.filter(|_| area.is_none()) {
                    let center = o[a] + across[a] * k / 2.;
                    let origin = center - k * (base.center[a] - base.origin[a]);
                    let now = num(&values, place, 0.);
                    ops.push(set(place, now + origin - base.origin[a]));
                }
                ops
            }
        };
        if ops.is_empty() {
            self.cancel_preview();
        } else if let Some(ops) = motion::transform(self, ops)
            && let Some(ops) = self.pinned(id, fixed, ops)
        {
            self.preview_ops(ops);
        }
        if !down {
            self.state.drawing.hold = None;
            self.commit_preview();
        }
        true
    }
    /// 回した後や広げた後も、決めた点が同じ所に見えるように位置を直す。
    fn pinned(
        &mut self,
        id: theo_core::Id,
        fixed: Option<(XY, XY)>,
        mut ops: Vec<Op>,
    ) -> Option<Vec<Op>> {
        let Some((to, local)) = fixed else {
            return Some(ops);
        };
        let p = self.editor.project();
        let mut trial = theo_core::Editor::new(p.clone());
        trial.manual(ops.clone()).ok()?;
        let now = trial.project();
        let at = geo::pose(now, now.layer(id).ok()?, None).screen(local);
        let values = moved(p, p.layer(id).ok()?);
        let shift = ["position.x", "position.y"]
            .into_iter()
            .enumerate()
            .map(|(a, k)| {
                let n = num(&values, k, 0.) + to[a] - at[a];
                Op::Set(id.at(k), Value::Number(n))
            })
            .collect();
        ops.extend(motion::transform(self, shift)?);
        Some(ops)
    }
    /// 選んだ形の外側に角の印を出し、引くと幅と高さを変える。
    pub(in crate::ui) fn shape_frame(
        &mut self,
        ui: &Ui,
        painter: &Painter,
        image: Rect,
        pos: Pos2,
        pressed: bool,
        down: bool,
    ) -> bool {
        let p = self.editor.project();
        let layer = &p.layers()[self.selected_index()];
        let id = layer.uid();
        let state = &self.state.drawing;
        let picked = state
            .selected
            .filter(|(l, _)| *l == id.1 && state.also_selected.is_empty());
        let (Some((_, line)), Some(lines)) = (picked, vector(layer)) else {
            self.state.drawing.stretch = None;
            return false;
        };
        let Some(n) = lines.iter().position(|l| l.id == line) else {
            return false;
        };
        if state.mode != "選択"
            || state.drag.is_some()
            || layer.fixed
            || !layer.visible
            || lines[n].points.len() < 2
            || lines[n].style.unite
            || lines[n].style.contour.is_some()
            || render::scene::surface::follow::owner(p, layer).is_some()
            || self.state.playing && state.stretch.is_none()
        {
            self.state.drawing.stretch = None;
            return false;
        }
        let zoom = f64::from(image.width()) / f64::from(p.size().0);
        let pose = geo::pose(p, layer, None);
        let shown = self.displayed();
        let now = shown.layer(id).ok().and_then(vector);
        let now = now.and_then(|v| v.iter().find(|l| l.id == line));
        let [lo, hi] = geo::bounds(&now.unwrap_or(&lines[n]).points);
        let box_of = around([lo, hi], pose);
        // 点を直接引く印と重ならないよう、少し外に置く。
        let room = 11. / zoom;
        let corners = Shown {
            half: box_of.half.map(|n| n + room),
            ..box_of
        }
        .corners()
        .map(|q| image.min + Vec2::from(q.map(|n| (n * zoom) as f32)));
        let hit = corners.iter().position(|q| q.distance(pos) <= 7.);
        let held = self.state.drawing.stretch.map(|(i, _)| i);
        let color = ui.visuals().selection.stroke.color;
        let edge = Color32::from_black_alpha(150);
        painter.add(Shape::closed_line(corners.to_vec(), Stroke::new(3., edge)));
        painter.add(Shape::closed_line(corners.to_vec(), Stroke::new(1., color)));
        for (i, q) in corners.into_iter().enumerate() {
            let on = held.or(hit) == Some(i);
            painter.rect(
                Rect::from_center_size(q, Vec2::splat(9.)),
                0.,
                if on { RED } else { WHITE },
                Stroke::new(1.5, edge),
                StrokeKind::Middle,
            );
        }
        if let Some(i) = held.or(hit) {
            let away = corners[i] - corners[(i + 2) % 4];
            ui.ctx().set_cursor_icon(if away.x * away.y > 0. {
                CursorIcon::ResizeNwSe
            } else {
                CursorIcon::ResizeNeSw
            });
        }
        let at = <[f32; 2]>::from(pos - image.min).map(|n| f64::from(n) / zoom);
        let at = pose.local(at);
        if pressed && let Some(i) = hit {
            self.state.drawing.stretch = Some((i, at));
        }
        let Some((i, start)) = self.state.drawing.stretch else {
            return false;
        };
        if ui.input(|i| !i.focused || i.key_pressed(Key::Escape)) {
            self.state.drawing.stretch = None;
            self.cancel_preview();
            return true;
        }
        let p = self.editor.project();
        let Some(lines) = vector(&p.layers()[self.selected_index()]) else {
            return false;
        };
        let [lo, hi] = geo::bounds(&lines[n].points);
        // 角の順は左上、右上、右下、左下。
        let right = [false, true, true, false][i];
        let below = i >= 2;
        let old = geo::sub(hi, lo);
        let by = geo::sub(at, start);
        let mut size = [
            old[0] + if right { by[0] } else { -by[0] },
            old[1] + if below { by[1] } else { -by[1] },
        ];
        if ui.input(|i| i.modifiers.shift) && old[0] > 0. && old[1] > 0. {
            let k = (size[0] / old[0]).max(size[1] / old[1]);
            size = old.map(|n| n * k);
        }
        let size: XY = std::array::from_fn(|a| if old[a] > 0. { size[a].max(1.) } else { 0. });
        if by == [0.; 2] {
            self.cancel_preview();
        } else {
            let mut next = lines.clone();
            resize_line(&mut next[n], size, false);
            let shift = [
                if right { 0. } else { old[0] - size[0] },
                if below { 0. } else { old[1] - size[1] },
            ];
            for point in &mut next[n].points {
                point.xy = geo::add(point.xy, shift);
            }
            self.preview_ops(vec![Op::Lines(id, next)]);
        }
        if !down {
            self.state.drawing.stretch = None;
            self.commit_preview();
        }
        true
    }
    pub(in crate::ui) fn cover_button(&mut self, ui: &mut Ui) {
        let layer = &self.editor.project().layers()[self.selected_index()];
        if layer.content == Content::Image
            && layer.values.contains_key("width")
            && !super::super::panels::active(layer)
            && self.selection().iter().all(|id| *id == layer.uid())
        {
            let button = Button::new(super::lettering::COVER);
            if ui.add_enabled(!layer.fixed, button).clicked() {
                self.cover_picture();
            }
        }
    }
    /// 比を保ったまま、作品の全体を隙間なく覆う。
    pub(super) fn cover_picture(&mut self) {
        let p = self.editor.project();
        let layer = &p.layers()[self.selected_index()];
        let id = layer.uid();
        let v = moved(p, layer);
        let (w, h) = p.size();
        let side = [f64::from(w), f64::from(h)];
        let old = ["width", "height"].map(|k| num(&v, k, 1.).max(1.));
        let k = (side[0] / old[0]).max(side[1] / old[1]);
        let origin = render::lettering::origin(&v, (w, h));
        let mut ops = vec![];
        for (a, (dim, place)) in [("width", "position.x"), ("height", "position.y")]
            .into_iter()
            .enumerate()
        {
            let to = (side[a] - old[a] * k) / 2.;
            ops.push(Op::Set(id.at(dim), Value::Number(old[a] * k)));
            ops.push(Op::Set(
                id.at(place),
                Value::Number(num(&v, place, 0.) + to - origin[a]),
            ));
        }
        ops.push(Op::Set(id.at("rotation"), Value::Number(0.)));
        arrange::apply(self, ops);
    }
}
