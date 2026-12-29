use super::*;
use theo_core::{Kind, Op, Value};

fn studio(path: &std::path::Path) -> H {
    let dir = path.join("動く絵");
    storage::Writer::new(dir.clone())
        .submit(
            &Project::new("動く絵".into(), 64, 48).unwrap(),
            Mode::Create,
        )
        .recv()
        .unwrap()
        .unwrap();
    let state = p0::screen_state();
    let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
    let mut h = Harness::builder()
        .renderer(gpu)
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(path.join("config"), path.join("projects"), Some(state)),
        );
    h.state_mut().open(dir);
    wait(&mut h, |s| {
        s.doc.as_ref().is_some_and(|d| d.rect.is_positive())
    });
    h
}
fn wait_for_menu(h: &mut H, name: &str) {
    let started = Instant::now();
    while h.query_by_label(name).is_none() {
        assert!(started.elapsed() < Duration::from_secs(5), "{name}");
        h.step();
    }
}
fn drop_files(h: &mut H, paths: Vec<PathBuf>) {
    let center = doc(h).rect.center();
    h.hover_at(center);
    h.step();
    for path in paths {
        h.input_mut()
            .dropped_files
            .push(Arc::new(incoming::Pasted(path)));
    }
    h.step();
    wait(h, |s| s.doc.as_ref().unwrap().jobs.is_empty());
    assert!(doc(h).error.is_empty(), "{}", doc(h).error);
}
#[test]
fn transparent_sequence_gap_retime_repaint_save_and_export() {
    let path = root();
    let mut h = studio(&path);
    let d = h.state_mut().doc.as_mut().unwrap();
    let stage = d.editor.project().selected_stage();
    d.apply_ops(vec![Op::Set(stage.at("duration"), Value::Time(0.2.into()))]);
    let a = path.join("波9.png");
    let b = path.join("波11.png");
    let mut img = image::RgbaImage::new(64, 48);
    img.put_pixel(32, 24, image::Rgba([20, 90, 180, 128]));
    img.save(&a).unwrap();
    image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 45, 22, 255]))
        .save(&b)
        .unwrap();
    drop_files(&mut h, vec![b.clone(), a.clone()]);
    let p = doc(&h).editor.project();
    let fps = p.fps.map_or(30., |t| t.seconds());
    let layer = p
        .layers()
        .iter()
        .find(|l| l.values.contains_key("frames"))
        .unwrap();
    let uid = layer.uid();
    let render = render::Renderer::new().unwrap();
    let first = render.frame(p, 0.).unwrap();
    assert_eq!(first, img.into_raw());
    assert_eq!(first, render.frame(p, 1. / fps).unwrap());
    let last = render.frame(p, 2. / fps).unwrap();
    let pixel = |x: usize, y: usize| last.as_chunks::<4>().0[y * 64 + x];
    assert_eq!(pixel(28, 20), [200, 45, 22, 255]);
    assert_eq!(pixel(27, 20)[3], 0);
    assert_eq!(pixel(36, 28)[3], 0);
    let d = h.state_mut().doc.as_mut().unwrap();
    d.editor.undo();
    assert!(d.editor.project().layer(uid).is_err());
    d.editor.redo();
    d.changed();
    click(&mut h, "時間");
    let band = doc(&h).state.motion.exposure.unwrap();
    let edge = band.right_center();
    let end = edge + vec2(band.width(), 0.);
    let alt = Modifiers {
        alt: true,
        ..Default::default()
    };
    h.hover_at(edge);
    h.step();
    h.event(Event::ModifiersChanged(alt));
    h.event(Event::PointerButton {
        pos: edge,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: alt,
    });
    h.step();
    h.hover_at(end);
    h.step();
    h.event(Event::PointerButton {
        pos: end,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: alt,
    });
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    h.step();
    let d = h.state_mut().doc.as_mut().unwrap();
    assert_eq!(first, render.frame(d.editor.project(), 3. / fps).unwrap());
    assert_eq!(last, render.frame(d.editor.project(), 4. / fps).unwrap());
    crate::ui::motion::seek(d, 4. / fps);
    let label = d.editor.project().layer(uid).unwrap().name.clone();
    h.step();
    h.get_by_label(&label).click_secondary();
    wait_for_menu(&mut h, "このコマを取り出す");
    click(&mut h, "このコマを取り出す");
    let d = h.state_mut().doc.as_mut().unwrap();
    let p = d.editor.project();
    let cel = p
        .layers()
        .iter()
        .find(|l| l.id == p.workspace.selected)
        .unwrap();
    assert_eq!(cel.pixel(32, 24), [200, 45, 22, 255]);
    let id = cel.uid();
    let mut tiles = cel.tiles().clone();
    Arc::make_mut(tiles.get_mut(&0).unwrap())[24 * theo_core::SIDE as usize + 32] = [0; 4];
    d.apply_ops(vec![Op::PatchTiles(id, tiles)]);
    let edited = render.frame(d.editor.project(), 4. / fps).unwrap();
    assert_eq!(edited[(24 * 64 + 32) * 4 + 3], 0);
    assert_eq!(last, render.frame(d.editor.project(), 5. / fps).unwrap());
    assert_eq!(image::open(b).unwrap().into_rgba8().get_pixel(4, 4)[3], 255);
    drawing::save_for_reopen(&mut h);
    let dir = path.join("動く絵");
    let saved = storage::open(&dir).unwrap();
    assert_eq!(edited, render.frame(&saved, 4. / fps).unwrap());
    click(&mut h, "書き出す");
    click(&mut h, "連番");
    wait(&mut h, |s| s.doc.as_ref().unwrap().export.picture_ready());
    click(&mut h, "書き出す");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().export.label() == "書き出し完了"
    });
    let output = dir.join("書き出し/作品-001");
    assert_eq!(
        image::open(output.join("000004.png"))
            .unwrap()
            .into_rgba8()
            .into_raw(),
        edited
    );
    let mut other = studio(&root());
    drop_files(&mut other, vec![output]);
    for i in 0..6 {
        assert_eq!(
            render
                .frame(
                    other.state().doc.as_ref().unwrap().editor.project(),
                    i as f64 / fps
                )
                .unwrap(),
            render.frame(&saved, i as f64 / fps).unwrap()
        );
    }
}

