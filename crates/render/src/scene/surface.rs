//! 描いた視点と現在の視点の両方で手前の面だけを使う。UVは参照しない。
use super::*;
pub mod follow;
pub mod lines;
pub(crate) mod material;
use theo_core::{Item, Pixel, Project};
pub fn scene(p: &Project, f: &Frame) -> Result<Scene> {
    use std::io::Read;
    let mut files = HashMap::new();
    for (a, v) in &f.values {
        if matches!(a.0.0, Kind::Object | Kind::Binding)
            && let Some(id @ Id(Kind::Asset, _)) = v.value.id()
            && let std::collections::hash_map::Entry::Vacant(entry) = files.entry(id)
        {
            let mut bytes = vec![];
            p.asset_file(id)
                .map_err(Error::other)?
                .open_verified()?
                .read_to_end(&mut bytes)?;
            entry.insert(Arc::new(bytes));
        }
    }
    let (w, h) = p.size();
    Scene::from_frame(f, w, h, &files)
}
fn transform(scene: &Scene, f: &Frame, id: Id) -> Option<Mat4> {
    Some(scene.view_projection() * matrix(*f.transforms.get(&id)?))
}
pub fn capture(scene: &Scene, f: &Frame, id: Id) -> Option<Value> {
    let m = transform(scene, f, id)?;
    Some(Value::Points(
        m.to_cols_array()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|v| v.map(f64::from))
            .collect(),
    ))
}
fn saved(item: &Item) -> Option<Mat4> {
    let Value::Points(v) = item.values.get("view")? else {
        return None;
    };
    let data: [f64; 16] = v.as_flattened().try_into().ok()?;
    Some(Mat4::from_cols_array(&data.map(|x| x as f32)))
}
fn screen(v: Vec4, w: u32, h: u32) -> Vec3 {
    let n = v.truncate() / v.w;
    Vec3::new(
        (1. + n.x) * 0.5 * w as f32,
        (1. - n.y) * 0.5 * h as f32,
        n.z,
    )
}
// Perspective-correct interpolation of object coordinates.
fn depth(
    scene: &Scene,
    id: Id,
    m: Mat4,
    size: (u32, u32),
    others: bool,
) -> Vec<(f32, Option<Vec3>)> {
    let (w, h) = size;
    let mut pixels = vec![(1., None); w as usize * h as usize];
    for (obj, part) in &scene.parts {
        if *obj != id && !others {
            continue;
        }
        let clip = if *obj == id {
            m * part.local
        } else {
            scene.view_projection() * part.world
        };
        for tri in part.mesh.as_chunks::<3>().0 {
            let points = tri.map(|v| Vec3::from_slice(&v));
            let q = points.map(|p| clip * p.extend(1.));
            if q.iter().any(|p| p.w <= 0.) {
                continue;
            }
            let [a, b, c] = q.map(|p| screen(p, w, h));
            let lo = a.min(b).min(c);
            let hi = a.max(b).max(c);
            let u = (b - a).truncate();
            let v = (c - a).truncate();
            let area = u.perp_dot(v);
            if area.abs() < 1e-7 {
                continue;
            }
            // 元の視点では画素中心から投影点までの深度差を面の傾きで補う。
            let slope = Vec3::new(
                ((b.z - a.z) * v.y - (c.z - a.z) * u.y) / area,
                ((c.z - a.z) * u.x - (b.z - a.z) * v.x) / area,
                0.,
            );
            for y in lo.y as u32..(hi.y.ceil() as u32).min(h) {
                for x in lo.x as u32..(hi.x.ceil() as u32).min(w) {
                    let d = glam::Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a.truncate();
                    let j = d.perp_dot(v) / area;
                    let k = u.perp_dot(d) / area;
                    let i = 1. - j - k;
                    if i.min(j).min(k) < -1e-5 {
                        continue;
                    }
                    let z = i * a.z + j * b.z + k * c.z;
                    let dst = &mut pixels[(y * w + x) as usize];
                    if z >= 0. && z < dst.0 {
                        *dst = (
                            z,
                            (*obj == id).then(|| {
                                if !others {
                                    return slope;
                                }
                                let t = Vec3::new(i / q[0].w, j / q[1].w, k / q[2].w);
                                part.local.transform_point3(
                                    (points[0] * t.x + points[1] * t.y + points[2] * t.z)
                                        / t.element_sum(),
                                )
                            }),
                        );
                    }
                }
            }
        }
    }
    pixels
}
pub fn pin(scene: &Scene, f: &Frame, id: Id, size: (u32, u32), xy: [u32; 2]) -> Option<Value> {
    let [x, y] = xy;
    if x >= size.0 || y >= size.1 {
        return None;
    }
    transform(scene, f, id)?;
    let (hit, p) = scene.pick_point(
        (x as f32 + 0.5) / size.0 as f32,
        (y as f32 + 0.5) / size.1 as f32,
        &[],
    )?;
    if hit != id {
        return None;
    }
    Some(Value::Vec3(p.to_array().map(f64::from)))
}
pub fn project(input: &crate::Input, item: &Item, src: &[Pixel]) -> Result<Vec<Pixel>> {
    project_in(input, item, src, None)
}
fn project_in(
    input: &crate::Input,
    item: &Item,
    src: &[Pixel],
    prepared: Option<&Scene>,
) -> Result<Vec<Pixel>> {
    let (width, height) = input.project.size();
    if src.len() != width as usize * height as usize {
        return Err(Error::other("加筆と作品の大きさが違います。"));
    }
    let mut out = vec![[0; 4]; src.len()];
    if item.values.get("detached") == Some(&Value::Bool(true)) {
        return Ok(out);
    }
    let Some(id) = item.link("object") else {
        return Ok(out);
    };
    if item.values.contains_key("faceLines") {
        return lines::draw(input, item, id, out);
    }
    let Some(old) = saved(item) else {
        return Ok(out);
    };
    let size = input.project.size();
    let (w, h) = size;
    let loaded;
    let scene = match prepared {
        Some(s) => s,
        None => {
            loaded = scene(input.project, input.frame)?;
            &loaded
        }
    };
    let Some(now) = transform(scene, input.frame, id) else {
        return Ok(out);
    };
    if !scene.parts.iter().any(|(obj, _)| *obj == id) {
        return Ok(out);
    }
    if let Some(Value::Vec3(v)) = item.values.get("pin") {
        let p = Vec3::from_array(v.map(|x| x as f32)).extend(1.);
        if (now * p).w <= 0. {
            return Ok(out);
        }
        let delta = screen(now * p, w, h) - screen(old * p, w, h);
        for (i, px) in src.iter().enumerate().filter(|(_, px)| px[3] > 0) {
            let x = (i as u32 % w) as f32 + delta.x.round();
            let y = (i as u32 / w) as f32 + delta.y.round();
            if x >= 0. && y >= 0. && x < w as f32 && y < h as f32 {
                out[(y as u32 * w + x as u32) as usize] = *px
            }
        }
        return Ok(out);
    }
    if now == old {
        for ((dst, px), (_, hit)) in out
            .iter_mut()
            .zip(src)
            .zip(depth(scene, id, now, size, true))
        {
            if hit.is_some() {
                *dst = *px
            }
        }
        return Ok(out);
    }
    let original = depth(scene, id, old, size, false);
    for (dst, (_, point)) in out.iter_mut().zip(depth(scene, id, now, size, true)) {
        let Some(point) = point else { continue };
        let q = old * point.extend(1.);
        if q.w <= 0. {
            continue;
        }
        let a = screen(q, w, h);
        if a.x < 0. || a.y < 0. || a.x >= w as f32 || a.y >= h as f32 {
            continue;
        }
        let i = (a.y as u32 * w + a.x as u32) as usize;
        let (z, Some(slope)) = original[i] else {
            continue;
        };
        let expected = z + slope.x * (a.x.fract() - 0.5) + slope.y * (a.y.fract() - 0.5);
        if (a.z - expected).abs() < 0.00002 {
            *dst = src[i]
        }
    }
    Ok(out)
}

