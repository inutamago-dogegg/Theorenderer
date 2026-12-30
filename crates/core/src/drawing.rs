use super::*;
pub type XY = [f64; 2];
impl Layer {
    pub const OUTSIDE_CEL: &str = "このコマには描けません。";

    pub fn shown_at(&self, seconds: f64) -> bool {
        !matches!(self.values.get("start"), Some(Value::Time(t)) if seconds < t.seconds())
            && !matches!(self.values.get("end"), Some(Value::Time(t)) if seconds >= t.seconds())
    }

    pub fn dot_size(&self, (w, h): (u32, u32)) -> Option<(u32, u32)> {
        let Value::Vec2([x, y]) = self.values.get("resolution")? else {
            return None;
        };
        (self.content == Content::Raster
            && *x >= 1.
            && *y >= 1.
            && *x <= w as f64
            && *y <= h as f64)
            .then_some((*x as u32, *y as u32))
    }

    pub fn expanded_dots(&self, size: (u32, u32)) -> Option<Vec<Pixel>> {
        let (w, h) = self.dot_size(size)?;
        let (width, height) = size;
        let mut pixels = Vec::with_capacity(width as usize * height as usize);
        if matches!(self.values.get("filter"),Some(Value::Text(s)) if s=="linear") {
            pixels
                .extend((0..width * height).map(|i| self.screen_pixel(size, i % width, i / width)));
        } else {
            // 最近傍では同じ行を繰り返す。タイルを探すのは元の絵の画素ごとに一度。
            let index =
                |i: u32, n: u32, total: u32| ((i as f64 + 0.5) * n as f64 / total as f64) as u32;
            let columns: Vec<_> = (0..width).map(|x| index(x, w, width) as usize).collect();
            let mut row = Vec::with_capacity(w as usize);
            let mut prev = None;
            for y in 0..height {
                let j = index(y, h, height);
                if prev == Some(j) {
                    pixels.extend_from_within(pixels.len() - width as usize..);
                } else {
                    row.clear();
                    row.extend((0..w).map(|i| self.pixel(i, j)));
                    pixels.extend(columns.iter().map(|&i| row[i]));
                    prev = Some(j);
                }
            }
        }
        Some(pixels)
    }

