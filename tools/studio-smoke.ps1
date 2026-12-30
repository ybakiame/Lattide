param(
    [Parameter(Mandatory=$true)][string]$Bin,
    [string]$Screenshots
)
$ErrorActionPreference = 'Stop'
$Bin = (Resolve-Path -LiteralPath $Bin).ProviderPath
. "$PSScriptRoot/test-windows.ps1"
. "$PSScriptRoot/test-ui.ps1"
. "$PSScriptRoot/test-widget.ps1"
if (!$Screenshots) {
    $Screenshots = Join-Path $PSScriptRoot '../.tmp/artifacts/screenshots/studio'
}
[void][IO.Directory]::CreateDirectory($Screenshots)
$Screenshots = (Resolve-Path -LiteralPath $Screenshots).ProviderPath
$exe = Join-Path $Bin 'lattide-settings.exe'

function Get-TestWindow($process, [string]$firstControl) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while ($timer.Elapsed.TotalSeconds -lt 12) {
        if ($process.HasExited) { throw "Application exited before $firstControl" }
        $process.Refresh()
        if ($process.MainWindowHandle -ne [IntPtr]::Zero) {
            $window = [Windows.Automation.AutomationElement]::FromHandle($process.MainWindowHandle)
            if ($window.Current.ProcessId -ne $process.Id) { throw 'Window owner mismatch' }
            if (Find-WidgetControl $window $firstControl) { return $window }
        }
        Start-Sleep -Milliseconds 150
    }
    throw "No test window with $firstControl"
}

function Close-TestWindow($process) {
    if ($process -and !$process.HasExited) {
        [void]$process.CloseMainWindow()
        if (!$process.WaitForExit(4000)) {
            $process.Kill()
            $process.WaitForExit()
            throw "Test window did not close normally"
        }
    }
}

function Wait-PreviewText([string]$expected) {
    Wait-Condition {
        try {
            $label = Find-StaticControl Text 'widget-text'
            $label.Current.Name -eq $expected
        } catch {
            if ($_.Exception.Message -like 'Missing *' -or $_.Exception.GetBaseException() -is [Windows.Automation.ElementNotAvailableException]) { return $false }
            throw
        }
    } $expected
}

# A frame refresh can replace the slider's UIA subtree between reads.
function Set-PreviewTarget([int]$value) {
    Wait-Condition {
        try {
            Set-SettingSlider 'widget-setting-2' $value
            return $true
        } catch {
            if ($_.Exception.GetBaseException() -is [Windows.Automation.ElementNotAvailableException]) { return $false }
            throw
        }
    } "preview target $value"
}

function Get-StudioGrant {
    (Find-StaticControl Button 'studio-enable').GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
}

function Get-LaunchedStudio($settings) {
    $found = @{}
    Wait-Condition {
        if ($settings.HasExited) { throw 'Settings exited while opening studio' }
        $child = Get-CimInstance Win32_Process -Filter "Name='lattide-settings.exe' AND ParentProcessId=$($settings.Id)" |
            Where-Object { $_.ExecutablePath -eq $exe -and $_.CommandLine -match '\s--studio\s+pulse\s*$' } |
            Select-Object -First 1
        if (!$child) { return $false }
        $found.process = Get-Process -Id $child.ProcessId -ErrorAction SilentlyContinue
        $null -ne $found.process -and $found.process.Path -eq $exe
    } 'saved pulse studio launched by settings'
    return $found.process
}

