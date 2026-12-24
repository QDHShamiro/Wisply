#!/usr/bin/env bash
# Wisply Forge model -> Unity prefab (LODGroup, collider, Humanoid Animator with Idle/Walk/Run).
#   tools/unity_prefab.sh model.fbx [unity_project_dir]
# The project is created if missing (default $FORGE_UNITY_PROJECT or ~/ForgeUnity). Textures beside
# the model (model_*.png) are copied with it. Writes model_unity.png (4 Walk frames, or one view)
# beside the model and prints the WISPLY_PREFAB line; exit 0 = prefab OK. Needs the `unity` CLI.
set -euo pipefail
model="${1:?usage: unity_prefab.sh model.fbx [unity_project_dir]}"
proj="${2:-${FORGE_UNITY_PROJECT:-$HOME/ForgeUnity}}"
here="$(cd "$(dirname "$0")" && pwd)"
src="$(cd "$(dirname "$model")" && pwd)"
file="$(basename "$model")"
name="${file%.*}"
dest="$proj/Assets/Forge/$name"
mkdir -p "$proj/Assets/Editor" "$proj/ProjectSettings" "$dest"
if [ ! -f "$proj/ProjectSettings/ProjectVersion.txt" ]; then
    ver="${FORGE_UNITY_VERSION:-$(unity editors --format json 2>/dev/null | python -c \
        'import json,sys; print(next(e["version"] for e in json.load(sys.stdin)["data"]["items"] if e.get("installed")))')}"
    echo "m_EditorVersion: $ver" >"$proj/ProjectSettings/ProjectVersion.txt"
fi
cp "$here/UnityPrefab.cs" "$proj/Assets/Editor/UnityPrefab.cs"
cp "$src/$file" "$dest/"
for f in "$src/${name}"_*.png; do
    case "$f" in *_unity.png) continue ;; esac
    [ -e "$f" ] && cp "$f" "$dest/"
done
log="$proj/forge_prefab_$name.log"
code=0
unity run "$proj" --timeout 1200 --log-file "$log" --no-tail -- \
    -executeMethod WisplyForge.UnityPrefab.Build \
    -forgeModel "Assets/Forge/$name/$file" -forgeShot "$src/${name}_unity.png" >/dev/null 2>&1 || code=$?
line="$(grep -o 'WISPLY_PREFAB {.*}' "$log" | tail -1 || true)"
if [ -z "$line" ]; then
    echo "WISPLY_PREFAB {\"ok\":false,\"error\":\"no result, unity exit $code, see $log\"}"
    exit 1
fi
echo "$line"
case "$line" in *'"ok":true'*) exit 0 ;; *) exit 1 ;; esac
