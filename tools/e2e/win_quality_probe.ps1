# Drive the Windows app: click 开始字幕, speak English via TTS,
# then poll the subtitle overlay window and dump every English/Chinese
# line it shows (ground truth for the quality diagnosis).
param()
$ErrorActionPreference = 'SilentlyContinue'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName System.Speech

$root = [System.Windows.Automation.AutomationElement]::RootElement
$cond = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::NameProperty, 'Ambient Translate')
$win = $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
if (-not $win) { Write-Output 'NO-WINDOW'; exit }
$btnCond = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::NameProperty, '开始字幕')
$btn = $win.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $btnCond)
if (-not $btn) {
    $btnCond2 = New-Object System.Windows.Automation.PropertyCondition(
        [System.Windows.Automation.AutomationElement]::NameProperty, '停止字幕')
    $btn = $win.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $btnCond2)
}
if (-not $btn) { Write-Output 'NO-BUTTON'; exit }
$btn.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
Write-Output 'STARTED'
Start-Sleep -Seconds 3

$tts = New-Object System.Speech.Synthesis.SpeechSynthesizer
$tts.Rate = 0

$overlayCond = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::NameProperty, 'AmbientTranslateSubtitleOverlay')

$job = Start-Job -ScriptBlock {
    Add-Type -AssemblyName System.Speech
    $t = New-Object System.Speech.Synthesis.SpeechSynthesizer
    1..3 | ForEach-Object {
        $t.Speak('The weather is beautiful today, so we decided to go for a walk in the park.')
        Start-Sleep -Milliseconds 500
        $t.Speak('Please turn off the lights before you leave the room.')
        Start-Sleep -Milliseconds 500
    }
}

$seen = @{}
$deadline = (Get-Date).AddSeconds(45)
while ((Get-Date) -lt $deadline) {
    $ov = $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $overlayCond)
    if ($ov) {
        $texts = $ov.FindAll([System.Windows.Automation.TreeScope]::Descendants,
            [System.Windows.Automation.Condition]::TrueCondition)
        foreach ($t in $texts) {
            $n = $t.CurrentName
            if ($n -and $n.Trim() -and -not $seen.ContainsKey($n)) {
                $seen[$n] = $true
                Write-Output "LINE: $n"
            }
        }
    }
    Start-Sleep -Milliseconds 700
}
Stop-Job $job; Remove-Job $job -Force
Write-Output 'DONE'