# Only operate on our own windows, a fresh private config and its saved widget.
$oldConfig = $env:LATTIDE_CONFIG
$oldAppearance = $env:LATTIDE_APPEARANCE
try {
    foreach ($theme in 'light','dark') {
        $env:LATTIDE_APPEARANCE = $theme
        $temp = Join-Path $env:TEMP ("lattide-studio-" + [guid]::NewGuid())
        [void][IO.Directory]::CreateDirectory($temp)
        $env:LATTIDE_CONFIG = Join-Path $temp 'settings.toml'
        $studio = $settings = $null
        try {
            $studio = Start-Process $exe -ArgumentList '--studio' -WorkingDirectory $Bin -PassThru
            $root = Get-TestWindow $studio 'tsx-run'
            $h = $studio.MainWindowHandle
            $before = [IO.File]::ReadAllText($env:LATTIDE_CONFIG)
            if ((Get-StudioGrant).Current.ToggleState -ne [Windows.Automation.ToggleState]::Off) { throw 'New widget already enabled' }
            if (Find-WidgetControl $root 'studio-version') { throw 'File list mixed with project properties' }
            if (Find-WidgetControl $root 'tsx-click') { throw 'Gestures visible before preview' }
            Get-WidgetControl 'studio-current-file' Text | Out-Null
            if (Find-WidgetControl $root 'studio-source-find') { throw 'Find should start closed' }
            Save-Window "studio-files-$theme"
            Invoke-WidgetControl 'studio-properties'
            Get-WidgetControl 'studio-version' Edit | Out-Null
            foreach ($id in 'studio-desktop','studio-system','studio-feed','studio-media','studio-actions') {
                Get-WidgetControl $id | Out-Null
            }
            Save-Window "studio-properties-$theme"
            Invoke-WidgetControl 'studio-files'
            Invoke-WidgetControl 'studio-readme'
            Get-WidgetControl 'markdown-source' | Out-Null
            Save-Window "studio-blocks-$theme"
            Invoke-WidgetControl 'markdown-source'
            Get-WidgetControl 'studio-current-file' Text | Out-Null
            Save-Window "studio-md-source-$theme"
            Invoke-WidgetControl 'markdown-read'
            Save-Window "studio-md-read-$theme"
            Invoke-WidgetControl 'studio-manifest'
            Save-Window "studio-manifest-$theme"
            Invoke-WidgetControl 'studio-entry'
            Invoke-WidgetControl 'studio-reload'
            Invoke-WidgetControl 'tsx-run'
            Invoke-WidgetControl 'tsx-show-popup'
            Wait-PreviewText '今日进度 · 0 / 8'
            $add = Find-StaticControl Button 'widget-action'
            if ($add.Current.Name -ne '完成一次') { throw 'Wrong preview action' }
            $add.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
            Wait-PreviewText '今日进度 · 1 / 8'
            $first = (Get-WidgetControl 'tsx-click').Current.BoundingRectangle
            foreach ($id in 'tsx-right','tsx-middle','tsx-scroll-up','tsx-scroll-down') {
                $rect = (Get-WidgetControl $id).Current.BoundingRectangle
                if ([Math]::Abs($first.Top - $rect.Top) -gt 1) { throw "Gesture button wrapped: $id" }
            }
            Save-Window "studio-popup-$theme"
            Invoke-WidgetControl 'studio-reference'
            if (Find-WidgetControl $root 'tsx-stop') { throw 'Preview controls leaked into reference' }
            Save-Window "studio-reference-$theme"
            Invoke-WidgetControl 'studio-preview'
            Wait-PreviewText '今日进度 · 1 / 8'
            Invoke-WidgetControl 'tsx-show-sidebar'
            Wait-PreviewText '潮汐计数'
            Save-Window "studio-sidebar-$theme"
            if ([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -ne $before) { throw 'Preview modified disk' }

            (Get-StudioGrant).Toggle()
            Wait-Condition { (Get-StudioGrant).Current.ToggleState -eq [Windows.Automation.ToggleState]::On } 'explicit desktop grant'
            Invoke-WidgetControl 'studio-save'
            Wait-Condition {
                $saved = [IO.File]::ReadAllText($env:LATTIDE_CONFIG)
                $saved -match '(?m)^script_enabled\s*=\s*true\s*$' -and $saved -match '(?m)^\[custom_widgets\.extension\]' -and
                    [regex]::Matches($saved,'(?m)^\[\[custom_widgets\]\]').Count -eq 1
            } 'saved TSX instance and grant'
            Close-TestWindow $studio
            $studio = $null

            $settings = Start-Process $exe -WorkingDirectory $Bin -PassThru
            $root = Get-TestWindow $settings 'nav-bar'
            $h = $settings.MainWindowHandle
            Invoke-WidgetControl 'nav-bar'
            Invoke-WidgetControl 'bar-layout'
            Invoke-WidgetControl 'bar-custom-0'
            Get-WidgetControl 'widget-edit' | Out-Null
            Save-Window "parameters-top-$theme"
            if (Find-WidgetControl $root 'widget-background') { throw 'Generic style leaked to TSX' }
            Invoke-WidgetControl 'tsx-run'
            Invoke-WidgetControl 'tsx-show-popup'
            Wait-PreviewText '今日进度 · 0 / 8'
            Invoke-WidgetControl 'widget-action'
            Wait-PreviewText '今日进度 · 1 / 8'
            Set-PreviewTarget 6
            Wait-PreviewText '今日进度 · 1 / 6'
            Set-EditorScroll 100
            Save-Window "parameters-$theme"
            Invoke-WidgetControl 'widget-settings-reset'
            Wait-PreviewText '今日进度 · 1 / 8'
            Set-PreviewTarget 7
            Invoke-WidgetControl 'tsx-stop'
            Invoke-WidgetControl 'widget-done'
            Invoke-WidgetControl 'settings-save'
            $saved = [IO.File]::ReadAllText($env:LATTIDE_CONFIG)
            if ($saved -notmatch '(?m)^target\s*=\s*7' -or $saved -notmatch '(?m)^script_enabled\s*=\s*true') { throw 'Settings or grant missing' }
            Write-Output "PASS $theme dynamic settings, preview state, defaults and authorization"
            Invoke-WidgetControl 'bar-custom-0'
            Invoke-WidgetControl 'widget-edit'
            Invoke-WidgetControl 'custom-studio'
            $studio = Get-LaunchedStudio $settings
            $root = Get-TestWindow $studio 'tsx-run'
            $h = $studio.MainWindowHandle
            if ((Get-StudioGrant).Current.ToggleState -ne [Windows.Automation.ToggleState]::On) { throw 'Saved grant not restored' }
            Save-Window "studio-reopened-$theme"
            Invoke-WidgetControl 'tsx-run'
            Invoke-WidgetControl 'tsx-stop'
            Get-WidgetControl 'tsx-run' | Out-Null
            if (Find-WidgetControl $root 'tsx-click') { throw 'Gestures remained after preview stopped' }
            Write-Output "PASS $theme studio preview, popup callback, sidebar, explicit grant, save and reopen from settings"
        } finally {
            try { Close-TestWindow $studio } finally {
                try { Close-TestWindow $settings } finally {
                    Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
                }
            }
        }
    }
} finally {
    $env:LATTIDE_CONFIG = $oldConfig
    $env:LATTIDE_APPEARANCE = $oldAppearance
}
