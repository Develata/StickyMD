# Phase 14 Acceptance Matrix

本矩阵验证 release policy / qualification tooling，以及 USER 在 candidate freeze 前明确批准的
Split 同步、Source 查找替换和转换控件标识。Promoted Candidate 继续绑定 exact artifact bytes；功能资格化由
module input fingerprint 决定复用或重跑，不按整个 commit/candidate 机械失效。自动项由 std-only Rust CLI
持有并由 CI 调用。人工项和 exact-desktop 动态项在 source matrix 中保持 `NOT TESTED`，只有对应的
ignored exact-candidate receipt 可改变 readiness，不能改写此 Markdown 状态。

因此下表 `Status` 是 tracked source baseline，不是当前发布 verdict。历史版本 `v0.1.0` 已从
exact source `64690ab8f86f63f3cbfeabbb0961276978c8f26d` 取得 `READY` 并正式发布；最终身份、
USER waiver 与仍未执行的极端环境项见
[`../release-notes/0.1.0.md`](../release-notes/0.1.0.md) 和
[`../release-checklist.md`](../release-checklist.md)。历史行继续保持原 baseline，避免用发布后的
动态收据重写 source-controlled 证据。
`v0.1.1` 采用自己的 exact source 与 USER 发布特例，技术 readiness 仍为 `NOT_READY`；
详见 [0.1.1 release notes](../release-notes/0.1.1.md)。后续维护不继承任一版本的验收或特例。

## Automated qualification

