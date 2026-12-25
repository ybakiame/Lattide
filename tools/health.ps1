# Return one object per process lifetime with -History. Never infer user activity.
param([string]$Path = "$env:LOCALAPPDATA\Lattide\health.csv", [switch]$History,
    [DateTimeOffset]$Since=[DateTimeOffset]::MinValue,
    [DateTimeOffset]$Until=[DateTimeOffset]::MaxValue)
$ErrorActionPreference = 'Stop'
if($Until -le $Since){throw 'Until must be later than Since'}
$startUnix=$Since.ToUnixTimeSeconds()
$endUnix=$Until.ToUnixTimeSeconds()
if(!(Test-Path -LiteralPath $Path)){throw "No desktop samples yet: $Path"}
function Measure-LattideSession($session,[bool]$latest) {
    # Keep session identity independent of the selected interval. An end of
    # a report must not masquerade as an unclean exit or a sampling stall.
    $lifetimeLast=$session[-1]
    $session=@($session|Where-Object {[long]$_.unix -ge $startUnix -and [long]$_.unix -lt $endUnix})
    if(!$session.Count){return}
    $first=$session[0]
    $last=$session[-1]
    $observed=0L
    $continuous=0L
    $longest=0L
    $longGaps=0
    $cpu=0L
    for($i=1;$i -lt $session.Count;$i++){
        $prev=$session[$i-1]
        $next=$session[$i]
        $elapsed=[long]$next.unix-[long]$prev.unix
        $uptime=[long]$next.uptime_s-[long]$prev.uptime_s
        if($elapsed -ge 0 -and $elapsed -le 330 -and $uptime -le 330 -and
           [Math]::Abs($elapsed-$uptime) -le 2 -and $next.event -ne "resume"){
            $observed+=$uptime
            $continuous+=$uptime
            $longest=[Math]::Max($longest,$continuous)
            $cpu+=[long]$next.cpu_ms-[long]$prev.cpu_ms
        }else{
            $longGaps++
            $continuous=0L
        }
    }
    # A stop row records zero clients, not the last desktop workload.
    $sample=if($last.event -eq 'stop' -and $session.Count -gt 1){$session[-2]}else{$last}
    $peer=@($session|Where-Object { $_.event -eq 'sample' -and $_.windows -eq $sample.windows -and [long]$_.uptime_s -ge 300 })
    $running=if($latest){Get-Process -Id ([int]$lifetimeLast.pid) -ErrorAction SilentlyContinue}
    $active=($null -ne $running -and $running.ProcessName -eq 'lattide' -and $lifetimeLast.event -ne 'stop' -and
        [Math]::Abs(([DateTimeOffset]$running.StartTime).ToUnixTimeSeconds()-([long]$lifetimeLast.unix-[long]$lifetimeLast.uptime_s)) -lt 60)
    $state=if($lifetimeLast.event -eq 'stop'){'StopRecorded'}elseif(!$active){'NoStopRecord'}elseif(
        [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()-[long]$lifetimeLast.unix -gt 330){'SampleOverdue'}else{'Running'}
    [pscustomobject]@{
        ManagerPid=$last.pid
        Running=$active
        State=$state
        FirstSample=[DateTimeOffset]::FromUnixTimeSeconds([long]$first.unix).LocalDateTime
        LastSample=[DateTimeOffset]::FromUnixTimeSeconds([long]$last.unix).LocalDateTime
        Samples=$session.Count
        StopsInInterval=@($session | Where-Object event -eq 'stop').Count
        ProcessHours=[Math]::Round([double]$last.uptime_s/3600,3)
        SampledHoursExcludingGaps=[Math]::Round($observed/3600,3)
        LongestContinuousSeconds=$longest
        EightHoursSampled=($longest -ge 28800)
        GapsOrResumes=$longGaps
        AverageCpuOneCorePct=$(if($observed){[Math]::Round($cpu/($observed*10.0),3)})
        Windows=$sample.windows
        WorkingSetMiB=[Math]::Round([double]$sample.working_set_bytes/1MB,2)
        Handles=$sample.handles
        GdiObjects=$sample.gdi
        UserObjects=$sample.user
        ComparableSamples=$peer.Count
        MemoryDeltaMiB=$(if($peer.Count -ge 2){[Math]::Round(([double]$peer[-1].working_set_bytes-[double]$peer[0].working_set_bytes)/1MB,2)})
        HandleDelta=$(if($peer.Count -ge 2){[int]$peer[-1].handles-[int]$peer[0].handles})
        GdiDelta=$(if($peer.Count -ge 2){[int]$peer[-1].gdi-[int]$peer[0].gdi})
        UserDelta=$(if($peer.Count -ge 2){[int]$peer[-1].user-[int]$peer[0].user})
    }
}
$session=New-Object 'System.Collections.Generic.List[object]'
$matched=$false
$prior=$null
$previous=[IO.Path]::ChangeExtension($Path,'previous.csv')
foreach($file in @($previous,$Path)){
    if(!(Test-Path -LiteralPath $file)){continue}
    foreach($row in (Import-Csv -LiteralPath $file)){
        if($row.cpu_ms -notmatch '^\d+$'){continue}
        if($row.event -notin 'sample','resume','stop' -or
            "$($row.unix),$($row.pid),$($row.uptime_s),$($row.windows),$($row.working_set_bytes),$($row.handles),$($row.gdi),$($row.user)" -notmatch '^\d+(,\d+){7}$'){
            throw "Invalid health record in $file"
        }
        if($session.Count -and ($row.pid -ne $session[-1].pid -or $session[-1].event -eq 'stop' -or
            [long]$row.uptime_s -lt [long]$session[-1].uptime_s -or [long]$row.cpu_ms -lt [long]$session[-1].cpu_ms)){
            if($matched){
                if($History){Measure-LattideSession $session $false}
                else{$prior=Measure-LattideSession $session $false}
            }
            $matched=$false
            $session.Clear()
        }
        if([long]$row.unix -ge $startUnix -and [long]$row.unix -lt $endUnix){$matched=$true}
        $session.Add($row)
    }
}
if(!$session.Count){throw 'No complete samples'}
if($matched){Measure-LattideSession $session $true}
elseif($null -ne $prior){$prior}
