use super::*;
use Value::{Bool, Choice, Color, Number, Ref, Text};

pub(super) fn set(d: &mut Doc, ids: &[Obj], key: &str, v: Value) {
    d.apply_ops(
        ids.iter()
            .map(|id| Op::Set(id.at(key), v.clone()))
            .collect(),
    )
}

fn binding(p: &Project, id: Obj) -> Option<&Item> {
    p.items(Kind::Binding).find(|b| {
        b.link("object") == Some(id) && b.values.get("detached") != Some(&Value::Bool(true))
    })
}
pub(super) fn assign(p: &Project, ids: &[Obj], mat: Option<Obj>) -> Vec<Op> {
    let mut ops = vec![];
    let m = mat.unwrap_or_else(|| p.next_id(Kind::Material));
    if mat.is_none() {
        ops.push(Op::Create(
            Item::new(m, None).with("name", Text(format!("材質 {}", m.1))),
        ));
    }
    let mut next = p.next_id(Kind::Binding);
    for &id in ids {
        if let Some(b) = binding(p, id) {
            ops.push(Op::Set(b.id.at("material"), Ref(Some(m))));
        } else {
            ops.push(Op::Create(
                Item::new(next, Some(p.selected_stage()))
                    .with("object", Ref(Some(id)))
                    .with("material", Ref(Some(m))),
            ));
            next.1 += 1;
        }
    }
    ops
}

fn choose_image(d: &mut Doc, ids: &[Obj], key: &'static str) {
    let (tx, rx) = std::sync::mpsc::channel();
    let extensions: &[&str] = if ids[0].0 == Kind::Sky {
        &["png", "jpg", "jpeg", "hdr"]
    } else {
        &["png", "jpg", "jpeg"]
    };
    d.state.scene.image = Some((ids.to_vec(), key));
    d.state.scene.file = Some(rx);
    std::thread::spawn(move || {
        let _ = tx.send(
            rfd::FileDialog::new()
                .add_filter("画像", extensions)
                .pick_file(),
        );
    });
}
pub(super) fn fields(d: &mut Doc, ui: &mut Ui, ids: &[Obj], keys: &[&str]) {
    let rows = d.rows_for(ids.to_vec());
    for &key in keys {
        let Some(row) = rows.iter().find(|r| r.field.name == key) else {
            continue;
        };
        ui.push_id((ids, key), |ui| match &row.value {
            Color(c) => {
                crate::ui::widgets::setting(ui, row.field.label, |ui, label| {
                    label.context_menu(|ui| crate::ui::nodes::drive(d, ui, row));
                    let mut rgb = [c[0] as f32, c[1] as f32, c[2] as f32];
                    if crate::ui::widgets::swatch(ui, row.field.label, &mut rgb).changed() {
                        let ops: Vec<Op> = ids
                            .iter()
                            .zip(&row.values)
                            .filter_map(|(id, v)| {
                                let Color(old) = v else { return None };
                                Some(Op::Set(
                                    id.at(key),
                                    Color([rgb[0] as f64, rgb[1] as f64, rgb[2] as f64, old[3]]),
                                ))
                            })
                            .collect();
                        if !crate::ui::nodes::correct(d, &ops, false) {
                            d.apply_ops(ops)
                        }
                    }
                    if ids[0].0 == Kind::Binding && ui.button("共有の色に戻す").clicked() {
                        d.apply_ops(ids.iter().map(|id| Op::Clear(id.at("color"))).collect());
                    }
                    if row.mixed {
                        ui.weak("混在");
                    }
                });
                if matches!(ids[0].0, Kind::Material | Kind::Binding) {
                    // 値の持ち方は前の作品と同じ。見せる時だけ%にする。
                    let mut a = c[3] * 100.;
                    crate::ui::widgets::setting(ui, OPACITY, |ui, label| {
                        let r = ui
                            .add(crate::ui::widgets::number(
                                OPACITY,
                                DragValue::new(&mut a)
                                    .speed(1.)
                                    .range(0.0..=100.)
                                    .fixed_decimals(0)
                                    .suffix("%"),
                            ))
                            .labelled_by(label.id);
                        if row.different[3] {
                            ui.weak("混在");
                        }
                        if r.changed() {
                            let ops: Vec<Op> = ids
                                .iter()
                                .zip(&row.values)
                                .filter_map(|(id, v)| {
                                    let Color(mut col) = *v else { return None };
                                    col[3] = a / 100.;
                                    Some(Op::Set(id.at(key), Color(col)))
                                })
                                .collect();
                            if crate::ui::nodes::correct(d, &ops, r.dragged()) {
                                return;
                            }
                            if r.dragged() {
                                d.preview_ops(ops)
                            } else {
                                d.apply_ops(ops)
                            }
                        }
                    });
                }
            }
            Ref(img) => {
                crate::ui::widgets::setting(ui, row.field.label, |ui, _| {
                    let title = if row.mixed {
                        "混在"
                    } else {
                        img.and_then(|i| d.displayed().item(i).ok())
                            .map(name)
                            .unwrap_or("画像を選ぶ…")
                    };
                    if ui
                        .add_enabled(d.state.scene.file.is_none(), Button::new(title).wrap())
                        .clicked()
                    {
                        choose_image(d, ids, row.field.name);
                    }
                    if (img.is_some() || row.mixed) && ui.button("外す").clicked() {
                        set(d, ids, key, Ref(None))
                    }
                });
            }
            Choice(current) => {
                let options = options(key);
                crate::ui::widgets::setting(ui, row.field.label, |ui, _| {
                    if row.mixed {
                        ui.weak("混在");
                    }
                    for &(v, label) in options {
                        if ui.choice(!row.mixed && current == v, label).clicked() {
                            set(d, ids, key, Choice(v.into()))
                        }
                    }
                });
            }
            _ => d.show_row(ui, row, &REG),
        });
    }
}

