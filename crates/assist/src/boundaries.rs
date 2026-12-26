use super::*;
#[test]
fn hidden_material_does_not_leak_through_assignment() {
    let mut e = editor();
    let object = Id(Kind::Object, 1);
    let mat = Id(Kind::Material, 1);
    let binding = Id(Kind::Binding, 1);
    e.manual(vec![
        Op::Create(Item::new(object, Some(FIRST))),
        Op::Create(
            Item::new(mat, None)
                .with("roughness", Value::Number(0.23456789))
                .with("name", Value::Text("秘密の材質".into())),
        ),
        Op::Create(
            Item::new(binding, Some(FIRST))
                .with("object", Value::Ref(Some(object)))
                .with("material", Value::Ref(Some(mat)))
                .with("metallic", Value::Number(0.654321)),
        ),
    ])
    .unwrap();
    let mut d = draft(&e, &[object, mat, binding]);
    d.included.remove(&mat);
    let r = d.prepare().unwrap();
    assert!(!r.prompt().contains("23456789"));
    assert!(!r.prompt().contains("秘密の材質"));
    assert!(r.prompt().contains("654321"));
    let edits = reply(vec![edit("material", "m2", "roughness", json!(0.6))]);
    let id = r
        .propose(&mut e, &edits, &Map::new())
        .unwrap()
        .variant
        .unwrap();
    let preview = e.project().variant(id).unwrap().overlay().unwrap();
    assert_eq!(
        preview.read_value(&binding.at("roughness")),
        Ok(Value::Number(0.6))
    );
    assert_eq!(
        preview.read_value(&mat.at("roughness")),
        Ok(Value::Number(0.23456789))
    );
}
#[test]
fn narrowed_grant_and_omitted_field() {
    let mut e = editor();
    let mut d = draft(&e, &[]);
    d.excluded_fields.insert(L.at("name"));
    let r = d.prepare().unwrap();
    assert!(!r.prompt().contains("レイヤー1"));
    let changes = reply(vec![
        edit("set", "m2", "name", json!("X")),
        edit("set", "Layer:1", "opacity", json!(90)),
        edit("delete", "m2", "text", json!("x")),
    ]);
    let result = r.propose(&mut e, &changes, &Map::new()).unwrap();
    assert_eq!(result.rejected.len(), 3);
    assert!(result.variant.is_none());
    let d = Draft::new(
        e.project(),
        FIRST,
        &Set::new(),
        Grant {
            origin: Origin::Ai,
            scope: Some(Set::new()),
            fixed: Set::new(),
            direct: true,
        },
        "頼む".into(),
    )
    .unwrap();
    assert!(
        d.prepare()
            .unwrap()
            .propose(
                &mut e,
                &reply(vec![edit("set", "m2", "opacity", json!(50))]),
                &Map::new()
            )
            .unwrap()
            .variant
            .is_none()
    );
}
#[test]
fn service_failures() {
    assert_eq!(runner::classify("Please login"), Failure::SignIn);
    assert_eq!(runner::classify("network error"), Failure::Offline);
    assert_eq!(
        runner::classify("usage_limit_reached"),
        Failure::Quota(None)
    );
    assert_eq!(
        runner::classify("rate_limit_exceeded resets_at:123"),
        Failure::Quota(Some("123".into()))
    );
}
#[test]
fn light_effect_wire_and_manual_key() {
    let mut e = editor();
    let light = Id(Kind::Light, 1);
    let effect = Id(Kind::Effect, 1);
    let node = Id(Kind::Node, 1);
    let mut k = Key::new(1, light.at("intensity"), Time::from(1.), Value::Number(2.));
    k.manual = true;
    e.manual(vec![
        Op::Create(Item::new(light, Some(FIRST))),
        Op::Create(Item::new(effect, Some(FIRST))),
        Op::Create(Item::new(node, Some(FIRST)).with("op", Value::Choice("constant".into()))),
        Op::PutKey(k),
    ])
    .unwrap();
    let r = draft(&e, &[light, effect, node]).prepare().unwrap();
    let mut key = edit("key", "m1", "intensity", json!(3));
    key["seconds"] = json!(1);
    let changes = reply(vec![
        edit("light", "m1", "range", json!(5)),
        edit("effect", "m2", "strength", json!(0.6)),
        key,
        edit(
            "add",
            "m3",
            "Wire",
            json!(r#"{"from":["m3","out"],"to":["m1","position.x"]}"#),
        ),
    ]);
    let a = r.propose(&mut e, &changes, &Map::new()).unwrap();
    assert_eq!(a.usable, [0, 1, 2, 3], "{:?}", a.rejected);
    let rows = compare(e.project(), FIRST, None, a.variant).unwrap();
    let key = rows.iter().find(|d| d.address.1 == "$key.1").unwrap();
    assert_eq!(key.before.as_ref().unwrap()["manual"], true);
    assert_eq!(key.after.as_ref().unwrap()["manual"], false);
}

#[test]
fn hidden_name_and_picture() {
    let mut e = editor();
    let o = Id(Kind::Object, 1);
    e.manual(vec![
        Op::Create(Item::new(o, Some(FIRST)).with("name", Value::Text("PrivateWord".into()))),
        Op::Set(L.at("name"), Value::Text("Copy PrivateWord".into())),
    ])
    .unwrap();
    let mut d = draft(&e, &[o, L]);
    d.excluded_fields.insert(o.at("name"));
    d.pictures.push(Picture {
        png: vec![1],
        depicts: Set::from([o]),
    });
    let r = d.prepare().unwrap();
    assert!(!r.prompt().contains("PrivateWord"));
    assert!(r.images().is_empty());
    assert!(
        !draft(&e, &[L])
            .prepare()
            .unwrap()
            .prompt()
            .contains("PrivateWord")
    );
}
#[test]
fn omitted_wire_destination() {
    let mut e = editor();
    let light = Id(Kind::Light, 1);
    let node = Id(Kind::Node, 1);
    e.manual(vec![
        Op::Create(Item::new(light, Some(FIRST))),
        Op::Create(Item::new(node, Some(FIRST)).with("op", Value::Choice("constant".into()))),
    ])
    .unwrap();
    let mut d = draft(&e, &[light, node]);
    d.excluded_fields.insert(light.at("position.x"));
    let r = d.prepare().unwrap();
    let changes = reply(vec![edit(
        "add",
        "m2",
        "Wire",
        json!(r#"{"from":["m2","out"],"to":["m1","position.x"]}"#),
    )]);
    let result = r.propose(&mut e, &changes, &Map::new()).unwrap();
    assert_eq!(result.rejected, [(0, LOCKED)]);
    assert!(result.variant.is_none());
}
