<p align="center">
  <img src="../icon.png" width="104" height="104" alt="Wisply-Icon">
</p>

<h1 align="center">Wisply</h1>

<p align="center"><b>Stop stacking plugins.</b></p>

<p align="center">
  <a href="../../README.md">English</a> · <b>Deutsch</b> · <a href="README.es.md">Español</a> ·
  <a href="README.zh-CN.md">简体中文</a> · <a href="README.ja.md">日本語</a>
</p>

Wisply ist ein Programm für deine KI-App (Claude Code, Codex, Cursor und 10 weitere). Es gibt der KI deinen echten
Browser mit deinen Logins und die Apps auf deinem Computer, als ein paar Zeilen Text statt Screenshots. Dazu bringt
es mit, was du sonst als einzelne Plugins installierst: ein Gedächtnis, eine Code-Karte, kurze Logs, Videos und
Recherche im Web.

## Was es ersetzt

| Aufgabe | Sonst | Mit Wisply |
|---|---|---|
| Webseiten ansehen und klicken | ein Browser-Tool mit Screenshots | `wisply open`, `snap`, `click` |
| Sich über Sitzungen hinweg erinnern | ein Gedächtnis-Plugin | `wisply recall`, `remember` |
| Code finden | ein Code-Karten-Tool | `wisply code` |
| Lange Logs | ein Log-Kürzer | passiert von selbst (Headroom) |
| Videos | ein Video-Tool | `wisply frames` |
| Recherche | ein Recherche-Tool | `wisply research` |

Dazu kommen: Fragen von Claude am Handy beantworten und den PC von dort steuern, Datenbanken lesen, Webseiten nach
jeder Änderung selbst testen, Code im ganzen Projekt sicher umbenennen und 3D-Modelle aus ein paar Zeilen Text
([mehr dazu, Englisch](../forge.md)).
Alles auf einen Blick (Englisch): [docs/features.md](../features.md).

## Das Fenster

`wisply ui` öffnet es: Projekte, Notizen, To-dos, Token-Verbrauch und Neues über KI-Modelle. Unter Windows laufen dort
auch deine KI-Sitzungen mit Claude, Codex und anderen Programmen, als Chat: mitlesen, schreiben oder reden, Fragen mit
einem Klick beantworten, Modell wechseln und sehen, wie viel von deinem Limit verbraucht ist.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../window-dark.png">
  <img src="../window-light.png" width="880" alt="Das Fenster mit Sitzungen von Claude und Codex, mit Beispieldaten">
</picture>

## Gemessen

Eine Seite ansehen: ~15.850 Tokens mit Screenshots, ~440 mit Wisply (−97 %). Ein 14-Minuten-Video: ~14.100 gegen
~518 (−96 %). Jede Zahl lässt sich wiederholen: `wisply bench`, `wisply bench --real`, `wisply bench stack`. Alle
Tabellen stehen in der [englischen README](../../README.md#the-numbers).

## Schnellstart

Gib deiner KI den Link zu dieser Seite und sag *„richte das ein“*. Sie stellt dir ein paar Fragen zum Anklicken (dein
Name, deine Sprache, was sie allein darf) und macht den ganzen Rest. Du kannst die Zeile für dein System auch selbst
ausführen:

**Windows, als normale App:** [Wisply-Setup.exe](https://github.com/QDHShamiro/Wisply/releases/latest/download/Wisply-Setup.exe)
herunterladen und öffnen. Danach geht das Fenster auf; später Windows-Taste drücken und *Wisply* tippen. Updates kommen
von selbst. Die Datei hat keine bezahlte Signatur, Windows fragt deshalb vielleicht einmal: *Weitere Informationen*,
dann *Trotzdem ausführen*.

**Windows** (PowerShell oder Git Bash)

```
curl.exe -fsSLO https://github.com/QDHShamiro/Wisply/releases/latest/download/wisply.exe; ./wisply.exe setup
```

**macOS**

```
curl -fsSLo wisply https://github.com/QDHShamiro/Wisply/releases/latest/download/wisply-macos && chmod +x wisply && ./wisply setup
```

**Linux**

```
curl -fsSLo wisply "https://github.com/QDHShamiro/Wisply/releases/latest/download/wisply-linux-$(uname -m | sed 's/x86_64/x64/;s/aarch64/arm64/')" && chmod +x wisply && ./wisply setup
```

Oder als Plugin in Claude Code:

```
/plugin marketplace add QDHShamiro/Wisply
/plugin install wisply@wisply
/wisply:setup
```

Der Befehl fragt dich zuerst in Fenstern zum Anklicken, wie du arbeiten willst, und richtet dann alles selbst ein.

Andere Apps: [Install](../../README.md#install).

## Was du brauchst

Windows 10/11, macOS oder Linux · Brave, Chrome, Edge oder Firefox · eine KI-App mit MCP. Kein Python,
kein Node, kein Konto.

## Sicherheit

Bank- und Bezahlseiten sind nur lesbar, Kaufen-, Bezahlen- und Löschen-Knöpfe brauchen `--yes`, versteckter Text auf
Seiten kommt nie beim Modell an. Mehr in [SECURITY.md](../../SECURITY.md).

Diese Übersetzung ist kurz. Die vollständige und aktuelle Fassung ist die [englische README](../../README.md).
Lizenz: Apache 2.0.
