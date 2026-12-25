# Lattide 架构与桌面扩展原则

[项目首页](../README.md) · [产品定位](product.md) · [操作与配置](configuration.md)

## 命名与职责

| 标识 | 职责 |
| --- | --- |
| Lattide | 项目与引擎，拥有布局、窗口身份、工作区、动作、恢复和组件框架 |
| `lattide` | 主程序、命令行入口和包名使用的基础名称。配置目录归 Lattide 管理 |
| `lattidectl` | 面向运行中引擎的控制与查询命令 |
| Minamo、Yunagi | 主题预设名。主题共用引擎的配置目录、命令和窗口状态 |

[控制客户端](../crates/lattidectl/src/main.rs)复用内置面板的命令与快照协议。除帮助和版本信息外，客户端要求管理器正在运行。发送操作成功表示已投递，可用 `status` 或 `watch` 查看后续状态。完整用法见[命令表](../README.md#命令)。

### 布局与外观的分界

Lattide 计算最终几何位置、滚动距离和选中窗口，视觉引擎根据主题给出的参数绘制中间帧。Minamo 定义默认的材质、焦点色、滚动过渡与组件皮肤。Yunagi 在生成窗口渲染计划时关闭过渡，复用同一套布局和焦点动作。主题切换不得重排窗口、改变工作区或覆盖用户显式规则。

状态栏的位置、模块顺序、占用空间与点击动作属于面板配置。背景、文字、描边和交互反馈属于主题。只切换配色时，管理器无需重新计算工作区域。切换 `Minamo` / `Yunagi` 会同步联动状态栏、列标签、`nsh-ui` 独立面板配色，以及未在 `[effects]` 中手动覆盖的窗口描边色。当前尚未开放外部主题包加载器。

## 当前实现

窗口管理、视觉效果和桌面界面分工协作。它们共享配置与窗口识别规则，跨进程的操作通过本地 IPC 交给管理器执行。

| 职责 | 实现入口 | 状态归属 |
| --- | --- | --- |
| 窗口管理 · Window Manager | [lattide-workspace](../crates/workspace/src/lib.rs)、[管理器](../crates/lattide/src/win/manager.rs) | 布局模型维护工作区、视口、列、焦点和选中项。管理器识别 Win32 窗口，处理浮动、最小化和窗口重建，提交最终位置 |
| 视觉效果 · Visual Engine | [lattide-visual-effects](../crates/visual_effects/src/lib.rs)、[合成层](../crates/lattide/src/win/layers.rs) | 由目标矩形、焦点、应用规则和系统能力生成效果方案。窗口位置仍由布局决定 |
| 桌面界面 · Desktop Shell | [lattide-desktop-shell](../crates/desktop_shell/src/lib.rs)、[lattide-settings](../crates/settings/src/lib.rs) | 状态栏展示工作区、标题和组件。设置、启动器、控制中心、快捷键和概览管理各自的界面状态 |
| 配置与规则 | [lattide-config](../crates/config/src/layout.rs) | GUI 和 TOML 共用校验与规则解析。程序名、标题片段和窗口类共同决定匹配结果 |
| 命令与状态 | [lattide-control](../crates/control/src/lib.rs)、[Windows 通信](../crates/control/src/windows.rs) | 定义快捷键、桌面命令和快照格式。管理器校验目标并执行动作 |

### 运行边界

- `lattide.exe` 在同一事件循环内处理窗口和效果。当前[状态栏](../crates/desktop_shell/src/bar.rs)由管理器进程绘制。[列标签](../crates/lattide/src/win/tabs.rs)依附于各个可见的标签列，使用独立的非激活窗口，关闭状态栏不会移除列标签。
- `lattide-settings.exe` 使用 nsh-ui，负责独立面板。关闭设置不会退出管理器。状态栏和列标签当前使用 Win32 绘制，共享配色和[分层窗口绘制逻辑](../crates/desktop_shell/src/layered.rs)。
- 管理器启动[独立守护进程](../crates/lattide/src/win/guard.rs)，通过专用管道交接恢复记录。异常断开后核验窗口身份再尝试恢复。下次启动还会检查[残留记录](../crates/lattide/src/win/recovery.rs)。这条管道只承担恢复职责。

### 一次工作区切换

1. 快捷键由 `lattide-control` 把注册槽位映射到动作。点击顶栏或控制中心的工作区按钮会产生 `Command::Workspace`。独立面板通过 `Lattide.Manager.1` 消息窗口发送命令。
2. 管理器把数字快捷键和工作区命令分别转换成同一布局动作。顶栏、控制中心与命令行可以直接执行这个动作，无需模拟键盘输入。布局模型保存原工作区的焦点和视口，计算目标工作区内各列的位置。
3. 管理器从系统工作区域出发扣除可见状态栏占用。布局计算外间距，标签栏再从所属列内部留位。关闭状态栏后从系统工作区域重新计算。
4. 管理器按[窗口规则](../crates/config/src/layout.rs)解析效果，更新窗口、列标签和状态栏，并发布布局状态。新窗口的目标工作区和插入位置在接管时决定，标题后续变化不会重复执行初始投递。

顶栏标题、概览快捷键和 `lattidectl overview` 共用 `Command::Overview`。[概览](../crates/settings/src/windows.rs)与启动器复用 [nsh-ui 搜索结果行与分页底栏](../vendor/nsh-ui/crates/components/src/search.rs)，各自维护过滤条件和选中项。概览订阅布局变更，合并重复通知后读取一致快照。每秒核对一次修订号以补漏，标题在本机独立刷新。断线时清空旧条目并重连，搜索条件保留。键盘移动列表高亮时保持桌面焦点目标不变。点击或确认后发送激活请求，管理器校验进程、托管关系和原窗口标记，再通过[统一选窗路径](../crates/lattide/src/win/manager/navigation.rs)处理跨区切换、选中标签或还原最小化窗口。概览核对目标进程、布局焦点和 Windows 前台窗口后关闭。超过 1.8 秒仍未确认时显示提示，保留概览，不自动重发。

### 视觉和恢复

聚焦、失焦分别选择材质、整窗不透明度和边框。失焦暗化单独计算。磨砂优先在自有合成窗口调用 [`SetWindowCompositionAttribute`](../crates/lattide/src/win/acrylic.rs)，不可用时尝试 DWM 背板。整窗不透明度为 100% 时省略背板。设置预览使用模拟色，实际效果受应用绘制、系统策略和显卡驱动影响。

对话框、受限窗口、已存在的分层样式和全屏应用需要按各自能力处理。恢复只操作身份仍匹配的窗口。已有分层透明度保留，无法可靠取回的边框优先改用独立描边。部分应用自带的圆角与系统材质存在平台还原边界，详见[配置与兼容性](configuration.md)和[退出和恢复](../README.md#退出和恢复)。

## 布局快照

在管理器运行时，从程序目录执行下列命令。只需检查一次时用 `--once`，持续观察时去掉该参数。

```powershell
.\lattidectl.exe watch --once
```

[命令行输出](../crates/lattidectl/src/main.rs)为逐行 JSON。每条 `layout` 记录都是完整快照。下面用虚构句柄展示一个双标签列和相邻的单窗口列。第一列显示第二个标签，焦点在第二列。

```json
{"event":"layout","version":1,"workspace":1,"paused":false,"warning":false,"windows":[{"id":101,"workspace":1,"column":1,"row":1,"rows":2,"selected":false,"active":false,"tabbed":true,"floating":false,"minimized":false,"expanded":false,"width":50},{"id":102,"workspace":1,"column":1,"row":2,"rows":2,"selected":true,"active":false,"tabbed":true,"floating":false,"minimized":false,"expanded":false,"width":50},{"id":103,"workspace":1,"column":2,"row":1,"rows":1,"selected":true,"active":true,"tabbed":false,"floating":false,"minimized":false,"expanded":false,"width":50}]}
```

| 字段 | 消费方式 |
| --- | --- |
| 顶层 `workspace`、`paused`、`warning` | 管理器当前工作区、窗口效果暂停状态和配置警告。范围限于当前 Windows 虚拟桌面 |
| `id` | 当前实现使用原始 HWND 数值。窗口销毁后句柄可能复用，禁止作为持久身份保存 |
| `workspace`、`column`、`row`、`rows` | 工作区、逻辑列和行从 1 开始。`rows` 是该列窗口总数。工作区编号为 1–9 |
| `tabbed`、`selected`、`active` | 标签列标志、列内选中项和管理器当前焦点。多个列可以同时有选中项。`selected` 不表示位于当前视口 |
| `width`、`expanded` | 逻辑列宽百分比和窗口铺满状态。实际像素位置还受工作区域、间距、临时尺寸和布局模式影响 |
| `floating`、`minimized` | 临时浮动或最小化的条目不参与当前平铺，忽略行列号与列宽 |

[快照发布器](../crates/control/src/windows/layout.rs)最多发布 1024 个窗口。连续变更可能合并，消费者应以最新完整快照替换本地副本。管理器退出后当前订阅结束，命令行流随之退出。输出省略窗口标题，不含会话 ID、增量序号或动作回执。

运行时简要状态与布局流各有用途。`lattide.state.v1` 提供工作区、暂停和配置警告，`lattide.pid.v1` 与 `lattide.effects.v1` 提供所选平铺窗口的进程和匹配效果。上述消息与属性供同版本内置组件协作，第三方 SDK 尚未开放。

## 扩展原则

以下约束用于评审组件设计。当前版本支持的模块与参数以[操作与配置](configuration.md)为准。

### 组件只请求动作

核心拥有窗口身份、焦点、视口和恢复记录。快捷键、状态栏、弹窗和侧栏通过相同动作表达意图。宿主管理组件树、输入、显示与生命周期，使用展示模型调用 nsh-ui。数据提供者只发布自身的数据。外部程序不得直接参与核心的布局提交，核心也不能等待外部采样或绘制。

以同一份窗口列表检验复用。概览可以跨工作区搜索，标题弹窗可限定当前工作区，常驻侧栏可在切换后保留。列表负责展示和选择，容器决定定位和关闭。高亮、列内选中项、实际焦点三者必须区分。窗口关闭时移除失效项，取消操作不能抢回用户已经移走的焦点。

### 订阅必须可重建

面向扩展的接口应使用有生命周期的逻辑标识，将显示顺序与身份分开。订阅从一致快照开始。若采用增量事件，须能发现重复、缺口与核心重启，必要时重新获取快照。队列有上限，动画帧留在渲染端。动作应能区分已受理、已完成、目标已满足和被拒绝。超时后核对实际状态，过期操作不自动重放。

### 编排与渲染分开

模块类型定义能力，实例定义位置、参数和动作。简单配置和高级布局应共用渲染路径。空间不足时先截断长标题，再折叠次要信息，保留当前工作区和基本操作。只有面板占用发生变化才重算工作区域，恢复或重建时不得重复扣减。多个组件共享同一数据源，最后一个订阅撤销后释放采样资源。

### 配置与执行分开

预览只用模拟数据。保存前检测写入冲突，校验失败保留可用配置。编辑器遇到不能表达的节点应保留原文或阻止有损保存。外观与面板可以分别应用和撤销，分享包排除本地程序、凭据、绝对路径和真实窗口标题，导入不能执行脚本。

外部数据源必须独立安装和授权，按命名空间限制可发布的数据与动作，校验长度、频率和有效期。断线时标明过期或隐藏，故障不能阻塞窗口导航。授权只约束经本项目提供的能力。诊断默认省略标题和扩展消息正文。传输方式、宿主进程划分和布局语法由实现验证决定。
