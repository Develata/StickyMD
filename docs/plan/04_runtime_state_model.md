# 04_runtime_state_model.md - 运行时状态与权威模型

## Metadata

- `Layer`: Architecture
- `Status`: Approved Contract
- `Version`: 0.3.2
- `Last Review`: 2026-12-22
- `Scope`: 运行时状态结构、所有权与修改权、authority 划分、generation 语义、核心 invariant

---

## Purpose

定义 StickyMD 运行时所有状态的概念结构、谁拥有谁、谁能修改谁、
runtime authority 与 durable projection 的关系，以及 generation 语义。
使用 Rust-like 伪类型描述；**不是代码契约，不得据此直接生成实现**。

---

## Boundary

- 本章定义状态模型，不定义 UI 控件树、线程模型或具体库调用。
- 状态之间的流程编排见 `03_system_architecture.md` 调用链。
- 每个状态的失败路径细节见对应能力章节（05–09）。

---

## Owned Objects

`doc::text`、`doc::generation`、`preview::owned_ast`、`preview::render_tree`、
`math::display_list`、`asset::managed_image`、`asset::trash_entry`、
`config::runtime`、`window::placement`（权威与投影见下表）。

---

## Inputs

经 Instruction Interface 验证的 typed intent、启动载入/外部 reconcile 输入、带 generation
的后台 capability result。

## Outputs

原子提交后的 state delta、immutable snapshot、保存/预览/资产调度所需的 generation token，
以及 typed failure。

## State Changes

每类状态只能由所有权矩阵指定的 coordinator 或领域 mutation gateway 修改；失败必须保持
相关 authority 原子不变。后台结果在提交前必须经过 generation 或事务状态校验。

---

## AppState 总览

```rust
// 伪类型：概念结构
struct AppState {
    lifecycle:   LifecycleState,
    visibility:  VisibilityState,
    docking:     DockState,
    view_mode:   ViewMode,          // Source | Split | Preview
    document:    DocumentState,
    preview:     PreviewState,
    save:        SaveState,
    conflict:    ConflictState,
    recovery:    RecoveryState,
    assets:      AssetState,
    ime:         ImeState,
    config:      ConfigState,
    window:      WindowState,
    export:      ExportState,       // Phase 17 起作为具名事实
    notice:      NoticeState,       // Phase 17，见 #notice-state
}
```

---

## 所有权与修改权矩阵

| 状态 | 拥有者 | 谁能修改 | 谁不能修改 |
| --- | --- | --- | --- |
| DocumentState | 编辑核心（经 Instruction Interface → Flow Coordination） | 仅 edit intent、undo/redo、reconcile/recovery 流程 | Shell、Preview、Execution Domain 后台任务、外部文件事件 |
| PreviewState | PreviewCoordinator | 仅预览调度流程（提交经 generation 校验） | 用户输入直接修改、Preview 自身 |
| SaveState | SaveCoordinator | 仅保存调度与落盘回执 | Shell、Preview |
| ConflictState | ConflictCoordinator | 仅冲突检测与用户选择执行 | 保存流程（冲突期间 autosave 暂停） |
| RecoveryState | RecoveryCoordinator | 仅启动恢复流程与用户选择 | 运行期任何流程 |
| AssetState | AssetCoordinator | 仅资产事务（含 undo/redo 副作用） | Shell、Preview、GC 之外的任何直接文件操作 |
| WindowState / DockState | WindowDockCoordinator + LifecycleCoordinator | 仅窗口/dock 流程 | 编辑与保存流程 |
| ImeState | 编辑器后端（经 Shell 事件） | 仅 IME 事件处理 | 保存、预览流程 |
| ConfigState | 配置管理（经 Set* intent） | 仅 SetTheme/SetOpacity/SetAlwaysOnTop 等 intent 与启动载入 | 后台任务 |
| ExportState（Phase 17） | 导出流程（Shared Application） | 仅导出提交与导出回执 | Shell、Preview |
| NoticeState（Phase 17） | 提示流程（Shared Application） | 仅提示效果、到期回执与标记点击；派生层只由下文所列状态派生 | Shell（只读绘制）、Preview、后台任务 |

