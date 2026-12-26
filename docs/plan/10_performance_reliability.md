# 10_performance_reliability.md - 性能与可靠性合同

## Metadata

- `Layer`: Verification
- `Status`: Approved Contract
- `Version`: 0.3.0
- `Last Review`: 2026-11-10
- `Scope`: 性能约束的性质定义（Target / Measurement Method / Hard Failure Condition / Future Benchmark Entry）与可靠性底线

---

## Purpose

定义 StickyMD 的性能与可靠性**约束性质**。本章不承诺未经测试的精确数字为事实。

> 下表中所有数字均为 **Initial Engineering Targets**：
> 尚未由实际实现验证，不得对外宣传。
> 它们只作为后续技术验证与 release gate 的起点基线。

性能门是工程决策阈值，服从 Engineering Constitution 的优先级，不得通过引入不成比例的
架构复杂度来满足。结构性正确性、安全边界、authority 与 failure-path invariant 不属于可调
性能门，不能以 waiver 代替满足。当某项目标已无法通过简单、高内聚、可测量的改进继续逼近时，
进一步优化必须先进行显式 gate reassessment，而不是降低架构质量。

## Boundary

- 量化实现与基准测试在技术验证阶段建立；本章只定义结构与底线。
- 文件安全 > 性能；IME 正确性 > 内存（宪法 1.4 优先级）。

---

## Owned Objects

Not applicable。性能报告只测量对象，不拥有运行时 authority。

## Inputs

Release artifact、固定 fixture、Windows 11 环境信息与可复现测量步骤。

## Outputs

带 median/p95/max 和环境元数据的证据；未测项必须标记 NOT TESTED。

## State Changes

Not applicable。测量不得修改产品 authority；缓存清理/隐藏等被测行为仍由其 coordinator 拥有。

---

## 结构性硬约束（不依赖测量即必须成立）

```text
1. idle CPU 应接近 0：空闲状态不持续 redraw，event loop 进入 wait。
2. 无永久 redraw loop：动画期间短暂 request redraw，结束后停止。
3. bounded caches：公式驻留 raster ≤ 8 MiB、解码图片 ≤ 16 MiB，LRU 淘汰；
   数学的单公式分配保护与缓存驻留预算独立，临时绘制工作集见 06，不漏计外部引用。
4. bounded undo：256 entries 或 4 MiB，先到先淘汰。
5. preview worker stale-drop：过期 generation 结果立即丢弃。
6. 无无界任务/线程增长：固定少量线程（UI / preview worker / I/O worker），
   不引入通用线程池或 async runtime。
7. 无浏览器运行时：不加载 WebView/JS 引擎。
8. file safety 高于性能：任何性能优化不得绕过原子写入与冲突模型。
9. IME correctness 高于内存：不得为省内存破坏输入法路径。
10. 测量必须在 Release build + Windows 11 下进行。
11. 共享 crate（Shared Application、Shared Desktop）不得在输入、布局、绘制热路径上引入字符串消息总线、
    通用插件框架或无界队列；跨 crate 边界的输入、delta、快照与帧沿用短借用、所有权移动或 `Arc` 快照。
```

<a id="phase-15-migration-gates"></a>
### Phase 15 迁移的性能判定

Phase 15（`11` Phase 15 节）每批迁移前固定基线 SHA、fixture 与测量口径，迁移后与同一基线比较；新增成本与既有的
受影响行重建、帧复制分开计量。缺少基线或测量证据时该批不得通过。

每批仅可对经完整相关 diff 确认未受影响的指标路径采用静态证据：路径实现、调用与回执调度、输入尺寸、所有权/复制方式及相关依赖和编译
条件均未改变；只改 import 还须确认其解析到等价实现。记录须列明指标、路径范围、基线 SHA 与目标 SHA。任一相关因素改变，即视为触及该
路径，并须在首次改变前建立计数，迁移后以同一 fixture 和口径比较。此豁免不证明整体内存或输入延迟硬门通过。

