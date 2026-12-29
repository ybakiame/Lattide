param([Parameter(Mandatory=$true)][string]$Bin)
$ErrorActionPreference="Stop"
$Bin=(Resolve-Path -LiteralPath $Bin).ProviderPath
. "$PSScriptRoot\test-windows.ps1"
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class LattideBarProbe {
 [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr hwnd);
 [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr hwnd,IntPtr dc);
 [DllImport("gdi32.dll")] static extern uint GetPixel(IntPtr dc,int x,int y);
 public static uint Read(IntPtr h) {return Read(h,2,2);}
 public static uint Read(IntPtr h,int x,int y) {
  IntPtr dc=GetDC(h);
  try { return GetPixel(dc,x,y); } finally { ReleaseDC(h,dc); }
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
 foreach($name in 'teal','graphite','teal'){
  [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$cfg.Replace('"sea-salt"',('"'+$name+'"')))
  $expected=if($name -eq 'teal'){0x1a1b13}else{0x1d1819}
  Wait-Condition { [LattideBarProbe]::Read($bar) -eq $expected } "bar $name"
  if(($rect -ne (Get-Rect $first | ConvertTo-Json)) -or ($before -ne (& $ctl watch --once))){throw "unexpected layout change"}
  Write-Output "PASS $name bar colour, geometry and layout"
 }
 $custom=$cfg+"`n[theme_colors]`n"+'background = "#501010"'+"`n"+'accent = "#FABC20"'+"`n"
 [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$custom)
 Wait-Condition { [LattideBarProbe]::Read($bar) -notin @(0x1d1914,0x1a1b13,0x1d1819,0xffffffff) } "custom surface"
 $surface=[LattideBarProbe]::Read($bar)
 if(($rect -ne (Get-Rect $first | ConvertTo-Json)) -or ($before -ne (& $ctl watch --once))){throw "custom theme changed layout"}
 [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$custom.Replace('#501010','bad'))
 Wait-Condition { (& $ctl status|ConvertFrom-Json).warning } 'invalid theme seed'
 if([LattideBarProbe]::Read($bar) -ne $surface){throw 'invalid seed changed bar'}
 [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$cfg)
 Wait-Condition { !(& $ctl status|ConvertFrom-Json).warning -and [LattideBarProbe]::Read($bar) -eq 0x1d1914 } 'restore preset'
 Write-Output 'PASS custom colors, unchanged layout and invalid theme fallback'
 $bounds=Get-Rect $bar
 $mid=[int](($bounds.x2-$bounds.x)/2)
 $clock=$cfg.Replace('widgets_middle = ["title"]','widgets_middle = ["clock"]').Replace('widgets = ["media", "center", "clock"]','widgets = ["title", "center"]')
 $clock+="`n[widget_styles.clock]`n"+'background = "#456789"'+"`ngap = 6`nradius = 10`n"
 [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$clock)
 Wait-Condition { [LattideBarProbe]::Read($bar,$mid,5) -eq 0x896745 } "styled clock in center"
 [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$clock.Replace('widgets = ["title", "center"]','widgets = ["clock", "center"]'))
 Wait-Condition { (& $ctl status|ConvertFrom-Json).warning } 'reject duplicate'
 if([LattideBarProbe]::Read($bar,$mid,5) -ne 0x896745){throw "lost last valid layout"}
 [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$cfg)
 Wait-Condition { !(& $ctl status|ConvertFrom-Json).warning -and [LattideBarProbe]::Read($bar,$mid,5) -eq 0x1d1914 } 'restore widget'
 if($rect -ne (Get-Rect $first | ConvertTo-Json)){throw 'Widget edits moved window'}
 Write-Output 'PASS three zones, style, invalid duplicate and hot reload'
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
