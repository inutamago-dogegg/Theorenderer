//! 評価した舞台を描き、同じ三角形で選択する。右手系、上はY、カメラの前は-Z。
use glam::{EulerRot, Mat4, Quat, Vec3, Vec4};
use std::{
    collections::HashMap,
    io::{Error, Result},
    sync::Arc,
};
use theo_core::{Frame, Id, Kind, Value};
mod glb;
mod gpu;
mod lighting;
mod shape;
#[cfg(test)]
mod tests;
pub use glb::Model;
pub use gpu::Painter;
type Vertex = [f32; 8];
#[derive(Clone)]
struct Lamp {
    dir: Vec3,
    pos: Vec3,
    power: Vec3,
    kind: u32,
    range: f32,
    cone: f32,
    soft: f32,
    shadow: bool,
}
#[derive(Clone)]
struct Part {
    bounds: (Vec3, Vec3),
    maps: [Option<Arc<image::RgbaImage>>; 4],
    uv: Vec4,
    flat: bool,
    glow: Vec3,
    mesh: Arc<Vec<Vertex>>,
    local: Mat4,
    world: Mat4,
    color: Vec4,
    surface: Vec4,
    image: Option<Arc<image::RgbaImage>>,
    blend: bool,
}
impl Default for Part {
    fn default() -> Self {
        Self {
            bounds: Default::default(),
            maps: Default::default(),
            uv: Vec4::new(1., 1., 0., 0.),
            flat: false,
            glow: Vec3::ZERO,
            mesh: Default::default(),
            local: Mat4::IDENTITY,
            world: Mat4::IDENTITY,
            color: Vec4::ONE,
            surface: Vec4::new(0.6, 0., 0., 0.),
            image: None,
            blend: false,
        }
    }
}
impl Part {
    fn points(&self) -> impl Iterator<Item = Vec3> + '_ {
        self.mesh
            .iter()
            .map(|p| self.world.transform_point3(Vec3::from_slice(p)))
    }
    fn transparent(&self) -> bool {
        self.blend || self.color.w < 1.
    }
}
pub struct Scene {
    lights: Vec<Lamp>,
    tone: bool,
    parts: Vec<(Id, Part)>,
    parents: HashMap<Id, Id>,
    view: Mat4,
    projection: Mat4,

