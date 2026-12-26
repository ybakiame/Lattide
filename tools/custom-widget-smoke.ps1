param([Parameter(Mandatory=$true)][string]$Bin,[string]$Screenshots)
# Exercise a private demo only. Never send input or quit to an existing manager.
$ErrorActionPreference='Stop'
$Bin=(Resolve-Path $Bin).Path
. "$PSScriptRoot/test-windows.ps1"
. "$PSScriptRoot/test-ui.ps1"
if(Get-Process -Name lattide,lattide-settings -ErrorAction SilentlyContinue){throw 'Exit Lattide first'}
$exe="$Bin\lattide.exe"
$ctl="$Bin\lattidectl.exe"
$oldConfig=$env:LATTIDE_CONFIG
$env:LATTIDE_CONFIG=Join-Path $env:TEMP ("lattide-"+[guid]::NewGuid()+".toml")
$manager=$null
$bar=[IntPtr]::Zero

function Set-Counters([switch]$HideFirst,[switch]$HideSecond) {
    $left=if(!$HideFirst){"'custom.first'"}
    $right=if(!$HideSecond){"'custom.second'"}
    $config=@"
gap=8
column_width=50
bar=true
widgets_left=[$left]
widgets_middle=[]
widgets=[$right]
"@
    # Identical source and initial state. Only button events change the count.
    $template=@'
[[custom_widgets]]
id="INSTANCE"
name="DISPLAY"
label="{name} {script}"
width=120
on_click="popup"
on_right="sidebar"
script_enabled=true
script="""
state.n ??= 0;
if (event === "button" && data.button === 1) state.n++;
if (event === "button" && data.button === 2) state.n--;
return {text: String(state.n)};
"""
panel=[
  {kind="text",text="{name} {script}"},
  {kind="row",children=[
    {kind="button",text="Increment"},
    {kind="button",text="Decrement"},
  ]},
]
'@
    $first=$template.Replace('INSTANCE','first').Replace('DISPLAY','First')
    $second=$template.Replace('INSTANCE','second').Replace('DISPLAY','Second')
    [IO.File]::WriteAllText($env:LATTIDE_CONFIG,($config,$first,$second -join "`n"))
}

function Test-DemoOwner {
    if(!$manager -or $manager.HasExited -or $bar -eq [IntPtr]::Zero){return $false}
    $owner=[uint32]0
    [void][Demo]::GetWindowThreadProcessId($bar,[ref]$owner)
    return $owner -eq $manager.Id -and [Demo]::FindWindow('Lattide.Bar','Lattide') -eq $bar
}

function Wait-Workers([int]$count) {
    Wait-Condition {
        if(!(Test-DemoOwner)){throw 'Lost demo bar'}
        $children=Get-CimInstance Win32_Process -Filter "Name='lattide.exe' AND ParentProcessId=$($manager.Id)"
        @($children | Where-Object {
            $_.ExecutablePath -eq $exe -and $_.CommandLine -match '\s--widget-host\s*$'
        }).Count -eq $count
    } "$count widget workers"
}

function Open-Counter([string]$instance,[string]$mode) {
    if(!(Test-DemoOwner)){throw 'Unexpected manager'}
    $rect=Get-Rect $bar
    $x=if($instance -eq 'first'){12}else{$rect.x2-$rect.x-12}
    # WM_LBUTTONUP / WM_RBUTTONUP, with coordinates in the bar client area.
    $message=if($mode -eq 'popup'){0x202}else{0x205}
    [void][Shot]::SendMessage($bar,$message,[IntPtr]::Zero,[IntPtr]$x)
    $found=@{}
    Wait-Condition {
        $children=Get-CimInstance Win32_Process -Filter "Name='lattide-settings.exe' AND ParentProcessId=$($manager.Id)"
        $child=$children | Where-Object {
            $_.ExecutablePath -eq "$Bin\lattide-settings.exe" -and
            $_.CommandLine -match "\s--widget\s+$instance\s+$mode\s"
        } | Select-Object -First 1
        if(!$child){return $false}
        $found.ui=Get-Process -Id $child.ProcessId -ErrorAction SilentlyContinue
        $found.ui.MainWindowHandle -ne [IntPtr]::Zero -and $found.ui.MainWindowTitle -eq 'Lattide · 小组件'
    } "$instance $mode window"
    return $found.ui
}

