<#
.SYNOPSIS
    打包 Windows 发布件：一个内嵌 resources 的单文件 wxreader.exe。

.DESCRIPTION
    resources\ 整棵目录已由 include_dir 在编译期编进 exe，所以发布件就是一个文件：

      dist\WxReader-<版本>-windows-x64.exe
      dist\WxReader-<版本>-windows-x64.exe.sha256

    没有 zip，也没有安装器：复制这个 exe 到哪儿都能直接跑。运行时数据落在
    %LOCALAPPDATA%\WxReader（配置、日志、用户脚本、WebView2 数据目录），与 exe 位置解耦；
    后续规划便携模式时在 exe 同目录放一个空的 portable 文件即可。

    版本号取自 Cargo.toml 的 [package] version，可用 -Version 覆盖（CI 会传入
    准备步骤算好的版本）。

.PARAMETER Version
    覆盖版本号（默认取 Cargo.toml 里的 version）。

.PARAMETER SkipBuild
    跳过 cargo build --release，直接打包已有的 release 产物。

.PARAMETER Upx
    打包后用 UPX 压缩 exe（体积小很多，启动稍慢；部分杀软可能误报）。

.EXAMPLE
    pwsh -File scripts/package-windows.ps1
    pwsh -File scripts/package-windows.ps1 -SkipBuild
    pwsh -File scripts/package-windows.ps1 -Version 0.1.0 -Upx
#>
param(
    [string]$Version,
    [switch]$SkipBuild,
    [switch]$Upx
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root

# 1. 解析版本号（默认取 Cargo.toml 的 [package] version）。
if (-not $Version) {
    $toml = Get-Content -LiteralPath "Cargo.toml" -Raw
    $match = [regex]::Match($toml, '(?m)^version\s*=\s*"([^"]+)"')
    if (-not $match.Success) {
        throw "无法从 Cargo.toml 解析版本号，请用 -Version 指定"
    }
    $Version = $match.Groups[1].Value
}

# 2. 校验资源目录与关键资源存在（include_dir 要把它们编进 exe）。
$resources = Join-Path $root "resources"
if (-not (Test-Path -LiteralPath $resources)) {
    throw "缺少资源目录：$resources（include_dir 要把它编进 exe）"
}
$required = @(
    "js/inject.js",
    "icon/app.ico",
    "userscript/demo-reading-helper.user.js",
    "html/about.html"
)
foreach ($rel in $required) {
    if (-not (Test-Path -LiteralPath (Join-Path $resources $rel))) {
        throw "缺少关键资源：resources/$rel"
    }
}

# 3. Release 构建（LTO、strip、opt-level=3 见 Cargo.toml [profile.release]）。
if (-not $SkipBuild) {
    Write-Host "==> cargo build --release"
    cargo build --release
    if ($LASTEXITCODE -ne 0) {
        throw "构建失败（exit $LASTEXITCODE）"
    }
}

$built = Join-Path $root "target\release\wxreader.exe"
if (-not (Test-Path -LiteralPath $built)) {
    throw "缺少产物：$built（先去掉 -SkipBuild 构建一次）"
}

# 4. 复制到 dist，发布件命名带版本与平台架构。
$name = "WxReader-$Version-windows-x64"
$dist = Join-Path $root "dist"
$out = Join-Path $dist "$name.exe"
New-Item -ItemType Directory -Path $dist -Force | Out-Null
if (Test-Path -LiteralPath $out) {
    Remove-Item -LiteralPath $out -Force
}
Copy-Item -LiteralPath $built -Destination $out

# 5. 内嵌自检：关键资源的相对路径标识应已编进 exe（include_dir 会把目录树与
#    文件内容嵌入二进制）。自检须在 UPX 压缩前做：LZMA 压缩后明文路径字符串
#    会被压缩，无法再按字节扫描。任一缺失说明构建产物没把 resources 嵌进去。
$bytes = [System.IO.File]::ReadAllBytes($out)
$text = [System.Text.Encoding]::GetEncoding("ISO-8859-1").GetString($bytes)
$missing = @($required | Where-Object { -not $text.Contains($_) })
if ($missing.Count -gt 0) {
    throw "单文件自检失败：exe 内未编入关键资源 $($missing -join ', ')。构建产物没把 resources 嵌进去。"
}
Write-Host ("==> 内嵌自检：{0} 个关键资源均已编入 exe" -f $required.Count)

# 6. 可选 UPX 压缩（直接作用在这一个 exe 上）。
if ($Upx) {
    $upxPath = (Get-Command upx -ErrorAction SilentlyContinue).Source
    if (-not $upxPath) {
        throw "未找到 upx，可 winget install UPX.UPX，或去掉 -Upx"
    }
    $before = (Get-Item -LiteralPath $out).Length
    & $upxPath --best --lzma $out *> $null
    if ($LASTEXITCODE -ne 0) {
        throw "upx 压缩失败（exit $LASTEXITCODE）"
    }
    $after = (Get-Item -LiteralPath $out).Length
    Write-Host ("    UPX 压缩：{0:N2} MB -> {1:N2} MB" -f ($before / 1MB), ($after / 1MB))
}

# 7. 生成 SHA256 校验和，随包发布方便下载后核对。
$info = Get-Item -LiteralPath $out
$hash = (Get-FileHash -LiteralPath $out -Algorithm SHA256).Hash.ToLower()
"$hash  $($info.Name)" | Set-Content -LiteralPath "$out.sha256" -Encoding ascii

Write-Host ("==> 发布件：{0}" -f $out)
Write-Host ("    {0:N2} MB" -f ($info.Length / 1MB))
Write-Host ("    sha256: {0}" -f $hash)
