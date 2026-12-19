<#
.SYNOPSIS
    Visual UI inspection & smoke-testing tool for RustyYTMusic.
.DESCRIPTION
    Launches (or attaches to) RustyYTMusic, finds the real top-level Iced window via
    Win32 EnumWindows (ignoring the 16x16 tray helper window), captures crisp PNG
    screenshots (PrintWindow with automatic CopyFromScreen fallback for DX12/wgpu),
    drives clicks/keystrokes, and prints live HTTP bridge status & RAM usage.
.EXAMPLE
    .\tools\inspect_ui.ps1 -Launch -Tour -WaitSeconds 5 -CloseAfter
    .\tools\inspect_ui.ps1 -Launch -OutName search -ClickRelX 580 -ClickRelY 26 -TypeText "Ed Sheeran" -PressEnter -WaitSeconds 4
    .\tools\inspect_ui.ps1 -Status
#>
param(
    [switch]$Launch,
    [switch]$KillExisting,
    [switch]$CloseAfter,
    [switch]$Status,
    [switch]$Tour,
    [switch]$UseDebug,
    [int]$WaitSeconds = 3,
    [string]$OutName = "capture",
    [int]$ClickRelX = -1,
    [int]$ClickRelY = -1,
    [string]$TypeText = "",
    [switch]$PressEnter,
    [switch]$PressEsc
)

$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$ExePath = if ($UseDebug) {
    Join-Path $Root "target\debug\rusty-ytmusic.exe"
} else {
    Join-Path $Root "target\release\rusty-ytmusic.exe"
}
$ShotDir = Join-Path $PSScriptRoot "screenshots"
New-Item -ItemType Directory -Force -Path $ShotDir | Out-Null

Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

if (-not ("RytmWin32V2" -as [type])) {
    Add-Type @"
using System;
using System.Runtime.InteropServices;

public static class RytmWin32V2 {
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT {
        public int Left, Top, Right, Bottom;
    }

    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdcBlt, uint nFlags);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, int dx, int dy, uint dwData, IntPtr dwExtraInfo);

    public const uint MOUSEEVENTF_LEFTDOWN = 0x0002;
    public const uint MOUSEEVENTF_LEFTUP   = 0x0004;
    public const uint PW_RENDERFULLCONTENT = 0x00000002;
    public const int SW_RESTORE = 9;

    public static IntPtr FindLargestVisibleWindow(uint targetPid) {
        IntPtr best = IntPtr.Zero;
        long bestArea = 0;
        EnumWindows((hWnd, lParam) => {
            uint pid;
            GetWindowThreadProcessId(hWnd, out pid);
            if (pid == targetPid && IsWindowVisible(hWnd)) {
                RECT r;
                if (GetWindowRect(hWnd, out r)) {
                    long w = Math.Max(0, r.Right - r.Left);
                    long h = Math.Max(0, r.Bottom - r.Top);
                    long area = w * h;
                    if (area > bestArea && w >= 300 && h >= 120) {
                        bestArea = area;
                        best = hWnd;
                    }
                }
            }
            return true;
        }, IntPtr.Zero);
        return best;
    }
}
"@
}

function Get-RytmInfo {
    $procs = Get-Process -Name "rusty-ytmusic" -ErrorAction SilentlyContinue
    foreach ($p in $procs) {
        $hwnd = [RytmWin32V2]::FindLargestVisibleWindow([uint32]$p.Id)
        if ($hwnd -ne [IntPtr]::Zero) {
            return [PSCustomObject]@{ Proc = $p; Id = $p.Id; Hwnd = $hwnd }
        }
    }
    return $null
}

