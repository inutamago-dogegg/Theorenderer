use crate::{
    Layer, Value,
    drawing::{Pose, XY},
};
pub const STOPS: [(&str, &str, &str); 8] = [
    ("gradient_on0", "gradient_color0", "gradient_pos0"),
    ("gradient_on1", "gradient_color1", "gradient_pos1"),
    ("gradient_on2", "gradient_color2", "gradient_pos2"),
    ("gradient_on3", "gradient_color3", "gradient_pos3"),
    ("gradient_on4", "gradient_color4", "gradient_pos4"),
    ("gradient_on5", "gradient_color5", "gradient_pos5"),
    ("gradient_on6", "gradient_color6", "gradient_pos6"),
    ("gradient_on7", "gradient_color7", "gradient_pos7"),
];
impl Layer {
    pub fn is_gradient(&self) -> bool {
        self.content == crate::Content::Shape && self.values.contains_key("gradient_start")
    }
}
pub struct Gradient {
    pub ends: [XY; 2],
    pub circle: bool,
    pub stops: Vec<(usize, f64, [f64; 4])>,
    /// 画面の色に直した帯。画素ごとの重い計算を避ける。
    band: Vec<[f32; 4]>,
}
const BAND: usize = 4096;
impl Gradient {
    pub fn read<'a>(get: impl Fn(&str) -> Option<&'a Value>) -> Option<Self> {
        let point = |k: &str| match get(k)? {
            Value::Vec2(p) => Some(*p),
            _ => None,
        };
        let mut stops = Vec::new();
        for (i, (on, color, pos)) in STOPS.into_iter().enumerate() {
            if get(on) == Some(&Value::Bool(true))
                && let Some(Value::Color(c)) = get(color)
                && let Some(Value::Number(t)) = get(pos)
            {
                stops.push((i, (*t / 100.).clamp(0., 1.), *c));
            }
        }
        stops.sort_by(|a, b| a.1.total_cmp(&b.1));
        if stops.len() < 2 {
            return None;
        }
        Some(Self::new(
            [point("gradient_start")?, point("gradient_end")?],
            get("gradient_circle") == Some(&Value::Bool(true)),
            stops,
        ))
    }
    fn new(ends: [XY; 2], circle: bool, stops: Vec<(usize, f64, [f64; 4])>) -> Self {
        let mut g = Self {
            ends,
            circle,
            stops,
            band: vec![],
        };
        g.band = (0..=BAND)
            .map(|i| {
                let mut c = g.sample(i as f64 / BAND as f64);
                for channel in &mut c[..3] {
                    *channel = if *channel >= 1. {
                        1.
                    } else if *channel <= 0.0031308 {
                        12.92 * *channel
                    } else {
                        1.055 * channel.powf(1. / 2.4) - 0.055
                    };
                }
                c.map(|v| (v * 255.) as f32)
            })
            .collect();
        g
    }
    pub fn sample(&self, t: f64) -> [f64; 4] {
        let mut prev = self.stops[0];
        for &next in &self.stops[1..] {
            if t < next.1 {
                if t <= prev.1 {
                    return prev.2;
                }
                let u = (t - prev.1) / (next.1 - prev.1);
                let a = prev.2[3] * (1. - u);
                let b = next.2[3] * u;
                let mut c = prev.2;
                if a + b > 0. {
                    for (i, v) in c[..3].iter_mut().enumerate() {
                        *v = (prev.2[i] * a + next.2[i] * b) / (a + b);
                    }
                }
                c[3] = a + b;
                return c;
            }
            prev = next;
        }
        prev.2
    }
    pub fn pixels(layer: &Layer, frame: &crate::Frame, (w, h): (u32, u32)) -> Vec<crate::Pixel> {
        let mut pixels = vec![[0; 4]; w as usize * h as usize];
        if let Some(g) = Self::read(|key| crate::placement::value(frame, layer.uid(), key)) {
            let pose = crate::drawing::placed(layer, Some(frame), (w, h));
            g.paint(&mut pixels, w, pose, layer.gradient_area.as_deref());
        }
        pixels
    }
    fn paint(
        &self,
        pixels: &mut [crate::Pixel],
        width: u32,
        pose: Pose,
        area: Option<&crate::region::Region>,
    ) {
        let width = width.max(1) as usize;
        let rows = pixels.len().div_ceil(width);
        // 囲みがあれば、映した先の四角の外は塗らない。
        let height = rows as f64;
        let [lo, hi] = match area {
            Some(area) => match area.bounds() {
                Some([a, b]) => {
                    // 縁は隣の画素まで滲む。
                    let (a, b) = (a.map(|v| v - 1.), b.map(|v| v + 1.));
                    let at = [a, b, [a[0], b[1]], [b[0], a[1]]].map(|p| pose.screen(p));
                    [f64::min as fn(f64, f64) -> f64, f64::max].map(|pick| {
                        [0, 1].map(|i| at[1..].iter().fold(at[0][i], |v, p| pick(v, p[i])))
                    })
                }
                None => return,
            },
            None => [[0.; 2], [width as f64, height]],
        };
        let columns = (lo[0].floor().max(0.) as usize)..(hi[0].ceil().max(0.) as usize).min(width);
        let lines = (lo[1].floor().max(0.) as usize)..(hi[1].ceil().max(0.) as usize).min(rows);
        if lines.is_empty() || columns.is_empty() {
            return;
        }
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get());
        let band = lines.len().div_ceil(workers);
        let used = (lines.end * width).min(pixels.len());
        std::thread::scope(|s| {
            let parts = pixels[lines.start * width..used].chunks_mut(band * width);
            for (n, part) in parts.enumerate() {
                let (columns, top) = (columns.clone(), lines.start + n * band);
                s.spawn(move || {
                    for (i, line) in part.chunks_mut(width).enumerate() {
                        let end = columns.end.min(line.len());
                        for (x, p) in line[..end].iter_mut().enumerate().skip(columns.start) {
                            *p = self.pixel(x as u32, (top + i) as u32, pose, area);
                        }
                    }
                });
            }
        });
    }
    pub fn pixel(
        &self,
        col: u32,
        row: u32,
        pose: Pose,
        area: Option<&crate::region::Region>,
    ) -> crate::Pixel {
        let [px, py] = pose.local([col as f64 + 0.5, row as f64 + 0.5]);
        if !(px.is_finite() && py.is_finite()) {
            return [0; 4];
        }
        let cover = match area {
            Some(mask) => mask.smooth([px, py]),
            None => 255.,
        };
        if cover == 0. {
            return [0; 4];
        }
        let [[x, y], [u, v]] = self.ends;
        let (dx, dy) = (u - x, v - y);
        let inv = 1. / (dx * dx + dy * dy).max(1e-12);
        let (a, b) = (px - x, py - y);
        let t = if self.circle {
            ((a * a + b * b) * inv).sqrt()
        } else {
            (a * dx + b * dy) * inv
        };
        let mut c = self.band[(t.clamp(0., 1.) * BAND as f64 + 0.5) as usize];
        c[3] *= (cover / 255.) as f32;
        // 隣り合う画素に量子化の誤差を散らす。時刻で変えない。
        let rest = |v: f64| v - v as i64 as f64;
        let noise = rest(52.9829189 * rest(0.06711056 * col as f64 + 0.00583715 * row as f64));
        c.map(|v| (f64::from(v) + noise) as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipped_gradient_multiplies_only_the_unmasked_ink() {
        use crate::{Blend, Editor, Kind, Op, Project, region::Region};
        let mut e = Editor::new(Project::new("重ねた色".into(), 16, 16).unwrap());
        e.workspace().brush.color = [120, 150, 180];
        e.workspace().brush.diameter = 10.;
        e.begin([8., 8.]).unwrap();
        e.finish(false);
        let p = e.project();
        let base = p.sample(8, 8).unwrap();
        let mut l = Layer::screen(
            p.next_id(Kind::Layer).1,
            p.selected_stage(),
            "光".into(),
            crate::Content::Shape,
        );
        l.clip = true;
        l.blend = Blend::Multiply;
        l.values
            .insert("gradient_start".into(), Value::Vec2([0., 0.]));
        l.values
            .insert("gradient_end".into(), Value::Vec2([16., 0.]));
        for (i, (on, color, t)) in STOPS.into_iter().take(2).enumerate() {
            l.values.insert(on.into(), Value::Bool(true));
            l.values
                .insert(color.into(), Value::Color([1., 0., 0., 1.]));
            l.values.insert(t.into(), Value::Number(i as f64 * 100.));
        }
        e.manual(vec![Op::Layer(Box::new(l), 1)]).unwrap();
        let hide = Region::make((16, 16), |x, _| if x >= 8 { 255 } else { 0 });
        e.manual(hide.mask_ops(e.project(), 1, false)).unwrap();
        assert_eq!(e.project().sample(0, 0), None);
        assert_eq!(e.project().sample(8, 8), Some(base));
        assert_eq!(e.project().sample(7, 8), Some([base[0], 0, 0]));
    }

    #[test]
    fn transparent_edge_keeps_ink_and_fades_smoothly_inside_selection() {
        let mut g = Gradient::new(
            [[0.5, 0.5], [1024.5, 0.5]],
            false,
            vec![(0, 0., [1., 0., 0., 1.]), (1, 1., [0., 0., 1., 0.])],
        );
        let mut pixels = vec![[0; 4]; 1025];
        let layer = crate::Layer::new(1, "色".into());
        let still = crate::drawing::placed(&layer, None, (5, 5));
        g.paint(&mut pixels, 1025, still, None);
        assert!(pixels.windows(2).all(|p| p[0][3].abs_diff(p[1][3]) <= 2));
        assert!(pixels[..1024].iter().all(|p| p[..3] == [255, 0, 0]));
        assert_eq!(pixels[1024][3], 0);
        g.circle = true;
        g.ends[1] = [4.5, 0.5];
        let area = crate::region::Region::make((5, 5), |x, _| if x == 3 { 0 } else { 255 });
        let mut disk = [[0; 4]; 25];
        g.paint(&mut disk, 5, still, Some(&area));
        assert!(disk[2][3].abs_diff(disk[10][3]) <= 1);
        assert_eq!(disk[3][3], 0);
        assert_eq!(disk[20][3], 0);
    }
}
