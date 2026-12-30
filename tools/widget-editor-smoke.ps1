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

# Every operation is scoped to this test window, its popups or its native file dialog.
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
 [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h, uint cmd);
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
 public static IntPtr Locate(uint owner, string windowClass, IntPtr parent){
    IntPtr found=IntPtr.Zero;
    EnumWindows((h,param)=>{
      uint pid;GetWindowThreadProcessId(h,out pid);
      if(owner==pid && IsWindowVisible(h)){
        StringBuilder buf=new StringBuilder(128);GetClassName(h,buf,128);
        if(buf.ToString()==windowClass && (parent==IntPtr.Zero || GetWindow(h,4)==parent)){ // GW_OWNER
            found=h;return false;
        }
      }
      return true;
    },IntPtr.Zero);
    return found;
 }
}
'@

function Select-PanelRow {
    $combo = Get-WidgetControl 'node-type' ComboBox
    $expand = $combo.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern)
    $expand.Expand()

    # NSH 0.11 folds render_item (including its test_id) into the ListItem.
    # Wait for all KINDS from panel.rs before using their UIA reading order.
    $kinds = 'text','heading','button','divider','progress','icon','row','column','list'
    $listType = New-Object Windows.Automation.PropertyCondition(
        [Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::List)
    $itemType = New-Object Windows.Automation.PropertyCondition(
        [Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::ListItem)
    $scope = [Windows.Automation.TreeScope]::Descendants
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 100
        # A Select inside a modal can live in the same tree. Overlays extending
        # beyond the window have a separate UIA root owned by the test HWND.
        $popup = [TestDialog]::Locate($p.Id, 'NshPopup', $h)
        $owner = if ($popup -eq [IntPtr]::Zero) { $root } else { [Windows.Automation.AutomationElement]::FromHandle($popup) }
        $lists = $owner.FindAll($scope, $listType)
        $options = $null
        if ($lists.Count -eq 1) {
            $options = $lists[0].FindAll($scope, $itemType)
            if ($options.Count -eq $kinds.Count) { break }
        }
        if ($timer.Elapsed.TotalSeconds -gt 5) {
            throw "node-type: popup=$popup, lists=$($lists.Count), expected $($kinds.Count) ListItems, found $($options.Count)"
        }
    } while ($true)
    $selection = [Windows.Automation.SelectionItemPattern]::Pattern
    if (!$options[0].GetCurrentPattern($selection).Current.IsSelected) { throw 'Expected a new text node' }
    $row = $options[[Array]::IndexOf($kinds, 'row')]
    $row.GetCurrentPattern($selection).Select()
    $timer.Restart()
    do {
        Start-Sleep -Milliseconds 100
        $combo = Find-WidgetControl $root 'node-type'
        if ($combo) {
            $state = $combo.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Current.ExpandCollapseState
            if ($state -eq [Windows.Automation.ExpandCollapseState]::Collapsed -and !(Find-WidgetControl $root 'node-text')) { return }
        }
    } while ($timer.Elapsed.TotalSeconds -lt 5)
    throw 'node-type: expected the list to close and the text field to disappear after selecting row'
}

