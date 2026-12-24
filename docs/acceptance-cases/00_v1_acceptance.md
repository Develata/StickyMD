# 00_v1_acceptance.md - StickyMD v1 验收案例

> 验证合同投影。契约依据见 `docs/plan/`；本阶段只定义，不实现测试。
> 案例 ID 不复用；本表与 `docs/coverage-matrix.md` 保持同步。
> 当前逐阶段自动化/人工状态见同目录 `phase-XX.md`；不得从本文件的案例存在推断 PASS。

---

## AC-001 Portable First Launch

### Preconditions
空的可写目录，含 `StickyMD.exe`，无 `note/`。

### Action
首次启动程序。

### Expected
自动创建 `note/note.md`、`note/config.toml`、`note/images/`、`note/.trash/`；
窗口以默认源码模式、System 主题（明暗与系统当前的应用主题一致）、96% 透明度出现并可输入；不写任何程序目录外位置。

### Failure Signals
写入失败却静默继续；fallback 到 AppData/Registry；目录不可写时未提示即创建 UI。

---

## AC-002 Source Editing

### Preconditions
已启动，源码模式。

### Action
输入中英文混排文本、使用常见编辑快捷键、滚动。双击、三击并拖动；按词移动、选择、删除；PageUp / PageDown；在列表项与空列表项里按回车。

### Expected
文本正确插入删除；Caret/selection 明显；仿宋_GB2312 与 Times New Roman 分段正确；
滚动流畅；内容进入自动保存调度。选词、按词、翻页与续列表的结果符合 `07` #common-editing，每次删除或续列表可单独撤销。

### Failure Signals
乱码；光标漂移；快捷键无效；按键可见卡顿；组字期间按词、翻页或续列表生效；代码块里的 `-` 行被当成列表续写。

---

## AC-003 Microsoft Pinyin

### Preconditions
微软拼音为活动输入法。

### Action
exact-candidate G4-06 执行 `07_editor_and_ime.md` 中可客观判断的真实 profile 功能矩阵；人工只观察
候选窗是否真实出现、是否位于 caret 附近，以及遮挡、字体、动画、透明度和不同 DPI 的视觉质量。

### Expected
自动化功能矩阵通过，候选窗视觉矩阵由人工明确判定。

### Failure Signals
候选框错位；commit 丢字；composition 内容进入 undo；输入期间窗口收起。

---

## AC-004 WeChat IME

### Preconditions
微信输入法为活动输入法。

### Action
同 AC-003 的自动化功能矩阵与人工候选窗视觉矩阵。

### Expected
13 项全部通过。

### Failure Signals
同 AC-003。

---

## AC-005 Autosave

### Preconditions
已有输入内容，窗口聚焦。

### Action
停止输入约 650 ms；另测：窗口失焦、隐藏到托盘。

### Expected
debounce 后自动落盘；失焦/隐藏触发立即保存；`note.md` 为完整合法 UTF-8；
连续输入不断重置期间不产生中间坏文件。

### Failure Signals
半截文件；保存失败无提示；保存阻塞 UI。

---

## AC-006 Manual Save

### Preconditions
有未保存修改。

### Action
按 Ctrl+S。

### Expected
立即保存成功；保存失败时显示明确错误且程序保持运行、内容不丢。

### Failure Signals
失败被静默吞掉；Ctrl+S 无效。

---

## AC-007 External Clean Reload

### Preconditions
buffer 干净（无未保存修改）。

### Action
用外部编辑器修改并保存 `note.md`。

### Expected
自动载入新内容；undo 清空；预览更新；无阻塞对话框；程序自身保存事件不被误判为外部修改。

### Failure Signals
内容未更新；undo 未清空；误报冲突。

---

## AC-008 External Dirty Conflict

### Preconditions
buffer 脏（有未保存修改）。

### Action
外部修改 `note.md`。

### Expected
显示 banner“文件已在外部修改 [载入外部] [保留本地]”；autosave 暂停；
两个选择分别按契约执行（载入外部清 undo / 保留本地原子覆盖，且只覆盖选择时所见的版本）。

### Failure Signals
偷偷覆盖任一侧；冲突期间 autosave 仍执行。

---

