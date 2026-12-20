# AGENTS.md — StickyMD Agent 总入口

> 你正在实现 StickyMD：一个 Windows 11 x64、以 Rust 为主体、无 WebView 的桌面 Markdown 草稿纸。
> 它不是 Obsidian，不是 Typora，不是知识管理工具，也不是通用 Markdown 编辑器。
> 它只做一件事：打开即写、自动保存、公式可靠、贴边即隐、需要时迅速出现。
>
> 你的首要任务不是增加功能，而是在数据安全、输入法正确性、输入延迟、内存占用与
> Markdown/数学渲染正确性之间，保持最小且可验证的实现。

---

## Purpose

StickyMD 是一个极致轻量、常驻 Windows 11 桌面的便携式 Markdown 临时草稿纸。

- 一个 Note Root 就是一张便签的身份边界：Windows 与 macOS 便携版的 Note Root 是程序目录；macOS 安装版（`StickyMD.app`
  直接在“应用程序”里）的 Note Root 是 `~/Library/Application Support/StickyMD/<app 名>/`（`docs/plan/05` #note-root）。
- 首版永远只编辑一个 canonical working note：`<note-root>/note/note.md`。
- 无安装器：Windows 纯 portable，解压即用，不写 AppData / Registry；macOS 拖进“应用程序”即为安装版，放在别处即为便携版，
  模式只由位置决定，任何失败都不回退到别的位置。
- 核心本体对象只有：Note、Document Text、Preview、Managed Image Asset、Runtime Config、Window Placement、Editor Session。

当前仓库状态：**`v0.3.0` 已从 exact source
`7264efc68b994d59d3f0671571b5f629ee2f21ec` 正式发布**（2026-12-20），第一次同时附 Windows x64 与 macOS arm64
两个平台的集合，两边都在该提交上构建。公开的六件附件来自候选 run `49009962777`（Windows）与 `49009957933`（macOS）的
同一份 artifact，经 TAG、DRAFT、PUBLISH 晋升 workflow 与来源证明校验，未重新构建。两个平台的 readiness 都通过：
Windows 为 `READY`（Windows 11 26H2），本版没有人工通过，Tier A 16 项与 Tier B 单屏 DPI 组为 USER 豁免，Windows 11 25H2、
Tier O 与 Tier C 保持未测；macOS 为 `ready=true`，豁免 4 行。没有使用整版例外。详见
[`v0.3.0` 候选与发布记录](docs/report/2026-11-26-v0.3.0-candidate-preparation.md)。

`v0.2.0` 的 exact source 仍为 `fc97e83adfc6dcd3d29b42f924d9476a120647ac`（只附 Windows，readiness 为 `READY`，
见 [`v0.2.0` 候选与发布记录](docs/report/2026-11-17-v0.2.0-candidate-preparation.md)），
`v0.1.3` 的 exact source 仍为 `1d943497b91b704a34e32b3150a923d5113a5f9d`（采用仅限当版的 USER 发布例外，
技术 readiness 为 `NOT_READY`，见 [`v0.1.3` 候选与发布记录](docs/report/2026-10-22-v0.1.3-candidate-preparation.md)），
`v0.1.2` 的 exact source 仍为 `e36e61d65536c0cbaa84ee4004f1a289fbcb91dd`（同样采用当版 USER 发布特例，
见 [`v0.1.2` 发布决定](docs/report/2026-10-02-v0.1.2-release-preparation.md)），
`v0.1.1` 的 exact source 仍为 `9a0a00a1fe143cf25fa4208a54ec5dfea7f3e7c9`，
`v0.1.0` 仍为 `64690ab8f86f63f3cbfeabbb0961276978c8f26d`；历史报告与
ignored evidence 保留各自资格化身份。各版本的 tag 和既有资产都不得被后续 `main`
文档或维护提交冒充为已重建，后续提交不自动继承 exact-artifact 身份或任何当版发布特例。

从 `v0.3.0` 起（Phase 18，USER 批准 2026-11-19），一个 Release 同时附 Windows x64 与 macOS arm64 两个平台的集合，两边一起发；
“exact source”改为每个平台各记一个构建来源提交：某一平台的发布物在其 Platform Build Input Fingerprint 不变时可以沿用祖先提交上的构建
（`docs/plan/11_testing_and_release.md#platform-artifact-reuse`），tag 指向发布提交，发布说明为每个平台写明构建来源。

