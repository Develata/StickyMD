# 09_windows_shell.md - Windows 壳层与平台边界合同

## Metadata

- `Layer`: Capability
- `Status`: Approved Contract
- `Version`: 0.4.4
- `Last Review`: 2026-12-27
- `Scope`: 窗口生命周期、托盘、置顶、透明度、主题、dock 状态机、多显示器、DPI、单实例唤醒；Windows 实现细节与核心行为契约分离

---

<a id="windows-shell-purpose"></a>
## Purpose

定义 StickyMD 与 Windows 11 桌面环境的交互契约，并把
**Windows 实现细节**与**核心行为契约**严格分离：
核心契约在本章与 `04`；具体 Win32 手段只允许存在于平台 adapter。

<a id="platform-adapter-boundary"></a>
## Boundary

- 业务层不得直接调用 Win32；一切平台能力经 adapter。
- 优先使用跨平台 Rust API（winit）：窗口、键盘/鼠标、IME、drag、resize、
  cursor、redraw、window level。只有 winit 不足时才进入 Win32 层。
- 本章的核心行为契约（平台无关部分）由 Shared Application（窗口与 dock 状态协调、生命周期）与 Shared Desktop
  （控件、绘制、事件翻译）实现；`apps/stickymd-win` 是 Windows 的 Platform Host，只持有原生 adapter 与启动接线
  （`03` 共享实现节）。窗口动作按 `04` 的请求、回执与提交执行。
- Windows 的托盘可达性沿用本章现有合同（托盘生命周期、主窗口身份与可达性、Failure Paths 的托盘创建失败），
  Phase 15 不改变它。其他平台的托盘事件循环接入与宿主检测（如 Linux 的 GTK 事件循环与 StatusNotifierHost、macOS
  的主线程与事件循环时机）以及托盘不可达或丢失时的行为，在建立对应宿主时另行批准。

## Owned Objects

`window::placement`、`config::runtime`（窗口相关字段）。

---

## 核心行为契约（平台无关部分）

<a id="window-geometry"></a>
### 窗口与视图

- 单主窗口，三互斥视图：Source / Split / Preview（默认 Source）。
- 默认尺寸 520×680 DIP；最小 220×120 DIP；分栏推荐宽度 900 DIP；
  顶部控制区 34 DIP。Split 始终保持 50/50 与 1 DIP 固定分隔线；紧凑窗口不因旧的
  240-DIP 单栏建议自动切换模式，内容栏可在小尺寸下继续裁剪/滚动。
- 进入分栏窗口过窄时可向屏幕内侧临时扩展；离开时恢复先前宽度。
- 顶部图标控件：模式切换×3、紧凑数学分隔符转换 action、Always on top、主题、透明度、
  手动收起、关闭到托盘，另有始终保留的故障标记槽位（#notices）。220 DIP 宽度下转换 action 不得挤掉 Close 或破坏模式控件可达性；
  不因此增加设置菜单或重设计 toolbar。
  控件仅在鼠标位于窗口内/窗口聚焦/正在交互时明显显示，其余状态淡化但可发现。

<a id="vertical-scrollbars"></a>
### 垂直滚动条

- Source、Preview 各提供一条垂直滚动条；Split 两侧各一条，沿用 `06` 的语义滚动同步开关。
- 各内容面板右侧保留固定窄槽，正文布局、绘制与命中不进入窄槽；窄槽不随 Content Zoom
  缩放，不侵占原生窗口 resize 边界或 Split 同步按钮。短文隐藏滑块但保留槽宽，避免出现/消失导致正文反复换行。
- 内容超出一屏时常驻细滑块，鼠标进入窄槽或拖动时加粗；滑块有最小可抓取高度。
  拖动实时定位，拖到两端分别到文首/文末；点击轨道空白向对应方向翻一屏。
- 滚动仅改变视口，不改变 canonical text、generation、dirty、caret、selection 或 IME preedit。
  松开鼠标、失焦、切换视图或视口尺寸变化时结束拖动；鼠标移出窗口仍可完成当前拖动。
- Source 以逻辑行及行内折行偏移映射滑块，末端仅排版足够填满最后一屏的行并缓存边界；
  不为滚动条在每个 pointer event 遍历或排版全文。Preview 复用既有 document height。
- 未完成或过期的 Preview frame 不提供可操作滑块；旧滚动请求的后台回执不得使新位置回跳。
- 验证覆盖长文与单行折行、首尾、短文、缩放/resize、分栏同步开关、拖动退出与选区不变。
  DPI/主题下的实际可抓取性与不遮字属于桌面视觉验收。
