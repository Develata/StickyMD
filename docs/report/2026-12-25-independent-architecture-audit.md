# 独立架构与代码审计（2026-12-25）

- **基线：** `main` 的 `214f821`。只读审计；复现代码写在仓库外的副本里，仓库中只新增本报告。
- **性质：** 时间性证据，不是契约。凡涉及 `docs/plan`、验收行 Mode 或状态类型形状的建议，都需要 USER 批准。
- **证据分级：** 「复现」= 在副本中写测试并看到失败；「读码」= 确认了机制，未运行；「未验证」= 只有线索。

## 结论

1. **产品架构是健康的，不需要重写。** 四层划分、Capability Port、带 generation 的后台结果、原子保存，经审查都成立。应做的是删除冗余表示，而不是增加抽象。
2. **有两个应优先修的产品缺陷，都已复现：** “保留本地”状态泄漏后会静默覆盖外部修改；源码视图遇到少见的段落分隔符（如 U+2029）会定位错行，继续编辑可能直接崩溃。
3. **复杂度集中在验证工具，不在产品。** 非测试代码：工具约 7.9 万行，产品约 5.5 万行。换来的复用很少：按仓库的选测规则推算，2026-11-05 以来 66 个主线提交中有 56 个会触发全量 CI（用脚本复刻规则得出，不是 CI 记录）；Windows 资格化账本在 0.2.0 与 0.3.0 都没有复用到任何模块，不过两版之间本来就改了约 160 个产品文件。
4. **CI 最便宜的提速不是加并发，而是去掉重复。** 完整的 Windows CI 把同一项冷编译检查做三遍，每遍约 105 秒，其中两遍可以去掉而不改合同。

## 一、产品缺陷

### P1

**1. “保留本地”在冲突消失后仍然生效，之后会静默覆盖外部修改。**（新发现，协调层复现）

- **位置：** `crates/stickymd-app/src/flow/persistence.rs:245` 的 `clear_conflict` 不清除 `keep_local_in_progress`；消费处在 `flow/note_io/save.rs:153-181` 与 `flow/note_io/receipts.rs`。
- **顺序：** 普通保存进行中，用户选“保留本地” → 保存回执说文件已被删除 → 冲突清除并重建文件 → 标志留下 → 下一次保存遇到真正的外部修改时，直接提交 `ForceOverwrite`，不询问。
- **复现输出：** 冲突清除后 `keep_local=true conflict=false`；随后外部内容为 `someone else's text` 时，提交的模式是 `ForceOverwrite`。
- **范围：** 真实触发需要窄时序，没有在运行的程序里复现。之后若有一次保存失败且没有未决冲突，标志会被清掉。
- **修复：** 普通保存的回执处理完后，若冲突已不存在，就结束“保留本地”，因为排队中的覆盖写入此时已被丢弃。在副本中试过：附录的测试不再覆盖，`stickymd-app` 其余测试全部通过。不要在 `clear_conflict` 里一律清除：覆盖写入已在执行时，其他观察也会清冲突，那次操作仍须等到自己的回执。

**2. 源码视图对“一行”有两种定义。**（新发现，三种后果都已复现）

- **位置：** `crates/stickymd-render/src/source/projection.rs`。`line_starts`（:538）与编辑路径只按 `\n` 切行；整篇重建用 `set_rich_text`（:573），文本含非 ASCII 字符，或含 U+001C–U+001E 等控制字符时，cosmic-text 按全部 Unicode 段落分隔符切行（U+2029、U+0085、孤立 `\r` 等）。
- **后果一，定位错误：** 文本 `中<U+2029>b\ncd` 得到 3 个缓冲行，但只有 2 个行首；点第二行得到第三行的位置。之后的选区与编辑会落在错误的地方。
- **后果二，普通编辑崩溃：** 笔记内容为 `a<U+2029>éé\nxx` 时，在两个 `x` 之间输入一个字母，程序按错误的行切片，落在 `é` 的字节中间而 panic（`projection.rs:232`）。中文同为多字节字符，机制相同。
- **后果三，右到左文字崩溃：** 在 `x` 后粘贴 `a<U+2029>אב`，编辑路径把它当一行，触发 cosmic-text 0.19 的 `assert_eq!(line_rtl, rtl)`（`shape.rs:1359`）。
- **代价：** Release 是 `panic = "abort"`，尚未自动保存的内容会丢失。
- **范围：** 需要文本含这些字符，多来自从网页或办公软件粘贴的内容（推断）。Preview 不受影响。
- **修复：** 见 3.1。

