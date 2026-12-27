use super::*;
#[derive(Clone, Copy)]
pub struct Frame<'a> {
    /// 表示時刻（秒）、不等間隔可。
    pub seconds: f64,
    pub image: Image<'a>,
}
#[derive(Debug, PartialEq)]
pub struct Speed {
    /// 隣接コマの時刻（秒）と位置（原画 px）。物の位置は背景移動を除いた積算値。
    pub times: [f64; 2],
    pub path: [Point; 2],
    /// 物は残差の長さ、カメラは四隅の移動量の RMS を時間差で割る（px/s）。
    pub px_per_second: f64,
}
#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Camera {
    /// 原画中心の移動（px）、拡大率、時計回りの回転（rad）。
    pub shift: Point,
    pub scale: f32,
    pub angle: f32,
}
#[derive(Debug, PartialEq)]
pub struct Motion {
    /// 最初の移動、最速、移動後初の停止の区間開始時刻（秒）。
    pub start: Measure<f64>,
    pub peak: Measure<f64>,
    pub stop: Measure<f64>,
    /// 物とカメラの速度、背景の相似変換。欠測区間は issues に記録する。
    pub curve: Vec<Speed>,
    pub camera: Vec<Speed>,
    pub transforms: Vec<Camera>,
    /// 最短の反復時間（秒）、測れなかった区間の終了時刻（秒）と理由。
    pub period: Measure<f64>,
    pub issues: Vec<(f64, Reason)>,
}
fn norm([x, y]: Point) -> f32 {
    x.hypot(y)
}
fn add(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
fn mul(a: Point, s: f32) -> Point {
    [a[0] * s, a[1] * s]
}
#[derive(Clone, Copy)]
struct Flow {
    p: Point,
    q: Point,
}
#[derive(Clone, Copy)]
struct Fit {
    a: f32,
    b: f32,
    t: Point,
}
impl Fit {
    fn apply(self, [x, y]: Point) -> Point {
        add(self.t, [self.a * x - self.b * y, self.b * x + self.a * y])
    }
    fn error(self, f: Flow) -> f32 {
        norm(sub(f.q, self.apply(f.p)))
    }
}
// 最小二乗で相似変換を再推定。平行移動・回転・等方拡大だけを許す。
fn fit(points: &[Flow]) -> Option<Fit> {
    let n = points.len() as f32;
    let p = mul(points.iter().fold([0.; 2], |v, f| add(v, f.p)), 1. / n);
    let q = mul(points.iter().fold([0.; 2], |v, f| add(v, f.q)), 1. / n);
    let (mut a, mut b, mut d) = (0., 0., 0.);
    for f in points {
        let [x, y] = sub(f.p, p);
        let [u, v] = sub(f.q, q);
        a += x * u + y * v;
        b += x * v - y * u;
        d += x * x + y * y
    }
    if d < 1. {
        return None;
    }
    let mut m = Fit {
        a: a / d,
        b: b / d,
        t: [0.; 2],
    };
    m.t = sub(q, m.apply(p));
    Some(m)
}
fn robust(points: &[Flow]) -> Measure<Fit> {
    if points.len() < 3 {
        return Err(NoTexture);
    }
    let mut best = vec![];
    // 固定の疑似乱数列で二点 RANSAC。同じ絵からは同じ外れ値を除く。
    let mut seed = 7u32;
    let mut pick = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        points[seed as usize % points.len()]
    };
    for _ in 0..128 {
        if let Some(m) = fit(&[pick(), pick()]) {
            let inliers: Vec<_> = points
                .iter()
                .copied()
                .filter(|&f| m.error(f) < 0.85)
                .collect();
            if inliers.len() > best.len() {
                best = inliers
            }
        }
    }
    if best.len() < 3 || best.len() * 4 < points.len() {
        return Err(NoTexture);
    }
    fit(&best).ok_or(NoTexture)
}
struct TrackImage {
    w: usize,
    h: usize,
    v: Vec<f32>,
    inside: Vec<bool>,
    step: f32,
}
fn frame(img: Image, region: Region, cancel: &dyn Fn() -> bool) -> Measure<TrackImage> {
    let g = grid(img, Region::All, cancel)?;
    let mut inside = vec![false; g.p.len()];
    let mut v = vec![f32::NAN; g.p.len()];
    let mut count = 0;
    for (i, p) in g.p.iter().enumerate() {
        if i % 4096 == 0 {
            check(cancel)?
        }
        let x = i % g.w * g.step;
        let y = i / g.w * g.step;
        let mut selected = 0;
        let mut samples = 0;
        for j in y..(y + g.step).min(img.height) {
            for k in x..(x + g.step).min(img.width) {
                samples += 1;
                selected += usize::from(region.contains([k as f32 + 0.5, j as f32 + 0.5]))
            }
        }
        if selected > 0 && selected < samples {
            continue;
        }
        inside[i] = selected > 0;
        count += usize::from(inside[i]);
        if p.a > 0. {
            v[i] = p.color[0] + 0.35 * p.color[1] + 0.2 * p.color[2]
        }
    }
    if count == 0 {
        return Err(TooSmall);
    }
    if count * 10 >= g.p.len() * 9 {
        return Err(SelectionTooLarge);
    }
    Ok(TrackImage {
        w: g.w,
        h: g.h,
        v,
        inside,
        step: g.step as f32,
    })
}
// 区画ごとに角の強い点を採り、長い直線だけの曖昧な対応を抑える。
fn corners(a: &TrackImage, inside: bool) -> Vec<usize> {
    let w = a.w;
    let h = a.h;
    let cell = if inside {
        (w / 40).max(4)
    } else {
        (w / 16).max(6)
    };
    let mut points = vec![];
    for y in (3..h.saturating_sub(3)).step_by(cell) {
        for x in (3..w.saturating_sub(3)).step_by(cell) {
            let mut best = 0.0004;
            let mut pos = None;
            for j in y..(y + cell).min(h - 3) {
                for k in x..(x + cell).min(w - 3) {
                    let i = j * w + k;
                    if a.inside[i] != inside {
                        continue;
                    }
                    let (mut xx, mut yy, mut xy) = (0., 0., 0.);
                    for u in [i - w, i, i + w] {
                        for t in u - 1..=u + 1 {
                            let dx = a.v[t + 1] - a.v[t - 1];
                            let dy = a.v[t + w] - a.v[t - w];
                            xx += dx * dx;
                            yy += dy * dy;
                            xy += dx * dy
                        }
                    }
                    let score = (xx * yy - xy * xy) / (xx + yy + 1e-8);
                    if score > best {
                        best = score;
                        pos = Some(i)
                    }
                }
            }
            if let Some(i) = pos {
                points.push(i)
            }
        }
    }
    points
}
fn matching(a: &TrackImage, b: &TrackImage, i: usize) -> Option<Flow> {
    let w = a.w;
    let x = i % w;
    let y = i / w;
    let inside = a.inside[i];
    let radius = (w / 45).clamp(7, 22);
    let cost = |j: usize| {
        let mut s = 0.;
        for row in 0..5 {
            let offset = row * w;
            for col in 0..5 {
                let u = i + offset + col - 2 * w - 2;
                let v = j + offset + col - 2 * w - 2;
                if a.inside[u] != inside || b.inside[v] != inside {
                    return f32::INFINITY;
                }
                s += (a.v[u] - b.v[v]).powi(2);
            }
        }
        s
    };
    let mut best = 0.25;
    let mut target = None;
    for row in y.saturating_sub(radius).max(3)..=(y + radius).min(a.h - 4) {
        for col in x.saturating_sub(radius).max(3)..=(x + radius).min(w - 4) {
            let j = row * w + col;
            let d = cost(j);
            if d < best
                || (d == best && target.is_some_and(|t: usize| t.abs_diff(i) > j.abs_diff(i)))
            {
                best = d;
                target = Some(j)
            }
        }
    }
    let j = target?;
    // 放物線補間。完全一致は補間せず整数位置を保つ。
    let offset = |s| {
        let l = cost(j - s);
        let r = cost(j + s);
        if best < 1e-9 || !(l + r).is_finite() {
            0.
        } else {
            (0.5 * (l - r) / (l + r - 2. * best).max(1e-9)).clamp(-0.5, 0.5)
        }
    };
    Some(Flow {
        p: point(i, w),
        q: add(point(j, w), [offset(1), offset(w)]),
    })
}

