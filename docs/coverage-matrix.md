# coverage-matrix.md - 契约覆盖矩阵

2026-12-29 两条合同规则写明现有行为（USER 批准 2026-12-29；产品代码不变）：

- **Plan：** `05` `text-encoding-newlines`（写入正文的 `\r` 转成换行，文件中原有的保留）；`06` “Preview 文本选择”（选区变化可以重建命中表，不得重排）。
- **功能投影：** 功能文档“自动保存”节的回车符一条；`06` 的规则用户不可见，没有投影。
- **验收：** [Phase 04](acceptance-cases/phase-04.md) 与 [Phase 05](acceptance-cases/phase-05.md) 末节，均为 Automated。
- **代码：** `crates/stickymd-app/src/flow/editor.rs` 的 `normalize_runtime_newlines`；`crates/stickymd-render/src/preview/paint.rs` 的 `paint_document`。

2026-12-25 组字替换的范围（USER 同意修复；在分支 `fix/composition-range`）：

- **Plan：** `07` `ime-semantics`（全选与拖选 USER 批准 2026-12-25）、`composition-kept`（应用取消组字时通知输入法、冻结期间的组字一律放弃，USER 批准 2026-12-25）；`09` `drag-selection-autoscroll`。
- **验收：** [Phase 19](acceptance-cases/phase-19.md) P19-X06、P19-X07、P19-X12、P19-X15，Automated；真实输入法 `NOT TESTED`。
- **代码：** 组字要替换的就是 `EditorSession::selection`，不另存一份；组字期间只有正文改变能移动它（`crates/stickymd-app/src/interaction/session.rs`）。
  应用自己取消组字只有一个入口（`session/document.rs` 的 `cancel_composition`）；组字期间正文的其他键在 `note_keys.rs` 一处拦下，拖选在 `drag_autoscroll.rs` 暂停。
- **测试：** `shell::feature_seam_tests`、`shell::composition_tests`、`shell::drag_autoscroll::tests`、`session::notice_tests` 与 `EditorSession` 的 `a_commit_replaces_the_selection`，按 winit 的事件顺序先发空的 `Preedit`。

2026-12-24 离开组字时保留文字（USER 批准 2026-12-24；在分支 `claude/intelligent-montalcini-96f311`）：

- **Plan：** `07` `composition-kept`；`06` `split-scroll-sync`；`09` 两个平台的实现映射。
- **验收：** [Phase 19](acceptance-cases/phase-19.md) P19-S15 至 S17、P19-X12 至 X16，全部 Automated；真实输入法清单与结果在该文件末尾：Windows 于 2026-12-24 脚本实测，macOS `NOT TESTED`。
- **代码：** 组字归谁与忽略迟到的 `Commit`（`crates/stickymd-app/src/interaction/session.rs`）；写入正文（`session/document.rs`）；
  按下、按住与换算（`crates/stickymd-desktop/src/shell/composition.rs`）；`Host::discard_composition` 的两个 adapter
  （`apps/stickymd-win/src/platform/windows/input_method.rs`、`apps/stickymd-mac/src/platform/macos/window.rs`）。
- **测试：** `shell::composition_tests`；`EditorSession` 的 `a_held_composition_is_out_of_the_input_methods_reach`；Core 的 `can_undo_replacing_says_what_the_history_then_does`。

2026-12-23 Phase 19 常用编辑操作及其相互影响（USER 2026-12-23 要求解耦、自动化验收矩阵与优化；在分支 `refactor/editing-modules`）：

- **Plan：** `11` `phase-19-editing-operations`；`07` `source-editor`、`source-find-replace`、`ime-semantics`、`common-editing`、`undo-grouping` 与 `06`
  `reading-position` 的新增规则（USER 批准 2026-12-23）。
- **验收：** [Phase 19](acceptance-cases/phase-19.md) 79 行（2026-12-24 起 87 行），全部 Automated；入口 `tools/smoke/phase-19.ps1` 与 `stickymd-smoke phase 19 --performance`。
- **代码：** 选区唯一写入口与删除意图（`crates/stickymd-app/src/interaction/session.rs`、`instruction/intent.rs`）；面板何时影响正文（`session/search.rs`）；
  正文自己的键（`crates/stickymd-desktop/src/shell/note_keys.rs`）；只排版一屏（`crates/stickymd-render/src/source/projection.rs` 的 `show_from`）；
  预览排版只有一处（`preview/pipeline.rs` 的 `lay_out`）。
- **测试：** 功能相遇的情形在 `shell::feature_seam_tests`；其余见矩阵。逐条改坏 57 处规则，对应测试都失败（[任务记录](tasks/phase-19-editing-operations.md)）。
- **未覆盖：** Windows 实机按键与输入法；修正后的 macOS 真实应用。

2026-12-22 常用编辑操作（USER 2026-12-22 同意补齐，细则 USER 2026-12-23 批准；在分支 `feat/common-editing`）：

- **Plan：** `07` `common-editing`（选词选行、按词移动与删除、翻页、续列表）、`source-find-replace`（查找起点、整段待替换）、`macos-input`（键表）；
  `06` `reading-position`（切换视图保留位置）、`split-scroll-sync`（打字时跟随）、`preview-keyboard-scroll`。
- **功能投影：** 功能文档的编辑、三种视图与查找替换各条。
- **验收：** [AC-002、AC-038、AC-042](acceptance-cases/00_v1_acceptance.md)。
- **代码：** `crates/stickymd-app/src/interaction/words.rs`（分词，纯函数）、`interaction/session.rs`（按词移动、删除与按单位拖选）、
  `interaction/search.rs`（起点与整段标记）、`flow/editor.rs`（`InsertNewline`）；`crates/stickymd-render/src/list_continuation.rs`（续列表，Comrak 判定）、
  `source/geometry.rs`（`character_under`）、`source/rendering.rs`（`paint_ui_field_mark`）；`crates/stickymd-desktop/src/input/{clicks,keymap}.rs`、
  `shell/{input,pointer,drag_autoscroll,preview_input}.rs`。视图保位与跟随：`flow/preview.rs` 与 `flow/preview_io.rs`
  （绑定 generation 与视图的一次性对齐目标、回执接纳）、`crates/stickymd-render/src/preview/{pipeline,scroll}.rs`（排版后、绘制前换算）、
  `crates/stickymd-desktop/src/shell/reading_position.rs`（往返的确切位置，窗口大小或缩放变化即作废）。
- **测试：** `interaction::words::tests`、`list_continuation::tests`、`input::clicks::tests`、`input::keymap::tests`、`shell::common_editing_tests`、
  `source::geometry::hit_visible_tests`、`source::rendering` 的整段标记一项。`shell::reading_position::tests`（真实 worker 回执）。
- **虚拟机确认（2026-12-22，macOS）：** 选词选行、按词删除与撤销、续列表、查找起点与整段替换、切换视图保位、分栏跟随逐项试过，与合同一致。Windows 实机未测。
  审查修复后以 `edb7322` 的 Release 构建复查同样各项，另加“空标记下一行有内容时回车不删标记”，均符合。
- **跨模型审查（2026-12-22）：** Codex 审编辑操作两轮，第一轮 4 个 BLOCKER 与 5 个 SHOULD_FIX，修复复审 2 个 BLOCKER 与 4 个 SHOULD_FIX；
  Opus 审 Codex 所写的视图对齐一轮，无 BLOCKER、6 个 SHOULD_FIX；以上均已修（`3176b5f`、`0750df1`、`5fe7a42`）。末轮由 Antigravity（Gemini）审后两个提交：无 BLOCKER，
  4 个 SHOULD_FIX 中两个已修（`edb7322`，此提交未再送审），另两个不改：没有能填满窗格的帧时构建不等防抖（否则窗格空白，同时至多一个构建在途）；
  防抖期间宽度改去又改回会多解析一次（结果正确）。

2026-12-22 编辑安全与提示六处（USER 2026-12-22 批准；源于全局自查与模拟用户试用；在分支 `fix/editing-safety`）：

- **Plan：** `07` `source-editor`（Tab 与 Shift+Tab 不替换选中文字、空历史的撤销重做无动作、内容变短后滚动位置不越过末端）、
  `source-find-replace`（全部替换的撤销前选区、键盘归属）、`macos-input`（Ctrl 组合键不输入文字）；`06` `math-error-hint`（公式出错原因画在窗口内）；
  `09` `notices`（提示用中文说明，不出现内部枚举名）。
- **功能投影：** 功能文档的编辑、查找替换与公式各条。
- **验收：** [AC-009、AC-038](acceptance-cases/00_v1_acceptance.md)；公式提示为 AC-015 的 hover 一项。
- **代码：** `crates/stickymd-app/src/line_shift.rs`（缩进与反缩进，纯函数）、`source_search.rs`（全部替换时跟随 caret）、
  `flow/editor.rs`（`ShiftLines`、全部替换的选区、空历史）、`interaction/search.rs` 与 `session/search.rs`（面板与正文之间的键盘归属）、
  `flow/notice/catalog.rs`（中文提示）；`crates/stickymd-desktop/src/input/keymap.rs`（`unbound_held`）、`shell/{input,pointer,search_controller}.rs`、
  `preview/formula_hint.rs` 与 `shell/preview_input.rs`（公式提示框）；`crates/stickymd-render/src/source/projection.rs`（编辑、重载与视口变化后夹住滚动位置）。
- **测试：** `line_shift::tests`、`source_search::tests`、`flow::editor::tests`、`session::decision_tests`、`flow::notice::catalog::tests`；
  `shell::keyboard_owner_tests`、`shell::formula_hint_tests`、`preview::formula_hint::tests`；`source::scrollbar::tests`。
- **虚拟机确认（2026-12-22，macOS，`571fa09`）：** 六处逐项复现原步骤，结果与合同一致。Windows 实机（Tab、AltGr、输入法与查找面板的键盘归属）未测。
- **跨模型审查（Codex，2026-12-22）两轮：** 第一轮 1 个 BLOCKER 与 6 个 SHOULD_FIX，SHOULD_FIX 已修并补测试（激活失败只改了提示文字）；修复复审无 BLOCKER。
  退出已冻结编辑时查找面板的替换仍能改正文（`main` 上已有）：已复现并修复，见下一条；未修：
  全部替换为相同文字时正文与选区都不变；Windows 拒绝激活已可见窗口时没有提示（未验证）。

2026-12-22 编辑冻结对每个入口相同（修复 `main` 上已有的丢失更新；USER 2026-12-22 要求先修再推送）：

- **Plan：** `09` `dock-auto-hide`（冻结状态与入口）与 `tray-lifecycle`（GC 与配置两步完成时重新核对 note）；`05` `#recovery` 第 7 条不变。
- **原因：** 键盘与 IME 先问 `mutation_allowed`，查找面板的替换与全部替换没有判定，工具栏 `$` 只看输入是否停用。前者在退出、等待隐藏时仍改正文，
  落在最后一次保存之后、等待设置保存期间的替换随进程退出丢失；后者在恢复待处理或资产对账期间仍改正文（随后的恢复选择会覆盖它，磁盘文件不受影响）。
- **代码：** `crates/stickymd-app/src/instruction/intent.rs`（`AppIntent::edits_note`，穷举）、`session/{mod,document,search}.rs`（`takes_edits` 是唯一判定，
  `dispatch` 与 `replace_current_match` 共用）、`flow/window/lifecycle.rs`（配置屏障重新核对 note；退出期间放弃的隐藏不再恢复输入）、
  `flow/persistence.rs`（发现文件缺失之后开始的任何一次成功保存都履行重建，退出回到保存这一步后不会反复重写）；
  `crates/stickymd-desktop/src/shell/search_controller.rs`（输入停用时面板不接受按下）。
