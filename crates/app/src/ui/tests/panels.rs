use super::*;

fn add(h: &mut H, name: &str) {
    click(h, "追加するレイヤーを選ぶ");
    click(h, "画面の部品");
    click(h, name);
}

#[test]
fn blank_to_export_with_a_keyed_meter() {
    let (mut h, dir) = blank_meter("残り時間");
    add(&mut h, "棒ゲージ");
    let meter = doc(&h).editor.project().layers().last().unwrap().uid();
    let at = h
        .get_by_role_and_label(accesskit::Role::SpinButton, "値")
        .rect()
        .center();
    let start = at - doc(&h).rect.center();
    drawing::drag(&mut h, start, start - vec2(20., 0.));
    let value = doc(&h)
        .editor
        .project()
        .read_value(&meter.at("panel_value"))
        .unwrap();
    assert!(value.number().unwrap() < 65.);
    let shots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/panels");
    fs::create_dir_all(&shots).unwrap();
    for (w, hgt) in [(1280, 800), (860, 600)] {
        h.set_size(vec2(w as f32, hgt as f32));
        h.hover_at(pos2(4., 4.));
        h.step();
        wait(&mut h, |s| !s.doc.as_ref().unwrap().refresh);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(w as f32, hgt as f32));
        for label in ["部品をコピー", "ばらす", "値をここから記録"] {
            let button = h.get_by_label(label).rect();
            assert!(button.is_positive() && screen.contains_rect(button));
        }
        drain(&h);
        h.render()
            .unwrap()
            .save(shots.join(format!("{w}x{hgt}.png")))
            .unwrap();
    }
    h.set_size(vec2(1280., 800.));
    h.step();
    click(&mut h, "部品をコピー");
    add(&mut h, "部品を貼り付け");
    let p = doc(&h).editor.project();
    let copy = p.layers().last().unwrap().uid();
    assert_ne!(copy, meter);
    assert_eq!(p.read_value(&copy.at("panel_value")).unwrap(), value);
    ctrl(&mut h, Key::Z);
    assert!(doc(&h).editor.project().layer(copy).is_err());
    click(&mut h, "ばらす");
    assert_eq!(doc(&h).editor.project().layers().len(), 3);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers().len(), 2);
    click(&mut h, "値をここから記録");
    assert_eq!(
        doc(&h).editor.project().keys(&meter.at("panel_value"))[0].value,
        value
    );
    check_motion_variant(&mut h, 0.);
    let saved = storage::open(&dir).unwrap();
    export_meter(h, dir, saved);
}

#[test]
fn blank_to_export_with_an_external_meter_proposal() {
    let (mut h, dir) = blank_meter("水位");
    let d = h.state_mut().doc.as_mut().unwrap();
    let p = d.editor.project();
    let request = theo_assist::Request::external(p, p.selected_stage(), |_| true).unwrap();
    let reply = theo_assist::parse(&serde_json::json!({"edits":[
        {"op":"add","target":"Layer:1","field":"bar","value":r#"{"panel_value":50}"#,"seconds":null},
        {"op":"key_hold","target":"Layer:1","field":"opacity","value":128,"seconds":0}
    ]}).to_string()).unwrap();
    let (report, plan) = request.plan_external(p, &reply, "水位", true).unwrap();
    assert!(report.rejected.is_empty(), "{:?}", report.rejected);
    let (meta, batch, grant) = plan.unwrap();
    d.outside.arrived = Some(meta.id);
    d.editor.propose(meta, batch, &grant).unwrap();
    d.changed();
    idle(&mut h);
    click(&mut h, "外部から案が届きました　見る");
    let shots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/external-proposal");
    fs::create_dir_all(&shots).unwrap();
    for (w, hgt) in [(860, 600), (1280, 800)] {
        let size = vec2(w as f32, hgt as f32);
        h.set_size(size);
        h.hover_at(pos2(4., 4.));
        h.run_steps(3);
        wait(&mut h, |s| !s.doc.as_ref().unwrap().refresh);
        let accept = h.get_by_label("すべて採用");
        assert!(!accept.accesskit_node().is_disabled());
        assert!(Rect::from_min_size(Pos2::ZERO, size).contains_rect(accept.rect()));
        drain(&h);
        h.render()
            .unwrap()
            .save(shots.join(format!("{w}x{hgt}.png")))
            .unwrap();
    }
    let a = theo_core::Id(theo_core::Kind::Layer, 1).at("opacity");
    assert_eq!(doc(&h).editor.project().layers().len(), 1);
    click(&mut h, "すべて採用");
    assert_eq!(doc(&h).editor.project().layers().len(), 2);
    assert_eq!(doc(&h).editor.project().keys(&a).len(), 1);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers().len(), 1);
    assert!(doc(&h).editor.project().keys(&a).is_empty());
    idle(&mut h);
    click(&mut h, "すべて採用");
    drawing::save_for_reopen(&mut h);
    let saved = storage::open(&dir).unwrap();
    assert_eq!(saved.keys(&a).len(), 1);
    h.state_mut().finish_leave();
    h.state_mut().open(dir.clone());
    wait(&mut h, |s| s.doc.as_ref().is_some_and(|d| !d.refresh));
    export_meter(h, dir, saved);
}

fn blank_meter(name: &str) -> (H, PathBuf) {
    let path = root();
    let dir = path.join(name);
    let mut p = Project::new(name.into(), 320, 180).unwrap();
    p.white = true;
    storage::Writer::new(dir.clone())
        .submit(&p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let state = p0::screen_state();
    let mut h = Harness::builder()
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            state.clone(),
        ))
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(path.join("config"), path.join("projects"), Some(state)),
        );
    h.state_mut().open(dir.clone());
    wait(&mut h, |s| s.doc.as_ref().is_some_and(|d| !d.refresh));
    (h, dir)
}

fn export_meter(mut h: H, dir: PathBuf, saved: Project) {
    click(&mut h, "書き出す");
    click(&mut h, "一枚");
    click(&mut h, "書き出す");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().export.label() == "書き出し完了"
    });
    let image = image::open(exported_still(&dir)).unwrap().into_rgba8();
    assert_ne!(image.get_pixel(100, 90), image.get_pixel(215, 90));
    assert_eq!(
        image.into_raw(),
        render::Renderer::new().unwrap().frame(&saved, 0.).unwrap()
    );
}
