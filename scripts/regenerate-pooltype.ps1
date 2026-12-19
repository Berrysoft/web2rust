[CmdletBinding()]
param(
    # Optional path to tangle.exe.  By default we look on PATH and then in
    # the TeX Live 2026 Windows bin directory used for this milestone.
    [string]$Tangle
)

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
Set-Location -LiteralPath $repoRoot

function Resolve-Tangle {
    param([string]$Requested)
    if ($Requested) {
        return (Resolve-Path -LiteralPath $Requested).Path
    }
    $command = Get-Command tangle -ErrorAction SilentlyContinue
    if ($command) {
        return $command.Source
    }
    $candidates = @(
        'C:\texlive\2026\bin\windows\tangle.exe'
    )
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate) {
            return $candidate
        }
    }
    throw 'tangle was not found; pass -Tangle <path-to-tangle.exe> or put it on PATH'
}

$tangleExe = Resolve-Tangle -Requested $Tangle
Write-Host "Using Tangle: $tangleExe"

$web = Join-Path $repoRoot 'sources\pooltype.web'
$change = Join-Path $repoRoot 'changes\pooltype.ch'
$build = Join-Path $repoRoot 'build'
New-Item -ItemType Directory -Force -Path $build | Out-Null
$patch = Join-Path $build 'pooltype.p'
$rustOut = Join-Path $repoRoot 'targets\pooltype\src\pooltype.rs'
$astOut = Join-Path $build 'pooltype.ast'

$temp = Join-Path ([IO.Path]::GetTempPath()) ("web2rust-pooltype-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $temp | Out-Null
$previousLocation = Get-Location
try {
    Copy-Item -LiteralPath $web, $change -Destination $temp
    Set-Location -LiteralPath $temp
    & $tangleExe pooltype.web pooltype.ch
    if ($LASTEXITCODE -ne 0) {
        throw "tangle failed with exit code $LASTEXITCODE"
    }
    Set-Location -LiteralPath $previousLocation
    if (-not (Test-Path -LiteralPath (Join-Path $temp 'pooltype.p'))) {
        throw 'tangle succeeded but did not write pooltype.p'
    }
    Copy-Item -LiteralPath (Join-Path $temp 'pooltype.p') -Destination $patch -Force
    Write-Host "Wrote build/pooltype.p"
}
finally {
    Set-Location -LiteralPath $previousLocation
    if (Test-Path -LiteralPath $temp) {
        Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
    }
}

cargo run --quiet -p web2rust-cli -- compile $patch -o $rustOut --program-name pooltype --input-extension pool --unchecked-index
if ($LASTEXITCODE -ne 0) {
    throw "web2rust compile failed with exit code $LASTEXITCODE"
}
Write-Host "Wrote targets/pooltype/src/pooltype.rs"

$astLines = & cargo run --quiet -p web2rust-cli -- parse $patch
if ($LASTEXITCODE -ne 0) {
    throw "web2rust parse failed with exit code $LASTEXITCODE"
}
$astText = (($astLines | ForEach-Object { "$_" }) -join "`n") + "`n"
[IO.File]::WriteAllText($astOut, $astText, [Text.UTF8Encoding]::new($false))
Write-Host "Wrote build/pooltype.ast"

Write-Host 'Run `cargo test --workspace` to confirm the regenerated artifacts are in sync.'
