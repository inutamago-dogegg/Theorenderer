use super::*;
use glam::Mat3;
use theo_core::Layer;

pub fn owner<'a>(p: &'a Project, mut l: &'a Layer) -> Option<&'a Layer> {
    for _ in 0..p.layers().len() {
        if l.values.contains_key("followRest")
            || (l.values.contains_key("followView")
                && l.values.get("follow").and_then(Value::id).is_some())
        {
            return Some(l);
        }
        l = p.layer(l.parent?).ok()?;
    }
    None
}

pub fn center(p: &Project, l: &Layer) -> [f64; 2] {
    use theo_core::Content;
    let (w, h) = p.size();
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    let mut include = |pt: [f64; 2]| {
        for i in 0..2 {
            min[i] = min[i].min(pt[i]);
            max[i] = max[i].max(pt[i]);
        }
    };
    for item in p.layers_in(l.stage) {
        if item.id != l.id && item.parent != Some(l.uid()) {
            continue;
        }
        match &item.content {
            Content::Vector(lines) => {
                for line in lines {
                    for pt in &line.points {
                        include(pt.xy)
                    }
                }
            }
            Content::Raster => {
                for (&k, t) in item.tiles() {
                    let side = crate::SIDE;
                    for (i, pixel) in t.as_slice().iter().enumerate() {
                        if pixel[3] != 0 {
                            include([
                                (k as u32 * side + i as u32 % side) as f64 + 0.5,
                                ((k >> 32) as u32 * side + i as u32 / side) as f64 + 0.5,
                            ]);
                        }
                    }
                }
            }
            Content::Image | Content::Text | Content::Shape => {
                include(crate::lettering::origin(&item.values, p.size()))
            }
            _ => {}
        }
    }
    if min[0].is_finite() {
        std::array::from_fn(|i| (min[i] + max[i]) * 0.5)
    } else {
        [w as f64 / 2., h as f64 / 2.]
    }
}

fn frozen_matrix(l: &Layer) -> Option<Mat3> {
    let Value::Points(r) = l.values.get("followRest")? else {
        return None;
    };
    (r.len() == 9).then(|| Mat3::from_cols_array(&std::array::from_fn(|i| r[i][0] as f32)))
}
pub fn source_point(p: &Project, l: &Layer, xy: [f64; 2]) -> [f64; 2] {
    if let Some(map) = owner(p, l).and_then(frozen_matrix)
        && map.determinant() != 0.
    {
        let v = map.inverse() * Vec3::new(xy[0] as f32, xy[1] as f32, 1.);
        if v.z > 0. {
            return [f64::from(v.x / v.z), f64::from(v.y / v.z)];
        }
    }
    xy
}

pub fn hit(p: &Project, l: &Layer, xy: [f64; 2]) -> bool {
    use theo_core::Content;
    if !l.visible
        || owner(p, l)
            .is_some_and(|target| target.values.get("follow").and_then(Value::id).is_some())
    {
        return false;
    }
    let xy = if l.content == Content::Folder {
        xy
    } else {
        source_point(p, l, xy)
    };
    match &l.content {
        Content::Raster => l.screen_pixel(p.size(), xy[0] as u32, xy[1] as u32)[3] != 0,
        Content::Vector(lines) => theo_core::drawing::pixel(lines, xy)[3] != 0,
        Content::Folder => p
            .layers_in(l.stage)
            .any(|item| item.parent == Some(l.uid()) && hit(p, item, xy)),
        Content::Text | Content::Image | Content::Shape => {
            let at = crate::lettering::origin(&l.values, p.size());
            let n = |k: &str, d: f64| l.values.get(k).and_then(|v| v.number().ok()).unwrap_or(d);
            let size = n("size", 32.);
            let count = match l.values.get("text") {
                Some(Value::Text(s)) => s.chars().count() as f64,
                _ => 1.,
            };
            (xy[0] - at[0]).abs() <= n("width", size * count)
                && (xy[1] - at[1]).abs() <= n("height", size)
        }
        Content::Scene3D => false,
    }
}

struct Plane {
    map: Mat3,
    z: Vec3,
    outside: bool,
}