- **Phase 17：Preview 文末留白**（USER 批准 2026-11-14；Phase 17 M2 起生效，此前文末即最后一行贴底边）。
  - 留白 `R = 视口高 / 2`，以内容像素计。
  - 内容视口最小为 86 DIP（最小窗口高 120 减去顶部控制区 34），提示条高 34 窗口 DIP，所以 `R` 总不小于提示条高。
  - 文档高 ≤ 视口高 − 提示条高时不滚动，滑块照旧隐藏。
  - 否则可滚范围为 `文档高 + R − 视口高`；滑块拖到底，最后一行停在离底边 `R` 处。
    在上述阈值处，可滚距离会跳变，这一点接受。
  - 绘制、滚轮、滑块比例与隐藏、视图切换与 Split 同步，必须共用同一个末端函数。
  - Source 不加留白，见 #notices。

<a id="drag-selection-autoscroll"></a>
### 拖选自动滚动（USER 批准 2026-11-27）

- 适用于在 Source 或 Preview 正文上按下左键开始的选区拖动；滚动条、块内横向滚动条与复制侧条的拖动不在此列。
- 拖动期间选区活动端跟随指针：指针坐标先夹到该窗格的内容矩形内再命中，指针离开窗格或窗口不冻结选区。
  - Source 的命中落在可见行内：指针高于第一个或低于最后一个可见视觉行时取该行，不取它所在整条折行段落的开头或末尾；拖选只改选区，不因显露光标而滚动视口。
  - Preview 的已接纳帧在该处没有可选内容（如满屏分隔线）时，活动端保持不动，不跳到文首；Shift 加按下同理。
- 指针越过该窗格内容矩形的上边或下边时，只在垂直方向滚动该窗格；指针在窗格内不滚动，横向不自动滚动。
  - 速度按窗口 DIP 计（不随 Content Zoom 缩放）：每越界 1 DIP 为每秒 10 DIP，限定在 50–2000 DIP/s。
  - 静止的指针不产生事件，所以滚动由事件循环约 16 ms 一次的唤醒驱动；两次唤醒之间的其他事件不滚动。每次按距上次滚动的实际间隔计算位移，间隔按 100 ms 封顶。
  - 每次滚动后按当前指针重新命中并延伸选区。Preview 命中使用已接纳帧的几何。Preview 一次只滚一步：上一步滚动的帧被接纳（其偏移等于窗格偏移）之前，唤醒顺延一个周期，等待的时间在下一步补上（仍受封顶）；过期回执不放行。
  - 滚动经既有的窗格滚动路径，Split 同步照旧；Source 的像素滚动停在最后一屏（整篇装得下或只有一个折行段落时也是）。到文首或文末、一次唤醒后视口与活动端都没有变化时停止唤醒，指针再移动时恢复。
  - Preview 中按在链接上的按压，一旦视口因自动滚动移动即算拖动，松开不打开链接。
- 正文组字期间，Source 的拖选与自动滚动都暂停，也不为它唤醒（`07` #ime-semantics）。组字结束、它的 `Commit` 也处理完后仍按住则继续：
  指针在暂停期间移动过时按当前位置重新命中一次，没动过则不重新命中，以免选中刚写入的文字；滚动从此刻重新计时，暂停的时间不计入位移。
- 松开鼠标、失焦、切换视图或视口尺寸变化（含最小化）时，选区拖动与自动滚动一起结束（与滚动条拖动相同）；窗口不接受编辑时（输入被停用的当时，或其后的唤醒、松开、移动）同样结束。
- 自动滚动只改变视口与选区活动端，不改变 canonical text、generation 或 dirty。
- 验证：无窗口 shell 测试用受控时钟，覆盖两个窗格的上下越界、静止指针持续滚动、窗格内不滚动与上述结束方式。

<a id="notices"></a>
### 提示条（Phase 17，USER 批准 2026-11-14）

Phase 17 M1 起，提示由本节的提示条呈现，取代原先只画在 Source 窗格底部的单一诊断文字。状态模型与叠放、替换、到期规则见 `04` #notice-state。

- **呈现。**
  - Shared Desktop 在窗口底部画一条浮层，高 34 窗口 DIP，与顶部控制区一样不随 Content Zoom 缩放。
  - Source、Preview、Split 都可见，Split 下横跨两个窗格。
  - 提示条不参与 Source 或 Preview 的排版，也不进入它们的重绘判断。
- **工具栏标记。** 存在未解除的保存故障时显示；点击后再显示 30 s 故障文字。
  - 标记在右侧按钮组左边的固定槽位（12 DIP）里，任何合法窗口宽度都保留这个槽位，不与其他控件重叠；
    最窄（220 DIP）时 9 个按钮各约 21.8 DIP（USER 2026-11-17）。
  - 没有故障时槽位为空，作为工具栏拖动区。
- **按钮。**
  - 由派生层的待决定提示给出，按可用选项画 F6/F7 按钮；不再查找文字中的 `[F7`。
  - 任何定时提示显示期间，待决定的按钮都保留。
  - F6/F7 按键语义不变。
- **类别与时长。**

  | 层 | 类别 | 时长 |
  | --- | --- | --- |
  | 定时 | 成功 | 3 s |
  | 定时 | 提醒 | 5 s |
  | 定时 | 重要提醒 | 30 s |
  | 定时 | 故障展示 | 30 s；标记保留到之后某次保存成功 |
  | 派生 | 待决定 | 不过期 |
  | 派生 | 进行中 | 由同一操作的结果结算 |