## AC-009 Undo Redo

### Preconditions
若干编辑操作已完成。

### Action
连续 Ctrl+Z / Ctrl+Y，直到没有可撤销、可重做的内容；选中几行后按 Tab、Shift+Tab 再撤销；触发 256 条与 4 MiB 上限。

### Expected
文本 roundtrip 正确；分组规则正确（IME commit/粘贴/Enter 独立成条，连续删除合为一条）；撤销删除后恢复的文字不被选中；
超限时淘汰最老条目而非崩溃；重启后历史为空；历史为空时按键无动作、无提示；Tab 缩进、Shift+Tab 减少缩进，选中的文字不被替换。

### Failure Signals
撤销丢失中间状态；超限崩溃；undo 被写入磁盘。

---

## AC-010 Image Paste

### Preconditions
剪贴板含图片（截图、PNG/JPEG/WebP 文件、多文件）。

### Action
Ctrl+V。

### Expected
写入 `images/stickymd-<20hex>.<ext>`；PNG/JPEG/WebP 保留原编码、截图转 PNG；
相同内容去重；写入成功后才插入 Markdown 引用；多图各占一段。

### Failure Signals
写入失败仍插入引用；重复写相同 bytes；引用路径错误。

---

## AC-011 Managed Image Undo

### Preconditions
已粘贴图片并删除其引用。

### Action
Ctrl+Z，再 Ctrl+Y。

### Expected
撤销后图片从 `.trash` 恢复到 `images/` 且引用恢复；重做后再次进入 `.trash`；
预览同步更新。

### Failure Signals
图片丢失；trash 与引用状态不一致。

---

## AC-012 User Image Safety

### Preconditions
`images/` 内有用户手工放入的文件（非 `stickymd-*` 命名）。

### Action
运行 GC 全流程：编辑、删除引用、退出清理、启动清理。

### Expected
用户文件在任何流程后仍然存在且未被移动或重命名；可正常显示与导出。

### Failure Signals
用户文件被删除/移动/重命名。

---

## AC-013 Markdown Preview

### Preconditions
文档含标题、列表、表格、代码块、引用、链接、图片。

### Action
切换到预览/分栏，等待 generation/viewport acknowledgement；对 Times/CJK/Emoji/组合字符/连字、
自动换行、代码块、raw HTML 与混合 BiDi 分别进行单行局部选择、跨行选择、反向选择和复制。

### Expected
各元素正确渲染；表格对齐与滚动正确；代码块 Consolas 无高亮；
链接可点击（http/https/mailto/file）；蓝色 selection 矩形、hit-test byte boundary 与 Ctrl+C 内容来自
同一份 shaping cluster geometry，不能选中或涂抹范围外逻辑行；旧预览在新结果前保持可用。

### Failure Signals
布局崩溃；stale 结果覆盖新结果；预览可编辑；按整段字符/字素比例估算变宽文本；实际复制 range
与蓝框不一致；单行局部选择同时涂抹其它行。

---

## AC-014 Math Delimiters

### Preconditions
文档包含四种 delimiter 的公式、转义 `\$`、code 中的 `$`。

### Action
渲染预览。

### Expected
四种 delimiter 均识别；`$5` 类边界按 Comrak 语义；code 内公式标记不解释；
转义按 parser 结果。

### Failure Signals
自创识别规则；code 内误识别；`$5` 误判。

---

## AC-015 Math Error

### Preconditions
文档含非法公式与超长公式（>64 KiB）。

### Action
渲染预览。

### Expected
不 panic；显示原始文本 + 轻微错误边框 + 图标；hover 时窗口内、公式旁显示简化错误信息；
`note.md` 不被修改。

### Failure Signals
崩溃；源文件被改动；错误无提示。

---

## AC-016 Raw HTML Safety

### Preconditions
文档含 `<script>`、`<style>`、inline HTML、block HTML。

### Action
渲染预览。

### Expected
全部按原文以 code 风格呈现；无脚本执行、无 DOM、无样式应用；用户原文完整保留。

### Failure Signals
任何执行/解释行为；原文丢失。

---

## AC-017 Remote Image No Network

### Preconditions
文档含 `![alt](https://example.com/a.png)`；可监视网络。