const PRESETS: [&str; 3] = ["朝", "昼", "夕方"];
const SKY: &[&str] = &[
    "top",
    "horizon",
    "ambient",
    "brightness",
    "fog",
    "image",
    "rotation",
];
const LIGHT_FIELDS: &[&str] = &[
    "type",
    "visible",
    "color",
    "intensity",
    "shadow",
    "softness",
];
const LIGHT_POSITION: &[&str] = &["position.x", "position.y", "position.z", "range"];
const LIGHT_ROTATION: &[&str] = &["rotation.x", "rotation.y"];
const ADD_SKY: &str = "空と霧を追加";
fn camera_fields(c: &Item) -> [&'static str; 10] {
    [
        "projection",
        if c.values.get("projection") == Some(&Choice("orthographic".into())) {
            "width"
        } else {
            "fov"
        },
        "position.x",
        "position.y",
        "position.z",
        "rotation.x",
        "rotation.y",
        "rotation.z",
        "near",
        "far",
    ]
}
fn add_sky(d: &mut Doc) {
    let p = d.displayed();
    let stage = p.selected_stage();
    let id = p.next_id(Kind::Sky);
    d.apply_ops(vec![
        Op::Create(Item::new(id, Some(stage)).with("name", Text("空".into()))),
        Op::Set(stage.at("sky"), Ref(Some(id))),
    ]);
}
fn options(key: &str) -> &'static [(&'static str, &'static str)] {
    match key {
        "type" => &[
            ("directional", "平行光"),
            ("point", "点光源"),
            ("spot", "スポット"),
        ],
        "projection" => &[("perspective", "透視"), ("orthographic", "平行投影")],
        _ => &[("smooth", "滑らか"), ("flat", "面ごと")],
    }
}
fn pick(out: &mut commands::Choices, ids: &[Obj], key: &'static str, group: &str) {
    for &(value, label) in options(key) {
        let targets = ids.to_vec();
        out.selected(&format!("{group}　{label}"), value, move |d| {
            set(d, &targets, key, Choice(value.into()))
        });
    }
}
const SURFACE: &[&str] = &["color", "roughness", "metallic", "emission", "shading"];
const MAPS: &[&str] = &[
    "image",
    "normalImage",
    "metallicRoughnessImage",
    "emissiveImage",
    "occlusionImage",
    "repeat.x",
    "repeat.y",
    "offset.x",
    "offset.y",
];
/// レイヤー全体に掛かる「不透明度」とは別の値。
const OPACITY: &str = "色の不透明度";
const NEW_MATERIAL: &str = "新しい材質";
pub(super) fn choices(d: &Doc, out: &mut commands::Choices, ids: &[Obj]) {
    let p = d.displayed();
    let stage = p.selected_stage();
    if let Ok(s) = p.item(stage)
        && let Some(camera) = s.link("camera")
    {
        for (i, label) in PRESETS.into_iter().enumerate() {
            out.run(&format!("光と空　{label}"), "light sky", move |d| {
                let ops = preset(d.editor.project(), i);
                effects::finish(d, ops, None, None);
            });
        }
        if let Some(id) = s.link("sky") {
            for &key in SKY {
                if key == "image" {
                    if d.state.scene.file.is_none() {
                        out.run("環境画像を選ぶ", "sky hdr", move |d| {
                            choose_image(d, &[id], "image")
                        });
                    }
                    if p.item(id).ok().and_then(|i| i.link(key)).is_some() {
                        out.run("環境画像を外す", "sky hdr", move |d| {
                            set(d, &[id], "image", Ref(None))
                        });
                    }
                } else {
                    out.field(vec![id], key, "空と霧");
                }
            }
        } else {
            out.run(ADD_SKY, "sky fog", add_sky);
        }
        let clear = s.values.get("clearSky") == Some(&Bool(true));
        out.run("空を透明にする", "sky alpha", move |d| {
            set(d, &[stage], "clearSky", Bool(!clear))
        });
        for l in p.items(Kind::Light).filter(|l| l.stage == Some(stage)) {
            let group = format!("光　{}", name(l));
            let kind = l.values.get("type");
            for key in LIGHT_FIELDS
                .iter()
                .copied()
                .chain(
                    LIGHT_POSITION
                        .iter()
                        .copied()
                        .filter(|_| kind != Some(&Choice("directional".into()))),
                )
                .chain(
                    LIGHT_ROTATION
                        .iter()
                        .copied()
                        .filter(|_| kind != Some(&Choice("point".into()))),
                )
                .chain((kind == Some(&Choice("spot".into()))).then_some("angle"))
            {
                if key == "type" {
                    pick(out, &[l.id], key, &group);
                } else {
                    out.field(vec![l.id], key, &group);
                }
            }
        }
        if let Ok(c) = p.item(camera) {
            pick(out, &[camera], "projection", "撮影");
            for key in camera_fields(c).into_iter().skip(1) {
                out.field(vec![camera], key, "撮影");
            }
        }
    }
    if ids.is_empty()
        || ids.iter().any(|id| {
            id.0 != Kind::Object
                || !p
                    .item(*id)
                    .is_ok_and(|o| matches!(o.values.get("shape"),Some(Choice(v)) if v!="group"))
        })
    {
        return;
    }
    let targets = ids.to_vec();
    out.selected(NEW_MATERIAL, "material", move |d| {
        d.apply_ops(assign(d.displayed(), &targets, None))
    });
    for m in p.items(Kind::Material) {
        let targets = ids.to_vec();
        let id = m.id;
        out.selected(&format!("材質　{}", name(m)), "material", move |d| {
            d.apply_ops(assign(d.displayed(), &targets, Some(id)))
        });
    }
    let mut mats: Vec<_> = ids
        .iter()
        .filter_map(|&id| binding(p, id)?.link("material"))
        .collect();
    if mats.len() != ids.len() {
        return;
    }
    mats.sort();
    mats.dedup();
    if mats.len() == 1 {
        out.field(mats.clone(), "name", "材質");
    }
    let (own, shared): (Vec<_>, Vec<_>) = ids
        .iter()
        .filter_map(|&id| binding(p, id))
        .partition(|b| b.values.contains_key("color"));
    if !shared.is_empty() {
        let links = shared.iter().map(|b| b.id).collect();
        out.selected(
            if ids.len() == 1 {
                "この物だけ別の色"
            } else {
                "選んだ物だけ別の色"
            },
            "個別の色",
            move |d| individual_color(d, links),
        );
    }
    if !own.is_empty() {
        let targets: Vec<_> = own.iter().map(|b| b.id).collect();
        out.field(targets.clone(), "color", "個別");
        transparency(out, targets.clone(), "個別の色");
        out.selected("共有の色に戻す", "材質", move |d| {
            d.apply_ops(targets.iter().map(|id| Op::Clear(id.at("color"))).collect())
        });
    }
    transparency(out, mats.clone(), "材質");
    let users: std::collections::BTreeSet<_> = p
        .items(Kind::Binding)
        .filter(|b| {
            b.link("material").is_some_and(|m| mats.contains(&m))
                && b.values.get("detached") != Some(&Bool(true))
        })
        .filter_map(|b| b.link("object"))
        .collect();
    out.selected(
        &format!("この材質を使う物 {}個", users.len()),
        "共有",
        move |d| {
            d.state.scene.panel = 1;
            d.state.scene.highlight = if d.state.scene.highlight.is_empty() {
                users.into_iter().collect()
            } else {
                vec![]
            };
        },
    );
    for &key in SURFACE.iter().chain(MAPS) {
        let Some(f) = theo_core::fields::fields_for(Kind::Material).find(|f| f.name == key) else {
            continue;
        };
        let targets = mats.clone();
        if matches!(f.ty, theo_core::fields::Type::Choice(_)) {
            pick(out, &targets, key, "材質");
        } else if matches!(f.ty, theo_core::fields::Type::Ref(_)) {
            if targets
                .iter()
                .any(|id| matches!(p.read_value(&id.at(key)), Ok(Ref(Some(_)))))
            {
                let maps = targets.clone();
                out.selected(&format!("材質の{}を外す", f.label), key, move |d| {
                    set(d, &maps, key, Ref(None))
                });
            }
            if d.state.scene.file.is_none() {
                out.selected(&format!("材質の{}を選ぶ", f.label), key, move |d| {
                    choose_image(d, &targets, key)
                });
            }
        } else {
            out.field(targets, key, "材質");
        }
    }
}
fn individual_color(d: &mut Doc, links: Vec<Obj>) {
    if let Some(row) = d
        .rows_for(links.clone())
        .iter()
        .find(|r| r.field.name == "color")
    {
        d.apply_ops(
            links
                .iter()
                .zip(&row.values)
                .map(|(id, v)| Op::Set(id.at("color"), v.clone()))
                .collect(),
        )
    }
}
fn transparency(out: &mut commands::Choices, targets: Vec<Obj>, group: &str) {
    out.edit(
        &format!("{group}の不透明度"),
        "透明度 alpha transparency opacity",
        move |d, ui, focus| {
            let Some(row) = d
                .rows_for(targets.clone())
                .into_iter()
                .find(|r| r.field.name == "color")
            else {
                return;
            };
            let Color(c) = &row.value else { return };
            let mut amount = c[3] * 100.;
            ui.label(OPACITY);
            let r = ui.add(
                DragValue::new(&mut amount)
                    .speed(1.)
                    .range(0.0..=100.)
                    .fixed_decimals(0)
                    .suffix("%")
                    .update_while_editing(false),
            );
            if focus {
                r.request_focus()
            }
            if r.changed() {
                let ops = row.component_ops(3, amount / 100.);
                if !nodes::correct(d, &ops, false) {
                    d.apply_ops(ops);
                }
            }
        },
    );
}
fn split(ids: &[Obj]) -> &'static str {
    if ids.len() == 1 {
        "この物だけ色を分ける"
    } else {
        "選んだ物の色を個別に設定"
    }
}
/// 選んだ物に見えている色。個別の色があればそれを、なければ材質の色を変える。
pub(super) fn color(d: &mut Doc, ui: &mut Ui, ids: &[Obj]) {
    let p = d.displayed();
    let mut own = vec![];
    let mut mats = vec![];
    for &id in ids {
        let Some(b) = binding(p, id) else { return };
        if b.values.contains_key("color") {
            own.push(b.id)
        } else if let Some(m) = b.link("material") {
            mats.push(m)
        } else {
            return;
        }
    }
    mats.sort();
    mats.dedup();
    match (own.is_empty(), mats.is_empty()) {
        (false, true) => fields(d, ui, &own, &["color"]),
        (true, false) => {
            let shared: Vec<_> = p
                .items(Kind::Binding)
                .filter(|b| {
                    b.link("material").is_some_and(|m| mats.contains(&m))
                        && !b.values.contains_key("color")
                        && b.values.get("detached") != Some(&Value::Bool(true))
                })
                .filter_map(|b| b.link("object").map(|o| (b.id, o)))
                .collect();
            let own: Vec<_> = shared
                .iter()
                .filter(|(_, o)| ids.contains(o))
                .map(|&(b, _)| b)
                .collect();
            fields(d, ui, &mats, &["color"]);
            // 複製した物は色を共有している。ここで分けられるようにする。
            if shared.len() > own.len() && ui.button(split(ids)).clicked() {
                individual_color(d, own);
            }
        }
        _ => {}
    }
}
pub(super) fn materials(d: &mut Doc, ui: &mut Ui, ids: &[Obj]) {
    super::super::calculations::paint_menu(d, ui, ids);
    for &owner in ids {
        let p = d.editor.project();
        let paints: Vec<_> = render::effects::stack(p, owner)
            .into_iter()
            .filter_map(|i| {
                let def = p.item(i.link("effect")?).ok()?;
                (render::effects::kind(p, i)? >= render::effects::PAINT)
                    .then(|| (i.id, name(def).to_owned()))
            })
            .collect();
        for (id, title) in paints {
            ui.label(title);
            super::effects::paint_fields(d, ui, &[id]);
        }
    }
    if ids.is_empty() || ids.iter().any(|id| id.0 != Kind::Object) {
        ui.label("色を変える物を選ぶ");
        return;
    }
    let p = d.displayed().clone();
    if ids.iter().any(|&id| {
        p.item(id)
            .is_ok_and(|o| !matches!(o.values.get("shape"),Some(Choice(v)) if v!="group"))
    }) {
        ui.label("組の中の物を選ぶ");
        return;
    }
    let bs: Vec<_> = ids.iter().filter_map(|&id| binding(&p, id)).collect();
    let mut mats: Vec<_> = bs.iter().filter_map(|b| b.link("material")).collect();
    let complete = mats.len() == ids.len();
    mats.sort();
    mats.dedup();
    let users: std::collections::BTreeSet<_> = p
        .items(Kind::Binding)
        .filter(|b| {
            b.link("material").is_some_and(|id| mats.contains(&id))
                && b.values.get("detached") != Some(&Value::Bool(true))
        })
        .filter_map(|b| b.link("object"))
        .collect();
    let title = match mats.as_slice() {
        [m] if complete => name(p.item(*m).unwrap()),
        [] => "材質を選ぶ",
        _ => "材質が混在",
    };
    ui.horizontal_wrapped(|ui| {
        if p.items(Kind::Material).next().is_some() {
            ui.menu_button(title, |ui| {
                ui.set_width(195.);
                ScrollArea::vertical().max_height(320.).show(ui, |ui| {
                    for m in p.items(Kind::Material) {
                        let ops = assign(&p, ids, Some(m.id));
                        ui.horizontal(|ui| {
                            if sample(d, ui, m.id, &ops).clicked() | ui.button(name(m)).clicked() {
                                d.apply_ops(ops);
                                ui.close()
                            }
                        });
                    }
                });
            });
        }
        if complete
            && ui
                .button(format!("{}個で使用中", users.len()))
                .accessible_name(format!("この材質を使う物 {}個", users.len()))
                .on_hover_text(
                    users
                        .iter()
                        .filter_map(|&id| p.item(id).ok().map(name))
                        .collect::<Vec<_>>()
                        .join("、"),
                )
                .clicked()
        {
            d.state.scene.highlight = if d.state.scene.highlight.is_empty() {
                users.iter().copied().collect()
            } else {
                vec![]
            };
        }
        if ui.button(NEW_MATERIAL).clicked() {
            d.apply_ops(assign(&p, ids, None))
        }
    });
    if !complete {
        return;
    }
    let individual: Vec<_> = bs
        .iter()
        .filter(|b| b.values.contains_key("color"))
        .map(|b| b.id)
        .collect();
    let count = individual.len();
    if count < bs.len() {
        if count > 0 {
            ui.weak("共有の色と個別の色が混在");
        }
        let links: Vec<_> = bs
            .iter()
            .filter(|b| !b.values.contains_key("color"))
            .map(|b| b.id)
            .collect();
        if ui.button(split(ids)).clicked() {
            individual_color(d, links);
        }
    }
    if count > 0 {
        ui.strong(format!("個別の色　{count}個"));
        fields(d, ui, &individual, &["color"]);
    }
    ui.separator();
    ui.strong(if mats.len() > 1 {
        "選んだ材質をまとめて変更"
    } else {
        "共通の材質"
    });
    if mats.len() == 1 {
        fields(d, ui, &mats, &["name"])
    }
    fields(d, ui, &mats, SURFACE);
    ui.collapsing("画像と繰り返し", |ui| fields(d, ui, &mats, MAPS));
}