- **归类规则**（规范性；实施时每个发出点都按此归类）：
  - **成功：** 用户主动操作已完成，且结果不在屏幕上。包括：
    - 复制、手动保存、导出完成、“保留本地”成功；
    - 冲突因外部文件复原而解除；
    - 替换计数与分隔符转换计数。
  - **提醒：**
    - **拒绝：** 前置条件不满足，例如输入法组字中、已有同类任务、队列暂不可用、须先解决冲突或恢复才能隐藏或退出、恢复或保存进行中请稍候。
    - **可立即重试的失败：** 窗口拖动、缩放、置顶、透明度、显示、隐藏，打开链接或位置选择器，复制，查找替换。
    - **信息性变化：** 外部内容已载入、撤销历史已清空、物理清理延后。
  - **重要提醒：** 涉及用户数据或需要用户处理的失败。包括：
    - 导出失败；图片粘贴或整理失败；受管图片缺失；
    - 外部文件读取或协调失败；恢复相关失败；
    - 配置损坏、无法读取或无法保存；启动降级与启动警告；文件监视不可用；
    - 退出取消或超时；预览构建失败或 worker 不可用；
    - 托盘不可用、工具窗口身份失败；
    - 绘制、呈现、表面尺寸等技术性失败。
  - **故障展示：** 只用于 `SaveState.unresolved_failure`，即保存失败与持久化工作线程停止。
  - **派生层：** 待决定与进行中提示由状态派生，原有的对应发出点不再单独发提示。
  - 不能归入上述任何一类的新发出点，按重要提醒处理。
- **文字。** 提示用中文说明发生了什么、内容是否受影响；系统或依赖给出的原始错误只作为补充附在后面，不得单独成为提示。
  内部枚举名不出现在提示里（USER 批准 2026-12-22）。
- **例行自动保存静默。** 防抖、失焦、收进托盘触发的保存，进行中与成功都不显示；失败照常进入故障展示。
- **定时。** 每条定时提示设一次定时唤醒，走共享调度器的注入时钟（`03`）；没有动画。
- **遮挡。** 提示条浮在内容之上。
  - Preview 有文末留白（#vertical-scrollbars）。
  - Source 不加留白：定时提示可暂时盖住最后一行；待决定提示不过期，会持续盖住，与现状相同（USER 2026-11-14 接受）。

<a id="theme-opacity-and-content-zoom"></a>
### 主题、透明度与内容缩放

- 三态：Light / System / Dark；三态滑块 ☀ / ▣ / ☾。
- 首次默认 System（USER 决定 2026-12-22）；已写入 config 的选择不变。System 跟随系统的应用主题（Windows、macOS），
  运行时变化立即响应；从 Light 或 Dark 切到 System 时立即采用系统当前的主题。
- 写入 config；不提供主题编辑器/自定义颜色/主题文件。

内容缩放为 50–300% 的呈现状态；Source、Preview 与 Split 必须共享同一缩放投影，
缩放不得改变 canonical Markdown、generation 或持久化 authority。具体文本布局与命中合同见
`06_markdown_math_rendering.md` 与 `07_editor_and_ime.md`。

### 透明度

- 作用整窗（背景、文字、公式、图片、控件、阴影）。
- 40–100 整数 slider（步长 1）+ 整数输入框；默认 96；越界 clamp；非整数不提交。
- 拖动实时预览；仅在松开滑块、Enter、输入框失焦时写配置（不逐步写盘）。

<a id="dock-auto-hide"></a>
### Dock 与自动隐藏

- 支持边缘：左、右、上。**不支持底部**（避免任务栏冲突）。
- 吸附：松手时根据释放窗口 rect 与候选显示器工作区计算 Left/Right/Top 三个合格边缘
  的 DIP 距离；最近合格边缘 ≤ 24 DIP → `DockedExpanded(edge)`，保留 2 DIP 感应条
  （顶部吸附时条宽=窗宽；左右吸附时条高=窗高）。
- Bottom 永不参与候选，也不得因为它更近而阻止合格的 Left/Right/Top。
- 只有候选距离相差 ≤ 1 DIP 时使用 `Top > Left > Right` 决胜；非 tie 必须由最近边缘胜出。
- 捕获后若窗口仍聚焦，保持展开；后续收起仍只由既有 700 ms 失焦、手动或 Esc 规则触发。
- 拖离边缘 > 16 DIP → Floating。
- 焦点规则：获得键盘焦点后禁止自动收起；IME composition 期间绝不收起；
  鼠标临时离开不触发收起。
