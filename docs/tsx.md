# 用 TSX 制作和分享小组件

## 导入一个组件

1. 打开「设置 → 状态栏 → 组件库」，选择「导入 TOML」，打开 [pulse.toml](widgets/pulse.toml)。也可以选择「新建 → 潮汐计数 · TSX」，从内置的「潮汐计数」示例开始。
2. 在「编辑组件 → 属性」的「项目与授权」中核对版本和权限。请一并检查来源及源码。如需查看源码，可以打开 TOML 文件，或先保持运行开关关闭，保存后点「打开工作台」。
3. 确认可信后，点击「隔离预览」，切换到「弹窗」，点一次「完成一次」。标题应显示「今日进度 · 1 / 8」。切换到「侧栏」也能看到已完成 1 次。预览使用示例数据，操作不会控制桌面。
4. 打开「授权此版本在桌面运行」并保存。若已暂停所有脚本，先检查「状态栏 → 权限」中的「允许外部数据与脚本」。这个总开关也影响其他组件和构建状态。
5. 在「属性」中调整名称和宽度，点击窗口顶部的后退按钮，在「编排」中点击组件调整位置和作者开放的参数。左键点顶栏的「潮汐计数」打开弹窗，右键打开侧栏。用图钉切换两种面板，用 Esc 关闭。顶栏和两种面板共享同一份运行状态，桌面计数从零开始。

导入会在顶栏右区添加独立实例，标识重复时自动编号。导入和复制都会关闭该实例的运行授权。编辑源码或修改权限后，请重新核对并授权。关闭桌面授权再保存，会关闭该实例的面板并停止它的宿主。

## 在工作台编写组件

已保存的 TSX 组件可以从设置进入独立工作台。命令行也能新建项目或按组件标识打开已有项目。下面第二条命令以标识为 `pulse` 的实例为例。

```powershell
lattide studio
lattide-settings --studio pulse
```

每个视图各有一份 TSX 源码，默认导出一个同步函数。顶栏 `index.tsx` 对应包内的 `bar`，必填。弹窗 `popup.tsx` 和侧栏 `sidebar.tsx` 可留空。只写一种面板时，两种打开方式共用它。两种都没有时，面板沿用顶栏内容。顶栏会将容器内容排成一行，适合放短标签和按钮。

- 左侧「文件」切换三个入口。「属性」管理版本号和权限声明。
- 中间编辑当前文件。按 Ctrl+F 查找，Ctrl+Space 补全，Ctrl+S 保存。停止输入约 300 毫秒后检查语法，编辑区下方显示诊断与状态。
- 右侧「实时预览」中点击「隔离预览」运行代码。预览会自动刷新，也可点「重建」。五个手势按钮用于模拟顶栏交互。切换到「参考」查看 API 时保留预览状态，点「停止预览」结束运行。

修改源码后要先通过预览，再打开「允许在桌面运行」。如果设置和工作台同时打开，请在一个窗口保存后到另一个窗口重新加载配置。

例如，先在顶栏显示时钟和计数。

```tsx
export default function Widget({data, state}: WidgetContext<{n?: number}>) {
    return <Row gap={4}>
        <Icon name="clock" />
        <Label>{data.clock} · {state.n ?? 0}</Label>
    </Row>
}
```

在弹窗放入下面的代码，侧栏留空。点击「加一」后，顶栏和面板都会显示新数字。这个例子只修改组件自己的状态，权限列表可以留空。

```tsx
export default function Widget({state}: WidgetContext<{n?: number}>) {
    return <Column gap={8}>
        <Heading>已完成 {state.n ?? 0} 次</Heading>
        <Button onPress={() => { state.n = (state.n ?? 0) + 1 }}>加一</Button>
    </Column>
}
```

### 读取实例参数