---

<a id="documentstate"></a>
## DocumentState

```rust
struct DocumentState {
    text: StringTextStore,              // 内部 trait TextStore；v1 用 String
    generation: u64,
    saved_generation: u64,
    base_disk_hash: Option<Hash32>,
    dirty: bool,                        // derived: generation != saved_generation；非独立权威
    line_ending: LineEnding,            // CRLF | LF（保存时转换）
    undo: UndoManager,                  // max 256 entries 或 4 MiB
    managed_ref_counts: Map<ManagedAssetName, usize>,
}

trait TextStore {
    fn as_str(&self) -> &str;
    fn apply(&mut self, delta: &TextDelta) -> Result<(), EditError>;
    fn len_bytes(&self) -> usize;
}
```

- 内部文本统一为 **UTF-8 + `\n`**；保存时转换为记录的换行风格。
- `TextDelta.range` 必须落在 UTF-8 char boundary。
- 一次 IME commit / 一次图片粘贴 = 一个 delta。
- v1 使用 String 存储；若 1 MiB 性能 gate 不达标，可在不改上层 API 的前提下替换为 rope。**禁止在基准测试前提前引入 rope。**

### Mutation gateway

- UI 只能提交 expected generation、range、inserted text 与 cursor/edit metadata；
  `deleted` 必须由 DocumentState 从 canonical text 派生。
- 不公开 mutable text 引用；edit / undo / redo / reconcile / recovery replacement 是唯一 mutation gateway。
- stale expected generation、range 错误与 history apply 错误均 fail closed，且不产生部分 mutation。

<a id="document-snapshot"></a>
### Document Snapshot

`doc::snapshot` 是 `Arc<str> + generation + line ending` 的 immutable projection，供 worker
使用；它不是 authority，也不得持有 `&mut DocumentState`。

### Runtime authority

程序运行期间，DocumentState 是文档内容的**唯一权威**。
磁盘 `note.md` 是其 durable projection；外部磁盘变化是 External File Fact，
必须经 reconcile/conflict 流程才能进入 DocumentState。

---

## PreviewState

```rust
enum PreviewState {
    Empty,
    Clean     { generation: u64, document: Arc<LaidOutDocument> },
    Dirty     { generation: u64 },
    Scheduled { generation: u64, deadline: Instant },
    Rendering { generation: u64 },
    Failed    { generation: u64, error: PreviewError },
}
```

- Preview 永远是 DocumentState snapshot 的派生 projection，不得反写 source。
- `result.generation != document.generation` → 结果立即丢弃。

<a id="preview-view-session"></a>
### Preview view session

块内横向偏移归现有 Editor Session / Preview 交互流程管理，只是视图状态，不属于
DocumentState 或 Durable Config。偏移按当前 generation 的 block identity 索引；
文档、布局宽度或有效字号变化后清理/校验。提交给 worker 的偏移快照不可变，返回帧必须
同时匹配 generation 与完整 viewport（含横向偏移）。滚动不改变文本、undo 或保存状态。
Render crate 只暴露语义目标与可滚动范围，Shell 不取得内部布局的修改权。

## SaveState

```rust
enum SaveState {
    Clean     { hash: Hash32 },
    Dirty     { generation: u64 },
    Scheduled { generation: u64, deadline: Instant },
    Saving    { generation: u64 },
    Conflict  { .. },                 // 与 ConflictState 联动
    Failed    { error: SaveError },
}
```

- `saved_generation` 只更新到实际落盘的 generation。
- 保存失败不静默：必须进入 Failed 并呈现给用户，内存文本保留。
- Phase 17：SaveState 另带一个与上面枚举正交的事实 `unresolved_failure: Option<SaveError>`：
  - 任何一次保存失败都会设置它，持久化工作线程停止（`WorkerUnavailable`）也算；
  - 只有之后某次保存成功才清除它；重试期间进入 `Scheduled` 或 `Saving` 不清除。
  - 它是 #notice-state 中保存故障的唯一权威；
  - `09` 的“退出已取消：保存失败”窗口状态与标题函数不变，不另立“保存失败”权威。

