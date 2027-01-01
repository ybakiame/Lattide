# 自定义小组件

收到扩展工程或 `.lattide` 源码包时，可以按[导入和试用组件](tsx.md#导入一个组件)操作。通过「打开工作台」可以编辑源码。以下介绍用可视化编辑器创建面板和配置普通脚本的方法。

## 先试一个实例

打开「设置 → 状态栏 → 组件库 → 新建」。选择「系统监控」即可预览实时指标的布局。选择「计数器」可以查看脚本示例。预览使用模拟数据，只有保存后才会更新桌面。

也可以从仓库下载[专注进度示例](widgets/focus.toml)，将原始文件保存为 `focus.toml`。

1. 在组件库点击「导入组件」，选择 `focus.toml`。在「面板」中预览进度条和两个按钮。
2. 在「脚本」中检查代码，打开「启用此脚本」，然后保存。若全局已暂停，在「状态栏 → 权限」中检查「允许外部数据与脚本」。这个总开关也影响其他实例和构建状态。
3. 左键点顶栏的「专注」打开弹窗。点击「完成一次」，顶栏数字和弹窗进度会一起改变。右键点顶栏可直接打开固定侧栏。滚轮也能增减进度。
4. 在「编辑组件 → 管理」中创建副本，给副本取另一个名字，单独启用脚本。两个实例分别计数。在「编排」里点击一个副本，可以单独修改顶栏前缀和目标次数。

每个实例共享一份顶栏、弹窗和侧栏状态。弹窗失焦或按 Esc 时关闭。侧栏失焦时保留。可在「设置 → 桌面 → 面板」开启「弹窗标题栏」，使用图钉切换停靠。自定义弹窗和右侧栏可以各打开一个，允许两个不同实例同时显示。它们覆盖桌面，平铺区域保持原尺寸。隐藏顶栏或移除实例会关闭关联的视图。

## 编辑组件

在页头切换当前实例。点击窗口顶部的后退按钮回到组件库或编排板，在「编排」中调整顶栏位置。在编排板上右键点击组件或按 Shift+F10，选择「编辑组件」可继续编辑。普通组件在「顶栏」编辑名称、标签和宽度，在「面板」预览弹窗与侧栏。预览下方按层级列出面板条目。点击行内「编辑」或用 Tab 聚焦后按 Enter 打开弹窗，选择类型、修改文字、插入字段或绑定动作。点「调整样式」展开颜色、间距和圆角。试色时按 Esc 先关闭拾色器，再按一次放弃条目修改。点击「确认」写回草稿。

右键、Shift+F10 和每行「操作」打开相同菜单。横排、竖排和列表支持添加子项。可以在同层上移、下移，移入前一个容器，或移出一层。删除容器会连同子项一起从草稿中移除。

「动作」设置鼠标手势，「数据」关联本地来源，「脚本」编辑 JavaScript 并提供按需打开的参考。「管理」中的操作针对整个实例。删除需要再次确认，保存后生效。

## 组件设置

所有组件都能调整位置和间距。内置组件使用统一的样式控件。自定义组件的颜色、圆角、文字和交互由作者设计。作者在分享包里按顺序写入 `[[widget.settings]]`，点击编排板上的组件，就能在弹窗中看到对应的「组件设置」。没有声明时，页面会隐藏这个区域。

例如，下面的可导入组件把一个文字参数显示在顶栏。用 `{settings.caption}` 在面板文字中也能引用它。普通 JavaScript 脚本读取 `data.settings.caption`，[TSX](tsx.md#读取实例参数) 读取 `settings.caption`。

```toml
version = 1

[widget]
id = "note"
name = "提醒"
label = "{settings.caption}"

[[widget.settings]]
key = "caption"
label = "提醒文字"
type = "text"
default = "休息一下"
```

每项都要提供 `key`、`label`、`type` 和 `default`。键以英文字母开头，后续可用英文字母、数字或下划线，最长 32 字符，不能重复或使用 `constructor`、`prototype`。名称限 1–64 个可显示字符。每个组件最多 24 项，默认参数和实际参数各限 8 KiB。

| 类型 | 控件 | 声明要求 |
| --- | --- | --- |
| `color` | 颜色选择器 | `"#RRGGBB"` |
| `number` | 整数滑块 | 必填整数 `min`、`max`，范围为 −1000000 到 1000000，最小值小于最大值 |
| `boolean` | 开关 | `true` 或 `false` |
| `text` | 单行输入 | 最多 256 个可显示字符 |
| `enum` | 下拉菜单 | `options` 列出 1–32 个不重复的字符串，每项 1–64 个可显示字符 |
| `icon` | 图标选择器 | `options` 为下方图标列表的非空子集，如 `["check", "star"]` |

默认值与用户值都要符合类型和范围。枚举和图标必须在选项内。可参照[专注进度](widgets/focus.toml)的文字和枚举、[潮汐计数](widgets/pulse/manifest.toml)的颜色、整数、开关和图标。

保存时，主配置将声明写入对应实例的 `[[custom_widgets.settings]]`，个人参数写入 `[custom_widgets.values]`。恢复默认会清除这部分覆盖。复制会保留当前参数，副本可单独修改。导出只分享声明与默认参数，导入也会丢弃包里的个人参数。复制和导入都需要独立授权。调整参数无需重新授权。

## 编排和分享

在「管理」中选择「导出 TOML」。导出文件包含 `version = 1`、`[widget]` 和可选的顶栏样式 `[style]`。导出前请检查文字、来源名和脚本源码里是否写了私人信息。分享文件不包含本地授权、运行时数据和计数。导入始终新增副本，遇到同名标识会自动编号。导入、复制及在编辑器内修改脚本会关闭该实例的脚本。导入的来源已在本机授权时，同名来源可直接共用。

手写主配置时，在 `lattide.toml` 中使用 `[[custom_widgets]]`，并在一个顶栏区域引用 `custom.<id>`。下面的例子将左键绑定到弹窗，中键切换开关，滚轮切换工作区。将区域数组放在文件顶部，已有同名字段时直接修改。

```toml
widgets_left = ["launcher", "workspaces", "custom.desk"]

[[custom_widgets]]
id = "desk"
name = "工作区"
label = "工作区 {workspace} · {windows}"
width = 132
on_click = "popup"
on_right = "sidebar"
on_middle = "toggle"
on_scroll_up = "previous_workspace"
on_scroll_down = "next_workspace"
panel = [
  { kind = "heading", text = "{title}" },
  { kind = "text", text = "{clock} · {state}" },
  { kind = "button", text = "窗口概览", action = "overview" }
]

[widget_styles."custom.desk"]
gap = 4
radius = 8
background = "#23343F"
foreground = "#B5EBE3"
```

- 最多 32 个实例。标识以小写英文字母开头，可含小写字母、数字、短横线和下划线，最长 24 字节。宽度为 24–480 逻辑像素。
- `panel` 内可嵌套 6 层，共 128 个节点。容器 `row`、`column`、`list` 使用 `children`。列表会自动插入分隔线。其余节点可选 `heading`、`text`、`divider`、`button`、`progress` 和 `icon`。进度条使用 `percent`。
- 节点的 `style` 可设前景色、背景色、圆角和间距。颜色使用 `#RRGGBB`，省略时跟随主题。容器的 `gap` 为子项间距，顶栏的 `gap` 为两侧留白。
- 图标的 `text` 选择 `clock`、`calendar`、`cpu`、`memory`、`volume`、`music`、`layers`、`window`、`activity`、`battery`、`cloud`、`star`、`terminal`、`settings`、`check` 或 `pin`。
- 顶栏事件和按钮的动作可选 `none`、`popup`、`sidebar`、`toggle`、`launcher`、`center`、`overview`、`settings`、`shortcuts`、`toggle_effects`、`width`、`workspace_1` 到 `workspace_9`、`next_workspace` 和 `previous_workspace`。左键默认 `popup`，其他默认 `none`。

## 绑定和脚本

标签和节点文字用花括号插值，例如 `{time}`。脚本中对应 `data.time`。替换只进行一遍，外部值中的花括号按原文显示。

| 字段 | 来源 |
| --- | --- |
| `name`、`workspace`、`windows`、`title` | 实例名称、当前工作区编号、窗口数、活动标题 |
| `clock`、`time`、`date` | 本地时分、带秒时间、日期 |
| `cpu`、`memory`、`volume`、`media`、`build` | 系统和媒体的显示文字、构建状态。脚本请直接写 `data.cpu` 等属性以启用相应采样 |
| `value`、`status`、`detail`、`percent` | [本地数据源](widget-feeds.md)的值、状态、详情、百分比。缺少百分比时脚本读到 `null` |
| `state` | 内置 `toggle` 开关，模板中显示 on 或 off，脚本中为布尔值 |
| `script` | 脚本返回的 `text` 或脚本诊断信息 |

在编辑器输入 JavaScript 函数体，或在本机配置里填写 `script` 并显式设置 `script_enabled = true`。可直接使用只作用于本次调用的 `data`、事件名 `event` 和跨事件保留的对象 `state`。示例根据工作区窗口数计算颜色和进度，仅在用户按中键且该事件配置为 `none` 时打开概览。

```js
const busy = data.windows >= 6;
return {
    text: data.windows + " 个窗口",
    percent: Math.min(100, data.windows * 10),
    foreground: busy ? "#FFC085" : "#98E5CE",
    action: event === "middle" ? "overview" : undefined
};
```

- 首次调用为 `init`，随后约每 500 毫秒触发 `tick`。交互事件为 `click`、`right`、`middle`、`scroll_up`、`scroll_down`、`button`。面板按钮按树的显示顺序从 1 编号，见 `data.button`。
- 每次同步返回一个对象。可选字段包括单行 `text`、`detail`（各最多 512 字节）、整数 `percent`（0–100）、顶栏 `foreground` 和 `background`、布尔值 `visible`、动作 `action`。脚本隐藏组件后仍会收到定时事件，可再次显示。动作必须来自上述列表，定时事件和已绑定其他动作的手势会忽略脚本动作。
- `state` 仅保存 JSON 对象。关闭弹窗或切换固定方式会保留它。停用、隐藏出顶栏、脚本重启或管理器退出会清空。脚本不支持异步返回、文件、网络、加载模块或启动程序。需要接入外部工具时，由工具自行调用 [lattidectl widget publish](widget-feeds.md)。
- 只启用可信脚本。每个脚本在独立的 QuickJS 进程中求值，进程以当前用户身份运行，没有额外的 Windows 权限沙箱。最多同时启用 8 个脚本，源码限 16 KiB，状态与返回值分别限 4 KiB。解释器内存上限 4 MiB，每次求值时间预算 35 毫秒。超时、异常或返回值无效会停止该实例的脚本，修正后重新启用并保存即可恢复。若只重试原代码，请先停用并保存，再启用保存。

[脚本引擎许可](widgets/licenses.md)
