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
programs() { for p in wisply wisply-full wisply-ui wisply-browser; do [ -f "$BIN/$p$EXE" ] || return 1; done; }
plugin() { claude plugin list | grep -q "wisply@wisply"; }
videos() {
  local p
  for p in "$BIN"/yt-dlp-*/yt-dlp* "$(command -v yt-dlp)"; do
    [ -f "$p" ] && "$p" --version | grep -q "^20" && return
  done
  return 1
}
doctor() { "$BIN/wisply$EXE" doctor | tail -1 | grep -q "^0 problems"; }
check "every program is in $BIN" programs
check "the Claude Code plugin is installed" plugin
check "Claude Code may run wisply without asking" grep -qF "Bash(wisply *)" "$HOME/.claude/settings.json"
check "the rules are in CLAUDE.md" grep -q "^## Wisply" "$HOME/.claude/CLAUDE.md"
check "yt-dlp is there and starts" videos
check "wisply doctor finds no problem" doctor
"$BIN/wisply$EXE" doctor | grep -vE "^ok"
exit $bad
