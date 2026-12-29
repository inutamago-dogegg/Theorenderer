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