<a id="conflict-state"></a>

## ConflictState

```rust
enum ConflictState {
    None,
    Open(FileConflict),          // 等待用户选择
    KeepingLocal(FileConflict),  // 已选择“保留本地”，写入尚未回执
}
```

- `FileConflict` 记录外部一侧的状态（可读文本、非合法 UTF-8、过大、缺失）。选择是冲突自身的状态，因此没有冲突时
  不可能留有选择（USER 批准 2026-12-25）。
- 状态不为 `None` 时 autosave 暂停。再次观察到同一版本时选择保留；观察到另一版本、写入结束而冲突未解除、或持久化
  工作线程停止时，回到 `Open`。

- 用户选择“载入外部”：丢弃未保存 buffer、载入、清空 undo、更新 hash、reconcile assets。
- 用户选择“保留本地”：原子覆盖选择时所见的那个外部版本、更新 hash、保留 undo、恢复 autosave；文件或冲突已换成另一版本时
  选择结束，重新给出选项（`05` external-change-conflict，USER 批准 2026-12-25）。
- 冲突期间允许继续输入，但 autosave 暂停。
- Phase 17：用户已选择、选择尚在执行（“保留本地”的写入尚未回执）时，冲突仍未解除（`05` external-change-conflict）。
  这一“已选择、执行中”的事实就是 `KeepingLocal`，供 #notice-state 区分“待决定”与“进行中”。

## RecoveryState

```rust
enum RecoveryState {
    None,
    Candidate { temp_content_valid: bool, temp_newer: bool },
}
```

- 用户选择前：不覆盖任何文件、暂停 autosave、内存只保留最小必要数据。
- Phase 17：`Candidate` 另带 `operation: Option<RecoveryOperation>`，表示用户已选择、恢复正在执行。
  恢复完成或失败时 `operation` 回到 `None`，candidate 何时清除不变。

<a id="notice-state"></a>
## NoticeState（Phase 17，USER 批准 2026-11-14）

Phase 17 M1 起，用户可见提示由本节定义，取代原先的单一诊断文字。依据见
[提议报告](../report/2026-11-14-copy-semantics-rail-notices.md)，呈现与时长见 `09` #notices。

```rust
// 伪类型
enum ExportState { Idle, InFlight }

struct NoticeState {
    timed: Vec<TimedNotice>,              // 定时提示栈，栈顶显示；最多 8 条，超出时丢弃最旧的
}

struct TimedNotice {
    id:       NoticeId,                   // 单调递增；到期回执按 id 校验
    class:    TimedClass,                 // Success | Reminder | Important | FaultDisplay
    text:     Option<String>,             // FaultDisplay 为 None：文字在呈现时取自 SaveState.unresolved_failure
    deadline: Instant,                    // 来自注入时钟；按墙钟计，被遮挡时不暂停
}
```

### 规则

- **两层叠放。** 定时提示栈的栈顶显示在上，派生层在下；栈空时露出派生层当时的提示。
- **派生层不存储，由权威状态派生。** 优先级从高到低：
  1. **待决定：**
     - `ConflictState` 为 `Open`；
     - 或者 `RecoveryState` 为 `Candidate`，且 `operation` 为 `None`。

     按可用选项给出按钮；只有一个选项时，只给一个按钮。
  2. **进行中：**
     - 恢复执行中（`operation` 为 `Some`）；
     - “保留本地”写入进行中（`ConflictState` 为 `KeepingLocal`）；
     - 手动保存进行中；
     - 图片准备中（`AssetState`）；
     - `ExportState::InFlight`。

     同时成立时，按上列顺序取第一个。例行自动保存不派生进度。
- **入栈：**
  - **失败与拒绝不丢弃。** 新的 `Reminder`、`Important`、`FaultDisplay` 总是压到栈顶并立即显示。
  - **成功按条件显示。** 新的 `Success` 只在两种情况下显示：
    - 栈为空，压入；
    - 栈顶是 `Success`，替换它。

    其他情况丢弃，所以成功不盖住正在显示的失败（`07` 复制反馈规则）。成功可以暂时盖住派生层，到期后派生层自动回来。
