# 07_editor_and_ime.md - 源码编辑器与输入法合同

## Metadata

- `Layer`: Capability
- `Status`: Approved Contract
- `Version`: 0.5.0
- `Last Review`: 2026-12-25
- `Scope`: Source 编辑器职责、IME preedit/commit 语义、字体 run、undo 分组、RichEdit fallback 治理

---

## Purpose

定义源码编辑区的行为契约与输入法正确性要求。中文输入法体验是 v1 一级需求。

## Boundary

- 编辑器后端只产生/消费 TextDelta 与选区状态；文本权威始终是 DocumentState。
- 本合约不覆盖 Preview 的选择/复制（见 `06`）。
- Editor、Search 与 preedit 会话属于 Shared Application；原生输入与输入法事件由 Shared Desktop 翻译为规范事件，
  修饰键与快捷键映射由 Platform Host 提供；候选窗定位留给平台接线。Search 组字期间的视图切换守卫、停放/恢复与
  替换边界只有一份实现。

## Owned Objects

`doc::text`（经 delta 修改）、caret/selection/preedit 呈现状态（非权威）。

---

<a id="source-editor"></a>
## Source 编辑器职责

- cosmic-text 布局 + 自绘 caret / selection / preedit。
- viewport 滚动（垂直；水平按需）。
- 垂直滚动条及其视口/交互边界遵守 `09_windows_shell.md#vertical-scrollbars`。
- 拖选：活动端跟随指针（夹在窗格内），越过窗格上下边缘时自动滚动，遵守 `09_windows_shell.md#drag-selection-autoscroll`
  （USER 批准 2026-11-27）。
- 常规快捷键：编辑、Ctrl+C/X/V、Ctrl+Insert/Shift+Delete/Shift+Insert、
  Ctrl+Z / Ctrl+Y、Ctrl+S、Ctrl+Shift+S。传统剪贴板快捷键必须映射到与常规快捷键
  完全相同的 typed intents；Shift+Insert 必须保留文本/图片剪贴板的同一优先级路径。
- Tab 与 Shift+Tab（USER 批准 2026-12-22）：Tab 不得用空格替换选中的文字。
  - 没有选区时，Tab 在 caret 处插入 4 个空格；有选区时，选区触及的每个非空行行首各加 4 个空格。
  - Shift+Tab 不论有无选区，都从触及的每一行行首去掉一个 Tab，或最多 4 个空格；没有可去的就什么也不做。
  - 选区末端恰在某行行首时，不算触及该行。选区两端随所在文字移动，恰在行首的端点留在行首。
  - 一次操作是一个 generation、一个 undo entry。IME composition 期间不执行。
- 没有可撤销或可重做的内容时，撤销、重做什么也不做，也不提示（USER 批准 2026-12-22）。
- 按词、按行、按页的操作见 #common-editing。
- 编辑、外部重载、视口变化或 Split 同步之后，Source 的滚动位置不得越过末端（`09` #vertical-scrollbars）；
  全文放得下时，第一行必须可见（USER 批准 2026-12-22）。
- 一次编辑只排版视口要显示的行，其余行到显示时再排版；进入视口的行立即可见，不留空白。编辑范围含视口顶行时（多行缩进、
  全部替换、撤销），顶行不变；顶行被删掉时，取编辑留下的最后一行（USER 批准 2026-12-23）。
- 剪贴板文本（文件列表剪贴板由平台层补充）。
- 复制成功显示“已复制”成功提示（3 s，`09` #notices；Phase 17，USER 批准 2026-11-14），不修改文档或选区。
  - 正在显示提醒、重要提醒或故障展示时，不显示“已复制”（`04` #notice-state 的入栈规则）；
    复制失败总会显示，同样不修改文档或选区。
  - Preview 复制经同一剪贴板写入回执时遵守同一反馈规则。Source 复制仍原样切片，
    Preview 复制按 `06` #preview-copy-semantics，两者共同遵守 `02` #copy-what-you-see。
- 字符/脚本级字体 run（见下）。
- 向 Flow Coordination 发出 dirty/autosave 事件。
- 不做完整语法高亮；Markdown marker 不额外着色；当前行可有极轻背景提示。
- Source 基准字号 16 DIP、基准行高 1.55；统一乘以全局 Content Zoom（50–300%）。
  不提供独立 Source 字号、行高或字体配置。
- caret、selection、IME preedit 必须明显可见。

<a id="source-separators"></a>
### 行与段落分隔符（USER 批准 2026-12-25）

USER 批准的规则：

- cosmic-text 除 `\n` 外还把 `\r`（U+000D）、U+001C、U+001D、U+001E、U+0085、U+2029 当作段落结束（全部 bidi class B 字符）。
  Source 把这样的分隔符显示成一个空白：占一个 caret 停靠点，caret 能越过它，它能被删除。
- 正文、保存的文件与复制出的文字保留原字符。

实现规则：

- Source 只以 `\n` 分行。布局缓冲的行与 `DocumentSnapshot` 按 `\n` 切出的行一一对应；整篇重建与增量编辑由同一个切行函数构造缓冲行。
- 占位字符统一为 U+200B（零宽空格），另加 0.3 em 的字宽。它与各分隔符一样在两侧都断开字素；普通空格与不换行空格会同后面的组合音标
  合成一个字素。单字节字符里没有可靠的不可见占位，所以缓冲偏移与正文偏移可能不同，只经一处映射换算。
- `\n` 之前的 `\r` 单独停靠：方向键与删除键不把这一对当作一个字素。
- 组字内容与应用自绘的单行输入框、提示框按同一规则显示，避免其中的分隔符与从右到左文字混合时使 cosmic-text 断言失败。
  组字内容与单行输入框里的 `\n` 同样显示成空白；会换行的提示框里 `\n` 仍分行，正文仍只以 `\n` 分行。
- Preview 的分行由 Comrak 决定，不受本节约束。

<a id="semantic-math-delimiter-conversion"></a>
### AI 数学分隔符语义转换

- 顶部工具栏提供一个紧凑的 `Convert AI math delimiters` typed action；Interaction Shell
  使用紧凑、清晰的 `$` 标识；Interaction Shell 只能发出 intent，不得直接改写 `DocumentState`。
- action 分两步，顺序固定：先等号行连接，后分隔符转换。分隔符转换必须从等号连接后的文本
  （未连接时即当前 generation 的 `DocumentSnapshot`）经现有 Comrak semantic pipeline
  识别真正的 math node。只改写三类：原始 delimiter 为 `\(...\)` 或 `\[...\]` 的公式节点；
  Comrak 已读成公式、定界符内侧带可去空白的 `$$...$$` 与 `$...$`（写成标准写法，见下）；以及按
  下文单 `$` 规则成对的文字。不得用
  regex、全局 replace、自有 math parser、stale Preview AST 或 code/literal 猜测替代 Comrak。
