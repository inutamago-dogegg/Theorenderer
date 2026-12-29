use super::*;
use theo_core::Value;

#[test]
fn deleting_the_destination_during_psd_import_leaves_other_layers_intact() {
    let mut h = ready();
    let source = root().join("夕景.psd");
    fs::write(&source, samples::evening(false)).unwrap();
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
    fs::write(&source, samples::evening(false)).unwrap();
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
    fs::write(&source, samples::evening(true)).unwrap();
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
    click(&mut h, "一枚");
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
