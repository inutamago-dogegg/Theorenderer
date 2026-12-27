use super::*;
use V::*;
use theo_core::{Content, Layer};
pub(super) fn build(name: &str) -> Result<Project, String> {
    let mut e = Editor::new(Project::new(name.into(), 1280, 720)?);
    let stage = e.project().selected_stage();
    let item =
        |k, n, title: &str| Item::new(KeyId(k, n), Some(stage)).with("name", Text(title.into()));
    let mut ops = vec![
        Op::Layer(
            Box::new(Layer::screen(2, stage, "水門".into(), Content::Scene3D)),
            1,
        ),
        Op::Create(
            item(K::Camera, 1, "水路から")
                .with("position.z", Number(10.))
                .with("position.y", Number(1.))
                .with("rotation.x", Number(-5.))
                .with("fov", Number(42.)),
        ),
        Op::Set(stage.at("camera"), Ref(Some(KeyId(K::Camera, 1)))),
        Op::Create(
            item(K::Sky, 1, "薄暮")
                .with("top", Color([0.04, 0.18, 0.36, 1.]))
                .with("horizon", Color([1., 0.65, 0.33, 1.]))
                .with("ambient", Color([0.38, 0.48, 0.67, 1.])),
        ),
        Op::Set(stage.at("sky"), Ref(Some(KeyId(K::Sky, 1)))),
        Op::Create(
            item(K::Light, 1, "西日")
                .with("type", Choice("directional".into()))
                .with("rotation.x", Number(-38.))
                .with("rotation.y", Number(-28.))
                .with("color", Color([1., 0.77, 0.49, 1.]))
                .with("intensity", Number(2.4)),
        ),
    ];
    for (j, (name, c)) in [
        ("青銅", [0.025, 0.24, 0.25, 1.]),
        ("真鍮", [0.97, 0.43, 0.08, 1.]),
        ("石", [0.33, 0.37, 0.44, 1.]),
        ("水", [0.018, 0.28, 0.48, 1.]),
        ("鉄", [0.04, 0.065, 0.11, 1.]),
    ]
    .into_iter()
    .enumerate()
    {
        ops.push(Op::Create(
            Item::new(KeyId(K::Material, j as u64 + 1), None)
                .with("name", Text(name.into()))
                .with("color", Color(c))
                .with("roughness", Number(0.55)),
        ))
    }
    let mut n = 0;
    let mut part = |name: &str,
                    shape: &str,
                    xyz: [f64; 3],
                    size: [f64; 3],
                    mat: u64,
                    parent: Option<KeyId>,
                    angle: f64| {
        n += 1;
        let mut i = item(K::Object, n, name)
            .with("shape", Choice(shape.into()))
            .with("rotation.z", Number(angle))
            .with("parent", Ref(parent));
        if shape == "torus" {
            i = i.with("rotation.x", Number(90.))
        }
        for (j, axis) in ["x", "y", "z"].into_iter().enumerate() {
            i = i
                .with(&format!("position.{axis}"), Number(xyz[j]))
                .with(&format!("scale.{axis}"), Number(size[j]))
        }
        let id = i.id;
        ops.push(Op::Create(i));
        ops.push(Op::Create(
            item(K::Binding, n, name)
                .with("material", Ref(Some(KeyId(K::Material, mat))))
                .with("object", Ref(Some(id))),
        ));
        id
    };
    let door = part("扉", "box", [0., -1., 0.], [3.8, 2.4, 0.24], 1, None, 0.);
    let wheel = part(
        "歯車",
        "sphere",
        [2.15, 1., 0.65],
        [0.34, 0.34, 0.34],
        5,
        None,
        0.,
    );
    part(
        "輪",
        "torus",
        [0., 0., 0.],
        [4.1, 4.1, 4.1],
        2,
        Some(wheel),
        0.,
    );
    for j in 0..12 {
        let a = j as f64 * std::f64::consts::TAU / 12.;
        part(
            "歯",
            "box",
            [2.05 * a.cos(), 2.05 * a.sin(), 0.],
            [0.66, 0.42, 0.55],
            2,
            Some(wheel),
            a.to_degrees(),
        );
    }
    for j in 0..3 {
        part(
            "スポーク",
            "box",
            [0., 0., 0.],
            [3.3, 0.29, 0.36],
            2,
            Some(wheel),
            j as f64 * 60.,
        );
    }

    for x in [-2.25, 2.25] {
        part("支柱", "box", [x, 0., 0.], [0.74, 5., 0.93], 3, None, 0.);
        part(
            "笠石",
            "box",
            [x, 2.48, 0.],
            [0.99, 0.24, 1.12],
            5,
            None,
            0.,
        );
        part(
            "護岸",
            "box",
            [x * 2., -1.4, 0.],
            [3.8, 2.5, 1.],
            3,
            None,
            0.,
        );
    }
    for j in -3..=3 {
        part(
            "補強板",
            "box",
            [j as f64 * 0.14, 0., 0.58],
            [0.015, 0.99, 0.22],
            5,
            Some(door),
            0.,
        );
    }
    part("梁", "box", [0., 2.12, 0.], [4.4, 0.34, 0.55], 5, None, 0.);
    part("水面", "box", [0., -2.29, 0.], [36., 0.2, 24.], 4, None, 0.);
    e.manual(ops)?;
    let mut ch = Changes::new(e.project(), stage);
    let cycle = ch.add("cycle", pos2(-382., 0.), 0.);
    for (j, (dest, m)) in [(door.at("position.y"), 2.), (wheel.at("rotation.z"), -165.)]
        .into_iter()
        .enumerate()
    {
        let scale = ch.add("multiply", pos2(-152., j as f32 * 138.), 0.);
        ch.ops.push(Op::Set(scale.at("other"), Number(m)));
        ch.link(cycle.at("out"), scale.at("input"));
        if j == 0 {
            let shift = ch.add("add", pos2(72., 0.), 0.);
            ch.ops.push(Op::Set(shift.at("other"), Number(-1.)));
            ch.link(scale.at("out"), shift.at("input"));
            ch.link(shift.at("out"), dest)
        } else {
            ch.link(scale.at("out"), dest)
        }
    }
    let ops = ch.ops;
    e.manual(ops)?;
    Ok(e.project().clone())
}
#[test]
fn gate_motion() {
    let p = build("水門").unwrap();
    let mut cache = theo_core::Cache::default();
    for (t, h, angle) in [(0., -1., 0.), (3., 1., -165.), (6., -1., 0.)] {
        let frame = theo_core::evaluate(&p, p.selected_stage(), t.into(), &mut cache).unwrap();
        for (n, k, v) in [(1, "position.y", h), (2, "rotation.z", angle)] {
            assert!(
                (frame.values[&KeyId(K::Object, n).at(k)]
                    .value
                    .number()
                    .unwrap()
                    - v)
                    .abs()
                    < 1e-8
            )
        }
    }

    let mut e = Editor::new(p);
    let door = KeyId(K::Object, 1).at("position.y");
    let stage = e.project().selected_stage();
    e.set_at(stage, door.clone(), 3.0.into(), Number(1.25), false)
        .unwrap();
    assert!(edges(e.project()).any(|(_, _, a)| a == &door));
    let f = theo_core::evaluate(e.project(), stage, 0.0.into(), &mut cache).unwrap();
    assert_eq!(f.values[&door].value, Number(-0.75));
    assert_eq!(
        f.values[&KeyId(K::Object, 2).at("rotation.z")].value,
        Number(0.)
    );
}
