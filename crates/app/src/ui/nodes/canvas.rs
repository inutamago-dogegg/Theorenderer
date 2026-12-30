use super::*;
use theo_core::Frame;
const W: f32 = 184.;
const BLUE: Color32 = Color32::from_rgb(32, 104, 154);
const RED: Color32 = Color32::from_rgb(117, 78, 146);
fn tint(color: bool) -> Color32 {
    if color { RED } else { BLUE }
}
fn label(p: &Painter, at: Pos2, text: impl ToString, z: f32) {
    p.text(
        at,
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(13. * z),
        crate::ui::DARK,
    );
}
fn value(v: &V) -> String {
    match v {
        V::Number(x) => crate::ui::plain_zero(format!("{x:.3}")),
        V::Color(c) => format!(
            "#{:02X}{:02X}{:02X}",
            (c[0] * 255.) as u8,
            (c[1] * 255.) as u8,
            (c[2] * 255.) as u8
        ),
        V::Int(i) => i.to_string(),
        _ => String::new(),
    }
}
pub(super) fn percent(a: &Addr, x: f64) -> Option<f64> {
    let share = matches!(a.0.0, K::Layer | K::EffectUse)
        && matches!(a.1.as_str(), "opacity" | "strength")
        || a.0.0 == K::Material && lookup(a).is_ok_and(|f| f.unit == "比率");
    share.then(|| x * 100. / wire_scale(a))
}
fn target_value(a: &Addr, v: &V) -> String {
    match v {
        V::Number(x) => percent(a, *x).map_or_else(|| value(v), |x| format!("{x:.0}%")),
        _ => value(v),
    }
}
fn curve(a: Pos2, b: Pos2, c: Color32) -> epaint::CubicBezierShape {
    let d = vec2((b.x - a.x).abs().max(50.) * 0.45, 0.);
    epaint::CubicBezierShape::from_points_stroke(
        [a, a + d, b - d, b],
        false,
        Color32::TRANSPARENT,
        Stroke::new(2., c),
    )
}
fn line(p: &Painter, a: Pos2, b: Pos2, c: Color32) {
    p.add(curve(a, b, c));
}
fn sample(p: &Painter, r: Rect, s: &Spec) {
    let mut points = vec![];
    for i in 0..24 {
        let x = i as f32 / 23.;
        let y = match s.0 {
            "wave" => (x * 7.).sin() * 0.43 + 0.5,
            "cycle" => 0.5 - 0.45 * (x * std::f32::consts::TAU).cos(),
            "noise" => (x * 75.).sin() * 0.4 + 0.5,
            "curve" => x * x * (3. - 2. * x),
            "if" => {
                if x > 0.5 {
                    0.85
                } else {
                    0.15
                }
            }
            "subtract" | "divide" => 1. - x,
            "constant" | "color" => 0.5,
            "multiply" => x * x,
            _ => x,
        };
        let a = r.left_bottom() + vec2(x * r.width(), -y * r.height());
        if colored(s) {
            let t = if s.0 == "color" { 0. } else { x };
            let c = if s.0 == "gray" {
                Color32::from_gray((255. * t) as u8)
            } else {
                Color32::from_rgb(
                    (255. - 124. * t) as u8,
                    (118. + 87. * t) as u8,
                    (87. + 138. * t) as u8,
                )
            };
            p.line_segment(
                [pos2(a.x, r.top()), pos2(a.x, r.bottom())],
                Stroke::new(r.width() / 22., c),
            );
        } else {
            points.push(a)
        }
    }
    if !points.is_empty() {
        p.add(Shape::line(points, Stroke::new(1.6, BLUE)));
    }
}
fn insert_spec(s: &mut State, ch: &mut Changes<'_>, f: &Frame, origin: Pos2, q: Search, sp: &Spec) {
    let mut at = (q.at - origin) / s.zoom;
    let mut base = if sp.0 == "constant" { 1. } else { 0. };
    if let Some(start) = &q.start
        && !start.out
    {
        at.x -= W;
        at.y -= 42.;
        if let Some(V::Number(v)) = f.values.get(&start.addr).map(|r| &r.value) {
            base = *v / wire_scale(&start.addr)
        }
    }
    // すでに置いた計算と右端の出力先に重ねず、空いている左側に新しい式を置く。
    let size = vec2(W, 57. + sp.3.len() as f32 * 30.);
    let mut occupied: Vec<_> = ch
        .p
        .items(K::Node)
        .filter(|i| i.stage == Some(ch.stage) && purpose::of_node(i) == s.purpose)
        .filter(
            |i| !matches!(i.values.get("op"), Some(V::Choice(k)) if k == "array" || k == "adjust"),
        )
        .map(|i| Rect::from_min_size(pos(i), vec2(W, 57. + spec(i).3.len() as f32 * 30.)))
        .chain((0..s.ends).map(|j| Rect::from_min_size(end(j), vec2(W, 76.))))
        .collect();
    occupied.sort_by(|a, b| b.min.x.total_cmp(&a.min.x));
    for r in occupied {
        if r.expand(12.)
            .intersects(Rect::from_min_size(at.to_pos2(), size))
        {
            at.x = r.min.x - W - 36.;
        }
    }
    let id = ch.add(sp.0, at.to_pos2(), base);
    if matches!(sp.0, "color" | "gradient")
        && let Some(start) = &q.start
        && !start.out
        && let Some(V::Color(c)) = f.values.get(&start.addr).map(|v| &v.value)
    {
        ch.ops.push(Op::Set(id.at("color"), V::Color(*c)));
        if sp.0 == "gradient" {
            ch.ops.push(Op::Set(id.at("ratio"), V::Number(0.)));
        }
    }
    if let Some(a) = &q.start
        && !a.out
        && matches!(sp.0, "wave" | "noise")
        && let Ok(field) = lookup(&a.addr)
    {
        if field.unit == "度" {
            ch.ops.push(Op::Set(id.at("input"), V::Number(15.)))
        }
        if let Some((lo, hi)) = field.range {
            let (lo, hi) = (lo / wire_scale(&a.addr), hi / wire_scale(&a.addr));
            let amp = ((hi - lo) * 0.1).min(1.);
            ch.ops.push(Op::Set(id.at("input"), V::Number(amp)));
            ch.ops.push(Op::Set(
                id.at("offset"),
                V::Number(base.clamp(lo + amp, hi - amp)),
            ));
        }
    }
    if sp.0 == "coordinate" {
        if let Some(a) = &s.target
            && matches!(a.0.0, K::Object | K::Light | K::Camera)
        {
            let axis = if a.1 == "position.y" {
                "position.x"
            } else {
                "position.y"
            };
            ch.link(a.0.at(axis), id.at("input"));
        } else {
            ch.ops.push(Op::Set(id.at("input"), V::Number(base)));
        }
    }
    if let Some(a) = &q.start {
        if a.out {
            ch.link(a.addr.clone(), id.at(input(sp, a.color).unwrap()))
        } else {
            ch.link(id.at("out"), a.addr.clone())
        }
    }
    if sp.0 == "hlsl" {
        s.editing = Some(id);
    }
    s.selected = Set::from([id]);
}
pub(super) fn available(sp: &Spec, p: &Project, s: &State) -> bool {
    sp.0 != "base"
        && (sp.0 != "coordinate"
            || p.items(K::Object)
                .any(|i| i.stage == Some(p.selected_stage()))
            || s.target
                .as_ref()
                .is_some_and(|a| matches!(a.0.0, K::Object | K::Camera | K::Light)))
}
fn end(j: usize) -> Pos2 {
    pos2(295., j as f32 * 96.)
}
fn arrange(s: &State, ch: &mut Changes<'_>) {
    for (j, id) in s.selected.iter().enumerate() {
        move_to(ch, *id, pos2(j as f32 * (W + 36.), 0.))
    }
}
fn frame_nodes(s: &State, ch: &mut Changes<'_>) {
    let group = format!("まとめ {}", s.selected.first().unwrap().1);
    for id in &s.selected {
        ch.ops.push(Op::Set(id.at("note"), V::Text(group.clone())))
    }
}
fn port_name(sp: &Spec, k: &str, a: &Addr, source: Option<&Addr>) -> &'static str {
    match (sp.0, k) {
        ("coordinate", "input") => source
            .and_then(|from| lookup(from).ok())
            .map_or("座標", |field| field.label),
        ("spring", "input") => "目標",
        ("flow", "input") => "速さ",
        ("spring" | "flow", "offset") => "初めの位置",
        ("wave", "input") => "振れ幅",
        ("noise", "input") => "量",
        ("cycle", "input") => "開き幅",
        ("if", "ratio") => "条件",
        ("if", "input") => "0より大きいとき",
        ("if", "other") => "それ以外",
        ("mix", "input") => "0のとき",
        ("mix", "other") => "1のとき",
        ("add", "other") => "足す数",
        ("subtract", "other") => "引く数",
        ("multiply", "other") => "掛ける数",
        ("divide", "other") => "割る数",
        (_, "input") => "値",
        _ => lookup(a).unwrap().label,
    }
}
fn port_editor(
    ui: &mut Ui,
    k: &str,
    name: &str,
    val: &mut V,
    slot: Option<Rect>,
) -> Option<Response> {
    let number = |ui: &mut Ui, drag: DragValue<'_>| {
        let widget = crate::ui::widgets::number(name, drag);
        if let Some(rect) = slot {
            ui.place(rect, widget)
        } else {
            ui.add(widget)
        }
    };
    let response = match val {
        V::Number(n) => {
            let mut drag = DragValue::new(n).speed(if ui.input(|i| i.modifiers.shift) {
                0.01
            } else {
                0.1
            });
            if k == "period" {
                drag = drag.range(0.001..=1e6).suffix(" 秒");
            }
            number(ui, drag)
        }
        V::Int(n) => number(ui, DragValue::new(n)),
        V::Color(c) => {
            let mut rgba = c.map(|v| v as f32);
            let response = if let Some(rect) = slot {
                ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                    crate::ui::widgets::swatch(ui, name, &mut rgba)
                })
                .inner
            } else {
                crate::ui::widgets::swatch(ui, name, &mut rgba)
            };
            *c = rgba.map(f64::from);
            response
        }
        _ => return None,
    };

    Some(response)
}
fn port_choices(s: &State, p: &Project, id: KeyId, out: &mut commands::Choices) {
    let Ok(item) = p.item(id) else {
        return;
    };
    let sp = spec(item);
    let Some(frame) = s.cache.last() else {
        return;
    };
    for &k in sp.3 {
        let a = id.at(k);
        let Some(current) = frame.values.get(&a) else {
            continue;
        };
        let wire = edges(p).find(|(_, _, to)| **to == a);
        let name = port_name(sp, k, &a, wire.map(|(_, from, _)| from));
        if let Some((w, _, _)) = wire {
            if Some(w) != s.selected_wire {
                out.selected(
                    &format!("{name}の線を外す"),
                    "計算 入力",
                    move |d| d.apply_ops(vec![Op::Remove(w)]),
                );
            }
            continue;
        }
        if k == "clock" || !matches!(current.value, V::Number(_) | V::Int(_) | V::Color(_)) {
            continue;
        }
        out.edit(
            &format!("計算の入力　{name}"),
            k,
            move |d, ui, focus| {
                if !d.state.nodes.selected.contains(&id)
                    || edges(d.editor.project()).any(|(_, _, to)| to == &a)
                {
                    return;
                }
                let Some(current) = d.state.nodes.cache.last().and_then(|f| f.values.get(&a))
                else {
                    return;
                };
                let mut val = current.value.clone();
                ui.label(name);
                let Some(response) = port_editor(ui, k, name, &mut val, None) else {
                    return;
                };
                if focus {
                    response.request_focus();
                }
                if response.changed() {
                    d.apply_ops(vec![Op::Set(a.clone(), val)]);
                }
            },
        );
    }
}
pub(super) fn choices(s: &State, p: &Project, out: &mut commands::Choices) {
    if s.selected.len() > 1 {
        out.selected("整列", "計算 align", |d| {
            let p = d.editor.project();
            let mut ch = Changes::new(p, p.selected_stage());
            arrange(&d.state.nodes, &mut ch);
            d.apply_ops(ch.ops);
        });
    }
    if let Some(&id) = s.selected.first() {
        if s.selected.len() == 1 {
            port_choices(s, p, id, out);
        }
        out.selected("枠でまとめる", "計算 frame", |d| {
            let p = d.editor.project();
            let mut ch = Changes::new(p, p.selected_stage());
            frame_nodes(&d.state.nodes, &mut ch);
            d.apply_ops(ch.ops);
        });
        if s.selected.len() == 1 && p.item(id).is_ok_and(|i| spec(i).0 == "hlsl") {
            out.selected("関数を書く", "shader hlsl", move |d| {
                d.state.nodes.editing = Some(id)
            });
        }
    }
    if let Some(w) = s.selected_wire {
        out.selected("線を外す", "計算 wire", move |d| {
            d.apply_ops(vec![Op::Remove(w)])
        });
    }
}
fn search(ui: &mut Ui, s: &mut State, ch: &mut Changes<'_>, f: &Frame, origin: Pos2) {
    if let Some(sp) = s.quick_add.take() {
        if available(sp, ch.p, s) {
            let at = s.rect.map_or(origin, |r| r.center());
            let q = Search {
                at,
                start: None,
                text: String::new(),
                index: 0,
                focus: false,
            };
            s.search = None;
            insert_spec(s, ch, f, origin, q, sp);
        }
        return;
    }
    let Some(q) = &mut s.search else { return };
    let mut picked = None;
    // 開いたのと同じ押下を「外側を押した」と数えない。
    let opened = q.focus;
    let area = Area::new(Id::unique("nodes.find"))
        .order(Order::Foreground)
        .fixed_pos(q.at)
        .movable(false)
        .show(ui.ctx(), |ui| {
            eframe::egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(270.);
                let r = ui.add(TextEdit::singleline(&mut q.text).hint_text("計算を探す"));
                if q.focus {
                    r.request_focus();
                    q.focus = false
                }
                if r.changed() {
                    q.index = 0
                }
                let query = q.text.to_lowercase();
                if q.start.is_none()
                    && !query.is_empty()
                    && "棚に入れる".contains(&query)
                    && let Some(&id) = s.selected.first()
                {
                    if ui.choice(true, "棚に入れる").clicked()
                        || ui.input(|i| i.key_pressed(Key::Enter))
                    {
                        s.save = Some(id);
                    }
                    return;
                }
                let list: Vec<_> = SPECS
                    .iter()
                    .filter(|sp| {
                        (sp.1.to_lowercase().contains(&query) || sp.2.contains(&q.text))
                            && sp.0 != "base"
                            && (sp.0 != "coordinate"
                                || ch.p.items(K::Object).any(|i| i.stage == Some(ch.stage))
                                || s.target.as_ref().is_some_and(|a| {
                                    matches!(a.0.0, K::Object | K::Camera | K::Light)
                                }))
                            && q.start.as_ref().is_none_or(|a| {
                                if a.out {
                                    input(sp, a.color).is_some() && sp.0 != "coordinate"
                                } else {
                                    colored(sp) == a.color
                                }
                            })
                    })
                    .collect();
                if list.is_empty() {
                    ui.label("一致する計算がありません。");
                    return;
                }
                let key = |k| ui.input(|i| i.key_pressed(k));
                if key(Key::ArrowDown) {
                    q.index += 1
                }
                if key(Key::ArrowUp) {
                    q.index += list.len() - 1
                }
                q.index %= list.len();
                if key(Key::Enter) {
                    picked = Some(list[q.index])
                }
                ScrollArea::vertical().max_height(215.).show(ui, |ui| {
                    for (index, &sp) in list.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(34., 17.), Sense::hover());
                            sample(ui.painter(), r, sp);
                            let r = ui.choice(index == q.index, format!("{}　{}", sp.1, sp.2));
                            if r.clicked() {
                                picked = Some(sp)
                            }
                            if index == q.index
                                && (ui.input(|i| {
                                    i.key_pressed(Key::ArrowUp) || i.key_pressed(Key::ArrowDown)
                                }) || r.changed())
                            {
                                r.scroll_to_me(None)
                            }
                        });
                    }
                });
            });
        });
    if s.save.is_some() {
        s.search = None;
        return;
    }
    if let Some(sp) = picked {
        let q = s.search.take().unwrap();
        insert_spec(s, ch, f, origin, q, sp);
        s.search = None;
        s.fit = true;
    } else if !opened && area.response.clicked_elsewhere() {
        s.search = None
    }
}
fn copy(s: &State, p: &Project) -> Vec<Item> {
    copy_selected(&s.selected, p)
}
#[test]
fn copy_chain_and_reconnect_on_delete() {
    let mut editor = Editor::new(Project::new("配線".into(), 320, 200).unwrap());
    let stage = editor.project().selected_stage();
    let mut ch = Changes::new(editor.project(), stage);
    let a = ch.add("constant", Pos2::ZERO, 2.);
    let b = ch.add("multiply", pos2(220., 0.), 0.);
    let c = ch.add("add", pos2(440., 0.), 0.);
    ch.link(a.at("out"), b.at("input"));
    ch.link(b.at("out"), c.at("input"));
    let ops = ch.ops;
    editor.manual(ops).unwrap();
    let clip = copy_selected(&Set::from([a, b]), editor.project());
    let mut ch = Changes::new(editor.project(), stage);
    let copies = ch.paste(&clip, vec2(0., 160.));
    ch.delete(&Set::from([b]));
    let ops = ch.ops;
    editor.manual(ops).unwrap();
    assert_eq!(copies.len(), 2);
    assert_eq!(edges(editor.project()).count(), 2);
    assert!(
        edges(editor.project()).any(|(_, x, y)| copies.contains(&x.0) && copies.contains(&y.0))
    );
    assert!(edges(editor.project()).any(|(_, x, y)| *x == a.at("out") && *y == c.at("input")));
    editor.undo();
    assert_eq!(editor.project().items(K::Node).count(), 3);
    assert!(edges(editor.project()).any(|(_, x, y)| *x == b.at("out") && *y == c.at("input")));
}
#[test]
fn pasted_calculation_still_reads_the_renamed_number() {
    let mut editor = Editor::new(Project::new("光".into(), 160, 90).unwrap());
    let stage = editor.project().selected_stage();
    let rule = editor.project().next_id(K::Node);
    let mut fix = rule;
    fix.1 += 1;
    editor
        .manual(vec![
            Op::Create(Item::new(rule, Some(stage)).with("op", V::Choice("array".into()))),
            Op::Create(
                Item::new(fix, Some(stage))
                    .with("op", V::Choice("adjust".into()))
                    .with("element", V::Element(rule, "0".into()))
                    .with("copyName", V::Text("光".into()))
                    .with("copyValue", V::Number(12.)),
            ),
        ])
        .unwrap();
    let mut ch = Changes::new(editor.project(), stage);
    let a = ch.add("add", Pos2::ZERO, 0.);
    ch.link(fix.at("copyValue"), a.at("input"));
    editor.manual(ch.ops).unwrap();
    let clip = copy_selected(&Set::from([a]), editor.project());
    let mut ch = Changes::new(editor.project(), stage);
    let copy = *ch.paste(&clip, vec2(0., 160.)).first().unwrap();
    ch.ops
        .push(Op::Set(fix.at("copyName"), V::Text("輝き".into())));
    ch.ops.push(Op::Set(fix.at("copyValue"), V::Number(22.)));
    editor.manual(ch.ops).unwrap();
    let mut cache = theo_core::Cache::default();
    let f = theo_core::evaluate(editor.project(), stage, 0.0.into(), &mut cache).unwrap();
    assert_eq!(placement::number(f, copy, "input"), 22.);
    assert_eq!(
        placement::number(f, copy, "out"),
        placement::number(f, a, "out")
    );
}
pub(super) fn copy_selected(selected: &Set<KeyId>, p: &Project) -> Vec<Item> {
    p.items(K::Node)
        .filter(|n| selected.contains(&n.id))
        .chain(p.items(K::Wire).filter(|w| {
            w.address("to").is_ok_and(|a|selected.contains(&a.0))
            && w.address("from").is_ok_and(|a|selected.contains(&a.0) || p.item(a.0).is_ok_and(|item| matches!(item.values.get("op"),Some(V::Choice(op)) if op=="adjust")))
        }))
        .cloned()
        .collect()
}
fn move_to(ch: &mut Changes<'_>, id: KeyId, p: Pos2) {
    for (k, x) in [("x", p.x), ("y", p.y)] {
        ch.ops.push(Op::Set(id.at(k), V::Number(x.into())))
    }
}
pub(super) fn show(ui: &mut Ui, s: &mut State, ch: &mut Changes<'_>, f: &Frame) {
    let area = ui.available_rect_before_wrap();
    if s.rect.is_some_and(|old| old.size() != area.size()) && s.drag.is_none() {
        s.fit = true;
    }
    s.rect = Some(area);
    let project = ch.p;
    let nodes: Vec<_> = project
        .items(K::Node)
        .filter(|i| {
            !matches!(i.values.get("op"),Some(V::Choice(k)) if k=="array"||k=="adjust")
                && i.stage == Some(ch.stage)
                && purpose::of_node(i) == s.purpose
        })
        .collect();
    let wires: Map<_, _> = edges(project)
        .filter(|(id, a, b)| {
            project.item(*id).is_ok_and(|i| i.stage == Some(ch.stage))
                && [a, b].into_iter().all(|addr| {
                    addr.0.0 != K::Node
                        || project
                            .item(addr.0)
                            .is_ok_and(|i| purpose::of_node(i) == s.purpose)
                })
        })
        .map(|(w, a, b)| (b.clone(), (w, a.clone())))
        .collect();
    s.selected_wire = s
        .selected_wire
        .filter(|id| wires.values().any(|(w, _)| w == id));
    let shape_input = |a: &Addr| {
        a.0.0 == K::Node && matches!(a.1.as_str(), "length" | "thickness" | "sides" | "branches")
    };
    let individual = |a: &Addr| {
        a.0.0 == K::Node
            && matches!(placement::value(f, a.0, "op"), Some(V::Choice(op)) if op == "adjust")
    };
    let mut targets: Set<_> = wires
        .keys()
        .filter(|a| {
            (a.0.0 != K::Node || individual(a) || shape_input(a)) && f.values.contains_key(*a)
        })
        .cloned()
        .collect();
    targets.extend(
        wires
            .values()
            .map(|(_, a)| a)
            .filter(|a| individual(a) && f.values.contains_key(*a))
            .cloned(),
    );
    if let Some(a) = &s.target
        && f.values.contains_key(a)
    {
        targets.insert(a.clone());
    }
    let mut add = false;
    // 縮小して枠内にボタンが収まらないときも、開いた値の線を外せるようにする。
    let toolbar_wire = s
        .target
        .as_ref()
        .filter(|_| s.zoom < 0.95)
        .and_then(|a| wires.get(a))
        .map(|(w, _)| *w);
    ui.horizontal_wrapped(|ui| {
        add = ui
            .button("＋ 計算を追加")
            .on_hover_text(bindings::label(ui.ctx(), "graph-add"))
            .clicked();
        if let Some(w) = toolbar_wire
            && ui.button("線を外す").clicked()
        {
            ch.ops.push(Op::Remove(w))
        }
        if let Some(target) = s.target.clone()
            && target.1 == "position.y"
            && !wires.contains_key(&target)
            && let Some(V::Number(base)) = f.values.get(&target).map(|r| &r.value)
        {
            for (kind, label) in [("spring", "ばねで揺らす"), ("flow", "流れに乗せる")]
            {
                if action(ui, label) {
                    let id = ch.add(kind, Pos2::ZERO, *base);
                    if target.0.0 == K::Layer {
                        ch.ops.push(Op::Set(
                            id.at("input"),
                            V::Number(if kind == "spring" { base + 40. } else { 40. }),
                        ));
                    }
                    ch.link(id.at("out"), target.clone());
                    s.selected = Set::from([id]);
                    s.fit = true;
                }
            }
        }
        if ui
            .button("全体を見る")
            .on_hover_text(bindings::label(ui.ctx(), "graph-fit"))
            .clicked()
        {
            s.fit = true
        }
        if s.selected.len() > 1 && ui.button("整列").clicked() {
            arrange(s, ch);
        }
        if s.selected.len() == 1
            && let Some(&id) = s.selected.first()
            && project.item(id).is_ok_and(|i| spec(i).0 == "coordinate")
        {
            let input = id.at("input");
            let from = wires.get(&input).map(|(_, a)| a);
            let name = |i: &Item| match i.values.get("name") {
                Some(V::Text(t)) if !t.is_empty() => t.clone(),
                _ => format!("物体 {}", i.id.1),
            };
            let title = from
                .and_then(|a| {
                    Some(format!(
                        "{}　{}",
                        name(project.item(a.0).ok()?),
                        lookup(a).ok()?.label
                    ))
                })
                .unwrap_or_else(|| "位置を読む物体を選ぶ".into());
            let stage = ch.stage;
            ui.menu_button(title, |ui| {
                ScrollArea::vertical().max_height(210.).show(ui, |ui| {
                    for i in project.items(K::Object).filter(|i| i.stage == Some(stage)) {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(name(i));
                            for (axis, label) in [
                                ("position.x", "左右"),
                                ("position.y", "高さ"),
                                ("position.z", "奥行き"),
                            ] {
                                let a = i.id.at(axis);
                                if ui.choice(from == Some(&a), label).clicked() {
                                    ch.link(a, input.clone());
                                    ui.close();
                                }
                            }
                        });
                    }
                });
            });
        }
        if s.selected.len() == 1
            && let Some(&id) = s.selected.first()
            && project.item(id).is_ok_and(|i| spec(i).0 == "hlsl")
            && ui.button("関数を書く").clicked()
        {
            s.editing = Some(id);
        }
        if !s.selected.is_empty() {
            if ui.button("枠でまとめる").clicked() {
                frame_nodes(s, ch);
            }
            if ui
                .button("複製")
                .on_hover_text(bindings::label(ui.ctx(), "duplicate"))
                .clicked()
            {
                s.selected = ch.paste(&copy(s, project), vec2(28., 42.))
            }
            if ui
                .button("削除")
                .on_hover_text(bindings::label(ui.ctx(), "delete"))
                .clicked()
            {
                ch.delete(&s.selected)
            }
        }
        if !s.message.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &s.message);
        }
    });
    s.probe.strip(ui, ch, f, &nodes, &wires);
    let rect = ui.available_rect_before_wrap();
    if rect.width() < 20. || rect.height() < 20. {
        s.action = None;
        return;
    }
    let bg = ui.allocate_rect(rect, Sense::click_and_drag());
    ui.set_clip_rect(rect.intersect(ui.clip_rect()));
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 5., ui.visuals().panel_fill);
    let pointer = ui
        .input(|i| i.pointer.interact_pos())
        .unwrap_or(rect.center());
    let over = rect.contains(pointer) && s.search.is_none() && ui.rect_contains_pointer(rect);
    let mods = ui.input(|i| i.modifiers);
    type Clip = std::sync::Arc<(String, Vec<Item>, crate::ui::transfer::Inputs)>;
    let clip_id = Id::unique("calculation-copy");
    let clip = ui.ctx().data(|data| data.get_temp::<Clip>(clip_id));
    let stage = ch.stage;
    let target = Obj(K::Layer, project.workspace.selected);
    let local = |project_id: &str, items: &[Item]| {
        project_id == project.project_id && items.first().is_some_and(|i| i.stage == Some(stage))
    };
    s.can_paste = clip.as_deref().is_some_and(|(id, items, inputs)| {
        !items.is_empty() && (local(id, items) || inputs.fits(project, &[target]))
    });
    let action = s.action.take();
    let at = action.as_ref().map_or(pointer, |(_, at)| *at);
    let key = |id: &str| action.as_ref().is_some_and(|(name, _)| name == id);
    if action.is_some() {
        if key("graph-fit") {
            s.fit = true
        }
        if key("delete") {
            if let Some(id) = s.selected_wire.take() {
                ch.ops.push(Op::Remove(id));
            } else {
                ch.delete(&s.selected)
            }
        }
        if key("copy") && s.available("copy") {
            let items = copy(s, project);
            let inputs = crate::ui::transfer::Inputs::capture(
                project,
                items.iter().filter(|i| i.id.0 == K::Node),
                &[],
            );
            let snapshot = std::sync::Arc::new((project.project_id.clone(), items, inputs));
            ui.ctx()
                .data_mut(|data| data.insert_temp(clip_id, snapshot));
            s.can_paste = true;
        }
        if key("duplicate") {
            s.selected = ch.paste(&copy(s, project), vec2(26., 48.))
        }
        if key("paste")
            && s.can_paste
            && let Some((id, items, inputs)) = clip.as_deref()
        {
            let delta = (at - rect.center() - s.pan) / s.zoom - pos(&items[0]).to_vec2();
            if local(id, items) {
                s.selected = ch.paste(items, delta);
            } else {
                let mut ids = std::collections::HashMap::new();
                let mut ops = vec![];
                inputs.bind_points(&mut ids, target);
                inputs.place(project, &mut ids, &mut ops);
                s.selected = items
                    .iter()
                    .filter(|i| i.id.0 == K::Node)
                    .map(|i| ids[&i.id])
                    .collect();
                for op in &mut ops {
                    if let Op::Create(i) = op
                        && i.id.0 == K::Node
                        && !matches!(i.values.get("op"), Some(V::Choice(op)) if op == "array" || op == "adjust")
                    {
                        *i = located(i.clone(), pos(i) + delta)
                            .with("purpose", V::Choice(purpose::KEYS[ch.purpose].into()));
                    }
                }
                ch.ops.extend(ops);
            }
        }
    }
    if add
        || over && !ui.ctx().egui_wants_keyboard_input() && bg.double_clicked()
        || key("graph-add")
    {
        s.search = Some(Search {
            at: if add { rect.center() } else { at },
            start: None,
            text: String::new(),
            index: 0,
            focus: true,
        })
    }
    let size = |i: &Item| vec2(W, 57. + spec(i).3.len() as f32 * 30.);
    s.ends = targets.len();
    if s.fit {
        let mut bounds = Rect::NOTHING;
        for i in &nodes {
            bounds = bounds.union(Rect::from_min_size(pos(i), size(i)))
        }
        for j in 0..targets.len() {
            bounds = bounds.union(Rect::from_min_size(end(j), vec2(W, 76.)))
        }
        if bounds.is_positive() {
            s.zoom = ((rect.width() - 40.) / bounds.width())
                .min((rect.height() - 14.) / bounds.height())
                .clamp(0.02, 1.);
            s.pan = -bounds.center().to_vec2() * s.zoom;
            if nodes.is_empty() {
                s.pan.x += rect.width() * 0.22
            }
        }
        s.fit = false;
    }
    if over {
        let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
        if zoom != 1. {
            let old = s.zoom;
            s.zoom = (old * zoom).clamp(0.01, 3.);
            let v = pointer - rect.center();
            s.pan = v - (v - s.pan) * (s.zoom / old)
        } else {
            s.pan += scroll
        }
    }
    let z = s.zoom;
    let origin = rect.center() + s.pan;
    let screen = |v: Pos2| origin + v.to_vec2() * z;
    let mut ports = Map::new();
    let mut boxes = Map::new();
    let mut groups: Map<String, (Rect, Vec<KeyId>)> = Map::new();
    for i in &nodes {
        let mut at = pos(i);
        if let Some(Drag::Move(_, delta)) = s.drag
            && s.selected.contains(&i.id)
        {
            at += delta
        }
        let r = Rect::from_min_size(screen(at), size(i) * z);
        boxes.insert(i.id, r);
        if let Some(V::Text(t)) = i.values.get("note")
            && !t.is_empty()
        {
            let group = groups.entry(t.clone()).or_insert((Rect::NOTHING, vec![]));
            group.0 = group.0.union(r);
            group.1.push(i.id);
        }
        ports.insert(
            i.id.at("out"),
            (r.right_top() + vec2(0., 16.) * z, true, colored(spec(i))),
        );
        for (j, &k) in spec(i).3.iter().enumerate() {
            if k != "seed" {
                ports.insert(
                    i.id.at(k),
                    (
                        r.min + vec2(0., 44. + 30. * j as f32) * z,
                        false,
                        matches!(k, "color" | "end"),
                    ),
                );
            }
        }
    }
    let mut outputs = Map::new();
    for (j, a) in targets.iter().enumerate() {
        let point = screen(end(j)) + vec2(0., 41.) * z;
        ports.insert(
            a.clone(),
            (point, false, matches!(f.values[a].value, V::Color(_))),
        );
        if individual(a) {
            outputs.insert(
                a.clone(),
                (
                    point + vec2(W * z, 0.),
                    true,
                    matches!(f.values[a].value, V::Color(_)),
                ),
            );
        }
        #[cfg(test)]
        if s.target.as_ref() == Some(a) {
            s.socket = Some(point)
        }
    }
    #[cfg(test)]
    {
        s.first_output = nodes
            .first()
            .and_then(|i| ports.get(&i.id.at("out")))
            .map(|v| v.0);
    }
    for (mut name, (r, ids)) in groups {
        let mut r = r.expand(10. * z);
        r.min.y -= 26. * z;
        p.rect_filled(r, 6., ui.visuals().extreme_bg_color);
        if 26. * z >= 22.
            && ui
                .place(
                    Rect::from_min_size(r.min, vec2(160., 22.)),
                    TextEdit::singleline(&mut name),
                )
                .changed()
        {
            for id in ids {
                ch.ops.push(Op::Set(id.at("note"), V::Text(name.clone())))
            }
        }
    }
    let mut insert = None;
    let mut wire_hit = None;
    let mut wire_source = None;
    for (b, (wire, a)) in &wires {
        if let (Some(&(u, _, c)), Some(&(v, _, _))) =
            (outputs.get(a).or_else(|| ports.get(a)), ports.get(b))
            && rect.intersects(Rect::from_two_pos(u, v).expand(30.))
        {
            let path = curve(
                u,
                v,
                if s.selected_wire == Some(*wire) {
                    crate::ui::DARK
                } else {
                    tint(c)
                },
            );
            if over && path.logical_bounding_rect().expand(6.).contains(pointer) {
                let mut prev = u;
                for j in 1..=32 {
                    let next = path.sample(j as f32 / 32.);
                    let d = next - prev;
                    let t = ((pointer - prev).dot(d) / d.length_sq().max(0.001)).clamp(0., 1.);
                    if (prev + d * t).distance(pointer) <= 6. {
                        wire_hit = Some(*wire);
                        wire_source = Some(a.clone());
                        break;
                    }
                    prev = next;
                }
            }
            if let Some(Drag::Move(_, delta)) = s.drag
                && delta.length() > 1.
                && !mods.alt
                && s.selected.len() == 1
                && let Some(&id) = s.selected.first()
                && id != a.0
                && id != b.0
                && let Some(r) = boxes.get(&id)
                && r.intersects(path.logical_bounding_rect())
                && let Ok(i) = project.item(id)
                && colored(spec(i)) == c
                && let Some(k) = input(spec(i), c)
                && !wires.contains_key(&id.at(k))
                && (1..20).any(|j| r.contains(path.sample(j as f32 / 20.)))
            {
                insert = Some((a.clone(), id.at(k), b.clone()));
                line(&p, u, v, crate::ui::DARK);
            } else {
                p.add(path);
            }
        }
    }
    let mut hit = None;
    for i in &nodes {
        let id = i.id;
        let r = boxes[&id];
        if !rect.intersects(r) {
            continue;
        }
        let sp = spec(i);
        if r.contains(pointer) {
            hit = Some(id)
        }
        let selected = s.selected.contains(&id);
        p.rect_filled(r, 6., ui.visuals().extreme_bg_color);
        if selected {
            p.rect_stroke(r, 6., Stroke::new(1.5, crate::ui::RED), StrokeKind::Outside);
        }
        if z < 0.25 {
            continue;
        }
        label(&p, r.min + vec2(10., 16.) * z, sp.1, z);
        if let Some(v) = f.values.get(&id.at("out")) {
            label(&p, r.min + vec2(111., 16.) * z, value(&v.value), z)
        }
        let swatch = Rect::from_min_size(r.left_bottom() + vec2(10., -19.) * z, vec2(40., 13.) * z);
        if let Some(V::Color(c)) = f.values.get(&id.at("out")).map(|v| &v.value) {
            p.rect_filled(
                swatch,
                2.,
                Color32::from_rgb(
                    (c[0] * 255.) as u8,
                    (c[1] * 255.) as u8,
                    (c[2] * 255.) as u8,
                ),
            );
        } else if sp.0 == "hlsl" {
            label(&p, swatch.left_center(), "f(x)", z);
        } else {
            sample(&p, swatch, sp);
        }

        for (j, &k) in sp.3.iter().enumerate() {
            let a = id.at(k);
            let point = r.min + vec2(12., 44. + 30. * j as f32) * z;
            let Some(v) = f.values.get(&a) else { continue };
            let name = port_name(sp, k, &a, wires.get(&a).map(|(_, from)| from));
            label(&p, point, name, z);
            let at = point + vec2(88., 0.) * z;
            if k == "clock" && !wires.contains_key(&a) {
                label(&p, at, format!("{:.2} 秒", f.time.seconds()), z);
                continue;
            }
            if wires.contains_key(&a) || 30. * z < ui.spacing().interact_size.y.max(21.) + 2. {
                label(&p, at, value(&v.value), z);
                continue;
            }
            let slot = Rect::from_center_size(at + vec2(35., 0.) * z, vec2(70., 21.) * z);
            if slot.contains(pointer) {
                hit = None
            }
            ui.push_id(&a, |ui| {
                let mut val = v.value.clone();
                let changed =
                    port_editor(ui, k, name, &mut val, Some(slot)).is_some_and(|r| r.changed());
                if changed {
                    ch.ops.push(Op::Set(a.clone(), val))
                }
            });
        }
    }

    for (j, a) in targets.iter().enumerate() {
        let at = screen(end(j));
        let r = Rect::from_min_size(at, vec2(W, 76.) * z);
        if !rect.intersects(r) {
            continue;
        }
        p.rect_filled(r, 6., ui.visuals().extreme_bg_color);
        let name = match project.read_value(&a.0.at("name")) {
            Ok(V::Text(t)) => t,
            _ => String::new(),
        };
        let name = if individual(a) {
            match placement::value(f, a.0, "element") {
                Some(V::Element(owner, slot)) => {
                    let first = match placement::value(f, *owner, "first") {
                        Some(V::Int(n)) => *n,
                        _ => 0,
                    };
                    format!(
                        "{}番目",
                        slot.split(':')
                            .next()
                            .unwrap_or_default()
                            .parse::<i64>()
                            .unwrap_or_default()
                            .saturating_sub(first)
                            .saturating_add(1)
                    )
                }
                _ => name,
            }
        } else {
            name
        };
        let name: String = name.chars().take(7).collect();
        let field = match placement::value(f, a.0, "copyName") {
            Some(V::Text(s)) if a.1 == "copyValue" && !s.trim().is_empty() => s.as_str(),
            _ => lookup(a).unwrap().label,
        };
        if s.target.as_ref() == Some(a) {
            p.rect_stroke(r, 6., Stroke::new(1.5, BLUE), StrokeKind::Outside);
        }
        let title = format!("{name}　{field}");
        if individual(a) && title.chars().count() > 11 {
            let short: String = title.chars().take(10).collect();
            label(&p, at + vec2(12., 16.) * z, format!("{short}…"), z);
            ui.interact(r, ui.scope_id().with(("element-name", a)), Sense::hover())
                .on_hover_text(title);
        } else {
            label(&p, at + vec2(12., 16.) * z, title, z);
        }
        label(
            &p,
            at + vec2(12., 41.) * z,
            target_value(a, &f.values[a].value),
            z,
        );
        if let Some((w, _)) = wires.get(a)
            && z >= 0.95
            && toolbar_wire != Some(*w)
            && ui
                .place(
                    Rect::from_min_size(at + vec2(98., 32.) * z, vec2(76., 24.) * z),
                    Button::new("線を外す"),
                )
                .clicked()
        {
            ch.ops.push(Op::Remove(*w))
        }
    }
    let mut near = None;
    for (a, &(at, out, color)) in ports.iter().chain(&outputs) {
        if !rect.expand(10.).contains(at) {
            continue;
        }
        let hover = at.distance(pointer) < (11. * z).clamp(4., 11.);
        p.circle_filled(at, if hover { 7. } else { 5. * z.min(1.) }, tint(color));
        if !out {
            p.circle_filled(at, 2.6 * z.min(1.), Color32::BLACK);
        }
        if hover {
            near = Some(Port {
                addr: a.clone(),
                out,
                color,
            })
        }
    }
    let inspecting = s.probe.show(
        ui,
        ch,
        f,
        rect,
        over && s.drag.is_none(),
        near.as_ref().map(|port| port.addr.clone()).or(wire_source),
    );
    if bg.secondary_clicked()
        && let Some(id) = hit
        && !s.selected.contains(&id)
    {
        s.selected = Set::from([id]);
    }
    if let Some(&id) = s.selected.first() {
        bg.context_menu(|ui| {
            if ui.button("棚に入れる").clicked() {
                s.save = Some(id);
                ui.close();
            }
        });
    }
    let (pressed, down, pan, space) = ui.input(|i| {
        (
            i.pointer.primary_pressed(),
            i.pointer.any_down(),
            i.pointer.button_pressed(PointerButton::Secondary)
                || i.pointer.button_pressed(PointerButton::Middle),
            i.key_down(Key::Space),
        )
    });
    if over && !inspecting && (pressed || pan) {
        if pressed && !space {
            s.selected_wire = None;
        }
        s.before_drag = Some((s.selected.clone(), s.pan));
        if pan || space {
            s.drag = Some(Drag::Pan)
        } else if let Some(a) = near.clone() {
            if mods.alt {
                if let Some((w, _)) = wires.get(&a.addr).filter(|_| !a.out) {
                    ch.ops.push(Op::Remove(*w))
                }
            } else {
                s.drag = Some(Drag::Link(a))
            }
        } else if let Some(id) = hit {
            if !mods.shift && !s.selected.contains(&id) {
                s.selected.clear()
            }
            s.selected.insert(id);
            s.drag = Some(Drag::Move(pointer, Vec2::ZERO))
        } else if bg.is_pointer_button_down_on() {
            if !mods.shift {
                s.selected.clear()
            }
            s.drag = Some(Drag::Box(pointer))
        }
    }
    if let Some(drag) = &mut s.drag {
        match drag {
            Drag::Pan => s.pan += ui.input(|i| i.pointer.delta()),
            Drag::Box(start) => {
                let r = Rect::from_two_pos(*start, pointer);
                p.rect_stroke(r, 2., Stroke::new(1., BLUE), StrokeKind::Inside);
                if !down
                    && bg.clicked()
                    && let Some(wire) = wire_hit
                {
                    s.selected.clear();
                    s.selected_wire = Some(wire);
                } else if !down {
                    s.selected.extend(
                        boxes
                            .iter()
                            .filter(|(_, b)| r.intersects(**b))
                            .map(|(id, _)| *id),
                    )
                }
            }
            Drag::Move(start, delta) => {
                *delta = (pointer - *start) / z;
                if !down && delta.length() > 1. {
                    if mods.alt {
                        s.selected = ch.paste(&copy_selected(&s.selected, project), *delta)
                    } else {
                        if let Some((from, to, dest)) = insert {
                            ch.link(to.0.at("out"), dest);
                            ch.link(from, to);
                        }
                        for id in &s.selected {
                            move_to(ch, *id, pos(project.item(*id).unwrap()) + *delta)
                        }
                    }
                }
            }
            Drag::Link(a) => {
                if let Some(&(at, _, _)) = outputs
                    .get(&a.addr)
                    .filter(|_| a.out)
                    .or_else(|| ports.get(&a.addr))
                {
                    line(&p, at, pointer, tint(a.color));
                    if !down && rect.contains(pointer) && pointer.distance(at) > 8. {
                        if let Some(b) = near {
                            if b.out == a.out {
                                s.message = "右の出力と左の入力をつないでください。".into()
                            } else {
                                let (src, dst) = if a.out { (&*a, &b) } else { (&b, &*a) };
                                if src.color == dst.color {
                                    ch.link(src.addr.clone(), dst.addr.clone())
                                } else {
                                    let mid = ((at.lerp(pointer, 0.5) - origin) / z
                                        - vec2(92., 42.))
                                    .to_pos2();
                                    let id = ch.add(
                                        if src.color { "brightness" } else { "gray" },
                                        mid,
                                        0.,
                                    );
                                    ch.link(
                                        src.addr.clone(),
                                        id.at(if src.color { "color" } else { "input" }),
                                    );
                                    ch.link(id.at("out"), dst.addr.clone());
                                }
                            }
                        } else if let Some((id, _)) = wires.get(&a.addr).filter(|_| !a.out) {
                            ch.ops.push(Op::Remove(*id))
                        } else {
                            s.search = Some(Search {
                                at: pointer,
                                start: Some(a.clone()),
                                text: String::new(),
                                index: 0,
                                focus: true,
                            })
                        }
                    }
                }
            }
        }
        if !down {
            s.drag = None;
            s.before_drag = None;
            ui.ctx().request_repaint()
        }
    } else {
        s.before_drag = None;
    }
    search(ui, s, ch, f, origin);
}
