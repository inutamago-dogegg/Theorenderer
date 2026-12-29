use super::*;
use theo_core::{Cache, Editor, Item, Op, Project, Value::*, evaluate};
const STAGE: Id = Id(Kind::Stage, 1);
fn coast_editor() -> Editor {
    let mut e = Editor::new(Project::new("天窓海岸".into(), 1920, 1080).unwrap());
    let item = |kind, i| Item::new(Id(kind, i), Some(STAGE));
    let mut ops = vec![
        Op::Create(
            item(Kind::Camera, 1)
                .with("position.z", Number(12.))
                .with("position.y", Number(3.))
                .with("rotation.x", Number(-5.73))
                .with("fov", Number(52.)),
        ),
        Op::Set(STAGE.at("camera"), Ref(Some(Id(Kind::Camera, 1)))),
        Op::Create(
            item(Kind::Sky, 1)
                .with("top", Color([0.005, 0.31, 0.78, 1.]))
                .with("horizon", Color([0.94, 0.92, 0.68, 1.]))
                .with("ambient", Color([0.25, 0.34, 0.52, 1.]))
                .with("fog", Number(0.002)),
        ),
        Op::Set(STAGE.at("sky"), Ref(Some(Id(Kind::Sky, 1)))),
        Op::Create(
            item(Kind::Light, 1)
                .with("type", Choice("directional".into()))
                .with("rotation.x", Number(-46.))
                .with("rotation.y", Number(-60.))
                .with("color", Color([1., 0.84, 0.61, 1.]))
                .with("intensity", Number(3.45)),
        ),
        Op::Create(Item::new(Id(Kind::Material, 1), None).with("roughness", Number(0.76))),
        Op::Create(item(Kind::Object, 1).with("position.x", Number(0.7))),
    ];
    let mut i = 1;
    let mut add = |shape: &str, [x, y, z]: [f64; 3], size: [f64; 3], rgb: u32, angle: f64| {
        i += 1;
        let mut obj = item(Kind::Object, i)
            .with("shape", Choice(shape.into()))
            .with("size", Vec3(size))
            .with("position.x", Number(x))
            .with("position.y", Number(y))
            .with("position.z", Number(z))
            .with("rotation.z", Number(angle));
        if rgb == 0xf5ac24 {
            obj = obj
                .with("rotation.x", Number(16.2))
                .with("rotation.y", Number(-5.79));
        }
        if i == 2 {
            obj = obj.with("parent", Ref(Some(Id(Kind::Object, 1))))
        }
        ops.push(Op::Create(obj));
        let c = |shift: u32| (((rgb >> shift) & 255) as f64 / 255.).powf(2.2);
        ops.push(Op::Create(
            item(Kind::Binding, i - 1)
                .with("material", Ref(Some(Id(Kind::Material, 1))))
                .with("object", Ref(Some(Id(Kind::Object, i))))
                .with("color", Color([c(16), c(8), c(0), 1.])),
        ));
    };
    add("sphere", [0.5, 3.95, -0.6], [2.25; 3], 0xff3717, 0.);
    add("plane", [0., -2., -13.], [88., 1., 48.], 0x08b9c4, 0.);
    for j in 0..23 {
        let t = j as f64;
        add(
            "box",
            [0.7 + t * 0.073, t * 0.21 - 0.12, 3. - t * 0.72],
            [3.3, 0.24, 0.72],
            0xffefd3,
            0.,
        )
    }
    for j in 0..5 {
        for k in -5..5 {
            add(
                "box",
                [k as f64 * 1.6 + 0.8, -0.601, 10. - j as f64 * 1.6],
                [1.596, 1.2, 1.596],
                if (j + k) % 2 == 0 { 0xf5dab3 } else { 0xf9e2c1 },
                0.,
            )
        }
    }
    for sign in [-1., 1.] {
        add(
            "box",
            [0.7 + sign * 3.125, 4. + sign * 0.315, -3.],
            [0.34, 7.1, 0.4],
            0xd7e5ff,
            5.73,
        );
        add(
            "box",
            [0.7 - sign * 0.34, 4. + sign * 3.4, -3.],
            [6., 0.34, 0.4],
            0xd7e5ff,
            5.73,
        );
        let x = sign * 6.9;
        add("box", [x, -0.91, 1.], [7., 3., 9.], 0xc17b56, 0.);
        add("box", [x, 0.66, 1.], [7.1, 0.17, 9.1], 0xffefd3, 0.);
        add("box", [x, 0.78, 1.], [6.7, 0.1, 8.7], 0x99b738, 0.);
        for j in 0..7 {
            let t = j as f64;
            add(
                "cylinder",
                [
                    0.7 + sign * 1.57 + t * 0.073,
                    t * 0.21 + 0.37,
                    3. - t * 0.72,
                ],
                [0.055, 0.78, 0.055],
                0x894420,
                0.,
            );
        }
        add(
            "box",
            [0.919 + sign * 1.57, 1.39, 0.84],
            [0.08, 0.08, 4.57],
            0xf5ac24,
            0.,
        );
        for j in 0..120 {
            let t = j as f64;
            add(
                "cone",
                [sign * (3.7 + (t * 2.371) % 4.), 0.99, 5. - (t * 1.697) % 8.],
                [0.16, 0.42, 0.16],
                if j % 3 == 0 { 0x467e23 } else { 0x78991f },
                0.,
            )
        }
    }
    add(
        "cylinder",
        [-4.9, 2.65, 3.],
        [0.47, 3.9, 0.47],
        0x522729,
        0.,
    );
    for j in 0..15 {
        let t = j as f64;
        add(
            "sphere",
            [
                -4.9 + 1.6 * t.sin(),
                5.6 + 0.62 * (t * 3.4).cos(),
                3. + t.cos(),
            ],
            [2.3, 2.1, 2.2],
            [0xffb312, 0xe47813, 0xffde25][j % 3],
            0.,
        )
    }
    for j in 0..5 {
        let t = j as f64;
        add(
            "sphere",
            [4.5 + t * 1.3, 3.1, -0.7 + t * 0.52],
            [1.2, 6. + t.sin(), 1.4],
            0x146751,
            0.,
        )
    }
    e.manual(ops).unwrap();
    e
}
fn coast() -> Scene {
    let e = coast_editor();
    let mut cache = Cache::default();
    let f = evaluate(e.project(), STAGE, 0.0.into(), &mut cache).unwrap();
    Scene::from_frame(f, 1920, 1080, &HashMap::new()).unwrap()
}
#[test]
fn hierarchy_and_ray() {
    let scene = coast();
    let (a, b) = scene.bounds(Id(Kind::Object, 1)).unwrap();
    assert!(((a + b) * 0.5 - glam::Vec3::new(1.2, 3.95, -0.6)).length() < 0.001);
    assert_eq!(scene.pick(0.555, 0.32), Some(Id(Kind::Object, 2)));
    assert_eq!(scene.pick(0.5, 0.01), None);
    for name in ["sphere", "box", "plane", "cone", "cylinder", "torus"] {
        let v = shape::primitive(name);
        assert!(!v.is_empty() && v.len().is_multiple_of(3))
    }
}
#[test]
fn render_settings_and_lights() {
    let e = coast_editor();
    let mut cache = Cache::default();
    let f = evaluate(e.project(), STAGE, 0.0.into(), &mut cache).unwrap();
    let b = Id(Kind::Binding, 1);
    let overrides = HashMap::from([
        (b.at("shading"), Choice("flat".into())),
        (b.at("repeat.x"), Number(3.)),
        (STAGE.at("toneMap"), Choice("smooth".into())),
        (Id(Kind::Light, 1).at("softness"), Number(2.)),
    ]);
    let mut s = Scene::from_frame_with(f, 256, 144, &HashMap::new(), &overrides).unwrap();
    let p = &s.parts.iter().find(|(id, _)| id.1 == 2).unwrap().1;
    assert!(s.tone && p.flat && p.uv.x == 3. && s.lights[0].soft == 2.);
    for kind in [0, 1, 2] {
        s.lights.push(Lamp {
            kind,
            pos: glam::Vec3::new(1., 4., 4.),
            dir: glam::Vec3::Z,
            ..s.lights[0].clone()
        });
    }
    let (_, maps) = s.lighting().unwrap();
    assert_eq!(maps.len(), 12);
    assert!(maps.iter().all(|m| m.is_finite()));
}
#[test]
fn lighting_and_order() {
    let r = crate::Renderer::new().unwrap();
    let painter = Painter::new(&r);
    let mut scene = coast();
    let render = |s: &Scene| painter.rgba(s, 256, 144).unwrap();
    let lit = render(&scene);
    scene.shadow = false;
    let flat = render(&scene);
    assert!(
        lit.iter()
            .zip(flat)
            .filter(|(a, b)| b.saturating_sub(**a) > 20)
            .count()
            > 100
    );
    scene.parts.truncate(1);
    let mut other = scene.parts[0].clone();
    other.1.world.w_axis.z -= 1.;
    other.1.color = Vec4::new(0., 0., 1., 0.5);
    scene.parts[0].1.color.w = 0.5;
    scene.parts.push(other);
    let first = render(&scene);
    scene.parts.reverse();
    assert_eq!(first, render(&scene));
    scene.parts.pop();
    assert_ne!(first, render(&scene));
}
#[test]
#[ignore = "1920×1080 の確認画像"]
fn coast_png() {
    let r = crate::Renderer::new().unwrap();
    let painter = Painter::new(&r);
    let s = coast();

    let save = |s: &Scene, name: &str| {
        let bytes = painter.rgba(s, 1920, 1080).unwrap();
        image::save_buffer(
            format!("../../target/screens/3d/{name}.png"),
            &bytes,
            1920,
            1080,
            image::ColorType::Rgba8,
        )
        .unwrap();
    };
    save(&s, "coast-second");
    let mut s = s;
    s.lights[0].soft = 3.;
    save(&s, "coast-soft");
    s.lights[0].soft = 1.;
    let tile = Arc::new(image::RgbaImage::from_fn(128, 128, |x, y| {
        image::Rgba(if (x / 8 + y / 8) % 2 == 0 {
            [255, 255, 255, 255]
        } else {
            [65, 120, 165, 255]
        })
    }));
    for (id, p) in &mut s.parts {
        if (27..77).contains(&id.1) {
            p.image = Some(tile.clone());
            p.uv = Vec4::new(2., 2., 0.1, 0.25);
        }
    }
    save(&s, "coast-texture");
    for (id, p) in &mut s.parts {
        if (27..77).contains(&id.1) {
            p.image = None;
        }
    }
    let ball = s.parts.iter_mut().find(|(id, _)| id.1 == 2).unwrap();
    let original = ball.1.surface;
    ball.1.surface.x = 0.18;
    ball.1.surface.y = 0.95;
    save(&s, "coast-metal");
    s.parts
        .iter_mut()
        .find(|(id, _)| id.1 == 2)
        .unwrap()
        .1
        .surface = original;
    for (_, p) in &mut s.parts {
        if p.mesh.len() == 48 * 24 * 6 && p.world.w_axis.y != 3.95 {
            p.flat = true;
        }
    }
    save(&s, "coast-flat");
    s.tone = true;
    save(&s, "coast-tone");
    s.lights.push(Lamp {
        kind: 1,
        pos: glam::Vec3::new(2., 3., 3.),
        power: glam::Vec3::new(15., 5., 1.),
        shadow: false,
        ..s.lights[0].clone()
    });
    save(&s, "coast-light");
    s.lights[1].shadow = true;
    s.lights.push(Lamp {
        kind: 2,
        pos: glam::Vec3::new(-2., 5., 5.),
        dir: glam::Vec3::new(-0.2, 0.65, 0.7).normalize(),
        power: glam::Vec3::new(12., 60., 120.),
        range: 18.,
        ..s.lights[0].clone()
    });
    save(&s, "coast-spot");
    for (id, p) in &mut s.parts {
        if (27..77).contains(&id.1) {
            p.image = Some(tile.clone());
            p.maps = [
                Some(Arc::new(image::RgbaImage::from_fn(128, 128, |x, y| {
                    image::Rgba([
                        if x % 8 < 4 { 90 } else { 166 },
                        if y % 8 < 4 { 90 } else { 166 },
                        242,
                        255,
                    ])
                }))),
                Some(tile.clone()),
                Some(tile.clone()),
                Some(tile.clone()),
            ];
            p.glow = glam::Vec3::new(0.1, 0.05, 0.);
            p.surface.y = 0.7;
        }
    }
    save(&s, "coast-maps");
}
#[test]
#[ignore = "キャンバスの評価からGPU完了まで"]
fn coast_speed() {
    let r = crate::Renderer::new().unwrap();
    let painter = Painter::new(&r);
    let mut e = coast_editor();
    let mut cache = Cache::default();
    let mut times = vec![];
    let mut scene = Scene::from_frame(
        evaluate(e.project(), STAGE, 0.0.into(), &mut cache).unwrap(),
        1920,
        1080,
        &HashMap::new(),
    )
    .unwrap();
    let mut eval_times = vec![];
    let mut submit_times = vec![];
    for i in 0..310 {
        e.manual(vec![Op::Set(
            Id(Kind::Object, 1).at("position.x"),
            Number(0.7 + i as f64 * 0.001),
        )])
        .unwrap();
        let t = std::time::Instant::now();
        let f = evaluate(e.project(), STAGE, 0.0.into(), &mut cache).unwrap();
        scene.update_transforms(f).unwrap();
        let evaluated = t.elapsed();
        let _out = painter.draw(&scene, 1920, 1080).unwrap();
        let submitted = t.elapsed();
        r.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        if i >= 10 {
            times.push(t.elapsed());
            eval_times.push(evaluated);
            submit_times.push(submitted);
        }
    }
    let f = evaluate(e.project(), STAGE, 0.0.into(), &mut cache).unwrap();
    let rebuilt = Scene::from_frame(f, 1920, 1080, &HashMap::new()).unwrap();
    assert!(
        scene
            .parts
            .iter()
            .zip(&rebuilt.parts)
            .all(|(a, b)| a.0 == b.0 && a.1.world == b.1.world)
    );
    eval_times.sort();
    submit_times.sort();
    println!(
        "評価 {:?} 提出まで {:?}",
        eval_times[149], submit_times[149]
    );
    times.sort();
    println!(
        "{} p50 {:?} p99 {:?}",
        r.name(),
        (times[149] + times[150]) / 2,
        times[296]
    );
}
pub(super) fn translated_triangle() -> Vec<u8> {
    let mut json=br#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"translation":[2,0,0],"children":[1]},{"mesh":0,"translation":[0,3,0]}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],"buffers":[{"byteLength":36}],"bufferViews":[{"buffer":0,"byteLength":36}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}]}"#.to_vec();
    while !json.len().is_multiple_of(4) {
        json.push(32)
    }
    let mut glb = vec![];
    for x in [
        0x46546c67u32,
        2,
        64 + json.len() as u32,
        json.len() as u32,
        0x4e4f534a,
    ] {
        glb.extend(x.to_le_bytes())
    }
    glb.extend(json);
    glb.extend(36u32.to_le_bytes());
    glb.extend(0x004e4942u32.to_le_bytes());
    for x in [0f32, 0., 0., 1., 0., 0., 0., 1., 0.] {
        glb.extend(x.to_le_bytes())
    }
    glb
}
#[test]
fn glb_and_damage() {
    let glb = translated_triangle();
    let model = Model::read(&glb, 0, 0.);
    assert_eq!(model.len(), 1);
    assert_eq!(model.parts[0].world.w_axis, Vec4::new(2., 3., 0., 1.));
    for n in 0..glb.len() {
        assert!(!Model::read(&glb[..n], 0, 0.).warnings.is_empty())
    }
}