- `\(SOURCE\)` 转为 `$SOURCE$`；`\[SOURCE\]` 转为 `$$SOURCE$$`。按钮的职责是把公式写成 Comrak
  能读成同一公式的标准写法（USER 2026-11-25），所以除了替换 delimiter bytes，还去掉紧贴定界符
  内侧的空白；首尾空白不影响 TeX 数学排版，这仍是不改语义的改写：
  - 空白指空格、Tab 与全角空格（U+3000，USER 2026-11-25 要求一并去掉）；`\(…\)` 另含换行。
  - `\(…\)` 写成 `$…$` 时，去掉开定界符之后、闭定界符之前的空白与换行（含 `\r\n`），因为
    Comrak 不把旁边有空白的单 `$` 当作定界符：`\( a \)`、`\(a \)`、`\( a\)`、`\(　a　\)` 都写成
    `$a$`。Comrak 已读成公式、内侧只带全角空格的 `$　a　$` 同样写成 `$a$`。
  - `\[…\]` 写成 `$$…$$`，以及 Comrak 已读成公式的 `$$…$$`，只去掉紧贴定界符内侧的空白，换行
    保留（`$$\n…\n$$` 本身就是标准的块写法）：`\[ a \]`、`$$ a $$`、`$$　a　$$` 都写成 `$$a$$`。
  - 末尾的空白若紧跟在奇数个反斜杠之后，第一个空白字符是被转义的 TeX 控制空格（`\ `），保留它
    （否则 `\( a\ \)` 会变成 `$a\$`）。Comrak 读出的原文去掉空白与换行后为空的公式（`\( \)`、
    `\[\n\]`、`$$  $$`，含引用里的）不改写。
  - 其余 inner source（中间的空白与换行、Unicode、escape）byte-for-byte 保持；inline/fenced
    code、普通讨论文本与 malformed delimiter 不变。Comrak 没有读成公式的单 `$` 文字（如 `$ a $`）
    按下文“单 `$` 内侧空白的规范化”的规则改写。此约束属于分隔符转换步骤。
- 第一步显式调用独立的纯文本等号行连接能力；它不进入 Markdown/RaTeX 或自动
  Preview 管线，不与分隔符转换实现互相依赖，可独立移除或用于其它显式文本动作。它起初是
  Comrak 按块解析 display math（kivikakk/comrak#880）之前的补丁；2026-11-24 升级到 Comrak 1.2
  时重新评估后保留：1.2 的可选块级公式（`math_dollars_block`，StickyMD 不开启）只认独占一行的
  `$$`，`\[...\]`、`$$a…b$$` 与多行行内公式中的裸 `=` 行仍会被读成 Setext 标题。只处理一类公式
  范围：临时扫描中 Comrak 识别为公式、原始 delimiter 为 `$$...$$`、`\[...\]`、`\(...\)` 或 `$...$`
  的节点（链接或图片文本内的、表格内的除外；紧贴另一个 `$` 的 `$...$` 视为残缺的 `$$` 对而跳过）。
  `$$` 也以 Comrak 的节点为准，不在原文中自行配对（USER 2026-11-25，见
  [Comrak 1.2 升级评估](../report/2026-11-24-comrak-1.2-upgrade.md) 的第四轮复审一节）：
  Comrak 从不在代码、HTML 或引用定义里识别公式，也不让公式跨过空行或另一个块，所以跨空行的
  `$$` 对不连接。范围内中间行 trim 后恰为裸 `=`，上下紧邻行均非空且不是另一个孤立 `=` 时，删除
  等号两侧连接处的换行及空白。`a\n=\nb\n=\nc` 可变为 `a=b=c`；公式外的文本、其它换行、块首尾
  孤立等号、连续等号行、`\=` 和其它运算符保持原文。
