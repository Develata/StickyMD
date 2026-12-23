# 01_terminology.md - StickyMD 术语表

## Metadata

- `Layer`: Foundation
- `Status`: Governing Rule
- `Version`: 0.4.0
- `Last Review`: 2026-11-21
- `Scope`: 固定 StickyMD 核心术语的定义、权威来源、等价性边界与生命周期；全仓库文档与代码命名必须使用本表术语

每个术语包含四个字段：

- **Definition**：定义。
- **Authority**：该概念的唯一权威来源（谁说了算）。
- **Not equivalent to**：明确不等于什么（防止概念漂移）。
- **Lifetime**：生命周期（何时产生、何时消亡）。

---

## 产品与文件身份

### StickyMD

- **Definition**：一个以 Rust 为主体、无 WebView 的 Markdown 桌面草稿纸程序。一个 Note Root 即一张便签。当前交付形态为 Windows 11 x64 便携版与 macOS 27+ arm64（便携版与安装版，`02` 平台节）；共享实现面向 Windows、Debian、macOS，Debian 交付形态须另行批准。
- **Authority**：`docs/plan/02_positioning_and_scope.md` 的本体定义。
- **Not equivalent to**：Markdown IDE、通用 Markdown 编辑器、知识管理工具、文档管理器。
- **Lifetime**：进程启动至退出；其数据身份持久于 Note Root。

### Program Directory

- **Definition**：Windows 为包含 `StickyMD.exe` 的目录；macOS 为包含 `StickyMD.app` 的目录，开发构建（可执行文件不在 bundle 里）为可执行文件的父目录。均取 canonical 化后的真实路径。便携形态下它同时是 Note Root。
- **Authority**：文件系统本身（Windows 以 canonical 路径哈希做实例互斥；macOS 以 Note Root 句柄加锁，`05` #program-directory-identity）。
- **Not equivalent to**：进程名、EXE 文件名、当前工作目录（CWD）；macOS 安装版的 Note Root。
- **Lifetime**：持久。便携形态下复制整个目录即产生一张新便签。

<a id="note-root"></a>
### Note Root

- **Definition**：包含 `note/` 的目录，是便签的身份边界与单实例判定单位。Windows 与 macOS 便携版的 Note Root 是 Program Directory；macOS 安装版（`.app` 直接位于 `/Applications` 或 `<家目录>/Applications`）的 Note Root 是 `<家目录>/Library/Application Support/StickyMD/<键>/`，键由 bundle 的目录名得出（`05` #note-root）。
- **Authority**：启动时的位置判定（`05` #note-root），一次进程只判定一次；macOS 宿主持有它的目录句柄，实例锁与 Note Directory 都从这个句柄得出。
- **Not equivalent to**：路径字符串；Note Directory；用户自选的数据目录；按失败换用的备用位置（`02` 禁止任何 fallback）。
- **Lifetime**：持久。运行中被移动、替换或删除时按 `05` 现行合同处理，程序不自动迁移便签。

### Note Directory

- **Definition**：`<note-root>/note/`，包含 `note.md`、`config.toml`、`images/`、`.trash/` 的运行时数据目录。
- **Authority**：文件系统；程序启动时若不存在则创建。
- **Not equivalent to**：Note Root、Program Directory；也不是任何用户自定义的任意文件夹。
- **Lifetime**：首次运行时创建，随 Note Root 持久存在。

### Canonical Note

- **Definition**：`<note-root>/note/note.md`，唯一的持久工作文档。
- **Authority**：程序未运行时，磁盘上的 `note.md` 是 durable canonical representation；程序运行时，DocumentState 是唯一权威工作状态，`note.md` 是其 durable projection。
- **Not equivalent to**：Preview、导出副本、临时文件 `note.md.tmp`。
- **Lifetime**：首次保存/创建后持久存在；外部删除时可由内存内容原子恢复。

---

## 文档状态

### DocumentState

- **Definition**：程序运行时的规范文档状态：文本内容、generation、saved generation、脏标记、换行风格、undo 管理、managed 资产引用计数。
- **Authority**：运行时唯一权威工作状态。UI 文本、Preview、磁盘文件都从它派生。
- **Not equivalent to**：UI 编辑控件里的文本、Preview 文本、磁盘文本。它们不得与 DocumentState 并列成为权威。
- **Lifetime**：进程生命周期内存在；重启后从磁盘（或恢复候选）重建。

### Document Snapshot

- **Definition**：DocumentState 在某一时刻的只读快照（如 `Arc<str>` 文本快照），供后台任务使用。
- **Authority**：派生物，无权威；仅携带产生它的 generation 标记。
- **Not equivalent to**：DocumentState 本身；快照不得被写回。
- **Lifetime**：从创建到后台任务完成/丢弃。

### Generation

