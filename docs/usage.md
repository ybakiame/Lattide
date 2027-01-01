# 窗口操作与命令

[首次运行](../README.md#在-windows-11-x64-试用) · [调整设置](configuration.md) · [多显示器](#多显示器) · [命令](#命令) · [退出和恢复](../README.md#退出和恢复)

## 默认快捷键

以下是默认组合，都先按住 **Ctrl + Alt**。快捷键总览显示实际生效的键位，注册失败的项目显示“未注册”。数字键冲突时尝试对应 F1–F9，R 冲突时尝试 W，C 冲突时尝试 F10，M 冲突时尝试 F11。PageUp、PageDown 冲突时分别尝试 `[` 和 `]`。B、U、F、T、O 被占用时尝试额外按住 Shift。自定义组合只尝试设置的键位。退出键被占用则停止启动。

| 键 | 操作 |
| --- | --- |
| H / L | 聚焦左列或右列 |
| Home / End | 聚焦上一屏或下一屏 |
| Shift + Home / End | 移动前台窗口到上一屏或下一屏 |
| PageUp / PageDown | 向左或向右翻一页，聚焦目标页首列的第一个窗口 |
| K / J | 在列内向上或向下聚焦 |
| Shift + H / L | 向左或向右移动整列，只有一列时靠左或靠右 |
| Shift + K / J | 在列内交换窗口 |
| 逗号 / 句号 | 吸收右列第一个窗口 / 将当前窗口拆到右侧新列 |
| R | 按预设顺序轮换列宽，默认 33%、50%、67%、100% |
| B | 在当前与上一个工作区之间切换 |
| U | 返回上一个平铺窗口，可以跨工作区 |
| F | 在当前工作区的浮动层与平铺层之间切换焦点 |
| T | 切换当前列的上下堆叠与标签模式 |
| O | 打开窗口概览，按标题或工作区名搜索，↑ ↓ 选择，Enter 跳转 |
| M | 铺满当前窗口，再按恢复，保留状态栏、任务栏及配置的四周间距 |
| 1–9 | 切换工作区 |
| Shift + 1–9 | 把当前窗口移到目标工作区并跟随 |
| 空格 | 切换当前窗口的临时浮动状态 |
| 斜杠 / | 快捷键总览 |
| Enter / C | 打开应用启动器 / 控制中心 |
| P / Q | 打开设置 / 退出并恢复窗口 |

[修改快捷键](configuration.md#修改快捷键和退出)时可以单独保存组合键。若退出键冲突导致无法启动，运行 `.\lattide.exe shortcuts` 修改该键。

## 排列和查找窗口

拖动平铺窗口的应用标题栏可以换位。按住 **Ctrl** 拖到另一个窗口上，看到高亮后松开鼠标即可上下堆叠。加按 **Shift** 则合成标签列。先松开 Ctrl 再松开鼠标可取消合并。

在「设置 → 布局 → 列宽」中添加、编辑或调整档位顺序，保存后控制中心和 **Ctrl+Alt+R** 共用这份列表。控制中心高亮当前列宽，点选百分比即可连续试调。

点击顶栏的三帆图标打开启动器，点击工作区编号切换，右键打开设置。点击时钟查看日历。控制中心显示当前工作区和窗口数，可切换工作区、点选平铺列宽或为本次运行暂停全部工作区的窗口效果。要调节系统默认输出音量，可在「设置 → 状态栏」中把「音量」放到顶栏。鼠标悬停在音量组件或面板的音量调节区时，滚轮默认每格调节 5 个百分点，可在「编排 → 音量」修改。

点击顶栏的窗口标题，按 ↑ ↓ 在当前工作区选窗，按 Enter 切换。开启「弹窗标题栏」后，点击「左」或「右」将列表固定在对应侧边，切换工作区时列表跟随更新。点击「中」改为居中弹窗。按 **Ctrl+Alt+O** 打开跨屏、跨工作区概览。多个屏幕同时在线时，可以搜索「主屏」或「屏幕 2」。顶栏窗口列表和固定侧栏只跟随所属屏幕。「设置 → 状态栏 → 编排 → 窗口标题 → 点击窗口标题」可以更改标题的默认操作。

在「设置 → 规则 → 自动编组」选择至少两个程序，或在概览、窗口列表和固定侧栏中点击「管理」。保存后，同一工作区打开第二个成员时自动合列。默认使用「标签页」，要同时看到所有窗口内容可改用「堆叠」。保存编组不会启动应用。

列表可以按「布局」「程序」「编组」「标题」查看，搜索支持窗口标题、程序文件名和编组名。切换列表顺序不会移动窗口。多窗口匹配和工作区范围见[自动编组](configuration.md#自动编组)。

「设置 → 桌面 → 面板」可以统一调整日历、音量、窗口列表和固定侧栏的宽度、间距与主题色顶线。顶栏的组件弹窗和窗口列表默认隐藏标题栏，失焦时收起。需要图钉和关闭按钮时可开启「弹窗标题栏」。侧栏始终保留操作栏。预览中的音量控件使用模拟值，可放心试调。

## 编排顶栏

**组件库**　在「设置 → 状态栏 → 组件库」中搜索名称或功能。内置组件和自己的组件可以一起编排。「添加」把未放置的组件加入右区，「定位」选中已有组件，保留原来的顺序。

在「设置 → 状态栏 → 编排」中拖动组件，调整位置或移入「已隐藏」。点击组件或用 Tab 聚焦后按 Enter / 空格，打开设置弹窗。右键或按 Shift+F10，可快速移动组件或打开编辑器。所有组件都能调两侧间距。内置组件可改文字色、背景色、圆角和各自的功能选项。自定义组件由作者决定外观，只有作者[公开的参数](widgets.md#组件设置)会出现在「组件设置」。点击「保存」后应用到桌面。

- [内置组件与标题点击动作](configuration.md#状态栏组件) · [音量合成器](system-services.md#顶栏音量) · [接入本地构建状态](configuration.md#本地构建状态)
- [编辑普通小组件](widgets.md) · [导入扩展包](tsx.md#导入一个组件) · [分享桌面预设](configuration.md#桌面预设)

## 多显示器

完整桌面模式为每块屏幕提供独立的 1–9 号工作区。新窗口按所在屏幕接管，在副屏点击工作区只切换副屏。各屏共享同一套配置，顶栏、列标签和面板按各自的显示缩放定位。前台全屏应用只让所在屏幕的顶栏和列标签暂时隐藏。

快捷键、`lattidectl` 的工作区命令及默认布局订阅跟随前台窗口所在屏幕。没有可定位的前台窗口时沿用最近的活动屏，启动时默认为主屏。演示和 `run --pid` 限于主屏。

按 **Ctrl+Alt+Home / End** 聚焦上一屏或下一屏。加按 **Shift** 将前台托管窗口移入目标屏当前工作区。也可直接拖动应用标题栏，窗口大部分进入另一屏后松手。标签列只移走选中的窗口。平铺窗口保留列宽比例，临时浮窗按目标屏可用区域调整。两屏都保留当前工作区编号。

命令行使用 `lattidectl focus-display prev`、`lattidectl focus-display next`，把 `focus-display` 换成 `move-display` 可移动前台窗口。顺序与 `lattide displays` 一致，主屏在前，其余按横坐标、纵坐标排列，首尾循环。只有一屏时返回 `unchanged`。

也可以将 `prev` 或 `next` 换成 `lattide displays` 返回的 16 位十六进制设备 ID。指定当前屏幕返回 `unchanged`，设备离线或显示配置正在变化时返回 `rejected`。重新枚举后再操作。

```powershell
$layout = .\lattidectl.exe watch --all --once | ConvertFrom-Json
$layout.displays | Select-Object display, primary, workspace
$other = $layout.displays | Where-Object display -ne $layout.active | Select-Object -First 1
if ($other) { .\lattidectl.exe focus-display $other.display --result }
```

断开屏幕时，Lattide 将该屏的窗口临时并入主屏上编号相同的工作区。比如副屏工作区 2 的窗口要到主屏工作区 2 查看。同一次运行中重新接回相同设备，窗口会回到原屏。期间已移到别的工作区或手动移到其他屏幕的窗口留在新位置。若在断开期间正常退出，下次启动按退出时的布局恢复。

`displays` 返回的 `bounds` 和 `work` 均为虚拟屏幕中的物理像素，顺序是左、上、宽、高。原点可为负数。DPI 96 和 288 分别对应 100% 和 300% 缩放。

## 窗口兼容性

仅接管可见、可调整大小且带标题栏的普通顶层窗口。常规发现会跳过置顶、最小化、最大化、无响应、工具、从属及无法写入恢复标记的窗口。重启时，之前已接管且身份仍匹配的最小化窗口可以保留原工作区。应用最小尺寸、独立绘制的非客户区和特殊 GPU 表面可能影响效果。多屏边界上的部分可见列可能延伸到相邻屏幕。

设置使用自绘标题栏。第三方应用保留自己的标题栏。目标已有分层样式时保留其 Alpha。边框原值读不到时使用独立空心描边。磨砂优先在自有窗口动态调用 User32 合成接口，失败时尝试 DWM 背板。系统版本、透明效果策略、远程会话和显卡驱动可能导致纯色或禁用。

参见[拖动与应用兼容](configuration.md#拖动与应用兼容)，了解标题栏兼容模式、全屏和窗口重建。

## 命令

在程序目录打开 PowerShell。表中省略 `.\` 前缀。`lattide.exe` 启动管理器或面板，也可离线校验配置。`lattidectl.exe` 通过本地 IPC 查询和控制管理器。管理器未运行时，控制和查询命令返回非零退出码。帮助、版本和本地状态发布可以离线使用。

### 启动与检查

| 命令 | 用途 |
| --- | --- |
| `lattide.exe run` | 接管各显示器上的合格窗口。直接双击管理器效果相同 |
| `lattide.exe run --pid 1234` | 只管理主屏上指定进程的合格窗口，进程退出后结束。把 1234 换成目标 PID |
| `lattide.exe demo` | 只接管主屏上的三个演示窗口 |
| `lattide.exe --version` / `lattidectl.exe --version` | 查看各自的构建版本 |
| `lattide.exe recover` | 管理器关闭后按持久化记录恢复窗口 |
| `lattide.exe check` | 创建缺失的配置并校验，显示路径和规则数量 |
| `lattide.exe defaults` | 输出内置 TOML |
| `lattide.exe displays` | 只读列出每屏 ID、主屏标记、物理范围、可用区域和 DPI，输出 JSON |
| `lattide.exe launcher` | 搜索用户和公共开始菜单中的 .lnk 快捷方式 |
| `lattide.exe center` | 打开控制中心，操作运行中的管理器 |
| `lattide.exe shortcuts` | 显示可编辑的快捷键总览，管理器未启动时显示配置值 |
| `lattide.exe studio` | 打开独立组件工作台，从示例开始编写 TSX |
| `lattide.exe settings` | 打开设置，可独立使用 |
| `lattide.exe overview` | 跨屏搜索当前 Windows 虚拟桌面的各工作区窗口并跳转 |

`lattide.exe` 使用 Windows 图形子系统。脚本中需要等待检查结束并读取退出码时，使用 `Start-Process`。

```powershell
$check = Start-Process .\lattide.exe -ArgumentList check -NoNewWindow -Wait -PassThru
if ($check.ExitCode -ne 0) { throw "配置检查失败" }
```

### 控制运行中的管理器

在程序目录的 PowerShell 中，以下命令依次查询状态、切换到第 2 个工作区、读取一次布局快照。

```powershell
.\lattidectl.exe status
.\lattidectl.exe workspace 2
.\lattidectl.exe watch --once
```

| 命令 | 用途 |
| --- | --- |
| `lattidectl.exe watch` | 输出活动屏初始布局及后续变更，每行一个 JSON 对象。加 `--all` 包含所有屏幕，`--once` 只读一次 |
| `lattidectl.exe status` | 输出 JSON，包含当前工作区、特效暂停状态、配置警告和焦点窗口效果 |
| `lattidectl.exe workspace 2` | 切换工作区，编号为 1 至 9 |
| `lattidectl.exe width` | 循环切换列宽预设 |
| `lattidectl.exe toggle-effects` | 暂停或恢复窗口特效 |
| `lattidectl.exe overview` | 由管理器打开概览。也支持 `launcher`、`center`、`settings` 和 `shortcuts` |
| `lattidectl.exe quit` | 请求管理器正常退出并恢复窗口 |
| `lattidectl.exe focus-display next` | [跨屏聚焦](#多显示器)，可改用 `prev` 或设备 ID |
| `lattidectl.exe move-display next` | 移动前台托管窗口，目标写法同上 |

给工作区、跨屏、列宽、特效或打开面板的命令加 `--result` 可查看 JSON 回执，例如 `lattidectl workspace 2 --result`。`applied` 表示管理器已执行，`unchanged` 表示无需切换，`accepted` 表示已请求打开面板或切换焦点，尚未确认前台窗口，`rejected` 表示操作被拒绝。拒绝或超时返回非零退出码。

### 发布本地状态

把「构建状态」从已隐藏移到顶栏并保存。构建开始时运行 `lattidectl build running`，结束时运行 `lattidectl build success` 或 `lattidectl build failed`。默认 60 秒后标为过期。`lattidectl status` 的 `build` 字段显示当前状态，`build_host` 显示来源、协议版本、更新时间和重试次数。可用 `build_source` 限定来源或关闭读取。[接入构建脚本与诊断](configuration.md#本地构建状态)

运行 `lattidectl.exe widget publish local.sync 完成` 可向组件发布状态，`lattidectl.exe widget clear local.sync` 清除状态。组件读取前需[授权来源](widget-feeds.md#来源与授权)。

### 验证桌面行为

先正常退出日用管理器。以下命令会创建测试窗口，请在可交互的桌面上逐项执行。更多检查见[构建与验证](development.md)。

| 命令 | 用途 |
| --- | --- |
| `lattide.exe verify` | 自动创建、检测并关闭测试窗口。测试期间保持屏幕解锁并让测试窗口可见 |
| `lattide.exe verify --layout` | 使用三个临时窗口检查最小化还原、翻页、堆叠、工作区和退出恢复，无需读取屏幕像素 |
| `lattide.exe verify --restart` | 使用五个临时窗口和独立快照检查管理器重建、工作区、标签组、浮动和最小化恢复，以及连续选择时的焦点 |
| `lattide.exe verify --recovery` | 使用临时窗口模拟管理进程单独中断、与守护进程同时中断，检查位置和样式恢复 |
| `lattide.exe verify --displays` | 在至少两块扩展显示器上创建临时窗口和顶栏，验证独立切区、跨屏移动、全屏时的顶栏显隐、弹窗定位、重启恢复和模拟拔插、缩放重排、切主屏与唤醒 |
