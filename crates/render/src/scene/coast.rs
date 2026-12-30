use super::*;
use glam::vec3;
use theo_core::{
    Content, Editor, Item, Layer, Op, Project,
    Value::{Bool, Choice, Color, Number, Ref, Text},
};
const STAGE: Id = Id(Kind::Stage, 1);
pub struct Preset {
    pub name: &'static str,
    pub category: &'static str,
    origin: [f64; 3],
    scale: f64,
    seed: u32,
}
/// 付表の1〜33番。空は舞台で設定する。
pub fn catalog() -> &'static [Preset] {
    static ITEMS: std::sync::LazyLock<Vec<Preset>> = std::sync::LazyLock::new(|| {
        let mut seed = 282;
        let mut items = vec![];
        let mut add = |name, category, origin, scale, draws| {
            items.push(Preset {
                name,
                category,
                origin,
                scale,
                seed,
            });
            for _ in 0..draws {
                random(&mut seed);
            }
        };
        add("海面", "風景", [0., -2., -15.], 1., 2200);
        add("雲", "風景", [0., 10., -60.], 1., 840);
        add("遠景の島", "風景", [0., 0., -42.], 1., 96);
        add("石畳の広場", "建物", [0., 0., 7.], 1., 60);
        add("空へ続く階段", "建物", [1.5, 2., -5.], 1., 0);
        add("写真枠", "小物", [0.7, 4., -3.], 1., 0);
        for (i, (p, _, _)) in GARDENS.iter().enumerate() {
            add(
                [
                    "庭園の基壇 1",
                    "庭園の基壇 2",
                    "庭園の基壇 3",
                    "庭園の基壇 4",
                    "庭園の基壇 5",
                ][i],
                "建物",
                *p,
                1.,
                0,
            );
            add(
                ["花壇 1", "花壇 2", "花壇 3", "花壇 4", "花壇 5"][i],
                "植物",
                *p,
                1.,
                3400,
            );
        }
        add("黄葉の木・左", "植物", [-4.55, 0.55, 4.], 1.1, 380);
        add("黄葉の木・右奥", "植物", [6., 1.2, -1.], 1., 380);
        add("黄葉の木・左奥", "植物", [-8., 1.6, -9.], 1.4, 380);
        for (name, p) in ["糸杉 1", "糸杉 2", "糸杉 3", "糸杉 4", "糸杉 5", "糸杉 6"]
            .into_iter()
            .zip([
                [4.5, 1.2, 2.],
                [5.3, 1.2, 3.],
                [-4., -2., -1.],
                [-10., 1.6, -7.],
                [6., 0.35, 6.],
                [7., 1.2, 4.],
            ])
        {
            add(name, "植物", p, 1., 1);
        }
        add("アーチの回廊", "建物", [-10., 3., -18.], 1., 0);
        for (i, name) in ["海辺の塔 1", "海辺の塔 2", "海辺の塔 3"]
            .into_iter()
            .enumerate()
        {
            add(name, "建物", [8. + 4. * i as f64, 1., -10.], 1., 0);
        }
        add("舞う葉", "植物", [0., 2., 5.], 1., 0);
        add("階段の手すり", "建物", [0.85, 0.7, 1.5], 1., 0);
        add("朱色の太陽", "小物", [1.3, 4.25, -1.45], 1.18, 0);
        add("黄葉の木", "植物", [5.3, 0.35, 7.], 0.83, 0);
        // 舞う葉は画面中央を避けた枚数によって乱数の消費が変わる。
        let mut s = items[29].seed;
        for _ in 0..312 {
            random(&mut s);
        }
        for _ in 0..110 {
            let x = random(&mut s) * 12. - 6.;
            random(&mut s);
            if x.abs() > 2.2 {
                for _ in 0..3 {
                    random(&mut s);
                }
            }
        }
        items[32].seed = s;
        items
    });
    &ITEMS
}
const GARDENS: [([f64; 3], f32, f32); 5] = [
    ([-6., 0.55, 4.], 6., 7.),
    ([6., 1.2, 1.], 5., 10.),
    ([7., 0.35, 7.], 7., 3.),
    ([-5., 0.25, 9.], 5., 3.),
    ([-9., 1.6, -9.], 7., 9.),
];
fn random(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    (*seed as f64 / 4294967296.) as f32
}
fn linear(c: u32) -> Vec4 {
    let ch = |shift: u32| (((c >> shift) & 255) as f32 / 255.).powf(2.2);
    Vec4::new(ch(16), ch(8), ch(0), 1.)
}
#[derive(Default)]
struct Mesh(std::collections::BTreeMap<u32, Vec<Vertex>>);
impl Mesh {
    fn tri(&mut self, c: u32, a: Vec3, b: Vec3, d: Vec3) {
        let n = (b - a).cross(d - a).normalize_or_zero();
        if n != Vec3::ZERO {
            self.0
                .entry(c)
                .or_default()
                .extend([a, b, d].map(|p| shape::vertex(p, n, [p.x + p.z, p.y + p.z])));
        }
    }
    fn quad(&mut self, c: u32, [a, b, d, e]: [Vec3; 4]) {
        self.tri(c, a, b, d);
        self.tri(c, a, d, e);
    }
    fn block(&mut self, c: u32, p: Vec3, size: Vec3, angle: f32) {
        let rot = Quat::from_rotation_z(angle);
        for face in [
            [4, 5, 7, 6],
            [0, 2, 3, 1],
            [0, 4, 6, 2],
            [5, 1, 3, 7],
            [6, 7, 3, 2],
            [0, 1, 5, 4],
        ] {
            self.quad(
                c,
                face.map(|i: i32| {
                    let sign = |b: i32| if i & b == 0 { -0.5 } else { 0.5 };
                    p + rot * (size * vec3(sign(1), sign(2), sign(4)))
                }),
            );
        }
    }
    fn ball(&mut self, c: u32, p: Vec3, r: Vec3, m: usize) {
        let point = |i: usize, j: usize| {
            let a = std::f32::consts::PI / m as f32;
            let (x, z) = (2. * a * (i % m) as f32).sin_cos();
            let (y, w) = (a * j as f32 - std::f32::consts::FRAC_PI_2).sin_cos();
            p + r * vec3(x * w, y, z * w)
        };
        for i in 0..m {
            for j in 0..m {
                self.quad(
                    c,
                    [
                        point(i, j),
                        point(i + 1, j),
                        point(i + 1, j + 1),
                        point(i, j + 1),
                    ],
                );
            }
        }
    }
}