- **Definition**：DocumentState 的单调递增版本号。每次 canonical mutation（edit、undo、redo、external reload、recovery replacement）递增；caret/selection/preedit 不递增。所有后台任务结果必须携带来源 generation。
- **Authority**：DocumentState。
- **Not equivalent to**：时间戳；generation 只表达文档版本顺序。
- **Lifetime**：进程生命周期；重启后重新计数（与磁盘 hash 联合识别状态）。

### Dirty

- **Definition**：`generation != saved_generation` 的保守状态，表示当前 canonical generation 尚未收到落盘确认；即使 undo 后文本字节碰巧与磁盘相同，也仍可保持 dirty，直到该 generation 被保存确认。
- **Authority**：DocumentState（generation 与 saved_generation 的比较）。
- **Not equivalent to**：Preview dirty（预览刷新标志是独立概念）。
- **Lifetime**：从一次修改开始，到该 generation 成功落盘结束。

### Saved Generation

- **Definition**：已成功原子落盘的最新 generation。
- **Authority**：保存流程完成回执；只有实际落盘的 generation 才能更新它。
- **Not equivalent to**：最近一次提交的保存请求。
- **Lifetime**：随每次成功保存推进。

### Durable Fingerprint

- **Definition**：`note.md` 某次已观察 durable bytes（含实际 BOM/换行字节）的 SHA-256。
- **Authority**：Execution Domain 对真实磁盘 bytes 的读取，或成功 atomic publish 的确切输出 bytes。
- **Not equivalent to**：规范化后的 DocumentState 文本 hash、mtime、watcher event 或 generation。
- **Lifetime**：启动 load、成功 save 或 external reconciliation 时更新；冲突未解决时不更新。

### External File Fact

- **Definition**：程序自身保存之外，`note.md` 在磁盘上发生的变化（外部编辑器修改、删除等）。
- **Authority**：重新读取的文件系统 bytes 与 Durable Fingerprint 比对；watcher 只提供检查 hint。
- **Not equivalent to**：程序自己的原子替换事件（必须被识别并忽略）。
- **Lifetime**：从被观测到，到经 reconcile 流程进入 DocumentState 或被判定为自身写入而忽略。

### Conflict

- **Definition**：外部文件变化发生时 DocumentState 为 dirty 的冲突状态。Autosave 暂停，等待用户选择“载入外部”或“保留本地”。
- **Authority**：ConflictCoordinator（Flow Coordination 层）。
- **Not equivalent to**：保存失败（Failed）；冲突是等待用户决策，失败是执行错误。
- **Lifetime**：从检测到外部脏变化，到用户做出选择并完成相应动作。

### Recovery Candidate

- **Definition**：启动时发现的、合法 UTF-8 且内容与 `note.md` 不同的 `note.md.tmp` 内容（不论修改时间先后），供用户选择是否恢复；`note.md` 可用时 0 字节的 temp 不算（`05` 启动恢复第 2 条）。修改时间只用于提示哪份较新，不授权删除（`05` 启动恢复第 3 条；USER 决定 2026-10-31）。
- **Authority**：用户选择。在用户选择前不得覆盖任何文件。
- **Not equivalent to**：已恢复的 DocumentState；候选只是候选。
- **Lifetime**：启动检测时产生，用户选择后消亡。

---

## 图片资产

### Managed Asset

- **Definition**：位于 `note/images/` 或 `note/.trash/`、文件名严格匹配
  `stickymd-<20|32|64-lowercase-hex>.<png|jpg|webp|gif>`，且文件实际
  SHA-256 与文件名 hash 前缀一致的普通图片文件。
- **Authority**：受控 canonical 目录 + 严格文件名语法 + 内容 hash 前缀一致 +
  非 reparse 普通文件共同构成所有权证明；仅有名称或位置绝不授权自动移动/删除。
  “是否需要存在”的真相来自 DocumentState 中的保守引用计数。
- **Not equivalent to**：User Asset；文件系统里存在 ≠ 应该存在。
- **Lifetime**：粘贴写入时创建；引用归零进入 trash；确认无引用后被物理删除。

### User Asset

- **Definition**：用户手工放入 `note/images/` 的文件，以及任何虽然外观像 managed
  名称、但无法通过完整所有权证明的文件。
- **Authority**：用户。程序只能显示与导出复制，永不自动删除、移动或重命名。
- **Not equivalent to**：Managed Asset；即使扩展名相同。
- **Lifetime**：由用户决定。

### Trash Asset

- **Definition**：位于 `note/.trash/` 的 managed 文件，处于逻辑删除状态，等待安全物理删除。
- **Authority**：AssetCoordinator 的事务状态；启动时以最新 DocumentState 引用为准决定去留。
- **Not equivalent to**：已物理删除；trash 中的文件可被 undo 恢复。
- **Lifetime**：从 move-to-trash 到确认无引用后的物理删除，或被恢复到 `images/`。

### Ownership Proof

