# The add-on's zip, built on the PC, not in CI.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\release.ps1
#   ... -Draft   (any branch, changes included, for trying it: "...-draft.zip", never shipped)
#
# A real one comes from `main`, clean and up to date with GitHub, its change log dated. It writes target\dist\sidestick-msfs-<version>.zip:
# the exe (its source paths cut to short names: no user name inside), addon.toml, catalogue.toml, CHANGELOG.md, LICENSE,
# SIMCONNECT-PERMISSION.txt and THIRD_PARTY_LICENSES.html. Never SimConnect itself: the sim's.
#
# Once tried, SideStick's repo signs the list with this same zip (tools\addons-list.ps1). Publishing is a step of its own: a GitHub release tagged
# v<version>, that zip in it, never replaced once it's out, then the list.
param([switch] $Draft)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location $root

function Stop-Release([string] $why) {
    Write-Host "release: $why" -ForegroundColor Red
    exit 1
}

# 1. Where it's built from.
if (-not $Draft) {
    $origin = "$(git remote get-url origin)".Trim() -replace '\.git$', ''
    if ($origin -ne 'https://github.com/sidestick-gremlin/sidestick-msfs') { Stop-Release "this clone is $origin's." }
    if (git status --porcelain) { Stop-Release 'the working tree has changes: commit them first (or -Draft).' }
    $branch = (git rev-parse --abbrev-ref HEAD).Trim()
    if ($branch -ne 'main') { Stop-Release "on $branch, not main (or -Draft)." }
    git fetch -q origin main
    if ($LASTEXITCODE -ne 0) { Stop-Release 'git fetch failed.' }
    if ((git rev-parse HEAD).Trim() -ne (git rev-parse origin/main).Trim()) { Stop-Release 'main differs from GitHub''s: pull (or push) first.' }
}

# 2. What it is: one version everywhere, its change log written.
$version = (Select-String -Path Cargo.toml -Pattern '^version = "([0-9.]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$says = (Select-String -Path addon.toml -Pattern '^version = "([0-9.]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if ($says -ne $version) { Stop-Release "addon.toml says $says, Cargo.toml $version." }
$log = Get-Content CHANGELOG.md -Raw -Encoding UTF8
if ($log -notmatch "(?m)^## MSFS add-on $([regex]::Escape($version)) \(20\d\d-\d\d-\d\d\)") {
    $why = "CHANGELOG.md has no dated section for $version"
    if ($Draft) { Write-Host "release: $why (a draft goes on)" -ForegroundColor Yellow } else { Stop-Release "$why." }
}
$name = "sidestick-msfs-$version" + $(if ($Draft) { '-draft' })
Write-Host "release: $name ($((git rev-parse --short HEAD).Trim()))"

# 3. The tests, then the exe, in a target folder of its own (its flags differ).
cargo test --locked -q
if ($LASTEXITCODE -ne 0) { Stop-Release 'a test failed.' }
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
# One flag per item, split on 0x1F: a path with a space stays whole.
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$root=sidestick-msfs",
    "--remap-path-prefix=$cargoHome=cargo",
    "--remap-path-prefix=$rustupHome=rustup",
    # Microsoft's C++ runtime inside the exe: a fresh PC may not have it, and the program then doesn't open at all.
    '-Ctarget-feature=+crt-static'
) -join [char]0x1f
$targetDir = Join-Path $root 'target\release-zip'
cargo build --release --locked --bin msfs-telemetry --target-dir $targetDir
$built = $LASTEXITCODE
Remove-Item Env:\CARGO_ENCODED_RUSTFLAGS
if ($built -ne 0) { Stop-Release 'cargo build failed.' }
$exe = Join-Path $targetDir 'release\msfs-telemetry.exe'

# 4. No personal path inside (`Users\<name>`), in either text form Windows uses.
$bytes = [System.IO.File]::ReadAllBytes($exe)
foreach ($encoding in @([System.Text.Encoding]::ASCII, [System.Text.Encoding]::Unicode)) {
    foreach ($word in @("Users\$env:USERNAME", "Users/$env:USERNAME")) {
        if ($encoding.GetString($bytes).IndexOf($word, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) {
            Stop-Release "the exe holds `"$word`": a path wasn't cut (--remap-path-prefix)."
        }
    }
}

# It opens on any PC: nothing asked from Microsoft's C++ runtime, which Windows doesn't promise.
$imports = [System.Text.Encoding]::ASCII.GetString($bytes)
foreach ($dll in 'VCRUNTIME140', 'MSVCP140', 'api-ms-win-crt') {
    if ($imports.IndexOf($dll, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) { Stop-Release "the exe needs $dll (Microsoft's C++ runtime): crt-static didn't take." }
}

# 5. The licences of what the exe carries. One cargo-about can't place stops the build.
if (-not (Get-Command cargo-about -ErrorAction SilentlyContinue)) { Stop-Release 'cargo-about is missing: cargo install cargo-about --locked --features cli.' }
$licences = Join-Path $root 'target\THIRD_PARTY_LICENSES.html'
cargo about generate --fail --output-file $licences about.hbs
if ($LASTEXITCODE -ne 0) { Stop-Release 'cargo about found a licence it can''t place (about.toml).' }

# 6. The zip, its files at its root.
$dist = Join-Path $root 'target\dist'
New-Item -ItemType Directory -Force $dist | Out-Null
$zip = Join-Path $dist "$name.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$archive = [System.IO.Compression.ZipFile]::Open($zip, 'Create')
try {
    foreach ($file in $exe, 'addon.toml', 'catalogue.toml', 'CHANGELOG.md', 'LICENSE', 'SIMCONNECT-PERMISSION.txt', $licences) {
        $path = (Resolve-Path $file).Path
        [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $path, (Split-Path -Leaf $path), 'Optimal')
    }
}
finally { $archive.Dispose() }
Write-Host "release: $zip ($([math]::Round((Get-Item $zip).Length / 1MB, 2)) MB)" -ForegroundColor Green
Write-Host 'release: try it before publishing: Settings, Add-ons, "Add from a zip...", in a SideStick with an APPDATA of its own.'
