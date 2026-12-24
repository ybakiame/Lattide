$ErrorActionPreference='Stop'
$dir=Join-Path $env:TEMP ("nhwm-report-"+[guid]::NewGuid())
$null=New-Item -Type Directory $dir
try {
    $health=Join-Path $dir health.csv
    $resources=Join-Path $dir resources.csv
    $header='unix,pid,uptime_s,event,windows,working_set_bytes,handles,gdi,user,cpu_ms'
    $header,'1000,7,0,sample,5,0,0,0,0,0','1300,7,300,sample,5,0,0,0,0,0' |
        Set-Content (Join-Path $dir health.previous.csv) -Encoding Ascii
    $header,'1600,7,600,sample,5,0,0,0,0,0','1900,7,900,sample,6,0,0,0,0,0',
        '2200,7,1200,sample,5,0,0,0,0,0','2500,7,1500,resume,5,0,0,0,0,0',
        '2800,7,1800,sample,5,0,0,0,0,0','3100,7,2100,sample,5,0,0,0,0,0',
        '3400,7,2400,stop,0,0,0,0,0,0' | Set-Content $health -Encoding Ascii
    function New-NhwmResourceSample($second,$value,$count=13,$guard=8,$stable=$true){
        [pscustomobject]@{
            Time=[DateTimeOffset]::FromUnixTimeSeconds($second).ToString('o')
            Manager=7; Guard=$guard; Surfaces=$count; StableCount=$stable
            ManagerPrivateBytes=$value; ManagerWorkingSet=900; ManagerGdi=1; ManagerUser=2; ManagerHandles=3
            GuardPrivateBytes=850; GuardWorkingSet=400; GuardGdi=0; GuardUser=1; GuardHandles=$value
        }
    }
    @(
        New-NhwmResourceSample 1001 0
        New-NhwmResourceSample 1299 0
        New-NhwmResourceSample 1310 100
        New-NhwmResourceSample 1450 1
        New-NhwmResourceSample 1610 104
        New-NhwmResourceSample 1611 1 13 8 $false
        New-NhwmResourceSample 1900 105
        New-NhwmResourceSample 2200 106 15
        New-NhwmResourceSample 2500 107
        New-NhwmResourceSample 2800 108
        New-NhwmResourceSample 3100 109 13 9
        New-NhwmResourceSample 3400 110
    ) | Export-Csv -NoTypeInformation -Path $resources
    $report=Join-Path $PSScriptRoot resource-report.ps1
    $rows=@(& $report -Health $health -Resources $resources)
    if($rows.Count -ne 5 -or $rows[0].Samples -ne 2 -or $rows[0].MaxOffsetSeconds -ne 10 -or
        $rows[0].ManagerPrivateBytesDelta -ne 4 -or $rows[0].GuardHandlesDelta -ne 4 -or
        $rows[1].Windows -ne 6 -or $rows[2].Surfaces -ne 15 -or $rows[4].Guard -ne 9){
        throw 'rotation, matching or grouping failed'
    }
    foreach($item in $rows[1..4]){
        if($item.Samples -ne 1 -or $null -ne $item.ManagerGdiDelta){throw 'single sample reported a delta'}
    }
    $strict=@(& $report -Health $health -Resources $resources -ToleranceSeconds 5)
    if($strict.Count -ne 4){throw 'time tolerance'}
    'PASS resource baseline, rotation, offsets, unstable rows, workloads, guard and resume'
} finally {
    Remove-Item -LiteralPath $dir -Recurse -Force
}
