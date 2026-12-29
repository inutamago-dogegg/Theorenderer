use super::{Values, color, num, origin, text};
use theo_core::{Content, Project, Value};

pub(super) fn enabled(v: &Values) -> bool {
    matches!(text(v, "panel_kind"), "bar" | "ring" | "frame")
}

fn count(v: &Values, key: &str, limit: i64) -> usize {
    match v.get(key) {
        Some(Value::Int(n)) => (*n).clamp(1, limit) as usize,
        _ => 1,
    }
}

// 元の絵の透明な余白を除き、枠の四隅だけは元の画素幅を保つ。
struct Ink {
    pixels: Vec<[u8; 4]>,
    stride: usize,
    start: [usize; 2],
    size: [usize; 2],
}
impl Ink {
    fn read(p: &Project, v: &Values, key: &str) -> Option<Self> {
        let layer = p.layer(v.get(key)?.id()?).ok()?;
        let (w, h) = p.size();
        let pixels = match &layer.content {
            Content::Raster => layer
                .expanded_dots((w, h))
                .unwrap_or_else(|| layer.rgba(w, h).as_chunks::<4>().0.to_vec()),
            Content::Vector(lines) => theo_core::drawing::raster(lines, w, h),
            _ => return None,
        };
        let stride = w as usize;
        let mut start = [stride, h as usize];
        let mut end = [0; 2];
        for (i, px) in pixels.iter().enumerate() {
            if px[3] == 0 {
                continue;
            }
            let at = [i % stride, i / stride];
            for a in 0..2 {
                start[a] = start[a].min(at[a]);
                end[a] = end[a].max(at[a] + 1);
            }
        }
        if end[0] == 0 {
            return None;
        }
        Some(Self {
            pixels,
            stride,
            start,
            size: [end[0] - start[0], end[1] - start[1]],
        })
    }
    fn sample(&self, xy: [f64; 2], size: [f64; 2], corner: f64) -> [u8; 4] {
        let [x, y] = std::array::from_fn(|a| {
            let span = self.size[a] as f64;
            let edge = corner.min(span / 2.).min(size[a] / 2.);
            let t = xy[a];
            let s = if t < edge {
                t
            } else if t >= size[a] - edge {
                span - (size[a] - t)
            } else {
                edge + (t - edge) * (span - 2. * edge) / (size[a] - 2. * edge)
            };
            self.start[a] + (s as usize).min(self.size[a] - 1)
        });
        self.pixels[y * self.stride + x]
    }
}

