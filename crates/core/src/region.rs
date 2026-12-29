use super::*;
use drawing::XY;

#[derive(Clone, Debug, PartialEq, Hash, Serialize, Deserialize)]
#[serde(try_from = "SavedRegion")]
pub struct Region {
    w: u32,
    h: u32,
    data: Vec<u8>,
}
#[derive(Deserialize)]
struct SavedRegion {
    w: u32,
    h: u32,
    data: Vec<u8>,
}
impl TryFrom<SavedRegion> for Region {
    type Error = &'static str;
    fn try_from(SavedRegion { w, h, data }: SavedRegion) -> Result<Self, Self::Error> {
        if w.checked_mul(h).map(|n| n as usize) != Some(data.len()) {
            return Err(INVALID);
        }
        Ok(Self { w, h, data })
    }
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
    /// 画素の間の点は、隣の四つから滑らかに読む。
    pub fn smooth(&self, [x, y]: XY) -> f64 {
        let (x, y) = (x - 0.5, y - 0.5);
        if x >= 0. && y >= 0. && x < f64::from(self.w) && y < f64::from(self.h) {
            // 内側では切り捨てが床と同じになる。塗る画素の数だけ呼ばれるので、軽い道を通す。
            let (left, top) = (x as usize, y as usize);
            let (u, v) = (x - left as f64, y - top as f64);
            let w = self.w as usize;
            let row = |y: usize| {
                let line = self.data.get(y * w..(y + 1) * w).unwrap_or(&[]);
                let at = |x: usize| line.get(x).copied().unwrap_or(0);
                (at(left), at(left + 1))
            };
            let (up, down) = (row(top), row(top + 1));
            if up == (0, 0) && down == (0, 0) {
                return 0.;
            }
            let line = |(a, b): (u8, u8)| {
                let (a, b) = (f64::from(a), f64::from(b));
                a + (b - a) * u
            };
            return line(up) + (line(down) - line(up)) * v;
        }
        let (left, top) = (x.floor(), y.floor());
        let (u, v) = (x - left, y - top);
        let at = |x: f64, y: f64| {
            if x < 0. || y < 0. {
                0.
            } else {
                f64::from(self.at(x as u32, y as u32))
            }
        };
        let line = |y: f64| {
            let a = at(left, y);
            if u == 0. {
                a
            } else {
                a + (at(left + 1., y) - a) * u
            }
        };
        let a = line(top);
        if v == 0. {
            a
        } else {
            a + (line(top + 1.) - a) * v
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
        for (y, row) in self.data.chunks_exact(self.w.max(1) as usize).enumerate() {
            if let Some(left) = row.iter().position(|v| *v != 0) {
                let right = row.iter().rposition(|v| *v != 0).unwrap_or(left);
                lo = [lo[0].min(left as u32), lo[1].min(y as u32)];
                hi = [hi[0].max(right as u32 + 1), y as u32 + 1];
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
    /// 画面の領域を、動かしたり縮めたりしたレイヤーの画素へ塗る。
    /// place は画面の点をレイヤーの点へ移す。
    pub fn paint(
        &self,
        size: (u32, u32),
        layer: &Layer,
        color: Pixel,
        front: Option<&Self>,
        place: impl Fn(XY) -> XY,
    ) -> Op {
        let far = [size.0, size.1].map(f64::from);
        let origin = place([0., 0.]);
        let across = place([far[0], 0.]);
        let down = place([0., far[1]]);
        let u = [0, 1].map(|i| (across[i] - origin[i]) / far[0]);
        let v = [0, 1].map(|i| (down[i] - origin[i]) / far[1]);
        let det = u[0] * v[1] - u[1] * v[0];
        let (w, h) = layer.dot_size(size).unwrap_or(size);
        let dot = [far[0] / f64::from(w), far[1] / f64::from(h)];
        let mut patch = Tiles::new();
        for y in 0..h {
            for x in 0..w {
                let p = [
                    (f64::from(x) + 0.5) * dot[0] - origin[0],
                    (f64::from(y) + 0.5) * dot[1] - origin[1],
                ];
                let at = [
                    (p[0] * v[1] - p[1] * v[0]) / det,
                    (p[1] * u[0] - p[0] * u[1]) / det,
                ];
                if !(at[0] >= 0. && at[1] >= 0. && at[0] < far[0] && at[1] < far[1]) {
                    continue;
                }
                let [sx, sy] = at.map(|v| v as u32);
                let mut ink = color;
                ink[3] = mul(ink[3], self.at(sx, sy));
                if ink[3] == 0 {
                    continue;
                }
                let old = layer.pixel(x, y);
                let new = if front.is_none_or(|f| f.at(sx, sy) != 0) {
                    over(old, ink, 255, Blend::Normal)
                } else {
                    over(ink, old, 255, Blend::Normal)
                };
                if new != old {
                    put(&mut patch, Some(layer), x, y, new);
                }
            }
        }
        Op::PatchTiles(layer.uid(), patch)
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
    pub reflected: [bool; 2],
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
        for (i, reflected) in self.reflected.iter().enumerate() {
            if *reflected {
                q[i] = -q[i];
            }
        }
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
    // よくある二つは、同じ答えを割り算なしで出す。筆の重ね直しはほとんどここを通る。
    if mode == Blend::Normal && a == 65025 {
        return src;
    }
    if mode == Blend::Normal && dst[3] == 255 {
        let mix = |s: u8, d: u8| ((s as u32 * a + d as u32 * (65025 - a) + 32512) / 65025) as u8;
        return [
            mix(src[0], dst[0]),
            mix(src[1], dst[1]),
            mix(src[2], dst[2]),
            255,
        ];
    }
    over_any(dst, src, a, mode)
}
fn over_any(dst: Pixel, src: Pixel, a: u32, mode: Blend) -> Pixel {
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

// 一枚の層を、重ねる時に使うタイルにした物。線と粗い点の絵は、元が変わった時だけ描き直す。
struct Part {
    size: (u32, u32),
    // 直近の一組だけを Run の inputs と共有。入力が変わるか不要になると Part ごと捨てる。
    turned: Option<(drawing::Pose, Arc<Tiles>)>,
    source: Source,
    tiles: Arc<Tiles>,
}
// 描いていないレイヤーを、一コマごとに写し直さないために見分ける。
fn same_tiles(a: &Tiles, b: &Tiles) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|((i, a), (j, b))| i == j && Arc::ptr_eq(a, b))
}
#[derive(PartialEq)]
enum Source {
    Lines(Vec<Line>),
    Dots(Tiles, [Option<Value>; 2]),
    Plain,
}
// 重ね方のうち、変わると全面に効く物。
#[derive(Clone, PartialEq)]
struct Step {
    layer: u64,
    mask: Option<u64>,
    parent: Option<Id>,
    opacity: u8,
    clip: bool,
    blend: Blend,
}
// Per selected run: at most 2048 pairs of 64 x 64 RGBA tiles (64 MiB).
struct Backing {
    below: Vec<Pixel>,
    above: Option<Vec<Pixel>>,
}
struct Run {
    size: (u32, u32),
    white: bool,
    steps: Vec<Step>,
    inputs: BTreeMap<u64, Arc<Tiles>>,
    flat: Tiles,
    focus: u64,
    backing: BTreeMap<u64, Backing>,
}
/// 特別な合成の結果。筆を動かす間は、変わったタイルだけを重ね直す。
#[derive(Default)]
pub struct Composite {
    parts: BTreeMap<u64, Part>,
    runs: BTreeMap<u64, Run>,
    painted: BTreeMap<u64, crate::gradient::Painted>,
    only: Option<u64>,
}
impl Composite {
    /// 一点の色を知る時に、その点を含むタイルだけを重ねる。
    pub fn around(x: u32, y: u32) -> Self {
        Self {
            only: Some(offset(x, y).0),
            ..Self::default()
        }
    }
    // 特別な合成のある連続した描画層だけをまとめる。立体や文字の順序は変えない。
    pub fn update(
        &mut self,
        p: &Project,
        stage: Id,
        f: &Frame,
    ) -> Checked<BTreeMap<u64, Option<Layer>>> {
        self.update_with(p, stage, f, |_| Ok(None), |_| false)
    }
    /// マスクや合成をかける前に、物に付けた絵を現在の視点へ移す。
    pub fn update_with(
        &mut self,
        p: &Project,
        stage: Id,
        f: &Frame,
        mut projected: impl FnMut(&Layer) -> Checked<Option<Vec<Pixel>>>,
        separate: impl Fn(&Layer) -> bool,
    ) -> Checked<BTreeMap<u64, Option<Layer>>> {
        let mut out = BTreeMap::new();
        let mut parts = std::mem::take(&mut self.parts);
        let mut runs = std::mem::take(&mut self.runs);
        let mut painted = std::mem::take(&mut self.painted);
        let layers: Vec<_> = p.layers_in(stage).collect();
        for run in layers
            .split(|l| {
                !l.is_gradient()
                    && !matches!(
                        l.content,
                        Content::Raster | Content::Vector(_) | Content::Folder
                    )
            })
            .flat_map(|run| run.chunk_by(|a, b| !separate(a) && !separate(b)))
        {
            if !run
                .iter()
                .any(|l| l.mask.is_some() || l.clip || l.blend != Blend::Normal)
            {
                continue;
            }
            let mut first = None;
            let mut steps = vec![];
            let mut inputs = BTreeMap::new();
            for &l in run {
                if l.content == Content::Folder {
                    continue;
                }
                out.insert(l.id, None);
                let opacity = p.layer_opacity(f, l)?;
                let mask = l
                    .mask
                    .filter(|_| l.values.get("mask_off") != Some(&Value::Bool(true)));
                let mask = mask.map(|id| p.layer(id)).transpose()?;
                if opacity != 0 {
                    first.get_or_insert(l);
                    for l in [Some(l), mask].into_iter().flatten() {
                        if let std::collections::btree_map::Entry::Vacant(slot) = inputs.entry(l.id)
                        {
                            if l.is_gradient() {
                                let painted = crate::gradient::Gradient::tiles(
                                    l,
                                    f,
                                    p.size(),
                                    painted.remove(&l.id),
                                    self.only,
                                );
                                slot.insert(painted.tiles.clone());
                                self.painted.insert(l.id, painted);
                                continue;
                            }
                            if let Some(pixels) = projected(l)? {
                                slot.insert(Part::tiles_from_pixels(p.size(), pixels).into());
                                continue;
                            }
                            let mut part = Part::new(
                                l,
                                p.size(),
                                drawing::frame_number(p, f.time.seconds()),
                                parts.remove(&l.id),
                            );
                            if l.values.contains_key("pivot.rotation") {
                                let pose = drawing::pose(p, l, Some(f));
                                slot.insert(part.turn(pose, self.only));
                            } else {
                                part.turned = None;
                                slot.insert(part.tiles.clone());
                            }
                            self.parts.insert(l.id, part);
                        }
                    }
                }
                steps.push(Step {
                    layer: l.id,
                    mask: mask.map(|m| m.id),
                    parent: l.parent,
                    opacity,
                    clip: l.clip,
                    blend: l.blend,
                });
            }
            let Some(l) = first else { continue };
            let old = runs.remove(&l.id);
            let white = p.white && run[0].id == layers[0].id && !separate(run[0]);
            let run = Run::new(
                p.size(),
                white,
                steps,
                inputs,
                old,
                self.only,
                p.workspace.selected,
            );
            let mut flat = Layer::screen(l.id, stage, l.name.clone(), Content::Raster);
            flat.tiles = run.flat.clone();
            out.insert(l.id, Some(flat));
            self.runs.insert(l.id, run);
        }
        Ok(out)
    }
}
#[cfg(test)]
thread_local! {
    static TURNED_TILES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn tile_origin(key: u64) -> [u32; 2] {
    [key as u32 * SIDE, (key >> 32) as u32 * SIDE]
}

fn mapped_bounds([x, y]: XY, [u, v]: XY, map: impl Fn(XY) -> XY) -> [XY; 2] {
    let mut lo = map([x, y]);
    let mut hi = lo;
    for p in [[x, v], [u, y], [u, v]].map(map) {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    [lo, hi]
}

impl Part {
    fn new(l: &Layer, size: (u32, u32), frame: u64, old: Option<Self>) -> Self {
        let old = old.filter(|part| part.size == size);
        let source = match &l.content {
            Content::Vector(lines) => Source::Lines(drawing::at_frame(lines, frame).into_owned()),
            _ if l.dot_size(size).is_some() => Source::Dots(
                l.tiles.clone(),
                ["resolution", "filter"].map(|k| l.values.get(k).cloned()),
            ),
            _ => {
                return match old {
                    Some(old)
                        if old.source == Source::Plain && same_tiles(&old.tiles, &l.tiles) =>
                    {
                        old
                    }
                    _ => Self {
                        size,
                        turned: None,
                        source: Source::Plain,
                        tiles: l.tiles.clone().into(),
                    },
                };
            }
        };
        if let Some(old) = old
            && old.source == source
        {
            return old;
        }
        let pixels = match &source {
            Source::Lines(lines) => drawing::raster(lines, size.0, size.1),
            _ => l.expanded_dots(size).unwrap_or_default(),
        };
        Self {
            source,
            size,
            turned: None,
            tiles: Self::tiles_from_pixels(size, pixels).into(),
        }
    }
    // only は Composite::around で決まり、その Composite の間は変わらない。
    fn turn(&mut self, pose: drawing::Pose, only: Option<u64>) -> Arc<Tiles> {
        if let Some((last, tiles)) = &self.turned
            && *last == pose
        {
            return tiles.clone();
        }
        let (w, h) = self.size;
        let mut keys = std::collections::BTreeSet::new();
        for (&key, tile) in self.tiles.iter() {
            let [x, y] = tile_origin(key);
            if x >= w || y >= h || tile.iter().all(|p| p[3] == 0) {
                continue;
            }
            // 最近傍の画素中心から両側に半画素。絵の端で切ってから四隅を移す。
            let lo = [x as f64, y as f64];
            let hi = [(x + SIDE).min(w) as f64, (y + SIDE).min(h) as f64];
            let [min, max] = mapped_bounds(lo, hi, |p| pose.screen(p));
            let range = |i: usize, limit: u32| {
                let mut start = min[i] as u32 / SIDE;
                let mut end = (max[i] as u32).saturating_add(1).min(limit).div_ceil(SIDE);
                if let Some(k) = only {
                    let index = tile_origin(k)[i] / SIDE;
                    start = start.max(index);
                    end = end.min(index + 1);
                }
                start..end
            };
            for row in range(1, h) {
                for col in range(0, w) {
                    let (x, y) = (col * SIDE, row * SIDE);
                    let k = offset(x, y).0;
                    if keys.contains(&k) {
                        continue;
                    }
                    // 外接枠の隅を除くため、元の二軸でも画素中心の範囲を調べる。
                    let [a, b] = mapped_bounds(
                        [x as f64 + 0.5, y as f64 + 0.5],
                        [
                            (x + SIDE).min(w) as f64 - 0.5,
                            (y + SIDE).min(h) as f64 - 0.5,
                        ],
                        |p| pose.local(p),
                    );
                    if (0..2).all(|i| b[i] >= lo[i] && a[i] < hi[i]) {
                        keys.insert(k);
                    }
                }
            }
        }
        #[cfg(test)]
        TURNED_TILES.set(TURNED_TILES.get() + keys.len());
        let done = crate::priority::spread(keys.into_iter().collect(), 8, |k| {
            let [left, top] = tile_origin(k);
            let mut pixels = None;
            for y in top..(top + SIDE).min(h) {
                for x in left..(left + SIDE).min(w) {
                    let [u, v] = pose.local([x as f64 + 0.5, y as f64 + 0.5]);
                    if u >= 0. && v >= 0. && u < w as f64 && v < h as f64 {
                        let (key, i) = offset(u as u32, v as u32);
                        if let Some(tile) = self.tiles.get(&key)
                            && tile[i][3] != 0
                        {
                            let out =
                                pixels.get_or_insert_with(|| vec![[0; 4]; (SIDE * SIDE) as usize]);
                            out[offset(x, y).1] = tile[i];
                        }
                    }
                }
            }
            pixels.map(|p| (k, Arc::new(p)))
        });
        let tiles = Arc::new(done.into_iter().flatten().collect::<Tiles>());
        self.turned = Some((pose, tiles.clone()));
        tiles
    }
    fn tiles_from_pixels(size: (u32, u32), pixels: Vec<Pixel>) -> Tiles {
        let mut tiles = Tiles::new();
        for (i, c) in pixels.into_iter().enumerate() {
            if c[3] != 0 {
                put(&mut tiles, None, i as u32 % size.0, i as u32 / size.0, c)
            }
        }
        tiles
    }
}
#[cfg(feature = "replay")]
thread_local! {
    static REBUILT: std::cell::RefCell<Option<Vec<u64>>> = const { std::cell::RefCell::new(None) };
}

#[cfg(feature = "replay")]
pub fn trace_tiles(active: bool) -> Vec<u64> {
    REBUILT.replace(active.then(Vec::new)).unwrap_or_default()
}

impl Run {
    fn new(
        size: (u32, u32),
        white: bool,
        steps: Vec<Step>,
        inputs: BTreeMap<u64, Arc<Tiles>>,
        old: Option<Self>,
        only: Option<u64>,
        focus: u64,
    ) -> Self {
        let old = old.filter(|o| o.size == size && o.white == white && o.steps == steps);
        let mut run = Self {
            size,
            white,
            steps,
            inputs,
            flat: Tiles::new(),
            focus,
            backing: BTreeMap::new(),
        };
        let mut prior = None;
        let keys: Vec<u64> = if let Some(k) = only {
            vec![k]
        } else if let Some(mut old) = old {
            let keys = run.changed(&old);
            if old.focus == focus {
                run.backing = old.backing;
                for (&id, tiles) in &run.inputs {
                    if id == focus {
                        continue;
                    }
                    let before = old.inputs.get(&id);
                    for &k in &keys {
                        let same = match (tiles.get(&k), before.and_then(|t| t.get(&k))) {
                            (None, None) => true,
                            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                            _ => false,
                        };
                        if !same {
                            run.backing.remove(&k);
                        }
                    }
                }
                prior = old.inputs.remove(&focus);
            }
            run.flat = old.flat;
            keys
        } else {
            (0..size.1.div_ceil(SIDE) as u64)
                .flat_map(|y| (0..size.0.div_ceil(SIDE) as u64).map(move |x| y << 32 | x))
                .collect()
        };
        #[cfg(feature = "replay")]
        REBUILT.with_borrow_mut(|trace| {
            if let Some(trace) = trace {
                trace.extend_from_slice(&keys);
            }
        });
        let mut keep = Vec::new();
        if run.steps.iter().any(|s| s.clip) {
            keep.resize(run.steps.len(), false);
            let mut next = BTreeMap::new();
            for (i, s) in run.steps.iter().enumerate().rev() {
                keep[i] = next.insert(s.parent, s.clip).unwrap_or(false);
            }
        }
        // Do not cross a clip dependency or reuse a layer that is also a mask.
        let split = run
            .steps
            .iter()
            .position(|s| s.layer == focus)
            .filter(|&i| {
                !run.steps[i].clip
                    && run
                        .steps
                        .iter()
                        .all(|s| s.parent == run.steps[i].parent && s.mask != Some(focus))
            });
        let mut room = 2048usize.saturating_sub(run.backing.len());
        let work: Vec<_> = keys
            .into_iter()
            .map(|k| {
                let cached = run.backing.contains_key(&k);
                let kept = cached || room > 0;
                if !cached {
                    room = room.saturating_sub(1);
                }
                (k, cached, kept)
            })
            .collect();
        // タイルどうしは互いを読まないので、分けて重ねる。
        let done = crate::priority::spread(work, 8, |(k, cached, kept)| {
            let mut fresh = None;
            let tile = if let Some(i) = split
                && only.is_none()
                && kept
            {
                if !cached {
                    let below = run.stack(k, &keep, 0..i, None, None);
                    // Only flatten an opaque normal cover. Combining translucent layers
                    // before applying them changes integer rounding.
                    let above = run
                        .steps
                        .iter()
                        .enumerate()
                        .skip(i + 1)
                        .rev()
                        .find(|(_, s)| {
                            !s.clip
                                && s.mask.is_none()
                                && s.opacity == 255
                                && s.blend == Blend::Normal
                                && run
                                    .inputs
                                    .get(&s.layer)
                                    .and_then(|t| t.get(&k))
                                    .is_some_and(|t| t.iter().all(|p| p[3] == 255))
                        })
                        .map(|(j, _)| run.stack(k, &keep, j..run.steps.len(), None, None));
                    fresh = Some(Backing { below, above });
                }
                let b = fresh.as_ref().unwrap_or_else(|| &run.backing[&k]);
                let pixels = if let Some(top) = &b.above {
                    top.clone()
                } else {
                    let diff = cached.then(|| {
                        (
                            prior.as_ref().and_then(|t| t.get(&k)),
                            run.inputs.get(&focus).and_then(|t| t.get(&k)),
                        )
                    });
                    run.stack(k, &keep, i..run.steps.len(), Some(&b.below), diff)
                };
                Self::visible(pixels)
            } else {
                Self::visible(run.stack(k, &keep, 0..run.steps.len(), None, None))
            };
            (k, fresh, tile)
        });
        for (k, fresh, tile) in done {
            if let Some(b) = fresh {
                run.backing.insert(k, b);
            }
            match tile {
                None => {
                    run.flat.remove(&k);
                }
                Some(t) if run.flat.get(&k).is_some_and(|old| **old == t) => {}
                Some(t) => {
                    run.flat.insert(k, Arc::new(t));
                }
            }
        }
        run
    }
    fn changed(&self, old: &Self) -> Vec<u64> {
        let mut keys = std::collections::BTreeSet::new();
        let none = Tiles::new();
        for (id, new) in &self.inputs {
            let old = old.inputs.get(id).map_or(&none, |t| &**t);
            if std::ptr::eq(old, &**new) {
                continue;
            }
            let same = |a: &Tiles, k, t| a.get(k).is_some_and(|o| Arc::ptr_eq(o, t));
            keys.extend(new.iter().filter(|(k, t)| !same(old, k, t)).map(|t| *t.0));
            keys.extend(old.keys().filter(|k| !new.contains_key(k)));
        }
        let (w, h) = self.size;
        keys.retain(|&k| (k as u32) * SIDE < w && ((k >> 32) as u32) * SIDE < h);
        keys.into_iter().collect()
    }
    // タイル一枚を下から重ねる。何も残らなければNone。
    fn stack(
        &self,
        k: u64,
        keep: &[bool],
        range: std::ops::Range<usize>,
        base: Option<&[Pixel]>,
        diff: Option<(Option<&Tile>, Option<&Tile>)>,
    ) -> Vec<Pixel> {
        let columns = (self.size.0 - k as u32 * SIDE).min(SIDE);
        let rows = (self.size.1 - (k >> 32) as u32 * SIDE).min(SIDE);
        let inside = (0..rows).flat_map(|y| (0..columns).map(move |x| (y * SIDE + x) as usize));
        let get = |id: u64| self.inputs.get(&id).and_then(|t| t.get(&k));
        // 別の親の切り抜きが下層を参照し得る時は、途中から始めない。
        let cover = keep
            .is_empty()
            .then(|| {
                range.clone().rev().find(|&index| {
                    let s = &self.steps[index];
                    s.opacity == 255
                        && s.mask.is_none()
                        && s.blend == Blend::Normal
                        && get(s.layer).is_some_and(|t| inside.clone().all(|i| t[i][3] == 255))
                })
            })
            .flatten();
        let mut result = base
            .map(<[Pixel]>::to_vec)
            .unwrap_or_else(|| vec![[0; 4]; (SIDE * SIDE) as usize]);
        if let Some(index) = cover {
            let pixels = get(self.steps[index].layer).unwrap();
            for i in inside.clone() {
                result[i] = pixels[i];
            }
        } else if base.is_none() && self.white {
            for i in inside.clone() {
                result[i] = [255; 4];
            }
        }
        // 切り抜きは、同じまとまりのすぐ下の層に残った濃さに従う。
        let mut previous: BTreeMap<_, Vec<u8>> = BTreeMap::new();
        let start = cover.map_or(range.start, |i| i + 1);
        let mut dirty = Vec::new();
        if let Some((old, new)) = diff {
            dirty.reserve((rows * columns) as usize);
            let last = self.flat.get(&k);
            for i in inside.clone() {
                if old.map_or([0; 4], |t| t[i]) == new.map_or([0; 4], |t| t[i]) {
                    result[i] = last.map_or([0; 4], |t| t[i]);
                } else {
                    dirty.push(i);
                }
            }
        }
        if diff.is_none() {
            dirty.extend(inside);
        } else if dirty.is_empty() {
            return result;
        }
        for (index, s) in self.steps.iter().enumerate().take(range.end).skip(start) {
            let cut = previous.remove(&s.parent);
            let mask = s.mask.map(get);
            let Some(pixels) = get(s.layer) else { continue };
            if s.opacity == 0 || mask == Some(None) || (s.clip && cut.is_none()) {
                continue;
            }
            let mut alpha = (keep.get(index) == Some(&true)).then(|| vec![0; result.len()]);
            for &i in &dirty {
                let mut src = pixels[i];
                if src[3] == 0 {
                    continue;
                }
                if let Some(Some(m)) = mask {
                    src[3] = mul(src[3], m[i][3]);
                }
                if s.clip {
                    src[3] = mul(src[3], cut.as_ref().map_or(0, |c| c[i]));
                }
                if src[3] != 0 {
                    if let Some(a) = &mut alpha {
                        a[i] = mul(src[3], s.opacity);
                    }
                    result[i] = over(result[i], src, s.opacity, s.blend);
                }
            }
            if let Some(a) = alpha {
                previous.insert(s.parent, a);
            }
        }
        result
    }
    fn visible(mut result: Vec<Pixel>) -> Option<Vec<Pixel>> {
        let mut left = false;
        for c in &mut result {
            if c[3] == 0 {
                *c = [0; 4];
            }
            left |= c[3] != 0;
        }
        left.then_some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 旧版と同じく全画素を逆変換し、同じ重ね方で最後の絵まで照合する。
    fn check_turn(p: &Project, look: &mut Composite) -> Tiles {
        let stage = p.selected_stage();
        let mut cache = Cache::default();
        let f = evaluate(p, stage, 0_f64.into(), &mut cache).unwrap();
        let actual = look.update(p, stage, f).unwrap();
        let (w, h) = p.size();
        let full = |l: &Layer| {
            if !l.values.contains_key("pivot.rotation") {
                return Ok(None);
            }
            let pose = drawing::pose(p, l, Some(f));
            let mut pixels = vec![[0; 4]; (w * h) as usize];
            for y in 0..h {
                for x in 0..w {
                    let [u, v] = pose.local([x as f64 + 0.5, y as f64 + 0.5]);
                    if u >= 0. && v >= 0. && u < w as f64 && v < h as f64 {
                        let (key, i) = offset(u as u32, v as u32);
                        if let Some(tile) = l.tiles.get(&key)
                            && tile[i][3] != 0
                        {
                            pixels[(y * w + x) as usize] = tile[i];
                        }
                    }
                }
            }
            Ok(Some(pixels))
        };
        let expected = Composite::default()
            .update_with(p, stage, f, full, |_| false)
            .unwrap();
        let flat = actual.into_values().flatten().next().unwrap().tiles;
        assert_eq!(flat, expected.into_values().flatten().next().unwrap().tiles);
        flat
    }

    #[test]
    fn rotated_ink_matches_full_canvas_through_mask_clip_paint_and_undo() {
        let mut e = Editor::new(Project::new("窓".into(), 197, 143).unwrap());
        e.workspace().brush.diameter = 220.;
        e.workspace().brush.color = [64, 145, 190];
        e.begin([98., 71.]).unwrap();
        e.finish(false);
        e.edit(Edit::Add("光".into())).unwrap();
        e.workspace().brush.diameter = 12.;
        e.workspace().brush.color = [240, 80, 15];
        e.begin([0., 0.]).unwrap();
        e.line([196., 142.]).unwrap();
        e.finish(false);
        let top = e.project().layers()[1].uid();
        let area = Region::make((197, 143), |x, _| if x < 95 { 120 } else { 0 });
        e.manual(area.mask_ops(e.project(), 1, false)).unwrap();
        let mask = e.project().layers()[1].mask.unwrap();
        e.manual(vec![
            Op::Set(top.at("clip"), Value::Bool(true)),
            Op::Set(top.at("blend"), Value::Choice("Multiply".into())),
            Op::Set(top.at("opacity"), Value::Number(143.)),
            Op::Set(top.at("pivot.rotation"), Value::Number(12.)),
            Op::Set(mask.at("pivot.rotation"), Value::Number(3.)),
        ])
        .unwrap();
        let mut look = Composite::default();
        for [angle, sx, sy, dx, dy] in [
            [12., 1., 1., 0., 0.],
            [102., -1., 1., 0.5, -0.5],
            [-19., 1.7, -0.6, 32., -15.],
            [192., 0.4, 0.7, -23., 4.],
            [47., 1., 1., 0., 0.],
        ] {
            e.manual(
                [
                    ("rotation", angle),
                    ("scale.x", sx),
                    ("scale.y", sy),
                    ("position.x", dx),
                    ("position.y", dy),
                ]
                .into_iter()
                .map(|(k, v)| Op::Set(top.at(k), Value::Number(v)))
                .collect(),
            )
            .unwrap();
            check_turn(e.project(), &mut look);
        }
        let before = check_turn(e.project(), &mut look);
        e.workspace().selected = top.1;
        e.begin([120., 53.]).unwrap();
        e.finish(false);
        assert_ne!(check_turn(e.project(), &mut look), before);
        e.undo();
        assert_eq!(check_turn(e.project(), &mut look), before);
        assert_eq!(check_turn(&reopen(e.project()), &mut look), before);
    }

    #[test]
    fn small_rotated_mark_skips_empty_tiles_and_stationary_frames() {
        let mut e = Editor::new(Project::new("灯".into(), 1024, 768).unwrap());
        e.workspace().brush.diameter = 6.;
        e.begin([350., 350.]).unwrap();
        e.finish(false);
        let id = e.project().layers()[0].uid();
        e.manual(vec![
            Op::Set(id.at("blend"), Value::Choice("Screen".into())),
            Op::Set(id.at("pivot.rotation"), Value::Number(0.)),
            Op::Set(id.at("rotation"), Value::Number(27.)),
        ])
        .unwrap();
        let p = e.project();
        let stage = p.selected_stage();
        let mut look = Composite::default();
        let mut cache = Cache::default();
        TURNED_TILES.set(0);
        for time in [0., 0.1, 0.2] {
            let f = evaluate(p, stage, time.into(), &mut cache).unwrap();
            look.update(p, stage, f).unwrap();
            let count = TURNED_TILES.replace(0);
            if time == 0. {
                // 一枚の正方形は回しても縦横それぞれ最大三枚に掛かる。
                assert!((1..=9).contains(&count));
            } else {
                assert_eq!(count, 0);
            }
        }
    }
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
        let p = reopen(e.project());
        let l = &p.layers()[0];
        assert_eq!(l.pixel(8, 8), before);
        let m = l.mask.unwrap();
        assert_eq!(p.layer(m).unwrap().pixel(8, 8)[3], 0);
        assert_eq!(p.layer(m).unwrap().pixel(20, 8)[3], 255);
        let mut e = Editor::new(p);
        e.manual(r.mask_ops(e.project(), 0, true)).unwrap();
        assert_eq!(e.project().layer(m).unwrap().pixel(8, 8)[3], 255);
    }
    fn reopen(project: &Project) -> Project {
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
            .submit(project, storage::Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        drop(writer);
        storage::open(&path).unwrap()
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
    fn masked_turns_match_full_stack_even_after_undo() {
        let mut e = Editor::new(Project::new("Ink".into(), 97, 47).unwrap());
        for i in 0..5 {
            if i > 0 {
                e.edit(Edit::Add(format!("Ink {i}"))).unwrap();
            }
            e.workspace().brush.diameter = 43.;
            e.workspace().brush.color = [40 * i, 90, 201];
            e.workspace().brush.opacity = 113;
            e.begin([0., 22.]).unwrap();
            e.line([96., 22.]).unwrap();
            e.finish(false);
        }
        let top = e.project().layers()[2].uid();
        e.manual(vec![Op::Set(top.at("clip"), Value::Bool(true))])
            .unwrap();
        let area = Region::make((97, 47), |x, _| if x < 61 { 120 } else { 0 });
        e.manual(area.mask_ops(e.project(), 0, false)).unwrap();
        e.workspace().selected = e.project().layers()[1].id;
        let mut look = Composite::default();
        let mut check = |p: &Project| {
            let stage = p.selected_stage();
            let mut cache = Cache::default();
            let f = evaluate(p, stage, 0_f64.into(), &mut cache).unwrap();
            let flat = |c: &mut Composite| {
                c.update(p, stage, f)
                    .unwrap()
                    .into_values()
                    .flatten()
                    .next()
                    .unwrap()
                    .tiles
            };
            let actual = flat(&mut look);
            let mut expected = flat(&mut Composite::around(0, 0));
            expected.extend(flat(&mut Composite::around(64, 0)));
            assert_eq!(actual, expected);
        };
        check(e.project());
        e.workspace().brush.diameter = 9.;
        e.begin([2., 3.]).unwrap();
        for pt in [[95., 44.], [65., 3.], [6., 39.]] {
            e.line(pt).unwrap();
            check(e.project());
        }
        e.finish(false);
        e.undo();
        check(e.project());
    }
    #[test]
    fn stroke_recomposes_only_touched_tiles() {
        let mut e = Editor::new(Project::new("重ね".into(), 200, 150).unwrap());
        let mut look = Composite::default();
        let flat = |c: &mut Composite, p: &Project| {
            let stage = p.selected_stage();
            let mut cache = Cache::default();
            let f = evaluate(p, stage, 0_f64.into(), &mut cache).unwrap();
            let out = c.update(p, stage, f).unwrap();
            out.into_values().flatten().next().unwrap().tiles
        };
        e.workspace().brush.diameter = 60.;
        for (i, blend) in ["Multiply", "Screen", "Add"].into_iter().enumerate() {
            if i > 0 {
                e.edit(Edit::Add("上".into())).unwrap();
            }
            e.workspace().brush.color = [90 * i as u8, 200, 60];
            e.begin([10., 20. + 30. * i as f32]).unwrap();
            e.line([190., 140.]).unwrap();
            e.finish(false);
            let id = e.project().layers()[i].uid();
            e.manual(vec![Op::Set(id.at("blend"), Value::Choice(blend.into()))])
                .unwrap();
        }
        let area = Region::make((200, 150), |x, _| if x < 120 { 255 } else { 0 });
        e.manual(area.mask_ops(e.project(), 1, false)).unwrap();
        let top = e.project().layers()[2].uid();
        e.manual(vec![Op::Set(top.at("clip"), Value::Bool(true))])
            .unwrap();
        let before = flat(&mut look, e.project());
        e.workspace().selected = e.project().layers()[0].id;
        e.workspace().brush.diameter = 8.;
        e.begin([30., 30.]).unwrap();
        e.finish(false);
        for (step, few) in [(0, true), (1, true), (2, false), (3, false)] {
            match step {
                1 => e.undo(),
                2 => e
                    .manual(vec![Op::Set(top.at("opacity"), Value::Number(120.))])
                    .unwrap(),
                3 => e
                    .manual(vec![Op::Set(top.at("clip"), Value::Bool(false))])
                    .unwrap(),
                _ => {}
            }
            let now = flat(&mut look, e.project());
            assert_eq!(now, flat(&mut Composite::default(), e.project()));
            if few {
                let kept = now
                    .iter()
                    .filter(|(k, t)| before.get(k).is_some_and(|o| Arc::ptr_eq(o, t)));
                assert_eq!(kept.count(), before.len() - 1);
            }
        }
    }
    #[test]
    fn quick_blend_keeps_every_colour() {
        for alpha in 0..=255u8 {
            for opacity in [1, 128, 254, 255] {
                for v in (0..=255u8).step_by(5) {
                    for back in [255, 90] {
                        let (src, dst) = ([v, 255 - v, 7, alpha], [255 - v, v / 2, v, back]);
                        let a = alpha as u32 * opacity as u32;
                        assert_eq!(
                            over(dst, src, opacity, Blend::Normal),
                            over_any(dst, src, a, Blend::Normal)
                        );
                    }
                }
            }
        }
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
