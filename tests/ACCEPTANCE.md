# P0 受け入れ項目

## 作る人ができることと、確かめる試験

[軸](../docs/Theorenderer-Purpose.md)の九つの瞬間ごとに、画面の操作で最後まで通す試験を挙げる。試験は、ここか下の「失わない守り」に結び付く物から足す。

|瞬間|作る人ができること|通す試験|まだ確かめていないこと|
|---|---|---|---|
|惹かれる|絵、動画、連番を残し、好きな所に言葉を付け、後で探せる|references_roundtrip、references_follow_interest_png、references_gallery_png、references_movie、references_sequence|曲の区間と記録の再開（未検証）|
|置いてみる|線、写真、文字、3Dの物を一枚に混ぜる|one_picture_roundtrip、drawing_photo_and_title、placement_workflow|本物のペンの筆圧、日本語の変換、OSからのドロップ|
|置いてみる|レイヤー欄で光を重ねる層を追加して一度で取り消す。検索からフォルダを作る|add_light_from_layer_types_and_undo_once、search_can_add_a_layer_folder、narrow_layer_actions_fit_one_row|変更後の実行と狭い幅での見え方|
|変えてみる|描いた途中で作品名から複製し、別の作品として続きを開く|duplicate_from_title_keeps_unsaved_paint_in_a_separate_project|変更後の実行|
|眺める|作品を大きく、白黒や左右逆で見直す|view_flow、zoom_pan_layout_commands_ime|画面の色の見え方|
|変えてみる|つかんで動かし、効果や光を試し、必ず戻れる|scene_screen、drawing_workflow、drawing_cancel_and_edit|大きな作品で、筆や物が遅れずについてくるか|
|見比べる|二つの案を同じ見え方で並べ、一部だけ採る|compare_flow、take_only_opacity_from_two_changes||
|見比べる|前の形を日時と小さい絵から探し、今の絵と並べ、戻して、間違えたらまた帰れる。残した案は戻した後も比べて採れる|compare_restore_and_undo、failed_keep_preserves_picture、retained_variant_compares_and_can_be_adopted|本当の窓で、大きな作品の絵が並ぶまでの待ち|
|動かす|絵を見ながら間を直し、後の動きもついてくる|motion_beat_drag_screen、motion_beats_screen、motion_path_screen|再生の滑らかさ|
|詰める|一か所だけ直し、線や手直しが残る|drawing_region_workflow、join_picture、nodes_height||
|行き詰まる|集めた資料やAIの案を今の絵で試し、選んで採る|references_try_one_color、ask_for_another_picture|本物のAIの返事で通すこと|
|仕上げる|見たままの絵と動画を書き出し、開き直しても同じ|one_picture_roundtrip、current_picture_and_transparent_sequence、cli_matches_screen|本物のMacでの書き出し(GitHubのMacでは動画の色と長さを確認)|

本人が良いと思えるかは、試験では確かめない。

### 失わない守り

描いた物、資料、書いた言葉を失わないこと、頼んでいない物を外へ送らないことを確かめる試験は減らさない。core の保存の試験、crash_and_recover、quit_drains_old_writes_and_last_stroke、save_failure_and_reopen、review_external、references_two_windows_png、changed_pixels_stop_saving、AIに送る中身を調べる assist の試験など。

### 流し方

- 直している間は、触った所の試験だけを流す。全部は、まとまりをmainへ入れる前に、GitHubで一度流す。
- Windowsの画面の試験は、三つの仕事に分けて並べる。合わせて全部になる。
- theocore の中身は、元の Theoreate が三つのOSで試す。ここでは写しが元と同じことを origin で確かめる。
- 自作の絵を長く描き続ける final_picture_pearl と final_picture_cat は、毎回は流さない。描く、動かす、書き出す、開き直すは one_picture_roundtrip が通す。
- 窓を本当に開いて通すのは、本人に渡す前にまとめて行う。
- 部品の内側や画面の写しだけを見る試験は、上のどれかに結び付かなければ足さない。

実ウィンドウの `edit` では、道具を閉じる前と開き直した後に、キャンバス、道具、設定、レイヤー、資料の5枚が過不足なくそろうことを確認する。

