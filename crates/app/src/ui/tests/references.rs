use super::*;
use theo_core::{Kind, Value};
fn view(h: &mut H, label: &str) {
    // 資料の読み込みで欄の幅が変わることがあるので、落ち着いてから開く。
    h.run_steps(8);
    click(h, "表示を変える");
    if h.query_by_label(label).is_none() {
        click(h, "表示を変える");
    }
    click(h, label);
}
fn art() -> ColorImage {
    let mut img = ColorImage::filled([640, 360], Color32::BLACK);
    for y in 0..360 {
        for x in 0..640 {
            let a = x as f32;
            let b = y as f32;
            let t = b / 220.;
            let mut c = Color32::from_rgb(
                (83. + 163. * t) as u8,
                (102. + 78. * t) as u8,
                (150. - 35. * t) as u8,
            );
            if (a - 427.).hypot(b - 142.) < 39. {
                c = Color32::from_rgb(255, 232, 165)
            }
            if b > 177. + (a * 0.015).sin() * 32. {
                c = Color32::from_rgb(108, 92, 119)
            }
            if b > 193. + (a * 0.022).sin() * 19. {
                c = Color32::from_rgb(63, 70, 97)
            }
            if y > 218 {
                let ripple = (b * 1.79).sin();
                let center = 427. + ripple * 9. + (b * 0.31).cos() * 6.;
                let depth = (b - 218.) / 142.;
                c = if (a - center).abs() < 14. + ripple * 11. + depth * 38. && y % 6 < 3 {
                    Color32::from_rgb(250, 180, 116)
                } else {
                    let wave = (a * 0.07 + b * 2.1).sin() + (a * 0.11 - b * 0.8).cos();
                    let tint = wave * 3. - depth * 34.;
                    Color32::from_rgb((90. + tint) as u8, (133. + tint) as u8, (155. + tint) as u8)
                }
            }
            if b > 290. + (a * 0.012).sin() * 37. + a * 0.12 {
                c = Color32::from_rgb(32, 49, 69)
            }
            img[(x, y)] = c;
        }
    }
    img
}
pub(super) fn pasted(h: &mut H) {
    paste_art(h, art());
}
pub(super) fn open_wave_reference(h: &mut H) {
    // 別作品から一時棚に保存し、画面が棚を読み直すまで待つ。
    let mut source = ready();
    key(&mut source, Key::Num2);
    let mut image = art();
    image[(0, 0)] = Color32::from_rgb(17, 81, 137);
    paste_art(&mut source, image);
    let d = source.state_mut().doc.as_mut().unwrap();
    let id = d.editor.project().items(Kind::Reference).next().unwrap().id;
    d.apply_ops(vec![theo_core::Op::Set(
        id.at("name"),
        Value::Text("波の色".into()),
    )]);
    ctrl(&mut source, Key::S);
    idle(&mut source);
    assert!(doc(&source).error.is_empty(), "{}", doc(&source).error);
    key(h, Key::Num2);
    assert_eq!(doc(h).screen_id(), "references");
    // 縮小図のボタン名は題名だけ。出所は画面が読み込んだ棚で確かめる。
    let row = "波の色";
    let start = Instant::now();
    while h.query_by_label(row).is_none() {
        assert!(start.elapsed() < Duration::from_secs(60), "{row}");
        std::thread::sleep(Duration::from_millis(10));
        h.step();
    }
    assert!(doc(h).state.references.has_shelf_image(row, "Theorenderer"));
    scroll_click(h, row);
    wait(h, |app| app.doc.as_ref().unwrap().state.references.loaded());
    view(h, "左右に並べる");
    let d = doc(h);
    let pixels = d
        .state
        .references
        .preview_pixels(d.editor.project())
        .unwrap();
    assert_eq!(&pixels.get_pixel(0, 0).0[..3], &[17, 81, 137]);
}
fn paste_art(h: &mut H, image: ColorImage) {
    h.hover_at(pos2(310., 220.));
    h.step();
    h.event(Event::PasteImage(Arc::new(image)));
    h.run_steps(3);
    wait(h, |app| {
        app.doc
            .as_ref()
            .unwrap()
            .editor
            .project()
            .items(Kind::Reference)
            .count()
            == 1
    });
    wait(h, |app| app.doc.as_ref().unwrap().state.references.loaded());
}
#[test]
fn open_reference_by_clicking_the_picture_beside_the_canvas() {
    let mut h = ready();
    key(&mut h, Key::Num2);
    pasted(&mut h);
    key(&mut h, Key::Escape);
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .show_pane(crate::ui::references::tab());
    h.step();
    // 「大きく見る」の下にある縮小画を直接押す。
    let at = h.get_by_label("大きく見る").rect().center_bottom() + vec2(0., 64.);
    h.hover_at(at);
    h.step();
    assert_eq!(
        h.output().platform_output.cursor_icon,
        CursorIcon::PointingHand
    );
    h.drag_at(at);
    h.step();
    h.drop_at(at);
    h.step();
    assert_eq!(doc(&h).screen_id(), "references");
}

#[test]
fn escape_closes_references_before_cancelling_drawing() {
    let mut h = ready();
    key(&mut h, Key::Num2);
    let d = h.state_mut().doc.as_mut().unwrap();
    assert_eq!(d.screen_id(), "references");
    d.state.drawing.mode = "pin";
    d.cancel();
    assert_eq!(d.screen_id(), "canvas");
    assert_eq!(d.state.drawing.mode, "pin");
    d.cancel();
    assert_eq!(d.state.drawing.mode, "");
}

#[test]
fn reference_picture_is_shown_before_sending_and_can_be_removed() {
    let mut h = ready();
    key(&mut h, Key::Num2);
    pasted(&mut h);
    key(&mut h, Key::Num2);
    click(&mut h, "AIに頼む");
    // 入力中の「2」は文章に入る。送る物を選んでから資料へ移る。
    click(&mut h, "送る物を選ぶ");
    key(&mut h, Key::Num2);
    assert_eq!(doc(&h).screen_id(), "references");
    h.run_steps(5);
    scroll_click(&mut h, "今の資料の絵を添える");
    wait(&mut h, |app| {
        app.doc
            .as_ref()
            .unwrap()
            .state
            .compare
            .ask
            .confirmed_picture()
            == Some(true)
    });
    h.run_steps(15);
    click(&mut h, "絵を外す");
    assert_eq!(doc(&h).state.compare.ask.confirmed_picture(), None);
    key(&mut h, Key::Num2);
    assert_eq!(doc(&h).screen_id(), "canvas");
    assert!(doc(&h).state.compare.ask.open);
}

#[test]
fn references_revise_same_note() {
    let mut h = ready();
    key(&mut h, Key::Num2);
    pasted(&mut h);
    click(&mut h, "全体を残す");
    let d = h.state_mut().doc.as_mut().unwrap();
    let p = d.editor.project();
    let note = p.items(Kind::Note).next().unwrap().clone();
    let (tx, rx) = std::sync::mpsc::channel();
    d.state.references.revise(p, &note);
    d.wait_for_reference_save(rx);
    h.run_steps(3);
    click(&mut h, "範囲を更新");
    assert!(doc(&h).saving());
    tx.send(Ok(())).unwrap();
    h.run_steps(3);
    assert!(doc(&h).dirty);
    let p = doc(&h).editor.project();
    assert_eq!(p.items(Kind::Note).count(), 1);
    let saved = p.item(note.id).unwrap();
    assert_eq!(saved.values["memo"], Value::Text("二度目".into()));
    assert_eq!(
        saved.values["region"],
        Value::Points(vec![[0.2, 0.1], [0.8, 0.9]])
    );
}
#[test]
fn pasted_picture_names_follow_visible_pixels() {
    let mut h = ready();
    key(&mut h, Key::Num2);
    let gray = Color32::from_gray(117);
    for (index, (left, right, expected)) in [
        (gray, gray, "無彩色・横長 1"),
        (gray, Color32::BLUE, "横長 2"),
        (
            Color32::from_rgb(1, 2, 12),
            Color32::from_rgb(1, 2, 12),
            "青・横長 3",
        ),
        (
            Color32::from_rgb(0, 96, 255),
            Color32::from_rgb(255, 159, 0),
            "横長 4",
        ),
        (
            Color32::from_rgb(117, 118, 117),
            Color32::from_rgb(117, 118, 117),
            "横長 5",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let mut img = ColorImage::filled([160, 64], left);
        let split = if index == 1 { 159 } else { 80 };
        for y in 0..64 {
            for x in split..160 {
                img[(x, y)] = right;
            }
        }
        h.hover_at(pos2(310., 220.));
        h.step();
        h.event(Event::PasteImage(Arc::new(img)));
        h.run_steps(3);
        wait(&mut h, |a| {
            a.doc
                .as_ref()
                .unwrap()
                .editor
                .project()
                .items(Kind::Reference)
                .count()
                == index + 1
        });
        let item = doc(&h)
            .editor
            .project()
            .items(Kind::Reference)
            .nth(index)
            .unwrap();
        assert_eq!(item.values["name"], Value::Text(expected.into()));
    }
    let row = h.get_by_label("無彩色・横長 1").rect();
    let at = pos2(row.right() - 32., row.center().y - 12.);
    h.hover_at(at);
    h.step();
    for _ in 0..2 {
        h.hover_at(at);
        h.step();
        h.drag_at(at);
        h.step();
        h.drop_at(at);
        h.step();
    }
    h.run_steps(3);
    assert!(
        h.query_all_by_label("名前")
            .any(|n| n.accesskit_node().role() == accesskit::Role::TextInput)
    );
    key(&mut h, Key::Escape);
    assert_eq!(doc(&h).screen_id(), "references");
    h.get_by_label("無彩色・横長 1");
}

#[test]
fn gallery_keys_leave_hidden_motion_and_layers_alone() {
    let mut h = ready();
    click(&mut h, "タイムライン");
    click(&mut h, "不透明度のキーを足す");
    ctrl(&mut h, Key::C);
    assert!(doc(&h).state.motion.can_paste());
    key(&mut h, Key::ArrowRight);
    key(&mut h, Key::Num2);
    let mut image = art();
    image[(0, 0)] = Color32::from_rgb(37, 119, 201);
    paste_art(&mut h, image);
    let id = doc(&h)
        .editor
        .project()
        .items(Kind::Reference)
        .next()
        .unwrap()
        .id;
    let before = doc(&h).revision;
    for k in [Key::Delete, Key::Backspace] {
        key(&mut h, k);
    }
    for k in [Key::C, Key::V, Key::D] {
        ctrl(&mut h, k);
    }
    assert_eq!(doc(&h).revision, before);
    listed_key(&mut h, "全体を表示", "fit");
    let pan = [31., 19.];
    let d = h.state_mut().doc.as_mut().unwrap();
    d.editor.workspace().pan = pan;
    d.state.references.pose_zoom();
    h.run_steps(3);
    h.get_by_label("全体を表示");
    h.key_press_modifiers(Modifiers::SHIFT, Key::Num1);
    h.run_steps(3);
    assert!(h.query_by_label("全体を表示").is_none());
    assert_eq!(doc(&h).editor.project().workspace.pan, pan);
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .state
        .references
        .pose_zoom();
    let old = doc(&h).editor.project().read_value(&id.at("name")).unwrap();
    listed_key(&mut h, "資料の名前を変更", "references.rename");
    key(&mut h, Key::F2);
    let name = |h: &H| {
        h.query_all_by_label("名前")
            .find(|n| n.accesskit_node().role() == accesskit::Role::TextInput)
            .unwrap()
            .accesskit_node()
            .value()
            .unwrap_or_default()
    };
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(3);
    h.event(Event::Paste("空色".into()));
    // 30fpsで文字欄の取り消し履歴に「空色」が残るまで1秒以上待つ。
    h.run_steps(35);

    assert_eq!(name(&h), "空色");
    key(&mut h, Key::Backspace);
    assert_eq!(name(&h), "空");
    h.event(Event::Copy);
    h.run_steps(3);
    for k in [Key::C, Key::V, Key::D] {
        ctrl(&mut h, k);
    }
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
    assert_eq!(name(&h), "空色");
    assert!(doc(&h).editor.project().item(id).is_ok());
    assert!(!doc(&h).editor.can_redo());
    h.key_press_modifiers(Modifiers::SHIFT, Key::Num1);
    h.run_steps(3);
    h.get_by_label("全体を表示");
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(3);
    key(&mut h, Key::Delete);
    assert_eq!(name(&h), "");
    key(&mut h, Key::Escape);
    assert_eq!(doc(&h).screen_id(), "references");
    assert_eq!(
        doc(&h).editor.project().read_value(&id.at("name")).unwrap(),
        old
    );
    key(&mut h, Key::F2);
    ctrl(&mut h, Key::A);
    h.event(Event::Text("空色".into()));
    h.run_steps(3);
    key(&mut h, Key::Enter);
    assert_eq!(
        doc(&h).editor.project().read_value(&id.at("name")).unwrap(),
        Value::Text("空色".into())
    );
    ctrl(&mut h, Key::Z);
    assert_eq!(
        doc(&h).editor.project().read_value(&id.at("name")).unwrap(),
        old
    );
    assert_eq!(doc(&h).editor.project().motion_keys().len(), 1);
    assert_eq!(doc(&h).editor.project().layers().len(), 1);
    assert_eq!(doc(&h).editor.project().workspace.pan, pan);
}

#[test]
fn references_roundtrip() {
    let mut h = ready();
    let before = doc(&h).selection();
    let time = doc(&h).editor.project().workspace.time;
    key(&mut h, Key::Num2);
    assert_eq!(doc(&h).screen_id(), "references");
    // 同じ絵と同じ初期記録は棚で一件になる。並行する編集試験と分ける。
    let mut image = art();
    image[(0, 0)] = Color32::WHITE;
    paste_art(&mut h, image);
    let a = pos2(620., 230.);
    let b = pos2(840., 360.);
    h.hover_at(a);
    h.step();
    h.drag_at(a);
    h.step();
    h.hover_at(b);
    h.step();
    h.drop_at(b);
    h.run_steps(3);
    click(&mut h, "光");

    let n = doc(&h).editor.project().items(Kind::Note).next().unwrap();
    assert!(matches!(n.values.get("region"),Some(Value::Points(v)) if v.len()==2));
    assert_eq!(
        storage::clips::caption("image", std::iter::once(n)),
        "画像　光"
    );
    let id = n.id;
    click(&mut h, "別のメモとつなぐ");
    click(&mut h, "四角で囲む");
    click(&mut h, "自由に囲む");
    h.hover_at(a);
    h.step();
    h.drag_at(a);
    h.step();
    for pos in [b, b + vec2(20., 40.), a + vec2(0., 50.)] {
        h.hover_at(pos);
        h.step();
    }
    h.drop_at(a);
    h.run_steps(3);
    click(&mut h, "形");

    // 別の保存先に写す前に、元の作品の書き込みを終える。
    h.state_mut().doc.as_mut().unwrap().write(Mode::Save);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    assert!(doc(&h).error.is_empty(), "{}", doc(&h).error);
    let p = doc(&h).editor.project();
    assert_eq!(p.items(Kind::Note).count(), 2);
    assert!(matches!(p.item(id).unwrap().values.get("related"),Some(Value::List(v)) if v.len()==1));
    assert!(
        p.items(Kind::Note)
            .any(|n| matches!(n.values.get("region"),Some(Value::Points(v)) if v.len()>=3))
    );
    let dir = root().join("保存");
    storage::Writer::new(dir.clone())
        .submit(p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let reopened = storage::open(&dir).unwrap();
    assert_eq!(reopened.item(id).unwrap(), p.item(id).unwrap());
    assert_eq!(reopened.items(Kind::Note).count(), 2);
    view(&mut h, "左右に並べる");
    view(&mut h, "作品に重ねる");
    view(&mut h, "資料だけ");
    let pos = pos2(740., 220.);
    h.hover_at(pos);
    h.step();
    h.drag_at(pos);
    h.step();
    h.drop_at(pos);
    h.run_steps(3);
    click(&mut h, "この色で描く");
    assert_ne!(doc(&h).editor.project().workspace.brush.color, [0, 0, 0]);
    key(&mut h, Key::Escape);
    assert_eq!(doc(&h).screen_id(), "canvas");
    assert_eq!(doc(&h).selection(), before);
    assert_eq!(doc(&h).editor.project().workspace.time, time);
}
pub(super) fn opposite_pair(h: &mut H) {
    use theo_core::{Item, Op};
    let d = h.state_mut().doc.as_mut().unwrap();
    let p = d.editor.project();
    let mut other = p.items(Kind::Reference).next().unwrap().clone();
    let original = other.id;
    other.id = p.next_id(Kind::Reference);
    let second = other.id;
    d.apply_ops(vec![
        Op::Set(original.at("preference"), Value::Text("好き".into())),
        Op::Create(
            other
                .with("name", Value::Text("雨の港".into()))
                .with("preference", Value::Text("苦手".into()))
                .with("order", Value::Int(2)),
        ),
    ]);
    for (id, memo, red) in [(original, "夕映え", 0.98), (second, "灯台", 0.96)] {
        let note = Item::new(d.editor.project().next_id(Kind::Note), None)
            .with("reference", Value::Ref(Some(id)))
            .with("version", Value::Text(String::new()))
            .with("category", Value::Text("光".into()))
            .with("memo", Value::Text(memo.into()))
            .with("region", Value::Points(vec![[0.65, 0.39]]))
            .with("shape", Value::Choice("rectangle".into()))
            .with("color", Value::Color([red, 0.5, 0.2, 1.]));
        d.apply_ops(vec![Op::Create(note)]);
    }
    h.run_steps(5);
    click(h, "色・明るさ・好みで絞る");
    h.run_steps(12);
    click(h, "好き");
    click(h, "色・明るさ・好みで絞る");
    h.run_steps(15);
    assert!(h.query_by_label("光　灯台").is_none());
    click(h, "光　夕映え");
    h.run_steps(8);
    // 資料の読み込みで欄が動く間は、押す所が定まるまで待つ。
    for _ in 0..20 {
        click(h, "対照的な資料");
        h.run_steps(8);
        if h.query_by_label("光　灯台").is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(h.query_by_label("光　灯台").is_some());
    assert!(
        h.query_by_label("色が近い・明るさが近い・好みは逆（好きと苦手）")
            .is_some()
    );
}

#[test]
fn references_opposite_after_reopen() {
    let mut h = ready();
    key(&mut h, Key::Num2);
    // 並行する試験と棚の記録を共有せず、比較する二件には同じ絵を使う。
    let mut image = art();
    image[(1, 0)] = Color32::from_rgb(87, 102, 150);
    paste_art(&mut h, image);
    opposite_pair(&mut h);
    click(&mut h, "光　灯台");
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.loaded()
    });
    view(&mut h, "左右に並べる");
    click(&mut h, "元の記録を見る");
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.loaded()
    });
    view(&mut h, "作品に重ねる");
    click(&mut h, "すべての資料に戻る");
    h.get_by_label("選択中　光");
    assert_eq!(
        h.get_by_role(accesskit::Role::MultilineTextInput)
            .accesskit_node()
            .value()
            .as_deref(),
        Some("夕映え")
    );
    idle(&mut h);
    assert!(doc(&h).error.is_empty(), "{}", doc(&h).error);
    let path = root().join("好み");
    storage::Writer::new(path.clone())
        .submit(doc(&h).editor.project(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let p = storage::open(&path).unwrap();
    let notes: Vec<_> = p.items(Kind::Note).cloned().collect();
    assert_eq!(notes.len(), 2);
    super::super::references::check_opposite(&p, &notes);
}
fn drain(h: &H) {
    h.state()
        .gpu
        .as_ref()
        .unwrap()
        .state
        .device
        .poll(egui_wgpu::wgpu::PollType::wait_indefinitely())
        .unwrap();
}

fn picture_harness() -> H {
    picture_harness_with(art())
}

fn picture_harness_with(image: ColorImage) -> H {
    let mut h = picture_window(&super::compare::landscape());
    paste_art(&mut h, image);
    assert_eq!(doc(&h).saved_at, "2026/01/01  12:00");
    h.run_steps(4);
    h
}

pub(super) fn picture_window(p: &Project) -> H {
    let path = root();
    let dir = path.join("夕暮れ");
    storage::Writer::new(dir.clone())
        .submit(p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let state =
        egui_kittest::wgpu::create_render_state(setup(), egui_wgpu::RendererOptions::PREDICTABLE);
    let mut app = Studio::new(path.join("config"), path.clone(), Some(state.clone()));
    app.open(dir);
    let mut h = Harness::builder()
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            state,
        ))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .with_size(vec2(1280., 800.))
        .build_ui_state(studio_ui, app);
    h.run_steps(4);
    key(&mut h, Key::Num2);
    // 並行する試験の資料を撮影しない。
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .state
        .references
        .pose_shelf(Ok(storage::clips::Listing {
            items: vec![],
            unreadable: vec![],
        }));
    h
}