- 失焦 700 ms → 收起（前提：未重新聚焦、未拖动、无内部弹出控件、无冲突/恢复提示）。
- hover 感应区 100 ms → 展开；仅 hover 未获焦时，鼠标离开 500 ms → 收起。
- 手动收起按钮：无条件立即收起。
- Esc 按下列顺序判定，第一个适用的行为消费它；Shift、Ctrl、Alt 等修饰键不改变判定，按住时每次 key-down 各自判定：
  1. 透明度弹层打开：关闭弹层；数字输入中未提交的值丢弃，透明度恢复为已提交值。
  2. 恢复待处理、资产对账进行中，或窗口当前不接受编辑输入（如退出进行中）：不处理。外部修改冲突不在此列。
  3. 编辑区或 Search 字段的 IME composition 进行中：只取消 preedit。
  4. Search 打开：关闭 Search。
  5. Preview 获焦且有 Preview 选区：清除选区。
  6. 其余情况：按本节 dock 规则立即收起；Floating 窗口不因 Esc 触发边缘收起。
- 动画：展开/收起 140 ms ease-out。
- 感应条收起与未聚焦 hover 展开期间可使用独立的临时 topmost；它不得改变用户配置的
  Always-on-top，也不得写入 config。进入展开路径时已聚焦、拖动、隐藏到托盘时必须撤销临时状态。手动收起状态及其收起动画期间恢复焦点（如切回原桌面）
  不撤销，也不因此自动展开（USER 批准 2026-11-10）。
- Always-on-top / Pin 与 Dock reveal/collapse 状态严格正交。configured topmost、temporary
  sensor topmost 与 effective Windows topmost 只决定 Z-order，禁止进入 auto-hide predicate。
  在相同 focus、IME、drag、resize、popup、pointer 与 timer 输入下，Pin ON/OFF 的
  DockRevealState transition 必须完全相同；Pin ON 仍执行 700 ms 失焦收起、100 ms sensor
  reveal、500 ms 未聚焦 hover-leave 收起以及立即 manual/Esc 收起。Floating 无论 Pin 状态
  都不因普通 focus loss 执行 edge auto-hide。
- HiddenToTray、DockedCollapsed 与未聚焦 hover 展开状态不得接受编辑 mutation。
- 编辑冻结对每个入口相同：恢复待处理、资产对账进行中、等待隐藏、退出进行中，以及上一条的状态下，键盘、IME、工具栏 `$` 与查找面板的
  替换都不改正文，被拒绝的剪切不写剪贴板，被拒绝的粘贴不读剪贴板。判定由 `AppSession` 在提交编辑前统一执行，入口自己的提前判定不能代替它。外部冲突与恢复的
  选择（F6 / F7 与通知条按钮）不是普通编辑，不受此限；后台回执提交的修改（图片粘贴、载入外部）按各自的 generation 判定。

<a id="tray-lifecycle"></a>
### 托盘生命周期

- 托盘菜单只有：显示/隐藏、置顶、退出。不加新建/打开/最近/设置/关于/更新/同步。
- 纸张窗口关闭按钮 = Hide to tray，不退出进程。
- dirty Close 必须先冻结编辑并保存最新 generation；保存成功后才隐藏，失败则保持窗口
  可见并恢复编辑。图片粘贴/资产事务未收敛时必须等待其完成后再保存。
- 真正退出来自托盘“退出”；macOS 另有聚焦时 Cmd+Q 与系统终止请求（注销、关机），走同一退出屏障（macOS 实现映射）。屏障：先等待/收敛资产粘贴事务 → 保存最新 canonical generation
  → 安全 GC → 保存配置 → 释放 mutex → 清理已确认无用的临时文件。GC 与配置两步完成时都重新核对 note：此时仍需保存（如监视器
  发现文件被外部删除）则回到保存这一步，不带着未保存的 note 退出。出现未答复的外部修改冲突时取消退出，交还用户。
- 退出保存失败：显示明确错误、保持运行、不静默退出、不丢内存文本。
- 退出因 canonical note 保存失败而取消时，窗口进入"退出已取消：保存失败"状态，只由这一结果建立（退出被守卫阻止、粘贴
  事务未收敛等其他取消原因不建立也不改变它）。一次完整的主线程事件处理（回执确认与待处理任务的合并 / 丢弃、文档与持久化
  状态提交、协调动作、必要的重新提交，以及退出屏障产生的后续效果）结束后，若退出屏障对 note 的判定
  `dirty || durability_required || note_save_in_flight` 为假，则清除该状态。接受外部 durable 内容（载入外部）时一并解除
  被它取代的缺失文件重建义务（`05` #external-change-conflict 的"载入外部"与"外部删除"）。
- 窗口标题由唯一函数按优先级生成：恢复选择未完成 → `StickyMD * — 退出已取消：保存失败` → 外部修改冲突 → dirty → 公式错误
  悬停提示 → 普通。主窗口无标题栏，标题通常不可见；用户可见的错误经 #notices 的提示条呈现。该状态与标题供 exact
  自动化判定退出取消的因果；提示条不改变本条的窗口状态与标题函数。

<a id="session-end"></a>
### Windows 会话结束（USER 批准 2026-12-25）

