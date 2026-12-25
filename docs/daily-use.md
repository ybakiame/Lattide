# NHWM v0.1 日常试用验收

第一轮只使用主显示器，不覆盖手势。先记录一个完整工作日，再连续试用七天。只有实际使用者能确认是否需要频繁退出及应用是否可用。自动测试仅为试用前检查。

## 窗口交互检查

1. 在 Chrome 和终端分别拖动标题栏和左右边缘，停住三秒再松手。检查停顿时没有回弹，松手时没有残影，平铺列宽保留。切换浮动后再做一次。
2. 单列用 Ctrl+Alt+Shift+L 靠右，H 靠左。同列堆叠后用 Ctrl+Alt+M 铺满当前窗口，再按检查原列宽和行高。
3. 打开设置调整「窗口圆角」，检查描边和背景边缘。点击其他普通应用，确认设置及快捷键总览仍在上方。
4. 默认列宽设为 50%，开启「按页排列」，依次打开四个独立窗口。按 Ctrl+Alt+PageUp 和 PageDown，确认两页分别显示 1、2 和 3、4，工作区编号不变。
5. 从任务栏最小化第一个窗口，切到其他列或工作区，再从任务栏激活它。确认窗口回到原列并得到焦点，视口随之切回。浮动窗口还原后应保持浮动。
6. 更改翻页快捷键，确认状态栏仅回显实际生效的组合和动作。播放支持 Windows 媒体控制的歌曲，检查曲名、暂停、继续、切歌和退出播放器后的收起行为。分别关闭回显和媒体控制，检查两项互不影响。
7. 只给工作区 1 开启智能填充。连续打开四列，确认前三列按左一右二排列，第四列独占下一页。拖动调整后切回连续模式，核对原列宽和顺序。
8. 同列窗口在标签模式下用 K、J 切换。用 B 返回上个工作区，U 返回上个平铺窗口，F 在浮动和平铺之间来回聚焦。用 O 搜索并跳转到其他工作区。以上动作均先按 Ctrl+Alt，以快捷键总览的实际注册为准。
9. 将一个后台打开的应用规则指向第二个工作区，设定标题筛选。确认其他同名进程不受影响。用 `nhwm.exe watch` 检查切换事件不含窗口标题，退出管理器时订阅结束。

10. 关闭状态栏，把四个测试窗口分成两个标签列。在两列间来回点击，检查各自保持的标签。拖动换序后打开概览，核对列内序号与选中项，搜索并切换到隐藏标签。拖出标签拆列，确认相邻列不受影响。
11. 在「窗口 → 全局 → 列标签」预览单窗口与多窗口样式，切换堆叠标题、指示条和隐藏并分别保存。检查窗口间距、隐藏时空间释放、铺满及还原，确认键盘和概览一直可用。

## 安全退出和找回窗口

正常退出用 Ctrl+Alt+Q 或设置中的「退出 NHWM」。若管理器意外退出，等待守护进程恢复。两个进程同时退出时，下次正常启动会尝试恢复上一轮的记录。也可在管理器关闭后从安装目录运行以下命令。

```powershell
Start-Process .\nhwm.exe -ArgumentList recover -NoNewWindow -Wait -PassThru
```

先保留 %LOCALAPPDATA%\NHWM\recovery-v1 中的记录。禁止手动把其他窗口的句柄写入记录。恢复只处理身份和标记仍能验证的窗口，无法保证其他权限级别、无响应应用或自行拒绝定位的窗口恢复。

## 验收清单

