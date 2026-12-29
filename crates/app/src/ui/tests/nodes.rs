use super::*;

#[test]
fn nodes_registered_in_studio() {
    let reg = &crate::ui::registry::REG;
    assert!(reg.screens.iter().any(|s| s.0 == "nodes"));
    let tab = crate::ui::nodes::tab();
    assert!(reg.panes.iter().any(|p| p.tab == tab));
    assert!(reg.actions.iter().any(|a| a.0 == "nodes.drive"));
    assert!(reg.samples.iter().any(|s| s.name == "水門"));
}

fn height_menu(h: &mut H) {
    let bounds = h.ctx.content_rect();
    reveal(h, "高さ", bounds);
    h.get_by_label("高さ").click_secondary();
    h.run_steps(4);
}

#[test]
fn nodes_height() {
    for size in [vec2(1280., 800.), vec2(900., 650.)] {
        let state = p0::screen_state();
        let path = root();
        let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
        let mut app = Studio::new(path.join("config"), path.clone(), Some(state));
        let e = buoy();
        let p = e.project();
        let ball = Target(Kind::Object, 1);
        let height = ball.at("position.y");
        let old = p.read_value(&height).unwrap();
        let folder = path.join("浮標");
        storage::Writer::new(folder.clone())
            .submit(p, Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        app.open(folder);
        app.doc.as_mut().unwrap().select([ball]);
        let mut h = Harness::builder()
            .renderer(gpu)
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(size)
            .build_ui_state(studio_ui, app);
        h.run_steps(6);
        let bounds = Rect::from_min_size(Pos2::ZERO, size);
        height_menu(&mut h);
        settle(&mut h, "計算で動かす", bounds, |h| {
            h.get_by_label("計算で動かす").rect()
        });
        click(&mut h, "計算で動かす");
        wait(&mut h, |s| {
            s.doc.as_ref().unwrap().state.nodes.socket.is_some()
        });
        let a = doc(&h).state.nodes.socket.expect("高さの接続点");
        assert!(a.y > doc(&h).rect.bottom());
        assert!(bounds.contains(a));
        if size.x == 1280. {
            continue;
        }
        let b = a - vec2(105., 0.);
        h.hover_at(a);
        h.step();
        h.drag_at(a);
        h.step();
        h.hover_at(b);
        h.step();
        h.drop_at(b);
        h.run_steps(5);
        h.event(Event::Text("波".into()));
        h.step();
        h.key_press(Key::Enter);
        h.run_steps(6);
        let p = doc(&h).editor.project();
        assert!(p.items(Kind::Wire).any(|w| w.address("to") == Ok(&height)));
        let mut cache = theo_core::Cache::default();
        let f = theo_core::evaluate(
            p,
            p.stage_of(ball).unwrap().unwrap(),
            0.75.into(),
            &mut cache,
        )
        .unwrap();
        assert_eq!(
            f.values[&height].value,
            Value::Number(old.number().unwrap() + 1.)
        );
        reveal(&mut h, "線を外す", bounds);
        click(&mut h, "線を外す");
        let p = doc(&h).editor.project();
        assert!(!p.items(Kind::Wire).any(|w| w.address("to") == Ok(&height)));
        assert_eq!(p.read_value(&height).unwrap(), old);
        click(&mut h, shortcut!("元に戻す ", "Z"));
        assert!(
            doc(&h)
                .editor
                .project()
                .items(Kind::Wire)
                .any(|w| w.address("to") == Ok(&height))
        );
        click(&mut h, shortcut!("やり直す ", "Y"));
        assert!(
            !doc(&h)
                .editor
                .project()
                .items(Kind::Wire)
                .any(|w| w.address("to") == Ok(&height))
        );
    }
}
#[test]
fn nodes_500() {
    use theo_core::{Id, Item, Op};
    let mut e = Editor::new(Project::new("波の列".into(), 320, 200).unwrap());
    let stage = e.project().layers()[0].stage;
    let mut ops = vec![];
    for j in 0..500 {
        let id = Id(Kind::Node, j + 1);
        let i = Item::new(id, Some(stage))
            .with(
                "op",
                Value::Choice(if j == 0 { "time" } else { "wave" }.into()),
            )
            .with("x", Value::Number((j % 25) as f64 * 230.))
            .with("y", Value::Number((j / 25) as f64 * 210.));
        ops.push(Op::Create(i));
        if j > 0 {
            ops.push(Op::Create(
                Item::new(Id(Kind::Wire, j), Some(stage))
                    .with("from", Value::Address(Id(Kind::Node, 1).at("out")))
                    .with("to", Value::Address(id.at("clock"))),
            ))
        }
    }
    e.manual(ops).unwrap();
    let d = Doc::new(root(), e.project().clone(), false);
    let pane = REG
        .panes
        .iter()
        .find(|p| p.tab == crate::ui::nodes::tab())
        .unwrap();
    let mut h = Harness::builder()
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            p0::screen_state(),
        ))
        .with_size(vec2(1280., 400.))
        .with_context_setup(style)
        .build_ui_state(move |ui, d: &mut Doc| (pane.draw)(d, ui), d);
    h.run_steps(3);
    let start = Instant::now();
    for n in 1..=60 {
        h.state_mut().editor.workspace().time = n as f64 / 60.;
        h.step()
    }
    let elapsed = start.elapsed().as_secs_f64();
    let frame = h.state().state.nodes.cache.last().unwrap();
    assert_eq!(frame.time.seconds(), 1.);
    assert_eq!(
        frame.values[&Id(Kind::Node, 500).at("clock")].value,
        Value::Number(1.)
    );
    assert_eq!(h.state().editor.project().items(Kind::Wire).count(), 499);
    eprintln!(
        "計算500個、線499本、画面の組み立て {:.1} fps（描画を除く）",
        60. / elapsed
    );
    assert_eq!(h.state().editor.project().items(Kind::Node).count(), 500);
    if !cfg!(debug_assertions) {
        assert!(elapsed <= 1.0)
    }
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/nodes");
    fs::create_dir_all(&out).unwrap();
    for width in [1280, 510] {
        h.set_size(vec2(width as f32, 400.));
        h.run_steps(5);
        h.render()
            .unwrap()
            .save(out.join(format!("many-{width}.png")))
            .unwrap();
    }
}

#[test]
fn nodes_function_and_fade() {
    use theo_core::{Content, Id, Layer, Op};
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/nodes");
    fs::create_dir_all(&dir).unwrap();
    for (name, size) in [("normal", vec2(1200., 410.)), ("narrow", vec2(510., 340.))] {
        let mut e = Editor::new(Project::new("題字".into(), 320, 180).unwrap());
        let stage = e.project().selected_stage();
        e.manual(vec![
            Op::Layer(
                Box::new(Layer::screen(2, stage, "見出し".into(), Content::Text)),
                1,
            ),
            Op::Set(Id(Kind::Layer, 2).at("text"), Value::Text("夕暮れ".into())),
        ])
        .unwrap();
        let d = Doc::new(root(), e.project().clone(), false);
        let pane = REG
            .panes
            .iter()
            .find(|p| p.tab == crate::ui::nodes::tab())
            .unwrap();
        let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(p0::screen_state());
        let mut h = Harness::builder()
            .renderer(gpu)
            .with_size(size)
            .with_context_setup(style)
            .build_ui_state(move |ui, d: &mut Doc| (pane.draw)(d, ui), d);
        h.run_steps(4);
        for label in ["形", "材質", "効果", "薄くする対象", "文字　見出し"] {
            h.get_by_label(label).click();
            h.run_steps(5);
        }
        let usage = h
            .state()
            .editor
            .project()
            .items(Kind::EffectUse)
            .next()
            .unwrap()
            .id;
        assert_eq!(
            h.state()
                .editor
                .project()
                .item(usage)
                .unwrap()
                .link("layer"),
            Some(Id(Kind::Layer, 2))
        );
        let a = h.state().state.nodes.socket.unwrap();
        let b = a - vec2(120., 0.);
        h.hover_at(a);
        h.step();
        h.drag_at(a);
        h.step();
        h.hover_at(b);
        h.step();
        h.drop_at(b);
        h.run_steps(5);
        h.event(Event::Text("HLSL".into()));
        h.step();
        h.key_press(Key::Enter);
        h.run_steps(5);
        let id = h
            .state()
            .editor
            .project()
            .items(Kind::Node)
            .next()
            .unwrap()
            .id;
        let initial = h
            .state()
            .editor
            .project()
            .read_value(&id.at("source"))
            .unwrap();
        for (code, bad) in [
            ("float f(float x) {\n return x + ;\n}", true),
            ("float f(float x) {\n return x * 0.5;\n}", false),
        ] {
            h.get_by_role(eframe::egui::accesskit::Role::MultilineTextInput)
                .click();
            h.run_steps(3);
            h.key_press_modifiers(Modifiers::COMMAND, Key::A);
            h.run_steps(2);
            h.event(Event::Paste(code.into()));
            h.run_steps(4);
            if bad {
                assert_eq!(
                    h.state()
                        .editor
                        .project()
                        .read_value(&id.at("source"))
                        .unwrap(),
                    initial
                );
                assert_eq!(
                    h.state().state.nodes.drafts.get(&id).map(String::as_str),
                    Some(code)
                );
                assert!(h.get_by_label("絵に反映").accesskit_node().is_disabled());
                for label in ["値", "効果"] {
                    h.get_by_label(label).click();
                    h.run_steps(4);
                }
                assert_eq!(
                    h.state().state.nodes.drafts.get(&id).map(String::as_str),
                    Some(code)
                );
                assert!(h.get_by_label("絵に反映").accesskit_node().is_disabled());
                assert_eq!(
                    h.state()
                        .editor
                        .project()
                        .read_value(&id.at("source"))
                        .unwrap(),
                    initial
                );
                let f = h.state().state.nodes.cache.last().unwrap();
                assert_eq!(f.values[&usage.at("strength")].value, Value::Number(0.5));
                h.render()
                    .unwrap()
                    .save(dir.join(format!("function-error-{name}.png")))
                    .unwrap();
            } else {
                h.get_by_label("絵に反映").click();
                h.run_steps(5);
                let start = Instant::now();
                while h
                    .state()
                    .editor
                    .project()
                    .read_value(&id.at("source"))
                    .unwrap()
                    == initial
                {
                    assert!(start.elapsed() < Duration::from_secs(5));
                    std::thread::yield_now();
                    h.step();
                }
                assert_eq!(
                    h.state()
                        .editor
                        .project()
                        .read_value(&id.at("source"))
                        .unwrap(),
                    Value::Text(code.into())
                );
            }
        }
        h.run_steps(4);
        let first = h.state().editor.project().layers()[0].name.clone();
        for label in ["値", "効果", "見出し", &format!("レイヤー　{first}")] {
            h.query_all_by_label(label)
                .find(|n| n.accesskit_node().role() != eframe::egui::accesskit::Role::SpinButton)
                .unwrap()
                .click();
            h.run_steps(5);
        }
        assert_eq!(
            h.state()
                .editor
                .project()
                .item(usage)
                .unwrap()
                .link("layer"),
            Some(Id(Kind::Layer, 1))
        );
        for label in [first.as_str(), "画面全体"] {
            h.get_by_label(label).click();
            h.run_steps(5);
        }
        let p = h.state().editor.project();
        assert_eq!(p.item(usage).unwrap().link("layer"), None);
        let mut cache = theo_core::Cache::default();
        let f = theo_core::evaluate(p, stage, 0.0.into(), &mut cache).unwrap();
        assert_eq!(p.fade_alpha(f, None), 0.75);
        assert_eq!(p.fade_alpha(f, Some(Id(Kind::Layer, 1))), 1.);
        h.render()
            .unwrap()
            .save(dir.join(format!("fade-{name}.png")))
            .unwrap();
        h.state_mut().editor.undo();
        h.run_steps(4);
        let p = h.state().editor.project();
        let f = h.state().state.nodes.cache.last().unwrap();
        assert_eq!(p.fade_alpha(f, None), 1.);
        assert_eq!(p.fade_alpha(f, Some(Id(Kind::Layer, 1))), 0.75);
    }
}