- 临时扫描使用 Preview 的 Markdown 方言，仅此文本动作关闭 Setext 识别，以免独占 `=` 抢先切断
  公式。现有 parser 选项与 Preview 语义不变。Comrak 报告的位置须与节点一致：opener 位于所报
  起始行且与节点类型相符，范围内除 ASCII 空白外恰为节点内容（所以原文里的引用标记 `>` 若落进
  范围就不一致）；多行公式的结束位置取自所报结束行上 Comrak 匹配的 closer，即该行第一个未被转义的
  closer（反斜杠转义其后一个字节，除非它本身已被转义，与 Comrak 1.2 的数学规格一致），不取所报
  列号。位置不一致的公式跳过。
  关闭 Setext 后，Setext 标题之后的引用定义、缩进代码、HTML 块或行内代码会被临时扫描读成段落
  文字，其中的公式也就能被连接。所以第一步有连接时，用 Preview 方言做两次核对（2026-11-24 跨模型
  复审发现，USER 批准为此多解析一次原文，见上述升级评估的复审各节）：
  - 解析原文：每个连接的上一行与 `=` 行属于同一个文字块（Setext 标题，或 `=` 不是下划线时的
    同一段落），下一行属于该块或紧接着的下一个叶块；三处都是段落、标题或独立公式里的文字，
    不在其中的行内代码、行内 HTML、链接或图片里，也不在代码块、Raw HTML 块、表格或任何块都
    不含的行（如引用定义）上。
  - 解析第一步的结果（即第二步要转换的树）：每个被连接的 `=` 同样落在文字里；每个被连接的
    公式经连接的位置映射后，恰是结果中一个公式节点的范围；并且两棵树的其余节点经位置映射逐个
    相同：种类，Preview 显示或第二步读取的字段（列表的有序性、起始编号与松紧，任务状态，标题
    级别，代码与 HTML 的原文，链接与图片的目标、标题、替代文字与类别，公式原文），在引用、列表项
    与表格中的位置，起点，以及引用、列表与列表项以外节点的终点。被连接公式之外的文字按相邻
    文字合成的段比较映射后的范围及其在引用与列表项中的位置，所以文字不会移进或移出引用与列表项。
    不比的只有：完全落在被连接公式之内的节点与文字；与被连接公式相交的段落或标题本身的种类与
    范围，因为撤销 Setext 对公式的切分正是连接的用意，所以与公式开头同一行、公式之前的文字可以
    从标题文字变成段落文字，块内的其余内容照常比较；容器的终点，连接补全的列表项随公式一起结束。
    与被连接公式相交的其他块（独立公式、代码、HTML、表格、分隔线）整体比较。所以公式两侧的强调
    若因连接而配对，连接也放弃。
    这样放弃的连接包括：列表项在公式之后继续开着，空行后的缩进代码变成该项的段落而被第二步改写，
    后面的列表并入而重新编号，或 closer 之后同一行的文字移进该项；closer 之后的反引号换一种配对，
    行内代码变成公式；Comrak 引用链接的展开额度取文档长度，连接使文档变短，公式外的最后一个
    引用链接退成文字；Setext 标题把 `[ ] ` 当作文字，连接后列表项变成任务（2026-11-25 第五至
    七轮复审）。两次遍历都按文档顺序；节点位置按文档顺序出现时（已测的输入都是如此），耗时与
    节点数、连接数及比较的原文字节数成正比，位置倒退时多一次二分查找与一次从头的位置映射。
    只保存原文一侧的比较记录，不多解析。
  - 回读最终文本（USER 2026-11-25 选定“A：本分支再解析”）：第二步改写了分隔符时，再对最终文本
    做一次 Preview 解析，与原文的解析按上一项的规则比较，位置映射经过两步；同时逐个核对每一处
    改写，两者都通过才提交。一处改写读回同一公式，指在最终文本的解析中，改写后的范围恰是一个
    公式节点，显示方式与新定界符相符（`$$` 为显示公式），并且：改写的是已有公式时，其原文（不计
    首尾空白，被转义的末尾空格照计）等于第二步改写前 Comrak 读出的原文，所以引用前缀、表格中
    `\|` 的反转义不影响判断；改写的是单 `$` 文字时，不比原文，因为改写前它不是公式，只要求它
    恰是一个行内公式。被连接的公式恰是一个公式节点；其余节点与公式外的文字都不变。上两项只看第一步的结果，这一项补上第二步的改写带来的变化：
    写出的 `$` 后紧跟数字时 Comrak 不把它当作 closer，公式边界改变（如 `\(a\n=\nb\)2xyz$`；单独
    使用第二步的 `\(a=b\)2xyz$` 也是，`main` 上已有）；`\( a \)` 照原样写成的 `$ a $`
    不是公式（`main` 上如此，现在改写时去掉内侧空白，见上）；第二步使文档变短，可能与连接一起
    用尽 Comrak 按文档长度给出的引用链接展开额度。
    不通过时（USER 2026-11-25 选定“乙”）：读不回同一公式的那几处改写保留原样不改写，其余照改，
    再回读一次，每条路径最多三次回读。能归到公式的问题由此解决：闭定界符后紧跟数字（`\(a\)2` 写成的 `$a$2`）、末尾是被转义的空格
    （`\( a\ \)` 写成的 `$a\ $`）、公式内含 `$`、引用里定界符独占一行的多行 `\(…\)`（行首的 `>`
    会留在公式里）、改写后从行内变成显示公式（如连接后的 `\($a=b$\)` 写成的 `$$a=b$$`），以及
    今后发现的同类。被连接的公式改写后读不回时，同样只是不改写它，连接保留。每一处改写都读回、
    整篇比较仍不通过（如引用链接的额度），归不到某个公式：采用了第一步时放弃第一步，第二步改为
    转换原文并同样回读；没有采用第一步时整次不改（完整 no-op）。

  - **单 `$` 内侧空白的规范化（USER 2026-11-25 批准，规则 b）。** `$ a $`、`$a $`、`$ a$` 这类
    Comrak 读成普通文字的写法，第二步改写成 `$a$`。改写的对象不是 Comrak 的公式节点，而是文字
    里的 `$`，所以配对与防误判按下面的规则，全部满足才改写：
    - 候选 `$`：Preview 解析中段落、标题与表格单元格（含其中的强调）的文字节点里，前面有偶数个
      反斜杠（未被转义）、前后都不是 `$` 的单个 `$`。行内代码、Raw HTML、链接与图片（含其文字）、
      公式里的 `$` 都不是候选。
    - 配对：按同一块的同一行计数，一行恰好两个候选才配对，三个及以上（无法唯一确定）整行不改；
      两个候选之间只能是相连的文字（中间没有强调、代码等其他节点），所以不跨行、不跨块。
    - 内容是两个 `$` 之间的文字去掉首尾空白（空格、Tab、全角空格）：须非空；两个 `$` 至少一侧带内侧空白（否则
      Comrak 本应读成公式，读不成另有原因，不猜）；内容以数字开头（`$ 5 和 $ 10`、`$ 2x + 1 $`、
      全角的 `$ ２+３ $`）或闭 `$` 之后紧跟数字（含全角等 Unicode 数字）的不改，按货币处理。
    - 内容须像公式：含 `\`、`^`、`_`、`{`、`=`、`+` 之一，或是一个只由 ASCII 字母与数字组成的词。
      所以 `$ USD 5 and $`、`$ npm test and check $`、`$ symbol and the $` 与含中文说明的
      `\$ Not a math $ (显示普通 $ 符号)` 都不改。
    - 改写后照常回读，按上文“回读最终文本”一项对单 `$` 文字的规定：改写后的范围恰是一个公式
      节点、显示方式为行内（不比原文，因为改写前它不是公式），整篇其余部分照常比较；不通过按
      上面的回退处理。
    - 已知会误改的写法：内容恰是一个 ASCII 字母数字词的普通文字，如 `Currency $ USD $ today.`
      会写成 `$USD$`（USER 选定的规则 b 接受这一风险）。
    - 已知会漏改的写法：以数字开头的公式（`$ 2x + 1 $`）、跨行的公式、内容是多个词而不含上述
      符号的公式（`$ a b $`）、一行里有三个及以上单 `$` 的行。

  任一处不满足，就整个放弃第一步，第二步改为用已有的原文解析转换原文。含未转义 `%`
  注释、显式换行（`\\`、`\cr`、`\crcr`、`\newline`、`\linebreak`、`\displaybreak`）、反斜杠空白
  或 `\begin`/`\end` 环境命令的公式整体跳过。
- 链接引用定义：Comrak 1.0 起正确报告段首引用定义之后的段落及其行内位置，两步照常处理其中的
  公式。0.59 不调整这类段落的起始行，行内位置随之上移，当时两步都跳过这类段落；2026-11-24
  升级到 1.2 后删除了这项跳过（USER 批准）。定义本身（含跨行标题）不是公式节点，两步都不处理。
- Source/Split 存在非空 Source selection 时，两步都只处理 source range 完全包含于
  normalized selection 的公式；部分相交与 selection 外的不动。第一步按原 selection 判定，
  第二步按映射后的 selection 判定。Source selection 为空或纯 Preview 模式时处理整篇当前
  canonical document。两步之间必须映射 selection/scope，最终 caret/selection 也映射到
  结果的 UTF-8 byte boundary。
- 一次处理为：等号步骤只在存在裸 `=` 行与公式标记时做一次独立扫描，分隔符步骤一次
  parse，改写了分隔符时回读一次；两步由 `stickymd-render` 的纯文本组合函数依次执行，Flow 只负责 generation、事务与
  selection。每步收集互不重叠修改，顺序构造结果，不逐公式修改 canonical document；
  最终只经单一 canonical mutation gateway 提交一次用户事务：generation 最多递增一次，
  两步的任意数量修改共用一个 Undo/Redo step，并正常触发 dirty/autosave/Preview。零匹配必须是
  完整 no-op（text/generation/undo/dirty 均不变）。提交前对结果按映射后的 scope 再做一次
  完整处理；若仍会改变文本，整个 action 保守拒绝，同样为完整 no-op，保证再次点击不再改动。
  原先的两个例子（未闭合的 `$$` 与第二步写出的 `$$` 重新配对；第二步在内层 closer 处结束外层
  公式而留下新公式）现在都由连接的核对放弃下一次的连接，所以第一次的结果直接提交；固定种子的
  400,000 个随机输入中只有 2 个仍需这项拒绝（`flow/editor` 的按钮测试）。源码字节超限、含孤立 `\r` 或 scope 无效时在解析前拒绝，不解析。其余每次
  处理：第一步只在有裸 `=` 行与公式标记时扫描一次；没有连接时，第二步解析原文一次；有连接时先
  解析原文核对，通过后再解析第一步的结果，第二步复用最后被采用的那一棵树。原文核对放弃第一步时
  只解析了原文；结果核对放弃时，原文与结果都已解析，回退只是不再解析原文。第二步改写了分隔符
  时再解析最终文本一次作回读，逐个跳过读不回的公式时每条路径至多再回读两次；回读放弃第一步而
  回退时，第二步转换原文后同样回读。原文超过 Preview 的节点上限时报该解析错误，不做任何改动，
  即使连接后的文本不超限。第一次处理改动了文本，才有提交前的第二次处理。所以一次处理最多解析
  9 次（扫描、原文、第一步的结果、两条路径各三次回读），一次点击最多 18 次；常见的“有连接、
  有改写、都读回”是第一次处理 4 次，第二次处理 1–2 次。
- 1 MiB / 1000 math-node Release smoke（含提交前的再次处理）有两项 engineering check。先不计时
  运行 3 轮，再计时 100 轮；每轮先计时一次同一文档的单次 Comrak 解析，再计时一次按钮，使主机
  的短暂卡顿同时影响两者：
  - 防退化：按钮中位数不超过解析中位数的 10 倍。比值去掉了机器快慢，快机器上同样能发现浪费；
  - 流畅上界：按钮的 nearest-rank p95（排序后第 95 个样本）`< 100 ms`。最多 5 个样本可以超出，
    共享 CI 主机上 2–3 个样本的短暂卡顿不判失败。

  任一项超过时先审计
  重复 parse、全文 clone 与逐 formula mutation，不引入增量 Markdown parser 或后台 runtime。
- 已知限制（USER 2026-11-19 接受；第一项的整篇检查 USER 2026-11-24 批准）：
  - **含孤立 `\r` 的文档**：plan 05 把孤立 `\r` 保留为普通字符，编辑器与预览的源码映射只按
    `\n` 分行，Comrak 却把后面不接 `\n` 的 `\r` 读作换行。第一个这样的 `\r` 之后两边的位置对不上，
    替换可能落到别的字节上（例如混合换行时改写行内代码）。所以文本中只要有一个后面不接 `\n`
    的 `\r`，action 就在两步之前放弃，整篇为完整 no-op，字节不变，与 scope 无关。超过 Preview
    源码大小上限的文本仍先按大小拒绝并报编辑失败，这项检查在它之后。
  - **文本参数内的等号行**：等号连接不区分 `\text{...}`、`\mbox{...}` 等文本模式参数，其中
    符合条件的等号行同样被连接；删去的空白在文本模式下可见（`a = b` 变为 `a=b`）。USER 判定
    这类写法罕见、语义未变，可接受。

<a id="source-find-replace"></a>
### Source 纯文本查找与替换

- 查找与替换是同一个 `SearchSession`、同一个面板和同一套匹配 projection，不建立两套实现。
  `Ctrl+F` 在面板关闭时打开 Find-only；键盘归面板时再次按 `Ctrl+F` 关闭（见下文键盘归属）。`Ctrl+H` 在关闭时
  打开并展开 replacement row，在 Find-only 状态下只展开同一 session，已经展开时聚焦 replacement
  输入框。范围永远是当前单一 canonical `note.md`，不做跨文件搜索、不支持正则。
- Find-only 状态在 state reducer 和 command boundary 都必须禁止 Replace Current / Replace All；
  不能仅隐藏按钮后仍让快捷键以空 replacement 修改文档。替换面板提供 query、replacement、
  大小写开关、上一个/下一个、替换与全部替换；窄 Source pane 的紧凑档省略上一个/下一个按钮（见下文
  面板分档），导航仍由键盘完成。
- query、replacement、active match 与 match ranges 属 Editor Session projection。match ranges 必须绑定
  Document generation；任何 canonical mutation 后先重新扫描，再允许导航或替换 stale range。大小写
  敏感开关默认关闭，关闭 session 后不写入配置。
- 查找以 UTF-8 byte range 表达。大小写敏感路径使用标准库 substring search；大小写不敏感路径
  使用确定性的 Unicode lowercase token stream + KMP prefix table，并以 query 长度的边界环形缓冲
  映射回 source byte，禁止产生 lowercase expansion 中间或非 char-boundary range。扫描 O(n+m+matches)、
  辅助空间 O(m)，其中 `m` 为 query 长度；导航在有序结果中 O(1)。
- Replace Current 通过一个普通 typed `EditRequest` 提交；Replace All 先验证不重叠 range，再一次
  顺序复制 unchanged slices 与 replacement，最终只提交一个 canonical mutation/Undo entry，复杂度
  O(n + output bytes)，不得对每个 match 重复 `String::replace_range`。Replace All 记录的撤销前选区是用户当时的
  选区，不是被替换的范围；替换后 caret 落在原选区末端所对应的位置，撤销恢复原选区
  （USER 批准 2026-12-22）。
- Replace Current 只替换 Source 当前选中的 active match。外部重载、工具栏转换或在正文中点击后，
  选区可能不再是 active match；此时第一次 Replace Current 只选中并显示 active match，不修改文档，
  再次执行才替换。替换并重新扫描后，active match 取插入内容末尾（edit 留下的 caret；replacement 与
  原文相同的 no-op 取原 match 末尾）处或之后起始的第一个 match，没有则回绕到第一个，并选中它；
  之后还有 match 时，replacement 含 query 也不会在原处反复替换；回绕后可能再次命中先前插入的内容。
  match projection 有上限（超出时计数带 `+`），导航与替换后的下一个 match 只在保留的 match 中前进与回绕。
- replace 成功后正常触发 dirty/autosave/Preview；零匹配是完整 no-op。IME preedit 期间禁止替换，
  打开控件不得隐式提交、取消或污染 composition。
- Search 属于 Source pane。切到没有 Source pane 的视图（Preview）时，打开的 Search 被停放：保留
  query、replacement、大小写开关、replacement row、当前字段、各字段 cursor 与 active match 序号，
  释放 match projection；停放期间它不绘制、不接收键盘/IME/鼠标、不观察 canonical mutation，Esc
  顺序与自动收起判定都按 Search 未打开处理。切回 Source/Split 时原样恢复并按当前 generation 重新
  扫描（文档未变时 active match 不变），键盘归面板时 Source selection 与打开、导航时一样跟随 active match；Source
  与 Split 之间切换保留打开的 Search。Search 字段 IME composition 进行中时拒绝切到 Preview 并给出诊断，与打开查找
  时的拒绝一致。Preview 中 `Ctrl+F`/`Ctrl+H` 先切回 Source：有停放的 Search 时原样恢复（`Ctrl+H`
  再展开或聚焦 replacement row），不按选区改写 query；切换未发生时不打开 Search。
- 视图切换 `Ctrl+1/2/3` 与键盘内容缩放是窗口命令，与保存/导出一样不被面板吞掉；Search 字段
  composition 期间它们与其它按键一样留给 composition。

输入、caret 与导航合同：

- 键盘归属（USER 批准 2026-12-22）：面板打开时，键盘归面板或归正文，二者只居其一。打开面板、`Ctrl+H` 展开
  replacement row、按下面板的任一部位，键盘归面板；按下 Source 或 Preview 正文，键盘归正文，面板保持打开。
  - 键盘归正文时，按键、IME、caret 与候选窗定位都按面板未打开处理，编辑后照常重新扫描，不移动选区。只有三类键仍作用于
    面板：Esc 关闭它；F3/Shift+F3 导航；`Ctrl+F` 把键盘交还面板，query、active match 与选区都不变，再按一次才关闭。
  - 正文 IME composition 进行中不把键盘交给面板，给出诊断；Search 字段 composition 进行中不把键盘交给正文，
    按下被忽略。与打开查找时的拒绝一致。
  - 停放与恢复保留键盘归属；键盘归正文的 Search 恢复时，Source selection 不跟随 active match。
- 查找起点（USER 批准 2026-12-23）：打开面板时，active match 是包含选区起点（没有选区时为 caret）的 match，没有则取其后的第一个，再没有则回绕到第一个；
  所以选中某处再打开，active match 就是选中的那处。改动 query 或大小写开关后，从起点重新取 active match，不跳回文首。
  起点在打开时为该 match 或选区起点；导航、替换或文档改变后为当时的 active match；键盘从正文交还面板时为选区起点。
- 整段待替换（USER 批准 2026-12-23）：`Ctrl+F` 或 `Ctrl+H` 把键盘交给面板的某个输入框时，该框原有内容整段标为待替换并高亮。此时输入、粘贴或
  IME commit 替换整段，Backspace / Delete 清空整段；Left / Right 把 cursor 放到该端并取消标记，点击输入框、切换字段、导航、
  键盘交给正文、停放只取消标记。组字期间 preedit 暂代整段显示，取消组字后原文与标记恢复。
  这只是一个“整段”标记，不是任意选区；输入框的部分选区仍不属于 v1。
- 正文选区何时跟随（USER 批准 2026-12-23）：打开面板与恢复停放的面板之外（见上文），在面板里的操作只有重新搜索（query 或大小写开关改变）、
  导航与替换，才让正文选区跟随 active match。
  在面板内移动 cursor、切换字段、编辑 replacement、组字、输入法开关，以及没有删掉任何内容的 Backspace / Delete，都不改正文选区，也不移动视口。
  键盘归正文时按下大小写开关，先交还键盘，再从当时的选区起点重新搜索，与先按 `Ctrl+F` 再切换相同。
- query/replacement 输入框各持有独立 UTF-8 byte cursor。Left/Right 只在当前输入框移动 cursor；
  Up/Down 分别导航上一个/下一个 match。Enter=下一个，Shift+Enter=上一个，Esc=关闭，Tab 在字段、
  大小写与动作间循环。全局 Ctrl+S/导出等既有命令不得被面板吞掉。
- IME composition 期间，方向键、Backspace、commit/cancel 优先交给 composition；不得把 preedit 内
  导航误解释为 match navigation。preedit 不写入 query/replacement authority，只在当前 byte cursor
  处临时投影；commit 后一次性插入，cancel 后字段不变。
- 输入框 paint、mouse hit、caret 和 `set_ime_cursor_area` 必须来自同一次 Cosmic Text 单行 layout。
  不得用固定 x、文本尾部或源码 editor caret 代替查找框 caret。键盘归面板时源码原生 caret 停止闪烁/
  绘制，当前字段绘制自己的 caret，并在内容过宽时只做水平 viewport 偏移与裁剪，保证 caret 可见；键盘归正文时
  源码 caret 照常，字段不绘制 caret，也不加聚焦底色。
- 面板是 Source pane 右上角的窄条（同 VS Code 查找框）：宽度上限 300 DIP，pane 更窄时占满 pane 宽度；
  Split 中位于 Source pane（分隔线左侧）的右上角，不越过 Source 滚动条 gutter 与分隔线上的同步按钮。
  面板表面（背景、输入框、按钮）整体使用同一个固定不透明度 40%，各部分只以颜色区分、焦点切换不改变透明度；
  文字与图标不透明以保证可读；该透明度相对正文、与窗口透明度无关。
  面板覆盖处的按下归面板（被覆盖的正文可见但不可点），窗口原生 resize 边框与更高层的透明度弹层除外。
  （USER 决定，2026-10-21。）
- 面板分两档：完整档在 query 旁排 `Aa < > x`；完整档留给 query 文字的宽度不足 40 DIP 时（如 220×120
  最小窗口或 330 DIP 宽窗口的 Split）改用紧凑档，收紧边距、间距与文字内距，只保留 `Aa` 与 `x`，
  replacement 行保留替换与全部替换，省略上一个/下一个按钮。导航的合同是 Enter/Shift+Enter、Up/Down
  与 F3/Shift+F3，按钮只是它的投影。任一档下每个输入框至少留 20 DIP 文字宽度，按钮标签在任一 CJK/UI 字体候选下都完整落在按钮内；
  被省略的按钮既不绘制也不响应按下。（USER 决定，2026-10-21。）
- 鼠标点击输入框必须按该字段的真实 cluster geometry 设置 cursor；找不到安全 cluster boundary 时
  取最近合法 UTF-8 boundary。除上文的整段待替换标记外，selection 不属于 v1 输入框合同，不得为此引入第二套编辑器。
- 真实 Microsoft Pinyin / WeChat Input Method 的 composition、commit、cancel、Undo、selection replace、
  refocus 和 Search 字段链路属于可客观观测的功能事实，必须由 exact-candidate 物理键盘自动化覆盖；
  synthetic `Ime` event 只证明 reducer，不得替代真实 profile。候选窗位置、遮挡、字体和动画属于视觉
  验收，继续由人工判定。

<a id="font-runs"></a>
## 字体 Run 规则

| 内容 | 首选 | fallback |
| --- | --- | --- |
| 中文/CJK 正文 | 仿宋_GB2312 | 仿宋 / FangSong / 系统 CJK |
| Latin 正文 | Times New Roman | 系统 serif |
| 代码 | Consolas | 系统 monospace |
| 数学 | RaTeX KaTeX fonts | RaTeX 内置 fallback |
| Emoji/特殊字符 | 系统 fallback | 系统 emoji/CJK fallback |

- 按字符脚本分段形成多个 run；Markdown 标点跟随相邻正文 run。
- Source 逐行分段：行首的空白、数字与标点跟随本行第一个有脚本的字符，整行没有时用 Latin。整篇重建与增量编辑结果相同（#source-separators）。
- 示例：`这是 Rust 的 trait 示例` → 仿宋 / Times / 仿宋 / Times / 仿宋。

---

<a id="ime-semantics"></a>
## IME 语义

### preedit vs commit

| 项 | preedit（composition 中） | commit |
| --- | --- | --- |
| 进入规范文档 | 否 | 是（一次性 TextDelta） |
| 触发 autosave | 否 | 是 |
| 进入 undo | 否 | 是（整次提交一个 undo entry） |
| 触发资产 reconcile | 否 | 是 |
| 呈现 | 带下划线的临时 run | 正常文本 |
| cancel | 文档保持不变 | — |

- 候选框位置必须通过当前 caret 屏幕坐标更新：`window.set_ime_cursor_area(...)`。
- 上表是普通组字流程。输入法的范围替换（如 macOS `replacementRange`）与删除周边文本（如 Wayland
  `DeleteSurroundingText`）若需支持，另成一条路径：adapter 把同一输入法事务（如 Wayland 一次 `done` 内的删除与提交）
  合成一个带范围的 typed intent，形成一次 canonical edit 与一个 undo entry；只有删除、没有字符串提交的事务同样产生
  一次编辑。通用 preedit/commit 事件不承诺覆盖这些操作；锁定的 winit 0.30.13 在 macOS 与 Wayland 上丢弃这两类信息，
  对应平台的输入法验收矩阵须包含它们与“只有删除、没有提交”的场景。
- IME composition 期间：窗口**绝不自动收起**（typing guard，见 `09`）。
- 组字期间正文被别的操作改变（外部重载、`$` 转换、图片粘贴的回执）时，组字继续；commit 插入到改变之后的 caret 处，
  不替换任何文字，因为原来要替换的范围可能已是别的内容（USER 批准 2026-12-23）。
- 除此之外，组字期间选区不变：移动 caret 的键、全选，以及组字开始前按下、尚未松开的 Source 拖选都不起作用，既不改选区，也不滚动视口；
  commit 只替换开始组字时选中的文字（全选与拖选 USER 批准 2026-12-25）。
  组字结束、它的 `Commit` 也处理完后仍按住，拖选才继续（`09` #drag-selection-autoscroll）；在此之前的指针移动不改选区。
- 已知限制：空的 `Preedit` 视为组字结束。锁定的 winit 0.30.13 在同一次原生回调里先后发出空的 `Preedit` 与 `Commit`，但不保证两者之间没有别的事件：
  Windows 上它处理完空的 `Preedit` 后先派发已缓冲的事件，再发 `Commit`。其间（或某个输入法先单独清空组字、过后才提交时）若有别的操作改了选区或正文、
  或把键盘交给 Search，`Commit` 按当时的状态处理。

<a id="composition-kept"></a>
### 离开组字时保留文字（USER 批准 2026-12-24，[提案](../report/2026-12-24-composition-click-commit-proposal.md)）

正文组字中，按下 Source 正文或 Preview、窗口失焦、切换视图，都把当时显示的组字文字写进正文。

- **内容。** 照显示原样写入，包括输入法加的分隔符；不替用户选候选词。
- **写入。** 写在组字所在处，正在替换的选区照常被替换；经唯一的 mutation gateway，类型为 IME commit，是一个 generation、一个 undo entry。
  文字与被替换的内容相同时正文不变，但选区照常结束，caret 在它末尾。
- **输入法。** 系统输入法随即放弃这次组字（`Host::discard_composition`），在关闭输入法之前执行。此后到下一次组字开始（`Enabled` 或非空的 `Preedit`）之前，
  迟到的 `Commit` 一律忽略，同一段文字不会写两次。
  应用自己取消组字时（见“不写入”）同样如此：输入法放弃这次组字，迟到的 `Commit` 不写入，也就不会替换当时的选区。输入法自己结束的组字不再通知它
  （审查后补充，USER 批准 2026-12-25）。
- **视口。** 这次写入不滚动 Source，也不带动 Preview 跟随（`06` #split-scroll-sync）。
- **按下 Source。** 目标字符按写入之前的画面确定，再换算到新文本：
  - 目标落在被替换的选区内，或在组字文字右侧的空白处时，caret 在新文字末尾；按在组字文字本身上时，写入后按该处坐标取 caret。
  - 带 Shift 时从新文字末尾起延伸选区。
  - 写入会移动指针下的文字，所以指针移动达到拖动阈值（与 Preview 相同）之前，这次按下不拖出选区。
- **按下 Preview。** 按下时输入法就放弃组字，文字继续显示，松开后才写入，排在松开的其他处理（链接、复制侧条）之后。写入会使当前帧过期，先写入就选不了字，也打不开链接。
  - 按住期间仍算组字中（自动收起、Search 照此判定）；此时按 Esc、撤销、重做、剪切或粘贴键都丢弃文字。
  - 按住因失焦、改变大小或切换视图提前结束时立即写入。
- **不写入。** 正文不接受编辑时（`09` 编辑冻结）、隐藏到托盘、手动收起与退出时，文字丢弃；退出被取消后也不恢复。
  被替换的选区大到无法撤销时（超出 #undo-grouping 的 4 MiB）也丢弃文字、保留原文，因为用户并没有提交它（审查后补充，USER 批准 2026-12-25）。Esc 照旧取消组字；撤销与重做键照旧只取消组字；剪切与粘贴照旧放弃组字文字。
  正文不接受编辑期间，输入法开始或继续的每一段组字都随即取消，不论正文是否显示过它：输入法放弃它，迟到的 `Commit` 在恢复编辑后也不写入；只是打开或关闭输入法不算组字。恢复编辑后的下一次组字照常写入（审查后补充，USER 批准 2026-12-25）。
- 滚动条、提示条与不切换视图的工具栏按钮不结束组字。Search 与透明度输入框的组字不适用本节。

### 一级验收输入法

Windows：微软拼音、微信输入法。macOS：系统简体拼音、微信输入法（`docs/acceptance-cases/phase-16.md`）。验证项至少包括：

1. 中文连续输入。
2. 中英文混输。
3. 候选框位于 caret 附近。
4. selection 状态下开始 composition。
5. composition 中按左右键。
6. composition 中按 Backspace。
7. commit 后一次 Ctrl+Z 撤销整次提交。
8. composition 取消不污染 undo。
9. 高 DPI 候选框位置正确。
10. 分栏 / 源码 / 吸附展开后都可输入。
11. 整窗透明度 40–100 时输入正常。
12. 失焦/重新聚焦后 composition 状态正确。
13. 输入期间绝不自动收起。

<a id="common-editing"></a>
### 常用编辑操作（USER 同意补齐 2026-12-22；细则 USER 批准 2026-12-23）

- **词。** 一行内按 UAX #29 分词，再把相邻的同类片段合并：连续的汉字、假名、谚文合为一词，连续的标点合为一词（ASCII 标点与 ASCII 符号同类，所以 `**`、`~~`、`$$` 各是一词），
  连续的空白合为一段；其余片段（字母、数字、下划线、词内撇号、emoji 与 ASCII 以外的符号）保持 UAX #29 的结果。带组合字符的空白是一个可见字符，不算空白；
  任何结果都不拆开 grapheme；caret 落在 grapheme 内部时，按词移动停到该方向的边缘，按词删除删去整个 grapheme。
  标点指 ASCII、Latin-1、通用、CJK 与全角标点。不带词典，中文不做语义分词。
- **按词移动。** 向左到词首，向右到词尾，先越过途中的空白；Windows 与 macOS 语义相同。加 Shift 延伸选区。
  一步不越过行界：已在行首或行尾时，这一步只越过换行符（`\n`；它前面的孤立 `\r` 是正文，不一起越过）。有选区而不按 Shift 时，从选区的活动端移动。
- **按词删除。** 没有选区时，删除 caret 与按词移动目标之间的文字，两者相同则什么也不做；有选区时只删除选区。每次是一个 generation、一个独立的
  undo entry，不与相邻的删除合并。
- **双击与三击。** 只在 Source 正文：双击选中指针处的词（空白处选中该段空白），三击选中整个逻辑行，含行末换行符。
  - 相邻两次按下间隔不超过 500 ms、两轴距离都不超过 3 DIP 才算连击；第四次按下重新从单击算起。带 Shift 的按下不计入连击；两次之间在别处按下、
    按下其他鼠标键、窗口失焦、改变大小或 DPI，都重新算起；
    IME composition 期间的按下先结束 composition 并保留文字（#composition-kept），只算单击。
  - 按住拖动时，选区以按下时选中的词或行为起点，按同一单位向两侧延伸，始终包含起点；指针微小移动不缩小选区。
    按住期间正文改变时，拖动从新的 caret 按字符继续（外部重载时也是），不再使用旧文本中的起点。
- **翻页键。** Source 中 PageUp / PageDown 把视口与 caret 一起移动一屏（与点击滚动条轨道空白相同，窗格高的 90%），caret 保持横坐标，加 Shift 延伸选区；
  caret 不在屏上时先露出 caret 再翻页，两步都带动 Split 同步。没有更多可翻时，caret 到文首或文末。
- **目标列。** ↑ / ↓ 与翻页键记住的横坐标只属于连续的垂直移动；导航到 match、全选等任何别的选区改变之后，从新的 caret 重新取（USER 批准 2026-12-23）。
- **回车续列表。** caret 没有选区、所在行是列表项的第一行、且 caret 在标记之后时，回车插入换行、同样的缩进与下一个标记：
  无序标记照抄，有序标记数字加一（到 999999999 不再加），任务项续为未勾选。
  - 该项除标记外没有内容（只剩空格或 Tab；NBSP、全角空格等是正文；下一行属于该项的内容也算内容，此时按普通换行）时，回车改为删去这一行的缩进与标记，不插入换行，从而结束列表。
  - 该行是不是列表项由 Comrak 判定：围栏代码、缩进代码、公式与 HTML 块里形似列表的行按普通换行处理；
    以代码块或 HTML 块开头的列表项也是，其中的 `[x]` 是代码，不是任务框。只有行首先形似列表标记时才解析。
  - 标记与删除范围只取自该行自己的行首标记（`- - a` 取第一个），Comrak 只回答该行是不是列表项。含孤立 `\r` 的文档行号对不上，一律按普通换行。
  - 不重排后面各项的编号；引用块（`>`）不续。一次回车是一个 generation、一个 undo entry。
- 除上述按下外，以上操作在 IME composition 期间都不执行；窗口不接受编辑时，删除与续列表不执行。

<a id="macos-input"></a>
### macOS 输入（USER 批准 2026-11-10）

- 锁定的 winit 0.30.13 丢弃 `replacementRange`，不提供上下文读取。v1 不支持依赖它们的功能（听写改写、文本替换、输入法修改已提交文本）。一级输入法基本组字失败时停止实现，按 `AGENTS.md` 写 RISK 报告。
- 宿主在本进程的参数域关闭 `ApplePressAndHoldEnabled`（优先于用户与全局设置，不写盘）：长按按系统键盘设置连发，不弹重音菜单，也就不会因替换范围丢失而多出字符；代价是没有重音弹窗。
- 键表（语义相同，只换按键）：保存 / 导出 Cmd+S / Cmd+Shift+S；复制、剪切、粘贴、全选 Cmd+C/X/V/A；撤销 / 重做 Cmd+Z / Cmd+Shift+Z；查找 / 替换 Cmd+F / Cmd+Option+F；视图与缩放 Cmd+1/2/3、Cmd+=/-/0；行首行尾 Cmd+←/→ 与 Home/End；文首文末 Cmd+↑/↓；退出 Cmd+Q（`09`）。Ctrl 组合键不绑定：按住 Ctrl 的按键不输入文字、不编辑，也不触发命令（Esc、F6、F7 除外；USER 批准 2026-12-22）。没有 Insert 别名。按词移动 / 删除：macOS 为 Option+←/→ 与 Option+Delete / Option+Fn+Delete，Windows 为 Ctrl+←/→ 与 Ctrl+Backspace / Ctrl+Delete（#common-editing）；这些键不输入文字。

- 验收（USER 批准 2026-11-19）：macOS 的一级输入法验收按 `11` Phase 16 的验收阶梯判定。候选窗的位置、遮挡、字体与动画在 macOS 上先由程序与 agent 判定，做不到的再交 USER 看截图或录像，最后才由 USER 亲手验收。上文“候选窗位置、遮挡、字体和动画属于视觉验收，继续由人工判定”与人工视觉矩阵对 Windows 不变。
---

<a id="undo-grouping"></a>
## Undo 分组

### 范围与限制

- 仅当前进程；重启清空；不写磁盘；不与 autosave 绑定。
- 最多 256 entries 或 4 MiB undo memory，先达到者淘汰最老 entry。

### 合并条件（连续输入可合并为一条）

相邻位置 + 同一输入类型 + 间隔 < 750 ms + 中间无 selection 替换、
无换行、无粘贴、无 IME commit。

### 必须独立成 entry

IME commit、粘贴、图片粘贴、删除 selection、Enter。

外部 reload 不进 undo（清空 undo）；程序化恢复不进普通 undo。

### 撤销之后的选区

撤销删除键的一次编辑时，恢复的是用户当时的选区：没有选区时（Backspace、Delete、按词删除）caret 回到删除之前的位置，
恢复的文字不被选中；有选区时恢复该选区（USER 批准 2026-12-23）。

### 图片联动

图片引用变化的 AssetEffect 与文本 delta 同属一个 UndoEntry：
Ctrl+Z 恢复文本并把图片从 `.trash` 恢复；Ctrl+Y 重新移入 `.trash`（见 `08`）。

---

## EditorBackend 抽象与 RichEdit Fallback 治理

```text
trait EditorBackend {
    set_text / apply_delta / selection / set_selection / handle_event / draw
}
实现：CosmicEditorBackend（默认）、RichEditBackend（受控 fallback）
```

### RichEdit fallback 的定位

RichEdit fallback 是 **approved contingency，not default architecture**。

启用审批条件（全部满足才允许）：

1. 已完成至少两轮纯 Rust IME 修复。
2. 微软拼音或微信输入法仍存在阻塞性问题。
3. 问题有可复现步骤。
4. `docs/report/DESIGN_RISK_IME.md` 已记录。
5. fallback 被 feature flag 隔离：`richedit-fallback`。

### fallback 启用后仍必须保持 Rust 实现

DocumentState、Undo/Redo 外层事务、Markdown、数学、Preview、文件系统、
图片、窗口、托盘、Docking。RichEdit 只负责源码输入区。

---

<a id="selection-caret"></a>
## Selection / Caret

selection/caret 是 Editor Session 的非权威 byte-position projection；移动它们不递增
Document generation。grapheme/visual navigation 在 editor 层计算，DocumentState 只校验
最终 mutation range 的 UTF-8 char boundary。

## Inputs

键盘/IME/鼠标事件、DocumentState read projection、主题与 DPI。

## Outputs

EditText/Undo/Redo typed intent、dirty 调度结果、caret 坐标（供 IME 候选框）；不得输出
UI 自称的 deleted text 或 mutable document buffer。

## State Changes

preedit 只改变 ImeState；commit 通过单一 mutation gateway 产生一个 TextDelta。selection/
caret 变化只改变 Editor Session；成功 canonical edit 才推进 generation 和 dirty 状态。

## Failure Paths

| 场景 | 行为 |
| --- | --- |
| delta 非 char boundary | 拒绝并保持状态不变 |
| composition cancel | 文档与 undo 不变 |
| 输入法候选框定位失败 | 回退到窗口左上角附近，不阻断输入 |
| IME 阻塞性问题 | 走 fallback 审批流程，不私自切换架构 |

## Configuration

基准字号/行高为固定 token；全局 `content_zoom_percent` 是唯一内容缩放配置。
键盘 `Ctrl++`/`Ctrl+=`/数字键盘 `+` 与 `Ctrl+-`/数字键盘 `-` 每次 ±10%，
`Ctrl+0` 恢复 100%；`Ctrl+Wheel` 每个完整 notch ±5%，高分辨率滚轮增量先在
Interaction Session 中累计。缩放提交经 ConfigCoordinator 合并写入；普通滚轮仍只滚动。

## Lifecycle

随 Source/Split 视图存在；纯 Preview 模式下编辑器不接收输入。

## Extension / Replacement Points

EditorBackend 平级实现；TextStore String→rope（见 `04`）。

## Performance Critical Paths

按键 → delta apply → 局部重绘；100 KiB / 1 MiB 文档输入延迟见 `10`。

## Verification

- exact-candidate 自动化：微软拼音 + 微信输入法的连续/混输、selection composition、composition
  导航与 Backspace、commit/cancel/Undo、Source/Split/Docked-expanded、40% opacity、失焦重聚焦、
  typing auto-hide guard 与 Search 字段链路。synthetic event 只补充 deterministic reducer 边界。
- 人工视觉矩阵：微软拼音 + 微信输入法 × 100/150/200% DPI，只观察候选窗是否真实出现、是否位于
  caret 附近，以及遮挡、字体、动画和透明度观感；不得重复承担上述客观功能判定。
- 单元/property：UTF-8 byte range、CJK、emoji、combining mark、selection 替换、
  undo grouping、256/4 MiB 限制、commit 一次撤销。
- 验收：AC-002/003/004/009/022。

## Non-Goals

语法高亮、多光标、宏、命令面板、Vim/Emacs 模式、WYSIWYG/Typora 模式、LSP。