| 项目 | 日用验收方法 |
| --- | --- |
| 完整工作日 | 保持同一管理器进程连续运行至少 8 小时，确认工作时可操作 |
| 日常开发 | 记录被迫重启及原因，目标为零 |
| 生命周期 | 同列窗口最小化、最大化、关闭、同进程重建后检查位置 |
| 常用程序 | Chrome 多窗口、IDE 项目切换、终端、微信文件对话框 |
| 全屏 | 浏览器 F11、视频全屏和游戏进出，检查状态栏、输入和原布局 |
| 浮动 | Ctrl+Alt+空格切换，自由拖动后跨工作区再返回并恢复平铺 |
| 工作区 | 切换空工作区、移动窗口、Alt+Tab 找回，检查屏幕外窗口 |
| 锁屏解锁 | 手动锁屏再解锁，检查布局、焦点、快捷键与遮罩 |
| Windows 虚拟桌面 | 在两个桌面分别设置不同 NHWM 工作区，Ctrl+Win+← / → 往返 |
| 睡眠唤醒 | 唤醒后检查工作区、焦点、快捷键、遮罩与窗口 |
| 意外退出 | 隔离窗口验证管理器退出和守护进程同时退出 |
| 正常退出 | 检查原位置、透明度、边框恢复 |
| 长期资源 | 对比同等窗口数量下的内存、句柄、GDI 和 USER 对象，检查持续增长 |

## 本地记录

在仓库根目录运行以下示例。每轮运行前在相应的 PowerShell 窗口设置输出目录，以便将采样保存在本地。

```powershell
$out = Join-Path '.tmp\artifacts\logs' (Get-Date -Format 'yyyyMMdd-HHmmss')
New-Item -ItemType Directory -Path $out -Force | Out-Null
```

全桌面模式每五分钟在 `%LOCALAPPDATA%\NHWM\health.csv` 写一条进程资源样本。记录包含 Unix 时间、进程号、运行秒数、采样事件、托管窗口数、工作集字节、句柄、GDI、USER、累计 CPU 毫秒。超过 1 MiB 时保留上一份文件。无联网、无标题、无输入内容。resume 也可能由长时间调度停顿触发。运行秒数和采样间隔不能证明实际使用时间。

出现问题时记录大致时间、操作、是否切换工作区和能否正常退出。不要提供敏感窗口内容。

在源码目录执行 `powershell -NoProfile -File .\tools\health.ps1` 可查看最近一个管理器进程的样本。脚本排除唤醒和超过 330 秒的采样间隔，比较预热五分钟后相同窗口数量的首尾样本。少于两条可比样本时差值留空。不将单次增长直接判定为泄漏。

### 连续运行与中断

`tools/health.ps1 -History` 合并滚动归档和当前日志，按进程逐次展示。重点检查以下字段。

- `LongestContinuousSeconds` 表示最长不中断的采样时段。达到 28,800 秒才会显示 `EightHoursSampled=True`。睡眠、长采样空档或时钟跳变会分段。
- `State` 中的 `StopRecorded` 表示捕获到退出记录。`NoStopRecord` 需要结合系统重启、进程状态和实际操作排查，不足以判定崩溃。`SampleOverdue` 表示进程存在但最近采样超过 330 秒，锁屏期间也可能出现。
- `AverageCpuOneCorePct` 按一个逻辑处理器归一化，排除中断间隔。比较资源变化时要结合窗口数量和当前负载。
- `tools/inspect-desktop.ps1` 只读核对管理器、目标进程的创建时间及恢复标记，输出应用名、前台状态、位置类别、尺寸和可读的整窗 Alpha。不会切换工作区或记录窗口标题。滚动视口外窗口显示 Offscreen 属于正常现象。Cloaked 表示 Windows 桌面合成器暂时隐藏了窗口，即使坐标在屏内也不计入 Onscreen。Unknown 表示无法确认合成器的隐藏状态。Alpha 空白表示无法读取。

通过 `tools/health-smoke.ps1` 可用临时合成样本验证报告脚本。合成的八小时边界测试不计入日用记录。

### 单独查看一个工作日

按实际使用时间填写起止时间。以下示例使用北京时间，包含开始时刻，不包含结束时刻。

```powershell
.\tools\health.ps1 -History -Since (Get-Date).Date.AddHours(8) -Until (Get-Date).Date.AddHours(18)
```

