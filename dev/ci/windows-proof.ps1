#Requires -Version 7
<#
  The Windows end-to-end proof (.github/workflows/windows-proof.yml): the release programs, a real llama-server.exe
  and model, the sealed cloud call with a stand-in claude.exe, the night script by hand and through Task Scheduler,
  Lite, and the first run of AGENTS.md with the night installed by `schedule install`. One line per check: PASS, FAIL or NOTRUN, then the counts. Exit 1 when any check failed.
  Every note here is made up. Raw output of every command is kept in -Logs.
#>
param(
    [Parameter(Mandatory)] [string] $Bin,    # the folder of enigma-mcp.exe and enigma-night.exe
    [Parameter(Mandatory)] [string] $Cache,  # downloads kept between runs (actions/cache)
    [Parameter(Mandatory)] [string] $Logs,
    [string] $Stub = '',                     # claude.exe, the stand-in built from dev/ci/claude-stub.rs
    [string] $Work = (Join-Path $env:RUNNER_TEMP 'enigma proof'),
    [int] $OtherPid = 0,                     # AA-04: a model server that another account runs, under another file name
    [int] $OtherPort = 9,                    # and its port
    [switch] $NoTasks                        # an account with no desktop session: a task of its own never starts there
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
# backslashes throughout: cmd.exe and the task's command line get the paths as a user would type them
$Bin, $Cache, $Logs, $Work = $Bin, $Cache, $Logs, $Work | ForEach-Object { [IO.Path]::GetFullPath($_) }
if ($Stub) { $Stub = [IO.Path]::GetFullPath($Stub) }
$Repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$Mcp = Join-Path $Bin 'enigma-mcp.exe'
$Night = Join-Path $Bin 'enigma-night.exe'
$LlamaTag = $env:LLAMA_TAG
$LlamaSha = $env:LLAMA_SHA256
$ModelSha = $env:MODEL_SHA256
$ModelName = 'embeddinggemma-2-BF16.gguf'
# Only for a machine with nothing of the user's running: the checks end every llama-server.exe and create, replace
# and delete the scheduled tasks "Enigma night" and "Enigma morning check". Any of them already there stops the proof
# before it changes anything.
if (Get-Process -Name 'llama-server' -ErrorAction SilentlyContinue) {
    Write-Output 'STOP a llama-server.exe is already running, and this proof would end it'
    exit 2
}
if (Get-ScheduledTask -TaskName 'Enigma night' -ErrorAction SilentlyContinue) {
    Write-Output 'STOP a scheduled task named "Enigma night" exists, and this proof would replace and delete it'
    exit 2
}
if (Get-ScheduledTask -TaskName 'Enigma morning check' -ErrorAction SilentlyContinue) {
    Write-Output 'STOP a scheduled task named "Enigma morning check" exists, and this proof would replace and delete it'
    exit 2
}
New-Item -ItemType Directory -Force -Path $Logs, $Cache | Out-Null
if (Test-Path -LiteralPath $Work) { Remove-Item -LiteralPath $Work -Recurse -Force }
New-Item -ItemType Directory -Force -Path $Work | Out-Null
# a variable of the runner's must not steer a check
Get-ChildItem env: | Where-Object Name -like 'ENIGMA_*' | ForEach-Object { Remove-Item "env:$($_.Name)" }
$UserHome = if ($env:HOME) { $env:HOME } else { $env:USERPROFILE }
$StateRoot = Join-Path $UserHome '.enigma-mcp'

# ------------------------------------------------------------------ reporting

$script:Results = [ordered]@{}
function Report([string] $State, [string] $Id, [string] $What) {
    $line = "$State $Id $What"
    Write-Host $line
    Add-Content -LiteralPath (Join-Path $Logs 'results.txt') -Value $line
    $script:Results[$Id] = $State
}
function Info([string] $What) {
    Write-Host "INFO $What"
    Add-Content -LiteralPath (Join-Path $Logs 'results.txt') -Value "INFO $What"
}
# a check's body throws to fail, or calls Skip; whatever it writes to the pipeline is dropped
function Check([string] $Id, [string] $What, [scriptblock] $Body) {
    try {
        $null = & $Body
        Report 'PASS' $Id $What
    } catch {
        $m = $_.Exception.Message
        if ($m -like 'NOTRUN:*') { Report 'NOTRUN' $Id "$What ($($m.Substring(7).Trim()))" }
        else { Report 'FAIL' $Id "$What ($m)" }
    }
}
function Need([bool] $Ok, [string] $Why) { if (-not $Ok) { throw $Why } }
function Skip([string] $Why) { throw "NOTRUN: $Why" }
function Passed([string[]] $Ids) { foreach ($i in $Ids) { if ($script:Results[$i] -ne 'PASS') { Skip "needs $i" } } }
function Short([string] $Text) { $t = ($Text -replace '\s+', ' ').Trim(); if ($t.Length -gt 300) { $t.Substring(0, 300) + '...' } else { $t } }

# ------------------------------------------------------------------ running programs

# Windows argument quoting (CommandLineToArgvW), for a program that is not cmd.exe
function Quote([string] $A) {
    if ($A -ne '' -and $A -notmatch '[\s"]') { return $A }
    $s = $A -replace '(\\*)"', '$1$1\"'
    $s = $s -replace '(\\+)$', '$1$1'
    return '"' + $s + '"'
}

$script:RunNo = 0
# Starts a program with stdin, stdout and stderr on files: a model server it leaves running cannot hold a pipe of ours.
# -Raw is the command line as typed, untouched; otherwise -Argv is quoted. -Vars sets (or with $null removes) variables.
function Start-Run {
    param([string] $Exe, [string[]] $Argv = @(), [string] $Raw = '', [hashtable] $Vars = @{}, [string] $Log = 'run', [string] $Cwd = $Work)
    $script:RunNo++
    $base = Join-Path $Logs ('{0:d3}-{1}' -f $script:RunNo, $Log)
    $line = if ($Raw) { $Raw } else { ($Argv | ForEach-Object { Quote $_ }) -join ' ' }
    Set-Content -LiteralPath "$base.in" -Value '' -NoNewline
    Set-Content -LiteralPath "$base.cmd" -Value "$Exe $line"
    $saved = @{}
    foreach ($k in $Vars.Keys) { $saved[$k] = [Environment]::GetEnvironmentVariable($k); [Environment]::SetEnvironmentVariable($k, $Vars[$k]) }
    try {
        $sp = @{ FilePath = $Exe; NoNewWindow = $true; PassThru = $true; WorkingDirectory = $Cwd
                 RedirectStandardOutput = "$base.out"; RedirectStandardError = "$base.err"; RedirectStandardInput = "$base.in" }
        if ($line) { $sp.ArgumentList = $line }
        $p = Start-Process @sp
    } finally {
        foreach ($k in $saved.Keys) { [Environment]::SetEnvironmentVariable($k, $saved[$k]) }
    }
    $null = $p.Handle  # keeps the exit code readable
    [pscustomobject]@{ P = $p; Base = $base; Clock = [Diagnostics.Stopwatch]::StartNew() }
}
function Wait-Run($R, [int] $Timeout = 300) {
    $exited = $R.P.WaitForExit($Timeout * 1000)
    if (-not $exited) { & taskkill.exe /PID $R.P.Id /T /F *> $null; $null = $R.P.WaitForExit(15000) }
    $ms = $R.Clock.ElapsedMilliseconds
    $read = { param($f) $t = Get-Content -LiteralPath $f -Raw -ErrorAction SilentlyContinue; if ($null -eq $t) { '' } else { $t } }
    $code = if ($exited) { $R.P.ExitCode } else { $null }
    Add-Content -LiteralPath "$($R.Base).cmd" -Value "code=$code ms=$ms timedout=$(-not $exited)"
    [pscustomobject]@{ Code = $code; Out = (& $read "$($R.Base).out"); Err = (& $read "$($R.Base).err"); Ms = $ms; TimedOut = -not $exited }
}
function Run {
    param([string] $Exe, [string[]] $Argv = @(), [string] $Raw = '', [hashtable] $Vars = @{}, [string] $Log = 'run', [int] $Timeout = 300, [string] $Cwd = $Work)
    Wait-Run (Start-Run -Exe $Exe -Argv $Argv -Raw $Raw -Vars $Vars -Log $Log -Cwd $Cwd) $Timeout
}
# cmd.exe /s /c "LINE": cmd runs LINE exactly as if typed at its prompt
function Run-Cmd([string] $Line, [hashtable] $Vars = @{}, [string] $Log = 'cmd', [int] $Timeout = 600) {
    Run -Exe "$env:SystemRoot\System32\cmd.exe" -Raw "/d /s /c `"$Line`"" -Vars $Vars -Log $Log -Timeout $Timeout
}

# One stdio MCP session: initialize, initialized, then search_brain for each query in turn. Each reply is kept as
# its hits (or the error text); -Until stops repeating the last query once a reply passes it.
function Mcp-Session {
    param([string] $Vault, [string[]] $Queries, [hashtable] $Vars = @{}, [scriptblock] $Until = $null, [int] $Seconds = 60, [string] $Log = 'mcp')
    $script:RunNo++
    $base = Join-Path $Logs ('{0:d3}-{1}' -f $script:RunNo, $Log)
    $psi = [Diagnostics.ProcessStartInfo]::new($Mcp)
    $psi.UseShellExecute = $false
    $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $psi.WorkingDirectory = $Work
    $psi.Environment['ENIGMA_VAULT_PATH'] = $Vault
    foreach ($k in $Vars.Keys) { if ($null -eq $Vars[$k]) { $null = $psi.Environment.Remove($k) } else { $psi.Environment[$k] = $Vars[$k] } }
    $p = [Diagnostics.Process]::Start($psi)
    $errText = $p.StandardError.ReadToEndAsync()
    $transcript = [Collections.Generic.List[string]]::new()
    $deadline = [DateTime]::UtcNow.AddSeconds($Seconds)
    $script:mcpId = 0
    $ask = {
        param([string] $Method, $Params)
        $script:mcpId++
        $msg = @{ jsonrpc = '2.0'; id = $script:mcpId; method = $Method; params = $Params } | ConvertTo-Json -Depth 20 -Compress
        $transcript.Add(">> $msg"); $p.StandardInput.WriteLine($msg); $p.StandardInput.Flush()
        while ($true) {
            $left = [int]([Math]::Max(1, ($deadline - [DateTime]::UtcNow).TotalMilliseconds))
            $t = $p.StandardOutput.ReadLineAsync()
            if (-not $t.Wait($left)) { throw "no reply to $Method within the session's $Seconds s" }
            if ($null -eq $t.Result) { throw "the server closed its output before replying to $Method" }
            $transcript.Add("<< $($t.Result)")
            $m = $t.Result | ConvertFrom-Json -Depth 50
            if ($m.PSObject.Properties['id'] -and $m.id -eq $script:mcpId) { return $m }
        }
    }
    $replies = [Collections.Generic.List[object]]::new()
    $closed = $null
    try {
        $null = & $ask 'initialize' @{ protocolVersion = '2024-11-05'; capabilities = @{}; clientInfo = @{ name = 'windows-proof'; version = '0' } }
        $note = '{"jsonrpc":"2.0","method":"notifications/initialized"}'
        $transcript.Add(">> $note"); $p.StandardInput.WriteLine($note); $p.StandardInput.Flush()
        for ($i = 0; $i -lt $Queries.Count; $i++) {
            while ($true) {
                $clock = [Diagnostics.Stopwatch]::StartNew()
                $m = & $ask 'tools/call' @{ name = 'search_brain'; arguments = @{ query = $Queries[$i] } }
                $hits = @(if ($m.PSObject.Properties['result'] -and $m.result.PSObject.Properties['structuredContent']) { $m.result.structuredContent.result })
                $reply = [pscustomobject]@{ Query = $Queries[$i]; Hits = $hits; Raw = ($m | ConvertTo-Json -Depth 20 -Compress); Ms = $clock.ElapsedMilliseconds }
                $replies.Add($reply)
                $last = $i -eq $Queries.Count - 1
                if (-not $last -or $null -eq $Until -or (& $Until $reply) -or [DateTime]::UtcNow -ge $deadline) { break }
                Start-Sleep -Milliseconds 1000
            }
        }
    } finally {
        try { $p.StandardInput.Close() } catch { }
        $exited = $p.WaitForExit(15000)
        # an agent reads the server's output to its end: a model server it started must not hold it open
        $closed = try { $p.StandardOutput.ReadToEndAsync().Wait(5000) } catch { $false }
        if (-not $exited) { & taskkill.exe /PID $p.Id /T /F *> $null }
        $null = $errText.Wait(2000)
        $stderr = if ($errText.IsCompleted) { $errText.Result } else { '(stderr still held open)' }
        Set-Content -LiteralPath "$base.txt" -Value (($transcript -join "`n") + "`n--- stderr ---`n" + $stderr + "`n--- exited=$exited output closed=$closed")
    }
    [pscustomobject]@{ Replies = $replies; Exited = $exited; OutputClosed = $closed }
}
function First($Reply) { if ($Reply.Hits.Count -gt 0) { $Reply.Hits[0] } else { $null } }
function Why($Reply) { $f = First $Reply; if ($f -and $f.PSObject.Properties['why']) { @($f.why) } else { @() } }
function Notice($Reply) { ($Reply.Hits | Where-Object { $_.PSObject.Properties['notice'] } | ForEach-Object notice) -join '; ' }
$ByPassages = { param($r) (Why $r) -contains 'passages' }

# ------------------------------------------------------------------ vaults, state, processes

function New-Vault([string] $Path) {
    $notes = @{
        'Garden\Tomatoes.md' = "# Tomatoes`n`nWater the tomatoes deeply twice a week and mulch the beds with straw so the roots stay cool.`n"
        'Garden\Basil.md'    = "# Basil`n`nPinch the basil tips before it flowers; a sunny windowsill keeps it going into autumn.`n"
        'Kitchen\Risotto.md' = "# Risotto`n`nToast the arborio rice in butter, then add warm stock one ladle at a time and stir.`n"
        'Kitchen\Bread.md'   = "# Bread`n`nA slow overnight rise in the fridge gives the loaf a crisp crust and an open crumb.`n"
    }
    foreach ($k in $notes.Keys) {
        $f = Join-Path $Path $k
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $f) | Out-Null
        Set-Content -LiteralPath $f -Value $notes[$k] -NoNewline
    }
}
# The state folder a command makes for a vault: the one folder under ~/.enigma-mcp that the command added
function Find-NewState([string[]] $Before) {
    $now = @(Get-ChildItem -LiteralPath $StateRoot -Directory -ErrorAction SilentlyContinue | ForEach-Object FullName)
    $new = @($now | Where-Object { $Before -notcontains $_ })
    if ($new.Count -ne 1) { throw "expected one new state folder, found $($new.Count)" }
    $new[0]
}
function States { @(Get-ChildItem -LiteralPath $StateRoot -Directory -ErrorAction SilentlyContinue | ForEach-Object FullName) }
# Get-Process still lists a process that has ended while any handle to it is open; such a one is not a running server.
function Servers { @(Get-Process -Name 'llama-server' -ErrorAction SilentlyContinue | Where-Object { try { -not $_.HasExited } catch { $true } }) }
function Lock([string] $State) {
    $f = Join-Path $State 'helper.lock'
    if (Test-Path -LiteralPath $f) { Get-Content -LiteralPath $f -Raw | ConvertFrom-Json } else { $null }
}
function Eventually([scriptblock] $What, [int] $Seconds = 15) {
    $deadline = [DateTime]::UtcNow.AddSeconds($Seconds)
    while (-not (& $What)) { if ([DateTime]::UtcNow -ge $deadline) { return $false }; Start-Sleep -Milliseconds 200 }
    $true
}
function Stop-Servers { Servers | ForEach-Object { & taskkill.exe /PID $_.Id /T /F *> $null }; $null = Eventually { (Servers).Count -eq 0 } }
function Show-Servers([string] $When) {
    foreach ($p in (Get-CimInstance Win32_Process -Filter "Name='llama-server.exe'")) {
        Info "$When`: llama-server.exe pid $($p.ProcessId), parent $($p.ParentProcessId), started $($p.CreationDate): $($p.CommandLine)"
    }
    Info "$When`: helper.lock $(if ($script:StateA) { Lock $script:StateA | ConvertTo-Json -Compress })"
}
function Command-Line([int] $ProcessId) { (Get-CimInstance Win32_Process -Filter "ProcessId=$ProcessId").CommandLine }