#[test]
fn nodes_shape_and_material() {
    use theo_core::{Id, Item, Op};
    let mut e = Editor::new(Project::new("街灯".into(), 320, 180).unwrap());
    let stage = e.project().selected_stage();
    let object = Id(Kind::Object, 1);
    let mat = Id(Kind::Material, 1);
    e.manual(vec![
        Op::Create(Item::new(object, Some(stage)).with("name", Value::Text("柱".into()))),
        Op::Create(Item::new(mat, None).with("name", Value::Text("真鍮".into()))),
        Op::Create(
            Item::new(Id(Kind::Binding, 1), Some(stage))
                .with("material", Value::Ref(Some(mat)))
                .with("object", Value::Ref(Some(object))),
        ),
    ])
    .unwrap();
    let d = Doc::new(root(), e.project().clone(), false);
    let pane = REG
        .panes
        .iter()
        .find(|p| p.tab == crate::ui::nodes::tab())
        .unwrap();
    let mut h = Harness::builder()
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            p0::screen_state(),
        ))
        .with_size(vec2(960., 400.))
        .with_context_setup(style)
        .build_ui_state(move |ui, d: &mut Doc| (pane.draw)(d, ui), d);
    h.run_steps(4);
    for (labels, search, to) in [
        (["形", "縦の大きさ", "柱"], "波", object.at("scale.y")),
        (["材質", "材質の色", "真鍮"], "色の間", mat.at("color")),
    ] {
        for label in labels {
            h.get_by_label(label).click();
            h.run_steps(5);
        }
        let a = h.state().state.nodes.socket.unwrap();
        let b = a - vec2(150., 0.);
        h.hover_at(a);
        h.step();
        h.drag_at(a);
        h.step();
        h.hover_at(b);
        h.step();
        h.drop_at(b);
        h.run_steps(5);
        h.event(Event::Text(search.into()));
        h.step();
        h.key_press(Key::Enter);
        h.run_steps(6);
        assert!(
            h.state()
                .editor
                .project()
                .items(Kind::Wire)
                .any(|i| i.address("to") == Ok(&to))
        );
    }
    for label in ["形", "材質"] {
        h.get_by_label(label).click();
        h.run_steps(5);
        let _ = h.get_by_label("線を外す");
        let _ = h.get_by_label("複製");
        let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/nodes");
        fs::create_dir_all(&out).unwrap();
        let kind = if label == "形" { "shape" } else { "material" };
        for width in [1280, 510] {
            h.set_size(vec2(width as f32, 400.));
            h.run_steps(5);
            h.get_by_label("全体を見る").click();
            h.run_steps(5);
            h.render()
                .unwrap()
                .save(out.join(format!("{kind}-{width}.png")))
                .unwrap();
        }
    }
}

mod arrangement {
    use super::*;
    use theo_core::{Kind, Value, placement};

