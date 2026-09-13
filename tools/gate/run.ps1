# Ambient Translate gate runner.
# Real command execution only: missing tool => NOT_RUN with recorded exitCode.
# Logs go to docs/evidence/gate-runs/<timestamp>/ (gitignored *.log? No - keep them, they are synthetic-only).
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('planning', 'core', 'contracts', 'web', 'all')]
    [string]$Node
)

$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent $PSScriptRoot | Split-Path -Parent
Set-Location $root

$stamp = (Get-Date).ToUniversalTime().ToString('yyyyMMddTHHmmssfffffffZ')
$runDir = Join-Path $root "docs/evidence/gate-runs/$stamp"
New-Item -ItemType Directory -Force -Path $runDir | Out-Null

$results = [System.Collections.Generic.List[object]]::new()

function Invoke-Step {
    param([string]$Name, [string[]]$Command)
    $logRel = "docs/evidence/gate-runs/$stamp/$Name.log"
    $logAbs = Join-Path $root $logRel
    if ($Command.Count -eq 1) { $exe = $Command[0]; $args = @() } else { $exe = $Command[0]; $args = $Command[1..($Command.Count - 1)] }
    & $exe @args *> $logAbs
    $code = $LASTEXITCODE
    $script:results.Add([ordered]@{
        node = $Node; step = $Name; command = ($Command -join ' ');
        exitCode = $code; logPath = $logRel
    })
    Write-Host ("{0,-40} exit={1}" -f $Name, $code)
    return $code
}

function Test-CommandExists {
    param([string]$Name)
    return [bool](Get-Command $Name -ErrorAction SilentlyContinue)
}

switch ($Node) {
    'planning' {
        Invoke-Step 'validate-planning-artifact' @('python', 'tools/validate_planning.py', '--mode', 'artifact-only') | Out-Null
    }
    'core' {
        if (-not (Test-CommandExists 'cargo')) {
            Write-Host 'cargo NOT INSTALLED -> core NOT_RUN'
            $results.Add([ordered]@{ node = 'core'; step = 'cargo'; command = 'cargo'; exitCode = $null; logPath = $null; status = 'NOT_RUN' })
        } else {
            Invoke-Step 'cargo-fmt-check' @('cargo', 'fmt', '--all', '--check') | Out-Null
            Invoke-Step 'cargo-clippy' @('cargo', 'clippy', '--workspace', '--all-targets', '--', '-D', 'warnings') | Out-Null
            Invoke-Step 'cargo-test' @('cargo', 'test', '--workspace') | Out-Null
        }
    }
    'contracts' {
        if (Test-Path 'tools/contracts/validate_contracts.py') {
            Invoke-Step 'validate-contracts' @('python', 'tools/contracts/validate_contracts.py') | Out-Null
        } else {
            Write-Host 'contracts validator not implemented yet -> NOT_RUN (expected until P1)'
            $results.Add([ordered]@{ node = 'contracts'; step = 'validate-contracts'; command = 'python tools/contracts/validate_contracts.py'; exitCode = $null; logPath = $null; status = 'NOT_RUN' })
        }
    }
    'web' {
        if (-not (Test-CommandExists 'pnpm')) {
            Write-Host 'pnpm NOT INSTALLED -> web NOT_RUN'
            $results.Add([ordered]@{ node = 'web'; step = 'pnpm'; command = 'pnpm'; exitCode = $null; logPath = $null; status = 'NOT_RUN' })
        } elseif (-not (Test-Path 'extensions/browser-extension/package.json')) {
            Write-Host 'web workspace not implemented yet -> NOT_RUN (expected until P3)'
            $results.Add([ordered]@{ node = 'web'; step = 'pnpm-build'; command = 'pnpm -C extensions/browser-extension build'; exitCode = $null; logPath = $null; status = 'NOT_RUN' })
        } else {
            Invoke-Step 'pnpm-install' @('pnpm', '-C', 'extensions/browser-extension', 'install') | Out-Null
            Invoke-Step 'pnpm-lint' @('pnpm', '-C', 'extensions/browser-extension', 'lint') | Out-Null
            Invoke-Step 'pnpm-typecheck' @('pnpm', '-C', 'extensions/browser-extension', 'typecheck') | Out-Null
            Invoke-Step 'pnpm-test' @('pnpm', '-C', 'extensions/browser-extension', 'test') | Out-Null
            Invoke-Step 'pnpm-build' @('pnpm', '-C', 'extensions/browser-extension', 'build') | Out-Null
        }
    }
    'all' {
        foreach ($n in 'planning', 'contracts', 'core', 'web') { & $PSCommandPath -Node $n }
        exit $LASTEXITCODE
    }
}

$failed = @($results | Where-Object { $_.exitCode -ne 0 -and $_.exitCode -ne $null })
$manifest = [ordered]@{
    node = $Node; timestampUtc = (Get-Date).ToUniversalTime().ToString('o')
    workingDirectory = $root
    steps = $results
    status = if ($failed.Count -gt 0) { 'FAIL' } else { 'PASS' }
}
$manifest | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $runDir 'manifest.json')
Write-Host "gate=$Node status=$($manifest.status) evidence=$runDir"
if ($manifest.status -eq 'FAIL') { exit 1 } else { exit 0 }
