# 提案：组字中点击正文或 Preview 时，未上屏的文字留在正文里（2026-12-24，USER 已批准）

## 结论

建议由 StickyMD 把屏幕上显示的组字文字原样写进正文，再让系统输入法放弃这次组字（方案 A）。
它在两个平台上行为一致，也是 Chromium 处理鼠标按下的做法。

需要 USER 决定四件事：

| 编号 | 问题 | 建议 |
| --- | --- | --- |
| 1 | “拼音自动上屏”（2026-12-24，经 Windows 会话转达）是否属实，并采用方案 A；A 需要新增一个宿主接口方法，Windows 另加一个 `windows` crate feature | 是 |
| 2 | 上屏的文字：照显示原样（可能是 `ni'hao` 或 `ni hao`），还是去掉分隔符 | 原样 |
| 3 | 点击 Preview 时，按下就写入，还是松开时写入 | 松开时 |
| 4 | 失焦与切换视图是否也照此上屏 | 是；隐藏、退出与 Esc 不变 |

本提案没有经过跨模型审查：Gemini（`agy`）额度用尽，约五天后恢复。
批准之前不改 `docs/plan` 与代码。本文关于 StickyMD 与 winit 的说法来自读源码，没有运行；真实输入法的行为都标为未验证。

## 背景与现状

- 契约：`docs/plan/07_editor_and_ime.md:387` 只说组字期间的按下“照旧先结束 composition，只算单击”，没有说文字去留。
- Windows 实测（2026-12-23，微软拼音）：组字中点击 Source 或 Preview，未上屏的拼音丢失，正文不变。
  记录在分支 `feat/image-cache-saturation` 的 `docs/report/2026-12-23-windows-combined-check.md`。微信输入法与 macOS 没有测。
- 点击 Source：`crates/stickymd-desktop/src/shell/pointer.rs:111` 只丢掉 StickyMD 自己那份组字文字。输入法一直处于允许状态，没有人通知它结束。
- 点击 Preview：`pointer.rs:90` 把键盘交给 Preview 并关闭输入法；之后到达的输入法事件使组字被取消（`input.rs:37`）。

