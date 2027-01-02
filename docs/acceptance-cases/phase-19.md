# Phase 19 Acceptance Matrix

本矩阵验证常用编辑操作、查找、阅读位置、冻结正文以及它们之间的相互影响
（[`11` Phase 19 节](../plan/11_testing_and_release.md#phase-19-editing-operations)）。

- 契约：各组标题下列出所属的 plan 章节。
- 判定方式：全部为 `Automated`，由程序断言（验收阶梯第 1 级），经真实的按键、指针、输入法与回执处理路径，不开窗口。
- 证据：下列测试在 macOS 本机于 `28ad184` 全部通过：前七组经 `stickymd-smoke phase 19`，R 组以 `cargo test --release` 直接运行同名测试（`--performance` 入口要求 Windows 资格化环境）。Windows 由 CI 运行同一组测试，其中计时的三条（R02、R03 的比值与 R04）在性能分片：GitHub Actions run `51128950882`（2026-12-22，`72a6bc8`）全部通过。
- 有效性：每组的关键规则都逐条改坏过，对应的测试随之失败（清单见 [Phase 19 任务](../tasks/phase-19-editing-operations.md)）。
- 行号只供阅读，测试以名字为准；治理检查要求所引文件中有同名测试。

## T 改动文字

- 契约：`07` #source-editor、#common-editing、#undo-grouping、#macos-input。

| ID | Requirement | Mode | Evidence | Status |
| --- | --- | --- | --- | --- |
| P19-T01 | 没有选区时 Tab 在 caret 处插入 4 个空格；有选区时触及的每个非空行行首加 4 个空格，Tab 不替换选中的文字 | Automated | `crates/stickymd-desktop/src/shell/keyboard_owner_tests.rs:196` `tab_shifts_selected_lines_and_inserts_spaces_at_a_caret`；`crates/stickymd-app/src/line_shift.rs:123` `indent_shifts_every_touched_line_and_keeps_the_same_characters_selected` | AUTOMATED PASS |
| P19-T02 | Shift+Tab 从触及的每行行首去掉一个 Tab 或最多 4 个空格；没有可去的就什么也不做 | Automated | `crates/stickymd-app/src/line_shift.rs:155` `outdent_removes_a_tab_or_up_to_four_spaces_and_keeps_ends_on_their_line`；`crates/stickymd-app/src/line_shift.rs:169` `nothing_to_shift_is_no_edit` | AUTOMATED PASS |
| P19-T03 | 选区末端恰在行首时不触及该行；两端随所在文字移动，恰在行首的端点留在行首 | Automated | `crates/stickymd-app/src/line_shift.rs:139` `a_selection_that_ends_at_a_line_start_leaves_that_line_alone` | AUTOMATED PASS |
| P19-T04 | 一次缩进是一个 generation、一个 undo entry，撤销恢复原选区；没有选区的 Tab 不与之前的输入合并 | Automated | `crates/stickymd-app/src/flow/editor.rs:1504` `shifting_lines_is_one_undo_step_that_restores_the_selection`；`crates/stickymd-desktop/src/shell/keyboard_owner_tests.rs:263` `undoing_tab_keeps_the_text_typed_before_it` | AUTOMATED PASS |
| P19-T05 | 没有可撤销或可重做的内容时什么也不做，也不提示 | Automated | `crates/stickymd-app/src/flow/editor.rs:1445` `undo_and_redo_with_no_history_do_nothing_and_report_nothing`；`crates/stickymd-app/src/session/decision_tests.rs:1121` `undo_and_redo_without_history_ask_nothing_of_the_shell` | AUTOMATED PASS |
| P19-T06 | 连续的 Backspace 或 Delete 合并为一个 undo entry；撤销后 caret 回到删除之前的位置，恢复的文字不被选中；原有选区则恢复选区 | Automated | `crates/stickymd-desktop/src/shell/feature_seam_tests.rs:256` `deleted_characters_come_back_together_and_unselected` | AUTOMATED PASS |
| P19-T07 | 按词删除：没有选区时删到按词移动的目标，两者相同则什么也不做；有选区时只删选区；每次一个 generation、一个独立的 undo entry | Automated | `crates/stickymd-desktop/src/shell/common_editing_tests.rs:211` `word_keys_move_extend_and_delete`；`crates/stickymd-desktop/src/shell/common_editing_tests.rs:236` `word_delete_preserves_graphemes_and_undo_restores_them`；`crates/stickymd-desktop/src/shell/common_editing_tests.rs:246` `word_backspace_from_inside_a_new_grapheme_deletes_that_grapheme` | AUTOMATED PASS |
| P19-T08 | 回车续列表：插入换行、同样的缩进与下一个标记；无序照抄，有序加一（到 999999999 不再加），任务项续为未勾选；有选区时只是换行 | Automated | `crates/stickymd-render/src/list_continuation.rs:200` `enter_in_an_item_starts_the_next_one`；`crates/stickymd-desktop/src/shell/common_editing_tests.rs:295` `enter_continues_a_list_and_leaves_it_from_an_empty_item` | AUTOMATED PASS |
| P19-T09 | 除标记外只剩空格或 Tab 的项，回车删去缩进与标记以结束列表；NBSP、全角空格是正文；下一行属于该项时按普通换行 | Automated | `crates/stickymd-render/src/list_continuation.rs:222` `enter_in_an_empty_item_ends_the_list`；`crates/stickymd-render/src/list_continuation.rs:238` `a_marker_with_content_below_gets_a_plain_break`；`crates/stickymd-render/src/list_continuation.rs:259` `an_item_ends_only_when_the_whole_note_leaves_it_empty`；`crates/stickymd-desktop/src/shell/common_editing_tests.rs:258` `enter_above_list_content_inserts_only_a_break` | AUTOMATED PASS |
| P19-T10 | 是不是列表项由 Comrak 判定：围栏与缩进代码、公式、HTML 块及以它们开头的项按普通换行；标记只取行首第一个；含孤立 `\r` 的文档按普通换行；引用块不续 | Automated | `crates/stickymd-render/src/list_continuation.rs:372` `what_only_looks_like_an_item_gets_a_plain_break`；`crates/stickymd-render/src/list_continuation.rs:200` `enter_in_an_item_starts_the_next_one` | AUTOMATED PASS |
| P19-T11 | 续列表不重排后面各项的编号；一次回车是一个 generation、一个 undo entry | Automated | `crates/stickymd-desktop/src/shell/common_editing_tests.rs:556` `enter_in_a_numbered_list_renumbers_nothing_below`；`crates/stickymd-desktop/src/shell/common_editing_tests.rs:295` `enter_continues_a_list_and_leaves_it_from_an_empty_item` | AUTOMATED PASS |
| P19-T12 | macOS 上按住 Ctrl 的键不输入文字、不编辑、不触发命令，Esc、F6、F7 除外；Windows 的 AltGr 仍能输入 | Automated | `crates/stickymd-desktop/src/shell/keyboard_owner_tests.rs:216` `an_unbound_modifier_types_nothing`；`crates/stickymd-desktop/src/shell/keyboard_owner_tests.rs:417` `an_unbound_modifier_keeps_esc_and_the_choices`；`crates/stickymd-desktop/src/input/keymap.rs:390` `the_cmd_table_follows_macos_conventions` | AUTOMATED PASS |
| P19-T13 | 按词移动与删除的键：macOS 为 Option，Windows 为 Ctrl；这些键不输入文字，AltGr 不算 Ctrl | Automated | `crates/stickymd-desktop/src/input/keymap.rs:344` `the_ctrl_table_keeps_the_windows_commands`；`crates/stickymd-desktop/src/input/keymap.rs:390` `the_cmd_table_follows_macos_conventions`；`crates/stickymd-desktop/src/shell/common_editing_tests.rs:269` `word_keys_belong_to_their_table` | AUTOMATED PASS |

## S 选区与 caret

- 契约：`07` #common-editing、#composition-kept、#source-editor。

| ID | Requirement | Mode | Evidence | Status |
| --- | --- | --- | --- | --- |
| P19-S01 | 分词：连续的汉字、假名、谚文合为一词，连续标点合为一词，连续空白合为一段，其余保持 UAX #29 的结果 | Automated | `crates/stickymd-app/src/interaction/words.rs:275` `a_word_is_a_run_of_one_kind_within_its_line`；`crates/stickymd-app/src/interaction/words.rs:345` `kana_and_hangul_run_together_as_ideographs_do`；`crates/stickymd-app/src/interaction/words.rs:351` `punctuation_runs_exclude_other_symbols` | AUTOMATED PASS |
| P19-S02 | 任何结果都不拆开 grapheme；caret 在 grapheme 内部时，按词移动停到该方向的边缘 | Automated | `crates/stickymd-app/src/interaction/words.rs:375` `every_result_is_a_grapheme_boundary`；`crates/stickymd-app/src/interaction/words.rs:408` `steps_inside_a_grapheme_cover_only_that_grapheme` | AUTOMATED PASS |
| P19-S03 | 按词移动：向左到词首、向右到词尾，先越过空白；一步不越过行界，已在行首或行尾时只越过换行符 | Automated | `crates/stickymd-app/src/interaction/words.rs:308` `steps_visit_word_edges_and_cross_a_line_break_alone` | AUTOMATED PASS |
| P19-S04 | 加 Shift 延伸选区；有选区而不按 Shift 时，从选区的活动端移动 | Automated | `crates/stickymd-desktop/src/shell/common_editing_tests.rs:211` `word_keys_move_extend_and_delete`；`crates/stickymd-desktop/src/shell/common_editing_tests.rs:470` `a_word_step_leaves_a_selection_from_its_active_end` | AUTOMATED PASS |
| P19-S05 | 双击选中指针处的词，空白处选中该段空白；三击选中整个逻辑行，含换行符；只在 Source 正文 | Automated | `crates/stickymd-desktop/src/shell/common_editing_tests.rs:95` `two_presses_select_the_word_and_three_the_line`；`crates/stickymd-render/src/source/geometry/hit_visible_tests.rs:96` `the_character_under_the_pointer_covers_both_its_halves`；`crates/stickymd-desktop/src/shell/common_editing_tests.rs:489` `a_double_press_takes_blanks_and_leaves_the_note_alone_in_preview` | AUTOMATED PASS |
| P19-S06 | 间隔不超过 500 ms、两轴距离都不超过 3 DIP 才算连击；第四次按下从单击算起 | Automated | `crates/stickymd-desktop/src/input/clicks.rs:67` `presses_count_to_three_while_they_are_quick_and_near`；`crates/stickymd-desktop/src/shell/common_editing_tests.rs:95` `two_presses_select_the_word_and_three_the_line` | AUTOMATED PASS |
| P19-S07 | 带 Shift 的按下不计入连击；别处按下、其他鼠标键、失焦、改变大小或 DPI 都重新算起；结束组字的按下只算单击（文字去留见 P19-S15） | Automated | `crates/stickymd-desktop/src/shell/common_editing_tests.rs:162` `anything_between_two_presses_starts_them_over`；`crates/stickymd-desktop/src/shell/common_editing_tests.rs:201` `a_press_that_ends_a_composition_is_no_double_press`；`crates/stickymd-desktop/src/shell/common_editing_tests.rs:95` `two_presses_select_the_word_and_three_the_line` | AUTOMATED PASS |
| P19-S08 | 按住拖动按选中的词或行向两侧延伸，始终包含起点；指针微动不缩小选区 | Automated | `crates/stickymd-desktop/src/shell/common_editing_tests.rs:124` `a_drag_from_a_double_press_extends_by_words`；`crates/stickymd-desktop/src/shell/common_editing_tests.rs:510` `a_drag_from_a_triple_press_extends_by_lines` | AUTOMATED PASS |
| P19-S09 | PageUp / PageDown 把视口与 caret 一起移动窗格高的 90%，caret 保持横坐标，加 Shift 延伸；没有可翻时到文首或文末 | Automated | `crates/stickymd-desktop/src/shell/common_editing_tests.rs:318` `page_keys_move_the_view_and_the_caret`；`crates/stickymd-desktop/src/shell/common_editing_tests.rs:347` `a_page_is_nine_tenths_and_split_follows_a_caret_out_of_view` | AUTOMATED PASS |
| P19-S10 | caret 不在屏上时先露出 caret 再翻页，两步都带动 Split 同步 | Automated | `crates/stickymd-desktop/src/shell/common_editing_tests.rs:535` `a_page_starts_at_a_caret_that_is_out_of_view`；`crates/stickymd-desktop/src/shell/common_editing_tests.rs:347` `a_page_is_nine_tenths_and_split_follows_a_caret_out_of_view` | AUTOMATED PASS |
| P19-S11 | 上下移动记住的横坐标只属于连续的垂直移动：导航到 match 或全选之后重新取 | Automated | `crates/stickymd-desktop/src/shell/feature_seam_tests.rs:203` `a_new_selection_forgets_the_column_of_the_last_vertical_move`；`crates/stickymd-desktop/src/shell/feature_seam_tests.rs:240` `a_drag_forgets_the_column_too` | AUTOMATED PASS |
| P19-S12 | 滚动位置不越过末端，全文放得下时第一行可见；编辑、外部重载变短、窗口变高、Split 同步之后都是 | Automated | `crates/stickymd-render/src/source/scrollbar.rs:262` `the_viewport_stays_inside_a_document_that_got_shorter`；`crates/stickymd-render/src/source/projection.rs:1320` `a_reload_of_one_paragraph_leaves_no_space_below_it`；`crates/stickymd-render/src/source/geometry/preedit_tests.rs:210` `an_anchor_in_a_note_that_fits_scrolls_nothing`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:1164` `a_shorter_note_or_a_taller_window_shows_no_space_past_the_end`；`crates/stickymd-desktop/src/shell/scroll_application/tests.rs:210` `split_sync_keeps_the_end_room_and_the_source_within_its_end` | AUTOMATED PASS |
| P19-S13 | 编辑后进入视口的行立即可见，不留空白 | Automated | `crates/stickymd-render/src/source/projection.rs:1200` `a_deletion_leaves_no_blank_screen_below_it` | AUTOMATED PASS |
| P19-S14 | 编辑范围含视口顶行时顶行不变；顶行被删掉时取编辑留下的最后一行；顶行是折行的长行时也不越过它 | Automated | `crates/stickymd-render/src/source/projection.rs:1229` `an_edit_around_the_viewport_keeps_its_top_line`；`crates/stickymd-render/src/source/projection.rs:1250` `an_edit_of_a_wrapped_top_line_does_not_run_past_it`；`crates/stickymd-render/src/source/projection.rs:1126` `line_structure_delta_keeps_the_same_scrolled_content_visible` | AUTOMATED PASS |
| P19-S15 | 组字中按下 Source 正文：显示的文字原样写在组字处，一个 generation、一个 undo entry；选区照常被替换，撤销恢复；caret 落在所按的字符上，按在组字文字上或它右侧空白处也是；文字与选区内容相同时选区也结束 | Automated | `crates/stickymd-desktop/src/shell/composition_tests.rs:609` `a_composition_of_the_very_text_it_replaces_ends_the_selection`；`crates/stickymd-desktop/src/shell/composition_tests.rs:100` `a_press_on_the_note_keeps_the_composition_where_it_was`；`crates/stickymd-desktop/src/shell/composition_tests.rs:122` `a_press_beside_the_composition_goes_to_its_near_side`；`crates/stickymd-desktop/src/shell/composition_tests.rs:162` `a_composition_over_a_selection_replaces_it` | AUTOMATED PASS |
| P19-S16 | 结束组字的按下在指针移动达到拖动阈值前不拖出选区；带 Shift 时从新文字末尾延伸 | Automated | `crates/stickymd-desktop/src/shell/composition_tests.rs:181` `the_press_is_a_click_until_the_pointer_really_moves` | AUTOMATED PASS |
| P19-S17 | 组字中按下 Preview：松开后才写入，拖选、链接与复制侧条照常；按住被失焦、改变大小、切换视图打断时写入，被 Esc、撤销、重做、剪切、粘贴、隐藏、退出打断时丢弃 | Automated | `crates/stickymd-desktop/src/shell/composition_tests.rs:666` `the_keys_that_cancel_a_composition_drop_a_held_one`；`crates/stickymd-desktop/src/shell/composition_tests.rs:248` `a_press_on_preview_selects_first_and_keeps_the_text_on_release`；`crates/stickymd-desktop/src/shell/composition_tests.rs:278` `a_link_pressed_during_a_composition_opens`；`crates/stickymd-desktop/src/shell/composition_tests.rs:295` `a_copy_rail_pressed_during_a_composition_keeps_the_text`；`crates/stickymd-desktop/src/shell/composition_tests.rs:315` `a_press_on_preview_cut_short_keeps_or_drops_the_text` | AUTOMATED PASS |

## F 查找与键盘归属

- 契约：`07` #source-find-replace。

| ID | Requirement | Mode | Evidence | Status |
| --- | --- | --- | --- | --- |
| P19-F01 | 打开面板时，active match 是包含选区起点（没有选区时为 caret）的 match，没有则取其后第一个，再没有则回绕 | Automated | `crates/stickymd-desktop/src/shell/common_editing_tests.rs:381` `find_starts_at_the_selection_and_replaces_the_old_query`；`crates/stickymd-app/src/interaction/search.rs:662` `the_match_after_a_position_becomes_active_and_wraps_to_the_first` | AUTOMATED PASS |
| P19-F02 | 改动 query 或大小写开关后从起点重新取；起点在导航、替换、文档改变后为当时的 active match，键盘交还面板时为选区起点 | Automated | `crates/stickymd-app/src/session/decision_tests.rs:1060` `an_edited_query_looks_on_from_where_the_search_is`；`crates/stickymd-app/src/session/decision_tests.rs:1038` `an_edited_query_looks_on_from_the_match_after_a_replacement`；`crates/stickymd-desktop/src/shell/feature_seam_tests.rs:115` `an_edited_query_selects_its_match_from_the_users_selection_on` | AUTOMATED PASS |
| P19-F03 | `Ctrl+F` 或 `Ctrl+H` 把键盘交给输入框时，原有内容整段待替换并高亮；输入、粘贴、IME commit 替换整段，Backspace / Delete 清空整段 | Automated | `crates/stickymd-desktop/src/shell/common_editing_tests.rs:381` `find_starts_at_the_selection_and_replaces_the_old_query`；`crates/stickymd-desktop/src/shell/keyboard_owner_tests.rs:358` `a_marked_field_is_replaced_whole`；`crates/stickymd-desktop/src/shell/common_editing_tests.rs:408` `the_mark_goes_with_the_cursor_and_survives_a_cancelled_composition`；`crates/stickymd-desktop/src/search/layout_paint.rs:788` `the_field_shows_the_keyboard_and_the_mark` | AUTOMATED PASS |
| P19-F04 | Left / Right 把 cursor 放到该端并取消标记；点击输入框、切换字段、导航、键盘交给正文、停放只取消标记；组字取消后原文与标记恢复 | Automated | `crates/stickymd-desktop/src/shell/keyboard_owner_tests.rs:377` `what_takes_the_mark_away_keeps_the_text`；`crates/stickymd-desktop/src/shell/common_editing_tests.rs:408` `the_mark_goes_with_the_cursor_and_survives_a_cancelled_composition` | AUTOMATED PASS |
| P19-F05 | 面板打开时键盘归面板或正文之一：打开、展开、按下面板任一部位归面板；按下 Source 或 Preview 归正文，面板保持打开 | Automated | `crates/stickymd-desktop/src/shell/keyboard_owner_tests.rs:106` `a_press_on_the_note_gives_it_the_keyboard_and_the_panel_stays_open`；`crates/stickymd-desktop/src/shell/keyboard_owner_tests.rs:146` `a_press_on_preview_takes_the_keyboard_from_the_panel`；`crates/stickymd-desktop/src/shell/keyboard_owner_tests.rs:321` `the_panel_answers_esc_shift_f3_and_a_press_from_the_note` | AUTOMATED PASS |
| P19-F06 | 键盘归正文时只有三类键作用于面板：Esc 关闭；F3 / Shift+F3 导航；`Ctrl+F` 交还键盘，query、active match 与选区不变，再按一次关闭 | Automated | `crates/stickymd-desktop/src/shell/keyboard_owner_tests.rs:321` `the_panel_answers_esc_shift_f3_and_a_press_from_the_note`；`crates/stickymd-desktop/src/shell/keyboard_owner_tests.rs:106` `a_press_on_the_note_gives_it_the_keyboard_and_the_panel_stays_open`；`crates/stickymd-app/src/session/decision_tests.rs:549` `an_open_search_takes_the_keyboard_back_before_it_closes` | AUTOMATED PASS |
| P19-F07 | 键盘归正文时，编辑后重新扫描，不移动选区 | Automated | `crates/stickymd-desktop/src/shell/keyboard_owner_tests.rs:308` `typing_in_the_note_rescans_and_moves_no_selection` | AUTOMATED PASS |
| P19-F08 | 正文组字中不把键盘交给面板，给出诊断；Search 字段组字中按下正文被忽略 | Automated | `crates/stickymd-desktop/src/shell/keyboard_owner_tests.rs:168` `a_composition_keeps_the_keyboard`；`crates/stickymd-app/src/session/decision_tests.rs:594` `a_composition_refuses_opening_search` | AUTOMATED PASS |
| P19-F09 | 当前字段只在键盘归面板时画自己的 caret 与聚焦底色，此时源码 caret 不闪；归正文时反之 | Automated | `crates/stickymd-desktop/src/search/layout_paint.rs:788` `the_field_shows_the_keyboard_and_the_mark`；`crates/stickymd-desktop/src/shell/keyboard_owner_tests.rs:106` `a_press_on_the_note_gives_it_the_keyboard_and_the_panel_stays_open` | AUTOMATED PASS |
| P19-F10 | 全部替换：撤销恢复用户当时的选区；替换后 caret 落在原选区末端对应处，重做也是 | Automated | `crates/stickymd-app/src/flow/editor.rs:1384` `phase14_literal_replace_all_is_one_generation_and_one_undo_step`；`crates/stickymd-desktop/src/shell/keyboard_owner_tests.rs:244` `replace_all_from_the_keyboard_leaves_a_caret` | AUTOMATED PASS |

## V 阅读位置与分栏跟随

- 契约：`06` #reading-position、#split-scroll-sync、#preview-scheduling。

| ID | Requirement | Mode | Evidence | Status |
| --- | --- | --- | --- | --- |
| P19-V01 | Source 与 Preview 互切时，新视图顶端对应旧视图顶端的 source 位置；排版后、绘制前换算，不先显示旧位置 | Automated | `crates/stickymd-desktop/src/shell/reading_position/tests.rs:89` `source_to_preview_aligns_before_the_first_frame_and_admits_the_target_once`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:139` `preview_to_source_maps_current_frame_and_round_trips_exactly_from_end_room`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:855` `switching_uses_the_requested_preview_scroll_before_it_is_painted` | AUTOMATED PASS |
| P19-V02 | 进出 Split：同步开启时新出现的一侧对齐，关闭时用自己保存的位置；留下的一侧换行改变时按 anchor 换算 | Automated | `crates/stickymd-desktop/src/shell/reading_position/tests.rs:284` `split_aligns_only_the_new_pane_when_sync_is_on_and_keeps_the_pane_on_exit`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:612` `a_preview_pane_that_stays_visible_maps_its_top_across_wrapping`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:644` `a_source_pane_that_stays_visible_preserves_the_wrapped_row_anchor`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:711` `three_view_cycle_with_sync_off_carries_the_departing_reading_position` | AUTOMATED PASS |
| P19-V03 | 文首对应文首（滚动位置 0） | Automated | `crates/stickymd-desktop/src/shell/reading_position/tests.rs:834` `switching_at_the_document_start_keeps_preview_padding_visible`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:842` `preview_at_the_document_start_aligns_source_to_offset_zero` | AUTOMATED PASS |
| P19-V04 | 没有滚动、编辑、缩放或改变大小的往返回到确切位置；记住的位置只在直接切回、或与正要离开的视图对齐时使用，在缩放、尺寸或 DPI 改变后作废，恢复原值也不再使用 | Automated | `crates/stickymd-desktop/src/shell/reading_position/tests.rs:222` `repeated_direct_returns_keep_the_exact_offset_while_the_restored_frame_is_pending`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:204` `returning_before_the_first_frame_does_not_remember_the_unaligned_offset`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:172` `a_zoom_or_resize_between_the_views_forgets_the_remembered_offsets`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:779` `restoring_size_or_zoom_does_not_restore_invalidated_offsets`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:920` `caret_navigation_invalidates_a_saved_round_trip_offset`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:711` `three_view_cycle_with_sync_off_carries_the_departing_reading_position` | AUTOMATED PASS |
| P19-V05 | 只用同一 generation 的 Preview 帧换算；没有时新视图保持原来的位置 | Automated | `crates/stickymd-desktop/src/shell/reading_position/tests.rs:243` `source_retains_its_offset_without_a_current_preview_anchor` | AUTOMATED PASS |
| P19-V06 | 切换只移动视口，不改变 caret、选区、generation 或 dirty | Automated | `crates/stickymd-desktop/src/shell/reading_position/tests.rs:89` `source_to_preview_aligns_before_the_first_frame_and_admits_the_target_once` | AUTOMATED PASS |
| P19-V07 | 对齐目标绑定 generation：文档改变、用户滚动 Preview（含横向）、切换视图时作废；首帧之前对 Preview 的滚动不改变位置，也不作废目标 | Automated | `crates/stickymd-desktop/src/shell/reading_position/tests.rs:371` `pending_top_alignment_survives_relayout_and_is_voided_by_scroll_edit_or_view_switch`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:1021` `a_preview_scrolled_by_hand_voids_a_pending_top`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:1043` `a_horizontal_scroll_voids_what_was_pending_and_remembered`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:669` `preview_scroll_inputs_before_the_first_frame_leave_its_position_and_target_alone` | AUTOMATED PASS |
| P19-V08 | 每次提交带上当时有效的目标，回执原样回显；只有与当前请求一致的帧才更新滚动位置并消费目标，任务合并不丢目标 | Automated | `crates/stickymd-app/src/execution/preview_worker.rs:576` `a_coalesced_build_paints_at_the_later_viewports_alignment_and_echoes_it`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:759` `a_frame_of_the_old_split_width_cannot_scroll_away_the_new_alignment` | AUTOMATED PASS |
| P19-V09 | 重新排版期间滚动 Source，新帧以 Source 当时的顶端对齐 | Automated | `crates/stickymd-desktop/src/shell/reading_position/tests.rs:892` `source_scroll_before_a_relayout_arrives_carries_over_to_it`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:872` `source_scroll_updates_the_split_entry_target_before_the_first_frame` | AUTOMATED PASS |
| P19-V10 | 打字跟随：同步开启时，防抖后重建的 Preview 看不到编辑后 caret 的位置就滚到刚好露出整行，已能看到则不滚；关闭时不跟随；不反过来移动 Source | Automated | `crates/stickymd-desktop/src/shell/reading_position/tests.rs:326` `split_reveals_only_the_newest_edits_caret_after_debounce`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:402` `split_keeps_preview_still_for_a_visible_caret_and_when_sync_is_off`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:938` `undo_paste_and_replace_all_follow_their_edit_caret`；`crates/stickymd-render/src/preview/pipeline/image_refresh_tests.rs:164` `reveal_finds_the_shaped_row_in_wrapped_text_and_the_line_in_fenced_code` | AUTOMATED PASS |
| P19-V11 | caret 处没有直接对应的渲染文字时，取它之前最近的对应文字所在行 | Automated | `crates/stickymd-render/src/preview/pipeline/image_refresh_tests.rs:964` `reveal_uses_the_whole_shaped_row_next_to_unmapped_markdown`；`crates/stickymd-render/src/preview/pipeline/inline_wrap_tests.rs:726` `a_caret_in_a_failed_formula_reveals_the_whole_row` | AUTOMATED PASS |
| P19-V12 | 跟随目标在新帧接纳之前遇到手动滚动任一窗格、关闭同步、新的编辑或切换视图即作废，迟到的回执不恢复它 | Automated | `crates/stickymd-desktop/src/shell/reading_position/tests.rs:427` `scroll_sync_off_new_edit_and_view_switch_void_an_in_flight_reveal` | AUTOMATED PASS |
| P19-V13 | 窗格没有能填满它的帧时，构建不等防抖，同时至多一个构建在途；填满后恢复防抖 | Automated | `crates/stickymd-desktop/src/shell/reading_position/tests.rs:552` `typing_does_not_starve_the_first_split_frame`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:1073` `typing_before_the_first_frame_keeps_one_build_on_its_way`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:579` `resizing_during_debounce_fills_the_new_preview_pane` | AUTOMATED PASS |

## P Preview 键盘滚动与提示

- 契约：`06` #preview-keyboard-scroll、#math-error-hint；`09` #notices。

| ID | Requirement | Mode | Evidence | Status |
| --- | --- | --- | --- | --- |
| P19-P01 | ↑ / ↓ 滚动 48 px，PageUp / PageDown 与 Shift+Space / Space 滚动一屏，Home / End 与平台组合键到文首或文末；带其他修饰键时不滚动 | Automated | `crates/stickymd-desktop/src/shell/common_editing_tests.rs:441` `keys_scroll_the_preview`；`crates/stickymd-desktop/src/shell/preview_input.rs:313` `bare_scroll_keys_scroll_and_chords_do_not`；`crates/stickymd-desktop/src/input/keymap.rs:390` `the_cmd_table_follows_macos_conventions` | AUTOMATED PASS |
| P19-P02 | 键盘滚动走既有的窗格滚动路径，末端与 Split 同步照旧；不改变 Preview 选区 | Automated | `crates/stickymd-desktop/src/shell/common_editing_tests.rs:441` `keys_scroll_the_preview`；`crates/stickymd-desktop/src/shell/common_editing_tests.rs:614` `keys_that_scroll_the_preview_keep_its_selection` | AUTOMATED PASS |
| P19-P03 | 指针在失败的公式上时，窗口内公式旁立即显示原因，离开即消失；同一公式内移动不重绘 | Automated | `crates/stickymd-desktop/src/shell/formula_hint_tests.rs:52` `a_failed_formula_shows_its_reason_while_the_pointer_is_on_it` | AUTOMATED PASS |
| P19-P04 | 提示框优先在公式下方，放不下时在上方，不超出 Preview 窗格；超宽折行，最多三行 | Automated | `crates/stickymd-desktop/src/preview/formula_hint.rs:153` `the_box_sits_beside_its_formula_and_inside_the_pane`；`crates/stickymd-desktop/src/preview/formula_hint.rs:117` `a_long_reason_stays_in_the_pane_and_in_three_lines` | AUTOMATED PASS |
| P19-P05 | 滚走、拖选或公式改好后提示消失 | Automated | `crates/stickymd-desktop/src/shell/formula_hint_tests.rs:149` `a_frame_without_the_formula_there_takes_its_reason`；`crates/stickymd-desktop/src/shell/formula_hint_tests.rs:81` `a_selection_drag_shows_no_reason` | AUTOMATED PASS |
| P19-P06 | 提示框不进入文本索引，也不参与命中：按下它盖住的地方，选中的是下面的文字 | Automated | `crates/stickymd-desktop/src/shell/formula_hint_tests.rs:115` `the_box_takes_no_press_and_adds_no_text` | AUTOMATED PASS |
| P19-P07 | 透明度弹层或提示条盖住公式处不算 hover；公式错误在标题中不盖过未保存状态 | Automated | `crates/stickymd-desktop/src/shell/formula_hint_tests.rs:196` `a_formula_under_the_opacity_popup_shows_no_reason`；`crates/stickymd-desktop/src/shell/formula_hint_tests.rs:101` `a_formula_under_the_notice_bar_shows_no_reason`；`crates/stickymd-desktop/src/title.rs:254` `a_formula_error_never_hides_unsaved_text` | AUTOMATED PASS |
| P19-P08 | 提示用中文说明发生了什么，原始错误只作附加，不出现内部枚举名 | Automated | `crates/stickymd-app/src/flow/notice/catalog/tests.rs:218` `a_notice_says_in_chinese_what_happened`；`crates/stickymd-app/src/flow/notice/catalog/tests.rs:194` `every_notice_takes_the_class_of_its_plan_rule` | AUTOMATED PASS |

## Z 冻结正文

- 契约：`09` #dock-auto-hide、#tray-lifecycle。

| ID | Requirement | Mode | Evidence | Status |
| --- | --- | --- | --- | --- |
| P19-Z01 | 恢复待选、图片核对、等待隐藏、退出中、收起在边缘、隐藏在托盘时，键盘、IME、按钮与面板替换都不改正文，由应用层同一处判定 | Automated | `crates/stickymd-app/src/session/decision_tests.rs:824` `a_frozen_note_refuses_every_edit`；`crates/stickymd-desktop/src/shell/frozen_note_tests.rs:91` `a_button_edits_the_note_only_with_every_gate_open`；`crates/stickymd-desktop/src/shell/frozen_note_tests.rs:123` `a_press_during_a_quit_leaves_the_saved_note_as_it_was`；`crates/stickymd-app/src/interaction/rules/tests.rs:250` `input_changes_the_note_only_with_every_gate_open` | AUTOMATED PASS |
| P19-Z02 | 收起与未聚焦的 hover 展开状态不接受编辑 | Automated | `crates/stickymd-app/src/flow/window/reducer.rs:2143` `collapsed_and_unfocused_hover_reveal_never_accept_editor_mutation` | AUTOMATED PASS |
| P19-Z03 | 冻结时被拒绝的剪切不写剪贴板，被拒绝的粘贴不读剪贴板 | Automated | `crates/stickymd-app/src/session/decision_tests.rs:1147` `a_frozen_note_touches_no_clipboard` | AUTOMATED PASS |
| P19-Z04 | 恢复与外部冲突的选择（F6、F7 与提示条按钮）不受冻结限制 | Automated | `crates/stickymd-app/src/session/decision_tests.rs:1178` `a_recovery_choice_is_taken_while_the_note_is_frozen`；`crates/stickymd-app/src/session/notice_tests.rs:439` `a_conflict_is_resolved_while_the_note_is_frozen`；`crates/stickymd-desktop/src/shell/notice_bar_tests.rs:129` `a_button_of_the_bar_gives_its_choice`；`crates/stickymd-desktop/src/shell/keyboard_owner_tests.rs:417` `an_unbound_modifier_keeps_esc_and_the_choices` | AUTOMATED PASS |
| P19-Z05 | 退出时图片清理与配置两步完成后都重新核对正文，仍需保存则回到保存步，不带着未保存的正文退出 | Automated | `crates/stickymd-app/src/flow/window/reducer.rs:1428` `a_note_unsaved_at_the_image_barrier_is_saved_before_the_configuration`；`crates/stickymd-app/src/flow/window/reducer.rs:1405` `a_note_unsaved_at_the_config_barrier_is_saved_before_the_exit`；`crates/stickymd-app/src/session/tests.rs:396` `a_note_owed_at_the_last_barrier_is_written_once_more`；`crates/stickymd-app/src/flow/persistence.rs:434` `a_save_begun_after_the_file_went_missing_discharges_the_recreate` | AUTOMATED PASS |
| P19-Z06 | 退出期间放弃的隐藏（被拒绝或保存失败）不恢复输入 | Automated | `crates/stickymd-app/src/flow/window/show_receipt_tests.rs:651` `a_hide_rejected_during_a_quit_gives_no_input_back`；`crates/stickymd-app/src/flow/window/show_receipt_tests.rs:667` `a_hide_save_failed_during_a_quit_gives_no_input_back` | AUTOMATED PASS |
| P19-Z07 | 会让便签文件超过 16 MiB 的编辑、全部替换或撤销整个不执行，恰好 16 MiB 可以，CRLF 的换行按两个字节算；已经超出的便签仍可删减 | Automated | `crates/stickymd-core/src/document.rs:575` `an_edit_may_fill_the_largest_file_but_not_pass_it`、`:607` `an_undo_does_not_pass_the_largest_file_either`；`crates/stickymd-app/src/flow/editor.rs:1454` `a_replace_all_past_the_largest_note_changes_nothing` | AUTOMATED PASS |

## X 功能之间的相互影响

- 契约：`07` #source-find-replace、#ime-semantics、#composition-kept、#common-editing；`06` #reading-position、#split-scroll-sync。

| ID | Requirement | Mode | Evidence | Status |
| --- | --- | --- | --- | --- |
| P19-X01 | 查找 × 选区：在面板内移动 cursor、切换字段、编辑 replacement、组字、输入法开关、没有删掉内容的删除键，都不改正文选区与视口 | Automated | `crates/stickymd-desktop/src/shell/feature_seam_tests.rs:72` `what_leaves_the_query_alone_leaves_the_note_alone` | AUTOMATED PASS |
| P19-X02 | 查找 × 键盘归属：键盘归正文时按大小写开关，从用户当时的位置搜索，与先交还键盘再切换结果相同 | Automated | `crates/stickymd-desktop/src/shell/feature_seam_tests.rs:134` `the_case_button_searches_from_where_the_user_is` | AUTOMATED PASS |
| P19-X03 | 查找 × 编辑键：面板打开而键盘归正文时，回车、Tab、删除、方向、翻页、按词与全选的结果与面板关闭时相同，query 不变 | Automated | `crates/stickymd-desktop/src/shell/keyboard_owner_tests.rs:275` `an_open_panel_leaves_the_notes_keys_as_they_are` | AUTOMATED PASS |
| P19-X04 | 查找 × 视图切换：停放与恢复保留键盘归属；恢复时选区跟随 active match，但视口以阅读位置为准；键盘归正文时选区不动 | Automated | `crates/stickymd-desktop/src/shell/reading_position/tests.rs:263` `resuming_search_selects_the_match_without_scrolling_to_it`；`crates/stickymd-app/src/session/decision_tests.rs:579` `a_parked_search_comes_back_with_the_keyboard_where_it_was` | AUTOMATED PASS |
| P19-X05 | 焦点 × 视口：失去或重新得到焦点、输入法开关不移动 Source 或 Preview，记住的位置仍有效；之后输入、组字与移动 caret 仍会露出 caret | Automated | `crates/stickymd-desktop/src/shell/feature_seam_tests.rs:159` `a_focus_change_leaves_the_viewport_where_it_is`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:1146` `a_focus_change_keeps_the_remembered_position` | AUTOMATED PASS |
| P19-X06 | 组字 × 正文改变：外部重载、`$` 转换或图片粘贴的回执之后，commit 插入到改变后的 caret 处，不替换任何文字，选中文字后开始的组字也是；撤销一次回到上屏前的正文 | Automated | `crates/stickymd-app/src/session/notice_tests.rs:457` `a_composition_over_a_reload_replaces_nothing`；`crates/stickymd-desktop/src/shell/feature_seam_tests.rs:291` `a_composition_commits_at_the_caret_the_change_left`；`crates/stickymd-desktop/src/shell/phase15_worker_receipt_tests.rs:136` `a_composition_commits_after_the_image_pasted_under_it` | AUTOMATED PASS |
| P19-X07 | 组字 × 编辑键：回车、Tab、删除、按词、翻页、方向、Home 与全选都不改正文、选区与视口，组字继续；全选与尚未松开的拖选不扩大 commit 替换的范围，拖选越界时也不滚动；`Commit` 处理完后拖选才继续，暂停的时间不计入滚动，没动过的指针不选中新文字 | Automated | `crates/stickymd-desktop/src/shell/drag_autoscroll/tests.rs:838` `a_commit_under_a_held_drag_replaces_what_the_composition_began_over`；`crates/stickymd-desktop/src/shell/drag_autoscroll/tests.rs:782` `a_rested_drag_makes_no_step_for_the_rest`；`crates/stickymd-desktop/src/shell/drag_autoscroll/tests.rs:814` `a_rested_drag_reaches_a_pointer_that_stopped_inside`；`crates/stickymd-desktop/src/shell/drag_autoscroll/tests.rs:873` `a_still_press_selects_nothing_of_the_committed_text`；`crates/stickymd-desktop/src/shell/drag_autoscroll/tests.rs:718` `a_source_drag_rests_while_the_note_composes`；`crates/stickymd-desktop/src/shell/drag_autoscroll/tests.rs:889` `a_preview_drag_scrolls_over_a_held_composition`；`crates/stickymd-desktop/src/shell/feature_seam_tests.rs:324` `select_all_during_a_composition_does_not_widen_what_it_replaces`；`crates/stickymd-desktop/src/shell/feature_seam_tests.rs:347` `a_drag_held_into_a_composition_does_not_widen_what_it_replaces`；`crates/stickymd-app/src/interaction/session.rs:590` `a_commit_replaces_the_selection`；`crates/stickymd-desktop/src/shell/common_editing_tests.rs:566` `a_composition_keeps_the_editing_keys`；`crates/stickymd-desktop/src/shell/common_editing_tests.rs:269` `word_keys_belong_to_their_table`；`crates/stickymd-desktop/src/shell/keyboard_owner_tests.rs:196` `tab_shifts_selected_lines_and_inserts_spaces_at_a_caret` | AUTOMATED PASS |
| P19-X08 | 拖选 × 正文改变：按住期间输入或外部重载后，拖动从新的 caret 按字符继续 | Automated | `crates/stickymd-desktop/src/shell/common_editing_tests.rs:145` `typing_during_a_word_drag_leaves_no_old_range_behind`；`crates/stickymd-app/src/session/notice_tests.rs:399` `external_reload_reanchors_word_and_line_drags_at_the_new_active_end` | AUTOMATED PASS |
| P19-X09 | 跟随 × 提示条：被提示条盖住的行不算能看到，Preview 把它滚到提示条之上 | Automated | `crates/stickymd-desktop/src/shell/reading_position/tests.rs:1095` `a_row_under_the_notice_bar_is_brought_above_it`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:938` `undo_paste_and_replace_all_follow_their_edit_caret` | AUTOMATED PASS |
| P19-X10 | 跟随 × 外部重载、隐藏：外部重载不产生跟随目标；隐藏再显示后，待定目标与迟到的回执都不移动 Preview | Automated | `crates/stickymd-desktop/src/shell/reading_position/tests.rs:529` `external_reload_in_split_does_not_create_a_follow_target`；`crates/stickymd-desktop/src/shell/reading_position/tests.rs:506` `hide_and_show_discards_a_pending_alignment_even_when_the_receipt_arrives_after_show` | AUTOMATED PASS |
| P19-X11 | 滚动 × 编辑会话：滚动模块只借用两个投影，不改正文、generation 与组字 | Automated | `crates/stickymd-desktop/src/shell/scroll_application/tests.rs:100` `pane_scroll_preserves_text_generation_selection_caret_and_preedit` | AUTOMATED PASS |
| P19-X12 | 组字 × 输入法：离开组字，或应用自己取消组字（Esc、撤销、重做、剪切、粘贴、收起、隐藏、退出）时，宿主只被告知一次放弃组字，输入法自己结束的不告知；迟到的 `Commit` 不写入，下一次组字正常；已保留的文字不受输入法事件影响 | Automated | `crates/stickymd-desktop/src/shell/composition_tests.rs:411` `a_dropped_composition_is_written_nowhere_and_the_next_one_is`；`crates/stickymd-desktop/src/shell/composition_tests.rs:474` `a_composition_the_input_method_ends_is_not_discarded`；`crates/stickymd-app/src/interaction/session.rs:518` `a_held_composition_is_out_of_the_input_methods_reach`；`crates/stickymd-desktop/src/shell/composition_tests.rs:205` `what_the_input_method_still_sends_is_written_nowhere`；`crates/stickymd-desktop/src/shell/composition_tests.rs:100` `a_press_on_the_note_keeps_the_composition_where_it_was` | AUTOMATED PASS |
| P19-X13 | 组字 × 失焦、切换视图：文字写进正文，失焦时随后保存 | Automated | `crates/stickymd-desktop/src/shell/composition_tests.rs:360` `losing_the_focus_keeps_the_composition_and_saves_it`；`crates/stickymd-desktop/src/shell/composition_tests.rs:380` `a_view_change_keeps_the_composition` | AUTOMATED PASS |
| P19-X14 | 组字 × 视口：离开组字时的写入不滚动 Source，也不带动 Preview 跟随 | Automated | `crates/stickymd-desktop/src/shell/composition_tests.rs:227` `neither_view_moves_to_what_was_written` | AUTOMATED PASS |
| P19-X15 | 组字 × 冻结、取消：正文不接受编辑时、替换大到无法撤销时不写入；冻结期间的组字不论是否显示过都放弃并从屏幕清除，解冻后迟到的 `Commit` 不替换当时的选区，下一次组字正常；退出取消后不恢复；Esc、撤销、剪切照旧不留文字；工具栏按钮不结束组字 | Automated | `crates/stickymd-desktop/src/shell/composition_tests.rs:642` `a_composition_over_more_than_undo_holds_is_dropped`；`crates/stickymd-core/src/document.rs:722` `can_undo_replacing_says_what_the_history_then_does`；`crates/stickymd-desktop/src/shell/composition_tests.rs:695` `a_cancelled_quit_brings_no_composition_back`；`crates/stickymd-desktop/src/shell/composition_tests.rs:394` `a_frozen_note_takes_no_composition`；`crates/stickymd-desktop/src/shell/composition_tests.rs:411` `a_dropped_composition_is_written_nowhere_and_the_next_one_is`；`crates/stickymd-desktop/src/shell/composition_tests.rs:495` `a_composition_in_a_frozen_note_is_written_nowhere_once_it_thaws`；`crates/stickymd-desktop/src/shell/composition_tests.rs:540` `a_composition_that_goes_in_a_frozen_note_leaves_the_screen`；`crates/stickymd-desktop/src/shell/composition_tests.rs:560` `the_toolbar_and_a_scrollbar_leave_the_composition_alone` | AUTOMATED PASS |
| P19-X16 | 按住 Preview × 正文改变：按住期间正文改变后，文字写在改变后的 caret 处，不替换别的内容 | Automated | `crates/stickymd-desktop/src/shell/composition_tests.rs:583` `a_change_under_a_held_composition_loses_nothing` | AUTOMATED PASS |

## R 算法与性能

- 契约：`10` 输入延迟表；`07` #source-editor。

| ID | Requirement | Mode | Evidence | Status |
| --- | --- | --- | --- | --- |
| P19-R01 | 整篇编辑（全选缩进、全部替换、大段粘贴、它们的撤销、`$`）只排版一屏，与笔记长度无关；5,000 行笔记排版不到 80 行 | Automated | `crates/stickymd-render/src/source/projection.rs:1292` `an_edit_of_the_whole_note_lays_out_only_what_shows` | AUTOMATED PASS |
| P19-R02 | 列表回车的耗时不超过同一次运行中同一文档一次解析的 2 倍（普通笔记、单一长列表、标记下大量空行）；在 1 MiB 笔记开头回车不到一次解析的十分之一；不像列表项的行不解析 | Automated | `crates/stickymd-render/src/list_continuation.rs:303` `phase19_list_enter_costs_one_parse`；`crates/stickymd-render/src/list_continuation.rs:362` `the_lookahead_stops_before_the_rest_of_the_note` | AUTOMATED PASS |
| P19-R03 | 按词操作只分析所在的无空白片段：片段增大 16 倍，耗时不超过 32 倍；在 1 MiB 普通文本中间与在 1 KiB 中耗时相近（不超过 4 倍） | Automated | `crates/stickymd-app/src/interaction/words.rs:226` `phase19_word_steps_stay_linear` | AUTOMATED PASS |
| P19-R04 | 逐键编辑的 Source 路径（删除、换行、撤销、绘制）在 100 KiB 与 1 MiB 下不越过 `10` 的失败线 | Automated | `crates/stickymd-desktop/src/shell/mod.rs:892` `phase3_source_pipeline_release_baseline` | AUTOMATED PASS |

## 程序判定不了的部分

以下没有列成通过，也不影响上面各行的判定：

- **Windows 真实按键与输入法：** 2026-12-23 在实机上逐项试过常用编辑操作，没有发现与合同不符之处，含微软拼音下的 Shift+Space 与英国布局的 AltGr；组字中点击别处的处理合同没有写明（[报告](../report/2026-12-23-windows-combined-check.md)）。微信输入法下的 Shift+Space、其他布局的 AltGr，以及面板与正文之间交接键盘时候选窗的位置仍未测。
- **macOS 真实应用：** 2026-12-22 在虚拟机中逐项试过常用编辑操作（见 [`coverage-matrix`](../coverage-matrix.md)）；之后的修正（焦点不移动视口、组字期间正文改变、删除一屏后的空白）只有本矩阵的测试，没有在真实应用中再试。
- **选中文字后组字，其间外部重载、按 `$`、全选或拖选，再选词上屏：** X06、X07 按 winit 的事件顺序（空的 `Preedit`，再 `Commit`）判定。Windows 的微软拼音与微信输入法已由脚本实测，与合同相符（[2026-12-27 报告](../report/2026-12-27-windows-pre-release-check.md)）；macOS 真实输入法 `NOT TESTED`。
- **应用取消组字后输入法是否放弃它：** X12、X15 判定宿主被告知与迟到的 `Commit` 不写入；Windows 的两种输入法已由脚本实测，取消后没有迟到的文字（[2026-12-27 报告](../report/2026-12-27-windows-pre-release-check.md)）；macOS 真实输入法 `NOT TESTED`。
- **系统双击节奏与触控板手感：** 连击条件用固定的 500 ms 与 3 DIP，不读取系统设置。
- **观感：** 整段标记、公式提示框的颜色与对比度只判定“画了、在哪里”，不判定是否好看。

### 离开组字时保留文字：真实输入法检查（Windows 已实测，macOS `NOT TESTED`）

S15 至 S17、X12 至 X16 用模拟的输入法事件判定。真实输入法留下什么文字、是否听从“放弃组字”、取消时发出哪些事件，只有真实运行能回答。
Windows 上第 5 项的“点击别的窗口再回来”由 G4-06（[phase-14](phase-14.md) 的 P14-A30）对两种输入法自动检查，其余各项仍须按下面的步骤做。
对微软拼音、微信输入法（Windows）与系统简体拼音（macOS，`mac-test` 虚拟机）各做一遍；macOS 微信输入法只装在 USER 本机，留给 USER。

检查步骤（各项结果见下表）：

1. 输入 `nihao` 不选词，点击 Source 别处：拼音留在原处，只有一份。记下写入的确切字符串。
2. 接着输入并选词：新词在点击处，旧拼音不再出现；点击后直接打中文标点，标点不丢。
3. 组字中点击、拖选 Preview，再点链接：文字留在原处，链接打开；拖选后 1 秒内复制，得到选中的内容。
   约 1 秒后新画面到达，选中会自动取消，这是批准时接受的代价，不算缺陷。
4. 选中文字后组字，再点击别处：选中的文字被替换，撤销一次恢复。
5. 组字中切到别的窗口（Alt/Cmd+Tab 与点击别的窗口各一次）再回来，以及用 Ctrl/Cmd+1/2/3 与工具栏按钮切换视图：文字留在原处，只有一份。
   Windows 上切走后点击便签回来：StickyMD 是工具窗口，Alt+Tab 切不回来。
   若切走后文字消失，说明输入法先于失焦通知清空了组字，请记下。
6. 组字中按 Esc：什么也不留下。
7. 组字中按住 Preview，拖到窗口外松开；再做一次，按住时用 Alt/Cmd+Tab 切走后松开：文字写入正文，不会一直停在带下划线的状态。
8. 组字中点击 Source，随即按 Ctrl/Cmd+F：搜索框里不出现刚才的组字文字。

macOS 上若输入法不理会放弃，它的文字会作为普通按键文字到达，不受“忽略迟到的 `Commit`”保护；第 1、2 项能看出来。

| 检查 | Windows 微软拼音 | Windows 微信输入法 | macOS 系统简体拼音 | macOS 微信输入法 |
| --- | --- | --- | --- | --- |
| 1 至 4、6 至 8 | 实测通过 | 实测通过 | `NOT TESTED` | `NOT TESTED` |
| 5 切走再回来 | 实测通过 | 实测通过 | `NOT TESTED` | `NOT TESTED` |
| 5 用 Ctrl/Cmd+1/2/3 切换视图 | 组字时按键不起作用，未能检验 | 实测通过 | `NOT TESTED` | `NOT TESTED` |
| 5 用工具栏按钮切换视图 | 实测通过（3 次） | 实测通过（3 次） | `NOT TESTED` | `NOT TESTED` |

**2026-12-24，脚本驱动的 Windows 实测**（不是 USER 人工通过，也不改变上面各验收行的 Mode 与 Status；依据 Windows 会话的报告，未另行核对原始数据）：

- 环境：Windows 11 10.0.26300.10251，单屏 2560x1440、96 DPI；EXE 由 `0327ceee`（PR #52）构建。在同一台机器上 `cargo test -p stickymd-win --locked`：143 通过，0 失败，3 忽略。
- 两种输入法都没有一处拼音出现两次。写入的确切字符串都是 `ni'hao`，带隔音符；撤销一次即去掉。
- 点击后直接打逗号，得到一个全角逗号。选中 `target` 组字再点击别处，`start target end` 变成 `start ni'hao end`，撤销一次恢复。
- 拖选 Preview，按下约 1 秒后复制，得到选中的内容。切走时文字立即写入，回来后仍只有一份。
- 微软拼音组字时 Ctrl+1/2/3 不起作用：视图不变，组字继续，空格正常上屏，之后这些键又能用；没有丢字。不含本改动的构建（PR #51）表现相同，所以不是本改动引入的。
- 原始数据在测试机的 `E:\gitclone\StickyMD\dist\diagnostics\2026-12-23-windows-pr51-pr52`（`i52\`），不在仓库里。第 5 项的补测（点击回来、Ctrl+1/2/3、工具栏按钮）只有屏幕输出，没有存成文件。
