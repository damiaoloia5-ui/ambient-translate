param()
$ErrorActionPreference = 'Continue'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName System.Speech

$root = [System.Windows.Automation.AutomationElement]::RootElement
$winCond = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::NameProperty, 'Ambient Translate')
$ovCond = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::NameProperty, 'AmbientTranslateSubtitleOverlay')

function Get-MainWin {
    $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $winCond)
}
function Get-StatusTexts($win) {
    $out = @()
    if (-not $win) { return $out }
    $texts = $win.FindAll([System.Windows.Automation.TreeScope]::Descendants,
        [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($t in $texts) {
        $n = $t.Current.Name
        if ($n -and ($n -match '监听|准备|初始化|出错|无法|失败|停止字幕|开始字幕|翻译服务|未检测')) { $out += $n }
    }
    return $out | Select-Object -Unique
}

$win = Get-MainWin
if (-not $win) { Write-Output 'T+0 NO-WIN'; exit }
$btn = $win.FindFirst([System.Windows.Automation.TreeScope]::Descendants,
    (New-Object System.Windows.Automation.PropertyCondition(
        [System.Windows.Automation.AutomationElement]::NameProperty, '开始字幕')))
if ($btn) {
    $btn.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Write-Output 'T+0 clicked-start'
} else {
    Write-Output 'T+0 already-listening-or-no-button'
}

# Speak in the BACKGROUND job (looping sentences for ~30s)
$job = Start-Job -ScriptBlock {
    Add-Type -AssemblyName System.Speech
    $t = New-Object System.Speech.Synthesis.SpeechSynthesizer
    $t.Rate = 0
    1..4 | ForEach-Object {
        $t.Speak('The weather is beautiful today, so we decided to go for a walk in the park.')
        Start-Sleep -Milliseconds 700
        $t.Speak('Please turn off the lights before you leave the room.')
        Start-Sleep -Milliseconds 700
    }
}

$seenOverlay = @{}
for ($i = 1; $i -le 40; $i++) {
    Start-Sleep -Seconds 1
    $win = Get-MainWin
    $states = Get-StatusTexts $win
    $stateStr = ($states -join ' | ')
    Write-Output "T+$i STATE: $stateStr"
    $ov = $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $ovCond)
    if ($ov) {
        $lines = $ov.FindAll([System.Windows.Automation.TreeScope]::Descendants,
            [System.Windows.Automation.Condition]::TrueCondition)
        foreach ($l in $lines) {
            $n = $l.Current.Name
            if ($n -and $n.Trim() -and -not $seenOverlay.ContainsKey($n)) {
                $seenOverlay[$n] = $true
                Write-Output "T+$i OVERLAY-LINE: $n"
            }
        }
    }
    if ($seenOverlay.Count -ge 4) { break }
}
Stop-Job $job -ErrorAction SilentlyContinue
Remove-Job $job -Force -ErrorAction SilentlyContinue
Write-Output 'PROBE-DONE'