| ID | Requirement | Mode | Evidence | Status |
| --- | --- | --- | --- | --- |
| P14-A01 | Phase 14 stable PowerShell entry、task、report、matrix、guided manual guide 存在 | Automated | `stickymd-smoke phase 14 --ci` | AUTOMATED PASS |
| P14-A02 | Phase 14 加入 deduplicated headless CI graph | Automated | `stickymd-smoke all --ci --json` | AUTOMATED PASS |
| P14-A03 | cold/warm startup 同时报告 180/400/550 ms；正式 warm-cache 固定等待 1000 ms，250 ms rapid-restart 仅作独立诊断；仅 >550 ms hard fail | Automated | qualification/runtime interval + threshold unit tests | AUTOMATED PASS |
| P14-A04 | Performance ordinary failure 不跳过 Resources | Automated | campaign policy unit tests | AUTOMATED PASS |
| P14-A05 | Resources failure 不抹除 Performance receipt | Automated | campaign policy unit tests | AUTOMATED PASS |
| P14-A06 | Runtime ordinary failure 仍保留后续独立、安全 receipt | Automated | campaign policy unit tests | AUTOMATED PASS |
| P14-A07 | invalid environment（含无法写入物理 cursor position）、identity mismatch、P0/data-safety failure 全局停止 | Automated | qualification environment capability probe + campaign policy unit tests | AUTOMATED PASS |
| P14-A08 | startup attribution 使用 per-sample milestone intervals；归因记录不自动断言无需产品优化，门槛结果由 Performance receipt 持有 | Automated | attribution parser/classifier tests | AUTOMATED PASS |
| P14-A09 | Tier A `NOT TESTED` 阻断；PASS 或 explicit waiver 才 eligible | Automated | readiness tests | AUTOMATED PASS |
| P14-A10 | Tier B group waiver 必须绑定 version/source；Tier C NT 仅在 automation PASS 时 nonblocking；Tier O 与 `previous` 角色的 NT 不阻断、不需要 waiver，已观察到的 FAIL 阻断 | Automated | readiness tests | AUTOMATED PASS |
| P14-A11 | v0.1.0 waiver 不适用于 v0.1.1 | Automated | readiness version-binding test | AUTOMATED PASS |
| P14-A12 | 人工观察绑定 exact candidate：日志头绑定 candidate receipt 摘要（其中含 source/EXE/ZIP/version），readiness 与人工命令从同一次读取取得 candidate 与摘要；每条观察记录项、场景、角色与被测环境事实 | Automated | `manual_observation`、`manual_readiness` 测试 | AUTOMATED PASS |
| P14-A13 | unsigned package 明确记录且不伪造 Authenticode signed fields | Automated | release/package contract tests | AUTOMATED PASS |
| P14-A14 | GitHub-hosted CI 不执行 absolute 550 ms/resource qualification | Automated | workflow governance trace | AUTOMATED PASS |
| P14-A15 | USER 授权的 candidate defect correction 与资格化加固保持边界内、无新 runtime dependency 且有命名回归 | Automated | git path/dependency audit + source/preview multiline and grapheme selection isolation、source projection/stale-preview/hard-break/theme-math-cache、missing-canonical recovery/note-ack/Keep-Local force-receipt barrier、fixed-temp/recovery/export evidence ownership、native-drag/direct-redock、zoomed toolbar paint/hit alignment、线性 semantic conversion/search、USER rendering-stress Markdown/RaTeX/layout/lazy-image/source-safety regressions | AUTOMATED PASS |
| P14-A16 | exact candidate Release、headless、Runtime、Performance、Resources receipt 独立绑定；runtime smoke 使用有界 reducer、真实 shell/source projection ready gate，并以 fail-closed physical input 驱动快捷键、toolbar view controls、拖动、失焦、Left -> Top -> Left -> Right dock/auto-hide、Right Pin-ON 正交路径、顶角优先级与真实 compact resize；sensor reveal 显式建立 tracked leave，view-mode/image 压力通道分别证明画面投影与 durable config | Automated | Phase 10 targeted Runtime、Phase 14 qualification campaign、`window-stress` collapse/view-mode parser 与 copied-Release runtime contract tests；动态 receipt 不回写本表 | AUTOMATED PASS |
| P14-A17 | CI tests/performance 分片并发时，任务并集严格等于完整 `all --ci` 且失败日志同时保留 test stdout 与 Cargo stderr | Automated | smoke CLI shard-union/output-capture tests + `.github/workflows/ci.yml` | AUTOMATED PASS |
| P14-A18 | 日常 Resources 可按 source-preview/math/images/window/zoom 定向运行；完整候选仍要求全矩阵 | Automated | `phase-14.ps1 -Resources -ResourceModule <module>` + smoke task-plan tests | AUTOMATED PASS |
| P14-A19 | Portable Release 静态链接 MSVC CRT，Rust CLI 同时检查普通与 delay-load PE imports，CI 在打包前拒绝外置 developer runtime | Automated | `.cargo/config.toml` + `qualification native-runtime` + CI/release workflow trace | AUTOMATED PASS |
| P14-A20 | Split 语义同步默认开启、可持久关闭；双向手势单向映射、stale generation guard、无反馈环且保留独立位置 | Automated | render anchor-index + app reducer/config + Rust CLI regression | AUTOMATED PASS |
| P14-A21 | Source 纯文本查找/替换支持大小写开关、wrap、单次/全部替换、generation invalidation、Unicode boundary 与单事务 Undo；关闭后释放匹配投影且不再扫描，外部重载刷新打开会话，搜索焦点不吞掉全局保存/导出；不含正则 | Automated | interaction/flow/core tests + Rust CLI workspace-test shard regression | AUTOMATED PASS |
| P14-A22 | 数学分隔符转换控件以清晰的 `$` 标识，paint/hit geometry 在 50/100/300% 一致 | Automated | toolbar paint/hit contract + headless CI | AUTOMATED PASS |
| P14-A23 | Release 内存按 Source/Preview/Split/cache 分模块归因；优化决策有实测依据且不放宽既有 hard gate | Automated | targeted resource modules + `docs/report/phase-14-memory-attribution.md` | AUTOMATED PASS |
| P14-A24 | 至少 100 个独立 copied-Release 桌面运行且全部失败仅为已分类输入/调度抖动时，成功率 `≥98%` PASS、`<98%` FAIL；内容/数据安全/崩溃/resource hard gate 永不容错 | Automated | repetition boundary tests + window-stress jitter/blocking classifier tests + `docs/plan/11_testing_and_release.md#desktop-repetition-jitter-policy` | AUTOMATED PASS |
| P14-A25 | G3 exact automation 串行使用隔离候选目录；Rust 持有 clipboard/export/kill/recovery/asset 断言，UIA 只适配原生对话框/tray；receipt 对 source/harness/clean tree/EXE/ZIP/五项结果 fail closed | Automated | `qualification g3` parser/receipt tests + `tools/stickymd-smoke/helpers/windows-uia.ps1` boundary audit；GitHub-hosted CI 只运行无界面子集 | AUTOMATED PASS |
| P14-A26 | G4 exact automation 串行使用隔离候选目录；Rust 持有 tray lifecycle、三边 dock/时序、legacy shortcuts、真实数学转换与 junction 单实例断言；Dock 拖动区分 requested-position 与 application-resolved 终态，DIP 阈值不与固定 physical-pixel 容差混用；tray UIA 对物理右键执行 menu-open acknowledgement、一次有界重试与几何/菜单诊断；receipt 对 source/harness/clean tree/EXE/ZIP/六组结果 fail closed | Automated | `qualification g4` parser/receipt/unit contract tests + 150% DPI snap-normalization regression + UIA adapter governance；UIA 只适配 tray；GitHub-hosted CI 只运行无界面子集 | AUTOMATED PASS |
| P14-A27 | G5 exact automation 串行验证 ToolWindow shell identity、220×120 Source/Preview/Split mechanics、50/100/300% zoom、40 opacity、主题循环以及 Markdown/math/image stress，并把逐候选截图 path/SHA-256 绑定到 receipt；真实 IME、mixed-DPI 与首次视觉判断仍由人工持有 | Automated | `qualification g5` parser/receipt/unit contract tests；UIA 只负责窗口截图，不持有判定；GitHub-hosted CI 只运行无界面子集 | AUTOMATED PASS |
| P14-A28 | Preview 选择保留 Cosmic Text shaping cluster 几何；Times/CJK/Emoji/组合字符/换行/BiDi 的 hit-test、蓝框与 copy range 同源，几何仅缓存当前 viewport，禁止整段比例估算 | Automated | render viewport-cluster geometry unit/integration tests + Phase 14 headless tests shard + Release baseline（5,000 rows；viewport projection p95 19.1 µs；10,000 hits 340.8 µs） | AUTOMATED PASS |
| P14-A29 | 查找/替换使用单一 session；Ctrl+F toggle、Ctrl+H expand、Find-only replacement guard、方向键导航、字段 caret/mouse/IME geometry 与源码 caret 隔离均有回归 | Automated | interaction/render/app unit tests + Phase 14 headless shard | AUTOMATED PASS |
| P14-A30 | exact candidate 使用真实 Microsoft Pinyin 与 WeType profile，以物理键盘验证 Source/Search composition、commit/cancel、selection replace 与一次 Undo；首次 ordinary ASCII 的唯一物理 Shift 纠正后重新确认 profile/route/open/native，再做唯一一次复探针；测试结束恢复原 profile/mode | Automated exact candidate | recovery-plan unit regression + `phase-14.ps1 -G4 -G4Case G4-06`；完整 G4 receipt 必须包含 G4-06 | NOT TESTED |
| P14-A31 | smoke 启动的每个 StickyMD GUI child 都由 RAII owner 持有，普通错误返回或 unwind 会执行 kill + wait；Performance/Resources 在启动前对已遗留的 smoke-owned 测试进程 fail closed，且绝不自动终止用户自己的便签实例 | Automated | `managed_process::tests` + runtime isolation-scenario tests；正式测量前置检查 | AUTOMATED PASS |
| P14-A32 | Local Preflight Build 与 Release Exact Artifact 分离；qualification CLI 按 recorded run/name 自行下载并与用户副本逐字节比对，只有 successful remote artifact 通过 checksum/SBOM/package/runtime 后可 Promote 到 canonical ignored staging；candidate receipt 绑定 run/attempt/artifact id 与实际 ZIP/EXE/SBOM hash | Automated | qualification source-freeze/remote/downloaded/candidate resolver tests | AUTOMATED PASS |
| P14-A33 | Promote 或 candidate identity 改变后 exact-byte evidence fail closed；功能资格化只在相关产品/共享/harness/contract 输入指纹改变时 stale，无法分类的 tracked path 保守失效 | Automated | module registry/fingerprint/readiness evidence-class tests + central candidate resolver regression | AUTOMATED PASS |
| P14-A34 | Candidate workflow 与 publish promotion workflow 分离；tag/draft/publish 只接受显式 source/run/hash/tag 输入并复用同一 artifact，禁止 tag 触发重建或自动选择另一 build | Automated | release workflow governance + operation separation audit | AUTOMATED PASS |
| P14-A35 | 每个 qualification module 按输入指纹在克隆级共享存储中保存完整成功记录（不同指纹互不覆盖，保留最近 8 份；归档/发布/清理在 OS 文件锁下串行，读取方持共享锁，清理遇不可读记录即停止删除；共享存储为保留路径）；相同指纹显示来源 candidate/version 的 `REUSED PASS`，记录原子发布，FAIL/ABORTED/环境中止不创建或替换记录 | Automated | `module_ledger` 原子性、失败不覆盖、指纹并存、impacted planner 与 origin identity 回归 | AUTOMATED PASS |
| P14-A36 | 已开始执行的 smoke task 失败或环境中止时仍原子写入本轮 JSON、已收集的 measurements/gates/samples；保持非零退出码、不执行后续任务、不更新成功账本；证据写入失败时同时保留原始错误 | Automated | runner failure-evidence regression + evidence failure/NOT_TESTED ledger-isolation tests | AUTOMATED PASS |
| P14-A37 | Resources 在开始及每个主要场景完成后持久化显式 `INCOMPLETE` 收据，保留已完成测量；最终完整成功才清除该标识；checkpoint 写入失败不得把部分结果登记为成功 | Automated | `runner/resource_progress` 的旧收据替换、测量保留、写入失败和成功账本隔离回归 | AUTOMATED PASS |
| P14-A38 | 资源矩阵的无公式及 1/20 公式样本仅包含指定数量的公式与图片；修复资源 padding 不改变既有 startup fixture bytes；fixture 变化使对应模块指纹失效 | Automated | runtime fixture 数量/UTF-8/尺寸和 startup SHA-256 回归；module fingerprint 实际文件变更回归 | AUTOMATED PASS |
| P14-A39 | G3/G4/G5 的普通 case 失败仍原子写出本轮完整结果，保留已通过项目和原始错误；失败不得覆盖 last-success，证据写入失败同时报告两项错误 | Automated | `exact_desktop/evidence` 失败收据替换与账本隔离回归 | AUTOMATED PASS |
| P14-A40 | 窗口资源压力循环结束后原子恢复原始 20 KiB 文档，等待真实 Source 投影与 clean 状态后才开始隐藏预热；每轮采样后逐字节校验基线并记录文档长度，不一致不得形成完整成功收据 | Automated exact candidate | `phase-14.ps1 -Resources -ResourceModule window` 定向回归；正式证据属于完整 Resources receipt，每次运行各有一条 `hidden-to-tray.run_N.fixture_bytes` 与真实 Source projection acknowledgement | NOT TESTED |
| P14-A41 | G5 与 headless 回归共享同一份 PNG/JPEG/WebP/GIF bytes；验证实际产品解码、格式、尺寸、不透明彩色区域与 bytes 保留；图片变化必须使 G5 成功指纹失效 | Automated | render `qualification_images` 集成测试 + module fingerprint 实际文件变更回归 | AUTOMATED PASS |
| P14-A42 | 同一资源命令的 19 个基础/数学/图片场景名称对应 15 份独立采样（各两次或五次，`11` #resource-early-stop）；四个等价别名记录来源，Preview→Source 历史不误合并，失败 cohort 不复用；固定等待差最多 1410 秒、最少 600 秒 | Automated | resource plan、实际 fixture bytes/config 等价性与失败缓存回归；预算不是实测加速 | AUTOMATED PASS |
| P14-A43 | 局部/筛选请求不能写正式 Runtime/Performance/Resources 路径；资源子收据只能由完整入口持有；缺项、重复项、错误次数或单个 sentinel 不能代表完整覆盖 | Automated | smoke scope、resource coverage 与 formal task-plan 回归 | AUTOMATED PASS |
| P14-A44 | 每个完整资源组独立原子保存 last-success，后续失败保留兄弟成功；指纹或 candidate 在测量期间变化拒绝登记；readiness 缺任一组均阻塞，旧 aggregate 不自动导入 | Automated | module ledger、input/candidate drift 与逐组移除 readiness 回归 | AUTOMATED PASS |
| P14-A45 | 共享窗口/进程适配器使所有消费者失效；独立 window/zoom 资源 harness 变化只使对应资源组失效；样本结构在启动等待前预检 | Automated | 实际文件变更 fingerprint 回归 + fixture preflight 回归 | AUTOMATED PASS |
| P14-A46 | 新资源执行器在独占 Windows 桌面完成五组完整资格化，验证真实 CPU/内存、共享 cohort 来源、中断重跑与实际耗时 | Automated exact candidate | 完整 `phase 14 --resources` canonical 入口；必须使用新 Source Freeze / Promoted Candidate | NOT TESTED |
| P14-A47 | Promoted Candidate 测量计划执行独立候选校验并省略未使用的本地 Release build；候选缺失/损坏阻断后续任务，正式覆盖不能用本地 build 冒充候选校验；preflight/package/release/CI 保留原构建 | Automated | candidate input planning、失败中止与 formal task coverage 回归 | AUTOMATED PASS |
| P14-A48 | Resources 的 any/max 硬门在完整样本已超限时立即失败；原始样本、实际次数及门槛进入失败 JSON，不覆盖五类成功账本；阈值相等允许通过，成功仍须所定次数（`11` #resource-early-stop），startup p95 与 60 秒 CPU 窗口不变 | Automated | resource cohort 边界/首轮与后续轮失败、失败 JSON/账本隔离及指纹传播回归；原生实测仍由 P14-A46 持有 | AUTOMATED PASS |
| P14-A49 | 正式 Runtime/Performance 仅共享同机同输入的完整 workspace tests；绑定 clean Source Freeze、全部仓库 bytes、实际 harness、工具链和执行设置，前后身份变化或失败不登记，未知配置绕过缓存；partial/CI/损坏收据不能冒充完整成功 | Automated | `qualification/workspace_tests` 可控执行器与真实 Git/freeze 身份回归；不替代原生桌面验收 | AUTOMATED PASS |
| P14-A50 | 资源规划只枚举一次文件清单，每组只计算一次指纹供兼容性检查；摘要协议、证据完整性校验不变，复用/登记仍重新读取当前输入 | Automated | planned/fresh digest 一致性、新增文件失效与归档损坏拒绝回归 | AUTOMATED PASS |
| P14-A51 | 任务失败也保留执行用时和已有错误/观测；共享测试的本轮身份核对耗时与历史执行耗时分开记录，资源规划输出总计/逐组用时 | Automated | runner timing、shared prerequisite measurements 与失败留证回归 | AUTOMATED PASS |
| P14-A52 | 每个实际执行资源组在长采样前用独立副本验证物理激活/路由及三种视图的持久化确认；探针失败阻断采样，遮挡诊断只记录现场 HWND/PID、进程文件名和窗口类 | Automated | resource probe 短路、窗口路由诊断与显式 native probe；正式五组覆盖仍由 P14-A46 持有 | AUTOMATED PASS |
| P14-A53 | 完整场景结束后原子保存当前组的 INCOMPLETE 检查点；独立进度文件显示轮次、阶段及剩余固定预算；进度/检查点失败不得把部分测量提升为成功，原始错误保留 | Automated | resource observer 持久化、预算、失败状态、写入失败与账本隔离回归 | AUTOMATED PASS |
| P14-A54 | 显式诊断续跑只缓存完整采样的场景，绑定实际程序/harness、源码输入和环境身份；失效重测、失败不缓存、历史观测标注来源，正式输出和账本拒绝诊断缓存 | Automated | diagnostic cache 原始观测/统计/硬门、损坏/过期/身份漂移、原子写入、路径别名及正式入口保护回归 | AUTOMATED PASS |
| P14-A55 | Window/Zoom 仅以完整组诊断复用，全部原始观测、压力/fixture/硬门完整且清理成功；窗口压力四项的前后读数、增长与硬门齐备并可重算；失败不缓存，历史样本不能登记正式成功 | Automated | 完整组校验、清理/写入失败回归；完整五组资格由 P14-A46 持有 | AUTOMATED PASS |
| P14-A56 | 诊断计划逐项解释复用/重跑与身份失效，等价场景不重复预算；只看计划不启动产品、不覆盖 evidence，索引不授权跨身份复用 | Automated | plan 预算、失效原因、损坏索引与 CLI 只读入口回归 | AUTOMATED PASS |
| P14-A57 | 诊断身份检查按阶段计时，省去相邻重复采集，读取前后与采样后/发布前仍检查，同命令共享独立检查 | Automated | 前后任一检查漂移均失败且保留旧记录，显式 native lookup profile | AUTOMATED PASS |
| P14-A58 | 跨命令仅复用同身份的严格等价完整场景；保留原单元、原始采样和创建时间，不续期、不重存历史结果，Window/Zoom 不混用 | Automated | 四对等价场景双向复用、原始数据与门槛投影、不等价/损坏/过期拒绝回归 | AUTOMATED PASS |
| P14-A59 | 诊断初始化与计划合并前检查，同组全部缓存命中才批量消费；前后身份验证、部分命中回退与预算不重复扣减 | Automated | batch 漂移/失效/完整返回、同命令 pending 范围与计划 hint 回归；显式 native 身份成本 profile | AUTOMATED PASS |
| P14-A60 | 可选诊断失败优先保持范围、前置任务和完整协议；提示只排序，选中失败单元强制重测，正式入口拒绝，计划只读 | Automated | 提示生命周期/失效/范围、组与场景排序、强制重测和 CLI/薄入口回归 | AUTOMATED PASS |
| P14-A61 | 1 MiB Unicode 大小写不敏感搜索 Release 基准在 Phase 14、本地 Windows 模块与 CI performance 分片各执行一次；test-only/render-only 不误选 | Automated | `runner/headless/tests::phase14_search_measurement_reaches_local_and_ci_windows_plans` + `source_search::tests::phase14_one_mib_unicode_case_insensitive_search_p95_is_bounded` | AUTOMATED PASS |
| P14-A62 | 基础 Source/Preview/Split 20 KiB 的 40/52/64 MiB 最大 PWS 硬门进入实时采样、等价别名、单 case 缓存与正式组收据；相等通过，超限或缺门拒绝 | Automated | `resource_plan/tests` 的一致超限原始观测、边界及缺门回归 + `runtime/resources/cohort` 首次失败保留回归 | AUTOMATED PASS |
| P14-A63 | Zoom 的 Source/Preview/Split × 50/100/300% 九个独立内存 cohort、按 `11` #resource-early-stop 所定次数的样本和 30 秒预热由共享注册表持有；旧三场景/短预热收据不能通过完整性检查；缩放压力的 200 个按键逐一确认，任何遗漏都使检查失败；采样后确认载入的视图与缩放 | Automated | `resource_plan/zoom::tests`、`resource_plan/readings::tests`、fixture preflight、整组缓存覆盖与预算回归；新增原生测量仍待 P14-A46 | AUTOMATED PASS |
| P14-A64 | 启动 ready 观测后的累计进程 CPU 与观测延迟单列；失败保留原始样本；显式诊断检查输出隔离及前后桌面环境，不写成功账本；ready 不替代真实焦点观测 | Automated | `runtime/native_diagnostics` 的 CPU 语义、失败保留、真实 Git 输出隔离和末尾环境拒绝回归；`runtime/startup_focus` 焦点判定单测；真实启动仍需对应原生入口 | AUTOMATED PASS |
| P14-A65 | 九种 Zoom 组合每份内存样本均有完整 60 秒 CPU 观测及既有空闲 CPU 门；内存-only 旧收据不能补齐覆盖 | Automated | `resource_plan/zoom::tests`、整组校验及预算回归；原生验收由 P14-A46 持有 | AUTOMATED PASS |
| P14-A66 | 三视图 220×120 小窗口三组共用基础场景的 20 KiB/20 公式 fixture；每次的原始内存/CPU、实际尺寸（整数像素，须恰等于按 DPI 换算的值）/DPI/样式及前后对象计数受校验。默认尺寸与普通样式两类对照不再每版测量（USER 2026-12-21，`10`），已有的结果是历史观测 | Automated | `resource_plan/window_comparison`、`runtime/resources/comparison`、`window_control/resource_comparison` 与组指纹回归；正式与人工验收仍分开 | AUTOMATED PASS |
| P14-A67 | 发版新建的 linked worktree 解析到同一 `<git common dir>/stickymd/qualification-ledger/`，复用其他 worktree 记录的成功；G5 截图按 SHA-256 归档，查找时在同一把共享锁内从共享存储校验，缺截图或 origin 不符即判为无效；诊断输出不得指向共享存储 | Automated | `module_ledger::reuse_tests`、`module_ledger::store::tests` | AUTOMATED PASS |
| P14-A68 | 仅发布版本号、发布说明、checklist、report 等改动不使功能模块失效（含以真实四个 member manifest 与 lock 的升级回归，以及"真实仓库 manifest 必须在语法内"的守卫）；依赖、产品代码、harness、plan/acceptance 变化仍失效；不在窄语法内的 manifest/lock 写法整体回退原始字节 | Automated | `fingerprint::normalize::tests`、`module_ledger::reuse_tests`、`fingerprint::tests` | AUTOMATED PASS |
| P14-A69 | G3/G4/G5 readiness 将复用 evidence 的 version/source/EXE/ZIP 与记录 origin 比较，不要求等于当前 candidate；当前 candidate 一致性仍由 Source Freeze 与 exact-byte 门持有 | Automated | `module_evidence::tests`、`module_ledger::reuse_tests` 回归 | AUTOMATED PASS |
| P14-A70 | 复用、状态报告与 readiness 使用同一严格 evidence 合同：值只从所属 JSON 对象读取，嵌套同名字段、合法空白、重复键与截断均不能放行；登记即拒绝不完整、失败或身份不符的收据；记录存在但记录、evidence 或 companion 归档失效时报告 `INVALID_LAST_SUCCESS` 并拒绝复用，正式重跑通过后替换记录并补回归档；root/member manifest 与 lock 作为一组规范化，任一不在语法内则整体保留原始字节 | Automated | `module_evidence::tests`、`module_ledger::tests`、`module_ledger::reuse_tests`、`record::tests`、`fingerprint::normalize::tests` | AUTOMATED PASS |
| P14-A71 | release readiness 读取的 candidate、Source Freeze、decision、remote/downloaded、manual 与 startup attribution 收据均严格解析，字段、case 与 decision 只从所属对象读取（嵌套同名值、合法空白、重复键与截断不能把拒绝、失败或 `MANUAL_FAIL` 读成通过）；headless CI 收据必须恰好覆盖 runner 的 `all --ci` 任务计划；状态报告与 readiness 汇总的修改不使功能模块失效，而 evidence 接受规则保持全局 | Automated | `qualification::json`、`decisions`、`manual_readiness`、`readiness`、`automated_readiness`、`startup_attribution`、`fingerprint::tests` 回归 | AUTOMATED PASS |
| P14-A72 | 每个产品源文件都有显式域规则：每次会话启动路径与事件循环代码（应用状态机及逐帧 UI、启动、配置、intent 路由、编辑会话、note 加载与恢复检查、窗口/平台初始化、帧表面、源码渲染、共享 core）、编辑或偏好变化之后的持久化（autosave、reconciliation、原子发布）与尚未追踪闭包的文件归全部产品域，只经单一功能到达的代码归该功能的域；每次 CI plan 运行的治理检查拒绝落入兜底的产品文件与不再命中任何 tracked 文件的规则；本次分类只放宽不缩窄 | Automated | `phase 00` 治理（`verify_product_classification`）、`fingerprint::tests::{every_product_source_has_an_explicit_rule,every_session_persistence_invalidates_every_module}` 及既有指纹回归 | AUTOMATED PASS |
| P14-A73 | 人工目标环境收据由 USER 交互声明，绑定 candidate receipt 摘要与随机上下文 ID，严格解析 `current`、`previous` 两个角色的功能版本、构建分支、获准完整构建、具体 EditionID、原生架构、来源与选择日期（两角色版本不得相同）；readiness 按观察内记录的环境事实用同一谓词重算角色，零匹配、多匹配或与观察声明的角色不一致使该 `(项, 角色)` 无效并阻断 | Automated | `manual_observation::{target,role,reduce}`、`manual` 测试 | AUTOMATED PASS |
| P14-A74 | 人工观察日志只追加 `MANUAL_PASS`/`MANUAL_FAIL`，格式严格、条数与字节有上限；同 ID 同内容重复追加为 no-op，同 ID 不同内容或任一坏条目使整批不写入；场景 FAIL 当且仅当某 FAIL 未被 `base` 包含它的 PASS 解除，与登记顺序无关；部分覆盖为 `NOT TESTED` 并列出缺失场景；readiness 中 `MANUAL_FAIL` 与无效证据优先于 waiver 与 Tier C，汇总与已知覆盖缺口无论通过与否都写入普通输出与 readiness JSON | Automated | `manual_observation::{log,reduce}`、`manual_readiness` 测试 | AUTOMATED PASS |
| P14-A75 | 人工观察日志头绑定 candidate、目标收据与注册表摘要；声明目标的同一事务写入零观察日志，之后日志缺失、零字节、损坏或不匹配都视为丢失并阻断；替换含观察或已丢失的上下文需要与现有日志字节对应的 USER 决定 `RESET-MANUAL-LOG-<digest>`，可读日志中未解除的 FAIL 按 `(项, 角色, 场景)` 合并带入新上下文，旧文件归档；waiver 绑定上下文与明确的 `(项, 角色)` 集合并按 key 重新校验，旧格式 waiver 与 schema 1 收据只报告、不使用；sidecar 锁共享与排他有界等待 | Automated | `manual_observation::{store,waiver}`、`decisions`、`manual_readiness` 测试 | AUTOMATED PASS |
| P14-A76 | 人工记录器的环境采集：注册表值限定类型（`REG_SZ` 不展开、`REG_DWORD`），超长、空值、类型不符与缺失均拒绝，构建号与原生架构严格解析，本机注册表构建号与 `ver` 一致；记录循环：角色由采集事实判定而不询问，两次采集不同、采集失败或零匹配都不记录且零匹配不启动实例，`N` 不写入，PASS/FAIL 在备注之前落盘、备注是之后追加的独立记录，PASS 要求启动的进程仍在运行且是唯一 StickyMD 并在存储锁内写入前复核（复核时锁确被持有），候选已启动但未初始化（含立即退出，以真实子进程实测）时只能记录 FAIL 或不记录，M34 只接受首次运行声明且不记录实例，guided step 逐项逐场景回答，存储写失败结束会话；提交在排他锁内复核 candidate、上下文与角色谓词，任一不符不写入；会话创建与删除都等待根目录锁（受控交错实测），清理只删除失去锁且名称符合会话格式的目录，保留活跃会话与无关目录，拒绝链接根目录；关闭 Job 结束已加入的进程，实例与辅助进程都在 Job 内以挂起状态创建后才运行；辅助进程的超时终止、输出上限，以及已确认运行、持有输出管道的子孙进程随辅助进程结束；记录器会话根目录中的 StickyMD 被 Performance/Resources 隔离预检判为 smoke-owned（包括根目录不在本进程 TEMP 下、经 junction 或 8.3 短路径启动的情形，以真实子进程实测，且不终止它）；恢复挂起实例时校验挂起计数与线程枚举结束（判定逻辑有单元测试，原生失败未注入）；会话清理按条目、删除次数与时间有界（删除逐项计入预算，正常退出同样有界）；锁内复核的 candidate 收据有大小上限，须为普通文件（属性取自目录列表、不预先打开收据；Windows 上拒绝重解析点与需回调取回的文件） | Automated | `manual::{flow,fixture,instance,recorder}`、`manual_observation::{environment,log,store,registry}`、`exact_desktop::tests::bounded_helper_*` 测试（Windows 上以 HKCU 临时键、junction 与子进程实测） | AUTOMATED PASS |
| P14-A77 | 人工验收代码（记录器、人工项注册表、观察存储、归约与 readiness 人工汇总）与 `tools/manual/` 指南不使任何功能模块指纹变化；各证据写入方共用的人工存储保留路径与锁（`reserved_paths.rs`）变化使全部模块指纹变化；词法源码守卫：只有列出的非人工文件可以路径或导入引用人工模块（别名、分组、跨行导入、宏参数中的人工模块名与指向人工代码的 `#[path]`（含原始字符串、转义、续行、嵌套注释、`r#path` 与 Rust 空白）同样识别；不展开宏、不追踪再导出） | Automated | `fingerprint::tests::{manual_acceptance_code_invalidates_no_functional_module,manual_acceptance_edits_keep_every_module_fingerprint,only_listed_code_names_manual_only_modules,the_source_guard_sees_aliases_groups_macros_and_paths}` | AUTOMATED PASS |
| P14-A78 | 人工观察任务与观察包：导出在共享锁内从同一快照取 candidate receipt 与目标收据原文、上下文、`base` 与所选场景未解除的 FAIL（含备注），输出路径经公共证据路径防护；任务与观察包严格解析、读取前检查 1 MiB 上限，任务内两份收据须与所述摘要逐字节一致且互相绑定；独立记录器（`acceptance manual record`）在查找仓库根之前分派，工具内置注册表须与任务摘要相同，按任务的 candidate receipt 校验 ZIP 与 EXE，观察包不得预先存在、每个回答在下一个问题之前写入、超限的回答被拒绝，包路径（含经链接解析后的目录）位于仓库内时受该仓库的公共证据路径防护；观察包是单一会话、序号从 1 连续、`base` 一致、不含携带项，备注只解释包内观察且每条至多一条；导入在排他锁内复核 Promote 与包头四项摘要，包的 `base` 不得超出日志，按同一判定重算角色并要求实例的 EXE 摘要等于 candidate 的 EXE（readiness 与本地记录共用该判定，不符的观察使该 `(项, 角色)` 无效且不能解除 FAIL），同 ID 同内容跳过、任一不符整包不写；工具二进制在 CNG 与会话查询之外只依赖产品允许的 Windows 自带 DLL | Automated | `manual_observation::transfer` 与 `store` 导入测试、`manual::standalone` 观察包文件测试、`cli` 解析测试、编译出的工具的导入表测试（`tests/standalone_tool.rs`） | AUTOMATED PASS |
| P14-A79 | 人工义务映射（plan 11）：phase-08 Manual 行与 plan 09 Dock（含 Esc 与手工收起）、垂直滚动条、透明度、托盘生命周期四节按断言分解；phase-08 与 plan 09 整个文档的摘要（行尾归一）、四节原文的摘要与条款数、逐条 16 位摘要前缀绑定；提取器拒绝无法识别的内容（列数或 mode 不符的矩阵行、段落、下级标题、anchor 之后的内容、重复条款），从原始 Markdown 改动出发的反例（Esc 引导句、追加条款、子标题、正文段落、anchor 加新条款、HTML 注释隐藏所绑定的节、无竖线 / 残缺 / 强调的行）在确认未改文档通过之后均失败；每个 `(来源, 断言)` 的必需参数集合由逐项映射精确覆盖一次（缩减、被同来源其他断言掩盖、重复与未知项均被检查器拒绝）；映射目标为人工场景（须在注册表中）、G3/G4 exact 用例的检查标签（2026-10-16 起见 P14-A80）、经 phase-08 记录的唯一 USER 退役决定，或具名缺口；已由现有自动化执行的义务在 C2 绑定已执行测试的模块收据之前列为具名缺口；缺口与退役项由 `acceptance manual list` 与 readiness（JSON `known_gaps`、`retired`）列出；治理的矩阵行读取（各阶段共用）只接受受限的规范写法：表格须以空行结束，`ID` 表头（含被修饰的写法）须规范并紧跟同宽的分隔行，矩阵表数据行须与表头同宽、以竖线加一个空格开头、首格为不带格式的行 ID，不得重新进入表头，不支持转义竖线，其他表中以 HTML 标签、`*`、`_` 或反引号修饰的行 ID 同样拒绝（链接、实体等其他行内写法不识别，由整文摘要兜底）；冻结 ID、mode/status/evidence 检查（矩阵表的每个数据行，含 UX10、REL-CLI 等非 P 行）与注册表对照都读取同一结果；该写法刻意收窄、不求兼容任意 GFM，注册表对照另以 phase-12 整个文档的摘要绑定（与 phase-08、plan 09 相同；按行归一，LF 与 CRLF、末尾单个换行等价），行内容的任何改动都须复核后更新；C3 记录器在第二次启动、退出保存失败和副屏右/下排列场景采集专用过程证据，前置条件或证据不足时不登记； schema 3 日志 / schema 2 观察包已支持 M45 双实例，计数、PID 唯一和每个候选摘要共用判定，提交时复查恰为原两个进程；未观察的 P12-M45 作为 Tier A 阻断 | Automated | `manual_observation::coverage::{sources,tests}` 测试、`governance::tests::matrix_rows_refuse_rows_the_checks_would_not_all_see`、`manual_observation::registry::tests::registry_equals_the_phase12_manual_rows_with_unique_scenarios`、`manual::flow::tests::missing_procedure_evidence_is_unrecorded_and_stops_owned_instances`、`manual_observation::log::tests::instances_follow_the_registry_rule`、`manual_readiness::tests::an_unobserved_two_copy_case_blocks_without_a_waiver` | AUTOMATED PASS |
| P14-A80 | exact 逐检查标签（plan 11）：G3/G4/G5 exact 收据为 schema 2，每个 case 结果带 `checks`；case ID 与必需标签集合在 `exact_checks` 一处静态声明（G3/G4 共 241 个（2026-11-09 按 `exact_checks` 的计数断言更正，此前 236，原文 194），G5 为空集合），声明的标签为规范写法、逐 case 严格升序；desktop runner 按声明顺序配对 case 与操作（数量不符即拒绝），检查函数在断言成立后幂等记录，记录集合与声明不相等的 case 为 FAILED 并在收据中保留所记录的标签与缺失 / 多余项作为诊断，返回错误的 case 不带标签；模块证据校验要求 schema 2 且每个 PASSED 结果的 `checks` 与声明逐项相等（缺失、多余、重复、乱序、其他 case 的标签、缺字段、非字符串与 schema 1 均无效），G5 截图要求不变，最少截图表与声明的 G5 case 一致；`--case` 恰好接受声明的 case；人工义务映射的 exact 目标列出证明该义务的标签，覆盖测试直接查声明（case 存在、标签已声明、非空、不重复），不带输入法、producer 或 Pin 参数的义务覆盖全部变体（D117/D118 恰为该输入法的全部 G4-06 标签，M13 与 M15 剪贴板为整个 case）；标签相等只证明声明的检查都已到达，不独立证明断言语义 | Automated | `exact_checks::tests`、`exact_desktop::tests::a_case_passes_only_with_exactly_its_declared_checks`、`module_evidence::tests::{exact_results_need_exactly_the_declared_checks,g5_screenshot_minimums_follow_the_declared_g5_cases}`、`cli::tests::exact_case_options_are_the_declared_cases`、`manual_observation::coverage::tests::{every_owner_exists,the_owner_checker_rejects_missing_and_unauthorized_owners,unparameterized_exact_owners_claim_every_variant}` | AUTOMATED PASS |
| P14-A81 | 单元测试 owner 核验（plan 11）：人工义务映射可把义务交给一个或多个 `package/target/path` 单元测试 owner（`target` 为 `lib` 或 `bin:<名称>`；一项义务列出的 owner 不得为空或重复，须全部核验才算持有），首批绑定 plan 09 Esc 的 asset-sync 与 quitting 守卫、Ctrl 修饰键三项，C2b-3 逐义务审计并补强测试后再绑定 plan 09 滚动条的 hover / 拖动 emphasis 触发（Split 两栏的全部 hover × 拖动状态，以及 gutter 判定的四条边界）、emphasis 绘制（加宽且行范围不变）、拖动映射（含轨道内部位置）、轨道命中（两栏轨道每条边的内侧末像素命中、外侧首像素不命中，滑块首尾行开始拖动而其上方与结束处翻页，并对 100% DPI 下含非整数滑块边界的七条栏以四分之一像素扫描轨道及其外两像素；再在 100% / 125% / 150% / 200% DPI × 有无 Split 控件留白 × 4 种可见比例 × 41 个位置上，以四分之一像素横扫轨道左右各两像素、纵扫轨道两端与滑块两端各两像素，并按滑块边界本身与其前一个浮点值按下——滑块边界与轨道端点重合时跳过该前一个浮点值（命中判定按 `f32` 读指针，轨道端点由整像素与四分之一像素按点覆盖）；全部按半开区间判定，并核对每次按下是否开始拖动）、Source 两端可达（多行与单行折行），以及退出已取消状态不因粘贴未收敛建立、载入外部解除重建义务（有无冲突）、标题优先级（五个事实的全部组合与唯一原生写入者守卫）九项，其中 hover、Source 两端与标题优先级各由两个 owner 共同持有；C2b-4 把 `StickyApp` 剩余的滚动决策抽为纯函数（`view_bars`、`preview_offset_at`、`preview_offset_by`）并补强测试后再绑定十一项：逐视图的栏（三种视图，长短窗格各自判定）、短文无滑块、窄槽几何（各视图、四种 DPI 与窗口尺寸下与真实 resize 命中及 Split 同步按钮不相交）、按可见比例且有按 DPI 缩放下限的滑块、Preview 两端可达、轨道翻页（Source 与 Preview 都在文档内按像素双向翻页）、Source 折行映射（读回误差不超过千分之一行）与末端边界只排版一次并缓存、只差偏移的旧回执只重排不显示、拖动中 config 始终不脏；D5（USER 2026-10-20）把透明度输入框改为逐键保留给到的任意字符（Tab 等文本为控制字符的键不算键入）、聚焦或写入值后首键与 Backspace 替换整段、提交时只读整数（`-` 与 ASCII 数字）并按数值 clamp 到 40–100（任意位数不溢出），其余输入（如 AC-024 的 96.5）不提交、聚焦时绘制键入文本的末尾（数字、`-`、`.` 照原样，其余字符绘为问号），编辑期间在 Search 的按键位置接收 Esc、F6/F7 与保存 / 导出之后的全部按键（Enter 提交且其长按重复与松开归字段、Ctrl+Enter 除外，Backspace 删除，无 Ctrl / Alt / Win 的文本键入，其余丢弃）、不落到正文或 Search，忽略 winit 在窗口获焦 / 失焦时合成的按键，聚焦时关闭 IME、正文或 Search 组字中不聚焦、组字结束事件交还原主，弹层消费其范围内的按下（光标同样优先于 resize 边框），弹层内其他位置按下、窗口失焦、隐藏或退出即结束编辑并提交，IME 按同一接收顺序开关（字段关、已绘制的 Search 开（Preview 会停放打开的 Search，见 phase-03 2026-10-20 补充；布局检查只作防御）、获焦的 Preview 关、正文开），窗口焦点、输入禁用与恢复、`SetImeAllowed`、Preview / 正文按下、打开与以任一方式关闭 Search、切换视图与字段编辑起止各处统一按此同步，弹层开关后指针在窗口内时及指针回到窗口时按当前位置刷新光标，未落在任何窗格的按下不改变焦点，并再绑定透明度范围与输入一项（exact 层无法稳定制造其状态空间；按键顺序、Enter 的长按归属、合成按键过滤、拒绝聚焦、各处 IME 同步、光标刷新与失焦 / 隐藏 / 退出提交的接线以及真实按键送达仍属 G4 数字输入缺口）；只证明给定输入下计算的绑定（短文与 Content Zoom 下窄槽不变、缓存的 Preview document height）与退出已取消状态的运行时接线（判定与两个词法守卫已测，效果处理与事件结算未测）仍为 gap；其余审计未通过的义务保留为 gap，写明已有断言与缺失部分；Windows 上 `all --ci` 在 workspace tests 之后执行 owner 核验：`cargo test --no-run --message-format=json` 的 `compiler-artifact` 定位测试二进制（按 Package ID Specification 取包名，只认 `lib` / `bin` 目标，须以成功的 `build-finished` 结束），`--list` 与 `--list --ignored` 逐行严格解析（条目、空行与摘要计数一致），owner 须恰好列出一次且未被忽略，再以 `--exact <owner> --nocapture` 各自单独一个进程执行；所有命令经有界执行器（超时、每流上限、子孙进程随作业结束）且须成功退出，任一失败（含 ignored 列表失败而执行本会通过）都不贡献已核验 owner；定向运行按所选 package 投影，无适用 owner 时连发现构建一起跳过；smoke 证据升为 schema 3，每个结果带 `owners`，只有 owner 任务的结果可非空；证据记录运行开始时采集的源码身份，写出前复核，漂移即追加 FAILED `source identity` 结果并使命令失败；readiness 只在 headless 收据有效、绑定当前 Source Freeze 且已核验集合与映射的 owner 集合完全相等时，把单元测试持有的义务算作已证明，否则全部列为待证明（普通输出与 JSON `unit_test_owned` 同源），`acceptance manual list` 把它们列为证明要求；治理要求工作区与已登记清单的 `harness` 键只出现在 `[[bench]]` | Automated | `unit_owners::{tests,artifacts::tests,listing::tests,verify::tests}`、`qualification::automated_readiness::tests`、`evidence::tests::evidence_records_the_start_identity_and_fails_on_drift`、`runner::headless::tests::owner_verification_projects_onto_the_selected_owning_packages`、`governance::manifest_harness::tests`、`manual_observation::coverage::tests::every_owner_exists` | AUTOMATED PASS |
| P14-A82 | 物理输入注入的 headless 合同（plan 11 `#physical-input-injection`）：smoke CLI 的键盘、鼠标输入与光标放置只经 `input_injection`（`SendInput` / `SetCursorPos`），治理文本扫描拒绝 `tools/stickymd-smoke/src` 的 Rust 源码与 `tools/` 下 PowerShell 脚本在该模块之外出现 `SendInput`、`keybd_event`、`mouse_event`、`SetCursorPos`（含注释）；按下先登记到其操作再注入，同一键或按钮同时只由一个操作持有，每个操作只按相反顺序释放自己的按下，`Drop` 与操作 unwind 守卫兜底；unwind（含 case 持有左键时 unwind）先停止再逐项释放，其中再次发生的 panic 被隔离且 payload 不析构；插入数短计数即失败；左键按下与释放各在有界时间内（按后端时钟）等待读到相应状态，到时限仍未读到即失败，时限后的读数不计；释放失败、操作 unwind 或锁毒化触发进程内共享停止，此后新注入、光标放置与合成指针消息一律被拒而已登记的按下仍可释放；exact runner 不再运行停止后的 G3/G4 case（记 "not run"），释放失败的 case 即使断言成立也为 FAILED 且分别报告断言与清理；只有 `cfg(all(windows, panic = "unwind"))` 构建含 `SendInput` 后端；托盘 helper 只做 UIA 并区分观察到为空与无法观察，Rust 严格解析其报告、先要求观察到菜单关闭，再放置光标、在右击前立即核验读回位置与其下的 Explorer 托盘，读到菜单打开才继续，最多重试一次，任何失败出口都报告各次尝试的观察与清理结果，清理只以观察到关闭为准；Esc 只在前台线程处于弹出菜单模式且菜单所有者属于被测进程时注入，查询失败或所有者无法读取即为错误；键盘注入前核验目标窗口为前台、激活且有焦点，鼠标左键按下前立即核验读回位置下的根窗口为目标窗口。本行只覆盖仓库内可重复的单元与治理检查，桌面取证见 P14-A83 | Automated | `input_injection::tests`、`input_injection::win32::tests`、`governance::input_injection::tests`、`qualification::exact_desktop::tests::a_failed_release_fails_its_case_and_stops_the_later_ones`、`qualification::exact_desktop::tray::tests` | AUTOMATED PASS |
| P14-A83 | 物理输入注入的桌面取证（plan 11 `#physical-input-injection`）：独占 Windows 桌面上，实际 abort 构建的 smoke CLI 到达拒绝桩且零注入（绕过收据复用）；托盘菜单在正常与溢出区两种图标位置下从观察到关闭变为观察到打开；迁移后的 G3/G4 case 经该模块注入并通过 | Automated exact candidate | `phase 14 --g3` 与 `--g4` canonical 入口（迁移后的源码）；abort 构建以 `cargo build -p stickymd-smoke --release` 产出后运行 G4 并绕过复用 | NOT TESTED |
| P14-A84 | 隐藏与原生最小化后的第二次启动恢复同一窗口、无辅助激活即取得焦点、可以立即输入且第二实例不改写持久文件；双便携副本各自托盘显示/隐藏互不影响 | Automated exact candidate | G4-05；本地补充测试复用同一 case，不写正式候选成功账本 | NOT TESTED |
| P14-A85 | 三视图缩放上下限、Ctrl+滚轮步进与重置、内容缩放不改变窗口几何；四档原生透明度；偏好重启恢复与 Markdown 不变；最小窗口按真实 DPI 校验并能恢复尺寸 | Automated exact candidate | G5-02/G5-03；本地补充测试复用同一 case；视觉仍属人工 | NOT TESTED |
| P14-A86 | 资源测量的输入法（plan 11 `#resource-input-method`）：正式资格化只接受美式英文键盘布局与微软拼音，其他在采样前以 `ENVIRONMENT_BLOCKED` 停下，诊断只记录；组结果在成功、失败与检查点中都写输入法；中途改变、共享或缓存自别的输入法的观测不得并入；每份样本与两种压力前后各有模块数；缺项、改动过的记录与协议 2 均拒绝 | Automated | `resource_plan/{input_method,loaded_modules}`（判定、收据与校验）、`runner/resource_session`（拒绝的结果使命令失败）与诊断缓存记录的回归；这些规则在 Windows 执行器里的接线（读取、逐次复核、拒绝并入、正式入口的拒绝）只编译过，由 P14-A87 持有 | AUTOMATED PASS |
| P14-A87 | 资源测量的输入法在真实桌面上的依据（plan 11 `#resource-input-method`）：在英文布局、微软拼音、微信输入法下，以及打开“为每个应用窗口使用不同的输入法”时，工具读到的输入法就是新启动的 StickyMD 实际载入的；运行中切换能被看到；模块数稳定且可分；微软拼音与英文布局在 Source、Split 的 private working set 差别已量出；微信输入法下的正式请求在采样前以非零退出，账本不变；`runtime/resources/reading` 与 `window_control/ime_profile/active` 的回归在 Windows 上通过 | Automated exact candidate | 独占 Windows 桌面，每种输入法各运行一次 `native_input_method_probe`（ignored 诊断，只写控制台），另运行该两模块的单元测试 | NOT TESTED |
| P14-M01 | Microsoft Pinyin / WeType 候选窗位置、遮挡、字体、动画及 DPI 视觉质量 | Guided Manual | exact candidate G1；自动化矩形/截图只能作 companion evidence | NOT TESTED |

