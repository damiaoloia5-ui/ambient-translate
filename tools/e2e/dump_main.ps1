param()
$ErrorActionPreference = 'Continue'
Add-Type -AssemblyName UIAutomationClient
$root = [System.Windows.Automation.AutomationElement]::RootElement
$c = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::NameProperty, 'Ambient Translate')
$win = $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $c)
if (-not $win) { Write-Output 'NO-WIN'; exit }
$texts = $win.FindAll([System.Windows.Automation.TreeScope]::Descendants,
    [System.Windows.Automation.Condition]::TrueCondition)
foreach ($t in $texts) {
    $n = $t.Current.Name
    if ($n -and $n.Trim().Length -gt 1) { Write-Output $n }
}
