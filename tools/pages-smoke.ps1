param([Parameter(Mandatory=$true)][string]$Bin)
$ErrorActionPreference="Stop"
$Bin=(Resolve-Path -LiteralPath $Bin).ProviderPath
. "$PSScriptRoot/test-windows.ps1"
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class EchoSample {
 [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
 [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr h,IntPtr dc);
 [DllImport("gdi32.dll")] static extern uint GetPixel(IntPtr dc,int x,int y);
 public static bool Active(IntPtr h,int x,int y) {
   var dc=GetDC(h);
   try {return GetPixel(dc,x,y)==0xC8B498;}
   finally {ReleaseDC(h,dc);}
 }
}
'@
function Wait-Layout([scriptblock]$test,[string]$name){
 $timer=[Diagnostics.Stopwatch]::StartNew()
 do{
    [Windows.Forms.Application]::DoEvents()
    if($timer.ElapsedMilliseconds -gt 6000){throw "Timeout $name. Bounds $($clients | ForEach-Object { $_.Bounds.ToString() })"}
    Start-Sleep -Milliseconds 12
 }until((& $test))
}
if([Demo]::FindWindow("Lattide.Bar","Lattide") -ne [IntPtr]::Zero){throw "Exit Lattide first"}
$old=$env:LATTIDE_CONFIG
$env:LATTIDE_CONFIG=Join-Path $env:TEMP ("lattide-"+[guid]::NewGuid()+".toml")
$clients=@()
$p=$null
try{
 $cfg="gap = 8","column_width = 50","page_columns = true","bar = true","bar_media = false","key_echo = true","[effects]","animation_ms = 0"
 $cfg | Set-Content -LiteralPath $env:LATTIDE_CONFIG -Encoding ASCII
 $p=Start-Process "$Bin\lattide.exe" -ArgumentList "run --pid $PID" -PassThru
 Wait-Layout { [Demo]::FindWindow("Lattide.Bar","Lattide") -ne [IntPtr]::Zero } "bar"
 $bar=[Demo]::FindWindow("Lattide.Bar","Lattide")
 $owner=[uint32]0
 $thread=[Demo]::GetWindowThreadProcessId($bar,[ref]$owner)
 if($owner -ne $p.Id){throw "wrong manager"}
 $bounds=Get-Rect $bar
 $h=$bounds.y2-$bounds.y
 $mid=[int](($bounds.x2-$bounds.x+6*$h)/2)
 $echo={ [EchoSample]::Active($bar,$mid,[int]($h/5)) }
 foreach($n in 1..4){
    $f=New-Object Windows.Forms.Form
    $clients+=$f
    $f.Text="Lattide Page $n"
    $f.Size=New-Object Drawing.Size(420,300)
    $f.StartPosition="Manual"
    $f.Location=New-Object Drawing.Point((150+80*$n),150)
    $f.Show()
    $f.Activate()
    Wait-Layout { [Demo]::GetForegroundWindow() -eq $f.Handle } "activation $n"
    Wait-Layout { $f.Height -gt 420 -and $f.Left -ge 0 } "tile $n"
 }
 $a,$b,$c,$d=$clients
 $first={ $a.Left -eq 8 -and $a.Right+8 -eq $b.Left -and $c.Right -lt 0 -and $d.Right -lt 0 }
 $second={ $c.Left -eq 8 -and $c.Right+8 -eq $d.Left -and $a.Right -lt 0 -and $b.Right -lt 0 }
 Wait-Layout $second "auto page 3+4"
 Send-Command 33
 Wait-Layout $first "page 1+2"
 Wait-Layout $echo "shortcut echo"
 Wait-Layout { !(& $echo) } "echo timeout"
 Send-Command 34
 Wait-Layout $second "page 3+4"
 Write-Output "PASS four windows, page navigation and timed bar echo"
 $a.WindowState="Minimized"
 Wait-Layout { $b.Left -eq 8 -and $b.Right+8 -eq $c.Left -or ($d.Left -eq 8 -and $c.Right -lt 0) } "minimize"
 $a.WindowState="Normal"
 $a.Activate()
 Wait-Layout { [Demo]::GetForegroundWindow() -eq $a.Handle -and (& $first) } "activated window and original page"
 Write-Output "PASS off-page minimize, native activation and original page"
 $left=$a.Bounds
 $right=$b.Bounds
 $adaptive=@('workspace_layouts = ["adaptive","scroll"]')+$cfg
 $adaptive | Set-Content -LiteralPath $env:LATTIDE_CONFIG -Encoding ASCII
 $three={ $a.Bounds -eq $left -and $b.Left -eq $right.Left -and $c.Left -eq $right.Left -and $b.Bottom+8 -eq $c.Top -and $c.Bottom -eq $right.Bottom -and $d.Right -lt 0 }
 Wait-Layout $three "smart fill left and right stack"
 Send-Command 34
 $screen=[Windows.Forms.Screen]::PrimaryScreen.WorkingArea
 Wait-Layout { $d.Left -eq 8 -and $d.Right -eq $screen.Right-8 -and $a.Right -lt 0 -and $b.Right -lt 0 -and $c.Right -lt 0 } "single column fills next page"
 Send-Command 33
 Wait-Layout $three "return to smart fill"
 (@('workspace_layouts = ["scroll"]')+$cfg) | Set-Content -LiteralPath $env:LATTIDE_CONFIG -Encoding ASCII
 Wait-Layout { $a.Bounds -eq $left -and $b.Bounds -eq $right -and ($c.Left -ge $screen.Right -or $c.Right -lt 0) } "original continuous columns"
 $cfg | Set-Content -LiteralPath $env:LATTIDE_CONFIG -Encoding ASCII
 Wait-Layout $first "inherit paging again"
 Write-Output "PASS per-workspace smart fill, single-column page, original widths and order"
 Send-Command 81
 Wait-Layout { $p.HasExited } "manager exit"
 if($p.ExitCode -ne 0){throw "exit"}
}finally{
 if($p -and !$p.HasExited){$p.Kill();$p.WaitForExit()}
 foreach($client in $clients){$client.Dispose()}
 Remove-Item -LiteralPath $env:LATTIDE_CONFIG -ErrorAction SilentlyContinue
 $env:LATTIDE_CONFIG=$old
}