    fn press(h: &mut H, label: &str) {
        h.get_by_label(label).scroll_to_me();
        h.run_steps(12);
        click(h, label)
    }
    fn frame(p: &Project) -> theo_core::Frame {
        let mut cache = theo_core::Cache::default();
        theo_core::evaluate(p, p.selected_stage(), 0.0.into(), &mut cache).unwrap();
        cache.into_frame().unwrap()
    }
    fn blank_modeling_work() -> H {
        let path = root();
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
        h.state_mut().capture_location = true;
        h.step();
        click(&mut h, "新しい作品");
        wait(&mut h, |s| s.form.pending.is_none());
        h.state_mut().width = 320;
        h.state_mut().height = 180;
        click(&mut h, "「作品1」を作成");
        wait(&mut h, |s| s.doc.is_some());
        h
    }
    // レイヤーの一覧にも同じ名前が並ぶので、開いた欄と左端がそろう方を選ぶ。
    fn pick_operand(h: &mut H, name: &str) {
        let field = h.get_by_label("相手の形").rect();
        h.query_all_by_label(name)
            .find(|n| (n.rect().left() - field.left()).abs() < 12.)
            .expect(name)
            .click();
    }
    #[test]
    fn resize_before_the_previous_shape_arrives_discards_its_result() {
        use std::sync::mpsc::sync_channel;
        let (send, requests) = sync_channel(1);
        let (results, receive) = sync_channel(1);
        let mut preview = crate::ui::ShapePreview {
            send,
            receive,
            pending: None,
            ready: None,
        };
        let mut e = buoy();
        assert!(preview.poll(e.project(), false).unwrap().is_none());
        let (_, _, stop) = requests.try_recv().unwrap();
        let ball = theo_core::Id(Kind::Object, 1);
        e.manual(vec![theo_core::Op::Set(
            ball.at("size"),
            Value::Vec3([1.; 3]),
        )])
        .unwrap();
        // 前の寸法の失敗が受信直前に届いても、次の絵を止めない。
        results
            .send((Err(std::io::Error::other("古い寸法")), None))
            .unwrap();
        assert!(preview.poll(e.project(), false).unwrap().is_none());
        assert!(stop.is_cancelled());
        let (latest, _, stop) = requests.try_recv().unwrap();
        assert_eq!(latest.render_stamp(), e.project().render_stamp());
        assert!(!stop.is_cancelled());
    }
    #[test]
    fn save_and_export_a_resized_sphere_lens_then_undo_twice() {
        let mut h = blank_modeling_work();
        let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/modeling");
        fs::create_dir_all(&out).unwrap();
        let bounds = Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.));
        command(&mut h, "球を追加");
        let other = doc(&h).selection()[0];
        command(&mut h, "球を追加");
        let id = doc(&h).selection()[0];
        click(&mut h, "配置");
        reveal(&mut h, "左右", bounds);
        click(&mut h, "左右");
        h.event(Event::Text("0.5".into()));
        h.step();
        key(&mut h, Key::Enter);
        let f = frame(doc(&h).displayed());
        let distance = (placement::number(&f, id, "position.x")
            - placement::number(&f, other, "position.x"))
        .abs();
        assert!(distance > 0. && distance < 1., "{distance}");
        click(&mut h, "形");
        reveal(&mut h, "相手の形", bounds);
        click(&mut h, "相手の形");
        pick_operand(&mut h, "球");
        h.run_steps(4);
        let operation = "重なりだけ残す";
        reveal(&mut h, operation, bounds);
        click(&mut h, operation);
        let ready = |s: &Studio| {
            let d = s.doc.as_ref().unwrap();
            !d.refresh
                && d.state
                    .scene
                    .current_scene(d.displayed().render_stamp())
                    .is_some()
        };
        wait(&mut h, ready);
        let node = placement::generator(&frame(doc(&h).displayed()), id).unwrap();
        let extent = |h: &H| {
            let d = doc(h);
            let scene = d
                .state
                .scene
                .current_scene(d.displayed().render_stamp())
                .unwrap();
            assert!(scene.bounds(other).is_none());
            let (lo, hi) = scene.bounds(id).unwrap();
            hi.x - lo.x
        };
        let initial = extent(&h);
        let before = frame(doc(&h).displayed());
        assert!(initial > 0. && initial < 1.);
        click(&mut h, "配置");
        reveal(&mut h, "倍率 X", bounds);
        let at = h.get_by_label("倍率 X").rect().center();
        super::super::motion::drag(&mut h, at, at + vec2(16., 0.));
        ctrl(&mut h, Key::S);
        click(&mut h, "書き出す");
        click(&mut h, "書き出す");
        wait(&mut h, |s| {
            s.doc.as_ref().unwrap().export.label() != "書き出し中"
        });
        assert_eq!(doc(&h).export.label(), "書き出し完了");
        wait(&mut h, ready);
        idle(&mut h);
        assert!(extent(&h) > initial);
        let dir = &doc(&h).path;
        let saved = storage::open(dir).unwrap();
        let f = frame(&saved);
        assert_eq!(
            placement::value(&f, node, "combine"),
            Some(&Value::Choice("common".into()))
        );
        let scale = placement::number(&f, id, "scale.x");
        assert!(scale > 1.);
        assert_eq!(
            scale,
            placement::number(&frame(doc(&h).displayed()), id, "scale.x")
        );
        let pixels = h
            .state()
            .gpu
            .as_ref()
            .unwrap()
            .renderer
            .frame(&saved, 0.)
            .unwrap();
        assert_eq!(
            image::open(crate::ui::tests::exported_still(dir))
                .unwrap()
                .into_rgba8()
                .into_raw(),
            pixels
        );
        h.state_mut().doc.as_mut().unwrap().export.open = false;
        h.run_steps(3);
        click(&mut h, "形");
        for size in [vec2(1280., 800.), vec2(860., 600.)] {
            h.set_size(size);
            h.run_steps(4);
            let bounds = Rect::from_min_size(Pos2::ZERO, size);
            reveal(&mut h, operation, bounds);
            wait(&mut h, ready);
            assert!(bounds.contains_rect(h.get_by_label(operation).rect()));
            h.state_mut().doc.as_mut().unwrap().saved_at = "2026/01/01 09:00".into();
            h.step();
            drain(&h);
            h.render()
                .unwrap()
                .save(out.join(format!("lens-{}x{}.png", size.x, size.y)))
                .unwrap();
        }
        ctrl(&mut h, Key::Z);
        assert_eq!(
            placement::value(&frame(doc(&h).displayed()), id, "scale.x"),
            placement::value(&before, id, "scale.x")
        );
        assert_eq!(
            placement::value(&frame(doc(&h).displayed()), node, "combine"),
            placement::value(&before, node, "combine")
        );
        ctrl(&mut h, Key::Z);
        wait(&mut h, ready);
        let d = doc(&h);
        let scene = d
            .state
            .scene
            .current_scene(d.displayed().render_stamp())
            .unwrap();
        assert!(scene.bounds(other).is_some() && scene.bounds(id).is_some());
    }
    #[test]
    fn combine_boxes_resize_undo_and_export_the_saved_shape() {
        let mut h = blank_modeling_work();
        let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/modeling");
        fs::create_dir_all(&out).unwrap();
        let bounds = Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.));
        command(&mut h, "箱を追加");
        let other = doc(&h).selection()[0];
        command(&mut h, "箱を追加");
        let id = doc(&h).selection()[0];
        assert_ne!(id, other);
        click(&mut h, "形");
        reveal(&mut h, "相手の形", bounds);
        click(&mut h, "相手の形");
        pick_operand(&mut h, "箱");
        h.run_steps(4);
        reveal(&mut h, "合わせる", bounds);
        click(&mut h, "合わせる");
        let f = frame(doc(&h).displayed());
        let node = placement::generator(&f, id).unwrap();
        assert_eq!(
            placement::value(&f, node, "operand"),
            Some(&Value::Ref(Some(other)))
        );
        let ready = |s: &Studio| {
            let d = s.doc.as_ref().unwrap();
            !d.refresh
                && d.state
                    .scene
                    .current_scene(frame(d.displayed()).render_stamp())
                    .is_some()
        };
        wait(&mut h, ready);
        let width = |h: &H| {
            let f = frame(doc(h).displayed());
            let scene = doc(h).state.scene.current_scene(f.render_stamp()).unwrap();
            assert!(scene.bounds(other).is_none());
            let (lo, hi) = scene.bounds(id).unwrap();
            hi.x - lo.x
        };
        let original = width(&h);
        reveal(&mut h, "幅", bounds);
        let at = h
            .get_by_role_and_label(accesskit::Role::SpinButton, "幅")
            .rect()
            .center();
        super::super::motion::drag(&mut h, at, at + vec2(32., 0.));
        wait(&mut h, ready);
        let changed = width(&h);
        assert!(changed > original);
        ctrl(&mut h, Key::Z);
        wait(&mut h, ready);
        assert_eq!(width(&h), original);
        ctrl(&mut h, Key::Y);
        ctrl(&mut h, Key::S);
        wait(&mut h, ready);
        idle(&mut h);
        assert_eq!(width(&h), changed);
        // 厚みのない相手では計算できない。前の絵を残し、作業はそのまま保存する。
        let valid = frame(doc(&h).displayed()).render_stamp();
        let dir = doc(&h).path.clone();
        h.state_mut()
            .doc
            .as_mut()
            .unwrap()
            .apply_ops(vec![theo_core::Op::Set(
                other.at("shape"),
                Value::Choice("plane".into()),
            )]);
        ctrl(&mut h, Key::S);
        wait(&mut h, |s| {
            let d = s.doc.as_ref().unwrap();
            !d.refresh && !d.waiting() && d.error.contains("形の足し引きを止めました")
        });
        assert!(doc(&h).state.scene.current_scene(valid).is_some());
        assert_eq!(
            placement::value(&frame(&storage::open(&dir).unwrap()), other, "shape"),
            Some(&Value::Choice("plane".into()))
        );
        ctrl(&mut h, Key::Z);
        wait(&mut h, ready);
        assert_eq!(width(&h), changed);
        for size in [vec2(1280., 800.), vec2(860., 600.)] {
            h.set_size(size);
            h.run_steps(4);
            let bounds = Rect::from_min_size(Pos2::ZERO, size);
            reveal(&mut h, "合わせる", bounds);
            wait(&mut h, ready);
            assert!(bounds.contains_rect(h.get_by_label("合わせる").rect()));
            drain(&h);
            h.render()
                .unwrap()
                .save(out.join(format!("combine-{}x{}.png", size.x, size.y)))
                .unwrap();
        }
        h.set_size(vec2(1280., 800.));
        h.run_steps(4);
        ctrl(&mut h, Key::S);
        idle(&mut h);
        let dir = doc(&h).path.clone();
        let saved = storage::open(&dir).unwrap();
        let saved_frame = frame(&saved);
        assert_eq!(
            placement::value(&saved_frame, node, "combine"),
            Some(&Value::Choice("union".into()))
        );
        assert_eq!(
            placement::value(&saved_frame, id, "size"),
            placement::value(&frame(doc(&h).displayed()), id, "size")
        );
        let pixels = h
            .state()
            .gpu
            .as_ref()
            .unwrap()
            .renderer
            .frame(&saved, 0.)
            .unwrap();
        click(&mut h, "書き出す");
        click(&mut h, "書き出す");
        wait(&mut h, |s| {
            s.doc.as_ref().unwrap().export.label() != "書き出し中"
        });
        assert_eq!(doc(&h).export.label(), "書き出し完了");
        assert_eq!(
            image::open(crate::ui::tests::exported_still(&dir))
                .unwrap()
                .into_rgba8()
                .into_raw(),
            pixels
        );
    }
    #[test]
    fn push_a_face_on_the_picture_and_export_the_saved_shape() {
        let path = root();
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
        h.state_mut().capture_location = true;
        h.step();
        click(&mut h, "新しい作品");
        wait(&mut h, |s| s.form.pending.is_none());
        h.state_mut().width = 320;
        h.state_mut().height = 180;
        click(&mut h, "「作品1」を作成");
        wait(&mut h, |s| s.doc.is_some());
        let bounds = Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.));
        command(&mut h, "箱を追加");
        let id = doc(&h).selection()[0];
        assert_eq!(doc(&h).screen_id(), "scene");
        click(&mut h, "形");
        for word in ["押し出し", "合わせる", "抜く", "角の丸み"] {
            ctrl(&mut h, Key::K);
            h.event(Event::Text(word.into()));
            h.run_steps(3);
            click(&mut h, "立体の形");
            assert_eq!(doc(&h).screen_id(), "scene");
        }
        click(&mut h, "面を押し出す");
        key(&mut h, Key::Escape);
        assert_eq!(doc(&h).selection(), vec![id]);
        assert!(placement::generator(&frame(doc(&h).displayed()), id).is_none());
        click(&mut h, "面を押し出す");
        let ready = |s: &Studio| {
            let d = s.doc.as_ref().unwrap();
            d.state
                .scene
                .current_scene(frame(d.displayed()).render_stamp())
                .is_some()
        };
        wait(&mut h, ready);
        let d = doc(&h);
        let scene = d
            .state
            .scene
            .current_scene(frame(d.displayed()).render_stamp())
            .unwrap();
        let r = d.rect;
        let image = r.size();
        let point = scene
            .projected_triangles(id)
            .filter_map(|[a, b, c]| {
                let p = (a + b + c) / 3.;
                let q = r.center() + vec2(p.x, -p.y) * image * 0.5;
                (p.abs().max_element() < 0.9).then_some((q, (b - a).perp_dot(c - a).abs()))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap()
            .0;
        let uv = (point - r.center()) / image + vec2(0.5, 0.5);
        let (wanted, _) = scene.pick_face(id, uv.x, uv.y).unwrap();
        assert!(wanted.split_whitespace().count() >= 2);
        let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/modeling");
        fs::create_dir_all(&out).unwrap();
        h.hover_at(point);
        h.step();
        wait(&mut h, |s| ready(s) && !s.doc.as_ref().unwrap().refresh);
        drain(&h);
        h.render()
            .unwrap()
            .save(out.join("hover-1280x800.png"))
            .unwrap();
        h.drag_at(point);
        h.step();
        h.drop_at(point);
        h.step();
        let node = placement::generator(&frame(doc(&h).displayed()), id).unwrap();
        wait(&mut h, |s| {
            ready(s)
                && matches!(placement::value(&frame(s.doc.as_ref().unwrap().displayed()),node,"pickedFaces"),Some(Value::Text(v)) if !v.is_empty())
        });
        let picked = frame(doc(&h).displayed());
        let Some(Value::Text(keys)) = placement::value(&picked, node, "pickedFaces") else {
            panic!()
        };
        assert_eq!(
            keys.split_whitespace()
                .collect::<std::collections::BTreeSet<_>>(),
            wanted
                .split_whitespace()
                .collect::<std::collections::BTreeSet<_>>()
        );
        let tip = h.get_by_label("押し出しの取っ手").rect().center();
        super::super::motion::drag(&mut h, tip, tip - vec2(0., 16.));
        assert!(placement::number(&frame(doc(&h).displayed()), node, "faceDepth") > 0.);
        ctrl(&mut h, Key::Z);
        assert_eq!(
            placement::number(&frame(doc(&h).displayed()), node, "faceDepth"),
            0.
        );
        let label = "押し出す長さ";
        reveal(&mut h, label, bounds);
        let at = h
            .get_by_role_and_label(accesskit::Role::SpinButton, label)
            .rect()
            .center();
        super::super::motion::drag(&mut h, at, at + vec2(18., 0.));
        let depth = |h: &H| placement::number(&frame(doc(h).displayed()), node, "faceDepth");
        assert!(depth(&h) > 0.);
        ctrl(&mut h, Key::Z);
        assert_eq!(depth(&h), 0.);
        ctrl(&mut h, Key::Y);
        assert!(depth(&h) > 0.);
        for (width, height) in [(1280., 800.), (860., 600.)] {
            let size = vec2(width, height);
            h.set_size(size);
            h.run_steps(4);
            let bounds = Rect::from_min_size(Pos2::ZERO, size);
            reveal(&mut h, label, bounds);
            wait(&mut h, |s| ready(s) && !s.doc.as_ref().unwrap().refresh);
            assert!(
                bounds.contains_rect(
                    h.get_by_role_and_label(accesskit::Role::SpinButton, label)
                        .rect()
                )
            );
            drain(&h);
            h.render()
                .unwrap()
                .save(out.join(format!("faces-{width}x{height}.png")))
                .unwrap();
        }
        h.set_size(vec2(1280., 800.));
        h.run_steps(4);
        key(&mut h, Key::Escape);
        assert_eq!(doc(&h).selection(), vec![id]);
        ctrl(&mut h, Key::S);
        idle(&mut h);
        let dir = doc(&h).path.clone();
        let saved = storage::open(&dir).unwrap();
        let before = h
            .state()
            .gpu
            .as_ref()
            .unwrap()
            .renderer
            .frame(&saved, 0.)
            .unwrap();
        assert_eq!(
            placement::number(&frame(&saved), node, "faceDepth"),
            depth(&h)
        );
        click(&mut h, "書き出す");
        click(&mut h, "書き出す");
        wait(&mut h, |s| {
            s.doc.as_ref().unwrap().export.label() != "書き出し中"
        });
        assert_eq!(doc(&h).export.label(), "書き出し完了");
        assert_eq!(
            image::open(crate::ui::tests::exported_still(&dir))
                .unwrap()
                .into_rgba8()
                .into_raw(),
            before
        );
        let pasted = crate::ui::nodes::pasted_pattern(&saved, id, node);
        assert_eq!(
            h.state()
                .gpu
                .as_ref()
                .unwrap()
                .renderer
                .frame(&pasted, 0.)
                .unwrap(),
            before
        );
        click(&mut h, "案を比べる");
        click(&mut h, "別の案を作る");
        let project = doc(&h).editor.project();
        let idea = project.items(Kind::Variant).next().unwrap().id;
        let overlay = project.variant(idea).unwrap().overlay().unwrap();
        assert_eq!(
            h.state()
                .gpu
                .as_ref()
                .unwrap()
                .renderer
                .frame(&overlay, 0.)
                .unwrap(),
            before
        );
    }
    #[test]
    fn arrange_a_title_on_the_picture_and_export_the_saved_letters() {
        for (width, height) in [(1280., 800.), (860., 600.)] {
            let path = root();
            let state = p0::screen_state();
            let mut h = Harness::builder()
                .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                    state.clone(),
                ))
                .with_size(vec2(width, height))
                .with_theme(Theme::Light)
                .with_context_setup(style)
                .build_ui_state(
                    studio_ui,
                    Studio::new(path.join("config"), path.join("projects"), Some(state)),
                );
            h.state_mut().capture_location = true;
            h.step();
            click(&mut h, "新しい作品");
            wait(&mut h, |s| s.form.pending.is_none());
            h.state_mut().width = 320;
            h.state_mut().height = 180;
            click(&mut h, "「作品1」を作成");
            wait(&mut h, |s| s.doc.is_some());
            let bounds = Rect::from_min_size(Pos2::ZERO, vec2(width, height));
            for name in ["並べて複製", "文字を追加", "文字を打ち替える"] {
                reveal(&mut h, name, bounds);
                click(&mut h, name);
            }
            // egui の全選択は command フラグを見る。
            h.key_press_modifiers(Modifiers::COMMAND, Key::A);
            h.run_steps(4);
            h.event(Event::Text("夜の海へ".into()));
            h.step();
            click(&mut h, "円");
            let id = doc(&h).selection()[0];
            let p = doc(&h).displayed();
            let f = frame(p);
            let node = placement::generator(&f, id).unwrap();
            assert_eq!(
                placement::value(&f, node, "layout"),
                Some(&Value::Choice("circle".into()))
            );
            assert_eq!(render::lettering::letter_positions(p, &f, id).len(), 4);
            for label in ["一字ずつ", "語ごと", "行ごと", "円"] {
                assert!(
                    bounds.contains_rect(h.get_by_label(label).rect()),
                    "{label}"
                );
            }
            let out =
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/text-arrangement");
            fs::create_dir_all(&out).unwrap();
            drain(&h);
            h.render()
                .unwrap()
                .save(out.join(format!("title-{width}x{height}.png")))
                .unwrap();
            if width < 1000. {
                continue;
            }
            if !doc(&h).state.motion.open {
                click(&mut h, "タイムライン");
            }
            let band = h.get_by_label("始まりの差").rect();
            super::super::motion::drag(
                &mut h,
                band.left_center() + vec2(5., 0.),
                band.left_center() + vec2(band.width() * 0.1, 0.),
            );
            assert!(placement::number(&frame(doc(&h).displayed()), node, "textDelay") > 0.);
            click(&mut h, "行ごと");
            ctrl(&mut h, Key::Z);
            ctrl(&mut h, Key::S);
            idle(&mut h);
            let dir = doc(&h).path.clone();
            let saved = storage::open(&dir).unwrap();
            assert_eq!(placement::text_unit(&frame(&saved), node), Some("letter"));
            assert_eq!(
                saved.read_value(&id.at("text")).unwrap(),
                Value::Text("夜の海へ".into())
            );
            click(&mut h, "書き出す");
            click(&mut h, "書き出す");
            wait(&mut h, |s| {
                s.doc.as_ref().unwrap().export.label() != "書き出し中"
            });
            assert_eq!(doc(&h).export.label(), "書き出し完了");
            let png = image::open(crate::ui::tests::exported_still(&dir))
                .unwrap()
                .into_rgba8();
            assert!(png.pixels().any(|p| p[2] > p[0] && p[3] > 0));
            assert_eq!(
                png.into_raw(),
                h.state()
                    .gpu
                    .as_ref()
                    .unwrap()
                    .renderer
                    .frame(&saved, 0.)
                    .unwrap()
            );
        }
    }
    #[test]
    fn change_only_the_second_shape_on_the_picture_and_export_it() {
        for (width, height) in [(1280., 800.), (860., 600.)] {
            let path = root();
            let state = p0::screen_state();
            let mut h = Harness::builder()
                .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                    state.clone(),
                ))
                .with_size(vec2(width, height))
                .with_theme(Theme::Light)
                .with_context_setup(style)
                .build_ui_state(
                    studio_ui,
                    Studio::new(path.join("config"), path.join("projects"), Some(state)),
                );
            h.state_mut().capture_location = true;
            h.step();
            click(&mut h, "新しい作品");
            wait(&mut h, |s| s.form.pending.is_none());
            h.state_mut().width = 320;
            h.state_mut().height = 180;
            click(&mut h, "「作品1」を作成");
            wait(&mut h, |s| s.doc.is_some());
            let bounds = Rect::from_min_size(Pos2::ZERO, vec2(width, height));
            for name in ["並べて複製", "図形を追加"] {
                reveal(&mut h, name, bounds);
                click(&mut h, name);
            }
            let id = doc(&h).selection()[0];
            let f = frame(doc(&h).displayed());
            let node = placement::generator(&f, id).unwrap();
            let poses = |h: &H| placement::poses(&frame(doc(h).displayed()), node);
            let before = poses(&h);
            let rect = doc(&h).rect;
            let scale = (rect.width() / 320.).min(rect.height() / 180.);
            let point =
                rect.center() + vec2(48. + before[1].offset[0] as f32 - 160., 54. - 90.) * scale;
            h.hover_at(point);
            h.step();
            h.drag_at(point);
            h.step();
            h.drop_at(point);
            h.step();
            let alpha = |h: &H| {
                let field = h.get_by_role_and_label(accesskit::Role::SpinButton, "濃さ");
                field.scroll_to_me();
                field.rect().center()
            };
            alpha(&h);
            h.run_steps(15);
            let at = alpha(&h);
            assert!(bounds.contains(at));
            super::super::motion::drag(&mut h, at, at - vec2(32., 0.));
            let after = poses(&h);
            assert!(after[1].alpha < 1. && after[1].alpha > 0.);
            assert_eq!(before[0], after[0]);
            assert_eq!(before[2..], after[2..]);
            let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/placement");
            fs::create_dir_all(&out).unwrap();
            drain(&h);
            h.render()
                .unwrap()
                .save(out.join(format!("opacity-{width}x{height}.png")))
                .unwrap();
            if width < 1000. {
                continue;
            }
            ctrl(&mut h, Key::Z);
            assert_eq!(poses(&h), before);
            super::super::motion::drag(&mut h, at, at - vec2(32., 0.));
            assert_eq!(poses(&h), after);
            ctrl(&mut h, Key::S);
            idle(&mut h);
            let dir = doc(&h).path.clone();
            let saved = storage::open(&dir).unwrap();
            assert_eq!(placement::poses(&frame(&saved), node), after);
            click(&mut h, "書き出す");
            click(&mut h, "書き出す");
            wait(&mut h, |s| {
                s.doc.as_ref().unwrap().export.label() != "書き出し中"
            });
            assert_eq!(doc(&h).export.label(), "書き出し完了");
            let png = image::open(exported_still(&dir)).unwrap().into_rgba8();
            assert_ne!(png.get_pixel(48, 54), png.get_pixel(88, 54));
            assert_eq!(
                png.into_raw(),
                h.state()
                    .gpu
                    .as_ref()
                    .unwrap()
                    .renderer
                    .frame(&saved, 0.)
                    .unwrap()
            );
        }
    }

    #[test]
    fn draw_an_ellipse_select_points_and_export_their_edits() {
        for (width, height) in [(1280., 800.), (860., 600.)] {
            let path = root();
            let state = p0::screen_state();
            let mut h = Harness::builder()
                .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                    state.clone(),
                ))
                .with_size(vec2(width, height))
                .with_theme(Theme::Light)
                .with_context_setup(style)
                .build_ui_state(
                    studio_ui,
                    Studio::new(path.join("config"), path.join("projects"), Some(state)),
                );
            h.state_mut().capture_location = true;
            h.step();
            click(&mut h, "新しい作品");
            wait(&mut h, |s| s.form.pending.is_none());
            h.state_mut().width = 320;
            h.state_mut().height = 180;
            click(&mut h, "「作品1」を作成");
            wait(&mut h, |s| s.doc.is_some());
            let bounds = Rect::from_min_size(Pos2::ZERO, vec2(width, height));

            key(&mut h, Key::O);
            super::super::drawing::drag(&mut h, vec2(-40., -30.), vec2(40., 30.));
            reveal(&mut h, "並べて複製", bounds);
            click(&mut h, "並べて複製");
            let id = doc(&h).selection()[0];
            let points = |h: &H| {
                let p = doc(h).displayed();
                placement::point_poses(&frame(p), p.layer(id).unwrap())
            };
            let before = points(&h);
            assert!(before.len() >= 4);
            let rect = doc(&h).rect;
            let scale = (rect.width() / 320.).min(rect.height() / 180.);
            let at = |i: usize| {
                rect.center()
                    + vec2(
                        before[i].offset[0] as f32 - 160.,
                        before[i].offset[1] as f32 - 90.,
                    ) * scale
            };
            let area = Rect::from_two_pos(at(0), at(1)).expand(10.);
            super::super::motion::drag(&mut h, area.min, area.max);
            let alpha = |h: &H| {
                let field = h.get_by_role_and_label(accesskit::Role::SpinButton, "濃さ");
                field.scroll_to_me();
                field.rect().center()
            };
            alpha(&h);
            h.run_steps(15);
            let field = alpha(&h);
            assert!(bounds.contains(field));
            let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/placement");
            fs::create_dir_all(&out).unwrap();
            drain(&h);
            h.render()
                .unwrap()
                .save(out.join(format!("points-{width}x{height}.png")))
                .unwrap();
            if width < 1000. {
                continue;
            }
            super::super::motion::drag(&mut h, field, field - vec2(30., 0.));
            let after = points(&h);
            assert!(after[0].alpha < 1. && after[0].alpha > 0.);
            assert_eq!(after[0].alpha, after[1].alpha);
            assert_eq!(after[2..], before[2..]);
            ctrl(&mut h, Key::Z);
            assert_eq!(points(&h), before);
            super::super::motion::drag(&mut h, field, field - vec2(30., 0.));
            ctrl(&mut h, Key::S);
            idle(&mut h);
            let dir = doc(&h).path.clone();
            let saved = storage::open(&dir).unwrap();
            assert_eq!(
                placement::point_poses(&frame(&saved), saved.layer(id).unwrap()),
                after
            );
            click(&mut h, "書き出す");
            click(&mut h, "書き出す");
            wait(&mut h, |s| {
                s.doc.as_ref().unwrap().export.label() != "書き出し中"
            });
            assert_eq!(doc(&h).export.label(), "書き出し完了");
            let png = image::open(exported_still(&dir)).unwrap().into_rgba8();

            assert_eq!(
                png.into_raw(),
                h.state()
                    .gpu
                    .as_ref()
                    .unwrap()
                    .renderer
                    .frame(&saved, 0.)
                    .unwrap()
            );
        }
    }

    #[test]
    fn placement_workflow() {
        for width in [1280., 820.] {
            let path = root();
            let state = egui_kittest::wgpu::create_render_state(
                setup(),
                egui_wgpu::RendererOptions::PREDICTABLE,
            );
            let app = Studio::new(
                path.join("config"),
                path.join("projects"),
                Some(state.clone()),
            );
            let mut h = Harness::builder()
                .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                    state,
                ))
                .with_theme(Theme::Light)
                .with_context_setup(style)
                .with_size(vec2(width, 900.))
                .build_ui_state(studio_ui, app);
            let p = Project::new("街灯の道".into(), 640, 400).unwrap();
            let dir = path.join("街灯の道");
            storage::Writer::new(dir.clone())
                .submit(&p, Mode::Create)
                .recv()
                .unwrap()
                .unwrap();
            h.state_mut().open(dir.clone());
            wait(&mut h, |s| s.doc.is_some());
            press(&mut h, "並べて複製");
            press(&mut h, "街灯を追加");
            assert_eq!(doc(&h).screen_id(), "nodes");
            let id = doc(&h).selection()[0];
            assert_eq!(id.0, Kind::Object);
            let node = placement::generator(&frame(doc(&h).displayed()), id).unwrap();
            let copies = |h: &H| placement::poses(&frame(doc(h).displayed()), node);
            let initial = copies(&h);
            assert!(h.query_all_by_label("一つだけ直す").next().is_none());
            let f = frame(doc(&h).displayed());
            let m = render::scene::projection_for(&f, id, 640, 400).unwrap();
            let [x, z, y] = initial[5].offset.map(|v| v as f32);
            let q = m.project_point3(glam::Vec3::new(x, y, z));
            let rect = doc(&h).rect;
            let size = vec2(640., 400.) * (rect.width() / 640.).min(rect.height() / 400.);
            let point = rect.center() + vec2(q.x, -q.y) * size * 0.5;
            h.hover_at(point);
            h.step();
            h.drag_at(point);
            h.step();
            h.hover_at(point + vec2(24., -12.));
            h.step();
            assert_ne!(initial, copies(&h));
            h.key_press(Key::Escape);
            h.step();
            h.drop_at(point + vec2(24., -12.));
            h.run_steps(4);
            assert_eq!(initial, copies(&h));
            h.hover_at(point);
            h.step();
            h.drag_at(point);
            h.step();
            h.hover_at(point + vec2(12., -10.));
            h.step();
            h.hover_at(point + vec2(20., -14.));
            h.step();
            h.drop_at(point + vec2(20., -14.));
            h.run_steps(4);
            assert_ne!(initial[5].offset, copies(&h)[5].offset);
            h.get_by_role_and_label(accesskit::Role::Button, "色")
                .scroll_to_me();
            h.run_steps(12);
            h.get_by_role_and_label(accesskit::Role::Button, "色")
                .click();
            h.run_steps(4);
            h.query_all_by_label("色相環").last().unwrap().click();
            h.run_steps(4);
            key(&mut h, Key::Enter);
            let edited = copies(&h);
            assert_eq!(initial[..5], edited[..5]);
            assert!(edited[5].color.is_some());
            assert_ne!(initial[5].offset, edited[5].offset);
            press(&mut h, "先頭に追加");
            assert_eq!(copies(&h)[1..], edited);
            let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/nodes");
            fs::create_dir_all(&out).unwrap();
            drain(&h);
            h.render()
                .unwrap()
                .save(out.join(format!("street-{width}.png")))
                .unwrap();
            press(&mut h, "末尾を減らす");
            let [x, z, y] = copies(&h)[0].offset.map(|v| v as f32);
            let q = m.project_point3(glam::Vec3::new(x, y, z));
            let first = rect.center() + vec2(q.x, -q.y) * size * 0.5;
            h.hover_at(first);
            h.step();
            h.drag_at(first);
            h.step();
            h.drop_at(first);
            h.run_steps(3);
            assert!(copies(&h).iter().all(|p| p.color.is_none()));
            press(&mut h, "選んだものに付け直す");
            assert_eq!(copies(&h)[0].color, edited[5].color);
            ctrl(&mut h, Key::Z);
            assert!(copies(&h).iter().all(|p| p.color.is_none()));
            press(&mut h, "選んだものに付け直す");
            command(&mut h, "立体の形");
            press(&mut h, "分岐");
            assert_eq!(
                placement::value(&frame(doc(&h).displayed()), node, "form"),
                Some(&Value::Choice("branch".into()))
            );
            press(&mut h, "点と面を確かめる");
            press(&mut h, "面の向き");
            press(&mut h, "並べて複製");
            for (button, layout) in [("図形を追加", "格子"), ("文字を追加", "円")] {
                press(&mut h, button);
                press(&mut h, layout);
                // 文字は右上、格子は足元に置き、立体の動きと見分ける。
                let layer = doc(&h).selection()[0];
                let (x, y) = if layout == "円" {
                    (526., 114.)
                } else {
                    (110., 308.)
                };
                h.state_mut().doc.as_mut().unwrap().apply_ops(vec![
                    Op::Set(layer.at("position.x"), Value::Number(x)),
                    Op::Set(layer.at("position.y"), Value::Number(y)),
                ]);
                h.run_steps(4);
                let f = frame(doc(&h).displayed());
                let n = placement::generator(&f, doc(&h).selection()[0]).unwrap();
                assert_eq!(
                    placement::value(&f, n, "layout"),
                    Some(&Value::Choice(
                        if layout == "円" { "circle" } else { "grid" }.into()
                    ))
                );
            }
            h.get_by_value("文字").scroll_to_me();
            h.run_steps(12);
            h.get_by_value("文字").click();
            h.run_steps(4);
            h.get_by_role(eframe::egui::accesskit::Role::ListBox)
                .get_by_label("街灯")
                .click();
            h.run_steps(4);
            assert_eq!(doc(&h).selection(), vec![id]);
            // 文字から街灯に戻ると、文字や筆の設定が残らない。
            for label in ["文字を打ち替える", "書体", "筆を選ぶ", "ブラシの太さ"]
            {
                assert!(h.query_all_by_label(label).next().is_none(), "{label}");
            }
            press(&mut h, "先頭に追加");
            assert_eq!(copies(&h)[1].color, edited[5].color);
            ctrl(&mut h, Key::S);
            idle(&mut h);
            let reopened = storage::open(&dir).unwrap();
            assert_eq!(placement::poses(&frame(&reopened), node), copies(&h));
            assert_eq!(reopened.layers().len(), doc(&h).displayed().layers().len());
            assert!(doc(&h).error.is_empty(), "{}", doc(&h).error);
            drain(&h);
            h.render()
                .unwrap()
                .save(out.join(format!("mixed-{width}.png")))
                .unwrap();
            press(&mut h, "列全体を上下に動かす");
            let (button, kind) = if width > 1000. {
                ("ばねで揺らす", "spring")
            } else {
                ("流れに乗せる", "flow")
            };
            click(&mut h, button);
            let motion = doc(&h)
                .editor
                .project()
                .items(Kind::Node)
                .find(|i| matches!(i.values.get("op"),Some(Value::Choice(op)) if op==kind))
                .unwrap()
                .id;
            let count = |s: &Studio| {
                theo_core::eval::dynamics::saved(
                    s.doc
                        .as_ref()
                        .unwrap()
                        .editor
                        .project()
                        .item(motion)
                        .unwrap(),
                    "bake",
                )
                .len()
            };
            click(&mut h, "動きを固定");
            wait(&mut h, |s| count(s) == 181);
            click(&mut h, "終わりへ");
            assert_eq!(doc(&h).editor.project().workspace.time, 3.);
            click(&mut h, "90コマ目へ");
            assert_eq!(doc(&h).editor.project().workspace.time, 1.5);
            drain(&h);
            h.render()
                .unwrap()
                .save(out.join(format!("motion-{width}.png")))
                .unwrap();
            click(&mut h, "今のコマから固定解除");
            assert_eq!(count(h.state()), 90);
            click(&mut h, "向きを反転");
            h.run_steps(4);
            click(&mut h, "動きを固定");
            wait(&mut h, |s| count(s) == 181);
            ctrl(&mut h, Key::S);
            idle(&mut h);
            let reopened = storage::open(&dir).unwrap();
            let i = reopened.item(motion).unwrap();
            let current = theo_core::eval::dynamics::saved(i, "bake");
            let old = theo_core::eval::dynamics::saved(i, "previousBake");
            assert_eq!(current[..90], old[..90]);
            assert_ne!(current[90], old[90]);
            click(&mut h, "前の動きと入れ替える");
            assert_eq!(
                theo_core::eval::dynamics::saved(
                    doc(&h).editor.project().item(motion).unwrap(),
                    "bake"
                ),
                old
            );
        }
    }
}