# ------------------------------------------------------------------ facts about the runner

Info "pwsh $($PSVersionTable.PSVersion); $([Environment]::OSVersion.VersionString); user $(whoami)"
Info "HOME=$($env:HOME); USERPROFILE=$($env:USERPROFILE); state root $StateRoot"
Info "node: $((Get-Command node -ErrorAction SilentlyContinue).Source); python: $((Get-Command python -ErrorAction SilentlyContinue).Source)"
$probe = "`$l = (Get-CimInstance Win32_Process -Filter 'ProcessId=$PID').CommandLine; if (`$l) { [int[]][char[]]`$l -join ' ' }"
foreach ($n in 1..3) {
    $r = Run -Exe 'powershell' -Argv @('-NoProfile', '-NonInteractive', '-Command', $probe) -Log 'cim-read' -Timeout 60
    Info "the product's command-line read (Windows PowerShell, CIM) took $($r.Ms) ms, code $($r.Code)"
}

$VaultA = Join-Path $Work 'vault one'
New-Vault $VaultA
$StubDir = Join-Path $Work 'claude bin'
New-Item -ItemType Directory -Force -Path $StubDir | Out-Null
if ($Stub) { Copy-Item -LiteralPath $Stub -Destination (Join-Path $StubDir 'claude.exe') }
$StubExe = Join-Path $StubDir 'claude.exe'
$Calls = Join-Path $StubDir 'calls.txt'

