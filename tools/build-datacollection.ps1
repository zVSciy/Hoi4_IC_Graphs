# Builds the version-independent DataCollection DLL and puts it where the app's
# build embeds it. Run it after changing crates/datacollection or
# crates/hoi4-offsets, and commit the result.
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)

$target = 'x86_64-pc-windows-msvc'
# No dependency on the Visual C++ runtime, and no local paths in the DLL.
$flags = @(
    '-C', 'target-feature=+crt-static',
    "--remap-path-prefix=$PWD=.",
    "--remap-path-prefix=$env:USERPROFILE=~"
)
$previous = $env:CARGO_ENCODED_RUSTFLAGS
$env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
try {
    cargo build --package datacollection --profile datacollection --target $target --locked
    if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previous
}
Copy-Item "target\$target\datacollection\datacollection.dll" 'DataCollection\DataCollection_auto.dll' -Force
Get-Item 'DataCollection\DataCollection_auto.dll' | Select-Object Name, Length
