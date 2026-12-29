# Buduje podpisany APK na telefon (arm64) do dist\Zabancernik.apk.
$Target = 'aarch64'
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
if (-not $env:JAVA_HOME) { $env:JAVA_HOME = "$env:LOCALAPPDATA\Programs\jdk-17" }
if (-not $env:ANDROID_HOME) { $env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk" }
if (-not $env:NDK_HOME) { $env:NDK_HOME = (Get-ChildItem "$env:ANDROID_HOME\ndk" -Directory -ErrorAction SilentlyContinue | Sort-Object Name | Select-Object -Last 1).FullName }
foreach ($need in $env:JAVA_HOME, $env:ANDROID_HOME, $env:NDK_HOME) { if (-not $need -or -not (Test-Path $need)) { throw 'Potrzebne: JDK 17, Android SDK i NDK (JAVA_HOME, ANDROID_HOME, NDK_HOME)' } }

Push-Location "$root\app"
try {
    if (-not (Test-Path node_modules)) { npm install --no-fund --no-audit; if ($LASTEXITCODE) { throw 'npm install nie powiodło się' } }
    npx tauri android build --apk --split-per-abi --ci -t $Target
    if ($LASTEXITCODE) { throw 'Budowanie nie powiodło się' }
} finally { Pop-Location }
New-Item -ItemType Directory -Force "$root\dist" | Out-Null
Copy-Item "$root\app\gen\android\app\build\outputs\apk\arm64\release\app-arm64-release.apk" "$root\dist\Zabancernik.apk" -Force
Write-Host "Gotowe: $root\dist\Zabancernik.apk"