use crate::ui::{motion as timeline, nodes as waves};
use theo_core::{FIRST, Grant, Id as Target, Item, Kind, Op, Origin, Value};

fn height(d: &mut Doc) -> (Value, &'static str) {
    let row = d
        .rows()
        .into_iter()
        .find(|r| r.field.name == "position.y")
        .unwrap();
    (row.value, row.source)
}

#[test]
fn join_delete_only_the_key() {
    let mut h = ready();
    click(&mut h, "追加");
    click(&mut h, "球");
    let ball = doc(&h).selection()[0];
    let height = ball.at("position.y");
    click(&mut h, "高さをここから記録");
    assert_eq!(doc(&h).editor.project().keys(&height).len(), 1);
    key(&mut h, Key::Delete);
    let p = doc(&h).editor.project();
    assert!(p.item(ball).is_ok());
    assert!(p.keys(&height).is_empty());
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().keys(&height).len(), 1);
}

#[test]
fn join_height_and_return() {
    let mut h = ready();
    click(&mut h, "追加");
    click(&mut h, "球");
    let d = h.state_mut().doc.as_mut().unwrap();
    let ball = d.selection()[0];
    let a = ball.at("position.y");
    d.apply_ops(vec![Op::PutKey(theo_core::Key::new(
        0,
        a.clone(),
        0.0.into(),
        Value::Number(3.),
    ))]);
    timeline::seek(d, 0.5);
    d.apply_ops(waves::connect(d.editor.project(), ball, None));
    assert_eq!(height(d), (Value::Number(1.), "計算"));
    let first = d.editor.project().items(Kind::Node).next().unwrap().id;
    d.apply_ops(waves::connect(d.editor.project(), ball, None));
    let second = d
        .editor
        .project()
        .items(Kind::Node)
        .find(|n| n.id != first)
        .unwrap()
        .id;
    d.apply_ops(vec![Op::Set(second.at("input"), Value::Number(2.))]);
    assert_eq!(height(d).0, Value::Number(2.));
    d.apply_ops(waves::connect(d.editor.project(), ball, Some(first)));
    assert_eq!(height(d).0, Value::Number(1.));
    let edits = timeline::transform(d, vec![Op::Set(a.clone(), Value::Number(1.25))]).unwrap();
    d.preview_ops(edits.clone());
    assert_eq!(height(d).0, Value::Number(1.25));
    d.cancel();
    assert_eq!(height(d).0, Value::Number(1.));
    d.apply_ops(edits);
    assert_eq!(height(d), (Value::Number(1.25), "計算＋手直し"));
    let corr = d
        .editor
        .project()
        .items(Kind::Correction)
        .next()
        .unwrap()
        .id;
    let wire = d.editor.project().items(Kind::Wire).next().unwrap().id;
    d.apply_ops(vec![Op::Set(corr.at("enabled"), Value::Bool(false))]);
    assert_eq!(height(d).0, Value::Number(1.));
    d.apply_ops(vec![Op::Remove(wire)]);
    assert_eq!(height(d), (Value::Number(3.), "キー"));
    d.history(true);
    d.history(true);
    assert_eq!(height(d).0, Value::Number(1.25));
    let view = d.editor.project().workspace.clone();
    key(&mut h, Key::Num2);
    key(&mut h, Key::Escape);
    assert_eq!(doc(&h).screen_id(), "scene");
    assert_eq!(doc(&h).selection(), [ball]);
    let ws = &doc(&h).editor.project().workspace;
    assert_eq!((ws.time, ws.pan, ws.zoom), (view.time, view.pan, view.zoom));
    key(&mut h, Key::J);
    assert_eq!(doc(&h).editor.project().workspace.time, view.time);
    key(&mut h, Key::Escape);
    let d = h.state_mut().doc.as_mut().unwrap();
    assert_eq!(d.selection(), [ball]);
    d.visit("compare");
    key(&mut h, Key::Escape);
    assert_eq!(doc(&h).screen_id(), "scene");
    assert_eq!(doc(&h).selection(), [ball]);
}

