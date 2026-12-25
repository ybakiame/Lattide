# A date with samples does not establish that a person used the manager.
param([string]$Path="$env:LOCALAPPDATA\Lattide\health.csv",
      [datetime]$FirstDay=(Get-Date).Date.AddDays(-6), [switch]$WithLockHistory)
$ErrorActionPreference='Stop'
$today=(Get-Date).Date
# Keep the original process statistics intact. Split only the additional
# duration at lock boundaries and never assume an unmatched lock ended.
$locks=@()
if($WithLockHistory){
    $locks=@(& "$PSScriptRoot/lock-history.ps1" -Path $Path -Since $FirstDay.Date.AddDays(-7))
}
function Measure-OutsideLocks([datetime]$day,$sessions){
    $start=[DateTimeOffset]$day
    $end=[DateTimeOffset]$day.AddDays(1)
    $cursor=$start
    $best=0L
    foreach($pair in $locks){
        $from=if($pair.LockHint){[DateTimeOffset]$pair.LockHint}else{$start}
        $to=if($pair.UnlockHint){[DateTimeOffset]$pair.UnlockHint}else{$end}
        if($to -le $cursor -or $from -ge $end){continue}
        if($from -gt $cursor){
            foreach($record in (& "$PSScriptRoot/health.ps1" -History -Path $Path -Since $cursor -Until $from)){
                $best=[Math]::Max($best,[long]$record.LongestContinuousSeconds)
            }
        }
        $cursor=$to
        if($cursor -ge $end){return $best}
    }
    if($cursor -gt $start){
        $sessions=@(& "$PSScriptRoot/health.ps1" -History -Path $Path -Since $cursor -Until $end)
    }
    foreach($record in $sessions){$best=[Math]::Max($best,[long]$record.LongestContinuousSeconds)}
    return $best
}
for($offset=0;$offset -lt 7;$offset++){
    $day=$FirstDay.Date.AddDays($offset)
    $sessions=@()
    if($day -le $today){
        $sessions=@(& "$PSScriptRoot/health.ps1" -Path $Path -History -Since ([DateTimeOffset]$day) -Until ([DateTimeOffset]$day.AddDays(1)))
    }
    $longest=0L
    $stops=0
    $breaks=0
    $rows=0
    foreach($s in $sessions){
        $longest=[Math]::Max($longest,[long]$s.LongestContinuousSeconds)
        $stops+=$s.StopsInInterval
        $breaks+=$s.GapsOrResumes
        $rows+=$s.Samples
    }
    $coverage=if($day -gt $today){'Pending'}elseif(!$rows){'NoSamples'}elseif($day -eq $today){'InProgress'}else{'Recorded'}
    $result=[ordered]@{
        Date=$day.ToString('yyyy-MM-dd')
        Coverage=$coverage
        Sessions=$sessions.Count
        Samples=$rows
        Stops=$stops
        Gaps=$breaks
        LongestSeconds=$longest
        EightHours=($longest -ge 28800)
    }
    if($WithLockHistory){
        $result.OutsideKnownLocksSeconds=if($rows){Measure-OutsideLocks $day $sessions}
    }
    [pscustomobject]$result
}
