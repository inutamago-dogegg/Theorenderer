use super::*;

#[test]
fn old_list_is_imported_once() {
    let config = root();
    let file = config.join("recent.json");
    let date = date();
    let data = serde_json::to_vec(&serde_json::json!([
        {"name":"春","path":config.join("春"),"opened":date},
        {"name":"夏","path":config.join("夏"),"opened":"去年の夏"}
    ]))
    .unwrap();
    fs::write(&file, &data).unwrap();
    let app = || Studio::new(config.clone(), config.clone(), None);
    let first = app();
    assert_eq!(first.recent.len(), 2);
    assert!(first.recent[0].missing(&["project.json"]));
    assert_ne!(first.recent[0].last, 0);
    assert_eq!(
        local(UNIX_EPOCH + Duration::from_millis(first.recent[0].last)),
        date
    );
    assert_eq!(fs::read(&file).unwrap(), data);
    fs::write(&file, b"bad").unwrap();
    assert_eq!(app().recent[1].opened, "去年の夏");
    let new = config.join("works.json");
    fs::write(&new, b"bad").unwrap();
    let fresh = app();
    assert!(!fresh.error.is_empty());
    assert!(!fresh.list_error);
    assert_eq!(fs::read(&file).unwrap(), b"bad");
    assert!(fresh.recent.is_empty());
    assert!(app().error.is_empty());
    fs::remove_file(&new).unwrap();
    assert!(app().list_error);
    assert!(!new.exists());
    assert_eq!(fs::read(file).unwrap(), b"bad");
}

