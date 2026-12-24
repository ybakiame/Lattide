Add-Type @'
using System;
using System.Runtime.InteropServices;
public class Demo {
 [DllImport("user32.dll")] public static extern void NotifyWinEvent(uint eventId,IntPtr h,int obj,int child);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c,string title);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
 [DllImport("user32.dll")] public static extern bool PostThreadMessage(uint thread,uint msg,IntPtr key,IntPtr value);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT rect);
 [StructLayout(LayoutKind.Sequential)] public struct RECT {public int x,y,x2,y2;}
 [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
'@
[Demo]::SetProcessDPIAware()|Out-Null
function Get-Rect($hwnd){
 $r=New-Object Demo+RECT
 if(![Demo]::GetWindowRect($hwnd,[ref]$r)){throw "missing window"}
 return $r
}
function Wait-Condition([scriptblock]$test,[string]$name){
 $timer=[Diagnostics.Stopwatch]::StartNew()
 while(!(& $test)){
    if($timer.Elapsed.TotalSeconds -gt 5){throw "Timeout $name"}
    Start-Sleep -Milliseconds 100
 }
}
function Send-Command([int]$code){
 if(![Demo]::PostThreadMessage($thread,0x312,[IntPtr]$code,[IntPtr]::Zero)){throw "WM_HOTKEY"}
}