- **Definition**：允许 StickyMD 自动移动/删除某个文件前必须同时成立的 canonical
  managed 目录、严格名称、非 reparse 普通文件和实际 SHA-256 前缀一致证明。
- **Authority**：Execution Domain 的 managed storage adapter；证明失败即视为用户/不可信文件。
- **Not equivalent to**：文件名匹配、路径字符串匹配或 Preview 成功解码。
- **Lifetime**：每次 destructive operation 前重新建立，不作为永久授权缓存。

### Asset Reference

- **Definition**：canonical DocumentState 文本中出现的严格 managed basename 字面量及其计数。
- **Authority**：DocumentState 的保守 reference tracker；宁可 false positive 保留，禁止 false negative 删除。
- **Not equivalent to**：Preview AST Image node；code/raw 中的字面量也会保守计数。
- **Lifetime**：随每个 canonical edit、Undo/Redo 或外部 reload 同步更新。

### Asset Reconciliation

- **Definition**：从最新 canonical reference set 推导并收敛 managed 文件在 `images/`、
  `.trash/` 或物理删除状态的过程。
- **Authority**：AssetCoordinator 决策 + 单 I/O worker 执行 + 每次操作 Ownership Proof。
- **Not equivalent to**：目录清空或通用 GC；用户/不可信文件永不参与 destructive path。
- **Lifetime**：运行时只做逻辑 move；startup 与成功 normal exit 只有在 durable note
  指纹匹配、稳定 note 句柄仍有效且 durable/runtime 引用并集确认无引用的 safe boundary
  才允许 proof-gated 删除。不确定状态一律延后物理删除。

### Export Snapshot

- **Definition**：用户触发导出时从当前 DocumentState 捕获的 immutable text/generation/line-ending projection。
- **Authority**：只定义该次导出的输入，不成为新的工作文档 authority。
- **Not equivalent to**：最近落盘 note、Preview tree 或“另存为”后的 active document。
- **Lifetime**：一次 export job，完成或失败后释放。

---

## 视图

### Preview

- **Definition**：DocumentState 快照经 Markdown/数学渲染后的只读投影。
- **Authority**：无。Preview 永远只是派生 projection，不得反写文档。
- **Not equivalent to**：Document；Preview 文本不得成为编辑或保存依据。
- **Lifetime**：一次渲染结果，被新 generation 结果原子替换或随隐藏清理。

### Source View

- **Definition**：直接显示并编辑原始 Markdown 的视图。
- **Authority**：呈现层；其编辑结果必须通过 EditText intent 进入 DocumentState。
- **Not equivalent to**：DocumentState；视图是呈现，状态是权威。
- **Lifetime**：视图模式切换期间。

### Preview View

- **Definition**：只读渲染视图。支持选择、复制、滚动、点击允许的链接。
- **Authority**：同 Preview。
- **Not equivalent to**：可编辑视图；Preview View 不接受文本输入。
- **Lifetime**：视图模式切换期间。

### Split View

- **Definition**：源码与预览固定 50/50 并排的视图。分隔线不可拖动；两侧各自保存滚动位置，并提供默认开启、可关闭的语义滚动同步。
- **Authority**：同 Source/Preview；两个面板呈现的是同一 DocumentState。
- **Not equivalent to**：两个独立文档。
- **Lifetime**：视图模式切换期间。

### Split Scroll Sync

- **Definition**：Split 中由当前滚动手势所属面板单向驱动的 source-range 语义对齐；不使用两侧原始滚动百分比。
- **Authority**：Runtime Config 中的 `split_scroll_sync` 只决定是否启用；实际锚点来自当前 Document generation 的 Source/Preview projection。
- **Not equivalent to**：Document selection、双向反馈循环、两个面板共享同一个 scroll offset。
- **Lifetime**：配置跨进程持久化；一次同步锚点只在对应 generation/layout 有效。

---

<a id="notice-terms"></a>
## 提示

Phase 17 起生效（USER 批准 2026-11-14；术语 2026-11-17 补入）。状态模型见 `docs/plan/04_runtime_state_model.md#notice-state`，
呈现与归类见 `docs/plan/09_windows_shell.md#notices`。

### Notice Bar（提示条）

- **Definition**：窗口底部高 34 窗口 DIP 的浮层，不随 Content Zoom 缩放。Source、Preview、Split 都可见，Split 下横跨两个窗格；显示当前提示与待决定的按钮。由 Shared Desktop 绘制，不参与 Source 或 Preview 的排版与重绘判断。
- **Authority**：`09` #notices（呈现）与 `04` #notice-state（显示什么）；Shell 只读绘制，不决定类别、时长或优先级。
- **Not equivalent to**：Phase 17 之前画在 Source 窗格底部的单一诊断文字；窗口标题；对话框。
- **Lifetime**：有提示时绘制；所显示的状态随会话存在。

### Timed Notice（定时提示）

