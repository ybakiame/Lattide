# Run from a foreground Windows PowerShell. No physical mouse or keyboard input.
param([Parameter(Mandatory=$true)][string]$Bin)
$ErrorActionPreference="Stop"
$Bin=(Resolve-Path -LiteralPath $Bin).ProviderPath
. "$PSScriptRoot/test-windows.ps1"
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class TabProbe {
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent,IntPtr after,string name,string title);
 [StructLayout(LayoutKind.Sequential)] public struct Point{public int X,Y;}
 [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point pt);
 public static bool Hittable(IntPtr h,int x,int y) {return WindowFromPoint(new Point{X=x,Y=y})==h;}
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool AllowSetForegroundWindow(uint pid);
 [DllImport("user32.dll")] static extern IntPtr SendMessageTimeout(IntPtr h,uint msg,IntPtr key,IntPtr point,uint flags,uint ms,out IntPtr result);
 public static void Mouse(IntPtr h,uint msg,int key,int x,int y) {
    IntPtr result;
    if(SendMessageTimeout(h,msg,(IntPtr)key,(IntPtr)((y<<16)|(x&65535)),2,2000,out result)==IntPtr.Zero)
       throw new Exception("Tab message timed out");
 }
}
'@

function Get-Controller {
    [TabProbe]::FindWindowEx([IntPtr](-3),[IntPtr]::Zero,"Lattide.Manager.1","")
}
function Get-Panels {
    $hwnd=[IntPtr]::Zero
    $items=while($true){
        $hwnd=[TabProbe]::FindWindowEx([IntPtr]::Zero,$hwnd,"Lattide.ColumnTabs.1",[NullString]::Value)
        if($hwnd -eq [IntPtr]::Zero){break}
        $owner=[uint32]0
        [void][Demo]::GetWindowThreadProcessId($hwnd,[ref]$owner)
        if($owner -ne $p.Id -or ![TabProbe]::IsWindowVisible($hwnd)){continue}
        $r=New-Object Demo+RECT
        if([Demo]::GetWindowRect($hwnd,[ref]$r)){
            [pscustomobject]@{Handle=$hwnd;Left=$r.x;Top=$r.y;Width=$r.x2-$r.x;Height=$r.y2-$r.y}
        }
    }
    $items | Sort-Object Left
}
function Wait-Tabs([scriptblock]$test,[string]$name) {
    $timer=[Diagnostics.Stopwatch]::StartNew()
    do {
        [Windows.Forms.Application]::DoEvents()
        if($timer.ElapsedMilliseconds -gt 6000) {
            $info=$clients | Where-Object { !$_.IsDisposed } | ForEach-Object {"$($_.Text) $($_.Bounds)"}
            throw "Timeout $name. Clients $info. Panels $(Get-Panels)"
        }
        Start-Sleep -Milliseconds 15
    } until((& $test))
}
function New-Client([string]$name) {
    $f=New-Object Windows.Forms.Form
    $clients.Add($f)
    $f.Text="Lattide $name"
    $f.StartPosition="Manual"
    $f.Location=New-Object Drawing.Point((80+60*$clients.Count),120)
    $f.Size=New-Object Drawing.Size(420,300)
    $f.Show()
    $f.Activate()
    Wait-Tabs { [Demo]::GetForegroundWindow() -eq $f.Handle -and $f.Left -ge 0 -and $f.Height -gt 420 } "tile $name"
    return $f
}
function Set-Mode([string]$mode,[string]$material) {
    @"
gap = 8
column_width = 33
bar = false
[effects]
animation_ms = 0
[[rules]]
exe = "$exe"
title = "Grouped"
placement = "tab"
[tabs]
mode = "$mode"
height = 30
gap = 4
hide_single = true
backdrop = "$material"
"@ | Set-Content -LiteralPath $env:LATTIDE_CONFIG -Encoding ASCII
}
function Test-Panel($panel,$client,[string]$mode) {
    $scale=[TabProbe]::GetDpiForWindow($panel.Handle)/96.0
    if($mode -eq 'indicator'){
        return ($panel.Top -eq $client.Top -and $panel.Height -eq $client.Height -and
            [Math]::Abs($panel.Width-8*$scale) -le 1 -and
            [Math]::Abs($client.Left-$panel.Left-$panel.Width-4*$scale) -le 1)
    }
    $height=if($mode -eq 'stacked'){60}else{30}
    return ($panel.Left -eq $client.Left -and $panel.Width -eq $client.Width -and
        [Math]::Abs($panel.Height-$height*$scale) -le 1 -and
        [Math]::Abs($client.Top-$panel.Top-$panel.Height-4*$scale) -le 1)
}
function Wait-Panels($left,$right,[string]$mode) {
    Wait-Tabs {
        $panels=@(Get-Panels)
        $panels.Count -eq 2 -and (Test-Panel $panels[0] $left $mode) -and (Test-Panel $panels[1] $right $mode)
    } "two $mode panels"
}
function Invoke-Tab([int]$column,[int]$slot,[string]$action='click',[switch]$Vertical) {
    $panel=@(Get-Panels)[$column]
    if(!$panel){throw "Missing panel $column"}
    $x=[int]($panel.Width/2)
    $y=[int]($panel.Height/2)
    if($Vertical){$y=[int]($panel.Height*(1+2*$slot)/4)}
    else{$x=[int]($panel.Width*(1+2*$slot)/4)}
    $hwnd=$panel.Handle
    [void][TabProbe]::AllowSetForegroundWindow($p.Id)
    if($action -eq 'close'){
        [TabProbe]::Mouse($hwnd,0x207,16,$x,$y)
        [TabProbe]::Mouse($hwnd,0x208,0,$x,$y)
        return
    }
    [TabProbe]::Mouse($hwnd,0x201,1,$x,$y)
    if($action -eq 'reorder'){$x=$panel.Width-$x}
    if($action -eq 'detach'){$y=$panel.Height+80}
    if($action -ne 'click'){[TabProbe]::Mouse($hwnd,0x200,1,$x,$y)}
    [TabProbe]::Mouse($hwnd,0x202,0,$x,$y)
}
function Get-Layout {
    $start=New-Object Diagnostics.ProcessStartInfo
    $start.FileName="$Bin\lattidectl.exe"
    $start.Arguments="watch --once"
    $start.UseShellExecute=$false
    $start.RedirectStandardOutput=$true
    $probe=[Diagnostics.Process]::Start($start)
    $result=$probe.StandardOutput.ReadToEndAsync()
    try {
        Wait-Tabs { $probe.HasExited } "layout snapshot"
        if($probe.ExitCode -ne 0){throw "Layout snapshot failed"}
        $result.Result | ConvertFrom-Json
    } finally {
        if(!$probe.HasExited){$probe.Kill();$probe.WaitForExit()}
        $probe.Dispose()
    }
}
if((Get-Controller) -ne [IntPtr]::Zero){throw "Exit the running Lattide instance first."}
$clients=New-Object 'System.Collections.Generic.List[System.Windows.Forms.Form]'
$oldConfig=$env:LATTIDE_CONFIG
$env:LATTIDE_CONFIG=Join-Path $env:TEMP ("lattide-"+[guid]::NewGuid()+".toml")
$exe=[IO.Path]::GetFileName([Diagnostics.Process]::GetCurrentProcess().MainModule.FileName)
$p=$null
try {
    Set-Mode tabbed off
    $p=Start-Process "$Bin\lattide.exe" -ArgumentList "run --pid $PID" -PassThru
    Wait-Tabs { (Get-Controller) -ne [IntPtr]::Zero } "controller"
    $owner=[uint32]0
    $thread=[Demo]::GetWindowThreadProcessId((Get-Controller),[ref]$owner)
    if($owner -ne $p.Id){throw "Wrong manager"}
    $a=New-Client "A"
    $origin=$a.Bounds
    $b=New-Client "Grouped B"
    $c=New-Client "C"
    $d=New-Client "Grouped D"
    Wait-Panels $b $d tabbed
    if([Demo]::FindWindow("Lattide.Bar","Lattide") -ne [IntPtr]::Zero){throw "Global bar visible"}
    Wait-Tabs {
        $panels=@(Get-Panels)
        @($panels | Where-Object {[TabProbe]::Hittable($_.Handle,($_.Left+($_.Width/2)),($_.Top+($_.Height/2)))}).Count -eq 2
    } "both layered surfaces receive pointer input"
    Invoke-Tab 0 0
    Wait-Tabs { $b.Right -lt 0 -and $a.Left -ge 0 -and $d.Left -ge 0 -and [Demo]::GetForegroundWindow() -eq $a.Handle } "select A"
    Write-Output "PASS two independent tabbed columns with the global bar off"

    $panel=@(Get-Panels)[0]
    [TabProbe]::Mouse($panel.Handle,0x20a,(120 -shl 16),0,0)
    Wait-Tabs { $a.Right -lt 0 -and $b.Left -ge 0 } "wheel to B"
    Invoke-Tab 0 0
    Wait-Tabs { $b.Right -lt 0 -and $a.Left -ge 0 } "return to A"
    Send-Command 77
    Wait-Tabs { @(Get-Panels).Count -eq 0 -and $a.Width -gt 2*$origin.Width } "expand without tabs"
    Send-Command 77
    Wait-Panels $a $d tabbed
    Write-Output "PASS pointer hit targets, wheel and expand/restore"

    Set-Mode stacked acrylic
    Wait-Panels $a $d stacked
    Invoke-Tab 1 0 -Vertical
    Wait-Tabs { $c.Left -ge 0 -and $d.Right -lt 0 } "stacked selection"
    Set-Mode indicator mica
    Wait-Panels $a $c indicator
    Invoke-Tab 1 1 -Vertical
    Wait-Tabs { $d.Left -ge 0 -and $c.Right -lt 0 } "indicator selection"
    Set-Mode hidden off
    Wait-Tabs { @(Get-Panels).Count -eq 0 -and $a.Bounds -eq $origin -and $d.Top -eq $origin.Top } "release tab space"
    Set-Mode tabbed off
    Wait-Panels $a $d tabbed
    Write-Output "PASS stacked, indicator and hidden modes, material configuration reload"

    Invoke-Tab 0 1 reorder
    Wait-Tabs { $a.Right -lt 0 -and [Demo]::GetForegroundWindow() -eq $b.Handle } "reorder B before A"
    $layout=Get-Layout
    $rows=@($layout.windows | Where-Object {$_.column -eq 1} | Sort-Object row)
    if($rows.Count -ne 2 -or $rows[0].id -ne $b.Handle.ToInt64() -or !$rows[0].selected -or $rows[1].id -ne $a.Handle.ToInt64()){throw "Overview order after drag"}
    Invoke-Tab 0 1
    Wait-Tabs { $a.Left -ge 0 -and $b.Right -lt 0 } "new position of A"
    Invoke-Tab 0 0 detach
    Wait-Tabs {
        $a.Right+8 -eq $b.Left -and $b.Right+8 -eq $d.Left -and $a.Top -eq $origin.Top -and $b.Top -eq $origin.Top -and
        @(Get-Panels).Count -eq 1 -and [Demo]::GetForegroundWindow() -eq $b.Handle
    } "detach B to its own column"
    $layout=Get-Layout
    $entry=$layout.windows | Where-Object {$_.id -eq $b.Handle.ToInt64()}
    if($entry.column -ne 2 -or $entry.tabbed -or !$entry.active){throw "Overview detached window"}
    Write-Output "PASS tab drag, detach, hide single tab and Overview layout synchronization"

    Invoke-Tab 0 0 close
    Wait-Tabs { $c.IsDisposed -and !$d.IsDisposed -and $d.Top -eq $origin.Top -and @(Get-Panels).Count -eq 0 } "middle click closes only C"
    Send-Command 81
    Wait-Tabs { $p.HasExited -and @($clients | Where-Object { !$_.IsDisposed -and ($_.Width -ne 420 -or $_.Height -ne 300) }).Count -eq 0 } "restore"
    if($p.ExitCode -ne 0){throw "Manager exit"}
    Write-Output "PASS middle-click close and clean exit"
} finally {
    if($p -and !$p.HasExited){$p.Kill();$p.WaitForExit()}
    foreach($client in $clients){$client.Dispose()}
    Remove-Item -LiteralPath $env:LATTIDE_CONFIG -ErrorAction SilentlyContinue
    $env:LATTIDE_CONFIG=$oldConfig
}
