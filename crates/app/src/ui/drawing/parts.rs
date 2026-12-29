use super::*;
use render::scene::surface;
use theo_core::{Id as Obj, Item};

const DETAILS: [(&str, bool); 2] = [("錆を描く", false), ("番号を描く", true)];
const TOOLS: [(&str, &str); 2] = [("surface", "立体に描く"), ("pin", "目印を置く")];
const REATTACH: &str = "付け直す";
impl Doc {
    pub(in crate::ui) fn part_choices(&self, out: &mut commands::Choices) {
        let p = self.displayed();
        let layer = &p.layers()[self.selected_index()];
        let base = geo::base(p, layer);
        if self.can_reattach() {
            out.selected(REATTACH, "reattach", |d| d.start_part_drawing("reattach"));
        }
        if p.layers_in(layer.stage)
            .any(|l| l.content == Content::Scene3D)
        {
            for (mode, label) in TOOLS {
                out.run(label, mode, move |d| d.start_part_drawing(mode));
            }
        }
        let mut parts = vec![];
        for l in p
            .layers_in(layer.stage)
            .filter(|l| l.values.contains_key("mechanism"))
        {
            let id = l.uid();
            parts.push(id);
            out.run(&format!("部品　{}", l.name), "part", move |d| {
                d.editor.workspace().selected = id.1;
                d.reveal = true;
            });
        }
        if base.values.contains_key("mechanism") {
            let target = base.uid();
            for (name, vector) in DETAILS {
                out.selected(name, "部品", move |d| d.add_detail(target, vector));
            }
            out.edit("開度", "部品 かいど opening", move |d, ui, focus| {
                let Ok(base) = d.displayed().layer(target) else {
                    return;
                };
                let mut v = base
                    .values
                    .get("opening")
                    .and_then(|v| v.number().ok())
                    .unwrap_or(0.);
                ui.label("開度");
                let r = ui.add(
                    DragValue::new(&mut v)
                        .range(0.0..=100.)
                        .suffix("%")
                        .update_while_editing(false),
                );
                if focus {
                    r.request_focus()
                }
                if r.changed() {
                    d.apply_ops(
                        parts
                            .iter()
                            .map(|id| Op::Set(id.at("opening"), Value::Number(v)))
                            .collect(),
                    );
                }
            });
            if layer.uid() != target {
                let id = layer.uid();
                let spill = layer.values.get("spill") == Some(&Value::Bool(true));
                out.selected("はみ出し可", "部品 spill", move |d| {
                    d.apply_ops(vec![Op::Set(id.at("spill"), Value::Bool(!spill))])
                });
            }
        }
    }

