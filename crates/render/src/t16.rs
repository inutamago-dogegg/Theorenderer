use super::*;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use theo_core::{Editor, FIRST, Item, Kind, Layer, Op, Value};
static DRAWS: AtomicUsize = AtomicUsize::new(0);
static EFFECTS: AtomicUsize = AtomicUsize::new(0);

fn paint(input: &Input, g: &mut Gpu, target: &Texture) -> Result<()> {
    let pixels = match input.layer.unwrap().content {
        Content::Scene3D => {
            DRAWS.fetch_add(1, Relaxed);
            [21, 0, 0, 255, 0, 0, 0, 0]
        }
        Content::Shape => [0, 0, 0, 0, 0, input.frame.time.seconds() as u8, 0, 255],
        _ => unreachable!(),
    };
    g.queue.write_texture(
        target.as_image_copy(),
        &pixels,
        TexelCopyBufferLayout {
            bytes_per_row: Some(8),
            ..Default::default()
        },
        target.size(),
    );
    Ok(())
}
fn scene(input: &Input, v: &mut Vec<Step>) -> Result<()> {
    if input.layer.is_some_and(|l| l.content == Content::Scene3D) {
        v.push(Step {
            name: "scene",
            key: vec![],
            pass: Pass::Draw(paint),
        });
    }
    Ok(())
}
fn drawing(input: &Input, v: &mut Vec<Step>) -> Result<()> {
    if input.layer.is_some_and(|l| l.content == Content::Shape) {
        v.push(Step {
            name: "shape",
            key: input.frame.time.seconds().to_le_bytes().to_vec(),
            pass: Pass::Draw(paint),
        });
    }
    Ok(())
}
fn mirror(input: &Input, v: &mut Vec<Step>) -> Result<()> {
    if input.layer.is_none() {
        v.push(Step {
            name: "mirror",
            key: vec![],
            pass: Pass::Effect(|_, g, src, dst| {
                EFFECTS.fetch_add(1, Relaxed);
                g.encoder.copy_buffer_to_buffer(src, 0, dst, 4, 4);
                g.encoder.copy_buffer_to_buffer(src, 4, dst, 0, 4);
                Ok(())
            }),
        });
    }
    Ok(())
}
#[test]
fn t16_stage_time_order_effect_and_reuse() {
    let mut p = Project::new("試写".into(), 2, 1).unwrap();
    p.white = false;
    let mut e = Editor::new(p);
    let camera = Id(Kind::Camera, 1);
    let other = Id(Kind::Stage, 2);
    let layer = |n, stage, content| {
        Op::Layer(
            Box::new(Layer::screen(n, stage, format!("層{n}"), content)),
            n as usize - 1,
        )
    };
    e.manual(vec![
        Op::Create(Item::new(camera, Some(FIRST))),
        Op::Set(FIRST.at("camera"), Value::Ref(Some(camera))),
        Op::Create(Item::new(other, None)),
        layer(2, FIRST, Content::Scene3D),
        layer(3, FIRST, Content::Shape),
        layer(4, other, Content::Raster),
    ])
    .unwrap();
    e.workspace().selected = 4;
    let p = e.project();
    let mut r = Renderer::new().unwrap();
    r.register(drawing);
    assert_eq!(
        r.frame_at(p, FIRST, 5.0.into()).unwrap(),
        [0, 0, 0, 0, 0, 5, 0, 255]
    );
    let mut r = Renderer::new().unwrap();
    r.register(mirror);
    assert_eq!(r.frame_at(p, FIRST, 0.0.into()).unwrap(), [0; 8]);
    EFFECTS.store(0, Relaxed);
    let mut r = Renderer::new().unwrap();
    r.register(scene);
    assert_eq!(
        r.frame_at(p, FIRST, 0.0.into()).unwrap(),
        [21, 0, 0, 255, 0, 0, 0, 0]
    );
    r.register(drawing);
    assert_eq!(
        r.frame_at(p, FIRST, 1.0.into()).unwrap(),
        [21, 0, 0, 255, 0, 1, 0, 255]
    );
    r.register(mirror);
    for t in [2., 2., 3.] {
        assert_eq!(
            r.frame_at(p, FIRST, t.into()).unwrap(),
            [0, t as u8, 0, 255, 21, 0, 0, 255]
        );
    }
    assert_eq!(DRAWS.load(Relaxed), 3);
    assert_eq!(EFFECTS.load(Relaxed), 2);
    assert_eq!(r.frame(p, 3.).unwrap(), [0; 8]);
    let tex = r.screen_at(p, FIRST, 3.0.into()).unwrap();
    let buf = r.device.create_buffer(&BufferDescriptor {
        label: None,
        size: 8,
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = r.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        TexelCopyBufferInfo {
            buffer: &buf,
            layout: Default::default(),
        },
        tex.size(),
    );
    r.queue.submit([enc.finish()]);
    buf.slice(..).map_async(MapMode::Read, |s| s.unwrap());
    r.device.poll(PollType::wait_indefinitely()).unwrap();
    assert_eq!(
        &buf.slice(..).get_mapped_range().unwrap()[..],
        &[0, 3, 0, 255, 21, 0, 0, 255]
    );
    assert!(r.frame_at(p, Id(Kind::Stage, 99), 0.0.into()).is_err());
    r.register(scene);
    assert!(r.frame_at(p, FIRST, 0.0.into()).is_err());
}

#[test]
fn preparations_belong_to_the_renderer() {
    static BUILDS: AtomicUsize = AtomicUsize::new(0);
    struct Painter(Buffer);
    fn prepare(g: &Gpu) -> Painter {
        BUILDS.fetch_add(1, Relaxed);
        Painter(g.device.create_buffer_init(&util::BufferInitDescriptor {
            label: None,
            contents: &[7, 8, 9, 255],
            usage: BufferUsages::COPY_SRC,
        }))
    }
    fn feature(input: &Input, v: &mut Vec<Step>) -> Result<()> {
        if input.layer.is_some() {
            v.push(Step {
                name: "paint",
                key: input.frame.time.seconds().to_le_bytes().to_vec(),
                pass: Pass::Draw(|_, g, _| {
                    g.store::<Painter>(prepare);
                    *g.store::<u32>(|_| 0) += 1;
                    Ok(())
                }),
            });
        } else {
            v.push(Step {
                name: "copy",
                key: vec![],
                pass: Pass::Effect(|_, g, _, dst| {
                    let src = g
                        .store::<Painter>(|_| panic!("draw prepares the buffer"))
                        .0
                        .clone();
                    assert!(*g.store::<u32>(|_| 0) > 0);
                    g.encoder.copy_buffer_to_buffer(&src, 0, dst, 0, 4);
                    Ok(())
                }),
            });
        }
        Ok(())
    }
    let p = Project::new("準備".into(), 1, 1).unwrap();
    let mut a = Renderer::new().unwrap();
    let mut b = Renderer::new().unwrap();
    a.register(feature);
    b.register(feature);
    for (r, t, count) in [(&a, 0., 1), (&a, 1., 1), (&b, 0., 2), (&a, 2., 2)] {
        assert_eq!(r.frame(&p, t).unwrap(), [7, 8, 9, 255]);
        assert_eq!(BUILDS.load(Relaxed), count);
    }
    a.release_images();
    assert!(a.resources.borrow().is_empty());
    assert_eq!(b.frame(&p, 1.).unwrap(), [7, 8, 9, 255]);
    assert_eq!(BUILDS.load(Relaxed), 2);
    assert_eq!(a.frame(&p, 0.).unwrap(), [7, 8, 9, 255]);
    assert_eq!(BUILDS.load(Relaxed), 3);
}

#[test]
fn f42_fade_after_composition() {
    let mut p = Project::new("白い紙".into(), 3, 2).unwrap();
    p.white = true;
    let mut e = Editor::new(p);
    let effect = Id(Kind::Effect, 1);
    let usage = Id(Kind::EffectUse, 1);
    e.manual(vec![
        Op::Create(
            Item::new(effect, None)
                .with("type", Value::Text("fade".into()))
                .with("strength", Value::Number(0.5)),
        ),
        Op::Create(Item::new(usage, Some(FIRST)).with("effect", Value::Ref(Some(effect)))),
    ])
    .unwrap();
    let r = Renderer::new().unwrap();
    assert_eq!(
        r.frame(e.project(), 0.).unwrap(),
        [255, 255, 255, 128].repeat(6)
    );
    e.manual(vec![Op::Set(usage.at("enabled"), Value::Bool(false))])
        .unwrap();
    assert_eq!(r.frame(e.project(), 0.).unwrap(), [255; 24]);
}

#[test]
fn placed_picture_follows_source_edits_and_can_disappear_at_its_end() {
    let mut e = Editor::new(Project::new("点".into(), 4, 3).unwrap());
    let source = e.add_stage(false, vec![]).unwrap();
    e.configure_stage("印", (2, 2), 1.).unwrap();
    let id = Id(Kind::Layer, e.workspace().selected);
    e.switch_stage(FIRST, vec![]).unwrap();
    e.place_stage(source, true).unwrap();
    let r = Renderer::new().unwrap();
    assert_eq!(r.frame(e.project(), 0.).unwrap(), vec![0; 48]);
    e.switch_stage(source, vec![]).unwrap();
    let mut tile = vec![[0; 4]; 4096];
    tile[0] = [255, 0, 0, 255];
    e.manual(vec![Op::PatchTiles(
        id,
        theo_core::Tiles::from([(0, std::sync::Arc::new(tile))]),
    )])
    .unwrap();
    e.switch_stage(FIRST, vec![]).unwrap();
    assert_eq!(&r.frame(e.project(), 1.).unwrap()[..4], &[255, 0, 0, 255]);
    e.set_stage_hold(false).unwrap();
    assert_eq!(r.frame(e.project(), 1.).unwrap(), vec![0; 48]);
    assert_eq!(&r.frame(e.project(), 0.).unwrap()[..4], &[255, 0, 0, 255]);
}
