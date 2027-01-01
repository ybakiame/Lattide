# Lattide 扩展开发工具

在仓库根目录构建。将 `lattide-ext` 和 `lattide-tsx` 放在一起，Windows 文件名带 `.exe` 后缀。工作台和桌面管理器也使用这两个程序。

```sh
cargo build --locked --workspace
mkdir -p .tmp
./target/debug/lattide-ext new .tmp/clock org.example.clock
./target/debug/lattide-ext check .tmp/clock
./target/debug/lattide-ext compile .tmp/clock
./target/debug/lattide-ext render .tmp/clock
./target/debug/lattide-ext pack .tmp/clock .tmp/clock.lattide
./target/debug/lattide-ext check .tmp/clock.lattide
./target/debug/lattide-ext install .tmp/clock.lattide .tmp/installed
```

要在桌面使用，请在组件库选择「导入组件」，打开 `.lattide` 或目录中的 `manifest.toml`。参见[工作台与授权](../../docs/tsx.md)。

## 外部编辑器

用「听见」练习时先复制工程，以下命令从仓库根目录运行。若之前已复制，请选择新的目标目录。

~~~sh
mkdir -p .tmp
cp -R tools/extension/examples/now-playing .tmp/listen
./target/debug/lattide-ext vscode .tmp/listen
code .tmp/listen/Lattide.code-workspace
~~~

命令生成工作区文件、`tsconfig.json` 和 `lattide.d.ts`。已有文件内容不同就停止，不覆盖个人配置。三者均无需打包。工作区任务记录本机 CLI 的绝对路径，移动工具后请更新任务路径，或备份并移走工作区文件后重新生成。

在 VS Code 按 Ctrl+Shift+B 运行「检查」，从「问题」面板跳转到报错文件。通过「运行任务」选择「编译」「模拟预览」「交互预览」或「监听与交互」。预览只对可信工程手动运行。交互任务可在终端逐行输入下文的 JSON 事件。任务读取已保存的文件，使用模拟数据，不授予桌面权限。编辑器类型检查由 TypeScript 提供。

- `check` 接受工程目录、`manifest.toml` 或 `.lattide` 包，检查依赖和编译结果，显示版本、API 和构建摘要。检查包无需解包到安装目录。`compile` 成功时标准输出为单行 JSON，含 `protocol`、`extension`（id、version、revision、permissions，可选 hover_popup）、`assets` 和编译后的 `module`。失败返回非零退出码，标准输出含 `error`、`file`、`line`、`column`。语法错误行列从 1 起，列按 UTF-16 计数。缺少定位信息时使用首行首列。
- `render` 和 `preview` 输出顶栏、弹窗和侧栏的首帧 JSON 节点，使用模拟数据和默认参数。**只对可信源码执行。** QuickJS 独立进程使用当前用户权限，没有系统级权限沙箱。预览不会执行桌面动作。
- 这四个命令可用 `-` 代替目录，从标准输入读取 JSON 对象，键为包内相对路径，值为文件全文。适用于未保存的编辑器缓冲区，请只传工程所用的文件。
- `new`、`pack`、`install` 拒绝覆盖已有目标。`install` 将源码解包到指定根目录下以扩展 ID 命名的子目录，不会添加桌面实例或授权。检查和安装均不运行扩展脚本。

### 浏览本地扩展包

`lattide-ext list <目录>` 只检查目录顶层的 `.lattide` 文件，不安装、不授权、不执行脚本。使用 `--json` 读取 `packages`、`issues` 和 `truncated`。结果按扩展 ID 分组，同组按语义化版本降序排列。同一版本的不同文件均保留，内容摘要可用来核对副本。扫描上限为 4096 个目录项和 128 个候选包。链接、损坏包和不支持的 API 不进入可选列表。需要编译验证时对具体包运行 `check`。

### 维护本地审核索引

在需要人工审核的目录顶层放置 `lattide-index.toml`。未提供索引时保持普通目录浏览。索引由目录维护者发布，Lattide 不验证维护者或作者的身份，不访问来源地址，也不会自动授予权限。请从可信渠道获取目录和索引，并核对更新时间。