#[test]
fn references_two_windows_png() {
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/references");
    fs::create_dir_all(&out).unwrap();
    let mut image = art();
    image[(0, 0)] = Color32::from_rgb(75, 88, 123);
    let mut left = picture_harness_with(image);
    click(&mut left, "メモを書く");
    click(&mut left, "光");
    click(&mut left, "全体を残す");
    ctrl(&mut left, Key::S);
    idle(&mut left);
    let mut right = picture_window(doc(&left).editor.project());
    for (h, memo) in [(&mut left, "水面の光"), (&mut right, "空の光")] {
        let d = h.state_mut().doc.as_mut().unwrap();
        let id = d.editor.project().items(Kind::Note).next().unwrap().id;
        d.apply_ops(vec![theo_core::Op::Set(
            id.at("memo"),
            Value::Text(memo.into()),
        )]);
        ctrl(h, Key::S);
    }
    for (side, h, memo) in [
        ("left", &mut left, "水面の光"),
        ("right", &mut right, "空の光"),
    ] {
        idle(h);
        assert!(doc(h).error.is_empty(), "{}", doc(h).error);
        scroll_click(h, &format!("光　{memo}"));
        wait(h, |app| app.doc.as_ref().unwrap().state.references.loaded());
        for (size, width) in [("wide", 1280.), ("narrow", 620.)] {
            h.set_size(vec2(width, 800.));
            h.hover_at(pos2(2., 2.));
            h.run_steps(15);
            drain(h);
            h.render()
                .unwrap()
                .save(out.join(format!("shared-{side}-{size}.png")))
                .unwrap();
        }
    }

    // 棚から読み直したときは、保存の順によらず両方の文を読める。
    let p = doc(&left).editor.project();
    let clip = storage::clips::clip_id(p, p.items(Kind::Reference).next().unwrap()).unwrap();
    let mut h = picture_window(&super::compare::landscape());
    let d = h.state_mut().doc.as_mut().unwrap();
    let (_, ops) = storage::clips::take(d.editor.project(), &clip).unwrap();
    d.apply_ops(ops);
    h.run_steps(8);
    let note = doc(&h).editor.project().items(Kind::Note).next().unwrap();
    let Value::Text(memo) = &note.values["memo"] else {
        panic!("感想がありません");
    };
    assert!(matches!(
        memo.as_str(),
        "水面の光\n\n空の光" | "空の光\n\n水面の光"
    ));
    let label = format!("光　{memo}");
    scroll_click(&mut h, &label);
    wait(&mut h, |app| {
        app.doc.as_ref().unwrap().state.references.loaded()
    });
    for (size, width) in [("wide", 1280.), ("narrow", 620.)] {
        h.set_size(vec2(width, 800.));
        h.hover_at(pos2(2., 2.));
        h.run_steps(15);
        drain(&h);
        h.render()
            .unwrap()
            .save(out.join(format!("shared-merged-{size}.png")))
            .unwrap();
    }
}

#[test]
fn references_attachment_png() {
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/references");
    fs::create_dir_all(&out).unwrap();
    let mut h = picture_harness();
    h.set_size(vec2(860., 600.));
    h.run_steps(5);
    key(&mut h, Key::Num2);
    click(&mut h, "AIに頼む");
    // 入力中の「2」は文章に入る。送る物を選んでから資料へ移る。
    click(&mut h, "送る物を選ぶ");
    key(&mut h, Key::Num2);
    assert_eq!(doc(&h).screen_id(), "references");
    h.run_steps(5);
    scroll_click(&mut h, "今の資料の絵を添える");
    wait(&mut h, |app| {
        app.doc
            .as_ref()
            .unwrap()
            .state
            .compare
            .ask
            .confirmed_picture()
            == Some(true)
    });
    h.run_steps(15);
    h.hover_at(pos2(2., 2.));
    h.run_steps(8);
    drain(&h);
    h.render()
        .unwrap()
        .save(out.join("attachment.png"))
        .unwrap();
    click(&mut h, "絵を外す");
    assert_eq!(doc(&h).state.compare.ask.confirmed_picture(), None);
}
#[test]
fn references_save_notices_png() {
    let mut h = picture_harness();
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/references");
    fs::create_dir_all(&out).unwrap();
    h.set_size(vec2(620., 800.));
    // 幅を変えた後の配置でボタンの位置を取得する。
    h.run_steps(5);
    click(&mut h, "メモを書く");
    h.get_by_role(accesskit::Role::MultilineTextInput).click();
    h.step();
    h.event(Event::Text("水面に映る光".into()));
    h.run_steps(6);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    for (name, message) in [
        (
            "changed",
            "続きを自動保存できません。ほかの画面で資料が変わりました。\n入力は残っています。内容を確認して、もう一度保存してください",
        ),
        ("busy", storage::clips::PENDING_MESSAGE),
        (
            "limit",
            "続きを自動保存できません。資料の情報が8 MiBを超えました。\n入力は残っています。囲みや測定結果の量を確認してください",
        ),
        ("import", ""),
    ] {
        let d = h.state_mut().doc.as_mut().unwrap();
        d.error = message.into();
        if name == "import" {
            d.state.references.pose_import();
        }
        h.hover_at(pos2(2., 2.));
        h.run_steps(6);
        if message.is_empty() {
            h.get_by_label("3720 / 10000 枚　中止");
        } else {
            let rect = h.get_by_label(message).rect();
            assert!(rect.left() >= 0. && rect.right() <= 620. && rect.bottom() <= 800.);
            assert!(rect.height() > 23., "{name}: {rect:?}");
            assert_eq!(
                h.get_by_role(accesskit::Role::MultilineTextInput)
                    .accesskit_node()
                    .value()
                    .as_deref(),
                Some("水面に映る光")
            );
        }
        drain(&h);
        h.render()
            .unwrap()
            .save(out.join(format!("{name}.png")))
            .unwrap();
    }
}

