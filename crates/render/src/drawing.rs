use super::*;
use theo_core::{Content, drawing::Canvas};
use theo_core::{Kind, Layer, Pixel, Value, drawing as geo};
pub(super) fn attached(p: &Project, l: &Layer) -> bool {
    (matches!(l.content, Content::Vector(_))
        && p.items(Kind::Node).any(
            |i| matches!(i.values.get("element"),Some(Value::Element(owner,_)) if *owner==l.uid()),
        ))
        || (matches!(l.content, Content::Raster | Content::Vector(_))
            && scene::surface::follow::owner(p, l).is_some())
        || l.dot_size(p.size()).is_some()
        || geo::moving(l)
        || p.items(Kind::Paint)
            .any(|i| i.link("layer") == Some(l.uid()) && i.values.contains_key("view"))
}
pub(super) fn source(frame: u64, l: &Layer, w: u32, h: u32) -> Vec<Pixel> {
    if let Content::Vector(lines) = &l.content {
        return geo::raster(&geo::at_frame(lines, frame), w, h);
    }
    if let Some(pixels) = l.expanded_dots((w, h)) {
        return pixels;
    }
    let mut a = vec![[0; 4]; w as usize * h as usize];
    for (&k, tile) in l.tiles() {
        let x0 = k as u32 * SIDE;
        let y0 = (k >> 32) as u32 * SIDE;
        let n = (x0 + SIDE).min(w).saturating_sub(x0) as usize;
        if n == 0 {
            continue;
        }
        for y in y0..(y0 + SIDE).min(h) {
            let from = ((y - y0) * SIDE) as usize;
            let to = (y * w + x0) as usize;
            a[to..to + n].copy_from_slice(&tile[from..from + n]);
        }
    }
    a
}
pub(super) fn compose(input: &Input, l: &Layer) -> Result<Vec<Pixel>> {
    let p = input.project;
    let (w, h) = p.size();
    let frame = geo::frame_number(p, input.frame.time.seconds());
    let pixels = |layer: &Layer| {
        if matches!(layer.content, Content::Vector(_))
            && !theo_core::placement::fixes(input.frame, layer.uid()).is_empty()
        {
            geo::raster_layer(layer, input.frame, frame, w, h)
        } else {
            source(frame, layer, w, h)
        }
    };
    let src = pixels(l);
    if l.dot_size((w, h)).is_some() && !geo::moving(l) {
        return Ok(src);
    }
    if let Some(item) = p
        .items(Kind::Paint)
        .find(|i| i.link("layer") == Some(l.uid()) && i.values.contains_key("view"))
    {
        return scene::surface::project(input, item, &src);
    }
    let base = geo::base(p, l);
    let clip = base.id != l.id && l.values.get("spill") != Some(&Value::Bool(true));
    if base.id != l.id && p.layer_opacity(input.frame, base).map_err(Error::other)? == 0 {
        return Ok(vec![[0; 4]; src.len()]);
    }
    let mask = clip.then(|| pixels(base));
    let pose = geo::pose(p, l, Some(input.frame));
    let mut out = vec![[0; 4]; src.len()];
    for (i, dst) in out.iter_mut().enumerate() {
        let [x, y] = pose.local([(i as u32 % w) as f64 + 0.5, (i as u32 / w) as f64 + 0.5]);
        if x >= 0. && y >= 0. && x < w as f64 && y < h as f64 {
            let j = (y as u32 * w + x as u32) as usize;
            *dst = src[j];
            if let Some(m) = &mask {
                dst[3] = (u16::from(dst[3]) * u16::from(m[j][3]) / 255) as u8
            }
        }
    }
    Ok(out)
}
pub(super) fn drawing(input: &Input, steps: &mut Vec<Step>) -> Result<()> {
    if let Some(l) = input.layer
        && scene::surface::material::target(input, l).is_some()
    {
        return Ok(());
    }
    crate::lettering::register(input, steps);
    if let Some(l) = input.layer
        && attached(input.project, l)
    {
        let mut key = if let Some(size) = l.dot_size(input.project.size())
            && scene::surface::follow::owner(input.project, l).is_none()
            && !geo::moving(l)
        {
            format!("{size:?}{:?}", l.values.get("filter")).into_bytes()
        } else {
            let mut key = input.frame.render_stamp().to_le_bytes().to_vec();
            key.extend(input.frame.time.seconds().to_le_bytes());
            key
        };
        for (k, t) in l.tiles() {
            key.extend(k.to_le_bytes());
            use std::hash::{DefaultHasher, Hash, Hasher};
            let mut hash = DefaultHasher::new();
            t.as_slice().hash(&mut hash);
            key.extend(hash.finish().to_le_bytes());
        }
        steps.push(Step {
            name: "attached",
            key,
            pass: Pass::Draw(paint),
        });
        return Ok(());
    }
    if let Some(l) = input.layer
        && let Content::Vector(lines) = &l.content
        && !lines.is_empty()
    {
        steps.push(Step {
            name: "drawing",
            key: geo::stamp(&geo::at_frame(
                lines,
                geo::frame_number(input.project, input.frame.time.seconds()),
            )),
            pass: Pass::Draw(paint),
        });
    }
    Ok(())
}
fn paint(input: &Input, g: &mut Gpu, texture: &Texture) -> Result<()> {
    let (w, h) = input.project.size();
    if let Some(l) = input.layer
        && attached(input.project, l)
    {
        let pixels = compose(input, l)?;
        let pixels = scene::surface::follow::warp(input, &pixels)?.unwrap_or(pixels);
        g.queue.write_texture(
            texture.as_image_copy(),
            pixels.as_flattened(),
            TexelCopyBufferLayout {
                bytes_per_row: Some(w * 4),
                ..Default::default()
            },
            texture.size(),
        );
    } else if let Some(l) = input.layer
        && let Content::Vector(lines) = &l.content
    {
        let queue = g.queue.clone();
        let lines = geo::at_frame(
            lines,
            geo::frame_number(input.project, input.frame.time.seconds()),
        );
        let pixels = g.store(|_| Canvas::default()).update(&lines, w, h);
        queue.write_texture(
            texture.as_image_copy(),
            pixels.as_flattened(),
            TexelCopyBufferLayout {
                bytes_per_row: Some(w * 4),
                ..Default::default()
            },
            texture.size(),
        );
    }
    Ok(())
}

