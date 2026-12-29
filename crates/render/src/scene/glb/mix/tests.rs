use super::*;
use theo_core::{
    Cache, Editor, FIRST, Item, Op, Project, evaluate,
    motion_mix::{Clip, read},
    storage,
};

// 腰→腕→手。三角形の最初の頂点を手、残りを腰に結ぶ。
fn rig(hip: &str, hand: &str) -> Vec<u8> {
    let mut bin = Vec::new();
    for x in [0f32, 0., 0., 1., 0., 0., 0., 1., 0.] {
        bin.extend(x.to_le_bytes());
    }
    bin.extend([1u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    for _ in 0..3 {
        for x in [1f32, 0., 0., 0.] {
            bin.extend(x.to_le_bytes());
        }
    }
    for x in [0f32, 1., 0., 0., 0., 4., 0., 0., 8., 0., 0., 8., 0., 0.] {
        bin.extend(x.to_le_bytes());
    }
    compressed::fixture(
        &serde_json::json!({
            "asset":{"version":"2.0"},"scenes":[{"nodes":[0,3]}],
            "nodes":[{"name":hip,"children":[1]},{"name":"腕","children":[2]},{"name":hand},{"mesh":0,"skin":0,"name":"布"}],
            "skins":[{"joints":[0,2]}],
            "meshes":[{"primitives":[{"attributes":{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2}}]}],
            "buffers":[{"byteLength":152}],
            "bufferViews":[{"buffer":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":12},
            {"buffer":0,"byteOffset":48,"byteLength":48},{"buffer":0,"byteOffset":96,"byteLength":8},
            {"buffer":0,"byteOffset":104,"byteLength":24},{"buffer":0,"byteOffset":128,"byteLength":24}],
            "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]},
            {"bufferView":1,"componentType":5121,"count":3,"type":"VEC4"},
            {"bufferView":2,"componentType":5126,"count":3,"type":"VEC4"},
            {"bufferView":3,"componentType":5126,"count":2,"type":"SCALAR","min":[0],"max":[1]},
            {"bufferView":4,"componentType":5126,"count":2,"type":"VEC3"},
            {"bufferView":5,"componentType":5126,"count":2,"type":"VEC3"}],
            "animations":[{"samplers":[{"input":3,"output":4}],"channels":[{"sampler":0,"target":{"node":0,"path":"translation"}}]},
            {"samplers":[{"input":3,"output":5}],"channels":[{"sampler":0,"target":{"node":0,"path":"translation"}},{"sampler":0,"target":{"node":2,"path":"translation"}}]}]
        }),
        &bin,
    )
}

fn clip(index: usize) -> Clip {
    Clip {
        source: None,
        index,
        start: 0.,
        length: 2.,
        speed: 1.,
        repeat: false,
        blend: true,
        overlay: None,
    }
}

fn vertices(p: &Project, mix: &Mix, t: f64) -> [f32; 2] {
    let mut cache = Cache::default();
    let f = evaluate(p, FIRST, t.into(), &mut cache).unwrap();
    let m = Model::mixed(&rig("腰", "手"), mix, f, 0, 0., false).unwrap();
    let mesh = &m.parts[0].mesh;
    [mesh[0][0], mesh[1][0]]
}

#[test]
fn crossing_and_seeking_use_the_same_pose() {
    let p = Project::new("布".into(), 64, 64).unwrap();
    let mix = Mix(vec![
        clip(0),
        Clip {
            start: 1.,
            ..clip(1)
        },
    ]);
    assert_eq!(vertices(&p, &mix, 1.5), [10., 7.]);
    assert_eq!(vertices(&p, &mix, 2.), [16., 9.]);
    assert_eq!(vertices(&p, &mix, 1.5), [10., 7.]);
    let looped = Mix(vec![Clip {
        repeat: true,
        speed: 2.,
        ..clip(0)
    }]);
    assert_eq!(vertices(&p, &looped, 0.46875), [3.75, 4.75]);
    assert_eq!(vertices(&p, &looped, 0.5), [0., 1.]);
    let arm = Mix(vec![
        clip(0),
        Clip {
            overlay: Some((1, 0.25)),
            ..clip(1)
        },
    ]);
    assert_eq!(vertices(&p, &arm, 0.5), [4., 3.]);
}

#[test]
fn ambiguous_or_missing_names_are_listed() {
    let target = rig("腰", "手");
    let report = inspect_motion(&target, Some(&rig("腕", "指"))).unwrap();
    assert_eq!(report.matched, [(3, 3)]);
    assert_eq!(report.source_only.len(), 3);
    assert_eq!(report.target_only.len(), 3);
    assert!(inspect_motion(&target, Some(b"glTF")).is_err());
}

#[test]
fn saved_external_hand_motion_keeps_the_walk_and_undo_restores_single_playback() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/tmp")
        .join(format!(
            "mix-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    std::fs::create_dir_all(&root).unwrap();
    let dir = root.join("布");
    let writer = storage::Writer::new(dir.clone());
    let mut e = Editor::new(Project::new("布".into(), 64, 64).unwrap());
    writer
        .submit(e.project(), storage::Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let asset = |i| Id(Kind::Asset, i);
    let id = Id(Kind::Object, 1);
    for (i, name) in [(1, "腰"), (2, "根")] {
        let path = root.join(format!("{i}.glb"));
        std::fs::write(&path, rig(name, "手")).unwrap();
        let item = Item::new(asset(i), None).with("type", Value::Choice("glb".into()));
        e.manual(vec![
            storage::import_asset(&dir, &path, item)
                .unwrap()
                .finish()
                .unwrap(),
        ])
        .unwrap();
    }
    e.manual(vec![Op::Create(
        Item::new(id, Some(FIRST))
            .with("shape", Value::Choice("glb".into()))
            .with("model", Value::Ref(Some(asset(1))))
            .with("motionHold", Value::Number(0.25)),
    )])
    .unwrap();
    let mix = Mix(vec![
        clip(0),
        Clip {
            source: Some(asset(2)),
            overlay: Some((1, 0.25)),
            ..clip(1)
        },
    ]);
    e.manual(vec![Op::PutKey(theo_core::Key::new(
        1,
        id.at("position.x"),
        0.5.into(),
        Value::Number(3.),
    ))])
    .unwrap();
    e.set_motion_mix(id, mix.clone()).unwrap();
    let mut invalid = mix.clone();
    invalid.0[0].speed = f64::NAN;
    assert!(e.set_motion_mix(id, invalid).is_err());
    writer
        .submit(e.project(), storage::Mode::Save)
        .recv()
        .unwrap()
        .unwrap();
    drop(writer);
    let saved = storage::open(&dir).unwrap();
    let mut cache = Cache::default();
    let f = evaluate(&saved, FIRST, 0.5.into(), &mut cache).unwrap();
    assert_eq!(f.motion_mixes[&id], mix);
    assert_eq!(f.transforms[&id][0][3], 3.);
    assert_eq!(vertices(&saved, &f.motion_mixes[&id], 0.5), [4., 3.]);
    e.undo();
    let item = e.project().item(id).unwrap();
    assert!(read(item).unwrap().is_none());
    assert_eq!(item.values["motionHold"], Value::Number(0.25));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn only_moving_bones_decide_whether_a_clip_can_be_placed() {
    let target = rig("腰", "手");
    let partial = inspect_motion(&target, Some(&rig("腰", "指"))).unwrap();
    assert_eq!(partial.animated[1].0, vec![0]);
    assert_eq!(partial.animated[1].1, vec!["指"]);
    // 腕と布の名前が合っていても、その二つは動かない。
    let unrelated = inspect_motion(&target, Some(&rig("背", "指"))).unwrap();
    assert!(unrelated.animated.iter().all(|(bones, _)| bones.is_empty()));
}
