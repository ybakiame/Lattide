param([Parameter(Mandatory=$true)][string]$Bin,[Parameter(Mandatory=$true)][string]$Screenshots)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/test-ui.ps1"
. "$PSScriptRoot/test-widget.ps1"
[void][IO.Directory]::CreateDirectory($Screenshots)
$work=Join-Path $env:TEMP ("lattide-settings-"+[guid]::NewGuid())
[void][IO.Directory]::CreateDirectory($work)
$exe=Join-Path $work 'lattide-settings.exe'
$original=$env:LATTIDE_CONFIG
$appearance=$env:LATTIDE_APPEARANCE
function Capture-Page([string]$name) {
    Start-Sleep -Milliseconds 200
    Save-Window "$theme-$name"
    Write-Output "Captured $theme-$name"
}
function Wait-WidgetSyntax {
    $timer=[Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 120
        $status=(Get-WidgetControl 'tsx-log' Text).Current.Name
        if($timer.Elapsed.TotalSeconds -gt 8){throw "TSX syntax check: $status"}
    } until ($status -eq '语法检查通过')
}
function Resize-Settings([int]$width) {
    $scale=[Shot]::GetDpiForWindow($h)/96.0
    if(![Shot]::SetWindowPos($h,[IntPtr]::Zero,0,0,[int]($scale*$width),[int]($scale*760),0x16)){throw "Resize"}
    Start-Sleep -Milliseconds 360
}
try {
    Copy-Item -LiteralPath (Join-Path $Bin 'lattide-settings.exe') -Destination $exe
    Copy-Item -LiteralPath (Join-Path $Bin 'lattide-ext.exe') -Destination $work
    Copy-Item -LiteralPath (Join-Path $Bin 'lattide-tsx.exe') -Destination $work
    foreach($theme in 'light','dark'){
      foreach($percent in 100,125){
        $env:LATTIDE_APPEARANCE=$theme
        $env:LATTIDE_CONFIG=Join-Path $work "$theme.toml"
        $sample=[IO.File]::ReadAllText((Join-Path $PSScriptRoot '../lattide.toml'))
        $sample='widget_sources = ["local.ci","local.monitor","local.notes"]'+"`n"+$sample.Replace('workspace_names = []','workspace_names = ["开发","设计系统与跨平台交互测试记录归档","沟通"]').Replace('workspace_layouts = []','workspace_layouts = ["inherit","paged","adaptive"]')
        $sample=$sample.Replace("text_percent = 100","text_percent = $percent")
        [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$sample)
        $p=Start-Process -FilePath $exe -WorkingDirectory $work -PassThru
        try {
            $timer=[Diagnostics.Stopwatch]::StartNew()
            do {
                Start-Sleep -Milliseconds 150
                $p.Refresh()
                if($p.HasExited -or $timer.Elapsed.TotalSeconds -gt 12){throw 'Settings window missing'}
                $h=$p.MainWindowHandle
            }until($h -ne [IntPtr]::Zero)
            Start-Sleep -Milliseconds 750
            $root=[Windows.Automation.AutomationElement]::FromHandle($h)
            Resize-Settings 1024
            if($percent -eq 125) {
                Invoke-SettingsControl 'layout-workspaces'
                Capture-Page 'large'
                Resize-Settings 390
                Capture-Page 'narrow-workspaces'
                $entry=Find-WidgetControl $root 'nav.menu'
                Write-Output "Narrow navigation $($entry.Current.ControlType.ProgrammaticName) $($entry.GetSupportedPatterns().ProgrammaticName)"
                if ((Find-WidgetControl $root 'nav-layout') -and !(Find-WidgetControl $root 'nav-layout').Current.IsOffscreen) {throw 'Unexpected visible sidebar'}
                $entry.SetFocus()
                Invoke-SettingsControl 'nav.menu'
                Get-WidgetControl 'menu.nav-shortcuts' MenuItem | Out-Null
                Invoke-WidgetControl 'menu.settings-quit' MenuItem
                Capture-Page 'narrow-exit'
                Invoke-DialogAction 'settings-exit' 'cancel'
                Write-Output "Focus after compact cancel $([Windows.Automation.AutomationElement]::FocusedElement.Current.AutomationId)"
                Invoke-SettingsControl 'workspace-edit-1'
                Capture-Page 'narrow-edit'
                Invoke-SettingsControl 'workspace-cancel'
                Invoke-SettingsControl 'nav.menu'
                Invoke-WidgetControl 'menu.nav-windows' MenuItem
                Capture-Page 'narrow-material'
                Invoke-SettingsControl 'window-animation'
                Capture-Page 'narrow-timing'
                Resize-Settings 1024
                Invoke-SettingsControl 'nav-desktop'
                Resize-Settings 390
                Capture-Page 'narrow-theme'
                Resize-Settings 1024
                Invoke-SettingsControl 'nav-rules'
                Resize-Settings 390
                Invoke-SettingsControl 'rule-edit-1'
                Capture-Page 'narrow-rule'
                Invoke-SettingsControl 'rule-effects'
                Capture-Page 'narrow-effects'
                Invoke-SettingsControl 'rule-cancel'
                Resize-Settings 1024
                Invoke-SettingsControl 'nav-bar'
                Resize-Settings 390
                Capture-Page 'narrow-board'
                Invoke-SettingsControl 'bar-clock'
                Capture-Page 'narrow-widget-dialog'
                Invoke-SettingsControl 'widget-done'
                Invoke-SettingsControl 'bar-permissions'
                Invoke-SettingsControl 'custom-external'
                Invoke-SettingsControl 'custom-revoke-0'
                Capture-Page 'narrow-permissions'
                Invoke-SettingsControl 'bar-library'
                Capture-Page 'narrow-library'
                Invoke-SettingsControl 'library-templates'
                Invoke-SettingsControl 'custom-counter'
                Capture-Page 'narrow-widget'
                Set-EditorText 'custom-name' '研发环境监控计数器'
                Invoke-SettingsControl 'custom-data'
                Set-EditorText 'custom-source' 'local.123'
                Capture-Page 'narrow-source'
                Invoke-SettingsControl 'custom-manage'
                Capture-Page 'narrow-manage'
                Invoke-SettingsControl 'custom-remove'
                Capture-Page 'narrow-delete'
                Invoke-DialogAction 'custom-delete-dialog' 'cancel'
                Invoke-SettingsControl 'nav.back'
                Capture-Page 'narrow-return'
                Invoke-SettingsControl 'bar-layout'
                Capture-Page 'narrow-custom-board'
                if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -ne $sample){throw 'Draft wrote to disk'}
                continue
            }
            Capture-Page 'layout'
            Get-WidgetControl 'nav-shortcuts' | Out-Null
            (Get-WidgetControl 'settings-quit').SetFocus()
            Invoke-SettingsControl 'settings-quit'
            Capture-Page 'exit'
            Invoke-DialogAction 'settings-exit' 'cancel'
            Write-Output "Focus after sidebar cancel $([Windows.Automation.AutomationElement]::FocusedElement.Current.AutomationId)"
            Invoke-SettingsControl 'nav.toggle'
            Capture-Page 'collapsed'
            Invoke-SettingsControl 'nav.toggle'
            Invoke-SettingsControl 'layout-workspaces'
            Capture-Page 'workspaces'
            Invoke-SettingsControl 'workspace-edit-0'
            Set-EditorText 'workspace-name' ' 开发'
            if((Get-WidgetControl 'workspace-confirm').Current.IsEnabled){throw 'Invalid name accepted'}
            Capture-Page 'invalid'
            Set-EditorText 'workspace-name' '代码审查'
            Invoke-SettingsControl 'workspace-confirm'
            Capture-Page 'draft'
            Invoke-SettingsControl 'nav-desktop'
            Capture-Page 'theme'
            Invoke-SettingsControl 'desktop-motion'
            Capture-Page 'motion'
            Select-Graphite
            Capture-Page 'graphite'
            Invoke-WidgetControl 'theme-undo'
            Set-EditorScroll 0
            Invoke-SettingsControl 'nav-windows'
            Invoke-SettingsControl 'window-animation'
            Invoke-SettingsControl 'focus-timing'
            Capture-Page 'timing'
            Invoke-SettingsControl 'nav-bar'
            Capture-Page 'arrange'
            Invoke-SettingsControl 'bar-library'
            Capture-Page 'library'
            Set-EditorText 'library-search' 'no-such-widget'
            Capture-Page 'empty'
            Invoke-SettingsControl 'library-recover'
            Invoke-SettingsControl 'bar-permissions'
            Capture-Page 'permissions'
            Invoke-SettingsControl 'custom-external'
            Invoke-SettingsControl 'custom-revoke-0'
            Capture-Page 'paused'
            if ((Get-WidgetControl 'custom-revoke-0').Current.Name -notmatch '恢复授权') {throw 'Missing restore'}
            Invoke-SettingsControl 'custom-external'
            Invoke-SettingsControl 'custom-revoke-0'
            Invoke-SettingsControl 'settings-reload'
            Capture-Page 'discard'
            Invoke-DialogAction 'settings-discard' 'cancel'
            Invoke-SettingsControl 'nav.back'
            Capture-Page 'history'
            if([IO.File]::ReadAllText($env:LATTIDE_CONFIG) -ne $sample){throw 'Draft wrote to disk'}
            Invoke-SettingsControl 'settings-save'
            $written=[IO.File]::ReadAllText($env:LATTIDE_CONFIG)
            if(!$written.Contains('代码审查') -or !$written.Contains('local.ci')){throw 'Save did not retain restored source and workspace edit'}
            Invoke-SettingsControl 'settings-reload'
            Capture-Page 'saved'
            if($written -notmatch 'window_motion\s*=\s*false'){throw 'Missing motion preference'}
            Invoke-SettingsControl 'nav-bar'
            Invoke-SettingsControl 'bar-library'
            Invoke-SettingsControl 'library-templates'
            Invoke-SettingsControl 'custom-monitor'
            Invoke-SettingsControl 'nav.back'
            Invoke-SettingsControl 'custom-tsx'
            Wait-WidgetSyntax
            Capture-Page 'editor'
            Invoke-SettingsControl 'nav.back'
            Invoke-SettingsControl 'library-mine'
            Capture-Page 'mine'
            Invoke-SettingsControl 'library-edit-1'
            Invoke-SettingsControl 'nav.back'
            Get-WidgetControl 'library-edit-1' | Out-Null
            if(Find-WidgetControl $root 'library-clock'){throw 'Lost library filter'}
            Invoke-SettingsControl 'nav.forward'
            Get-WidgetControl 'custom-select' ComboBox | Out-Null
            Wait-WidgetSyntax
            Capture-Page 'forward'
        } finally {
            if(!$p.HasExited){[void]$p.CloseMainWindow(); if(!$p.WaitForExit(4500)){throw 'Test window did not close'}}
        }
      }
      $sample=$sample.Replace('text_percent = 125','text_percent = 100')
      [IO.File]::WriteAllText($env:LATTIDE_CONFIG,$sample)
      $p=Start-Process -FilePath $exe -ArgumentList '--center' -WorkingDirectory $work -PassThru
      try {
          $timer=[Diagnostics.Stopwatch]::StartNew()
          do {
              Start-Sleep -Milliseconds 150
              $p.Refresh()
              if($p.HasExited -or $timer.Elapsed.TotalSeconds -gt 12){throw 'Control center missing'}
              $h=$p.MainWindowHandle
          }until($h -ne [IntPtr]::Zero)
          Start-Sleep -Milliseconds 750
          $root=[Windows.Automation.AutomationElement]::FromHandle($h)
          Find-StaticControl Button 'center-settings' | Out-Null
          foreach($id in 'volume-slider','volume-level','volume-status'){
              if(Find-WidgetControl $root $id){throw "Unexpected $id in control center"}
          }
          Capture-Page 'center'
      } finally {
          if(!$p.HasExited){[void]$p.CloseMainWindow(); if(!$p.WaitForExit(4500)){throw 'Test center did not close'}}
      }
    }
} finally {
    $env:LATTIDE_CONFIG=$original
    $env:LATTIDE_APPEARANCE=$appearance
    Remove-Item -LiteralPath $work -Recurse -Force
}
