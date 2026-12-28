param([Parameter(Mandatory=$true)][string]$Bin)
$ErrorActionPreference="Stop"
$Bin=(Resolve-Path -LiteralPath $Bin).ProviderPath
. "$PSScriptRoot/test-windows.ps1"
if([Demo]::FindWindow("Lattide.Bar","Lattide") -ne [IntPtr]::Zero){throw "Exit the running Lattide instance first."}
$previous=$env:LATTIDE_CONFIG
$env:LATTIDE_CONFIG=Join-Path $env:TEMP ("lattide-"+[guid]::NewGuid()+".toml")
$p=Start-Process "$Bin\lattide.exe" -ArgumentList "demo" -PassThru -NoNewWindow
$handle=$p.Handle
try{
 Wait-Condition { [Demo]::FindWindow("Lattide.Bar","Lattide") -ne [IntPtr]::Zero } "bar"
 $bar=[Demo]::FindWindow("Lattide.Bar","Lattide")
 $owner=[uint32]0
 $thread=[Demo]::GetWindowThreadProcessId($bar,[ref]$owner)
 if($owner -ne $p.Id){throw "wrong owner"}
 $third=[Demo]::FindWindow("Lattide.NativeTest","Lattide Demo $([char]0xb7) 3")
 $first=[Demo]::FindWindow("Lattide.NativeTest","Lattide Demo $([char]0xb7) 1")
 Send-Command 76
 Send-Command 76
 Wait-Condition { (Get-Rect $first).x2 -lt 0 -and (Get-Rect $third).x -gt 100 } "scroll"
 $config=[IO.File]::ReadAllText($env:LATTIDE_CONFIG)
 [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$config.Replace('gap = 10','gap = 36'))
 $top=(Get-Rect $bar).y2
 Wait-Condition { (Get-Rect $third).y -eq ($top+36) } "config"
 [IO.File]::WriteAllText($env:LATTIDE_CONFIG,"gap = -55")
 Start-Sleep -Milliseconds 650
 if((Get-Rect $third).y -ne ($top+36)){throw "invalid reload"}
 [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$config)
 Wait-Condition { (Get-Rect $third).y -eq ($top+10) } "reload"
 Send-Command 50
 Wait-Condition { (Get-Rect $third).x2 -lt 0 } "workspace 2"
 Send-Command 49
 Wait-Condition { (Get-Rect $third).x -gt 100 } "workspace 1"
 Send-Command 81
 if(!$p.WaitForExit(5000) -or $p.ExitCode -ne 0){throw "quit $($p.ExitCode)"}
 if([Demo]::FindWindow("Lattide.Bar","Lattide") -ne [IntPtr]::Zero){throw "bar leak"}
 Write-Output "PASS demo, hotkey dispatch, valid/invalid reload, workspaces, shutdown"
}finally{
 if(!$p.HasExited){$p.Kill();$p.WaitForExit()}
 Remove-Item -LiteralPath $env:LATTIDE_CONFIG -ErrorAction SilentlyContinue
 $env:LATTIDE_CONFIG=$previous
}