const CREAM: u32 = 0xffefd3;
const PINE: u32 = 0x166450;
impl Preset {
    pub fn object(&self, id: Id, stage: Id) -> Item {
        Item::new(id, Some(stage))
            .with("name", Text(self.name.into()))
            .with("shape", Choice("coast".into()))
            .with("part", Text(self.name.into()))
    }
    /// 見本と同じ位置関係で、階段と手すりを別々に直せるようにする。
    pub fn stair_parts(parent: Id, stage: Id) -> [Item; 2] {
        let stairs = &catalog()[4];
        let rail = catalog().iter().find(|p| p.name == "階段の手すり").unwrap();
        let child = |p: &Preset, n| {
            let mut item = p
                .object(Id(Kind::Object, parent.1 + n), stage)
                .with("parent", Ref(Some(parent)));
            for (axis, (x, base)) in ["position.x", "position.y", "position.z"]
                .into_iter()
                .zip(p.origin.into_iter().zip(stairs.origin))
            {
                item = item.with(axis, Number(x - base));
            }
            item
        };
        [child(stairs, 1_u64), child(rail, 2_u64)]
    }
    fn make(&self, detail: f32) -> Vec<Part> {
        let mut seed = self.seed;
        let mut r = || random(&mut seed);
        let count = |n: usize| ((n as f32 * detail).round() as usize).max(1);
        let mut m = Mesh::default();
        let index = catalog().iter().position(|v| v.name == self.name).unwrap() + 1;
        match index {
            1 => {
                m.block(0x0abac0, vec3(0., -0.15, -20.), vec3(250., 0.3, 150.), 0.);
                for _ in 0..count(550) {
                    let p = vec3(100. * r() - 50., 0.01, 23. - 65. * r());
                    let w = 0.1 + 2. * r();
                    m.block(
                        if r() < 0.5 { 0x85eced } else { 0x49c3dc },
                        p,
                        vec3(w, 0.006, 0.06),
                        0.,
                    );
                }
            }
            2 => {
                for _ in 0..count(35) {
                    let p = vec3(155. * r() - 77., 16. * r() - 9., 5. - 28. * r());
                    for _ in 0..7 {
                        m.ball(
                            0xffffff,
                            p + Vec3::X * 12. * r(),
                            vec3(2. + 4. * r(), 0.3 + 2. * r(), 3.),
                            7,
                        );
                    }
                }
            }
            3 => {
                for _ in 0..count(24) {
                    m.ball(
                        0x50959e,
                        vec3(105. * r() - 52., -4., 4. - 16. * r()),
                        vec3(3. + 8. * r(), 3. + 4. * r(), 6.),
                        6,
                    );
                }
            }
            4 => {
                for i in -6..6 {
                    for j in 0..count(5) {
                        m.block(
                            [0xffe5bd, 0xffedcc, 0xffdfb7][(r() * 3.) as usize % 3],
                            vec3(i as f32 * 1.6 + 0.8, -0.6, 3. - j as f32 * 1.6),
                            vec3(1.593, 1.2, 1.593),
                            0.,
                        );
                    }
                }
                m.block(0xd68055, vec3(0., -1.9, 1.), vec3(19.2, 2.6, 10.), 0.);
            }
            5 => {
                for i in 0..count(23) {
                    let t = i as f32;
                    let p = vec3(-0.8 + t * 1.6 / 22., t * 0.21 - 2.12, 8. - t * 0.72);
                    m.block(CREAM, p, vec3(3.3, 0.24, 0.74), 0.);
                    m.block(0xc55632, p - Vec3::Y * 0.1, vec3(3.26, 0.07, 0.7), 0.);
                }
            }
            6 => {
                for side in [-1., 1.] {
                    m.block(
                        0xffffff,
                        side * vec3(3.23 * 0.995, 0.323, 0.),
                        vec3(0.32, 7.3, 0.23),
                        0.1,
                    );
                    m.block(
                        0xffffff,
                        side * vec3(-0.35, 3.5, 0.),
                        vec3(6.8, 0.32, 0.23),
                        0.1,
                    );
                }
                m.block(
                    0xffffff,
                    vec3(0.34, -3.41, 0.),
                    vec3(6.8, 0.58 * detail, 0.24),
                    0.1,
                );
            }
            7..=16 => {
                let (_, w, d) = GARDENS[(index - 7) / 2];
                if index % 2 == 1 {
                    // 石の縁と土台の上面を重ねない。
                    m.block(0xee9a69, vec3(0., -3.1, 0.), vec3(w, 5.8, d), 0.);
                    m.block(
                        CREAM,
                        vec3(0., -0.15, 0.),
                        vec3(w + 0.18 * detail, 0.3, d + 0.16 * detail),
                        0.,
                    );
                } else {
                    m.block(0x93a834, Vec3::ZERO, vec3(w - 0.45, 0.03, d - 0.45), 0.);
                    for i in 0..count(850) {
                        let p = vec3((w - 0.46) * (r() - 0.5), 0., (d - 0.46) * (r() - 0.5));
                        let h = 0.05 + 0.34 * r();
                        m.tri(
                            [0x779826, 0xadc627, 0xfad349, 0x397943][i % 4],
                            p,
                            p + Vec3::X * 0.08,
                            p + vec3(0.19 * r(), h, 0.),
                        );
                        if i % 9 == 0 {
                            m.ball(0xff7924, p + Vec3::Y * h, vec3(0.053, 0.06, 0.05), 4);
                        }
                    }
                }
            }
            17..=19 | 33 => {
                m.block(0x763932, vec3(0., 1.4, 0.), vec3(0.23, 2.9, 0.24), 0.);
                for j in [-1., 1.] {
                    m.block(
                        0x803b2b,
                        vec3(j * 0.42, 2.3, 0.),
                        vec3(0.14, 1.7, 0.13),
                        -j * 0.62,
                    );
                }
                for i in 0..count(95) {
                    let a = r() * 628. / 100.;
                    let radius = r().sqrt() * 1.95;
                    m.ball(
                        [0xff9120, 0xffb715, 0xffce26, 0xf56611][i % 4],
                        vec3(
                            radius * a.sin(),
                            4. - radius * 0.51 + r() * 0.68,
                            radius * a.cos(),
                        ),
                        vec3(0.26 + r() * 0.54, 0.51, 0.62),
                        5,
                    );
                }
            }
            20..=25 => m.ball(
                PINE,
                Vec3::Y * 2.,
                vec3(0.49, 1.9 + 1.2 * r(), 0.52),
                count(8).max(4),
            ),
            26 => {
                for i in 0..6 {
                    let x = -12. + i as f32 * 4.;
                    m.block(0xf6b87e, vec3(x - 2., -3., 0.), vec3(0.8, 9., 2.), 0.);
                    m.block(CREAM, vec3(x, 3., 0.), vec3(4., 1.3, 2.), 0.);
                    let n = count(20);
                    let pt = |j| {
                        let a = std::f32::consts::PI * j as f32 / n as f32;
                        vec3(x + 1.61 * a.cos(), 0.8 + 1.61 * a.sin(), 1.)
                    };
                    for j in 0..n {
                        let a = pt(j);
                        let b = pt(j + 1);
                        m.quad(0xffe2b1, [a, vec3(a.x, 2.4, 1.), vec3(b.x, 2.4, 1.), b]);
                        m.quad(0xe58a52, [a, b, b - Vec3::Z * 2., a - Vec3::Z * 2.]);
                    }
                }
                m.block(CREAM, Vec3::Y * 4., vec3(25., 0.6, 2.4), 0.);
            }
            27..=29 => {
                m.block(0xff9060, Vec3::ZERO, vec3(3., 10., 5.), 0.);
                m.block(CREAM, Vec3::Y * 5., vec3(3.2, 0.3, 5.2), 0.);
                m.ball(PINE, Vec3::Y * 6., vec3(0.52, 2., 0.52), count(8).max(4));
            }
            30 => {
                for i in 0..count(78) {
                    m.block(
                        if i % 2 == 1 { 0xffb220 } else { 0xfa6f19 },
                        vec3(10. * r() - 5., -1.988, 6. * r() - 1.),
                        vec3(0.05 + 0.1 * r(), 0.01, 0.045),
                        0.,
                    );
                }
                for i in 0..count(110) {
                    let x = 12. * r() - 6.;
                    let y = 4. * r() - 1.6;
                    if x.abs() > 2.2 {
                        m.block(
                            if i % 2 == 1 { 0xffb220 } else { 0xff7121 },
                            vec3(x, y, 7. * r() - 5.),
                            vec3(0.028 + 0.064 * r(), 0.035, 0.08),
                            6. * r(),
                        );
                    }
                }
            }
            31 => {
                for j in [-1., 1.] {
                    let pt = |t: f32| {
                        vec3(
                            j * 1.51 - 0.15 + t * 0.071,
                            -0.38 + t * 0.21,
                            1.5 - t * 0.72,
                        )
                    };
                    for i in 0..count(5) {
                        m.block(0xb35323, pt(i as f32), vec3(0.042, 0.82, 0.042), 0.);
                        for k in 0..25 {
                            m.block(
                                0xffd051,
                                pt(i as f32 + k as f32 / 25.) + Vec3::Y * 0.41,
                                vec3(0.078, 0.063, 0.034),
                                0.,
                            );
                        }
                    }
                }
            }
            32 => m.ball(0xff4221, Vec3::ZERO, Vec3::ONE, count(48).max(5)),
            _ => unreachable!(),
        }
        m.0.into_iter()
            .map(|(c, v)| Part {
                surface: Vec4::new(0.6, 0., if c == 0x0abac0 { -1. } else { 0. }, 0.),
                bounds: extent(&v),
                mesh: Arc::new(v),
                color: linear(c),
                ..Part::default()
            })
            .collect()
    }
    /// 一覧用の128×128画素、sRGBのRGBA。
    pub fn thumbnail(&self, painter: &Painter) -> Result<Vec<u8>> {
        picture(self.make(1.), painter)
    }
}
/// 球や箱など、基本の形の一覧用の絵。
pub fn shape_thumbnail(name: &str, painter: &Painter) -> Result<Vec<u8>> {
    let part = Part {
        mesh: Arc::new(shape::primitive(name)),
        color: linear(0xb9b4aa),
        ..Part::default()
    };
    picture(vec![part], painter)
}
fn picture(mut parts: Vec<Part>, painter: &Painter) -> Result<Vec<u8>> {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for p in &mut parts {
        p.bounds = extent(&p.mesh);
        lo = lo.min(p.bounds.0);
        hi = hi.max(p.bounds.1);
    }
    let center = (lo + hi) * 0.5;
    let radius = (hi - lo).length() * 0.53;
    let view = Mat4::look_at_rh(center + vec3(0.5, 0.6, 1.) * radius * 2., center, Vec3::Y);
    let s = Scene {
        motions: Default::default(),
        environment: None,
        clear_sky: false,
        parts: parts
            .into_iter()
            .map(|p| (Id(Kind::Object, 1), p))
            .collect(),
        parents: HashMap::new(),
        view,
        projection: Mat4::orthographic_rh(-radius, radius, -radius, radius, 0.01, radius * 5.),
        lights: vec![Lamp {
            dir: vec3(-0.5, 1., 0.6).normalize(),
            power: Vec3::splat(2.5),
            kind: 0,
            pos: Vec3::ZERO,
            range: 1.,
            cone: 0.,
            soft: 0.,
            shadow: false,
        }],
        ambient: Vec3::splat(0.42),
        fog: 0.,
        top: Vec3::splat(0.22),
        horizon: Vec3::splat(0.15),
        shadow: false,
        tone: false,
        illustrated: false,
        missing_faces: HashMap::new(),
        warnings: vec![],
        window: None,
    };
    painter.rgba(&s, 128, 128)
}