#[test]
fn join_picture() {
    let path = root();
    let state = p0::screen_state();
    let mut h = Harness::builder()
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            state.clone(),
        ))
        .with_step_dt(1. / 30.)
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(path.join("config"), path.join("projects"), Some(state)),
        );
    let output = |h: &H| {
        let p = doc(h).displayed();
        h.state()
            .gpu
            .as_ref()
            .unwrap()
            .renderer
            .frame(p, p.workspace.time)
            .unwrap()
    };
    let folder = path.join("浮標");
    let e = buoy();
    let ball = Target(Kind::Object, 1);
    let sky = Target(Kind::Sky, 1);
    let slot = Target(Kind::Binding, 1);
    storage::Writer::new(folder.clone())
        .submit(e.project(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    h.state_mut().open(folder.clone());
    wait(&mut h, |s| s.doc.as_ref().is_some_and(|d| d.path == folder));
    assert_eq!(doc(&h).screen_id(), "scene");
    click(&mut h, "全体を表示");
    h.run_steps(6);
    assert!(doc(&h).editor.project().workspace.zoom > 1.);
    click(&mut h, "追加するレイヤーを選ぶ");
    click(&mut h, "立体に描く");
    assert_eq!(doc(&h).screen_id(), "canvas");
    assert_eq!(doc(&h).state.drawing.mode, "surface");
    // メニューから絵にポインターを戻し、描画欄の配置が落ち着いてから球の中心を押す。
    h.hover_at(doc(&h).rect.center());
    h.run_steps(6);
    drawing::drag(&mut h, Vec2::ZERO, vec2(24., 0.));
    let d = h.state_mut().doc.as_mut().unwrap();
    let ink = d
        .editor
        .project()
        .items(Kind::Paint)
        .find(|i| i.link("object") == Some(ball))
        .unwrap_or_else(|| panic!("球に加筆できませんでした。{}", d.error))
        .link("layer")
        .unwrap();
    assert!(!d.editor.project().layer(ink).unwrap().tiles().is_empty());
    let d = h.state_mut().doc.as_mut().unwrap();
    // 中央に入る三角形が球の後ろに隠れないよう、先に球を横へ寄せる。
    let x = ball.at("position.x");
    let original_x = d.editor.project().read_value(&x).unwrap();
    d.apply_ops(vec![Op::Set(x.clone(), Value::Number(1.5))]);
    let before_import = output(&h);
    let d = h.state_mut().doc.as_mut().unwrap();
    let file = path.join("三角.glb");
    let triangle = triangle_glb();
    let warnings = render::scene::Model::read(&triangle, 0, 0.).warnings;
    assert!(warnings.is_empty(), "{warnings:?}");
    fs::write(&file, triangle).unwrap();
    assert!(REG.route(
        d,
        &incoming::Target::Screen("scene"),
        incoming::Input::File(file),
        Pos2::ZERO
    ));
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .unwrap()
            .editor
            .project()
            .items(Kind::Object)
            .any(|i| i.link("model").is_some())
    });
    let d = h.state_mut().doc.as_mut().unwrap();
    let model = d
        .editor
        .project()
        .items(Kind::Object)
        .find(|i| i.link("model").is_some())
        .unwrap()
        .id;
    assert_eq!(
        d.editor.project().read_value(&x).unwrap(),
        Value::Number(1.5)
    );
    assert!(!d.editor.project().layer(ink).unwrap().tiles().is_empty());
    assert!(before_import != output(&h), "三角形が絵に現れません");
    let d = h.state_mut().doc.as_mut().unwrap();
    d.apply_ops(vec![
        Op::Set(x, original_x),
        Op::Set(model.at("position.x"), Value::Number(-1.6)),
    ]);
    d.select([ball]);
    d.state.screen = Some("scene");
    let a = ball.at("position.y");
    d.apply_ops(vec![
        Op::PutKey(theo_core::Key::new(
            0,
            a.clone(),
            0.0.into(),
            Value::Number(0.),
        )),
        Op::PutKey(theo_core::Key::new(
            0,
            a.clone(),
            1.0.into(),
            Value::Number(0.4),
        )),
    ]);
    timeline::seek(d, 0.5);
    click(&mut h, "タイムライン");
    // 時間を見ながら、配置の三つの値を送らずに選べる。
    let clip = doc(&h).height_record_clip;
    for title in ["位置", "回転", "大きさ"] {
        assert!(
            h.query_all_by_label(title)
                .any(|n| clip.contains_rect(n.rect())),
            "{title} {clip:?}"
        );
    }
    key(&mut h, Key::Space);
    assert!(doc(&h).state.playing);
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().displayed().workspace.time > 0.5
    });
    key(&mut h, Key::Space);
    assert!(!doc(&h).state.playing);
    assert!(doc(&h).editor.project().workspace.time > 0.5);
    timeline::seek(h.state_mut().doc.as_mut().unwrap(), 0.5);
    click(&mut h, "全体を表示");
    assert!(doc(&h).editor.project().workspace.zoom > 1.);
    click(&mut h, "タイムラインを閉じる");
    height_menu(&mut h);
    click(&mut h, "高さを波で動かす");
    let d = h.state_mut().doc.as_mut().unwrap();
    assert_eq!(height(d).1, "計算");
    let ops = timeline::transform(d, vec![Op::Set(a.clone(), Value::Number(0.35))]).unwrap();
    d.apply_ops(ops);
    click(&mut h, "全体を表示");
    h.step();
    let boundary = |h: &H| h.get_by_label("設定の高さを変える").rect().center().y;
    assert_eq!(
        height(h.state_mut().doc.as_mut().unwrap()).1,
        "計算＋手直し"
    );
    aligned_numbers(&h, &["振れ幅", "周期（秒）", "ずれ（度）"]);
    for label in ["振れ幅", "周期（秒）", "ずれ（度）"] {
        assert!(
            h.get_by_label(label).rect().bottom() < boundary(&h),
            "{label}"
        );
    }
    assert_eq!(h.ctx.content_rect().size(), vec2(1280., 800.));
    let d = doc(&h);
    assert!(d.texture.is_some() && d.error.is_empty(), "{}", d.error);
    let center = d.rect.center();
    drain(&h);
    let screen = h.render().unwrap();
    // 絵の中央付近に、浮標か空の青がまとまって見える。
    let blue = (-40..40)
        .flat_map(|y| (-40..40).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let [r, _, b, _] = screen
                .get_pixel((center.x as i32 + x) as u32, (center.y as i32 + y) as u32)
                .0;
            b.saturating_sub(r) > 20
        })
        .count();
    assert!(blue > 100, "浮標と空が見えません（青い画素 {blue}）");
    h.set_size(vec2(960., 600.));
    h.step();
    assert_eq!(h.ctx.content_rect().size(), vec2(960., 600.));
    click(&mut h, "全体を表示");
    let row = h.get_by_label("浮標を隠す").rect();
    assert!(row.top() >= doc(&h).layer_rows_rect.top());
    assert!(row.bottom() <= h.get_by_label("タイムライン").rect().top());
    h.get_by_label("ずれ（度）").scroll_to_me();
    let _ = h.run_ok();
    assert!(h.get_by_label("ずれ（度）").rect().bottom() < boundary(&h));
    click(&mut h, "選択したレイヤーを編集");
    h.get_by_label("付け直す");
    let action = "このレイヤーの案を頼む";
    assert!(h.query_by_label(action).is_some());
    key(&mut h, Key::Escape);
    h.run_steps(5);
    assert!(h.query_by_label(action).is_none());
    assert!(h.get_by_label("振れ幅").rect().bottom() < boundary(&h));
    assert!(h.get_by_label("追加するレイヤーを選ぶ").rect().top() > boundary(&h));
    h.set_size(vec2(1280., 800.));
    h.run_steps(5);
    key(&mut h, Key::Num2);
    references::pasted(&mut h);
    references::opposite_pair(&mut h);
    click(&mut h, "光　灯台");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().state.references.loaded()
    });
    click(&mut h, "絵を測る");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().state.references.measured()
    });
    let color = doc(&h).state.references.study_color();
    click(&mut h, "作品で試す");
    click(&mut h, &format!("空 夕方　空の上部を {color} に"));
    assert_eq!(doc(&h).screen_id(), "compare");
    wait(&mut h, |s| s.doc.as_ref().unwrap().state.compare.ready());
    let p = doc(&h).editor.project();
    let sky_plan = p.items(Kind::Variant).next().unwrap().id;
    let alternative = p.variant(sky_plan).unwrap().overlay().unwrap();
    assert_ne!(
        alternative.read_value(&sky.at("top")),
        p.read_value(&sky.at("top"))
    );
    assert_eq!(alternative.keys(&a), p.keys(&a));
    assert_eq!(
        alternative.layer(ink).unwrap().tiles(),
        p.layer(ink).unwrap().tiles()
    );
    assert_eq!(alternative.items(Kind::Wire).count(), 1);
    assert_eq!(alternative.items(Kind::Correction).count(), 1);
    click(&mut h, "作品に戻る");
    let d = h.state_mut().doc.as_mut().unwrap();
    assert_eq!(d.screen_id(), "scene");
    assert_eq!(d.selection(), [ball]);
    let movie = path.join("波.mp4");
    fs::write(&movie, include_bytes!("../../../../media/fixtures/gap.mp4")).unwrap();
    key(&mut h, Key::Num2);
    references::add_path(&mut h, &movie);
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .unwrap()
            .editor
            .project()
            .items(Kind::Reference)
            .count()
            == 3
    });
    references::at(&mut h, 0.);
    click(&mut h, "次のコマ");
    references::at(&mut h, 0.1);
    key(&mut h, Key::Escape);
    let d = h.state_mut().doc.as_mut().unwrap();
    assert_eq!(d.selection(), [ball]);
    let p = d.editor.project();
    let before = p.read_value(&slot.at("color")).unwrap();
    let request = theo_assist::Draft::new(
        p,
        FIRST,
        &[ball, slot].into(),
        Grant {
            origin: Origin::Ai,
            direct: false,
            ..Grant::manual()
        },
        "色を暖かくして".into(),
    )
    .unwrap()
    .prepare()
    .unwrap();
    let mark = |id| {
        request
            .marks()
            .iter()
            .find(|(_, v)| **v == id)
            .unwrap()
            .0
            .clone()
    };
    let response = serde_json::json!({"edits":[
        {"op":"set","target":mark(slot),"field":"color","value":[1.0,0.35,0.1,1.0],"seconds":null},
        {"op":"set","target":mark(ball),"field":"visible","value":false,"seconds":null}
    ]});
    let reply = theo_assist::parse(&response.to_string()).unwrap();
    d.apply_ops(vec![Op::Set(ball.at("rotation.y"), Value::Number(12.))]);
    let id = request
        .propose(&mut d.editor, &reply, &Default::default())
        .unwrap()
        .variant
        .unwrap();
    d.changed();
    let variant = d.editor.project().variant(id).unwrap();
    assert_eq!(variant.batch.ops.len(), 2);
    let color_id = variant
        .batch
        .ops
        .iter()
        .find(|(_, op)| matches!(op,Op::Set(addr,_) if *addr==slot.at("color")))
        .unwrap()
        .0;
    d.state.compare.open_variant(id);
    d.visit("compare");
    h.run_steps(5);
    wait(&mut h, |s| s.doc.as_ref().unwrap().state.compare.ready());
    let d = h.state_mut().doc.as_mut().unwrap();
    d.editor
        .accept(id, [color_id].into(), String::new(), &Grant::manual())
        .unwrap();
    d.changed();
    assert_eq!(
        d.editor.project().read_value(&slot.at("color")).unwrap(),
        Value::Color([1., 0.35, 0.1, 1.])
    );
    assert_eq!(
        d.editor.project().read_value(&ball.at("visible")).unwrap(),
        Value::Bool(true)
    );
    click(&mut h, "作品に戻る");
    ctrl(&mut h, Key::Z);
    assert_eq!(
        doc(&h)
            .editor
            .project()
            .read_value(&slot.at("color"))
            .unwrap(),
        before
    );
    ctrl(&mut h, Key::S);
    idle(&mut h);
    assert!(!doc(&h).dirty);
    h.state_mut().finish_leave();
    assert!(h.state().doc.is_none());
    h.state_mut().open(folder);
    assert!(h.state().doc.is_some(), "{}", h.state().error);
    assert_eq!(doc(&h).screen_id(), "scene");
    h.step();
    let d = h.state_mut().doc.as_mut().unwrap();
    assert_eq!(d.selection(), [ball]);
    assert_eq!(height(d), (Value::Number(0.35), "計算＋手直し"));
    let p = d.editor.project();
    assert_eq!(p.workspace.time, 0.5);
    assert_eq!(p.keys(&a).len(), 2);
    assert!(p.item(model).unwrap().link("model").is_some());
    assert_eq!(p.items(Kind::Reference).count(), 3);
    assert_eq!(
        p.read_value(&ball.at("rotation.y")).unwrap(),
        Value::Number(12.)
    );
    assert!(!p.layer(ink).unwrap().tiles().is_empty());
    assert_eq!(p.items(Kind::Variant).count(), 2);
    let overlay = p.variant(id).unwrap().overlay().unwrap();
    assert_eq!(overlay.keys(&a), p.keys(&a));
    assert_eq!(
        overlay.layer(ink).unwrap().tiles(),
        p.layer(ink).unwrap().tiles()
    );
    assert_eq!(overlay.items(Kind::Wire).count(), 1);
    assert_eq!(overlay.items(Kind::Correction).count(), 1);

    let scroll_click = |h: &mut H, label: &str| {
        reveal(h, label, Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.)));
        click(h, label);
    };
    scroll_click(&mut h, "並べて複製");
    scroll_click(&mut h, "図形を追加");
    scroll_click(&mut h, "格子");
    let layer = doc(&h).selection()[0];
    let y = layer.at("position.y");
    let base = doc(&h).displayed().read_value(&y).unwrap();
    scroll_click(&mut h, "列全体を上下に動かす");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().state.nodes.socket.is_some()
    });
    let a = doc(&h).state.nodes.socket.unwrap();
    assert!(a.y > doc(&h).rect.bottom());
    let b = a - vec2(105., 0.);
    h.hover_at(a);
    h.step();
    h.drag_at(a);
    h.step();
    h.hover_at(b);
    h.step();
    h.drop_at(b);
    h.run_steps(5);
    h.event(Event::Text("HLSL".into()));
    h.step();
    h.key_press(Key::Enter);
    h.run_steps(6);
    let node = doc(&h)
        .displayed()
        .items(Kind::Wire)
        .find(|w| w.address("to") == Ok(&y))
        .unwrap()
        .address("from")
        .unwrap()
        .0;
    let before = output(&h);
    let code = "float f(float x) { return x + 32; }";
    h.get_by_role(eframe::egui::accesskit::Role::MultilineTextInput)
        .click();
    h.run_steps(3);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(2);
    h.event(Event::Paste(code.into()));
    h.run_steps(4);
    scroll_click(&mut h, "絵に反映");
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .unwrap()
            .editor
            .project()
            .read_value(&node.at("source"))
            == Ok(Value::Text(code.into()))
    });
    let after = output(&h);
    assert!(before != after);
    let p = doc(&h).displayed();
    assert_eq!(p.read_value(&y).unwrap(), base);
    let mut cache = theo_core::Cache::default();
    let f = theo_core::evaluate(p, FIRST, p.workspace.time.into(), &mut cache).unwrap();
    assert_eq!(
        f.values[&y].value,
        Value::Number(base.number().unwrap() + 32.)
    );
    let generator = theo_core::placement::generator(f, layer).unwrap();
    assert!(theo_core::placement::poses(f, generator).len() > 1);
    let png = render::png(p, p.workspace.time).unwrap();
    assert!(image::load_from_memory(&png).unwrap().to_rgba8().as_raw() == &after);
    for size in [vec2(1280., 800.), vec2(900., 650.)] {
        h.set_size(size);
        h.step();
        click(&mut h, "全体を表示");
        assert_eq!(h.ctx.content_rect().size(), size);
        reveal(&mut h, "線を外す", Rect::from_min_size(Pos2::ZERO, size));
    }
    ctrl(&mut h, Key::Z);
    assert!(before == output(&h));
    h.state_mut().doc.as_mut().unwrap().history(false);
    h.step();
    assert!(after == output(&h));
    ctrl(&mut h, Key::S);
    idle(&mut h);
    let saved = storage::open(&doc(&h).path).unwrap();
    assert!(
        h.state()
            .gpu
            .as_ref()
            .unwrap()
            .renderer
            .frame(&saved, saved.workspace.time)
            .unwrap()
            == after
    );
}

