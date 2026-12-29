use super::*;

const ID: Id = Id(Kind::Node, 1);
const R: Range = Range {
    start: 11,
    end: 75,
    step: 1,
};

fn scene() -> Editor {
    let mut e = Editor::new(Project::new("揺れ".into(), 64, 64).unwrap());
    e.manual(vec![Op::Create(
        Item::new(ID, Some(FIRST))
            .with("op", Value::Choice("spring".into()))
            .with("input", Value::Number(3.)),
    )])
    .unwrap();
    e
}

fn read(e: &Editor, t: usize, c: &mut Cache) -> f64 {
    evaluate(e.project(), FIRST, Time::fraction(t as i64, 60).unwrap(), c)
        .unwrap()
        .values[&ID.at("out")]
        .value
        .number()
        .unwrap()
}

#[test]
fn seek_saved_range_after_changing_input_and_undo_release() {
    let mut e = scene();
    let mut c = Cache::default();
    let live: Vec<_> = (0..=76).map(|t| read(&e, t, &mut c)).collect();
    e.manual(freeze_range(e.project(), ID, R, None).unwrap())
        .unwrap();
    assert!(!status(e.project(), ID).unwrap().unwrap().stale);
    e.manual(vec![Op::Set(ID.at("input"), Value::Number(-1.))])
        .unwrap();
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("range-{}", e.project().project_id));
    storage::Writer::new(dir.clone())
        .submit(e.project(), storage::Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let mut e = Editor::new(storage::open(&dir).unwrap());
    assert!(status(e.project(), ID).unwrap().unwrap().stale);
    for t in [75, 11, 52, 23] {
        assert_eq!(read(&e, t, &mut c), live[t]);
    }
    for t in [10, 76] {
        assert_ne!(read(&e, t, &mut c), live[t]);
    }
    e.manual(release(e.project().item(ID).unwrap()).unwrap())
        .unwrap();
    assert_ne!(read(&e, 23, &mut c), live[23]);
    e.undo();
    assert_eq!(read(&e, 23, &mut c), live[23]);
}

#[test]
fn sparse_end_and_editable_keys_stay_within_requested_error() {
    let mut e = scene();
    let mut c = Cache::default();
    let end = read(&e, 75, &mut c);
    e.manual(freeze_range(e.project(), ID, Range { step: 7, ..R }, None).unwrap())
        .unwrap();
    assert_eq!(read(&e, 75, &mut c), end);
    let before: Vec<_> = (11..=75).map(|t| read(&e, t, &mut c)).collect();
    e.manual(to_keys(e.project(), ID, 0.05, None).unwrap())
        .unwrap();
    for (t, x) in (11..=75).zip(before) {
        assert!((read(&e, t, &mut c) - x).abs() <= 0.05);
    }
    let keys = e.project().keys(&ID.at("fixedValue"));
    assert!(keys.len() < 65);
    let mut first = keys[0].clone();
    first.value = Value::Number(8.);
    e.manual(vec![Op::PutKey(first)]).unwrap();
    assert_eq!(read(&e, 11, &mut c), 8.);
    assert!(!status(e.project(), ID).unwrap().unwrap().stale);
}

#[test]
fn cancelled_or_invalid_replacement_keeps_the_previous_motion() {
    let mut e = scene();
    e.manual(freeze_range(e.project(), ID, R, None).unwrap())
        .unwrap();
    let before = e.project().clone();
    assert!(freeze_range(e.project(), ID, R, Some(Arc::new(AtomicBool::new(true)))).is_err());
    for r in [
        Range { step: 0, ..R },
        Range {
            end: usize::MAX,
            ..R
        },
        Range { start: 76, ..R },
    ] {
        assert!(freeze_range(e.project(), ID, r, None).is_err());
    }
    assert!(
        e.manual(vec![Op::Set(
            ID.at("fixedRange"),
            Value::Points(vec![[0., 1.]])
        )])
        .is_err()
    );
    assert_eq!(e.project(), &before);
}
