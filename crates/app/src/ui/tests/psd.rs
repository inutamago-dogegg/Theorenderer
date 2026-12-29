use super::*;
use theo_core::Value;

// 自作の夕景。描き直しでは手前の山を残し、雲を月の下に足す。
fn evening(changed: bool) -> Vec<u8> {
    fn block(out: &mut Vec<u8>, bytes: &[u8]) {
        out.extend((bytes.len() as u32).to_be_bytes());
        out.extend(bytes);
    }
    let mut file = b"8BPS\0\x01\0\0\0\0\0\0\0\x03".to_vec();
    file.extend(100u32.to_be_bytes());
    file.extend(160u32.to_be_bytes());
    file.extend([0, 8, 0, 3]);
    file.extend([0; 8]);
    let mut info = vec![0, 3];
    let mut pixels = vec![];
    for (id, name) in [
        (1u32, "夕空"),
        if changed { (4, "雲") } else { (2, "山") },
        (3, "月"),
    ] {
        for n in [0u32, 0, 100, 160] {
            info.extend(n.to_be_bytes());
        }
        info.extend(4u16.to_be_bytes());
        for channel in [0i16, 1, 2, -1] {
            info.extend(channel.to_be_bytes());
            info.extend(16002u32.to_be_bytes());
            pixels.extend([0, 0]);
            for y in 0i32..100 {
                for x in 0i32..160 {
                    let color: [u8; 4] = match id {
                        1 => [65 + (y * 18 / 10) as u8, 66 + y as u8, 135, 255],
                        2 => [
                            32,
                            40,
                            71,
                            if y > 55 + (x - 40).abs() / 3 || y > 63 + (x - 128).abs() / 2 {
                                255
                            } else {
                                0
                            },
                        ],
                        3 => [
                            255,
                            if changed { 244 } else { 175 },
                            if changed { 189 } else { 88 },
                            if (x - 80).pow(2) + (y - 50).pow(2) < 17 * 17 {
                                255
                            } else {
                                0
                            },
                        ],
                        _ => [
                            255,
                            204,
                            181,
                            if (x - 44).pow(2) + 35 * (y - 37).pow(2) < 800 {
                                150
                            } else {
                                0
                            },
                        ],
                    };
                    pixels.push(color[channel.rem_euclid(4) as usize]);
                }
            }
        }
        info.extend(b"8BIMnorm");
        info.extend([255, 0, 0, 0]);
        let mut extra = vec![0; 12];
        extra.extend(b"8BIMlyid");
        block(&mut extra, &id.to_be_bytes());
        extra.extend(b"8BIMluni");
        let mut text = (name.encode_utf16().count() as u32).to_be_bytes().to_vec();
        for c in name.encode_utf16() {
            text.extend(c.to_be_bytes());
        }
        block(&mut extra, &text);
        block(&mut info, &extra);
    }
    info.extend(pixels);
    let mut section = vec![];
    block(&mut section, &info);
    section.extend([0; 4]);
    block(&mut file, &section);
    file
}

#[test]
fn deleting_the_destination_during_psd_import_leaves_other_layers_intact() {
    let mut h = ready();
    let source = root().join("夕景.psd");
    fs::write(&source, evening(false)).unwrap();
    let d = h.state_mut().doc.as_mut().unwrap();
    d.add_layer();
    d.import_psd(source, None);
    d.edit(theo_core::Edit::Delete);
    let before = d.editor.project().layers().to_vec();
    wait(&mut h, |s| s.doc.as_ref().unwrap().jobs.is_empty());
    let d = doc(&h);
    assert!(!d.error.is_empty());
    assert_eq!(d.editor.project().layers(), before.as_slice());
    assert_eq!(d.editor.project().items(theo_core::Kind::Asset).count(), 0);
}

