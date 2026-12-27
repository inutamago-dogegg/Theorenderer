use super::*;
use drawing::XY;

#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    w: u32,
    h: u32,
    data: Vec<u8>,
}
impl Region {
    pub fn make((w, h): (u32, u32), mut pixel: impl FnMut(u32, u32) -> u8) -> Self {
        let mut data = Vec::with_capacity(w as usize * h as usize);
        for y in 0..h {
            for x in 0..w {
                data.push(pixel(x, y));
            }
        }
        Self { w, h, data }
    }
    pub fn size(&self) -> (u32, u32) {
        (self.w, self.h)
    }
    pub fn at(&self, x: u32, y: u32) -> u8 {
        if x >= self.w || y >= self.h {
            0
        } else {
            self.data[(y * self.w + x) as usize]
        }
    }
    pub fn combine(&mut self, other: &Self, mode: &str) {
        for (a, &b) in self.data.iter_mut().zip(&other.data) {
            *a = match mode {
                "足す" => (*a).max(b),
                "引く" => a.saturating_sub(b),
                "重なり" => (*a).min(b),
                _ => b,
            }
        }
    }
    pub fn invert(&mut self) {
        for a in &mut self.data {
            *a = 255 - *a
        }
    }
    pub fn edge(&mut self, mode: &str) {
        for horizontal in [true, false] {
            *self = Self::make((self.w, self.h), |x, y| {
                let [a, b, c] = if horizontal {
                    [
                        self.at(x.wrapping_sub(1), y),
                        self.at(x, y),
                        self.at(x + 1, y),
                    ]
                } else {
                    [
                        self.at(x, y.wrapping_sub(1)),
                        self.at(x, y),
                        self.at(x, y + 1),
                    ]
                };
                match mode {
                    "広げる" => a.max(b).max(c),
                    "縮める" => a.min(b).min(c),
                    _ => ((a as u16 + 2 * b as u16 + c as u16 + 2) / 4) as u8,
                }
            });
        }
    }
    pub fn bounds(&self) -> Option<[XY; 2]> {
        let mut lo = [self.w, self.h];
        let mut hi = [0, 0];
        for (i, &v) in self.data.iter().enumerate() {
            if v != 0 {
                let x = i as u32 % self.w;
                let y = i as u32 / self.w;
                lo = [lo[0].min(x), lo[1].min(y)];
                hi = [hi[0].max(x + 1), hi[1].max(y + 1)];
            }
        }
        (hi[0] > 0).then(|| [lo.map(f64::from), hi.map(f64::from)])
    }
    pub fn outline(&self) -> Vec<[XY; 2]> {
        let mut out = Vec::new();
        for flip in [false, true] {
            let (w, h) = if flip {
                (self.h, self.w)
            } else {
                (self.w, self.h)
            };
            let point = |x: u32, y: u32| {
                if flip {
                    [y as f64, x as f64]
                } else {
                    [x as f64, y as f64]
                }
            };
            let inside = |x, y| {
                if flip {
                    self.at(y, x) > 0
                } else {
                    self.at(x, y) > 0
                }
            };
            for y in 0..=h {
                let mut start = None;
                for x in 0..=w {
                    if x < w && inside(x, y) != inside(x, y.wrapping_sub(1)) {
                        start.get_or_insert(x);
                    } else if let Some(a) = start.take() {
                        out.push([point(a, y), point(x, y)]);
                    }
                }
            }
        }
        out
    }
    pub fn mask_ops(&self, p: &Project, i: usize, restore: bool) -> Vec<Op> {
        let l = &p.layers()[i];
        let old = l.mask.and_then(|id| p.layer(id).ok());
        let mut ops = vec![];
        let id = if let Some(m) = old {
            m.uid()
        } else {
            let id = p.next_id(Kind::Layer);
            let mut m = Layer::screen(id.1, l.stage, "マスク".into(), Content::Raster);
            m.visible = false;
            ops.push(Op::Layer(Box::new(m), p.layers().len()));
            ops.push(Op::Set(l.uid().at("mask"), Value::Ref(Some(id))));
            id
        };
        let mut patch = Tiles::new();
        for y in 0..self.h {
            for x in 0..self.w {
                let a = old.map_or(255, |m| m.pixel(x, y)[3]);
                let v = self.at(x, y);
                let b = if restore { a.max(v) } else { a.min(255 - v) };
                if old.is_none() || a != b {
                    put(&mut patch, old, x, y, [0, 0, 0, b]);
                }
            }
        }
        ops.push(Op::PatchTiles(id, patch));
        ops.push(Op::Set(l.uid().at("mask_off"), Value::Bool(false)));
        ops
    }
}
fn put(out: &mut Tiles, base: Option<&Layer>, x: u32, y: u32, c: Pixel) {
    let (key, n) = offset(x, y);
    let t = out.entry(key).or_insert_with(|| {
        base.and_then(|l| l.tiles.get(&key))
            .cloned()
            .unwrap_or_else(|| Arc::new(vec![[0; 4]; 4096]))
    });
    Arc::make_mut(t)[n] = c;
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Warp {
    pub shift: XY,
    pub scale: XY,
    pub angle: f64,
    pub skew: f64,
    pub perspective: f64,
    pub bends: [XY; 9],
}
impl Warp {
    pub fn inverse(&self, p: XY, center: XY, r: XY) -> XY {
        let [x, y] = drawing::sub(drawing::sub(p, center), self.shift);
        let (s, c) = self.angle.sin_cos();
        let y0 = (c * y - s * x) / (1. + self.scale[1]).max(0.02);
        let k = (1. - self.perspective * y0 / r[1]).max(0.01);
        let mut q = [
            ((c * x + s * y) / (1. + self.scale[0]).max(0.02) - self.skew * y0) / k,
            y0 / k,
        ];
        let [u, v] = [0, 1].map(|i| (q[i] / r[i] + 1.).clamp(0., 2.));
        for (i, b) in self.bends.iter().enumerate() {
            let weight = (1. - (u - (i % 3) as f64).abs()).max(0.)
                * (1. - (v - (i / 3) as f64).abs()).max(0.);
            q[0] -= weight * b[0];
            q[1] -= weight * b[1];
        }
        drawing::add(q, center)
    }
    // 画素の中心を基準に、囲みと色を一緒に補間する。透明部分の色は混ぜない。
    fn sample(source: &Layer, area: &Region, [x, y]: XY) -> (Pixel, u8) {
        let (x, y) = (x - 0.5, y - 0.5);
        let (u, v) = (x.floor(), y.floor());
        let (dx, dy) = (x - u, y - v);
        let mut coverage = 0.;
        let mut alpha = 0.;
        let mut rgb = [0.; 3];
        for (j, wy) in [(v, 1. - dy), (v + 1., dy)] {
            for (i, wx) in [(u, 1. - dx), (u + 1., dx)] {
                if i < 0. || j < 0. || wx * wy == 0. {
                    continue;
                }
                let (i, j) = (i as u32, j as u32);
                let weight = wx * wy * f64::from(area.at(i, j));
                if weight == 0. {
                    continue;
                }
                let pixel = source.pixel(i, j);
                let a = weight * f64::from(pixel[3]) / 255.;
                coverage += weight;
                alpha += a;
                for k in 0..3 {
                    rgb[k] += a * f64::from(pixel[k]);
                }
            }
        }
        let mut src = [0; 4];
        if alpha > 0. {
            src[..3].copy_from_slice(&rgb.map(|c| (c / alpha).round() as u8));
            src[3] = alpha.round() as u8;
        }
        (src, coverage.round() as u8)
    }
    pub fn apply(&self, source: &Layer, current: &Layer, area: &Region) -> (Op, Region) {
        let [lo, hi] = area.bounds().unwrap_or([[0.; 2], [1.; 2]]);
        let r = [0, 1].map(|i| (hi[i] - lo[i]) * 0.5);
        let center = drawing::add(lo, r);
        let mut patch = Tiles::new();
        let moved = Region::make((area.w, area.h), |x, y| {
            let [a, b] = self.inverse([x as f64 + 0.5, y as f64 + 0.5], center, r);
            let mut dst = source.pixel(x, y);
            let cut = area.at(x, y);
            let mask = if a == x as f64 + 0.5 && b == y as f64 + 0.5 {
                cut
            } else {
                let (src, mask) = Self::sample(source, area, [a, b]);
                if cut != 0 || src[3] != 0 {
                    dst[3] = mul(dst[3], 255 - cut);
                    dst = over(dst, src, 255, Blend::Normal);
                }
                mask
            };
            if dst != current.pixel(x, y) {
                put(&mut patch, Some(current), x, y, dst);
            }
            mask
        });
        (Op::PatchTiles(current.uid(), patch), moved)
    }
}
fn mul(a: u8, b: u8) -> u8 {
    ((a as u16 * b as u16 + 127) / 255) as u8
}
pub fn over(dst: Pixel, src: Pixel, opacity: u8, mode: Blend) -> Pixel {
    let a = src[3] as u32 * opacity as u32;
    let back = dst[3] as u32 * (65025 - a);
    let total = a * 255 + back;
    if total == 0 {
        return [0; 4];
    }
    let mut out = [0; 4];
    for i in 0..3 {
        let s = src[i] as u32;
        let d = dst[i] as u32;
        let mix = match mode {
            Blend::Normal => s,
            Blend::Add => (s + d).min(255),
            Blend::Multiply => (s * d + 127) / 255,
            Blend::Screen => 255 - ((255 - s) * (255 - d) + 127) / 255,
            Blend::Overlay if d < 128 => (2 * s * d + 127) / 255,
            Blend::Overlay => 255 - (2 * (255 - s) * (255 - d) + 127) / 255,
        };
        let c = mix * dst[3] as u32 + s * (255 - dst[3] as u32);
        out[i] = ((c * a + d * back + total / 2) / total) as u8;
    }
    out[3] = ((total + 32512) / 65025) as u8;
    out
}

// 特別な合成のある連続した描画層だけをまとめる。立体や文字の順序は変えない。
pub fn composite(p: &Project, stage: Id, f: &Frame) -> Checked<BTreeMap<u64, Option<Layer>>> {
    let mut out = BTreeMap::new();
    let layers: Vec<_> = p.layers_in(stage).collect();
    for run in layers.split(|l| {
        !matches!(
            l.content,
            Content::Raster | Content::Vector(_) | Content::Folder
        )
    }) {
        if !run
            .iter()
            .any(|l| l.mask.is_some() || l.clip || l.blend != Blend::Normal)
        {
            continue;
        }
        let (w, h) = p.size();
        let mut result = vec![
            if p.white && run.first().is_some_and(|a| a.id == layers[0].id) {
                [255; 4]
            } else {
                [0; 4]
            };
            w as usize * h as usize
        ];
        let mut previous = BTreeMap::new();
        let mut first = None;
        for &l in run {
            if l.content == Content::Folder {
                continue;
            }
            out.insert(l.id, None);
            let opacity = p.layer_opacity(f, l)?;
            if opacity == 0 {
                previous.insert(l.parent, Vec::<u8>::new());
                continue;
            }
            first.get_or_insert(l);
            let raw = |l: &Layer| match &l.content {
                Content::Vector(lines) => drawing::raster(lines, w, h),
                _ => (0..h)
                    .flat_map(|y| (0..w).map(move |x| l.screen_pixel((w, h), x, y)))
                    .collect(),
            };
            let pixels = raw(l);
            let mask = l
                .mask
                .filter(|_| l.values.get("mask_off") != Some(&Value::Bool(true)))
                .map(|id| p.layer(id).map(raw))
                .transpose()?;
            let below = previous.entry(l.parent).or_default();
            if !l.clip {
                below.clear();
            }
            let mut alpha = Vec::with_capacity(pixels.len());
            for (i, (dst, mut src)) in result.iter_mut().zip(pixels).enumerate() {
                if let Some(m) = &mask {
                    src[3] = mul(src[3], m[i][3]);
                }
                if l.clip {
                    src[3] = mul(src[3], below.get(i).copied().unwrap_or(0));
                }
                alpha.push(mul(src[3], opacity));
                if src[3] != 0 {
                    *dst = over(*dst, src, opacity, l.blend);
                }
            }
            *below = alpha;
        }
        if let Some(l) = first {
            let mut flat = Layer::screen(l.id, stage, l.name.clone(), Content::Raster);
            for (i, c) in result.into_iter().enumerate() {
                if c[3] != 0 {
                    put(&mut flat.tiles, None, i as u32 % w, i as u32 / w, c)
                }
            }
            out.insert(l.id, Some(flat));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn half_pixel_move_preserves_ink_color() {
        let mut layer = Layer::screen(1, FIRST, "灯".into(), Content::Raster);
        put(&mut layer.tiles, None, 1, 0, [200, 75, 10, 255]);
        let area = Region::make((3, 1), |_, _| 255);
        let (src, mask) = Warp::sample(&layer, &area, [2., 0.5]);
        assert_eq!(mask, 255);
        assert_eq!(src, [200, 75, 10, 128]);
    }
    #[test]
    fn restrict_stroke_and_recalculate_from_original() {
        let mut e = Editor::new(Project::new("窓".into(), 32, 16).unwrap());
        let mut r = Region::make((32, 16), |x, _| if x < 5 { 255 } else { 0 });
        let right = Region::make((32, 16), |x, _| if x >= 24 { 255 } else { 0 });
        r.combine(&right, "足す");
        r.combine(
            &Region::make((32, 16), |x, _| if x == 2 { 255 } else { 0 }),
            "引く",
        );
        e.selection = Some(r.clone());
        e.workspace().brush.diameter = 12.;
        e.begin([0., 8.]).unwrap();
        e.line([31., 8.]).unwrap();
        e.finish(false);
        let l = e.project().layers()[0].clone();
        assert_eq!(l.pixel(2, 8), [0; 4]);
        assert_eq!(l.pixel(12, 8), [0; 4]);
        assert_ne!(l.pixel(3, 8)[3], 0);
        assert_ne!(l.pixel(27, 8)[3], 0);
        r.combine(&right, "重なり");
        let warp = Warp {
            shift: [-10., 0.],
            ..Warp::default()
        };
        let (op, moved) = warp.apply(&l, &l, &r);
        e.manual(vec![op]).unwrap();
        let after = &e.project().layers()[0];
        assert_eq!(after.pixel(17, 8), l.pixel(27, 8));
        assert_eq!(after.pixel(3, 8), l.pixel(3, 8));
        assert_eq!(moved.at(17, 8), 255);
        let (op, _) = Warp::default().apply(&l, after, &r);
        e.manual(vec![op]).unwrap();
        assert_eq!(e.project().layers()[0].tiles(), l.tiles());
        r.edge("縮める");
        assert_eq!(r.at(24, 8), 0);
        r.edge("広げる");
        assert_eq!(r.at(24, 8), 255);
        r.edge("ぼかす");
        assert!(matches!(r.at(24, 8), 1..=254));
        r.invert();
        assert_eq!(r.at(4, 8), 255);
    }
    #[test]
    fn mask_survives_save_without_erasing() {
        let mut e = Editor::new(Project::new("窓".into(), 32, 16).unwrap());
        e.begin([8., 8.]).unwrap();
        e.finish(false);
        let before = e.project().layers()[0].pixel(8, 8);
        let r = Region::make((32, 16), |x, _| if x < 16 { 255 } else { 0 });
        e.manual(r.mask_ops(e.project(), 0, false)).unwrap();
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!(
                "region-{}-{:?}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let writer = storage::Writer::new(path.clone());
        writer
            .submit(e.project(), storage::Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        drop(writer);
        let p = storage::open(&path).unwrap();
        let l = &p.layers()[0];
        assert_eq!(l.pixel(8, 8), before);
        let m = l.mask.unwrap();
        assert_eq!(p.layer(m).unwrap().pixel(8, 8)[3], 0);
        assert_eq!(p.layer(m).unwrap().pixel(20, 8)[3], 255);
        let mut e = Editor::new(p);
        e.manual(r.mask_ops(e.project(), 0, true)).unwrap();
        assert_eq!(e.project().layer(m).unwrap().pixel(8, 8)[3], 255);
    }
    #[test]
    fn clip_follows_mask_and_switch() {
        let mut e = Editor::new(Project::new("灯り".into(), 16, 16).unwrap());
        e.workspace().brush.diameter = 30.;
        e.begin([8., 8.]).unwrap();
        e.finish(false);
        let base = e.project().layers()[0].uid();
        e.edit(Edit::Add("光".into())).unwrap();
        e.workspace().brush.color = [255, 80, 70];
        e.begin([8., 8.]).unwrap();
        e.finish(false);
        let top = e.project().layers()[1].uid();
        e.manual(vec![Op::Set(top.at("clip"), Value::Bool(true))])
            .unwrap();
        let area = Region::make((16, 16), |x, _| if x < 8 { 255 } else { 0 });
        e.manual(area.mask_ops(e.project(), 0, false)).unwrap();
        assert_eq!(e.project().sample(6, 8), None);
        assert_eq!(e.project().sample(9, 8), Some([255, 80, 70]));
        e.manual(vec![Op::Set(base.at("mask_off"), Value::Bool(true))])
            .unwrap();
        assert_eq!(e.project().sample(6, 8), Some([255, 80, 70]));
        e.undo();
        assert_eq!(e.project().sample(6, 8), None);
    }
    #[test]
    fn blend_uses_backdrop_alpha() {
        for (mode, value) in [
            (Blend::Multiply, 64),
            (Blend::Add, 255),
            (Blend::Screen, 192),
            (Blend::Overlay, 128),
        ] {
            assert_eq!(
                over([128, 128, 128, 255], [128, 128, 128, 255], 255, mode)[0],
                value
            );
            assert_eq!(over([0; 4], [128; 4], 255, mode), [128; 4]);
        }
    }
}