- **测试：** `session::decision_tests::a_frozen_note_refuses_every_edit`（四种冻结状态各试十种编辑与替换当前，另有不冻结的对照）、`flow::window::reducer` 一项与 `show_receipt_tests` 两项、
  `flow::persistence` 与 `session::tests::a_note_owed_at_the_last_barrier_is_written_once_more`、`shell::frozen_note_tests`（真实按下路径，
  三个按钮 × 退出、恢复、对账、输入停用的全部组合，以及退出三个阶段）；各处修改逐处还原时均有测试失败。
- **跨模型审查（Gemini，经 `agy`，2026-12-22）：** 无 BLOCKER；2 个 SHOULD_FIX（重建失败后反复重写、隐藏保存失败时恢复输入）与测试缺口均已修（`ae6c9e5`），修复差异复审无发现。
- **未做：** 没有在运行中的应用里点按确认，只有上述走真实按下处理的测试。退出或恢复期间 Ctrl/Cmd+滚轮仍能改缩放，按住透明度滑块时 Cmd+Q 仍会预览透明度，都不涉及正文，未改。

2026-11-27 拖选自动滚动（USER 2026-11-27 批准；源于长选区拖出窗口后无法继续的反馈；在分支 `fix/drag-select-autoscroll`，0.3.0 之后合入）：

- **Plan：** `09` `drag-selection-autoscroll`（活动端夹在窗格内、越过上下边缘按越界距离垂直滚动、事件循环唤醒驱动、四种结束方式与窗口不接受编辑）；
  `07` `source-editor` 与 `06` “Preview 文本选择”各一条指向它。
- **功能投影：** 功能文档“三种视图”节的“长选区”。
- **验收：** [Phase 05](acceptance-cases/phase-05.md) P05-S01（程序断言）；原生的窗外指针事件与真实触控板手感为具名缺口。
- **代码：** `crates/stickymd-desktop/src/scroll/drag_autoscroll.rs`（越界距离、每次唤醒的滚动量与唤醒时钟，纯函数）、
  `crates/stickymd-desktop/src/shell/drag_autoscroll.rs`（Source 夹紧命中、Preview 一次一步、到端停止、结束两种选区拖动）；
  Render 层 `source/geometry.rs` 的 `hit_test_visible`（上下两端命中都留在可见行）、`source/scrollbar.rs` 的 `clamp_scroll_to_end`
  （像素滚动停在最后一屏，滚轮同受益）与 Preview 的 `try_hit_test`（无可选内容时为空）；
  接线在 `shell/pointer.rs`（移动与松开）、`shell/preview_input.rs`（空命中保持端点）、`shell/caret_runtime.rs`（`advance_and_next_wake`）、
  `lifecycle.rs`（失焦）、`preview_runtime.rs`（切换视图）、`presentation.rs`（resize 与最小化）、`window_runtime.rs`（输入停用）。
  跨模型审查（Codex，2026-11-27）两轮：第一轮 2 个 BLOCKER 与 4 个 SHOULD_FIX、修复复审 2 个 BLOCKER 与 5 个 SHOULD_FIX，
  逐条核实后修复并各有回归测试；未修的两项（宿主延迟呈现、千万像素级偏移的 `f32` 精度）理由见分支提交说明。

2026-11-26 macOS 视图诊断（审查 F7 的 A，USER 2026-11-24；自 `737d95e` 移植，[审查修复报告](report/2026-11-24-m5-producers-review-fixes.md)末节）：

- **Plan：** `10` `macos-gates`（“macOS 视图诊断”：`STICKYMD_DIAGNOSTIC_VIEW`，默认关闭）、`11` `phase-16-macos-host`（“资源运行进账本”：
  `mac-resources` schema 7 记每次运行的视图，`VIEW_UNREPORTED`、`WRONG_VIEW` 的运行无效，`--wrong-view` 校准）。
- **验收：** [Phase 16](acceptance-cases/phase-16.md) P16-R01、R02 的要求；[Phase 18](acceptance-cases/phase-18.md) P18-G04。
- **代码：** `crates/stickymd-desktop/src/geometry.rs`（`ViewGeometry::shown_view`）、`host.rs` 与 `shell/render.rs`（`PresentFacts.view`）；
  `apps/stickymd-mac/src/platform/macos/view_report.rs`（报告的写出）；`tools/stickymd-smoke/src/mac_resources/view.rs`（报告的读取）、
  `runner.rs`（每次运行读报告、校准）、`rows.rs` 与 `report.rs`（有效运行须报告其场景的视图）、`mac_ledger/resources.rs`（schema 8、拒绝校准）。

2026-11-24 macOS 发布门的两项生产者改动（M5 报告 Resolution 第 3 项，[M5 报告](report/2026-11-24-m5-macos-readiness-check.md)“生产者改动”节）：

- **Plan：** `11` `phase-16-macos-host`（“R03 的输入 ZIP”“资源运行进账本”：`mac-gui --zip`、证据与账本的 `zip_sha256`、`mac-resources` schema 5、
  R01 与 R02 的判定，R02 的中位数规则 USER 2026-11-24 批准）、`macos-readiness-check`（资源行与 R03 的账本判定，V03 是唯一尚无来源的行）。
- **验收：** [Phase 18](acceptance-cases/phase-18.md) P18-G04；P18-G02、G03 随判定更新；[Phase 16](acceptance-cases/phase-16.md) P16-R02、R03 的要求注明新来源。
- **代码：** `tools/stickymd-smoke/src/mac_gui/staging.rs`（R03 的下载目录：候选 ZIP 或自行打包、两项字节身份的核对）、`mac_gui/runner.rs`
  （运行前核对 `--zip`、证据的 `zip_sha256`）、`mac_ledger/record.rs`（R03 记录的可选字段）、`mac_ledger/resources.rs`（资源证据的登记）、
  `mac_resources/rows.rs`（R01、R02 从各次运行判定，写证据与登记共用）、`release/macos/ready/judge.rs`（R03 只认候选 ZIP；资源行同 `mac-gui` 行；
  V03 一类 `Comparison`）。跨模型审查的修复（[审查修复报告](report/2026-11-24-m5-producers-review-fixes.md)）另加 `mac_gui/snapshot.rs`
  （R03 的递归快照）、`mac_common/output.rs`（`--out` 守卫）与 `mac_ledger/producers.rs`（各生产者可写的行、R03 的检查表）。B9 按 USER 选定的 A
  另加 `mac_gui/native/vnodes.rs`（kqueue 写入观测，原生适配）、`mac_gui/translocation.rs`（“不写文件”的判定）、`mac_gui/translocation/facts.rs`
  （R03 的事实，导入器据此重算检查）与 `mac_gui/translocation/live.rs`（R03 的实际运行，从 `translocation.rs` 移出）。
  第三次复审另把三个工具的输出规则（已有的文件名、`--zip` 在其中、首次运行创建目录）收进 `mac_common/output.rs` 的 `prepare`。

2026-11-24 M5 macOS 就绪核对（[M5 报告](report/2026-11-24-m5-macos-readiness-check.md)）：

- **Plan：** `11` `macos-readiness-check`（R 上的源码测试收据的运行、格式与判定，就绪核对程序，Phase 16 行的分类，账本判定，尚无来源的行）、
  `macos-release-gate`（源码测试一行指向该格式）。
- **验收：** [Phase 18](acceptance-cases/phase-18.md) P18-G01（源码测试收据）、P18-G02（逐行核对与合同点名的两个坏样本）、
  P18-G03（发布用 USER 收据、waiver 与下载路径记录，USER 2026-11-24）；第二次复审后（同日，USER 决定 (a)–(d)）：源码测试收据 schema 2（逐个测试、
  显式运行）、`--candidate-sha256`、D04/D05 的结果与 `--macos-major`。
- **代码：** `tools/stickymd-smoke/src/release/macos/ready/`（`rows` 分类表、`source_receipt` 收据与运行器、`judge` 纯判定）；
  `release/macos/resolve.rs` 的 resolver 返回 receipt 摘要、两项字节身份与签名方式；`mac_ledger/release.rs`（发布用记录）与
  `mac-ledger receipt --release-source`、`waive`、`revoke --release-source`。R03 接收候选 ZIP 与资源行的字节绑定另开分支落地（见上一条）。

2026-11-21 平台构建输入收窄为打包 crate（USER 决定 2026-11-21，[验证报告](report/2026-11-20-phase-18-verification.md)末尾的 Resolution）：

- **Plan：** `11` `platform-artifact-reuse`（排除表、打包 crate、边界的证明、只改验证工具时、构建 workflow 中的验证只是自检，算法 v2）、
  `macos-release-gate`（R 上的源码测试，M5 核对）、`phase-16-macos-host`（产品输入指纹改由 `stickymd-package app-inputs` 计算）；
  `01` Platform Build Input Fingerprint。
- **验收：** [Phase 18](acceptance-cases/phase-18.md) P18-P05（指纹与沿用）、P18-P10（打包 crate 的边界）、P18-P11 与 P18-P12（产品发布图，macOS 与 Windows 主机）。
- **代码：** `tools/stickymd-package`（产出发布字节的全部代码与其公共代码，二进制 `stickymd-package`）；
  `tools/stickymd-smoke/src/release/platform_inputs.rs`（排除表 v2）、`governance/package_boundary.rs`（编译器看不到的边）、`governance/product_boundary.rs`（产品发布图的编译期输入，USER 2026-11-22“采用 B”）；
  `tools/release/invoke-package.ps1`、`build-app.sh`、`release-macos.yml` 的打包与 SBOM 步骤改调打包工具。M5 的核对程序尚未实现。

2026-11-19 Phase 18 macOS 安装版与公开分发（`v0.3.0` 起，2026-12-20 发布）：

- **Plan：** `01` Note Root、Platform Build Input Fingerprint、Release Attachment Set；`02` `portable-and-installed` 与 macOS 节；
  `04`、`09` 启动顺序与 macOS 单实例；`05` `note-root`、`startup-sequence`、`program-directory-identity`、`macos-storage`；`08` 资产位置；
  `11` `phase-18-macos-distribution`、`macos-release-gate`、`macos-release-artifact`、`platform-artifact-reuse`、`release-attachment-set`。
- **功能投影：** 功能文档的“macOS：安装版与便携版”一节。
- **验收：** [Phase 18](acceptance-cases/phase-18.md) 的 L、P、D 系列；每版的 macOS 发布证据记在候选报告，不写进矩阵。
- **代码：** `apps/stickymd-mac`（位置判定、启动、持久化）、`crates/stickymd-posix`（家目录、Note Root 句柄链与加锁）、
  `tools/stickymd-smoke/src/release`（`platform_inputs` 指纹与沿用、`attachments` 附件集合、`macos/` 晋升与 resolver）与
  `tools/stickymd-package`（2026-11-21 起：`platform`、`notices` 按平台、`macos/` 打包、清单与 SBOM）、`qualification/reuse.rs`（Windows 候选接受可沿用的构建来源）、
  `.github/workflows/release-macos.yml`、`promote-release.yml`、`.github/actions/verify-release-candidates`。
  两个 workflow 已在 `v0.3.0` 上真实运行，macOS 就绪核对（M5）为 `ready=true`，见[候选与发布记录](report/2026-11-26-v0.3.0-candidate-preparation.md)。
  P18-P04、P07、P09 的状态已随之更新；P18-P08 因 `release-macos.yml` 此后改过，仍为 `NOT TESTED`。
