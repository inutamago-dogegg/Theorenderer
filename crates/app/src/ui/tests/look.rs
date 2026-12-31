use super::*;

// 同じ岬を背景に、帆の形と色で一覧から描きかけの絵を探せるようにする。
fn harbor(name: &str, i: usize) -> Project {
    let mut e = Editor::new(compare::landscape());
    e.rename_project(name.into());
    let mut stroke = |color, diameter, a, b| {
        let brush = &mut e.workspace().brush;
        brush.color = color;
        brush.diameter = diameter;
        e.begin(a).unwrap();
        e.line(b).unwrap();
        e.finish(false);
    };
    let sail = [
        [244, 112, 75],
        [255, 234, 182],
        [76, 187, 186],
        [240, 174, 66],
        [143, 139, 203],
        [234, 151, 164],
    ][i];
    let x = [226., 367., 180., 408., 268., 330.][i];
    let y = 260. - (i % 3) as f32 * 14.;
    let ink = [32, 39, 61];
    let height = y - 140. - i as f32 * 7.;
    stroke(ink, 4., [x, y], [x, y - height - 8.]);
    for k in 0..24 {
        let t = k as f32 / 24.;
        let top = y - height + t * (height - 15.);
        stroke(sail, 6., [x - 6., top], [x - 6. - t * height * 0.55, top]);
        stroke(
            [255, 226, 173],
            5.,
            [x + 6., top + 11. * (1. - t)],
            [x + 6. + t * height * 0.32, top],
        );
    }
    stroke(
        ink,
        10.,
        [x - height * 0.61, y - 6.],
        [x + height * 0.4, y - 6.],
    );
    for k in 0..5 {
        let w = height * 0.35 - k as f32 * 3.;
        let v = y + 4. + k as f32 * 6.;
        stroke(sail, 2., [x - w, v], [x + w * 0.5, v]);
    }
    e.project().clone()
}

fn capture(h: &mut H, name: &str) {
    h.hover_at(pos2(4., 4.));
    h.step();
    if name == "movie" {
        wait(h, |s| s.doc.as_ref().unwrap().export.picture_ready());
    }
    let _ = h.run_ok();
    if matches!(name, "still" | "done" | "export-error") {
        assert!(!doc(h).export.picture_ready());
        assert!(h.query_by_label("時刻").is_none());
    }
    drain(h);
    let image = h.render().unwrap();
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/look");
    fs::create_dir_all(&out).unwrap();
    image
        .save(out.join(format!("{name}-{}x{}.png", image.width(), image.height())))
        .unwrap();
    if name == "six" {
        // 読み込み済みでも、作品欄が下地だけのままなら見分けられない。
        for row in &h.state().recent {
            let label = format!("『{}』を開く", row.name);
            let r = h.get_by_label(&label).rect().shrink(4.);
            let mut sky = 0;
            let mut sea = 0;
            for y in (r.top() as u32..(r.bottom() as u32).min(image.height())).step_by(4) {
                for x in (r.left() as u32..(r.right() as u32).min(image.width())).step_by(4) {
                    let [red, _, blue, _] = image.get_pixel(x, y).0;
                    if red > 150 && red > blue.saturating_add(20) {
                        sky += 1;
                    }
                    if red < 100 && blue > red.saturating_add(20) {
                        sea += 1;
                    }
                }
            }
            assert!(sky > 10 && sea > 10, "{}の夕空と海が見えません", row.name);
        }
    }
}

