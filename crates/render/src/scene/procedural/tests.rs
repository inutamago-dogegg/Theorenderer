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
