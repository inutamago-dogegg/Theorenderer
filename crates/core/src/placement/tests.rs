use super::*;
use crate::{Cache, Editor, FIRST, Item, Op, Project, evaluate, storage};
const RULE: Id = Id(Kind::Node, 1);
const FIX: Id = Id(Kind::Node, 2);
fn read(p: &Project) -> Vec<CopyPose> {
    poses(
        evaluate(p, FIRST, 0.0.into(), &mut Cache::default()).unwrap(),
        RULE,
    )
}
#[test]
fn keep_adjustment_through_prepend_loss_and_reopen() {
    let mut e = Editor::new(Project::new("灯".into(), 320, 200).unwrap());
    let rule = Item::new(RULE, Some(FIRST))
        .with("op", Value::Choice("array".into()))
        .with("spread", Value::Number(0.2))
        .with("layout", Value::Choice("curve".into()));
    let fix = Item::new(FIX, Some(FIRST))
        .with("op", Value::Choice("adjust".into()))
        .with("element", Value::Element(RULE, "5".into()))
        .with("lift", Value::Number(2.))
        .with("color", Value::Color([1., 0., 0., 1.]))
        .with("tinted", Value::Bool(true));
    e.manual(vec![Op::Create(rule), Op::Create(fix)]).unwrap();
    let before = read(e.project());
    let duplicate = Item::new(Id(Kind::Node, 3), Some(FIRST))
        .with("op", Value::Choice("adjust".into()))
        .with("element", Value::Element(RULE, "5".into()));
    assert!(e.manual(vec![Op::Create(duplicate)]).is_err());
    assert_eq!(read(e.project()), before);
    assert_eq!(before[5].offset[2], 2.);
    assert_eq!(before[5].color, Some([1., 0., 0., 1.]));
    e.manual(vec![
        Op::Set(RULE.at("first"), Value::Int(-1)),
        Op::Set(RULE.at("copies"), Value::Number(7.)),
    ])
    .unwrap();
    assert_eq!(read(e.project())[1..], before);
    e.manual(vec![Op::Set(RULE.at("copies"), Value::Number(6.))])
        .unwrap();
    assert!(read(e.project()).iter().all(|p| p.color.is_none()));
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!(
            "placement-{}-{}",
            std::process::id(),
            e.project().project_id
        ));
    storage::Writer::new(dir.clone())
        .submit(e.project(), storage::Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let mut e = Editor::new(storage::open(&dir).unwrap());
    assert_eq!(
        e.project().read_value(&FIX.at("element")).unwrap(),
        Value::Element(RULE, "5".into())
    );
    e.manual(vec![Op::Set(
        FIX.at("element"),
        Value::Element(RULE, "-1".into()),
    )])
    .unwrap();
    assert_eq!(read(e.project())[0].color, before[5].color);
    e.undo();
    assert!(read(e.project()).iter().all(|p| p.color.is_none()));
}
#[test]
fn a_named_number_drives_only_the_selected_shapes_size_and_opacity() {
    let mut e = Editor::new(Project::new("窓".into(), 160, 90).unwrap());
    let rule = Item::new(RULE, Some(FIRST)).with("op", Value::Choice("array".into()));
    let fix = Item::new(FIX, Some(FIRST))
        .with("op", Value::Choice("adjust".into()))
        .with("element", Value::Element(RULE, "1".into()))
        .with("copyName", Value::Text("明るさ".into()))
        .with("copyValue", Value::Number(45.));
    let wire = |id, key: &str| {
        Op::Create(
            Item::new(Id(Kind::Wire, id), Some(FIRST))
                .with("from", Value::Address(FIX.at("copyValue")))
                .with("to", Value::Address(FIX.at(key))),
        )
    };
    e.manual(vec![
        Op::Create(rule),
        Op::Create(fix),
        wire(1, "copyAlpha"),
        wire(2, "copyScale"),
    ])
    .unwrap();
    for v in [45., 70.] {
        if v != 45. {
            e.manual(vec![Op::Set(FIX.at("copyValue"), Value::Number(v))])
                .unwrap();
        }
        for pose in read(e.project()) {
            let expected = if pose.slot == 1 { v / 100. } else { 1. };
            assert_eq!((pose.alpha, pose.scale), (expected, expected));
        }
    }
}