#[test]
fn look_find_and_resume_a_picture() {
    for size in [vec2(1280., 800.), vec2(860., 600.)] {
        let state = p0::screen_state();
        let base = root();
        let mut app = Studio::new(base.join("config"), base.clone(), Some(state.clone()));
        app.capture_location = true;
        let mut h = Harness::builder()
            .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                state,
            ))
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(size)
            .build_ui_state(studio_ui, app);
        capture(&mut h, "empty");
        click(&mut h, "新しい作品");
        wait(&mut h, |s| s.form.pending.is_none());
        capture(&mut h, "new");
        key(&mut h, Key::Escape);
        let names = ["赤い帆", "帰り道", "潮風", "西の光", "沖の影", "薄明"];
        for (i, name) in names.into_iter().enumerate().rev() {
            let path = base.join(name);
            storage::Writer::new(path.clone())
                .submit(&harbor(name, i), Mode::Create)
                .recv()
                .unwrap()
                .unwrap();
            h.state_mut().register(path, name.into(), None);
        }
        for (i, row) in h.state_mut().recent.iter_mut().enumerate() {
            row.opened = format!("2026年6月{}日 16時30分", 18 - i);
        }
        wait(&mut h, |s| s.recent.iter().all(|r| r.preview.is_some()));
        capture(&mut h, "six");
        // どの段でも同じ列をたどって作品を探せる。
        let first = h.get_by_label("新しい作品").rect();
        let mut columns = vec![first];
        for (i, row) in h.state().recent.iter().enumerate() {
            let card = h
                .ctx
                .data(|data| data.get_temp::<Rect>(Id::unique(("recent-card", &row.name))))
                .unwrap();
            assert!(
                (first.height() - card.height()).abs() < 1.,
                "{first:?} {card:?}"
            );
            assert!((first.width() - card.width()).abs() < 1.);
            if i < 3 {
                assert!(columns[i].right() <= card.left());
                columns.push(card);
            } else {
                let above = columns[i - 3];
                assert_eq!(above.left(), card.left());
                assert!(above.bottom() <= card.top());
            }
        }
        click(&mut h, "赤い帆のメニュー");
        click(&mut h, "名前を変える");
        assert!(h.state().title.editing.is_some());
        capture(&mut h, "rename");
        key(&mut h, Key::Escape);
        click(&mut h, "赤い帆のメニュー");
        capture(&mut h, "delete");
        key(&mut h, Key::Escape);
        gallery::tests::show_moved(h.state_mut(), 0);
        capture(&mut h, "moved");
        h.state_mut().open(base.join("遠い港"));
        assert_eq!(h.state().dialog, Some(Dialog::Open));
        capture(&mut h, "open-error");
    }
}

#[test]
fn look_export_a_picture() {
    let mut h = picture();
    let dest = doc(&h).path.join("書き出し");
    click(&mut h, "書き出す");
    both(&mut h, "still");
    click(&mut h, "動画");
    both(&mut h, "movie");
    aligned_numbers(
        &h,
        &[
            "書き出しの始まり",
            "書き出しの終わり",
            "1秒あたりの枚数",
            "書き出しの幅",
        ],
    );
    // 時間の開閉にかかわらず絵を隠さず、右端の操作まで押せる。
    for size in [vec2(1280., 800.), vec2(860., 600.)] {
        h.set_size(size);
        for open in [true, false] {
            h.state_mut().doc.as_mut().unwrap().state.motion.open = open;
            let _ = h.run_ok();
            let d = doc(&h);
            let window = d.export.bounds.unwrap();
            assert!(window.left() >= d.rect.right(), "{window:?} {:?}", d.rect);
            assert!(window.right() <= size.x && window.bottom() <= size.y);
            assert!((window.right() - size.x).abs() < 1.);
            let close = h.get_by_label("「書き出し」を閉じる").rect();
            assert!(close.width() >= 24. && close.height() >= 24.);
            assert!(close.bottom() <= h.get_by_label("種類").rect().top());
            for name in ["保存先を変更", "書き出す"] {
                assert!(window.contains_rect(h.get_by_label(name).rect()));
            }
        }
    }
    click(&mut h, "一枚");
    fs::write(&dest, []).unwrap();
    click(&mut h, "書き出す");
    assert!(!dest.is_dir());
    both(&mut h, "export-error");
    fs::remove_file(&dest).unwrap();
    scroll_click(&mut h, "書き出す");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().export.label() == "書き出し完了"
    });
    assert!(
        dest.join("作品-001")
            .join(format!("{}.png", doc(&h).editor.project().name))
            .is_file()
    );
    h.get_by_label("見る");
    h.get_by_label("フォルダを開く");
    both(&mut h, "done");
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .export
        .pose_for_capture(false);
    both(&mut h, "progress");
}

