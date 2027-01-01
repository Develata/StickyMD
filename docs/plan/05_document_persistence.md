# 05_document_persistence.md - 文档持久化合同

## Metadata

- `Layer`: Runtime
- `Status`: Approved Contract
- `Version`: 0.4.0
- `Last Review`: 2026-11-19
- `Scope`: note.md 与 config.toml 的编码、换行、原子保存、崩溃恢复、外部修改处理、可写性与单实例身份

---

## Purpose

保证用户文本与配置在失败场景下不被静默丢失、不因正常保存失败产生半写 canonical 文件，
并维持“Note Root 即便签身份”的模型（便携版的 Note Root 就是程序目录，`01`、`02` #portable-and-installed）。

<a id="persistence-authority"></a>
## Boundary

- 本章定义持久化契约；线程调度与 coordinator 结构见 `03`/`04`。
- 所有磁盘写入必须经 Execution Domain 的文件 adapter；UI 线程不做文件写入。
- 运行时 canonical 文本权威始终是 `DocumentState`；`note.md` 是 durable representation。
- watcher 事件只是待验证 hint；它和磁盘 bytes 都不能直接修改 Source projection。
- 保存输入只能来自带 generation 的不可变 Document Snapshot。

<a id="persistence-semantics-vs-platform"></a>
### 共享语义与平台实现

本章的保存、OCC、恢复、外部修改与冲突规则是平台无关语义，由 Shared Application 持有（`03` 共享实现节）。
原子发布、真实文件身份、元数据与受保护操作由 Platform Host 的存储 adapter 实现，并以 Execution Receipt 上报；
Windows 实现见 `09` 实现映射。存储接口须覆盖完整的安全操作边界：带版本/预期指纹的保存、载入、观察与恢复请求，
普通保存不能被宿主升级为强制覆盖，平台错误码只作诊断，共享逻辑按语义化错误分类裁决。其他平台的原子名称替换
（如 POSIX `rename`）与目录同步是不同的保证，不能当作 Windows 原子发布的直接别名；非 Windows 存储 adapter 的
具体保证在建立对应宿主时另行批准。

<a id="storage-failure-classes"></a>
### 存储回执的失败分类

Windows adapter 把存储错误映射为 `03` 规则 4 的分类。新增错误变体必须显式分类；本表不改变 conflict、恢复候选或部分事务的独立处理协议，
资产事务与导出行为见 `08`。

| Windows 错误 | 分类 |
| --- | --- |
| Note：`Read`、`Metadata`、`ObservationChanged` | `Unavailable` |
| Note：其余变体 | `Failed` |
| Asset：`Directory`、`ChangedDuringProof` | `Unavailable` |
| Asset：其余变体 | `Failed` |
| Paste：`Read` | `Unavailable` |
| Paste：`Storage(inner)` | 继承 `inner` 的分类 |
| Paste：其余变体 | `Failed` |
| Export：全部变体 | `Failed`（保守的粗分类；按分类区分处理前须先细化） |
| Config：全部变体 | `Failed` |

Windows 存储端口当前没有 `Unsupported` 路径。

<a id="macos-storage"></a>
### macOS 存储映射

USER 批准（2026-11-10，[决定报告](../report/2026-11-09-macos-platform-decision.md)）。下列手段是 macOS adapter 的合同，语义规则仍是本章其余各节。

宿主在启动时按 #note-root 打开 Note Root 的句柄并在它上面取实例锁，再相对这个句柄打开 Note Directory 的 fd。启动阶段的配置、正文与资产读取，和运行期的正文、资产、配置、导出与 Preview，都从这同一个 Note Directory fd 派生（Preview 拿到的是同一个 fd 的副本，不按路径重开），全部操作走 `*at` 调用。导出的工作笔记保护比较 fd 与目标的设备号和 inode，不比较路径；相对图片以 `openat` 从该 fd 读取（`O_NOFOLLOW_ANY`）。资产的占用检查与枚举仍用 fd 的当前位置（`F_GETPATH`）得出的路径；它们只读，目录恰在其间被替换时最多误判占用或计数，写入与移动仍经 fd。目录在运行中被移动时这些操作仍落在原目录，同路径的新目录不被使用。目录被删除后由正文保存重建，正文写入受 guard 保护；资产与配置无 guard，继续持有已删除目录的 fd 并报失败，重启后恢复。每个 `NoteStorage` 调用是宿主内的一个完整事务。