pub(super) fn parts(name: &str, detail: f32) -> Vec<Part> {
    static DEFAULT: std::sync::LazyLock<Vec<std::sync::OnceLock<Vec<Part>>>> =
        std::sync::LazyLock::new(|| catalog().iter().map(|_| Default::default()).collect());
    let Some((i, p)) = catalog().iter().enumerate().find(|(_, p)| p.name == name) else {
        return vec![];
    };
    if detail == 1. {
        DEFAULT[i].get_or_init(|| p.make(1.)).clone()
    } else {
        p.make(detail)
    }
}
/// 見本と独立して編集、保存できる新しい作品を作る。
pub fn coast(name: String) -> Result<Project> {
    let mut e = Editor::new(Project::new(name, 1920, 1080).map_err(Error::other)?);
    let item = |k, i, name: &str| Item::new(Id(k, i), Some(STAGE)).with("name", Text(name.into()));
    let mut ops = vec![
        Op::Create(
            item(Kind::Camera, 1, "広場からの眺め")
                .with("position.z", Number(12.))
                .with("position.y", Number(3.))
                .with("rotation.x", Number(-5.739))
                .with("fov", Number(52.006)),
        ),
        Op::Set(STAGE.at("camera"), Ref(Some(Id(Kind::Camera, 1)))),
        Op::Create(
            item(Kind::Sky, 1, "海の空")
                .with("top", Color([0.005, 0.33, 0.81, 1.]))
                .with("horizon", Color([0.96, 0.88, 0.54, 1.]))
                .with("ambient", Color([0.245, 0.365, 0.61, 1.]))
                .with("fog", Number(0.024)),
        ),
        Op::Set(STAGE.at("sky"), Ref(Some(Id(Kind::Sky, 1)))),
        Op::Create(
            item(Kind::Light, 1, "日差し")
                .with("type", Choice("directional".into()))
                .with("rotation.x", Number(-45.7))
                .with("rotation.y", Number(-60.54))
                .with("color", Color([1., 0.88, 0.60, 1.]))
                .with("intensity", Number(3.7))
                .with("softness", Number(0.6)),
        ),
        Op::Set(STAGE.at("illustrated"), Bool(true)),
        Op::Layer(
            Box::new(Layer::screen(2, STAGE, "天窓海岸".into(), Content::Scene3D)),
            1,
        ),
    ];
    let mut materials = HashMap::new();
    for (i, v) in catalog().iter().enumerate() {
        let n = i as u64 + 1;
        let id = Id(Kind::Object, n);
        let mut obj = v.object(id, STAGE);
        let mut pos = v.origin;
        if matches!(n, 5 | 31) {
            obj = obj.with("parent", Ref(Some(Id(Kind::Object, 34))));
            for (x, offset) in pos.iter_mut().zip(catalog()[4].origin) {
                *x -= offset;
            }
        }
        for (axis, value) in ["x", "y", "z"].into_iter().zip(pos) {
            obj = obj
                .with(&format!("position.{axis}"), Number(value))
                .with(&format!("scale.{axis}"), Number(v.scale));
        }
        if n == 6 {
            obj = obj
                .with("duotone", Bool(true))
                .with("dark", Color([0.008, 0.015, 0.064, 1.]))
                .with("bright", Color([1., 0.925, 0.655, 1.]));
        }
        ops.push(Op::Create(obj));
        let mat = *materials.entry(v.category).or_insert_with(|| {
            let m = Id(Kind::Material, n);
            ops.push(Op::Create(
                Item::new(m, None)
                    .with("name", Text(v.category.into()))
                    .with("roughness", Number(0.95))
                    .with("shading", Choice("flat".into())),
            ));
            m
        });
        let mut binding = item(Kind::Binding, n, v.name)
            .with("material", Ref(Some(mat)))
            .with("object", Ref(Some(id)));
        if n == 6 {
            binding = binding.with("color", Color([0.71, 0.82, 1., 1.]));
        }
        ops.push(Op::Create(binding));
    }
    ops.push(Op::Create(
        item(Kind::Object, 34, "階段と手すり")
            .with("position.x", Number(1.5))
            .with("position.y", Number(2.))
            .with("position.z", Number(-5.)),
    ));
    e.manual(ops).map_err(Error::other)?;
    Ok(e.project().clone())
}