### Action
渲染预览并导出。

### Expected
零网络请求；预览显示 alt + 可点击链接；导出保留原 URL。

### Failure Signals
任何 HTTP 请求；下载缓存行为。

---

## AC-018 Export

### Preconditions
文档引用本地 managed 图片、用户图片与 remote 图片。

### Action
Ctrl+Shift+S 导出到目标目录。

### Expected
生成 `my-note.md` + `my-note-assets/`；仅复制实际引用的本地图片；
引用重写为 `my-note-assets/...`；raw HTML 保留；不导出 config/.trash/未引用图片；
工作文档不变。

### Failure Signals
切换了 active document；复制了未引用图片；路径未重写。

---

## AC-019 Left Dock

### Preconditions
浮动窗口释放边缘位于屏幕左侧工作区边缘 24 DIP 内，且左侧是最近合格边缘或 tie 规则胜者。

### Action
松手；随后 hover 感应条；失焦等待。

### Expected
吸附并向左缩入，留 2 DIP 感应条（高度=窗高）；hover 100 ms 展开；
失焦 700 ms 收起；拖离 >16 DIP 恢复浮动。

### Failure Signals
感应条缺失/尺寸错误；计时不符；拖离后仍 dock。

---

## AC-020 Right Dock

### Preconditions
同 AC-019，换右边缘。

### Action
同上。

### Expected
按 24 DIP 最近合格边缘规则向右吸附并保持展开，其余行为同 AC-019。

### Failure Signals
同 AC-019。

---

## AC-021 Top Dock

### Preconditions
同上，换上边缘。

### Action
同上。

### Expected
按 24 DIP 最近合格边缘规则向上吸附并保持展开，感应条宽度=窗宽；其余行为一致。

### Failure Signals
同 AC-019。

---

## AC-022 Input Focus Guard

### Preconditions
窗口处于 dock 展开态，正在输入或 IME composition 中。

### Action
等待任意自动收起计时器到期；鼠标短暂移出。

### Expected
不收起。手动收起按钮仍可收起；Esc 按 `09_windows_shell.md` 的 Esc 顺序处理（composition 中只取消 preedit，
未被消费时收起）。冲突/恢复提示存在时同样不自动收起。

### Failure Signals
输入中收起；composition 被中断；提示被收起吞掉。

---

## AC-023 Tray Lifecycle

### Preconditions
程序运行中。

### Action
点击窗口关闭按钮；托盘“显示/隐藏”“置顶”“退出”。

### Expected
关闭=隐藏到托盘且进程存活；显示=恢复先前状态（含 dock）；
退出=保存→资产事务→GC→配置→释放后结束；保存失败时报错并保持运行。

### Failure Signals
关闭即退出；退出丢数据；托盘出现多余菜单项。

---

## AC-024 Opacity

### Preconditions
打开透明度控件。

### Action
拖动 slider、输入 35/105/96.5、松开/Enter/失焦。

### Expected
40–100 实时预览；越界 clamp（35→40，105→100）；非整数不提交；
仅在松开/Enter/失焦写配置；整窗（含文字公式图片控件阴影）统一透明。

### Failure Signals
拖动过程写盘；部分元素不透明；越界未 clamp。

---

## AC-025 Theme

### Preconditions
主题控件可用。

### Action
切换 Light/System/Dark；System 模式下改变 Windows 主题，包括只改“应用模式”。

### Expected
默认 System；切换立即生效；System 跟随系统且运行时立即响应；选择写入配置。

### Failure Signals
System 不跟随；重启后主题丢失。

---

## AC-026 Same Directory Single Instance

### Preconditions
目录 A 已有运行实例。

### Action
在目录 A 再次启动 `StickyMD.exe`。

### Expected
第一实例被唤醒并激活；第二实例立即退出；不出现双窗口、不出现文件争用。

### Failure Signals
双实例同时编辑同一 note.md。

---

## AC-027 Different Directory Multi Instance

### Preconditions
目录 A、B 各有一份程序。

### Action
同时启动两者并分别编辑。

### Expected
互不干扰：各自编辑各自的 `note/note.md`；托盘与窗口独立。

### Failure Signals
互相唤醒；数据串写。

---

