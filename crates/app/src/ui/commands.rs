use super::*;
use doc::Tab;
#[derive(Clone, Copy)]
enum Action {
    New,
    Open,
    Home,
    Title,
    Card(usize, &'static str),
    Bound(usize, Option<Pos2>),
    Restore,
    Past,
    Ask,
    Outside,
    Folder,
    CopyProject,
    Export,
    PlacePhoto,
    CopyLayer,
    Solo,
    Fit,
    Reset,
    Pane(&'static Tab),
    Add,
    Arrange,
    ObjectMenu,
    ObjectSection(&'static str),
    Delete,
    Toggle,
    Move(bool),
}
impl Studio {
    pub(super) fn commands(&mut self, ui: &mut Ui) {
        use Action::*;
        let ctx = ui.ctx().clone();
        ui.heading("操作を検索")
            .on_hover_text(bindings::label(&ctx, "commands"));
        let (up, down, enter) = ctx.input_mut(|i| {
            let mut key = |key| i.consume_key(Modifiers::NONE, key);
            (key(Key::ArrowUp), key(Key::ArrowDown), key(Key::Enter))
        });
        let hint = "操作名やキーで検索（例　保存）";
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
                list.push((act, name.to_owned(), key.to_owned()));
            }
        };
        add(
            New,
            "新しい作品",
            &bindings::label(&ctx, "new"),
            "新規 作成 作品を新しく作る new",
        );
        add(Open, "作品フォルダを開く", "", "作品を開く open");
        if self.doc.is_none() && !query.is_empty() {
            for (i, r) in self.recent.iter().enumerate() {
                if self.gallery.busy(&r.path).is_some() {
                    continue;
                }
                for &item in gallery::actions(r.missing(&["project.json"])) {
                    add(
                        Card(i, item),
                        &format!("{}　「{}」", item, r.name),
                        "",
                        if item == "複製" {
                            "写す コピー"
                        } else {
                            ""
                        },
                    );
                }
            }
        }
        if let Some(d) = &self.doc {
            add(
                Export,
                "書き出す",
                "",
                "書き出し 保存先 PNG MP4 動画 連番 静止画 素材ごと別の場所にコピー 使っていない素材を片付ける",
            );
            add(Title, "作品名を変更", "", "改名 rename");
            add(
                Outside,
                "いつものAIソフトをつなぐ",
                "",
                "外部からの操作 接続 切断 CLI MCP",
            );
            add(Folder, "フォルダを表示", "", "場所");
            add(CopyProject, "別の場所にコピーを保存", "", "別名");
            if matches!(d.screen_id(), "canvas" | "scene") {
                add(Ask, "AIに頼む", "", "依頼 Codex");
            }
            add(PlacePhoto, "画像を配置", "", "写真");
            add(Past, "前の形", "", "履歴 戻す");
            let mut scopes = d.scopes(&ctx);
            // 検索結果にマウスを移しても、開いた場所の操作を選ぶ。
            scopes.retain(|&scope| scope != "graph");
            let graph = self.graph_commands.is_some();
            if graph {
                scopes.insert(0, "graph");
            }
            for (index, row) in self.bindings.rows().iter().enumerate() {
                let id = row.id.as_str();
                if matches!(id, "new" | "commands" | "solo" | "fit")
                    || id == "undo" && !d.can_undo()
                    || id == "redo" && !d.editor.can_redo()
                    || id == "paste" && !graph && !scopes.contains(&"clipboard")
                    || graph && !d.state.nodes.available(id)
                    || !graph
                        && (id == "duplicate" || id == "delete" && !scopes.contains(&"points"))
                        && scene::selected(d).is_empty()
                {
                    continue;
                }
                let active = row.scopes.is_empty()
                    || row.scopes.iter().any(|s| scopes.contains(&s.as_str()));
                let tool = REG.tools.iter().any(|t| t.id == id);
                if !active && !tool {
                    continue;
                }
                let key = if active {
                    self.bindings.active_label(id, &scopes)
                } else {
                    String::new()
                };
                let words = format!(
                    "{id} {} {}",
                    row.words.join(" "),
                    match id {
                        "undo" => "取消 戻る",
                        "redo" => "やり直し",
                        _ => "",
                    }
                );
                let name = match id {
                    "delete" if graph => "選んだ計算や線を削除",
                    "delete" if scopes.contains(&"points") => "選んだ時間のキーを削除",
                    "delete" => "選んだ立体を削除",
                    "duplicate" if graph => "選んだ計算を複製",
                    "duplicate" => "選んだ立体を複製",
                    _ => &row.name,
                };
                add(Bound(index, self.graph_commands), name, &key, &words);
            }
            if d.dirty {
                add(Restore, &d.restore_label(), "", "保存した時点に戻す 復元");
            }
            let i = d.selected_index();
            let layers = d.editor.project().layers();
            let l = &layers[i];
            let name = &l.name;
            if matches!(
                l.content,
                theo_core::Content::Raster | theo_core::Content::Vector(_)
            ) {
                add(CopyLayer, "選んだレイヤーを複製", "", "層 コピー");
            }
            add(Add, "レイヤーを追加", "", "新規 layer add");
            add(
                Arrange,
                "並べる",
                "",
                "並べ方 一つだけ直す 形 列 間隔 曲線 格子 円",
            );
            if d.screen_id() == "scene" && !scene::selected(d).is_empty() {
                add(
                    ObjectMenu,
                    "物を追加",
                    "",
                    "立体 3D 球 箱 平面 円柱 円錐 輪",
                );
            }
            if !d.state.selection.is_empty()
                && d.state
                    .selection
                    .iter()
                    .all(|id| id.0 == theo_core::Kind::Object)
                && matches!(d.screen_id(), "canvas" | "scene")
            {
                for (title, words) in [
                    ("色", "明るい色 暗い色 枠の中を二色にする RGBA"),
                    ("形の細部", "細部の量"),
                    ("姿勢", "姿勢の控え"),
                    ("その他", "物の設定"),
                ] {
                    add(ObjectSection(title), title, "", words);
                }
            }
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
                &bindings::label(&ctx, "solo"),
                "全画面",
            );
            add(Fit, "全体を表示", &bindings::label(&ctx, "fit"), "fit");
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
            for (idx, (act, name, key)) in list.into_iter().enumerate() {
                let enabled = !matches!(act, Restore) || !self.doc.as_ref().unwrap().waiting();
                let row = Button::selectable(idx == self.choice, &name)
                    .right_text(&key)
                    .min_size(vec2(ui.available_width(), 0.))
                    .truncate();
                let hit = ui
                    .add_enabled(enabled, row)
                    .on_hover_text(format!("{name}  {key}").trim_end());
                // 左右に分けた操作名とキーを、読み上げでは一つの名前にする。
                ctx.accesskit_node_builder(hit.id, |node| {
                    node.set_label(if key.is_empty() {
                        name
                    } else {
                        format!("{name}    {key}")
                    });
                });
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
            Card(i, item) => self.card_action(self.recent[i].entry.clone(), item),
            action => {
                let d = self.doc.as_mut().unwrap();
                match action {
                    Export => d.export.open = true,
                    Title => {
                        d.solo = false;
                        self.title
                            .begin(d.path.clone(), d.editor.project().name.clone());
                    }
                    Bound(index, graph) => d.run_key(&self.bindings.rows()[index].id, graph),
                    Restore => d.restore(),
                    PlacePhoto => d.place_photo(),
                    CopyLayer => d.duplicate_drawing(false),
                    Outside => d.outside.open = true,
                    Ask => d.state.compare.ask.open = true,
                    CopyProject => self.picker.start(Purpose::Copy, self.projects.clone()),
                    Folder => {
                        if let Err(e) = gallery::reveal(&d.path) {
                            d.error = reason(&e);
                        }
                    }
                    Past => d.visit("past"),
                    Solo => d.solo = !d.solo,
                    Fit => d.fit_view(),
                    Reset => d.reset(),
                    Pane(tab) => d.show_pane(tab.clone()),
                    Arrange => d.visit("nodes"),
                    ObjectMenu => {
                        d.show_pane(Tab::Layers);
                        d.state.scene.open_add = true;
                    }
                    ObjectSection(title) => {
                        d.show_pane(Tab::Settings);
                        d.state.scene.reveal_section(title);
                    }
                    Add if d.screen_id() == "scene" => d.add_drawing_layer(false),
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
