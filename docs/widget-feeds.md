# 给自定义组件发布本地数据

让现有脚本通过 `lattidectl widget publish` 更新顶栏、弹窗和固定侧栏。每个来源只保存最近一次发布的内容。多个组件可以订阅同一来源，例如一个显示同步进度，另一个显示任务详情。

## 接入一个同步任务

1. 在「设置 → 状态栏 → 组件库」选择「新建 → 空白组件」，或在「我的」中编辑已有的普通组件。将顶栏标签设为 `同步 {value} · {status}`。
2. 在「数据」中输入 `local.sync`，点击「应用来源」。确认来源后点击「授权此来源」，在「状态栏 → 权限」中保持「允许外部数据与脚本」开启，保存设置。
3. 在 PowerShell 中运行以下命令。若已将安装目录加入 PATH，也可直接使用 `lattidectl`。

```powershell
$ctl = Join-Path $env:LOCALAPPDATA 'Programs\Lattide\lattidectl.exe'
& $ctl widget publish local.sync '3/4' --status running --detail '正在同步照片' --percent 75 --ttl 120
```

顶栏应显示「同步 3/4 · running」。任务完成后重新发布。需要移除最后一次结果时再运行清除命令。

```powershell
& $ctl widget publish local.sync '4/4' --detail '已同步全部照片' --percent 100
& $ctl widget clear local.sync
```

也可以直接编辑 `lattide.toml`。将以下根字段合并到首个表之前，保留已有组件和来源。例中的左键打开弹窗，右键打开固定侧栏。

```toml
external_enabled = true
widget_sources = ["local.sync"]
widgets = ["custom.sync", "clock"]

[[custom_widgets]]
id = "sync"
name = "照片同步"
label = "同步 {value} · {status}"
width = 180
source = "local.sync"
on_click = "popup"
on_right = "sidebar"
panel = [
  { kind = "heading", text = "{name}" },
  { kind = "text", text = "{detail}" },
  { kind = "progress", text = "{percent}%" },
  { kind = "text", text = "{status}" },
]
```

## 命令与字段

```text
lattidectl widget publish local.ID VALUE [--detail TEXT] [--percent N] [--status STATE] [--ttl SECONDS]
lattidectl widget clear local.ID
```

| 参数 | 模板与脚本字段 | 约束 |
| --- | --- | --- |
| `VALUE` | `{value}`、`data.value` | 必填，非空白文本，最多 128 个 UTF-8 字节 |
| `--detail` | `{detail}`、`data.detail` | 最多 512 个 UTF-8 字节，省略时为空 |
| `--percent` | `{percent}`、`data.percent` | 0–100 的整数，模板中需自行加百分号。省略时模板显示「—」，脚本收到 `null` |
| `--status` | `{status}`、`data.status` | `running`、`success`、`warning`、`failed`，默认 `success` |
| `--ttl` | 有效期 | 1–3600 秒，默认 60 秒。按文件修改时间计时，长任务应在到期前再次发布 |

值和详情限单行，禁止控制字符。选项顺序可调，每项只写一次。发布时整条替换，省略的字段不会沿用旧值。参数错误、来源未授权或配置无效时，命令返回非零退出码并保留已有数据。数据只作为文本和数字传入，不能附加动作、脚本、命令或文件路径让 Lattide 执行。发布的文本中即使含有 `{title}` 也会按原文显示。

## 来源与授权

- 来源名以 `local.` 开头，后接 1–8 个小写英文字母或数字，首字符必须为字母。每份配置最多授权 16 个不同来源。`widget_sources` 默认空，不能重复，也不能使用[构建状态](configuration.md#本地构建状态)已占用的 `build_source`，默认是 `local.build`。
- 组件的 `source` 选择来源，`widget_sources` 控制本机授权。授权对引用该来源的所有组件生效。分享文件保留来源名，不携带授权和发布内容。导入时如果本机已授权同名来源，保存后该组件即可读取它。
- 隐藏或删除最后一个使用该来源的组件会停止读取，仍可离线发布。解除关联只需清空「本地来源」并应用。要停止该来源的读取、发布和清除，在「状态栏 → 权限」中点击「撤销授权」并保存。
- `external_enabled` 默认开启。关闭后会暂停所有外部来源、内置构建状态和组件脚本，同时拒绝两类来源的 CLI 发布与清除。撤销和暂停都会保留文件。如需删除内容，请在撤销前清除。重新授权时仍在有效期内的数据会再次显示。

CLI 按磁盘配置检查授权，管理器按最近成功加载的配置订阅。两者应使用相同的配置路径。授权用于限制 Lattide 接受哪些来源，无法鉴别同一 Windows 用户下的写入程序。避免通过命令行发布密码、令牌等敏感信息。

## 查看诊断

管理器运行时，可在 PowerShell 中查看每个当前被请求的来源。没有请求时，`widget_hosts` 是空数组。

```powershell
(& $ctl status | ConvertFrom-Json).widget_hosts |
    Format-Table source, status, protocol, updated_unix, retries
```

`protocol` 是读取进程协商的协议版本，`updated_unix` 是文件修改时间（Unix 秒），缺失时为 `null`。`retries` 统计当前订阅的重试次数。诊断不含发布内容、文件路径或窗口标题。

| 状态 | 含义与处理 |
| --- | --- |
| `running`、`success`、`warning`、`failed` | 当前有效数据的发布状态 |
| `starting`、`idle` | 正在启动，或尚未发布、已清除 |
| `denied` | 检查全局开关和来源授权。若已有协议版本，请重新发布与此来源匹配的数据 |
| `stale` | 数据已过期。重新发布后恢复，过期期间清空值、详情和百分比 |
| `invalid`、`oversize` | 数据无效或超过 2048 字节。使用 CLI 重新发布 |
| `unavailable` | 无法读取文件，请检查访问权限 |
| `incompatible` | 文件版本或读取协议不支持，请检查发布端与管理器版本 |
| `disconnected`、`timeout` | 读取进程断开或超时，管理器会自动重试 |

每个正在使用且已获授权的来源共享一个独立读取进程，每 500 毫秒采样一次。连续 2 秒没有收到完整数据时，管理器会回收进程，按 0.5–8 秒退避重试。其他来源继续工作。

发布端在当前用户的 `%LOCALAPPDATA%\Lattide` 下为每个来源原子替换一个 `widget-<编号>.json` 文件。编号是 `local.` 后面的标识补零至 8 字节后得到的 16 位小写十六进制编码。设置了 `LATTIDE_CONFIG` 时，文件位于配置文件旁，完整配置路径后追加 `.widget-<编号>.json`。文件格式供内部使用，接入脚本请使用 CLI。
