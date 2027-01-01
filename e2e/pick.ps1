# Types a path into the open or save dialog of Nearfold and accepts it.
param([string]$path)
Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class W {
  public delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(P p, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, P p, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint id);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern int GetDlgCtrlID(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetParent(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, string l);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int SendMessageW(IntPtr h, uint m, int w, StringBuilder l);
  public static string Text(IntPtr h) { var s = new StringBuilder(300); SendMessageW(h, 0x000D, 300, s); return s.ToString(); }
  public static string Class(IntPtr h) { var s = new StringBuilder(200); GetClassNameW(h, s, 200); return s.ToString(); }
  public static List<IntPtr> Dialogs(uint id) { var all = new List<IntPtr>(); EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == id && Class(h) == "#32770" && IsWindowVisible(h)) all.Add(h); return true; }, IntPtr.Zero); return all; }
  public static List<IntPtr> Children(IntPtr of) { var all = new List<IntPtr>(); EnumChildWindows(of, (h, l) => { all.Add(h); return true; }, IntPtr.Zero); return all; }
}
"@
$dialog = $null
for ($i = 0; $i -lt 60 -and -not $dialog; $i++) {
  Start-Sleep -Milliseconds 250
  foreach ($id in (Get-Process nearfold -ErrorAction SilentlyContinue).Id) { $d = [W]::Dialogs($id); if ($d.Count) { $dialog = $d[0] } }
}
if (-not $dialog) { Write-Output "no dialog"; exit 1 }
# 1152 is the box of a folder dialog, 1148 of an open dialog and 1001 of a save dialog.
$edit = $null
for ($i = 0; $i -lt 40 -and -not $edit; $i++) {
  Start-Sleep -Milliseconds 250
  foreach ($h in [W]::Children($dialog)) {
    if ([W]::Class($h) -ne 'Edit') { continue }
    $ids = @([W]::GetDlgCtrlID($h), [W]::GetDlgCtrlID([W]::GetParent($h)), [W]::GetDlgCtrlID([W]::GetParent([W]::GetParent($h))))
    if ($ids | ? { $_ -in 1152, 1148, 1001 }) { $edit = $h }
  }
}
if (-not $edit) { foreach ($h in [W]::Children($dialog)) { Write-Output ([W]::Class($h) + " " + [W]::GetDlgCtrlID($h)) }; exit 2 }
if (@([W]::GetDlgCtrlID($edit), [W]::GetDlgCtrlID([W]::GetParent($edit))) -contains 1001) {
  # A save dialog notices only what is typed.
  [void][W]::SendMessageW($edit, 0x000C, [IntPtr]::Zero, '')
  foreach ($c in $path.ToCharArray()) { [void][W]::PostMessageW($edit, 0x0102, [IntPtr][int]$c, [IntPtr]1) }
  Start-Sleep -Milliseconds 800
} else { [void][W]::SendMessageW($edit, 0x000C, [IntPtr]::Zero, $path) }
Start-Sleep -Milliseconds 400
for ($try = 0; $try -lt 4; $try++) {
  # A folder dialog first goes to the folder, and takes it at the second press.
  foreach ($h in [W]::Children($dialog)) { if ([W]::Class($h) -eq 'Button' -and [W]::GetDlgCtrlID($h) -eq 1) { [void][W]::PostMessageW($h, 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero) } }
  for ($i = 0; $i -lt 8; $i++) { Start-Sleep -Milliseconds 250; if (-not [W]::IsWindowVisible($dialog)) { Write-Output "ok"; exit 0 } }
}
foreach ($id in (Get-Process nearfold).Id) { foreach ($d in [W]::Dialogs($id)) { Write-Output "dialog"; foreach ($h in [W]::Children($d)) { Write-Output ([W]::Class($h) + " " + [W]::GetDlgCtrlID($h) + " " + [W]::Text($h)) } } }
Write-Output "still open"; exit 3
