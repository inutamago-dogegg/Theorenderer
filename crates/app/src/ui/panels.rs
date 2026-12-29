use super::widgets::Choices as _;
use super::*;
use theo_core::{Content, Id as LayerId, Kind, Layer, Op, Value};

use theo_core::layout::PARTS;
fn kind(l: &Layer) -> &str {
    match l.values.get("panel_kind") {
        Some(Value::Text(s)) => s,
        _ => "",
    }
}
pub(super) fn active(l: &Layer) -> bool {
    PARTS.iter().any(|(k, _)| *k == kind(l))
}
pub(super) fn field(l: &Layer, name: &str) -> bool {
    if !active(l) || !l.values.contains_key(name) {
        return false;
    }
    let role = match l.values.get("panel_part") {
        Some(Value::Text(s)) => s.as_str(),
        _ => "",
    };
    match name {
        "panel_kind" | "panel_part" => false,
        "panel_border" | "outline" => role != "fill",
        "panel_fill" | "color" => role != "track",
        _ => true,
    }
}
pub(super) fn drawing(
    p: &Project,
    ui: &mut Ui,
    owner: LayerId,
    current: &mut Option<LayerId>,
    label: Id,
) -> bool {
    let before = *current;
    let stage = p.layer(owner).ok().map(|l| l.stage);
    ComboBox::from_id_salt("drawing")
        .width(ui.available_width().min(140.))
        .selected_text(
            current
                .and_then(|id| p.layer(id).ok())
                .map_or("なし", |l| l.name.as_str()),
        )
        .show_ui(ui, |ui| {
            ui.choose(current, None, "なし");
            for l in p.layers().iter().filter(|l| {
                Some(l.stage) == stage && matches!(l.content, Content::Raster | Content::Vector(_))
            }) {
                ui.choose(current, Some(l.uid()), l.name.as_str());
            }
        })
        .response
        .labelled_by(label);
    *current != before
}

fn make(p: &Project, kind: &str, name: &str) -> Vec<Layer> {
    theo_core::layout::panel_layers(
        p,
        p.selected_stage(),
        kind,
        name,
        render::lettering::fallback,
    )
}

struct Copy {
    layers: Vec<Layer>,
    keys: Vec<theo_core::Key>,
    inputs: transfer::Inputs,
    project: String,
    parts: Vec<theo_core::layout::Part>,
}
impl Copy {
    fn take(p: &Project, l: &Layer) -> Self {
        let mut layers = vec![l.clone()];
        if l.content == Content::Folder {
            layers.extend(
                p.layers()
                    .iter()
                    .filter(|x| x.parent == Some(l.uid()))
                    .cloned(),
            );
        }
        let includes = |id| layers.iter().any(|l| l.uid() == id);

        let mut inputs = transfer::Inputs::capture(p, std::iter::empty(), &layers);
        inputs.portable &= layers.iter().all(|layer| {
            layer.mask.is_none_or(includes)
                && layer.parent.is_none_or(includes)
                && layer.values.values().all(|v| match v {
                    Value::Ref(Some(id)) => id.0 == Kind::Node || includes(*id),
                    Value::Frames(_) | Value::List(_) => false,
                    _ => true,
                })
        });
        let keys = p
            .motion_keys()
            .iter()
            .filter(|k| includes(k.target))
            .cloned()
            .collect();
        let parts = p
            .screen_layout()
            .ok()
            .flatten()
            .into_iter()
            .flat_map(|r| r.parts)
            .filter(|part| includes(part.id))
            .collect();
        Self {
            layers,
            keys,
            inputs,
            project: p.project_id.clone(),
            parts,
        }
    }
    fn paste(&self, p: &Project, at: usize) -> Vec<Op> {
        let first = p.next_id(Kind::Layer).1;
        let mut ids = self
            .layers
            .iter()
            .enumerate()
            .map(|(i, l)| (l.uid(), LayerId(Kind::Layer, first + i as u64)))
            .collect();
        let mut inputs = vec![];
        self.inputs.place(p, &mut ids, &mut inputs);
        let map = |id: LayerId| ids.get(&id).copied().unwrap_or(id);
        let mut ops = vec![];
        for (i, mut l) in self.layers.iter().cloned().enumerate() {
            l.stage = p.selected_stage();
            l.id = first + i as u64;
            l.parent = l.parent.map(map);
            l.mask = l.mask.map(map);
            for value in l.values.values_mut() {
                if let Value::Ref(Some(id)) = value {
                    *id = map(*id);
                }
            }
            let tiles = l.tiles().clone();
            l.clear_pixels();
            let id = l.uid();
            ops.push(Op::Layer(Box::new(l), at + i));
            if !tiles.is_empty() {
                ops.push(Op::PatchTiles(id, tiles));
            }
        }
        ops.extend(inputs);
        for mut k in self.keys.iter().cloned() {
            k.id = 0;
            k.target = map(k.target);
            ops.push(Op::PutKey(k));
        }
        ops
    }
    fn pasted_parts(&self, p: &Project) -> Vec<theo_core::layout::Part> {
        let first = p.next_id(Kind::Layer).1;
        let remap = |id| {
            self.layers
                .iter()
                .position(|l| l.uid() == id)
                .map_or(id, |i| LayerId(Kind::Layer, first + i as u64))
        };
        self.parts
            .iter()
            .cloned()
            .map(|mut part| {
                part.id = remap(part.id);
                part.parent = part.parent.map(remap);
                part
            })
            .collect()
    }
}