P14-A61 Preconditions：使用当前 Rust CLI 与锁定依赖。
Action：分别规划 Phase 14 Performance、CI performance 分片、本地 Windows、Render 与 tests 模块；
执行实际搜索 Release 基准。
Expected：适用性能入口恰好选中一次 1 MiB 搜索，保留 `--locked`、`--release`、
`--ignored` 和串行测量；不适用入口不选中。
Failure Signals：遗漏、重复、错误 package/profile，或仅 workspace 普通测试通过却漏掉 ignored 基准。

P14-A62 Preconditions：样本及汇总值保持一致的基础场景/等价别名收据。
Action：分别设置 PWS 等于上限、超过一字节，移除门槛，并通过实时 cohort、组收据和单 case 缓存校验。
Expected：相等可通过，超限保留失败样本且返回错误；缺门的旧记录不能复用。
Failure Signals：超限返回成功、缓存绕过门槛，或失败覆盖成功账本。

P14-A63 Preconditions：九种视图/缩放组合及固定 20 KiB、20 公式、12 图片 fixture。
Action：核对注册表、实际生成的 fixture、预算及归档覆盖；移除 Source/Preview 样本，或把预热改为 5 秒；在缩放压力中遗漏单键，或遗漏多个键并推迟前序写盘。
Expected：每种组合有所定次数的原始内存观测，预热 30 秒；缺项/短预热拒绝，Window/Zoom 仍按完整组诊断复用。缩放在第一个未确认的键处失败。
Failure Signals：toolbar 曾切换过某视图就冒充该视图的独立资源 cohort、旧收据升级为新矩阵通过。
本项只证明工具规则；尚未测量的 Zoom CPU 与 220×120 资源，
以及真实输入法/视觉项目，不因单元测试通过而变更状态。

