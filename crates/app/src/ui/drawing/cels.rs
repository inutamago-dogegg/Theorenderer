use super::*;
use theo_core::{SIDE, Tiles};

fn frame_end(start: f64, length: u32, fps: f64) -> f64 {
    ((start * fps).round() + f64::from(length)) / fps
}

#[test]
fn extended_cel_ends_on_the_next_frame_boundary() {
    assert_eq!(frame_end(1. / 30., 2, 30.), 3. / 30.);
    assert_eq!(frame_end(2. / 30., 3, 30.), 5. / 30.);
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Caption {
    target: u64,
    edit: bool,
    text: String,
    size: f32,
    color: [u8; 3],
    #[serde(skip)]
    color_history: Vec<[u8; 3]>,
    center: [u32; 2],
    #[serde(skip)]
    focus: bool,
}

impl super::State {
    pub(in crate::ui) fn load_captions(&mut self, layout: &serde_json::Value) {
        self.caption_drafts =
            serde_json::from_value(layout["captionDrafts"].clone()).unwrap_or_default();
    }

    pub(in crate::ui) fn save_captions(&self, layout: &mut serde_json::Value) {
        let drafts: Vec<_> = self
            .caption_drafts
            .iter()
            .chain(&self.caption)
            .filter(|c| !c.text.is_empty())
            .collect();
        if !drafts.is_empty() {
            layout["captionDrafts"] = serde_json::json!(drafts);
        }
    }
}

impl Caption {
    // 作品の一画素に書体の一画素を対応させ、画面の倍率を持ち込まない。
    fn pixels(&self, ctx: &Context, (w, h): (u32, u32)) -> Tiles {
        let scale = ctx.pixels_per_point();
        let (layout, atlas) = ctx.fonts_mut(|f| {
            let galley = f.layout_no_wrap(
                self.text.clone(),
                FontId::proportional(self.size / scale),
                Color32::WHITE,
            );
            (galley, f.image())
        });
        let mut tiles = Tiles::new();
        let origin =
            pos2(self.center[0] as f32, self.center[1] as f32) - layout.size() * scale * 0.5;
        let [r, g, b] = self.color;
        for row in &layout.rows {
            for glyph in &row.glyphs {
                let uv = &glyph.uv_rect;
                let at = origin + (row.pos.to_vec2() + glyph.pos.to_vec2() + uv.offset) * scale;
                for j in uv.min[1]..uv.max[1] {
                    let y = (at.y.round() as i32 + i32::from(j - uv.min[1])) as u32;
                    if y >= h {
                        continue;
                    }
                    for i in uv.min[0]..uv.max[0] {
                        let x = (at.x.round() as i32 + i32::from(i - uv.min[0])) as u32;
                        if x >= w {
                            continue;
                        }
                        let alpha = atlas[(i as usize, j as usize)].a();
                        if alpha == 0 {
                            continue;
                        }
                        let key = (u64::from(y / SIDE) << 32) | u64::from(x / SIDE);
                        let tile = tiles
                            .entry(key)
                            .or_insert_with(|| Arc::new(vec![[0; 4]; (SIDE * SIDE) as usize]));
                        let c = &mut Arc::make_mut(tile)[((y % SIDE) * SIDE + x % SIDE) as usize];
                        *c = [r, g, b, alpha.max(c[3])];
                    }
                }
            }
        }
        tiles
    }
}

impl Doc {
    pub(in crate::ui) fn dot_cursor(&self, painter: &Painter, image: Rect, pos: Pos2) -> bool {
        let p = self.editor.project();
        let Some((w, h)) = p.layers()[self.selected_index()].dot_size(p.size()) else {
            return false;
        };
        if !matches!(self.state.drawing.mode, "" | "grid") {
            return false;
        }
        let cell = vec2(image.width() / w as f32, image.height() / h as f32);
        let corner = image.min + ((pos - image.min) / cell).floor() * cell;
        let rect = Rect::from_min_size(corner, cell);
        painter.rect_stroke(rect, 0, (3., Color32::BLACK), StrokeKind::Middle);
        painter.rect_stroke(rect, 0, (1., Color32::WHITE), StrokeKind::Middle);
        true
    }

    fn add_grid(&mut self, x: u32, y: u32) {
        let i = self.selected_index();
        let p = self.editor.project();
        let mut l = Layer::screen(
            p.next_id(Kind::Layer).1,
            p.selected_stage(),
            format!("ドット絵 {x}×{y}"),
            Content::Raster,
        );
        l.values
            .insert("resolution".into(), Value::Vec2([x as f64, y as f64]));
        let id = l.id;
        self.apply_ops(vec![Op::Layer(Box::new(l), i + 1)]);
        if self.editor.project().workspace.selected == id {
            self.draw_tool("grid");
            self.reveal = true;
        }
    }
    fn add_frame(&mut self, frame: u64, fps: f64, number: u64) -> bool {
        let i = self.selected_index();
        let p = self.editor.project();
        let mut l = Layer::screen(
            p.next_id(Kind::Layer).1,
            p.selected_stage(),
            format!("{}コマ目の絵", number),
            Content::Raster,
        );
        l.values
            .insert("start".into(), Value::Time((frame as f64 / fps).into()));
        l.values.insert(
            "end".into(),
            Value::Time(((frame as f64 + 1.) / fps).into()),
        );
        let id = l.id;
        self.apply_ops(vec![Op::Layer(Box::new(l), i + 1)]);
        if self.editor.project().workspace.selected == id {
            self.tool(Key::B);
            self.state.drawing.edit_cel = Some(id);
            self.reveal = true;

            true
        } else {
            false
        }
    }
    pub(in crate::ui) fn cel_choices(&self, out: &mut commands::Choices) {
        let p = self.editor.project();
        let (w, h) = p.size();
        let layer = &p.layers()[self.selected_index()];
        let uid = layer.uid();
        if layer.dot_size(p.size()).is_some() {
            for (smooth, label) in FILTERS {
                out.selected(label, "ドット絵 filter", move |d| {
                    d.apply_ops(vec![Op::Set(
                        uid.at("filter"),
                        Value::Text(if smooth { "linear" } else { "nearest" }.into()),
                    )])
                });
            }
        }
        if layer.content == Content::Raster && layer.values.contains_key("text") {
            out.selected("文字を直す", "字幕 caption", |d| {
                d.open_caption(true)
            });
        }
        if !layer.is_cut()
            && let Some(Value::Time(t)) = layer.values.get("start")
        {
            let t = t.seconds();
            out.selected("絵の先頭コマに戻る", "cel", move |d| {
                d.state.playing = false;
                crate::ui::motion::seek(d, t);
                if d.error == Layer::OUTSIDE_CEL {
                    d.error.clear();
                }
                d.refresh = true;
            });
            if layer.values.contains_key("end") {
                out.edit("コマ表示", "cel 表示期間", move |d, ui, focus| {
                    let p = d.editor.project();
                    let fps = p.fps.map_or(30., |t| t.seconds());
                    let Ok(layer) = p.layer(uid) else { return };
                    let Some(Value::Time(end)) = layer.values.get("end") else {
                        return;
                    };
                    let mut length = ((end.seconds() - t) * fps).round().max(1.) as u32;
                    let r = ui.add(
                        DragValue::new(&mut length)
                            .range(1..=u32::MAX)
                            .suffix("コマ表示")
                            .update_while_editing(false),
                    );
                    if focus {
                        r.request_focus()
                    }
                    if r.changed() {
                        d.apply_ops(vec![Op::Set(
                            uid.at("end"),
                            Value::Time(frame_end(t, length, fps).into()),
                        )]);
                    }
                });
            }
        }
        for (x, y) in grids(w, h) {
            out.run(
                &format!("ドット絵　{x} × {y} px"),
                "pixel art",
                move |d| d.add_grid(x, y),
            );
        }
        if self.can_draw_next() {
            for (label, copy) in [(reel::NEXT, false), (reel::COPY, true)] {
                out.run(
                    label,
                    "コマ セル アニメーション 作画 パラパラ cel frame",
                    move |d| {
                        d.state.motion.open = true;
                        d.draw_next(copy)
                    },
                );
            }
        }
        out.run(CAPTION, "字幕 caption", |d| d.open_caption(false));
        out.run(FRAME, "frame セル", |d| {
            let p = d.editor.project();
            let fps = p.fps.map_or(30., |t| t.seconds());
            let frame = (p.workspace.time * fps + 1e-8).floor().max(0.) as u64;
            if d.add_frame(frame, fps, frame.saturating_add(1)) {
                d.state.playing = false;
                crate::ui::motion::seek(d, frame as f64 / fps);
            }
        });
    }
    pub(super) fn cel_add(&mut self, ui: &mut Ui) {
        let p = self.editor.project();
        let (w, h) = p.size();
        let fps = p.fps.map_or(30., |t| t.seconds());
        let frame = (p.workspace.time * fps + 1e-8).floor().max(0.) as u64;
        let mut number = frame.saturating_add(1);
        let mut jump = None;
        ui.spacing_mut().button_padding.x = 3.;
        ui.spacing_mut().item_spacing.x = 4.;
        ui.vertical(|ui| {
            ui.menu_button("ドット絵", |ui| {
                for (x, y) in grids(w, h) {
                    if ui.button(format!("{x} × {y} px")).clicked() {
                        self.add_grid(x, y);
                        ui.close();
                    }
                }
            });
            ui.separator();
            if ui
                .add(crate::ui::widgets::number(
                    "コマ番号",
                    DragValue::new(&mut number)
                        .range(1..=u32::MAX as u64)
                        .suffix("コマ目"),
                ))
                .changed()
            {
                jump = Some((number - 1) as f64 / fps);
            }
            ui.horizontal(|ui| {
                let caption = ui.button(CAPTION);
                #[cfg(feature = "replay")]
                crate::ui::replay::mark(CAPTION, &caption);
                if caption.clicked() {
                    self.open_caption(false);
                    ui.close();
                }
                if ui.button(FRAME).clicked() && self.add_frame(frame, fps, number) {
                    jump = Some(frame as f64 / fps);
                    ui.close();
                }
            });
        });
        if let Some(t) = jump {
            self.state.playing = false;
            crate::ui::motion::seek(self, t);
            if self.error == Layer::OUTSIDE_CEL {
                self.error.clear();
            }
            self.refresh = true;
            ui.ctx().request_repaint();
        }
    }
    pub(in crate::ui) fn cel_settings(&mut self, ui: &mut Ui) {
        let p = self.editor.project();
        let i = self.selected_index();
        let layer = &p.layers()[i];
        let uid = layer.uid();
        let (w, h) = p.size();
        let dots = layer.dot_size((w, h));
        let linear = matches!(layer.values.get("filter"),Some(Value::Text(s)) if s=="linear");
        if let Some((x, y)) = dots {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{x} × {y} px"));
            });
            ui.horizontal_wrapped(|ui| {
                for (smooth, label) in FILTERS {
                    if ui.selectable_label(linear == smooth, label).clicked() && linear != smooth {
                        self.apply_ops(vec![Op::Set(
                            uid.at("filter"),
                            Value::Text(if smooth { "linear" } else { "nearest" }.into()),
                        )]);
                    }
                }
            });
        }
        let l = &self.editor.project().layers()[self.selected_index()];
        if l.values.contains_key("text")
            && l.content == Content::Raster
            && ui.button("文字を直す").clicked()
        {
            self.open_caption(true);
        }
        self.caption_window(ui.ctx());
    }

    pub(in crate::ui) fn cel_time(&mut self, ui: &mut Ui) {
        if self.reel().is_some() {
            return;
        }
        let p = self.editor.project();
        let layer = &p.layers()[self.selected_index()];
        let uid = layer.uid();
        let fps = p.fps.map_or(30., |t| t.seconds());
        let frame = (p.workspace.time * fps + 1e-8).floor().max(0.) as u64;
        let end = match layer.values.get("end") {
            Some(Value::Time(t)) => Some(t.seconds()),
            _ => None,
        };
        let start = match layer.values.get("start").filter(|_| !layer.is_cut()) {
            Some(Value::Time(t)) => Some(t.seconds()),
            _ => None,
        };
        let mut jump = None;
        let state = &self.state.drawing;
        let lines = vector(layer).map(Vec::as_slice).unwrap_or_default();
        let picked = |l: &Line| {
            state.selected == Some((layer.id, l.id))
                || state.also_selected.contains(&(layer.id, l.id))
        };
        let mut selected = lines.iter().filter(|l| picked(l));
        let first = selected.next();
        let marked = first
            .and_then(|l| l.style.frame)
            .or_else(|| lines.iter().find_map(|l| l.style.frame));
        let animated = over_animation(p, self.selected_index());
        let mut change = None;
        if self.screen_id() == "canvas" && (animated || marked.is_some()) {
            let direct = state.edit_cel == Some(layer.id);
            let one = first.map_or(state.one_frame || direct, |l| l.style.frame.is_some());
            let mixed = selected.any(|l| l.style.frame.is_some() != one);
            for (single, label) in [(false, "全コマ"), (true, "このコマだけ")] {
                if ui.choice(!mixed && one == single, label).clicked() {
                    let mut next = lines.to_vec();
                    for line in next.iter_mut().filter(|l| picked(l)) {
                        line.style.frame = if single { Some(frame) } else { None };
                    }
                    change = Some((single, next));
                }
            }
            if let Some(n) = marked {
                ui.label(format!("{}コマ目", n.saturating_add(1)));
                if start.is_none() && ui.button("描いたコマへ").clicked() {
                    jump = Some(n as f64 / fps);
                }
            }
        }
        if let Some((single, next)) = change {
            self.state.drawing.one_frame = single;
            self.state.drawing.edit_cel = None;
            if !next.is_empty() {
                self.save_lines(next);
            }
        }
        if start.is_some() || (self.screen_id() == "canvas" && (animated || marked.is_some())) {
            if ui.add_enabled(frame > 0, Button::new("前のコマ")).clicked() {
                jump = Some(frame.saturating_sub(1) as f64 / fps);
            }
            if ui.button("次のコマ").clicked() {
                jump = Some((frame as f64 + 1.) / fps);
            }
        }
        if let Some(t) = start {
            if ui.button("絵の先頭コマに戻る").clicked() {
                jump = Some(t)
            }
            if let Some(end) = end {
                let mut length = ((end - t) * fps).round().max(1.) as u32;
                if ui
                    .add(crate::ui::widgets::number(
                        "表示するコマ数",
                        DragValue::new(&mut length)
                            .range(1..=u32::MAX)
                            .prefix("表示 ")
                            .suffix("コマ分"),
                    ))
                    .changed()
                {
                    self.apply_ops(vec![Op::Set(
                        uid.at("end"),
                        Value::Time(frame_end(t, length, fps).into()),
                    )]);
                }
            }
        }
        if let Some(t) = jump {
            self.state.playing = false;
            crate::ui::motion::seek(self, t);
            if self.error == Layer::OUTSIDE_CEL {
                self.error.clear();
            }
            self.refresh = true;
            ui.ctx().request_repaint();
        }
    }

    fn open_caption(&mut self, edit: bool) {
        if let Some(c) = &mut self.state.drawing.caption {
            c.focus = true;
            return;
        }
        let p = self.editor.project();
        let l = &p.layers()[self.selected_index()];
        let (w, h) = p.size();
        let state = &mut self.state.drawing;
        if let Some(index) = state
            .caption_drafts
            .iter()
            .position(|c| c.target == l.id && c.edit == edit)
        {
            let mut draft = state.caption_drafts.remove(index);
            draft.focus = true;
            state.caption = Some(draft);
            return;
        }
        let number = |name: &str, default: f64| {
            if edit {
                l.values
                    .get(name)
                    .and_then(|v| v.number().ok())
                    .unwrap_or(default)
            } else {
                default
            }
        };
        self.state.drawing.caption = Some(Caption {
            target: l.id,
            edit,
            focus: true,
            text: match l.values.get("text") {
                Some(Value::Text(s)) if edit => s.clone(),
                _ => String::new(),
            },
            size: number("size", (h as f64 / 8.).clamp(12., 128.)) as f32,
            center: [
                number("position.x", w as f64 / 2.) as u32,
                number("position.y", h as f64 / 2.) as u32,
            ],
            color_history: Vec::new(),
            color: match l.values.get("color") {
                Some(Value::Color([r, g, b, _])) if edit => {
                    [*r, *g, *b].map(|v| (v * 255.).round() as u8)
                }
                _ => p.workspace.brush.color,
            },
        });
    }

    fn caption_window(&mut self, ctx: &Context) {
        let Some(mut c) = self.state.drawing.caption.take() else {
            return;
        };
        let p = self.editor.project();
        let stage = p.selected_stage();
        let target = p
            .layers()
            .iter()
            .position(|l| l.id == c.target && l.stage == stage);
        let i = target.unwrap_or_else(|| self.selected_index());
        let l = &p.layers()[i];
        let edit = c.edit
            && target.is_some()
            && l.content == Content::Raster
            && l.values.contains_key("text");
        let (w, h) = p.size();
        let mut open = true;
        let mut apply = false;
        Window::new("文字")
            .default_width(210.)
            .default_pos(ctx.content_rect().right_top() + vec2(-260., 112.))
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                if c.edit && !edit {
                    ui.label("文字の置き先　新しいレイヤー");
                }
                let field = ui.add(
                    TextEdit::singleline(&mut c.text)
                        .desired_width(210.)
                        .hint_text("ここに入力"),
                );
                #[cfg(feature = "replay")]
                crate::ui::replay::field("文字を重ねる入力欄", &field, &c.text);
                if c.focus {
                    field.request_focus();
                    c.focus = false;
                }
                ui.horizontal(|ui| {
                    let before = c.color;
                    let sample = crate::ui::widgets::swatch(ui, "文字の色", &mut c.color);
                    if sample.clicked() && crate::ui::widgets::color_open(ui.ctx()) {
                        c.color_history.push(before);
                    }
                    if !crate::ui::widgets::color_open(ui.ctx()) && !field.has_focus() {
                        while c.color_history.last() == Some(&c.color) {
                            c.color_history.pop();
                        }
                        if !c.color_history.is_empty()
                            && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z))
                        {
                            c.color = c.color_history.pop().unwrap();
                        }
                    }
                    ui.label("文字の大きさ");
                    ui.add(crate::ui::widgets::number(
                        "文字の大きさ",
                        DragValue::new(&mut c.size).range(1.0..=512.).suffix(" px"),
                    ));
                });
                ui.horizontal(|ui| {
                    ui.add(crate::ui::widgets::number(
                        "位置 X",
                        DragValue::new(&mut c.center[0]).range(0..=w).prefix("X "),
                    ));
                    ui.add(crate::ui::widgets::number(
                        "位置 Y",
                        DragValue::new(&mut c.center[1]).range(0..=h).prefix("Y "),
                    ));
                });
                let place = ui.add_enabled(
                    !c.text.trim().is_empty(),
                    Button::new(if edit {
                        "文字を更新"
                    } else {
                        "文字を置く"
                    }),
                );
                #[cfg(feature = "replay")]
                crate::ui::replay::mark("文字を置く", &place);
                apply = place.clicked();
            });
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            return;
        }
        if !open {
            if !c.text.is_empty() {
                self.state.drawing.caption_drafts.push(c);
            }
            return;
        }
        if !apply {
            self.state.drawing.caption = Some(c);
            return;
        }
        let mut tiles = c.pixels(ctx, (w, h));
        if tiles.is_empty() {
            self.error = "文字が作品の外にあります。位置か大きさを変えてください。".into();
            self.state.drawing.caption = Some(c);
            return;
        }
        let mut ops = Vec::new();
        let id = if edit {
            for k in l.tiles().keys() {
                tiles
                    .entry(*k)
                    .or_insert_with(|| Arc::new(vec![[0; 4]; 4096]));
            }
            l.uid()
        } else {
            let layer = Layer::screen(
                p.next_id(Kind::Layer).1,
                l.stage,
                "文字".into(),
                Content::Raster,
            );
            let id = layer.uid();
            ops.push(Op::Layer(Box::new(layer), i + 1));
            id
        };
        let [r, g, b] = c.color.map(|v| v as f64 / 255.);
        for (key, value) in [
            ("text", Value::Text(c.text.clone())),
            ("size", Value::Number(c.size as f64)),
            ("position.x", Value::Number(c.center[0] as f64)),
            ("position.y", Value::Number(c.center[1] as f64)),
            ("color", Value::Color([r, g, b, 1.])),
        ] {
            ops.push(Op::Set(id.at(key), value));
        }
        ops.push(Op::PatchTiles(id, tiles));
        let rev = p.revision;
        self.apply_ops(ops);
        if self.editor.project().revision == rev {
            self.state.drawing.caption = Some(c);
        } else {
            self.error.clear();
            self.reveal = true;
            self.tool(Key::B);
        }
    }
}

const FILTERS: [(bool, &str); 2] = [(false, "ピクセルを保持"), (true, "色を補間")];
const CAPTION: &str = "文字を重ねる";
const FRAME: &str = "このコマだけ描く";
fn grids(w: u32, h: u32) -> impl Iterator<Item = (u32, u32)> {
    let mut previous = (w, h);
    [2, 4, 5, 6, 8, 12, 16]
        .into_iter()
        .filter_map(move |factor| {
            let size = (w.div_ceil(factor), h.div_ceil(factor));
            let changed = size != previous;
            previous = size;
            changed.then_some(size)
        })
}
