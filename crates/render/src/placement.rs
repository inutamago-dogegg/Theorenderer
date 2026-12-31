use super::*;
use egui::{Color32, FontId, text::Fonts};
use theo_core::{
    Content, Value,
    placement::{CopyPose, generator, number, poses, value},
};

pub(super) fn feature(input: &Input, steps: &mut Vec<Step>) -> Result<()> {
    if let Some(l) = input.layer
        && matches!(l.content, Content::Shape | Content::Text)
        && (l.content == Content::Shape || generator(input.frame, l.uid()).is_some())
    {
        let f = input.frame;
        let key = if generator(f, l.uid()).is_some()
            || scene::surface::follow::owner(input.project, l).is_some()
        {
            let mut key = f.render_stamp().to_le_bytes().to_vec();
            key.extend(f.time.seconds().to_le_bytes());
            key
        } else {
            // ほかの物が動いても、自分の値が同じなら塗り直さない。
            let mut key = format!(
                "{:?}{:?}{:?}",
                input.project.size(),
                crate::lettering::resolved(input),
                f.copy_layers.get(&(l.uid(), 0))
            )
            .into_bytes();
            if let Some(area) = &l.gradient_area {
                use std::hash::{DefaultHasher, Hash, Hasher};
                let mut hash = DefaultHasher::new();
                area.hash(&mut hash);
                key.extend(hash.finish().to_le_bytes());
            }
            key
        };
        steps.push(Step {
            name: "placement",
            key,
            pass: Pass::Draw(draw),
        });
    }
    Ok(())
}

struct Mask {
    width: usize,
    height: usize,
    alpha: Vec<u8>,
}
impl Mask {
    fn text(text: &str, size: f32) -> Result<Self> {
        let defs = crate::fonts::system();
        if defs.font_data.is_empty() {
            return Err(std::io::Error::other(
                "文字を描けません。作品は残っています。日本語の書体を確認してください。",
            ));
        }
        let mut fonts = Fonts::new(Default::default(), defs);
        let galley = fonts.with_pixels_per_point(1.).layout_no_wrap(
            text.into(),
            FontId::proportional(size),
            Color32::WHITE,
        );
        let atlas = fonts.image();
        let width = galley.size().x.ceil() as usize;
        let height = galley.size().y.ceil() as usize;
        let len = width
            .checked_mul(height)
            .filter(|&n| n <= 16777216)
            .ok_or_else(|| {
                std::io::Error::other(
                    "文字が大きすぎます。原文は残っています。文字を小さくしてください。",
                )
            })?;
        let mut alpha = vec![0u8; len];
        for row in &galley.rows {
            for quad in row.row.visuals.mesh.vertices.as_chunks::<4>().0 {
                let pos = row.pos + quad[0].pos.to_vec2();
                let uv = quad[0].uv;
                for y in 0..(quad[3].uv.y - uv.y) as usize {
                    for x in 0..(quad[3].uv.x - uv.x) as usize {
                        let dx = pos.x.round() as isize + x as isize;
                        let dy = pos.y.round() as isize + y as isize;
                        if (0..width as isize).contains(&dx) && (0..height as isize).contains(&dy) {
                            let a = &mut alpha[dy as usize * width + dx as usize];
                            *a = (*a).max(atlas[(uv.x as usize + x, uv.y as usize + y)].a());
                        }
                    }
                }
            }
        }
        Ok(Self {
            width,
            height,
            alpha,
        })
    }
}

