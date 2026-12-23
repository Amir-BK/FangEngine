param(
    [switch]$Uninstall
)

$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
# always the main checkout, also when this is run from an agent's worktree: git lists it first
$first = & git -C $repoRoot worktree list --porcelain | Select-Object -First 1
if ($first -match '^worktree (.+)$') {
    $main = (Resolve-Path $Matches[1]).Path
    if (Test-Path (Join-Path $main 'tools\rattlib.cmd')) { $repoRoot = $main }
}
$launcherCmd = Join-Path $repoRoot 'tools\rattlib.cmd'
$menuFolder = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\FangEngine'
$shortcutPath = Join-Path $menuFolder 'FangEngine Launcher.lnk'

if ($Uninstall) {
    if (Test-Path $shortcutPath) {
        Remove-Item $shortcutPath -Force
        Write-Output "Removed shortcut: $shortcutPath"
    } else {
        Write-Output "Shortcut not found: $shortcutPath"
    }
    if ((Test-Path $menuFolder) -and ((Get-ChildItem $menuFolder -Force | Measure-Object).Count -eq 0)) {
        Remove-Item $menuFolder -Force
        Write-Output "Removed empty folder: $menuFolder"
    }
    exit 0
}

if (-not (Test-Path $launcherCmd)) {
    throw "Launcher not found: $launcherCmd"
}

New-Item -ItemType Directory -Path $menuFolder -Force | Out-Null

$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut($shortcutPath)
$shortcut.TargetPath = "$env:SystemRoot\System32\cmd.exe"
$shortcut.Arguments = "/c `"$launcherCmd`""
$shortcut.WorkingDirectory = $repoRoot
$shortcut.Description = 'FangEngine Launcher - FangWorld, Survival Variants & Auto-Scanned Rattlib Games'
$shortcut.Save()

Write-Output "Installed Start Menu shortcut: $shortcutPath"
Write-Output "Target: $($shortcut.TargetPath) $($shortcut.Arguments)"
Write-Output "WorkingDirectory: $($shortcut.WorkingDirectory)"