fn sunlight(p: &Project) -> Option<Obj> {
    p.items(Kind::Light)
        .find(|l| {
            l.stage == Some(p.selected_stage())
                && l.values.get("type") == Some(&Choice("directional".into()))
        })
        .map(|l| l.id)
}
fn preset(p: &Project, n: usize) -> Vec<Op> {
    let s = p.selected_stage();
    let mut ops = vec![];
    let sky = p.item(s).unwrap().link("sky").unwrap_or_else(|| {
        let id = p.next_id(Kind::Sky);
        ops.push(Op::Create(
            Item::new(id, Some(s)).with("name", Text("空".into())),
        ));
        ops.push(Op::Set(s.at("sky"), Ref(Some(id))));
        id
    });
    let sun = sunlight(p).unwrap_or_else(|| {
        let id = p.next_id(Kind::Light);
        ops.push(Op::Create(
            Item::new(id, Some(s))
                .with("name", Text("日差し".into()))
                .with("type", Choice("directional".into())),
        ));
        id
    });
    let (top, horizon, ambient, light, x, y, power, fog) = [
        (
            [0.18, 0.48, 0.9, 1.],
            [1., 0.68, 0.47, 1.],
            [0.35, 0.38, 0.55, 1.],
            [1., 0.75, 0.5, 1.],
            -22.,
            58.,
            2.6,
            0.022,
        ),
        (
            [0.005, 0.33, 0.81, 1.],
            [0.96, 0.88, 0.54, 1.],
            [0.245, 0.365, 0.61, 1.],
            [1., 0.88, 0.6, 1.],
            -45.7,
            -60.54,
            3.7,
            0.009,
        ),
        (
            [0.12, 0.055, 0.29, 1.],
            [1., 0.27, 0.055, 1.],
            [0.28, 0.12, 0.23, 1.],
            [1., 0.32, 0.08, 1.],
            -12.,
            -72.,
            3.2,
            0.018,
        ),
    ][n];
    for (k, v) in [
        ("top", Color(top)),
        ("horizon", Color(horizon)),
        ("ambient", Color(ambient)),
        ("fog", Number(fog)),
    ] {
        ops.push(Op::Set(sky.at(k), v))
    }
    for (k, v) in [
        ("rotation.x", Number(x)),
        ("rotation.y", Number(y)),
        ("color", Color(light)),
        ("intensity", Number(power)),
        ("visible", Value::Bool(true)),
    ] {
        ops.push(Op::Set(sun.at(k), v))
    }
    ops
}

