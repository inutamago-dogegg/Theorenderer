use super::*;
use eframe::egui::{
    class::HasClasses as _,
    theme::{DefaultStyle, StyleProvider},
    widget_style::{ButtonStyle, CheckboxStyle, StyleArgs, WidgetState},
};

pub(super) struct Controls;

// 色の値は呼び出し側の形式を保ち、表示するときだけ sRGB にする。
pub(super) trait Channel: Copy {
    fn byte(self, alpha: bool) -> u8;
    fn from_byte(v: u8, alpha: bool) -> Self;
}
impl Channel for u8 {
    fn byte(self, _: bool) -> u8 {
        self
    }
    fn from_byte(v: u8, _: bool) -> Self {
        v
    }
}
impl Channel for f32 {
    fn byte(self, alpha: bool) -> u8 {
        if alpha {
            (self * 255.).round() as u8
        } else {
            ecolor::gamma_u8_from_linear_f32(self)
        }
    }
    fn from_byte(v: u8, alpha: bool) -> Self {
        if alpha {
            v as f32 / 255.
        } else {
            ecolor::linear_f32_from_gamma_u8(v)
        }
    }
}

#[derive(Clone)]
struct Picker {
    owner: Id,
    rect: Rect,
    anchor: Rect,
    original: [u8; 4],
    rgb: [u8; 3],
    alpha: u8,
    hue: f32,
    hex: String,
    cancel: bool,
    seen: u64,
}
fn picker_id() -> Id {
    Id::unique("swatch-picker")
}
fn picker(ctx: &Context) -> Option<Picker> {
    ctx.data(|d| d.get_temp(picker_id()))
}
pub(super) fn color_open(ctx: &Context) -> bool {
    picker(ctx).is_some()
}
fn dismiss(ctx: &Context) {
    ctx.data_mut(|d| d.remove::<Picker>(picker_id()));
    ctx.request_repaint();
}
pub(super) fn color_input(ctx: &Context) {
    let Some(mut p) = picker(ctx) else { return };
    let (esc, enter, outside) = ctx.input_mut(|i| {
        (
            i.consume_key(Modifiers::NONE, Key::Escape),
            i.consume_key(Modifiers::NONE, Key::Enter),
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|pos| !p.rect.contains(pos) && !p.anchor.contains(pos)),
        )
    });
    if esc {
        ctx.stop_dragging();
        p.cancel = true;
        ctx.data_mut(|d| d.insert_temp(picker_id(), p));
    } else if enter || outside {
        dismiss(ctx);
    }
}
pub(super) fn before_color(ctx: &Context, d: &mut Doc) {
    if !color_open(ctx)
        && let Some(group) = d.color_group.take()
    {
        group.finish(&mut d.editor, false);
    }
}
pub(super) fn after_color(ctx: &Context, d: &mut Doc) {
    if let Some(p) = picker(ctx) {
        if !p.cancel && p.seen == ctx.cumulative_pass_nr() {
            let editor = &mut d.editor;
            let group = d
                .color_group
                .get_or_insert_with(|| theo_core::EditGroup::begin(editor));
            group.compact(editor);
            return;
        }
        dismiss(ctx);
        if let Some(group) = d.color_group.take()
            && group.finish(&mut d.editor, p.cancel)
        {
            d.changed();
        }
    } else {
        before_color(ctx, d);
    }
}

fn parse_hex(text: &str, alpha: Option<u8>) -> Option<[u8; 4]> {
    let s = text.strip_prefix('#').unwrap_or(text);
    if !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(s, 16).ok()?;
    match s.len() {
        6 => Some(((n << 8) | u32::from(alpha.unwrap_or(255))).to_be_bytes()),
        8 if alpha.is_some() => Some(n.to_be_bytes()),
        _ => None,
    }
}
fn hex_value([r, g, b]: [u8; 3], alpha: Option<u8>) -> String {
    let mut s = format!("{r:02X}{g:02X}{b:02X}");
    if let Some(a) = alpha {
        s.push_str(&format!("{a:02X}"));
    }
    s
}