每个进程单独输出一项。没有区间内样本时没有输出。只计算首尾样本均在区间内的时间段。观察时间以首条和末条样本为准，边界可能各少约五分钟。查看连续时长用 `LongestContinuousSeconds`，查看区间内有记录的退出次数用 `StopsInInterval`。`ProcessHours` 表示进程到区间末条样本时的年龄，`State` 是整段进程记录的最新状态。进程年龄、窗口数和 CPU 不能证明本人在哪段时间使用了应用。

### 七天记录

在同一台机器上汇总指定首日起的七个本地日期。参数省略时展示今天和之前六天。

```powershell
.\tools\trial-week.ps1 -WithLockHistory | Format-Table -AutoSize
```

每行仅统计当日样本，跨午夜的采样间隔不计入任一天。Sessions 是当天留有样本的运行段数，Stops 是记录到的退出次数，包含正常维护退出。LongestSeconds 取当日单个进程的最长连续采样时长，不拼接重启前后的记录。Gaps 包括唤醒及采样间隔异常。Pending 表示日期尚未到来，NoSamples 表示没有记录，InProgress 表示今天有采样，Recorded 仅说明历史日期有记录。EightHours 只反映采样覆盖情况。结合实际使用日期、工作时长和退出原因核对，不跨机器合并。

在采集健康日志的本机加上 `-WithLockHistory`，会从所选首日前七天开始查询当前用户的 Winlogon 记录。新增的 `OutsideKnownLocksSeconds` 表示每天扣除已知锁屏区间后最长的一段连续采样秒数。锁屏前后分开计算，只有锁屏记录时排除后续区间，只有解锁记录时排除之前的区间。当天无样本则留空。若 Windows 未记录锁屏，结果可能包含未识别的锁定时间。该值也可能包含离开电脑的时间，实际工作时长仍由使用者确认。读取从其他电脑复制的健康日志时省略该参数。

### 可选的锁屏和电源观察

在单独的 Windows PowerShell 进程中运行。默认监听八小时，管理器退出时提前结束，不修改锁屏或睡眠设置。

```powershell
.\tools\watch-resume.ps1 | Export-Csv -NoTypeInformation -Path "$out\resume.csv" -NoClobber
```

SessionLock、SessionUnlock、Suspend、Resume 来自 Windows 通知。每五分钟记录一次工作区和窗口数量，解锁或唤醒后约五秒再检查一次，连续通知会合并检查。Inconclusive 表示快照不完整。QuitKeyPublished 只检查管理器发布的退出键状态，仍需实际按快捷键验证响应。通知可能缺失，数量相同也不能证明焦点、排列或视觉效果正常。文件不包含应用名、窗口标题或按键内容。

