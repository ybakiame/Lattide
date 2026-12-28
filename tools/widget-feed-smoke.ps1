# Launch an isolated demo. Only a child of this script's own manager may be killed.
param([Parameter(Mandatory=$true)][string]$Bin)
$ErrorActionPreference='Stop'
$Bin=(Resolve-Path -LiteralPath $Bin).ProviderPath
. "$PSScriptRoot/test-windows.ps1"
$ctl="$Bin\lattidectl.exe"
$exe="$Bin\lattide.exe"
if([Demo]::FindWindow('Lattide.Bar','Lattide') -ne [IntPtr]::Zero){throw 'Exit Lattide first'}
$old=$env:LATTIDE_CONFIG
$env:LATTIDE_CONFIG=Join-Path $env:TEMP ("lattide-"+[guid]::NewGuid()+".toml")
$ci=$env:LATTIDE_CONFIG+'.widget-6369000000000000.json'
$jobs=$env:LATTIDE_CONFIG+'.widget-6a6f627300000000.json'
$build=$env:LATTIDE_CONFIG+'.build.json'
$manager=$null
$owner=[uint32]0
$all="'custom.first','custom.second','custom.third','build'"
$both="'local.ci','local.jobs'"
function Set-Feeds([string]$grants=$both,[string]$widgets=$all,[string]$enabled='true'){
    $text=@"
gap=10
column_width=35
bar=true
external_enabled=$enabled
widget_sources=[$grants]
widgets_left=[]
widgets_middle=[]
widgets=[$widgets]
custom_widgets=[
  {id='first',name='First',label='{value}',source='local.ci'},
  {id='second',name='Second',label='{percent}',source='local.ci'},
  {id='third',name='Third',label='{detail}',source='local.jobs'},
]
[effects]
animation_ms=0
"@
    [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$text)
}
function Get-Readers([string]$kind='feed'){
    Get-CimInstance Win32_Process -Filter "Name='lattide.exe' AND ParentProcessId=$($manager.Id)" |
        Where-Object {$_.ExecutablePath -eq $exe -and $_.CommandLine -match "\s--$kind-host\s*$"}
}
function Get-State {
    if($manager.HasExited){throw 'manager exited'}
    $raw=& $ctl status
    if($LASTEXITCODE -ne 0 -or $raw -match 'secret|First|Second|Third|"(value|percent|detail|title|path)"'){throw 'missing or leaking diagnostics'}
    $state=$raw|ConvertFrom-Json
    if($state.warning){throw 'manager warning'}
    $state
}
function Get-Feed([string]$source){
    (Get-State).widget_hosts|Where-Object {$_.source -eq $source}
}
function Wait-Feed([string]$source,[string]$status){
    Wait-Condition { (Get-Feed $source).status -eq $status } "$source $status"
}
function Assert-Denied([string]$arguments){
    $blocked=Start-Process $ctl -ArgumentList $arguments -PassThru -NoNewWindow -Wait
    if(!$blocked.ExitCode){throw "allowed $arguments"}
}
try{
    Set-Feeds
    & $ctl widget publish local.ci secret-value --percent 65 --detail secret-detail --status running
    if($LASTEXITCODE -ne 0){throw 'offline publish'}
    & $ctl widget publish local.jobs secret-jobs --status warning
    if($LASTEXITCODE -ne 0){throw 'offline jobs'}
    Assert-Denied 'widget publish local.build bad'
    Assert-Denied 'widget clear local.other'
    $manager=Start-Process $exe -ArgumentList demo -PassThru
    Wait-Condition { [Demo]::FindWindow('Lattide.Bar','Lattide') -ne [IntPtr]::Zero } 'demo bar'
    [void][Demo]::GetWindowThreadProcessId([Demo]::FindWindow('Lattide.Bar','Lattide'),[ref]$owner)
    if($owner -ne $manager.Id){throw 'wrong manager'}
    Wait-Feed local.ci running
    Wait-Feed local.jobs warning
    Wait-Condition { (Get-State).build -eq 'idle' } 'build reader'
    $first=Get-Feed local.ci
    if($first.protocol -ne 1 -or !$first.updated_unix -or $first.retries){throw 'wrong feed diagnostics'}
    if((Get-State).widget_hosts.Count -ne 2){throw 'duplicate diagnostics'}
    $readers=@(Get-Readers)
    if($readers.Count -ne 2){throw 'expected two shared readers'}
    Set-Feeds $both "'custom.third','custom.second','build'"
    Start-Sleep -Milliseconds 850
    $next=@(Get-Readers)
    if($next.Count -ne 2 -or (Compare-Object $readers.ProcessId $next.ProcessId)){throw 'changed readers after removing one duplicate'}
    Write-Output 'PASS separate offline sources, one reader per grant, private diagnostics'
    & $ctl widget publish local.ci secret-expire --ttl 2
    Wait-Feed local.ci success
    Wait-Feed local.ci stale
    [IO.File]::WriteAllText($ci,[IO.File]::ReadAllText($jobs))
    Wait-Feed local.ci denied
    [IO.File]::WriteAllText($ci,'{"source":"local.ci","schema_version":1,"value":"secret","status":"success","ttl_ms":1000,"action":"quit"}')
    Wait-Feed local.ci invalid
    [IO.File]::WriteAllText($ci,('x'*2049))
    Wait-Feed local.ci oversize
    & $ctl widget clear local.ci
    Wait-Feed local.ci idle
    & $ctl widget publish local.ci secret-new --status failed
    Wait-Feed local.ci failed
    Wait-Feed local.jobs warning
    Write-Output 'PASS expiry, cross-source denial, actions and oversize rejected, clear and recovery'
    $reader=Get-Process -Id $next[0].ProcessId
    [void]$reader.Handle
    if($reader.Path -ne $exe -or $reader.HasExited -or $reader.Id -notin @(Get-Readers).ProcessId){throw 'wrong child'}
    $reader.Kill()
    if(!$reader.WaitForExit(5000)){throw 'child exit'}
    Wait-Condition {
        $state=Get-State
        @($state.widget_hosts|Where-Object {$_.retries -eq 1 -and $_.protocol -eq 1}).Count -eq 1 -and
        @($state.widget_hosts|Where-Object {$_.retries -eq 0 -and $_.protocol -eq 1}).Count -eq 1
    } 'only crashed reader reconnected'
    Wait-Feed local.ci failed
    Wait-Feed local.jobs warning
    Set-Feeds "'local.jobs'"
    Wait-Feed local.ci denied
    Wait-Condition { @(Get-Readers).Count -eq 1 } 'individual revoke'
    $revoked=Get-Feed local.ci
    if($revoked.protocol -or $revoked.retries -or $revoked.updated_unix){throw 'revoked source retained diagnostics'}
    Assert-Denied 'widget clear local.ci'
    Assert-Denied 'widget publish local.ci denied'
    & $ctl widget publish local.jobs secret-ok
    Wait-Feed local.jobs success
    Set-Feeds $both $all 'false'
    Wait-Feed local.ci denied
    Wait-Feed local.jobs denied
    Wait-Condition { (Get-State).build -eq 'denied' -and !(Get-Readers) -and !(Get-Readers 'build') } 'global revoke'
    Assert-Denied 'widget publish local.jobs denied'
    Assert-Denied 'widget clear local.jobs'
    Assert-Denied 'build success'
    Assert-Denied 'build clear'
    Write-Output 'PASS independent restart, individual and global revocation including build'
    Set-Feeds $both "'clock'"
    Wait-Condition { (Get-State).widget_hosts.Count -eq 0 -and !(Get-Readers) } 'hidden subscriptions'
    Set-Feeds
    Wait-Feed local.ci failed
    Wait-Feed local.jobs success
    $children=@(Get-Readers|ForEach-Object {Get-Process -Id $_.ProcessId})
    foreach($child in $children){[void]$child.Handle}
    & $ctl quit
    if(!$manager.WaitForExit(6000)){throw 'manager exit'}
    foreach($child in $children){if(!$child.WaitForExit(5000)){throw 'reader left behind'}}
    Write-Output 'PASS hidden, re-enabled and cleaned up on exit'
}finally{
    if($manager -and !$manager.HasExited -and $owner -eq $manager.Id){
        & $ctl quit
        [void]$manager.WaitForExit(6000)
    }
    Remove-Item -LiteralPath $env:LATTIDE_CONFIG,$ci,$jobs,$build -ErrorAction SilentlyContinue
    $env:LATTIDE_CONFIG=$old
}
