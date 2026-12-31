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
fn cancelling_pending_photos_before_opening_another_work_keeps_the_edit() {
    let path = root();
    let mut h = studio(&path);
    let d = h.state_mut().doc.as_mut().unwrap();
    let dir = d.path.clone();
    d.add_layer();
    let before = d.editor.project().layers().to_vec();
    let file = path.join("空.png");
    image::RgbaImage::from_pixel(2, 2, image::Rgba([40, 90, 180, 255]))
        .save(&file)
        .unwrap();
    assert!(REG.route(
        d,
        &incoming::Target::Screen("canvas"),
        incoming::Input::File(file),
        Pos2::ZERO
    ));
    // 一覧からごみ箱へ移す直前と同じ確認。開いている作品は動かせない。
    assert!(storage::check_move(&dir).is_err());
    h.state_mut().leave(Exit::Home);
    assert_eq!(h.state().dialog, Some(Dialog::Jobs));
    // 確認中に結果が届く前に「処理を取りやめて閉じる」を選ぶ。
    h.state_mut().doc.as_mut().unwrap().jobs.clear();
    h.state_mut().leave(Exit::Home);
    wait(&mut h, |s| s.doc.is_none());
    let saved = storage::recover(&dir).unwrap();
    assert_eq!(saved.layers(), before.as_slice());
    assert_eq!(saved.items(Kind::Asset).count(), 0);
    let other = path.join("別の絵");
    storage::Writer::new(other.clone())
        .submit(
            &Project::new("別の絵".into(), 64, 48).unwrap(),
            Mode::Create,
        )
        .recv()
        .unwrap()
        .unwrap();
    h.state_mut().open(other);
    wait(&mut h, |s| s.doc.is_some());
    assert_eq!(doc(&h).editor.project().items(Kind::Asset).count(), 0);
    assert_eq!(doc(&h).editor.project().layers().len(), 1);
}

#[test]
fn photo_stays_by_the_original_layer_and_undo_removes_its_file() {
    let path = root();
    let file = path.join("海.png");
    image::RgbaImage::from_pixel(4, 4, image::Rgba([20, 90, 180, 255]))
        .save(&file)
        .unwrap();
    let mut h = studio(&path);
    let d = h.state_mut().doc.as_mut().unwrap();
    assert!(REG.route(
        d,
        &incoming::Target::Screen("canvas"),
        incoming::Input::File(file),
        Pos2::ZERO,
    ));
    d.add_layer();
    let before = d.editor.project().layers().to_vec();
    d.editor.workspace().time = 0.5;
    wait(&mut h, |s| s.doc.as_ref().unwrap().jobs.is_empty());
    let d = h.state_mut().doc.as_mut().unwrap();
    let p = d.editor.project();
    assert_eq!(p.layers().last().unwrap().uid(), before[1].uid());
    let id = p.items(Kind::Asset).next().unwrap().id;
    let placed = p.layers().to_vec();
    assert!(
        placed
            .iter()
            .any(|l| l.values.get("image") == Some(&Value::Ref(Some(id))))
    );
    d.editor.undo();
    assert_eq!(d.editor.project().layers(), before.as_slice());
    assert!(d.editor.project().asset_file(id).is_err());
    d.editor.redo();
    assert_eq!(d.editor.project().layers(), placed.as_slice());
    assert!(d.editor.project().asset_file(id).is_ok());
}