产品 runtime 继续维持 v1 冻结边界：StickyMD 是一张 Markdown 草稿，不进入通用编辑器、知识管理、
插件、云、AI 或网络服务方向。外部 Issue 与 Pull Request 已开放，但代码贡献必须先讨论并确认范围；
任何未写入 `docs/plan` 契约的产品功能默认禁止实现。未来版本仍须按 `11_testing_and_release.md` 建立
新的 Source Freeze、Promoted Candidate 与适用证据，不能复用既有 tag 作为当前 worktree 的发布证明。

---

## Authority Order

本仓库的架构真相源按以下优先级排列，高优先级约束低优先级：

```text
Engineering Constitution（docs/plan/00_engineering_constitution.md）
    ↓
docs/plan/（authoritative engineering contract）
    ↓
docs/features/、docs/acceptance-cases/、docs/overview/（projection）
    ↓
code
```

规则：

1. `docs/plan/` 是工程骨架与工程合同的唯一权威文档树。
2. `docs/features/` 是用户可见行为的投影，不得重新定义架构。
3. `docs/acceptance-cases/` 是验证合同的投影，不得发明产品需求。
4. `docs/adr/` 记录决策历史（只解释 why），不凌驾于当前 `docs/plan/`。
5. `docs/report/` 是有时间属性的分析证据，不是长期权威。
6. `docs/reference/` 是外部技术参考，永远不得覆盖 plan。
7. 代码不得反向成为架构真相源。实现必须遵循：

```text
docs/plan → projection docs → code
```

不允许存在 `docs/plan/` 之外的“更权威”文档。

---

## Mandatory Agent Workflow

未来任何 implementation、bug fix、architecture review、dependency change、
code generation、refactor，必须依次执行：

1. 阅读最近适用的 `AGENTS.md`（目录越窄越优先）。
2. 阅读 `docs/plan/00_engineering_constitution.md`。
3. 阅读 `docs/plan/01_terminology.md`。
4. 找到对应的 plan chapter（`docs/plan/02..11`）。
5. 确认该契约的：boundary、authority、state transition、failure path、verification。
6. 阅读对应的 `docs/features/` 与 `docs/acceptance-cases/` 投影。
7. 判断是否需要修改 plan。
8. 若是骨架级改变：**停止实施**，先提交 `docs/report/` 分析报告并请求 USER 批准。
9. 只有 contract 清晰后才开始实现。
10. 实现后运行 targeted tests。
11. review boundary drift（是否越层、是否引入平级权威）。
12. 每个 Phase 必须维护 `tools/smoke/phase-XX.ps1` 与
    `docs/acceptance-cases/phase-XX.md`；自动化由 Rust CLI 持有，人工未验收项保持
    `NOT TESTED`。新增、复审或重新确认验收行之前，**先阅读**
    `docs/plan/11_testing_and_release.md` 的“验收矩阵”节（验收阶梯）与
    `docs/plan/01_terminology.md` 的 Acceptance Ladder，按其中的顺序为每一行选第一个可行级，
    并审视每个人工行能否上移；不能上移的写明原因。改一行的 Mode 须 USER 批准。
13. 最后运行适用 baseline（fmt / clippy / tests / 相关 benchmark）。
14. 不得 push remote，除非 USER 明确要求。

---

## Architecture Change Rule

> 已有代码与 plan 冲突时，默认判定为 **implementation drift**，
> 而不是修改 plan 迁就代码。

但是：

> 如果 plan 被事实证伪（例如依赖能力不存在、平台行为与契约假设不符），
> 必须创建分析报告（`docs/report/RISK-<topic>.md` 或
> `docs/report/<phase>-architecture-question.md`）并请求 USER 批准骨架修改。
> 未经批准，不得擅自修改主骨架、核心边界、核心对象关系、主能力轴或关键接口结构。

---

## File Cohesion

文件体量参考线（不是机械拆文件规则）：

```text
~250 手写行   = soft architecture warning（提示审视职责是否开始混杂）
~500 手写行   = hard review threshold（必须 review 是否应拆分）
```

测试文件可以合理超出。拆分的依据是职责边界，不是行数本身。

---

## plan_ref

未来正式 Rust 业务 module 必须在 module 文档注释中声明契约来源：

```rust
//! plan_ref: docs/plan/<chapter>.md#<stable-anchor>
```

规则：

- target 只能是 `docs/plan/` 下的章节及其 stable anchor。
- ADR 不作为 `plan_ref` target。
- 缺少 `plan_ref` 的业务 module 视为无契约实现，应在 review 中拒绝。

