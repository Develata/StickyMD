# StickyMD 架构概览

> 这是可读投影。权威契约在 [`docs/plan/`](../plan/AGENTS.md)；
> 术语见 [`01_terminology.md`](../plan/01_terminology.md)。

---

## 一句话

StickyMD 是 Windows 11 x64 与 macOS 27+ arm64 上的单张 Markdown 草稿纸：
一个 Note Root = 一张便签，永远只编辑 `note/note.md`。便携版的 Note Root 是程序目录；
macOS 安装版（app 直接在“应用程序”里）的 Note Root 是 `~/Library/Application Support/StickyMD/<app 名>/`。

## 核心模型

```text
Note Root（身份；便携版即程序目录） → note/note.md（唯一文档）
运行时 DocumentState 是唯一权威；
磁盘文件、Preview、UI 都是它的投影。
```

## 四层调用 + Object Plane

```text
User
  ↓
Interaction Shell        窗口/渲染/输入捕获（只转译 + 呈现）
  ↓
Instruction Interface    action → typed intent
  ↓
Flow Coordination        Save / Preview / Asset / Conflict / Recovery / Dock / Lifecycle
  ↓
Execution Domain         Comrak、RaTeX、cosmic-text、tiny-skia、文件 I/O、剪贴板、平台 adapter
  ↔
Object Plane             doc::text、preview::render_tree、asset::managed_image、window::placement …
```

详见 [`03_system_architecture.md`](../plan/03_system_architecture.md)。

## 共享实现与平台宿主（Phase 15，目标结构）

USER 已批准（2026-10-31）：共享实现面向 Windows、Debian、macOS 集中维护，当前交付仍只有 Windows。

```text
apps/stickymd-win（Windows 宿主：启动接线、原生 adapter）
  → stickymd-desktop（共享界面：控件、绘制、事件翻译）
  → stickymd-app（共享应用：intent、coordinator、配置、能力接口 `ports/`、worker 调度 `execution/`）
  → stickymd-core（领域模型）；stickymd-render（Markdown/数学/排版）
```

