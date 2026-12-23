#!/usr/bin/env bash
# One real browser on a clean computer: installed, set up with `wisply setup <browser>`, then the whole self-test in it.
#   scripts/ci-real.sh install <browser>
#   scripts/ci-real.sh test <browser>
set -u
cd "$(dirname "$0")/.."
WHAT="$1"
NAME="$2"
case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*) EXE=.exe ;;
  *) EXE= ;;
esac
TMP="${RUNNER_TEMP:-/tmp}"
L="$HOME/.wisply/bin/wisply$EXE"

# The first of the given programs that is there.
first() {
  local p
  for p in "$@"; do [ -f "$p" ] && echo "$p" && return; done
  return 1
}

where() {
  if [ -z "$EXE" ]; then
    case "$NAME" in
      brave) command -v brave-browser ;;
      *) command -v "$NAME" ;;
    esac
    return
  fi
  local pf="/c/Program Files" x86="/c/Program Files (x86)" own="$HOME/AppData/Local"
  case "$NAME" in
    brave) first {"$pf","$x86","$own"}/BraveSoftware/Brave-Browser/Application/brave.exe ;;
    chrome) first {"$pf","$x86","$own"}/Google/Chrome/Application/chrome.exe ;;
    edge) first {"$x86","$pf"}/Microsoft/Edge/Application/msedge.exe ;;
    opera) first {"$pf","$own/Programs","$own","$x86"}/Opera/{opera,launcher}.exe ;;
    vivaldi) first {"$pf","$own","$x86"}/Vivaldi/Application/vivaldi.exe ;;
    firefox) first {"$pf","$x86"}/"Mozilla Firefox"/firefox.exe ;;
  esac
}

# Safari takes no extension. What a user allows with one click each is written down here, for every program of this job
# that macOS may ask about.
let_safari() {
  local db who
  for db in "$HOME/Library/Application Support/com.apple.TCC/TCC.db" "/Library/Application Support/com.apple.TCC/TCC.db"; do
    for who in /bin/bash /usr/bin/osascript /opt/hca/hosted-compute-agent /opt/hca/start_hca.sh \
      /usr/local/opt/runner/provisioner/provisioner /usr/local/opt/runner/runprovisioner.sh \
      "$HOME/.wisply/bin/wisply" "$HOME/.wisply/bin/wisply-full" "$HOME/.wisply/bin/wisply-browser"; do
      sudo sqlite3 "$db" "INSERT OR REPLACE INTO access (service, client, client_type, auth_value, auth_reason, auth_version,
        indirect_object_identifier_type, indirect_object_identifier, flags, last_modified) VALUES ('kTCCServiceAppleEvents',
        '$who', 1, 2, 3, 1, 0, 'com.apple.Safari', 0, strftime('%s','now'));"
    done
  done
  sudo killall tccd || true
  # Its settings are there after its first start.
  open -a Safari; sleep 6; osascript -e 'tell application "Safari" to quit'; sleep 2
  for db in com.apple.Safari "$HOME/Library/Containers/com.apple.Safari/Data/Library/Preferences/com.apple.Safari"; do
    for who in AllowJavaScriptFromAppleEvents IncludeDevelopMenu; do defaults write "$db" "$who" -bool true; done
  done
}

from_vendor() {
  local file="$TMP/browser-setup.exe" url
  case "$NAME" in
    brave)
      curl -fsSL -o "$file" https://github.com/brave/brave-browser/releases/latest/download/BraveBrowserStandaloneSilentSetup.exe && "$file" ;;
    opera)
      curl -fsSL -o "$file" https://net.geo.opera.com/opera/stable/windows \
        && "$file" /silent /allusers=1 /launchopera=0 /setdefaultbrowser=0 /desktopshortcut=0 ;;
    vivaldi)
      url=$(curl -fsSL https://vivaldi.com/download/ | grep -oE 'https://downloads\.vivaldi\.com/stable/Vivaldi\.[0-9.]+\.x64\.exe' | head -1)
      curl -fsSL -o "$file" "$url" && "$file" --vivaldi-silent --do-not-launch-chrome --system-level ;;
  esac
}

if [ "$WHAT" = install ] && [ "$NAME" = safari ]; then
  let_safari
  exit 0