## AC-028 Monitor Disconnect

### Preconditions
窗口 dock/浮动于外接显示器。

### Action
运行中拔掉该显示器；随后重连；另测 sleep/resume 与主屏切换。

### Expected
窗口立即恢复到主显示器且完全可见；原尺寸尽量保留；原 dock 状态在主屏同边缘恢复；
不出现不可见坐标。

### Failure Signals
窗口消失/不可达；恢复后越界。

---

## AC-029 Mixed DPI

### Preconditions
双显示器不同缩放（如 100% + 150%），含负坐标布局。

### Action
在两屏间拖动窗口、dock、输入中文、渲染公式。

### Expected
scale 正确重算；2 DIP 感应条按显示器缩放；IME 候选框位置正确；
公式清晰（cache key 含 DPI）；无模糊/错位。

### Failure Signals
尺寸错乱；候选框错位；公式栅格化模糊或错位。

---

## AC-030 Crash Recovery

### Preconditions
编辑后强制结束进程（模拟崩溃），留下有效 `note.md.tmp`。

### Action
重新启动。

### Expected
检测到 temp：提示“发现未完成保存的内容 [恢复临时内容] [使用当前文件]”；
选择前不覆盖任何文件、autosave 暂停；两种选择均按契约执行；
无效 UTF-8 的 temp 不进入恢复候选。

### Failure Signals
静默覆盖；提示缺失；坏 temp 被恢复。

---

## AC-031 Traditional Clipboard Shortcuts

### Preconditions
Source 或 Split 中编辑器可接收输入；另在 Preview 中存在可复制选择。

### Action
分别使用 Ctrl+C/Ctrl+Insert、Ctrl+X/Shift+Delete、Ctrl+V/Shift+Insert；粘贴分别覆盖
Unicode 文本、图片和文件列表；IME composition 与控件输入焦点下重复边界测试。

### Expected
每组别名进入完全相同的 typed intent 与权限检查；Shift+Insert 保留 Ctrl+V 的
CF_HDROP/图片/文本优先级；剪切写剪贴板失败时不删除 canonical text；Preview 只允许复制。

### Failure Signals
别名绕过 intent；Shift+Insert 退化为 text-only；剪切失败仍删除；Preview 被修改。

---

## AC-032 Content Zoom

### Preconditions
文档含 Source 文本、Preview 段落/表格、公式和本地图片，三种视图均可切换。

### Action
使用 Ctrl++/Ctrl+=/数字键盘加号、Ctrl+-/数字键盘减号、Ctrl+0 和 Ctrl+滚轮；遍历
50/100/300%，切换视图、移动 DPI、重启程序。

### Expected
全局整数缩放范围 50–300%、默认 100%；键盘每次 10%，滚轮每完整 notch 5% 并正确
累计高分辨率增量；Source/Preview/Split 共用并持久化；Shell 不缩放；Document generation
不变、Comrak parse 次数不增加、数学只做必要 raster invalidation、图片缓存仍受预算约束。

### Failure Signals
越界；不同视图各持一份缩放；缩放修改文档/重解析 Markdown；无界 raster；逐滚轮事件写配置。

---

## AC-033 Compact Window

### Preconditions
窗口处于 Source、Preview、Split 各模式，含滚动内容和顶部控件。

### Action
缩小到 220×120 DIP，在三种模式输入/滚动/切换并测试所有边/角 resize 与 dock。

### Expected
默认仍为 520×680；最小为 220×120；Source/Preview 可基本操作；Split 始终 50/50、
分隔线 1 DIP 且不自动切模式；关键控制仍可达，不保留每栏 240 DIP 的硬限制。

### Failure Signals
无法缩到最小；Split 自动变 Source/Preview；控件永久不可达；恢复/吸附几何越界。

---

## AC-034 Tool Window Identity

### Preconditions
托盘已经建立，主窗口可见；另测试 hidden、collapsed 和 focused 状态。

### Action
观察任务栏、Alt+Tab/Win+Tab；从 StickyMD 按 Alt+Tab；点击窗口输入并使用 IME；通过
感应条、托盘和同目录第二实例恢复。