#[test]
fn look_coast_object_and_light() {
    let base = root();
    let path = base.join("海辺と天窓");
    let project = render::scene::coast::coast("海辺と天窓".into()).unwrap();
    let sun = project.items(theo_core::Kind::Object)
        .find(|i| matches!(i.values.get("name"), Some(theo_core::Value::Text(name)) if name == "朱色の太陽"))
        .unwrap().id;
    storage::Writer::new(path.clone())
        .submit(&project, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let state = p0::screen_state();
    let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
    let mut app = Studio::new(base.join("config"), base, Some(state));
    app.capture_location = true;
    app.open(path);
    let d = app.doc.as_mut().unwrap();
    d.state.screen = Some("scene");
    d.select([sun]);
    let mut h = Harness::builder()
        .renderer(gpu)
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .with_size(vec2(1280., 800.))
        .build_ui_state(studio_ui, app);
    h.step();
    idle(&mut h);
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/scene");
    fs::create_dir_all(&out).unwrap();
    for (tab, stem) in [("配置", "coast"), ("光と空", "light"), ("材質", "surface")] {
        h.get_by_label(tab).click();
        h.step();
        for (size, suffix) in [(vec2(1280., 800.), "1280"), (vec2(860., 600.), "820")] {
            h.set_size(size);
            h.hover_at(pos2(4., 4.));
            h.step();
            wait(&mut h, |s| {
                s.doc
                    .as_ref()
                    .is_some_and(|d| d.rect.is_positive() && !d.previewing())
            });
            assert!(doc(&h).error.is_empty(), "{}", doc(&h).error);
            let _ = h.run_ok();
            assert!(
                Rect::from_min_size(Pos2::ZERO, size).contains_rect(h.get_by_label(tab).rect())
            );
            assert_eq!(doc(&h).selection(), [sun]);
            drain(&h);
            h.render()
                .unwrap()
                .save(out.join(format!("{stem}-{suffix}.png")))
                .unwrap();
        }
    }
}

fn picture() -> H {
    picture_for(harbor("赤い帆", 0))
}

fn picture_for(project: Project) -> H {
    let base = root();
    let path = base.join(&project.name);
    storage::Writer::new(path.clone())
        .submit(&project, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let state = p0::screen_state();
    let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
    let mut app = Studio::new(base.join("config"), base, Some(state));
    app.open(path);
    let mut h = Harness::builder()
        .renderer(gpu)
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .with_size(vec2(1280., 800.))
        .build_ui_state(studio_ui, app);
    idle(&mut h);
    h
}

fn both(h: &mut H, name: &str) {
    for size in [vec2(1280., 800.), vec2(860., 600.)] {
        h.set_size(size);
        capture(h, name);
    }
    h.set_size(vec2(1280., 800.));
    h.run_steps(5);
}

#[test]
fn look_compare_with_saved_picture() {
    let mut h = picture();
    click(&mut h, "赤い帆");
    click(&mut h, "前の形");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().past.labels() == Some(vec![])
    });
    h.state_mut().doc.as_mut().unwrap().write(Mode::Save);
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().past.labels() == Some(vec!["保存した時", "開いた時"])
    });
    h.state_mut().doc.as_mut().unwrap().edit(Edit::Opacity(145));
    idle(&mut h);
    wait(&mut h, |s| s.doc.as_ref().unwrap().past.paired());
    h.get_by_label("作品をこの版に戻す");
    both(&mut h, "past-view");
}

