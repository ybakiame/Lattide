$ErrorActionPreference='Stop'
. "$PSScriptRoot/display-state.ps1"
$screens=@(
    @{id='a'; primary=$true; dpi=96; bounds=@(0,0,1920,1080); work=@(0,0,1920,1040)}
    @{id='b'; primary=$false; dpi=288; bounds=@(-2160,0,2160,3840); work=@(-2160,0,2160,3700)}
)
$layout=@{active='b'; displays=@(
    @{display='a'; primary=$true; windows=@()}
    @{display='b'; primary=$false; windows=@(@{id=3})}
)}
$bar=@{Dpi=288; Bounds=@{left=-2152; top=8; right=-8; bottom=116}}
$sample=New-LattideDisplayFields
Measure-LattideDisplays $screens $layout @($bar) $sample
if(!$sample.LayoutReady -or $sample.BarErrors -ne 0 -or $sample.LayoutWindows -ne 1 -or
   $sample.DisplayProfile -ne '1920x1080@96+2160x3840@288'){throw 'Floating bar or empty display'}
Measure-LattideDisplays $screens $layout @($bar,$bar) $sample
if($sample.BarErrors -ne 1){throw 'Duplicate bar'}
$bar.Dpi=96
$layout.displays[0].windows=@(@{id=3})
Measure-LattideDisplays $screens $layout @($bar) $sample
if($sample.LayoutReady -or $sample.BarErrors -ne 1){throw 'Duplicate window or wrong DPI'}
$layout.displays[0].windows=@()
$layout.displays[1].primary=$true
$previous='b'
Measure-LattideDisplays $screens $layout @() $sample ([ref]$previous)
if($sample.LayoutReady -or $previous -ne 'b'){throw 'Stale layout reset the primary baseline'}
$layout.displays=@($layout.displays[0])
$layout.active='a'
Measure-LattideDisplays @($screens[0]) $layout @() $sample ([ref]$previous)
if(!$sample.LayoutReady -or !$sample.PrimaryChanged -or $sample.LayoutWindows -ne 0 -or
   $previous -ne 'a'){throw 'Empty single display after a primary change'}
'PASS display geometry, empty screen, duplicate bar and window, stale primary and DPI'
$dir=Join-Path $env:TEMP ("lattide-report-"+[guid]::NewGuid())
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
    function New-LattideResourceSample($second,$value,$count=13,$guard=8,$stable=$true,$dpi=288,$hosts=2){
        [pscustomobject]@{
            Time=[DateTimeOffset]::FromUnixTimeSeconds($second).ToString('o')
            Manager=7; Guard=$guard; Surfaces=$count; StableCount=$stable
            Displays=2; DisplayProfile="2560x1440@96+3840x2160@$dpi"; Bars=2; BarErrors=0
            TsxHosts=$hosts; LayoutWindows=5; LayoutReady=$true
            ManagerPrivateBytes=$value; ManagerWorkingSet=900; ManagerGdi=1; ManagerUser=2; ManagerHandles=3
            GuardPrivateBytes=850; GuardWorkingSet=400; GuardGdi=0; GuardUser=1; GuardHandles=$value
        }
    }
    @(
        New-LattideResourceSample 1001 0
        New-LattideResourceSample 1299 0
        New-LattideResourceSample 1310 100
        New-LattideResourceSample 1450 1
        New-LattideResourceSample 1610 104
        New-LattideResourceSample 1611 1 13 8 $false
        New-LattideResourceSample 1612 102 -dpi 144
        New-LattideResourceSample 1613 103 -hosts 3
        New-LattideResourceSample 1900 105
        New-LattideResourceSample 2200 106 15
        New-LattideResourceSample 2500 107
        New-LattideResourceSample 2800 108
        New-LattideResourceSample 3100 109 13 9
        New-LattideResourceSample 3400 110
    ) | Export-Csv -NoTypeInformation -Path $resources
    $report=Join-Path $PSScriptRoot resource-report.ps1
    $rows=@(& $report -Health $health -Resources $resources)
    if($rows.Count -ne 7 -or $rows[0].Samples -ne 2 -or $rows[0].MaxOffsetSeconds -ne 10 -or
        $rows[0].ManagerPrivateBytesDelta -ne 4 -or $rows[0].GuardHandlesDelta -ne 4 -or
        $rows[1].DisplayProfile -notlike '*@144' -or $rows[2].TsxHosts -ne 3 -or
        $rows[3].HealthWindows -ne 6 -or $rows[4].Surfaces -ne 15 -or $rows[6].Guard -ne 9){
        throw 'rotation, matching or grouping failed'
    }
    foreach($item in $rows[1..6]){
        if($item.Samples -ne 1 -or $null -ne $item.ManagerGdiDelta){throw 'single sample reported a delta'}
    }
    $strict=@(& $report -Health $health -Resources $resources -ToleranceSeconds 5)
    if($strict.Count -ne 4){throw 'time tolerance'}
    'PASS resource baseline, rotation, offsets, unstable rows, display profiles, TSX hosts, workloads, guard and resume'
} finally {
    Remove-Item -LiteralPath $dir -Recurse -Force
}
