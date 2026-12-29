use crate::{
    Layer, SIDE, Tiles, Value,
    drawing::{Pose, XY},
    region::Region,
};
use std::sync::Arc;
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
type Settings = ([XY; 2], bool, Vec<(usize, f64, [f64; 4])>);
/// 塗った結果と、それを決めた値。値が同じ間は、同じ絵を使い続ける。
pub(crate) struct Painted {
    settings: Option<Settings>,
    pose: Pose,
    area: Option<Arc<Region>>,
    size: (u32, u32),
    pub tiles: Arc<Tiles>,
}
/// 塗る列と行。囲みがあれば、映した先の四角の外は塗らない。
fn extent(area: Option<&Region>, pose: Pose, (w, h): (u32, u32)) -> [std::ops::Range<u32>; 2] {
    let [lo, hi] = match area {
        Some(area) => match area.bounds() {
            Some([a, b]) => {
                // 縁は隣の画素まで滲む。
                let (a, b) = (a.map(|v| v - 1.), b.map(|v| v + 1.));
                let at = [a, b, [a[0], b[1]], [b[0], a[1]]].map(|p| pose.screen(p));
                [f64::min as fn(f64, f64) -> f64, f64::max]
                    .map(|pick| [0, 1].map(|i| at[1..].iter().fold(at[0][i], |v, p| pick(v, p[i]))))
            }
            None => return [0..0, 0..0],
        },
        None => [[0.; 2], [f64::from(w), f64::from(h)]],
    };
    let range = |i: usize, limit: u32| {
        (lo[i].floor().max(0.) as u32)..(hi[i].ceil().max(0.) as u32).min(limit)
    };
    [range(0, w), range(1, h)]
}
impl Gradient {
    pub fn read<'a>(get: impl Fn(&str) -> Option<&'a Value>) -> Option<Self> {
        Self::settings(get).map(|(ends, circle, stops)| Self::new(ends, circle, stops))
    }
    fn settings<'a>(get: impl Fn(&str) -> Option<&'a Value>) -> Option<Settings> {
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
        Some((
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
    /// 動く塗りでも、色が変わらなかったタイルは前の物を渡す。
    pub(crate) fn tiles(
        layer: &Layer,
        frame: &crate::Frame,
        size: (u32, u32),
        old: Option<Painted>,
        only: Option<u64>,
    ) -> Painted {
        let settings = Self::settings(|key| crate::placement::value(frame, layer.uid(), key));
        let pose = crate::drawing::placed(layer, Some(frame), size);
        let area = layer.gradient_area.clone();
        if let Some(old) = &old
            && old.settings == settings
            && old.pose == pose
            && old.size == size
            && match (&old.area, &area) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
        {
            return Painted {
                tiles: old.tiles.clone(),
                settings,
                pose,
                area,
                size,
            };
        }
        let mut tiles = Tiles::new();
        if let Some((ends, circle, stops)) = settings.clone() {
            let g = Self::new(ends, circle, stops);
            let [columns, lines] = extent(area.as_deref(), pose, size);
            let keys: Vec<u64> = if columns.is_empty() || lines.is_empty() {
                vec![]
            } else {
                (lines.start / SIDE..lines.end.div_ceil(SIDE))
                    .flat_map(|y| {
                        (columns.start / SIDE..columns.end.div_ceil(SIDE))
                            .map(move |x| u64::from(y) << 32 | u64::from(x))
                    })
                    .filter(|k| only.is_none_or(|only| *k == only))
                    .collect()
            };
            let done = crate::priority::spread(keys, 8, |k| {
                let (left, top) = (k as u32 * SIDE, (k >> 32) as u32 * SIDE);
                let mut pixels = vec![[0; 4]; (SIDE * SIDE) as usize];
                let mut seen = false;
                for y in top.max(lines.start)..(top + SIDE).min(lines.end) {
                    for x in left.max(columns.start)..(left + SIDE).min(columns.end) {
                        let c = g.pixel(x, y, pose, area.as_deref());
                        if c[3] != 0 {
                            pixels[((y - top) * SIDE + x - left) as usize] = c;
                            seen = true;
                        }
                    }
                }
                seen.then_some((k, pixels))
            });
            for (k, pixels) in done.into_iter().flatten() {
                let same = old.as_ref().and_then(|o| o.tiles.get(&k));
                let tile = match same {
                    Some(t) if **t == pixels => t.clone(),
                    _ => Arc::new(pixels),
                };
                tiles.insert(k, tile);
            }
        }
        Painted {
            settings,
            pose,
            area,
            size,
            tiles: tiles.into(),
        }
    }
    pub fn pixels(layer: &Layer, frame: &crate::Frame, (w, h): (u32, u32)) -> Vec<crate::Pixel> {
        let mut out = vec![[0; 4]; w as usize * h as usize];
        let ([x, y, right, _], pixels) = Self::patch(layer, frame, (w, h));
        if right > x {
            for (i, row) in pixels.chunks_exact((right - x) as usize).enumerate() {
                let at = (y as usize + i) * w as usize + x as usize;
                out[at..at + row.len()].copy_from_slice(row);
            }
        }
        out
    }
    /// 塗りのある四角(左、上、右、下)と、その中の画素。
    pub fn patch(
        layer: &Layer,
        frame: &crate::Frame,
        size: (u32, u32),
    ) -> ([u32; 4], Vec<crate::Pixel>) {
        let Some(g) = Self::read(|key| crate::placement::value(frame, layer.uid(), key)) else {
            return ([0; 4], vec![]);
        };
        let pose = crate::drawing::placed(layer, Some(frame), size);
        g.paint(size, pose, layer.gradient_area.as_deref())
    }
    fn paint(
        &self,
        size: (u32, u32),
        pose: Pose,
        area: Option<&Region>,
    ) -> ([u32; 4], Vec<crate::Pixel>) {
        let [columns, lines] = extent(area, pose, size);
        if lines.is_empty() || columns.is_empty() {
            return ([0; 4], vec![]);
        }
        let mut pixels = vec![[0; 4]; columns.len() * lines.len()];
        let bands = pixels.chunks_mut(columns.len() * 16).enumerate().collect();
        crate::priority::spread(bands, 2, |(n, band): (usize, &mut [crate::Pixel])| {
            for (i, row) in band.chunks_exact_mut(columns.len()).enumerate() {
                let y = lines.start + (n * 16 + i) as u32;
                for (x, p) in columns.clone().zip(row) {
                    *p = self.pixel(x, y, pose, area);
                }
            }
        });
        ([columns.start, lines.start, columns.end, lines.end], pixels)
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
        let layer = crate::Layer::new(1, "色".into());
        let still = crate::drawing::placed(&layer, None, (5, 5));
        let (_, pixels) = g.paint((1025, 1), still, None);
        assert!(pixels.windows(2).all(|p| p[0][3].abs_diff(p[1][3]) <= 2));
        assert!(pixels[..1024].iter().all(|p| p[..3] == [255, 0, 0]));
        assert_eq!(pixels[1024][3], 0);
        g.circle = true;
        g.ends[1] = [4.5, 0.5];
        let area = crate::region::Region::make((5, 5), |x, _| if x == 3 { 0 } else { 255 });
        let (_, disk) = g.paint((5, 5), still, Some(&area));
        assert!(disk[2][3].abs_diff(disk[10][3]) <= 1);
        assert_eq!(disk[3][3], 0);
        assert_eq!(disk[20][3], 0);
    }
}
