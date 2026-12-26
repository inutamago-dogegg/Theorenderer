use super::*;
use theo_core::{Kind, Value};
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
                c = if (a - 427.).abs() < 15. + (b * 1.79).sin() * 14. + (b - 218.) * 0.3
                    && y % 6 < 3
                {
                    Color32::from_rgb(250, 180, 116)
                } else {
                    Color32::from_rgb(84, 120, 147)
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
fn pasted(h: &mut H) {
    h.hover_at(pos2(310., 220.));
    h.step();
    h.event(Event::PasteImage(Arc::new(art())));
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
fn references_roundtrip() {
    let mut h = ready();
    let before = doc(&h).selection();
    let time = doc(&h).editor.project().workspace.time;
    key(&mut h, Key::Num2);
    assert_eq!(doc(&h).screen_id(), "references");
    pasted(&mut h);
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
    click(&mut h, "ここを残す");
    let n = doc(&h).editor.project().items(Kind::Note).next().unwrap();
    assert!(matches!(n.values.get("region"),Some(Value::Points(v)) if v.len()==2));
    let id = n.id;
    click(&mut h, "ここからつなぐ");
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
    click(&mut h, "ここを残す");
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
    click(&mut h, "左右に並べる");
    click(&mut h, "作品に重ねる");
    click(&mut h, "資料だけ");
    let pos = pos2(740., 220.);
    h.hover_at(pos);
    h.step();
    h.drag_at(pos);
    h.step();
    h.drop_at(pos);
    h.run_steps(3);
    click(&mut h, "描画色に");
    assert_ne!(doc(&h).editor.project().workspace.brush.color, [0, 0, 0]);
    key(&mut h, Key::Escape);
    assert_eq!(doc(&h).screen_id(), "canvas");
    assert_eq!(doc(&h).selection(), before);
    assert_eq!(doc(&h).editor.project().workspace.time, time);
}
#[test]
fn references_png() {
    let path = root();
    let dir = path.join("夕暮れ");
    let p = Project::new("夕暮れ".into(), 640, 360).unwrap();
    storage::Writer::new(dir.clone())
        .submit(&p, Mode::Create)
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
    pasted(&mut h);
    click(&mut h, "光");
    click(&mut h, "ここを残す");
    let a = pos2(800., 260.);
    let b = pos2(928., 397.);
    h.hover_at(a);
    h.step();
    h.drag_at(a);
    h.step();
    h.hover_at(b);
    h.step();
    h.drop_at(b);
    h.run_steps(3);
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/images/references");
    fs::create_dir_all(&out).unwrap();
    for (name, width) in [("wide", 1280.), ("narrow", 620.)] {
        assert!(h.state().dialog.is_none());
        assert_eq!(doc(&h).editor.project().items(Kind::Note).count(), 1);
        h.set_size(vec2(width, 800.));
        h.run_steps(6);
        h.render()
            .unwrap()
            .save(out.join(format!("{name}.png")))
            .unwrap();
    }
}
fn add_path(h: &mut H, path: &std::path::Path) {
    h.hover_at(pos2(440., 300.));
    h.step();
    h.event(Event::Paste(path.to_string_lossy().into_owned()));
    h.run_steps(3);
    wait(h, |app| app.doc.as_ref().unwrap().state.references.loaded());
}
fn at(h: &mut H, t: f64) {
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
fn references_sequence() {
    let mut h = ready();
    key(&mut h, Key::Num2);
    let dir = root();
    for j in 1..=3 {
        image::RgbaImage::from_pixel(12, 8, image::Rgba([j, 0, 0, 255]))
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
    click(&mut h, "動き");
    click(&mut h, "ここを残す");
    let n = doc(&h).editor.project().items(Kind::Note).next().unwrap();
    assert_eq!(n.values.get("start"), Some(&Value::Time(0.0.into())));
    assert_eq!(n.values.get("end"), Some(&Value::Time((1. / 24.).into())));
    click(&mut h, "次のコマ");
    at(&mut h, 2. / 24.);
    click(&mut h, "動き　0.000 秒");
    at(&mut h, 0.);
}
#[test]
fn references_movie() {
    let path = root().join("動き.mp4");
    let mut cmd = Command::new("ffmpeg");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    assert!(
        cmd.args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=64x48:rate=10:duration=2",
            "-c:v",
            "mpeg4",
            "-threads",
            "1"
        ])
        .arg(&path)
        .status()
        .unwrap()
        .success()
    );
    let mut h = ready();
    key(&mut h, Key::Num2);
    add_path(&mut h, &path);
    click(&mut h, "次のコマ");
    at(&mut h, 0.1);
    click(&mut h, "この瞬間");
    click(&mut h, "次のコマ");
    at(&mut h, 0.2);
    click(&mut h, "ここを残す");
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
    assert!(
        h.query_by_label("原本が見つかりません。写しと記録は残っています。")
            .is_some()
    );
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
    // 選択した画像がボタンの上に表示され、クリック位置が決まるまで待つ。
    wait(&mut h, |app| {
        app.doc.as_ref().unwrap().state.references.loaded()
    });
    click(&mut h, "上へ");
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
    click(&mut h, "ここを残す");
    click(&mut h, "ここからつなぐ");
    click(&mut h, &name);
    wait(&mut h, |app| {
        app.doc.as_ref().unwrap().state.references.loaded()
    });
    click(&mut h, "ここを残す");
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
