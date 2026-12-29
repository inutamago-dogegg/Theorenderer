use super::*;
fn swatch(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

impl Doc {
    pub(super) fn pane_menu(&mut self, ui: &mut Ui) {
        ui.menu_button("表示", |ui| {
            for t in Tab::panes() {
                let label = t.show_label();
                if ui.button(label).clicked() {
                    self.show_pane(t);
                    ui.close();
                }
            }
        });
    }
    pub(super) fn controls(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.x = ui.spacing().item_spacing.x.min(5.);
        let object_selected = self
            .state
            .selection
            .iter()
            .any(|id| id.0 != theo_core::Kind::Layer);
        if object_selected {
            if self.screen_id() == "nodes"
                || !self
                    .state
                    .drawing
                    .surface
                    .object
                    .is_some_and(|id| self.state.selection.as_slice() == [id])
            {
                return;
            }
            self.face_controls(ui);
            if !self.state.drawing.surface.enabled {
                return;
            }
        }
        if self.editing_line() && self.state.drawing.mode != "囲む" {
            self.line_controls(ui);
            if ui.button("選択を解除").clicked() {
                self.state.drawing.selected = None;
                self.show_pane(Tab::Settings);
            }
            return;
        }
        if self.hand
            || matches!(
                self.state.drawing.mode,
                "文字" | "選択" | "囲む" | "sample_color"
            )
        {
            return;
        }
        ui.separator();
        if !object_selected {
            self.face_controls(ui);
        }
        if !self.editor.project().workspace.brush.erase {
            self.brush_menu(ui);
            let brush = &self.editor.project().workspace.brush;
            let hit = ui.add_sized(
                [39., 26.],
                Button::new("")
                    .fill(swatch(brush.color))
                    .stroke(Stroke::new(1., Color32::GRAY)),
            );
            hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, "色を選ぶ"));
            if hit.on_hover_text("色を選ぶ").clicked() {
                self.open_color();
            }
        }
        let p = self.editor.project();
        let dot = p.layers()[self.selected_index()]
            .dot_size(p.size())
            .is_some()
            && matches!(self.state.drawing.mode, "" | "grid");
        let surface = &self.state.drawing.surface;
        let max_width = if surface.object.is_some()
            && surface.enabled
            && self.state.drawing.mode.is_empty()
            && !p.workspace.brush.erase
        {
            256.
        } else {
            500.
        };
        let b = &mut self.editor.workspace().brush;
        let before = (b.diameter, b.opacity);
        // 筆と色のボタンは配置済み。見出しと数値欄を除いた残りを二等分する。
        ui.spacing_mut().slider_width = ((ui.available_width() - 345.) * 0.5).clamp(38., 155.);
        let name = if b.erase {
            "消しゴムの太さ"
        } else {
            "ブラシの太さ"
        };
        let changed = if dot {
            ui.label("1ドット");
            false
        } else {
            let diameter = ui.label(name);
            let size = tool_slider(
                ui,
                Slider::new(&mut b.diameter, 1.0..=max_width)
                    .logarithmic(true)
                    .suffix(" px"),
            )
            .labelled_by(diameter.id);
            #[cfg(feature = "replay")]
            replay::mark(name, &size);
            let changed = size.changed();
            size.on_hover_text("細くする [　太くする ]");
            changed
        };
        let alpha = percent(
            ui,
            &mut b.opacity,
            if b.erase {
                "消しゴムの不透明度"
            } else {
                "ブラシの不透明度"
            },
        );
        if self.brush_cancelled {
            (b.diameter, b.opacity) = before
        } else if (changed || alpha) && ui.input(|i| i.pointer.primary_down()) {
            self.brush_drag.get_or_insert(before);
        }
    }
}