    pub fn screen_pixel(&self, size: (u32, u32), x: u32, y: u32) -> Pixel {
        let Some((w, h)) = self.dot_size(size) else {
            return self.pixel(x, y);
        };
        let u = (x as f64 + 0.5) * w as f64 / size.0 as f64;
        let v = (y as f64 + 0.5) * h as f64 / size.1 as f64;
        if !matches!(self.values.get("filter"),Some(Value::Text(s)) if s=="linear") {
            return self.pixel(u as u32, v as u32);
        }
        let axis = |p: f64, n: u32| {
            let p = (p - 0.5).clamp(0., (n - 1) as f64);
            [
                (p as u32, 1. - p.fract()),
                ((p as u32 + 1).min(n - 1), p.fract()),
            ]
        };
        let mut sum = [0.; 4];
        for (i, a) in axis(u, w) {
            for (j, b) in axis(v, h) {
                let c = self.pixel(i, j);
                let alpha = c[3] as f64 * a * b;
                for k in 0..3 {
                    sum[k] += alpha * c[k] as f64;
                }
                sum[3] += alpha;
            }
        }
        if sum[3] < 0.5 {
            return [0; 4];
        }
        std::array::from_fn(|k| {
            if k == 3 {
                sum[3].round() as u8
            } else {
                (sum[k] / sum[3]).round() as u8
            }
        })
    }
}
pub fn moving(l: &Layer) -> bool {
    l.values.contains_key("pivot.rotation")
        || l.values.contains_key("mechanism")
        || l.values.get("part_layer").and_then(Value::id).is_some()
}
pub fn base<'a>(p: &'a Project, l: &'a Layer) -> &'a Layer {
    l.values
        .get("part_layer")
        .and_then(Value::id)
        .and_then(|id| p.layer(id).ok())
        .unwrap_or(l)
}
#[derive(Clone, Copy, PartialEq)]
pub struct Pose {
    center: XY,
    scale: XY,
    horizontal: f64,
    shift: f64,
    sin: f64,
    cos: f64,
}
impl Pose {
    pub fn screen(self, [x, y]: XY) -> XY {
        let [a, b] = self.center;
        let (x, y) = ((x - a) * self.scale[0], (y - b) * self.scale[1]);
        [
            a + self.horizontal + x * self.cos - y * self.sin,
            b + y * self.cos + x * self.sin - self.shift,
        ]
    }
    pub fn local(self, [x, y]: XY) -> XY {
        let [a, b] = self.center;
        let (x, y) = (x - a - self.horizontal, y + self.shift - b);
        [
            a + (x * self.cos + y * self.sin) / self.scale[0],
            b + (y * self.cos - x * self.sin) / self.scale[1],
        ]
    }
}
/// 回す時に動かない点。作品の中央からの、絵の上での距離で持つ。
pub fn pivot(l: &Layer) -> Option<XY> {
    let n = |k: &str| l.values.get(k)?.number().ok();
    Some([n("pivot.x")?, n("pivot.y")?])
}
/// 描いてある範囲の中央。何も描いていなければない。
pub(crate) fn middle(l: &Layer) -> Option<XY> {
    let mut r = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut add = |[x, y]: XY| {
        r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)];
    };
    if let Content::Vector(lines) = &l.content {
        lines.iter().flat_map(|l| &l.points).for_each(|p| add(p.xy));
    } else {
        for (&k, tile) in l.tiles() {
            let (x0, y0) = (k as u32 * SIDE, (k >> 32) as u32 * SIDE);
            for (n, _) in tile.iter().enumerate().filter(|(_, p)| p[3] > 0) {
                let (x, y) = (x0 + n as u32 % SIDE, y0 + n as u32 / SIDE);
                add([x.into(), y.into()]);
                add([f64::from(x) + 1., f64::from(y) + 1.]);
            }
        }
    }
    (r[0] <= r[2]).then(|| [(r[0] + r[2]) / 2., (r[1] + r[3]) / 2.])
}
/// 支点の位置から、作品の中央だった点の位置までのずれ。
pub fn swing([x, y]: XY, scale: XY, sin: f64, cos: f64) -> XY {
    let (u, v) = (x * scale[0], y * scale[1]);
    [x - (u * cos - v * sin), y - (v * cos + u * sin)]
}
/// 作品の中央から測った、移動、回転、倍率。
pub fn placed<'a>(l: &'a Layer, f: Option<&'a Frame>, (w, h): (u32, u32)) -> Pose {
    let n = |k: &str, fallback| {
        f.and_then(|f| f.values.get(&l.uid().at(k)).map(|v| &v.value))
            .or_else(|| l.values.get(k))
            .and_then(|v| v.number().ok())
            .unwrap_or(fallback)
    };
    let start = l
        .values
        .get("pivot.rotation")
        .and_then(|v| v.number().ok())
        .unwrap_or(0.);
    let (sin, cos) = (n("rotation", 0.) - start).to_radians().sin_cos();
    let scale = [n("scale.x", 1.), n("scale.y", 1.)];
    let [x, y] = pivot(l).map_or([0.; 2], |v| swing(v, scale, sin, cos));
    Pose {
        center: [w as f64 / 2., h as f64 / 2.],
        scale,
        horizontal: n("position.x", 0.) + x,
        shift: -n("position.y", 0.) - y,
        sin,
        cos,
    }
}
pub fn pose(p: &Project, l: &Layer, f: Option<&Frame>) -> Pose {
    if l.is_gradient() || matches!(l.values.get("pivot.rotation"), Some(Value::Number(_))) {
        let mut cache = crate::Cache::default();
        let f = f.or_else(|| crate::evaluate(p, l.stage, p.workspace.time.into(), &mut cache).ok());
        return placed(l, f, p.size());
    }
    if let Some(i) = p
        .items(Kind::Paint)
        .find(|i| i.link("layer") == Some(l.uid()))
        && let (Some(Value::Vec2(a)), Some(Value::Vec2(b))) =
            (i.values.get("origin"), i.values.get("placed"))
    {
        return Pose {
            center: [706., 266.],
            scale: [1.; 2],
            horizontal: b[0] - a[0],
            shift: a[1] - b[1],
            cos: 1.,
            sin: 0.,
        };
    }
    let l = base(p, l);
    let role = match l.values.get("mechanism") {
        Some(Value::Text(s)) => s.as_str(),
        _ => "",
    };
    let open = f
        .and_then(|f| f.values.get(&l.uid().at("opening")).map(|v| &v.value))
        .or_else(|| l.values.get("opening"))
        .and_then(|v| v.number().ok())
        .unwrap_or(0.);
    let (sin, cos) = if role == "wheel" {
        (open * 0.046).sin_cos()
    } else {
        (0., 1.)
    };
    Pose {
        center: [706., 266.],
        scale: [1.; 2],
        horizontal: 0.,
        shift: if role == "gate" { open * 1.8 } else { 0. },
        sin,
        cos,
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Style {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contour: Option<Contour>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<u64>,
    pub cut: bool,
    pub unite: bool,
    pub square: bool,
    pub stroke_name: String,
    pub fill_name: String,
    pub rectangle: Option<f64>,
}
/// 同じ形の輪郭はまとめて塗る。穴の下にある別の形の色を残す。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Contour {
    pub group: u64,
    pub even_odd: bool,
    pub cap: Cap,
    pub join: Join,
    pub miter_limit: f32,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub enum Cap {
    Butt,
    Round,
    Square,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub enum Join {
    Miter,
    MiterClip,
    Round,
    Bevel,
}
type ContourPainter = fn(&[Line], u32, u32, XY) -> Option<Vec<u8>>;
pub static CONTOUR_PAINTER: std::sync::OnceLock<ContourPainter> = std::sync::OnceLock::new();

fn outlined(l: &Line) -> bool {
    l.style.contour.is_some()
        && !l.style.cut
        && !l.style.unite
        && !l.style.square
        && l.points.first().is_some_and(|first| {
            l.points
                .iter()
                .all(|p| p.width == first.width && p.density == 1.)
        })
}
fn contoured(l: &Line) -> bool {
    l.style.contour.is_some()
        && l.fill.is_some()
        && !l.style.cut
        && !l.style.unite
        && !l.style.square
}
/// 一つの形の輪郭を途中で分けずに、まとめて描ける数。
fn whole(lines: &[Line]) -> usize {
    let count = lines.iter().take_while(|l| outlined(l)).count();
    let Some(next) = lines.get(count).filter(|l| l.style.contour.is_some()) else {
        return count;
    };
    let split = lines[..count]
        .iter()
        .rev()
        .take_while(|l| l.style.contour == next.style.contour)
        .count();
    count - split
}
/// 線の色や幅を途中で変えた形も、塗りだけは穴ごとまとめて描く。
fn contour_fill(lines: &[Line], w: u32, h: u32, offset: XY) -> Option<(usize, Vec<u8>)> {
    let first = lines.first().filter(|l| contoured(l))?;
    let count = lines
        .iter()
        .take_while(|l| {
            contoured(l) && l.style.contour == first.style.contour && l.fill == first.fill
        })
        .count();
    let mut fill = lines[..count].to_vec();
    for l in &mut fill {
        l.ink.color = [0; 4];
    }
    Some((count, CONTOUR_PAINTER.get()?(&fill, w, h, offset)?))
}
pub fn frame_number(p: &Project, seconds: f64) -> u64 {
    (seconds * p.fps.map_or(30., |t| t.seconds()) + 1e-8).floor() as u64
}

pub fn at_frame(lines: &[Line], frame: u64) -> std::borrow::Cow<'_, [Line]> {
    let visible = |l: &Line| l.style.frame.is_none_or(|n| n == frame);
    if lines.iter().all(visible) {
        lines.into()
    } else {
        std::borrow::Cow::Owned(lines.iter().filter(|l| visible(l)).cloned().collect())
    }
}

pub fn add(a: XY, b: XY) -> XY {
    [a[0] + b[0], a[1] + b[1]]
}
pub fn sub(a: XY, b: XY) -> XY {
    [a[0] - b[0], a[1] - b[1]]
}
fn mul(a: XY, t: f64) -> XY {
    a.map(|x| x * t)
}
fn dot(a: XY, b: XY) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
pub fn len(a: XY) -> f64 {
    a[0].hypot(a[1])
}
fn mix(a: XY, b: XY, t: f64) -> XY {
    add(a, mul(sub(b, a), t))
}
pub fn point(xy: XY, width: f64) -> Point {
    Point {
        xy,
        width,
        handles: [[0.; 2]; 2],
        density: 1.,
    }
}
/// 手描きの点を一つ足したとき、直前の点だけで前後の接線をそろえる。
pub fn smooth_last_join(points: &mut [Point]) {
    let [.., a, b, c] = points else { return };
    let u = sub(b.xy, a.xy);
    let v = sub(c.xy, b.xy);
    let (left, right) = (len(u), len(v));
    // 折り返し、角、直線はそのまま。短い側を越えて膨らませない。
    if dot(u, v) <= 0. || dot(u, v) >= 0.9999 * left * right {
        return;
    }
    let tangent = add(mul(u, 1. / left), mul(v, 1. / right));
    let arm = mul(tangent, left.min(right) / (3. * len(tangent)));
    b.handles = [mul(arm, -1.), arm];
}

#[test]
fn freehand_keeps_corners_and_pressure() {
    let mut path = [
        point([0., 0.], 2.),
        point([30., 0.], 5.),
        point([33., 4.], 1.),
    ];
    smooth_last_join(&mut path);
    let middle = &path[1];
    assert_eq!(middle.xy, [30., 0.]);
    assert_eq!(middle.width, 5.);
    let [a, b] = middle.handles;
    assert_eq!(a, mul(b, -1.));
    assert!(b[0] > 0. && b[1] > 0. && len(b) < 1.67);
    for end in [[30., 0.], [27., 4.], [60., 0.]] {
        path[1] = point([30., 0.], 5.);
        path[2].xy = end;
        smooth_last_join(&mut path);
        assert_eq!(path[1].handles, [[0.; 2]; 2]);
    }
}

pub fn outline(kind: &str, a: XY, b: XY, width: f64, radius: f64) -> Vec<Point> {
    let [x, y] = [a[0].min(b[0]), a[1].min(b[1])];
    let [w, h] = [(a[0] - b[0]).abs(), (a[1] - b[1]).abs()];
    let p = |x, y| point([x, y], width);
    match kind {
        "多角形" => (0..6)
            .map(|i| {
                let t = i as f64 * std::f64::consts::PI / 3.;
                p(x + w * (1. + t.cos()) / 2., y + h * (1. + t.sin()) / 2.)
            })
            .collect(),
        "長方形" | "楕円" => {
            let (u, v) = if kind == "楕円" {
                (w / 2., h / 2.)
            } else {
                let r = radius.min(w / 2.).min(h / 2.);
                (r, r)
            };
            let mut pts = vec![
                p(x + u, y),
                p(x + w - u, y),
                p(x + w, y + v),
                p(x + w, y + h - v),
                p(x + w - u, y + h),
                p(x + u, y + h),
                p(x, y + h - v),
                p(x, y + v),
            ];
            for (i, d) in [[u, 0.], [0., v], [-u, 0.], [0., -v]]
                .into_iter()
                .enumerate()
            {
                let j = 2 * i;
                pts[j + 1].handles[1] = mul(d, 0.55228475);
                pts[j].handles[0] = mul(d, -0.55228475);
            }
            // 直線部分が消える角では、両側の取っ手を一つの点に集める。
            for i in (0..8).rev() {
                let j = (i + 1) % pts.len();
                if i != j && pts[i].xy == pts[j].xy {
                    pts[i].handles[1] = pts[j].handles[1];
                    pts.remove(j);
                }
            }
            pts
        }
        "曲線" => {
            let mut pts = vec![point(a, width), point(b, width)];
            let delta = sub(b, a);
            let handle = if delta[0].abs() < delta[1].abs() {
                [0., delta[1] * 0.6]
            } else {
                [delta[0] * 0.6, 0.]
            };
            pts[0].handles[1] = handle;
            pts[1].handles[0] = mul(handle, -1.);
            pts
        }
        _ => vec![point(a, width), point(b, width)],
    }
}
pub fn bounds(points: &[Point]) -> [XY; 2] {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in points {
        for i in 0..2 {
            lo[i] = lo[i].min(p.xy[i]);
            hi[i] = hi[i].max(p.xy[i]);
        }
    }
    [lo, hi]
}
pub fn flatten(line: &Line) -> Vec<Point> {
    flatten_with(line, |_, _| {})
}
fn flatten_with(line: &Line, mut visit: impl FnMut(usize, f64)) -> Vec<Point> {
    let mut out = vec![];
    let Some(first) = line.points.first() else {
        return out;
    };
    out.push(first.clone());
    for (j, (a, b)) in line
        .points
        .iter()
        .zip(
            line.points
                .iter()
                .skip(1)
                .chain(line.closed.then_some(first)),
        )
        .enumerate()
    {
        let c = add(a.xy, a.handles[1]);
        let d = add(b.xy, b.handles[0]);
        let n = if c == a.xy && d == b.xy {
            1
        } else {
            ((len(sub(c, a.xy)) + len(sub(d, b.xy))).sqrt() * 3.)
                .ceil()
                .clamp(4., 1024.) as usize
        };
        for i in 1..=n {
            let t = i as f64 / n as f64;
            visit(j, t);
            let e = mix(c, d, t);
            let mut p = point(
                mix(mix(mix(a.xy, c, t), e, t), mix(e, mix(d, b.xy, t), t), t),
                a.width + (b.width - a.width) * t,
            );
            p.density = a.density + (b.density - a.density) * t;
            out.push(p);
        }
    }
    if out.len() == 1 {
        out.push(first.clone())
    }
    out
}
fn projection(p: XY, a: XY, b: XY) -> f64 {
    let v = sub(b, a);
    dot(sub(p, a), v) / dot(v, v).max(1e-20)
}
fn edge(p: XY, a: &Point, b: &Point, square: bool) -> f64 {
    let t = projection(p, a.xy, b.xy);
    let u = t.clamp(0., 1.);
    let r = (a.width + (b.width - a.width) * u) * 0.5;
    let dist = if square && a.xy != b.xy {
        len(sub(p, mix(a.xy, b.xy, t))).max((t - u).abs() * len(sub(a.xy, b.xy)))
    } else {
        len(sub(p, mix(a.xy, b.xy, u)))
    };
    if r == 0. {
        0.
    } else {
        (r + 0.5 - dist).clamp(0., 1.) * (a.density + (b.density - a.density) * u)
    }
}
fn inside(path: &[Point], p: XY) -> bool {
    let mut odd = false;
    for pair in path.windows(2) {
        let [x, y] = pair[0].xy;
        let [u, v] = pair[1].xy;
        if (y > p[1]) != (v > p[1]) && p[0] < x + (p[1] - y) * (u - x) / (v - y) {
            odd = !odd
        }
    }
    odd
}
pub fn hit(line: &Line, p: XY, tolerance: f64) -> bool {
    let path = flatten(line);
    (line.closed && line.fill.is_some() && inside(&path, p))
        || path.windows(2).any(|s| {
            let t = projection(p, s[0].xy, s[1].xy).clamp(0., 1.);
            len(sub(p, mix(s[0].xy, s[1].xy, t))) <= tolerance + s[0].width.max(s[1].width) / 2.
        })
}
fn over(dst: &mut Pixel, src: Pixel, coverage: f64) {
    let a = coverage * src[3] as f64;
    let b = dst[3] as f64 * (1. - a / 255.);
    if a > 0. {
        for i in 0..3 {
            dst[i] = ((src[i] as f64 * a + dst[i] as f64 * b) / (a + b)).round() as u8
        }
        dst[3] = (a + b).round() as u8
    }
}
fn silhouettes(lines: &[Line]) -> std::borrow::Cow<'_, [Line]> {
    if !lines.iter().any(|l| l.style.unite) {
        return std::borrow::Cow::Borrowed(lines);
    }
    let mut shapes = lines.to_vec();
    for i in 1..shapes.len() {
        if shapes[i].style.unite
            && shapes[i].closed
            && shapes[i - 1].closed
            && !shapes[i - 1].style.cut
        {
            let mut color = shapes[i - 1].fill.unwrap_or(shapes[i - 1].ink.color);
            color[3] = 255;
            for l in &mut shapes[i - 1..=i] {
                l.fill = Some(color);
                l.ink.color[3] = 0;
            }
        }
    }
    std::borrow::Cow::Owned(shapes)
}
pub fn pixel(lines: &[Line], p: XY) -> Pixel {
    let mut dst = [0; 4];
    let shapes = silhouettes(lines);
    let mut rest = shapes.as_ref();
    let mut filled = 0;
    while let Some((l, next)) = rest.split_first() {
        if filled == 0
            && outlined(l)
            && let Some(paint) = CONTOUR_PAINTER.get()
        {
            let count = whole(rest);
            if count > 0
                && let Some(src) = paint(&rest[..count], 1, 1, sub([0.5, 0.5], p))
            {
                over(&mut dst, src[..4].try_into().unwrap(), 1.);
                rest = &rest[count..];
                continue;
            }
        }
        if filled == 0
            && let Some((count, src)) = contour_fill(rest, 1, 1, sub([0.5, 0.5], p))
        {
            over(&mut dst, src[..4].try_into().unwrap(), 1.);
            filled = count;
        }
        rest = next;
        let skip = filled > 0;
        filled = filled.saturating_sub(1);
        let path = flatten(l);
        if l.closed && !skip && inside(&path, p) {
            if l.style.cut {
                dst = [0; 4];
                continue;
            }
            if let Some(c) = l.fill {
                over(&mut dst, c, 1.)
            }
        }
        if !l.style.cut {
            over(
                &mut dst,
                l.ink.color,
                path.windows(2)
                    .map(|s| edge(p, &s[0], &s[1], l.style.square))
                    .fold(0., f64::max),
            )
        }
    }
    dst
}

pub fn raster(lines: &[Line], w: u32, h: u32) -> Vec<Pixel> {
    raster_colors(lines, w, h, &[])
}
pub fn raster_layer(layer: &Layer, f: &Frame, frame: u64, w: u32, h: u32) -> Vec<Pixel> {
    let Content::Vector(lines) = &layer.content else {
        return vec![];
    };
    let poses = crate::placement::point_poses(f, layer);
    let mut lines = lines.clone();
    for (p, pose) in lines.iter_mut().flat_map(|l| &mut l.points).zip(&poses) {
        p.xy = [pose.offset[0], pose.offset[1]];
        p.width *= pose.scale;
        p.density *= pose.alpha;
    }
    // 値は隠れた線の点も数えるので、このコマの線と一緒に選び分ける。
    let shown = |l: &Line| l.style.frame.is_none_or(|n| n == frame);
    let mut rest = poses.as_slice();
    let mut poses = vec![];
    for l in &lines {
        let (own, next) = rest.split_at(l.points.len().min(rest.len()));
        rest = next;
        if shown(l) {
            poses.extend_from_slice(own);
        }
    }
    lines.retain(shown);
    let same_ink = lines
        .iter()
        .flat_map(|l| std::iter::repeat_n(l.ink.color, l.points.len()))
        .zip(&poses)
        .all(|(ink, pose)| pose.color == Some(ink.map(|v| f64::from(v) / 255.)));
    raster_colors(
        &lines,
        w,
        h,
        if same_ink && lines.iter().any(outlined) {
            &[]
        } else {
            &poses
        },
    )
}
fn raster_colors(
    lines: &[Line],
    w: u32,
    h: u32,
    mut poses: &[crate::placement::CopyPose],
) -> Vec<Pixel> {
    let mut out = vec![[0; 4]; w as usize * h as usize];
    let mut colors = if poses.is_empty() {
        vec![]
    } else {
        vec![[0; 4]; out.len()]
    };
    let mut mask = vec![0f32; out.len()];
    let mut touched = Vec::new();
    let shapes = silhouettes(lines);
    let mut rest = shapes.as_ref();
    let mut filled = 0;
    while let Some((l, next)) = rest.split_first() {
        if filled == 0
            && poses.is_empty()
            && outlined(l)
            && let Some(paint) = CONTOUR_PAINTER.get()
        {
            let count = whole(rest);
            if count > 0
                && let Some(src) = paint(&rest[..count], w, h, [0.; 2])
            {
                for (dst, c) in out.iter_mut().zip(src.as_chunks::<4>().0.iter()) {
                    over(dst, *c, 1.);
                }
                rest = &rest[count..];
                continue;
            }
        }
        if filled == 0
            && let Some((count, src)) = contour_fill(rest, w, h, [0.; 2])
        {
            for (dst, c) in out.iter_mut().zip(src.as_chunks::<4>().0.iter()) {
                over(dst, *c, 1.);
            }
            filled = count;
        }
        rest = next;
        let skip = filled > 0;
        filled = filled.saturating_sub(1);
        let mut shades = vec![];
        let path = if poses.is_empty() || l.points.is_empty() {
            flatten(l)
        } else {
            let (group, rest) = poses.split_at(l.points.len());
            poses = rest;
            let color = |i: usize| group[i % group.len()].color.unwrap();
            shades.push(color(0));
            let path = flatten_with(l, |j, t| {
                let (a, b) = (color(j), color(j + 1));
                shades.push(std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t));
            });
            shades.resize(path.len(), color(0));
            path
        };
        if path.is_empty() {
            continue;
        }
        let [lo, hi] = bounds(&path);
        if l.closed && !skip && (l.fill.is_some() || l.style.cut) {
            let mut xs = vec![];
            for y in lo[1] as u32..(hi[1].ceil() as u32).min(h) {
                for sample in 0..4 {
                    let row = y as f64 + (sample as f64 + 0.5) / 4.;
                    xs.clear();
                    for s in path.windows(2) {
                        let [a, b] = s[0].xy;
                        let [c, d] = s[1].xy;
                        if (b > row) != (d > row) {
                            xs.push(a + (row - b) * (c - a) / (d - b))
                        }
                    }
                    xs.sort_by(f64::total_cmp);
                    for span in xs.as_chunks::<2>().0 {
                        for x in span[0] as u32..(span[1].ceil() as u32).min(w) {
                            let i = (y * w + x) as usize;
                            if mask[i] == 0. {
                                touched.push(i)
                            }
                            mask[i] += ((span[1].min(x as f64 + 1.) - span[0].max(x as f64)) * 0.25)
                                as f32;
                        }
                    }
                }
            }
            for i in touched.drain(..) {
                if l.style.cut {
                    out[i][3] = (out[i][3] as f32 * (1. - mask[i])).round() as u8
                } else if let Some(c) = l.fill {
                    over(&mut out[i], c, mask[i] as f64)
                }
                mask[i] = 0.;
            }
        }
        if l.style.cut || l.ink.color[3] == 0 {
            continue;
        }
        for (j, s) in path.windows(2).enumerate() {
            let [a, b] = s[0].xy;
            let [c, d] = s[1].xy;
            let r = s[0].width.max(s[1].width) * 0.75 + 1.;
            for y in (b.min(d) - r) as u32..((b.max(d) + r).ceil() as u32).min(h) {
                let at = |v: f64| a + (c - a) * ((v - b) / (d - b)).clamp(0., 1.);
                let (u, v) = if b == d {
                    (a, c)
                } else {
                    (at(y as f64 - r), at(y as f64 + r + 1.))
                };
                for x in (u.min(v) - r) as u32..((u.max(v) + r).ceil() as u32).min(w) {
                    let k = edge(
                        [x as f64 + 0.5, y as f64 + 0.5],
                        &s[0],
                        &s[1],
                        l.style.square,
                    ) as f32;
                    let i = (y * w + x) as usize;
                    if k > mask[i] {
                        if mask[i] == 0. {
                            touched.push(i)
                        }
                        if !shades.is_empty() {
                            let t = projection([x as f64 + 0.5, y as f64 + 0.5], s[0].xy, s[1].xy)
                                .clamp(0., 1.);
                            colors[i] = std::array::from_fn(|k| {
                                ((shades[j][k] * (1. - t) + shades[j + 1][k] * t) * 255.).round()
                                    as u8
                            });
                        }
                        mask[i] = k;
                    }
                }
            }
        }
        for i in touched.drain(..) {
            over(
                &mut out[i],
                if shades.is_empty() {
                    l.ink.color
                } else {
                    colors[i]
                },
                mask[i] as f64,
            );
            mask[i] = 0.;
        }
    }
    out
}