// 絵の画素座標から投影後の (x*w, y*w, w) へ。板では奥行きも画素ごとに変わる。
fn plane(s: &Scene, f: &Frame, l: &Layer, size: (u32, u32)) -> Option<Plane> {
    let v = &l.values;
    let id = v.get("follow")?.id()?;
    let Value::Vec3(point) = v.get("followPoint")? else {
        return None;
    };
    let Value::Vec2(origin) = v.get("followOrigin")? else {
        return None;
    };
    let Value::Points(view) = v.get("followView")? else {
        return None;
    };
    let a: [f64; 16] = view.as_flattened().try_into().ok()?;
    let old = Mat4::from_cols_array(&a.map(|x| x as f32));
    let now = transform(s, f, id)?;
    let p = Vec3::from_array(point.map(|x| x as f32)).extend(1.);
    let start = old * p;
    let q = now * p;
    if q.w <= 0. || start.w <= 0. {
        return None;
    }
    let (w, h) = (size.0 as f32, size.1 as f32);
    let center = screen(q, size.0, size.1);
    let edge = v.get("followEdge") == Some(&Value::Bool(true));
    let outside = center.x < 0. || center.y < 0. || center.x >= w || center.y >= h;
    let delta = if edge {
        center.clamp(Vec3::new(0.5, 0.5, 0.), Vec3::new(w - 0.5, h - 0.5, 1.)) - center
    } else {
        Vec3::ZERO
    };
    let mode = match v.get("followFacing") {
        Some(Value::Choice(m)) => m.as_str(),
        _ => "screen",
    };
    let (dx, dy) = if mode == "board" {
        let change = now * old.inverse();
        (
            change * Vec4::X * (2. * start.w / w),
            change * Vec4::Y * (-2. * start.w / h),
        )
    } else {
        let scale = if mode == "camera" { start.w } else { q.w };
        (Vec4::X * (2. * scale / w), Vec4::Y * (-2. * scale / h))
    };
    let base = q - dx * origin[0] as f32 - dy * origin[1] as f32;
    let pixel = |r: Vec4| {
        Vec3::new(
            (r.x + r.w) * w * 0.5 + delta.x * r.w,
            (r.w - r.y) * h * 0.5 + delta.y * r.w,
            r.w,
        )
    };
    let map = Mat3::from_cols(pixel(dx), pixel(dy), pixel(base));
    map.is_finite().then_some(Plane {
        map,
        z: Vec3::new(dx.z, dy.z, base.z),
        outside: outside && !edge,
    })
}

pub fn freeze(s: &Scene, f: &Frame, l: &Layer, size: (u32, u32)) -> Option<Value> {
    let m = plane(s, f, l, size)?.map;
    Some(Value::Points(
        m.to_cols_array()
            .into_iter()
            .map(|x| [f64::from(x), 0.])
            .collect(),
    ))
}

type DepthSample = (f32, Option<Vec3>);

pub struct Projection {
    map: Mat3,
    inv: Mat3,
    z: Vec3,
    size: (u32, u32),
    depths: Option<Vec<DepthSample>>,
    attached: bool,
}

impl Projection {
    pub fn attached(&self) -> bool {
        self.attached
    }
    pub fn screen(&self, xy: [f64; 2]) -> [f64; 2] {
        Self::point(self.map, xy)
    }
    pub fn local(&self, xy: [f64; 2]) -> [f64; 2] {
        Self::point(self.inv, xy)
    }
    fn point(m: Mat3, [x, y]: [f64; 2]) -> [f64; 2] {
        if m == Mat3::IDENTITY {
            return [x, y];
        }
        let v = m * Vec3::new(x as f32, y as f32, 1.);
        [f64::from(v.x / v.z), f64::from(v.y / v.z)]
    }
    fn exposed(&self, t: Vec3, i: usize) -> bool {
        t.z > 0.
            && !self
                .depths
                .as_ref()
                .is_some_and(|d| d[i].0 + 0.00002 < self.z.dot(t))
    }
    fn sample(&self, i: usize) -> Option<Vec3> {
        let w = self.size.0;
        let t = self.inv * Vec3::new((i as u32 % w) as f32 + 0.5, (i as u32 / w) as f32 + 0.5, 1.);
        self.exposed(t, i).then(|| t / t.z)
    }
    pub fn visible(&self, [x, y]: [f64; 2]) -> bool {
        if !self.attached {
            return true;
        }
        let (w, h) = self.size;
        if !(x >= 0. && y >= 0. && x < w as f64 && y < h as f64) {
            return false;
        }
        let (x, y) = (x as u32, y as u32);
        self.sample((y * w + x) as usize)
            .is_some_and(|v| v.x >= 0. && v.y >= 0. && v.x < w as f32 && v.y < h as f32)
    }
}

pub fn projection(p: &Project, l: &Layer) -> Option<Projection> {
    let child = l;
    let Some(l) = owner(p, l) else {
        return Some(Projection {
            map: Mat3::IDENTITY,
            inv: Mat3::IDENTITY,
            z: Vec3::ZERO,
            size: p.size(),
            depths: None,
            attached: false,
        });
    };
    let mut cache = theo_core::Cache::default();
    let frame = theo_core::evaluate(p, l.stage, p.workspace.time.into(), &mut cache).ok()?;
    if p.layer_opacity(frame, child).ok()? == 0 {
        return None;
    }
    projected(p, frame, l).ok()?
}

