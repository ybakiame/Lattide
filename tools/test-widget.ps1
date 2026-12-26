# UIA helpers for widget settings, the workbench and private demos.
function Find-WidgetControl($owner, [string]$id) {
    $condition = New-Object Windows.Automation.PropertyCondition(
        [Windows.Automation.AutomationElement]::AutomationIdProperty, $id)
    $owner.FindFirst([Windows.Automation.TreeScope]::Descendants, $condition)
}

function Set-EditorScroll([double]$percent) {
    $paneCondition = New-Object Windows.Automation.PropertyCondition(
        [Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::Pane)
    foreach ($pane in $root.FindAll([Windows.Automation.TreeScope]::Descendants, $paneCondition)) {
        $scroll = $null
        if ($pane.TryGetCurrentPattern([Windows.Automation.ScrollPattern]::Pattern, [ref]$scroll) -and $scroll.Current.VerticallyScrollable) {
            $scroll.SetScrollPercent(-1, $percent)
            Start-Sleep -Milliseconds 350
            return
        }
    }
}

function Get-WidgetControl([string]$id) {
    foreach ($percent in -1, 0, 50, 100) {
        if ($percent -ge 0) { Set-EditorScroll $percent }
        $control = Find-WidgetControl $root $id
        if ($control) { return $control }
    }
    throw "Missing setting $id"
}

function Invoke-WidgetControl([string]$id) {
    $control = Get-WidgetControl $id
    $control.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 300
}

# The private demo helpers also require test-windows.ps1.
function Test-DemoOwner {
    if(!$manager -or $manager.HasExited -or $bar -eq [IntPtr]::Zero){return $false}
    $owner=[uint32]0
    [void][Demo]::GetWindowThreadProcessId($bar,[ref]$owner)
    return $owner -eq $manager.Id -and [Demo]::FindWindow('Lattide.Bar','Lattide') -eq $bar
}

function Open-Counter([string]$instance,[string]$mode) {
    if(!(Test-DemoOwner)){throw 'Unexpected manager'}
    $rect=Get-Rect $bar
    $x=if($instance -eq 'first'){12}else{$rect.x2-$rect.x-12}
    # WM_LBUTTONUP / WM_RBUTTONUP, with coordinates in the bar client area.
    $message=if($mode -eq 'popup'){0x202}else{0x205}
    [void][Shot]::SendMessage($bar,$message,[IntPtr]::Zero,[IntPtr]$x)
    $found=@{}
    Wait-Condition {
        $children=Get-CimInstance Win32_Process -Filter "Name='lattide-settings.exe' AND ParentProcessId=$($manager.Id)"
        $child=$children | Where-Object {
            $_.ExecutablePath -eq "$Bin\lattide-settings.exe" -and
            $_.CommandLine -match "\s--widget\s+$instance\s+$mode\s"
        } | Select-Object -First 1
        if(!$child){return $false}
        $found.ui=Get-Process -Id $child.ProcessId -ErrorAction SilentlyContinue
        $found.ui.MainWindowHandle -ne [IntPtr]::Zero -and $found.ui.MainWindowTitle -eq 'Lattide · 小组件'
    } "$instance $mode window"
    return $found.ui
}

function Assert-Counter($panel,[string]$expected,[string]$modeButton,[switch]$AnyCount) {
    Wait-Condition {
        if($panel.HasExited){throw "Panel closed while waiting for $expected"}
        try {
            $root=[Windows.Automation.AutomationElement]::FromHandle($panel.MainWindowHandle)
            $label=Find-StaticControl Text 'widget-text'
            if($AnyCount){
                if($label.Current.Name -notmatch ('^'+[regex]::Escape($expected)+' [0-9]+$')){return $false}
            }elseif($label.Current.Name -ne $expected){return $false}
            Find-StaticControl Button $modeButton | Out-Null
            return $true
        } catch {
            # A live update can replace elements between discovery and reading.
            if($_.Exception.Message -like 'Missing *' -or $_.Exception.GetBaseException() -is [Windows.Automation.ElementNotAvailableException]){return $false}
            throw
        }
    } "$expected and $modeButton"
}

function Invoke-WidgetButton($panel,[string]$label) {
    $root=[Windows.Automation.AutomationElement]::FromHandle($panel.MainWindowHandle)
    if($label -in @('widget-close','widget-pin','widget-unpin','widget-action')){
        $button=Find-StaticControl Button $label
    }else{
        $button=Find-Control Button $label
        if($button.Current.AutomationId -ne 'widget-action'){throw "Wrong action control for $label"}
    }
    $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}
