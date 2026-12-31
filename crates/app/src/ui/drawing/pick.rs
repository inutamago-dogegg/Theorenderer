//! 選択の道具で押した所にある形や文字の、レイヤーを選ぶ。
use super::*;

impl Doc {
    /// 今のレイヤーの絵や、動かす印の上でなければ、押した所で一番上にある物へ移る。
    pub(in crate::ui) fn pick_layer(&mut self, xy: XY, zoom: f32) {
        let p = self.editor.project();
        let now = p.workspace.selected;
        let near = 10. / zoom;
        let at = Vec2::from(xy.map(|n| n as f32)).to_pos2();
        let current = &p.layers()[self.selected_index()];
        if vector(current).is_some() {
            let pose = geo::pose(p, current, None);
            if let Some(map) = render::scene::surface::follow::projection(p, current)
                && let Some(line) = vector(current)
                    .into_iter()
                    .flatten()
                    .find(|l| self.state.drawing.selected == Some((now, l.id)))
                && line.points.iter().any(|pt| {
                    [[0.; 2], pt.handles[0], pt.handles[1]].iter().any(|&v| {
                        let q = map.screen(pose.screen(geo::add(pt.xy, v)));
                        Vec2::from(q.map(|n| n as f32)).to_pos2().distance(at) < near
                    })
                })
            {
                return;
            }
        } else if matches!(
            current.content,
            Content::Text | Content::Image | Content::Shape
        ) && arrange::bounds(p, current)
            .is_some_and(|r| r.expand(near).contains(at) && !r.shrink(near).contains(at))
        {
            return;
        }
        let frame = geo::frame_number(p, p.workspace.time);
        let found = p.layers().iter().rev().find(|l| {
            if l.stage != p.selected_stage()
                || !l.visible
                || !p.shown_at(l, p.workspace.time)
                || l.fixed
                || theo_core::sparks::enabled(l)
                // 背景に敷いた色は、動かそうとした物の後ろにあるだけなので選ばない。
                || l.is_gradient() && l.id != now
            {
                return false;
            }
            match &l.content {
                Content::Vector(lines) => {
                    let Some(map) = render::scene::surface::follow::projection(p, l) else {
                        return false;
                    };
                    let q = geo::pose(p, l, None).local(map.local(xy));
                    map.visible(xy)
                        && lines.iter().any(|line| {
                            line.style.frame.is_none_or(|f| f == frame)
                                && geo::hit(line, q, 5. / zoom as f64)
                        })
                }
                Content::Text | Content::Image | Content::Shape => {
                    arrange::bounds(p, l).is_some_and(|r| r.contains(at))
                }
                Content::Raster if l.id == now || p.reel_of(l).is_some() => {
                    arrange::bounds(p, l).is_some_and(|r| r.contains(at))
                }
                _ => false,
            }
        });
        if let Some(id) = found.map(|l| l.uid()).filter(|id| id.1 != now) {
            self.state.drawing.selected = None;
            self.state.drawing.also_selected.clear();
            self.editor.workspace().selected = id.1;
            self.select([id]);
            self.reveal = true;
            self.refresh = true;
        }
    }
}
