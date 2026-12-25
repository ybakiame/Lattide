# Requires the desktop manager. Events exist only in this PowerShell queue.
$ErrorActionPreference='Stop'
$script:injected=$false
function Wait-Event([int]$Timeout){
    if($script:injected){return Microsoft.PowerShell.Utility\Wait-Event -Timeout $Timeout}
    $script:injected=$true
    foreach($name in 'SessionLock','Suspend','Resume','SessionUnlock'){
        if($name.StartsWith('Session')){
            $argsObject=New-Object Microsoft.Win32.SessionSwitchEventArgs $name
            $id="$source.session"
        }else{
            $argsObject=New-Object Microsoft.Win32.PowerModeChangedEventArgs $name
            $id="$source.power"
        }
        $null=New-Event -SourceIdentifier $id -EventArguments @($null,$argsObject)
    }
}
$rows=@(& "$PSScriptRoot/watch-resume.ps1" -Seconds 8)
if(($rows.Event -join ',') -ne 'Start,SessionLock,Suspend,Resume,SessionUnlock,Check,End'){throw "Unexpected events $($rows.Event)"}
if($rows[5].Workspace -notin 1..9 -or !$rows[5].QuitKeyPublished){throw 'Controller not ready'}
if(@(Get-EventSubscriber|Where-Object SourceIdentifier -like 'Lattide.*').Count){throw 'Leaked subscription'}
'PASS synthetic lock, suspend, resume, unlock, settled snapshot and cleanup'
