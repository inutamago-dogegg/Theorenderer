use crate::{Content, Item, Line, Project, Value};

type Point = [f64; 2];

#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    pub points: Vec<Point>,
    pub faces: Vec<[usize; 3]>,
}

fn turn([x, y]: Point, [u, v]: Point, [a, b]: Point) -> f64 {
    (u - x) * (b - y) - (v - y) * (a - x)
}

impl Outline {
    pub(crate) fn linked(p: &Project, item: &Item) -> Option<Self> {
        let layer = p.layer(item.link("outlineLayer")?).ok()?;
        let Content::Vector(lines) = &layer.content else {
            return None;
        };
        let Value::Text(key) = item.values.get("outlineLine")? else {
            return None;
        };
        let id = key.parse::<u64>().ok()?;
        Self::from_line(lines.iter().find(|l| l.id == id)?)
    }

    pub fn from_line(line: &Line) -> Option<Self> {
        if !line.closed || line.points.len() > 256 {
            return None;
        }
        let mut points = crate::drawing::flatten(line);
        points.pop();
        if points.len() > 256 {
            return None;
        }
        Self::new(points.iter().map(|p| p.xy).collect())
    }

    pub fn new(mut points: Vec<Point>) -> Option<Self> {
        if !(3..=256).contains(&points.len()) {
            return None;
        }
        let mut lo = points[0];
        let mut hi = lo;
        for p in &points {
            for i in 0..2 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        let span = (hi[0] - lo[0]).max(hi[1] - lo[1]);
        if !span.is_finite() || span <= 0. {
            return None;
        }
        for p in &mut points {
            for i in 0..2 {
                p[i] = (2. * (p[i] - lo[i]) - (hi[i] - lo[i])) / span;
            }
        }
        points.dedup();
        if points.first() == points.last() {
            points.pop();
        }
        let n = points.len();
        if n < 3 {
            return None;
        }
        let mut area = 0.;
        for i in 0..n {
            let a = points[i];
            let b = points[(i + 1) % n];
            area += turn([0., 0.], a, b);
            for j in i + 2..n {
                if i == 0 && j + 1 == n {
                    continue;
                }
                let c = points[j];
                let d = points[(j + 1) % n];
                if (0..2)
                    .any(|k| a[k].max(b[k]) < c[k].min(d[k]) || c[k].max(d[k]) < a[k].min(b[k]))
                {
                    continue;
                }
                if turn(a, b, c) * turn(a, b, d) <= 0. && turn(c, d, a) * turn(c, d, b) <= 0. {
                    return None;
                }
            }
        }
        if area.abs() < 1e-9 {
            return None;
        }
        if area < 0. {
            points.reverse();
        }
        let mut ring: Vec<_> = (0..n).collect();
        let mut faces = Vec::with_capacity(n - 2);
        while ring.len() >= 3 {
            let len = ring.len();
            let (i, face) = (0..len).find_map(|i| {
                let face = [ring[(i + len - 1) % len], ring[i], ring[(i + 1) % len]];
                let [a, b, c] = face.map(|k| points[k]);
                if turn(a, b, c) <= 1e-9 {
                    return None;
                }
                (!ring.iter().any(|&k| {
                    let p = points[k];
                    !face.contains(&k)
                        && turn(a, b, p) >= 0.
                        && turn(b, c, p) >= 0.
                        && turn(c, a, p) >= 0.
                }))
                .then_some((i, face))
            })?;
            faces.push(face);
            ring.remove(i);
        }
        Some(Self { points, faces })
    }
}
