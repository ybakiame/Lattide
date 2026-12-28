param(
    [Parameter(Mandatory=$true)][string]$Bin,
    [string]$Screenshots
)
$ErrorActionPreference = 'Stop'
$Bin = (Resolve-Path -LiteralPath $Bin).ProviderPath
. "$PSScriptRoot/test-ui.ps1"
. "$PSScriptRoot/test-widget.ps1"
if (!$Screenshots) {
    $Screenshots = Join-Path $PSScriptRoot '../.tmp/artifacts/screenshots/widget-editor'
}
[void][IO.Directory]::CreateDirectory($Screenshots)
$Screenshots = (Resolve-Path -LiteralPath $Screenshots).ProviderPath

# Every operation is scoped to this test window or its own native file dialog.
# Do not send keystrokes to the foreground, use the clipboard or control the WM.
Add-Type @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class TestDialog {
 delegate bool Callback(IntPtr h, IntPtr c);
 [DllImport("user32.dll")] static extern bool EnumWindows(Callback cb, IntPtr param);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
 [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h,StringBuilder s,int size);
 [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h,Callback cb, IntPtr param);
 [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr h);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr h,uint msg,IntPtr code,string path);
 [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h,uint msg,IntPtr code,IntPtr param);
 public static bool SelectFile(IntPtr dlg,string path){
    IntPtr edit=IntPtr.Zero, ok=IntPtr.Zero;
    EnumChildWindows(dlg,(h,param)=>{
        if(!IsWindowVisible(h))return true;
        StringBuilder buf=new StringBuilder(128); GetClassName(h,buf,128);
        if((GetDlgCtrlID(h)==1001 || GetDlgCtrlID(h)==1148) && buf.ToString()=="Edit") edit=h;
        if(GetDlgCtrlID(h)==1 && buf.ToString()=="Button") ok=h;
        return true;
    },IntPtr.Zero);
    if(edit==IntPtr.Zero || ok==IntPtr.Zero)return false;
    return SendMessage(edit,12,IntPtr.Zero,path)!=IntPtr.Zero && PostMessage(ok,245,IntPtr.Zero,IntPtr.Zero);
 }
 public static IntPtr Locate(uint owner){
    IntPtr found=IntPtr.Zero;
    EnumWindows((h,param)=>{
      uint pid;GetWindowThreadProcessId(h,out pid);
      if(owner==pid && IsWindowVisible(h)){
        StringBuilder buf=new StringBuilder(128);GetClassName(h,buf,128);
        if(buf.ToString()=="#32770"){found=h;return false;}
      }
      return true;
    },IntPtr.Zero);
    return found;
 }
}
'@

function Set-WidgetFile([string]$path) {
    # IFileDialog can expose the native Edit and Button only as UIA panes.
    # Use their fixed Win32 IDs and classes within the test process.
    $saving = !(Test-Path -LiteralPath $path)
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 250
        $handle=[TestDialog]::Locate($p.Id)
        if ($handle -ne [IntPtr]::Zero -and [TestDialog]::SelectFile($handle,$path)) {
            do {
                Start-Sleep -Milliseconds 150
                if ($timer.Elapsed.TotalSeconds -gt 12) {
                    throw "File dialog incomplete, files in private folder: $((Get-ChildItem $temp).Name)"
                }
            } while ([TestDialog]::Locate($p.Id) -ne [IntPtr]::Zero -or ($saving -and !(Test-Path -LiteralPath $path)))
            Start-Sleep -Milliseconds 300
            return
        }
    } while ($timer.Elapsed.TotalSeconds -lt 10)
    throw 'File dialog did not open'
}

function Test-WidgetCount([int]$expected, [int]$enabled) {
    Invoke-WidgetControl 'settings-save'
    $toml = [IO.File]::ReadAllText($env:LATTIDE_CONFIG)
    if ([regex]::Matches($toml,'(?m)^\[\[custom_widgets\]\]').Count -ne $expected) { throw "Expected $expected widgets" }
    if ([regex]::Matches($toml,'(?m)^script_enabled\s*=\s*true').Count -ne $enabled) { throw "Expected $enabled script grants" }
    if ([regex]::Matches($toml,'(?m)^id\s*=\s*"widget(?:_[0-9]+)?"').Count -ne $expected) { throw 'Missing widget ids' }
}

