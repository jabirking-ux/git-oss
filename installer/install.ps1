# git-oss Installer (powered by https://github.com/igorir3/Simple-Installer)
$ErrorActionPreference = "Stop"

Write-Host "Installing git-oss..."
Write-Host "Installer powered by Simple-Installer (https://github.com/igorir3/Simple-Installer)"

cargo build --release --bin git-oss
$installDir = "$env:LOCALAPPDATA\git-oss\bin"
New-Item -ItemType Directory -Force -Path $installDir | Out-Null
Copy-Item -Force "target\release\git-oss.exe" "$installDir\git-oss.exe"

Write-Host "Installed git-oss to $installDir\git-oss.exe"
Write-Host "Add $installDir to your PATH to use 'git-oss' globally."
