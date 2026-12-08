#!/bin/bash
# Usage: moss_blankcheck.sh <PID> [out.png]
PID="${1:?need PID}"
OUT="${2:-/tmp/moss_capture.png}"
# 1. find largest moss layer-0 (normal) window via swift CGWindowList, parse in python
WIN=$(/usr/bin/swift /tmp/listwins.swift "$PID" 2>/dev/null | /usr/bin/python3 -c '
import sys
best=None;ba=-1
for line in sys.stdin:
    p=line.rstrip("\n").split("|",4)
    if len(p)<5: continue
    num,layer,w,h,name=p
    if layer!="0": continue
    a=int(w)*int(h)
    if a>ba: ba=a; best=num
print(best or "")')
if [ -z "$WIN" ]; then echo "no window found for PID $PID"; exit 3; fi
# 2. capture occluded, no focus steal
/usr/sbin/screencapture -x -o -l "$WIN" "$OUT" || { echo "capture failed"; exit 4; }
echo "windowID=$WIN -> $OUT"
# 3. classify (exit 2 => BLANK)
/usr/bin/python3 /tmp/blankdetect.py "$OUT"
