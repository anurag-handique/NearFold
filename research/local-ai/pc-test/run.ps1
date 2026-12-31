# Times two AI models on a Windows PC with the questions in questions.json.
# usage: powershell -NoProfile -ExecutionPolicy Bypass -File run.ps1 <check|download|test|clean>
# Everything stays in the folder of this script. Nothing is installed. Only "download" uses the internet.
param([ValidateSet('check', 'download', 'test', 'clean')][string]$Step = 'check',
      [string]$ServerFolder, [string]$ModelFolder, [string]$Only, [int]$Limit = 0)  # the last four are for trying the script elsewhere
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
$here = $PSScriptRoot
$windows = $env:OS -eq 'Windows_NT'
if (-not $ServerFolder) { $ServerFolder = Join-Path $here 'llama' }
if (-not $ModelFolder) { $ModelFolder = Join-Path $here 'models' }
$results = Join-Path $here 'results.txt'
$GiB = 1GB

# llama.cpp 1.2.0, build b13368 of 16 December 2026
$program = @{ Url = 'https://github.com/ggml-org/llama.cpp/releases/download/b13368/llama-b13368-bin-win-cpu-x64.zip'
    Size = 27446602; Sha = '6ddc1b22f4d41c191097cb1474e6ccc64d76f006c2b178cb04c61e64cddc103f' }
$models = @(
    @{ Name = 'Gemma 4 E2B'; Key = 'gemma4-e2b'; File = 'gemma-4-E2B-it-qat-UD-Q4_K_XL.gguf'; Repo = 'ai/gemma4'
        Size = 2620370976; Sha = 'e531007218dfab990486a5de7676a6932d6ea8dea233d1f698d7c21cf8a16889' },
    @{ Name = 'Qwen3.5 4B'; Key = 'qwen3.5-4b'; File = 'Qwen3.5-4B-Q4_K_M.gguf'; Repo = 'ai/qwen3.5'
        Size = 2740937888; Sha = '00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4' })
$NeedFree = 3.5   # GiB of free memory below which the test does not start
$GoodFree = 5.0   # GiB below which the times may be slowed by a shortage of memory

function Get-FreeMemory {
    if ($windows) { return (Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory * 1KB / $GiB }
    return [double]((Select-String -Path /proc/meminfo -Pattern 'MemAvailable:\s+(\d+)').Matches[0].Groups[1].Value) * 1KB / $GiB
}
function Test-Sha([string]$path, [string]$sha) {
    return (Test-Path -LiteralPath $path) -and ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -eq $sha)
}
function Say([string]$text) {
    Write-Host $text
    [IO.File]::AppendAllText($results, $text + "`r`n", (New-Object Text.UTF8Encoding $true))
}
function Get-File([string]$url, [string]$path, [string]$sha, [string]$token) {
    if (Test-Sha $path $sha) { Write-Host "already here: $(Split-Path $path -Leaf)"; return }
    $part = "$path.part"
    $options = @('--fail', '--location', '--silent', '--show-error', '--proto', '=https', '--proto-redir', '=https', '--output', $part)
    if ($token) { $options += @('--header', "Authorization: Bearer $token") }
    & curl.exe @options $url
    if ($LASTEXITCODE -ne 0) { throw "Download failed (curl error $LASTEXITCODE): $url" }
    if (-not (Test-Sha $part $sha)) { Remove-Item -LiteralPath $part; throw "Wrong fingerprint, file deleted: $(Split-Path $path -Leaf)" }
    Move-Item -LiteralPath $part -Destination $path -Force
    Write-Host "downloaded, fingerprint correct: $(Split-Path $path -Leaf)"
}
function Send-Question([int]$port, [string]$key, [string]$body) {
    $request = [Net.HttpWebRequest]::Create("http://127.0.0.1:$port/v1/chat/completions")
    $request.Method = 'POST'; $request.ContentType = 'application/json'; $request.Proxy = $null
    $request.Timeout = 300000; $request.ReadWriteTimeout = 300000
    $request.Headers.Add('Authorization', "Bearer $key")
    $bytes = [Text.Encoding]::UTF8.GetBytes($body)
    $stream = $request.GetRequestStream(); $stream.Write($bytes, 0, $bytes.Length); $stream.Close()
    $response = $request.GetResponse()
    $reader = New-Object IO.StreamReader($response.GetResponseStream(), [Text.Encoding]::UTF8)
    try { return $reader.ReadToEnd() | ConvertFrom-Json } finally { $reader.Close(); $response.Close() }
}
# The same rules as scripts/score.py: 'right', 'refused' or 'wrong'.
function Get-Verdict($question, $reply) {
    if ($null -eq $reply) { return 'wrong' }
    $empty = (-not $reply.found) -or ([string]$reply.answer).Trim() -eq ''
    if ($question.gold.Count -eq 0) { if ($empty -or [regex]::IsMatch($reply.answer, $data.says_no, 'IgnoreCase')) { return 'right' } else { return 'wrong' } }
    if ($empty) { return 'refused' }
    foreach ($m in $question.must) { if (-not [regex]::IsMatch($reply.answer, $m, 'IgnoreCase')) { return 'wrong' } }
    foreach ($b in $question.bad) { if ([regex]::IsMatch($reply.answer, $b)) { return 'wrong' } }
    return 'right'
}
function Get-Middle($values) {
    $s = @($values | Sort-Object); if ($s.Count -eq 0) { return 0 }
    if ($s.Count % 2) { return $s[($s.Count - 1) / 2] }
    return ($s[$s.Count / 2 - 1] + $s[$s.Count / 2]) / 2
}

