use super::*;
use theo_core::{FIRST, Grant, Item, Kind, Op, Origin, Value};

#[test]
fn failed_save_after_adoption_or_discard_keeps_both_versions_recoverable() {
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    let p = d.editor.project();
    let id = p.next_id(Kind::Variant);
    let op = Op::Set(p.layers()[0].uid().at("opacity"), Value::Number(80.));
    d.editor
        .propose(
            Item::new(id, Some(FIRST)),
            p.batch(Origin::Screen, vec![op]),
            &Grant::manual(),
        )
        .unwrap();
    d.changed();
    d.write(Mode::Save);
    let path = d.path.clone();
    idle(&mut h);
    let before = doc(&h).editor.project().clone();
    for discard in [false, true] {
        let d = h.state_mut().doc.as_mut().unwrap();
        if discard {
            d.apply_ops(vec![Op::Remove(id)]);
        } else {
            d.adopt(&[(id, [1].into())].into()).unwrap();
            d.changed();
        }
        let lock = fs::File::options()
            .write(true)
            .open(path.join(".write.lock"))
            .unwrap();
        lock.lock().unwrap();
        d.write(Mode::Save);
        wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
        let d = h.state_mut().doc.as_mut().unwrap();
        assert!(d.failed && d.dirty);
        assert_eq!(d.editor.project().variant(id).is_err(), discard);
        assert_eq!(
            d.editor.project().layers()[0].opacity,
            if discard {
                before.layers()[0].opacity
            } else {
                80
            }
        );
        lock.unlock().unwrap();
        let saved = storage::resume(&path).unwrap().project;
        assert!(saved.same_art(&before));
        assert_eq!(
            saved.variant(id).unwrap().overlay().unwrap().layers()[0].opacity,
            80
        );
        d.history(true);
        assert!(d.editor.project().same_art(&before));
        d.write(Mode::Save);
        idle(&mut h);
        assert!(!doc(&h).failed);
    }
    drop(h);
    let opened = storage::Writer::open(path).unwrap().1.project;
    assert!(opened.same_art(&before));
    assert_eq!(
        opened.variant(id).unwrap().overlay().unwrap().layers()[0].opacity,
        80
    );
}

#[test]
fn adopted_vertical_style_survives_redo_and_reopen_across_emoji_and_break() {
    use theo_core::{
        Content, Layer,
        typography::{Settings, Span, Style},
    };
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    let path = d.path.clone();
    let mut layer = Layer::screen(2, FIRST, "文字".into(), Content::Text);
    layer
        .values
        .insert("text".into(), Value::Text("空👩‍👧雨\n雲海".into()));
    let uid = layer.uid();
    let mut s = Settings::read(&layer.values).unwrap();
    s.spans.push(Span {
        range: 1..5,
        style: Style {
            color: Some([210, 20, 30, 255]),
            ..Default::default()
        },
    });
    s.spans.push(Span {
        range: 2..5,
        style: Style {
            ruby: Some("あまぐも".into()),
            ..Default::default()
        },
    });
    d.apply_ops(vec![Op::Layer(Box::new(layer), 1)]);
    let p = d.editor.project();
    let id = p.next_id(Kind::Variant);
    let batch = p.batch(
        Origin::Screen,
        vec![
            s.op(uid).unwrap(),
            Op::Set(uid.at("vertical"), Value::Bool(true)),
        ],
    );
    d.editor
        .propose(Item::new(id, Some(FIRST)), batch, &Grant::manual())
        .unwrap();
    let check = |p: &Project| {
        let v = &p.layers()[1].values;
        assert_eq!(v["vertical"], Value::Bool(true));
        assert_eq!(
            Settings::read(v).unwrap().value().unwrap(),
            s.value().unwrap()
        );
        assert_eq!(v["text"], Value::Text(s.text().into()));
    };
    check(&d.editor.project().variant(id).unwrap().overlay().unwrap());
    d.adopt(&[(id, [1, 2].into())].into()).unwrap();
    d.changed();
    check(d.editor.project());
    d.history(true);
    assert!(
        Settings::read(&d.editor.project().layers()[1].values)
            .unwrap()
            .spans
            .is_empty()
    );
    d.history(false);
    check(d.editor.project());
    d.write(Mode::Save);
    idle(&mut h);
    drop(h);
    check(&storage::Writer::open(path).unwrap().1.project);
}

fn select_saved() -> H {
    let mut h = ready();
    h.set_size(vec2(860., 600.));
    h.run_steps(3);
    click(&mut h, "試験");
    click(&mut h, "前の形");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().past.labels() == Some(vec![])
    });
    assert!(!doc(&h).past.paired());
    let d = h.state_mut().doc.as_mut().unwrap();
    d.write(Mode::Save);
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().past.labels() == Some(vec!["保存した時", "開いた時"])
    });
    let d = h.state_mut().doc.as_mut().unwrap();
    d.edit(Edit::Opacity(100));
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    // 最新の札を押さずに今の絵と比べられる。
    wait(&mut h, |s| s.doc.as_ref().unwrap().past.paired());
    h
}