宿主实现 `stickymd-app` 定义的能力接口并上报执行回执，不复制业务规则。迁移按 Phase 15 的 A–D 进行：`stickymd-app`
已持有 intent、coordinator、配置模型、Search/编辑会话与应用会话 `AppSession`，`stickymd-desktop` 已持有视图几何、标题投影、软件帧路径、控件、滚动条、Search 布局绘制与按键表。壳（事件翻译与窗口接线）是 `stickymd-desktop` 的 `shell/` 里对宿主泛型的 `DesktopShell<H>`，只经窄端口使用宿主；`apps/stickymd-win` 只留启动装配、`WinHost`、原生 adapter 与存储；细节见 [`03` 共享实现节](../plan/03_system_architecture.md#shared-crates)
与 [`11` Phase 15 节](../plan/11_testing_and_release.md#phase-15-shared-core-migration)。

## 关键安全承诺

以下是工程合同要求；当前实现中发现的差异与未验证边界见
[Preview 实现审查](../report/2026-09-30-preview-rendering-rules.md#differences)及
[2026-10-01 修复](../report/2026-09-30-preview-rendering-rules.md#fixes-2026-10-01)。
Preview/Export 现共用本地图片读取 adapter，拒绝 UNC、远程映射与 reparse 路径；
本地 junction/symlink 和云端占位文件也保守拒绝。网络抓包与真实映射盘尚未验证。

- 保存永远原子替换，不产生半写文件；崩溃后可恢复。
- 外部修改遇到未保存内容时显式冲突，绝不偷偷覆盖。
- 只自动删除程序自己创建且确认无引用的图片；用户文件永不自动删除。
- 无网络：远程图片不下载；raw HTML 不执行。
- 预览是只读投影，永远不会反写文档。

## 当前实现切片

`v0.1.2` 已从 exact source `e36e61d65536c0cbaa84ee4004f1a289fbcb91dd` 正式发布。
Phase 11/11-B 完成产品实现收敛，Phase 12–14 建立 tools-only exact-artifact
qualification、风险分层人工处置与 tag/draft/publish promotion。本版本采用明确的 USER
发布特例，技术 readiness 仍为 `NOT_READY`，不能据此称完整验收已关闭。运行时权威与依赖图不变：
candidate、automated、manual、remote 与 downloaded artifact receipts 写入 ignored
`dist/evidence/`，不能反向成为产品状态或架构权威；发布身份与剩余环境缺口见
[`0.1.2 release notes`](../release-notes/0.1.2.md) 和
[发布决定](../report/2026-10-02-v0.1.2-release-preparation.md)。后续 `main` 的工具维护
不继承已发布 artifact 的身份或发布特例。

Phase 2 已建立 `DocumentState`、checked generation、UTF-8 TextDelta、不可变 snapshot
和有界 Undo/Redo。Phase 3 开发壳实现的实际调用链为：

```text
winit event
  → typed AppIntent
  → EditorCoordinator（唯一 DocumentState mutation gateway）
  → AppEffect + generation-tagged TextDelta
  → cosmic-text SourceProjection
  → tiny-skia / softbuffer
```

IME preedit 只存在于 editor session 和视觉投影，commit 才产生一次 canonical delta。
Phase 4 已把该调用链接入有界 I/O worker、650 ms autosave、guarded atomic publish、
recovery 与外部文件 reconciliation；磁盘仍只是 durable representation，不能绕过
`DocumentState` 成为运行时文本权威。Phase 5 新增的预览链为：

```text
DocumentSnapshot
  → lazy bounded Preview worker
  → transient Comrak Arena
  → OwnedDocumentTree → RenderTree
  → cosmic-text layout → tiny-skia viewport frame
```

预览选择是只读 clipboard projection；链接必须经 typed intent 与 coordinator 校验后才到
Windows Shell adapter。Preview/公式资源矩阵、精确 shaped-cluster 选择几何与 Microsoft
Pinyin/WeType 的客观 composition/commit/cancel/Undo/Search 路径已由 Rust smoke CLI 的
exact-candidate automation 持有；候选窗位置和主观视觉仍由人工验收持有。

Phase 6 在同一个单线程 Preview worker 内加入：

```text
Comrak math node（delimiter authority）
  → delimiter-free literal
  → RaTeX parse + layout + DisplayList
  → bounded layout/raster/outline caches
  → thin native tiny-skia painter
  → atomic selectable formula object
```

公式 raster 是可释放 projection；`DocumentState` 与原始 delimiter 文本仍是唯一复制/保存
来源。错误公式显示原文与错误装饰，不修改 source，也不阻断同文档其他 block。

Phase 7 在同一个 authority 模型下增加两条受限链路：

```text
Clipboard
  → Asset paste intent
  → single I/O worker preparation
  → content-addressed Managed Asset Store
  → generation-checked DocumentState reference
  → Preview local-image resolver

DocumentState canonical text
  → conservative Asset Reference Tracker
  → desired images/.trash state
  → ownership-proven I/O reconciliation
```

自动 move/delete 必须同时证明 canonical managed 目录、严格文件名、普通非 reparse 文件与
实际内容 SHA-256 前缀。物理删除还要求 durable note 指纹与稳定句柄匹配，并以 durable 与
runtime 引用并集建立 safe boundary；否则只做可逆整理并延后删除。Preview/cache 不参与
GC authority。图片 cache 把 layout 仍持有的 raster 计入 16 MiB live budget，不能通过移除
map entry 隐藏 `Arc` 像素内存。远程图片仍只显示 placeholder，
不会发起网络请求。导出从当前 immutable snapshot 出发，只重写 Comrak 识别的 image node
source range，复制本地资源后最后原子发布 Markdown；它永远不切换工作文档。

## 技术方向（已批准；按已实现切片分别验证）

```text
Rust · winit · cosmic-text · tiny-skia · softbuffer · Comrak · RaTeX · 少量 Win32 adapter
禁止：WebView / Electron / Tauri / JS / 通用 async runtime / 数据库 / 网络
```

当前生产切片已使用 Comrak 建立 owned semantic/native Preview，使用 RaTeX 0.1.14
parser/layout/font crates完成 native math projection。项目采用审计过的薄 DisplayList painter；
`ratex-render`/PNG renderer 不进入生产依赖图。确定性 raster golden 与六场景资源矩阵已
自动化。Phase-local 报告中当时尚未执行的 DPI/主题视觉与首次公式内存项目继续作为历史
证据保留；`v0.1.2` 的人工处置、自动化替代边界与未执行环境项以该版本 release notes 为准，
不能从 headless 测试推断主观视觉。Phase 7 的 managed image、bounded decode/cache 和 portable
export 同样由 Rust smoke CLI 持有；无图片/懒加载/4K/填满 cache 的进程资源矩阵及标准 Windows
clipboard/export/recovery/asset-safety 路径已进入 exact automation。填满 cache 的场景自 2026-12-22 起先滚过全部图片，
2026-12-23 在 Windows 上重测通过（`phase-07.md` P07-A19）。

Phase 8 将桌面窗口行为收口为一个平台无关 reducer：

```text
Window intent + monotonic time + platform facts
  → WindowShellState（visibility / dock / guards / lifecycle）
  → typed WindowEffect
  → winit / thin Win32 / tray adapters
```

`WindowShellState` 是运行时窗口与 Dock 生命周期权威；`ConfigCoordinator` 是已提交偏好的
唯一 mutable authority，并用 monotonic revision 合并写入。窗口、托盘和 Win32 只执行 effect，
不能读写 `DocumentState`。Close 在 dirty 时先冻结输入并保存最新 generation，再隐藏；Tray Quit
依次等待资产事务、最新 note save、安全 GC 与 config acknowledgement。PerMonitorV2 manifest、
CCD stable display identity、signed `rcWork` geometry 和 40–100 整窗 alpha 已接入。托盘、三边
Dock、紧凑窗口与 presentation mechanics 已有对应 exact automation 和历史 guided session；
每份结果只证明其记录的 candidate，不表示当前源码或新版已完成相同复验。
Clean VM、真实双屏/混合 DPI、运行中拔屏等未执行环境项的本版本处置
以 [`v0.1.2` release notes](../release-notes/0.1.2.md) 的精确清单为准；旧版证据不能替代新版验收。
Sleep/resume（Tier C）以及 Clean VM、多屏、RDP、物理负坐标等可选项（Tier O）继续遵循 Phase 12 的条件，
不因发布特例或可选而成为 PASS。

## 文档导航

开发验证由 std-only `stickymd-smoke` 持有。显式模块入口复用完整 headless 任务图；
日常 CI 由 Rust 按变更及反向依赖选测，共享/未知输入或缺失基线回退原完整入口。
GitHub workflow 只转发计划、隔离 job 与缓存；`CI result` 聚合失败、取消和预期 skip。
本地未提交改动可通过 `dev-check --plan` 查看同一分类规则选出的检查和原因，`dev-check`
执行所选任务；`timings` 只汇总已有耗时观察，不产生验收资格。使用方式见
[CLI 说明](../../tools/stickymd-smoke/README.md#local-change-based-checks)。
手动、定时、发布完整检查及候选证据门保持独立，见
[模块化 headless CI 合同](../plan/11_testing_and_release.md#modular-headless-ci)。

| 想了解 | 看这里 |
| --- | --- |
| 工程最高约束 | [工程宪法](../plan/00_engineering_constitution.md) |
| 状态与权威 | [04_runtime_state_model.md](../plan/04_runtime_state_model.md) |
| 保存与冲突 | [05_document_persistence.md](../plan/05_document_persistence.md) |
| Markdown/数学 | [06_markdown_math_rendering.md](../plan/06_markdown_math_rendering.md) |
| 当前 Preview 实现细节与合同差异（有日期的审查） | [Preview 规则详解](../report/2026-09-30-preview-rendering-rules.md)、[2026-10-01 勘误](../report/2026-09-30-preview-rendering-rules.md#review-2026-10-01)及 [修复记录](../report/2026-09-30-preview-rendering-rules.md#fixes-2026-10-01) |
| 编辑器与输入法 | [07_editor_and_ime.md](../plan/07_editor_and_ime.md) |
| 图片与导出 | [08_assets_and_export.md](../plan/08_assets_and_export.md) |
| 窗口与托盘 | [09_windows_shell.md](../plan/09_windows_shell.md) |
| 用户行为投影 | [00_v1_product_behavior.md](../features/00_v1_product_behavior.md) |
| 验收案例 | [00_v1_acceptance.md](../acceptance-cases/00_v1_acceptance.md) |
| 其他文档入口 | [文档导航](../README.md) |
