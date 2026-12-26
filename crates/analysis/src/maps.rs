use super::*;
// 積分画像で大きな窓も一定時間。透明部分と囲みの外は分母にも足さない。
struct Integral {
    stride: usize,
    data: Vec<[f64; 5]>,
}
impl Integral {
    fn new(g: &Grid, cancel: &dyn Fn() -> bool) -> Measure<Self> {
        let stride = g.w + 1;
        let mut data = vec![[0.; 5]; stride * (g.h + 1)];
        for y in 0..g.h {
            check(cancel)?;
            let mut row = [0.; 5];
            for x in 0..g.w {
                let p = g.p[y * g.w + x];
                let [l, a, b] = p.color;
                let j = (y + 1) * stride + x + 1;
                for (k, c) in [l, a, b, a.hypot(b), 1.].into_iter().enumerate() {
                    row[k] += c as f64 * p.a as f64;
                    data[j][k] = data[j - stride][k] + row[k]
                }
            }
        }
        Ok(Self { stride, data })
    }
    #[inline(always)]
    fn mean(&self, g: &Grid, x: usize, y: usize, r: usize) -> [f32; 4] {
        let l = x.saturating_sub(r);
        let t = y.saturating_sub(r) * self.stride;
        let b = (y + r + 1).min(g.h) * self.stride;
        let h = (x + r + 1).min(g.w);
        let sum = |k: usize| {
            self.data[b + h][k] - self.data[t + h][k] - self.data[b + l][k] + self.data[t + l][k]
        };
        let inv = 1. / sum(4);
        std::array::from_fn(|k| (sum(k) * inv) as f32)
    }
}
pub(super) struct Maps {
    pub sal: Vec<f32>,
    pub smooth: Vec<f32>,
    pub bands: [Measure<f32>; 3],
    pub accent: Vec<usize>,
    pub balance: Measure<f32>,
    pub space: Measure<f32>,
}
pub(super) fn build(g: &Grid, total: f64, cancel: &dyn Fn() -> bool) -> Measure<Maps> {
    let table = Integral::new(g, cancel)?;
    let mut sal = vec![0.; g.p.len()];
    let mut smooth = sal.clone();
    let mut fine = sal.clone();
    let mut accent = vec![];
    let mut peak = 0f32;
    let mut sum = [0f64; 3];
    let [x, y, r, b] = g.bounds;
    let size = (r - x).min(b - y) / g.step;
    let dense = size >= 360 && g.p.iter().all(|p| p.a > 0.);
    let mut cache = vec![([0.; 4], [0.; 4]); g.w.div_ceil(2)];
    let radius = (size / 180).max(1);
    for (i, p) in g.p.iter().enumerate() {
        if i % 4096 == 0 {
            check(cancel)?
        }
        if p.a == 0. {
            continue;
        }
        let avg = |rad| table.mean(g, i % g.w, i / g.w, rad);
        let color = |[l, a, b, _]: [f32; 4]| [l, a, b];
        let local = avg(radius);
        smooth[i] = local[0];
        // 隣接する窓の差で細かさを帯に分ける。
        let mut prev = p.color;
        for (k, rad) in [1, 3, 9].into_iter().enumerate() {
            let c = color(if rad == radius { local } else { avg(rad) });
            let d = distance(c, prev);
            sum[k] += (d * d * p.a) as f64;
            fine[i] += d;
            prev = c
        }
        // 広い窓は隣の画素でもほぼ同じなので、全面が可視のときだけ 2×2 ごとに再利用する。
        let (mid, far) = if dense {
            let k = (i % g.w) / 2;
            if (i / g.w).is_multiple_of(2) && (i % g.w).is_multiple_of(2) {
                cache[k] = (avg(size / 12), avg(size / 4))
            }
            cache[k]
        } else {
            (avg((size / 12).max(4)), avg((size / 4).max(7)))
        };
        if p.color[1].hypot(p.color[2]) > mid[3] + 0.055 {
            accent.push(i)
        }
        let center = color(local);
        let contrast = |v| distance(center, color(v));
        // 細い線ばかりが残らないよう、大きな中心領域とその周囲の差も加える。

        let near = avg((size / 40).max(3));
        sal[i] = if size < 120 {
            contrast(near) + contrast(mid) + contrast(far)
        } else {
            0.45 * contrast(near)
                + 0.6 * contrast(mid)
                + contrast(far)
                + 1.65 * distance(color(near), color(far))
        };
        peak = peak.max(sal[i]);
    }
    let mut empty = 0.;
    let mut mass = 0.;
    let mut bias = 0.;
    for (i, v) in sal.iter_mut().enumerate() {
        let a = g.p[i].a as f64;
        if a == 0. {
            continue;
        }
        *v /= peak.max(0.0001);
        if *v < 0.2 && fine[i] < 0.045 {
            empty += a
        }
        let weight = a * (*v as f64 + fine[i] as f64);
        mass += weight;
        bias += if g.center(i)[0] < (x + r) as f32 * 0.5 {
            -weight
        } else {
            weight
        }
    }
    if peak < 0.0001 {
        sal.fill(0.)
    }
    Ok(Maps {
        sal,
        smooth,
        accent,
        bands: sum.map(|s| {
            if size < 2 {
                Err(TooSmall)
            } else {
                Ok((s / total).sqrt() as f32)
            }
        }),
        space: Ok((empty / total) as f32),
        balance: if mass > 1e-6 {
            Ok((bias / mass) as f32)
        } else {
            Err(OneColor)
        },
    })
}
pub(super) fn regions(
    g: &Grid,
    lines: &[Guide],
    mut mask: Vec<bool>,
    cancel: &dyn Fn() -> bool,
) -> Measure<Vec<Spot>> {
    let mut result = vec![];
    let mut stack = vec![];
    let w = g.w;
    let minimum = (g.p.iter().filter(|p| p.a > 0.).count() / 2500).max(2);
    for start in 0..mask.len() {
        if start % 4096 == 0 {
            check(cancel)?
        }
        if !mask[start] {
            continue;
        }
        mask[start] = false;
        stack.push(start);
        let (mut sx, mut sy, mut area) = (0., 0., 0.);
        let mut lo = [f32::MAX; 2];
        let mut hi = [0f32; 2];
        let mut count = 0;
        while let Some(i) = stack.pop() {
            count += 1;
            if count % 4096 == 0 {
                check(cancel)?
            }
            let q = g.center(i);
            let a = g.p[i].a as f64;
            sx += q[0] as f64 * a;
            sy += q[1] as f64 * a;
            area += a;
            for j in 0..2 {
                let low = [i % w, i / w][j] * g.step;
                lo[j] = lo[j].min(low as f32);
                hi[j] = hi[j].max((low + g.step).min(g.original[j]) as f32)
            }
            let x = i % w;
            for j in [
                i.saturating_sub(w),
                i + w,
                if x > 0 { i - 1 } else { i },
                if x + 1 < w { i + 1 } else { i },
            ] {
                if j < mask.len() && mask[j] {
                    mask[j] = false;
                    stack.push(j)
                }
            }
        }
        if count < minimum {
            continue;
        }
        let center = [(sx / area) as f32, (sy / area) as f32];
        let distances = lines
            .iter()
            .map(|l| {
                let [[x, y], [r, b]] = l.ends;
                ((center[0] - x) * (b - y) - (center[1] - y) * (r - x)).abs() / (b - y).hypot(r - x)
            })
            .collect();
        result.push(Spot {
            center,
            area,
            bounds: [lo, hi],
            distances,
        })
    }
    result.sort_by(|a, b| b.area.total_cmp(&a.area));
    result.truncate(5);
    if result.is_empty() {
        Err(NoContrast)
    } else {
        Ok(result)
    }
}
// 多値大津法。暗い場面でも三つの階調を使えるようにする。
pub(super) fn thresholds(hist: &[f64; 256]) -> Measure<[f32; 2]> {
    let mut n = [0.; 257];
    let mut s = [0.; 257];
    for (i, v) in hist.iter().enumerate() {
        n[i + 1] = n[i] + v;
        s[i + 1] = s[i] + v * i as f64
    }
    let score = |a: usize, b: usize| (s[b] - s[a]).powi(2) / (n[b] - n[a]);
    let mut best = -1.;
    let mut cuts = Err(InsufficientLevels);
    for a in 1..255 {
        if hist[a - 1] == 0. {
            continue;
        }
        for b in a + 1..256 {
            if hist[b - 1] == 0. || n[b] == n[256] {
                continue;
            }
            let v = score(0, a) + score(a, b) + score(b, 256);
            if v > best {
                best = v;
                let mid = |j: usize| {
                    let next = (j..256).find(|&i| hist[i] > 0.).unwrap();
                    (j + next) as f32 / 512.
                };
                cuts = Ok([mid(a), mid(b)])
            }
        }
    }
    cuts
}
