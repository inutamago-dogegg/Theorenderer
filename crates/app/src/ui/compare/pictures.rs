use super::*;
use std::sync::mpsc::{Receiver, Sender, channel};
struct Job {
    p: Project,
    right: Option<Project>,
    mode: view::ModeView,
    time: f64,
    ctx: Context,
}
type Images = Vec<ColorImage>;
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Source {
    Item(Object),
    Past(u64),
}
type FrameKey = ((Source, u64, f64), view::ModeView);
struct Worker {
    send: Sender<Job>,
    recv: Receiver<Option<Images>>,
}
impl Worker {
    fn new() -> Self {
        let (send, jobs) = channel::<Job>();
        let (out, recv) = channel();
        std::thread::spawn(move || {
            let mut renderer = render::Renderer::new();
            for job in jobs {
                let stage = job.p.selected_stage();
                let frame = |p: &Project| {
                    p.item(stage).ok()?;
                    let (w, h) = p.stage_size(stage);
                    let draw = || {
                        let r = renderer.as_ref().map_err(|e| e.to_string())?;
                        r.frame_at(p, stage, job.time.into())
                            .map_err(|e| e.to_string())
                    };
                    // 描く装置を一度取り損ねても、比べる絵を出せないままにしない。
                    let bytes = match draw() {
                        Ok(bytes) => bytes,
                        Err(e) => {
                            eprintln!("比較の絵を描き直す: {e}");
                            renderer = render::Renderer::new();
                            renderer
                                .as_ref()
                                .ok()?
                                .frame_at(p, stage, job.time.into())
                                .ok()?
                        }
                    };
                    Some(job.mode.process(ColorImage::from_rgba_unmultiplied(
                        [w as usize, h as usize],
                        &bytes,
                    )))
                };
                let result = std::iter::once(&job.p)
                    .chain(job.right.iter())
                    .map(frame)
                    .collect::<Option<Vec<_>>>();
                if out.send(result).is_err() {
                    break;
                }
                job.ctx.request_repaint();
            }
        });
        Self { send, recv }
    }
}
#[derive(Default)]
pub(super) struct Frames {
    worker: Option<Worker>,
    pending: Option<FrameKey>,
    shown: Option<FrameKey>,
    textures: Option<Vec<TextureHandle>>,
}
impl Frames {
    pub(super) fn first(&self, mode: view::ModeView) -> Option<TextureId> {
        self.textures
            .as_ref()
            .filter(|_| self.shown.is_some_and(|(_, m)| m == mode))
            .map(|t| t[0].id())
    }
    pub(super) fn failed(&self) -> bool {
        self.pending.is_none() && self.textures.is_none()
    }
    pub(super) fn update(
        &mut self,
        ui: &Ui,
        p: &Project,
        right: Option<&Project>,
        wanted: (Source, u64, f64),
        mode: view::ModeView,
    ) {
        let worker = self.worker.get_or_insert_with(Worker::new);
        let time = wanted.2;
        let wanted = (wanted, mode);
        if let Ok(pair) = worker.recv.try_recv() {
            self.shown = self.pending.take();
            self.textures = pair.map(|images| {
                images
                    .into_iter()
                    .map(|im| ui.ctx().load_texture("比較", im, TextureOptions::LINEAR))
                    .collect()
            });
        }
        if self.pending.is_none() && self.shown != Some(wanted) {
            if worker
                .send
                .send(Job {
                    p: p.clone(),
                    right: right.cloned(),
                    mode,
                    time,
                    ctx: ui.ctx().clone(),
                })
                .is_ok()
            {
                self.pending = Some(wanted)
            } else {
                self.shown = Some(wanted);
                self.textures = None
            }
        }
    }
}
#[derive(Default)]
pub(super) struct Pictures {
    frames: Frames,
    /// 下に並べる変更点の行数。
    pub(super) lines: usize,
    pub(super) zoom: f32,
    pub(super) pan: Vec2,
    wipe: bool,
    pub(super) flip: bool,
    pub(super) original_only: bool,
    pub(super) split: f32,
    pub(super) drag: Option<(Vec2, f32)>,
    previous: Option<(f32, Vec2, f32, bool)>,
    #[cfg(test)]
    pub(crate) rect: Option<Rect>,
}
impl Pictures {
    #[cfg(test)]
    pub(super) fn paired(&self) -> bool {
        self.frames.pending.is_none() && self.frames.textures.as_ref().is_some_and(|t| t.len() == 2)
    }
    pub(super) fn boundary(&mut self) {
        self.wipe = true;
        self.flip = false;
    }
    pub(super) fn side_by_side(&mut self) {
        self.wipe = false;
        self.flip = false;
    }