# ------------------------------------------------------------------ FI: a fresh Full install

$script:StateA = $null
Check 'FI-01' 'mode prints full with no settings file' {
    $before = States
    $r = Run -Exe $Mcp -Argv @('mode', '--vault', $VaultA) -Log 'fi01-mode'
    $script:StateA = Find-NewState $before
    Need ($r.Code -eq 0) "exit $($r.Code): $(Short $r.Err)"
    Need ($r.Out.Trim() -eq 'full') "printed '$(Short $r.Out)'"
    Need (-not (Test-Path -LiteralPath (Join-Path $script:StateA 'switches.json'))) 'a settings file was written'
}
Check 'FI-02' 'index with no lane recorded sends nothing, says the notes wait, exits 0' {
    Need ([bool]$script:StateA) 'no state folder'
    # a claude on PATH would be found if anything tried to call one
    $r = Run -Exe $Mcp -Argv @('index', $VaultA) -Vars @{ PATH = "$StubDir;$env:PATH" } -Log 'fi02-index'
    Need ($r.Code -eq 0) "exit $($r.Code): $(Short $r.Err)"
    Need ($r.Out -match 'no cloud lane is recorded; 4 notes wait') "output: $(Short $r.Out)"
    Need (-not (Test-Path -LiteralPath $Calls)) 'the stand-in claude was called'
}
Check 'FI-03' 'a word search through the stdio MCP server finds the note and says meaning search was not used' {
    $s = Mcp-Session -Vault $VaultA -Queries @('mulch tomatoes straw') -Log 'fi03-mcp'
    $r = $s.Replies[0]
    Need ((First $r).path -eq 'Garden/Tomatoes.md') "first hit: $(Short $r.Raw)"
    Need ((Notice $r) -match 'meaning search was not used') "notice: '$(Notice $r)'"
    Need ($s.OutputClosed) 'the output stayed open after the server exited'
}

# ------------------------------------------------------------------ RM: the real model server