    fn start_part_drawing(&mut self, mode: &'static str) {
        self.cancel_mark();
        self.state.screen = Some("canvas");
        self.draw_tool(mode);
    }
    pub(super) fn part_add(&mut self, ui: &mut Ui) {
        let p = self.displayed();
        let layer = &p.layers()[self.selected_index()];
        let base = geo::base(p, layer);
        let scene = p
            .layers_in(layer.stage)
            .any(|l| l.content == Content::Scene3D);
        if base.values.contains_key("mechanism") {
            let target = base.uid();
            for (name, vector) in DETAILS {
                if ui.button(name).clicked() {
                    self.add_detail(target, vector);
                    ui.close();
                }
            }
        }
        if scene {
            for (mode, label) in TOOLS {
                if ui
                    .selectable_label(self.state.drawing.mode == mode, label)
                    .clicked()
                {
                    self.start_part_drawing(mode);
                    ui.close();
                }
            }
        }
    }
    fn can_reattach(&self) -> bool {
        let p = self.displayed();
        let l = &p.layers()[self.selected_index()];
        let attached = p
            .items(Kind::Paint)
            .any(|i| i.link("layer") == Some(l.uid()) && i.values.contains_key("view"));
        let scene = p.layers_in(l.stage).any(|l| l.content == Content::Scene3D);
        attached && scene
    }
    pub(in crate::ui) fn reattach_button(&mut self, ui: &mut Ui) {
        if self.can_reattach() && ui.button(REATTACH).clicked() {
            self.start_part_drawing("reattach");
            ui.close();
        }
    }
    pub(in crate::ui) fn part_settings(&mut self, ui: &mut Ui) {
        let p = self.displayed();
        let l = &p.layers()[self.selected_index()];
        let base = geo::base(p, l);
        let id = l.uid();
        let target = base.uid();
        let detail = (target != id).then(|| l.name.clone());
        let stage = l.stage;
        let parts: Vec<_> = p
            .layers_in(stage)
            .filter(|l| l.values.contains_key("mechanism"))
            .map(|l| (l.uid(), l.name.clone()))
            .collect();
        let mut open = base
            .values
            .get("opening")
            .and_then(|x| x.number().ok())
            .unwrap_or(0.);
        let mut spill = l.values.get("spill") == Some(&Value::Bool(true));
        if !parts.is_empty() {
            ui.strong("部品");
            ui.horizontal_wrapped(|ui| {
                for (obj, name) in &parts {
                    let label = if *obj == target {
                        RichText::new(name.as_str()).color(Color32::WHITE)
                    } else {
                        RichText::new(name.as_str())
                    };
                    if ui.selectable_label(*obj == target, label).clicked() {
                        self.editor.workspace().selected = obj.1;
                        self.reveal = true
                    }
                }
            });
            if parts.iter().any(|(obj, _)| *obj == target) {
                let response = ui
                    .horizontal(|ui| {
                        let label = ui.label("開度");
                        ui.spacing_mut().slider_width =
                            (ui.available_width() - 60.).clamp(32., 155.);
                        crate::ui::doc::tool_slider(
                            ui,
                            Slider::new(&mut open, 0.0..=100.).suffix("%"),
                        )
                        .labelled_by(label.id)
                    })
                    .inner;
                if response.changed() && !ui.input(|i| i.key_pressed(Key::Escape)) {
                    let ops = parts
                        .iter()
                        .map(|(obj, _)| Op::Set(obj.at("opening"), Value::Number(open)))
                        .collect();
                    if ui.input(|i| i.pointer.primary_down()) {
                        self.preview_ops(ops)
                    } else {
                        self.cancel_preview();
                        self.apply_ops(ops)
                    }
                }
                if let Some(name) = detail {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(name);
                        if ui.checkbox(&mut spill, "はみ出し可").changed() {
                            self.apply_ops(vec![Op::Set(id.at("spill"), Value::Bool(spill))])
                        }
                    });
                }
            }
        }
    }
    fn add_detail(&mut self, target: Obj, vector: bool) {
        let p = self.editor.project();
        let Ok(base) = p.layer(target) else { return };
        let index = p
            .layers()
            .iter()
            .rposition(|l| geo::base(p, l).uid() == target)
            .unwrap()
            + 1;
        let (name, content) = if vector {
            ("番号", Content::Vector(vec![]))
        } else {
            ("錆", Content::Raster)
        };
        let mut l = Layer::screen(
            p.next_id(Kind::Layer).1,
            base.stage,
            format!("{}の{name}", base.name),
            content,
        );
        l.values
            .insert("part_layer".into(), Value::Ref(Some(target)));
        self.apply_ops(vec![Op::Layer(Box::new(l), index)]);

        self.start_part_drawing("");
        self.reveal = true;
    }
    pub(super) fn attach_point(&mut self, xy: XY) -> Result<(), String> {
        let p = self.editor.project();
        let stage = p.selected_stage();
        let mut cache = theo_core::Cache::default();
        let f = theo_core::evaluate(p, stage, p.workspace.time.into(), &mut cache)?;
        let scene = surface::scene(p, f).map_err(|_| "立体を読み込めません。")?;
        let (w, h) = p.size();
        let id = scene
            .pick(xy[0] as f32 / w as f32, xy[1] as f32 / h as f32)
            .ok_or("立体の面を選び直してください。")?;
        let mut view = surface::capture(&scene, f, id).ok_or("立体の面を選び直してください。")?;
        let mode = self.state.drawing.mode;
        let old = if mode == "reattach" {
            Some(
                p.items(Kind::Paint)
                    .find(|i| {
                        i.link("layer") == Some(Obj(Kind::Layer, p.workspace.selected))
                            && i.values.contains_key("view")
                    })
                    .ok_or("付け直す絵を選んでください。")?,
            )
        } else {
            None
        };
        let mark = mode == "pin" || old.is_some_and(|i| i.values.contains_key("pin"));
        let pin = if mark {
            Some(
                surface::pin(&scene, f, id, p.size(), xy.map(|x| x as u32))
                    .ok_or("目印を置く面を選んでください。")?,
            )
        } else {
            None
        };
        let mut ops = vec![];
        if let Some(old) = old {
            if let Some(Value::Vec2(origin)) = old.values.get("origin") {
                surface::align(&mut view, *origin, xy, p.size());
            }
            ops.extend([
                Op::Set(old.id.at("object"), Value::Ref(Some(id))),
                Op::Set(old.id.at("view"), view),
                Op::Set(old.id.at("placed"), Value::Vec2(xy)),
                Op::Set(old.id.at("detached"), Value::Bool(false)),
            ]);
            if let Some(pin) = pin {
                ops.push(Op::Set(old.id.at("pin"), pin))
            }
        } else {
            let layer = p.next_id(Kind::Layer);
            let mut item = Item::new(p.next_id(Kind::Paint), Some(stage))
                .with("object", Value::Ref(Some(id)))
                .with("layer", Value::Ref(Some(layer)))
                .with("part", Value::Text("surface".into()))
                .with("space", Value::Choice("projection".into()))
                .with("origin", Value::Vec2(xy))
                .with("view", view);
            let (name, content) = if let Some(pin) = pin {
                item = item.with("pin", pin);
                let [x, y] = xy;
                let line = Line {
                    id: 1,
                    points: geo::outline("楕円", [x - 10., y - 10.], [x + 10., y + 10.], 4., 0.),
                    closed: true,
                    style: Default::default(),
                    fill: None,
                    ink: Ink {
                        version: 1,
                        tip: "round".into(),
                        color: [255, 196, 48, 255],
                        image: None,
                        spacing: 1.,
                        pressure: vec![],
                        scatter: 0.,
                        mix: 0.,
                        seed: 0,
                    },
                };
                ("目印", Content::Vector(vec![line]))
            } else {
                ("立体への加筆", Content::Raster)
            };
            ops.push(Op::Layer(
                Box::new(Layer::screen(layer.1, stage, name.into(), content)),
                p.layers().len(),
            ));
            ops.push(Op::Create(item));
        }
        self.editor.manual(ops)?;
        self.error.clear();
        self.changed();
        self.tool(Key::B);
        self.reveal = true;
        Ok(())
    }
}