#[test]
fn folder_of_one_hundred_uses_one_layer_and_keeps_the_last_frame() {
    let path = root();
    let dir = path.join("波");
    fs::create_dir(&dir).unwrap();
    for n in 1..=100 {
        image::RgbaImage::from_pixel(4, 4, image::Rgba([n as u8 % 2, 90, 210, 255]))
            .save(dir.join(format!("{n}.png")))
            .unwrap();
    }
    let mut h = studio(&path);
    drop_files(&mut h, vec![dir]);
    let p = doc(&h).editor.project();
    assert_eq!(p.items(Kind::Asset).count(), 2);
    let l = p
        .layers()
        .iter()
        .find(|l| l.values.contains_key("frames"))
        .unwrap();
    let f = p.fps.map_or(30., |t| t.seconds());
    let at = |i: f64| {
        render::lettering::frame_pixels(l, p, i / f)
            .unwrap()
            .get_pixel(32, 24)[0]
    };
    assert_eq!((at(98.), at(99.)), (1, 0));
    assert!(render::lettering::frame_pixels(l, p, 100. / f).is_none());
}
#[test]
fn sheet_grid_and_reading_order() {
    let path = root();
    let file = path.join("花.png");
    let mut img = image::RgbaImage::new(64, 48);
    for (x, y, p) in img.enumerate_pixels_mut() {
        if (4..28).contains(&(x % 32)) && (3..21).contains(&(y % 24)) {
            *p = image::Rgba([40 + 50 * (x / 32 + 2 * (y / 24)) as u8, 96, 125, 255]);
        }
    }
    img.save(&file).unwrap();
    let mut h = studio(&path);
    drop_files(&mut h, vec![file]);
    let p = doc(&h).editor.project();
    let label = p
        .layers()
        .iter()
        .find(|l| l.id == p.workspace.selected)
        .unwrap()
        .name
        .clone();
    h.get_by_label(&label).click_secondary();
    wait_for_menu(&mut h, "コマに分ける");
    click(&mut h, "コマに分ける");
    let shots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/sequence");
    fs::create_dir_all(&shots).unwrap();
    for (size, name) in [(vec2(1280., 800.), "wide"), (vec2(860., 600.), "narrow")] {
        h.set_size(size);
        h.hover_at(pos2(4., 4.));
        h.step();
        idle(&mut h);
        let button = h.get_by_label("分ける").rect();
        assert!(
            button.is_positive() && Rect::from_min_size(Pos2::ZERO, size).contains_rect(button)
        );
        drain(&h);
        h.render()
            .unwrap()
            .save(shots.join(format!("{name}.png")))
            .unwrap();
    }
    click(&mut h, "分ける");
    wait(&mut h, |s| s.doc.as_ref().unwrap().jobs.is_empty());
    let p = doc(&h).editor.project();
    let l = p
        .layers()
        .iter()
        .find(|l| l.values.contains_key("frames"))
        .unwrap();
    let f = p.fps.map_or(30., |t| t.seconds());
    for i in 0..4 {
        let img = render::lettering::frame_pixels(l, p, i as f64 / f).unwrap();
        assert_eq!(img.get_pixel(32, 24)[0], 40 + 50 * i);
    }
}