#[test]
fn look_find_commands_and_recover_from_errors() {
    let mut h = picture();
    both(&mut h, "settings");
    ctrl(&mut h, Key::K);
    assert_eq!(h.state().dialog, Some(Dialog::Commands));
    both(&mut h, "keys");
    h.state_mut().command = "保存".into();
    both(&mut h, "search");
    key(&mut h, Key::Escape);
    // 画像の読み込みに失敗した時の通知だけを再現する。
    h.state_mut().doc.as_mut().unwrap().error =
        "画像を読めません。別のPNGかJPEGを選んでください".into();
    both(&mut h, "image-error");
    h.state_mut().doc.as_mut().unwrap().error.clear();
    h.state_mut().doc.as_mut().unwrap().edit(Edit::Opacity(225));
    idle(&mut h);
    let path = doc(&h).path.clone();
    let lock = fs::File::options()
        .write(true)
        .open(path.join(".write.lock"))
        .unwrap();
    lock.lock().unwrap();
    ctrl(&mut h, Key::S);
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().error.contains("保存できません")
    });
    wait(&mut h, |s| s.doc.as_ref().unwrap().failed);
    both(&mut h, "save-error");
    drop(lock);
    click(&mut h, "もう一度保存");
    idle(&mut h);
    assert_eq!(storage::open(&path).unwrap(), *doc(&h).editor.project());
}

#[test]
fn look_repair_unusable_reply() {
    let mut h = picture();
    click(&mut h, "AIに頼む");
    h.state_mut().doc.as_mut().unwrap().state.compare.ask.words = "帆の色を薄く".into();
    scroll_click(&mut h, "送る物を選ぶ");
    scroll_click(&mut h, "依頼文をコピー");
    h.state_mut().doc.as_mut().unwrap().state.compare.ask.answer = "{".into();
    h.step();
    scroll_click(&mut h, "返事から案を作る");
    h.get_by_label("AIからの返事");
    h.get_by_label("AIの返事を貼り付ける").scroll_to_me();
    both(&mut h, "reply-error");
}

/// 選択の道具で押せば、レイヤーの一覧に戻らず下の形をそのまま動かせる。
#[test]
fn pressing_a_shape_selects_its_layer() {
    let mut h = picture_for(Project::new("形".into(), 320, 200).unwrap());
    let c = doc(&h).rect.center();
    let d = h.state_mut().doc.as_mut().unwrap();
    d.draw_tool("長方形");
    p0::drag(&mut h, c - vec2(60., 30.), c + vec2(40., 30.));
    let id = doc(&h).editor.project().workspace.selected;
    let points = |h: &H| {
        let p = doc(h).editor.project();
        let l = p.layers().iter().find(|l| l.id == id).unwrap();
        crate::ui::drawing::vector(l).unwrap()[0].points[0].xy
    };
    let before = points(&h);
    h.state_mut().doc.as_mut().unwrap().add_spark(3);
    wait(&mut h, |s| s.doc.as_ref().is_some_and(|d| !d.refresh));
    assert_ne!(doc(&h).editor.project().workspace.selected, id);
    p0::drag(&mut h, c, c + vec2(20., 10.));
    assert_eq!(doc(&h).editor.project().workspace.selected, id);
    assert!(points(&h)[0] > before[0]);
    // 後ろに敷いたグラデーションは、何も無い所を押しても動かない。
    let d = h.state_mut().doc.as_mut().unwrap();
    d.draw_tool("gradient");
    p0::drag(&mut h, c - vec2(0., 60.), c + vec2(0., 60.));
    let sky = doc(&h).editor.project().workspace.selected;
    assert_ne!(sky, id);
    let d = h.state_mut().doc.as_mut().unwrap();
    d.editor.workspace().selected = id;
    d.draw_tool("選択");
    p0::drag(&mut h, c + vec2(70., -55.), c + vec2(60., -50.));
    assert_eq!(doc(&h).editor.project().workspace.selected, id);
}

