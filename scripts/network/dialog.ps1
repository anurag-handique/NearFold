# Presses Open or Save in the system dialog of one app, found by its process ID. With -File it types that file's
# path first, which only the Open dialog takes. Without it the suggested name stays.
param([Parameter(Mandatory)][int]$AppId, [string]$File)
$ErrorActionPreference = 'Stop'
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class W {
  public delegate bool Each(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] public static extern bool EnumWindows(Each e, IntPtr p);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr w, Each e, IntPtr p);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint id);
  [DllImport("user32.dll")] public static extern int GetDlgCtrlID(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, string l);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, StringBuilder l);
  public static string Text(IntPtr h) { var s = new StringBuilder(500); SendMessage(h, 0x000D, (IntPtr)500, s); return s.ToString(); }
  static string Class(IntPtr h) { var s = new StringBuilder(99); GetClassName(h, s, 99); return s.ToString(); }
  public static IntPtr Dialog(uint app) { IntPtr found = IntPtr.Zero;
    EnumWindows((h, p) => { uint id; GetWindowThreadProcessId(h, out id); if (id == app && Class(h) == "#32770" && IsWindowVisible(h)) found = h; return true; }, IntPtr.Zero); return found; }
  public static IntPtr Child(IntPtr d, int control, string kind) { IntPtr found = IntPtr.Zero;
    EnumChildWindows(d, (h, p) => { if (GetDlgCtrlID(h) == control && Class(h) == kind) found = h; return true; }, IntPtr.Zero); return found; }
}
'@
$dialog = [IntPtr]::Zero
for ($i = 0; $i -lt 60 -and $dialog -eq [IntPtr]::Zero; $i++) { $dialog = [W]::Dialog($AppId); Start-Sleep -Milliseconds 200 }
if ($dialog -eq [IntPtr]::Zero) { 'no dialog'; exit 1 }
Start-Sleep -Milliseconds 1200
if ($File) {
  $edit = [W]::Child($dialog, 1148, 'Edit')
  if ($edit -eq [IntPtr]::Zero) { [void][W]::PostMessage($dialog, 0x0111, [IntPtr]2, [IntPtr]::Zero); 'no name box, cancelled'; exit 1 }
  [void][W]::SendMessage($edit, 0x000C, [IntPtr]::Zero, $File)
}
[void][W]::PostMessage([W]::Child($dialog, 1, 'Button'), 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero)
for ($i = 0; $i -lt 25; $i++) { Start-Sleep -Milliseconds 200; if ([W]::Dialog($AppId) -eq [IntPtr]::Zero) { 'dialog answered'; exit 0 } }
[void][W]::PostMessage($dialog, 0x0111, [IntPtr]2, [IntPtr]::Zero)
'dialog did not close, cancelled'; exit 1