fn sample(d: &Doc, ui: &mut Ui, id: Obj, ops: &[Op]) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(50., 29.), Sense::click());
    paint_sample(d, ui, id, ops, rect);
    response
}

fn paint_sample(d: &Doc, ui: &mut Ui, id: Obj, ops: &[Op], rect: Rect) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let key = ui
        .scope_id()
        .with(&d.editor.project().project_id)
        .with(("見本", id));
    let p = d.editor.project();
    let stamp = (d.revision, p.workspace.time.to_bits(), d.selection());
    type Cached = ((u64, u64, Vec<Obj>), TextureHandle);
    let cached = ui.data(|data| data.get_temp::<Cached>(key));
    let current = cached.as_ref().is_some_and(|v| v.0 == stamp);
    let mut tex = cached.map(|v| v.1);
    if !current && let Some(g) = &d.state.scene.painter {
        let mut e = theo_core::Editor::new(p.clone());
        if e.manual(ops.to_vec()).is_ok() {
            let q = e.project();
            let mut cache = Default::default();
            if let Ok(f) = theo_core::evaluate(
                q,
                q.selected_stage(),
                Time::from(q.workspace.time),
                &mut cache,
            ) {
                let mut files = HashMap::new();
                for asset in f
                    .values
                    .iter()
                    .filter(|(a, _)| matches!(a.0.0, Kind::Object | Kind::Binding | Kind::Sky))
                    .filter_map(|(_, v)| v.value.id())
                    .filter(|a| a.0 == Kind::Asset)
                {
                    if !files.contains_key(&asset)
                        && let Ok(file) = q.asset_file(asset)
                        && let Ok(mut r) = file.open_verified()
                    {
                        let mut bytes = vec![];
                        if r.read_to_end(&mut bytes).is_ok() {
                            files.insert(asset, std::sync::Arc::new(bytes));
                        }
                    }
                }
                if let Ok(scene) = Scene::from_frame(f, 128, 72, &files)
                    && let Some(Ok(bytes)) = g.try_rgba(&scene, 128, 72).or_else(|| {
                        ui.ctx().request_repaint();
                        None
                    })
                {
                    let t = ui.ctx().load_texture(
                        "見本",
                        ColorImage::from_rgba_unmultiplied([128, 72], &bytes),
                        Default::default(),
                    );
                    ui.data_mut(|data| data.insert_temp(key, (stamp, t.clone())));
                    tex = Some(t);
                }
            }
        }
    }
    if let Some(t) = tex {
        paint_image(ui, &t, rect);
    }
}

