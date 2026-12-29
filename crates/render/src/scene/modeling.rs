use super::*;
use std::collections::BTreeMap;
use theo_core::placement::{generator, number, value};

fn pos(v: Vertex) -> Vec3 {
    Vec3::from_slice(&v)
}
fn normal(t: [Vertex; 3]) -> Vec3 {
    let [a, b, c] = t.map(pos);
    let n = (b - a).cross(c - a).normalize_or_zero();
    if n.dot(Vec3::from_slice(&t[0][3..])) < 0. {
        -n
    } else {
        n
    }
}
fn face_key(key: &str) -> Option<(usize, usize, Option<usize>)> {
    let mut fields = key.split(':');
    let piece = fields.next()?.parse().ok()?;
    let index = fields.next()?.parse().ok()?;
    let count = match fields.next() {
        Some(v) => Some(v.parse().ok()?),
        None => None,
    };
    fields.next().is_none().then_some((piece, index, count))
}

pub(super) fn valid_selection(f: &Frame, node: Id, parts: &[Part]) -> bool {
    let Some(Value::Text(keys)) = value(f, node, "pickedFaces") else {
        return true;
    };
    keys.split_whitespace().all(|k| {
        face_key(k).is_some_and(|(piece, index, count)| {
            parts.get(piece).is_some_and(|p| {
                let len = p.mesh.len() / 3;
                index < len && count.is_none_or(|n| n == len)
            })
        })
    })
}

type PointKey = [u32; 3];
fn point_key(v: Vertex) -> PointKey {
    pos(v)
        .to_array()
        .map(|x| if x == 0. { 0 } else { x.to_bits() })
}
fn edge(a: Vertex, b: Vertex) -> (PointKey, PointKey) {
    let (a, b) = (point_key(a), point_key(b));
    if a < b { (a, b) } else { (b, a) }
}

// 起点の向きと比べ続け、緩やかな曲面を回り込まない。
fn planar(tris: &[[Vertex; 3]], seed: usize) -> Vec<usize> {
    let n = normal(tris[seed]);
    if n == Vec3::ZERO {
        return vec![];
    }
    let mut edges = HashMap::new();
    for (i, &t) in tris.iter().enumerate() {
        if (normal(t) - n).length_squared() > 1e-10 {
            continue;
        }
        for j in 0..3 {
            edges
                .entry(edge(t[j], t[(j + 1) % 3]))
                .or_insert_with(Vec::new)
                .push(i);
        }
    }
    let mut seen = vec![false; tris.len()];
    let mut pending = vec![seed];
    let mut group = vec![];
    while let Some(i) = pending.pop() {
        if std::mem::replace(&mut seen[i], true) {
            continue;
        }
        group.push(i);
        let t = tris[i];
        for j in 0..3 {
            if let Some(adj) = edges.remove(&edge(t[j], t[(j + 1) % 3])) {
                pending.extend(adj)
            }
        }
    }
    group.sort_unstable();
    group
}

fn selected(f: &Frame, node: Id, piece: usize) -> Vec<usize> {
    let Some(Value::Text(keys)) = value(f, node, "pickedFaces") else {
        return vec![];
    };
    keys.split_whitespace()
        .filter_map(|k| {
            let (p, i, _) = face_key(k)?;
            (p == piece).then_some(i)
        })
        .collect()
}
impl Scene {
    pub fn missing_face(&self, node: Id) -> Option<String> {
        self.missing_faces.get(&node).cloned()
    }
    pub fn pick_face(&self, id: Id, x: f32, y: f32) -> Option<(String, Vec<[Vec3; 3]>)> {
        let (obj, _, (piece, index)) = self.hit(x, y, &[], true)?;
        if obj != id {
            return None;
        }
        let part = &self
            .parts
            .iter()
            .find(|(i, p)| *i == id && p.piece == piece)?
            .1;
        let count = part.source_faces;
        if index >= count {
            return None;
        }
        let tris = part.mesh.as_chunks::<3>().0.get(..count)?;
        let group = planar(tris, index);
        if group.is_empty() {
            return None;
        }
        let keys = group
            .iter()
            .map(|i| format!("{piece}:{i}:{count}"))
            .collect::<Vec<_>>()
            .join(" ");
        let mut preview = vec![];
        for (_, p) in self
            .parts
            .iter()
            .filter(|(i, p)| *i == id && p.piece == piece)
        {
            for &i in &group {
                preview.push(tris[i].map(|v| p.world.transform_point3(pos(v))));
            }
        }
        Some((keys, preview))
    }
    pub fn copy_centers(&self, id: Id) -> BTreeMap<i64, Vec3> {
        self.parts
            .iter()
            .filter(|(i, _)| *i == id)
            .map(|(_, p)| (p.slot, p.world.w_axis.truncate()))
            .collect()
    }
    pub fn face_triangles(&self, f: &Frame, id: Id, node: Id) -> Vec<[Vec3; 3]> {
        let mut out = vec![];
        if self.missing_faces.contains_key(&node) {
            return out;
        }
        for (_, p) in self.parts.iter().filter(|(obj, _)| *obj == id) {
            for i in selected(f, node, p.piece) {
                if let Some(t) = p.mesh.as_chunks::<3>().0.get(i) {
                    out.push(t.map(|v| p.world.transform_point3(pos(v))))
                }
            }
        }
        out
    }
}
pub(super) fn extrude(f: &Frame, node: Id, p: &mut Part) {
    let length = number(f, node, "faceDepth") as f32;
    if length == 0. {
        return;
    }
    let triangles = p.mesh.as_chunks::<3>().0;
    let indices = selected(f, node, p.piece);
    let direction = indices
        .iter()
        .filter_map(|&i| triangles.get(i))
        .map(|&t| normal(t))
        .sum::<Vec3>()
        .normalize_or_zero();
    if direction == Vec3::ZERO {
        return;
    }
    let delta = direction * length;
    let mut mesh = (*p.mesh).clone();
    let mut edges = BTreeMap::new();
    let moved = |mut v: Vertex| {
        let point = pos(v) + delta;
        v[..3].copy_from_slice(&point.to_array());
        v
    };
    for i in indices {
        let Some(&t) = triangles.get(i) else { continue };
        mesh[3 * i..3 * i + 3].copy_from_slice(&t.map(moved));
        for j in 0..3 {
            let (a, b) = (t[j], t[(j + 1) % 3]);
            let key = edge(a, b);
            if edges.remove(&key).is_none() {
                edges.insert(key, (a, b));
            }
        }
    }
    for (a, b) in edges.into_values() {
        let n = (pos(b) - pos(a)).cross(delta).normalize_or_zero();
        if n == Vec3::ZERO {
            continue;
        }
        for (mut v, uv) in [
            (a, [0., 0.]),
            (b, [1., 0.]),
            (moved(b), [1., 1.]),
            (a, [0., 0.]),
            (moved(b), [1., 1.]),
            (moved(a), [0., 1.]),
        ] {
            v[3..6].copy_from_slice(&n.to_array());
            v[6..].copy_from_slice(&uv);
            mesh.push(v);
        }
    }
    p.bounds = extent(&mesh);
    p.mesh = Arc::new(mesh);
}

