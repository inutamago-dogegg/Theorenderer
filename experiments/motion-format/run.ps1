$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
    $cli = Get-Command codex.exe,codex.cmd -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($cli) { node ./run.mjs $cli.Source }
    else { node ./run.mjs }
    if ($LASTEXITCODE -ne 0) { throw 'Experiment paused. Run the same command to resume.' }
} finally { Pop-Location }