pub fn stamp(lines: &[Line]) -> Vec<u8> {
    serde_json::to_vec(lines).unwrap_or_default()
}
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Erase {
    #[default]
    Whole,
    Crossing,
    Touch,
}
fn cross(a: XY, b: XY) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
pub fn line_ids(lines: &[Line]) -> impl Iterator<Item = u64> + use<> {
    let max = lines.iter().map(|l| l.id).max().unwrap_or(0);
    let used = (max > u64::MAX / 2).then(|| {
        lines
            .iter()
            .map(|l| l.id)
            .collect::<std::collections::BTreeSet<_>>()
    });
    (max..u64::MAX)
        .map(|n| n + 1)
        .chain((1..=max).filter(move |n| used.as_ref().is_some_and(|ids| !ids.contains(n))))
}
pub fn erase(lines: &mut Vec<Line>, p: XY, r: f64, mode: Erase) {
    erase_at(lines, p, r, mode, None)
}
pub fn erase_at(lines: &mut Vec<Line>, p: XY, r: f64, mode: Erase, frame: Option<u64>) {
    let mut ids = line_ids(lines);
    let paths: Vec<_> = lines
        .iter()
        .map(|l| {
            if matches!((frame, l.style.frame), (Some(a), Some(b)) if a != b) {
                vec![]
            } else {
                flatten(l)
            }
        })
        .collect();
    let mut result = vec![];
    for (i, l) in lines.drain(..).enumerate() {
        if l.style.cut || l.points.iter().all(|p| p.width == 0.) {
            result.push(l);
            continue;
        }
        let path = &paths[i];
        let mut cuts = vec![0., path.len().saturating_sub(1) as f64];
        let mut touched = vec![];
        for (j, s) in path.windows(2).enumerate() {
            let a = s[0].xy;
            let b = s[1].xy;
            let v = sub(b, a);
            let t = projection(p, a, b);
            let radius = r + (s[0].width + s[1].width) * 0.25;
            let distance = len(sub(p, mix(a, b, t.clamp(0., 1.))));
            if distance <= radius {
                let h = ((radius.powi(2) - len(sub(p, mix(a, b, t))).powi(2)).max(0.)).sqrt()
                    / len(v).max(1e-12);
                touched.push((j as f64 + (t - h).max(0.), j as f64 + (t + h).min(1.)));
            }
        }
        if touched.is_empty() {
            result.push(l);
            continue;
        }
        if mode == Erase::Whole {
            continue;
        }
        if l.closed && l.fill.is_some() {
            let mut fill = l.clone();
            for p in &mut fill.points {
                p.width = 0.;
            }
            result.push(fill);
        }
        if mode == Erase::Crossing {
            for (j, s) in path.windows(2).enumerate() {
                let a = s[0].xy;
                let v = sub(s[1].xy, a);
                for (k, other) in paths.iter().enumerate() {
                    if k == i || other.is_empty() {
                        continue;
                    }
                    for o in other.windows(2) {
                        let u = sub(o[1].xy, o[0].xy);
                        let d = cross(v, u);
                        if d.abs() < 1e-10 {
                            continue;
                        }
                        let delta = sub(o[0].xy, a);
                        let t = cross(delta, u) / d;
                        if (0.0..=1.).contains(&t) && (0.0..=1.).contains(&(cross(delta, v) / d)) {
                            cuts.push(j as f64 + t)
                        }
                    }
                }
            }
        } else {
            for &(a, b) in &touched {
                cuts.extend([a, b]);
            }
        }
        cuts.sort_by(f64::total_cmp);
        let at = |t: f64| {
            let j = (t as usize).min(path.len() - 2);
            let u = t - j as f64;
            let a = &path[j];
            let b = &path[j + 1];
            let mut q = point(mix(a.xy, b.xy, u), a.width + (b.width - a.width) * u);
            q.density = a.density + (b.density - a.density) * u;
            q
        };
        let mut start = None;
        for span in cuts.windows(2) {
            let (a, b) = (span[0], span[1]);
            if b - a < 1e-9 {
                continue;
            }
            let remove = touched.iter().any(|&(lo, hi)| hi > a && lo < b);
            if !remove {
                start.get_or_insert(a);
            }
            if (remove || b == *cuts.last().unwrap())
                && let Some(lo) = start.take()
            {
                let hi = if remove { a } else { b };
                let mut part = l.clone();
                part.id = ids.next().unwrap();
                part.closed = false;
                part.fill = None;
                part.style.fill_name.clear();
                part.style.unite = false;
                part.style.rectangle = None;
                part.points = vec![at(lo)];
                for n in lo.floor() as usize + 1..hi.ceil() as usize {
                    part.points.push(at(n as f64))
                }
                part.points.push(at(hi));
                result.push(part);
            }
        }
    }
    *lines = result;
}

