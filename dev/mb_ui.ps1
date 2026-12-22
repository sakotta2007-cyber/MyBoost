Add-Type -AssemblyName System.Windows.Forms,System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public class MBUI {
 [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h,int x,int y,int w,int ht,bool r);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint f,uint dx,uint dy,uint d,UIntPtr e);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string cls, string title);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, System.Text.StringBuilder sb, int max);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
 public struct POINT { public int X,Y; }
 public struct RECT { public int L,T,R,B; }
 public static void Click(int x,int y){ SetCursorPos(x,y); System.Threading.Thread.Sleep(150); mouse_event(2,0,0,0,UIntPtr.Zero); System.Threading.Thread.Sleep(70); mouse_event(4,0,0,0,UIntPtr.Zero); }
}
"@
$global:exe = 'C:\Programki\MyBoost\target\debug\myboost.exe'
function Launch-MB([int]$x=60,[int]$y=30,[int]$w=1220,[int]$h=810,[int]$wait=8) {
  Get-Process myboost -EA SilentlyContinue | ForEach-Object { $_.Kill() }
  Start-Sleep -Milliseconds 500
  $global:p = Start-Process $global:exe -PassThru
  Start-Sleep -Seconds $wait
  $global:proc = Get-Process -Id $global:p.Id -EA SilentlyContinue
  if (-not $global:proc) { throw 'myboost not running' }
  $global:h = $global:proc.MainWindowHandle
  [MBUI]::MoveWindow($global:h, $x, $y, $w, $h, $true) | Out-Null
  [MBUI]::SetForegroundWindow($global:h) | Out-Null
  Start-Sleep -Milliseconds 900
  $pt = New-Object MBUI+POINT; [MBUI]::ClientToScreen($global:h, [ref]$pt) | Out-Null
  $global:ox = $pt.X; $global:oy = $pt.Y
  $global:bx = $x - 10; $global:by = $y - 10; $global:bw = $w + 20; $global:bh = $h + 20
  "client origin: $($global:ox),$($global:oy)"
}
function Shot([string]$name) {
  $bmp = New-Object Drawing.Bitmap $global:bw, $global:bh
  $g = [Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($global:bx, $global:by, 0, 0, $bmp.Size)
  $path = "$env:TEMP\$name.png"
  $bmp.Save($path, [Drawing.Imaging.ImageFormat]::Png); $g.Dispose(); $bmp.Dispose()
}
# клик по координатам относительно клиентской области окна
function ClickC([int]$dx,[int]$dy,[int]$sleep=900) { [MBUI]::Click($global:ox + $dx, $global:oy + $dy); Start-Sleep -Milliseconds $sleep }
# элементы egui не являются HWND — координаты подбираем по скриншотам (масштаб 1:1, DPI 96)

