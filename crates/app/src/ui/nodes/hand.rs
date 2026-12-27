use super::*;
use render::hand;
type Trial = std::thread::JoinHandle<std::io::Result<ColorImage>>;
#[derive(Default)]
pub(super) struct Draft {
    selected: usize,
    examples: [Example; 3],
}
#[derive(Default)]
struct Example {
    source: Option<String>,
    task: Option<Trial>,
    picture: Option<TextureHandle>,
    trial_frame: Option<(u64, Obj, theo_core::Time, f32)>,
    error: String,
    changed: bool,
}
const EXAMPLES: [(&str, &str); 3] = [
    ("ぼかし", hand::BLUR),
    ("材質", hand::MATERIAL),
    ("透ける文字", hand::GLASS),
];
impl Draft {
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        p: &Project,
        f: &theo_core::Frame,
        id: KeyId,
        input: f32,
    ) {
        ui.collapsing("今の絵で HLSL を試す", |ui| {
            ui.label(format!(
                "入力 x = {input:.3}　画像と背景は今の絵、深度は 0.5 です。"
            ));
            ui.label("下書きと試し描きは作品に保存されません。");
            ui.horizontal_wrapped(|ui| {
                for (i, (name, _)) in EXAMPLES.iter().enumerate() {
                    ui.selectable_value(&mut self.selected, i, *name);
                }
            });
            let i = self.selected;
            if i == 2 {
                ui.label("今の絵の不透明な部分すべてにかかります。");
            }
            let editor = Id::unique(("nodes.hand", &f.project, id, i));
            self.examples[i].show(ui, p, f, input, editor, EXAMPLES[i].1);
        });
    }
}
impl Example {
    fn matches_trial(&self, stamp: u64, stage: Obj, time: theo_core::Time, input: f32) -> bool {
        self.trial_frame.is_some_and(|(saved, scene, at, x)| {
            saved == stamp && scene == stage && at.compare(time).is_eq() && x == input
        })
    }

    fn text(&mut self, initial: &str) -> &mut String {
        self.source.get_or_insert_with(|| initial.into())
    }
    fn show(
        &mut self,
        ui: &mut Ui,
        p: &Project,
        f: &theo_core::Frame,
        input: f32,
        editor: Id,
        initial: &str,
    ) {
        if ui
            .add(
                TextEdit::multiline(self.text(initial))
                    .id(editor)
                    .code_editor()
                    .desired_rows(9)
                    .desired_width(f32::INFINITY),
            )
            .changed()
        {
            self.changed = true;
            self.error.clear();
        }
        if self.task.as_ref().is_some_and(|t| t.is_finished()) {
            match self.task.take().unwrap().join() {
                Ok(Ok(image)) => {
                    self.picture = Some(ui.ctx().load_texture("HLSL", image, Default::default()));
                    self.error.clear();
                }
                Ok(Err(e)) => self.error = e.to_string(),
                Err(_) => {
                    self.error = "描けませんでした。関数を短くしてもう一度お試しください。".into()
                }
            }
        }
        if self.task.is_some() {
            ui.label("試し描き中…");
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        } else if ui.button("この関数で試し描き").clicked() {
            let project = p.clone();
            let stage = f.stage;
            let time = f.time;
            let source = self.text(initial).clone();
            self.error.clear();
            match std::thread::Builder::new().spawn(move || {
                let size = project.size();
                let image = render::Renderer::new()?.frame_at(&project, stage, time)?;
                let out = hand::preview(
                    &source,
                    hand::Picture {
                        size,
                        image: &image,
                        background: &image,
                        depth: &vec![0.5; image.len() / 4],
                        input,
                        seconds: time.seconds() as f32,
                    },
                )?;
                Ok(ColorImage::from_rgba_unmultiplied(
                    [size.0 as usize, size.1 as usize],
                    &out,
                ))
            }) {
                Ok(t) => {
                    self.changed = false;
                    self.trial_frame = Some((f.render_stamp(), stage, time, input));
                    self.task = Some(t);
                    ui.ctx().request_repaint();
                }
                Err(e) => self.error = e.to_string(),
            }
        }
        if !self.error.is_empty() {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "試し描きに失敗しました。下書きは残っています。",
            );
            ui.label(&self.error);
        }
        if let Some(t) = &self.picture {
            if self.changed
                || self.task.is_some()
                || !self.error.is_empty()
                || !self.matches_trial(f.render_stamp(), f.stage, f.time, input)
            {
                ui.label("前の試し描き");
            }
            let size = t.resolution_vec2();
            ui.image((t.id(), size * (ui.available_width() / size.x).min(1.0)));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trial_depends_on_scene_time_and_input() {
        let scene = theo_core::FIRST;
        let other = Obj(scene.0, scene.1 + 1);
        let example = Example {
            trial_frame: Some((7, scene, 0.5.into(), 1.)),
            ..Default::default()
        };
        assert!(example.matches_trial(7, scene, 0.5.into(), 1.));
        assert!(!example.matches_trial(8, scene, 0.5.into(), 1.));
        assert!(!example.matches_trial(7, other, 0.5.into(), 1.));
        assert!(!example.matches_trial(7, scene, 0.6.into(), 1.));
        assert!(!example.matches_trial(7, scene, 0.5.into(), 2.));
    }

    #[test]
    fn switching_examples_keeps_edits_and_blank_text() {
        let mut draft = Draft::default();
        draft.examples[0].text(hand::BLUR).clear();
        draft.examples[1].text(hand::MATERIAL).push_str("// test");
        assert_eq!(draft.examples[2].text(hand::GLASS).as_str(), hand::GLASS);
        assert!(draft.examples[0].text(hand::BLUR).is_empty());
        assert!(draft.examples[1].text(hand::MATERIAL).ends_with("// test"));
    }
}
