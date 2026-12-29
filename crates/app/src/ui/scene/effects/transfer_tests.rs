use super::*;
use theo_core::{
    Editor, FIRST, Grant, Origin,
    storage::{self, Mode},
};

fn picture(scope: Kind, folder: bool) -> (Editor, Obj) {
    if scope == Kind::Object {
        return (crate::ui::tests::buoy(), Obj(Kind::Object, 1));
    }
    let mut e = Editor::new(Project::new("灯".into(), 128, 96).unwrap());
    let group = Obj(Kind::Layer, 2);
    let mut layer = Layer::screen(
        if folder { 3 } else { 2 },
        FIRST,
        "四角".into(),
        Content::Shape,
    );
    layer.values.extend([
        ("position.x".into(), Number(64.)),
        ("position.y".into(), Number(48.)),
        ("width".into(), Number(48.)),
        ("height".into(), Number(40.)),
        ("color".into(), Value::Color([0., 0., 1., 1.])),
    ]);
    if scope == Kind::Layer && !folder {
        use theo_core::{Ink, Line, drawing::point};
        layer = Layer::screen(
            2,
            FIRST,
            "線".into(),
            Content::Vector(vec![Line {
                id: 1,
                points: vec![point([20., 25.], 10.), point([88., 61.], 10.)],
                closed: false,
                style: Default::default(),
                fill: None,
                ink: Ink {
                    version: 1,
                    tip: "round".into(),
                    color: [40, 90, 180, 255],
                    image: None,
                    spacing: 1.,
                    pressure: vec![],
                    mix: 0.,
                    scatter: 0.,
                    seed: 0,
                },
            }]),
        );
    }
    let mut ops = vec![];
    if folder {
        layer.parent = Some(group);
        ops.push(Op::Layer(
            Box::new(Layer::screen(2, FIRST, "組".into(), Content::Folder)),
            1,
        ));
    }
    ops.push(Op::Layer(Box::new(layer), ops.len() + 1));
    e.manual(ops).unwrap();
    (e, if scope == Kind::Stage { FIRST } else { group })
}

fn number(e: &mut Editor, value: f64) -> Obj {
    let rule = Obj(Kind::Node, 1);
    let fix = Obj(Kind::Node, 2);
    let owner = e
        .project()
        .layers()
        .iter()
        .find(|l| matches!(l.content, Content::Vector(_)))
        .map_or(rule, Layer::uid);
    e.manual(vec![
        Op::Create(Item::new(rule, Some(FIRST)).with("op", Value::Choice("array".into()))),
        Op::Create(
            Item::new(fix, Some(FIRST))
                .with("op", Value::Choice("adjust".into()))
                .with("element", Value::Element(owner, "0:2".into()))
                .with("copyName", Text("明るさ".into()))
                .with("copyValue", Number(value)),
        ),
    ])
    .unwrap();
    fix
}

// 同名の数と式がある作品に写し、案を採った絵と再開後のPNGを元の画素と比べる。
fn round_trip(scope: Kind, folder: bool) {
    use theo_core::storage::clips::calculations::Group;
    let (mut source, owner) = picture(scope, folder);
    let fix = number(&mut source, 0.75);
    let group = Group::paint(
        "光".into(),
        "float4 paint(float2 uv) { return float4(x, 0.2, 0.1, 1); }".into(),
        0.,
    )
    .unwrap();
    let usage = group.place(&mut source, &[owner], &[]).unwrap()[0];
    let wire = source.project().next_id(Kind::Wire);
    let calc = source.project().next_id(Kind::Node);
    source
        .manual(vec![
            Op::Create(Item::new(calc, Some(FIRST)).with("op", Value::Choice("add".into()))),
            Op::Create(
                Item::new(wire, Some(FIRST))
                    .with("from", Value::Address(fix.at("copyValue")))
                    .with("to", Value::Address(calc.at("input"))),
            ),
            Op::Create(
                Item::new(Obj(Kind::Wire, wire.1 + 1), Some(FIRST))
                    .with("from", Value::Address(calc.at("out")))
                    .with("to", Value::Address(usage.at("paintX"))),
            ),
        ])
        .unwrap();
    let renderer = render::Renderer::new().unwrap();
    let pixels = |p: &Project| renderer.frame(p, 0.).unwrap();
    let expected = pixels(source.project());
    let copied = copy_stack(source.project(), owner);
    let inputs = Inputs::capture(
        source.project(),
        copied
            .iter()
            .flat_map(|c| std::iter::once(&c.usage).chain(&c.links)),
        &[],
    );
    assert!(inputs.fits(source.project(), &[owner]));
    if scope == Kind::Layer && !folder {
        assert!(!inputs.fits(source.project(), &[FIRST]));
    }
    source
        .manual(vec![Op::Set(fix.at("copyValue"), Number(0.1))])
        .unwrap();
    assert_ne!(pixels(source.project()), expected);

    let (mut dest, target) = picture(scope, folder);
    let old = number(&mut dest, 0.1);
    let def = dest.project().next_id(Kind::Effect);
    dest.manual(vec![Op::Create(
        Item::new(def, None)
            .with("name", Text("光".into()))
            .with("type", Text("paint".into()))
            .with(
                "source",
                Text("float4 paint(float2 uv) { return float4(0, 1, 0, 1); }".into()),
            ),
    )])
    .unwrap();
    let before = pixels(dest.project());
    let ops = paste_stack(dest.project(), &[target], &copied, Some(&inputs));
    dest.manual(ops).unwrap();
    assert_eq!(pixels(dest.project()), expected);
    assert_eq!(
        dest.project().read_value(&old.at("copyValue")).unwrap(),
        Number(0.1)
    );
    dest.undo();
    assert_eq!(pixels(dest.project()), before);
    let ops = paste_stack(dest.project(), &[target], &copied, Some(&inputs));
    let id = dest.project().next_id(Kind::Variant);
    let all = (1..=ops.len() as u64).collect();
    let batch = dest.project().batch(Origin::Screen, ops);
    dest.propose(Item::new(id, Some(FIRST)), batch, &Grant::manual())
        .unwrap();
    assert_eq!(
        pixels(&dest.project().variant(id).unwrap().overlay().unwrap()),
        expected
    );
    dest.accept(id, all, String::new(), &Grant::manual())
        .unwrap();
    assert_eq!(pixels(dest.project()), expected);
    let out = crate::ui::tests::root();
    let file = out.join("灯");
    storage::Writer::new(file.clone())
        .submit(dest.project(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let reopened = storage::open(&file).unwrap();
    assert_eq!(pixels(&reopened), expected);
    let png = out.join("灯.png");
    std::fs::write(&png, render::png(&reopened, 0.).unwrap()).unwrap();
    assert_eq!(image::open(png).unwrap().into_rgba8().into_raw(), expected);
    dest.undo();
    assert_eq!(pixels(dest.project()), before);
}

#[test]
#[ignore = "DXCと描画装置で材質の画素を照合する"]
fn material() {
    round_trip(Kind::Object, false);
}

#[test]
#[ignore = "DXCと描画装置でレイヤーの画素を照合する"]
fn layer() {
    round_trip(Kind::Layer, false);
}

#[test]
#[ignore = "DXCと描画装置で組の画素を照合する"]
fn folder() {
    round_trip(Kind::Layer, true);
}

#[test]
#[ignore = "DXCと描画装置で絵全体の画素を照合する"]
fn whole_picture() {
    round_trip(Kind::Stage, false);
}