/// 置いた写真は、角を引けば比を保って広がり、上の丸で回り、一押しで画面を覆う。
#[test]
fn a_photo_is_resized_turned_and_spread_over_the_canvas() {
    let path = root();
    let file = path.join("空.png");
    image::RgbaImage::from_pixel(30, 20, image::Rgba([20, 90, 180, 255]))
        .save(&file)
        .unwrap();
    let mut h = studio(&path);
    let d = h.state_mut().doc.as_mut().unwrap();
    d.draw_tool("選択");
    assert!(REG.route(
        d,
        &incoming::Target::Screen("canvas"),
        incoming::Input::File(file),
        Pos2::ZERO,
    ));
    wait(&mut h, |s| s.doc.as_ref().unwrap().jobs.is_empty());
    h.run_steps(4);
    let read = |h: &H| {
        let d = doc(h);
        let l = &d.editor.project().layers()[d.selected_index()];
        ["position.x", "position.y", "width", "height", "rotation"].map(|k| {
            l.values
                .get(k)
                .and_then(|v| v.number().ok())
                .unwrap_or_default()
        })
    };
    let screen = |h: &H, x: f64, y: f64| {
        let d = doc(h);
        let zoom = d.follow_image.width() / d.editor.project().size().0 as f32;
        d.follow_image.min + vec2(x as f32, y as f32) * zoom
    };
    let [x, y, w, height, _] = read(&h);
    // 右下を外へ引くと、左上は留まる。
    let a = screen(&h, x + w, y + height);
    let b = screen(&h, x + w * 1.5, y + height * 1.5);
    super::motion::drag(&mut h, a, b);
    let [x2, y2, w2, h2, _] = read(&h);
    assert!((x2 - x).abs() < 0.5 && (y2 - y).abs() < 0.5);
    assert!((w2 / w - 1.5).abs() < 0.05, "{w} {w2}");
    assert!((w2 / h2 - w / height).abs() < 0.001);
    // 上の丸を右へ回す。
    let top = screen(&h, x2 + w2 / 2., y2) - vec2(0., 24.);
    let side = screen(&h, x2 + w2 + 40., y2 + h2 / 2.);
    super::motion::drag(&mut h, top, side);
    assert!((read(&h)[4] - 90.).abs() < 3., "{:?}", read(&h));
    let d = h.state_mut().doc.as_mut().unwrap();
    d.editor.undo();
    h.run_steps(3);
    click(&mut h, "画面いっぱいに広げる");
    let (cw, ch) = doc(&h).editor.project().size();
    let (cw, ch) = (f64::from(cw), f64::from(ch));
    let [x, y, w, height, turn] = read(&h);
    assert!(x <= 0.01 && y <= 0.01 && x + w >= cw - 0.01 && y + height >= ch - 0.01);
    assert!((w - cw).abs() < 0.01 || (height - ch).abs() < 0.01);
    assert!((w / height - 1.5).abs() < 0.001);
    assert_eq!(turn, 0.);
}

#[test]
fn a_hundred_independent_photos_leave_room_for_edits_between_completions() {
    let path = root();
    let file = path.join("海.png");
    image::RgbaImage::from_pixel(2, 2, image::Rgba([20, 90, 180, 255]))
        .save(&file)
        .unwrap();
    let mut h = studio(&path);
    let d = h.state_mut().doc.as_mut().unwrap();
    for _ in 0..100 {
        assert!(REG.route(
            d,
            &incoming::Target::Screen("canvas"),
            incoming::Input::File(file.clone()),
            Pos2::ZERO,
        ));
    }
    let ctx = Context::default();
    let started = Instant::now();
    let mut edited = false;
    while !d.jobs.is_empty() {
        assert!(started.elapsed() < Duration::from_secs(20));
        d.poll_jobs(&ctx);
        if !edited && d.editor.project().items(Kind::Asset).next().is_some() {
            assert!(!d.jobs.is_empty());
            d.add_layer();
            edited = true;
        }
        std::thread::yield_now();
    }
    let p = d.editor.project();
    assert!(edited);
    assert_eq!(p.items(Kind::Asset).count(), 100, "{}", d.error);
    assert_eq!(
        p.layers()
            .iter()
            .filter(|l| l.values.contains_key("image"))
            .count(),
        100
    );
}

