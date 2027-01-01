# 构建、验证与发布

[项目首页](../README.md) · [架构](architecture.md) · [设置设计](DESIGN.md) · [候选版核对](#候选版核对)

## 从源码构建

设置程序使用 `nsh 0.11.0` 与仓库内置快照 `vendor/nsh-ui`，无需额外拉取同级目录。使用支持本仓库锁文件和依赖的 Rust stable、Windows MSVC 工具链及 SDK，或在 WSL 使用 `cargo-xwin` 和 `llvm-rc`。五个可执行文件共用[三列扬帆图标](../assets/brand/)，图标随构建嵌入。

Git 将源码和嵌入程序的 TOML 检出为 LF，将 Windows 脚本检出为 CRLF。已有工作目录可用 `git ls-files --eol -- lattide.toml tools/settings-smoke.ps1` 检查，预期分别为 `w/lf` 和 `w/crlf`。若旧副本仍沿用本机换行设置，可在拉取更新后用 `git worktree add --detach ../lattide-check HEAD` 建立干净副本，原目录的改动会保留。

[CI](../.github/workflows/ci.yml) 在推送到 `main`、提交 PR 或手动触发时检查换行和 Rust 格式，在 Linux 和 Windows 上运行 Clippy、工作区测试、构建及独立 TSX 宿主预览测试。Windows 使用 PowerShell 7 检查脚本语法、UI 自动化辅助程序、离线诊断脚本、默认配置和构建状态协议。需要交互桌面的测试请在本机运行。

### Windows 11 x64

从仓库根目录在 PowerShell 7 中执行。构建完成后，进入 `target\release` 按[首次运行](../README.md#在-windows-11-x64-试用)启动演示。

```powershell
cargo build --workspace --release --locked
```

要校验仓库的默认配置并保留当前 PowerShell 会话的配置路径，可执行下列命令。通过 WSL 共享目录运行时，`ProviderPath` 可以将实际文件路径传给 Windows 程序。

```powershell
$previous = $env:LATTIDE_CONFIG
try {
    $env:LATTIDE_CONFIG = (Resolve-Path .\lattide.toml -ErrorAction Stop).ProviderPath
    $check = Start-Process .\target\release\lattide.exe -ArgumentList check -NoNewWindow -Wait -PassThru
    if ($check.ExitCode -ne 0) { throw "默认配置校验失败" }
} finally {
    $env:LATTIDE_CONFIG = $previous
}
```

### Linux 与 WSL

Linux 可运行跨平台检查。桌面管理需要 Windows。以下命令从仓库根目录运行，先构建调试程序以供独立宿主测试使用。

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --workspace --locked
RUST_TEST_THREADS=1 cargo test --workspace --locked
cargo test -p lattide-ext --locked --test cli -- --ignored
```

工作台预览还需将 `studio_preview` 测试程序与 `lattide-ext`、`lattide-tsx` 放在同一临时目录，使用独立的 `LATTIDE_CONFIG` 运行。可直接使用 [CI 的 Python 步骤](../.github/workflows/ci.yml)。

已配置交叉编译工具链时，可在 WSL 构建 Windows x64 版本。产物位于 `target/x86_64-pc-windows-msvc/release`。

```bash
cargo xwin clippy --workspace --all-targets --target x86_64-pc-windows-msvc --locked -- -D warnings
cargo xwin build --workspace --target x86_64-pc-windows-msvc --release --locked
```

## Windows 桌面验证

离线诊断可运行 `pwsh -NoProfile -File .\tools\health-smoke.ps1`。运行交互检查前，请保存草稿、正常退出日用管理器并关闭独立面板，保持屏幕解锁。以下命令使用 Windows 原生构建目录。交叉编译时请改用上面的产物目录。

`settings-visual.ps1` 把设置程序、扩展工具和 TSX 宿主复制到临时目录，使用独立配置和 Windows UI 自动化，截取 1024pt 与 390pt 窗口下的明暗页面、125% 文字、校验和确认状态。无需启动或停止管理器。

`settings-smoke.ps1` 使用临时配置，默认在 `.tmp/artifacts/screenshots/settings/` 保存明暗两套设置截图。可用 `-Screenshots` 指定输出目录。长页面按可见高度分段保存，文件名包含子页标识、续图序号和明暗模式。

```powershell
$bin = '.\target\release'
$verify = Start-Process "$bin\lattide.exe" -ArgumentList verify -NoNewWindow -Wait -PassThru
if ($verify.ExitCode -ne 0) { throw "桌面验证失败" }
.\tools\demo-smoke.ps1 -Bin $bin
.\tools\build-protocol-smoke.ps1 -Bin $bin
.\tools\build-status-smoke.ps1 -Bin $bin
.\tools\theme-smoke.ps1 -Bin $bin
.\tools\forms-smoke.ps1 -Bin $bin
# 从前台 PowerShell 7 运行，测试窗口需依次获得焦点
.\tools\pages-smoke.ps1 -Bin $bin
.\tools\layout-smoke.ps1 -Bin $bin
.\tools\tabs-smoke.ps1 -Bin $bin
.\tools\overview-smoke.ps1 -Bin $bin
.\tools\widget-editor-smoke.ps1 -Bin $bin
.\tools\studio-smoke.ps1 -Bin $bin
.\tools\tsx-smoke.ps1 -Bin $bin
.\tools\settings-visual.ps1 -Bin $bin -Screenshots .\.tmp\artifacts\screenshots\visual
.\tools\settings-smoke.ps1 -Bin $bin
.\tools\shortcuts-smoke.ps1 -Bin $bin
.\tools\custom-widget-smoke.ps1 -Bin $bin
.\tools\widget-feed-smoke.ps1 -Bin $bin
.\tools\launcher-icons-smoke.ps1 -Bin $bin
.\tools\utility-smoke.ps1 -Bin $bin
```

另按[验证桌面行为](usage.md#验证桌面行为)分别检查布局、正常重启、异常恢复和多屏。模拟拓扑变化与物理插拔应分开记录。

## 日常诊断

以下脚本用于观察运行中的桌面管理器。在分享报告或截图前，先检查路径、窗口内容和设备信息。

桌面模式每五分钟将本地资源计数写入 `%LOCALAPPDATA%\Lattide\health.csv`，其中不包含窗口标题。

在源码目录用 PowerShell 7 运行 `./tools/watch-resume.ps1`，可在解锁、唤醒或显示设置变化后等待 5 秒，检查多屏布局是否与系统显示器一致（`LayoutReady`）、主屏有无变化（`PrimaryChanged`），以及可见顶栏是否重复、越界或缩放不符（`BarErrors`）。全屏应用可以隐藏所在屏幕的顶栏。脚本不触发锁屏、休眠或显示设置变化。

用 `./tools/watch-resources.ps1 | Export-Csv resources.csv -NoTypeInformation` 采样后，运行 `./tools/resource-report.ps1 -Resources resources.csv` 按分辨率、DPI、窗口、可见顶栏和扩展宿主数量比较资源变化。报告中的 `HealthWindows` 取自最近的健康记录，`LayoutWindows` 是采样时当前虚拟桌面的跨屏窗口总数。两个采样脚本默认观察 8 小时，支持 `-Seconds` 指定时长，若安装在其他目录可用 `-Bin` 指定程序目录。

## 候选版核对

1. **确定版本。** 在[工作区清单](../Cargo.toml)设置完整的预发布版本（如 `0.2.0-rc.1`），同步 `Cargo.lock`。用 `cargo metadata --locked --no-deps --format-version 1` 核对各成员。示例扩展的版本、[扩展 API 和进程协议](../tools/extension/README.md#发布前检查)分别管理。
2. **核对说明。** 更新[变更记录](../CHANGELOG.md)和首页状态，写明目标平台、完整版本、变更、升级路径和已知限制。记录候选提交，核对该提交的 Windows 和 Linux CI。当前工作流执行构建和测试，不会随标签发布安装包。
3. **准备分发文件。** 从同一次 Windows x64 Release 构建收集[五个程序](../README.md#在-windows-11-x64-试用)。附上[项目许可证](../LICENSE)，核对[共享界面组件声明](../vendor/nsh-ui/NOTICE)、[脚本运行时声明](widgets/licenses.md)和实际依赖的其他许可文件。个人配置、授权、快照、调试文件和测试日志留在本机。
4. **从成品复测。** 解压到新目录，核对两个 `--version` 输出。按首页从空配置启动演示、退出，再验证日用模式、更新和恢复。检查设置、工作台预览、扩展授权撤销与预设导入。记录实测的 Windows 版本、屏幕和设备条件，单独列出跳过或未覆盖的场景。
5. **核对发布页。** 最终包生成后用 `Get-FileHash -Algorithm SHA256` 计算文件摘要，核对下载文件名、版本、标签目标提交与摘要，写明实际签名情况。发布 RC 时选择预发布标记。
