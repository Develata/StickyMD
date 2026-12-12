# RISK：用访达移动外层文件夹不能解除 App Translocation，便携版的说明走不通（2026-12-12）

## 结论

- 0.3.0 候选包（R `8a75ebf5`，ZIP `050702ae…`，候选 receipt `8034c100…`）的便携版说明经实测是错的。
- README 与程序内提示都让用户“用访达把整个 StickyMD 文件夹移到别处”。照做之后，app 仍在随机化的只读位置运行，于是提示“当前目录不可写”并退出。
- 程序在数据安全上的表现是对的：两次都没有写入任何文件。
- 错的是说明本身。它出自合同 [`05_document_persistence.md:130-131`](../plan/05_document_persistence.md)，那里规定随机化时的提示就是这一句。
- 因此这是平台事实证伪了合同，按 AGENTS.md 的 Architecture Change Rule 提交本报告，请 USER 决定。
- **下载路径五行一行都没有登记。** 原因：修正的路径都会改动发布字节，使本候选上的记录失效。

## 重现步骤

两台虚拟机都从固定镜像克隆，镜像为 `ghcr.io/cirruslabs/macos-golden-gate-vanilla@sha256:b35695ce…`，系统 macOS 27.2 `26B123`。

1. 在虚拟机里用 Safari 从 `http://192.168.64.1:8765/` 下载候选 ZIP。Safari 会自动解压到 `~/Downloads/StickyMD/`；文件夹与 `.app` 都带隔离标记 `0083;…;Safari;…`。
2. 解压出的 8 个文件与候选 ZIP 的内容逐字节一致。
3. 用访达把整个 `StickyMD` 文件夹从“下载”拖到侧栏的“文稿”。
4. 在访达里双击 `~/Documents/StickyMD/StickyMD.app`：被拦下，然后在“隐私与安全性”中点“仍要打开”，再输入管理员密码。

## 观察（已验证）

| | 克隆 A（`dpath-a`） | 克隆 B（`dpath-b`，全新，严格按 README） |
| --- | --- | --- |
| 移动后 `.app` 的隔离标记 | `0083`（没有 0x0100） | `0083`（没有 0x0100） |
| 首开时进程路径（批准前） | `/private/var/folders/…/AppTranslocation/…/d/StickyMD.app` | 同左 |
| 批准后的隔离标记 | `00c3` | `00c3` |
| 批准后进程路径 | `AppTranslocation/…` | `AppTranslocation/…` |
| 程序提示 | “当前目录不可写，请先把 StickyMD.app 拖进“应用程序”，或把整个 StickyMD 文件夹移到别处。cannot create a file: Read-only file system (os error 30)” | 同左 |
| 点“好”之后 | 进程退出；文件夹内文件树不变，没有 `note/` | 同左 |
| Gatekeeper 策略 | 设置中显示“App Store 与已知开发者” | 开机时评估关闭。`sudo spctl --global-enable` 后为“仅 App Store”，在设置中改为“App Store 与已知开发者”没有生效 |

两台克隆还有以下差异：
- **策略不同：** 克隆 B 的拦截框是 “can't be opened because it was not downloaded from the App Store”，只有“OK”与“Show in Finder”两个按钮。“仍要打开”在两种策略下都有。
- **随机化与策略无关（推断）：** 随机化在批准前的启动时就已发生，所以推断策略差异不影响结论。但这一点没有在两种策略下分别验证。
- **两台互补，没有一台既干净又在默认策略下：**
  - 克隆 A 是默认策略，但不干净：之前做过 D01、多次重新下载，一次拖动带走了两个文件夹。
  - 克隆 B 是全新、严格按 README 操作的，但策略是“仅 App Store”。这正是[公开分发决策报告](2026-11-19-macos-public-distribution-decision-r2.md) G0 中“只作记录，不作决定依据”的条件。
  - 两台的结论一致。

**诊断（不对应任何行，范围很窄）：**
- **操作：** 在克隆 B 上，用访达只把 `StickyMD.app` 本身拖进空文件夹 `~/Documents/P/`。
- **隔离标记：** 由 `00c3` 变为 `01c3`，多了 0x0100。D01 里把 app 拖进 `/Applications` 时也是 `0083` 变 `0183`。
- **打开结果：**
  - 第一次双击没有启动任何进程，第二次才启动。
  - 进程运行在 `~/Documents/P/StickyMD.app`，没有随机化。
  - 因为目录在“文稿”下，系统先弹出隐私授权“StickyMD would like to access files in your Documents folder”。
  - 点“允许”后，便签建在 `~/Documents/P/note/`，即以便携版运行。
- **局限：**
  - 这份 app 在移动前已经批准过（`00c3`），策略也是“仅 App Store”。
  - README 若改用此做法，会按这个顺序：新下载，只拖 `.app` 到别处，首开，“仍要打开”。这个顺序在 `/Applications` 以外没有测过。
  - 最接近的证据是 D01，它在 `/Applications` 里按这个顺序走通了。

