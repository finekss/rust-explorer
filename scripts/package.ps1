param(
    [string] $OutputPath = ""
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    & cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "Release build failed." }
    $metadata = (& cargo metadata --no-deps --format-version 1 | ConvertFrom-Json)
    if ($LASTEXITCODE -ne 0) { throw "Cargo metadata failed." }
    $exe = Join-Path $metadata.target_directory "release\rust-explorer.exe"
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "Executable not found: $exe" }
    if (-not $OutputPath) { $OutputPath = Join-Path $root "dist\rust-explorer-portable.zip" }
    $OutputPath = [IO.Path]::GetFullPath($OutputPath)
    if (Test-Path -LiteralPath $OutputPath) { throw "Output already exists: $OutputPath" }
    [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($OutputPath)) | Out-Null
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::Open($OutputPath, [IO.Compression.ZipArchiveMode]::Create)
    try {
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $exe, "rust-explorer.exe") | Out-Null
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, (Join-Path $root "README.md"), "README.md") | Out-Null
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, (Join-Path $root "docs\compatibility.md"), "docs/compatibility.md") | Out-Null
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, (Join-Path $root "AGENTS.md"), "AGENTS.md") | Out-Null
    } finally {
        $archive.Dispose()
    }
    Write-Output $OutputPath
} finally {
    Pop-Location
}
