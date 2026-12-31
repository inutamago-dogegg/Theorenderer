//! 飛沫を指定時刻から直接描く。作品に保存するのは設定だけ。
use super::*;
use drawing::XY;
pub const LIMIT: usize = 50_000;
pub type Triangle = [XY; 3];

#[derive(Clone, Copy)]
pub enum Preset {
    Sparks,
    Splash,
    Dust,
    Rain,
    Snow,
}

pub fn layer(p: &Project, stage: Id, at: XY, preset: Preset) -> Layer {
    let (name, numbers, rgb, line, shrink) = match preset {
        Preset::Sparks => (
            "火の粉",
            [-90., 70., 160., 80., 24., 1., 180., 0.5, 3., 35.],
            [1., 0.55, 0.12, 1.],
            true,
            false,
        ),
        Preset::Splash => (
            "水しぶき",
            [-90., 110., 260., 0., 140., 1.2, 520., 0.2, 5., 45.],
            [0.55, 0.85, 1., 1.],
            false,
            true,
        ),
        Preset::Dust => (
            "舞う塵",
            [-65., 85., 22., 25., 12., 6., 4., 0.18, 2., 55.],
            [1., 0.94, 0.76, 0.7],
            false,
            false,
        ),
        Preset::Rain => (
            "雨",
            [96., 2., 900., 420., 0., 1., 0., 0., 1.5, 20.],
            [0.75, 0.86, 1., 0.7],
            true,
            false,
        ),
        Preset::Snow => (
            "雪",
            [90., 50., 45., 16., 0., 14., 0., 0., 4., 45.],
            [1.; 4],
            false,
            false,
        ),
    };
    let (w, h) = p.stage_size(stage);
    let scale = (f64::from(w.min(h)) / 360.).max(1.);
    // 雨と雪は、画面の外の上から全体に降らせる。
    let origin = if matches!(preset, Preset::Rain | Preset::Snow) {
        let (w, y) = (f64::from(w), f64::from(h) * -0.05);
        vec![[w * -0.1, y], [w * 1.2, y]]
    } else {
        vec![at]
    };
    let mut l = Layer::screen(
        p.next_id(Kind::Layer).1,
        stage,
        name.into(),
        Content::Raster,
    );
    for (k, n) in [
        "angle",
        "spread",
        "speed",
        "rate",
        "burst",
        "life",
        "gravity",
        "drag",
        "size",
        "variation",
    ]
    .into_iter()
    .zip(numbers)
    {
        // 粒の大きさと飛ぶ距離を、作品の大きさに合わせる。
        let n = if matches!(k, "speed" | "gravity" | "size") {
            (n * scale).round()
        } else {
            n
        };
        l.values.insert(format!("spark_{k}"), Value::Number(n));
    }
    l.values
        .insert("spark_origin".into(), Value::Points(origin));
    if matches!(preset, Preset::Sparks) {
        l.blend = crate::Blend::Add;
    }
    l.values.insert("spark_line".into(), Value::Bool(line));
    l.values.insert("spark_shrink".into(), Value::Bool(shrink));
    l.values.insert("spark_color".into(), Value::Color(rgb));
    l
}

pub fn enabled(l: &Layer) -> bool {
    l.values.contains_key("spark_origin")
}