| 类别 | 指标 | 判定 |
| --- | --- | --- |
| 硬门 | 下文目标表的 Hard Failure Condition（内存与输入延迟失败线，不是 Target 列） | 越线即失败 |
| 硬门 | 每键全文快照次数、每帧复制字节、每次编辑触发的后台预览/保存构建次数 | 不得超过基线 |
| 诊断 | 每键分配次数、队列容量 | 增加须在该批记录中说明来源，不单独阻断 |

<a id="macos-gates"></a>
### macOS 门（USER 批准 2026-11-10）

macOS 的呈现成本不由 Windows 基线代表。探针基线（scale 2）：默认窗口 1040×1360 每帧堆分配 5.66 MB、`present` p50 2.4 ms；Split 1800×1360 为 9.79 MB、3.9 ms；光标闪烁整窗提交 CPU 1.94%，`CALayer` 开关 0.037%。虚拟机里按周期开关图层时 Split 空闲 CPU 为 0.103%，超过硬门，因此闪烁改由系统合成器的动画播放，app 不再按闪烁周期唤醒（USER 批准 2026-11-10，见 `09` macOS 节）。

内存口径为 `phys_footprint`，Release，scale 2，启动后等待 30 s，取中位与最大；默认按 `11` #resource-early-stop 测两次或五次，提前结束时只报告最大值；显式 `--repetitions N` 时测满 N 次（N ≥ 5）。Windows 内存门不适用（Retina 帧面积是 100% DPI 的 4 倍）。

| 场景 | 临时硬门（估算，首次实测后由 USER 定最终值） |
| --- | --- |
| Source 20 KiB | > 72 MiB |
| Preview 20 KiB + 20 公式 | > 96 MiB |
| Split 同上 | > 128 MiB |
| Hidden to tray | > 48 MiB |

**macOS 内存策略（USER 批准 2026-11-13，[内存报告](../report/2026-11-13-macos-memory-optimization.md)）：**

- **大块分配：** 宿主进程装 `stickymd-posix` 的大块分配器。≥ 1 MiB、对齐不超过 4 KiB 的分配各自 `mmap`，释放时 `munmap`；其余交给系统 malloc。
  - **原因：** macOS 的 malloc 把释放的整帧留作 `Malloc Large (empty)`，仍计入 `phys_footprint`，`malloc_zone_pressure_relief` 收不回。
  - **复用：** 分配器保留最近释放的一块作备用，给下一个同页数的分配。它服务于 Preview：每次绘制都分配一个新窗格并释放上一个，有备用块就不必每帧缺页。
  - **何时保留（USER 批准 2026-12-23，[实测](../report/2026-12-23-macos-spare-block.md)）：** 只在当前视图有 Preview 且帧存储未释放时；默认不保留，由宿主打开。离开 Preview 或隐藏窗口时宿主关闭复用，备用块随即归还；
    此后释放的大块也直接归还，包括预览 worker 晚一步释放的。回到 Preview 后的第一帧多付一次缺页。
- **隐藏时的帧存储：** 成功隐藏回执后（`04`），整窗画布缩为 1×1；呈现器释放全部 IOSurface 并清空图层内容（`09` 帧呈现）。
  - 隐藏期间不绘制、不提交预览任务，也不因尺寸或布局变化重建帧存储或面板缓冲；显示时按当前 generation 重新构建预览。预览 worker 不是同步停下的：在释放请求登记进 worker 之前，它可能完成正在执行的任务，再取出已排队的那一个；登记之后，已取出的任务仍会跑完，其间可能因图片刷新再排版一次。这些结果在处理时若窗口仍隐藏就丢弃，若已再次显示则按当前 generation 与 viewport 准入。随后释放文档投影与相关位图；字体数据库与有界的数学布局缓存保留。
  - 显示前按窗口当前尺寸重建，完整绘制并提交一帧，再让窗口可见。这一帧失败时显示照常进行（拒绝显示会让便签不可达），并立即请求重绘。
  - 显示失败时窗口仍算隐藏（`HiddenToTray`），重建的存储再次释放；聚焦失败同样报告为显示被拒，但窗口仍显示，不释放。