| 操作 | macOS adapter | 与 Windows 的差异 |
| --- | --- | --- |
| 写 temp | `openat(O_CREAT \| O_NOFOLLOW \| O_NONBLOCK)`，已有的 temp 须是普通文件且 `st_nlink` 为 1。`config.toml.tmp` 通过检查后才截断；`note.md.tmp` 没有残留时以 `O_EXCL` 新建，有残留时按 #leftover-temporary 换掉。写入后 `F_FULLFSYNC` | 对等 |
| guard | `O_NOFOLLOW` 打开 target，读取并比对指纹 | 对等 |
| 发布（已存在） | `renameat` 替换，然后对目录 fd `F_FULLFSYNC`。“保留本地”走同一 guard，不跳过 | 检查与替换之间的 TOCTOU 与 Windows 相同 |
| 发布（首次） | `renameatx_np(RENAME_EXCL)`，`EEXIST` 转 Conflict | 对等 |
| 目录同步失败 | 名称已切换但持久性未确认：报保存失败，文本保持 dirty，退出被取消。adapter 记住这次已发布的指纹，下一次 guard 将其视为预期 | 无对应步骤 |
| 观察身份 | `(st_dev, st_ino, size, mtime_ns, ctime_ns)` | 对等 |

<a id="macos-kept-metadata"></a>
**保存保留用户设在 `note.md` 上的信息（USER 批准 2026-12-25）：** 权限、访达标签与创建时间在保存后不变，保存仍是原子替换。

实现规则：

- 保留的内容是权限位、ACL、全部扩展属性（访达标签在其中）、创建时间与所属组；持久化步骤不变，修改时间是这次保存的时刻。
- `note.md` 存在时，新的 `note.md.tmp` 创建时即为 `0600`，并清掉目录下传的 ACL 项；写完正文后依次复制扩展属性、创建时间、组、ACL、权限位，再与正文一起做那一次 `F_FULLFSYNC`（换掉残留的 temp 时，正文在改名之前已单独落盘一次）。目录下传的 ACL 项在写入正文之前清掉，不防其他账户抢在创建与清除之间打开这个空文件。
- 复制失败不使保存失败，也不提示：失败只会让新文件更严。组或 ACL 没有复制成功时只保留所有者的权限位；扩展属性或创建时间丢失则照常保存。
- 没有 `note.md` 可依时（首次创建、外部删除后的重建、移走 invalid canonical 后的恢复）用默认权限。
- 不复制所有者与 BSD 文件标志（锁定、隐藏）。
- 其他整体写入的文件不照做：`config.toml` 是程序拥有的状态，不含正文；受管图片只以不覆盖方式新建，没有被替换的旧文件。导出覆盖已有文件时按 `08` #macos-export-metadata。

比 Windows 弱的保证，USER 已逐项接受：

1. **持有旧句柄的外部写者：** 发布后，其写入落在已解除名称关联的文件上，内容丢失且不报错。POSIX 没有共享模式，无法阻止。
2. **保留 invalid canonical（恢复第 5 条）：** 无法用同一句柄校验并改名。macOS adapter `O_NOFOLLOW` 打开并哈希，`RENAME_EXCL` 移到保留名，再比对 `(dev, ino)` 并重新哈希。不符时用 `RENAME_EXCL` 移回，成功报 `Changed`；移回失败报失败并指明文件所在，拒绝本次恢复。外部程序在哈希之后替换或原地改写该文件、或流程中途崩溃，文件可能留在保留名下，内容不丢。
3. **受管图片：** 见 `08` macOS 节。

**卷要求：** 可写检查增加一次真实的 `RENAME_EXCL`；不支持（exFAT、FAT32 上为 `ENOTSUP`）时显示“当前卷不支持安全保存，请将程序移到 APFS 卷”并退出，不回退到普通 `rename`。这一检查在已打开的 Note Root 上进行；安装版的提示改为指明实际的 Note Root（“便签目录所在的卷不支持安全保存：<Note Root>”）。验收目标只有 APFS。

失败分类沿用上表的语义：读取、元数据与观察竞争为 `Unavailable`，其余为 `Failed`。macOS 存储端口没有 `Unsupported` 路径。

## Owned Objects

`file::note_md`、`file::config_toml`、`doc::snapshot`（写入输入）。

---

## 运行时目录模型

```text
<note-root>/             便携版即程序目录；macOS 安装版见 #note-root
├─ StickyMD.exe          仅便携版（macOS 便携版为 StickyMD.app；安装版的 app 在“应用程序”里）
└─ note/
   ├─ note.md          唯一工作文档
   ├─ config.toml      唯一配置
   ├─ images/          managed + user 图片
   ├─ .trash/          逻辑删除的 managed 图片
   ├─ note.md.tmp      仅在写入事务/崩溃残留中存在
   ├─ note.md.tmp.new  仅在换掉残留的 note.md.tmp 时存在（#leftover-temporary）
   └─ crash.log        仅在 panic 时写入（#crash-record）
```

