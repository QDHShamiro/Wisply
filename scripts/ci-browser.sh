#!/usr/bin/env bash
set -u
OUT="$RUNNER_TEMP/selftest.txt"
case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*) EXE=.exe ;;
  *) EXE= ;;
esac
BIN="${WISPLY_BIN:-target/ci}"
[ -x "$BIN/wisply$EXE" ] || BIN=target/release
"$BIN/wisply$EXE" setup --manual
L="$HOME/.wisply/bin/wisply$EXE"
OWN="$HOME/.wisply/bin/wisply-browser$EXE"
STATUS=0

in_chrome() {
  mv "$OWN" "$OWN.off"
  HOST="$HOME/.wisply/dev.qdhshamiro.wisply.json"
  PROFILE="$RUNNER_TEMP/cft-profile"
  mkdir -p "$PROFILE/NativeMessagingHosts"
  cp "$HOST" "$PROFILE/NativeMessagingHosts/"
  if [ -n "$EXE" ]; then
    WIN_HOST=$(cygpath -w "$HOST")
    for key in "Google\\Chrome for Testing" "Google\\Chrome" "Chromium"; do
      reg add "HKCU\\Software\\$key\\NativeMessagingHosts\\dev.qdhshamiro.wisply" //ve //t REG_SZ //d "$WIN_HOST" //f > /dev/null
    done
  fi
  if [ "$(uname -s)" = Linux ]; then
    export DISPLAY=:99
    Xvfb :99 -screen 0 1600x1000x24 > /dev/null 2>&1 &
    sleep 1
  fi
  CHROME=$(npx -y @puppeteer/browsers install chrome@stable --path "$RUNNER_TEMP/cft" | tail -1)
  CHROME="${CHROME#* }"
  echo "chrome: $CHROME"
  EXTRA=""
  [ "$(uname -s)" = Linux ] && EXTRA="--no-sandbox"
  EXT="$HOME/.wisply/extension"
  [ -n "$EXE" ] && EXT=$(cygpath -w "$EXT")
  "$CHROME" $EXTRA --user-data-dir="$PROFILE" --no-first-run --no-default-browser-check --disable-search-engine-choice-screen \
    --load-extension="$EXT" --window-size=1300,900 about:blank > "$RUNNER_TEMP/chrome.log" 2>&1 &
  for _ in $(seq 1 60); do
    "$L" status 2> /dev/null | grep -q "^browser .* | ext " && break
    sleep 0.5
  done
  "$L" status
  "$L" selftest | tee "$OUT"
  grep -E "^(FAIL|SKIP)" "$OUT" | sed 's/^/::warning title=selftest::/' || true
  if ! tail -1 "$OUT" | grep -qE "^([0-9]+)/\1 passed$"; then
    tail -25 "$RUNNER_TEMP/chrome.log"
    tail -40 "$HOME/.wisply/daemon.log"
    STATUS=1
  fi
  if [ -n "$EXE" ]; then
    taskkill //F //IM chrome.exe > /dev/null 2>&1
    HEADLESS_CHROME=$(cygpath -w "$CHROME")
  else
    pkill -f "user-data-dir=$PROFILE" > /dev/null 2>&1
    HEADLESS_CHROME="$CHROME"
  fi
  sleep 2
  if "$L" headless start --browser "$HEADLESS_CHROME" && "$L" open https://example.com --text | tee "$RUNNER_TEMP/headless.txt" | grep -q "Example Domain"; then
    "$L" headless stop
  else
    "$L" headless stop
    tail -25 "$HOME/.wisply/headless.log"
    tail -40 "$HOME/.wisply/daemon.log"
    STATUS=1
  fi
  mv "$OWN.off" "$OWN"
}

# GitHub's Intel Macs have no graphics card: Chrome stops answering there after the first page, with a window or without.
[ "$(uname -sm)" = "Darwin x86_64" ] || in_chrome

"$L" stop
"$L" browser use wisply
if "$L" open https://example.com --text | tee "$RUNNER_TEMP/own.txt" | grep -q "Example Domain"; then
  "$L" browser status
else
  echo "::warning title=own browser::the Wisply browser did not read example.com"
  cat "$RUNNER_TEMP/own.txt"
  tail -40 "$HOME/.wisply/daemon.log"
  [ -z "$EXE" ] && timeout 8 "$OWN" 2>&1 | tail -20
  STATUS=1
fi
# This is what `wisply setup` runs on a computer where the extension is in no browser yet. Outside Windows Wisply's own
# browser has no debugger and leaves some checks out: OWN_LEAST is what it can do there, raise it with every step ahead.
OWN_LEAST=158
OWN_OUT="$RUNNER_TEMP/selftest-own.txt"
"$L" selftest | tee "$OWN_OUT"
grep -E "^(FAIL|SKIP)" "$OWN_OUT" | sed 's/^/::warning title=selftest own browser::/' || true
if ! tail -1 "$OWN_OUT" | grep -qE "^([0-9]+)/\1 passed$"; then
  tail -40 "$HOME/.wisply/daemon.log"
  PASSED=$(tail -1 "$OWN_OUT" | grep -oE "^[0-9]+")
  if [ -n "$EXE" ] || [ "${PASSED:-0}" -lt "$OWN_LEAST" ]; then
    STATUS=1
  fi
fi
"$L" browser use auto
exit $STATUS
