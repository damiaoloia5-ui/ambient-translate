param()
$ErrorActionPreference = 'Continue'
Add-Type -AssemblyName UIAutomationClient
$root = [System.Windows.Automation.AutomationElement]::RootElement
$c = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::NameProperty, 'AmbientTranslateSubtitleOverlay')
$ov = $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $c)
if ($ov) {
    Write-Output 'OVERLAY-FOUND'
    $texts = $ov.FindAll([System.Windows.Automation.TreeScope]::Descendants,
        [System.Windows.Automation.Condition]::TrueCondition)
    Write-Output "children: $($texts.Count)"
    foreach ($t in $texts) {
        $n = $t.Current.Name
        if ($n -and $n.Trim()) { Write-Output "LINE: $n" }
    }
} else {
    Write-Output 'NO-OVERLAY'
    # list ALL top-level windows to see what's there
    $wins = $root.FindAll([System.Windows.Automation.TreeScope]::Children,
        [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($w in $wins) {
        $n = $w.Current.Name
        $pid2 = $w.Current.ProcessId
        if ($n -like '*Ambient*' -or $n -like '*Subtitle*') { Write-Output "TOP: '$n' pid=$pid2" }
    }
}
