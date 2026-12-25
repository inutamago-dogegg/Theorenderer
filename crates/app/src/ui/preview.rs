use super::*;
use std::sync::mpsc::{self, Receiver, TryRecvError};

// One in-flight load. Pick the next card from the current viewport, never a stale queue.
pub(super) struct Load {
    path: PathBuf,
    rx: Receiver<Option<ColorImage>>,
}
impl Load {
    pub(super) fn poll(slot: &mut Option<Self>, recent: &mut [Recent], ctx: &Context) {
        let Some(load) = slot else { return };
        match load.rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(image) => {
                if let Some(card) = recent.iter_mut().find(|r| r.path == load.path) {
                    card.preview =
                        image.map(|im| ctx.load_texture("card", im, TextureOptions::LINEAR));
                    card.unavailable = card.preview.is_none();
                }
            }
            Err(_) => {}
        }
        *slot = None;
    }
    pub(super) fn show(slot: &mut Option<Self>, card: &mut Recent, ui: &Ui, r: Rect) {
        let near = ui.clip_rect().expand2(vec2(0., r.height() * 0.5));
        if !near.intersects(r) {
            card.preview = None;
            card.unavailable = false;
            return;
        }
        let size = (r.size() * ui.pixels_per_point()).ceil();
        let size = [size.x as usize, size.y as usize];
        if card
            .preview
            .as_ref()
            .is_some_and(|t| t.resolution() != size)
        {
            card.preview = None;
        }
        if let Some(t) = &card.preview {
            ui.painter().image(
                t.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        } else if !card.unavailable && slot.is_none() {
            let path = card.path.clone();
            let ctx = ui.ctx().clone();
            let (tx, rx) = mpsc::channel();
            *slot = Some(Self {
                path: path.clone(),
                rx,
            });
            std::thread::spawn(move || {
                let image = storage::resume(&path)
                    .ok()
                    .map(|p| thumbnail(&p.project, size));
                let _ = tx.send(image);
                ctx.request_repaint();
            });
        }
    }
}

// Integrate premultiplied sRGB over each card pixel. Empty tiles need no work.
// No project-sized GPU allocation, even for multilayer projects.
pub(super) fn thumbnail(p: &Project, [dw, dh]: [usize; 2]) -> ColorImage {
    use theo_core::SIDE;
    let (w, h) = p.size();
    let background = if p.white { [255.; 4] } else { [0.; 4] };
    let mut sums = vec![background; dw * dh];
    let sx = dw as f32 / w as f32;
    let sy = dh as f32 / h as f32;
    let mut tiles = std::collections::BTreeMap::new();
    for l in p.layers().iter().filter(|l| l.visible) {
        let opacity = p.opacity(l, p.workspace.time) as f32 / 65025.;
        for (&key, data) in l.tiles() {
            tiles
                .entry(key)
                .or_insert_with(Vec::new)
                .push((data, opacity));
        }
    }
    for (key, layers) in tiles {
        let left = key as u32 * SIDE;
        let top = (key >> 32) as u32 * SIDE;
        for y in top..h.min(top + SIDE) {
            for x in left..w.min(left + SIDE) {
                let i = ((y - top) * SIDE + x - left) as usize;
                let mut color = background;
                for (pixels, opacity) in &layers {
                    let src = pixels[i];
                    let a = src[3] as f32 * opacity;
                    for c in 0..3 {
                        color[c] += (src[c] as f32 - color[c]) * a;
                    }
                    color[3] += (255. - color[3]) * a;
                }
                if color == background {
                    continue;
                }
                let (x0, x1) = (x as f32 * sx, (x + 1) as f32 * sx);
                let (y0, y1) = (y as f32 * sy, (y + 1) as f32 * sy);
                for j in y0 as usize..dh.min(y1.ceil() as usize) {
                    let height = y1.min((j + 1) as f32) - y0.max(j as f32);
                    for k in x0 as usize..dw.min(x1.ceil() as usize) {
                        let weight = height * (x1.min((k + 1) as f32) - x0.max(k as f32));
                        for c in 0..4 {
                            sums[j * dw + k][c] += (color[c] - background[c]) * weight;
                        }
                    }
                }
            }
        }
    }
    let pixels = sums
        .into_iter()
        .map(|v| {
            let [r, g, b, a] = v.map(|n| n.round() as u8);
            Color32::from_rgba_premultiplied(r, g, b, a)
        })
        .collect();
    ColorImage::new([dw, dh], pixels)
}