pub(super) fn tile(d: &Doc, ui: &mut Ui, id: Obj, ops: &[Op], title: &str) -> Response {
    let width = if id.0 == Kind::Sky {
        ((ui.max_rect().intersect(ui.clip_rect()).width() - 2. * ui.spacing().item_spacing.x - 8.)
            / 3.)
            .floor()
            .clamp(32., 66.)
    } else {
        66.
    };
    // 入れ子にした枠は自分では折り返さないので、欄からはみ出す前に次の段へ送る。
    if ui.available_size_before_wrap().x < width {
        ui.end_row();
    }
    ui.push_id((id, d.state.scene.scope), |ui| {
        let (rect, r) = ui.allocate_exact_size(vec2(width, 52.), Sense::click());
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, title));
        if ui.is_rect_visible(rect) {
            let w = (width - 4.).min(50.);
            let image =
                Rect::from_center_size(rect.center_top() + vec2(0., 15.5), vec2(w, w * 0.58));
            paint_sample(d, ui, id, ops, image);
            ui.painter().text(
                rect.center_bottom() - vec2(0., 11.),
                Align2::CENTER_CENTER,
                fitted(ui, title, rect.width(), 12.),
                FontId::proportional(12.),
                DARK,
            );
            if r.hovered() {
                ui.painter()
                    .rect_stroke(rect, 2., (1., DARK), StrokeKind::Inside);
            }
        }
        r.on_hover_text(title)
    })
    .inner
}

