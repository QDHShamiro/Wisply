---
description: Remote Control for this chat with Wisply Auto on (restarts it here, straight to Anthropic); "off" goes back
disable-model-invocation: true
argument-hint: "[off]"
---
Run `wisply rc --here $ARGUMENTS --session ${CLAUDE_SESSION_ID}` with Bash. Run nothing else before or after it.
If its output starts with `restarting`, answer in one short line in the user's language: this chat restarts in a
second in this terminal with Remote Control on and the model it names (or, with `off`, back on Wisply Auto). Then end
the turn: the restart ends this Claude.
Otherwise give its output in one or two lines in the user's language, and if it starts with `err:` the command it names.
