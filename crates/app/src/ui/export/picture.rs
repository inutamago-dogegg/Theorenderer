use super::*;
use std::sync::mpsc;

struct FrameRequest {
    project: Project,
    time: f64,
    size: (u32, u32),
    reply: mpsc::Sender<io::Result<ColorImage>>,
}

#[derive(Default)]
pub(super) struct Picture {
    worker: Option<mpsc::Sender<FrameRequest>>,
    pending: Option<mpsc::Receiver<io::Result<ColorImage>>>,
    pub(super) texture: Option<TextureHandle>,
    key: Option<(u64, Options)>,
    started: f64,
    last: Option<u32>,
    failed: bool,
}

fn worker() -> mpsc::Sender<FrameRequest> {
    let (send, requests) = mpsc::channel::<FrameRequest>();
    std::thread::spawn(move || {
        theo_core::priority::background();
        let Ok(renderer) = render::Renderer::new() else {
            return;
        };
        for request in requests {
            let p = request.project;
            let pixels = renderer
                .frame_at(&p, p.selected_stage(), request.time.into())
                .and_then(|rgba| job::resize(rgba, p.size(), request.size));
            let (w, h) = request.size;
            let _ =
                request.reply.send(pixels.map(|rgba| {
                    ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba)
                }));
        }
    });
    send
}

// 透けた所は、キャンバスと同じ市松で見せる。
fn transparent(painter: &Painter, area: Rect) {
    const CELL: f32 = 8.;
    painter.rect_filled(area, 0, Color32::WHITE);
    for y in 0..(area.height() / CELL).ceil() as usize {
        for x in (y % 2..(area.width() / CELL).ceil() as usize).step_by(2) {
            let min = area.min + vec2(x as f32, y as f32) * CELL;
            painter.rect_filled(
                Rect::from_min_size(min, Vec2::splat(CELL)),
                0,
                Color32::from_gray(204),
            );
        }
    }
}

impl Picture {
    pub(super) fn show(&mut self, ui: &mut Ui, p: &Project, revision: u64, mut opt: Options) {
        if opt.kind == Kind::Still {
            opt.start = p.workspace.time;
        }
        if opt.kind == Kind::Movie {
            opt.white = true;
        }
        let Ok(count) = opt.count() else { return };
        let now = ui.input(|i| i.time);
        if self.key != Some((revision, opt)) {
            self.key = Some((revision, opt));
            self.started = now;
            self.last = None;
            self.texture = None;
            self.failed = false;
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => (),
                result => {
                    self.pending = None;
                    if self.last.is_some() {
                        if let Ok(Ok(image)) = result {
                            self.texture = Some(ui.ctx().load_texture(
                                "書き出し",
                                image,
                                TextureOptions::LINEAR,
                            ));
                        } else {
                            self.failed = true;
                        }
                    }
                }
            }
        }
        if self.failed {
            ui.colored_label(RED, "絵を表示できません");
            if ui.button("再読み込み").clicked() {
                *self = Self::default();
            }
            return;
        }
        let index = (((now - self.started) * f64::from(opt.fps)) as u64 % u64::from(count)) as u32;
        if self.pending.is_none() && self.last != Some(index) {
            let (reply, rx) = mpsc::channel();
            let mut project = p.clone();
            project.white = opt.white;
            let _ = self.worker.get_or_insert_with(worker).send(FrameRequest {
                project,
                time: opt.start + f64::from(index) / f64::from(opt.fps),
                size: opt.size,
                reply,
            });
            self.pending = Some(rx);
            self.last = Some(index);
        }
        if count > 1 || self.pending.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 260.), Sense::hover());
        ui.painter().rect_filled(rect, 2, DARK);
        if let Some(texture) = &self.texture {
            let size = texture.resolution_vec2();
            let scale = (rect.width() / size.x).min(rect.height() / size.y);
            let image = Rect::from_center_size(rect.center(), size * scale);
            if !opt.white {
                transparent(&ui.painter().with_clip_rect(image), image);
            }
            ui.painter().image(
                texture.id(),
                image,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        } else {
            ui.put(rect, Spinner::new());
        }
    }
}
