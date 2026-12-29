use super::*;
use render::scene::surface;
use theo_core::{Id as Obj, Item};

fn channel(p: &Project) -> Option<&'static str> {
    let layer = Obj(Kind::Layer, p.workspace.selected);
    let item = p.items(Kind::Paint).find(|i| {
        i.link("layer") == Some(layer)
            && i.values.contains_key("view")
            && !i.values.contains_key("faceLines")
            && !i.values.contains_key("pin")
    })?;
    Some(match item.values.get("channel") {
        Some(Value::Choice(c)) if c == "roughness" => "roughness",
        Some(Value::Choice(c)) if c == "normal" => "normal",
        Some(Value::Choice(c)) if c == "emission" => "emission",
        _ => "base",
    })
}

const DETAILS: [(&str, bool); 2] = [("錆を描く", false), ("番号を描く", true)];
const TOOLS: [(&str, &str); 2] = [("surface", "立体に描く"), ("pin", "目印を置く")];
const REATTACH: &str = "付け直す";
impl Doc {
    pub(in crate::ui) fn part_choices(&self, out: &mut commands::Choices) {
        let p = self.displayed();
        let layer = &p.layers()[self.displayed_index()];
        let base = geo::base(p, layer);
        if self.can_reattach() {
            out.selected(REATTACH, "立体に描いた絵 reattach", |d| {
                d.start_part_drawing("reattach")
            });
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
        self.finish_field_change();
        // 描く間は、立体の設定ではなく筆の太さと色を出す。
        if matches!(mode, "surface" | "") {
            let chosen = std::mem::take(&mut self.state.selection);
            if !chosen.is_empty() {
                self.state.scene.previous = chosen;
            }
        }
        self.state.screen = Some("canvas");
        self.draw_tool(mode);
        if mode == "surface" {
            self.state.drawing.surface.enabled = false;
            self.state.drawing.channel = "base";
            self.show_pane(doc::Tab::Settings);
        }
    }
    fn surface_channel(&self) -> Option<&'static str> {
        let pen = &self.state.drawing;
        if pen.mode == "surface" {
            return Some(pen.channel);
        }
        let p = self.editor.project();
        (pen.mode.is_empty() && !p.workspace.brush.erase)
            .then(|| channel(p))
            .flatten()
    }
    /// 選んだ行が、立体の表面に描く絵かどうか。
    pub(in crate::ui) fn painting_surface(&self) -> bool {
        self.screen_id() == "canvas"
            && self.state.drawing.mode.is_empty()
            && channel(self.editor.project()).is_some()
    }
    /// つやとへこみは筆の色を使わない。
    pub(in crate::ui) fn painting_height(&self) -> bool {
        self.screen_id() == "canvas"
            && matches!(self.surface_channel(), Some("roughness" | "normal"))
    }
    pub(in crate::ui) fn material_settings(&mut self, ui: &mut Ui) {
        if self.screen_id() != "canvas" {
            return;
        }
        let Some(current) = self.surface_channel() else {
            return;
        };
        let pen = &mut self.state.drawing;
        let mut next = current;
        crate::ui::widgets::setting(ui, "描く先", |ui, _| {
            ui.spacing_mut().item_spacing.x = 0.;
            for (value, name) in [
                ("base", "色"),
                ("roughness", "つや"),
                ("emission", "光"),
                ("normal", "へこみ"),
            ] {
                ui.choose(&mut next, value, name);
            }
        });
        if matches!(next, "roughness" | "normal") {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.;
                if next == "roughness" {
                    ui.choose(&mut pen.matte, false, "つやを出す");
                    ui.choose(&mut pen.matte, true, "つやを消す");
                } else {
                    ui.choose(&mut pen.raised, false, "へこませる");
                    ui.choose(&mut pen.raised, true, "盛り上げる");
                }
            });
        }
        if next != current {
            pen.channel = next;
            pen.surface.enabled = false;
            // 暗い色の光は絵に出ない。描けば見える色で始め、離れたら元の色に戻す。
            let ink = &mut self.editor.workspace().brush.color;
            if next == "emission" && ink.iter().all(|v| *v < 128) {
                const GLOW: [u8; 3] = [255, 214, 140];
                pen.lit = Some((*ink, GLOW));
                *ink = GLOW;
            } else if let Some((before, glow)) = pen.lit.take()
                && *ink == glow
            {
                *ink = before;
            }
            self.draw_tool("surface");
        }
    }

    pub(in crate::ui) fn begin_surface_brush(
        &mut self,
        point: [f32; 2],
        pressure: Option<f32>,
    ) -> Result<(), &'static str> {
        let p = self.editor.project();
        let pen = &mut self.state.drawing;
        let first = pen.new_surface.take() == Some(p.workspace.selected);
        if !first && p.items(Kind::Paint).next().is_none() {
            return self.editor.begin_pressure(point, pressure);
        }
        let gray = match channel(p) {
            Some("roughness") => Some(pen.matte),
            Some("normal") => Some(pen.raised),
            _ => None,
        };
        self.editor.begin_surface(point, pressure, gray, first)
    }

    pub(super) fn part_add(&mut self, ui: &mut Ui) {
        let p = self.displayed();
        let layer = &p.layers()[self.displayed_index()];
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
                if ui.choice(self.state.drawing.mode == mode, label).clicked() {
                    self.start_part_drawing(mode);
                    ui.close();
                }
            }
        }
    }
    fn can_reattach(&self) -> bool {
        let p = self.displayed();
        let l = &p.layers()[self.displayed_index()];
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
        let l = &p.layers()[self.displayed_index()];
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
                    if ui.choice(*obj == target, label).clicked() {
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
                        if ui.checkbox(&mut spill, "部品の外にも描く").changed() {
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
                let target = if mode == "surface" {
                    self.state.drawing.channel
                } else {
                    channel(p).unwrap_or("base")
                };
                let name = match target {
                    "roughness" => "立体のつや",
                    "emission" => "立体の光",
                    "normal" => "立体のへこみ",
                    _ => "立体への加筆",
                };
                item = item.with("channel", Value::Choice(target.into()));
                (name, Content::Raster)
            };
            ops.push(Op::Layer(
                Box::new(Layer::screen(layer.1, stage, name.into(), content)),
                p.layers().len(),
            ));
            ops.push(Op::Create(item));
        }
        let created = !mark && old.is_none();
        self.editor.manual(ops)?;
        if created {
            self.state.drawing.new_surface = Some(self.editor.project().workspace.selected);
        }
        self.error.clear();
        self.changed();
        self.tool(Key::B);
        self.reveal = true;
        Ok(())
    }
}
