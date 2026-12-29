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
/// 画素の範囲。左、上、右、下。
pub(crate) type Area = [u32; 4];
fn meet(a: Area, b: Area) -> Area {
    let (x, y) = (a[0].max(b[0]), a[1].max(b[1]));
    [x, y, a[2].min(b[2]).max(x), a[3].min(b[3]).max(y)]
}
fn join(a: Area, b: Area) -> Area {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}
type Hit = (f32, Option<Vec3>);
/// 範囲の外は、面が無いものとして扱う。
struct Depth {
    area: Area,
    pixels: Vec<Hit>,
}
impl Depth {
    fn at(&self, x: u32, y: u32) -> Hit {
        let [l, t, r, b] = self.area;
        if x < l || y < t || x >= r || y >= b {
            return (1., None);
        }
        self.pixels[((y - t) * (r - l) + x - l) as usize]
    }
}
struct Face {
    points: [Vec3; 3],
    corners: [Vec3; 3],
    weight: [f32; 3],
    local: Mat4,
    own: bool,
}
fn bounds(corners: &[Vec3; 3], (w, h): (u32, u32)) -> Area {
    let [a, b, c] = *corners;
    let lo = a.min(b).min(c);
    let hi = a.max(b).max(c);
    [
        lo.x as u32,
        lo.y as u32,
        (hi.x.ceil() as u32).min(w),
        (hi.y.ceil() as u32).min(h),
    ]
}
// Perspective-correct interpolation of object coordinates.
fn depth(
    scene: &Scene,
    id: Id,
    m: Mat4,
    size: (u32, u32),
    others: bool,
    within: Option<Area>,
) -> Depth {
    let mut faces = vec![];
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
            faces.push(Face {
                points,
                corners: q.map(|p| screen(p, size.0, size.1)),
                weight: q.map(|p| p.w),
                local: part.local,
                own: *obj == id,
            });
        }
    }
    // 範囲があれば、物が映る所だけを調べる。ほかの物は、そこに重なる分だけ描く。
    let area = within.map_or([0, 0, size.0, size.1], |within| {
        faces
            .iter()
            .filter(|f| f.own)
            .map(|f| bounds(&f.corners, size))
            .filter(|a| a[0] < a[2] && a[1] < a[3])
            .reduce(join)
            .map_or([0; 4], |a| meet(a, within))
    });
    let width = (area[2] - area[0]) as usize;
    let rows = (area[3] - area[1]) as usize;
    let mut pixels = vec![(1., None); width * rows];
    if pixels.is_empty() {
        return Depth { area, pixels };
    }
    faces.retain(|f| {
        let a = meet(bounds(&f.corners, size), area);
        a[0] < a[2] && a[1] < a[3]
    });
    // 狭い範囲では、スレッドを作る方が塗るより長く掛かる。
    let bands = std::thread::available_parallelism()
        .map_or(1, |n| n.get().min(8))
        .min(pixels.len() / 32768 + 1);
    let height = rows.div_ceil(bands);
    std::thread::scope(|scope| {
        for (i, band) in pixels.chunks_mut(width * height).enumerate() {
            let top = area[1] + (i * height) as u32;
            let part = [area[0], top, area[2], top + (band.len() / width) as u32];
            let faces = &faces;
            let mut run = move || {
                for f in faces {
                    f.draw(band, part, size, others);
                }
            };
            if rows <= height {
                run()
            } else {
                scope.spawn(run);
            }
        }
    });
    Depth { area, pixels }
}
impl Face {
    fn draw(&self, pixels: &mut [Hit], part: Area, size: (u32, u32), others: bool) {
        let [a, b, c] = self.corners;
        let u = (b - a).truncate();
        let v = (c - a).truncate();
        let area = u.perp_dot(v);
        if area.abs() < 1e-7 {
            return;
        }
        // 元の視点では画素中心から投影点までの深度差を面の傾きで補う。
        let slope = Vec3::new(
            ((b.z - a.z) * v.y - (c.z - a.z) * u.y) / area,
            ((c.z - a.z) * u.x - (b.z - a.z) * v.x) / area,
            0.,
        );
        let [left, top, right, bottom] = meet(bounds(&self.corners, size), part);
        for y in top..bottom {
            for x in left..right {
                let d = glam::Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a.truncate();
                let j = d.perp_dot(v) / area;
                let k = u.perp_dot(d) / area;
                let i = 1. - j - k;
                if i.min(j).min(k) < -1e-5 {
                    continue;
                }
                let z = i * a.z + j * b.z + k * c.z;
                let dst = &mut pixels[((y - part[1]) * (part[2] - part[0]) + x - part[0]) as usize];
                if z >= 0. && z < dst.0 {
                    *dst = (
                        z,
                        self.own.then(|| {
                            if !others {
                                return slope;
                            }
                            let [p, q, r] = self.points;
                            let w = self.weight;
                            let t = Vec3::new(i / w[0], j / w[1], k / w[2]);
                            self.local
                                .transform_point3((p * t.x + q * t.y + r * t.z) / t.element_sum())
                        }),
                    );
                }
            }
        }
    }
}
/// 描いたタイルを囲む範囲。
fn tiled(layer: &theo_core::Layer, (w, h): (u32, u32)) -> Area {
    layer
        .tiles()
        .keys()
        .map(|&k| {
            [
                k as u32 * theo_core::SIDE,
                (k >> 32) as u32 * theo_core::SIDE,
            ]
        })
        .map(|[x, y]| {
            [
                x.min(w),
                y.min(h),
                (x + theo_core::SIDE).min(w),
                (y + theo_core::SIDE).min(h),
            ]
        })
        .reduce(join)
        .unwrap_or([0; 4])
}
/// 色のある画素を囲む範囲。withinの外には色が無いと分かっている。
fn inked(src: &[Pixel], w: u32, within: Area) -> Area {
    let mut area = [u32::MAX, u32::MAX, 0, 0];
    let [l, t, r, b] = within.map(|v| v as usize);
    for y in t..b {
        let row = &src[y * w as usize + l..y * w as usize + r];
        let Some(left) = row.iter().position(|p| p[3] > 0) else {
            continue;
        };
        let right = row.iter().rposition(|p| p[3] > 0).unwrap();
        area = [
            area[0].min((l + left) as u32),
            area[1].min(y as u32),
            area[2].max((l + right) as u32 + 1),
            y as u32 + 1,
        ];
    }
    if area[2] == 0 { [0; 4] } else { area }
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
    let (w, h) = input.project.size();
    Ok(project_in(input, item, src, [0, 0, w, h], None)?.0)
}
fn project_in(
    input: &crate::Input,
    item: &Item,
    src: &[Pixel],
    within: Area,
    prepared: Option<&Scene>,
) -> Result<(Vec<Pixel>, Area)> {
    let (width, height) = input.project.size();
    if src.len() != width as usize * height as usize {
        return Err(Error::other("加筆と作品の大きさが違います。"));
    }
    let all = [0, 0, width, height];
    let mut out = vec![[0; 4]; src.len()];
    if item.values.get("detached") == Some(&Value::Bool(true)) {
        return Ok((out, all));
    }
    let Some(id) = item.link("object") else {
        return Ok((out, all));
    };
    if item.values.contains_key("faceLines") {
        return Ok((lines::draw(input, item, id, out)?, all));
    }
    let Some(old) = saved(item) else {
        return Ok((out, all));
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
        return Ok((out, all));
    };
    if !scene.parts.iter().any(|(obj, _)| *obj == id) {
        return Ok((out, all));
    }
    if let Some(Value::Vec3(v)) = item.values.get("pin") {
        let p = Vec3::from_array(v.map(|x| x as f32)).extend(1.);
        if (now * p).w <= 0. {
            return Ok((out, all));
        }
        let delta = screen(now * p, w, h) - screen(old * p, w, h);
        for (i, px) in src.iter().enumerate().filter(|(_, px)| px[3] > 0) {
            let x = (i as u32 % w) as f32 + delta.x.round();
            let y = (i as u32 / w) as f32 + delta.y.round();
            if x >= 0. && y >= 0. && x < w as f32 && y < h as f32 {
                out[(y as u32 * w + x as u32) as usize] = *px
            }
        }
        return Ok((out, all));
    }
    let ink = inked(src, w, within);
    if now == old {
        let hit = depth(scene, id, now, size, true, Some(ink));
        let [l, t, r, b] = hit.area;
        for y in t..b {
            for x in l..r {
                if hit.at(x, y).1.is_some() {
                    let i = (y * w + x) as usize;
                    out[i] = src[i]
                }
            }
        }
        return Ok((out, hit.area));
    }
    let original = depth(scene, id, old, size, false, Some(ink));
    // 描いた所に掛かる面が、今どこに映るかだけを調べる。
    let mut within: Option<Area> = None;
    for (_, part) in scene.parts.iter().filter(|(obj, _)| *obj == id) {
        for tri in part.mesh.as_chunks::<3>().0 {
            let seen = |view: Mat4| {
                let q = tri.map(|v| view * part.local * Vec3::from_slice(&v).extend(1.));
                q.iter()
                    .all(|p| p.w > 0.)
                    .then(|| bounds(&q.map(|p| screen(p, w, h)), size))
            };
            let Some(from) = seen(old) else { continue };
            // 面の端で隣の画素に掛かる分を足す。
            let near = meet(
                [
                    from[0].saturating_sub(1),
                    from[1].saturating_sub(1),
                    from[2] + 1,
                    from[3] + 1,
                ],
                ink,
            );
            if near[0] >= near[2] || near[1] >= near[3] {
                continue;
            }
            let Some(a) = seen(now).filter(|a| a[0] < a[2] && a[1] < a[3]) else {
                continue;
            };
            within = Some(within.map_or(a, |b| join(a, b)));
        }
    }
    let Some(within) = within else {
        return Ok((out, all));
    };
    let current = depth(scene, id, now, size, true, Some(within));
    let [l, t, r, b] = current.area;
    for y in t..b {
        for x in l..r {
            let (_, Some(point)) = current.at(x, y) else {
                continue;
            };
            let q = old * point.extend(1.);
            if q.w <= 0. {
                continue;
            }
            let a = screen(q, w, h);
            if a.x < 0. || a.y < 0. {
                continue;
            }
            let (z, Some(slope)) = original.at(a.x as u32, a.y as u32) else {
                continue;
            };
            let expected = z + slope.x * (a.x.fract() - 0.5) + slope.y * (a.y.fract() - 0.5);
            if (a.z - expected).abs() < 0.00002 {
                out[(y * w + x) as usize] = src[(a.y as u32 * w + a.x as u32) as usize]
            }
        }
    }
    Ok((out, current.area))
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