- **Definition**：带期限的提示，按类别定时长：成功 3 s、提醒 5 s、重要提醒 30 s、故障展示 30 s。期限按墙钟计，被遮挡时不暂停。定时提示放在最多 8 条的栈上，栈顶显示。
- **Authority**：`04` #notice-state 的入栈、替换与到期规则；类别由 Shared Application 按 `09` #notices 的归类规则决定。
- **Not equivalent to**：派生提示；Shell 自行写入的状态文字。
- **Lifetime**：从入栈到期限到达、被替换或被移除。

### Derived Notice（派生提示）

- **Definition**：由权威状态即时派生、不存储的提示，分两类：
  - 待决定：冲突与恢复候选，按可用选项给出 F6/F7 按钮，不过期；
  - 进行中：恢复执行、“保留本地”写入、手动保存、图片准备、导出，由同一操作的结果结算。

  定时栈为空时显示；待决定的按钮在任何定时提示下保留。
- **Authority**：ConflictState、RecoveryState、SaveState、AssetState、ExportState（`04` #notice-state）。
- **Not equivalent to**：定时提示；一条被发出的消息。
- **Lifetime**：与派生它的状态相同。

### Fault Display（故障展示）

- **Definition**：显示未解决保存故障原因的定时提示，每段 30 s。它不自带文字，文字取自 `SaveState.unresolved_failure`。故障出现、故障种类改变或点击故障标记时，各开始新的一段。
- **Authority**：`04` #notice-state（保存故障）；`SaveState.unresolved_failure` 是唯一权威。
- **Not equivalent to**：故障本身；故障展示到期后故障仍在，由故障标记表示。
- **Lifetime**：每段 30 s；之后某次保存成功时全部移除。

### Fault Marker（故障标记）

- **Definition**：存在未解决的保存故障时，工具栏右侧按钮组左边固定槽位里的标记；点击开始一段新的故障展示。槽位在任何合法窗口宽度都保留，没有故障时为空，作为工具栏拖动区。
- **Authority**：`09` #notices；`SaveState.unresolved_failure`。
- **Not equivalent to**：工具栏按钮；故障展示。
- **Lifetime**：从故障出现到之后某次保存成功。

---

## 窗口与显示器

### Docked

- **Definition**：窗口吸附到屏幕左/右/上边缘的状态。收起时仅保留 2 DIP 感应条。
- **Authority**：WindowState（DockState），durable projection 为 config.toml 的 dock 字段。
- **Not equivalent to**：被最小化；dock 窗口仍然存在并可被 hover 展开。
- **Lifetime**：从吸附到被拖离边缘超过阈值。

### Collapsed

- **Definition**：dock 窗口的收起形态：主体缩出屏幕，保留 2 DIP 感应条。
- **Authority**：WindowState。
- **Not equivalent to**：Hidden to tray（完全不可见、仅托盘可达）。
- **Lifetime**：失焦超时/Esc/手动收起后开始，hover 展开或取消 dock 时结束。

### Floating

- **Definition**：未吸附的自由窗口状态。
- **Authority**：WindowState；durable projection 为 config 中的 relative position。
- **Not equivalent to**：Docked；拖离边缘超过阈值才成为 Floating。
- **Lifetime**：窗口存在期间与 Docked 互斥切换。

### Monitor Identity

- **Definition**：显示器的稳定身份标识，优先使用 Windows 显示配置设备路径的稳定哈希。
- **Authority**：平台 adapter 的显示器枚举结果。
- **Not equivalent to**：显示器绝对坐标、枚举顺序、设备名（都可能变化）。
- **Lifetime**：持久；显示器不存在时窗口暂时恢复到主显示器，回来后再回去（`09` #display-return）。

---

## 配置

### Runtime Config

- **Definition**：运行时的配置状态（ConfigState）：theme、opacity、content zoom、split scroll sync、always on top、view mode、窗口布局等。
- **Authority**：运行时 ConfigState 是当前配置权威。
- **Not equivalent to**：config.toml 文件本身。
- **Lifetime**：进程生命周期；启动时从 durable config 载入（损坏则默认值）。

### Content Zoom

- **Definition**：Source、Preview 与 Split 内容区共享的整数缩放偏好，范围 50–300%，默认 100%。
- **Authority**：Runtime Config 中的 `content_zoom_percent`；UI、source projection、Preview、数学与图片只消费该值。
- **Not equivalent to**：Windows DPI、窗口尺寸、Document generation、Markdown 语义或 Shell 控件缩放。
- **Lifetime**：进程内由 ConfigCoordinator 提交更新，持久投影到 Durable Config；重启后恢复。

### Source Search Session

- **Definition**：当前 Source 文档的纯文本查找/替换会话，持有 query、replacement、大小写选项、generation-bound match ranges 与 active match。
- **Authority**：无；它只读取 DocumentState projection，并通过 typed edit intent 请求替换。
- **Not equivalent to**：另一份文档文本、正则表达式引擎、跨文件搜索索引。
- **Lifetime**：进程内的 Editor Session；关闭查找控件后可丢弃，Document generation 改变时旧 match ranges 立即失效。

