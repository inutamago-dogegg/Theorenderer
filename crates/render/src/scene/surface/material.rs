//! 描いた面の範囲だけ、光を合成してから画面の効果へ渡す。
use super::*;
use crate::Input;
use theo_core::{Content, Layer};

pub(crate) fn target<'a>(input: &'a Input, layer: &Layer) -> Option<(&'a Item, &'a str)> {
    if layer.content != Content::Raster {
        return None;
    }
    let item = input.project.items(Kind::Paint).find(|i| {
        i.link("layer") == Some(layer.uid())
            && i.values.contains_key("view")
            && !i.values.contains_key("faceLines")
            && !i.values.contains_key("pin")
    })?;
    let Value::Choice(channel) = &input.frame.values.get(&item.id.at("channel"))?.value else {
        return None;
    };
    matches!(channel.as_str(), "roughness" | "emission" | "normal")
        .then_some((item, channel.as_str()))
}

fn layers<'a>(input: &'a Input) -> impl Iterator<Item = (&'a Layer, &'a Item, &'a str)> {
    input
        .project
        .layers_in(input.frame.stage)
        .filter_map(move |l| {
            let (item, c) = target(input, l)?;
            Some((l, item, c))
        })
}

pub(in crate::scene) fn stamp(input: &Input, key: &mut Vec<u8>) -> Result<()> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    for (layer, _, channel) in layers(input) {
        let mut hash = DefaultHasher::new();
        layer.id.hash(&mut hash);
        channel.hash(&mut hash);
        let opacity = input
            .project
            .layer_opacity(input.frame, layer)
            .map_err(Error::other)?;
        opacity.hash(&mut hash);
        if opacity > 0 {
            for (k, t) in layer.tiles() {
                k.hash(&mut hash);
                t.as_slice().hash(&mut hash);
            }
        }
        key.extend(hash.finish().to_le_bytes());
    }
    Ok(())
}

fn cut(src: &[Pixel], width: u32, [l, t, r, b]: Area) -> Vec<Pixel> {
    (t..b)
        .flat_map(|y| &src[(y * width + l) as usize..(y * width + r) as usize])
        .copied()
        .collect()
}

pub(in crate::scene) fn apply(
    input: &Input,
    scene: &Scene,
    painter: &Painter,
    output: &wgpu::Texture,
) -> Result<()> {
    let (w, h) = input.project.size();
    // 反射の塗り直しで別のレイヤーの発光まで消さない。
    let mut painted: Vec<_> = layers(input).collect();
    painted.sort_by_key(|(_, _, c)| match *c {
        "roughness" => 0,
        "normal" => 1,
        _ => 2,
    });
    let mut jobs = vec![];
    for (layer, item, channel) in painted {
        let opacity = input
            .project
            .layer_opacity(input.frame, layer)
            .map_err(Error::other)?;
        if opacity > 0
            && !layer.tiles().is_empty()
            && let Some(id) = item.link("object")
        {
            jobs.push((layer, item, channel, id, f32::from(opacity) / 255.));
        }
    }
    let inks = std::thread::scope(|scope| {
        let work: Vec<_> = jobs
            .iter()
            .map(|(layer, item, ..)| {
                scope.spawn(move || {
                    let src = crate::drawing::source(0, layer, w, h);
                    let within = tiled(layer, (w, h));
                    let (ink, within) = project_in(input, item, &src, within, Some(scene))?;
                    let area = inked(&ink, w, within);
                    Ok::<_, Error>((ink, area))
                })
            })
            .collect();
        work.into_iter()
            .map(|t| t.join().expect("描いた面を重ねる処理"))
            .collect::<Result<Vec<_>>>()
    })?;
    for ((_, _, channel, id, amount), (ink, area)) in jobs.into_iter().zip(inks) {
        let [l, t, r, b] = area;
        if r == 0 {
            continue;
        }
        // へこみは隣の画素との差で決まるので、周りを一つ広げる。
        let area = [
            l.saturating_sub(1),
            t.saturating_sub(1),
            (r + 1).min(w),
            (b + 1).min(h),
        ];
        let ink = cut(&ink, w, area);
        let paint = |kind: f32, lit: Option<&wgpu::Texture>, light: Vec3| {
            let settings = [
                area[0] as f32,
                area[1] as f32,
                kind,
                amount,
                light.x,
                light.y,
                light.z,
                0.,
            ];
            painter.paint(output, area, ink.as_flattened(), lit, settings);
        };
        match channel {
            "roughness" => {
                // 光源、反射、影と霧は元の立体と同じ描画を使う。
                let mut variant = scene.clone();
                for matte in [false, true] {
                    if !ink
                        .iter()
                        .any(|p| p[3] > 0 && if matte { p[0] > 0 } else { p[0] < 255 })
                    {
                        continue;
                    }
                    for (obj, part) in &mut variant.parts {
                        if *obj == id {
                            part.surface.x = if matte { 1. } else { 0.09 };
                            if matte && let Some(map) = &mut part.maps[1] {
                                for pixel in Arc::make_mut(map).pixels_mut() {
                                    pixel[1] = 255;
                                }
                            }
                        }
                    }
                    let lit = painter.redraw(&variant, w, h, area)?;
                    paint(f32::from(u8::from(matte)), Some(&lit), Vec3::ZERO);
                }
            }
            "emission" => paint(2., None, Vec3::ZERO),
            _ => {
                if let Some(light) = slant(scene, id) {
                    paint(3., None, light);
                }
            }
        }
    }
    Ok(())
}

// 投影後の傾きに当てるので、光の向きはカメラに合わせる。
fn slant(scene: &Scene, id: Id) -> Option<Vec3> {
    let (_, part) = scene.parts.iter().find(|(obj, _)| *obj == id)?;
    let center = part.world.w_axis.truncate();
    let mut light = scene.view.transform_vector3(Vec3::Y) * scene.ambient.max_element() * 0.5;
    for lamp in &scene.lights {
        let dir = if lamp.kind == 0 {
            lamp.dir
        } else {
            (lamp.pos - center).normalize_or_zero()
        };
        light += scene.view.transform_vector3(dir) * lamp.power.max_element();
    }
    Some(light / light.length().max(1.))
}