- **到期。**
  - 只有 id 与栈顶一致的到期回执才弹出栈顶，其余到期回执忽略。
  - 弹出后，丢弃栈中已过期限的条目（期限按墙钟计），显示下一条仍在期限内的提示；栈空则露出派生层。
  - 被盖住的失败不会丢失，只会因被遮挡而少显示一段时间。
- **持久化工作线程停止。** 它终结所有尚未回执的持久化操作：`KeepingLocal` 回到 `Open`，恢复的 `operation` 与手动保存进行中都被清除。
  - 冲突、恢复候选与内存文本保持不变，派生层因此回到待决定；
  - 之后选择需要持久化的选项时，立即得到重要提醒“持久化不可用”。
- **保存故障。** 权威是 `SaveState.unresolved_failure`。
  - **故障展示：** 以下三种情况各开始一段新的 `FaultDisplay`（新 id，30 s）：
    - `unresolved_failure` 从 `None` 变为 `Some`；
    - 故障原因改变；
    - 用户点击工具栏标记。
  - “故障原因改变”按种类判断，不比较提示文字。
    - 种类只取现有端口的粗分类（`StorageFailure` 的 `Failed`、`Unavailable`、`Unsupported`），外加 `WorkerUnavailable`；更细的原因只在文字里。
    - 例：两次 `Failed`（如先是建目录失败、再是发布失败）不重新开始展示；从 `Failed` 变成 `WorkerUnavailable` 则重新开始。
  - **故障解除。** 保存成功回执清除 `unresolved_failure` 时，同一步从栈中移除所有 `FaultDisplay`，保留其余条目，再处理这次的成功提示（只限手动保存）。
    旧的到期回执照常按 id 忽略。
- **待决定的按钮。** 派生层有待决定时，无论上方是哪一类定时提示，提示条都保留它的按钮，F6/F7 照常可用。
  所以“保留本地”写入失败时，故障原因与冲突选择同时可见。
  - **标记：** `unresolved_failure` 为 `Some` 时始终显示工具栏标记，直到之后某次保存成功。
- **Shell 只读：** 它绘制当前提示、按钮与标记，并把到期与点击作为输入交回；它不决定类别、时长或优先级。

## AssetState

```rust
struct AssetState {
    managed_ref_counts: Map<ManagedAssetName, usize>,  // 镜像自 DocumentState 扫描
    trash: Set<ManagedAssetName>,
    pending_ops: Queue<AssetOp>,   // 单 I/O 串行；带 transaction_id / generation / expected_state
}
```

- 引用计数真相来自对 authoritative DocumentState 文本的保守扫描
  （managed 文件名 literal 存在即视为引用，宁保留不误删）。
- AssetEffect：`MoveToTrash` / `RestoreFromTrash` / `CreateManaged`，与文本同属一个 UndoEntry。

## WindowState / DockState

```rust
struct WindowState {
    placement: WindowPlacement,   // DIP size + monitor identity + ratio
    opacity: u8,                  // 40–100
    always_on_top: bool,
}

enum VisibilityState {
    HiddenToTray,
    Floating,
    DockedExpanded(DockEdge),
    DockedCollapsed(DockEdge),
    Animating { from, to, end, final_state },
}

struct DockState {
    edge: Option<DockEdge>,       // Left | Right | Top（无 Bottom）
    monitor_id: Option<MonitorId>,
    offset_ratio: f32,
    manually_hidden: bool,
    hover_revealed: bool,
    focus_guard: bool,            // 键盘焦点 / IME composition 期间为真
}
```

- 收起优先级：`Quit > ManualHide/Esc > ActiveDrag > Focused/IME composing > Conflict/Recovery 交互 > Auto-hide timers > Hover reveal`。
  这里的 Esc 指已送达窗口的收起 intent；原始按键先按 `09_windows_shell.md` 的 Esc 顺序由透明度弹层、IME composition、
  Search 或 Preview 选区消费，未被消费时才成为该 intent。
- 焦点或 IME composition 期间：**禁止自动收起**；鼠标临时离开不触发收起。

