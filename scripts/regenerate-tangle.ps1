[CmdletBinding()]
param(
    # Optional path to a bootstrap tangle executable (for example TeX Live's
    # tangle.exe).  Without it the already-checked-in Rust TANGLE binary is
    # used to self-host; it must reproduce the generated build/tangle.p.
    [string]$Tangle
)

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
Set-Location -LiteralPath $repoRoot

function Invoke-Checked {
    param([string]$Description, [scriptblock]$Action)
    & $Action
    if ($LASTEXITCODE -ne 0) {
        throw "$Description failed with exit code $LASTEXITCODE"
    }
}

function Invoke-TangleInScratch {
    param([string]$Driver, [string]$Label)
    $scratch = Join-Path ([IO.Path]::GetTempPath()) ("web2rust-tangle-$Label-" + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $scratch | Out-Null
    try {
        Copy-Item -LiteralPath (Join-Path $repoRoot 'sources\tangle.web'), (Join-Path $repoRoot 'changes\tangle.ch') -Destination $scratch
        Push-Location -LiteralPath $scratch
        try {
            & $Driver tangle.web tangle.ch *> (Join-Path $scratch 'stdout.txt')
            if ($LASTEXITCODE -ne 0) {
                throw "$Driver failed with exit code $LASTEXITCODE while processing tangle.web"
            }
        }
        finally {
            Pop-Location
        }
        $result = Join-Path $scratch 'tangle.p'
        if (-not (Test-Path -LiteralPath $result)) {
            throw "$Driver did not produce tangle.p"
        }
        $outPath = Join-Path ([IO.Path]::GetTempPath()) ("web2rust-tangle-$Label-result-" + [guid]::NewGuid().ToString('N') + '.p')
        Copy-Item -LiteralPath $result -Destination $outPath
        return $outPath
    }
    finally {
        Remove-Item -LiteralPath $scratch -Recurse -Force -ErrorAction SilentlyContinue
    }
}

# Build the current self-hosted binary first.  This is the artifact that is
# validated and used for regeneration unless an explicit bootstrap driver is
# given.
Invoke-Checked 'cargo build -p tangle' { cargo build -p tangle }
$rustTangle = Join-Path $repoRoot 'target\debug\tangle.exe'
$driver = if ($Tangle) {
    (Resolve-Path -LiteralPath $Tangle).Path
} else {
    $rustTangle
}

Write-Host "Bootstrap driver: $driver"
$build = Join-Path $repoRoot 'build'
New-Item -ItemType Directory -Force -Path $build | Out-Null
$pascal = Join-Path $build 'tangle.p'
$rustOut = Join-Path $repoRoot 'targets\tangle\src\tangle.rs'
$astOut = Join-Path $build 'tangle.ast'
$generated = Invoke-TangleInScratch -Driver $driver -Label 'regen'
try {
    Copy-Item -LiteralPath $generated -Destination $pascal -Force
    Write-Host 'Wrote build/tangle.p'
}
finally {
    Remove-Item -LiteralPath $generated -ErrorAction SilentlyContinue
}

Invoke-Checked 'web2rust compile tangle.p' {
    cargo run --quiet -p web2rust-cli -- compile $pascal -o $rustOut --program-name tangle --target tangle --unchecked-index
}
Write-Host 'Wrote targets/tangle/src/tangle.rs'

$astLines = & cargo run --quiet -p web2rust-cli -- parse $pascal
if ($LASTEXITCODE -ne 0) {
    throw "web2rust parse failed with exit code $LASTEXITCODE"
}
$astText = (($astLines | ForEach-Object { "$_" }) -join "`n") + "`n"
[IO.File]::WriteAllText($astOut, $astText, [Text.UTF8Encoding]::new($false))
Write-Host 'Wrote build/tangle.ast'

# Rebuild from the regenerated Rust source and prove the self-host fixpoint:
# the new Rust TANGLE must generate exactly the generated build/tangle.p.
Invoke-Checked 'cargo build -p tangle (self-hosted)' { cargo build -p tangle }
$selfHosted = Invoke-TangleInScratch -Driver $rustTangle -Label 'verify'
try {
    $selfHostedBytes = [IO.File]::ReadAllBytes($selfHosted)
    $checkedInBytes = [IO.File]::ReadAllBytes($pascal)
    if (-not [Linq.Enumerable]::SequenceEqual($selfHostedBytes, $checkedInBytes)) {
        throw 'self-host verification failed: Rust TANGLE does not reproduce build/tangle.p'
    }
    Write-Host 'Self-host fixpoint verified: target/debug/tangle.exe reproduces build/tangle.p.'
}
finally {
    Remove-Item -LiteralPath $selfHosted -ErrorAction SilentlyContinue
}

Write-Host 'Run `cargo test --workspace` to confirm every generated artifact is in sync.'