### P2

| # | 缺陷 | 位置 | 证据 |
| --- | --- | --- | --- |
| 3 | Preview 折行段落里，点击公式偶尔落到相邻文字。行内的框先按精确的顶边排序，两种求和顺序差一个舍入单位就会乱序，随后却按 x 二分查找。扫描 4 种缩放：800 个公式点错 14 个，1,052 行中 153 行乱序 | `crates/stickymd-render/src/preview/selection.rs:224-229,379` | 复现；在副本中按 3.2 修正后，同一扫描 0 个点错、0 行乱序 |
| 4 | 相对链接不解码百分号，目标写作 `my%20file.pdf` 的链接打不开；`#片段` 也没有处理。图片走了解码，链接没有。只有片段的链接（`#一节`）须单独规定，直接去掉片段会打开便签目录 | 两个宿主的 `shell.rs` 中 `LinkKind::Relative` 分支 | 读码 |
| 5 | 换行归一化做了两次，`a\r\r\nb` 载入后变成 `a\nb`，用户的孤立 `\r` 丢失，与 `docs/plan/05:209`“保留为普通字符”相反 | `crates/stickymd-core/src/persistence.rs:41` 与 `document.rs:45,324,346` | 归一化两次的结果已复现；启动载入经 `flow/note_startup.rs:155` 走这条路径（读码） |
| 6 | 公式按钮把整篇文档记为一次编辑。1 MiB 时占 4 MiB 撤销预算的约一半，会挤掉旧记录；约 2 MiB 以上清空全部撤销历史 | `crates/stickymd-app/src/flow/editor.rs:474` | 读码 |
| 7 | Windows 上枚举显示器时，任一设备查询失败就把全部显示器的稳定标识退回 GDI 名称，便签可能被移到主屏。应只让失败的那一个退回 | `apps/stickymd-win/src/host/monitor_source.rs:21`、`platform/windows/monitor.rs:69-86` | 读码，触发频率未知 |
| 8 | macOS 每次保存都换成一个新文件，创建权限为 0644，用户设的 600 权限、访达标签与创建时间丢失；`docs/plan/05` 已接受的三项弱保证不含这一条 | `apps/stickymd-mac/src/persistence/storage.rs:337`、`crates/stickymd-posix/src/file.rs` | 读码 |
| 9 | 退出可能一直等待：等的是资产同步的确切编号，而信箱只保留最新请求，旧编号可能永远没有回执。不能简单改成 `>=`：取代它的可能只是普通核对，没有授权最终清理。应在被取代时明确重提清理，或报告已推迟。此时便签已保存；macOS 的系统终止路径另有时限 | `crates/stickymd-app/src/flow/asset_io.rs:229`、`execution/io_worker.rs:93` | 读码，时序未复现 |
| 10 | Windows 注销或关机时没有“尽力保存”：宿主与 winit 都不处理 `WM_QUERYENDSESSION`。平时可能丢 650 ms 防抖内的输入；有未决冲突或保存失败时可能丢更多。Phase 08 规格要求不阻止关机，所以只应补一次限时保存，不应拦截 | `docs/plan/09:213` 只写了 macOS；`docs/phases/2026-08-21-phase-08-windows-desktop-shell.md` 第 41 节 | 读码，**须在 Windows 上确认** |
| 11 | Windows 打开相对链接时传给 `ShellExecuteW` 的是 `\\?\` 前缀路径，可能不被接受 | `apps/stickymd-win/src/platform/windows/shell.rs:33` | **未验证** |

### P3（择机处理）

- 隐藏窗口遇到未决冲突时，输入会停用到冲突解决为止（`crates/stickymd-app/src/flow/window/lifecycle.rs:257-301`）。
- 编辑超过 16 MiB 后不再能自动保存；应在越界的那次编辑处拒绝。
- `docs/plan/04:434` 说后台 panic 不影响主流程，与 Release 的 `panic = "abort"` 矛盾；`docs/plan/05:100` 写的 `crash.log` 没有找到实现。
- 导出失败会留下已写出的资源文件夹；唤醒 socket 绑定失败会阻止启动；光标可能画在浮层之上。

以上 P3 由分项审计提出，未逐条复核。

## 二、算法、性能与内存

**现有选择大多正确，不建议替换：**

- **`String` 存正文：** 支持范围是 1 MiB，一次 `memmove` 的代价不足以支持换成 rope 或 piece table。
- **Comrak 全量解析：** 语义正确性优先，且在后台执行、有防抖。
- **KMP 查找与行偏移二分：** 渐近阶合适。

**值得做的内存优化，按性价比排序。字节数都是按结构体估算，未实测：**

1. **源码视图只留可见行的排版结果。** 现在 `shape_until_scroll(.., false)` 从不释放滚过的行。估计每字符约 190 字节，滚完约 1 MiB 的 ASCII 文档约 190 MB。cosmic-text 自带 `prune` 参数，改动很小；代价是回滚时重新排版，要先测滚动延迟。
2. **Preview 纯文本块不保留整个 `Buffer`。** 改用已有的 `Owned(Vec<OwnedLine>)` 形式，估计每字符省约 100 字节。
3. **表格：** 每个单元格排版两次（量宽与成品）；绘制按整块剔除，长表格的离屏行仍逐个访问。按行剔除即可。
4. **Windows 资产核对：** 同一张被引用的图在一次核对里至少哈希两次（`apps/stickymd-win/src/assets/storage.rs:267,306`）。一次扫描得到“名称 → 已证明位置”的表后复用。

以上每项先加内存或延迟基准，再改；比较时每个版本两次构建、交错运行。

## 三、更精炼的架构

原则只有一条：**一个事实只存一份，其余由它推导。** 第 1、2、3、5 项缺陷和主要的冗余都违反它。

### 3.1 行切分：一个函数，两处使用

设 `lines: Text → [Range]`，只按 `\n` 切。要求缓冲行与 `lines(text)` 一一对应，整篇重建与增量编辑都由它构造。交给 cosmic-text 前，其他段落分隔符要换成不触发切行的占位字符。等字节长度只保证偏移不变；字素边界与双向文字行为还取决于选哪个字符，例如 U+0085 换成不换行空格后，会与后面的组合音标合成一个字素。所以要先逐个写明每种分隔符的占位字符与光标行为。

性质测试写成一条等式：对任意文本与任意编辑，增量结果等于整篇重建。它覆盖第 2 项的全部后果，另加查找高亮与光标往返两项检查。

### 3.2 命中行：先分行，再在行内排序

先按现有的 0.5 px 容差分行，再在每一行内按 x 排序。二分查找的前提由构造保证，不再依赖浮点相等。

### 3.3 状态：用和类型去掉非法组合

`(conflict, keep_local)` 有 4 种组合，合法的只有 3 种，第 1 项缺陷就是那个非法组合。

| 现在 | 改为 |
| --- | --- |
| `conflict: Option` + `keep_local_in_progress: bool` | `enum Conflict { None, Open(..), KeepingLocal(..) }`；`KeepingLocal` 还要区分“排队中”与“已执行”，后者保持到回执返回 |
| `operation` + `operation_id` + `restore_guard` | 一个 `Option<PendingOperation>`；`restore_guard` 会先于操作结束被取走，应作为恢复阶段自己的数据 |
| `sync_in_flight` + `sync_request_id` | 只留 `sync_request_id` |
| `deadline_ms` + `scheduled_generation` | 一个 `Option<(..)>` |
| `recovery_pending`、`autosave.paused` 两份副本 | 由恢复状态与冲突推导；进入暂停时仍须取消已排定的保存 |

估计净减 60–90 行。`docs/plan/04` 写出了这些类型，需先批准。

### 3.4 模块划分

- **`WindowShellCoordinator`：** 15 个平铺字段由四个文件共同修改。拆为可见性、位置、置顶、焦点、退出屏障五个私有状态组件，由薄 reducer 组合。第一步只搬测试。
- **`DesktopShell`：** 约 50 个字段。先提取 `PreviewPane` 与 `FrameOutput`，约降到 32 个。
- **`SourceProjection`：** 兼管投影、字体与浮层文字绘制。提取 `UiTextPainter`。
- **Debian 之前：** macOS 宿主里约 1,300 行存储代码只依赖 POSIX，届时单独成 crate。现在没有第二个使用者，不动。

### 3.5 验证工具：路径关系只写一次

“哪个文件影响什么”目前在九处各写一遍，已经漂移：`README.en.md` 与 `docs/release-checklist.md` 在账本里算无行为文档，在 CI 选择里却算未知文件，触发全量。

- **共享的只应是基底：** 由 Cargo metadata 得到“文件 → crate”与 crate 依赖图，CI 选择和分层检查从它推导；不经 Cargo 的边（如 G5 嵌入的图片夹具）仍须单独登记。未知文件一律映射到“全部”。
- **不要合成一张总表。** `platform_inputs.rs` 本身计入两平台的发布指纹，合并后任何一方的小改都会使发布物不能复用。
- **账本可删约 158 条规则。** 161 条“全部产品域”规则的取值，与没有规则时的默认值相同；只有 3 条与缩窄规则重叠，须保留。路径的分类结果不变，但规则文件自身计入指纹，删除会使现有账本失效一次；新文件也不再被强制分类。`docs/plan/11` 要求拒绝未分类文件，因此**需批准**。
- **纯测试文件不应使资格化失效。** 现有 66 个文件、2.2 万行属于这种情况。产品检查已经用编译器的 dep-info 求出发布程序的真实输入，可作产品一侧的依据；它不能用来排除资格化工具自己的输入。同样需批准。

### 3.6 工具代码

以下减少量均为估计：

- `runner.rs`（2,740 行）约 55 个单任务构造函数改为一张静态表，减 500–700 行。
- `governance.rs`（2,086 行）八个近似的“编号连续”检查改为一张表，减 250–300 行；手写的 `SAFETY` 检查换成 Clippy 的 `undocumented_unsafe_blocks`。
- 约 35 处手工拼接的 JSON 改用一个小型 writer，减 300–500 行。
- 不建议引入 `serde_json` 或 `sha2`：收益小，且会使两平台的发布物各失效一次。

## 四、自动化验收矩阵

共 1,294 行：自动 985，本机自动 21，候选专用 29，人工 254，其余 5。没有发现严重的假通过。

| 级别 | 问题 | 建议 |
| --- | --- | --- |
| P2 | `docs/plan/11:63-81` 列出的六条性质中，Unicode 编辑、撤销重做、Markdown 解析不 panic 与窗口几何已有固定种子的随机测试；“图片事务与引用一致”和“配置缺字段用默认值”没有找到随机测试。五个 fuzz 目标与 Miri 没有实现，后者在合同中属于“方向性，后续落地” | 先补三条最值钱的：增量等于重建（3.1）、保存与冲突的交错（第 1 项缺陷正属此类）、图片事务。fuzz 与 Miri 由 USER 决定做还是从合同删除 |
| P2 | 性能测试按名称前缀选取。只改 `core` 的 PR 若重命名基准，会运行 0 项而显示通过；全量 CI 能查出 | 把现有的源码扫描移进静态治理检查 |
| P2（作废范围是 2026-12-21 已知并搁置的） | `docs/acceptance-cases/phase-18.md:40-41`（发布 workflow 与晋升）仍写 `NOT TESTED`，而 v0.3.0 已经发布。改验收文档会使全部 Windows 收据失效，v0.3.0 记录写明因此没有改 | 文档里的状态与规则分开计入指纹 |
| P2 | 同一项义务最多写在 7 处 | 行的**定义**手写一次，**状态与证据**由收据计算；从 Phase 12、16–19 开始 |
| P2 | macOS 证据以整个工具程序的哈希为键，改 CI 规划器也会使虚拟机验收全部重跑 | 改用驱动自身源码、`Cargo.lock` 与工具链的指纹 |
| P3 | 193 条未测的人工行属于 Phase 00–11 与 13 的历史基线，淹没了 50 条现行的 | 归档并注明由哪一行取代 |

现行的人工行中有一部分，内容已由桌面自动化或 macOS 虚拟机驱动断言过，可以上移。例如拖到左右边缘再拖离（`phase-12.md:60-61`）、切走再回来恢复输入（`phase-12.md:54`）。改 Mode 须逐行批准，故只列为候选。

## 五、脚本并发

数据来自 `main` 的一次 CI（run 51630892172，总长 12.5 分钟）。关键路径是 Windows `tests` 分片，627 秒。

| 做法 | 效果 | 是否改合同 |
| --- | --- | --- |
| Windows 上 `tools/stickymd-smoke/tests/cli_exit.rs:359` 改用轻量命令，不再真跑一遍 `phase 00` | 关键路径少约 100 秒，约 16%（按日志计算，未实测） | 否。**macOS 必须保留**：发布 workflow 的 `self-check` 只靠这个测试做边界检查 |
| `performance` 分片不再重复治理检查 | 省约 104 秒机器时间，不缩短总时长 | 否，任务并集不变 |
| 选测的各模块任务只由一个承担编译类治理检查 | 每多一个模块省约 1.5 分钟机器时间 | 需核对措辞；只要有 Windows 任务就必须恰有一个承担，单独运行某模块时仍保留 |
| 测试构建中只优化第三方依赖（`profile.dev.package."*"` 设 `opt-level = 2`） | 本机交错各两次：图片缓存测试由 20–31 秒降到约 14 秒，渲染压力测试由 3.4–4.1 秒降到 1.0–2.2 秒；首次编译由 190 秒增到 216 秒。机器有负载，只作量级参考，CI 上未测 | 否，但改根 `Cargo.toml` 会使账本失效一次，还会使两平台的发布物不能沿用旧构建，宜与下次升版同做 |
| 补全 CI 选择的文档清单 | 说明类文档不再触发全量 | 否 |
| 契约文档不再触发全量 | 66 个提交中有 21 个仅因契约文档跑全量 | 需批准 |
| PR 只读缓存，只由 `main` 写 | 现有 20 个缓存共 10.2 GB，已到 GitHub 上限，可能互相驱逐（推断） | 否。代价是同一 PR 的后续推送用不到自己的增量结果 |

前两行是 2026-12-21 已批准的“治理检查不重复做”的剩余部分：当时去掉的是单元测试中的重复，这两处仍在。同一提案已处理性能作业合并编译与发布 workflow 并行，此处不重复。它搁置了“缩小文档作废范围”，理由是对下一版无益；本次补充的理由是，它还使矩阵状态长期失真。

## 六、建议的顺序

1. **产品缺陷批：** 第 1、3、5、6、9 项，各带回归测试，不改合同。第 2 项（占位字符如何显示）与第 4 项（解码与片段规则）涉及用户可见行为，要先在 `docs/plan/06`、`07` 各补一条规则。
2. **CI 去重批：** 第五节前两行，加性能测试的零匹配检查。
3. **Windows 确认：** 第 7、10、11 项，各写一个小脚本实测后再定。
4. **需批准：** 状态类型（3.3）、账本规则与文档作废范围、macOS 证据键、第 8 项（保留权限，或写成第四项弱保证）、人工行上移。
5. **内存批：** 先加基准，再开 `prune`。
6. **工具精简批：** 3.6，行为不变，分小提交。

暂不建议：拆出独立的验收工具 crate、引入通用依赖、替换文本结构，以及再加 CI 分片。

## 七、没有覆盖的部分

- 没有在 Windows 上运行任何东西；第 7、10、11 项只来自读码。
- 内存字节数与代码行数减少量都是估计。
- 与旧审计的去重只做到关键词检索；标“新发现”表示没有搜到，不保证从未讨论过。
- 没有逐行读完：人工观察日志、多数桌面自动化场景的函数体、`window_control`、发布晋升流程、`app` 的通知与导出模块。
- 发现由五份分项审计提出。P1、P2 产品缺陷的代码位置经主审复核；P3、行数估计、验收矩阵的计数与部分结构性判断沿用分项结论。

## 八、独立审查记录

- **Gemini（`agy`）：** 额度用尽，没有运行。
- **Codex（`gpt-6.2-sol`，high，只读，一次）：** 范围是第 1–7、9 项缺陷，以及 3.1、3.3、3.5 与第五节前三行；没有构建或运行测试。两条阻断意见针对第 1、2 项的修法，五条建议针对 3.3、3.5、第五节与第 4、9 项。
- **处理：** 主审复核后全部采纳并已改入正文。Codex 指出的“没有右到左文字也会崩溃”与更窄的第 1 项修法，都在副本中实测成立。修订后的文本没有再次送审。

## 附录：复现步骤

把下面的测试追加到所列文件末尾（在仓库副本中），再运行对应命令。环境：macOS arm64，仓库锁定的工具链与 `Cargo.lock`，debug 构建。

### 第 1 项

文件 `crates/stickymd-app/src/flow/note_io/tests.rs`：

```rust
#[test]
fn audit_keep_local_leaks_past_its_conflict() {
    let mut note = Note::new("text");
    note.type_letter();
    note.enter_conflict();
    let _ = note.io().resolve(false).unwrap();
    // The guarded save in flight before the choice answers that the file is gone.
    let generation = note.generation();
    let first = NoteReceipt::Save { generation, mode: GUARDED,
        result: Ok(PersistResult::Conflict { generation, observed: ExternalFileState::Missing }) };
    let effects = note.io().on_receipt(first, 0);
    println!("AUDIT after missing: {:?}", names(effects));
    println!("AUDIT keep_local={} conflict={}", note.persistence.keep_local_in_progress(), note.persistence.conflict().is_some());
    let saved = note.saved_receipt(GUARDED);
    let _ = note.io().on_receipt(saved, 0);
    println!("AUDIT after guarded success: keep_local={} conflict={}", note.persistence.keep_local_in_progress(), note.persistence.conflict().is_some());
    note.type_letter();
    let generation = note.generation();
    let external = LoadedDocument::from_durable_bytes(b"someone else's text", LineEnding::Lf).unwrap().into_external_fact();
    let hit = NoteReceipt::Save { generation, mode: GUARDED,
        result: Ok(PersistResult::Conflict { generation, observed: ExternalFileState::Present(external) }) };
    let effects = note.io().on_receipt(hit, 0);
    for e in &effects.0 { if let NoteEffect::SubmitSave(r) = e { println!("AUDIT submitted mode={:?}", r.mode); } }
    println!("AUDIT real external edit -> {:?}", names(effects));
}
```

```bash
cargo test --locked -p stickymd-app --lib audit_keep -- --nocapture
```

```text
AUDIT keep_local=true conflict=false
AUDIT after guarded success: keep_local=true conflict=false
AUDIT submitted mode=ForceOverwrite
```

试过的修法：`flow/note_io/save.rs` 的 `resubmit_keep_local` 在不重提时，若 `completed_mode != ForceOverwrite` 且没有冲突，则调用 `end_keep_local()`。之后不再出现 `ForceOverwrite`。

### 第 2 项

文件 `crates/stickymd-render/src/source/projection.rs`：

```rust
#[cfg(test)]
mod audit_tests {
    use super::*;
    use std::sync::Arc;
    use stickymd_core::{CursorSnapshot, DocumentState, EditKind, EditMeta, EditRequest, LineEnding};
    fn snap(text: &str) -> DocumentSnapshot {
        DocumentSnapshot { text: Arc::from(text), generation: Generation::initial(), line_ending: LineEnding::Lf }
    }
    #[test]
    fn audit_buffer_lines_match_line_starts() {
        for text in ["中\u{2029}b\ncd", "中文\rb\ncd", "中\u{85}b\ncd"] {
            let p = SourceProjection::new(&snap(text), 600, 400, 1.0);
            println!("AUDIT {text:?} buffer={} starts={}", p.buffer.lines.len(), p.line_starts.len());
            let cd = text.find("cd").unwrap();
            for y in [30.0_f32, 54.0, 78.0, 102.0] {
                println!("AUDIT   y={y} hit x=20 -> {} (cd at {cd}, len {})", p.hit_test(20.0, y), text.len());
            }
        }
    }
    #[test]
    fn audit_paragraph_separator_rtl_edit() {
        let mut document = DocumentState::loaded("x", LineEnding::Lf, None);
        let mut p = SourceProjection::new(&document.snapshot(), 600, 400, 1.0);
        let inserted = "a\u{2029}\u{5d0}\u{5d1}";
        let outcome = document.edit(EditRequest::new(
            document.generation(), 1..1, inserted, CursorSnapshot::caret(1),
            CursorSnapshot::caret(1 + inserted.len()), EditMeta::new(EditKind::Paste, 10),
        )).unwrap();
        p.apply_delta(document.generation(), outcome.delta.as_ref().unwrap()).unwrap();
        println!("AUDIT rtl edit survived");
    }
    #[test]
    fn audit_no_rtl_edit_panic() {
        let mut document = DocumentState::loaded("a\u{2029}\u{e9}\u{e9}\nxx", LineEnding::Lf, None);
        let mut p = SourceProjection::new(&document.snapshot(), 600, 400, 1.0);
        let at = document.text().len() - 1;
        let outcome = document.edit(EditRequest::new(
            document.generation(), at..at, "y", CursorSnapshot::caret(at),
            CursorSnapshot::caret(at + 1), EditMeta::new(EditKind::Typing, 10),
        )).unwrap();
        println!("AUDIT result {:?}", p.apply_delta(document.generation(), outcome.delta.as_ref().unwrap()));
        println!("AUDIT same text: {}", p.projected_text() == document.text());
    }
}
```

```bash
cargo test --locked -p stickymd-render --lib source::projection::audit_tests -- --nocapture
```

```text
AUDIT "中\u{2029}b\ncd" buffer=3 starts=2
AUDIT   y=54 hit x=20 -> 8 (cd at 8, len 10)
panicked at crates/stickymd-render/src/source/projection.rs:232: end byte index 1 is not a char boundary
panicked at cosmic-text-0.19.0/src/shape.rs:1359: assertion `left == right` failed
```

第二个显示行是 `b`，命中却返回 `cd` 的起点 8。

### 第 3 项

文件 `crates/stickymd-render/src/preview/pipeline/inline_wrap_tests.rs`：

```rust
#[test]
fn audit_row_order_scan() {
    trait Band { fn band(&self) -> (f32, f32); }
    impl Band for PreviewTextBox { fn band(&self) -> (f32, f32) { self.hit_row.unwrap_or((self.rect.y, self.rect.bottom())) } }
    let para = "这是一个用来检查点击的段落其中 $x$ 与后面的文字交替出现并且会折行，".repeat(8);
    let note = format!("# 标题\n\n{para}\n\n短段 $y$ 文字\n\n{para}\n\n- 列表 {para}\n");
    std::thread::scope(|s| for scale in [1.0f32, 1.25, 1.5, 2.0] { let note = &note; s.spawn(move || {
        let (mut atoms, mut bad, mut unsorted, mut nrows) = (0, 0, 0, 0);
        let mut sample = None;
        for width in (300..900).step_by(83) {
            let mut pipeline = PreviewPipeline::new();
            let frame = pipeline.build(&snapshot(note), (width as f32 * scale) as u32, 8000, scale, 0.0,
                PreviewSelection::default(), PreviewTheme::Light).unwrap();
            let boxes = frame.index().boxes();
            let mut i = 0;
            while i < boxes.len() {
                let top = boxes[i].band().0;
                let mut j = i + 1;
                while j < boxes.len() && (boxes[j].band().0 - top).abs() <= 0.5 { j += 1; }
                nrows += 1;
                unsorted += usize::from(boxes[i..j].windows(2).any(|w| w[0].rect.x > w[1].rect.x));
                i = j;
            }
            for item in boxes.iter().filter(|b| b.atomic) {
                let y = (item.band().0 + item.band().1) * 0.5;
                atoms += 1;
                for (dx, want) in [(1.0, item.selection_range.start), (item.rect.width - 1.0, item.selection_range.end)] {
                    let got = frame.hit_test(item.rect.x + dx, y);
                    if got != want { bad += 1; sample.get_or_insert((width, got, want)); break; }
                }
            }
        }
        println!("AUDIT scale={scale} rows unsorted {unsorted}/{nrows}, formulas mis-hit {bad}/{atoms}, sample {sample:?}");
    }); });
}
```

```bash
cargo test --locked -p stickymd-render --lib audit_row_order -- --nocapture
```

```text
AUDIT scale=1 rows unsorted 33/263, formulas mis-hit 1/200
AUDIT scale=1.25 rows unsorted 35/263, formulas mis-hit 8/200
AUDIT scale=1.5 rows unsorted 52/263, formulas mis-hit 4/200
AUDIT scale=2 rows unsorted 33/263, formulas mis-hit 1/200
```

在 `PreviewTextIndex::from_document` 中，对 `build_hit_rows` 得到的每一行按 `rect.x` 重排后，四行输出全部变为 0。

### 第 5 项

```rust
let once = LineEnding::to_internal("a\r\r\nb");   // "a\r\nb"
let twice = LineEnding::to_internal(&once);        // "a\nb"
```