    pub(super) fn review(&mut self, active: bool) {
        if active {
            self.previous
                .get_or_insert((self.zoom, self.pan, self.split, self.wipe));
        } else if let Some((zoom, pan, split, wipe)) = self.previous.take() {
            self.wipe = wipe;
            self.zoom = zoom;
            self.pan = pan;
            self.split = split;
            self.drag = None;
        }
    }
    pub(super) fn controls(&mut self, ui: &mut Ui, small: bool) {
        if self.zoom == 0. {
            self.zoom = 1.;
            self.split = 0.5
        }
        for (wipe, label) in [(false, "左右に並べる"), (true, "境目を動かす")] {
            if ui.choice(!self.flip && self.wipe == wipe, label).clicked() {
                self.flip = false;
                self.wipe = wipe;
            }
        }
        if small {
            return;
        }
        if ui
            .button("全体を表示")
            .on_hover_text(bindings::label(ui.ctx(), "fit"))
            .clicked()
        {
            self.zoom = 1.;
            self.pan = Vec2::ZERO;
        }
        ui.add(crate::ui::widgets::number(
            "拡大率",
            DragValue::new(&mut self.zoom)
                .range(0.1..=40.)
                .speed(0.01)
                .fixed_decimals(2)
                .suffix(" 倍"),
        ));
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        (p, original): (&Project, Option<TextureId>),
        right: &Project,
        wanted: (Source, u64, f64),
        labels: [String; 2],
        focus: Option<&Addr>,
        view: &mut view::View,
    ) {
        if self.zoom == 0. {
            self.zoom = 1.;
            self.split = 0.5;
        }
        let mode = view.mode();
        self.review(view.reviewing());
        let (id, revision, _) = wanted;
        let past = matches!(id, Source::Past(_));
        self.frames
            .update(ui, p, Some(right), wanted, mode.filter());
        let (area, response) = ui.allocate_exact_size(
            vec2(
                ui.available_width(),
                if past || mode.active() && !view.panels {
                    ui.available_height()
                } else {
                    let editable = matches!(id, Source::Item(key) if p.variant(key)
                        .is_ok_and(|v| v.history.is_empty() && v.batch.origin == Origin::Screen));
                    let row = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
                    let lines = if editable {
                        4.5
                    } else {
                        // 四つまでは送らずに見せ、残りは次の行をのぞかせる。
                        1.6 + self.lines.clamp(2, 4) as f32 + if self.lines > 4 { 0.4 } else { 0. }
                    };
                    (ui.available_height() - row * lines - 10.).max(96.)
                },
            ),
            Sense::drag(),
        );
        #[cfg(test)]
        {
            self.rect = Some(area);
        }
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 3., SURROUND);
        let half = area.width() / 2.;
        let flip = !past && self.flip;
        let width = if self.wipe || flip {
            area.width()
        } else {
            half
        };
        view.pointer(ui, response.hovered());
        if response.hovered() && !mode.small() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0. {
                self.zoom = (self.zoom * (scroll * 0.004).exp()).clamp(0.1, 40.);
            }
        }
        let (w, h) = p.size();
        let size = vec2(w as f32, h as f32);
        let divider = if mode.small() && self.wipe {
            mode.thumbnail(area.shrink2(vec2(10., 24.)), size)
        } else {
            area
        };
        if response.drag_started_by(PointerButton::Primary) && (!mode.small() || self.wipe) {
            self.drag = Some((self.pan, self.split))
        }
        if let Some((pan, split)) = self.drag {
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                self.pan = pan;
                self.split = split;
                self.drag = None;
            } else if response.dragged() {
                if self.wipe
                    && response.dragged_by(PointerButton::Primary)
                    && !ui.input(|i| i.key_down(Key::Space))
                {
                    if let Some(pos) = response.interact_pointer_pos() {
                        self.split = ((pos.x - divider.left()) / divider.width()).clamp(0.01, 0.99);
                    }
                } else if !mode.small() {
                    self.pan += response.drag_delta()
                }
            } else {
                self.drag = None
            }
        }
        let boundary = divider.left() + divider.width() * if self.wipe { self.split } else { 0.5 };
        let textures = self.frames.textures.as_ref().filter(|_| {
            self.frames
                .shown
                .is_some_and(|((i, r, _), m)| i == id && r == revision && m == mode.filter())
        });
        // 初めて案を作る時も、直前まで見ていた現在の作品を消さない。
        let preview = original.filter(|_| !mode.active() && self.frames.pending.is_some());
        if textures.is_none() && preview.is_none() {
            painter.text(
                area.center(),
                Align2::CENTER_CENTER,
                if self.frames.pending.is_some() {
                    "絵を描いています…"
                } else if !past {
                    "絵を表示できません。別の案を選んでください。"
                } else {
                    "絵を表示できません。"
                },
                FontId::proportional(15.),
                WHITE,
            );
            return;
        };
        let (rw, rh) = right.stage_size(p.selected_stage());
        let other = vec2(rw as f32, rh as f32);
        let scale = ((width - 20.) / size.x.max(other.x))
            .min((area.height() - 48.) / size.y.max(other.y))
            .max(0.001)
            * self.zoom;
        let pair = if let Some(textures) = textures {
            [Some(textures[0].id()), Some(textures[1].id())]
        } else {
            [
                preview,
                preview.filter(|_| matches!(id,Source::Item(id) if p.variant(id).is_ok_and(|v| v.batch.ops.is_empty()))),
            ]
        };
        for (i, texture) in pair.into_iter().enumerate() {
            let size = if i == 0 { size } else { other };
            let mut clip = area;
            if flip {
                if (i == 0) != self.original_only {
                    continue;
                }
            } else if i == 0 {
                clip.max.x = boundary
            } else {
                clip.min.x = boundary
            }
            let center = if self.wipe {
                area.center()
            } else {
                clip.center()
            };
            let image = if mode.small() {
                mode.thumbnail(
                    Rect::from_center_size(center, vec2(width - 20., area.height() - 48.)),
                    size,
                )
            } else {
                Rect::from_center_size(center + vec2(0., 12.) + self.pan, size * scale)
            };
            let paint = painter.with_clip_rect(clip.intersect(ui.clip_rect()));
            let Some(texture) = texture else {
                paint.text(
                    clip.center(),
                    Align2::CENTER_CENTER,
                    "案を描いています…",
                    FontId::proportional(15.),
                    WHITE,
                );
                continue;
            };
            paint.rect_filled(image, 0., Color32::from_gray(158));
            paint.image(texture, image, mode.uv(), Color32::WHITE);
            if !mode.active()
                && let Some(a) = focus
                && let Ok(layer) = right.layer(a.0).or_else(|_| p.layer(a.0))
            {
                let mut bounds = Rect::NOTHING;
                let selected_tile =
                    a.1.strip_prefix("$tile.")
                        .and_then(|s| s.parse::<u64>().ok());
                for &tile in layer
                    .tiles()
                    .keys()
                    .filter(|&&t| selected_tile.is_none_or(|n| t == n))
                {
                    let origin = vec2(tile as u32 as f32, (tile >> 32) as f32) * 64.;
                    bounds = bounds.union(Rect::from_min_size(
                        image.min + origin * scale,
                        Vec2::splat(64. * scale),
                    ));
                }
                if bounds.is_positive() {
                    paint.rect_stroke(
                        bounds.intersect(image),
                        0.,
                        Stroke::new(2., RED),
                        StrokeKind::Inside,
                    );
                }
            }
            if past {
                continue;
            }
            let band = Rect::from_min_size(clip.min, vec2(clip.width(), 26.));
            paint.rect_filled(band, 0., DARK);
            if i == 1
                && let Source::Item(key) = id
                && p.variant(key)
                    .is_ok_and(|v| v.history.is_empty() && v.batch.origin == Origin::Screen)
            {
                paint.rect_stroke(
                    clip,
                    0.,
                    Stroke::new(2., Color32::from_gray(200)),
                    StrokeKind::Inside,
                );
            }
            paint.text(
                band.center(),
                Align2::CENTER_CENTER,
                &labels[i],
                FontId::proportional(15.),
                WHITE,
            );
        }
        if flip {
            return;
        }
        if self.wipe {
            painter.vline(
                boundary,
                divider.y_range(),
                Stroke::new(4., Color32::from_gray(32)),
            );
        }
        painter.vline(
            boundary,
            divider.y_range(),
            Stroke::new(2., if self.wipe { Color32::WHITE } else { PANEL }),
        );
        if self.wipe {
            painter.circle(
                pos2(boundary, area.center().y),
                6.,
                Color32::WHITE,
                Stroke::new(1., Color32::from_gray(32)),
            );
        }
    }
}
#[cfg(any(test, feature = "replay"))]
impl super::State {
    pub(crate) fn ready(&self) -> bool {
        self.showing() && self.pictures.frames.pending.is_none()
    }
    pub(crate) fn showing(&self) -> bool {
        self.pictures.frames.textures.is_some()
    }
}
#[cfg(test)]
impl super::State {
    pub(crate) fn highlighted(&self) -> bool {
        self.focus.is_some()
    }
    pub(crate) fn moved(&self) -> bool {
        self.pictures.pan != Vec2::ZERO
    }
    pub(crate) fn center(&self) -> Pos2 {
        self.pictures.rect.unwrap().center()
    }
    pub(crate) fn split(&self) -> f32 {
        self.pictures.split
    }
}