### Durable Config

- **Definition**：`note/config.toml`，Runtime Config 的 durable projection。仅在明确提交点（slider 释放 / Enter / 失焦等）原子写入。
- **Authority**：启动时作为初始来源；运行期间不是权威。
- **Not equivalent to**：实时配置镜像；拖动 slider 过程中的中间值不写盘。
- **Lifetime**：持久；损坏时被改名保留并以默认值启动。

---

## 发布资格化

### Source Freeze

- **Definition**：从 clean worktree 建立的发布源身份，至少绑定 source commit、workspace version、
  `Cargo.lock` SHA-256、目标平台与资格化 harness。它允许 source-only CI、依赖治理和本地构建
  preflight 在最终发布字节产生前执行。
- **Authority**：clean Git HEAD、受控 manifest/lock 与 Rust smoke CLI 生成的 ignored receipt。
- **Not equivalent to**：Release Exact Artifact、Promoted Candidate、本地 `target/release` 输出或发布授权。
- **Lifetime**：从 clean HEAD freeze 到 source/manifest/lock/release tooling 发生变化；变化后旧 Source Freeze
  与其动态决策投影全部 stale。

### Local Preflight Build

- **Definition**：由当前 Source Freeze 在本机生成的 Release/ZIP/SBOM，用于尽早验证源码、构建、包结构、
  native runtime import 与工具合同。
- **Authority**：仅对该次本地 preflight 结果成立；它不拥有最终发布 artifact 身份。
- **Not equivalent to**：Release Exact Artifact；相同 source commit 的独立 Windows linker build 也不得据此
  假定逐字节相同。
- **Lifetime**：一次 preflight；Source Freeze 变化或产物被替换后失效。

### Release Exact Artifact

- **Definition**：某一平台的 GitHub 发布 workflow 构建、校验并上传的该平台 artifact 集合，是该平台拟发布字节的唯一来源：
  Windows x64 由 `release` workflow 产出 portable ZIP、`SHA256SUMS.txt` 与 `SBOM.spdx.json`；macOS arm64 由 `release-macos`
  workflow 产出 portable ZIP、`SHA256SUMS-macos-arm64.txt` 与 `SBOM-macos-arm64.spdx.json`（`11` #release-artifact-authority）。
  构建来源提交是批准的 Source Freeze 的提交，或按 Platform Build Input Fingerprint 可以沿用的祖先提交（`11` #platform-artifact-reuse）。
- **Authority**：成功 workflow run/attempt 的 artifact id，加上下载后对 checksum、SBOM、包结构、portable
  runtime 与成员 hash 的重新验证。
- **Not equivalent to**：同 commit 的本地 build、source equivalence、可复现构建证明、tag/draft/publish；另一平台的 artifact 集合。
- **Lifetime**：workflow artifact 产生后存在；只有经 Promote 后才能成为本地 exact qualification 的输入。

### Promoted Candidate

- **Definition**：已下载并通过完整 artifact 自校验后，被原子复制到该平台 ignored canonical staging 的 Release Exact
  Artifact：Windows 为 `dist/exact-candidate/`，macOS 为 `dist/exact-candidate-macos/`，两者各有 receipt，互不替换。candidate receipt
  绑定构建来源 SHA、workflow run/attempt、artifact id/name 与该平台各文件（Windows：ZIP/EXE/SBOM；macOS：ZIP/checksum 文件/SBOM、
  可执行文件与 bundle 清单）的 SHA-256，且不记录机器绝对路径与发布提交，所以同一 artifact 在沿用它的发布提交上原样重新 Promote
  得到同一 receipt。与 Source Freeze 的对应不要求相等，而按 `11` #platform-artifact-reuse 的同一个沿用判定。
- **Authority**：Rust qualification promotion transaction 与 canonical staging 中重新校验的字节。
- **Not equivalent to**：Local Preflight Build、任意 downloaded ZIP、remote workflow 仅成功、source-only receipt。
- **Lifetime**：从成功 Promote 到该平台的 Platform Build Input Fingerprint 不再允许沿用它、或该平台下一次 Promote；替换某一平台的
  candidate 会使该平台所有旧 artifact-bound receipt stale，另一平台不受影响。同一 Release Exact Artifact（相同 workflow run/attempt/artifact id 与字节）
  原样重新 Promote 得到同一 candidate receipt；按其摘要绑定的人工观察日志因此仍然有效，exact-byte evidence 仍须
  每次 Promote 重验。

<a id="platform-build-input-fingerprint"></a>
### Platform Build Input Fingerprint

