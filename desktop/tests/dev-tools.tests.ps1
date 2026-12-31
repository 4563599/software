$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
. (Join-Path $root 'dev-tools\dev-tools-core.ps1')

# Phones: two ready, one waiting for authorisation, with adb's own banner lines mixed in.
$list=@"
* daemon not running; starting now at tcp:5037
* daemon started successfully
List of devices attached
R5CT00TEST1            device product:r0qzcx model:SM_S9010 device:r0q transport_id:4
a1b2c3d4                device product:umi model:Mi_10 device:umi transport_id:2
emulator-5554          unauthorized transport_id:7

"@
$devices=@(ConvertFrom-AdbDeviceList -Text $list)
if(($devices|ForEach-Object{$_.Serial+'|'+$_.State+'|'+$_.Model}) -join ';' -ne 'R5CT00TEST1|device|SM S9010;a1b2c3d4|device|Mi 10;emulator-5554|unauthorized|'){throw 'adb device list parsing regressed.'}
if(@(ConvertFrom-AdbDeviceList -Text "List of devices attached`r`n`r`n").Count -ne 0){throw 'An empty device list must give no phones.'}

# Foreground activity, from the newer top-resumed line, the older resumed line, and a focused window.
$modern=@"
    topResumedActivity=ActivityRecord{7a812aa u0 com.example.sdk/.ApLogStressActivity} t4452}
  ResumedActivity: ActivityRecord{1111111 u0 com.other/.Other t1}
"@
$activity=(ConvertFrom-ActivityDump -Text $modern).Activity
if($activity.Component -ne 'com.example.sdk/.ApLogStressActivity' -or $activity.Package -ne 'com.example.sdk' -or $activity.ClassName -ne 'com.example.sdk.ApLogStressActivity'){throw 'Top resumed activity parsing regressed.'}
$old=(ConvertFrom-ActivityDump -Text '    mResumedActivity: ActivityRecord{abc u0 com.example.connect/com.example.shop.ui.MainActivity t12568}').Activity
if($old.ClassName -ne 'com.example.shop.ui.MainActivity' -or $old.Package -ne 'com.example.connect'){throw 'Resumed activity parsing on older Android regressed.'}
if($null -ne (ConvertFrom-ActivityDump -Text '').Activity){throw 'No dump must give no activity.'}
$focus=(ConvertFrom-WindowFocusDump -Text "  mCurrentFocus=Window{3f2 u0 NotificationShade}`n  mFocusedApp=ActivityRecord{9 u0 com.android.settings/.Settings t3}").Activity
if($focus.ClassName -ne 'com.android.settings.Settings'){throw 'Focused window parsing regressed.'}