#[test]
fn references_search_png() {
    let mut h = picture_harness();
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/references");
    fs::create_dir_all(&out).unwrap();
    let capture = |h: &mut H, name: &str| {
        h.hover_at(pos2(2., 2.));
        h.run_steps(6);
        drain(h);
        h.render()
            .unwrap()
            .save(out.join(format!("{name}.png")))
            .unwrap();
    };
    h.set_size(vec2(1280., 800.));
    h.run_steps(6);
    opposite_pair(&mut h);
    click(&mut h, "光　灯台");
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.loaded()
    });
    click(&mut h, "絵を測る");
    wait(&mut h, |app| {
        app.doc.as_ref().unwrap().state.references.measured()
    });
    click(&mut h, "測定を閉じる");
    view(&mut h, "左右に並べる");
    capture(&mut h, "search-wide");
    h.set_size(vec2(620., 800.));
    h.run_steps(6);
    click(&mut h, "資料と記録を探す");
    h.run_steps(15);
    capture(&mut h, "search-narrow");
    click(&mut h, "色・明るさ・好みで絞る");
    h.run_steps(15);
    capture(&mut h, "filters-narrow");
    // 条件と記録を開いても、道具の下で絵を見比べられる。
    assert!(h.get_by_label("資料の情報").rect().bottom() + 136. <= 762.);
    click(&mut h, "色・明るさ・好みで絞る");
    h.run_steps(15);
    view(&mut h, "作品に重ねる");
    capture(&mut h, "overlay-narrow");
    h.set_size(vec2(1280., 800.));
    capture(&mut h, "overlay-wide");
    click(&mut h, "色・明るさ・好みで絞る");
    h.run_steps(15);
    capture(&mut h, "filters-wide");
    click(&mut h, "色・明るさ・好みで絞る");
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .state
        .references
        .pose_shelf(Err(std::io::ErrorKind::PermissionDenied.into()));
    h.run_steps(15);
    h.get_by_label("資料棚を開けません");
    capture(&mut h, "shelf-unavailable");
}
#[test]
fn references_png() {
    let mut h = picture_harness();
    click(&mut h, "メモを書く");
    click(&mut h, "光");
    click(&mut h, "全体を残す");
    let picture = doc(&h).state.references.picture_rect.unwrap();
    let a = picture.center() - vec2(50., 34.);
    let b = picture.center() + vec2(64., 54.);
    h.hover_at(a);
    h.step();
    h.drag_at(a);
    h.step();
    h.hover_at(b);
    h.step();
    h.drop_at(b);
    h.run_steps(3);
    let first = doc(&h)
        .editor
        .project()
        .items(Kind::Note)
        .next()
        .unwrap()
        .clone();
    let picture = doc(&h).state.references.picture_rect.unwrap();
    let a = picture.center();
    let b = a + vec2(65., 54.);
    h.hover_at(a);
    h.step();
    h.drag_at(a);
    h.step();
    h.hover_at(b);
    h.step();
    h.drop_at(b);
    h.step();
    assert_ne!(
        doc(&h).editor.project().item(first.id).unwrap().values["region"],
        first.values["region"]
    );
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/references");
    fs::create_dir_all(&out).unwrap();
    for (name, width) in [("wide", 1280.), ("narrow", 620.)] {
        assert!(h.state().dialog.is_none());
        assert_eq!(doc(&h).editor.project().items(Kind::Note).count(), 1);
        h.set_size(vec2(width, 800.));
        h.run_steps(6);
        drain(&h);
        h.render()
            .unwrap()
            .save(out.join(format!("{name}.png")))
            .unwrap();
    }
    view(&mut h, "左右に並べる");
    click(&mut h, "両方を測る");
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.paired()
    });
    let capture = |h: &mut H, name: &str| {
        h.hover_at(pos2(2., 2.));
        h.run_steps(6);
        drain(h);
        h.render()
            .unwrap()
            .save(out.join(format!("{name}.png")))
            .unwrap();
    };
    for (label, name) in [
        ("構図ガイド", "study"),
        ("配色と面積", "palette"),
        ("明るさの分布", "light"),
        ("輪郭と質感", "texture"),
    ] {
        click(&mut h, label);
        for (size, width) in [("wide", 1280.), ("narrow", 620.)] {
            h.set_size(vec2(width, 800.));
            capture(&mut h, &format!("{name}-{size}"));
        }
    }
    h.set_size(vec2(1280., 800.));
    h.run_steps(6);
    click(&mut h, "構図ガイド");
    let point = pos2(1000., 330.);
    h.hover_at(point);
    h.step();
    h.drag_at(point);
    h.step();
    h.drop_at(point);
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.traced()
    });
    capture(&mut h, "trace");
    h.set_size(vec2(620., 800.));
    capture(&mut h, "trace-narrow");
    h.set_size(vec2(1280., 800.));
    h.run_steps(6);
    click(&mut h, "作品で試す");
    capture(&mut h, "trial");
    key(&mut h, Key::Escape);
    if doc(&h).screen_id() != "references" {
        key(&mut h, Key::Num2);
    }
    view(&mut h, "資料だけ");
    for (label, name) in [
        ("白黒", "gray"),
        ("大きな形", "blur"),
        ("色だけ", "color"),
        ("三段階", "tones"),
        ("左右反転", "mirror"),
    ] {
        view(&mut h, label);
        wait(&mut h, |a| {
            a.doc.as_ref().unwrap().state.references.filtered()
        });
        capture(&mut h, name);
    }
    click(&mut h, "絵を測る");
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.measured()
    });
    h.run_steps(10);
    click(&mut h, "測定値の詳細");
    h.run_steps(18);
    capture(&mut h, "numbers");
    assert!(h.get_by_label_contains("1　#").rect().top() > h.get_by_label("配色").rect().bottom());
    h.set_size(vec2(620., 800.));
    h.run_steps(6);
    if h.query_by_label_contains("1　#").is_none() {
        scroll_click(&mut h, "測定値の詳細");
        h.run_steps(18);
    }
    capture(&mut h, "numbers-narrow");
    for index in 1..=3 {
        let label = format!("{index}　#");
        let row = h.get_by_label_contains(label.as_str()).rect();
        assert!(row.top() > h.get_by_label("測定値の詳細").rect().bottom());
        assert!(row.top() > h.get_by_label("配色").rect().bottom());
    }
    assert!(h.get_by_label_contains("1　#").rect().top() > h.get_by_label("配色").rect().bottom());
    h.set_size(vec2(1280., 800.));
    h.run_steps(6);

    let frames = root();
    let sky = art();
    for j in 0..8 {
        let frame = image::RgbaImage::from_fn(640, 360, |x, y| {
            let offset = if (219..290).contains(&y) && (300..550).contains(&x) {
                [0, 1, 3, 8, 15, 19, 21, 22][j]
            } else {
                0
            };
            image::Rgba(sky[((x + offset) as usize, y as usize)].to_array())
        });
        frame.save(frames.join(format!("波{j}.png"))).unwrap();
    }
    add_path(&mut h, &frames);
    wait(&mut h, |a| {
        let d = a.doc.as_ref().unwrap();
        d.editor.project().items(Kind::Reference).count() == 2 && d.state.references.loaded()
    });
    view(&mut h, "動きだけ");
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.filtered()
    });
    click(&mut h, "資料を追加");
    h.get_by_label("画像・動画・曲を選ぶ");
    h.get_by_label("フォルダから選ぶ");
    h.get_by_label("連番画像を選ぶ");
    capture(&mut h, "add-menu");
    click(&mut h, "資料を追加");
    assert_eq!(doc(&h).screen_id(), "references");
    capture(&mut h, "motion-only");
    click(&mut h, "動きを測る");
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.has_changes()
    });
    capture(&mut h, "motion-wide");
    h.set_size(vec2(620., 800.));
    capture(&mut h, "motion-narrow");
    let notice = "2、4枚目が見つかりません。残りの画像を表示します";
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .state
        .references
        .posed_notice = Some(notice.into());
    h.run_steps(6);
    h.get_by_label(notice);
    drain(&h);
    h.render()
        .unwrap()
        .save(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/missing-frames.png"))
        .unwrap();
}
#[test]
fn references_measure_and_save() {
    let mut h = ready();
    key(&mut h, Key::Num2);
    // 並行する試験と棚の資料を共有しないように、左上の一画素を変える。
    let mut image = art();
    image[(0, 0)] = Color32::from_rgb(85, 102, 150);
    paste_art(&mut h, image);
    view(&mut h, "白黒");
    view(&mut h, "元の絵");
    click(&mut h, "絵を測る");
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.measured()
    });
    click(&mut h, "明るさの分布");
    click(&mut h, "測った値を残す");
    // 別の保存先に写す前に、元の作品の書き込みを終える。
    h.state_mut().doc.as_mut().unwrap().write(Mode::Save);
    idle(&mut h);
    assert!(doc(&h).error.is_empty(), "{}", doc(&h).error);
    let p = doc(&h).editor.project();
    let result = p.items(Kind::Measurement).next().unwrap();
    assert_eq!(result.values["method"], Value::Text("平均の明るさ".into()));
    assert!(matches!(result.values["result"],Value::Number(x) if x>0. && x<100.));
    let dir = root().join("光の記録");
    storage::Writer::new(dir.clone())
        .submit(p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let reopened = storage::open(&dir).unwrap();
    assert_eq!(reopened.item(result.id).unwrap(), result);
    assert!(reopened.item(result.link("note").unwrap()).is_ok());
    let note = result.link("note").unwrap();
    let measurement = result.id;
    assert!(
        h.query_all_by_label_contains("平均の明るさ")
            .next()
            .is_none()
    );
    click(&mut h, "測った値を見る");
    h.run_steps(12);
    assert!(
        h.query_all_by_label_contains("平均の明るさ")
            .next()
            .is_some()
    );
    click(&mut h, "…");
    click(&mut h, "記録を削除");
    let d = h.state_mut().doc.as_mut().unwrap();
    assert!(d.editor.project().item(note).is_err());
    assert!(d.editor.project().item(measurement).is_err());
    d.history(true);
    assert_eq!(
        d.editor.project().item(measurement).unwrap(),
        reopened.item(measurement).unwrap()
    );
    assert!(d.editor.project().item(note).is_ok());
}
fn add_sky(h: &mut H, opacity: u8) -> theo_core::Id {
    use theo_core::{Item, Op};
    let d = h.state_mut().doc.as_mut().unwrap();
    let p = d.editor.project();
    let sky = p.next_id(Kind::Sky);
    let stage = p.selected_stage();
    let camera = p.next_id(Kind::Camera);
    let mut layer = theo_core::Layer::screen(
        p.next_id(Kind::Layer).1,
        stage,
        "3D".into(),
        theo_core::Content::Scene3D,
    );
    layer.opacity = opacity;
    d.apply_ops(vec![
        Op::Layer(Box::new(layer), p.layers().len()),
        Op::Create(Item::new(camera, Some(stage)).with("position.z", Value::Number(6.))),
        Op::Set(stage.at("camera"), Value::Ref(Some(camera))),
        Op::Create(
            Item::new(sky, Some(stage))
                .with("name", Value::Text("夕方".into()))
                .with("top", Value::Color([1., 1., 1., 1.])),
        ),
        Op::Set(stage.at("sky"), Value::Ref(Some(sky))),
    ]);
    sky
}
#[test]
fn references_try_one_color() {
    let mut h = ready();
    let sky = add_sky(&mut h, 255);
    let before = doc(&h).editor.project().read_value(&sky.at("top")).unwrap();
    key(&mut h, Key::Num2);
    // 同じ絵で始まる並行試験と棚の資料を共有しない。
    let mut image = art();
    image[(0, 0)] = Color32::from_rgb(84, 102, 150);
    paste_art(&mut h, image);
    opposite_pair(&mut h);
    click(&mut h, "光　灯台");
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.loaded()
    });
    click(&mut h, "絵を測る");
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.measured()
    });
    let color = doc(&h).state.references.study_color();
    click(&mut h, "作品で試す");
    click(&mut h, &format!("空 夕方　空の上部を {color} に"));
    assert_eq!(doc(&h).screen_id(), "compare");
    // 別の保存先に写す前に、元の作品の書き込みを終える。
    h.state_mut().doc.as_mut().unwrap().write(Mode::Save);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    assert!(doc(&h).error.is_empty(), "{}", doc(&h).error);
    let p = doc(&h).editor.project();
    let id = p.items(Kind::Variant).next().unwrap().id;
    assert_eq!(p.read_value(&sky.at("top")).unwrap(), before);
    let dir = root().join("別の空");
    storage::Writer::new(dir.clone())
        .submit(p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let reopened = storage::open(&dir).unwrap();
    let v = reopened.variant(id).unwrap();
    assert_eq!(v.batch.ops.len(), 1);
    assert_ne!(
        v.overlay().unwrap().read_value(&sky.at("top")).unwrap(),
        before
    );
    assert_eq!(reopened.read_value(&sky.at("top")).unwrap(), before);
    let r = render::Renderer::new().unwrap();
    let stage = reopened.selected_stage();
    let frame = |p: &Project| r.frame_at(p, stage, 0.0.into()).unwrap();
    assert_ne!(frame(&reopened), frame(&v.overlay().unwrap()));
}
pub(super) fn add_path(h: &mut H, path: &std::path::Path) {
    h.hover_at(pos2(440., 300.));
    h.step();
    h.event(Event::Paste(path.to_string_lossy().into_owned()));
    h.run_steps(3);
    wait(h, |app| app.doc.as_ref().unwrap().state.references.loaded());
}
pub(super) fn at(h: &mut H, t: f64) {
    wait(h, |app| {
        app.doc
            .as_ref()
            .unwrap()
            .state
            .references
            .seconds()
            .is_some_and(|a| (a - t).abs() < 1e-6)
    });
}
#[test]
fn references_saved_work() {
    let dir = root().join("別の作品");
    let p = super::compare::landscape();
    storage::Writer::new(dir.clone())
        .submit(&p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let before = fs::read(dir.join("project.json")).unwrap();
    let mut h = ready();
    key(&mut h, Key::Num2);
    add_path(&mut h, &dir);
    let item = doc(&h)
        .editor
        .project()
        .items(Kind::Reference)
        .next()
        .unwrap();
    assert_eq!(item.values["type"], Value::Choice("image".into()));
    assert_eq!(
        item.values["name"],
        Value::Text(format!("{}　0.000 秒", p.name))
    );
    click(&mut h, "絵を測る");
    wait(&mut h, |app| {
        app.doc.as_ref().unwrap().state.references.measured()
    });
    assert_eq!(fs::read(dir.join("project.json")).unwrap(), before);
}
#[test]
fn references_sequence() {
    let mut h = ready();
    key(&mut h, Key::Num2);
    let dir = root();
    for j in 1..=3 {
        image::RgbaImage::from_pixel(12, 8, image::Rgba([j * 40, 0, 0, 255]))
            .save(dir.join(format!("海{j}.png")))
            .unwrap();
    }
    add_path(&mut h, &dir);
    let project = doc(&h).editor.project();
    let item = project.items(Kind::Reference).next().unwrap();
    let Value::List(ids) = &item.values["frames"] else {
        panic!()
    };
    let copies: Vec<_> = ids
        .iter()
        .map(|id| project.asset_file(*id).unwrap().clone())
        .collect();
    let check =
        || crate::ui::references::matching_path(dir.join("海2.png"), true, &copies).unwrap();
    assert_eq!(check(), Some(dir.join("海1.png")));
    fs::copy(dir.join("海3.png"), dir.join("海2.png")).unwrap();
    assert_eq!(check(), None);
    click(&mut h, "ここから");
    click(&mut h, "次のコマ");
    at(&mut h, 1. / 24.);
    click(&mut h, "ここまで");
    click(&mut h, "メモを書く");
    click(&mut h, "動き");
    click(&mut h, "動きを測る");
    wait(&mut h, |app| {
        app.doc.as_ref().unwrap().state.references.has_changes()
    });
    h.get_by_label("測った値を残す").scroll_to_me();
    h.step();
    click(&mut h, "測った値を残す");
    let m = doc(&h)
        .editor
        .project()
        .items(Kind::Measurement)
        .next()
        .unwrap();
    assert_eq!(m.values["result"], Value::Number(100.));
    assert_eq!(m.values["end"], Value::Time((1. / 24.).into()));
    let n = doc(&h).editor.project().items(Kind::Note).next().unwrap();
    assert_eq!(n.values.get("start"), Some(&Value::Time(0.0.into())));
    assert_eq!(n.values.get("end"), Some(&Value::Time((1. / 24.).into())));
    click(&mut h, "次のコマ");
    at(&mut h, 2. / 24.);
    click(&mut h, "選択中　動き　0.000 秒　測った値");
    at(&mut h, 0.);
}
#[test]
#[cfg(target_os = "linux")]
fn references_missing_ffmpeg() {
    if std::env::var_os("THEO_TEST_NO_FFMPEG").is_none() {
        assert!(
            Command::new(std::env::current_exe().unwrap())
                .arg("references_missing_ffmpeg")
                .env("THEO_TEST_NO_FFMPEG", "1")
                .env("PATH", root())
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    let path = root().join("動き.mp4");
    fs::write(&path, include_bytes!("../../../../media/fixtures/gap.mp4")).unwrap();
    let mut h = ready();
    key(&mut h, Key::Num2);
    h.hover_at(pos2(440., 300.));
    h.step();
    h.event(Event::Paste(path.to_string_lossy().into_owned()));
    let start = Instant::now();
    while h
        .query_all_by_label_contains("sudo apt install ffmpeg")
        .next()
        .is_none()
    {
        assert!(start.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(10));
        h.step();
    }
    assert_eq!(doc(&h).editor.project().items(Kind::Reference).count(), 1);
}
#[test]
fn movie_import_and_placement_undo_together_after_changing_layers() {
    let path = root().join("動き.mp4");
    fs::write(&path, include_bytes!("../../../../media/fixtures/gap.mp4")).unwrap();
    let mut h = ready();
    key(&mut h, Key::Num2);
    let d = h.state_mut().doc.as_mut().unwrap();
    assert!(REG.route(
        d,
        &incoming::Target::Screen("references"),
        incoming::Input::File(path.clone()),
        Pos2::ZERO,
    ));
    d.add_layer();
    d.editor.workspace().time = 0.5;
    let layers = d.editor.project().layers().to_vec();
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().state.references.loaded()
    });
    let d = h.state_mut().doc.as_mut().unwrap();
    let reference = d.editor.project().items(Kind::Reference).next().unwrap();
    let asset = reference.link("asset").unwrap();
    let id = reference.id;
    assert_eq!(d.editor.project().layers(), layers.as_slice());
    d.editor.undo();
    assert!(d.editor.project().item(id).is_err());
    assert!(d.editor.project().asset_file(asset).is_err());
    d.editor.redo();
    assert_eq!(
        d.editor.project().item(id).unwrap().link("asset"),
        Some(asset)
    );
    assert!(d.editor.project().asset_file(asset).is_ok());
    d.changed();
}

#[test]
fn references_movie() {
    let path = root().join("動き.mp4");
    fs::write(&path, include_bytes!("../../../../media/fixtures/gap.mp4")).unwrap();
    let mut h = ready();
    key(&mut h, Key::Num2);
    add_path(&mut h, &path);
    click(&mut h, "次のコマ");
    at(&mut h, 0.1);
    click(&mut h, "この瞬間");
    click(&mut h, "次のコマ");
    at(&mut h, 0.2);
    click(&mut h, "時間を残す");
    click(&mut h, "次のコマ");
    at(&mut h, 0.3);
    view(&mut h, "動きだけ");
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.filtered()
    });
    at(&mut h, 0.3);
    view(&mut h, "元の絵");
    click(&mut h, "前のコマ");
    at(&mut h, 0.2);
    click(&mut h, "前のコマ");
    at(&mut h, 0.1);
    click(&mut h, "前のコマ");
    at(&mut h, 0.);
    click(&mut h, "配色　0.100 秒");
    at(&mut h, 0.1);
    click(&mut h, "再生");
    wait(&mut h, |app| {
        app.doc
            .as_ref()
            .unwrap()
            .state
            .references
            .seconds()
            .is_some_and(|a| a > 0.1)
    });
    click(&mut h, "一時停止");
    let project = doc(&h).editor.project();
    let file = project
        .asset_file(
            project
                .items(Kind::Reference)
                .next()
                .unwrap()
                .link("asset")
                .unwrap(),
        )
        .unwrap();
    fs::rename(&path, path.with_extension("moved")).unwrap();
    assert!(
        file.matches_original(&path.with_extension("moved"))
            .unwrap()
    );
    let other = path.with_extension("other");
    fs::write(&other, vec![0; file.bytes() as usize]).unwrap();
    assert!(!file.matches_original(&other).unwrap());
    h.run_steps(3);
    click(&mut h, "選択中　配色　0.100 秒");
    at(&mut h, 0.1);
    click(&mut h, "次のコマ");
    at(&mut h, 0.2);
    assert_eq!(doc(&h).editor.project().items(Kind::Note).count(), 1);
}
#[test]
fn dropping_many_references_keeps_the_last_picture_after_an_edit() {
    let mut h = ready();
    key(&mut h, Key::Num2);
    let dir = root();
    let d = h.state_mut().doc.as_mut().unwrap();
    for n in 0..100 {
        let path = dir.join(format!("空{n}.png"));
        image::RgbaImage::from_pixel(2, 2, image::Rgba([n, 90, 180, 255]))
            .save(&path)
            .unwrap();
        assert!(REG.route(
            d,
            &incoming::Target::Screen("references"),
            incoming::Input::File(path),
            Pos2::ZERO,
        ));
    }
    d.add_layer();
    wait(&mut h, |s| !s.doc.as_ref().unwrap().state.references.busy());
    let p = doc(&h).editor.project();
    assert_eq!(p.layers().len(), 2);
    assert_eq!(p.items(Kind::Reference).count(), 100);
    let last = p
        .items(Kind::Reference)
        .find(|i| i.values["name"] == Value::Text("空99.png".into()))
        .unwrap();
    let file = p.asset_file(last.link("asset").unwrap()).unwrap();
    assert!(file.matches_original(&dir.join("空99.png")).unwrap());
}