如实时通知缺失，可运行 `tools/lock-history.ps1`。默认读取今天当前用户的 Winlogon Operational 记录和本机健康日志。用 `-Since (Get-Date).Date.AddDays(-1)` 可指定起始日期。依照 [Winlogon 811 事件参数的社区记录](https://superuser.com/questions/1720495/winlogon-event-id-811-812-event-tags)，将参数 4、5 作为锁屏和解锁提示，取解锁同秒至十秒内的首条恢复记录。ConsistentLifetime 仅说明锁屏前 330 秒内最近的采样与恢复行进程号和计时是否相符。缺少可比较样本时留空。系统未保留该日志、权限不足或没有对应通知时，仍需要结合实际使用反馈验收。

### 对比相同合成负载下的资源

在独立 Windows PowerShell 中运行，默认每五分钟一条，观察八小时。

```powershell
.\tools\watch-resources.ps1 | Export-Csv -NoTypeInformation -Path "$out\resources.csv" -NoClobber
```

脚本绑定当前管理器和它启动的守护进程，只统计 NHWM 自己的合成窗口和进程资源。Surfaces 包含材质、暗化及描边窗口。圆角半径、可见窗口数和聚焦状态都会影响这个数量。StableCount 表示本次读取前后的合成窗口数相同。先排除 StableCount 为 False 的行，再按 Manager、Guard 和 Surfaces 分组，对照同一时段的 health.csv 确认托管窗口数。比较预热后的私有内存、工作集、句柄、GDI 和 USER 是否持续上升。CpuMs 是累计 CPU 时间，单次增加不能说明存在泄漏。

### 汇总资源观察

在上一步的 PowerShell 窗口中保留 `$out`，用下列命令读取上一步的 CSV 和本机健康日志。可通过 `-Health` 传入另存的 health.csv，同目录的 health.previous.csv 会一并读取。

```powershell
.\tools\resource-report.ps1 -Resources "$out\resources.csv" -Verbose |
    Format-Table Manager, Guard, Windows, Surfaces, Samples, MaxOffsetSeconds, ManagerPrivateBytesDelta, ManagerHandlesDelta, ManagerGdiDelta, ManagerUserDelta
```

每行对应同一运行段中的管理器、守护进程、托管窗口数及合成窗口数。按管理器进程号和时间选择最近一条健康记录，默认最多相差 150 秒。等距有歧义的记录不纳入。MaxOffsetSeconds 表示这组样本的最大时间差，负载频繁变化时可用 `-ToleranceSeconds 15` 收紧匹配。即使匹配，两个时刻的应用和工作负载也可能不同。

预热五分钟内、合成数量不稳定、唤醒、停止或未匹配到的样本会被排除。采样中断超过 330 秒或遇到唤醒时分段。首次和末次记录的差值以 Delta 结尾，私有内存与工作集按字节计。只有一个样本时差值留空，无有效样本时不输出数据。差值用于定位需要检查的时间段，需结合原始时间序列判断增长是否持续。脚本的边界测试可运行 `tools/resource-report-smoke.ps1`。

### 长时间锁屏前后对照

在同一台 Windows 机器上、锁屏前运行。无需修改系统自动锁屏或电源设置。默认运行 16 小时，管理器退出时停止。

```powershell
.\tools\watch-unlock.ps1 | Export-Csv -NoTypeInformation -Path "$out\unlock.csv" -NoClobber
```

脚本在桌面可用时约每五秒将受管窗口状态保留在进程内，桌面不可用期间只检查是否返回。桌面返回约五秒后按窗口接管标记匹配，记录丢失、新增、位置或大小变化、可见状态、前台状态、透明度或圆角变化的窗口数量。输出不含逐个窗口的名称、标记或坐标。Baseline 是最近一次可用快照的时间，差值留空表示无法比较。Unavailable 和 Returned 也可能由安全桌面切换引起，要和 SessionLock、SessionUnlock 及本人操作交叉核对。若解锁后马上切换应用，前台及透明度可能随之改变。锁屏时间不计入实际开发工作时长。

监测还会检查当前 Windows 会话锁定状态。LockedStart 表示启动时已经锁屏，此时只能比较锁定期间与解锁后的状态。lock-history.ps1 的最后一行如果只有 LockHint，表示尚未找到配对的解锁记录。

后续采样将位置、尺寸、透明度和圆角标记的变化数分别写入 Moved、Resized、AlphaChanged 和 RadiusChanged。可运行 tools/watch-unlock-smoke.ps1 验证对照逻辑。


### Windows 虚拟桌面往返

1. 在 Windows 桌面 A 的 NHWM 工作区 2 打开至少三个平铺窗口，调整某一列宽度，向右滚动后记下可见列、聚焦窗口和工作区编号。
2. 按 Ctrl+Win+→ 到桌面 B，切到 NHWM 工作区 1，打开窗口。按 Ctrl+Win+← 返回，核对桌面 A 的工作区、列位置、宽度和焦点。快速往返几次，确认状态栏没有重复、窗口没有消失。
3. 在桌面 A 分别用同列堆叠、Ctrl+Alt+M 铺满及浮动窗口重复，确认恢复状态及浮动位置。最后通过任务视图把一个窗口移去桌面 B，检查 A 没有空列且 B 只接管一次。


### 标题栏兼容复测

多次新建记事本和资源管理器窗口，交替切换焦点、最大化和还原，检查标签页、地址栏、菜单和窗口按钮是否能正常显示和点击。无需关闭未保存的文档。同时检查浏览器、终端的自定义圆角。若复现请记录程序、操作和大致时间，无需提供窗口内容。
