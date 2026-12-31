param([Parameter(Mandatory=$true)][string]$Bin,[string]$Screenshots)
# Exercise a private demo only. Never send input or quit to an existing manager.
$ErrorActionPreference='Stop'
$Bin=(Resolve-Path -LiteralPath $Bin).ProviderPath
. "$PSScriptRoot/test-windows.ps1"
. "$PSScriptRoot/test-ui.ps1"
. "$PSScriptRoot/test-widget.ps1"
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
[panels]
show_header=true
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

function Wait-Workers([int]$count) {
    Wait-Condition {
        if(!(Test-DemoOwner)){throw 'Lost demo bar'}
        $children=Get-CimInstance Win32_Process -Filter "Name='lattide.exe' AND ParentProcessId=$($manager.Id)"
        @($children | Where-Object {
            $_.ExecutablePath -eq $exe -and $_.CommandLine -match '\s--widget-host\s*$'
        }).Count -eq $count
    } "$count widget workers"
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