- **验证：** 每帧分配耗时用 `stickymd-posix` 的 `frame_allocation` 基准，与系统 malloc 对比；内存用 `mac-resources`。
- **帧呈现（USER 批准 2026-11-14，[方案 B 报告](../report/2026-11-14-macos-plan-b-iosurface.md)）：** macOS 经 IOSurface 呈现（`06`、`09`），不再有 CoreAnimation 的整帧副本和逐帧缓冲分配。
  - **原型实测（VM）：** 持续输入时每帧绘制 p50 约从 8.7 ms 降到 3.5 ms；可见各态常驻约少 10.7 MiB。
  - **正式实现的验收：**
    - 同一批次里，基线与新包交替跑 `mac-latency` 与 `mac-resources`；
    - 证据里记录呈现器的计数：已提交、暂缓、新建、失败。

空闲 CPU（含光标闪烁）、启动、输入延迟、预览构建沿用下表的数值，在 macOS 上单独测量。结构性约束 10（测量环境）在 macOS 宿主上读作 Release build + macOS 27。

**macOS 端到端输入延迟诊断（USER 2026-11-13，“先搭延迟测量”）：**

- **门不变。** 输入延迟的门仍是编辑基准（`stickymd-desktop` 的 `phase3_source_pipeline_release_baseline`），在 macOS Release 上单独运行。编辑基准只量编辑流水线，不经过 present 与系统事件。
- **诊断。** `stickymd-smoke mac-latency` 在 VM 中注入按键，宿主的 opt-in 记录器分阶段记时：
  - 记录器由 `STICKYMD_DIAGNOSTIC_INPUT_LATENCY` 开启，默认关闭；
  - 只记时间戳，缓冲区预先分配，SIGUSR1 时才原子写出；
  - 阶段为：事件 → 主线程、主线程 → 开始绘制、绘制 → present 返回。每个键配给它被主线程看到之后才开始绘制的第一帧。
  - 绘制耗时由共享层经 `PresentFacts.draw` 交给宿主。
  - present 之后的提交、合成与显示不测：事务的 completion block 受动画生命周期影响（光标的闪烁动画就会推迟它），目前没有可靠的逐帧提交或显示回执。
  - 范围：经 CGEvent、US/ABC 输入源注入的 `x`；不覆盖输入法组字，也不覆盖只提交光标区域的帧。
- **用途。** 它用于分配器、呈现路径等取舍的对照，不作门。对照须先做 A/A 得出重复性界限，各变体交替运行；一次运行只有在注入键数、记录键数与笔记新增字符数三者相等，且每个键都配到帧时才有效。

**macOS 视图诊断（USER 2026-11-24，“默认关闭的诊断输出（推荐）”；[审查修复报告](../report/2026-11-24-m5-producers-review-fixes.md) F7）：**

- **为什么。** 资源测量要确认每个场景真的以所配置的视图打开：主窗口是自绘的，没有辅助功能元素，从外部读不出当前视图。
- **诊断。** 宿主的 opt-in 记录器由 `STICKYMD_DIAGNOSTIC_VIEW` 开启，默认关闭；变量未设或为空时不碰文件系统。开启时，在第一个每个窗格都是真实帧的帧之后写一次：
  这一帧的窗格所示的视图（共享层经 `PresentFacts.view` 交给宿主，由这一帧的窗格布局得出，不取配置的值；Windows 忽略它）与帧的像素尺寸。
  格式为三行：`stickymd-view 1`、`view <source|preview|split>`、`size <宽> <高>`。不记笔记的任何内容。
