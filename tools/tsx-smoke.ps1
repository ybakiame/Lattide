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
$work=Join-Path $env:TEMP ("lattide-"+[guid]::NewGuid())
[void][IO.Directory]::CreateDirectory($work)
$env:LATTIDE_CONFIG=Join-Path $work "demo.toml"
$manager=$null
$bar=[IntPtr]::Zero

function Set-Project([string]$stage){
    $enabled=if($stage -in 'off','revoked'){'false'}else{'true'}
    $prefix=if($stage -eq 'params'){'Adjusted'}else{'First'}
    $dir=Join-Path $work $stage
    & "$Bin/lattide-ext.exe" new $dir org.example.first
    if($LASTEXITCODE){throw 'Project creation failed'}
    $source=@'
export default function Widget({state,settings,surface,data,ui:{Column,Label,Button}}){
    if(surface==="bar") return <Label>{data.clock}</Label>
    const prefix=surface==="sidebar"?"Pinned":settings.prefix
    return <Column><Label>{prefix+' '+(state.n??0)}</Label><Button onPress={()=>state.n=(state.n??0)+1}>Add</Button></Column>
}
'@
    if($stage -eq 'badframe'){$source='export default function Widget(){throw Error(123)}'}
    if($stage -in 'updated','revoked'){$source=$source.Replace('settings.prefix','"After"')}
    [IO.File]::WriteAllText((Join-Path $dir 'index.tsx'),$source)
    [IO.File]::AppendAllText((Join-Path $dir 'manifest.toml'),@'

[[settings]]
key="prefix"
label="Prefix"
type="text"
default="First"
'@)
    $compiled=(& "$Bin/lattide-ext.exe" compile $dir | ConvertFrom-Json)
    if($LASTEXITCODE){throw 'Project compilation failed'}
    $revision=$compiled.extension.revision
    $root=Join-Path $work 'extensions/org.example.first'
    [void][IO.Directory]::CreateDirectory($root)
    $dest=Join-Path $root $revision
    if($stage -eq 'broken'){$revision='a'*64; $dest=Join-Path $root $revision; [IO.File]::WriteAllText((Join-Path $dir 'index.tsx'),'export default () => {')}
    if(!(Test-Path $dest)){Move-Item -LiteralPath $dir -Destination $dest}
    # The denied local source identifies the config revision in status without
    # authorizing any reader. It is independent of the TSX widget.
    $header=if($stage -eq 'enabled'){'false'}else{'true'}
    $text=@"
gap=8
column_width=50
bar=true
widgets_left=["custom.first"]
widgets_middle=[]
widgets=["custom.probe"]
[panels]
show_header=$header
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
[custom_widgets.extension]
id="org.example.first"
revision="$revision"
version="1.0.0"
permissions=[]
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
    Assert-Counter $popup 'First 0' widget-action
    $root=[Windows.Automation.AutomationElement]::FromHandle($popup.MainWindowHandle)
    if((Find-WidgetControl $root 'widget-pin') -or (Find-WidgetControl $root 'widget-close')){throw 'Unexpected popup toolbar'}
    $config=[IO.File]::ReadAllText($env:LATTIDE_CONFIG)
    [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$config.Replace('show_header=false','show_header=true'))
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
        Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
        $env:LATTIDE_CONFIG=$oldConfig
    }
}
