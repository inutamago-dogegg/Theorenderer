use super::*;
use theo_core::{Cache, Editor, FIRST, evaluate, storage};
const OBJ: Id = Id(Kind::Object, 1);
const PAINT: Id = Id(Kind::Paint, 1);

fn setup() -> (Editor, Scene) {
    let mut e = Editor::new(Project::new("布".into(), 64, 64).unwrap());
    let cam = Id(Kind::Camera, 1);
    e.manual(vec![
        Op::Create(Item::new(cam, Some(FIRST)).with("position.z", Value::Number(4.))),
        Op::Set(FIRST.at("camera"), Value::Ref(Some(cam))),
        Op::Create(
            Item::new(OBJ, Some(FIRST))
                .with("shape", Value::Choice("box".into()))
                .with("size", Value::Vec3([2.; 3])),
        ),
    ])
    .unwrap();
    let mut cache = Cache::default();
    let f = evaluate(e.project(), FIRST, 0.0.into(), &mut cache).unwrap();
    let s = scene(e.project(), f).unwrap();
    let item = begin(&s, f, PAINT, FIRST, Id(Kind::Layer, 1), OBJ).unwrap();
    e.manual(vec![Op::Create(item)]).unwrap();
    (e, s)
}
fn pen() -> Pen {
    Pen {
        width: 3.,
        color: [255, 64, 0, 255],
        lift: 0.,
    }
}

// 下辺を一つ目の骨に固定し、頂点を二つ目の骨で手前に倒す。
fn cloth() -> Vec<u8> {
    let mut data = vec![];
    for x in [-1f32, -1., 0., 1., -1., 0., 0., 1., 0.] {
        data.extend(x.to_le_bytes())
    }
    data.extend([0u8, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]);
    for _ in 0..3 {
        for x in [1f32, 0., 0., 0.] {
            data.extend(x.to_le_bytes())
        }
    }
    for x in [
        0f32, 1., 0., 0., 0., 1., 0.5, 0., 0., 0.8660254, 0., 0., 0., 0., 0., 0., 0.5, 0., 0., 0.,
        1.,
    ] {
        data.extend(x.to_le_bytes())
    }
    assert_eq!(data.len(), 180);
    let mut json=br#"{
    "asset":{"version":"2.0"},"scenes":[{"nodes":[0,1]}],
    "nodes":[{"mesh":0,"skin":0},{"children":[2]},{}],"skins":[{"joints":[1,2]}],
    "animations":[{"samplers":[{"input":3,"output":4},{"input":3,"output":6}],
    "channels":[{"sampler":0,"target":{"node":2,"path":"rotation"}},{"sampler":1,"target":{"node":0,"path":"weights"}}]}],
    "meshes":[{"weights":[0],"primitives":[{"attributes":{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2},"targets":[{"POSITION":5}]}]}],
    "buffers":[{"byteLength":180}],
    "bufferViews":[{"buffer":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":12},
    {"buffer":0,"byteOffset":48,"byteLength":48},{"buffer":0,"byteOffset":96,"byteLength":8},
    {"buffer":0,"byteOffset":104,"byteLength":32},{"buffer":0,"byteOffset":136,"byteLength":36},{"buffer":0,"byteOffset":172,"byteLength":8}],
    "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[-1,-1,0],"max":[1,1,0]},
    {"bufferView":1,"componentType":5121,"count":3,"type":"VEC4"},
    {"bufferView":2,"componentType":5126,"count":3,"type":"VEC4"},
    {"bufferView":3,"componentType":5126,"count":2,"type":"SCALAR","min":[0],"max":[1]},
    {"bufferView":4,"componentType":5126,"count":2,"type":"VEC4"},
    {"bufferView":5,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[0.5,0,0]},
    {"bufferView":6,"componentType":5126,"count":2,"type":"SCALAR"}]}"#.to_vec();
    json.resize(json.len().next_multiple_of(4), 32);
    let mut bytes = vec![];
    for x in [
        0x46546c67u32,
        2,
        28 + (json.len() + data.len()) as u32,
        json.len() as u32,
        0x4e4f534a,
    ] {
        bytes.extend(x.to_le_bytes())
    }
    bytes.extend(json);
    bytes.extend(180u32.to_le_bytes());
    bytes.extend(0x004e4942u32.to_le_bytes());
    bytes.extend(data);
    bytes
}

