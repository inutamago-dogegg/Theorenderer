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
mod shape;
#[cfg(test)]
mod tests;
pub use glb::Model;
pub use gpu::Painter;
type Vertex = [f32; 8];
#[derive(Clone)]
struct Part {
    mesh: Arc<Vec<Vertex>>,
    world: Mat4,
    color: Vec4,
    surface: Vec4,
    image: Option<Arc<image::RgbaImage>>,
    blend: bool,
}
impl Default for Part {
    fn default() -> Self {
        Self {
            mesh: Default::default(),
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
    light: std::sync::OnceLock<Mat4>,
    parts: Vec<(Id, Part)>,
    parents: HashMap<Id, Id>,
    view: Mat4,
    projection: Mat4,
    sun: Vec3,
    power: Vec3,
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
        let get = |id: Id, key: &str| f.values.get(&id.at(key)).map(|r| &r.value);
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
            light: Default::default(),
            parts: vec![],
            parents: HashMap::new(),
            view: Mat4::from_rotation_translation(rot(cam), eye).inverse(),
            projection,
            sun: Vec3::Y,
            power: Vec3::ZERO,
            shadow: false,
            ambient: color(sky, "ambient").truncate() * brightness,
            fog: num(sky, "fog", 0.).max(0.),
            top: color(sky, "top").truncate(),
            horizon: color(sky, "horizon").truncate(),
            warnings: vec![],
        };
        let mut bindings = HashMap::new();
        for a in f.values.keys() {
            let id = a.0;
            if id.0 == Kind::Light && a.1 == "type" && choice(id, "type") == "directional" {
                s.sun = rot(id) * Vec3::Z;
                s.power = color(id, "color").truncate() * num(id, "intensity", 1.);
                s.shadow = get(id, "shadow") != Some(&Value::Bool(false));
            }
            if id.0 == Kind::Binding
                && a.1 == "object"
                && get(id, "detached") != Some(&Value::Bool(true))
                && let Some(o) = link(id, "object")
            {
                bindings.insert(o, id);
            }
        }
        let mut shapes = HashMap::new();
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
            let world = matrix(rows) * Mat4::from_scale(size);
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
                    mesh: shapes
                        .entry(name)
                        .or_insert_with(|| Arc::new(shape::primitive(name)))
                        .clone(),
                    ..Default::default()
                }],
            };
            for mut p in parts {
                p.world = world * p.world;
                if let Some(&b) = bindings.get(&id) {
                    p.color = color(b, "color");
                    p.surface.x = num(b, "roughness", 0.5);
                    p.surface.y = num(b, "metallic", 0.);
                    p.surface.z = num(b, "emission", 0.);
                    if let Some(img) = link(b, "image") {
                        p.image = images
                            .entry(img)
                            .or_insert_with(|| {
                                assets.get(&img).and_then(|bytes| glb::decode(bytes))
                            })
                            .clone();
                        if p.image.is_none() {
                            s.warnings.push(format!("画像 {}", img.1));
                        }
                    }
                }
                if !p.mesh.is_empty() && p.color.w > 0. && p.world.inverse().is_finite() {
                    s.parts.push((id, p))
                }
            }
        }
        Ok(s)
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
        let mut best = 1.;
        let mut hit = None;
        for (id, p) in &self.parts {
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
