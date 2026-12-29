use super::*;
use Value::{Choice, Color, Number, Ref, Text};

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

pub(super) fn fields(d: &mut Doc, ui: &mut Ui, ids: &[Obj], keys: &[&str]) {
    let rows = d.rows_for(ids.to_vec());
    for &key in keys {
        let Some(row) = rows.iter().find(|r| r.field.name == key) else {
            continue;
        };
        ui.push_id((ids, key), |ui| match &row.value {
            Color(c) => {
                ui.horizontal_wrapped(|ui| {
                    ui.add(Label::new(row.field.label).sense(Sense::click()))
                        .context_menu(|ui| crate::ui::nodes::drive(d, ui, row));
                    let mut rgb = [c[0] as f32, c[1] as f32, c[2] as f32];
                    if ui.color_edit_button_rgb(&mut rgb).changed() {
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
                        if crate::ui::nodes::correct(
                            d,
                            &ops,
                            ui.input(|i| i.pointer.primary_down()),
                        ) {
                            return;
                        }
                        if ui.input(|i| i.pointer.primary_down()) {
                            d.preview_ops(ops)
                        } else {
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
                    let mut a = 1. - c[3];
                    ui.horizontal_wrapped(|ui| {
                        let label = ui.label("透明度");
                        let r = ui
                            .add(crate::ui::widgets::number(
                                "透明度",
                                DragValue::new(&mut a).speed(0.01).range(0.0..=1.),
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
                                    col[3] = 1. - a;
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
                ui.label(row.field.label);
                ui.horizontal_wrapped(|ui| {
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
                        let (tx, rx) = std::sync::mpsc::channel();
                        d.state.scene.image = Some((ids.to_vec(), row.field.name));
                        d.state.scene.file = Some(rx);
                        std::thread::spawn(move || {
                            let _ = tx.send(
                                rfd::FileDialog::new()
                                    .add_filter("画像", &["png", "jpg", "jpeg"])
                                    .pick_file(),
                            );
                        });
                    }
                    if (img.is_some() || row.mixed) && ui.button("外す").clicked() {
                        set(d, ids, key, Ref(None))
                    }
                });
            }
            Choice(current) => {
                let options: &[(&str, &str)] = match key {
                    "type" => &[
                        ("directional", "平行光"),
                        ("point", "点光源"),
                        ("spot", "スポット"),
                    ],
                    "projection" => &[("perspective", "透視"), ("orthographic", "平行投影")],
                    _ => &[("smooth", "滑らかな陰影"), ("flat", "面ごとの陰影")],
                };
                ui.horizontal_wrapped(|ui| {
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

pub(super) fn materials(d: &mut Doc, ui: &mut Ui, ids: &[Obj]) {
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
                .button(format!("{}個で共有", users.len()))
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
        if ui.button("新しい材質").clicked() {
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
        if ui
            .button(if ids.len() == 1 {
                "この物だけ色を分ける"
            } else {
                "選んだ物の色を個別に設定"
            })
            .clicked()
            && let Some(row) = d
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
    fields(
        d,
        ui,
        &mats,
        &["color", "roughness", "metallic", "emission", "shading"],
    );
    ui.collapsing("画像と繰り返し", |ui| {
        fields(
            d,
            ui,
            &mats,
            &[
                "image",
                "normalImage",
                "metallicRoughnessImage",
                "emissiveImage",
                "occlusionImage",
                "repeat.x",
                "repeat.y",
                "offset.x",
                "offset.y",
            ],
        )
    });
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
                    .filter(|(a, _)| matches!(a.0.0, Kind::Object | Kind::Binding))
                    .filter_map(|(_, v)| v.value.id())
                    .filter(|a| a.0 == Kind::Asset)
                {
                    if !files.contains_key(&asset)
                        && let Ok(file) = q.asset_file(asset)
                        && let Ok(mut r) = file.open_verified()
                    {
                        let mut bytes = vec![];
                        if r.read_to_end(&mut bytes).is_ok() {
                            files.insert(asset, bytes);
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
                for (i, title) in ["朝", "昼", "夕方"].iter().enumerate() {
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
                    fields(
                        d,
                        ui,
                        &[sky],
                        &["top", "horizon", "ambient", "brightness", "fog"],
                    );
                } else if ui.button("空と霧を追加").clicked() {
                    let id = p.next_id(Kind::Sky);
                    d.apply_ops(vec![
                        Op::Create(Item::new(id, Some(stage)).with("name", Text("空".into()))),
                        Op::Set(stage.at("sky"), Ref(Some(id))),
                    ]);
                }
                let mut clear = s.values.get("clearSky") == Some(&Value::Bool(true));
                if ui.checkbox(&mut clear, "空を透明にする").changed() {
                    set(d, &[stage], "clearSky", Value::Bool(clear))
                }
            }
            for l in p.items(Kind::Light).filter(|l| l.stage == Some(stage)) {
                ui.separator();
                ui.strong(name(l));
                fields(
                    d,
                    ui,
                    &[l.id],
                    &[
                        "type",
                        "visible",
                        "color",
                        "intensity",
                        "shadow",
                        "softness",
                    ],
                );
                let kind = l.values.get("type");
                if kind != Some(&Choice("directional".into())) {
                    fields(
                        d,
                        ui,
                        &[l.id],
                        &["position.x", "position.y", "position.z", "range"],
                    )
                }
                if kind != Some(&Choice("point".into())) {
                    fields(d, ui, &[l.id], &["rotation.x", "rotation.y"])
                }
                if kind == Some(&Choice("spot".into())) {
                    fields(d, ui, &[l.id], &["angle"])
                }
            }
        }
        _ => {
            if let Some(cam) = s.link("camera") {
                ui.strong(name(p.item(cam).unwrap()));
                fields(
                    d,
                    ui,
                    &[cam],
                    &[
                        "projection",
                        if p.item(cam).unwrap().values.get("projection")
                            == Some(&Choice("orthographic".into()))
                        {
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
                    ],
                );
            } else {
                ui.label("カメラを追加");
            }
        }
    }
}
