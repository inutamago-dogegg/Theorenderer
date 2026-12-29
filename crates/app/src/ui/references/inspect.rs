use super::*;
const GOLD: Color32 = Color32::from_rgb(255, 211, 83);
pub(super) fn srgb(x: f32) -> u8 {
    (255.
        * if x <= 0.0031308 {
            12.92 * x
        } else {
            1.055 * x.powf(1. / 2.4) - 0.055
        })
    .round() as u8
}
fn histogram(ui: &mut Ui, label: &str, bins: &[f32], step: f32, unit: &str) {
    ui.label(label);
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::hover());
    let dx = r.width() / bins.len() as f32;
    for (j, &v) in bins.iter().enumerate() {
        let x = r.left() + j as f32 * dx;
        ui.painter().rect_filled(
            Rect::from_min_max(
                pos2(x, r.bottom() - v * r.height()),
                pos2(x + dx - 1., r.bottom()),
            ),
            0.,
            GOLD,
        );
    }
    if let Some(pt) = response.hover_pos() {
        let j = (((pt.x - r.left()) / dx) as usize).min(bins.len() - 1);
        response.on_hover_text(format!(
            "{:.3}{} から　{:.1}%",
            j as f32 * step,
            unit,
            bins[j] * 100.
        ));
    }
}
impl Side {
    pub(super) fn paint(&self, p: &Painter, r: Rect, tab: usize) {
        let at = |[x, y]: a::Point| r.min + r.size() * vec2(x / self.size[0], y / self.size[1]);
        if let Some(m) = &self.motion {
            for s in &m.curve {
                p.line_segment(s.path.map(at), (2., GOLD));
            }
        }
        if !self.changes.is_empty()
            && let Some(mask) = &self.mask
        {
            p.image(
                mask.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        let Some(v) = &self.data else { return };
        let spots = |list: &a::Measure<Vec<a::Spot>>, c| {
            if let Ok(list) = list {
                for spot in list.iter().take(5) {
                    let [a, b] = spot.bounds.map(at);
                    let bounds = Rect::from_two_pos(a, b);
                    p.rect_stroke(
                        bounds,
                        1.,
                        (2.5, Color32::from_black_alpha(140)),
                        StrokeKind::Inside,
                    );
                    p.rect_stroke(bounds, 1., (1.5, c), StrokeKind::Inside);
                    p.circle_filled(at(spot.center), 3., c);
                }
            }
        };
        match tab {
            0 => {
                if let Some(mask) = &self.mask {
                    p.image(
                        mask.id(),
                        r,
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        Color32::WHITE,
                    );
                }
            }
            1 => {
                spots(&v.bright, GOLD);
                spots(&v.dark, Color32::LIGHT_BLUE)
            }
            2 => {
                for j in [0, 1, 2, 3, 10, 11] {
                    if !self.guides[usize::from(j >= 10)] {
                        continue;
                    }
                    p.line_segment(
                        v.guides[j].ends.map(at),
                        (1., Color32::from_white_alpha(155)),
                    );
                }
                if self.guides[2] {
                    spots(&v.spots, GOLD)
                }
            }
            3 => {
                for &(pt, _) in v
                    .texture
                    .contours
                    .iter()
                    .step_by(v.texture.contours.len().div_ceil(600).max(1))
                {
                    p.circle_filled(at(pt), 1.6, GOLD);
                }
            }
            _ => {}
        }
    }
    pub(super) fn details(
        &mut self,
        ui: &mut Ui,
        tab: usize,
        label: &str,
        scale: f64,
        palette_bottom: &mut f32,
    ) -> Option<f64> {
        if tab == 0 {
            ui.spacing_mut().item_spacing.y = 3.;
        }
        ui.strong(label);
        if let Some(e) = self.error {
            ui.label(e);
        }
        if !self.changes.is_empty() {
            ui.label(format!("変わった部分の割合　0 ～ {scale:.2}%"));
            let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 48.), Sense::click());
            let first = self.changes.first()?.0[0];
            let last = self.changes.last()?.0[1];
            let x = |t: f64| r.left() + r.width() * ((t - first) / (last - first)) as f32;
            let mut jump = None;
            for &([a, b], area) in &self.changes {
                let top = r.bottom() - r.height() * (area / scale) as f32;
                let gap = ((x(b) - x(a)) * 0.1).min(1.5);
                ui.painter().rect_filled(
                    Rect::from_min_max(pos2(x(a) + gap, top), pos2(x(b) - gap, r.bottom())),
                    0.,
                    GOLD,
                );
                if res.clicked()
                    && res
                        .interact_pointer_pos()
                        .is_some_and(|pt| pt.x >= x(a) && pt.x <= x(b))
                {
                    jump = Some(b);
                }
            }

            ui.push_id(label, |ui| {
                ui.collapsing("測定値の詳細", |ui| {
                    ui.label("長辺384 px以内、最大48枚。色か不透明度が8/255以上変わった所");
                    for &([a, b], area) in &self.changes {
                        if ui
                            .button(format!("{a:.3} ～ {b:.3} 秒　{area:.2}%"))
                            .clicked()
                        {
                            jump = Some(b);
                        }
                    }
                })
            });
            return jump;
        }
        if let Some(m) = &self.motion {
            return ui.push_id(label, |ui| curve(ui, m)).inner;
        }
        let v = self.data.as_ref()?;
        match tab {
            0 => {
                ui.horizontal_wrapped(|ui| {
                    for (j, c) in v.palette.iter().enumerate() {
                        let [r, g, b] = c.rgb.map(srgb);
                        let button = Button::new("    ").fill(Color32::from_rgb(r, g, b)).stroke(
                            if self.color == j {
                                Stroke::new(2., RED)
                            } else {
                                Stroke::new(1., Color32::GRAY)
                            },
                        );
                        let response = ui
                            .add(button)
                            .on_hover_text(format!("#{r:02X}{g:02X}{b:02X}"));
                        response.widget_info(|| {
                            WidgetInfo::labeled(
                                Role::Button,
                                true,
                                format!("色 {} #{r:02X}{g:02X}{b:02X}", j + 1),
                            )
                        });
                        if response.is_pointer_button_down_on()
                            || response.clicked() && self.color != j
                        {
                            self.color = j;
                            self.pressing = response.is_pointer_button_down_on();
                            self.mask = None;
                        }
                    }
                });
                if let Ok(edges) = &v.boundaries {
                    for e in edges.iter().take(5) {
                        ui.horizontal(|ui| {
                            let [a, b] = e.pair.map(|i| {
                                let [r, g, b] = v.palette[i].rgb.map(srgb);
                                Color32::from_rgb(r, g, b)
                            });
                            let (pair, _) = ui.allocate_exact_size(vec2(44., 20.), Sense::hover());
                            let mut left = pair;
                            left.max.x = pair.center().x;
                            ui.painter().rect_filled(pair, 0., b);
                            ui.painter().rect_filled(left, 0., a);
                            ui.label("似た色");
                            let (track, response) = ui.allocate_exact_size(
                                vec2((ui.available_width() - 42.).max(12.), 12.),
                                Sense::hover(),
                            );
                            let x = track.left() + track.width() * e.delta.clamp(0., 1.);
                            ui.painter().hline(
                                track.x_range(),
                                track.center().y,
                                (2., ui.visuals().text_color()),
                            );
                            ui.painter().circle_filled(
                                pos2(x, track.center().y),
                                4.,
                                ui.visuals().text_color(),
                            );
                            let label =
                                format!("色 {} と色 {} の違い", e.pair[0] + 1, e.pair[1] + 1);
                            response.accessible_name(label.clone()).on_hover_text(label);
                            ui.label("違う色");
                        });
                    }
                }
                let pressed = ui.input(|i| i.pointer.primary_down()) && self.pressing;
                if !pressed && self.pressing {
                    self.mask = None;
                    self.pressing = false;
                }
                if self.mask.is_none()
                    && let Some(c) = v.palette.get(self.color)
                {
                    let img = color_mask([v.preview.width, v.preview.height], &c.mask, pressed);
                    self.mask = Some(ui.ctx().load_texture(
                        "色の場所",
                        img,
                        TextureOptions::NEAREST,
                    ));
                    ui.ctx().request_repaint();
                }
            }
            1 if v.bright.is_err() => {
                ui.label("明暗の差が小さいため、範囲を広げてください。");
            }
            2 if v.spots.is_err() => {
                ui.label("目立つ所を分けられません。範囲を広げてください。");
            }
            3 if v.texture.contours.is_empty() => {
                ui.label("輪郭が見つかりません。境目を含めて囲んでください。");
            }
            _ => {}
        }
        ui.push_id((label, tab), |ui| {
            ui.collapsing("測定値の詳細", |ui| match tab {
                0 => {
                    let numbers = ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(14., 2.);
                        for (j, c) in v.palette.iter().enumerate() {
                            let [r, g, b] = c.rgb.map(srgb);
                            ui.add(
                                Label::new(format!(
                                    "{}　#{r:02X}{g:02X}{b:02X}　{:.1}%",
                                    j + 1,
                                    c.fraction * 100.
                                ))
                                .extend(),
                            );
                        }
                    });
                    *palette_bottom = (*palette_bottom).max(numbers.response.rect.bottom());
                    if let Ok(h) = v.hue {
                        histogram(ui, "色相別の面積（無彩色を除く）", &h, 30., "°");
                    }
                    histogram(ui, "彩度別の面積", &v.chroma, 0.04, "");
                    if let Ok(edges) = &v.boundaries {
                        for e in edges.iter().take(5) {
                            ui.label(format!(
                                "{} と {} の色差（Oklab） {:.3}",
                                e.pair[0] + 1,
                                e.pair[1] + 1,
                                e.delta
                            ));
                        }
                    }
                }
                1 => {
                    histogram(ui, "暗い → 明るい（面積）", &v.light, 1. / 16., "");
                    ui.label(format!("平均の明るさ {:.1}%", v.mean * 100.));
                    if let Ok(diff) = v.contrast {
                        ui.label(format!("囲みの外との差 {:+.1} ポイント", diff * 100.));
                    }
                }
                2 => {
                    if let Ok(space) = v.space {
                        ui.label(format!("余白 {:.1}%", space * 100.));
                    }
                    if let Ok([x, y, z]) = v.features.composition {
                        ui.label(format!(
                            "左から {:.1}%　上から {:.1}%　面積 {:.1}%",
                            x * 100.,
                            y * 100.,
                            z * 100.
                        ));
                    }
                }
                _ => {
                    for (name, b) in ["細かい", "中くらい", "粗い"]
                        .into_iter()
                        .zip(v.texture.bands)
                    {
                        if let Ok(n) = b {
                            ui.label(format!("{name}模様の色差（Oklab） {n:.3}"));
                        }
                    }
                    if let Ok(w) = v.texture.widths {
                        ui.label(format!("輪郭の幅（中央値） {:.2} px", w[1]));
                    }
                    if let Ok(n) = v.texture.grain {
                        ui.label(format!("粒の強さ（明るさの差） {:.2}%", n * 100.));
                    }
                }
            })
        });
        None
    }
}
fn color_mask(size: [usize; 2], mask: &[bool], pressed: bool) -> ColorImage {
    let mut img = ColorImage::filled(size, Color32::TRANSPARENT);
    let [w, h] = size;
    for (i, px) in img.pixels_mut().iter_mut().enumerate() {
        if !mask[i] {
            continue;
        }
        let x = i % w;
        if x == 0
            || x + 1 == w
            || i < w
            || i + w >= w * h
            || !mask[i - 1]
            || !mask[i + 1]
            || !mask[i - w]
            || !mask[i + w]
        {
            *px = GOLD;
        } else if pressed {
            *px = Color32::from_rgba_unmultiplied(255, 211, 83, 110);
        }
    }
    img
}

