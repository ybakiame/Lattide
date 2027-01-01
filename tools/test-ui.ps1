Add-Type -AssemblyName System.Drawing,UIAutomationClient,UIAutomationTypes
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class Shot {
 [DllImport("user32.dll")] public static extern int GetWindowLongW(IntPtr h,int index);
 [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h,uint msg,IntPtr code,IntPtr p);
 [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
 [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr h,int command);
 [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h,IntPtr dc,uint flags);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int width,int height,uint flags);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out System.Drawing.Rectangle r);
 [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
'@ -ReferencedAssemblies System.Drawing.Primitives
[Shot]::SetProcessDPIAware()|Out-Null
function Save-Window([string]$name){
 if(!$Screenshots){return}
 $r=New-Object Drawing.Rectangle
 if(![Shot]::GetWindowRect($h,[ref]$r)){throw "window"}
 $bmp=New-Object Drawing.Bitmap(($r.Width-$r.X),($r.Height-$r.Y))
 $g=[Drawing.Graphics]::FromImage($bmp)
 try {
    $dc=$g.GetHdc()
    try{if(![Shot]::PrintWindow($h,$dc,2)){throw "capture"}}
    finally{$g.ReleaseHdc($dc)}
    $bmp.Save((Join-Path $Screenshots "$name.png"),[Drawing.Imaging.ImageFormat]::Png)
 }finally{$g.Dispose();$bmp.Dispose()}
}
function Find-Control([string]$type,[string]$label){
    $list=$root.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)
    $target=$list | Where-Object {$_.Current.Name -eq $label -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.$type"} | Select-Object -First 1
    if(!$target){throw "missing $type $label"}
    return $target
}
function Press-Button([string]$label){
    $button=Find-Control Button $label
    $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 350
}
function Invoke-SettingsControl([string]$id) {
    $condition = New-Object Windows.Automation.PropertyCondition(
        [Windows.Automation.AutomationElement]::AutomationIdProperty, $id)
    $entry=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,$condition)
    if(!$entry){throw "Missing $id"}
    $role=$entry.Current.ControlType.ProgrammaticName
    $pattern=$null
    if ($role -eq 'ControlType.TabItem' -and $entry.TryGetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern,[ref]$pattern)) {
        $pattern.Select()
    } elseif ($role -in 'ControlType.Button','ControlType.TabItem' -and $entry.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern,[ref]$pattern)) {
        $pattern.Invoke()
    } elseif ($role -eq 'ControlType.Button' -and $entry.TryGetCurrentPattern([Windows.Automation.TogglePattern]::Pattern,[ref]$pattern)) {
        $pattern.Toggle()
    } else {throw "Unsupported $role $id"}
    Start-Sleep -Milliseconds 240
}
function Test-SettingsTab([string]$id) {
    $id -match '^(rule-(match|effects)|layout-(tiling|widths|workspaces|tabs)|window-(material|frame|animation)|rules-(apps|groups|auto)|bar-(layout|library|appearance|permissions)|desktop-(theme|panels|launcher|presets))$'
}
function Invoke-ControlId([string]$id){
    if (Test-SettingsTab $id) { Invoke-SettingsControl $id; return }
    $control=Find-StaticControl Button $id
    $control.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 350
}
function Find-StaticControl([string]$type,[string]$id){
    $list=$root.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)
    $item=$list|Where-Object {$_.Current.AutomationId -eq $id -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.$type"}|Select-Object -First 1
    if(!$item){throw "Missing $type $id"}
    return $item
}
function Set-SettingSlider([string]$id,[int]$target) {
    # The native thumb advances a single step per UIA request.
    for($i=0;$i -lt 12;$i++){
        $group=Find-StaticControl Group $id
        $slider=$group.FindFirst([Windows.Automation.TreeScope]::Descendants,(New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty,[Windows.Automation.ControlType]::Slider)))
        $range=$slider.GetCurrentPattern([Windows.Automation.RangeValuePattern]::Pattern)
        if($range.Current.Value -eq $target){break}
        $range.SetValue($target)
        Start-Sleep -Milliseconds 150
    }
    if($i -eq 12){throw "Failed to adjust $id"}
}

# NSH exposes AlertDialog as UIA Pane. Its action IDs are local to the dialog.
function Invoke-DialogAction([string]$dialog,[ValidateSet('cancel','confirm')][string]$action) {
    $owner = Find-StaticControl Pane $dialog
    $root = $owner
    Invoke-ControlId $action
}
