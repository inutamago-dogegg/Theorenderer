use super::*;
fn swatch(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

impl Doc {
    pub(super) fn pane_menu(&mut self, ui: &mut Ui) {
        ui.menu_button("画面の並び", |ui| {
            for t in Tab::panes() {
                let mut shown = self.shown_panes.contains(&t);
                if ui.checkbox(&mut shown, t.name()).clicked() {
                    if shown {
                        self.show_pane(t);
                    } else {
                        self.pane_change = Some(panes::Change::Hide(t));
                    }
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("最初の並びに戻す").clicked() {
                self.pane_change = Some(panes::Change::Reset);
                ui.close();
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
                self.state.drawing.also_selected.clear();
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
        if self.editor.selection.is_some() && ui.button("選択解除").clicked() {
            self.deselect();
        }
        if !object_selected && !matches!(self.state.drawing.mode, "gradient" | "fill") {
            self.face_controls(ui);
        }
        if !self.editor.project().workspace.brush.erase {
            if !matches!(self.state.drawing.mode, "gradient" | "fill") {
                self.brush_menu(ui);
            }
            if drawing::closes(self.state.drawing.mode) {
                let mut filled = !self.state.drawing.hollow;
                ui.checkbox(&mut filled, "塗り");
                self.state.drawing.hollow = !filled;
            }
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
        if self.state.drawing.mode == "gradient" {
            return;
        }
        if self.state.drawing.mode == "fill" {
            let label = ui.label("色の差");
            let tolerance = self.state.drawing.tolerance.get_or_insert(24);
            ui.add(Slider::new(tolerance, 0..=255))
                .labelled_by(label.id);
            let ws = self.editor.workspace();
            percent(ui, &mut ws.brush.opacity, "塗りの不透明度");
            return;
        }
        let dot = p.layers()[self.selected_index()]
            .dot_size(p.size())
            .is_some()
            && matches!(self.state.drawing.mode, "" | "grid");
        let b = &mut self.editor.workspace().brush;
        let before = (b.diameter, b.opacity);
        // 筆と色のボタンは配置済み。見出しと数値欄を除いた残りを二等分する。
        ui.spacing_mut().slider_width = ((ui.available_width() - 345.) * 0.5).clamp(38., 155.);
        let name = if b.erase {
            "消しゴムの太さ"
        } else {
            "筆の太さ"
        };
        let changed = if dot {
            ui.label("1ドット");
            false
        } else {
            let diameter = ui.label(name);
            let size = tool_slider(
                ui,
                Slider::new(&mut b.diameter, 1.0..=500.)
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
                "筆の不透明度"
            },
        );
        if self.brush_cancelled {
            (b.diameter, b.opacity) = before
        } else if (changed || alpha) && ui.input(|i| i.pointer.primary_down()) {
            self.brush_drag.get_or_insert(before);
        }
    }
}
