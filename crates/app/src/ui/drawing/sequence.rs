use super::*;
use crate::ui::{jobs, widgets};
use std::path::Path;
use theo_core::{Id, Item, SIDE, Tiles};

fn numbered(path: &Path) -> Option<(&str, u64)> {
    if !path.extension()?.eq_ignore_ascii_case("png") {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    let name = stem.trim_end_matches(|c: char| c.is_ascii_digit());
    Some((name, stem[name.len()..].parse().ok()?))
}
fn series(paths: &[PathBuf]) -> bool {
    let Some((prefix, _)) = paths.first().and_then(|p| numbered(p)) else {
        return false;
    };
    paths.len() > 1
        && paths.iter().all(|p| {
            p.parent() == paths[0].parent() && numbered(p).is_some_and(|(a, _)| a == prefix)
        })
}
enum Source {
    Files(Vec<PathBuf>),
    Sheet(image::RgbaImage, [u32; 2]),
}
struct Reel {
    frames: Vec<(usize, u64)>,
    size: (u32, u32),
}
const FAILED: &str = "連番を開けません。PNGと番号を確認してください。";
fn even_grid(img: &image::RgbaImage, [cols, rows]: [u32; 2]) -> bool {
    cols > 0
        && rows > 0
        && (cols > 1 || rows > 1)
        && img.width().is_multiple_of(cols)
        && img.height().is_multiple_of(rows)
}

fn prepare(
    source: Source,
    root: &Path,
    progress: jobs::Progress,
) -> Result<(Reel, Vec<Op>), String> {
    let mut ops = Vec::new();
    let mut hashes = std::collections::BTreeMap::new();
    let mut reel = Reel {
        frames: vec![],
        size: (0, 0),
    };
    let mut add = |path: &Path, n: u64| -> Result<(), String> {
        let item = Item::new(Id(Kind::Asset, 1), None)
            .with("type", Value::Choice("image".into()))
            .with("name", Value::Text(format!("コマ{n}.png")));
        let op = storage::import_asset(root, path, item)
            .and_then(|job| job.finish())
            .map_err(|_| FAILED)?;
        let Op::Imported(_, file) = &op else {
            return Err(FAILED.into());
        };
        let key = file.sha256().to_owned();
        let idx = if let Some(&i) = hashes.get(&key) {
            i
        } else {
            let (w, h) = render::lettering::dimensions(file).ok_or(FAILED)?;
            reel.size = (reel.size.0.max(w), reel.size.1.max(h));
            let i = ops.len();
            hashes.insert(key, i);
            ops.push(op);
            i
        };
        reel.frames.push((idx, n));
        Ok(())
    };
    match source {
        Source::Files(mut paths) => {
            if paths.len() == 1 {
                let mut entries = vec![];
                for file in std::fs::read_dir(&paths[0]).map_err(|_| FAILED)? {
                    if progress.cancelled() {
                        return Err("中止".into());
                    }
                    let path = file.map_err(|_| FAILED)?.path();
                    if numbered(&path).is_some() && path.is_file() {
                        entries.push(path)
                    }
                }
                paths = entries;
            }
            if !series(&paths) {
                return Err(FAILED.into());
            }
            paths.sort_by_key(|p| numbered(p).unwrap().1);
            let mut last = None;
            for (i, path) in paths.iter().enumerate() {
                if progress.cancelled() {
                    return Err("中止".into());
                }
                let n = numbered(path).unwrap().1;
                if last == Some(n) {
                    return Err(FAILED.into());
                }
                add(path, n)?;
                last = Some(n);
                progress.report("連番の取り込み", Some((i + 1) as f32 / paths.len() as f32));
            }
        }
        Source::Sheet(img, [cols, rows]) => {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            if !even_grid(&img, [cols, rows]) {
                return Err("画像を等分できる数を選んでください。".into());
            }
            let (w, h) = (img.width() / cols, img.height() / rows);
            for j in 0..rows {
                for i in 0..cols {
                    if progress.cancelled() {
                        return Err("中止".into());
                    }
                    let n = j as u64 * cols as u64 + i as u64;
                    let (x, y) = (i * w, j * h);
                    let cell = image::imageops::crop_imm(&img, x, y, w, h).to_image();
                    let path = root.join(format!(
                        ".cell-{}-{}.png",
                        std::process::id(),
                        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                    ));
                    render::lettering::encode(&path, w, h, cell.as_raw()).map_err(|_| FAILED)?;
                    let result = add(&path, n);
                    let _ = std::fs::remove_file(path);
                    result?;
                    progress.report(
                        "コマに分ける",
                        Some((n + 1) as f32 / (cols as f32 * rows as f32)),
                    );
                }
            }
        }
    }
    Ok((reel, ops))
}
/// 番号を除いたファイルの名前。番号だけの時は、入っていたフォルダの名前。
fn title(source: &Source) -> String {
    let name = |p: Option<&Path>| {
        let name = p?.file_stem()?.to_string_lossy();
        let name = name
            .trim_end_matches(|c: char| c.is_ascii_digit())
            .trim_end_matches([' ', '_', '-', '.']);
        (!name.is_empty()).then(|| name.to_owned())
    };
    let first = match source {
        Source::Files(paths) => paths.first().map(PathBuf::as_path),
        Source::Sheet(..) => None,
    };
    name(first)
        .or_else(|| name(first.and_then(Path::parent)))
        .unwrap_or_else(|| "連番の絵".into())
}
impl Doc {
    pub(in crate::ui) fn drop_sequence(&mut self, paths: Vec<PathBuf>) -> bool {
        if !(series(&paths) || paths.len() == 1 && paths[0].is_dir()) {
            return false;
        }
        let anchor = self.editor.project().layers()[self.selected_index()].uid();
        self.sequence(Source::Files(paths), anchor);
        true
    }
    fn sequence(&mut self, source: Source, anchor: Id) {
        let p = self.editor.project();
        let fps = p.fps.map_or(30., |t| t.seconds());
        let start = (p.workspace.time * fps + 1e-8).floor() / fps;
        let root = self.path.clone();
        let replace = matches!(source, Source::Sheet(..));
        let title = title(&source);
        let (tx, rx) = std::sync::mpsc::channel::<Reel>();
        let place = jobs::Import::Sequence(Box::new(move |d, mut ops| {
            let Ok(reel) = rx.try_recv() else { return };
            let p = d.editor.project();
            let Some(index) = p.layers().iter().position(|l| l.uid() == anchor) else {
                d.error = "置き先のレイヤーを選び直してください。".into();
                return;
            };
            let old = &p.layers()[index];
            let mut next = p.next_id(Kind::Asset);
            let mut ids = vec![];
            for op in &mut ops {
                let Op::Imported(item, _) = op else { return };
                item.id = next;
                ids.push(next);
                next.1 += 1;
            }
            let mut length = 0.;
            let mut frames = Vec::new();
            for (i, &(idx, n)) in reel.frames.iter().enumerate() {
                let dt = reel.frames.get(i + 1).map_or(1, |x| x.1 - n) as f64 / fps;
                frames.push((ids[idx], dt.into()));
                length += dt;
            }
            let mut layer = lettering::picture(
                Layer::screen(p.next_id(Kind::Layer).1, old.stage, title, Content::Image),
                ids[0],
                p.size(),
                reel.size,
            );
            layer.values.insert("frames".into(), Value::Frames(frames));
            layer.values.insert(
                "frame_size".into(),
                Value::Vec2([reel.size.0 as f64, reel.size.1 as f64]),
            );
            layer
                .values
                .insert("start".into(), Value::Time(start.into()));
            layer
                .values
                .insert("end".into(), Value::Time((start + length).into()));
            if replace {
                if old.content != Content::Image || old.values.contains_key("frames") {
                    return;
                }
                for (position, dimension) in [("position.x", "width"), ("position.y", "height")] {
                    if let (
                        Some(Value::Number(origin)),
                        Some(Value::Number(before)),
                        Some(Value::Number(after)),
                    ) = (
                        old.values.get(position),
                        old.values.get(dimension),
                        layer.values.get(dimension),
                    ) {
                        ops.push(Op::Set(
                            anchor.at(position),
                            Value::Number(origin + (before - after) * 0.5),
                        ));
                    }
                }
                for (k, v) in layer.values {
                    if !matches!(
                        k.as_str(),
                        "image" | "pin" | "pin_base" | "position.x" | "position.y"
                    ) {
                        ops.push(Op::Set(anchor.at(&k), v));
                    }
                }
            } else {
                ops.extend(p.drawing_ops(layer, index + 1));
            }
            d.apply_ops(ops);
            d.draw_tool("選択");
        }));
        self.enqueue("連番の取り込み", Some(place), move |progress| {
            let (reel, ops) = prepare(source, &root, progress)?;
            tx.send(reel).map_err(|_| "中止".to_owned())?;
            Ok(ops)
        });
    }
}

pub(super) struct Sheet {
    anchor: Id,
    image: image::RgbaImage,
    texture: TextureHandle,
    grid: [u32; 2],
}
fn guess(img: &image::RgbaImage) -> [u32; 2] {
    let mut x = vec![false; img.width() as usize];
    let mut y = vec![false; img.height() as usize];
    for (i, j, p) in img.enumerate_pixels() {
        if p[3] != 0 {
            x[i as usize] = true;
            y[j as usize] = true
        }
    }
    [x, y].map(|ink| {
        let n = ink.len();
        let runs = ink.split(|b| !*b).filter(|s| !s.is_empty()).count();
        for count in (2..=runs).rev() {
            if n.is_multiple_of(count)
                && (1..count).all(|k| {
                    let at = k * n / count;
                    !ink[at] || !ink[at - 1]
                })
                && (0..count).all(|k| ink[k * n / count..(k + 1) * n / count].contains(&true))
            {
                return count as u32;
            }
        }
        1
    })
}
impl Doc {
    pub(super) fn sequence_menu(&mut self, ui: &mut Ui) -> bool {
        let p = self.editor.project();
        let l = &p.layers()[self.selected_index()];
        if l.content != Content::Image || l.fixed {
            return false;
        }
        if l.values.contains_key("frame_size") {
            if ui.button("このコマを取り出す").clicked() {
                self.extract_frame();
                ui.close();
                return true;
            }
        } else if ui.button("コマに分ける").clicked() {
            ui.close();
            let img = l
                .values
                .get("image")
                .and_then(Value::id)
                .and_then(|id| p.asset_file(id).ok())
                .and_then(|f| f.open_verified().ok())
                .and_then(|f| {
                    image::ImageReader::new(std::io::BufReader::new(f))
                        .with_guessed_format()
                        .ok()
                })
                .and_then(|r| r.decode().ok());
            let Some(img) = img else {
                self.error = "絵を開けません。画像を確認してください。".into();
                return true;
            };
            let image = img.into_rgba8();
            let scale = (800. / image.width() as f64)
                .min(480. / image.height() as f64)
                .min(1.);
            let size =
                [image.width(), image.height()].map(|n| ((n as f64 * scale).round() as u32).max(1));
            let thumb = match crate::ui::export::resize(
                image.as_raw().clone(),
                image.dimensions(),
                size.into(),
            ) {
                Ok(bytes) => bytes,
                Err(e) => {
                    self.error = e.to_string();
                    return true;
                }
            };
            let texture = ui.ctx().load_texture(
                "sheet",
                ColorImage::from_rgba_unmultiplied(size.map(|n| n as usize), &thumb),
                TextureOptions::LINEAR,
            );
            self.state.drawing.sheet = Some(Sheet {
                anchor: l.uid(),
                grid: guess(&image),
                image,
                texture,
            });
            return true;
        }
        false
    }
    pub(in crate::ui) fn sheet_window(&mut self, ctx: &Context) {
        let Some(s) = self.state.drawing.sheet.as_mut() else {
            return;
        };
        let mut open = !ctx.input(|i| i.key_pressed(Key::Escape));
        let mut split = false;
        Window::new("コマに分ける")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for ((label, value), max) in ["横", "縦"]
                        .into_iter()
                        .zip(&mut s.grid)
                        .zip([s.image.width(), s.image.height()])
                    {
                        ui.label(label);
                        ui.add(widgets::number(label, DragValue::new(value).range(1..=max)));
                    }
                    split = ui
                        .add_enabled(
                            even_grid(&s.image, s.grid),
                            widgets::primary_button("分ける"),
                        )
                        .on_disabled_hover_text("画像を等分できる数を選んでください。")
                        .clicked();
                });
                let size = vec2(s.image.width() as f32, s.image.height() as f32);
                let scale = (520. / size.x).min(320. / size.y);
                let (r, _) = ui.allocate_exact_size(size * scale, Sense::hover());
                let g = ui.painter_at(r);
                g.rect_filled(r, 0, Color32::from_gray(115));
                g.image(
                    s.texture.id(),
                    r,
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
                for (width, color) in [(3., Color32::BLACK), (1., Color32::WHITE)] {
                    let stroke = Stroke::new(width, color);
                    for i in 1..s.grid[0] {
                        g.vline(
                            r.left() + r.width() * i as f32 / s.grid[0] as f32,
                            r.y_range(),
                            stroke,
                        );
                    }
                    for i in 1..s.grid[1] {
                        g.hline(
                            r.x_range(),
                            r.top() + r.height() * i as f32 / s.grid[1] as f32,
                            stroke,
                        );
                    }
                }
            });
        if split {
            let s = self.state.drawing.sheet.take().unwrap();
            self.sequence(Source::Sheet(s.image, s.grid), s.anchor);
        } else if !open {
            self.state.drawing.sheet = None
        }
    }
}

