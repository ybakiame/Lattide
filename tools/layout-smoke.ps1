# Run from a foreground Windows PowerShell. Only windows owned by this test are managed.
param([Parameter(Mandatory=$true)][string]$Bin)
$ErrorActionPreference="Stop"
$Bin=(Resolve-Path -LiteralPath $Bin).ProviderPath
. "$PSScriptRoot/test-windows.ps1"
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class LayoutProbe {
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent,IntPtr after,string name,string title);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr GetProp(IntPtr h,string name);
 [DllImport("user32.dll")] public static extern bool AllowSetForegroundWindow(uint pid);
}
'@
function Get-Controller {
    [LayoutProbe]::FindWindowEx([IntPtr](-3),[IntPtr]::Zero,"Lattide.Manager.1","")
}
function Get-Workspace {
    [LayoutProbe]::GetProp($ctrl,"lattide.state.v1").ToInt32() -band 15
}
function Wait-Layout([scriptblock]$test,[string]$name) {
    $timer=[Diagnostics.Stopwatch]::StartNew()
    do {
        [Windows.Forms.Application]::DoEvents()
        if($timer.ElapsedMilliseconds -gt 6000) {
            $info=$clients | ForEach-Object {"$($_.Text) $($_.Handle) $($_.Bounds)"}
            throw "Timeout $name. Workspace $(Get-Workspace), foreground $([Demo]::GetForegroundWindow()). $info"
        }
        Start-Sleep -Milliseconds 12
    } until((& $test))
}
function New-Client([string]$name) {
    $f=New-Object Windows.Forms.Form
    $clients.Add($f)
    $f.Text="Lattide Layout $name"
    $f.StartPosition="Manual"
    $f.Location=New-Object Drawing.Point((80+60*$clients.Count),120)
    $f.Size=New-Object Drawing.Size(420,300)
    $f.Show()
    $f.Activate()
    return $f
}
function Test-Centered($form,[int]$percent) {
    $width=[Math]::Floor(($screen.Width-$gap)*$percent/100)-$gap
    $left=$screen.Left+[Math]::Floor(($screen.Width-$width)/2)
    $form.Width -eq $width -and $form.Left -eq $left
}
function Invoke-Key([char]$key) {
    # Thread messages do not grant the foreground permission of a physical hotkey.
    [void][LayoutProbe]::AllowSetForegroundWindow($p.Id)
    Send-Command ([int]$key)
}
if((Get-Controller) -ne [IntPtr]::Zero){throw "Exit the running Lattide instance first."}
$clients=New-Object 'System.Collections.Generic.List[System.Windows.Forms.Form]'
$oldConfig=$env:LATTIDE_CONFIG
$env:LATTIDE_CONFIG=Join-Path $env:TEMP ("lattide-"+[guid]::NewGuid()+".toml")
$gap=8
$screen=[Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$exe=[IO.Path]::GetFileName([Diagnostics.Process]::GetCurrentProcess().MainModule.FileName)
$ctrl=[IntPtr]::Zero
$p=$null
try {
    @"
gap = $gap
column_width = 50
center_single = true
width_presets = [67, 35, 50]
bar = true
bar_media = false
[effects]
animation_ms = 0
[[rules]]
exe = "$exe"
title = "Routed"
workspace = 2
column_width = 67
focus_on_open = false
"@ | Set-Content -LiteralPath $env:LATTIDE_CONFIG -Encoding ASCII

    $p=Start-Process "$Bin\lattide.exe" -ArgumentList "run --pid $PID" -PassThru
    Wait-Layout { (Get-Controller) -ne [IntPtr]::Zero } "controller"
    $ctrl=Get-Controller
    $owner=[uint32]0
    $thread=[Demo]::GetWindowThreadProcessId($ctrl,[ref]$owner)
    if($owner -ne $p.Id){throw "Wrong manager"}
    foreach($letter in "B","U","F","T","O"){
        $code=[int][char]$letter
        $key=[LayoutProbe]::GetProp($ctrl,"lattide.key.$code").ToInt32()
        if($key -eq 0){throw "Unregistered action $letter"}
        Write-Output "Registered $letter $key"
    }
    $a=New-Client "A"
    Wait-Layout { [Demo]::GetForegroundWindow() -eq $a.Handle -and (Test-Centered $a 50) } "single column"
    $b=New-Client "B"
    Wait-Layout { $a.Right+$gap -eq $b.Left -and [Demo]::GetForegroundWindow() -eq $b.Handle } "second column"
    Invoke-Key 'U'
    Wait-Layout { [Demo]::GetForegroundWindow() -eq $a.Handle } "previous focus"
    Invoke-Key 'U'
    Wait-Layout { [Demo]::GetForegroundWindow() -eq $b.Handle } "toggle previous focus"
    Write-Output "PASS single column centering and focus history"

    Invoke-Key 'H'
    Wait-Layout { [Demo]::GetForegroundWindow() -eq $a.Handle } "left"
    Invoke-Key ','
    $stack={ $a.Bottom+$gap -eq $b.Top -and $a.Left -eq $b.Left -and (Test-Centered $a 50) }
    Wait-Layout $stack "stack"
    $first=$a.Bounds
    $second=$b.Bounds
    Invoke-Key 'T'
    Wait-Layout { $b.Right -lt 0 -and $a.Height -gt 1.5*$first.Height } "tab A"
    Invoke-Key 'J'
    Wait-Layout { $a.Right -lt 0 -and $b.Height -gt 1.5*$second.Height -and [Demo]::GetForegroundWindow() -eq $b.Handle } "tab B"
    Invoke-Key 'K'
    Wait-Layout { $b.Right -lt 0 -and [Demo]::GetForegroundWindow() -eq $a.Handle } "previous tab"
    Invoke-Key 'T'
    Wait-Layout { $a.Bounds -eq $first -and $b.Bounds -eq $second } "restore stack"
    # Bounds may be visible before the tab toggle finishes restoring focus.
    # Start the next client only after the manager has published the stack.
    Wait-Layout {
        $state=& "$Bin\lattidectl.exe" watch --once | ConvertFrom-Json
        $rows=@($state.windows | Where-Object { $_.rows -eq 2 -and !$_.tabbed })
        $rows.Count -eq 2 -and $rows[0].active -and $rows[0].id -eq $a.Handle.ToInt64()
    } "published stack and focus"
    Write-Output "PASS stack, tab selection and original heights"

    $c=New-Client "C"
    Wait-Layout { $a.Right+$gap -eq $c.Left -and [Demo]::GetForegroundWindow() -eq $c.Handle } "third window"
    Invoke-Key ' '
    Wait-Layout { $c.Width -eq 420 -and $c.Height -eq 300 -and (& $stack) } "float C"
    Invoke-Key 'F'
    Wait-Layout { [Demo]::GetForegroundWindow() -eq $a.Handle } "focus tiled"
    Invoke-Key 'F'
    Wait-Layout { [Demo]::GetForegroundWindow() -eq $c.Handle } "focus floating"
    Invoke-Key 'F'
    Wait-Layout { [Demo]::GetForegroundWindow() -eq $a.Handle } "back to tiled"
    Write-Output "PASS tiled and floating focus switch"

    [void][LayoutProbe]::AllowSetForegroundWindow($p.Id)
    $d=New-Client "Routed"
    Wait-Layout { $d.Right -lt 0 -and (Get-Workspace) -eq 1 -and (& $stack) } "background delivery"
    Invoke-Key '2'
    Wait-Layout { (Get-Workspace) -eq 2 -and (Test-Centered $d 67) -and $a.Right -lt 0 -and $c.Right -lt 0 } "rule width"
    Invoke-Key 'R'
    Wait-Layout { Test-Centered $d 35 } "custom width order"
    Invoke-Key 'B'
    Wait-Layout { (Get-Workspace) -eq 1 -and (& $stack) -and $d.Right -lt 0 -and $c.Left -ge 0 } "previous workspace"
    Invoke-Key 'B'
    Wait-Layout { (Get-Workspace) -eq 2 -and (Test-Centered $d 35) } "toggle previous workspace"
    Write-Output "PASS title rule, background delivery, per-app width, presets and previous workspace"

    Invoke-Key 'Q'
    Wait-Layout { $p.HasExited -and @($clients | Where-Object { $_.Width -ne 420 -or $_.Height -ne 300 }).Count -eq 0 } "client restoration"
    if($p.ExitCode -ne 0){throw "Manager exit"}
    Write-Output "PASS normal exit restored all four windows"
} finally {
    if($p -and !$p.HasExited){$p.Kill();$p.WaitForExit()}
    foreach($client in $clients){$client.Dispose()}
    Remove-Item -LiteralPath $env:LATTIDE_CONFIG -ErrorAction SilentlyContinue
    $env:LATTIDE_CONFIG=$oldConfig
}
