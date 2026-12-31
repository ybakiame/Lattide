param([Parameter(Mandatory=$true)][string]$Bin,[string]$Screenshots)
$ErrorActionPreference="Stop"
$Bin=(Resolve-Path -LiteralPath $Bin).ProviderPath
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
    'gap = 8','column_width = 50','bar = true','widgets = ["cpu","memory","center","clock"]','dynamic_workspaces = true','workspace_names = ["Code", "Chat"]','[effects]','animation_ms = 0','[panels]','show_header = true' | Set-Content -LiteralPath $env:LATTIDE_CONFIG -Encoding ASCII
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
        $callSite=$MyInvocation.ScriptLineNumber
        Wait-Condition { $script:ui=Get-Process lattide-settings -ErrorAction SilentlyContinue | Where-Object {$_.Path -eq "$Bin\lattide-settings.exe" -and $_.MainWindowHandle -ne [IntPtr]::Zero} | Select-Object -First 1; $null -ne $script:ui } "overview"
        $script:h=$ui.MainWindowHandle
        Wait-Condition {
            if($ui.HasExited){throw "Panel exited while loading at $($callSite)"}
            try {
                $script:root=[Windows.Automation.AutomationElement]::FromHandle($h)
                Find-StaticControl Edit 'overview-query' | Out-Null
                return $true
            } catch {return $false}
        } "overview query at $callSite"
        Start-Sleep -Milliseconds 400
    }
    function Focus-Panel {
        # UIA InvokePattern does not bring the overview to the foreground.
        if([Demo]::GetForegroundWindow() -ne $h){
            $command='(New-Object -ComObject WScript.Shell).AppActivate('+$ui.Id+')'
            Start-Process (Join-Path $PSHOME pwsh.exe) -ArgumentList "-NoProfile -Command $command" -Wait
            Wait-Condition { [Demo]::GetForegroundWindow() -eq $h } 'overview foreground'
        }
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
    function Has-OverviewControl([string]$type,[string]$id) {
        try {Find-StaticControl $type $id|Out-Null;return $true} catch {return $false}
    }
    function Invoke-Row([string]$id) {
        (Find-StaticControl Button $id).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
        Start-Sleep -Milliseconds 350
    }
    $popup=Get-Rect $h
    if($popup.y -lt $bounds.y2 -or $popup.y -gt $bounds.y2+40){throw "Panel not below title y=$($popup.y) bar=$($bounds.y2)"}
    if(!(Has-OverviewControl Button 'switcher-right') -or (Has-OverviewControl Button 'window-second')){throw 'Expected one workspace window'}
    if((Find-StaticControl Text 'group-first').Current.Name -notmatch 'Chat'){throw 'Wrong workspace'}
    Save-Window "switcher-$env:LATTIDE_APPEARANCE"
    Invoke-Row 'sort-program'
    if((Find-StaticControl Text 'group-first').Current.Name -ne 'lattide.exe'){throw 'Programs not grouped'}
    Invoke-Row 'overview-manage'
    if((Find-StaticControl Text 'group-mode-hint').Current.Name -notmatch '只显示选中的窗口'){throw 'Expected default column tabs'}
    Invoke-Row 'group-stack'
    if((Find-StaticControl Text 'group-mode-hint').Current.Name -notmatch '同时显示'){throw 'Missing tiling hint'}
    Invoke-Row 'member-first'
    Invoke-Row 'group-save'
    if(!(Has-OverviewControl Text 'group-error')){throw 'Accepted incomplete group'}
    Invoke-Row 'group-cancel'
    Invoke-Row 'sort-layout'
    Invoke-Row 'switcher-right'
    Wait-Condition { (Get-Rect $h).x -gt $popup.x } 'pin to right edge'
    & $ctl workspace 1
    Wait-Condition { Has-OverviewControl Button 'window-second' } 'follow workspace'
    if((Find-StaticControl Text 'group-first').Current.Name -notmatch 'Code'){throw 'Workspace did not update'}
    Save-Window "sidebar-$env:LATTIDE_APPEARANCE"
    Invoke-Row 'sort-title'
    if(Has-OverviewControl Text 'group-second'){throw 'Title sort created extra heading'}
    Invoke-Row 'sort-layout'
    Focus-Panel
    Invoke-Row 'window-first'
    Wait-Condition { [Demo]::GetForegroundWindow().ToInt64() -eq ((& $ctl watch --once|ConvertFrom-Json).windows|Where-Object {$_.active}).id } 'sidebar foreground'
    if($ui.HasExited){throw 'Pinned view closed after focus'}
    & $ctl workspace 2
    Wait-Condition { !(Has-OverviewControl Button 'window-second') } 'back to workspace two'
    Focus-Panel
    Invoke-Row 'switcher-left'
    Wait-Condition { (Get-Rect $h).x -lt $popup.x } 'pin to left edge'
    Save-Window "switcher-left-$env:LATTIDE_APPEARANCE"
    Invoke-Row 'switcher-center'
    Wait-Condition {
        $r=Get-Rect $h
        !$ui.HasExited -and $r.y -gt $popup.y -and [Math]::Abs(($r.x+$r.x2)-($bounds.x+$bounds.x2)) -lt 12
    } 'center without dismissing'
    Save-Window "switcher-center-$env:LATTIDE_APPEARANCE"
    [void][Shot]::SendMessage($bar,0x202,[IntPtr]::Zero,[IntPtr]$mid)
    if(!$ui.WaitForExit(4000)){throw 'Title toggle did not close'}
    Write-Output 'PASS anchored picker, pin, workspace updates, retained selection and toggle'
    & $ctl workspace 1
    Wait-Condition { (& $ctl status|ConvertFrom-Json).workspace -eq 1 } 'pick workspace'
    [void][Shot]::SendMessage($bar,0x202,[IntPtr]::Zero,[IntPtr]$mid)
    Wait-Overview
    Focus-Panel
    $unchanged=Get-Columns
    # Deliver only to the fixture, never to the desktop keyboard queue.
    function Panel-Key([int]$key){
        [void][Shot]::SendMessage($h,0x100,[IntPtr]$key,[IntPtr]1)
        [void][Shot]::SendMessage($h,0x101,[IntPtr]$key,[IntPtr]1)
        Start-Sleep -Milliseconds 200
    }
    Panel-Key 40
    if($unchanged -ne (Get-Columns)){throw 'Arrow key moved the desktop'}
    Save-Window "cursor-$env:LATTIDE_APPEARANCE"
    Panel-Key 13
    if(!$ui.WaitForExit(3500)){throw 'Picker stayed open after Enter'}
    $picked=(& $ctl watch --once|ConvertFrom-Json).windows|Where-Object {$_.active}
    if(!$picked.tabbed -or $picked.row -ne 2 -or [Demo]::GetForegroundWindow().ToInt64() -ne $picked.id){throw 'Enter did not activate the hidden tab'}
    [void][Shot]::SendMessage($bar,0x202,[IntPtr]::Zero,[IntPtr]$mid)
    Wait-Overview
    Focus-Panel
    Invoke-Row 'window-first'
    if(!$ui.WaitForExit(3500)){throw 'Picker stayed open after activation'}
    & $ctl workspace 2
    Start-Sleep -Milliseconds 450
    [void][Shot]::SendMessage($bar,0x202,[IntPtr]::Zero,[IntPtr]$mid)
    Wait-Overview
    Focus-Panel
    Panel-Key 27
    if(!$ui.WaitForExit(3000) -or $original -ne (Get-Columns)){throw 'Escape did not cancel picker'}
    Write-Output 'PASS arrow selection, Enter, click, confirmed focus and Escape'
    $base=[IO.File]::ReadAllText($env:LATTIDE_CONFIG)
    # Move the title to the left. The popup must move with the same hit region.
    Send-Command 32
    Wait-Condition { ((& $ctl watch --once|ConvertFrom-Json).windows|Where-Object {$_.active}).floating } 'float active client'
    $left='widgets_left = ["title","launcher","workspaces"]'+"`nwidgets_middle = []`n"+$base
    [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$left)
    Start-Sleep -Milliseconds 550
    [void][Shot]::SendMessage($bar,0x202,[IntPtr]::Zero,[IntPtr]48)
    Wait-Overview
    if((Get-Rect $h).x -ge $popup.x){throw 'Title anchor did not move'}
    Focus-Panel
    $focused=(& $ctl watch --once|ConvertFrom-Json).windows|Where-Object {$_.active}
    if(!$focused.floating){throw 'Picker lost active floating window'}
    $other=$focused.id
    $otherPid=[uint32]0
    [void][Demo]::GetWindowThreadProcessId([IntPtr]$other,[ref]$otherPid)
    $command='(New-Object -ComObject WScript.Shell).AppActivate('+$otherPid+')'
    Start-Process (Join-Path $PSHOME pwsh.exe) -ArgumentList "-NoProfile -Command $command" -Wait
    if(!$ui.WaitForExit(3500) -or [Demo]::GetForegroundWindow().ToInt64() -ne $other){throw 'Blur did not dismiss or stole focus'}
    Send-Command 32
    Wait-Condition { $original -eq (Get-Columns) } 'restore float after blur'
    [IO.File]::WriteAllText($env:LATTIDE_CONFIG,('title_action = "sidebar"'+"`n"+$base))
    Start-Sleep -Milliseconds 550
    [void][Shot]::SendMessage($bar,0x202,[IntPtr]::Zero,[IntPtr]$mid)
    Wait-Overview
    Find-StaticControl Button 'switcher-left' |Out-Null
    [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$base.Replace('bar = true','bar = false'))
    Wait-Condition { [Demo]::FindWindow("Lattide.Bar","Lattide") -eq [IntPtr]::Zero } "hide sidebar owner"
    if(!$ui.WaitForExit(3500)){throw 'Sidebar kept a stale bar'}
    Write-Output 'PASS moved title, focus loss, sidebar setting and owner cleanup'
    [IO.File]::WriteAllText($env:LATTIDE_CONFIG,('title_action = "overview"'+"`n"+$base))
    Wait-Condition { [Demo]::FindWindow("Lattide.Bar","Lattide") -ne [IntPtr]::Zero } "recreate title"
    $bar=[Demo]::FindWindow("Lattide.Bar","Lattide")
    Start-Sleep -Milliseconds 600
    [void][Shot]::SendMessage($bar,0x202,[IntPtr]::Zero,[IntPtr]$mid)
    Wait-Overview
    if($original -ne (Get-Columns)){throw 'Opening overview changed layout'}
    Save-Window "overview-$env:LATTIDE_APPEARANCE"
    $code=Find-StaticControl Text "group-first"
    $chat=Find-StaticControl Text "group-third"
    if($code.Current.Name -notmatch "Code.*第 1 列.*2 个标签" -or $chat.Current.Name -notmatch "Chat"){throw "Incorrect workspace or column heading"}
    $current=Find-StaticControl Button "window-first"
    if($current.Current.Name -notmatch "已选中.*标签 1/2" -or $current.Current.Name -match "布局焦点"){throw "Inactive column lost its selected row"}
    # A closed program remains editable. No process is launched on save.
    $source=[IO.File]::ReadAllText($env:LATTIDE_CONFIG)
    [IO.File]::AppendAllText($env:LATTIDE_CONFIG,("`n[[window_groups]]`n"+'name = "Demo"'+"`n"+'apps = ["lattide.exe","offline.exe"]'+"`ntabbed = false`n"))
    Invoke-Row 'sort-group'
    Wait-Condition { (Find-StaticControl Text "group-first").Current.Name -eq "Demo" } "group reload"
    Invoke-Row 'overview-manage'
    Save-Window "group-editor-$env:LATTIDE_APPEARANCE"
    Invoke-Row 'member-down-0'
    Invoke-Row 'group-tabs'
    Invoke-Row 'group-save'
    $updated=[IO.File]::ReadAllText($env:LATTIDE_CONFIG)
    if($updated -notmatch 'offline.exe.*lattide.exe' -or $updated -notmatch 'tabbed = true'){throw 'Group update failed'}
    Invoke-Row 'overview-manage'
    Invoke-Row 'group-delete'
    Invoke-Row 'group-delete'
    if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -match 'window_groups'){throw 'Group delete failed'}
    [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$source)
    Invoke-Row 'sort-layout'
    if($original -ne (Get-Columns)){throw 'Grouping ambiguous windows changed layout'}
    Write-Output 'PASS overview, popup and sidebar grouping, order, save, deletion and ambiguity'
    $query=Find-StaticControl Edit "overview-query"
    $query.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue("Code")
    Start-Sleep -Milliseconds 400
    $row=Find-StaticControl Button "window-second"
    if($row.Current.Name -notmatch "Code.*标签 2/2" -or $row.Current.Name -match "已选中"){throw "Filtered hidden tab"}
    Focus-Panel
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
