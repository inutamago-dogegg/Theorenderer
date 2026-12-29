//! 評価したキャンバスを描き、同じ三角形で選択する。右手系、上はY、カメラの前は-Z。
use glam::{EulerRot, Mat4, Quat, Vec3, Vec4};
use std::{
    collections::HashMap,
    io::{Error, Result},
    sync::Arc,
};
use theo_core::{Frame, Id, Kind, Value};
pub mod coast;
mod glb;
pub fn check_environment(bytes: &[u8], hdr: bool) -> Result<()> {
    if hdr && image::guess_format(bytes).ok() != Some(image::ImageFormat::Hdr) {
        return Err(Error::other(
            "HDR画像の先頭を読み取れません。別の画像を選んでください。",
        ));
    }
    glb::read_image(bytes).map(|_| ())
}
#[derive(Clone)]
struct Environment {
    pixels: Arc<image::Rgb32FImage>,
    rotation: f32,
    brightness: f32,
}
fn environment(bytes: &[u8], rotation: f32, brightness: f32) -> Result<Environment> {
    use sha2::{Digest, Sha256};
    type Cached = ([u8; 32], Arc<image::Rgb32FImage>);
    thread_local! {
        static LAST: std::cell::RefCell<Option<Cached>> = const {std::cell::RefCell::new(None)};
    }
    let hash: [u8; 32] = Sha256::digest(bytes).into();
    let rotation = rotation / 360.;
    let brightness = brightness.max(0.);
    if let Some(pixels) = LAST.with_borrow(|slot| {
        slot.as_ref()
            .filter(|(key, _)| key == &hash)
            .map(|(_, p)| p.clone())
    }) {
        return Ok(Environment {
            pixels,
            rotation,
            brightness,
        });
    }
    let image = glb::read_image(bytes)?;
    let linear = matches!(image, image::DynamicImage::ImageRgb32F(_));
    let mut pixels = image.into_rgb32f();
    for c in pixels.iter_mut() {
        *c = if !c.is_finite() {
            0.
        } else if linear {
            c.clamp(0., 65504.)
        } else if *c <= 0.04045 {
            *c / 12.92
        } else {
            ((*c + 0.055) / 1.055).powf(2.4)
        };
    }
    let pixels = Arc::new(pixels);
    LAST.set(Some((hash, pixels.clone())));
    Ok(Environment {
        pixels,
        rotation,
        brightness,
    })
}
mod gpu;
mod lighting;
mod modeling;
mod preview;
pub use preview::{PreviewScene, StopShape, with_preview};
pub mod procedural;
mod shape;
pub mod surface;
#[cfg(test)]
mod tests;
pub use glb::mix::{BoneMatch, inspect_motion};
pub use glb::{Model, ModelInfo};
pub fn valid_image(bytes: &[u8]) -> bool {
    glb::decode(bytes).is_some()
}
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
    piece: usize,
    source_faces: usize,
    slot: i64,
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
            piece: 0,
            source_faces: 0,
            slot: 0,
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
#[derive(Clone)]
pub struct Scene {
    window: Option<(Id, Vec4, Vec4)>,
    lights: Vec<Lamp>,
    tone: bool,
    illustrated: bool,
    parts: Vec<(Id, Part)>,
    parents: HashMap<Id, Id>,
    view: Mat4,
    projection: Mat4,

