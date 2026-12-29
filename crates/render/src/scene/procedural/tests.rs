use super::*;
use theo_core::{Cache, Editor, FIRST, Item, Op, Project, evaluate};
const NODE: Id = Id(Kind::Node, 1);
fn rule() -> Item {
    Item::new(NODE, Some(FIRST))
        .with("op", Value::Choice("array".into()))
        .with("layout", Value::Choice("grid".into()))
}
#[test]
fn points_and_faces() {
    let mut e = Editor::new(Project::new("配管".into(), 640, 400).unwrap());
    e.manual(vec![Op::Create(rule())]).unwrap();
    let mut cache = Cache::default();
    for (form, branches, sides) in [
        ("tube", 1., 6.),
        ("extrude", 1., 6.),
        ("lathe", 1., 6.),
        ("branch", 2., 6.),
        ("branch", 4., 6.),
        ("branch", 4., 8.),
    ] {
        e.manual(vec![
            Op::Set(NODE.at("form"), Value::Choice(form.into())),
            Op::Set(NODE.at("branches"), Value::Number(branches)),
            Op::Set(NODE.at("sides"), Value::Number(sides)),
        ])
        .unwrap();
        let g = geometry(
            evaluate(e.project(), FIRST, 0.0.into(), &mut cache).unwrap(),
            NODE,
        )
        .unwrap();
        assert_ne!(g.points.len(), g.faces.len());
        let sides = sides as usize;
        let (rings, caps) = match form {
            "tube" => (21, 0),
            "extrude" => (2, 1),
            "lathe" => (5, 1),
            "branch" => (2 * (1 + branches as usize), 1 + branches as usize),
            _ => unreachable!(),
        };
        assert_eq!(g.points.len(), rings * sides);
        let segments = if caps == 0 { rings - 1 } else { rings - caps };
        assert_eq!(g.faces.len(), 2 * (segments * sides + caps * (sides - 2)));
        assert!(g.points.iter().all(|p| p.is_finite()));
        assert!((0..g.faces.len()).all(|i| g.normal(i).is_normalized()));
        if form == "extrude" {
            assert!(g.normal(0).x > 0.);
            assert!(g.normal(2 * sides).y < -0.99);
            assert!(g.normal(2 * sides + 1).y > 0.99);
        }
    }
}
#[test]
fn moving_grid_keeps_the_picture_without_rechecking_each_copy() {
    use theo_core::{Content, Key, Layer};
    let mut e = Editor::new(Project::new("並べた箱".into(), 128, 96).unwrap());
    let object = Id(Kind::Object, 1);
    let cam = Id(Kind::Camera, 1);
    e.manual(vec![
        Op::Create(
            rule()
                .with("columns", Value::Number(4.))
                .with("copies", Value::Number(12.)),
        ),
        Op::Create(
            Item::new(cam, Some(FIRST))
                .with("projection", Value::Choice("orthographic".into()))
                .with("width", Value::Number(7.))
                .with("position.y", Value::Number(10.))
                .with("rotation.x", Value::Number(-90.)),
        ),
        Op::Set(FIRST.at("camera"), Value::Ref(Some(cam))),
        Op::Create(
            Item::new(object, Some(FIRST))
                .with("shape", Value::Choice("box".into()))
                .with("pattern", Value::Ref(Some(NODE)))
                .with("size", Value::Vec3([0.6; 3]))
                .with("position.z", Value::Number(-1.)),
        ),
        Op::Layer(
            Box::new(Layer::screen(2, FIRST, "立体".into(), Content::Scene3D)),
            1,
        ),
        Op::PutKey(Key::new(
            0,
            object.at("position.x"),
            0.0.into(),
            Value::Number(-2.),
        )),
        Op::PutKey(Key::new(
            0,
            object.at("position.x"),
            1.0.into(),
            Value::Number(-1.),
        )),
    ])
    .unwrap();
    let renderer = crate::Renderer::new().unwrap();
    let first = renderer.frame(e.project(), 0.).unwrap();
    LOOKUPS.set((true, 0));
    let expected = renderer.frame(e.project(), 0.5).unwrap();
    let calls = LOOKUPS.replace((false, 0)).1;
    assert_eq!(calls, 12);
    assert!(first != expected);
    renderer.frame(e.project(), 0.).unwrap();
    LOOKUPS.set((false, 0));
    let actual = renderer.frame(e.project(), 0.5).unwrap();
    assert!(actual == expected);
    assert_eq!(LOOKUPS.get().1, 1);
}