// 平面で両方の面を分ける。境界が一致した場合は片方だけを残す。
type Polygon = Vec<Vertex>;
mod stitch;
const MAX_POLYGONS: usize = 500_000;
fn polygons(parts: &[&Part], space: Mat4) -> Vec<Polygon> {
    let mut out = vec![];
    for p in parts {
        let m = space * p.world;
        let normals = m.inverse().transpose();
        for (i, &t) in p.mesh.as_chunks::<3>().0.iter().enumerate() {
            if i % 1024 == 0 && preview::cancelled() {
                return vec![];
            }
            let mut tri = t.map(|v| {
                shape::vertex(
                    m.transform_point3(pos(v)),
                    normals
                        .transform_vector3(Vec3::from_slice(&v[3..]))
                        .normalize_or_zero(),
                    [v[6], v[7]],
                )
            });
            let [a, b, c] = tri.map(pos);
            let cross = (b - a).cross(c - a);
            if cross.length_squared() == 0. {
                continue;
            }
            if cross.dot(normal(tri)) < 0. {
                tri.swap(1, 2)
            }
            out.push(tri.to_vec());
        }
    }
    out
}
// 両側から別々に求める交線を、辺をつなぐ前に単精度へ丸めない。
type Corner = [f64; 8];
type Facet = Vec<Corner>;
fn precise(v: Corner) -> glam::DVec3 {
    glam::DVec3::from_slice(&v)
}
#[cfg(test)]
thread_local! {
    static SPLITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
fn split(
    poly: Facet,
    origin: glam::DVec3,
    n: glam::DVec3,
    coplanar: Option<(bool, bool)>,
    bins: &mut [Vec<Facet>; 2],
) {
    #[cfg(test)]
    SPLITS.with(|count| count.set(count.get() + 1));
    let distance = |v| {
        let offset = precise(v) - origin;
        let d = n.dot(offset);
        // 平行な薄板の厚みを、斜面の内積の丸め誤差と区別する。
        let error = 4. * f64::EPSILON * n.abs().dot(offset.abs());
        if d.abs() <= error { 0. } else { d }
    };
    let front = poly.iter().any(|&v| distance(v) > 0.);
    let back = poly.iter().any(|&v| distance(v) < 0.);
    if !front || !back {
        let side = if front || back {
            front
        } else {
            let Some((same, opposite)) = coplanar else {
                return;
            };
            let o = precise(poly[0]);
            let dir = poly[1..]
                .windows(2)
                .map(|w| (precise(w[0]) - o).cross(precise(w[1]) - o))
                .find(|d| *d != glam::DVec3::ZERO)
                .unwrap_or_default();
            if dir.dot(n) > 0. { same } else { opposite }
        };
        bins[usize::from(side)].push(poly);
        return;
    }
    let mut halves = [vec![], vec![]];
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let (x, y) = (distance(a), distance(b));
        if x <= 0. {
            halves[0].push(a)
        }
        if x >= 0. {
            halves[1].push(a)
        }
        if (x < 0. && y > 0.) || (x > 0. && y < 0.) {
            // 隣の面が逆向きに辺をたどっても同じ交点を作る。
            let mut v: Corner = std::array::from_fn(|j| {
                if a[j] == b[j] {
                    a[j]
                } else {
                    (x * b[j] - y * a[j]) / (x - y)
                }
            });
            for axis in 0..3 {
                if n[axis].abs() == 1. && n[(axis + 1) % 3] == 0. && n[(axis + 2) % 3] == 0. {
                    v[axis] = origin[axis];
                }
            }
            for h in &mut halves {
                h.push(v)
            }
        }
    }
    for (bin, h) in bins.iter_mut().zip(halves) {
        if h.len() >= 3 {
            bin.push(h)
        }
    }
}
fn clip(
    subject: Vec<Facet>,
    solid: Vec<Facet>,
    bounds: (Vec3, Vec3),
    outside: bool,
    coplanar: (bool, bool),
) -> Option<Vec<Facet>> {
    // 相手の範囲に届かない面は、延長した平面で切らず元の三角形を保つ。
    let (lo, hi) = (bounds.0.as_dvec3(), bounds.1.as_dvec3());
    let mut result = vec![];
    let mut near = Vec::with_capacity(subject.len());
    for (i, p) in subject.into_iter().enumerate() {
        if i % 1024 == 0 && preview::cancelled() {
            return None;
        }
        if (0..3).any(|k| p.iter().all(|v| v[k] < lo[k]) || p.iter().all(|v| v[k] > hi[k])) {
            if outside {
                result.push(p);
            }
        } else {
            near.push(p);
        }
    }
    if near.is_empty() {
        return Some(result);
    }
    let subject_count = near.len() + solid.len();
    let mut stack = vec![(near, solid)];
    let mut budget = 32_000_000usize;
    let mut pending = subject_count;
    let mut vertex_budget = 128_000_000usize;
    while let Some((faces, mut cutters)) = stack.pop() {
        if preview::cancelled() {
            return None;
        }
        pending -= faces.len() + cutters.len();
        budget = budget.checked_sub(faces.len() + cutters.len())?;
        // 一枚が何度も切られて頂点だけが増える場合も作業量を制限する。
        vertex_budget =
            vertex_budget.checked_sub(faces.iter().chain(&cutters).map(Vec::len).sum::<usize>())?;
        if pending + faces.len() + cutters.len() + result.len() > MAX_POLYGONS {
            return None;
        }
        let plane = cutters.pop()?;
        let o = precise(plane[0]);
        let n = plane[1..]
            .windows(2)
            .map(|w| {
                (precise(w[0]) - o)
                    .cross(precise(w[1]) - o)
                    .normalize_or_zero()
            })
            .find(|v| *v != glam::DVec3::ZERO)?;
        let mut sides = [vec![], vec![]];
        let mut walls = [vec![], vec![]];
        for (i, p) in faces.into_iter().enumerate() {
            if i % 1024 == 0 && preview::cancelled() {
                return None;
            }
            split(p, o, n, Some(coplanar), &mut sides)
        }
        for (i, p) in cutters.into_iter().enumerate() {
            if i % 1024 == 0 && preview::cancelled() {
                return None;
            }
            split(p, o, n, None, &mut walls)
        }
        for (i, (f, c)) in sides.into_iter().zip(walls).enumerate() {
            if f.is_empty() {
                continue;
            }
            if !c.is_empty() {
                pending += f.len() + c.len();
                stack.push((f, c))
            } else if (i == 1) == outside {
                result.extend(f)
            }
        }
    }
    Some(result)
}
fn boolean(a: Vec<Polygon>, b: Vec<Polygon>, op: &str) -> Option<Vec<Vertex>> {
    // 開いた面で内外を取り違えた結果を表示しない。
    let solid = |polys: &[Polygon]| {
        let origin = pos(polys[0][0]);
        let mut balance = glam::DVec3::ZERO;
        let mut area = 0.;
        let mut volume = 0f64;
        for (i, p) in polys.iter().enumerate() {
            if i % 1024 == 0 && preview::cancelled() {
                return false;
            }
            let (a, b, c) = (pos(p[0]) - origin, pos(p[1]) - origin, pos(p[2]) - origin);
            let cross = (b - a).cross(c - a);
            balance += cross.as_dvec3();
            area += f64::from(cross.length());
            volume += f64::from(a.dot(b.cross(c)));
        }
        volume.is_finite() && volume.abs() > 0. && balance.length() <= area * 1e-4
    };
    if preview::cancelled() || a.is_empty() || b.is_empty() || !solid(&a) || !solid(&b) {
        return None;
    }
    if a == b {
        return Some(if op == "cut" {
            vec![]
        } else {
            a.into_iter().flatten().collect()
        });
    }
    let bounds = |polys: &[Polygon]| {
        polys.iter().flatten().fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), &v| (lo.min(pos(v)), hi.max(pos(v))),
        )
    };
    let (lo, hi) = bounds(&a);
    let (other_lo, other_hi) = bounds(&b);
    let overlap = hi.min(other_hi) - lo.max(other_lo);
    if overlap.min_element() < 0. || (op != "union" && overlap.min_element() == 0.) {
        return Some(match op {
            "cut" => a.into_iter().flatten().collect(),
            "union" => a.into_iter().chain(b).flatten().collect(),
            _ => vec![],
        });
    }
    // 相手の外接箱が全平面の内側なら、細かな面を一枚ずつ切る必要がない。
    // 穴の内壁は元の三角形と法線を一度だけ反転する。
    let surrounds = |walls: &[Polygon], low: Vec3, high: Vec3| {
        let center = (high + low) * 0.5;
        let half = (high - low) * 0.5;
        walls.iter().all(|p| {
            let o = pos(p[0]);
            let n = (pos(p[1]) - o).cross(pos(p[2]) - o);
            n.dot(center - o) + n.abs().dot(half) < 0.
        })
    };
    if lo.cmplt(other_lo).all() && hi.cmpgt(other_hi).all() && surrounds(&a, other_lo, other_hi) {
        return Some(match op {
            "union" => a.into_iter().flatten().collect(),
            "cut" => a
                .into_iter()
                .flatten()
                .chain(b.into_iter().flat_map(|p| {
                    p.into_iter().rev().map(|mut v| {
                        for x in &mut v[3..6] {
                            *x = -*x;
                        }
                        v
                    })
                }))
                .collect(),
            _ => b.into_iter().flatten().collect(),
        });
    }
    if other_lo.cmplt(lo).all() && other_hi.cmpgt(hi).all() && surrounds(&b, lo, hi) {
        return Some(match op {
            "union" => b.into_iter().flatten().collect(),
            "cut" => vec![],
            _ => a.into_iter().flatten().collect(),
        });
    }
    // 同じ平面の重なりは左側だけで決める。右側は向きに関係なく
    // 重なった部分を捨て、平面の外へはみ出した部分だけを切り分ける。
    let union = op == "union";
    if preview::cancelled() {
        return None;
    }
    let widen = |faces: Vec<Polygon>| -> Vec<Facet> {
        faces
            .into_iter()
            .map(|p| p.into_iter().map(|v| v.map(f64::from)).collect())
            .collect()
    };
    let (a, b) = (widen(a), widen(b));
    let mut left = clip(
        a.clone(),
        b.clone(),
        (other_lo, other_hi),
        op != "common",
        (union, !union),
    )?;
    let mut right = clip(b, a, (lo, hi), union, (!union, !union))?;
    if op == "cut" {
        for p in &mut right {
            p.reverse();
            for v in p {
                for x in &mut v[3..6] {
                    *x = -*x
                }
            }
        }
    }
    left.extend(right);
    stitch::triangles(left)
}
fn mode(f: &Frame, node: Id, key: &str) -> &'static str {
    match value(f, node, key) {
        Some(Value::Choice(s)) => match s.as_str() {
            "union" => "union",
            "cut" => "cut",
            "common" => "common",
            "surface" => "surface",
            _ => "",
        },
        _ => "",
    }
}
pub(super) fn finish(scene: &mut Scene, f: &Frame) -> Result<()> {
    let mut hidden = std::collections::HashSet::new();
    let mut jobs: Vec<_> = f
        .transforms
        .keys()
        .filter_map(|&id| Some((id, generator(f, id)?)))
        .collect();
    jobs.sort_by_key(|(id, _)| id.1);
    for &(id, node) in &jobs {
        let op = mode(f, node, "combine");
        if op.is_empty() {
            continue;
        }
        let Some(other) = value(f, node, "operand").and_then(Value::id) else {
            continue;
        };
        let parts = |key| {
            scene
                .parts
                .iter()
                .filter_map(|(i, p)| (*i == key).then_some(p))
                .collect::<Vec<_>>()
        };
        let a = parts(id);
        let b = parts(other);
        let Some(first) = a.first() else { continue };
        let mut part = (**first).clone();
        let space = matrix(f.transforms[&id]).inverse();
        // 複製を展開して切断面を作る前に、作業領域を制限する。
        let count = a
            .iter()
            .chain(&b)
            .try_fold(0usize, |sum, p| sum.checked_add(p.mesh.len() / 3));
        let Some(mesh) = count
            .filter(|&n| n <= MAX_POLYGONS)
            .and_then(|_| boolean(polygons(&a, space), polygons(&b, space), op))
        else {
            let name = match value(f, id, "name") {
                Some(Value::Text(s)) if !s.is_empty() => s.as_str(),
                _ => "選んだ物",
            };
            return Err(Error::other(format!(
                "「{name}」の形の足し引きを止めました。相手の形を選び直してください。"
            )));
        };
        hidden.insert(other);
        scene.parts.retain(|(i, _)| *i != id);
        if !mesh.is_empty() {
            part.source_faces = 0;
            part.mesh = Arc::new(mesh);
            part.bounds = extent(&part.mesh);
            part.local = Mat4::IDENTITY;
            part.world = space.inverse();
            scene.parts.push((id, part))
        }
    }
    for (id, node) in jobs {
        if mode(f, node, "layout") != "surface"
            || value(f, node, "wholeSurface") != Some(&Value::Bool(true))
        {
            continue;
        }
        if let Some(source) = value(f, node, "scatterFace").and_then(Value::id) {
            scatter(scene, f, id, node, source);
        }
    }
    scene.parts.retain(|(id, _)| !hidden.contains(id));
    Ok(())
}