#[test]
fn drop_move_reload_and_export_psd() {
    let path = root();
    let dir = path.join("夕景");
    let source = path.join("夕景.psd");
    fs::write(&source, evening(false)).unwrap();
    storage::Writer::new(dir.clone())
        .submit(
            &Project::new("夕景".into(), 320, 200).unwrap(),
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
    h.state_mut().open(dir.clone());
    wait(&mut h, |s| {
        s.doc.as_ref().is_some_and(|d| d.rect.is_positive())
    });
    let center = doc(&h).rect.center();
    h.hover_at(center);
    h.step();
    h.input_mut()
        .dropped_files
        .push(Arc::new(incoming::Pasted(source.clone())));
    h.step();
    let done = |s: &Studio| s.doc.as_ref().unwrap().jobs.is_empty();
    wait(&mut h, done);
    let p = doc(&h).editor.project();
    assert_eq!(p.size(), (160, 100), "{}", doc(&h).error);
    let moon = p.layers().iter().find(|l| l.name == "月").unwrap().uid();
    let old = p.layer(moon).unwrap().values["image"].clone();
    let assets: Vec<_> = p.items(theo_core::Kind::Asset).map(|i| i.id).collect();
    assert!(!assets.is_empty());
    let d = h.state_mut().doc.as_mut().unwrap();
    d.editor.undo();
    assert_eq!(d.editor.project().size(), (320, 200));
    assert!(
        assets
            .iter()
            .all(|&id| d.editor.project().asset_file(id).is_err())
    );
    d.editor.redo();
    assert_eq!(d.editor.project().layer(moon).unwrap().values["image"], old);
    assert!(
        assets
            .iter()
            .all(|&id| d.editor.project().asset_file(id).is_ok())
    );
    d.changed();
    drawing::drag(&mut h, Vec2::ZERO, vec2(40., -24.));
    let moved = doc(&h).editor.project().layer(moon).unwrap().values["position.x"].clone();
    assert_ne!(moved, Value::Number(0.));
    aligned_numbers(&h, &["幅", "高さ", "回転（度）", "鮮やかさ"]);
    let d = h.state_mut().doc.as_mut().unwrap();
    d.edit(theo_core::Edit::Key(0., 0.8));
    let keys = d.editor.project().keys(&moon.at("opacity")).to_vec();
    assert_eq!(keys.len(), 1);
    fs::write(&source, evening(true)).unwrap();
    h.get_by_label("月").click_secondary();
    let start = std::time::Instant::now();
    while h.query_by_label("読み直す").is_none() {
        assert!(start.elapsed() < Duration::from_secs(5));
        h.step();
    }
    click(&mut h, "読み直す");
    wait(&mut h, done);
    let p = doc(&h).editor.project();
    let layer = p.layer(moon).unwrap();
    assert_eq!(layer.values["position.x"], moved);
    assert_eq!(p.keys(&moon.at("opacity")), keys.as_slice());
    assert_ne!(layer.values["image"], old);
    assert_eq!(
        p.layers()
            .iter()
            .map(|l| l.name.as_str())
            .collect::<Vec<_>>(),
        ["夕空", "山", "雲", "月"]
    );
    assert!(p.layers()[1].extra.contains_key("psdMissing"));
    let expected = render::Renderer::new().unwrap().frame(p, 0.).unwrap();
    let shots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/psd");
    fs::create_dir_all(&shots).unwrap();
    for (size, name) in [(vec2(860., 600.), "narrow"), (vec2(1280., 800.), "wide")] {
        h.set_size(size);
        h.hover_at(pos2(4., 4.));
        h.step();
        wait(&mut h, |s| {
            s.doc
                .as_ref()
                .is_some_and(|d| !d.waiting() && !d.needs_write)
        });
        assert!(h.get_by_label("月").rect().is_positive());
        drain(&h);
        h.render()
            .unwrap()
            .save(shots.join(format!("{name}.png")))
            .unwrap();
    }
    click(&mut h, "書き出す");
    click(&mut h, "書き出す");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().export.label() == "書き出し完了"
    });
    let actual = image::open(
        dir.join("書き出し/作品-001")
            .join(format!("{}.png", doc(&h).editor.project().name)),
    )
    .unwrap()
    .into_rgba8();
    assert_eq!(actual.dimensions(), (160, 100));
    assert!(actual.as_raw() == &expected);
}