function Set-WidgetFile([string]$path) {
    # IFileDialog can expose the native Edit and Button only as UIA panes.
    # Use their fixed Win32 IDs and classes within the test process.
    $saving = !(Test-Path -LiteralPath $path)
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 250
        $handle=[TestDialog]::Locate($p.Id, '#32770', [IntPtr]::Zero)
        if ($handle -ne [IntPtr]::Zero -and [TestDialog]::SelectFile($handle,$path)) {
            do {
                Start-Sleep -Milliseconds 150
                if ($timer.Elapsed.TotalSeconds -gt 12) {
                    throw "File dialog incomplete, files in private folder: $((Get-ChildItem $temp).Name)"
                }
            } while ([TestDialog]::Locate($p.Id, '#32770', [IntPtr]::Zero) -ne [IntPtr]::Zero -or ($saving -and !(Test-Path -LiteralPath $path)))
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
            Save-Window "editor-panel-$theme"
            Invoke-WidgetControl 'node-menu-1'
            Get-WidgetControl 'node-down' MenuItem | Out-Null
            Save-Window "editor-panel-menu-$theme"
            Invoke-WidgetControl 'node-edit' MenuItem
            Invoke-WidgetControl 'node-style'
            Invoke-WidgetControl 'node-background'
            Set-EditorText 'color-picker-hex' 'd34b72'
            Save-Window "editor-panel-picker-$theme"
            Invoke-WidgetControl 'color-picker-confirm'
            if((Get-WidgetControl 'node-background').Current.Name -notmatch '#D34B72'){throw 'Nested hex selection failed'}
            Invoke-WidgetControl 'node-cancel'
            Invoke-WidgetControl 'node-add'
            Select-PanelRow
            Invoke-WidgetControl 'node-confirm'
            Invoke-WidgetControl 'node-menu-3'
            Invoke-WidgetControl 'node-child' MenuItem
            Save-Window "editor-panel-entry-$theme"
            Invoke-WidgetControl 'node-confirm'
            Get-WidgetControl 'node-edit-3.1' | Out-Null
            Save-Window "editor-panel-tree-$theme"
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
            if ($package -notmatch '(?m)^kind\s*=\s*"row"\s*$' -or $package -notmatch '(?m)^\[\[widget\.panel\.children\]\]') { throw 'Expected a row with a child in widget export' }
            if ($package -match 'script_enabled\s*=\s*true|widget_sources' -or $package -notmatch 'state\.n' -or $package -notmatch '新条目') { throw 'Incorrect widget export' }
            Invoke-WidgetControl 'custom-duplicate'
            Test-WidgetCount 2 1
            Invoke-WidgetControl 'nav.back'
            Invoke-WidgetControl 'bar-library'
            Invoke-WidgetControl 'custom-import'
            Set-WidgetFile $share
            Test-WidgetCount 3 1
            Invoke-WidgetControl 'custom-actions'
            Save-Window "editor-actions-$theme"
            Invoke-WidgetControl 'custom-basic'
            Invoke-WidgetControl 'nav.back'
            Invoke-WidgetControl 'bar-layout'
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
            Invoke-WidgetControl 'nav.back'
            Invoke-WidgetControl 'bar-library'
            Invoke-WidgetControl 'library-mine'
            Save-Window "mine-$theme"
            Invoke-WidgetControl 'library-edit-2'
            Invoke-WidgetControl 'custom-manage'
            Invoke-WidgetControl 'custom-remove'
            Save-Window "editor-confirm-$theme"
            Invoke-DialogAction 'custom-delete-dialog' 'cancel'
            Invoke-WidgetControl 'custom-remove'
            Invoke-DialogAction 'custom-delete-dialog' 'confirm'
            Test-WidgetCount 2 1
            $pulse = Join-Path $temp 'pulse.lattide'
            & "$Bin/lattide-ext.exe" pack "$PSScriptRoot/../docs/widgets/pulse" $pulse
            if ($LASTEXITCODE) {throw "Example build failed"}
            Invoke-WidgetControl 'bar-library'
            Invoke-WidgetControl 'custom-import'
            if ($theme -eq 'dark') {
                Set-WidgetFile (Resolve-Path "$PSScriptRoot/../docs/widgets/pulse/manifest.toml").ProviderPath
            } else {
                Set-WidgetFile $pulse
            }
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
            if ($saved -notmatch '(?m)^\[custom_widgets\.extension\]' -or [regex]::Matches($saved,'(?m)^script_enabled\s*=\s*true').Count -ne 2) { throw 'TSX grant missing' }
            $shared = Join-Path $temp 'shared.lattide'
            Invoke-WidgetControl 'custom-manage'
            Invoke-WidgetControl 'custom-export'
            Set-WidgetFile $shared
            $dest = Join-Path $temp 'verify'
            & "$Bin/lattide-ext.exe" install $shared $dest
            if ($LASTEXITCODE) { throw 'TSX share incorrect' }
            $package = [IO.File]::ReadAllText((Join-Path $dest 'org.lattide.pulse/manifest.toml'))
            if ($package -match 'script_enabled' -or $package -notmatch '(?m)^api = 2') {throw 'Invalid manifest'}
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
