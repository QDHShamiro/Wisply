#!/bin/bash
# Imports FBX people into a throwaway Unity project as Humanoid (batch mode) and prints valid/human/height.
# usage: tools/unity_human_check.sh <Unity.exe> file.fbx...   (run from crates/wisply-forge)
set -e
UNITY=${1:?path to Unity.exe}; shift
P=$(mktemp -d); mkdir -p "$P/Assets/Editor" "$P/Assets/H"
cp tools/UnityHumanProbe.cs "$P/Assets/Editor/"
for f in "$@"; do cp "$f" "$P/Assets/H/"; done
W=$(cygpath -w "$P" 2>/dev/null || echo "$P")
"$UNITY" -batchmode -nographics -projectPath "$W" -executeMethod UnityHumanProbe.Run -quit -logFile "$W/unity.log" || true
grep -E "HPROBE|error CS" "$P/unity.log" || tail -30 "$P/unity.log"
rm -rf "$P"
