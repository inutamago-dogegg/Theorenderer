use super::*;
fn adopt(e: &mut Editor, ids: &[u64]) -> Checked<()> {
    e.accept(
        VAR,
        ids.iter().copied().collect(),
        "配色".into(),
        &Grant::manual(),
    )
}
#[test]
fn t08_partial() {
    let e = complete();
    let root = path();
    save(&root, e.project(), Create, |_| Ok(())).unwrap();
    let mut e = Editor::new(open(&root).unwrap());
    let start = e.project.clone();
    let color = SKY.at("top");
    let preview = start.variant(VAR).unwrap().overlay().unwrap();
    assert_ne!(start.read_value(&color), preview.read_value(&color));
    adopt(&mut e, &[1]).unwrap();
    assert!(adopt(&mut e, &[1]).is_err());
    assert_eq!(e.project.read_value(&color), preview.read_value(&color));
    assert_eq!(
        e.project.read_value(&A.at("name")),
        start.read_value(&A.at("name"))
    );
    let after = e.project.clone();
    e.undo();
    assert_eq!(e.project, start);
    e.redo();
    assert_eq!(e.project, after);
    e.undo();
    save(&root, &e.project, Save, |_| Ok(())).unwrap();
    assert_eq!(open(&root).unwrap(), start);
    let mut e = basic();
    proposal(
        &mut e,
        vec![
            Op::Create(scene(NODE).with("op", Choice("time".into()))),
            wire(WIRE, NODE.at("out"), y()),
        ],
    );
    assert_eq!(
        e.project
            .variant(VAR)
            .unwrap()
            .required(&Set::from([2]))
            .unwrap(),
        Set::from([1])
    );
    assert!(adopt(&mut e, &[2]).is_err());
    assert!(e.project.item(NODE).is_err());
    adopt(&mut e, &[1, 2]).unwrap();
    assert_eq!(frame(&e.project).values[&y()].value, Number(1.));
}
#[test]
fn t09_concurrent() {
    let mut local = basic();
    let grant = Grant {
        origin: Origin::Ai,
        direct: false,
        scope: Some(Set::from([OTHER, B])),
        fixed: Set::new(),
    };
    let batch = local
        .project
        .batch(Origin::Ai, vec![set(MAT, "roughness", Number(0.2))]);
    local.propose(scene(VAR), batch, &grant).unwrap();
    adopt(&mut local, &[1]).unwrap();
    assert_eq!(
        local.project.read_value(&OTHER.at("roughness")),
        Ok(Number(0.2))
    );
    assert_eq!(
        local.project.read_value(&MAT.at("roughness")),
        Ok(Number(0.5))
    );
    let mut e = basic();
    let key = |n| Op::PutKey(Key::new(1, y(), 0.0.into(), Number(n)));
    proposal(&mut e, vec![key(4.)]);
    e.manual(vec![key(5.)]).unwrap();
    assert_eq!(adopt(&mut e, &[1]), Err(variant::CONFLICT));
    assert_eq!(e.project.keys(&y())[0].value, Number(5.));
    e.undo();
    e.manual(vec![set(A, "name", Text("手元".into()))]).unwrap();
    let mut g = Grant::manual();
    g.direct = false;
    assert!(e.accept(VAR, Set::from([1]), String::new(), &g).is_err());
    g.direct = true;
    g.fixed.insert(B);
    assert!(e.accept(VAR, Set::from([1]), String::new(), &g).is_err());
    g.fixed.clear();
    g.scope = Some(Set::from([A]));
    assert!(e.accept(VAR, Set::from([1]), String::new(), &g).is_err());
    adopt(&mut e, &[1]).unwrap();
    assert_eq!(e.project.read_value(&A.at("name")), Ok(Text("手元".into())));
    let mut e = basic();
    proposal(&mut e, vec![Op::Clear(OTHER.at("color"))]);
    e.manual(vec![set(MAT, "color", Color([0.; 4]))]).unwrap();
    assert!(adopt(&mut e, &[1]).is_err());
    let mut e = basic();
    proposal(&mut e, vec![set(MAT, "roughness", Number(0.9))]);
    e.manual(vec![set(B, "fixed", Bool(true))]).unwrap();
    assert_eq!(adopt(&mut e, &[1]), Err(LOCKED));
    let b = e
        .project
        .batch(Origin::Ai, vec![set(B, "fixed", Bool(false))]);
    assert!(
        e.apply(
            &b,
            &Grant {
                origin: Origin::Ai,
                ..Grant::manual()
            }
        )
        .is_err()
    );
}
#[test]
fn t10_deterministic() {
    let mut e = basic();
    e.manual(vec![
        Op::Create(
            scene(NODE)
                .with("op", Choice("noise".into()))
                .with("input", Number(3.))
                .with("seed", Int(84)),
        ),
        wire(WIRE, NODE.at("out"), y()),
    ])
    .unwrap();
    let root = path();
    save(&root, &e.project, Create, |_| Ok(())).unwrap();
    let copy = open(&root).unwrap();
    let mut cache = Cache::default();
    for t in [0., 0.5, 1., 2., 1., 0.5, 0.] {
        let mut fresh = Cache::default();
        fresh.reverse = true;
        assert_eq!(
            evaluate(&e.project, FIRST, t.into(), &mut cache).unwrap(),
            evaluate(&copy, FIRST, t.into(), &mut fresh).unwrap()
        );
    }
    let mut other = basic();
    let mut interval = Cache::default();
    other
        .manual(vec![Op::PutKey(Key::new(2, y(), 2.0.into(), Number(99.)))])
        .unwrap();
    evaluate(&other.project, FIRST, 0.0.into(), &mut interval).unwrap();
    other
        .manual(vec![Op::PutKey(Key::new(2, y(), 2.0.into(), Number(21.)))])
        .unwrap();
    evaluate(&other.project, FIRST, 0.0.into(), &mut interval).unwrap();
    assert_eq!(interval.counts, eval::Counts::default());
    assert_eq!(
        evaluate(&other.project, FIRST, 1.0.into(), &mut interval).unwrap(),
        &frame(&other.project)
    );
    let old = cache.into_frame().unwrap();
    e.manual(vec![set(NODE, "input", Number(4.))]).unwrap();
    assert!(!old.current(&e.project, FIRST, 0.0.into()));
}