<a id="crash-record"></a>
### 崩溃记录（USER 批准 2026-12-26）

- 任何线程 panic 时，在进程结束之前把一条记录写到 `note/crash.log`：程序版本与平台、线程名、代码位置、panic 信息。
  启动时 `note/` 打开之后才有记录；更早的失败由启动错误对话框说明。
- 只留最近一次：经 `crash.log.tmp` 整体原子替换，不追加。写不成时没有别的去处，不再处理。
- panic 信息可能带有一小段便签文字，所以最多保留 1000 个字符；文件只在本机，程序不读取、不上传。macOS 上它只对所有者可读。
- 不是日志：正常运行、保存失败与其他有提示的故障都不写它。

<a id="startup-sequence"></a>
### 启动顺序与可写检查

创建 UI 前固定执行：

```text
解析并 canonicalize Program Directory
→ 判定 Note Root 并打开它（macOS，#note-root；Windows 与便携版即 Program Directory）
→ 在 Note Root 上建立单实例
→ 验证 Note Root 的 create/write/flush/delete 能力（macOS 另加一次不覆盖改名）
→ 创建 note/ 及冻结目录布局
→ 加载/验证 config
→ 检查 recovery
→ 加载或安全创建 note.md
→ 建立 Durable Fingerprint
→ 创建 Source Editor
→ 启动 watcher
→ 启用 autosave
```

第二实例必须在任何 durable 文件创建前退出。唯一的例外是 macOS 安装版（USER 批准 2026-11-19）：加锁前可按 #note-root
逐级核验后创建 `StickyMD/` 与 `<键>/` 两级空目录；在竞争中输掉锁的实例自己不写任何文件，它可能建出的这两个空目录由赢得锁的实例使用；
创建后中断最多留下空目录，下次启动照常接受。可写检查在 Note Root 内以唯一文件名执行
create-new、写 sentinel、flush、删除；删除失败也视为环境不可靠。失败时显示：

> 当前目录不可写，请将程序移动到有写权限的文件夹。

macOS 保留“当前目录不可写”这个前缀：`.app` 在 bundle 里的便携版后接“请先用访达把 StickyMD.app 本身拖进“应用程序”或别的文件夹。”
（下载后未移动、运行在随机化只读路径上的 app 走这一句）。
依据是 macOS 27.2 上的观察：用访达在同一卷内移动 `.app` 本身后不再随机化，只移动外层的 `StickyMD/` 文件夹仍随机化
（`RISK-macos-portable-folder-move`；USER 批准 2026-12-13）。
安装版后接实际的 Note Root；开发构建没有可拖动的 `.app`，沿用上面的通用提示。

禁止 fallback 到 `%APPDATA%`、`%LOCALAPPDATA%`、Documents、注册表或任何用户配置目录。

<a id="program-directory-identity"></a>
### 单实例目录身份

- Windows：实例身份 = canonical program directory：`current_exe()` → 父目录 → 解析 `.`/`..`
  → 解析 junction/symlink/reparse point → 统一 Windows 大小写语义 → SHA-256 → 本地命名对象。
- 同目录：第一个实例持有 named mutex；第二个实例通知第一个显示并激活，自己退出。
- 不同目录：哈希不同，可并行运行，互不干扰。
- 真实 canonical 路径继续用于 I/O；仅 identity key 归一化大小写，lower-case key 不得反向成为 I/O 路径。
- macOS：Program Directory 由 `current_exe` → `canonicalize` 得出，路径形如 `<X>/*.app/Contents/MacOS/<exe>` 时为 `<X>`，否则为可执行文件的
  父目录（开发构建）；Note Root 按 #note-root 判定。实例身份不用路径字符串，用 **Note Root** 的 `(st_dev, st_ino)`：对 #note-root 打开的 Note Root
  句柄取 `flock(LOCK_EX | LOCK_NB)`，不按路径重开；除安装版加锁前的两级空目录外不创建任何文件。只有锁已被占用（`EWOULDBLOCK`）才是第二实例；
  其他加锁错误不能证明已有实例，提示原因后退出，不走唤醒。唤醒走
  `<DARWIN_USER_TEMP_DIR>/stickymd-<16 位十六进制>.sock`（`confstr` 取目录，不用 `$TMPDIR`；十六进制取自 Note Root `(dev, ino)` 的 SHA-256 前
  64 位）：持锁者 `unlink` 残留 socket 后 `bind` + `listen`；第二实例 `connect` 失败按 50/150/300 ms 重试，最终失败仍退出。同一 bundle 再次打开由系统投递
  reopen Apple Event，宿主转成同一唤醒信号。