## 根因（推断）

- 访达只在它移动的那个 `.app` 本身上设“用户已移动”标记（隔离标记的 0x0100 位）。移动外层文件夹时，里面的 `.app` 不会被标记，所以随机化不解除。
- 观察支持这一推断：两次移动外层文件夹都没出现这一位，两次直接移动 `.app` 都出现了。
- 本报告没有找到 Apple 的一手文档来支持它。[公开分发决策报告](2026-11-19-macos-public-distribution-decision-r2.md)原计划用 G1b、G2 两项实验验证“移动整个文件夹能否解除随机化”，后来改到安装版报告第 8 节的下载路径，即本次运行；在此之前，这句说明一直是推断。

## 对规格的影响

写有“移动整个文件夹”这一做法的地方（`rg` 查到的全部）：

- **合同：**
  - `docs/plan/05_document_persistence.md:130-131`，便携版在随机化下的提示文字；
  - `docs/plan/11_testing_and_release.md:450`，下载路径行写的是“拖进“应用程序”或移动文件夹”。
- **投影与说明：**
  - `docs/features/00_v1_product_behavior.md:27`（便携版做法）与 `:31`（提示文字）；
  - 仓库根目录 `README.md:199`；
  - `docs/acceptance-cases/phase-18.md:25`：P18-L11，不可写提示的建议包括“移动整个文件夹”；
  - `phase-18.md:55`：P18-D03，“把外层文件夹移到别处再打开：便携版”。在 macOS 27.2 的这两个样本上，按现有写法这一行不会通过。
- **工具说明：** `tools/manual/macos-r03-translocation.md:35`，引用了提示原文。
- **历史报告：** 安装版报告（`2026-11-19-macos-installed-note-location-r2.md:161,202,219`）。它是报告，不需要改。
- **产品代码：** `apps/stickymd-mac/src/paths.rs:128-130` 与 `:307` 的测试。
- **打包模板：**
  - `tools/stickymd-package/src/macos/package_readme.txt:7,29`；
  - `tools/stickymd-package/src/macos/content.rs:291` 的测试短语。
  - 打包 crate 整体计入两个平台的构建输入（`11_testing_and_release.md:1038`）。

**无论怎么修，新的 R 都要换身份（已验证）：**
- 当前 `main`（`37f94e1`）在 R 之后多了一个只改 `Cargo.lock` 的提交（`git diff --stat 8a75ebf HEAD` 只有这一个文件）。
- 在 `37f94e1` 上，用当时构建的 `stickymd-package app-inputs` 算出的产品输入指纹为 `744c4426…`；R 的候选记为 `0fb28626…`。
- 新的 R 必须在 `origin/main` 上，所以只改 README 也会换掉 macOS 的产品身份。只改 README 不比连提示一起改便宜。
- `Cargo.lock` 按原样计入两个平台的构建输入，所以 Windows 的构建输入指纹也会变。这一条是按 `11:1038` 的规则推断，没有计算 Windows 指纹。

## 可选路径

1. **改为“用访达把 StickyMD.app 本身拖进你想放便签的文件夹”**（推荐）。
   - 依据：诊断走通了一次，但范围很窄，见上文“局限”。
   - 定稿前建议在克隆 A（默认策略）上按 README 会写的顺序确认一次：新下载，只拖 `.app`，首开，“仍要打开”。这要 USER 输一次密码；本报告没有做。
   - 需要改的地方：上一节列出的合同、投影、程序提示与 README 模板。可以顺带提醒：放在“文稿”“桌面”“下载”下会弹出隐私授权。
   - 代价（按上一节，新的 R 无论如何都要换身份）：
     - 两个平台的新候选；
     - macOS 的 `mac-gui`、资源、注销三类运行，人工行收据与 waiver 都要在新身份上重做；
     - Windows 侧按新的构建输入指纹重新核对或重建；
     - 下载路径五行在新候选上重走。
2. **便携版改为“整个文件夹移到别处后，再把 StickyMD.app 用访达拖出来再拖回去”**：能解除随机化（推断，未测），但步骤别扭；代价与路径 1 相同。
3. **README 让用户执行 `xattr -dr com.apple.quarantine StickyMD`**：面向一般用户过于技术化，而且等于教用户绕过隔离；代价同路径 1。不推荐。
4. **本版照发，在发布说明中更正便携版做法**：
   - 不改字节。
   - 但 `11_testing_and_release.md` #macos-release-gate 要求下载路径五行齐全，而且这一版不可 waiver，所以需要 USER 批准修改合同。
   - 包内 README 与程序提示仍然是错的。

## 本次下载路径各行的状态（均未登记）

- **P18-D05**（真实下载路径），克隆 A：
  - 在访达首开被拦，拦截框为 “StickyMD” Not Opened。
  - 在“隐私与安全性”中点“仍要打开”，由 USER 输入密码。
  - 写入标记 `dpath marker one`，从状态栏“退出”后重开，标记还在，也没有再被拦。
  - 偏差：重开用的是 SSH 里的 `open /Applications/StickyMD.app`（LaunchServices），因为访达双击在后台被拒。