#[test]
fn references_folder() {
    let mut h = ready();
    let folder = root();
    for name in ["朝.png", "夕.png"] {
        image::RgbaImage::from_pixel(40, 24, image::Rgba([120, 130, 140, 255]))
            .save(folder.join(name))
            .unwrap();
    }
    key(&mut h, Key::Num2);
    let d = h.state_mut().doc.as_mut().unwrap();
    assert!(REG.route(
        d,
        &incoming::Target::Screen("references"),
        incoming::Input::File(folder),
        Pos2::ZERO
    ));
    wait(&mut h, |app| {
        app.doc
            .as_ref()
            .unwrap()
            .editor
            .project()
            .items(Kind::Reference)
            .count()
            == 2
    });
    wait(&mut h, |app| {
        app.doc.as_ref().unwrap().state.references.loaded()
    });
    let names: Vec<_> = doc(&h)
        .editor
        .project()
        .items(Kind::Reference)
        .map(|i| {
            let Value::Text(name) = &i.values["name"] else {
                panic!()
            };
            name.clone()
        })
        .collect();
    let first = h.get_by_label(&names[0]).rect();
    let second = h.get_by_label(&names[1]).rect();
    click(&mut h, &names[0]);
    assert_eq!(second, h.get_by_label(&names[1]).rect());
    click(&mut h, &names[1]);
    let drag = |h: &mut H, cancel: bool| {
        let start = second.center();
        let end = first.center() - vec2(0., 12.);
        h.hover_at(start);
        h.step();
        h.drag_at(start);
        h.step();
        h.hover_at(end);
        h.step();
        if cancel {
            key(h, Key::Escape);
        }
        h.drop_at(end);
        h.run_steps(4);
    };
    let order = |h: &H| {
        doc(h)
            .editor
            .project()
            .items(Kind::Reference)
            .map(|i| i.values["order"].clone())
            .collect::<Vec<_>>()
    };
    let original = order(&h);
    drag(&mut h, true);
    assert_eq!(order(&h), original);
    assert_eq!(doc(&h).screen_id(), "references");
    drag(&mut h, false);
    assert_ne!(order(&h), original);
    ctrl(&mut h, Key::Z);
    assert_eq!(order(&h), original);
    drag(&mut h, false);
    let p = doc(&h).editor.project();
    let name = {
        let mut items = p.items(Kind::Reference);
        let first = items.next().unwrap();
        let second = items.next().unwrap();
        assert_eq!(first.values.get("order"), Some(&Value::Int(2)));
        assert_eq!(second.values.get("order"), Some(&Value::Int(1)));
        assert_ne!(first.values.get("source"), second.values.get("source"));
        assert_eq!(
            p.asset_file(first.link("asset").unwrap()).unwrap().sha256(),
            p.asset_file(second.link("asset").unwrap())
                .unwrap()
                .sha256()
        );
        let Value::Text(name) = &first.values["name"] else {
            unreachable!()
        };
        name.clone()
    };
    click(&mut h, "全体を残す");
    click(&mut h, "別のメモとつなぐ");
    click(&mut h, &name);
    wait(&mut h, |app| {
        app.doc.as_ref().unwrap().state.references.loaded()
    });
    click(&mut h, "全体を残す");
    let notes: Vec<_> = doc(&h).editor.project().items(Kind::Note).collect();
    assert_eq!(notes.len(), 2);
    assert_ne!(notes[0].link("reference"), notes[1].link("reference"));
    assert_eq!(
        notes[0].values.get("related"),
        Some(&Value::List(vec![notes[1].id]))
    );
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().items(Kind::Note).count(), 1);
}

#[test]
fn references_close_during_paste() {
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    assert!(REG.route(
        d,
        &incoming::Target::Screen("references"),
        incoming::Input::Image(Arc::new(art())),
        Pos2::ZERO
    ));
    h.state_mut().leave(Exit::Home);
    assert_eq!(h.state().dialog, Some(Dialog::Jobs));
    wait(&mut h, |app| {
        app.doc
            .as_ref()
            .unwrap()
            .editor
            .project()
            .items(Kind::Reference)
            .count()
            == 1
    });
    let dir = doc(&h).path.clone();
    click(&mut h, "閉じる");
    wait(&mut h, |app| app.doc.is_none());
    h.state_mut().open(dir.clone());
    h.run_steps(4);
    assert_eq!(doc(&h).editor.project().items(Kind::Reference).count(), 1);
    key(&mut h, Key::Num2);
    wait(&mut h, |app| {
        app.doc.as_ref().unwrap().state.references.loaded()
    });
    ctrl(&mut h, Key::S);
    wait(&mut h, |app| !app.doc.as_ref().unwrap().waiting());
    assert_eq!(
        storage::open(&dir).unwrap().items(Kind::Reference).count(),
        1
    );
}

#[test]
fn references_follow_interest_png() {
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/references");
    for (size, width, height) in [("wide", 1280., 800.), ("narrow", 860., 600.)] {
        // 一時棚は画像の内容で資料を識別する。測定範囲外の一点で他の試験と各幅を分ける。
        let mut image = art();
        image[(0, 0)] = Color32::from_rgb(83, 102, if size == "wide" { 151 } else { 152 });
        let mut h = picture_harness_with(image);
        // 岬と水面を残したまま空の色を重ねる。
        let sky = add_sky(&mut h, 110);
        h.state_mut()
            .doc
            .as_mut()
            .unwrap()
            .apply_ops(vec![theo_core::Op::Set(
                sky.at("top"),
                Value::Color([0.12, 0.24, 0.55, 1.]),
            )]);
        let before = doc(&h).editor.project().read_value(&sky.at("top")).unwrap();
        h.set_size(vec2(width, height));
        let shot = |h: &mut H, step: &str| {
            h.hover_at(pos2(2., 2.));
            h.step();
            drain(h);
            let frame = h.render().unwrap();
            assert_eq!(frame.dimensions(), (width as u32, height as u32));
            frame
                .save(out.join(format!("interest-{size}-{step}.png")))
                .unwrap();
        };
        shot(&mut h, "1-view");
        click(&mut h, "資料の情報");
        shot(&mut h, "1-info");
        h.drag_at(pos2(2., 2.));
        h.step();
        h.drop_at(pos2(2., 2.));
        h.run_steps(5);
        let picture = doc(&h).state.references.picture_rect.unwrap();
        let point = |x: f32, y: f32| picture.min + vec2(picture.width() * x, picture.height() * y);
        let (a, b) = (point(0.58, 0.23), point(0.75, 0.53));
        h.hover_at(a);
        h.step();
        h.drag_at(a);
        h.step();
        h.hover_at(b);
        h.step();
        h.drop_at(b);
        h.run_steps(5);
        click(&mut h, "光");
        h.get_by_role(accesskit::Role::MultilineTextInput).click();
        let memo = "山の向こうに残る丸い光が、水面では細く途切れている";
        h.step();
        h.event(Event::Text(memo.into()));
        h.step();
        assert_eq!(
            doc(&h)
                .editor
                .project()
                .items(Kind::Note)
                .next()
                .unwrap()
                .values["memo"],
            Value::Text(memo.into())
        );
        shot(&mut h, "2-words");
        click(&mut h, "メモを書く");
        assert!(
            h.query_by_role(accesskit::Role::MultilineTextInput)
                .is_none()
        );
        click(&mut h, "メモを書く");

        let note = doc(&h).editor.project().items(Kind::Note).next().unwrap();
        assert_eq!(note.values["memo"], Value::Text(memo.into()));
        assert!(matches!(&note.values["region"],Value::Points(v) if v.len()==2));
        if size == "wide" {
            let id = note.id;
            ctrl(&mut h, Key::S);
            idle(&mut h);
            let reopened = storage::open(&doc(&h).path).unwrap();
            assert_eq!(
                reopened.item(id).unwrap().values["memo"],
                Value::Text(memo.into())
            );
        }
        assert!(h.query_by_label(&format!("光　{memo}")).is_none());
        h.get_by_label("囲みを外す");
        assert!(h.query_by_label("記録しました").is_none());
        assert!(h.query_by_label("ここを残す").is_none());
        shot(&mut h, "3-saved");
        if size == "narrow" {
            // 一覧が折りたたまれる幅でも記録を選び直せる。
            h.set_size(vec2(620., 800.));
            h.step();
            click(&mut h, "資料と記録を探す");
        }
        scroll_click(&mut h, "選択中　光");
        wait(&mut h, |app| {
            app.doc.as_ref().unwrap().state.references.loaded()
        });
        if size == "narrow" {
            click(&mut h, "資料と記録を探す");
            h.set_size(vec2(width, height));
            h.step();
        }
        click(&mut h, "資料全体");
        click(&mut h, "選択範囲");
        click(&mut h, "絵を測る");
        wait(&mut h, |app| {
            app.doc.as_ref().unwrap().state.references.measured()
        });
        idle(&mut h);
        assert!(doc(&h).error.is_empty(), "{}", doc(&h).error);
        shot(&mut h, "4-palette");
        let color = doc(&h).state.references.study_color();
        click(&mut h, "作品で試す");
        shot(&mut h, "4-target");
        click(&mut h, &format!("空 夕方　空の上部を {color} に"));
        assert_eq!(doc(&h).screen_id(), "compare");
        let p = doc(&h).editor.project();
        assert_eq!(p.read_value(&sky.at("top")).unwrap(), before);
        let variant = p
            .variant(p.items(Kind::Variant).next().unwrap().id)
            .unwrap();
        let proposed = variant
            .overlay()
            .unwrap()
            .read_value(&sky.at("top"))
            .unwrap();
        assert_ne!(proposed, before);
        wait(&mut h, |s| s.doc.as_ref().unwrap().state.compare.ready());
        shot(&mut h, "5-trial");
        let accept = h.get_by_label("すべて採用").rect();
        assert!(accept.right() <= width && accept.bottom() <= height);
        if size == "wide" {
            // 資料の色だけを採り、案で隠した層は現在の作品に残す。
            click(&mut h, "表示");
            h.get_by_label("3D　非表示にする");
            h.get_by_label_contains("夕方　天頂の色").click();
            let start = std::time::Instant::now();
            while h.query_by_label("選択した変更を採用").is_none() {
                assert!(start.elapsed() < std::time::Duration::from_secs(20));
                h.step();
            }
            assert!(h.query_by_label("すべて採用").is_none());
            click(&mut h, "選択した変更を採用");
            let p = doc(&h).editor.project();
            assert_eq!(p.read_value(&sky.at("top")).unwrap(), proposed);
            assert!(p.layers().last().unwrap().visible);
            ctrl(&mut h, Key::Z);
            let p = doc(&h).editor.project();
            assert_eq!(p.read_value(&sky.at("top")).unwrap(), before);
            assert_eq!(
                p.items(Kind::Note).next().unwrap().values["memo"],
                Value::Text(memo.into())
            );
            assert!(p.items(Kind::Variant).next().is_some());
        }
    }
}

#[test]
fn references_write_beside_region_at_860() {
    let mut h = picture_harness();
    h.set_size(vec2(860., 600.));
    h.step();
    let area = doc(&h).state.references.picture_rect.unwrap();
    let a = area.center() - vec2(28., 24.);
    let b = area.center() + vec2(28., 24.);
    h.hover_at(a);
    h.step();
    h.drag_at(a);
    h.step();
    h.hover_at(b);
    h.step();
    h.drop_at(b);
    h.step();
    wait(&mut h, |app| {
        app.doc
            .as_ref()
            .unwrap()
            .editor
            .project()
            .items(Kind::Note)
            .count()
            == 1
    });
    h.step();
    let field = h.get_by_role(accesskit::Role::MultilineTextInput);
    let picture = doc(&h).state.references.picture_rect.unwrap();
    assert!(picture.is_positive() && picture.top() >= 0. && picture.bottom() <= field.rect().top());
    assert!(field.rect().bottom() <= 600.);
    field.click();
    h.step();
    h.event(Event::Ime(ImeEvent::Preedit {
        text: "ひ".into(),
        active_range_chars: None,
    }));
    h.step();
    let memo = |h: &H| {
        doc(h)
            .editor
            .project()
            .items(Kind::Note)
            .next()
            .unwrap()
            .values["memo"]
            .clone()
    };
    assert_eq!(memo(&h), Value::Text(String::new()));
    h.event(Event::Ime(ImeEvent::Commit("光".into())));
    h.step();
    assert_eq!(memo(&h), Value::Text("光".into()));
    h.event(Event::Text("の縁".into()));
    h.step();
    assert_eq!(memo(&h), Value::Text("光の縁".into()));
    click(&mut h, "メモを書く");
    key(&mut h, Key::Num2);
    key(&mut h, Key::Num2);
    assert_eq!(memo(&h), Value::Text("光の縁".into()));
    ctrl(&mut h, Key::Z);
    assert_eq!(memo(&h), Value::Text(String::new()));
    ctrl(&mut h, Key::Y);
    assert_eq!(memo(&h), Value::Text("光の縁".into()));
    let first = doc(&h)
        .editor
        .project()
        .items(Kind::Note)
        .next()
        .unwrap()
        .id;
    let picture = doc(&h).state.references.picture_rect.unwrap();
    let a = picture.left_top() + vec2(12., 12.);
    let b = a + vec2(30., 28.);
    h.hover_at(a);
    h.step();
    h.drag_at(a);
    h.step();
    h.hover_at(b);
    h.step();
    h.drop_at(b);
    h.step();
    let p = doc(&h).editor.project();
    assert_eq!(p.items(Kind::Note).count(), 2);
    assert_eq!(
        p.item(first).unwrap().values["memo"],
        Value::Text("光の縁".into())
    );
    assert!(
        p.items(Kind::Note)
            .any(|n| n.id != first && n.values["memo"] == Value::Text(String::new()))
    );
}