    shadow: bool,
    ambient: Vec3,
    fog: f32,
    top: Vec3,
    horizon: Vec3,
    pub warnings: Vec<String>,
}
fn matrix(rows: [[f64; 4]; 4]) -> Mat4 {
    Mat4::from_cols_array_2d(&rows.map(|r| r.map(|v| v as f32))).transpose()
}
impl Scene {
    /// 画像の寸法は描画時と同じものを渡す。素材のバイト列は作品側から受け取る。
    pub fn from_frame(
        f: &Frame,
        width: u32,
        height: u32,
        assets: &HashMap<Id, Vec<u8>>,
    ) -> Result<Self> {
        Self::from_frame_with(f, width, height, assets, &HashMap::new())
    }
    /// 作品を書き換えず、評価した値に描画用の指定を重ねる。材質は割当IDで指定する。
    pub fn from_frame_with(
        f: &Frame,
        width: u32,
        height: u32,
        assets: &HashMap<Id, Vec<u8>>,
        settings: &HashMap<theo_core::Addr, Value>,
    ) -> Result<Self> {
        let get = |id: Id, key: &str| {
            let addr = id.at(key);
            settings
                .get(&addr)
                .or_else(|| f.values.get(&addr).map(|r| &r.value))
        };
        let link = |id, key: &str| get(id, key).and_then(Value::id);
        let num = |id, key: &str, default: f32| {
            get(id, key)
                .and_then(|v| v.number().ok())
                .map_or(default, |x| x as f32)
        };
        let color = |id, key: &str| match get(id, key) {
            Some(Value::Color(c)) => Vec4::from_array(c.map(|x| x as f32)),
            _ => Vec4::ONE,
        };
        let choice = |id, key: &str| match get(id, key) {
            Some(Value::Choice(c)) => c.as_str(),
            _ => "",
        };
        let rot = |id| {
            let [x, y, z] =
                ["rotation.x", "rotation.y", "rotation.z"].map(|k| num(id, k, 0.).to_radians());
            Quat::from_euler(EulerRot::ZYX, z, y, x)
        };
        let cam =
            link(f.stage, "camera").ok_or_else(|| Error::other("舞台にカメラがありません"))?;
        let eye =
            Vec3::from_array(["position.x", "position.y", "position.z"].map(|k| num(cam, k, 0.)));
        let near = num(cam, "near", 0.01);
        let far = num(cam, "far", 1000.);
        if width == 0 || height == 0 || near <= 0. || far <= near {
            return Err(Error::other("画像の寸法か撮影範囲を確認してください"));
        }
        let aspect = width as f32 / height as f32;
        let projection = if choice(cam, "projection") == "orthographic" {
            let w = num(cam, "width", 10.) / 2.;
            Mat4::orthographic_rh(-w, w, -w / aspect, w / aspect, near, far)
        } else {
            Mat4::perspective_rh(num(cam, "fov", 45.).to_radians(), aspect, near, far)
        };
        let sky = link(f.stage, "sky").unwrap_or(Id(Kind::Sky, 0));
        let brightness = num(sky, "brightness", 1.);
        let mut s = Self {
            lights: vec![],
            tone: choice(f.stage, "toneMap") == "smooth",
            parts: vec![],
            parents: HashMap::new(),
            view: Mat4::from_rotation_translation(rot(cam), eye).inverse(),
            projection,

            shadow: true,
            ambient: color(sky, "ambient").truncate() * brightness,
            fog: num(sky, "fog", 0.).max(0.),
            top: color(sky, "top").truncate(),
            horizon: color(sky, "horizon").truncate(),
            warnings: vec![],
        };
        let mut bindings = HashMap::new();
        for a in f.values.keys() {
            let id = a.0;
            if id.0 == Kind::Light
                && a.1 == "type"
                && get(id, "visible") != Some(&Value::Bool(false))
            {
                let kind = match choice(id, "type") {
                    "directional" => 0,
                    "point" => 1,
                    "spot" => 2,
                    _ => continue,
                };
                s.lights.push(Lamp {
                    kind,
                    dir: rot(id) * Vec3::Z,
                    pos: Vec3::from_array(
                        ["position.x", "position.y", "position.z"].map(|k| num(id, k, 0.)),
                    ),
                    power: color(id, "color").truncate() * num(id, "intensity", 1.),
                    range: num(id, "range", 10.).max(0.01),
                    cone: (num(id, "angle", 45.).clamp(1., 175.) * 0.5).to_radians(),
                    soft: num(id, "softness", 1.).clamp(0., 4.),
                    shadow: get(id, "shadow") != Some(&Value::Bool(false)),
                });
            }
            if id.0 == Kind::Binding
                && a.1 == "object"
                && get(id, "detached") != Some(&Value::Bool(true))
                && let Some(o) = link(id, "object")
            {
                bindings.insert(o, id);
            }
        }
        static SHAPES: std::sync::LazyLock<HashMap<&str, Arc<Vec<Vertex>>>> =
            std::sync::LazyLock::new(|| {
                ["sphere", "box", "plane", "cylinder", "cone", "torus"]
                    .map(|k| (k, Arc::new(shape::primitive(k))))
                    .into()
            });
        let mut bounds = HashMap::new();
        let mut models = HashMap::new();
        let mut images = HashMap::new();
        for (&id, &rows) in &f.transforms {
            if let Some(p) = link(id, "parent") {
                s.parents.insert(id, p);
            }
            let mut cursor = Some(id);
            while let Some(p) = cursor {
                if get(p, "visible") == Some(&Value::Bool(false)) {
                    break;
                }
                cursor = link(p, "parent");
            }
            if cursor.is_some() {
                continue;
            }
            let name = choice(id, "shape");
            let size = match get(id, "size") {
                Some(Value::Vec3(v)) => Vec3::from_array(v.map(|x| x as f32)),
                _ => Vec3::ONE,
            };
            let world = matrix(rows);
            let parts = match name {
                "group" | "" => continue,
                "glb" => {
                    let Some(asset) = link(id, "model") else {
                        continue;
                    };
                    let model = models.entry(asset).or_insert_with(|| {
                        let model = Model::read(
                            assets.get(&asset).map_or(&[][..], Vec::as_slice),
                            0,
                            f.time.seconds() as f32,
                        );
                        s.warnings.extend(model.warnings.clone());
                        model
                    });
                    model.parts.clone()
                }
                _ => vec![Part {
                    mesh: SHAPES.get(name).cloned().unwrap_or_default(),
                    ..Default::default()
                }],
            };
            for mut p in parts {
                p.local = Mat4::from_scale(size) * p.world;
                p.world = world * p.local;
                if let Some(&b) = bindings.get(&id) {
                    p.color = color(b, "color");
                    p.surface.x = num(b, "roughness", 0.5);
                    p.surface.y = num(b, "metallic", 0.);
                    p.surface.z = num(b, "emission", 0.);
                    p.flat = choice(b, "shading") == "flat";
                    p.uv = Vec4::new(
                        num(b, "repeat.x", 1.),
                        num(b, "repeat.y", 1.),
                        num(b, "offset.x", 0.),
                        num(b, "offset.y", 0.),
                    );
                    p.glow = p.color.truncate() * p.surface.z;
                    for (slot, key) in std::iter::once(&mut p.image).chain(p.maps.iter_mut()).zip([
                        "image",
                        "normalImage",
                        "metallicRoughnessImage",
                        "emissiveImage",
                        "occlusionImage",
                    ]) {
                        if let Some(img) = link(b, key) {
                            *slot = images
                                .entry(img)
                                .or_insert_with(|| {
                                    assets.get(&img).and_then(|bytes| glb::decode(bytes))
                                })
                                .clone();
                            if slot.is_none() {
                                s.warnings.push(format!("画像 {}", img.1));
                            }
                        }
                    }
                }
                if !p.mesh.is_empty() && p.color.w > 0. && p.world.inverse().is_finite() {
                    p.bounds = *bounds.entry(Arc::as_ptr(&p.mesh)).or_insert_with(|| {
                        p.mesh.iter().map(|v| Vec3::from_slice(v)).fold(
                            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
                            |(a, b), v| (a.min(v), b.max(v)),
                        )
                    });
                    s.parts.push((id, p))
                }
            }
        }
        Ok(s)
    }
    /// 物体の位置・回転・倍率だけを編集したとき、親から受け継いだ変換も更新する。
    /// 形、寸法、表示、材質、カメラ、光、GLBの時刻が変わる場合は from_frame で再評価する。
    pub fn update_transforms(&mut self, frame: &Frame) -> Result<()> {
        let transform =
            |(id, p): &(Id, Part)| frame.transforms.get(id).map(|rows| matrix(*rows) * p.local);
        if !self
            .parts
            .iter()
            .all(|part| transform(part).is_some_and(|m| m.inverse().is_finite()))
        {
            return Err(Error::other("舞台を再評価してください"));
        }
        for part in &mut self.parts {
            part.1.world = transform(part).unwrap();
        }
        Ok(())
    }
    /// 組なら子孫を含むワールド座標の最小点と最大点。
    pub fn bounds(&self, id: Id) -> Option<(Vec3, Vec3)> {
        self.parts
            .iter()
            .filter(|(o, _)| {
                std::iter::successors(Some(*o), |x| self.parents.get(x).copied()).any(|x| x == id)
            })
            .flat_map(|(_, p)| p.points())
            .map(|x| (x, x))
            .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
    }
    /// 左上を (0,0)、右下を (1,1) とした画面座標。
    pub fn pick(&self, x: f32, y: f32) -> Option<Id> {
        if !(0.0..=1.).contains(&x) || !(0.0..=1.).contains(&y) {
            return None;
        }
        let inv = (self.projection * self.view).inverse();
        let at = |z| inv.project_point3(Vec3::new(x * 2. - 1., 1. - y * 2., z));
        let start = at(0.);
        let delta = at(1.) - start;
        let mut best = 1f32;
        let mut hit = None;
        for (id, p) in &self.parts {
            let inv = p.world.inverse();
            let a = inv.transform_point3(start);
            let d = inv.transform_vector3(delta);
            let mut near = 0f32;
            let mut far = best;
            for j in 0..3 {
                let lo = p.bounds.0[j] - a[j];
                let hi = p.bounds.1[j] - a[j];
                if d[j] == 0. {
                    if lo > 0. || hi < 0. {
                        far = -1.;
                    }
                } else {
                    let (u, v) = (lo / d[j], hi / d[j]);
                    near = near.max(u.min(v));
                    far = far.min(u.max(v));
                }
            }
            if near > far {
                continue;
            }
            for tri in p.mesh.as_chunks::<3>().0 {
                let point = |i: usize| p.world.transform_point3(Vec3::from_slice(&tri[i]));
                let a = point(0);
                let b = point(1) - a;
                let c = point(2) - a;
                let h = delta.cross(c);
                let det = b.dot(h);
                if det.abs() < 1e-9 {
                    continue;
                }
                let q = start - a;
                let u = q.dot(h) / det;
                let v = delta.dot(q.cross(b)) / det;
                let t = c.dot(q.cross(b)) / det;
                if u >= 0. && v >= 0. && u + v <= 1. && t >= 0. && t < best {
                    best = t;
                    hit = Some(*id)
                }
            }
        }
        hit
    }
}
