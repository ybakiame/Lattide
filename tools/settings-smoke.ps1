param([Parameter(Mandatory=$true)][string]$Bin,[string]$Screenshots)
$ErrorActionPreference="Stop"
$Bin=(Resolve-Path -LiteralPath $Bin).ProviderPath
. "$PSScriptRoot/test-ui.ps1"
. "$PSScriptRoot/test-widget.ps1"
if (!$Screenshots) {
    $Screenshots = Join-Path $PSScriptRoot '../.tmp/artifacts/screenshots/settings'
}
[void][IO.Directory]::CreateDirectory($Screenshots)
$Screenshots = (Resolve-Path -LiteralPath $Screenshots).ProviderPath

function Save-SettingView([string]$name) {
    # Always capture the top first and leave the next action at the top.
    $index = 0
    foreach ($position in Get-EditorPositions) {
        Set-EditorScroll $position
        $index++
        $suffix = if ($index -eq 1) { '' } else { "-$index" }
        Save-Window "$name$suffix-$theme"
    }
    if ($index -gt 1) { Set-EditorScroll 0 }
}
function Show-SettingView([string]$id) {
    Invoke-WidgetControl $id
    Save-SettingView $id
}

function Save-ShortcutView {
    # Only attach to the window created by this settings process.
    Invoke-WidgetControl 'nav-shortcuts'
    $timer=[Diagnostics.Stopwatch]::StartNew()
    $keys=$null
    try {
        do {
            if($timer.Elapsed.TotalSeconds -gt 12){throw 'No shortcuts window'}
            Start-Sleep -Milliseconds 200
            if(!$keys){
                $child=Get-CimInstance Win32_Process -Filter "Name='lattide-settings.exe' AND ParentProcessId=$($p.Id)" |
                    Where-Object { $_.ExecutablePath -eq $p.Path -and $_.CommandLine -match '\s--shortcuts(\s|$)' } |
                    Select-Object -First 1
                if($child){$keys=Get-Process -Id $child.ProcessId}
            }
            if($keys){$keys.Refresh()}
        } until ($keys -and $keys.MainWindowHandle -ne [IntPtr]::Zero)
        # Local bindings scope the shared capture and scrolling helpers to the child.
        $h=$keys.MainWindowHandle
        $root=[Windows.Automation.AutomationElement]::FromHandle($h)
        Start-Sleep -Milliseconds 750
        Find-StaticControl Button 'shortcut-save' | Out-Null
        Save-SettingView 'shortcuts'
    } finally {
        if($keys -and !$keys.HasExited){
            [void]$keys.CloseMainWindow()
            if(!$keys.WaitForExit(3000)){throw 'Shortcuts window did not close'}
        }
    }
}