fn random(state: &mut u64) -> f64 {
    *state = state.wrapping_add(0x9e3779b97f4a7c15);
    let mut v = *state;
    v = (v ^ (v >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94d049bb133111eb);
    ((v ^ (v >> 31)) >> 32) as f64 / 4294967296.
}

fn mix(a: XY, b: XY, t: f64) -> XY {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}
fn cross(a: XY, b: XY, c: XY) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

// 単純多角形を耳切りで分割し、凹部からは粒を出さない。
fn polygon(points: &[XY]) -> Checked<Vec<Triangle>> {
    let mut v = points.to_vec();
    if v.first() == v.last() {
        v.pop();
    }
    let area: f64 = v.windows(2).map(|p| cross(v[0], p[0], p[1])).sum();
    if area < 0. {
        v.reverse();
    }
    let mut out = vec![];
    while v.len() >= 3 {
        let n = v.len();
        let mut found = false;
        for i in 0..n {
            let [a, b, c] = [v[(i + n - 1) % n], v[i], v[(i + 1) % n]];
            if cross(a, b, c) <= 0.
                || v.iter().copied().any(|p| {
                    p != a
                        && p != b
                        && p != c
                        && cross(a, b, p) >= 0.
                        && cross(b, c, p) >= 0.
                        && cross(c, a, p) >= 0.
                })
            {
                continue;
            }
            out.push([a, b, c]);
            v.remove(i);
            found = true;
            break;
        }
        if !found {
            return Err("粒が出る範囲を囲み直してください。");
        }
    }
    Ok(out)
}

struct Source {
    ends: [XY; 2],
    faces: Vec<(f64, Triangle)>,
    area: f64,
}
impl Source {
    fn new(l: &Layer, faces: Vec<Triangle>) -> Checked<Self> {
        let Some(Value::Points(points)) = l.values.get("spark_origin") else {
            return Err(INVALID);
        };
        if !(1..=128).contains(&points.len())
            || points
                .iter()
                .flatten()
                .any(|x| !x.is_finite() || x.abs() > 1e6)
            || faces.len() > 100_000
        {
            return Err(INVALID);
        }
        let surface = l.values.get("spark_surface").and_then(Value::id).is_some();
        let tris = if surface {
            faces
        } else if points.len() > 2 {
            polygon(points)?
        } else {
            vec![]
        };
        let mut area = 0.;
        let mut faces = vec![];
        for t in tris {
            if t.iter().flatten().any(|x| !x.is_finite() || x.abs() > 1e8) {
                continue;
            }
            let a = cross(t[0], t[1], t[2]).abs();
            if a > 0. {
                area += a;
                faces.push((area, t));
            }
        }
        if area == 0. && (surface || points.len() > 2) {
            return Err("粒が出る面が見つかりません。");
        }
        Ok(Self {
            ends: [points[0], points[points.len() - 1]],
            faces,
            area,
        })
    }
    fn sample(&self, s: &mut u64) -> XY {
        if self.faces.is_empty() {
            return mix(self.ends[0], self.ends[1], random(s));
        }
        let r = random(s) * self.area;
        let [a, b, c] = self.faces[self
            .faces
            .partition_point(|x| x.0 <= r)
            .min(self.faces.len() - 1)]
        .1;
        mix(a, mix(b, c, random(s)), random(s).sqrt())
    }
}

// OS の数学ライブラリによる丸めの違いを避ける。角度は最寄りの直角から測る。
fn direction(angle: f64) -> (f64, f64) {
    let q = (angle / std::f64::consts::FRAC_PI_2).round();
    let x = angle - q * std::f64::consts::FRAC_PI_2;
    let mut sin = x;
    let mut cos = 1.;
    let mut a = x;
    let mut b = 1.;
    for i in 1..=8 {
        let n = (2 * i) as f64;
        a *= -x * x / (n * (n + 1.));
        b *= -x * x / (n * (n - 1.));
        sin += a;
        cos += b;
    }
    match (q as i32).rem_euclid(4) {
        0 => (sin, cos),
        1 => (cos, -sin),
        2 => (-sin, -cos),
        _ => (-cos, sin),
    }
}

// 1-exp(-x)。小さい値での桁落ちを避け、倍角で元の区間に戻す。
fn decay(mut x: f64) -> f64 {
    if x >= 40. {
        return 1.;
    }
    let mut steps = 0;
    while x > 0.125 {
        x *= 0.5;
        steps += 1;
    }
    let mut term = x;
    let mut sum = x;
    for i in 2..=12 {
        term *= -x / i as f64;
        sum += term;
    }
    for _ in 0..steps {
        sum *= 2. - sum;
    }
    sum
}

struct Grain {
    at: XY,
    velocity: XY,
    size: f64,
    alpha: f64,
}
struct Settings {
    angle: f64,
    spread: f64,
    speed: f64,
    rate: f64,
    burst: usize,
    life: f64,
    gravity: f64,
    drag: f64,
    size: f64,
    variation: f64,
    shrink: bool,
}
impl Settings {
    fn read(l: &Layer, f: &Frame) -> Checked<Self> {
        let num = |key: &str| -> Checked<f64> {
            let a = l.uid().at(key);
            let field = fields::lookup(&a)?;
            let v = f
                .values
                .get(&a)
                .map(|r| &r.value)
                .or_else(|| l.values.get(key))
                .or(field.initial.as_ref())
                .ok_or(INVALID)?;
            field.check(v)?;
            v.number()
        };
        Ok(Self {
            angle: num("spark_angle")?,
            spread: num("spark_spread")?,
            speed: num("spark_speed")?,
            rate: num("spark_rate")?,
            burst: num("spark_burst")?.round() as usize,
            life: num("spark_life")?,
            gravity: num("spark_gravity")?,
            drag: num("spark_drag")?,
            size: num("spark_size")?,
            variation: num("spark_variation")? / 100.,
            shrink: l.values.get("spark_shrink") == Some(&Value::Bool(true)),
        })
    }
    fn visit(
        &self,
        t: f64,
        draft: bool,
        seed: u64,
        src: &Source,
        mut draw: impl FnMut(Grain) -> Checked<()>,
    ) -> Checked<()> {
        if t < 0. {
            return Ok(());
        }
        if !t.is_finite() || t > 1e10 {
            return Err(INVALID);
        }
        // 連続分の最初は 1/rate 秒。一斉分は時刻ゼロ。
        let end = (t * self.rate).floor() as u64;
        let first = ((t - self.life * (1. + self.variation)) * self.rate)
            .floor()
            .max(0.) as u64;
        let mut count = 0;
        let candidates = (end - first).saturating_add(self.burst as u64).min(200_000);
        let stride = if draft {
            candidates.div_ceil(4096).max(1) as usize
        } else {
            1
        };
        for i in (first + 1..=end)
            .rev()
            .chain((0..self.burst as u64).map(|i| i | (1 << 63)))
            .take(200_000)
            .step_by(stride)
        {
            let age = if i >> 63 == 1 {
                t
            } else {
                t - i as f64 / self.rate
            };
            let mut s = seed ^ i;
            let scale = |u: f64| 1. + (2. * u - 1.) * self.variation;
            let life = self.life * scale(random(&mut s));
            if age < 0. || age >= life {
                continue;
            }
            let speed = self.speed * scale(random(&mut s));
            let angle = (self.angle + self.spread * (random(&mut s) - 0.5)).to_radians();
            let (sin, cos) = direction(angle);
            let [x, y] = src.sample(&mut s);
            let k = self.drag;
            let (travel, fall) = if k * age < 0.00001 {
                (age * (1. - k * age / 2.), age * age * (0.5 - k * age / 6.))
            } else {
                let travel = decay(k * age) / k;
                (travel, (age - travel) / k)
            };
            let v = speed * (1. - k * travel);
            let left = 1. - age / life;
            draw(Grain {
                at: [
                    x + speed * cos * travel,
                    y + speed * sin * travel + self.gravity * fall,
                ],
                velocity: [cos * v, sin * v + self.gravity * travel],
                size: self.size * scale(random(&mut s)) * if self.shrink { left } else { 1. },
                alpha: if self.shrink { 1. } else { left },
            })?;
            count += 1;
            if count == LIMIT {
                break;
            }
        }
        Ok(())
    }
}

mod paint;
pub use paint::{at_quality, at_time};
#[cfg(test)]
mod tests;
