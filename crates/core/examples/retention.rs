use std::{
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use theo_core::{
    Editor, Project,
    storage::{Mode, Writer, resume},
};
fn bytes(p: &Path) -> u64 {
    if p.is_file() {
        return p.metadata().unwrap().len();
    }
    fs::read_dir(p)
        .unwrap()
        .map(|e| bytes(&e.unwrap().path()))
        .sum()
}
fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/tmp")
        .join(format!(
            "retention-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir_all(root.parent().unwrap()).unwrap();
    let mut e = Editor::new(Project::new("残量".into(), 1536, 64).unwrap());
    let writer = Writer::new(root.clone());
    writer
        .submit(e.project(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let mut peak = 0;
    for i in 0..360 {
        let n = 24 - i % 24;
        e.workspace().brush.color = [(i % 251) as u8, (i / 251) as u8, 100];
        e.begin([32., 32.]).unwrap();
        e.line([(64 * n - 32) as f32, 32.]).unwrap();
        assert_eq!(e.finish(false), n);
        writer
            .submit(e.project(), Mode::Recovery)
            .recv()
            .unwrap()
            .unwrap();
        let size = bytes(&root);
        peak = peak.max(size);
        let entries = fs::read_dir(&root)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect::<Vec<_>>();
        let packs = entries
            .iter()
            .filter(|p| p.extension().is_some_and(|e| e == "tiles"))
            .count();
        let dirs = entries.iter().filter(|p| p.is_dir()).count();
        assert!(dirs == 2 && packs <= 24);
        if i == 0 || i == 23 || i == 119 || i == 239 || i == 359 {
            println!(
                "strokes={} live={} size={size} peak={peak} packs={packs} revisions={dirs}",
                i + 1,
                e.project().layers()[0].tiles().len() * 16384
            );
            assert_eq!(resume(&root).unwrap().project, *e.project());
        }
    }
}
