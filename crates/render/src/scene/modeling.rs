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
fn selected(f: &Frame, node: Id, piece: usize) -> Vec<usize> {
    let Some(Value::Text(keys)) = value(f, node, "pickedFaces") else {
        return vec![];
    };
    keys.split_whitespace()
        .filter_map(|k| {
            let (p, i) = k.split_once(':')?;
            (p.parse::<usize>().ok()? == piece)
                .then(|| i.parse().ok())
                .flatten()
        })
        .collect()
}
impl Scene {
    pub fn pick_face(&self, id: Id, x: f32, y: f32) -> Option<String> {
        let (obj, _, (piece, index)) = self.hit(x, y, &[], true)?;
        (obj == id).then(|| format!("{piece}:{index}"))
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
            let key = |v| {
                pos(v)
                    .to_array()
                    .map(|x| if x == 0. { 0 } else { x.to_bits() })
            };
            let (u, v) = (key(a), key(b));
            if edges.remove(&(v, u)).is_none() {
                edges.insert((u, v), (a, b));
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
fn polygons(parts: &[&Part], space: Mat4) -> Vec<Polygon> {
    let mut out = vec![];
    for p in parts {
        let m = space * p.world;
        let normals = m.inverse().transpose();
        for &t in p.mesh.as_chunks::<3>().0 {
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
fn split(
    poly: Polygon,
    origin: Vec3,
    n: Vec3,
    same_front: Option<bool>,
    bins: &mut [Vec<Polygon>; 2],
) {
    let distance = |v| {
        let d = n.dot(pos(v) - origin);
        if d.abs() < 1e-6 { 0. } else { d }
    };
    let front = poly.iter().any(|&v| distance(v) > 0.);
    let back = poly.iter().any(|&v| distance(v) < 0.);
    if !front || !back {
        let side = if front || back {
            front
        } else {
            let Some(same) = same_front else { return };
            let dir = (pos(poly[1]) - pos(poly[0])).cross(pos(poly[2]) - pos(poly[0]));
            (dir.dot(n) > 0.) == same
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
        if x * y < 0. {
            let v = std::array::from_fn(|j| a[j] + (b[j] - a[j]) * (x / (x - y)));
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
    subject: Vec<Polygon>,
    solid: Vec<Polygon>,
    outside: bool,
    same_front: bool,
) -> Option<Vec<Polygon>> {
    let mut stack = vec![(subject, solid)];
    let mut result = vec![];
    let mut budget = 8_000_000usize;
    while let Some((faces, mut cutters)) = stack.pop() {
        budget = budget.checked_sub(faces.len() + cutters.len())?;
        let plane = cutters.pop()?;
        let o = pos(plane[0]);
        let n = plane[1..]
            .windows(2)
            .map(|w| (pos(w[0]) - o).cross(pos(w[1]) - o).normalize_or_zero())
            .find(|v| *v != Vec3::ZERO)?;
        let mut sides = [vec![], vec![]];
        let mut walls = [vec![], vec![]];
        for p in faces {
            split(p, o, n, Some(same_front), &mut sides)
        }
        for p in cutters {
            split(p, o, n, None, &mut walls)
        }
        for (i, (f, c)) in sides.into_iter().zip(walls).enumerate() {
            if f.is_empty() {
                continue;
            }
            if !c.is_empty() {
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
        let mut balance = Vec3::ZERO;
        let mut area = 0.;
        let mut volume = 0f64;
        for p in polys {
            let (a, b, c) = (pos(p[0]) - origin, pos(p[1]) - origin, pos(p[2]) - origin);
            let cross = (b - a).cross(c - a);
            balance += cross;
            area += cross.length();
            volume += f64::from(a.dot(b.cross(c)));
        }
        volume.is_finite() && volume.abs() > 0. && balance.length() <= area * 1e-4
    };
    if a.is_empty() || b.is_empty() || !solid(&a) || !solid(&b) {
        return None;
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
    let mut left = clip(a.clone(), b.clone(), op != "common", op == "union")?;
    let mut right = clip(b, a, op == "union", op != "union")?;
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
    let mut vertices = vec![];
    for p in left {
        for pair in p[1..].windows(2) {
            vertices.extend([p[0], pair[0], pair[1]])
        }
    }
    vertices
        .iter()
        .flatten()
        .all(|v| v.is_finite())
        .then_some(vertices)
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
        let Some(mesh) = boolean(polygons(&a, space), polygons(&b, space), op) else {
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
    let mut area = 0f64;
    let mut faces = vec![];
    for (_, part) in scene.parts.iter().filter(|(i, _)| *i == source) {
        let normals = part.world.inverse().transpose();
        for &tri in part.mesh.as_chunks::<3>().0 {
            let [a, b, c] = tri.map(|v| part.world.transform_point3(pos(v)));
            let weight = (b - a).cross(c - a).length() as f64;
            if weight > 0. && weight.is_finite() {
                area += weight;
                faces.push((
                    area,
                    a,
                    b - a,
                    c - a,
                    normals.transform_vector3(normal(tri)).normalize_or_zero(),
                ));
            }
        }
    }
    if faces.is_empty() {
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
    for (_, part) in scene.parts.iter_mut().filter(|(i, _)| *i == id) {
        let mut state = (part.slot as u64).wrapping_mul(0x9e3779b97f4a7c15) ^ seed;
        let mut random = || {
            state = state.wrapping_add(0x9e3779b97f4a7c15);
            let mut x = state;
            x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
            ((x ^ (x >> 31)) >> 11) as f64 / 9007199254740992.
        };
        let at = area * random();
        let (_, a, u, v, n) = faces[faces.partition_point(|t| t.0 < at).min(faces.len() - 1)];
        let r = random().sqrt() as f32;
        let s = random() as f32;
        let point = a + r * ((1. - s) * u + s * v);
        let size = (1. + variation * (2. * random() as f32 - 1.)).max(0.0001);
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

#[cfg(test)]
mod tests {
    use super::*;
    use theo_core::{Cache, Editor, FIRST, Item, Op, Project, evaluate};
    const A: Id = Id(Kind::Object, 1);
    const B: Id = Id(Kind::Object, 2);
    const NODE: Id = Id(Kind::Node, 1);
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