自動保存の後に保存を繰り返しても、開き直したときに整理済みの版を資料の移行失敗として扱わない。`storage/clips.rs` の `migration_uses_only_retained_revisions` で確認する（未実行）。

[F0](base/ACCEPTANCE.md) ・ [F1](scene/ACCEPTANCE.md) ・ [F2](drawing/ACCEPTANCE.md) ・ [F3](motion/ACCEPTANCE.md) ・ [F4](nodes/ACCEPTANCE.md) ・ [F5](references/ACCEPTANCE.md) ・ [F6](compare/ACCEPTANCE.md)

[製品要件](../docs/Theorenderer-P0.md)第1〜3節と[普通のキー](../docs/tasks/p0-motion-keys.md)に対応する。段階4の旧依頼にあった保存確認と復旧方法の選択は、更新後の R7・R9・D80 に従い設けない。実測、環境、未検証範囲は [検証記録](VALIDATION.md) を参照。

実装のパスは `crates/` から。画面は `app/src/ui.rs` の Studio、作品は `app/src/ui/doc.rs` の Doc、核は `core/src/lib.rs`、保存は `core/src/storage.rs` と `core/src/storage/tiles.rs`。試験名は各行の自動確認の範囲を示す。実ウィンドウでの操作の合格とは別に扱う。

| 要件 | 実装箇所と操作結果 | 自動試験 |
|---|---|---|
| R1 | 画面 home・enter・open。絵、名前、日時、名前検索、移動した作品の再指定、空の一覧 | shots、management_create_and_missing、search_and_workspace_roundtrip |
| R2 | app/src/ui/creation.rs、folder.rs、ui.rs。空き番号、全選択、Enter、既定寸法と白、透明、保存先と実際のパス、入力中の検査 | new_enter_and_number、new_locations、new_validation、new_size_choices、new_composing、new_tab_order、management_create_and_missing、folder_cancel_invalid_and_create、shots |
| R1・R2・R7・R11 | ui/title.rs、core/src/storage.rs。制作画面・一覧の改名、Ctrl+K、保存と続きの保全、編集中の拒否、フォルダ変更後の再開 | new_title_roundtrip、実ウィンドウの edit、saved、pending、final |
| 接続1〜3 | app/src/ui/outside、assist/src/reply.rs、render/src/lib.rs。選んだ物だけを透明な背景で見る。許した案だけを置き、状態欄の「見る」から比較して一部を採る。案を置く操作と採る操作はそれぞれ一度で戻せる | scope_and_committed_values、connection_lifetime、all_or_nothing、propose_once_and_undo、conflict_after_manual_edit、partial_adoption、same_pixels_and_transparent_selection、stale_and_disconnected、wait_for_a_short_save、names_as_on_screen。Windows の本当の窓に Codex をつなぎ、絵を見せる、二案を置く、比べて採って戻す、切断後に断る、を通した。「選んだ物だけ」では範囲外の項目を渡さず案も増えないこと、色と高さの二か所を変える案から色だけを採れることも見た。最小化した窓、macOS、Linux、ほかの AI のソフトは未確認 |
| R3 | 作品 toolbar・canvas・history、核 Editor の begin_pressure・line_pressure・finish。筆、消しゴム、筆圧、軌跡、タイル単位の履歴 | continuous_stroke、pressure_and_diagonal、cancel_and_noop、stroke_layers_and_keys |
| R4 | 作品 layers・settings、核 Editor::edit・undo・redo。選択、追加、表示、名前、順序、削除、不透明度 | layers_and_keys、stroke_layers_and_keys、text_field_and_window_close |
| R5 | 作品 canvas・fit。ポインター中心の拡縮、移動、全体表示、物理画素への整列 | zoom_pan_layout_commands_ime（ホイールと H）、canvas_physical_pixels（等倍、縮小、拡大） |
| R6 | 作品 initial・body・reset、画面 shortcut。境界、タブの移動と閉鎖、Tab、初期配置 | dock_and_session、zoom_pan_layout_commands_ime |
| R7 | 画面 leave・finish_leave・picked、作品 flush・poll、保存 Writer・publish。最後の一筆まで非同期で残し、失敗時は移動を止めて別の場所へ保存 | switch_and_create_resume、quit_drains_old_writes_and_last_stroke、save_failure_and_reopen、text_field_and_window_close |
| R8 | 画面 open、作品 new・canvas、保存 session・read。選択、道具、設定、位置、倍率、欄、時刻を再開 | search_and_workspace_roundtrip、dock_and_session、snapshots_and_recovery、versioned_workspace_and_white |
| R9 | 保存 resume・previous・recover、作品 restore、核 Editor::restore。続きの自動再開、戻した直後に閉じても取り消し可能。破損時は保存時点と通知 | crash_and_recover、interrupted_recovery_keeps_last_publication、restore_undo_even_after_exit_and_corrupt_fallback、cleanup_preserves_undo_only_tiles |
| R10 | app/src/main.rs の run、render/src/lib.rs の compose・frame・screen・png、render/src/blend.hlsl。透過、sRGB、異常終了値と理由 | cli_matches_screen、cli_errors、incremental_equals_full、screen_and_png_background |
| R11 | 画面 shortcut・modal。Ctrl+K、コマンド名で絞り込み、キー表示、Esc | zoom_pan_layout_commands_ime、command_search_executes、shots |
| 入力と読み上げ | 画面 shortcut・home・modal、作品 toolbar・settings・name_splitters。変換中や入力欄で道具を切り替えない。見出しと操作部品を関連付ける | zoom_pan_layout_commands_ime、text_field_and_window_close、shots、canvas_physical_pixels |
| 普通のキー | 核 Motion::set、Keyframe、KeyTime、Project::value・opacity、保存 decode_keys・check_kinds・read。対象ID、項目、秒数で評価し、小数を保って描画直前に丸める。並べ替え、同時刻の更新、変更、保存後もIDを保つ。重複IDと未知の項目・時刻は拒否 | layers_and_keys、ordinary_keys_keep_ids_and_fractions、reject_duplicate_and_future_keys、cli_matches_screen |