#[test]
fn adopted_picture_keeps_its_pixels_after_reopen_and_png_export() {
    use theo_core::{Content, Grant, Item, Layer, Origin};
    let path = root();
    let mut h = studio(&path);
    let file = path.join("空.png");
    let pixels = image::RgbaImage::from_pixel(64, 48, image::Rgba([40, 90, 180, 255]));
    pixels.save(&file).unwrap();
    let d = h.state_mut().doc.as_mut().unwrap();
    let p = d.editor.project();
    let asset = p.next_id(Kind::Asset);
    let item = Item::new(asset, None)
        .with("type", Value::Choice("image".into()))
        .with("name", Value::Text("空.png".into()));
    let imported = storage::import_asset(&d.path, &file, item)
        .unwrap()
        .finish()
        .unwrap();
    let stage = p.selected_stage();
    let mut layer = Layer::screen(p.next_id(Kind::Layer).1, stage, "空".into(), Content::Image);
    layer.values.insert("image".into(), Value::Ref(Some(asset)));
    layer.values.insert("width".into(), Value::Number(64.));
    layer.values.insert("height".into(), Value::Number(48.));
    let id = p.next_id(Kind::Variant);
    let batch = p.batch(
        Origin::Screen,
        vec![imported, Op::Layer(Box::new(layer), 1)],
    );
    d.editor
        .propose(Item::new(id, Some(stage)), batch, &Grant::manual())
        .unwrap();
    let variant = d.editor.project().variant(id).unwrap();
    let mut selected = [2].into();
    let needed = variant.required(&selected).unwrap();
    assert_eq!(needed.iter().copied().collect::<Vec<_>>(), vec![1]);
    selected.extend(needed);
    let renderer = render::Renderer::new().unwrap();
    let expected = renderer.frame(&variant.overlay().unwrap(), 0.).unwrap();
    assert_eq!(expected, pixels.into_raw());
    d.adopt(&[(id, selected)].into()).unwrap();
    d.changed();
    fs::remove_file(file).unwrap();
    assert_eq!(renderer.frame(d.editor.project(), 0.).unwrap(), expected);
    let dir = d.path.clone();
    drawing::save_for_reopen(&mut h);
    let reopened = storage::open(&dir).unwrap();
    assert_eq!(renderer.frame(&reopened, 0.).unwrap(), expected);
    click(&mut h, "書き出す");
    click(&mut h, "書き出す");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().export.label() == "書き出し完了"
    });
    let png = image::open(exported_still(&dir)).unwrap();
    assert_eq!(png.into_rgba8().into_raw(), expected);
}