$LlamaDir = Join-Path $Work 'llama cpp'
$Server = Join-Path $LlamaDir 'llama-server.exe'
$Model = Join-Path $Cache $ModelName
Check 'RM-00' "llama.cpp $LlamaTag (win-cpu-x64) and $ModelName, SHA-256 checked" {
    $zip = Join-Path $Cache "llama-$LlamaTag-bin-win-cpu-x64.zip"
    $get = {
        param($Url, $File, $Sha)
        if (-not (Test-Path -LiteralPath $File) -or (Get-FileHash -Algorithm SHA256 -LiteralPath $File).Hash.ToLower() -ne $Sha) {
            try { Invoke-WebRequest -Uri $Url -OutFile "$File.part" -MaximumRetryCount 3 -RetryIntervalSec 5; Move-Item -Force "$File.part" $File }
            catch { Skip "download failed: $($_.Exception.Message)" }
        }
        $h = (Get-FileHash -Algorithm SHA256 -LiteralPath $File).Hash.ToLower()
        Need ($h -eq $Sha) "$(Split-Path -Leaf $File): SHA-256 $h, pinned $Sha"
    }
    & $get "https://github.com/ggml-org/llama.cpp/releases/download/$LlamaTag/llama-$LlamaTag-bin-win-cpu-x64.zip" $zip $LlamaSha
    & $get "https://huggingface.co/ggml-org/embeddinggemma-2-GGUF/resolve/main/$ModelName" $Model $ModelSha
    Expand-Archive -LiteralPath $zip -DestinationPath $LlamaDir -Force
    if (-not (Test-Path -LiteralPath $Server)) {
        $found = Get-ChildItem -LiteralPath $LlamaDir -Recurse -Filter 'llama-server.exe' | Select-Object -First 1
        Need ([bool]$found) 'no llama-server.exe in the zip'
        Get-ChildItem -LiteralPath $found.DirectoryName | Move-Item -Destination $LlamaDir
    }
    $v = Run -Exe $Server -Argv @('--version') -Log 'rm00-version' -Timeout 60
    Info "llama-server --version: $(Short ($v.Out + ' ' + $v.Err))"
}
Check 'RM-01' 'switch records eg2_server, eg2_model and eg2_model_sha256' {
    Passed 'RM-00', 'FI-01'
    foreach ($pair in @(@('eg2_server', $Server), @('eg2_model', $Model), @('eg2_model_sha256', $ModelSha))) {
        $r = Run -Exe $Mcp -Argv @('switch', '--vault', $VaultA, $pair[0], $pair[1]) -Log "rm01-$($pair[0])"
        Need ($r.Code -eq 0) "$($pair[0]): exit $($r.Code): $(Short $r.Err)"
    }
}
Check 'RM-02' 'enigma-night embed --attended --text-only embeds the notes and exits 0' {
    Passed 'RM-01'
    $r = Run -Exe $Night -Argv @('embed', $VaultA, '--attended', '--text-only') -Log 'rm02-embed' -Timeout 600
    Info "first embed took $($r.Ms) ms"
    Need ($r.Code -eq 0) "exit $($r.Code): $(Short ($r.Out + $r.Err))"
    Need ($r.Out -match 'embed: coverage text (\d+) of (\d+) windows \(100(\.0)?%\)' -and [int]$Matches[1] -gt 0) "output: $(Short $r.Out)"
}
Check 'RM-03' 'the embed run stops its server: no llama-server.exe and no lock afterwards' {
    Passed 'RM-02'
    Need (Eventually { (Servers).Count -eq 0 }) "$((Servers).Count) llama-server.exe still running"
    Need ($null -eq (Lock $script:StateA)) 'helper.lock is still there'
}
Check 'RM-04' 'a search right after a cold start does not say "could not be checked", and meaning search follows' {
    Passed 'RM-02'
    $s = Mcp-Session -Vault $VaultA -Queries @('watering tomatoes in summer') -Until $ByPassages -Seconds 150 -Log 'rm04-cold'
    $first = $s.Replies[0]; $last = $s.Replies[$s.Replies.Count - 1]
    Info "cold start: first reply in $($first.Ms) ms with notice '$(Notice $first)'; $($s.Replies.Count) replies until passages"
    $said = ($s.Replies | ForEach-Object { Notice $_ }) -join ' | '
    Need ($said -notmatch 'could not be checked') "a reply said: $(Short $said)"
    Need ((Why $last) -contains 'passages') "never answered with passages: $(Short $last.Raw)"
    Need ((First $last).path -eq 'Garden/Tomatoes.md') "first hit: $((First $last).path)"
}
$script:ServerPid = 0
Check 'RM-05' 'helper.lock names the pid of the running llama-server.exe' {
    Passed 'RM-04'
    $l = Lock $script:StateA
    Need ($null -ne $l) 'no helper.lock'
    $p = Get-Process -Id $l.pid -ErrorAction SilentlyContinue
    Need ($null -ne $p -and $p.ProcessName -eq 'llama-server') "pid $($l.pid) is $(if ($p) { $p.ProcessName } else { 'not running' })"
    Need ((Servers).Count -eq 1) "$((Servers).Count) llama-server.exe running"
    $script:ServerPid = $l.pid
}
Check 'AA-01' 'the server is started with its path quoted on its command line (argv[0] with a space)' {
    Passed 'RM-05'
    $line = Command-Line $script:ServerPid
    Info "server command line: $line"
    Need ($line.StartsWith("`"$Server`"")) "command line: $line"
}
Check 'RM-06' 'a fresh MCP process attaches to the running server: passages on the first reply, still one server' {
    Passed 'RM-05'
    $s = Mcp-Session -Vault $VaultA -Queries @('rising bread dough overnight') -Log 'rm06-attach'
    $r = $s.Replies[0]
    Info "attach from a fresh process: $($r.Ms) ms, notice '$(Notice $r)'"
    Need ((Notice $r) -notmatch 'could not be checked') "notice: $(Notice $r)"
    Need ((Why $r) -contains 'passages') "reply: $(Short $r.Raw)"
    Need ((First $r).path -eq 'Kitchen/Bread.md') "first hit: $((First $r).path)"
    $now = @(Servers)
    Need ($now.Count -eq 1 -and $now[0].Id -eq $script:ServerPid) "servers now: $($now.Id -join ', ')"
}
Check 'RM-07' 'an MCP server whose search started the model server closes its output when it exits' {
    Passed 'RM-05'
    Stop-Servers
    Remove-Item -LiteralPath (Join-Path $script:StateA 'helper.lock') -ErrorAction SilentlyContinue
    $s = Mcp-Session -Vault $VaultA -Queries @('pinch the basil') -Until $ByPassages -Seconds 150 -Log 'rm07-pipe'
    Need ((Servers).Count -eq 1) "$((Servers).Count) llama-server.exe running after the session"
    Need ($s.Exited) 'the MCP server did not exit after its input closed'
    Need ($s.OutputClosed) 'its output stayed open: the model server it started holds the pipe'
    $script:ServerPid = (Lock $script:StateA).pid
}
Check 'RM-08' 'a second embed while the server runs attaches to it (never two servers)' {
    Passed 'RM-05'
    $before = Lock $script:StateA
    $run = Start-Run -Exe $Night -Argv @('embed', $VaultA, '--attended', '--text-only') -Log 'rm08-embed'
    $most = 0; $pids = @{}
    while (-not $run.P.HasExited) {
        $now = @(Servers); $most = [Math]::Max($most, $now.Count); $now | ForEach-Object { $pids[$_.Id] = 1 }
        Start-Sleep -Milliseconds 150
    }
    $r = Wait-Run $run 600
    # what is listed right after the embed, held by handle so a later exit can be read without listing it again
    $after = @(Servers); foreach ($p in $after) { try { $null = $p.Handle } catch { } }
    Info "RM-08: the lock before the embed named pid $($before.pid); llama-server.exe right after it: $(($after | ForEach-Object Id) -join ', '); lock now: $(Lock $script:StateA | ConvertTo-Json -Compress)"
    Need ($r.Code -eq 0) "exit $($r.Code): $(Short ($r.Out + $r.Err))"
    Need ($most -le 1) "$most servers at once"
    Need (@($pids.Keys | Where-Object { $_ -ne $script:ServerPid }).Count -eq 0) "another server ran: $($pids.Keys -join ', ')"
    # the embed stops the server it used when it ends: no server may outlive its lock
    $deadline = [DateTime]::UtcNow.AddSeconds(20)
    while (@($after | Where-Object { -not $_.HasExited }).Count -and [DateTime]::UtcNow -lt $deadline) { Start-Sleep -Milliseconds 200 }
    foreach ($p in $after) {
        $state = if ($p.HasExited) { "ended, exit code $(try { $p.ExitCode } catch { '?' }) at $(try { $p.ExitTime.ToString('HH:mm:ss.fff') } catch { '?' })" } else { 'still alive after 20 s' }
        Info "RM-08: leftover llama-server.exe pid $($p.Id) $state; the embed ended at $([DateTime]::Now.AddMilliseconds(-$run.Clock.ElapsedMilliseconds + $r.Ms).ToString('HH:mm:ss.fff'))"
    }
    $alive = @($after | Where-Object { -not $_.HasExited })
    $after | ForEach-Object { $_.Dispose() }  # our handles must not keep an ended server listed for RM-09
    if ($alive.Count) { Show-Servers 'after the second embed'; throw "llama-server.exe $(($alive | ForEach-Object Id) -join ', ') still runs 20 s after the embed ended" }
    Need ($null -eq (Lock $script:StateA)) 'helper.lock is still there'
}
Check 'RM-09' 'enigma-night stop ends the server and its children and removes the lock' {
    Passed 'RM-02'
    if ((Servers).Count -eq 0) {
        $null = Mcp-Session -Vault $VaultA -Queries @('stock and rice') -Until $ByPassages -Seconds 150 -Log 'rm09-start'
    }
    $l = Lock $script:StateA
    Need ($null -ne $l) 'no server was started to stop'
    $kids = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($l.pid)" | ForEach-Object ProcessId)
    $r = Run -Exe $Night -Argv @('stop', $VaultA) -Log 'rm09-stop' -Timeout 60
    Need ($r.Code -eq 0 -and $r.Out -match 'stopped a leftover model server') "exit $($r.Code): $(Short $r.Out)"
    Need (Eventually { $null -eq (Get-Process -Id $l.pid -ErrorAction SilentlyContinue) }) "server $($l.pid) still running"
    foreach ($k in $kids) { Need (Eventually { $null -eq (Get-Process -Id $k -ErrorAction SilentlyContinue) }) "child $k still running" }
    Need ($null -eq (Lock $script:StateA)) 'helper.lock is still there'
    if (-not (Eventually { (Servers).Count -eq 0 })) { Show-Servers 'after stop'; throw 'a llama-server.exe is still running' }
}
Check 'RM-10' 'after Stop-Process -Force on the server, the next run removes the stale lock and starts a new server' {
    Passed 'RM-02'
    if ((Servers).Count -eq 0) {
        $null = Mcp-Session -Vault $VaultA -Queries @('arborio') -Until $ByPassages -Seconds 150 -Log 'rm10-start'
    }
    $old = (Lock $script:StateA).pid
    if (-not ($old -gt 0)) { Show-Servers 'RM-10'; throw 'no server to kill' }
    Stop-Process -Id $old -Force
    Need (Eventually { $null -eq (Get-Process -Id $old -ErrorAction SilentlyContinue) }) 'the server did not end'
    Need ($null -ne (Lock $script:StateA)) 'the lock went with the server (nothing stale to test)'
    $s = Mcp-Session -Vault $VaultA -Queries @('sunny windowsill basil') -Until $ByPassages -Seconds 150 -Log 'rm10-again'
    $last = $s.Replies[$s.Replies.Count - 1]
    Need ((Why $last) -contains 'passages') "no meaning search after the kill: $(Short $last.Raw)"
    $l = Lock $script:StateA
    Need ($null -ne $l -and $l.pid -ne $old) "lock: $($l | ConvertTo-Json -Compress)"
    Need ((Get-Process -Id $l.pid -ErrorAction SilentlyContinue).ProcessName -eq 'llama-server') "pid $($l.pid) is not a llama-server.exe"
}
Check 'RM-11' 'a lock naming another live process: stop leaves that process alive and forgets the lock' {
    Passed 'RM-02'
    $old = Lock $script:StateA
    $null = Run -Exe $Night -Argv @('stop', $VaultA) -Log 'rm11-stop-first' -Timeout 60
    # a sacrificial process stands for "some other program": if it is ended by mistake, the script goes on
    $other = Start-Process -FilePath 'pwsh' -ArgumentList '-NoProfile -Command Start-Sleep -Seconds 600' -PassThru -WindowStyle Hidden
    try {
        $fake = @{ pid = $other.Id; port = $(if ($old) { $old.port } else { 9 }); load = 'text'; model = $(if ($old) { $old.model } else { 'x' }); server = $Server }
        Set-Content -LiteralPath (Join-Path $script:StateA 'helper.lock') -Value ($fake | ConvertTo-Json -Compress) -NoNewline
        $r = Run -Exe $Night -Argv @('stop', $VaultA) -Log 'rm11-stop' -Timeout 60
        Start-Sleep -Seconds 1
        Need (-not $other.HasExited) "the other process was ended (stop said: $(Short $r.Out))"
        Need ($null -eq (Lock $script:StateA)) 'the lock was kept'
        $s = Mcp-Session -Vault $VaultA -Queries @('crisp crust') -Until $ByPassages -Seconds 150 -Log 'rm11-search'
        Need (-not $other.HasExited) 'the other process was ended by a search'
        Need ((Why $s.Replies[$s.Replies.Count - 1]) -contains 'passages') 'no new server answered'
    } finally {
        if (-not $other.HasExited) { $other.Kill() }
    }
}
Check 'AA-02' 'a lock naming an ended process that exited with code 259 (STILL_ACTIVE) is forgotten, nothing hangs' {
    Passed 'RM-02'
    Stop-Servers
    Remove-Item -LiteralPath (Join-Path $script:StateA 'helper.lock') -ErrorAction SilentlyContinue
    # this script holds a handle to the ended process, so its pid stays taken and reads exit code 259
    $z = Start-Process -FilePath "$env:SystemRoot\System32\cmd.exe" -ArgumentList '/d /c exit 259' -PassThru -WindowStyle Hidden
    $null = $z.Handle; $z.WaitForExit()
    Need ($z.ExitCode -eq 259) "exit code $($z.ExitCode)"
    Set-Content -LiteralPath (Join-Path $script:StateA 'helper.lock') -Value (@{ pid = $z.Id; port = 9; load = 'text'; model = 'x'; server = $Server } | ConvertTo-Json -Compress) -NoNewline
    $r = Run -Exe $Night -Argv @('stop', $VaultA) -Log 'aa02-stop' -Timeout 60
    Need (-not $r.TimedOut -and $r.Code -eq 0) "exit $($r.Code), $($r.Ms) ms"
    Need ($null -eq (Lock $script:StateA)) 'the lock was kept'
    $z.Dispose()
}
Check 'AA-03' 'Windows PowerShell 5.1 under CREATE_NO_WINDOW reads a command line with non-ASCII letters' {
    $other = Start-Process -FilePath 'pwsh' -ArgumentList '-NoProfile -Command Start-Sleep -Seconds 120 # crème brûlée' -PassThru -WindowStyle Hidden
    try {
        Start-Sleep -Seconds 1
        $script = "`$l = (Get-CimInstance Win32_Process -Filter 'ProcessId=$($other.Id)').CommandLine; if (`$l) { [int[]][char[]]`$l -join ' ' }"
        # 0x08000000 = CREATE_NO_WINDOW, as the product starts it
        Add-Type -TypeDefinition @'
using System; using System.Diagnostics;
public static class NoWindow {
    public static string Run(string script) {
        var psi = new ProcessStartInfo("powershell", "-NoProfile -NonInteractive -Command \"" + script.Replace("\"", "\\\"") + "\"");
        psi.UseShellExecute = false; psi.CreateNoWindow = true; psi.RedirectStandardOutput = true;
        using (var p = Process.Start(psi)) { var o = p.StandardOutput.ReadToEnd(); p.WaitForExit(); return o; }
    }
}
'@ -ErrorAction SilentlyContinue
        $units = ([NoWindow]::Run($script) -split '\s+' | Where-Object { $_ } | ForEach-Object { [char][int]$_ }) -join ''
        $expected = (Get-CimInstance Win32_Process -Filter "ProcessId=$($other.Id)").CommandLine
        Need ($units -eq $expected -and $units -match 'crème brûlée') "read '$units', expected '$expected'"
    } finally { if (-not $other.HasExited) { $other.Kill() } }
}
# the program's own question (src/helper.rs): PROCESS_QUERY_LIMITED_INFORMATION. 0: opened; else the error, 5 for access denied
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class Ask {
    [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr OpenProcess(uint access, bool inherit, uint pid);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    public static int Open(uint pid) {
        IntPtr h = OpenProcess(0x1000, false, pid);
        if (h == IntPtr.Zero) { int e = Marshal.GetLastWin32Error(); return e == 0 ? -1 : e; }
        CloseHandle(h); return 0;
    }
}
'@
Check 'AA-04' 'another account''s or an elevated model server: access denied reads as dead, its lock is forgotten, it is not ended, and a server of our own answers' {
    if (-not $OtherPid) { Skip 'the job runs elevated as the only account: every process opens; give -OtherPid' }
    Passed 'RM-02'
    $alive = { $null -ne (Get-Process -Id $OtherPid -ErrorAction SilentlyContinue) }
    Need (& $alive) "no process $OtherPid"
    $refused = [Ask]::Open($OtherPid)
    Info "AA-04: process $OtherPid is $((Get-Process -Id $OtherPid).ProcessName); opening it gives error $refused (0: opened, 5: access denied)"
    Need ($refused -ne 0) "process $OtherPid opens from this account, so it tests nothing"
    # a lock that is right in all but the owner of the process: the model id is read from a lock of our own
    $null = Mcp-Session -Vault $VaultA -Queries @('arborio') -Until $ByPassages -Seconds 150 -Log 'aa04-own'
    $own = Lock $script:StateA
    Need ($null -ne $own) 'no server of our own to take the model id from'
    Stop-Servers
    Set-Content -LiteralPath (Join-Path $script:StateA 'helper.lock') -Value (@{ pid = $OtherPid; port = $OtherPort; load = $own.load; model = $own.model; server = $own.server } | ConvertTo-Json -Compress) -NoNewline
    $s = Mcp-Session -Vault $VaultA -Queries @('ladle of warm stock') -Until $ByPassages -Seconds 150 -Log 'aa04-search'
    Need ((Why $s.Replies[$s.Replies.Count - 1]) -contains 'passages') 'no server of our own answered'
    $l = Lock $script:StateA
    Need ($l.pid -ne $OtherPid -and $l.port -ne $OtherPort) "the lock still names the other server: $($l | ConvertTo-Json -Compress)"
    Need (& $alive) 'the other process was ended by a search'
    Stop-Servers
    Set-Content -LiteralPath (Join-Path $script:StateA 'helper.lock') -Value (@{ pid = $OtherPid; port = $OtherPort; load = $own.load; model = $own.model; server = $own.server } | ConvertTo-Json -Compress) -NoNewline
    $r = Run -Exe $Night -Argv @('stop', $VaultA) -Log 'aa04-stop' -Timeout 60
    Need (-not $r.TimedOut -and $r.Code -eq 0) "stop: exit $($r.Code), $($r.Ms) ms: $(Short ($r.Out + $r.Err))"
    Need ($null -eq (Lock $script:StateA)) 'the lock was kept'
    Need (& $alive) 'the other process was ended by a stop'
}
Report 'NOTRUN' 'AA-05' 'a harness that kills its job may also kill the shared server (no agent harness with a job object here)'

# ------------------------------------------------------------------ SC: the sealed cloud call

Check 'SC-01' 'index through the sealed call with the native stand-in claude.exe processes the notes' {
    Passed 'FI-01'
    Need (Test-Path -LiteralPath $StubExe) 'the stand-in claude.exe was not built'
    foreach ($pair in @(@('extractor_lane', 'claude'), @('claude_bin', $StubExe))) {
        $r = Run -Exe $Mcp -Argv @('switch', '--vault', $VaultA, $pair[0], $pair[1]) -Log "sc01-$($pair[0])"
        Need ($r.Code -eq 0) "$($pair[0]): exit $($r.Code)"
    }
    $r = Run -Exe $Mcp -Argv @('index', $VaultA) -Log 'sc01-index' -Timeout 300
    Need ($r.Code -eq 0) "exit $($r.Code): $(Short ($r.Out + $r.Err))"
    $o = $r.Out | ConvertFrom-Json
    Need ($o.processed -eq 4 -and $o.failed -eq 0 -and $o.remaining -eq 0) "output: $(Short $r.Out)"
    Need ((Test-Path -LiteralPath $Calls) -and (Get-Content -LiteralPath $Calls | Where-Object { $_ -like 'ARGS*' }).Count -ge 1) 'the stand-in recorded no call'
}
$SealAllowed = @('HOME', 'USER', 'LOGNAME', 'LANG', 'TMPDIR', 'SSL_CERT_FILE', 'SSL_CERT_DIR', 'NODE_EXTRA_CA_CERTS', 'REQUESTS_CA_BUNDLE', 'CURL_CA_BUNDLE',
    'HTTPS_PROXY', 'HTTP_PROXY', 'NO_PROXY', 'SystemRoot', 'SystemDrive', 'windir', 'ComSpec', 'PATHEXT', 'TEMP', 'TMP', 'USERPROFILE', 'APPDATA',
    'LOCALAPPDATA', 'HOMEDRIVE', 'HOMEPATH', 'PATH', 'ENIGMA_CHILD', 'CLAUDE_CODE_DISABLE_CLAUDE_MDS', 'CLAUDE_CODE_DISABLE_AUTO_MEMORY')
Check 'SC-02' 'the sealed environment holds only the allowed names, SystemRoot among them' {
    Passed 'SC-01'
    foreach ($l in (Get-Content -LiteralPath $Calls | Where-Object { $_ -like 'NAMES*' })) {
        $names = @($l.Substring(6).Split(',') | Where-Object { $_ })
        $extra = @($names | Where-Object { $n = $_; -not ($SealAllowed | Where-Object { $_ -ieq $n }) })
        Need ($extra.Count -eq 0) "names that are not allowed: $($extra -join ', ')"
        Need ($names -contains 'SystemRoot') "no SystemRoot: $($names -join ', ')"
    }
    Info "sealed names: $((Get-Content -LiteralPath $Calls | Where-Object { $_ -like 'NAMES*' } | Select-Object -First 1).Substring(6))"
}
Check 'SC-03' 'the sealed PATH is the program''s folder, System32 and the Windows folder' {
    Passed 'SC-01'
    $want = "$StubDir;$env:SystemRoot\System32;$env:SystemRoot"
    foreach ($l in (Get-Content -LiteralPath $Calls | Where-Object { $_ -like 'PATH*' })) {
        Need ($l.Substring(5) -eq $want) "PATH '$($l.Substring(5))', expected '$want'"
    }
}
Check 'SC-04' 'the sealed arguments ask for one JSON reply with no tools' {
    Passed 'SC-01'
    $a = (Get-Content -LiteralPath $Calls | Where-Object { $_ -like 'ARGS*' } | Select-Object -First 1).Substring(5)
    Info "sealed arguments: $a"
    Need ($a -match '^-p \| ' -and $a -match '--output-format \| json' -and $a -match '--tools \|  \|') "arguments: $a"
}
Check 'SC-05' 'an npm-style claude.cmd that calls node fails cleanly and quickly' {
    Passed 'FI-01'
    $vault = Join-Path $Work 'vault cmd'
    New-Vault $vault
    $shim = Join-Path $Work 'npm bin'
    New-Item -ItemType Directory -Force -Path $shim | Out-Null
    Set-Content -LiteralPath (Join-Path $shim 'cli.js') -Value 'console.log("{}")'
    Set-Content -LiteralPath (Join-Path $shim 'claude.cmd') -Value "@node `"%~dp0cli.js`" %*`r`n" -NoNewline
    foreach ($pair in @(@('extractor_lane', 'claude'), @('claude_bin', (Join-Path $shim 'claude.cmd')))) {
        $null = Run -Exe $Mcp -Argv @('switch', '--vault', $vault, $pair[0], $pair[1]) -Log "sc05-$($pair[0])"
    }
    $r = Run -Exe $Mcp -Argv @('index', $vault) -Log 'sc05-index' -Timeout 120
    Info "claude.cmd index: exit $($r.Code) in $($r.Ms) ms: $(Short ($r.Out + ' ' + $r.Err))"
    Need (-not $r.TimedOut -and $r.Ms -lt 60000) "took $($r.Ms) ms"
    # every note fails, so index reports an outage and counts no attempt (27 §2): a clear exit, not a hang
    Need ($r.Code -ne 0) "exit 0: $(Short $r.Out)"
    Need (($r.Out + $r.Err) -match "'node' is not recognized") "no message says why: $(Short ($r.Out + $r.Err))"
}

# ------------------------------------------------------------------ NS: the night script

$Script = Join-Path $Repo 'dev\night\night-windows.cmd'
$NightRc = { param($Log) $m = [regex]::Matches($Log, 'night done rc=(\d+)'); if ($m.Count) { [int]$m[$m.Count - 1].Groups[1].Value } else { $null } }
function Night-Log([string] $Folder) { $f = Join-Path $Folder 'nightly.log'; if (Test-Path -LiteralPath $f) { Get-Content -LiteralPath $f -Raw } else { '' } }
# runs the night by hand as typed in cmd.exe; returns the exit code, the new part of the log and its rc
function Night-ByHand([string] $ScriptPath, [string] $VaultArg, [hashtable] $Vars, [string] $Log) {
    $folder = Split-Path -Parent $ScriptPath
    $before = (Night-Log $folder).Length
    $r = Run-Cmd -Line "`"$ScriptPath`" $VaultArg" -Vars $Vars -Log $Log -Timeout 900
    $text = (Night-Log $folder).Substring($before)
    Copy-Item -LiteralPath (Join-Path $folder 'nightly.log') -Destination "$Logs\$Log.nightly.log" -ErrorAction SilentlyContinue
    [pscustomobject]@{ Code = $r.Code; Log = $text; Rc = (& $NightRc $text); Ms = $r.Ms }
}
$BinEnv = @{ ENIGMA_BIN = $Mcp }
Stop-Servers

Check 'NS-01' 'night-windows.cmd by hand in cmd.exe: log beside the script, %errorlevel% equals rc, 2 before the first confirmed Librarian run' {
    Passed 'FI-01'
    $n = Night-ByHand $Script "`"$VaultA`"" $BinEnv 'ns01-night'
    Info "night by hand: exit $($n.Code) in $($n.Ms) ms"
    Need ($n.Log -match 'night start') "no start line in nightly.log: $(Short $n.Log)"
    Need ($null -ne $n.Rc) 'no "night done rc=N" line'
    Need ($n.Code -eq $n.Rc) "exit $($n.Code), log rc=$($n.Rc)"
    Need ($n.Rc -eq 2) "rc=$($n.Rc): $(Short $n.Log)"
    $script:FirstNight = $n.Log
}
Check 'NS-05' 'ENIGMA_NIGHT_BIN defaults to enigma-night.exe beside ENIGMA_BIN' {
    Passed 'NS-01'
    # that night's own lines: the log beside the script is kept from one run of this proof to the next
    $t = $script:FirstNight
    Need ($t -notmatch 'is not recognized') 'a program was not found'
    Need ($t -match 'embed: coverage text') 'no output of enigma-night embed'
    Need ($t -match 'model server') 'no output of enigma-night stop'
}

# the documented Task Scheduler command, read out of README.md, so the tested command is the documented one
$readme = Get-Content -LiteralPath (Join-Path $Repo 'README.md') -Raw
$Documented = ([regex]::Match($readme, '(?m)^schtasks /Create /TN "Enigma night" .*$')).Value.TrimEnd()
$SchedDir = Join-Path $Work 'sched'
$SchedScript = Join-Path $SchedDir 'night-windows.cmd'
function Run-Task([string] $Log) {
    if ($NoTasks) { Skip 'this account has no desktop session' }
    $before = (Night-Log $SchedDir).Length
    $r = Run -Exe 'schtasks.exe' -Argv @('/Run', '/TN', 'Enigma night') -Log "$Log-run"
    Need ($r.Code -eq 0) "schtasks /Run: exit $($r.Code): $(Short ($r.Out + $r.Err))"
    $started = Eventually { (Night-Log $SchedDir).Length -gt $before } 90
    # 267009: running; 267011: has not run yet
    $done = $started -and (Eventually {
        (Night-Log $SchedDir).Substring($before) -match 'night done rc=' -and
        (Get-ScheduledTask -TaskName 'Enigma night').State -eq 'Ready' -and
        (Get-ScheduledTaskInfo -TaskName 'Enigma night').LastTaskResult -notin 267009, 267011
    } 600)
    $result = (Get-ScheduledTaskInfo -TaskName 'Enigma night').LastTaskResult
    $text = (Night-Log $SchedDir).Substring([Math]::Min($before, (Night-Log $SchedDir).Length))
    Copy-Item -LiteralPath (Join-Path $SchedDir 'nightly.log') -Destination "$Logs\$Log.nightly.log" -ErrorAction SilentlyContinue
    $null = Run -Exe 'schtasks.exe' -Argv @('/Query', '/TN', 'Enigma night', '/V', '/FO', 'LIST') -Log "$Log-query"
    [pscustomobject]@{ Started = $started; Done = $done; Result = $result; Log = $text; Rc = (& $NightRc $text) }
}
Check 'NS-02' 'the README''s schtasks /Create command, then /Run: Last Run Result equals the log''s rc' {
    Passed 'FI-01'
    Need ($Documented -ne '') 'no schtasks /Create line in README.md'
    New-Item -ItemType Directory -Force -Path $SchedDir | Out-Null
    # ENIGMA_BIN on the set line near the top of the script, as the README says: a task does not see this shell's variables
    $body = (Get-Content -LiteralPath $Script -Raw) -replace '(?m)^rem set "ENIGMA_BIN=C:\\path\\to\\enigma-mcp\.exe"', "set `"ENIGMA_BIN=$Mcp`""
    Need ($body -match [regex]::Escape("set `"ENIGMA_BIN=$Mcp`"")) 'no set line for ENIGMA_BIN in the script'
    [IO.File]::WriteAllText($SchedScript, $body)
    $line = $Documented.Replace('C:\path\night-windows.cmd', $SchedScript).Replace('D:\Vault', $VaultA)
    Need ($line -ne $Documented) 'the placeholders C:\path\night-windows.cmd and D:\Vault are not in the documented command'
    Info "task command: $line"
    $c = Run-Cmd -Line $line -Log 'ns02-create'
    Need ($c.Code -eq 0) "schtasks /Create: exit $($c.Code): $(Short ($c.Out + $c.Err))"
    $t = Run-Task 'ns02-task'
    Info "task run 1: done=$($t.Done) Last Run Result=$($t.Result) log rc=$($t.Rc)"
    Need ($t.Started) "the task did not start within 90 s (Last Run Result $($t.Result))"
    Need ($t.Done) "the task did not finish (Last Run Result $($t.Result))"
    Need ($null -ne $t.Rc) "no rc in the task's log: $(Short $t.Log)"
    Need ($t.Result -eq $t.Rc) "Last Run Result $($t.Result), log rc=$($t.Rc)"
    Need ($t.Log -notmatch 'is not recognized') "a program was not found: $(Short $t.Log)"
}
Check 'NS-06' 'under Task Scheduler (no HOME) the state folder is the one an interactive run uses' {
    Passed 'NS-02'
    $r = Run -Exe $Mcp -Argv @('mode', '--vault', $VaultA, 'lite') -Log 'ns06-lite'
    Need ($r.Code -eq 0) "mode lite: exit $($r.Code)"
    try {
        $t = Run-Task 'ns06-task'
        Need ($t.Done) 'the task did not finish'
        Need (([regex]::Matches($t.Log, 'lite: nothing to do')).Count -eq 2) "the task did not see lite set interactively: $(Short $t.Log)"
    } finally {
        $null = Run -Exe $Mcp -Argv @('mode', '--vault', $VaultA, 'full') -Log 'ns06-full'
    }
}

# path cases, on Lite vaults: every step opens the vault and prints quickly
function Lite-Vault([string] $Path) {
    New-Vault $Path
    $r = Run -Exe $Mcp -Argv @('mode', '--vault', $Path, 'lite') -Log 'lite-vault'
    Need ($r.Code -eq 0) "mode lite on $Path`: exit $($r.Code): $(Short $r.Err)"
}
function Night-Steps-Saw-Vault($N) {
    Need ($N.Code -eq $N.Rc) "exit $($N.Code), log rc=$($N.Rc)"
    Need (([regex]::Matches($N.Log, 'lite: nothing to do')).Count -eq 2) "stages and embed did not both open the vault: $(Short $N.Log)"
    Need ($N.Log -notmatch 'does not exist|is not a folder|not recognized') "log: $(Short $N.Log)"
}
$VaultB = Join-Path $Work 'night vault'
Check 'NS-03' 'a vault path ending in a backslash reaches every step' {
    Lite-Vault $VaultB
    $n = Night-ByHand $Script "`"$VaultB\`"" $BinEnv 'ns03-backslash'
    Night-Steps-Saw-Vault $n
    Need ($n.Rc -eq 2) "rc=$($n.Rc)"
}
Check 'NS-04' 'the script under a folder with spaces and parentheses' {
    Passed 'NS-03'
    $dir = Join-Path $Work 'Program Files (x86)\Enigma night'
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    Copy-Item -LiteralPath $Script -Destination $dir
    $n = Night-ByHand (Join-Path $dir 'night-windows.cmd') "`"$VaultB`"" $BinEnv 'ns04-parens'
    Need ((Night-Log $dir) -match 'night start') 'no nightly.log beside the script'
    Night-Steps-Saw-Vault $n
}
Check 'NS-07' 'a vault path holding ! and % reaches every step' {
    $v = Join-Path $Work 'vault 100% done!'
    Lite-Vault $v
    $n = Night-ByHand $Script "`"$v`"" $BinEnv 'ns07-bang'
    Night-Steps-Saw-Vault $n
}
Check 'NS-08' 'a wrong ENIGMA_BIN (no such file) gives 9009 and the later steps still run' {
    Passed 'NS-03'
    $n = Night-ByHand $Script "`"$VaultB`"" @{ ENIGMA_BIN = (Join-Path $Bin 'enigma-mcp-missing.exe'); ENIGMA_NIGHT_BIN = $Night } 'ns08-file'
    Need ($n.Log -match 'is not recognized') "no 'is not recognized': $(Short $n.Log)"
    Need ($n.Rc -eq 9009 -and $n.Code -eq 9009) "rc=$($n.Rc), exit $($n.Code)"
    Need (([regex]::Matches($n.Log, 'lite: nothing to do')).Count -eq 2) 'the later steps did not run'
}
Check 'NS-12' 'a wrong ENIGMA_BIN (no such folder) fails its steps and the later steps still run' {
    Passed 'NS-03'
    $n = Night-ByHand $Script "`"$VaultB`"" @{ ENIGMA_BIN = (Join-Path $Bin 'no such folder\enigma-mcp.exe'); ENIGMA_NIGHT_BIN = $Night } 'ns12-folder'
    Info "ENIGMA_BIN in a folder that does not exist: rc=$($n.Rc), exit $($n.Code)"
    Need ($n.Rc -ne 0 -and $n.Code -eq $n.Rc) "rc=$($n.Rc), exit $($n.Code): $(Short $n.Log)"
    Need (([regex]::Matches($n.Log, 'lite: nothing to do')).Count -eq 2) 'the later steps did not run'
}
Check 'NS-09' 'after one librarian --confirm-first-run by hand, the night ends with 0' {
    Passed 'NS-01'
    $r = Run -Exe $Mcp -Argv @('librarian', $VaultA, '--confirm-first-run') -Log 'ns09-confirm' -Timeout 600
    Need ($r.Code -eq 0) "librarian --confirm-first-run: exit $($r.Code): $(Short ($r.Out + $r.Err))"
    $n = Night-ByHand $Script "`"$VaultA`"" $BinEnv 'ns09-night'
    Need ($n.Rc -eq 0 -and $n.Code -eq 0) "rc=$($n.Rc), exit $($n.Code): $(Short $n.Log)"
    $script:GoodNight = $n.Log
}
Check 'NS-13' 'the night that ends with 0 saves its fact ledger and prints no operating-system error' {
    Passed 'NS-09'
    # a step's failure is a line in the log, not the night's code: the ledger could not be saved on Windows and the night still said 0
    $bad = @($script:GoodNight -split "`n" | Where-Object { $_ -match 'os error|Access is denied' })
    Need ($bad.Count -eq 0) "$(Short ($bad -join ' | '))"
    Need ($script:GoodNight -match '(?m)^facts: \d+ fact\(s\) from \d+ source\(s\)') 'no "facts: N fact(s) from M source(s)" line'
    Need (Test-Path -LiteralPath (Join-Path $script:StateA 'facts\ledger.json')) 'no facts\ledger.json in the state folder'
}
Check 'NS-10' 'the scheduled night after the confirmed Librarian run: Last Run Result 0' {
    Passed 'NS-02', 'NS-09'
    $t = Run-Task 'ns10-task'
    Need ($t.Done -and $t.Result -eq 0 -and $t.Rc -eq 0) "Last Run Result $($t.Result), log rc=$($t.Rc): $(Short $t.Log)"
}
Check 'NS-11' 'with no enigma-night.exe beside enigma-mcp.exe the stages step sets rc=9009' {
    Passed 'NS-09'
    $lonely = Join-Path $Work 'lonely'
    New-Item -ItemType Directory -Force -Path $lonely | Out-Null
    Copy-Item -LiteralPath $Mcp -Destination $lonely
    # vault one: its Librarian run was confirmed in NS-09, so the stages step is the first to fail
    $n = Night-ByHand $Script "`"$VaultA`"" @{ ENIGMA_BIN = (Join-Path $lonely 'enigma-mcp.exe') } 'ns11-lonely'
    Need ($n.Rc -eq 9009 -and $n.Code -eq 9009) "rc=$($n.Rc), exit $($n.Code): $(Short $n.Log)"
    Need ($n.Log -match 'is not recognized') "log: $(Short $n.Log)"
}
$null = Run -Exe 'schtasks.exe' -Argv @('/Delete', '/TN', 'Enigma night', '/F') -Log 'sched-delete'

# ------------------------------------------------------------------ LT: Lite

Stop-Servers
$VaultE = Join-Path $Work 'lite vault'
New-Vault $VaultE
Check 'LT-01' 'mode lite' {
    $r = Run -Exe $Mcp -Argv @('mode', '--vault', $VaultE, 'lite') -Log 'lt01-mode'
    Need ($r.Code -eq 0) "exit $($r.Code): $(Short $r.Err)"
    $r = Run -Exe $Mcp -Argv @('mode', '--vault', $VaultE) -Log 'lt01-show'
    Need ($r.Out.Trim() -eq 'lite') "mode shows '$(Short $r.Out)'"
}
Check 'LT-02' 'enigma-night embed prints "lite: nothing to do"' {
    Passed 'LT-01'
    $r = Run -Exe $Night -Argv @('embed', $VaultE, '--attended') -Log 'lt02-embed'
    Need ($r.Code -eq 0 -and $r.Out.Trim() -eq 'lite: nothing to do') "exit $($r.Code): $(Short $r.Out)"
    Need ((Servers).Count -eq 0) 'a model server was started'
}
Check 'LT-03' 'a search still answers, with the small model' {
    Passed 'LT-01'
    $s = Mcp-Session -Vault $VaultE -Queries @('ladle of warm stock') -Log 'lt03-mcp'
    $r = $s.Replies[0]
    Need ((First $r).path -eq 'Kitchen/Risotto.md') "first hit: $(Short $r.Raw)"
    Info "lite search: $(Short $r.Raw)"
}

# ------------------------------------------------------------------ FW: the first run of AGENTS.md (38), the night from Task Scheduler

Stop-Servers
$VaultF = Join-Path $Work 'first full'
$VaultG = Join-Path $Work 'first lite'
New-Vault $VaultF
New-Vault $VaultG
function Guide([string[]] $Argv, [string] $Log, [int] $Want = 0, [hashtable] $Vars = @{}) {
    $r = Run -Exe $Mcp -Argv $Argv -Vars $Vars -Log $Log -Timeout 600
    Need ($r.Code -eq $Want) "$($Argv -join ' '): exit $($r.Code), not $Want`: $(Short ($r.Out + $r.Err))"
    $r
}
# the owner's notes: everything outside Claude/ but the two guides that install-conventions adds
function Owned([string] $Vault) {
    (Get-ChildItem -LiteralPath $Vault -Recurse -File -Filter '*.md' |
        Where-Object { $_.FullName -notlike "$Vault\Claude\*" -and $_.Name -notin 'CLAUDE.md', 'AGENTS.md' } |
        Sort-Object FullName | ForEach-Object { "$($_.FullName) $((Get-FileHash -LiteralPath $_.FullName).Hash)" }) -join "`n"
}
# the stand-in's starts; -Sent leaves out its --version probes, which send nothing
function Call-Count([switch] $Sent) {
    $pattern = if ($Sent) { '^ARGS\t(?!--version)' } else { '^ARGS' }
    if (Test-Path -LiteralPath $Calls) { @(Select-String -LiteralPath $Calls -Pattern $pattern).Count } else { 0 }
}
# starts a task as its time would, and waits for its end; the log is the part of nightly.log this run added
function Run-Installed([string] $Task, [string] $State, [string] $Log) {
    if ($NoTasks) { Skip 'this account has no desktop session' }
    $file = Join-Path $State 'night\nightly.log'
    $before = if (Test-Path -LiteralPath $file) { (Get-Content -LiteralPath $file -Raw).Length } else { 0 }
    $from = (Get-Date).AddSeconds(-2)
    $r = Run -Exe 'schtasks.exe' -Argv @('/Run', '/TN', $Task) -Log "$Log-run"
    Need ($r.Code -eq 0) "schtasks /Run: exit $($r.Code): $(Short ($r.Out + $r.Err))"
    # 267009: running; 267011: has not run yet
    $done = Eventually {
        $i = Get-ScheduledTaskInfo -TaskName $Task
        $i.LastRunTime -ge $from -and $i.LastTaskResult -notin 267009, 267011 -and (Get-ScheduledTask -TaskName $Task).State -eq 'Ready'
    } 600
    $result = (Get-ScheduledTaskInfo -TaskName $Task).LastTaskResult
    # a night left running would hold the lock against the next one
    if (-not $done) { $null = Run -Exe 'schtasks.exe' -Argv @('/End', '/TN', $Task) -Log "$Log-end" }
    $text = if (Test-Path -LiteralPath $file) { (Get-Content -LiteralPath $file -Raw).Substring($before) } else { '' }
    Set-Content -LiteralPath "$Logs\$Log.nightly.log" -Value $text
    Need $done "the task did not finish (Last Run Result $result)"
    [pscustomobject]@{ Result = $result; Log = $text }
}
function Task-Start([string] $Task) {
    $t = Get-ScheduledTask -TaskName $Task -ErrorAction SilentlyContinue
    if ($t) { ([DateTime]$t.Triggers[0].StartBoundary).ToString('HH:mm', [cultureinfo]::InvariantCulture) } else { 'no task' }
}

Check 'FW-01' 'the guide''s commands under Full with a yes to Claude and no model files: each exits 0, and the agent passes its check' {
    Need (Test-Path -LiteralPath $StubExe) 'no stand-in claude.exe'
    $before = States
    $null = Guide @('install-conventions', $VaultF) 'fw01-conventions'
    $null = Guide @('mode', '--vault', $VaultF, 'full') 'fw01-mode'
    $script:StateF = Find-NewState $before
    $set = [ordered]@{ transcripts = 'off'; extractor_lane = 'claude'; claude_bin = $StubExe; agent_check = 'on'; keys_stage = 'off'; search_keys = 'off'; daily_calls = '60'; captions = 'off' }
    foreach ($k in $set.Keys) { $null = Guide @('switch', '--vault', $VaultF, $k, $set[$k]) "fw01-$k" }
    $r = Guide @('agent-check', '--vault', $VaultF) 'fw01-check'
    Need ($r.Out -match 'claude passed its safety check') "agent-check: $(Short ($r.Out + $r.Err))"
}
Check 'FW-02' 'the skills and both hooks install into an empty home folder' {
    $h = @{ HOME = (Join-Path $Work 'first home') }
    New-Item -ItemType Directory -Force -Path $h.HOME | Out-Null
    $null = Guide @('skill-sync') 'fw02-skills' 0 $h
    $null = Guide @('hook-sync', '--install') 'fw02-hooks' 0 $h
    $r = Guide @('hook-sync', '--check') 'fw02-check' 0 $h
    Need (($r.Out | ConvertFrom-Json).present.Count -eq 2) "present: $(Short $r.Out)"
}
Check 'FW-03' 'the first sweep: the warning, the preview, then once with --max-moves 0; no note of the owner''s changes' {
    Passed 'FW-01'
    $p = Guide @('schedule', 'print', '--job', 'night', $VaultF) 'fw03-print'
    Need ($p.Err -match 'no Librarian sweep has run on this vault yet' -and $p.Err -match '--confirm-first-run --max-moves 0') "warning: $(Short $p.Err)"
    $owned = Owned $VaultF
    $null = Guide @('librarian', $VaultF, '--dry-run') 'fw03-preview'
    $callsBefore = Call-Count -Sent
    $s = Guide @('librarian', $VaultF, '--confirm-first-run', '--max-moves', '0') 'fw03-sweep'
    Need ((Owned $VaultF) -eq $owned) 'a note of the owner''s changed or moved'
    Need ((Call-Count -Sent) -gt $callsBefore -and $s.Out -match '"processed": [1-9]') "the sweep read no note: $(Short $s.Out)"
}
Check 'FW-04' 'schedule install --job night makes both tasks at their times, and a second install leaves them so' {
    Passed 'FW-03'
    foreach ($n in 1, 2) {
        $r = Guide @('schedule', 'install', '--job', 'night', $VaultF, '--at', '03:30', '--', '--no-embed') "fw04-install$n"
        Need ($r.Out -match 'scheduled: the night at 03:30, the morning check at 05:05') "install $n`: $(Short $r.Out)"
        $at = "$(Task-Start 'Enigma night') and $(Task-Start 'Enigma morning check')"
        Need ($at -eq '03:30 and 05:05') "install $n`: the tasks start at $at"
    }
}
Check 'FW-05' 'the installed night reads a new note, takes a snapshot and ends with Last Run Result 0; so does the morning check' {
    Passed 'FW-04'
    Set-Content -LiteralPath (Join-Path $VaultF 'Kitchen\Soup.md') -Value "# Soup`n`nRoast the squash first.`n" -NoNewline
    $snaps = Join-Path $UserHome '.enigma-snapshots'
    $had = @(Get-ChildItem -LiteralPath $snaps -Directory -ErrorAction SilentlyContinue).Count
    $owned = Owned $VaultF; $callsBefore = Call-Count -Sent
    $t = Run-Installed 'Enigma night' $script:StateF 'fw05-night'
    Info "the installed night: Last Run Result $($t.Result)"
    Need ($t.Result -eq 0) "Last Run Result $($t.Result): $(Short $t.Log)"
    Need ($t.Log -match 'done rc=0' -and $t.Log -match 'processed=[1-9]') "log: $(Short $t.Log)"
    Need ((Call-Count -Sent) -gt $callsBefore) 'the new note was not read'
    Need (@(Get-ChildItem -LiteralPath $snaps -Directory).Count -gt $had) 'no snapshot was taken'
    Need ((Owned $VaultF) -eq $owned) 'a note of the owner''s changed or moved'
    $m = Run-Installed 'Enigma morning check' $script:StateF 'fw05-morning'
    Need ($m.Result -eq 0) "morning check: Last Run Result $($m.Result): $(Short $m.Log)"
}
Check 'FW-06' 'schedule uninstall removes both tasks' {
    Passed 'FW-04'
    $null = Guide @('schedule', 'uninstall', '--job', 'night') 'fw06-uninstall'
    $at = "$(Task-Start 'Enigma night') and $(Task-Start 'Enigma morning check')"
    Need ($at -eq 'no task and no task') "left: $at"
}
Check 'FW-07' 'the guide under Lite with a no to the cloud: the installed night ends with 0, says that nothing is sent, and starts no agent' {
    $before = States; $callsBefore = Call-Count; $path = @{ PATH = "$StubDir;$env:PATH"; ENIGMA_EXTRACTOR = 'claude' }  # what would be started if the no were ignored
    $null = Guide @('install-conventions', $VaultG) 'fw07-conventions'
    $null = Guide @('mode', '--vault', $VaultG, 'lite') 'fw07-mode'
    $state = Find-NewState $before
    $null = Guide @('fetch', '--vault', $VaultG, 'small') 'fw07-fetch'
    $null = Guide @('switch', '--vault', $VaultG, 'extractor_lane', 'none') 'fw07-no'
    $owned = Owned $VaultG
    $null = Guide @('librarian', $VaultG, '--dry-run') 'fw07-preview' 0 $path
    $null = Guide @('librarian', $VaultG, '--confirm-first-run', '--max-moves', '0') 'fw07-sweep' 0 $path
    $null = Guide @('schedule', 'install', '--job', 'night', $VaultG, '--at', '03:30') 'fw07-install'
    $t = Run-Installed 'Enigma night' $state 'fw07-night'
    Need ($t.Result -eq 0) "Last Run Result $($t.Result): $(Short $t.Log)"
    Need ($t.Log -match 'extractor_lane is none: nothing is sent' -and $t.Log -notmatch 'no cloud lane is recorded') "log: $(Short $t.Log)"
    Need ((Call-Count) -eq $callsBefore) 'an agent was started after a no'
    Need ((Owned $VaultG) -eq $owned) 'a note of the owner''s changed or moved'
}
foreach ($t in 'Enigma night', 'Enigma morning check') { $null = Run -Exe 'schtasks.exe' -Argv @('/Delete', '/TN', $t, '/F') -Log 'fw-delete' }

# ------------------------------------------------------------------ the end

Stop-Servers
$keep = Join-Path $Logs 'state'
New-Item -ItemType Directory -Force -Path $keep | Out-Null
Get-ChildItem -LiteralPath $StateRoot -Recurse -File -Include '*.log', '*.jsonl', 'switches.json', 'helper.lock' -ErrorAction SilentlyContinue |
    ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $keep ("$($_.Directory.Name)-$($_.Name)")) }
Copy-Item -LiteralPath $Calls -Destination $keep -ErrorAction SilentlyContinue
$counts = $script:Results.Values | Group-Object | ForEach-Object { "$($_.Count) $($_.Name)" }
$summary = "SUMMARY $($counts -join ', ') of $($script:Results.Count) checks"
Write-Host $summary
Add-Content -LiteralPath (Join-Path $Logs 'results.txt') -Value $summary
if ($script:Results.Values -contains 'FAIL') { exit 1 }
exit 0