#[test]
fn draw_in_two_poses_and_seek_on_bending_cloth() {
    let (mut e, mut s) = setup();
    let bytes = cloth();
    let pose = |s: &mut Scene, t| {
        s.parts = Model::morphed(&bytes, 0, t)
            .parts
            .into_iter()
            .map(|p| (OBJ, p))
            .collect();
        assert_eq!(s.parts.len(), 1);
    };
    for t in [0., 1.] {
        pose(&mut s, t);
        let op = append(
            &s,
            e.project().item(PAINT).unwrap(),
            (64, 64),
            &[[32., 32.], [34., 32.]],
            pen(),
        )
        .unwrap();
        e.manual(vec![op]).unwrap();
    }
    let lines = read(e.project().item(PAINT).unwrap()).unwrap();
    assert_eq!(lines.len(), 2);
    for t in [1., 0., 0.75, 0.25, 1.] {
        pose(&mut s, t);
        let mesh = faces(&s, OBJ).unwrap();
        let [a, b, c] = mesh[0];
        let normal = (b - a).cross(c - a).normalize();
        for line in &lines {
            for point in &line.points {
                let p = point.at(&mesh).unwrap();
                assert!((p - a).dot(normal).abs() < 1e-5);
            }
        }
        let angle = t * std::f32::consts::FRAC_PI_3;
        let expected = Vec3::new(t * 0.25, (angle.cos() - 1.) * 0.5, angle.sin() * 0.5);
        assert!(lines[0].points[0].at(&mesh).unwrap().distance(expected) < 1e-5);
    }
}

#[test]
fn save_reopen_and_undo_surface_line() {
    let (mut e, s) = setup();
    let op = append(
        &s,
        e.project().item(PAINT).unwrap(),
        (64, 64),
        &[[32.5, 32.5]],
        pen(),
    )
    .unwrap();
    e.manual(vec![op]).unwrap();
    let root = std::path::PathBuf::from(format!("../../target/face-lines-{}", std::process::id()));
    let writer = storage::Writer::new(root.clone());
    writer
        .submit(e.project(), storage::Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    drop(writer);
    let saved = storage::open(&root).unwrap();
    let pixel = |p: &Project| {
        let mut cache = Cache::default();
        let frame = evaluate(p, FIRST, 0.0.into(), &mut cache).unwrap();
        project(
            &crate::Input {
                draft: false,
                project: p,
                frame,
                layer: None,
            },
            p.item(PAINT).unwrap(),
            &vec![[0; 4]; 4096],
        )
        .unwrap()[32 * 64 + 32]
    };
    assert_eq!(pixel(&saved), pen().color);
    e.undo();
    assert_eq!(pixel(e.project()), [0; 4]);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn reordered_faces_then_missing_then_restored() {
    let (mut e, s) = setup();
    let op = append(
        &s,
        e.project().item(PAINT).unwrap(),
        (64, 64),
        &[[32., 32.], [34., 32.]],
        pen(),
    )
    .unwrap();
    e.manual(vec![op]).unwrap();
    let mut swapped = s.clone();
    for (_, part) in &mut swapped.parts {
        Arc::make_mut(&mut part.mesh).reverse()
    }
    let mut empty = s.clone();
    empty.parts.clear();
    let item = e.project().item(PAINT).unwrap();
    let at = |item: &Item, s: &Scene| {
        read(item).unwrap()[0].points[0]
            .at(&faces(s, OBJ).unwrap())
            .unwrap()
    };
    let original = at(item, &s);
    for (before, after, lost) in [
        (&s, &swapped, vec![]),
        (&swapped, &empty, vec![1]),
        (&empty, &s, vec![]),
    ] {
        let (op, missing) = rebind(e.project().item(PAINT).unwrap(), before, after, 0.01).unwrap();
        assert_eq!(missing, lost);
        e.manual(vec![op]).unwrap();
        let item = e.project().item(PAINT).unwrap();
        assert_eq!(unresolved(item, after).unwrap(), lost);
        if lost.is_empty() {
            assert!(at(item, after).distance(original) < 1e-5)
        }
    }
}

#[test]
fn reject_broken_line_without_replacing_the_drawing() {
    let (e, s) = setup();
    let item = e.project().item(PAINT).unwrap();
    for rows in [
        vec![[1., 3.]],
        vec![[65537., 3.], [0., 0.]],
        vec![[1., 3.], [0., 0.], [0., 0.], [2., 0.], [0., 0.], [0., 0.]],
    ] {
        let broken = item.clone().with(KEY, Value::Points(rows));
        assert!(append(&s, &broken, (64, 64), &[[32., 32.]], pen()).is_err());
    }
}
