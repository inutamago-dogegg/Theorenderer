use super::*;
use theo_core::{Kind, Value};
#[test]
fn nodes_height() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/images/nodes");
    fs::create_dir_all(&dir).unwrap();
    for (name, size) in [("normal", vec2(1280., 800.)), ("narrow", vec2(900., 650.))] {
        let path = root();
        let state = p0::screen_state();
        let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
        let mut app = Studio::new(path.join("config"), path.clone(), Some(state));
        let p = render::scene::coast::coast("海岸".into()).unwrap();
        let tree = p
            .items(Kind::Object)
            .find(|i| matches!(i.values.get("name"),Some(Value::Text(n)) if n=="糸杉 1"))
            .unwrap()
            .id;
        let height = tree.at("position.y");
        let old = p.read_value(&height).unwrap();
        let folder = path.join("海岸");
        storage::Writer::new(folder.clone())
            .submit(&p, Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        app.open(folder);
        app.doc.as_mut().unwrap().select([tree]);
        let mut h = Harness::builder()
            .renderer(gpu)
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(size)
            .build_ui_state(studio_ui, app);
        h.run_steps(6);
        let row = h.query_all_by_label("高さ").next().unwrap().rect();
        let button = h
            .query_all_by_label("計算で動かす")
            .filter(|b| b.rect().center().y >= row.center().y - 3.)
            .min_by(|a, b| {
                (a.rect().center().y - row.center().y)
                    .abs()
                    .total_cmp(&(b.rect().center().y - row.center().y).abs())
            })
            .unwrap();
        button.click();
        h.run_steps(5);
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
        h.event(Event::Text("波".into()));
        h.step();
        h.key_press(Key::Enter);
        h.run_steps(6);
        let p = doc(&h).editor.project();
        assert!(p.items(Kind::Wire).any(|w| w.address("to") == Ok(&height)));
        let mut cache = theo_core::Cache::default();
        let f = theo_core::evaluate(
            p,
            p.stage_of(tree).unwrap().unwrap(),
            0.75.into(),
            &mut cache,
        )
        .unwrap();
        assert_eq!(
            f.values[&height].value,
            Value::Number(old.number().unwrap() + 1.)
        );
        h.render()
            .unwrap()
            .save(dir.join(format!("{name}.png")))
            .unwrap();
        h.get_by_label("線を外す").click();
        h.run_steps(4);
        let p = doc(&h).editor.project();
        assert!(!p.items(Kind::Wire).any(|w| w.address("to") == Ok(&height)));
        assert_eq!(p.read_value(&height).unwrap(), old);
        h.state_mut().doc.as_mut().unwrap().editor.undo();
        assert!(
            doc(&h)
                .editor
                .project()
                .items(Kind::Wire)
                .any(|w| w.address("to") == Ok(&height))
        );
        h.state_mut().doc.as_mut().unwrap().editor.redo();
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
}

#[test]
fn nodes_function_and_fade() {
    use theo_core::{Content, Id, Layer, Op};
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/images/nodes");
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
                let _=h.get_by_label("2行目　数、x、sin、cos、abs、frac、saturate のいずれかを書いてください。絵はそのままです。下書きはこの画面に残ります。");
                for label in ["値", "効果"] {
                    h.get_by_label(label).click();
                    h.run_steps(4);
                }
                let _ = h.get_by_label("2行目　数、x、sin、cos、abs、frac、saturate のいずれかを書いてください。絵はそのままです。下書きはこの画面に残ります。");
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
        for label in ["値", "効果", "見出し", &format!("層　{first}")] {
            h.get_by_label(label).click();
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
            press(&mut h, "並べる");
            press(&mut h, "街灯を追加");
            let id = doc(&h).selection()[0];
            assert_eq!(id.0, Kind::Object);
            let node = placement::generator(&frame(doc(&h).displayed()), id).unwrap();
            let copies = |h: &H| placement::poses(&frame(doc(h).displayed()), node);
            let initial = copies(&h);
            press(&mut h, "最後を選ぶ");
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
            press(&mut h, "朱色");
            let edited = copies(&h);
            assert_eq!(initial[..5], edited[..5]);
            assert!(edited[5].color.is_some());
            assert_ne!(initial[5].offset, edited[5].offset);
            press(&mut h, "先頭に追加");
            assert_eq!(copies(&h)[1..], edited);
            let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/images/nodes");
            fs::create_dir_all(&out).unwrap();
            h.render()
                .unwrap()
                .save(out.join(format!("street-{width}.png")))
                .unwrap();
            press(&mut h, "末尾を減らす");
            assert!(copies(&h).iter().all(|p| p.color.is_none()));
            press(&mut h, "選んだものに付け直す");
            assert_eq!(copies(&h)[0].color, edited[5].color);
            ctrl(&mut h, Key::Z);
            assert!(copies(&h).iter().all(|p| p.color.is_none()));
            press(&mut h, "選んだものに付け直す");
            press(&mut h, "分岐");
            assert_eq!(
                placement::value(&frame(doc(&h).displayed()), node, "form"),
                Some(&Value::Choice("branch".into()))
            );
            press(&mut h, "点と面を確かめる");
            press(&mut h, "面の向き");
            for (button, layout) in [("図形を追加", "格子"), ("文字を追加", "円")] {
                press(&mut h, button);
                press(&mut h, layout);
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
            click(&mut h, "街灯");
            assert_eq!(doc(&h).selection(), vec![id]);
            press(&mut h, "先頭に追加");
            assert_eq!(copies(&h)[1].color, edited[5].color);
            ctrl(&mut h, Key::S);
            idle(&mut h);
            let reopened = storage::open(&dir).unwrap();
            assert_eq!(placement::poses(&frame(&reopened), node), copies(&h));
            assert_eq!(reopened.layers().len(), doc(&h).displayed().layers().len());
            assert!(doc(&h).error.is_empty(), "{}", doc(&h).error);
            h.render()
                .unwrap()
                .save(out.join(format!("mixed-{width}.png")))
                .unwrap();
            press(&mut h, "列の高さを動かす");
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
            click(&mut h, "中ほどへ");
            assert_eq!(doc(&h).editor.project().workspace.time, 1.5);
            h.render()
                .unwrap()
                .save(out.join(format!("motion-{width}.png")))
                .unwrap();
            click(&mut h, "ここから直す");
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