注销、关机与重启是 `05` 的立即保存点。macOS 走退出屏障（#macos-adapter-mapping）；Windows 只补一次限时保存，不阻止关机。

- `WM_QUERYENDSESSION` 不处理：照常同意，也不为它保存，因为此后会话仍可能不结束。
- 会话确定结束（`WM_ENDSESSION`，`wParam` 为真）时，正文还没有落盘就立即保存最新 generation；窗口过程在这条消息里等到没有保存在进行，
  等待的预算为 3 秒，低于系统文档给出的 5 秒。保存成功、失败或被拒绝都算答复；超时则照常返回。
- 任何一次保存失败后都不自动再写，即使失败的是请求之前就在进行的那次、最新正文还没有试过：某些替换失败之后现场不明确
  （`05` 的 1176、1177），会话结束不在其上再发起保存。用户此前已选“保留本地”、正等前一次保存结束的，照常接着提交。
- 只保存正文：不清理图片、不写配置，未提交的组字不写入，也不退出进程，进程由系统结束。
- 未答复的外部修改冲突与恢复选择不因此代替用户决定：不提交新的保存，本地未保存的文字随进程丢失；已在进行的保存仍等它结束。
- 等待期间只把 winit 的用户事件（回执与宿主信号）交给壳，其他已投递的消息与键鼠输入留在队列里，以免打开菜单或进入移动循环。
  其他线程直接发送的消息仍由系统派发，其耗时不受预算约束；等待期间再次收到 `WM_ENDSESSION` 立即返回，不另起一次等待。
  还在系统输入队列里、尚未进入正文的按键不在保存范围内。
- 事件循环正忙（如导出对话框开着）时等不到答复，等满时限。因此打开导出对话框之前先把未落盘的正文交给 I/O worker。
  已知限制：若那时另一次保存恰好还在进行，最新正文要等对话框关闭、回执处理之后才写入。

<a id="tool-window-identity"></a>
### 主窗口身份与可达性

- 主窗口是无任务栏项、无 Alt+Tab/Win+Tab 切换项的 Tool Window，但仍可通过点击获得
  键盘焦点并支持 IME；禁止设置 `WS_EX_NOACTIVATE`。
- 优先使用 winit 的 skip-taskbar 能力；若实测不足以同时满足任务栏与切换器身份，
  平台 adapter 可在首次显示前设置 `WS_EX_TOOLWINDOW` 并清除冲突的 `WS_EX_APPWINDOW`。
- 当前锁定的 winit 0.30.13 在 Windows 上以 taskbar API 实现 skip-taskbar，并会在
  `set_visible` / `set_minimized` 的样式投影中重写扩展样式。因此，托盘已建立时，平台
  adapter 必须在这些 winit 操作完成后重新断言 Tool Window 身份并读回验证；失败时恢复
  普通任务栏入口，禁止留下不可恢复的隐藏窗口。
- Tool Window 身份是固定平台不变量，不进入 ConfigState/WindowState。
- 窗口必须始终可由当前可见窗口、2-DIP sensor、托盘和同目录第二实例唤醒四条路径恢复；
  在采用不可从任务栏恢复的身份前，托盘可达性必须已建立。Tool Window 不改变 Close/Quit
  生命周期、dock、topmost、透明度或焦点规则。

<a id="single-instance"></a>
### 单实例唤醒

Windows：同一 canonical 目录第二个实例：通知第一实例显示并激活，自己立即退出。macOS 以 Note Root 判定，第二实例尝试唤醒后退出，唤醒尽力而为（`05` #note-root）。

### 固定视觉效果（不可配置）

小幅圆角、轻微窗口阴影、140 ms 滑入/滑出动画、Light/Dark 固定纸张背景、
控件 hover 动画、1 DIP 分栏分隔线、适度内边距。
禁止：Acrylic、Mica、毛玻璃、动态背景、主题市场、背景图片。

---

## 多显示器契约

v1 一级需求，必须覆盖：左右排列、上下排列、负坐标、混合 DPI、主显示器切换、
运行中拔显示器、睡眠/唤醒重枚举、远程桌面显示配置变化。

### 配置保存（不只保存绝对坐标）

```text
monitor_identity、dock_edge、offset_ratio、width_dip、height_dip、
floating_x_ratio、floating_y_ratio
```

### 目标显示器不存在时

1. 恢复到主显示器。
2. 保证窗口完全位于工作区内。
3. 保留原尺寸，除非大于新工作区。
4. 原 dock 状态在主屏相同边缘恢复。
5. 不允许窗口留在不可见坐标。

<a id="display-return"></a>
### 目标显示器回来时（USER 批准 2026-12-24）

便签有一块**所属显示器**，就是配置里的 `monitor_identity`。它不在时便签只是暂时放在别的显示器上，所属显示器不变；它回来后，便签自动
回到那里，恢复原来的位置、尺寸和贴边状态。两个宿主共用这条规则，由窗口状态机执行；所属显示器只存这一处。