#[test]
fn selected_color_leaves_picture_visible_and_only_fills_while_pressed() {
    let mask = [true, true, true, false].repeat(3);
    for pressed in [false, true] {
        let img = color_mask([4, 3], &mask, pressed);
        assert_eq!(img.pixels()[7], Color32::TRANSPARENT);
        assert_eq!(img.pixels()[6], GOLD);
        assert_eq!(img.pixels()[5] != Color32::TRANSPARENT, pressed);
    }
}
fn curve(ui: &mut Ui, m: &a::Motion) -> Option<f64> {
    let mut jump = None;
    if !m.issues.is_empty() {
        ui.label(
            "カメラと対象の動きを分けられない区間があります。背景を残して対象を囲んでください。",
        );
    }
    if m.curve.is_empty() {
        ui.label("追えるコマがありません。場面が切り替わらない区間を選んでください。");
        return None;
    }
    let first = m.curve.first()?.times[0];
    let last = m.curve.last()?.times[1];
    let max = m.curve.iter().map(|s| s.px_per_second).fold(0., f64::max);
    ui.label("速さ（px/秒）");
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 54.), Sense::click());
    let x = |t: f64| r.left() + r.width() * ((t - first) / (last - first)) as f32;
    for s in &m.curve {
        let y = r.bottom() - r.height() * (s.px_per_second / max.max(0.001)) as f32;
        ui.painter()
            .line_segment(s.times.map(|t| pos2(x(t), y)), (3., GOLD));
    }
    if res.clicked()
        && let Some(pt) = res.interact_pointer_pos()
    {
        jump = Some(first + (last - first) * ((pt.x - r.left()) / r.width()) as f64)
    }
    ui.horizontal_wrapped(|ui| {
        for (label, t) in [
            ("動き始め", m.start),
            ("最も速い時", m.peak),
            ("止まる時", m.stop),
        ] {
            if let Ok(t) = t
                && ui.button(label).clicked()
            {
                jump = Some(t)
            }
        }
    });
    if m.start.is_err() {
        ui.label("動きを検出できません。別の区間を選んでください。");
    }
    ui.collapsing("測定値の詳細", |ui| {
        ui.label(format!("{first:.3} ～ {last:.3} 秒　最高 {max:.1} px/秒"));
        if let Ok(t) = m.period {
            ui.label(format!("繰り返し {t:.3} 秒"));
        }
        for s in &m.curve {
            if ui
                .button(format!(
                    "{:.3} 秒　{:.1} px/秒",
                    s.times[0], s.px_per_second
                ))
                .clicked()
            {
                jump = Some(s.times[0])
            }
        }
    });
    jump
}
