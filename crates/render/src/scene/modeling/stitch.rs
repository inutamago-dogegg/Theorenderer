use super::*;

// 一方の面だけが分割された辺に、隣の面と同じ頂点を挿す。
// 法線と色の境界を保つため位置だけを共有する。
pub(super) fn triangles(faces: Vec<Polygon>) -> Option<Vec<Vertex>> {
    let mut open = HashMap::new();
    let mut count = 0;
    for p in &faces {
        count += p.len();
        if count > MAX_POLYGONS * 4 || preview::cancelled() {
            return None;
        }
        for (&a, &b) in p.iter().zip(p.iter().cycle().skip(1)) {
            let key = edge(a, b);
            if key.0 != key.1 && open.remove(&key).is_none() {
                open.insert(key, (pos(a), pos(b)));
            }
        }
    }
    let mut points: Vec<_> = open
        .values()
        .flat_map(|&(a, b)| [a, b])
        .map(|p| {
            // 正負のゼロを分けると、同じ点が候補の列に二度現れる。
            p + Vec3::ZERO
        })
        .collect();
    points.sort_unstable_by(|a, b| {
        a.x.total_cmp(&b.x)
            .then(a.y.total_cmp(&b.y))
            .then(a.z.total_cmp(&b.z))
    });
    points.dedup();
    let mut out = vec![];
    let mut budget = 32_000_000usize;
    for p in faces {
        if preview::cancelled() {
            return None;
        }
        let mut rim = Vec::with_capacity(p.len());
        for (&a, &b) in p.iter().zip(p.iter().cycle().skip(1)) {
            if pos(a) == pos(b) {
                continue;
            }
            rim.push(a);
            if !open.contains_key(&edge(a, b)) {
                continue;
            }
            let start = pos(a).as_dvec3();
            let delta = pos(b).as_dvec3() - start;
            let len = delta.length_squared();
            let lo = points.partition_point(|q| q.x < a[0].min(b[0]));
            let hi = points.partition_point(|q| q.x <= a[0].max(b[0]));
            budget = budget.checked_sub(hi - lo)?;
            let mut cuts = vec![];
            for &q in &points[lo..hi] {
                let rel = q.as_dvec3() - start;
                let t = rel.dot(delta) / len;
                // 誤差は辺の長さの約1 ulp。薄板の平行な面を一つにしない。
                if t > 0.
                    && t < 1.
                    && (rel - t * delta).length_squared() <= len * f64::from(f32::EPSILON).powi(2)
                {
                    let mut v: Vertex = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t as f32);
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
        let mut emit = |t: [Vertex; 3]| -> Option<()> {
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
            let center = std::array::from_fn(|i| {
                (rim.iter().map(|v| f64::from(v[i])).sum::<f64>() / rim.len() as f64) as f32
            });
            for (&a, &b) in rim.iter().zip(rim.iter().cycle().skip(1)) {
                emit([center, a, b])?;
            }
        }
    }
    out.iter().flatten().all(|v| v.is_finite()).then_some(out)
}
