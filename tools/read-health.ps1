# Read complete samples in rotation order. Never edit the running manager's log.
param([Parameter(Mandatory)][string]$Path)
$ErrorActionPreference='Stop'
$previous=[IO.Path]::ChangeExtension($Path,'previous.csv')
foreach($file in @($previous,$Path)){
    if(!(Test-Path -LiteralPath $file)){continue}
    foreach($row in (Import-Csv -LiteralPath $file)){
        if($row.cpu_ms -notmatch '^\d+$'){continue}
        # An interrupted append can leave a zero-filled tail before the next
        # process starts. Only accept a complete first sample after that gap.
        if($row.event -eq 'sample' -and $row.uptime_s -eq '0' -and $row.unix -match '^\x00+\d+$'){
            $row.unix=$row.unix.TrimStart([char]0)
        }
        if($row.event -notin 'sample','resume','stop' -or
            "$($row.unix),$($row.pid),$($row.uptime_s),$($row.windows),$($row.working_set_bytes),$($row.handles),$($row.gdi),$($row.user)" -notmatch '^\d+(,\d+){7}$'){
            throw "Invalid health record in $file"
        }
        $row
    }
}
