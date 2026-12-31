# Only aggregate metrics leave the sampler. Device and window IDs are
# compared in memory and deliberately omitted from exported snapshots.
. "$PSScriptRoot/inspection.ps1"

function New-LattideDisplayFields {
    [ordered]@{Displays=$null; DisplayProfile=$null; Bars=$null; BarErrors=$null
        TsxHosts=$null; LayoutWindows=$null; LayoutReady=$false}
}

function Get-LattideVisibleBars([int]$ManagerId) {
    $old=[LattideInspection]::SetThreadDpiAwarenessContext([IntPtr](-4))
    if(!$old){throw 'Cannot read physical bar coordinates'}
    try {
        $h=[IntPtr]::Zero
        while(($h=[LattideInspection]::NextBar($h)) -ne [IntPtr]::Zero){
            if([LattideInspection]::Owner($h) -ne $ManagerId -or ![LattideInspection]::IsWindowVisible($h)){continue}
            $bounds=New-Object LattideInspection+Rect
            if(![LattideInspection]::GetWindowRect($h,[ref]$bounds)){throw 'Bar disappeared'}
            [pscustomobject]@{Bounds=$bounds; Dpi=[LattideInspection]::GetDpiForWindow($h)}
        }
    }finally{[void][LattideInspection]::SetThreadDpiAwarenessContext($old)}
}

function Measure-LattideDisplays($screens,$layout,$bars,$row,[ref]$primary) {
    $row.Displays=$screens.Count
    $row.DisplayProfile=($screens | ForEach-Object {"$($_.bounds[2])x$($_.bounds[3])@$($_.dpi)"}) -join '+'
    $row.Bars=$bars.Count
    $row.BarErrors=0
    # Fullscreen applications can hide their bar. Visible bars must fit
    # distinct work areas, including when margins are enabled.
    $seen=@{}
    foreach($bar in $bars){
        $b=$bar.Bounds
        $match=@(foreach($screen in $screens){
            $x,$y,$w,$height=$screen.work
            if($bar.Dpi -eq $screen.dpi -and $b.left -ge $x -and $b.top -ge $y -and
               $b.right -le $x+$w -and $b.bottom -le $y+$height -and
               $b.right -gt $b.left -and $b.bottom -gt $b.top){$screen.id}
        })
        if($match.Count -ne 1 -or $seen[$match[0]]){$row.BarErrors++}
        else{$seen[$match[0]]=$true}
    }
    $ids=@(foreach($display in $layout.displays){foreach($window in $display.windows){$window.id}})
    $row.LayoutWindows=$ids.Count
    $row.LayoutReady=$false
    if(!$screens.Count -or $layout.displays.Count -ne $screens.Count -or
       $layout.active -notin $screens.id -or @($ids | Sort-Object -Unique).Count -ne $ids.Count){return}
    for($i=0;$i -lt $screens.Count;$i++){
        $display=$layout.displays[$i]
        if($display.display -ne $screens[$i].id -or $display.primary -ne $screens[$i].primary){return}
    }
    $row.LayoutReady=$true
    if($primary){
        if($primary.Value){$row.PrimaryChanged=$primary.Value -ne $screens[0].id}
        $primary.Value=$screens[0].id
    }
}

function Read-LattideDisplays($manager,[string]$bin,$row,[ref]$primary) {
    $bin=(Resolve-Path -LiteralPath $bin).ProviderPath
    if($manager.Path -ne (Join-Path $bin 'lattide.exe')){throw 'Bin must match the active installation'}
    $screens=@(& "$bin\lattide.exe" displays 2>$null | ConvertFrom-Json)
    if($LASTEXITCODE -or !$screens.Count){throw 'No display inventory'}
    $layout=& "$bin\lattidectl.exe" watch --all --once 2>$null | ConvertFrom-Json
    if($LASTEXITCODE -or !$layout){throw 'No layout snapshot'}
    $bars=@(Get-LattideVisibleBars $manager.Id)
    $row.TsxHosts=@(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($manager.Id) AND Name='lattide-tsx.exe'").Count
    if([LattideInspection]::Manager() -ne $manager.Id){throw 'Controller changed'}
    Measure-LattideDisplays $screens $layout $bars $row $primary
}
