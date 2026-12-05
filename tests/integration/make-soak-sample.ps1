$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Speech
$voice = New-Object System.Speech.Synthesis.SpeechSynthesizer
$stream = New-Object System.IO.MemoryStream
try {
    $voice.SelectVoiceByHints([System.Speech.Synthesis.VoiceGender]::NotSet, [System.Speech.Synthesis.VoiceAge]::NotSet, 0, [cultureinfo]'en-US')
    $format = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(16000, [System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen, [System.Speech.AudioFormat.AudioChannel]::Mono)
    $voice.SetOutputToAudioStream($stream, $format)
    $voice.Speak('Welcome to our language workshop. Today we will explore different ways to communicate. The library opens at nine in the morning. Please bring a notebook and a blue pen. Our next meeting is scheduled for Thursday. We will discuss the results of the experiment. The train arrives at platform number seven. Remember to check your ticket before boarding. This garden has flowers in many different colors. Visitors can follow the path around the lake. A good explanation starts with a clear example. Thank you for listening and enjoy the rest of your day.')
    [IO.File]::WriteAllBytes((Join-Path $PSScriptRoot 'soak-sample.pcm'), $stream.ToArray())
    "pcm_bytes=$($stream.Length)"
    "duration_seconds=$($stream.Length / 32000)"
} finally { $voice.Dispose(); $stream.Dispose() }
