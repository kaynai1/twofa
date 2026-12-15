$env:APPDATA = 'D:\twofa\.test-appdata'
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9223'
New-Item -ItemType Directory -Force -Path 'D:\twofa\.test-appdata\com.twofa.app' | Out-Null
$p = Start-Process -FilePath 'D:\twofa\src-tauri\target\release\twofa.exe' -ArgumentList '--data-dir','D:\twofa\.test-appdata\com.twofa.app' -PassThru
$p.Id | Out-File -Encoding ascii 'D:\twofa\.test-pid'
Write-Output "started pid $($p.Id)"
