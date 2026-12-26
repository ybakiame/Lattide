param([Parameter(Mandatory=$true)][string]$Bin,[string]$Screenshots)
$ErrorActionPreference="Stop"
$Bin=(Resolve-Path $Bin).Path
. "$PSScriptRoot/test-ui.ps1"
function Check-Hit([int]$x,[int]$y,[int]$expected){
    $point=[IntPtr](($y -shl 16) -bor ($x -band 65535))
    $actual=[Shot]::SendMessage($h,0x84,[IntPtr]::Zero,$point).ToInt32()
    if($actual -ne $expected){throw "hit ($x,$y) expected $expected got $actual"}
    return $point
}
function Check-Chrome {
    $r=New-Object Drawing.Rectangle
    [Shot]::GetWindowRect($h,[ref]$r)|Out-Null
    $scale=[Shot]::GetDpiForWindow($h)/96.0
    $y=$r.Y+18*$scale
    $drag=Check-Hit ($r.X+70*$scale) $y 2
    Check-Hit ($r.Width-22*$scale) $y 20|Out-Null
    Check-Hit ($r.Width-66*$scale) $y 9|Out-Null
    Check-Hit ($r.Width-110*$scale) $y 8|Out-Null
    Check-Hit ($r.Width-170*$scale) $y 2|Out-Null
    Check-Hit ($r.Width-2) ($r.Height-2) 17|Out-Null
    [Shot]::SendMessage($h,0xa3,[IntPtr]2,$drag)|Out-Null
    Start-Sleep -Milliseconds 450
    if(![Shot]::IsZoomed($h)){throw 'double click'}
    Press-Button '还原'
    if([Shot]::IsZoomed($h)){throw 'restore'}
    Press-Button '最大化'
    if(![Shot]::IsZoomed($h)){throw 'maximize'}
    Press-Button '还原'
    Press-Button '最小化'
    if(![Shot]::IsIconic($h)){throw 'minimize'}
    [Shot]::ShowWindowAsync($h,9)|Out-Null
    Start-Sleep -Milliseconds 450
    Press-Button '关闭窗口'
    if(!$p.WaitForExit(3000)){throw 'close'}
    Write-Output "PASS hit zones, double click, restore, maximize, minimize, close"
}
function Invoke-ControlId([string]$id){
    $control=Find-StaticControl Button $id
    $control.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 250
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
$oldConfig=$env:LATTIDE_CONFIG
$oldTheme=$env:LATTIDE_APPEARANCE
try{
 foreach($theme in "light","dark"){
    $env:LATTIDE_APPEARANCE=$theme
    $env:LATTIDE_CONFIG=Join-Path $env:TEMP ("lattide-"+[guid]::NewGuid()+".toml")
    $p=Start-Process "$Bin\lattide-settings.exe" -WorkingDirectory $Bin -PassThru
    try{
        $timer=[Diagnostics.Stopwatch]::StartNew()
        do{
            Start-Sleep -Milliseconds 100
            $p.Refresh()
            $h=$p.MainWindowHandle
            if($timer.Elapsed.TotalSeconds -gt 10){throw "no window"}
        }until($h -ne [IntPtr]::Zero)
        Start-Sleep -Milliseconds 850
        $root=[Windows.Automation.AutomationElement]::FromHandle($h)
        Find-Control Slider '聚焦不透明度'|Out-Null
        Find-StaticControl Button 'border-inactive'|Out-Null
        Find-StaticControl Button 'border-active'|Out-Null
        Save-Window "global-$theme"
        # Off-screen sections only join the accessibility tree near the viewport.
        $condition=New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty,[Windows.Automation.ControlType]::Pane)
        $pane=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,$condition)
        $scroll=$pane.GetCurrentPattern([Windows.Automation.ScrollPattern]::Pattern)
        $scroll.SetScrollPercent(-1,55)
        Start-Sleep -Milliseconds 400
        foreach($id in 'tabs-stacked','tabs-preview-one','tabs-preview-many','tabs-indicator','tabs-hidden','tabs-stacked','tabs-mica'){
            $tab=Find-StaticControl Button $id
            $tab.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
            Start-Sleep -Milliseconds 220
        }
        Save-Window "column-tabs-$theme"
        $scroll.SetScrollPercent(-1,28)
        Start-Sleep -Milliseconds 400
        $before=[IO.File]::ReadAllText($env:LATTIDE_CONFIG)
        $original=(Find-StaticControl Button 'border-inactive').Current.Name
        Invoke-ControlId 'border-inactive'
        Invoke-ControlId 'color-picker-swatch-3'
        Start-Sleep -Milliseconds 650
        Find-StaticControl Button 'color-picker-confirm' | Out-Null
        if((Find-StaticControl Text 'color-picker-value').Current.Name -ne '#FB7185'){throw 'preset preview'}
        Invoke-ControlId 'color-picker-cancel'
        if((Find-StaticControl Button 'border-inactive').Current.Name -ne $original){throw 'cancel changed draft'}
        Invoke-ControlId 'border-active'
        Invoke-ControlId 'color-picker-swatch-2'
        Invoke-ControlId 'color-picker-confirm'
        if((Find-StaticControl Button 'border-active').Current.Name -notmatch '#A78BFA'){throw 'confirm did not update draft'}
        if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -ne $before){throw 'picker wrote before save'}
        Write-Output "PASS $theme border color preview, cancel and confirm"
        $pane=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,$condition)
        $scroll=$pane.GetCurrentPattern([Windows.Automation.ScrollPattern]::Pattern)
        $scroll.SetScrollPercent(-1,0)
        Start-Sleep -Milliseconds 400
        if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -match 'mode = "stacked"'){throw 'Preview wrote tabs before save'}
        Invoke-ControlId 'nav-theme'
        foreach($id in 'theme-yunagi','theme-minamo','theme-yunagi'){
            $choice=Find-StaticControl Button $id
            $choice.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
            Start-Sleep -Milliseconds 200
        }
        if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -match 'theme = "yunagi"'){throw 'Preview wrote theme before save'}
        Save-Window "themes-$theme"
        Invoke-ControlId 'theme-background'
        Invoke-ControlId 'color-picker-swatch-1'
        Invoke-ControlId 'color-picker-cancel'
        if((Find-StaticControl Button 'theme-background').Current.Name -notmatch '#101117'){throw 'theme cancel'}
        Invoke-ControlId 'theme-restore'
        if((Find-StaticControl Button 'theme-accent').Current.Name -notmatch '#76DACC'){throw 'restore saved theme'}
        Invoke-ControlId 'theme-undo'
        if((Find-StaticControl Button 'theme-accent').Current.Name -notmatch '#B7B9DF'){throw 'undo theme'}
        if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -ne $before){throw 'theme wrote before save'}
        Write-Output "PASS $theme preview, cancel, restore and undo"
        Invoke-ControlId 'nav-bar'
        Invoke-ControlId 'bar-panels'
        Invoke-ControlId 'panel-compact'
        if((Find-StaticControl Text 'panel-sizes').Current.Name -notmatch '328 px'){throw 'compact volume width'}
        Invoke-ControlId 'volume-mute'
        Find-StaticControl Button 'volume-unmute' | Out-Null
        Invoke-ControlId 'volume-unmute'
        Invoke-ControlId 'panel-reset'
        if((Find-StaticControl Text 'panel-sizes').Current.Name -notmatch '360 px'){throw 'default volume width'}
        Invoke-ControlId 'panel-wide'
        Set-SettingSlider 'panel-gap' 12
        (Find-StaticControl Button 'panel-line').GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
        Start-Sleep -Milliseconds 350
        Save-Window "panels-$theme"
        if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -ne $before){throw 'panel preview wrote before save'}
        Write-Output "PASS $theme panel widths, preview, reset and local mute"
        Invoke-ControlId 'bar-layout'
        Invoke-ControlId 'bar-title'
        Invoke-ControlId 'title-sidebar'
        Invoke-ControlId 'bar-appearance'
        Press-Button '悬浮圆角'
        Find-Control Slider '外边距' |Out-Null
        Find-Control Slider '状态栏圆角' |Out-Null
        Save-Window "bar-$theme"
        Invoke-ControlId 'bar-layout'
        $pane=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,$condition)
        $scroll=$pane.GetCurrentPattern([Windows.Automation.ScrollPattern]::Pattern)
        $scroll.SetScrollPercent(-1,100)
        Start-Sleep -Milliseconds 450
        Invoke-ControlId 'bar-build'
        Invoke-ControlId 'widget-right'
        Save-Window "build-$theme"
        if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -match '"build"'){throw 'Build preview wrote configuration'}
        Invoke-ControlId 'bar-volume'
        Invoke-ControlId 'widget-right'
        Invoke-ControlId 'bar-clock'
        Invoke-ControlId 'widget-middle'
        Invoke-ControlId 'widget-earlier'
        Set-SettingSlider 'widget-gap' 8
        Set-SettingSlider 'widget-radius' 8
        Invoke-ControlId 'widget-background'
        Invoke-ControlId 'color-picker-swatch-7'
        Start-Sleep -Milliseconds 600
        Invoke-ControlId 'color-picker-confirm'
        if((Find-StaticControl Button 'widget-background').Current.Name -notmatch '#414855'){throw 'Widget color'}
        Save-Window "widgets-$theme"
        if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -match 'widget_styles'){throw 'Preview wrote widget styles before save'}
        Write-Output "PASS $theme move, reorder and style clock"
        Press-Button '启动器'
        $sample=Find-StaticControl Button 'sample-calculator'
        $sample.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
        Start-Sleep -Milliseconds 220
        $toggle=Find-StaticControl Button 'launcher-icons'
        $toggle.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
        Start-Sleep -Milliseconds 350
        Save-Window "launcher-settings-$theme"
        Press-Button '窗口'
        Invoke-ControlId 'settings-save'
        $shell=[IO.File]::ReadAllText($env:LATTIDE_CONFIG)
        if($shell -notmatch 'active_border = "#A78BFA"' -or $shell -match '#FB7185'){throw 'saved colors'}
        if($shell -notmatch 'title_action = "sidebar"'){throw 'Missing title click behavior'}
        if($shell -notmatch '(?m)^widgets = \[[^\]]*"build"'){throw 'Missing build status widget'}
        if($shell -notmatch '(?m)^widgets = \[[^\]]*"volume"'){throw 'Missing right-side volume widget'}
        if($shell -notmatch 'widgets_middle = \["clock", "title"\]' -or $shell -notmatch '(?s)widget_styles.*clock.*gap = 8.*radius = 8.*background = "#414855"'){throw 'Widget edits missing'}
        if($shell -notmatch '(?s)\[panels\].*width = "wide"' -or $shell -notmatch 'accent_line = true' -or $shell -notmatch 'gap = 12'){throw 'Missing panel settings'}
        if($shell -notmatch 'theme = "yunagi"'){throw 'Missing saved preset'}
        if($shell -notmatch 'bar_floating = true' -or $shell -notmatch 'launcher_icons = true'){throw 'shell preferences'}

        if($shell -notmatch '(?s)\[tabs\].*mode = "stacked"' -or $shell -notmatch 'backdrop = "mica"'){throw 'Missing column style'}
        Write-Output "PASS $theme tab preview and saved layout"
        # A change can invalidate the UIA element before the next single step.
        for($i=0;$i -lt 15;$i++){
            $radius=Find-Control Slider '窗口圆角'
            $range=$radius.GetCurrentPattern([Windows.Automation.RangeValuePattern]::Pattern)
            if($range.Current.Value -eq 19){break}
            $range.SetValue(19)
            Start-Sleep -Milliseconds 120
        }
        Start-Sleep -Milliseconds 300
        if($range.Current.Value -ne 19){throw 'radius slider'}
        Find-Control Text '圆角 19 px · 材质示意' | Out-Null
        if((Test-Path $env:LATTIDE_CONFIG) -and ([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -match 'corner_radius = 19')){throw 'preview wrote config'}
        Save-Window "radius-$theme"
        Press-Button '重新加载'
        Press-Button '应用分组'
        Find-Control Edit '程序列表'|Out-Null
        Save-Window "groups-$theme"
        Press-Button '失焦云母'
        Press-Button '应用规则'
        Find-Control Edit '程序文件名'|Out-Null
        Save-Window "rules-$theme"
        Press-Button '下一条'
        Press-Button '聚焦云母'
        Invoke-ControlId 'settings-save'
        if(!([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -match '(?s)inactive_backdrop = "mica".*WindowsTerminal.exe.*active_backdrop = "mica"')){throw "save"}
        Write-Output "PASS $theme settings and per-app save"
        Check-Chrome
    }finally{
        if(!$p.HasExited){$p.CloseMainWindow()|Out-Null; if(!$p.WaitForExit(2500)){$p.Kill()}}
        Remove-Item -LiteralPath $env:LATTIDE_CONFIG -ErrorAction SilentlyContinue
    }
 }
}finally{
 $env:LATTIDE_CONFIG=$oldConfig
 $env:LATTIDE_APPEARANCE=$oldTheme
}
