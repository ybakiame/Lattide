param([Parameter(Mandatory=$true)][string]$Bin)
$ErrorActionPreference="Stop"
$Bin=(Resolve-Path $Bin).Path
. "$PSScriptRoot\test-windows.ps1"
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class LattideBarProbe {
 [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr hwnd);
 [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr hwnd,IntPtr dc);
 [DllImport("gdi32.dll")] static extern uint GetPixel(IntPtr dc,int x,int y);
 public static uint Read(IntPtr h) {
  IntPtr dc=GetDC(h);
  try { return GetPixel(dc,2,2); } finally { ReleaseDC(h,dc); }
 }
}
'@
if(Get-Process -Name lattide -ErrorAction SilentlyContinue){throw 'Exit Lattide first'}
$previous=$env:LATTIDE_CONFIG
$env:LATTIDE_CONFIG=Join-Path $env:TEMP ("lattide-"+[guid]::NewGuid()+".toml")
$owner=[uint32]0
$ctl="$Bin\lattidectl.exe"
$p=$null
try {
 $p=Start-Process "$Bin\lattide.exe" -ArgumentList demo -PassThru
 Wait-Condition { [Demo]::FindWindow("Lattide.Bar","Lattide") -ne [IntPtr]::Zero } "bar"
 $bar=[Demo]::FindWindow("Lattide.Bar","Lattide")
 [void][Demo]::GetWindowThreadProcessId($bar,[ref]$owner)
 if($owner -ne $p.Id){throw 'Owner mismatch'}
 $cfg=[IO.File]::ReadAllText($env:LATTIDE_CONFIG)
 Start-Sleep -Milliseconds 800
 $before=& $ctl watch --once
 if(($before |ConvertFrom-Json).windows.Count -ne 3){throw 'windows missing'}
 $first=[Demo]::FindWindow("Lattide.NativeTest","Lattide Demo $([char]0xb7) 1")
 $rect=Get-Rect $first | ConvertTo-Json
 foreach($name in 'minamo','yunagi','minamo'){
  [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$cfg.Replace('"minamo"',('"'+$name+'"')))
  $expected=if($name -eq 'minamo'){0x221b16}else{0x171110}
  Wait-Condition { [LattideBarProbe]::Read($bar) -eq $expected } "bar $name"
  if(($rect -ne (Get-Rect $first | ConvertTo-Json)) -or ($before -ne (& $ctl watch --once))){throw "unexpected layout change"}
  Write-Output "PASS $name bar colour, geometry and layout"
 }
 & $ctl toggle-effects
 Wait-Condition { (& $ctl status|ConvertFrom-Json).paused } 'pause'
 & $ctl toggle-effects
 Wait-Condition { !(& $ctl status|ConvertFrom-Json).paused } 'resume'
 & $ctl width
 Wait-Condition { (& $ctl watch --once) -ne $before } 'width'
 Write-Output 'PASS toggle-effects and width'
}finally{
 if($p -and !$p.HasExited){
  if($owner -eq $p.Id){& $ctl quit}
  if(!$p.WaitForExit(5000)){$p.Kill();$p.WaitForExit()}
 }
 Remove-Item $env:LATTIDE_CONFIG -ErrorAction SilentlyContinue
 $env:LATTIDE_CONFIG=$previous
}