---

## Forbidden Architecture

以下方向在 v1 被明确禁止。引入任何一项都需要新 ADR + USER 明确批准：

```text
WebView / WebView2 / CEF / 任何浏览器引擎
Electron
Tauri
HTML/CSS 作为 UI 或预览渲染层
JavaScript runtime / Node.js
Tokio / async-std / 任何通用 async runtime
通用 GPU UI framework（iced、egui、slint、qt、gtk、sdl 等作为主框架）
数据库
runtime 网络 client（含远程图片下载、遥测、自动更新）
插件系统
跨层 filesystem 调用（绕过 Execution Domain adapter 直接操作磁盘）
业务逻辑写在 Interaction Shell 里
```

其他硬性禁令：

- 不自行实现 Markdown parser（语义由 Comrak 定义）。
- 不自行实现 TeX parser/layout（数学语义由 RaTeX 定义）。
- 平台无关 crate 禁止 `unsafe`；Win32 调用只能存在于经批准的平台 adapter 目录。
- 每个 `unsafe` block 必须有 `SAFETY` 说明。
- 所有文件写入必须原子替换，禁止 truncate + in-place write。
- 不静默吞掉保存错误。
- 不自动删除用户文件（只能删除可证明由 StickyMD 自己管理的 managed asset）。
- 后台任务结果必须携带 generation，过期结果直接丢弃。

---

## Agent Stop Conditions

遇到以下情况，停止扩展实现并记录 `docs/report/RISK-<topic>.md`，而不是绕过规格：

- 数学引擎无法覆盖关键公式。
- 窗口/文本库无法稳定处理指定输入法。
- 软件渲染 framebuffer 与 layered window 存在不可接受冲突。
- 原子保存不能满足数据安全要求。
- 新依赖许可证不兼容。
- 内存超过 hard gate 且无法定位原因。
- 实现需要引入 WebView 或 JS。
- 产品需求与 Non-Goals 冲突。

报告内容至少包括：重现步骤、根因、已尝试方案、数据、可选路径、对规格的影响。

---

## Directory Map

```text
AGENTS.md                  ← 你在这里
docs/AGENTS.md             ← 文档树职责说明
docs/plan/                 ← 工程合同（唯一架构权威）
docs/features/             ← 用户可见行为投影
docs/acceptance-cases/     ← 验证合同投影
docs/overview/             ← 可读架构投影
docs/adr/                  ← 决策历史（非权威）
docs/report/               ← 分析证据（有时间属性）
docs/tasks/                ← 阶段实施计划
docs/reference/            ← 外部技术参考
docs/coverage-matrix.md    ← plan ↔ feature ↔ acceptance ↔ code 对照
crates/stickymd-core/      ← 领域模型（文本、generation、撤销、持久化事实）
crates/stickymd-render/    ← Markdown/数学投影、排版、绘制
crates/stickymd-app/       ← Shared Application（intent、coordinator、配置、`AppSession`、Capability Port、worker；无平台 API）
crates/stickymd-desktop/   ← Shared Desktop（视图几何、标题投影、软件帧路径、控件、滚动条、Search 叠层、按键表、`shell/` 的 `DesktopShell<H>`；可用 winit/softbuffer，无原生 API）
crates/stickymd-posix/     ← macOS 宿主的原生 POSIX 层（未来供 Debian 复用；可持有 `unsafe` 与原生绑定，无业务逻辑，不依赖其他 StickyMD crate；非 macOS 为空）
apps/stickymd-win/         ← Windows 宿主（启动装配、`WinHost`、原生 adapter、存储）
apps/stickymd-mac/         ← macOS 宿主（二进制 `stickymd`；宿主内的 `unsafe` 与原生绑定只在 `src/platform/`，POSIX 原语由 `stickymd-posix` 提供；非 macOS 编译为桩，验收见 phase-16）
tools/stickymd-package/    ← std-only 发布打包工具（两平台的包、README、第三方声明、SBOM、checksum 与 macOS 产品输入指纹；不依赖 stickymd-smoke；整体计入两个平台的构建输入）
tools/stickymd-smoke/      ← std-only 阶段验证 CLI（不进入产品 runtime；依赖 stickymd-package；除清单、build.rs 与平台输入分类器外不计入平台构建输入）
tools/smoke/               ← 稳定的逐 Phase PowerShell 薄入口
```