/// 雨を足した後も、筆や形はいつも通り描ける。
#[test]
fn drawing_goes_on_after_adding_rain() {
    let mut h = picture_for(Project::new("雨".into(), 320, 200).unwrap());
    h.state_mut().doc.as_mut().unwrap().add_spark(3);
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .is_some_and(|d| d.spark_selected() && !d.refresh)
    });
    let rain = |h: &H| {
        let p = doc(h).editor.project();
        let l = p.layers().iter().find(|l| l.name == "雨").unwrap();
        (l.values["spark_origin"].clone(), l.tiles().is_empty())
    };
    let before = rain(&h);
    let id = doc(&h).editor.project().workspace.selected;
    let c = doc(&h).rect.center();
    // 発生位置を選び直した時だけ、引いた所から降る。
    p0::drag(&mut h, c - vec2(60., 30.), c + vec2(40., 30.));
    assert_eq!(rain(&h), before);
    click(&mut h, "線上");
    p0::drag(&mut h, c - vec2(60., 30.), c + vec2(40., 30.));
    assert_ne!(rain(&h), before);
    let before = rain(&h);
    for mode in ["", "長方形"] {
        let d = h.state_mut().doc.as_mut().unwrap();
        d.editor.workspace().selected = id;
        d.draw_tool(mode);
        let n = d.editor.project().layers().len();
        p0::drag(&mut h, c - vec2(60., 30.), c + vec2(40., 30.));
        wait(&mut h, |s| s.doc.as_ref().is_some_and(|d| !d.refresh));
        assert_eq!(doc(&h).editor.project().layers().len(), n + 1, "{mode}");
        assert_eq!(rain(&h), before);
    }
}

#[test]
fn look_sparks_from_blank_to_png() {
    let mut h = picture_for(Project::new("飛沫".into(), 320, 200).unwrap());
    command(&mut h, "火の粉");
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .is_some_and(|d| d.spark_selected() && !d.refresh)
    });
    let value = |h: &H, key: &str| {
        let d = doc(h);
        d.editor.project().layers()[d.selected_index()].values[key]
            .number()
            .unwrap()
    };
    let center = doc(&h).rect.center();
    p0::drag(&mut h, center - vec2(0., 55.), center + vec2(46., -45.));
    assert!((value(&h, "spark_angle") + 45.).abs() < 3.);
    ctrl(&mut h, Key::Z);
    assert_eq!(value(&h, "spark_angle"), -90.);
    assert_eq!(value(&h, "spark_speed"), 160.);
    p0::drag(&mut h, center - vec2(0., 55.), center + vec2(46., -45.));
    let at = h
        .query_all_by_label("毎秒の数")
        .map(|n| n.rect())
        .max_by(|a, b| a.left().total_cmp(&b.left()))
        .unwrap()
        .center();
    p0::drag(&mut h, at, at + vec2(28., 0.));
    assert!(value(&h, "spark_rate") > 80.);
    let first = render::png(doc(&h).editor.project(), 0.).unwrap();
    crate::ui::motion::seek(h.state_mut().doc.as_mut().unwrap(), 0.2);
    wait(&mut h, |s| s.doc.as_ref().is_some_and(|d| !d.refresh));
    assert!(h.query_by_label("作品").is_none());
    aligned_numbers(&h, &["毎秒の数", "速さ", "寿命", "大きさ", "落下の加速度"]);
    both(&mut h, "sparks");
    let p = doc(&h).editor.project();
    let bytes = render::png(p, p.workspace.time).unwrap();
    assert_ne!(first, bytes);
    fs::write(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/look/sparks.png"),
        bytes,
    )
    .unwrap();
    check_motion_variant(&mut h, 0.2);
}