pub(super) fn panel(d: &mut Doc, ui: &mut Ui, ids: Vec<Obj>) {
    let p = if d.state.scene.audition.is_some() {
        d.editor.project()
    } else {
        d.displayed()
    }
    .clone();
    let stage = p.selected_stage();
    let s = p.item(stage).unwrap();
    match d.state.scene.panel {
        1 => materials(d, ui, &ids),
        2 => {
            if s.link("camera").is_none() {
                ui.label("形かカメラを追加");
                return;
            }
            let mut hover = None;
            let mut action = vec![];
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 3.;
                for (i, title) in PRESETS.iter().enumerate() {
                    let ops = preset(d.editor.project(), i);
                    let r = tile(d, ui, Obj(Kind::Sky, i as u64), &ops, title);
                    if r.clicked() {
                        action = ops;
                    } else if r.hovered() && ui.input(|i| i.focused && !i.key_down(Key::Escape)) {
                        hover = Some((Audition::Light(i), ops));
                    }
                }
            });
            effects::finish(d, action, None, hover);
            {
                ui.separator();
                ui.strong("空と霧");
                if let Some(sky) = s.link("sky") {
                    fields(d, ui, &[sky], SKY);
                } else if ui.button(ADD_SKY).clicked() {
                    add_sky(d);
                }
                let mut clear = s.values.get("clearSky") == Some(&Value::Bool(true));
                if crate::ui::widgets::toggle(ui, "空を透明にする", &mut clear).changed() {
                    set(d, &[stage], "clearSky", Value::Bool(clear))
                }
            }
            for l in p.items(Kind::Light).filter(|l| l.stage == Some(stage)) {
                ui.separator();
                ui.strong(name(l));
                fields(d, ui, &[l.id], LIGHT_FIELDS);
                let kind = l.values.get("type");
                if kind != Some(&Choice("directional".into())) {
                    fields(d, ui, &[l.id], LIGHT_POSITION)
                }
                if kind != Some(&Choice("point".into())) {
                    fields(d, ui, &[l.id], LIGHT_ROTATION)
                }
                if kind == Some(&Choice("spot".into())) {
                    fields(d, ui, &[l.id], &["angle"])
                }
            }
        }
        _ => {
            if let Some(cam) = s.link("camera") {
                ui.strong(name(p.item(cam).unwrap()));
                fields(d, ui, &[cam], &camera_fields(p.item(cam).unwrap()));
            } else {
                ui.label("カメラを追加");
            }
        }
    }
}
