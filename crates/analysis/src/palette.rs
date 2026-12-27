use super::*;
#[derive(Default, Clone, Copy)]
struct Bin {
    sum: Lab,
    weight: f32,
}
impl Bin {
    fn add(&mut self, c: Lab, w: f32) {
        self.weight += w;
        for (v, x) in self.sum.iter_mut().zip(c) {
            *v += x * w
        }
    }
    fn center(self) -> Lab {
        self.sum.map(|x| x / self.weight)
    }
}
fn nearest(c: Lab, seeds: &[Lab]) -> (usize, f32) {
    let mut best = (0, f32::MAX);
    for (j, &s) in seeds.iter().enumerate() {
        let d = distance(c, s);
        if d < best.1 {
            best = (j, d)
        }
    }
    best
}
// 固定した格子の重心で反復し、頻度と距離の積で種を選ぶ。走査順による乱数を使わない。
fn cluster(
    g: &Grid,
    ids: impl Iterator<Item = usize> + Clone,
    k: usize,
    total: f64,
    cancel: &dyn Fn() -> bool,
) -> Measure<(Vec<Swatch>, Vec<usize>)> {
    let mut bins = vec![Bin::default(); 33 * 33 * 33];
    for i in ids.clone() {
        if i % 4096 == 0 {
            check(cancel)?
        }
        let p = g.p[i];
        let [l, a, b] = p.color;
        let key = |x: f32| ((x * 32.).round() as usize).min(32);
        bins[(key(l) * 33 + key(a + 0.5)) * 33 + key(b + 0.5)].add(p.color, p.a)
    }
    let samples: Vec<_> = bins
        .into_iter()
        .filter(|b| b.weight > 0.)
        .map(|b| (b.center(), b.weight))
        .collect();
    let mut seeds = vec![];
    while seeds.len() < k {
        let mut score = 0.;
        let mut next = None;
        for &(c, w) in &samples {
            let d = if seeds.is_empty() {
                1.
            } else {
                nearest(c, &seeds).1
            };
            if d > 0.045 && d * d * w > score {
                score = d * d * w;
                next = Some(c)
            }
        }
        if let Some(c) = next {
            seeds.push(c)
        } else {
            break;
        }
    }
    for _ in 0..10 {
        check(cancel)?;
        let mut sums = vec![Bin::default(); seeds.len()];
        for &(c, w) in &samples {
            sums[nearest(c, &seeds).0].add(c, w)
        }
        let mut change = 0f32;
        for (s, b) in seeds.iter_mut().zip(sums) {
            if b.weight > 0. {
                change = change.max(distance(*s, b.center()));
                *s = b.center()
            }
        }
        if change < 0.0005 {
            break;
        }
    }
    let mut labels = vec![usize::MAX; g.p.len()];
    let mut groups = vec![([0f64; 3], [0f64; 3], 0f64); seeds.len()];
    for i in ids.clone() {
        if i % 4096 == 0 {
            check(cancel)?
        }
        let p = g.p[i];
        let j = nearest(p.color, &seeds).0;
        labels[i] = j;
        let (lab, rgb, weight) = &mut groups[j];
        *weight += p.a as f64;
        for d in 0..3 {
            lab[d] += p.color[d] as f64 * p.a as f64;
            rgb[d] += p.rgb[d] as f64 * p.a as f64
        }
    }
    let mut order: Vec<_> = (0..groups.len()).filter(|&j| groups[j].2 > 0.).collect();
    order.sort_by(|&a, &b| groups[b].2.total_cmp(&groups[a].2));
    let mut remap = vec![0; groups.len()];
    let mut colors = vec![];
    for j in order {
        remap[j] = colors.len();
        let (lab, rgb, area) = groups[j];
        colors.push(Swatch {
            lab: lab.map(|v| (v / area) as f32),
            rgb: rgb.map(|v| (v / area) as f32),
            area,
            fraction: (area / total) as f32,
            mask: vec![false; labels.len()],
        })
    }
    for i in ids {
        labels[i] = remap[labels[i]];
        colors[labels[i]].mask[i] = true
    }
    Ok((colors, labels))
}
pub(super) struct Palette {
    pub main: Vec<Swatch>,
    pub edges: Measure<Vec<Boundary>>,
}
pub(super) fn measure(g: &Grid, total: f64, cancel: &dyn Fn() -> bool) -> Measure<Palette> {
    let (main, labels) = cluster(
        g,
        (0..g.p.len()).filter(|&i| g.p[i].a > 0.),
        8,
        total,
        cancel,
    )?;
    let mut edges: Vec<_> = (0..64)
        .map(|i| Boundary {
            pair: [i / 8, i % 8],
            length: 0.,
            delta: 0.,
            points: vec![],
        })
        .collect();
    for (i, &a) in labels.iter().enumerate() {
        if i % 4096 == 0 {
            check(cancel)?
        }
        if a == usize::MAX {
            continue;
        }
        let x = i % g.w;
        let y = i / g.w;
        for (j, axis) in [(i + 1, 0), (i + g.w, 1)] {
            if j >= labels.len() || (axis == 0 && x + 1 == g.w) {
                continue;
            }
            let b = labels[j];
            if b == usize::MAX || a == b {
                continue;
            }
            let edge = &mut edges[a.min(b) * 8 + a.max(b)];
            edge.delta = distance(main[a].lab, main[b].lab);
            let mut q = g.center(i);
            q[axis] = (([x, y][axis] + 1) * g.step) as f32;
            edge.points.push(q);
            edge.length += g.step.min(g.original[1 - axis] - [x, y][1 - axis] * g.step) as f32
        }
    }
    edges.retain(|e| e.length > 0.);
    edges.sort_by(|a, b| (b.delta * b.length).total_cmp(&(a.delta * a.length)));
    Ok(Palette {
        main,
        edges: if edges.is_empty() {
            Err(NoContour)
        } else {
            Ok(edges)
        },
    })
}
pub(super) fn accents(
    g: &Grid,
    accent: &[usize],
    total: f64,
    cancel: &dyn Fn() -> bool,
) -> Measure<Vec<Swatch>> {
    if accent.is_empty() {
        return Err(NoContrast);
    }
    let mut accents = cluster(g, accent.iter().copied(), 4, total, cancel)?.0;
    accents.retain(|s| s.fraction <= 0.05);
    if accents.is_empty() {
        Err(NoContrast)
    } else {
        Ok(accents)
    }
}
