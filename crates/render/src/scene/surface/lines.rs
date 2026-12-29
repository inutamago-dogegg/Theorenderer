//! 面の上の筆跡。位置は物体座標、線幅は作品の画素単位。
use super::*;
use glam::Vec2;
use theo_core::Op;

#[cfg(test)]
mod tests;
const KEY: &str = "faceLines";
const LIMIT: usize = 65_536;
const FACES: usize = 500_000;
type Face = [Vec3; 3];

/// 不透明な下地や既存の投影を上書きしないよう、新しい空の層を渡す。
pub fn begin(s: &Scene, f: &Frame, paint: Id, stage: Id, layer: Id, object: Id) -> Result<Item> {
    let view = capture(s, f, object).ok_or_else(bad)?;
    Ok(Item::new(paint, Some(stage))
        .with("object", Value::Ref(Some(object)))
        .with("layer", Value::Ref(Some(layer)))
        .with("part", Value::Text("surface".into()))
        .with("space", Value::Choice("projection".into()))
        .with("view", view)
        .with(KEY, Value::Points(vec![])))
}

fn bad() -> Error {
    Error::other("面に描いた線の位置や長さを確認してください。")
}
fn faces(s: &Scene, id: Id) -> Result<Vec<Face>> {
    let mut out = Vec::new();
    for (_, p) in s.parts.iter().filter(|(obj, _)| *obj == id) {
        for tri in p.mesh.as_chunks::<3>().0 {
            if out.len() >= FACES {
                return Err(bad());
            }
            out.push(tri.map(|v| p.local.transform_point3(Vec3::from_slice(&v))));
        }
    }
    Ok(out)
}
#[derive(Clone, Copy)]
struct Point {
    index: usize,
    uv: Vec2,
    lift: f32,
    original: Vec3,
}
impl Point {
    fn at(self, mesh: &[Face]) -> Option<Vec3> {
        let [a, b, c] = *mesh.get(self.index)?;
        let n = (b - a).cross(c - a).try_normalize()?;
        let p = a + (b - a) * self.uv.x + (c - a) * self.uv.y + n * self.lift;
        p.is_finite().then_some(p)
    }
}
struct Stroke {
    width: f32,
    color: Pixel,
    missing: bool,
    points: Vec<Point>,
}

// 最近点は三角形内の垂線の足か、三辺のどれかにある。
fn nearest(
    mesh: &[Face],
    p: Vec3,
    limit: f32,
    lift: f32,
    budget: &mut usize,
) -> Result<Option<Point>> {
    *budget = budget.checked_sub(mesh.len()).ok_or_else(bad)?;
    let mut best = None;
    let mut distance = limit * limit;
    for (index, &[a, b, c]) in mesh.iter().enumerate() {
        let u = b - a;
        let v = c - a;
        let n = u.cross(v);
        let d = n.length_squared();
        if !d.is_finite() || d <= 0. {
            continue;
        }
        let uv = Vec2::new((p - a).cross(v).dot(n), (u.cross(p - a)).dot(n)) / d;
        let mut check = |uv: Vec2| {
            let original = a + u * uv.x + v * uv.y;
            let r = p.distance_squared(original);
            if r <= distance {
                distance = r;
                best = Some(Point {
                    index,
                    uv,
                    lift,
                    original,
                });
            }
        };
        if uv.min_element() >= 0. && uv.element_sum() <= 1. {
            check(uv)
        } else {
            for (x, y, i, j) in [
                (a, b, Vec2::ZERO, Vec2::X),
                (b, c, Vec2::X, Vec2::Y),
                (c, a, Vec2::Y, Vec2::ZERO),
            ] {
                check(i.lerp(
                    j,
                    ((p - x).dot(y - x) / (y - x).length_squared()).clamp(0., 1.),
                ));
            }
        }
    }
    Ok(best)
}

