use super::*;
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
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/images/join");
    fs::create_dir_all(&out).unwrap();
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
    let shot = |h: &mut H, name: &str| {
        h.run_steps(6);
        h.render()
            .unwrap()
            .save(out.join(format!("{name}.png")))
            .unwrap();
    };
    h.run_steps(5);
    click(&mut h, "見本");
    click(&mut h, "天窓海岸");
    wait(&mut h, |s| s.doc.is_some());
    shot(&mut h, "01-coast");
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
    let before = output(&h);
    let offset = doc(&h).state.scene.coast_ball(doc(&h).rect) - doc(&h).rect.center();
    drawing::drag(&mut h, offset, offset + vec2(-24., 4.));
    assert_eq!(doc(&h).selection()[0].0, Kind::Object);
    assert!(before != output(&h));
    ctrl(&mut h, Key::Z);
    click(&mut h, "シーン");
    key(&mut h, Key::F);
    shot(&mut h, "02-side");
    assert!(before == output(&h));
    let folder = path.join("浮標");
    let mut e = Editor::new(Project::new("浮標".into(), 320, 200).unwrap());
    let cam = Target(Kind::Camera, 1);
    let ball = Target(Kind::Object, 1);
    let sky = Target(Kind::Sky, 1);
    let mat = Target(Kind::Material, 1);
    let slot = Target(Kind::Binding, 1);
    e.manual(vec![
        Op::Create(Item::new(cam, Some(FIRST)).with("position.z", Value::Number(4.))),
        Op::Set(FIRST.at("camera"), Value::Ref(Some(cam))),
        Op::Create(
            Item::new(sky, Some(FIRST))
                .with("name", Value::Text("夕方".into()))
                .with("top", Value::Color([0.1, 0.3, 0.6, 1.])),
        ),
        Op::Set(FIRST.at("sky"), Value::Ref(Some(sky))),
        Op::Create(
            Item::new(ball, Some(FIRST))
                .with("name", Value::Text("浮標".into()))
                .with("shape", Value::Choice("sphere".into()))
                .with("size", Value::Vec3([2.; 3])),
        ),
        Op::Create(Item::new(mat, None).with("color", Value::Color([0.2, 0.6, 0.7, 1.]))),
        Op::Create(
            Item::new(slot, Some(FIRST))
                .with("object", Value::Ref(Some(ball)))
                .with("material", Value::Ref(Some(mat))),
        ),
        Op::Layer(
            Box::new(theo_core::Layer::screen(
                2,
                FIRST,
                "球".into(),
                theo_core::Content::Scene3D,
            )),
            1,
        ),
    ])
    .unwrap();
    storage::Writer::new(folder.clone())
        .submit(e.project(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    h.state_mut().open(folder.clone());
    h.run_steps(6);
    assert_eq!(doc(&h).screen_id(), "scene");
    click(&mut h, "＋ 追加");
    shot(&mut h, "02-layer-add");
    click(&mut h, "立体に描く");
    drawing::drag(&mut h, vec2(-12., 0.), vec2(12., 0.));
    let d = h.state_mut().doc.as_mut().unwrap();
    let ink = d
        .editor
        .project()
        .items(Kind::Paint)
        .find(|i| i.link("object") == Some(ball))
        .unwrap()
        .link("layer")
        .unwrap();
    assert!(!d.editor.project().layer(ink).unwrap().tiles().is_empty());
    shot(&mut h, "02-painted");
    let d = h.state_mut().doc.as_mut().unwrap();
    let file = path.join("三角.glb");
    fs::write(&file, triangle_glb()).unwrap();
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
    d.apply_ops(vec![Op::Set(model.at("position.x"), Value::Number(-1.6))]);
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
    click(&mut h, "時間");
    key(&mut h, Key::Space);
    h.run_steps(4);
    key(&mut h, Key::Space);
    assert!(!doc(&h).state.playing);
    assert!(doc(&h).editor.project().workspace.time > 0.5);
    timeline::seek(h.state_mut().doc.as_mut().unwrap(), 0.5);
    click(&mut h, "全体を表示");
    assert!(doc(&h).editor.project().workspace.zoom > 1.);
    shot(&mut h, "03-keys");
    click(&mut h, "時間を閉じる");
    click(&mut h, "高さを波で動かす");
    h.run_steps(10);
    click(&mut h, "新しい波をつなぐ");
    let d = h.state_mut().doc.as_mut().unwrap();
    assert_eq!(height(d).1, "計算");
    let ops = timeline::transform(d, vec![Op::Set(a.clone(), Value::Number(0.35))]).unwrap();
    d.apply_ops(ops);
    click(&mut h, "全体を表示");
    // 初回にだけ従来の画面を退避し、再実行しても比較元を上書きしない。
    let before = out.join("04-wave-before.png");
    if !before.exists() {
        fs::copy(out.join("04-wave.png"), &before).unwrap();
    }
    shot(&mut h, "04-wave");
    let boundary = |h: &H| h.get_by_label("設定の高さを変える").rect().center().y;
    assert_eq!(
        height(h.state_mut().doc.as_mut().unwrap()).1,
        "計算＋手直し"
    );
    for label in ["振れ幅", "周期（秒）", "ずれ（度）"] {
        assert!(
            h.get_by_label(label).rect().bottom() < boundary(&h),
            "{label}"
        );
    }
    let old = image::open(before).unwrap().to_rgba8();
    let new = image::open(out.join("04-wave.png")).unwrap().to_rgba8();
    assert_eq!(new.dimensions(), (1280, 800));
    let mut pair = image::RgbaImage::new(old.width() + new.width(), old.height().max(new.height()));
    image::imageops::replace(&mut pair, &old, 0, 0);
    image::imageops::replace(&mut pair, &new, i64::from(old.width()), 0);
    pair.save(out.join("04-wave-pair.png")).unwrap();
    h.set_size(vec2(960., 600.));
    h.run_steps(5);
    click(&mut h, "全体を表示");
    shot(&mut h, "04-wave-narrow");
    let row = h.get_by_label("浮標を隠す").rect();
    assert!(row.top() >= h.get_by_label("付け直す").rect().bottom());
    assert!(row.bottom() <= h.get_by_label("時間").rect().top());
    assert!(h.get_by_label("ずれ（度）").rect().bottom() < boundary(&h));
    click(&mut h, "…");
    shot(&mut h, "04-layer-actions-narrow");
    let action = "このレイヤーの案を頼む";
    assert!(h.query_by_label(action).is_some());
    key(&mut h, Key::Escape);
    h.run_steps(5);
    assert!(h.query_by_label(action).is_none());
    assert!(h.get_by_label("振れ幅").rect().bottom() < boundary(&h));
    assert!(h.get_by_label("＋ 追加").rect().top() > boundary(&h));
    assert_eq!(
        image::image_dimensions(out.join("04-wave-narrow.png")).unwrap(),
        (960, 600)
    );
    h.set_size(vec2(1280., 800.));
    h.run_steps(5);
    key(&mut h, Key::Num2);
    references::pasted(&mut h);
    references::opposite_pair(&mut h);
    click(&mut h, "光　灯台");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().state.references.loaded()
    });
    click(&mut h, "測る");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().state.references.measured()
    });
    shot(&mut h, "05-reference");
    let color = doc(&h).state.references.study_color();
    click(&mut h, "今の作品で試す");
    click(&mut h, &format!("空 夕方　天頂を {color} に"));
    assert_eq!(doc(&h).screen_id(), "compare");
    wait(&mut h, |s| s.doc.as_ref().unwrap().state.compare.ready());
    shot(&mut h, "06-sky");
    h.set_size(vec2(960., 600.));
    shot(&mut h, "06-sky-narrow");
    h.set_size(vec2(1280., 800.));
    h.run_steps(4);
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
    shot(&mut h, "06-video");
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
    shot(&mut h, "07-reply");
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
    shot(&mut h, "07-color");
    ctrl(&mut h, Key::Z);
    shot(&mut h, "07-undo");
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
    shot(&mut h, "08-reopened");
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
}