#[test]
fn references_gallery_png() {
    let mut first = art();
    // 名前は空白で区切って部分一致する。「横長 1」は「横長 100」にも
    // 当たるので、先頭の絵だけ緑の濃淡にして色名でも探せるようにする。
    for pixel in first.pixels_mut() {
        let light = pixel.g();
        *pixel = Color32::from_rgb(light / 3, light, light / 2);
    }
    first[(0, 0)] = Color32::from_rgb(41, 77, 129);
    let mut sky_colors = vec![first[(0, 0)].to_array()];
    let mut h = picture_harness_with(first);
    for j in 1..100usize {
        let mut img = ColorImage::filled([960, 540], Color32::BLACK);
        let phase = j as f32 * 0.87;
        let sun = vec2(120. + (j % 6) as f32 * 140., 88. + (j / 6 % 5) as f32 * 42.);
        let sky = |offset: f32| 96. + 62. * (phase + offset).cos();
        let zenith = [sky(0.), sky(2.), sky(4.)];
        let horizon = [255., 200., 148.];
        let blend = |a: [f32; 3], b: [f32; 3], t: f32| {
            let channel = |k: usize| (a[k] + (b[k] - a[k]) * t.clamp(0., 1.)) as u8;
            Color32::from_rgb(channel(0), channel(1), channel(2))
        };
        for x in 0..960 {
            let u = x as f32;
            let far = 268. + 55. * (u * 0.009 + phase).sin() + 12. * (u * 0.021).sin();
            let near = 335. + 49. * (u * 0.007 - phase).sin();
            for y in 0..540 {
                let v = y as f32;
                let dx = u - sun.x;
                img[(x, y)] = if y >= 384 {
                    let depth = (v - 384.) / 156.;
                    let wave = (v * 1.73 + u * 0.016).sin();
                    let glint = dx + 14. * (v * 0.51).sin();
                    if wave > 0.46
                        && glint.abs() < (26. + depth * 62.) * (0.7 + 0.3 * (v * 0.8).cos())
                    {
                        blend([255., 227., 169.], [220., 136., 90.], depth)
                    } else {
                        blend([88., 138., 155.], [23., 49., 77.], depth + wave * 0.045)
                    }
                } else if v > near {
                    Color32::from_rgb(43, 52, 82)
                } else if v > far {
                    blend([92., 80., 120.], horizon, (v - far) / 420.)
                } else {
                    let distance = dx.hypot(v - sun.y);
                    if distance < 54. {
                        Color32::from_rgb(255, 242, 194)
                    } else {
                        blend(
                            zenith,
                            horizon,
                            v / 365. + 0.32 * (1. - distance / 165.).max(0.).powi(2),
                        )
                    }
                };
            }
        }
        img[(0, 0)] = Color32::from_rgb(42, 77, j as u8);
        sky_colors.push(img[(0, 0)].to_array());
        h.hover_at(pos2(490., 300.));
        h.step();
        h.event(Event::PasteImage(Arc::new(img)));
        h.run_steps(3);
        wait(&mut h, |app| {
            app.doc
                .as_ref()
                .unwrap()
                .editor
                .project()
                .items(Kind::Reference)
                .count()
                == j + 1
        });
    }
    let rows: Vec<_> = doc(&h)
        .editor
        .project()
        .items(Kind::Reference)
        .map(|r| {
            let Value::Text(title) = &r.values["name"] else {
                panic!()
            };
            assert!(title.ends_with(&format!("横長 {}", r.id.1)));
            assert!(!title.contains("無彩色"));
            (r.id, title.clone())
        })
        .collect();
    assert_eq!(
        rows.iter()
            .map(|(_, n)| n)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        100
    );
    assert!(rows[0].1.starts_with("緑・横長"));
    assert!(!rows[99].1.contains("緑・横長"));
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/references");
    fs::create_dir_all(&out).unwrap();
    for (label, width, index) in [
        ("wide", 1280., 21usize),
        ("expanded", 1280., 61),
        ("narrow", 620., 13),
    ] {
        if label == "expanded" {
            let start = h.get_by_label("資料欄の幅").rect().center();
            let end = start + vec2(184., 0.);
            h.hover_at(start);
            h.step();
            h.drag_at(start);
            h.step();
            h.hover_at(end);
            h.step();
            h.drop_at(end);
            h.run_steps(5);
        }
        h.set_size(vec2(width, 800.));
        h.run_steps(6);
        if width < 650. {
            click(&mut h, "資料と記録を探す");
            h.run_steps(20);
        }
        let (id, title) = &rows[index];
        h.get_by_label(title).scroll_to_me();
        h.run_steps(25);
        wait(&mut h, |app| {
            app.doc
                .as_ref()
                .unwrap()
                .state
                .references
                .thumbnail_ready(*id, app.doc.as_ref().unwrap().editor.project())
        });
        let cached = doc(&h)
            .state
            .references
            .thumbnail_id(*id, doc(&h).editor.project());
        let rect = h.get_by_label(title).rect();
        if label == "expanded" {
            assert!(rect.height() > 100.);
        }
        if label != "expanded" {
            assert_eq!(rect.height(), 66.);
        }
        let at = pos2(rect.left() + 40., rect.center().y);
        h.hover_at(at);
        h.step();
        h.drag_at(at);
        h.step();
        h.drop_at(at);
        h.run_steps(6);
        wait(&mut h, |app| {
            app.doc.as_ref().unwrap().state.references.showing(*id)
        });
        let d = doc(&h);
        let pixels = d
            .state
            .references
            .preview_pixels(d.editor.project())
            .unwrap();
        assert_eq!(pixels.get_pixel(0, 0).0, sky_colors[index]);
        assert_eq!(rect, h.get_by_label(title).rect());
        h.hover_at(pos2(2., 2.));
        h.run_steps(10);
        wait(&mut h, |app| {
            app.doc.as_ref().unwrap().state.references.thumbnails_idle()
        });
        assert_eq!(
            cached,
            doc(&h)
                .state
                .references
                .thumbnail_id(*id, doc(&h).editor.project())
        );
        if label != "expanded" {
            if label == "narrow" {
                click(&mut h, "色・明るさ・好みで絞る");
            }
            let search = h.get_by_label("資料を探す").rect();
            let add = h.get_by_label("資料を追加").rect();
            let last = &rows[99].1;
            h.get_by_label(last).scroll_to_me();
            let start = Instant::now();
            loop {
                let before = h.get_by_label(last).rect();
                h.step();
                let after = h.get_by_label(last).rect();
                if after == before && after.bottom() <= 800. && after.top() > search.bottom() {
                    break;
                }
                assert!(start.elapsed() < Duration::from_secs(20), "{after:?}");
            }
            wait(&mut h, |app| {
                let d = app.doc.as_ref().unwrap();
                d.state.references.thumbnails_idle()
                    && d.state
                        .references
                        .thumbnail_ready(rows[99].0, d.editor.project())
            });
            assert_eq!(search, h.get_by_label("資料を探す").rect());
            assert_eq!(add, h.get_by_label("資料を追加").rect());
            let first_visible = h.get_by_label(&rows[97].1).rect();
            let above = "色・明るさ・好みで絞る";
            assert!(first_visible.top() >= h.get_by_label(above).rect().bottom());
            assert!(h.get_by_label(last).rect().bottom() <= 800.);
            if label == "narrow" {
                click(&mut h, last);
                wait(&mut h, |app| {
                    app.doc
                        .as_ref()
                        .unwrap()
                        .state
                        .references
                        .showing(rows[99].0)
                });
            }
        }
        drain(&h);
        let image = h.render().unwrap();
        assert_eq!(image.dimensions(), (width as u32, 800));
        let dir = if label == "expanded" {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/references")
        } else {
            out.clone()
        };
        fs::create_dir_all(&dir).unwrap();
        image
            .save(dir.join(format!("gallery-{label}.png")))
            .unwrap();
        if label == "wide" {
            // 一番下から先頭に戻らず、別の資料を名前で探し直せる。
            click(&mut h, "資料を探す");
            h.event(Event::Text(rows[0].1.clone()));
            let start = Instant::now();
            while h.query_by_label(&rows[99].1).is_some() {
                assert!(start.elapsed() < Duration::from_secs(20));
                h.step();
            }
            // 結果が一件に減った直後は、まだ末尾の送り位置で描かれている。
            loop {
                let result = h.get_by_label(&rows[0].1).rect();
                let above = h.get_by_label("すべての資料に戻る").rect();
                if result.top() >= above.bottom() && result.bottom() <= 762. {
                    break;
                }
                assert!(start.elapsed() < Duration::from_secs(20), "{result:?}");
                h.step();
            }
            click(&mut h, "すべての資料に戻る");
        }
        if label == "expanded" {
            // 隣の行を越えた所に挿入線が出る。Esc で順は変わらない。
            let below = rect.center().y < 400.;
            let neighbor = if below { index + 1 } else { index - 1 };
            let next = h.get_by_label(&rows[neighbor].1).rect();
            let gap = rect.center().lerp(next.center(), 1.5);
            let end = next.center() + vec2(0., if below { 18. } else { -18. });
            h.hover_at(at);
            h.step();
            h.drag_at(at);
            h.step();
            h.hover_at(end);
            h.run_steps(3);
            drain(&h);
            let dragging = h.render().unwrap();
            dragging.save(dir.join("gallery-drag.png")).unwrap();
            let x = gap.x as u32;
            let y = gap.y as u32;
            assert_ne!(image.get_pixel(x, y), dragging.get_pixel(x, y));
            let [r, g, b, _] = dragging.get_pixel(x, y).0;
            assert!(r > 170 && g < 90 && b < 80);
            key(&mut h, Key::Escape);
            h.drop_at(end);
            h.run_steps(4);
            assert_eq!(rect, h.get_by_label(title).rect());
            h.hover_at(pos2(2., 2.));
            key(&mut h, Key::F2);
            h.run_steps(4);
            drain(&h);
            h.get_by_label("名前");
            h.render()
                .unwrap()
                .save(dir.join("gallery-rename.png"))
                .unwrap();
            key(&mut h, Key::Escape);
            assert_eq!(rect, h.get_by_label(title).rect());
        }
    }
}

// 外部素材は使わず、8 kHz の単音を 0.1 秒だけ作る。
fn shelf_tone() -> Vec<u8> {
    let mut data = b"RIFF".to_vec();
    data.extend(836u32.to_le_bytes());
    data.extend(b"WAVEfmt ");
    data.extend(16u32.to_le_bytes());
    data.extend([1, 0, 1, 0]);
    data.extend(8000u32.to_le_bytes());
    data.extend(8000u32.to_le_bytes());
    data.extend([1, 0, 8, 0]);
    data.extend(b"data");
    data.extend(800u32.to_le_bytes());
    data.extend((0..800).map(|i| if i % 20 < 10 { 140u8 } else { 116 }));
    data
}

