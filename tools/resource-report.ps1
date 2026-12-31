# Compare like workloads within one uninterrupted manager/guard session.
param([Parameter(Mandatory)][string]$Resources,
      [string]$Health="$env:LOCALAPPDATA\Lattide\health.csv",
      [ValidateRange(0,150)][int]$ToleranceSeconds=150)
$ErrorActionPreference='Stop'
# Index by manager and five-minute interval. A resume or a clock jump starts
# another segment even if both process IDs and all window counts match.
$index=@{}
$segment=0
$prev=$null
if(!(Test-Path -LiteralPath $Health)){throw "No desktop samples yet: $Health"}
foreach($row in (& "$PSScriptRoot/read-health.ps1" -Path $Health)){
    $time=[long]$row.unix
    $gap=$time-[long]$prev.unix
    $age=[long]$row.uptime_s-[long]$prev.uptime_s
    if(!$prev -or $prev.pid -ne $row.pid -or $prev.event -eq 'stop' -or
       $row.event -eq 'resume' -or $gap -lt 0 -or $gap -gt 330 -or
       $age -lt 0 -or $age -gt 330 -or [Math]::Abs($gap-$age) -gt 2){
        $segment++
    }
    $row | Add-Member NoteProperty Segment $segment
    $key="$($row.pid)/$([Math]::Floor($time/300))"
    $index[$key]+=@($row)
    $prev=$row
}
$groups=@{}
$skipped=0
$last=$null
$part=0
foreach($r in (Import-Csv -LiteralPath $Resources)){
    if($r.StableCount -ne 'True' -or $r.LayoutReady -ne 'True' -or $r.BarErrors -ne '0'){$skipped++;continue}
    $t=[DateTimeOffset]::Parse($r.Time).ToUnixTimeSeconds()
    $bucket=[Math]::Floor($t/300)
    $near=$null
    $best=$ToleranceSeconds+1
    foreach($n in (($bucket-1)..($bucket+1))){
        foreach($h in $index["$($r.Manager)/$n"]){
            $d=[Math]::Abs($t-[long]$h.unix)
            if($d -lt $best){$near=$h;$best=$d}
            elseif($d -eq $best){$near=$null}
        }
    }
    if(!$near -or $near.event -ne 'sample' -or [long]$near.uptime_s -lt 300 -or
       [long]$near.uptime_s+$t-[long]$near.unix -lt 300){$skipped++;continue}
    if($last -and ($t -le $last -or $t-$last -gt 330)){$part++}
    $last=$t
    # Health counts cover all managed clients at a nearby timestamp.
    # The live layout covers the current virtual desktop on all displays.
    $key=($r.Manager,$r.Guard,$near.Segment,$part,$near.windows,$r.Surfaces,
          $r.DisplayProfile,$r.Bars,$r.TsxHosts,$r.LayoutWindows) -join '/'
    if(!$groups.ContainsKey($key)){
        $groups[$key]=[pscustomobject]@{First=$r;Last=$r;Windows=$near.windows;Samples=0;MaxOffset=0}
    }
    $group=$groups[$key]
    $group.Last=$r
    $group.Samples++
    $group.MaxOffset=[Math]::Max([long]$group.MaxOffset,[long]$best)
}
if($skipped){Write-Verbose "Excluded $skipped unstable, unmatched or warm-up samples."}
foreach($g in ($groups.Values | Sort-Object {$_.First.Time})){
    $a=$g.First
    $b=$g.Last
    $result=[ordered]@{Manager=$a.Manager;Guard=$a.Guard;HealthWindows=$g.Windows;Surfaces=$a.Surfaces
        Displays=$a.Displays;DisplayProfile=$a.DisplayProfile;Bars=$a.Bars;TsxHosts=$a.TsxHosts;LayoutWindows=$a.LayoutWindows
        Samples=$g.Samples;First=$a.Time;Last=$b.Time;MaxOffsetSeconds=$g.MaxOffset}
    foreach($role in 'Manager','Guard'){
        foreach($counter in 'PrivateBytes','WorkingSet','Handles','Gdi','User'){
            $field="$role$counter"
            if($a.$field -notmatch '^\d+$' -or $b.$field -notmatch '^\d+$'){throw "Missing or invalid $field"}
            $result["${field}Delta"]=if($g.Samples -ge 2){[long]$b.$field-[long]$a.$field}
        }
    }
    [pscustomobject]$result
}