impl Doc {
    pub(in crate::ui) fn extract_frame(&mut self) {
        let p = self.editor.project();
        let index = self.selected_index();
        let layer = &p.layers()[index];
        let fps = p.fps.map_or(30., |t| t.seconds());
        let n = (p.workspace.time * fps + 1e-8).floor();
        let (a, b) = (n / fps, (n + 1.) / fps);
        let Some(img) = render::lettering::frame_pixels(layer, p, a) else {
            self.error = "絵があるコマを選んでください。".into();
            return;
        };
        let mut tiles = Tiles::new();
        for (x, y, pixel) in img.enumerate_pixels() {
            if pixel[3] == 0 {
                continue;
            }
            let key = (u64::from(y / SIDE) << 32) | u64::from(x / SIDE);
            let tile = tiles
                .entry(key)
                .or_insert_with(|| Arc::new(vec![[0; 4]; (SIDE * SIDE) as usize]));
            Arc::make_mut(tile)[((y % SIDE) * SIDE + x % SIDE) as usize] = pixel.0;
        }
        let mut cuts = match layer.values.get("frame_cuts") {
            Some(Value::Points(v)) => v.clone(),
            _ => vec![],
        };
        cuts.push([a, b]);
        let mut cel = Layer::screen(
            p.next_id(Kind::Layer).1,
            layer.stage,
            format!("{}コマ目の絵", n as u64 + 1),
            Content::Raster,
        );
        cel.opacity = layer.opacity;
        cel.blend = layer.blend;
        cel.parent = layer.parent;
        cel.mask = layer.mask;
        cel.clip = layer.clip;
        cel.values.insert("start".into(), Value::Time(a.into()));
        cel.values.insert("end".into(), Value::Time(b.into()));
        let id = cel.uid();
        let mut ops = vec![
            Op::Set(layer.uid().at("frame_cuts"), Value::Points(cuts)),
            Op::Layer(Box::new(cel), index + 1),
        ];
        if !tiles.is_empty() {
            ops.push(Op::PatchTiles(id, tiles))
        }
        self.apply_ops(ops);
        if self.editor.project().workspace.selected == id.1 {
            self.tool(Key::B);
            self.state.drawing.edit_cel = Some(id.1);
            self.reveal = true;
        }
    }
}

#[test]
fn sheet_requires_equal_cells_in_both_directions() {
    let img = image::RgbaImage::new(12, 10);
    assert!(even_grid(&img, [3, 2]));
    assert!(even_grid(&img, [4, 1]));
    assert!(!even_grid(&img, [5, 2]));
    assert!(!even_grid(&img, [3, 3]));
    assert!(!even_grid(&img, [1, 1]));
}