---

<a id="note-root"></a>
### Note Root 判定（macOS）

USER 批准（2026-11-19，[安装版报告](../report/2026-11-19-macos-installed-note-location-r2.md)）。位置决定便签放在哪里，名字决定是哪一张。
宿主把读取文件系统的部分与纯分类函数分开，纯函数单独测试。

1. **开发构建：** canonical 化后的可执行文件路径不是 `<X>/<名>.app/Contents/MacOS/<exe>` 的形状时为便携版，Note Root 是可执行文件的父目录，
   以 `O_DIRECTORY` 打开的句柄为准。
2. **bundle 的父目录：** 以 `O_DIRECTORY` 打开 `<X>`，取它的 `(dev, ino)`；之后的便携分支直接沿用这个句柄，不再按路径打开。
3. **比较身份：** 候选只有 `/Applications` 与 `<家目录>/Applications`。家目录取自用户数据库（`getpwuid_r` 查当前 uid），不读 `$HOME`，
   理由与不用 `$TMPDIR` 相同：环境变量可被修改。`/Applications` 按路径 `stat`；个人的候选从家目录的句柄出发，以 `fstatat(<家目录>, "Applications")`
   查询，家目录打不开视为家目录查不到。两者都跟随符号链接与 firmlink（`/Applications` 与 `/System/Volumes/Data/Applications`
   因此是同一个目录）。这里比较的是 bundle 父目录与候选的身份；安装版确定后，实例锁与唤醒用的是最终键目录的身份。
   - 任一候选与 `<X>` 身份相同即为安装版。命中优先：另一个候选报错也不影响。
   - 候选不存在、是悬空链接或不是目录（`ENOENT`、`ENOTDIR`）视为不命中：`<X>` 确实存在，不可能等于不存在的目标。
   - 都不命中、但有候选因其他原因（如 `EACCES`）查不到，或家目录本身查不到，视为无法判定：提示原因后退出。
   - 都不命中、也没有错误，就是便携版。
   - `/System/Applications` 与子文件夹（如 `/Applications/工具/StickyMD.app`）不是候选；`<家目录>/Applications` 是指向别处的有效链接时按链接目标判定；
     家目录在外置卷上时，那里的 `Applications` 同样是候选。
4. **键（只用于安装版）：** 判为安装版后，bundle 目录名去掉 `.app`，用实际的目录名，不读 Info.plist，做 Unicode NFC 规范化。键为空、为 `.` 或 `..`，
   或无法无损转成 UTF-8 时，视为无法判定，提示后退出；便携版不取键，名字不起作用。两个副本是否共用一张便签，由最终的键目录是否是同一个目录决定，因此服从 `Application Support` 所在卷的语义：
   NFC 之后相同的名字共用一张；默认的大小写不敏感卷上只差大小写的名字共用一张，大小写敏感卷上不共用。复制或改名后，只有最终的键目录尚不存在
   时才得到一张新便签；已存在就打开那一张；改名后原来那张留在原处，程序察觉不到改名。
5. **安装版打开 Note Root：**
   1. 按路径打开 `<家目录>/Library/Application Support`，它是信任起点；不存在或不是目录时提示后退出，不去创建。
   2. 依次处理 `StickyMD`、`<键>` 两级：相对上一级的句柄以 `O_NOFOLLOW | O_DIRECTORY` 打开；不存在就以 `mkdirat` 请求 `0700` 创建（实际权限还受
      `umask` 限制）再打开，创建时遇到 `EEXIST` 也重新打开；对打开的句柄 `fstat`，核验它是目录且属于当前 uid；核验通过才进入下一级。
      不通过就提示后退出，不在其中创建任何东西，也不删除或改动它。
   3. 不评估 ACL，不要求已存在的目录是 `0700`，与便携版不检查目录权限一致。
   4. 在 `<键>` 的句柄上取实例锁（#program-directory-identity）。
6. **共同的后续步骤：** 可写检查、卷检查、`note/` 的创建与打开，都相对已加锁的 Note Root 句柄进行；启动阶段的配置、正文与资产读取与运行期端口
   从同一个 `note/` 句柄派生（#macos-storage）。监视器仍按路径注册，只作提示（P16-S11）；相对链接仍由宿主按 Note Directory 定位；导出仍比较 fd 的身份。
