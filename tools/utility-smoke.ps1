param([Parameter(Mandatory=$true)][string]$Bin,[string]$Screenshots,[ValidateSet('light','dark')][string]$Theme='dark')
# Inspect the real audio endpoint without changing volume or mute state.
$ErrorActionPreference='Stop'
$Bin=(Resolve-Path -LiteralPath $Bin).ProviderPath
. "$PSScriptRoot/test-windows.ps1"
. "$PSScriptRoot/test-ui.ps1"
if(Get-Process -Name lattide,lattide-settings -ErrorAction SilentlyContinue){throw 'Exit Lattide first'}
$oldConfig=$env:LATTIDE_CONFIG
$oldTheme=$env:LATTIDE_APPEARANCE
$env:LATTIDE_CONFIG=Join-Path $env:TEMP ("lattide-"+[guid]::NewGuid()+".toml")
$env:LATTIDE_APPEARANCE=$Theme
$ctl="$Bin\lattidectl.exe"
$p=$null
function Hit([int]$x) {
    [void][Shot]::SendMessage($bar,0x202,[IntPtr]::Zero,[IntPtr]$x)
}
function Await-Panel([string]$name) {
    Wait-Condition {
        $script:ui=Get-Process lattide-settings -ErrorAction SilentlyContinue | Where-Object {
            $_.Path -eq "$Bin\lattide-settings.exe" -and $_.MainWindowTitle -eq "Lattide · $name" -and $_.MainWindowHandle -ne [IntPtr]::Zero
        } | Select-Object -First 1
        $null -ne $script:ui
    } $name
    $script:h=$ui.MainWindowHandle
    $script:root=[Windows.Automation.AutomationElement]::FromHandle($h)
    Start-Sleep -Milliseconds 800
    if(!([Shot]::GetWindowLongW($h,-20) -band 8)){throw "not topmost $name"}
}
function Assert-Compact([int]$height) {
    $rect=Get-Rect $h
    $actual=($rect.y2-$rect.y)*96/[Shot]::GetDpiForWindow($h)
    if($actual -gt $height+2){throw "Unexpected popup height $actual"}
    $byId=New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::AutomationIdProperty,'utility-close')
    if($root.FindFirst([Windows.Automation.TreeScope]::Descendants,$byId)){throw 'Unexpected close action'}
}
function Assert-Placement([IntPtr]$handle,[int]$expectedWidth,[int]$gap) {
    Wait-Condition {
        $r=Get-Rect $handle
        $scale=96.0/[Shot]::GetDpiForWindow($handle)
        [Math]::Abs(($r.x2-$r.x)*$scale-$expectedWidth) -le 2 -and [Math]::Abs(($r.y-$bounds.y2)*$scale-$gap) -le 2
    } "width $expectedWidth and gap $gap"
}
function Invoke-Action([string]$id) {
    (Find-StaticControl Button $id).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 200
}
function Send-Key([int]$key) {
    [void][Shot]::SendMessage($h,0x100,[IntPtr]$key,[IntPtr]1)
    [void][Shot]::SendMessage($h,0x101,[IntPtr]$key,[IntPtr]1)
    Start-Sleep -Milliseconds 250
}
function Assert-Month([int]$delta) {
    $date=(Get-Date).AddMonths($delta)
    $label=(Find-StaticControl Text 'calendar-month').Current.Name
    if($label -ne "$($date.Year)年$($date.Month)月"){throw "month $label"}
}
function Check-Output {
    Wait-Condition { (Find-StaticControl Text 'volume-status').Current.Name -ne '正在连接音频设备' } 'audio connection'
    Find-StaticControl Group 'volume-slider' | Out-Null
    $status=(Find-StaticControl Text 'volume-status').Current.Name
    if($status -eq '没有可用的音频输出'){
        Write-Output 'SKIP physical audio endpoint absent'
        return
    }
    $id=if($status -eq '已静音'){'volume-unmute'}else{'volume-mute'}
    Find-StaticControl Button $id | Out-Null
    if((Find-StaticControl Text 'volume-level').Current.Name -notmatch '^(100|[0-9]{1,2})%$'){throw 'volume level'}
    Write-Output 'PASS endpoint level and mute state (read only)'
}
function Get-Columns {
    $layout=& $ctl watch --once|ConvertFrom-Json
    if($layout.windows.Count -ne 3){throw 'missing windows'}
    $layout.windows|Select-Object id,workspace,column,row,rows,width,tabbed,selected|ConvertTo-Json -Compress
}
try {
    $config='gap = 8','column_width = 50','bar = true','title_action = "sidebar"','widgets_left = ["clock"]','widgets_middle = ["title"]','widgets = ["center","volume"]' -join "`n"
    [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$config)
    $check=Start-Process "$Bin\lattide.exe" -ArgumentList check -PassThru -Wait
    if($check.ExitCode -ne 0){throw 'invalid test config'}
    $p=Start-Process "$Bin\lattide.exe" -ArgumentList demo -PassThru
    Wait-Condition { [Demo]::FindWindow('Lattide.Bar','Lattide') -ne [IntPtr]::Zero } 'bar'
    $bar=[Demo]::FindWindow('Lattide.Bar','Lattide')
    $owner=[uint32]0
    [void][Demo]::GetWindowThreadProcessId($bar,[ref]$owner)
    if($owner -ne $p.Id){throw 'unexpected manager'}
    Start-Sleep -Milliseconds 700
    $bounds=Get-Rect $bar
    $width=$bounds.x2-$bounds.x
    $original=Get-Columns
    Hit ($width/2)
    Await-Panel '工作区窗口'
    $right=Get-Rect $h
    Invoke-Action 'switcher-left'
    Wait-Condition { (Get-Rect $h).x -lt $right.x } 'left switcher'
    $left=Get-Rect $h
    if([Math]::Abs($left.y2-$right.y2) -gt 3){throw 'Sidebars differ in height'}
    Save-Window "left-$Theme"
    Invoke-Action 'switcher-center'
    Wait-Condition { $r=Get-Rect $h; $r.x -gt $left.x -and $r.x -lt $right.x -and $r.y -gt $left.y } 'center switcher'
    Save-Window "centered-switcher-$Theme"
    Invoke-Action 'switcher-right'
    Wait-Condition { [Math]::Abs((Get-Rect $h).x-$right.x) -le 3 } 'right switcher'
    Save-Window "right-$Theme"
    $pinned=$ui
    Hit 12
    Await-Panel '日历'
    Assert-Compact 336
    $calendar=Get-Rect $h
    if($calendar.x -ge ($bounds.x+50) -or $calendar.y -lt $bounds.y2){throw 'calendar anchor'}
    Assert-Month 0
    Save-Window "calendar-$Theme"
    Invoke-Action 'calendar-next'
    Assert-Month 1
    $custom=$config+"`n[panels]`n"+'width="compact"'+"`ngap=16`naccent_line=true`n"
    [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$custom)
    Assert-Placement $h 332 16
    Assert-Placement $pinned.MainWindowHandle 388 16
    Assert-Month 1
    Save-Window "calendar-compact-$Theme"
    [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$custom.Replace('gap=16','gap=25'))
    Wait-Condition { (& $ctl status|ConvertFrom-Json).warning } 'invalid gap rejected'
    Start-Sleep -Milliseconds 1200
    Assert-Placement $h 332 16
    [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$custom.Replace('"compact"','"wide"'))
    Assert-Placement $h 420 16
    Assert-Placement $pinned.MainWindowHandle 476 16
    Assert-Month 1
    Write-Output 'PASS hot reload on open calendar and sidebar, invalid gap, month retained'
    Invoke-Action 'calendar-previous'
    Assert-Month 0
    Send-Key 37
    Assert-Month -1
    Invoke-Action 'calendar-today'
    Assert-Month 0
    if($pinned.HasExited){throw 'lost pinned sidebar'}
    Write-Output 'PASS calendar, month navigation, today and sidebar coexistence'
    $previous=$ui
    Hit ($width-12)
    Await-Panel '音量'
    if(!$previous.WaitForExit(3000) -or $pinned.HasExited){throw 'wrong panel replaced'}
    if((Get-Rect $h).x2 -lt ($bounds.x2-50)){throw 'volume anchor'}
    Check-Output
    Assert-Compact 464
    Invoke-Action 'mixer-outputs'
    Find-StaticControl Button 'mixer-settings' | Out-Null
    Invoke-Action 'mixer-apps'
    Write-Output 'PASS mixer tab navigation without changing any audio setting'
    Assert-Placement $h 416 16
    Save-Window "volume-wide-$Theme"
    [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$config)
    Assert-Placement $h 360 8
    Assert-Placement $pinned.MainWindowHandle 420 8
    Save-Window "volume-$Theme"
    Send-Key 27
    if(!$ui.WaitForExit(3000)){throw 'escape'}
    Hit 12
    Await-Panel '日历'
    Hit 12
    if(!$ui.WaitForExit(3000)){throw 'clock toggle'}
    Hit ($width-12)
    Await-Panel '音量'
    [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$config.Replace('["clock"]','["volume"]').Replace('["center","volume"]','["center"]'))
    Wait-Condition { (Get-Rect $h).x -lt ($bounds.x+50) } 'moved volume anchor'
    [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$config.Replace('["center","volume"]','["center"]'))
    if(!$ui.WaitForExit(3000) -or $pinned.HasExited){throw 'removed widget cleanup'}
    Hit ($width/2)
    if(!$pinned.WaitForExit(3000)){throw 'sidebar toggle'}
    Hit ($width-12)
    Await-Panel '控制中心'
    Find-StaticControl Button 'center-settings' | Out-Null
    foreach($id in 'volume-status','volume-slider','volume-level'){
        $byId=New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::AutomationIdProperty,$id)
        if($root.FindFirst([Windows.Automation.TreeScope]::Descendants,$byId)){throw "Unexpected $id in control center"}
    }
    Save-Window "control-$Theme"
    if((Get-Columns) -ne $original){throw 'layout changed'}
    Write-Output 'PASS panel replacement, Escape, toggle, moved/removed volume, control center and layout'
} finally {
    if($p -and !$p.HasExited) {
        & $ctl quit
        if(!$p.WaitForExit(5000)){[void]$p.CloseMainWindow();Write-Warning 'demo exit timed out'}
    }
    foreach($proc in Get-Process lattide-settings -ErrorAction SilentlyContinue){
        if($proc.Path -eq "$Bin\lattide-settings.exe"){[void]$proc.CloseMainWindow();[void]$proc.WaitForExit(3000)}
    }
    Remove-Item -LiteralPath $env:LATTIDE_CONFIG -ErrorAction SilentlyContinue
    $env:LATTIDE_CONFIG=$oldConfig
    $env:LATTIDE_APPEARANCE=$oldTheme
}
