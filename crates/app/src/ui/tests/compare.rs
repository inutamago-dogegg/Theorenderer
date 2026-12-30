use super::*;
use theo_core::{Kind, Value};
pub(super) fn landscape() -> Project {
    let mut e = Editor::new(Project::new("夕暮れの岬".into(), 480, 300).unwrap());
    let mut line = |color, diameter, points: &[[f32; 2]]| {
        let brush = &mut e.workspace().brush;
        brush.color = color;
        brush.diameter = diameter;
        e.begin(points[0]).unwrap();
        for &p in &points[1..] {
            e.line(p).unwrap()
        }
        e.finish(false);
    };
    for y in (0..310).step_by(6) {
        let t = y as f32 / 300.;
        line(
            [
                (105. + 147. * t) as u8,
                (127. + 60. * t) as u8,
                (175. - 62. * t) as u8,
            ],
            12.,
            &[[0., y as f32], [480., y as f32]],
        );
    }
    line([255, 230, 156], 78., &[[309., 137.]]);
    line(
        [86, 87, 121],
        86.,
        &[
            [0., 174.],
            [106., 202.],
            [200., 214.],
            [400., 198.],
            [480., 160.],
        ],
    );
    line([52, 83, 104], 130., &[[0., 250.], [480., 250.]]);
    for i in 0..10 {
        let y = 191. + i as f32 * 10.;
        let w = (i * 17 % 39) as f32 + 6.;
        line([240, 175, 114], 3., &[[310. - w, y], [310. + w, y]]);
    }
    line([35, 46, 68], 115., &[[0., 196.], [86., 240.], [167., 290.]]);
    line([35, 46, 68], 12., &[[63., 174.], [63., 83.]]);
    for i in 0..8 {
        let y = 85. + i as f32 * 10.;
        let w = 4. + i as f32 * 5.;
        line(
            [35, 46, 68],
            10.,
            &[[63. - w, y + 16.], [63., y], [63. + w, y + 16.]],
        );
    }
    let mut p = e.project().clone();
    p.white = true;
    p
}
#[test]
fn search_opens_the_active_idea_menu_without_discarding_it() {
    check_idea_menu_search("捨てる");
}

#[test]
fn search_for_rename_opens_the_active_idea_menu() {
    check_idea_menu_search("案の名前を変更");
}

