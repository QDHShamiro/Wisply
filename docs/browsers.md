# Browsers

Wisply drives Chromium browsers and Firefox through its extension, and it has a browser of its own.

## Wisply's own browser

It needs no extension and no setup: web commands take it when no other browser is connected, and `wisply browser show`
brings its window up. On Windows it does what a Chromium browser does. On macOS and Linux it runs on the system's WebKit, which has no
debugger for Wisply:

- Clicks and typing are page events, as in Firefox. `viewport` changes the size, without touch.
- A page that asks "Really delete?" hears "cancel" at once. `wisply dialog accept` does the click again and says yes.
- Embedded frames, `pdf`, `cookies`, `drag` and `js` on pages with a strict Content Security Policy work.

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
Every command works, these a little differently:

- `viewport` puts the tab into a window of its own with that size, without touch. `wisply viewport reset` puts it back.
- `pdf` is a picture of the page per A4 sheet, with the page's text and links over it.
- `drag` inside a frame of another site needs a Chromium browser. The answer says so.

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

Entries in `browsers.toml` win over built-in ones with the same name.

## Safari

Safari takes no extension from outside the App Store, so on a Mac Wisply steers it through Apple's own scripting:

    wisply browser use safari

Safari asks for two things once: Settings > Advanced > "Show features for web developers", then Settings > Developer >
"Allow JavaScript from Apple Events". macOS asks once whether Wisply may control Safari. `wisply browser use auto` goes
back to the other browsers.

Reading, clicking, typing, forms, scrolling, dialogs, tabs and `js` work as in the other browsers, with the logins you
already have in Safari. What Apple's scripting does not offer:

- `pdf`: Safari makes one only from its own menu.
- `cookies` shows what the page itself may see, not the ones hidden from scripts. Logins cannot be taken over from
  another browser; sign in once in Safari and it stays signed in.
- Embedded frames from another site cannot be read or clicked.
- A picture shows the tab in front of its window, so a tab behind another one is not photographed.
- Tabs that Wisply opens are visible in Safari's window.
- A dialog that opens while its page still loads can only be closed, which means no, and its text cannot be read. Safari
  then loads nothing in that tab for up to a minute, so Wisply opens the next address in a new window.
- `console` knows a page's errors from the moment Wisply is in it, not the ones before.
