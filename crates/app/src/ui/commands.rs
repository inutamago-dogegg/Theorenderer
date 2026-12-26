use super::*;
use doc::Tab;
#[derive(Clone, Copy)]
enum Action {
    New,
    Open,
    Home,
    Title,
    Tool(&'static registry::Tool),
    Custom(registry::Run),
    Save,
    Restore,
    Undo,
    Redo,
    Solo,
    Fit,
    Reset,
    Pane(&'static Tab),
    Add,
    Delete,
    Toggle,
    Move(bool),
}
impl Studio {
    pub(super) fn commands(&mut self, ui: &mut Ui) {
        use Action::*;
        let ctx = ui.ctx().clone();
        ui.heading("操作を検索");
        let (up, down, enter) = ctx.input_mut(|i| {
            let mut key = |key| i.consume_key(Modifiers::NONE, key);
            (key(Key::ArrowUp), key(Key::ArrowDown), key(Key::Enter))
        });
        let hint = "操作名を入力（例　レイヤーを追加）";
        let r = ui.add(
            TextEdit::singleline(&mut self.command)
                .align(Align2::LEFT_CENTER)
                .hint_text(hint)
                .desired_width(400.),
        );
        ctx.accesskit_node_builder(r.id, |n| n.set_label(hint));
        if self.focus || r.changed() {
            self.choice = 0;
        }
        if self.focus || up || down || enter {
            r.request_focus();
            self.focus = false;
        }
        let query = self.command.trim().to_lowercase();
        let mut list = Vec::new();
        let mut add = |act: Action, name: &str, key: &str, aliases: &str| {
            if format!("{name} {key} {aliases}")
                .to_lowercase()
                .contains(&query)
            {
                let label = if key.is_empty() {
                    name.to_string()
                } else {
                    format!("{name}    {key}")
                };
                list.push((act, label));
            }
        };
        add(New, "新しい作品", "", "新規 作成 作品を新しく作る new");
        add(Open, "作品フォルダを開く", "", "作品を開く open");
        if let Some(d) = &self.doc {
            add(Title, "作品名を変更", "", "改名 rename");
            for t in &REG.tools {
                add(Tool(t), t.name, t.key.name(), t.aliases)
            }
            for c in REG
                .commands
                .iter()
                .filter(|c| c.screen.is_none_or(|s| s == d.screen_id()))
            {
                let key = c.key.map(|k| ctx.format_shortcut(&k)).unwrap_or_default();
                add(Custom(c.run), c.name, &key, "")
            }
            add(Save, "保存", shortcut!("", "S"), "save");
            if d.editor.can_undo() {
                add(
                    Undo,
                    "元に戻す",
                    shortcut!("", "Z"),
                    "undo 取り消し 取消 戻る",
                );
            }
            if d.editor.can_redo() {
                add(Redo, "やり直す", shortcut!("", "Y"), "redo やり直し");
            }
            if d.dirty {
                add(Restore, &d.restore_label(), "", "保存した時点に戻す 復元");
            }
            let i = d.selected_index();
            let layers = d.editor.project().layers();
            let l = &layers[i];
            let name = &l.name;
            add(Add, "レイヤーを追加", "", "新規 layer add");
            if layers.len() > 1 {
                add(
                    Delete,
                    &format!("『{name}』を削除"),
                    "",
                    "レイヤーを削除 delete",
                );
            }
            add(
                Toggle,
                &format!("『{name}』を{}", if l.visible { "隠す" } else { "表示" }),
                "",
                "レイヤーの表示を切り替え 非表示 visibility",
            );
            if i + 1 < layers.len() {
                add(
                    Move(true),
                    &format!("『{name}』を一つ上へ"),
                    "",
                    "レイヤーを上へ",
                );
            }
            if i > 0 {
                add(
                    Move(false),
                    &format!("『{name}』を一つ下へ"),
                    "",
                    "レイヤーを下へ",
                );
            }
            for tab in REG
                .panes
                .iter()
                .map(|p| &p.tab)
                .filter(|t| **t != Tab::Canvas)
            {
                add(Pane(tab), &tab.show_label(), "", "開く");
            }
            add(
                Solo,
                if d.solo {
                    "編集画面に戻る"
                } else {
                    "作品だけを表示"
                },
                "Tab",
                "全画面",
            );
            add(Fit, "全体を表示", "", "fit");
            add(Reset, "画面配置をリセット", "", "配置を初期状態に戻す");
            add(Home, "作品一覧に戻る", "", "home");
        }
        if list.is_empty() {
            ui.label(format!("「{}」に一致する操作はありません", self.command));
            return;
        }
        self.choice = self.choice.min(list.len() - 1);
        if down {
            self.choice = (self.choice + 1) % list.len();
        }
        if up {
            self.choice = (self.choice + list.len() - 1) % list.len();
        }
        let mut execute = enter.then_some(list[self.choice].0);
        let height = (ctx.content_rect().height() - 164.).clamp(80., 390.);
        ScrollArea::vertical().max_height(height).show(ui, |ui| {
            for (idx, (act, name)) in list.into_iter().enumerate() {
                let enabled = !matches!(act, Restore) || !self.doc.as_ref().unwrap().waiting();
                let hit = ui
                    .add_enabled(
                        enabled,
                        Button::selectable(idx == self.choice, &name).truncate(),
                    )
                    .on_hover_text(&name);
                if idx == self.choice && (up || down || r.changed()) {
                    hit.scroll_to_me(None);
                }
                if hit.clicked() {
                    execute = Some(act);
                }
            }
        });
        let Some(action) = execute else { return };
        if matches!(action, Restore) && self.doc.as_ref().unwrap().waiting() {
            return;
        }
        self.dialog = None;
        match action {
            New => self.leave(Exit::New),
            Open => self.pick_open(),
            Home => self.leave(Exit::Home),
            action => {
                let d = self.doc.as_mut().unwrap();
                match action {
                    Title => {
                        d.solo = false;
                        self.title
                            .begin(d.path.clone(), d.editor.project().name.clone());
                    }
                    Tool(t) => d.activate(t),
                    Custom(run) => run(d),
                    Save => d.write(Mode::Save),
                    Restore => d.restore(),
                    Undo => d.history(true),
                    Redo => d.history(false),
                    Solo => d.solo = !d.solo,
                    Fit => d.fit(),
                    Reset => d.reset(),
                    Pane(tab) => d.show_pane(tab.clone()),
                    Add => d.add_layer(),
                    Delete => d.edit(Edit::Delete),
                    Toggle => d.toggle(d.editor.project().workspace.selected),
                    Move(up) => d.move_selected(up),
                    _ => unreachable!(),
                }
            }
        }
    }
}
