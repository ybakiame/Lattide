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
    $null=New-Event -SourceIdentifier "$source.display" -EventArguments @($null,[EventArgs]::Empty)
}
$rows=@(& "$PSScriptRoot/watch-resume.ps1" -Seconds 8)
if(($rows.Event -join ',') -ne 'Start,SessionLock,Suspend,Resume,SessionUnlock,DisplaySettingsChanged,Check,End'){throw "Unexpected events $($rows.Event)"}
$settled=$rows[6]
if(!$settled.LayoutReady -or $settled.Displays -lt 1 -or $settled.BarErrors -ne 0 -or
   $settled.PrimaryChanged -ne $false){throw 'Displays did not settle'}
if($settled.Workspace -notin 1..9 -or !$settled.QuitKeyPublished){throw 'Controller not ready'}
if(@(Get-EventSubscriber|Where-Object SourceIdentifier -like 'Lattide.*').Count){throw 'Leaked subscription'}
'PASS synthetic lock, suspend, resume, unlock, display change, settled snapshot and cleanup'