P14-A64 Preconditions：已停止 wall timer 的 ready 观测和累计 CPU/观测延迟；独立、干净的显式 probe checkout。
Action：构造 CPU 大于 wall 的合法数据，检查原始记录和两个既有 p95 门；让后续样本失败，检查已完成样本仍保留；原生诊断保留失败与 trace。
在无全局 ignore 的新 Git 仓库验证输出不污染 source，其他未跟踪文件仍可见；输出未被忽略时先于 GUI 拒绝；模拟末尾桌面不可用。
Expected：CPU 原值保留，不转换成负等待或额外门槛；部分采样保留实际样本数，结果仍失败且不产生 p95；不写资格化成功账本。
Failure Signals：以 CPU 取代 ready wall time、把诊断当正式候选收据、放宽 550 ms，或在结束时桌面无效仍宣称诊断通过。

P14-A64 启动焦点补充（Plan 09 `tool-window-identity`）：启动沿用既有 winit 激活路径。
显式 `native_startup_focus_diagnostic` 在 Source/Preview/Split 的隔离中文空格
路径各启动三次，收到 ready 后先读取 foreground/active/focused/capture，再检查 Tool Window 样式；
在此之前不得通过测试输入、视图切换或 focus helper 帮助窗口获得焦点。焦点缺失必须失败，原始
观测仍保留。该诊断不替代冷/暖启动 cohort、真实输入法或人工验收；人工状态保持 `NOT TESTED`。
Source/Split 随后不再点击或调用聚焦 helper，直接发送物理 Enter，等待保存一个换行；Undo 后
等待原文 bytes 恢复。失败不能因 HWND 焦点正常而被忽略。独立的 `native_window_interaction_diagnostic`
复用 Phase 10 已有窗口 executor，覆盖 dock、pin、隐藏/第二实例唤起、视图/缩放、紧凑尺寸和透明度；
这些诊断不新增产品规则或延迟门，也不能把自动保存等待当成输入绘制耗时。

