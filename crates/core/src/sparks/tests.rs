use super::*;

fn setup() -> Editor {
    let mut e = Editor::new(Project::new("火花".into(), 96, 96).unwrap());
    let l = layer(e.project(), FIRST, [48., 72.], Preset::Sparks);
    e.manual(vec![Op::Layer(Box::new(l), 1)]).unwrap();
    e
}

#[test]
fn burst_expires_while_regular_drops_fall() {
    let e = setup();
    let p = e.project();
    let l = &p.layers()[1];
    let src = Source::new(l, vec![]).unwrap();
    let mut cache = Cache::default();
    let f = evaluate(p, FIRST, 0.5.into(), &mut cache).unwrap();
    let mut s = Settings::read(l, f).unwrap();
    s.burst = 3;
    s.rate = 4.;
    s.speed = 0.;
    s.gravity = 80.;
    s.drag = 0.;
    s.life = 1.;
    s.variation = 0.;
    let positions = |t| {
        let mut ys = vec![];
        s.visit(t, false, 0, &src, |g| {
            ys.push(g.at[1]);
            Ok(())
        })
        .unwrap();
        ys
    };
    assert_eq!(positions(0.5), [72., 74.5, 82., 82., 82.]);
    assert_eq!(positions(1.), [72., 74.5, 82., 94.5]);
}

#[test]
fn crowded_long_running_emitter_stays_bounded() {
    let e = setup();
    let p = e.project();
    let l = &p.layers()[1];
    let src = Source::new(l, vec![]).unwrap();
    let mut cache = Cache::default();
    let f = evaluate(p, FIRST, 1.0.into(), &mut cache).unwrap();
    let mut s = Settings::read(l, f).unwrap();
    s.rate = 50000.;
    s.life = 30.;
    let mut n = 0;
    s.visit(7200., false, 0, &src, |_| {
        n += 1;
        Ok(())
    })
    .unwrap();
    assert_eq!(n, LIMIT);
    // 再生中だけ間引き、同じ時刻で止めると全粒に戻る。
    for draft in [true, false] {
        n = 0;
        s.visit(7200., draft, 0, &src, |_| {
            n += 1;
            Ok(())
        })
        .unwrap();
        if draft {
            assert!((1..=4096).contains(&n));
        } else {
            assert_eq!(n, LIMIT);
        }
    }
}

#[test]
fn reopen_preserves_particles_and_plain_art() {
    let e = setup();
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
    std::fs::create_dir_all(&root).unwrap();
    let render = |p: &Project| {
        let mut cache = Cache::default();
        let f = evaluate(p, FIRST, 0.25.into(), &mut cache).unwrap();
        let frame = at_time(p, FIRST, f, |_| Err(MISSING)).unwrap();
        frame
            .as_ref()
            .unwrap_or(p)
            .layers()
            .iter()
            .map(|l| l.rgba(96, 96))
            .collect::<Vec<_>>()
    };
    let mut plain = Editor::new(Project::new("線".into(), 96, 96).unwrap());
    plain.begin([30., 30.]).unwrap();
    plain.finish(false);
    for (i, p) in [plain.project(), e.project()].into_iter().enumerate() {
        let dir = root.join(format!("sparks-{}-{i}", std::process::id()));
        storage::save(&dir, p, storage::Mode::Create, |_| Ok(())).unwrap();
        let saved = storage::open(&dir).unwrap();
        let expected = render(p);
        assert!(expected.last().unwrap().iter().any(|&c| c != 0));
        assert_eq!(expected, render(&saved));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn concave_outline_and_projected_face_limit_the_birth_area() {
    let mut l = setup().project().layers()[1].clone();
    l.values.insert(
        "spark_origin".into(),
        Value::Points(vec![
            [0., 0.],
            [8., 0.],
            [8., 2.],
            [2., 2.],
            [2., 8.],
            [0., 8.],
        ]),
    );
    let src = Source::new(&l, vec![]).unwrap();
    let mut seed = 42;
    for _ in 0..500 {
        let [x, y] = src.sample(&mut seed);
        assert!(x <= 2. || y <= 2.);
    }
    l.values.insert(
        "spark_surface".into(),
        Value::Ref(Some(Id(Kind::Object, 1))),
    );
    let src = Source::new(&l, vec![[[10., 10.], [20., 10.], [10., 20.]]]).unwrap();
    for _ in 0..100 {
        let [x, y] = src.sample(&mut seed);
        assert!(x >= 10. && y >= 10. && x + y <= 30.);
    }
}

#[test]
fn accept_only_speed_from_a_particle_variant() {
    let mut e = setup();
    let p = e.project();
    let id = p.next_id(Kind::Variant);
    let target = p.layers()[1].uid();
    let speed = target.at("spark_speed");
    let size = target.at("spark_size");
    let batch = p.batch(
        Origin::Screen,
        vec![
            Op::Set(speed.clone(), Value::Number(240.)),
            Op::Set(size.clone(), Value::Number(11.)),
        ],
    );
    let selected = batch.ops[0].0;
    e.propose(Item::new(id, Some(FIRST)), batch, &Grant::manual())
        .unwrap();
    e.accept(
        id,
        [selected].into_iter().collect(),
        String::new(),
        &Grant::manual(),
    )
    .unwrap();
    assert_eq!(e.project().read_value(&speed), Ok(Value::Number(240.)));
    assert_eq!(e.project().read_value(&size), Ok(Value::Number(3.)));
    e.undo();
    assert_eq!(e.project().read_value(&speed), Ok(Value::Number(160.)));
}
