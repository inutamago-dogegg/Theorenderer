//! 資料と制作中の絵を同じ尺度で比べる。原画左上を原点、右下を正とする（px）。
//! 色は直線 RGB から Oklab に変換。透明部分に仮の地色を足さず、面積を α で重み付けする。
mod motion;
pub use motion::*;
mod maps;
mod palette;
mod texture;
pub use texture::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    InvalidImage,
    InvalidRegion,
    TooSmall,
    Transparent,
    NoBackground,
    OneColor,
    Achromatic,
    NoNeighbors,
    NoContour,
    NoContrast,
    Cancelled,
    InvalidTime,
    TooFewFrames,
    Stationary,
    NoStop,
    NoRepeat,
    SelectionTooLarge,
    NoTexture,
    SceneCut,
    NoFlatArea,
    InsufficientLevels,
}
pub type Measure<T> = Result<T, Reason>;
use Reason::*;

#[derive(Clone, Copy)]
pub enum Space {
    Linear,
    Srgb,
}
#[derive(Clone, Copy)]
pub enum Pixels<'a> {
    Rgb(&'a [[f32; 3]]),
    StraightRgba(&'a [[f32; 4]]),
}
/// 行優先、各成分 0〜1。α は常に線形、乗算前。
#[derive(Clone, Copy)]
pub struct Image<'a> {
    pub width: usize,
    pub height: usize,
    pub space: Space,
    pub pixels: Pixels<'a>,
}
pub type Point = [f32; 2];
#[derive(Clone, Copy)]
pub enum Region<'a> {
    All,
    Rect { min: Point, max: Point },
    Polygon(&'a [Point]),
}
impl Region<'_> {
    fn validate(self) -> Measure<()> {
        let valid = match self {
            Self::All => true,
            Self::Rect { min, max } => min
                .into_iter()
                .zip(max)
                .all(|(a, b)| a.is_finite() && b.is_finite() && a < b),
            Self::Polygon(p) => p.len() >= 3 && p.iter().flatten().all(|v| v.is_finite()),
        };
        if valid { Ok(()) } else { Err(InvalidRegion) }
    }
    // 画素中心で判定。自由線は末尾と先頭を結び、交差数の奇偶を使う。
    fn contains(self, [x, y]: Point) -> bool {
        match self {
            Self::All => true,
            Self::Rect { min, max } => x >= min[0] && x < max[0] && y >= min[1] && y < max[1],
            Self::Polygon(p) => {
                let mut inside = false;
                let mut a = p[p.len() - 1];
                for &b in p {
                    if (a[1] > y) != (b[1] > y)
                        && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0]
                    {
                        inside = !inside
                    }
                    a = b;
                }
                inside
            }
        }
    }
}
fn check(cancel: &dyn Fn() -> bool) -> Measure<()> {
    if cancel() { Err(Cancelled) } else { Ok(()) }
}
type Lab = [f32; 3];
fn lab([r, g, b]: Lab) -> Lab {
    let l = (0.41222146 * r + 0.53633255 * g + 0.051445995 * b).cbrt();
    let m = (0.2119035 * r + 0.6806995 * g + 0.10739696 * b).cbrt();
    let s = (0.08830246 * r + 0.28171885 * g + 0.6299787 * b).cbrt();
    [
        0.21045426 * l + 0.7936178 * m - 0.004072047 * s,
        1.9779985 * l - 2.4285922 * m + 0.4505937 * s,
        0.025904037 * l + 0.78277177 * m - 0.80867577 * s,
    ]
}
fn distance(a: Lab, b: Lab) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}
#[derive(Default, Clone, Copy)]
struct Pixel {
    rgb: Lab,
    color: Lab,
    y: f32,
    a: f32,
}
struct Grid {
    step: usize,
    original: [usize; 2],
    raw: Vec<f32>,
    w: usize,
    h: usize,
    p: Vec<Pixel>,
    bounds: [usize; 4],
    background: Measure<f32>,
}
fn point(i: usize, w: usize) -> Point {
    [(i % w) as f32 + 0.5, (i / w) as f32 + 0.5]
}

