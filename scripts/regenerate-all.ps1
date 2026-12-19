[CmdletBinding()]
param(
    # Optional bootstrap tangle.exe passed to the individual scripts.
    # Without it: pooltype uses tangle on PATH or TeX Live 2026, while
    # tangle/weave/tex/etex use the checked-in Rust TANGLE binary.
    [string]$Tangle
)

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
Set-Location -LiteralPath $repoRoot

# Everything generated as intermediate data goes to the ignored build/
# directory; targets/*/src/*.rs and crates/web2rust-runtime/src/tex_pool.rs
# are regenerated Rust sources and stay in version control.
$scripts = @(
    'regenerate-pooltype.ps1',
    'regenerate-tangle.ps1',
    'regenerate-weave.ps1',
    'regenerate-tex.ps1',
    'regenerate-etex.ps1',
    'regenerate-dvitype.ps1',
    'regenerate-bibtex.ps1'
)
foreach ($script in $scripts) {
    Write-Host "=== $script ==="
    $arguments = @('-NoProfile', '-File', (Join-Path $PSScriptRoot $script))
    if ($Tangle) {
        $arguments += @('-Tangle', $Tangle)
    }
    & pwsh @arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$script failed with exit code $LASTEXITCODE"
    }
}

Write-Host 'All intermediates are under build/ (ignored); generated Rust sources are up to date.'
Write-Host 'Run `cargo test --workspace` to confirm every generated artifact is in sync.'
