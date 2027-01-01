# 合成器与系统设备

## 顶栏音量

点顶栏的音量图标。最上方的滑块、静音按钮和滚轮调节默认多媒体输出。若顶栏没有音量，在「设置 → 状态栏 → 编排」添加 `volume`。

- **应用**按实际播放设备分组。每一行是一个 Windows 音频会话，可独立调节或静音。同名会话以序号区分，空闲会话会标注。共用会话的浏览器标签页会一起变化。
- **输出**列出其他可用播放设备。「设为默认」同时请求切换常规和多媒体输出，保留通信角色。指定了独立路由的应用可能继续在原设备播放。切换后请看「应用」中的实际分组。
- 滑块松手时提交。切换默认输出、设备移除或会话重建后，旧滑块可能失效，请在刷新后的列表里重新操作。写入失败时以系统回读为准。Windows 默认设备切换使用可选的非公开 [PolicyConfig 接口](https://zenn.dev/ishizakahiroshi/articles/20260731-audioremote-lan-audio-switch)，若系统不支持或未确认切换，可从齿轮打开「声音设置」。

[听见](../tools/extension/examples/now-playing) 仅控制当前播放器。它使用 `media_volume` 绑定一个可以确认归属的会话。在存在多个匹配来源、无法确认会话或播放器尚未创建音频流时，音量不可调。此时可在合成器中手动选中要调节的会话。进度条取决于播放器提供的时间线和跳转能力，与能否调节音量独立。

## 控制中心

在「系统设备」切换选项卡。权限不足、设备暂时不可用和过期会显示提示。

- **网络**列出活动连接，区分局域网和互联网。「已存 Wi-Fi」按无线网卡列出[已保存的配置](https://learn.microsoft.com/en-us/windows/win32/api/wlanapi/nf-wlanapi-wlangetprofilelist)。可以请求连接或断开，连接结果依据对应网卡的实际状态确认。保存过的网络可能不在附近，成功连接也不保证可以访问互联网。切换 Wi-Fi 可能中断远程连接。添加网络和输入密码请使用 Windows 设置。
- **蓝牙**显示无线电状态和已配对的经典蓝牙及低功耗设备。「管理蓝牙连接」打开 Windows 蓝牙设置，由用户在系统中完成连接、断开或配对。打开设置只确认页面请求已交给系统。设备连接状态和音频输出端点分别刷新，耳机可用后才能在音量面板选择。
- **电源**显示外接电源状态、电量、充电状态及系统可提供的剩余时间。没有电池的台式机仍可查看外接电源状态。未知电量不显示为 0%。

## 扩展接口

[权限表](tsx.md#数据事件和权限) · [类型声明](widgets/lattide.d.ts) · [设备速览示例](../tools/extension/examples/device-panel)

在顶栏渲染时调用 `subscribe("services")`。三个视图使用同一实例的快照。`data.services` 只包含已授权的域，按 `domain` 查找。工作台与命令行仅使用模拟数据。音频、网络、蓝牙和电源的常规采样间隔分别约为 0.5、3、5 和 6 秒，同进程内同域复用采样线程，最后一个订阅实例释放后停止。内置弹窗与管理器运行在不同进程，各自回读系统。

[多文件控制中心](../tools/extension/examples/control-center/index.tsx) 演示应用调节与设备筛选。脚本每域最多收到 64 项，超出上限时正常快照标记为 `partial`。在面板中使用 `VirtualList` 可浏览当前已授权域的完整列表。列表在宿主内筛选和选择，选择不会提交控制动作。

`status` 可以是 `loading`、`ready`、`partial`、`unavailable`、`stale`。只操作当前有效的行。快照超过 12 秒未更新会清空旧行。可空字段的 `null` 表示未知或不适用。名称可能重复，`id` 仅用于标识当前目标，请勿持久化、猜测或按数组下标重建。网络名、设备名和应用名可能包含私人信息，扩展应只申请必要的域。

| 域 | 行类型及主要字段 |
| --- | --- |
| `audio` | `output.primary` 标记默认多媒体输出。`session.output` 引用所属输出的行 ID，`active` 表示会话活跃。两者均提供 `level` 和 `muted` |
| `network` | `profile.primary` 标记默认互联网连接，`profile.active` 表示互联网访问。仅 `wifi` 行可连接或断开，`active` 表示已连接 |
| `bluetooth` | `radio.active` 表示开启，`bluetooth.active` 表示已连接 |
| `power` | `mains.active` 表示接通。`battery` 提供 `level`、`charging`、`remainingMinutes` |

每次用户手势只能提交一个动作，需同时具备该域的读取和控制权限。

| 调用 | 使用条件 |
| --- | --- |
| `controlService("level", id, value)` | 仅在 `Slider.onChange` 中原样传入 0–100 的整数。目标为输出或会话 |
| `controlService("mute", id, muted)` | 设置输出或会话的静音状态 |
| `controlService("output", id)` | 选择一个非默认输出 |
| `controlService("connect", id)`、`controlService("disconnect", id)` | 仅限已保存的 Wi-Fi 配置，状态未知时停用 |
| `controlService("soundSettings")`、`controlService("networkSettings")`、`controlService("bluetoothSettings")` | 打开对应的系统设置页面 |

`data.serviceResult` 是本实例最近一次指令的短期回执，包含 `command` 和 `outcome`。等待期间为 `pending`，确认写入为 `applied`，系统接手为 `opened`，目标变化或排队超时为 `stale`，未确认成功为 `failed`。请以新快照绘制实际值。撤销授权会取消尚未执行的请求，已经交给系统的动作无法撤回。