<a id="window-action-receipts"></a>
### 窗口动作的请求、回执与提交

显示、隐藏、置顶与定位分三步：coordinator 发出请求 → 平台执行并上报 Execution Receipt → coordinator 依回执提交。
`VisibilityState` 与依赖它的效果（如隐藏后释放缓存）只在成功回执后推进；执行失败、暂时不可用或 `Unsupported` 时
保持或恢复原状态，并经诊断上报。动画中的中间态不算已提交。例：隐藏请求被平台拒绝时不得进入 `HiddenToTray`，
也不得释放隐藏缓存。隐藏后的恢复入口：Windows 沿用 `09` 现有的托盘生命周期、主窗口可达性与托盘创建失败合同；
其他平台的恢复入口与降级行为在建立对应宿主时另行批准。

回执只证明明确列出的后置条件；显示回执不等同于获得焦点、未被遮挡或完成定位。请求目标与已确认状态须区分，失败或无法确认时不得提交
成功状态及其依赖效果。

显示回执的后置条件：读回窗口可见且未最小化。已知不符的读回是执行失败，无法读回是 `Unsupported`，两者都不提交显示状态、不恢复输入
与 Preview。它不证明获得焦点（只由真实焦点事件证明）、未被遮挡或位置（见下文定位）。

动画中间帧属于呈现请求，不逐帧提交稳定状态。每个未被更新请求取代的逻辑定位动作，须在最终目标被确认、执行失败或确认超时后完成一次
终结裁决；非动画定位适用同一规则。更新请求使旧动作身份失效，迟到回执不得提交。稳定 placement 的持久化只能依据已接受的最终几何。
显示、隐藏、焦点与置顶的请求都有回执期限：动作在 tick 处理其期限时到期，此时按失败处理、身份作废，其失败处理照常执行；在该次 tick 之前到达的回执仍被接受（不比较回执时间与期限：同步调用可能本身就耗时较长），之后到达的被忽略；同目标可再次申请，所以等待总会结束（现有宿主在同一次派发内答复，这条路径为不同步答复的宿主而设）。
定位确认比较观察矩形与目标矩形的 x、y、宽、高，以 `abs_diff <= PLACEMENT_TOLERANCE_PX + 网格 - 1` 判定；当前 `PLACEMENT_TOLERANCE_PX` 取值来自单屏实测（原生 100%），混合 DPI 未测（P15-D10），取值可能变更。网格是宿主随观察一起报告的外框网格（物理像素，至少为 1）：宿主只能把窗口放在这个网格上时，少于一格的偏差不是未到达。Windows 能放在任意物理像素上，网格为 1，判定与此前相同；macOS 的 AppKit 只把窗口原点放在整数点上，网格为一点所占的单位数，即 2（`09` #macos-adapter-mapping 的统一坐标；USER 2026-11-27 选方案 A，[分析报告](../report/2026-11-27-macos-placement-grid.md)：缩放为 2 时，奇数物理像素的目标读回差 1 像素，在 0 容差下每次都判失败）。

## ImeState

```rust
enum ImeState {
    Disabled,
    Enabled,
    Preediting { text: String, selection: Option<Range<usize>>, anchor: CursorSnapshot },
}
```

- preedit 不写入规范文档、不触发 autosave、不进 undo、不触发资产 reconcile。
- commit 一次性产生 TextDelta；cancel 后文档保持不变。

## ConfigState

```rust
struct ConfigState {
    version: u32,             // = 1
    theme: ThemeMode,         // light | system | dark，默认 system
    opacity: u8,              // 40–100，默认 96
    content_zoom_percent: u16,// 50–300，默认 100；仅缩放内容投影
    split_scroll_sync: bool,  // 默认 true；仅控制 Split 语义滚动同步
    always_on_top: bool,
    view_mode: ViewMode,
    window: WindowConfig,     // width/height_dip、monitor_id、dock_edge、ratios
}
```

- 运行时 ConfigState 是配置权威；`config.toml` 是 durable projection。
- Content Zoom 不属于 DocumentState、WindowState 或任一 projection；其提交不推进 Document generation，
  不触发 Markdown 重新解析，也不缩放窗口 Shell/控件/边框。