#[test]
fn one_letter_is_painted_in_the_color_picked_for_it() {
    use theo_core::{Content, Layer, Op, Value};
    let mut p = Project::new("題字の色".into(), 320, 180).unwrap();
    p.white = false;
    let mut title = Layer::screen(2, p.selected_stage(), "題字".into(), Content::Text);
    title.values.extend([
        ("text".into(), Value::Text("潮風".into())),
        ("size".into(), Value::Number(60.)),
        ("position.x".into(), Value::Number(80.)),
        ("position.y".into(), Value::Number(60.)),
        ("color".into(), Value::Color([0., 0., 0., 1.])),
    ]);
    let id = title.uid();
    let mut e = Editor::new(p);
    e.manual(vec![Op::Layer(Box::new(title), 1)]).unwrap();
    let mut h = picture_for(e.project().clone());
    h.state_mut().doc.as_mut().unwrap().select([id]);
    idle(&mut h);
    let bounds = Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.));
    let renderer = render::Renderer::new().unwrap();
    let painted = |h: &H| {
        let pixels = renderer.frame(doc(h).editor.project(), 0.).unwrap();
        let all = pixels.as_chunks::<4>().0.iter();
        all.filter(|c| **c == [0xE0, 0x70, 0x30, 255]).count()
    };
    reveal(&mut h, "並べて複製", bounds);
    click(&mut h, "並べて複製");
    click(&mut h, "円");
    idle(&mut h);
    reveal(&mut h, "一字の色", bounds);
    let swatch = h
        .query_all_by_label("一字の色")
        .find(|n| n.accesskit_node().role() != eframe::egui::accesskit::Role::Label)
        .unwrap();
    swatch.click();
    h.run_steps(4);
    click(&mut h, "色番号");
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.event(Event::Text("#E07030".into()));
    h.step();
    key(&mut h, Key::Enter);
    idle(&mut h);
    assert!(painted(&h) > 100, "{}", painted(&h));
}

#[test]
fn adjust_layer_color_from_blank_to_png() {
    let mut p = Project::new("朱色の線".into(), 160, 100).unwrap();
    p.white = false;
    p.workspace.brush.color = [216, 52, 28];
    p.workspace.brush.opacity = 255;
    let mut h = picture_for(p);
    stroke(&mut h);
    let renderer = render::Renderer::new().unwrap();
    let frame = |h: &H| renderer.frame(doc(h).editor.project(), 0.).unwrap();
    let before = frame(&h);
    assert!(
        before
            .as_chunks::<4>()
            .0
            .iter()
            .any(|c| c[3] > 128 && c[0] > 180 && c[1] < 100)
    );
    let bounds = Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.));
    reveal(&mut h, "効果", bounds);
    click(&mut h, "効果");
    reveal(&mut h, "色を調整", bounds);
    h.get_by_label("色を調整").click();
    h.step();
    h.hover_at(pos2(4., 4.));
    wait(&mut h, |s| {
        let d = s.doc.as_ref().unwrap();
        let p = d.editor.project();
        !d.previewing() && !render::effects::stack(p, p.layers()[0].uid()).is_empty()
    });
    assert!(frame(&h) == before);
    reveal(&mut h, "鮮やかさ", bounds);
    let at = h
        .get_by_role_and_label(eframe::egui::accesskit::Role::SpinButton, "鮮やかさ")
        .rect()
        .center();
    p0::drag(&mut h, at, at - vec2(150., 0.));
    let expected = frame(&h);
    assert!(
        expected
            .as_chunks::<4>()
            .0
            .iter()
            .any(|c| c[3] > 128 && c[0].abs_diff(c[1]) <= 1 && c[1].abs_diff(c[2]) <= 1)
    );
    ctrl(&mut h, Key::Z);
    assert!(frame(&h) == before);
    ctrl(&mut h, Key::Y);
    drawing::save_for_reopen(&mut h);
    let saved = storage::open(&doc(&h).path).unwrap();
    let png = render::png(&saved, 0.).unwrap();
    assert!(
        image::load_from_memory(&png)
            .unwrap()
            .into_rgba8()
            .into_raw()
            == expected
    );
}

