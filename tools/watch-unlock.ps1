# Observe input desktop availability without switching desktops or sending input.
# Unavailable can also indicate a secure prompt. Correlate with session events.
param([ValidateRange(1,86400)][int]$Seconds=57600)
$ErrorActionPreference='Stop'
$inspect=Join-Path $PSScriptRoot 'inspect-desktop.ps1'
$null=& $inspect -LayoutOnly
if(!('LattideDesktopProbe' -as [type])){
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class LattideDesktopProbe {
 [DllImport("user32.dll")] static extern IntPtr OpenInputDesktop(uint flags,bool inherit,uint access);
 [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desktop);
 [DllImport("user32.dll")] static extern IntPtr GetThreadDesktop(uint thread);
 [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern bool GetUserObjectInformation(IntPtr h,int index,System.Text.StringBuilder info,int length,out int required);
 static string Name(IntPtr h){
    var b=new System.Text.StringBuilder(260); int required;
    return GetUserObjectInformation(h,2,b,520,out required)?b.ToString():null;
 }
 [DllImport("wtsapi32.dll")] static extern bool WTSQuerySessionInformationW(IntPtr server,int session,int kind,out IntPtr data,out int bytes);
 [DllImport("wtsapi32.dll")] static extern void WTSFreeMemory(IntPtr data);
 // WTSINFOEX_LEVEL1_W on Windows 10/11 x64. The union starts at offset 8.
 public static bool Locked(){
    IntPtr data; int bytes;
    int session;
    using(var process=System.Diagnostics.Process.GetCurrentProcess()){session=process.SessionId;}
    if(!WTSQuerySessionInformationW(IntPtr.Zero,session,25,out data,out bytes))return false;
    try{
        return bytes>=20 && Marshal.ReadInt32(data)==1 && Marshal.ReadInt32(data,8)==session
            && Marshal.ReadInt32(data,16)==0;
    }finally{WTSFreeMemory(data);}
 }
 public static bool Available(){
    if(Locked())return false;
    var h=OpenInputDesktop(0,false,1);
    if(h==IntPtr.Zero)return false;
    try{var name=Name(h);return name!=null && name==Name(GetThreadDesktop(GetCurrentThreadId()));}
    finally{CloseDesktop(h);}
 }
}
'@
}
$ctrl=[LattideInspection]::FindWindowEx([IntPtr](-3),[IntPtr]::Zero,'Lattide.Manager.1','')
$manager=Get-Process -Id ([LattideInspection]::Owner($ctrl))
$null=$manager.Handle
$end=[datetime]::UtcNow.AddSeconds($Seconds)
function Read-Layout {
    try{
        if([LattideInspection]::Owner($ctrl) -ne $manager.Id){return}
        $all=@(& $inspect -LayoutOnly 3>&1)
        $items=@{}
        foreach($r in $all){
            if($r -is [System.Management.Automation.WarningRecord] -or $r.Mode -eq 'Unknown'){return}
            $items[[string]$r.Key]=$r
        }
        $state=[LattideInspection]::GetProp($ctrl,'lattide.state.v1').ToInt32()
        if(($state -band 15) -notin 1..9){return}
        [pscustomobject]@{At=Get-Date;Items=$items;Workspace=$state -band 15;Quit=[LattideInspection]::GetProp($ctrl,'lattide.key.81') -ne [IntPtr]::Zero}
    }catch{return}
}
function Write-Comparison($kind,$before,$after){
    $row=[ordered]@{Time=(Get-Date).ToString('o');Event=$kind;Manager=$manager.Id;Baseline=$null;Before=$null;After=$null;Missing=$null;Added=$null;BoundsChanged=$null;Moved=$null;Resized=$null;AlphaChanged=$null;RadiusChanged=$null;ModeChanged=$null;FocusChanged=$null;EffectsChanged=$null;Hung=$null;WorkspaceBefore=$null;WorkspaceAfter=$null;QuitPublished=$null}
    if($before){
        $row.Baseline=$before.At.ToString('o')
        $row.Before=$before.Items.Count
        $row.WorkspaceBefore=$before.Workspace
    }
    if($after){
        $row.After=$after.Items.Count
        $row.WorkspaceAfter=$after.Workspace
        $row.QuitPublished=$after.Quit
        $row.Hung=@($after.Items.Values|Where-Object Hung).Count
    }
    if($before -and $after){
        foreach($k in 'Missing','Added','BoundsChanged','Moved','Resized','AlphaChanged','RadiusChanged','ModeChanged','FocusChanged','EffectsChanged'){$row[$k]=0}
        foreach($key in $before.Items.Keys){
            $a=$before.Items[$key]
            $b=$after.Items[$key]
            if(!$b){$row.Missing++;continue}
            if($a.Bounds -ne $b.Bounds){
                $row.BoundsChanged++
                $x,$y,$right,$bottom=[int[]]($a.Bounds -split ',')
                $nx,$ny,$nr,$nb=[int[]]($b.Bounds -split ',')
                if($x -ne $nx -or $y -ne $ny){$row.Moved++}
                if(($right-$x) -ne ($nr-$nx) -or ($bottom-$y) -ne ($nb-$ny)){$row.Resized++}
            }
            if($a.Alpha -ne $b.Alpha){$row.AlphaChanged++}
            if($a.Radius -ne $b.Radius){$row.RadiusChanged++}
            if($a.Mode -ne $b.Mode){$row.ModeChanged++}
            if($a.Foreground -ne $b.Foreground){$row.FocusChanged++}
            if($a.Alpha -ne $b.Alpha -or $a.Radius -ne $b.Radius){$row.EffectsChanged++}
        }
        $row.Added=$row.After-$row.Before+$row.Missing
    }
    [pscustomobject]$row
}
try {
    $before=$null
    $away=[LattideDesktopProbe]::Locked()
    if($away){
        # A late start gives a locked baseline only, never a pre-lock snapshot.
        $before=Read-Layout
        Write-Comparison LockedStart $null $before
    }else{
        if([LattideDesktopProbe]::Available()){$before=Read-Layout}
        Write-Comparison Start $null $before
    }
    while([datetime]::UtcNow -lt $end -and !$manager.HasExited){
        if(![LattideDesktopProbe]::Available()){
            if(!$away){Write-Comparison Unavailable $before $null}
            $away=$true
            if($manager.WaitForExit(2000)){break}
            continue
        }
        if($away){
            if($manager.WaitForExit(5000)){break}
            if(![LattideDesktopProbe]::Available()){continue}
            $after=Read-Layout
            Write-Comparison Returned $before $after
            $away=$false
            $before=$after
        }else{
            $latest=Read-Layout
            if($latest -and [LattideDesktopProbe]::Available()){$before=$latest}
        }
        if($manager.WaitForExit(5000)){break}
    }
    $kind=if($manager.HasExited){'ManagerExited'}else{'End'}
    Write-Comparison $kind $before $null
}finally{$manager.Dispose()}