- **P18-D01**（拖进 `/Applications`），克隆 A：
  - 访达拖入后，`.app` 的隔离标记为 `0183`，没有随机化。
  - 以安装版运行，便签在 `~/Library/Application Support/StickyMD/StickyMD/note/`。
- **P18-D02**（拖进 `~/Applications`）：没有走完。
  - 从 `/Applications` 往外拖时，访达只建了替身，没有移动 app。
  - 这份 app 已用 SSH 里的 `rm` 删除。
- **P18-D03**：见上文，与 README 矛盾。
- **P18-D04**（在解压原地打开）：没有运行。克隆 B 用在了 D03 的复现上。

## 证据（ignored）

- `dist/evidence/dpath-2026-12-12/a/`：克隆 A 的各步记录、截图、文件哈希，以及 `NOTES.txt`，其中记有 `StickyMD-2` 被重新下载覆盖、两处偏差等。
- `dist/evidence/dpath-2026-12-12/b/`：克隆 B 的复现与诊断。
- 两个目录各有 `sw_vers.txt`。

## Resolution（2026-12-13）

USER 选择路径 1，原话：“改为拖 app 本身”。在分支 `fix/macos-portable-drag-app` 上：

- **合同：**
  - `05` 的便携版提示改为“请先用访达把 StickyMD.app 本身拖进“应用程序”或别的文件夹。”，并写明只有用访达移动 `.app` 本身才解除随机化；
  - `11` 的下载路径行同步。
- **程序与校验：**
  - `paths.rs` 的提示与测试；
  - smoke 中 R03 判定的整句与反例，反例新增 0.3.0 第一批候选的那一句；
  - smoke README 与 R03 手册引用的原文。
- **包内 README 模板：** 便携版改为拖 app 本身，并提醒“文稿”中的访问授权。
  - 便携版升级原来写的是“解压新版本，把旧的 `note/` 拷进新的 StickyMD 文件夹”。这一步因同一原因也走不通：新 app 没有经访达移动。
  - 现改为：用访达把新的 `StickyMD.app` 拖进放便签的文件夹，替换旧 app。
- **投影与说明：** 功能投影、`phase-18` 的 P18-L11 与 P18-D03（只改要求文字，Mode 不变）、根目录 `README.md` 与 `README.en.md`、0.3.0 发布说明。

**仍未验证（推断）：**
- **完整顺序：** 新下载，只把 app 拖到 `/Applications` 以外，首开，再“仍要打开”。诊断里的那份 app 移动前已经批准过。新候选上的 P18-D03 会覆盖这一项。
- **依赖访达复制或替换的三处说明：** 访达复制整个便携文件夹得到第二张便签；访达替换旧 app 完成便携版升级；安装版复制并改名的 app。三者都取决于访达复制或替换时是否保留或设置“用户已移动”位。下载路径的五行都不覆盖这三处。

**预检（2026-12-13，克隆 A，未输入密码、未批准任何一份）：** 用同一份候选字节检查上面列出的推断。每项只看首次被拦下的那次打开时，进程运行在哪里。
- **新下载后只拖 app：** Safari 新下载（`0083`），用访达只把 `StickyMD.app` 拖进 `~/Portable`，标记变为 `0183`，事件 UUID 不变。双击后进程在 `~/Portable/StickyMD.app`，没有随机化挂载，随后被拦下。
- **访达复制文件夹：** 对 `~/Portable` 执行“文件 → 复制”，副本里的 app 保留 `0183`。双击后进程在副本的真实路径，没有随机化挂载。
- **访达替换升级：** 再下载一次（新的事件 UUID），用访达把新 app 拖进 `~/Portable` 并选“替换”，得到带新 UUID 的 `0183`。双击后进程在真实路径，没有随机化挂载。
- **仍未覆盖：**
  - “仍要打开”之后的行为与便签写入，需要管理员密码；
  - “文稿”的访问授权；
  - 安装版复制并改名的 app；
  - “仅 App Store”策略。
- **证据：** ignored 的 `dist/evidence/dpath-2026-12-13-precheck/`。

**审查后的更正（2026-12-13，Codex 审查 `37f94e1..218b1a1`）：**
- **措辞过宽：** 上文 Resolution 写“只有用访达移动 `.app` 本身才解除随机化”，超出了证据。证据只覆盖 macOS 27.2、本候选，以及同一卷内的访达移动。`05` 已改为按观察陈述。跨卷拖动在访达里是复制，没有测过。
- **便携版说明补上前提：** 在本机新建一个空文件夹；文件夹里已有 `note/` 时，打开的是那一张；访问授权写成“系统询问时”。
- **R03 手册：** 写明判定要求整句逐字相同，旧句只供排查。
- **下载路径的来源：** 下载路径行改为以 P18-D01–D05 为准，安装版报告第 8 节只作来源。
