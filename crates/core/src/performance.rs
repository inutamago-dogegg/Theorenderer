use super::*;
use std::hint::black_box;
use std::time::Instant;

#[test]
fn t17_incremental_cost() {
    let mut e = Editor::new(Project::new("高さ".into(), 64, 64).unwrap());
    let mut ops = Vec::new();
    for i in 1..=1000 {
        let id = Id(Kind::Object, i);
        ops.push(Op::Create(Item::new(id, Some(FIRST))));
        for n in 0..10 {
            ops.push(Op::PutKey(Key::new(
                0,
                id.at("position.y"),
                Time::from(n as f64),
                Value::Number((i + n) as f64),
            )))
        }
    }
    let object = Id(Kind::Object, 507);
    let addr = object.at("position.y");
    let corr = Id(Kind::Correction, 1);
    ops.push(Op::Create(
        Item::new(corr, Some(FIRST))
            .with("target", Value::Address(addr.clone()))
            .with("delta", Value::Number(0.)),
    ));
    e.manual(ops).unwrap();
    assert_eq!(e.project.motion.keys.len(), 10000);
    let t = 4.5.into();
    let mut cache = Cache::default();
    evaluate(e.project(), FIRST, t, &mut cache).unwrap();
    assert_eq!(cache.counts.interpolated.len(), 1000);
    evaluate(e.project(), FIRST, t, &mut cache).unwrap();
    assert_eq!(cache.counts, eval::Counts::default());
    let mut delta = vec![];
    let mut full = vec![];
    let mut ratios = vec![];
    for i in 0..100 {
        e.manual(vec![Op::Set(
            corr.at("delta"),
            Value::Number(if i % 2 == 0 { 1. } else { 0. }),
        )])
        .unwrap();
        let start = Instant::now();
        black_box(evaluate(e.project(), FIRST, t, &mut cache).unwrap());
        let dt = start.elapsed().as_secs_f64() * 1000.;
        let mut fresh = Cache::default();
        let start = Instant::now();
        black_box(evaluate(e.project(), FIRST, t, &mut fresh).unwrap());
        let ft = start.elapsed().as_secs_f64() * 1000.;
        assert_eq!(cache.last(), fresh.last());
        let count = &cache.counts;
        assert_eq!(count.computed.get(&addr), Some(&1));
        assert_eq!(count.transforms, BTreeMap::from([(object, 1)]));
        assert!(count.computed.keys().all(|a| a.0 == object || a.0 == corr));
        assert_eq!(count.interpolated, BTreeMap::from([(addr.clone(), 1)]));
        assert_eq!(count.computed.len(), 2);
        assert_eq!(count.computed[&corr.at("delta")], 1);
        assert_eq!(fresh.counts.interpolated.len(), 1000);
        assert_eq!(fresh.counts.transforms.len(), 1000);
        if i == 0 {
            println!(
                "changed: {count:?}, full: values={} tracks={} objects={}",
                fresh.counts.computed.len(),
                fresh.counts.interpolated.len(),
                fresh.counts.transforms.len()
            );
        }
        delta.push(dt);
        full.push(ft);
        ratios.push(dt / ft);
    }
    for (name, v) in [("delta_ms", delta), ("full_ms", full), ("ratio", ratios)] {
        let mut v = v;
        v.sort_by(f64::total_cmp);
        println!(
            "{name}: median={:.8}, p95={:.8}",
            (v[49] + v[50]) * 0.5,
            v[94]
        );
    }
}