- **Definition**：某一平台（Windows x64 或 macOS arm64）能进入该平台发布物的全部 tracked 文件，加上产出该平台发布字节的构建与打包工具
  （打包 crate `tools/stickymd-package/`、该平台的发布 workflow 与它调用的脚本），在某个提交的 Git tree 上按排序计算的 SHA-256 内容身份。
  版本号与 `Cargo.lock` 按原样计入；排除表只列可证明不进入该平台发布物、也不产出其字节的路径，未分类的路径一律算作输入。验证工具
  `stickymd-smoke` 除其清单、`build.rs` 与平台输入分类器外不计入：它在构建来源上的运行只是自检，发布证据只认发布提交上的运行（`11` #platform-artifact-reuse）。
- **Authority**：`stickymd-smoke` 的平台输入分类表（含算法版本）与提交的 tree 内容；不读工作树。
- **Not equivalent to**：Qualification Module Fingerprint；macOS 账本的产品输入指纹（后者规范化版本号、包含构建身份、读工作树）；source commit。
- **Lifetime**：随提交存在；同一平台在两个提交上相同，是跨提交沿用该平台发布物的必要条件。

<a id="release-attachment-set"></a>
### Release Attachment Set

- **Definition**：一个 GitHub Release 获准附带的完整文件集合及各文件的 SHA-256。获准的集合只有一种：Windows x64 三件加 macOS arm64 三件，
  两个平台同版发布（USER 决定 2026-11-19）。
- **Authority**：TAG 起每个晋升 operation 都携带这一集合并据此核对候选；USER 的 DRAFT 授权固定它，PUBLISH 授权引用 DRAFT 已批准的同一组，
  晋升 workflow 逐文件比对名称与哈希。
- **Not equivalent to**：草稿上实际存在的文件（缺件、多件或残留的旧附件都使比对失败）；某一平台的 Release Exact Artifact。
- **Lifetime**：从 TAG 前提出、DRAFT 固定，到 PUBLISH 完成；任一文件变化即需新的授权。

### Source-bound Evidence

- **Definition**：只依赖 Source Freeze 的 fmt、Clippy、headless tests、portable-core、dependency-policy 等证据。
- **Authority**：与 Source Freeze identity 匹配的可重复命令或 CI receipt。
- **Not equivalent to**：最终 EXE/ZIP 的运行、性能、资源、桌面或人工验收证据。
- **Lifetime**：在 Source Freeze 不变且相应 harness contract 未改变时可复用。

### Artifact-bound Evidence

- **Definition**：直接证明 Promoted Candidate 精确 ZIP/EXE/SBOM 字节的 downloaded/package/checksum/SBOM、
  PE/native-runtime 与 portable-runtime 收据。
- **Authority**：统一 candidate resolver 返回的 canonical staged artifact 与包含其 hash 的 receipt。
- **Not equivalent to**：Local Preflight Build、source equivalence、功能模块成功记录或旧 candidate receipt。
- **Lifetime**：只绑定一个 Promoted Candidate；适用 artifact hash 变化立即 stale。

### Qualification Module Fingerprint

- **Definition**：某个稳定资格化模块的相关产品输入、共享依赖、harness、验收合同，以及适用时的
  toolchain/manifest/lock/exact-artifact hash，经排序和稳定 SHA-256 得到的内容身份。
- **Authority**：Rust Qualification Module Registry 声明输入集合，实际 tracked/worktree bytes 决定 hash。
- **Not equivalent to**：source commit、文件 mtime、最近 candidate、最近运行时间或整个仓库的无条件 hash。
- **Lifetime**：任一声明输入的 bytes 变化即产生新指纹；无法分类的 tracked path 触发保守失效。

### Last Successful Module Receipt

- **Definition**：每个资格化模块唯一保留的最近一次完整成功记录，包含模块指纹、成功来源 source/candidate、
  evidence class 与结果摘要。相同当前指纹可投影为 `REUSED PASS`。
- **Authority**：Rust smoke CLI 在模块完整 PASS 后执行的原子更新。
- **Not equivalent to**：最近一次尝试、失败/中止日志、partial receipt、旧指纹 PASS 或当前 candidate 本身。
- **Lifetime**：从一次成功写入到相同模块下一次成功原子替换；失败或中止不得覆盖。

### Target Environment Receipt

- **Definition**：USER 为当前 Promoted Candidate 声明的人工验收目标环境：`current` 与 `previous` 两个角色各自的
  Windows 11 功能版本、构建分支、获准完整构建号及其微软来源与选择日期、允许的 `EditionID` 与原生架构，并含随机
  上下文 ID。
- **Authority**：USER 的交互声明；Rust smoke CLI 只记录并严格校验，不联网推断。
- **Not equivalent to**：记录器所在机器的当前环境、readiness 所在机器、构建号大小排序、Insider 通道登记状态。
- **Lifetime**：绑定一个 candidate receipt 摘要；观察日志存在后不可修改，改目标即新上下文。

### Manual Observation Log

