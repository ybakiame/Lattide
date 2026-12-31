$ErrorActionPreference='Stop'
$dir=Join-Path $env:TEMP ("lattide-health-"+[guid]::NewGuid())
New-Item -Type Directory $dir|Out-Null
try{
    $file=Join-Path $dir 'health.csv'
    $header='unix,pid,uptime_s,event,windows,working_set_bytes,handles,gdi,user,cpu_ms'
    $header,'100,11,0,sample,5,1234,10,2,1,20','400,11,300,sample,5,1234,10,2,1,320' |
        Set-Content (Join-Path $dir 'health.previous.csv') -Encoding Ascii
    $header,'700,11,600,sample,5,1234,12,2,1,620','701,11,601,stop,0,1234,13,2,1,621' |
        Set-Content $file -Encoding Ascii
    foreach($id in 12,13){
        foreach($n in 0..96){
            $event=if($id -eq 12 -and $n -eq 48){'resume'}else{'sample'}
            "$($id*30000+$n*300),$id,$($n*300),$event,3,100,100,3,3,$($n*300)" | Add-Content $file -Encoding Ascii
        }
    }
    '1234,13,99999,sample,0,' | Add-Content $file -Encoding Ascii
    $results=@(& "$PSScriptRoot/health.ps1" -Path $file -History)
    if($results.Count -ne 3 -or $results[0].State -ne 'StopRecorded' -or $results[0].HandleDelta -ne 2 -or $results[0].Windows -ne 5){throw 'rotation or stop'}
    if($results[1].State -ne 'NoStopRecord' -or $results[1].LongestContinuousSeconds -ne 14400 -or $results[1].EightHoursSampled){throw 'resumed session'}
    if(!$results[2].EightHoursSampled -or $results[2].AverageCpuOneCorePct -ne 0.1 -or $results[2].LongestContinuousSeconds -ne 28800){throw 'continuous session'}
    $latest=@(& "$PSScriptRoot/health.ps1" -Path $file)
    if($latest.Count -ne 1 -or $latest[0].ManagerPid -ne 13){throw 'latest session'}
    $start=[DateTimeOffset]::FromUnixTimeSeconds(100)
    $end=[DateTimeOffset]::FromUnixTimeSeconds(700)
    $early=@(& "$PSScriptRoot/health.ps1" -Path $file -Since $start -Until $end)
    if($early.Count -ne 1 -or $early[0].ManagerPid -ne 11 -or $early[0].Samples -ne 2 -or
        $early[0].LongestContinuousSeconds -ne 300 -or $early[0].StopsInInterval -ne 0 -or
        $early[0].State -ne 'StopRecorded'){throw 'historical half-open interval'}
    $middle=@(& "$PSScriptRoot/health.ps1" -Path $file -History -Since $end -Until ([DateTimeOffset]::FromUnixTimeSeconds(390000)))
    if($middle.Count -ne 2 -or $middle[0].StopsInInterval -ne 1 -or $middle[1].ManagerPid -ne 12){throw 'history interval sessions'}
    $none=@(& "$PSScriptRoot/health.ps1" -Path $file -History -Since ([DateTimeOffset]::FromUnixTimeSeconds(999999)))
    if($none.Count){throw 'empty interval'}
    $short=@(& "$PSScriptRoot/health.ps1" -Path $file -Since ([DateTimeOffset]::FromUnixTimeSeconds(390300)))
    if($short[0].EightHoursSampled -or $short[0].LongestContinuousSeconds -ne 28500){throw 'out-of-range samples counted'}
    $gapFile=Join-Path $dir 'gap.csv'
    $zeros=([string][char]0)*60
    $header,'100,11,0,sample,5,1234,10,2,1,20',"${zeros}500,12,0,sample,2,1234,10,2,1,20" |
        Set-Content $gapFile -Encoding Ascii
    $gap=@(& "$PSScriptRoot/health.ps1" -Path $gapFile -History)
    if($gap.Count -ne 2 -or $gap[1].ManagerPid -ne 12 -or $gap[1].LongestContinuousSeconds -ne 0){throw 'padded restart'}
    "6${zeros}00,12,100,sample,2,1234,10,2,1,30" | Add-Content $gapFile -Encoding Ascii
    try{
        & "$PSScriptRoot/health.ps1" -Path $gapFile | Out-Null
        throw 'embedded corruption accepted'
    }catch{if($_.Exception.Message -notlike 'Invalid health record*'){throw}}
    'PASS interrupted append before restart and rejected embedded corruption'
    $weekFile=Join-Path $dir 'trial.csv'
    $day=[datetime]::Today.AddDays(-4)
    $midnight=([DateTimeOffset]$day.AddDays(1)).ToUnixTimeSeconds()
    $header,"$($midnight-600),11,0,sample,1,150,2,3,4,1","$($midnight-300),11,300,sample,1,150,2,3,4,2",
        "$midnight,11,600,sample,1,150,2,3,4,3","$($midnight+300),11,900,stop,0,150,2,3,4,4",
        "$($midnight+350),12,0,sample,1,150,2,3,4,1","$($midnight+650),12,300,sample,1,150,2,3,4,2" |
        Set-Content $weekFile -Encoding Ascii
    $week=@(& "$PSScriptRoot/trial-week.ps1" -Path $weekFile -FirstDay $day)
    if($week.Count -ne 7 -or $week[0].Samples -ne 2 -or $week[1].Samples -ne 4 -or $week[1].Stops -ne 1 -or
       $week[1].Sessions -ne 2 -or $week[1].LongestSeconds -ne 300 -or $week[2].Coverage -ne 'NoSamples' -or
       $week[6].Coverage -ne 'Pending'){throw 'midnight, restart, missing or future dates'}
    function Get-WinEvent($FilterHashtable,[switch]$Oldest){
        $user=[System.Security.Principal.WindowsIdentity]::GetCurrent().User
        foreach($pair in $fixtureEvents){
            [pscustomobject]@{
                UserId=$user; TimeCreated=$day.AddDays(1).AddSeconds($pair[0])
                Properties=@(@{Value=$pair[1]},@{Value='Sens'})
            }
        }
    }
    $fixtureEvents=@(@(-450,4),@(320,5))
    $filtered=@(& "$PSScriptRoot/trial-week.ps1" -Path $weekFile -FirstDay $day -WithLockHistory)
    if($filtered[0].OutsideKnownLocksSeconds -ne 0 -or $filtered[1].OutsideKnownLocksSeconds -ne 300 -or
       $filtered[0].LongestSeconds -ne 300 -or $filtered[1].Stops -ne 1 -or
       $null -ne $filtered[2].OutsideKnownLocksSeconds){throw 'overnight lock or missing data'}
    $fixtureEvents=@(@(-100,4),@(310,5),@(400,4))
    $pending=@(& "$PSScriptRoot/trial-week.ps1" -Path $weekFile -FirstDay $day -WithLockHistory)
    if($pending[0].OutsideKnownLocksSeconds -ne 300 -or $pending[1].OutsideKnownLocksSeconds -ne 0){
        throw 'multiple locks including pending lock'
    }
    'PASS lock boundaries and incomplete lock (synthetic)'
    'PASS weekly boundaries and separate sessions (synthetic)'
    'PASS rotation, exit, restart, incomplete row, gap, CPU and eight-hour boundary (synthetic)'
}finally{Remove-Item -LiteralPath $dir -Recurse -Force}
