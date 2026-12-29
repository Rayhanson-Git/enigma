#Requires -Version 7
# The Windows proof in a standard account, beside a model server of another account, on a desktop. Made-up notes only.
# The kit is one folder: laptop.ps1 (this file), repo (a copy of the repository), programs (what GitHub built) and
# pwsh (PowerShell 7). windows-proof.yml builds it and rehearses it with an account made for the run.
#   other  in your own account: starts a real model server and leaves it running
#   check  in the test account (a standard one): the whole Windows proof beside that server
#   clean  in your own account, last: ends that server and says what is left to remove
param(
    [Parameter(Mandatory)] [ValidateSet('other', 'check', 'clean')] [string] $Do,
    [switch] $NoTasks                        # for an account with no desktop session, whose tasks never start
)
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
$Root = $PSScriptRoot; $Cache = Join-Path $Root 'cache'; $Note = Join-Path $Root 'other.json'
$Name = 'other-model-server'; $Port = 18471; $ModelName = 'embeddinggemma-2-BF16.gguf'; $Tasks = 'Enigma night', 'Enigma morning check'
$PsCache = Join-Path $env:LOCALAPPDATA 'Microsoft\PowerShell'
function Line([string] $What) { "$Root\pwsh\pwsh.exe -NoProfile -ExecutionPolicy Bypass -File $Root\laptop.ps1 $What" }
function Other { if (Test-Path -LiteralPath $Note) { Get-Content -LiteralPath $Note -Raw | ConvertFrom-Json } }
# the recorded process under the recorded name: a pid alone may have gone to another program
function Running($O) { $p = if ($O) { Get-Process -Id $O.pid -ErrorAction SilentlyContinue }; [bool]($p -and $p.ProcessName -eq $Name) }
function Get-Pinned([string] $Url, [string] $File, [string] $Sha) {
    if (-not (Test-Path -LiteralPath $File)) { Write-Host "downloading $(Split-Path -Leaf $File)"; Invoke-WebRequest -Uri $Url -OutFile "$File.part"; Move-Item -Force "$File.part" $File }
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $File).Hash.ToLower() -ne $Sha) { throw "$(Split-Path -Leaf $File) is not the file it should be; delete it and run this again" }
}
$yml = Get-Content -LiteralPath (Join-Path $Root 'repo\.github\workflows\windows-proof.yml') -Raw
foreach ($n in 'LLAMA_TAG', 'LLAMA_SHA256', 'MODEL_SHA256') {
    $m = [regex]::Match($yml, "(?m)^\s+$n`: (\S+)"); if (-not $m.Success) { throw "$n is not in the workflow file" }
    Set-Item "env:$n" $m.Groups[1].Value
}

