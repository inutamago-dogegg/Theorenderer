use super::*;
use std::sync::mpsc;

enum Source {
    Project(Box<Project>),
    File(PathBuf),
}
struct FrameRequest {
    source: Source,
    time: f64,
    size: (u32, u32),
    reply: mpsc::Sender<io::Result<ColorImage>>,
}

#[derive(Default)]
pub(super) struct Picture {
    worker: Option<mpsc::Sender<FrameRequest>>,
    pending: Option<mpsc::Receiver<io::Result<ColorImage>>>,
    pub(super) texture: Option<TextureHandle>,
    key: Option<(u64, Options, Option<PathBuf>)>,
    started: f64,
    last: Option<u32>,
    failed: bool,
}

fn still(
    renderer: &mut Option<render::Renderer>,
    p: &Project,
    time: f64,
    size: (u32, u32),
) -> io::Result<Vec<u8>> {
    if renderer.is_none() {
        *renderer = Some(render::Renderer::new()?);
    }
    let rgba = renderer
        .as_ref()
        .unwrap()
        .frame_at(p, p.selected_stage(), time.into())?;
    job::resize(rgba, p.size(), size)
}

struct Film {
    path: PathBuf,
    video: theo_media::Video,
    current: theo_media::Frame,
    next: Option<theo_media::Frame>,
}

// できた動画を先頭から順に読む。遅れた分は飛ばし、動きの速さを保つ。
fn film_frame(
    film: &mut Option<Film>,
    path: PathBuf,
    time: f64,
    size: (u32, u32),
) -> io::Result<Vec<u8>> {
    if film
        .as_ref()
        .is_none_or(|f| f.path != path || f.current.seconds > time)
    {
        *film = None;
        let mut video = theo_media::Video::open(&path, theo_media::Cancel::default())?;
        let current = video.at(0.)?;
        let next = video.next_frame()?;
        *film = Some(Film {
            path,
            video,
            current,
            next,
        });
    }
    let film = film.as_mut().unwrap();
    while let Some(next) = film.next.take_if(|f| f.seconds <= time + 1e-4) {
        film.current = next;
        film.next = film.video.next_frame()?;
    }
    let pixels = &film.current.pixels;
    job::resize(pixels.as_raw().clone(), pixels.dimensions(), size)
}

fn worker() -> mpsc::Sender<FrameRequest> {
    let (send, requests) = mpsc::channel::<FrameRequest>();
    std::thread::spawn(move || {
        theo_core::priority::background();
        let mut renderer = None;
        let mut film = None;
        for request in requests {
            let (w, h) = request.size;
            let rgba = match request.source {
                Source::Project(p) => still(&mut renderer, &p, request.time, request.size),
                Source::File(path) => film_frame(&mut film, path, request.time, request.size),
            };
            let _ =
                request.reply.send(rgba.map(|rgba| {
                    ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba)
                }));
        }
    });
    send
}

fn preview_size((w, h): (u32, u32)) -> (u32, u32) {
    let scale = (640. / f64::from(w.max(h))).min(1.);
    [w, h]
        .map(|v| ((f64::from(v) * scale).round() as u32).max(1))
        .into()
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
    #[cfg(feature = "replay")]
    pub(super) fn film_ready(&self) -> bool {
        self.texture.is_some() && self.key.as_ref().is_some_and(|k| k.2.is_some())
    }
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        p: &Project,
        revision: u64,
        mut opt: Options,
        file: Option<&std::path::Path>,
    ) {
        if opt.kind == Kind::Still {
            opt.start = p.workspace.time;
        }
        if opt.kind == Kind::Movie {
            opt.white = true;
        }
        let Ok(count) = opt.count() else { return };
        let now = ui.input(|i| i.time);
        let file = file.map(PathBuf::from);
        let key = Some((revision, opt, file.clone()));
        if self.key != key {
            self.key = key;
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
            let along = f64::from(index) / f64::from(opt.fps);
            let (source, time, size) = if let Some(path) = file {
                (Source::File(path), along, preview_size(opt.size))
            } else {
                let mut project = p.clone();
                project.white = opt.white;
                (
                    Source::Project(Box::new(project)),
                    opt.start + along,
                    opt.size,
                )
            };
            let _ = self.worker.get_or_insert_with(worker).send(FrameRequest {
                source,
                time,
                size,
                reply,
            });
            self.pending = Some(rx);
            self.last = Some(index);
        }
        if count > 1 || self.pending.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
        let wide = ui.available_width();
        let high = (wide * opt.size.1 as f32 / opt.size.0.max(1) as f32).min(260.);
        let (rect, _) = ui.allocate_exact_size(vec2(wide, high), Sense::hover());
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
