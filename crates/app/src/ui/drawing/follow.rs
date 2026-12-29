use super::*;
use render::scene::surface;
use theo_core::Id as Obj;

impl Doc {
    pub(in crate::ui) fn follow_xy(&self, image: Rect, pos: Pos2) -> XY {
        let zoom = image.width() / self.editor.project().size().0 as f32;
        let source = self.state.compare.view.mode().point(image, pos);
        <[f32; 2]>::from((source - image.min) / zoom).map(f64::from)
    }
    pub(in crate::ui) fn follow_at(
        &mut self,
        layer: u64,
        xy: XY,
        grab: Option<XY>,
    ) -> Result<(), String> {
        let p = self.editor.project();
        let uid = Obj(Kind::Layer, layer);
        let l = p.layer(uid)?;
        if l.fixed || l.content == Content::Scene3D {
            return Err("固定していない絵を選んでください。".into());
        }
        let mut cache = theo_core::Cache::default();
        let f = theo_core::evaluate(p, l.stage, p.workspace.time.into(), &mut cache)?;
        let s = surface::scene(p, f).map_err(|_| "立体を読み込めません。")?;
        let (w, h) = p.size();
        let miss = "物の上の点を選んでください。";
        let id = s
            .pick(xy[0] as f32 / w as f32, xy[1] as f32 / h as f32)
            .ok_or(miss)?;
        let pin = surface::pin(&s, f, id, p.size(), xy.map(|x| x as u32)).ok_or(miss)?;
        let view = surface::capture(&s, f, id).ok_or(miss)?;
        let origin = grab.map_or_else(
            || surface::follow::center(p, l),
            |xy| surface::follow::source_point(p, l, xy),
        );
        let ops = [
            ("follow", Value::Ref(Some(id))),
            ("followPoint", pin),
            ("followView", view),
            ("followOrigin", Value::Vec2(origin)),
            ("followFacing", Value::Choice("screen".into())),
            ("followHide", Value::Bool(false)),
            ("followEdge", Value::Bool(false)),
        ]
        .into_iter()
        .map(|(k, v)| Op::Set(uid.at(k), v))
        .collect();
        self.editor.manual(ops)?;
        self.select([uid]);
        self.state.screen = Some("canvas");
        self.changed();
        self.reveal = true;
        self.error.clear();
        Ok(())
    }
    fn unpin_layer(&mut self, uid: Obj) -> Result<(), String> {
        let p = self.editor.project();
        let l = p.layer(uid)?;
        let mut cache = theo_core::Cache::default();
        let f = theo_core::evaluate(p, l.stage, p.workspace.time.into(), &mut cache)?;
        let s = surface::scene(p, f).map_err(|_| "立体を読み込めません。")?;
        let rest = surface::follow::freeze(&s, f, l, p.size())
            .ok_or("物が見える視点で外してください。")?;
        self.editor.manual(vec![
            Op::Set(uid.at("followRest"), rest),
            Op::Set(uid.at("follow"), Value::Ref(None)),
        ])?;
        self.changed();
        self.reveal = true;
        Ok(())
    }
    pub(super) fn follow_menu(&mut self, ui: &mut Ui) -> bool {
        let p = self.editor.project();
        let l = &p.layers()[self.selected_index()];
        let uid = l.uid();
        if l.fixed || l.content == Content::Scene3D {
            return false;
        }
        if l.values.get("follow").and_then(Value::id).is_some() {
            if ui.button("外す").clicked() {
                if let Err(e) = self.unpin_layer(uid) {
                    self.error = e
                }
                ui.close();
                return true;
            }
        } else if p
            .layers_in(l.stage)
            .any(|item| item.content == Content::Scene3D)
            && p.items(Kind::Object).any(|i| i.stage == Some(l.stage))
            && ui.button("物に付ける").clicked()
        {
            self.cancel_mark();
            self.state.screen = Some("canvas");
            self.draw_tool("follow");
            ui.close();
            return true;
        }
        false
    }
    pub(in crate::ui) fn follow_settings(&mut self, ui: &mut Ui) {
        let p = self.editor.project();
        let l = &p.layers()[self.selected_index()];
        if l.values.get("follow").and_then(Value::id).is_none() {
            return;
        }
        let uid = l.uid();
        let mut hide = l.values.get("followHide") == Some(&Value::Bool(true));
        let mut edge = l.values.get("followEdge") == Some(&Value::Bool(true));
        let mode = match l.values.get("followFacing") {
            Some(Value::Choice(m)) => m.as_str(),
            _ => "screen",
        };
        let mut ops = vec![];
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            for (key, title) in [
                ("screen", "画面を向く"),
                ("camera", "視点を向く"),
                ("board", "板"),
            ] {
                if ui.choice(mode == key, title).clicked() && mode != key {
                    ops.push(Op::Set(uid.at("followFacing"), Value::Choice(key.into())));
                    hide = key != "screen";
                    ops.push(Op::Set(uid.at("followHide"), Value::Bool(hide)));
                }
            }
        });
        ui.horizontal(|ui| {
            if ui.checkbox(&mut hide, "物の後ろに隠れる").changed() {
                ops.push(Op::Set(uid.at("followHide"), Value::Bool(hide)));
            }
            ui.menu_button("その他", |ui| {
                ui.label("画面の外");
                for (value, label) in [(false, "消える"), (true, "端に止まる")] {
                    if ui.choice(edge == value, label).clicked() {
                        edge = value;
                        ops.push(Op::Set(uid.at("followEdge"), Value::Bool(value)));
                        ui.close();
                    }
                }
            });
        });
        if !ops.is_empty() {
            self.apply_ops(ops);
        }
    }
}