impl Grid {
    fn center(&self, i: usize) -> Point {
        let s = self.step;
        let x = i % self.w * s;
        let y = i / self.w * s;
        [
            (x + (x + s).min(self.original[0])) as f32 * 0.5,
            (y + (y + s).min(self.original[1])) as f32 * 0.5,
        ]
    }
}
fn grid(img: Image, region: Region, cancel: &dyn Fn() -> bool) -> Measure<Grid> {
    check(cancel)?;
    region.validate()?;
    let [width, height] = [img.width, img.height];
    let n = match img.pixels {
        Pixels::Rgb(v) => v.len(),
        Pixels::StraightRgba(v) => v.len(),
    };
    if n == 0 || width.checked_mul(height) != Some(n) {
        return Err(InvalidImage);
    }
    // 整数倍の面積平均なら、範囲の境界で外の色を補間せずに済む。
    let step = width.max(height).div_ceil(1024);
    let (w, h) = (width.div_ceil(step), height.div_ceil(step));
    let mut p = vec![Pixel::default(); w * h];
    let mut raw = vec![f32::NAN; n];
    let all = matches!(region, Region::All);
    let mut bounds = if all {
        [0, 0, width, height]
    } else {
        [width, height, 0, 0]
    };
    let (mut bg, mut weight) = (0., 0.);
    let mut visible = false;
    // PNG の 8 bit 値は同じ変換結果を再利用し、任意の浮動小数値には元の式を使う。
    fn linear(v: f32) -> f32 {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    static LUT: std::sync::LazyLock<[f32; 256]> =
        std::sync::LazyLock::new(|| std::array::from_fn(|i| linear(i as f32 / 255.)));
    let lut = &*LUT;
    for y in 0..height {
        check(cancel)?;
        for x in 0..width {
            let i = y * width + x;
            let inside = region.contains([x as f32 + 0.5, y as f32 + 0.5]);
            if inside && !all {
                bounds = [
                    bounds[0].min(x),
                    bounds[1].min(y),
                    bounds[2].max(x + 1),
                    bounds[3].max(y + 1),
                ]
            }
            let [r, g, b, a] = match img.pixels {
                Pixels::Rgb(v) => {
                    let [r, g, b] = v[i];
                    [r, g, b, 1.]
                }
                Pixels::StraightRgba(v) => v[i],
            };
            if a == 0. {
                continue;
            }
            if ![r, g, b, a].iter().all(|v| (0.0..=1.0).contains(v)) {
                return Err(InvalidImage);
            }
            let rgb = [r, g, b].map(|v| match img.space {
                Space::Linear => v,
                Space::Srgb => {
                    let k = (v * 255.) as usize;
                    if k as f32 == v * 255. {
                        lut[k]
                    } else {
                        linear(v)
                    }
                }
            });

            let lum = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
            if inside {
                visible = true;
                raw[i] = lum;
                let index = if step == 2 {
                    (y / 2) * w + x / 2
                } else if step == 1 {
                    i
                } else {
                    (y / step) * w + x / step
                };
                let out = &mut p[index];
                out.a += a;
                for (v, c) in out.rgb.iter_mut().zip(rgb) {
                    *v += c * a
                }
            } else {
                bg += lum as f64 * a as f64;
                weight += a as f64
            }
        }
    }
    if bounds[2] == 0 {
        return Err(TooSmall);
    }
    if !visible {
        return Err(Transparent);
    }
    for row in p.chunks_mut(w) {
        check(cancel)?;
        for v in row {
            if v.a > 0. {
                v.rgb = v.rgb.map(|c| c / v.a);
                v.color = lab(v.rgb);
                v.y = 0.2126 * v.rgb[0] + 0.7152 * v.rgb[1] + 0.0722 * v.rgb[2];
            }
        }
    }
    Ok(Grid {
        w,
        h,
        original: [width, height],
        step,
        p,
        raw,
        bounds,
        background: if weight > 0. {
            Ok((bg / weight) as f32)
        } else {
            Err(NoBackground)
        },
    })
}
#[derive(Debug, PartialEq)]
pub struct Swatch {
    /// Oklab 重心、線形 RGB 平均、α 面積（原画 px）、可視面積比。
    pub lab: Lab,
    pub rgb: Lab,
    pub area: f64,
    pub fraction: f32,
    /// Preview と同じ行優先の所属マスク。
    pub mask: Vec<bool>,
}
#[derive(Debug, PartialEq)]
pub struct Boundary {
    /// 主色番号、Oklab 色差、共有辺の総延長（原画 px）、各辺の中点（原画 px）。
    pub pair: [usize; 2],
    pub delta: f32,
    pub length: f32,
    pub points: Vec<Point>,
}
#[derive(Debug, PartialEq)]
pub struct Guide {
    /// 原画上の両端（px）。
    pub ends: [Point; 2],
}
#[derive(Debug, PartialEq)]
pub struct Spot {
    /// 連結した領域の重心（px）、α 面積（px）、外接矩形の左上と右下。
    pub center: Point,
    pub area: f64,
    pub bounds: [Point; 2],
    /// guides と同じ順の重心から直線への垂直距離（px）。
    pub distances: Vec<f32>,
}
#[derive(Debug, PartialEq)]
pub struct Preview {
    /// 縮小後の幅と高さ。範囲外は透明。
    pub step: usize,
    pub width: usize,
    pub height: usize,
    /// 線形輝度と α。三段階は L の分布で分けた黒・灰・白。
    pub gray: Vec<[f32; 2]>,
    pub three: Measure<Vec<[f32; 2]>>,
    /// 選択枠の中心で左右反転した線形 RGBA（乗算前）。
    pub mirror: Vec<[f32; 4]>,
}
#[derive(Debug, PartialEq)]
pub struct Analysis {
    pub palette: Vec<Swatch>,
    /// 色相角を 30 度ごとに集計。有彩色内の割合（C < 0.001 を除く）。
    pub hue: Measure<[f32; 12]>,
    /// Oklab の C を 0.04 刻みで集計した面積比。末尾は上限なし。
    pub chroma: [f32; 10],

    /// 周囲より鮮やかな小面積の色（主色と重複可）。
    pub accents: Measure<Vec<Swatch>>,
    /// 色差と境界長の積が大きい順。
    pub boundaries: Measure<Vec<Boundary>>,
    /// Oklab L と線形 Y の各 16 分割面積比、平均 Y、対象と背景の平均 Y の差。
    pub light: [f32; 16],
    pub linear: [f32; 16],
    pub mean: f32,
    pub contrast: Measure<f32>,
    /// L のクラス間分散を最大にする二つの境界。
    pub thresholds: Measure<[f32; 2]>,
    /// 平滑化した L の上下の領域（面積順、最大 5 件）。
    pub dark: Measure<Vec<Spot>>,
    pub bright: Measure<Vec<Spot>>,
    pub preview: Preview,
    pub guides: Vec<Guide>,
    pub spots: Measure<Vec<Spot>>,
    /// Preview と同じ行優先の局所対比（最大値を 1 とする）。
    pub saliency: Measure<Vec<f32>>,
    /// 低対比かつ低密度の面積比、左右の重みの差の比（右が正）。
    pub space: Measure<f32>,
    pub balance: Measure<f32>,
    pub texture: Texture,
    pub features: Features,
}
fn guides([x, y, r, b]: [usize; 4]) -> Vec<Guide> {
    let (x, y, r, b) = (x as f32, y as f32, r as f32, b as f32);
    let mut lines = vec![];
    for t in [1. / 3., 2. / 3., 0.5, 0.381966, 0.618034] {
        let u = x + (r - x) * t;
        let v = y + (b - y) * t;
        lines.extend([
            Guide {
                ends: [[u, y], [u, b]],
            },
            Guide {
                ends: [[x, v], [r, v]],
            },
        ]);
    }
    lines.extend([
        Guide {
            ends: [[x, y], [r, b]],
        },
        Guide {
            ends: [[r, y], [x, b]],
        },
    ]);
    lines
}

fn ratio<const N: usize>(bins: [f64; N], sum: f64) -> [f32; N] {
    bins.map(|v| (v / sum) as f32)
}
pub fn analyze(img: Image, region: Region, cancel: &dyn Fn() -> bool) -> Measure<Analysis> {
    let g = grid(img, region, cancel)?;
    let n = g.p.len();
    // 原寸の走査と縮小画の集計は独立。取消関数は呼び出し元のスレッドだけで評価する。
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    let stopped = AtomicBool::new(false);
    let poll = || stopped.load(Relaxed);
    let cancel = &|| {
        if cancel() {
            stopped.store(true, Relaxed)
        }
        poll()
    };
    std::thread::scope(|scope| {
        let texture_task = scope.spawn(|| texture::measure(&g, [Err(TooSmall); 3], &poll));
        let map_task = scope.spawn(|| maps::build(&g, g.p.iter().map(|p| p.a as f64).sum(), &poll));
        let palette_task =
            scope.spawn(|| palette::measure(&g, g.p.iter().map(|p| p.a as f64).sum(), &poll));
        let mut hue = [0.; 12];
        let mut chroma = [0.; 10];
        let mut light = [0.; 16];
        let mut linear = [0.; 16];
        let mut hist = [0.; 256];
        let mut total = 0.;
        let mut lum = 0.;
        let [x, y, r, b] = g.bounds;
        let mut gray = vec![[0.; 2]; n];
        let mut mirror = vec![[0.; 4]; n];
        let mut lo = 1f32;
        let mut hi = 0f32;
        for (i, p) in g.p.iter().enumerate() {
            if i % 4096 == 0 {
                check(cancel)?
            }
            if p.a == 0. {
                continue;
            }
            let a = p.a as f64;
            total += a;
            lum += p.y as f64 * a;
            let [l, u, v] = p.color;
            let c = u.hypot(v);
            lo = lo.min(l);
            hi = hi.max(l);
            if c >= 0.001 {
                hue[((v.atan2(u).to_degrees().rem_euclid(360.) / 30.) as usize) % 12] += a
            }
            chroma[((c * 25.) as usize).min(9)] += a;
            light[((l * 16.) as usize).min(15)] += a;
            linear[((p.y * 16.) as usize).min(15)] += a;
            hist[((l * 256.) as usize).min(255)] += a;
            let col = i % g.w;
            let row = i / g.w;
            let alpha = p.a
                / (g.step.min(img.width - col * g.step) * g.step.min(img.height - row * g.step))
                    as f32;
            gray[i] = [p.y, alpha];
            mirror[row * g.w + x / g.step + (r - 1) / g.step - col] =
                [p.rgb[0], p.rgb[1], p.rgb[2], alpha];
        }
        let thresholds = maps::thresholds(&hist);
        let three = thresholds.map(|[a, b]| {
            g.p.iter()
                .zip(&gray)
                .map(|(p, q)| {
                    [
                        if p.color[0] < a {
                            0.
                        } else if p.color[0] < b {
                            0.5
                        } else {
                            1.
                        },
                        q[1],
                    ]
                })
                .collect()
        });
        let preview = Preview {
            width: g.w,
            height: g.h,
            step: g.step,
            gray,
            three,
            mirror,
        };
        while !map_task.is_finished() {
            check(cancel)?;
            std::thread::sleep(std::time::Duration::from_millis(1))
        }
        let maps = map_task.join().unwrap()?;
        let accents = palette::accents(&g, &maps.accent, total, cancel);
        if accents == Err(Cancelled) {
            return Err(Cancelled);
        }
        let guides = guides(g.bounds);
        let areas = |mask| maps::regions(&g, &guides, mask, cancel);
        let [low, high] = thresholds.unwrap_or([lo + (hi - lo) * 0.33, lo + (hi - lo) * 0.67]);
        let dark = if hi - lo < 0.0001 {
            Err(NoContrast)
        } else {
            areas(
                maps.smooth
                    .iter()
                    .enumerate()
                    .map(|(i, &v)| g.p[i].a > 0. && v < low)
                    .collect(),
            )
        };
        let bright = if hi - lo < 0.0001 {
            Err(NoContrast)
        } else {
            areas(
                maps.smooth
                    .iter()
                    .enumerate()
                    .map(|(i, &v)| g.p[i].a > 0. && v > high)
                    .collect(),
            )
        };
        let saliency = if maps.sal.iter().any(|&s| s > 0.) {
            Ok(maps.sal)
        } else {
            Err(OneColor)
        };
        let spots = saliency
            .as_ref()
            .map_err(|e| *e)
            .and_then(|m| areas(m.iter().map(|&v| v >= 0.48).collect()));
        if [&dark, &bright, &spots].contains(&&Err(Cancelled)) {
            return Err(Cancelled);
        }
        let composition = spots
            .as_ref()
            .map(|v| {
                let s = &v[0];
                [
                    (s.center[0] - x as f32) / (r - x) as f32,
                    (s.center[1] - y as f32) / (b - y) as f32,
                    (s.area / total) as f32,
                ]
            })
            .map_err(|e| *e);
        let mean = (lum / total) as f32;
        let colored = hue.iter().sum();
        while !texture_task.is_finished() || !palette_task.is_finished() {
            check(cancel)?;
            std::thread::sleep(std::time::Duration::from_millis(1))
        }
        let mut texture = texture_task.join().unwrap()?;
        texture.bands = maps.bands;
        let palette = palette_task.join().unwrap()?;
        let mut color = [([0.; 3], 0.); 8];
        for (slot, s) in color.iter_mut().zip(&palette.main) {
            *slot = (s.lab, s.fraction)
        }
        let features = Features {
            color,
            light: mean,
            composition,
            texture: maps.bands,
        };
        check(cancel)?;
        Ok(Analysis {
            palette: palette.main,
            accents,
            boundaries: palette.edges,
            hue: if colored > 0. {
                Ok(ratio(hue, colored))
            } else {
                Err(Achromatic)
            },
            chroma: ratio(chroma, total),
            light: ratio(light, total),
            linear: ratio(linear, total),
            mean,
            contrast: g.background.map(|bg| mean - bg),
            thresholds,
            dark,
            bright,
            preview,
            guides,
            spots,
            saliency,
            space: maps.space,
            balance: maps.balance,
            texture,
            features,
        })
    })
}
#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Features {
    /// 主色の Oklab と面積比の組（未使用は重みなし）、平均 Y。
    pub color: [(Lab, f32); 8],
    pub light: f32,
    /// 最大領域の枠内相対座標 x、y と面積比。
    pub composition: Measure<[f32; 3]>,
    /// 細・中・粗の帯域順。単位は Analysis と同じ。
    pub texture: [Measure<f32>; 3],
}
#[derive(Debug, PartialEq)]
pub enum Relation {
    Near,
    Between,
    Opposite,
}
#[derive(Debug, PartialEq)]
pub struct Difference {
    /// 色は分布間の距離。他は右から左を引いた差。各項目の単位は Features と同じ。
    pub color: f32,
    pub light: f32,
    pub composition: Measure<[f32; 3]>,
    pub texture: [Measure<f32>; 3],
    /// 色（Oklab）、明るさ、構図、質感の順。欠測は理由を引き継ぐ。
    pub reasons: [Measure<Relation>; 4],
}
fn subtract(a: Lab, b: Lab) -> Lab {
    std::array::from_fn(|i| b[i] - a[i])
}
fn classify(d: f32, near: f32, far: f32) -> Relation {
    if d <= near {
        Relation::Near
    } else if d >= far {
        Relation::Opposite
    } else {
        Relation::Between
    }
}
/// 提案の検索境界（近い／反対）。色差 0.04／0.25、Y 差 0.08／0.5、構図の距離 0.1／0.5、質感の最大差 0.05／0.4。
pub fn compare(a: Features, b: Features) -> Difference {
    // エネルギー距離の二乗の半分。平均が同じでも異なる配色を区別し、色票順に依存しない。
    let expected = |x: Features, y: Features| {
        x.color
            .iter()
            .map(|&(p, w)| {
                y.color
                    .iter()
                    .map(|&(q, v)| w * v * distance(p, q))
                    .sum::<f32>()
            })
            .sum::<f32>()
    };
    let color = (expected(a, b) - 0.5 * (expected(a, a) + expected(b, b))).max(0.);
    let light = b.light - a.light;
    let composition = a
        .composition
        .and_then(|x| b.composition.map(|y| subtract(x, y)));
    let texture = std::array::from_fn(|i| a.texture[i].and_then(|x| b.texture[i].map(|y| y - x)));
    let max = texture
        .iter()
        .try_fold(0f32, |v, d| d.map(|x| v.max(x.abs())));
    Difference {
        color,
        light,
        composition,
        texture,
        reasons: [
            Ok(classify(color, 0.04, 0.25)),
            Ok(classify(light.abs(), 0.08, 0.5)),
            composition.map(|d| classify(distance(d, [0.; 3]), 0.1, 0.5)),
            max.map(|v| classify(v, 0.05, 0.4)),
        ],
    }
}
