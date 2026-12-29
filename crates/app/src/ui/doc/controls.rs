use super::*;
use eframe::egui::ecolor::{hsv_from_rgb, rgb_from_hsv};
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
        if self.editing_line() && self.state.drawing.mode != "囲む" {
            if ui.button("次の線の色と太さ").clicked() {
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
        if !self.editor.project().workspace.brush.erase {
            self.brush_menu(ui);
            let color = ui.button("色相環");
            let edge = ui.ctx().content_rect().right();
            Popup::menu(&color)
                .at_position(pos2(edge - 234., color.rect.bottom() + 8.))
                .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    self.close_brush_menu();
                    let ws = self.editor.workspace();
                    let count = ws.palette.len();
                    drawing::wheel(ui, ws, &mut self.hue);
                    if ws.palette.len() != count {
                        self.flush(None);
                    }
                });
        }
        let brush = &self.editor.project().workspace.brush;
        if !brush.erase {
            let (sample, _) = ui.allocate_exact_size(vec2(46., 24.), Sense::hover());
            let y = sample.center().y;
            let color = swatch(brush.color).gamma_multiply(f32::from(brush.opacity) / 255.);
            ui.painter().line_segment(
                [pos2(sample.left() + 8., y), pos2(sample.right() - 8., y)],
                Stroke::new(brush.diameter.clamp(1., 16.), color),
            );
            let hit = ui.add_sized(
                [39., 26.],
                Button::new("")
                    .fill(swatch(brush.color))
                    .stroke(Stroke::new(1., Color32::GRAY)),
            );
            hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, "色を選ぶ"));
            if hit.on_hover_text("色を選ぶ").clicked() {
                self.show_pane(Tab::Settings);
            }
        }
        let p = self.editor.project();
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
            "ブラシの太さ"
        };
        let changed = if dot {
            ui.label("1ドット");
            false
        } else {
            let diameter = ui.label(name);
            let size = tool_slider(
                ui,
                Slider::new(&mut b.diameter, 1.0..=500.0)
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
fn gradient(ui: &Ui, r: Rect, colors: [Color32; 4]) {
    let mut mesh = Mesh::default();
    for (p, c) in [
        r.left_top(),
        r.right_top(),
        r.left_bottom(),
        r.right_bottom(),
    ]
    .into_iter()
    .zip(colors)
    {
        mesh.colored_vertex(p, c);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    ui.painter().add(mesh);
}
pub(super) fn plane(ui: &mut Ui, rgb: &mut [u8; 3], hue: &mut f32) {
    let (h0, mut sat, mut value) = hsv_from_rgb(rgb.map(|v| v as f32 / 255.));
    if sat > 0. && value > 0. {
        *hue = h0;
    }
    let height = (ui.available_height()
        - if ui.available_height() < 230. {
            103.
        } else {
            151.
        })
    .clamp(52., 188.);
    let w = ui.available_width().max(36.);
    let (r, hit) = ui.allocate_exact_size(vec2(w, height), Sense::click_and_drag());
    hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, "色の鮮やかさと明るさ"));
    let (bar, h) = ui.allocate_exact_size(vec2(w, 13.), Sense::click_and_drag());
    h.widget_info(|| WidgetInfo::labeled(Role::Button, true, "色相"));
    let mut changed = false;
    if (h.clicked() || h.is_pointer_button_down_on())
        && let Some(p) = h.interact_pointer_pos()
    {
        *hue = ((p.x - bar.left()) / w).clamp(0., 0.99999);
        if sat == 0. || value == 0. {
            sat = 1.;
            value = 1.;
        }
        changed = true;
    }
    if (hit.clicked() || hit.is_pointer_button_down_on())
        && let Some(p) = hit.interact_pointer_pos()
    {
        sat = ((p.x - r.left()) / w).clamp(0., 1.);
        value = (1. - (p.y - r.top()) / height).clamp(0., 1.);
        changed = true;
    }
    let to_rgb = |h, s, v| rgb_from_hsv((h, s, v)).map(|x| (x * 255.).round() as u8);
    if changed {
        *rgb = to_rgb(*hue, sat, value);
    }
    let color = |h| swatch(to_rgb(h, 1., 1.));
    for i in 0..6 {
        let a = i as f32 / 6.;
        let b = (i + 1) as f32 / 6.;
        let rect = Rect::from_x_y_ranges(
            lerp(bar.x_range(), a)..=lerp(bar.x_range(), b),
            bar.y_range(),
        );
        gradient(ui, rect, [color(a), color(b), color(a), color(b)]);
    }
    gradient(
        ui,
        r,
        [Color32::WHITE, color(*hue), Color32::WHITE, color(*hue)],
    );
    gradient(
        ui,
        r,
        [
            Color32::TRANSPARENT,
            Color32::TRANSPARENT,
            Color32::BLACK,
            Color32::BLACK,
        ],
    );
    let p = r.min + vec2(sat * w, (1. - value) * height);
    let x = bar.left() + *hue * w;
    for (width, c) in [(3., Color32::BLACK), (1.5, Color32::WHITE)] {
        ui.painter().circle_stroke(p, 4., Stroke::new(width, c));
        ui.painter().vline(x, bar.y_range(), Stroke::new(width, c));
    }
}
