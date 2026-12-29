use super::*;
#[test]
fn current_picture_and_transparent_sequence() {
    let path = root();
    let shots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/export/screens");
    fs::create_dir_all(&shots).unwrap();
    let capture = |h: &mut H, name: &str| {
        h.hover_at(pos2(4., 4.));
        h.step();
        drain(h);
        h.render().unwrap().save(shots.join(name)).unwrap();
    };
    let dir = path.join("手描き");
    let mut p = Project::new("手描き".into(), 320, 200).unwrap();
    p.white = true;
    storage::Writer::new(dir.clone())
        .submit(&p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let state =
        egui_kittest::wgpu::create_render_state(setup(), egui_wgpu::RendererOptions::PREDICTABLE);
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
    h.run_steps(6);

    stroke(&mut h);
    let picture = doc(&h).editor.project().clone();
    click(&mut h, "書き出す");
    assert!(h.query_by_label("時刻").is_none());
    assert!(h.query_by_label("コマ数").is_none());
    assert!(!doc(&h).export.picture_ready());
    let other = if picture.white { "透明" } else { "白" };
    click(&mut h, other);
    wait(&mut h, |s| s.doc.as_ref().unwrap().export.picture_ready());
    click(&mut h, if picture.white { "白" } else { "透明" });
    assert!(!doc(&h).export.picture_ready());
    capture(&mut h, "書き出し画面.png");
    click(&mut h, "書き出す");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().export.label() == "書き出し完了"
    });
    let png = dir
        .join("書き出し/作品-001")
        .join(format!("{}.png", picture.name));
    let rgba = image::open(png).unwrap().into_rgba8().into_raw();
    let expected = render::Renderer::new()
        .unwrap()
        .frame_at(
            &picture,
            picture.selected_stage(),
            picture.workspace.time.into(),
        )
        .unwrap();
    assert!(rgba == expected);
    capture(&mut h, "完了.png");
    click(&mut h, "動画");
    capture(&mut h, "動画.png");
    click(&mut h, "連番");
    click(&mut h, "透明");
    h.get_by_label("180 枚");
    capture(&mut h, "透過連番.png");
    let at = h.get_by_label("書き出しの終わり").rect().center();
    motion::drag(&mut h, at, at - vec2(100., 0.));
    let warning = "作品は6秒まであります";
    h.get_by_label(warning);
    capture(&mut h, "範囲.png");
    h.set_size(vec2(860., 600.));
    capture(&mut h, "範囲-狭い幅.png");
    scroll_click(&mut h, "作品の終わりに合わせる");
    h.get_by_label("180 枚");
    assert!(h.query_by_label(warning).is_none());
    ctrl(&mut h, Key::Z);
    h.get_by_label(warning);
    ctrl(&mut h, Key::Z);
    let project = doc(&h).editor.project();
    assert!(
        project
            .read_value(&project.selected_stage().at("exportRange"))
            .is_err()
    );
    h.get_by_label("180 枚");
    ctrl(&mut h, Key::Y);
    h.get_by_label(warning);
    h.set_size(vec2(1280., 800.));
    h.run_steps(5);
    scroll_click(&mut h, "作品の終わりに合わせる");
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .export
        .pose_for_capture(false);
    capture(&mut h, "進行中.png");
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .export
        .pose_for_capture(true);
    capture(&mut h, "中断.png");
    h.get_by_label("続きから書き出す");

    let coast = path.join("夕暮れの岬");
    storage::Writer::new(coast.clone())
        .submit(&compare::landscape(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    h.state_mut().open(coast.clone());
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .is_some_and(|d| d.path == coast && !d.waiting() && d.jobs.is_empty())
    });
    ctrl(&mut h, Key::K);
    scroll_click(&mut h, "未使用の素材を「退避した素材」に移す");
    scroll_click(&mut h, "使っていない素材を見る");
    capture(&mut h, "素材の片付け.png");
    click(&mut h, "書き出す");
    scroll_click(&mut h, "動画");
    h.set_size(vec2(820., 600.));
    capture(&mut h, "動画-820.png");
}

