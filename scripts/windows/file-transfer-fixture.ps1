# Generate or verify the paired ADR-017 workloads. No network access.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Path,
    [switch]$Verify
)
$ErrorActionPreference = 'Stop'
$root = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Path)
$small = Join-Path $root 'small'
$large = Join-Path $root 'single.bin'
$count = 5000
$chunk = New-Object byte[] 20000
if (!$Verify) {
    if (Test-Path -LiteralPath $root) { throw 'Choose a new directory.' }
    New-Item -ItemType Directory -Path $small | Out-Null
    $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
    try {
        $stream = [IO.File]::Open($large, [IO.FileMode]::CreateNew)
        try {
            for ($i = 0; $i -lt $count; $i++) {
                $rng.GetBytes($chunk)
                $stream.Write($chunk, 0, $chunk.Length)
                $file = [IO.File]::Open((Join-Path $small ('{0:D4}.bin' -f $i)), [IO.FileMode]::CreateNew)
                try { $file.Write($chunk, 0, $chunk.Length) } finally { $file.Dispose() }
            }
        } finally { $stream.Dispose() }
    } finally { $rng.Dispose() }
}
if ([IO.Directory]::GetFileSystemEntries($small).Length -ne $count) { throw 'Unexpected file count' }
$stream = [IO.File]::OpenRead($large)
try {
    if ($stream.Length -ne ($count * $chunk.Length)) { throw 'Unexpected single.bin size' }
    for ($i = 0; $i -lt $count; $i++) {
        $part = [IO.File]::ReadAllBytes((Join-Path $small ('{0:D4}.bin' -f $i)))
        if ($stream.Read($chunk, 0, $chunk.Length) -ne $chunk.Length -or
            ![System.Collections.StructuralComparisons]::StructuralEqualityComparer.Equals($part, $chunk)) {
            throw "Data mismatch in part $i"
        }
    }
} finally { $stream.Dispose() }
Get-FileHash -LiteralPath $large -Algorithm SHA256 | Select-Object -ExpandProperty Hash
