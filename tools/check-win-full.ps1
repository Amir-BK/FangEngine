# The Windows part of tools/check-win-full.sh, which says what it checks. Arguments: the exe, a folder for its files, the case.
param([string]$Exe, [string]$Dir, [string]$Case)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class FullCheck {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct STARTUPINFO { public int cb; public string r; public string desktop; public string title; public int x, y, w, h, cx, cy, fill, flags; public short show, r2; public IntPtr r3, i, o, e; }
    [StructLayout(LayoutKind.Sequential)] struct PROCESS { public IntPtr process, thread; public int pid, tid; }
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int left, top, right, bottom; }
    [StructLayout(LayoutKind.Sequential)] struct MONITORINFO { public int size; public RECT monitor, work; public int flags; }
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr CreateDesktopW(string n, IntPtr a, IntPtr b, int f, uint access, IntPtr s);
    [DllImport("user32")] static extern bool EnumDesktopWindows(IntPtr d, EnumProc p, IntPtr l);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
    [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32")] static extern int GetWindowThreadProcessId(IntPtr h, out int pid);
    [DllImport("user32")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32")] static extern IntPtr MonitorFromWindow(IntPtr h, int f);
    [DllImport("user32")] static extern bool GetMonitorInfoW(IntPtr m, ref MONITORINFO i);
    [DllImport("user32")] static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32")] static extern bool SetProcessDpiAwarenessContext(IntPtr c);
    [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CreateProcessW(string app, StringBuilder cmd, IntPtr a, IntPtr b, bool inherit, int flags, IntPtr env, string dir, ref STARTUPINFO s, out PROCESS p);
    static IntPtr desktop;
    static string name;
    // A desktop that is never the one on the screen: what is shown there nobody sees.
    public static void Begin(string of) {
        name = "FangEngineFullCheck-" + of;
        SetProcessDpiAwarenessContext((IntPtr)(-4));
        desktop = CreateDesktopW(name, IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero);
        if (desktop == IntPtr.Zero) throw new Exception("cannot make a desktop");
    }
    public static int Start(string exe, string args, string dir) {
        var s = new STARTUPINFO(); s.cb = Marshal.SizeOf(s); s.desktop = name;
        PROCESS p;
        if (!CreateProcessW(exe, new StringBuilder("\"" + exe + "\" " + args), IntPtr.Zero, IntPtr.Zero, false, 0x08000000, IntPtr.Zero, dir, ref s, out p)) throw new Exception("cannot start " + exe);
        return p.pid;
    }
    public static IntPtr Find(int pid) {
        IntPtr found = IntPtr.Zero;
        EnumDesktopWindows(desktop, (h, l) => {
            int of; GetWindowThreadProcessId(h, out of);
            var kind = new StringBuilder(64); GetClassNameW(h, kind, 64);
            if (of == pid && IsWindowVisible(h) && kind.ToString().StartsWith("Fang")) found = h;
            return true;
        }, IntPtr.Zero);
        return found;
    }
    public static string State(IntPtr h) {
        RECT r; if (!GetWindowRect(h, out r)) return "gone";
        var i = new MONITORINFO(); i.size = Marshal.SizeOf(i);
        GetMonitorInfoW(MonitorFromWindow(h, 2), ref i);
        var m = i.monitor;
        return r.left == m.left && r.top == m.top && r.right == m.right && r.bottom == m.bottom ? "full" : "window";
    }
    public static void F11(IntPtr h) {
        PostMessageW(h, 0x100, (IntPtr)0x7A, (IntPtr)0x00570001);
        PostMessageW(h, 0x101, (IntPtr)0x7A, (IntPtr)unchecked((int)0xC0570001));
    }
    public static void AltEnter(IntPtr h) {
        PostMessageW(h, 0x104, (IntPtr)0x12, (IntPtr)0x20380001);
        PostMessageW(h, 0x104, (IntPtr)0x0D, (IntPtr)0x201C0001);
        PostMessageW(h, 0x105, (IntPtr)0x0D, (IntPtr)unchecked((int)0xE01C0001));
        PostMessageW(h, 0x101, (IntPtr)0x12, (IntPtr)unchecked((int)0xC0380001));
    }
    public static void Close(IntPtr h) { PostMessageW(h, 0x10, IntPtr.Zero, IntPtr.Zero); }
}
'@
$script:bad = 0
$file = Join-Path $Dir 'settings.txt'
$env:FANG_SETTINGS = $file
$env:FANG_SOUND = '0'
$env:FANG_HOME = ''
function Test-Is([string]$What, [string]$Want, [string]$Got) {
    if ($Got -eq $Want) { "PASS  $What" } else { "FAIL  ${What}: expected $Want, got $Got"; $script:bad = 1 }
}
function Get-Kept { (Get-Content $file -ErrorAction SilentlyContinue | Select-String '^fullscreen=').Line }
# The window's state as soon as it is $Want, or what it is after half a minute (a game looks at its keys once its world is loaded).
function Wait-State($Window, [string]$Want) {
    for ($i = 0; $i -lt 300; $i++) {
        Start-Sleep -Milliseconds 100
        $s = [FullCheck]::State($Window)
        if ($s -eq $Want) { Start-Sleep -Milliseconds 300; return [FullCheck]::State($Window) }
    }
    $s
}
function Start-Game([string]$Kept, [string]$Arguments) {
    Set-Content $file "# FangEngine settings`nmode=sandbox`nresolution=native`nfullscreen=$Kept" -Encoding ascii
    $script:id = [FullCheck]::Start($Exe, $Arguments, $Dir)
    for ($i = 0; $i -lt 300; $i++) {
        Start-Sleep -Milliseconds 100
        $w = [FullCheck]::Find($script:id)
        if ($w -ne [IntPtr]::Zero) { return $w }
    }
    Stop-Process -Id $script:id -Force -ErrorAction SilentlyContinue
    throw "${Case}: no window"
}
function Stop-Game($Window) {
    [FullCheck]::Close($Window)
    try { Wait-Process -Id $script:id -Timeout 15 -ErrorAction Stop } catch { Stop-Process -Id $script:id -Force -ErrorAction SilentlyContinue }
}
[FullCheck]::Begin("$Case-$PID")
if ($Case -eq 'online') { $env:FANG_ONLINE = '1' }
$kept = if ($Case -eq 'windowed') { '0' } else { '1' }
$arguments = if ($Case -eq 'launcher' -or $Case -eq 'windowed') { '--launcher' } else { '--window' }
$w = Start-Game $kept $arguments
try {
    $was = if ($kept -eq '1') { 'full' } else { 'window' }
    if ($was -eq 'window') { Start-Sleep 2 }
    $was = Wait-State $w $was
    Test-Is "${Case}: starts as it was left, fullscreen=$kept" $(if ($kept -eq '1') { 'full' } else { 'window' }) $was
    foreach ($key in 'F11', 'AltEnter') {
        $to = if ($was -eq 'full') { 'window' } else { 'full' }
        [FullCheck]::$key($w)
        $since = Get-Date
        $was = Wait-State $w $to
        $after = [int]((Get-Date) - $since).TotalMilliseconds
        Test-Is "${Case}: $key switches to $to (seen after $after ms)" $to $was
        $line = "fullscreen=$(if ($to -eq 'full') { 1 } else { 0 })"
        for ($i = 0; $i -lt 50 -and (Get-Kept) -ne $line; $i++) { Start-Sleep -Milliseconds 100 } # the next frame writes it
        Test-Is "${Case}: and that is kept" $line (Get-Kept)
    }
} finally { Stop-Game $w }
exit $script:bad
