# <img src="assets/brand/lattide.svg" width="36" height="36" alt=""> Lattide

**Lattide 是 Windows 11 x64 上的滚动平铺窗口管理器。** 新窗口向右展开，已有列宽保持不变。焦点移动时，视口跟着滚动。资源管理器、任务栏和 Windows 虚拟桌面照常使用。

*A customizable Windows desktop with scrollable tiling, focus-aware effects, and composable panels.*

**[下载 0.2.0-rc.1 候选版](https://github.com/ybakiame/Lattide/releases/tag/v0.2.0-rc.1)** · [变更和已知限制](CHANGELOG.md)

[从源码构建](#从源码构建) · [快捷键与命令](docs/usage.md) · [操作与配置](docs/configuration.md) · [组件与扩展](#组件与扩展) · [退出和恢复](#退出和恢复)

## 在 Windows 11 x64 试用

在[发布页](https://github.com/ybakiame/Lattide/releases/tag/v0.2.0-rc.1)选择一种方式，下载对应的 `.sha256` 文件并[核对摘要](CHANGELOG.md)。两个包都未签名。已有管理器在运行时，请先[正常退出](#退出和恢复)。

| 方式 | 如何开始 |
| --- | --- |
| [按用户安装 EXE](https://github.com/ybakiame/Lattide/releases/download/v0.2.0-rc.1/Lattide-0.2.0-rc.1-windows-x64-setup.exe) | 默认安装到 `%LOCALAPPDATA%\Programs\Lattide`。在开始菜单打开「Lattide 演示」。可从 Windows「已安装的应用」卸载，保留用户配置 |
| [免安装 ZIP](https://github.com/ybakiame/Lattide/releases/download/v0.2.0-rc.1/Lattide-0.2.0-rc.1-windows-x64.zip) | 完整解压到新目录，再按下方命令运行演示。适合试用及保留多版程序 |

两种方式使用相同的五个程序，请保持它们在同一目录。不要将 ZIP 解压到安装器管理的目录。

| 程序 | 用途 |
| --- | --- |
| `lattide.exe` | 管理窗口、绘制顶栏和列标签，负责退出恢复 |
| `lattidectl.exe` | 查询布局、控制管理器、发布本地状态 |
| `lattide-settings.exe` | 设置、概览、启动器、控制中心和组件工作台 |
| `lattide-ext.exe` | 检查、编译和打包扩展 |
| `lattide-tsx.exe` | 在独立进程中运行 TSX 扩展 |

在程序目录打开 PowerShell。**建议先运行演示**，它只管理主屏上的三个示例窗口，与日常模式共用配置和全局快捷键。

```powershell
.\lattide.exe demo
```

1. 按 `Ctrl+Alt+H` 或 `Ctrl+Alt+L` 左右移动焦点，观察视口如何跟随。
2. 聚焦最左列，按 `Ctrl+Alt+,` 合入右侧窗口，再按 `Ctrl+Alt+T` 切换为标签列。用 `Ctrl+Alt+J` 或 `Ctrl+Alt+K` 选择同列窗口。
3. 按 `Ctrl+Alt+O` 打开概览，搜索并切换到另一个窗口。快捷键被占用时按 `Ctrl+Alt+/` 查看实际注册的组合键。
4. 按 `Ctrl+Alt+Q` 退出演示。准备接管日常窗口时，双击 `lattide.exe` 或运行 `.\lattide.exe run`。

两种方式默认共用 Windows 用户目录中的配置和运行记录。首次运行会从[内置模板](lattide.toml)创建 `%APPDATA%\Lattide\lattide.toml`。设置和手写配置使用同一份文件，可用 `LATTIDE_CONFIG` 指定其他完整路径。

## 键盘和状态栏

| 想做什么 | 从这里开始 |
| --- | --- |
| 排列窗口 | 按住 `Ctrl` 拖动标题栏到另一个窗口上，松手后上下堆叠。再加按 `Shift` 合为标签列。[完整快捷键表](docs/usage.md#默认快捷键) |
| 管理常用应用 | 用 `Ctrl+Alt+P` 打开设置，在「规则 → 自动编组」让编辑器和终端自动合列。[规则与编组](docs/configuration.md#自动编组) |
| 调整外观 | 在「桌面 → 主题」预览配色、风格与密度，保存后生效。默认海盐蓝、柔和风格、紧凑密度。[主题与动效](docs/configuration.md#主题与动效) |
| 编排顶栏 | 点击三帆图标打开启动器。在「状态栏 → 组件库」添加音量等组件，再到「编排」拖动排序。[顶栏与面板](docs/configuration.md#状态栏组件) · [音量和设备](docs/system-services.md) |
| 分享桌面 | 在「桌面 → 预设」导出外观和布局。扩展包单独提供，新增实例需要另行授权。[导入与补齐](docs/configuration.md#桌面预设) |

## 多显示器

每块扩展显示器有独立的 1–9 号工作区和顶栏，各屏共用一份配置。用 `Ctrl+Alt+Home` / `End` 切换屏幕，加按 `Shift` 移动前台托管窗口。断开副屏后，在主屏同编号工作区找回窗口。[跨屏移动与重连](docs/usage.md#多显示器)

## 命令

管理器运行时，在程序目录用 `.\lattidectl.exe status` 查看状态，`.\lattidectl.exe watch --all --once` 读取所有屏幕的布局。可用 `.\lattide.exe settings` 单独打开设置。[命令表](docs/usage.md#命令) · [布局快照格式](docs/architecture.md#布局快照)

## 窗口兼容性

Lattide 主要管理可见、可调整大小且带标题栏的普通顶层窗口。置顶、全屏、自绘标题栏和特殊 GPU 窗口可能有不同表现。[接管条件](docs/usage.md#窗口兼容性) · [应用兼容设置](docs/configuration.md#拖动与应用兼容)

## 退出和恢复

按 `Ctrl+Alt+Q`、运行 `.\lattidectl.exe quit`，或在设置中选择「退出 Lattide」并确认。管理器会尝试恢复窗口原来的位置和样式。只关闭设置窗口时，管理器会继续运行。

**正常重启**　在同一次 Windows 登录中，正常退出后用同一路径的配置重新启动，仍然打开且身份匹配的窗口可以回到原来的工作区。[重启恢复机制](docs/architecture.md#正常重启时的布局恢复)

管理器保留列和行的顺序、宽度、堆叠比例、当前标签、视口、铺满状态、浮动位置和最小化窗口的归属。启动时尊重当前前台窗口。新窗口或已更改工作区规则的窗口按当前规则安排。已关闭的应用不会自动启动。演示和 `run --pid` 不读写日用布局。

布局快照位于 `%LOCALAPPDATA%\Lattide\layouts`，按配置路径、登录会话、显示器和 Windows 虚拟桌面区分，不保存窗口标题和应用内容。每个桌面的快照使用一次。需要放弃上次布局时，可在管理器退出后移走对应的布局文件。请保留独立的 `recovery-v1` 故障恢复目录。

如果管理器意外退出，先等待守护进程恢复窗口。若仍有窗口留在屏幕外，确认管理器已退出，在程序目录的 PowerShell 中运行以下命令。

```powershell
Start-Process .\lattide.exe -ArgumentList recover -NoNewWindow -Wait -PassThru
```

恢复时会核对窗口标记、进程号和进程创建时间。目标无响应、权限受限或应用拒绝定位时可能无法恢复。若输出中 `pending` 大于零，请保留 `%LOCALAPPDATA%\Lattide\recovery-v1` 中的记录，以便重试。下次启动桌面管理时也会检查这些记录。

## 升级与回退

1. 保存设置和工作台草稿，正常退出管理器并关闭独立面板。保留旧安装包或旧版解压目录，另行备份配置文件和同目录的 `extensions`（如有）。桌面预设只带部分设置，不能替代备份。
2. 安装版运行新安装器覆盖更新，免安装版解压至新目录。用 `.\lattidectl.exe --version` 核对版本，按[配置检查](docs/usage.md#启动与检查)确认配置可读后再启动。自定义配置需继续使用原来的 `LATTIDE_CONFIG`。
3. 如需回退，先退出新版，另存新版所做的更改，再恢复配套的旧配置、扩展目录和程序。安装版可先卸载，再安装保留的版本。保留故障恢复记录。不同版本的配置字段与布局快照可能不兼容。

## 组件与扩展

可以用[可视化编辑器](docs/widgets.md)创建小组件，或通过 `.\lattide.exe studio` 编写多文件 TSX 扩展。**隔离预览会执行代码，宿主以当前用户身份运行。** 只预览和授权来自可信来源的工程。离线审核索引不会验证作者身份。

- [导入与更新扩展](docs/tsx.md#导入一个组件) · [浏览本地版本](docs/tsx.md#浏览本地版本) · [发布本地数据](docs/widget-feeds.md)
- [扩展开发指南](docs/tsx.md#在工作台编写组件) · [API 类型声明](docs/widgets/lattide.d.ts) · [命令行工具与打包](tools/extension/README.md)
- [潮汐计数](docs/widgets/pulse) · [听见](tools/extension/examples/now-playing) · [控制中心](tools/extension/examples/control-center) · [系统负载](tools/extension/examples/system-monitor) · [设备速览](tools/extension/examples/device-panel)

## 从源码构建

在配有 Rust stable、MSVC 工具链及 Windows SDK 的 Windows 上，从仓库根目录运行 `cargo build --workspace --release --locked`。五个程序位于 `target\release`。

[构建、验证与发布](docs/development.md) · [产品定位](docs/product.md) · [架构](docs/architecture.md) · [设置设计](docs/DESIGN.md) · [品牌图标](assets/brand/)

## 许可

[Apache-2.0](LICENSE) · [nsh-ui 与图标声明](vendor/nsh-ui/NOTICE) · [JavaScript 运行时声明](docs/widgets/licenses.md)