### Expected
主窗口无任务栏/切换器项且 Alt+Tab 可以切走；窗口仍可激活、聚焦和输入，未设置
WS_EX_NOACTIVATE；四条恢复路径有效；Tool Window 身份不改变 Close、dock、topmost 或 config。

### Failure Signals
任务栏/切换器残留；无法 Alt+Tab 离开；点击不聚焦或 IME 失效；隐藏后不可恢复。

---

## AC-035 Dock Capture Semantics

### Preconditions
多显示器工作区已知，含负坐标/混合 DPI；窗口处于浮动态。

### Action
在 Left/Right/Top 24 DIP 内与边角 tie/非 tie 位置释放，另让 Bottom 更近、测试 25 DIP
外、16 DIP detach、聚焦/失焦/手动/Esc。

### Expected
最近合格边缘胜出；仅距离差 ≤1 DIP 时 Top>Left>Right；Bottom 不参与也不阻止其他边；
捕获进入 DockedExpanded，聚焦时保持展开；原 700 ms、手动/Esc、16 DIP detach 规则不变。

### Failure Signals
非 tie 被固定优先级抢走；Bottom 影响结果；24 DIP 使用物理像素；捕获后立即收起。

---

## AC-036 Extended Opacity

### Preconditions
窗口含 Source/Preview、公式、图片、控件并可使用 IME。

### Action
slider/整数输入测试 39、40、70、96、100、101 与非整数；重启验证持久化。

### Expected
40–100 整数范围、默认 96，越界 clamp；整窗统一 alpha；40% 仍可点击/聚焦/输入且不
click-through；100% 清理 layered style；只有 release/Enter/失焦提交配置。

### Failure Signals
仍 clamp 到 70；40% 不可交互；部分内容未透明；100% 样式清理破坏其他 extended bits。

---

## AC-037 Split Semantic Scroll Sync

### Preconditions
Split 显示含标题、长段落、代码、表格、公式与图片的当前 generation；同步配置为默认开启。

### Action
分别在 Source 与 Preview 滚动到顶部、中部和尾部；关闭/重新开启同步；输入使 Preview 暂时
stale 后继续滚动；重启验证配置。

### Expected
当前手势面板单向驱动另一侧到相近 source block，不以原始百分比绑定、不反馈抖动；stale Preview
期间暂停同步；关闭时两侧独立位置可用；默认和持久化值为开启；Document generation 不因同步改变。

### Failure Signals
长图片/公式后明显比例漂移；双向反馈振荡；stale range 被使用；切换开关丢失两侧位置；同步修改文档。

---

## AC-038 Source Literal Find and Replace

### Preconditions
Source/Split 文本包含 ASCII、中文、Unicode 大小写差异、重复与相邻匹配；IME 可用。

### Action
用 Ctrl+F 打开/再次关闭，用 Ctrl+H 展开同一 session 的替换行；测试大小写敏感/不敏感、
Left/Right 输入 caret、Up/Down 与 Enter/Shift+Enter wrap、替换当前、全部替换、Undo/Redo；用鼠标
点击长 query 中部并验证 caret/水平裁剪/候选框位置。在查找后修改文档制造 stale generation，并在
IME preedit 中使用方向键、Backspace、commit/cancel 后尝试替换。面板开着时点回正文输入、复制、撤销，再按 F3、
Ctrl+F、Ctrl+F；全部替换后撤销并继续输入。选中第 4 处命中再打开查找，改短、改长查找词；关闭后再打开，直接打字、
按方向键、按 Backspace，各试一次。

### Expected
只搜索当前 canonical Source；无正则；所有 range 都是 UTF-8 char boundary；文档变化后重算匹配；
Ctrl+F toggle 与 Ctrl+H expand 不创建第二份 session；Find-only 的任何隐藏快捷键都不能替换；
字段文本、mouse hit、caret 与 IME area 共用真实 layout，源码 caret 不穿透面板；替换当前与全部替换
分别只产生一个 canonical transaction/Undo entry；preedit 期间不替换且不污染组合。点回正文后按键与 IME 归正文，
Ctrl+F 先交还键盘、再关闭；全部替换撤销后选区是替换前的选区，不是全文。
打开时当前命中是选中的那处，改查找词从那里往后找；旧内容整段高亮，打字替换它，方向键只取消高亮。