- **认屏**：只比较 Monitor Identity（`01`），不比较坐标、顺序或名称。
- **放置**：按保存的比例、DIP 尺寸和贴边，在那块显示器当时的工作区与缩放下重新计算；放不下时只收小这一次的窗口，不改保存的尺寸。
- **改变所属显示器**：只有用户拖动便签或改变它的大小，并且结束时它确实变了，才以结束时所在的显示器、位置、尺寸和贴边为准，之后不再回去。
  - 改变大小与拖动同样算（USER 确认 2026-12-24）。
  - 便签暂放着，或因放不下而收小时，按下又松开，四条边与按下时（其间显示器变化移动过它，则与移动后）相比都不到 1 DIP，不算；
    所属显示器、位置和尺寸都不变。
  - 收起、展开、隐藏到托盘、显示、置顶，以及系统或其他程序移动窗口，都不算。
- **退出并重启**：配置格式不变，暂放期间不改写所属显示器。启动时它不在，仍按上一节放置，它回来后照样回去。
- **时机**：只在显示器变化、唤醒或窗口缩放变化的信号到来时处理，不轮询。每次都从所属显示器重新算起，所以可以反复断开与接回。
- **回来时便签正在使用**：
  - 正在拖动或改变大小：以结束时的结果为准。
  - 正在输入或组字：立即移动，不改变正文、焦点和 composition。
  - 正在播放收起或展开动画：动画结束，便签在那块显示器上展开，再按自动隐藏规则收起。
  - 在托盘里：保持隐藏，下次显示时出现在那块显示器上。

### DPI

- manifest 声明 PerMonitorV2。
- 跨显示器移动重算 scale；公式 cache key 含 DPI；图片按设备像素绘制；
  IME 候选 rect 用物理坐标；docking 存 DIP；2 DIP 感应条按显示器 scale 转换。

---

<a id="windows-adapter-mapping"></a>
## Windows 实现映射（adapter 内细节，可替换）

| 契约能力 | 参考实现手段（非契约） |
| --- | --- |
| 整窗透明度 | `WS_EX_LAYERED` + `SetLayeredWindowAttributes`（alpha 0–255） |
| 窗口圆角 | DWM 窗口属性 |
| 显示器身份 | `QueryDisplayConfig` + `DisplayConfigGetDeviceInfo` 设备路径稳定哈希 |
| 单实例 | 本地命名 mutex / event：`Local\StickyMD.Mutex.<dir-hash>`、`Local\StickyMD.Show.<dir-hash>` |
| 原子替换 | existing target：temp `FlushFileBuffers` 后 `ReplaceFileW(flags=0)`；new target：`MoveFileExW(WRITE_THROUGH)`；1175/1176/1177 fail closed，不做 blanket fallback |
| 文件剪贴板 | `CF_HDROP` |
| 放弃当前组字（`07` #composition-kept） | `ImmNotifyIME(NI_COMPOSITIONSTR, CPS_CANCEL)`；窗口没有输入上下文时什么也不做 |
| 链接打开 | Windows Shell |
| 系统主题变化 | 主题变化事件/注册表监听 |
| 显示器变化 | 主窗口子类接收 `WM_DISPLAYCHANGE` 与 `WM_POWERBROADCAST`（`PBT_APMRESUMEAUTOMATIC`），转 `DisplayTopologyChanged`；系统直接发送到窗口过程，winit 的消息钩子收不到 |
| session shutdown（#session-end） | 主窗口子类接收 `WM_ENDSESSION`，等待期间用 `PeekMessageW` 只取 winit 的唤醒消息并派发；消息名取自锁定的 winit 0.30.13，升级 winit 时由真实事件循环的测试核对 |
| 外部文件监听 | notify 的 Windows backend；回调只发轻量事件 |

这些手段是实现选择；更换实现不改核心契约。

<a id="macos-adapter-mapping"></a>
## macOS 实现映射

USER 批准（2026-11-10，[决定报告](../report/2026-11-09-macos-platform-decision.md)）。平台：`02` macOS 节。