#[test]
fn coast_project() {
    let p = coast("天窓海岸".into()).unwrap();
    assert_eq!(catalog().len(), 33);
    let f = &mut theo_core::Cache::default();
    let scene = Scene::from_frame(
        theo_core::evaluate(&p, STAGE, 0.0.into(), f).unwrap(),
        1920,
        1080,
        &HashMap::new(),
    )
    .unwrap();
    for i in 1..=33 {
        assert!(scene.bounds(Id(Kind::Object, i)).is_some(), "{i}");
    }
    assert!(scene.window.is_some());
    assert!(scene.parts.iter().all(|(_, p)| p.flat));
    let r = crate::Renderer::new().unwrap();
    let pixels = r.frame(&p, 0.).unwrap();
    let mut changed = Editor::new(p.clone());
    changed
        .manual(vec![Op::Set(
            Id(Kind::Object, 6).at("duotone"),
            Bool(false),
        )])
        .unwrap();
    let original = r.frame(changed.project(), 0.).unwrap();
    let pixel = |x: usize, y: usize| 4 * (y * 1920 + x);
    let center = pixel(1068, 320);
    assert_eq!(&pixels[center..center + 4], &original[center..center + 4]);
    let sky = pixel(960, 185);
    assert_ne!(&pixels[sky..sky + 4], &original[sky..sky + 4]);
    changed.undo();
    assert!(r.frame(changed.project(), 0.).unwrap() == pixels);
    let ball = Id(Kind::Object, 32);
    changed
        .manual(vec![Op::Set(ball.at("part"), Text("不明".into()))])
        .unwrap();
    assert!(
        r.frame(changed.project(), 0.)
            .unwrap_err()
            .to_string()
            .contains("不明")
    );
    changed.undo();
    changed
        .manual(vec![Op::Set(ball.at("position.x"), Number(4.))])
        .unwrap();
    let moved = r.frame(changed.project(), 0.).unwrap();
    assert_ne!(&moved[center..center + 4], &pixels[center..center + 4]);
    changed.undo();
    assert!(r.frame(changed.project(), 0.).unwrap() == pixels);
    assert!(
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|c| c[0] > 200 && c[1] < 110)
    );
    if std::env::var_os("COAST_COMPARE").is_some() {
        std::fs::create_dir_all("../../target/ref").unwrap();
        let mut both = image::RgbaImage::new(3840, 1080);
        let left = image::open("../../mocks/Coast.png").unwrap().into_rgba8();
        image::imageops::replace(&mut both, &left, 0, 0);
        let right = image::RgbaImage::from_raw(1920, 1080, pixels.clone()).unwrap();
        image::imageops::replace(&mut both, &right, 1920, 0);
        std::fs::create_dir_all("../../target/screens/3d").unwrap();
        both.save("../../target/screens/3d/coast-comparison.png")
            .unwrap();
        image::imageops::thumbnail(&right, 800, 450)
            .save("../../target/ref/new.png")
            .unwrap();
    }
    let root = std::path::PathBuf::from(format!(
        "../../target/coast-project-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let writer = theo_core::storage::Writer::new(root.clone());
    writer
        .submit(&p, theo_core::storage::Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    drop(writer);
    let reopened = theo_core::storage::open(&root).unwrap();
    assert_eq!(p, reopened);
    let png = crate::png(&reopened, 0.).unwrap();
    if std::env::var_os("COAST_COMPARE").is_some() {
        println!("作品 {}", root.display());
        std::fs::write("../../target/ref/export.png", &png).unwrap();
    }
    assert!(image::load_from_memory(&png).unwrap().into_rgba8().as_raw() == &pixels);
    // 元画像を消しても作品内の写しが球に貼られる。
    let source = root.with_extension("png");
    image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 0, 0, 255]))
        .save(&source)
        .unwrap();
    let asset = Id(Kind::Asset, 1);
    let imported = theo_core::storage::import_asset(
        &root,
        &source,
        Item::new(asset, None).with("type", Choice("image".into())),
    )
    .unwrap()
    .finish()
    .unwrap();
    std::fs::remove_file(source).unwrap();
    let mut textured = Editor::new(reopened);
    textured
        .manual(vec![
            imported,
            Op::Set(Id(Kind::Binding, 32).at("image"), Ref(Some(asset))),
        ])
        .unwrap();
    let dark = r.frame(textured.project(), 0.).unwrap();
    assert!(dark[center] < pixels[center]);
    let frame = theo_core::evaluate(textured.project(), STAGE, 0.0.into(), f).unwrap();
    let broken = HashMap::from([(asset, Arc::new(vec![0, 1, 2]))]);
    assert!(
        matches!(Scene::from_frame(frame, 1920, 1080, &broken), Err(e) if e.to_string().contains("材質の画像"))
    );
}

