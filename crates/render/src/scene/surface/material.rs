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

fn linear(c: u8) -> f32 {
    let x = f32::from(c) / 255.;
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}
fn display(x: f32) -> u8 {
    let c = if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1. / 2.4) - 0.055
    };
    (c * 255.).round() as u8
}

struct Spot {
    area: Area,
    width: u32,
}
impl Spot {
    fn size(&self) -> (u32, u32) {
        let [l, t, r, b] = self.area;
        (r - l, b - t)
    }
    fn cut(&self, src: &[Pixel]) -> Vec<Pixel> {
        let [l, t, r, b] = self.area;
        (t..b)
            .flat_map(|y| &src[(y * self.width + l) as usize..(y * self.width + r) as usize])
            .copied()
            .collect()
    }
    fn put(&self, queue: &wgpu::Queue, output: &wgpu::Texture, pixels: &[u8]) {
        let (w, h) = self.size();
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                origin: wgpu::Origin3d {
                    x: self.area[0],
                    y: self.area[1],
                    z: 0,
                },
                ..output.as_image_copy()
            },
            pixels,
            wgpu::TexelCopyBufferLayout {
                bytes_per_row: Some(w * 4),
                ..Default::default()
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
    }
}

pub(in crate::scene) fn apply(
    input: &Input,
    scene: &Scene,
    painter: &Painter,
    output: &wgpu::Texture,
    queue: &wgpu::Queue,
) -> Result<()> {
    let (w, h) = input.project.size();
    // 反射の塗り直しで別のレイヤーの発光まで消さない。
    let mut painted: Vec<_> = layers(input).collect();
    painted.sort_by_key(|(_, _, c)| match *c {
        "roughness" => 0,
        "normal" => 1,
        _ => 2,
    });
    for (layer, item, channel) in painted {
        let opacity = input
            .project
            .layer_opacity(input.frame, layer)
            .map_err(Error::other)?;
        if opacity == 0 || layer.tiles().is_empty() {
            continue;
        }
        let Some(id) = item.link("object") else {
            continue;
        };
        let src = crate::drawing::source(0, layer, w, h);
        let ink = project_in(input, item, &src, Some(scene))?;
        drop(src);
        let area = inked(&ink, w);
        if area[2] == 0 {
            continue;
        }
        // へこみは隣の画素との差で決まるので、周りを一つ広げる。
        let [l, t, r, b] = area;
        let area = [
            l.saturating_sub(1),
            t.saturating_sub(1),
            (r + 1).min(w),
            (b + 1).min(h),
        ];
        // 描いた所だけをGPUから読み、直して戻す。
        let spot = Spot { area, width: w };
        let ink = spot.cut(&ink);
        let amount = f32::from(opacity) / 255.;
        let mut pixels = if channel == "roughness" {
            vec![]
        } else {
            painter.read_area(output, area)?
        };
        match channel {
            "roughness" => {
                // 光源、反射、影と霧は元の立体と同じ描画を使う。
                let mut variant = scene.clone();
                let mut passes = vec![];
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
                    passes.push((matte, painter.draw(&variant, w, h)?));
                }
                let list: Vec<_> = std::iter::once(output)
                    .chain(passes.iter().map(|(_, t)| t))
                    .collect();
                let mut images = painter.read_areas(&list, area)?.into_iter();
                pixels = images.next().unwrap();
                for ((matte, _), lit) in passes.iter().zip(images) {
                    let matte = *matte;
                    for ((dst, other), p) in pixels
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .zip(lit.as_chunks::<4>().0)
                        .zip(&ink)
                    {
                        if p[3] == 0 {
                            continue;
                        }
                        let alpha = amount * f32::from(p[3]) / 255.;
                        let white = f32::from(p[0]) / 255.;
                        let weight = if matte {
                            alpha * white
                        } else if alpha * white < 1. {
                            alpha * (1. - white) / (1. - alpha * white)
                        } else {
                            0.
                        };
                        for c in 0..3 {
                            dst[c] =
                                display(linear(dst[c]) * (1. - weight) + linear(other[c]) * weight);
                        }
                    }
                }
            }
            "emission" => {
                for (dst, p) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(&ink) {
                    if p[3] == 0 {
                        continue;
                    }
                    let strength = amount * f32::from(p[3]) / 255. * f32::from(dst[3]) / 255.;
                    for c in 0..3 {
                        dst[c] = display(linear(dst[c]) + linear(p[c]) * strength);
                    }
                }
            }
            _ => relief(scene, id, &ink, &mut pixels, spot.size(), amount),
        }
        spot.put(queue, output, &pixels);
    }
    Ok(())
}

// 高さの差で面の向きを傾ける。投影後の傾きなので光の向きはカメラに合わせる。
fn relief(scene: &Scene, id: Id, ink: &[Pixel], pixels: &mut [u8], size: (u32, u32), amount: f32) {
    let (width, height) = size;
    let w = width as usize;
    let height_at = |i: usize| {
        let [gray, _, _, a] = ink[i];
        (2. * f32::from(gray) / 255. - 1.) * f32::from(a) / 255.
    };
    let Some((_, part)) = scene.parts.iter().find(|(obj, _)| *obj == id) else {
        return;
    };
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
    let light = light / light.length().max(1.);
    for (i, dst) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if ink[i][3] == 0 {
            continue;
        }
        let x = i % w;
        let y = i / w;
        let dx =
            height_at(if x + 1 < w { i + 1 } else { i }) - height_at(if x > 0 { i - 1 } else { i });
        let dy = height_at(if y + 1 < height as usize { i + w } else { i })
            - height_at(if y > 0 { i - w } else { i });
        let normal = Vec3::new(-dx, dy, 0.55).normalize();
        let change = (normal - Vec3::Z).dot(light) * amount;
        for c in &mut dst[..3] {
            *c = display(linear(*c) * (1. + change).max(0.) + change.max(0.) * 0.15);
        }
    }
}
