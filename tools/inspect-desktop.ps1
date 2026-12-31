# Inspect only Lattide's own recovery records. Never move, activate or message clients.
param([switch]$LayoutOnly)
$ErrorActionPreference='Stop'
. "$PSScriptRoot/inspection.ps1"
# IsWindowVisible checks style flags only. DWM can cloak a window whose
# coordinates and WS_VISIBLE flag still suggest it is on this desktop.
if(!('LattideCloak' -as [type])){
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class LattideCloak {
 [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h,uint attribute,out uint value,uint size);
 public static int State(IntPtr h){uint value;return DwmGetWindowAttribute(h,14,out value,4)>=0 ? (int)value : -1;}
}
'@
}
$ctrl=[LattideInspection]::FindWindowEx([IntPtr](-3),[IntPtr]::Zero,'Lattide.Manager.1','')
$owner=[LattideInspection]::Owner($ctrl)
if(!$owner){throw 'No Lattide controller'}
$manager=Get-Process -Id $owner
$state=[LattideInspection]::GetProp($ctrl,'lattide.state.v1').ToInt32()
if(($state -band 15) -notin (1..9)){throw 'No valid manager snapshot'}
if($state -band 32){Write-Warning 'Manager rejected a configuration change'}
if($state -band 16){Write-Warning 'Effects paused'}
$dir=Join-Path $env:LOCALAPPDATA 'Lattide\recovery-v1'
foreach($file in Get-ChildItem -LiteralPath $dir -Filter '*.json' -File){
    try{$record=Get-Content -Raw -LiteralPath $file.FullName|ConvertFrom-Json}
    catch{Write-Warning 'Recovery record changed or could not be read';continue}
    if($record.manager -ne $owner -or $record.started -ne $manager.StartTime.ToFileTimeUtc()){continue}
    $o=$record.original
    $hwnd=[IntPtr]([long]$o.id)
    $client=Get-Process -Id $o.pid -ErrorAction SilentlyContinue
    if(!$client -or $client.StartTime.ToFileTimeUtc() -ne $record.target_started -or
        [LattideInspection]::Owner($hwnd) -ne $o.pid -or
        [LattideInspection]::GetProp($hwnd,'Lattide.Restore.1').ToInt64() -ne $o.cookie){
        Write-Warning 'Window identity no longer matches the recovery snapshot'
        continue
    }
    $bounds=New-Object LattideInspection+Rect
    if(![LattideInspection]::GetWindowRect($hwnd,[ref]$bounds)){continue}
    $alpha=[LattideInspection]::Alpha($hwnd)
    $cloak=[LattideCloak]::State($hwnd)
    $mode=if([LattideInspection]::IsIconic($hwnd)){'Minimized'}
          elseif(![LattideInspection]::IsWindowVisible($hwnd)){'Hidden'}
          elseif($cloak -gt 0){'Cloaked'}
          elseif($cloak -lt 0){'Unknown'}
          elseif([LattideInspection]::MonitorFromWindow($hwnd,0) -eq [IntPtr]::Zero){'Offscreen'}
          elseif([LattideInspection]::IsZoomed($hwnd)){'Maximized'}
          else{'Onscreen'}
    if($LayoutOnly){
        [pscustomobject]@{
            Key=$o.cookie
            Bounds="$($bounds.left),$($bounds.top),$($bounds.right),$($bounds.bottom)"
            Mode=$mode
            Alpha=$alpha
            Foreground=([LattideInspection]::GetForegroundWindow() -eq $hwnd)
            Hung=[LattideInspection]::IsHungAppWindow($hwnd)
            Radius=([LattideInspection]::GetProp($hwnd,'Lattide.CornerMask.1').ToInt64() -shr 56) -band 63
        }
        continue
    }
    [pscustomobject]@{
        Application=$client.ProcessName
        Foreground=([LattideInspection]::GetForegroundWindow() -eq $hwnd)
        Mode=$mode
        Hung=[LattideInspection]::IsHungAppWindow($hwnd)
        Width=$bounds.right-$bounds.left
        Height=$bounds.bottom-$bounds.top
        Alpha=$(if($alpha -ge 0){$alpha})
        PreLayered=$o.layered
    }
}
