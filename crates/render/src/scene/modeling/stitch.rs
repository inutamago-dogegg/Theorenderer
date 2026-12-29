use super::*;

fn narrow(v: Corner) -> Vertex {
    v.map(|x| x as f32)
}
fn boundary(a: Corner, b: Corner) -> (PointKey, PointKey) {
    edge(narrow(a), narrow(b))
}

// 一方の面だけが分割された辺に、隣の面と同じ頂点を挿す。
// 法線と色の境界を保つため位置だけを共有する。
pub(super) fn triangles(faces: Vec<Facet>) -> Option<Vec<Vertex>> {
    let mut open = HashMap::new();
    let mut count = 0;
    for p in &faces {
        count += p.len();
        if count > MAX_POLYGONS * 4 || preview::cancelled() {
            return None;
        }
        for (&a, &b) in p.iter().zip(p.iter().cycle().skip(1)) {
            let key = boundary(a, b);
            if key.0 != key.1 && open.remove(&key).is_none() {
                open.insert(key, (precise(a), precise(b)));
            }
        }
    }
    let mut points: Vec<_> = open
        .values()
        .flat_map(|&(a, b)| [a, b])
        .map(|p| {
            // 正負のゼロを分けると、同じ点が候補の列に二度現れる。
            p + glam::DVec3::ZERO
        })
        .collect();
    points.sort_unstable_by(|a, b| {
        let (x, y) = (a.as_vec3(), b.as_vec3());
        x.x.total_cmp(&y.x)
            .then(x.y.total_cmp(&y.y))
            .then(x.z.total_cmp(&y.z))
            .then(a.x.total_cmp(&b.x))
            .then(a.y.total_cmp(&b.y))
            .then(a.z.total_cmp(&b.z))
    });
    points.dedup_by(|a, b| a.as_vec3() == b.as_vec3());
    let mut out = vec![];
    let mut budget = 32_000_000usize;
    for p in faces {
        if preview::cancelled() {
            return None;
        }
        let mut rim = Vec::with_capacity(p.len());
        for (&a, &b) in p.iter().zip(p.iter().cycle().skip(1)) {
            if pos(narrow(a)) == pos(narrow(b)) {
                continue;
            }
            rim.push(a);
            if !open.contains_key(&boundary(a, b)) {
                continue;
            }
            let start = precise(a);
            let delta = precise(b) - start;
            let len = delta.length_squared();
            let lo = points.partition_point(|q| (q.x as f32) < a[0].min(b[0]) as f32);
            let hi = points.partition_point(|q| (q.x as f32) <= a[0].max(b[0]) as f32);
            budget = budget.checked_sub(hi - lo)?;
            let mut cuts = vec![];
            for &q in &points[lo..hi] {
                if q.as_vec3() == start.as_vec3() || q.as_vec3() == precise(b).as_vec3() {
                    continue;
                }
                let rel = q - start;
                let t = rel.dot(delta) / len;
                // 誤差は辺の長さの約1 ulp。薄板の平行な面を一つにしない。
                if t > 0.
                    && t < 1.
                    && (rel - t * delta).length_squared() <= len * f64::from(f32::EPSILON).powi(2)
                {
                    let mut v: Corner = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
                    v[..3].copy_from_slice(&q.to_array());
                    cuts.push((t, v));
                }
            }
            cuts.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            rim.extend(cuts.into_iter().map(|(_, v)| v));
        }
        if rim.len() < 3 {
            continue;
        }
        let mut emit = |tri: [Corner; 3]| -> Option<()> {
            let t = tri.map(narrow);
            let [a, b, c] = t.map(pos);
            if (b - a).cross(c - a).length_squared() > 0. {
                if out.len() >= 3 * MAX_POLYGONS {
                    return None;
                }
                out.extend(t);
            }
            Some(())
        };
        if rim.len() == 3 {
            emit([rim[0], rim[1], rim[2]])?;
        } else {
            // 外周上の点から扇状に張ると、同一直線上の分割点が消える。
            let center =
                std::array::from_fn(|i| rim.iter().map(|v| v[i]).sum::<f64>() / rim.len() as f64);
            for (&a, &b) in rim.iter().zip(rim.iter().cycle().skip(1)) {
                emit([center, a, b])?;
            }
        }
    }
    out.iter().flatten().all(|v| v.is_finite()).then_some(out)
}