#[test]
fn missing_menu() {
    let base = root();
    let mut h = harness(&base);
    let path = base.join("移動先");
    let p = Project::new("春".into(), 8, 8).unwrap();
    storage::Writer::new(path.clone())
        .submit(&p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    h.state_mut().register(base.join("旧"), "春".into(), None);
    h.state_mut().register(base.join("別"), "夏".into(), None);
    h.run_steps(4);
    click(&mut h, "夏のメニュー");
    assert!(h.query_by_label("同じ場所に作品を複製").is_none());
    click(&mut h, "一覧から外す");
    assert_eq!(h.state().recent.len(), 1);
    h.state_mut().picker.answers.push_back(Some(path.clone()));
    click(&mut h, "春のメニュー");
    click(&mut h, "場所を選び直す");
    wait(&mut h, |s| s.doc.is_some());
    assert_eq!(h.state().recent.len(), 1);
    assert_eq!(h.state().recent[0].path, path);
}

#[test]
fn gallery_before_and_after() {
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/works");
    fs::create_dir_all(&out).unwrap();
    for (label, size) in [("normal", vec2(1280., 800.)), ("narrow", vec2(960., 640.))] {
        let base = root();
        let state = p0::screen_state();
        let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
        let mut app = Studio::new(base.join("config"), base.clone(), Some(state));
        for name in ["秋", "夏", "春"] {
            let path = base.join(name);
            let mut e = Editor::new(Project::new(name.into(), 160, 90).unwrap());
            e.begin([20., 20.]).unwrap();
            e.line([140., 60.]).unwrap();
            e.finish(false);
            storage::Writer::new(path.clone())
                .submit(e.project(), Mode::Create)
                .recv()
                .unwrap()
                .unwrap();
            app.register(path, name.into(), None);
        }
        let mut h = Harness::builder()
            .renderer(gpu)
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(size)
            .build_ui_state(studio_ui, app);
        wait(&mut h, |s| s.recent.iter().all(|r| r.preview.is_some()));
        drain(&h);
        h.render()
            .unwrap()
            .save(out.join(format!("{label}.png")))
            .unwrap();
        let bounds = Rect::from_min_size(Pos2::ZERO, size);
        for name in ["春", "夏", "秋"] {
            assert!(bounds.contains_rect(h.get_by_label(&format!("{name}のメニュー")).rect()));
        }
        // 日付は、作品名と同じ左端にそろえる。
        let date = h.state().recent[0].opened.clone();
        let left = |r: Rect| (r.left() - h.get_by_label("『春』を開く").rect().left()).abs();
        assert!(h.get_all_by_label(&date).any(|n| left(n.rect()) < 24.));
        // キーで開いた時も、開くだけで止まる。
        h.get_by_label("春のメニュー").focus();
        key(&mut h, Key::Enter);
        assert!(h.query_by_label("同じ場所に作品を複製").is_some());
        assert!(h.state().title.editing.is_none());
        key(&mut h, Key::Escape);
        for right in [false, true] {
            if right {
                h.get_by_label("『春』を開く").click_secondary();
                h.run_steps(4)
            } else {
                click(&mut h, "春のメニュー")
            }
            for item in [
                "名前を変える",
                "同じ場所に作品を複製",
                "作品の場所を表示",
                "ごみ箱に移動",
            ] {
                let row = h.get_by_label(item).rect();
                assert!(bounds.contains_rect(row) && row.width() > 160.);
            }
            if !right {
                drain(&h);
                h.render()
                    .unwrap()
                    .save(out.join(format!("{label}-menu.png")))
                    .unwrap();
            }
            key(&mut h, Key::ArrowDown);
            if right {
                key(&mut h, Key::Enter)
            } else {
                key(&mut h, Key::ArrowUp);
                key(&mut h, Key::Escape);
                assert!(h.query_by_label("同じ場所に作品を複製").is_none());
                assert!(h.ctx.memory(|m| m.focused().is_some()));
            }
        }
        wait(&mut h, |s| {
            s.recent.len() == 4 && s.recent[0].preview.is_some()
        });
        assert!(h.state().doc.is_none());
        assert_eq!(h.state().recent[0].name, "春 のコピー");
        assert!(bounds.contains_rect(h.get_by_label("春 のコピーのメニュー").rect()));
        drain(&h);
        h.render()
            .unwrap()
            .save(out.join(format!("{label}-copied.png")))
            .unwrap();
        gallery::tests::show_moved(h.state_mut(), 0);
        h.run_steps(4);
        drain(&h);
        h.render()
            .unwrap()
            .save(out.join(format!("{label}-moved.png")))
            .unwrap();
        let bar = h.get_by_label("ごみ箱　「春 のコピー」");
        assert!((bar.rect().left() - h.get_by_label("最近開いた作品").rect().left()).abs() < 2.);
        click(&mut h, "元に戻す");
        assert_eq!(h.state().recent[0].name, "春 のコピー");
        assert!(h.query_by_label("元に戻す").is_none());
    }
}

/// 右クリックは押した所にメニューが出て、窓の隅でもはみ出さない。
#[test]
fn right_click_menu_stays_inside() {
    let base = root();
    let mut h = harness(&base);
    for n in (0..9).rev() {
        let path = base.join(n.to_string());
        let p = Project::new(n.to_string(), 8, 8).unwrap();
        storage::Writer::new(path.clone())
            .submit(&p, Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        h.state_mut().register(path, n.to_string(), None);
    }
    h.run_steps(4);
    let window = h.ctx.content_rect();
    let first = h.get_by_label("『0』を開く").rect();
    // 窓の右下に見えている一番端の絵。
    let labels: Vec<_> = (0..9).map(|n| format!("『{n}』を開く")).collect();
    let last = labels
        .iter()
        .filter_map(|n| h.query_by_label(n))
        .map(|c| c.rect().intersect(window))
        .filter(|r| r.is_positive())
        .max_by(|a, b| (a.top() + a.right()).total_cmp(&(b.top() + b.right())))
        .unwrap();
    for (at, moved) in [
        (first.center(), false),
        (last.right_bottom() - vec2(3., 3.), true),
    ] {
        h.hover_at(at);
        h.run_steps(2);
        for pressed in [true, false] {
            h.event(Event::PointerButton {
                pos: at,
                button: PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        h.run_steps(4);
        let top = h.get_by_label("名前を変える").rect();
        let bottom = h.get_by_label("ごみ箱に移動").rect();
        assert!(window.contains_rect(top) && window.contains_rect(bottom));
        assert_eq!(!moved, top.left_top().distance(at) < 24.);
        key(&mut h, Key::Escape);
        assert!(h.query_by_label("同じ場所に作品を複製").is_none());
    }
}

/// 続けて片付けても、失敗の知らせが出ても、一覧は動かず、ほかの物も隠れない。
#[test]
fn notices_leave_cards_in_place() {
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/works");
    fs::create_dir_all(&out).unwrap();
    let base = root();
    let state = p0::screen_state();
    let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
    let mut app = Studio::new(base.join("config"), base.clone(), Some(state));
    let long = "とても長い名前を付けた、海辺の町の夕方を描いた作品".repeat(3);
    for name in ["冬", "秋", "夏", "春", &long] {
        let path = base.join(name.chars().take(8).collect::<String>());
        let p = Project::new(name.into(), 160, 90).unwrap();
        storage::Writer::new(path.clone())
            .submit(&p, Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        app.register(path, name.into(), None);
    }
    let size = vec2(960., 600.);
    let mut h = Harness::builder()
        .renderer(gpu)
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .with_size(size)
        .build_ui_state(studio_ui, app);
    wait(&mut h, |s| s.recent[0].preview.is_some());
    // 一番左上の絵の位置。
    let first = |h: &H| {
        let name = h.state().recent[0].name.clone();
        h.get_by_label(&format!("『{name}』を開く")).rect()
    };
    let place = first(&h);
    let check = |h: &mut H, text: &str| {
        h.run_steps(4);
        assert_eq!(first(h), place);
        let undo = h.get_by_label("元に戻す").rect();
        let notice = h.get_by_label_contains(text).rect();
        for r in [undo, notice] {
            assert!(Rect::from_min_size(Pos2::ZERO, size).contains_rect(r));
            assert!(r.bottom() <= place.top() + 0.5);
            for other in ["作品名で検索", "作品フォルダを開く", "最近開いた作品"]
            {
                assert!(!r.intersects(h.get_by_label(other).rect().shrink(1.)));
            }
        }
        assert!(notice.right() <= undo.left());
    };
    gallery::tests::show_moved(h.state_mut(), 0);
    check(&mut h, "ごみ箱　「");
    drain(&h);
    h.render()
        .unwrap()
        .save(out.join("long-moved.png"))
        .unwrap();
    gallery::tests::show_moved(h.state_mut(), 0);
    check(&mut h, "ごみ箱　「春」");
    h.state_mut().error = "失敗の知らせ。".repeat(30);
    check(&mut h, "失敗の知らせ");
    drain(&h);
    h.render().unwrap().save(out.join("error.png")).unwrap();
    h.state_mut().error.clear();
    h.run_steps(4);
    assert_eq!(first(&h), place);
}
