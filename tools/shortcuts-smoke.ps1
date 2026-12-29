param([Parameter(Mandatory=$true)][string]$Bin,[string]$Screenshots,[string]$LegacyConfig,[ValidateSet("light","dark")][string]$Theme="dark")
$ErrorActionPreference="Stop"
$Bin=(Resolve-Path -LiteralPath $Bin).ProviderPath
foreach($exe in "lattide.exe","lattide-settings.exe"){
    $pe=[IO.File]::ReadAllBytes((Join-Path $Bin $exe))
    $offset=[BitConverter]::ToInt32($pe,60)
    if([BitConverter]::ToUInt16($pe,($offset+24+68)) -ne 2){throw "$exe is not a GUI executable"}
}
. "$PSScriptRoot/test-ui.ps1"
. "$PSScriptRoot/test-windows.ps1"
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class ControlWindow {
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent,IntPtr after,string name,string title);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr GetProp(IntPtr h,string name);
}
'@
function Manager-Window {
 [ControlWindow]::FindWindowEx([IntPtr](-3),[IntPtr]::Zero,"Lattide.Manager.1","")
}
function Open-UI([string]$title){
 Wait-Condition { [Demo]::FindWindow([NullString]::Value,$title) -ne [IntPtr]::Zero } "window $title"
 Wait-Condition { $script:h=(Get-Process -Name lattide-settings -ErrorAction SilentlyContinue|Where-Object {$_.MainWindowTitle -eq $title -and $_.Path -eq "$Bin\lattide-settings.exe"}|Select-Object -First 1).MainWindowHandle; $null -ne $script:h -and $script:h -ne [IntPtr]::Zero } "visible window"
 Start-Sleep -Milliseconds 1700
 if(!([Shot]::GetWindowLongW($h,-20) -band 8)){throw "not topmost $title"}
 $script:root=[Windows.Automation.AutomationElement]::FromHandle($h)
 Wait-Condition { ($root.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)).Count -gt 10 } "UI ready"
 Start-Sleep -Milliseconds 400
}
function Edit-Key([string]$key){
 $box=Find-StaticControl Edit 'shortcut'
 $box.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($key)
 Start-Sleep -Milliseconds 150
 Invoke-ControlId 'shortcut-save'
}
if((Manager-Window) -ne [IntPtr]::Zero -or (Get-Process lattide-settings -ErrorAction SilentlyContinue)){throw 'Close Lattide first'}
$oldConfig=$env:LATTIDE_CONFIG
$oldTheme=$env:LATTIDE_APPEARANCE
$env:LATTIDE_CONFIG=Join-Path $env:TEMP ("lattide-"+[guid]::NewGuid()+".toml")
$env:LATTIDE_APPEARANCE=$Theme
if($LegacyConfig){Copy-Item -LiteralPath $LegacyConfig -Destination $env:LATTIDE_CONFIG}
$oldApps=$env:APPDATA
$testApps=Join-Path $env:TEMP ("lattide-"+[guid]::NewGuid())
$menu=Join-Path $testApps "Microsoft\Windows\Start Menu\Programs"
New-Item -Type Directory -Path $menu -Force|Out-Null
$link=(New-Object -ComObject WScript.Shell).CreateShortcut("$menu\Lattide Test Settings.lnk")
$link.TargetPath="$Bin\lattide-settings.exe"
$link.Save()
$env:APPDATA=$testApps
$p=Start-Process "$Bin\lattide.exe" -ArgumentList "demo" -PassThru
try{
 $handle=$p.Handle
 Wait-Condition { (Manager-Window) -ne [IntPtr]::Zero } "controller"
 $ctrl=Manager-Window
 $owner=[uint32]0
 $thread=[Demo]::GetWindowThreadProcessId($ctrl,[ref]$owner)
 if($owner -ne $p.Id){throw "wrong owner"}
 Wait-Condition { [ControlWindow]::GetProp($ctrl,"lattide.key.47").ToInt32() -eq 196799 } "shortcut registration"
 $env:APPDATA=$oldApps
 Write-Output ("Registered center="+[ControlWindow]::GetProp($ctrl,"lattide.key.67")+" launcher="+[ControlWindow]::GetProp($ctrl,"lattide.key.13"))
 Send-Command 67
 Open-UI 'Lattide · 控制中心'
 Save-Window "center-$Theme"
 if (!$LegacyConfig) {
    $ctl=Join-Path $Bin 'lattidectl.exe'
    $widths=33,50,67,100
    for ($i=0; $i -lt $widths.Count; $i++) {
        $slot=Find-StaticControl Button "center-width-$i"
        if (!$slot.Current.IsEnabled -or !$slot.Current.Name.Contains("$($widths[$i])%")) { throw "Missing width at slot $i" }
    }
    # Jump over the next preset and then back. Each click must leave the panel open.
    foreach ($i in 0,2,1) {
        $id="center-width-$i"
        Invoke-ControlId $id
        Wait-Condition {
            $focused=(& $ctl watch --once | ConvertFrom-Json).windows | Where-Object { $_.active -and !$_.floating -and !$_.minimized }
            $focused.width -eq $widths[$i] -and (Find-StaticControl Text 'center-width-status').Current.Name.Contains("$($widths[$i])%")
        } "direct column width $($widths[$i])%"
        $selected=(Find-StaticControl Button $id).GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern)
        if (!$selected.Current.IsSelected) {throw "Missing width highlight on $id"}
        if ($i -eq 2) { Save-Window "center-width-$Theme" }
    }
    Write-Output 'PASS center width presets, selection and live layout'
 }
 Invoke-ControlId 'center-pause'
 Wait-Condition { ([ControlWindow]::GetProp($ctrl,"lattide.state.v1").ToInt32() -band 16) -ne 0 } "pause"
 Start-Sleep -Milliseconds 550
 Invoke-ControlId 'center-resume'
 $center=Get-Process -Id $root.Current.ProcessId
 Invoke-ControlId 'center-ws-two'
 if(!$center.WaitForExit(4000)){throw 'Center did not close after switch'}
 Wait-Condition { [ControlWindow]::GetProp($ctrl,"lattide.state.v1").ToInt32() -eq 2 } "workspace IPC"
 # Wait past closing, Z-order restoration and multiple manager refreshes.
 Start-Sleep -Milliseconds 1300
 if ([ControlWindow]::GetProp($ctrl,"lattide.state.v1").ToInt32() -ne 2) {throw 'Empty workspace bounced after center closed'}
 Send-Command 67
 Open-UI 'Lattide · 控制中心'
 $slots=$root.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition) | Where-Object {
    $_.Current.ControlType -eq [Windows.Automation.ControlType]::Button -and $_.Current.AutomationId -match '^center-width-[0-9]+$'
 }
 if (!$slots -or ($slots | Where-Object { $_.Current.IsEnabled })) {throw 'Missing or enabled widths with no focused tile'}
 Save-Window "center-empty-$Theme"
 $center=Get-Process -Id $root.Current.ProcessId
 Invoke-ControlId 'center-ws-one'
 if(!$center.WaitForExit(4000)){throw 'Center did not close on return'}
 Wait-Condition { [ControlWindow]::GetProp($ctrl,"lattide.state.v1").ToInt32() -eq 1 } 'workspace with managed windows'
 Start-Sleep -Milliseconds 1300
 if ([ControlWindow]::GetProp($ctrl,"lattide.state.v1").ToInt32() -ne 1) {throw 'Occupied workspace bounced'}
 if (!$LegacyConfig) {
    Wait-Condition {
        $focused=(& $ctl watch --once | ConvertFrom-Json).windows | Where-Object { $_.active }
        $focused -and [Demo]::GetForegroundWindow().ToInt64() -eq $focused.id
    } 'center returned focus to the destination tile'
 }
 Send-Command 13
 Open-UI 'Lattide · 应用启动器'
 Save-Window "launcher-$Theme"
 $search=Find-StaticControl Edit 'launcher-query'
 $search.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue("Lattide Test")
 Start-Sleep -Milliseconds 450
 if((Find-StaticControl Button 'app-first').Current.Name -ne 'Lattide Test Settings'){throw 'Unexpected launcher result'}
 Invoke-ControlId 'app-first'
 Open-UI 'Lattide · 桌面设置'
 Invoke-ControlId 'window.close'
 Write-Output "PASS center IPC, pause/resume, workspace switch, launcher search and start"
 Send-Command 47
 Open-UI 'Lattide · 快捷键总览'
 Save-Window "shortcuts-$Theme"
 $all=$root.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)
 $keys=@($all |Where-Object {$_.Current.ControlType.ProgrammaticName -eq "ControlType.Button" -and $_.Current.Name -match "(Ctrl\+|未注册)"})
 if($keys.Count -ne 43){throw "shortcut count $($keys.Count)"}
 Edit-Key 'Ctrl+Alt+Q'
 if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -match '(?m)^focus_left'){throw 'duplicate saved'}
 Edit-Key 'Ctrl+Shift+F9'
 Wait-Condition { [ControlWindow]::GetProp($ctrl,"lattide.key.72").ToInt32() -eq (6*65536+120) } "live rebind"
 Invoke-ControlId 'shortcut-reset'
 Wait-Condition { [ControlWindow]::GetProp($ctrl,"lattide.key.72").ToInt32() -eq (3*65536+72) } "reset"
 Invoke-ControlId 'window.close'
 Send-Command 80
 Open-UI 'Lattide · 桌面设置'
 if(!$LegacyConfig){
    Invoke-ControlId 'nav-rules'
    Invoke-ControlId 'rules-auto'
    Invoke-ControlId 'auto-add'
    Invoke-ControlId 'member-first'
    Save-Window "auto-running-$Theme"
    Invoke-ControlId 'auto-cancel'
 }
 if($LegacyConfig -and [IO.File]::ReadAllText($env:LATTIDE_CONFIG) -notmatch '\[\[groups\]\]'){
    Invoke-ControlId 'nav-rules'
    Invoke-ControlId 'rules-groups'
    Invoke-ControlId 'group-presets'
    Invoke-ControlId 'group-edit-0'
    Find-StaticControl Edit 'apps' | Out-Null
    Invoke-ControlId 'rule-cancel'
    Invoke-ControlId 'settings-save'
    if(([regex]::Matches([IO.File]::ReadAllText($env:LATTIDE_CONFIG),'\[\[groups\]\]')).Count -ne 4){throw 'presets'}
 }
 Invoke-ControlId 'nav-bar'
 Invoke-ControlId 'bar-appearance'
 (Find-StaticControl Button 'bar').GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
 Start-Sleep -Milliseconds 300
 Invoke-ControlId 'settings-save'
 Wait-Condition { [Demo]::FindWindow("Lattide.Bar","Lattide") -eq [IntPtr]::Zero } "bar off"
 Invoke-ControlId 'settings-quit'
 Invoke-DialogAction 'settings-exit' 'confirm'
 if(!$p.WaitForExit(5000) -or $p.ExitCode -ne 0){throw "exit"}
 Write-Output "PASS global overview, 43 actions, duplicate check, live remap, reset, exit without bar"
}finally{
 if(!$p.HasExited){$p.Kill();$p.WaitForExit()}
 if($h){
    $uiPid=[uint32]0
    [Demo]::GetWindowThreadProcessId($h,[ref]$uiPid)|Out-Null
    if($uiPid){$ui=Get-Process -Id $uiPid -ErrorAction SilentlyContinue; if($ui.Path -eq "$Bin\lattide-settings.exe"){$ui.CloseMainWindow()|Out-Null}}
 }
 Remove-Item -LiteralPath $env:LATTIDE_CONFIG -ErrorAction SilentlyContinue
 $env:APPDATA=$oldApps
 Remove-Item -LiteralPath $testApps -Recurse -Force
 $env:LATTIDE_CONFIG=$oldConfig
 $env:LATTIDE_APPEARANCE=$oldTheme
}