    shadow: bool,
    ambient: Vec3,
    fog: f32,
    top: Vec3,
    horizon: Vec3,
    environment: Option<Environment>,
    clear_sky: bool,
    missing_faces: HashMap<Id, String>,
    pub warnings: Vec<String>,
    pub motions: HashMap<Id, ModelInfo>,
}
fn matrix(rows: [[f64; 4]; 4]) -> Mat4 {
    Mat4::from_cols_array_2d(&rows.map(|r| r.map(|v| v as f32))).transpose()
}
fn camera_matrices(
    f: &Frame,
    width: u32,
    height: u32,
    settings: &HashMap<theo_core::Addr, Value>,
) -> Result<(Mat4, Mat4)> {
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
        link(f.stage, "camera").ok_or_else(|| Error::other("キャンバスにカメラがありません"))?;
    let eye = Vec3::from_array(["position.x", "position.y", "position.z"].map(|k| num(cam, k, 0.)));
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
    Ok((
        Mat4::from_rotation_translation(rot(cam), eye).inverse(),
        projection,
    ))
}
pub fn arranged_poses(f: &Frame, id: Id, node: Id) -> Vec<theo_core::placement::CopyPose> {
    use theo_core::placement::{generator, poses, value};
    let mut result = poses(f, node);
    if !matches!(value(f,node,"layout"), Some(Value::Choice(layout)) if layout == "surface") {
        return result;
    }
    let Some(source) = value(f, node, "scatterFace").and_then(Value::id) else {
        return result;
    };
    if value(f, node, "wholeSurface") == Some(&Value::Bool(true)) {
        return result;
    }
    let Some(face) = generator(f, source) else {
        return result;
    };
    let (Some(dest), Some(origin)) = (f.transforms.get(&id), f.transforms.get(&source)) else {
        return result;
    };
    let to_local = matrix(*dest).inverse() * matrix(*origin);
    if !to_local.is_finite() {
        return result;
    }
    let bases = poses(f, face);
    if bases.is_empty() {
        return result;
    }
    let fixes = theo_core::placement::fixes(f, node);
    for pose in &mut result {
        let base = &bases[pose.slot.rem_euclid(bases.len() as i64) as usize];
        let [x, z, y] = base.offset.map(|v| v as f32);
        let shift = fixes.get(&pose.slot).map_or([0.; 3], |&fix| {
            ["shiftX", "shiftY", "lift"].map(|key| theo_core::placement::number(f, fix, key))
        });
        let [u, w, v] = std::array::from_fn(|i| (pose.offset[i] - shift[i]) as f32);
        let point = Vec3::new(x, y, z)
            + Quat::from_rotation_y(-base.angle as f32) * Vec3::new(u, v, w) * base.scale as f32;
        let p = to_local.transform_point3(point);
        pose.offset = [
            p.x as f64 + shift[0],
            p.z as f64 + shift[1],
            p.y as f64 + shift[2],
        ];
    }
    result
}

