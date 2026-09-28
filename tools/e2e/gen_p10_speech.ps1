param([string]$Out = "D:\AIProjects\ambient-translate\runtime-data\asr\p10_test_en.wav")
Add-Type -AssemblyName System.Speech
$s = New-Object System.Speech.Synthesis.SpeechSynthesizer
$fmt = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(16000, [System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen, [System.Speech.AudioFormat.AudioChannel]::Mono)
$s.SetOutputToWaveFile($Out, $fmt)
$s.Speak("Run npm install to add the dependencies before you start the dev server.")
$s.Dispose()
Write-Output "wrote $Out"