/// 画面いっぱいの地や、端から端への線は、絵の外から引き始める。
#[test]
fn a_shape_and_a_stroke_can_start_outside_the_picture() {
    let mut h = picture_for(Project::new("海".into(), 320, 200).unwrap());
    let r = doc(&h).rect;
    let zoom = doc(&h).editor.project().workspace.zoom;
    let (w, y) = (160. * zoom + 10., r.center().y);
    let (from, to) = (r.center().x - w, r.center().x + w);
    h.state_mut().doc.as_mut().unwrap().draw_tool("長方形");
    p0::drag(&mut h, pos2(from, y), pos2(to, y + 40.));
    let d = doc(&h);
    let i = d.selected_index();
    let theo_core::Content::Vector(lines) = &d.editor.project().layers()[i].content else {
        panic!("形がありません");
    };
    let [lo, hi] = theo_core::drawing::bounds(&lines[0].points);
    assert!(lo[0] < 0. && hi[0] > 320., "{lo:?} {hi:?}");
    assert!(lines[0].fill.is_some());

    // 筆も、外から入った所から描ける。
    let mut h = picture_for(Project::new("水平線".into(), 320, 200).unwrap());
    p0::drag(&mut h, pos2(from, y), pos2(to, y));
    let d = doc(&h);
    let line = &d.editor.project().layers()[d.selected_index()];
    for x in [1, 160, 318] {
        assert!(line.pixel(x, 100)[3] > 0, "{x}");
    }
}

/// 題字は角を引いて大きくできる。見本の動きを付けた後に動かすと、動きごと移る。
#[test]
fn a_title_grows_from_its_corner_and_moves_with_its_entrance() {
    use theo_core::{Content, Layer, Op, Value};
    let p = Project::new("題字".into(), 640, 360).unwrap();
    let mut title = Layer::screen(2, p.selected_stage(), "題字".into(), Content::Text);
    title.values.extend([
        ("text".into(), Value::Text("潮風".into())),
        ("size".into(), Value::Number(60.)),
        ("position.x".into(), Value::Number(200.)),
        ("position.y".into(), Value::Number(120.)),
    ]);
    let id = title.uid();
    let mut e = Editor::new(p);
    e.manual(vec![Op::Layer(Box::new(title), 1)]).unwrap();
    let mut h = picture_for(e.project().clone());
    let d = h.state_mut().doc.as_mut().unwrap();
    d.select([id]);
    d.draw_tool("選択");
    idle(&mut h);
    let ink = |h: &H| {
        let p = doc(h).editor.project();
        crate::ui::arrange::bounds(p, p.layer(id).unwrap()).unwrap()
    };
    let number = |h: &H, key: &str| {
        let v = &doc(h).editor.project().layer(id).unwrap().values;
        v[key].number().unwrap()
    };
    let corner = |h: &H| {
        let d = doc(h);
        let p = d.editor.project();
        let all = render::lettering::letter_boxes(&p.layer(id).unwrap().values, p.size());
        let [x, y, w, h] = *all.last().unwrap();
        let zoom = p.workspace.zoom;
        let middle = d.rect.center() - vec2(320., 180.) * zoom;
        (middle + vec2(x + w, y + h) * zoom, zoom)
    };
    let before = ink(&h);
    let (at, zoom) = corner(&h);
    p0::drag(&mut h, at, at + vec2(120., 60.) * zoom);
    idle(&mut h);
    let after = ink(&h);
    let size = number(&h, "size");
    assert!((size - 120.).abs() < 6., "{size}");
    assert!(before.min.distance(after.min) < 8., "{before:?} {after:?}");
    assert!((after.width() / before.width() - 2.).abs() < 0.1);

    click(&mut h, "動き");
    click(&mut h, "横から入る");
    key(&mut h, Key::Space);
    let x = id.at("position.x");
    let keys = |h: &H| -> Vec<f64> {
        let all = doc(h).editor.project().keys(&x);
        all.iter().map(|k| k.value.number().unwrap()).collect()
    };
    h.state_mut().doc.as_mut().unwrap().editor.workspace().time = 2.;
    idle(&mut h);
    let old = keys(&h);
    let (at, _) = corner(&h);
    let inside = at - vec2(60., 60.) * zoom;
    p0::drag(&mut h, inside, inside + vec2(-80., 0.) * zoom);
    idle(&mut h);
    let new = keys(&h);
    assert_eq!(old.len(), new.len());
    let moved: Vec<_> = old.iter().zip(&new).map(|(a, b)| b - a).collect();
    assert!((moved[0] + 80.).abs() < 7., "{moved:?}");
    assert!(moved.iter().all(|m| (m - moved[0]).abs() < 1e-6));
}

