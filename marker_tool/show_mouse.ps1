Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public class WinInfo {
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X; public int Y; }
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
  [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr hWnd, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hWnd, ref POINT p);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
}
"@

$genshin = [string]([char]0x539F) + [string]([char]0x795E)
$cloud = [string]([char]0x4E91) + [char]0x00B7 + $genshin
$titles = @($genshin, "Genshin Impact", $cloud)
$originX = 0; $originY = 0; $found = $false
$cb = [WinInfo+EnumWindowsProc]{
  param($h, $l)
  $sb = New-Object System.Text.StringBuilder 256
  [WinInfo]::GetWindowText($h, $sb, 256) | Out-Null
  $t = $sb.ToString().Trim()
  if ($titles -contains $t) {
    $p = New-Object WinInfo+POINT
    $p.X = 0; $p.Y = 0
    [WinInfo]::ClientToScreen($h, [ref]$p) | Out-Null
    $script:originX = $p.X; $script:originY = $p.Y; $script:found = $true
    return $false
  }
  return $true
}
[WinInfo]::EnumWindows($cb, [IntPtr]::Zero) | Out-Null

if ($found) {
  Write-Host ("Game client origin: X={0}  Y={1}" -f $originX, $originY)
} else {
  Write-Host "Game window not found - origin unknown (still showing mouse pos)"
}
Write-Host "Move mouse to the STAR center, read SCREEN X/Y. Press ESC to quit."
while ($true) {
  $p = New-Object WinInfo+POINT
  [WinInfo]::GetCursorPos([ref]$p) | Out-Null
  if ($found) {
    $rx = $p.X - $originX; $ry = $p.Y - $originY
    Write-Host ("`rScreen X={0,4} Y={1,4}   |   relative X={2,4} Y={3,4}   " -f $p.X, $p.Y, $rx, $ry) -NoNewline
  } else {
    Write-Host ("`rScreen X={0,4} Y={1,4}      " -f $p.X, $p.Y) -NoNewline
  }
  if ([Console]::KeyAvailable) {
    $k = [Console]::ReadKey($true)
    if ($k.Key -eq 'Escape') { Write-Host ""; break }
  }
  Start-Sleep -Milliseconds 80
}