#[test]
fn references_mixed_shelf_png() {
    use theocore::shelf::Shelf;
    let dir = root();
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/references");
    fs::create_dir_all(&out).unwrap();
    let tone = shelf_tone();
    let title = "../音:短い響き?";
    let mut original = PathBuf::new();
    let mut metadata = Vec::new();
    for (i, (name, tool, ext, kind)) in [
        (title, "echo", "wav", ""),
        ("線の譜", "paper", "", "譜面"),
        ("下書き", "paper", "txt", ""),
        ("紙面", "paper", "pdf", ""),
        ("未対応の資料", "paper", "xyz", ""),
        ("読めない音", "echo", "wav", ""),
        ("長い文", "paper", "md", ""),
        ("先頭だけの音", "echo", "ogg", ""),
    ]
    .into_iter()
    .enumerate()
    {
        let id = format!("00000000-0000-0000-0000-{i:012}");
        let folder = dir.join(&id);
        fs::create_dir(&folder).unwrap();
        let memo = match i {
            0 => "短く鳴ってすぐに消える",
            1 => "線の間隔が広い",
            2 => "冒頭に余白がある",
            3 => "右下に小さな印がある",
            4 => "見出しが太い",
            _ => "",
        };
        let mut v = serde_json::json!({"id":id,"version":1,"title":name,"tool":tool,"memo":memo,"ext":ext,"size":0});
        if i == 1 {
            v["snapshot"] = serde_json::json!({"work":{"kind":kind},"nodes":[]});
        }
        if i == 6 {
            v["memo"] = serde_json::json!("行".repeat(50000));
            v["duration"] = serde_json::json!({});
        }
        if ext == "ogg" {
            let mut header = b"OggS\0\x02".to_vec();
            header.resize(26, 0);
            header.extend([1, 19]);
            header.extend(b"OpusHead\x01\x01");
            header.resize(47, 0);
            fs::write(folder.join("original.ogg"), &header).unwrap();
            v["size"] = serde_json::json!(header.len());
        }
        if ext == "wav" {
            let bytes = if i == 0 {
                tone.as_slice()
            } else {
                b"#!/bin/sh\n"
            };
            let path = folder.join("original.wav");
            fs::write(&path, bytes).unwrap();
            v["size"] = serde_json::json!(bytes.len());
            if i == 0 {
                original = path;
            }
        }
        let info = folder.join("clip.json");
        let bytes = serde_json::to_vec(&v).unwrap();
        fs::write(&info, &bytes).unwrap();
        metadata.push((info, bytes));
    }
    let mut h = picture_window(&super::compare::landscape());
    let local = root();
    let local_id = "00000000-0000-0000-0000-000000000001";
    fs::create_dir(local.join(local_id)).unwrap();
    let local_info = serde_json::json!({
        "id": local_id, "version": 1, "title": "メモ", "ext": "txt", "tool": storage::clips::TOOL
    });
    fs::write(
        local.join(local_id).join("clip.json"),
        serde_json::to_vec(&local_info).unwrap(),
    )
    .unwrap();
    let hidden_id = "00000000-0000-0000-0000-000000000002";
    let hidden = local.join(format!(".{hidden_id}.removed"));
    fs::create_dir(&hidden).unwrap();
    let hidden_info = serde_json::json!({
        "id": hidden_id, "version": 1, "title": "隠した文", "ext": "txt", "tool": "paper"
    });
    fs::write(
        hidden.join("clip.json"),
        serde_json::to_vec(&hidden_info).unwrap(),
    )
    .unwrap();
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .state
        .references
        .mixed_shelf(Shelf::open(&local, "test").unwrap());
    h.run_steps(5);
    h.get_by_label("メモ");
    assert!(h.query_by_label("ツール").is_none());
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .state
        .references
        .mixed_shelf(Shelf::open(&dir, "test").unwrap());
    h.run_steps(5);
    h.get_by_role(accesskit::Role::TextInput).focus();
    h.run_steps(3);
    h.event(Event::Text("pApEr".into()));
    h.run_steps(5);
    h.get_by_label("紙面");
    assert!(h.query_by_label(title).is_none());
    click(&mut h, "すべての資料に戻る");
    h.get_by_label(title);
    let capture = |h: &mut H, name: &str| {
        h.hover_at(pos2(2., 2.));
        h.run_steps(5);
        drain(h);
        h.render().unwrap().save(out.join(name)).unwrap();
    };
    let ready = |h: &mut H| {
        wait(h, |a| {
            a.doc.as_ref().unwrap().state.references.reading_ready()
        })
    };
    for (name, kind, memo) in [
        ("線の譜", "譜面", "線の間隔が広い"),
        ("下書き", "文章", "冒頭に余白がある"),
        ("紙面", "PDF", "右下に小さな印がある"),
        ("未対応の資料", "XYZ", "見出しが太い"),
    ] {
        scroll_click(&mut h, name);
        ready(&mut h);
        if kind == "譜面" {
            assert!(h.query_by_label(memo).is_none());
            click(&mut h, "中身を見る");
        }
        if kind == "文章" {
            // この棚には下書きの原文がない。
            h.get_by_label("読めません");
            assert!(h.query_by_label("文章　ここでは開けません").is_none());
        } else {
            h.get_by_label(&format!("{kind}　ここでは開けません"));
        }
        h.get_by_label(memo);
        assert!(h.query_by_label("いつものアプリで聴く").is_none());
        capture(&mut h, &format!("mixed-{kind}.png"));
    }
    scroll_click(&mut h, "長い文");
    ready(&mut h);
    click(&mut h, "次へ");
    capture(&mut h, "mixed-long.png");
    click(&mut h, "前へ");
    for name in ["先頭だけの音", "読めない音"] {
        scroll_click(&mut h, name);
        ready(&mut h);
        assert!(h.query_by_label("短く鳴ってすぐに消える").is_none());
        assert!(h.query_by_label("記録 0").is_none());
        // 音を読み終えると、開くボタンが出る。
        let start = Instant::now();
        while h.query_by_label("いつものアプリで聴く").is_none() {
            assert!(start.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(10));
            h.step();
        }
        click(&mut h, "いつものアプリで聴く");
        let start = Instant::now();
        let message =
            "音の形式を確認できません。棚はそのままです。保存したツールで音を確認してください。";
        while h.query_by_label(message).is_none() {
            assert!(start.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(10));
            h.step();
        }
        assert!(doc(&h).state.references.opened_audio().is_none());
        if name == "読めない音" {
            capture(&mut h, "mixed-error.png");
        }
    }
    scroll_click(&mut h, "Echo");
    assert!(h.query_by_label("紙面").is_none());
    h.get_by_label("すべての資料に戻る");
    capture(&mut h, "mixed-filter.png");
    click(&mut h, "すべての資料に戻る");
    h.get_by_label("紙面");
    scroll_click(&mut h, "Echo");
    scroll_click(&mut h, title);
    ready(&mut h);
    // 開いた資料の題は、棚から読み終えた次の描画で出る。
    let start = Instant::now();
    while h.query_by_label("いつものアプリで聴く").is_none()
        || !h
            .query_all_by_label(title)
            .any(|n| n.accesskit_node().role() != accesskit::Role::Button)
    {
        assert!(start.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(10));
        h.step();
    }
    let top = |label: &str| h.get_by_label(label).rect().top();
    let heading = h
        .query_all_by_label(title)
        .find(|n| n.accesskit_node().role() != accesskit::Role::Button)
        .unwrap();
    assert!(heading.rect().bottom() <= top("長さ　0.10 秒"));
    assert!(top("長さ　0.10 秒") < top("いつものアプリで聴く"));
    assert!(top("いつものアプリで聴く") < top("短く鳴ってすぐに消える"));
    assert!(h.query_by_label("音は作品には置けません").is_none());
    assert!(h.query_by_label("ここを残す").is_none());
    assert!(h.query_by_label("作品に置く").is_none());
    key(&mut h, Key::Enter);
    assert_eq!(doc(&h).editor.project().items(Kind::Reference).count(), 0);
    assert!(h.query_by_label("音は作品には置けません").is_none());
    click(&mut h, "いつものアプリで聴く");
    wait(&mut h, |a| {
        a.doc
            .as_ref()
            .unwrap()
            .state
            .references
            .opened_audio()
            .is_some()
    });
    let copy = doc(&h).state.references.opened_audio().unwrap();
    assert_eq!(copy.extension().unwrap(), "wav");
    assert!(!copy.starts_with(&dir));
    assert_eq!(fs::read(copy).unwrap(), tone);
    fs::write(copy, b"").unwrap();
    assert_eq!(fs::read(&original).unwrap(), tone);
    fs::remove_file(copy).unwrap();
    scroll_click(&mut h, "すべての資料に戻る");
    h.get_by_label("紙面");
    for (size, width) in [("wide", 1280.), ("narrow", 620.)] {
        h.set_size(vec2(width, 800.));
        h.run_steps(6);
        if size == "narrow" {
            click(&mut h, "資料と記録を探す");
            h.run_steps(15);
            h.get_by_label("Echo").scroll_to_me();
            h.run_steps(15);
            capture(&mut h, "mixed-tools-narrow.png");
            h.query_all_by_label(title)
                .find(|n| n.accesskit_node().role() == accesskit::Role::Button)
                .unwrap()
                .scroll_to_me();
            h.run_steps(15);
        }
        capture(&mut h, &format!("mixed-{size}.png"));
    }
    h.set_size(vec2(1280., 800.));
    h.run_steps(5);
    scroll_click(&mut h, "読めない音");
    ready(&mut h);
    h.get_by_label(title).scroll_to_me();
    h.run_steps(15);
    let start = h.get_by_label(title).rect().center();
    let end = start + vec2(360., 0.);
    h.hover_at(start);
    h.step();
    h.drag_at(start);
    h.step();
    h.hover_at(end);
    h.step();
    h.drop_at(end);
    h.run_steps(4);
    ready(&mut h);
    h.get_by_label("短く鳴ってすぐに消える");
    assert!(h.query_by_label("音は作品には置けません").is_none());
    assert_eq!(doc(&h).editor.project().items(Kind::Reference).count(), 0);
    for (path, bytes) in metadata {
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn references_shelf_text() {
    use theocore::shelf::Shelf;
    let dir = root();
    let first = "朝の空は白い。雲が漂う\n".repeat(60);
    let later = "昼の空は青い。風が吹く\n".repeat(60);
    let long = first.clone() + &later + &"夜の空。\n".repeat(80_000) + "鐘が鳴る。";
    let (sjis, _, _) = encoding_rs::SHIFT_JIS.encode("砂浜に足跡が残る。");
    for (i, (name, ext, bytes)) in [
        ("走り書き", "md", "# 水面に月が映る。".as_bytes()),
        ("海辺", "txt", sjis.as_ref()),
        ("空の記録", "txt", long.as_bytes()),
        ("結末", "txt", "鳥が戻ってくる。".as_bytes()),
    ]
    .into_iter()
    .enumerate()
    {
        let id = format!("00000000-0000-0000-0000-{i:012}");
        let folder = dir.join(&id);
        fs::create_dir(&folder).unwrap();
        let mut info = serde_json::json!({
            "id":id, "version":1, "title":name, "tool":"paper", "ext":ext, "size":bytes.len()
        });
        if name == "結末" {
            info["spoiler"] = serde_json::json!(false);
            info["memo"] = serde_json::json!("最後の羽音");
        }
        fs::write(folder.join(format!("original.{ext}")), bytes).unwrap();
        fs::write(folder.join("clip.json"), serde_json::to_vec(&info).unwrap()).unwrap();
    }
    let mut h = picture_window(&super::compare::landscape());
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .state
        .references
        .mixed_shelf(Shelf::open(&dir, "test").unwrap());
    h.run_steps(5);
    let open = |h: &mut H, name: &str| {
        scroll_click(h, name);
        wait(h, |a| {
            a.doc.as_ref().unwrap().state.references.reading_ready()
        });
        assert!(h.query_by_label("文章　ここでは開けません").is_none());
    };
    open(&mut h, "走り書き");
    h.get_by_label("# 水面に月が映る。");
    open(&mut h, "海辺");
    h.get_by_label("砂浜に足跡が残る。");
    open(&mut h, "空の記録");
    let rect = h.get_by_label(first.trim_end()).rect();
    let (laid_out, total) = doc(&h).state.references.text_chunks();
    assert!(laid_out > 0 && laid_out < total);
    assert!(h.query_by_label(later.trim_end()).is_none());
    h.hover_at(rect.left_top() + vec2(10., 10.));
    for _ in 0..20 {
        if h.query_by_label(later.trim_end()).is_some() {
            break;
        }
        h.event(Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            delta: vec2(0., -160.),
            modifiers: Modifiers::NONE,
        });
        h.run_steps(5);
    }
    h.get_by_label(later.trim_end());
    // 終わりへ一度に送る。
    for _ in 0..4000 {
        if h.query_by_label_contains("鐘が鳴る。").is_some() {
            break;
        }
        h.event(Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            delta: vec2(0., -1e7),
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    h.get_by_label_contains("鐘が鳴る。");
    open(&mut h, "結末");
    assert!(h.query_by_label("最後の羽音").is_none());
    assert!(h.query_by_label("鳥が戻ってくる。").is_none());
    click(&mut h, "中身を見る");
    h.get_by_label("最後の羽音");
    h.get_by_label("鳥が戻ってくる。");
}

fn song_input(h: &mut H, path: &std::path::Path) {
    h.hover_at(pos2(440., 300.));
    h.step();
    h.event(Event::Paste(path.to_string_lossy().into_owned()));
    h.step();
    wait(h, |a| a.doc.as_ref().unwrap().state.references.song_ready());
}

#[test]
fn references_shelf_song_keeps_unfinished_words_when_switching_songs() {
    let mut h = ready();
    let mut other = theo_core::Editor::new(Project::new("別の作品".into(), 64, 64).unwrap());
    let mut songs = std::collections::BTreeMap::new();
    for (name, sample) in [("短い波", 101), ("小さな波", 102)] {
        let mut data = shelf_tone();
        data[44] = sample;
        let path = root().join(format!("{name}.wav"));
        fs::write(&path, data).unwrap();
        let id = storage::clips::song::import(&mut other, &path, |_, _| true).unwrap();
        songs.insert(name, id);
    }
    key(&mut h, Key::Num2);
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .state
        .references
        .mixed_shelf(storage::clips::open_shelf().unwrap());
    h.step();
    let choose = |h: &mut H, name: &str| {
        let item = other.project().item(songs[name]).unwrap();
        let clip = storage::clips::song::clip(item).unwrap();
        reveal(h, name, Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.)));
        click(h, name);
        wait(h, |a| {
            a.doc
                .as_ref()
                .unwrap()
                .state
                .references
                .shelf_song_ready(clip)
        });
        assert!(!doc(h).state.references.song_playing());
    };
    choose(&mut h, "短い波");
    click(&mut h, "曲の波形");
    let output = doc(&h).state.references.song_output();
    wait(&mut h, |_| output.status().playing);
    click(&mut h, "曲を止める");
    wait(&mut h, |_| !output.status().playing);
    let paused = output.status().position;
    assert!(paused > 0);
    key(&mut h, Key::I);
    h.get_by_label("浮かんだ画").focus();
    h.step();
    h.event(Event::Text("細い光".into()));
    h.step();
    choose(&mut h, "小さな波");
    assert!(h.query_by_label("浮かんだ画").is_none());
    choose(&mut h, "短い波");
    click(&mut h, "曲を続ける");
    wait(&mut h, |_| output.status().playing);
    assert!(doc(&h).state.references.song_playing());
    assert_eq!(output.status().position, paused);
    assert_eq!(doc(&h).editor.project().items(Kind::Reference).count(), 0);
    click(&mut h, "残す");
    let p = doc(&h).editor.project();
    assert_eq!(p.items(Kind::Reference).count(), 1);
    let note = p.items(Kind::Note).next().unwrap();
    assert!(matches!(note.values.get("memo"), Some(Value::Text(v)) if v == "細い光"));
    assert!(matches!(note.values.get("end"), Some(Value::Time(t)) if t.seconds() == 0.1));
}

struct WordsOnly(String);
impl theo_assist::Provider for WordsOnly {
    fn run(
        &self,
        request: &theo_assist::Request,
        archive: &std::path::Path,
        cancel: &std::sync::atomic::AtomicBool,
        notify: &mut dyn FnMut(theo_assist::Progress),
    ) -> Result<theo_assist::Answer, theo_assist::Failure> {
        assert_eq!(request.prompt(), self.0);
        assert!(request.images().is_empty());
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(()).unwrap();
        theo_assist::Provider::run(
            &super::compare_ask_flow::Fake(rx, true),
            request,
            archive,
            cancel,
            notify,
        )
    }
}

// 曲から描き、言葉だけで頼んだ案の一部を採って、開き直して聴く。
#[test]
fn references_song_replay_range_png() {
    let mut clean = Project::new("夕暮れ".into(), 320, 200).unwrap();
    clean.white = true;
    let mut h = picture_window(&clean);
    h.set_size(vec2(1040., 690.));
    h.step();
    let path = root().join("波の間.wav");
    let mut wav = shelf_tone();
    let n = 32000u32;
    wav[4..8].copy_from_slice(&(n + 36).to_le_bytes());
    wav[40..44].copy_from_slice(&n.to_le_bytes());
    wav.truncate(44);
    wav.extend((0..n).map(|j| {
        let t = j as f32 / 8000.;
        (128. + 95. * (t * 1300.).sin() * (t * 4.).sin().abs() * (0.7 + 0.3 * (t * 16.).cos()))
            as u8
    }));
    fs::write(&path, wav).unwrap();
    song_input(&mut h, &path);
    assert!(!doc(&h).state.references.song_playing());
    let wave = h.get_by_label("曲の波形").rect();
    let a = pos2(wave.left() + wave.width() * 0.25, wave.center().y);
    let b = pos2(wave.left() + wave.width() * 0.75, wave.center().y);
    h.hover_at(a);
    h.step();
    h.drag_at(a);
    h.step();
    h.hover_at(b);
    h.step();
    h.drop_at(b);
    h.step();
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.song_loop() == Some(8000..24000)
    });

    h.get_by_label("浮かんだ画").focus();
    h.step();
    h.event(Event::Text("波の向こうに白い線".into()));
    h.step();
    key(&mut h, Key::Enter);
    let note = doc(&h)
        .editor
        .project()
        .items(Kind::Note)
        .next()
        .unwrap()
        .clone();
    assert!(matches!(note.values.get("memo"),Some(Value::Text(t)) if t=="波の向こうに白い線"));
    assert!(!note.values.contains_key("category"));
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().items(Kind::Note).count(), 0);
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.step();
    assert_eq!(doc(&h).editor.project().item(note.id).unwrap(), &note);
    key(&mut h, Key::Num2);
    let output = doc(&h).state.references.song_output();
    assert!(output.status().playing);
    stroke(&mut h);
    assert!(output.status().playing);
    assert_eq!(doc(&h).editor.project().layers()[0].pixel(160, 100)[3], 255);

    // 資料が一件もない絵で、同じ言葉を直接書いた依頼と全文を比べる。
    let words = "夕方の光を少し淡くして";
    let expected = theo_assist::Draft::new(
        &clean,
        clean.selected_stage(),
        &[clean.layers()[0].uid()].into_iter().collect(),
        theo_core::Grant {
            origin: theo_core::Origin::Ai,
            scope: None,
            fixed: clean.fixed(),
            direct: false,
        },
        format!("{words}\n波の向こうに白い線"),
    )
    .unwrap()
    .prepare()
    .unwrap();
    let ask = &mut h.state_mut().doc.as_mut().unwrap().state.compare.ask;
    ask.fake = Some(Box::new(WordsOnly(expected.prompt().to_owned())));
    ask.words = words.into();
    click(&mut h, "AIに頼む");
    click(&mut h, "波の向こうに白い線");
    h.get_by_label("送る言葉");
    click(&mut h, "この言葉を外す");
    h.step();
    assert!(h.query_by_label("送る言葉").is_none());
    click(&mut h, "波の向こうに白い線");
    click(&mut h, "送る文を読む");
    h.get_by_label(expected.prompt());
    click(&mut h, "送る文を読む");
    click(&mut h, "Codex に頼む");
    wait(&mut h, |a| {
        a.doc
            .as_ref()
            .unwrap()
            .editor
            .project()
            .items(Kind::Variant)
            .next()
            .is_some()
    });
    wait(&mut h, |a| {
        a.doc
            .as_ref()
            .unwrap()
            .state
            .compare
            .ask
            .history_thumbnail_ready()
    });
    click(&mut h, "現在の作品と並べる");
    click(&mut h, "レイヤー1　不透明度 60%");
    wait(&mut h, |a| a.doc.as_ref().unwrap().state.compare.ready());
    click(&mut h, "選択した変更を採用");
    let layer = &doc(&h).editor.project().layers()[0];
    assert_eq!(layer.opacity, 153);
    assert!(layer.visible);
    h.state_mut().doc.as_mut().unwrap().write(Mode::Save);
    wait(&mut h, |a| !a.doc.as_ref().unwrap().waiting());
    let dir = doc(&h).path.clone();
    h.state_mut().leave(Exit::Home);
    wait(&mut h, |a| a.doc.is_none() && !output.status().playing);
    drop(output);
    h.state_mut().open(dir);
    h.step();
    if doc(&h).screen_id() != "references" {
        key(&mut h, Key::Num2);
    }
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.song_ready()
    });
    assert!(!doc(&h).state.references.song_playing());
    assert_eq!(doc(&h).editor.project().item(note.id).unwrap(), &note);
    let layer = &doc(&h).editor.project().layers()[0];
    assert_eq!(layer.opacity, 153);
    assert!(layer.visible);
    assert_eq!(layer.pixel(160, 100)[3], 255);
    click(&mut h, "0:01.0 – 0:03.0　波の向こうに白い線");
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.song_loop() == Some(8000..24000)
    });
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .state
        .references
        .pose_shelf(Ok(storage::clips::Listing {
            items: vec![],
            unreadable: vec![],
        }));
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/references");
    fs::create_dir_all(&out).unwrap();
    for (size, width) in [("wide", 1040.), ("narrow", 540.)] {
        h.set_size(vec2(width, 690.));
        h.hover_at(pos2(2., 2.));
        h.step();
        if size == "narrow" {
            let title = h.get_by_label("夕暮れ").rect();
            assert!(title.right() <= width);
            click(&mut h, "夕暮れ");
            let past = h.get_by_label("前の形").rect();
            assert!(past.left() >= 0. && past.right() <= width && past.bottom() <= 690.);
            key(&mut h, Key::Escape);
        }
        for label in ["曲の波形", "曲を止める", "残す", "浮かんだ画"] {
            let rect = h.get_by_label(label).rect();
            assert!(
                rect.left() >= 0. && rect.right() <= width && rect.bottom() <= 690.,
                "{label} {rect:?}"
            );
        }
        assert!(h.query_by_label("音は作品には置けません").is_none());
        {
            drain(&h);
            h.render()
                .unwrap()
                .save(out.join(format!("song-{size}.png")))
                .unwrap();
        }
    }
    click(&mut h, "曲を止める");
    wait(&mut h, |a| {
        !a.doc.as_ref().unwrap().state.references.song_playing()
    });
    click(&mut h, "夕暮れ");
    click(&mut h, "前の形");
    assert_eq!(doc(&h).screen_id(), "past");
}