fn scatter(scene: &mut Scene, f: &Frame, id: Id, node: Id, source: Id) {
    // 部品ごとに面積を累積し、選ばれた部品の中だけをもう一度たどる。
    let mut area = 0f64;
    let mut ranges = vec![];
    let triangles = |part: &Part| {
        let world = part.world;
        let mesh = part.mesh.clone();
        (0..mesh.len() / 3).filter_map(move |i| {
            let tri = mesh.as_chunks::<3>().0[i];
            let [a, b, c] = tri.map(|v| world.transform_point3(pos(v)));
            let weight = f64::from((b - a).cross(c - a).length());
            (weight > 0. && weight.is_finite()).then_some((weight, a, b - a, c - a, tri))
        })
    };
    for (index, (_, part)) in scene
        .parts
        .iter()
        .enumerate()
        .filter(|(_, (i, _))| *i == source)
    {
        let start = area;
        for (weight, ..) in triangles(part) {
            area += weight
        }
        if area > start {
            ranges.push((area, start, index))
        }
    }
    if ranges.is_empty() {
        scene
            .warnings
            .push("ばらまく面を選び直してください。".into());
        return;
    }
    let seed = match value(f, node, "seed") {
        Some(Value::Int(s)) => *s as u64,
        _ => 0,
    };
    let variation = number(f, node, "sizeVariation") as f32 / 100.;
    let world = matrix(f.transforms[&id]);
    let mut requests = vec![];
    for (index, (_, part)) in scene
        .parts
        .iter()
        .enumerate()
        .filter(|(_, (i, _))| *i == id)
    {
        let mut state = (part.slot as u64).wrapping_mul(0x9e3779b97f4a7c15) ^ seed;
        let mut random = || {
            state = state.wrapping_add(0x9e3779b97f4a7c15);
            let mut x = state;
            x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
            ((x ^ (x >> 31)) >> 11) as f64 / 9007199254740992.
        };
        let at = area * random();
        let r = random().sqrt() as f32;
        let s = random() as f32;
        let size = (1. + variation * (2. * random() as f32 - 1.)).max(0.0001);
        requests.push((at, index, r, s, size));
    }
    requests.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut requests = requests.into_iter().peekable();
    for (end, mut sum, source_index) in ranges {
        if requests.peek().is_none_or(|v| v.0 > end) {
            continue;
        }
        let source_part = scene.parts[source_index].1.clone();
        let normals = source_part.world.inverse().transpose();
        for (weight, a, u, v, tri) in triangles(&source_part) {
            sum += weight;
            while requests.peek().is_some_and(|v| v.0 <= sum) {
                let (_, index, r, s, size) = requests.next().unwrap();
                let part = &mut scene.parts[index].1;
                let n = normals.transform_vector3(normal(tri)).normalize_or_zero();
                let point = a + r * ((1. - s) * u + s * v);
                let up = world.transform_vector3(Vec3::Y).normalize_or_zero();
                if n == Vec3::ZERO || up == Vec3::ZERO {
                    continue;
                }
                part.world = Mat4::from_scale_rotation_translation(
                    Vec3::splat(size),
                    Quat::from_rotation_arc(up, n),
                    point,
                ) * Mat4::from_translation(-world.w_axis.truncate())
                    * part.world;
                part.local = world.inverse() * part.world;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use theo_core::{Cache, Editor, FIRST, Item, Op, Project, evaluate};
    const A: Id = Id(Kind::Object, 1);
    const B: Id = Id(Kind::Object, 2);
    const NODE: Id = Id(Kind::Node, 1);
    // 同じ座標を実際に共有する二面が、辺を逆向きにたどれること。
    #[track_caller]
    fn closed(mesh: &[Vertex], expected: f64, tolerance: f64) {
        let volume = closed_volume(mesh);
        assert!(
            (volume - expected).abs() <= tolerance,
            "{volume} != {expected}"
        );
    }
    #[track_caller]
    fn closed_volume(mesh: &[Vertex]) -> f64 {
        assert!(mesh.len() >= 12 && mesh.len().is_multiple_of(3));
        let mut edges = HashMap::new();
        let mut volume = 0.;
        for &tri in mesh.as_chunks::<3>().0 {
            let [a, b, c] = tri.map(|v| pos(v).as_dvec3());
            let cross = (b - a).cross(c - a);
            assert!(cross.length_squared() > 0., "{tri:?}");
            volume += a.dot(b.cross(c)) / 6.;
            for i in 0..3 {
                let (x, y) = (tri[i], tri[(i + 1) % 3]);
                let uses = edges.entry(edge(x, y)).or_insert([0usize; 2]);
                uses[usize::from(point_key(x) < point_key(y))] += 1;
            }
        }
        for (key, uses) in edges {
            assert_eq!(uses, [1, 1], "{key:?}");
        }
        volume
    }
    fn part(mesh: Vec<Vertex>, scale: Vec3, offset: Vec3) -> Part {
        Part {
            mesh: Arc::new(mesh),
            world: Mat4::from_scale_rotation_translation(scale, Quat::IDENTITY, offset),
            ..Default::default()
        }
    }
    fn combine(a: &Part, b: &Part, op: &str) -> Vec<Vertex> {
        boolean(
            polygons(&[a], Mat4::IDENTITY),
            polygons(&[b], Mat4::IDENTITY),
            op,
        )
        .unwrap()
    }
    fn ball(radius: f32, center: Vec3) -> Part {
        part(shape::primitive("sphere"), Vec3::splat(2. * radius), center)
    }
    fn sphere_volume(r: f64) -> f64 {
        std::f64::consts::TAU * 2. * r.powi(3) / 3.
    }
    fn lens(r: f64, s: f64, d: f64) -> f64 {
        assert!((r - s).abs() < d && d < r + s);
        std::f64::consts::PI
            * (r + s - d).powi(2)
            * (d * d + 2. * d * (r + s) - 3. * (r - s).powi(2))
            / (12. * d)
    }
    fn input_volume(p: &Part) -> f64 {
        closed_volume(
            &polygons(&[p], Mat4::IDENTITY)
                .into_iter()
                .flatten()
                .collect::<Vec<_>>(),
        )
    }
    #[test]
    fn partial_spheres_join_cut_and_keep_the_lens_across_the_seam_and_pole() {
        let a = ball(0.5, Vec3::ZERO);
        let va = input_volume(&a);
        let full = sphere_volume(0.5);
        for (radius, center) in [
            (0.5, Vec3::Z * 0.5),                // 経度の継ぎ目を横切る
            (0.375, Vec3::new(0., 0.5, -0.375)), // 北極が相手の赤道と継ぎ目の交点
            (0.625, Vec3::new(-0.35, 0.21, -0.32)),
        ] {
            let b = ball(radius, center);
            let vb = input_volume(&b);
            let other = sphere_volume(radius.into());
            let overlap = lens(0.5, radius.into(), center.as_dvec3().length());
            let union = closed_volume(&combine(&a, &b, "union"));
            let common = closed_volume(&combine(&a, &b, "common"));
            let cut = closed_volume(&combine(&a, &b, "cut"));
            // 内接多面体で失うのは各球とその多面体の差の範囲だけ。
            // 差集合は左の欠けで減り、右の欠けで増える。座標の丸めは別に判定。
            let eps = 1e-6;
            let missing = full - va + other - vb;
            for (got, exact) in [(union, full + other - overlap), (common, overlap)] {
                assert!(
                    (exact - missing - eps..=exact + eps).contains(&got),
                    "{center:?} {got} {exact}"
                );
            }
            assert!((va - overlap - eps..=full - overlap + other - vb + eps).contains(&cut));
            assert!((union + common - va - vb).abs() <= eps);
            assert!((cut + common - va).abs() <= eps);
        }
    }
    #[test]
    fn a_third_ball_cuts_the_other_end_of_a_joined_pair() {
        let a = ball(0.5, Vec3::ZERO);
        let b = ball(0.5, Vec3::X * 0.625);
        let c = ball(0.5, Vec3::NEG_X * 0.625);
        let joined = part(combine(&a, &b, "union"), Vec3::ONE, Vec3::ZERO);
        let before = closed_volume(&joined.mesh);
        let after = closed_volume(&combine(&joined, &c, "cut"));
        let removed = closed_volume(&combine(&a, &c, "common"));
        // 両端は交わらず、右で足して左で抜く二つの球冠の組は同じ体積。
        let exact = 2. * (sphere_volume(0.5) - lens(0.5, 0.5, 0.625));
        let loss = 3. * sphere_volume(0.5) - input_volume(&a) - input_volume(&b) - input_volume(&c);
        assert!((after - exact).abs() <= loss + 1e-6);
        assert!((after + removed - before).abs() <= 1e-6);
    }
    #[test]
    fn overlapping_boxes_do_not_need_more_plane_comparisons() {
        let a = part(shape::primitive("box"), Vec3::ONE, Vec3::ZERO);
        let b = part(shape::primitive("box"), Vec3::ONE, Vec3::X * 0.25);
        SPLITS.with(|n| n.set(0));
        closed(&combine(&a, &b, "union"), 1.25, 1e-6);
        // 旧順序は両方向とも奥・手前・左右・上下。切る側は毎回二面ずつ減る。
        // 左は奥と手前で各二面を取り出す。右の同一平面は内側へ送り、最後に捨てる。
        let previous = (12 + 10 + 8 + 6 + 6 + 4)
            + (12 + 12 + 12 + 12 + 10 + 10)
            + 2 * (11 + 9 + 7 + 5 + 3 + 1);
        assert!(SPLITS.with(std::cell::Cell::get) <= previous);
    }
    #[test]
    fn hollow_sphere_keeps_both_closed_surfaces() {
        let outer = part(shape::primitive("sphere"), Vec3::ONE, Vec3::ZERO);
        let inner = part(shape::primitive("sphere"), Vec3::splat(0.5), Vec3::ZERO);
        let shell = combine(&outer, &inner, "cut");
        assert_eq!(shell.len() / 3, 2 * 48 * 46);
        // 正48角形の各緯線を結ぶ円すい台の和。座標の単精度丸めに 1e-6。
        let ring = |i: i32| {
            let (y, r) = (std::f64::consts::PI * (f64::from(i) / 24. - 0.5)).sin_cos();
            (y * 0.5, r * 0.5)
        };
        let volume: f64 = (0..24)
            .map(|i| {
                let (y, r) = ring(i);
                let (z, s) = ring(i + 1);
                8. * (std::f64::consts::TAU / 48.).sin() * (z - y) * (r * r + r * s + s * s)
            })
            .sum();
        closed(&shell, volume * 0.875, 1e-6);
    }
    #[test]
    fn cut_and_extend_the_same_box_repeatedly() {
        let mut body = part(shape::primitive("box"), Vec3::ONE, Vec3::ZERO);
        for _ in 0..3 {
            for (op, x, want) in [("cut", 0.75, 0.75), ("union", 0.375, 1.)] {
                let other = if op == "cut" {
                    part(shape::primitive("box"), Vec3::new(1., 2., 2.), Vec3::X * x)
                } else {
                    part(
                        shape::primitive("box"),
                        Vec3::new(0.25, 1., 1.),
                        Vec3::X * x,
                    )
                };
                body.mesh = Arc::new(combine(&body, &other, op));
                // 二進数で表せる寸法。三角形分割の丸めだけを許す。
                closed(&body.mesh, want, 1e-6);
            }
        }
    }
    #[test]
    fn hollow_a_rounded_box_without_opening_the_corners() {
        let rounded = part(shape::rounded_box(0.125), Vec3::ONE, Vec3::ZERO);
        let hole = part(shape::primitive("box"), Vec3::splat(0.5), Vec3::ZERO);
        let r = 0.125f64;
        let l = 1. - 2. * r;
        let volume =
            l * l * l + 6. * l * l * r + std::f64::consts::PI * r * r * (3. * l + 4. * r / 3.);
        // 曲面を各辺5分割の弦で近似。円弧の最大角 atan(1/5) の弓形分を許す。
        closed(&combine(&rounded, &hole, "cut"), volume - 0.125, 0.002);
    }
    #[test]
    fn cut_an_extruded_side_without_losing_the_step() {
        let mut e = pair();
        e.manual(vec![
            Op::Set(NODE.at("pickedFaces"), Value::Text("0:0 0:1".into())),
            Op::Set(NODE.at("faceDepth"), Value::Number(0.25)),
            Op::Set(B.at("position.x"), Value::Number(0.5)),
            Op::Set(NODE.at("operand"), Value::Ref(Some(B))),
            Op::Set(NODE.at("combine"), Value::Choice("cut".into())),
        ])
        .unwrap();
        // 高さ1.25から元の箱の半分を引く。平面の丸めだけを許す。
        closed(&picture(&e).parts[0].1.mesh, 0.75, 1e-6);
    }
    #[test]
    fn over_a_hundred_thousand_faces_keep_the_last_cut_after_cancellation() {
        // 46個の閉じた球を一つの箱から抜く。中断した表示は次の寸法に持ち越さない。
        let ball = part(shape::primitive("sphere"), Vec3::ONE, Vec3::ZERO);
        let balls: Vec<_> = (0..46)
            .map(|i| Part {
                world: Mat4::from_translation(Vec3::X * (i as f32 - 22.5) * 2.),
                ..ball.clone()
            })
            .collect();
        let refs: Vec<_> = balls.iter().collect();
        let cut = |height| {
            let body = part(
                shape::primitive("box"),
                Vec3::new(94., height, 2.),
                Vec3::ZERO,
            );
            boolean(
                polygons(&[&body], Mat4::IDENTITY),
                polygons(&refs, Mat4::IDENTITY),
                "cut",
            )
        };
        let (old, _) = crate::scene::with_preview(
            FIRST,
            Arc::new(std::sync::atomic::AtomicBool::new(true)),
            || cut(3.),
        );
        assert!(old.is_none());
        let mesh = cut(2.).unwrap();
        assert_eq!(mesh.len() / 3, 12 + 46 * 48 * 46);
        // 単位球の内接多面体。緯度・経度各7.5度の弦による体積差は1%以内。
        let holes = 46. * std::f64::consts::PI / 6.;
        closed(&mesh, 376. - holes, holes * 0.01);
    }
    fn pair() -> Editor {
        let mut e = Editor::new(Project::new("箱".into(), 160, 90).unwrap());
        let camera = Id(Kind::Camera, 1);
        let cube = |id| Item::new(id, Some(FIRST)).with("shape", Value::Choice("box".into()));
        e.manual(vec![
            Op::Create(Item::new(camera, Some(FIRST)).with("position.z", Value::Number(5.))),
            Op::Set(FIRST.at("camera"), Value::Ref(Some(camera))),
            Op::Create(
                Item::new(NODE, Some(FIRST))
                    .with("op", Value::Choice("array".into()))
                    .with("copies", Value::Number(1.)),
            ),
            Op::Create(cube(A).with("pattern", Value::Ref(Some(NODE)))),
            Op::Create(cube(B).with("position.x", Value::Number(2.))),
        ])
        .unwrap();
        e
    }
    fn picture(e: &Editor) -> Scene {
        let mut cache = Cache::default();
        let f = evaluate(e.project(), FIRST, 0.0.into(), &mut cache).unwrap();
        Scene::from_frame(f, 160, 90, &HashMap::new()).unwrap()
    }
    #[test]
    fn round_a_box_keep_its_flat_face_and_undo_once() {
        let mut e = pair();
        let original = picture(&e).pick_face(A, 0.5, 0.5).unwrap().1;
        e.manual(vec![Op::Set(A.at("cornerRadius"), Value::Number(20.))])
            .unwrap();
        let rounded = picture(&e);
        let (_, flat) = rounded.pick_face(A, 0.5, 0.5).unwrap();
        assert!(
            flat.iter()
                .flatten()
                .all(|v| v.z == 0.5 && v.x.abs() <= 0.301 && v.y.abs() <= 0.301)
        );
        let part = &rounded.parts.iter().find(|(i, _)| *i == A).unwrap().1;
        assert!(part.mesh.iter().all(|v| pos(*v).length() < 0.73));
        e.undo();
        assert_eq!(picture(&e).pick_face(A, 0.5, 0.5).unwrap().1, original);
    }

    #[test]
    fn one_click_selects_the_whole_box_side_and_the_cylinder_lid() {
        let scene = picture(&pair());
        let (keys, preview) = scene.pick_face(A, 0.5, 0.5).unwrap();
        assert_eq!(preview.len(), 2);
        assert!(preview.iter().flatten().all(|p| p.z == 0.5));
        let mut e = pair();
        e.manual(vec![
            Op::Set(NODE.at("pickedFaces"), Value::Text(keys)),
            Op::Set(NODE.at("faceDepth"), Value::Number(0.25)),
            Op::Set(A.at("shape"), Value::Choice("cylinder".into())),
        ])
        .unwrap();
        let changed = picture(&e);
        assert!(changed.missing_face(NODE).is_some());
        let part = &changed.parts.iter().find(|(i, _)| *i == A).unwrap().1;
        assert_eq!(part.bounds.1.y, 0.5);
        let tris = part.mesh.as_chunks::<3>().0;
        let lid = tris.iter().position(|&t| normal(t).y > 0.99).unwrap();
        let group = planar(tris, lid);
        assert_eq!(group.len(), 48);
        assert!(
            group
                .iter()
                .all(|&i| tris[i].iter().all(|&v| pos(v).y == 0.5))
        );
        assert_eq!(planar(tris, 0).len(), 2);
    }

    #[test]
    fn imported_quad_stops_at_a_fold_and_does_not_jump_to_a_separate_patch() {
        let vertex = |x, y, z| shape::vertex(Vec3::new(x, y, z), Vec3::Z, [0., 0.]);
        let a = vertex(0., 0., 0.);
        let b = vertex(1., 0., 0.);
        let c = vertex(1., 1., 0.);
        let d = vertex(0., 1., 0.);
        let tris = [
            [a, b, c],
            [a, c, d],
            [b, vertex(2., 0., 0.001), c],
            [d, vertex(1., 2., 0.), vertex(0., 2., 0.)],
        ];
        assert_eq!(planar(&tris, 1), vec![0, 1]);
    }

    #[test]
    fn adjoining_box_sides_have_only_six_outer_edges_after_lifting() {
        let mut e = pair();
        e.manual(vec![
            Op::Set(
                NODE.at("pickedFaces"),
                Value::Text("0:0:12 0:1:12 0:4:12 0:5:12".into()),
            ),
            Op::Set(NODE.at("faceDepth"), Value::Number(0.25)),
        ])
        .unwrap();
        let scene = picture(&e);
        let part = &scene.parts.iter().find(|(i, _)| *i == A).unwrap().1;
        assert_eq!(part.mesh.len() / 3, 12 + 6 * 2);
        assert!(part.bounds.1.x > 0.6 && part.bounds.1.y > 0.6);
    }

    #[test]
    fn joined_boxes_leave_no_wall_where_they_touch() {
        let cube = Part {
            mesh: Arc::new(shape::primitive("box")),
            ..Default::default()
        };
        let next = Part {
            world: Mat4::from_translation(Vec3::X),
            ..cube.clone()
        };
        let mesh = boolean(
            polygons(&[&cube], Mat4::IDENTITY),
            polygons(&[&next], Mat4::IDENTITY),
            "union",
        )
        .unwrap();
        closed(&mesh, 2., 1e-6); // 単位立方体二つ。単精度の丸め分。
        assert!(!mesh.is_empty());
        assert!(
            !mesh
                .as_chunks::<3>()
                .0
                .iter()
                .any(|t| t.iter().all(|&v| pos(v).x == 0.5))
        );
        let area: f32 = mesh
            .as_chunks::<3>()
            .0
            .iter()
            .map(|&t| {
                let [a, b, c] = t.map(pos);
                (b - a).cross(c - a).length() * 0.5
            })
            .sum();
        assert!((area - 10.).abs() < 1e-5);
    }

    #[test]
    fn a_thin_intersection_keeps_both_closing_faces() {
        let cube = Part {
            mesh: Arc::new(shape::primitive("box")),
            ..Default::default()
        };
        let thickness = 0.0000005;
        let plate = Part {
            world: Mat4::from_scale(Vec3::new(thickness, 2., 2.)),
            ..cube.clone()
        };
        let mesh = boolean(
            polygons(&[&cube], Mat4::IDENTITY),
            polygons(&[&plate], Mat4::IDENTITY),
            "common",
        )
        .unwrap();
        closed(&mesh, f64::from(thickness), 1e-12); // 厚さに対して約2 ppm。
        for sign in [-1., 1.] {
            let area: f32 = mesh
                .as_chunks::<3>()
                .0
                .iter()
                .map(|&t| {
                    let [a, b, c] = t.map(pos);
                    ((b - a).cross(c - a).x * sign).max(0.) * 0.5
                })
                .sum();
            assert!((area - 1.).abs() < 1e-5, "{area}");
        }
    }

    #[test]
    fn scatter_uses_both_thin_islands_without_filling_the_gap() {
        let mut e = pair();
        e.manual(vec![
            Op::Set(NODE.at("copies"), Value::Number(128.)),
            Op::Set(NODE.at("layout"), Value::Choice("surface".into())),
            Op::Set(NODE.at("wholeSurface"), Value::Bool(true)),
            Op::Set(B.at("size"), Value::Vec3([1., 0.001, 1.])),
        ])
        .unwrap();
        let mut scene = picture(&e);
        let mut island = scene.parts.iter().find(|(i, _)| *i == B).unwrap().1.clone();
        island.world.w_axis.x = -2.;
        scene.parts.push((B, island));
        let mut cache = Cache::default();
        let frame = evaluate(e.project(), FIRST, 0.0.into(), &mut cache).unwrap();
        scatter(&mut scene, frame, A, NODE, B);
        let centers = scene.copy_centers(A);
        assert!(centers.values().any(|p| p.x < 0.));
        assert!(centers.values().any(|p| p.x > 0.));
        for p in centers.values() {
            assert!((1.5..=2.5).contains(&p.x.abs()) && p.y.abs() <= 0.00051);
        }
    }
    #[test]
    fn copies_stay_on_a_dense_surface_when_more_are_added() {
        let mut e = pair();
        e.manual(vec![
            Op::Set(B.at("shape"), Value::Choice("sphere".into())),
            Op::Set(NODE.at("layout"), Value::Choice("surface".into())),
            Op::Set(NODE.at("scatterFace"), Value::Ref(Some(B))),
            Op::Set(NODE.at("wholeSurface"), Value::Bool(true)),
            Op::Set(NODE.at("copies"), Value::Number(32.)),
        ])
        .unwrap();
        let first = picture(&e).copy_centers(A);
        e.manual(vec![Op::Set(NODE.at("copies"), Value::Number(128.))])
            .unwrap();
        let next = picture(&e).copy_centers(A);
        assert_eq!(next.len(), 128);
        for (slot, p) in first {
            assert_eq!(p, next[&slot]);
            assert!((0.49..=0.50001).contains(&p.distance(Vec3::X * 2.)));
        }
    }

    #[test]
    fn an_imported_triangle_keeps_its_position_when_pushed() {
        let mut e = pair();
        e.manual(vec![
            Op::Set(NODE.at("pickedFaces"), Value::Text("0:0".into())),
            Op::Set(NODE.at("faceDepth"), Value::Number(0.5)),
        ])
        .unwrap();
        let mut cache = Cache::default();
        let f = evaluate(e.project(), FIRST, 0.0.into(), &mut cache).unwrap();
        let model = Model::read(&super::super::tests::translated_triangle(), 0, 0.);
        let mut part = model.parts[0].clone();
        extrude(f, NODE, &mut part);
        let front = part.points().take(3).collect::<Vec<_>>();
        assert_eq!(
            front,
            vec![
                Vec3::new(2., 3., 0.5),
                Vec3::new(3., 3., 0.5),
                Vec3::new(2., 4., 0.5)
            ]
        );
    }
    #[test]
    fn two_triangles_lift_the_top_without_a_wall_across_the_middle() {
        let mut e = pair();
        e.manual(vec![
            Op::Set(NODE.at("pickedFaces"), Value::Text("0:0 0:1".into())),
            Op::Set(NODE.at("faceDepth"), Value::Number(0.25)),
        ])
        .unwrap();
        let scene = picture(&e);
        let part = &scene.parts.iter().find(|(id, _)| *id == A).unwrap().1;
        assert_eq!(part.bounds.1.y, 0.75);
        for &tri in part.mesh.as_chunks::<3>().0 {
            let points = tri.map(pos);
            assert!(
                points.iter().all(|v| v.y == 0.75)
                    || points.iter().all(|v| v.y == -0.5)
                    || [0, 2]
                        .into_iter()
                        .any(|axis| points.iter().all(|p| p[axis] == points[0][axis]))
            );
        }
    }
    #[test]
    fn moving_the_cutter_changes_the_volume_and_keeps_both_sources() {
        let mut e = pair();
        for (x, expected) in [
            (0., [1., 0., 1.]),
            (0.6, [1.6, 0.6, 0.4]),
            (0.9999, [1.9999, 0.9999, 0.0001]),
            (2., [2., 1., 0.]),
        ] {
            for (op, want) in ["union", "cut", "common"].into_iter().zip(expected) {
                e.manual(vec![
                    Op::Set(B.at("position.x"), Value::Number(x)),
                    Op::Set(NODE.at("operand"), Value::Ref(Some(B))),
                    Op::Set(NODE.at("combine"), Value::Choice(op.into())),
                ])
                .unwrap();
                let scene = picture(&e);
                let volume = scene
                    .parts
                    .iter()
                    .flat_map(|(_, p)| p.mesh.as_chunks::<3>().0.iter())
                    .map(|&t| {
                        let [a, b, c] = t.map(pos);
                        a.dot(b.cross(c)) / 6.
                    })
                    .sum::<f32>();
                assert!((volume - want).abs() < 0.00001, "{op} {x} {volume}");
                assert!(e.project().item(A).is_ok() && e.project().item(B).is_ok());
            }
        }
    }
    #[test]
    fn scattered_copies_follow_each_side_of_a_moving_box() {
        let mut e = pair();
        e.manual(vec![
            Op::Set(NODE.at("layout"), Value::Choice("surface".into())),
            Op::Set(NODE.at("scatterFace"), Value::Ref(Some(B))),
            Op::Set(NODE.at("wholeSurface"), Value::Bool(true)),
            Op::Set(NODE.at("copies"), Value::Number(256.)),
            Op::Set(B.at("size"), Value::Vec3([4., 1., 1.])),
        ])
        .unwrap();
        let poses = |e: &Editor| {
            picture(e)
                .parts
                .into_iter()
                .filter_map(|(id, p)| (id == A).then_some(p.world))
                .collect::<Vec<_>>()
        };
        let first = poses(&e);
        assert_eq!(first.len(), 256);
        let mut ends = 0;
        for m in &first {
            let center = m.w_axis.truncate() - Vec3::X * 2.;
            let n = m.y_axis.truncate().normalize();
            let end = n.x.abs() > 0.99;
            ends += usize::from(end);
            assert!((center.dot(n) - if end { 2. } else { 0.5 }).abs() < 1e-4);
        }
        assert!((8..55).contains(&ends));
        e.manual(vec![Op::Set(B.at("position.y"), Value::Number(1.))])
            .unwrap();
        for (a, b) in first.iter().zip(poses(&e)) {
            assert!((b.w_axis - a.w_axis - Vec4::Y).length() < 1e-5);
        }
    }
}
