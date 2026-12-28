# Exercise a real reader with isolated input, without starting the manager.
param([Parameter(Mandatory=$true)][string]$Bin)
$ErrorActionPreference='Stop'
$Bin=(Resolve-Path -LiteralPath $Bin).ProviderPath
$old=$env:LATTIDE_CONFIG
$env:LATTIDE_CONFIG=Join-Path $env:TEMP ("lattide-"+[guid]::NewGuid()+".toml")
$feed=$env:LATTIDE_CONFIG+'.build.json'
function Test-Reader([byte]$low,[byte]$high,[byte]$grant,[byte]$expected){
    $start=New-Object Diagnostics.ProcessStartInfo
    $start.FileName="$Bin\lattide.exe"
    $start.Arguments='--build-host'
    $start.UseShellExecute=$false
    $start.RedirectStandardInput=$true
    $start.RedirectStandardOutput=$true
    # .NET Framework writes the console encoding preamble to redirected stdin.
    $oldEncoding=[Console]::InputEncoding
    try{
        [Console]::InputEncoding=New-Object Text.UTF8Encoding($false)
        $p=[Diagnostics.Process]::Start($start)
    }finally{[Console]::InputEncoding=$oldEncoding}
    try{
        $inputPipe=$p.StandardInput.BaseStream
        $outputPipe=$p.StandardOutput.BaseStream
        [byte[]]$offer=66,$low,$high,$grant,98,117,105,108,100,0,0,0
        $inputPipe.Write($offer,0,$offer.Length)
        $inputPipe.Flush()
        if(!$expected){
            if(!$p.WaitForExit(3000) -or $outputPipe.ReadByte() -ne -1){throw 'rejected offer produced data'}
            return
        }
        $length=if($expected -eq 2){17}else{13}
        $buf=New-Object byte[] $length
        $offset=0
        while($offset -lt $length){
            $read=$outputPipe.ReadAsync($buf,$offset,$length-$offset)
            if(!$read.Wait(3000) -or !$read.Result){throw 'missing handshake or first frame'}
            $offset+=$read.Result
        }
        $offer[1]=$expected
        $offer[2]=$expected
        if(($offer -join ',') -ne ($buf[0..11] -join ',') -or $buf[12] -ne 4){throw 'bad handshake or status'}
        if($expected -eq 2 -and ![BitConverter]::ToUInt32($buf,13)){throw 'missing timestamp'}
        $inputPipe.Close()
        if(!$p.WaitForExit(3000)){throw 'orphaned reader'}
    }finally{
        if(!$p.HasExited){$p.Kill();$p.WaitForExit()}
        $p.Dispose()
    }
}
try{
    & "$Bin\lattidectl.exe" build success
    if($LASTEXITCODE -ne 0){throw 'offline publish failed'}
    Test-Reader 1 1 1 1
    Test-Reader 1 2 1 2
    Test-Reader 2 9 1 2
    Test-Reader 3 9 1 0
    Test-Reader 1 2 3 0
    Write-Output 'PASS real reader version selection, downgrade, denial, parent loss'
}finally{
    Remove-Item -LiteralPath $feed -ErrorAction SilentlyContinue
    $env:LATTIDE_CONFIG=$old
}
