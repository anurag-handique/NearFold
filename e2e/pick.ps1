param([string]$path)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
$A = [System.Windows.Automation.AutomationElement]; $S = [System.Windows.Automation.TreeScope]
function Cond($p, $v) { New-Object System.Windows.Automation.PropertyCondition($p, $v) }
$dialog = $null
for ($i = 0; $i -lt 60 -and -not $dialog; $i++) {
  Start-Sleep -Milliseconds 250
  $ids = (Get-Process nearfold -ErrorAction SilentlyContinue).Id
  foreach ($id in $ids) {
    foreach ($top in $A::RootElement.FindAll($S::Children, (Cond $A::ProcessIdProperty $id))) {
      if ($top.Current.ClassName -eq '#32770') { $dialog = $top }
      else { $in = $top.FindFirst($S::Children, (Cond $A::ClassNameProperty '#32770')); if ($in) { $dialog = $in } }
    }
  }
}
if (-not $dialog) { Write-Output "no dialog"; exit 1 }
$edit = $null
for ($i = 0; $i -lt 40 -and -not $edit; $i++) {
  foreach ($n in '1152','1148','1001') { if (-not $edit) {
    $and = New-Object System.Windows.Automation.AndCondition((Cond $A::AutomationIdProperty $n), (Cond $A::ControlTypeProperty ([System.Windows.Automation.ControlType]::Edit)))
    $edit = $dialog.FindFirst($S::Descendants, $and) } }
  if (-not $edit) { Start-Sleep -Milliseconds 250 }
}
if (-not $edit) { $dialog.FindAll($S::Descendants, (Cond $A::ControlTypeProperty ([System.Windows.Automation.ControlType]::Edit))) | % { Write-Output ("edit " + $_.Current.AutomationId + " " + $_.Current.Name) }; exit 2 }
$edit.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($path)
Start-Sleep -Milliseconds 400
$ok = $dialog.FindFirst($S::Children, (Cond $A::AutomationIdProperty '1'))
if (-not $ok) { $ok = $dialog.FindFirst($S::Descendants, (Cond $A::AutomationIdProperty '1')) }
$ok.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
Start-Sleep -Milliseconds 700
Write-Output "ok"
