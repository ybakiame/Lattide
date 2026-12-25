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
        $reply=& $ctl workspace $index --result |ConvertFrom-Json
        if($LASTEXITCODE -ne 0 -or $reply.result -ne 'applied'){throw 'workspace command'}
        Wait-Condition { (& $ctl status | ConvertFrom-Json).workspace -eq $index } "workspace $index"
        $reply=& $ctl workspace $index --result |ConvertFrom-Json
        if($reply.result -ne 'unchanged'){throw 'workspace idempotence'}
        if($index -eq 2){
            $reply=& $ctl width --result |ConvertFrom-Json
            if($LASTEXITCODE -eq 0 -or $reply.result -ne 'rejected'){throw 'empty workspace width'}
        }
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
    function Wait-Overview {
        Wait-Condition { $script:ui=Get-Process lattide-settings -ErrorAction SilentlyContinue | Where-Object {$_.Path -eq "$Bin\lattide-settings.exe" -and $_.MainWindowHandle -ne [IntPtr]::Zero} | Select-Object -First 1; $null -ne $script:ui } "overview"
        $script:h=$ui.MainWindowHandle
        Start-Sleep -Milliseconds 1100
        $script:root=[Windows.Automation.AutomationElement]::FromHandle($h)
        Find-StaticControl Edit 'overview-query' | Out-Null
    }
    function Close-Overview {
        [void]$ui.CloseMainWindow()
        if(!$ui.WaitForExit(4000)){throw 'overview close'}
    }
    function Get-Columns {
        $layout=& $ctl watch --once |ConvertFrom-Json
        if($LASTEXITCODE -ne 0 -or $layout.windows.Count -ne 3){throw 'Missing demo windows'}
        $layout.windows |Select-Object id,workspace,column,row,rows,width,tabbed,selected |ConvertTo-Json -Compress
    }
    $original=Get-Columns
    $reply=& $ctl overview --result |ConvertFrom-Json
    if($reply.result -ne 'accepted'){throw 'overview receipt'}
    Write-Output 'PASS applied, unchanged, rejected and accepted command receipts'
    Wait-Overview
    Close-Overview
    # The native bar has no UIA children. Deliver the title hit only to this demo.
    $bounds=Get-Rect $bar
    $mid=[int](($bounds.x2-$bounds.x)/2)
    [void][Shot]::SendMessage($bar,0x202,[IntPtr]::Zero,[IntPtr]$mid)
    Wait-Overview
    if($original -ne (Get-Columns)){throw 'Opening overview changed layout'}
    Save-Window "overview"
    $code=Find-StaticControl Text "group-first"
    $chat=Find-StaticControl Text "group-third"
    if($code.Current.Name -notmatch "Code.*第 1 列.*2 个标签" -or $chat.Current.Name -notmatch "Chat"){throw "Incorrect workspace or column heading"}
    $current=Find-StaticControl Button "window-first"
    if($current.Current.Name -notmatch "已选中.*标签 1/2" -or $current.Current.Name -match "布局焦点"){throw "Inactive column lost its selected row"}
    $query=Find-StaticControl Edit "overview-query"
    $query.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue("Code")
    Start-Sleep -Milliseconds 400
    $row=Find-StaticControl Button "window-second"
    if($row.Current.Name -notmatch "Code.*标签 2/2" -or $row.Current.Name -match "已选中"){throw "Filtered hidden tab"}
    # UIA InvokePattern does not bring the overview to the foreground.
    if([Demo]::GetForegroundWindow() -ne $h){
        $command='(New-Object -ComObject WScript.Shell).AppActivate('+$ui.Id+')'
        Start-Process powershell.exe -ArgumentList "-NoProfile -Command $command" -Wait
        Wait-Condition { [Demo]::GetForegroundWindow() -eq $h } 'overview foreground'
    }
    $row.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    if(!$ui.WaitForExit(4000)){
        $focus=[Demo]::GetForegroundWindow().ToInt64()
        $state=& $ctl watch --once |ConvertFrom-Json
        $chosen=@($state.windows | Where-Object {$_.active})
        Save-Window 'overview-failure'
        throw "overview did not close, foreground $focus, overview $($h.ToInt64()), selected $($chosen.id)"
    }
    Start-Sleep -Milliseconds 600
    $active=(& $ctl watch --once|ConvertFrom-Json).windows | Where-Object {$_.active}
    if([Demo]::GetForegroundWindow().ToInt64() -ne $active.id){throw 'Overview closed before target became foreground'}
    $beforeReload=Get-Columns
    $config=[IO.File]::ReadAllText($env:LATTIDE_CONFIG)
    [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$config.Replace('bar = true','bar = false'))
    Wait-Condition { [Demo]::FindWindow("Lattide.Bar","Lattide") -eq [IntPtr]::Zero } "hide bar"
    Send-Command 79
    Wait-Overview
    Find-StaticControl Button "window-second"|Out-Null
    [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$config)
    Wait-Condition { [Demo]::FindWindow("Lattide.Bar","Lattide") -ne [IntPtr]::Zero } "recreate bar"
    if($beforeReload -ne (Get-Columns)){throw 'Recreating bar changed layout'}
    Write-Output "PASS CLI, title hit, keyboard without bar and column preservation"
    $filter=(Find-StaticControl Edit 'overview-query').GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
    $filter.SetValue("Demo")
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
    # The CLI stream ends with its publisher. The existing overview stays open.
    function Has-OverviewControl([string]$type,[string]$id) {
        try {Find-StaticControl $type $id|Out-Null;return $true} catch {return $false}
    }
    Wait-Condition { Has-OverviewControl Text 'overview-empty' } 'disconnected state'
    if(Has-OverviewControl Button 'window-first'){throw 'stale rows after disconnect'}
    $p=Start-Process "$Bin\lattide.exe" -ArgumentList demo -PassThru
    Wait-Condition { Has-OverviewControl Button 'window-third' } 'overview reconnect'
    if($ui.HasExited -or (Has-OverviewControl Text 'overview-empty')){throw 'overview lost connection'}
    $filter=(Find-StaticControl Edit 'overview-query').GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
    if($filter.Current.Value -ne 'Demo'){throw 'query lost during reconnect'}
    $restarted=& $ctl watch --once|ConvertFrom-Json
    if($restarted.windows.Count -ne 3 -or $restarted.workspace -ne 1){throw 'unexpected layout after restart'}
    Close-Overview
    & $ctl quit
    if(!$p.WaitForExit(5000)){throw 'restarted manager exit'}
    Write-Output 'PASS disconnect cleared stale rows, same overview reconnected, no action replay'
} finally {
    if($ui -and !$ui.HasExited){$ui.CloseMainWindow()|Out-Null}
    if($p -and !$p.HasExited){$p.Kill();$p.WaitForExit()}
    if($watch -and !$watch.HasExited){$watch.Kill();$watch.WaitForExit()}
    Remove-Item -LiteralPath $env:LATTIDE_CONFIG,$events -ErrorAction SilentlyContinue
    $env:LATTIDE_CONFIG=$old
}
