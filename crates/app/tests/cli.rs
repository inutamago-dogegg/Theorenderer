use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use theo_core::{
    Edit, Editor, Project,
    storage::{Mode, Writer, open},
};
fn temp() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/tmp")
        .join(format!(
            "cli-{}-{:?}-{}",
            std::process::id(),
            std::thread::current().id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}
fn cli(dir: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_theorenderer"));
    c.current_dir(dir)
        .env_clear()
        .env("SystemRoot", std::env::var_os("SystemRoot").unwrap())
        .env("THEORENDERER_CONFIG", dir.join("config"))
        .env("THEORENDERER_PROJECTS", dir.join("projects"))
        .env("TEMP", dir)
        .env("TMP", dir);
    if render::warp_only() {
        c.env("THEORENDERER_WARP", "1");
    }
    c
}
#[test]
fn cli_matches_screen() {
    let dir = temp();
    let root = dir.join("作品");
    let mut e = Editor::new(Project::new("透過".into(), 67, 37).unwrap());
    e.workspace().brush.color = [255, 0, 0];
    e.workspace().brush.diameter = 16.;
    e.begin([16.5, 16.5]).unwrap();
    e.finish(false);
    e.edit(Edit::Add("青".into())).unwrap();
    e.workspace().brush.color = [0, 0, 255];
    e.workspace().brush.diameter = 6.;
    e.begin([16.5, 16.5]).unwrap();
    e.finish(false);
    e.edit(Edit::Key(0., 0.)).unwrap();
    e.edit(Edit::Key(2., 255.)).unwrap();
    e.edit(Edit::Add("非表示".into())).unwrap();
    e.begin([16.5, 16.5]).unwrap();
    e.finish(false);
    e.edit(Edit::Visible(false)).unwrap();
    Writer::new(root.clone())
        .submit(e.project(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let (owner, _) = Writer::open(root.clone()).unwrap();
    let p = open(&root).unwrap();
    let renderer = render::Renderer::new().unwrap();
    let frame = renderer.frame(&p, 1.).unwrap();
    let pixel = |x: usize, y: usize| &frame[(y * 67 + x) * 4..][..4];
    assert_eq!(pixel(16, 16), [127, 0, 128, 255]);
    assert_eq!(pixel(24, 16), [255, 0, 0, 128]);
    assert_eq!(pixel(25, 16), [0; 4]);
    for px in frame.as_chunks::<4>().0 {
        if px[3] > 0 && px[3] < 255 {
            assert_eq!(px[..3], [255, 0, 0]);
        }
    }
    assert_eq!(
        renderer.frame(&p, 0.).unwrap()[(16 * 67 + 16) * 4..][..4],
        [255, 0, 0, 255]
    );
    let output = cli(&dir)
        .args(["render", "作品", "--time", "1", "--out", "絵.png"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let mut reader = png::Decoder::new(std::io::BufReader::new(
        fs::File::open(dir.join("絵.png")).unwrap(),
    ))
    .read_info()
    .unwrap();
    let mut png = vec![0; 67 * 37 * 4];
    let info = reader.next_frame(&mut png).unwrap();
    assert_eq!(
        (info.width, info.height, info.color_type),
        (67, 37, png::ColorType::Rgba)
    );
    assert_eq!(frame, png);
    owner.submit(&p, Mode::Recovery).recv().unwrap().unwrap();
    println!(
        "{} 67×37 全 {} バイト一致。{}",
        renderer.name(),
        frame.len(),
        dir.display()
    );
}
#[test]
fn cli_errors() {
    let dir = temp();
    for (args, reason) in [
        (vec!["render"], "使い方"),
        (
            vec!["render", "作品", "--time", "NaN", "--out", "out.png"],
            "時刻",
        ),
        (
            vec!["render", "作品", "--time", "0", "--out", "out.png"],
            "作品を開けません",
        ),
    ] {
        let result = cli(&dir).args(args).output().unwrap();
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains(reason));
        assert!(!dir.join("out.png").exists());
    }
}