#[test]
fn draw_over_sequence_change_two_lines_together_and_reopen() {
    let path = root();
    let mut h = studio(&path);
    let files = [1, 2].map(|n| {
        let file = path.join(format!("紙{n}.png"));
        image::RgbaImage::from_pixel(64, 48, image::Rgba([0u8; 4]))
            .save(&file)
            .unwrap();
        file
    });
    drop_files(&mut h, files.to_vec());
    key(&mut h, Key::B);
    let render = render::Renderer::new().unwrap();
    let picture = |p: &Project, n: u32| {
        render
            .frame(p, f64::from(n) / p.fps.map_or(30., |t| t.seconds()))
            .unwrap()
    };
    let empty = picture(doc(&h).editor.project(), 0);
    let zoom = doc(&h).editor.project().workspace.zoom;
    let gap = 10. * zoom;
    let line = |h: &mut H, y| drawing::drag(h, vec2(-16. * zoom, y), vec2(16. * zoom, y));
    line(&mut h, -gap);
    let first = picture(doc(&h).editor.project(), 0);
    assert_ne!(first, empty);
    assert_eq!(picture(doc(&h).editor.project(), 1), first);
    click(&mut h, "このコマだけ");
    line(&mut h, gap);
    let both = picture(doc(&h).editor.project(), 0);
    assert_ne!(both, first);
    assert_eq!(picture(doc(&h).editor.project(), 1), empty);
    click(&mut h, "次のコマ");
    assert!(doc(&h).editor.project().workspace.time > 0.);
    click(&mut h, "描いたコマへ");
    assert_eq!(doc(&h).editor.project().workspace.time, 0.);
    key(&mut h, Key::V);
    drawing::drag(&mut h, vec2(0., gap), vec2(0., gap));
    let pos = doc(&h).rect.center() - vec2(0., gap);
    h.hover_at(pos);
    h.step();
    h.event(Event::ModifiersChanged(Modifiers::CTRL));
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::CTRL,
        });
        h.step();
    }
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    click(&mut h, "全コマ");
    assert_eq!(picture(doc(&h).editor.project(), 1), both);
    ctrl(&mut h, Key::Z);
    assert_eq!(picture(doc(&h).editor.project(), 1), empty);
    drawing::save_for_reopen(&mut h);
    let saved = storage::open(&path.join("動く絵")).unwrap();
    assert_eq!(picture(&saved, 0), both);
    assert_eq!(picture(&saved, 1), empty);
}