impl Doc {
    pub(super) fn panel_menu(&mut self, ui: &mut Ui) {
        ui.menu_button("画面の部品", |ui| {
            for (kind, name) in PARTS {
                if ui.button(name).clicked() {
                    let p = self.editor.project();
                    let layers = make(p, kind, name);
                    let at = p.layers().len();
                    self.place_panel(
                        layers
                            .into_iter()
                            .enumerate()
                            .map(|(i, l)| Op::Layer(Box::new(l), at + i))
                            .collect(),
                        vec![],
                    );
                    ui.close();
                }
            }
            if let Some(copy) = ui
                .ctx()
                .data(|data| data.get_temp::<std::sync::Arc<Copy>>(Id::unique("panel-copy")))
                && (copy.project == self.editor.project().project_id
                    || copy.inputs.fits(self.editor.project(), &[]))
                && ui.button("部品を貼り付け").clicked()
            {
                let p = self.editor.project();
                if let Err(e) = copy.inputs.check_paint() {
                    self.error = e;
                    return;
                }
                self.place_panel(copy.paste(p, p.layers().len()), copy.pasted_parts(p));
                ui.close();
            }
        });
    }
    fn place_panel(&mut self, ops: Vec<Op>, parts: Vec<theo_core::layout::Part>) {
        let id = self.editor.project().next_id(Kind::Layer);
        if parts.is_empty() {
            self.apply_ops(ops);
        } else {
            match self.editor.paste_screen_parts(ops, parts) {
                Ok(()) => self.changed(),
                Err(e) => {
                    self.error = e.into();
                    return;
                }
            }
        }
        if self.editor.project().layer(id).is_ok() {
            self.state.screen = None;
            self.select([id]);
            self.draw_tool("選択");
            self.color_open = false;
            self.reveal = true;
        }
    }
    pub(super) fn panel_selected(&self) -> bool {
        self.state.selection.is_empty()
            && active(&self.editor.project().layers()[self.selected_index()])
    }
    pub(super) fn panel_settings(&mut self, ui: &mut Ui) {
        let p = self.editor.project();
        let l = &p.layers()[self.selected_index()];
        let id = l.uid();
        let group = l.content == Content::Folder;
        let split = !l.values.contains_key("panel_part");
        let (copy, separate) = ui
            .horizontal_wrapped(|ui| {
                (
                    ui.button("部品をコピー").clicked(),
                    split && ui.button("ばらす").clicked(),
                )
            })
            .inner;
        if copy {
            ui.ctx().data_mut(|data| {
                data.insert_temp(
                    Id::unique("panel-copy"),
                    std::sync::Arc::new(Copy::take(p, l)),
                )
            });
        }
        if separate {
            self.split_panel();
            return;
        }
        if group {
            self.fit_settings(ui);
            return;
        }
        let rows = self.rows();
        for name in [
            "panel_value",
            "panel_max",
            "panel_ticks",
            "panel_digits",
            "panel_prefix",
            "panel_unit",
            "panel_suffix",
            "size",
            "color",
            "outline",
            "stroke",
            "panel_fill",
            "panel_border",
            "width",
            "height",
            "position.x",
            "position.y",
            "rotation",
        ] {
            if registry::applies(self.displayed(), id, name)
                && let Some(row) = rows.iter().find(|r| r.field.name == name)
            {
                self.show_row(ui, row, &REG);
            }
        }
        self.fit_settings(ui);
    }
    fn split_panel(&mut self) {
        let p = self.editor.project();
        let index = self.selected_index();
        let l = &p.layers()[index];
        let id = l.uid();
        let ops = match kind(l) {
            "number" => {
                let values = self
                    .rows()
                    .into_iter()
                    .map(|r| (r.field.name.to_owned(), r.value))
                    .collect();
                vec![
                    Op::Set(
                        id.at("text"),
                        Value::Text(render::lettering::panel_number(&values)),
                    ),
                    Op::Set(id.at("panel_kind"), Value::Text(String::new())),
                ]
            }
            "row" => {
                match self.editor.separate_screen_group(id) {
                    Ok(()) => self.changed(),
                    Err(e) => self.error = e.into(),
                }
                return;
            }
            _ => {
                let (a, b, first, second) = if kind(l) == "frame" {
                    ("ends", "sides", "上下の辺", "左右の辺")
                } else {
                    ("track", "fill", "枠", "中身")
                };
                let mut ops = Copy::take(p, l).paste(p, index + 1);
                for (target, role, name) in [(id, a, first), (p.next_id(Kind::Layer), b, second)] {
                    ops.push(Op::Set(target.at("panel_part"), Value::Text(role.into())));
                    ops.push(Op::Set(target.at("name"), Value::Text(name.into())));
                }
                ops
            }
        };
        self.apply_ops(ops);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use theo_core::{FIRST, Item, Key as MotionKey};

    // 点と並べた物の一つだけを動かし、別の作品に写して採用しても同じ位置に描く。
    #[test]
    fn named_offset_survives_copy_and_adoption() {
        use theo_core::{Grant, Ink, Line, Origin, drawing::point};
        let renderer = render::Renderer::new().unwrap();
        let pixels = |p: &Project| renderer.frame(p, 0.).unwrap();
        let blank = || Editor::new(Project::new("線と四角".into(), 128, 80).unwrap());
        let mut source = blank();
        let folder = make(source.project(), "row", "枠").remove(0);
        let root = folder.uid();
        let mut line = Layer::screen(
            3,
            FIRST,
            "線".into(),
            Content::Vector(vec![Line {
                id: 1,
                points: vec![point([8., 12.], 6.), point([32., 26.], 6.)],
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
        line.parent = Some(root);
        let rule = LayerId(Kind::Node, 1);
        let mut shape = Layer::screen(4, FIRST, "四角".into(), Content::Shape);
        shape.parent = Some(root);
        shape.values.extend([
            ("pattern".into(), Value::Ref(Some(rule))),
            ("position.x".into(), Value::Number(24.)),
            ("position.y".into(), Value::Number(55.)),
            ("width".into(), Value::Number(12.)),
            ("height".into(), Value::Number(12.)),
            ("color".into(), Value::Color([0., 0., 1., 1.])),
        ]);
        let mut ops = vec![
            Op::Layer(Box::new(folder), 1),
            Op::Layer(Box::new(line), 2),
            Op::Layer(Box::new(shape), 3),
            Op::Create(
                Item::new(rule, Some(FIRST))
                    .with("op", Value::Choice("array".into()))
                    .with("layout", Value::Choice("grid".into()))
                    .with("copies", Value::Number(2.))
                    .with("spacing", Value::Number(48.)),
            ),
        ];
        for (n, owner) in [(2, LayerId(Kind::Layer, 3)), (3, rule)] {
            let id = LayerId(Kind::Node, n);
            ops.push(Op::Create(
                Item::new(id, Some(FIRST))
                    .with("op", Value::Choice("adjust".into()))
                    .with("element", Value::Element(owner, "1".into()))
                    .with("copyName", Value::Text("ずれ".into()))
                    .with("copyValue", Value::Number(18.)),
            ));
            ops.push(Op::Create(
                Item::new(LayerId(Kind::Wire, n), Some(FIRST))
                    .with("from", Value::Address(id.at("copyValue")))
                    .with("to", Value::Address(id.at("shiftX"))),
            ));
        }
        source.manual(ops).unwrap();
        let expected = pixels(source.project());
        let copy = Copy::take(source.project(), source.project().layer(root).unwrap());
        for n in [2, 3] {
            source
                .manual(vec![Op::Set(
                    LayerId(Kind::Node, n).at("copyValue"),
                    Value::Number(0.),
                )])
                .unwrap();
            assert_ne!(pixels(source.project()), expected);
            source.undo();
        }
        let mut dest = blank();
        dest.manual(vec![Op::Create(
            Item::new(rule, Some(FIRST)).with("op", Value::Choice("constant".into())),
        )])
        .unwrap();
        let ops = copy.paste(dest.project(), 1);
        let id = dest.project().next_id(Kind::Variant);
        let selected = (1..=ops.len() as u64).collect();
        let batch = dest.project().batch(Origin::Screen, ops);
        dest.propose(Item::new(id, Some(FIRST)), batch, &Grant::manual())
            .unwrap();
        assert_eq!(
            pixels(&dest.project().variant(id).unwrap().overlay().unwrap()),
            expected
        );
        dest.accept(id, selected, String::new(), &Grant::manual())
            .unwrap();
        assert_eq!(pixels(dest.project()), expected);
        dest.undo();
        assert_eq!(pixels(dest.project()), pixels(blank().project()));
    }

    #[test]
    fn copy_and_variant_on_another_canvas_leave_the_first_one_alone() {
        use theo_core::{Grant, Origin};
        let renderer = render::Renderer::new().unwrap();
        let mut e = Editor::new(Project::new("二枚".into(), 96, 64).unwrap());
        let mut shape = Layer::screen(2, FIRST, "四角".into(), Content::Shape);
        for (k, v) in [
            ("position.x", 30.),
            ("position.y", 30.),
            ("width", 20.),
            ("height", 20.),
        ] {
            shape.values.insert(k.into(), Value::Number(v));
        }
        e.manual(vec![Op::Layer(Box::new(shape), 1)]).unwrap();
        let first = renderer.frame(e.project(), 0.).unwrap();
        let copy = Copy::take(
            e.project(),
            e.project().layer(LayerId(Kind::Layer, 2)).unwrap(),
        );
        let second = e.add_stage(false, vec![]).unwrap();
        let blank = renderer.frame(e.project(), 0.).unwrap();
        let pasted = e.project().next_id(Kind::Layer);
        e.manual(copy.paste(e.project(), 1)).unwrap();
        assert_eq!(e.project().layer(pasted).unwrap().stage, second);
        assert!(renderer.frame(e.project(), 0.).unwrap() == first);
        assert!(first != blank);
        let ops = vec![Op::Set(pasted.at("position.x"), Value::Number(60.))];
        let id = e.project().next_id(Kind::Variant);
        let batch = e.project().batch(Origin::Screen, ops);
        e.propose(Item::new(id, Some(second)), batch, &Grant::manual())
            .unwrap();
        e.switch_stage(FIRST, vec![]).unwrap();
        assert!(renderer.frame(e.project(), 0.).unwrap() == first);
        e.switch_stage(second, vec![]).unwrap();
        e.accept(id, [1].into(), String::new(), &Grant::manual())
            .unwrap();
        assert!(renderer.frame(e.project(), 0.).unwrap() != first);
        e.switch_stage(FIRST, vec![]).unwrap();
        assert!(renderer.frame(e.project(), 0.).unwrap() == first);
    }

    #[test]
    fn pasted_counter_keeps_padding_unit_and_calculation() {
        let mut e = Editor::new(Project::new("得点".into(), 320, 180).unwrap());
        let mut counter = make(e.project(), "number", "数字").remove(0);
        counter.values.extend([
            ("panel_prefix".into(), Value::Text("計".into())),
            ("panel_digits".into(), Value::Int(3)),
            ("panel_unit".into(), Value::Text("点".into())),
            ("panel_suffix".into(), Value::Text("！".into())),
        ]);
        let id = counter.uid();
        let node = e.project().next_id(Kind::Node);
        let wire = e.project().next_id(Kind::Wire);
        e.manual(vec![
            Op::Layer(Box::new(counter), 1),
            Op::Create(
                Item::new(node, Some(FIRST))
                    .with("op", Value::Choice("constant".into()))
                    .with("input", Value::Number(7.)),
            ),
            Op::Create(
                Item::new(wire, Some(FIRST))
                    .with("from", Value::Address(node.at("out")))
                    .with("to", Value::Address(id.at("panel_value"))),
            ),
        ])
        .unwrap();
        let copy = Copy::take(e.project(), e.project().layer(id).unwrap());
        let pasted = e.project().next_id(Kind::Layer);
        e.manual(copy.paste(e.project(), 2)).unwrap();
        let mut cache = theo_core::Cache::default();
        let f = theo_core::evaluate(e.project(), FIRST, 0.0.into(), &mut cache).unwrap();
        let mut values = e.project().layer(pasted).unwrap().values.clone();
        values.insert(
            "panel_value".into(),
            f.values[&pasted.at("panel_value")].value.clone(),
        );
        assert_eq!(render::lettering::panel_number(&values), "計007点！");
    }

    #[test]
    fn pasted_meter_follows_the_same_keys_then_can_be_edited_separately() {
        let mut e = Editor::new(Project::new("残り".into(), 160, 90).unwrap());
        let meter = make(e.project(), "bar", "棒ゲージ").remove(0);
        let a = meter.uid().at("panel_value");
        e.manual(vec![
            Op::Layer(Box::new(meter), 1),
            Op::PutKey(MotionKey::new(0, a.clone(), 0.0.into(), Value::Number(80.))),
            Op::PutKey(MotionKey::new(0, a.clone(), 1.0.into(), Value::Number(20.))),
        ])
        .unwrap();
        let copy = Copy::take(e.project(), e.project().layer(a.0).unwrap());
        let b = e.project().next_id(Kind::Layer).at("panel_value");
        e.manual(copy.paste(e.project(), 2)).unwrap();
        let sample =
            |e: &Editor, addr: &theo_core::Addr| e.project().animated_at(addr, 0.5.into()).unwrap();
        assert_eq!(sample(&e, &b), Value::Number(50.));
        e.manual(vec![Op::PutKey(MotionKey::new(
            0,
            b.clone(),
            0.5.into(),
            Value::Number(10.),
        ))])
        .unwrap();
        assert_eq!(sample(&e, &a), Value::Number(50.));
        assert_eq!(sample(&e, &b), Value::Number(10.));
    }
}