- Split Scroll Sync 只是一项 Runtime Config 偏好；切换它不改变 Document generation、两侧已保存
  scroll position 或 Preview generation，也不把任一 projection 提升为 authority。
- 只在明确提交点写盘（原子替换）；未知字段忽略，缺字段用默认值；损坏则改名保留并以默认启动。

---

<a id="generation"></a>
## Generation Semantics（统一规则）

1. 每次 canonical 文本修改（edit / undo / redo / external reload / recovery replacement）
   使用 checked increment；溢出 fail closed，不允许 wrapping。
2. selection/caret、IME preedit、预览刷新、主题、窗口变化与 persisted acknowledgement
   不递增 generation。
3. 所有后台任务（preview、保存、资产扫描）接收带 generation 的快照。
4. 任务结果携带来源 generation；提交前必须校验 `result.generation == 当前 generation`
   （保存例外：允许合并保存最新 generation，但 saved_generation 只推进到实际落盘版本）。
5. 不匹配 → 结果直接丢弃，不产生任何副作用。
6. 不以文档快照为输入的执行回执携带与其语义对应的身份，同样在提交前校验：资产任务用 request/transaction id 加 generation，
   配置用 revision，恢复操作用 operation id，外部文件观察用请求时的 Durable Fingerprint（已知指纹此后变化即作废并重新
   观察，不按文档 generation 判定，以免输入期间漏检外部修改）。窗口动作回执见上文窗口动作节。不提交任何状态的回执
   （成功无副作用、失败只报告持久事实）可以不带身份，但须在代码中说明理由；其排队中的副作用若会被更新的请求取代，
   由更新的请求撤销。

---

<a id="core-invariants"></a>
## 核心 Invariant

以下不变量在任何实现中必须恒成立：

```text
1.  Preview never becomes document authority.
2.  External disk change never mutates DocumentState without reconciliation.
3.  Managed asset GC never deletes a user asset.
4.  Stale preview generation never commits.
5.  Autosave cannot overwrite unresolved external conflict.
6.  IME preedit is not canonical document text.
7.  saved_generation never exceeds the generation actually persisted.
8.  No file write path exists outside atomic replace.
9.  No background task may hold a mutable reference to DocumentState.
10. window::placement 恢复后窗口必须完全位于至少一个可见工作区内。
```

---

## Failure Paths

- delta apply 失败（非 char boundary 等）：状态回滚，输入被拒绝并可见。
- 保存失败：SaveState::Failed，用户可见错误，内存文本不丢。
- 后台任务超限或返回失败：结果丢弃，主流程不受影响（保护性限制见各能力章节）。
- 任何线程 panic：Release 用 `panic = abort`，整个进程立即结束，先写 `crash.log`（`05` #crash-record）。已保存的正文不受影响。
- 配置解析失败：默认配置启动，损坏文件改名保留。

## Configuration

见 ConfigState 定义；持久化细节见 `05_document_persistence.md`。

## Lifecycle

- 启动：解析 canonical Program Directory → 判定 Note Root（macOS，`05` #note-root）→ 在 Note Root 上建立单实例 →
  Writable check → 载入 config → 载入 note.md / recovery → asset reconciliation → 窗口与托盘。
  第二实例在 durable bootstrap 前退出（macOS 安装版加锁前的空目录例外见 `05` #startup-sequence）。
- 退出：立即保存 → 等待资产事务 → 安全 GC → 保存配置 → 释放 mutex → 清理临时文件。

## Extension / Replacement Points

TextStore（String → rope）、EditorBackend（cosmic → RichEdit fallback，见 07）。

## Performance Critical Paths

按键 delta apply；generation 校验开销必须为 O(1)。

## Verification

- invariant 1–10 每一条都必须有对应单元测试或验收案例（见 coverage matrix）。
- property test：任意 Unicode delta 不破坏 UTF-8；undo/redo roundtrip。

## Non-Goals

- 不定义多文档状态。
- 不定义持久化 undo。
- 不定义协同/同步状态。
