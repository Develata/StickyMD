# 提案：资源测量记录并限定输入法（2026-12-24，USER 已批准，见文末 Resolution）

## 结论

建议**每次都记录输入法；正式资格化只在英文键盘布局或微软拼音下进行，否则在采样前以 `ENVIRONMENT_BLOCKED` 停下**。工具不替操作者切换输入法。

- 只记录：读数仍会随输入法差约 5–6 MiB，只是事后能解释。
- 由工具固定：读数最整齐，但工具要改动整个登录会话的输入法，进程被强制结束时来不及改回。
- 限定加记录：读数可比，不改用户设置；代价是操作者开始前可能要按一次 Win+空格。

这会改 `docs/plan/11_testing_and_release.md` 与资源收据格式。USER 批准之前，不改合同，也不改代码。
前置的 [PR #42](https://github.com/Develata/StickyMD/pull/42) 与 [PR #45](https://github.com/Develata/StickyMD/pull/45) 都已合入 `main`（`9495f63`）。

## 问题

Windows 的输入法是载入到应用进程里的 DLL，所以它的内存算在 StickyMD 头上。资源收据不记录当时的输入法，两份收据的差别因此无法归因。

## 数据

来自 [Windows 合并检查](2026-12-23-windows-combined-check.md)，被测源码为 `bf94e9a0`。本次没有在 Windows 上运行任何东西。

**直接测得：** 空白便签的 private bytes。

| 输入法 | private bytes | 说明 |
| --- | ---: | --- |
| 英文布局 | 7.3 MiB | |
| 微软拼音 | 7.4 MiB | |
| 微信输入法 | 13.7 MiB | 进程多载入 14 个模块 |

**同一程序的两组图片测量，** private working set，单位 MiB，各两次：

| 读数 | `phase 07` | `phase 14` | 相差 |
| --- | --- | --- | ---: |
| Preview，滚动前 | 14.4、14.5 | 14.4、14.6 | 约 0 |
| Split，滚动前 | 13.9、13.9 | 18.8、18.9 | 约 5 |
| 离开 Preview、切到 Source 之后 | 13.3、13.4 | 18.0、18.2 | 约 5 |

**推断：** `phase 14` 那几组处于微信输入法，`phase 07` 接近英文布局。当时没有记录，无法证实。差别只出现在正文可输入的视图，与产品在 Preview 中关闭输入法
（`crates/stickymd-desktop/src/shell/window_interaction.rs` 的 `ime_allowed_for`）相符，但这不是证明。

**对硬门的影响：**

- 逐次的 private working set 上限是 Source 40、Preview 52、Split 64 MiB，提前结束的 70% 线是 28、36.4、44.8 MiB。缩放组实测最大为 13.8、11.4、19.1 MiB；
  即使全部再加 6.4 MiB，也不越过 70% 线，所以缩放组的判定与测量次数不变。
- 没有核对的有门场景：source-preview 与 math 两组那次没有测；窗口组的可见、收起与托盘隐藏（上限 36，70% 线 25.2 MiB）在那份报告里没有列出读数。
- 压力循环的 private bytes 增长上限只有 8 MiB。若输入法在压力开始之后才载入，单这一项就可能用去约 6 MiB。那次实测增长为 1.1 与 1.7 MiB，没有出现这种情况；是否会出现，未验证。

## 可选路径

| | 方案 A：固定 | 方案 B：只记录 | 方案 C：限定加记录（建议） |
| --- | --- | --- | --- |
| 做法 | 每组开始前切到微软拼音，结束后改回 | 照旧测量，写下当时的输入法 | 同 B；正式资格化时不在允许名单即停 |
| 新收据之间可比 | 是 | 只有输入法相同的才可比 | 是 |
| 改动用户环境 | 是，整个会话，每组约半小时 | 否 | 否 |
| 主要风险 | 强制结束后留下改过的输入法；须先验证能否作用于随后启动的进程 | 正式收据仍可能混用两种输入法 | 操作者忘记切换，损失一次启动 |
| 工具改动 | 最大 | 最小 | 比 B 多一处判定 |

A 的补充：现有 `ImeProfileGuard`（`tools/stickymd-smoke/src/window_control/ime_profile.rs`）须先有产品窗口才能激活，这里要改成先激活、再启动产品。
微软文档说 [`TF_IPPMF_FORSESSION`](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfinputprocessorprofilemgr-activateprofile) 作用于当前桌面的所有线程，
没有说明对随后启动的进程是否有效。

C 的取舍：

- **用允许名单，不判断“是否第三方”。** 名单内只有测过、相差约 0.1 MiB 的两种：英文键盘布局与微软拼音。其他布局与其他微软输入法没有测过，不在名单里；要加入须先测。
- **微信输入法下的内存不再有正式读数。** 它仍是一级验收输入法，功能由 G4-06 覆盖；它的内存不由 StickyMD 决定，现有读数离上限也远。需要时可用诊断运行测，收据会写明输入法。
- **只限正式资格化。** `phase 07 --resources`、选组与续跑等诊断运行只记录，不拒绝。

## 合同与收据的改动（按 C）

1. **检查时机：** 长采样前读一次并判定；每次内存读数时再读一次，与开始时不同则该次测量失败，与现有的窗口状态复核相同。
2. **记录的位置：** 作为资源组结果（`results[]` 中的一项）的结构化字段 `input_method`，成功、失败、检查点与诊断输出都写。
   不能放在 `resource_protocol` 那一层：它只在登记成功时才加上；也不能写进 `detail`：失败时它整个换成错误文字，而超限时最需要归因。
   - 例：`"input_method":{"kind":"text-service","language":"0804","layout":null,"class":"<GUID>","profile":"<GUID>","name":"Microsoft Pinyin"}`。
   - 键盘布局的 `kind` 为 `keyboard-layout`，两个 GUID 为 `null`，`layout` 写布局标识，否则同一语言的两种布局分不开。
   - 名称只取自工具内的已知表，未知的写 `null`。不写路径与模块名，符合 `11` 对环境事实的隐私要求。
3. **模块数：** 每次内存读数，以及窗口压力与缩放压力各自的前后，都记一次产品进程的已载入模块数（`count`），没有上限。压力前后不同，说明中途载入了模块，增长读数须据此解读。
   输入法身份由工具进程读取，模块数取自产品进程，两者互相印证。
4. **版本：** `resource_protocol` 由 2 升为 3，登记时缺少 `input_method` 或模块数即拒绝，不当作“未知”放行。通用的 `schema_version` 不变。
5. **诊断缓存：** 环境身份（`tools/stickymd-smoke/src/qualification/resource_diagnostics/identity.rs`）目前不含输入法，所以在一种输入法下存的样本，换了输入法仍会被复用。须加入输入法身份，目录由 `v3` 改为 `v4`。

## 与旧收据的可比性

- 旧收据的输入法一律是“未知”，不回填，也不改写。
- 新旧相比时，Source 与 Split 的差别在约 6 MiB 以内的，不能归因于产品；Preview 看来不受影响，但只有上表两组数据。
- 旧收据不再能沿用，五组资源都要完整重测。这不是额外成本：PR #45 已改动资源工具，本来就要重测。本改动若赶在下一次 Source Freeze 之前合入，只需测一轮。

## 实施前须在 Windows 上确认

1. 工具进程用 `GetActiveProfile` 读到的，是否就是新启动的 StickyMD 实际使用的输入法；包括打开“为每个应用窗口使用不同的输入法”时。微软文档没有说明它的作用范围。
2. 英文布局、微软拼音、微信输入法下的模块数是否稳定可分。
3. 微软拼音与英文布局在 Source、Split 的 private working set 上是否也只差约 0.1 MiB。现有依据只是空白便签的一次 private bytes。

第 1 项若不成立，改以产品进程的模块判定，并先回来修改本提案。

## 不在范围内

- 启动与延迟测量同样没有记录输入法，影响没有测过。
- macOS 的 `mac-resources` 不记录输入源；`mac-gui` 与延迟测量已要求 US/ABC。macOS 上的影响没有测过。

## 需要 USER 决定

1. 采用 A、B 还是 C（建议 C）。
2. 若采用 C，允许名单是否为“英文键盘布局与微软拼音”。

## 对规格的影响

批准后修改 `11` 的 #resource-module-qualification（检查时机、收据、诊断缓存）与 #resource-early-stop（协议与缓存版本）。不改产品，不放宽任何硬门。

## Resolution（2026-12-24）

**USER 决定：“限定并记录”。** 即方案 C，允许名单照提案。合同见 `docs/plan/11_testing_and_release.md` #resource-input-method。

实施与提案不同之处：

- **模块数的时刻：** 窗口压力与缩放压力的模块数和压力前后的内存读数在同一时刻取，不在整个压力过程的外侧。窗口压力先预热一遍再取基线，
  预热时载入的模块若算进“中途载入”，会误导对增长的解读。
- **滚动前后的读数：** 图片缓存场景滚动前后各有一次 private working set（没有上限），这两处不记模块数；同一次运行的样本照记。
- **共享的场景：** 同一命令中，后一组会沿用前一组测过的场景。两组开始时的输入法若不同，该组失败，不把别的输入法下的样本写成自己的。
- **复核的时机：** 除每次内存读数外，每个 CPU 窗口与压力过程结束后也复核一次。否则最后一次 CPU 期间切换不会被发现，压力中途切换只会报告增长超限。
- **英文键盘布局** 定为美式布局 `04090409`。Windows 合并检查没有写明所用英文布局的标识，这是推断，由下面的实机确认核对。

**“实施前须在 Windows 上确认”的三项没有在实施前完成：** 本次没有可用的 Windows 桌面。读取集中在一个函数，收据、校验与缓存都不依赖它怎么读，
第 1 项若不成立，只改这一处与合同。

### 待办：Windows 实机确认（开始正式资源资格化之前必须完成，最好在合入 `main` 之前）

Windows 上的读取、逐次复核、拒绝并入与正式入口的拒绝都只编译过，没有执行过；诊断缓存身份随输入法改变也没有测试。读取一旦失败，所有资源测量都会失败。

1. 在 Windows 上运行 `cargo test -p stickymd-smoke --locked`。其中 `runtime::resources` 与 `window_control::ime_profile` 的单元测试在 macOS 上不存在。
2. 独占桌面、干净的 checkout 与它的 Release 构建，没有 StickyMD 在运行。分别选定平时用的英文输入、微软拼音、微信输入法，各运行一次：
   `cargo test -p stickymd-smoke --locked native_input_method_probe -- --ignored --nocapture --test-threads=1`（先设 `STICKYMD_SMOKE_PROBE_REPOSITORY`），
   提示时在 StickyMD 窗口内切换一次。打开“为每个应用窗口使用不同的输入法”后再各运行一次。
   - 工具读到的（`tool_before_start`、`tool_after_warmup`）须与产品模块列表所示的输入法一致；切换后出现 `switched`，模块列表随之改变。
   - 英文与微软拼音须为 `accepted=true`，微信为 `false`。英文若为 `false`，错的是已知表里的 `04090409`，把实际的 `layout` 报回来。
   - 记下各输入法的模块数，以及 Source 与 Split 的 private working set。同一输入法两次运行的模块数应相同。
3. 有 Promoted Candidate 时，在微信输入法下发起正式的 `phase 14 --resources`：须在采样前报告 `ENVIRONMENT_BLOCKED`、非零退出，五类账本的字节不变。

起先为此加过一条验收行 P14-A87，后撤去：探针只供人核对，不产生收据，这一行没有入口能把它关闭。三项改作 P14-A46（五组完整资格化）的前置条件。

### 对其他模块收据的影响

除五组资源外，本改动也动了共享的 `window_control`、`governance.rs` 与 `qualification/mod.rs`，它们计入全部模块的指纹，所以 G3、G4、G5、Runtime 与 Performance 的收据也会失效。
这没有增加重测：`v0.3.0` 之后、本改动之前，`main` 已改过 `window_control`，这些收据本来就已失效。

**独立审查。** 一名全新的 Opus 审查者只读审查 `698c560`（`agy` 的额度用尽，所以不是跨模型审查；没有在 Windows 上运行）：没有阻断项，4 项应修与 5 项小问题。
应修的四项都已改：CPU 与压力之后的复核、两个原生诊断漏写输入法、探针在输入法不一致时不给出模块列表、P14-A86 的通过范围写得过大。小问题中，模块枚举改为短暂重试，文字已更正；
保留的一处是行为差异：`ImeProfileGuard::restore` 失败后，析构时会再试一次恢复，此前那次重试是空操作。

第二轮只审查修复部分（`698c560..15cee14`，同样是 Opus，不是跨模型审查）：没有阻断项或应修项，2 项小问题。过时的模块注释已改。保留的一处：桌面探针本身失败时，两个原生诊断的结果不带输入法，此时没有任何样本。

**模块边界。** 之后按 Develata 重申的代码要求调整：输入法的身份移到中立的 `input_method`，准入规则留在 `resource_plan/input_method`，`evidence` 与 `window_control` 不再依赖资源计划。
两种中文输入法的 GUID 只剩一份，G4 切换输入法时也用它；身份改为可直接复制的定长值，不再为每次读取分配字符串。收据格式、允许名单与门限都没有变。这一步在两轮审查之后，没有再做独立审查。

## Resolution 补充（2026-12-24，Windows 实测之后）

**上面“待办”的第 2 步在 `3a980d72` 上没有通过。** 环境为 Windows 11 26300，单屏 96 DPI；第 1 步的单元测试与 Release 构建都以 0 退出。读数见
`docs/plan/11_testing_and_release.md` #resource-input-method。两处不成立：

- **英文输入：** 那台机器用的是英式布局 `08090809`，没有安装美式布局，所以日常的英文输入被拒绝。上文把英文布局定为 `04090409` 是推断，错了。
- **每个应用窗口的设置：** 打开后，在便签里切到英文，窗口布局已是 `08090809`，工具仍读到微信输入法，报告 `no switch seen`。
  这种设置下新进程总以微信输入法启动，英文与微软拼音没有测成。

设置关闭时读取方式成立：工具在产品启动前与预热后的读数一致，切换都看到了。

**USER 决定：“这样改”。** 即名单加入英式布局 `08090809`；该设置打开时正式测量不开始，工具不代改，诊断照常运行并标明输入法不可靠。

实施：

- 该设置与输入法在同一个函数里读取（`SPI_GETTHREADLOCALINPUTSETTINGS`，微软文档写明 `TRUE` 为逐线程、`FALSE` 为整个会话），
  记在 `input_method` 的 `per_window` 中，所以逐次复核、并入检查与诊断缓存身份都自动包括它。协议 3 与缓存 `v4` 尚未合入 `main`，不再升版本。
- 准入规则仍只在 `resource_plan/input_method`，中立的 `input_method` 只报告事实。

**更正上文。** “切换后模块列表随之改变”与“模块列表须与输入法一致”只对微信输入法成立：微软拼音不往产品里载入自己的 DLL，模块列表与英文相同；
切走微信输入法后，它的 DLL 仍留在进程里。

**正式测量不受残留的 DLL 影响。** 五组的每次重复都把程序复制到新目录、启动新进程，结束时终止并等它退出（`runtime/resources.rs` 的 `measure_case`，
以及 `runtime/resources/` 下的 `window.rs`、`comparison.rs`、`zoom.rs`）。每组开始前先核对输入法，再启动任何产品进程；进程运行期间切换会被下一次复核发现。
剩下的缺口是两次复核之间切走又切回：不会被发现，DLL 却会留到那次重复结束，只能从各次重复的 `loaded_modules` 不同看出来。

### 待办：Windows 复测（只测改动的部分）

先退出 StickyMD，独占桌面，用含本次改动的干净 checkout。第 1 至 4 步在合入 `main` 之前做，第 5 步在开始正式的资源资格化之前做。

1. `cargo test -p stickymd-smoke --locked` 与 `cargo build --release --locked -p stickymd-win` 都以 0 退出。
2. 关掉“为每个应用窗口使用不同的输入法”，选英式英文，运行一次 `native_input_method_probe`（先设 `STICKYMD_SMOKE_PROBE_REPOSITORY`）。
   须为 `accepted=true`，名称为 `UK keyboard`，`per_window` 为 `false`。出现提示时不切输入法，只打开该设置：须出现 `switched`，且 `per_window` 为 `true`。
3. 保持该设置打开，设 `STICKYMD_SMOKE_RESOURCE_CASE=source`，运行（约四分钟）
   `cargo run -p stickymd-smoke --locked -- phase 14 --resources --resource-module=source-preview --json --evidence-file=target/input-method/per-window.json`。
   诊断须照常测完，控制台出现 `RESOURCE_INPUT_METHOD_UNRELIABLE`，结果的 `input_method` 中 `per_window` 为 `true`。
4. 关掉该设置，把输出改为 `target/input-method/changed.json`，再运行一次第 3 步的命令；第一行 `resource sample mode=source run=1` 出现后打开该设置，
   不要让别的窗口挡住便签。命令须在这个 CPU 窗口结束时以非零退出，错误为 `the input method is not the one this resource group started with`；
   结果为 `FAILED`，保留这一份样本，`input_method` 仍是开始时的（`per_window` 为 `false`）。之后清除该环境变量，恢复原设置。
5. 有 Promoted Candidate 时，分别在微信输入法下（设置关闭）与设置打开时发起正式的 `phase 14 --resources`：两次都须在采样前报告 `ENVIRONMENT_BLOCKED`、
   非零退出，五类账本的字节不变。

**独立审查。** 一名全新的 Opus 审查者只读审查 `391be51`（不是跨模型审查，没有在 Windows 上运行）：没有阻断项，1 项应修与 4 项小问题。应修的是上面的步骤原本不触发测量途中的复核，已加第 4 步。
小问题改了三项（两处措辞，拒绝文字补了断言）；保留的一项是正式入口调用拒绝判断的那一处没有自动测试，只由第 5 步核对。漏掉它时，登记前的收据校验仍会拒绝，但那时已经采样。

## Resolution 补充（2026-12-24，Windows 复测）

**上面复测的第 1 至 4 步在 `32379e32` 上全部通过；第 5 步仍为 NOT TESTED。** 以下据 Windows 会话的报告，登记时没有另行核对原始数据。这是诊断，不是资格化证据，验收行的状态不变。

环境：Windows 11 26300，单屏 96 DPI，该提交的干净 detached 检出，期间没有其他 StickyMD。设置用 `SPI_SETTHREADLOCALINPUTSETTINGS` 切换，结束后设置与输入法都已恢复。

1. **测试与构建：** `stickymd-smoke` 的测试 951 与 27 项通过，0 失败，36 项忽略；Release 构建以 0 退出。
2. **探针：** 以 0 退出。Source 与 Split 都是 `accepted=true`、`UK keyboard`、`08090809`、`per_window` 为 `false`，产品布局相同，42 个模块。
   提示后只打开该设置，约 3 秒内出现 `switched`，`per_window` 为 `true`。
3. **设置打开时的诊断：** 以 0 退出，控制台有 `RESOURCE_INPUT_METHOD_UNRELIABLE`；结果为 `PASSED`，`per_window` 为 `true`，两份样本。
4. **测量途中打开设置：** 开始时设置关闭。第一份样本出现约 2 秒后打开，约 60 秒后在 CPU 窗口结束时失败，以 1 退出，错误为
   `the input method is not the one this resource group started with`。结果为 `FAILED`，保留一份样本，`input_method` 的 `per_window` 仍为 `false`。

| 读数（字节） | private working set | private bytes |
| --- | ---: | ---: |
| 第 2 步 Source，英式英文 | 8937472 | 9949184 |
| 第 2 步 Split，英式英文 | 12476416 | 13897728 |
| 第 3 步 Source，第 1 份 | 14172160 | 16486400 |
| 第 3 步 Source，第 2 份 | 14397440 | 16646144 |
| 第 4 步 Source，微信输入法 | 14499840 | 16769024 |

- **第 3、4 步用的是微信输入法，** 上面的步骤没有指定。第 3 步的设置是打开的，输入法本就不可靠。
- **附带现象：** 第 2 步打开设置的同时，工具读到的输入法从 `UK keyboard` 变成 `WeType`，而产品布局仍是 `08090809`，也没有载入微信输入法的 DLL。
  这再次说明设置打开时工具的读数不能代表产品。那一步两个字段同时变了，所以它不能单独证明 `per_window` 的变化会被发现；第 4 步开始与复核时读到的都是 `WeType`，只有 `per_window` 不同，覆盖了这一点。

原始数据在 Windows 机器的 `E:\gitclone\StickyMD\dist\diagnostics\2026-12-24-windows-pr51-32379e32\`（不入库）。

**仍未测：** 第 5 步，即正式入口在微信输入法下与设置打开时的拒绝，须有 Promoted Candidate；真实测量中拒绝并入别的输入法或设置下的观测，上面的步骤没有包含它，只有单元测试。
