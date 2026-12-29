# 作品を作る操作と試験の範囲

[機能一覧](../docs/Theorenderer-Feature-List.md)から各操作に関係する試験を探せる。以下の冒頭はP0の範囲。

## 白紙から動画とPNGまで

仕上げた絵を開き直しても、動画や一枚のPNGにしても、同じ時刻に同じ絵が見えるかを確かめる。Windows で `node tests/replay.mjs walk` を使う（[2026-12-29に通過](VALIDATION.md#2026-12-29の実測)）。実際の窓を前面に出す。マウスは動かさず、窓へのペン入力と egui の操作を使う。文字は確定した文字列を入れる。日本語変換は別の `input` で調べる。

[Krita の起動画面](https://docs.krita.org/en/user_manual/getting_started/starting_krita.html)は新規と既存の作品を開く入口を並べ、新規から作成まで2操作。こちらは作品一覧の「新しい作品」から「ドット絵」を選び、作成まで3操作。寸法を変えなければ2操作。

筆で線を引き、文字と箱を置く。「設定」の「形」で面を押し出し、一度取り消してやり直す。高さを先頭と0.5秒に記録し、Ctrl+Sで保存する。作品一覧から開き直し、動画、一枚の順に書き出す。入力列ではクリック23回（面の選択を含む）、ペン1本、ドラッグ2回、キー22回（右矢印15回を含む）、文字入力1回。実測値ではない。

320×240、毎秒30枚、6秒の動画を最後まで読み、180枚あるかを調べる。再開後とPNGは保存時の0.5秒の合成画像に対し全画素一致を求める。動画は同じ時刻のRGBA各成分の平均絶対差が2以下で、先頭と0.5秒がそれぞれ相手の絵より自分の絵に近いことを調べる。動画の書き出し後に窓の写真を1280×800と860×600で撮り、寸法を調べる。狭い窓のまま「一枚」を選び、PNGを書き出す。

組み立てを含めて5分以内に打ち切る。試験用の作品、設定、書き出し、写真は終了時に消す。失敗した窓の写真だけ残す場合は `--keep-failure` を付ける。窓を描けない場合は写真を残せない。

## 作る人ができることと、確かめる試験

[軸](../docs/Theorenderer-Purpose.md)の九つの瞬間ごとに、画面の操作で最後まで通す試験を挙げる。試験は、ここか下の「失わない守り」に結び付く物から足す。

|瞬間|作る人ができること|通す試験|まだ確かめていないこと|
|---|---|---|---|
|惹かれる|絵、動画、連番を残し、好きな所に言葉を付け、後で探せる|references_roundtrip、references_follow_interest_png、references_gallery_png、references_movie、references_sequence|曲の区間と記録の再開（未検証）|
|置いてみる|線、写真、文字、3Dの物を一枚に混ぜる|one_picture_roundtrip、drawing_photo_and_title、placement_workflow|本物のペンの筆圧、日本語の変換、OSからのドロップ|
|置いてみる|レイヤー欄で光を重ねる層を追加して一度で取り消す。検索からフォルダを作る|add_light_from_layer_types_and_undo_once、search_can_add_a_layer_folder、narrow_layer_actions_fit_one_row|変更後の実行と狭い幅での見え方|
|変えてみる|描いた途中で作品名から複製し、別の作品として続きを開く|duplicate_from_title_keeps_unsaved_paint_in_a_separate_project|変更後の実行|
|眺める|作品を大きく、白黒や左右逆で見直す|view_flow、zoom_pan_layout_commands_ime|画面の色の見え方|
|変えてみる|つかんで動かし、効果や光を試し、必ず戻れる|scene_screen、drawing_workflow、drawing_cancel_and_edit、`replay.mjs brush`（筆の追従）、`brush-report.test.mjs`（条件別の集計）|通常・plain・poll の比較と中断時の集計試験は未実行。実機のペンと物の移動は未測定|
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

実装のパスは `crates/` から。自動試験と、実際の窓での入力再生は分けて扱う。

| 要件 | 実装箇所と操作結果 | 自動試験 |
|---|---|---|
| R1 | 画面 home・enter・open。絵、名前、日時、名前検索、移動した作品の再指定、空の一覧 | shots、management_create_and_missing、search_and_workspace_roundtrip |
| R2 | app/src/ui/creation.rs、folder.rs、ui.rs。空き番号、全選択、Enter、既定寸法と白、透明、保存先と実際のパス、入力中の検査 | new_enter_and_number、new_locations、new_validation、new_size_choices、new_composing、new_tab_order、management_create_and_missing、folder_cancel_invalid_and_create、shots |
| R1・R2・R7・R11 | ui/title.rs、core/src/storage.rs。制作画面・一覧の改名、Ctrl+K、保存と続きの保全、編集中の拒否、フォルダ変更後の再開 | new_title_roundtrip、実ウィンドウの edit、saved、pending、final |
| 接続1〜3 | 許した範囲だけを見せ、案を置き、一部を採って戻す。切断後の依頼は断る | scope_and_committed_values、connection_lifetime、all_or_nothing、propose_once_and_undo、conflict_after_manual_edit、partial_adoption、same_pixels_and_transparent_selection、stale_and_disconnected、wait_for_a_short_save、names_as_on_screen |
| R3 | 筆、消しゴム、筆圧、軌跡、タイル単位の履歴 | continuous_stroke、pressure_and_diagonal、cancel_and_noop、stroke_layers_and_keys |
| R4 | 作品 layers・settings、核 Editor::edit・undo・redo。選択、追加、表示、名前、順序、削除、不透明度 | layers_and_keys、stroke_layers_and_keys、text_field_and_window_close |
| R5 | 作品 canvas・fit。ポインター中心の拡縮、移動、全体表示、物理画素への整列 | zoom_pan_layout_commands_ime（ホイールと H）、canvas_physical_pixels（等倍、縮小、拡大） |
| R6 | 作品 initial・body・reset、画面 shortcut。境界、タブの移動と閉鎖、Tab、初期配置 | dock_and_session、zoom_pan_layout_commands_ime |
| R7 | 最後の一筆まで非同期で残し、失敗時は移動を止めて別の場所へ保存 | switch_and_create_resume、quit_drains_old_writes_and_last_stroke、save_failure_and_reopen、text_field_and_window_close |
| R8 | 画面 open、作品 new・canvas、保存 session・read。選択、道具、設定、位置、倍率、欄、時刻を再開 | search_and_workspace_roundtrip、dock_and_session、snapshots_and_recovery、versioned_workspace_and_white |
| R9 | 保存 resume・previous・recover、作品 restore、核 Editor::restore。続きの自動再開、戻した直後に閉じても取り消し可能。破損時は保存時点と通知 | crash_and_recover、interrupted_recovery_keeps_last_publication、restore_undo_even_after_exit_and_corrupt_fallback、cleanup_preserves_undo_only_tiles |
| R10 | app/src/main.rs の run、render/src/lib.rs の compose・frame・screen・png、render/src/blend.hlsl。透過、sRGB、異常終了値と理由 | cli_matches_screen、cli_errors、incremental_equals_full、screen_and_png_background |
| R11 | 画面 shortcut・modal。Ctrl+K、コマンド名で絞り込み、キー表示、Esc | zoom_pan_layout_commands_ime、command_search_executes、shots |
| 入力と読み上げ | 変換中や入力欄で道具を切り替えない。見出しと操作部品を関連付ける | zoom_pan_layout_commands_ime、text_field_and_window_close、shots、canvas_physical_pixels |
| 普通のキー | 対象ID、項目、秒数で評価し、小数を保って描画直前に丸める。並べ替え、同時刻の更新、変更、保存後もIDを保つ。重複IDと未知の項目・時刻は拒否 | layers_and_keys、ordinary_keys_keep_ids_and_fractions、reject_duplicate_and_future_keys、cli_matches_screen |

## 保存と描画の横断確認

- 保存の8段階（準備、画素、動き、作業状態、入口の作成、照合、前版の保持、公開）と破損は failure_at_every_step、corrupt_before_publish、revisions_and_interruption、interrupted_recovery_keeps_last_publication で調べる。
- 形式の保護と続きの更新は future_formats_are_read_only、replace_broken_recovery_only、recovery_expires_only_after_publish、checkpoint_supersedes_recovery_after_cleanup。作品内の参照、丸ごとの複製と欠損は sparse_writes_and_local_references。長期の大きさは core/examples/retention.rs で別に測る。
- render/tests/probe.rs の dxil_roundtrip、egui_png、dxc_recompile、warp_draw で DXIL、egui と PNG の画素、SDK 探索パスなしの再コンパイルと診断行番号、WARP を確認する。
- 画面試験は入力イベントとフォルダ選択結果を渡す。実際の窓を使う確認は次節に分ける。

## 実ウィンドウでの入力再生

`node tests/replay.mjs` の edit、saved、pending、final は実際の窓に入力を渡すシナリオ名。下表は再生時の判定項目。

|対象|入力と判定|シナリオ|
|---|---|---|
|R1〜R7 のうち作成・編集・移動|edit で初期値のまま Enter で作品1を作り、一筆描いて上の名前をダブルクリックし「夕映えの湖」に変更し、ブラシ、E、Ctrl+Z/Y の画素を検査。レイヤー追加、描画、非表示と再表示、ドラッグ移動、日本語への改名、Alt の色取り、[ ]、不透明度ドラッグの一段取り消しを検査。Ctrl+S 後に追筆し、朝のスケッチを作成して描き、一覧の夕映えの湖から続行。時点への復帰と Ctrl+Z を画素で確認|edit|
|R8|欄の境界をドラッグし、ホイール、中ボタン、太さ変更、描画、直後の閉じる入力を再生。saved で一覧から開き、選択レイヤー、道具、ブラシ設定、倍率、位置、各欄の矩形とタブを照合|edit、saved|
|R9|saved で続きの完了後、pending で次の続きの公開直前に強制終了。pending と final で一覧から開き、選択を求められず最後に完了した絵に戻る|saved、pending、final|
|合成と CLI|通常終了と強制終了後の計3回、再起動した画面側の合成 RGBA、直前の確定状態の合成 RGBA、render の PNG を復号した全画素を照合|saved、pending、final|
|表示倍率|一覧と制作をアプリ内で100%と150%に切り替え、自身の描画を保存|edit|

入力は eframe の途中から渡す。OS のクリックがアプリに届くこと、OS のマウスとの結び付き、日本語入力の変換、ペンの筆圧、Windows のフォルダを選ぶ画面は未検証。

## レビュー後の回帰試験

|対象|実装と判定|試験|
|---|---|---|
|R7・R9 の同時編集|core/src/storage.rs の Writer::open と Lease が読み込み前から最後の書き込みまで OS の排他ロックを保持する。app/src/ui.rs の open は移動先を確保してから元の作品を離れる。使用中の通知を出し、現在の絵を維持する|review_exclusive、review_paths_and_copy、crash_and_recover、reopen_with_cloned_descriptors|
|R7 の競合と R10 の読み取り|保存、続き、画面設定の入口を前回と照合。変更時は上書きせずコピーを選べる。CLI は編集ロックを取らずに描画できる|review_external、review_changed_recovery、cli_matches_screen|
|R1 の作品一覧|app/src/ui.rs の home で行を絞り、app/src/ui/preview.rs で非同期に面積平均を取る。スクロール前後の GPU テクスチャ寸法、枚数と解放、半透明の斜線を検査|review_cards、review_card_edges、shots、gallery_before_and_after|
|R4 の取り消し|不透明度の変更を一度で戻せること、取り消した操作が履歴に残らないことを調べる|review_opacity、review_cancel_noop_tools、review_keyboard_numeric、review_name_order_visibility、review_unchanged_history|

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

実際の窓で編集から再開までを確かめる手順は[入力再生](#実ウィンドウでの入力再生)を参照。

near_yellows で青だけが1違う2色を交互に描き、Altで取った色、合成色、履歴の順と重複の有無を調べる。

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

- audit_band の確認範囲は[道具の帯と画面点検](#道具の帯と画面点検)を参照。
- shots で太さの線、数値、背景のコントラストを調べる。
- diameter_input_target で、ブラシと消しゴムを往復しても太さの直接入力先が合うかを調べる。

## OS 別の確認範囲

- HLSLと変換物の対応は shader_hashes、SPIR-Vの検証は validate_spirv で調べる。描画結果の確認は[保存と描画の横断確認](#保存と描画の横断確認)を参照。
- app/tests/cli.rs の portable_project は Windows の予約名、区切り、末尾のピリオドを含む表示名と Sky、sky の2層を使う。外側のフォルダは project、内部はアプリの固定名。CI の exchange で互いのフォルダを開いて PNG を再描画する。合成は同じ整数演算で、丸め差を許す理由がないため RGBA 完全一致を提案し、試験もこれを要求する。OS 間の実測は未検証。
- 同時編集の排他は review_exclusive と reopen_with_cloned_descriptors、公開途中の失敗は failure_at_every_step と interrupted_recovery_keeps_last_publication で調べる。

## F6　送る物を選び、返事の一部を残す

116　資料から一つの手順を選び、複数の変更を一案で比べる。compare/ask/steps.rs の試験で範囲外の混入、追加位置、比較後の手直しを、reference_steps_skip_to_shadow_compare_undo_reopen_and_export_png で動画の一コマから採用、取り消し、再開、PNGまでを確認する。実行待ち。

- 116　reference_steps_skip_to_shadow_compare_undo_reopen_and_export_png は白紙に描き、偽の返事の中段を案で比較し、採用、取り消し、やり直し、再開、頼み直す文の確認、書き出しまでを調べる。broken_steps_keep_only_the_requested_change_available は壊れた返事、外した項目と範囲外の変更を調べる。いずれも未実行。

- 45・118　送らない名前や絵が残らないかを filtered_data、hidden_name_and_picture、hidden_material_does_not_leak_through_assignment、許可の上限を narrowed_grant_and_omitted_field で調べる。
- 6・7・119　fake_process は代役のプロセスで会話の続きと取りやめを調べる。失敗後の再依頼は retry_and_paste_after_service_failure、中止までに届いた変更の保持は stopping_keeps_finished_changes_as_an_idea で調べる。
- 44・46・120〜123　手付けキーと固定は additions_keys_locks、光と効果は light_effect_wire_and_manual_key、競合と部分採用は partial_and_conflict、画面で一項目だけ採る操作は take_only_opacity_from_two_changes で調べる。
- 65・117　案を並べる操作は compare_flow、外部からの提案は propose_once_and_undo。外部ソフトでの実際の会話は自動試験に含まない。

## 白紙から二枚を仕上げる

球を動かしてから筆で加筆する。比較と編集を往復しても元の物に戻れること、Escで描きかけを残さず、層を並べ替えて取り消せることを mixed_selection_cancel_and_order で確認する。 [操作と途中の絵](../docs/Theorenderer-Walkthrough.md)
途中の構図を記録する walkthrough は通常実行から外れている。作品一覧の縮小図は gallery_before_and_after で調べる。

折り返した線の角と幅を保てるかは freehand_keeps_corners_and_pressure で調べる。

### 資料を手元に残して作品を渡す

専用の一時棚（THEORENDERER_SHELF）を使う。棚がない場所で作品を開く操作は portable_work_and_missing_clip、移行中の原本の保護は migration_keeps_original_until_verified、書き出しは private_references_stay_out_of_exports、依頼は only_confirmed_picture_reaches_work_folder で調べる。

## 資料を同じ記録で直す

開いた記録の感想、囲み、同じ方法の測定を直し、同じ資料番号を保つ。連番は一件として別の作品で開ける。実装は `storage/clips.rs` と `ui/references`。保存待ちの入力は `references_revise_same_note`、二つの作品に残る文と棚で合わせた文は `two_processes_share_one_clip`、両方の幅の画面は `references_two_windows_png`、一時棚の競合と連番は `two_windows_keep_input_and_foreign_fields` と `sequence_keeps_time_order_and_missing_frames` で確認する。

## 操作検索とキー

操作を探して同じキーで実行できること。実装は `ui/bindings.rs` と `ui/commands.rs`。表の全割り当ては `printed_bindings_resolve_in_each_scope`、画面の切り替えと割り当て変更は `keys_follow_the_front_screen` と `changed_tool_binding_in_search_and_canvas` で調べる。

## 資料を絵で探す

資料一覧（`ui/tests/references.rs`）の `references_gallery_png` で自作画像100枚を貼り付け、1280×800 の通常幅と左欄を広げた状態、620×800 の一覧で別々の縮小図を押す。選択前後の行の位置、広げた欄の挿入線と Esc での中止も調べる。表示された資料の番号と画像の読み込みを確認する。`list_only_shows_last_legacy_version` で感想を変えた二つの番号から新しい一件だけが残ることを確認する。

## 作品を開き直して動画と見比べる

白紙からの再開は `one_picture_roundtrip` で節目の名前を作った欄を閉じずに引く。MP4が毎秒30枚で6.2秒になり、先頭・節目・その後・末尾が本編と対応するかを調べる。再開前後の四枚、動き、二案、手で短くした範囲を照合する。範囲を延ばして取り消す操作は current_picture_and_transparent_sequence、動画と連番の枚数と末尾・先頭の往復は `end_matches_the_last_exported_frame` で調べる。[操作手順](../docs/Theorenderer-Walkthrough.md)。

## 絵を描きながら資料の曲を聴き直す

`crates/song` の `repeat_only_selected_samples` で区間外の標本が混ざらないこと、`heard_clock_seek_stop_and_reconnect` で先読み中の位置と停止、`worker_reopens_at_last_heard_frame` で出力を失っても続きが残ることを調べる。資料画面に接続。実機での聴取は未検証。

## 線を残して球を置く（D86）

scene.rs で新しい3Dの層を線の後ろに入れる。draw_over_new_ball_and_continue で球の前に線が残り、Bで同じ層に描き足せるか、one_picture_roundtrip で並べ替えずに保存して再開できるかを調べる。

### D88　曲から浮かんだ画を残す

資料の画面で自作波を読み、範囲と言葉を残す。references_song_replay_range_png で取り消し、やり直し、保存、再開後の無音と記録を押したときの再生範囲、狭い画面を確認する。references_song_unsupported_and_missing_keep_words で未対応の形式での秒数入力、原本がないときの表示、同じ曲を戻した後の記録を確認する。出力は Player::silent を使う。実行、画像、実機の聴取は未検証。

保存側は `interrupted_song_can_be_added_without_disturbing_another_copy` で別の窓の写しと旧版の作業場所を守り、ロック解放後にすぐ追加できることを調べる。`only_identical_audio_restores_the_original_and_keeps_the_interval` で同じ大きさの別の音を拒み、同じ音でだけ原本が戻り、題・並び順・範囲・言葉が残ることを調べる。

### D88　鳴らしたまま描く

資料の曲の一行（app の references/song/bar.rs）を無音の Player::silent で調べる。references_song_draw_and_listen_png は途中から鳴らして線を描き、先頭への移動、停止、再開、Space、閉じるを操作し、出力位置、線、選択、倍率、位置、取り消しを確認する。references_song_bar_narrow_png は曲名と各ボタンの収まりと波形への戻りを、references_song_stops_when_switching_projects は前の作品の出力停止を確認する。実行、画像、実機での聴取と筆の遅れは未検証。

## 白紙から書き出した絵を見直す

制作中に選んだ光の変化、カメラの動き、別案から採った波の濃さが出力に残るかを、画面試験 walk_three_pictures で調べる。操作と判定は[検証記録](VALIDATION.md#白紙から書き出した絵を見直す)を参照。

立体の構図を変えずに夕方の光を試し、離して戻し、押して残す操作は scene_evening_light で確認する。光と効果の共通表示は scene/look.rs、確定と取り消しは scene/effects.rs にある。実行は未確認。

## 自動試験で確かめていない範囲

- R2・R3・R11　OSのフォルダ選択、実際のペンの筆圧、日本語変換、OSからのドロップ。入力イベントを渡す試験では機器やOSとの受け渡しを確認できない。

- D65　任意の点を支点に選び、複数の物をその点の周りで回す操作。

- D88　実際の出力機器で聞こえる区間の境目と、聴きながら描いたときの筆の遅れ。無音の再生試験では判断できない。

- F6　実際のAIに依頼し、返った案の一部を採って戻すまで。代役による試験と分ける。

- F7　実機の表示色と再生の滑らかさ。画素の一致や処理時間の測定とは分ける。

### 資料の言葉と囲み（未実行）

資料の絵と入力欄は references/board.rs と references.rs で扱う。references_follow_interest_png で欄を閉じた後の言葉、references_write_beside_region_at_860 で入力位置と変換、references_png で囲みを直した後の件数を確認する。

## 仕様の参照を確かめる

リポジトリの先頭で `node tools/check-docs.mjs` と `node tests/check-spec.mjs` を実行する。後者は機能番号、判断の所在、文書内の相対リンクと画像、見出しを調べる。

## 作品を直して出力する（実行結果は未確認）

[機能一覧](../docs/Theorenderer-Feature-List.md)の試験欄から各試験を開ける。

- 100　seek_saved_range_after_changing_input_and_undo_release は保存した区間の内外と固定解除の取り消し、freeze_spring_edit_one_key_and_export はキーに直した後の出力を調べる。
- 84　PSDを読み直して位置、キー、消えた層の印と連番の先頭画像を照合する。
- 94　look_sparks_from_blank_to_png は白紙からの配置、sparks_seek_and_export は時刻移動と出力を調べる。
- 102　棚で試している間は元の作品に線を増やさないことを calculation_shelf_screens で調べる。速さを変えた後の描画とPNGの寸法は別に調べる。
- 44　手直し後に案を採り、開き直して採用前に戻せるかを調べる。
- 83　語を選び、文字の挿入と移動の後も部分の書式が残るかを調べる。
- 31　透明な連番の欠番、時間の変更、一コマの加筆、保存と出力を調べる。
- 26　物の線を直す。drawing/face.rs と surface/lines.rs。moving_cloth_draw_erase_undo_reopen_and_export で、時刻を移してから点を動かし、部分消去を取り消して保存し、開き直した線の位置を比べる。 未実行。

## GLBの動きを重ねる

walk_crossfade_and_wave_export は自作の腰と手の骨で、歩きからのつなぎ、上段への移動、強さの変更と取り消し、同じ時刻のPNG書き出しを照合する。画面は1280×800と860×600で target/motion-mix に保存する。未実行。

### 103・104 手書きの式

数式ノードの試し描きと計算の棚を使う。bad_edit_shows_the_line_and_keeps_the_previous_picture で誤入力、paint_from_blank_to_shelf_reopen_and_export で棚から取り出した式の取り消し、再開とPNG、paint_shelf_screens で棚から物への適用を確認する。

### 画面の部品（85）

白紙に帯を置き、値を変えてコピー、分解、取り消し、キー、案、保存、再読込、PNGまでを [blank_to_export_with_a_keyed_meter](../crates/app/src/ui/tests/panels.rs) で確認する。自作の角の伸縮と円の残量は描画側、数字の計算とキーの独立は画面の部品の試験に分けた。

### 書き込む量

one_stroke_does_not_rewrite_the_whole_work は、一筆の控えと変えない保存が作品全体を書き直さないことを、Linuxが数える書き込み量で確かめる。leftover_copies_go_only_when_the_shelf_has_the_same_bytes は、棚に同じ中身がある写しだけを消し、使っている窓がある間と棚に無い物には触らないことを確かめる。

### 文書の写真

画面の試験は写真を target/screens に書く。`node tests/doc-images.mjs` は、文書が示す写真だけを docs/images に写し、どの文書にも出ない写真を知らせる。

## 別分野の例を探す（112）

[依頼と選択](../crates/app/src/ui/references/research.rs)と[白紙から書き出す試験](../crates/app/src/ui/tests/research.rs)。明示した検索だけを偽の接続先で受け、描画を続け、一件を追加して取り消し、保存後に棚と返事を開き直す。未実行。

## 箱の一面を伸ばす（97）

[面の選択と押し出し](../crates/render/src/scene/modeling.rs)と[絵の上の操作](../crates/app/src/ui/nodes/direct.rs)を、[白紙からの試験](../crates/app/src/ui/tests/nodes.rs)で確かめる。押す前に示した面を選び、長さを一度で元に戻せること、保存して開いた絵と案、計算の箱を写して貼った絵、書き出した絵が一致することを調べる。未実行。

## 球の切り口を変えて残す（97）

球をずらして重なりを決め、倍率を変えた直後の絵を残せるかを調べる。クラウドのLinuxで通過（2026-12-29）。

- [形の試験](../crates/render/src/scene/modeling.rs)では、半径と向きを変え、継ぎ目や極を通る切り口と、三つ目の球で反対側を抜く形を扱う。各辺を逆向きに使う二面と三角形の面積を調べる。真球との差は入力の内接多面体で失った体積から求める。体積の和にはこの差を含めない。切り口の計算は [manifold-rust](https://github.com/larsbrubaker/manifold-rust)（Apache-2.0）に任せ、こちらでは使う入力と結果だけを調べる。
- [画面の試験](../crates/app/src/ui/tests/nodes.rs)では、白紙に球を二つ置き、「左右」に0.5を入れ、「形」で相手を選び「重なりだけ残す」を押す。「倍率 X」を引き、保存して書き出したPNGを、開き直した作品の描画と照合する。1280×800と860×600で操作欄を撮り、二度の取り消しで倍率、足し引きの順に戻ることを調べる。受信直前に届く古い寸法のエラーは別に調べる。計算できない相手を選んでいる間も、作業がそのまま保存されることを箱の試験で調べる。

### ペンと日本語入力

- ペンの強弱と日本語変換中の操作は `ui/replay/input.rs` で確認する。筆の測定と同じ版で6欄の入力を確認し、試験窓を前面に出せない場合は理由を区別する。`brush-series.test.mjs` で95%点と最大の読み分け、`pen_keeps_a_corner_between_two_redraws` で描画間の折れ点を確認する。いずれも未実行。

### 117　同じ会話で次の線だけを直す

「AIに頼む」の form.rs が今の選択から送る絵と依頼を作る。ask.rs が返事の会話番号を保持し、送信時の依頼で案を作る。外部からの読み取りは outside/read.rs と outside/picture.rs。continue_with_the_new_layer_from_blank_to_export で画像、変更先、比較、取り消し、再開、書き出しを確かめる。未実行。

## 色を調整

絵全体、レイヤー、物で同じ五つの値を使う。設定は core の fields/nodes.rs、操作は app の ui/scene/effects.rs、描画は render の effects.rs と effects.wgsl。

- adjust_layer_color_from_blank_to_png は白紙に朱色の線を描き、追加直後の画素、鮮やかさを下げた白黒の線、一回の取り消し、やり直して保存した作品を開いた後のPNGを照合する。
- keyed_hue_and_calculated_brightness_preserve_transparency_and_clip_at_white_and_black は絵全体の色相をキーで赤から緑に変え、計算で明るさを両端に動かし、透明部分と不透明度を照合する。

いずれも未実行。物の境界、色温度とコントラストの見え方、狭い幅での操作も未確認。

## 動きの節目とコマの境目

- 133　named_marks_return_to_the_frame_without_changing_export で白紙に絵を置き、無名と名前付きの印を往復し、保存後に開いた絵と書き出したPNGを元の画素と照合する。手動では旗の移動、改名、削除ごとに一度で取り消せること、キーと帯の吸着、別キャンバスとの独立、複製先の印を確認する。
- 134　sheet_grid_and_reading_order で白紙に置いた画像を二行二列に分け、各コマの色と順を確認する。拡大して保存し、開き直した元画像と書き出したコマを照合する。横か縦が割り切れなければ確定できないことも確認する。

## 133　空の色を時間に合わせて変える

- gradient_sky_reopens_and_exports_the_keyed_colors で白紙に引き、端を動かして取り消し、途中の色を足す。終点の色にキーを置き、保存前の描画と開き直したPNG、別の時刻の色を照合する。
- transparent_edge_keeps_ink_and_fades_smoothly_inside_selection で透明側の色にじみ、隣接画素の差、円の半径、囲みの外を調べる。
- clipped_gradient_multiplies_only_the_unmasked_ink で下の絵の外、マスクの内側、乗算した部分を照合する。
- 実装は core の gradient と region、app の drawing/gradient、render の placement。試験と画面確認は未実施。

## 133　立体の一部だけを光らせ、つやや凹凸を描く

[立体に描く](../crates/app/src/ui/drawing/parts.rs)で描く先を選び、[面への投影と陰影](../crates/render/src/scene/surface/material.rs)を通した絵を比べる。[painted_materials_follow_the_ball_and_survive_png_export](../crates/app/src/ui/tests/drawing.rs) は白紙に球を置き、つやの追加と取り消し、つや消し、溝と隆起、発光の表示と非表示を画素で比べる。球を右へ移して光の位置を確かめ、保存して開き直した作品のPNGを移動後の絵と照合する。試験、実画面の収まり、描画速度は未確認。

## 位置と構図（133、134）

- 133　ui/arrange.rs と drawing の移動・範囲操作。centered_mark_faces_the_other_way_in_saved_png で白紙に描いた赤い線を中央にそろえ、左右を反転し、保存後に開き直したPNGの左右と元の画素を照合する。
- 134　ui/arrange.rs と doc.rs の表示。guides_reopen_over_the_picture_and_stay_out_of_png で白紙に線を描き、三分割・余白・升目を重ね、再開時の位置と表示前後のPNGを照合する。
- the_six_pixel_reach_follows_zoom_and_visible_thirds は倍率を変えたときの6 pxの境界、unequal_cards_leave_equal_gaps_and_undo_together は幅の違う札の間と一回の取り消しを確かめる。
- reflection_at_a_rotation_key_keeps_the_visible_center は回転キーでの反転軸、flipping_the_enclosed_ink_leaves_the_outside_mark_and_undo_restores_the_outline は囲みの外の画素と取り消し後の囲みを照合する。
- いずれも未実行。明暗の違う絵、狭い画面、全画面、操作感は実画面での確認待ち。

## 140　夕日の光を金属と周りの物で見比べる

[hdr_sunset_lights_metal_and_matte_after_reopen_and_copy](../crates/app/src/ui/scene.rs) は白紙に自作のHDRを落とし、金属の箱とつやを抑えた箱を置く。背景を隠し、赤い帯の明るさを1から8に替えて両方の赤が強まることを比べる。破損、途中切れ、寸法超過の後も一回の取り消しで前の光に戻ること、背景を戻して原本を消し、保存後の作品と複製から書き出したPNGが保存前の絵に一致することを確かめる。実行と目視は未確認。

## 140　言葉で指定した物の内側だけ塗り替える

[依頼と候補](../crates/app/src/ui/compare/ask/contours.rs)と[囲み](../crates/app/src/ui/drawing/region.rs)を使う。[画面試験](../crates/app/src/ui/compare/ask/flow.rs)の recolor_only_the_chosen_ring_from_blank_to_export は白紙から描き、送るPNGを補助表示のない絵と照合する。偽の返事から番号と絵で候補を切り替え、確定、取り消し、やり直し、塗り替え、保存、再開後のPNGで穴と外の色を確かめる。最大4候補、合計2048点。時刻を変えると確定できず、中止直前の返事は開き直しても候補にならないことを調べる。壊れた返事、点不足、上限超過、絵の外の点は小さな試験で扱う。ビルド、試験、実接続、写真の点検は未実施。

## 142　SVGを置き、紋章の角を直す

- [配置と出力](../crates/app/src/ui/tests/svg.rs)で白紙に自作の二色の紋章を落とし、穴から見える青と角の赤を調べる。角を一つ動かして青が見える範囲を増やし、保存後の作品と複製で原本のバイト列とPNGの全画素を照合する。
- 同じ試験ファイルで文字と形を一枚に置き、文字の画素と一度の取り消しを確認する。外部画像があるときは配置前の絵と履歴が残ることを調べる。
- [読み込み](../crates/media/src/svg.rs)で埋め込んだ自作の一画素を拡大して色を比べ、外部の画像、スタイル、別ファイルの形、壊れた絵と上限超過を拒む。SVGは試験内で作成。穴の縁だけ線の色や幅を変えても下の青が見え、書体にない字は欠けたことを知らせる。