#[test]
fn sequence_starts_at_the_drop_time_next_to_the_original_layer() {
    let path = root();
    let mut h = studio(&path);
    let paths = ["波1.png", "波2.png"].map(|name| {
        let file = path.join(name);
        image::RgbaImage::from_pixel(2, 2, image::Rgba([40, 90, 180, 255]))
            .save(&file)
            .unwrap();
        file
    });
    let d = h.state_mut().doc.as_mut().unwrap();
    assert!(d.drop_sequence(paths.into()));
    d.add_layer();
    let other = d.editor.project().layers()[1].uid();
    d.editor.workspace().time = 0.5;
    wait(&mut h, |s| s.doc.as_ref().unwrap().jobs.is_empty());
    let p = doc(&h).editor.project();
    assert_eq!(p.layers().last().unwrap().uid(), other);
    let reel = p
        .layers()
        .iter()
        .find(|l| l.values.contains_key("frames"))
        .unwrap();
    assert_eq!(reel.values["start"], Value::Time(0.0.into()));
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
    let assets: Vec<_> = p.items(Kind::Asset).map(|i| i.id).collect();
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
    assert!(
        assets
            .iter()
            .all(|&id| d.editor.project().asset_file(id).is_err())
    );
    d.editor.redo();
    assert!(
        assets
            .iter()
            .all(|&id| d.editor.project().asset_file(id).is_ok())
    );
    d.changed();
    click(&mut h, "タイムライン");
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
    h.hover_at(edge + (end - edge) * 0.5);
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
    check_motion_variant(&mut h, 4. / fps);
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
fn named_marks_return_to_the_frame_without_changing_export() {
    let path = root();
    let mut h = studio(&path);
    let file = path.join("空.png");
    let mut pixels = image::RgbaImage::from_pixel(64, 48, image::Rgba([40, 90, 180, 255]));
    for y in 16..32 {
        for x in 16..48 {
            pixels.put_pixel(x, y, image::Rgba([240, 120, 30, 255]));
        }
    }
    pixels.save(&file).unwrap();
    drop_files(&mut h, vec![file]);
    if !doc(&h).state.motion.open {
        click(&mut h, "タイムライン");
    }
    click(&mut h, "印を付ける");
    key(&mut h, Key::Enter);
    key(&mut h, Key::ArrowRight);
    let time = doc(&h).editor.project().workspace.time;
    assert!(time > 0.);
    click(&mut h, "印を付ける");
    h.event(Event::Text("開く".into()));
    h.step();
    key(&mut h, Key::Enter);
    click(&mut h, "前の印");
    assert_eq!(doc(&h).editor.project().workspace.time, 0.);
    click(&mut h, "次の印");
    assert_eq!(doc(&h).editor.project().workspace.time, time);
    drawing::save_for_reopen(&mut h);
    let dir = doc(&h).path.clone();
    let saved = storage::open(&dir).unwrap();
    let Value::Text(raw) = saved
        .read_value(&saved.selected_stage().at("markers"))
        .unwrap()
    else {
        panic!()
    };
    let marks: Vec<(f64, String)> = serde_json::from_str(&raw).unwrap();
    assert_eq!(marks, vec![(0., String::new()), (time, "開く".into())]);
    assert_eq!(
        render::Renderer::new()
            .unwrap()
            .frame(&saved, time)
            .unwrap(),
        pixels.as_raw().as_slice()
    );
    click(&mut h, "書き出す");
    click(&mut h, "書き出す");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().export.label() == "書き出し完了"
    });
    assert_eq!(
        image::open(exported_still(&dir)).unwrap().into_rgba8(),
        pixels
    );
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
    let d = doc(&h);
    let original = d.editor.project().layers()[d.selected_index()].values["image"].clone();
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
    let id = l.uid();
    assert_eq!(l.values["image"], original);
    let d = h.state_mut().doc.as_mut().unwrap();
    d.apply_ops(vec![
        Op::Set(id.at("width"), Value::Number(64.)),
        Op::Set(id.at("height"), Value::Number(48.)),
        Op::Set(id.at("position.x"), Value::Number(0.)),
        Op::Set(id.at("position.y"), Value::Number(0.)),
    ]);
    crate::ui::motion::seek(d, 2. / f);
    drawing::save_for_reopen(&mut h);
    let dir = path.join("動く絵");
    let saved = storage::open(&dir).unwrap();
    let source = saved
        .asset_file(original.id().unwrap())
        .unwrap()
        .open_verified()
        .unwrap();
    let decoded = image::ImageReader::new(std::io::BufReader::new(source))
        .with_guessed_format()
        .unwrap()
        .decode()
        .unwrap()
        .into_rgba8();
    assert_eq!(decoded, img);
    let renderer = render::Renderer::new().unwrap();
    let expected = renderer.frame(&saved, 2. / f).unwrap();
    assert_eq!(expected[(24 * 64 + 32) * 4], 140);
    // 拡大した縁にも、透明な所の黒や隣のコマの色が混じらない。
    assert!(
        expected
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[3] == 0 || p[0].abs_diff(140) <= 1)
    );
    click(&mut h, "書き出す");
    click(&mut h, "一枚");
    click(&mut h, "書き出す");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().export.label() == "書き出し完了"
    });
    assert_eq!(
        image::open(exported_still(&dir))
            .unwrap()
            .into_rgba8()
            .into_raw(),
        expected
    );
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