### Failure Signals
打开查找或改查找词后跳回文首的命中；新打的字接在旧查找词后面；搜索 Preview display text 或其他文件；大小写开关错误；stale range 改错文本；全部替换逐项生成
多条 Undo/卡顿；Unicode 被切断；查找会话成为第二份可写文本 authority；caret 飞出输入框；preedit
固定追加到字段末尾；Find-only 通过隐藏 Replace 快捷键删除文本。

---

## AC-039 Dense Formula Readability

### Preconditions
合法公式不超过文档/单公式限制；包含 100 个不同长公式、300% 缩放，以及单屏位图需求超过缓存的场景。

### Action
从首部滚到底部并往返；切换字号、主题、Source/Preview；对可见公式选择复制。
在窄窗口和 Split 下，将超宽独立公式横向滚动至最右端，再回到左端。

### Expected
全部合法公式可逐个阅读；缓存满只影响复用，不产生错误占位。文档高度、基线、锚点与复制
不受回收影响；驻留缓存与单公式临时工作集分别有界，离屏公式不固定持有位图。
超宽独立公式有块内滚动条，首尾均可到达；横移后选择与复制保留完整公式（单独选中时复制不带分隔符的
TeX，`06` #preview-copy-semantics；Phase 17 M3 起）。

### Failure Signals
底部长期显示预算错误；缓存条目已移除但位图仍被全文引用；滚动改变布局高度；反复重排却无法显示。
公式右端被裁掉且无法横向到达；横向滚动后公式背景、选区或命中错位。

## AC-040 Preview Block Horizontal Scrolling

### Preconditions
Preview/Split 包含宽表、长代码行、超宽及短独立公式、表内链接/公式/图片、中文与双向文本。

### Action
横向滚轮、Shift+滚轮、拖动/点击块内滚动条；选择复制、点击链接；随后编辑、缩放或改变窗口宽度。

### Expected
宽度只在目标块内溢出；代码保持原始行。像素、选择、命中和提示使用一致的偏移与裁剪，复制保留完整
内容（取什么文本按 `06` #preview-copy-semantics，与横向偏移无关）。新布局校验或重置偏移；旧帧不恢复旧位置；滚动不修改文档或触发全文重排。
超宽独立公式可从左端滚到右端，背景保持固定；短独立公式居中且不出现横向滚动条。

### Failure Signals
内容画到邻块；选择与文字错位；链接点击偏移；旧帧覆盖新偏移；横向滚动改变文档 generation。

## AC-041 Image Refresh Reuse

### Preconditions
多处引用相同本地图片，含屏幕外图片；图片位图缓存已命中。

### Action
刷新/滚动；外部改变内容但保持尺寸、改变尺寸、删除及重建图片；重复刷新。

### Expected
同轮重复引用复用探测/内容结果；后续轮重新校验内容与存在性。上方图片变化后锚点正确更新；缓存
命中减少重复读取与临时分配，读取仍走受控适配器，临时索引在本轮结束释放。

### Failure Signals
旧内容长期显示；缺失结果跨轮永久缓存；遗漏离屏尺寸变化；为去重长期保留整篇原编码图片。

## AC-042 Reading Position and Preview Following

### Preconditions
超过三屏的文档，含标题、列表、代码块、公式与图片；Split 同步先开后关。

### Action
在 Source 与 Preview 中部、文末各停一处，来回切换视图；切换后滚动、编辑再切回；进出 Split。
在 Split 里于文首、文中、文末打字，并在预览更新前滚动任一侧或关闭同步。在 Preview 用键盘滚动。
选中命中并停放查找，切到 Preview 再切回。

### Expected
新视图的顶端对应旧视图顶端的内容，不先闪出旧位置；没有滚动或编辑的往返回到原来的确切位置。
打字后预览刚好露出光标处，已看得到时不动；同步关闭、手动滚动后不跟随；Source 不被反向移动。
键盘滚动与滚轮、轨道点击到达同一末端。切换不改变 caret、选区、generation 或 dirty。

### Failure Signals
切换后回到文首；往返逐次漂移；预览反复重排；用户滚动后又被拉回；恢复查找时视口跳到命中处。
