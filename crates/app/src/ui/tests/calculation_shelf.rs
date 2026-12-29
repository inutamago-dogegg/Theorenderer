use super::*;
use theo_core::{
    FIRST, Id as Obj, Item, Kind as K, Op, Value as V,
    storage::clips::calculations::{Group, Library},
};

fn swing() -> Group {
    let mut e = buoy();
    let mut ops = super::super::nodes::connect(e.project(), Obj(K::Object, 1), None);
    for (t, v) in [(0., 0.25), (1., 0.75)] {
        ops.push(Op::PutKey(theo_core::Key::new(
            0,
            Obj(K::Node, 1).at("input"),
            t.into(),
            V::Number(v),
        )));
    }
    e.manual(ops).unwrap();
    Group::capture_motion(e.project(), Obj(K::Node, 1)).unwrap()
}
fn destination() -> Editor {
    let mut e = buoy();
    e.manual(vec![
        Op::Set(Obj(K::Object, 1).at("position.x"), V::Number(-1.5)),
        Op::Create(
            Item::new(Obj(K::Object, 2), Some(FIRST))
                .with("name", V::Text("箱".into()))
                .with("shape", V::Choice("box".into())),
        ),
    ])
    .unwrap();
    e
}
#[test]
fn change_swing_speed_in_another_picture_and_export() {
    let lib = Library::open().unwrap();
    let key = lib.save(&swing()).unwrap();
    let g = lib.remove(&key).unwrap();
    let mut e = destination();
    let target = Obj(K::Object, 2);
    g.place(&mut e, &[target], &[]).unwrap();
    e.undo();
    assert!(e.project().motion_keys().is_empty());
    assert_eq!(e.project().items(K::Wire).count(), 0);
    let ids = g.place(&mut e, &[target], &[]).unwrap();
    let speed = g.controls.iter().find(|c| c.name == "速さ").unwrap();
    let period = ids[0].at(&speed.input.1);
    let y = target.at("position.y");
    let height = |p: &Project| {
        let mut cache = theo_core::Cache::default();
        theo_core::evaluate(p, FIRST, 0.5.into(), &mut cache)
            .unwrap()
            .values[&y]
            .value
            .number()
            .unwrap()
    };
    assert!((height(e.project()) - 0.5).abs() < 1e-6);
    let before = render::png(e.project(), 0.5).unwrap();
    e.manual(vec![Op::Set(period, V::Number(1.))]).unwrap();
    assert!(height(e.project()).abs() < 1e-6);
    let after = render::png(e.project(), 0.5).unwrap();
    assert_ne!(before, after);
    let out = root().join("swing.png");
    fs::write(&out, after).unwrap();
    assert_eq!(image::open(out).unwrap().width(), 320);
}

#[test]
#[ignore = "棚の動きを選ぶ画面を記録する"]
fn calculation_shelf_screens() {
    let lib = Library::open().unwrap();
    let mut g = swing();
    g.name = "箱の揺れ".into();
    let key = lib.save(&g).unwrap();
    for (name, size) in [("wide", vec2(1280., 800.)), ("narrow", vec2(860., 600.))] {
        let state = p0::screen_state();
        let path = root();
        let mut app = Studio::new(
            path.join("config"),
            path.join("projects"),
            Some(state.clone()),
        );
        let folder = path.join("箱");
        storage::Writer::new(folder.clone())
            .submit(destination().project(), Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        app.open(folder);
        let d = app.doc.as_mut().unwrap();
        d.select([Obj(K::Object, 2)]);
        d.state.screen = Some("scene");
        d.show_pane(super::super::references::tab());
        let mut h = Harness::builder()
            .with_step_dt(1. / 30.)
            .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                state,
            ))
            .with_size(size)
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .build_ui_state(studio_ui, app);
        let bounds = Rect::from_min_size(Pos2::ZERO, size);
        reveal(&mut h, "箱の揺れ", bounds);
        let pos = h.get_by_label("箱の揺れ").rect().center();
        assert!(bounds.contains(pos));
        if name == "wide" {
            h.hover_at(pos);
            let start = Instant::now();
            while doc(&h).displayed().workspace.time <= 0.25 {
                assert!(start.elapsed() < Duration::from_secs(20));
                h.step();
            }
            assert_eq!(doc(&h).displayed().items(K::Wire).count(), 1);
            assert_eq!(doc(&h).editor.project().items(K::Wire).count(), 0);
        }
        drain(&h);
        let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/calculation-shelf");
        fs::create_dir_all(&out).unwrap();
        h.render()
            .unwrap()
            .save(out.join(format!("{name}.png")))
            .unwrap();
        h.get_by_label("箱の揺れ").click();
        let start = Instant::now();
        while doc(&h).editor.project().items(K::Wire).next().is_none() {
            assert!(start.elapsed() < Duration::from_secs(20));
            h.step();
        }
    }
    lib.remove(&key).unwrap();
}