#[test]
fn references_song_unsupported_and_missing_keep_words() {
    let mut h = ready();
    key(&mut h, Key::Num2);

    let path = root().join("短い音.ogg");
    fs::write(&path, include_bytes!("../../../../song/fixtures/wave.opus")).unwrap();
    song_input(&mut h, &path);
    h.get_by_label("いつものアプリで聴く");
    let wave = h.get_by_label("曲の波形").rect();
    let a = wave.left_center() + vec2(wave.width() * 0.04, 0.);
    let b = wave.left_center() + vec2(wave.width() * 0.16, 0.);
    h.hover_at(a);
    h.step();
    h.drag_at(a);
    h.step();
    h.hover_at(b);
    h.step();
    h.drop_at(b);
    h.step();
    h.get_by_label("浮かんだ画").focus();
    h.step();
    h.event(Event::Text("点がひとつ".into()));
    h.step();
    click(&mut h, "残す");
    let saved = doc(&h)
        .editor
        .project()
        .items(Kind::Note)
        .next()
        .unwrap()
        .clone();
    assert!(matches!(saved.values.get("start"),Some(Value::Time(v)) if v.seconds()==0.02));
    assert!(matches!(saved.values.get("end"),Some(Value::Time(v)) if v.seconds()==0.08));
    assert!(matches!(saved.values.get("memo"),Some(Value::Text(v)) if v=="点がひとつ"));
    let dir = doc(&h).path.clone();
    let item = doc(&h)
        .editor
        .project()
        .items(Kind::Reference)
        .next()
        .unwrap();
    let id = storage::clips::song::clip(item).unwrap().to_owned();
    h.state_mut().doc.as_mut().unwrap().write(Mode::Save);
    wait(&mut h, |a| !a.doc.as_ref().unwrap().waiting());
    h.state_mut().leave(Exit::Home);
    wait(&mut h, |a| a.doc.is_none());
    let file = storage::clips::staging()
        .unwrap()
        .parent()
        .unwrap()
        .join("clips")
        .join(id)
        .join("original.ogg");
    fs::remove_file(&file).unwrap();
    h.state_mut().open(dir);
    h.step();
    if doc(&h).screen_id() != "references" {
        key(&mut h, Key::Num2);
    }
    let start = Instant::now();
    while h.query_by_label("原本を読み込めません").is_none() {
        assert!(start.elapsed() < Duration::from_secs(20));
        h.step();
    }
    assert_eq!(doc(&h).editor.project().item(saved.id).unwrap(), &saved);
    h.get_by_label("同じ曲を選び直す");
    song_input(&mut h, &path);
    assert!(file.is_file());
    h.get_by_label("いつものアプリで聴く");
    assert_eq!(doc(&h).editor.project().items(Kind::Reference).count(), 1);
    assert_eq!(doc(&h).editor.project().item(saved.id).unwrap(), &saved);
    key(&mut h, Key::Num2);
    assert_eq!(doc(&h).screen_id(), "canvas");
}

fn start_drawing_song(h: &mut H, repeat: bool) -> std::sync::Arc<theo_song::Player> {
    let path = root().join("夜明けの海に光の筋が浮かんで消えるまでの長い響き.wav");
    fs::write(&path, shelf_tone()).unwrap();
    song_input(h, &path);
    assert!(h.query_by_label("曲を閉じる").is_none());
    if repeat {
        let wave = h.get_by_label("曲の波形").rect();
        let a = wave.center() - vec2(wave.width() * 0.25, 0.);
        let b = wave.center() + vec2(wave.width() * 0.25, 0.);
        h.hover_at(a);
        h.step();
        h.drag_at(a);
        h.step();
        h.hover_at(b);
        h.step();
        h.drop_at(b);
        h.step();
    } else {
        click(h, "曲の波形");
    }
    let output = doc(h).state.references.song_output();
    wait(h, |_| output.status().playing);
    assert!(output.status().position > 0);
    key(h, Key::Num2);
    assert_eq!(doc(h).screen_id(), "canvas");
    output
}

fn capture_song_bar(h: &mut H, size: &str) {
    h.hover_at(pos2(2., 2.));
    h.step();
    drain(h);
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/references");
    fs::create_dir_all(&dir).unwrap();
    h.render()
        .unwrap()
        .save(dir.join(format!("drawing-song-{size}.png")))
        .unwrap();
}

#[test]
fn references_song_draw_and_listen_png() {
    let mut p = Project::new("夕暮れ".into(), 320, 200).unwrap();
    p.white = true;
    let mut h = picture_window(&p);
    h.set_size(vec2(1040., 690.));
    h.step();
    let output = start_drawing_song(&mut h, false);
    let view = |h: &H| {
        let d = doc(h);
        let w = &d.editor.project().workspace;
        (d.rect, w.zoom, w.pan, d.selection())
    };
    let before = view(&h);
    assert_eq!(doc(&h).editor.project().layers()[0].pixel(160, 100)[3], 0);
    stroke(&mut h);
    assert!(output.status().playing);
    assert_eq!(doc(&h).editor.project().layers()[0].pixel(160, 100)[3], 255);
    let revision = doc(&h).editor.project().revision;
    capture_song_bar(&mut h, "wide");
    let start = h.get_by_label("曲の再生位置").rect().left_center() + vec2(1., 0.);
    h.hover_at(start);
    h.step();
    h.drag_at(start);
    h.step();
    h.drop_at(start);
    h.step();
    wait(&mut h, |_| {
        output.status().position == 0 && output.status().playing
    });
    click(&mut h, "曲を止める");
    wait(&mut h, |_| !output.status().playing);
    click(&mut h, "曲を続ける");
    wait(&mut h, |_| output.status().playing);
    key(&mut h, Key::Space);
    assert!(doc(&h).state.playing && output.status().playing);
    assert_eq!(output.status().position, 0);
    key(&mut h, Key::Space);
    click(&mut h, "曲を閉じる");
    wait(&mut h, |_| !output.status().playing);
    assert!(h.query_by_label("曲を閉じる").is_none());
    assert_eq!(view(&h), before);
    assert_eq!(doc(&h).editor.project().revision, revision);
    assert_eq!(doc(&h).editor.project().layers()[0].pixel(160, 100)[3], 255);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers()[0].pixel(160, 100)[3], 0);
}

#[test]
fn references_song_bar_narrow_png() {
    let mut h = picture_window(&Project::new("夕暮れ".into(), 160, 100).unwrap());
    let output = start_drawing_song(&mut h, true);
    assert!(output.repeat_range().is_some());
    h.set_size(vec2(540., 600.));
    h.step();
    capture_song_bar(&mut h, "narrow");
    let mut right = 0.;
    for name in ["曲を止める", "資料の曲へ戻る", "曲の再生位置", "曲を閉じる"]
    {
        let r = h.get_by_label(name).rect();
        assert!(
            r.left() >= right && r.width() > 20. && r.right() <= 540. && r.bottom() <= 600.,
            "{name} {r:?}"
        );
        right = r.right();
    }
    let pos = output.status().position;
    click(&mut h, "資料の曲へ戻る");
    h.get_by_label("曲の波形");
    assert_eq!(output.status().position, pos);
    assert!(output.status().playing);
}

