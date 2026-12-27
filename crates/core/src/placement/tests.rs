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
