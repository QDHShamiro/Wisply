# Wisply Auto (only when the user asks)
- Claude goes through a local Weiche (`ANTHROPIC_BASE_URL` = `127.0.0.1:47851`) that records each request on this PC only (`~/.wisply/auto/requests.jsonl`, task text included). `wisply auto` shows totals. `wisply config auto off` removes the Weiche, `wisply config auto_record numbers|off` keeps no text or nothing. The `/model` entry "Wisply Auto" is off until its benchmark passed (`wisply config auto_pick on` tries it). Never edit `ANTHROPIC_BASE_URL` in the settings by hand.
- When the hint says a Wisply update is ready: ask the user once with AskUserQuestion; only on yes run `wisply update --restart <session id from the hint>` as the last step.