#[test]
#[ignore = "1920×1080で球を動かし、画面の描画完了まで測る"]
fn coast_composed_speed() {
    let mut e = Editor::new(coast("天窓海岸".into()).unwrap());
    let r = crate::Renderer::new().unwrap();
    let mut times = Vec::new();
    for i in 0..310 {
        e.manual(vec![Op::Set(
            Id(Kind::Object, 32).at("position.x"),
            Number(1.3 + i as f64 * 0.001),
        )])
        .unwrap();
        let now = std::time::Instant::now();
        let _screen = r.screen(e.project(), 0.).unwrap();
        r.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        if i >= 10 {
            times.push(now.elapsed());
        }
    }
    times.sort();
    println!(
        "{} p50 {:?} p99 {:?}",
        r.name(),
        (times[149] + times[150]) / 2,
        times[296]
    );
}

#[test]
fn coast_thumbnails() {
    let renderer = crate::Renderer::new().unwrap();
    let painter = Painter::new(&renderer);
    for model in catalog() {
        let rgba = model.thumbnail(&painter).unwrap();
        assert_eq!(rgba.len(), 128 * 128 * 4);
        assert!(
            rgba.as_chunks::<512>().0.iter().any(|row| row
                .as_chunks::<4>()
                .0
                .iter()
                .any(|px| px != &row[..4])),
            "{}",
            model.name
        );
    }
}