#[test]
fn references_song_stops_when_switching_projects() {
    let mut h = ready();
    key(&mut h, Key::Num2);
    let output = start_drawing_song(&mut h, false);
    let dir = root().join("朝");
    storage::Writer::new(dir.clone())
        .submit(&Project::new("朝".into(), 160, 100).unwrap(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    h.state_mut().open(dir.clone());
    wait(&mut h, |a| {
        a.doc.as_ref().is_some_and(|d| d.path == dir) && !output.status().playing
    });
    assert!(h.query_by_label("曲を閉じる").is_none());
}

#[test]
fn references_song_unknown_length_keeps_words_without_inventing_times() {
    let mut h = ready();
    key(&mut h, Key::Num2);
    let path = root().join("短い音.wav");
    let mut data = shelf_tone();
    data[20..22].copy_from_slice(&0x0055u16.to_le_bytes());
    fs::write(&path, data).unwrap();
    song_input(&mut h, &path);
    h.get_by_label("いつものアプリで聴く");
    h.get_by_label("浮かんだ画").focus();
    h.step();
    h.event(Event::Ime(ImeEvent::Preedit {
        text: "てん".into(),
        active_range_chars: None,
    }));
    h.step();
    h.event(Event::Ime(ImeEvent::Commit("点".into())));
    key(&mut h, Key::Enter);
    assert_eq!(doc(&h).editor.project().items(Kind::Note).count(), 0);
    click(&mut h, "残す");
    let n = doc(&h).editor.project().items(Kind::Note).next().unwrap();
    assert!(matches!(n.values.get("memo"),Some(Value::Text(v)) if v=="点"));
    assert!(!n.values.contains_key("start") && !n.values.contains_key("end"));
}
#[test]
fn song_dropped_on_the_picture_plays_beside_it() {
    let mut h = ready();
    let before = doc(&h).rect;
    let path = root().join("絵の横の波.wav");
    let mut tone = shelf_tone();
    tone[44] = 104;
    fs::write(&path, tone).unwrap();
    h.hover_at(before.center());
    h.step();
    h.input_mut()
        .dropped_files
        .push(Arc::new(incoming::Pasted(path)));
    h.step();
    wait(&mut h, |a| {
        a.doc.as_ref().unwrap().state.references.song_ready()
    });
    assert_eq!(doc(&h).screen_id(), "canvas");
    assert_eq!(doc(&h).rect, before);
    h.run_steps(3);
    click(&mut h, "曲の波形");
    let player = doc(&h).state.references.song_output();
    wait(&mut h, |_| player.status().playing);
    // 範囲を選び、「残す」までを送らずに見て押せる。
    let wave = h.get_by_label("曲の波形").rect();
    h.drag_at(wave.lerp_inside(vec2(0.3, 0.5)));
    h.step();
    h.hover_at(wave.lerp_inside(vec2(0.7, 0.5)));
    h.step();
    h.drop_at(wave.lerp_inside(vec2(0.7, 0.5)));
    h.run_steps(3);
    let keep = h.get_by_label("残す").rect();
    let add = h.get_by_label("資料を追加").rect();
    assert!(add.top() > keep.bottom(), "{keep:?} {add:?}");
    // 聴いたまま描ける。
    stroke(&mut h);
    assert!(player.status().playing);
    assert!(doc(&h).editor.project().sample(160, 100).is_some());
    // レイヤーへ戻ると、設定の高さも戻る。
    let low = h.get_by_label("レイヤー").rect().top();
    // 欄の名前は、押した場所と離した場所で選ばれる。
    let tab = h.get_by_label("レイヤー").rect().center();
    h.hover_at(tab);
    h.step();
    h.drag_at(tab);
    h.step();
    h.drop_at(tab);
    h.run_steps(5);
    assert!(h.query_by_label("資料を追加").is_none());
    assert!(h.get_by_label("レイヤー").rect().top() > low + 20.);
}
#[test]
fn references_song_keys_save_adjusted_range_without_words() {
    let mut h = ready();
    key(&mut h, Key::Num2);
    let path = root().join("細い波.wav");
    fs::write(&path, shelf_tone()).unwrap();
    song_input(&mut h, &path);
    click(&mut h, "曲の波形");
    let player = doc(&h).state.references.song_output();
    wait(&mut h, |_| player.status().playing);
    h.step();
    key(&mut h, Key::Space);
    wait(&mut h, |_| !player.status().playing);
    h.step();
    key(&mut h, Key::O);
    key(&mut h, Key::ArrowLeft);
    click(&mut h, "残す");
    let n = doc(&h).editor.project().items(Kind::Note).next().unwrap();
    assert!(matches!(n.values.get("end"),Some(Value::Time(t)) if (t.seconds()-0.049).abs()<1e-6));
    assert!(matches!(n.values.get("memo"),Some(Value::Text(v)) if v.is_empty()));
}

#[test]
fn references_song_overlapping_marks_recall_each_range_and_keep_inline_edit() {
    let mut h = ready();
    key(&mut h, Key::Num2);
    let path = root().join("重なる波.wav");
    // 同じ中身の曲は棚で記録を共有するので、ほかの試験と違う音にする。
    let mut tone = shelf_tone();
    tone[44] = 103;
    fs::write(&path, tone).unwrap();
    song_input(&mut h, &path);
    click(&mut h, "曲の波形");
    let player = doc(&h).state.references.song_output();
    wait(&mut h, |_| player.status().playing);
    h.step();
    key(&mut h, Key::I);
    click(&mut h, "残す");
    click(&mut h, "言葉を直す");
    h.step();
    h.event(Event::Text("青".into()));
    h.step();
    key(&mut h, Key::Enter);
    key(&mut h, Key::ArrowRight);
    h.get_by_label("浮かんだ画").focus();
    h.step();
    h.event(Event::Text("白".into()));
    h.step();
    click(&mut h, "残す");
    let first = h.get_by_label("0:00.1　青").rect();
    let second = h.get_by_label("0:00.1　白").rect();
    assert!(!first.intersects(second));
    // 始まりは押した時の再生位置なので、混んだPCでは少し後ろになる。残した記録と比べる。
    let start = |words: &str| {
        let p = doc(&h).editor.project();
        let note = p
            .items(Kind::Note)
            .find(|n| n.values.get("memo") == Some(&Value::Text(words.into())))
            .unwrap();
        let Some(Value::Time(t)) = note.values.get("start") else {
            panic!("{words}");
        };
        (t.seconds() * 8000.).round() as u64
    };
    let starts = [start("青"), start("白")];
    assert_ne!(starts[0], starts[1]);
    for (name, start) in ["0:00.1　青", "0:00.1　白"].into_iter().zip(starts) {
        click(&mut h, name);
        wait(&mut h, |a| {
            a.doc.as_ref().unwrap().state.references.song_loop() == Some(start..800)
        });
    }
}

#[test]
fn references_three_cels_sampling_and_export_png() {
    let mut p = Project::new("夕暮れ".into(), 320, 200).unwrap();
    p.white = true;
    let mut h = picture_window(&p);
    pasted(&mut h);
    key(&mut h, Key::Escape);
    let canvas = doc(&h).rect;
    let visible = |h: &H| {
        let r = doc(h).state.references.side_rect.expect("資料の絵");
        assert!(r.width() > 80. && r.height() > 40., "{r:?}");
        assert_eq!(doc(h).rect, canvas);
        assert!(r.left() >= canvas.right());
        r
    };
    click(&mut h, "資料");
    visible(&h);
    click(&mut h, "レイヤー");
    key(&mut h, Key::B);
    drawing::drag(&mut h, vec2(-70., 50.), vec2(70., 50.));
    visible(&h);
    for n in 0..3 {
        if n > 0 {
            click(&mut h, "次のコマ");
            visible(&h);
        }
        click(&mut h, "追加するレイヤーを選ぶ");
        visible(&h);
        click(&mut h, "このコマだけ描く");
        assert_eq!(doc(&h).editor.project().layers().len(), n + 2);
        let r = visible(&h);
        assert!(r.bottom() < h.get_by_label("追加するレイヤーを選ぶ").rect().top());
    }
    click(&mut h, "色を選ぶ");
    visible(&h);
    key(&mut h, Key::I);
    drawing::drag(&mut h, Vec2::ZERO, Vec2::ZERO);
    assert_eq!(doc(&h).editor.project().workspace.brush.color, [255; 3]);
    key(&mut h, Key::I);
    drawing::drag(&mut h, vec2(0., 50.), vec2(0., 50.));
    assert_eq!(doc(&h).editor.project().workspace.brush.color, [0; 3]);
    visible(&h);
    key(&mut h, Key::B);
    drawing::drag(&mut h, vec2(-48., 0.), vec2(48., 0.));
    let p = doc(&h).editor.project();
    assert!(!p.layers()[3].tiles().is_empty());
    let expected = render::Renderer::new()
        .unwrap()
        .frame_at(p, p.selected_stage(), p.workspace.time.into())
        .unwrap();
    visible(&h);
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/reference-beside");
    fs::create_dir_all(&dir).unwrap();
    h.hover_at(pos2(10., 10.));
    h.step();
    drain(&h);
    h.render().unwrap().save(dir.join("1280x800.png")).unwrap();
    click(&mut h, "書き出す");
    assert!(!doc(&h).export.bounds.unwrap().intersects(visible(&h)));
    click(&mut h, "一枚");
    click(&mut h, "書き出す");
    visible(&h);
    wait(&mut h, |s| {
        let d = s.doc.as_ref().unwrap();
        assert!(d.state.references.side_rect.is_some());
        d.export.label() == "書き出し完了"
    });
    visible(&h);
    let png = image::open(exported_still(&doc(&h).path))
        .unwrap()
        .into_rgba8();
    assert!(png.into_raw() == expected);
}

struct ProcessReply(Arc<image::RgbaImage>);

impl theo_assist::Provider for ProcessReply {
    fn run(
        &self,
        request: &theo_assist::Request,
        archive: &std::path::Path,
        _: &std::sync::atomic::AtomicBool,
        _: &mut dyn FnMut(theo_assist::Progress),
    ) -> Result<theo_assist::Answer, theo_assist::Failure> {
        assert!(request.prompt().contains("作り方を推測"));
        assert_eq!(request.images().len(), 1);
        let frame = image::load_from_memory(&request.images()[0])
            .unwrap()
            .into_rgba8();
        assert_eq!(frame.dimensions(), (64, 48));
        assert_eq!(&frame, self.0.as_ref());
        // 背景や光も試せるよう、選んだ物だけでなくキャンバス全体を渡す。
        assert!(request.marks().values().any(|id| id.0 == Kind::Stage));
        let layer = request
            .marks()
            .iter()
            .find(|(_, id)| id.0 == Kind::Layer)
            .unwrap()
            .0;
        let answer = theo_assist::Answer {
            thread: None,
            text: serde_json::json!({"edits":[
                {"op":"set","target":layer,"field":"visible","seconds":null,
                    "value":["輪郭を隠す","境目が淡い","線を隠した","","false"]},
                {"op":"set","target":layer,"field":"edits","seconds":null,
                    "value":["影を薄くする","影が淡い","光を重ねたらしい","不透明度を下げる",serde_json::json!([
                        {"op":"set","target":layer,"field":"opacity","value":153,"seconds":null},
                        {"op":"set","target":layer,"field":"name","value":"影","seconds":null},
                        {"op":"add","target":layer,"field":"Effect","value":"モノクロ","seconds":null},
                        {"op":"add","target":layer,"field":"Text","value":"{\"text\":\"光\"}","seconds":null}
                    ]).to_string()]},
                {"op":"set","target":layer,"field":"","seconds":null,
                    "value":["波を散らす","波が不規則","粒を散らした","",""]}
            ]})
            .to_string(),
        };
        fs::write(archive, serde_json::to_vec(&answer).unwrap())?;
        Ok(answer)
    }
}

#[test]
fn reference_steps_skip_to_shadow_compare_undo_reopen_and_export_png() {
    let mut p = Project::new("夕暮れ".into(), 320, 200).unwrap();
    p.white = true;
    let mut h = picture_window(&p);
    let movie = root().join("色面.mp4");
    fs::write(&movie, include_bytes!("../../../../media/fixtures/gap.mp4")).unwrap();
    add_path(&mut h, &movie);
    click(&mut h, "作品に戻る");
    key(&mut h, Key::B);
    drawing::drag(&mut h, vec2(-50., 0.), vec2(50., 0.));
    assert!(!doc(&h).editor.project().layers()[0].tiles().is_empty());
    key(&mut h, Key::Num2);
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().state.references.loaded()
    });
    click(&mut h, "次のコマ");
    at(&mut h, 0.1);
    wait(&mut h, |s| {
        let d = s.doc.as_ref().unwrap();
        d.state
            .references
            .preview_pixels(d.editor.project())
            .is_some()
    });
    let frame = doc(&h)
        .state
        .references
        .preview_pixels(doc(&h).editor.project())
        .unwrap()
        .clone();
    h.state_mut().doc.as_mut().unwrap().state.compare.ask.fake =
        Some(Box::new(ProcessReply(frame)));
    click(&mut h, "AIに頼む");
    scroll_click(&mut h, "今の資料の絵を添える");
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .unwrap()
            .state
            .compare
            .ask
            .confirmed_picture()
            == Some(true)
    });
    scroll_click(&mut h, "作り方を手順ごとに聞く");
    assert!(include_str!("../../../../../docs/Screen-Words.md").contains("作り方を手順ごとに聞く"));
    scroll_click(&mut h, "Codex に頼む");
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .unwrap()
            .state
            .compare
            .ask
            .answer
            .contains("波を散らす")
    });
    assert_eq!(doc(&h).editor.project().items(Kind::Variant).count(), 0);
    // 送る範囲は、送る物の欄にも「キャンバス全体」と出る。
    assert!(doc(&h).state.compare.ask.whole);
    click(&mut h, "3　波を散らす");
    assert!(h.query_by_label("この手順で案を作る").is_none());
    h.get_by_label("このアプリでは作れません");
    click(&mut h, "2　影を薄くする");
    h.get_by_label("影が淡い");
    h.get_by_label("光を重ねたらしい");
    assert!(h.query_by_label("Codex に頼む").is_none());
    for label in [
        "代わりの操作　不透明度を下げる",
        "この手順で案を作る",
        "別のやり方を聞く",
    ] {
        h.get_by_label(label);
        assert!(
            include_str!("../../../../../docs/Screen-Words.md")
                .contains(label.split('　').next().unwrap()),
            "{label}"
        );
    }
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/reference-steps");
    fs::create_dir_all(&dir).unwrap();
    for (w, height) in [(860., 600.), (1280., 800.)] {
        h.set_size(vec2(w, height));
        h.hover_at(pos2(2., 2.));
        h.run_steps(3);
        let bounds = Rect::from_min_size(Pos2::ZERO, vec2(w, height));
        settle(&mut h, "この手順で案を作る", bounds, |h| {
            h.get_by_label("この手順で案を作る").rect()
        });
        assert!(bounds.contains_rect(h.get_by_label("別のやり方を聞く").rect()));
        drain(&h);
        h.render()
            .unwrap()
            .save(dir.join(format!("{w}x{height}.png")))
            .unwrap();
    }
    click(&mut h, "この手順で案を作る");
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, 255);
    assert_eq!(doc(&h).editor.project().items(Kind::Variant).count(), 1);
    assert_eq!(doc(&h).editor.project().layers().len(), 1);
    click(&mut h, "現在の作品と並べる");
    wait(&mut h, |s| s.doc.as_ref().unwrap().state.compare.ready());
    click(&mut h, "すべて採用");
    let layer = &doc(&h).editor.project().layers()[0];
    assert!(layer.visible);
    assert_eq!(layer.opacity, 153);
    assert_eq!(layer.name, "影");
    assert_eq!(doc(&h).editor.project().layers().len(), 2);
    assert_eq!(
        doc(&h)
            .editor
            .project()
            .items(Kind::EffectUse)
            .next()
            .unwrap()
            .link("layer"),
        Some(layer.uid())
    );
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers().len(), 1);
    assert_eq!(
        doc(&h).editor.project().layers()[0].name,
        p.layers()[0].name
    );
    assert_eq!(doc(&h).editor.project().items(Kind::EffectUse).count(), 0);
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, 255);
    ctrl(&mut h, Key::Y);
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, 153);
    click(&mut h, "作品に戻る");
    ctrl(&mut h, Key::S);
    idle(&mut h);
    let path = doc(&h).path.clone();
    h.state_mut().leave(Exit::Home);
    wait(&mut h, |s| s.doc.is_none());
    h.state_mut().open(path);
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .is_some_and(|d| d.state.compare.ask.answer.contains("影を薄くする"))
    });
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, 153);
    click(&mut h, "AIに頼む");
    assert_eq!(doc(&h).editor.project().layers().len(), 2);
    assert_eq!(doc(&h).editor.project().items(Kind::EffectUse).count(), 1);
    // 今の絵で試せる最初の手順が、開いて待っている。
    h.get_by_label("この手順で案を作る");
    click(&mut h, "2　影を薄くする");
    assert!(h.query_by_label("この手順で案を作る").is_none());
    click(&mut h, "別のやり方を聞く");
    let words = &doc(&h).state.compare.ask.words;
    assert!(words.contains("影を薄くする") && !words.contains("輪郭を隠す"));
    click(&mut h, "「別の案を頼む」を閉じる");
    click(&mut h, "書き出す");
    click(&mut h, "書き出す");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().export.label() == "書き出し完了"
    });
    let png = image::open(exported_still(&doc(&h).path))
        .unwrap()
        .into_rgba8();
    assert_eq!(png.dimensions(), (320, 200));
    let p = doc(&h).editor.project();
    let expected = render::Renderer::new()
        .unwrap()
        .frame_at(p, p.selected_stage(), p.workspace.time.into())
        .unwrap();
    assert!(png.into_raw() == expected);
}

#[test]
fn references_short_window_keeps_layers_reachable_png() {
    let mut p = Project::new("夕暮れ".into(), 320, 200).unwrap();
    p.white = true;
    let mut h = picture_window(&p);
    h.set_size(vec2(860., 600.));
    pasted(&mut h);
    key(&mut h, Key::Escape);
    let canvas = doc(&h).rect;
    click(&mut h, "資料");
    click(&mut h, "レイヤー");
    let picture = |h: &H| doc(h).state.references.side_rect.unwrap();
    let r = picture(&h);
    assert_eq!(canvas, doc(&h).rect);
    assert!(canvas.contains_rect(r) && !r.contains(canvas.center()));
    assert!(h.get_by_label("追加するレイヤーを選ぶ").rect().left() >= canvas.right());
    h.hover_at(pos2(10., 10.));
    h.step();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/reference-beside");
    fs::create_dir_all(&dir).unwrap();
    drain(&h);
    h.render().unwrap().save(dir.join("860x600.png")).unwrap();
    let corner = r.right_bottom() - canvas.center() - vec2(2., 2.);
    drawing::drag(&mut h, corner, corner + vec2(32., 24.));
    assert!(picture(&h).width() > r.width());
    let start = picture(&h).center() - canvas.center();
    drawing::drag(&mut h, start, Vec2::ZERO);
    assert!(picture(&h).contains(canvas.center()));
    assert!(doc(&h).editor.project().layers()[0].tiles().is_empty());
    key(&mut h, Key::I);
    let color = doc(&h).editor.project().workspace.brush.color;
    drawing::drag(&mut h, Vec2::ZERO, vec2(24., 0.));
    assert_eq!(doc(&h).editor.project().workspace.brush.color, color);
    click(&mut h, "追加するレイヤーを選ぶ");
    h.get_by_label("このコマだけ描く");
}