#[test]
fn painted_window_from_blank_to_png() {
    let path = root();
    let shots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/effects");
    fs::create_dir_all(&shots).unwrap();
    for size in [vec2(1280., 800.), vec2(860., 600.)] {
        let state = egui_kittest::wgpu::create_render_state(
            setup(),
            egui_wgpu::RendererOptions::PREDICTABLE,
        );
        let wide = size.x == 1280.;
        let dir = path.join(if wide { "窓" } else { "小窓" });
        let mut p = Project::new("窓".into(), 320, 200).unwrap();
        p.white = true;
        storage::Writer::new(dir.clone())
            .submit(&p, Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
        let mut h = Harness::builder()
            .renderer(gpu)
            .with_size(size)
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .build_ui_state(
                studio_ui,
                Studio::new(
                    path.join("config"),
                    path.join("projects"),
                    Some(state.clone()),
                ),
            );
        h.state_mut().open(dir.clone());
        wait(&mut h, |s| {
            s.doc.as_ref().is_some_and(|d| d.rect.width() > 0.)
        });
        if wide {
            stroke(&mut h);
            click(&mut h, "追加するレイヤーを選ぶ");
            click(&mut h, "レイヤーを追加");
            stroke(&mut h);
        }
        let bounds = Rect::from_min_size(Pos2::ZERO, size);
        reveal(&mut h, "効果", bounds);
        click(&mut h, "効果");
        // 欄が低い窓では、効果が種類ごとの一覧に畳まれている。
        if h.query_by_label("後ろをぼかす").is_none() {
            reveal(&mut h, "後ろに掛ける", bounds);
            click(&mut h, "後ろに掛ける");
        }
        reveal(&mut h, "後ろをぼかす", bounds);
        h.get_by_label("後ろをぼかす").click();
        h.step();
        h.hover_at(pos2(4., 4.));
        wait(&mut h, |s| {
            let d = s.doc.as_ref().unwrap();
            let p = d.editor.project();
            !d.previewing()
                && !render::effects::stack(p, p.layers().last().unwrap().uid()).is_empty()
        });
        reveal(&mut h, "強さ", bounds);
        drain(&h);
        h.render()
            .unwrap()
            .save(shots.join(if wide { "wide.png" } else { "narrow.png" }))
            .unwrap();
        if !wide {
            continue;
        }
        let picture = doc(&h).editor.project().clone();
        click(&mut h, "書き出す");
        click(&mut h, "書き出す");
        wait(&mut h, |s| {
            s.doc.as_ref().unwrap().export.label() == "書き出し完了"
        });
        let png = image::open(crate::ui::tests::exported_still(&dir))
            .unwrap()
            .into_rgba8()
            .into_raw();
        assert!(
            png == render::Renderer::new()
                .unwrap()
                .frame(&picture, 0.)
                .unwrap()
        );
    }
}

#[test]
fn draw_on_blank_stage_place_it_on_another_and_export_the_visible_picture() {
    let path = root();
    let dir = path.join("二枚の絵");
    let shots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/stages");
    fs::create_dir_all(&shots).unwrap();
    let p = Project::new("二枚の絵".into(), 160, 100).unwrap();
    storage::Writer::new(dir.clone())
        .submit(&p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let state =
        egui_kittest::wgpu::create_render_state(setup(), egui_wgpu::RendererOptions::PREDICTABLE);
    let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
    let wide = vec2(1280., 800.);
    let mut h = Harness::builder()
        .renderer(gpu)
        .with_size(wide)
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(path.join("config"), path.join("projects"), Some(state)),
        );
    h.state_mut().open(dir.clone());
    wait(&mut h, |s| {
        s.doc.as_ref().is_some_and(|d| d.rect.width() > 0.)
    });
    stroke(&mut h);
    let source = doc(&h).editor.project().clone();
    let expected = render::Renderer::new().unwrap().frame(&source, 0.).unwrap();
    assert!(expected.as_chunks::<4>().0.iter().any(|px| px[3] > 0));
    assert!(h.query_by_label("キャンバス 1").is_none());
    click(&mut h, "キャンバスの幅");
    h.event(Event::Text("1".into()));
    h.step();
    assert_eq!(doc(&h).editor.project().size(), (160, 100));
    h.event(Event::Text("92".into()));
    key(&mut h, Key::Enter);
    assert_eq!(doc(&h).editor.project().size(), (192, 100));
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().size(), source.size());
    click(&mut h, "キャンバスの高さ");
    h.event(Event::Text("50".into()));
    h.step();
    key(&mut h, Key::Escape);
    assert_eq!(doc(&h).editor.project().size(), source.size());
    click(&mut h, "キャンバスを追加");
    assert_ne!(doc(&h).editor.project().selected_stage(), theo_core::FIRST);
    click(&mut h, "キャンバスの長さ");
    h.event(Event::Text("3".into()));
    h.step();
    click(&mut h, "キャンバスの幅");
    let p = doc(&h).editor.project();
    assert_eq!(p.stage_duration(p.selected_stage()), 3.);
    key(&mut h, Key::Escape);
    let place = "キャンバス 1";
    for size in [wide, vec2(860., 600.)] {
        h.set_size(size);
        h.hover_at(pos2(4., 4.));
        h.step();
        let bounds = Rect::from_min_size(Pos2::ZERO, size);
        for label in [
            place,
            "キャンバス 2",
            "キャンバスの長さ",
            "作品を縦長にする",
        ] {
            settle(&mut h, label, bounds, |h| h.get_by_label(label).rect());
        }
        drain(&h);
        h.render()
            .unwrap()
            .save(shots.join(format!("stages-{}.png", size.x)))
            .unwrap();
    }
    h.set_size(wide);
    settle(&mut h, place, Rect::from_min_size(Pos2::ZERO, wide), |h| {
        h.get_by_label(place).rect()
    });
    h.get_by_label(place).click_secondary();
    h.run_steps(4);
    click(&mut h, "レイヤーとして置く");
    click(&mut h, "最後の絵で止める");
    let p = doc(&h).editor.project();
    assert!(
        p.layers_in(p.selected_stage())
            .any(|l| l.stage_source() == Some(theo_core::FIRST))
    );
    click(&mut h, "書き出す");
    assert!(h.query_all_by_label("キャンバス 2").next().is_some());
    click(&mut h, "書き出す");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().export.label() == "書き出し完了"
    });
    let pixels = image::open(exported_still(&dir)).unwrap().into_rgba8();
    assert_eq!(pixels.dimensions(), source.size());
    assert!(pixels.as_raw() == &expected);
}

#[test]
fn many_canvases_keep_the_current_tab_and_drawing_controls_in_reach() {
    let mut h = ready();
    h.set_size(vec2(860., 600.));
    let bounds = Rect::from_min_size(Pos2::ZERO, vec2(860., 600.));
    settle(&mut h, "キャンバスを追加", bounds, |h| {
        h.get_by_label("キャンバスを追加").rect()
    });
    for _ in 0..10 {
        click(&mut h, "キャンバスを追加");
    }
    let p = doc(&h).editor.project();
    let current = p.stage_name(p.selected_stage());
    for label in [
        current.as_str(),
        "キャンバス一覧",
        "キャンバスの長さ",
        "作品を縦長にする",
    ] {
        settle(&mut h, label, bounds, |h| h.get_by_label(label).rect());
    }
    click(&mut h, "キャンバス一覧");
    click(&mut h, "キャンバス 1");
    assert_eq!(doc(&h).editor.project().selected_stage(), theo_core::FIRST);
    assert!(bounds.contains_rect(h.get_by_label("キャンバス 1").rect()));
}