function Show-BridgeStatus {
    Write-Host "=== RustyYTMusic Live Status ===" -ForegroundColor Cyan
    $info = Get-RytmInfo
    if ($info) {
        $memMb = [math]::Round($info.Proc.WorkingSet64 / 1MB, 1)
        Write-Host "Process: PID=$($info.Id)  RAM=${memMb} MB  HWND=$($info.Hwnd)"
    } else {
        Write-Host "Process: NOT RUNNING" -ForegroundColor Yellow
        return
    }
    foreach ($ep in @("song", "shuffle", "repeat-mode")) {
        try {
            $resp = Invoke-RestMethod -Uri "http://127.0.0.1:26539/api/v1/$ep" -TimeoutSec 2
            Write-Host "  /api/v1/${ep}: $($resp | ConvertTo-Json -Compress)"
        } catch {
            Write-Host "  /api/v1/${ep}: unreachable" -ForegroundColor DarkGray
        }
    }
    try {
        $lyr = Invoke-RestMethod -Uri "http://127.0.0.1:26539/api/v1/lyrics" -TimeoutSec 2
        if ($lyr) {
            Write-Host "  /api/v1/lyrics: source=$($lyr.source) synced=$($lyr.is_synced) lines=$($lyr.lines.Count)"
        } else {
            Write-Host "  /api/v1/lyrics: null"
        }
    } catch {
        Write-Host "  /api/v1/lyrics: unreachable" -ForegroundColor DarkGray
    }
}

function Capture-RytmWindow($Info, [string]$FileName) {
    $hwnd = $Info.Hwnd
    if ([RytmWin32V2]::IsIconic($hwnd)) {
        [RytmWin32V2]::ShowWindow($hwnd, [RytmWin32V2]::SW_RESTORE) | Out-Null
        Start-Sleep -Milliseconds 300
    }
    [RytmWin32V2]::SetForegroundWindow($hwnd) | Out-Null
    Start-Sleep -Milliseconds 350

    $rect = New-Object RytmWin32V2+RECT
    [RytmWin32V2]::GetWindowRect($hwnd, [ref]$rect) | Out-Null
    $w = $rect.Right - $rect.Left
    $h = $rect.Bottom - $rect.Top
    if ($w -le 0 -or $h -le 0) {
        throw "Invalid window bounds: ${w}x${h}"
    }

    $bmp = New-Object System.Drawing.Bitmap($w, $h)
    $gfx = [System.Drawing.Graphics]::FromImage($bmp)
    $hdc = $gfx.GetHdc()
    $pwOk = [RytmWin32V2]::PrintWindow($hwnd, $hdc, [RytmWin32V2]::PW_RENDERFULLCONTENT)
    $gfx.ReleaseHdc($hdc)

    # Detect blank/black PrintWindow output from DX12/wgpu swapchains
    $sampleBlack = $true
    if ($pwOk) {
        $stepX = [Math]::Max(1, [int]($w / 10))
        $stepY = [Math]::Max(1, [int]($h / 10))
        for ($x = $stepX; $x -lt $w -and $sampleBlack; $x += $stepX) {
            for ($y = $stepY; $y -lt $h; $y += $stepY) {
                $px = $bmp.GetPixel($x, $y)
                if ($px.R -gt 12 -or $px.G -gt 12 -or $px.B -gt 12) {
                    $sampleBlack = $false
                    break
                }
            }
        }
    }

    if (-not $pwOk -or $sampleBlack) {
        $gfx.CopyFromScreen($rect.Left, $rect.Top, 0, 0, (New-Object System.Drawing.Size($w, $h)))
    }

    $outPath = Join-Path $ShotDir "$FileName.png"
    $bmp.Save($outPath, [System.Drawing.Imaging.ImageFormat]::Png)
    $gfx.Dispose()
    $bmp.Dispose()
    Write-Host "Saved: $outPath (${w}x${h}, printWindow=$pwOk, screenFallback=$sampleBlack)" -ForegroundColor Green
    return $outPath
}

function Invoke-RelClick($Info, [int]$RelX, [int]$RelY) {
    $hwnd = $Info.Hwnd
    [RytmWin32V2]::SetForegroundWindow($hwnd) | Out-Null
    Start-Sleep -Milliseconds 120
    $rect = New-Object RytmWin32V2+RECT
    [RytmWin32V2]::GetWindowRect($hwnd, [ref]$rect) | Out-Null
    $absX = $rect.Left + $RelX
    $absY = $rect.Top + $RelY
    [RytmWin32V2]::SetCursorPos($absX, $absY) | Out-Null
    Start-Sleep -Milliseconds 80
    [RytmWin32V2]::mouse_event([RytmWin32V2]::MOUSEEVENTF_LEFTDOWN, 0, 0, 0, [IntPtr]::Zero)
    Start-Sleep -Milliseconds 50
    [RytmWin32V2]::mouse_event([RytmWin32V2]::MOUSEEVENTF_LEFTUP, 0, 0, 0, [IntPtr]::Zero)
}

