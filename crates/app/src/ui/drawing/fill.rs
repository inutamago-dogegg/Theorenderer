//! 線で閉じた所を、押した一点から塗る。
use super::*;
use theo_core::region::Region;

/// 押した所とつながる、似た色の画素。見えている絵の色で境を決める。
fn connected((w, h): (u32, u32), frame: &[[u8; 4]], (x, y): (u32, u32), tolerance: u8) -> Region {
    let at = |x: u32, y: u32| (y * w + x) as usize;
    let color = frame[at(x, y)];
    let near = |i: usize| {
        frame[i]
            .iter()
            .zip(color)
            .all(|(a, b)| a.abs_diff(b) <= tolerance)
    };
    let mut inside = vec![false; frame.len()];
    let mut next = vec![(x, y)];
    while let Some((x, y)) = next.pop() {
        if inside[at(x, y)] {
            continue;
        }
        let mut left = x;
        while left > 0 && near(at(left - 1, y)) {
            left -= 1;
        }
        let mut open = [false; 2];
        for x in left..w {
            let i = at(x, y);
            if !near(i) {
                break;
            }
            inside[i] = true;
            for (open, row) in open.iter_mut().zip([y.checked_sub(1), Some(y + 1)]) {
                let Some(row) = row.filter(|&row| row < h) else {
                    continue;
                };
                let i = at(x, row);
                let free = near(i) && !inside[i];
                if free && !*open {
                    next.push((x, row));
                }
                *open = free;
            }
        }
    }
    Region::make((w, h), |x, y| if inside[at(x, y)] { 255 } else { 0 })
}

impl Doc {
    pub(in crate::ui) fn fill_input(&mut self, xy: Vec2) {
        let (w, h) = self.editor.project().size();
        if xy.x >= 0. && xy.y >= 0. && xy.x < w as f32 && xy.y < h as f32 {
            self.state.drawing.fill_at = Some((xy.x as u32, xy.y as u32));
        }
    }
    pub(in crate::ui) fn finish_fill(&mut self, gpu: Option<&Gpu>, ctx: &Context) {
        let Some((x, y)) = self.state.drawing.fill_at.take() else {
            return;
        };
        let Some(gpu) = gpu else { return };
        let p = self.editor.project();
        let size = p.size();
        let Some(frame) = gpu.renderer.try_frame(p, p.workspace.time) else {
            self.state.drawing.fill_at = Some((x, y));
            ctx.request_repaint();
            return;
        };
        let Ok(frame) = frame else {
            self.error = "塗る所を調べられませんでした。".into();
            return;
        };
        let inner = connected(
            size,
            frame.as_chunks::<4>().0,
            (x, y),
            self.state.drawing.tolerance.unwrap_or(24),
        );
        // 線の縁の薄い画素まで塗り、隙間を残さない。
        let mut area = inner.clone();
        area.edge("広げる");
        if let Some(selection) = &self.editor.selection {
            area.combine(selection, "重なり");
        }
        self.pour(&area, Some(&inner));
    }
    /// 今の色を領域に置く。inner の外は、もとの絵の下に入れる。
    pub(super) fn pour(&mut self, area: &Region, inner: Option<&Region>) {
        let drawable = |l: &Layer| {
            l.content == Content::Raster
                && !l.is_gradient()
                && !l.values.contains_key("text")
                && !theo_core::sparks::enabled(l)
        };
        let layer = &self.editor.project().layers()[self.selected_index()];
        if layer.fixed || !layer.visible {
            self.error = "表示していて、固定していないレイヤーを選んでください。".into();
            return;
        }
        if !drawable(layer) {
            self.add_layer();
        }
        let p = self.editor.project();
        let layer = &p.layers()[self.selected_index()];
        if !drawable(layer) {
            return;
        }
        let brush = &p.workspace.brush;
        let [r, g, b] = brush.color;
        let map = render::scene::surface::follow::projection(p, layer);
        let place = |[x, y]: [f64; 2]| {
            let at = map.as_ref().map_or([x, y], |m| m.local([x, y]));
            motion::layer_point(p, layer, Vec2::from(at.map(|v| v as f32))).map(f64::from)
        };
        let op = area.paint(p.size(), layer, [r, g, b, brush.opacity], inner, place);
        self.apply_ops(vec![op]);
    }
}

#[test]
fn a_gap_free_outline_keeps_the_color_inside() {
    let (w, h) = (9, 7);
    let mut frame = vec![[255; 4]; w * h];
    for x in 2..7 {
        for y in 1..6 {
            if x == 2 || x == 6 || y == 1 || y == 5 {
                frame[y * w + x] = [0, 0, 0, 255];
            }
        }
    }
    let inside = connected((w as u32, h as u32), &frame, (4, 3), 24);
    assert_eq!(inside.bounds(), Some([[3., 2.], [6., 5.]]));
    let outside = connected((w as u32, h as u32), &frame, (0, 0), 24);
    assert_eq!(outside.at(8, 6), 255);
    assert_eq!(outside.at(4, 3), 0);
}