fn extent(l: &Line) -> [XY; 2] {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in &l.points {
        let pad = p.width + 2.;
        for xy in [p.xy, add(p.xy, p.handles[0]), add(p.xy, p.handles[1])] {
            for i in 0..2 {
                lo[i] = lo[i].min(xy[i] - pad);
                hi[i] = hi[i].max(xy[i] + pad)
            }
        }
    }
    [lo, hi]
}
/// 動かした線の前後にかかる範囲だけを下から描き直す。
#[derive(Default)]
pub struct Canvas {
    size: (u32, u32),
    lines: Vec<Line>,
    pixels: Vec<Pixel>,
}
impl Canvas {
    pub fn update(&mut self, lines: &[Line], w: u32, h: u32) -> &[Pixel] {
        if self.size != (w, h)
            || lines
                .iter()
                .chain(&self.lines)
                .any(|l| l.style.unite || l.style.contour.is_some())
        {
            self.pixels = raster(lines, w, h);
            self.size = (w, h);
        } else {
            let mut lo = [w, h];
            let mut hi = [0, 0];
            for i in 0..lines.len().max(self.lines.len()) {
                let a = self.lines.get(i);
                let b = lines.get(i);
                if a == b {
                    continue;
                }
                for l in [a, b].into_iter().flatten() {
                    let [min, max] = extent(l);
                    for j in 0..2 {
                        lo[j] = lo[j].min(min[j] as u32);
                        hi[j] = hi[j].max(max[j].ceil() as u32);
                    }
                }
            }
            hi[0] = hi[0].min(w);
            hi[1] = hi[1].min(h);
            if lo[0] < hi[0] && lo[1] < hi[1] {
                let patch: Vec<_> = lines
                    .iter()
                    .filter_map(|l| {
                        let [min, max] = extent(l);
                        if (0..2).any(|j| max[j] < lo[j] as f64 || min[j] > hi[j] as f64) {
                            return None;
                        }
                        let mut item = l.clone();
                        for p in &mut item.points {
                            p.xy = sub(p.xy, lo.map(f64::from));
                        }
                        Some(item)
                    })
                    .collect();
                let width = hi[0] - lo[0];
                let pixels = raster(&patch, width, hi[1] - lo[1]);
                for (y, row) in pixels.chunks_exact(width as usize).enumerate() {
                    let offset = (lo[1] as usize + y) * w as usize + lo[0] as usize;
                    self.pixels[offset..offset + row.len()].copy_from_slice(row);
                }
            }
        }
        lines.clone_into(&mut self.lines);
        &self.pixels
    }
}