P14-A65 Preconditions：完整九组 Zoom 原始内存/CPU 观测。
Action：删除 CPU 样本、缩短间隔或移除空闲 CPU 门；检查覆盖拒绝与完整固定等待预算。
Expected：每次运行都有完整 60 秒采样，沿用 0.1% 硬门；固定等待最少 1620 秒、最多 4050 秒，不含启动/压力成本。
Failure Signals：用瞬时 CPU 或旧内存-only 收据宣称完整覆盖。

资源场景提前结束（`11` #resource-early-stop，P14-A42/A48/A63/A65/A66 与 P16-R01/R02 共用）：
Action：对同一规则逐一注入：两次都在 70% 以内；恰为 70%；其中一次略高于 70%；只有一次样本；缺少一个有门的指标；窗口三状态中只有一个高于 70%；
协议 1、schema 7 或更早的收据；Windows 两次样本却带中位数或 p95；Windows 场景或 macOS R01 有一次超过硬上限却标为通过。macOS R02 另注入：五次中只有首次超过 60 ms。
Expected：前两种停在两次；第三、六种测满五次；R02 首次超过 60 ms 时测满五次，中位数在线内仍为 PASS；其余被拒。默认方式下，停在两次的收据补到五次、
该测五次的删到两次，都被拒；显式 `--repetitions N` 的证据恰有 N 次时照常接受。
测满时两平台都报告中位数与最大值，只有 Windows 空闲 CPU 报告 p95。macOS 导入器从原始采样重算判定，不读取场景摘要。
Failure Signals：校验方读取“提前结束”的标记而不是原始样本；只看平均或中位；窗口三状态各自停止。

