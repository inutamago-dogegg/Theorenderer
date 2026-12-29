# 描いた所から続ける

別の場所を見て戻ったときも、直前の文字や線を元の対象に残す。明示した取消と一時的な試し表示は残さない。閉じる時は最後の編集を保存に渡し、書けなければ編集を続けられる状態を保つ。

## 調査時の経路（対応は下表）

行は調査開始時。無印のパスは crates/app/src/ui/ から。判定はコードを読んだ範囲で、未確認は消失を否定できない。

|場面|処理と行|消えるか|
|---|---|---|
|レイヤー名の入力中に別の編集や作業が完了|doc.rs 278,353 で文字列を消去。1119 でその時の選択へ反映|消失・別の層への誤反映あり|
|レイヤー名から別の欄へ移る、変換中にタブを隠す|../ui.rs 598,629 と doc/layers.rs 325–335 で通常の外クリックを確定。変換中は保留|非表示後の変換確定は未確認|
|作品名の編集中に外を押す、終了|title.rs 27–45、../ui.rs 760–781 で改名を待つ|同じフレームの未処理文字は漏れる可能性|
|新規作品名、検索、コマンド|creation.rs 301、../ui.rs 919、commands.rs 41 はフォーム内|作成前や検索中の文字の再起動復帰は未確認|
|案の名前、ルビ、立体の名前、ノードの値|compare.rs 176–184、drawing/lettering.rs 261、scene.rs 698、nodes/controls.rs 240 が入力を扱う|案名は変更ごとに反映。変換途中と数値の未解析部分は未確認|
|文字の層から画面移動、保存、終了|drawing/lettering.rs 303,515–524、doc.rs 393–407。手動保存と終了で反映、registry.rs 166 の移動では未反映|反映前に落ちると失う|
|ノート、計算式、セル名、筆名、色の数値|nodes/hand.rs 58–78、nodes/purpose.rs 286、drawing/cels.rs 340、drawing/brushes.rs 278、doc.rs 1195–1206|欄ごとの下書き。閉じた後の復帰は未確認|
|資料の言葉と囲み、曲のメモ|references.rs 518,606,629,902–914、references/song.rs 728–757、registry.rs 179|下書きから保存までに離れた場合は未確認。担当側で離脱前に対象別に保持する|
|AIへの依頼、返事の貼り付け|compare/ask/form.rs 387,529。欄の文字列を編集|未送信分の再起動復帰は未確認。対象別にローカルで保持する|
|時間の名前、点の移動|motion/beats.rs 36,180、motion/path.rs 296|移動終了前は未確認。離脱前に最後の有効値を反映する|
|描画中に閉じる、移動、落ちる|doc.rs 367–376 で筆を終了。../ui.rs 873–879 は描画中の自動保存を待つ|終了は反映。描画中の異常終了では未保存の線を失う|
|数値を引いたまま選択変更、画面移動、窓の切替、終了|registry.rs 166–172,193,225,801–816 で仮の値を破棄。doc.rs 405 は本体を保存|消失あり。手動保存だけでは操作を終えない（tests/base.rs 368–440）|
|立体の操作、範囲の変形、試し表示|registry.rs 244–248,802、scene.rs 1817、drawing/region.rs 220|操作を中止すると未確定分を失う。試し表示は採用と区別する|
|自動保存と手動保存が重なる、作品切替、終了|doc.rs 423–448,487–568、../ui.rs 536–550,815–827。順に返事を受け、後から変更があれば再度保存|通常は待つ。作業中の終了は保留|
|保存先消失、権限不足、容量不足|doc.rs 493–564、../ui.rs 819–827。作品保存失敗時は閉じない。配置だけの失敗は別扱い|メモリに残る。書けないまま落ちると失う|
|二窓、外部ファイルの変更|crates/core/src/storage/writer.rs 37–71,140、guard.rs 38–95、publish.rs 39。ロックと変更検査|競合は保存停止。検査直後の外部書換は未確認|
|外部操作、通常案、AI案を採る|outside.rs 517–531 は案を作る。compare.rs 800、compare/ask.rs 436、compare/past.rs 116–123。採用は crates/core/src/variant.rs 236|AIのみ直前の形を別途要求。通常案の直前の形は保証なし。履歴と別保存は別経路|
|前の形へ戻す、保存時へ戻す|compare/past.rs 252–276 は交換前後に記録。doc.rs 298–316,335、425 は保存時へ戻し、履歴と復旧用の戻し先を扱う|交換前の保存経路あり。異常終了の全時点は未確認|
|開き直す、途中で落ちる|crates/core/src/storage.rs 306、doc.rs 393–403、../ui.rs 873–879|復旧用に書き終えた所まで。入力中や書込み待ちの最後の操作は保証なし|

## 直し方

画面を増やさず、対象が変わる直前に既存の確定処理を使う。保存のたびにドラッグを終えると、途中で取り消せなくなる。通常の保存と離脱を区別し、離脱後の値、取り消し、再読込を試験で確認する。

## 修正後に残るもの

以下は変更後の行。試験名は crates/app/src/ui/tests/ 内。実行結果はまだない。