7. **运行中目录被移动、替换或删除：** 不增加新的保证，沿用 #macos-storage 与 P16-S14。
8. **随机化：** app 实际运行在随机化的只读路径上时，按上述规则是便携版，可写检查失败，提示后退出。没有触发随机化时，仍按第 1–3 步判定位置：
   在解压原地打开的 app 是普通便携版，便签写在解压出的文件夹里；拖进“应用程序”后打开的仍是安装版。
9. **唤醒：** 同键互斥由 Note Root 句柄上的 `flock` 保证，是发布门。唤醒是尽力而为：连接失败时第二实例仍然退出；两个不同键的安装副本同时运行时，
   系统可能把 reopen Apple Event 投递给另一个进程（`09` macOS 映射），只记录观察，不作发布门。
10. **迁移：** 便携版与安装版之间，程序不自动导入，也不删除任何东西；手工步骤写在 README，目标已有 `note/` 时就停下。

Debian 宿主同样使用 Note Root 的概念，具体规则按 `02` Debian 节另行批准。

<a id="text-encoding-newlines"></a>
## 文本编码与换行

| 项 | 规则 |
| --- | --- |
| 磁盘编码 | UTF-8 without BOM |
| 读取 | 兼容 UTF-8 BOM（剥除）；不得使用 lossy decode |
| 非 UTF-8 文件 | 不允许静默覆盖 |
| 首次创建换行 | CRLF（Windows）；LF（macOS） |
| 已存在文件 | 保留原有主要换行风格 |
| 混合换行 | 按多数风格统一；数量相等（含没有换行）时用该平台的首次创建换行 |
| 恢复时 note 缺失 | 放弃临时内容后重建的空 note 用该平台的首次创建换行 |
| 文件中的孤立 `\r` | 保留为普通字符：载入、保存、编辑别处、缩进它所在的行都不改它；删掉后撤销，恢复的仍是 `\r` |
| 写入正文的文字中的 `\r` | 键入、粘贴、组字提交与查找替换的替换文字，写入前把 `\r\n` 与孤立 `\r` 都转成 `\n`（USER 批准 2026-12-29）。所以从便签里复制含孤立 `\r` 的文字再粘贴，得到的是换行 |
| 紧邻换行的正文 `\r` | 实现规则（随 USER 2026-12-25 批准“文件保留这类字符”）：它后面的换行在两种风格下都写成 CRLF，LF 风格的文件也是如此，使下次读取仍保留这个 `\r`。这样写出的 CRLF 也计入上面“混合换行”一行的多数判断，因此重新载入检测到的主要换行风格可能从 LF 变为 CRLF（占多数时，或在首次创建换行为 CRLF 的平台上两种数量相等时） |
| 内部表示 | UTF-8 + `\n`，仅在 load/save 边界转换 |

Durable Fingerprint 是实际磁盘 bytes 的 SHA-256，因此 BOM 与 CRLF/LF 的变化都属于 durable
事实变化，即使规范化后的文本相同也不做语义合并。

---

<a id="atomic-save"></a>
## Atomic Save

<a id="autosave-and-save-queue"></a>
### 调度与有界队列

```text
文本修改 → dirty = true → save_deadline = now + 650 ms
连续输入 → 只后移 deadline，不 snapshot
立即保存点 → Ctrl+S、窗口失焦、Hide to tray、正常退出、session shutdown、冲突“保留本地”
```

deadline 到达时才创建最新 Document Snapshot。单一 I/O worker 的 note 保存队列上界为：

```text
1 in-flight + 1 latest pending
```

pending 被更新 generation 覆盖；中间 generation 无需落盘。成功回执只确认实际落盘 generation，
若当前文档已有更新则仍 dirty，并直接调度最新状态。

### 目标文件已存在

1. 同目录新建 `note.md.tmp`；已有残留时按 #leftover-temporary。canonical `note.md` 从不原地 truncate。
2. 写入完整 UTF-8 without BOM bytes。
3. flush Rust 用户态 buffer。
4. 在 temp 文件句柄上调用 `FlushFileBuffers`，然后关闭句柄。
5. 在 publish 前紧邻执行 guarded fingerprint 检查。
6. 调用 `ReplaceFileW(replaced=note.md, replacement=note.md.tmp, flags=0)`。
7. 成功后以写入的 durable bytes 更新 Durable Fingerprint，并确认对应 generation。

`REPLACEFILE_WRITE_THROUGH` 在 Windows API 中明确不受支持，禁止使用。`ReplaceFileW` 失败
必须分类并保留证据，不做 blanket `MoveFileExW` fallback：

