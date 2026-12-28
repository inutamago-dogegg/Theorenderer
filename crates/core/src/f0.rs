use super::*;
use Kind as K;
use Value::*;
use std::{
    collections::BTreeSet as Set,
    fs,
    path::{Path, PathBuf},
};
use storage::{Mode::*, Writer, open, resume, save};
const A: Id = Id(K::Object, 1);
const B: Id = Id(K::Object, 2);
const MAT: Id = Id(K::Material, 1);
const SLOT: Id = Id(K::Binding, 1);
const OTHER: Id = Id(K::Binding, 2);
const CAM: Id = Id(K::Camera, 1);
const SKY: Id = Id(K::Sky, 1);
const NODE: Id = Id(K::Node, 1);
const WIRE: Id = Id(K::Wire, 1);
const CORR: Id = Id(K::Correction, 1);
const VAR: Id = Id(K::Variant, 1);
const PIC: Id = Id(K::Asset, 1);
const REF: Id = Id(K::Reference, 1);
fn path() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
    fs::create_dir_all(&dir).unwrap();
    dir.join(format!(
        "f0-{}-{:?}-{}",
        std::process::id(),
        std::thread::current().id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}
fn scene(id: Id) -> Item {
    Item::new(id, Some(FIRST))
}
fn global(id: Id) -> Item {
    Item::new(id, None)
}
fn set(id: Id, k: &str, v: Value) -> Op {
    Op::Set(id.at(k), v)
}
fn y() -> Addr {
    B.at("position.y")
}
fn wire(id: Id, a: Addr, b: Addr) -> Op {
    Op::Create(scene(id).with("from", Address(a)).with("to", Address(b)))
}
fn basic() -> Editor {
    let mut e = Editor::new(Project::new("海岸".into(), 128, 64).unwrap());
    e.manual(vec![
        Op::Create(scene(A).with("name", Text("階段".into()))),
        Op::Create(
            scene(B)
                .with("parent", Ref(Some(A)))
                .with("position.y", Number(1.))
                .with("shape", Choice("sphere".into())),
        ),
        Op::Create(global(MAT).with("color", Color([1., 0., 0., 1.]))),
        Op::Create(
            scene(SLOT)
                .with("object", Ref(Some(A)))
                .with("material", Ref(Some(MAT))),
        ),
        Op::Create(
            scene(OTHER)
                .with("object", Ref(Some(B)))
                .with("material", Ref(Some(MAT)))
                .with("color", Color([0., 0., 1., 1.])),
        ),
        Op::Create(scene(SKY)),
        set(FIRST, "sky", Ref(Some(SKY))),
        Op::PutKey(Key::new(1, y(), 0.0.into(), Number(3.))),
    ])
    .unwrap();
    e
}
fn control(e: &mut Editor) {
    e.manual(vec![
        Op::Create(
            scene(NODE)
                .with("op", Choice("constant".into()))
                .with("input", Number(5.)),
        ),
        wire(WIRE, NODE.at("out"), y()),
        Op::Create(
            scene(CORR)
                .with("target", Address(y()))
                .with("delta", Number(2.)),
        ),
    ])
    .unwrap()
}
fn proposal(e: &mut Editor, ops: Vec<Op>) {
    let g = Grant {
        origin: Origin::Ai,
        direct: false,
        ..Grant::manual()
    };
    let b = e.project().batch(g.origin, ops);
    e.propose(scene(VAR).with("pinned", Bool(true)), b, &g)
        .unwrap()
}
fn complete() -> Editor {
    let mut e = basic();
    control(&mut e);
    let second = Id(K::Stage, 2);
    let camera2 = Id(K::Camera, 2);
    let mut ops = vec![
        Op::Create(global(second)),
        Op::Create(scene(CAM)),
        Op::Create(scene(camera2)),
        set(FIRST, "camera", Ref(Some(camera2))),
        Op::Create(scene(Id(K::Light, 1)).with("intensity", Number(2.))),
        Op::Create(
            global(Id(K::Effect, 1)).with("source", Text("float f(float x){return x;}".into())),
        ),
        Op::Create(
            scene(Id(K::EffectUse, 1))
                .with("effect", Ref(Some(Id(K::Effect, 1))))
                .with("object", Ref(Some(A))),
        ),
        Op::Asset(
            global(PIC).with("type", Choice("image".into())),
            Arc::new(vec![1, 2, 3]),
        ),
        Op::Create(
            global(REF)
                .with("asset", Ref(Some(PIC)))
                .with("source", Text("海辺".into())),
        ),
        Op::Create(
            global(Id(K::Note, 1))
                .with("reference", Ref(Some(REF)))
                .with("memo", Text("空".into())),
        ),
        Op::Create(
            global(Id(K::Note, 2))
                .with("reference", Ref(Some(REF)))
                .with("region", Points(vec![[0., 1.]])),
        ),
        Op::Create(
            scene(Id(K::Paint, 1))
                .with("object", Ref(Some(B)))
                .with("part", Text("表面".into())),
        ),
    ];
    let ink = Ink {
        version: 1,
        tip: "画像".into(),
        image: Some(PIC),
        color: [255; 4],
        spacing: 1.,
        pressure: vec![[0., 0.], [1., 1.]],
        scatter: 0.5,
        mix: 0.,
        seed: 7,
    };
    let line = Line {
        style: Default::default(),
        id: 1,
        ink,
        points: vec![Point {
            xy: [1., 2.],
            handles: [[0.; 2]; 2],
            width: 1.25,
            density: 0.8,
        }],
        closed: false,
        fill: None,
    };
    for (i, content) in [
        Content::Folder,
        Content::Folder,
        Content::Scene3D,
        Content::Vector(vec![line]),
        Content::Text,
        Content::Shape,
        Content::Image,
        Content::Raster,
    ]
    .into_iter()
    .enumerate()
    {
        let mut l = Layer::screen(
            i as u64 + 2,
            if i == 7 { second } else { FIRST },
            format!("層{i}"),
            content,
        );
        if (1..7).contains(&i) {
            l.parent = Some(Id(K::Layer, if i == 1 { 2 } else { 3 }))
        }
        if i == 1 {
            l.opacity = 121;
            l.blend = Blend::Multiply;
        }
        if i == 3 {
            l.clip = true;
            l.protect_alpha = true;
            l.mask = Some(Id(K::Layer, 1));
            l.blend = Blend::Add
        }
        if i == 4 {
            l.values.insert("text".into(), Text("夕方".into()));
        }
        if i == 6 {
            l.blend = Blend::Screen;
            l.values.insert("image".into(), Ref(Some(PIC)));
        }
        ops.push(Op::Layer(Box::new(l), i + 1));
    }
    e.manual(ops).unwrap();
    e.workspace().selected = 1;
    e.begin([3., 3.]).unwrap();
    e.finish(false);
    proposal(
        &mut e,
        vec![
            set(SKY, "top", Color([0., 0., 1., 1.])),
            set(A, "name", Text("別名".into())),
        ],
    );
    e
}
fn frame(p: &Project) -> Frame {
    let mut cache = Cache::default();
    evaluate(p, FIRST, 1.0.into(), &mut cache).unwrap();
    cache.into_frame().unwrap()
}
#[test]
fn t01_roundtrip() {
    let mut e = complete();
    let root = path();
    let p = e.project();
    save(&root, p, Create, |_| Ok(())).unwrap();
    let loaded = open(&root).unwrap();
    assert_eq!(p, &loaded);
    assert_eq!(frame(p), frame(&loaded));
    assert_eq!(loaded.layers_in(Id(K::Stage, 2)).count(), 1);
    assert_eq!(loaded.items(K::Note).count(), 2);
    assert_eq!(loaded.asset(PIC).unwrap(), [1, 2, 3]);
    assert_eq!(
        loaded.read_value(&FIRST.at("camera")),
        Ok(Ref(Some(Id(K::Camera, 2))))
    );
    assert!(
        e.manual(vec![set(FIRST, "camera", Ref(Some(Id(K::Camera, 9))))])
            .is_err()
    );
    assert_eq!(
        loaded.variant(VAR).unwrap().overlay().unwrap().layers[0].pixel(3, 3)[3],
        255
    );
}
#[test]
fn t02_replace() {
    let mut e = complete();
    e.manual(vec![
        set(A, "position.y", Number(4.)),
        set(B, "name", Text("木".into())),
        Op::Move(B, Some(A), 7),
        set(B, "shape", Choice("box".into())),
        set(MAT, "roughness", Number(0.7)),
        set(MAT, "color", Color([0., 1., 0., 1.])),
    ])
    .unwrap();
    let f = frame(e.project());
    assert_eq!(f.transforms[&B][1][3], 11.);
    assert_eq!(f.values[&OTHER.at("roughness")].value, Number(0.7));
    assert_ne!(
        f.values[&SLOT.at("color")].value,
        f.values[&OTHER.at("color")].value
    );
    assert_eq!(e.project.keys(&y())[0].id, 1);
    assert_eq!(
        e.project.read_value(&Id(K::Paint, 1).at("detached")),
        Ok(Bool(true))
    );
    e.manual(vec![Op::Clear(OTHER.at("color"))]).unwrap();
    assert_eq!(
        frame(e.project()).values[&OTHER.at("color")].value,
        Color([0., 1., 0., 1.])
    );
}
#[test]
fn t03_fields() {
    let e = basic();
    for addr in [y(), CAM.at("fov")] {
        let f = fields::lookup(&addr).unwrap();
        assert!(f.wire && f.key && f.correction);
        assert!(std::ptr::eq(
            f,
            fields::fields_for(addr.0.0)
                .find(|s| s.name == addr.1)
                .unwrap()
        ));
        assert!(!f.unit.is_empty() && !f.label.is_empty());
    }
    let mut results = vec![];
    for origin in [Origin::Screen, Origin::Cli, Origin::Ai] {
        let mut edit = Editor::new(e.project.clone());
        let b = edit.project.batch(origin, vec![Op::Set(y(), Number(9.))]);
        edit.apply(
            &Batch::decode(&serde_json::to_vec(&b).unwrap()).unwrap(),
            &Grant {
                origin,
                ..Grant::manual()
            },
        )
        .unwrap();
        assert_eq!(edit.project.read_value(&y()), Ok(Number(9.)));
        results.push(edit.project)
    }
    assert!(results.windows(2).all(|w| w[0] == w[1]));
    for v in [Text("3".into()), Number(f64::NAN), Number(1.5)] {
        assert!(
            Editor::new(e.project.clone())
                .manual(vec![set(MAT, "roughness", v)])
                .is_err()
        )
    }
}
#[test]
fn t04_sources() {
    let mut e = basic();
    control(&mut e);
    let get = |e: &Editor| frame(e.project()).values[&y()].clone();
    let r = get(&e);
    assert_eq!(r.value, Number(7.));
    assert_eq!(r.source, Source::Wire(WIRE, NODE.at("out")));
    assert!(!r.steps[1].active);
    e.set_at(FIRST, y(), 1.0.into(), Number(10.), true).unwrap();
    assert_eq!(get(&e).value, Number(10.));
    assert_eq!(e.project.keys(&CORR.at("delta"))[0].value, Number(3.));
    e.manual(vec![Op::Stop(CORR.at("delta"), 1.0.into())])
        .unwrap();
    assert_eq!(get(&e).value, Number(10.));
    e.undo();
    e.undo();
    e.manual(vec![Op::Stop(y(), 0.0.into())]).unwrap();
    assert_eq!(get(&e).value, Number(7.));
    assert_eq!(e.project.read_value(&y()), Ok(Number(3.)));
    e.undo();
    let mut c = Cache::default();
    evaluate(&e.project, FIRST, 1.0.into(), &mut c).unwrap();
    for (op, v) in [
        (Op::Remove(WIRE), 5.),
        (Op::DropKey(1), 3.),
        (Op::Remove(CORR), 1.),
    ] {
        e.manual(vec![op]).unwrap();
        assert_eq!(get(&e).value, Number(v));
        assert_eq!(
            evaluate(&e.project, FIRST, 1.0.into(), &mut c).unwrap(),
            &frame(&e.project)
        );
        assert!(!c.counts.transforms.contains_key(&A));
    }
}
#[test]
fn t05_keys() {
    let mut e = basic();
    let root = path();
    let put = |id, t, v| Op::PutKey(Key::new(id, y(), t, Number(v)));
    e.manual(vec![
        put(1, 2.0.into(), 210.),
        put(0, crate::Time::fraction(6, 2).unwrap(), 2.),
        put(0, 3.0.into(), 19.75),
    ])
    .unwrap();
    assert!(e.manual(vec![put(1, 3.0.into(), 5.)]).is_err());
    save(&root, e.project(), Create, |_| Ok(())).unwrap();
    let p = open(&root).unwrap();
    assert_eq!(p.keys(&y())[1].id, 2);
    for (t, n) in [(1., 210.), (2., 210.), (2.5, 114.875), (4., 19.75)] {
        assert_eq!(
            p.motion.sample(&y(), t.into()).unwrap().unwrap().0,
            Number(n)
        )
    }
}
#[test]
fn t06_reject() {
    let mut e = basic();
    control(&mut e);
    for bad in [
        set(A, "parent", Ref(Some(B))),
        wire(Id(K::Wire, 2), NODE.at("out"), NODE.at("input")),
        wire(Id(K::Wire, 2), y(), NODE.at("input")),
        Op::Remove(MAT),
        Op::Remove(A),
        Op::Remove(NODE),
        Op::Remove(B),
        set(WIRE, "from", Address(NODE.at("absent"))),
    ] {
        let old = e.project.clone();
        assert!(
            e.manual(vec![set(A, "name", Text("失敗".into())), bad])
                .is_err()
        );
        assert_eq!(old, e.project);
    }
    let mut invalid = e.project.clone();
    invalid
        .item_mut(A)
        .unwrap()
        .values
        .insert("parent".into(), Ref(Some(B)));
    assert_eq!(invalid.validate(), Err(CYCLE));
    let mut p = complete();
    assert!(
        p.manual(vec![set(
            Id(K::Layer, 2),
            "parent",
            Ref(Some(Id(K::Layer, 3)))
        )])
        .is_err()
    );
    assert!(
        p.manual(vec![
            set(Id(K::EffectUse, 1), "layer", Ref(Some(Id(K::Layer, 1)))),
            set(Id(K::EffectUse, 1), "mask", Ref(Some(Id(K::Layer, 1))))
        ])
        .is_err()
    );
}
#[test]
fn t07_history() {
    let mut e = basic();
    let start = e.project.clone();
    e.manual(vec![
        set(A, "name", Text("a".into())),
        set(B, "name", Text("b".into())),
    ])
    .unwrap();
    let after = e.project.clone();
    e.undo();
    assert!(e.project.same_art(&start));
    e.manual(vec![set(A, "name", Text("階段".into()))]).unwrap();
    e.begin([5., 5.]).unwrap();
    e.finish(true);
    assert!(e.can_redo());
    e.redo();
    assert!(e.project.same_art(&after));
    e.begin([2., 2.]).unwrap();
    e.line([96., 2.]).unwrap();
    e.finish(false);
    let t = e.project.layers[0].tiles[&1].clone();
    e.begin([2., 16.]).unwrap();
    e.finish(false);
    e.undo();
    assert!(Arc::ptr_eq(&t, &e.project.layers[0].tiles[&1]));
    e.redo();
    e.manual(vec![set(Id(K::Layer, 1), "fixed", Bool(true))])
        .unwrap();
    assert!(e.begin([0., 0.]).is_err());
    assert!(e.edit(Edit::Delete).is_err());
    e.manual(vec![set(Id(K::Layer, 1), "fixed", Bool(false))])
        .unwrap();
}

mod compare;
mod disk;

// 旧試験のバイト列も製品と同じ経路でファイルにする。
impl Op {
    #[allow(non_snake_case)]
    pub(crate) fn Asset(item: Item, bytes: Arc<Vec<u8>>) -> Self {
        let root = path();
        fs::create_dir(&root).unwrap();
        let source = root.join("input");
        fs::write(&source, bytes.as_slice()).unwrap();
        storage::import_asset(&root, &source, item)
            .unwrap()
            .finish()
            .unwrap()
    }
}
impl Project {
    fn asset(&self, id: Id) -> std::io::Result<Vec<u8>> {
        use std::io::Read;
        let mut data = Vec::new();
        self.asset_file(id)
            .unwrap()
            .open_verified()?
            .read_to_end(&mut data)?;
        Ok(data)
    }
}

#[test]
fn asset_lifecycle() {
    use std::io::{Read, Seek, SeekFrom};
    let root = path();
    let mut e = basic();
    save(&root, e.project(), Create, |_| Ok(())).unwrap();
    let source = root.join("input");
    let item = global(PIC).with("type", Choice("image".into()));
    let import = || storage::import_asset(&root, &source, item.clone()).unwrap();
    assert!(import().finish().is_err());
    fs::File::create(&source)
        .unwrap()
        .set_len(64 << 20)
        .unwrap();
    let job = import();
    job.cancel();
    assert!(job.finish().is_err());
    fs::write(&source, b"abcd").unwrap();
    let op = import().finish().unwrap();
    e.manual(vec![op]).unwrap();
    save(&root, e.project(), Save, |_| Ok(())).unwrap();
    e.undo();
    assert!(e.project().asset_file(PIC).is_err());
    for _ in 0..2 {
        save(&root, e.project(), Save, |_| Ok(())).unwrap();
    }
    e.redo();
    let (mut file, verification) = e.project().asset_file(PIC).unwrap().open_checked().unwrap();
    file.seek(SeekFrom::Start(2)).unwrap();
    let mut tail = [0; 2];
    file.read_exact(&mut tail).unwrap();
    assert_eq!(&tail, b"cd");
    verification.join().unwrap().unwrap();
    drop(file);
    save(&root, e.project(), Save, |_| Ok(())).unwrap();
    let dir = root.join("assets");
    let file = dir.join(digest(b"abcd"));
    fs::write(&file, b"bad!").unwrap();
    assert!(
        open(&root)
            .unwrap()
            .asset_file(PIC)
            .unwrap()
            .open_verified()
            .is_err()
    );
    assert!(import().finish().is_err());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    fs::write(&file, b"x").unwrap();
    assert_eq!(open(&root).unwrap().asset_issues()[0].0, PIC);
    fs::remove_file(file).unwrap();
    let p = open(&root).unwrap();
    assert_eq!(p.asset_issues()[0].0, PIC);
    assert!(p.item(A).is_ok());
    fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
fn peak_rss() -> usize {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn K32GetProcessMemoryInfo(handle: isize, counters: *mut usize, size: u32) -> i32;
    }
    // PROCESS_MEMORY_COUNTERS の先頭は DWORD 2個、次が PeakWorkingSetSize。
    let mut counters = [0usize; 10];
    let size = 8 + size_of::<[usize; 8]>();
    // 現在のプロセスの疑似ハンドルと、構造体全体を収める領域を渡す。
    assert_ne!(
        unsafe { K32GetProcessMemoryInfo(-1, counters.as_mut_ptr(), size as u32) },
        0
    );
    counters[8 / size_of::<usize>()]
}
#[test]
fn asset_open_cost() {
    use std::time::Instant;
    let mut medians = Vec::new();
    for bytes in [1u64 << 20, 3 << 30] {
        let root = path();
        let mut e = basic();
        save(&root, e.project(), Create, |_| Ok(())).unwrap();
        let dir = root.join("assets");
        fs::create_dir(&dir).unwrap();
        let hash = "0".repeat(64);
        let file = dir.join(&hash);
        fs::File::create(&file).unwrap().set_len(bytes).unwrap();
        let data = AssetFile::new(file, hash, bytes);
        e.manual(vec![Op::Imported(
            global(PIC).with("type", Choice("image".into())),
            data,
        )])
        .unwrap();
        save(&root, e.project(), Save, |_| Ok(())).unwrap();
        #[cfg(windows)]
        let before = peak_rss();
        let mut times = vec![];
        for _ in 0..5 {
            let start = Instant::now();
            let (writer, state) = Writer::open(root.clone()).unwrap();
            assert!(state.project.asset_issues().is_empty());
            times.push(start.elapsed());
            assert_eq!(state.project.asset_file(PIC).unwrap().bytes(), bytes);
            drop(writer);
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        times.sort();
        medians.push(times[2]);
        println!("{bytes} bytes: {:?}", times[2]);
        #[cfg(windows)]
        {
            let peak = peak_rss();
            println!("peak RSS {before} -> {peak}");
            assert!(peak - before < 512 << 20);
        }
        fs::remove_dir_all(root).unwrap();
    }
    assert!(medians[1] < medians[0] * 100 + std::time::Duration::from_secs(2));
}

#[test]
fn reference_roundtrip() {
    let mut e = complete();
    let video = Id(K::Reference, 2);
    let note = Id(K::Note, 3);
    let measurement = Id(K::Measurement, 1);
    let old = Text("元/動画.mp4".into());
    e.manual(vec![
        Op::Create(
            global(video)
                .with("path", old.clone())
                .with("type", Choice("video".into()))
                .with("order", Int(3))
                .with("preference", Text("好き".into()))
                .with("fit", Text("見送る".into())),
        ),
        Op::Create(
            global(note)
                .with("reference", Ref(Some(video)))
                .with("shape", Choice("rectangle".into()))
                .with("region", Points(vec![[2., 3.], [8., 9.]]))
                .with("start", Time(0.3.into()))
                .with("end", Time(0.5.into()))
                .with("category", Text("光".into()))
                .with("memo", Text("窓".into()))
                .with("hypothesis", Text("朝日".into()))
                .with("related", List(vec![Id(K::Note, 2), Id(K::Note, 1)])),
        ),
        Op::Create(
            global(measurement)
                .with("reference", Ref(Some(video)))
                .with("note", Ref(Some(note)))
                .with("summary", Text("白が半分".into()))
                .with("start", Time(0.3.into())),
        ),
    ])
    .unwrap();
    e.manual(vec![set(video, "path", Text("別/動画.mp4".into()))])
        .unwrap();
    e.undo();
    assert_eq!(e.project().read_value(&video.at("path")), Ok(old));
    assert!(
        e.manual(vec![set(video, "path", Text(String::new()))])
            .is_err()
    );
    let root = path();
    save(&root, e.project(), Create, |_| Ok(())).unwrap();
    assert_eq!(&open(&root).unwrap(), e.project());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn scene_material_roundtrip() {
    let mut e = complete();
    let light = Id(K::Light, 1);
    let mut ops = vec![
        set(MAT, "shading", Choice("flat".into())),
        set(SLOT, "repeat.x", Number(2.)),
        set(MAT, "offset.y", Number(-0.4)),
        set(FIRST, "toneMap", Choice("smooth".into())),
    ];
    if e.project().item(light).is_err() {
        ops.push(Op::Create(Item::new(light, Some(FIRST))));
    }
    ops.push(set(light, "softness", Number(0.37)));
    ops.push(set(light, "angle", Number(36.)));
    for key in [
        "normalImage",
        "metallicRoughnessImage",
        "emissiveImage",
        "occlusionImage",
    ] {
        ops.push(set(MAT, key, Ref(Some(PIC))));
    }
    e.manual(ops).unwrap();
    let root = path();
    save(&root, e.project(), Create, |_| Ok(())).unwrap();
    let p = open(&root).unwrap();
    assert_eq!(frame(e.project()), frame(&p));
    assert_eq!(
        frame(&p).values[&OTHER.at("normalImage")].value,
        Ref(Some(PIC))
    );
}

#[test]
fn f4_wave_and_gate_roundtrip() {
    let mut e = basic();
    let gate = Id(K::Node, 2);
    let gear = Id(K::Node, 3);
    let height = A.at("position.y");
    let angle = A.at("rotation.z");
    e.manual(vec![
        Op::Create(
            scene(NODE)
                .with("op", Choice("wave".into()))
                .with("input", Number(2.))
                .with("period", Number(4.))
                .with("offset", Number(3.)),
        ),
        wire(WIRE, NODE.at("out"), y()),
        Op::Create(
            scene(gate)
                .with("op", Choice("cycle".into()))
                .with("period", Number(4.))
                .with("input", Number(1.)),
        ),
        Op::Create(
            scene(gear)
                .with("op", Choice("multiply".into()))
                .with("other", Number(180.)),
        ),
        wire(Id(K::Wire, 2), gate.at("out"), height.clone()),
        wire(Id(K::Wire, 3), gate.at("out"), gear.at("input")),
        wire(Id(K::Wire, 4), gear.at("out"), angle.clone()),
    ])
    .unwrap();
    let f = frame(e.project());
    assert_eq!(f.values[&y()].value, Number(5.));
    assert!((f.values[&height].value.number().unwrap() - 0.5).abs() < 1e-9);
    assert!((f.values[&angle].value.number().unwrap() - 90.).abs() < 1e-9);
    e.set_at(FIRST, height.clone(), 1.0.into(), Number(2.), false)
        .unwrap();
    let root = path();
    save(&root, e.project(), Create, |_| Ok(())).unwrap();
    let loaded = open(&root).unwrap();
    assert_eq!(frame(&loaded), frame(e.project()));
    assert_eq!(frame(&loaded).values[&height].value, Number(2.));
    e.manual(vec![Op::Remove(WIRE)]).unwrap();
    assert_eq!(frame(e.project()).values[&y()].value, Number(3.));
    assert_eq!(e.project().read_value(&y()).unwrap(), Number(1.));
}
#[test]
fn f4_middle_and_colors() {
    let mut e = basic();
    let mut ops = vec![];
    for (j, op) in [
        "range",
        "curve",
        "gradient",
        "divide",
        "noise",
        "mix",
        "if",
        "subtract",
        "gray",
        "brightness",
    ]
    .iter()
    .enumerate()
    {
        ops.push(Op::Create(
            scene(Id(K::Node, j as u64 + 1))
                .with("op", Choice((*op).into()))
                .with("color", Color([1., 0., 0., 1.]))
                .with("end", Color([0., 0., 1., 1.])),
        ))
    }
    e.manual(ops).unwrap();
    let out = |i| Id(K::Node, i).at("out");
    let f = frame(e.project());
    assert_eq!(f.values[&out(1)].value, Number(50.));
    assert_eq!(f.values[&out(2)].value, Number(0.5));
    assert_eq!(f.values[&out(3)].value, Color([0.5, 0., 0.5, 1.]));
    assert_eq!(f.values[&out(4)].value, Number(0.));
    assert_eq!(f, frame(e.project()));
    for t in [0., 1.] {
        e.manual(vec![set(Id(K::Node, 3), "ratio", Number(t))])
            .unwrap();
        assert_eq!(
            frame(e.project()).values[&out(3)].value,
            Color([1. - t, 0., t, 1.])
        );
    }
}

#[test]
fn f42_position_drives_color_after_reopening() {
    let mut e = basic();
    let gray = Id(K::Node, 2);
    e.manual(vec![
        Op::Create(
            scene(NODE)
                .with("op", Choice("coordinate".into()))
                .with("purpose", Choice("material".into())),
        ),
        Op::Create(
            scene(gray)
                .with("op", Choice("gray".into()))
                .with("purpose", Choice("material".into())),
        ),
        wire(WIRE, A.at("position.x"), NODE.at("input")),
        wire(Id(K::Wire, 2), NODE.at("out"), gray.at("input")),
        wire(Id(K::Wire, 3), gray.at("out"), MAT.at("color")),
    ])
    .unwrap();
    let root = path();
    save(&root, e.project(), Create, |_| Ok(())).unwrap();
    let mut loaded = Editor::new(open(&root).unwrap());
    let mut cache = Cache::default();
    for x in [0., 0.25, 0.75] {
        if x != 0. {
            loaded
                .manual(vec![set(A, "position.x", Number(x))])
                .unwrap();
        }
        let f = evaluate(loaded.project(), FIRST, 0.0.into(), &mut cache).unwrap();
        assert_eq!(f.values[&SLOT.at("color")].value, Color([x, x, x, 1.]));
    }
}

#[test]
fn f42_time_color_and_fade_roundtrip() {
    let mut e = basic();
    let fun = Id(K::Node, 2);
    let gradient = Id(K::Node, 3);
    let effect = Id(K::Effect, 1);
    let usage = Id(K::EffectUse, 1);
    let layer = Id(K::Layer, 2);
    e.manual(vec![
        Op::Layer(
            Box::new(Layer::screen(2, FIRST, "題字".into(), Content::Text)),
            1,
        ),
        Op::Create(global(effect).with("type", Text("fade".into()))),
        Op::Create(
            scene(usage)
                .with("effect", Ref(Some(effect)))
                .with("layer", Ref(Some(layer))),
        ),
        Op::Create(scene(NODE).with("op", Choice("time".into()))),
        Op::Create(scene(fun).with("op", Choice("hlsl".into())).with(
            "source",
            Text("float f(float x){ return saturate(x*0.25); }".into()),
        )),
        Op::Create(
            scene(gradient)
                .with("purpose", Choice("material".into()))
                .with("op", Choice("gradient".into()))
                .with("color", Color([1., 0., 0., 1.]))
                .with("end", Color([0., 0., 1., 1.])),
        ),
        wire(WIRE, NODE.at("out"), fun.at("input")),
        wire(Id(K::Wire, 2), fun.at("out"), gradient.at("ratio")),
        wire(Id(K::Wire, 3), gradient.at("out"), MAT.at("color")),
        wire(Id(K::Wire, 4), fun.at("out"), usage.at("strength")),
    ])
    .unwrap();
    let p = e.project();
    let f = frame(p);
    assert_eq!(
        f.values[&SLOT.at("color")].value,
        Color([0.75, 0., 0.25, 1.])
    );
    assert_eq!(p.layer_opacity(&f, p.layer(layer).unwrap()).unwrap(), 191);
    assert_eq!(p.fade_alpha(&f, None), 1.);
    let root = path();
    save(&root, p, Create, |_| Ok(())).unwrap();
    assert_eq!(frame(&open(&root).unwrap()), f);
    let original_source = p.read_value(&fun.at("source")).unwrap();
    assert!(
        e.manual(vec![set(
            fun,
            "source",
            Text("float f(float x){return x+;}".into())
        )])
        .is_err()
    );
    assert_eq!(
        e.project().read_value(&fun.at("source")).unwrap(),
        original_source
    );
    assert_eq!(frame(e.project()), f);
    e.manual(vec![set(usage, "layer", Ref(None))]).unwrap();
    assert_eq!(e.project().fade_alpha(&frame(e.project()), None), 0.75);
    assert!(
        e.manual(vec![
            set(usage, "layer", Ref(Some(layer))),
            set(usage, "mask", Ref(Some(layer)))
        ])
        .is_err()
    );
}
