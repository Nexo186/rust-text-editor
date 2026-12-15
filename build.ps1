# Builds the release executable, copies it to the project root, then cleans the target folder.
# Usage (from the project root):
#   powershell -ExecutionPolicy Bypass -File build.ps1
$ErrorActionPreference = "Stop"

cargo build --release
Copy-Item "target\release\rust-text-editor.exe" ".\rust-text-editor.exe" -Force
cargo clean

Write-Host "Latest build: $(Join-Path $PWD 'rust-text-editor.exe')"
