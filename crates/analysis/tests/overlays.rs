use image::{Rgb, RgbImage};
use theo_analysis::*;
fn gray(v: f32) -> Rgb<u8> {
    Rgb([(v * 255.) as u8; 3])
}
fn mix(p: Rgb<u8>, q: Rgb<u8>, v: f32) -> Rgb<u8> {
    Rgb(std::array::from_fn(|k| {
        (p[k] as f32 * (1. - v) + q[k] as f32 * v) as u8
    }))
}
fn draw(path: &str, name: &str) {
    let raw = image::open(path).unwrap().to_rgba32f();
    let raw = match name {
        "work" => image::imageops::crop_imm(&raw, 86, 194, 876, 492).to_image(),
        "reopened" => image::imageops::crop_imm(&raw, 72, 184, 854, 550).to_image(),
        _ => raw,
    };
    let pixels: Vec<_> = raw.pixels().map(|p| p.0).collect();
    let now = std::time::Instant::now();
    let a = analyze(
        Image {
            width: raw.width() as usize,
            height: raw.height() as usize,
            pixels: Pixels::StraightRgba(&pixels),
            space: Space::Srgb,
        },
        Region::All,
        &|| false,
    )
    .unwrap();
    println!(
        "{name} {}×{} {:?} 主色 {} 差し色 {:?} 境界 {:?} 輪郭 {:?} 粒 {:?} 平坦 {} 目立つ場所 {:?}",
        raw.width(),
        raw.height(),
        now.elapsed(),
        a.palette.len(),
        a.accents.as_ref().map(Vec::len),
        a.thresholds,
        a.texture.widths,
        a.texture.grain,
        a.texture.flat.len(),
        a.spots
            .as_ref()
            .map(|s| s.iter().map(|p| p.center).collect::<Vec<_>>())
    );
    let w = a.preview.width as u32;
    let h = a.preview.height as u32;
    let step = a.preview.step as u32;
    let mut out = RgbImage::new(w * 2, h * 3 + 48);
    let rgb = |s: &Swatch| {
        Rgb(s
            .rgb
            .map(|v| (255. * (1.055 * v.powf(1. / 2.4) - 0.055)).clamp(0., 255.) as u8))
    };
    let tones = a.preview.three.as_ref().unwrap();
    let map = a.saliency.as_ref().unwrap();
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize;
            let p = raw.get_pixel(x * step, y * step);
            let c = Rgb([0, 1, 2].map(|k| (p[k] * 255.) as u8));
            out.put_pixel(x, y, c);
            if let Some(s) = a
                .accents
                .iter()
                .flatten()
                .chain(&a.palette)
                .find(|s| s.mask[i])
            {
                out.put_pixel(w + x, y, mix(c, rgb(s), 0.88))
            }
            out.put_pixel(x, y + h, mix(c, gray(tones[i][0]), 0.91));
            out.put_pixel(
                x + w,
                y + h,
                mix(mix(c, gray(0.), 0.46), Rgb([255, 80, 10]), map[i]),
            );
            for col in [0, w] {
                out.put_pixel(x + col, y + 2 * h, mix(c, gray(0.), 0.35))
            }
        }
    }
    for spot in a.spots.as_ref().unwrap() {
        let [[l, t], [r, b]] = spot.bounds.map(|p| p.map(|v| (v / step as f32) as u32));
        for x in l..r {
            for y in [t, b - 1] {
                out.put_pixel(x + w, y + h, Rgb([255, 244, 120]))
            }
        }
        for y in t..b {
            for x in [l, r - 1] {
                out.put_pixel(x + w, y + h, Rgb([255, 244, 120]))
            }
        }
    }
    for &(p, d) in &a.texture.contours {
        out.put_pixel(
            p[0] as u32 / step,
            2 * h + p[1] as u32 / step,
            if d < 3. {
                Rgb([255, 199, 20])
            } else {
                Rgb([40, 220, 255])
            },
        )
    }
    for &[x, y] in &a.texture.flat {
        for j in (0..8).step_by(step as usize) {
            for k in (0..8).step_by(step as usize) {
                let c = out.get_pixel_mut(w + (x as u32 + k) / step, h * 2 + (y as u32 + j) / step);
                *c = mix(*c, Rgb([35, 245, 175]), 0.24)
            }
        }
    }
    let mut left = 0.;
    for s in &a.palette {
        let right = left + s.fraction;
        for x in (left * (2 * w) as f32).round() as u32..(right * (2 * w) as f32).round() as u32 {
            for y in 0..48 {
                out.put_pixel(x, 3 * h + y, rgb(s))
            }
        }
        left = right
    }
    let dir = "../../docs/images/references";
    std::fs::create_dir_all(dir).unwrap();
    out.save(format!("{dir}/{name}.png")).unwrap();
    let mut masks = RgbImage::new(2 * w, 2 * h);
    for (k, s) in a
        .palette
        .iter()
        .chain(a.accents.iter().flatten())
        .enumerate()
    {
        let dx = (k as u32 % 4) * w / 2;
        let dy = (k as u32 / 4) * h / 2;
        for y in 0..h / 2 {
            for x in 0..w / 2 {
                let i = (2 * y * w + 2 * x) as usize;
                let c = *out.get_pixel(2 * x, 2 * y);
                masks.put_pixel(
                    dx + x,
                    dy + y,
                    if s.mask[i] {
                        mix(c, rgb(s), 0.6)
                    } else {
                        mix(c, gray(0.), 0.85)
                    },
                )
            }
        }
        for y in 0..9 {
            for x in 0..w / 2 {
                masks.put_pixel(dx + x, dy + y, rgb(s))
            }
        }
    }
    masks = image::imageops::crop_imm(
        &masks,
        0,
        0,
        2 * w,
        (a.palette.len() + a.accents.iter().flatten().count()).div_ceil(4) as u32 * h / 2,
    )
    .to_image();
    masks.save(format!("{dir}/{name}-masks.png")).unwrap();
    for (id, pic) in [("overview", out), ("masks", masks)] {
        image::imageops::resize(
            &pic,
            860,
            860 * pic.height() / pic.width(),
            image::imageops::FilterType::Triangle,
        )
        .save(format!("../../target/{name}-{id}.png"))
        .unwrap()
    }
}
#[test]
#[ignore = "確認用 PNG を書き出す"]
fn overlays() {
    draw("../../mocks/Coast.png", "coast");
    draw("../../docs/images/p0/work-100.png", "work");
    draw("../../docs/images/p0/reopened.png", "reopened");
}
