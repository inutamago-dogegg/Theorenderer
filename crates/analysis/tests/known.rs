use theo_analysis::*;
fn image(p: &[[f32; 3]], width: usize) -> Image<'_> {
    Image {
        pixels: Pixels::Rgb(p),
        width,
        height: p.len() / width,
        space: Space::Linear,
    }
}
fn run(p: &[[f32; 3]], w: usize) -> Analysis {
    analyze(image(p, w), Region::All, &|| false).unwrap()
}
fn close(a: f32, b: f32, t: f32) {
    assert!((a - b).abs() <= t, "{a} ≠ {b} ± {t}")
}
#[test]
fn colors_and_light() {
    let p: Vec<_> = (0..80)
        .map(|i| {
            if i % 10 < 3 {
                [1., 0., 0.]
            } else {
                [0., 0., 1.]
            }
        })
        .collect();
    let a = run(&p, 10);
    assert_eq!(a.palette.len(), 2);
    close(a.palette[1].fraction, 0.3, 1e-6);
    assert_eq!(a.palette[1].area, 24.);
    close(a.hue.unwrap()[0], 0.3, 1e-6);
    close(a.chroma.iter().sum(), 1., 1e-6);
    close(a.linear[1], 0.7, 1e-6);
    // 3列の赤のうち境界の1列は3画素窓で混ざり、上位33%から外れる。
    assert_eq!(a.bright.unwrap()[0].area, 16.);
    let edges = a.boundaries.unwrap();
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0].points[0], [3., 0.5]);
    assert_eq!(edges[0].length, 8.);
    close(edges[0].delta, 0.5371, 0.001);
    assert_eq!(a.preview.mirror[0], [0., 0., 1., 1.]);
    let b = analyze(
        image(&p, 10),
        Region::Rect {
            min: [0., 0.],
            max: [3., 8.],
        },
        &|| false,
    )
    .unwrap();
    close(b.contrast.unwrap(), 0.1404, 1e-6);
    assert_eq!(b.spots, Err(Reason::OneColor));
}
#[test]
fn alpha_and_transfer() {
    let p = [[0.5, 0.5, 0.5, 1.], [1., 1., 1., 0.5], [1., 0., 0., 0.]];
    let a = analyze(
        Image {
            width: 3,
            height: 1,
            pixels: Pixels::StraightRgba(&p),
            space: Space::Srgb,
        },
        Region::All,
        &|| false,
    )
    .unwrap();
    close(a.preview.gray[0][0], 0.214041, 1e-6);
    close(a.palette[0].fraction, 2. / 3., 1e-6);
    assert_eq!(a.preview.three, Err(Reason::InsufficientLevels));
    assert_eq!(a.hue, Err(Reason::Achromatic));
    assert_eq!(a.texture.grain, Err(Reason::TooSmall));
}
#[test]
fn outside_is_used_only_for_background() {
    let poly = Region::Polygon(&[[1., 1.], [9., 1.], [1., 9.]]);
    let measure = |v| {
        let p: Vec<_> = (0..100)
            .map(|i| {
                let (x, y) = (i % 10, i / 10);
                if x >= 1 && y >= 1 && x + y < 9 {
                    [x as f32 / 10.; 3]
                } else {
                    [v; 3]
                }
            })
            .collect();
        analyze(image(&p, 10), poly, &|| false).unwrap()
    };
    let mut a = measure(0.);
    let b = measure(1.);
    close(a.contrast.unwrap() - b.contrast.unwrap(), 1., 1e-6);
    a.contrast = b.contrast;
    assert_eq!(a, b);
}
fn circle(w: usize, h: usize, cx: i32, cy: i32, r: i32) -> Vec<[f32; 3]> {
    (0..w * h)
        .map(|i| {
            [if (i as i32 % w as i32 - cx).pow(2) + ((i / w) as i32 - cy).pow(2) <= r * r {
                1.
            } else {
                0.
            }; 3]
        })
        .collect()
}
#[test]
fn thirds_and_differences() {
    let a = run(&circle(90, 60, 30, 20, 6), 90);
    let spot = &a.spots.as_ref().unwrap()[0];
    assert_eq!(a.palette[1].area, 113.);
    assert_eq!(spot.center, [30.5, 20.5]);
    assert!(a.space.unwrap() < 1. - 113. / 5400.);
    assert!(a.balance.unwrap() < 0.);
    assert_eq!(a.guides.len(), 12);
    for &d in &spot.distances[..2] {
        close(d, 0., 0.51)
    }
    let b = run(&circle(90, 60, 75, 50, 6), 90);
    let diff = compare(a.features, b.features);
    assert_eq!(
        diff.reasons,
        [
            Ok(Relation::Near),
            Ok(Relation::Near),
            Ok(Relation::Opposite),
            Ok(Relation::Near)
        ]
    );
    close(diff.composition.unwrap()[0], 0.5, 1e-6);
}
#[test]
fn ramp_and_noise() {
    for width in [1, 4, 10] {
        let p: Vec<_> = (0..1024)
            .map(|i| [((i % 32) as f32 - 8.).clamp(0., width as f32) / width as f32; 3])
            .collect();
        close(run(&p, 32).texture.widths.unwrap()[1], width as f32, 1e-6)
    }
    let mut seed = 42u32;
    let noise: Vec<_> = (0..65536)
        .map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            [if seed >> 31 == 0 { 0.45 } else { 0.55 }; 3]
        })
        .collect();
    close(run(&noise, 256).texture.grain.unwrap(), 0.05, 0.001);
}
fn sequence(p: &[Vec<[f32; 3]>]) -> Measure<Motion> {
    let frames: Vec<_> = p
        .iter()
        .enumerate()
        .map(|(i, v)| Frame {
            seconds: i as f64 * 0.25,
            image: image(v, 64),
        })
        .collect();
    motion(
        &frames,
        Region::Rect {
            min: [3., 6.],
            max: [28., 27.],
        },
        &|| false,
    )
}
#[test]
fn timing_and_camera() {
    let p: Vec<_> = [12, 12, 14, 18, 18, 14]
        .into_iter()
        .cycle()
        .take(13)
        .map(|x| {
            let mut v = circle(64, 32, x, 16, 4);
            for (i, c) in v.iter_mut().enumerate() {
                if i % 64 > 31 {
                    *c = [((i * 131 + i * i * 17) % 257) as f32 / 256.; 3]
                }
            }
            v
        })
        .collect();
    let m = sequence(&p).unwrap();
    assert_eq!(
        (m.start, m.peak, m.stop, m.period),
        (Ok(0.25), Ok(0.5), Ok(0.75), Ok(1.5))
    );
    assert_eq!(m.curve[2].px_per_second, 16.);
    let pan: Vec<Vec<_>> = (0..4)
        .map(|x| {
            (0..2048)
                .map(|i| [((i % 64 + x) / 4 % 2) as f32; 3])
                .collect()
        })
        .collect();
    assert_eq!(sequence(&pan), Err(Reason::NoTexture));
}
#[test]
fn missing_and_cancel() {
    let p = vec![[0.; 3]; 16384];
    let a = run(&p, 128);
    assert_eq!(a.texture.widths, Err(Reason::NoContour));
    assert_eq!(a.contrast, Err(Reason::NoBackground));
    let calls = std::cell::Cell::new(0);
    assert_eq!(
        analyze(image(&p, 128), Region::All, &|| {
            calls.set(calls.get() + 1);
            calls.get() > 3
        }),
        Err(Reason::Cancelled)
    );
}
#[test]
#[ignore = "1920×1080 の時間計測"]
fn full_hd() {
    let p: Vec<_> = (0..1920 * 1080)
        .map(|i| [(i % 1920) as f32 / 1920., (i / 1920) as f32 / 1080., 0.25])
        .collect();
    let start = std::time::Instant::now();
    let a = run(&p, 1920);
    println!("1920×1080 {:?}", start.elapsed());
    assert_eq!(a.preview.gray.len(), 960 * 540)
}