fn draw(input: &Input, g: &mut Gpu, target: &Texture) -> Result<()> {
    let l = input.layer.unwrap();
    let f = input.frame;
    let id = l.uid();
    if l.content == Content::Text
        && let Some(node) = generator(f, id)
        && theo_core::placement::text_unit(f, node).is_some()
    {
        return crate::lettering::paint(input, g, target);
    }
    let n = |k| number(f, id, k);
    let (w, h) = input.project.size();
    if l.is_gradient() {
        if scene::surface::follow::owner(input.project, l).is_none() {
            let (bounds, pixels) = theo_core::gradient::Gradient::patch(l, f, (w, h));
            crate::drawing::write(g.queue, target, bounds, &pixels);
            return Ok(());
        }
        return upload(
            input,
            g,
            target,
            theo_core::gradient::Gradient::pixels(l, f, (w, h)),
        );
    }
    let mut pixels = vec![[0u8; 4]; w as usize * h as usize];
    let mask = if l.content == Content::Text {
        let text = match value(f, id, "text") {
            Some(Value::Text(s)) => s.as_str(),
            _ => "",
        };
        let size = n("size");
        if !(1.0..=512.).contains(&size) || text.chars().count() > 16384 {
            return Err(Error::other(
                "文字を描けません。原文は残っています。文字サイズを1〜512にして、長い文章は分けてください。",
            ));
        }
        Some(Mask::text(text, size as f32)?)
    } else {
        None
    };
    let circle = matches!(value(f,id,"shape"),Some(Value::Text(s)) if s=="circle");
    let (width, height) = mask.as_ref().map_or((n("width"), n("height")), |m| {
        (m.width as f64, m.height as f64)
    });
    let base = match value(f, id, "color") {
        // 文字の色は、一つだけの時と同じ色で並べる。
        Some(v) => match input.project.light_color(&id.at("color"), v.clone()) {
            Value::Color(c) => c,
            _ => [1.; 4],
        },
        _ => [1.; 4],
    };
    let (ox, oy, rot) = (n("position.x"), n("position.y"), n("rotation").to_radians());
    let (sx, sy) = (n("scale.x"), n("scale.y"));
    // 並べる規則のない図形は、一つだけをその場に描く。
    let places = generator(f, id).map_or_else(
        || {
            vec![CopyPose {
                slot: 0,
                offset: [0.; 3],
                angle: 0.,
                scale: 1.,
                alpha: 1.,
                delay: 0.,
                color: None,
            }]
        },
        |node| poses(f, node),
    );
    for pose in places {
        let [ox, oy, rot, sx, sy] = f
            .copy_layers
            .get(&(id, pose.slot))
            .map(|&[x, y, r, u, v]| [x, y, r.to_radians(), u, v])
            .unwrap_or([ox, oy, rot, sx, sy]);
        if sx == 0. || sy == 0. || width <= 0. || height <= 0. {
            continue;
        }
        if pose.scale == 0. || pose.alpha == 0. {
            continue;
        }
        let (sx, sy) = (sx * pose.scale, sy * pose.scale);
        let (s, c) = (rot + pose.angle).sin_cos();
        let [x, y, _] = pose.offset;
        let (cx, cy) = (ox + x, oy + y);
        let rx = (c.abs() * (width * sx).abs() + s.abs() * (height * sy).abs()) / 2.;
        let ry = (s.abs() * (width * sx).abs() + c.abs() * (height * sy).abs()) / 2.;
        let col = pose.color.unwrap_or(base);
        let rgb = [col[0], col[1], col[2]].map(|v| {
            if v <= 0.0031308 {
                12.92 * v
            } else {
                1.055 * v.powf(1. / 2.4) - 0.055
            }
        });
        for j in (cy - ry) as u32..((cy + ry).ceil() as u32).min(h) {
            for i in (cx - rx) as u32..((cx + rx).ceil() as u32).min(w) {
                let (dx, dy) = (i as f64 + 0.5 - cx, j as f64 + 0.5 - cy);
                let (u, v) = ((dx * c + dy * s) / sx, (-dx * s + dy * c) / sy);
                let alpha = if let Some(m) = &mask {
                    let (a, b) = (u + width / 2., v + height / 2.);
                    if !(0.0..width).contains(&a) || !(0.0..height).contains(&b) {
                        continue;
                    }
                    m.alpha[b as usize * m.width + a as usize] as f64 / 255.
                } else if circle {
                    (0.5 + (1. - (2. * u / width).hypot(2. * v / height)) * width.min(height) / 2.)
                        .clamp(0., 1.)
                } else {
                    (0.5 + (width / 2. - u.abs()).min(height / 2. - v.abs())).clamp(0., 1.)
                } * col[3]
                    * pose.alpha;
                if alpha <= 0. {
                    continue;
                }
                let p = &mut pixels[j as usize * w as usize + i as usize];
                let back = p[3] as f64 / 255. * (1. - alpha);
                for k in 0..3 {
                    p[k] = ((rgb[k] * 255. * alpha + p[k] as f64 * back) / (alpha + back)).round()
                        as u8
                }
                p[3] = ((alpha + back) * 255.).round() as u8;
            }
        }
    }
    upload(input, g, target, pixels)
}
fn upload(input: &Input, g: &mut Gpu, target: &Texture, pixels: Vec<[u8; 4]>) -> Result<()> {
    let w = input.project.size().0;
    let pixels = scene::surface::follow::warp(input, &pixels)?.unwrap_or(pixels);
    g.queue.write_texture(
        target.as_image_copy(),
        pixels.as_flattened(),
        TexelCopyBufferLayout {
            bytes_per_row: Some(w * 4),
            ..Default::default()
        },
        target.size(),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use theo_core::{Editor, FIRST, Item, Kind, Layer, Op};
    #[test]
    fn editing_the_guide_moves_and_turns_the_last_letter() {
        use theo_core::{Cache, Ink, Line, drawing::point, evaluate};
        let mut e = Editor::new(Project::new("線の上の文字".into(), 160, 120).unwrap());
        let node = Id(Kind::Node, 1);
        let line = |end| Line {
            id: 7,
            style: Default::default(),
            points: vec![point([20., 20.], 2.), point(end, 2.)],
            closed: false,
            fill: None,
            ink: Ink {
                version: 1,
                tip: "round".into(),
                image: None,
                color: [0, 0, 0, 255],
                spacing: 1.,
                pressure: vec![],
                scatter: 0.,
                mix: 0.,
                seed: 0,
            },
        };
        let guide = Layer::screen(
            2,
            FIRST,
            "線".into(),
            Content::Vector(vec![line([120., 20.])]),
        );
        let path = guide.uid();
        let mut layer = Layer::screen(3, FIRST, "文字".into(), Content::Text);
        let id = layer.uid();
        layer
            .values
            .insert("text".into(), Value::Text("朝夕".into()));
        layer
            .values
            .insert("pattern".into(), Value::Ref(Some(node)));
        e.manual(vec![
            Op::Layer(Box::new(guide), 1),
            Op::Create(
                Item::new(node, Some(FIRST))
                    .with("op", Value::Choice("array".into()))
                    .with("textUnit", Value::Choice("letter".into()))
                    .with("textPath", Value::Ref(Some(path)))
                    .with("textLine", Value::Text("7".into()))
                    .with("followPath", Value::Bool(true)),
            ),
            Op::Layer(Box::new(layer), 2),
        ])
        .unwrap();
        let last = |p: &Project| {
            let mut cache = Cache::default();
            let f = evaluate(p, FIRST, 0.0.into(), &mut cache).unwrap();
            let pose = crate::lettering::letter_positions(p, f, id).pop().unwrap();
            (
                pose.offset[0] + number(f, id, "position.x"),
                pose.offset[1] + number(f, id, "position.y"),
                pose.angle,
            )
        };
        assert_eq!(last(e.project()), (120., 20., 0.));
        e.manual(vec![Op::Lines(path, vec![line([20., 95.])])])
            .unwrap();
        let (x, y, angle) = last(e.project());
        assert!(
            (x - 20.).abs() < 1e-6
                && (y - 95.).abs() < 1e-6
                && (angle - std::f64::consts::FRAC_PI_2).abs() < 1e-6
        );
    }
    #[test]
    fn a_word_enters_together_and_the_next_waits_in_the_exported_picture() {
        let mut e = Editor::new(Project::new("文字の時間".into(), 192, 96).unwrap());
        let node = Id(Kind::Node, 1);
        let mut layer = Layer::screen(2, FIRST, "文字".into(), Content::Text);
        for (key, v) in [
            ("pattern", Value::Ref(Some(node))),
            ("position.x", Value::Number(40.)),
            ("position.y", Value::Number(48.)),
            ("text", Value::Text("空海 月".into())),
            ("size", Value::Number(24.)),
            ("color", Value::Color([0., 0., 1., 1.])),
        ] {
            layer.values.insert(key.into(), v);
        }
        e.manual(vec![
            Op::Create(
                Item::new(node, Some(FIRST))
                    .with("op", Value::Choice("array".into()))
                    .with("layout", Value::Choice("curve".into()))
                    .with("bend", Value::Number(0.))
                    .with("textUnit", Value::Choice("word".into()))
                    .with("textAlpha", Value::Number(0.))
                    .with("textDelay", Value::Number(1.))
                    .with("spacing", Value::Number(96.)),
            ),
            Op::Layer(Box::new(layer), 1),
        ])
        .unwrap();
        let renderer = Renderer::new().unwrap();
        let visible = |p: &Project, t: f64| {
            let pixels = renderer.frame(p, t).unwrap();
            let mut counts = [0usize; 3];
            for (i, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
                if pixel[2] > pixel[0] && pixel[3] > 128 {
                    counts[match i % 192 {
                        0..40 => 0,
                        40..96 => 1,
                        _ => 2,
                    }] += 1;
                }
            }
            counts.map(|n| n > 5)
        };
        assert_eq!(visible(e.project(), 1.), [true, true, false]);
        assert_eq!(visible(e.project(), 2.), [true, true, true]);
        e.manual(vec![Op::Set(
            node.at("textOrder"),
            Value::Choice("reverse".into()),
        )])
        .unwrap();
        assert_eq!(visible(e.project(), 1.), [false, false, true]);
    }
    #[test]
    fn a_shape_without_an_arrangement_is_drawn_once() {
        let mut e = Editor::new(Project::new("図形".into(), 32, 32).unwrap());
        let mut layer = Layer::screen(2, FIRST, "四角".into(), Content::Shape);
        for (k, v) in [
            ("position.x", 16.),
            ("position.y", 16.),
            ("width", 8.),
            ("height", 8.),
        ] {
            layer.values.insert(k.into(), Value::Number(v));
        }
        layer
            .values
            .insert("color".into(), Value::Color([0., 0., 1., 1.]));
        e.manual(vec![Op::Layer(Box::new(layer), 1)]).unwrap();
        let picture = Renderer::new().unwrap().frame(e.project(), 0.).unwrap();
        let at = |x: usize, y: usize| &picture[(y * 32 + x) * 4..][..4];
        assert_eq!(at(16, 16), [0, 0, 255, 255]);
        assert_eq!(at(4, 4)[3], 0);
    }
    #[test]
    fn shapes_and_text_reach_export() {
        let renderer = Renderer::new().unwrap();
        for content in [Content::Shape, Content::Text] {
            let mut e = Editor::new(Project::new("文字と図形".into(), 128, 64).unwrap());
            let node = Id(Kind::Node, 1);
            let mut layer = Layer::screen(2, FIRST, "印".into(), content);
            for (k, v) in [
                ("pattern", Value::Ref(Some(node))),
                ("position.x", Value::Number(32.)),
                ("position.y", Value::Number(32.)),
                ("text", Value::Text("灯".into())),
                ("size", Value::Number(26.)),
                ("width", Value::Number(16.)),
                ("height", Value::Number(16.)),
                ("color", Value::Color([0., 0., 1., 1.])),
            ] {
                layer.values.insert(k.into(), v);
            }
            e.manual(vec![
                Op::Create(
                    Item::new(node, Some(FIRST))
                        .with("op", Value::Choice("array".into()))
                        .with("layout", Value::Choice("grid".into()))
                        .with("copies", Value::Number(2.))
                        .with("spacing", Value::Number(64.)),
                ),
                Op::Create(
                    Item::new(Id(Kind::Node, 2), Some(FIRST))
                        .with("op", Value::Choice("adjust".into()))
                        .with("element", Value::Element(node, "1".into()))
                        .with("tinted", Value::Bool(true))
                        .with("color", Value::Color([1., 0., 0., 1.])),
                ),
                Op::Layer(Box::new(layer), 1),
            ])
            .unwrap();
            let pixels = renderer.frame(e.project(), 0.).unwrap();
            // 色だけを変えたので、縁の透明度も左右で一致する。
            for row in pixels.as_chunks::<{ 128 * 4 }>().0 {
                let (left, right) = row.split_at(64 * 4);
                for (a, b) in left.as_chunks::<4>().0.iter().zip(right.as_chunks::<4>().0) {
                    assert_eq!(a[3], b[3]);
                }
            }
            for side in 0..2 {
                let mut visible = 0;
                for row in pixels.as_chunks::<{ 128 * 4 }>().0 {
                    for pixel in row[side * 256..(side + 1) * 256].as_chunks::<4>().0 {
                        if pixel[3] > 128 {
                            assert_eq!(pixel[if side == 0 { 2 } else { 0 }], 255);
                            visible += 1;
                        }
                    }
                }
                assert!(visible > 8)
            }
        }
    }
}