/// 筆の絵も形も、外の角を引けば、向かいの角を留めたまま大きくなる。
#[test]
fn a_drawing_and_a_shape_grow_from_their_corners() {
    let mut h = picture_for(Project::new("帆".into(), 640, 360).unwrap());
    let c = doc(&h).rect.center();
    let bounds = |h: &H| {
        let d = doc(h);
        let p = d.editor.project();
        crate::ui::arrange::bounds(p, &p.layers()[d.selected_index()]).unwrap()
    };
    let on = |h: &H, at: Pos2| {
        let zoom = doc(h).editor.project().workspace.zoom;
        c + (at.to_vec2() - vec2(320., 180.)) * zoom
    };
    let zoom = doc(&h).editor.project().workspace.zoom;
    p0::drag(&mut h, c - vec2(80., 30.) * zoom, c + vec2(20., 30.) * zoom);
    h.state_mut().doc.as_mut().unwrap().draw_tool("選択");
    idle(&mut h);
    let old = bounds(&h);
    let at = on(&h, old.max);
    p0::drag(&mut h, at, at + old.size() * 0.5 * zoom);
    idle(&mut h);
    let new = bounds(&h);
    assert!(
        (new.width() / old.width() - 1.5).abs() < 0.08,
        "{old:?} {new:?}"
    );
    assert!(old.min.distance(new.min) < 2., "{old:?} {new:?}");
    // もう一度、反対の角から縮める。
    let at = on(&h, new.min);
    p0::drag(&mut h, at, at + new.size() * 0.5 * zoom);
    idle(&mut h);
    let small = bounds(&h);
    assert!(
        (small.width() / new.width() - 0.5).abs() < 0.08,
        "{small:?}"
    );
    assert!(small.max.distance(new.max) < 2., "{new:?} {small:?}");

    let mut h = picture_for(Project::new("月".into(), 640, 360).unwrap());
    let d = h.state_mut().doc.as_mut().unwrap();
    d.draw_tool("楕円");
    p0::drag(&mut h, c - vec2(60., 40.) * zoom, c + vec2(60., 40.) * zoom);
    h.state_mut().doc.as_mut().unwrap().draw_tool("選択");
    idle(&mut h);
    let line = |h: &H| {
        let d = doc(h);
        let layer = &d.editor.project().layers()[d.selected_index()];
        let theo_core::Content::Vector(lines) = &layer.content else {
            panic!("形がありません")
        };
        theo_core::drawing::bounds(&lines[0].points)
    };
    let [lo, hi] = line(&h);
    let corner = on(&h, pos2(hi[0] as f32, hi[1] as f32)) + vec2(11., 11.);
    p0::drag(&mut h, corner, corner + vec2(60., 0.) * zoom);
    idle(&mut h);
    let [a, b] = line(&h);
    assert!((a[0] - lo[0]).hypot(a[1] - lo[1]) < 0.01);
    assert!(
        (b[0] - hi[0] - 60.).abs() < 8. && (b[1] - hi[1]).abs() < 1.,
        "{hi:?} {b:?}"
    );
}