pub fn magnify(project: &Project, origin: XY, scale: f64, w: u32, h: u32) -> Option<Vec<Pixel>> {
    let resolved = project.with_pixels_at(project.workspace.time);
    let project = resolved.as_ref().unwrap_or(project);
    let layers = project.screen_layers(project.workspace.time).ok()?;
    if !layers
        .iter()
        .any(|(l, _)| matches!(l.content, Content::Vector(_)))
        || project.layers_in(project.selected_stage()).any(|l| {
            !matches!(
                l.content,
                Content::Folder | Content::Raster | Content::Vector(_)
            ) || l.blend != Blend::Normal
                || l.mask.is_some()
                || l.clip
        })
    {
        return None;
    }
    let mut out = vec![if project.white { [255; 4] } else { [0; 4] }; w as usize * h as usize];
    for (layer, alpha) in layers {
        let opacity = alpha as f64 / 255.;
        if let Content::Vector(lines) = &layer.content {
            let mut scaled =
                at_frame(lines, frame_number(project, project.workspace.time)).into_owned();
            for line in &mut scaled {
                for p in &mut line.points {
                    p.xy = sub(mul(p.xy, scale), origin);
                    p.width *= scale;
                    for handle in &mut p.handles {
                        *handle = mul(*handle, scale)
                    }
                }
            }
            for (dst, src) in out.iter_mut().zip(raster(&scaled, w, h)) {
                over(dst, src, opacity)
            }
        } else {
            for (y, row) in out.chunks_mut(w as usize).enumerate() {
                let sy = ((origin[1] + y as f64 + 0.5) / scale) as u32;
                for (x, dst) in row.iter_mut().enumerate() {
                    let sx = ((origin[0] + x as f64 + 0.5) / scale) as u32;
                    over(dst, layer.screen_pixel(project.size(), sx, sy), opacity)
                }
            }
        }
    }
    Some(out)
}

