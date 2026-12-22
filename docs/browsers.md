# Browsers

Wisply drives Chromium browsers and Firefox through its extension, and it has a browser of its own.

## Wisply's own browser

It needs no extension and no setup: web commands take it when no other browser is connected, and `wisply browser show`
brings its window up. On Windows it does what a Chromium browser does. On macOS and Linux it runs on the system's WebKit, which has no
debugger for Wisply:

- Clicks and typing are page events, as in Firefox. `viewport` changes the size, without touch.
- A page that asks "Really delete?" hears "cancel" at once. `wisply dialog accept` does the click again and says yes.
- `js` stops on pages whose Content Security Policy forbids running code.
- Embedded frames, pdf, cookies and drag need another browser. The answer says so.

## Browsers with the extension

Built in: Brave (also Beta, Nightly), Chrome (also Beta, Canary), Edge (also Beta, Dev), Vivaldi, Opera, Opera GX,
Arc, Yandex, Chromium, Thorium, Supermium, Comet, Whale, Iron, Epic, Slimjet, Maxthon, and Firefox (also Developer
Edition, Nightly), LibreWolf, Zen, Floorp, Waterfox.

`wisply browser list` shows which of them Wisply found. `wisply browser use <name>` picks one (`auto` tries them in order).

## Firefox

`wisply setup` writes a Firefox copy of the extension to `~/.wisply/extension-firefox` and registers the native host
for Firefox. Then, in Firefox:

1. open `about:debugging#/runtime/this-firefox`
2. Load Temporary Add-on
3. pick `~/.wisply/extension-firefox/manifest.json`

Firefox removes a temporary add-on when it closes, so do this again after a restart (until a signed build is out).

Firefox has no debugger API for extensions, so Wisply clicks and types there with page events instead of real input.
Reading, snap, click, type, fill, press, scroll, hover, shot, js, fetch, cookies, storage, upload and tabs work.
These need a Chromium browser and say so: pdf, net, console, viewport, dialog, drag, proof video.
`js` and `fetch` also stop on pages whose Content Security Policy forbids running code.

## Add your own browser

Any Chromium-based browser works. One command:

    wisply browser add mybrowser C:\Apps\MyBrowser\mybrowser.exe mybrowser://extensions

The last word (the extensions page) is optional. Then run `wisply setup` (loads the extension) and `wisply stop`.

A Firefox fork works the same way: give `about:debugging#/runtime/this-firefox` as the page.

Or edit `~/.wisply/browsers.toml` yourself:

    [[browser]]
    name  = "mybrowser"                      # required
    exe   = "C:/Apps/MyBrowser/mybrowser.exe" # required; a full path, or a path under Program Files / LocalAppData
    page  = "mybrowser://extensions/"        # optional, default chrome://extensions/ (about:... means a Firefox fork)
    host  = ["Software\\MyBrowser"]          # optional; Windows registry key (or config folder on macOS/Linux) for native messaging
    marks = ["mybrowser"]                    # optional; words in the program name, default is the name

Entries in `browsers.toml` win over built-in ones with the same name. Safari is not supported.