#[test]
fn compare_restore_and_undo() {
    let mut h = select_saved();
    h.get_by_label("比較を閉じる");
    h.get_by_label("現在の作品");
    h.get_by_label("選んだ版");
    // 自動保存の途中で押しても、保存が終われば戻る。
    let (saved, receipt) = std::sync::mpsc::channel();
    let d = h.state_mut().doc.as_mut().unwrap();
    d.wait_for_reference_save(receipt);
    click(&mut h, "作品をこの版に戻す");
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, 100);
    saved.send(Ok(())).unwrap();
    wait(&mut h, |s| {
        let d = s.doc.as_ref().unwrap();
        !d.waiting()
            && d.past
                .labels()
                .is_some_and(|v| v.contains(&"戻す前") && v.contains(&"戻した後"))
    });
    assert_eq!(doc(&h).screen_id(), "past");
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, 255);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, 100);
    click(&mut h, "案を比べる");
    assert!(h.query_by_label("作品をこの版に戻す").is_none());
    assert!(h.query_by_label("今日 12時00分 保存した時").is_none());
}

/// 押し間違えてすぐCtrl+Zを押した人の、描いた物には触らない。
#[test]
fn undo_while_restoring_only_stops_the_restore() {
    let mut h = select_saved();
    let (saved, receipt) = std::sync::mpsc::channel();
    let d = h.state_mut().doc.as_mut().unwrap();
    d.wait_for_reference_save(receipt);
    click(&mut h, "作品をこの版に戻す");
    assert!(doc(&h).past.waiting());
    ctrl(&mut h, Key::Z);
    assert!(!doc(&h).past.waiting());
    saved.send(Ok(())).unwrap();
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    h.run_steps(5);
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, 100);
    // 次のCtrl+Zは、いつも通り一つ前の操作を取り消す。
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, 255);
}

#[test]
fn failed_keep_preserves_picture() {
    let mut h = select_saved();
    let d = h.state_mut().doc.as_mut().unwrap();
    d.writer = storage::Writer::new(root().join("未作成"));
    click(&mut h, "作品をこの版に戻す");
    wait(&mut h, |s| !s.doc.as_ref().unwrap().waiting());
    assert!(!doc(&h).error.is_empty());
    assert_eq!(doc(&h).editor.project().layers()[0].opacity, 100);
}

#[test]
fn retained_variant_compares_and_can_be_adopted() {
    let old = Project::new("灯台".into(), 64, 64).unwrap();
    let mut e = Editor::new(old.clone());
    let id = old.next_id(Kind::Variant);
    let op = Op::Set(old.layers()[0].uid().at("opacity"), Value::Number(80.));
    e.propose(
        Item::new(id, Some(FIRST)),
        old.batch(Origin::Screen, vec![op]),
        &Grant::manual(),
    )
    .unwrap();
    e.edit(Edit::Visible(false)).unwrap();
    e.restore_past(old).unwrap();
    assert!(
        !theo_assist::compare(e.project(), FIRST, None, Some(id))
            .unwrap()
            .is_empty()
    );
    let before = e.project().clone();
    e.accept_together(&[(id, [1].into())].into()).unwrap();
    assert_eq!(e.project().layers()[0].opacity, 80);
    e.undo();
    assert!(e.project().same_art(&before));
}

#[test]
fn adopting_after_a_manual_edit_can_restore_that_edit_after_reopening() {
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    let path = d.path.clone();
    let p = d.editor.project();
    let id = p.next_id(Kind::Variant);
    let op = Op::Set(p.layers()[0].uid().at("opacity"), Value::Number(80.));
    d.editor
        .propose(
            Item::new(id, Some(FIRST)),
            p.batch(Origin::Screen, vec![op]),
            &Grant::manual(),
        )
        .unwrap();
    d.edit(Edit::Visible(false));
    let before = d.editor.project().clone();
    let choices = [(id, [1].into())].into();
    let writer = std::mem::replace(&mut d.writer, storage::Writer::new(root().join("未作成")));
    assert!(d.adopt(&choices).is_err());
    assert!(d.editor.project().same_art(&before));
    d.writer = writer;
    d.adopt(&choices).unwrap();
    d.changed();
    d.write(Mode::Save);
    wait(&mut h, |s| {
        !s.doc.as_ref().unwrap().waiting() && !s.doc.as_ref().unwrap().keeping()
    });
    drop(h);
    let (writer, opened) = storage::Writer::open(path).unwrap();
    assert_eq!(opened.project.layers()[0].opacity, 80);
    let past = writer.past();
    let entry = past
        .list()
        .unwrap()
        .into_iter()
        .find(|e| e.reason == Some(storage::past::Reason::Branch))
        .unwrap();
    let previous = past.read(&entry.id, &opened.project).unwrap();
    let mut editor = Editor::new(opened.project);
    editor.restore_past(previous).unwrap();
    assert_eq!(editor.project().layers(), before.layers());
}