impl Picker {
    fn show(&mut self, ctx: &Context, alpha: bool) {
        let screen = ctx.content_rect().shrink(3.);
        let a = self.anchor;
        let mut bounds = screen;
        let right = screen.right() - a.right();
        let left = a.left() - screen.left();
        if right.max(left) >= 238.
            || (screen.bottom() - a.bottom()).max(a.top() - screen.top()) < 190.
        {
            if right >= left {
                bounds.min.x = a.right() + 3.;
            } else {
                bounds.max.x = a.left() - 3.;
            }
        } else if screen.bottom() - a.bottom() >= a.top() - screen.top() {
            bounds.min.y = a.bottom() + 3.;
        } else {
            bounds.max.y = a.top() - 3.;
        }
        let size = vec2(
            bounds.width().clamp(60., 232.),
            bounds.height().clamp(64., 320.),
        );
        let x = if bounds.right() <= a.left() {
            bounds.right() - size.x
        } else if bounds.left() >= a.right() {
            bounds.left()
        } else {
            a.left()
        };
        let pos = pos2(
            x.clamp(bounds.left(), (bounds.right() - size.x).max(bounds.left())),
            a.top()
                .clamp(bounds.top(), (bounds.bottom() - size.y).max(bounds.top())),
        );
        let out = Area::new(self.owner.with("picker"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .default_size(size)
            .constrain_to(bounds)
            .show(ctx, |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    let width = size.x - 20.;
                    ui.set_width(width);
                    ScrollArea::both()
                        .max_height(size.y - 20.)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.set_width(width.max(158.));
                            ui.set_max_height(size.y - 20.);
                            let old = (self.rgb, self.alpha);
                            drawing::wheel_rgb(ui, &mut self.rgb, &mut self.hue);
                            // 透明なままでは、選んだ色が絵に出ない。
                            if self.alpha == 0 && self.rgb != old.0 {
                                self.alpha = 255;
                            }
                            let typed = if self.alpha == 0 { 255 } else { self.alpha };
                            if alpha {
                                ui.horizontal(|ui| {
                                    ui.label("不透明度");
                                    ui.add(number("不透明度", DragValue::new(&mut self.alpha)));
                                });
                            }
                            if old != (self.rgb, self.alpha) {
                                self.hex = hex_value(self.rgb, alpha.then_some(self.alpha));
                            }
                            ui.horizontal(|ui| {
                                let label = ui.label("#");
                                let field = ui
                                    .add_sized([110., 24.], TextEdit::singleline(&mut self.hex))
                                    .labelled_by(label.id);
                                ui.ctx().accesskit_node_builder(field.id, |n| {
                                    n.set_label(String::from("色番号"))
                                });
                                if field.changed()
                                    && let Some([r, g, b, a]) =
                                        parse_hex(&self.hex, alpha.then_some(typed))
                                {
                                    self.rgb = [r, g, b];
                                    self.alpha = a;
                                }
                            });
                        });
                });
            });
        self.rect = out.response.rect;
    }
}
// 「間隔 px」のように名前へ添えた単位を、数字の後ろへ回す。
pub(super) fn unit(label: &str) -> (&str, &str) {
    match label.rfind(' ') {
        Some(i) if matches!(&label[i + 1..], "px" | "m" | "秒" | "°" | "%") => label.split_at(i),
        _ => (label, ""),
    }
}
pub(super) fn swatch<T: Channel, const N: usize>(
    ui: &mut Ui,
    name: &str,
    color: &mut [T; N],
) -> Response {
    let mut bytes = [255; 4];
    for (i, v) in color.iter().enumerate() {
        bytes[i] = v.byte(i == 3);
    }
    let [r, g, b, a] = bytes;
    let mut button = ui.add_sized(
        [36., 24.],
        Button::new("").stroke(ui.visuals().widgets.inactive.fg_stroke),
    );
    let sample = button.rect.shrink(3.);
    if a < 255 {
        ui.painter()
            .rect_filled(sample, 2., Color32::from_gray(200));
        ui.painter().rect_filled(
            Rect::from_min_max(sample.min, pos2(sample.center().x, sample.bottom())),
            2.,
            Color32::from_gray(85),
        );
    }
    ui.painter()
        .rect_filled(sample, 2., Color32::from_rgba_unmultiplied(r, g, b, a));
    button.widget_info(|| WidgetInfo::labeled(Role::Button, button.enabled(), name));
    let ctx = ui.ctx();
    let mut current = picker(ctx);
    if button.clicked() {
        if current.as_ref().is_some_and(|p| p.owner == button.id) {
            dismiss(ctx);
            return button;
        }
        current = Some(Picker {
            owner: button.id,
            rect: button.rect,
            anchor: button.rect,
            original: bytes,
            rgb: [r, g, b],
            alpha: a,
            hue: 0.,
            hex: hex_value([r, g, b], (N == 4).then_some(a)),
            cancel: false,
            seen: 0,
        });
    }
    if let Some(mut p) = current
        && p.owner == button.id
    {
        p.seen = ctx.cumulative_pass_nr();
        p.anchor = button.rect;
        let old = (p.rgb, p.alpha);
        if !p.cancel {
            p.show(ctx, N == 4);
        }
        if p.cancel || old != (p.rgb, p.alpha) {
            let [r, g, b] = p.rgb;
            let next = if p.cancel {
                p.original
            } else {
                [r, g, b, p.alpha]
            };
            for (i, v) in color.iter_mut().enumerate() {
                if next[i] != bytes[i] {
                    *v = T::from_byte(next[i], i == 3);
                    button.mark_changed();
                }
            }
        }
        ctx.data_mut(|d| d.insert_temp(picker_id(), p));
    }
    button
}

