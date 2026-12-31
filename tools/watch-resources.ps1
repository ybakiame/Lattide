# Read-only resource snapshots grouped by display and extension workload.
param([ValidateRange(1,604800)][int]$Seconds=28800,
      [ValidateRange(1,3600)][int]$Interval=300,
      [string]$Bin="$env:LOCALAPPDATA\Programs\Lattide")
$ErrorActionPreference='Stop'
. "$PSScriptRoot/display-state.ps1"
$manager=Get-Process -Id ([LattideInspection]::Manager())
if($manager.ProcessName -ne 'lattide'){throw 'No active manager'}
$children=@(Get-CimInstance Win32_Process -Filter "Name='lattide.exe' AND ParentProcessId=$($manager.Id)" |
    Where-Object {$_.CommandLine -match '\s--guard\s*$' -and $_.ExecutablePath -eq $manager.Path})
if($children.Count -ne 1){throw 'Cannot identify the manager guard'}
$guard=Get-Process -Id $children[0].ProcessId
$null=$manager.Handle
$null=$guard.Handle
$clock=[Diagnostics.Stopwatch]::StartNew()
try{
    while(!$manager.HasExited -and !$guard.HasExited -and [LattideInspection]::Manager() -eq $manager.Id){
        $manager.Refresh()
        $guard.Refresh()
        $count=[LattideInspection]::Surfaces($manager.Id)
        $row=[ordered]@{Time=(Get-Date).ToString('o');Manager=$manager.Id;Guard=$guard.Id;Surfaces=$count}
        foreach($role in 'Manager','Guard'){
            $p=if($role -eq 'Manager'){$manager}else{$guard}
            $row["${role}PrivateBytes"]=$p.PrivateMemorySize64
            $row["${role}WorkingSet"]=$p.WorkingSet64
            $row["${role}Handles"]=$p.HandleCount
            $row["${role}Gdi"]=[LattideInspection]::GetGuiResources($p.Handle,0)
            $row["${role}User"]=[LattideInspection]::GetGuiResources($p.Handle,1)
            $row["${role}CpuMs"]=[long]$p.TotalProcessorTime.TotalMilliseconds
        }
        $row+=New-LattideDisplayFields
        try { Read-LattideDisplays $manager $Bin $row }
        catch { Write-Verbose "Display sample unavailable: $_" }
        $row['StableCount']=$row.LayoutReady -and $row.BarErrors -eq 0 -and
            $count -eq [LattideInspection]::Surfaces($manager.Id)
        [pscustomobject]$row
        $remaining=$Seconds*1000L-$clock.ElapsedMilliseconds
        if($remaining -le 0){break}
        if($manager.WaitForExit([int][Math]::Min($Interval*1000L,$remaining))){break}
    }
}finally{
    $guard.Dispose()
    $manager.Dispose()
}
