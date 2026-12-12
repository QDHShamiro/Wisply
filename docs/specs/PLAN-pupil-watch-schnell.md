# Plan: `wisply pupil watch` schnell für lange YouTube-Videos

Stand: 2026-11-29. Gehört zu M3c in `SPEC-pupil.md` (Branch `feat/video-watch`). Entscheidungen P1–P12 aus `SPEC-pupil.md` gelten, hier nicht neu fragen.

## Worum es geht

`wisply pupil watch <YouTube-Link>` soll einem schnell eine brauchbare Übersicht geben, egal wie lang das Video ist. Heute bricht es bei langen Videos ab oder blockiert am Tageslimit.

## Ist-Stand (heute getestet, Video `-YEo4K3UcRk`, 3:59:58)

| Aufruf | Ergebnis |
|---|---|
| `pupil info <Link>` | ok: Titel, Kanal, Länge, Auflösung, Ton, Sprache, Hinweis auf automatische en-Untertitel |
| `pupil captions <Link>` | ok: 968 Zeilen en (automatisch), mit `--start`/`--end` abschnittsweise |
| `pupil watch <Link>` | Fehler: Video passt nicht in eine Anfrage, auch nicht im leichtesten Profil `low_1`. Vorschlag der Meldung: max. 35:01 pro Teil oder `--mode summary` |
| `pupil watch <Link> --mode summary` | Fehler: kostenloses Tageslimit für YouTube-Videozeit aufgebraucht, nichts gesendet. Neuversuch laut Meldung 2026-11-30 09:00 |
| `pupil watch <Link> --start 0:00 --end 35:00` | ok: Profil `low_1`, Modell gemini-3.8-flash, 2 Anfragen. Heute 3 von 16 Anfragen verbraucht |

## Probleme

1. **Kein Auto-Split.** Lange Videos schlagen fehl, statt automatisch in Teile ≤ 35:01 zu zerfallen.
2. **Tageslimit ohne Ausweg.** Wenn das Video-Limit leer ist, gibt es keinen Fallback. Untertitel wären noch verfügbar.
3. **Keine Gesamtansicht.** Der Nutzer bekommt Teilergebnisse, aber kein zusammengeführtes Ergebnis über die ganze Länge.
4. **`--mode summary` unklar.** Ob Summary Video-Quota verbraucht oder nur Untertitel nutzt, ist nicht geprüft.

## Ziele

- A: Lange Videos werden automatisch in Abschnitte ≤ 35:01 geteilt, und die Ergebnisse werden zu einer Zeitleiste zusammengeführt.
- B: Bei leerem Tageslimit gibt es einen Fallback auf Untertitel, mit Hinweis im Output.
- C: Output bleibt wie heute: Zeitstempel, Aktion, Sound-Ereignisse, Hinweis zu Profil und Anfragezahl.
- D: `--start`/`--end` funktionieren weiterhin unverändert.

## Schritte

| Nr | Schritt | Fertig wenn |
|---|---|---|
| S1 | Limit-Logik im Crate `wisply-video` prüfen: Wächter, Leiter, `pupil limits` | Tabelle, welche Stufe bei welchem Limit greift |
| S2 | Auto-Split: Länge lesen, in Stücke ≤ 35:01 schneiden, nacheinander anfragen | 4-h-Video läuft durch, ohne manuelles `--start`/`--end` |
| S3 | Merge: Zeitstempel verschieben, Doppelungen an den Nahtstellen entfernen | Keine doppelten Schritte an Stückgrenzen |
| S4 | Fallback: bei leerem Video-Limit Untertitel-Zusammenfassung, mit Hinweis | Test mit gesetztem leerem Limit zeigt Fallback |
| S5 | `--mode summary` klären (S1-Ergebnis) und entsprechend anpassen | Eindeutige Doku, was es verbraucht |
| S6 | Tests + Live-Test mit Haiku vor dem Merge (Pflicht laut Memory) | Gates grün, Live-Test dokumentiert |

Gates vor jedem Merge: `cargo fmt`, `cargo clippy -- -D warnings`, Tests.

## Offene Entscheidungen

- **Cloud oder lokal?** `watch` nutzt aktuell Gemini (Cloud). Die Pupil-Regel sagt: Videos lokal verarbeiten, keine Kundenstimmen an Cloud. Ob die Watch-Funktion für öffentliche YouTube-Videos Cloud bleiben darf, muss QDHShamiro bestätigen. Bis dahin: keine Änderung an der Modellwahl.
- **Fallback-Qualität.** Untertitel-Zusammenfassung ist nur Text, ohne Bilder. Das sollte im Output klar stehen.

## Verweise

- [[project-pupil-in-wisply]]
- [[feedback-local-transcribe-pupil]]
- `E:/Wisply/SPEC-pupil.md`, Abschnitt Bau-Schritte M3c