|場面|残し方|回帰試験|
|---|---|---|
|名前の入力中に別の編集をし、層を追加|doc/layers.rs 501 で元の層を記憶し、doc.rs 1143–1160 でその層だけを改名する|p0.rs の layer_name_survives_a_visibility_change_before_confirming|
|終了と同時に変換が確定|../ui.rs 763–802,890–903 で欄が最後の入力を受け取ってから閉じる。数値欄にはフォーカスを失った時の処理を通す|p0.rs の ime_commit_arriving_with_close_is_in_the_reopened_layer_name|
|筆を下ろしたまま画面を替える|registry.rs 166,232 と doc.rs 377 で描いた所までを一回の操作にする|p0.rs の switching_screens_finishes_the_stroke_on_its_original_layer|
|線や形を引いたまま画面、層、道具を替える、保存する、閉じる|drawing.rs 939 で最後の位置までを元の層で確定。jobs.rs 131 で線を引く間は取り込み結果を待つ|drawing.rs の leaving_mid_rectangle_keeps_the_shape_and_one_undo_removes_it と a_finished_job_does_not_replace_a_line_being_drawn|
|不透明度などを引いたまま離れる|registry.rs 816–843 と doc.rs 415 で最後の値を反映。Escape での取消と試し表示は対象外。範囲変形は下記|base.rs の leaving_a_field_keeps_the_last_opacity_and_allows_undo と closing_during_a_field_drag_resumes_with_the_visible_opacity|
|「文字を重ねる」「文字を直す」で窓や作品を閉じる|drawing/cels.rs 27–43,290–309,408–421。文字、色、大きさ、位置を作品の作業状態に残す。同じ層で同じ欄を開くと再開できる。Escape は取消。doc.rs 509–518 で下書きの保存失敗時は閉じない|drawing.rs の reopening_a_caption_draft_does_not_place_it_until_requested|
|作品名の変更に失敗して同じ作品を再編集|作品ごとに失敗した名前を保持。成功時に外す|p0.rs の new_title_roundtrip（別窓のロック）|
|数値を打って Enter 前に欄を隠す|共通の数値欄は読めた値を元の対象で仮表示し、離脱時に一度反映。Escape は取消|base.rs の hiding_a_number_before_enter_keeps_the_typed_percentage|
|時間を閉じる、道筋の点を離す前に移る|動かしたキーと点を元の層に反映。キーとポーズの入力名は作業状態に残す|motion.rs の hiding_the_timeline_mid_move_keeps_the_key_and_unplaced_names、motion/path.rs の leaving_during_a_path_drag_keeps_the_point_on_the_original_layer|
|書き出し範囲を引いたまま閉じる|その範囲だけを反映。Escape は取消|export.rs の closing_export_keeps_the_last_range_but_escape_discards_it|
|囲んだ所を移して画面を替える|既存の変形確定を通す。直接操作は最後の有効な位置を反映してつかんだ状態を解除。試し表示は除外|drawing.rs の leaving_a_moved_region_keeps_the_visible_pixels_until_undo、道筋の試験|
|資料を替えて開き直す|資料別の言葉、囲み、書きかけの控えと棚の下書きを作品の作業状態に残す|references.rs の unfinished_outline_and_words_reopen_on_their_own_reference|
|依頼文と貼りかけの返事を開き直す|作品の作業状態に残す。元の依頼を再現できた時だけ貼り付け欄に戻す。送信も自動採用もしない|p0.rs の reopening_unsent_words_does_not_submit_them、compare/ask/tests.rs の hand_edit_and_archive|
|案を採って開き直す（確定）|通常、外部、依頼、自動採用とも、直前の絵を「前の形」に書き終えてから採る。失敗時は採らない。戻す時は現在の案と資料を維持|past.rs の adopting_after_a_manual_edit_can_restore_that_edit_after_reopening。外部受信と自動採用の全手順は未検証|
|長い線の途中で落ちる|筆を離す前にも描画済みの画素を復旧用に渡す。履歴は一筆のまま|p0.rs の long_stroke_recovers_before_pen_up_and_undo_still_removes_the_whole_line|

## 復旧までの間隔

線を長く引いても、次に開いた時に描き直す部分を短くする。[Krita](https://docs.krita.org/en/user_manual/autosave.html) は既定15分、[Blender](https://docs.blender.org/manual/en/4.1/editors/preferences/save_load.html) は既定2分。ここでは一筆が終われば従来どおり空き次第書き、途中は2秒ごとを目標にする。毎コマ作品を複製せず、一つ前の書き込みを待つ間も入力は続ける。2秒は書き始める目安で、保存完了の保証ではない。通常の操作は追加0手。案を採る時だけ直前の記録を待つ。

## 残る経路と確認先

|場面|理由と失う量|
|---|---|
|強制終了|筆は通常2秒分＋描画・書き込み待ち。混雑時は上限なし。まだ画素になっていない筆先、未確定の図形・変形・点は各1操作。直前の復旧以降の線数に上限なし|
|入力の途中|OSから未到着の変換1区間、数にできない末尾は1欄分。共通欄以外の数値、ノード、立体名、ルビ、セル名、筆名は個別の確定前に1欄分。新規作品名、検索、コマンドは再起動で全文|
|作品名の再試行|失敗した名前は同じ起動中のみ。終了すると作品ごとに1件全文|
|資料、依頼、時間の下書き|保存・終了前の異常終了では最後の作業状態以降の全文と囲み全点。送信時の対象が変わると返事1件を再表示できない。資料の変換中、曲の既存メモの編集中は1欄分未検証|
|書き出し|範囲以外の寸法、枚数、場所は従来どおり書き出し開始まで。再起動で設定1組|
|容量、権限、外部変更、二窓|書けない間の全編集。秒・文字・線数とも上限なし。検査直後の外部変更、書き込み中の強制終了は実機未検証|

今回追加した試験は未実行。画面の操作、狭い幅、描画負荷、実際の復旧時間は未測定。
