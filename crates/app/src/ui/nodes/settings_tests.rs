use super::*;
use egui_kittest::{Harness, kittest::Queryable};

fn document() -> Doc {
    let mut d = Doc::new(
        crate::ui::tests::root(),
        Project::new("配置".into(), 160, 90).unwrap(),
        false,
    );
    d.state.screen = Some("nodes");
    d
}

fn panels(ui: &mut Ui, d: &mut Doc) {
    let settings = REG
        .panes
        .iter()
        .find(|p| p.tab == doc::Tab::Settings)
        .unwrap();
    Panel::right("settings-test")
        .default_size(220.)
        .show(ui, |ui| (settings.draw)(d, ui));
    arrangement(d, ui);
}

#[test]
fn letter_choices_touch_and_setting_names_start_at_the_same_edge() {
    for size in [vec2(1280., 800.), vec2(860., 600.)] {
        let mut d = document();
        create(&mut d, "文字");
        let h = Harness::builder()
            .with_size(size)
            .with_context_setup(style)
            .build_ui_state(panels, d);
        let bounds = Rect::from_min_size(Pos2::ZERO, size);
        for (first, second) in [("線", "円"), ("横書き", "縦書き"), ("一字ずつ", "語ごと")]
        {
            let a = h.get_by_label(first).rect();
            let b = h.get_by_label(second).rect();
            assert!(bounds.contains_rect(a) && bounds.contains_rect(b));
            for (name, frame) in [(first, a), (second, b)] {
                let text = h
                    .output()
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        Shape::Text(t) if t.galley.text() == name => {
                            Some(t.galley.rect.translate(t.pos.to_vec2()))
                        }
                        _ => None,
                    })
                    .expect(name);
                let before = text.left() - frame.left();
                let after = frame.right() - text.right();
                assert!((before - after).abs() <= 1., "{name} {before} {after}");
            }
            assert!((a.right() - b.left()).abs() < 0.5, "{first} {a:?} {b:?}");
            assert!((a.center().y - b.center().y).abs() < 0.5);
        }
        let align_left = h.get_by_label("左揃え").rect();
        let align_right = h.get_by_label("右揃え").rect();
        assert!(h.query_all_by_label("中央").any(|n| {
            let middle = n.rect();
            (middle.left() - align_left.right()).abs() < 0.5
                && (middle.right() - align_right.left()).abs() < 0.5
                && (middle.center().y - align_left.center().y).abs() < 0.5
        }));
        let left = h.get_by_label("始まる順").rect().left();
        for name in ["間隔", "隣との角度", "回転角"] {
            let x = h
                .query_all_by_label(name)
                .map(|n| n.rect().left())
                .reduce(f32::min)
                .unwrap();
            assert!((x - left).abs() < 0.5, "{name} {x} {left}");
        }
    }
}

fn check_selection(d: Doc, present: &str, absent: &[&str]) {
    let h = Harness::builder()
        .with_size(vec2(860., 600.))
        .with_context_setup(style)
        .build_ui_state(panels, d);
    assert!(h.query_all_by_label(present).next().is_some(), "{present}");
    for &name in absent {
        assert!(
            h.query_all_by_label(name).next().is_none(),
            "{present} に {name}"
        );
    }
}

#[test]
fn arranged_text_has_one_base_size_and_no_row_controls() {
    let mut d = document();
    create(&mut d, "文字");
    check_selection(
        d,
        "横書き",
        &[
            "文字サイズ",
            "全文の大きさ",
            "列全体を上下に動かす",
            "格子",
            "粒の形",
        ],
    );
}

#[test]
fn repeated_shapes_keep_row_motion_without_letter_or_solid_controls() {
    let mut d = document();
    create(&mut d, "図形");
    check_selection(
        d,
        "列全体を上下に動かす",
        &["横書き", "一字ずつ", "元の形", "粒の形"],
    );
}

#[test]
fn solid_does_not_keep_the_previous_text_settings() {
    let mut d = document();
    create(&mut d, "文字");
    create(&mut d, "街灯");
    check_selection(
        d,
        "並べ方",
        &[
            "元の形",
            "面を押し出す",
            "一つだけ直す",
            "横書き",
            "一字ずつ",
            "文字を打ち替える",
            "粒の形",
        ],
    );
}

fn ordinary_layer(content: Content) {
    let mut d = document();
    create(&mut d, "文字");
    let p = d.editor.project();
    let id = p.next_id(Kind::Layer);
    let l = Layer::screen(id.1, p.selected_stage(), "対象".into(), content);
    d.apply_ops(vec![Op::Layer(Box::new(l), p.layers().len())]);
    d.select([id]);
    assert!(d.editor.project().layer(id).is_ok());
    check_selection(
        d,
        "文字を追加",
        &[
            "列全体を上下に動かす",
            "横書き",
            "一字ずつ",
            "格子",
            "粒の形",
        ],
    );
}

#[test]
fn painting_has_no_array_or_type_settings() {
    ordinary_layer(Content::Raster);
}

#[test]
fn folder_has_no_array_or_type_settings() {
    ordinary_layer(Content::Folder);
}

#[test]
fn particles_keep_their_own_settings_while_arranging() {
    let mut d = document();
    d.add_spark(0);
    d.state.screen = Some("nodes");
    check_selection(
        d,
        "消え方",
        &["列全体を上下に動かす", "横書き", "一字ずつ", "格子"],
    );
}

#[test]
fn only_boxes_offer_rounding_and_a_light_has_no_shape_tab() {
    let mut d = document();
    let p = d.editor.project();
    let stage = p.selected_stage();
    let box_id = p.next_id(Kind::Object);
    let lamp = p.next_id(Kind::Light);
    d.apply_ops(vec![
        Op::Create(Item::new(box_id, Some(stage)).with("shape", Value::Choice("box".into()))),
        Op::Create(Item::new(lamp, Some(stage)).with("type", Value::Choice("point".into()))),
    ]);
    d.select([box_id]);
    d.state.screen = Some("scene");
    let mut h = Harness::builder()
        .with_size(vec2(300., 500.))
        .with_context_setup(style)
        .build_ui_state(|ui, d| scene::settings(d, ui), d);
    h.get_by_label("形").click();
    h.run_steps(3);
    h.get_by_label("面を押し出す");
    assert!(h.query_all_by_label("角の丸み").next().is_some());
    h.state_mut().select([lamp]);
    h.run_steps(3);
    for name in ["形", "角の丸み", "面を押し出す"] {
        assert!(h.query_all_by_label(name).next().is_none(), "{name}");
    }
}

#[test]
fn a_saved_copy_value_can_be_found_by_name_in_calculations() {
    let mut d = document();
    create(&mut d, "図形");
    let id = d.selection()[0];
    let p = d.editor.project();
    let rule = p.layer(id).unwrap().values["pattern"].id().unwrap();
    let fix = p.next_id(Kind::Node);
    d.apply_ops(vec![Op::Create(
        Item::new(fix, Some(p.selected_stage()))
            .with("op", Value::Choice("adjust".into()))
            .with("element", Value::Element(rule, "0".into()))
            .with("copyName", Value::Text("灯りの強さ".into()))
            .with("copyValue", Value::Number(12.)),
    )]);
    let mut h = Harness::builder()
        .with_size(vec2(400., 320.))
        .with_context_setup(style)
        .build_ui_state(|ui, d| copy_values(d, ui), d);
    h.get_by_label("複製ごとの値").click();
    h.run_steps(4);
    h.get_by_role_and_label(accesskit::Role::SpinButton, "灯りの強さ");
    assert!(h.query_all_by_label("濃さ").next().is_none());
}