| 契约能力 | 手段 |
| --- | --- |
| 主窗口身份 | `ActivationPolicy::Accessory` + `LSUIElement`，对应 Tool Window；托盘创建失败时切回 `Regular`（`restore_ordinary_entry`） |
| 多桌面 | `canJoinAllSpaces \| fullScreenAuxiliary`。默认行为下在别的桌面唤醒，窗口取得焦点但不可见，禁止使用 |
| 窗口与显示器坐标 | 所有显示器共用一个坐标：主屏左上角为原点，y 向下，1 点 = 2 单位，各显示器的缩放都报 2，与真实 backing scale 无关。winit 按各显示器自己的缩放换算位置，缩放不同的两块屏会重叠，不用于定位。画布与指针仍用窗口的真实缩放 |
| 工作区 | `NSScreen.visibleFrame`；显示器身份 `CGDisplayCreateUUIDFromDisplayID` |
| 显示器变化 | `NSApplicationDidChangeScreenParametersNotification` 转 `DisplayTopologyChanged`。全部显示器休眠时读到的列表为空，`MonitorSource` 报不可用，窗口保持原位，醒来后再次恢复；此时启动按“没有可用的显示器”停止 |
| 整窗透明度 | `NSWindow.alphaValue` |
| 置顶 | winit `AlwaysOnTop`（floating level） |
| Top 收起 | 窗口保持原尺寸，上移到**屏幕顶边**外露出 2 DIP，层级在菜单栏之上（`mainMenu + 3`）；展开动画结束后降回。其余两边与 Windows 相同 |
| Top 悬停 | 展开窗口在菜单栏下方，与感应条隔着菜单栏高度。悬停展开期间（含展开动画），窗口上方到屏幕顶边的区域算作窗口内，用 `NSEvent` 全局监听判断，不轮询 |
| 托盘 | `tray-icon` 在事件循环启动后（`NewEvents(Init)`）于主线程创建 |
| 唤醒 | 第二实例经 socket；再次打开 bundle 经 reopen Apple Event（winit 不上报，宿主注册）；`focus_window`。唤醒尽力而为：两个不同键的安装副本同时运行时，系统可能把 reopen 投递给另一个进程，显示的是另一张便签的窗口；这一项只记录观察，不作发布门（`05` #note-root） |
| 单实例 | Note Root 句柄的 `flock`（`05` #program-directory-identity） |
| 光标闪烁 | `CaretOverlay` 实现为 `CALayer` sublayer，闪烁不产生帧；普通帧由下行的 IOSurface 呈现器提交。显示时给图层挂离散的不透明度关键帧动画（亮、灭各 550 ms，无限循环），由系统合成器播放，app 不按闪烁周期唤醒；每次显示从“亮”重新开始（USER 批准 2026-11-10） |
| 文件剪贴板 | `NSPasteboard`（`08` macOS 节） |
| 放弃当前组字（`07` #composition-kept） | 向 winit 的视图发送 `unmarkText`，它清除标记文字并调用 `discardMarkedText`；视图没有 `inputContext` 时什么也不做 |
| 保存对话框 | `NSSavePanel.runModal`，主线程阻塞 |
| 链接打开 | `NSWorkspace` |
| 系统终止 | 宿主给 winit 的 application delegate 补 `applicationShouldTerminate:`，返回 `NSTerminateLater`，走共享退出屏障：成功回 `YES`，保存失败回 `NO`。有模态窗口时 `abortModal`（导出按取消处理）并回 `NSTerminateCancel`，退出屏障在对话框退栈后运行。保存对话框弹出前须把 `preventsApplicationTerminationWhenModal` 设为 `NO`：它默认为 `YES`，此时 AppKit 不询问 delegate，请求到不了这里（USER 批准 2026-11-12，见 [RISK](../report/RISK-macos-modal-termination.md)）。注销与关机时，loginwindow 过了不可撤销点才向 UI Element 应用发这个请求，且不等回复，回 `NO` 或 `NSTerminateCancel` 都拦不住注销；随后 launchd 对仍在运行的进程发 SIGTERM，约 1 s 后发 SIGKILL（VM 注销实测；关机未测）。宿主把 SIGTERM 的处置设为忽略，改由主队列上的信号源在主线程接收，按同一路径处理（有模态窗口时先 `abortModal`，再走退出屏障），没有回复要发。SIGTERM 发起的退出期限为 5 s，约束的是没有 SIGKILL 跟进的 SIGTERM（如 `kill`）：每次退出只设一次，已有系统请求的期限时不另设，退出结束时撤销（USER 批准 2026-11-12，见 [RISK](../report/RISK-macos-logout-ui-element.md)）；屏障超时：笔记尚未安全时取消共享退出状态（系统请求另回 `NO`）；已安全时剩余的尽力项记为失败，立即退出 |
| Cmd+Q | 窗口聚焦时走同一退出屏障（图标不可见时托盘这条路径不存在） |
| 系统主题 | winit `ThemeChanged` |
| 帧呈现 | `Host::presents_frames` 为真（`06` 帧呈现）。宿主在窗口根图层下建一个子图层：锚点 (0,0)、`geometryFlipped`、左上对齐、不透明，每次提交时同步根图层的 bounds 与缩放。整帧转成 BGRA 写进 IOSurface，再设为子图层内容。缓冲规则如下：<br>• 最多 3 个；色彩空间取 deviceRGB 的属性表（本机序列化为 sRGB），颜色匹配与 softbuffer 图像的 deviceRGB 一致，由单元测试固定；<br>• 只写既不是当前内容、也不在合成器使用中（`IOSurfaceIsInUse`）的一个；<br>• 没有可写的且已满 3 个时，本帧暂缓；<br>• 换尺寸时先建好并写好新缓冲，再替换内容；<br>• 创建、设置色彩空间或加锁失败都报告为失败，不崩溃，旧内容保留。<br>（USER 批准 2026-11-14，[方案 B 报告](../report/2026-11-14-macos-plan-b-iosurface.md)） |
| 隐藏时的帧存储 | `Host::releases_hidden_frames` 为真：`ReleaseHiddenCaches` 之后整窗画布缩为 1×1，`hidden_frames_released(true)` 让呈现器释放全部 IOSurface、清空图层内容；分配器的备用块另由 `Host::preview_frames_wanted` 控制，隐藏时随之停用（`10`）；隐藏期间不绘制、不提交预览任务（已在 worker 中的任务见 `10`）、不重建帧存储；`ShowWindow` 先 `hidden_frames_released(false)`，按窗口尺寸重建并尝试完整提交一帧（失败仍显示，并请求重绘），再 `show`；显示失败（回到 `HiddenToTray`）的 `ShowRejected` 再次释放，聚焦失败的不释放。Windows 不释放（USER 批准 2026-11-13，`10` macOS 门，[报告](../report/2026-11-13-macos-memory-optimization.md)） |

