# Windows 系统主题回退：只改应用模式时慢一拍（2026-12-24）

## 结论

- 主题为 System 时，只改 Windows 的“应用模式”，winit 0.30.13 报告的主题会停在上一次的值。这是实现偏差，契约不变：
  [`09` 主题](../plan/09_windows_shell.md#theme-opacity-and-content-zoom)要求运行时变化立即响应。
- 修复：Windows 宿主在系统设置变化时自己读取应用主题，共享壳以宿主读到的为准，不再采信 winit 的缓存。
- 修复后的程序**还没有在 Windows 上运行过**。Windows 目标只做了 clippy，`stickymd-win` 的新测试只编译、未执行。

Phase 8 任务原文规定，只有真实验证表明 winit 的 `ThemeChanged` 在 Windows 11 上不可用，才允许极薄的 Windows 回退，并要求写本报告。
2026-12-23 的 Windows 实机检查满足了这个条件。

## 重现

Windows 11（实测版本 10.0.26300，提交 `bf94e9a`）：主题设为 System，在“设置 > 个性化 > 颜色 > 自定义”里只切换“应用模式”。
窗口显示中与在托盘中都停在上一次的颜色；整体切换深浅色正常。

## 根因

| 说法 | 依据 | 状态 |
| --- | --- | --- |
| winit 收到 `WM_SETTINGCHANGE` 时调用 uxtheme 的 `ShouldAppsUseDarkMode`（序号 132），与缓存相同就不发 `ThemeChanged` | winit 0.30.13 源码 | 读代码确认 |
| 该函数在 Windows 11 上可能仍返回旧值，后一条消息才读到新值 | 上游 [winit#4161](https://github.com/rust-windowing/winit/issues/4161) 现象相同；[winit#4453](https://github.com/rust-windowing/winit/pull/4453) 与 [tao#1165](https://github.com/tauri-apps/tao/pull/1165) 因此改读注册表值 | 上游佐证，本机未直接测量 |
| `window.theme()` 返回同一份缓存，所以从 Light 切到 System 也可能取到旧值 | winit 0.30.13 源码 | 读代码确认，未实测到 |
| `with_msg_hook` 收不到发送（而非投递）的 `WM_SETTINGCHANGE` | 钩子只处理 `PeekMessageW` 取回的消息；发送的消息直接进窗口过程 | 读代码与 Windows 文档，未实测 |

修复不依赖 uxtheme 为何返回旧值，只依赖两点：每次切换窗口都会收到 `WM_SETTINGCHANGE`；处理时系统已经给出新颜色。
第二点没有文档保证。若 Windows 检查仍慢一拍，下一步是另外订阅 `UISettings.ColorValuesChanged`，即微软示例所用的事件。

## 方案比较

| 方案 | 结论 |
| --- | --- |
| 升级 winit | 修复只在 0.31 的 beta 里，稳定版最高 0.30.13，`v0.30.x` 分支没有。不采用 |
| 先刷新 uxtheme 的缓存再问（序号 104） | 又多一个未公开接口，是否有效也未证实。不采用 |
| 读注册表 `AppsUseLightTheme` | 最轻，也是上游的做法。但治理检查 `verify_phase8_shell_artifacts` 禁止启用 `Win32_System_Registry`，放宽它要 USER 决定。本次不采用，也没有改这条检查 |
| 读 `UISettings` 的前景色 | **采用。** 这是[微软文档](https://learn.microsoft.com/windows/apps/desktop/modernize/ui/apply-windows-themes)给 Win32 程序的做法；不碰注册表，不加新依赖，只多开 `windows` crate 的两个 feature |

所选方案的代价：

- 主题由前景色的亮度推得，不是直接读取开关。
- 每次读取都激活一次 WinRT 对象，对启动时间与内存的影响**未测量**。

## 实现

- `apps/stickymd-win/src/platform/windows/native_message.rs`：给主窗口装一个子类过程，收到 `WM_SETTINGCHANGE` 就投递
  `HostSignal::SystemThemeChanged`，消息照常交给 winit。同一个子类也接收显示器变化与唤醒消息
  （[phase-08](../acceptance-cases/phase-08.md#2026-12-24-display-change-and-resume-messages)）。
- `apps/stickymd-win/src/platform/windows/system_theme.rs`：
  - `read()` 读前景色。高对比度开启或读不到时返回 `None`，共享壳改用 winit 的答案，所以高对比度下的行为与修复前相同。
    修复前究竟显示哪种颜色并不清楚：winit 查询高对比度时 `cbSize` 传 0，不合微软文档，Windows 可能拒绝这次查询。
- 共享壳：新增 `Host::system_theme`，默认 `None`，macOS 不变。启动、`ThemeChanged`、宿主信号、选择 System 四处都先问宿主。值没变就不重排也不重绘。
- 窗口边缘的明暗由 winit 按它自己的答案设置，所以宿主每次读到主题后都重设一次。无窗口的测试覆盖不到这一步。

## 对规格的影响

无。锁定的 winit 带上上游修复之后，可以删除 `system_theme.rs` 与 `Host::system_theme`；子类要为显示器消息保留。

## 未验证

修复在真实 Windows 上的效果、窗口边缘的颜色、高对比度切换、启动时间与内存。检查单在
[phase-08](../acceptance-cases/phase-08.md#2026-12-24-app-mode-only-theme-change)。

## Resolution（2026-12-24）：Windows 已测

以下是 Windows 会话的报告，本仓库的会话没有看原始数据；被测的是 `7a728a5` 的本地 Release 构建，对照 `82718d5`，不是 exact candidate。
环境为 Windows 11 10.0.26300.10251，单屏 2560×1440，96 DPI。逐项结果在
[phase-08](../acceptance-cases/phase-08.md#2026-12-24-app-mode-only-theme-change)。对照上文：

- **`stickymd-win` 的新测试**：在该机器与 Windows CI（run `51430923997`）上都是 5 项通过。
- **修复的效果**：只改应用模式时，窗口显示中与在托盘都立即跟随；对照版本 4/4 慢一拍。由此推断，在该系统版本上处理
  `WM_SETTINGCHANGE` 时 `UISettings` 已给出新颜色；这仍没有文档保证。目前不需要 `ColorValuesChanged`。
- **窗口边缘**：固定 Light 时不变，明暗属性始终正确；对照版本有几步会翻错。
- **高对比度**：两个版本取样颜色相同。开启“高对比黑色”后都是普通浅色，这就是修复前的行为。关闭后仍为浅色，因为 Windows 在开启时把
  `AppsUseLightTheme` 改成了 1。
- **启动时间与内存**（中位数，括号内为对照）：启动到窗口可见 404.7 ms（408.8）；空便签 Source 的 private bytes，微软拼音 7.40 MiB（7.29），
  微信输入法 13.86 MiB（13.63）。没有约定阈值，不下结论。

仍未验证：其他 Windows 版本、显示器与 DPI；经设置页面切换对比度；用托盘菜单显示窗口。P08-M07、P08-D016 与 P08-D121 保持 `NOT TESTED`，
原因写在 phase-08。
