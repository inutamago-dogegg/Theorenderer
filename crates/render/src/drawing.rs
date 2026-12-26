use super::*;
use theo_core::{Content, drawing::Canvas};
pub(super) fn drawing(input: &Input, steps: &mut Vec<Step>) -> Result<()> {
    if let Some(l) = input.layer
        && let Content::Vector(lines) = &l.content
        && !lines.is_empty()
    {
        steps.push(Step {
            name: "drawing",
            key: theo_core::drawing::stamp(lines),
            pass: Pass::Draw(paint),
        });
    }
    Ok(())
}
fn paint(input: &Input, g: &mut Gpu, texture: &Texture) -> Result<()> {
    let (w, h) = input.project.size();
    if let Some(l) = input.layer
        && let Content::Vector(lines) = &l.content
    {
        let queue = g.queue.clone();
        let pixels = g.store(|_| Canvas::default()).update(lines, w, h);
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
}