pub fn projection_for(f: &Frame, id: Id, w: u32, h: u32) -> Option<Mat4> {
    let world = matrix(*f.transforms.get(&id)?);
    let (view, proj) = camera_matrices(f, w, h, &HashMap::new()).ok()?;
    Some(proj * view * world)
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
        let (view, projection) = camera_matrices(f, width, height, settings)?;
        let sky = link(f.stage, "sky").unwrap_or(Id(Kind::Sky, 0));
        let brightness = num(sky, "brightness", 1.);
        let mut s = Self {
            window: None,
            lights: vec![],
            illustrated: get(f.stage, "illustrated") == Some(&Value::Bool(true)),
            tone: choice(f.stage, "toneMap") == "smooth",
            parts: vec![],
            parents: HashMap::new(),
            view,
            projection,

            shadow: true,
            environment: link(sky, "image")
                .and_then(|id| assets.get(&id))
                .map(|bytes| environment(bytes, num(sky, "rotation", 0.), brightness))
                .transpose()?,
            clear_sky: get(f.stage, "clearSky") == Some(&Value::Bool(true)),
            ambient: color(sky, "ambient").truncate() * brightness,
            fog: num(sky, "fog", 0.).max(0.),
            top: color(sky, "top").truncate(),
            horizon: color(sky, "horizon").truncate(),
            missing_faces: HashMap::new(),
            warnings: vec![],
            motions: HashMap::new(),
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
            if name == "coast"
                && matches!(get(id,"part"),Some(Value::Text(key)) if key=="写真枠")
                && get(id, "duotone") == Some(&Value::Bool(true))
            {
                s.window = Some((id, color(id, "dark"), color(id, "bright")));
            }
            let node = theo_core::placement::generator(f, id);
            let poses = node.map(|n| arranged_poses(f, id, n));
            let generated = node.and_then(|n| procedural::geometry(f, n));
            let parts = match (generated, name) {
                (Some(g), _) => vec![Part {
                    color: Vec4::new(0.13, 0.24, 0.32, 1.),
                    ..g.part()
                }],
                (_, "coast") => {
                    let key = match get(id, "part") {
                        Some(Value::Text(key)) => key.as_str(),
                        _ => "",
                    };
                    let parts = coast::parts(key, num(id, "detail", 1.).clamp(0.1, 2.));
                    if parts.is_empty() {
                        return Err(Error::other(format!(
                            "物体 {} の形「{key}」が見つかりません。作品は変更していません。形を選び直してください。",
                            id.1
                        )));
                    }
                    parts
                }
                (_, "group" | "") => continue,
                (_, "glb") => {
                    let Some(asset) = link(id, "model") else {
                        return Err(Error::other(format!(
                            "物体 {} にモデルがありません。作品は変更していません。GLBを選んでください。",
                            id.1
                        )));
                    };
                    let clip = num(id, "motionClip", 0.).round() as usize;
                    let hold = num(id, "motionHold", -1.);
                    let time = if hold >= 0. {
                        hold
                    } else {
                        (f.time.seconds() as f32 - num(id, "motionStart", 0.)).max(0.)
                    };
                    let morph = get(id, "useMorph") == Some(&Value::Bool(true));
                    let bytes = assets.get(&asset).map_or(&[][..], Vec::as_slice);
                    let mixed;
                    let model = if let Some(mix) = f.motion_mixes.get(&id) {
                        mixed = Model::mixed(bytes, mix, f, clip, time, morph)?;
                        s.warnings.extend(mixed.warnings.clone());
                        &mixed
                    } else {
                        models
                            .entry((asset, clip, time.to_bits(), morph))
                            .or_insert_with(|| {
                                let model = if morph {
                                    Model::morphed(bytes, clip, time)
                                } else {
                                    Model::cached(bytes, clip, time)
                                };
                                s.warnings.extend(model.warnings.clone());
                                model
                            })
                    };
                    s.motions.insert(
                        id,
                        ModelInfo {
                            clips: model.clips.clone(),
                            warnings: model.warnings.clone(),
                        },
                    );
                    if model.parts.is_empty() {
                        return Err(Error::other(format!(
                            "モデル {} を読み込めません。作品は変更していません。GLBを確認してください。",
                            asset.1
                        )));
                    }
                    model.parts.clone()
                }
                (_, "box") if num(id, "cornerRadius", 0.) > 0. => vec![Part {
                    mesh: Arc::new(shape::rounded_box(num(id, "cornerRadius", 0.) * 0.01)),
                    ..Default::default()
                }],
                _ => vec![Part {
                    mesh: SHAPES.get(name).cloned().unwrap_or_default(),
                    ..Default::default()
                }],
            };
            let push = node.filter(|&n| {
                if modeling::valid_selection(f, n, &parts) {
                    return true;
                }
                let message = format!(
                    "「面を押し出す」（箱{}）で選んだ面が見つかりません。面を選び直してください。",
                    n.1
                );
                s.missing_faces.insert(n, message.clone());
                s.warnings.push(message);
                false
            });
            for (piece, mut p) in parts.into_iter().enumerate() {
                p.piece = piece;
                p.source_faces = p.mesh.len() / 3;
                if let Some(n) = push {
                    modeling::extrude(f, n, &mut p);
                }
                p.local = Mat4::from_scale(size) * p.world;
                p.world = world * p.local;
                if let Some(&b) = bindings.get(&id) {
                    if name == "coast" {
                        p.color *= color(b, "color")
                    } else {
                        p.color = color(b, "color")
                    }
                    p.surface.x = num(b, "roughness", 0.5);
                    p.surface.y = num(b, "metallic", 0.);
                    let emission = num(b, "emission", 0.);
                    p.flat = choice(b, "shading") == "flat";
                    p.uv = Vec4::new(
                        num(b, "repeat.x", 1.),
                        num(b, "repeat.y", 1.),
                        num(b, "offset.x", 0.),
                        num(b, "offset.y", 0.),
                    );
                    p.glow = p.color.truncate() * emission;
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
                            if key == "image"
                                && slot
                                    .as_ref()
                                    .is_some_and(|img| img.pixels().any(|pixel| pixel[3] != 255))
                            {
                                p.blend = true;
                            }
                            if slot.is_none() {
                                return Err(Error::other(format!(
                                    "材質の画像 {} を読み込めません。作品は変更していません。画像を確認してください。",
                                    img.1
                                )));
                            }
                        }
                    }
                }

                if !p.mesh.is_empty() && p.color.w > 0. && p.world.inverse().is_finite() {
                    if p.bounds.0 == p.bounds.1 {
                        p.bounds = *bounds
                            .entry(Arc::as_ptr(&p.mesh))
                            .or_insert_with(|| extent(&p.mesh));
                    }
                    procedural::place(
                        &mut s,
                        id,
                        world,
                        f,
                        p,
                        bindings.get(&id).map_or(0., |&b| num(b, "emission", 0.)),
                        poses.as_deref(),
                    )
                }
            }
        }
        modeling::finish(&mut s, f)?;
        preview::remember(f, &s);
        Ok(s)
    }
    /// 物体の位置・回転・倍率だけを編集したとき、親から受け継いだ変換も更新する。
    /// 形、寸法、表示、材質、カメラ、光、GLBの時刻が変わる場合は from_frame で再評価する。
    pub fn update_transforms(&mut self, frame: &Frame) -> Result<()> {
        if frame.values.iter().any(|(a, v)| {
            matches!(a.1.as_str(), "operand" | "scatterFace") && v.value.id().is_some()
        }) {
            return Err(Error::other("キャンバスを再評価してください"));
        }
        let transform =
            |(id, p): &(Id, Part)| frame.transforms.get(id).map(|rows| matrix(*rows) * p.local);
        if !self
            .parts
            .iter()
            .all(|part| transform(part).is_some_and(|m| m.inverse().is_finite()))
        {
            return Err(Error::other("キャンバスを再評価してください"));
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
    /// 選んだ物の三角形を画面へ投影する。編集用の輪郭は作品には描き込まない。
    pub fn projected_triangles(&self, id: Id) -> impl Iterator<Item = [glam::Vec2; 3]> + '_ {
        let m = self.view_projection();
        self.parts
            .iter()
            .filter(move |(o, _)| {
                std::iter::successors(Some(*o), |x| self.parents.get(x).copied()).any(|x| x == id)
            })
            .flat_map(move |(_, part)| {
                let clip = m * part.world;
                part.mesh.as_chunks::<3>().0.iter().filter_map(move |tri| {
                    let v = tri
                        .each_ref()
                        .map(|p| clip * Vec3::from_slice(p).extend(1.));
                    v.iter()
                        .all(|p| p.w > 0. && p.z >= 0.)
                        .then(|| v.map(|p| p.truncate().truncate() / p.w))
                })
            })
    }
    /// 左上を (0,0)、右下を (1,1) とした画面座標。
    pub fn pick(&self, x: f32, y: f32) -> Option<Id> {
        self.pick_except(x, y, &[])
    }
    pub fn view_projection(&self) -> Mat4 {
        self.projection * self.view
    }
    pub fn pick_except(&self, x: f32, y: f32, skip: &[Id]) -> Option<Id> {
        self.pick_point(x, y, skip).map(|(id, _)| id)
    }
    fn pick_point(&self, x: f32, y: f32, skip: &[Id]) -> Option<(Id, Vec3)> {
        self.hit(x, y, skip, false).map(|(id, p, _)| (id, p))
    }
    pub fn pivot_at(&self, x: f32, y: f32, pixels: glam::Vec2) -> Option<Vec3> {
        let m = self.view_projection();
        let cursor = glam::Vec2::new(x, y);
        let mut best = (7., f32::INFINITY);
        let mut snapped = None;
        let mut consider = |v: Vec3| {
            let p = m.project_point3(v);
            if !(0.0..=1.0).contains(&p.z) {
                return;
            }
            let uv = glam::Vec2::new(1. + p.x, 1. - p.y) * 0.5;
            let score = (((uv - cursor) * pixels).length(), p.z);
            if score < best {
                best = score;
                snapped = Some(v);
            }
        };
        for (_, part) in &self.parts {
            consider(
                part.world
                    .transform_point3((part.bounds.0 + part.bounds.1) * 0.5),
            );
            part.points().for_each(&mut consider);
        }
        snapped.or_else(|| self.hit(x, y, &[], true).map(|(_, v, _)| v))
    }
    fn hit(&self, x: f32, y: f32, skip: &[Id], world: bool) -> Option<(Id, Vec3, (usize, usize))> {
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
            if skip.contains(id) {
                continue;
            }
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
            for (index, tri) in p.mesh.as_chunks::<3>().0.iter().enumerate() {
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
                    let point = a + b * u + c * v;
                    hit = Some((
                        *id,
                        if world {
                            point
                        } else {
                            p.local.transform_point3(point)
                        },
                        (p.piece, index),
                    ))
                }
            }
        }
        hit
    }
}

