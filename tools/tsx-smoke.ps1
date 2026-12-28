param([Parameter(Mandatory=$true)][string]$Bin,[string]$Screenshots)
# Exercise the private demo only. No user configuration or desktop input.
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

function Set-Project([string]$stage){
    $enabled=if($stage -in 'off','revoked'){'false'}else{'true'}
    $prefix=if($stage -eq 'params'){'Adjusted'}else{'First'}
    $view="export default function Widget({state,settings}: WidgetContext<{n?:number},{prefix:string}>){return <Column><Label>{settings.prefix+' '+(state.n??0)}</Label><Button onPress={()=>state.n=(state.n??0)+1}>Add</Button></Column>}"
    $sidebar=$view.Replace('settings.prefix', "'Pinned'")
    $popup=if($stage -eq 'broken'){$view.Replace('return <Column>', 'return (')}
        elseif($stage -eq 'badframe'){'export default function Widget(){throw Error(123)}'}
        elseif($stage -in 'updated','revoked'){$view.Replace('settings.prefix', "'After'")}
        else{$view}
    # The denied local source identifies the config revision in status without
    # authorizing any reader. It is independent of the TSX widget.
    $text=@"
gap=8
column_width=50
bar=true
widgets_left=["custom.first"]
widgets_middle=[]
widgets=["custom.probe"]
[[custom_widgets]]
id="first"
name="TSX"
label="TSX"
width=120
on_click="popup"
on_right="sidebar"
script_enabled=$enabled
source="local.secret"
[[custom_widgets.settings]]
key="prefix"
label="Prefix"
type="text"
default="First"
[custom_widgets.values]
prefix="$prefix"
[custom_widgets.tsx]
api=1
version="1.0.0"
permissions=[]
bar="export default function Widget({data}: WidgetContext){return <Label>{data.clock}</Label>}"
popup="$popup"
sidebar="$sidebar"
[[custom_widgets]]
id="probe"
name="Probe"
label="Probe"
source="local.$stage"
"@
    [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$text)
}

function Get-TsxWorkers {
    if(!(Test-DemoOwner)){throw 'Lost demo bar'}
    Get-CimInstance Win32_Process -Filter "Name='lattide-tsx.exe' AND ParentProcessId=$($manager.Id)" |
        Where-Object {$_.ExecutablePath -eq "$Bin\lattide-tsx.exe"}
}

function Wait-Project([string]$stage,[int]$workers){
    Wait-Condition {
        if(!(Test-DemoOwner)){throw 'Lost demo bar'}
        $state=(& $ctl status | ConvertFrom-Json)
        if($LASTEXITCODE -ne 0){throw 'Manager status failed'}
        if($state.widget_hosts.source -contains 'local.secret'){throw 'Undeclared feed was requested'}
        $probe=$state.widget_hosts | Where-Object {$_.source -eq "local.$stage"}
        $probe.status -eq 'denied' -and @(Get-TsxWorkers).Count -eq $workers
    } "$stage config and $workers TSX workers"
}

try {
    Set-Project off
    $check=Start-Process $exe -ArgumentList check -PassThru -Wait
    if($check.ExitCode -ne 0){throw 'Invalid test config'}
    $manager=Start-Process $exe -ArgumentList demo -PassThru
    Wait-Condition { [Demo]::FindWindow('Lattide.Bar','Lattide') -ne [IntPtr]::Zero } 'demo bar'
    $bar=[Demo]::FindWindow('Lattide.Bar','Lattide')
    Wait-Project off 0
    Set-Project enabled
    Wait-Project enabled 1
    $original=(Get-TsxWorkers).ProcessId
    # Allow the initial compilation and the next bar update before clicking.
    Start-Sleep -Milliseconds 650
    $popup=Open-Counter first popup
    Assert-Counter $popup 'First 0' widget-pin
    Invoke-WidgetButton $popup widget-action
    Assert-Counter $popup 'First 1' widget-pin
    $h=$popup.MainWindowHandle
    Save-Window 'tsx-popup'
    Invoke-WidgetButton $popup widget-pin
    Assert-Counter $popup 'Pinned 1' widget-unpin
    Invoke-WidgetButton $popup widget-action
    Assert-Counter $popup 'Pinned 2' widget-unpin
    Save-Window 'tsx-sidebar'
    Invoke-WidgetButton $popup widget-unpin
    Assert-Counter $popup 'First 2' widget-pin
    Write-Output 'PASS opt-in, no undeclared feed, popup and sidebar callbacks with shared state'

    Set-Project params
    Wait-Project params 1
    Assert-Counter $popup 'Adjusted 2' widget-pin
    if((Get-TsxWorkers).ProcessId -ne $original){throw 'Settings change restarted the TSX worker'}
    Write-Output 'PASS settings update retained authorization, worker, state and open popup'

    Set-Project broken
    Wait-Project broken 1
    Assert-Counter $popup 'First 2' widget-pin
    Invoke-WidgetButton $popup widget-action
    Assert-Counter $popup 'First 3' widget-pin
    if((Get-TsxWorkers).ProcessId -ne $original){throw 'Compile failure discarded the previous worker'}
    Set-Project badframe
    Wait-Project badframe 1
    Assert-Counter $popup 'First 3' widget-pin
    Invoke-WidgetButton $popup widget-action
    Assert-Counter $popup 'First 4' widget-pin
    if((Get-TsxWorkers).ProcessId -ne $original){throw 'Invalid first frame discarded the previous worker'}
    Set-Project updated
    Wait-Project updated 1
    Assert-Counter $popup 'After' widget-pin -AnyCount
    Save-Window 'tsx-updated'
    Write-Output 'PASS failed compilation and failed first frame preserved the active worker and controls, corrected project replaced the view'

    Set-Project revoked
    Wait-Project revoked 0
    if(!$popup.WaitForExit(5000)){throw 'Revoked panel still running'}
    Write-Output 'PASS revocation closed the panel and released the TSX worker'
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