| 错误 | 合同 |
| --- | --- |
| 1175 `ERROR_UNABLE_TO_REMOVE_REPLACED` | 检查 target/temp 状态并 fail closed |
| 1176 `ERROR_UNABLE_TO_MOVE_REPLACEMENT` | target 可能已不存在、temp 可能仍在；保留恢复证据 |
| 1177 `ERROR_UNABLE_TO_MOVE_REPLACEMENT_2` | partial/ambiguous mutation；同一次保存内禁止二次写入 |
| 其他错误 | 记录 target/temp 是否存在并返回 typed failure |

### 首次创建（目标不存在）

写入并完整 flush 同目录 temp 后，使用 `MoveFileExW(MOVEFILE_WRITE_THROUGH)` publish，
不带 `MOVEFILE_REPLACE_EXISTING`。不得先创建空 target。竞争中若 target 突然出现，必须
返回 conflict，不能覆盖未知外部内容。

<a id="leftover-temporary"></a>
### 残留的 `note.md.tmp`（USER 批准 2026-12-28）

保存失败、转为冲突或崩溃之后，`note.md.tmp` 可能留在原处，也可能是磁盘上唯一完整的便签：替换失败而旧文件已不在（1176）、
`note.md` 被外部删除，或启动时选择了“恢复临时内容”。因此后来的保存既不清空也不删除它：

1. 新内容写入同目录的 `note.md.tmp.new`，并按平台的要求完整落盘（`FlushFileBuffers`；`F_FULLFSYNC`）。
2. 以一次改名原子替换 `note.md.tmp`，然后照常检查并发布。

- 改名之前失败，原来的 `note.md.tmp` 不变，保存失败；程序删除自己写的 `note.md.tmp.new`。改名之后它就是完整的新内容，
  后面的步骤再失败也不变。
- 写到一半崩溃会留下 `note.md.tmp.new`。它不参与启动恢复，下次用到时覆盖。
- 两个名字都只接受没有别的名称（硬链接）的普通文件，否则保存失败且不改动它们。
- 没有残留时不使用第二个名字，仍只有一次写入与落盘。
- 启动时 `note.md` 不存在而用户选择不恢复临时内容时，新内容是空正文：它同样先换掉 `note.md.tmp`，所以被放弃的内容在空的
  `note.md` 发布之前就已不在磁盘上。
- 两步之间其他程序恰好替换了这两个名字下的文件，不在保证之内，与发布前检查的窗口相同（OCC）。
- 只适用于正文：`config.toml.tmp` 与 `crash.log.tmp` 不含唯一的内容，仍在原名上重写。

<a id="note-size-limit"></a>
### 便签大小上限（USER 批准 2026-12-26）

程序不载入超过 16 MiB 的 `note.md`，所以也不让编辑产生这样的文件：一次编辑若使保存后的文件（换行按记录的样式计算）
既超过 16 MiB 又比编辑前更大，就整个不执行，正文、选区与撤销历史不变，并提示原因。撤销按同一条规则；重做只回到编辑时已经检查过的正文。使文件变小的编辑总是允许。

### 乐观并发控制（OCC）

普通保存携带 expected Durable Fingerprint。I/O worker 在 temp 已写完并 flush 后、publish 前
重新读取 target：只有当前 fingerprint 等于 expected（或首次创建时仍不存在）才能写盘。
不匹配时返回 conflict，canonical target 不变。没有无条件覆盖的保存：用户在冲突 UI 选择“保留本地”时，
expected 是选择时所见的那个外部版本（`external-change-conflict`）。检查与 replace 间仍有无法完全消除的极小
TOCTOU 窗口；v1 不通过长期独占文件锁破坏外部编辑能力。

### 禁止

- 原地 truncate canonical 文件后写入。
- 在 UI 线程保存或从 cosmic-text projection 取保存文本。
- 所有 `ReplaceFileW` 错误都 fallback 到 `MoveFileExW`。
- 无界保存队列或每按键一次全文 snapshot。
- 因 config 保存失败而损坏/停止 note.md 保存（两者是独立事务）。

### 崩溃与掉电边界

普通失败不会通过 truncate 产生半个 canonical 文件；publish 前的完整 temp 可被启动流程发现。
对于 Windows 报告为 partial/ambiguous 的替换失败，程序保留现场并 fail closed，不宣称 target
一定仍在原名。配置损坏不影响笔记。

本合同不保证突然终止时最后约 650 ms 的字符已经落盘，也不承诺所有硬件、驱动、文件系统
组合下的绝对掉电事务语义；Windows 没有在此被虚构成具备 Unix directory fsync 的等价保证。

---

<a id="recovery"></a>
## 启动恢复（note.md.tmp）