#[test]
fn nodes_layer_opacity_preview_and_return() {
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    let p = d.editor.project();
    let a = p.layers()[0].uid().at("opacity");
    let node = p.next_id(Kind::Node);
    let wire = p.next_id(Kind::Wire);
    d.apply_ops(vec![
        Op::PutKey(theo_core::Key::new(
            0,
            a.clone(),
            0.0.into(),
            Value::Number(200.),
        )),
        Op::Create(
            Item::new(node, Some(FIRST))
                .with("op", Value::Choice("constant".into()))
                .with("input", Value::Number(0.4)),
        ),
        Op::Create(
            Item::new(wire, Some(FIRST))
                .with("from", Value::Address(node.at("out")))
                .with("to", Value::Address(a.clone())),
        ),
    ]);
    let read = |d: &mut Doc| {
        d.rows_for(vec![a.0])
            .into_iter()
            .find(|row| row.field.name == "opacity")
            .unwrap()
            .value
    };
    assert_eq!(read(d), Value::Number(102.));
    let edit = Op::Set(a.clone(), Value::Number(120.));
    assert!(waves::correct(d, std::slice::from_ref(&edit), true));
    assert_eq!(read(d), Value::Number(120.));
    d.cancel();
    assert_eq!(read(d), Value::Number(102.));
    assert!(waves::correct(d, &[edit], false));
    assert_eq!(read(d), Value::Number(120.));
    d.history(true);
    assert_eq!(read(d), Value::Number(102.));
    h.run_steps(6);
    click(&mut h, "選択したレイヤーを編集");
    click(&mut h, "計算を見る");
    h.run_steps(6);
    click(&mut h, "線を外す");
    let d = h.state_mut().doc.as_mut().unwrap();
    assert_eq!(read(d), Value::Number(200.));
    assert_eq!(d.editor.project().layers()[0].opacity, 255);
    ctrl(&mut h, Key::Z);
    assert_eq!(
        read(h.state_mut().doc.as_mut().unwrap()),
        Value::Number(102.)
    );
}