if ($KillExisting) {
    Get-Process -Name "rusty-ytmusic" -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Milliseconds 400
}

$info = Get-RytmInfo
if (-not $info -and ($Launch -or $Tour)) {
    if (-not (Test-Path $ExePath)) {
        throw "Executable not found: $ExePath"
    }
    Write-Host "Launching $ExePath ..." -ForegroundColor Cyan
    Start-Process -FilePath $ExePath | Out-Null
    $deadline = (Get-Date).AddSeconds(20)
    while ((Get-Date) -lt $deadline) {
        $info = Get-RytmInfo
        if ($info) { break }
        Start-Sleep -Milliseconds 250
    }
    if (-not $info) {
        throw "Timed out waiting for RustyYTMusic main window."
    }
    Start-Sleep -Seconds $WaitSeconds
}

if ($Status) {
    Show-BridgeStatus
    if (-not $Tour -and -not $Launch -and $ClickRelX -lt 0 -and -not $TypeText) {
        exit 0
    }
}

if (-not $info) {
    throw "RustyYTMusic is not running. Pass -Launch to start it."
}

if ($Tour) {
    Show-BridgeStatus
    $rect = New-Object RytmWin32V2+RECT
    [RytmWin32V2]::GetWindowRect($info.Hwnd, [ref]$rect) | Out-Null
    $winW = $rect.Right - $rect.Left

    # 1. Home
    Capture-RytmWindow -Info $info -FileName "tour_01_home" | Out-Null

    # 2. Explore (left sidebar nav #2)
    Invoke-RelClick -Info $info -RelX 100 -RelY 155
    Start-Sleep -Seconds 3
    Capture-RytmWindow -Info $info -FileName "tour_02_explore" | Out-Null

    # 3. Library (left sidebar nav #3)
    Invoke-RelClick -Info $info -RelX 100 -RelY 195
    Start-Sleep -Milliseconds 900
    Capture-RytmWindow -Info $info -FileName "tour_03_library" | Out-Null

    # 4. Synced Lyrics full canvas (left sidebar nav #4)
    Invoke-RelClick -Info $info -RelX 100 -RelY 235
    Start-Sleep -Milliseconds 900
    Capture-RytmWindow -Info $info -FileName "tour_04_lyrics" | Out-Null

    # 5. Settings (top-right gear icon)
    Invoke-RelClick -Info $info -RelX ($winW - 148) -RelY 26
    Start-Sleep -Milliseconds 900
    Capture-RytmWindow -Info $info -FileName "tour_05_settings" | Out-Null

    # 6. Return to Home
    Invoke-RelClick -Info $info -RelX 100 -RelY 115
    Start-Sleep -Milliseconds 700
} else {
    if ($ClickRelX -ge 0 -and $ClickRelY -ge 0) {
        Invoke-RelClick -Info $info -RelX $ClickRelX -RelY $ClickRelY
        Start-Sleep -Milliseconds 250
    }
    if ($TypeText -ne "") {
        [System.Windows.Forms.SendKeys]::SendWait($TypeText)
        Start-Sleep -Milliseconds 200
    }
    if ($PressEnter) {
        [System.Windows.Forms.SendKeys]::SendWait("{ENTER}")
    }
    if ($PressEsc) {
        [System.Windows.Forms.SendKeys]::SendWait("{ESC}")
    }
    if ($ClickRelX -ge 0 -or $TypeText -ne "" -or $PressEnter -or $PressEsc) {
        Start-Sleep -Seconds $WaitSeconds
    }
    Capture-RytmWindow -Info $info -FileName $OutName | Out-Null
}

if ($CloseAfter) {
    Stop-Process -Id $info.Id -Force -ErrorAction SilentlyContinue
}