- **依据：** [分发报告（修订版）](report/2026-11-19-macos-public-distribution-decision-r2.md)、[安装版报告（修订版）](report/2026-11-19-macos-installed-note-location-r2.md)。

2026-11-14 Phase 17 设计；2026-11-16 起在分支 `feat/phase-17-copy-notices` 实现（随 `v0.3.0` 于 2026-12-20 发布）：

- **Plan：** `02` `copy-what-you-see`、`04` `notice-state`、`06` `preview-copy-semantics` / `preview-copy-rail`、
  `09` `notices` / `vertical-scrollbars`（Preview 文末留白）、`07` 复制反馈、`11` `phase-17-copy-and-notices`。
- **功能投影：** 功能文档的“下一版本（Phase 17）”一节。
- **验收：** [Phase 17](acceptance-cases/phase-17.md) 的 N、E、C、R 系列；自动行在 macOS 本机通过，
  人工行 P17-N12、P17-R06 仍为 `NOT TESTED`（macOS 部分已有 USER 收据，Windows 未测）；资源行 P17-C12 为 `AUTOMATED PASS`（macOS 进程内存门已测，Windows 资源运行由 USER 2026-11-18 豁免）；分支 Windows CI `44113614349` 在 `b4ccd6b` 构建并通过测试（M1–M4）。
- **代码：** 提示条 `crates/stickymd-app/src/flow/notice/` 与 `crates/stickymd-desktop/src/controls/notice_bar.rs`；
  文末留白 `crates/stickymd-render/src/preview/end_room.rs`；复制语义 `crates/stickymd-render/src/preview/copy/`；
  复制侧条 `crates/stickymd-render/src/preview/copy_rail.rs` 与 `crates/stickymd-desktop/src/shell/preview_copy_rail.rs`。
- **依据：** [提议报告](report/2026-11-14-copy-semantics-rail-notices.md)。设计于 macOS 版本发布后合入。

2026-10-22 Preview 资源与宽内容改进：Plan 04 `preview-view-session`、Plan 06
`math-raster-lifecycle` / `preview-horizontal-scroll`、Plan 08 `local-image-read-boundary`、
Plan 10 `preview-resource-assessment` → 功能投影“宽内容/数学公式” → AC-039/040/041 →
[Phase 05](acceptance-cases/phase-05.md)、[Phase 06](acceptance-cases/phase-06.md)、
[Phase 07](acceptance-cases/phase-07.md)、[Phase 10](acceptance-cases/phase-10.md) 的 R 系列。
独立分支已完成实现与自动化验证，R 系列自动项为 `AUTOMATED PASS`，P05-R03/P06-R03
人工项已获本次局部 USER 验收 `MANUAL PASS`；不继承历史候选的验收身份。结果、测量边界及代码职责见
[2026-10-22 实现验证报告](report/2026-10-22-preview-resource-implementation.md)。
后续本机 Release 资源实测、物理输入中断及完整复测、独立人工验收包见
[2026-10-22 验收准备报告](report/2026-10-22-preview-resource-acceptance.md)。USER 已确认原 1–7
其余项通过，随后确认长公式滚动补验通过；两次 EXE 身份与局部人工矩阵见
[2026-10-22 公式横向滚动报告](report/2026-10-22-display-math-horizontal-scroll.md)。
这些局部结果不构成完整桌面或发布资格化。

