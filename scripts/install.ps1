# Instalacja i aktualizacja w Windows, bez uprawnien administratora. Ustawienia i logowanie zostaja.
# Komendy do wklejenia sa w README. Z kodu: powershell -ExecutionPolicy Bypass -File scripts\install.ps1 [okno|terminal]
# Tylko znaki ASCII: Windows PowerShell 5.1 czyta inaczej plik lokalny i pobrany.
param([ValidateSet('obie', 'okno', 'terminal')][string]$wersja = 'obie')
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$repo = 'https://github.com/I742617000027I/zabancernik/releases/latest/download'
$names = @(switch ($wersja) { 'terminal' { 'zabancernik.exe' } 'okno' { 'zabancernik-app.exe' } default { 'zabancernik.exe', 'zabancernik-app.exe' } })
$dir = "$env:LOCALAPPDATA\Programs\Zabancernik"
# `zabchat update` podaje swoj folder: podmieniamy tylko to, co tam jest.
$update = [bool]$env:ZABANCERNIK_DIR
if ($update) {
    $dir = $env:ZABANCERNIK_DIR
    $names = @('zabancernik.exe', 'zabancernik-app.exe' | Where-Object { Test-Path "$dir\$_" })
    if (-not $names) { throw "Brak zabancernik.exe i zabancernik-app.exe w $dir" }
}
New-Item -ItemType Directory -Force $dir | Out-Null

if ($PSScriptRoot -and (Test-Path "$PSScriptRoot\..\Cargo.toml")) {
    $root = Split-Path $PSScriptRoot
    $cargo = (Get-Command cargo -ErrorAction SilentlyContinue).Source
    if (-not $cargo) { $cargo = "$env:USERPROFILE\.cargo\bin\cargo.exe" }
    if (-not (Test-Path $cargo)) { throw 'Brak Rusta. Zainstaluj: winget install Rustlang.Rustup' }
    $what = $names | ForEach-Object { '-p'; $_ -replace '\.exe$' }
    & $cargo build --release --manifest-path "$root\Cargo.toml" $what
    if ($LASTEXITCODE) { throw 'Budowanie przerwane' }
    foreach ($n in $names) { Copy-Item "$root\target\release\$n" "$dir\$n.new" -Force }
} else {
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    $sums = "$dir\SHA256.txt"
    Invoke-WebRequest "$repo/SHA256.txt" -OutFile $sums -UseBasicParsing
    foreach ($n in $names) {
        Invoke-WebRequest "$repo/$n" -OutFile "$dir\$n.new" -UseBasicParsing
        $want = (Select-String -Path $sums -Pattern "^([0-9a-f]{64}) [ *]$([regex]::Escape($n))$").Matches.Groups[1].Value
        # Bez Get-FileHash: nie dziala w PowerShellu 5.1 uruchomionym z PowerShella 7.
        $have = [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash([IO.File]::ReadAllBytes("$dir\$n.new"))) -replace '-'
        if (-not $want -or $have -ne $want) {
            Remove-Item "$dir\*.exe.new", $sums
            throw "Suma kontrolna pliku $n jest inna. Nic nie zmieniono."
        }
    }
    Remove-Item $sums
}

# Podmiana dopiero, gdy wszystkie pliki sa gotowe. Uruchomionego programu nie da sie nadpisac,
# ale mozna zmienic mu nazwe; stary plik znika przy kolejnej aktualizacji.
Remove-Item "$dir\*.exe.old*" -ErrorAction SilentlyContinue
foreach ($n in $names) {
    if (Test-Path "$dir\$n") { Move-Item "$dir\$n" "$dir\$n.old$(Get-Random)" }
    Move-Item "$dir\$n.new" "$dir\$n"
}
# Krotka komenda zabchat to drugi wpis tego samego pliku, wiec nie zajmuje miejsca.
if ($names -contains 'zabancernik.exe') {
    if (Test-Path "$dir\zabchat.exe") { Move-Item "$dir\zabchat.exe" "$dir\zabchat.exe.old$(Get-Random)" }
    try { New-Item -ItemType HardLink -Path "$dir\zabchat.exe" -Target "$dir\zabancernik.exe" | Out-Null }
    catch { Copy-Item "$dir\zabancernik.exe" "$dir\zabchat.exe" }
}
Remove-Item "$dir\*.exe.old*" -ErrorAction SilentlyContinue
if ($update) { return }

Write-Host 'Gotowe.'
if ($names -contains 'zabancernik-app.exe') {
    # Menu Start; Z z kropka jako kod, zeby plik zostal w ASCII.
    $name = [char]0x17B + 'abancernik'
    $start = [Environment]::GetFolderPath('Programs')
    $link = (New-Object -ComObject WScript.Shell).CreateShortcut("$start\$name.lnk")
    $link.TargetPath = "$dir\zabancernik-app.exe"
    $link.WorkingDirectory = $dir
    $link.Save()
    Write-Host "Okno: menu Start, $name"
}
if ($names -contains 'zabancernik.exe') {
    # Odczyt bez rozwijania zmiennych, zeby nie zepsuc wpisow w PATH.
    $reg = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
    $path = [string]$reg.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
    if (($path -split ';') -notcontains $dir) {
        $reg.SetValue('Path', ($path.TrimEnd(';') + ";$dir").TrimStart(';'), 'ExpandString')
        # Zapis pustej zmiennej powiadamia Windows o zmianie PATH.
        [Environment]::SetEnvironmentVariable('ZABANCERNIK_TMP', '1', 'User')
        [Environment]::SetEnvironmentVariable('ZABANCERNIK_TMP', $null, 'User')
    }
    $reg.Close()
    Write-Host 'Terminal: otworz nowe okno PowerShell i wpisz zabchat'
}
