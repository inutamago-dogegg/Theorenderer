use std::fs;
use theo_core::{Editor, FIRST, Op, Project, Value, psd};
#[path = "../../core/src/psd/fixture.rs"]
mod fixture;

#[test]
fn imported_picture_matches_psd_and_reloads_without_moving() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!(
            "psd-render-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir_all(&root).unwrap();
    let path = root.join("layers.psd");
    let bytes = fixture::sample(0, 255, |_| unreachable!());
    fs::write(&path, &bytes).unwrap();
    let load = || {
        psd::start(path.clone())
            .unwrap()
            .worker
            .join()
            .unwrap()
            .unwrap()
    };
    let doc = load();
    let mut e = Editor::new(Project::new("空".into(), 1, 1).unwrap());
    let ops = doc
        .operations(
            e.project(),
            &root,
            FIRST,
            1,
            None,
            render::lettering::encode,
        )
        .unwrap();
    e.manual(ops).unwrap();
    let renderer = render::Renderer::new().unwrap();
    let frame = renderer.frame(e.project(), 0.).unwrap();
    for (v, expected) in frame[..3].iter().zip(&bytes[bytes.len() - 3..]) {
        assert!(v.abs_diff(*expected) <= 1)
    }
    assert_eq!(frame[3], 255);
    e.undo();
    assert_eq!(e.project().layers().len(), 1);
    e.redo();
    let ids = [e.project().layers()[1].uid(), e.project().layers()[2].uid()];
    let top = ids[1];
    e.manual(vec![
        Op::Set(top.at("position.x"), Value::Number(2.)),
        Op::Set(top.at("visible"), Value::Bool(false)),
        Op::Set(top.at("width"), Value::Number(4.)),
    ])
    .unwrap();
    let saved = root.join("saved");
    let writer = theo_core::storage::Writer::new(saved.clone());
    writer
        .submit(e.project(), theo_core::storage::Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    drop(writer);
    let mut e = Editor::new(theo_core::storage::open(&saved).unwrap());
    let old = e.project().layer(top).unwrap().values["image"].clone();
    let changed = fixture::sample(0, 32, |_| unreachable!());
    fs::write(&path, &changed).unwrap();
    let root = saved;
    let ops = load()
        .operations(
            e.project(),
            &root,
            FIRST,
            1,
            Some(&ids),
            render::lettering::encode,
        )
        .unwrap();
    e.manual(ops).unwrap();
    let l = e.project().layer(top).unwrap();
    assert!(!l.visible);
    assert_eq!(l.values["position.x"], Value::Number(2.));
    assert_eq!(l.values["width"], Value::Number(4.));
    assert_ne!(l.values["image"], old);
    e.undo();
    assert_eq!(e.project().layer(top).unwrap().values["image"], old);
    assert_eq!(fs::read(path).unwrap(), changed);
}

#[test]
fn flattened_picture_undo_restores_blank_size_and_existing_art_stays_centered() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!(
            "psd-flat-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir_all(&root).unwrap();
    let path = root.join("flat.psd");
    // 自作の一画素の全体画像だけを残す。
    let mut file = fixture::sample(0, 255, |_| unreachable!());
    file.truncate(34);
    file.extend([0, 0, 0, 0, 0, 0, 64, 0, 191]);
    fs::write(&path, file).unwrap();
    let place = |e: &mut Editor| {
        let anchor = e.project().layers()[0].uid();
        psd::read(path.clone(), Default::default())
            .unwrap()
            .prepare(path.clone(), &root, render::lettering::encode, |_| {})
            .unwrap()
            .apply(e, FIRST, anchor, None)
            .unwrap();
    };
    let mut e = Editor::new(Project::new("白紙".into(), 9, 7).unwrap());
    let before = e.project().layers().to_vec();
    place(&mut e);
    assert_eq!(e.project().size(), (1, 1));
    assert_eq!(e.project().layers().len(), 1);
    assert_eq!(e.project().layers()[0].extra["psdMark"], "一枚の画像");
    e.undo();
    assert_eq!(e.project().size(), (9, 7));
    assert_eq!(e.project().layers(), before);
    e.workspace().brush.diameter = 2.;
    e.begin([1., 1.]).unwrap();
    e.finish(false);
    let drawing = e.project().layers()[0].clone();
    place(&mut e);
    assert_eq!(e.project().size(), (9, 7));
    assert_eq!(e.project().layers()[0], drawing);
    let image = &e.project().layers()[1];
    assert_eq!(image.values["position.x"], Value::Number(4.));
    assert_eq!(image.values["position.y"], Value::Number(3.));
}
