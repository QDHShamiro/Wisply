# Browsers

Wisply drives any Chromium browser through its extension.

Built in: Brave (also Beta, Nightly), Chrome (also Beta, Canary), Edge (also Beta, Dev), Vivaldi, Opera, Opera GX,
Arc, Yandex, Chromium, Thorium, Supermium, Comet, Whale, Iron, Epic, Slimjet, Maxthon.

`wisply browser list` shows which of them Wisply found. `wisply browser use <name>` picks one (`auto` tries them in order).

## Add your own browser

Any Chromium-based browser works. One command:

    wisply browser add mybrowser C:\Apps\MyBrowser\mybrowser.exe mybrowser://extensions

The last word (the extensions page) is optional. Then run `wisply setup` (loads the extension) and `wisply stop`.

Or edit `~/.wisply/browsers.toml` yourself:

    [[browser]]
    name  = "mybrowser"                      # required
    exe   = "C:/Apps/MyBrowser/mybrowser.exe" # required; a full path, or a path under Program Files / LocalAppData
    page  = "mybrowser://extensions/"        # optional, default chrome://extensions/
    host  = ["Software\\MyBrowser"]          # optional; Windows registry key (or config folder on macOS/Linux) for native messaging
    marks = ["mybrowser"]                    # optional; words in the program name, default is the name

Entries in `browsers.toml` win over built-in ones with the same name. Firefox is not supported (different extension system).