if ($Do -eq 'other') {
    if (Running (Other)) { Write-Host "READY. It is already running. Switch to the test account (do not sign out here), and run:`n$(Line check)"; return }
    foreach ($t in $Tasks) { if (Get-ScheduledTask -TaskName $t -ErrorAction SilentlyContinue) { throw "a scheduled task '$t' exists in this account; the test cannot run beside it" } }
    if (Get-Process -Name 'llama-server' -ErrorAction SilentlyContinue) { throw 'a llama-server is running in this account; the test cannot run beside it' }
    $hadPsCache = Test-Path -LiteralPath $PsCache
    # the test account has to read all of this and write beside the night script; S-1-5-11 is every signed-in account.
    # Only for a computer whose accounts are all yours: each of them can change these files until the folder is deleted
    & icacls.exe $Root /grant '*S-1-5-11:(OI)(CI)M' /T /C /Q | Out-Null
    if ($LASTEXITCODE) { throw 'the folder could not be opened to the other account' }
    Get-ChildItem -LiteralPath $Root -Recurse -File | Unblock-File
    New-Item -ItemType Directory -Force -Path $Cache | Out-Null
    $zip = Join-Path $Cache "llama-$env:LLAMA_TAG-bin-win-cpu-x64.zip"; $model = Join-Path $Cache $ModelName
    Get-Pinned "https://github.com/ggml-org/llama.cpp/releases/download/$env:LLAMA_TAG/llama-$env:LLAMA_TAG-bin-win-cpu-x64.zip" $zip $env:LLAMA_SHA256
    Get-Pinned "https://huggingface.co/ggml-org/embeddinggemma-2-GGUF/resolve/main/$ModelName" $model $env:MODEL_SHA256
    # fetched here, so that a failed download shows before the account is changed; the test account copies it
    & (Join-Path $Root 'programs\enigma-mcp.exe') fetch --to (Join-Path $Cache 'hub') small
    if ($LASTEXITCODE -ne 0) { throw 'the small search model could not be fetched' }
    $dir = Join-Path $Root 'other server'; $log = Join-Path $Root 'other-server.log'
    Expand-Archive -LiteralPath $zip -DestinationPath $dir -Force
    # another file name: the proof refuses to start beside a llama-server.exe, because it ends every one it finds
    $exe = (Get-ChildItem -LiteralPath $dir -Recurse -Filter 'llama-server.exe' | Select-Object -First 1).FullName
    $renamed = Join-Path (Split-Path -Parent $exe) "$Name.exe"; Copy-Item -LiteralPath $exe -Destination $renamed -Force
    $p = Start-Process -FilePath $renamed -ArgumentList "-m `"$model`" --embeddings --host 127.0.0.1 --port $Port --log-file `"$log`"" -PassThru -WindowStyle Hidden
    $up = $false
    foreach ($i in 1..120) {
        Start-Sleep -Seconds 1
        if ($p.HasExited) { break }
        try { if ((Invoke-WebRequest "http://127.0.0.1:$Port/health" -TimeoutSec 2).StatusCode -eq 200) { $up = $true; break } } catch { }
    }
    if (-not $up -or $p.HasExited) { if (-not $p.HasExited) { $p.Kill() }; throw "the model server did not start; see $log" }
    @{ pid = $p.Id; port = $Port; started = (Get-Date).ToString('o'); hadPsCache = $hadPsCache } | ConvertTo-Json | Set-Content -LiteralPath $Note
    Write-Host "READY. Now switch to the test account (do not sign out here), and run:`n$(Line check)"
} elseif ($Do -eq 'check') {
    if ((& whoami.exe /groups /fo csv) -match 'S-1-5-32-544') { throw 'this account is in the Administrators group; use the standard test account' }
    if (-not (Running (Other))) { throw "the other account's model server is not running; go back to your own account and run:`n$(Line other)" }
    if (Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue | Where-Object BatteryStatus -eq 1) { throw 'plug the laptop in first: Windows starts no scheduled task on battery' }
    if ((Get-UICulture).Name -notlike 'en*') { throw 'the test reads English messages of Windows; set this account to English first' }
    foreach ($d in $Root, (Join-Path $Root 'repo\dev\night')) {
        $f = Join-Path $d 'write-test.tmp'
        try { Set-Content -LiteralPath $f -Value 'x'; Remove-Item -LiteralPath $f } catch { throw "this account cannot write in $d; go back to your own account and run:`n$(Line other)" }
    }
    # the laptop stays awake while this runs (ES_CONTINUOUS, ES_SYSTEM_REQUIRED); it ends with this program
    Add-Type -Namespace Laptop -Name Power -MemberDefinition '[DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint flags);'
    $null = [Laptop.Power]::SetThreadExecutionState([uint32]2147483649)
    $env:PATH = "$PSHOME;$env:PATH"   # two checks start pwsh by its name
    $run = Get-Date -Format 'MMdd-HHmmss'; $bin = Join-Path $Root 'programs'; $logs = Join-Path $Root "logs $run"
    Write-Host "This takes 15 to 30 minutes. Black windows open and close by themselves: do not close them, do not sign out,`nkeep the laptop plugged in and open, and stay in this account until it says FINISHED."
    $other = Other
    $hub = Join-Path $env:USERPROFILE '.cache\huggingface\hub'
    New-Item -ItemType Directory -Force -Path $hub | Out-Null
    Copy-Item -Path (Join-Path $Cache 'hub\*') -Destination $hub -Recurse -Force
    # a new work folder each time: a state folder is named after its vault's path, and the proof wants new ones
    & (Join-Path $Root 'repo\dev\ci\windows-proof.ps1') -Bin $bin -Cache $Cache -Logs $logs -Stub (Join-Path $bin 'claude.exe') -Work (Join-Path $env:TEMP "enigma proof $run") -OtherPid $other.pid -OtherPort $other.port -NoTasks:$NoTasks
    $code = $LASTEXITCODE
    if ($code -eq 2) { throw 'the proof did not start: the STOP line above says why' }
    $lives = if (Running $other) { 'still running' } else { 'NOT running any more' }
    Add-Content -LiteralPath (Join-Path $logs 'results.txt') -Value "LAPTOP the other account's model server: $lives"
    Write-Host "FINISHED: $(if ($code) { 'some checks FAILED' } else { 'no check failed' }). The other account's model server is $lives.`nThe results: $logs\results.txt"
    exit $code
} else {
    $o = Other
    if (Running $o) { Stop-Process -Id $o.pid; Write-Host 'The model server is ended.' } else { Write-Host 'The model server was not running (a restart or a sign-out ends it).' }
    foreach ($t in $Tasks) { if (Get-ScheduledTask -TaskName $t -ErrorAction SilentlyContinue) { Write-Host "LEFT: the scheduled task '$t'" } }
    if ($o -and -not $o.hadPsCache -and (Test-Path -LiteralPath $PsCache)) { Write-Host "LEFT: $PsCache (made by this test; it was not there before)" }
    Write-Host "Left to remove by hand: the test account with its data (Settings, Accounts, Other users), then the folder $Root."
}