P14-A66 Preconditions：相同 20 KiB/20 公式、100% 缩放、DPI、三视图；隔离子进程。
Action：三种视图各以 220×120 ToolWindow 启动，预热 30 秒并取内存/60 秒 CPU，次数按 `11` #resource-early-stop；
修改夹具中的尺寸、DPI、样式确认或对象计数并检查拒绝。
Expected：三组的 note bytes 一致；每个 CPU bucket 复核尺寸、DPI 与 ToolWindow 样式；
缺项或发生漂移不能形成完整 Window 成功。
Failure Signals：影响用户窗口、隐式改变产品模式、把大小相近冒充 220×120，或以定向对照替代完整 Window 压力/隐藏验收。

P14-A60 Preconditions：诊断续跑曾记录一个完整注册单元的失败提示。
Action：打开失败优先，检查组/场景顺序；更换 source、损坏/过期提示、缩小选择范围，
分别尝试缓存命中与新测量成功，并向正式路径或混合 qualification 薄入口传入此选项。
Expected：仅选中单元提前并完整重测，前置任务不移动；提示不授权缓存、不扩大范围，
缺失/无效时回退，历史成功不清除提示，新完整成功只清除仍匹配的旧提示，计划不写文件。
Failure Signals：失败单元使用旧成功跳过、Window/Zoom 拆段、漏采、越范围、污染正式收据。
补充边界：提示在长测期间过期或损坏，只放弃清除并记录原因，不把完整新测量误判为失败；
真正的原子清除写入失败仍须上报。ResourceResume 单独与 qualification action 混用时也须
在 PowerShell 分派前拒绝，不能静默忽略诊断选项。

P14-A59 Preconditions：同组剩余场景全部存在完整缓存，且当前 identity 可识别。
Action：批量读取，分别在前后检查时改变 identity，在计划后损坏或移除一项记录。
Expected：完整批次前后各验证一次，全部有效后才消费；部分命中不返回子集，不跨新测量
保留授权；已在同命令共享的场景不重复读取/扣减，批次检查用时与场景用时分开报告。
Failure Signals：部分批次作为成功返回、漏跑失效场景、少了后检查、跨测量沿用旧批次。

P14-A58 Preconditions：同一完整身份下有另一个注册且等价场景的完整有效缓存。
Action：分开建立 Store 后双向请求四对场景，并注入损坏、过期或不同 fixture/CPU/操作历史。
Expected：只复用严格等价的完整观测，计划与执行来源一致；请求名称与历史来源可区分，
缓存 bytes、创建时间不变，不创建别名副本；历史结果不能重新保存或登记正式成功。
Failure Signals：跨身份/协议复用、丢失原始观测、混用 Window/Zoom、隐式续期。

P14-A57 Preconditions：诊断缓存及可采集的本地环境。
Action：分别在读取/保存前后改变输入身份；运行显式 native profile 比较实际采集次数及用时。
Expected：任一检查发现变化立即失败且不覆盖旧完整记录；检查耗时与资源样本区分。
Failure Signals：为提速省略前后检查、依赖旧计划授权复用、采样窗口内哈希或写盘。

P14-A56 Preconditions：诊断续跑或显式只看计划，存在可验证/缺失/损坏/过期及旧身份记录。
Action：读取计划，改变各身份分量，损坏最新索引，并在程序缺失时使用已有 evidence 路径。
Expected：逐项原因和固定等待可见，等价场景只等待一次；计划为 NOT_RUN，不执行任务，
不改已有输出；实际运行另做鲜活检查，索引不允许复用其他身份。环境未知显示禁用原因。
Failure Signals：计划被登记成功、提前扣减实际预算、只凭索引复用、打印私有身份值。

P14-A55 Preconditions：Window/Zoom 完整组诊断缓存，身份与有效期符合 P14-A54。
Action：完成整组后续跑，分别删除原始样本、fixture、压力记录或硬门，使压力增长与前后值不符或超限，注入清理失败。
Expected：只有完整组复用；清理失败不发布，部分组重跑；本轮桌面探针仍执行，历史耗时独立。
Failure Signals：部分压力循环续跑、缺样本仍命中、历史观测成为正式资格化收据。

P14-A86 Preconditions：资源组的完整观测；当前输入法为名单内、名单外或未知的一种。
Action：在各种输入法下请求正式资格化与诊断；测量中途改变输入法；并入别的输入法下的共享或缓存观测；删除或改动收据中的输入法与模块数。
Expected：正式请求只在名单内开始，其他不产生样本并以非零退出；诊断照常运行并写明输入法；改变或不一致使该次测量失败，已有样本与开始时的输入法保留；缺项与改动均拒绝。
Failure Signals：不写输入法仍登记成功、失败收据看不出输入法、换输入法后命中旧缓存、工具切换了用户的输入法、收据写入路径或模块名。

P14-A87 Preconditions：独占 Windows 桌面、干净的显式 checkout 与它的 Release 构建，没有 StickyMD 在运行。
Action：分别选定英文布局、微软拼音、微信输入法，各运行一次
`cargo test -p stickymd-smoke --locked native_input_method_probe -- --ignored --nocapture --test-threads=1`（设 `STICKYMD_SMOKE_PROBE_REPOSITORY`），
提示时在 StickyMD 窗口内切换一次输入法；打开“为每个应用窗口使用不同的输入法”后再各运行一次。
另在微信输入法下，对有效 Promoted Candidate 发起正式的 `phase 14 --resources`。
Expected：`tool_before_start=`、`tool_after_warmup=` 与产品模块列表所示的输入法一致；切换后出现 `switched`，模块列表随之改变；同一输入法两次运行的模块数相同，三种之间可分；正式请求报告 `ENVIRONMENT_BLOCKED`，五类账本的字节不变。
Failure Signals：产品载入了微信输入法而工具读到别的输入法（或相反）；切换后仍读到旧值；模块数在同一输入法下不稳定。

P14-A54 Preconditions：显式 Phase 14 Resources 诊断，`target/` 下 ignored JSON 输出；
程序、harness、全部源码/fixture 输入和可识别的单显示器交互环境身份保持一致。
Action：完成一个场景后再次运行；分别改变输入/身份、损坏/截断/过期缓存，
注入缺样本、错误统计或硬门，并尝试 canonical 输出及目录别名。
Expected：仅完整且仍匹配的场景标为 `DIAGNOSTIC_REUSED`，原始观测和历史耗时可区分；
不匹配/损坏记录整场景重跑，运行期间身份变化中止，失败及部分轮次不保存为缓存；
正式入口在执行前拒绝此选项，缓存写入失败保留本轮诊断数据并返回非零。
Failure Signals：拼接部分轮次、无原始观测仍复用、身份漂移被忽略、历史耗时算作新测量、
诊断输出覆盖正式成功账本或通过路径别名写入缓存内部。真实五组资格仍由 P14-A46 持有。

P14-A40 Preconditions：隔离 portable 目录、固定资源 fixture、独占交互桌面。
Action：运行完整窗口资源模块，包括首轮持久化/图片压力循环和每轮隐藏采样。
Expected：每轮隐藏采样均使用原始 20,480 bytes，首轮必须先观察到恢复后的编辑器内容；
恢复或校验失败时返回非零，不写完整成功账本。
Failure Signals：首轮遗留压力文档、仅恢复磁盘而未等待投影、样本不一致仍报告通过。
该工具回归通过不替代新候选的完整 Resources 资格化。

P14-A41 Preconditions：G5 使用的共享图片文件及锁定的产品解码器。
Action：执行 render 图片样本集成测试及模块指纹变更回归。
Expected：四种格式均完整解码为 96×64 不透明彩色图；仅改变图片 bytes 使 G5 需要重跑。
Failure Signals：只检查文件头、允许损坏图片作正向样本、解码为空白、变更后错误复用 G5。

P14-A33 并发回归补充：同一个时钟值下并行申请指纹流和测试输入目录时，路径仍须唯一；
指纹流使用 exclusive create，创建失败不得截断或清理其他调用持有的文件。
固定时间戳回归与既有模块输入变更回归共同验证这一要求。

P14-A47 Preconditions：相同测量参数，分别使用无 freeze 的本地 preflight、正式候选请求，
以及缺失/损坏候选的隔离 fixture。
Action：检查实际任务计划并执行候选失败路径。
Expected：正式请求先验证候选，不执行本地 EXE 构建；失败返回非零且不执行后续任务。
Failure Signals：默默回退到本地 EXE、缺少候选校验仍可登记正式完整成功、影响 source-only 构建。

P14-A48 Preconditions：可控的五轮 CPU/内存样本和已有成功账本。
Action：分别注入第一轮、中间轮、最后一轮超限、阈值相等及负的缩放内存增长。
Expected：完整超限样本立即返回失败并保留该样本；此前样本不裁剪，实际次数不补成五次；
所有成功账本保持不变。未超限路径执行所定次数（两次或五次），负增长不被误判失败。
Failure Signals：超限仍继续等待、丢失失败样本、部分样本被标成完整通过、失败覆盖成功账本。

P14-A49 Preconditions：隔离临时 Git 仓库与有效 Source Freeze，或可控的输入身份/执行器；
正式 Runtime/Performance 请求以及诊断、partial、CI 对照请求。
Action：依次运行两通道的共享前置任务，改变源码/执行身份，注入测试失败、损坏收据、
记录写入失败和不支持的配置；真实 Git fixture 在冻结后再次编辑源码。
Expected：相同身份只执行一次完整命令并明确输出复用来源；变化时重跑或拒绝登记，
未知配置每次完整执行且不更新缓存；dirty tree 拒绝开始，旧成功不被失败覆盖。
Failure Signals：筛选测试可登记、身份变化仍跳过、失败形成成功、来源或证据类型混淆。

P14-A50 Preconditions：具有 tracked/untracked 输入和已有归档成功的隔离仓库。
Action：比较批量规划与旧字节协议摘要，覆盖空/二进制/中文路径及跨缓冲区输入；规划后
修改/新增/删除输入，并注入读取失败、临时路径冲突及归档损坏。
在规划判定可复用后，再删除或损坏 ignored 成功账本/归档，或替换为另一份完整兼容成功。
Expected：每个共享输入本批只读取一次，各组摘要与原协议一致；新的独立检查发现输入变化；
失败不返回部分成功、不遗留本次临时流、不改动冲突路径；预计算摘要不能绕过归档校验。
复用时重新核对当前账本、归档 hash 与完整覆盖；失效时返回失败，合法更新时显示实际来源。
Failure Signals：修改指纹协议、把规划快照用于最终登记、只凭摘要字符串信任损坏证据、
失败遗留临时输入或清理他人文件。

P14-A51 Preconditions：带原始错误/观测的失败任务，以及实际执行和复用两种前置任务。
Action：记录任务用时并检查 JSON 测量项，检查资源指纹批次总计与逐组兼容性检查输出。
Expected：失败详情与观测保持原样；历史运行用时仅标为 origin，本轮用时单独记录。
Failure Signals：计时覆盖错误或样本、把历史时长当成本轮测量、宣称未经实测的整体提速。

P14-A42/A43 独立 review 回归补充：每个资源子收据必须携带每个 cohort 所定次数的全部原始观测与
既有硬门。共享观测保留 `shared_from`，缺样本/硬门、重复 run、错误单位/统计、非等价来源、
混用新测与复用来源或既有门超限均拒绝登记。Windows verbatim、短路径与 junction 别名
及尚未创建的目标文件不能绕过正式/内部路径保护，失败诊断不得覆盖旧成功。
同样覆盖 Windows 普通路径的尾随点/空格；verbatim 路径保持字面身份。
普通 smoke 与 G3/G4/G5 诊断均在执行前和写入前拒绝整个 `module-success/` 账本/归档目录，
同名前缀的兄弟诊断文件仍可使用。入口失败或输出失败保留已有成功文件与原始错误。

