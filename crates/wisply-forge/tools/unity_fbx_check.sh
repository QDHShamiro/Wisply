#!/bin/bash
# Imports example FBX files into a throwaway Unity project (batch mode) and prints the size Unity sees.
# usage: tools/unity_fbx_check.sh <Unity.exe> [examples...]   (run from crates/wisply-forge)
set -e
UNITY=${1:?path to Unity.exe}; shift
P=$(mktemp -d); mkdir -p "$P/Assets/Editor" "$P/Assets/M"
cp tools/UnityFbxProbe.cs "$P/Assets/Editor/"
for f in ${@:-chair door barrel}; do ../../target/release/wisply-forge.exe build examples/$f.forge -o "$P/Assets/M/$f.fbx"; done
W=$(cygpath -w "$P" 2>/dev/null || echo "$P")
"$UNITY" -batchmode -nographics -projectPath "$W" -executeMethod UnityFbxProbe.Run -quit -logFile "$W/unity.log"
grep PROBE "$P/unity.log"
rm -rf "$P"
