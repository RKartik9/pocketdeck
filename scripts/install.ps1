# Build Pocketdeck and set it to start when you sign in to Windows.
# From the repo folder:  powershell -ExecutionPolicy Bypass -File scripts\install.ps1
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

function Need($cmd, $hint) {
    if (-not (Get-Command $cmd -ErrorAction SilentlyContinue)) { throw "'$cmd' was not found. $hint" }
}
Need cargo 'Install Rust from https://rustup.rs (it also offers to install the Visual Studio C++ build tools it needs).'
Need node 'Install Node.js 20.19 or newer from https://nodejs.org'
Need pnpm 'Run: npm i -g pnpm'

Write-Host '==> Building web app'
Push-Location web
pnpm install --frozen-lockfile; if ($LASTEXITCODE) { throw 'pnpm install failed' }
pnpm build; if ($LASTEXITCODE) { throw 'web build failed' }
Pop-Location

Write-Host '==> Building server'
cargo build --release; if ($LASTEXITCODE) { throw 'cargo build failed' }

$dest = Join-Path $env:LOCALAPPDATA 'Programs\Pocketdeck'
Write-Host "==> Installing to $dest"
Get-Process pocketdeckw, pocketdeck -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 500
New-Item -ItemType Directory -Force $dest | Out-Null
Copy-Item 'target\release\pocketdeck.exe', 'target\release\pocketdeckw.exe' $dest -Force
$exe = Join-Path $dest 'pocketdeck.exe'

# Put pocketdeck on the PATH so `pocketdeck pair` works in a new terminal.
$userPath = "$([Environment]::GetEnvironmentVariable('Path', 'User'))"
if (-not (($userPath -split ';') -contains $dest)) {
    [Environment]::SetEnvironmentVariable('Path', (($userPath.TrimEnd(';') + ";$dest").TrimStart(';')), 'User')
    $env:Path += ";$dest"
    Write-Host '    Added to your PATH. Open a new terminal to run `pocketdeck`.'
}

Write-Host '==> Starting at sign-in (Startup folder)'
$startup = [Environment]::GetFolderPath('Startup')
$lnk = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $startup 'Pocketdeck.lnk'))
$lnk.TargetPath = Join-Path $dest 'pocketdeckw.exe'
$lnk.WorkingDirectory = $dest
$lnk.Description = 'Pocketdeck - control this PC from your phone'
$lnk.Save()
# Start menu entry that shows the pairing QR code.
$menu = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'Pocketdeck.lnk'))
$menu.TargetPath = Join-Path $dest 'pocketdeckw.exe'
$menu.Arguments = '--open'
$menu.WorkingDirectory = $dest
$menu.Description = 'Show the QR code to pair your phone'
$menu.Save()
Start-Process (Join-Path $dest 'pocketdeckw.exe')
Start-Sleep -Seconds 2

# Windows Firewall blocks incoming connections unless a rule allows them.
if (-not (Get-NetFirewallRule -DisplayName 'Pocketdeck' -ErrorAction SilentlyContinue)) {
    $rule = 'New-NetFirewallRule -DisplayName Pocketdeck -Direction Inbound -Protocol TCP -LocalPort 7878 -Action Allow -Profile Private | Out-Null'
    $admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
        [Security.Principal.WindowsBuiltInRole]::Administrator)
    Write-Host ''
    $ans = Read-Host 'Allow phones on your home network to connect? This adds a firewall rule for port 7878 (Windows asks for admin). [Y/n]'
    if ($ans -notmatch '^[Nn]') {
        try {
            if ($admin) { Invoke-Expression $rule }
            else { Start-Process powershell -Verb RunAs -Wait -ArgumentList '-NoProfile', '-Command', $rule }
        } catch {
            Write-Host "Skipped. Later, in an admin PowerShell, run:`n  $rule"
        }
    }
}

$cfg = Join-Path $env:APPDATA 'pocketdeck\config.toml'
if (-not (Select-String -Path $cfg -Pattern '^password_hash' -Quiet -ErrorAction SilentlyContinue)) {
    Write-Host ''
    $ans = Read-Host "Set a password for logging in from a phone's browser? [Y/n]"
    if ($ans -notmatch '^[Nn]') {
        & $exe set-password
        if ($LASTEXITCODE) { Write-Host "Skipped. Run 'pocketdeck set-password' any time." }
    }
}

Write-Host ''
Write-Host 'Done. Scan this with your phone to pair:'
& $exe pair