function Invoke-Model($model, $questions, [int]$threads, [bool]$full) {
    $path = Join-Path $ModelFolder $model.File
    if (-not (Test-Sha $path $model.Sha)) { throw "Missing or wrong file: $($model.File). Run the download step." }
    $free = Get-FreeMemory
    if ($free -lt $NeedFree) { Say ("{0}: NOT RUN, only {1:N1} GiB of memory free" -f $model.Name, $free); return }
    $listener = New-Object Net.Sockets.TcpListener([Net.IPAddress]::Loopback, 0)
    $listener.Start(); $port = $listener.LocalEndpoint.Port; $listener.Stop()
    $key = [Guid]::NewGuid().ToString('N')
    $exe = Join-Path $ServerFolder $(if ($windows) { 'llama-server.exe' } else { 'llama-server' })
    $arguments = "-m `"$path`" -c 4096 -np 1 -t $threads --host 127.0.0.1 --port $port --jinja --reasoning-budget 0 " +
        '-ngl 0 --cache-ram 0 --ctx-checkpoints 0 --no-mmproj --offline --no-ui'
    $start = @{ FilePath = $exe; ArgumentList = $arguments; PassThru = $true
        RedirectStandardOutput = (Join-Path $here 'server-out.log'); RedirectStandardError = (Join-Path $here 'server.log') }
    if ($windows) { $start.WindowStyle = 'Hidden' }
    $env:LLAMA_API_KEY = $key
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $server = Start-Process @start
    $null = $server.Handle
    $env:LLAMA_API_KEY = $null
    try {
        $ready = $false
        while (-not $ready) {
            if ($server.HasExited) { throw "llama-server stopped while starting. See server.log." }
            if ($clock.Elapsed.TotalSeconds -gt 300) { throw 'llama-server was not ready after 5 minutes.' }
            Start-Sleep -Milliseconds 250
            try {
                $r = [Net.HttpWebRequest]::Create("http://127.0.0.1:$port/health"); $r.Proxy = $null; $r.Timeout = 2000
                $r.GetResponse().Close(); $ready = $true
            } catch { $ready = $false }
        }
        $load = $clock.Elapsed.TotalSeconds
        $rows = @(); $lowest = Get-FreeMemory; $failures = 0
        foreach ($q in $questions) {
            $clock.Restart(); $answer = $null; $raw = $null
            try {
                $raw = Send-Question $port $key $q.body
                try { $answer = $raw.choices[0].message.content | ConvertFrom-Json } catch { $answer = $null }
            } catch { $failures++; Write-Host "  $($q.id) failed: $($_.Exception.Message)" }
            $seconds = $clock.Elapsed.TotalSeconds
            $lowest = [Math]::Min($lowest, (Get-FreeMemory))
            $rows += [pscustomobject]@{ Id = $q.id; Kind = $q.kind; Seconds = $seconds; Verdict = Get-Verdict $q $answer
                Read = $raw.timings.prompt_per_second; Write = $raw.timings.predicted_per_second; Text = $answer.answer }
            Write-Host ("  {0} of {1}: {2:N0} s" -f $rows.Count, @($questions).Count, $seconds)
            if ($failures -ge 2) { Write-Host '  stopped after two failures'; break }
        }
        $server.Refresh()
        $peak = $server.PeakWorkingSet64 / $GiB
        $private = $(if ($windows) { $server.PeakPagedMemorySize64 } else { $server.PrivateMemorySize64 }) / $GiB
    } finally {
        if (-not $server.HasExited) { $server.Kill(); $server.WaitForExit() }
    }
    $times = @($rows | ForEach-Object { $_.Seconds })
    Say ("{0}, {1} threads: middle time {2:N1} s, slowest {3:N1} s, reading {4:N0} and writing {5:N1} tokens per second" -f `
            $model.Name, $threads, (Get-Middle $times), ($times | Measure-Object -Maximum).Maximum,
        (Get-Middle @($rows | ForEach-Object { $_.Read })), (Get-Middle @($rows | ForEach-Object { $_.Write })))
    if (-not $full) { return }
    Say ("  started in {0:N0} s; free memory {1:N1} GiB before, {2:N1} GiB at the lowest" -f $load, $free, $lowest)
    Say ("  peak memory {0:N1} GiB with the model file, {1:N1} GiB reserved by the program" -f $peak, $private)
    $count = { param($kinds) $k = @($rows | Where-Object { $kinds -contains $_.Kind })
        "{0} of {1}" -f @($k | Where-Object { $_.Verdict -eq 'right' }).Count, $k.Count }
    Say ("  right: {0} (English {1}, Hindi {2}, mixed {3}, not in the papers {4}, hidden instruction {5})" -f `
        (& $count @('en', 'hi', 'x', 'none', 'inj')), (& $count @('en')), (& $count @('hi')), (& $count @('x')), (& $count @('none')), (& $count @('inj')))
    $ids = @($rows | ForEach-Object { $_.Id })
    $cloud = @($questions | Where-Object { $ids -contains $_.id -and $_.cloud.($model.Key) -eq 'right' }).Count
    Say ("  the same questions on the cloud machine: {0} right" -f $cloud)
    foreach ($row in $rows) { Say ("  {0} {1} {2:N1} s: {3}" -f $row.Id, $row.Verdict, $row.Seconds, $row.Text) }
}

$total = $program.Size; foreach ($m in $models) { $total += $m.Size }
$data = [IO.File]::ReadAllText((Join-Path $here 'questions.json'), [Text.Encoding]::UTF8) | ConvertFrom-Json
switch ($Step) {
    'check' {
        $ok = $true
        if ($windows) {
            $os = Get-CimInstance Win32_OperatingSystem; $cpu = @(Get-CimInstance Win32_Processor)[0]
            Write-Host "$($os.Caption) $($os.Version); $($cpu.Name.Trim()), $($cpu.NumberOfCores) cores; PowerShell $($PSVersionTable.PSVersion)"
            Write-Host ("Memory: {0:N1} GiB in total" -f ($os.TotalVisibleMemorySize * 1KB / $GiB))
            $disk = (New-Object IO.DriveInfo ([IO.Path]::GetPathRoot($here))).AvailableFreeSpace / 1e9
            Write-Host ("Disk space free: {0:N0} GB; needed: 6 GB" -f $disk); if ($disk -lt 6) { $ok = $false }
            foreach ($dll in 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
                if (-not (Test-Path (Join-Path $env:WINDIR "System32\$dll"))) { Write-Host "MISSING: $dll (Microsoft Visual C++ runtime)"; $ok = $false }
            }
            if (-not (Get-Command curl.exe -ErrorAction SilentlyContinue)) { Write-Host 'MISSING: curl.exe'; $ok = $false }
        }
        $free = Get-FreeMemory
        Write-Host ("Memory free now: {0:N1} GiB; at least {1:N1} needed to start, {2:N1} for fair times" -f $free, $NeedFree, $GoodFree)
        if ($free -lt $NeedFree) { $ok = $false }
        Write-Host ("The download step would fetch {0:N2} GB: llama.cpp {1:N0} MB" -f ($total / 1e9), ($program.Size / 1e6))
        foreach ($m in $models) { Write-Host ("  {0}: {1:N2} GB from Docker Hub ({2})" -f $m.Name, ($m.Size / 1e9), $m.Repo) }
        Write-Host $(if ($ok) { 'READY' } else { 'NOT READY, see above' })
    }
    'download' {
        if (-not $windows) { throw 'The download step is for Windows.' }
        $null = New-Item -ItemType Directory -Force -Path $ModelFolder
        $zip = Join-Path $here 'llama.zip'
        Get-File $program.Url $zip $program.Sha
        Expand-Archive -LiteralPath $zip -DestinationPath $ServerFolder -Force
        foreach ($m in $models) {
            $token = ((& curl.exe --fail --silent --show-error "https://auth.docker.io/token?service=registry.docker.io&scope=repository:$($m.Repo):pull") | ConvertFrom-Json).token
            if (-not $token) { throw 'Docker Hub gave no download token.' }
            Get-File "https://registry-1.docker.io/v2/$($m.Repo)/blobs/sha256:$($m.Sha)" (Join-Path $ModelFolder $m.File) $m.Sha $token
        }
        Write-Host 'DOWNLOADED'
    }
    'test' {
        if ($windows -and -not (Test-Sha (Join-Path $here 'llama.zip') $program.Sha)) { throw 'llama.cpp is missing. Run the download step.' }
        $questions = @($data.questions); if ($Limit) { $questions = @($questions | Select-Object -First $Limit) }
        if (Test-Path -LiteralPath $results) { Remove-Item -LiteralPath $results }
        Say "Test of two AI models, $(Get-Date -Format 'yyyy-MM-dd HH:mm'), llama.cpp b13368, $($questions.Count) questions"
        if ($windows) {
            $cpu = @(Get-CimInstance Win32_Processor)[0]; $os = Get-CimInstance Win32_OperatingSystem
            Say ("{0}, {1} cores, {2:N1} GiB memory, {3} {4}" -f $cpu.Name.Trim(), $cpu.NumberOfCores, ($os.TotalVisibleMemorySize * 1KB / $GiB), $os.Caption, $os.Version)
            $battery = @(Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue)
            if ($battery.Count -and $battery[0].BatteryStatus -eq 1) { Say 'WARNING: on battery, so slower than normal' }
        }
        if ((Get-FreeMemory) -lt $GoodFree) { Say ("WARNING: only {0:N1} GiB of memory free, so times may be slower than normal" -f (Get-FreeMemory)) }
        foreach ($m in $models) {
            if ($Only -and $m.Key -ne $Only) { continue }
            Write-Host "$($m.Name):"
            try {
                Invoke-Model $m $questions 4 $true
                Invoke-Model $m @($questions | Select-Object -First 3) 6 $false   # the same with all six cores
            } catch { Say "$($m.Name): FAILED, $($_.Exception.Message)" }
        }
        Write-Host "FINISHED, results are in results.txt"
    }
    'clean' {
        foreach ($name in 'llama', 'models', 'llama.zip', 'llama.zip.part', 'server.log', 'server-out.log') {
            $path = Join-Path $here $name
            if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Recurse -Force }
        }
        Write-Host 'The models, llama.cpp and logs are deleted. results.txt, questions.json and run.ps1 are left.'
    }
}