- **Definition**：当前 Promoted Candidate 的只追加人工观察记录，每条为某个人工项某个场景在某个目标环境角色上的
  `MANUAL_PASS` 或 `MANUAL_FAIL`，带稳定 ID、`base` 与采集的环境事实；观察者备注是其后追加的独立记录。逐项逐角色
  的状态由它归约得出。
- **Authority**：交互式人工记录器与严格导入的观察包；USER 是观察的来源。
- **Not equivalent to**：Last Successful Module Receipt、G5 截图、自动化推断、旧 commit 收据或跨候选复用。
- **Lifetime**：绑定 candidate receipt、目标环境收据与人工项注册表的摘要；任何一项变化或日志重建都开始新上下文。

### Qualification Module Registry

- **Definition**：测试模块 ID、runner、产品/共享/harness/contract 输入、依赖传播和 evidence class 的稳定注册表。
- **Authority**：`stickymd-smoke` 的受测试 registry；readiness 与 impacted planner 只能消费该注册表。
- **Not equivalent to**：按目录名猜测、Git commit 整体失效、运行时插件系统或人工临时跳过清单。
- **Lifetime**：verification tooling 生命周期；registry 变化会使受影响模块指纹变化。

### Resource Qualification Group

- **Definition**：Resources 的五个完整采样单位：source-preview、math、images、window、zoom。每组包含注册表规定的全部场景与采样协议。
- **Authority**：完整 Phase 14 Resources 入口产生的该组 last-success；readiness 核对五组覆盖与当前输入兼容性。
- **Not equivalent to**：选组诊断、单个 case、部分 cohort、aggregate 进度文件，或把共享样本算作两次独立测量。
- **Lifetime**：该组最后一次完整成功；后续组失败不覆盖它，相关输入变化使其失效。

---

## 架构层

### Interaction Shell

- **Definition**：第一层。窗口、视图呈现、输入捕获、托盘、控件、动画。唯一职责是转译 + 呈现。
- **Authority**：无业务权威；只表达用户动作与呈现状态。
- **Not equivalent to**：业务逻辑所在地；不得做保存决策、GC 判断、冲突决策。
- **Lifetime**：进程生命周期。

### Instruction Interface

- **Definition**：第二层。将 UI 动作转为 typed intent（EditText、Undo、SaveNow、Export、SetViewMode 等），校验合法性并映射为状态变化请求。
- **Authority**：intent 的合法性校验。
- **Not equivalent to**：执行者；它不直接改状态、不碰文件系统。
- **Lifetime**：随每个用户动作。

### Flow Coordination

- **Definition**：第三层。Save / Preview / Asset / Conflict / Recovery / WindowDock / Lifecycle 各 coordinator：负责顺序、依赖、失败路径与状态推进。
- **Authority**：流程编排决策；但不直接绕过 Execution Domain 操作资源。
- **Not equivalent to**：Execution Domain；coordinator 不接触磁盘/解析器等具体能力。
- **Lifetime**：进程生命周期。

### Execution Domain

- **Definition**：第四层。具体执行能力：Markdown 解析、数学排版、文本整形、光栅化、文件 I/O、原子替换、资产移动、剪贴板、文件监听、显示器查询、平台窗口适配、Shell 启动、配置序列化。
- **Authority**：执行结果的正确性；环境依赖一律通过 adapter 进入。
- **Not equivalent to**：决策者；它执行被请求的能力，不决定业务流程。
- **Lifetime**：按调用。

### Object Plane

- **Definition**：对象层（不是第五调用层）。系统实际操作的最小数据元对象的集合：`doc::text`、`preview::owned_ast`、`math::display_list`、`asset::managed_image`、`config::runtime`、`window::placement`、`file::note_md` 等。
- **Authority**：各对象的权威在 `docs/plan/04_runtime_state_model.md` 中逐一指定。
- **Not equivalent to**：一个调用层级；对象层被第四层操作、被第三层间接推进。
- **Lifetime**：按对象各自定义。

### Adapter

- **Definition**：外部环境依赖进入系统的兼容层/适配层（Win32、剪贴板、文件系统原子替换、显示器枚举等）。所有平台细节只能存在于 adapter 之后。
- **Authority**：平台行为的封装；核心逻辑不直接绑定环境细节。
- **Not equivalent to**：业务层；adapter 不含产品决策。
- **Lifetime**：进程生命周期。

---

<a id="shared-implementation-terms"></a>
## 共享实现与平台

### Shared Application

- **Definition**：`stickymd-app` crate。持有 typed intent、应用会话、保存/预览/冲突/恢复/资产/生命周期/窗口状态协调、配置状态、能力接口定义与可共享的执行逻辑；三端共用。
- **Authority**：`docs/plan/03_system_architecture.md#shared-crates`。
- **Not equivalent to**：`stickymd-core`（只持有领域模型与纯计算）；平台宿主；某个平台的可执行程序。
- **Lifetime**：随源码存在；Phase 15 A 阶段建立。

### Shared Desktop

