# Read only the manager's own surface count and process resource counters.
param([ValidateRange(1,604800)][int]$Seconds=28800,
      [ValidateRange(1,3600)][int]$Interval=300)
$ErrorActionPreference='Stop'
if(!('NhwmResources' -as [type])){
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class NhwmResources {
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent,IntPtr after,string cls,string title);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd,out uint pid);
    [DllImport("user32.dll")] public static extern uint GetGuiResources(IntPtr process,uint kind);
    static uint Owner(IntPtr hwnd){uint p; GetWindowThreadProcessId(hwnd,out p);return p;}
    public static uint Manager(){return Owner(FindWindowEx(new IntPtr(-3),IntPtr.Zero,"NHWM.Manager.1",""));}
    public static int Surfaces(uint manager){
        IntPtr h=IntPtr.Zero;
        int count=0;
        while((h=FindWindowEx(IntPtr.Zero,h,"NHWM.Surface",null))!=IntPtr.Zero){
            if(Owner(h)==manager)count++;
        }
        return count;
    }
}
'@
}
$manager=Get-Process -Id ([NhwmResources]::Manager())
if($manager.ProcessName -ne 'nhwm'){throw 'No active manager'}
$children=@(Get-CimInstance Win32_Process -Filter "Name='nhwm.exe' AND ParentProcessId=$($manager.Id)" |
    Where-Object {$_.CommandLine -match '\s--guard\s*$' -and $_.ExecutablePath -eq $manager.Path})
if($children.Count -ne 1){throw 'Cannot identify the manager guard'}
$guard=Get-Process -Id $children[0].ProcessId
$null=$manager.Handle
$null=$guard.Handle
$clock=[Diagnostics.Stopwatch]::StartNew()
try{
    while(!$manager.HasExited -and !$guard.HasExited -and [NhwmResources]::Manager() -eq $manager.Id){
        $manager.Refresh()
        $guard.Refresh()
        $count=[NhwmResources]::Surfaces($manager.Id)
        $row=[ordered]@{Time=(Get-Date).ToString('o');Manager=$manager.Id;Guard=$guard.Id;Surfaces=$count}
        foreach($role in 'Manager','Guard'){
            $p=if($role -eq 'Manager'){$manager}else{$guard}
            $row["${role}PrivateBytes"]=$p.PrivateMemorySize64
            $row["${role}WorkingSet"]=$p.WorkingSet64
            $row["${role}Handles"]=$p.HandleCount
            $row["${role}Gdi"]=[NhwmResources]::GetGuiResources($p.Handle,0)
            $row["${role}User"]=[NhwmResources]::GetGuiResources($p.Handle,1)
            $row["${role}CpuMs"]=[long]$p.TotalProcessorTime.TotalMilliseconds
        }
        $row['StableCount']=$count -eq [NhwmResources]::Surfaces($manager.Id)
        [pscustomobject]$row
        $remaining=$Seconds*1000L-$clock.ElapsedMilliseconds
        if($remaining -le 0){break}
        if($manager.WaitForExit([int][Math]::Min($Interval*1000L,$remaining))){break}
    }
}finally{
    $guard.Dispose()
    $manager.Dispose()
}