## 保存と描画の横断確認

- 保存の8段階（準備、画素、動き、作業状態、入口の作成、照合、前版の保持、公開）と破損は failure_at_every_step、corrupt_before_publish、revisions_and_interruption、interrupted_recovery_keeps_last_publication で調べる。
- 形式の保護と続きの更新は future_formats_are_read_only、replace_broken_recovery_only、recovery_expires_only_after_publish、checkpoint_supersedes_recovery_after_cleanup。作品内の参照、丸ごとの複製と欠損は sparse_writes_and_local_references。長期の大きさは core/examples/retention.rs で別に測る。
- render/tests/probe.rs の dxil_roundtrip、egui_png、dxc_recompile、warp_draw で DXIL、egui と PNG の画素、SDK 探索パスなしの再コンパイルと診断行番号、WARP を確認する。
- 試験本体は core/src/tests.rs、app/src/ui/tests.rs、app/tests/cli.rs、render/src/lib.rs、render/tests/probe.rs。画面はウィンドウを作らず、フォルダ選択結果と入力イベントを試験側から渡す。

## 実ウィンドウでの入力再生

`node tests/replay.mjs` を通常試験と別に実行する。実装は `app/src/ui/replay.rs` と Studio の raw_input_hook。強制終了直前の同期点は `core/src/storage.rs` の Step::Publish。いずれも replay feature 限定。下表は実ウィンドウで今回確認した範囲。

|対象|入力と判定|実測|
|---|---|---|
|R1〜R7 のうち作成・編集・移動|edit で初期値のまま Enter で作品1を作り、一筆描いて上の名前をダブルクリックし「夕映えの湖」に変更し、ブラシ、E、Ctrl+Z/Y の画素を検査。レイヤー追加、描画、非表示と再表示、ドラッグ移動、日本語への改名、Alt の色取り、[ ]、不透明度ドラッグの一段取り消しを検査。Ctrl+S 後に追筆し、朝のスケッチを作成して描き、一覧の夕映えの湖から続行。時点への復帰と Ctrl+Z を画素で確認|合格|
|R8|欄の境界をドラッグし、ホイール、中ボタン、太さ変更、描画、直後の閉じる入力を再生。saved で一覧から開き、選択レイヤー、道具、ブラシ設定、倍率、位置、各欄の矩形とタブを照合|一致|
|R9|saved で続きの完了後、pending で次の続きの公開直前に強制終了。pending と final で一覧から開き、選択を求められず最後に完了した絵に戻る|合格|
|合成と CLI|通常終了と強制終了後の計3回、再起動した画面側の合成 RGBA、直前の確定状態の合成 RGBA、render の PNG を復号した全画素を照合|3回一致|
|表示倍率|一覧と制作をアプリ内で100%と150%に切り替え、自身の描画を保存|両倍率で取得|