- **写入。** 完整写入并同步一个新的临时文件，再以硬链接发布到所给的名字（名字已存在即不写），所以不会替换已有文件，读者看到的总是完整的报告。写失败只在 stderr 报告，不影响产品。
- **代价。** 开启时只多一次小写入，之后每帧多一次 `Option` 检查；关闭时每帧同样只是这一次检查。资源测量在开启它的状态下进行。
- **用途。** `mac-resources` 每次运行都开启它，在就绪之后、隐藏与预热之前读报告，只测量报告的视图等于场景配置的视图的运行（`11` #phase-16-macos-host）。
  它不是产品功能，不改变任何用户可见行为。

---

<a id="initial-engineering-targets"></a>
## Initial Engineering Targets（未验证，不得宣传）

### 测量口径（Measurement Method）

测试环境必须记录：Windows 11 build、CPU、RAM、DPI、显示器数量、release commit、
Rust 工具链、是否首次启动、是否开启 Defender、文档 fixture。
内存指标使用 Private Working Set 与 Commit Size；启动后等待 30 s；
所有动画结束；无调试器；Release build；重复 5 次，报告 median 与最大值。资源场景（内存与空闲 CPU）的前两次都远离硬上限时可以
两次结束，这时只报告最大值（USER 批准 2026-12-21，`11` #resource-early-stop）；启动、输入延迟与预览构建的样本数不受影响。

启动门使用 copied standalone Release EXE 与真实 `EDITOR_READY`（canonical note 已载入、
Source projection 已整形、首个可用 frame 已呈现且 IME 已启用）。最终资格化至少各取
30 个 cold/warm 样本，nearest-rank p95，不裁剪。每个样本必须使用 PID/nonce 唯一的
ready object，并确认前一进程、mutex、tray 与 worker 已退出；warm-cache 在同一已 bootstrap
目录连续启动，并在前一进程完全回收后等待固定 `1000 ms` 再启动。`250 ms` 只定义为
rapid-restart stress diagnostic，用于观察短周期进程退出、字体/文件缓存与 Windows 调度扰动，
不参与 v0.1.0 cold/warm release hard gate，也不能替代正式 warm-cache cohort。cold 另行记录
冷却条件。测量方法错误不得通过放宽门槛来掩盖。

### 目标表

| 场景 | Target | Hard Failure Condition | Future Benchmark Entry |
| --- | --- | --- | --- |
| 源码模式 20 KiB | ≤ 28 MiB | > 40 MiB | 内存基准 |
| 预览模式 20 KiB + 20 公式 | ≤ 40 MiB | > 52 MiB | 内存基准 |
| 分栏模式同上 | ≤ 48 MiB | > 64 MiB | 内存基准 |
| Hidden to tray（cache purge 后） | ≤ 24 MiB | > 36 MiB | 内存基准 |
| 空闲 CPU 60 s 平均 | ≤ 0.05% | > 0.1% | CPU 采样 |
| 冷启动到可输入 p95 | ≤ 180 ms preferred；≤ 400 ms engineering target | > 550 ms for v0.1.0 | 启动基准；550 ms 是 Phase 14 USER-approved v0.1.0 release boundary |
| 热启动到可输入 p95 | ≤ 180 ms preferred；≤ 400 ms engineering target | > 550 ms for v0.1.0 | 启动基准；180/400 ms 未达标只产生诊断，不阻断 v0.1.0 release |
| 100 KiB 输入延迟 p95 | ≤ 16 ms | > 25 ms | 编辑基准 |
| 1 MiB 输入延迟 p95 | ≤ 33 ms | > 50 ms | 编辑基准 |
| 20 KiB preview 构建 | ≤ 50 ms | > 100 ms | 预览基准 |
| 100 KiB preview 构建 | ≤ 200 ms | > 400 ms | 预览基准 |
| 1 MiB preview 构建 | ≤ 1 s（后台） | > 2 s（后台） | 预览基准 |
| Portable ZIP | ≤ 20 MiB | > 30 MiB | 发布检查 |