fn check_idea_menu_search(term: &str) {
    let mut h = ready();
    for query in ["案を比べる", "別の案を作る", term] {
        ctrl(&mut h, Key::K);
        h.event(Event::Text(query.into()));
        wait(&mut h, |s| s.command == query);
        key(&mut h, Key::Enter);
    }
    h.get_by_label("案の名前");
    h.get_by_label("写しを作る");
    h.get_by_label("捨てる");
    assert_eq!(doc(&h).editor.project().items(Kind::Variant).count(), 1);
}
#[test]
fn a_layer_added_after_the_idea_is_called_by_its_name() {
    let mut h = ready();
    for query in ["案を比べる", "別の案を作る"] {
        ctrl(&mut h, Key::K);
        h.event(Event::Text(query.into()));
        wait(&mut h, |s| s.command == query);
        key(&mut h, Key::Enter);
    }
    let d = h.state_mut().doc.as_mut().unwrap();
    d.add_drawing_layer(true);
    let layer = &d.editor.project().layers()[d.selected_index()];
    let (id, title) = (layer.uid(), layer.name.clone());
    h.run_steps(3);
    assert_eq!(doc(&h).selection(), [id]);
    click(&mut h, "案を比べる");
    h.run_steps(3);
    h.get_by_label("この案にはない");
    assert!(
        h.query_all_by_role(accesskit::Role::ComboBox)
            .any(|n| n.value().as_deref() == Some(title.as_str()))
    );
}
#[test]
fn compare_flow() {
    let path = root();
    let dir = path.join("夕暮れの岬");
    storage::Writer::new(dir.clone())
        .submit(&landscape(), Mode::Create)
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
    click(&mut h, "案を比べる");
    click(&mut h, "別の案を作る");
    let tab = format!(
        "案 {}",
        doc(&h)
            .editor
            .project()
            .items(Kind::Variant)
            .next()
            .unwrap()
            .id
            .1
    );
    assert_ne!(
        h.get_by_label(&tab)
            .accesskit_node()
            .description()
            .as_deref(),
        Some("先頭に固定")
    );
    h.get_by_label(&tab).click_secondary();
    h.run_steps(3);
    click(&mut h, "先頭に固定");
    if h.query_by_label("捨てる").is_some() {
        key(&mut h, Key::Escape);
    }
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    assert!(!doc(&h).failed, "{}", doc(&h).error);
    click(&mut h, "表示");
    let id = doc(&h)
        .editor
        .project()
        .items(Kind::Variant)
        .next()
        .unwrap()
        .id;

    assert!(doc(&h).editor.project().layers()[0].visible);
    assert!(
        !doc(&h)
            .editor
            .project()
            .variant(id)
            .unwrap()
            .overlay()
            .unwrap()
            .layers()[0]
            .visible
    );
    click(&mut h, "レイヤー1　非表示にする");
    assert!(doc(&h).state.compare.highlighted());
    click(&mut h, "表示");
    assert!(!doc(&h).state.compare.highlighted());
    assert!(h.query_by_label("レイヤー1　非表示にする").is_none());
    assert!(h.get_by_label("すべて採用").accesskit_node().is_disabled());
    assert!(
        doc(&h)
            .editor
            .project()
            .variant(id)
            .unwrap()
            .batch
            .ops
            .is_empty()
    );
    // 留め印を押しても固定は外れず、同じ案の右クリックから操作できる。
    let mark = h.get_by_label(&tab).rect().left_center() + vec2(10., 0.);
    h.event(Event::PointerMoved(mark));
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos: mark,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    assert_eq!(
        h.get_by_label(&tab)
            .accesskit_node()
            .description()
            .as_deref(),
        Some("先頭に固定")
    );
    h.get_by_label(&tab).click_secondary();
    h.run_steps(3);
    h.query_all_by_label("案の名前")
        .find(|n| n.accesskit_node().role() == accesskit::Role::TextInput)
        .unwrap()
        .focus();
    h.run_steps(3);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(3);
    h.event(Event::Text("淡い夕暮れ".into()));
    h.run_steps(4);
    key(&mut h, Key::Enter);
    if h.query_by_label("捨てる").is_some() {
        key(&mut h, Key::Escape);
    }
    assert_eq!(
        doc(&h).editor.project().read_value(&id.at("name")),
        Ok(Value::Text("淡い夕暮れ".into()))
    );
    h.query_all_by_label("不透明度")
        .find(|n| n.accesskit_node().role() == accesskit::Role::Slider)
        .unwrap()
        .set_value_accesskit(60.);
    h.run_steps(4);
    assert_eq!(
        doc(&h)
            .editor
            .project()
            .variant(id)
            .unwrap()
            .overlay()
            .unwrap()
            .layers()[0]
            .opacity,
        153
    );
    let rev = doc(&h).revision;
    h.run_steps(5);
    assert_eq!(rev, doc(&h).revision);
    let shots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/compare");
    fs::create_dir_all(&shots).unwrap();
    wait(&mut h, |s| s.doc.as_ref().unwrap().state.compare.ready());
    h.hover_at(pos2(4., 4.));
    h.run_steps(3);
    drain(&h);
    let accept = h.get_by_label("すべて採用").rect();
    let heading = h.get_by_label("変更点").rect();
    assert!(Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.)).contains_rect(accept));
    assert!(!heading.intersects(accept));
    h.render().unwrap().save(shots.join("side.png")).unwrap();
    let start = doc(&h).state.compare.center() - vec2(200., 0.);
    h.hover_at(start);
    h.step();
    h.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        delta: vec2(0., 60.),
        modifiers: Modifiers::NONE,
    });
    h.run_steps(20);
    assert!(doc(&h).state.compare.zoom() > 1.);
    h.drag_at(start);
    h.step();
    h.hover_at(start + vec2(26., 13.));
    h.step();
    h.drop_at(start + vec2(26., 13.));
    h.run_steps(3);
    assert!(doc(&h).state.compare.moved());
    click(&mut h, "全体を表示");
    click(&mut h, "再生");
    click(&mut h, "停止");
    assert!(doc(&h).editor.project().workspace.time > 0.);
    wait(&mut h, |s| s.doc.as_ref().unwrap().state.compare.ready());
    click(&mut h, "境目を動かす");
    h.set_size(vec2(860., 600.));
    h.run_steps(6);
    let pos = doc(&h).state.compare.center();
    h.hover_at(pos);
    h.step();
    h.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        delta: vec2(0., 175.),
        modifiers: Modifiers::NONE,
    });
    h.run_steps(25);
    h.drag_at(pos);
    h.step();
    h.hover_at(pos + vec2(77., 0.));
    h.step();
    h.drop_at(pos + vec2(77., 0.));
    h.run_steps(4);
    assert!(doc(&h).state.compare.split() > 0.55);
    drain(&h);
    let accept = h.get_by_label("すべて採用").rect();
    let heading = h.get_by_label("変更点").rect();
    assert!(Rect::from_min_size(Pos2::ZERO, vec2(860., 600.)).contains_rect(accept));
    assert!(!heading.intersects(accept));
    h.render().unwrap().save(shots.join("wipe.png")).unwrap();
    click(&mut h, "表示");
    click(&mut h, "レイヤー1　不透明度 60%");
    assert!(h.query_by_label("すべて採用").is_none());
    click(&mut h, "選択した変更を採用");
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, 153);
    assert!(doc(&h).editor.project().layers()[0].visible);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, 255);
    click(&mut h, "すべて採用");
    assert!(!doc(&h).editor.project().layers()[0].visible);
    ctrl(&mut h, Key::Z);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    ctrl(&mut h, Key::S);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    let saved = storage::open(&dir).unwrap();
    assert_eq!(saved.read_value(&id.at("pinned")), Ok(Value::Bool(true)));
    h.state_mut().finish_leave();
    h.state_mut().open(dir.clone());
    h.run_steps(5);
    click(&mut h, "案を比べる");
    let saved_tab = h.get_by_label("淡い夕暮れ");
    assert_eq!(
        saved_tab.accesskit_node().description().as_deref(),
        Some("先頭に固定")
    );
    saved_tab.click_secondary();
    h.run_steps(3);
    click(&mut h, "捨てる");
    assert!(doc(&h).editor.project().variant(id).is_err());
    assert!(h.query_by_label("案の名前").is_none());
    ctrl(&mut h, Key::Z);
    assert!(doc(&h).editor.project().variant(id).is_ok());
    click(&mut h, "レイヤー1　不透明度 60%");
    click(&mut h, "別の案を作る");
    h.get_by_label("「淡い夕暮れ」からも1件選択中");
    click(&mut h, "乗算");
    click(&mut h, "レイヤー1　合成方法 乗算");
    click(&mut h, "選択した変更を採用");
    let layer = &doc(&h).editor.project().layers()[0];
    assert_eq!(layer.opacity, 153);
    assert_eq!(layer.blend, theo_core::Blend::Multiply);
    assert!(layer.visible);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    ctrl(&mut h, Key::S);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    let adopted = storage::open(&dir).unwrap();
    assert_eq!(adopted.layers()[0].opacity, 153);
    assert_eq!(adopted.layers()[0].blend, theo_core::Blend::Multiply);
    assert_eq!(adopted.variant(id).unwrap().history.len(), 1);
    ctrl(&mut h, Key::Z);
    let layer = &doc(&h).editor.project().layers()[0];
    assert_eq!(layer.opacity, 255);
    assert_eq!(layer.blend, theo_core::Blend::Normal);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
}