fn extent(mesh: &[Vertex]) -> (Vec3, Vec3) {
    mesh.iter().map(|v| Vec3::from_slice(v)).fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(a, b), v| (a.min(v), b.max(v)),
    )
}
pub(super) fn feature(input: &crate::Input, steps: &mut Vec<crate::Step>) -> Result<()> {
    if input
        .layer
        .is_some_and(|l| l.content == theo_core::Content::Scene3D)
    {
        let f = input.frame;
        // カメラだけの空の層は下の絵を隠さない。
        if f.transforms.is_empty()
            && f.values
                .get(&f.stage.at("sky"))
                .and_then(|r| r.value.id())
                .is_none()
        {
            return Ok(());
        }
        let mut key = f.render_stamp().to_le_bytes().to_vec();

        key.extend(f.time.seconds().to_le_bytes());
        surface::material::stamp(input, &mut key)?;
        steps.push(crate::Step {
            name: "scene",
            key,
            pass: crate::Pass::Draw(draw),
        });
    }
    Ok(())
}
#[cfg(test)]
thread_local! {
    // 旧経路との比較用。部品ごとに調べるか、調べた回数。
    static LOOKUPS: std::cell::Cell<(bool,usize)> = const { std::cell::Cell::new((false,0)) };
}

// 同じ物から作った連続する部品は、親を含めて同じ順で効果が掛かる。
fn material_stack(
    owner: Id,
    parents: &HashMap<Id, Id>,
    settings: impl FnMut(Id) -> Vec<(Id, usize, f32)>,
) -> Vec<(Id, usize, f32)> {
    std::iter::successors(Some(owner), |o| parents.get(o).copied())
        .flat_map(settings)
        .filter(|&(_, k, _)| k >= crate::effects::PAINT)
        .collect()
}

