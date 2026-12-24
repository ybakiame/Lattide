# Inspect only NHWM's own recovery records. Never move, activate or message clients.
param([switch]$LayoutOnly)
$ErrorActionPreference='Stop'
if(!('NhwmInspection' -as [type])){
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class NhwmInspection {
 [StructLayout(LayoutKind.Sequential)] public struct Rect { public int left,top,right,bottom; }
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent,IntPtr after,string cls,string name);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr GetProp(IntPtr hwnd,string key);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint process);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Rect bounds);
 [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsHungAppWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr MonitorFromWindow(IntPtr h,uint flags);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool GetLayeredWindowAttributes(IntPtr h,out uint color,out byte alpha,out uint flags);
 public static uint Owner(IntPtr h){uint pid; GetWindowThreadProcessId(h,out pid);return pid;}
 public static int Alpha(IntPtr h){uint color,flags;byte a;return GetLayeredWindowAttributes(h,out color,out a,out flags) && (flags&2)!=0 ? a : -1;}
}
'@
}
# IsWindowVisible checks style flags only. DWM can cloak a window whose
# coordinates and WS_VISIBLE flag still suggest it is on this desktop.
if(!('NhwmCloak' -as [type])){
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class NhwmCloak {
 [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h,uint attribute,out uint value,uint size);
 public static int State(IntPtr h){uint value;return DwmGetWindowAttribute(h,14,out value,4)>=0 ? (int)value : -1;}
}
'@
}
$ctrl=[NhwmInspection]::FindWindowEx([IntPtr](-3),[IntPtr]::Zero,'NHWM.Manager.1','')
$owner=[NhwmInspection]::Owner($ctrl)
if(!$owner){throw 'No NHWM controller'}
$manager=Get-Process -Id $owner
$state=[NhwmInspection]::GetProp($ctrl,'nhwm.state.v1').ToInt32()
if(($state -band 15) -notin (1..9)){throw 'No valid manager snapshot'}
if($state -band 32){Write-Warning 'Manager rejected a configuration change'}
if($state -band 16){Write-Warning 'Effects paused'}
$dir=Join-Path $env:LOCALAPPDATA 'NHWM\recovery-v1'
foreach($file in Get-ChildItem -LiteralPath $dir -Filter '*.json' -File){
    try{$record=Get-Content -Raw -LiteralPath $file.FullName|ConvertFrom-Json}
    catch{Write-Warning 'Recovery record changed or could not be read';continue}
    if($record.manager -ne $owner -or $record.started -ne $manager.StartTime.ToFileTimeUtc()){continue}
    $o=$record.original
    $hwnd=[IntPtr]([long]$o.id)
    $client=Get-Process -Id $o.pid -ErrorAction SilentlyContinue
    if(!$client -or $client.StartTime.ToFileTimeUtc() -ne $record.target_started -or
        [NhwmInspection]::Owner($hwnd) -ne $o.pid -or
        [NhwmInspection]::GetProp($hwnd,'NHWM.Restore.1').ToInt64() -ne $o.cookie){
        Write-Warning 'Window identity no longer matches the recovery snapshot'
        continue
    }
    $bounds=New-Object NhwmInspection+Rect
    if(![NhwmInspection]::GetWindowRect($hwnd,[ref]$bounds)){continue}
    $alpha=[NhwmInspection]::Alpha($hwnd)
    $cloak=[NhwmCloak]::State($hwnd)
    $mode=if([NhwmInspection]::IsIconic($hwnd)){'Minimized'}
          elseif(![NhwmInspection]::IsWindowVisible($hwnd)){'Hidden'}
          elseif($cloak -gt 0){'Cloaked'}
          elseif($cloak -lt 0){'Unknown'}
          elseif([NhwmInspection]::MonitorFromWindow($hwnd,0) -eq [IntPtr]::Zero){'Offscreen'}
          elseif([NhwmInspection]::IsZoomed($hwnd)){'Maximized'}
          else{'Onscreen'}
    if($LayoutOnly){
        [pscustomobject]@{
            Key=$o.cookie
            Bounds="$($bounds.left),$($bounds.top),$($bounds.right),$($bounds.bottom)"
            Mode=$mode
            Alpha=$alpha
            Foreground=([NhwmInspection]::GetForegroundWindow() -eq $hwnd)
            Hung=[NhwmInspection]::IsHungAppWindow($hwnd)
            Radius=([NhwmInspection]::GetProp($hwnd,'NHWM.CornerMask.1').ToInt64() -shr 56) -band 63
        }
        continue
    }
    [pscustomobject]@{
        Application=$client.ProcessName
        Foreground=([NhwmInspection]::GetForegroundWindow() -eq $hwnd)
        Mode=$mode
        Hung=[NhwmInspection]::IsHungAppWindow($hwnd)
        Width=$bounds.right-$bounds.left
        Height=$bounds.bottom-$bounds.top
        Alpha=$(if($alpha -ge 0){$alpha})
        PreLayered=$o.layered
    }
}
