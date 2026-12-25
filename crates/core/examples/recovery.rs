use std::{fs, path::Path, time::Instant};
use theo_core::{
    Edit, Editor, Project,
    storage::{Mode, Writer},
};
fn bytes(dir: &Path) -> u64 {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let p = e.unwrap().path();
            if p.is_dir() {
                bytes(&p)
            } else {
                p.metadata().unwrap().len()
            }
        })
        .sum()
}
fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/tmp")
        .join(format!(
            "recovery-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir_all(root.parent().unwrap()).unwrap();
    let mut e = Editor::new(Project::new("計測".into(), 3840, 2160).unwrap());
    for i in 0..10 {
        if i > 0 {
            e.edit(Edit::Add(format!("層{i}"))).unwrap()
        }
        e.workspace().brush.color = [i, 40, 99];
        e.workspace().brush.diameter = 4600.;
        e.begin([1920., 1080.]).unwrap();
        e.finish(false);
    }
    let writer = Writer::new(root.clone());
    writer
        .submit(e.project(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let before = bytes(&root);
    e.workspace().brush.color = [255, 0, 0];
    e.workspace().brush.diameter = 200.;
    e.begin([200., 200.]).unwrap();
    e.line([232., 200.]).unwrap();
    let tiles = e.finish(false);
    let start = Instant::now();
    writer
        .submit(e.project(), Mode::Recovery)
        .recv()
        .unwrap()
        .unwrap();
    println!(
        "tiles={tiles}, elapsed={:?}, bytes={}, initial={before}",
        start.elapsed(),
        bytes(&root) - before
    );
    assert_eq!(
        theo_core::storage::resume(&root).unwrap().project,
        *e.project()
    );
}
