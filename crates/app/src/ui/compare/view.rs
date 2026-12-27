use super::*;

const SMALL: u8 = 1;
const GRAY: u8 = 2;
const MIRROR: u8 = 4;
const BLUR: u8 = 8;
const MODES: [(Key, u8, &str); 4] = [
    (Key::N, SMALL, "小さく"),
    (Key::G, GRAY, "白黒"),
    (Key::M, MIRROR, "左右逆"),
    (Key::J, BLUR, "ぼかす"),
];

#[derive(Default)]
pub(in crate::ui) struct View {
    pub(in crate::ui) camera: Option<(f32, Vec2)>,
    fixed: u8,
    pub(in crate::ui) panels: bool,
    held: [Option<f64>; 4],
    peek: u8,
    last: u8,
    stroke: Option<ModeView>,
    pub(super) canvas: pictures::Frames,
    revision: u64,
}
impl View {
    pub(in crate::ui) fn mode(&self) -> ModeView {
        if let Some(mode) = self.stroke {
            return mode;
        }
        let mut bits = self.fixed ^ self.peek;
        for (held, (_, bit, _)) in self.held.iter().zip(MODES) {
            if held.is_some() {
                bits ^= bit
            }
        }
        ModeView(bits)
    }
    pub(in crate::ui) fn lock_stroke(&mut self, drawing: bool) {
        self.stroke = drawing.then(|| self.mode());
    }
    pub(in crate::ui) fn reviewing(&self) -> bool {
        self.fixed != 0 || self.mode().active()
    }
    fn toggle(&mut self, bit: u8) {
        self.fixed ^= bit;
        if self.fixed != 0 {
            self.last = self.fixed
        }
    }
    pub(in crate::ui) fn keys(&mut self, ctx: &Context, motion_open: bool) {
        ctx.input(|i| {
            for (index, (key, bit, _)) in MODES.into_iter().enumerate() {
                // 時間欄では J で前のキーへ移る。離したときもぼかしを切り替えない。
                if motion_open && key == Key::J {
                    self.held[index] = None;
                    continue;
                }
                let pressed = i.events.iter().any(|event| match event {
                    Event::Key {
                        key: k,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } => *k == key && modifiers.is_none(),
                    _ => false,
                });
                if pressed {
                    self.held[index] = Some(i.time);
                }
                if let Some(start) = self.held[index]
                    && !i.key_down(key)
                {
                    self.held[index] = None;
                    if i.key_released(key) && i.time - start < 0.3 {
                        self.toggle(bit)
                    }
                }
            }
        });
    }
    pub(in crate::ui) fn release(&mut self, ctx: &Context) {
        ctx.input(|i| {
            if !i.pointer.secondary_down() || !i.focused {
                self.peek = 0
            }
            for (held, (key, _, _)) in self.held.iter_mut().zip(MODES) {
                if !i.focused || (!i.key_down(key) && !i.key_released(key)) {
                    *held = None
                }
            }
        });
    }
    pub(in crate::ui) fn reset(&mut self) {
        self.stroke = None;
        self.camera = None;
        self.panels = false;
        self.fixed = 0;
        self.peek = 0;
        self.held = [None; 4];
    }
    pub(in crate::ui) fn pointer(&mut self, ui: &Ui, over: bool) {
        if over && ui.input(|i| i.pointer.secondary_pressed()) {
            self.peek = if self.fixed != 0 {
                self.fixed
            } else if self.last != 0 {
                self.last
            } else {
                SMALL
            };
            ui.ctx().request_repaint();
        }
    }
    pub(in crate::ui) fn menu(&mut self, ui: &mut Ui) {
        ui.menu_button(
            if self.mode().active() {
                "眺める ●"
            } else {
                "眺める"
            },
            |ui| {
                ui.set_min_width(196.);
                for (key, bit, label) in MODES {
                    if ui
                        .add(
                            Button::new(label)
                                .selected(self.mode().0 & bit != 0)
                                .shortcut_text(key.name()),
                        )
                        .clicked()
                    {
                        self.toggle(bit);
                    }
                }
                ui.separator();
                ui.label("キーを長押しで一時表示");
                ui.label("絵の上で右ボタンを押す間だけ切替");
                if ui.button("元の表示に戻す　Esc").clicked() {
                    self.reset();
                    ui.close();
                }
            },
        );
        if self.mode().active() {
            ui.toggle_value(&mut self.panels, "編集欄");
        } else if !self.reviewing() {
            self.panels = false;
        }
    }
}
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::ui) struct ModeView(u8);
impl ModeView {
    pub(in crate::ui) fn active(self) -> bool {
        self.0 != 0
    }
    pub(in crate::ui) fn small(self) -> bool {
        self.0 & SMALL != 0
    }
    pub(super) fn filter(self) -> Self {
        Self(self.0 & (GRAY | BLUR))
    }
    pub(in crate::ui) fn uv(self) -> Rect {
        let x = if self.0 & MIRROR != 0 { 1. } else { 0. };
        Rect::from_min_max(pos2(x, 0.), pos2(1. - x, 1.))
    }
    pub(in crate::ui) fn point(self, image: Rect, mut pos: Pos2) -> Pos2 {
        if self.0 & MIRROR != 0 {
            pos.x = image.right() - (pos.x - image.left());
        }
        pos
    }
    pub(in crate::ui) fn thumbnail(self, area: Rect, size: Vec2) -> Rect {
        let bounds = area.size().min(vec2(184., 132.));
        Rect::from_center_size(
            area.center(),
            size * (bounds.x / size.x).min(bounds.y / size.y),
        )
    }
    pub(super) fn process(self, mut im: ColorImage) -> ColorImage {
        if self.0 & BLUR != 0 {
            // 小区画の平均を取り、表示時の線形補間で境をつなぐ。透明度も一緒に平均する。
            let [w, h] = im.resolution();
            let step = w.max(h).div_ceil(32);
            let mut out =
                ColorImage::filled([w.div_ceil(step), h.div_ceil(step)], Color32::TRANSPARENT);
            for y in 0..out.height() {
                for x in 0..out.width() {
                    let mut sum = [0u64; 4];
                    let mut count = 0;
                    for row in y * h / out.height()..(y + 1) * h / out.height() {
                        for col in x * w / out.width()..(x + 1) * w / out.width() {
                            for (s, v) in sum.iter_mut().zip(im[(col, row)].to_array()) {
                                *s += v as u64
                            }
                            count += 1;
                        }
                    }
                    let [r, g, b, a] = sum.map(|s| ((s + count / 2) / count) as u8);
                    out[(x, y)] = Color32::from_rgba_premultiplied(r, g, b, a);
                }
            }
            im = out;
        }
        if self.0 & GRAY != 0 {
            for y in 0..im.height() {
                for x in 0..im.width() {
                    let pixel = &mut im[(x, y)];
                    let [r, g, b, a] = pixel.to_array().map(u32::from);
                    let l = ((2126 * r + 7152 * g + 722 * b + 5000) / 10000) as u8;
                    *pixel = Color32::from_rgba_premultiplied(l, l, l, a as u8);
                }
            }
        }
        im
    }
}
impl Doc {
    pub(in crate::ui) fn view_scale(&self) -> String {
        let s = &self.state.compare;
        if s.view.mode().small() {
            return "縮小表示".into();
        }
        let zoom = if self.screen_id() == "compare" {
            s.zoom()
        } else {
            s.view
                .camera
                .filter(|_| s.view.mode().active())
                .map_or(self.editor.project().workspace.zoom, |c| c.0)
        };
        format!("表示倍率 {:.0} %", zoom * 100.)
    }
    pub(in crate::ui) fn view_texture(&mut self, ui: &Ui) -> Option<TextureId> {
        let mode = self.state.compare.view.mode().filter();
        if !mode.active() {
            return self.texture;
        }
        let mut frames = std::mem::take(&mut self.state.compare.view.canvas);
        let p = self.displayed();
        let preview = self.opacity.map(|v| p.preview_opacity(v));
        let p = preview.as_ref().unwrap_or(p);
        frames.update(
            ui,
            p,
            None,
            (
                p.selected_stage(),
                self.state.compare.view.revision,
                p.workspace.time,
            ),
            mode,
        );
        let texture = frames.first(mode);
        if frames.failed() {
            self.error =
                "見え方を変えられません。作品は残っています。Escで元の表示に戻せます。".into()
        }
        self.state.compare.view.canvas = frames;
        texture.or(self.texture)
    }
    pub(in crate::ui) fn view_refresh(&mut self, ui: &Ui) {
        let s = &mut self.state.compare;

        if s.view.stroke.is_some()
            && !ui.input(|i| i.pointer.primary_down() || i.pointer.middle_down())
        {
            if self.painting || self.state.owner.is_some() {
                ui.ctx().request_repaint();
            } else {
                s.view.lock_stroke(false);
            }
        }
        s.view.release(ui.ctx());
        if !s.view.reviewing() {
            s.view.camera = None;
        }

        if s.playing && self.screen_id() == "canvas" {
            self.editor.workspace().time += ui.input(|i| i.stable_dt) as f64;
            self.refresh = true;
            ui.ctx().request_repaint();
        }
        if self.refresh {
            self.state.compare.view.revision += 1;
        }
    }
}

#[cfg(test)]
impl State {
    pub(crate) fn filtered(&self) -> bool {
        self.view.canvas.first(self.view.mode().filter()).is_some()
    }
}
#[test]
fn view_math() {
    let mut im = ColorImage::filled([64, 2], Color32::BLACK);
    im[(0, 0)] = Color32::RED;
    let gray = ModeView(GRAY).process(im.clone());
    assert_eq!(gray[(0, 0)], Color32::from_gray(54));
    assert_eq!(
        ModeView(BLUR).process(im)[(0, 0)],
        Color32::from_rgb(64, 0, 0)
    );
}
