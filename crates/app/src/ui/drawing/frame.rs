//! 置いた画像と文字を囲む枠。角で大きさを、上の丸で向きを変える。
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
impl Doc {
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
        let p = self.editor.project();
        let size = p.size();
        let layer = &p.layers()[self.selected_index()];
        let id = layer.uid();
        if self.state.drawing.mode != "選択"
            || !match layer.content {
                Content::Image => layer.values.contains_key("width"),
                Content::Text => !self.editing_letters(),
                _ => false,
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
        let now = shown.layer(id).map_or_else(
            |_| Shown::read(&moved(p, layer), size),
            |l| Shown::read(&moved(shown, l), size),
        );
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
            painter.rect(r, 0., fill, Stroke::new(1.5, color), StrokeKind::Middle);
        }
        let fill = if active == Some(Grip::Turn) {
            RED
        } else {
            WHITE
        };
        painter.circle(knob, 5., fill, Stroke::new(1.5, color));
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
        let Some(base) = Shown::read(&values, size) else {
            return false;
        };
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
                let mut turn = base.turn + angle(at) - angle(start);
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
                let (k, mut ops) = if layer.content == Content::Text {
                    let size = num(&values, "size", 58.);
                    let k = k.clamp(2. / size, 2048. / size);
                    (k, super::lettering::enlarge(&values, id, k))
                } else {
                    let [w, h] = ["width", "height"].map(|k| num(&values, k, 1.).max(1.));
                    let k = k.clamp(4. / w.min(h).max(4.), 65536. / w.max(h));
                    (k, vec![set("width", w * k), set("height", h * k)])
                };
                // 向かいの角を留めたまま広げる。
                for (a, place) in ["position.x", "position.y"].into_iter().enumerate() {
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
        } else if let Some(ops) = motion::transform(self, ops) {
            self.preview_ops(ops);
        }
        if !down {
            self.state.drawing.hold = None;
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