fn encode(lines: &[Stroke]) -> Value {
    let mut rows = vec![];
    for line in lines {
        rows.push([line.points.len() as f64, f64::from(line.width)]);
        rows.push([
            f64::from(u32::from_le_bytes(line.color)),
            if line.missing { 1. } else { 0. },
        ]);
        for p in &line.points {
            rows.extend([
                [p.index as f64, p.lift as f64],
                [p.uv.x as f64, p.uv.y as f64],
                [p.original.x as f64, p.original.y as f64],
                [p.original.z as f64, 0.],
            ]);
        }
    }
    Value::Points(rows)
}
fn read(item: &Item) -> Result<Vec<Stroke>> {
    let Some(value) = item.values.get(KEY) else {
        return Ok(vec![]);
    };
    let Value::Points(rows) = value else {
        return Err(bad());
    };
    if rows.len() > 6 * LIMIT || rows.iter().flatten().any(|x| !(*x as f32).is_finite()) {
        return Err(bad());
    }
    let mut lines = vec![];
    let mut rest = rows.as_slice();
    let mut remaining = LIMIT;
    while !rest.is_empty() {
        let &[[count, width], [color, missing], ref tail @ ..] = rest else {
            return Err(bad());
        };
        if count.fract() != 0.
            || count < 1.
            || count > remaining as f64
            || !(1.0..=256.).contains(&width)
            || color.fract() != 0.
            || !(0.0..=u32::MAX as f64).contains(&color)
            || (missing != 0. && missing != 1.)
        {
            return Err(bad());
        }
        let count = count as usize;
        remaining -= count;
        let (data, next) = tail.split_at_checked(count * 4).ok_or_else(bad)?;
        rest = next;
        let mut points = Vec::with_capacity(count);
        for &[[index, lift], [u, v], [x, y], [z, _]] in data.as_chunks::<4>().0 {
            if index.fract() != 0.
                || !(0.0..FACES as f64).contains(&index)
                || lift.abs() > 1.
                || u < 0.
                || v < 0.
                || u + v > 1.000001
            {
                return Err(bad());
            }
            points.push(Point {
                index: index as usize,
                uv: Vec2::new(u as f32, v as f32),
                lift: lift as f32,
                original: Vec3::new(x as f32, y as f32, z as f32),
            });
        }
        lines.push(Stroke {
            width: width as f32,
            color: (color as u32).to_le_bytes(),
            missing: missing == 1.,
            points,
        });
    }
    Ok(lines)
}

fn hit(s: &Scene, id: Id, q: Vec2, lift: f32, mesh: &[Face]) -> Option<Point> {
    if q.min_element() < 0. || q.max_element() > 1. {
        return None;
    }
    let inv = s.view_projection().inverse();
    let ray = |z| inv.project_point3(Vec3::new(q.x * 2. - 1., 1. - q.y * 2., z));
    let origin = ray(0.);
    let direction = ray(1.) - origin;
    let mut index = 0;
    let mut best = 1.;
    let mut result = None;
    for (obj, part) in &s.parts {
        for tri in part.mesh.as_chunks::<3>().0 {
            let current = index;
            if *obj == id {
                index += 1
            }
            let [a, b, c] = tri.map(|v| part.world.transform_point3(Vec3::from_slice(&v)));
            let u = b - a;
            let v = c - a;
            let h = direction.cross(v);
            let det = u.dot(h);
            if det.abs() < 1e-12 {
                continue;
            }
            let d = origin - a;
            let uv = Vec2::new(d.dot(h), direction.dot(d.cross(u))) / det;
            let t = v.dot(d.cross(u)) / det;
            if uv.min_element() >= 0. && uv.element_sum() <= 1. && t >= 0. && t < best {
                best = t;
                result = None;
                if *obj == id {
                    let mut p = Point {
                        index: current,
                        uv,
                        lift: 0.,
                        original: Vec3::ZERO,
                    };
                    p.original = p.at(mesh)?;
                    p.lift = lift;
                    result = Some(p);
                }
            }
        }
    }
    result
}

/// 作品上の座標を描いた時刻の面に留める。新しい加筆用の空の層で使う。
pub struct Pen {
    pub width: f32,
    pub color: Pixel,
    pub lift: f32,
}
pub fn append(s: &Scene, item: &Item, size: (u32, u32), path: &[[f32; 2]], pen: Pen) -> Result<Op> {
    let id = item.link("object").ok_or_else(bad)?;
    if path.is_empty()
        || path.len() > LIMIT
        || !(1.0..=256.).contains(&pen.width)
        || !(-1.0..=1.).contains(&pen.lift)
        || !item.values.contains_key(KEY)
        || !item.values.contains_key("view")
        || size.0 == 0
        || size.1 == 0
    {
        return Err(bad());
    }
    let mut lines = read(item)?;
    let left = LIMIT - lines.iter().map(|l| l.points.len()).sum::<usize>();
    let mesh = faces(s, id)?;
    let mut points = Vec::new();
    let mut budget = 64_000_000usize;
    let cost = s.parts.iter().map(|(_, p)| p.mesh.len() / 3).sum::<usize>();
    let mut last = Vec2::from(path[0]);
    for &xy in path {
        let next = Vec2::from(xy);
        let steps = last.distance(next).ceil().max(1.) as usize;
        if !next.is_finite() || steps > left - points.len() {
            return Err(bad());
        }
        for k in 1..=steps {
            budget = budget.checked_sub(cost).ok_or_else(bad)?;
            let q = last.lerp(next, k as f32 / steps as f32);
            points.push(
                hit(
                    s,
                    id,
                    q / Vec2::new(size.0 as f32, size.1 as f32),
                    pen.lift,
                    &mesh,
                )
                .ok_or_else(|| Error::other("線が面を外れています。面の内側に描いてください。"))?,
            );
        }
        last = next;
    }
    lines.push(Stroke {
        width: pen.width,
        color: pen.color,
        missing: false,
        points,
    });
    Ok(Op::Set(item.id.at(KEY), encode(&lines)))
}

