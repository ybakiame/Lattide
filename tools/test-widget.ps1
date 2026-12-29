# UIA helpers for widget settings, the workbench and private demos.
function Find-WidgetControl($owner, [string]$id) {
    $condition = New-Object Windows.Automation.PropertyCondition(
        [Windows.Automation.AutomationElement]::AutomationIdProperty, $id)
    $owner.FindFirst([Windows.Automation.TreeScope]::Descendants, $condition)
}

function Get-EditorScroll {
    $paneCondition = New-Object Windows.Automation.PropertyCondition(
        [Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::Pane)
    # A long rule list can also scroll underneath the modal.
    $owner = Find-WidgetControl $root 'rule-dialog'
    if (!$owner) { $owner = Find-WidgetControl $root 'widget-dialog' }
    if (!$owner) { $owner = Find-WidgetControl $root 'node-dialog' }
    if (!$owner) { $owner = Find-WidgetControl $root 'auto-dialog' }
    if (!$owner) { $owner = Find-WidgetControl $root 'preset-dialog' }
    if (!$owner) { $owner = $root }
    foreach ($pane in $owner.FindAll([Windows.Automation.TreeScope]::Descendants, $paneCondition)) {
        $scroll = $null
        if ($pane.TryGetCurrentPattern([Windows.Automation.ScrollPattern]::Pattern, [ref]$scroll) -and $scroll.Current.VerticallyScrollable) {
            return $scroll
        }
    }
}

function Set-EditorScroll([double]$percent) {
    $scroll = Get-EditorScroll
    if ($scroll) {
        $scroll.SetScrollPercent(-1, $percent)
        Start-Sleep -Milliseconds 350
    }
}

# Cover the content with overlapping viewports. The scroll range excludes the
# visible area, while VerticalViewSize is relative to the whole document.
function Get-EditorPositions {
    0
    $scroll = Get-EditorScroll
    if (!$scroll) { return }
    $size = $scroll.Current.VerticalViewSize
    if ($size -le 0 -or $size -ge 100) { return }
    $steps = [Math]::Ceiling((100 - $size) / ($size * 0.85))
    for ($i = 1; $i -le $steps; $i++) { 100.0 * $i / $steps }
}

function Get-WidgetControl([string]$id, [string]$type = 'Button') {
    $control = Find-WidgetControl $root $id
    if (!$control -or $control.Current.IsOffscreen) {
        foreach ($percent in Get-EditorPositions) {
            Set-EditorScroll $percent
            $control = Find-WidgetControl $root $id
            if ($control -and !$control.Current.IsOffscreen) { break }
        }
    }
    if (!$control -or $control.Current.ControlType.ProgrammaticName -ne "ControlType.$type") {
        throw "Missing $type $id"
    }
    return $control
}

function Set-EditorText([string]$id, [string]$value) {
    $inputBox = Get-WidgetControl $id Edit
    $inputBox.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($value)
    Start-Sleep -Milliseconds 300
}

function Invoke-WidgetControl([string]$id, [string]$type = 'Button') {
    if (Test-SettingsTab $id) { Invoke-SettingsControl $id; return }
    $control = Get-WidgetControl $id $type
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

function Select-Graphite {
    $combo = Get-WidgetControl 'theme-preset' ComboBox
    $combo.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
    $type = New-Object Windows.Automation.PropertyCondition(
        [Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::ListItem)
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 100
        $options = $root.FindAll([Windows.Automation.TreeScope]::Descendants, $type)
        if ($timer.Elapsed.TotalSeconds -gt 5) { throw "Expected six desktop colors, found $($options.Count)" }
    } until ($options.Count -eq 6)
    $selection = [Windows.Automation.SelectionItemPattern]::Pattern
    if (!$options[0].GetCurrentPattern($selection).Current.IsSelected) { throw 'Unexpected initial desktop color' }
    $options[1].GetCurrentPattern($selection).Select()
    Start-Sleep -Milliseconds 350
    if ((Get-WidgetControl 'theme-accent').Current.Name -notmatch '#B9AFE0') { throw 'Missing graphite preview' }
}
