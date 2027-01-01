# <img src="assets/brand/lattide.svg" width="36" height="36" alt=""> Lattide

**Lattide 是 Windows 原生滚动平铺引擎，默认采用海盐蓝配色、柔和视觉风格和紧凑界面密度。**

*A customizable Windows desktop with scrollable tiling, focus-aware effects, and composable panels.*

**Lattide = Lattice + Tide**

Lattice（格栅）代表窗口排列的秩序，Tide（潮汐）代表视口随焦点移动的节奏。新窗口依次向右展开，已有列宽保持不变。

你可以把终端和编辑器放在同一列，让编辑器聚焦时完全不透明，再把常看的信息放到顶栏。资源管理器和 Windows 任务栏照常使用。

[产品与主题](docs/product.md) · [操作与配置](docs/configuration.md) · [合成器与系统设备](docs/system-services.md) · [架构与扩展原则](docs/architecture.md) · [退出和恢复](#退出和恢复)

**v0.1 试用范围**　Windows 11 x64，每块扩展显示器拥有独立工作区和顶栏。已支持独立列标签、程序自动编组、可排序的窗口概览和顶栏左、中、右三区编排。关闭顶栏后平铺、列标签和快捷键仍可用。

在「设置 → 桌面 → 主题」预览桌面、切换配色、视觉风格与密度、调整设置文字大小，点击「保存」应用。拾色器支持输入或粘贴 `#RRGGBB` 或 `RRGGBB`。可以[查看变更、撤销或还原主题](docs/configuration.md#桌面预设)。「窗口动效」可独立开关，关闭后保留已设置的时长。切换主题同步更新状态栏、列标签、设置界面以及未手动覆盖的窗口描边色，同时保留布局、应用规则和自定义动画时长。

## 在 Windows 11 x64 试用

将 `lattide.exe`、`lattidectl.exe`、`lattide-settings.exe`、`lattide-ext.exe` 和 `lattide-tsx.exe` 放在同一目录。若管理器已在运行，先正常退出。从该目录的 PowerShell 启动演示。

```powershell
.\lattide.exe demo
```

演示只管理三个示例窗口，与正式运行共用配置和全局快捷键。以下步骤使用默认配置。

1. 按 `Ctrl+Alt+H` 或 `Ctrl+Alt+L` 左右移动焦点，观察视口如何跟随。
2. 聚焦最左列，按 `Ctrl+Alt+,` 合入右侧窗口，再按 `Ctrl+Alt+T` 切换为标签列。用 `Ctrl+Alt+J` 或 `Ctrl+Alt+K` 选择同列窗口。
3. 按 `Ctrl+Alt+O` 打开概览，搜索并切换到另一个窗口。快捷键被占用时按 `Ctrl+Alt+/` 查看实际注册的组合键。
4. 按 `Ctrl+Alt+Q` 退出演示。准备接管日常窗口时，双击 `lattide.exe` 或运行 `.\lattide.exe run`。同一退出键会恢复托管窗口的位置和可恢复的样式。

## 命令

`lattide` 启动管理器和独立面板，也能离线校验配置。`lattidectl` 通过本地 IPC 查询或控制运行中的管理器，这些命令在管理器未运行时返回非零退出码。`lattidectl build` 和 `lattidectl widget` 可以离线发布本地状态。需要独立打开设置、快捷键或启动器时可直接用 `lattide <面板>`；管理器运行中建议通过 `lattidectl <面板>` 统一调度。

在程序目录的 PowerShell 中，以下命令依次查询状态、切换到第 2 个工作区、读取一次布局快照。

```powershell
.\lattidectl.exe status
.\lattidectl.exe workspace 2
.\lattidectl.exe watch --once
```

| 命令 | 用途 |
| --- | --- |
| `lattide.exe launcher` | 搜索用户和公共开始菜单中的 .lnk 快捷方式 |
| `lattide.exe center` | 打开控制中心，操作运行中的管理器 |
| `lattide.exe shortcuts` | 显示可编辑的快捷键总览，管理器未启动时显示配置值 |
| `lattide.exe studio` | 打开独立组件工作台，从示例开始编写 TSX |
| `lattide.exe settings` | 打开设置，可独立使用 |
| `lattide.exe overview` | 跨屏搜索当前 Windows 虚拟桌面的各工作区窗口并跳转 |
| `lattidectl.exe widget publish local.sync 完成` | 向已授权的组件来源发布状态，用 `widget clear local.sync` 清除 |
| `lattidectl.exe watch` | 输出活动屏初始布局及后续变更，每行一个 JSON 对象。加 `--all` 包含所有屏幕，`--once` 只读一次 |
| `lattidectl.exe status` | 输出 JSON，包含当前工作区、特效暂停状态、配置警告和焦点窗口效果 |
| `lattidectl.exe workspace 2` | 切换工作区，编号为 1 至 9 |
| `lattidectl.exe width` | 循环切换列宽预设 |
| `lattidectl.exe toggle-effects` | 暂停或恢复窗口特效 |
| `lattidectl.exe overview` | 由管理器打开概览。也支持 `launcher`、`center`、`settings` 和 `shortcuts` |
| `lattidectl.exe quit` | 请求管理器正常退出并恢复窗口 |
| `lattide.exe recover` | 管理器关闭后按持久化记录恢复窗口 |
| `lattide.exe check` | 创建缺失的配置并校验，显示路径和规则数量 |
| `lattide.exe defaults` | 输出内置 TOML |
| `lattide.exe displays` | 只读列出每屏 ID、主屏标记、物理范围、可用区域和 DPI，输出 JSON |
| `lattide.exe verify --displays` | 在至少两块扩展显示器上创建临时窗口和顶栏，验证独立切区、跨屏移动、全屏时的顶栏显隐、弹窗定位、重启恢复和模拟拔插、缩放重排、切主屏与唤醒 |
| `lattide.exe verify --layout` | 使用三个临时窗口检查最小化还原、翻页、堆叠、工作区和退出恢复，无需读取屏幕像素 |
| `lattide.exe verify --restart` | 使用五个临时窗口和独立快照检查管理器重建、工作区、标签组、浮动和最小化恢复，以及连续选择时的焦点 |
| `lattide.exe verify --recovery` | 使用临时窗口模拟管理进程单独中断、与守护进程同时中断，检查位置和样式恢复 |
| `lattide.exe verify` | 自动创建、检测并关闭测试窗口。测试期间保持屏幕解锁并让测试窗口可见 |
| `lattide.exe run --pid 1234` | 只管理主屏上指定进程的合格窗口，进程退出后结束。把 1234 换成目标 PID |
| `lattide.exe run` | 接管各显示器上的合格窗口。直接双击管理器效果相同 |

给工作区、跨屏、列宽、特效或打开面板的命令加 `--result` 可查看 JSON 回执，例如 `lattidectl workspace 2 --result`。`applied` 表示管理器已执行，`unchanged` 表示无需切换，`accepted` 表示已请求打开面板或切换焦点，尚未确认前台窗口，`rejected` 表示操作被拒绝。拒绝或超时返回非零退出码。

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

## 键盘和状态栏

在「桌面设置 → 布局 → 列宽」中添加、编辑或调整档位顺序，保存后控制中心和 **Ctrl+Alt+R** 共用这份列表。控制中心高亮当前列宽，点选百分比即可连续试调。

点击顶栏的三帆图标打开启动器，点击工作区编号切换，右键打开设置。点击时钟查看日历。控制中心显示当前工作区和窗口数，可切换工作区、点选平铺列宽或为本次运行暂停全部工作区的窗口效果。要调节系统默认输出音量，可在「设置 → 状态栏」中把「音量」放到顶栏。鼠标悬停在音量组件或面板的音量调节区时，滚轮默认每格调节 5 个百分点，可在「编排 → 音量」修改。

点击顶栏的窗口标题，按 ↑ ↓ 在当前工作区选窗，按 Enter 切换。开启「弹窗标题栏」后，点击「左」或「右」将列表固定在对应侧边，切换工作区时列表跟随更新。点击「中」改为居中弹窗。按 **Ctrl+Alt+O** 打开跨屏、跨工作区概览。多个屏幕同时在线时，可以搜索「主屏」或「屏幕 2」。顶栏窗口列表和固定侧栏只跟随所属屏幕。「设置 → 状态栏 → 编排 → 窗口标题 → 点击窗口标题」可以更改标题的默认操作。

**自动编组**　在「设置 → 规则 → 自动编组」新增编组，可点选运行中的程序，也可手动输入未打开的 .exe 文件名。确认后点击设置底栏「保存」。也可以在概览、顶栏窗口列表或固定侧栏中点击「管理」。输入组名，按顺序选择至少两个程序，用箭头调整顺序，保存后默认使用「标签页」，效果与按 `Ctrl+Alt+T` 切到标签模式相同。只显示选中的窗口，标题跟随全局列标签设置。想同时看到所有窗口内容时，选择「堆叠」。只打开一个成员时照常布局。同一工作区出现第二个成员时自动合列，更新重开应用或重启 Lattide 后仍有效。保存编组不会启动应用。

列表可以按「布局」「程序」「编组」「标题」查看，搜索支持窗口标题、程序文件名和编组名。切换列表顺序不会移动窗口。多窗口匹配和工作区范围见[自动编组](docs/configuration.md#自动编组)。

「设置 → 桌面 → 面板」可以统一调整日历、音量、窗口列表和固定侧栏的宽度、间距与主题色顶线。顶栏的组件弹窗和窗口列表默认隐藏标题栏，失焦时收起。需要图钉和关闭按钮时可开启「弹窗标题栏」。侧栏始终保留操作栏。预览中的音量控件使用模拟值，可放心试调。

**组件库**　在「设置 → 状态栏 → 组件库」中搜索名称或功能。内置组件和自己的组件可以一起编排。「添加」把未放置的组件加入右区，「定位」选中已有组件，保留原来的顺序。

在「设置 → 状态栏 → 编排」中拖动组件，调整位置或移入「已隐藏」。点击组件或用 Tab 聚焦后按 Enter / 空格，打开设置弹窗。右键或按 Shift+F10，可快速移动组件或打开编辑器。所有组件都能调两侧间距。内置组件可改文字色、背景色、圆角和各自的功能选项。自定义组件由作者决定外观，只有作者[公开的参数](docs/widgets.md#组件设置)会出现在「组件设置」。点击「保存」后应用到桌面。

**分享桌面预设**　在「设置 → 桌面 → 预设」导出当前草稿，选择新文件名保存 TOML。在另一台电脑上点击「选择预设」，核对配色、面板、状态栏和布局变化后点击「应用到草稿」。可在继续编辑或保存前撤销。预设不会带走工作区名称、窗口记录、应用规则、文字缩放、扩展源码、实例参数和授权。

预览时只列出有变化或需要处理的项目。点击配色、界面、面板、间距、列宽与居中、工作区布局、列标签或状态栏，可分别选择是否导入。未选中的项目沿用当前草稿。

状态栏按扩展 ID 和完整内容摘要优先匹配本机实例。缺包或实例不足时，在「补齐扩展」点击「选择目录」，选择另行传来的 `.lattide` 包所在文件夹。核对[来源、审核状态和权限](docs/tsx.md#随桌面预设补齐扩展)，逐项点击「补齐」。同一版本的内容也可能不同，只有摘要一致的包可以补齐。

若有多个相同内容的实例，可对照名称、实例标识、当前位置和授权状态逐个指定目标。每个实例只能占一个位置。尚未全部匹配时，应用其他变化会保留整条本机状态栏，不添加新实例。普通本地组件不导出，接收方的本地组件保留在原区域。

保存前请保留所选目录和文件。保存后新增实例默认停用，需分别预览和授权。已有实例保留自己的参数和授权。

**自定义小组件**　打开「设置 → 状态栏 → 组件库」，从「新建」选择系统监控、计数器，或导入 [专注进度](docs/widgets/focus.toml)。在「编辑组件 → 面板」查看层级列表，点击条目编辑内容和样式，用「操作」调整顺序或添加子项。编排顶栏、弹窗和固定侧栏，给每个副本设置样式和交互，在「编辑组件 → 管理」中导出 TOML 分享。脚本由用户逐个启用，在独立进程中计算显示属性并响应事件。[编写自己的组件](docs/widgets.md) · [发布本地数据](docs/widget-feeds.md)

**使用别人分享的组件**　在「设置 → 状态栏 → 组件库」点击「导入组件」，选择 `.lattide` 包或[潮汐计数的清单](docs/widgets/pulse/manifest.toml)，核对来源和权限后点击「隔离预览」。在弹窗里点「完成一次」，再切到侧栏查看计数。满意后授权并保存。回到「编排」点击它，就能调整强调色、圆角、每日目标、时钟和侧栏图标。每个副本分别保存，调整这些参数会保留授权。只对可信来源运行预览和授权。

**外部编辑器开发**　使用 [lattide-ext](tools/extension/README.md) 创建目录工程。用 `compile` 获取编译结果和诊断，用 `render` 查看三个视图的模拟首帧，用 `pack` 分享 `.lattide` 源码包。

**自己编写组件**　选择「组件库 → 新建 → 潮汐计数 · 扩展工程」，保存后打开工作台。在左侧切换文件或设置权限，在中间编辑代码，在右侧预览或查阅 API。参见 [扩展开发指南](docs/tsx.md) 和 [Widget API 声明](docs/widgets/lattide.d.ts)。

**本地构建状态**　把「构建状态」从已隐藏移到顶栏并保存。构建开始时运行 `lattidectl build running`，结束时运行 `lattidectl build success` 或 `lattidectl build failed`。默认 60 秒后标为过期。`lattidectl status` 的 `build` 字段显示当前状态，`build_host` 显示来源、协议版本、更新时间和重试次数。可用 `build_source` 限定来源或关闭读取。[接入构建脚本与诊断](docs/configuration.md#本地构建状态)

拖动平铺窗口的应用标题栏可以换位。按住 **Ctrl** 拖到另一个窗口上，看到高亮后松开鼠标即可上下堆叠。加按 **Shift** 则合成标签列。先松开 Ctrl 再松开鼠标可取消合并。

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

在「规则」中查看所有应用规则和分组，点击「编辑」调整匹配条件、布局和窗口效果。按 Esc 放弃本次编辑，点击「确认」将改动放入设置草稿。

按 **Ctrl+Alt+P** 打开设置，在「布局」「窗口」「规则」「状态栏」「桌面」之间切换时会保留草稿。点击底部「保存」后生效。手写配置使用 `%APPDATA%\Lattide\lattide.toml`。首次运行会从[内置模板](lattide.toml)创建文件。详见[布局、应用规则和配置示例](docs/configuration.md)。

## 窗口兼容性

仅接管可见、可调整大小且带标题栏的普通顶层窗口。常规发现会跳过置顶、最小化、最大化、无响应、工具、从属及无法写入恢复标记的窗口。重启时，之前已接管且身份仍匹配的最小化窗口可以保留原工作区。应用最小尺寸、独立绘制的非客户区和特殊 GPU 表面可能影响效果。多屏边界上的部分可见列可能延伸到相邻屏幕。

设置使用自绘标题栏。第三方应用保留自己的标题栏。目标已有分层样式时保留其 Alpha。边框原值读不到时使用独立空心描边。磨砂优先在自有窗口动态调用 User32 合成接口，失败时尝试 DWM 背板。系统版本、透明效果策略、远程会话和显卡驱动可能导致纯色或禁用。

## 退出和恢复

按 `Ctrl+Alt+Q` 或在设置侧栏底部或窄窗导航菜单中点击「退出 Lattide」并确认，管理器会尝试恢复窗口原来的位置和样式。直接关闭设置窗口会让管理器继续运行。

**正常重启与更新**　使用 `Ctrl+Alt+Q`、设置中的退出按钮或 `lattidectl.exe quit` 正常退出后，等待管理器退出再更新程序。同一次 Windows 登录中使用同一路径的配置重新启动，仍然打开的窗口会自动回到原来的 Lattide 工作区。首次使用此功能需要先用支持保存的版本正常退出一次。

管理器保留列和行的顺序、宽度、堆叠比例、当前标签、视口、铺满状态、浮动位置和最小化窗口的归属。启动时尊重当前前台窗口。新窗口或已更改工作区规则的窗口按当前规则安排。已关闭的应用不会自动启动。演示和 `run --pid` 不读写日用布局。

布局快照位于 `%LOCALAPPDATA%\Lattide\layouts`，按配置路径、登录会话、显示器和 Windows 虚拟桌面区分，不保存窗口标题和应用内容。每个桌面的快照使用一次。需要放弃上次布局时，可在管理器退出后移走对应的布局文件。请保留独立的 `recovery-v1` 故障恢复目录。

如果管理器意外退出，先等待守护进程恢复窗口。若仍有窗口留在屏幕外，确认管理器已退出，在程序目录的 PowerShell 中运行以下命令。

```powershell
Start-Process .\lattide.exe -ArgumentList recover -NoNewWindow -Wait -PassThru
```

恢复时会核对窗口标记、进程号和进程创建时间。目标无响应、权限受限或应用拒绝定位时可能无法恢复。若输出中 `pending` 大于零，请保留 `%LOCALAPPDATA%\Lattide\recovery-v1` 中的记录，以便重试。下次启动桌面管理时也会检查这些记录。

桌面模式每五分钟将本地资源计数写入 `%LOCALAPPDATA%\Lattide\health.csv`，其中不包含窗口标题。

在源码目录用 PowerShell 7 运行 `./tools/watch-resume.ps1`，可在解锁、唤醒或显示设置变化后等待 5 秒，检查多屏布局是否与系统显示器一致（`LayoutReady`）、主屏有无变化（`PrimaryChanged`），以及可见顶栏是否重复、越界或缩放不符（`BarErrors`）。全屏应用可以隐藏所在屏幕的顶栏。脚本不触发锁屏、休眠或显示设置变化。

用 `./tools/watch-resources.ps1 | Export-Csv resources.csv -NoTypeInformation` 采样后，运行 `./tools/resource-report.ps1 -Resources resources.csv` 按分辨率、DPI、窗口、可见顶栏和扩展宿主数量比较资源变化。报告中的 `HealthWindows` 取自最近的健康记录，`LayoutWindows` 是采样时当前虚拟桌面的跨屏窗口总数。两个采样脚本默认观察 8 小时，支持 `-Seconds` 指定时长，若安装在其他目录可用 `-Bin` 指定程序目录。

## 从源码构建

设置程序使用 `nsh 0.11.0` 与仓库内置快照 `vendor/nsh-ui`，无需额外拉取同级目录。使用支持本仓库锁文件和依赖的 Rust stable、Windows MSVC 工具链及 SDK，或在 WSL 使用 `cargo-xwin` 和 `llvm-rc`。五个可执行文件共用[三列扬帆图标](assets/brand/)，图标随构建嵌入。

Git 将源码和嵌入程序的 TOML 检出为 LF，将 Windows 脚本检出为 CRLF。已有工作目录可用 `git ls-files --eol -- lattide.toml tools/settings-smoke.ps1` 检查，预期分别为 `w/lf` 和 `w/crlf`。若旧副本仍沿用本机换行设置，可在拉取更新后用 `git worktree add --detach ../lattide-check HEAD` 建立干净副本，原目录的改动会保留。

[CI](.github/workflows/ci.yml) 在推送到 `main`、提交 PR 或手动触发时检查换行和 Rust 格式，在 Linux 和 Windows 上运行 Clippy、工作区测试、构建及独立 TSX 宿主预览测试。Windows 使用 PowerShell 7 检查脚本语法、UI 自动化辅助程序、离线诊断脚本、默认配置和构建状态协议。需要交互桌面的测试请在本机运行。

`settings-visual.ps1` 仅启动临时目录中的设置程序副本，使用独立配置和 Windows UI 自动化，截取 1024pt 与 390pt 窗口下的明暗页面、125% 文字、校验和确认状态。无需启动或停止管理器。

Windows 开发和测试请使用 PowerShell 7（`pwsh.exe`），可用 `pwsh -NoProfile -File .\tools\health-smoke.ps1` 运行离线检查。需要启动测试管理器的桌面检查请先正常退出正在运行的管理器，逐项运行。

`settings-smoke.ps1` 使用临时配置，默认在 `.tmp/artifacts/screenshots/settings/` 保存明暗两套设置截图。可用 `-Screenshots` 指定输出目录。长页面按可见高度分段保存，文件名包含子页标识、续图序号和明暗模式。

```powershell
cargo build --locked --workspace --release
.\target\release\lattide.exe verify
.\tools\demo-smoke.ps1 -Bin .\target\release
.\tools\build-protocol-smoke.ps1 -Bin .\target\release
.\tools\build-status-smoke.ps1 -Bin .\target\release
.\tools\theme-smoke.ps1 -Bin .\target\release
.\tools\forms-smoke.ps1 -Bin .\target\release
# 从前台 PowerShell 7 运行，测试窗口需依次获得焦点
.\tools\pages-smoke.ps1 -Bin .\target\release
.\tools\layout-smoke.ps1 -Bin .\target\release
.\tools\tabs-smoke.ps1 -Bin .\target\release
.\tools\overview-smoke.ps1 -Bin .\target\release
.\tools\widget-editor-smoke.ps1 -Bin .\target\release
.\tools\studio-smoke.ps1 -Bin .\target\release
.\tools\tsx-smoke.ps1 -Bin .\target\release
.\tools\settings-visual.ps1 -Bin .\target\release -Screenshots .\.tmp\artifacts\screenshots\visual
.\tools\settings-smoke.ps1 -Bin .\target\release
.\tools\shortcuts-smoke.ps1 -Bin .\target\release
```

```bash
cargo fmt --all --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo xwin clippy --workspace --all-targets --target x86_64-pc-windows-msvc --locked -- -D warnings
cargo xwin build --workspace --target x86_64-pc-windows-msvc --release --locked
```