#[test]
fn join_layer_list() {
    fn object_row(h: &H) -> egui_kittest::Node<'_> {
        // スクロール前は行が上下に隠れていても、一覧の列で識別できる。
        let rows = doc(h).layer_rows_rect;
        let mut matches = h.query_all_by_label("目印").filter(|n| {
            n.accesskit_node().role() == accesskit::Role::Button
                && rows.x_range().contains(n.rect().center().x)
        });
        let row = matches.next().expect("一覧に目印がない");
        assert!(matches.next().is_none(), "一覧に目印が複数ある");
        row
    }

    let path = root();
    let folder = path.join("水辺");
    let mut e = Editor::new(Project::new("水辺".into(), 320, 200).unwrap());
    for i in 1u8..=10 {
        let title = format!("水面{i}");
        e.edit(if i == 1 {
            Edit::Rename(title)
        } else {
            Edit::Add(title)
        })
        .unwrap();
        e.workspace().brush.color = [48, 100 + i * 8, 185];
        e.workspace().brush.diameter = 4.;
        let y = 130. + f32::from(i) * 6.;
        e.begin([10. + f32::from(i) * 5., y]).unwrap();
        e.line([300. - f32::from(i) * 7., y - 3.]).unwrap();
        e.finish(false);
    }
    let camera = Target(Kind::Camera, 1);
    let sky = Target(Kind::Sky, 1);
    let mut ops = vec![
        Op::Create(Item::new(sky, Some(FIRST)).with("top", Value::Color([0.06, 0.27, 0.48, 1.]))),
        Op::Set(FIRST.at("sky"), Value::Ref(Some(sky))),
        Op::Create(
            Item::new(Target(Kind::Material, 1), None)
                .with("color", Value::Color([0.03, 0.45, 0.53, 1.])),
        ),
        Op::Create(
            Item::new(Target(Kind::Material, 2), None)
                .with("color", Value::Color([1., 0.24, 0.04, 1.])),
        ),
        Op::Create(Item::new(camera, Some(FIRST)).with("position.z", Value::Number(6.))),
        Op::Set(FIRST.at("camera"), Value::Ref(Some(camera))),
        Op::Layer(
            Box::new(theo_core::Layer::screen(
                11,
                FIRST,
                "岸辺".into(),
                theo_core::Content::Scene3D,
            )),
            8,
        ),
    ];
    for i in 1..=10 {
        ops.push(Op::Create(
            Item::new(Target(Kind::Object, i), Some(FIRST))
                .with("name", Value::Text(format!("浮き{i}")))
                .with("shape", Value::Choice("sphere".into()))
                .with("size", Value::Vec3([0.48; 3]))
                .with("position.x", Value::Number((i as f64 - 5.5) * 0.65))
                .with("position.y", Value::Number((i as f64 * 0.7).sin() * 0.35)),
        ));
        let material = Target(Kind::Material, if i == 2 { 2 } else { 1 });
        ops.push(Op::Create(
            Item::new(Target(Kind::Binding, i), Some(FIRST))
                .with("object", Value::Ref(Some(Target(Kind::Object, i))))
                .with("material", Value::Ref(Some(material))),
        ));
    }
    e.manual(ops).unwrap();
    assert_eq!(
        e.project()
            .layers()
            .iter()
            .filter(|l| !l.tiles().is_empty())
            .count(),
        10
    );
    storage::Writer::new(folder.clone())
        .submit(e.project(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let state = p0::screen_state();
    let mut h = Harness::builder()
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            state.clone(),
        ))
        .with_step_dt(1. / 30.)
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(path.join("config"), path.join("projects"), Some(state)),
        );
    h.state_mut().open(folder);
    h.run_steps(8);
    h.state_mut().doc.as_mut().unwrap().saved_at = "2026/01/01 09:00".into();
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/join");
    fs::create_dir_all(&out).unwrap();
    click(&mut h, "全体を表示");
    let target = Target(Kind::Object, 2);
    click(&mut h, "浮き2");
    assert_eq!(doc(&h).selection(), [target]);
    assert_eq!(doc(&h).editor.project().workspace.selected, 11);
    click(&mut h, "物の名前");
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(4);
    h.event(Event::Text("仮の名前".into()));
    h.step();
    key(&mut h, Key::Escape);
    assert_eq!(doc(&h).selection(), [target]);
    assert_eq!(
        doc(&h)
            .editor
            .project()
            .read_value(&target.at("name"))
            .unwrap(),
        Value::Text("浮き2".into())
    );
    click(&mut h, "物の名前");
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(4);
    h.event(Event::Text("目印".into()));
    h.step();
    drain(&h);
    h.render()
        .unwrap()
        .save(out.join("layers-rename.png"))
        .unwrap();
    key(&mut h, Key::Enter);
    assert_eq!(
        doc(&h)
            .editor
            .project()
            .read_value(&target.at("name"))
            .unwrap(),
        Value::Text("目印".into())
    );
    assert!(h.get_by_label("岸辺").rect().bottom() <= h.get_by_label("浮き1").rect().top());
    assert!(h.get_by_label("浮き10").rect().bottom() <= h.get_by_label("水面8").rect().top());
    // 物の選択で一覧がスクロールしているので、先頭の層を表示してから測る。
    h.get_by_label("水面10").scroll_to_me();
    h.run_steps(4);
    let from = h.get_by_label("水面10").rect().center();
    let to = h.get_by_label("水面9").rect().center_bottom() - vec2(0., 3.);
    p0::drag(&mut h, from, to);
    assert_eq!(doc(&h).editor.project().layers()[10].name, "水面9");
    assert_eq!(doc(&h).editor.project().layers()[9].name, "水面10");
    drain(&h);
    h.render()
        .unwrap()
        .save(out.join("layers-reordered.png"))
        .unwrap();
    object_row(&h).scroll_to_me();
    h.run_steps(15);
    object_row(&h).click();
    h.run_steps(4);
    assert_eq!(doc(&h).selection(), [target]);
    assert_eq!(doc(&h).editor.project().workspace.selected, 11);
    height_menu(&mut h);
    click(&mut h, "高さを波で動かす");
    assert_eq!(height(h.state_mut().doc.as_mut().unwrap()).1, "計算");
    for (width, height) in [(1280, 800), (960, 600)] {
        h.set_size(vec2(width as f32, height as f32));
        h.run_steps(4);
        click(&mut h, "全体を表示");
        h.hover_at(pos2(400., 300.));
        h.run_steps(12);
        let opacity_bottom = h
            .query_all_by_role(accesskit::Role::Slider)
            .find(|n| n.accesskit_node().label().as_deref() == Some("レイヤーの不透明度"))
            .unwrap()
            .rect()
            .bottom();
        let rows = doc(&h).layer_rows_rect;
        let top = rows.top();
        let bottom = rows.bottom();
        assert!(top >= opacity_bottom && bottom <= h.get_by_label("タイムライン").rect().top());
        let row = object_row(&h).rect();
        assert!(row.top() >= top && row.bottom() <= bottom);
        let row_rect = |name: &str| {
            if name == "目印" {
                row
            } else {
                h.get_by_label(name).rect()
            }
        };
        let mut names = vec!["水面9".to_owned(), "水面10".to_owned(), "岸辺".to_owned()];
        names.extend((1..=10).map(|i| {
            if i == 2 {
                "目印".to_owned()
            } else {
                format!("浮き{i}")
            }
        }));
        let visible = names
            .iter()
            .filter(|n| {
                let r = row_rect(n);
                r.top() >= top && r.bottom() <= bottom
            })
            .count();
        assert!(
            rows.height() >= 5. * row.height(),
            "{width}: 一覧 {rows:?} 選択行 {row:?}"
        );
        assert!(
            visible >= 5,
            "{width}: {visible}行 一覧 {rows:?} 選択行 {row:?}"
        );
        for name in &names {
            let r = row_rect(name);
            assert!(
                r.bottom() <= top + 3. || r.top() >= top,
                "{width}: {name} {r:?} 一覧 {rows:?}"
            );
        }
        drain(&h);
        let image = h.render().unwrap();
        assert_eq!(image.dimensions(), (width, height));
        image.save(out.join(format!("layers-{width}.png"))).unwrap();
    }
    height_menu(&mut h);
    click(&mut h, "波で動かすのをやめる");
    assert!(doc(&h).editor.project().items(Kind::Wire).next().is_none());
    ctrl(&mut h, Key::Z);
    assert_eq!(height(h.state_mut().doc.as_mut().unwrap()).1, "計算");
    h.set_size(vec2(1280., 800.));
    h.run_steps(5);
    h.get_by_label("振れ幅").scroll_to_me();
    h.run_steps(15);
    let input = doc(&h)
        .editor
        .project()
        .items(Kind::Node)
        .next()
        .unwrap()
        .id
        .at("input");
    let old = doc(&h).editor.project().read_value(&input).unwrap();
    let start = h.get_by_label("振れ幅").rect().center();
    p0::drag(&mut h, start, start + vec2(32., 0.));
    let before = doc(&h).editor.project().clone();
    assert_ne!(before.read_value(&input).unwrap(), old);
    let capture = |h: &mut H, name: &str| {
        h.hover_at(pos2(400., 300.));
        h.run_steps(6);
        drain(h);
        h.render().unwrap().save(out.join(name)).unwrap();
    };
    super::references::open_wave_reference(&mut h);
    capture(&mut h, "layers-reference.png");
    key(&mut h, Key::Escape);
    capture(&mut h, "layers-return.png");
    assert_eq!(doc(&h).screen_id(), "scene");
    assert_eq!(doc(&h).selection(), [target]);
    assert_eq!(doc(&h).editor.project().workspace.selected, 11);
    let compared = doc(&h).editor.project().clone();
    assert!(compared.layers() == before.layers());
    assert_eq!(compared.read_value(&input), before.read_value(&input));
    assert_eq!(compared.items(Kind::Reference).count(), 1);
    ctrl(&mut h, Key::Z);
    assert!(doc(&h).editor.project().same_art(&before));
    ctrl(&mut h, Key::Y);
    assert!(doc(&h).editor.project().same_art(&compared));
    ctrl(&mut h, Key::S);
    idle(&mut h);
    let d = doc(&h);
    assert!(d.error.is_empty(), "{}", d.error);
    let saved = storage::open(&d.path).unwrap();
    assert!(saved.same_art(d.editor.project()));
    assert_eq!(saved.read_value(&input), before.read_value(&input));
    assert_eq!(saved.workspace.selected, 11);
    assert_eq!(saved.layers()[10].name, "水面9");
    assert_eq!(saved.items(Kind::Reference).count(), 1);
    assert!(
        saved
            .items(Kind::Wire)
            .any(|w| w.address("to") == Ok(&target.at("position.y")))
    );
}