#[test]
fn draw_ten_thousand() {
    let mut e = Editor::new(Project::new("一万個".into(), 640, 640).unwrap());
    let cam = Id(Kind::Camera, 1);
    e.manual(vec![
        Op::Create(
            rule()
                .with("copies", Value::Number(10000.))
                .with("columns", Value::Number(100.)),
        ),
        Op::Create(
            Item::new(cam, Some(FIRST))
                .with("projection", Value::Choice("orthographic".into()))
                .with("width", Value::Number(102.))
                .with("position.y", Value::Number(100.))
                .with("rotation.x", Value::Number(-90.)),
        ),
        Op::Set(FIRST.at("camera"), Value::Ref(Some(cam))),
        Op::Create(
            Item::new(Id(Kind::Sky, 1), Some(FIRST))
                .with("ambient", Value::Color([0.24, 0.32, 0.42, 1.])),
        ),
        Op::Set(FIRST.at("sky"), Value::Ref(Some(Id(Kind::Sky, 1)))),
        Op::Create(
            Item::new(Id(Kind::Object, 1), Some(FIRST))
                .with("shape", Value::Choice("box".into()))
                .with("pattern", Value::Ref(Some(NODE)))
                .with("size", Value::Vec3([0.65; 3]))
                .with("position.x", Value::Number(-49.5))
                .with("position.z", Value::Number(-49.5)),
        ),
    ])
    .unwrap();
    let mut cache = Cache::default();
    let f = evaluate(e.project(), FIRST, 0.0.into(), &mut cache).unwrap();
    let scene = Scene::from_frame(f, 640, 640, &HashMap::new()).unwrap();
    assert_eq!(scene.parts.len(), 10000);
    assert!(
        scene
            .parts
            .iter()
            .all(|(_, p)| Arc::ptr_eq(&p.mesh, &scene.parts[0].1.mesh))
    );
    let renderer = crate::Renderer::new().unwrap();
    let painter = Painter::new(&renderer);
    let warm = painter.rgba(&scene, 640, 640).unwrap();
    let pixels = warm.as_chunks::<4>().0;
    assert!(pixels.iter().any(|p| p != &pixels[0]));
    let mut times = [0.; 5];
    for ms in &mut times {
        let start = std::time::Instant::now();
        let image = painter.rgba(&scene, 640, 640).unwrap();
        *ms = start.elapsed().as_secs_f64() * 1000.;
        assert_eq!(image, warm);
    }
    times.sort_by(f64::total_cmp);
    let record = format!(
        "{} 640×640 箱1万個 描画と読み戻し ms {times:?} 中央値 {:.3}",
        renderer.name(),
        times[2]
    );
    println!("{record}");
    std::fs::write(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/nodes-10000.txt"),
        record,
    )
    .unwrap();
}

#[test]
fn a_concave_outline_keeps_the_notch_and_both_caps_when_extruded() {
    let mut e = Editor::new(Project::new("切り欠き".into(), 160, 90).unwrap());
    let outline = vec![[0., 0.], [2., 0.], [2., 1.], [1., 1.], [1., 2.], [0., 2.]];
    e.manual(vec![Op::Create(
        rule()
            .with("form", Value::Choice("solid".into()))
            .with("outlinePoints", Value::Points(outline))
            .with("length", Value::Number(2.))
            .with("thickness", Value::Number(1.)),
    )])
    .unwrap();
    let mut cache = Cache::default();
    let frame = evaluate(e.project(), FIRST, 0.0.into(), &mut cache).unwrap();
    assert!(frame.broken_outlines.contains(&NODE));
    let g = geometry(frame, NODE).unwrap();
    let mut cap_area = [0.; 2];
    for (i, face) in g.faces.iter().enumerate() {
        let [a, b, c] = face.map(|j| g.points[j]);
        let normal = g.normal(i);
        assert!(normal.is_normalized());
        if normal.y.abs() > 0.99 {
            let top = usize::from(normal.y > 0.);
            assert_eq!(a.y, top as f32 * 2.);
            cap_area[top] += (b - a).cross(c - a).length() * 0.5;
        }
    }
    assert_eq!(cap_area, [3., 3.]);
}

#[test]
fn scattered_objects_stay_inside_the_moved_notched_top_when_more_are_added() {
    let mut e = Editor::new(Project::new("中庭".into(), 160, 90).unwrap());
    let floor = Id(Kind::Object, 1);
    let plant = Id(Kind::Object, 2);
    let spread = Id(Kind::Node, 2);
    let shape = |id, node| {
        Item::new(id, Some(FIRST))
            .with("shape", Value::Choice("cylinder".into()))
            .with("pattern", Value::Ref(Some(node)))
    };
    e.manual(vec![
        Op::Create(
            rule()
                .with("copies", Value::Number(1.))
                .with("form", Value::Choice("solid".into()))
                .with(
                    "outlinePoints",
                    Value::Points(vec![
                        [0., 0.],
                        [2., 0.],
                        [2., 1.],
                        [1., 1.],
                        [1., 2.],
                        [0., 2.],
                    ]),
                )
                .with("length", Value::Number(2.))
                .with("thickness", Value::Number(1.)),
        ),
        Op::Create(shape(floor, NODE).with("position.x", Value::Number(3.))),
        Op::Create(
            Item::new(spread, Some(FIRST))
                .with("op", Value::Choice("array".into()))
                .with("layout", Value::Choice("surface".into()))
                .with("scatterFace", Value::Ref(Some(floor))),
        ),
        Op::Create(shape(plant, spread)),
    ])
    .unwrap();
    let positions = |p: &Project| {
        let mut cache = Cache::default();
        let frame = evaluate(p, FIRST, 0.0.into(), &mut cache).unwrap();
        crate::scene::arranged_poses(frame, plant, spread)
    };
    let first = positions(e.project());
    e.manual(vec![Op::Set(spread.at("copies"), Value::Number(128.))])
        .unwrap();
    let more = positions(e.project());
    assert_eq!(first, more[..first.len()]);
    assert!(more.iter().any(|p| p.offset[0] > 3.));
    assert!(more.iter().any(|p| p.offset[1] > 0.));
    for pose in more {
        let [x, z, y] = pose.offset;
        assert_eq!(y, 2.);
        assert!((2.0..=4.0).contains(&x) && z.abs() <= 1.);
        assert!(x <= 3. || z <= 0.);
    }
}