// スライダーに内蔵された数の欄も同じ地にする。
impl StyleProvider<ButtonStyle> for Controls {
    fn style(&mut self, args: &StyleArgs<'_>) -> ButtonStyle {
        let mut button: ButtonStyle = DefaultStyle.style(args);
        let layout = &mut button.atom_layout;
        // 三軸を横に並べる狭い行だけは、欄に収まる幅まで詰める。
        let width = args.style.spacing.interact_size.x.clamp(16., 24.);
        layout.min_size = layout.min_size.max(vec2(width, 24.));
        if args.classes.has_class(&DragValue::CLASS) {
            let v = &args.style.visuals;
            layout.frame.fill = v.extreme_bg_color;
            if args.state == WidgetState::Hovered {
                layout.frame.stroke = Stroke::new(1., v.widgets.inactive.fg_stroke.color);
            }
        } else if layout.frame.fill == BUTTON {
            // 縁のぶんだけ内側を詰め、押しても文字が動かないようにする。
            layout.frame.stroke = Stroke::new(1., BUTTON_EDGE);
            layout.frame.inner_margin = layout.frame.inner_margin - Margin::same(1);
        }
        button
    }
}

// 切の時も押せる枠が見えるよう、チェック欄だけに縁を付ける。
impl StyleProvider<CheckboxStyle> for Controls {
    fn style(&mut self, args: &StyleArgs<'_>) -> CheckboxStyle {
        let mut check: CheckboxStyle = DefaultStyle.style(args);
        let v = &args.style.visuals;
        check.checkbox_frame.fill = v.extreme_bg_color;
        if args.state != WidgetState::Active {
            check.checkbox_frame.stroke = Stroke::new(1., v.widgets.noninteractive.fg_stroke.color);
        }
        check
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
    // 押せる文字には明るい地を敷き、ただの文字と見分ける。暗い帯はメニューの並びなので敷かない。
    v.widgets.inactive.weak_bg_fill = if dark { Color32::TRANSPARENT } else { BUTTON };
    // スライダーの溝とラジオの丸。地に沈まない濃さにする。
    v.widgets.inactive.bg_fill = gray(170, 96);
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
            #[cfg(feature = "replay")]
            crate::ui::replay::mark(&name, &close);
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

// 入り切りする文字。切の時もほかの押せる文字と同じ地を敷く。
pub(super) fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let mut r = ui.add(Button::selectable(*on, label).frame_when_inactive(true));
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r
}

const BUTTON: Color32 = Color32::from_rgb(228, 225, 218);
const BUTTON_EDGE: Color32 = Color32::from_rgb(168, 164, 154);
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
        #[cfg(feature = "replay")]
        if name == "高さ" {
            crate::ui::replay::mark("高さ", &r);
        }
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
        let number = ui.add(number(name, {
            let drag = DragValue::new(value)
                .range(range.clone())
                .speed(speed)
                .suffix(suffix);
            if suffix == "%" {
                drag.max_decimals(0)
            } else {
                drag
            }
        }));
        // 折り返しの行では、数値の右に残った幅だけを使い、欄を広げない。
        ui.spacing_mut().slider_width =
            (ui.available_size_before_wrap().x - ui.spacing().item_spacing.x).clamp(24., 110.);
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
        // 枠だけを広げず、隣り合う選択肢の間隔を配置前に詰める。
        let key = self.unique_id().with("choice-row");
        let pass = self.ctx().cumulative_pass_nr();
        if self.layout().is_horizontal()
            && let Some((last, prev)) = self.data(|d| d.get_temp::<(u64, Rect)>(key))
            && last == pass
            && self.cursor().top() < prev.bottom()
        {
            let gap = self.cursor().left() - prev.right();
            if gap > 0. && gap <= self.spacing().item_spacing.x + 0.5 {
                self.add_space(-gap);
            }
        }
        let r = self.add(Button::selectable(selected, text).corner_radius(0));
        let rect = r.rect;
        self.data_mut(|d| d.insert_temp(key, (pass, rect)));
        let border = Stroke::new(1., self.visuals().weak_text_color());
        self.painter()
            .rect_stroke(rect, 0, border, StrokeKind::Inside);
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

#[cfg(test)]
mod swatch_tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};
    #[test]
    fn hex_preserves_opacity_and_rejects_invalid_paste() {
        assert_eq!(parse_hex("#3821af", Some(11)), Some([56, 33, 175, 11]));
        assert_eq!(parse_hex("3821af80", Some(11)), Some([56, 33, 175, 128]));
        assert_eq!(parse_hex("3821af80", None), None);
        for bad in [
            "+12345",
            "12345",
            "12345g",
            "１２３",
            "123456789",
            "##123456",
        ] {
            assert_eq!(parse_hex(bad, Some(0)), None);
        }
    }

    // 各見本で使う形式ごとに、絵の色を試して戻すところまで通す。
    fn exercise<T: Channel + 'static, const N: usize>(name: &'static str) {
        let project = Project::new("色の試験".into(), 64, 48).unwrap();
        let initial = project.workspace.brush.color;
        let doc = Doc::new(crate::ui::tests::root(), project, false);
        let mut h = Harness::builder()
            .with_size(vec2(420., 360.))
            .with_context_setup(crate::ui::style)
            .build_ui_state(
                move |ui, d: &mut Doc| {
                    let ctx = ui.ctx().clone();
                    color_input(&ctx);
                    before_color(&ctx, d);
                    let rgb = d.editor.project().workspace.brush.color;
                    let mut value: [T; N] = std::array::from_fn(|i| {
                        T::from_byte(rgb.get(i).copied().unwrap_or(255), i == 3)
                    });
                    if swatch(ui, name, &mut value).changed() {
                        let mut next = d.editor.project().clone();
                        next.workspace.brush.color = std::array::from_fn(|i| value[i].byte(false));
                        d.editor.restore(next);
                    }
                    after_color(&ctx, d);
                },
                doc,
            );
        for key in [Key::Escape, Key::Enter] {
            h.get_by_label(name).click();
            h.run();
            assert!(h.query_by_label("Click to copy color values").is_none());
            assert_eq!(h.query_all_by_label("不透明度").next().is_some(), N == 4);
            let ring = h.get_by_label("色相環").rect();
            assert!(!ring.intersects(h.get_by_label(name).rect()));
            for offset in [-0.15, 0.15] {
                let at = ring.center() + vec2(offset * ring.width(), 0.);
                h.hover_at(at);
                h.step();
                h.drag_at(at);
                h.step();
                h.hover_at(at + vec2(0., 8.));
                h.step();
                assert_ne!(h.state().editor.project().workspace.brush.color, initial);
                h.drop_at(at + vec2(0., 8.));
                h.run();
            }
            h.key_press(key);
            h.run();
            assert!(h.query_by_label("色相環").is_none());
            if key == Key::Enter {
                assert_ne!(h.state().editor.project().workspace.brush.color, initial);
                h.state_mut().editor.undo();
            }
            assert_eq!(h.state().editor.project().workspace.brush.color, initial);
            assert!(!h.state().editor.can_undo());
        }
    }
    #[test]
    fn choosing_a_color_for_a_transparent_end_makes_it_visible() {
        let mut h = Harness::builder()
            .with_size(vec2(480., 360.))
            .with_context_setup(crate::ui::style)
            .build_ui_state(
                |ui, color: &mut [u8; 4]| {
                    swatch(ui, "端の色", color);
                },
                [11, 22, 54, 0],
            );
        h.get_by_label("端の色").click();
        h.run();
        h.get_by_label("色相環").click();
        h.run();
        assert_eq!(h.state()[3], 255);
    }
    #[test]
    fn narrow_window_switches_from_stroke_to_fill_and_closes_outside() {
        let mut h = Harness::builder()
            .with_size(vec2(332., 282.))
            .with_context_setup(crate::ui::style)
            .build_ui_state(
                |ui, d: &mut Doc| {
                    let ctx = ui.ctx().clone();
                    color_input(&ctx);
                    before_color(&ctx, d);
                    ui.vertical(|ui| {
                        swatch(ui, "線", &mut d.editor.workspace().brush.color);
                        let mut fill = [255u8; 4];
                        swatch(ui, "塗り", &mut fill);
                    });
                    let _ = ui.button("外");
                    after_color(&ctx, d);
                },
                Doc::new(
                    crate::ui::tests::root(),
                    Project::new("色".into(), 64, 48).unwrap(),
                    false,
                ),
            );
        h.get_by_label("線").click();
        h.run();
        let ring = h.get_by_label("色相環").rect();
        assert!(Rect::from_min_size(Pos2::ZERO, vec2(332., 282.)).contains_rect(ring));
        assert!(!ring.intersects(h.get_by_label("線").rect()));
        let old = h.state().editor.project().workspace.brush.color;
        h.get_by_label("色相環").click();
        h.run();
        let chosen = h.state().editor.project().workspace.brush.color;
        assert_ne!(old, chosen);
        h.get_by_label("塗り").click();
        h.run();
        assert!(h.query_all_by_label("不透明度").next().is_some());
        assert_eq!(chosen, h.state().editor.project().workspace.brush.color);
        h.get_by_label("外").click();
        h.run();
        assert!(h.query_by_label("色相環").is_none());
    }
    #[test]
    fn swatches_preview_cancel_and_undo() {
        exercise::<u8, 4>("線の色");
        exercise::<u8, 3>("文字の色");
        exercise::<f32, 3>("見た目");
        exercise::<f32, 4>("全体の色");
    }
}