P14-A49 独立 review 回归补充：从仓库子目录启动并使用相对 `CARGO_HOME`，修改实际
Cargo 工作目录下的配置必须改变缓存身份；不支持的配置禁止复用，真实 Cargo 失败仍保留。
空 `CARGO_HOME` 必须捕获用户目录的回退配置；Windows `C:cache` 等带盘符的相对路径
禁用共享，仍执行完整测试。

## Guided manual sessions

下列 session 是交互记录入口，不替代 `phase-12.md` 的 P12-M01..M47 authority。

| ID | Scope | Mode | Underlying cases / Evidence | Status |
| --- | --- | --- | --- | --- |
| P14-G1 | Editor / IME / rendering | Guided Manual | P12-M01,M02,M21,M22,M24..M26 | NOT TESTED |
| P14-G2 | focus recovery / mixed-DPI dock / compact visual / theme / two copies / Windows 11 shell | Guided Manual | P12-M05,M11,M12,M18..M20,M23,M45,M46；可复核 G5 截图以减少重复操作 | NOT TESTED |

## Exact-candidate automated desktop session

| ID | Scope | Mode | Underlying cases / Evidence | Status |
| --- | --- | --- | --- | --- |
| P14-G3 | clipboard / native export / process-kill recovery / asset safety | Automated exact candidate | `phase-14.ps1 -G3`; P12-M28..M30,M32,M33；独立 `g3-exact-qualification.json` | NOT TESTED |
| P14-G4 | tray lifecycle / dock timing / legacy shortcuts / math conversion / junction identity / real IME functional matrix | Automated exact candidate | `phase-14.ps1 -G4`; P12-M06..M10,M13..M17,M27,M31,M44 + P14-A30；独立 `g4-exact-qualification.json` | NOT TESTED |
| P14-G5 | shell identity / compact / presentation / rendering mechanics | Automated exact candidate | `phase-14.ps1 -G5`; P12-M03,M04，并为 M05/M18..M26 提供候选绑定的机械与截图 companion evidence；独立 `g5-exact-qualification.json` | NOT TESTED |

## Readiness interpretation

- Tier A manual facts require exact PASS or explicit case/group waiver。
- Tier B requires exact PASS or version/source-bound USER disposition。
- Tier C `NOT TESTED` is nonblocking only while corresponding automated coverage is PASS；FAIL blocks。
- Optional cells (Tier O and every `previous` cell) are nonblocking when `NOT TESTED` and need no waiver；an observed FAIL blocks。
- PUSH、TAG、DRAFT-RELEASE、PUBLISH 均不由本矩阵授权。

## 2026-09-22 release CLI maintenance verification

本节是 plan 11 既有发布与验证合同的工具维护投影，关联 P09-D061/D066..D082、
P14-A19/A32/A34，不修改上面的历史 source baseline 或人工状态。

Preconditions：当前工作树、锁定 Cargo 依赖、隔离 fixture 与本次新构建的本地验证包。
Action：执行 smoke crate tests、对应 PowerShell 薄入口及一次串行 package runtime 检查。
PowerShell 5.1/7 的 headless wrapper 回归可作为两个 Rust tests 并发：共享只读仓库与已编译 CLI，
各自持有带 edition 标识的临时输入/输出目录和独立子进程环境/控制台；同一 edition 内的状态变更案例
仍依序执行。两版均须保留成功/失败、Unicode 路径和调用者状态断言；5.1 必须存在，7 缺失显式记为
`NOT_TESTED`。这不允许并发执行 package runtime、GUI 或资源测量。
Expected：合法输入保持输出语义；下列错误返回非零，失败不写候选/资格化收据；
notices 拒绝覆盖，SBOM/manifest 的输出失败边界由 REL-CLI-08/09 明确。
Failure Signals：接受缺失/冲突来源、哈希不符、重复 manifest、危险路径、缺失许可证；状态恢复失败；
把局部工具通过描述为 exact candidate 或人工验收通过。

| ID | Requirement | Mode | Evidence | Status |
| --- | --- | --- | --- | --- |
| REL-CLI-01 | full source SHA、tag/version、预期 ZIP/SBOM hash 与唯一 README 来源绑定 | Automated | Rust `release::identity/promoted` + `release_wrappers` | AUTOMATED PASS |
| REL-CLI-02 | checksum 恰好绑定不同名称的 ZIP 与 SBOM，拒绝角色重名、重复、缺失、危险名称和错误 hash；空文件与含十六进制名称的路径按实际 bytes 哈希；candidate receipt 复用同一实现 | Automated | Rust `integrity::tests` + `cli_exit` + PowerShell 两版本失败路径 | AUTOMATED PASS |
| REL-CLI-03 | allowlist、路径安全、30 MiB 边界、explicit ZIP 与 manifest 所指文件一致、PE 与原生资源验证 | Automated | Rust `release::package/package_rules`、`pe_dependencies` + 新本地包检查 | AUTOMATED PASS |
| REL-CLI-04 | Cargo normal-edge 闭包、build/dev 分类、本地依赖传递、循环终止、稳定排序与许可证选择/拒绝 | Automated | Rust `release::notices` + 迁移前后同一锁图输出逐字节比较 | AUTOMATED PASS |
| REL-CLI-05 | PowerShell 5.1/7 保留输出、失败退出码、Unicode/空格路径、CWD 和编码恢复；相对路径按调用者实际目录解释，兼容 8.3 TEMP 别名；子进程不继承不兼容模块路径且父进程环境不变；notices 拒绝覆盖 | Automated | `tests/release_wrappers.rs` + `atomic_evidence` 并发新文件测试 | AUTOMATED PASS |
| REL-CLI-06 | ASCII/空格/中文隔离启动、同目录第二实例退出且 durable files 不变、不同目录进程独立存活；遗留 package-test child 阻断后续测量且不被自动终止 | Automated local | 本次新构建包的 `verify-package.ps1 -Runtime` + `managed_process::tests`；结果见维护报告 | AUTOMATED PASS |
| REL-CLI-07 | package naming/dirty/tag/exact 策略在 Rust 单点实现，计划不生成验收收据；版本只取 workspace.package，兼容赋值空白并拒绝缺失/歧义 | Automated | Rust `release::package_inputs`、`repository` 与现有 `package_path` 回归 | AUTOMATED PASS |
| REL-CLI-08 | Syft 先写隔离临时文件；失败、非法 UTF-8/JSON、错误 SPDX 版本、空 packages 或缺失必需文件均不得替换既有 SBOM/manifest；包验证复用同一结构/覆盖规则，即使 hash 正确也拒绝非法 SBOM | Automated | Rust `release::sbom::tests`、`cli_exit` + PowerShell 5.1/7 `release_outputs.ps1` 行为回归 | AUTOMATED PASS |
| REL-CLI-09 | checksum 生成复用严格名称/hash 规则；拒绝输入输出别名和非法目标；每个输出原子替换且 manifest 最后写入；manifest 替换失败返回非零，不匹配的文件组合不能通过验证 | Automated | Rust `release::checksums::tests`、`release::sbom::tests` 的已知摘要、已有输出保护、Windows 文件锁与残留临时文件回归 | AUTOMATED PASS |
| REL-CLI-10 | ZIP 中三份受控许可证文本均为非空 UTF-8、无 BOM、LF；保留 checksum/SBOM 输出接口、Unicode/空格路径及 Syft 环境恢复 | Automated | `release_wrappers` 在 PowerShell 5.1/7 实际打包并读取 ZIP 成员和生成输出，不依赖脚本函数名/调用次数 | AUTOMATED PASS |
| REL-CLI-11 | Phase package task、下载产物检查与外部 CLI 调用同一 Rust 验包实现；保留任务顺序、runtime 检查和输出流边界，失败不产生成功资格化收据 | Automated local | `runner::package`、任务计划回归、`release::package::diagnostics` 同包输出比较和隔离启动检查 | AUTOMATED PASS |
| REL-CLI-12 | CI 版本读取复用 workspace 解析器；工作流观察要求完整匹配 SHA、成功 conclusion 和 release 名称，与资格化共用规则；查询失败和字段缺失/重复/类型错误拒绝，不授予发布权限 | Automated local | `release::workflow` + `headless release_workflow` 执行实际 workflow step；5.1/7 查询次数、失败退出码及薄入口状态恢复 | AUTOMATED PASS |
| REL-CLI-13 | 包生成、ZIP allowlist 与 SBOM 必需成员共用清单；README 标题/完整身份/unsigned 文本与编码保持，稳定顺序、不打包用户 note；缺失许可证或非法编码拒绝，既有 staging/不同 ZIP 不覆盖 | Automated local | `release::package_content/package_staging`、同输入 ZIP hash 比较、双宿主 `release_outputs.ps1` 实际成员与失败路径 | AUTOMATED PASS |
| REL-CLI-14 | Syft 固定版本和双摘要决定缓存命中；下载校验后原子替换，唯一上游 manifest 绑定；解压使用私有验证快照，失败保留旧 cache/清理 partial；外部 SyftPath 不冒充 pin 认证 | Automated local | `release::syft` unit tests、双宿主 `release_syft.ps1` 离线三次重试/非零失败/CWD/编码恢复、真实缓存 Syft 生成与验包 | AUTOMATED PASS |
| REL-CLI-15 | 完成 ZIP 相同则接受、不同则拒绝；并发不得覆盖赢家；manifest 最后原子写入，失败保留完整 ZIP 和旧 manifest，输入不删除 | Automated local | `release::package_publish` 并发/路径/文件锁回归、双宿主实际打包、迁移前后同输入 ZIP bytes | AUTOMATED PASS |
| REL-CLI-16 | 全部 Phase 与 all 参数范围、组合、必需伴随参数与路由由 Rust 单点持有；默认值、显式 false/零、诊断互斥保持；只读路由计划不执行资格化 | Automated local | P00-A11、`phase_entry` 单元测试、5.1/7 旧入口同输入映射比较及 compiled CLI 入口失败/Unicode/CWD/编码测试 | AUTOMATED PASS |
| REL-CLI-17 | tag 完整 SHA/ref 与草稿 tag/未发布状态由 Rust 校验；只有显式允许的确定缺失可进入创建路径；HTTP/GraphQL/身份失败阻止后续远程写入 | Automated local | `release::remote_state` + 双宿主执行实际 workflow step，中文空格路径别名下比较调用前后实际 CWD 并独立检查编码；GitHub I/O 为离线 fixture，未执行远程写操作 | AUTOMATED PASS |
| REL-CLI-18 | SBOM 准备组合复用版本、包选择、Syft pin/私有快照规则；cache miss/corruption/external bypass 保持；每次仍锁定调用 Cargo，源码变更不跳过 freshness 检查 | Automated local | `release::syft`、`release_outputs`、当前真实缓存 Syft 输出比较与入口调用计数 | AUTOMATED PASS |
| REL-CLI-19 | 打包/SBOM 流程由 Rust 直接复用既有规则；阶段任务顺序与输出流保持；平台操作失败、坏下载、坏 SPDX、已有 ZIP 冲突均拒绝且保留已有输出 | Automated local | `runner::package`、`release::sbom_workflow`、5.1/7 `release_outputs/release_syft`、同输入新 ZIP/SPDX 比较 | AUTOMATED PASS |
| REL-CLI-20 | 共用 Windows SHA-256 由 CNG 流式计算，不启动 certutil、不缓存摘要；空文件、分块/短读、读取失败、锁定和输入变更保持正确拒绝/重读 | Automated local | `integrity::windows::tests`、`integrity::tests`、新旧 CLI 同输入摘要与定向计时 | AUTOMATED PASS |

