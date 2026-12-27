use super::*;

pub(super) fn times(p: &Project, included: &BTreeSet<Object>) -> Vec<f64> {
    let mut times = Vec::new();
    for &id in included {
        for field in fields::fields_for(id.0) {
            times.extend(p.keys(&id.at(field.name)).iter().map(|k| k.time.seconds()));
        }
    }
    times.sort_by(f64::total_cmp);
    times.dedup();
    times
}

fn sample(times: &[f64]) -> Vec<f64> {
    if times.len() <= 6 {
        return times.to_vec();
    }
    (0..6).map(|i| times[i * (times.len() - 1) / 5]).collect()
}

pub(super) fn render_sheet(p: &Project, times: &[f64]) -> Option<Shot> {
    if times.len() < 2 {
        return None;
    }
    let frames = sample(times);
    let renderer = render::Renderer::new().ok()?;
    let (w, h) = p.size();
    let (w, h) = (w as usize, h as usize);
    let scale = w.max(h).max(480);
    let (tw, th) = ((w * 480 / scale).max(1), (h * 480 / scale).max(1));
    let cols = if frames.len() <= 4 { 2 } else { 3 };
    let width = cols * (tw + 4) - 4;
    let height = frames.len().div_ceil(cols) * (th + 4) - 4;
    let mut pixels = vec![0; width * height * 4];
    for (i, &time) in frames.iter().enumerate() {
        let src = renderer.frame(p, time).ok()?;
        let left = (i % cols) * (tw + 4);
        let top = (i / cols) * (th + 4);
        for y in 0..th {
            for x in 0..tw {
                let from = ((y * h / th) * w + x * w / tw) * 4;
                let to = ((top + y) * width + left + x) * 4;
                pixels[to..to + 4].copy_from_slice(&src[from..from + 4]);
            }
        }
    }
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&pixels).ok()?;
    writer.finish().ok()?;
    let caption = format!(
        "キーのある{}コマから{}コマ　左上から順に{}秒",
        times.len(),
        frames.len(),
        frames
            .iter()
            .map(|t| format!("{t:.3}"))
            .collect::<Vec<_>>()
            .join("、")
    );
    Some((
        bytes,
        ColorImage::from_rgba_unmultiplied([width, height], &pixels),
        caption,
    ))
}

#[test]
fn keeps_both_ends_of_long_motion() {
    let times: Vec<_> = (0..=10000).map(f64::from).collect();
    assert_eq!(sample(&times), [0., 2000., 4000., 6000., 8000., 10000.]);
    assert_eq!(sample(&times[..2]), [0., 1.]);
}

#[test]
fn no_sheet_without_distinct_moments() {
    let p = Project::new("一枚".into(), 32, 32).unwrap();
    assert!(render_sheet(&p, &[]).is_none());
    assert!(render_sheet(&p, &[1.]).is_none());
}
