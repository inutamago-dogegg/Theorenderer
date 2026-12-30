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

#[test]
fn cancelled_contour_never_replaces_the_hand_selection_even_after_reopening() {
    let root = crate::ui::tests::root();
    let p = Project::new("輪".into(), 16, 16).unwrap();
    let mut d = Doc::new(root.join("輪"), p.clone(), false);
    let hand = theo_core::region::Region::make(p.size(), |x, _| if x > 8 { 255 } else { 0 });
    d.return_area(hand.clone());
    let mut ask = Ask {
        folder: archive_dir(&root, &p),
        ..Default::default()
    };
    ask.enclose();
    ask.contour.key = Some(contours::FrameKey::new(&p));
    let request = ai::Request::contours(&p, "左", vec![1]).unwrap();
    assert!(ask.begin(request, p.selected_stage()));
    let path = ask.pending.as_ref().unwrap().archive.clone();
    let answer = ai::Answer { thread: None, text: r#"{"edits":[{"op":"set","target":"1","field":"contour","seconds":null,"value":[[0,0],[8,0],[8,8]]}]}"#.into() };
    fs::write(&path, serde_json::to_vec(&answer).unwrap()).unwrap();
    let (tx, events) = mpsc::channel();
    ask.job = Some(Job {
        progress: None,
        sent: "左".into(),
        events,
        cancel: Arc::new(AtomicBool::new(true)),
        arrived: 0,
    });
    assert!(tx.send(Event::Done(Ok(answer))).is_ok());
    ask.poll(&mut d, &Context::default());
    assert!(!ask.contours_ready());
    assert_eq!(d.editor.selection, Some(hand));
    assert!(!d.editor.can_undo());
    let mut reopened = Ask::default();
    reopened.restore(&path);
    assert!(!reopened.contours_ready());
}

#[test]
fn an_ended_conversation_is_not_offered_but_its_reply_stays_readable() {
    let root = crate::ui::tests::root();
    let path = root.join("1.reply");
    let answer = ai::Answer {
        thread: Some("前の会話".into()),
        text: "返事".into(),
    };
    fs::write(&path, serde_json::to_vec(&answer).unwrap()).unwrap();
    let mut ask = Ask::default();
    ask.restore(&path);
    ask.mode = 2;
    ask.forget_ended();
    assert_eq!(
        ask.conversation(),
        Some(ai::Conversation::Resume("前の会話".into()))
    );
    // 一日たって Codex から消えた後に、同じ返事を開き直す。
    ask.gone = Some("前の会話".into());
    ask.restore(&path);
    ask.mode = 2;
    ask.forget_ended();
    assert!(ask.thread.is_none());
    assert_eq!(ask.conversation(), Some(ai::Conversation::New));
    assert_eq!(ask.answer, "返事");
}
