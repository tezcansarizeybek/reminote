#!/usr/bin/env bash
# Opens the trial package on the running emulator, signs in through the browser, makes an account, adds a task, brings
# in a file, and lets a task ring while the app is closed. The pictures go into the log.
set -uo pipefail
app=dev.reminote.trial
# "am start -W" now and then never comes back; whether the app is there is seen from the screen.
adb() { timeout 60 "$(type -P adb)" "$@" || { [ $? = 124 ] && echo "no answer: adb $*" >&2; return 1; }; }
see() { echo "picture $1"; adb exec-out screencap -p | convert - -resize 30% -quality 60 jpg:- | base64 -w0; echo; }
died() { adb logcat -d | grep -E "FATAL|E AndroidRuntime|am_kill|am_crash|ActivityManager: (Killing|Process)|lowmemorykiller|chromium.*(error|panick)" | tail -60 | cut -c1-260; }
# The middle of what the screen says: the web view tells the system what it shows.
where() { adb shell uiautomator dump /sdcard/ui.xml >/dev/null 2>&1; adb shell cat /sdcard/ui.xml | tr '>' '\n' | grep -E "$1" | head -"${2:-1}" | tail -1 | sed -E 's/.*bounds="\[([0-9]+),([0-9]+)\]\[([0-9]+),([0-9]+)\]".*/\1 \2 \3 \4/' | awk 'NF==4{print int(($1+$3)/2), int(($2+$4)/2)}'; }
tap() {
  for _ in $(seq 20); do at=$(where "$@"); [ -n "$at" ] && break; sleep 2; done
  [ -n "$at" ] || { echo "not there: $1"; see missing; adb shell cat /sdcard/ui.xml | tr '>' '\n' | grep -oE '(text|content-desc|class)="[^"]+"' | sort -u | head -60; died; exit 1; }
  adb shell input tap $at; sleep 1
}
adb install -r target/android/reminote.apk
adb reverse tcp:8787 tcp:8786; adb reverse tcp:9099 tcp:9099
adb push web/public/icon.png /sdcard/Download/resim.png >/dev/null
adb shell content call --uri content://media --method scan_volume --arg external_primary >/dev/null # the picker knows it only then
adb logcat -c
for n in 1 2 3 4 5; do
  adb shell pm clear $app >/dev/null
  adb shell am start -W -n $app/.MainActivity | grep TotalTime
  tap 'class="android.widget.EditText"' && echo "start $n is there"
done
# Google asks in the system's browser, and the answer comes back.
adb shell input keyevent KEYCODE_BACK; sleep 2 # the keyboard lies over it
tap 'text="(Google ile devam et|Continue with Google)"'; sleep 5; see browser
tap 'text="Sign in as Deniz"'; sleep 4; see answered
adb shell am start -W -n $app/.MainActivity >/dev/null; sleep 6; see google
[ -n "$(where 'text="(Planlama|Planning)"')" ] && echo "signed in through the browser" || { echo "not signed in"; died; exit 1; }
adb shell pm clear $app >/dev/null; adb shell pm grant $app android.permission.POST_NOTIFICATIONS
adb shell am start -W -n $app/.MainActivity >/dev/null; tap 'class="android.widget.EditText"'
adb shell input text deneme@example.test; tap 'class="android.widget.EditText"' 2; adb shell input text gizli-123; see password
adb shell input keyevent KEYCODE_BACK; sleep 1
tap 'text="(Hesap oluştur|Create account|Create an account|Sign up)"'; sleep 12; see home
tap 'text="(Planlama|Planning)"'; tap 'text="(Görevler|Tasks)"'
long=Hizli-yazilan-uzun-bir-gorev-basligi-1234567890
tap 'class="android.widget.EditText"'; adb shell input text $long; adb shell input keyevent KEYCODE_ENTER; sleep 3; adb shell input keyevent KEYCODE_BACK; sleep 2; see task
[ -n "$(where "text=\"$long\"")" ] && echo "every letter is there" || { echo "letters are missing"; exit 1; }
# The last of the tabs lies beyond the edge.
set -- $(where 'text="(Görevler|Tasks)"'); adb shell input swipe 950 "$2" 100 "$2" 300; sleep 1
tap 'text="(Dosyalar|Files)"'; tap 'text="(Dosya yükle|Upload files)"'; sleep 4; see picker
tap 'text="resim.png"'; sleep 5; see files
[ -n "$(where 'text="resim.png.*"')" ] && echo "the file came in" || { echo "no file"; exit 1; }
# Due in three minutes; by then the app is closed.
set -- $(where 'text="(Dosyalar|Files)"'); adb shell input swipe 100 "$2" 950 "$2" 300; sleep 1
tap 'text="(Görevler|Tasks)"'; tap 'class="android.widget.EditText"'; adb shell input text in%s3%sminutes%sSu%sic; adb shell input keyevent KEYCODE_ENTER; sleep 3; see due
adb shell input keyevent KEYCODE_HOME; sleep 2; adb shell am kill $app; sleep 2; [ -z "$(adb shell pidof $app)" ] && echo "closed"
adb shell dumpsys alarm | grep -A3 "$app" | head -12
sleep 185; adb shell dumpsys notification --noredact | grep -q "String (Su ic)" && echo "it rang while closed" || { echo "it did not ring"; adb shell dumpsys notification --noredact | grep -A25 "$app" | head -60; died; exit 1; }
adb shell cmd statusbar expand-notifications; sleep 2; see rang; adb shell cmd statusbar collapse
adb shell am force-stop $app; adb shell am start -W -n $app/.MainActivity; sleep 8; see again
tap 'text="(Planlama|Planning)"'; tap 'text="(Görevler|Tasks)"'; sleep 2
[ -n "$(where "text=\"$long\"")" ] && echo "still there after a restart" || { echo "gone after a restart"; see gone; died; exit 1; }
