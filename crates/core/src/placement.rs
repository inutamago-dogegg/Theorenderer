//! 列の先頭を動かしても、生成元の原点から数えた場所は変えない。
mod outline;
use crate::{Frame, Id, Kind, Value};
pub use outline::Outline;
use std::{collections::BTreeMap, f64::consts::TAU};

#[derive(Clone, Debug, PartialEq)]
pub struct CopyPose {
    pub slot: i64,
    pub offset: [f64; 3],
    pub angle: f64,
    pub scale: f64,
    pub alpha: f64,
    pub delay: f64,
    pub color: Option<[f64; 4]>,
}
pub fn value<'a>(f: &'a Frame, id: Id, name: &str) -> Option<&'a Value> {
    f.values.get(&id.at(name)).map(|r| &r.value)
}
pub fn number(f: &Frame, id: Id, name: &str) -> f64 {
    value(f, id, name)
        .and_then(|v| v.number().ok())
        .unwrap_or_default()
}
pub fn generator(f: &Frame, source: Id) -> Option<Id> {
    value(f, source, "pattern")?.id()
}
pub fn fixes(f: &Frame, node: Id) -> BTreeMap<i64, Id> {
    f.values
        .iter()
        .filter_map(|(a, v)| {
            if a.0.0 == Kind::Node
                && a.1 == "element"
                && let Value::Element(owner, key) = &v.value
                && *owner == node
            {
                return Some((key.parse().ok()?, a.0));
            }
            None
        })
        .collect()
}
pub fn point_poses(f: &Frame, layer: &crate::Layer) -> Vec<CopyPose> {
    let crate::Content::Vector(lines) = &layer.content else {
        return vec![];
    };
    let changes = fixes(f, layer.uid());
    lines
        .iter()
        .flat_map(|line| line.points.iter().map(move |p| (p, line.ink.color)))
        .enumerate()
        .map(|(i, (p, c))| {
            let slot = i as i64;
            let mut pose = adjusted(
                f,
                changes.get(&slot).copied(),
                slot,
                [p.xy[0], p.xy[1], 0.],
                0.,
            );
            pose.color.get_or_insert(c.map(|v| f64::from(v) / 255.));
            pose
        })
        .collect()
}
fn adjusted(
    f: &Frame,
    fix: Option<Id>,
    slot: i64,
    mut offset: [f64; 3],
    mut angle: f64,
) -> CopyPose {
    let mut color = None;

    let (mut scale, mut alpha, mut delay) = (1., 1., 0.);
    if let Some(id) = fix {
        let sample = |k: &str| f.point_values.get(&id.at(k)).or_else(|| value(f, id, k));
        let n = |k: &str| sample(k).and_then(|v| v.number().ok()).unwrap_or_default();
        angle += n("copyTurn").to_radians();
        scale = (n("copyScale") / 100.).clamp(0., 10.);
        alpha = (n("copyAlpha") / 100.).clamp(0., 1.);
        delay = number(f, id, "copyDelay");
        for (v, k) in offset.iter_mut().zip(["shiftX", "shiftY", "lift"]) {
            *v += n(k)
        }
        if value(f, id, "tinted") == Some(&Value::Bool(true))
            && let Some(Value::Color(c)) = sample("color")
        {
            color = Some(*c)
        }
    }
    CopyPose {
        slot,
        offset,
        angle,
        scale,
        alpha,
        delay,
        color,
    }
}
pub fn poses(f: &Frame, node: Id) -> Vec<CopyPose> {
    let count = number(f, node, "copies").round().clamp(1., 10000.) as i64;
    layout_poses(f, node, count, None)
}

pub fn text_unit(f: &Frame, node: Id) -> Option<&str> {
    match value(f, node, "textUnit") {
        Some(Value::Choice(unit)) if matches!(unit.as_str(), "letter" | "word" | "line") => {
            Some(unit)
        }
        _ => None,
    }
}

pub fn text_poses(f: &Frame, node: Id, count: usize, min_step: f64) -> Vec<CopyPose> {
    layout_poses(f, node, count.min(4096) as i64, Some(min_step))
}