1. 运行 `lattide-ext index ./packages ./draft.toml`。选择新的输出文件，命令不会覆盖已有文件。查看标准错误里的跳过项。扫描不完整时不生成草稿。新内容一律为 `pending`，同一内容的多个文件共享一条记录。再次生成时读取目录当前的索引，保留以前的审核决定和已删除包的撤回记录。
2. 用 `check` 对照可信源码和包的内容摘要、权限和 API，人工审阅代码与来源。`check` 可用于待审包，只做编译检查。不要在审阅前运行预览。填写草稿顶层的 `maintainer` 和 `updated`（如 `"2027-01-01"`），以及对应 `[[entries]]` 的 `author` 和 `source`。确认后将 `status` 改为 `"reviewed"`。保留工具生成的 `[entries.extension]`，其中包含版本、内容摘要及所需权限。
3. 先在临时目录用草稿作为 `lattide-index.toml` 测试 `list --json`，确认可选包、索引和提示。备份旧索引后整体替换它。每次发布手动更新日期。索引最多 128 项、128 KiB，拒绝链接、重复摘要和无效条目。索引无法读取时，目录和单包导入都会报告错误。
4. 撤回时把对应条目的 `status` 改为 `"withdrawn"`，填写 `reason`，再发布更新。撤回以内容摘要为单位，同版重新构建的包需要独立审核。已安装实例保持原有状态，用户可在工作台浏览该目录时查看撤回提示并决定停用或更换版本。

有索引时，`list --json` 额外返回 `index`。`packages` 仅列出与已审记录完整匹配的包。待审、撤回、缺失或不匹配的包会在 `issues` 中说明。组件库、工作台的单包导入与目录选择、命令行 `install` 使用相同审核条件。确认目录选择时再次核对索引和包的内容。规则仅适用于当前目录的包，单独复制包或直接打开源码工程不会携带索引。离线副本需自行同步新索引，无法获知尚未同步的撤回决定。

### 发布前检查