fi

if [ "$WHAT" = install ]; then
  if ! where > /dev/null; then
    if [ -n "$EXE" ]; then
      choco install "$NAME" -y --no-progress --limit-output || true
      where > /dev/null || MSYS_NO_PATHCONV=1 from_vendor
      for _ in $(seq 1 60); do where > /dev/null && break; sleep 2; done
    elif [ "$NAME" = brave ]; then
      curl -fsS https://dl.brave.com/install.sh | sh
    fi
  fi
  if [ "$NAME" = edge ]; then
    MSYS_NO_PATHCONV=1 reg add 'HKLM\SOFTWARE\Policies\Microsoft\Edge' /v HideFirstRunExperience /t REG_DWORD /d 1 /f
    MSYS_NO_PATHCONV=1 reg add 'HKLM\SOFTWARE\Policies\Microsoft\Edge' /v StartupBoostEnabled /t REG_DWORD /d 0 /f
    taskkill //F //IM msedge.exe || true
  fi
  [ "$NAME" = firefox ] && npm install -g --no-fund --no-audit web-ext
  echo "$NAME: $(where || echo missing)"
  where > /dev/null
  exit
fi

if [ "$(uname -s)" = Linux ]; then
  export DISPLAY=:99
  Xvfb :99 -screen 0 1600x1000x24 > /dev/null 2>&1 &
  sleep 1
fi

evidence() {
  "$L" shot screen
  "$L" windows
  tail -40 "$HOME/.wisply/daemon.log"
  [ -f "$TMP/browser.log" ] && tail -30 "$TMP/browser.log"
  true
}
connected() { "$L" status 2> /dev/null | grep -qE "^browser .*$NAME"; }

BIN="${WISPLY_BIN:-target/ci}"
if [ "$NAME" = safari ]; then
  "$BIN/wisply" setup --manual
  "$L" status
  "$HOME/.wisply/bin/wisply-browser" --safari > "$TMP/browser.log" 2>&1 &
  for _ in $(seq 1 120); do connected && break; sleep 0.5; done
elif [ -z "$EXE" ] || [ "$NAME" = firefox ]; then
  # Outside Windows nothing can press the buttons of the extensions page. Firefox takes an unsigned add-on for one
  # session only: Mozilla's own tool loads it.
  "$BIN/wisply$EXE" setup --manual
  if [ "$NAME" = firefox ]; then
    web-ext run --source-dir "$HOME/.wisply/extension-firefox" --firefox "$(where)" --no-input --no-reload \
      --start-url about:blank > "$TMP/browser.log" 2>&1 &
  else
    "$(where)" --no-sandbox --user-data-dir="$HOME/.config/BraveSoftware/Brave-Browser" --no-first-run \
      --no-default-browser-check --load-extension="$HOME/.wisply/extension" --window-size=1300,900 about:blank \
      > "$TMP/browser.log" 2>&1 &
  fi
  for _ in $(seq 1 180); do connected && break; sleep 0.5; done
else
  "$BIN/wisply$EXE" setup "$NAME"
fi
"$L" status
if ! connected; then
  echo "::error title=$NAME::the extension is not connected after the setup"
  evidence
  exit 1
fi
[ "$NAME" = safari ] || "$L" browser use "$NAME"
OUT="$TMP/selftest.txt"
"$L" selftest web | tee "$OUT"
grep -E "^(FAIL|SKIP)" "$OUT" | cut -c1-300 | sed "s/^/::warning title=$NAME::/"
LAST=$(tail -1 "$OUT")
echo "::notice title=$NAME::$LAST"
# What a browser is known to miss today: the number only ever goes up, until all of them pass everything.
case "$NAME" in
  firefox) [ -n "$EXE" ] && AT_LEAST=85 || AT_LEAST=94 ;;
  *) AT_LEAST=all ;;
esac
PASSED=$(echo "$LAST" | grep -oE "^[0-9]+" || echo 0)
if [ "$AT_LEAST" != all ] && [ "$PASSED" -ge "$AT_LEAST" ]; then
  evidence
  exit 0
fi
if ! echo "$LAST" | grep -qE "^([0-9]+)/\1 passed$"; then
  evidence
  exit 1
fi
