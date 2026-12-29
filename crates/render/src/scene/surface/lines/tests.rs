use super::*;
use theo_core::{Cache, Editor, FIRST, evaluate, storage};
const OBJ: Id = Id(Kind::Object, 1);
const PAINT: Id = Id(Kind::Paint, 1);

fn setup() -> (Editor, Scene) {
    let mut e = Editor::new(Project::new("布".into(), 64, 64).unwrap());
    let cam = Id(Kind::Camera, 1);
    e.manual(vec![
        Op::Create(Item::new(cam, Some(FIRST)).with("position.z", Value::Number(4.))),
        Op::Set(FIRST.at("camera"), Value::Ref(Some(cam))),
        Op::Create(
            Item::new(OBJ, Some(FIRST))
                .with("shape", Value::Choice("box".into()))
                .with("size", Value::Vec3([2.; 3])),
        ),
    ])
    .unwrap();
    let mut cache = Cache::default();
    let f = evaluate(e.project(), FIRST, 0.0.into(), &mut cache).unwrap();
    let s = scene(e.project(), f).unwrap();
    let item = begin(&s, f, PAINT, FIRST, Id(Kind::Layer, 1), OBJ).unwrap();
    e.manual(vec![Op::Create(item)]).unwrap();
    (e, s)
}
fn pen() -> Pen {
    Pen {
        width: 3.,
        color: [255, 64, 0, 255],
        lift: 0.,
    }
}

// 下辺を一つ目の骨に固定し、頂点を二つ目の骨で手前に倒す。
include!("cloth.rs");

#[test]
fn leaving_and_returning_to_the_box_keeps_two_marks_with_one_undo() {
    let (mut e, s) = setup();
    let op = append(
        &s,
        e.project().item(PAINT).unwrap(),
        (64, 64),
        &[[22., 32.], [22., -5.], [42., -5.], [42., 32.]],
        pen(),
    )
    .unwrap();
    e.manual(vec![op]).unwrap();
    let lines = read(e.project().item(PAINT).unwrap()).unwrap();
    assert_eq!(lines.len(), 2);
    let mut cache = Cache::default();
    let f = evaluate(e.project(), FIRST, 0.0.into(), &mut cache).unwrap();
    let pose = Pose::new(e.project(), f, OBJ).unwrap();
    let item = e.project().item(PAINT).unwrap();
    assert_eq!(pose.pick(item, [22., 32.]).unwrap(), Some(0));
    assert_eq!(pose.pick(item, [42., 32.]).unwrap(), Some(1));
    assert_eq!(pose.pick(item, [32., 32.]).unwrap(), None);
    e.undo();
    assert!(read(e.project().item(PAINT).unwrap()).unwrap().is_empty());
}

#[test]
fn draw_in_two_poses_and_seek_on_bending_cloth() {
    let (mut e, mut s) = setup();
    let bytes = cloth();
    let pose = |s: &mut Scene, t| {
        s.parts = Model::morphed(&bytes, 0, t)
            .parts
            .into_iter()
            .map(|p| (OBJ, p))
            .collect();
        assert_eq!(s.parts.len(), 1);
    };
    for t in [0., 1.] {
        pose(&mut s, t);
        let op = append(
            &s,
            e.project().item(PAINT).unwrap(),
            (64, 64),
            &[[32., 32.], [34., 32.]],
            pen(),
        )
        .unwrap();
        e.manual(vec![op]).unwrap();
    }
    let lines = read(e.project().item(PAINT).unwrap()).unwrap();
    assert_eq!(lines.len(), 2);
    for t in [1., 0., 0.75, 0.25, 1.] {
        pose(&mut s, t);
        let mesh = faces(&s, OBJ).unwrap();
        let [a, b, c] = mesh[0];
        let normal = (b - a).cross(c - a).normalize();
        for line in &lines {
            for point in &line.points {
                let p = point.at(&mesh).unwrap();
                assert!((p - a).dot(normal).abs() < 1e-5);
            }
        }
        let angle = t * std::f32::consts::FRAC_PI_3;
        let expected = Vec3::new(t * 0.25, (angle.cos() - 1.) * 0.5, angle.sin() * 0.5);
        assert!(lines[0].points[0].at(&mesh).unwrap().distance(expected) < 1e-5);
    }
}

#[test]
fn save_reopen_and_undo_surface_line() {
    let (mut e, s) = setup();
    let op = append(
        &s,
        e.project().item(PAINT).unwrap(),
        (64, 64),
        &[[32.5, 32.5]],
        pen(),
    )
    .unwrap();
    e.manual(vec![op]).unwrap();
    let root = std::path::PathBuf::from(format!("../../target/face-lines-{}", std::process::id()));
    let writer = storage::Writer::new(root.clone());
    writer
        .submit(e.project(), storage::Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    drop(writer);
    let saved = storage::open(&root).unwrap();
    let pixel = |p: &Project| {
        let mut cache = Cache::default();
        let frame = evaluate(p, FIRST, 0.0.into(), &mut cache).unwrap();
        project(
            &crate::Input {
                draft: false,
                project: p,
                frame,
                layer: None,
            },
            p.item(PAINT).unwrap(),
            &vec![[0; 4]; 4096],
        )
        .unwrap()[32 * 64 + 32]
    };
    assert_eq!(pixel(&saved), pen().color);
    e.undo();
    assert_eq!(pixel(e.project()), [0; 4]);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn reordered_faces_then_missing_then_restored() {
    let (mut e, s) = setup();
    let op = append(
        &s,
        e.project().item(PAINT).unwrap(),
        (64, 64),
        &[[32., 32.], [34., 32.]],
        pen(),
    )
    .unwrap();
    e.manual(vec![op]).unwrap();
    let mut swapped = s.clone();
    for (_, part) in &mut swapped.parts {
        Arc::make_mut(&mut part.mesh).reverse()
    }
    let mut empty = s.clone();
    empty.parts.clear();
    let item = e.project().item(PAINT).unwrap();
    let at = |item: &Item, s: &Scene| {
        read(item).unwrap()[0].points[0]
            .at(&faces(s, OBJ).unwrap())
            .unwrap()
    };
    let original = at(item, &s);
    for (before, after, lost) in [
        (&s, &swapped, vec![]),
        (&swapped, &empty, vec![1]),
        (&empty, &s, vec![]),
    ] {
        let (op, missing) = rebind(e.project().item(PAINT).unwrap(), before, after, 0.01).unwrap();
        assert_eq!(missing, lost);
        e.manual(vec![op]).unwrap();
        let item = e.project().item(PAINT).unwrap();
        assert_eq!(unresolved(item, after).unwrap(), lost);
        assert_eq!(
            super::missing(item)
                .unwrap()
                .into_iter()
                .map(|i| i + 1)
                .collect::<Vec<_>>(),
            lost
        );
        if lost.is_empty() {
            assert!(at(item, after).distance(original) < 1e-5)
        }
    }
}

#[test]
fn reject_broken_line_without_replacing_the_drawing() {
    let (e, s) = setup();
    let item = e.project().item(PAINT).unwrap();
    for rows in [
        vec![[1., 3.]],
        vec![[65537., 3.], [0., 0.]],
        vec![[1., 3.], [0., 0.], [0., 0.], [2., 0.], [0., 0.], [0., 0.]],
    ] {
        let broken = item.clone().with(KEY, Value::Points(rows));
        assert!(append(&s, &broken, (64, 64), &[[32., 32.]], pen()).is_err());
    }
}