pub(super) fn paint(out: &mut image::RgbaImage, p: &Project, v: &Values) {
    let kind = text(v, "panel_kind");
    let part = text(v, "panel_part");
    let [x, y] = origin(v, out.dimensions());
    let w = num(v, "width", 1.).clamp(1., 65536.);
    let h = num(v, "height", 1.).clamp(1., 65536.);
    let (cx, cy) = (x + w / 2., y + h / 2.);
    let (s, c) = num(v, "rotation", 0.).to_radians().sin_cos();
    let rx = (w * c.abs() + h * s.abs()) / 2.;
    let ry = (h * c.abs() + w * s.abs()) / 2.;
    let thickness = num(v, "stroke", 1.).clamp(0., w.min(h) / 2.);
    let ratio = (num(v, "panel_value", 0.) / num(v, "panel_max", 100.).max(1.)).clamp(0., 1.);
    let ticks = count(v, "panel_ticks", 256) as f64;
    let fill = Ink::read(p, v, "panel_fill");
    let border = Ink::read(p, v, "panel_border");
    let fg = color(v, "color");
    let bg = color(v, "outline");
    for j in (cy - ry) as u32..((cy + ry).ceil() as u32).min(out.height()) {
        for i in (cx - rx) as u32..((cx + rx).ceil() as u32).min(out.width()) {
            let (dx, dy) = (i as f64 + 0.5 - cx, j as f64 + 0.5 - cy);
            let (a, b) = (dx * c + dy * s, dy * c - dx * s);
            let (u, t) = (a + w / 2., b + h / 2.);
            if !(0.0..w).contains(&u) || !(0.0..h).contains(&t) {
                continue;
            }
            let edge = u.min(w - u).min(t.min(h - t));
            let (front, coverage) = if kind == "frame" {
                let horizontal = t.min(h - t) <= u.min(w - u);
                if (part == "ends" && !horizontal) || (part == "sides" && horizontal) {
                    continue;
                }
                (
                    false,
                    if border.is_some() {
                        1.
                    } else {
                        (thickness - edge + 0.5).clamp(0., 1.)
                    },
                )
            } else {
                let (progress, span, alpha) = if kind == "ring" {
                    let r = w.min(h) / 2.;
                    let radius = a.hypot(b);
                    let angle = a.atan2(-b).rem_euclid(std::f64::consts::TAU);
                    (
                        angle / std::f64::consts::TAU,
                        radius * std::f64::consts::TAU,
                        (0.5 + (r - radius).min(radius - r + thickness)).clamp(0., 1.),
                    )
                } else {
                    (u / w, w, (0.5 + edge).min(1.))
                };
                let cell = (progress * ticks).fract();
                let gap = if ticks > 1. {
                    (cell.min(1. - cell) * span / ticks).clamp(0., 1.)
                } else {
                    1.
                };
                let filled = progress < ratio && (kind == "ring" || edge >= thickness);
                if (part == "fill" && !filled) || (part == "track" && filled) {
                    continue;
                }
                (filled, alpha * gap)
            };
            if coverage <= 0. {
                continue;
            }
            let mut pixel = if front {
                fill.as_ref()
                    .map_or(fg, |ink| ink.sample([u, t], [w, h], 0.))
            } else {
                border
                    .as_ref()
                    .map_or(bg, |ink| ink.sample([u, t], [w, h], thickness))
            };
            pixel[3] = (pixel[3] as f64 * coverage).round() as u8;
            out.put_pixel(i, j, image::Rgba(pixel));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use theo_core::{Editor, Op, Tiles};

    #[test]
    fn painted_corners_keep_their_pixel_width_when_the_window_grows() {
        let mut e = Editor::new(Project::new("窓".into(), 48, 24).unwrap());
        let id = e.project().layers()[0].uid();
        let mut pixels = vec![[0u8; 4]; 4096];
        for y in 0..10 {
            for x in 0..10 {
                if !(2..8).contains(&x) || !(2..8).contains(&y) {
                    pixels[y * 64 + x] = [if x < 2 { 220 } else { 40 }, 60, 90, 255];
                }
            }
        }
        e.manual(vec![Op::PatchTiles(id, Tiles::from([(0, pixels.into())]))])
            .unwrap();
        let mut v = Values::from([
            ("panel_kind".into(), Value::Text("frame".into())),
            ("panel_border".into(), Value::Ref(Some(id))),
            ("height".into(), Value::Number(18.)),
            ("stroke".into(), Value::Number(2.)),
        ]);
        for width in [16, 42] {
            v.insert("width".into(), Value::Number(width as f64));
            let mut out = image::RgbaImage::new(48, 24);
            paint(&mut out, e.project(), &v);
            assert_eq!(out.get_pixel(1, 1)[0], 220);
            assert_eq!(out.get_pixel(2, 1)[0], 40);
            assert_eq!(out.get_pixel(width - 1, 17)[3], 255);
            assert_eq!(out.get_pixel(width / 2, 9)[3], 0);
        }
    }

    #[test]
    fn a_hidden_drawing_supplies_only_the_filled_length() {
        let mut e = Editor::new(Project::new("帯".into(), 40, 10).unwrap());
        let id = e.project().layers()[0].uid();
        let mut pixels = vec![[0u8; 4]; 4096];
        pixels[3 * 64 + 7] = [230, 30, 80, 255];
        e.manual(vec![
            Op::PatchTiles(id, Tiles::from([(0, pixels.into())])),
            Op::Set(id.at("visible"), Value::Bool(false)),
        ])
        .unwrap();
        let mut v = Values::from([
            ("panel_kind".into(), Value::Text("bar".into())),
            ("panel_fill".into(), Value::Ref(Some(id))),
            ("width".into(), Value::Number(40.)),
            ("height".into(), Value::Number(10.)),
            ("outline".into(), Value::Color([0., 0., 0., 1.])),
        ]);
        for (amount, last) in [(25., 10), (75., 30)] {
            v.insert("panel_value".into(), Value::Number(amount));
            let mut out = image::RgbaImage::new(40, 10);
            paint(&mut out, e.project(), &v);
            assert_eq!(out.get_pixel(last - 1, 5).0, [230, 30, 80, 255]);
            assert_eq!(out.get_pixel(last, 5).0, [0, 0, 0, 255]);
        }
    }

    #[test]
    fn half_a_turn_fills_only_the_right_side_and_preserves_the_hole() {
        let p = Project::new("残り".into(), 40, 40).unwrap();
        let v = Values::from([
            ("panel_kind".into(), Value::Text("ring".into())),
            ("panel_value".into(), Value::Number(50.)),
            ("width".into(), Value::Number(40.)),
            ("height".into(), Value::Number(40.)),
            ("stroke".into(), Value::Number(6.)),
            ("color".into(), Value::Color([1., 0., 0., 1.])),
            ("outline".into(), Value::Color([0., 0., 1., 1.])),
        ]);
        let mut out = image::RgbaImage::new(40, 40);
        paint(&mut out, &p, &v);
        assert_eq!(out.get_pixel(37, 20).0, [255, 0, 0, 255]);
        assert_eq!(out.get_pixel(3, 20).0, [0, 0, 255, 255]);
        assert_eq!(out.get_pixel(20, 20)[3], 0);
    }
}
