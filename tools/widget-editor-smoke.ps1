param(
    [Parameter(Mandatory=$true)][string]$Bin,
    [string]$Screenshots
)
$ErrorActionPreference = 'Stop'
$Bin = (Resolve-Path -LiteralPath $Bin).Path
. "$PSScriptRoot/test-ui.ps1"
if ($Screenshots) {
    [void][IO.Directory]::CreateDirectory($Screenshots)
    $Screenshots = (Resolve-Path -LiteralPath $Screenshots).ProviderPath
}

# Every operation is scoped to this test window or its own native file dialog.
# Do not send keystrokes to the foreground, use the clipboard or control the WM.
function Find-WidgetControl($owner, [string]$id) {
    $condition = New-Object Windows.Automation.PropertyCondition(
        [Windows.Automation.AutomationElement]::AutomationIdProperty, $id)
    $owner.FindFirst([Windows.Automation.TreeScope]::Descendants, $condition)
}

function Set-EditorScroll([double]$percent) {
    $paneCondition = New-Object Windows.Automation.PropertyCondition(
        [Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::Pane)
    foreach ($pane in $root.FindAll([Windows.Automation.TreeScope]::Descendants, $paneCondition)) {
        $scroll = $null
        if ($pane.TryGetCurrentPattern([Windows.Automation.ScrollPattern]::Pattern, [ref]$scroll) -and $scroll.Current.VerticallyScrollable) {
            $scroll.SetScrollPercent(-1, $percent)
            Start-Sleep -Milliseconds 350
            return
        }
    }
}

function Get-WidgetControl([string]$id) {
    foreach ($percent in -1, 0, 50, 100) {
        if ($percent -ge 0) { Set-EditorScroll $percent }
        $control = Find-WidgetControl $root $id
        if ($control) { return $control }
    }
    throw "Missing setting $id"
}

function Invoke-WidgetControl([string]$id) {
    $control = Get-WidgetControl $id
    $control.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 300
}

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
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 250
        $handle=[TestDialog]::Locate($p.Id)
        if ($handle -ne [IntPtr]::Zero -and [TestDialog]::SelectFile($handle,$path)) {
            Start-Sleep -Milliseconds 600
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
            Invoke-WidgetControl 'bar-custom'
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
            Invoke-WidgetControl 'custom-export'
            Set-WidgetFile $share
            $package = [IO.File]::ReadAllText($share)
            if ($package -match 'script_enabled\s*=\s*true|widget_sources' -or $package -notmatch 'state\.n' -or $package -notmatch '新条目') { throw 'Incorrect widget export' }
            Invoke-WidgetControl 'custom-duplicate'
            Test-WidgetCount 2 1
            Invoke-WidgetControl 'custom-import'
            Set-WidgetFile $share
            Test-WidgetCount 3 1
            Invoke-WidgetControl 'custom-actions'
            Save-Window "editor-actions-$theme"
            Invoke-WidgetControl 'custom-basic'
            Invoke-WidgetControl 'custom-place'
            Invoke-WidgetControl 'bar-custom-widget_3'
            Invoke-WidgetControl 'widget-left'
            Save-Window "editor-board-$theme"
            Test-WidgetCount 3 1
            if ([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -notmatch '(?m)^widgets_left\s*=\s*\[[^\]]*"custom\.widget_3"') { throw 'Missing placement' }
            Invoke-WidgetControl 'widget-edit'
            Invoke-WidgetControl 'custom-remove'
            Invoke-WidgetControl 'custom-confirm'
            Test-WidgetCount 2 1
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