#[test]
fn spacing_heading_and_limits() {
    let mut e = Editor::new(Project::new("列".into(), 320, 200).unwrap());
    e.manual(vec![Op::Create(
        Item::new(RULE, Some(FIRST))
            .with("op", Value::Choice("array".into()))
            .with("layout", Value::Choice("grid".into()))
            .with("spacing", Value::Number(2.))
            .with("followPath", Value::Bool(true)),
    )])
    .unwrap();
    assert_eq!(read(e.project())[4].offset, [2., 2., 0.]);
    e.manual(vec![Op::Set(
        RULE.at("layout"),
        Value::Choice("circle".into()),
    )])
    .unwrap();
    let ring = read(e.project());
    for v in ring {
        assert!((v.offset[0].hypot(v.offset[1]) * TAU - 12.).abs() < 1e-8);
        assert!(v.angle > 0.)
    }
    assert!(
        e.manual(vec![Op::Set(RULE.at("copies"), Value::Number(10001.))])
            .is_err()
    );
}

#[test]
fn accepting_a_delay_moves_only_one_copy_back_in_time_and_undo_restores_it() {
    use crate::{Grant, Key, Origin};
    let mut e = Editor::new(Project::new("行列".into(), 160, 90).unwrap());
    let object = Id(Kind::Object, 1);
    let key = |time: f64, x| {
        Op::PutKey(Key::new(
            0,
            object.at("position.x"),
            time.into(),
            Value::Number(x),
        ))
    };
    e.manual(vec![
        Op::Create(Item::new(RULE, Some(FIRST)).with("op", Value::Choice("array".into()))),
        Op::Create(
            Item::new(FIX, Some(FIRST))
                .with("op", Value::Choice("adjust".into()))
                .with("element", Value::Element(RULE, "1".into())),
        ),
        Op::Create(
            Item::new(object, Some(FIRST))
                .with("shape", Value::Choice("cylinder".into()))
                .with("pattern", Value::Ref(Some(RULE))),
        ),
        key(0., 1.),
        key(1., 4.),
    ])
    .unwrap();
    let variant = e.project().next_id(Kind::Variant);
    e.propose(
        Item::new(variant, Some(FIRST)),
        e.project().batch(
            Origin::Screen,
            vec![Op::Set(FIX.at("copyDelay"), Value::Number(1.))],
        ),
        &Grant::manual(),
    )
    .unwrap();
    let positions = |p: &Project| {
        let mut cache = Cache::default();
        let f = evaluate(p, FIRST, 1.0.into(), &mut cache).unwrap();
        [0, 1, 2].map(|slot| {
            f.copy_transforms
                .get(&(object, slot))
                .unwrap_or(&f.transforms[&object])[0][3]
        })
    };
    assert_eq!(positions(e.project()), [4.; 3]);
    e.accept_together(&BTreeMap::from([(
        variant,
        std::collections::BTreeSet::from([1]),
    )]))
    .unwrap();
    assert_eq!(positions(e.project()), [4., 1., 4.]);
    e.undo();
    assert_eq!(positions(e.project()), [4.; 3]);
}

#[test]
fn crossing_the_line_keeps_the_last_valid_face_and_repair_resumes_updates() {
    use crate::{Content, Ink, Layer, Line, drawing::point};
    let mut e = Editor::new(Project::new("折り紙".into(), 160, 90).unwrap());
    let line = |corner| Line {
        id: 7,
        style: Default::default(),
        points: [[0., 0.], [20., 0.], corner, [0., 20.]]
            .map(|xy| point(xy, 2.))
            .to_vec(),
        closed: true,
        fill: None,
        ink: Ink {
            version: 1,
            tip: "round".into(),
            image: None,
            color: [0, 0, 0, 255],
            spacing: 1.,
            pressure: vec![],
            scatter: 0.,
            mix: 0.,
            seed: 0,
        },
    };
    let layer = Layer::screen(
        2,
        FIRST,
        "輪郭".into(),
        Content::Vector(vec![line([20., 20.])]),
    );
    let id = layer.uid();
    e.manual(vec![
        Op::Layer(Box::new(layer), 1),
        Op::Create(
            Item::new(RULE, Some(FIRST))
                .with("op", Value::Choice("array".into()))
                .with("form", Value::Choice("face".into()))
                .with("outlineLayer", Value::Ref(Some(id)))
                .with("outlineLine", Value::Text("7".into())),
        ),
    ])
    .unwrap();
    let face = |p: &Project| {
        let mut cache = Cache::default();
        let f = evaluate(p, FIRST, 0.0.into(), &mut cache).unwrap();
        (f.outlines[&RULE].clone(), f.broken_outlines.contains(&RULE))
    };
    let first = face(e.project());
    e.manual(vec![Op::Lines(id, vec![line([12., 20.])])])
        .unwrap();
    let valid = face(e.project());
    assert_ne!(first.0, valid.0);
    e.manual(vec![Op::Lines(id, vec![line([-5., 10.])])])
        .unwrap();
    assert_eq!(face(e.project()), (valid.0, true));
    e.manual(vec![Op::Lines(id, vec![line([20., 20.])])])
        .unwrap();
    assert_eq!(face(e.project()), first);
}