pub fn brush_tip(path: &std::path::Path) -> Option<Vec<u8>> {
    let image = image::open(path)
        .ok()?
        .resize_exact(32, 32, image::imageops::FilterType::Triangle)
        .to_luma_alpha8();
    let transparent = image.pixels().any(|p| p[1] < 255);
    let tip: Vec<_> = image
        .pixels()
        .map(|p| if transparent { p[1] } else { 255 - p[0] })
        .collect();
    tip.iter().any(|&v| v > 0).then_some(tip)
}
#[cfg(test)]
mod tests {
    use super::*;
    use theo_core::{Editor, FIRST, Ink, Layer, Line, Op, drawing::point};
    fn underlay(input: &Input, steps: &mut Vec<Step>) -> Result<()> {
        if let Some(l) = input.layer
            && matches!(l.content, Content::Scene3D | Content::Image)
        {
            steps.push(Step {
                name: "underlay",
                key: vec![],
                pass: Pass::Draw(|input, g, target| {
                    let pixels = if input.layer.unwrap().content == Content::Image {
                        [0, 0, 0, 0, 0, 60, 0, 255, 0, 0, 0, 0]
                    } else {
                        [30, 0, 0, 255, 30, 0, 0, 255, 30, 0, 0, 255]
                    };
                    g.queue.write_texture(
                        target.as_image_copy(),
                        &pixels,
                        TexelCopyBufferLayout {
                            bytes_per_row: Some(12),
                            ..Default::default()
                        },
                        target.size(),
                    );
                    Ok(())
                }),
            });
        }
        Ok(())
    }
    #[test]
    fn drawing_over_scene_and_photo() {
        let mut e = Editor::new(Project::new("重ねる".into(), 3, 1).unwrap());
        let camera = Id(theo_core::Kind::Camera, 1);
        e.manual(vec![
            Op::Create(theo_core::Item::new(camera, Some(FIRST))),
            Op::Set(FIRST.at("camera"), theo_core::Value::Ref(Some(camera))),
        ])
        .unwrap();
        let line = Line {
            id: 1,
            points: vec![point([2.5, 0.5], 1.)],
            closed: false,
            style: Default::default(),
            fill: None,
            ink: Ink {
                version: 1,
                tip: "round".into(),
                color: [0, 0, 90, 255],
                image: None,
                spacing: 1.,
                pressure: vec![],
                mix: 0.,
                scatter: 0.,
                seed: 0,
            },
        };
        for (i, content) in [
            Content::Scene3D,
            Content::Image,
            Content::Vector(vec![line]),
        ]
        .into_iter()
        .enumerate()
        {
            e.manual(vec![Op::Layer(
                Box::new(Layer::screen(
                    i as u64 + 2,
                    FIRST,
                    format!("層{i}"),
                    content,
                )),
                i + 1,
            )])
            .unwrap();
        }
        let mut r = Renderer::new().unwrap();
        r.register(underlay);
        assert_eq!(
            r.frame(e.project(), 0.).unwrap(),
            [30, 0, 0, 255, 0, 60, 0, 255, 0, 0, 90, 255]
        );
    }

