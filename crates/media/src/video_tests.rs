use super::*;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name)
}

#[test]
fn movie_fixture_size() {
    let bytes: u64 = fs::read_dir(fixture(""))
        .unwrap()
        .map(|entry| entry.unwrap().metadata().unwrap().len())
        .sum();
    assert!(bytes <= 1_000_000, "{bytes} bytes");
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn native_movie() {
    if std::env::var_os("THEO_NATIVE_ONLY").is_none() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("native-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert!(
            Command::new(std::env::current_exe().unwrap())
                .arg("movie")
                .env("THEO_NATIVE_ONLY", "1")
                .env("PATH", dir)
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    let path = fixture("long.mp4");
    let mut v = Video::open(&path, Cancel::default()).unwrap();
    assert_eq!(v.backend(), native::BACKEND);
    assert_eq!(v.at(543.45).unwrap().seconds, 543.4);
    let error = Video::open(&fixture("odd.mkv"), Cancel::default())
        .err()
        .unwrap()
        .to_string();
    assert!(error.contains(native::NAME) && error.contains("ffprobe"));
}

#[cfg(target_os = "linux")]
#[test]
fn missing_movie_tools() {
    let error = launch(&mut Command::new(fixture("missing-ffprobe")))
        .err()
        .unwrap();
    assert_eq!(error.kind(), io::ErrorKind::Unsupported);
    assert!(error.to_string().contains("sudo apt install ffmpeg"));
}

#[cfg(target_os = "linux")]
#[test]
fn fallback_movie() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/tmp")
        .join(format!("movie-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let fallback = dir.join("資料.mkv");
    fs::copy(fixture("odd.mkv"), &fallback).unwrap();
    let cancel = Cancel::default();
    let mut video = Video::open(&fallback, cancel.clone()).unwrap();
    assert_eq!(video.backend(), Backend::Ffmpeg);
    assert_eq!(video.fallback_reason(), None);
    assert_eq!((video.info.width, video.info.height), (97, 65));
    assert_eq!(video.at(0.99).unwrap().seconds, 0.8);
    assert_eq!(video.previous().unwrap().unwrap().seconds, 0.6);
    cancel.cancel();
    assert!(video.next_frame().is_err());
    drop(video);
    fs::remove_file(&fallback).unwrap();
    assert_eq!(
        Video::open(&fallback, Cancel::default())
            .err()
            .unwrap()
            .kind(),
        io::ErrorKind::NotFound
    );
    fs::write(&fallback, b"invalid movie").unwrap();
    let err = Video::open(&fallback, Cancel::default())
        .err()
        .unwrap()
        .to_string();
    assert!(err.contains("形式"));
    assert_eq!(fs::read(&fallback).unwrap(), b"invalid movie");
}

#[test]
fn rotated_movie() {
    for (matrix, range) in [("bt709", "tv"), ("smpte170m", "pc")] {
        let mut v = Video::open(&fixture(&format!("{matrix}.mp4")), Cancel::default()).unwrap();
        #[cfg(any(windows, target_os = "macos"))]
        assert_eq!(v.backend(), native::BACKEND, "{:?}", v.fallback_reason());
        assert_eq!((v.info.width, v.info.height), (64, 96));
        assert_eq!(v.info.rotation, 90);
        assert_eq!(v.next_frame().unwrap().unwrap().seconds, 0.);
        assert_eq!(v.at(0.45).unwrap().seconds, 0.3);
        assert_eq!(v.next_frame().unwrap().unwrap().seconds, 0.5);
        assert_eq!(v.previous().unwrap().unwrap().seconds, 0.3);
        let expected = image::open(fixture(&format!("{matrix}.png")))
            .unwrap()
            .into_rgba8();
        assert_eq!(expected.dimensions(), (64, 96 * 15));
        let (frames, remainder) = expected.as_chunks::<{ 64 * 96 * 4 }>();
        assert!(remainder.is_empty());
        for (i, pixels) in frames.iter().enumerate() {
            let frame = v.next_frame().unwrap().unwrap();
            assert_eq!(frame.seconds, (i + 5) as f64 / 10.);
            assert_eq!(frame.pixels.dimensions(), (64, 96));
            let diff = frame
                .pixels
                .iter()
                .zip(pixels)
                .map(|(a, b)| a.abs_diff(*b) as usize)
                .sum::<usize>() as f64
                / (96. * 64. * 3.);
            assert!(diff < 3., "{matrix} {range} {i} {diff}");
        }
        assert!(v.next_frame().unwrap().is_none());
        assert!(v.next_frame().unwrap().is_none());
        assert_eq!(v.at(1.99).unwrap().seconds, 1.9);
        assert!(v.next_frame().unwrap().is_none());
    }
}
