param(
    [ValidateSet('serve', 'batch')][string]$Mode = 'serve',
    [int]$Port = 6211,
    [string]$Output = 'balance-results'
)
$ErrorActionPreference = 'Stop'
$balanceRepo = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$balanceSnapshot = Join-Path $PSScriptRoot 'snapshot-2026-11-04.json'
$balanceSuite = Join-Path $PSScriptRoot 'suite.json'
$balanceArgs = @($Mode, $balanceSnapshot, $balanceSuite)
if ($Mode -eq 'serve') { $balanceArgs += $Port.ToString() }
else { $balanceArgs += $Output }
Push-Location $balanceRepo
try {
    if (Get-Command cargo -ErrorAction SilentlyContinue) {
        & cargo run -p ac-game-server --bin ac-balance -- @balanceArgs
    } else {
        $balanceExecutable = Join-Path $balanceRepo 'target/debug/ac-balance.exe'
        if (-not (Test-Path -LiteralPath $balanceExecutable)) {
            throw 'Build ac-balance with cargo first, or install Rust and add cargo to PATH.'
        }
        & $balanceExecutable @balanceArgs
    }
    if ($LASTEXITCODE -ne 0) { throw "ac-balance failed: $LASTEXITCODE" }
} finally { Pop-Location }
