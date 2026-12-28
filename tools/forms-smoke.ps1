param([Parameter(Mandatory=$true)][string]$Bin)
$ErrorActionPreference="Stop"
$Bin=(Resolve-Path -LiteralPath $Bin).ProviderPath
. "$PSScriptRoot/test-windows.ps1"
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class FloatingBarTest {
 [DllImport("user32.dll")]public static extern IntPtr WindowFromPoint(long point);
 public static bool Hit(IntPtr expected,int x,int y){
    return WindowFromPoint(((long)y<<32)|(uint)x)==expected;
 }
}
'@
function New-Client([int]$offset){
 $f=New-Object Windows.Forms.Form
 $f.StartPosition="Manual"
 $f.Location=New-Object Drawing.Point((150+$offset),150)
 $f.Size=New-Object Drawing.Size(420,300)
 $f.Text="Lattide WinForms $offset"
 $f.Show()
 return $f
}
function Wait-Forms([scriptblock]$test,[string]$name){
 $timer=[Diagnostics.Stopwatch]::StartNew()
 do{
   [Windows.Forms.Application]::DoEvents()
   if($timer.Elapsed.TotalSeconds -gt 6){throw "Timeout $name a=$($a.Bounds) b=$($b.Bounds) fg=$([Demo]::GetForegroundWindow())"}
   Start-Sleep -Milliseconds 12
 }until((& $test))
}
if([Demo]::FindWindow("Lattide.Bar","Lattide") -ne [IntPtr]::Zero){throw "Exit the running Lattide instance first."}
function Simulate-Drag($form,[int]$dx,[int]$dw,[bool]$locked=$false,[int]$dh=0){
 $before=$form.Bounds
 $h=$form.Handle
 [Demo]::NotifyWinEvent(10,$h,0,0)
 $timerDrag=[Diagnostics.Stopwatch]::StartNew()
 Wait-Forms { $timerDrag.ElapsedMilliseconds -gt 140 } "move start"
 $form.SetBounds(($form.Left+$dx),$form.Top,($form.Width+$dw),($form.Height+$dh))
 $requested=$form.Bounds
 Wait-Forms { $timerDrag.ElapsedMilliseconds -gt 780 } "hold"
 if($form.Bounds -ne $requested){throw "snapped during drag $requested -> $($form.Bounds)"}
 [Demo]::NotifyWinEvent(11,$h,0,0)
 Wait-Forms { $timerDrag.ElapsedMilliseconds -gt 1300 } "release"
 if($locked){$requested=$before}
 if($form.Bounds -ne $requested){throw "unexpected geometry after drag $requested -> $($form.Bounds)"}
}
$previous=$env:LATTIDE_CONFIG
$env:LATTIDE_CONFIG=Join-Path $env:TEMP ("lattide-"+[guid]::NewGuid()+".toml")
$a=New-Client 0
$b=$null
$p=$null
try{
 $gap=6
 "gap = $gap","column_width = 50","bar = true","[effects]","corner_radius = 19" | Set-Content -LiteralPath $env:LATTIDE_CONFIG -Encoding ASCII
 $original=$a.Bounds
 $p=Start-Process "$Bin\lattide.exe" -ArgumentList "run --pid $PID" -PassThru -NoNewWindow
 $handle=$p.Handle
 Wait-Forms { $a.Height -gt 420 -and $a.Left -lt 40 } "existing client"
 $bar=[Demo]::FindWindow("Lattide.Bar","Lattide")
 $owner=[uint32]0
 $thread=[Demo]::GetWindowThreadProcessId($bar,[ref]$owner)
 if($owner -ne $p.Id){throw "wrong owner"}
 $screen=[Windows.Forms.Screen]::PrimaryScreen.WorkingArea
 Wait-Forms { $a.Left -eq $gap -and $a.Width -gt 0.45*$screen.Width } "initial size"
 $initialBar=Get-Rect $bar
 $plain=Get-Content -Raw -LiteralPath $env:LATTIDE_CONFIG
 $floating=$plain.Replace('bar = true',"bar = true`nbar_floating = true`nbar_margin = 12`nbar_radius = 18")
 Set-Content -LiteralPath $env:LATTIDE_CONFIG -Value $floating -Encoding ASCII
 Wait-Forms {
    $h=[Demo]::FindWindow("Lattide.Bar","Lattide")
    if($h -eq [IntPtr]::Zero){return $false}
    $r=Get-Rect $h
    $r.x -eq $screen.Left+12 -and $r.y -eq $screen.Top+12 -and $r.x2 -eq $screen.Right-12 -and $a.Top -eq $r.y2+$gap
 } "floating bar margin"
 $bar=[Demo]::FindWindow("Lattide.Bar","Lattide")
 $bounds=Get-Rect $bar
 Wait-Forms { [FloatingBarTest]::Hit($bar,($bounds.x+32),($bounds.y+12)) -and ![FloatingBarTest]::Hit($bar,$bounds.x,$bounds.y) } "floating rounded hit zone"
 Write-Output "PASS floating bar hot reload, insets, transparent corner and gap"
 Send-Command 332
 Wait-Forms { $a.Right -eq $screen.Right-$gap } "align right"
 Send-Command 328
 Wait-Forms { $a.Left -eq $gap } "align left"
 Simulate-Drag $a 0 -90 $true
 Simulate-Drag $a 90 -90 $true
 $unlocked=$floating.Replace('bar = true',"bar = true`nlock_tiled_size = false")
 Set-Content -LiteralPath $env:LATTIDE_CONFIG -Value $unlocked -Encoding ASCII
 Start-Sleep -Milliseconds 500
 Simulate-Drag $a 0 -90
 Set-Content -LiteralPath $env:LATTIDE_CONFIG -Value $floating -Encoding ASCII
 Start-Sleep -Milliseconds 500
 Write-Output "PASS locked edges restore and unlocked column resize"
 $sized=$a.Bounds
 $barBounds=Get-Rect $bar
 $expanded=New-Object Drawing.Rectangle(($screen.Left+$gap),($barBounds.y2+$gap),($screen.Width-2*$gap),($screen.Bottom-$barBounds.y2-2*$gap))
 Send-Command 77
 Wait-Forms { $a.Bounds -eq $expanded } "expand"
 Simulate-Drag $a 0 -80 $true
 Send-Command 77
 Wait-Forms { $a.Bounds -eq $sized } "unexpand"
 Write-Output "PASS gap=$gap right/left, tiled resize hold and maximize toggle"
 $b=New-Client 80
 $originalB=$b.Bounds
 Wait-Forms { $a.Right+$gap -eq $b.Left -and $a.Height -eq $b.Height } "new client"
 Send-Command 72
 Send-Command 44
 Wait-Forms { $a.Bottom+$gap -eq $b.Top -and $a.Left -eq $b.Left } "stack"
 $other=$b.Bounds
 Simulate-Drag $a 0 0 $true -60
 if($b.Bounds -ne $other){throw "Stack sibling changed after locked drag"}
 Write-Output "PASS locked stack height and sibling position"
 # Remove every row in a stack, then restore the first removed window first.
 $a.WindowState="Minimized"
 Wait-Forms { $b.Height -gt 0.8*[Windows.Forms.Screen]::PrimaryScreen.WorkingArea.Height } "first row suspended"
 $b.WindowState="Minimized"
 $settle=[Diagnostics.Stopwatch]::StartNew()
 Wait-Forms { $settle.ElapsedMilliseconds -gt 350 } "all rows suspended"
 $a.WindowState="Normal"
 Wait-Forms { $a.Height -gt 0.8*[Windows.Forms.Screen]::PrimaryScreen.WorkingArea.Height } "first row restored"
 $b.WindowState="Normal"
 Wait-Forms { $a.Bottom+$gap -eq $b.Top -and $a.Left -eq $b.Left } "whole stack restored"
 Write-Output "PASS whole stack minimize and restore in original order"
 $c=New-Client 160
 Wait-Forms { $c.Height -gt 420 } "third client"
 Send-Command 306
 Wait-Forms { $a.Right -lt 0 -and $c.Left -ge 0 } "move to second workspace"
 Send-Command 49
 Wait-Forms { $c.Right -lt 0 -and $a.Left -eq $gap } "back to first workspace"
 $b.WindowState="Minimized"
 Wait-Forms { $a.Height -gt 1.5*$b.RestoreBounds.Height } "minimize reflow"
 $b.WindowState="Normal"
 Wait-Forms { $a.Bottom+$gap -eq $b.Top -and $a.Left -eq $b.Left } "minimize restore"
 $b.WindowState="Maximized"
 Wait-Forms { $a.Height -gt 1.5*$b.RestoreBounds.Height } "maximize reflow"
 $b.WindowState="Normal"
 Wait-Forms { $a.Bottom+$gap -eq $b.Top -and $a.Left -eq $b.Left } "maximize restore"
 $b.Activate()
 Wait-Forms { [Demo]::GetForegroundWindow() -eq $b.Handle } "activate"
 Send-Command 32
 Wait-Forms { $b.Bounds -eq $originalB } "float"
 Send-Command 77
 Wait-Forms { $b.Bounds -eq $expanded } "floating expand"
 Send-Command 77
 Wait-Forms { $b.Bounds -eq $originalB } "floating restore"
 Simulate-Drag $b 50 30
 Write-Output "PASS floating drag and resize hold"
 $b.Left=250
 $b.Top=230
 $floated=$b.Bounds
 Send-Command 50
 Wait-Forms { $a.Right -lt 0 -and $b.Right -lt 0 } "hide floating"
 Send-Command 49
 Wait-Forms { $b.Bounds -eq $floated } "return floating"
 $settle=[Diagnostics.Stopwatch]::StartNew()
 Wait-Forms { $settle.ElapsedMilliseconds -gt 450 } "settle"
 $b.Activate()
 Wait-Forms { [Demo]::GetForegroundWindow() -eq $b.Handle } "activate floating"
 Send-Command 32
 Wait-Forms { $a.Bottom+$gap -eq $b.Top -and $a.Left -eq $b.Left } "float restore"
 $b.Dispose()
 Wait-Forms { $a.Height -gt 0.8*[Windows.Forms.Screen]::PrimaryScreen.WorkingArea.Height } "close"
 Set-Content -LiteralPath $env:LATTIDE_CONFIG -Value $plain -Encoding ASCII
 Wait-Forms { $a.Top -eq $initialBar.y2+$gap } "restore docked bar"
 $b=New-Client 80
 Wait-Forms { $a.Bottom+$gap -eq $b.Top -and $a.Left -eq $b.Left } "recreated HWND"
 $b.Activate()
 $b.FormBorderStyle="None"
 $b.Bounds=[Windows.Forms.Screen]::PrimaryScreen.Bounds
 Wait-Forms { [Demo]::FindWindow("Lattide.Bar","Lattide") -eq [IntPtr]::Zero -and $b.Bounds -eq [Windows.Forms.Screen]::PrimaryScreen.Bounds } "borderless fullscreen"
 $b.FormBorderStyle="Sizable"
 $b.Bounds=$originalB
 Wait-Forms { $a.Bottom+$gap -eq $b.Top -and $a.Left -eq $b.Left -and [Demo]::FindWindow("Lattide.Bar","Lattide") -ne [IntPtr]::Zero } "fullscreen return"
 Write-Output "PASS minimize, maximize, float, workspace, HWND rebuild and borderless fullscreen"
 Send-Command 81
 Wait-Forms { $p.HasExited -and $a.Bounds -eq $original -and $b.Bounds -eq $originalB } "restore"
 if($p.ExitCode -ne 0){throw "exit"}
 Write-Output "PASS WinForms PID scope, discovery, late join, stack, restore"
}finally{
 if($p -and !$p.HasExited){$p.Kill();$p.WaitForExit()}
 $a.Dispose()
 if($b){$b.Dispose()}
 if($c){$c.Dispose()}
 Remove-Item -LiteralPath $env:LATTIDE_CONFIG -ErrorAction SilentlyContinue
 $env:LATTIDE_CONFIG=$previous
}