/// 一枚ずつ描いた鳥は、一つの物として動き、並べ替え、取り消し、開き直しの後も一枚も欠けない。
#[test]
fn pictures_drawn_one_by_one_move_and_reorder_as_one_and_survive_reopening() {
    let path = root();
    let mut h = studio(&path);
    let stroke = |h: &mut H, y: f32| {
        let r = doc(h).follow_image;
        let at = |x: f32, y: f32| r.min + vec2(r.width() * x, r.height() * y);
        p0::drag(h, at(0.2, y), at(0.6, y));
    };
    // 今の時刻に見えている行を、上から数えた割合で返す。
    let rows = |p: &Project, frame: u64| -> Vec<u32> {
        p.screen_layers(frame as f64 / 30.)
            .unwrap()
            .iter()
            .filter_map(|(l, _)| (0..48).find(|&y| l.pixel(24, y)[3] > 0))
            .collect()
    };
    stroke(&mut h, 0.2);
    click(&mut h, "タイムライン");
    click(&mut h, "次の絵を描く");
    stroke(&mut h, 0.5);
    click(&mut h, "次の絵を描く");
    stroke(&mut h, 0.8);
    let p = doc(&h).editor.project();
    let [a, b, c] = [0, 3, 6].map(|n| rows(p, n));
    assert!(
        a.len() == 1 && b.len() == 1 && c.len() == 1,
        "{a:?} {b:?} {c:?}"
    );
    assert!(a < b && b < c);
    // 一回りすると初めの絵に戻る。
    assert_eq!(rows(p, 9), a);
    assert_eq!(p.layers().len(), 4);

    // 途中へ戻って足すと、後ろの絵が順に送られる。
    let d = h.state_mut().doc.as_mut().unwrap();
    crate::ui::motion::seek(d, 0.);
    h.run_steps(3);
    click(&mut h, "写して次の絵へ");
    let p = doc(&h).editor.project();
    assert_eq!(
        [0, 3, 6, 9].map(|n| rows(p, n)),
        [&a, &a, &b, &c].map(Clone::clone)
    );
    click(&mut h, "この絵を消す");
    let p = doc(&h).editor.project();
    assert_eq!(
        [0, 3, 6, 9].map(|n| rows(p, n)),
        [&a, &b, &c, &a].map(Clone::clone)
    );
    // 消した絵も、取り消せば戻る。
    h.state_mut().doc.as_mut().unwrap().editor.undo();
    h.run_steps(3);
    assert_eq!(rows(doc(&h).editor.project(), 9), c);
    h.state_mut().doc.as_mut().unwrap().editor.undo();
    h.run_steps(3);

    // 選択の道具で引くと、全部の絵が同じだけ動く。
    let d = h.state_mut().doc.as_mut().unwrap();
    d.draw_tool("選択");
    let r = d.follow_image;
    let at = |x: f32, y: f32| r.min + vec2(r.width() * x, r.height() * y);
    let y = (rows(d.editor.project(), 0)[0] as f32 + 0.5) / 48.;
    p0::drag(&mut h, at(0.4, y), at(0.65, y));
    let d = h.state_mut().doc.as_mut().unwrap();
    let p = d.editor.project();
    let mut cache = Default::default();
    let f = theo_core::evaluate(p, p.selected_stage(), 0.1.into(), &mut cache).unwrap();
    let xs: Vec<_> = p
        .layers()
        .iter()
        .map(|l| f.values[&l.uid().at("position.x")].value.number().unwrap())
        .collect();
    assert!(xs[0] > 8. && xs.iter().all(|x| *x == xs[0]), "{xs:?}");

    // 新しいレイヤーは鳥の上に入り、鳥を引き上げると全部の絵がその上に来る。
    d.new_paint_layer(false);
    h.run_steps(3);
    let d = h.state_mut().doc.as_mut().unwrap();
    let p = d.editor.project();
    let new = p.workspace.selected;
    assert_eq!(p.layers().last().unwrap().id, new);
    let reel = p.layers().iter().find(|l| l.is_reel()).unwrap().uid();
    d.select([reel]);
    d.edit(Edit::Move(4));
    let p = d.editor.project();
    assert_eq!(p.layers()[0].id, new);
    assert_eq!(p.layers()[4].uid(), reel);
    assert_eq!(
        [0, 3, 6].map(|n| rows(p, n)),
        [&a, &b, &c].map(Clone::clone)
    );
    h.run_steps(3);
    // 一覧では一行にまとまる。
    assert!(h.query_by_label("『2枚目』を隠す").is_none());

    // 複製して元を消しても、写しに絵が残る。
    let d = h.state_mut().doc.as_mut().unwrap();
    d.duplicate_drawing(false);
    assert!(d.error.is_empty(), "{}", d.error);
    d.select([reel]);
    d.edit(Edit::Delete);
    h.run_steps(3);
    let p = doc(&h).editor.project();
    assert_eq!(p.layers().len(), 5);
    assert_eq!(
        [0, 3, 6].map(|n| rows(p, n)),
        [&a, &b, &c].map(Clone::clone)
    );

    let d = h.state_mut().doc.as_mut().unwrap();
    d.write(Mode::Save);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    assert!(doc(&h).error.is_empty(), "{}", doc(&h).error);
    let saved = storage::open(&path.join("動く絵")).unwrap();
    assert_eq!(
        [0, 3, 6, 9].map(|n| rows(&saved, n)),
        [&a, &b, &c, &a].map(Clone::clone)
    );
}

