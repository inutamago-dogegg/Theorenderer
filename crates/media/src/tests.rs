use super::*;
fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/tmp")
        .join(format!("media-{name}-{}", std::process::id()));
    fs::create_dir_all(&d).unwrap();
    d
}
#[test]
fn formats_sequence_and_analysis() {
    use theo_analysis::*;
    let d = dir("pictures");
    let c = Cancel::default();
    let mut img = RgbaImage::from_pixel(32, 32, image::Rgba([255, 0, 0, 255]));
    for (x, _, p) in img.enumerate_pixels_mut() {
        if x >= 16 {
            *p = image::Rgba([0, 0, 255, 0])
        }
    }
    use ImageFormat::*;
    for (n, fmt) in [Png, Jpeg, WebP, Gif, Bmp, Tiff].into_iter().enumerate() {
        let file = d.join(format!("a{:03}.bin", n * 2));
        let mut pic = DynamicImage::ImageRgba8(img.clone());
        if fmt == Jpeg {
            pic = DynamicImage::ImageRgb8(pic.to_rgb8())
        }
        pic.save_with_format(&file, fmt).unwrap();
        let f = picture(&file, &c).unwrap();
        assert_eq!(f.pixels.dimensions(), (32, 32));
        if fmt == Png {
            let rgba: Vec<_> = f
                .pixels
                .pixels()
                .map(|p| p.0.map(|v| v as f32 / 255.))
                .collect();
            let a = analyze(
                Image {
                    width: 32,
                    height: 32,
                    space: Space::Srgb,
                    pixels: Pixels::StraightRgba(&rgba),
                },
                Region::All,
                &|| false,
            )
            .unwrap();
            assert_eq!(a.palette[0].area, 512.);
            assert_eq!(
                thumbnail(file.clone(), 0., c.clone())
                    .unwrap()
                    .join()
                    .unwrap()
                    .unwrap()
                    .pixels
                    .dimensions(),
                (32, 32)
            );
        }
    }
    for path in [&d, &d.join("a002.bin")] {
        let mut s = Sequence::open(path, 20., &c).unwrap();
        assert_eq!(s.missing[0], 1..2);
        assert_eq!(s.frame(1, &c).unwrap().seconds, 0.1);
        s.set_fps(10.).unwrap();
        assert_eq!(s.frame(1, &c).unwrap().seconds, 0.2);
    }
    let p = d.join("bad.jpg");
    fs::write(&p, b"broken").unwrap();
    assert!(picture(&p, &c).is_err());
    c.cancel();
    assert!(picture(&d.join("a000.bin"), &c).is_err());
}
#[test]
fn animation() {
    let p = dir("gif").join("anim");
    let c = Cancel::default();
    let mut enc = image::codecs::gif::GifEncoder::new(fs::File::create(&p).unwrap());
    for ms in [120, 240] {
        enc.encode_frame(image::Frame::from_parts(
            RgbaImage::new(4, 4),
            0,
            0,
            image::Delay::from_numer_denom_ms(ms, 1),
        ))
        .unwrap()
    }
    drop(enc);
    let frames = gif(&p, &c)
        .unwrap()
        .collect::<io::Result<Vec<_>>>()
        .unwrap();
    assert_eq!(frames[1].0.seconds, 0.12);
    assert_eq!(frames[1].1, 0.24);
}
#[test]
fn movie() {
    let d = dir("video");
    let p = d.join("動画.bin");
    fs::write(&p, include_bytes!("../fixtures/gap.mp4")).unwrap();
    let c = Cancel::default();
    let v = Video::open(&p, c.clone()).unwrap();
    #[cfg(windows)]
    assert_eq!(v.backend(), Backend::MediaFoundation);
    check_movie(&d, &p, c, v);
}

#[test]
fn generated_movie() {
    let d = dir("generated-video");
    let p = d.join("動画.bin");
    let mut cmd = std::process::Command::new("ffmpeg");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    assert!(
        cmd.args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=64x48:rate=10:duration=2",
            "-vf",
            "select=not(eq(n\\,4))",
            "-fps_mode",
            "vfr",
            "-c:v",
            "mpeg4",
            "-threads",
            "1",
            "-f",
            "mp4"
        ])
        .arg(&p)
        .status()
        .unwrap()
        .success()
    );
    let c = Cancel::default();
    let v = Video::open(&p, c.clone()).unwrap();
    check_movie(&d, &p, c, v);
}

fn check_movie(d: &Path, p: &Path, c: Cancel, mut v: Video) {
    eprintln!("step 1");
    assert_eq!(v.info.width, 64);
    eprintln!("step 2");
    assert_eq!(v.info.duration, 2.);
    eprintln!("step 3");
    assert_eq!(v.at(0.45).unwrap().seconds, 0.3);
    eprintln!("step 4");
    assert_eq!(v.next_frame().unwrap().unwrap().seconds, 0.5);
    eprintln!("step 5");
    assert_eq!(v.previous().unwrap().unwrap().seconds, 0.3);
    eprintln!("step 6");
    assert_eq!(v.next_frame().unwrap().unwrap().seconds, 0.5);
    eprintln!("step 7");
    assert_eq!(v.at(1.83).unwrap().seconds, 1.8);
    eprintln!("step 8");
    assert_eq!(v.next_frame().unwrap().unwrap().seconds, 1.9);
    eprintln!("step 9");
    assert!(v.next_frame().unwrap().is_none());
    eprintln!("step 10");
    c.cancel();
    eprintln!("step 11");
    assert!(v.at(0.).is_err());
    eprintln!("step 12");
    let bytes = fs::read(p).unwrap();
    eprintln!("step 13");
    let broken = d.join("cut.mp4");
    eprintln!("step 14");
    fs::write(&broken, &bytes[..bytes.len() / 2]).unwrap();
    eprintln!("step 15");
    assert!(Video::open(&broken, Cancel::default()).is_err());
}

#[test]
fn profile_and_alpha() {
    use image::ImageEncoder;
    let path = dir("profile").join("p");
    let mut enc = image::codecs::png::PngEncoder::new(fs::File::create(&path).unwrap());
    enc.set_icc_profile(moxcms::ColorProfile::new_display_p3().encode().unwrap())
        .unwrap();
    enc.write_image(&[180, 90, 30, 71], 1, 1, image::ExtendedColorType::Rgba8)
        .unwrap();
    let f = picture(&path, &Cancel::default()).unwrap();
    assert_eq!(f.profile, Profile::ConvertedToSrgb);
    assert_eq!(f.pixels[(0, 0)][3], 71);
    assert_ne!(f.pixels[(0, 0)][0], 180);
    assert!(size(32000, 32000).is_err());
}

#[test]
fn photo_orientation() {
    use image::ImageEncoder;
    let p = dir("photo").join("rotated");
    let mut enc = image::codecs::jpeg::JpegEncoder::new(fs::File::create(&p).unwrap());
    let exif = vec![
        73, 73, 42, 0, 8, 0, 0, 0, 1, 0, 18, 1, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0,
    ];
    enc.set_exif_metadata(exif).unwrap();
    enc.write_image(&[120; 24], 4, 2, image::ExtendedColorType::Rgb8)
        .unwrap();
    assert_eq!(
        frame_at(&p, 0., &Cancel::default())
            .unwrap()
            .pixels
            .dimensions(),
        (2, 4)
    );
}
