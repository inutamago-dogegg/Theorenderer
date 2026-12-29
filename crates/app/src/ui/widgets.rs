use super::*;
use eframe::egui::{
    class::HasClasses as _,
    theme::{DefaultStyle, StyleProvider},
    widget_style::{ButtonStyle, StyleArgs, WidgetState},
};

pub(super) struct Controls;

// スライダーに内蔵された数の欄も同じ地にする。
impl StyleProvider<ButtonStyle> for Controls {
    fn style(&mut self, args: &StyleArgs<'_>) -> ButtonStyle {
        let mut button: ButtonStyle = DefaultStyle.style(args);
        let layout = &mut button.atom_layout;
        layout.min_size = layout.min_size.max(Vec2::splat(24.));
        if args.classes.has_class(&DragValue::CLASS) {
            let v = &args.style.visuals;
            layout.frame.fill = v.extreme_bg_color;
            if args.state == WidgetState::Hovered {
                layout.frame.stroke = Stroke::new(1., v.widgets.inactive.fg_stroke.color);
            }
        }
        button
    }
}

pub(super) fn theme(v: &mut Visuals) {
    let dark = v.dark_mode;
    let gray = |light, night| Color32::from_gray(if dark { night } else { light });
    let ink = gray(25, 252);
    v.override_text_color = None;
    v.button_frame = true;
    v.disabled_alpha = 0.60;
    v.weak_text_color = Some(gray(66, 205));
    v.widgets.noninteractive.fg_stroke.color = gray(54, 222);
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.hovered.weak_bg_fill = gray(182, 82);
    v.widgets.active.weak_bg_fill = gray(177, 82);
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.active.bg_stroke = Stroke::new(2., ink);
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.fg_stroke.color = ink;
        w.corner_radius = CornerRadius::same(2);
        w.expansion = 0.;
    }
    v.selection.bg_fill = gray(65, 67);
    v.selection.stroke = Stroke::new(1., Color32::WHITE);
    v.extreme_bg_color = gray(251, 79);
}

pub(super) fn dark(ui: &mut Ui) {
    let mut v = Visuals::dark();
    theme(&mut v);
    *ui.visuals_mut() = v;
}

// 設定やレイヤーと同じ地、文字、左右の余白。中身だけをスクロールする。
pub(super) fn overlay_pane(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    overlay_content(ui, title, true, body);
}

pub(super) fn overlay_content(
    ui: &mut Ui,
    title: &str,
    show_title: bool,
    body: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.add_space(TAB_PAD);
        if show_title {
            ui.label(title);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let name = format!("「{title}」を閉じる");
            let close = ui.add_sized([24., 24.], Button::new("×"));
            close.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
            if close.on_hover_text(name).clicked() {
                ui.close_kind(UiKind::Window);
            }
        });
    });
    ui.separator();
    ScrollArea::vertical().show(ui, |ui| {
        Frame::new().inner_margin(8).show(ui, body);
    });
}

const PRIMARY: Color32 = Color32::from_gray(68);

pub(super) fn primary_button(name: &str) -> Button<'_> {
    Button::new(RichText::new(name).color(Color32::WHITE))
        .frame(true)
        .fill(PRIMARY)
}

pub(super) fn number<'a>(name: impl Into<String>, value: DragValue<'a>) -> impl Widget + 'a {
    let name = name.into();
    move |ui: &mut Ui| {
        let r = ui.add(value);
        ui.ctx().accesskit_node_builder(r.id, |n| n.set_label(name));
        if r.has_focus() {
            ui.painter().rect_stroke(
                r.rect,
                2,
                ui.visuals().widgets.active.bg_stroke,
                StrokeKind::Inside,
            );
            r
        } else {
            r.on_hover_cursor(CursorIcon::ResizeHorizontal)
        }
    }
}

pub(super) fn name_width(ui: &Ui) -> f32 {
    (ui.available_width() * 0.38).min(84.)
}

// 名前が長いときは左列だけを折り返し、値の続きも右列に置く。
pub(super) fn setting<R>(ui: &mut Ui, name: &str, body: impl FnOnce(&mut Ui, Response) -> R) -> R {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        let width = name_width(ui);
        let label = ui
            .allocate_ui_with_layout(vec2(width, 21.), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                ui.add(Label::new(name).wrap().sense(Sense::click()))
            })
            .inner;
        ui.horizontal_wrapped(|ui| body(ui, label)).inner
    })
    .inner
}

pub(super) fn slider<T: emath::Numeric>(
    ui: &mut Ui,
    name: &str,
    value: &mut T,
    range: std::ops::RangeInclusive<T>,
    suffix: &str,
) -> Response {
    setting(ui, name, |ui, label| {
        let speed = (range.end().to_f64() - range.start().to_f64()) / 200.;
        let number = ui.add(number(
            name,
            DragValue::new(value)
                .range(range.clone())
                .speed(speed)
                .suffix(suffix),
        ));
        ui.spacing_mut().slider_width = ui.available_width().clamp(24., 110.);
        let rail = ui
            .add(Slider::new(value, range).show_value(false))
            .labelled_by(label.id);
        number.union(rail)
    })
}

pub(super) fn toggle(ui: &mut Ui, name: &str, value: &mut bool) -> Response {
    setting(ui, name, |ui, label| {
        let mut r = ui.add(Checkbox::without_text(value)).labelled_by(label.id);
        if label.clicked() {
            *value = !*value;
            r.mark_changed();
        }
        r
    })
}