fn median(mut v: Vec<f32>) -> f32 {
    v.sort_unstable_by(f32::total_cmp);
    v[v.len() / 2]
}
fn estimate(
    a: &TrackImage,
    b: &TrackImage,
    cancel: &dyn Fn() -> bool,
) -> Measure<(Fit, Point, Point)> {
    let track = |inside| -> Measure<Vec<Flow>> {
        let points = corners(a, inside);
        let mut flows = vec![];
        for &i in &points {
            check(cancel)?;
            if let Some(f) = matching(a, b, i) {
                flows.push(f)
            }
        }
        Ok(flows)
    };
    // 対応候補が偶然一致する白転・暗転も、背景の濃度分布の重なりで検出する。
    let mut hist = [0i64; 32];
    let mut count = 0;
    for (i, &v) in a.v.iter().enumerate() {
        if !a.inside[i] && v.is_finite() && b.v[i].is_finite() {
            hist[((v * 32.) as usize).min(31)] += 1;
            hist[((b.v[i] * 32.) as usize).min(31)] -= 1;
            count += 1
        }
    }
    if count > 0 && hist.iter().map(|v| v.abs()).sum::<i64>() * 10 > count * 15 {
        return Err(SceneCut);
    }
    let back = track(false)?;
    let model = robust(&back).map_err(|_| {
        let mut changed = 0;
        let mut n = 0;
        for (i, &p) in a.v.iter().enumerate() {
            if !a.inside[i] && p.is_finite() && b.v[i].is_finite() {
                n += 1;
                if (p - b.v[i]).abs() > 0.12 {
                    changed += 1
                }
            }
        }
        if changed * 3 > n { SceneCut } else { NoTexture }
    })?;
    let object = track(true)?;
    if object.is_empty() {
        return Err(NoTexture);
    }
    let mut residuals: Vec<_> = object.iter().map(|f| sub(f.q, model.apply(f.p))).collect();
    // 囲みの中に残る背景点を除き、同じ方向に動く最大の集団を追う。
    let mut best = vec![];
    for &v in residuals.iter().filter(|&&v| norm(v) > 0.45).take(128) {
        let cluster: Vec<_> = residuals
            .iter()
            .copied()
            .filter(|&u| norm(sub(u, v)) < 0.65)
            .collect();
        if cluster.len() > best.len() {
            best = cluster
        }
    }
    if best.len() >= 3 && best.len() * 12 >= residuals.len() {
        residuals = best
    }
    let delta = [0, 1].map(|k| median(residuals.iter().map(|d| d[k]).collect()));
    let center = [0, 1].map(|k| median(object.iter().map(|f| f.p[k]).collect()));
    Ok((model, mul(delta, a.step), mul(center, a.step)))
}
fn period(curve: &[Speed], cancel: &dyn Fn() -> bool) -> Measure<f64> {
    let vector = |s: &Speed| sub(s.path[1], s.path[0]);
    let energy = curve.iter().map(|s| norm(vector(s)).powi(2)).sum::<f32>();
    if energy == 0. {
        return Err(Stationary);
    }
    for lag in 2..=curve.len() / 2 {
        check(cancel)?;
        // 一方向の等速移動は周期ではない。一周でほぼ元へ戻ることも確認する。
        let cycle = &curve[..lag];
        let travel = cycle.iter().map(|s| norm(vector(s))).sum::<f32>();
        if travel == 0. || norm(sub(cycle[lag - 1].path[1], cycle[0].path[0])) > 0.1 * travel {
            continue;
        }
        let mut error = 0.;
        let mut power = 0.;
        let mut times = Vec::with_capacity(curve.len() - lag);
        for (a, b) in curve.iter().zip(&curve[lag..]) {
            let d = vector(a);
            let e = vector(b);
            error += norm(sub(d, e)).powi(2);
            power += norm(d).powi(2) + norm(e).powi(2);
            times.push(b.times[0] - a.times[0])
        }
        let t = times.iter().sum::<f64>() / times.len() as f64;
        if power > 0. && error < 0.035 * power && times.iter().all(|v| (v - t).abs() < 0.05 * t) {
            return Ok(t);
        }
    }
    Err(NoRepeat)
}
pub fn motion(frames: &[Frame], region: Region, cancel: &dyn Fn() -> bool) -> Measure<Motion> {
    check(cancel)?;
    region.validate()?;
    if frames.len() < 2 {
        return Err(TooFewFrames);
    }
    let first = frames[0].image;
    let mut prev = frame(first, region, cancel)?;
    let mut curve = vec![];
    let mut camera = vec![];
    let mut transforms = vec![];
    let mut issues = vec![];
    let mut pos = None;
    let mut start = Err(Stationary);
    let mut peak = Err(Stationary);
    let mut stop = Err(NoStop);
    let mut fastest = 0.;
    let center = [first.width as f32 / 2., first.height as f32 / 2.];
    // 長辺の 0.06% 未満は位置合わせの揺れ。小画像では 0.12 px を下限にする。
    let epsilon = (first.width.max(first.height) as f32 * 0.0006).max(0.12);
    for pair in frames.windows(2) {
        let times = [pair[0].seconds, pair[1].seconds];
        let dt = times[1] - times[0];
        if !dt.is_finite() || dt <= 0. {
            return Err(InvalidTime);
        }
        let img = pair[1].image;
        if img.width != first.width || img.height != first.height {
            return Err(InvalidImage);
        }
        let next = frame(img, region, cancel)?;
        let result = estimate(&prev, &next, cancel);
        let step = prev.step;
        prev = next;
        let (m, mut delta, p) = match result {
            Ok(v) => v,
            Err(Cancelled) => return Err(Cancelled),
            Err(e) => {
                issues.push((times[1], e));
                pos = None;
                continue;
            }
        };
        let shift = mul(
            sub(m.apply(mul(center, 1. / step)), mul(center, 1. / step)),
            step,
        );
        let scale = m.a.hypot(m.b);
        let angle = m.b.atan2(m.a);
        let amount = norm(shift).hypot(norm(center) * (m.a - 1.).hypot(m.b));
        transforms.push(Camera {
            shift,
            scale,
            angle,
        });
        camera.push(Speed {
            times,
            path: [center, add(center, shift)],
            px_per_second: if amount < epsilon {
                0.
            } else {
                amount as f64 / dt
            },
        });
        if norm(delta) < epsilon {
            delta = [0.; 2]
        }
        let speed = norm(delta) as f64 / dt;
        let from = pos.unwrap_or(p);
        let to = add(from, delta);
        if speed > 0. {
            if start.is_err() {
                start = Ok(times[0])
            }
            if speed > fastest {
                fastest = speed;
                peak = Ok(times[0])
            }
        } else if start.is_ok() && stop.is_err() && pos.is_some() {
            stop = Ok(times[0])
        }
        curve.push(Speed {
            times,
            path: [from, to],
            px_per_second: speed,
        });
        pos = Some(to);
    }
    if curve.is_empty() {
        let e = issues[0].1;
        if e != SceneCut && issues.iter().all(|i| i.1 == e) {
            return Err(e);
        }
        start = Err(e);
        peak = Err(e);
        stop = Err(e)
    }
    let period = if issues.is_empty() {
        period(&curve, cancel)
    } else {
        Err(issues[0].1)
    };
    if period == Err(Cancelled) {
        return Err(Cancelled);
    }
    Ok(Motion {
        start,
        peak,
        stop,
        curve,
        camera,
        transforms,
        issues,
        period,
    })
}
