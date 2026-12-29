use super::*;
use theo_core::Kind;

fn search(h: &mut H, query: &str) {
    ctrl(h, Key::K);
    h.event(Event::Text(query.into()));
    wait(h, |s| s.command == query);
    key(h, Key::Enter);
}

#[test]
fn delete_one_selected_idea_and_get_it_back() {
    let mut h = ready();
    click(&mut h, "案を比べる");
    click(&mut h, "別の案を作る");
    let id = doc(&h)
        .editor
        .project()
        .items(Kind::Variant)
        .next()
        .unwrap()
        .id;
    click(&mut h, "別の案を作る");
    click(&mut h, &format!("案 {}", id.1));
    key(&mut h, Key::Delete);
    assert!(doc(&h).editor.project().variant(id).is_err());
    assert_eq!(doc(&h).editor.project().items(Kind::Variant).count(), 1);
    ctrl(&mut h, Key::Z);
    assert!(doc(&h).editor.project().variant(id).is_ok());
    search(&mut h, "印を付ける");
    assert_eq!(
        doc(&h).editor.project().read_value(&id.at("pinned")),
        Ok(theo_core::Value::Bool(true))
    );
    search(&mut h, "案を捨てる");
    assert!(doc(&h).editor.project().variant(id).is_err());
}

#[test]
fn restore_with_one_right_click_and_undo() {
    let mut h = ready();
    h.state_mut().doc.as_mut().unwrap().edit(Edit::Opacity(100));
    idle(&mut h);
    h.get_by_label("未保存").click_secondary();
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().editor.project().layers()[0].opacity == 255
    });
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, 100);
    idle(&mut h);
    search(&mut h, "作品を保存時の状態に戻す");
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, 255);
}

#[test]
fn disconnect_from_status_in_two_clicks() {
    let mut h = ready();
    search(&mut h, "外部AIと接続");
    click(&mut h, "この作品への接続を開始");
    assert!(doc(&h).outside.connected());
    key(&mut h, Key::Escape);
    let mut presses = 0;
    for label in ["接続中", "切断"] {
        if !doc(&h).outside.connected() {
            break;
        }
        click(&mut h, label);
        presses += 1;
    }
    assert_eq!(presses, 2);
    assert!(!doc(&h).outside.connected());
    click(&mut h, "この作品への接続を開始");
    assert!(doc(&h).outside.connected());
    key(&mut h, Key::Escape);
    search(&mut h, "切断");
    assert!(!doc(&h).outside.connected());
}

#[test]
fn open_layer_calculation_in_one_click() {
    let path = root();
    let state = p0::screen_state();
    let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
    let mut h = Harness::builder()
        .renderer(gpu)
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(path.join("config"), path.clone(), Some(state)),
        );
    let dir = path.join("試験");
    let p = Project::new("試験".into(), 160, 100).unwrap();
    storage::Writer::new(dir.clone())
        .submit(&p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    h.state_mut().open(dir);
    wait(&mut h, |s| s.doc.is_some());
    h.query_all_by_label("レイヤーの不透明度")
        .find(|n| n.accesskit_node().role() == accesskit::Role::Label)
        .unwrap()
        .click();
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().state.nodes.socket.is_some()
    });
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/clicks");
    fs::create_dir_all(&out).unwrap();
    for size in [vec2(1280., 800.), vec2(860., 600.)] {
        h.set_size(size);
        h.step();
        let bounds = Rect::from_min_size(Pos2::ZERO, size);
        settle(&mut h, "レイヤーの不透明度", bounds, |h| {
            h.query_all_by_label("レイヤーの不透明度")
                .find(|n| n.accesskit_node().role() != accesskit::Role::Label)
                .unwrap()
                .rect()
        });
        assert!(bounds.contains(doc(&h).state.nodes.socket.unwrap()));
        drain(&h);
        h.render()
            .unwrap()
            .save(out.join(format!("opacity-{}x{}.png", size.x, size.y)))
            .unwrap();
    }
}
