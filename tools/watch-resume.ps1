# Run in a dedicated PowerShell 7 process alongside the desktop manager.
# Never trigger lock, sleep, input, activation or a workspace change.
param([ValidateRange(1,604800)][int]$Seconds=28800,
      [string]$Bin="$env:LOCALAPPDATA\Programs\Lattide")
$ErrorActionPreference='Stop'
$inspect=Join-Path $PSScriptRoot 'inspect-desktop.ps1'
. "$PSScriptRoot/display-state.ps1"
$previousPrimary=$null
$primaryRef=[ref]$previousPrimary
$ctrl=[LattideInspection]::FindWindowEx([IntPtr](-3),[IntPtr]::Zero,'Lattide.Manager.1','')
$manager=Get-Process -Id ([LattideInspection]::Owner($ctrl))
$null=$manager.Handle
$source="Lattide.$([guid]::NewGuid())"
$end=[datetime]::UtcNow.AddSeconds($Seconds)
function Read-LattideSnapshot([string]$kind,[datetime]$at){
    $row=[ordered]@{
        Time=$at.ToString('o'); Event=$kind; Manager=$manager.Id
        Workspace=$null; Warning=$null; QuitKeyPublished=$null
        Windows=$null; Onscreen=$null; Offscreen=$null; Cloaked=$null; Unknown=$null; Hung=$null
        LastHealthEvent=$null; LastHealthTime=$null; PrimaryChanged=$null
    }
    $row+=New-LattideDisplayFields
    if($kind -in 'Start','Sample','Check','End' -and !$manager.HasExited){
        try {
            if([LattideInspection]::Owner($ctrl) -ne $manager.Id){throw 'Controller changed'}
            $state=[LattideInspection]::GetProp($ctrl,'lattide.state.v1').ToInt32()
            $row.Workspace=$state -band 15
            $row.Warning=[bool]($state -band 32)
            $row.QuitKeyPublished=[LattideInspection]::GetProp($ctrl,'lattide.key.81') -ne [IntPtr]::Zero
            Read-LattideDisplays $manager $Bin $row $primaryRef
            $windows=@(& $inspect 3>&1)
            if(@($windows|Where-Object {$_ -is [System.Management.Automation.WarningRecord] -and $_.Message -ne 'Effects paused'}).Count){throw 'Incomplete inspection'}
            $windows=@($windows|Where-Object {$_ -isnot [System.Management.Automation.WarningRecord]})
            $row.Windows=$windows.Count
            $row.Onscreen=@($windows|Where-Object Mode -eq 'Onscreen').Count
            $row.Offscreen=@($windows|Where-Object Mode -eq 'Offscreen').Count
            $row.Cloaked=@($windows|Where-Object Mode -eq 'Cloaked').Count
            $row.Unknown=@($windows|Where-Object Mode -eq 'Unknown').Count
            $row.Hung=@($windows|Where-Object Hung).Count
            $sample=(Get-Content "$env:LOCALAPPDATA\Lattide\health.csv" -Tail 1) -split ','
            if($sample.Count -eq 10 -and $sample[1] -eq [string]$manager.Id){
                $row.LastHealthEvent=$sample[3]
                $row.LastHealthTime=[DateTimeOffset]::FromUnixTimeSeconds([long]$sample[0]).LocalDateTime.ToString('o')
            }
        }catch{$row.Event="Inconclusive-$kind"}
    }
    [pscustomobject]$row
}
try {
    Register-ObjectEvent ([Microsoft.Win32.SystemEvents]) SessionSwitch -SourceIdentifier "$source.session"
    Register-ObjectEvent ([Microsoft.Win32.SystemEvents]) PowerModeChanged -SourceIdentifier "$source.power"
    Register-ObjectEvent ([Microsoft.Win32.SystemEvents]) DisplaySettingsChanged -SourceIdentifier "$source.display"
    Register-ObjectEvent $manager Exited -SourceIdentifier "$source.exit"
    $manager.EnableRaisingEvents=$true
    Read-LattideSnapshot Start (Get-Date)
    $check=$null
    $next=[datetime]::UtcNow.AddMinutes(5)
    while(!$manager.HasExited -and [datetime]::UtcNow -lt $end){
        $until=if($next -lt $end){$next}else{$end}
        if($check -and $check -lt $end){$until=$check}
        $wait=[int][Math]::Max(1,[Math]::Ceiling(($until-[datetime]::UtcNow).TotalSeconds))
        $null=Wait-Event -Timeout $wait
        foreach($e in @(Get-Event -SourceIdentifier "$source.*" -ErrorAction SilentlyContinue)){
            Remove-Event -EventIdentifier $e.EventIdentifier
            $kind=if($e.SourceIdentifier -eq "$source.session"){[string]$e.SourceEventArgs.Reason}
                  elseif($e.SourceIdentifier -eq "$source.power"){[string]$e.SourceEventArgs.Mode}
                  elseif($e.SourceIdentifier -eq "$source.display"){'DisplaySettingsChanged'}
            if($kind -in 'SessionLock','SessionUnlock','Suspend','Resume','DisplaySettingsChanged'){
                Read-LattideSnapshot $kind $e.TimeGenerated
                $check=if($kind -in 'Resume','SessionUnlock','DisplaySettingsChanged'){[datetime]::UtcNow.AddSeconds(5)}
            }
        }
        if($check -and [datetime]::UtcNow -ge $check){
            Read-LattideSnapshot Check (Get-Date)
            $check=$null
            $next=[datetime]::UtcNow.AddMinutes(5)
        }elseif(!$check -and [datetime]::UtcNow -ge $next){
            Read-LattideSnapshot Sample (Get-Date)
            $next=[datetime]::UtcNow.AddMinutes(5)
        }
    }
    if($manager.HasExited){Read-LattideSnapshot ManagerExited (Get-Date)}
    else{Read-LattideSnapshot End (Get-Date)}
}finally{
    Get-EventSubscriber | Where-Object SourceIdentifier -like "$source.*" | Unregister-Event
    Get-Event | Where-Object SourceIdentifier -like "$source.*" | Remove-Event
    $manager.Dispose()
}
