use theo_analysis::*;
const W: usize = 192;
const H: usize = 128;
fn scene() -> Vec<f32> {
    let img = image::open("../../mocks/Coast.png").unwrap().to_luma8();
    let patch = image::imageops::crop_imm(&img, 32, 440, 960, 680).to_image();
    image::imageops::resize(&patch, 224, 160, image::imageops::FilterType::Triangle)
        .pixels()
        .map(|p| p[0] as f32 / 255.)
        .collect()
}
// 原画を逆変換して標本化する。対象の市松と縁は背景とは独立に動かす。
fn render(
    src: &[f32],
    shift: f32,
    object: f32,
    angle: f32,
    zoom: f32,
    noise: f32,
) -> Vec<[f32; 3]> {
    let mut seed = 1234u32;
    let sample = |x: f32, y: f32| {
        let x = x + 16.;
        let y = y + 16.;
        let i = y as usize * 224 + x as usize;
        let row = |j| src[j] * (1. - x.fract()) + src[j + 1] * x.fract();
        row(i) * (1. - y.fract()) + row(i + 224) * y.fract()
    };
    (0..W * H)
        .map(|i| {
            let x = (i % W) as f32 - 96. - shift;
            let y = (i / W) as f32 - 64.;
            let u = (angle.cos() * x + angle.sin() * y) / zoom;
            let v = (-angle.sin() * x + angle.cos() * y) / zoom;
            let pixel = |u: f32, v: f32| {
                if (u - object).abs() < 17. && v.abs() < 15. {
                    let k = ((u - object + 17.) / 5.) as i32;
                    let j = ((v + 15.) / 6.) as i32;
                    if (k * 13 + j * 7 + k * j) % 5 < 2 {
                        0.93
                    } else {
                        0.05
                    }
                } else {
                    sample(u + 96., v + 64.)
                }
            };
            // 背景も物も同じ格子から双線形補間し、半画素の移動を整数に丸めない。
            let row = |y| {
                pixel(u.floor(), y) * (1. - (u - u.floor()))
                    + pixel(u.floor() + 1., y) * (u - u.floor())
            };
            let value =
                row(v.floor()) * (1. - (v - v.floor())) + row(v.floor() + 1.) * (v - v.floor());
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            [(value + noise * (seed as f32 / u32::MAX as f32 - 0.5)).clamp(0., 1.); 3]
        })
        .collect()
}
fn run(images: &[Vec<[f32; 3]>], region: Region) -> Measure<Motion> {
    let frames: Vec<_> = images
        .iter()
        .enumerate()
        .map(|(i, p)| Frame {
            seconds: i as f64 * 0.1,
            image: Image {
                width: W,
                height: H,
                pixels: Pixels::Rgb(p),
                space: Space::Srgb,
            },
        })
        .collect();
    motion(&frames, region, &|| false)
}
const SUBJECT: Region = Region::Rect {
    min: [69., 42.],
    max: [123., 86.],
};
#[test]
fn camera_and_object() {
    let src = scene();
    let base = render(&src, 0., 0., 0., 1., 0.);
    for (pan, dx, noise) in [
        (3., 0., 0.),
        (0., 3., 0.),
        (2., 3., 0.),
        (2., 3., 0.025),
        (1.5, 0., 0.),
    ] {
        let other = render(&src, pan, dx, 0., 1., noise);
        let m = run(&[base.clone(), other], SUBJECT).unwrap();

        // 位置の許容差は整数移動 0.15 px、再標本化した半画素移動 0.25 px。
        let tol = if pan.fract() == 0. { 0.15 } else { 0.25 };
        assert!((m.camera[0].px_per_second * 0.1 - pan as f64).abs() < tol);
        assert!((m.curve[0].px_per_second * 0.1 - dx as f64).abs() < tol);
    }
    let m = run(
        &[base.clone(), render(&src, 1., 0., 0.018, 1.02, 0.)],
        SUBJECT,
    )
    .unwrap();

    // 画面端で約 0.3 px に当たる変換誤差。
    assert!((m.transforms[0].angle - 0.018).abs() < 0.003);
    assert!((m.transforms[0].scale - 1.02).abs() < 0.003);
    assert!(m.curve[0].px_per_second < 3.);
    let repeated: Vec<_> = [0., 2., 4., 2., 0., 2., 4., 2., 0.]
        .into_iter()
        .enumerate()
        .map(|(i, x)| render(&src, 0., x, 0., 1., i as f32 * 0.002))
        .collect();
    let repeated = run(&repeated, SUBJECT).unwrap();
    assert!((repeated.period.unwrap() - 0.4).abs() < 1e-6);
    let line: Vec<_> = (0..5)
        .map(|i| render(&src, 0., i as f32, 0., 1., 0.))
        .collect();
    assert_eq!(run(&line, SUBJECT).unwrap().period, Err(Reason::NoRepeat));
    let cut = vec![[1.; 3]; W * H];
    let m = run(
        &[base.clone(), render(&src, 2., 1., 0., 1., 0.), cut],
        SUBJECT,
    )
    .unwrap();
    assert_eq!(m.issues, [(0.2, Reason::SceneCut)]);
    assert_eq!(m.curve.len(), 1);
    assert_eq!(
        run(&[base.clone(), base], Region::All),
        Err(Reason::SelectionTooLarge)
    );
    assert_eq!(
        run(&vec![vec![[0.5; 3]; W * H]; 2], SUBJECT),
        Err(Reason::NoTexture)
    );
}