详细运行环境、数据及未验证项见 [维护报告](../report/2026-09-22-release-cli-migration.md)。
SBOM 与 checksum 收尾记录见 [输出维护报告](../report/2026-09-25-release-output-finalization.md)。
内部调用与 CI 规则复用、本地计时及远程未验证边界见
[2026-09-30 维护报告](../report/2026-09-30-release-cli-reuse.md)。REL-CLI-12 的 GitHub 观察为离线 fixture；
不构成远程 workflow、Source Freeze 或人工验收通过。

REL-CLI-13/14 Preconditions：锁定依赖、隔离临时目录、当前工具、本轮生成的 local-validation 包；
Syft 传输失败用离线 fixture，实际 Syft 只读已验证缓存。Action：比较迁移前后 ZIP，运行 staging/cache
纯规则测试与双 PowerShell 入口。Expected：成员/README 与 SBOM 语义保持，错误拒绝且既有文件不变。
Failure Signals：额外用户文件入包、source/title 漂移、缓存只凭文件名命中、坏摘要进入可执行快照、
失败覆盖旧缓存或未清理 partial。细节与未验证边界见
[包内容与 Syft 报告](../report/2026-09-30-package-staging-syft-cli.md)。

REL-CLI-05 notices 输出预检：Given 已存在的目标文件/目录或缺失的父目录，且当前 fixture
没有可用的 Cargo manifest，调用 notices 生成。Expect 在依赖读取之前返回对应输出路径错误，
原文件字节和目录保持不变，不生成临时输出；合法目标仍须通过完整依赖和许可证检查。
最终发布继续使用原子 no-replace 操作，预检后的并发创建不得被覆盖。
Failure Signals：先报 Cargo/许可证错误、生成部分文件、创建缺失父目录或覆盖已有目标。

REL-CLI-15..18 Preconditions：本轮工具、锁定依赖、隔离临时目录和新生成 local preflight 包；
远程观察使用离线 fixture，实际 Syft 使用已验证缓存。Action：并发写同一 ZIP、制造不同内容/别名/
锁定 manifest；比较旧入口与新路由；执行实际 workflow step 并注入错误观察；交替运行新旧 SBOM 入口。
Expected：错误非零且保留既有数据，失败不会产生成功资格化或远程写；合法映射、ZIP 字节和 SBOM
语义保持；缓存命中自动选包从五次调用降为两次，每次仍由 Cargo 判断是否重建。
Failure Signals：覆盖不同 ZIP、把传输失败当不存在、修改已发布 Release、只读计划执行资格化、
源码变化仍强制复用旧二进制、CWD/编码泄漏。ZIP/manifest 是单文件原子替换，不承诺多文件事务；
远程观察也不承诺查询与后续写操作之间的原子性。详细数据、失败修复与未验证边界见
[收尾报告](../report/2026-09-30-release-cli-finalization.md)。人工状态与 readiness 不变。

REL-CLI-19/20 Preconditions：锁定构建的当前工具、隔离新包、两个 PowerShell 宿主和独立旧入口快照。
Action：比较相同输入，注入适配/校验失败，测试共用哈希后端的已知向量与读取失败，串行检查新包启动。
Expected：ZIP 字节和去掉时间/命名空间后的 SPDX 语义保持；失败非零且旧数据保留；哈希逐次读取实际输入。
每份保留的打包/SBOM 入口只调用一次 Cargo，Rust runner 不再回调这些入口；内部调用不另建工具缓存。
Failure Signals：错误变成功、临时文件泄漏、旧文件被覆盖、输出污染 JSON、旧摘要复用或旧人工状态被提升。
REL-CLI-15..18 的两次调用计数是上一轮基线；当前流程由本行覆盖。性能必须按调用入口与样本分别报告。
实际数据、失败修正和未验证范围见[阶段路由/流程/CNG 报告](../report/2026-09-30-phase-routing-release-workflows-cng.md)。

### C2d desktop extensions (2026-10-22)

Preconditions: an exclusively available Windows desktop and freshly copied executable;
each crash scenario owns a separate portable directory. Local preflight runs are diagnostic
only; the exact G3/G4 command still requires a verified candidate and matching check labels.

Action: G3-03 waits for a complete temporary note plus the acknowledged failed save barrier
with a read-only canonical note before terminating the owned process; it also terminates
after observing final image publication or a managed trash entry. A separate negative control
terminates after an acknowledged edit without requesting save. Recovery Esc uses an expanded
docked fixture whose read-back temporary mtime is newer than the canonical mtime, then checks
ordinary Esc after explicitly resolving recovery. G4-06 cancels a real composition on every
left/right/top dock and verifies the next committed text and Undo.

Expected: complete canonical/recovery bytes, restoration of referenced trash, cleanup only of
unreferenced managed bytes, read-only attributes restored on every exit path, Esc retaining
pending recovery or composition ownership, and the post-recovery Esc positive control working.
Failure Signals: partial data, a raced autosave accepted as the negative control, wrong or
missing image bytes, unresolved recovery interpreted as success, changed attributes, or one
IME-owned Esc additionally closing Search/collapsing the window. These tests do not interrupt
an OS call or simulate power loss. Manual rows remain NOT TESTED.

The G4-02 extension uses physical slider presses/releases, numeric Enter/blur,
field/drag cancellation and a two-key-down/one-key-up Esc sequence. Before a covered
sensor hover, a separate owned ordinary native window spans the sensor location;
its adjacent visible part and the sensor's temporary topmost hit target are read back.
That hover sends no pointer messages to StickyMD; the cover has bounded
lifetime and explicit teardown. Expected: Esc consumes only the first applicable
state, committed alpha/config agree, cancelled edits leave both unchanged, and
the sensor remains reachable above the ordinary cover and reveals through native hover. A failed cover,
wrong hit target, unreleased input or missing observable transition fails the case.

Source scrollbar wiring uses a fresh 2,000-line note. A fixed viewport point is clicked
and its line copied only for observation: dragging outside must reach the document end;
moving after release must retain that position. The second drag first moves the visible
thumb toward the middle; after focus loss, a read-only sample of the fixture-owned thumb
must remain unchanged when the held pointer moves again. Focus may reveal the existing
caret, so the baseline is taken after focus loss without requesting activation. Canonical
bytes/mtime, clean title and the pre-drag copied
selection are checked separately. This does not establish every Preview, zoom, generation
or preedit scrollbar obligation; those unproven mappings stay gaps.

### C3 manual procedure evidence (2026-10-22)

Preconditions: a verified candidate, a declared manual context and an observer on the
target desktop. The recorder owns the fixture directories and original process set.
Action: for M05, observe the required hidden/minimized/collapsed state, sample native
window state while the observer launches the same copy, and ask for explicit continuity,
launch ordering and original-window typing attestations. For failed Quit, apply and
restore read-only attributes only to the owned note. For M35, read the actual monitor
rectangles before and after observation. M45 starts two separate owned copies.
Expected: missing preconditions, unavailable activation evidence, EOF or cancellation
write nothing; an observed product failure permits FAIL but never PASS; every PASS still
requires the observer's answer and the exact original PID set under the commit lock.
Schema 2 logs remain unreadable as current observations. A USER-approved reset may read
their old structure only to carry FAILs, archives the original bytes, and never trusts an
old PASS to resolve a FAIL. Failure Signals: inferred PASS, skipped instance validation,
missing process evidence accepted by import/readiness, changed fixture attributes after
return, lost legacy FAIL, overwritten old bytes or a wrong monitor arrangement accepted.
Unit and owned-process tests verify these mechanics; all manual rows remain NOT TESTED.

### D3 scroll application seam (2026-10-22)

Preconditions: real Source and Preview projections of a document with unequal pane heights,
both scroll drivers, all view modes, sync on/off and current/stale Preview layouts.
Action: apply fraction and pixel requests through the same projection operation used by
the shell. Expected: only the driver moves unless Split sync is enabled with a current
frame; the peer follows semantic source anchors, while session caret, selection and preedit
remain unchanged. Current-layout detection requires matching generation, width, height,
scale and theme, while permitting only offset/selection differences. Failure Signals:
stale or disabled synchronization, changed session state or an old layout offering a bar.
These owners prove the extracted decisions, not all winit event delivery. Canonical-state,
gutter-input, complete receipt application and the remaining Preview gesture obligations
stay named gaps. Source desktop observations do not close unparameterized two-pane duties.

### D3 windowless shell application coverage (2026-10-22)

Preconditions: the real `StickyApp`, canonical coordinator, runtime config and Source/Preview
projections in an exclusively owned temporary directory; no application window, tray, physical
input or external diagnostic output. Native size, DPI, key and viewport observations are supplied
at the adapter boundary. Action: exercise actual scroll application and both-pane drag endings,
full Preview completion admission, editor/Search focus guards, every window effect and complete
event-pass settlement. Expected: canonical text/generation/dirty remain unchanged by scrolling;
gutter geometry is independent of content length/zoom; empty gutters consume presses; every move
uses cached document height; stale receipts retain frame/offset; both compositions cancel on blur
without clearing Search query; only failed note Quit establishes its notice and each complete
pass settles it once after scheduled work using all three persistence barriers.
Failure Signals: any changed canonical/session state, stale pixels or offset, surviving drag,
latched Search composition, lost notice while a barrier remains, or settling before scheduling.

These actual application owners replace 16 of the 19 named mapping gaps. Coverage remains
source-bound and conditional on a complete owner-verifying headless receipt, not manual acceptance.
Five further opacity tests cover Enter/repeat/synthetic-key routing, other-click/blur/hide/quit
commits, composition refusal, late IME events and Esc/save/F6/F7/busy-export priority. The two complete P08-D022
obligations remain gaps for native input/IME switching and the full recovery/export priority
chain. Preview native capture/delivery outside the window is the third remaining gap.
Manual rows stay `NOT TESTED`; no promoted candidate or release readiness is established here.

### Native completion of the three desktop mappings (2026-10-22)

Preconditions / Action / Expected / Failure Signals: the native numeric and Preview
procedures in [Phase 08](phase-08.md#native-numeric-input-and-preview-capture-2026-10-22),
with strict G4 label-set validation and process/input/profile cleanup. The numeric
matrix requires both real IMEs, all three input owners, both commit routes, composition
refusal in Source/Search and idle export. Preview outside motion requires both Preview
and Split modes, native capture, both endpoints, release/blur stop and unchanged note.
The physical target must belong to the fixture; an IME candidate overlay is not clicked
or dismissed to make a test pass. A wide fixture is prepared before either composition;
Search uses its left Split pane, leaving the right numeric field clear of candidates.

Five actual application tests additionally own repeat/synthetic-key filtering,
other-click/blur/hide/quit commits, late IME events, Esc/save/recovery and busy-export
priority. Their identities join the source-bound headless owner set. This combines
native observation with deterministic application-state coverage, without changing
manual observations or substituting local logs for exact-candidate receipts.