fn draw(input: &crate::Input, g: &mut crate::Gpu, target: &wgpu::Texture) -> Result<()> {
    #[cfg(feature = "replay")]
    let start = crate::brush::scene_start();
    use std::io::Read;
    #[derive(Default)]
    struct Files {
        hash: HashMap<Id, String>,
        bytes: HashMap<Id, Vec<u8>>,
    }
    let mut requested = std::collections::BTreeSet::new();
    for (a, v) in &input.frame.values {
        if matches!(a.0.0, Kind::Object | Kind::Binding | Kind::Sky)
            && let Some(id @ Id(Kind::Asset, _)) = v.value.id()
        {
            requested.insert(id);
        }
    }
    let files = g.store(|_| Files::default());
    files.hash.retain(|id, _| requested.contains(id));
    files.bytes.retain(|id, _| requested.contains(id));
    for id in requested {
        let file = input.project.asset_file(id).map_err(Error::other)?;
        if files.hash.get(&id).map(String::as_str) != Some(file.sha256()) {
            let mut bytes = Vec::new();
            file.open_verified()?.read_to_end(&mut bytes)?;
            files.bytes.insert(id, bytes);
            files.hash.insert(id, file.sha256().to_owned());
        }
    }
    let (w, h) = input.project.size();
    let mut scene = Scene::from_frame(input.frame, w, h, &files.bytes)?;
    if let Some(message) = scene.missing_faces.values().next() {
        return Err(Error::other(message.clone()));
    }
    for group in scene.parts.chunk_by_mut(|a, b| {
        #[cfg(test)]
        if LOOKUPS.get().0 {
            return false;
        }
        a.0 == b.0
    }) {
        let stack = material_stack(group[0].0, &scene.parents, |id| {
            #[cfg(test)]
            LOOKUPS.set((LOOKUPS.get().0, LOOKUPS.get().1 + 1));
            crate::effects::settings(input.project, input.frame, id)
        });
        for (_, part) in group {
            for &(usage, _, strength) in &stack {
                part.image = Some(Arc::new(crate::hand::material(
                    input,
                    g,
                    usage,
                    strength,
                    part.image.as_deref(),
                )?));
            }
        }
    }
    let queue = g.queue.clone();
    let painter = g.store(|gpu| Painter::prepare(gpu.device, gpu.queue));
    #[cfg(feature = "replay")]
    crate::brush::scene_ready(start);
    let output = painter.draw(&scene, w, h)?;
    surface::material::apply(input, &scene, painter, &output, &queue)?;
    let mut masks = Vec::new();
    for id in input
        .project
        .items(Kind::EffectUse)
        .filter(|o| o.stage == Some(input.frame.stage))
        .filter_map(|o| o.link("object"))
        .collect::<std::collections::BTreeSet<_>>()
    {
        if !crate::effects::active(input.project, input.frame, id) {
            continue;
        }
        scene.lights.clear();
        scene.ambient = Vec3::ZERO;
        scene.top = Vec3::ZERO;
        scene.horizon = Vec3::ZERO;
        scene.window = None;
        scene.illustrated = false;
        scene.tone = false;
        scene.fog = 0.;
        scene.shadow = false;
        for (obj, part) in &mut scene.parts {
            let selected = std::iter::successors(Some(*obj), |o| scene.parents.get(o).copied())
                .any(|o| o == id);
            part.color = Vec3::ZERO.extend(part.color.w);
            part.surface.z = 0.;
            part.maps[2] = None;
            part.glow = if selected { Vec3::ONE } else { Vec3::ZERO };
        }
        masks.push((id, painter.draw(&scene, w, h)?));
    }
    if !masks.is_empty() {
        return crate::effects::objects(input, g, &output, target, masks);
    }
    let row = (4 * w).next_multiple_of(256);
    let size = u64::from(row) * u64::from(h);
    struct Transfer(wgpu::Buffer);
    let create = |d: &wgpu::Device| {
        Transfer(d.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }))
    };
    let device = g.device;
    let scratch = g.store(|gpu| create(gpu.device));
    if scratch.0.size() < size {
        *scratch = create(device);
    }
    let buffer = scratch.0.clone();
    let copy = wgpu::TexelCopyBufferInfo {
        buffer: &buffer,
        layout: wgpu::TexelCopyBufferLayout {
            bytes_per_row: Some(row),
            ..Default::default()
        },
    };
    g.encoder
        .copy_texture_to_buffer(output.as_image_copy(), copy, output.size());
    g.encoder
        .copy_buffer_to_texture(copy, target.as_image_copy(), output.size());
    Ok(())
}