    #[test]
    fn drawing_dot_frame_boundaries() {
        let mut e = Editor::new(Project::new("光".into(), 12, 6).unwrap());
        let id = e.project().layers()[0].uid();
        e.manual(vec![
            Op::Set(id.at("resolution"), Value::Vec2([2., 1.])),
            Op::Set(id.at("start"), Value::Time(1.0.into())),
            Op::Set(id.at("end"), Value::Time(2.0.into())),
        ])
        .unwrap();
        e.workspace().time = 1.;
        e.workspace().brush.color = [200, 50, 20];
        e.workspace().brush.opacity = 255;
        e.begin_grid([10., 3.]).unwrap();
        e.finish(false);
        let r = Renderer::new().unwrap();
        for time in [0., 1., 2., 1.] {
            let image = r.frame(e.project(), time).unwrap();
            for (i, &c) in image.as_chunks::<4>().0.iter().enumerate() {
                assert_eq!(
                    c,
                    if time == 1. && i % 12 >= 6 {
                        [200, 50, 20, 255]
                    } else {
                        [0; 4]
                    }
                );
            }
        }
        e.manual(vec![Op::Set(id.at("filter"), Value::Text("linear".into()))])
            .unwrap();
        let image = r.frame(e.project(), 1.).unwrap();
        assert!((1..255).contains(&image[5 * 4 + 3]));
    }

    #[test]
    fn drawing_part_clip_keeps_original_pixels() {
        use theo_core::{Cache, Editor, FIRST, Op, evaluate};
        let mut e = Editor::new(Project::new("扉".into(), 12, 12).unwrap());
        let base = Id(Kind::Layer, 1);
        e.workspace().brush.diameter = 4.;
        e.begin([6., 7.]).unwrap();
        e.finish(false);
        let mut ink = Layer::screen(2, FIRST, "錆".into(), Content::Raster);
        ink.values
            .insert("part_layer".into(), Value::Ref(Some(base)));
        e.manual(vec![
            Op::Set(base.at("mechanism"), Value::Text("gate".into())),
            Op::Layer(Box::new(ink), 1),
        ])
        .unwrap();
        e.begin([1., 7.]).unwrap();
        e.line([10., 7.]).unwrap();
        e.finish(false);
        let sample = |p: &Project, x: usize, y: usize| {
            let mut cache = Cache::default();
            let frame = evaluate(p, FIRST, 0.0.into(), &mut cache).unwrap();
            let l = &p.layers()[1];
            compose(
                &Input {
                    draft: false,
                    project: p,
                    frame,
                    layer: Some(l),
                },
                l,
            )
            .unwrap()[y * 12 + x][3]
        };
        assert_eq!(sample(e.project(), 1, 7), 0);
        assert!(sample(e.project(), 6, 7) > 0);
        e.manual(vec![
            Op::Set(Id(Kind::Layer, 2).at("spill"), Value::Bool(true)),
            Op::Set(base.at("opening"), Value::Number(10. / 3.)),
        ])
        .unwrap();
        assert!(sample(e.project(), 1, 1) > 0);
        assert_eq!(sample(e.project(), 1, 7), 0);
        assert!(e.project().layers()[1].pixel(1, 7)[3] > 0);
    }
}