**空闲 CPU 的分母（Windows，USER 批准 2026-12-22）：** 采样窗口不短于 60 s，窗口内的全部 CPU 时间一律除以固定的 60 s（与逻辑处理器数），不除以实际时长。
结果不低于窗口内任何一个 60 s 的平均。Windows 执行器以整数时间与每个逻辑处理器 60 ms 的预算比较，恰等于预算可通过。
收据保留足以复核硬门的百分比精度。macOS 的判定见 `11` #phase-16-macos-host 的 R02。

**资源压力的增长上限（Windows，每组完整测量只做一次，超过即失败）：**

| 压力 | 指标 | 压力后减压力前的上限 |
| --- | --- | --- |
| 窗口压力循环（收起/展开、托盘、控件、外部修改与图片） | private bytes | 8 MiB |
| 同上 | 进程句柄 | 16 |
| 同上 | GDI 对象 | 8 |
| 同上 | USER 对象 | 8 |
| 缩放压力（Split，100 对放大与缩小） | private bytes | 8 MiB |

这些是原先只写在工具里的现值。增长可以为负。

Phase 10 还必须测量 50/100/300% zoom 的 Source/Preview/Split、数学/图片缓存与 220×120
窗口的资源。Tool Window 与普通样式的资源差异是 Phase 10 的一次性对照，不再每版测量（USER 批准 2026-12-21）：普通样式不是产品形态，
默认尺寸的工具窗口与基础场景相同。缩放不得造成 Markdown 重解析、无界 raster/cache 或
按滚轮事件逐次配置写盘。

分栏模式同时保留源码与预览布局，允许有限内存例外，但不得持续增长。

### 文档规模支持范围

```text
典型：0–100 KiB
支持：0–1 MiB
容忍：1–5 MiB
```

超过 5 MiB：源码编辑仍尽力工作；Preview 可显示性能警告并要求手动继续；
不允许崩溃或无响应；不把 StickyMD 发展成大文件编辑器。

---

## 内存策略（结构性）

- RaTeX 字体按需加载；Source-only 模式不主动初始化数学字体。
- Preview 不可见时释放图片 decode cache；Hidden 状态释放公式 raster。
- 不缓存完整历史 preview；新结果替换旧结果后立即释放旧树。
- 不使用通用线程池。可以引入自定义 allocator（USER 2026-11-13），与其他优化一样须有 before/patch/after 基准与回归测试；macOS 宿主的大块分配器见上文 macOS 门。
- 不在每次按键复制整个文档；preview worker snapshot 时产生一次 `Arc<str>`。
- 空闲时不持续轮询。

## Release Profile（方向性）

```text
opt-level = 3、lto = fat、codegen-units = 1、panic = abort、strip symbols
```

可另设 release-size profile，但正式默认优先运行性能。

---

## 可靠性底线（Reliability）

| 项 | 约束 |
| --- | --- |
| 保存 | 原子替换；不产生半写文件；失败可见、不静默 |
| 冲突 | 脏 buffer + 外部变化必须显式 Conflict，不得偷偷覆盖 |
| 恢复 | 崩溃残留 temp 可被发现并供用户选择 |
| 资产 | 用户文件永不自动删除；GC 仅作用于可证明拥有的 managed 文件 |
| 退出 | 保存失败时保持运行并报错 |
| 观测 | panic 记录到 crash.log（`05` #crash-record；架构内建，不事后补） |

---

## Failure Paths

- 超出 Hard Failure Condition：视为 release blocker，进入优化或风险报告流程。
- 只有 USER 可以放宽量化工程门；Agent 只能提交带环境、样本、统计、复杂度影响与替代方案的
  gate reassessment。结构性 invariant 不可放宽。
- 无法定位原因的内存超标：按 Agent Stop Conditions 记录
  `docs/report/RISK-<topic>.md`，不绕过规格。

## Configuration

Not applicable（性能参数为内部固定值）。

## Lifecycle

