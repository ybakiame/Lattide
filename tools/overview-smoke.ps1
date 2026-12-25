param([Parameter(Mandatory=$true)][string]$Bin,[string]$Screenshots)
$ErrorActionPreference="Stop"
$Bin=(Resolve-Path $Bin).Path
. "$PSScriptRoot/test-windows.ps1"
. "$PSScriptRoot/test-ui.ps1"
if([Demo]::FindWindow("Lattide.Bar","Lattide") -ne [IntPtr]::Zero){throw "Exit Lattide first"}
$old=$env:LATTIDE_CONFIG
$env:LATTIDE_CONFIG=Join-Path $env:TEMP ("lattide-"+[guid]::NewGuid()+".toml")
$events=Join-Path $env:TEMP ("lattide-"+[guid]::NewGuid()+".jsonl")
$watch=$null
$ui=$null
$p=$null
try {
    'gap = 8','column_width = 50','bar = true','widgets = ["cpu","memory","center","clock"]','dynamic_workspaces = true','workspace_names = ["Code", "Chat"]','[effects]','animation_ms = 0' | Set-Content -LiteralPath $env:LATTIDE_CONFIG -Encoding ASCII
    $p=Start-Process "$Bin\lattide.exe" -ArgumentList demo -PassThru
    Wait-Condition { [Demo]::FindWindow("Lattide.Bar","Lattide") -ne [IntPtr]::Zero } "bar"
    $bar=[Demo]::FindWindow("Lattide.Bar","Lattide")
    $owner=[uint32]0
    $thread=[Demo]::GetWindowThreadProcessId($bar,[ref]$owner)
    if($owner -ne $p.Id){throw "Unexpected manager"}
    $ctl="$Bin\lattidectl.exe"
    Wait-Condition { (& $ctl status | ConvertFrom-Json).workspace -eq 1 } "initial workspace"
    foreach($index in 2,1){
        & $ctl workspace $index
        if($LASTEXITCODE -ne 0){throw 'workspace command'}
        Wait-Condition { (& $ctl status | ConvertFrom-Json).workspace -eq $index } "workspace $index"
    }
    $watch=Start-Process "$Bin\lattidectl.exe" -ArgumentList watch -RedirectStandardOutput $events -PassThru -NoNewWindow
    Start-Sleep -Milliseconds 800
    # Make the first two windows a tabbed column, then move the third
    # to a different workspace while the first tab remains selected.
    Send-Command 72
    Send-Command 72
    Send-Command 44
    Send-Command 84
    Send-Command 76
    Start-Sleep -Milliseconds 400
    Send-Command 306
    Start-Sleep -Milliseconds 400
    & $ctl overview
    Wait-Condition { $script:ui=Get-Process lattide-settings -ErrorAction SilentlyContinue | Where-Object {$_.Path -eq "$Bin\lattide-settings.exe" -and $_.MainWindowHandle -ne [IntPtr]::Zero} | Select-Object -First 1; $null -ne $script:ui } "overview"
    $h=$ui.MainWindowHandle
    Start-Sleep -Milliseconds 1100
    $root=[Windows.Automation.AutomationElement]::FromHandle($h)
    Save-Window "overview"
    $code=Find-StaticControl Text "group-first"
    $chat=Find-StaticControl Text "group-third"
    if($code.Current.Name -notmatch "Code.*第 1 列.*2 个标签" -or $chat.Current.Name -notmatch "Chat"){throw "Incorrect workspace or column heading"}
    $current=Find-StaticControl Button "window-first"
    if($current.Current.Name -notmatch "已选中.*标签 1/2" -or $current.Current.Name -match "已聚焦"){throw "Inactive column lost its selected row"}
    $query=Find-StaticControl Edit "overview-query"
    $query.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue("Code")
    Start-Sleep -Milliseconds 400
    $row=Find-StaticControl Button "window-second"
    if($row.Current.Name -notmatch "Code.*标签 2/2" -or $row.Current.Name -match "已选中"){throw "Filtered hidden tab"}
    $row.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    if(!$ui.WaitForExit(4000)){throw "overview did not close"}
    Start-Sleep -Milliseconds 600
    & $ctl quit
    if(!$p.WaitForExit(5000) -or !$watch.WaitForExit(4000)){throw "exit"}
    $states=@(Get-Content -LiteralPath $events|ForEach-Object {$_|ConvertFrom-Json})
    if($states.Count -lt 3 -or $states[0].windows.Count -ne 3 -or $states[0].workspace -ne 1 -or $states[-1].workspace -ne 1 -or !($states.workspace -contains 2)){throw "Expected 1 -> 2 -> 1, got $($states.workspace)"}
    if((Get-Content -Raw -LiteralPath $events) -match 'Lattide Demo|title'){throw "Window title in stream"}
    $before=@($states|Where-Object {$_.workspace -eq 2})[-1]
    $tabs=@($before.windows | Where-Object {$_.tabbed})
    if($tabs.Count -ne 2 -or $tabs[0].rows -ne 2 -or !$tabs[0].selected -or $tabs[1].selected -or $tabs[0].active){throw "Incorrect column metadata in IPC"}
    $target=@($states[-1].windows | Where-Object {$_.active})
    if($target.Count -ne 1 -or $target[0].id -ne $tabs[1].id -or !$target[0].selected -or !$target[0].tabbed){throw "Hidden tab was not activated"}
    Write-Output "PASS Overview UIA, grouping, selected tabs, workspace search, hidden tab activation, IPC and stream shutdown"
} finally {
    if($ui -and !$ui.HasExited){$ui.CloseMainWindow()|Out-Null}
    if($p -and !$p.HasExited){$p.Kill();$p.WaitForExit()}
    if($watch -and !$watch.HasExited){$watch.Kill();$watch.WaitForExit()}
    Remove-Item -LiteralPath $env:LATTIDE_CONFIG,$events -ErrorAction SilentlyContinue
    $env:LATTIDE_CONFIG=$old
}