入力は eframe の途中から渡す。OS のクリックがアプリに届くこと、OS のマウスとの結び付き、日本語入力の変換、ペンの筆圧、Windows のフォルダを選ぶ画面は未検証。

## レビュー後の回帰試験

|対象|実装と判定|試験|
|---|---|---|
|R7・R9 の同時編集|core/src/storage.rs の Writer::open と Lease が読み込み前から最後の書き込みまで OS の排他ロックを保持する。app/src/ui.rs の open は移動先を確保してから元の作品を離れる。使用中の通知を出し、現在の絵を維持する|review_exclusive、review_paths_and_copy、crash_and_recover、reopen_with_cloned_descriptors（未実行）|
|R7 の競合と R10 の読み取り|保存、続き、画面設定の入口を前回と照合。変更時は上書きせずコピーを選べる。CLI は編集ロックを取らずに描画できる|review_external、review_changed_recovery、cli_matches_screen|
|R1 の作品一覧|app/src/ui.rs の home で行を絞り、app/src/ui/preview.rs で非同期に面積平均を取る。スクロール前後の GPU テクスチャ寸法、枚数と解放、半透明の斜線を検査|review_cards、review_card_edges、shots、再生の edit-list|
|R4 の取り消し|app/src/ui/doc.rs の settings・commit_opacity でプレビューと履歴の確定を分ける。core/src/lib.rs の Editor::edit で同値の編集を除外。数値入力、矢印キー、名前、並べ替え、表示、道具の設定を確認|review_opacity、review_cancel_noop_tools、review_keyboard_numeric、review_name_order_visibility、review_unchanged_history|

## 描画画面の操作

|対象|実装と期待値|確認した試験|
|---|---|---|
|レイヤー|ui/doc/layers.rs で目、縮小画、名前の順。手前を上に表示し、挿入線、端送り、Esc、移動一回の履歴と Ctrl+K を確認|layer_drag_and_history、layer_edge_scroll、review_name_order_visibility|
|改名と設定|ダブルクリックで編集。確定、取消、変換中のキー、スライダー一操作の履歴を確認|rename_composition_shortcuts、review_opacity|
|縮小画|ui/preview.rs で筆を離してから変更した絵だけを非同期に縮小|thumbnails_only_changed|
|上の帯と欄|ui/doc.rs で履歴の矢印、見出しからの配置復帰、道具欄の幅を確認|narrow_tools_and_header、dock_and_session|
|書体|ui/fonts.rs でシステム書体の名前、太さ、代替時の文字を確認|system_faces、fallback_faces|
|太さ、色|ui/doc.rs と core の Project::sample で合成色と透明部分、履歴の保存、文字入力との分離を確認|pick_and_recent_colors、rename_composition_shortcuts、incremental_equals_full|
|重ね方を変えたレイヤーに描く|乗算、マスク、切り抜きのある重なりに一筆足し、変わったタイルだけを重ね直した絵が、全面を重ねた絵と一致し、ほかのタイルに触れないことを確認|stroke_recomposes_only_touched_tiles、blended_stroke_equals_full|

実ウィンドウでも「夕映えの湖」の空、山、湖、光を入力し、編集から再開まで52.648秒で完走した。日本語は文字イベントで渡した。

near_yellows で青だけが1違う2色を交互に描き、Alt で取った色、合成色、履歴の順と重複の有無を検査した。

## 道具の帯と画面点検