#[test]
fn nodes_inspect_from_blank_to_export() {
    let path = root();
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
    h.state_mut().capture_location = true;
    h.step();
    click(&mut h, "新しい作品");
    wait(&mut h, |s| s.form.pending.is_none());
    h.state_mut().width = 240;
    h.state_mut().height = 144;
    click(&mut h, "「作品1」を作成");
    wait(&mut h, |s| s.doc.is_some());
    drawing::drag(&mut h, vec2(-45., -18.), vec2(45., 18.));
    let d = h.state_mut().doc.as_mut().unwrap();
    let p = d.editor.project();
    let opacity = p.layers()[d.selected_index()].uid().at("opacity");
    let start = p.next_id(Kind::Node);
    let end = Target(Kind::Node, start.1 + 1);
    let wire = p.next_id(Kind::Wire);
    let link = |id, from, to| {
        Op::Create(
            Item::new(id, Some(FIRST))
                .with("from", Value::Address(from))
                .with("to", Value::Address(to)),
        )
    };
    d.apply_ops(vec![
        Op::Create(
            Item::new(start, Some(FIRST))
                .with("op", Value::Choice("constant".into()))
                .with("input", Value::Number(0.8))
                .with("x", Value::Number(-240.)),
        ),
        Op::Create(
            Item::new(end, Some(FIRST))
                .with("op", Value::Choice("multiply".into()))
                .with("other", Value::Number(0.5)),
        ),
        link(wire, start.at("out"), end.at("input")),
        link(Target(Kind::Wire, wire.1 + 1), end.at("out"), opacity),
    ]);
    h.step();
    click(&mut h, "選択したレイヤーを編集");
    click(&mut h, "計算を見る");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().state.nodes.first_output.is_some()
    });
    let point = doc(&h).state.nodes.first_output.unwrap();
    h.hover_at(point);
    h.step();
    h.get_by_label("0.8");
    click(&mut h, "留める");
    h.hover_at(pos2(10., 10.));
    h.step();
    click(&mut h, "外す");
    ctrl(&mut h, Key::Z);
    h.get_by_label("外す");
    ctrl(&mut h, Key::S);
    idle(&mut h);
    let dir = doc(&h).path.clone();
    let saved = storage::open(&dir).unwrap();
    assert_eq!(
        saved.read_value(&start.at("watchedPorts")).unwrap(),
        Value::Text("out".into())
    );
    let expected = h
        .state()
        .gpu
        .as_ref()
        .unwrap()
        .renderer
        .frame(&saved, 0.)
        .unwrap();
    click(&mut h, "大きく見る");
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/node-inspection");
    fs::create_dir_all(&out).unwrap();
    for (w, hgt) in [(1280, 800), (860, 600)] {
        let size = vec2(w as f32, hgt as f32);
        h.set_size(size);
        h.step();
        let bounds = Rect::from_min_size(Pos2::ZERO, size);
        for label in ["作品に戻る", "外す"] {
            settle(&mut h, label, bounds, |h| h.get_by_label(label).rect());
            assert!(bounds.contains_rect(h.get_by_label(label).rect()));
        }
        drain(&h);
        let image = h.render().unwrap();
        assert_eq!(image.dimensions(), (w, hgt));
        image
            .save(out.join(format!("inspect-{w}x{hgt}.png")))
            .unwrap();
    }
    h.set_size(vec2(1280., 800.));
    h.step();
    click(&mut h, "書き出す");
    click(&mut h, "書き出す");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().export.label() != "書き出し中"
    });
    assert_eq!(doc(&h).export.label(), "書き出し完了");
    let png = image::open(exported_still(&dir)).unwrap().into_rgba8();
    assert_eq!(png.into_raw(), expected);
    click(&mut h, "作品に戻る");
    assert!(h.query_by_label("作品に戻る").is_none());
}
