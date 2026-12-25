param([Parameter(Mandatory=$true)][string]$Bin,[string]$Screenshots)
$ErrorActionPreference='Stop'
. "$PSScriptRoot/test-ui.ps1"
$oldConfig=$env:LATTIDE_CONFIG
$oldTheme=$env:LATTIDE_APPEARANCE
$oldUser=$env:APPDATA
$oldShared=$env:PROGRAMDATA
$dir=Join-Path $env:TEMP ("lattide-links-"+[guid]::NewGuid())
$menu=Join-Path $dir 'Microsoft/Windows/Start Menu/Programs'
$null=New-Item -Type Directory -Path $menu -Force
try{
    $shell=New-Object -ComObject WScript.Shell
    foreach($app in 'notepad','calc','cmd','mspaint','charmap','control','mstsc','regedit','explorer'){
        $link=$shell.CreateShortcut((Join-Path $menu "$app.lnk"))
        $link.TargetPath=(Get-Command "$app.exe").Source
        $link.Save()
    }
    $env:APPDATA=$dir
    $env:PROGRAMDATA=Join-Path $dir 'shared'
    $env:LATTIDE_CONFIG=Join-Path $dir 'sample.toml'
    foreach($theme in 'light','dark'){
        $env:LATTIDE_APPEARANCE=$theme
        foreach($icons in 'false','true'){
            'gap = 6','column_width = 50','bar = true',"launcher_icons = $icons" | Set-Content -LiteralPath $env:LATTIDE_CONFIG -Encoding ASCII
            $p=Start-Process "$Bin\lattide-settings.exe" -ArgumentList '--launcher' -PassThru
            try{
                $timer=[Diagnostics.Stopwatch]::StartNew()
                do{
                    Start-Sleep -Milliseconds 100
                    $p.Refresh()
                    $h=$p.MainWindowHandle
                    if($p.HasExited -or $timer.Elapsed.TotalSeconds -gt 10){throw 'launcher failed'}
                }until($h -ne [IntPtr]::Zero)
                Start-Sleep -Milliseconds 950
                $root=[Windows.Automation.AutomationElement]::FromHandle($h)
                Find-Control Button 'calc'|Out-Null
                Save-Window "apps-$icons-$theme"
                $next=Find-StaticControl Button 'launcher-next'
                $next.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
                Start-Sleep -Milliseconds 350
                Find-Control Button 'regedit'|Out-Null
                $prev=Find-StaticControl Button 'launcher-prev'
                $prev.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
                Start-Sleep -Milliseconds 350
                Find-Control Button 'calc'|Out-Null
                $inputField=Find-StaticControl Edit 'launcher-query'
                $inputField.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue('note')
                Start-Sleep -Milliseconds 400
                $first=Find-StaticControl Button 'app-first'
                if($first.Current.Name -ne 'notepad'){throw 'Filtered result did not update'}
                Save-Window "apps-search-$icons-$theme"
                if($Screenshots -and $icons -eq 'true'){
                    # A fallback letter tile matches the inset colour in the
                    # search box. A rendered notepad icon has several colours.
                    $image=[Drawing.Bitmap]::FromFile((Join-Path $Screenshots "apps-search-$icons-$theme.png"))
                    try{
                        $scale=[Shot]::GetDpiForWindow($h)/96.0
                        $colors=New-Object 'System.Collections.Generic.HashSet[int]'
                        foreach($y in 116..139){
                            foreach($x in 28..51){
                                $px=$image.GetPixel([int]($x*$scale),[int]($y*$scale))
                                if($px.B -gt $px.R+32){$null=$colors.Add($px.ToArgb())}
                            }
                        }
                        if($colors.Count -lt 4){throw 'missing native icon after filtering'}
                    }finally{$image.Dispose()}
                }
                Write-Output "PASS launcher $theme icons=$icons pagination and filter"
            }finally{
                if(!$p.HasExited){$p.CloseMainWindow()|Out-Null; if(!$p.WaitForExit(2500)){$p.Kill()}}
            }
        }
    }
}finally{
    $env:APPDATA=$oldUser
    $env:PROGRAMDATA=$oldShared
    $env:LATTIDE_CONFIG=$oldConfig
    $env:LATTIDE_APPEARANCE=$oldTheme
    Remove-Item -Recurse -Force -LiteralPath $dir
}
