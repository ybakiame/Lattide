# An isolated demo. Only the test manager's own --build-host may be stopped.
param([Parameter(Mandatory=$true)][string]$Bin)
$ErrorActionPreference='Stop'
$Bin=(Resolve-Path -LiteralPath $Bin).ProviderPath
. "$PSScriptRoot/test-windows.ps1"
$ctl="$Bin\lattidectl.exe"
$exe="$Bin\lattide.exe"
if([Demo]::FindWindow('Lattide.Bar','Lattide') -ne [IntPtr]::Zero){throw 'Exit Lattide first'}
$old=$env:LATTIDE_CONFIG
$env:LATTIDE_CONFIG=Join-Path $env:TEMP ("lattide-"+[guid]::NewGuid()+".toml")
$feed=$env:LATTIDE_CONFIG+'.build.json'
$manager=$null
$writer=$null
function Set-Widgets([string]$widgets,[bool]$enabled=$true,[string]$source='local.build'){
    $flag=$enabled.ToString().ToLowerInvariant()
    $text="gap=10`ncolumn_width=35`nbar=$flag`nbuild_source='$source'`nwidgets=[$widgets]`n[effects]`nanimation_ms=0`n"
    [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$text)
}
function Readers {
    Get-CimInstance Win32_Process -Filter "Name='lattide.exe' AND ParentProcessId=$($manager.Id)" |
        Where-Object {$_.ExecutablePath -eq $exe -and $_.CommandLine -match '\s--build-host\s*$'}
}
function Status {
    if($manager.HasExited){throw 'manager exited'}
    $s=& $ctl status|ConvertFrom-Json
    if($LASTEXITCODE -ne 0 -or $s.warning){throw 'manager status failed'}
    $s.build
}
function Wait-State([string]$expected){
    Wait-Condition { (Status) -eq $expected } "build $expected"
}
function Publish([string]$state,[int]$seconds=60){
    & $ctl build $state $seconds
    if($LASTEXITCODE -ne 0){throw 'publisher failure'}
    Wait-State $state
}
function Layout {
    $layout=& $ctl watch --once|ConvertFrom-Json
    if($layout.windows.Count -ne 3 -or $layout.workspace -ne 1){throw 'demo layout missing'}
    foreach($w in $layout.windows){
        $r=Get-Rect ([IntPtr]$w.id)
        "$($w.id)/$($w.column)/$($w.row)/$($r.x)/$($r.y)/$($r.x2)/$($r.y2)"
    }
}
function Check-Layout {
    Wait-Condition { ((Layout) -join ';') -eq $before } 'window geometry after host change'
}
try{
    Set-Widgets '"clock"'
    $manager=Start-Process $exe -ArgumentList demo -PassThru
    Wait-Condition { [Demo]::FindWindow('Lattide.Bar','Lattide') -ne [IntPtr]::Zero } 'demo bar'
    $owner=[uint32]0
    [void][Demo]::GetWindowThreadProcessId([Demo]::FindWindow('Lattide.Bar','Lattide'),[ref]$owner)
    if($owner -ne $manager.Id){throw 'wrong manager'}
    Wait-State 'off'
    if(@(Readers).Count){throw 'host started before opt-in'}
    $before=(Layout) -join ';'
    Set-Widgets '"build","clock"'
    Wait-State 'idle'
    $hosts=@(Readers)
    if($hosts.Count -ne 1){throw 'missing or duplicate reader'}
    $reader=Get-Process -Id $hosts[0].ProcessId
    [void]$reader.Handle
    Publish 'running' 2
    Wait-State 'stale'
    Publish 'warning'
    Publish 'failed'
    Publish 'success'
    Set-Widgets '"clock","build"'
    Start-Sleep -Milliseconds 650
    if($reader.HasExited -or (Status) -ne 'success'){throw 'reorder restarted reader'}
    Check-Layout
    Write-Output 'PASS disabled by default, expiry, all build states, reorder without restart'
    [IO.File]::WriteAllText($feed,'{"source":"local.build","schema_version":1,"state":"success","ttl_ms":60000,"action":"quit"}')
    Wait-State 'invalid'
    [IO.File]::WriteAllText($feed,('x'*32768))
    Wait-State 'oversize'
    $writer=Start-Process (Join-Path $PSHOME pwsh.exe) -WindowStyle Hidden -ArgumentList '-NoProfile -NonInteractive -Command "$f=$env:LATTIDE_CONFIG+''.build.json'';for($i=0;$i -lt 800;$i++){try{[IO.File]::WriteAllText($f,''bad'')}catch{};Start-Sleep -Milliseconds 1}"' -PassThru
    foreach($n in 2,1){
        $reply=& $ctl workspace $n --result | ConvertFrom-Json
        if($reply.result -ne 'applied'){throw 'navigation blocked during flood'}
    }
    if(!$writer.WaitForExit(18000) -or $writer.ExitCode -ne 0){throw 'publisher failed'}
    Wait-State 'invalid'
    Publish 'success'
    Check-Layout
    Write-Output 'PASS invalid action, oversized file, burst writes and workspace navigation'
    if($reader.HasExited -or $reader.Path -ne $exe){throw 'reader changed'}
    $details=(& $ctl status|ConvertFrom-Json).build_host
    if($details.source -ne 'local.build' -or $details.protocol -ne 2 -or !$details.updated_unix -or $details.retries -ne 0){throw 'wrong build diagnostics'}
    $reader.Refresh()
    $working=$reader.WorkingSet64
    $privateBytes=$reader.PrivateMemorySize64
    $timer=[Diagnostics.Stopwatch]::StartNew()
    $reader.Kill()
    if(!$reader.WaitForExit(5000)){throw 'old host exit'}
    Wait-Condition {
        $snapshot=& $ctl status|ConvertFrom-Json
        $snapshot.build -eq 'success' -and $snapshot.build_host.retries -eq 1 -and $snapshot.build_host.protocol -eq 2
    } 'reconnected and received fresh data'
    $timer.Stop()
    Write-Output "MEASURE reader working_bytes=$working private_bytes=$privateBytes reconnect_to_status_ms=$($timer.ElapsedMilliseconds)"
    Wait-Condition { $next=@(Readers); $next.Count -eq 1 -and $next[0].ProcessId -ne $reader.Id } 'isolated host restart'
    Wait-State 'success'
    Check-Layout
    Set-Widgets '"clock","build"' $true 'local.ci'
    Wait-State 'denied'
    $details=(& $ctl status|ConvertFrom-Json).build_host
    if($details.source -ne 'local.ci' -or $details.updated_unix -or $details.retries -ne 0){throw 'stale grant or timestamp'}
    $beforeDenied=[IO.File]::ReadAllText($feed)
    $blocked=Start-Process $ctl -ArgumentList 'build clear' -NoNewWindow -PassThru -Wait
    if(!$blocked.ExitCode -or [IO.File]::ReadAllText($feed) -ne $beforeDenied){throw 'wrong source cleared snapshot'}
    & $ctl build --source local.ci warning
    if($LASTEXITCODE -ne 0){throw 'authorized write failed'}
    Wait-State 'warning'
    [IO.File]::WriteAllText($feed,'{"source":"local.ci","schema_version":7,"state":"success","ttl_ms":60000}')
    Wait-State 'incompatible'
    [IO.File]::WriteAllText($feed,'{"source":"core.focus","schema_version":1,"state":"success","ttl_ms":60000}')
    Wait-State 'denied'
    & $ctl build --source local.ci clear
    Wait-State 'idle'
    Set-Widgets '"clock","build"' $true 'off'
    Wait-State 'denied'
    Wait-Condition { @(Readers).Count -eq 0 } 'grant revoked'
    $details=(& $ctl status|ConvertFrom-Json).build_host
    if($details.source -or $details.protocol -or $details.updated_unix){throw 'grant retained after revocation'}
    Check-Layout
    Write-Output 'PASS source switch, denied clear, namespace conflict, version mismatch and revocation'
    Set-Widgets '"clock"'
    Wait-State 'off'
    Wait-Condition { @(Readers).Count -eq 0 } 'hidden no child'
    Set-Widgets '"build"'
    Wait-State 'idle'
    Set-Widgets '"build"' $false
    Wait-State 'off'
    Wait-Condition { @(Readers).Count -eq 0 } 'disabled bar no child'
    Set-Widgets '"build"'
    Wait-State 'idle'
    Check-Layout
    $child=Get-Process -Id (@(Readers)[0].ProcessId)
    [void]$child.Handle
    & $ctl quit
    if(!$manager.WaitForExit(6000) -or !$child.WaitForExit(5000)){throw 'orphan reader'}
    Write-Output 'PASS crash recovery, layout preserved, removal, bar shutdown and exit cleanup'
}finally{
    if($writer -and !$writer.HasExited){$writer.Kill();$writer.WaitForExit()}
    if($manager -and !$manager.HasExited -and $owner -eq $manager.Id){
        & $ctl quit
        [void]$manager.WaitForExit(6000)
    }
    Remove-Item -LiteralPath $env:LATTIDE_CONFIG,$feed -ErrorAction SilentlyContinue
    $env:LATTIDE_CONFIG=$old
}