/// 付け直す時、最初に選んだ画素を新しい面の指定点に合わせる。
pub fn align(view: &mut Value, origin: [f64; 2], xy: [f64; 2], size: (u32, u32)) {
    if let Value::Points(v) = view {
        for column in v.as_chunks_mut::<2>().0 {
            let w = column[1][1];
            column[0][0] += 2. * (origin[0] - xy[0]) * w / size.0 as f64;
            column[0][1] -= 2. * (origin[1] - xy[1]) * w / size.1 as f64;
        }
    }
}
pub fn same_view(p: &Project, item: &Item) -> bool {
    let mut cache = theo_core::Cache::default();
    let Ok(f) = theo_core::evaluate(p, p.selected_stage(), p.workspace.time.into(), &mut cache)
    else {
        return false;
    };
    let Some(id) = item.link("object") else {
        return false;
    };
    let Ok(scene) = scene(p, f) else { return false };
    let Some(mut view) = capture(&scene, f, id) else {
        return false;
    };
    if let (Some(Value::Vec2(a)), Some(Value::Vec2(b))) =
        (item.values.get("origin"), item.values.get("placed"))
    {
        align(&mut view, *a, *b, p.size());
    }
    item.values.get("view") == Some(&view)
}

#[cfg(test)]
mod tests {
    use super::*;
    use theo_core::{Cache, Editor, FIRST, Op, evaluate};
    #[test]
    fn drawing_box_front_back_and_pin() {
        let mut e = Editor::new(Project::new("面".into(), 100, 100).unwrap());
        let cam = Id(Kind::Camera, 1);
        let id = Id(Kind::Object, 1);
        e.manual(vec![
            Op::Create(Item::new(cam, Some(FIRST)).with("position.z", Value::Number(4.))),
            Op::Set(FIRST.at("camera"), Value::Ref(Some(cam))),
            Op::Create(
                Item::new(id, Some(FIRST))
                    .with("shape", Value::Choice("box".into()))
                    .with("size", Value::Vec3([2.; 3])),
            ),
        ])
        .unwrap();
        let mut cache = Cache::default();
        let f = evaluate(e.project(), FIRST, 0.0.into(), &mut cache).unwrap();
        let s = scene(e.project(), f).unwrap();
        let mut ink = Item::new(Id(Kind::Paint, 1), Some(FIRST))
            .with("object", Value::Ref(Some(id)))
            .with("view", capture(&s, f, id).unwrap());
        let point = pin(&s, f, id, (100, 100), [50, 50]).unwrap();
        let mut src = vec![[0; 4]; 10000];
        src[5050] = [255; 4];
        let render = |p: &Project, item: &Item| {
            let mut cache = Cache::default();
            let frame = evaluate(p, FIRST, 0.0.into(), &mut cache).unwrap();
            project(
                &crate::Input {
                    draft: false,
                    project: p,
                    frame,
                    layer: None,
                },
                item,
                &src,
            )
            .unwrap()
        };
        assert_eq!(render(e.project(), &ink)[5050], [255; 4]);
        e.manual(vec![Op::Set(id.at("rotation.y"), Value::Number(25.))])
            .unwrap();
        let tilted = evaluate(e.project(), FIRST, 0.0.into(), &mut cache).unwrap();
        let tilted_scene = scene(e.project(), tilted).unwrap();
        let angled = ink
            .clone()
            .with("view", capture(&tilted_scene, tilted, id).unwrap());
        e.manual(vec![Op::Set(id.at("position.x"), Value::Number(0.08))])
            .unwrap();
        let shifted = render(e.project(), &angled);
        assert!(shifted[5051..5100].contains(&[255; 4]));
        e.manual(vec![Op::Set(id.at("position.x"), Value::Number(0.))])
            .unwrap();
        e.manual(vec![Op::Set(id.at("rotation.y"), Value::Number(180.))])
            .unwrap();
        assert!(render(e.project(), &ink).iter().all(|px| px[3] == 0));
        ink = ink.with("pin", point);
        e.manual(vec![Op::Set(id.at("position.x"), Value::Number(0.5))])
            .unwrap();
        let moved = render(e.project(), &ink);
        assert!(
            moved
                .iter()
                .enumerate()
                .any(|(i, px)| i % 100 > 50 && px[3] > 0)
        );
    }
}
