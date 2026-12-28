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
    assert!(fresh.error.contains("一覧が壊れていたので"));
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
    assert!(h.query_by_label("複製").is_none());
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
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/images/works");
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
        assert!(h.query_by_label("複製").is_some());
        assert!(h.state().title.editing.is_none());
        key(&mut h, Key::Escape);
        for right in [false, true] {
            if right {
                h.get_by_label("『春』を開く").click_secondary();
                h.run_steps(4)
            } else {
                click(&mut h, "春のメニュー")
            }
            for item in ["名前を変える", "複製", "フォルダーを表示", "ごみ箱に移動"]
            {
                assert!(bounds.contains_rect(h.get_by_label(item).rect()));
            }
            if !right {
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
                assert!(h.query_by_label("複製").is_none());
                assert!(h.ctx.memory(|m| m.focused().is_some()));
            }
        }
        wait(&mut h, |s| {
            s.recent.len() == 4 && s.recent[0].preview.is_some()
        });
        assert!(h.state().doc.is_none());
        assert_eq!(h.state().recent[0].name, "春 のコピー");
        assert!(bounds.contains_rect(h.get_by_label("春 のコピーのメニュー").rect()));
        h.render()
            .unwrap()
            .save(out.join(format!("{label}-copied.png")))
            .unwrap();
        gallery::tests::show_moved(h.state_mut(), 0);
        h.run_steps(4);
        h.render()
            .unwrap()
            .save(out.join(format!("{label}-moved.png")))
            .unwrap();
        let bar = h.get_by_label("「春 のコピー」をごみ箱に移動しました");
        assert!((bar.rect().left() - h.get_by_label("最近開いた作品").rect().left()).abs() < 2.);
        click(&mut h, "元に戻す");
        assert_eq!(h.state().recent[0].name, "春 のコピー");
        assert!(h.query_by_label("元に戻す").is_none());
    }
}
