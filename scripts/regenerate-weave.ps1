[CmdletBinding()]
param(
    # Optional path to a bootstrap Tangle executable.  By default the
    # already-built Rust TANGLE (target\debug\tangle.exe) processes
    # weave.web + changes\weave.ch; TeX Live's tangle.exe produces the same
    # weave.p and can be passed explicitly for a clean bootstrap.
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
    $scratch = Join-Path ([IO.Path]::GetTempPath()) ("web2rust-weave-$Label-" + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $scratch | Out-Null
    try {
        Copy-Item -LiteralPath (Join-Path $repoRoot 'sources\weave.web'), (Join-Path $repoRoot 'changes\weave.ch') -Destination $scratch
        Push-Location -LiteralPath $scratch
        try {
            & $Driver weave.web weave.ch *> (Join-Path $scratch 'tangle.log')
            if ($LASTEXITCODE -ne 0) {
                throw "$Driver failed with exit code $LASTEXITCODE while processing weave.web"
            }
        }
        finally {
            Pop-Location
        }
        $result = Join-Path $scratch 'weave.p'
        if (-not (Test-Path -LiteralPath $result)) {
            throw "$Driver did not produce weave.p"
        }
        $outPath = Join-Path ([IO.Path]::GetTempPath()) ("web2rust-weave-$Label-result-" + [guid]::NewGuid().ToString('N') + '.p')
        Copy-Item -LiteralPath $result -Destination $outPath
        return $outPath
    }
    finally {
        Remove-Item -LiteralPath $scratch -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if ($Tangle) {
    $driver = (Resolve-Path -LiteralPath $Tangle).Path
} else {
    Invoke-Checked 'cargo build -p tangle' { cargo build -p tangle }
    $driver = Join-Path $repoRoot 'target\debug\tangle.exe'
}
Write-Host "Tangle driver: $driver"
$build = Join-Path $repoRoot 'build'
New-Item -ItemType Directory -Force -Path $build | Out-Null
$pascal = Join-Path $build 'weave.p'
$rustOut = Join-Path $repoRoot 'targets\weave\src\weave.rs'
$astOut = Join-Path $build 'weave.ast'
$generated = Invoke-TangleInScratch -Driver $driver -Label 'regen'
try {
    Copy-Item -LiteralPath $generated -Destination $pascal -Force
    Write-Host 'Wrote build/weave.p'
}
finally {
    Remove-Item -LiteralPath $generated -ErrorAction SilentlyContinue
}

Invoke-Checked 'web2rust compile weave.p' {
    cargo run --quiet -p web2rust-cli -- compile $pascal -o $rustOut --program-name weave --target weave --unchecked-index
}
Write-Host 'Wrote targets/weave/src/weave.rs'

$astLines = & cargo run --quiet -p web2rust-cli -- parse $pascal
if ($LASTEXITCODE -ne 0) {
    throw "web2rust parse failed with exit code $LASTEXITCODE"
}
$astText = (($astLines | ForEach-Object { "$_" }) -join "`n") + "`n"
[IO.File]::WriteAllText($astOut, $astText, [Text.UTF8Encoding]::new($false))
Write-Host 'Wrote build/weave.ast'

Invoke-Checked 'cargo build -p weave' { cargo build -p weave }

# Drive the freshly generated Rust WEAVE through its own WEB source with our
# change file.  These expected bytes are the reference weave.exe output for
# the same inputs (verified with TeX Live 2026).
$scratch = Join-Path ([IO.Path]::GetTempPath()) ("web2rust-weave-own-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratch | Out-Null
try {
    Copy-Item -LiteralPath (Join-Path $repoRoot 'sources\weave.web'), (Join-Path $repoRoot 'changes\weave.ch') -Destination $scratch
    Push-Location -LiteralPath $scratch
    try {
        & (Join-Path $repoRoot 'target\debug\weave.exe') weave.web weave.ch *> (Join-Path $scratch 'weave.log')
        if ($LASTEXITCODE -ne 0) {
            throw "Rust WEAVE failed with exit code $LASTEXITCODE on its own source"
        }
    }
    finally {
        Pop-Location
    }
    $tex = Join-Path $scratch 'weave.tex'
    $bytes = [IO.File]::ReadAllBytes($tex)
    $hash = (Get-FileHash -LiteralPath $tex -Algorithm SHA256).Hash.ToLowerInvariant()
    $expectedHash = '374ef675c7638e1234e71a03eb982a3a62e4f3aff6506137dbe05b5c4e186455'
    if ($bytes.Length -ne 292239 -or $hash -ne $expectedHash) {
        throw "unexpected weave.tex from own source: $($bytes.Length) bytes, SHA-256 $hash"
    }
    Write-Host "Rust WEAVE reproduces the reference weave.tex for weave.web + changes/weave.ch ($($bytes.Length) bytes, SHA-256 $hash)."
}
finally {
    Remove-Item -LiteralPath $scratch -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host 'Run `cargo test --workspace` to confirm every generated artifact is in sync.'