1. 在启动 watcher/autosave 前读取 `note.md` 与 `note.md.tmp` 的 existence、bytes、mtime、hash、UTF-8 状态。
2. temp 与 canonical hash 相同：canonical 成功加载后才删除冗余 temp。0 字节的 temp 不携带任何内容（保存在写入前被打断），canonical 可用时同样按冗余处理；canonical 不存在或不可用时仍按第 4、5 条（USER 决定 2026-11-09）。
3. valid temp 内容不同且不属于第 2 条：产生 `RecoveryCandidate`，显示“恢复临时内容 / 使用当前文件”。修改时间只用于提示哪份较新，
   不授权删除 temp（USER 决定 2026-10-31）。
4. canonical 不存在但 temp valid：仍由用户决定，不自动恢复。
5. canonical invalid 且 temp valid：不得静默覆盖；恢复前先保留 canonical 证据。保留时用同一个只共享读取的句柄校验完整内容
   仍是候选检测时的内容并改名，不跟随链接；内容已变时转为 conflict，链接或非普通文件不移动。canonical 过大且 temp valid：
   不读取也不自动移动它，恢复被拒绝并提示用户手动移走后重启（USER 决定 2026-10-31）。
   被保留的 invalid canonical 是 Note Directory 内可观察的恢复证据。Windows adapter 使用 `note.invalid-<unix-seconds>.md`；名称已占用时，
   在扩展名前依次追加 `-1` 至 `-999`。`unix-seconds` 为操作开始时距 Unix epoch 的完整秒数，系统时间早于 epoch 时取 `0`。所有候选均以
   不覆盖既有目标的方式尝试；名称耗尽或保留失败时拒绝本次恢复覆盖。Shared Application 只提交保留请求及预期内容身份，名称生成、冲突
   处理与文件操作由宿主 adapter 完成；其他宿主的命名映射在建立该宿主时另行规定。
6. temp invalid/过大：不得解码成空内容；在创建或复用固定事务 temp 前，先将证据隔离为
   `note.invalid-tmp-<unix-seconds>[-<suffix>].md`（后缀省略或为 `1` 至 `999`），再明确警告。隔离失败则阻止启动，不能让后续 autosave
   truncate 该证据。
7. 用户选择前禁用 autosave/watcher effects并阻止普通编辑。
8. 选择恢复后，恢复文本在内存中保持 dirty，使用候选检测时的 canonical fingerprint 做
   guarded publish；只有真实成功回执才能 mark clean 并删除 temp。等待用户选择期间出现的
   外部修改必须转为 conflict，不能以恢复为名覆盖。
9. 选择当前文件时，只有 canonical 成功加载后才删除 temp。

---

<a id="external-file-watch"></a>
## 外部文件监听

`notify` 的平台 backend（Windows 默认后端、macOS FSEvents）只非递归监听 `note/`；callback 只上报 `NoteFsHint` 或 watcher failure。macOS 上 `note/` 自身被移走时转成 watcher failure（degraded）。
相关 raw events 以约 150 ms 合并，再重新读取 bytes 与 hash。event 与 mtime 都不是内容事实。

watcher 初始化/运行时失败可进入明确 degraded mode，但保存仍可用；publish 前 OCC guard 仍会
阻止静默覆盖外部修改。因此 watcher 是低延迟 UX 能力，不是唯一 correctness gate。

<a id="external-change-conflict"></a>
## 外部文件修改与冲突

### 自身写入

自己的原子替换也会产生 watcher events。重新读取 durable bytes；hash 与已知 Durable
Fingerprint 相同则忽略。禁止以固定时间窗口无条件吞掉文件事件。

### Buffer 干净

读取 → 校验 UTF-8/大小 → 与 known fingerprint 比较 → `DocumentState::load_external`
→ 清空 undo/redo → projection 全量 resync → 更新 Durable Fingerprint。外部 reload 是
reconciliation，不进入用户 Undo。

### Buffer 脏（Conflict）

进入一级 `FileConflict` 状态并暂停 autosave；冲突期间允许继续输入。后续外部变化更新
conflict 中的最新 external fact，但不改变 DocumentState。

- 载入外部：载入当前最新 external fact、清空 undo、更新 fingerprint、全量 resync、解除冲突。
- 保留本地（USER 批准 2026-12-25）：只覆盖用户选择时所见的那个外部版本。在用户明确选择时 snapshot 当前最新
  generation，以该版本的内容指纹（缺失则“仍缺失”）做 guarded atomic publish；只有成功回执后才解除冲突。
  发布前文件已不是那个版本时返回 conflict：选择结束，显示新的冲突与可用选项。更早保存的回执或 watcher 观察在选择
  尚未回执时把冲突换成另一版本，同样结束选择，不向新版本重新提交。同一版本再次被报告不结束选择；保存失败的处理不变。
  正文没有未保存修改时也一样：用户已要求保留它，不因新版本可读就自动重新载入。