function Save-CompactViews {
    $bounds=New-Object Drawing.Rectangle
    if(![Shot]::GetWindowRect($h,[ref]$bounds)){throw 'Cannot measure settings window'}
    $width=[int](390 * [Shot]::GetDpiForWindow($h) / 96.0)
    $height=$bounds.Height-$bounds.Y
    # Resize only this test instance. Preserve position, z-order and activation.
    if(![Shot]::SetWindowPos($h,[IntPtr]::Zero,0,0,$width,$height,0x16)){throw 'Cannot resize settings window'}
    Start-Sleep -Milliseconds 450
    foreach($page in 'nav-layout','nav-windows','nav-rules','nav-bar','nav-desktop'){
        Invoke-SettingsControl 'nav.menu'
        Invoke-WidgetControl "menu.$page" MenuItem
        if ($page -eq 'nav-rules') { Invoke-WidgetControl 'rules-apps' }
        if ($page -eq 'nav-bar') { Invoke-WidgetControl 'bar-layout' }
        Get-WidgetControl 'nav.menu' | Out-Null
        Get-WidgetControl 'settings-save' | Out-Null
        Save-Window "compact-$page-$theme"
        if ($page -eq 'nav-rules') {
            Invoke-WidgetControl 'rule-edit-1'
            Save-SettingView 'compact-rule-dialog'
            Invoke-WidgetControl 'rule-cancel'
        }
        if ($page -eq 'nav-bar') {
            Invoke-WidgetControl 'bar-clock'
            Save-SettingView 'compact-widget-dialog'
            Invoke-WidgetControl 'widget-done'
            Invoke-WidgetControl 'bar-library'
            Invoke-WidgetControl 'library-templates'
            Invoke-WidgetControl 'custom-counter'
            Invoke-WidgetControl 'custom-panel'
            Save-SettingView 'compact-editor-panel'
            Invoke-WidgetControl 'custom-manage'
            Save-Window "compact-editor-manage-$theme"
            Invoke-WidgetControl 'settings-reload'
            Invoke-DialogAction 'settings-discard' 'confirm'
        }
    }
    if(![Shot]::SetWindowPos($h,[IntPtr]::Zero,0,0,($bounds.Width-$bounds.X),$height,0x16)){throw 'Cannot restore settings width'}
    Start-Sleep -Milliseconds 450
}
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
    $drag=Check-Hit ($r.X+220*$scale) $y 2
    Check-Hit ($r.Width-22*$scale) $y 20|Out-Null
    Check-Hit ($r.Width-66*$scale) $y 9|Out-Null
    Check-Hit ($r.Width-110*$scale) $y 8|Out-Null
    Check-Hit ($r.Width-170*$scale) $y 2|Out-Null
    Check-Hit ($r.Width-2) ($r.Height-2) 17|Out-Null
    [Shot]::SendMessage($h,0xa3,[IntPtr]2,$drag)|Out-Null
    Start-Sleep -Milliseconds 450
    if(![Shot]::IsZoomed($h)){throw 'double click'}
    Invoke-ControlId 'window.maximize'
    if([Shot]::IsZoomed($h)){throw 'restore'}
    Invoke-ControlId 'window.maximize'
    if(![Shot]::IsZoomed($h)){throw 'maximize'}
    Invoke-ControlId 'window.maximize'
    Invoke-ControlId 'window.minimize'
    if(![Shot]::IsIconic($h)){throw 'minimize'}
    [Shot]::ShowWindowAsync($h,9)|Out-Null
    Start-Sleep -Milliseconds 450
    Invoke-ControlId 'window.close'
    if(!$p.WaitForExit(3000)){throw 'close'}
    Write-Output "PASS hit zones, double click, restore, maximize, minimize, close"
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
        $before=[IO.File]::ReadAllText($env:LATTIDE_CONFIG)
        Invoke-WidgetControl 'nav-layout'
        Show-SettingView 'layout-tiling'
        Show-SettingView 'layout-widths'
        if ((Get-WidgetControl 'preset-up-0').Current.IsEnabled -or (Get-WidgetControl 'preset-down-3').Current.IsEnabled) { throw 'Preset move boundary' }
        Invoke-WidgetControl 'preset-edit-0'
        Set-EditorText 'preset-input' '50'
        if ((Get-WidgetControl 'preset-confirm').Current.IsEnabled) { throw 'Duplicate width allowed' }
        Set-EditorText 'preset-input' '39'
        Set-SettingSlider 'preset-width' 40
        if ((Get-WidgetControl 'preset-input' Edit).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value -ne '40') { throw 'Width slider did not update input' }
        Save-Window "layout-width-edit-$theme"
        Invoke-WidgetControl 'preset-cancel'
        if ((Get-WidgetControl 'preset-edit-0').Current.Name -notmatch '33%') { throw 'Cancel changed preset' }
        Invoke-WidgetControl 'preset-add'
        Set-EditorText 'preset-input' '45'
        Save-Window "layout-width-add-$theme"
        Invoke-WidgetControl 'preset-confirm'
        Invoke-WidgetControl 'preset-up-4'
        if ((Get-WidgetControl 'preset-edit-3').Current.Name -notmatch '45%') { throw 'Wrong preset order' }
        Invoke-WidgetControl 'preset-remove-3'
        Invoke-WidgetControl 'preset-edit-0'
        Set-EditorText 'preset-input' '35'
        Invoke-WidgetControl 'preset-confirm'
        if ([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -ne $before) { throw 'Preset editor wrote before Save' }
        Show-SettingView 'layout-workspaces'
        Show-SettingView 'layout-tabs'
        foreach($id in 'tabs-stacked','tabs-preview-one','tabs-preview-many','tabs-indicator','tabs-hidden','tabs-stacked','tabs-mica'){
            Invoke-WidgetControl $id
        }
        Save-SettingView 'column-tabs-stacked'
        Invoke-WidgetControl 'nav-windows'
        Get-WidgetControl 'opacity-active' Group | Out-Null
        Save-SettingView 'window-material'
        Show-SettingView 'window-animation'
        Show-SettingView 'window-frame'
        $original=(Get-WidgetControl 'border-inactive').Current.Name
        Invoke-WidgetControl 'border-inactive'
        Invoke-WidgetControl 'color-picker-swatch-3'
        Start-Sleep -Milliseconds 650
        Find-StaticControl Button 'color-picker-confirm' | Out-Null
        if((Find-StaticControl Text 'color-picker-value').Current.Name -ne '#FB7185'){throw 'preset preview'}
        Invoke-WidgetControl 'color-picker-cancel'
        if((Find-StaticControl Button 'border-inactive').Current.Name -ne $original){throw 'cancel changed draft'}
        Invoke-WidgetControl 'border-active'
        Invoke-WidgetControl 'color-picker-swatch-2'
        Invoke-WidgetControl 'color-picker-confirm'
        if((Find-StaticControl Button 'border-active').Current.Name -notmatch '#A78BFA'){throw 'confirm did not update draft'}
        if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -ne $before){throw 'picker wrote before save'}
        Write-Output "PASS $theme border color preview, cancel and confirm"
        if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -match 'mode = "stacked"'){throw 'Preview wrote tabs before save'}
        Invoke-WidgetControl 'nav-desktop'
        Show-SettingView 'desktop-theme'
        Invoke-SettingsControl 'desktop-motion'
        Select-Graphite
        if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -match 'theme = "graphite"'){throw 'Preview wrote theme before save'}
        if ((Find-StaticControl Text 'theme-changes').Current.Name -notmatch '海盐蓝.*石墨紫') { throw 'Missing preset change' }
        Save-SettingView 'theme-graphite'
        Invoke-WidgetControl 'theme-background'
        Invoke-WidgetControl 'color-picker-swatch-1'
        Invoke-WidgetControl 'color-picker-cancel'
        if((Find-StaticControl Button 'theme-background').Current.Name -notmatch '#19181D'){throw 'theme cancel'}
        Invoke-WidgetControl 'theme-restore'
        if((Find-StaticControl Button 'theme-accent').Current.Name -notmatch '#98B4C8'){throw 'restore saved theme'}
        Invoke-WidgetControl 'theme-undo'
        if((Find-StaticControl Button 'theme-accent').Current.Name -notmatch '#B9AFE0'){throw 'undo theme'}
        if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -ne $before){throw 'theme wrote before save'}
        Write-Output "PASS $theme preview, cancel, restore and undo"
        Invoke-WidgetControl 'desktop-panels'
        Invoke-WidgetControl 'panel-compact'
        if((Find-StaticControl Text 'panel-sizes').Current.Name -notmatch '328 px'){throw 'compact volume width'}
        Invoke-WidgetControl 'volume-mute'
        Find-StaticControl Button 'volume-unmute' | Out-Null
        Invoke-WidgetControl 'volume-unmute'
        Invoke-WidgetControl 'panel-reset'
        if((Find-StaticControl Text 'panel-sizes').Current.Name -notmatch '360 px'){throw 'default volume width'}
        Invoke-WidgetControl 'panel-wide'
        Set-SettingSlider 'panel-gap' 12
        $header=(Get-WidgetControl 'panel-header').GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
        if($header.Current.ToggleState -ne [Windows.Automation.ToggleState]::Off){throw 'Popup header should default to hidden'}
        $header.Toggle()
        (Get-WidgetControl 'panel-line').GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
        Start-Sleep -Milliseconds 350
        Save-SettingView 'desktop-panels'
        if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -ne $before){throw 'panel preview wrote before save'}
        Write-Output "PASS $theme panel widths, preview, reset and local mute"
        Invoke-WidgetControl 'desktop-launcher'
        Invoke-WidgetControl 'sample-calculator'
        (Get-WidgetControl 'launcher-icons').GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
        Start-Sleep -Milliseconds 500
        Save-SettingView 'desktop-launcher'
        Invoke-WidgetControl 'desktop-presets'
        Get-WidgetControl 'preset-export' Button | Out-Null
        Get-WidgetControl 'preset-open' Button | Out-Null
        Save-SettingView 'desktop-presets'
        Invoke-WidgetControl 'nav-bar'
        Save-SettingView 'bar-layout'
        if(Find-WidgetControl $root 'widget-gap'){throw 'Unexpected inline editor'}
        # The selected clock exposes the same ContextMenu through UIA and Shift+F10.
        Invoke-WidgetControl 'widget-menu'
        Get-WidgetControl 'widget-menu-panels' MenuItem | Out-Null
        if((Get-WidgetControl 'widget-menu-right' MenuItem).Current.IsEnabled){throw 'Current lane should be disabled'}
        Save-Window "bar-context-menu-$theme"
        Invoke-WidgetControl 'widget-menu-settings' MenuItem
        Get-WidgetControl 'widget-panels' | Out-Null
        Invoke-WidgetControl 'widget-done'
        Show-SettingView 'bar-permissions'
        Invoke-WidgetControl 'bar-layout'
        Invoke-WidgetControl 'bar-title'
        Invoke-WidgetControl 'title-sidebar'
        Save-SettingView 'bar-title'
        Invoke-WidgetControl 'widget-done'
        Invoke-WidgetControl 'bar-appearance'
        Invoke-WidgetControl 'bar-floating'
        Get-WidgetControl 'bar-margin' Group | Out-Null
        Get-WidgetControl 'bar-radius' Group | Out-Null
        Save-SettingView 'bar-appearance'
        Invoke-WidgetControl 'bar-layout'
        Invoke-WidgetControl 'bar-build'
        Invoke-WidgetControl 'widget-right'
        Save-SettingView 'bar-build'
        Invoke-WidgetControl 'widget-done'
        if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -match '"build"'){throw 'Build preview wrote configuration'}
        Invoke-WidgetControl 'bar-volume'
        Invoke-WidgetControl 'widget-done'
        Invoke-WidgetControl 'widget-menu'
        Invoke-WidgetControl 'widget-menu-right' MenuItem
        Invoke-WidgetControl 'bar-clock'
        Invoke-WidgetControl 'widget-middle'
        Invoke-WidgetControl 'widget-earlier'
        Get-WidgetControl 'widget-gap' Group | Out-Null
        Set-SettingSlider 'widget-gap' 8
        Get-WidgetControl 'widget-radius' Group | Out-Null
        Set-SettingSlider 'widget-radius' 8
        $original=(Get-WidgetControl 'widget-background').Current.Name
        Invoke-WidgetControl 'widget-background'
        Set-EditorText 'color-picker-hex' '123X'
        if ((Get-WidgetControl 'color-picker-confirm').Current.IsEnabled) {throw 'Invalid color accepted'}
        Set-EditorText 'color-picker-hex' ' #aB73ef '
        if ((Find-StaticControl Text 'color-picker-value').Current.Name -ne '#AB73EF') {throw 'Hex preview failed'}
        Save-Window "bar-clock-hex-$theme"
        Invoke-WidgetControl 'color-picker-cancel'
        Get-WidgetControl 'widget-done' | Out-Null
        if((Get-WidgetControl 'widget-background').Current.Name -ne $original){throw 'Cancelled widget color changed draft'}
        Invoke-WidgetControl 'widget-background'
        Invoke-WidgetControl 'color-picker-swatch-7'
        if ((Get-WidgetControl 'color-picker-hex' Edit).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value -ne '#414855') {throw 'Preset did not update hex'}
        Set-EditorText 'color-picker-hex' 'ac37be'
        Start-Sleep -Milliseconds 600
        if((Find-StaticControl Text 'color-picker-value').Current.Name -ne '#AC37BE'){throw 'Widget color preview'}
        Save-Window "bar-clock-color-$theme"
        Invoke-WidgetControl 'color-picker-confirm'
        if((Find-StaticControl Button 'widget-background').Current.Name -notmatch '#AC37BE'){throw 'Widget color'}
        Save-SettingView 'bar-clock'
        Invoke-WidgetControl 'widget-done'
        Invoke-WidgetControl 'bar-clock'
        if((Get-WidgetControl 'widget-background').Current.Name -notmatch '#AC37BE'){throw 'Color lost after dismissing dialog'}
        Invoke-WidgetControl 'widget-done'
        if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -match 'widget_styles'){throw 'Preview wrote widget styles before save'}
        Write-Output "PASS $theme move, reorder and style clock"
        Invoke-WidgetControl 'nav-windows'
        Invoke-WidgetControl 'window-frame'
        Invoke-WidgetControl 'settings-save'
        $shell=[IO.File]::ReadAllText($env:LATTIDE_CONFIG)
        if($shell -notmatch '(?m)^width_presets\s*=\s*\[\s*35,\s*50,\s*67,\s*100\s*\]'){throw 'Missing saved width presets'}
        Write-Output "PASS $theme column width list, slider, input, cancel, reorder and save"
        if($shell -notmatch 'active_border = "#A78BFA"' -or $shell -match '#FB7185'){throw 'saved colors'}
        if($shell -notmatch 'title_action = "sidebar"'){throw 'Missing title click behavior'}
        if($shell -notmatch '(?m)^widgets = \[[^\]]*"build"'){throw 'Missing build status widget'}
        if($shell -notmatch '(?m)^widgets = \[[^\]]*"volume"'){throw 'Missing right-side volume widget'}
        if($shell -notmatch 'widgets_middle = \["clock", "title"\]' -or $shell -notmatch '(?s)widget_styles.*clock.*gap = 8.*radius = 8.*background = "#AC37BE"'){throw 'Widget edits missing'}
        if($shell -notmatch '(?s)\[panels\].*width = "wide"' -or $shell -notmatch 'show_header = true' -or $shell -notmatch 'accent_line = true' -or $shell -notmatch 'gap = 12'){throw 'Missing panel settings'}
        if($shell -notmatch 'window_motion\s*=\s*false'){throw 'Missing motion preference'}
        if($shell -notmatch 'theme = "graphite"'){throw 'Missing saved preset'}
        if($shell -notmatch 'bar_floating = true' -or $shell -notmatch 'launcher_icons = true'){throw 'shell preferences'}

        if($shell -notmatch '(?s)\[tabs\].*mode = "stacked"' -or $shell -notmatch 'backdrop = "mica"'){throw 'Missing column style'}
        Write-Output "PASS $theme tab preview and saved layout"
        Set-SettingSlider 'corner-radius' 19
        if((Find-StaticControl Text 'window-preview-status').Current.Name -notmatch '19 px'){throw 'radius preview'}
        if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -match 'corner_radius = 19'){throw 'preview wrote config'}
        Save-SettingView 'window-radius'
        Invoke-WidgetControl 'settings-reload'
        Invoke-DialogAction 'settings-discard' 'confirm'
        Invoke-WidgetControl 'nav-rules'
        Show-SettingView 'rules-auto'
        Invoke-WidgetControl 'auto-add'
        Set-EditorText 'auto-name' 'Dev'
        foreach ($member in 'alpha.exe','beta.exe') {
            Set-EditorText 'auto-exe' $member
            Invoke-WidgetControl 'auto-append'
        }
        Invoke-WidgetControl 'group-stack'
        Invoke-WidgetControl 'member-up-1'
        Save-SettingView 'auto-dialog'
        Invoke-WidgetControl 'auto-confirm'
        Save-SettingView 'auto-groups'
        Invoke-WidgetControl 'auto-edit-0'
        Invoke-WidgetControl 'member-first'
        Invoke-WidgetControl 'auto-cancel'
        Show-SettingView 'rules-groups'
        Invoke-WidgetControl 'group-edit-0'
        Get-WidgetControl 'apps' Edit | Out-Null
        Save-SettingView 'group-match'
        Invoke-WidgetControl 'rule-effects'
        Invoke-WidgetControl 'material-inactive-mica'
        Save-SettingView 'group-effects'
        Invoke-WidgetControl 'rule-confirm'
        Invoke-WidgetControl 'rules-apps'
        Save-SettingView 'rules-apps'
        Invoke-WidgetControl 'rule-add'
        Invoke-WidgetControl 'rule-cancel'
        if(Find-WidgetControl $root 'rule-edit-2'){throw 'Cancelled rule was inserted'}
        Invoke-WidgetControl 'rule-edit-1'
        Get-WidgetControl 'exe' Edit | Out-Null
        Save-SettingView 'rule-opening'
        Invoke-WidgetControl 'rule-effects'
        Invoke-WidgetControl 'material-active-mica'
        Save-SettingView 'rule-effects'
        Invoke-WidgetControl 'rule-confirm'
        if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -ne $shell){throw 'Dialog confirmation wrote configuration'}
        Invoke-WidgetControl 'settings-save'
        $saved=[IO.File]::ReadAllText($env:LATTIDE_CONFIG)
        if($saved -notmatch '(?s)inactive_backdrop = "mica".*WindowsTerminal.exe.*active_backdrop = "mica"'){throw "save"}
        if($saved -notmatch '(?s)\[\[window_groups\]\].*beta.exe.*alpha.exe' -or $saved -notmatch 'tabbed = false'){throw 'Automatic group missing'}
        Write-Output "PASS $theme settings and per-app save"

        # Exercise editors on unsaved templates. Never start or authorize code.
        Invoke-WidgetControl 'nav-bar'
        foreach($id in 'bar-library','library-builtins','library-templates','custom-counter','custom-manage','custom-panel','node-edit-1','node-style','node-confirm','custom-actions','custom-data','custom-script-tab'){
            Show-SettingView $id
        }
        Show-SettingView 'custom-script-help'
        foreach($id in 'bar-layout','bar-library','custom-export'){
            if(Find-WidgetControl $root $id){throw "Unexpected detail control: $id"}
        }
        Invoke-WidgetControl 'nav.back'
        Invoke-WidgetControl 'bar-library'
        Show-SettingView 'library-mine'
        Invoke-WidgetControl 'library-templates'
        Invoke-WidgetControl 'custom-tsx'
        Save-SettingView 'tsx-properties'
        Show-SettingView 'tsx-show-popup'
        Show-SettingView 'tsx-show-sidebar'
        Invoke-WidgetControl 'tsx-show-bar'
        Invoke-WidgetControl 'custom-actions'
        Save-SettingView 'tsx-actions'
        Invoke-WidgetControl 'custom-data'
        Save-SettingView 'tsx-data'
        if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -ne $saved){throw 'Template previews wrote configuration'}
        Invoke-WidgetControl 'settings-reload'
        Invoke-DialogAction 'settings-discard' 'confirm'
        Save-ShortcutView
        Save-CompactViews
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