fn projected(p: &Project, frame: &Frame, l: &Layer) -> Result<Option<Projection>> {
    let size = p.size();
    let mut depths = None;
    let v = &l.values;
    let (map, z) = if let Some(id) = v.get("follow").and_then(Value::id) {
        let s = scene(p, frame)?;
        let Some(a) = plane(&s, frame, l, size) else {
            return Ok(None);
        };
        if a.outside || !s.parts.iter().any(|(obj, _)| *obj == id) {
            return Ok(None);
        }
        if v.get("followHide") == Some(&Value::Bool(true))
            && let Some(m) = transform(&s, frame, id)
        {
            depths = Some(depth(&s, id, m, size, true));
        }
        (a.map, a.z)
    } else if let Some(m) = frozen_matrix(l) {
        (m, Vec3::ZERO)
    } else {
        return Ok(None);
    };
    if map.determinant() == 0. {
        return Ok(None);
    }
    let inv = map.inverse();
    if !inv.is_finite() {
        return Ok(None);
    }
    Ok(Some(Projection {
        map,
        inv,
        z,
        size,
        depths,
        attached: true,
    }))
}

pub(crate) fn warp(input: &crate::Input, src: &[Pixel]) -> Result<Option<Vec<Pixel>>> {
    let Some(l) = input.layer.and_then(|l| owner(input.project, l)) else {
        return Ok(None);
    };
    let size = input.project.size();
    let (w, h) = size;
    let mut out = vec![[0; 4]; src.len()];
    let Some(projection) = projected(input.project, input.frame, l)? else {
        return Ok(Some(out));
    };
    for (i, dst) in out.iter_mut().enumerate() {
        let Some(xy) = projection.sample(i) else {
            continue;
        };
        if xy.x >= 0. && xy.y >= 0. && xy.x < w as f32 && xy.y < h as f32 {
            *dst = src[(xy.y as u32 * w + xy.x as u32) as usize];
        }
    }
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use theo_core::{Cache, Editor, FIRST, Op, evaluate};
    fn pinned_box() -> Editor {
        let mut editor = Editor::new(Project::new("箱".into(), 100, 100).unwrap());
        let camera = Id(Kind::Camera, 1);
        let object = Id(Kind::Object, 1);
        let layer = editor.project().layers()[0].uid();
        editor
            .manual(vec![
                Op::Create(Item::new(camera, Some(FIRST)).with("position.z", Value::Number(4.))),
                Op::Set(FIRST.at("camera"), Value::Ref(Some(camera))),
                Op::Create(
                    Item::new(object, Some(FIRST))
                        .with("shape", Value::Choice("box".into()))
                        .with("size", Value::Vec3([2.; 3])),
                ),
            ])
            .unwrap();
        let mut cache = Cache::default();
        let p = editor.project();
        let frame = evaluate(p, FIRST, 0.0.into(), &mut cache).unwrap();
        let s = scene(p, frame).unwrap();
        editor
            .manual(vec![
                Op::Set(layer.at("follow"), Value::Ref(Some(object))),
                Op::Set(
                    layer.at("followPoint"),
                    pin(&s, frame, object, (100, 100), [50, 50]).unwrap(),
                ),
                Op::Set(layer.at("followOrigin"), Value::Vec2([50.5, 50.5])),
                Op::Set(layer.at("followView"), capture(&s, frame, object).unwrap()),
            ])
            .unwrap();
        editor
    }

    #[test]
    fn projected_corners_match_drawn_pixels_halfway_through_motion() {
        let mut editor = pinned_box();
        let object = Id(Kind::Object, 1);
        let camera = Id(Kind::Camera, 1);
        let layer = editor.project().layers()[0].uid();
        for (addr, start, end) in [
            (object.at("position.x"), 0., 0.4),
            (object.at("rotation.y"), 0., 24.),
            (camera.at("position.z"), 4., 5.),
        ] {
            editor
                .manual(vec![
                    Op::PutKey(theo_core::Key::new(
                        0,
                        addr.clone(),
                        0.0.into(),
                        Value::Number(start),
                    )),
                    Op::PutKey(theo_core::Key::new(0, addr, 1.0.into(), Value::Number(end))),
                ])
                .unwrap();
        }
        editor.workspace().time = 0.5;
        for facing in ["screen", "camera", "board"] {
            editor
                .manual(vec![Op::Set(
                    layer.at("followFacing"),
                    Value::Choice(facing.into()),
                )])
                .unwrap();
            let p = editor.project();
            let l = p.layer(layer).unwrap();
            let view = projection(p, l).unwrap();
            let mut cache = Cache::default();
            let frame = evaluate(p, FIRST, 0.5.into(), &mut cache).unwrap();
            let corners = [[36, 38], [64, 38], [64, 62], [36, 62]];
            let mut src = vec![[0; 4]; 10000];
            for (n, [x, y]) in corners.into_iter().enumerate() {
                for row in y - 1..=y + 1 {
                    src[row * 100 + x - 1..=row * 100 + x + 1].fill([n as u8 + 1, 0, 0, 255]);
                }
            }
            let pixels = warp(
                &crate::Input {
                    draft: false,
                    project: p,
                    frame,
                    layer: Some(l),
                },
                &src,
            )
            .unwrap()
            .unwrap();
            for (n, [x, y]) in corners.into_iter().enumerate() {
                let [u, v] = view.screen([x as f64 + 0.5, y as f64 + 0.5]);
                assert_eq!(
                    pixels[v as usize * 100 + u as usize][0],
                    n as u8 + 1,
                    "{facing}"
                );
            }
        }
    }

    #[test]
    fn mark_tracks_box_and_camera_then_stays_where_released() {
        let mut editor = pinned_box();
        let camera = Id(Kind::Camera, 1);
        let object = Id(Kind::Object, 1);
        let layer = editor.project().layers()[0].uid();
        let mut cache = Cache::default();
        let draw = |p: &Project| {
            let mut c = Cache::default();
            let frame = evaluate(p, FIRST, 0.0.into(), &mut c).unwrap();
            let mut src = vec![[0; 4]; 10000];
            for y in 46..55 {
                src[y * 100 + 46..y * 100 + 55].fill([255; 4])
            }
            warp(
                &crate::Input {
                    draft: false,
                    project: p,
                    frame,
                    layer: Some(p.layer(layer).unwrap()),
                },
                &src,
            )
            .unwrap()
            .unwrap()
        };
        let first = draw(editor.project());
        assert_eq!(first[5050], [255; 4]);
        editor
            .manual(vec![Op::Set(object.at("rotation.y"), Value::Number(180.))])
            .unwrap();
        let back = draw(editor.project());
        assert!(back.iter().any(|c| c[3] != 0));
        editor
            .manual(vec![Op::Set(layer.at("followHide"), Value::Bool(true))])
            .unwrap();
        assert!(draw(editor.project()).iter().all(|c| c[3] == 0));
        let p = editor.project();
        assert!(projection(p, p.layer(layer).unwrap()).is_none_or(|m| !m.visible([50.5, 50.5])));
        editor.undo();
        editor.undo();
        editor
            .manual(vec![Op::Set(object.at("position.x"), Value::Number(0.4))])
            .unwrap();
        let moved = draw(editor.project());
        assert_ne!(first, moved);
        editor
            .manual(vec![Op::Set(camera.at("position.z"), Value::Number(7.))])
            .unwrap();
        let far = draw(editor.project());
        assert_ne!(far, moved);
        let count = |pixels: &[Pixel]| pixels.iter().filter(|c| c[3] != 0).count();
        assert_eq!(count(&far), 81);
        editor
            .manual(vec![Op::Set(
                layer.at("followFacing"),
                Value::Choice("camera".into()),
            )])
            .unwrap();
        let small = draw(editor.project());
        assert!(count(&small) > 0 && count(&small) < 81);
        let p = editor.project();
        let frame = evaluate(p, FIRST, 0.0.into(), &mut cache).unwrap();
        let rest = freeze(
            &scene(p, frame).unwrap(),
            frame,
            p.layer(layer).unwrap(),
            p.size(),
        )
        .unwrap();
        editor
            .manual(vec![
                Op::Set(layer.at("followRest"), rest),
                Op::Set(layer.at("follow"), Value::Ref(None)),
            ])
            .unwrap();
        assert_eq!(draw(editor.project()), small);
        editor
            .manual(vec![Op::Set(object.at("position.x"), Value::Number(-1.))])
            .unwrap();
        assert_eq!(draw(editor.project()), small);
        editor.undo();
        editor.undo();
        editor
            .manual(vec![Op::Set(object.at("position.x"), Value::Number(12.))])
            .unwrap();
        assert_eq!(count(&draw(editor.project())), 0);
        let p = editor.project();
        assert!(projection(p, p.layer(layer).unwrap()).is_none());
        editor
            .manual(vec![Op::Set(layer.at("followEdge"), Value::Bool(true))])
            .unwrap();
        let edge = draw(editor.project());
        assert!((0..100).any(|y| edge[y * 100 + 99][3] != 0));
    }
}