#[test]
fn renaming_one_of_two_numbers_keeps_the_picture_and_rejects_a_duplicate() {
    let mut e = Editor::new(Project::new("窓".into(), 160, 90).unwrap());
    let extra = Id(Kind::Node, 3);
    let make = |id, key: &str, name: &str, v| {
        Op::Create(
            Item::new(id, Some(FIRST))
                .with("op", Value::Choice("adjust".into()))
                .with("element", Value::Element(RULE, key.into()))
                .with("copyName", Value::Text(name.into()))
                .with("copyValue", Value::Number(v)),
        )
    };
    let wire = |id, from: Id, key: &str| {
        Op::Create(
            Item::new(Id(Kind::Wire, id), Some(FIRST))
                .with("from", Value::Address(from.at("copyValue")))
                .with("to", Value::Address(FIX.at(key))),
        )
    };
    e.manual(vec![
        Op::Create(Item::new(RULE, Some(FIRST)).with("op", Value::Choice("array".into()))),
        make(FIX, "1", "幅", 75.),
        make(extra, "1:3", "光", 30.),
        wire(1, FIX, "copyScale"),
        wire(2, extra, "copyAlpha"),
    ])
    .unwrap();
    let before = read(e.project());
    assert_eq!((before[1].scale, before[1].alpha), (0.75, 0.3));
    let rename = |name: &str| vec![Op::Set(extra.at("copyName"), Value::Text(name.into()))];
    assert!(e.manual(rename("幅")).is_err());
    e.manual(rename("明るさ")).unwrap();
    assert_eq!(read(e.project()), before);
    e.manual(vec![Op::Set(extra.at("copyValue"), Value::Number(50.))])
        .unwrap();
    assert_eq!(read(e.project())[1].alpha, 0.5);
}

#[test]
fn accepting_a_delayed_point_changes_its_stroke_and_undo_restores_the_pixels() {
    use crate::{Content, Ink, Layer, Line, drawing::point};
    let mut e = Editor::new(Project::new("折り紙".into(), 160, 90).unwrap());
    let line = |corner| Line {
        id: 7,
        style: Default::default(),
        points: [[0., 0.], [20., 0.], corner, [0., 20.]]
            .map(|xy| point(xy, 2.))
            .to_vec(),
        closed: true,
        fill: None,
        ink: Ink {
            version: 1,
            tip: "round".into(),
            image: None,
            color: [0, 0, 0, 255],
            spacing: 1.,
            pressure: vec![],
            scatter: 0.,
            mix: 0.,
            seed: 0,
        },
    };
    let layer = Layer::screen(
        2,
        FIRST,
        "輪郭".into(),
        Content::Vector(vec![line([20., 20.])]),
    );
    let id = layer.uid();

    use crate::{Grant, Key, Origin};
    let key =
        |time: f64, x| Op::PutKey(Key::new(0, FIX.at("shiftX"), time.into(), Value::Number(x)));
    e.manual(vec![
        Op::Layer(Box::new(layer), 1),
        Op::Create(
            Item::new(FIX, Some(FIRST))
                .with("op", Value::Choice("adjust".into()))
                .with("element", Value::Element(id, "2".into()))
                .with("tinted", Value::Bool(true))
                .with("color", Value::Color([1., 0., 0., 1.]))
                .with("copyScale", Value::Number(250.)),
        ),
        key(0., 0.),
        key(1., 20.),
    ])
    .unwrap();
    let draw = |p: &Project| {
        let mut cache = Cache::default();
        let f = evaluate(p, FIRST, 1.0.into(), &mut cache).unwrap();
        crate::drawing::raster_layer(p.layer(id).unwrap(), f, 160, 90)
    };
    let before = draw(e.project());
    assert!(before[20 * 160 + 40][0] > 240);
    let variant = e.project().next_id(Kind::Variant);
    e.propose(
        Item::new(variant, Some(FIRST)),
        e.project().batch(
            Origin::Screen,
            vec![Op::Set(FIX.at("copyDelay"), Value::Number(1.))],
        ),
        &Grant::manual(),
    )
    .unwrap();
    assert_eq!(draw(e.project()), before);
    e.accept_together(&BTreeMap::from([(
        variant,
        std::collections::BTreeSet::from([1]),
    )]))
    .unwrap();
    let after = draw(e.project());
    assert_eq!(after[20 * 160 + 40][3], 0);
    assert!(after[20 * 160 + 20][0] > 240);
    e.undo();
    assert_eq!(draw(e.project()), before);
}
