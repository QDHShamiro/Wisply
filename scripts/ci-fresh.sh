#!/usr/bin/env bash
# Is everything there that the README promises after `wisply setup` on a clean computer?
#   scripts/ci-fresh.sh line   prints the README's setup line for this system
#   scripts/ci-fresh.sh ai <wisply> [words]   sets up as an AI does it: gets the questions, takes the first choice of each
#   scripts/ci-fresh.sh        checks a finished setup
set -u
cd "$(dirname "$0")/.."
case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*) EXE=.exe; PART="download/wisply.exe" ;;
  Darwin) EXE=; PART="download/wisply-macos" ;;
  *) EXE=; PART="download/wisply-linux-" ;;
esac
if [ "${1:-}" = line ]; then
  grep -E '^curl.* setup$' README.md | grep -F "$PART"
  exit
fi
if [ "${1:-}" = ai ]; then
  W="$2"
  shift 2
  asked=$("$W" setup --questions < /dev/null) || exit 1
  # The search model is a big download, so its question stays open here.
  picks=$(jq -r '.windows[][] | select(.id != "name" and .id != "search") | "\(.id)=\(.options[0].value)"' <<< "$asked" | tr -d '\r')
  [ "$(grep -c = <<< "$picks")" -ge 8 ] || { echo "too few questions: $asked"; exit 1; }
  said=("name=Max")
  while IFS= read -r pick; do said+=("$pick"); done <<< "$picks"
  echo "wisply setup $* --answers ${said[*]}"
  out=$("$W" setup "$@" --answers "${said[@]}" < /dev/null 2>&1)
  code=$?
  echo "$out"
  [ $code = 0 ] && grep -q "as you answered:" <<< "$out" && grep -qx -- "- Call me Max.*" <(tr -d '\r' < "$HOME/.claude/CLAUDE.md")
  exit
fi
BIN="$HOME/.wisply/bin"
bad=0
check() {
  local what="$1"
  shift
  if "$@" > /dev/null 2>&1; then echo "ok   $what"; else echo "FAIL $what"; bad=1; fi
}
# A build from source that left Forge out (target/ci has wisply but no wisply-forge) is checked without it.
forge=1
[ -f "target/ci/wisply$EXE" ] && [ ! -f "target/ci/wisply-forge$EXE" ] && forge=
programs() { for p in wisply wisply-full wisply-ui wisply-browser ${forge:+wisply-forge}; do [ -f "$BIN/$p$EXE" ] || return 1; done; }
plugin() { claude plugin list | grep -q "wisply@wisply"; }
videos() {
  local p
  for p in "$BIN"/yt-dlp-*/yt-dlp* "$(command -v yt-dlp)"; do
    [ -f "$p" ] && "$p" --version | grep -q "^20" && return
  done
  return 1
}
model() {
  local d
  d="$(mktemp -d)"
  printf 'model box\npart a mat=oak\n  box 1 1 1 at 0 0.5 0\n' > "$d/box.forge"
  "$BIN/wisply$EXE" forge build "$d/box.forge" -o "$d/box.glb" --png "$d/box.png" && [ -s "$d/box.glb" ] && [ -s "$d/box.png" ]
}
person() {
  local d
  d="$(mktemp -d)"
  [ -s "$BIN/human.bin" ] || return 1
  printf 'model anna\nhuman anna height=1.68 sex=female age=30 top=tshirt\n' > "$d/anna.forge"
  "$BIN/wisply$EXE" forge build "$d/anna.forge" -o "$d/anna.glb" && [ -s "$d/anna.glb" ]
}
doctor() { "$BIN/wisply$EXE" doctor | tail -1 | grep -q "^0 problems"; }
check "every program is in $BIN" programs
check "the Claude Code plugin is installed" plugin
check "Claude Code may run wisply without asking" grep -qF "Bash(wisply *)" "$HOME/.claude/settings.json"
check "the rules are in CLAUDE.md" grep -q "^## Wisply" "$HOME/.claude/CLAUDE.md"
check "yt-dlp is there and starts" videos
if [ "$forge" ]; then
  check "wisply forge builds a model" model
  check "wisply forge builds a person" person
else
  echo "skip wisply forge (not part of this build)"
fi
check "wisply doctor finds no problem" doctor
"$BIN/wisply$EXE" doctor | grep -vE "^ok"
exit $bad