#[test]
fn view_flow() {
    let path = root();
    let dir = path.join("夕暮れの岬");
    let p = landscape();
    storage::Writer::new(dir.clone())
        .submit(&p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let state =
        egui_kittest::wgpu::create_render_state(setup(), egui_wgpu::RendererOptions::PREDICTABLE);
    let mut h = Harness::builder()
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            state.clone(),
        ))
        .with_pixels_per_point(1.5)
        .with_size(vec2(1280., 720.) / 1.5)
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(path.join("config"), path.join("projects"), Some(state)),
        );
    h.state_mut().open(dir.clone());
    let shots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/compare");
    fs::create_dir_all(&shots).unwrap();
    for (name, width) in [("narrow", 1280.), ("normal", 1920.)] {
        h.set_size(vec2(width, width * 9. / 16.) / 1.5);
        h.run_steps(6);
        click(&mut h, "全体を表示");
        let d = doc(&h);
        let z = d.editor.project().workspace.zoom;
        println!("{name} {:?} 絵 {} x {}", d.rect, z * 480., z * 300.);
        assert!(z * 300. > width * 0.33);
        drain(&h);
        h.render()
            .unwrap()
            .save(shots.join(format!("view-{name}.png")))
            .unwrap();
    }
    for pressed in [true, false] {
        h.event(Event::Key {
            key: Key::N,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        h.run_steps(24);
        assert_eq!(doc(&h).state.compare.view.mode().small(), pressed);
    }
    let center = doc(&h).rect.center();
    h.hover_at(center);
    h.step();
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos: center,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.run_steps(4);
        assert_eq!(doc(&h).state.compare.view.mode().small(), pressed);
    }
    let before = doc(&h).editor.project().workspace.clone();
    let rev = doc(&h).revision;
    let export = render::png(doc(&h).editor.project(), 0.).unwrap();
    click(&mut h, "表示を変える");
    drain(&h);
    h.render()
        .unwrap()
        .save(shots.join("view-menu.png"))
        .unwrap();
    click(&mut h, "左右逆 M");
    h.hover_at(pos2(3., 3.));
    h.step();
    assert!(doc(&h).state.compare.view.mode().active());
    key(&mut h, Key::G);
    key(&mut h, Key::J);
    key(&mut h, Key::N);
    wait(&mut h, |s| s.doc.as_ref().unwrap().state.compare.filtered());
    drain(&h);
    h.render()
        .unwrap()
        .save(shots.join("view-small.png"))
        .unwrap();
    assert_eq!(doc(&h).revision, rev);
    assert_eq!(export, render::png(doc(&h).editor.project(), 0.).unwrap());
    ctrl(&mut h, Key::S);
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    key(&mut h, Key::Escape);
    assert!(!doc(&h).state.compare.view.mode().active());
    assert_eq!(doc(&h).editor.project().workspace.pan, before.pan);
    assert_eq!(doc(&h).editor.project().workspace.zoom, before.zoom);
    h.state_mut().finish_leave();
    h.state_mut().open(dir.clone());
    h.run_steps(6);
    assert!(!doc(&h).state.compare.view.mode().active());
    assert_eq!(doc(&h).editor.project().sample(63, 100), p.sample(63, 100));
    key(&mut h, Key::M);
    assert!(doc(&h).state.compare.view.mode().active());
    let d = doc(&h);
    let x = d.rect.center() + vec2(120., 0.) * d.editor.project().workspace.zoom / 1.5;
    let old = d.editor.project().sample(120, 150);
    h.hover_at(x);
    h.step();
    h.drag_at(x);
    h.step();
    key(&mut h, Key::M);
    assert!(doc(&h).state.compare.view.mode().active());
    h.hover_at(x + vec2(10., 0.));
    h.step();
    h.drop_at(x + vec2(15., 0.));
    h.run_steps(4);
    assert!(!doc(&h).state.compare.view.mode().active());
    key(&mut h, Key::M);
    assert_ne!(doc(&h).editor.project().sample(120, 150), old);
    assert_eq!(
        doc(&h).editor.project().sample(360, 150),
        p.sample(360, 150)
    );
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().sample(120, 150), old);
    click(&mut h, "再生");
    click(&mut h, "停止");
    assert!(doc(&h).editor.project().workspace.time > 0.);
    click(&mut h, "案を比べる");
    click(&mut h, "別の案を作る");
    key(&mut h, Key::G);
    key(&mut h, Key::J);
    wait(&mut h, |s| s.doc.as_ref().unwrap().state.compare.ready());
    drain(&h);
    h.render()
        .unwrap()
        .save(shots.join("view-pair.png"))
        .unwrap();
    let center = doc(&h).state.compare.center();
    h.hover_at(center);
    h.step();
    h.drag_at(center);
    h.step();
    h.hover_at(center + vec2(28., 14.));
    h.step();
    h.drop_at(center + vec2(28., 14.));
    h.run_steps(3);
    assert!(doc(&h).state.compare.moved());
    key(&mut h, Key::N);
    click(&mut h, "境目を動かす");
    let center = doc(&h).state.compare.center();
    h.hover_at(center);
    h.step();
    h.drag_at(center);
    h.step();
    h.hover_at(center + vec2(46., 0.));
    h.step();
    h.drop_at(center + vec2(46., 0.));
    h.run_steps(3);
    assert!((doc(&h).state.compare.split() - 0.75).abs() < 0.02);
    click(&mut h, "編集欄");
    h.get_by_label("表示");
    key(&mut h, Key::Escape);
    assert!(!doc(&h).state.compare.moved());
    h.get_by_label("表示");
}