1. 在空目录执行上面的命令，使用自己的 ID 和工程。对准备分发的包运行 `check`，再用 `install` 解到空目录。核对源工程与解包目录的 `compile` 输出，`extension.revision` 应相同。
2. 仅对可信工程运行 `render`。核对三个视图和交互，随后在工作台用独立实例验证权限变化、撤销和[版本回退](../../docs/tsx.md#更新和移除)。
3. 清单中 `version` 是作者提供的扩展版本。`api` 是公开的扩展接口版本。`compile` 输出的 `protocol` 当前为 `{"api":2,"wire":1}`，其中 `wire` 是进程间协议。桌面先核对编译器版本和内容摘要，再等待宿主确认相同协议，确认前不发送桌面状态。协议不匹配时，请成套更新桌面、工具和宿主。扩展作者无需在清单中填写 `wire`。

### 交互预览

运行 `lattide-ext render <可信目录> --events` 后，先读取标准输出中的一行首帧。之后每次向标准输入写入一行 JSON，读取一行更新后的画面。关闭输入结束进程。此模式用目录读取源码，标准输入专供事件。以下两行可用[潮汐计数](../../docs/widgets/pulse/index.tsx)验证。

```jsonl
{"event":"button","surface":"popup","button":1}
{"event":"render","surface":"sidebar","settings":{"target":12}}
```

第一条点击弹窗的第一个按钮，第二条修改目标并刷新。侧栏和弹窗共享计数，参数按清单校验，动作请求会被丢弃。重启命令会清空预览状态。事件名和编号见[扩展 API](../../docs/tsx.md#数据事件和权限)。

可发送 `{"event":"visibility","surface":"bar","panel":"popup"}` 模拟展开弹窗，传入 `"sidebar"` 模拟侧栏，传入 `null` 模拟关闭。发送 `{"event":"media","surface":"bar"}` 可检查媒体事件处理。命令行预览只响应输入，使用固定媒体样例，不订阅系统会话。

### 监听开发目录

运行 `lattide-ext watch <可信目录>`，首次编译和后续保存都会输出单行 JSON，新画面带 `revision`。以 Ctrl+C 停止。命令约每 350 毫秒比较一次清单、README、入口及其依赖的内容。没有变化时跳过编译。每次变更都重新解析依赖，未引用的文件不会加入工程。

要同时测试点击和参数变化，运行 `lattide-ext watch tools/extension/examples/now-playing --events`。这种模式下标准输入关闭时退出。以下示例展开弹窗并点击播放按钮，再将播放进度调到一半、模拟音量调到 72%。弹窗与侧栏共享这些值。

```jsonl
{"event":"visibility","surface":"bar","panel":"popup"}
{"event":"button","surface":"popup","buttonId":"toggle"}
{"event":"slider","surface":"popup","slider":{"id":"position","value":50}}
{"event":"slider","surface":"sidebar","slider":{"id":"volume","value":72}}
```

`render --events` 同样支持 `buttonId`。若同时提供 `button`，优先使用标识。编辑器应持续读取输出，监听模式下源码变化和交互都可能产生画面。返回 `error` 时，`retained: true` 表示上一版仍在运行。修复并保存后会自动重试。

新版本通过三个视图的首帧校验后才切换。工程 ID、版本和权限相同时保留预览状态、当前面板及仍有效的参数。发生改变时重新初始化。预览只使用模拟数据，不会替换桌面已授权的源码。要在桌面运行，请重新导入并核对授权。

## 当前媒体示例

[听见](examples/now-playing/README.md) 通过公开 API 获取 Windows 当前媒体信息和播放状态。用 `lattide-ext render tools/extension/examples/now-playing` 预览固定样例。授权加入桌面后才能控制真实播放器。

## 工程约定

- [听见](examples/now-playing/index.tsx) 展示媒体绑定、封面与播放控制。[控制中心](examples/control-center/index.tsx) 展示按设备身份调音、搜索、切换页面和虚拟列表。[系统负载](examples/system-monitor/index.tsx) 使用 CPU 和内存采样绘图。三者都可用 `render`、`watch`、`pack` 验证。预览只提供模拟数据。
- [默认模板](template/index.tsx) 提供一个时钟。查看[控制中心示例](examples/control-center/index.tsx)了解如何复用子组件、导入 TS 工具函数和读取参数。可直接运行 `./target/debug/lattide-ext preview tools/extension/examples/control-center`。
- [命名面板](../../docs/tsx.md#命名面板与锚点)使用 Panel 根节点。render 和 watch 返回的 panels 列出当前名称和锚点，事件可以用 panel:名称 选择视图。
- 包内图片在清单顶层使用 `assets = ["assets/art.png"]` 显式声明。只允许 PNG、JPEG，详见[主题与包内图片](../../docs/tsx.md#主题与包内图片)。
- [manifest.toml](examples/control-center/manifest.toml) 必须指定小写域名形式的 ID、名称、语义化版本、整数 `api = 2` 及 `entry = "index.tsx"`。声明 `hover_popup = true` 可启用[悬停预览与点击固定](../../docs/tsx.md#悬停预览与点击固定)。可选的 `permissions` 数组接受 desktop、system、media、media_control（需 media）、media_volume（需 media 和 media_control）、feed、actions、storage，以及 [Windows 系统服务权限](../../docs/tsx.md#数据事件和权限)，仅声明需求。可选的 `[[settings]]` 使用[组件参数](../../docs/widgets.md#组件设置)的字段和校验规则。用户授权、实例值和状态不能写入清单。
- 入口默认导出同步函数。预览传入 `surface`、`data`、`settings`、`state`、`event`、`button`、`slider`、`request` 和 `ui`。从 `ui` 解构 Row、Column、List、Label、Heading、Button、Divider、Icon、Progress、Cover、Slider。默认首帧只触发初始化与重绘。对三个视图分别返回合适内容。
- 只支持包内相对静态导入，写明 .ts 或 .tsx。使用正斜杠，文件名由 ASCII 字母、数字、点、连字符与下划线组成，避免隐藏文件、系统保留名和大小写冲突。包内路径最多 180 字节、12 段，每段最多 80 字节。禁止目录链接、动态导入、require、import.meta 和外部依赖。
- .lattide 是根目录直接含清单的 ZIP。打包仅收录清单、可选的 README.md 和从入口静态引用的 UTF-8 源码。请检查这些文件中是否有私人信息。安装拒绝额外条目。至多 128 个文件，单文件 128 KiB，解压合计 1 MiB，压缩包 2 MiB，编译结果 256 KiB。
- `check` 检查清单、依赖和 NSH 构建。完整 TypeScript 类型检查、运行时返回值和系统服务不在静态检查范围内。

## 验证

构建工作区后，运行 `cargo test --locked -p lattide-ext -- --include-ignored` 覆盖真实宿主往返。

## 回收安装快照

保存并关闭编辑中的草稿后，运行 `lattide-ext prune <主配置文件路径>` 列出可回收的安装快照。检查路径，确认后追加 `--apply` 才会删除。命令与配置写入共用目录锁。检查范围包括同一目录的其他 TOML 配置。请勿让目录外的配置共用这个快照根目录。

仅回收宿主管理且无引用的完整快照。手工添加的文件、内容差异、缺失的管理标记或链接会阻止清理。作者工程和 CLI 解包目录请自行保管。