2026-10-08：plan 07 `semantic-math-delimiter-conversion` → 数学 `$` 按钮 →
[Phase 11-B 等号行连接](acceptance-cases/phase-11-b.md#math-equals-lines) →
`stickymd-render/src/math_text{,/tests}.rs` 与 `stickymd-app/src/flow/editor.rs`。
独立纯文本转换与原分隔符转换共用一次编辑事务；自动化入口沿用 `phase11b_`。
不改变 Markdown/RaTeX/Preview 语义，人工与 exact-candidate evidence 状态不变。

2026-11-12：plan 07 `semantic-math-delimiter-conversion`（等号行连接改为第一步并扩到
`\[`、`\(`、`$` 公式）→ 数学 `$` 按钮 →
[Phase 11-B 先连接等号行](acceptance-cases/phase-11-b.md#math-equals-first) →
`stickymd-render/src/math_text{,/tests}.rs`、`math_action{,/surroundings}.rs`、
`preview/semantic_conversion.rs`（引用定义位置错位，见
[RISK 报告](report/RISK-comrak-054-inline-positions.md)；2026-11-24 升级到 Comrak 1.2 后
位置正确，跳过已删除，见[升级评估](report/2026-11-24-comrak-1.2-upgrade.md)）与
`stickymd-app/src/flow/editor.rs`。
自动化入口沿用 `phase11b_`，Release 基线沿用 `phase11b_performance_`；
Windows 与 macOS 的真实按钮仍为 `NOT TESTED`。

> Plan Contract ↔ Feature Projection ↔ Acceptance Case ↔ Code Area ↔ Current Evidence。
> `Current Evidence` 只描述已验证范围；不得用模块存在代替端到端验收。
>
> 下方主表保留 `v0.1.0` exact source `64690ab8f86f63f3cbfeabbb0961276978c8f26d`
> 的历史 evidence baseline；后续维护按带日期的小节追加，不自动继承该 artifact identity，
> 也不把 ignored 动态 receipt 回填到历史 Phase matrix。旧版处置见
> [`0.1.0 release notes`](release-notes/0.1.0.md)。当前公开版本为 `v0.1.1`，采用 USER
> 发布特例且技术 readiness 仍为 `NOT_READY`，身份和缺口见
> [`0.1.1 release notes`](release-notes/0.1.1.md)；这不把主表的旧证据升级为新版验收。

| Plan | Feature（投影） | Acceptance | Code Area | Current Evidence |
| --- | --- | --- | --- | --- |
| `02_positioning_and_scope.md` | 产品定位、便签模型 | AC-001、AC-026、AC-027 | `stickymd-win/{startup,platform/windows/program_dir.rs,platform/windows/single_instance.rs}` | v0.1.0 copied Release portable bootstrap、same-directory wake 与 different-directory multi-instance exact automation PASS |
| `04_runtime_state_model.md` | 内部 authority、全局内容缩放与 Split 同步配置权威 | AC-009、AC-013、AC-032、AC-037 | `stickymd-app/src/{config/runtime.rs,config/coordinator.rs,flow/preferences.rs}`; `stickymd-desktop/src/shell/{input,preview_runtime,presentation,render,window_runtime}.rs`；`stickymd-render/{scroll.rs,source/projection.rs,preview/pipeline.rs}` | constrained Config authority、source/preview relayout、no-generation/no-reparse、Split sync default/persistence 与 50/100/300% toolbar paint/hit alignment PASS；候选窗主观视觉仍属人工 |
| `05_document_persistence.md` | 自动保存、外部修改冲突、崩溃恢复 | AC-001、AC-005..008、AC-026、AC-027、AC-030 | `stickymd-core/src/persistence.rs`; `stickymd-app/src/{ports/,flow/{note_guard,note_io/,persistence,reconciliation,recovery,save},session/}`; `stickymd-desktop/src/shell/{persistence_runtime,shell_effects,storage_conformance}.rs`; `stickymd-win/{startup,config,persistence,platform/windows/{atomic_file,file_identity,file_watch,program_dir,single_instance}.rs}`；`crates/stickymd-posix/src/{file,atomic_file,metadata,instance}.rs`；`stickymd-mac/src/persistence/{storage,temporary}.rs`（macOS 原生层，验收见 [`phase-16.md`](acceptance-cases/phase-16.md)） | automated invariants + Release stage benchmark + occupied recovery/config evidence no-replace、Keep Local chosen-version guard/receipt/resubmit、missing-canonical recovery receipt/note ack barrier/fixed-temp hard-link regressions PASS；残留 `note.md.tmp` 见 [`phase-04.md`](acceptance-cases/phase-04.md) 2026-12-28 一节（Windows `NOT TESTED`）；AC-030 deterministic kill-during-publish remains conditional in Phase 4 report |
| `06_markdown_math_rendering.md` | 预览、数学、raw HTML、remote 图片、Split 语义同步、精确 Preview selection | AC-013..017、AC-037、P14-A28、P06-A21（段落中的显示公式）、P06-A22（含公式或图片的行内折行）| `stickymd-render/src/{scroll.rs,preview,math,image}/*`; `stickymd-render/tests/{rendering_stress.rs,fixtures/rendering-stress.md}`; `stickymd-app/src/{flow/{preview,preview_io},ports/preview.rs,execution/preview_worker.rs}`; `stickymd-desktop/src/shell/{input,pointer,preview_runtime,preview_input}.rs`; `stickymd-win/{preview,platform/windows/shell.rs}` | Phase 5 owned AST/native Preview + Phase 6 RaTeX + Phase 7 bounded local-image projection PASS；viewport cluster map、visual-row locator 与 frame semantic API 已实现，Times/CJK/Emoji/combining/BiDi/多行/atomic tests、5,000-row Release baseline 与 v0.1.0 guided selection observation PASS |
| `07_editor_and_ime.md` | 源码输入、中文输入法、Undo/Redo、剪贴板、内容缩放、数学分隔符转换、纯文本查找替换 | AC-002、AC-003、AC-004、AC-009、AC-022、AC-031、AC-032、AC-038、P11B-A01..A05、P14-A29/A30 | `stickymd-render/src/{source,preview/semantic_conversion.rs}`; `stickymd-app/src/{source_search.rs,instruction/intent.rs,flow/editor.rs,flow/preferences.rs,interaction/search.rs}`; `stickymd-desktop/src/shell/{search_controller,input,preview_input,presentation,window_interaction,opacity_field}.rs`; `stickymd-win/src/search_label_fonts.rs`；`stickymd-smoke/{window_control/ime_profile.rs,qualification/g4/cases/ime.rs}` | literal search algorithm/transaction、单 session Ctrl+F/Ctrl+H reducer、Find-only guard、字段 paint/hit/caret/IME 共用 layout 与源码 caret 隔离 PASS；Microsoft Pinyin/WeType 客观功能由 G4-06 exact automation PASS，候选窗纯视觉由人工持有 |
| `08_assets_and_export.md` | 图片粘贴、managed GC、导出 | AC-010、AC-011、AC-012、AC-017、AC-018 | `stickymd-core/src/assets.rs`; `stickymd-render/src/{image,preview/export}.rs`; `stickymd-desktop/src/shell/export_runtime.rs`; `stickymd-win/{assets,export,platform/windows/{clipboard,export_dialog,managed_file}.rs}` | handle-bound ownership/scanner/bounded paste OCC/reversed Undo effects/durable safe-boundary GC/live-raster cache/source-preserving export、standard clipboard/native dialog/process-kill recovery/user-asset safety exact automation PASS；主观图片观感由 guided manual PASS |
| `09_windows_shell.md` | dock、托盘、置顶/auto-hide 正交性、透明度、主题、多显示器、紧凑窗口、Tool Window | AC-019..029、AC-033..036、P11B-A06 | `stickymd-app/src/{flow/window,config}`; `stickymd-desktop/src/{controls/,shell/{handler,lifecycle,window_runtime,window_interaction,window_geometry_runtime}.rs}`; `stickymd-win/{config,host.rs,platform/windows/{tool_window,tray,monitor,native_message,session_end,system_theme,window_opacity,window_topmost}.rs}`；`apps/stickymd-mac/`（macOS 宿主，验收见 [`phase-16.md`](acceptance-cases/phase-16.md)） | Pin/auto-hide、三边 Dock/timing、tray lifecycle、220×120 geometry、24-DIP nearest/tie、40% alpha、Tool Window 与 guided visual PASS；Clean VM、真实双屏/mixed DPI/拔屏采用 v0.1.0 USER waiver，RDP/物理负坐标为 Tier C NOT TESTED |
| `10_performance_reliability.md` | 质量属性 | AC-022、AC-032、空闲/内存观察、P14-A03/A08/A15/A23/A40 | core/source/preview/math/image/export/window/zoom Release baselines；`stickymd-smoke` copied-runtime metrics/attribution；`docs/report/{phase-14-memory-attribution,phase-14-global-module-review,phase-14-global-module-rereview}.md` | v0.1.0 采用 180 preferred / 400 engineering diagnostic / 550 hard 三层 startup policy；正式 warm-cache 间隔 1000 ms，250 ms rapid-restart 仅诊断；五个独立 Release 进程的 Source/Preview/Split median PWS 为 12.98/15.50/20.89 MiB，idle CPU p95 0–0.0027% PASS；关闭 search 后释放约 2 MiB 上限匹配投影并停止 O(n) 隐式扫描；窗口压力测试须先恢复固定文档再做隐藏采样 |
| `11_testing_and_release.md` | 逐阶段验证、结果驱动等待、可证明并发、GUI child 进程隔离、Source Freeze、remote artifact promotion、module input fingerprint、last-success ledger、exact-artifact JSON evidence、发布形态 | `phase-00.md`..`phase-17.md`、P12-A09/A11/A13/A14/A18、P14-A31..A36、P14-A67..A79、人工观察记录验证（`#manual-observation-log`；记录器与被测实例为 P14-A76，观察任务、独立记录器与整包导入为 P14-A78，人工义务映射为 P14-A79）、release 验收清单 | `tools/stickymd-smoke`; `tools/smoke/*.ps1`; `.github/workflows/{ci,release,promote-release}.yml`; `dist/evidence/*`; `dist/exact-candidate/*` | Rust task/gate/evidence authority、headless isolated shards 与 targeted module 已落地；Promoted Candidate 继续持有 exact bytes，Runtime/Performance/Resources/G3/G4/G5 按相关输入指纹从克隆级共享存储 `<git common dir>/stickymd/qualification-ledger/` 复用成功记录（发布版本号与发布文档不使其失效）；成功 evidence 与 G5 截图先归档再原子发布记录，失败/中止保留本轮诊断 JSON 但不覆盖成功账本；tag/draft/publish 必须复用已验收 artifact 且不得重建 |

---

## 未覆盖声明

- `00_engineering_constitution.md` 与 `01_terminology.md` 是治理基座，
  不直接映射验收案例；其约束通过上述所有章节间接验证。
- `03_system_architecture.md` 的层间规则通过 code review、`plan_ref` 审查
  与各案例的实现结构间接验证。其共享实现节（`#shared-crates`，USER 批准 2026-10-31）是 Phase 15 的目标结构：
  `stickymd-app` 已建立（A），`stickymd-desktop` 已建立并持有视图几何、标题投影与软件帧路径（C2），控件、滚动条、Search 布局绘制、Esc 判定、按键表与窗格命中（C3）；`stickymd-app` 的 `interaction/rules.rs` 持有交互纯规则，`session/` 的 `AppSession` 持有共享应用状态与业务裁决（C4）；壳经 `stickymd-app` 的 `ports/` 与 `stickymd-desktop` 的 `host.rs` 使用原生能力，壳对宿主泛型，`apps/stickymd-win/src/host.rs` 的 `WinHost` 实现它们，`FakeHost` 取代原生测试替身（C5）；壳是 `stickymd-desktop` 的 `shell/` 里的 `DesktopShell<H>`，测试在 Linux 也运行，读写真实文件的回执行是存储一致性行，桌面与 Windows 各用自己的存储运行一次（C6）。仅为迁移保留的转发已删除，剩余裁决在 `AppSession`，产品构建中壳只能经只读视图与会话方法使用会话状态（D）。依赖方向、`unsafe` 与平台类型禁令由治理检查覆盖并随每批迁移
  同步更新（`11` Phase 15 节），验收见 [`phase-15.md`](acceptance-cases/phase-15.md)。

## 2026-09-30 Preview 现状说明与覆盖边界

plan 06 `markdown-semantics` / `native-preview-layout` / `preview-scheduling`、plan 08
`local-image-read-boundary` → 既有 AC-013..017 与 Phase 05/06/07 →
[Preview 规则详解](report/2026-09-30-preview-rendering-rules.md)。该报告将 parser、RenderTree、
文字/表格/数学/图片布局、worker 与平台 adapter 的现状集中说明，补充导航，不新增产品合同。

在 source `be1322e43624908b7ad04c7c7942d2c3ecb9ed09` 上执行 `phase5_semantics`、
`table_math_pipes`、`phase6_math`、`rendering_stress`，共 21 passed。现有“native layout”
自动化覆盖不能解读为所有视觉条款均符合：报告列出 code 长行换行、表格横向滚动/交替底色、
monospace 字体绑定、复杂列表投影、zoom 布局范围、图片读取边界等差异或风险。
其中 UNC 的实际网络访问未测试；本次不修改 runtime，不提升人工或候选验收状态。

## 2026-10-01 文档复审与诊断边界

沿用上节 plan / AC 映射，详见 [Preview 勘误](report/2026-09-30-preview-rendering-rules.md#review-2026-10-01)。
source `ae2e0aa26cec6265bb2d1e594c5c21b75d97f46f` 的 runtime 与上述 `be1322e` 相同。
本次纠正全局绘制顺序、Source 返回 Preview 的 Build 路由与 file URI 分支范围；五组
headless 合成输入诊断确认了列表内首个表格只剩 marker 的投影/复制结果，并记录本机
generic monospace 的实际字体回退。它们是诊断观察，不是新增五项通过测试或完整符合性证明。
阶段矩阵同步明确 tracked source baseline、ignored 动态收据和各版本发布结论的区别；
原状态列与历史数值不变，人工项未升级。

## 2026-10-01 Preview 实现修复

- plan 08 `local-image-read-boundary` → AC-012/017、Phase 07 A09/A11/A13/A15 →
  `assets/path.rs`、`platform/windows/local_image_file{,/path,/tests}.rs`、Preview worker 与 Export：
  同一个只读 opener 拒绝 UNC/device/远程或未知 drive/reparse；真实本地句柄、junction、
  中文/空格、文件替换及失败保留测试补足仅检查“无网络 client”的覆盖缺口。
- plan 06 `owned-ast-projection` / `native-preview-layout` / `preview-scheduling` →
  AC-013/014、Phase 05 → `preview/render_tree/list.rs`、`layout/list.rs`、`fonts.rs`：
  列表首块保留原语义，表格 cells 与复制内容不丢失；标记与内容命中独立；Consolas 显式
  绑定且缺失时保留本地 fallback。测试包括实际 glyph face 和 headless frame。

本地图片定向 20 passed / 2 ignored；渲染、开发检查和 raster 的本批结果详见
[修复记录](report/2026-09-30-preview-rendering-rules.md#fixes-2026-10-01)。局部自动化与生成
图像检查不升级历史矩阵或人工验收；本地重定向/云占位的兼容性限制、真实网络与桌面矩阵
缺口均保留，未宣称性能提升或完整符合性。

## 维护规则

1. 新增 plan 章节 → 必须补充对应 Feature 段落与 Acceptance 案例（或写明不适用理由）。
2. Acceptance 案例失效 → 标记 Deprecated，编号不复用。
3. Code Area 或验证状态变化 → 同步更新本表；部分实现不得标记完整 AC PASS。
4. 每个 Phase 新建时同步创建 `tools/smoke/phase-XX.ps1` 与
   `docs/acceptance-cases/phase-XX.md`；CI 只自动执行其中可无界面运行的部分。

## 2026-09-29 headless 并行维护投影

plan 11 `phase-verification-harness` / `modular-headless-ci` → P00-A09/A10 与 REL-CLI-05：
两版 PowerShell wrapper 用隔离目录、子进程和只读 Git 查询并发；Linux smoke 从 planner 拆到
独立 job，选择与完整结果聚合继续由 Rust 持有。本地测试、耗时对照及远程未验证边界见
[并行维护报告](report/2026-09-29-headless-test-parallelism.md)。GUI、startup 和资源测量继续独占，
这些工具测试不产生产品或候选资格化证据。

同日后续维护：plan 11 `phase-verification-harness` → P00-A07/A10 →
`tools/stickymd-smoke/tests/headless.rs`。CLI、包路径和发布 wrapper 合并为一个 Cargo
集成测试 target，保持原有用例并集并允许默认 test harness 并发；完整清单对照、子进程隔离、
本机小幅收益以及已撤回的收据并行试验见
[集成测试合并报告](report/2026-09-29-headless-integration-consolidation.md)。

发布声明输出维护：plan 11 `phase-verification-harness` → REL-CLI-05 →
`tools/stickymd-package/src/notices/`。无效目标在读取依赖前拒绝，最终原子
no-replace 发布仍持有防覆盖责任；无 manifest 的失败路径回归、两版 PowerShell 兼容性与
分项耗时见[输出预检报告](report/2026-09-29-notices-preflight-optimization.md)。

## 2026-09-25 clipboard feedback maintenance coverage

2026-09-25 剪贴板反馈修复：`07_editor_and_ime.md#source-editor` → 输入 Markdown 行为投影 →
[Phase 03 clipboard feedback regression](acceptance-cases/phase-03.md#2026-09-25-clipboard-feedback-regression)
→ `stickymd-win/src/app.rs::apply_effect`。成功复制不再遮挡源码或覆盖既有错误；
剪贴板内容与失败原子性由现有 Windows 模块测试覆盖，真实桌面观察仍按 Phase 03 单列。

## 2026-09-07 maintenance coverage

本次在既有合同下补充回归，不增加产品能力或更新已发布 artifact 的资格化状态。

| Plan / feature mapping | Acceptance projection | Code / evidence |
| --- | --- | --- |
| 07 Undo / AC-009 | Phase 02 maintenance coverage | `stickymd-core/src/undo.rs`: 750 ms and newline deletion boundaries |
| 06 native preview / Markdown rendering | Phase 05 maintenance coverage | semantic image detection, immutable text row locator, visible-row glyph paint; serial Phase 05 Release scroll benchmarks |
| 06 bounded math raster / math error source preservation | Phase 06 maintenance coverage | lease-aware cache admission, allocation preflight and pressure/release tests |
| 06/10 cache lifecycle / Content Zoom | Phase 10 maintenance coverage | Source/Preview discard obsolete glyph scales; Preview purge releases text rasters |

当前维护结果与未验证项见 [2026-09-07 audit](report/2026-09-07-runtime-audit.md)。

2026-09-25 复审补充：Phase 05 覆盖多行组合符号墨迹的可见绘制，Phase 06 覆盖 LRU
计数器溢出时的位图租用与计账。当前验证见同一报告追加的 Resolution；历史发布资格不变。

## 2026-09-30 本地开发检查与耗时观察

| Contract / projection | Implementation and verification |
| --- | --- |
| plan 11 phase-verification-harness / modular-headless-ci → P00-A12 | `development/` 采集工作树输入，复用 `ci/selection` 分类、反向依赖与逐任务原因；`runner/headless/local` 复用原任务图。真实 Git 暂存/未暂存/新增/删除/移动、冲突、未知输入与 registry drift 回归；compiled `dev-check --plan` 只读拒绝路径 |
| plan 11 shared-headless-prerequisite / resource-module-qualification → P00-A13 | `timing_summary/` 复用 JSON parser，读取原 receipts/Cargo/任务/资源日志；本轮、嵌套、历史和预算分开。真实格式、CI ANSI 颜色、LF/CRLF/无末尾换行、缺失/重复/错误数值、Unicode 路径、任意 CWD 与多输入失败不输出部分摘要 |
| P00-A07/A10/A11、REL-CLI-10/16/17 | `tests/support` 统一独占临时目录、失败清理和 PowerShell 5.1/7 调用；原测试保留真实断言，包路径新增 PS7 覆盖。共享预构建 CLI，独立进程/输出目录可并发 |

这些入口属于本地工具诊断；部分检查不生成候选或人工成功收据。耗时汇总不证明历史来源有效，
不合计重叠作用域，也不估算 agent 工时。资源选测/失败优先/续跑继续使用既有入口和身份契约，
完整桌面矩阵仍由 P14-A46 持有。实际检查、数据和未验证项见
[本地开发验证报告](report/2026-09-30-local-development-verification.md)；没有推算整体工时收益。

## 2026-09-08 table formula maintenance coverage

| Plan / feature mapping | Acceptance projection | Code / evidence |
| --- | --- | --- |
| 06 GFM / canonical source ranges / formula copy; 07 math delimiter conversion; 08 source-preserving image export | Phase 05 table formula regression coverage, AC-013/014 | `preview/{parser,source_map}.rs`; `tests/table_math_pipes.rs`: escaped-pipe coordinate restoration, four delimiters, UTF-8, containers, copy, conversion and image rewrite |

本次只修复既有投影合同下的源码坐标；未转义 `|` 的 GFM 分列规则保持不变。自动化结果与未验证项见 [表格公式报告](report/2026-09-08-table-math-source-ranges.md)，不归属于已发布的 `v0.1.0` artifact。

## 2026-09-08 开发工具维护投影

| Plan | Feature（投影） | Acceptance | Code Area | Current Evidence |
| --- | --- | --- | --- | --- |
| `11_testing_and_release.md#phase-verification-harness` | 开发工具；不增加产品功能 | P00-A06 | `stickymd-smoke/src/{headless.rs,runner/headless.rs}` | 显式单/多模块入口、完整并集、共享命令去重、既有 Release 参数保留与未知目标拒绝 |
| `11_testing_and_release.md#modular-headless-ci` | 开发工具；普通 CI 与候选资格化分离 | P00-A08/A09 | `stickymd-smoke/src/ci/*`; `.github/workflows/{ci,scheduled}.yml`; `.github/actions/rust-cache/action.yml` | 已批准日常选测、反向依赖及全量回退；Git/分类/聚合/工作流本地回归；远程执行及耗时尚未验证 |
| `11_testing_and_release.md#release-artifact-authority` | 开发工具；不改变发布资产身份 | P00-A07 | `stickymd-package/src/{package_path.rs,repository.rs}`（2026-11-21 前在 `stickymd-smoke`）; `tools/release/package-path.ps1` | 包路径判断迁入 Rust；单包、多包、clean/dirty、错误路径和 Windows PowerShell 5.1 中文路径兼容回归 |

这些维护验证不继承 `v0.1.0` exact artifact 身份；新 CI 选测规则的批准记录见
[模块化 CI 影响分析](report/RISK-2026-09-08-modular-ci.md)。

## 2026-09-22 release CLI maintenance coverage

| Plan / existing acceptance mapping | Maintenance projection | Authoritative implementation / verification |
| --- | --- | --- |
| 11 release-artifact-authority / P14-A32/A34 | Phase 14 REL-CLI-01/02 | `stickymd-package/src/{integrity.rs,identity.rs}`、`stickymd-smoke/src/release/promoted.rs`；candidate receipts 共用 checksum 实现 |
| 10 ZIP hard gate + 11 portable-windows-runtime / P09-D066..D082、P14-A19 | Phase 14 REL-CLI-03/06 | `release/package*.rs`、现有 PE parser/ChildGuard；ZIP/资源事实仍由 PowerShell 采集 |
| 11 dependency/release contract / P09-D061 | Phase 14 REL-CLI-04/05 | `stickymd-package/src/notices/`；锁定 metadata、许可证失败路径、同输入字节比较、PowerShell 双版本测试 |
| 11 phase-verification-harness / package selection and staging | Phase 14 REL-CLI-07 | `release/package_inputs.rs`、`package_path.rs`、`repository.rs`；现有阶段入口和选测继续复用 |

工具修改与验证细节见 [2026-09-22 migration](report/2026-09-22-release-cli-migration.md)。
本次维护不产生 Source Freeze、Promoted Candidate、人工或远端发布证据。

同日 review 补充覆盖：`integrity` 的 ZIP/SBOM 角色重名、空文件、64 位十六进制路径词与 GNU escaped filename；
`repository` 的 workspace 版本作用域/赋值空白/歧义拒绝；`managed_process` 对
`stickymd-verify-*` 遗留测试进程的只读阻断。分别映射 REL-CLI-02/07/06，
Windows 双宿主 wrapper 使用含十六进制词、中文与空格的真实路径。

2026-09-25 复核补充 REL-CLI-05：`release/windows.rs` 为 Windows PowerShell 子进程恢复自身模块搜索环境；
双宿主 wrapper 注入冲突模块，验证 ZIP adapter 可用且父进程 `PSModulePath`、CWD、编码保持不变。
当日重新执行的工具测试和本地包检查见上述维护报告的追加 Resolution；不继承历史验收结论。

2026-09-25 输出收尾继续映射 plan 11 的 release-artifact-authority 与 phase-verification-harness：

| Maintenance projection | Authoritative implementation / verification |
| --- | --- |
| Phase 14 REL-CLI-08 | `release/sbom.rs`：生成与验包复用 SPDX 结构/必需文件覆盖 gate；Rust unit、compiled CLI 与双 PowerShell 宿主失败输出回归 |
| Phase 14 REL-CLI-09 | `release/checksums.rs`、`integrity.rs`、`atomic_evidence.rs`：同一 manifest 规则、路径别名拒绝、单文件原子替换、manifest 最后写入与失败拒绝验证 |
| Phase 14 REL-CLI-10 | `tests/release_outputs.ps1`：实际 ZIP 许可证 bytes、失败 Syft、checksum 格式、输出接口和环境恢复；替代治理中的脚本函数名/次数断言 |

实际验证与多文件非事务边界见 [输出收尾报告](report/2026-09-25-release-output-finalization.md)。

2026-09-30 内部调用与 CI 规则复用继续投影上述 plan 11 契约：

| Maintenance projection | Authoritative implementation / verification |
| --- | --- |
| Phase 14 REL-CLI-11 / REL-CLI-06 | `release/package.rs` 的同一 typed verifier；`runner/package.rs` 管理输出流，`qualification/remote.rs` 保留原收据边界；同包 direct/wrapper 比较、任务计划回归和隔离 runtime 检查 |
| Phase 14 REL-CLI-12 / REL-CLI-07 | `repository::workspace_version` 与 `release/workflow.rs`；工作流读取既有 Rust 版本规则，qualification 共用 run identity 谓词；compiled CLI 和双 PowerShell 实际 step 的离线行为测试 |
| Phase 14 REL-CLI-13 / REL-CLI-03/08/10 | `release/package_content.rs`、README template、`package_staging.rs`；生成、ZIP allowlist 与 SBOM 覆盖共用清单；同输入 ZIP bytes、许可证/身份/占用路径失败和双宿主实际打包 |
| Phase 14 REL-CLI-14 / REL-CLI-05/08 | `release/syft/` 复用 `integrity` 与 `atomic_evidence`；pins/cache/manifest/私有快照测试；`release_syft.ps1` 双宿主离线传输与失败保留；实际缓存 Syft 输出比较 |

维护不改变阶段脚本参数、产品行为、依赖政策、候选身份或发布权限。性能数字仅覆盖本地静态验包
调用路径，远程执行仍未验证；详见 [复用维护报告](report/2026-09-30-release-cli-reuse.md)。
随后完成的包清单/README 与 Syft 缓存迁移见 [后续报告](report/2026-09-30-package-staging-syft-cli.md)，
该部分只主张一致性与可测试性收益，未测量性能。

2026-09-30 后续收尾继续映射 plan 11 release-artifact-authority / phase-verification-harness：

| Maintenance projection | Authoritative implementation / verification |
| --- | --- |
| Phase 14 REL-CLI-15 / REL-CLI-09 | `release/package_publish.rs` 复用 `integrity`、`checksums` 和 `atomic_evidence`；并发赢家、冲突保留、manifest 文件锁、同输入真实 ZIP bytes |
| Phase 00 P00-A11、Phase 12/13 入口维护、Phase 14 REL-CLI-16 | `phase_entry/` 复用 canonical CLI parsers；00–14、11-b 与 all 共用 `invoke-phase.ps1`，保留各入口参数范围；旧入口同输入比较、双宿主实际 Rust 路由、拒绝与 CWD/编码恢复 |
| Phase 14 REL-CLI-19 | `release/package_workflow`、`sbom_workflow` 直接组合 staging/publish/Syft，runner 保留 task identity；ZIP、网络与外部 Syft 由窄 PowerShell adapter 执行；双宿主与失败保留行为测试 |
| Phase 14 REL-CLI-20 | `integrity/windows` 为 CNG 平台适配，`integrity/portable` 保留 sha256sum；同一 hash authority 用于包、缓存和证据；已知向量、分块/失败/锁定/变更与同输入基线 |
| Phase 14 REL-CLI-17 / REL-CLI-12 | `release/remote_state.rs` 验证 HTTP/GraphQL 观察；`release_remote` 执行实际 workflow step + compiled CLI，离线验证拒绝发生在远程写操作之前，双宿主覆盖中文空格路径别名与实际 CWD/编码恢复；工作流保留查询/写操作及授权边界 |
| Phase 14 REL-CLI-18 / REL-CLI-14 | `release/sbom_preparation.rs` 组合已有版本/包选择/Syft 快照能力；每次仍 `cargo run --locked`；实际缓存命中调用计数和新旧入口交替计时、SPDX 语义比较 |

工具验证不写候选或人工收据。ZIP/manifest 不承诺多文件事务，remote state 观察不构成发布授权。
本次本地 SBOM 入口计时单独记录，不能套用到 ZIP、CI 或产品性能；细节见
[收尾报告](report/2026-09-30-release-cli-finalization.md)。

2026-09-25 合并前工具维护映射 plan 11 phase-verification-harness / modular-headless-ci 与
P00-A10：`cli.rs`、`qualification/{mod.rs,repetition.rs}`、`qualification_environment.rs`、
`runner{,/headless}.rs` 按平台编译实际执行路径并保留纯规则测试；Linux 上的 compiled CLI
回归验证 GUI 资格化仍以非零和 `UNSUPPORTED` / `NOT_TESTED` 拒绝。
CI plan job 在 full/smoke 范围运行 Linux 严格 lint 和 smoke tests，避免该维护缺口复发。
实际运行结果见上述报告的合并前 Resolution；人工与发布状态不变。

2026-09-25 垂直滚动条映射 `09_windows_shell.md#vertical-scrollbars`、`07` Source editor 与
`06` Split scroll sync：用户投影见三种视图中的长文滚动，验收见 Phase 03/05 当日维护案例。
实现为 `stickymd-render/src/source/scrollbar.rs` 的惰性首尾定位与
`stickymd-win/src/app/{scrollbar,scroll_runtime}.rs` 的窄槽绘制、手势和既有语义同步；
Preview worker 回执保留完整视口（尺寸、缩放、主题、滚动位置与选区），过期布局不参与新命中或同步。
Source scrollbar baseline 接入 Phase 03、render 模块和完整 CI 性能分片；P00-A06/A09 约束覆盖并集、
任务去重、runner 内串行测量及 CI 日志/计划归档。定向 Rust tests、Release baseline 与 native message probe
的范围及人工缺口见 [维护报告](report/2026-09-25-vertical-scrollbars.md)。
后续审查、修复和复核见 [滚动条与 CI review](report/2026-09-25-scrollbar-ci-review.md)。

2026-09-28 桌面验收工具修复映射 plan 10 的固定测量 fixture、plan 11 的 partial evidence、
失败留证与 module-success-ledger：P14-A37..A39 由 `runner/resource_progress.rs`、
`runtime.rs`、`qualification/exact_desktop/evidence.rs` 和 module fingerprint 回归持有。
资源 padding 与 startup padding 分离；startup fixture SHA-256 保持不变，资源样本变化会使
Resources 成功记录失效。实际桌面失败与诊断范围见
[本轮报告](report/2026-09-28-v0.1.1-desktop-qualification.md)。

2026-09-29 的 P14-A40/A41 继续投影 plan 10 固定测量样本、plan 08 图片解码与 plan 11
验证合同：窗口压力循环后恢复固定文档并校验每轮 bytes；G5 与 render 集成测试共享图片，
使用实际解码器验证彩色像素，样本变化只命中 G5 指纹。诊断与正式资格化的边界见
[独占桌面验收报告](report/2026-09-29-v0.1.1-exclusive-desktop-qualification.md)。

P14-A33 的并发隔离回归以固定时间戳验证临时路径唯一性；指纹流与测试目录共用
进程内序号，流文件 exclusive create 后才取得清理所有权。输入字节序列与指纹算法不变。

P14-A42..A46 投影 plan 11 的资源子模块资格化：`resource_plan` 统一场景身份与完整覆盖，
`runtime/resources` 保留原生测量协议，`runner/resource_session` 负责同命令去重与计时，
`qualification/resource_modules` 和 module ledger 持有五组 last-success。完整入口完成一组
就登记，后续失败保留已完成组；readiness 要求五组兼容成功。旧 aggregate 不迁移，定向
诊断不能写正式收据。共享窗口/进程输入使所有消费者失效，window/zoom 专属 harness
按组失效。19 名称/15 测量和固定等待差（最多 23 分 30 秒）是静态与无界面回归结论；
真实桌面资源与提速仍为 P14-A46 NOT TESTED，见
[优化报告](report/2026-09-29-resource-verification-optimization.md)。

P14-A47/A48 继续投影 plan 11 的候选测量与失败证据规则：`runner/candidate_input`
用完整候选校验替代未使用的本地 EXE 构建；`runtime/resources/cohort` 保留完整单次样本，
在既有 any/max 硬门确定失败时终止后续轮次；`runner/resource_session` 把失败观测送入
统一 JSON 收尾路径，五类 last-success 不受影响。成功次数、预热/CPU 窗口和 startup
p95 算法不变；首轮 CPU 失败减少 360 秒固定等待是静态预算，桌面实测仍为 P14-A46。

P14-A49..A51 投影 plan 11 的 `shared-headless-prerequisite`：
`qualification/workspace_prerequisite` 持有完整 Runtime/Performance workspace tests 的 source-bound
成功与执行身份，`module_ledger/fingerprint` 和 `resource_modules` 共享单轮规划结果，
`runner/timing` 保留任务失败用时。执行与复用前后重新核对输入；未知设置绕过共享，
失败/partial/CI 不登记；历史运行时间明确标为 origin。真实 Git/freeze fixture、受控执行器、
指纹与失败观测回归验证工具规则；资源产品依赖仍覆盖 ALL_PRODUCT，原生验收保持 P14-A46。

上述优化的独立 review 修复继续映射 P14-A42/A43/A49：`resource_plan/observations`
核对实际样本、统计、来源和既有硬门；共享 cohort 缓存保留完整观测。`module_ledger`
按文件系统身份统一输出别名，`smoke_scope` 在任务前保护内部路径；`workspace_prerequisite/identity`
按 Cargo 子进程工作目录解析相对配置。隔离旧行为复现与修复回归见优化报告追加 Resolution。

P14-A50/A51 的批量规划回归由 `module_ledger/fingerprint/stream` 持有：共享输入单次流式
读取，逐组保持旧摘要协议；有界缓冲、真实读取/flush 失败、临时文件冲突及 unwind 清理
验证本次临时文件所有权。显式 `resource_planning_profile` 比较旧实现与批量实现的指纹、
源码读取量和规划用时，默认测试跳过该本机计时；其结果不等于 P14-A46 的原生测量。

本轮独立 review 补漏仍映射 P14-A42/A43/A50：`resource_modules/tests` 用真实 Git/freeze、
合成且不执行的 PE 和完整资源收据，验证规划后 ignored 账本/归档删除、损坏及来源更新；
`module_ledger`、`exact_desktop/evidence` 与 CLI 回归验证整个成功存储目录、目录别名和
Windows 未创建目标的尾随点/空格保护。验证结果见
[`2026-09-29-optimization-independent-review.md`](report/2026-09-29-optimization-independent-review.md)。

P14-A52 映射 plan 11 的资源交互预检：`runtime/resources/probe` 使用独立 fixture，先验证
真实 Source/Preview/Split 切换再开始资源等待；`window_control/routing` 在路由错误发生时
查询 HWND/PID、可执行文件名和窗口类，不记录窗口标题或完整路径。设计与验证记录见
[资源诊断设计](report/2026-09-30-resource-diagnostics-design.md)。

P14-A53 的场景完成回调由 `resource_plan/progress` 定义，执行层只上报阶段和观测；
`runner/resource_observer` 持有进度 sidecar 与 INCOMPLETE 检查点的原子写入。
`runner/resource_progress` 继续持有组间检查点，正式子组成功仍只由既有 Campaign 登记。

P14-A60 映射 plan 11 的诊断失败优先：`resource_diagnostics/priority` 持有有界、校验和与
有效期约束的提示；`runner/resource_priority` 保持前置任务原位，`resource_resume` 强制
选中单元新测量、记录实际失败并在完整新成功后清除仍匹配的旧提示。只读计划和正式拒绝
由 CLI/PowerShell 集成回归覆盖，提示始终不持有任何成功证据权威。

P14-A59 映射 plan 11 的缓存批次：`resource_diagnostics/batch` 保留前后鲜活检查、只返回
完整批次；`runtime/resources/batch` 限定单组尚未共享的单元，不跨新测量保留批次。

P14-A58 映射 plan 11 的跨命令等价场景复用：`resource_plan/diagnostic` 定义注册等价和标签
投影，`resource_diagnostics/lookup` 独立验证原记录，`record` 保留原场景/身份/创建时间。

P14-A57 映射 plan 11 的身份开销与鲜活性边界：`resource_diagnostics/identity` 分项计时，
Store 保留读取前后/保存前后的鲜活检查；同命令共享经 observer 单独检查身份。

P14-A56 映射 plan 11 的诊断计划：`resource_diagnostics/plan` 计算逐单元预算与同命令共享，
`lookup` 解释记录/身份失效，最新指针无复用权威；CLI 只看计划输出 NOT_RUN，保留证据。

P14-A55 映射 plan 11 的完整 Window/Zoom 诊断复用：`resource_plan/diagnostic` 共享
正式组结构校验，`runtime/resources/whole_group` 在完整测量及清理后保存；历史原始观测
仍拒绝正式登记。完整五组现场资格化继续由 P14-A46 持有。

P14-A54 映射 plan 11 的显式诊断续跑：`runner/resource_resume` 在单次命令内持有
`qualification/resource_diagnostics`，严格核对完整场景和前后身份；公共路径保护隔离
ignored 缓存与 canonical 账本。原始观测校验复用 `resource_plan/observations`，历史
`shared_from` 标记在同命令别名共享时保留，不得投射成正式资格。

## 2026-10-01 Headless Release 命令维护

Headless Release 命令的范围与串行规则映射到 `runner/performance.rs` 和
`runner/headless/tests`：Phase 6/7 保留三个产品 crate 的全部测试目标，省去无匹配
用例的 smoke Release 目标；单独 render 的 feature 上下文保持不变。
自 2026-12-21 起（USER 批准），同一次运行的全部 Release 测试命令改用同一组包，只编译单元测试目标；
`runner/test_filters` 在集成测试目标出现匹配的性能测试时失败。全量 CI 或选中 smoke 的定向 CI 会运行该检查，
普通产品源码变更通常不选中 smoke。两个平台的发布自检也会在构建来源上运行该检查。
验收方法见 [Phase 11](acceptance-cases/phase-11.md#headless-release-recipe-compatibility)，
实际 Release 测试清单的等价性与远程 CI 耗时待 PR 的 CI 日志核对。该检查不替代 startup 门。

## 2026-10-01 启动细分诊断

Plan 10 的测量投影见 [Phase 11](acceptance-cases/phase-11.md#optional-startup-detail-compatibility)：
产品 `startup/diagnostics/details` 只采集固定子步骤，`stickymd-smoke/startup_trace`
集中校验 v2，`startup_details` 校验绑定、区间及只读输出。覆盖缺失/重复/错序、越界、
版本不符、混用 trace、占用文件保留、中文空格路径与仓库外调用。
v2、EDITOR_READY 和正式 cohort 保持兼容；细分输出不是 Performance 或人工验收收据。

同日 review 补充 `startup/diagnostics/tests` 的成功/失败退出回归：显式诊断采集失败
仍回收进程并返回非零，常驻模式不因诊断错误被关闭，后续 frame 不清除失败状态；
`startup_details` 的 unit/compiled CLI 覆盖分隔标记缺失换行时的拒绝行为。

## 单次布局内的文字几何共享

Plan 06 `native-preview-layout` 的既有文字缓存映射到 `preview/text_layout` 与
`text_layout/shape`：同 key 命中共享不可变 Buffer、行索引和绘制边距，各 occurrence
独立持有 source、selection、action 和 tooltip。索引仍只存活一次布局，准入和容量不变。
`text_layout/reuse_tests` 覆盖真实命中与独立 shaping 对照、键隔离、字节/条目上限和释放；
`pipeline/text_reuse_tests` 提供固定混合笔记与唯一文本对照的 Release 测量及输出指纹。
验收投影见 [Phase 05](acceptance-cases/phase-05.md#document-scoped-text-geometry-reuse)。
原有 Rust Phase 05 入口自动纳入，无新增 PowerShell 判断或人工验收结论。

## CI 下载与构建缓存分层

Plan 11 `modular-headless-ci` 对应 [P00-A09](acceptance-cases/phase-00.md)：
公共下载缓存跨 lane 共享，构建缓存保留 lane/toolchain 隔离及增量产物；两层仍按 commit
轮换。`ci/workflow_tests` 检查路径集合、共享/隔离键关系和恢复前缀，actionlint 检查 workflow。
缓存命中不跳过验证，也不保存候选证据或用户便签。本地构建对照不代表远程 CI 耗时收益。

## Source 初始化的空整形消除

Plan 07 `source-editor` / `font-runs` 对应
[Phase 03](acceptance-cases/phase-03.md#source-buffer-initialization)：Source 与两个辅助文本
buffer 在写入实际文本前使用 `Buffer::new_empty`，Source 仍在 ready 前整形，字体与窗口时序不变。
`source/projection/initialization_tests` 比较旧初始化方式的像素、caret、命中、诊断和 shell 文本；
既有初始化 milestone 测试继续覆盖顺序。Release A/B 是定向诊断，不升级人工或发布验收状态。
Source 默认属性同时复用已解析的 Latin 字体，避免空白行触发无用的通用 Serif 字体加载；
首选 Latin 不可用时保留通用 fallback。初始化、增量编辑与 resync 共用同一规则；测试覆盖
旧 Serif 默认值的像素/geometry 对照、空白段落、缺失字体与编辑后的属性一致性。

同一 Plan 07 的 `ime-semantics` 由 [preedit 初始化投影](acceptance-cases/phase-03.md#preedit-overlay-initialization)
补充：候选窗定位和绘制共用的临时 buffer 在设置实际 composition 前不做无用空整形。
`source/geometry/preedit_tests` 对照旧构造方式的 glyph pixels、selection spans 与 candidate geometry，
并覆盖非法 replacement 和取消后的状态；性能诊断与真实输入法验收保持分离。
其中[长 preedit 水平显示回归](acceptance-cases/phase-03.md#preedit-horizontal-reveal-regression)
按契约纠正旧实现的越界 caret：候选位置与绘制共用 viewport offset，字形/选区/下划线裁剪到
同一 Source 区域。测试直接核对可见性、caret 合成像素、取消恢复及 canonical/scroll 不变，
不以旧新相等替代正确性断言；真实 IME/DPI 视觉状态不变。
同组回归覆盖软换行省略空格后的 caret reveal 与语义锚点对齐，避免字体放大后找不到
replacement 几何，以及二次对齐时丢掉已滚过的行内距离。

## 2026-10-01 性能入口覆盖审查

Plan 07 `source-find-replace` / Plan 11 `phase-verification-harness` →
[P14-A61](acceptance-cases/phase-14.md)：`runner/performance` 把原来遗漏的 1 MiB Unicode
搜索 Release 基准接入 Phase 14、本地 Windows 模块与 CI performance 分片；实际
Cargo selector 回归同时验证恰好一次、锁定依赖、串行测量与模块隔离。
本地性能测试不代表启动硬门、当前候选或人工验收已通过。

Plan 10 `initial-engineering-targets` / Plan 11 `resource-module-qualification` →
[P14-A62/A63](acceptance-cases/phase-14.md)：基础三视图内存硬门从 `resource_plan` 单向供给
实时采样、别名及缓存/正式组收据校验。Zoom 九种组合共用注册表，预热回到合同的 30 秒；
旧的三种 Split-only/5 秒数据保留为历史观测，不能通过新覆盖检查。错误门槛、缺门、超限、
部分 cohort、预算与真实 fixture 生成有回归；新增桌面采样、Zoom CPU 与最小窗口的资源资格化
仍未完成（ToolWindow 与普通样式的资源差异自 2026-12-21 起不再每版测量），本地工具测试不闭合 P14-A46、G5 或人工矩阵。

P14-A64..A66 继续投影同一 Plan 10/11 合同：`runtime/native_diagnostics` 的显式诊断
复用正式执行器，保留 ready 后累计进程 CPU/查询延迟而不改变 wall gate；`resource_plan/zoom`
补齐九组 60 秒 CPU；`resource_plan/window_comparison`、`runtime/resources/comparison` 与
`window_control/resource_comparison` 共同覆盖三视图最小尺寸的稳态资源（默认尺寸与普通样式的对照自 2026-12-21 起不再每版测量）。
资源场景的次数（两次或五次，plan 11 `resource-early-stop`）由 `resource_plan/early_stop` 单点判定，执行器、收据校验、诊断缓存与 `mac_resources` 共用。
Plan 11 `resource-input-method` → [P14-A86](acceptance-cases/phase-14.md)：输入法的身份、收据形式与已知名称由中立的 `input_method` 单点持有（G4 的原生 profile 也取自它），正式测量的允许名单与拒绝理由在 `resource_plan/input_method`，
模块数由 `resource_plan/loaded_modules` 持有；读取在 `window_control/ime_profile/active`（只读），每份样本的复核在 `runtime/resources/reading`，
正式组的拒绝在 `runner/resource_session`。输入法与“每个应用窗口”设置的读取、测量途中的复核已在 Windows 上确认（2026-12-24）；真实测量中的拒绝并入与正式入口的拒绝仍待确认，步骤见[提案](report/2026-12-24-resource-input-method-proposal.md)的 Resolution，是 P14-A46 的前置条件。
平台层只采集与操作自有测试窗口，Rust 单点校验实际尺寸、DPI、样式和完整观测。专属规则变化仅使
Window 组失效；共享规则保守失效消费者。单元/归档校验和 ignored 原生诊断均不冒充当前
exact-candidate P14-A46 或人工通过；上段未关闭的是原生资格化，不再是工具尚无入口。
P14-A64 同时覆盖 fresh-checkout 的原生输出忽略规则与前后桌面环境拒绝；诊断自身的
trace 不得污染 source 身份，结束时环境失效仍保留数据，但不能形成成功诊断。

P14-A64 的启动焦点补充映射 Plan 09 `tool-window-identity`：
产品首次激活沿用 `app/window_runtime` 中既有的 winit 路径；
`runtime/startup_focus` 在任何输入前读取自有子进程的焦点事实，复用身份、环境与清理边界。
单元测试拒绝缺失的前台/active/focus 和意外 capture，不以 ready 替代焦点。
`source/projection/startup_tests` 另提供显式 ignored 的无窗口 Release 归因测试，保留完整系统字体库；
其进程内计时不构成原生启动收益或候选资格化证据。
该焦点诊断在 Source/Split 中追加无再次聚焦的物理 Enter、原子自动保存和 Undo 恢复检查；
`runtime/native_diagnostics::native_window_interaction_diagnostic` 复用既有 Phase 10 窗口 executor，
检查激活之后的生命周期，没有复制状态机或另设性能门。

2026-10-15 人工覆盖补全第 C1 批映射 plan 11 `被测实例` 与 `人工义务映射`、plan 09 退出取消标题状态：
Phase 8 Manual 行与 plan 09 Esc、手工收起、滚动条、透明度、退出条款逐断言映射到 Phase 12 场景、
G3/G4 exact、USER 退役或具名缺口（现有自动化在 C2 绑定已执行测试的模块收据之前列为缺口），由
`tools/stickymd-smoke/src/qualification/manual_observation/coverage.rs` 的静态表持有，需求与摘要校验只在测试中
编译（[P14-A79](acceptance-cases/phase-14.md)）。注册表 v3 新增 P12-M45（双副本，Tier A）、P12-M46
（Windows 11 外壳，Tier A）、P12-M47（100% DPI，Tier B）；记录器尚未实现的场景与双副本用例在 C3 前拒绝记录，
未观察的 Tier A 项照常阻断。缺口与退役项在 `acceptance manual list` 与 readiness 中列出；本批不改变产品
runtime，人工状态仍为 NOT TESTED。设计与决定见
[3-A 报告](report/2026-10-10-manual-reuse-and-domain-split.md)。

2026-10-16 覆盖补全 C2a-1 映射 plan 09 `dock-auto-hide`（Esc 顺序与修饰键）、`tray-lifecycle`（退出已取消状态与窗口标题）与
plan 05 `external-change-conflict`（载入外部解除重建义务）：`stickymd-win/src/app/{escape,title}.rs` 是 Esc 判定与标题的唯一入口，
`flow/persistence.rs::accept_external` 统一两条载入外部路径；验收见
[phase-08 2026-10-16 维护节](acceptance-cases/phase-08.md)。真实键盘投递与只读 note 的退出失败仍由 G4 exact 层持有，列为缺口。

2026-10-16 覆盖补全 C2a-2 继续映射 plan 09 `vertical-scrollbars`、`dock-auto-hide` 与透明度提交规则：滚动条手势与栏可用性
（`crates/stickymd-desktop/src/scroll/scrollbar.rs`）、Preview 回执路由（`app/preview_runtime.rs::completion_route`）、透明度指针判定（`crates/stickymd-desktop/src/controls/state.rs`）与窗口守卫投影
（`crates/stickymd-app/src/interaction/rules.rs`）成为纯函数并有单元测试，`StickyApp` 只负责接线；验收见 phase-05 与 phase-08 的 2026-10-16 补充。winit 事件接线仍是缺口。

2026-10-16 覆盖补全 C2b-1 映射 plan 11 `release-artifact-authority` 的 exact 收据 schema 2：G3/G4/G5 的 case 与检查标签在
`qualification/exact_checks.rs` 一处声明，runner（`exact_desktop.rs`）、模块证据校验（`module_evidence.rs`）、`--case` 选项与人工义务映射
（`manual_observation/coverage/table.rs` 的 `Target::Exact { case, checks }`）都以它为准；验收见 P14-A80。

2026-10-16 覆盖补全 C2b-2 映射 plan 11 `release-artifact-authority` 的单元测试 owner 核验与 smoke 证据 schema 3：owner 声明在人工义务映射
（`manual_observation/coverage/table.rs` 的 `Target::Test`），核验在 `unit_owners`（解析与 Windows 执行）与 runner 的 `unit-test owner verification`
任务，收据判定在 `qualification/automated_readiness.rs`，源码身份在 `evidence.rs::SourceIdentity`，`harness` 治理在 `governance.rs`；验收见 P14-A81。

2026-10-17 覆盖补全 C2b-3：`Target::Test` 改为 owner 集合（全部核验才算持有）；逐义务审计 42 项 C2a 单元缺口后绑定 plan 09 滚动条与退出取消九项，
其中 gutter 命中抽为纯函数 `crates/stickymd-desktop/src/scroll/scrollbar.rs::gutter_at`，滚动条、标题与载入外部的 owner 测试按审查补强断言；其余 33 项保留缺口，按义务写明已有断言与缺失部分；验收见 P14-A81 与
phase-05 的 2026-10-17 补充。

2026-10-19 覆盖补全 C2c 映射 plan 11 `physical-input-injection`：注入核心在 `tools/stickymd-smoke/src/input_injection.rs`（登记、释放顺序、插入数判定、共享停止）与
`input_injection/win32.rs`（只在可 unwind 的 Windows 构建中编译的 `SendInput` 后端）；鼠标与键盘调用方在 `window_control.rs` 与 `window_control/{physical_input,tray_input}.rs`；
托盘菜单编排在 `qualification/exact_desktop/tray.rs`，helper 只做 UIA；共享停止与清理判定在 `qualification/exact_desktop.rs`；治理扫描在 `governance/input_injection.rs`；验收见 P14-A82（headless）
与 P14-A83（桌面取证，NOT TESTED）。

2026-10-19 覆盖补全 C2b-4：`StickyApp` 的滚动决策抽为纯函数 `crates/stickymd-desktop/src/scroll/scrollbar.rs::{view_bars, preview_offset_at, preview_offset_by}`，退出已取消状态经唯一入口
`app/title.rs::QuitCancelNotice::on_window_effect`；补强 scrollbar、window_interaction、preview_runtime、controls、title、guards 与 render
`source/scrollbar.rs` 的单元测试后绑定 plan 09 滚动条与透明度十一项，其余审计未通过的写明缺失部分保留为 gap；验收见 P14-A81 与 phase-05 的 2026-10-19 补充。

2026-10-20 USER 决定 D5：透明度输入框的编辑与提交在 `crates/stickymd-desktop/src/controls/state.rs::ControlState::{focus_input, type_input, backspace_input, commit_input}`（提交值由
`committed_opacity` 计算，结束编辑在 `finish_input`），聚焦时的键入文本由 `ControlState::focused_field` 投影、`crates/stickymd-desktop/src/controls/toolbar_paint.rs` 绘制；编辑期间按键与 IME 由 `ControlState::takes_keys` 判定：按键由 `app/input.rs::handle_key` 在保存 / 导出之后、Search 之前交给 `app/window_interaction.rs::handle_opacity_key`（取值由 `opacity_key` 判定），IME 由 `handle_ime` 先交给 `handle_opacity_ime`（取舍由 `field_takes_ime` 判定），提交它的 Enter 的长按重复与松开由 `ControlState::takes_commit_key_event` 判定（`handle_key` 最先询问），聚焦在 `focus_opacity_input`，IME 开关由 `ime_allowed` 判定、各处经 `sync_ime_allowed` 应用（`app/lifecycle.rs` 的 `Focused`，`app/window_runtime.rs` 的 `SetImeAllowed` 与 `SetEditorInputEnabled`，`app/input.rs` 的 Preview / 正文按下，`app/search_controller.rs::{open_search, close_search}`（关闭的三个入口都经 `close_search`），`app/preview_runtime.rs` 的视图切换），合成按键在 `app/lifecycle.rs` 的 `KeyboardInput` 处忽略，弹层开关后的光标由 `app/input.rs::refresh_cursor` 在指针位于窗口内时刷新（指针回到窗口时在 `app/lifecycle.rs` 的 `CursorEntered` 再刷新），弹层按下由 `ControlLayout::popup_hit` 判定；失焦提交在 `app/lifecycle.rs` 的 `Focused(false)`，隐藏与退出提交在 `app/window_runtime.rs` 的 `SetEditorInputEnabled(false)`；
绑定 plan 09 透明度 `range-and-input`，验收见 P14-A81。

2026-10-20 透明度按钮缺陷修复：弹层打开时按工具栏透明度按钮，弹层外的按下先关闭弹层（聚焦的输入框先提交），按钮再按本次按下开始时的弹层状态切换，
故只关闭一次（`app/window_interaction.rs::control_press`），resize 边框与其他控件的优先级不变；验收见
[phase-08 2026-10-20 补充](acceptance-cases/phase-08.md)。单元测试只证明该判定；handler 接线由 copied-Release `WindowShell` runtime（P08-A11，`tools/stickymd-smoke/src/runtime/opacity_popup.rs`）
核对：第二次按下后在滑块原位置按下不改变 alpha 与已提交透明度，含输入框已键入数字的情形，且关闭到托盘、正文保存后正文不变；按下为发往真实窗口的合成鼠标消息，
输入框情形中的数字与其后的按钮按下为物理输入。把调用点改回 `activate_control` 时该检查失败。
exact 候选（G4、G5）仍只打开弹层。

2026-10-20 USER 决定（Search 与视图切换）：Plan 07 `source-find-replace` → [phase-03](acceptance-cases/phase-03.md) 的 2026-10-20 补充。视图切换对 Search 的取舍由纯函数
`interaction/rules.rs::search_on_view_change` 判定，`app/preview_runtime.rs::apply_view_mode` 在任何副作用之前拒绝、在新视图提交之后经
`park_search`/`resume_search` 执行；停放值 `interaction/search.rs::ParkedSearch` 由 `SearchSession::{park, resume}` 产生与消费。Preview 中 Ctrl+F/H 的恢复与切换失败
时不打开在 `open_search`；视图与缩放快捷键在 `app/input.rs::handle_key` 中先于 Search 判定（`window_key`，Search 字段 composition 期间不判定），恢复时选区跟随 active match（`resume_search`）。`StickyApp` 接线不由测试执行。

2026-10-21 USER 决定（Search 面板位置与透明度）：Plan 07 `source-find-replace` → [phase-03](acceptance-cases/phase-03.md) 的 2026-10-21 补充。面板矩形在
`crates/stickymd-desktop/src/search/layout_paint.rs::SearchLayout::new`（Source pane 右上角，宽度上限 `PANEL_MAX_WIDTH_DIP`），填充色在 `panel_colors`，整块表面经 `paint_panel_surface` 以固定不透明度 `PANEL_OPACITY` 叠加；点击、绘制与 IME 区域都取同一 `SearchLayout`。窄 pane 的紧凑档由
`Tier::for_panel`（阈值 `FULL_QUERY_TEXT_MIN_DIP`）选择，按钮清单 `SearchLayout::buttons` 供表面图层、标签绘制与命中共用。

2026-10-21 USER 决定（Replace Current 先选中再替换）：Plan 07 `source-find-replace` → [phase-03](acceptance-cases/phase-03.md) 的 2026-10-21 补充。选区不是 active match
时由纯函数 `interaction/rules.rs::replace_current_action` 判定为只选中，`replace_current_search` 执行，并在替换后经 `replacement_end` 与 `interaction/search.rs::SearchSession::activate_from` 取插入内容之后的下一个 match，为键盘与替换按钮同样选中它；命令边界的 `flow/editor.rs::literal_range_matches` 校验不变。`StickyApp` 接线不由测试执行。

2026-10-22 C2d 验证入口补全：Plan 07 `source-find-replace` / Plan 11 G4-03 →
[phase-03](acceptance-cases/phase-03.md) 的 C2d physical Search routing。
`qualification/g4/cases/search.rs` 从真实快捷键检查 Find-only、Esc、Preview 停放与恢复、
先选中再替换、越过插入内容的下一处匹配及逐次 Undo。G4-06 `cases/ime.rs` 新增 Search
composition 中拒绝 Preview、Esc 后保留 query，以及 Right/Top 与 96/100% 的真实输入法检查。
声明总数为 147 个，IME owner 标签集合同步；尚未执行的新桌面场景保持 `NOT TESTED`，
未以新增入口或标签替换 P08-D022 等仍未补齐的义务。`g4/preflight.rs` 的显式 ignored 测试
仅产生 local preflight 日志，不写 exact 收据或 last-success ledger；Phase 03/08 薄入口不变。

2026-10-22 C2d shell 第二批：Plan 09 `tray-lifecycle` / `single-instance` →
[phase-08](acceptance-cases/phase-08.md) 的 C2d shell checks。G4-01 新增实际托盘 Hide、
真实 Alt+F4、只读 note 导致退出失败后的进程/文本/标题与恢复保存检查；G4-05 新增收起状态
下 junction 第二次启动的同 HWND、焦点、单进程与零 note/config 写入检查。
另以菜单原生勾选状态、HWND 置顶状态和 config 三方核对托盘/窗口双向置顶与 sensor 临时状态。
G3/G4 声明总数现为 161。新入口的真实桌面状态仍为 `NOT TESTED`，覆盖表中的具名缺口
仍保留，待运行及余下 C2d 项完成后逐项核对，不能仅凭编译关闭。

2026-10-22 C2d/C3 后续：G3/G4 当前声明为 194 个检查标签；固定 Release 的本地预检已覆盖
G3-03、G4-01/02/03/05/06，具体二进制与日志身份见
[进展报告](report/2026-10-21-c2d-c3-coverage-progress.md)。这些本地观察不生成正式候选收据。
Plan 11 `manual-observation-log` → [phase-14](acceptance-cases/phase-14.md) 的 C3 procedure evidence：
`manual/instance/procedure` 采集 M05/M35 过程证据，`manual_observation/procedure` 在日志、
导入与 readiness 共用校验，`instances` 共用零／一／二实例判定；M45 由 `instance/set` 持有两个
独立目录及 Job。旧日志仅在批准重置时兼容读取以携带 FAIL，原字节归档。人工结果仍为 NOT TESTED。

2026-10-22 D3：Plan 09 `vertical-scrollbars` / Plan 06 `split-scroll-sync` →
[phase-14](acceptance-cases/phase-14.md) 的 D3 scroll application seam。
`app/scroll_application.rs` 持有只改投影与会话滚动坐标的应用步骤；`preview_runtime` 的
`current_preview_layout` 持有 generation 与完整布局判定。新增单元 owner 持有分栏同步、
caret/selection/preedit 保持与当前 frame 判定五项；canonical 状态、其余事件接线仍单列缺口。

2026-10-22 D3 无窗口应用测试：Plan 07 `ime-semantics`、Plan 09 `vertical-scrollbars` /
`tray-lifecycle` → [phase-08](acceptance-cases/phase-08.md) 与
[phase-14](acceptance-cases/phase-14.md) 的 D3 windowless shell application coverage。
`app/headless_tests.rs` 创建真实 `StickyApp`（其 `app: AppSession` 来自 `stickymd-app`）与独占目录，原生事实在适配边界注入；不创建应用窗口。
`scroll_runtime`、`preview_runtime`、`guards`、`lifecycle`、`window_runtime` 的运行时测试持有
原 19 项中的 16 项；映射必须经同源码的完整 unit-owner 验证才有效。
`window_interaction` 五项实际应用测试补足透明度非桌面路径，但完整 D022 的 Enter/blur 两项
和 Preview 窗外原生鼠标捕获仍为具名缺口。Search 失焦时清理未提交 preedit，保留 query。
本批不继承旧桌面二进制结果，人工状态仍为 `NOT TESTED`，整体 `NOT_READY`。

2026-10-22 原生桌面补强：Plan 07 `ime-semantics`、Plan 09
`theme-opacity-and-content-zoom` / `vertical-scrollbars` →
[phase-08](acceptance-cases/phase-08.md#native-numeric-input-and-preview-capture-2026-10-22)
与 [phase-14](acceptance-cases/phase-14.md#native-completion-of-the-three-desktop-mappings-2026-10-22)。
G4-06 在两种真实输入法下检查数字框 Enter/失焦提交、正文/Search/Preview 路由、
组字拒绝转移焦点与空闲导出；G4-02 观察 Preview 与 Split 的原生捕获、窗外拖动、
松开/失焦停止及正文不变。五个透明度实际应用测试加入 headless owner 集合，
补充物理输入无法稳定构造的合成键、恢复与忙碌状态。当前测试用词采用数学/中文等中性内容。
三个原生义务已有实测并绑定完整 owner，当前具名 Gap 为零；固定源码、失败尝试与验证结果见
[本批桌面报告](report/2026-10-22-desktop-coverage-gaps.md)。本地预检不产生正式候选收据，人工仍为 `NOT TESTED`。

2026-12-23 macOS 备用块：Plan 10 `macos-gates` 的“何时保留”与 Plan 09 `macos-adapter-mapping` 的隐藏帧存储 →
`Host::preview_frames_wanted`（共享壳在布局与隐藏处给出状态，Windows 不使用）→ `stickymd-posix` 的 `set_block_reuse`。
`shell::hidden_frames_tests` 两项钉住何时通知；分配器自己的测试证明关闭复用即归还。测量与未测项见
[报告](report/2026-12-23-macos-spare-block.md)。
