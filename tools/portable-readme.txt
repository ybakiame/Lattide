Lattide @VERSION@ · Windows 11 x64

安装版和免安装版共用同一套程序，均未签名。请将五个程序保留在同一目录。

首次试用
安装版可从开始菜单打开「Lattide 演示」。也可在程序目录打开 PowerShell，运行 .\lattide.exe demo，仅管理三个演示窗口。
Ctrl+Alt+H / L 左右切换，Ctrl+Alt+O 打开概览，Ctrl+Alt+/ 查看快捷键。
按 Ctrl+Alt+Q 退出。要管理日常窗口，双击 lattide.exe。
Ctrl+Alt+P 打开设置，关闭设置窗口不会退出管理器。

升级与恢复
保存草稿并正常退出旧版，备份配置及其旁边的 extensions 目录。
默认配置为 %APPDATA%\Lattide\lattide.toml。安装版运行新安装器，免安装版解压到新目录。
卸载请使用 Windows 已安装的应用。程序卸载后仍保留个人配置。
如需回退，退出新版后恢复配套的旧程序、配置和扩展。
若异常退出后仍有窗口留在屏幕外，请先等待守护进程恢复。
确认管理器已退出，再运行 .\lattide.exe recover。保留未恢复的记录。

示例组件
在「设置 → 状态栏 → 组件库 → 导入组件」选择 examples 下的 focus.toml
或某一示例目录中的 manifest.toml。隔离预览会执行代码，请先核对来源和权限。
示例不会自动安装或获得授权。

版本文档与故障恢复
https://github.com/ybakiame/Lattide/tree/v@VERSION@
问题反馈
https://github.com/ybakiame/Lattide/issues

项目许可证见 LICENSE，第三方声明见 licenses 目录。