#[test]
#[ignore = "DXC と描画装置を使って作品の再開と書き出しを確認する"]
fn paint_from_blank_to_shelf_reopen_and_export() {
    let source = "float4 paint(float2 uv) { return float4(x, paintColor.g, paintPoint.y, 1); }";
    let lib = Library::open().unwrap();
    let key = crate::ui::nodes::save_by_typing(source);
    let mut e = Editor::new(Project::new("三色".into(), 128, 96).unwrap());
    let original = render::png(e.project(), 0.).unwrap();
    let group = lib.read(&key).unwrap();
    group.place(&mut e, &[FIRST], &[]).unwrap();
    e.undo();
    assert_eq!(render::png(e.project(), 0.).unwrap(), original);
    let id = group.place(&mut e, &[FIRST], &[]).unwrap()[0];
    lib.remove(&key).unwrap();
    e.manual(vec![
        Op::PutKey(theo_core::Key::new(
            0,
            id.at("paintX"),
            0.0.into(),
            V::Number(0.75),
        )),
        Op::Set(id.at("color"), V::Color([1., 0.25, 1., 1.])),
        Op::Set(id.at("paintV"), V::Number(0.125)),
    ])
    .unwrap();
    let folder = root().join("三色");
    storage::Writer::new(folder.clone())
        .submit(e.project(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let reopened = storage::open(&folder).unwrap();
    let png = render::png(&reopened, 0.).unwrap();
    assert_eq!(png, render::png(e.project(), 0.).unwrap());
    let out = root().join("three-colors.png");
    fs::write(&out, png).unwrap();
    assert_eq!(
        image::open(out).unwrap().into_rgba8().get_pixel(20, 20).0,
        [191, 64, 32, 255]
    );
}
#[test]
#[ignore = "手書きの式を選ぶ画面を記録する"]
fn paint_shelf_screens() {
    let lib = Library::open().unwrap();
    let g = Group::paint("渦の材質".into(), render::hand::MATERIAL.into(), 1.).unwrap();
    let key = lib.save(&g).unwrap();
    for (name, size) in [("wide", vec2(1280., 800.)), ("narrow", vec2(860., 600.))] {
        let state = p0::screen_state();
        let path = root();
        let mut app = Studio::new(
            path.join("config"),
            path.join("projects"),
            Some(state.clone()),
        );
        let folder = path.join("箱");
        storage::Writer::new(folder.clone())
            .submit(destination().project(), Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        app.open(folder);
        let d = app.doc.as_mut().unwrap();
        d.select([Obj(K::Object, 2)]);
        d.state.screen = Some("scene");
        d.show_pane(super::super::references::tab());
        let mut h = Harness::builder()
            .with_step_dt(1. / 30.)
            .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                state,
            ))
            .with_size(size)
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .build_ui_state(studio_ui, app);
        let bounds = Rect::from_min_size(Pos2::ZERO, size);
        reveal(&mut h, "渦の材質", bounds);
        let pos = h.get_by_label("渦の材質").rect().center();
        assert!(bounds.contains(pos));
        if name == "wide" {
            h.hover_at(pos);
            let start = Instant::now();
            while doc(&h).displayed().items(K::EffectUse).next().is_none() {
                assert!(start.elapsed() < Duration::from_secs(20));
                h.step();
            }
            assert_eq!(doc(&h).displayed().items(K::EffectUse).count(), 1);
            assert_eq!(doc(&h).editor.project().items(K::EffectUse).count(), 0);
        }
        drain(&h);
        let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/paint-shelf");
        fs::create_dir_all(&out).unwrap();
        h.render()
            .unwrap()
            .save(out.join(format!("{name}.png")))
            .unwrap();
        h.get_by_label("渦の材質").click();
        let start = Instant::now();
        while doc(&h)
            .editor
            .project()
            .items(K::EffectUse)
            .next()
            .is_none()
        {
            assert!(start.elapsed() < Duration::from_secs(20));
            h.step();
        }
    }
    lib.remove(&key).unwrap();
}

#[test]
#[ignore = "白紙から残した式を掛け、絵全体の写し貼りの画面と書き出しを確認する"]
fn whole_picture_shelf_to_png() {
    let lib = Library::open().unwrap();
    let key = lib
        .save(
            &Group::paint(
                "朱色の光".into(),
                "float4 paint(float2 uv) { return float4(0.75, 0.25, 0.125, 1); }".into(),
                0.,
            )
            .unwrap(),
        )
        .unwrap();
    let name = lib.read(&key).unwrap().name;
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/paint-stack");
    fs::create_dir_all(&out).unwrap();
    for (suffix, size) in [("wide", vec2(1280., 800.)), ("narrow", vec2(860., 600.))] {
        let path = root();
        let folder = path.join("灯");
        let p = Project::new("灯".into(), 128, 96).unwrap();
        storage::Writer::new(folder.clone())
            .submit(&p, Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        let state = p0::screen_state();
        let mut app = Studio::new(
            path.join("config"),
            path.join("projects"),
            Some(state.clone()),
        );
        app.open(folder.clone());
        let mut h = Harness::builder()
            .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                state,
            ))
            .with_size(size)
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .build_ui_state(studio_ui, app);
        wait(&mut h, |s| {
            s.doc.as_ref().is_some_and(|d| d.rect.is_positive())
        });
        let bounds = Rect::from_min_size(Pos2::ZERO, size);
        for label in ["効果", "絵全体"] {
            reveal(&mut h, label, bounds);
            h.get_by_label(label).click();
            h.step();
        }
        reveal(&mut h, "効果を写す", bounds);
        for label in ["棚の効果を使う", "効果を写す", "効果を貼る"] {
            assert!(bounds.contains_rect(h.get_by_label(label).rect()));
        }
        drain(&h);
        h.render()
            .unwrap()
            .save(out.join(format!("{suffix}.png")))
            .unwrap();
        if suffix == "narrow" {
            continue;
        }
        h.get_by_label("棚の効果を使う").click();
        h.step();
        reveal(&mut h, &name, bounds);
        h.get_by_label(&name).click();
        wait(&mut h, |s| {
            s.doc
                .as_ref()
                .unwrap()
                .editor
                .project()
                .items(K::EffectUse)
                .count()
                == 1
        });
        h.get_by_label("効果を写す").click();
        h.step();
        let other = path.join("別の絵");
        storage::Writer::new(other.clone())
            .submit(
                &Project::new("別の絵".into(), 128, 96).unwrap(),
                Mode::Create,
            )
            .recv()
            .unwrap()
            .unwrap();
        idle(&mut h);
        h.state_mut().open(other.clone());
        wait(&mut h, |s| {
            s.doc
                .as_ref()
                .is_some_and(|d| d.path == other && d.rect.is_positive())
        });
        for label in ["効果", "絵全体", "効果を貼る"] {
            reveal(&mut h, label, bounds);
            h.get_by_label(label).click();
            h.step();
        }
        wait(&mut h, |s| {
            s.doc
                .as_ref()
                .unwrap()
                .editor
                .project()
                .items(K::EffectUse)
                .count()
                == 1
        });
        drawing::save_for_reopen(&mut h);
        click(&mut h, "書き出す");
        click(&mut h, "書き出す");
        wait(&mut h, |s| {
            s.doc.as_ref().unwrap().export.label() == "書き出し完了"
        });
        let png = image::open(exported_still(&other)).unwrap().into_rgba8();
        assert_eq!(png.get_pixel(20, 20).0, [191, 64, 32, 255]);
        drain(&h);
    }
    lib.remove(&key).unwrap();
}
