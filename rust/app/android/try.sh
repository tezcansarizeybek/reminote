#!/usr/bin/env bash
# Opens the trial package on the running emulator, makes an account and adds a task. The pictures go into the log.
set -uo pipefail
app=dev.reminote.trial
see() { echo "picture $1"; adb exec-out screencap -p | convert - -resize 30% -quality 60 jpg:- | base64 -w0; echo; }
tap() { adb shell input tap "$1" "$2"; sleep 2; }
type() { adb shell input text "$1"; sleep 2; }
adb install -r target/android/reminote.apk
adb logcat -c
adb shell am start -W -n $app/android.app.NativeActivity
sleep 45; see start
# The first start hangs now and then: where its own threads stand, and then again from the beginning
if adb shell dumpsys window | grep -q "Application Not Responding"; then
  adb root >/dev/null; sleep 3
  adb shell debuggerd -b "$(adb shell pidof $app)" | awk -v RS= '/libreminote_app/' | sed 's/(BuildId.*//; s#/data/app[^ ]*/##' | cut -c1-260 | head -160
  adb shell am force-stop $app; adb shell am start -W -n $app/android.app.NativeActivity; sleep 20; see second
fi
adb shell pidof $app || { adb logcat -d | grep -iE "RustStd|panick|FATAL" | tail -40; echo "It is not running"; exit 1; }
tap 540 1205; type deneme@example.test
tap 540 1415; type gizli-123; see password
adb shell input keyevent KEYCODE_BACK; sleep 2
tap 260 1747; sleep 10; see home
tap 400 300; type Ekmek; adb shell input keyevent KEYCODE_ENTER; sleep 3; adb shell input keyevent KEYCODE_BACK; sleep 2; see task
adb shell am force-stop $app; adb shell am start -W -n $app/android.app.NativeActivity; sleep 15; see again
adb logcat -d | grep -iE "RustStd|panick|FATAL" | tail -20
adb shell dumpsys meminfo $app | grep -E "TOTAL PSS|Native Heap" | head -3