|対象|実装と確認内容|試験|
|---|---|---|
|帯・E|ui/doc/controls.rs と doc.rs。道具ごとの項目と重複、固定位置、両倍率、再開後の太さと不透明度|audit_band、audit_tool_memory|
|A|core と ui/doc/layers.rs。目で選択を変えず、非表示の描画先をその場で表示|audit_eye_and_hidden|
|B・色|ui/doc/panes.rs と controls.rs。欄別の復帰と位置、色見本からの復帰、ドラッグした色で描画、同色の重複防止|audit_color_and_panes、pick_and_recent_colors|
|C|ui/commands.rs。上下と Enter、別名、変換中の抑止、該当なし、レイヤー操作|audit_commands|
|D・一覧|ui.rs と ui/title.rs。長い名前、場所の表示、左端、検索0件、壊れた一覧、移動後のカード|audit_card_names、audit_home、management_create_and_missing|
|F・G・H|core と ui.rs。削除後の命名、書き込み中の復帰項目、復帰後の案内、Tab の表示|audit_names_and_status|
|入力と幅|ui/creation.rs と ui/doc.rs。入力枠、初期幅、倍率と幅の保持|audit_width_and_focus|


## 上の帯とスライダー

- ui.rs で切り替え先のない「制作」を外し、作品名を左に詰めた。ui/doc/controls.rs の見出しは「ブラシの太さ」または「消しゴムの太さ」と「不透明度」。audit_band は両倍率で表示数、道具ごとの読み上げ名、手のひらへの切り替え、ボタン位置を照合する。
- ui/doc.rs の tool_slider を帯とレイヤー欄で共用。shots は描画済み画像で数値までの赤と背景、太さの残りの線と背景、赤と残りの線のコントラスト比を確認する。レイヤーの不透明度は名前を維持。
- replay 機能の diameter_input_target は ui/replay.rs の click_position を使い、ブラシと消しゴムを往復して直接入力先を照合。最初の実ウィンドウ再生は途中で失敗し、修正後の再生は最後まで通った。

## OS 別の確認範囲

- render は Windows で DXIL、Linux と Mac で SPIR-V を使う。tests/shaders.mjs と render/tests/probe.rs が変換物と HLSL の照合、Naga の検証を担当する。Windows のみ実測。
- app/tests/cli.rs の portable_project は Windows の予約名、区切り、末尾のピリオドを含む表示名と Sky、sky の2層を使う。外側のフォルダは project、内部はアプリの固定名。CI の exchange で互いのフォルダを開いて PNG を再描画する。合成は同じ整数演算で、丸め差を許す理由がないため RGBA 完全一致を提案し、試験もこれを要求する。OS 間の実測は未検証。
- core/src/storage.rs の排他は File::try_lock、公開は書き込み・sync_all・再読後の rename。Unix では公開前後にディレクトリも同期する。Windows の故障注入・強制終了試験は成功。Unix のロックと耐障害性は未検証。

## F6　送る物を選び、返事の一部を残す

- 45・118　assist の Draft で物、項目、絵を外す。filtered_data と boundaries で除外した名前、値、共有材質の継承、絵、許可の上限を確認する。
- 6・7・119　runner の Provider と tree を fake_process で通す。続き先、即時保存、切断、形の崩れ、利用枠、子と孫の取りやめを調べる。
- 44・46・120〜123　reply と compare で手付けキー、光、効果、線、追加、置換、固定、競合を調べる。partial_and_conflict で保存した案を開き、一項目だけ採用して一度で戻す。
- 65・117　今回の入口は差の一覧と外の会話への文の受け渡しまで。左右の同期と接続中の会話への直接送信は対象外。

## 白紙から二枚を仕上げる

球を動かしてから筆で加筆する。比較と編集を往復しても元の物に戻れること、Escで描きかけを残さず、層を並べ替えて取り消せることを mixed_selection_cancel_and_order で確認する。 [操作と途中の絵](../docs/Theorenderer-Walkthrough.md)
作品一覧で見本を読んで選べることを shots と walkthrough で、二枚の途中の構図を tests/night.txt、tests/birds.txt の stage で記録する。今回の追加分は未検証。

- 白紙から二枚を作る（2回目、未実行）。drawing.rs の freehand_keeps_corners_and_pressure で折り返しと幅を保つ。replay の gallery と reopened、walkthrough の開いた直後と縮小図の表示後で層を見分けられるか確認する。


### 資料を手元に残して作品を渡す

未検証。設定と作品の場所に加え、THEORENDERER_SHELF に専用の一時フォルダを指定する。core の storage::clips の試験で、一画素の自作画像とメモを保存し、作品の全ファイルを読む。棚がない場合も絵と色が残り、旧作品の移行を中断しても元の内容を開けること。書き出しは private_references_stay_out_of_exports、依頼は only_confirmed_picture_reaches_work_folder で生成物を読む。