- **Definition**：`stickymd-desktop` crate。持有通用工具栏、Search 控件、选择与滚动交互、窗口事件翻译、Source/Preview/Split 呈现与软件帧缓冲接线；属于 Interaction Shell 的共享部分。
- **Authority**：`docs/plan/03_system_architecture.md#shared-crates`。
- **Not equivalent to**：文档权威或业务裁决者；平台原生 adapter。
- **Lifetime**：随源码存在；Phase 15 C 阶段建立。

### Platform Host

- **Definition**：某个平台的可执行程序 crate（当前只有 `apps/stickymd-win`）：启动接线、原生能力 adapter、资源与 manifest、平台验证探针接入。
- **Authority**：`docs/plan/03_system_architecture.md#shared-crates` 与该平台的壳层章节（Windows 为 `09`）。
- **Not equivalent to**：业务规则的所有者；共享 crate 的反向依赖目标。
- **Lifetime**：随该平台交付形态存在；非 Windows 宿主须另行批准后才建立。

### Capability Port

- **Definition**：Shared Application 定义、Platform Host 实现并注入的能力接口（存储、资产、剪贴板、窗口与显示器、宿主与单实例等），按当前业务需要划分，不是包罗所有系统调用的大接口。
- **Authority**：Shared Application 的接口定义；语义由对应 plan 章节持有。
- **Not equivalent to**：一次请求已经成功；平台声明支持某能力。
- **Lifetime**：随接口定义存在；签名在实现阶段冻结。

### Execution Receipt

- **Definition**：Capability Port 执行一次请求后上报的结果：成功、执行失败、暂时不可用或 `Unsupported`，并携带足以判定是否过期的身份（generation、request/transaction/operation id、配置 revision 或请求时的 Durable Fingerprint）。
- **Authority**：发出请求的 coordinator 依身份裁决是否接受；身份要求及其豁免（不提交任何状态的回执）按 `04` Generation 规则 6。
- **Not equivalent to**：状态已提交；平台事件或 hint。
- **Lifetime**：从执行完成到被裁决（接受或丢弃）。

---

## 治理

### Acceptance Ladder（验收阶梯）

- **Definition**：选择验收方式的优先顺序，适用于每张验收表的每一行（必要时拆为子项）：程序断言、agent 自行操作、agent 判定截图、程序截图交 USER、程序录屏交 USER、USER 亲手验收。用第一个可行的级别；可行指它的检查能拒绝事先准备的坏样本。Phase 16 验收表以 `Automated`、`Agent`、`Review`、`Manual` 四种 Mode 表达六级；其他验收表沿用各自的 Mode，这一顺序只决定自动化做到哪一步。
- **Authority**：`11` 验收矩阵节（全部验收表，USER 2026-11-20 推广）与 Phase 16 节（判定细则）；各行改 Mode 按行经 USER 批准。
- **Not equivalent to**：资格化 suite 的 exact-candidate 规则；正式人工矩阵的收据与就绪规则（两者不因这一顺序改变）。
- **Lifetime**：长期；新增、复审或重新确认验收行时都按它审视。

### Agent Judgement（agent 判定）

- **Definition**：两名互相独立的 agent 依同一身份下同一次运行的证据，对 `Agent` 行的每个子项给出的 PASS、FAIL 或 NOT_TESTED。两者不一致的子项升级给 USER；每个子项都由两名 agent 判 PASS 或由 USER 的 Review 收据判 PASS 时，行状态为 `AGENT PASS`。
- **Authority**：`11` Phase 16 节的判定规则；USER 可撤销。
- **Not equivalent to**：USER 收据；单一 agent 的意见；产品自测。
- **Lifetime**：绑定产品输入指纹、驱动、镜像、系统、判定标准版本、对照与判定者策略，任一项改变即失效；USER 撤销后不再复用。

### Architecture Change

- **Definition**：对主骨架、核心边界、核心对象关系、主能力轴或关键接口结构的修改。必须先提交分析报告并获 USER 批准。
- **Authority**：USER 批准 + `docs/plan` 落盘。
- **Not equivalent to**：模块内实现迭代（允许）；接口签名小改（视影响判定）。
- **Lifetime**：审批通过后成为新契约。

### Implementation Drift

- **Definition**：代码与 plan 契约不一致的状态。默认判定为代码的问题，而非修改 plan 迁就代码。
- **Authority**：`docs/plan` 为准。
- **Not equivalent to**：plan 被证伪（后者需要报告 + USER 批准纠偏）。
- **Lifetime**：发现后应立即在下一次变更中收敛。

---

## 重点防漂移声明

以下等式**永不成立**，任何文档与代码都不得隐含它们：

```text
Preview != Document
磁盘文件 != 运行时工作状态（运行期间 DocumentState 才是权威）
images/ 目录内容 != 资产权威（权威是 DocumentState 的引用状态 + 可证明的所有权）
UI 状态 != 业务权威（UI 只是呈现与转译）
```