#[test]
fn canvases_join_reorder_trim_and_reopen_as_one_film() {
    let path = root();
    let mut h = studio(&path);
    let stroke = |h: &mut H, y: f32| {
        let r = doc(h).follow_image;
        let at = |x: f32, y: f32| r.min + vec2(r.width() * x, r.height() * y);
        p0::drag(h, at(0.2, y), at(0.6, y));
    };
    let renderer = render::Renderer::new().unwrap();
    stroke(&mut h, 0.2);
    let first = renderer.frame(doc(&h).editor.project(), 0.).unwrap();
    assert!(h.query_by_label("順につなぐ").is_none());
    click(&mut h, "キャンバスを追加");
    h.run_steps(4);
    stroke(&mut h, 0.7);
    // 二つ目の絵は、1秒かけて消える。中の時刻が自分の頭から進むことを見る。
    let d = h.state_mut().doc.as_mut().unwrap();
    let id = theo_core::Id(Kind::Layer, d.editor.project().workspace.selected);
    for (time, value) in [(0., 255.), (1., 0.)] {
        let n = d.editor.project().motion_keys().len() as u64 + 1;
        let key = theo_core::Key::new(n, id.at("opacity"), f64::into(time), Value::Number(value));
        d.apply_ops(vec![Op::PutKey(key)]);
    }
    let second = [0., 0.5].map(|t| renderer.frame(d.editor.project(), t).unwrap());
    assert!(second[0] != second[1] && first != second[0]);

    click(&mut h, "順につなぐ");
    h.run_steps(4);
    let film = |h: &H, t: f64| renderer.frame(doc(h).editor.project(), t).unwrap();
    assert!(film(&h, 5.9) == first);
    assert!(film(&h, 6.) == second[0]);
    assert!(film(&h, 6.5) == second[1]);

    // 二つ目を前へ引くと、順番が入れ替わる。
    let bar = |h: &H, name: &str| h.get_by_label(name).rect();
    let (a, b) = (bar(&h, "キャンバス 1へ移る"), bar(&h, "キャンバス 2へ移る"));
    p0::drag(&mut h, b.center(), a.left_center() + vec2(8., 0.));
    h.run_steps(3);
    assert!(film(&h, 0.) == second[0] && film(&h, 6.) == first);
    // 右端を引くと短くなり、後ろも作品の長さも付いてくる。
    let b = bar(&h, "キャンバス 2へ移る");
    let edge = b.right_center() - vec2(2., 0.);
    p0::drag(&mut h, edge, edge - vec2(b.width() / 2., 0.));
    h.run_steps(3);
    let p = doc(&h).editor.project();
    let length = p.stage_duration(p.selected_stage());
    assert!((8.8..9.2).contains(&length), "{length}");
    assert!(film(&h, 3.2) == first);

    let d = h.state_mut().doc.as_mut().unwrap();
    d.write(Mode::Save);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    let saved = storage::open(&doc(&h).path).unwrap();
    assert!(renderer.frame(&saved, 3.2).unwrap() == first);

    // 消すと前へ詰まり、取り消すと戻る。
    click(&mut h, "キャンバス 2へ移る");
    h.state_mut().doc.as_mut().unwrap().edit(Edit::Delete);
    h.run_steps(3);
    assert!(film(&h, 0.) == first);
    h.state_mut().doc.as_mut().unwrap().editor.undo();
    assert!(film(&h, 0.) == second[0] && film(&h, 3.2) == first);
}