# Task stacks, as "dumpsys activity activities | grep" prints them on Android 13-16 (Samsung repeats the hierarchy
# and nests the home task) and on Android 9 (TaskRecord).
$taskDump=@"
  * Task{4d8bd9a #12578 type=standard A=10020:com.example.connect U=0 visible=true visibleRequested=true mode=fullscreen translucent=false sz=2}
    topResumedActivity=ActivityRecord{227387628 u0 com.example.connect/com.example.shop.ui.activity.register.SignUpEmailActivity t12578}
    * Hist  #1: ActivityRecord{227387628 u0 com.example.connect/com.example.shop.ui.activity.register.SignUpEmailActivity t12578}
      rootOfTask=false task=Task{4d8bd9a #12578 type=standard A=10020:com.example.connect}
    * Hist  #0: ActivityRecord{164081443 u0 com.example.connect/com.example.shop.ui.activity.welcome.WelcomeActivity t12578}
  * Task{34665b9 #1 type=home U=0 visible=false visibleRequested=false mode=fullscreen translucent=false sz=1}
    * Task{84cee30 #12527 type=home I=com.sec.android.app.launcher/.activities.LauncherActivity U=0 rootTaskId=1 visible=false sz=1}
      * Hist  #0: ActivityRecord{36155251 u0 com.sec.android.app.launcher/.activities.LauncherActivity t12527}
  * Task{99b4ae #4452 type=standard A=10429:com.example.sdk U=0 visible=false sz=2}
    * Hist  #1: ActivityRecord{7a812aa u0 com.example.sdk/.ApLogStressActivity} t4452}
    * Hist  #0: ActivityRecord{1a221d1 u0 com.example.sdk/.MainActivity} t4452}
  * Task{b4feb0 #4 type=undefined U=0 rootTaskId=2 visible=false mode=multi-window sz=0}
    Resumed: ActivityRecord{227387628 u0 com.example.connect/com.example.shop.ui.activity.register.SignUpEmailActivity t12578}
  topDisplayFocusedRootTask=Task{4d8bd9a #12578 type=standard A=10020:com.example.connect}
      * Task{4d8bd9a #12578 type=standard A=10020:com.example.connect U=0 visible=true sz=2}
        * ActivityRecord{227387628 u0 com.example.connect/com.example.shop.ui.activity.register.SignUpEmailActivity t12578}
"@
$tasks=@(ConvertFrom-TaskDump -Text $taskDump)
if(($tasks|ForEach-Object{[string]$_.Id+'|'+$_.Type+'|'+$_.Affinity+'|'+$_.Visible+'|'+$_.Activities.Count}) -join ';' -ne '12578|standard|com.example.connect|True|2;12527|home|com.sec.android.app.launcher|False|1;4452|standard|com.example.sdk|False|2'){throw "Task stack parsing regressed: $(($tasks|ForEach-Object{[string]$_.Id+'|'+$_.Activities.Count}) -join ';')"}
if(($tasks[0].Activities|ForEach-Object{$_.ShortName+'|'+$_.Resumed}) -join ',' -ne 'SignUpEmailActivity|True,WelcomeActivity|False'){throw 'Task activities must run from the top of the stack and mark the one on screen.'}
if(($tasks[2].Activities|ForEach-Object ClassName) -join ',' -ne 'com.example.sdk.ApLogStressActivity,com.example.sdk.MainActivity' -or $tasks[2].Activities[0].Resumed){throw 'Short activity names in a task regressed.'}
$oldDump=@"
    * TaskRecord{8f3fd0e #4 A=com.example.app U=0 StackId=1 sz=2}
      * Hist #1: ActivityRecord{c1 u0 com.example.app/.DetailActivity t4}
      * Hist #0: ActivityRecord{c0 u0 com.example.app/.MainActivity t4}
    mResumedActivity: ActivityRecord{c1 u0 com.example.app/.DetailActivity t4}
"@
$old=@(ConvertFrom-TaskDump -Text $oldDump)
if($old.Count -ne 1 -or $old[0].Affinity -ne 'com.example.app' -or ($old[0].Activities|ForEach-Object{$_.ShortName+'|'+$_.Resumed}) -join ',' -ne 'DetailActivity|True,MainActivity|False'){throw 'Android 9 task stacks regressed.'}
if(@(ConvertFrom-TaskDump -Text '').Count -ne 0){throw 'No dump must give no task stacks.'}

# Gradle: daemons, wrapper, worker and Kotlin daemon are stopped; Android Studio and other Java programs are not.
$processes=@(
 [pscustomobject]@{ProcessId=1;Name='java.exe';CommandLine='java -cp C:\u\.gradle\wrapper\dists\gradle-8.7-bin\x\gradle-8.7\lib\gradle-launcher-8.7.jar org.gradle.launcher.daemon.bootstrap.GradleDaemon 8.7'},
 [pscustomobject]@{ProcessId=2;Name='java.exe';CommandLine='java -cp kotlin-compiler-embeddable-1.9.24.jar org.jetbrains.kotlin.daemon.KotlinCompileDaemon --daemon-runFilesPath x'},
 [pscustomobject]@{ProcessId=3;Name='java.exe';CommandLine='java -classpath gradle\wrapper\gradle-wrapper.jar org.gradle.wrapper.GradleWrapperMain assembleDebug'},
 [pscustomobject]@{ProcessId=4;Name='java.exe';CommandLine='java worker.org.gradle.process.internal.worker.GradleWorkerMain'},
 [pscustomobject]@{ProcessId=5;Name='studio64.exe';CommandLine='studio64.exe'},
 [pscustomobject]@{ProcessId=6;Name='java.exe';CommandLine='java -jar example-server.jar'},
 [pscustomobject]@{ProcessId=7;Name='javaw.exe';CommandLine=$null},
 [pscustomobject]@{ProcessId=8;Name='java.exe';CommandLine='java org.gradle.launcher.daemon.bootstrap.GradleDaemon 8.2'}
)
$gradle=@(Select-GradleProcesses -Processes $processes -ExcludeIds @(8))
if(($gradle|ForEach-Object{[string]$_.ProcessId+'|'+$_.Kind+'|'+$_.Version}) -join ';' -ne '1|Daemon|8.7;2|Kotlin|1.9.24;3|Wrapper|;4|Worker|'){throw 'Gradle process selection regressed.'}

# A daemon started by an Android Studio that runs as administrator shows no command line; the log file it made as it
# started names it. What it started goes too (at any depth), but not adb or the console host, not a process older
# than its parent (an ended parent's ID), and not Studio's other Java processes or one whose log is days older.
$t0=Get-Date '2026-11-30 09:08:00'
function P([int]$id,[int]$parent,[string]$name,[datetime]$created){[pscustomobject]@{ProcessId=$id;ParentProcessId=$parent;Name=$name;CommandLine=$null;CreationDate=$created}}
$processes=@((P 10 1 'studio64.exe' $t0.AddMinutes(-20)),(P 11 10 'java.exe' $t0),(P 12 11 'java.exe' $t0.AddSeconds(30)),(P 13 11 'aapt2.exe' $t0.AddSeconds(40)),(P 14 13 'aapt2.exe' $t0.AddSeconds(41)),
 (P 15 11 'adb.exe' $t0.AddSeconds(50)),(P 16 11 'conhost.exe' $t0),(P 17 10 'java.exe' $t0),(P 18 10 'java.exe' $t0),(P 19 11 'java.exe' $t0.AddMinutes(-30)))
$logs=@([pscustomobject]@{ProcessId=11;Version='9.3.1';Created=$t0.AddSeconds(4)},[pscustomobject]@{ProcessId=18;Version='9.3.1';Created=$t0.AddDays(-3)})
$gradle=@(Select-GradleProcesses -Processes $processes -ExcludeIds @($PID) -DaemonLogs $logs)
if(($gradle|ForEach-Object{[string]$_.ProcessId+'|'+$_.Kind+'|'+$_.Version+'|'+$_.Name}) -join ';' -ne '11|Daemon|9.3.1|java.exe;12|Child||java.exe;13|Child||aapt2.exe;14|Child||aapt2.exe'){throw 'Gradle daemons without a readable command line are not picked right: '+(($gradle|ForEach-Object{$_.ProcessId}) -join ',')}
if(@(Select-GradleProcesses -Processes $processes).Count -ne 0){throw 'Without daemon logs no unreadable process may be picked.'}
$gradleHome=Join-Path ([IO.Path]::GetTempPath()) ('gradle-home-'+[guid]::NewGuid().ToString('N'))
try{
 New-Item -ItemType Directory -Path (Join-Path $gradleHome 'daemon\9.3.1') -Force|Out-Null
 foreach($n in 'daemon-38996.out.log','daemon-1.log','registry.bin'){Set-Content -LiteralPath (Join-Path $gradleHome ('daemon\9.3.1\'+$n)) -Value 'x'}
 $found=@(Get-GradleDaemonLogs -GradleHomes @($gradleHome,$gradleHome,(Join-Path $gradleHome 'missing')))
 if($found[0].GradleHome -ne $gradleHome){throw 'A daemon log must name its Gradle home.'}
 $own=@(Select-GradleProcesses -Processes @([pscustomobject]@{ProcessId=38996;Name='java.exe';CommandLine=$null}) -DaemonLogs $found)
 if($own.Count -ne 1 -or $own[0].GradleHome -ne $gradleHome -or $own[0].Version -ne '9.3.1'){throw 'A daemon known by its log must keep its Gradle home.'}
 foreach($v in '9.3.1','9.3'){New-Item -ItemType Directory -Path (Join-Path $gradleHome "wrapper\dists\gradle-$v-bin\abc\gradle-$v\bin") -Force|Out-Null;Set-Content -LiteralPath (Join-Path $gradleHome "wrapper\dists\gradle-$v-bin\abc\gradle-$v\bin\gradle.bat") -Value 'x'}
 if((Find-GradleLauncher -GradleHome $gradleHome -Version '9.3') -ne (Join-Path $gradleHome 'wrapper\dists\gradle-9.3-bin\abc\gradle-9.3\bin\gradle.bat')){throw 'gradle.bat of the same version was not found.'}
 foreach($none in '8.0','','*','9.3.1*'){if((Find-GradleLauncher -GradleHome $gradleHome -Version $none) -ne ''){throw "No gradle.bat expected for version '$none'"}}
 if($found.Count -ne 1 -or $found[0].ProcessId -ne 38996 -or $found[0].Version -ne '9.3.1' -or $found[0].Created -isnot [datetime]){throw 'Gradle daemon logs are not read right.'}
}finally{Remove-Item -LiteralPath $gradleHome -Recurse -Force -ErrorAction SilentlyContinue}

# Paths typed by the user.
foreach($good in '/sdcard/Android/data/com.enplus.caro_sdk/files/BLEBluetoothLog','/sdcard/My Logs'){if(-not (Test-RemoteLogPath -Path $good)){throw "Phone path refused: $good"}}
foreach($bad in '','/','sdcard/x',"/sdcard/x'; rm -rf /sdcard",'/sdcard/$(id)','/sdcard/a;b','/sdcard/a|b','/sdcard/a\b','/sdcard/*'){if(Test-RemoteLogPath -Path $bad){throw "Unsafe phone path accepted: $bad"}}
foreach($good in 'E:\BLELogs','C:\','\\server\share\logs'){if(-not (Test-LocalExportPath -Path $good)){throw "Export path refused: $good"}}
foreach($bad in '','BLELogs','E:','E:BLELogs','E:\a*b','/tmp'){if(Test-LocalExportPath -Path $bad){throw "Bad export path accepted: $bad"}}
if((Get-DeviceFolderName -Model 'Mi 10' -Serial 'a1b2c3d4') -ne 'Mi_10_a1b2c3d4' -or (Get-DeviceFolderName -Model '' -Serial '192.168.1.5:5555') -ne '192_168_1_5_5555'){throw 'Per-phone export folder naming regressed.'}

# Process arguments keep spaces and quotes intact.
$joined=ConvertTo-ProcessArgumentString -Arguments @('-s','a1b2c3d4','shell',"ls -d '/sdcard/My Logs'",'E:\Logs\','say "hi"','')
if($joined -ne "-s a1b2c3d4 shell `"ls -d '/sdcard/My Logs'`" E:\Logs\ `"say \`"hi\`"`" `"`""){throw "Process argument quoting regressed: $joined"}
if((ConvertTo-ProcessArgumentString -Arguments @('C:\My Logs\')) -ne '"C:\My Logs\\"'){throw 'Trailing backslash quoting regressed.'}

# Log files on the phone, newest first, named relative to the log folder.
$stat=@"
2689 1794552622 /sdcard/logs/20261113/ble_info_261113_14_1.log
273064 1794879015 /sdcard/logs/20261117/ble_info_261117_09_1.log
not a stat line
1391 1794553268 /sdcard/logs/20261113/ble_info_261113_15_1.log
"@
$files=@(ConvertFrom-RemoteFileStat -Text $stat -Root '/sdcard/logs/')
if(($files|ForEach-Object Name) -join ',' -ne '20261117/ble_info_261117_09_1.log,20261113/ble_info_261113_15_1.log,20261113/ble_info_261113_14_1.log' -or $files[0].Size -ne 273064){throw 'Phone log listing regressed.'}
if(($files|ForEach-Object Leaf) -join ',' -ne 'ble_info_261117_09_1.log,ble_info_261113_15_1.log,ble_info_261113_14_1.log'){throw 'Phone log file names regressed.'}

# Log tags of different widths are padded so the boxes after them start in the same column.
$raw=@(
 ('[2026-11-16 16:40:57.897] [CONNECT] '+[char]0x250C+'----'),
 ('[2026-11-16 16:40:57.897] [DISCONNECT] '+[char]0x2502+'Thread: main'),
 '[2026-11-17 09:01:40.806]  [android_13_V1.0.0]',
 'Manufacturer:Xiaomi Brand:Xiaomi'
)
$aligned=@(Format-LogLines -Lines $raw)
if($aligned[0] -ne ('[2026-11-16 16:40:57.897] [CONNECT]    '+[char]0x250C+'----') -or $aligned[1] -ne ('[2026-11-16 16:40:57.897] [DISCONNECT] '+[char]0x2502+'Thread: main')){throw "Log tag alignment regressed: $($aligned[0]) | $($aligned[1])"}
if($aligned[0].IndexOf([char]0x250C) -ne $aligned[1].IndexOf([char]0x2502)){throw 'Aligned log boxes do not start in the same column.'}
if($aligned[2] -ne $raw[2] -or $aligned[3] -ne $raw[3]){throw 'Lines without a tag must stay unchanged.'}
if((@(Format-LogLines -Lines @('plain','text')) -join '|') -ne 'plain|text'){throw 'Logs without tags must stay unchanged.'}
if((Format-ByteSize -Bytes 512) -ne '512 B' -or (Format-ByteSize -Bytes 1500) -notmatch '^2 KB$' -or (Format-ByteSize -Bytes 5242088) -notmatch '^5[.,]0 MB$'){throw 'File size formatting regressed.'}

# Browsing phone folders: paths, parents and a folder listing (folders first, newest first).
if((ConvertTo-RemotePath -Path ' /sdcard//Download/ ') -ne '/sdcard/Download' -or (ConvertTo-RemotePath -Path '/') -ne '/'){throw 'Phone path cleaning regressed.'}
if((Get-RemoteParentPath -Path '/sdcard/Download') -ne '/sdcard' -or (Get-RemoteParentPath -Path '/sdcard') -ne '/' -or $null -ne (Get-RemoteParentPath -Path '/')){throw 'Phone parent folder regressed.'}
if((Join-RemotePath -Directory '/' -Name 'sdcard') -ne '/sdcard' -or (Join-RemotePath -Directory '/sdcard/' -Name 'a.log') -ne '/sdcard/a.log'){throw 'Phone path joining regressed.'}
if(-not (Test-RemoteBrowsePath -Path '/') -or (Test-RemoteBrowsePath -Path "/x'y") -or (Test-RemoteBrowsePath -Path 'sdcard')){throw 'Browse path check regressed.'}
$listing=@"
directory|3452|1794223900|./20261109
regular file|5266|1794500000|./notes.txt
directory|3452|1794312167|./20261110
regular file|10|1794600000|./ble_info.log
bad line
directory|3452|1689590474|./My Music
"@
$entries=@(ConvertFrom-RemoteDirListing -Text $listing -Directory '/sdcard/logs')
if(($entries|ForEach-Object{$_.Name+'|'+$_.IsDirectory}) -join ';' -ne '20261110|True;20261109|True;My Music|True;ble_info.log|False;notes.txt|False'){throw 'Phone folder listing regressed.'}
if($entries[2].Path -ne '/sdcard/logs/My Music' -or $entries[3].Size -ne 10){throw 'Phone folder entry details regressed.'}
if(-not (Test-TextContent -Bytes ([Text.Encoding]::UTF8.GetBytes('[INFO] ok'))) -or (Test-TextContent -Bytes ([byte[]](0x89,0x50,0x4E,0x47,0,0)))){throw 'Text file detection regressed.'}

# Long screenshot: screens of a scrolling page with a fixed header and bottom bar are found and joined back
# into the whole page. The page has blank gaps, which must not confuse the matching, and like Samsung lists
# each screen draws a corner effect over the last rows above the bottom bar, which must not end up in the joins.
Add-Type -AssemblyName System.Drawing
$random=New-Object Random 7
$page=New-Object System.Drawing.Bitmap(120,700)
for($y=0;$y -lt 700;$y++){
 $blank=($y % 90) -lt 14
 for($x=0;$x -lt 120;$x++){
  $color=if($blank){[System.Drawing.Color]::White}else{[System.Drawing.Color]::FromArgb($random.Next(256),$random.Next(256),$random.Next(256))}
  $page.SetPixel($x,$y,$color)
 }
}
$screenHeight=260;$header=30;$footer=24;$view=$screenHeight-$header-$footer
$scrolls=@(0,120,250,371,494)
$frames=foreach($top in $scrolls){
 $frame=New-Object System.Drawing.Bitmap(120,$screenHeight)
 $g=[System.Drawing.Graphics]::FromImage($frame)
 $g.Clear([System.Drawing.Color]::FromArgb(37,99,235))
 $g.FillRectangle([System.Drawing.Brushes]::DimGray,0,$screenHeight-$footer,120,$footer)
 $g.DrawImage($page,[System.Drawing.Rectangle]::new(0,$header,120,$view),[System.Drawing.Rectangle]::new(0,$top,120,$view),[System.Drawing.GraphicsUnit]::Pixel)
 $g.FillRectangle([System.Drawing.Brushes]::Gainsboro,0,$screenHeight-$footer-8,10,8)
 $g.Dispose();$frame
}
$rowHashes=@($frames|ForEach-Object{,(Get-ImageRowHashes -Bitmap $_)})
$static=Get-StaticBottomRows -RowHashes $rowHashes
if($static -ne $footer){throw "Fixed bottom bar height: expected $footer, got $static."}
$offsets=@(0);$joins=@(0)
for($i=1;$i -lt $frames.Count;$i++){
 $offsets+=Find-ScrollOffset -Previous $rowHashes[$i-1] -Next $rowHashes[$i] -ContentBottom ($screenHeight-$static)
 $joins+=Get-JoinRow -Previous $rowHashes[$i-1] -Next $rowHashes[$i] -Offset $offsets[$i] -ContentBottom ($screenHeight-$static)
}
if(($offsets -join ',') -ne '0,120,130,121,123'){throw "Scroll offsets regressed: $($offsets -join ',')"}
if(@($joins|Select-Object -Skip 1|Where-Object{$_ -ne ($screenHeight-$footer-8)}).Count){throw "Joins must sit just above the corner effect: $($joins -join ',')"}
if((Find-ScrollOffset -Previous $rowHashes[4] -Next $rowHashes[4] -ContentBottom ($screenHeight-$static)) -ne 0){throw 'An unmoved screen must report no scroll.'}
$joined=Join-ScrollFrames -Frames $frames -Offsets $offsets -JoinRows $joins
try{
 if($joined.Height -ne ($header+494+$view+$footer)){throw "Joined height regressed: $($joined.Height)"}
 $joinedRows=Get-ImageRowHashes -Bitmap $joined
 $pageRows=Get-ImageRowHashes -Bitmap $page
 # The whole page is there without any corner effect, except on the last screen, which really ends there.
 for($y=0;$y -lt 494+$view-8;$y++){if($joinedRows[$header+$y] -ne $pageRows[$y]){throw "Joined page differs from the original at row $y."}}
 for($k=1;$k -le $footer+8;$k++){if($joinedRows[$joined.Height-$k] -ne $rowHashes[4][$screenHeight-$k]){throw 'The last screen must close the joined image.'}}
}finally{$joined.Dispose();$page.Dispose();foreach($frame in $frames){$frame.Dispose()}}

# Windows that forbid screen capture: the security keyboard on screen counts; a hidden secure window does not.
$windowDump=@"
  Window #9 Window{c1dbf6f u0 InputMethod}:
      fl=NOT_FOCUSABLE LAYOUT_IN_SCREEN SECURE SPLIT_TOUCH HARDWARE_ACCELERATED
      Extra fl=0x0
    mForceSeamlesslyRotate=false seamlesslyRotate: pending=null    isOnScreen=true
  Window #10 Window{979f3c0 u0 com.example.shop/com.example.shop.ui.SignUpPwdActivity}:
      fl=LAYOUT_IN_SCREEN LAYOUT_INSET_DECOR SPLIT_TOUCH HARDWARE_ACCELERATED
    mForceSeamlesslyRotate=false seamlesslyRotate: pending=null    isOnScreen=true
  Window #11 Window{a1 u0 com.example.bank/com.example.bank.PinActivity}:
      fl=SECURE LAYOUT_IN_SCREEN
    mForceSeamlesslyRotate=false seamlesslyRotate: pending=null    isOnScreen=false
"@
if((@(Find-SecureWindows -Text $windowDump) -join ',') -ne 'InputMethod'){throw 'Secure window detection regressed.'}
if(@(Find-SecureWindows -Text '').Count -ne 0){throw 'No dump must give no secure windows.'}

# APK install: APK details from aapt, the version on the phone, the command, and adb's answer in plain terms.
$badging=@"
package: name='com.example.shop' versionCode='11' versionName='1.0.0' platformBuildVersionName='16'
sdkVersion:'24'
targetSdkVersion:'36'
application-label:'Example Shop'
application-debuggable
testOnly='-1'
"@
$apkInfo=ConvertFrom-ApkBadging -Text $badging
if($apkInfo.Package -ne 'com.example.shop' -or $apkInfo.VersionCode -ne '11' -or $apkInfo.VersionName -ne '1.0.0' -or $apkInfo.Label -ne 'Example Shop' -or $apkInfo.MinSdk -ne '24' -or -not $apkInfo.Debuggable -or -not $apkInfo.TestOnly){throw 'APK details from aapt regressed.'}
$installedApp=ConvertFrom-InstalledPackage -Text "    versionCode=12 minSdk=24 targetSdk=36`n    versionName=1.0.1`n    versionCode=10 minSdk=24"
if($installedApp.VersionCode -ne '12' -or $installedApp.VersionName -ne '1.0.1' -or $null -ne (ConvertFrom-InstalledPackage -Text '')){throw 'Installed version parsing regressed.'}
if(((Get-InstallArguments -Flags 'dr' -ApkPath 'E:\My Apps\a.apk') -join '|') -ne 'install|-r|-d|E:\My Apps\a.apk' -or ((Get-InstallArguments -Flags '' -ApkPath 'a.apk') -join '|') -ne 'install|a.apk'){throw 'Install arguments regressed.'}
$cases=@(
 @("Performing Streamed Install`nSuccess",0,$true,''),
 @("Performing Streamed Install`nadb: failed to install E:\a.apk: Failure [INSTALL_FAILED_VERSION_DOWNGRADE: Downgrade detected: Update version code 11 is older than current 12]",1,$false,'INSTALL_FAILED_VERSION_DOWNGRADE'),
 @("adb: failed to install a.apk: Failure [INSTALL_FAILED_USER_RESTRICTED: Install canceled by user]",1,$false,'INSTALL_FAILED_USER_RESTRICTED'),
 @("adb: failed to install a.apk: Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE: Existing package com.example.shop signatures do not match newer version; ignoring!]",1,$false,'INSTALL_FAILED_UPDATE_INCOMPATIBLE'),
 @("adb.exe: device 'ce59467' not found",1,$false,'DEVICE'),
 @("adb: failed to stat E:\gone.apk: No such file or directory",1,$false,'NO_FILE'),
 @("adb: failed to install a.apk: Failure [-99]",1,$false,'UNKNOWN')
)
foreach($case in $cases){
 $answer=ConvertFrom-InstallOutput -Text $case[0] -ExitCode $case[1]
 if($answer.Success -ne $case[2] -or $answer.Code -ne $case[3]){throw "Install result parsing regressed for: $($case[0])"}
}
if((ConvertFrom-InstallOutput -Text $cases[1][0] -ExitCode 1).Message -notlike 'adb: failed to install*Downgrade detected*'){throw 'The English install message must be kept as adb printed it.'}
# Clearing the data: the old version is uninstalled first, so -r is dropped and -r / -d are not asked for.
if(((Get-InstallArguments -Flags 'rct' -ApkPath 'a.apk') -join '|') -ne 'install|-t|a.apk'){throw 'Clear-data install must not keep the data with -r.'}
if(((Get-InstallWarnings -Apk ([pscustomobject]@{TestOnly=$true;VersionCode='1'}) -Installed ([pscustomobject]@{VersionCode='5'}) -Flags 'c') -join '') -ne 't'){throw 'Clear-data install warnings regressed.'}
$removals=@(
 @("Success",0,'Removed',''),
 @("Failure [not installed for 0]",1,'NotInstalled',''),
 @("Failure [DELETE_FAILED_INTERNAL_ERROR]",1,'Failed','DELETE_FAILED_INTERNAL_ERROR'),
 @("Failure [DELETE_FAILED_DEVICE_POLICY_MANAGER]",1,'Failed','DELETE_FAILED_DEVICE_POLICY_MANAGER'),
 @("adb.exe: device 'x' not found",1,'Failed','DEVICE')
)
foreach($case in $removals){
 $removed=ConvertFrom-UninstallOutput -Text $case[0] -ExitCode $case[1]
 if($removed.Result -ne $case[2] -or $removed.Code -ne $case[3]){throw "Uninstall result parsing regressed for: $($case[0])"}
}
if(-not (Test-ApkTestOnly -Text "E: application (line=17)`n  A: android:testOnly(0x01010272)=(type 0x12)0xffffffff") -or (Test-ApkTestOnly -Text "A: android:testOnly(0x01010272)=(type 0x12)0x0")){throw 'testOnly detection regressed.'}
$apk=[pscustomobject]@{TestOnly=$true;VersionCode='11'};$phone=[pscustomobject]@{VersionCode='12';VersionName='1.0.1'}
if(((Get-InstallWarnings -Apk $apk -Installed $phone -Flags '') -join '') -ne 'trd' -or @(Get-InstallWarnings -Apk $apk -Installed $phone -Flags 'rtd').Count -ne 0 -or @(Get-InstallWarnings -Apk ([pscustomobject]@{TestOnly=$false;VersionCode='12'}) -Installed $null -Flags '').Count -ne 0){throw 'Install warnings regressed.'}
$texts=[IO.File]::ReadAllText((Join-Path $root 'dev-tools\text.json'),[Text.Encoding]::UTF8)|ConvertFrom-Json
foreach($key in 'ApkWarnT','ApkWarnR','ApkWarnD'){if($null -eq $texts.PSObject.Properties[$key]){throw "Missing text $key"}}
foreach($code in 'DEVICE','NO_FILE','TIMEOUT','INSTALL_FAILED_VERSION_DOWNGRADE','INSTALL_FAILED_TEST_ONLY','INSTALL_FAILED_ALREADY_EXISTS'){
 $entry=$texts.ApkErrors.PSObject.Properties[$code]
 if($null -eq $entry -or @($entry.Value).Count -ne 2){throw "Missing plain explanation for install error $code"}
}
foreach($key in 'ApkFlagR','ApkFlagC','ApkFlagT','ApkFlagD'){if($null -eq $texts.PSObject.Properties[$key]){throw "Missing text $key"}}
foreach($code in 'DELETE_FAILED_INTERNAL_ERROR','DEVICE','TIMEOUT'){if(@($texts.UninstallErrors.PSObject.Properties[$code].Value).Count -ne 2){throw "Missing plain explanation for uninstall error $code"}}

# AP logs from an app's private folder: package names, relative listings, and safe local names.
foreach($good in 'energy.octopus.installer','com.example.app_debug'){if(-not (Test-AndroidPackageName -Name $good)){throw "Package name refused: $good"}}
foreach($bad in '','octopus','com.example;rm -rf','com..example','1com.example','com.example app'){if(Test-AndroidPackageName -Name $bad){throw "Bad package name accepted: $bad"}}
$apStat=@"
321700 1794880000 cache/charger_logs/SN10000000000001/SN10000000000001_20261117.zip
1024 1794870000 cache/charger_logs/SN10000000000001/log.txt.download
2048 1794860000 cache/charger_logs/unknown_EV-AP/a b.log
"@
$apFiles=@(ConvertFrom-RemoteFileStat -Text $apStat -Root 'cache/charger_logs' | Where-Object { -not $_.Name.EndsWith('.download') })
if(($apFiles|ForEach-Object{$_.Name+'|'+$_.Size}) -join ';' -ne 'SN10000000000001/SN10000000000001_20261117.zip|321700;unknown_EV-AP/a b.log|2048' -or $apFiles[0].Path -ne 'cache/charger_logs/SN10000000000001/SN10000000000001_20261117.zip'){throw 'AP log listing regressed.'}
if((ConvertTo-LocalRelativePath -Name 'SN1/a:b?.zip') -ne 'SN1\a_b_.zip' -or (ConvertTo-LocalRelativePath -Name '../x/./y.log.') -ne 'x\y.log'){throw 'Local names for AP logs regressed.'}

# Filtering log lines ignores case and keeps order.
$filtered=@(Select-LogLines -Lines @('Connect ok','scan','CONNECT lost') -Filter 'connect')
if(($filtered -join '|') -ne 'Connect ok|CONNECT lost' -or @(Select-LogLines -Lines @('a','b') -Filter '').Count -ne 2){throw 'Log line filtering regressed.'}

# Settings: saved values come back; missing or broken files fall back to the defaults.
$temp=Join-Path ([IO.Path]::GetTempPath()) ('dev-tools-test-'+[guid]::NewGuid().ToString('N'))
try{
 $file=Join-Path $temp 'dev-tools.json'
 $defaults=Read-DevToolsSettings -Path $file
 if($defaults.RemoteLogPath -ne '/sdcard/Android/data/com.enplus.caro_sdk/files/BLEBluetoothLog' -or -not $defaults.ExportPath){throw 'Default dev tool settings regressed.'}
 if($defaults.SaveFolder -ne ''){throw 'The save folder must start empty.'}
 # Screenshots: no files unless that was chosen, then on the desktop or in the chosen folder.
 if($defaults.ScreenshotSave -isnot [bool] -or $defaults.ScreenshotSave -or $defaults.ScreenshotFolder -ne '' -or (Get-ScreenshotFolder -Settings $defaults) -ne [Environment]::GetFolderPath('Desktop')){throw 'Screenshots must not be saved by default.'}
 Save-DevToolsSettings -Path $file -Settings ([pscustomobject]@{RemoteLogPath='/sdcard/x';ExportPath='D:\Logs';Serial='';ScreenshotSave=$true;ScreenshotFolder='D:\Pictures\phone'})
 $shots=Read-DevToolsSettings -Path $file
 if(-not $shots.ScreenshotSave -or (Get-ScreenshotFolder -Settings $shots) -ne 'D:\Pictures\phone'){throw 'The screenshot settings did not round-trip.'}
 $shots.ScreenshotSave=$false;Save-DevToolsSettings -Path $file -Settings $shots;$shots=Read-DevToolsSettings -Path $file
 if($shots.ScreenshotSave -or $shots.ScreenshotFolder -ne 'D:\Pictures\phone'){throw 'The screenshot folder must be remembered while nothing is saved.'}
 foreach($text in '{"ScreenshotSave":"yes"}','{"ScreenshotSave":1}','{"Serial":"x"}'){[IO.File]::WriteAllText($file,$text);if((Read-DevToolsSettings -Path $file).ScreenshotSave){throw "Settings without a clear choice must not save screenshots: $text"}}
 if($defaults.ApLogPackage -ne 'energy.octopus.installer'){throw 'Default AP log app regressed.'}
 if($defaults.InstallFlags -ne 'r' -or $defaults.ApkFolder -ne ''){throw 'Default install options regressed.'}
 if($defaults.InstallerEnv -ne 'dev' -or $defaults.InstallerEmail -ne '' -or $defaults.InstallerPassword -ne ''){throw 'The account tool must start on dev with no saved account.'}
 Save-DevToolsSettings -Path $file -Settings ([pscustomobject]@{RemoteLogPath='/sdcard/x';ExportPath='D:\Logs';Serial='';InstallerEnv='pre';InstallerEmail='tester@example.com';InstallerPassword='c2VjcmV0'})
 $account=Read-DevToolsSettings -Path $file
 if($account.InstallerEnv -ne 'pre' -or $account.InstallerEmail -ne 'tester@example.com' -or $account.InstallerPassword -ne 'c2VjcmV0'){throw 'Account settings did not round-trip.'}
 [IO.File]::WriteAllText($file,'{"InstallerEnv":"prod"}')
 if((Read-DevToolsSettings -Path $file).InstallerEnv -ne 'dev'){throw 'An unknown server must fall back to dev.'}
 Save-DevToolsSettings -Path $file -Settings ([pscustomobject]@{RemoteLogPath='/sdcard/x';ExportPath='D:\Logs';Serial='';InstallFlags='rctd';ApkFolder='E:\apks'})
 $flagsLoaded=Read-DevToolsSettings -Path $file
 if($flagsLoaded.InstallFlags -ne 'rctd' -or $flagsLoaded.ApkFolder -ne 'E:\apks'){throw 'Install options did not round-trip.'}
 [IO.File]::WriteAllText($file,'{"InstallFlags":"rx; rm"}')
 if((Read-DevToolsSettings -Path $file).InstallFlags -ne 'r'){throw 'Invalid install options must fall back to the default.'}
 Save-DevToolsSettings -Path $file -Settings ([pscustomobject]@{RemoteLogPath='/sdcard/x';ExportPath='D:\Logs';Serial='a1b2c3d4';SaveFolder='D:\Saved logs';ApLogPackage='com.example.debug'})
 $loaded=Read-DevToolsSettings -Path $file
 if($loaded.RemoteLogPath -ne '/sdcard/x' -or $loaded.ExportPath -ne 'D:\Logs' -or $loaded.Serial -ne 'a1b2c3d4' -or $loaded.SaveFolder -ne 'D:\Saved logs' -or $loaded.ApLogPackage -ne 'com.example.debug'){throw 'Dev tool settings did not round-trip.'}
 # Settings written before the save folder existed still load.
 Save-DevToolsSettings -Path $file -Settings ([pscustomobject]@{RemoteLogPath='/sdcard/x';ExportPath='D:\Logs';Serial=''})
 if((Read-DevToolsSettings -Path $file).SaveFolder -ne ''){throw 'Older settings without a save folder regressed.'}
 Set-Content -LiteralPath $file -Value '{broken' -Encoding ASCII
 if((Read-DevToolsSettings -Path $file).RemoteLogPath -ne $defaults.RemoteLogPath){throw 'Broken settings must fall back to defaults.'}
 # Projects: Octopus keeps the original values, evchargo has its own log folder and app; the choice is remembered.
 if((Get-DevProjectKey -Settings $defaults) -ne 'octopus' -or (Get-DevProjectValue -Settings $defaults -Name 'RemoteLogPath') -ne $defaults.RemoteLogPath){throw 'Octopus must stay the default project with the original log folder.'}
 if((Get-DevProjectValue -Settings $defaults -Name 'RemoteLogPath' -Project 'evchargo') -ne '/sdcard/Android/data/cn.enplus.chargein/files/BLEBluetoothLog' -or (Get-DevProjectValue -Settings $defaults -Name 'ApLogPackage' -Project 'evchargo') -ne 'cn.enplus.chargein'){throw 'Default evchargo log folder or app regressed.'}
 $projects=Read-DevToolsSettings -Path (Join-Path $temp 'none.json')
 $projects.BleProject='evchargo'
 Set-DevProjectValue -Settings $projects -Name 'RemoteLogPath' -Value '/sdcard/ev'
 if($projects.RemoteLogPath -ne $defaults.RemoteLogPath -or $projects.EvchargoRemoteLogPath -ne '/sdcard/ev'){throw 'A project value must go to the current project only.'}
 Save-DevToolsSettings -Path $file -Settings $projects
 $projectsLoaded=Read-DevToolsSettings -Path $file
 if($projectsLoaded.BleProject -ne 'evchargo' -or (Get-DevProjectValue -Settings $projectsLoaded -Name 'RemoteLogPath') -ne '/sdcard/ev' -or (Get-DevProjectValue -Settings $projectsLoaded -Name 'RemoteLogPath' -Project 'octopus') -ne $defaults.RemoteLogPath){throw 'Project settings did not round-trip.'}
 [IO.File]::WriteAllText($file,'{"BleProject":"other"}')
 if((Read-DevToolsSettings -Path $file).BleProject -ne 'octopus'){throw 'An unknown project must fall back to Octopus.'}
}finally{Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue}

# Installer account: the app's encryption, the server's replies, the token in the phone's log, the saved password.
$hosts=Get-InstallerApiHosts
if((@($hosts.Keys) -join ',') -ne 'dev,pre' -or @($hosts.Values | Where-Object { $_ -notmatch '^https://[^/]+/.+/$' }).Count){throw 'Installer servers regressed.'}
Initialize-InstallerEcc
$hex={param([byte[]]$Bytes) ($Bytes|ForEach-Object{$_.ToString('x2')}) -join ''}
$zeroKey=New-Object byte[] 32;$zeroIv=New-Object byte[] 12
# AES-256-GCM test cases 13 and 14 from the GCM specification.
if((& $hex ([InstallerEcc]::GcmEncrypt($zeroKey,$zeroIv,(New-Object byte[] 0),(New-Object byte[] 0)))) -ne '530f8afbc74536b9a963b4f1c4cb738b'){throw 'AES-GCM test case 13 regressed.'}
if((& $hex ([InstallerEcc]::GcmEncrypt($zeroKey,$zeroIv,(New-Object byte[] 16),(New-Object byte[] 0)))) -ne 'cea7403d4d606b6e074ec5d3baf39d18d0d1c8a799996bf0265b98b5d48ab919'){throw 'AES-GCM test case 14 regressed.'}
$point=Get-InstallerServerPoint
if($point.Length -ne 65 -or $point[0] -ne 4){throw 'The server key must be an uncompressed P-256 point.'}
# A round trip with a test server key: the server side derives the same key and reads the email back.
$serverKey=New-Object System.Security.Cryptography.ECDiffieHellmanCng(256)
try{
 $serverKey.KeyDerivationFunction=[System.Security.Cryptography.ECDiffieHellmanKeyDerivationFunction]::Hmac
 $serverKey.HashAlgorithm=[System.Security.Cryptography.CngAlgorithm]::Sha256
 $serverKey.HmacKey=New-Object byte[] 32
 $blob=$serverKey.PublicKey.ToByteArray()
 $testPoint=New-Object byte[] 65;$testPoint[0]=4;[Array]::Copy($blob,8,$testPoint,1,64)
 $sealed=[Convert]::FromBase64String((ConvertTo-InstallerCipherText -Text 'tester@example.com' -ServerPoint $testPoint))
 if($sealed.Length -ne 65+12+18+16 -or $sealed[0] -ne 4){throw 'An encrypted field has the wrong layout.'}
 $eph=[byte[]]$sealed[0..64];$iv=[byte[]]$sealed[65..76];$body=[byte[]]$sealed[77..($sealed.Length-1)]
 $ephBlob=New-Object byte[] 72;[BitConverter]::GetBytes(0x314B4345).CopyTo($ephBlob,0);[BitConverter]::GetBytes(32).CopyTo($ephBlob,4);[Array]::Copy($eph,1,$ephBlob,8,64)
 $ephKey=[System.Security.Cryptography.ECDiffieHellmanCngPublicKey]::FromByteArray($ephBlob,[System.Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)
 $prk=$serverKey.DeriveKeyMaterial($ephKey)
 $hmac=[System.Security.Cryptography.HMACSHA256]::new($prk)
 $key=$hmac.ComputeHash([byte[]]($eph+[byte]1));$hmac.Dispose()
 $cipher=[byte[]]$body[0..($body.Length-17)]
 $opened=[InstallerEcc]::GcmEncrypt($key,$iv,$cipher,$eph)
 $plain=[byte[]]$opened[0..($cipher.Length-1)]
 if([Text.Encoding]::UTF8.GetString($plain) -ne 'tester@example.com'){throw 'The server side could not decrypt the field.'}
 if((& $hex ([InstallerEcc]::GcmEncrypt($key,$iv,$plain,$eph))) -ne (& $hex $body)){throw 'The authentication tag does not match.'}
}finally{$serverKey.Dispose()}
if((ConvertTo-InstallerCipherText -Text 'same') -eq (ConvertTo-InstallerCipherText -Text 'same')){throw 'Each encryption must use a fresh key and IV.'}

$ok=ConvertFrom-InstallerResponse -Text '{"code":2000,"message":"success","data":{"token":"tok-123","userId":42}}'
if(-not $ok.Ok -or $ok.Token -ne 'tok-123' -or $ok.UserId -ne '42' -or $ok.Message -ne 'success'){throw 'Sign-in reply parsing regressed.'}
$bad=ConvertFrom-InstallerResponse -Text '{"code":4001,"msg":"Incorrect password","data":null}'
if($bad.Ok -or $bad.Code -ne '4001' -or $bad.Message -ne 'Incorrect password' -or $bad.Token){throw 'Failed reply parsing regressed.'}
$gateway=ConvertFrom-InstallerResponse -Text '<html>Bad Gateway</html>' -StatusCode 502
if($gateway.Ok -or $gateway.Code -ne 'HTTP 502' -or $gateway.Raw -ne '<html>Bad Gateway</html>'){throw 'A reply that is not JSON must keep the HTTP status.'}
if((ConvertFrom-InstallerResponse -Text '{"code":2000}' -StatusCode 500).Ok){throw 'An HTTP error is never a success.'}

$logcat=@"
11-19 10:00:01.100  1234  5678 I HttpLog : HttpLog-Response-1a2b {"code":2000,"data":{"token":"old-token","userId":11}}
11-19 10:00:02.000  1234  5678 I Other   : unrelated "token":"not-http"
11-19 10:05:01.100  1234  5678 I HttpLog : HttpLog-Response-3c4d {"code":2000,"data":{"token":"tok-new","userId":42,
11-19 10:05:01.101  1234  5678 I HttpLog : HttpLog-Response-3c4d "email":"tester@example.com"}}
11-19 10:05:01.102  1234  5678 I HttpLog : HttpLog-Response-3c4de {"userId":99,"email":"other@example.com"}
"@
$found=ConvertFrom-InstallerLogcat -Text $logcat
if($null -eq $found -or $found.Token -ne 'tok-new' -or $found.UserId -ne '42' -or $found.Email -ne 'tester@example.com'){throw 'Token from the phone log regressed.'}
if($null -ne (ConvertFrom-InstallerLogcat -Text "11-19 I Other: `"token`":`"x`"")){throw 'Only HttpLog responses may give a token.'}
if((Format-TokenPreview -Token 'abcdef1234567890wxyz') -ne ('abcdef'+[char]0x2026+'wxyz') -or (Format-TokenPreview -Token 'short') -ne 'short'){throw 'Token preview regressed.'}

$secret=Protect-DevToolsSecret -Text 'not-a-real-password'
if(-not $secret -or $secret.Contains('not-a-real')){throw 'The password must not be saved as plain text.'}
if((Unprotect-DevToolsSecret -Text $secret) -ne 'not-a-real-password'){throw 'The saved password did not round-trip.'}
if((Unprotect-DevToolsSecret -Text 'AAAA') -ne '' -or (Protect-DevToolsSecret -Text '') -ne ''){throw 'An unreadable or empty saved password must come back empty.'}

# Evchargo account: the app's servers, RSA fields, replies, its own token in a log shared with the installer app, settings.
$evHosts=Get-AccountApiHosts -App 'evchargo'
if((@($evHosts.Keys) -join ',') -ne 'dev,pre,release' -or @($evHosts.Values | Where-Object { $_ -notmatch '^https://[^/]+/.+/$' }).Count){throw 'Evchargo servers regressed.'}
if((Get-AccountApiHeaders -App 'evchargo').fromApp -ne 'Evchargo' -or (Get-AccountApiHeaders -App 'installer').fromApp -ne 'Installer'){throw 'Each app must send its own headers.'}
$evKey=Get-EvchargoServerKey
if($evKey.Modulus.Length -ne 256 -or $evKey.Modulus[0] -ne 0xE5 -or (& $hex $evKey.Exponent) -ne '010001'){throw 'The evchargo server key was not read right.'}
if([Convert]::FromBase64String((ConvertTo-AccountCipherText -App 'evchargo' -Text 'tester@example.com')).Length -ne 256){throw 'An evchargo field must be one RSA block.'}
$rsaServer=New-Object System.Security.Cryptography.RSACryptoServiceProvider(2048)
$rsaServer.PersistKeyInCsp=$false
try{
 $field=[Convert]::FromBase64String((ConvertTo-EvchargoCipherText -Text 'tester@example.com' -Key $rsaServer.ExportParameters($false)))
 if([Text.Encoding]::UTF8.GetString($rsaServer.Decrypt($field,$false)) -ne 'tester@example.com'){throw 'The evchargo server could not decrypt the field.'}
}finally{$rsaServer.Dispose()}
$order=ConvertFrom-InstallerResponse -Text '{"code":80056,"message":"order","data":{"unClosedOrderId":7788}}'
if($order.Ok -or $order.Code -ne '80056' -or $order.OrderId -ne '7788'){throw 'The open order was not read from the reply.'}
$twoApps=@"
12-17 10:00:01.100  1234  5678 I -A-HttpLog-Response-aa11: | URL: https://oversea.pre.en-plus.cn/EuChargeApp/app/v1/user/login
12-17 10:00:01.101  1234  5678 I -R-HttpLog-Response-aa11: |     "token": "ev-token",
12-17 10:00:01.102  1234  5678 I -M-HttpLog-Response-aa11: |     "userId": 51,
12-17 10:00:01.103  1234  5678 I -S-HttpLog-Response-aa11: |     "email": "ev@example.com",
12-17 10:00:05.100  2234  6678 I -A-HttpLog-Response-bb22: | URL: https://oversea.dev.en-plus.cn/EuChargeApp/app/installer/user/login
12-17 10:00:05.101  2234  6678 I -R-HttpLog-Response-bb22: |     "token": "installer-token",
12-17 10:00:05.102  2234  6678 I -M-HttpLog-Response-bb22: |     "userId": 62,
12-17 10:00:09.101  1234  5678 I -R-HttpLog-Response-cc33: |     "token": "no-address",
"@
$ev=ConvertFrom-InstallerLogcat -Text $twoApps -App 'evchargo'
if($null -eq $ev -or $ev.Token -ne 'ev-token' -or $ev.UserId -ne '51' -or $ev.Email -ne 'ev@example.com' -or $ev.Env -ne 'pre'){throw 'The evchargo token was not told apart from the installer one.'}
$installerOnly=($twoApps -split "`r?`n" | Where-Object { $_ -notmatch 'cc33' }) -join "`n"
$in=ConvertFrom-InstallerLogcat -Text $installerOnly
if($in.Token -ne 'installer-token' -or $in.Env -ne 'dev'){throw 'The installer token was not told apart from the evchargo one.'}
$evOnly=($twoApps -split "`r?`n" | Where-Object { $_ -match 'aa11' }) -join "`n"
if($null -ne (ConvertFrom-InstallerLogcat -Text $evOnly)){throw 'An evchargo token must never be offered for the installer app.'}
$temp=Join-Path ([IO.Path]::GetTempPath()) ('dev-tools-test-'+[guid]::NewGuid().ToString('N'))
try{
 $file=Join-Path $temp 'dev-tools.json'
 $saved=Read-DevToolsSettings -Path $file
 if($saved.AccountApp -ne 'installer' -or $saved.EvchargoEnv -ne 'dev' -or $saved.EvchargoEmail -ne ''){throw 'The evchargo account must start empty, on dev.'}
 $saved.AccountApp='evchargo';$saved.EvchargoEnv='pre';$saved.EvchargoEmail='ev@example.com';$saved.EvchargoPassword='c2VjcmV0';$saved.InstallerEmail='tester@example.com'
 Save-DevToolsSettings -Path $file -Settings $saved
 $again=Read-DevToolsSettings -Path $file
 if($again.AccountApp -ne 'evchargo' -or $again.EvchargoEnv -ne 'pre' -or $again.EvchargoEmail -ne 'ev@example.com' -or $again.EvchargoPassword -ne 'c2VjcmV0' -or $again.InstallerEmail -ne 'tester@example.com'){throw 'The evchargo account did not round-trip beside the installer one.'}
 $saved.EvchargoEnv='release';Save-DevToolsSettings -Path $file -Settings $saved
 if((Read-DevToolsSettings -Path $file).EvchargoEnv -ne 'dev'){throw 'The live server must never be remembered.'}
}finally{Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue}

# Unbinding an evchargo account's chargers: the list, and the app's rules for what may be unbound without Bluetooth.
$chargers=@(ConvertFrom-EvchargoChargerList -Data (ConvertFrom-InstallerResponse -Text '{"result":true,"code":2000,"data":{"list":[{"cpId":"SN1","genVer":3,"connectorNum":1},{"cpId":"SN2","genVer":3,"connectorNum":1},{"cpId":"SN2","genVer":3,"connectorNum":2}]}}').Data)
if(($chargers | ForEach-Object { $_.Id+':'+($_.Connectors -join '+') }) -join ',' -ne 'SN1:1,SN2:1+2'){throw 'The charger list was not read right.'}
foreach($empty in '{"code":2000,"data":{"list":[]}}','{"code":2000,"data":{"list":null}}','{"code":2000,"data":null}'){if(@(ConvertFrom-EvchargoChargerList -Data (ConvertFrom-InstallerResponse -Text $empty).Data).Count){throw "No charger expected in $empty"}}
$ruleCases=@(
 @('server','{"genVer":3,"operationModeStr":"NETWORK","runStatus":"Faulted","cpInCharging":false,"netConfigSuccess":true,"supportBlueTooth":true,"chargingData":{"orderId":null}}'),
 @('charging','{"genVer":3,"operationModeStr":"NETWORK","runStatus":"Charging","cpInCharging":true,"chargingData":{"orderId":15}}'),
 @('charging','{"genVer":3,"operationModeStr":"NETWORK","runStatus":"SuspendedEVSE","cpInCharging":false,"chargingData":{"orderId":15}}'),
 @('server','{"genVer":3,"operationModeStr":"NETWORK","runStatus":"Lost","cpInCharging":true,"chargingData":{"orderId":15}}'),
 @('server','{"genVer":3,"operationModeStr":"BLUETOOTH","runStatus":"Available","cpInCharging":true,"chargingData":{"orderId":15}}'),
 @('server','{"genVer":3,"operationModeStr":"NETWORK","runStatus":"Available","chargingData":{"orderId":0}}'),
 @('firmware','{"genVer":2,"operationModeStr":"NETWORK","runStatus":"Available","netConfigSuccess":true,"supportBlueTooth":true}'),
 @('server','{"genVer":2,"operationModeStr":"NETWORK","runStatus":"Available","netConfigSuccess":false,"supportBlueTooth":true}'),
 @('server','{"genVer":2,"operationModeStr":"NETWORK","runStatus":"Available","netConfigSuccess":true,"supportBlueTooth":false}')
)
foreach($case in $ruleCases){$rule=Get-EvchargoUnbindRule -Details @($case[1] | ConvertFrom-Json);if($rule -ne $case[0]){throw "Unbind rule: expected $($case[0]), got $rule for $($case[1])"}}
$second=@(('{"genVer":3,"runStatus":"Available"}' | ConvertFrom-Json),('{"genVer":3,"runStatus":"Charging"}' | ConvertFrom-Json))
$lbcs=@(ConvertFrom-EvchargoLbcList -Data (ConvertFrom-InstallerResponse -Text '{"result":true,"code":2000,"data":{"list":[{"meterId":"LBC1","enabled":true,"inTransferring":false},{"meterId":"LBC1"},{"meterId":"LBC2","inTransferring":true},{"meterId":null}]}}').Data)
if(($lbcs|ForEach-Object{$_.Id+'|'+$_.Transferring}) -join ';' -ne 'LBC1|False;LBC2|True'){throw 'The LBC list is not read right.'}
foreach($empty in '{"code":2000,"data":{"list":[]}}','{"code":2000,"data":{"list":null}}','{"code":2000,"data":null}'){if(@(ConvertFrom-EvchargoLbcList -Data (ConvertFrom-InstallerResponse -Text $empty).Data).Count){throw "No LBC expected in $empty"}}
if((Get-EvchargoUnbindRule -Details $second) -ne 'charging'){throw 'A charger whose second connector is charging must not be unbound.'}

# BLE log analyzer: one command round trip in the SDK's log-file format, the same in logcat format, and bare frames.
Add-Type -AssemblyName System.Windows.Forms
. (Join-Path $root 'dev-tools\ble-analyzer.ps1')
Initialize-BleAnalyzer
$box=@{Top=[string][char]0x250C;Side=[string][char]0x2502;Mid=[string][char]0x251C;Bottom=[string][char]0x2514}
$blocks=@(
 @('13:24:30.544','SEND',@('[mac:AA:BB:CC:DD:EE:FF] command_start','Cmd=0xAA commandSequence=86 retryPolicy=SEND_ONCE','caller=com.example.app.BleClient.enableAteMode(BleClient.kt:108)')),
 @('13:24:30.545','SEND',@('[mac:AA:BB:CC:DD:EE:FF] send_frame 0xFB065600AA0500181F0100227204','Cmd=0xAA commandSequence=86 length=14 packet=1/1 protocol=plain')),
 @('13:24:30.875','RECV',@('[mac:AA:BB:CC:DD:EE:FF] receive_frame 0xFB0656000A0500141F010022687D','Cmd=0x0A commandSequence=86 length=14 packet=1/1 route=response protocol=plain responseTimeMs=330')),
 @('13:24:30.878','RECV',@('[mac:AA:BB:CC:DD:EE:FF] command_success','Cmd=0xAA commandSequence=86 responseCmd=0x0A responseBusinessSeq=86 retries=0 durationMs=333'))
)
$fileLines=New-Object System.Collections.Generic.List[string]
$logcatLines=New-Object System.Collections.Generic.List[string]
foreach($block in $blocks){
 $stamp='[2026-11-20 '+$block[0]+'] ['+$block[1]+'] '
 $epoch='  1795143070.'+$block[0].Substring(9)+'000  8177  8177 D lib-log : '
 $body=@($box.Top+'----',$box.Side+'Thread: main',$box.Mid+'----')+@($block[2]|ForEach-Object{$box.Side+$_})+@($box.Bottom+'----')
 foreach($line in $body){
  $fileLines.Add($stamp+$line)
  $logcatLines.Add($epoch+$(if($line.StartsWith($box.Side)){$box.Side+'['+$block[1]+'] '+$line.Substring(1)}else{$line}))
 }
}
function Read-BleRecords([string[]]$Lines){
 $parser=New-Object Codex.Ble.BleLogParser
 $seen=New-Object 'System.Collections.Generic.HashSet[object]'
 foreach($line in $Lines){foreach($record in $parser.Feed($line)){[void]$seen.Add($record)}}
 foreach($record in $parser.Flush()){[void]$seen.Add($record)}
 return @($seen)
}
foreach($case in @(@('log file',$fileLines.ToArray()),@('logcat',$logcatLines.ToArray()))){
 $records=@(Read-BleRecords -Lines $case[1])
 if($records.Count -ne 1){throw "BLE $($case[0]) format: expected one round trip, got $($records.Count)."}
 $trip=$records[0]
 if($trip.State -ne 'Success' -or $trip.Send.Command -ne 0xAA -or $trip.Receive.Command -ne 0x0A -or -not $trip.Send.ChecksumOk -or -not $trip.Receive.ChecksumOk){throw "BLE $($case[0]) format: round trip not matched ($($trip.State))."}
 if($trip.Caller -notmatch 'enableAteMode' -or $trip.SdkElapsedMs -ne 330 -or [int]$trip.ElapsedMs -ne 330 -or -not $trip.Receive.Result){throw "BLE $($case[0]) format: caller, timing or result missing."}
}
# The log viewer pads the tag; padded lines read the same.
$padded=@($fileLines|ForEach-Object{$_ -replace '\] \[(SEND|RECV)\] ','] [$1]     '})
if(@(Read-BleRecords -Lines $padded).Count -ne 1){throw 'BLE log lines padded by the viewer were not read.'}
# Bare frames, one per line: requests go out, the rest come back, for every command (not only AA / 0A).
$bare=@(Read-BleRecords -Lines @('FB065600AA0500181F0100227204','FB 06 56 00 0A 05 00 14 1F 01 00 22 68 7D','FB065700B60100005298'))
if($bare.Count -ne 2 -or @($bare|Where-Object{$_.Send -and $_.Receive}).Count -ne 1 -or @($bare|Where-Object{$_.Send.Command -eq 0xB6}).Count -ne 1){throw 'Bare BLE frames were not read.'}
$bad=[Codex.Ble.Protocol]::Decode('FB065600AA0500181F0100227205')
if($bad.ChecksumOk -ne $false){throw 'A frame with a wrong CRC16 must fail the check.'}

# evchargo (Caro SDK): "[SEND] [<device>] 0x<bytes>" plus "decryptData=<hex>". Encrypted requests log only their AC DC
# layer, so each pairs with the reply that follows; replies log the AES plaintext (Result, Reason, Length, Rsv, frame).
function Add-Crc([byte[]]$Bytes){$crc=0;foreach($x in $Bytes){$crc=$crc -bxor $x;for($i=0;$i -lt 8;$i++){if($crc -band 1){$crc=($crc -shr 1) -bxor 0xA001}else{$crc=$crc -shr 1}}};return [byte[]]($Bytes+[byte]($crc -band 0xFF)+[byte]($crc -shr 8))}
function Get-Hex([byte[]]$Bytes){return (($Bytes|ForEach-Object{$_.ToString('X2')}) -join '')}
function New-Envelope([int]$No,[int]$Flags,[byte[]]$Data){$b=[byte[]](@(0xAC,0xDC,1,[int]($Data.Length -gt 0),$No,1,$Flags,1,1,1,0,0,0,0)+[BitConverter]::GetBytes([int]$Data.Length)+$Data);$sum=0;foreach($x in $b){$sum+=$x};return [byte[]]($b+[byte]($sum -band 0xFF))}
function New-Plaintext([byte[]]$Frame){$b=[byte[]](@(1,0)+[BitConverter]::GetBytes([int16]$Frame.Length)+(New-Object byte[] 10)+$Frame);$pad=(16-($b.Length%16))%16;return [byte[]]($b+(New-Object byte[] $pad))}
$evName='BEVSN00000000000001'
$ateReply=Add-Crc ([byte[]](0xFB,6,5,0,0x0A,4,0,0x04,0x1F,0,0))
$realtimeReply=Add-Crc ([byte[]](@(0xFB,6,7,0,0x08,0x77,0)+(New-Object byte[] 119)))
$modeFailed=Add-Crc ([byte[]](0xFB,6,0x0B,0,0x0A,4,0,0x1C,0x0D,0,0))
$cipher='772D2AADC77C95372E781D942DBA474DB5008A54B35FA023242F032271AA3ABA'
# Each entry: time, label, device in brackets, the transfer line, the decryptData line.
$evBlocks=@(
 @('11:08:23.712','CONNECT','',('[AA:BB:CC:DD:EE:01] device connected mame:'+$evName),$null),
 @('11:08:26.113','SEND',$evName,('0x'+(Get-Hex (New-Envelope 1 1 ([byte[]]@())))),$null),
 @('11:08:31.371','SEND',$evName,('0x'+(Get-Hex (New-Envelope 6 4 ([byte[]](1..16))))),$null),
 @('11:08:31.428','RECV',$evName,('0x'+$cipher),(Get-Hex (New-Plaintext $ateReply)).ToLowerInvariant()),
 @('11:08:32.416','SEND',$evName,('0x'+(Get-Hex (New-Envelope 8 4 ([byte[]](1..16))))),$null),
 @('11:08:32.534','RECV',$evName,('0x'+$cipher),(Get-Hex (New-Plaintext $realtimeReply)).ToLowerInvariant()),
 @('11:08:44.110','SEND',$evName,('0x'+(Get-Hex (New-Envelope 12 4 ([byte[]](1..16))))),$null),
 @('11:08:44.210','RECV',$evName,('0x'+$cipher),(Get-Hex (New-Plaintext $modeFailed)).ToLowerInvariant()),
 # After a disconnect, a reply never belongs to a request from before it.
 @('11:08:48.000','SEND',$evName,('0x'+(Get-Hex (New-Envelope 14 4 ([byte[]](1..16))))),$null),
 @('11:08:49.130','ERROR','',('device disconnected mame:'+$evName),$null),
 @('11:08:59.374','RECV',$evName,('0x'+$cipher),(Get-Hex (New-Plaintext $ateReply)).ToLowerInvariant())
)
$evFile=New-Object System.Collections.Generic.List[string]
$evLogcat=New-Object System.Collections.Generic.List[string]
foreach($block in $evBlocks){
 $plain=if($block[4]){$block[4]}elseif($block[1] -eq 'SEND'){$block[3].Substring(2).ToLowerInvariant()}else{$null}
 $first=$(if($block[2]){'['+$block[2]+'] '}else{''})+$block[3]
 $content=@($first)+$(if($plain){@('decryptData='+$plain)}else{@()})
 $stamp='[2026-12-01 '+$block[0]+'] ['+$block[1]+'] '
 $tid=$(if($block[1] -eq 'RECV'){'4296'}else{'4400'})
 $epoch='  1796094571.'+$block[0].Substring(9)+'000  3732  '+$tid+' D lib-log : '
 $evFile.Add($stamp+$box.Top+'----');foreach($line in $content){$evFile.Add($stamp+$box.Side+$line)};$evFile.Add($stamp+$box.Bottom+'----')
 # Logcat puts the tag inside the box, on the first line only.
 $evLogcat.Add($epoch+$box.Top+'----');$evLogcat.Add($epoch+$box.Side+'['+$block[1]+'] '+$content[0]);foreach($line in @($content|Select-Object -Skip 1)){$evLogcat.Add($epoch+$box.Side+$line)};$evLogcat.Add($epoch+$box.Bottom+'----')
}
function Read-BleProjectRecords([string]$Project,[string[]]$Lines){
 $parser=New-Object Codex.Ble.BleLogParser ([Codex.Ble.BleProject]::Find($Project))
 $seen=New-Object 'System.Collections.Generic.List[object]';$set=New-Object 'System.Collections.Generic.HashSet[object]'
 foreach($line in $Lines){foreach($record in $parser.Feed($line)){if($set.Add($record)){$seen.Add($record)}}}
 foreach($record in $parser.Flush()){if($set.Add($record)){$seen.Add($record)}}
 # Not @($seen): Windows PowerShell 5.1 throws "Argument types do not match" for @() around a List[object].
 return $seen.ToArray()
}
foreach($case in @(@('log file',$evFile.ToArray()),@('logcat',$evLogcat.ToArray()))){
 $records=@(Read-BleProjectRecords 'evchargo' $case[1])
 if(($records|ForEach-Object{$_.State}) -join ',' -ne 'Handshake,Success,Success,Failure,Waiting,Unpaired'){throw "evchargo $($case[0]): states were $(($records|ForEach-Object{$_.State}) -join ',')."}
 if(-not $records[0].Send.IsEnvelope -or $records[0].Send.EnvelopeFlags -ne 1 -or $records[0].Send.Api -notmatch 'getDHParams'){throw "evchargo $($case[0]): the DH key exchange was not recognised."}
 $ate=$records[1]
 if($ate.Command -ne 0xAA -or $ate.Receive.Command -ne 0x0A -or -not $ate.Send.IsEnvelope -or -not $ate.Receive.ChecksumOk -or [int]$ate.ElapsedMs -ne 57 -or $ate.Receive.Api -notmatch 'setPileATEMode' -or -not $ate.Receive.Layer){throw "evchargo $($case[0]): the encrypted ATE request was not paired with its reply."}
 if($records[2].Command -ne 0xA8 -or $records[2].Receive.Api -notmatch 'actionGetChargeInfo' -or $records[2].Receive.Callers -notmatch 'getChargeInfoAction'){throw "evchargo $($case[0]): realtime data call sites missing."}
 # Protocol V1.14: a failed setting's reply carries the failure reason in the high four bits (1 here).
 if($records[3].Receive.Api -notmatch 'actionSetPileModeConfig' -or -not $records[3].Receive.Rejection -or $records[3].Error -ne $records[3].Receive.Rejection -or $records[3].Receive.Error){throw "evchargo $($case[0]): the failed pile mode setting was not flagged with its reason."}
 if($records[4].Receive -or $records[5].Send){throw "evchargo $($case[0]): a reply after a disconnect was paired with a request from before it."}
}
# Checks for the result tab: the failed setting carries its result bit and reason at byte 7; CRC and the AES layer pass.
$failedChecks=[Codex.Ble.Protocol]::DecodePlaintext([byte[]](New-Plaintext $modeFailed))
if(@($failedChecks.Checks|Where-Object{$_.Failed -and $_.Start -eq 7}).Count -ne 2 -or @($failedChecks.Checks|Where-Object{$_.Header -and -not $_.Failed}).Count -ne 1 -or -not $failedChecks.Checks[0].Source -or $failedChecks.Checks[0].Failed){throw 'Result checks of a failed setting were not produced.'}
# Bit fields: byte 7 of the failed setting is cut by the protocol's masks; the "only for queries" line does not apply.
$controlBits=@(($failedChecks.Fields|Where-Object{$_.Start -eq 7 -and -not $_.IsHeader}).Bits)
if(($controlBits|ForEach-Object{'{0:X2}{1}{2}' -f $_.Mask,$(if($_.Applies){'+'}else{'-'}),$(if($_.Failed){'!'}else{''})}) -join ',' -ne '03+,04+,08+!,F0-,F0+!'){throw 'The masks of a bit-field byte were not listed.'}
# A successful setting's reply carries the value set; its high four bits (0 here) are not a parameter count.
$setDone=[Codex.Ble.Protocol]::DecodePlaintext([byte[]](New-Plaintext (Add-Crc ([byte[]](0xFB,6,0x2F,0,0x0A,5,0,0x04,0x0D,1,0,0)))))
if($setDone.Error -or $setDone.Rejection -or @($setDone.Checks|Where-Object{$_.Failed}).Count -or -not @($setDone.Fields|Where-Object{$_.Start -eq 11 -and -not $_.IsHeader}).Count){throw 'A successful setting reply with its value was not decoded.'}
$envelopeChecks=[Codex.Ble.Protocol]::DecodeEnvelope([byte[]](New-Envelope 6 4 ([byte[]](1..16))))
if(@($envelopeChecks.Checks|Where-Object{$_.Failed}).Count -ne 0 -or @($envelopeChecks.Checks|Where-Object{$_.Source}).Count -lt 2){throw 'AC DC layer checks were not produced.'}
# A plain link logs the FB frame itself; the reply pairs by sequence number and command.
$plainLines=@(
 ('[2026-12-01 11:20:00.100] [SEND] '+$box.Side+'['+$evName+'] 0xFB065600AA0500181F0100227204'),('[2026-12-01 11:20:00.100] [SEND] '+$box.Side+'decryptData=fb065600aa0500181f0100227204'),
 ('[2026-12-01 11:20:00.180] [RECV] '+$box.Side+'['+$evName+'] 0xFB0656000A0500141F010022687D'),('[2026-12-01 11:20:00.180] [RECV] '+$box.Side+'decryptData=fb0656000a0500141f010022687d'))
$plainTrip=@(Read-BleProjectRecords 'evchargo' $plainLines)
if($plainTrip.Count -ne 1 -or $plainTrip[0].State -ne 'Success' -or $plainTrip[0].Sequence -ne 0x56 -or $plainTrip[0].Send.Api -notmatch 'setPileATEMode' -or [int]$plainTrip[0].ElapsedMs -ne 80){throw 'evchargo plain link round trip not matched.'}
# A PIN callback annotates the flags-05 request, even when logcat writes it on another thread.
$pinSend='['+$evName+'] 0x'+(Get-Hex (New-Envelope 15 5 ([byte[]](1..16))))
$pinResult='PIN 鉴权结果 result=false error=LOCK_5 time=287'
$pinLogcatSend='1796094571.100000 3732 4400 D lib-log: '
$pinLogcatResult='1796094571.200000 3732 3732 D lib-log: '
$pinLogcat=@(($pinLogcatSend+$box.Top+'---'),($pinLogcatSend+$box.Side+'[SEND] '+$pinSend),($pinLogcatSend+$box.Bottom+'---'),
    ($pinLogcatResult+$box.Top+'---'),($pinLogcatResult+$box.Side+'[DEBUG] '+$pinResult),($pinLogcatResult+$box.Bottom+'---'))
$pinFileSend='[2026-12-01 11:08:31.100] [SEND] '
$pinFileResult='[2026-12-01 11:08:31.200] [DEBUG] '
$pinFile=@(($pinFileSend+$box.Top+'---'),($pinFileSend+$box.Side+$pinSend),($pinFileSend+$box.Bottom+'---'),
    ($pinFileResult+$box.Top+'---'),($pinFileResult+$box.Side+'[lib-log] '+$pinResult),($pinFileResult+$box.Bottom+'---'))
$pinPaste=@(('2026-12-01 11:08:31.100 3732-4400 lib-log cn.enplus.chargein D [SEND] '+$pinSend),
    ('2026-12-01 11:08:31.200 3732-3732 lib-log cn.enplus.chargein D '+$pinResult))
$pinSamples=@{ Logcat=$pinLogcat; Paste=$pinPaste; PhoneFile=@(Format-LogLines -Lines $pinFile); PlainFile=@(($pinFileSend+$pinSend),($pinFileResult+'[lib-log] '+$pinResult)) }
foreach($sample in $pinSamples.GetEnumerator()){
 $records=@(Read-BleProjectRecords 'evchargo' $sample.Value)
 if($records.Count -ne 1 -or $records[0].Send.EnvelopeNo -ne 15 -or $records[0].State -ne 'Failure' -or
    $records[0].PinAuth.Raw -ne 'result=false error=LOCK_5 time=287' -or $records[0].PinAuth.Outcome -ne '失败' -or
    $records[0].PinAuth.Meaning -ne 'PIN 已锁定 5 分钟 · 剩余 4 分 47 秒' -or -not $records[0].Raw.Contains($pinResult)){
  throw "PIN $($sample.Key): the raw result and verdict must attach to the original PIN request."
 }
}
$livePin=[Codex.Ble.BleLogParser]::new([Codex.Ble.BleProject]::Evchargo)
foreach($line in $pinLogcat[0..1]){[void]$livePin.Feed($line)}
$liveRequest=@($livePin.Feed($pinLogcat[2]))[0]
foreach($line in $pinLogcat[3..4]){[void]$livePin.Feed($line)}
$liveResult=@($livePin.Feed($pinLogcat[5]))[0]
if(-not [object]::ReferenceEquals($liveRequest,$liveResult) -or -not $liveResult.PinAuth.Failed){throw 'PIN logcat must update the existing record without waiting for Flush.'}
$pinOnly=@(Read-BleProjectRecords 'evchargo' @('PIN 鉴权结果 result=false error=LOCK_20 time=3661',
 'PIN 鉴权结果 result=false error=LOCK_5 time=0','PIN 鉴权结果 result=true error=null time=0',
 'PIN 鉴权结果 result=false error=null time=0','PIN 鉴权结果 result=false error=null time=0 bleError=DATA_FAILED'))
if($pinOnly.Count -ne 5 -or $pinOnly[0].PinAuth.Meaning -ne 'PIN 已锁定 24 小时 · 剩余 1 小时 1 分 1 秒' -or
   $pinOnly[1].PinAuth.Meaning -notmatch '剩余时间不可用' -or $pinOnly[2].State -ne 'Success' -or
   $pinOnly[3].PinAuth.Meaning -ne 'PIN 鉴权未通过' -or $pinOnly[4].PinAuth.Raw -notmatch 'bleError=DATA_FAILED$'){
 throw 'PIN result-only logs must preserve the status, lock duration, and raw callback fields.'
}
$pinAfterDisconnect=@(Read-BleProjectRecords 'evchargo' @($pinPaste[0],
 ('2026-12-01 11:08:31.150 3732-5555 lib-log cn.enplus.chargein D [ERROR] device disconnected mame:'+$evName),$pinPaste[1]))
if($pinAfterDisconnect.Count -ne 2 -or $pinAfterDisconnect[0].PinAuth -or -not $pinAfterDisconnect[1].PinAuth){throw 'A PIN callback must not attach to a request from a disconnected session.'}

# Each project reads only its own app's log format.
if(@(Read-BleProjectRecords 'octopus' $evFile.ToArray()).Count -ne 0 -or @(Read-BleProjectRecords 'evchargo' $fileLines.ToArray()).Count -ne 0){throw 'A project must not parse the other project''s log format.'}
# V03 frames: position 3 is query / set, position 4 the parameter address (no command byte).
$v3=[Codex.Ble.Protocol]::Decode((Get-Hex (Add-Crc ([byte[]](0xFB,3,7,0,9,0,0)))))
[Codex.Ble.BleProject]::Evchargo.Annotate($v3)
if($v3.Version -ne 3 -or $v3.Command -ne 9 -or -not $v3.ChecksumOk -or $v3.Function -notmatch 'Wi-Fi' -or $v3.Api -notmatch 'actionGetWifiInfo'){throw 'A V03 frame was not decoded as a parameter query.'}
# Remote operation reply 06: the charger turning down "start charging" fails the round trip.
$remote=[Codex.Ble.Protocol]::Decode((Get-Hex (Add-Crc ([byte[]](@(0xFB,6,0x10,0,6,0x22,0)+(New-Object byte[] 32)+@(0x30,2))))))
if(-not $remote.ChecksumOk -or $remote.Error -or -not $remote.Rejection -or $remote.Arguments -notmatch '0'){throw 'Remote operation reply 06 was not decoded.'}
# Protocol V1.14 for both projects: a failed setting's 0A reply has its failure reason in the high four bits.
$setMode=Get-Hex (Add-Crc ([byte[]](0xFB,6,0x5A,0,0xAA,5,0,0x18,0x0D,1,0,5)))
$setRefused=Get-Hex (Add-Crc ([byte[]](0xFB,6,0x5A,0,0x0A,4,0,0x2C,0x0D,0,0)))
$refused=@(Read-BleProjectRecords 'octopus' @($setMode,$setRefused))
if($refused.Count -ne 1 -or $refused[0].State -ne 'Failure' -or -not $refused[0].Receive.Rejection -or $refused[0].Error -ne $refused[0].Receive.Rejection -or $refused[0].Receive.Error -or $refused[0].Receive.Arguments -notmatch ' 2 '){throw 'Octopus: a failed setting must name its V1.14 failure reason.'}
$queryReply=[Codex.Ble.Protocol]::Decode((Get-Hex (Add-Crc ([byte[]](0xFB,6,0x5B,0,0x0A,5,0,0x10,0x0D,1,0,5)))))
if($queryReply.Rejection -or $queryReply.Error -or $queryReply.Arguments -notmatch ' 1 '){throw 'A query reply must still read the high four bits as the parameter count.'}
# Protocol V1.14 parameter address list 1: a parameter's content is read byte by byte (one row per ByteN), every row
# pointing to its address in the list. 199 EMS settings: little-endian port and current, ASCII IP padded with 0x00.
$emsBytes=[byte[]](0x01,0x01,0x01,0x31,0x39,0x32,0x2E,0x31,0x36,0x38,0x2E,0x31,0x2E,0x31,0x30,0x30,0x00,0x00,0x00,0x90,0x1F,0x00,0x00,0x01,0x01,0x00,0x00,0x00,0x00,0x01)
$open=[string][char]0x5F00;$client=[string][char]0x5BA2+[char]0x6237+[char]0x7AEF;$ethernet=[string][char]0x4EE5+[char]0x592A+[char]0x7F51
$emsExpect=@(@(11,1,"^$open$"),@(12,1,'^Modbus-RTU$'),@(13,1,"$client$"),@(14,16,'^"192\.168\.1\.100"$'),@(30,4,'^8080$'),@(34,1,'^1$'),@(35,1,'^1$'),@(36,4,'^0\.00 A$'),@(40,1,"^$ethernet$"))
foreach($emsCase in @(@(0xAA,0x18),@(0x0A,0x10))){
 $ems=[Codex.Ble.Protocol]::Decode((Get-Hex (Add-Crc ([byte[]](@(0xFB,6,0x31,0,$emsCase[0],34,0,$emsCase[1],0xC7,30,0)+$emsBytes)))))
 $emsFields=@($ems.Fields|Where-Object{$_.Start -ge 11 -and -not $_.IsHeader})
 $emsText=($emsFields|ForEach-Object{''+$_.Start+'+'+($_.End-$_.Start+1)+'='+$_.Value}) -join ' | '
 if(-not $ems.ChecksumOk -or $ems.Error -or $emsFields.Count -ne $emsExpect.Count){throw "199 EMS ($($emsCase[0])): expected 9 fields, got $emsText"}
 for($i=0;$i -lt $emsExpect.Count;$i++){
  $x=$emsFields[$i];$e=$emsExpect[$i]
  if($x.Start -ne $e[0] -or ($x.End-$x.Start+1) -ne $e[1] -or $x.Value -notmatch $e[2] -or $x.ListAddress -ne 199 -or $x.Reference -notmatch ' 199 ' -or -not $x.Explanation -or $x.Detail.Count -eq 0){
   throw "199 EMS ($($emsCase[0])) field $i was not read from its list row: $emsText / $($x.Reference)"
  }
 }
 if(($emsFields[4].Detail -join ' ') -notmatch '0x00001F90' -or $emsFields[1].Reference -notmatch 'Byte1$' -or $emsFields[3].Reference -notmatch 'Byte3~18$'){throw '199 EMS: the port must be read little endian and each row must name its ByteN.'}
}
# Addresses whose list row is not clear yet (192 / 193 card slots, 204 fault code) stay one raw row, still pointing to the list.
$rcd=[Codex.Ble.Protocol]::Decode((Get-Hex (Add-Crc ([byte[]](@(0xFB,6,0x32,0,0x0A,13,0,0x10,0xCC,9,0)+(New-Object byte[] 9))))))
$rcdFields=@($rcd.Fields|Where-Object{$_.Start -ge 11 -and -not $_.IsHeader})
if($rcdFields.Count -ne 1 -or $rcdFields[0].ListAddress -ne 204 -or $rcdFields[0].End -ne 19){throw '204 RCD test must stay one raw row pointing to the list.'}
# 14: the V1.14 codes 0x44 / 0x41 (Caro max); 16: card slots hidden, empty slots grouped.
$reset=[Codex.Ble.Protocol]::Decode((Get-Hex (Add-Crc ([byte[]](0xFB,6,0x33,0,0xAA,5,0,0x18,0x0E,1,0,0x44)))))
$resetField=@($reset.Fields|Where-Object{$_.Start -eq 11})[0]
if($resetField.Value -notmatch 'Caro max' -or $resetField.ListAddress -ne 14){throw '14: 0x44 must read as the Caro max factory reset.'}
$cardBytes=New-Object byte[] 481;$cardBytes[0]=1;[Array]::Copy([Text.Encoding]::ASCII.GetBytes('12345678'),0,$cardBytes,1,8)
$cards=[Codex.Ble.Protocol]::Decode((Get-Hex (Add-Crc ([byte[]](@(0xFB,6,0x34,0,0xAA,0xE5,1,0x18,0x10,0xE1,1)+$cardBytes)))))
$cardFields=@($cards.Fields|Where-Object{$_.Start -ge 11 -and -not $_.IsHeader})
if($cards.Error -or $cardFields.Count -ne 3 -or $cardFields[1].Hex -notmatch '^\*\*' -or $cardFields[1].Value -match '1234' -or $cardFields[2].End -ne 491){throw "16: card numbers must be hidden and empty slots grouped ($($cards.Error))."}
# Older decoders get their list row from the byte position (195 status: Byte8 activation).
$status=[Codex.Ble.Protocol]::Decode((Get-Hex (Add-Crc ([byte[]](0xFB,6,0x35,0,0x0A,13,0,0x10,0xC3,9,0,0,2,0xC4,1,0,0x78,0,0,1)))))
if((@($status.Fields|Where-Object{$_.Start -eq 19})[0]).Reference -notmatch ' 195 .* Byte8$'){throw '195: an older decoder''s bytes must point to their list row.'}
$statusState=@($status.Fields|Where-Object{$_.Start -eq 14})[0]
if($statusState.Appendix -ne '5.3' -or $statusState.AppendixTable -ne 1 -or $statusState.AppendixCode -ne '0x01'){throw '195: the work state must be looked up in appendix 5.3 (OCPP table).'}

# Values looked up in an appendix name it (number, table, the row's code, the column of a bit table) so the window can
# frame that row. 5.2 stop reason, 5.1 remote operation, 5.6 reservation failure, 5.4 / 5.5 AC fault and warning bits.
function Get-FieldAt($Frame,[int]$Start){return @($Frame.Fields|Where-Object{$_.Start -eq $Start -and -not $_.IsHeader})[0]}
$settle=New-Object byte[] 70;$settle[41]=1
$settleFrame=[Codex.Ble.Protocol]::Decode((Get-Hex (Add-Crc ([byte[]](@(0xFB,6,0x40,0,9,70,0)+$settle)))))
$stop=Get-FieldAt $settleFrame 48
if($stop.Appendix -ne '5.2' -or $stop.AppendixCode -ne '1' -or $stop.AppendixNote -notmatch '5\.2'){throw 'Settlement: the stop reason must point to appendix 5.2.'}
$reserveBytes=New-Object byte[] 34;$reserveBytes[32]=0x50;$reserveBytes[33]=0x5C
$reserveFrame=[Codex.Ble.Protocol]::Decode((Get-Hex (Add-Crc ([byte[]](@(0xFB,6,0x41,0,6,34,0)+$reserveBytes)))))
if((Get-FieldAt $reserveFrame 39).AppendixCode -ne '0x05' -or (Get-FieldAt $reserveFrame 40).Appendix -ne '5.6' -or (Get-FieldAt $reserveFrame 40).AppendixCode -ne '0x5C' -or $reserveFrame.Rejection -notmatch '0x5C.+'){
 throw 'Remote reply: a refused reservation must name its appendix 5.6 failure code.'
}
$realBytes=New-Object byte[] 119;$realBytes[41]=3;$realBytes[43]=1;$realBytes[44]=0x40;$realBytes[50]=0x20
$realFrame=[Codex.Ble.Protocol]::Decode((Get-Hex (Add-Crc ([byte[]](@(0xFB,6,0x42,0,8,119,0)+$realBytes)))))
$faultField=Get-FieldAt $realFrame 49;$warnField=Get-FieldAt $realFrame 57
if((Get-FieldAt $realFrame 48).AppendixCode -ne '0x03' -or $faultField.Appendix -ne '5.4' -or $faultField.AppendixTable -ne 1 -or $faultField.AppendixCode -ne 'Bit0' -or $faultField.AppendixColumn -ne 2 -or
   $faultField.AppendixNote -notmatch 'Faults\[1\] Bit0.+Faults\[2\] Bit6' -or $warnField.Appendix -ne '5.5' -or $warnField.AppendixCode -ne 'Bit5' -or $warnField.AppendixColumn -ne 1){
 throw 'Realtime: the work state, fault and warning bits must point to appendix 5.3 / 5.4 / 5.5 rows.'
}
# B4 / 14 reservation: the reply's result is a 5.6 code (failure fails the round trip); the SDK's extra reply fields are read too.
$reserveFail=[Codex.Ble.Protocol]::Decode((Get-Hex (Add-Crc ([byte[]](0xFB,6,0x43,0,0x14,2,0,1,0x5C)))))
if(-not $reserveFail.Rejection -or (Get-FieldAt $reserveFail 8).AppendixCode -ne '0x5C' -or -not ($reserveFail.Checks|Where-Object{$_.Failed})){throw '14: a failed reservation must name its appendix 5.6 code and fail.'}
$reserveQuery=New-Object byte[] 52;$reserveQuery[2]=26;$reserveQuery[3]=12;$reserveQuery[4]=2;$reserveQuery[5]=8;$reserveQuery[14]=0x20;$reserveQuery[24]=0x5F;$reserveQuery[25]=0x41
$reserveInfo=[Codex.Ble.Protocol]::Decode((Get-Hex (Add-Crc ([byte[]](@(0xFB,6,0x44,0,0x14,52,0)+$reserveQuery)))))
if($reserveInfo.Error -or (Get-FieldAt $reserveInfo 9).Value -ne '2026-12-02 08:00:00' -or (Get-FieldAt $reserveInfo 21).Value -ne '3.2 A' -or (Get-FieldAt $reserveInfo 31).AppendixCode -ne '0x5F' -or (Get-FieldAt $reserveInfo 32).Hex -notmatch '^\*\*'){
 throw '14: the reservation query reply was not decoded (times, current, exit reason, hidden user ID).'
}
$reserveSet=New-Object byte[] 49;$reserveSet[0]=1;$reserveSet[13]=0x50
if((Get-FieldAt ([Codex.Ble.Protocol]::Decode((Get-Hex (Add-Crc ([byte[]](@(0xFB,6,0x45,0,0xB4,49,0)+$reserveSet)))))) 20).Value -ne '8.0 A'){throw 'B4: the reservation current was not read.'}
# 191 key / value by appendix 5.7: little-endian currents, 0xFF for "not changed", secrets hidden, SDK padding named.
function New-KeyFrame([int]$Cmd,[int]$Control,[string]$Key,[byte[]]$Value){$b=New-Object byte[] 128;$k=[Text.Encoding]::ASCII.GetBytes($Key);[Array]::Copy($k,0,$b,0,$k.Length);[Array]::Copy($Value,0,$b,32,$Value.Length)
 return [Codex.Ble.Protocol]::Decode((Get-Hex (Add-Crc ([byte[]](@(0xFB,6,0x46,0,$Cmd,132,0,$Control,0xBF,128,0)+$b)))))}
$gunReply=New-KeyFrame 0x0A 0x10 'CurrentOfDoubleGun' ([byte[]](0,0x40,1,0x20,1,0x20,1,0x40,1,0x20,1,0x20,1))
if($gunReply.Error -or (Get-FieldAt $gunReply 11).AppendixCode -ne 'CurrentOfDoubleGun' -or (Get-FieldAt $gunReply 43).Bits.Count -ne 4 -or (Get-FieldAt $gunReply 44).Value -ne '32.0 A' -or
   (Get-FieldAt $gunReply 46).Value -ne '28.8 A' -or (Get-FieldAt $gunReply 50).Value -ne '32.0 A' -or (Get-FieldAt $gunReply 44).Appendix -ne '5.7' -or (Get-FieldAt $gunReply 44).ListAddress -ne 191){
 throw '191 CurrentOfDoubleGun: the reply was not read by appendix 5.7.'
}
$gunSet=New-KeyFrame 0xAA 0x18 'CurrentOfDoubleGun' ([byte[]](1,0x40,1,0xFF,0xFF,0xFF,0xFF,0xFF,0xFF,0xFF,0xFF,0xFF,0xFF))
if((Get-FieldAt $gunSet 46).Value -notmatch '0xFF' -or (Get-FieldAt $gunSet 50).End -ne 55 -or (Get-FieldAt $gunSet 56).End -ne 138){throw '191 CurrentOfDoubleGun: 0xFF must read as not changed and the SDK padding be named.'}
$authKey=New-KeyFrame 0x0A 0x10 'AuthorizationKey' ([Text.Encoding]::ASCII.GetBytes('secret123'))
if((Get-FieldAt $authKey 43).Hex -notmatch '^\*\*' -or (Get-FieldAt $authKey 43).Value -match 'secret'){throw '191 AuthorizationKey must stay hidden.'}
$light=New-KeyFrame 0x0A 0x10 'LightIntensity' ([byte[]](65))
if((Get-FieldAt $light 43).Value -notmatch '\(65\)|65' -or $light.Api -notmatch 'getLightIntensity'){throw '191 LightIntensity: the V1.14 levels must be read.'}

# Protocol HTML (the PDF converter's format): headings found by size and number, a section cut to its own heading.
$protocolHtml=Join-Path ([IO.Path]::GetTempPath()) ('ble-protocol-test-'+[guid]::NewGuid().ToString('N')+'.html')
$seqTitle=[string][char]0x5E8F+[char]0x53F7;$lenTitle=[string][char]0x957F+[char]0x5EA6;$defTitle=[string][char]0x5B9A+[char]0x4E49
$cell={param($left,$top,$text) '<div class="stl_01" style="left:'+$left+'em;top:'+$top+'em;"><span class="stl_73 stl_08" style="position:relative; top:-2.1699em;">'+$text+'</span></div>'}
$pageLine={param($top,$size,$text) '<div class="stl_01" style="left:7.5em;top:'+$top+'em;"><span class="'+$size+' stl_08" style="position:relative; top:-2.1699em;">'+$text+'</span></div>'}
$protocolText='<!DOCTYPE html><html><head><meta charset="utf-8" /><style>.stl_65 { font-size: 1.329167em; } .stl_73 { font-size: 0.75em; }</style></head><body>'+
 '<div id="page_0" class="stl_ stl_02"><div class="stl_view">'+(& $pageLine 10 'stl_65' '2.5 cmd_08 Realtime report')+
 (& $cell 4 12 $seqTitle)+(& $cell 7 12 ($lenTitle+'(Byte)'))+(& $cell 12 12 $defTitle)+(& $cell 5 14 '1')+(& $cell 8 14 '4')+(& $cell 12 14 'order')+(& $cell 5 15.5 '2')+(& $cell 8 15.5 '32')+(& $cell 12 15.5 'card')+'</div></div>'+
 '<div id="page_1" class="stl_ stl_02"><div class="stl_view">'+(& $pageLine 8 'stl_73' 'more fields')+(& $pageLine 30 'stl_65' '2.6 cmd_A8 Realtime request')+(& $pageLine 50 'stl_65' ([char]0x9644+[char]0x5F55+' 5.3: states'))+'</div></div></body></html>'
[IO.File]::WriteAllText($protocolHtml,$protocolText,(New-Object Text.UTF8Encoding($false)))
try{
 $protocolDoc=[Codex.Ble.ProtocolDocument]::Load($protocolHtml)
 if(($protocolDoc.Sections|ForEach-Object{$_.Number}) -join ',' -ne '2.5,2.6,5.3'){throw 'Protocol headings were not found.'}
 $tableRows=@($protocolDoc.FieldRows($protocolDoc.FindCommand(0x08)))
 if(($tableRows|ForEach-Object{$_.Number+':'+$_.Start+'+'+$_.Length+':'+$_.Name}) -join ',' -ne '1:7+4:order,2:11+32:card'){throw 'Protocol table rows were not read.'}
 if($protocolDoc.FindCommand(0x08).Number -ne '2.5' -or $protocolDoc.FindCommand(0xA8).Number -ne '2.6' -or $protocolDoc.FindNumber('5.3').Page -ne 1){throw 'Protocol sections were not matched to commands.'}
 # Each table row has a red frame; only the highlighted one is shown.
 $framedHtml=$protocolDoc.SectionHtml($protocolDoc.FindCommand(0x08), 1)
 if($framedHtml -notmatch 'class="hit" data-row="1" id="row-1" style="[^"]*"' -or $Matches[0] -match 'display:none' -or $framedHtml -notmatch 'data-row="0" id="row-0" style="[^"]*display:none'){throw 'The highlighted protocol row must be framed and the others hidden.'} $sectionHtml=$protocolDoc.SectionHtml($protocolDoc.FindCommand(0x08))
 if(([regex]::Matches($sectionHtml,'class="slice"')).Count -ne 2 -or $sectionHtml -notmatch 'top:-9\.2em' -or $sectionHtml -notmatch 'height:[\d.]+em"><div style="position:absolute;left:0;top:-[\d.]+em">'){throw 'A section must be cut from its heading across its pages.'}
 # The last section starts at its own heading (50 - 0.8) on its single page; the text above it is clipped away.
 $appendixHtml=$protocolDoc.SectionHtml($protocolDoc.FindNumber('5.3'))
 if(([regex]::Matches($appendixHtml,'class="slice"')).Count -ne 1 -or $appendixHtml -notmatch 'top:-49\.2em'){throw 'A section must not show other headings.'}
}finally{Remove-Item -LiteralPath $protocolHtml -Force -ErrorAction SilentlyContinue}

# Protocol as its Word original (evchargo): sections from the heading styles, the version from the revision table,
# field rows read cell by cell (merged cells included), the framed row marked on the table row itself.
Add-Type -AssemblyName System.IO.Compression
$protocolDocx=Join-Path ([IO.Path]::GetTempPath()) ('ble-protocol-test-'+[guid]::NewGuid().ToString('N')+'.docx')
$appendix=[string][char]0x9644+[char]0x5F55
$listTitle=[string][char]0x53C2+[char]0x6570+[char]0x5730+[char]0x5740;$listName=[string][char]0x53C2+[char]0x6570+[char]0x5B9A+[char]0x4E49
$wp={param($style,$text) '<w:p><w:pPr><w:pStyle w:val="'+$style+'"/></w:pPr><w:r><w:t>'+$text+'</w:t></w:r></w:p>'}
$wc={param($text,$merge) '<w:tc><w:tcPr>'+$merge+'</w:tcPr><w:p><w:r><w:t>'+$text+'</w:t></w:r></w:p></w:tc>'}
$documentXml='<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>'+
 (& $wp 'T' 'EN+ protocol')+'<w:tbl><w:tr>'+(& $wc 'V1.9' '')+'</w:tr><w:tr>'+(& $wc 'V1.14' '')+'</w:tr></w:tbl>'+
 (& $wp 'H2' '1.2 frame')+(& $wp '1' 'body text')+(& $wp 'H2' '2.1 cmd_A6 remote')+
 '<w:tbl><w:tr>'+(& $wc $seqTitle '')+(& $wc ($lenTitle+'(Byte)') '')+(& $wc $defTitle '')+(& $wc ([string][char]0x5907+[char]0x6CE8) '')+'</w:tr>'+
 '<w:tr>'+(& $wc '1' '')+(& $wc '32' '')+(& $wc 'card' '')+(& $wc 'shared' '<w:vMerge w:val="restart"/>')+'</w:tr>'+
 '<w:tr>'+(& $wc '2' '')+(& $wc '1' '')+(& $wc 'gun' '')+(& $wc '' '<w:vMerge/>')+'</w:tr>'+
 '<w:tr>'+(& $wc '3' '')+(& $wc '4' '')+(& $wc 'mode' '')+(& $wc 'x' '')+'</w:tr></w:tbl>'+
 '<w:tbl><w:tr>'+(& $wc $listTitle '')+(& $wc $listName '')+'</w:tr><w:tr>'+(& $wc '1' '')+(& $wc 'SN' '')+'</w:tr>'+
 '<w:tr>'+(& $wc '199' '<w:vMerge w:val="restart"/>')+(& $wc 'EMS' '')+'</w:tr><w:tr>'+(& $wc '' '<w:vMerge/>')+(& $wc 'Byte1' '')+'</w:tr></w:tbl>'+
 (& $wp '1' '')+'<w:tbl><w:tr>'+(& $wc '205' '')+(& $wc 'OCPP' '')+'</w:tr></w:tbl>'+(& $wp '1' 'note')+'<w:tbl><w:tr>'+(& $wc '300' '')+(& $wc 'other' '')+'</w:tr></w:tbl>'+
 (& $wp 'H2' ($appendix+'5.1: ops'))+'<w:tbl><w:tr>'+(& $wc 'B/it1' '')+(& $wc 'x' '')+(& $wc 'y' '')+'</w:tr></w:tbl>'+(& $wp '1' 'AC')+
 '<w:tbl><w:tr>'+(& $wc '0x01' '')+(& $wc 'open' '')+'</w:tr></w:tbl></w:body></w:document>'
$stylesXml='<?xml version="1.0" encoding="UTF-8"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">'+
 '<w:style w:type="paragraph" w:styleId="1"><w:name w:val="Normal"/></w:style><w:style w:type="paragraph" w:styleId="H2"><w:name w:val="heading 2"/></w:style>'+
 '<w:style w:type="paragraph" w:styleId="T"><w:name w:val="Title"/></w:style></w:styles>'
try{
 $stream=[IO.File]::Create($protocolDocx)
 $archive=New-Object IO.Compression.ZipArchive($stream,[IO.Compression.ZipArchiveMode]::Create)
 foreach($part in @(@('word/document.xml',$documentXml),@('word/styles.xml',$stylesXml))){
  $writer=New-Object IO.StreamWriter($archive.CreateEntry($part[0]).Open(),(New-Object Text.UTF8Encoding($false)))
  $writer.Write($part[1]);$writer.Dispose()
 }
 $archive.Dispose();$stream.Dispose()
 $docx=[Codex.Ble.ProtocolDocument]::Load($protocolDocx)
 if($docx.HasPages -or $docx.Title -ne 'EN+ protocol' -or $docx.Version -ne 'V1.14'){throw 'Word protocol title or version not read.'}
 if(($docx.Sections|ForEach-Object{$_.Number}) -join ',' -ne '1.2,2.1,5.1' -or $docx.FindCommand(0xA6).Number -ne '2.1'){throw 'Word protocol headings were not found.'}
 $docxRows=@($docx.FieldRows($docx.FindCommand(0xA6)))
 if(($docxRows|ForEach-Object{$_.Number+':'+$_.Start+'+'+$_.Length+':'+$_.Name}) -join ',' -ne '1:7+32:card,2:39+1:gun,3:40+4:mode'){throw 'Word protocol table rows were not read.'}
 # The remark column is the protocol's own words for a row; a merged remark reads for every row it spans.
 if(($docxRows|ForEach-Object{$_.Remark}) -join ',' -ne 'shared,shared,x'){throw 'Word protocol row remarks were not read.'}
 $docxHtml=$docx.SectionHtml($docx.FindCommand(0xA6),1)
 if($docxHtml -notmatch 'data-row="1" id="row-1" class="framed"' -or $docxHtml -notmatch 'data-row="0" id="row-0" class=""' -or $docxHtml -notmatch 'rowspan="2"' -or $docxHtml -match '5\.1: ops'){throw 'A Word protocol section must frame its row and keep merged cells.'}
 # Parameter address list 1: a row per address (merged continuation rows belong to the address above), the table going
 # on in a headerless table after an empty paragraph (not after text), each row framed in its section.
 $emsRow=$docx.FindListRow(199)
 if(-not $emsRow -or $emsRow.Name -ne 'EMS' -or $emsRow.Index -ne 1001 -or $docx.FindListRow(1).Index -ne 1000 -or $docx.FindListRow(2) -or $docx.ListSection.Number -ne '2.1'){throw 'Word protocol: parameter address list rows were not read.'}
 if($docx.FindListRow(205).Name -ne 'OCPP' -or $docx.FindListRow(300)){throw 'Word protocol: the list must go on in the table right after it, and stop at text.'}
 $listHtml=$docx.SectionHtml($docx.ListSection,$emsRow.Index)
 if($listHtml -notmatch 'data-row="1001" id="row-1001" class="framed"' -or $listHtml -notmatch 'data-row="1000" id="row-1000" class=""' -or $listHtml -notmatch 'data-row="1002" id="row-1002"'){throw 'Word protocol: the parameter address row must be framed.'}
 # Appendix rows: the n-th table of the appendix, the row by its code ("1" finds "0x01", "Bit1" finds "B/it1"), a bit
 # table's column named, every row frameable.
 $codeRow=$docx.FindAppendixRow('5.1',1,'1');$bitRow=$docx.FindAppendixRow('5.1',0,'Bit1',2)
 if(-not $codeRow -or $codeRow.Name -ne 'open' -or -not $bitRow -or $bitRow.Name -ne 'y' -or $bitRow.Column -ne 2 -or $docx.FindAppendixRow('5.1',0,'Bit2') -or $docx.FindAppendixRow('5.9',0,'1')){throw 'Word protocol: appendix rows were not found by code.'}
 $appendixHtml=$docx.SectionHtml($docx.FindNumber('5.1'),$codeRow.Index)
 if($appendixHtml -notmatch ('data-row="'+$codeRow.Index+'" id="row-'+$codeRow.Index+'" class="framed"') -or $appendixHtml -notmatch ('data-row="'+$bitRow.Index+'"') -or $appendixHtml -notmatch 'data-col="2"'){throw 'Word protocol: an appendix row must be framed in its section.'}
}finally{Remove-Item -LiteralPath $protocolDocx -Force -ErrorAction SilentlyContinue}

# Call chains from source: evchargo files plus a Caro SDK sources jar in a Gradle cache. A call is followed up through a
# wrapper to the Activity method that starts it; a Fragment (the wrapper is on an Activity type) and a call on another
# object ("WifiDialog.x") are not taken; callbacks are found in the SDK and as overrides in the page.
function Write-Text([string]$Path,[string]$Text){New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Path)|Out-Null;[IO.File]::WriteAllText($Path,$Text,(New-Object Text.UTF8Encoding($false)))}
$sourceTemp=Join-Path ([IO.Path]::GetTempPath()) ('ble-sources-test-'+[guid]::NewGuid().ToString('N'))
$savedGradle=$env:GRADLE_USER_HOME
try{
 $app=Join-Path $sourceTemp 'evchargo'
 Write-Text (Join-Path $app 'config.gradle') "def caroVersion = '9.9.9'`n"
 Write-Text (Join-Path $app 'app\src\main\java\x\ActivityBleExt.kt') ("package x`nfun BaseEncryptActivity<*,*>.getChargeModeAction(onSuccess: (Int) -> Unit) {`n    caroMesh.onComplete { }.actionGetPileModeInfo {`n        onSuccess(it)`n    }`n}`n")
 Write-Text (Join-Path $app 'app\src\main\java\x\MoreSettingsActivity.kt') ("package x`nclass MoreSettingsActivity : BaseEncryptActivity<A, B>() {`n    fun syncModeAndCurrent() {`n        getChargeModeAction { mode -> }`n    }`n    override fun onGetPileModeInfoResult(mode: Int?) {`n    }`n}`n")
 Write-Text (Join-Path $app 'app\src\main\java\x\OtherFragment.kt') ("package x`nclass OtherFragment : BaseEncryptFragment<A, B>() {`n    fun load() {`n        getChargeModeAction { }`n    }`n}`n")
 Write-Text (Join-Path $app 'app\src\main\java\x\WifiHelperActivity.kt') ("package x`nclass WifiHelperActivity : BaseEncryptActivity<A, B>() {`n    fun show() {`n        WifiDialog.getChargeModeAction { }`n    }`n}`n")
 $gradle=Join-Path $sourceTemp 'gradle'
 $jarPath=Join-Path $gradle 'caches\modules-2\files-2.1\com.enplus.mesh\caro\9.9.9-SNAPSHOT\0abc\caro-9.9.9-SNAPSHOT-sources.jar'
 New-Item -ItemType Directory -Force -Path (Split-Path -Parent $jarPath)|Out-Null
 $sdk=@{
  'com/enplus/lib/caro/CaroDeviceAction.kt'="package com.enplus.lib.caro`nclass CaroDeviceAction {`n    fun onComplete(mResult: () -> Unit): CaroDeviceAction { return this }`n    open fun actionGetPileModeInfo(onGetPileModeInfoResult: ((action: Int) -> Unit)? = null): CaroDeviceAction {`n        return this`n    }`n}`n"
  'com/enplus/lib/caro/BleAction.kt'="package com.enplus.lib.caro`ninternal class BleAction {`n    internal suspend fun getPileMode(builder: CallBackBuilder) {`n        sendData(CommandSetProduce.getPileModeInfo(), builder)`n    }`n    fun parse() {`n        builder.onGetPileModeInfoResult?.invoke(mode) ?: resultCallBack?.onGetPileModeInfoResult(mode)`n    }`n}`n"
  'com/enplus/lib/caro/v3/CommandSetProduce.kt'="package com.enplus.lib.caro.v3`ninternal object CommandSetProduce {`n    fun getPileModeInfo() : MutableList<ByteArray>{ return mutableListOf() }`n}`n"
  'com/enplus/lib/caro/CallBackBuilder.kt'="package com.enplus.lib.caro`nclass CallBackBuilder {`n    var onGetPileModeInfoResult: ((action: Int) -> Unit)? = null`n}`n"
  'com/enplus/lib/caro/callback/ResultCallBack.kt'="package com.enplus.lib.caro.callback`ninterface ResultCallBack {`n    fun onGetPileModeInfoResult(mode: Int?){}`n}`n"
 }
 $jarStream=[IO.File]::Create($jarPath)
 $jar=New-Object IO.Compression.ZipArchive($jarStream,[IO.Compression.ZipArchiveMode]::Create)
 foreach($name in $sdk.Keys){$writer=New-Object IO.StreamWriter($jar.CreateEntry($name).Open(),(New-Object Text.UTF8Encoding($false)));$writer.Write($sdk[$name]);$writer.Dispose()}
 $jar.Dispose();$jarStream.Dispose()
 $env:GRADLE_USER_HOME=$gradle
 $index=[Codex.Ble.SourceIndex]::Build($app)
 if(-not $index.HasApp -or -not $index.HasSdk){throw 'Sources were not read: '+$index.Summary}
 $call=New-Object Codex.Ble.EvchargoCall
 $call.Api='CaroDeviceAction.actionGetPileModeInfo -> BleAction.getPileMode -> CommandSetProduce.getPileModeInfo';$call.Callers='fixed';$call.Callbacks=''
 $keywords=$null
 $chain=@([Codex.Ble.CallChain]::Evchargo($call,$index,[ref]$keywords))
 $at={param($symbol,$location) @($chain|Where-Object{$_.Symbol -like $symbol -and $_.Location -eq $location}).Count -gt 0}
 if(-not (& $at 'MoreSettingsActivity.syncModeAndCurrent' 'MoreSettingsActivity.kt:4') -or -not (& $at 'ActivityBleExt.getChargeModeAction' 'ActivityBleExt.kt:3')){throw 'The call was not followed up to the Activity method that starts it.'}
 if(@($chain|Where-Object{$_.Symbol -match 'OtherFragment|WifiHelperActivity'}).Count){throw 'A Fragment caller or a call on another object was taken for the Activity wrapper.'}
 if(-not (& $at 'CaroDeviceAction.actionGetPileModeInfo' 'CaroDeviceAction.kt:4') -or -not (& $at 'BleAction.getPileMode' 'BleAction.kt:3') -or -not (& $at 'CommandSetProduce.getPileModeInfo' 'CommandSetProduce.kt:3')){throw 'SDK steps lack their files and lines.'}
 if(-not (& $at '*onGetPileModeInfoResult' 'BleAction.kt:7') -or -not (& $at 'CallBackBuilder.onGetPileModeInfoResult' 'CallBackBuilder.kt:3') -or -not (& $at 'ResultCallBack.onGetPileModeInfoResult*' 'ResultCallBack.kt:3') -or -not (& $at 'MoreSettingsActivity.onGetPileModeInfoResult*' 'MoreSettingsActivity.kt:6')){throw 'The callback chain was not found.'}
 if(@($keywords) -notcontains 'actionGetPileModeInfo' -or @($keywords) -notcontains 'onGetPileModeInfoResult'){throw 'Search words missing.'}
}finally{$env:GRADLE_USER_HOME=$savedGradle;Remove-Item -LiteralPath $sourceTemp -Recurse -Force -ErrorAction SilentlyContinue}

# AI records: one round per typed question, the last text of the round as the answer, the texts before it as the
# process; tool calls, sub-agents and injected skill text are left out; Markdown answers become one-style HTML.
. (Join-Path $root 'dev-tools\ai-records.ps1')
Initialize-AiRecords
$chatDir=Join-Path ([IO.Path]::GetTempPath()) ('ai-records-test-'+[guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path (Join-Path $chatDir '.git') -Force | Out-Null
$chatFile=Join-Path $chatDir 'session-1.jsonl'
$cwd=$chatDir.Replace('\','\\')
$widgetJson='<svg width=\"100%\" viewBox=\"0 0 680 200\" role=\"img\"><title>Unbind flow</title><desc>d</desc><defs><marker id=\"arrow\" orient=\"auto-start-reverse\"><path d=\"M2 1L8 5L2 9\" fill=\"none\" stroke=\"context-stroke\"/></marker></defs><g class=\"c-teal\"><rect x=\"10\" y=\"10\" width=\"100\" height=\"40\"/><text class=\"th\" x=\"60\" y=\"30\" dominant-baseline=\"central\" style=\"fill:var(--text-primary)\">hasActiveOrder</text></g><line class=\"arr\" x1=\"1\" y1=\"1\" x2=\"2\" y2=\"2\" marker-end=\"url(#arrow)\"/></svg>'
$chatLines=@(
 '{"type":"custom-title","customTitle":"Example title","sessionId":"session-1"}',
 ('{"type":"user","turnOrigin":"human","isSidechain":false,"timestamp":"2026-11-20T08:00:00.000Z","cwd":"'+$cwd+'","message":{"role":"user","content":"<command-message>lyycode</command-message>\n<command-name>/lyycode</command-name>\n<command-args>save the answers</command-args>"}}'),
 ('{"type":"user","isMeta":true,"timestamp":"2026-11-20T08:00:01.000Z","cwd":"'+$cwd+'","message":{"role":"user","content":[{"type":"text","text":"Base directory for this skill"}]}}'),
 ('{"type":"assistant","isSidechain":false,"timestamp":"2026-11-20T08:00:05.000Z","cwd":"'+$cwd+'","message":{"role":"assistant","content":[{"type":"text","text":"Reading the files first."},{"type":"tool_use","name":"Read"}]}}'),
 ('{"type":"user","isSidechain":false,"timestamp":"2026-11-20T08:00:06.000Z","cwd":"'+$cwd+'","message":{"role":"user","content":[{"type":"tool_result","content":"file text"}]}}'),
 ('{"type":"assistant","isSidechain":true,"timestamp":"2026-11-20T08:00:07.000Z","cwd":"'+$cwd+'","message":{"role":"assistant","content":[{"type":"text","text":"sub agent text"}]}}'),
 ('{"type":"assistant","isSidechain":false,"timestamp":"2026-11-20T08:01:00.000Z","cwd":"'+$cwd+'","message":{"role":"assistant","content":[{"type":"text","text":"**Done.**\n\n| Code | Result |\n|---|---|\n| 1 | ok<br>fine |"}]}}'),
 ('{"type":"user","turnOrigin":"human","isSidechain":false,"timestamp":"2026-11-20T09:00:00.000Z","cwd":"'+$cwd+'","message":{"role":"user","content":[{"type":"text","text":"second question"},{"type":"image","source":{}}]}}'),
 # A drawing (show_widget) before the answer, written twice with the same id, and a request blob that repeats it.
 ('{"type":"assistant","isSidechain":false,"timestamp":"2026-11-20T09:00:10.000Z","cwd":"'+$cwd+'","message":{"role":"assistant","content":[{"type":"tool_use","id":"toolu_1","name":"mcp__visualize__show_widget","input":{"title":"unbind_flow","widget_code":"'+$widgetJson+'"}}]}}'),
 ('{"type":"assistant","isSidechain":false,"timestamp":"2026-11-20T09:00:11.000Z","cwd":"'+$cwd+'","message":{"role":"assistant","content":[{"type":"tool_use","id":"toolu_1","name":"mcp__visualize__show_widget","input":{"title":"unbind_flow","widget_code":"'+$widgetJson+'"}}]}}'),
 '{"type":"api-request-blob","messages":[{"type":"assistant","content":[{"type":"tool_use","id":"toolu_9","name":"mcp__visualize__show_widget","input":{"title":"x","widget_code":"<svg></svg>"}}]}]}',
 ('{"type":"assistant","isSidechain":false,"timestamp":"2026-11-20T09:00:30.000Z","cwd":"'+$cwd+'","message":{"role":"assistant","content":[{"type":"text","text":"- one\n- two\n\n1. first"}]}}'),
 # A round that ends with a drawing: the drawing belongs to the answer.
 ('{"type":"user","turnOrigin":"human","isSidechain":false,"timestamp":"2026-11-20T10:00:00.000Z","cwd":"'+$cwd+'","message":{"role":"user","content":"draw it"}}'),
 ('{"type":"assistant","isSidechain":false,"timestamp":"2026-11-20T10:00:05.000Z","cwd":"'+$cwd+'","message":{"role":"assistant","content":[{"type":"text","text":"see the drawing"}]}}'),
 ('{"type":"assistant","isSidechain":false,"timestamp":"2026-11-20T10:00:06.000Z","cwd":"'+$cwd+'","message":{"role":"assistant","content":[{"type":"tool_use","id":"toolu_2","name":"mcp__visualize__show_widget","input":{"title":"options","widget_code":"<h2 class=\"sr-only\">Options</h2><p>pick one</p>"}}]}}')
)
[IO.File]::WriteAllLines($chatFile,$chatLines,(New-Object Text.UTF8Encoding($false)))
try{
 $serializer=New-Object System.Web.Script.Serialization.JavaScriptSerializer
 $chat=[Codex.AiRecords.ChatArchive]::ReadTranscript($chatFile,$serializer)
 if($chat.Title -ne 'Example title' -or $chat.Project -ne (Split-Path -Leaf $chatDir) -or $chat.Records.Count -ne 3){throw "AI records: title, project or rounds wrong ($($chat.Title) / $($chat.Project) / $($chat.Records.Count))."}
 $first=$chat.Records[0]
 if($first.Question -ne '/lyycode save the answers' -or $first.Process.Count -ne 1 -or $first.Process[0] -ne 'Reading the files first.' -or $first.Answer -notmatch '^\*\*Done'){throw 'AI records: the first round was not read as question, process and answer.'}
 if($chat.Records[1].Question -notmatch 'second question' -or $chat.Records[1].Question -notmatch '1'){throw 'AI records: a question with a picture lost its text.'}
 $html=[Codex.AiRecords.MarkdownHtml]::Render($first.Answer)
 if($html -notmatch '<b>Done\.</b>' -or $html -notmatch '<th>Code</th>' -or $html -notmatch '<td>ok<br>fine</td>'){throw 'AI records: Markdown table or bold not rendered.'}
 $lists=[Codex.AiRecords.MarkdownHtml]::Render($chat.Records[1].Answer)
 if($lists -ne '<ul><li>one</li><li>two</li></ul><ol><li>first</li></ol>'){throw "AI records: lists rendered wrong: $lists"}
 if([Codex.AiRecords.MarkdownHtml]::Render('<script>x</script>') -match '<script>'){throw 'AI records: raw HTML in an answer must be escaped.'}
 # Codex questions: a marker cut off by a code span, bold that must touch its text, a literal 2**3.
 $bold=[Codex.AiRecords.MarkdownHtml]::Render('only**`CARO_MAX` ** **all devices** , **Result**x and 2**3')
 if($bold -notmatch '<b>all devices</b>' -or $bold -notmatch '<b>Result</b>x' -or $bold -notmatch '<code>CARO_MAX</code>' -or $bold -notmatch '2\*\*3' -or ($bold -replace '2\*\*3','') -match '\*\*'){throw "AI records: bold markers rendered wrong: $bold"}
 if($chat.Machine -ne $env:COMPUTERNAME){throw 'AI records: a session read here must name this computer.'}
 # Drawings: kept once where they were shown, found by their words (not their code), and made readable for IE 11.
 $drawn=$chat.Records[1]
 if($chat.Format -ne [Codex.AiRecords.ChatArchive]::ArchiveFormat -or $drawn.Widgets.Count -ne 1 -or $drawn.Process.Count -ne 1 -or $drawn.Process[0] -ne '[[widget:0]]' -or $drawn.Widgets[0].Name -ne 'unbind_flow' -or $drawn.Widgets[0].Caption -ne 'Unbind flow'){throw "AI records: the drawing before the answer was not kept once in its place ($($drawn.Widgets.Count) / $($drawn.Process -join '|'))."}
 $last=$chat.Records[2]
 if($last.Answer -ne "see the drawing`n`n[[widget:0]]" -or $last.Process.Count -ne 0 -or $last.Widgets[0].Label -ne 'Options' -or $last.Widgets[0].IsSvg){throw "AI records: a drawing after the last text must belong to the answer: $($last.Answer)"}
 $drawnText=[Codex.AiRecords.ChatArchive]::SearchTextOf($drawn,$chat)
 if($drawnText -notmatch 'hasactiveorder' -or $drawnText -notmatch 'unbind flow' -or $drawnText -match 'viewbox' -or $drawnText -match '\[\[widget'){throw "AI records: the search must find a drawing by its words only: $drawnText"}
 $ie=[Codex.AiRecords.WidgetHtml]::ForIe($drawn.Widgets[0].Code)
 if($ie -match 'var\(' -or $ie -match 'dominant-baseline' -or $ie -notmatch 'dy="\.35em"' -or $ie -match 'context-stroke' -or $ie -match 'auto-start-reverse' -or $ie -notmatch 'padding-bottom:29\.4118%' -or $ie -notmatch 'max-width:680px' -or $ie -notmatch 'fill:#1f1f1f'){throw "AI records: the SVG drawing was not made readable for IE: $ie"}
 $ieHtml=[Codex.AiRecords.WidgetHtml]::ForIe('<div style="border:0.5px solid var(--border);color:var(--x-unknown, #123456)"><i class="ti ti-circle-check" aria-hidden="true"></i>ok<i class="ti ti-unknown-icon"></i></div>')
 if($ieHtml -notmatch '1px solid #e6e6e6' -or $ieHtml -notmatch 'color:#123456' -or $ieHtml -notmatch '>✓</i>ok' -or $ieHtml -match 'unknown-icon'){throw "AI records: the HTML drawing was not made readable for IE: $ieHtml"}
 $page=[Codex.AiRecords.WidgetHtml]::Document($drawn.Widgets[0],'Noto Sans SC',$true)
 if($page -notmatch '\.c-teal>rect' -or $page -notmatch 'svg \.arr\{stroke:#8f8f8f' -or $page -notmatch '<title>Unbind flow</title>'){throw 'AI records: the drawing page lacks the diagram classes or its title.'}

 # Archives are gzip files in <records>\sessions, swapped in whole; the sync status comes from the notes backend.
 $previousRoot=$env:TNOTES_AI_RECORDS
 $env:TNOTES_AI_RECORDS=Join-Path $chatDir 'records'
 try{
  if([Codex.AiRecords.ChatArchive]::ArchiveRoot -ne (Join-Path $env:TNOTES_AI_RECORDS 'sessions')){throw 'AI records: TNOTES_AI_RECORDS is not used.'}
  [void][IO.Directory]::CreateDirectory([Codex.AiRecords.ChatArchive]::ArchiveRoot)
  [Codex.AiRecords.ChatArchive]::WriteArchive($chat,$serializer)
  [Codex.AiRecords.ChatArchive]::WriteArchive($chat,$serializer)
  $stored=[Codex.AiRecords.ChatArchive]::ArchivePath('session-1')
  $bytes=[IO.File]::ReadAllBytes($stored)
  if($bytes[0] -ne 0x1f -or $bytes[1] -ne 0x8b){throw 'AI records: the archive is not gzip-compressed.'}
  if(@(Get-ChildItem -LiteralPath ([Codex.AiRecords.ChatArchive]::ArchiveRoot) -File).Count -ne 1){throw 'AI records: writing an archive left temporary files.'}
  $back=[Codex.AiRecords.ChatArchive]::ReadArchive($stored,$serializer)
  if($back.Format -ne 2 -or $back.Records[1].Widgets.Count -ne 1 -or $back.Records[1].Widgets[0].Code -ne $drawn.Widgets[0].Code){throw 'AI records: the archive lost the drawings or its format.'}
  if($back.Records.Count -ne 3 -or $back.Records[0].Answer -ne $first.Answer -or $back.Title -ne 'Example title' -or $back.Machine -ne $env:COMPUTERNAME){throw 'AI records: the compressed archive did not read back the same.'}
  [Codex.AiRecords.ChatArchive]::RequestSync()
  if(-not (Test-Path -LiteralPath ([Codex.AiRecords.ChatArchive]::SyncRequestPath))){throw 'AI records: the sync request file was not written.'}
  if([Codex.AiRecords.ChatArchive]::SyncChanges() -ne 0){throw 'AI records: no status file should mean nothing downloaded.'}
  [IO.File]::WriteAllText([Codex.AiRecords.ChatArchive]::SyncStatusPath,'{"state":"ok","updated":"2026-11-21T06:30:00.000Z","downloaded":2,"codex":1,"stored":530000}')
  if([Codex.AiRecords.ChatArchive]::SyncText() -notmatch ' 518 KB' -or [Codex.AiRecords.ChatArchive]::SyncChanges() -ne 3){throw 'AI records: the sync status was not read.'}
  [IO.File]::WriteAllText([Codex.AiRecords.ChatArchive]::SyncStatusPath,'{"state":"off","message":"server-old","updated":"2026-11-21T06:30:00.000Z","lastSuccess":null}')
  if([Codex.AiRecords.ChatArchive]::SyncText() -ne 'server-old'){throw 'AI records: a sync problem must be shown as the backend wrote it.'}
  # 重点收藏: favorites.json beside the archives (never synced), tags cleaned, found again after loading.
  if(([Codex.AiRecords.ChatFavorites]::Parse('蓝牙，流程、#解绑  蓝牙 ＃流程') -join '|') -ne '蓝牙|流程|解绑'){throw 'AI records: tags are not split and cleaned.'}
  $favorites=New-Object Codex.AiRecords.ChatFavoriteList
  $loaded=[Codex.AiRecords.ChatRecord[]]@($back.Records|ForEach-Object{$_.Session='session-1';$_})
  [Codex.AiRecords.ChatFavorites]::SetTags($favorites,$loaded[2],[string[]]@('#流程图','解绑','流程图'))
  if(-not [Codex.AiRecords.ChatFavorites]::Toggle($favorites,$loaded[0])){throw 'AI records: starring a round must make it a favorite.'}
  [Codex.AiRecords.ChatFavorites]::Save($favorites)
  if([Codex.AiRecords.ChatFavorites]::FilePath -ne (Join-Path $env:TNOTES_AI_RECORDS 'favorites.json')){throw 'AI records: favorites must live beside the archives.'}
  $again=[Codex.AiRecords.ChatFavorites]::Load()
  foreach($record in $loaded){$record.Starred=$false;$record.Tags.Clear()}
  [Codex.AiRecords.ChatFavorites]::Apply($again,$loaded)
  if($again.Items.Count -ne 2 -or -not $loaded[2].Starred -or ($loaded[2].Tags -join '|') -ne '流程图|解绑' -or -not $loaded[0].Starred -or $loaded[0].Tags.Count -ne 0 -or $loaded[1].Starred){throw 'AI records: favorites did not read back onto their rounds.'}
  $tagCounts=([Codex.AiRecords.ChatFavorites]::AllTags($again)|ForEach-Object{$_.Key+'='+$_.Value}) -join ','
  if($tagCounts -notmatch '^(流程图=1,解绑=1|解绑=1,流程图=1)$'){throw "AI records: the tag counts are wrong: $tagCounts"}
  if([Codex.AiRecords.ChatFavorites]::Toggle($again,$loaded[2]) -or $loaded[2].Starred -or $loaded[2].Tags.Count -ne 0 -or $again.Items.Count -ne 1){throw 'AI records: unstarring must drop the favorite and its tags.'}
  # 加入题库: bank.json beside them, read by the notes backend (desktop-rust\notes\src\bank.rs).
  $picks=[Codex.AiRecords.ChatBank]::Load()
  if(-not [Codex.AiRecords.ChatBank]::Toggle($picks,$loaded[0]) -or -not [Codex.AiRecords.ChatBank]::Toggle($picks,$loaded[1])){throw 'AI records: a round was not picked for the question bank.'}
  if([Codex.AiRecords.ChatBank]::Toggle($picks,$loaded[1])){throw 'AI records: picking a round again must take it back.'}
  $saved=[IO.File]::ReadAllText((Join-Path $env:TNOTES_AI_RECORDS 'bank.json'))|ConvertFrom-Json
  if(@($saved.Items).Count -ne 1 -or $saved.Items[0].Session -ne 'session-1' -or $saved.Items[0].QuestionTicks -ne $loaded[0].QuestionTicks){throw 'AI records: bank.json does not name the picked round.'}
  if([Codex.AiRecords.ChatFavorites]::Load().Items.Count -ne 2){throw 'AI records: picks for the question bank must leave the favorites alone.'}
  if(@(Get-ChildItem -LiteralPath $env:TNOTES_AI_RECORDS -Filter '*.tmp').Count -ne 0){throw 'AI records: saving favorites left a temporary file.'}
 }finally{$env:TNOTES_AI_RECORDS=$previousRoot}
}finally{Remove-Item -LiteralPath $chatDir -Recurse -Force -ErrorAction SilentlyContinue}

# The AI records sync (notes backend) between two computers through a fake server.
& node --no-warnings (Join-Path $root 't-notes\tests\ai_sync_test.cjs')
if($LASTEXITCODE -ne 0){throw 'AI records sync test failed.'}
# Grammar lessons (grammar.cjs): taken from archives, published as books, merged, and read the phone's way.
& node --no-warnings (Join-Path $root 't-notes\tests\grammar_test.cjs')
if($LASTEXITCODE -ne 0){throw 'Grammar lessons test failed.'}
# Codex conversations exported from databases shaped like Codex's own.
& node --no-warnings (Join-Path $root 't-notes\tests\codex_records_test.cjs')
if($LASTEXITCODE -ne 0){throw 'Codex records test failed.'}

# Network log (HttpLog lines of mvvmBase's LogInterceptor): lines cut into 110-character pieces, a response paired by
# its thread although its md5 differs, a call that failed, calls whose response never came, a form body, and the
# window fed the same lines.
. (Join-Path $root 'dev-tools\net-log.ps1')
Initialize-NetLog
$bar=[string][char]0x2502;$dash=[string][char]0x2500
$netLines=New-Object System.Collections.Generic.List[string]
$script:netKey=0
function Add-NetBox([string]$Time,[string]$Thread,[string]$Kind,[string]$Md5,[string[]]$Logical,[switch]$WholeFirst){
 $tag="HttpLog-$Kind-$Md5"
 $netLines.Add("12-04 $Time  8154  $Thread D ${tag}:    "+[char]0x250C+($dash*6)+" $Kind "+($dash*20))
 for($n=0;$n -lt $Logical.Count;$n++){
  $text=$Logical[$n];$size=if($WholeFirst -and $n -eq 0){[Math]::Max(1,$text.Length)}else{110}
  for($i=0;$i -le [Math]::Floor($text.Length/$size);$i++){
   $s=$i*$size;$piece=$text.Substring($s,[Math]::Min($text.Length,$s+$size)-$s)
   $netLines.Add("12-04 $Time  8154  $Thread D "+@('-A-','-R-','-M-','-S-')[$script:netKey++ % 4]+"${tag}: $bar $piece")
  }
 }
 $netLines.Add("12-04 $Time  8154  $Thread D ${tag}:    "+[char]0x2514+($dash*30))
}
$longUrl='https://example.com/api/v1/items?x=1&name='+('n'*120)
$longValue='v'*150
$headerUp=[string][char]0x250C+' ';$headerMid=[string][char]0x251C+' ';$headerDown=[string][char]0x2514+' '
Add-NetBox '10:00:01.000' '300' 'Request' 'a1' @("URL: $longUrl",'','Method: @POST','','Headers:',($headerUp+'token: t'),($headerMid+'fromApp: Test'),$headerDown,'','','Body:','{',"    `"long`": `"$longValue`",",'    "n": 1','}') -WholeFirst
Add-NetBox '10:00:01.200' '301' 'Request' 'c3' @('URL: https://example.com/api/v1/slow','','Method: @GET','','Headers:',($headerUp+'token: t'),$headerDown) -WholeFirst
Add-NetBox '10:00:01.300' '300' 'Response' 'b2' @("URL: $longUrl",'','/api/v1/items - is success : true - Received in: 156ms','','Status Code: 200 / OK','','Headers:',($headerUp+'token: t'),($headerDown+'Content-Type: application/json'),'','','Body:','{','    "name": "café \/ x",','    "count": 3','}')
$netLines.Add('12-04 10:00:02.000  8154  301 D Http Error: %s: timeout')
Add-NetBox '10:00:03.000' '302' 'Request' 'd4' @('URL: https://example.com/first','','Method: @GET') -WholeFirst
Add-NetBox '10:00:04.000' '302' 'Request' 'e5' @('URL: https://example.com/second','','Method: @GET') -WholeFirst
Add-NetBox '10:00:05.000' '303' 'Request' 'f6' @('URL: https://example.com/login','','Method: @POST','','Body:','user=a b&push=x:y') -WholeFirst
$netParser=New-Object Codex.NetLog.NetLogParser('test')
$netCalls=New-Object System.Collections.Generic.List[object]
foreach($line in $netLines){foreach($call in $netParser.Feed($line)){if(-not $netCalls.Contains($call)){$netCalls.Add($call)}}}
foreach($call in $netParser.EndOfLog()){if(-not $netCalls.Contains($call)){$netCalls.Add($call)}}
if($netCalls.Count -ne 5){throw "Network log: expected 5 calls, got $($netCalls.Count)."}
$items=$netCalls|Where-Object{$_.Url -eq $longUrl}
if(@($items).Count -ne 1 -or $items.State -ne 'Success' -or $items.StatusCode -ne 200 -or $items.ElapsedMs -ne 156 -or $items.Method -ne 'POST'){throw 'Network log: the request and its response on thread 300 were not paired.'}
if($items.Response.Url -ne $longUrl){throw 'Network log: a response URL cut into 110-character pieces was not joined.'}
if($items.Request.Headers.Count -ne 2 -or $items.Request.Headers[1].Name -ne 'fromApp' -or $items.Response.Headers.Count -ne 2){throw 'Network log: headers were not read.'}
$requestJson=[Codex.NetLog.JsonText]::Parse($items.Request.Body)
if($null -eq $requestJson -or $requestJson.Children[0].Text -ne $longValue){throw 'Network log: a body line longer than 110 characters was not joined.'}
$pretty=[Codex.NetLog.JsonText]::Pretty($items.Response.Body)
if($pretty -notmatch [regex]::Escape('"name": "caf'+[char]0xE9+' / x"') -or $pretty -notmatch '(?m)^  "count": 3$'){throw "Network log: the response JSON was not formatted: $pretty"}
$curl=[Codex.NetLog.Curl]::Command($items)
if($curl -notmatch '^curl -X POST ' -or $curl -notmatch [regex]::Escape("-H 'token: t'") -or $curl -notmatch [regex]::Escape("--data-raw '{`"long`":`"$longValue`",`"n`":1}'")){throw "Network log: curl command wrong: $curl"}
$query=[Codex.NetLog.FormBody]::Query($longUrl)
if($query.Count -ne 2 -or $query[0].Name -ne 'x' -or $query[0].Value -ne '1'){throw 'Network log: the query string was not read.'}
$slow=$netCalls|Where-Object{$_.Url -like '*/slow'}
if($slow.State -ne 'Error' -or $slow.Error -ne 'timeout'){throw "Network log: the failed call was not marked ($($slow.State) $($slow.Error))."}
$first=$netCalls|Where-Object{$_.Url -like '*/first'};$second=$netCalls|Where-Object{$_.Url -like '*/second'}
if($first.State -ne 'NoResponse' -or $second.State -ne 'NoResponse'){throw 'Network log: calls without a response were not marked.'}
$login=$netCalls|Where-Object{$_.Url -like '*/login'}
if([Codex.NetLog.FormBody]::Lines($login.Request.Body) -ne "user = a b`npush = x:y"){throw 'Network log: the form body was not split into fields.'}
if($null -ne [Codex.NetLog.JsonText]::Parse('{"a":1} trailing') -or $null -ne [Codex.NetLog.JsonText]::Parse('{"a":')){throw 'Network log: broken JSON must not count as JSON.'}
# The same lines in logcat's epoch format (live capture) give the same calls.
$epochLines=@($netLines|ForEach-Object{$_ -replace '^12-04 10:00:(\d\d)\.(\d+)','  17648064${1}.${2}000'})
$epochParser=New-Object Codex.NetLog.NetLogParser('epoch')
$epochCalls=New-Object System.Collections.Generic.List[object]
foreach($line in $epochLines){foreach($call in $epochParser.Feed($line)){if(-not $epochCalls.Contains($call)){$epochCalls.Add($call)}}}
if($epochCalls.Count -ne 5 -or -not ($epochCalls|Where-Object{$_.State -eq 'Success' -and $_.Response.Url -eq $longUrl})){throw 'Network log: the epoch format was not read the same way.'}
# HTTP 200 with "result": false is a failure, with the interface's own code; "result": true is not.
$refused=New-Object Codex.NetLog.Exchange
$refused.StatusCode=200;$refused.Response=New-Object Codex.NetLog.HttpPart
$refused.Response.Body='{"result":false,"code":7039,"message":"no"}'
if($refused.State -ne 'HttpFailure' -or $refused.Refusal -ne '7039' -or -not $refused.Failed){throw 'Network log: "result": false must count as a failure.'}
$accepted=New-Object Codex.NetLog.Exchange
$accepted.StatusCode=200;$accepted.Response=New-Object Codex.NetLog.HttpPart
$accepted.Response.Body='{"result":true,"code":2000,"data":{"result":false}}'
if($accepted.State -ne 'Success' -or $null -ne $accepted.Refusal){throw 'Network log: "result": true was taken for a failure.'}

# WebSocket log (WSManager through LogUtils): messages paired by msgId, a push cut into two boxes joined, what changed
# since the push before, connection events, and one time line with the HTTP calls.
$wsLines=New-Object System.Collections.Generic.List[string]
function Add-WsBox([string]$Time,[string]$Thread,[string[]]$Text,[switch]$Rest){
 $head="12-04 $Time  8154  $Thread E WSManager: "
 $wsLines.Add($head+' ')
 $wsLines.Add($head+[char]0x250C+($dash*20))
 if(-not $Rest){$wsLines.Add($head+"$bar main, com.pway.baselibrary.network.webSocket.WSManager.send(WSManager.kt:189)");$wsLines.Add($head+[char]0x251C+([string][char]0x2504*20))}
 foreach($line in $Text){$wsLines.Add($head+"$bar $line")}
 $wsLines.Add($head+[char]0x2514+($dash*20))
}
function Add-WsReceived([string]$Time,[string]$Json,[int]$Cut=0){
 $first=if($Cut){$Json.Substring(0,$Cut)}else{$Json}
 Add-WsBox $Time '400' @('args[0] = WSManager',"args[1] = 客户端收到消息:$first")
 if($Cut){Add-WsBox $Time '400' @($Json.Substring($Cut)) -Rest}
}
Add-WsBox '10:00:00.100' '8154' @('args[0] = WSManager','args[1] = mWbSocketUrl=ws://example.com:54408/')
Add-WsBox '10:00:00.100' '8154' @('retry connect --> 5')
Add-WsBox '10:00:00.160' '400' @('args[0] = WSManager','args[1] = 连接成功！')
Add-WsBox '10:00:01.100' '8154' @('send --> {"actionId":"syncCurrentCp","msgType":"req","msgId":"q1","data":{"cpId":"SN1","connectorNum":1}}')
Add-WsReceived '10:00:01.150' '{"actionId":"syncCurrentCp","msgType":"resp","msgId":"q1","data":{"cpId":"SN1","status":"Accepted"}}'
Add-WsReceived '10:00:03.200' '{"actionId":"syncCpInfo","msgType":"req","msgId":"p1","data":{"cpId":"SN1","connectorNum":1,"runStatus":"Charging","chargingData":{"energy":0.10,"soc":0}}}' -Cut 90
Add-WsBox '10:00:03.205' '8154' @('send --> {"actionId":"syncCpInfo","msgType":"resp","msgId":"p1","data":null}')
Add-WsReceived '10:00:07.000' '{"actionId":"syncCpInfo","msgType":"req","msgId":"p2","data":{"cpId":"SN1","connectorNum":1,"runStatus":"Preparing","chargingData":{"energy":0.100,"soc":5}}}'
Add-WsBox '10:00:08.000' '8154' @('isReceivePong : true')
Add-WsBox '10:00:08.001' '8154' @('send --> {"actionId":"heartBeat","msgType":"req","msgId":"h1","data":null}')
Add-WsReceived '10:00:08.020' '{"actionId":"heartBeat","msgType":"resp","msgId":"h1","data":null}'
Add-WsBox '10:00:09.000' '8154' @('send --> {"actionId":"syncCurrentCp","msgType":"req","msgId":"q2","data":{"cpId":"SN1","connectorNum":1}}')
Add-WsBox '10:00:09.500' '400' @('args[0] = WSManager','args[1] = onFailure！Connection reset')
Add-WsBox '10:00:20.000' '8154' @('retry connect --> 4')
Add-WsBox '10:00:20.100' '401' @('args[0] = WSManager','args[1] = 连接成功！')
Add-WsBox '10:00:30.000' '401' @('args[0] = WSManager','args[1] = onFailure！Socket closed')
$wsParser=New-Object Codex.NetLog.SocketLogParser('test')
$wsItems=New-Object System.Collections.Generic.List[object]
foreach($line in $wsLines){foreach($call in $wsParser.Feed($line)){if(-not $wsItems.Contains($call)){$wsItems.Add($call)}}}
foreach($call in $wsParser.EndOfLog()){if(-not $wsItems.Contains($call)){$wsItems.Add($call)}}
$wsNames=($wsItems|ForEach-Object{"$($_.Socket):$($_.Action)"}) -join ','
if($wsNames -ne 'Link:已连接,Sent:syncCurrentCp,Received:syncCpInfo,Received:syncCpInfo,Sent:heartBeat,Sent:syncCurrentCp,Link:连接断开,Link:已连接,Link:App 断开连接'){throw "WebSocket log: wrong messages: $wsNames"}
if($wsItems[0].ElapsedMs -ne 60 -or $wsItems[0].Url -ne 'ws://example.com:54408/'){throw 'WebSocket log: the connection lost its time or address.'}
if($wsItems[1].ElapsedMs -ne 50 -or $wsItems[1].Note -ne 'Accepted' -or $wsItems[1].State -ne 'Success'){throw 'WebSocket log: the answer was not paired by msgId.'}
if($wsItems[2].Response.Partial -or $null -eq [Codex.NetLog.JsonText]::Parse($wsItems[2].Response.Body) -or $wsItems[2].ElapsedMs -ne 5 -or $null -eq $wsItems[2].Request -or $null -ne $wsItems[2].Changes){throw 'WebSocket log: the push cut into two boxes was not joined and answered.'}
$wsChanges=($wsItems[3].Changes|ForEach-Object{"$($_.Path) $($_.Old)>$($_.New)"}) -join ','
if($wsChanges -ne 'runStatus Charging>Preparing,chargingData.soc 0>5'){throw "WebSocket log: wrong changes: $wsChanges"}
$wsPretty=[Codex.NetLog.JsonText]::Pretty($wsItems[3].Response.Body)
$wsMarked=($wsItems[3].Marks|ForEach-Object{$wsPretty.Substring($_.Start,$_.Length)}) -join '|'
if($wsMarked -ne '"runStatus": "Preparing",|"soc": 5'){throw "WebSocket log: the wrong text is marked as changed: $wsMarked"}
if(-not $wsItems[4].Heartbeat -or $null -eq $wsParser.LastHeartbeat){throw 'WebSocket log: the heartbeat was not recognised.'}
if($wsItems[5].State -ne 'NoResponse' -or -not $wsItems[5].Failed){throw 'WebSocket log: a message without an answer must count as failed when the connection breaks.'}
if($wsItems[6].Error -ne 'Connection reset' -or $wsItems[7].Note -ne '第 1 次重试' -or $wsItems[8].Failed -or $wsParser.Connected -ne $false){throw 'WebSocket log: connection events are wrong.'}
if([Codex.Combined.FlowParser] -as [type] -and [Codex.Combined.FlowParser]::Relevant($wsLines[1])){throw 'WebSocket lines must not reach the combined log.'}

# Search history: newest first, no case-only duplicates, at most 20, kept on disk.
$netHistory=Join-Path ([IO.Path]::GetTempPath()) ('net-history-'+[guid]::NewGuid().ToString('N')+'.txt')
[Codex.NetLog.NetLogWindow]::HistoryFile=$netHistory
[Codex.NetLog.NetLogWindow]::RememberSearch('  login  ')
[Codex.NetLog.NetLogWindow]::RememberSearch('rate')
[Codex.NetLog.NetLogWindow]::RememberSearch('LOGIN')
[Codex.NetLog.NetLogWindow]::RememberSearch('   ')
$remembered=[Codex.NetLog.NetLogWindow]::SearchHistory
if($remembered.Count -ne 2 -or $remembered[0] -ne 'LOGIN' -or $remembered[1] -ne 'rate'){throw "Network log: search history wrong: $($remembered -join ', ')"}
1..30|ForEach-Object{[Codex.NetLog.NetLogWindow]::RememberSearch("term$_")}
[Codex.NetLog.NetLogWindow]::HistoryFile=$netHistory
$remembered=[Codex.NetLog.NetLogWindow]::SearchHistory
if($remembered.Count -ne 20 -or $remembered[0] -ne 'term30' -or $remembered[19] -ne 'term11'){throw "Network log: search history not capped at 20 or not kept on disk: $($remembered -join ', ')"}
[Codex.NetLog.NetLogWindow]::ClearSearchHistory()
if([Codex.NetLog.NetLogWindow]::SearchHistory.Count -ne 0){throw 'Network log: search history not cleared.'}

# The window, off screen: the imported calls are listed newest first, numbered in the order they came in.
$netOwner=New-Object System.Windows.Forms.Form
$netOwner.ShowInTaskbar=$false;$netOwner.StartPosition='Manual';$netOwner.Location=New-Object System.Drawing.Point(-30000,-30000)
$netOwner.Show()
try{
 [Codex.NetLog.NetLogWindow]::Prepare=[Action[System.Windows.Forms.Form]]{param($w) $w.Opacity=0;$w.ShowInTaskbar=$false}
 $netWindow=[Codex.NetLog.NetLogWindow]::Open($netOwner,'','','','evchargo')
 if($null -ne $netWindow.Owner){throw 'The network log window must stand on its own, not go away with the dev tools.'}
 $netWindow.Location=New-Object System.Drawing.Point(-30000,-30000)
 $netWindow.ImportLog($netLines.ToArray(),'test.log')
 [System.Windows.Forms.Application]::DoEvents()
 $listed=$netWindow.ShownCalls
 if($listed.Count -ne 5 -or $listed[0].Url -ne 'https://example.com/login' -or $listed[4].Url -ne $longUrl){throw 'Network log window: imported calls not listed newest first.'}
 if($listed[0].Id -ne 5 -or $listed[4].Id -ne 1){throw "Network log window: calls not numbered 1-5 in the order they came in ($($listed[4].Id) .. $($listed[0].Id))."}
 # Pauses while typing: only the last search that found something stays in the history.
 $netFlags=[Reflection.BindingFlags]'NonPublic,Instance'
 $netSearch=$netWindow.GetType().GetField('search',$netFlags).GetValue($netWindow)
 $netTyped=$netWindow.GetType().GetMethod('RememberTyped',$netFlags)
 foreach($text in 'exam','example.com/log','zzz-nothing'){$netSearch.Text=$text;[void]$netTyped.Invoke($netWindow,$null)}
 $remembered=[Codex.NetLog.NetLogWindow]::SearchHistory
 if($remembered.Count -ne 1 -or $remembered[0] -ne 'example.com/log'){throw "Network log window: typing did not leave just the last search with results in the history: $($remembered -join ', ')"}
 $netSearch.Text=''
 # Find in the picked call only: its header lists and bodies; a place in collapsed headers opens them.
 $netList=$netWindow.GetType().GetField('list',$netFlags).GetValue($netWindow)
 $netList.SelectedIndex=4
 $netFind=$netWindow.GetType().GetField('find',$netFlags).GetValue($netWindow)
 $netShow=$netWindow.GetType().GetMethod('ShowCall',$netFlags)
 $netSelected=$netWindow.GetType().GetField('selected',$netFlags)
 $netHitsField=$netWindow.GetType().GetField('hits',$netFlags)
 function Find-InCall([string]$Text){$netFind.Text=$Text;[void]$netShow.Invoke($netWindow,@($netSelected.GetValue($netWindow)));return ,$netHitsField.GetValue($netWindow)}
 $netHits=Find-InCall 'token'
 $netInHeaders=@($netHits|Where-Object{$_.GetType().GetField('InHeaders').GetValue($_)}).Count
 if($netHits.Count -ne 2 -or $netInHeaders -ne 2){throw "Network log window: 'token' should be found in both header lists of the picked call, got $($netHits.Count)."}
 $netRequestView=$netWindow.GetType().GetField('requestView',$netFlags).GetValue($netWindow)
 if(-not $netRequestView.GetType().GetField('headersOpen',$netFlags).GetValue($netRequestView)){throw 'Network log window: a find in the request headers did not open them.'}
 $netHits=Find-InCall 'COUNT'
 if($netHits.Count -ne 1 -or $netHits[0].GetType().GetField('InHeaders').GetValue($netHits[0])){throw "Network log window: 'COUNT' should be found once in the response body (case ignored), got $($netHits.Count)."}
 $netHits=Find-InCall 'login'
 if($netHits.Count -ne 0 -or $netWindow.GetType().GetField('findCount',$netFlags).GetValue($netWindow).Text.Length -eq 0){throw 'Network log window: a word of another call must not be found in the picked one.'}
 $netFind.Text=''
 # WebSocket beside HTTP: one time line, newest first, at most a second apart in a row; heartbeats only when asked for.
 # The column is off when the window opens: calls only, the messages are kept and show as soon as the switch is ticked.
 $netShowSockets=$netWindow.GetType().GetField('showSockets',$netFlags).GetValue($netWindow)
 $netWindow.ImportLog($wsLines.ToArray(),'ws.log')
 if($netShowSockets.Checked -or $netWindow.ShownCalls.Count -ne 5 -or $netWindow.ShownSockets.Count -ne 0 -or $netWindow.ShownRows.Count -ne 5){throw "Network log window: WebSocket messages must stay hidden until asked for, got $($netWindow.ShownSockets.Count) in $($netWindow.ShownRows.Count) rows."}
 $netShowSockets.Checked=$true
 if($netWindow.ShownCalls.Count -ne 5 -or $netWindow.ShownSockets.Count -ne 8){throw "Network log window: expected 5 calls and 8 messages, got $($netWindow.ShownCalls.Count) and $($netWindow.ShownSockets.Count)."}
 $netRows=($netWindow.ShownRows|ForEach-Object{$(if($_.Call){$_.Call.Url -replace '^.*/|\?.*$',''}else{'-'})+'+'+$(if($_.Socket){$_.Socket.Started.ToString('ss.f')}else{'-'})}) -join ' '
 if($netRows -ne '-+30.0 -+20.0 -+09.5 -+09.0 -+07.0 login+- second+03.2 first+- slow+01.1 items+00.1'){throw "Network log window: the two columns are not on one time line: $netRows"}
 $netPick=$netWindow.GetType().GetMethod('PickRow',$netFlags)
 [void]$netPick.Invoke($netWindow,@(4,1))
 $netResponseView=$netWindow.GetType().GetField('responseView',$netFlags).GetValue($netWindow)
 $netBody=$netResponseView.GetType().GetField('text',$netFlags).GetValue($netResponseView)
 if($netSelected.GetValue($netWindow).Note -ne 'Preparing' -or $netBody.Text -notmatch '"runStatus": "Preparing"' -or $netWindow.GetType().GetField('url',$netFlags).GetValue($netWindow).Text -notmatch 'runStatus Charging → Preparing'){throw 'Network log window: the picked push does not show its content and changes.'}
 [void]$netPick.Invoke($netWindow,@(8,0))
 if($netSelected.GetValue($netWindow).Url -notlike '*/slow'){throw 'Network log window: a call beside a message could not be picked.'}
 $netWindow.GetType().GetField('heartbeats',$netFlags).GetValue($netWindow).Checked=$true
 if($netWindow.ShownSockets.Count -ne 9){throw 'Network log window: the heartbeats do not show when asked for.'}
 $netWindow.GetType().GetField('heartbeats',$netFlags).GetValue($netWindow).Checked=$false
 $netWindow.GetType().GetField('failedOnly',$netFlags).GetValue($netWindow).Checked=$true
 if($netWindow.ShownSockets.Count -ne 2){throw "Network log window: only-failed should leave the break and the unanswered message, got $($netWindow.ShownSockets.Count)."}
 $netWindow.GetType().GetField('failedOnly',$netFlags).GetValue($netWindow).Checked=$false
 # Switched off with a message picked: the newest call is shown instead.
 [void]$netPick.Invoke($netWindow,@(4,1))
 $netShowSockets.Checked=$false
 if($netWindow.ShownRows.Count -ne 5 -or $netSelected.GetValue($netWindow) -ne $netWindow.ShownCalls[0]){throw 'Network log window: switching WebSocket off must go back to the newest call.'}
 $netWindow.Close()
}finally{[Codex.NetLog.NetLogWindow]::Prepare=$null;$netOwner.Close();Remove-Item -LiteralPath $netHistory -ErrorAction SilentlyContinue}

# Combined log: the BLE round trip (frame sent at epoch 1795143070.545) and the network calls moved around it (01.000 -> 1795143069.000)
# in one flow, ordered by time although fed BLE first; HttpLog lines never reach the BLE parser.
. (Join-Path $root 'dev-tools\combined-log.ps1')
Initialize-CombinedLog
$mixSecond=[regex]'^12-04 10:00:(\d\d)\.(\d+)'
$mixNet=@($netLines|ForEach-Object{$mixSecond.Replace($_,[Text.RegularExpressions.MatchEvaluator]{param($m) '  '+(1795143068+[int]$m.Groups[1].Value)+'.'+$m.Groups[2].Value+'000'})})
$mixLines=@($logcatLines)+$mixNet
if(-not [Codex.Combined.FlowParser]::Relevant($logcatLines[0]) -or -not [Codex.Combined.FlowParser]::Relevant($mixNet[0]) -or [Codex.Combined.FlowParser]::Relevant('  1795143070.100000  8177  8177 D OtherTag: hello')){throw 'Combined log: the live capture must keep exactly the BLE and HttpLog lines.'}
$flow=New-Object Codex.Combined.FlowParser([Codex.Ble.BleProject]::Octopus,'mix.log')
$mixSteps=New-Object System.Collections.Generic.List[object]
foreach($line in $mixLines){foreach($step in $flow.Feed($line)){if(-not $mixSteps.Contains($step)){$mixSteps.Add($step)}}}
foreach($step in $flow.EndOfLog()){if(-not $mixSteps.Contains($step)){$mixSteps.Add($step)}}
$mixOrdered=@($mixSteps|Sort-Object SortTime,Order)
$mixKinds=($mixOrdered|ForEach-Object{[string]$_.Kind}) -join ','
if($mixOrdered.Count -ne 6 -or $mixKinds -ne 'Net,Net,Ble,Net,Net,Net'){throw "Combined log: expected network, network, BLE, then three network steps by time, got $mixKinds."}
$mixBle=$mixOrdered[2]
if($mixBle.Ble.State -ne 'Success' -or $mixBle.Title -ne $mixBle.Ble.Send.Function -or $mixBle.Time.Millisecond -ne 545){throw 'Combined log: the BLE step lost its round trip, name or time.'}
$mixBleText=[Codex.Combined.FlowText]::Detail($mixBle).Text
if($mixBleText -notmatch 'APP → 设备' -or $mixBleText -notmatch '设备 → APP' -or $mixBleText -notmatch '(?m)^解析过程$' -or $mixBleText -notmatch '一、帧结构与校验' -or $mixBleText -notmatch '二、逐字段解析' -or $mixBleText -notmatch 'BleClient\.enableAteMode'){throw "Combined log: the BLE step's detail must show both frames' 解析过程 and the caller: $mixBleText"}
# The 解析过程 is the Bluetooth tool's own text; the round trip is said once for both frames.
foreach($mixFrame in @(@($mixBle.Ble.Send,$false),@($mixBle.Ble.Receive,$true))){
 $mixToolLines=@(([Codex.Ble.AnalyzerWindow]::ParseSteps($mixBle.Ble,$mixFrame[0],$mixFrame[1],$null) -split "`r`n")|Select-Object -Skip 1|Where-Object{$_ -and $_ -notmatch '^往返耗时'})
 foreach($mixLine in $mixToolLines){if(-not $mixBleText.Contains($mixLine)){throw "Combined log: the BLE step's 解析过程 is missing a line of the Bluetooth tool's: $mixLine"}}
}
if(([regex]::Matches($mixBleText,'往返耗时：接收')).Count -ne 1){throw 'Combined log: the round trip must be worked out once in the BLE step.'}
$mixItemsText=[Codex.Combined.FlowText]::Detail($mixOrdered[0]).Text
if($mixItemsText -notmatch '(?m)^  "count": 3$' -or $mixItemsText -notmatch 'token: t' -or $mixItemsText -notmatch [regex]::Escape($longUrl)){throw "Combined log: the network step's detail must show the formatted response and the headers: $mixItemsText"}
if(@([Codex.Combined.FlowText]::RawLines($mixBle)).Count -ne $logcatLines.Count){throw 'Combined log: the BLE step must keep all of its log lines for its own tool.'}
# logcat threadtime has no year: the BLE step still gets its time.
$mixNoYear=@($logcatLines|ForEach-Object{$_ -replace '^\s*1795143070\.(\d{3})000','12-04 10:00:00.$1'})
$noYearFlow=New-Object Codex.Combined.FlowParser([Codex.Ble.BleProject]::Octopus,'threadtime.log')
$noYearSteps=@($mixNoYear|ForEach-Object{$noYearFlow.Feed($_)})+@($noYearFlow.EndOfLog())|Select-Object -Unique
if(@($noYearSteps).Count -ne 1 -or $null -eq $noYearSteps[0].Time -or $noYearSteps[0].Time.ToString('MM-dd HH:mm:ss.fff') -ne '12-04 10:00:00.545'){throw 'Combined log: a threadtime BLE line without a year lost its time.'}

# The window, off screen: one numbered flow; the 蓝牙 / 网络 boxes, 只看失败 and the search filter it.
$mixOwner=New-Object System.Windows.Forms.Form
$mixOwner.ShowInTaskbar=$false;$mixOwner.StartPosition='Manual';$mixOwner.Location=New-Object System.Drawing.Point(-30000,-30000)
$mixOwner.Show()
try{
 [Codex.Combined.CombinedLogWindow]::Prepare=[Action[System.Windows.Forms.Form]]{param($w) $w.Opacity=0;$w.ShowInTaskbar=$false}
 $mixWindow=[Codex.Combined.CombinedLogWindow]::Open($mixOwner,'','','','octopus')
 if($null -ne $mixWindow.Owner){throw 'The combined log window must stand on its own.'}
 $mixWindow.Location=New-Object System.Drawing.Point(-30000,-30000)
 $mixWindow.ImportLog($mixLines,'mix.log')
 [System.Windows.Forms.Application]::DoEvents()
 $mixShown=$mixWindow.ShownSteps
 if($mixShown.Count -ne 6 -or [string]$mixShown[3].Kind -ne 'Ble' -or $mixShown[0].Number -ne 6 -or $mixShown[5].Number -ne 1){throw 'Combined log window: the imported steps are not one flow numbered 1-6 by time, newest on top.'}
 if($mixWindow.GetType().GetField('list',[Reflection.BindingFlags]'NonPublic,Instance').GetValue($mixWindow).SelectedIndex -ne 0){throw 'Combined log window: the newest step (on top) must be selected.'}
 $mixFlowLines=[Codex.Combined.FlowText]::FlowSummary($mixShown) -split "`r`n"
 if($mixFlowLines.Count -ne 6 -or $mixFlowLines[0] -notmatch '^#6  ' -or $mixFlowLines[3] -notmatch '^#3  \d\d:\d\d:\d\d\.545  蓝牙  ' -or $mixFlowLines[5] -notmatch '^#1  \d\d:\d\d:\d\d\.000  网络  POST /api/v1/items'){throw "Combined log window: the copied flow is wrong: $($mixFlowLines -join ' | ')"}
 $mixFlags=[Reflection.BindingFlags]'NonPublic,Instance'
 $mixField={param($name) $mixWindow.GetType().GetField($name,$mixFlags).GetValue($mixWindow)}
 (& $mixField 'showNet').Checked=$false
 if($mixWindow.ShownSteps.Count -ne 1 -or [string]$mixWindow.ShownSteps[0].Kind -ne 'Ble'){throw 'Combined log window: without 网络 only the BLE step must be listed.'}
 (& $mixField 'showNet').Checked=$true
 (& $mixField 'failedOnly').Checked=$true
 if($mixWindow.ShownSteps.Count -ne 1 -or $mixWindow.ShownSteps[0].Net.Error -ne 'timeout'){throw 'Combined log window: 只看失败 must list just the call that timed out.'}
 (& $mixField 'failedOnly').Checked=$false
 (& $mixField 'search').Text='COUNT'
 if($mixWindow.ShownSteps.Count -ne 1 -or $mixWindow.ShownSteps[0].Net.Url -ne $longUrl){throw 'Combined log window: the search must find the call whose response has the word (case ignored).'}
 (& $mixField 'search').Text=''
 $mixWindow.Close()
}finally{[Codex.Combined.CombinedLogWindow]::Prepare=$null;$mixOwner.Close()}

# Fast startup: the hibernation file says whether hibernation is on, whatever Windows' own switch says.
$powerRoot=Join-Path ([IO.Path]::GetTempPath()) ('dev-tools-power-'+[guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($powerRoot)
try{
 $power=Get-FastStartupState -Root $powerRoot -Boot 1
 if($power.Hibernation -or $power.FastStartup){throw 'Without the hibernation file fast startup must be off.'}
 $file=[IO.File]::Create((Join-Path $powerRoot 'hiberfil.sys'));try{$file.SetLength(1288490189)}finally{$file.Dispose()}
 $power=Get-FastStartupState -Root $powerRoot -Boot 1
 if(-not $power.Hibernation -or -not $power.FastStartup -or $power.Size -ne '1.2 GB' -or $power.Drive -ne $powerRoot.Substring(0,1)){throw 'The hibernation file and its size must be found.'}
 $power=Get-FastStartupState -Root $powerRoot -Boot 0
 if(-not $power.Hibernation -or $power.FastStartup){throw 'Fast startup turned off on its own must leave hibernation on.'}
 if(-not (Get-FastStartupState -Root $powerRoot -Boot $null).FastStartup){throw 'Fast startup is on unless Windows says otherwise.'}
}finally{[IO.Directory]::Delete($powerRoot,$true)}

# Remote connection: the IDs that may reach RustDesk's command line, its arguments, and the shortcuts already on the desktop.
# The IDs here are made up.
$ids=@(@('123 456 789','123456789'),@(' 1 234 567 890 ','1234567890'),@('１２３４５６７８９','123456789'),@('office-pc','office-pc'),@('192.168.1.20:21118','192.168.1.20:21118'),@('',''),@($null,''),@('1234',''),@('1234567890123',''),@('--password',''),@('123456789 --password x',''),@('123456789"&calc',''),@('a@b?key=c',''))
foreach($case in $ids){if((ConvertTo-RemoteId -Text $case[0]) -cne $case[1]){throw "Remote ID check regressed: $($case[0])"}}
if((Format-RemoteId -Id '1234567890') -ne '1 234 567 890' -or (Format-RemoteId -Id '123456789') -ne '123 456 789' -or (Format-RemoteId -Id 'office-pc') -ne 'office-pc'){throw 'Remote IDs must be grouped as RustDesk shows them.'}
$remote=ConvertTo-RemoteComputer -Name ' Office ' -Id '123 456 789' -Relay $true
if($remote.Name -ne 'Office' -or ((Get-RustDeskArguments -Computer $remote) -join ' ') -ne '--connect 123456789 --relay'){throw 'RustDesk arguments through the relay regressed.'}
$remote.Relay=$false
if(((Get-RustDeskArguments -Computer $remote) -join ' ') -ne '--connect 123456789'){throw 'RustDesk arguments regressed.'}
$desk=ConvertTo-RemoteComputer -Name 'Office' -Id '123456789' -Mode 'mstsc' -Relay $true
if(((Get-RustDeskArguments -Computer $desk) -join ' ') -ne '--rdp 123456789 --relay'){throw 'Remote Desktop through RustDesk regressed.'}
if((ConvertTo-RemoteComputer -Name '' -Id '123456789' -Mode 'other').Mode -ne 'rustdesk' -or $remote.Mode -ne 'rustdesk'){throw 'Without a known way to connect RustDesk itself must be used.'}
if($null -ne (ConvertTo-RemoteComputer -Name 'Office' -Id '')){throw 'A computer without an ID cannot be connected to.'}
$links=@(
 @('RustDesk 远程 office','C:\Apps\rustdesk\rustdesk.exe','--connect 123456789 --relay','office|123456789|True'),
 @('RustDesk','C:\Apps\RustDesk.exe','--relay --connect "987654321"','|987654321|True'),
 @('123456789','C:\Apps\rustdesk-1.4.9-x86_64.exe','--connect 123456789 --password secret','|123456789|False'),
 @('RustDesk','C:\Apps\rustdesk.exe','',''),
 @('Files','C:\Apps\rustdesk.exe','--file-transfer 123456789',''),
 @('Other','C:\Apps\other.exe','--connect 123456789','')
)
foreach($case in $links){
 $found=ConvertFrom-RemoteShortcut -Name $case[0] -Target $case[1] -Arguments $case[2]
 $text=if($null -eq $found){''}else{$found.Name+'|'+$found.Id+'|'+$found.Relay}
 if($text -ne $case[3]){throw "RustDesk shortcut reading regressed: $($case[0]) -> $text"}
 if($null -ne $found -and (($found.PSObject.Properties|ForEach-Object Name) -join ',') -ne 'Name,Id,Mode,Relay' -or ($null -ne $found -and $found.Mode -ne 'rustdesk')){throw 'Nothing but name, ID and relay may be taken from a shortcut.'}
}
$remoteRoot=Join-Path ([IO.Path]::GetTempPath()) ('dev-tools-remote-'+[guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($remoteRoot)
try{
 $shell=New-Object -ComObject WScript.Shell
 foreach($entry in @('RustDesk office','--connect 123456789 --relay'),@('RustDesk second','--connect 123456789'),@('RustDesk','')){
  $link=$shell.CreateShortcut((Join-Path $remoteRoot ($entry[0]+'.lnk')));$link.TargetPath=Join-Path $remoteRoot 'rustdesk.exe';$link.Arguments=$entry[1];$link.Save()
 }
 $found=@(Read-RemoteShortcuts -Folders @($remoteRoot,(Join-Path $remoteRoot 'none'),''))
 if($found.Count -ne 1 -or $found[0].Name -ne 'office' -or -not $found[0].Relay){throw 'Each computer of the desktop shortcuts must be found once.'}
 if($null -ne (Find-RustDesk -Folders @('',$remoteRoot))){throw 'RustDesk must not be found where it is not.'}
 [IO.File]::WriteAllText((Join-Path $remoteRoot 'rustdesk.exe'),'x')
 if((Find-RustDesk -Folders @('',$remoteRoot)) -ne (Join-Path $remoteRoot 'rustdesk.exe')){throw 'RustDesk was not found in its folder.'}
 # Saved computers come back; "never set" and "all removed" stay apart, and unusable entries are dropped.
 $file=Join-Path $remoteRoot 'dev-tools.json'
 $remoteSettings=Read-DevToolsSettings -Path $file
 if($null -ne $remoteSettings.RemoteComputers){throw 'No computer may be set at first.'}
 Save-DevToolsSettings -Path $file -Settings $remoteSettings
 if($null -ne (Read-DevToolsSettings -Path $file).RemoteComputers){throw 'Unset computers must stay unset.'}
 $remoteSettings.RemoteComputers=[object[]]@($remote)
 Save-DevToolsSettings -Path $file -Settings $remoteSettings
 $loaded=(Read-DevToolsSettings -Path $file).RemoteComputers
 if(@($loaded).Count -ne 1 -or $loaded[0].Name -ne 'Office' -or $loaded[0].Id -ne '123456789' -or $loaded[0].Relay -ne $false){throw 'One computer did not round-trip.'}
 $remoteSettings.RemoteComputers=[object[]]@($remote,(ConvertTo-RemoteComputer -Name '' -Id '987654321' -Mode 'mstsc' -Relay $true))
 Save-DevToolsSettings -Path $file -Settings $remoteSettings
 $loaded=(Read-DevToolsSettings -Path $file).RemoteComputers
 if((@($loaded)|ForEach-Object{$_.Id+$_.Mode+$_.Relay}) -join ',' -ne '123456789rustdeskFalse,987654321mstscTrue'){throw 'Several computers did not round-trip.'}
 $remoteSettings.RemoteComputers=[object[]]@()
 Save-DevToolsSettings -Path $file -Settings $remoteSettings
 $loaded=(Read-DevToolsSettings -Path $file).RemoteComputers
 if($null -eq $loaded -or $loaded.Count -ne 0){throw 'Removing the last computer must be remembered.'}
 [IO.File]::WriteAllText($file,'{"Serial":"abc","RemoteComputers":[{"Name":"bad","Id":"--password","Relay":false},{"Name":"good","Id":"123456789","Relay":true}]}')
 $loaded=Read-DevToolsSettings -Path $file
 if($loaded.Serial -ne 'abc' -or @($loaded.RemoteComputers).Count -ne 1 -or $loaded.RemoteComputers[0].Name -ne 'good' -or $loaded.RemoteComputers[0].Mode -ne 'rustdesk'){throw 'An unusable ID in the settings must be dropped.'}
}finally{Remove-Item -LiteralPath $remoteRoot -Recurse -Force -ErrorAction SilentlyContinue}

# File sync: what the notes backend answers becomes words for the table; the number on the button comes from its file.
. (Join-Path $root 'dev-tools\file-sync.ps1')
Initialize-FileSync
$syncJson=@'
{"version":7,"opened":true,"status":"ok","text":"","root":"E:\\share","folder":"f1","place":"E:\\share\\logs",
"folders":[{"id":"f1","name":"logs","auto":false,"files":4,"fresh":2},{"id":"f2","name":"docs","auto":true,"files":0,"fresh":0}],
"rows":[{"key":"a1","name":"net.log","files":1,"size":3984588,"added":1766900000000,"here":"get","percent":null,"text":"","there":"have","locked":false},
{"key":"photos/","name":"photos","files":12,"size":2147483648,"added":1766900000000,"here":"down","percent":45,"text":"","there":"some","locked":false},
{"key":"copy-3","name":"a.txt","files":1,"size":12,"added":1766900000000,"here":"copy","percent":null,"text":"","there":"nobody","locked":true},
{"key":"a2","name":"b.txt","files":1,"size":655360,"added":1766900000000,"here":"fail","percent":null,"text":"disk full","there":"wait","locked":false}],
"more":0,"fresh":2,"others":[{"name":"HOME","seen":1}],"loose":0,"used":100,"limit":1000,"note":"","notes":0,
"up":{"files":0,"left":0,"percent":null,"speed":0},"down":{"files":1,"left":1048576,"percent":45,"speed":2048}}
'@
$serializer=New-Object System.Web.Script.Serialization.JavaScriptSerializer
$syncView=[Codex.FileSync.SyncView]::Read($serializer.DeserializeObject($syncJson))
if($syncView.Open.Hint -ne ('4 '+[char]0x4E2A+' '+[char]0xB7+' '+[string]([char[]](0x9700,0x8981,0x65F6,0x4E0B,0x8F7D) -join '')) -or $syncView.Open.Fresh -ne 2 -or $syncView.Others -ne 1){throw 'File sync: the folder was not read.'}
$syncRows=$syncView.Rows
if(-not $syncRows[0].Waits -or $syncRows[0].Moves -or $syncRows[0].IsHere -or -not $syncRows[1].IsFolder -or -not $syncRows[1].Moves -or $syncRows[1].HereText -notmatch ' 45%$' -or -not $syncRows[2].IsCopy -or $syncRows[2].Percent -ne -1 -or -not $syncRows[2].Locked -or $syncRows[3].HereText -ne 'disk full'){throw 'File sync: the state of a file was not read.'}
$syncSizes=($syncRows|ForEach-Object{[Codex.FileSync.SyncText]::Size($_.Size)}) -join '|'
if($syncSizes -ne '3.8 MB|2.00 GB|12 B|640 KB'){throw "File sync: sizes are written wrong: $syncSizes"}
$noon=[datetime]'2026-12-25 12:00:00'
$syncTimes=(@(0,-3,-200,-1200,-20000,-600000)|ForEach-Object{[Codex.FileSync.SyncText]::When($noon.AddMinutes($_),$noon) -replace '[^\d:\- ]',''}) -join '|'
if($syncTimes -ne '|3 | 08:40| 16:00|12-11 14:40|2025-11-03'){throw "File sync: times are written wrong: $syncTimes"}
if([Codex.FileSync.SyncText]::Moving($syncView.Up,$syncView.Down) -notmatch '1 .*1\.0 MB.*2 KB$'){throw 'File sync: what is on its way is not told.'}
$syncFile=Join-Path ([IO.Path]::GetTempPath()) ('files-status-'+[guid]::NewGuid().ToString('N')+'.json')
try{
 if((Read-FileSyncStatus -Path $syncFile).Fresh -ne 0){throw 'File sync: no status file should mean nothing new.'}
 [IO.File]::WriteAllText($syncFile,'{"down":45,"fresh":3,"opened":true,"up":null}')
 $syncStatus=Read-FileSyncStatus -Path $syncFile
 if($syncStatus.Fresh -ne 3 -or $syncStatus.Down -ne 45 -or $null -ne $syncStatus.Up){throw 'File sync: the status for the button was not read.'}
}finally{Remove-Item -LiteralPath $syncFile -ErrorAction SilentlyContinue}
# The backend answers in its own words when it refuses, and is not there at all when it does not run.
$syncListener=New-Object System.Net.Sockets.TcpListener([Net.IPAddress]::Loopback,0);$syncListener.Start();$syncPort=$syncListener.LocalEndpoint.Port;$syncListener.Stop()
$syncProblem=$null
try{[void](New-Object Codex.FileSync.SyncClient($syncPort)).View('',0,0)}catch{$syncProblem=$_.Exception.InnerException}
if($null -eq $syncProblem -or $syncProblem -is [Codex.FileSync.SyncRefusal] -or [Codex.FileSync.SyncClient]::Words($syncProblem) -eq $syncProblem.Message){throw 'File sync: a backend that is not running must be told in plain words.'}

# One that was started again wants its new token, and what it refuses it says itself.
$syncServer=[powershell]::Create().AddScript({
 param($listener)
 $token=1
 foreach($n in 1..5){
  $client=$listener.AcceptTcpClient();$stream=$client.GetStream();$buffer=New-Object byte[] 65536;$text=''
  # The body may come after the head.
  do{$count=$stream.Read($buffer,0,$buffer.Length);$text+=[Text.Encoding]::UTF8.GetString($buffer,0,$count)}while($count -and ($text -notmatch "`r`n`r`n" -or ($text -match '^POST' -and $text -notmatch '\}$')))
  $status='200 OK'
  if($text -match '^GET /api/bootstrap'){$body='{"csrf":"token-'+$token+'"}';$token=2}
  elseif($text -notmatch 'X-TNotes-CSRF: token-2'){$status='403 Forbidden';$body='{"error":"stale"}'}
  else{$status='409 Conflict';$body='{"error":"refused '+$(if($text -match '"folder":"f1"'){'f1'})+'"}'}
  $answer=[Text.Encoding]::UTF8.GetBytes("HTTP/1.1 $status`r`nContent-Type: application/json`r`nContent-Length: $($body.Length)`r`nConnection: close`r`n`r`n$body")
  $stream.Write($answer,0,$answer.Length);$client.Close()
 }
})
$syncListener.Start()
$syncWork=$syncServer.AddArgument($syncListener).BeginInvoke()
try{
 $syncClient=New-Object Codex.FileSync.SyncClient($syncListener.LocalEndpoint.Port)
 $syncValues=New-Object 'System.Collections.Generic.Dictionary[string,object]';$syncValues['folder']='f1'
 $syncProblem=$null
 try{[void]$syncClient.Act('folder/delete',$syncValues)}catch{$syncProblem=$_.Exception.InnerException}
 if($syncProblem -isnot [Codex.FileSync.SyncRefusal] -or $syncProblem.Message -ne 'refused f1'){throw "File sync: a refusal must be told as the backend says it: $syncProblem"}
}finally{$syncListener.Stop();$syncServer.Stop();$syncServer.Dispose()}

# The buttons for this computer's own screen; that desktop-screen.exe knows each job is checked with the program.
$screenTools=@(([IO.File]::ReadAllText((Join-Path $root 'dev-tools\text.json'),[Text.Encoding]::UTF8)|ConvertFrom-Json).ScreenTools)
if($screenTools.Count -ne 5){throw "There are five buttons for the screen, not $($screenTools.Count)."}
foreach($entry in $screenTools){
 if(-not $entry.Tool -or -not $entry.Title -or -not $entry.Hint -or -not $entry.Tip -or $entry.Glyph -notmatch '^[0-9A-F]{4}$'){throw "The screen button is incomplete: $($entry.Tool)"}
}

# The round button of the toolbar shows a tool by the name it has everywhere else, each with a picture of its own.
$recentTexts=[IO.File]::ReadAllText((Join-Path $root 'dev-tools\text.json'),[Text.Encoding]::UTF8)|ConvertFrom-Json
$recentTools=@($recentTexts.RecentTools)
if((@($recentTools|ForEach-Object Key) -join ',') -ne 'Capture,Color,Ruler,Text,Hosts,NetLog,AnalyzeBle,CombinedLog,AiRecords,FileSync,Number,Phone'){throw "The round button of the toolbar knows other tools: $(@($recentTools|ForEach-Object Key) -join ', ')."}
foreach($entry in $recentTools){
 $known=@(@($recentTexts.ScreenTools|Where-Object Tool -eq $entry.Key|ForEach-Object Title)+@($recentTexts.PSObject.Properties|Where-Object Name -eq $entry.Key|ForEach-Object Value))[0]
 if($entry.Key -eq 'Phone'){$known=$entry.Title}
 if(-not $entry.Title -or $entry.Title -ne $known){throw "The round button calls $($entry.Key) '$($entry.Title)', elsewhere it is '$known'."}
 if($entry.Glyph -notmatch '^[0-9A-F]{4}$' -or @($entry.Colors|Where-Object{$_ -match '^[0-9A-F]{6}$'}).Count -ne 2){throw "The picture of $($entry.Key) on the round button is incomplete."}
}
if(@($recentTools|Group-Object{$_.Colors -join ','}|Where-Object Count -gt 1).Count){throw 'Two tools on the round button have the same colours.'}

# Number converter: what is typed in one field gives the texts of all seven, in the bytes chosen or the next size that holds it.
$numberShow={param($Field,$Text,$Size)
 $read=ConvertFrom-NumberText -Field $Field -Text $Text -Size $Size
 if($read.Problem){return "$($read.Problem):$($read.Count)"}
 if($null -eq $read.Bytes){return ''}
 $texts=ConvertTo-NumberTexts -Bytes $read.Bytes
 return (@('Hex','Unsigned','Signed','Binary','Octal','Little','Big')|ForEach-Object{$texts[$_]}) -join '|'
}
$minus200='FF38|65336|-200|1111 1111 0011 1000|177470|38 FF|FF 38'
$tenThousand='2710|10000|10000|0010 0111 0001 0000|23420|10 27|27 10'
$allBits='FFFFFFFFFFFFFFFF|18446744073709551615|-1|'+((@('1111')*16) -join ' ')+'|1777777777777777777777|'+((@('FF')*8) -join ' ')+'|'+((@('FF')*8) -join ' ')
$lowest='8000000000000000|9223372036854775808|-9223372036854775808|1000 '+((@('0000')*15) -join ' ')+'|1000000000000000000000|00 00 00 00 00 00 00 80|80 00 00 00 00 00 00 00'
foreach($case in @(
 @('Hex','0x2710',2,$tenThousand),@('Unsigned','10,000',2,$tenThousand),@('Signed','10000',2,$tenThousand),@('Binary','0b10 0111 0001 0000',2,$tenThousand),@('Octal','23420',2,$tenThousand),@('Little','10 27',2,$tenThousand),@('Big','2710',2,$tenThousand),
 @('Hex','ff38',1,$minus200),@('Signed','-200',1,$minus200),@('Little','38 FF',8,$minus200),@('Little','0x38,0xFF',1,$minus200),@('Little','\x38\xff',1,$minus200),@('Little','[38-ff]',1,$minus200),@('Big','FF:38',1,$minus200),
 # As a Chinese input method and a web page write them.
 @('Signed',([string][char]0x2212+[char]0xFF12+'00'),1,$minus200),
 # The size grows only as far as needed, and the sign needs its own bit.
 @('Unsigned','255',1,'FF|255|-1|1111 1111|377|FF|FF'),@('Signed','-128',1,'80|128|-128|1000 0000|200|80|80'),@('Signed','128',1,'0080|128|128|0000 0000 1000 0000|200|80 00|00 80'),@('Signed','-129',1,'FF7F|65407|-129|1111 1111 0111 1111|177577|7F FF|FF 7F'),
 @('Unsigned','65536',2,'00010000|65536|65536|0000 0000 0000 0001 0000 0000 0000 0000|200000|00 00 01 00|00 01 00 00'),@('Hex','5',4,'00000005|5|5|0000 0000 0000 0000 0000 0000 0000 0101|5|05 00 00 00|00 00 00 05'),
 @('Hex','0',1,'00|0|0|0000 0000|0|00|00'),@('Signed','-0',1,'00|0|0|0000 0000|0|00|00'),@('Little','1 2 3',1,'030201|197121|197121|0000 0011 0000 0010 0000 0001|601001|01 02 03|03 02 01'),
 @('Unsigned','18446744073709551615',1,$allBits),@('Signed','-1',8,$allBits),@('Binary',('1'*64),1,$allBits),@('Octal','1777777777777777777777',1,$allBits),@('Signed','-9223372036854775808',1,$lowest),@('Hex','00008000000000000000',1,$lowest),
 @('Unsigned','18446744073709551616',1,'Large:0'),@('Signed','9223372036854775808',1,'Large:0'),@('Signed','-9223372036854775809',1,'Large:0'),@('Hex','10000000000000000',1,'Large:0'),@('Binary',('1'*65),1,'Large:0'),@('Octal','2000000000000000000000',1,'Large:0'),
 @('Hex','12G',1,'Hex:0'),@('Unsigned','1F',1,'Decimal:0'),@('Signed','1-2',1,'Decimal:0'),@('Binary','102',1,'Binary:0'),@('Octal','8',1,'Octal:0'),@('Unsigned','-5',1,'Negative:0'),@('Hex','-5',1,'Negative:0'),
 @('Little','38 ZZ',1,'Bytes:0'),@('Little','38F',1,'HalfByte:0'),@('Big','010203040506070809',1,'ManyBytes:9'),
 @('Hex','',2,''),@('Hex','0x',2,''),@('Signed','-',2,''),@('Little',' ',2,''),@('Big','0x',2,'')
)){
 $shown=& $numberShow $case[0] $case[1] $case[2]
 if($shown -cne $case[3]){throw "Number converter: '$($case[1])' as $($case[0]) in $($case[2]) bytes gave '$shown', not '$($case[3])'."}
}
# Sign and magnitude, ones' and two's complement: read from each of the three, in the bytes their digits fill.
$codeShow={param($Field,$Text,$Size)
 $read=ConvertFrom-NumberText -Field $Field -Text $Text -Size $Size
 if($read.Problem){return "$($read.Problem):$($read.Count)"}
 if($null -eq $read.Bytes){return ''}
 $texts=ConvertTo-NumberTexts -Bytes $read.Bytes
 return (@('Signed','Hex','Sign','Ones','Twos')|ForEach-Object{$texts[$_]}) -join '|'
}
$codes5='-5|FB|1000 0101|1111 1010|1111 1011'
$codes200='-200|FF38|1000 0000 1100 1000|1111 1111 0011 0111|1111 1111 0011 1000'
$codes256='-256|FF00|1000 0001 0000 0000|1111 1110 1111 1111|1111 1111 0000 0000'
$codesZero='0|00|0000 0000|0000 0000|0000 0000'
foreach($case in @(
 @('Signed','-5',1,$codes5),@('Sign','1000 0101',2,$codes5),@('Ones','11111010',8,$codes5),@('Twos','0b1111_1011',4,$codes5),@('Signed','5',1,'5|05|0000 0101|0000 0101|0000 0101'),@('Sign','101',2,'5|05|0000 0101|0000 0101|0000 0101'),
 @('Signed','-200',2,$codes200),@('Sign','1000000011001000',1,$codes200),@('Ones','1111111100110111',1,$codes200),@('Twos','1111111100111000',1,$codes200),
 @('Signed','-256',2,$codes256),@('Sign','1000000100000000',1,$codes256),@('Ones','1111111011111111',1,$codes256),
 # Both have a second way to write zero. The lowest number has neither code.
 @('Sign','10000000',1,$codesZero),@('Ones','11111111',1,$codesZero),@('Signed','-128',1,'-128|80|||1000 0000'),@('Signed','-128',2,'-128|FF80|1000 0000 1000 0000|1111 1111 0111 1111|1111 1111 1000 0000'),
 @('Twos',('1'+'0'*63),1,('-9223372036854775808|8000000000000000|||1000 '+((@('0000')*15) -join ' '))),@('Sign',('1'*17),1,'131071|01FFFF|0000 0001 1111 1111 1111 1111|0000 0001 1111 1111 1111 1111|0000 0001 1111 1111 1111 1111'),
 @('Sign','102',1,'Binary:0'),@('Ones','-1',1,'Binary:0'),@('Twos',('1'*65),1,'Large:0'),@('Sign','',1,'')
)){
 $shown=& $codeShow $case[0] $case[1] $case[2]
 if($shown -cne $case[3]){throw "Number converter: '$($case[1])' as $($case[0]) in $($case[2]) bytes gave '$shown', not '$($case[3])'."}
}
# Text converter: text, its bytes and its \u form, each read from the other two. <n> stands for a new line, <0D> for the picture of 0D.
$textShow={param($Field,$Text,$Encoding)
 $read=ConvertFrom-TextField -Field $Field -Text $Text -Encoding $Encoding
 $shown=ConvertTo-TextFields -Text $read.Text -Bytes $read.Bytes
 $back=[regex]::Replace($shown.Text.Replace("`r`n",'<n>'),'[\u2400-\u2421]',{param($match) '<'+([int]$match.Value[0]-0x2400).ToString('X2')+'>'})
 return "$back|$($shown.Bytes)|$($shown.Unicode)|$($read.Problem)$($read.Detail)|$($read.Padding)"
}
$smile=[char]::ConvertFromUtf32(0x1F600)
$broken=[string][char]0xFFFD
$hello='你好 A1|E4 BD A0 E5 A5 BD 20 41 31|\u4f60\u597d A1||0'
$helloGbk='你好 A1|C4 E3 BA C3 20 41 31|\u4f60\u597d A1||0'
foreach($case in @(
 @('Text','你好 A1','UTF-8',$hello),@('Bytes','E4BDA0E5A5BD204131','UTF-8',$hello),@('Unicode','\u4F60\u597d A1','UTF-8',$hello),
 @('Text','你好 A1','GBK',$helloGbk),@('Bytes','0xC4,0xE3,0xBA,0xC3,0x20,0x41,0x31','GBK',$helloGbk),@('Unicode','你\u597d \u00411','GBK',$helloGbk),
 @('Text','','UTF-8','||||0'),@('Bytes',' ','GBK','||||0'),
 # Zeros at the end fill a field up, a zero between is shown.
 @('Bytes','53 4E 30 31 00 00 00','UTF-8','SN01|53 4E 30 31 00 00 00|SN01||3'),@('Bytes','00','UTF-8','|00|||1'),@('Bytes','41 00 42','UTF-8','A<00>B|41 00 42|A\u0000B||0'),
 @('Text',('A'+[char]0x2400+'B'),'UTF-8','A<00>B|41 00 42|A\u0000B||0'),@('Text',('A'+[char]0x2421),'UTF-8','A<21>|41 7F|A\u007f||0'),
 # Enter is 0A; 0D keeps its place.
 @('Text',"A`r`nB",'UTF-8','A<n>B|41 0A 42|A\u000aB||0'),@('Bytes','41 0D 0A 09 42','UTF-8',"A<0D><n>`tB|41 0D 0A 09 42|A\u000d\u000a\u0009B||0"),@('Text',('A'+[char]0x240D+"`r`n"),'UTF-8','A<0D><n>|41 0D 0A|A\u000d\u000a||0'),
 @('Text',$smile,'UTF-8',"$smile|F0 9F 98 80|\ud83d\ude00||0"),@('Unicode','\uD83D\uDE00','UTF-8',"$smile|F0 9F 98 80|\ud83d\ude00||0"),@('Text',$smile,'GBK',"$smile||\ud83d\ude00|NoCharacter$smile|0"),
 @('Text','한','GBK','한||\ud55c|NoCharacter한|0'),
 # Bytes that are no text, and those that are text in the other encoding.
 @('Bytes','C4 E3 BA C3','UTF-8',"$($broken*3)|C4 E3 BA C3|\ufffd\ufffd\ufffd|OtherTextGBK|0"),@('Bytes','41 FF','UTF-8',"A$broken|41 FF|A\ufffd|NotTextGBK|0"),@('Bytes','41 FF','GBK',"A$broken|41 FF|A\ufffd|NotTextUTF-8|0"),@('Bytes','E4 BD A0','GBK',"浣$broken|E4 BD A0|\u6d63\ufffd|OtherTextUTF-8|0"),
 @('Bytes','4','UTF-8','<04>|04|\u0004||0'),@('Bytes','414','UTF-8','|||HalfByte|0'),@('Bytes','4G','UTF-8','|||Bytes|0'),@('Unicode','\u4f6','UTF-8','|||Unicode|0'),
 # A backslash and a u that were typed as such.
 @('Text','C:\user \n','UTF-8','C:\user \n|43 3A 5C 75 73 65 72 20 5C 6E|C:\u005cuser \n||0'),@('Unicode','C:\u005cuser \n','UTF-8','C:\user \n|43 3A 5C 75 73 65 72 20 5C 6E|C:\u005cuser \n||0')
)){
 $shown=& $textShow $case[0] $case[1] $case[2]
 if($shown -cne $case[3]){throw "Text converter: '$($case[1])' as $($case[0]) in $($case[2]) gave '$shown', not '$($case[3])'."}
}
$half=ConvertFrom-TextField -Field 'Unicode' -Text 'A\ud83d'
if($half.Problem -ne 'HalfCharacter' -or $null -ne $half.Bytes){throw "Text converter: half a character gave '$($half.Problem)'."}
$sizes=@(
 @(@(0x38,0xFF),4,$true,'38 FF FF FF'),@(@(0x38,0xFF),4,$false,'38 FF 00 00'),@(@(0x10,0x27,0,0),2,$false,'10 27'),@(@(0x38,0xFF,0xFF,0xFF),2,$true,'38 FF'),
 @(@(0x38,0xFF,0xFF,0xFF),2,$false,''),@(@(0x80,0),1,$true,''),@(@(0x80,0),1,$false,'80'),@(@(0x7F,0xFF),1,$true,'')
)
foreach($case in $sizes){
 $resized=Resize-NumberBytes -Bytes ([byte[]]$case[0]) -Size $case[1] -Signed $case[2]
 $shown=if($null -eq $resized){''}else{($resized|ForEach-Object{$_.ToString('X2')}) -join ' '}
 if($shown -ne $case[3]){throw "Number converter: $($case[0] -join ',') in $($case[1]) bytes, signed $($case[2]), gave '$shown', not '$($case[3])'."}
}

# Every text the window uses exists in text.json, once: of two with the same name the later one would replace the other.
$textSource=[IO.File]::ReadAllText((Join-Path $root 'dev-tools\text.json'),[Text.Encoding]::UTF8)
$text=$textSource|ConvertFrom-Json
$twice=@([regex]::Matches($textSource,'(?m)^  "([A-Za-z]+)":')|ForEach-Object{$_.Groups[1].Value}|Group-Object|Where-Object Count -gt 1|ForEach-Object Name)
if($twice.Count){throw ('Dev tool texts with the same name: '+($twice -join ', '))}
$source=[IO.File]::ReadAllText((Join-Path $root 'dev-tools\DevTools.ps1'))+[IO.File]::ReadAllText((Join-Path $root 'codex-floating-button.ps1'))
$missing=@([regex]::Matches($source,'\$(?:T|devToolsText)\.([A-Za-z]+)')|ForEach-Object{$_.Groups[1].Value}|Sort-Object -Unique|Where-Object{$null -eq $text.PSObject.Properties[$_]})
if($missing.Count){throw ('Missing dev tool texts: '+($missing -join ', '))}
$numberFields=(@($text.NumberFields)|ForEach-Object Field) -join ','
if($numberFields -ne 'Hex,Unsigned,Signed,Binary,Octal,Sign,Ones,Twos,Little,Big'){throw "Number converter: the window has the fields $numberFields."}
$numberProblems=(@($text.NumberProblems.PSObject.Properties)|ForEach-Object Name) -join ','
if($numberProblems -ne 'Hex,Decimal,Binary,Octal,Negative,Large,Bytes,HalfByte,ManyBytes,Unicode,NotText,OtherText,NoCharacter,HalfCharacter'){throw "Number converter: there are texts for the problems $numberProblems."}

# Labels keep their smooth edges after the taskbar icons are drawn. GDI+ decides that once for a process, so it takes a new one.
$smooth=@'
$ProgressPreference='SilentlyContinue'
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
if(-not [System.Windows.Forms.SystemInformation]::IsFontSmoothingEnabled){'off';exit}
. '{0}\csharp-loader.ps1'
Import-CSharp -Name 'Codex.TaskbarLook' -Path '{0}\dev-tools\TaskbarLook.cs.txt' -Reference @('System.dll','System.Windows.Forms.dll','System.Drawing.dll')
[void][Codex.DevTools.TaskbarLook]::CreateIcon([string][char]0xE90F,[System.Drawing.Color]::Blue,[System.Drawing.Color]::Navy)
$label=New-Object System.Windows.Forms.Label
$label.Font=New-Object System.Drawing.Font('Segoe UI',9)
$label.Text='SOS 2358'
$label.SetBounds(0,0,90,24)
$picture=New-Object System.Drawing.Bitmap(90,24)
$label.DrawToBitmap($picture,$label.Bounds)
$colours=@(foreach($y in 0..23){foreach($x in 0..89){$picture.GetPixel($x,$y).ToArgb()}})|Sort-Object -Unique
@($colours).Count
'@.Replace('{0}',$root.Replace("'","''"))
$colours=[string](& (Join-Path $env:WINDIR 'System32\WindowsPowerShell\v1.0\powershell.exe') -NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand ([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($smooth))))
if($colours -ne 'off' -and [int]$colours -le 2){throw "Labels lose their smooth edges after the taskbar icons are drawn: $colours colours."}

Write-Output 'PASS: Dev tools parse adb output, pick Gradle processes, check paths, keep settings, prepare remote connections, offer the screen tools, convert numbers and bytes, encrypt installer sign-ins, read BLE logs, network logs and AI conversation records, and show the shared files.'
