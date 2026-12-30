//! 立体が通る道筋を、カメラから見える位置に出し、絵の上で直す。
use super::{
    path::{Grip, change, number, segment, times},
    *,
};
use glam::{Mat4, Vec3};
use theo_core::Id as Target;

const AXES: [&str; 3] = ["position.x", "position.y", "position.z"];
const BLUE: Color32 = Color32::from_rgb(16, 105, 151);
const GOLD: Color32 = Color32::from_rgb(206, 85, 26);

/// 絵を映すカメラと、物が入っている組の置き方。
#[derive(Clone, Copy)]
pub(in crate::ui) struct Lens {
    pub view: Mat4,
    pub parent: Mat4,
    pub rect: Rect,
}
impl Lens {
    fn see(&self, local: Vec3) -> Option<Pos2> {
        let v = self
            .view
            .project_point3(self.parent.transform_point3(local));
        let r = self.rect;
        (v.is_finite() && (0. ..=1.).contains(&v.z))
            .then(|| r.center() + vec2(v.x * r.width(), -v.y * r.height()) * 0.5)
    }
    /// 奥行きを保ったまま、画面の位置を物の位置へ戻す。
    fn place(&self, pos: Pos2, like: Vec3) -> Vec3 {
        let z = self
            .view
            .project_point3(self.parent.transform_point3(like))
            .z;
        let uv = (pos - self.rect.min) / self.rect.size();
        let world =
            self.view
                .inverse()
                .project_point3(Vec3::new(2. * uv.x - 1., 1. - 2. * uv.y, z));
        self.parent.inverse().transform_point3(world)
    }
}
fn at(p: &Project, id: Target, t: Time) -> Vec3 {
    Vec3::from_array(AXES.map(|k| {
        (number(p, &id.at(k), t) + p.motion_factor(id, &k.replace("position", "motion"))) as f32
    }))
}
fn grips(p: &Project, id: Target, ts: &[Time]) -> Vec<(Grip, Vec3)> {
    let now = p.workspace.time * p.motion_factor(id, "motion.speed");
    let grip = |time, handle| Grip {
        pos: Pos2::ZERO,
        time,
        handle,
    };
    // 今のコマの点は、物を動かす取っ手と重なるので、取っ手に任せる。
    let mut out: Vec<_> = ts
        .iter()
        .filter(|t| (t.seconds() - now).abs() > 1e-7)
        .map(|&t| (grip(t, None), at(p, id, t)))
        .collect();
    for pair in ts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let parts = AXES.map(|k| segment(p, id, a, b, k));
        for h in 0..2 {
            let bend = parts
                .each_ref()
                .map(|(_, _, span, curve)| (span * curve[h][1]) as f32);
            out.push((grip(a, Some((b, h))), at(p, id, a) + Vec3::from_array(bend)));
        }
    }
    out
}
/// 道筋を描く。点をつまんだ時は真を返し、物の移動や選択に渡さない。
pub(in crate::ui) fn edit(
    d: &mut Doc,
    ui: &Ui,
    resp: &Response,
    id: Target,
    lens: Lens,
    edge: &[Pos2],
) -> bool {
    let view = &d.state.motion.view;
    if !d.state.motion.open || !view.open {
        d.state.motion.view.space = None;
        return false;
    }
    let clicked = resp.clicked();
    if (clicked || resp.drag_started_by(PointerButton::Primary))
        && let Some(start) = ui.input(|i| i.pointer.press_origin())
    {
        let p = d.editor.project();
        let ts = times(p, id, &AXES);
        d.state.motion.view.space = grips(p, id, &ts)
            .into_iter()
            .filter_map(|(g, v)| {
                let far = lens.see(v)?.distance(start);
                (far < 9.).then_some((far, g, v))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, g, v)| (start, g, v));
        d.state.playing &= d.state.motion.view.space.is_none();
    }
    let held = d.state.motion.view.space;
    if clicked {
        // 点を押しただけなら、その時刻を見せる。後ろの物は選ばない。
        d.state.motion.view.space = None;
        if let Some((_, g, _)) = held {
            let speed = d.editor.project().motion_factor(id, "motion.speed");
            seek(d, g.time.seconds() / speed);
        }
    } else if let Some((start, g, v)) = held {
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            d.state.motion.view.space = None;
            d.cancel_preview();
        } else {
            let pos = resp.interact_pointer_pos().unwrap_or(start);
            let moved = lens.place(pos, v) - lens.place(start, v);
            let ops = change(
                d.editor.project(),
                id,
                g,
                &AXES,
                // 画面に平行な動きに混じる、計算の端数を除く。
                &moved
                    .to_array()
                    .map(|x| if x.abs() < 1e-5 { 0. } else { f64::from(x) }),
            );
            if ops.is_empty() {
                d.cancel_preview()
            } else {
                d.preview_ops(ops)
            }
            if resp.drag_stopped() {
                d.state.motion.view.space = None;
                d.commit_preview()
            }
        }
    }
    let p = timeline(d);
    let ts = times(p, id, &AXES);
    let (Some(first), Some(last)) = (ts.first(), ts.last()) else {
        return held.is_some();
    };
    let g = ui.painter_at(ui.clip_rect().intersect(lens.rect));
    let speed = p.motion_factor(id, "motion.speed");
    let f = fps(p);
    let view = &d.state.motion.view;
    if view.ghosts
        && let Some(now) = lens.see(at(p, id, (p.workspace.time * speed).into()))
    {
        for n in (1..=view.count.min(16)).rev() {
            for (sign, color) in [(-1., BLUE), (1., GOLD)] {
                let t = p.workspace.time + sign * f64::from(n * view.step.min(120)) / f;
                if t < 0. || t >= duration(p) {
                    continue;
                }
                let Some(then) = lens.see(at(p, id, (t * speed).into())) else {
                    continue;
                };
                let fade = 1. - view.fade * (n - 1) as f32 / view.count as f32;
                for point in edge {
                    g.circle_filled(*point + (then - now), 1.2, color.gamma_multiply(fade));
                }
            }
        }
    }
    let step = speed / f;
    let from = (first.seconds() / step).ceil();
    let count = ((last.seconds() / step).floor() - from + 1.).max(0.) as usize;
    let dots: Vec<_> = (0..count)
        .step_by(count.div_ceil(4096).max(1))
        .filter_map(|i| lens.see(at(p, id, ((from + i as f64) * step).into())))
        .collect();
    g.add(Shape::line(dots.clone(), Stroke::new(3., WHITE)));
    g.add(Shape::line(dots.clone(), Stroke::new(1.3, BLUE)));
    for pos in dots {
        g.circle_filled(pos, 1.8, BLUE);
    }
    for (grip, v) in grips(p, id, &ts).iter().rev() {
        let Some(pos) = lens.see(*v) else { continue };
        if let Some((b, h)) = grip.handle {
            if let Some(root) = lens.see(at(p, id, if h == 0 { grip.time } else { b })) {
                g.line_segment([root, pos], Stroke::new(1., GOLD));
            }
            g.circle(pos, 4., WHITE, Stroke::new(1.6, GOLD));
        } else {
            g.circle(pos, 5., BLUE, Stroke::new(1.5, WHITE));
        }
    }
    held.is_some()
}