pub(super) trait Choices {
    fn choice<'a>(&mut self, selected: bool, text: impl IntoAtoms<'a>) -> Response;
    fn choose<'a, T: PartialEq>(
        &mut self,
        current: &mut T,
        value: T,
        text: impl IntoAtoms<'a>,
    ) -> Response;
}

impl Choices for Ui {
    fn choice<'a>(&mut self, selected: bool, text: impl IntoAtoms<'a>) -> Response {
        let r = self.add(Button::selectable(selected, text).corner_radius(0));
        let border = Stroke::new(1., self.visuals().weak_text_color());
        let rect = r.rect;
        // 同じ行の直前の選択肢とだけ枠をつなぐ。折り返したら新しい枠にする。
        let key = self.unique_id().with("choice-row");
        let pass = self.ctx().cumulative_pass_nr();
        let previous = self.data_mut(|d| {
            let last = d.get_temp::<(u64, Rect)>(key);
            d.insert_temp(key, (pass, rect));
            last
        });
        let mut outline = rect;
        if let Some((last, prev)) = previous
            && last == pass
            && (prev.top() - rect.top()).abs() < 0.5
            && (prev.bottom() - rect.bottom()).abs() < 0.5
            && (0.0..=self.spacing().item_spacing.x + 0.5).contains(&(rect.left() - prev.right()))
        {
            outline.min.x = prev.right() - 1.;
        }
        self.painter()
            .rect_stroke(outline, 0, border, StrokeKind::Inside);
        if r.has_focus() {
            let ink = if selected {
                Color32::WHITE
            } else {
                self.visuals().widgets.active.fg_stroke.color
            };
            self.painter().rect_stroke(
                rect.shrink(1.),
                0,
                Stroke::new(2., ink),
                StrokeKind::Inside,
            );
        }
        r
    }

    fn choose<'a, T: PartialEq>(
        &mut self,
        current: &mut T,
        value: T,
        text: impl IntoAtoms<'a>,
    ) -> Response {
        let mut r = self.choice(*current == value, text);
        if r.clicked() && *current != value {
            *current = value;
            r.mark_changed();
        }
        r
    }
}

#[cfg(test)]
#[test]
fn distinguish_values_actions_and_choices_on_both_surfaces() {
    use egui_kittest::{Harness, kittest::Queryable};

    fn readable(fg: Color32, bg: Color32) {
        contrast(fg, bg, 4.5);
    }
    // 押せない物は、読めて、押せる物より薄い。
    fn contrast(fg: Color32, bg: Color32, least: f32) {
        fn luminance(c: Color32) -> f32 {
            let [r, g, b, _] = Rgba::from(c).to_array();
            0.2126 * r + 0.7152 * g + 0.0722 * b
        }
        let a = luminance(fg);
        let b = luminance(bg);
        assert!(
            (a.max(b) + 0.05) / (a.min(b) + 0.05) >= least,
            "{fg:?} / {bg:?}"
        );
    }
    let state =
        egui_kittest::wgpu::create_render_state(setup(), egui_wgpu::RendererOptions::PREDICTABLE);
    let mut h = Harness::builder()
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            state.clone(),
        ))
        .with_size(vec2(480., 148.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui(|ui| {
            for night in [false, true] {
                Frame::new()
                    .fill(if night { DARK } else { PANEL })
                    .inner_margin(6)
                    .show(ui, |ui| {
                        if night {
                            dark(ui);
                        }

                        let v = ui.visuals();
                        let surface = if night { DARK } else { PANEL };
                        let ink = v.widgets.inactive.fg_stroke.color;
                        readable(v.widgets.noninteractive.fg_stroke.color, surface);
                        readable(v.weak_text_color(), surface);
                        readable(ink, surface);
                        readable(ink, v.extreme_bg_color);
                        readable(
                            v.widgets.hovered.fg_stroke.color,
                            v.widgets.hovered.weak_bg_fill,
                        );
                        readable(v.selection.stroke.color, v.selection.bg_fill);
                        readable(Color32::WHITE, PRIMARY);
                        let off = surface.lerp_to_gamma(PRIMARY, v.disabled_alpha);
                        contrast(off.lerp_to_gamma(Color32::WHITE, v.disabled_alpha), off, 2.);
                        contrast(surface.lerp_to_gamma(ink, v.disabled_alpha), surface, 3.);
                        ui.set_min_width(440.);
                        ui.horizontal(|ui| {
                            ui.label("並べ方");
                            for name in ["曲線", "格子", "円"] {
                                let r = ui.choice(name == "格子", name);
                                assert!(r.rect.width() >= 24. && r.rect.height() >= 24.);
                            }
                            ui.label("数");
                            let mut count = 7;
                            let r = ui.add(number("並べる数", DragValue::new(&mut count)));
                            assert!(r.rect.width() >= 24. && r.rect.height() >= 24.);
                        });
                        ui.horizontal(|ui| {
                            let _ = ui.button("先頭に追加");
                            ui.add_enabled(false, Button::new("末尾を減らす"));
                            ui.add(primary_button("書き出す"));
                            ui.add_enabled(false, primary_button("書き出す"));
                        });
                    });
            }
        });
    h.hover_at(pos2(1., 1.));
    h.run();
    assert_eq!(h.query_all_by_label("並べる数").count(), 2);
    state
        .device
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui");
    fs::create_dir_all(&out).unwrap();
    h.render().unwrap().save(out.join("controls.png")).unwrap();
}
