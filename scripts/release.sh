#!/usr/bin/env bash
# Cuts a release in one step: bumps every version spot, dates the changelog and checks they agree.
#   scripts/release.sh 5.1.0          bump to 5.1.0 (Cargo.toml, Cargo.lock, plugin files, CHANGELOG)
#   scripts/release.sh --check        only check that all version spots agree
# Then: ship the branch, and after the merge: git tag -a v5.1.0 -m v5.1.0 origin/main && git push origin v5.1.0
set -euo pipefail
cd "$(dirname "$0")/.."
PY=$(command -v python3 || command -v python || true)
[ -n "$PY" ] || { echo "release.sh needs python3 or python"; exit 2; }
exec "$PY" -I - "$@" <<'EOF'
import datetime, json, pathlib, re, sys

args = sys.argv[1:]
check_only = args == ["--check"]
if not check_only and (len(args) != 1 or not re.fullmatch(r"\d+\.\d+\.\d+", args[0])):
    sys.exit("usage: scripts/release.sh X.Y.Z | --check")

root = pathlib.Path(".")
CARGO, LOCK, CHANGES = root / "Cargo.toml", root / "Cargo.lock", root / "CHANGELOG.md"
PLUGINS = [root / ".claude-plugin/plugin.json", root / ".codex-plugin/plugin.json"]
MARKET = root / ".claude-plugin/marketplace.json"


def read(p):
    return p.read_text(encoding="utf-8")


def write(p, text):
    with open(p, "w", encoding="utf-8", newline="") as f:
        f.write(text)


def workspace_version(text):
    part = re.search(r"^\[workspace\.package\]\n(.*?)(?=^\[)", text, re.S | re.M)
    m = part and re.search(r'^version = "([^"]+)"', part.group(1), re.M)
    if not m:
        sys.exit("no version in [workspace.package] of Cargo.toml")
    return m.group(1)


def members():
    names = []
    for toml in sorted(root.glob("crates/*/Cargo.toml")):
        t = read(toml)
        if re.search(r"^version\.workspace\s*=\s*true", t, re.M):
            m = re.search(r'^name = "([^"]+)"', t, re.M)
            if m:
                names.append(m.group(1))
    return names


def spots():
    found = {"Cargo.toml": workspace_version(read(CARGO))}
    lock = read(LOCK)
    for name in members():
        m = re.search(r'\[\[package\]\]\nname = "' + re.escape(name) + r'"\nversion = "([^"]+)"', lock)
        if m:
            found["Cargo.lock " + name] = m.group(1)
    for p in PLUGINS:
        found[str(p.as_posix())] = json.loads(read(p))["version"]
    m = re.search(r'"ref": "v([^"]+)"', read(MARKET))
    if m:
        found[MARKET.as_posix() + " ref"] = m.group(1)
    return found


def agree(found):
    values = set(found.values())
    if len(values) == 1:
        print(f"ok: all {len(found)} version spots say {values.pop()}")
        return True
    for k, v in found.items():
        print(f"  {v:10} {k}")
    print("version spots disagree")
    return False


if check_only:
    sys.exit(0 if agree(spots()) else 1)

new = args[0]
old = workspace_version(read(CARGO))
key = lambda v: tuple(int(x) for x in v.split("."))
if key(new) <= key(old):
    sys.exit(f"{new} is not above the current {old}")

changes = read(CHANGES)
m = re.search(r"^## \[Unreleased\]\n(.*?)(?=^## \[)", changes, re.S | re.M)
if not m or not m.group(1).strip():
    sys.exit("CHANGELOG.md has nothing under ## [Unreleased]: write what changed first")
if f"## [{new}]" in changes:
    sys.exit(f"CHANGELOG.md already has a section [{new}]")
today = datetime.date.today().isoformat()
changes = changes.replace("## [Unreleased]\n", f"## [Unreleased]\n\n## [{new}] - {today}\n", 1)
changes = re.sub(r"(## \[Unreleased\]\n\n## \[" + re.escape(new) + r"\] - [0-9-]+\n)\n+", r"\1\n", changes)
write(CHANGES, changes)

cargo = read(CARGO)
part = re.search(r"^\[workspace\.package\]\n.*?(?=^\[)", cargo, re.S | re.M)
fixed = re.sub(r'^version = "[^"]+"', f'version = "{new}"', part.group(0), count=1, flags=re.M)
write(CARGO, cargo[: part.start()] + fixed + cargo[part.end():])

lock = read(LOCK)
for name in members():
    lock = re.sub(
        r'(\[\[package\]\]\nname = "' + re.escape(name) + r'"\nversion = ")[^"]+(")', r"\g<1>" + new + r"\2", lock
    )
write(LOCK, lock)

for p in PLUGINS:
    write(p, re.sub(r'("version":\s*")[^"]+(")', r"\g<1>" + new + r"\2", read(p), count=1))
write(MARKET, re.sub(r'("ref":\s*"v)[^"]+(")', r"\g<1>" + new + r"\2", read(MARKET), count=1))

print(f"bumped {old} -> {new}, CHANGELOG dated {today}")
sys.exit(0 if agree(spots()) else 1)
EOF