$oldConfig = $env:LATTIDE_CONFIG
$oldAppearance = $env:LATTIDE_APPEARANCE
try {
    foreach ($theme in 'light','dark') {
        $env:LATTIDE_APPEARANCE = $theme
        $temp = Join-Path $env:TEMP ("lattide-editor-" + [guid]::NewGuid())
        [void][IO.Directory]::CreateDirectory($temp)
        $env:LATTIDE_CONFIG = Join-Path $temp 'settings.toml'
        $share = Join-Path $temp 'counter.toml'
        $p = $null
        try {
            $p = Start-Process "$Bin\lattide-settings.exe" -WorkingDirectory $Bin -PassThru
            $timer = [Diagnostics.Stopwatch]::StartNew()
            do {
                Start-Sleep -Milliseconds 150
                $p.Refresh()
                $h = $p.MainWindowHandle
                if ($p.HasExited -or $timer.Elapsed.TotalSeconds -gt 12) { throw 'No editor window' }
            } until ($h -ne [IntPtr]::Zero)
            Start-Sleep -Milliseconds 850
            $root = [Windows.Automation.AutomationElement]::FromHandle($h)
            if ($root.Current.ProcessId -ne $p.Id) { throw 'Window owner mismatch' }
            $before = [IO.File]::ReadAllText($env:LATTIDE_CONFIG)
            Invoke-WidgetControl 'nav-bar'
            Save-Window "layout-$theme"
            Invoke-WidgetControl 'widget-library'
            Invoke-WidgetControl 'library-builtins'
            Save-Window "catalog-$theme"
            Invoke-WidgetControl 'library-clock'
            Invoke-WidgetControl 'bar-library'
            Invoke-WidgetControl 'library-templates'
            Save-Window "templates-$theme"
            Invoke-WidgetControl 'custom-counter'
            Save-Window "counter-$theme"
            Invoke-WidgetControl 'custom-panel'
            Invoke-WidgetControl 'node-add'
            Save-Window "editor-panel-$theme"
            Invoke-WidgetControl 'custom-script-tab'
            $toggle = (Get-WidgetControl 'custom-script-enabled').GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
            if ($toggle.Current.ToggleState -ne [Windows.Automation.ToggleState]::Off) { throw 'Template ran without opt-in' }
            $toggle.Toggle()
            Start-Sleep -Milliseconds 350
            Save-Window "editor-script-$theme"
            if ([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -ne $before) { throw 'Preview modified disk' }
            Test-WidgetCount 1 1
            Invoke-WidgetControl 'custom-manage'
            Invoke-WidgetControl 'custom-export'
            Set-WidgetFile $share
            $package = [IO.File]::ReadAllText($share)
            if ($package -match 'script_enabled\s*=\s*true|widget_sources' -or $package -notmatch 'state\.n' -or $package -notmatch '新条目') { throw 'Incorrect widget export' }
            Invoke-WidgetControl 'custom-duplicate'
            Test-WidgetCount 2 1
            Invoke-WidgetControl 'custom-place'
            Invoke-WidgetControl 'bar-library'
            Invoke-WidgetControl 'custom-import'
            Set-WidgetFile $share
            Test-WidgetCount 3 1
            Invoke-WidgetControl 'custom-actions'
            Save-Window "editor-actions-$theme"
            Invoke-WidgetControl 'custom-basic'
            Invoke-WidgetControl 'custom-place'
            Invoke-WidgetControl 'bar-custom-2'
            Invoke-WidgetControl 'widget-left'
            Save-Window "editor-placement-$theme"
            Invoke-WidgetControl 'widget-done'
            Save-Window "editor-board-$theme"
            Test-WidgetCount 3 1
            if ([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -notmatch '(?m)^widgets_left\s*=\s*\[[^\]]*"custom\.widget_3"') { throw 'Missing placement' }
            Invoke-WidgetControl 'widget-menu'
            Get-WidgetControl 'widget-menu-edit' MenuItem | Out-Null
            Save-Window "editor-custom-menu-$theme"
            Invoke-WidgetControl 'widget-menu-edit' MenuItem
            Get-WidgetControl 'custom-panel' | Out-Null
            Invoke-WidgetControl 'custom-place'
            Invoke-WidgetControl 'bar-library'
            Invoke-WidgetControl 'library-mine'
            Save-Window "mine-$theme"
            Invoke-WidgetControl 'library-edit-2'
            Invoke-WidgetControl 'custom-manage'
            Invoke-WidgetControl 'custom-remove'
            Save-Window "editor-confirm-$theme"
            Invoke-WidgetControl 'custom-cancel'
            Invoke-WidgetControl 'custom-remove'
            Invoke-WidgetControl 'custom-confirm'
            Test-WidgetCount 2 1
            $pulse = Join-Path $temp 'pulse.toml'
            Copy-Item -LiteralPath "$PSScriptRoot/../docs/widgets/pulse.toml" -Destination $pulse
            Invoke-WidgetControl 'bar-library'
            Invoke-WidgetControl 'custom-import'
            Set-WidgetFile $pulse
            $grant = (Get-WidgetControl 'tsx-enable').GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
            if ($grant.Current.ToggleState -ne [Windows.Automation.ToggleState]::Off) { throw 'Imported TSX already enabled' }
            $before = [IO.File]::ReadAllText($env:LATTIDE_CONFIG)
            Invoke-WidgetControl 'tsx-run'
            Invoke-WidgetControl 'tsx-show-popup'
            $timer.Restart()
            while (!(Get-WidgetControl 'tsx-enable').Current.IsEnabled) {
                if ($timer.Elapsed.TotalSeconds -gt 8) { throw 'TSX preview not ready' }
                Start-Sleep -Milliseconds 150
            }
            Save-Window "editor-tsx-$theme"
            Invoke-WidgetControl 'custom-actions'
            if (Find-WidgetControl $root 'tsx-stop') { throw 'Preview leaked into actions' }
            Save-Window "editor-tsx-actions-$theme"
            Invoke-WidgetControl 'custom-data'
            Save-Window "editor-tsx-data-$theme"
            Invoke-WidgetControl 'tsx-properties'
            Get-WidgetControl 'tsx-stop' | Out-Null
            if ([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -ne $before) { throw 'Preview modified disk' }
            (Get-WidgetControl 'tsx-enable').GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
            Start-Sleep -Milliseconds 300
            Invoke-WidgetControl 'settings-save'
            $saved = [IO.File]::ReadAllText($env:LATTIDE_CONFIG)
            if ($saved -notmatch '(?m)^\[custom_widgets\.tsx\]' -or [regex]::Matches($saved,'(?m)^script_enabled\s*=\s*true').Count -ne 2) { throw 'TSX grant missing' }
            $shared = Join-Path $temp 'shared.toml'
            Invoke-WidgetControl 'custom-manage'
            Invoke-WidgetControl 'custom-export'
            Set-WidgetFile $shared
            $package = [IO.File]::ReadAllText($shared)
            if ($package -match 'script_enabled\s*=\s*true' -or $package -notmatch '今日进度' -or $package -notmatch '(?m)^version = 2') { throw 'TSX share incorrect' }
            Write-Output "PASS $theme TSX import, explicit preview, grant and safe export"
            Write-Output "PASS $theme widget creation, panel editing, explicit script grant, export, duplicate, import, placement and removal"
        } finally {
            if ($p -and !$p.HasExited) {
                [void]$p.CloseMainWindow()
                if (!$p.WaitForExit(2500)) { $p.Kill(); $p.WaitForExit() }
            }
            Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
} finally {
    $env:LATTIDE_CONFIG = $oldConfig
    $env:LATTIDE_APPEARANCE = $oldAppearance
}