- 无效 UTF-8/过大 external 不提供载入；只允许用户明确“保留本地”后覆盖。
  过大的文件从不读取，只能比较长度（较弱的保证，USER 2026-12-25 知悉）：发布前仍超过上限且长度相同即覆盖，
  同样长度的另一个过大文件无法区分。

### 外部删除

不清空内存。以 `expected=None` 的 guarded atomic publish 恢复 canonical note；若 target 在 publish
前重新出现则转为 conflict，不覆盖它。

### 短暂读取失败

sharing violation 等错误可有限重试 50/150/300 ms；之后进入明确读取失败状态，不无限重试。

---

<a id="config-persistence"></a>
## Config 持久化

```text
config.toml.tmp → write/flush/FlushFileBuffers → atomic publish
```

- schema `version = 1`；未知字段忽略，缺字段使用 default，非法枚举/值视为损坏。
- 解析失败：改名为 `config.invalid-<timestamp>.toml` 后使用 defaults；改名失败时保留原文件且不覆盖。
- version 高于当前理解范围时保留原文件、使用 defaults 并警告。
- 不提前建立 migration framework；对 version 做显式 match 即可。
- note 与 config 是独立事务；config 失败不得影响 note。
- config 外部变化 v1 不热重载。

---

## Failure Paths

| 场景 | 行为 |
| --- | --- |
| 目录不可写 | 启动提示并退出，不 fallback |
| 磁盘写/flush 失败 | 明确 SaveFailed，保持运行和内存文本；temp 可保留；之前残留的 temp 按 #leftover-temporary |
| `ReplaceFileW` 失败 | 分类 1175/1176/1177 与现场；保留证据，禁止 blanket fallback |
| guarded fingerprint mismatch | 不写 target，进入 conflict |
| 崩溃残留 temp | 启动恢复提示，用户决定 |
| 外部修改 + dirty | Conflict，autosave 暂停 |
| 外部删除 | 内存内容 guarded atomic 恢复 |
| 外部无效 UTF-8/过大 | 冲突态，不载入不自动覆盖 |
| config 损坏 | 尽力改名保留，defaults 启动，note 不受影响 |
| watcher 失败 | 明确 degraded；OCC guard 仍保护保存 |
| 第二实例唤醒失败 | 第二实例仍退出，不启动重复编辑会话 |

---

## Inputs

Document Snapshot（带 generation）、startup observations、watcher hint、I/O completion 与用户的
冲突/恢复决策。

## Outputs

durable note/config 更新、带实际 generation/fingerprint 的保存回执、external fact、冲突/恢复
状态或 typed failure。

## State Changes

所有重要状态只在主 coordination thread 串行提交。I/O worker 不持有 `&mut DocumentState`；
watcher/adapter 不修改 editor。保存回执只推进实际落盘 generation。

## Configuration

autosave 650 ms、external check 150 ms、换行检测与 16 MiB 自动载入安全上限是内部工程规则；
后者不是面向未来版本的不可变产品承诺。

## Lifecycle

正常退出若 dirty：请求立即保存并等待 worker；失败时取消退出并保留内存文本。worker 正常关闭
前排空已接受的 note/config 请求。最终 Close-to-tray 生命周期留给后续 Window/Tray phase。

## Extension / Replacement Points

原子替换、single-instance、watcher 是 Platform Host 的 adapter（当前为 Windows）；core 只理解 fingerprint、
loaded document、recovery candidate、external fact 与 conflict 等纯值模型；协调与结果协议属于 Shared Application。

## Performance Critical Paths

save encode/hash/write 在 I/O worker；UI 只做 deadline、snapshot handoff 与 typed result commit。
worker 栈与 snapshot 生命周期有界；成功/失败后释放旧 snapshot，不缓存历史保存文本。

## Verification

- 单元：encoding/newline、recovery、autosave virtual time、queue coalescing、OCC、conflict reducer、config。
- Windows integration：atomic replace、named mutex/event、notify hint、read-only/failure injection。
- portable/manual：AC-001/005/006/007/008/026/027/030、kill/recovery、Notepad external edit。

## Non-Goals

- 版本历史、WAL、数据库、持久化 undo。
- 跨目录同步或备份策略。
- note.md 之外的工作文档。
- 文件长期独占锁与自动语义 merge。
