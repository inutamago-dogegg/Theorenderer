use super::*;
const CHANGE: &str =
    r#"{"edits":[{"op":"set","target":"m1","field":"opacity","value":153,"seconds":null}]}"#;
#[test]
fn hand_edit_and_archive() {
    let p = Project::new("夕日".into(), 32, 32).unwrap();
    let id = p.layers()[0].uid();
    let mut a = Ask {
        folder: archive_dir(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp"),
            &p,
        ),
        ..Default::default()
    };
    let mut d = Doc::new(a.folder.join("夕日"), p.clone(), false);
    let request = ai::Draft::new(
        &p,
        p.selected_stage(),
        &BTreeSet::from([id]),
        Grant {
            origin: Origin::Ai,
            scope: None,
            fixed: BTreeSet::new(),
            direct: false,
        },
        "薄く".into(),
    )
    .unwrap()
    .prepare()
    .unwrap();
    a.words = "薄く".into();
    assert!(a.begin(request, p.selected_stage()));
    a.answer = "途中".into();
    let mut layout = serde_json::json!({});
    a.save_drafts(&mut layout);
    let mut draft = Ask {
        folder: a.folder.clone(),
        ..Default::default()
    };
    draft.load_drafts(&layout);
    draft.resume_paste(&p);
    assert_eq!(draft.answer, "途中");
    assert!(!draft.pending.as_ref().unwrap().automatic);
    assert!(a.save_paste());
    a.pending.as_mut().unwrap().automatic = true;
    a.answer = CHANGE.into();
    assert!(a.save_paste());
    assert!(!a.pending.as_ref().unwrap().automatic);
    assert_eq!(ai::reopen(&a.history[0]).unwrap().text, "途中");
    d.apply_ops(vec![Op::Set(id.at("opacity"), Value::Number(90.))]);
    a.review(&mut d);
    assert_eq!(a.report.conflicts.len(), 1);
    assert!(a.report.variant.is_none());
    a.choices.insert(0, ai::Choice::Theirs);
    a.review(&mut d);
    let v = d
        .editor
        .project()
        .variant(a.report.variant.unwrap())
        .unwrap();
    assert_eq!(v.overlay().unwrap().layers()[0].opacity, 153);
    assert_eq!(d.editor.project().layers()[0].opacity, 90);
    let mut reopened = Ask::default();
    reopened.choices.insert(0, ai::Choice::Theirs);
    reopened.restore(&a.history[1]);
    assert!(reopened.choices.is_empty());
    assert_eq!(reopened.answer, CHANGE);
    let saved = &reopened.saved.unwrap().0;
    assert!(saved.request(&p).is_some());
    assert!(saved.request(d.editor.project()).is_none());
}
