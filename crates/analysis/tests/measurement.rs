use theo_analysis::*;
fn measure(p: &[[f32; 3]], w: usize) -> Analysis {
    analyze(
        Image {
            width: w,
            height: p.len() / w,
            pixels: Pixels::Rgb(p),
            space: Space::Linear,
        },
        Region::All,
        &|| false,
    )
    .unwrap()
}
#[test]
fn accent_and_masks() {
    let mut p: Vec<_> = (0..10000).map(|i| [(i % 100) as f32 / 100.; 3]).collect();
    for y in 40..45 {
        for x in 40..45 {
            p[100 * y + x] = [1., 0., 0.]
        }
    }
    let a = measure(&p, 100);
    assert_eq!(a, measure(&p, 100));
    assert!(a.palette.len() <= 8);
    let red = &a.accents.unwrap()[0];
    assert_eq!(red.area, 25.);
    assert!(red.mask[4141]);
    for i in 0..p.len() {
        assert_eq!(a.palette.iter().filter(|c| c.mask[i]).count(), 1)
    }
    assert!(a.spots.unwrap().len() <= 5);
    let edges = a.boundaries.unwrap();
    assert!(
        edges
            .windows(2)
            .all(|pair| pair[0].length * pair[0].delta >= pair[1].length * pair[1].delta)
    );
}
#[test]
fn dark_scene_and_pattern() {
    let p: Vec<_> = (0..96 * 32)
        .map(|i| [[0.001, 0.008, 0.027][i % 96 / 32]; 3])
        .collect();
    let a = measure(&p, 96);
    let [x, y] = a.thresholds.unwrap();
    assert!(0.1 < x && x < 0.2 && 0.2 < y && y < 0.3);
    let tones = a.preview.three.unwrap();
    assert_eq!([tones[0][0], tones[32][0], tones[64][0]], [0., 0.5, 1.]);
    let stripe: Vec<_> = (0..4096)
        .map(|i| [if i % 2 == 0 { 0.45 } else { 0.55 }; 3])
        .collect();
    let b = measure(&stripe, 64);
    assert_eq!(b.texture.grain, Err(Reason::NoFlatArea));
    assert!(b.texture.bands[0].unwrap() > b.texture.bands[2].unwrap());
    let c = measure(&[[0.5; 3]; 4096], 64);
    assert!(compare(b.features, c.features).color > 0.);
}
#[test]
fn reduced_boundary_and_alpha() {
    let mut p = vec![[1., 0., 0., 1.]; 1920 * 4];
    p[1] = [0., 0., 1., 0.5];
    p[1921] = [0., 0., 0., 0.];
    let run = |p: &[[f32; 4]]| {
        analyze(
            Image {
                width: 1920,
                height: 4,
                pixels: Pixels::StraightRgba(p),
                space: Space::Linear,
            },
            Region::Rect {
                min: [1., 0.],
                max: [1919., 4.],
            },
            &|| false,
        )
        .unwrap()
    };
    let mut a = run(&p);
    assert_eq!(a.preview.step, 2);
    assert_eq!(a.preview.gray[0], [0.0722, 0.125]);
    assert_eq!(
        a.palette.iter().map(|c| c.area).sum::<f64>(),
        1918. * 4. - 1.5
    );
    p[0] = [0., 1., 0., 1.];
    let b = run(&p);
    a.contrast = b.contrast;
    assert_eq!(a, b);
}