## 資料を同じ記録で直す

開いた記録の感想、囲み、同じ方法の測定を直し、同じ資料番号を保つ。連番は一件として別の作品で開ける。実装は `storage/clips.rs` と `ui/references`。保存待ちの入力は `references_revise_same_note`、二つの作品に残る文と棚で合わせた文は `two_processes_share_one_clip`、両方の幅の画面は `references_two_windows_png`、一時棚の競合と連番は `storage::clips::tests` で確認する。未実行。

## 操作検索とキー

操作を探して同じキーで実行できること。実装は `ui/bindings.rs` と `ui/commands.rs`。表の全割り当ては `printed_bindings_resolve_in_each_scope`、画面の切り替えと割り当て変更は `ui/tests.rs` で調べる。実行は未確認。

## 資料を絵で探す

資料一覧（`ui/tests/references.rs`）の `references_gallery_png` で自作画像100枚を貼り付け、1280×800 の通常幅と左欄を広げた状態、620×800 の一覧で別々の縮小図を押す。選択前後の行の位置、広げた欄の挿入線と Esc での中止も調べる。表示された資料の番号と画像の読み込みを確認する。`list_only_shows_last_legacy_version` で感想を変えた二つの番号から新しい一件だけが残ることを確認する。未実行。

## 作品を開き直して動画と見比べる

白紙からの再開は `one_picture_roundtrip` で節目の名前を作った欄を閉じずに引く。MP4が毎秒30枚で6.2秒になり、先頭・節目・その後・末尾が本編と対応するかを調べる。再開前後の四枚、動き、二案、手で短くした範囲を照合する。範囲を延ばして取り消す操作は current_picture_and_transparent_sequence、動画と連番の枚数と末尾・先頭の往復は `end_matches_the_last_exported_frame` で調べる。[操作手順](../docs/Theorenderer-Walkthrough.md)。未実行。

## 絵を描きながら資料の曲を聴き直す

`crates/song` の `repeat_only_selected_samples` で区間外の標本が混ざらないこと、`heard_clock_seek_stop_and_reconnect` で先読み中の位置と停止、`worker_reopens_at_last_heard_frame` で出力を失っても続きが残ることを調べる。資料画面に接続。実機での聴取は未検証。

## 線を残して球を置く（D86）

scene.rs で新しい3Dの層を線の後ろに入れる。draw_over_new_ball_and_continue で球の前に線が残り、Bで同じ層に描き足せるか、one_picture_roundtrip で並べ替えずに保存して再開できるかを調べる。未実行。

### D88　曲から浮かんだ画を残す

資料の画面で自作波を読み、範囲と言葉を残す。references_song_replay_range_png で取り消し、やり直し、保存、再開後の無音と記録を押したときの再生範囲、狭い画面を確認する。references_song_unsupported_and_missing_keep_words で未対応の形式での秒数入力、原本がないときの表示、同じ曲を戻した後の記録を確認する。出力は Player::silent を使う。実行、画像、実機の聴取は未検証。

保存側は `interrupted_song_can_be_added_without_disturbing_another_copy` で別の窓の写しと旧版の作業場所を守り、ロック解放後にすぐ追加できることを調べる。`only_identical_audio_restores_the_original_and_keeps_the_interval` で同じ大きさの別の音を拒み、同じ音でだけ原本が戻り、題・並び順・範囲・言葉が残ることを調べる。未実行。

### D88　鳴らしたまま描く

資料の曲の一行（app の references/song/bar.rs）を無音の Player::silent で調べる。references_song_draw_and_listen_png は途中から鳴らして線を描き、先頭への移動、停止、再開、Space、閉じるを操作し、出力位置、線、選択、倍率、位置、取り消しを確認する。references_song_bar_narrow_png は曲名と各ボタンの収まりと波形への戻りを、references_song_stops_when_switching_projects は前の作品の出力停止を確認する。実行、画像、実機での聴取と筆の遅れは未検証。

## 白紙から書き出した絵を見直す

制作中に選んだ光の変化、カメラの動き、別案から採った波の濃さが出力に残るかを、画面試験 walk_three_pictures で調べる。操作と判定は[検証記録](VALIDATION.md#白紙から書き出した絵を見直す)を参照。未実行。