在分享包的 `[[widget.settings]]` 里[声明参数](widgets.md#组件设置)，然后在工作台输入 `settings.` 查看当前组件的字段提示。下面的视图使用「潮汐计数」的参数声明，第二个类型参数描述本视图读取的字段。

```tsx
type Options = { showClock: boolean; target: number }

export default function Widget({data, state, settings}: WidgetContext<{n?: number}, Options>) {
    return <Row gap={4}>
        {settings.showClock && <Label>{data.clock}</Label>}
        <Label>{state.n ?? 0} / {settings.target}</Label>
    </Row>
}
```

顶栏、弹窗和固定侧栏共享当前实例的只读 `settings`。在「编排」中点击组件，在设置弹窗中启动隔离预览后，改变参数即可查看效果。保存后，运行中的实例用新参数重新渲染，保留已有的 `state` 和授权。参数变化会发送 `render`，请保持这个分支无副作用。源码和权限的改动仍须重新核对。

### 组件与样式

内置组件和类型可直接使用。每个文件可以定义本地函数，用三元表达式切换内容，用 `array.map(...)` 生成列表。不支持外部模块、类型导入、动态导入或 `import.meta`。编辑器会检查编译错误和部分属性，渲染时还会检查实际返回值。如需完整类型检查，在外部 TypeScript 项目中包含 [lattide.d.ts](widgets/lattide.d.ts)，使用 `"jsx": "preserve"` 和 `"lib": ["ES2022"]`。

| 组件 | 用法 |
| --- | --- |
| `Row`、`Column`、`List` | 横排、竖排、带分隔线的列表。文字要放在文字组件里 |
| `Label`、`Heading` | 显示文字和数字 |
| `Button` | 用 `onPress` 处理同步回调，或用 `action="overview"` 请求动作。两者只能选一个 |
| `Icon`、`Divider` | 用 `name="clock"` 选择图标，用 `<Divider />` 分隔内容。图标名见类型声明 |
| `Progress` | 用 `value={65}` 设置 0–100 的整数进度。省略值时使用数据源的百分比 |

样式直接写在组件上。间距 `gap` 为 0–16，圆角 `radius` 为 0–18，前景色 `foreground` 和背景色 `background` 使用 `#RRGGBB`。省略颜色可跟随主题。

### 数据、事件和权限

`WidgetContext` 中的 `data` 是只读快照。名称 `name`、本地时间 `clock`、`time`、日期 `date` 和内置开关 `data.state` 无需附加权限。缺少权限或数据不可用时，请为字段的空值提供适当的显示内容。

| 权限声明 | 允许访问的内容 |
| --- | --- |
| `desktop` | 当前工作区 `workspace`、窗口数 `windows` 和活动窗口标题 `title` |
| `system` | `cpu`、`memory`、`volume` |
| `media` | 正在播放的媒体信息 `media` |
| `feed` | 构建状态 `build` 和组件来源的 `value`、`detail`、`status`、`percent`。来源还需在本机单独授权，见[本地数据源](widget-feeds.md) |
| `actions` | 在用户手势中请求[允许的桌面动作](widgets.md#编排和分享)，例如打开概览或切换工作区 |

权限列表只声明需求。运行授权对这个实例的三份源码和全部声明一起生效。想减少授权范围时，先删去相应权限，再测试和授权。打开本组件弹窗、侧栏或切换内置开关的顶栏绑定可以直接使用。通过 `request("overview")` 或按钮 `action` 请求动作需要 `actions`。每次手势最多请求一个动作，已有绑定的手势优先执行绑定。初始化、定时刷新和预览均不能发出桌面动作。

- `surface` 指当前视图，取值为 `bar`、`popup` 或 `sidebar`。
- `event` 包括初始化 `init`、约每 500 毫秒一次的 `tick`、顶栏手势 `click`、`right`、`middle`、`scroll_up`、`scroll_down`，以及按钮事件 `button`。按钮按当前视图中的显示顺序从 1 编号，其他事件的 `button` 为 0。
- `state` 是实例独有的 JSON 对象，初始为 `{}`。只有收到事件的视图能提交状态变化。其他视图和按钮回调后的重绘收到 `render`，读取更新后的状态。请把状态变化放在事件处理代码里。
- 关闭面板会保留计数。停用组件、移出顶栏、替换宿主或退出管理器会丢失内存状态。全局变量不能用来保存跨事件数据。

## 分享与版本

在「编辑组件 → 管理」中选择「导出 TOML」。文件包含源码、权限声明、组件信息和可选的顶栏样式。分享前请检查源码、文字和来源名是否含有私人信息。参数声明和作者默认值会随包传递，个人参数、运行状态、实际数据和本机授权留在本机。

以下是一个可导入的最小组件包。文件顶部的整数 `version = 2` 表示 TSX 分享格式。`[widget.tsx]` 中的 `version` 是作者维护的三段数字版本号，`api = 1` 指定组件接口版本。

```toml
version = 2

[widget]
id = "my_clock"
name = "本地时钟"
label = "时钟"
on_click = "popup"
on_right = "sidebar"

[widget.tsx]
version = "1.0.0"
api = 1
permissions = []
bar = 'export default function Widget({data}: WidgetContext){return <Label>{data.clock}</Label>}'
```

手写 [lattide.toml](configuration.md) 时，省去分享包顶部的版本号，将 `[widget]` 和 `[widget.tsx]` 分别改为 `[[custom_widgets]]` 和 `[custom_widgets.tsx]`，在顶栏区域数组中加入 `"custom.my_clock"`。确认信任后，在 `[[custom_widgets]]` 下设置 `script_enabled = true`。直接编辑主配置时，保留这行表示同意修改后的源码和权限。一个实例只能使用 TSX 或[普通脚本](widgets.md#绑定和脚本)中的一种。权限名使用小写，每项只写一次。

## 运行限制和故障恢复

每个 TSX 实例由独立的 `lattide-tsx.exe` 进程编译并运行。脚本接口不提供文件、网络、启动程序或异步任务。进程以当前用户身份运行，没有额外的 Windows 权限沙箱。**隔离预览也会执行代码，只预览和启用可信来源的组件。**

普通脚本和 TSX 实例合计最多同时启用 8 个。每份 TSX 源码限 16 KiB，每个视图最多 6 层、128 个节点。单次请求的 JavaScript 执行预算为 100 毫秒，QuickJS 堆上限 4 MiB，栈上限 256 KiB。状态最多 4 KiB，三个视图的输出合计最多 64 KiB。

保存后，管理器会尝试加载新代码。权限和来源授权不变时，旧组件会继续工作，直到新组件成功返回通过校验的首帧。若编译或首帧失败，旧组件仍可交互。首次加载失败时没有旧视图可用。修改权限或撤销授权后，旧宿主会停止，之前的状态无法恢复。请按诊断修正源码，重新预览并保存。若需重试相同源码，可先停用并保存，再启用并保存。