impl crate::Editor {
    /// 絵の画素を回転させずに、作品の縦横だけを入れ替える。
    pub fn swap_canvas_axes(&mut self) -> Result<(), &'static str> {
        let mut next = self.project().clone();
        let (w, h) = next.size();
        if w == h {
            return Ok(());
        }
        next.set_stage_size(next.selected_stage(), (h, w))?;
        next.validate()?;
        next.touch(None);
        self.commit(next);
        Ok(())
    }
}

#[test]
fn drawing_swap_canvas_undo() {
    let mut e = crate::Editor::new(crate::Project::new("縦の題".into(), 480, 320).unwrap());
    e.swap_canvas_axes().unwrap();
    assert_eq!(e.project().size(), (320, 480));
    e.undo();
    assert_eq!(e.project().size(), (480, 320));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn segment(id: u64, a: XY, b: XY) -> Line {
        Line {
            id,
            style: Style::default(),
            points: vec![point(a, 2.), point(b, 2.)],
            closed: false,
            fill: None,
            ink: Ink {
                version: 1,
                tip: "round".into(),
                image: None,
                color: [10, 20, 30, 255],
                spacing: 1.,
                pressure: vec![],
                scatter: 0.,
                mix: 0.,
                seed: 0,
            },
        }
    }
    #[test]
    fn a_value_alone_turns_a_drawing_about_its_middle() {
        let mut e = Editor::new(Project::new("箱".into(), 400, 300).unwrap());
        let line = segment(1, [40., 60.], [100., 80.]);
        let l = Layer::screen(50, crate::FIRST, "箱".into(), Content::Vector(vec![line]));
        let id = l.uid();
        e.manual(vec![Op::Layer(Box::new(l), 1)]).unwrap();
        let at = |e: &Editor, xy| {
            let p = e.project();
            pose(p, p.layer(id).unwrap(), None).screen(xy)
        };
        let set = |k: &str, n| Op::Set(id.at(k), Value::Number(n));
        e.manual(vec![set("position.x", 30.)]).unwrap();
        e.manual(vec![set("rotation", 180.)]).unwrap();
        let [x, y] = at(&e, [40., 60.]);
        assert!((x - 130.).abs() < 1e-6 && (y - 80.).abs() < 1e-6);
        e.manual(vec![set("scale.x", 2.)]).unwrap();
        let [x, y] = at(&e, [70., 70.]);
        assert!((x - 100.).abs() < 1e-6 && (y - 70.).abs() < 1e-6);
    }
    #[test]
    fn editable_corners_and_partial_erase() {
        let mut shape = segment(1, [0.; 2], [40.; 2]);
        for kind in ["楕円", "長方形"] {
            shape.points = outline(kind, [0.; 2], [40.; 2], 2., 0.);
            assert_eq!(shape.points.len(), 4);
        }
        shape.closed = true;
        shape.fill = Some([255, 0, 0, 255]);
        let mut lines = vec![shape];
        erase(&mut lines, [20., 0.], 3., Erase::Touch);
        assert_eq!(pixel(&lines, [20., 20.]), [255, 0, 0, 255]);
        assert_eq!(pixel(&lines, [20., -0.5])[3], 0);
        assert_eq!(pixel(&lines, [20., 40.])[3], 255);
        assert_ne!(
            outline("曲線", [0.; 2], [0., 40.], 2., 0.)[0].handles[1],
            [0.; 2]
        );
    }
    #[test]
    fn intersections() {
        let lines = vec![
            segment(1, [0., 10.], [40., 10.]),
            segment(2, [20., 0.], [20., 20.]),
        ];
        for (mode, count) in [(Erase::Whole, 1), (Erase::Crossing, 2), (Erase::Touch, 3)] {
            let mut copy = lines.clone();
            erase(&mut copy, [8., 10.], 2., mode);
            assert_eq!(copy.len(), count);
            assert_eq!(copy.last(), lines.last());
            assert_eq!(pixel(&copy, [8., 10.])[3], 0);
            if mode == Erase::Crossing {
                assert_eq!(copy[0].points[0].xy, [20., 10.]);
            }
        }
    }
    #[test]
    fn dots_and_single_frame() {
        let mut e = Editor::new(Project::new("灯り".into(), 1920, 1080).unwrap());
        let id = e.project().layers()[0].uid();
        e.manual(vec![
            Op::Set(id.at("resolution"), Value::Vec2([320., 180.])),
            Op::Set(id.at("start"), Value::Time(Time::fraction(1, 30).unwrap())),
            Op::Set(id.at("end"), Value::Time(Time::fraction(2, 30).unwrap())),
        ])
        .unwrap();
        assert!(e.begin_grid([7., 7.]).is_err());
        e.workspace().time = 1. / 30.;
        e.workspace().brush.color = [240, 100, 10];
        e.workspace().brush.opacity = 255;
        e.begin_grid([7., 7.]).unwrap();
        e.finish(false);
        let p = e.project();
        let l = &p.layers()[0];
        assert_eq!(l.pixel(1, 1), [240, 100, 10, 255]);
        assert_eq!(l.pixel(7, 7), [0; 4]);
        for x in 6..12 {
            assert_eq!(p.sample(x, 11), Some([240, 100, 10]));
        }
        assert_eq!(l.screen_pixel(p.size(), 12, 11), [0; 4]);
        for (t, n) in [(0., 0), (1. / 30., 1), (2. / 30., 0)] {
            assert_eq!(p.screen_layers(t).unwrap().len(), n);
        }
        e.manual(vec![Op::Set(id.at("filter"), Value::Text("linear".into()))])
            .unwrap();
        let p = e.project();
        let [r, g, b, a] = p.layers()[0].screen_pixel(p.size(), 12, 8);
        assert_eq!([r, g, b], [240, 100, 10]);
        assert!((1..255).contains(&a));
        e.undo();
        assert_eq!(
            e.project().layers()[0].screen_pixel((1920, 1080), 12, 8),
            [0; 4]
        );
    }

    #[test]
    fn window_and_grid() {
        let mut wall = segment(1, [0.; 2], [32.; 2]);
        wall.points = outline("長方形", [1.; 2], [31.; 2], 0., 3.);
        wall.closed = true;
        wall.fill = Some([200, 90, 80, 255]);
        let mut window = wall.clone();
        window.id = 2;
        window.style.cut = true;
        window.points = outline("楕円", [8.; 2], [24.; 2], 0., 0.);
        let mut union = window.clone();
        union.style.cut = false;
        union.style.unite = true;
        let merged = raster(&[wall.clone(), union], 32, 32);
        assert_eq!(merged[16 * 32 + 16], [200, 90, 80, 255]);
        let lines = vec![wall, window];
        let pixels = raster(&lines, 32, 32);
        assert_eq!(pixels[16 * 32 + 16][3], 0);
        assert_eq!(pixels[4 * 32 + 4][3], 255);
        assert!(pixels.iter().any(|p| p[3] > 0 && p[3] < 255));
        let mut e = Editor::new(Project::new("窓".into(), 32, 32).unwrap());
        e.workspace().brush.diameter = 1.;
        e.begin_grid([0., 0.]).unwrap();
        e.line([31., 31.]).unwrap();
        e.finish(false);
        for i in 0..32 {
            assert_ne!(e.project().layers()[0].pixel(i, i)[3], 0)
        }
        e.undo();
        assert_eq!(e.project().layers()[0].pixel(12, 12)[3], 0);
        let p = e.project();
        let id = p.next_id(Kind::Layer);
        e.manual(vec![Op::Layer(
            Box::new(Layer::screen(
                id.1,
                p.selected_stage(),
                "形".into(),
                Content::Vector(lines.clone()),
            )),
            1,
        )])
        .unwrap();
        let json = serde_json::to_vec(e.project()).unwrap();
        let mut p: Project = serde_json::from_slice(&json).unwrap();
        p.world = e.project().world.clone();
        assert_eq!(p.layer(id).unwrap().content, Content::Vector(lines));
        assert_eq!(p.sample(4, 4), Some([200, 90, 80]));
        let detail = magnify(&p, [0.; 2], 3., 96, 96).unwrap();
        assert_eq!(detail[12 * 96 + 12], [200, 90, 80, 255]);
    }
    #[test]
    fn thousand() {
        let mut lines: Vec<_> = (1..=1000)
            .map(|n| {
                let x = (n % 40) as f64 * 20.;
                let y = (n / 40) as f64 * 20.;
                segment(n, [x, y], [x + 15., y + 12.])
            })
            .collect();
        let mut canvas = Canvas::default();
        canvas.update(&lines, 800, 540);
        let start = std::time::Instant::now();
        for i in 0..10 {
            lines[i].points[0].xy[0] += 1.;
            std::hint::black_box(canvas.update(&lines, 800, 540));
        }
        println!("1000本 800×540 移動後の再描画 10回 {:?}", start.elapsed());
        assert_eq!(canvas.update(&lines, 800, 540), raster(&lines, 800, 540));
    }
}
