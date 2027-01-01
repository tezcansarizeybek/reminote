#!/usr/bin/env bash
# Opens the trial package on the running emulator, registers and adds a task. The pictures go into the log.
set -uo pipefail
see() { echo "picture $1"; adb exec-out screencap -p | convert - -resize 30% -quality 60 jpg:- | base64 -w0; echo; }
adb install -r target/android/reminote.apk
adb logcat -c
adb shell am start -W -n dev.reminote.trial/android.app.NativeActivity
sleep 20; see start
adb logcat -d | grep -iE "reminote|RustStd|panick|FATAL|DEBUG  " | tail -40
adb shell pidof dev.reminote.trial || { echo "It is not running"; exit 1; }
adb shell input tap 540 1210; sleep 3; adb shell input text "deneme"; sleep 2; see typed
adb shell input tap 540 1400; sleep 2; adb shell input text "gizli-123"; sleep 2; see second
adb shell dumpsys input_method | grep -E "mInputShown|mServedView|inputType" | head
adb logcat -d | grep -iE "RustStd|panick|FATAL" | tail -20
adb shell dumpsys meminfo dev.reminote.trial | grep -E "TOTAL|Native Heap" | head -3