function Assert-Counter($panel,[string]$expected,[string]$modeButton) {
    Wait-Condition {
        if($panel.HasExited){throw "Panel closed while waiting for $expected"}
        try {
            $root=[Windows.Automation.AutomationElement]::FromHandle($panel.MainWindowHandle)
            $label=Find-StaticControl Text 'widget-text'
            if($label.Current.Name -ne $expected){return $false}
            Find-StaticControl Button $modeButton | Out-Null
            return $true
        } catch {
            # A live update can replace elements between discovery and reading.
            if($_.Exception.Message -like 'Missing *' -or $_.Exception.GetBaseException() -is [Windows.Automation.ElementNotAvailableException]){return $false}
            throw
        }
    } "$expected and $modeButton"
}

function Invoke-WidgetButton($panel,[string]$label) {
    $root=[Windows.Automation.AutomationElement]::FromHandle($panel.MainWindowHandle)
    if($label -in @('widget-close','widget-pin','widget-unpin')){
        $button=Find-StaticControl Button $label
    }else{
        $button=Find-Control Button $label
        if($button.Current.AutomationId -ne 'widget-action'){throw "Wrong action control for $label"}
    }
    $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}

try {
    Set-Counters
    $check=Start-Process $exe -ArgumentList check -PassThru -Wait
    if($check.ExitCode -ne 0){throw 'Invalid test config'}
    $manager=Start-Process $exe -ArgumentList demo -PassThru
    Wait-Condition { [Demo]::FindWindow('Lattide.Bar','Lattide') -ne [IntPtr]::Zero } 'demo bar'
    $bar=[Demo]::FindWindow('Lattide.Bar','Lattide')
    Wait-Workers 2

    $popup=Open-Counter first popup
    Assert-Counter $popup 'First 0' widget-pin
    Invoke-WidgetButton $popup Increment
    Assert-Counter $popup 'First 1' widget-pin
    $h=$popup.MainWindowHandle
    Save-Window 'custom-widget-popup'
    Invoke-WidgetButton $popup widget-close
    if(!$popup.WaitForExit(5000)){throw 'Popup close failed'}

    $sidebar=Open-Counter second sidebar
    Assert-Counter $sidebar 'Second 0' widget-unpin
    Invoke-WidgetButton $sidebar Decrement
    Assert-Counter $sidebar 'Second -1' widget-unpin
    $h=$sidebar.MainWindowHandle
    Save-Window 'custom-widget-sidebar'

    Invoke-WidgetButton $sidebar widget-unpin
    Assert-Counter $sidebar 'Second -1' widget-pin
    Invoke-WidgetButton $sidebar widget-pin
    Assert-Counter $sidebar 'Second -1' widget-unpin
    $popup=Open-Counter first popup
    Assert-Counter $popup 'First 1' widget-pin
    Invoke-WidgetButton $popup Decrement
    Assert-Counter $popup 'First 0' widget-pin
    Assert-Counter $sidebar 'Second -1' widget-unpin
    Write-Output 'PASS native click and right-click, UIA button routing, independent counters and popup reopen'

    Set-Counters -HideFirst
    if(!$popup.WaitForExit(5000)){throw 'Hidden popup still running'}
    Wait-Workers 1
    Assert-Counter $sidebar 'Second -1' widget-unpin
    Invoke-WidgetButton $sidebar Increment
    Assert-Counter $sidebar 'Second 0' widget-unpin
    Set-Counters -HideFirst -HideSecond
    if(!$sidebar.WaitForExit(5000)){throw 'Hidden sidebar still running'}
    Wait-Workers 0
    Write-Output 'PASS hot reload closed only the removed panels and released both workers'
} finally {
    try {
        if(Test-DemoOwner){
            & $ctl quit
            if(!$manager.WaitForExit(6000)){throw 'Demo exit timed out'}
        }
    } finally {
        Remove-Item -LiteralPath $env:LATTIDE_CONFIG -ErrorAction SilentlyContinue
        $env:LATTIDE_CONFIG=$oldConfig
    }
}
