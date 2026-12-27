use super::*;
use theo_core::{Edit, Editor, FIRST, Item, Kind, Op, Value::*};

#[test]
fn painted_coast_matches_screen_after_effect() -> Result<()> {
    let mut editor = Editor::new(scene::coast::coast("書き出し".into())?);
    let node = Id(Kind::Node, 1);
    editor
        .manual(vec![
            Op::Create(
                Item::new(node, Some(FIRST))
                    .with("op", Choice("constant".into()))
                    .with("input", Number(1.25)),
            ),
            Op::Create(
                Item::new(Id(Kind::Wire, 1), Some(FIRST))
                    .with("from", Address(node.at("out")))
                    .with("to", Address(Id(Kind::Object, 6).at("position.y"))),
            ),
        ])
        .unwrap();
    editor.edit(Edit::Add("光".into())).unwrap();
    editor.workspace().brush.color = [255, 20, 120];
    editor.begin([300., 500.]).unwrap();
    editor.line([1400., 500.]).unwrap();
    editor.finish(false);
    editor.edit(Edit::Key(0., 20.)).unwrap();
    editor.edit(Edit::Key(1., 230.)).unwrap();
    let p = editor.project();
    let mut renderer = Renderer::new()?;
    // 効果を通る経路も含める。画面の上半分と下半分を交換する。
    renderer.register(|input, steps| {
        if input.layer.is_none() {
            steps.push(Step {
                name: "swap-halves",
                key: vec![],
                pass: Pass::Effect(|_, gpu, src, dst| {
                    let half = 1920 * 1080 * 2;
                    gpu.encoder.copy_buffer_to_buffer(src, 0, dst, half, half);
                    gpu.encoder.copy_buffer_to_buffer(src, half, dst, 0, half);
                    Ok(())
                }),
            });
        }
        Ok(())
    });
    let mut before: Option<Vec<u8>> = None;
    for time in [0., 0.75] {
        let tex = renderer.screen_at(p, FIRST, time.into())?;
        let buf = renderer.device.create_buffer(&BufferDescriptor {
            label: None,
            size: 1920 * 1080 * 4,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = renderer.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            tex.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buf,
                layout: TexelCopyBufferLayout {
                    bytes_per_row: Some(1920 * 4),
                    ..Default::default()
                },
            },
            tex.size(),
        );
        renderer.queue.submit([enc.finish()]);
        buf.slice(..).map_async(MapMode::Read, |s| s.unwrap());
        renderer.device.poll(PollType::wait_indefinitely()).unwrap();
        let bytes = renderer.frame_at(p, FIRST, time.into())?;
        let screen = buf.slice(..).get_mapped_range().unwrap();
        let (pixels, _) = bytes.as_chunks::<4>();
        let (screen_pixels, _) = screen.as_chunks::<4>();
        for (i, (a, b)) in pixels.iter().zip(screen_pixels).enumerate() {
            assert_eq!(a[3], b[3], "画素 {i}");
            for k in 0..3 {
                assert!(
                    ((a[k] as u16 * a[3] as u16 + 127) / 255).abs_diff(b[k] as u16) <= 1,
                    "画素 {i} {a:?} {b:?}"
                );
            }
        }
        if let Some(old) = before {
            assert!(old != bytes)
        }
        before = Some(bytes);
    }
    Ok(())
}