#[test]
fn join_layer_list() {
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
    let from = h.get_by_label("水面10").rect().center();
    let to = h.get_by_label("水面9").rect().center_bottom() - vec2(0., 3.);
    p0::drag(&mut h, from, to);
    assert_eq!(doc(&h).editor.project().layers()[10].name, "水面9");
    h.render()
        .unwrap()
        .save(out.join("layers-reordered.png"))
        .unwrap();
    click(&mut h, "目印");
    assert_eq!(doc(&h).selection(), [target]);
    assert_eq!(doc(&h).editor.project().workspace.selected, 11);
    click(&mut h, "高さを波で動かす");
    h.run_steps(10);
    scroll_click(&mut h, "新しい波をつなぐ");
    assert_eq!(height(h.state_mut().doc.as_mut().unwrap()).1, "計算");
    for (width, height) in [(1280, 800), (960, 600)] {
        h.set_size(vec2(width as f32, height as f32));
        h.run_steps(4);
        click(&mut h, "全体を表示");
        h.hover_at(pos2(400., 300.));
        h.run_steps(12);
        let top = h
            .query_all_by_role(accesskit::Role::Slider)
            .find(|n| n.accesskit_node().label().as_deref() == Some("レイヤーの不透明度"))
            .unwrap()
            .rect()
            .bottom();
        let bottom = h.get_by_label("時間").rect().top();
        let row = h.get_by_label("目印").rect();
        assert!(row.top() >= top && row.bottom() <= bottom);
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
                let r = h.get_by_label(n.as_str()).rect();
                r.top() >= top && r.bottom() <= bottom
            })
            .count();
        assert!(visible >= 5, "{width}: {visible}");
        for name in &names {
            let r = h.get_by_label(name.as_str()).rect();
            assert!(r.bottom() <= top + 3. || r.top() >= top, "{width}: {name}");
        }
        let image = h.render().unwrap();
        assert_eq!(image.dimensions(), (width, height));
        image.save(out.join(format!("layers-{width}.png"))).unwrap();
    }
    scroll_click(&mut h, "波で動かすのをやめる");
    assert!(doc(&h).editor.project().items(Kind::Wire).next().is_none());
    ctrl(&mut h, Key::Z);
    assert_eq!(height(h.state_mut().doc.as_mut().unwrap()).1, "計算");
}
