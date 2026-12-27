param(
    [switch]$NoBuild,
    [string]$Makensis = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $manifest = Get-Content -LiteralPath (Join-Path $root "Cargo.toml") -Raw -Encoding UTF8
    $match = [regex]::Match($manifest, '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"')
    if (-not $match.Success) {
        throw "无法从 Cargo.toml 读取 workspace.package.version"
    }
    $version = $match.Groups[1].Value

    if (-not $Makensis) {
        $candidates = @(
            "${env:ProgramFiles(x86)}\NSIS\makensis.exe",
            "$env:ProgramFiles\NSIS\makensis.exe"
        )
        $Makensis = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    }
    if (-not $Makensis -or -not (Test-Path -LiteralPath $Makensis)) {
        throw "找不到 makensis.exe，请安装 NSIS 3 或通过 -Makensis 指定路径。"
    }

    if (-not $NoBuild) {
        & cargo build --release -p relgraph-app
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release -p relgraph-app 失败"
        }
    }

    $sourceExe = Join-Path $root "target\release\relgraph.exe"
    if (-not (Test-Path -LiteralPath $sourceExe)) {
        throw "找不到发布程序：$sourceExe。请先运行 cargo build --release -p relgraph-app。"
    }
    $outputDir = Join-Path $root "dist"
    New-Item -ItemType Directory -Force -Path $outputDir | Out-Null
    $outFile = Join-Path $outputDir "RelGraph-$version-windows-x64-setup.exe"
    $iconFile = Join-Path $root "crates\relgraph-app\assets\app-icon.ico"
    $script = Join-Path $root "installer\relgraph-installer.nsi"

    & $Makensis "/INPUTCHARSET" "UTF8" "/DOUTFILE=$outFile" "/DVERSION=$version" "/DSOURCE_EXE=$sourceExe" "/DICON_FILE=$iconFile" $script
    if ($LASTEXITCODE -ne 0) {
        throw "makensis 失败，退出码 $LASTEXITCODE"
    }

    $installer = Get-Item -LiteralPath $outFile
    $hash = Get-FileHash -LiteralPath $outFile -Algorithm SHA256
    $checksumFile = Join-Path $outputDir "RelGraph-$version-windows-x64-SHA256.txt"
    @(
        "$($hash.Hash.ToLowerInvariant())  $($installer.Name)"
        "$((Get-FileHash -LiteralPath $sourceExe -Algorithm SHA256).Hash.ToLowerInvariant())  relgraph.exe"
    ) | Set-Content -LiteralPath $checksumFile -Encoding ASCII

    Write-Host ""
    Write-Host "安装包：$($installer.FullName)"
    Write-Host "大小：$($installer.Length) 字节"
    Write-Host "SHA256：$($hash.Hash.ToLowerInvariant())"
    Write-Host "校验文件：$checksumFile"
}
finally {
    Pop-Location
}
