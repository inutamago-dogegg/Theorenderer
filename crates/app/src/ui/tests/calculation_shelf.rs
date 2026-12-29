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