/// 差し替え前後を同じ時刻で評価し、モデルの変更と同じ編集に含める。
pub fn rebind(
    item: &Item,
    before: &Scene,
    after: &Scene,
    tolerance: f32,
) -> Result<(Op, Vec<usize>)> {
    let id = item.link("object").ok_or_else(bad)?;
    if !item.values.contains_key(KEY) || !(0.0..=1_000_000.).contains(&tolerance) {
        return Err(bad());
    }
    let old = faces(before, id)?;
    let new = faces(after, id)?;
    let mut lines = read(item)?;
    let mut budget = 64_000_000usize;
    let mut lost = vec![];
    for (i, line) in lines.iter_mut().enumerate() {
        let mut changed = vec![];
        if !line.missing {
            for p in &mut line.points {
                p.original = Point { lift: 0., ..*p }.at(&old).unwrap_or(p.original);
            }
        }
        for &p in &line.points {
            let Some(q) = nearest(&new, p.original, tolerance, p.lift, &mut budget)? else {
                break;
            };
            changed.push(q);
        }
        line.missing = changed.len() != line.points.len();
        if line.missing {
            lost.push(i + 1)
        } else {
            line.points = changed
        }
    }
    Ok((Op::Set(item.id.at(KEY), encode(&lines)), lost))
}
pub fn unresolved(item: &Item, s: &Scene) -> Result<Vec<usize>> {
    let mesh = faces(s, item.link("object").ok_or_else(bad)?)?;
    Ok(read(item)?
        .iter()
        .enumerate()
        .filter_map(|(i, l)| {
            (l.missing || l.points.iter().any(|p| p.at(&mesh).is_none())).then_some(i + 1)
        })
        .collect())
}

pub(super) fn draw(
    input: &crate::Input,
    item: &Item,
    id: Id,
    mut out: Vec<Pixel>,
) -> Result<Vec<Pixel>> {
    let lines = read(item)?;
    let size = input.project.size();
    let (w, h) = size;
    if out.len() > 16_777_216 || w == 0 || h == 0 {
        return Err(bad());
    }
    let s = scene(input.project, input.frame)?;
    let Some(m) = transform(&s, input.frame, id) else {
        return Ok(out);
    };
    let mesh = faces(&s, id)?;
    if s.parts.iter().map(|(_, p)| p.mesh.len() / 3).sum::<usize>() > 1_000_000 {
        return Err(bad());
    }
    let z = depth(&s, id, m, size, true);
    let mut coverage = vec![0u8; out.len()];
    let mut touched = vec![];
    let mut budget = 64_000_000usize;
    for line in lines {
        if line.missing || line.points.iter().any(|p| p.at(&mesh).is_none()) {
            continue;
        }
        let radius = line.width * 0.5;
        let pad = Vec2::splat(radius + 0.5);
        let mut previous = None;
        for point in line.points {
            let Some(p) = point.at(&mesh) else {
                previous = None;
                continue;
            };
            let clip = m * p.extend(1.);
            if clip.w <= 0. || !clip.is_finite() {
                previous = None;
                continue;
            }
            let b = screen(clip, w, h);
            // 斜面では線幅の端と中心の深さが違う。描いた三角形の深度勾配で補う。
            let [v0, v1, v2] = mesh[point.index].map(|v| screen(m * v.extend(1.), w, h));
            let u = v1 - v0;
            let v = v2 - v0;
            let area = u.truncate().perp_dot(v.truncate());
            let slope = if area.abs() > 1e-7 {
                Vec2::new(u.z * v.y - v.z * u.y, v.z * u.x - u.z * v.x) / area
            } else {
                Vec2::ZERO
            };
            if !b.is_finite() || !(0.0..=1.).contains(&b.z) {
                previous = None;
                continue;
            }
            let a = previous.replace(b).unwrap_or(b);
            let low = a.min(b).truncate() - pad;
            let high = a.max(b).truncate() + pad;
            let dir = (b - a).truncate();
            let denom = dir.length_squared().max(f32::EPSILON);
            let xs = (low.x as u32)..(high.x.ceil() as u32).min(w);
            let ys = (low.y as u32)..(high.y.ceil() as u32).min(h);
            budget = budget.checked_sub(xs.len() * ys.len()).ok_or_else(bad)?;
            for y in ys {
                for x in xs.clone() {
                    let i = (y * w + x) as usize;
                    if z[i].1.is_none() {
                        continue;
                    }
                    let delta = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a.truncate();
                    let t = (delta.dot(dir) / denom).clamp(0., 1.);
                    let amount = radius + 0.5 - (delta - dir * t).length();
                    if amount <= 0.
                        || a.z + (b.z - a.z) * t + slope.dot(delta - dir * t) > z[i].0 + 0.00001
                    {
                        continue;
                    }
                    let c = (amount.min(1.) * 255.).round() as u8;
                    if coverage[i] == 0 && c > 0 {
                        touched.push(i)
                    }
                    coverage[i] = coverage[i].max(c);
                }
            }
        }
        for i in touched.drain(..) {
            out[i] =
                theo_core::region::over(out[i], line.color, coverage[i], theo_core::Blend::Normal);
            coverage[i] = 0;
        }
    }
    Ok(out)
}
