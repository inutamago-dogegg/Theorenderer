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
    c.current_dir(dir);
    #[cfg(windows)]
    c.env_clear()
        .env("SystemRoot", std::env::var_os("SystemRoot").unwrap());
    c.env("THEORENDERER_SHELF", dir.join("clips"))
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

// No OS paths or user strings are used as names inside the project.
fn fixture(root: &Path) {
    let mut e = Editor::new(Project::new("CON:空/湖\\光.".into(), 131, 79).unwrap());
    for (name, color, diameter) in [("Sky", [11, 42, 123], 53.), ("sky", [245, 189, 25], 27.)] {
        e.edit(Edit::Add(name.into())).unwrap();
        let b = &mut e.workspace().brush;
        b.diameter = diameter;
        b.color = color;
        b.opacity = 193;
        e.begin([1.5, 5.5]).unwrap();
        e.line([130.5, 76.5]).unwrap();
        e.finish(false);
    }
    e.edit(Edit::Key(0., 0.)).unwrap();
    e.edit(Edit::Key(2., 255.)).unwrap();
    Writer::new(root.to_owned())
        .submit(e.project(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
}
fn rgba(file: &Path) -> Vec<u8> {
    let mut r = png::Decoder::new(std::io::BufReader::new(fs::File::open(file).unwrap()))
        .read_info()
        .unwrap();
    let mut bytes = vec![0; 131 * 79 * 4];
    let info = r.next_frame(&mut bytes).unwrap();
    assert_eq!(
        (info.width, info.height, info.color_type, info.bit_depth),
        (131, 79, png::ColorType::Rgba, png::BitDepth::Eight)
    );
    bytes
}
fn compare_png(a: &Path, b: &Path) {
    let (a, b) = (rgba(a), rgba(b));
    let diff: Vec<_> = a.iter().zip(b).map(|(x, y)| x.abs_diff(y)).collect();
    let count = diff
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px.iter().any(|&c| c != 0))
        .count();
    let max = diff.iter().max().unwrap();
    let mean = diff.iter().map(|&x| u64::from(x)).sum::<u64>() as f64 / diff.len() as f64;
    println!("PNG 違う画素 {count}/10349 最大差 {max} 平均絶対差 {mean:.9} (RGBA)");
    assert_eq!(count, 0);
}
#[test]
fn portable_project() {
    let dir = std::env::var_os("CROSS_OUTPUT")
        .map(PathBuf::from)
        .unwrap_or_else(temp);
    fs::create_dir_all(&dir).unwrap();
    let dir = dir.canonicalize().unwrap();
    let peer = std::env::var_os("CROSS_INPUT").map(PathBuf::from);
    if let Some(ref path) = peer {
        compare_png(
            &path.join("windows/output.png"),
            &path.join("linux/output.png"),
        );
    }
    let source = peer
        .as_ref()
        .map(|p| p.join(if cfg!(windows) { "linux" } else { "windows" }))
        .unwrap_or_else(|| dir.clone());
    let root = source.join("project");
    if peer.is_none() {
        fixture(&root);
    }
    let p = open(&root).unwrap();
    assert_eq!(p.name, "CON:空/湖\\光.");
    assert_eq!(p.layers()[1].name, "Sky");
    assert_eq!(p.layers()[2].name, "sky");
    let out = dir.join("output.png");
    let result = cli(&dir)
        .arg("render")
        .arg(root.canonicalize().unwrap())
        .args(["--time", "1", "--out"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let bytes = rgba(&out);
    assert!(
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[3] > 0 && p[3] < 255)
    );
    if peer.is_some() {
        compare_png(&source.join("output.png"), &out);
    }
}