**托盘不可用：** 创建失败时走无托盘路径（Failure Paths），策略切回 `Regular`。创建成功但图标被系统或用户隐藏时无法可靠发现，隐藏仍然允许，因为再次打开 `.app` 能发出 reopen。

**备选：** 顶部贴边出现兼容性问题或不好的遮挡关系时，改成收起为半透明小方块（USER 2026-11-10）。收起半透明另行细调，当前不实现。

---

## Inputs

窗口/键鼠/焦点/显示器事件、托盘菜单动作、Set* intent 与 coordinator capability request。

## Outputs

平台事实/回执、window::placement/VisibilityState 的协调结果、配置提交请求与第二实例唤醒
信号；adapter 自身不得决定业务状态。

## State Changes

WindowDockCoordinator/LifecycleCoordinator 是窗口业务状态的 mutation owner；Shell 只提交
事件并呈现结果，Windows adapter 只执行已批准的窗口/IPC/monitor 操作并返回结果。

<a id="windows-shell-failure-paths"></a>
## Failure Paths

| 场景 | 行为 |
| --- | --- |
| 显示器消失 | 主显示器恢复 + 完全可见 |
| 动画中断 | 收敛到最终状态 |
| 托盘创建失败 | 记录错误并保持窗口可用；关闭按钮降级为同一安全保存/GC/config 退出屏障 |
| 唤醒 IPC 失败 | 第二实例安全退出，不启动重复会话 |
| DPI 异常 | 按 100% 兜底，窗口仍完全可见 |
| 窗口启动无法完成（事件循环、窗口或绘制表面无法创建，没有可用显示器，工具窗口身份无法建立） | 提示原因，先移除托盘图标，进程以失败退出码结束；笔记不变 |
| 启动时透明度或置顶无法应用 | 窗口继续可用，提示条以重要提醒说明原因（#notices；恢复选择的按钮保留，USER 2026-11-17 删去原先占用状态行时改用对话框的规定）；置顶的原生位记为未知，按运行时的失败规则可重试 |

## Configuration

窗口/主题/透明度/置顶 → ConfigState（见 `04`）；24 DIP 捕获、1 DIP tie、16 DIP
detach、2 DIP sensor 与 100/700/500/140 ms 时间常量为固定内部参数。

## Lifecycle

启动：解析 canonical Program Directory（macOS 再判定 Note Root，`05` #note-root）→ 单实例 → Writable check → 载入 config →
恢复检查/载入 note → reconcile → 窗口+托盘。第二实例在任何 durable bootstrap 前退出（macOS 安装版加锁前的空目录例外见 `05`）。
运行：Close→HiddenToTray；Tray Show→恢复；Tray Quit→清理退出。

## Extension / Replacement Points

平台 adapter 整体可替换；winit 与 Win32 的职责分界在实现阶段按“winit 优先”裁定。

## Performance Critical Paths

空闲时 event loop 进入 wait（见 `10`）；动画期间短暂 request redraw。

## Verification

- 真实桌面与人工验证的归属：本章的 Esc 行为表、垂直滚动条、透明度与退出保存失败条款，以及 Phase 8 验收矩阵中 Mode 为
  Manual 的每一行，按断言与参数映射到 Phase 12 人工项场景、G3/G4 exact 自动化、源码级自动化、单元测试、经 USER 批准的退役，
  或尚未落实的具名缺口（`11` 的人工义务映射；缺口由 readiness 列出，映射不等于覆盖完成）。Esc / 手动收起的 reducer 由 Phase 8 自动化持有，真实键盘与按钮入口由 G4 exact 自动化持有；
  透明度四档的整窗视觉归 P12-M22；dock、DPI、主题、双显示器、拔线、sleep/resume、RDP 的视觉与真实交互归对应的 P12 人工项。
- property：任意窗口几何变化后窗口仍在至少一个工作区内。
- 验收：AC-019..AC-029、AC-033..AC-036。

## Non-Goals

底部 dock、多窗口、系统级全局热键 v1、开机启动 v1、窗口管理增强（贴角、四分区等）。
