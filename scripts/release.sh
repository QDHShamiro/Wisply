#!/usr/bin/env bash
# Cuts a release in one step: bumps every version spot, dates the changelog and checks they agree.
#   scripts/release.sh 5.1.0          bump to 5.1.0 (Cargo.toml, Cargo.lock, plugin files, CHANGELOG)
#   scripts/release.sh --check        only check that all version spots agree
#   scripts/release.sh --offer        let the plugin marketplace offer this version (after its release is out)
# Then: ship the branch, and after the merge: git tag -a v5.1.0 -m v5.1.0 origin/main && git push origin v5.1.0
# When the release workflow is done: scripts/release.sh --offer on a new branch, and ship that. Before the tag exists
# nobody could install the plugin: `claude plugin install` fetches the tag the marketplace names.
set -euo pipefail
cd "$(dirname "$0")/.."
PY=$(command -v python3 || command -v python || true)
[ -n "$PY" ] || { echo "release.sh needs python3 or python"; exit 2; }
if [ "${1:-}" = --offer ]; then
  v=$(sed -n '/^\[workspace.package\]/,/^version/s/^version = "\(.*\)"/\1/p' Cargo.toml)
  git ls-remote --exit-code --tags origin "v$v" > /dev/null || { echo "v$v is no tag on GitHub yet: release it first"; exit 1; }
fi
exec "$PY" -I - "$@" <<'EOF'
import datetime, json, pathlib, re, sys

args = sys.argv[1:]
check_only = args == ["--check"]
offer = args == ["--offer"]
if not check_only and not offer and (len(args) != 1 or not re.fullmatch(r"\d+\.\d+\.\d+", args[0])):
    sys.exit("usage: scripts/release.sh X.Y.Z | --check | --offer")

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
    return found


def offered():
    m = re.search(r'"ref":\s*"v(\d+\.\d+\.\d+)"', read(MARKET))
    return m.group(1) if m else sys.exit(f"{MARKET.as_posix()} names no version")


key = lambda v: tuple(int(x) for x in v.split("."))


def agree(found):
    values = set(found.values())
    if len(values) == 1:
        version = values.pop()
        if key(offered()) > key(version):
            print(f"the marketplace offers {offered()}, which is not out yet")
            return False
        print(f"ok: all {len(found)} version spots say {version}, the marketplace offers {offered()}")
        return True
    for k, v in found.items():
        print(f"  {v:10} {k}")
    print("version spots disagree")
    return False


if check_only:
    sys.exit(0 if agree(spots()) else 1)

if offer:
    out = workspace_version(read(CARGO))
    write(MARKET, re.sub(r'("ref":\s*"v)[^"]+(")', r"\g<1>" + out + r"\2", read(MARKET), count=1))
    sys.exit(0 if agree(spots()) else 1)

new = args[0]
old = workspace_version(read(CARGO))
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

print(f"bumped {old} -> {new}, CHANGELOG dated {today}")
sys.exit(0 if agree(spots()) else 1)
EOF
