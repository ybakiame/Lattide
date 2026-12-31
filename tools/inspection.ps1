if(!('LattideInspection' -as [type])){
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class LattideInspection {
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
 [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
 [DllImport("user32.dll")] public static extern uint GetGuiResources(IntPtr process,uint kind);
 public static uint Owner(IntPtr h){uint pid; GetWindowThreadProcessId(h,out pid);return pid;}
 public static int Alpha(IntPtr h){uint color,flags;byte a;return GetLayeredWindowAttributes(h,out color,out a,out flags) && (flags&2)!=0 ? a : -1;}
 public static IntPtr NextBar(IntPtr after){return FindWindowEx(IntPtr.Zero,after,"Lattide.Bar",null);}
 public static uint Manager(){return Owner(FindWindowEx(new IntPtr(-3),IntPtr.Zero,"Lattide.Manager.1",""));}
 public static int Surfaces(uint manager){
     IntPtr h=IntPtr.Zero;
     int count=0;
     while((h=FindWindowEx(IntPtr.Zero,h,"Lattide.Surface",null))!=IntPtr.Zero){
         if(Owner(h)==manager)count++;
     }
     return count;
 }
}
'@
}