**由此推断的另一个问题：** 点击 Source 后输入法可能还留着旧组字，下一个键会把它带到新的 caret 处。
winit 的 [#4905](https://github.com/rust-windowing/winit/issues/4905) 报告了 macOS 韩文输入法的这种现象（winit 0.30.13）。拼音是否如此未验证。
所以只把 `cancel_preedit` 换成写入是不够的：旧组字若还在，同一段拼音会出现两次。

## 方案比较

| | A：写入手里的文字，再让输入法放弃 | B：请输入法完成，再取它的结果 |
| --- | --- | --- |
| Windows 调用 | `ImmNotifyIME(NI_COMPOSITIONSTR, CPS_CANCEL)` | `ImmNotifyIME(NI_COMPOSITIONSTR, CPS_COMPLETE)` |
| macOS 调用 | 对 winit 的视图发送 `unmarkText`，它清掉标记并调用 `discardMarkedText` | 没有找到让输入法提交的公开接口，只能退回 A |
| 文字何时到手 | 立即 | winit 把事件排到当前处理之后，晚于这次点击 |
| 点击如何处理 | 当场处理 | 先记下点击，等结果到了再处理；结果可能不来，还要有兜底 |
| 选中的文字正被替换 | 由拼音替换，一次撤销恢复原文与选区 | 相同，但须把替换范围保存到结果到达 |
| 迟到的 `Commit` | 忽略 | 必须接受一次，再忽略其余 |

依据：

- 微软文档：[`CPS_COMPLETE`](https://learn.microsoft.com/en-us/windows/win32/api/imm/nf-imm-immnotifyime) 把组字串设为结果串，`CPS_CANCEL` 清空组字串。
- Apple 文档：[`unmarkText`](https://developer.apple.com/documentation/appkit/nstextinputclient/unmarktext()) 应把标记文字当作正常输入接受下来；
  [`discardMarkedText`](https://developer.apple.com/documentation/appkit/nstextinputcontext/discardmarkedtext()) 让输入系统放弃当前转换。
- Chromium 在鼠标按下时先确认手里的组字文字，再取消系统组字
  （[源码](https://chromium.googlesource.com/chromium/src/+/37dda234a8f8245675c7e4f7d64402fe21926d16/content/browser/renderer_host/render_widget_host_view_event_handler.cc)）。
  Firefox 在 Windows 的 IMM 路径上用 `CPS_COMPLETE`，即方案 B。

**不加原生调用的变体**，即把 `set_ime_allowed` 关掉再打开，不建议采用。macOS 上 winit 只清自己的标记，不通知输入法；
Windows 上它只改变窗口与输入上下文的关联，文档没有说进行中的组字会怎样。

### 正文里会出现什么

以输入 `nihao`、还没选词为例：

| 输入法 | A | B |
| --- | --- | --- |
| 微软拼音 | 屏幕上显示的组字串，多半是带分隔符的字母；未验证 | 按文档是同一个组字串，不是第一候选；未验证 |
| 微信输入法 | 同上；第三方报告显示为 `ni'hao`；未验证 | 同上；未验证 |
| macOS 系统拼音 | 同上；第三方报告显示为 `ni hao`；未验证 | 没有对应接口 |

- 第三方报告见 [openidea #9269](https://github.com/l0ng-ai/openidea/pull/9269)。
- 已经选了一部分词时，A 留下的是 `你hao` 这样的混合文字，与屏幕一致。
- 两个方案都不会自动选第一候选。

**问题 2 的取舍。** 去掉分隔符能得到 `nihao`，但程序分不清分隔符是输入法加的还是用户打的（`xi'an` 会变成 `xian`）。原样写入最简单，也不用猜。

## 建议的规则

1. **位置与次数。** 文字写在组字所在处，经唯一的 mutation gateway，是一个 generation、一个 undo entry，类型仍为 IME commit。
2. **选区。** 组字正在替换选区时，照常替换。组字期间正文已被别的操作改变时，沿用现有规则：插入到改变后的 caret 处，不替换。
3. **点击 Source。** 先按点击前的画面确定目标字符，再写入，然后把目标换算到新文本。
   - 组字文字是盖在正文上画的，不推开后面的字，所以不能写入之后再用原坐标去找。
   - 目标落在被替换的选区内时，caret 放到新文字末尾。
   - 点在组字文字本身上时，写入后按该处坐标取 caret，得到大致对应的字符。
   - 这次按下只算单击；带 Shift 时从新文字末尾起延伸选区。
4. **视口不动。** 这次写入不滚动 Source，也不让 Preview 跟随到组字处；用户正在看的是点击的位置。
5. **不重复。** 结束组字后，到下一次组字开始之前，忽略迟到的 `Commit`。下一次组字以 `Enabled` 或非空的 `Preedit` 为准。
   - Windows 上 winit 在每次组字开始时发 `Enabled`；macOS 上它只在有标记文字时才发 `Commit`。
   - 若某个输入法不理会取消，有两种后果：继续打字母时，旧拼音会再出现一次，可以撤销；直接选候选词时，这个词被当作迟到的结果忽略，正文里只留下拼音。
6. **不接受编辑时不写。** 恢复待处理、资产对账、隐藏或退出进行中，组字文字照旧丢弃。
7. **其他按下不变。** 滚动条、提示条与不切换视图的工具栏按钮不结束组字（切换视图见问题 4）；按 Search 面板仍给出诊断；Search 与透明度输入框的规则不变。

### 问题 3：点击 Preview

Split 中点击 Preview 时，写入会推进 generation，显示中的 Preview 帧随即过期。过期的帧上不能开始选择，也点不开链接，
要等 1 秒的 debounce 与重新构建（`preview_runtime.rs:266`、`preview_input.rs:156`）。两种做法：

- **按下时写入：** 不会有文字悬着，但这次点击不能选字或打开链接，与“点击照常生效”的要求冲突。
- **松开时写入（建议）：** 按下时就结束输入法的组字，文字留在会话里并继续显示；松开后写入。拖选与链接照常生效。
  - 关闭输入法后到达的 `Disabled` 等事件现在会取消组字（`input.rs:37`），所以待写入的文字要单独保存，不受这些事件影响。
  - 写入发生在这次松开的其他处理之后，否则链接会因帧过期而打不开。点在复制侧条上时，松开走另一条路径，同样在复制之后写入。
  - 按住期间仍算组字中：窗口不自动收起，不把键盘交给 Search。此时按 Esc 则丢弃文字，与取消组字相同。
  - 代价一：按住期间文字还没进正文。失焦、改变大小或切换视图使按住提前结束时，立即写入；若此时窗口已在隐藏或退出，则丢弃。
  - 代价二：约 1 秒后新帧到达，刚选中的内容会取消选中（`crates/stickymd-app/src/flow/preview_io.rs:65`）。现在任何编辑之后都是这样。在那之前可以复制。

### 问题 4：其他会丢掉组字的地方

| 场合 | 代码 | 现状 | 建议 |
| --- | --- | --- | --- |
| Esc | `escape.rs:27` | 取消组字 | 不变 |
| 失焦 | `crates/stickymd-app/src/session/events.rs:28` | 丢弃，正文有改动则保存 | 先上屏，再保存 |
| 切换视图 | `crates/stickymd-app/src/session/view.rs:56` | 丢弃 | 先上屏，再切换 |
| 撤销或重做键 | `note_keys.rs:228` | 只取消组字 | 不变 |
| 剪切、粘贴 | `note_keys.rs:208`、`:216` | 丢弃，再对原选区操作 | 不变；按键仍归组字 |
| 隐藏到托盘、贴边收起 | `window_runtime.rs:208` | 丢弃 | 不变 |
| 正文不接受编辑 | `input.rs:37` | 丢弃 | 不变 |

- 失焦比点击更常见，丢字的后果相同，所以建议一并处理。它会改变 `phase-08.md:328` 与 `phase-14.md:461` 所写的“失焦取消正文组字”。
- 隐藏前是否需要保存，在丢弃组字之前就已判定。此时写入可能漏掉最后一次保存，要改关闭流程的顺序，不宜放进这次。
- 失焦与切换视图也要让输入法放弃组字，并同样忽略迟到的 `Commit`。
- Search 输入框里的组字在失焦时仍然取消，与正文不同；要一致须另行决定。
- 若只批准点击，失焦与切换视图保持现状，其余设计不受影响。

## 对规格与代码的影响

批准后按此顺序修改：

1. `07` #common-editing 与 #ime-semantics 写入上述规则；`06` 注明这次写入不带动 Preview；`docs/features/00_v1_product_behavior.md` 加一条用户可见说明。
2. 共享层：规则 4 需要给这次编辑带一个“不跟随”的标记，因为现在每次编辑都会露出 caret 并让 Preview 跟随。`EditorSession` 增加“结束并取出组字”与忽略迟到 `Commit` 的状态；`pointer.rs` 按规则 3 处理点击。
3. 宿主接口增加一个“放弃当前组字”的方法，这是新的平台能力，需要随本提案批准。
   - Windows：`apps/stickymd-win` 的 adapter 调用 `ImmNotifyIME`，`windows` crate 增加 `Win32_UI_Input_Ime` feature，不增加依赖。须在关闭输入法之前调用。
   - macOS：`apps/stickymd-mac` 的 adapter 经现有的 `objc2` 发送 `unmarkText`。
4. 验收：改 `docs/acceptance-cases/phase-19.md` 的 P19-S07（结束组字的按下只算单击）；P19-F08（Search 与正文组字的键盘归属）不变；新增下面各行。

## 验证

**自动化（共享 crate）：** 写入位置、一次撤销、替换选区、点击在组字前 / 后 / 之上 / 被替换选区内、视口不动、迟到的 `Commit`、
下一次组字正常、Preview 的拖选与链接、按住时失焦、不接受编辑时不写、Search 与透明度输入框不变。

**真实输入法，全部 `NOT TESTED`。** Windows 建议扩展现有的 G4-06（微软拼音与微信输入法的真实组字）；macOS 系统拼音在 `mac-test` 虚拟机里由程序操作；
macOS 微信输入法只装在 USER 本机，留给 USER。每种输入法检查：

1. 组字中点击 Source 别处：文字留在原处，只有一次；记下实际写入的字符串。
2. 接着输入并选词：新词在点击处，旧拼音不再出现。
3. 组字中点击并拖选 Preview：文字留在原处，能复制选中的内容。
4. 选中文字后组字再点击：选中的文字被替换，撤销一次恢复。
5. 组字中按 Esc：什么也不留下。
6. 批准问题 4 后，加上切到别的窗口与切换视图。

只有真实运行能回答的：组字串的确切形状、`CPS_CANCEL` 与 `discardMarkedText` 是否被各输入法遵守、取消时各输入法发出的事件及顺序。

## Resolution

2026-12-24，USER 在本会话中批准四项建议，原话“按建议实施”。规则写入 `07` #composition-kept。实施时补充两点：

- 写入会移动指针下的文字，所以结束组字的那次按下，在指针移动达到拖动阈值之前不拖出选区；否则手稍微一抖就会选中几个字。
- 切换视图与失焦时先写入正文，再执行原有步骤，顺序与透明度输入框的失焦提交相同。

同日的跨模型审查（Codex，只读代码）之后又补充：

- 组字文字与被替换的选区相同时，正文不变，但选区结束；否则接着输入的字会盖掉刚保留的文字。
- 被替换的选区超过 undo 的 4 MiB 预算时丢弃组字文字、保留原文。写入后无法撤销，而用户并没有提交这段文字。**这条不在批准的提案里，待 USER 确认。**
- 组字文字盖住行尾时，按在它右侧空白处，caret 在新文字末尾，不越过被盖住的字。
- 按住 Preview 时，撤销、重做、剪切与粘贴键丢弃文字；退出时一律丢弃组字，退出被取消后也不恢复。

审查另指出两个改动之前就有的缺陷，未在此修复：选中文字后组字，期间外部重载或按全选，再正常选词提交时，会按旧选区或全选范围替换正文。
原因是输入法在 `Commit` 之前总是先发空的 `Preedit`，组字开始时记下的替换范围此时已丢失。
（2026-12-25 在分支 `fix/composition-range` 修复；同时，Esc、撤销、剪切等由应用取消的组字也让输入法放弃，见 `07` #composition-kept。）

其余未修的发现：

- 点击正文后立即打开 Search 或编辑透明度时，迟到的 `Commit` 会进入那个输入框，因为“忽略迟到的 `Commit`”只管正文。winit 把放弃组字引发的事件排在
  这次按下之后立即送达，按源码看轮不到用户再按键；等真实输入法检查证实。
- 编辑出错时组字文字随之丢失，只留下错误提示；切换视图被配置拒绝时，文字已经写入。前者需要选区无效或 generation 用尽，后者需要配置 revision 用尽，没有找到正常操作能触发。
- 四项原生行为只能实测，已并入 [Phase 19](../acceptance-cases/phase-19.md) 末尾的检查：放弃组字失败后输入法又重新开始、macOS 上文字作为普通按键到达、
  按住 Preview 时丢失鼠标捕获、输入法先于失焦通知清空组字。

同日的 Windows 实测（脚本驱动，微软拼音与微信输入法）没有出现上述原生行为造成的重复或丢失，按 Ctrl+F 也没有旧组字进入搜索框；
结果与未能检验的一项见 [Phase 19](../acceptance-cases/phase-19.md) 末尾。macOS 仍未测。
