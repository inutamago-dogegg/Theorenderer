use super::{find::Look, *};

type Preview = (ColorImage, Option<String>, Option<Look>);

#[derive(Default)]
pub(super) struct Thumbnails {
    pub(super) compact: bool,
    pub(super) ready: std::collections::BTreeMap<String, Option<TextureHandle>>,
    pub(super) looks: std::collections::BTreeMap<String, Look>,
    captions: std::collections::BTreeMap<String, String>,
    pub(super) loading: Option<(String, thread::JoinHandle<Option<Preview>>)>,
}

/// 読めた絵。まだ届いていない時は中がNone。
pub(super) type Cover = Option<TextureHandle>;

pub(super) enum Source<'a> {
    /// 絵が無い時は、種類の名前を出す。
    Net(Option<Cover>, &'static str),
    Other(bool),
    File(&'a Path),
    Shelf(&'a str),
}

pub(super) fn row_height(width: f32, compact: bool) -> f32 {
    size(width, compact).y + 10.
}

fn size(width: f32, compact: bool) -> Vec2 {
    if compact {
        return vec2(88., 56.);
    }
    vec2(88., 56.) * (1. + (width - 260.) / 180.).clamp(1., 2.)
}
pub(super) fn name_rect(rect: Rect, compact: bool) -> Rect {
    Rect::from_min_max(
        pos2(
            rect.left() + size(rect.width(), compact).x + 13.,
            rect.center().y - 26.,
        ),
        pos2(rect.right() - 4., rect.center().y + 1.),
    )
}
impl Thumbnails {
    pub(super) fn poll(&mut self, ui: &Ui) {
        if self
            .loading
            .as_ref()
            .is_some_and(|(_, job)| job.is_finished())
        {
            let (key, job) = self.loading.take().unwrap();
            let texture = job.join().ok().flatten().map(|(image, caption, look)| {
                if let Some(look) = look {
                    self.looks.insert(key.clone(), look);
                }
                if let Some(caption) = caption {
                    self.captions.insert(key.clone(), caption);
                }
                ui.ctx()
                    .load_texture("資料の縮小図", image, TextureOptions::LINEAR)
            });
            self.ready.insert(key, texture);
        }
        if self.loading.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }
    }

    pub(super) fn request(&mut self, key: &str, source: Source<'_>, ui: &Ui) {
        if theo_core::priority::drawing_here()
            || self.loading.is_some()
            || self.ready.contains_key(key)
        {
            return;
        }
        let path = match source {
            Source::Other(_) | Source::Net(..) => return,
            Source::File(path) => Ok(path.to_owned()),
            Source::Shelf(id) => Err(id.to_owned()),
        };
        let job = thread::spawn(move || {
            theo_core::priority::background();
            let (file, caption) = match path {
                Ok(path) => (path, None),
                Err(id) => {
                    let (file, caption) = storage::clips::preview_source(&id).ok()?;
                    (file, Some(caption))
                }
            };
            let stop = theo_media::Cancel::default();
            let shrink = |seconds| {
                let frame = theo_media::frame_at(&file, seconds, &stop).ok()?;
                Some(
                    image::DynamicImage::ImageRgba8(frame.pixels)
                        .thumbnail(176, 112)
                        .into_rgba8(),
                )
            };
            let small = shrink(0.)?;
            let mut look = Look::read(small.pixels().map(|p| p.0));
            if let Some(look) = &mut look
                && image::ImageFormat::from_path(&file).is_err()
                && let Ok(video) = theo_media::Video::open(&file, stop.clone())
                && let Some(middle) = shrink(video.info.duration / 2.)
                && let Some(other) = Look::read(middle.pixels().map(|p| p.0))
            {
                look.join(&other);
            }
            Some((
                ColorImage::from_rgba_unmultiplied(
                    [small.width() as usize, small.height() as usize],
                    &small,
                ),
                caption,
                look,
            ))
        });
        self.loading = Some((key.into(), job));
        ui.ctx().request_repaint();
    }

    pub(super) fn row(
        &mut self,
        ui: &mut Ui,
        title: &str,
        caption: &str,
        selected: bool,
        source: Option<(&str, Source<'_>)>,
    ) -> Response {
        let thumb = size(ui.available_width(), self.compact);
        let sense = if matches!(&source, Some((_, Source::Shelf(_) | Source::Net(..)))) {
            Sense::click()
        } else {
            Sense::click_and_drag()
        };
        let width = ui.available_width();
        let (rect, hit) =
            ui.allocate_exact_size(vec2(width, row_height(width, self.compact)), sense);
        hit.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, title));
        let details = source
            .as_ref()
            .and_then(|(key, _)| self.captions.get(*key))
            .map(|kind| super::net::caption(kind, caption, ""));
        let caption = details.as_deref().unwrap_or(caption);
        if ui.is_rect_visible(rect) {
            let style = ui.style().interact_selectable(&hit, selected);
            let ink = style.text_color();
            let painter = ui.painter();
            painter.rect_filled(rect, 4., style.weak_bg_fill);
            let area = Rect::from_min_size(rect.min + vec2(5., 5.), thumb);
            painter.rect_filled(area, 3., Color32::from_gray(46));
            if let Some((_, Source::Other(audio))) = &source {
                if *audio {
                    for (i, height) in [4., 9., 6., 16., 10., 19., 7., 13., 5., 8., 3.]
                        .into_iter()
                        .enumerate()
                    {
                        let center = area.center() + vec2((i as f32 - 5.) * 6., 0.);
                        painter.rect_filled(
                            Rect::from_center_size(center, vec2(3., height * 2.)),
                            1.5,
                            Color32::from_rgb(135, 215, 228),
                        );
                    }
                } else {
                    painter.text(
                        area.center(),
                        Align2::CENTER_CENTER,
                        caption
                            .split('・')
                            .next()
                            .unwrap_or("")
                            .chars()
                            .take(6)
                            .collect::<String>(),
                        FontId::proportional(13.),
                        Color32::WHITE,
                    );
                }
            } else if let Some((key, source)) = source {
                let (texture, waiting) = match source {
                    Source::Net(None, kind) => (None, kind),
                    Source::Net(Some(cover), _) => (cover, "…"),
                    source => {
                        self.request(key, source, ui);
                        match self.ready.get(key) {
                            Some(texture) => (texture.clone(), "縮小図なし"),
                            None => (None, "…"),
                        }
                    }
                };
                if let Some(texture) = texture {
                    let size = texture.resolution_vec2();
                    let scale = (area.width() / size.x).min(area.height() / size.y);
                    painter.image(
                        texture.id(),
                        Rect::from_center_size(area.center(), size * scale),
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        Color32::WHITE,
                    );
                } else {
                    painter.text(
                        area.center(),
                        Align2::CENTER_CENTER,
                        waiting,
                        FontId::proportional(12.),
                        Color32::WHITE,
                    );
                }
            }
            let x = area.right() + 8.;
            let painter = painter.with_clip_rect(Rect::from_min_max(
                pos2(x, rect.top()),
                rect.max - vec2(4., 0.),
            ));
            for (line, y, size) in [(title, 21., 14.), (caption, 44., 13.)] {
                let mut job = eframe::egui::text::LayoutJob::simple_singleline(
                    line.to_owned(),
                    FontId::proportional(size),
                    ink,
                );
                job.wrap = eframe::egui::text::TextWrapping::truncate_at_width(
                    (rect.right() - x - 5.).max(1.),
                );
                let galley = painter.layout_job(job);
                let top = rect.center().y - 33. + y - galley.size().y * 0.5;
                painter.galley(pos2(x, top), galley, ink);
            }
        }
        hit.on_hover_text(format!("{title}\n{caption}"))
    }
}