fn layout_poses(f: &Frame, node: Id, count: i64, min_step: Option<f64>) -> Vec<CopyPose> {
    let n = |k| number(f, node, k);
    let start = match value(f, node, "first") {
        _ if min_step.is_some() => 0,
        Some(Value::Int(x)) => (*x).clamp(-1000000000, 1000000000),
        _ => 0,
    };
    let step = min_step.map_or_else(|| n("spacing"), |min| n("spacing").max(min));
    let bend = n("bend").to_radians();
    let cols = n("columns").round().max(1.) as i64;
    let layout = match value(f, node, "layout") {
        Some(Value::Choice(x)) => x.as_str(),
        _ => "curve",
    };
    let surface = (layout == "surface").then_some(node).and_then(|node| {
        if value(f, node, "wholeSurface") == Some(&Value::Bool(true)) {
            return None;
        }
        let source = generator(f, value(f, node, "scatterFace")?.id()?)?;
        let shape = f.outlines.get(&source)?;
        if shape.faces.is_empty() {
            return None;
        }
        let mut total = 0.;
        let areas = shape
            .faces
            .iter()
            .map(|face| {
                let [[x, y], [u, v], [a, b]] = face.map(|j| shape.points[j]);
                total += ((u - x) * (b - y) - (v - y) * (a - x)).abs();
                total
            })
            .collect::<Vec<_>>();
        let height = if matches!(value(f,source,"form"), Some(Value::Choice(s)) if s == "solid") {
            number(f, source, "length")
        } else {
            0.
        };
        Some((shape, areas, total, height, number(f, source, "thickness")))
    });
    let changes = fixes(f, node);
    let follow = value(f, node, "followPath") == Some(&Value::Bool(true));
    let seed = match value(f, node, "seed") {
        Some(Value::Int(x)) => *x as u64,
        _ => 0,
    };
    let spread =
        if layout == "surface" && value(f, node, "wholeSurface") == Some(&Value::Bool(true)) {
            0.
        } else {
            n("spread")
        };
    let turn = n("turn").to_radians();
    (start..start + count)
        .map(|slot| {
            let t = slot as f64;
            let (x, y, a) = match layout {
                "surface" => (0., 0., 0.),
                "grid" => (
                    slot.rem_euclid(cols) as f64 * step,
                    slot.div_euclid(cols) as f64 * step,
                    0.,
                ),
                "circle" => {
                    let a = TAU * t / count as f64;
                    let radius = step * count as f64 / TAU;
                    (radius * a.cos(), radius * a.sin(), a + TAU / 4.)
                }
                _ if bend.abs() > 1e-8 => {
                    let a = bend * t;
                    (step * a.sin() / bend, step * (1. - a.cos()) / bend, a)
                }
                _ => (step * t, 0., 0.),
            };
            let mut state = (slot as u64) ^ seed ^ node.1.rotate_left(32);
            let mut random = || {
                state = state.wrapping_add(0x9e3779b97f4a7c15);
                let mut z = state;
                z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
                z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
                (z ^ (z >> 31)) as f64 / u64::MAX as f64
            };
            let offset = if let Some((shape, areas, total, height, radius)) = &surface {
                let pick = random() * total;
                let i = areas
                    .partition_point(|area| *area < pick)
                    .min(areas.len() - 1);
                let [a, b, c] = shape.faces[i].map(|k| shape.points[k]);
                let t = random().sqrt();
                let u = random();
                let point =
                    |k: usize| (a[k] * (1. - t) + (b[k] * (1. - u) + c[k] * u) * t) * radius;
                [point(0), point(1), *height]
            } else {
                let mut jitter = || (random() - 0.5) * 2. * spread;
                [x + jitter(), y + jitter(), 0.]
            };
            adjusted(
                f,
                changes.get(&slot).copied(),
                slot,
                offset,
                turn + if follow { a } else { 0. },
            )
        })
        .collect()
}

#[cfg(test)]
mod tests;
