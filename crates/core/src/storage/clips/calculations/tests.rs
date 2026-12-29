use super::*;
use crate::{FIRST, storage};
use std::fs;

const LAYER: Id = Id(K::Layer, 1);
const SOURCE: Id = Id(K::Node, 1);
const SCALE: Id = Id(K::Node, 2);

fn blank() -> Editor {
    Editor::new(Project::new("丸".into(), 16, 16).unwrap())
}

fn source() -> Editor {
    let mut e = blank();
    let wire = |n, from, to| {
        Op::Create(
            Item::new(Id(K::Wire, n), Some(FIRST))
                .with("from", V::Address(from))
                .with("to", V::Address(to)),
        )
    };
    e.manual(vec![
        Op::Create(
            Item::new(SOURCE, Some(FIRST))
                .with("op", V::Choice("base".into()))
                .with("target", V::Address(LAYER.at("opacity"))),
        ),
        Op::Create(
            Item::new(SCALE, Some(FIRST))
                .with("op", V::Choice("multiply".into()))
                .with("other", V::Number(0.4)),
        ),
        wire(1, SOURCE.at("out"), SCALE.at("input")),
        wire(2, SCALE.at("out"), LAYER.at("opacity")),
    ])
    .unwrap();
    e
}

fn capture(e: &Editor) -> Group {
    Group::capture(
        e.project(),
        SCALE,
        0.0.into(),
        vec![Control {
            input: SCALE.at("other"),
            name: "濃さ".into(),
            min: 0.,
            max: 1.,
        }],
    )
    .unwrap()
}

fn opacity(p: &Project, layer: Id) -> u8 {
    let mut cache = Cache::default();
    let frame = evaluate(p, FIRST, 0.0.into(), &mut cache).unwrap();
    p.layer_opacity(frame, p.layer(layer).unwrap()).unwrap()
}

fn library() -> Library {
    let path = Library::open()
        .unwrap()
        .0
        .join(format!("{:?}", std::thread::current().id()));
    Library(path)
}

#[test]
fn deleting_original_and_replacing_shelf_entry_leave_the_placed_picture_intact() {
    let shelf = library();
    let e = source();
    let expected = opacity(e.project(), LAYER);
    assert_eq!(expected, 102);
    let key = shelf.save(&capture(&e)).unwrap();
    let original = shelf.0.join("original");
    storage::save(&original, e.project(), storage::Mode::Create, |_| Ok(())).unwrap();
    drop(e);
    fs::remove_dir_all(original).unwrap();
    let group = shelf.read(&key).unwrap();
    let mut other = blank();
    group.place(&mut other, &[LAYER], &[]).unwrap();
    assert_eq!(opacity(other.project(), LAYER), expected);
    let mut changed = source();
    changed
        .manual(vec![Op::Set(SCALE.at("other"), V::Number(0.))])
        .unwrap();
    shelf.replace(&key, &capture(&changed)).unwrap();
    assert_ne!(shelf.read(&key).unwrap().thumbnail(), group.thumbnail());
    let copy = shelf.0.join("copy");
    storage::save(&copy, other.project(), storage::Mode::Create, |_| Ok(())).unwrap();
    assert_eq!(opacity(&storage::open(&copy).unwrap(), LAYER), expected);
    other.undo();
    assert_eq!(opacity(other.project(), LAYER), 255);
    assert_eq!(other.project().items(K::Node).count(), 0);
    fs::remove_dir_all(shelf.0).unwrap();
}

#[test]
fn both_ends_follow_the_selected_layer_and_invalid_choices_leave_it_alone() {
    let group = capture(&source());
    let mut e = blank();
    let second = Id(K::Layer, 2);
    e.manual(vec![
        Op::Layer(Box::new(crate::Layer::new(2, "点".into())), 1),
        Op::Set(second.at("opacity"), V::Number(200.)),
    ])
    .unwrap();
    assert!(group.place(&mut e, &[FIRST], &[]).is_err());
    assert!(group.place(&mut e, &[second], &[1.1]).is_err());
    assert_eq!(opacity(e.project(), second), 200);
    group.place(&mut e, &[second], &[0.5]).unwrap();
    assert!(group.place(&mut e, &[second], &[]).is_err());
    assert_eq!(opacity(e.project(), second), 100);
    assert_eq!(opacity(e.project(), LAYER), 255);
}

#[test]
fn simultaneous_saves_with_the_same_name_keep_both_calculations() {
    let shelf = library();
    let a = capture(&source());
    let b = capture(&source());
    let (left, right) = std::thread::scope(|scope| {
        let job = scope.spawn(|| shelf.save(&a).unwrap());
        let right = shelf.save(&b).unwrap();
        (job.join().unwrap(), right)
    });
    assert_ne!(left, right);
    assert_eq!(
        shelf
            .keys()
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        shelf.read(&left).unwrap().name,
        shelf.read(&right).unwrap().name
    );
    fs::remove_dir_all(shelf.0).unwrap();
}

#[test]
fn damaged_oversized_and_newer_entries_do_not_hide_a_good_copy() {
    let shelf = library();
    let group = capture(&source());
    let key = shelf.save(&group).unwrap();
    let damaged = shelf.save(&group).unwrap();
    let path = shelf.0.join(format!("{damaged}.json"));
    assert!(Library(path.clone()).save(&group).is_err());
    fs::write(&path, b"{").unwrap();
    assert!(shelf.read(&damaged).is_err());
    fs::File::create(&path)
        .unwrap()
        .set_len(1024 * 1024 + 1)
        .unwrap();
    assert!(shelf.read(&damaged).is_err());
    let mut newer = group.clone();
    newer.version += 1;
    fs::write(&path, serde_json::to_vec(&newer).unwrap()).unwrap();
    assert!(shelf.read(&damaged).is_err());
    assert_eq!(shelf.read(&key).unwrap().name, group.name);
    fs::remove_dir_all(shelf.0).unwrap();
}