#[cfg(all(windows, has_dxc))]
#[test]
fn shader_sources_match() {
    assert!(
        std::process::Command::new("node")
            .current_dir("../..")
            .args(["tests/shaders.mjs", "--require-dxc"])
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn skinned_image_and_partial_import() {
    let mut data = Vec::new();
    for v in [0f32, 0., 0., 1., 0., 0., 0., 1., 0.] {
        data.extend(v.to_le_bytes())
    }
    data.extend([0; 12]);
    for _ in 0..3 {
        for v in [1f32, 0., 0., 0.] {
            data.extend(v.to_le_bytes())
        }
    }
    for v in [0f32, 1., 0., 0., 0., 4., 0., 0.] {
        data.extend(v.to_le_bytes())
    }
    let mut png = std::io::Cursor::new(vec![]);
    image::RgbaImage::from_pixel(1, 1, image::Rgba([12, 34, 56, 255]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let size = png.get_ref().len();
    data.extend(png.into_inner());
    let json=r#"{
 "asset":{"version":"2.0"},"extensionsUsed":["KHR_draco_mesh_compression"],
 "scenes":[{"nodes":[0,1]}],"nodes":[{"mesh":0,"skin":0},{}],
 "skins":[{"joints":[1]}],
 "animations":[{"samplers":[{"input":3,"output":4}],"channels":[{"sampler":0,"target":{"node":1,"path":"translation"}}]}],
 "meshes":[{"name":"旗","primitives":[{"attributes":{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2},"material":0},{"mode":1,"attributes":{"POSITION":0}}]}],
 "materials":[{"pbrMetallicRoughness":{"baseColorTexture":{"index":0},"roughnessFactor":0.4,"metallicRoughnessTexture":{"index":0}},"emissiveTexture":{"index":0},"normalTexture":{"index":0},"occlusionTexture":{"index":0},"emissiveFactor":[0.25,0.5,1]}],
 "textures":[{"source":0}],"images":[{"bufferView":5,"mimeType":"image/png"}],
 "buffers":[{"byteLength":TOTAL}],
 "bufferViews":[{"buffer":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":12},{"buffer":0,"byteOffset":48,"byteLength":48},{"buffer":0,"byteOffset":96,"byteLength":8},{"buffer":0,"byteOffset":104,"byteLength":24},{"buffer":0,"byteOffset":128,"byteLength":SIZE}],
 "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]},
 {"bufferView":1,"componentType":5121,"count":3,"type":"VEC4"},
 {"bufferView":2,"componentType":5126,"count":3,"type":"VEC4"},
 {"bufferView":3,"componentType":5126,"count":2,"type":"SCALAR","min":[0],"max":[1]},
 {"bufferView":4,"componentType":5126,"count":2,"type":"VEC3"}]}"#.replace("TOTAL",&data.len().to_string()).replace("SIZE",&size.to_string());
    let mut json = json.into_bytes();
    json.resize(json.len().next_multiple_of(4), 32);
    data.resize(data.len().next_multiple_of(4), 0);
    let mut glb = vec![];
    for x in [
        0x46546c67u32,
        2,
        28 + (json.len() + data.len()) as u32,
        json.len() as u32,
        0x4e4f534a,
    ] {
        glb.extend(x.to_le_bytes())
    }
    glb.extend(json);
    glb.extend((data.len() as u32).to_le_bytes());
    glb.extend(0x004e4942u32.to_le_bytes());
    glb.extend(data);
    let model = Model::read(&glb, 0, 0.5);
    assert_eq!(model.clips, [("動き 1".to_string(), 1.)]);
    let a = Model::cached(&glb, 0, 0.5);
    let b = Model::cached(&glb, 0, 0.5);
    assert!(Arc::ptr_eq(&a.parts[0].mesh, &b.parts[0].mesh));
    assert_ne!(
        Model::cached(&glb, 0, 0.).parts[0].mesh[0][0],
        a.parts[0].mesh[0][0]
    );
    assert_eq!(model.len(), 1, "{:?}", model.warnings);
    let part = &model.parts[0];
    assert_eq!(part.mesh[0][0], 2.);
    assert_eq!(
        part.image.as_ref().unwrap().get_pixel(0, 0).0,
        [12, 34, 56, 255]
    );
    assert_eq!(part.surface.x, 0.4);
    assert!(part.maps.iter().all(Option::is_some));
    assert_eq!(part.glow, glam::Vec3::new(0.25, 0.5, 1.));
    assert!(model.warnings.iter().any(|w| w.contains("旗")));
    assert!(
        model
            .warnings
            .iter()
            .any(|w| w == "KHR_draco_mesh_compression")
    );
}
#[test]
fn spirv() {
    use wgpu::naga;
    for entry in ["vs", "ps", "sky", "background", "shadow"] {
        let bytes = std::fs::read(format!("shaders/scene/{entry}.spv")).unwrap();
        let module = naga::front::spv::parse_u8_slice(&bytes, &Default::default()).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap();
        assert_eq!(module.entry_points[0].name, entry);
    }
}

fn box_grid(count: usize) -> Scene {
    let mut s = coast();
    s.parts.clear();
    s.window = None;
    s.view = Mat4::look_at_rh(
        glam::Vec3::new(0., 50., 0.),
        glam::Vec3::ZERO,
        -glam::Vec3::Z,
    );
    s.projection = Mat4::orthographic_rh(-24., 24., -15., 15., 0.1, 100.);
    let mesh = Arc::new(shape::primitive("box"));
    let bounds = extent(&mesh);
    for j in 0..count {
        let local = Mat4::from_translation(glam::Vec3::new((j % 40) as f32, 0., (j / 40) as f32))
            * Mat4::from_scale(glam::Vec3::splat(0.65));
        s.parts.push((
            Id(Kind::Object, 1),
            Part {
                mesh: mesh.clone(),
                bounds,
                slot: j as i64,
                local,
                world: Mat4::from_translation(glam::Vec3::new(-22.5, 0., -12.)) * local,
                color: Vec4::new(0.9, 0.03, 0.01, 1.),
                ..Default::default()
            },
        ));
    }
    s
}

#[test]
fn moving_a_thousand_boxes_costs_the_same_upload_as_one_row() {
    let renderer = crate::Renderer::new().unwrap();
    let painter = Painter::new(&renderer);
    for count in [40, 1000] {
        let mut s = box_grid(count);
        s.lights.clear();
        let before = painter.rgba(&s, 192, 120).unwrap();
        assert_eq!(painter.copy_counts().1, count * 176 + 16);
        for (_, p) in &mut s.parts {
            p.world.w_axis.x += 0.375;
        }
        let moved = painter.rgba(&s, 192, 120).unwrap();
        assert!(before != moved);
        // カメラの奥行きと本描画。複製の転送は共通の移動量だけ。
        assert_eq!(painter.copy_counts(), (2, 16));
        assert!(moved == painter.rgba(&s, 192, 120).unwrap());
        assert_eq!(painter.copy_counts(), (2, 0));
    }
}

#[test]
fn colored_edited_and_transparent_boxes_keep_their_pixels_and_shadows() {
    let renderer = crate::Renderer::new().unwrap();
    let painter = Painter::new(&renderer);
    let single = Painter::new(&renderer);
    single.separate_copies();
    let mut s = box_grid(5);
    s.projection = Mat4::orthographic_rh(-4., 4., -3., 3., 0.1, 100.);
    for (j, (_, p)) in s.parts.iter_mut().enumerate() {
        let pos = glam::Vec3::new(j.min(3) as f32 * 1.4, if j == 4 { 2. } else { 1. }, 0.);
        p.local = Mat4::from_translation(pos);
        p.world = Mat4::from_translation(glam::Vec3::new(-2., 0., 0.)) * p.local;
        if j % 2 == 1 {
            p.color = Vec4::new(0.01, 0.3, 0.9, 1.);
        }
        if j >= 3 {
            p.color.w = 0.5;
        }
    }
    let mut floor = s.parts[0].1.clone();
    floor.mesh = Arc::new((*floor.mesh).clone());
    floor.world = Mat4::from_scale(glam::Vec3::new(7., 0.1, 5.));
    floor.color = Vec4::splat(1.);
    s.parts.push((Id(Kind::Object, 2), floor));
    let compare = |s: &Scene| {
        let pixels = painter.rgba(s, 128, 96).unwrap();
        assert!(pixels == single.rgba(s, 128, 96).unwrap());
        assert!(
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[0] > p[2].saturating_add(40))
        );
        pixels
    };
    let original = compare(&s);
    s.parts[1].1.world.w_axis.z += 1.25;
    let edited = compare(&s);
    assert!(original != edited);
    s.shadow = false;
    let both = compare(&s);
    assert!(edited != both);
    s.parts.remove(4);
    assert!(compare(&s) != both);
}
