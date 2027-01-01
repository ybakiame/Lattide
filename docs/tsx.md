# 开发桌面扩展

[导入组件](#导入一个组件) · [工作台](#在工作台编写组件) · [组件与样式](#组件与样式) · [事件与权限](#数据事件和权限) · [分享与更新](#分享与版本) · [运行限制](#运行限制和故障恢复)

## 浏览本地版本

在「设置 → 状态栏 → 组件库 → 浏览目录」选择存放 `.lattide` 包的文件夹，按扩展和版本查看文件、内容摘要与权限。导入副本后仍需单独授权。工作台的「属性 → 浏览可用版本」只显示当前扩展的版本，可核对权限后载入更新草稿。文件被替换或移除时重新选择目录。摘要不能证明作者身份。也可用[命令行浏览](../tools/extension/README.md#浏览本地扩展包)。

如果目录包含[本地审核索引](../tools/extension/README.md#维护本地审核索引)，可查看维护者、日期、作者与来源。只有与已审记录一致的包可导入。待审、已撤回或内容变化的包会显示提示。看到当前版本已撤回时，可先停用该实例，再选择其他已审版本。离线索引由维护者提供，需自行确认来源和时效。索引不会自动停用或授权实例。

## 随桌面预设补齐扩展

[分享桌面](configuration.md#桌面预设)时，请分别提供预设 TOML 和它引用的 `.lattide` 包。可将多个包和可选的 `lattide-index.toml` 放在同一目录的顶层。预设仅用扩展 ID 和完整摘要引用扩展，缺少两个相同内容的实例也只需提供一份包。

1. 在「设置 → 桌面 → 预设」选择预设。缺少扩展时点击「选择目录」，核对所需数量、本机数量、文件、来源和请求的权限。普通目录需自行核实文件来源。有审核索引时只能补齐精确匹配的已审包。待审、已撤回、损坏或不同内容的包无法补齐。
2. 逐项确认补齐。需要多个实例时逐个选择位置。例如已有一个「听见」，补齐第二个后可把新实例放到左侧、原实例放到中间。点击「重新匹配」可清除本次补齐的副本并重新选择目录，已选的配色和布局项会保留。
3. 核对预览再点「应用到草稿」。如有未解决的依赖或映射，整条本机状态栏保持原样，只应用其他选中项。取消或在继续编辑前撤销均不会安装新包。
4. 点击「保存」才写入新快照。应用和保存都会复核包与索引。如果文件被替换、移除或撤回，请重新匹配。已应用到草稿的可先撤销再选预设。保存失败时请先核对错误，重新加载会丢弃未保存的编辑。
5. 在组件库中逐个检查新实例，确认可信后再预览和授权。仍可通过下方入口单独导入一个包。

## 导入一个组件

1. 在「设置 → 状态栏 → 组件库」点「导入组件」，选择 `.lattide` 或工程目录里的 `manifest.toml`。试用[潮汐计数](widgets/pulse)时，请保留同目录的说明和源码。导入会复制清单、说明和入口引用的源码，不会修改原目录或启动脚本。
2. 核对来源和权限。**隔离预览会执行代码，只对可信工程使用。** 点击「隔离预览」，切换顶栏、弹窗、侧栏。在潮汐计数弹窗点击「完成一次」，侧栏会显示相同计数。
3. 打开「授权此版本在桌面运行」并保存。在「编排」中点击实例可调整参数。每个实例独立保存参数和授权。全局总开关在「状态栏 → 权限」。

## 在工作台编写组件

运行 `lattide.exe studio` 从示例开始，或选择「组件库 → 新建 → 潮汐计数 · 扩展工程」。已有实例请先保存设置，再点「打开工作台」。

- 「文件」列出 `index.tsx`、`manifest.toml`、`README.md` 和包内模块。新建模块时输入相对路径，例如 `parts/Clock.tsx`。保存前从入口直接或间接引用，删除模块也要移除对应导入。
- 「属性」调整版本和请求的权限。源码编辑区按 Ctrl+F 打开查找，选中的单行文字会填入查找框。按 Enter 或 Shift+Enter 切换匹配项，Esc 关闭并返回源码。每个文件独立查找。
- 在 TS 或 TSX 中输入 `data.`、`settings.`、`ui.` 或引号内的相对导入路径，光标处会显示补全。Ctrl+Space 或 Alt+/ 手动唤起，方向键选择，Enter 或 Tab 接受，Esc 取消。TSX 还提供组件片段。点击诊断可定位错误，其他文件的错误可通过「打开报错文件」跳转。修改草稿不会自动开启预览。
- README 用 Ctrl+1、Ctrl+2、Ctrl+3 切换源码、块编辑和只读。块编辑时，在段首输入 `/` 插入标题、列表、引用或代码块等，选中文字可加粗、倾斜或标为行内代码。遇到块编辑无法保留的语法时会提示使用源码。仅切换模式会保留原文。
- Ctrl+S 保存当前工程和实例。修改文件会关闭运行授权。编译成功后可先保存未启用的副本，或在预览通过后授权并保存。若设置已被其他窗口修改，请重新打开工作台。

也可使用 [lattide-ext](../tools/extension/README.md) 在 VS Code 等编辑器中创建、检查、渲染和打包扩展。示例工程有[潮汐计数](widgets/pulse/index.tsx)和[多文件控制中心](../tools/extension/examples/control-center/index.tsx)。

### 工程入口

`manifest.toml` 使用小写域名形式的 ID、语义化版本和固定入口。

```toml
id = "org.example.clock"
name = "时钟"
version = "1.0.0"
api = 2
entry = "index.tsx"
permissions = []
```

`index.tsx` 默认导出同步函数。组件由参数 `ui` 提供。顶栏将节点按阅读顺序排成一行。

```tsx
export default function Clock({ ui, data, surface }: WidgetContext) {
    const { Label, Heading } = ui
    return surface === "bar"
        ? <Label>{data.clock}</Label>
        : <Heading>{data.date} · {data.clock}</Heading>
}
```

可以静态导入包内的 `.ts` 和 `.tsx`，例如 `import { Volume } from "./components/Volume.tsx"`。请写全后缀。禁止外部依赖、动态导入和原生模块。使用三元表达式与 `array.map(...)` 组合视图。

### 读取实例参数

清单中的 `[[settings]]` 沿用[组件参数](widgets.md#组件设置)字段。入口和事件回调通过只读的 `settings` 获取实例值或默认值，例如 `settings.target`。修改实例参数会刷新视图，保留计数和授权。升级时删除的参数或不符合新约束的值会被丢弃。

### 组件与样式

外部项目可包含 [lattide.d.ts](widgets/lattide.d.ts)，启用 `jsx: "preserve"`、`noEmit: true`、`allowImportingTsExtensions: true` 和 `lib: ["ES2022"]`。使用 `WidgetContext<State, Settings>` 标注入口参数，声明文件无需导入运行模块。构建只检查语法、依赖和 NSH 编译，完整类型检查由 TypeScript 提供。

| 组件 | 用法 |
| --- | --- |
| `Row`、`Column`、`List` | 横排、竖排、带分隔线的列表。文字要放在文字组件里 |
| `Label`、`Heading` | 显示文字和数字。加上 `truncate` 后单行显示，过长时省略 |
| `Button` | 用 `onPress` 处理同步回调，或用 `action="overview"` 请求动作。两者只能选一个。使用 `<Button icon="play" onPress={play}>播放</Button>` 时只显示图标，子文本提供无障碍名称 |
| `Icon`、`Divider` | 用 `name="clock"` 选择图标，用 `<Divider />` 分隔内容。图标名见类型声明 |
| `Progress` | 用 `value={65}` 设置 0–100 的整数进度。省略值时使用数据源的百分比 |
| `Cover` | 弹窗与侧栏专用。使用 `<Cover radius={12} />` 显示当前媒体封面。需要 `media`，缺少权限、加载中或图片不可用时显示音乐图标 |
| `Slider` | 弹窗与侧栏专用。必须提供稳定的 `id`、读屏名称 `label`、0–100 整数 `value` 和同步回调 `onChange`。设置 `disabled` 时可省略回调 |

`Cover` 固定为 72 个逻辑像素的正方形。宿主只在面板需要时读取当前会话的缩略图，接收不超过 2 MiB、宽高各不超过 4096 像素的 PNG 或 JPEG，居中裁剪并缩放至 160 × 160。扩展不能传入路径、网址或图片字节，也无法读出封面内容。

```tsx
<Slider id="level" label="强度" value={Number(state.level ?? 35)}
    onChange={value => { state.level = value }} />
```

使用 Tab 聚焦滑块，方向键微调，Home 和 End 跳至两端。拖动时手柄实时跟随，松开或结束键盘调整时触发一次 `slider` 事件。回调通过 `state` 更新三个视图。滑块与按钮共用同一视图的标识空间。禁用或已经移除的滑块不会响应。只有 `onChange` 可以把本次手势的原始百分比提交给媒体进度或音量。滑块不能执行桌面动作、切歌或播放暂停。

### 样式类

组件接受 `class` 和 `classList`。工作台会在 `class="…"` 内按当前单词补全。下面的卡片使用 12 点内边距、8 点间距和主题背景。电量不足时，文字会随数据变化切换为警告色。

```tsx
<Column class="p-3 gap-2 rounded-xl bg-inset">
    <Row class="items-center justify-between">
        <Label class="text-muted">电池</Label>
        <Label class="text-primary" classList={{ "text-warning": level != null && level < 20 }}>
            {level == null ? "未知" : level + "%"}
        </Label>
    </Row>
</Column>
```

宿主在构建时用 NSH 的 Tailwind 解析器生成尺寸表。一个间距单位是 4 个逻辑点，随屏幕 DPI 缩放。主题色和封面色由面板实时解析。可用类对应现有组件属性，仍受属性的组件类型和视图限制。`Panel` 仅声明面板，样式写在内部容器上。

| 类名 | 含义 |
| --- | --- |
| `gap-0` 到 `gap-4` | 子项间距，支持半步，如 `gap-1.5` |
| `p-0` 到 `p-12`、`m-0` 到 `m-12` | 四边统一内边距、外边距，支持半步 |
| `px-`、`py-`、`mx-`、`my-` | 单独设置水平或垂直间距，范围与 `p-`、`m-` 一致 |
| `w-`、`h-`、`min-w-`、`max-w-` | 宽、高、最小宽、最大宽。步数为 1–12 的整数、14、16、20–64 的 4 的倍数、72、80、96 |
| `rounded-` | 圆角可选 `none`、`xs`、`sm`、`md`、`lg`、`xl`、`2xl` |
| `items-`、`justify-` | 支持 `start`、`center`、`end`，另有 `items-stretch`、`justify-between`，用于 Row、Column、Wrap 和 List |
| `overflow-hidden` | 裁剪容器外的内容 |
| `text-xs`、`text-sm`、`text-base`、`text-lg`、`text-xl`、`text-2xl` | `Label` 和 `Heading` 的基础字号，依次为 12、14、16、18、20、24 点，再应用桌面文字缩放 |
| `font-normal`、`font-medium`、`font-semibold`、`font-bold` | `Label` 和 `Heading` 的字重，依次为 400、500、600、700 |
| `text-` | 主题前景，可选 `foreground`、`muted`、`primary`、`success`、`warning`、`danger`、`cover-accent` |
| `bg-` | 主题填充，可选 `panel`、`raised`、`inset`、`accent`、`cover-accent` |
| `hover:bg-`、`focus-within:bg-` | 鼠标悬停或内部控件获得焦点时切换容器背景，可选值同 `bg-` |

先应用 `class`，再按对象顺序应用 `classList` 中值为 `true` 的项。同一属性后写的类覆盖前面的类，显式组件属性优先。比如 `p-3 px-1` 让左右间距为 4 点，上下为 12 点。交换顺序后四边均为 12 点。显式 `padding` 覆盖所有内边距类，显式 `paddingX` 和 `paddingY` 可以再覆盖各自方向。外边距规则相同。

容器状态样式适用于 `Row`、`Column`、`List`、`Grid`、`Stack`、`Wrap`、`Scroll`。例如把音量滑块放入 `<Column class="px-2 py-1.5 hover:bg-inset focus-within:bg-accent">`，按 Tab 进入滑块时整组高亮。状态变化只调整背景，容器不会增加焦点停靠点或点击动作。按压反馈和焦点环由原生控件提供。

每个组件最多 32 个类，类名字符串总长最多 512 个 UTF-16 单元，包含未启用的条件类。仅支持表中列出的类。任意值、其他状态变体和外部样式表不在此次范围内。使用 `render` 或工作台预览检查运行到的分支，未知类名会报错。顶栏沿用紧凑组件限制，布局和主题角色只在弹窗及侧栏中使用。

也可以把样式直接写在组件上。间距 `gap` 为 0–16，圆角 `radius` 为 0–18，前景色 `foreground` 和背景色 `background` 使用 `#RRGGBB`。省略颜色可跟随主题。

### 数据、事件和权限

`WidgetContext` 中的 `data` 是只读快照。名称 `name`、本地时间 `clock`、`time`、日期 `date` 和内置开关 `data.state` 无需附加权限。缺少权限或数据不可用时，请为字段的空值提供适当的显示内容。

| 权限声明 | 允许访问的内容 |
| --- | --- |
| `desktop` | 当前工作区 `workspace`、窗口数 `windows`、活动窗口标题 `title` 和桌面快照 `desktop` |
| `system` | `cpu`、`memory`、`volume` 和最近的 `samples` 数值采样 |
| `media` | 媒体显示文字 `data.media` 与当前播放器 `data.player` |
| `media_control` | 通过手势控制当前播放器的播放、切歌与进度，需同时声明 `media` |
| `media_volume` | 读取和调节当前播放器的应用音频会话音量，需同时声明 `media` 与 `media_control` |
| `audio` | 输出设备、各应用音频会话、音量和静音状态 |
| `audio_control` | 需同时声明 `audio`。切换默认输出、调整设备或会话、打开声音设置 |
| `network` | 活动网络和已保存 Wi-Fi 的名称、连接状态 |
| `network_control` | 需同时声明 `network`。连接已保存的 Wi-Fi、断开当前 Wi-Fi、打开网络设置 |
| `bluetooth` | 蓝牙适配器和已配对设备的名称、连接状态 |
| `bluetooth_control` | 需同时声明 `bluetooth`。打开系统蓝牙设置管理连接 |
| `power` | 只读电池、充电和外接电源状态 |
| `feed` | 构建状态 `build` 和组件来源的 `value`、`detail`、`status`、`percent`。来源还需在本机单独授权，见[本地数据源](widget-feeds.md) |
| `storage` | 允许管理器在本机为此实例保存最多 4 KiB 的 `state`，供下次启动恢复 |
| `actions` | 在用户手势中请求[允许的桌面动作](widgets.md#编排和分享)，例如打开概览或切换工作区 |

权限列表只声明需求。运行授权对这个实例的整个工程和权限声明一起生效。想减少授权范围时，先删去相应权限，再测试和授权。打开本组件弹窗、侧栏或切换内置开关的顶栏绑定可以直接使用。通过 `request("overview")` 或按钮 `action` 请求动作需要 `actions`。每次手势最多请求一个动作，已有绑定的手势优先执行绑定。初始化、定时刷新和预览均不能发出桌面动作。

- `surface` 指当前视图，取值为 `bar`、`popup` 或 `sidebar`。
- 首次运行收到 `init`，恢复实例时收到 `resume`。交互事件包括顶栏手势 `click`、`right`、`middle`、`scroll_up`、`scroll_down`，按钮事件 `button` 和滑块事件 `slider`。按钮按当前视图中的显示顺序从 1 编号，其他事件的 `button` 为 0。
- 滑块事件的 `slider` 和 `data.slider` 为只读的 `{ id, value }`，其他事件为 `null`。`data.preview` 在工作台和命令行预览时为 `true`，桌面上为 `false`。
- 动态增减按钮时，为每个按钮指定稳定的 `id`，如 `<Button id="toggle" icon="play" onPress={play}>播放</Button>`。标识在单个视图内唯一，使用 1–24 位小写字母、数字、短横线或下划线，以字母开头。不同视图可复用同一个标识。点击时 `buttonId` 和 `data.buttonId` 是对应字符串，其他事件和未命名按钮为 `null`。不要用显示文字或位置生成标识。目标按钮已消失时会忽略这次点击。
- `state` 是实例独有的 JSON 对象，初始为 `{}`。只有收到事件的视图能提交状态变化。其他视图和按钮或滑块回调后的重绘收到 `render`，读取更新后的状态。请把状态变化放在事件处理代码里。
- 关闭面板保留实例。顶栏因全屏、切换桌面、休眠或空间不足而暂时隐藏时，宿主会停止对应工作进程，保留最近一次通过校验的状态。恢复时按实例、工程版本与授权重新核对，使用当前参数和数据触发 `resume`。未完成的请求不会重放。
- 默认只在内存中保留状态。全局变量不会跨事件保留。独立宿主意外断开时，桌面最多每 30 秒尝试一次重新启动并恢复最近提交的状态。脚本自身报错会保留诊断。

#### 跨重启保存

只有确实需要保留计数、选项等值时才在清单声明 `permissions = ["storage"]`，经用户授权后生效。宿主保存已提交的 `state` 和实例开关。下次启动将以 `resume` 代替 `init`。没有可用记录时从空对象启动。工作台和命令行预览不会读写这份文件。

记录使用本机明文 JSON，位于配置文件旁，完整桌面模式按设备分别保存为 `lattide.toml.<显示器摘要>.widget-state.json`。管理器在后台合并写入，正常退出时等待最近一次写入。请勿存放令牌、曲目信息等敏感数据。状态不随扩展包导出。

不同实例分别保存。管理器发现组件停用、移出顶栏、顶栏关闭、授权撤销、版本或来源授权改变时会丢弃对应记录。全屏等临时隐藏可以保留。

#### 订阅更新

在每次渲染顶栏视图时调用 `subscribe(...events)`，同一轮的多次调用取并集，下一轮重新声明。弹窗和侧栏共用顶栏订阅。省略调用默认收到约 500 毫秒一次的 `tick`。调用 `subscribe()` 可关闭自动事件，手势、参数变化等仍可触发刷新。

| 事件 | 触发条件 |
| --- | --- |
| `system` | 已授权 `system` 且 CPU、内存历史加入新样本 |
| `services` | 已授权的系统设备快照变化，或本实例收到系统操作回执 |
| `desktop` | 已授权 `desktop`，工作区列表、活动窗口布局、活动标题或暂停状态变化 |
| `media` | 已授权 `media`，当前会话出现、消失，或曲目、播放状态、控制能力及本实例的动作回执改变 |
| `media.info` | 与 `media` 使用相同事件名。进度、独立音量的数值变化只更新面板绑定，可用性变化会通知脚本 |
| `visibility` | `data.panel` 在 `null`、`"popup"`、`"sidebar"` 之间变化 |
| `tick` | 实例运行时的定时更新，可与其他订阅组合 |

[设备速览](../tools/extension/examples/device-panel/index.tsx) 演示了 `subscribe("services")`、`data.services`、`data.serviceResult` 与 `controlService`。见[设备数据和手势](system-services.md#扩展接口)。自动事件和预览均不能操作系统设备。

订阅只控制回调，不增加权限。自动事件、初始化、恢复与 `render` 均不能发起桌面或媒体动作。宿主可合并连续变化，按最新快照同步三个视图。需要按时间显示进度的顶栏可订阅 `tick`。

[听见](../tools/extension/examples/now-playing/index.tsx) 在判断 `data.player` 是否为空之前调用 `subscribe("media.info", "visibility")`，因此能收到首个会话。需要在脚本里自定义进度或音量文案时可订阅 `media`，面板展开后的进度跨秒和获权的独立音量变化就会触发只读 `render`。

### 主题与包内图片

面板文字和图标可设置 `tone`，可选 `text`、`muted`、`primary`、`success`、`warning`、`danger`、`cover`。背景角色 `fill` 支持 `panel`、`raised`、`inset`、`accent` 和 `cover`。语义角色与对应手动颜色互斥。`cover` 使用当前用户已授权的媒体封面颜色，无封面或灰阶封面时回退到主题强调色。`Badge` 和 `StatusDot` 的子文本说明状态，支持主色、成功、警告与危险四种强调。

在 `manifest.toml` 顶层声明 `assets = ["assets/logo.png"]`。用 `<Image src="assets/logo.png" alt="电台标志" width={48} height={48} />` 显示图片。路径区分大小写，限 `assets/` 下的小写后缀 `.png`、`.jpg`、`.jpeg`。最多 8 张，每张不超过 128 KiB 和 1024 × 1024 像素，计入整个工程预算。原始文件随包分发，面板使用最长边 256 像素的缩略图。工作台仅预览图片。替换图片会改变工程摘要，需要重新检查并授权。脚本只能引用清单中的路径。

### 自适应面板

顶栏沿用单行布局。用 `surface === "bar"` 返回紧凑版本。下述布局属性和容器供弹窗与侧栏使用，编译后的首帧检查会拒绝不适用的表面。

| 控件或属性 | 规则 |
| --- | --- |
| `Grid` | `columns` 指定 1–12 列，`minCell` 可设为 16–1024。测量内容宽度后扣除间距，自动减少列数 |
| `Wrap` | 子项按宽度从左向右排列，放不下时换行 |
| `Stack` | 首个子项参与测量，其余依次覆盖。可结合 `clip` 与 `radius` 裁剪 |
| `Scroll` | 指定 `height`，内容滚动。普通面板已有外层滚动，局部限高时再使用 |
| `width`、`height`、`minWidth`、`maxWidth` | 1–2048 逻辑点 |
| `padding`、`margin` 和各自的 `X`、`Y` 分轴属性 | 0–48 逻辑点 |
| `fontSize`、`fontWeight` | 文字字号 12–24，字重为 400、500、600 或 700 |
| `hoverFill`、`focusWithinFill` | 容器状态背景，使用 `fill` 的主题角色 |
| `Row`、`Column`、`Wrap`、`List` | `align` 支持 start、center、end、stretch。`justify` 支持 start、center、end、between |

`data.screen` 只提供所在屏幕的工作区宽高、缩放百分比、顶栏入口相对工作区左边的起止偏移、面板宽度、弹窗最大高度与侧栏高度。真实面板内容区还需扣除内边距，优先让网格按测量结果换行。逻辑尺寸无需再次乘缩放。预览提供模拟值。

### 交互控件

- `Switch` 使用 `id`、`label`、`checked` 和 `onChange`，支持 `disabled`。`Select` 和 `Segmented` 接收 `label`、`options`、`selected`、`onChange`。每项包含视图内唯一的 `id`、显示用的 `label` 和可选 `disabled`。允许同名选项。`Select filterable` 可以筛选。回调参数是选项 ID，选项消失时请传入 `null` 作为当前值。
- `SearchField` 用 `label` 描述用途，直接子项使用 `rowKey`。它在面板内按行文字筛选，输入内容不会传给脚本或写入状态。筛选不会改变行的动作对象。
- `Disclosure`、`Popover`、`Tooltip` 和 `Menu` 使用 `label` 与子节点。`Tooltip` 为内容提供提示，`Menu` 可嵌套子菜单和带唯一 ID 的文字按钮。Esc 从最内层关闭。`Disclosure` 展开状态只属于当前视图。
- 选择、切换和菜单命令沿用按钮手势与单次动作额度。输入、悬停、展开、收起和脚本刷新不会获得动作权限。控件通过可访问名称向读屏工具描述用途。

### 条件显示与动效

`<Reveal visible={data.player != null}>…</Reveal>` 随只读条件或实例状态展开。`Disclosure` 自带触发按钮，展开状态留在当前视图。关闭时停止接收操作，过渡结束移除子内容。折叠只控制显示，所有子节点仍计入视图预算。涉及敏感信息时应在数据授权阶段过滤。

宿主处理面板入场、展开和折叠、进度变化及键控列表重排。启用减少动效时直接显示终态。原生窗口失焦或锚点失效时直接关闭。脚本不接收逐帧回调。

### 数值采样与图表

[系统负载](../tools/extension/examples/system-monitor/index.tsx) 在清单中申请 `system`，顶栏调用 `subscribe("system")`。`data.samples` 按时间顺序包含最近至多 60 点，约每秒一点。`timeMs` 是 Unix 毫秒时间戳，`cpu`、`memory` 是整数百分比。无权访问时数组为空。首个 CPU 样本、读取失败或长时间中断处可能为 `null`。请保留缺测点，避免图中出现虚假的零值。

```tsx
const cpu = data.samples.map(point => point.cpu)
if (surface === "bar") return <Sparkline label="CPU" points={cpu} />
return <Column gap={8}>
    <Gauge label="处理器" value={cpu.at(-1) ?? null} />
    <LineChart label="CPU 使用率" points={cpu} />
    <BarChart label="内存使用率" points={data.samples.map(p => p.memory)} />
</Column>
```

`Sparkline` 在顶栏绘制最近 12 个点与最新读数。面板支持全部四种图表。`points` 接受至多 60 个 0–100 整数或 `null`，`Gauge` 用 `value` 接受单个读数。`label` 必填，宿主把名称与最新百分比或“暂无数据”一起提供给读屏工具。

### 系统服务虚拟列表

`<VirtualList model="audio" label="设备和应用" height={260} filterable />` 按类型分组，可筛选并选中条目。`model` 支持 `audio`、`network`、`bluetooth`、`power`，需要对应读取权限。`height` 为 120–960 逻辑点。工作台只使用模拟服务。真实列表在面板进程按需订阅本地服务，按稳定键渲染可见区与预取区。查询、选择与滚动锚点属于面板，列表本身不发系统命令。

脚本收到的 `data.services` 每个域最多 64 条，截断时完整就绪状态改为 `partial`。需要自定义按钮和滑块的少量行可用 `List keyed`。完整浏览系统条目使用 `VirtualList`，无需将每一行构造成脚本节点。

### 面板读数和列表身份

- 弹窗和侧栏的 `Slider`、`Progress` 可用 `bind="mediaProgress"`。`Slider` 还支持 `mediaVolume`。`Label` 和 `Heading` 支持 `mediaTime`、`mediaVolumeText`。同时传入初值供编辑器和命令行预览。运行时宿主从本实例已获权的快照更新这些读数。时间线缺失时建议隐藏进度控件，独立音量缺失时禁用滑块。
- `List keyed` 的直接子节点均需 `rowKey`。用字母开头的短标识，如 `"app-" + session.id`，只在同一列表内唯一。控件 `id` 仍需在视图内唯一。保持键稳定可以让焦点和拖动跟随行移动。目标被移除时取消手势。
- 设备音量滑块传 `target={session.id}`，右侧自带百分比读数。宿主核对目标、权限和提交值。此属性与 `bind` 互斥。组件示例见[设备速览](../tools/extension/examples/device-panel/index.tsx)。

### 工作区和活动窗口

声明 `desktop` 并在顶栏调用 `subscribe("desktop")`。`data.desktop` 是只读快照，没有权限时为 `null`。

- `workspaces` 遵循当前桌面的动态工作区设置。每项有从 1 开始的 `index`、名称 `name`、窗口数 `windows` 和 `current` 标志。
- `active` 描述活动窗口。`column` 与 `row` 从 1 开始，不在平铺布局时为 `null`。还可读取 `rows`、`tabbed`、`expanded`、`floating`、`minimized`。没有活动窗口时 `active` 为 `null`。标题沿用 `data.title`。
- `paused` 表示窗口管理是否暂停。快照不含原生窗口句柄。

### 当前媒体与播放控制

[听见](../tools/extension/examples/now-playing/index.tsx) 在顶栏显示简短标题，弹窗与侧栏共享播放器快照。工作台和命令行预览使用固定样例，点击播放控件不会改变样例或系统播放器。

- `data.player` 在无权限、无曲目或无播放中或已暂停会话时为 `null`。可用时含 `title`、`artist`（可能为空）、`playing`。不要拆分 `data.media` 获取作者。
- `positionMs` 和 `durationMs` 使用相对开始时间的毫秒数。无有效范围时均为 `null`。播放中由宿主按系统时间线、更新时间和速率估算，暂停时停止推进。
- 根据 `canPrevious`、`canToggle`、`canNext` 决定显示哪些按钮。通过 `onPress={() => controlMedia("toggle")}` 请求播放或暂停，另有 `"previous"` 与 `"next"`。与 `request` 共用单次手势限额，无需 `actions`。桌面只操作当前 Windows 媒体会话，会话、曲目或能力变化会使旧请求失效。指令异步执行，界面以接下来的快照为准。

#### 媒体动作回执

`data.mediaResult` 仅向发起操作的实例提供最近一次进入媒体服务的请求结果，约 3 秒后清空。等待中、无结果或无授权时为 `null`。预览和未通过手势校验的输入不会产生回执。

- `command` 为 `"previous"`、`"toggle"`、`"next"`、`{ seek: 50 }` 或 `{ volume: 72 }`，数值为提交的百分比。
- `status` 为 `accepted` 时系统已接受请求，实际位置和音量仍以 `data.player` 为准。播放器拒绝、目标已变化、能力不可用和执行出错分别为 `rejected`、`stale`、`unavailable`、`failed`。队列已满、调节被合并和等待超时分别为 `busy`、`superseded`、`timeout`。请勿自动重试。

#### 媒体滑块

- `player.canSeek` 为真时，用 `onChange={value => controlMedia("seek", value)}` 请求按整段时长百分比跳转。宿主换算为系统时间，限制到播放器报告的可跳转区间。没有可靠区间时显示只读进度，没有时长时隐藏时间线。
- `player.volume` 为 0–100 的整数，使用 `onChange={value => controlMedia("volume", value)}`。该字段与系统音量文字 `data.volume` 独立。没有授权或不能唯一匹配可调输出会话时返回 `null`，可禁用滑块并显示「—」。0 表示音量为零。
- 两种操作都只能提交当前滑块的原始整数值。一轮手势最多发出一条指令。宿主分别合并两种调节，批次至少间隔 60 毫秒。拖动时手柄先跟随输入，读数以系统快照为准。工作台与 CLI 可用 `data.preview` 分支将模拟值存进 `state`。
- `player.volumeStatus` 为 `ready`、`inactive`、`ambiguous` 或 `unavailable`，分别表示可调、会话闲置且无法确定恢复目标、匹配不唯一、未找到或无法访问。`player.defaultOutput` 表示是否使用默认多媒体输出，无法判断时为 `null`。没有 `media_volume` 权限时两项均为 `null`。
- 宿主核对当前媒体来源，使用应用标识、Windows 登记的程序路径或完整可执行文件名匹配各设备的音频会话。优先采用唯一活动会话。播放器已暂停且只有一个明确归属的闲置会话时仍可调节。写入前重新检查播放器、会话实例、活动状态与输出设备。音量作用于整个音频会话，可能包含同一应用的多路声音，无法保证按浏览器标签页隔离。不会调整设备主音量或解除静音。

### 命名面板与锚点

可以给弹窗和侧栏各声明一个 `Panel` 根节点。下面的入口用两个独立的顶栏按钮按名称切换视图。需要在清单中声明 `actions` 并获得授权。

```tsx
export default function Widget({ ui, surface, togglePanel, data }: WidgetContext) {
    const { Panel, Row, Button, Heading, Label } = ui
    if (surface === "bar") return <Row>
        <Button id="clock" onPress={() => togglePanel("time")}>时钟</Button>
        <Button id="date" onPress={() => togglePanel("day")}>日期</Button>
    </Row>
    if (surface === "popup")
        return <Panel id="time" anchor="end"><Heading>{data.time}</Heading></Panel>
    return <Panel id="day" anchor="start"><Label>{data.date}</Label></Panel>
}
```

- `id` 在当前实例的两处视图中唯一。使用 1–24 个小写字母、数字、短横线或下划线，以字母开头。面板需要包含内容，不可嵌套或放在顶栏。
- 弹窗的 `start`、`center`、`end` 分别对齐入口左边、中线、右边，默认居中。侧栏的 `start` 和 `end` 分别停靠在工作区左侧和右侧，默认靠右。宿主会在顶栏所在屏幕的可用范围内定位。
- `togglePanel(id)` 按本帧声明解析，和 `request`、`controlMedia` 共用一次手势的动作额度。工作台和命令行不会打开系统窗口。使用系统配置的左键弹窗、右键侧栏与悬停无需额外申请 `actions`。
- 工作台预览日志显示名称与对齐方式。CLI 返回的 `panels` 记录命名视图。事件可以使用 `"surface":"panel:time"` 指定目标，或在 visibility 事件中传入 `"panel":"panel:day"`。脚本内的 `surface` 和 `data.panel` 仍使用物理视图名。

### 悬停预览与点击固定

在工程的 `manifest.toml` 顶层声明 `hover_popup = true`。默认关闭。实例需要已授权运行，左键动作设为弹窗，并返回非空的 `popup` 视图。纯悬停只会改变面板可见性，不会派发点击事件或授予媒体控制手势。

- 指针在同一顶栏入口停留约 250 毫秒后显示预览，不抢走应用焦点。离开入口和面板约 350 毫秒后收起。回到任一处或拖动时取消关闭计时。
- 左键点入口会将弹窗固定在原位，顶栏下沿显示强调线。移开指针后保持展开，切到其他窗口、再点入口或按 Esc 时关闭。顶栏内有独立动作的按钮仍执行自己的动作。
- 弹窗默认隐藏标题栏。右键动作设为侧栏时可直接停靠，也可在「设置 → 桌面 → 面板」开启「弹窗标题栏」后点击图钉。侧栏失焦后保持打开，可点击取消固定或关闭。

预览与固定弹窗共用 `popup`，停靠后切换到 `sidebar`。工作台与 CLI 可检查这两个视图，实际指针、窗口焦点和延时由桌面宿主管理。

## 分享与版本

「编辑组件 → 管理 → 导出扩展包」生成根目录直接含清单的 ZIP 文件，后缀为 `.lattide`。请先检查 README 和源码中的私人信息。扩展包包含作者声明的参数与默认值。个人参数、运行状态、本机授权与真实数据留在本机。

[主配置](configuration.md)只引用本机快照，位于配置旁的 `extensions/<id>/<revision>/`。内容标识覆盖文件名和原始内容，包括 README。每次加载都会核对编译结果，版本号相同也不能沿用被修改文件的授权。不同版本分别存储。

### 滚轮调节扬声器

控制中心示例在顶栏根节点 `<Row volumeWheel={primary.id}>` 声明当前默认输出。只有真实滚轮手势、启用的实例、有效的默认输出、`audio` 和 `audio_control` 授权同时满足才调音。已有的滚轮动作优先。每格沿用内置音量步长，连续滚动按设备最新读数累加，默认输出变化后丢弃原设备的排队请求。面板可在输出滑块上同时声明 `target={primary.id} volumeWheel={primary.id}`，滚动按滑块路径提交，模拟预览不写设备。仅在音量可用时提供设备 ID。

### 更新和移除

1. 保存设置和工作台草稿。打开要更新的实例，选择「属性 → 从扩展包或目录更新」，选取 `.lattide` 文件或工程的 `manifest.toml`。新工程必须与当前实例具有相同的扩展 ID。
2. 核对说明、源码和权限。工作台按语义化版本标明升级、降级或同版替换，并列出新增和移除的权限。仅构建元数据变化按同版替换处理。回退时选择之前保留的可信扩展包。选取文件不会启动脚本。确认来源可信后运行隔离预览。更新需要重新授权，也可以先保存为未启用。关闭未保存的草稿可取消更新。
3. 保存后仅替换所选实例，保留符合新约束的参数。若配置或原快照被其他程序修改，先备份草稿，再重新打开工作台核对。请将源码工程与安装目录分开。

保存更新或删除实例时，应用会检查旧快照的引用。仍有其他实例使用的版本会保留，包括停用的实例。只有带管理标记、内容完整且没有额外文件的无引用快照才能回收。中途取消导入遗留的快照可用 [prune](../tools/extension/README.md#回收安装快照) 检查。

## 运行限制和故障恢复

编译器 `lattide-ext` 与宿主 `lattide-tsx` 放在应用程序旁。每个运行实例有独立宿主。脚本接口不提供文件、网络、启动程序或异步任务。进程使用当前用户身份运行，没有额外的 Windows 权限沙箱。

普通脚本和扩展合计最多同时启用 8 个。工程最多 128 个文件，单文件 128 KiB，合计 1 MiB，编译结果最多 256 KiB。每个视图最多 6 层、128 个节点，三视图合计最多 64 KiB。单次 JavaScript 执行预算为 100 毫秒，堆上限 4 MiB，TSX 宿主栈上限 512 KiB，状态上限 4 KiB。组件辅助函数的调用深度与输出节点层数分别受限。普通脚本的栈上限仍为 256 KiB。

工作台运行预览期间，修改模块会先检查新版本首帧。工程 ID、版本和权限不变时沿用预览状态。编译失败或首帧报错时保留上一次可用的画面。停止预览可清空模拟状态。桌面端在权限和来源授权不变时，等候新版本首帧通过检查再切换。撤销授权会停止实例。文件校验失败时，从可信工程重新导入并核对权限。