Targets 在技术验证阶段实测校准；校准结论以 report + plan 更新形式落盘。Phase 10
先移除重复的 taskbar-list 初始化路径，使最终冷启动 cohort 的 p95 从 394.881 ms 降至
343.220 ms。Phase 13 exact candidate 在当前 qualification host 上测得 cold/warm p95 分别为
477.577 ms / 493.147 ms，说明 400 ms engineering target 不能稳定作为跨候选 release hard
boundary。2026-08-23 USER 批准 Phase 14 三层政策：`≤180 ms` 保持 preferred target，
`≤400 ms` 保持诊断性的 engineering target，v0.1.0 cold/warm release hard boundary 校准为
`≤550 ms`。只有超过 550 ms 才阻断 v0.1.0；未达到 180/400 ms 必须如实报告，不得回写成
达到 preferred/engineering target，也不得被称为人工验收 waiver。后续版本仍应通过归因和
基准继续改善 startup，而不是把 550 ms 当成性能目标。2026-08-28 USER 进一步批准把正式
warm-cache cohort 的进程间隔从 `250 ms` 校准为 `1000 ms`；门槛数值、样本数、nearest-rank
p95 与不裁剪规则均不改变，`250 ms` 仅保留为非发布门的 rapid-restart 诊断。

## Extension / Replacement Points

分配器、文本存储结构（String→rope）均为受基准驱动的替换点。

## Performance Critical Paths

见各能力章节；排查顺序固定（先查持续 redraw → 重复分配 → 无界 cache → ……），分配器是受基准驱动的替换点（USER 2026-11-13 起不再限定为最后手段），禁止凭感觉优化；
每项优化必须有 before benchmark / patch / after benchmark / regression test。

<a id="preview-resource-assessment"></a>
### Preview 资源评估

- 提高总预算前分别测量全文/当前 viewport 的位图需求、缓存实际存活字节、临时分配峰值、
  进程内存及冷/热布局、滚动和缩放耗时；固定 source、窗口尺寸、字号、DPI 与构建配置。
- 缓存预算不得兼任单公式限制；不能通过提高预算而继续把缓存满呈现为正常公式错误。
  预算候选的测量属于开发验证，不新增产品配置或用户操作项。
- 在可用性满足后，以维护成本、耗时和内存共同决定预算；不以压低数字为理由增加线程、
  全局资源管理层或第二套布局调度器。允许缓存未接纳资源在有界工作集内直接完成绘制。
- 长期缓存归因分别观察文字 glyph、字体数据、数学 DisplayList、位图与仍存活的共享引用；
  cache map 条目数不能代替真实存活字节。固定字号的新 CJK/Emoji 与新公式是独立场景。
- 确认增长后在已有资源持有者内实现有界回收；字体/字形缓存保持各线程独占，不通过全局锁
  强行共享。单轮复用索引不得演变为跨 generation 的文档历史缓存。

### 固定字号缓存回收

2026-10-22 维护策略：Source 与 Preview 各自持有的 glyph image cache 在一次绘制结束后
按像素容量及每条元数据估算检查 8 MiB 驻留目标；只有条目数变化才扫描。超过目标时整体
释放这个可再生成的局部缓存，下次绘制重建。它不是字体数据库上限，也不是单帧临时分配硬上限。
不增加跨线程共享、后台清理任务或每 glyph 的 LRU 记账；若今后观察到频繁清空导致延迟回退，
须带测量证据重新评估。现有换字号与隐藏释放行为保持有效。

数学 DisplayList 缓存同时受 512 条目与 8 MiB 计费容量约束，计费包含 items 的 capacity、
字体名称、路径命令、公式源码及条目元数据估算。超大单条布局可以临时使用，缓存不接纳不得改变
语义；单公式源码/几何保护仍由 06 持有。

## Verification

基准入口在技术验证与 Phase 10 建立；手工验收含空闲 CPU 观察与隐藏后内存观察。

## Non-Goals

不承诺未测量数字；不做跨平台性能比较；不建立持续性能回归基础设施之外的遥测。
