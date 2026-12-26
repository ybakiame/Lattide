# An isolated demo. Only the test manager's own --build-host may be stopped.
param([Parameter(Mandatory=$true)][string]$Bin)
$ErrorActionPreference='Stop'
$Bin=(Resolve-Path $Bin).Path
. "$PSScriptRoot/test-windows.ps1"
$ctl="$Bin\lattidectl.exe"
$exe="$Bin\lattide.exe"
if([Demo]::FindWindow('Lattide.Bar','Lattide') -ne [IntPtr]::Zero){throw 'Exit Lattide first'}
$old=$env:LATTIDE_CONFIG
$env:LATTIDE_CONFIG=Join-Path $env:TEMP ("lattide-"+[guid]::NewGuid()+".toml")
$feed=$env:LATTIDE_CONFIG+'.build.json'
$manager=$null
$writer=$null
function Set-Widgets([string]$widgets,[bool]$enabled=$true){
    $flag=$enabled.ToString().ToLowerInvariant()
    $text="gap=10`ncolumn_width=35`nbar=$flag`nwidgets=[$widgets]`n[effects]`nanimation_ms=0`n"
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
    $writer=Start-Process powershell.exe -WindowStyle Hidden -ArgumentList '-NoProfile -NonInteractive -Command "$f=$env:LATTIDE_CONFIG+''.build.json'';for($i=0;$i -lt 800;$i++){try{[IO.File]::WriteAllText($f,''bad'')}catch{};Start-Sleep -Milliseconds 1}"' -PassThru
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
    $reader.Kill()
    if(!$reader.WaitForExit(5000)){throw 'old host exit'}
    Wait-Condition { $next=@(Readers); $next.Count -eq 1 -and $next[0].ProcessId -ne $reader.Id } 'isolated host restart'
    Wait-State 'success'
    Check-Layout
    & $ctl build clear
    Wait-State 'idle'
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
