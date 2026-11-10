# Ausführlicher Status gegen Plan — TBD-Editor (Stand 2026-11-10, 22:06)

Zweck: Diese Session (`marktext-le-translation`) später fortsetzen können. Kurzfassung steht in `docs/STATUS.md`, Überblick in `docs/EXECUTIVE_SUMMARY.md`. Hier: alles, was für das Weitermachen nötig ist.

## 1. Kurzfazit
- Es gibt **noch keine nutzbare App**. Vorhanden ist ein Tauri-Fenster „TBD-Editor 0.1.0" und ein vollständiger, gegen Upstream-Goldens geprüfter **Headless-Kern**: State-Typen, Block-Baum, kompletter Markdown-Exporter, kompletter Inline-Lexer, TOC/Slugs.
- Phase 0 ca. 40 % (Fundament steht, alle Spikes offen). Phase 1 ca. 75 % (es fehlt der Importer und Feinschliff). Phase 2–10 nicht begonnen.
- Qualitätsnachweis: 3 Profile × 1357 Dokumente (`fixtures/golden`): **G-EXPORT 100 % identisch, G-INLINE 100 % identisch, 0 Deviations** (`fixtures/deviations.toml` ist leer). G-STATE ist noch nicht gemessen (braucht den Importer).
- Tests: `cargo test --workspace --all-features` 329 grün. Gates grün: `cargo fmt`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `xtask check-wasm`, `xtask check-deps`, `cargo deny check`.

## 2. Git-Stand (wichtig)
- Remote `origin` (GitHub, privat). **Alle `task/*`-Branches sind gepusht** (bis `task/P1-16-toc`). `main` wurde per Fast-Forward auf `task/P1-16-toc` gezogen und gepusht (enthält alles bis P1-16).
- Aktueller Branch: `task/P1-16-toc`. Die `task/*`-Branches bilden eine lineare Kette, jeder enthält den vorigen: `P1-11` → `P1-12` → `P1-12-rest` → `P1-12-brackets` → `P1-12-delimiters` → `P1-13-consume` → `P1-14-lexer` → `P1-16-toc`. (`P1-15` ist ein älterer Branch aus derselben Kette.)
- Commits der letzten Sitzung (neu → alt): Spec-Ports + Reference-Link-Fix (`f13cf8d`), P1-16 TOC/Slugs (`ee73cb9`), Doku (`6a854bc`), P1-14 Lexer/Projection/Golden-Test (`3f56752`), P1-13 consume (`64bba31`, `b71aec8`) + Frame (`6fb96a9`), P1-12 delimiters (`64b2e8b`), brackets (`3bb2a79`).
- Arbeitsbaum sauber (nur `GETTING_STARTED.md` untracked).
- `GETTING_STARTED.md` bleibt absichtlich untracked. `.orchestrate/` ist gitignored; die Prompts liegen unter `docs/orchestration/<ID>/`.
- Offen für dich: Merge nach `main` und Push **nur auf deine Anweisung**. Vorschlag: `task/P1-16-toc` nach `main` mergen (linear, fast-forward möglich), dann pushen.

## 3. Plan vs. Ist — Phasen

| Phase | Plan (Roadmap) | Ist | Anteil |
|---|---|---|---|
| P0 Fundament & Spikes | Workspace, Upstream-Pin, Golden-Pipeline, Orchestrator, Spikes S1–S5, Gate G0 | Workspace, Pin, Golden-Pipeline, Web-Workspace + WASM-Smoke, Tauri-App + CI-Datei fertig; alle Spikes, Symbolindex, Orchestrator-Skript, Gate G0 offen | ~40 % |
| P1 Headless-Modell & Markdown-I/O | verlustfreier Import/Export, Inline-Lexer, TOC; Gate G1 | State, Offsets, Baum, Exporter, Lexer, TOC fertig; Importer, Round-trip-Invarianten, Perf-Budgets offen | ~75 % |
| P2 Editierkern | Selektion, Operationen, Undo, Eingaberegeln, Clipboard, Suche | nicht begonnen | 0 % |
| P3 WASM-Fassade & Rendering | `tbd-core-wasm`-API, Renderer, Virtualisierung | nicht begonnen (nur Smoke-Test im Web-Workspace) | 0 % |
| P4 Editor-UX | Eingabe/IME, Cursor, Hit-Testing, Navigation, Floats | nicht begonnen | 0 % |
| P5 Backend & Shell | ~220 IPC-Kanäle als Rust-Commands, Menüs, Fenster/Tabs, Dialoge | nicht begonnen (nur leeres Tauri-Fenster) | 0 % |
| P6 Workspace/FS | Datei-IO, Encodings, atomares Speichern, Watcher | nicht begonnen | 0 % |
| P7–P10 | Rich Content, Modi/Export, Härtung/Release, macOS | nicht begonnen | 0 % |

## 4. Plan vs. Ist — Tasks

### Phase 0 (`tasks/P0.md`)
| Task | Inhalt | Stand |
|---|---|---|
| P0-01 | Cargo-Workspace + xtask (`check-deps`, `check-wasm`) | fertig |
| P0-02 | Upstream-Submodul auf `a520bef` + SHA-Prüfung | fertig |
| P0-03 | Upstream-Symbolindex | **offen** |
| P0-04 | Golden-Exporter (State, Export, Inline) — 12 214 Dateien | fertig |
| P0-05 | Spike: Edit-Szenarien-Goldens (G-EDIT) | **offen** |
| P0-06 | Spike S1 Tauri-Baseline (Start, Speicher, Linux/NVIDIA) | **offen — Messung durch Mensch** |
| P0-07 | Spike S2 Eingabe/IME (WebView2, WebKitGTK) | **offen — Mensch testet** |
| P0-08 | Spike S3 WASM-Grenze (Größe, Latenz) | **offen** |
| P0-09 | Spike S4 comrak-sourcepos → Muya-State | **offen; blockiert den Importer P1-07..09** |
| P0-10 | Issue-Tracker-Auswertung | fertig |
| P0-11 | Gate G0 (RFC verabschieden) | **offen** |
| P0-12 | Spike S5 Upstream-Renderer auf Tauri + IPC-Inventar | **offen** (siehe §8, Empfehlung) |
| P0-13 | Orchestrator-Skript | **offen** (Ersatz: `tools/extract_task.py` + aider-Ketten) |
| P0-14 | pnpm-Web-Workspace + WASM-Smoke (Vitest, Playwright chromium + webkit) | fertig |
| P0-15 | Tauri-v2-App + CI-Workflow | fertig (CI **nie real gelaufen**, nur Syntax geprüft) |

### Phase 1 (`tasks/P1.md`)
| Task | Inhalt | Stand |
|---|---|---|
| P1-01 | State-Typen, Round-trip aller Goldens | fertig |
| P1-02 | UTF-8↔UTF-16-Offsets (Proptests) | fertig |
| P1-03 | Block-Baum (Arena, stabile IDs) | fertig |
| P1-04 | Exporter: Dokument, Grenzen, Blattblöcke | fertig |
| P1-05 | Exporter: Container, Listen, Tabellen | fertig (alle Export-Goldens identisch) |
| P1-06 | Golden-Harness + Deviation-Lock + `xtask report` | fertig; Report kennt G-INLINE noch nicht (siehe §7) |
| P1-07 | Importer: comrak, Blattblöcke | **offen, blockiert durch P0-09** |
| P1-08 | Importer: Container, Listen, Tabellen, Alerts, Fußnoten | **offen, blockiert** |
| P1-09 | Importer: Referenzdefinitionen, Leerzeilen, Optionen | **offen, blockiert** |
| P1-10 | Round-trip-Invarianten + Konformitätsbericht | **offen** (braucht Importer) |
| P1-11 | Inline-Tokenmodell, Features, Profile, Regeln | fertig |
| P1-12 | Inline-Scanner (Code-Span, Delimiter, Brackets, Link-Ziele, Raw-HTML, Autolinks, …) | fertig |
| P1-13 | consume-Funktionen + Lexer-Frame (`frame.rs`, `consume.rs`) | fertig |
| P1-14 | Lexer-Einstieg `tokenize`, `projection.rs`, Golden-Inline-Tests | fertig: alle 4071 Dokumente identisch. **Fehlt:** Criterion-Bench `tokenize` (nur Probe, siehe §7), benannte Upstream-Tests teilweise (siehe §6) |
| P1-15 | Referenzdefinitionen + Label-Folding | erste Hälfte fertig; **zweite Hälfte offen:** die Upstream-Goldens laufen ohne Labels, daher ersetzen die portierten Specs (`referenceLinkImageAnchor`, `referenceDefinitions`) den Golden-Test; `collect_labels` nimmt `&[State]`, nicht `&Document` wie im Task |
| P1-16 | TOC + GitHub-Slugs (`tbd-markdown/src/{toc.rs,util/slug.rs}`) | fertig; Abweichungen in §5 |
| P1-17 | Perf-Baselines und Budgets in CI | **offen** |

Gate G1 (Plan): G-STATE/G-EXPORT/G-INLINE grün, Round-trip-Proptests, 1 MB Import+Export < 50 ms nativ / < 150 ms WASM. Davon erfüllt: G-EXPORT, G-INLINE. Offen: G-STATE, Round-trip, Perf.

## 5. Abweichungen vom Plan / Entscheidungen, die du kennen solltest
1. **Dependencies (neu):** `tbd-markdown` hängt jetzt von `tbd-inline` (Pfad) und `regex = "1"` ab. Beide waren im Workspace schon freigegeben, aber der Task P1-16 nennt sie nicht. Zu bestätigen oder zu verwerfen (Alternative: Slug ohne Regex mit `char`-Kategorien, ungenauer).
2. **TOC-Slugs:** Der Task sagt „doppelte Slugs bekommen `-1`, `-2`"; Upstream `getTOC` tut das nicht (`githubSlug` = rohe Slug). Umgesetzt: `github_slug` wie Upstream **und** zusätzliches Feld `anchor` mit Deduplizierung. Nur Top-Level-Überschriften (wie `scrollPage.children`). Emoji-Überschrift `Party 🎉` ergibt `party-` (wie in JS).
3. **Offsets:** Scanner/Lexer arbeiten mit UTF-8-Byte-Offsets; nur `Token::to_golden_json` konvertiert nach UTF-16 (`range16`).
4. **Emoji-Tabelle fehlt:** `tokens_to_plain_text` liefert für Emojis den Raw-Text `:code:` (Upstream: Glyph aus `validEmoji`). Betrifft Alt-Texte von Bildern und TOC-Inhalte mit bekannten Shortcodes. Goldens decken es nicht auf.
5. **Rekursion:** `fill_deferred` (Lexer, HTML-/Bild-Inhalte) ist rekursiv; Upstream vermeidet Stack-Tiefe bewusst. Extrem tiefe Verschachtelung (Tausende Ebenen) ist ungetestet.
6. **`match_at`** schneidet `&src[index..]`: Lookbehinds am Matchanfang sehen kein Vorzeichen (Upstream: sticky Regex auf Gesamtstring). Bisher kein Golden-Fehler.
7. **`VOID_HTML_TAGS`** wurde aus dem Gedächtnis geschrieben, nicht gegen das Paket `html-tags` geprüft.
8. **Lexer-Performance:** erste-Byte-Filter vor den Regeln (verhaltensneutral) senkten 10 000 Zeichen Fließtext von ~146 ms auf ~1,6 ms (Release); 2500 Emphasen ~6 ms. Ziel im Task: < 2 ms für einen 10 000-Zeichen-Absatz — Fließtext knapp erreicht, nicht als Bench verankert.

## 6. Qualitätslage Inline-Lexer — was Goldens nicht abdecken
Die Goldens laufen ohne Labels, ohne `highlightSyntax`, ohne `inlineDiff`. Dafür wurden Upstream-Specs portiert (`crates/tbd-inline/tests/spec_ports.rs`, 22 Tests: referenceLinkImageAnchor, bracketExtensions, markSyntax, inlineDiffSyntax). Dabei wurde ein **echter Fehler** gefunden und behoben: Vollständige Referenzlinks `[text][ref]` hatten leere `children` (consume_link parste die Beschreibung nur für Inline-Links).
- **S2 nicht abgeschlossen:** der aider-Lauf (Prompt `.orchestrate/P1-14/promptS2.md`, Kette `chainS2.sh`; emojiWordBoundary, hardLineBreak, imageDescription, texMathDollars, linkHtmlPrecedence) hatte nach 30 min noch nichts geschrieben und wurde um 22:06 abgebrochen. Neu starten mit weniger Specs je Lauf (z. B. zwei). Ergebnisse nicht blind übernehmen: der Lexer ist das Prüfobjekt, Testerwartungen des lokalen Modells waren schon mehrfach falsch.
- Noch nicht portiert: texMathSingleBackslash, texMathDoubleBackslash, texMathGfmInline, inlineFollowups, autoLinkEncoding, escapesAndEntities, htmlTagMarker, imageMounts/imageResources, inlineMathEscape, doubleDollarMath, mathDisplay, outlineTextRendering, rawHtml*-Specs, searchHighlights (Phase 2), contracts, commonmarkExamples (durch Goldens abgedeckt).

## 7. Offene Punkte / Lücken (konkret)
- `xtask report` / `docs/conformance.md`: G-INLINE und G-STATE stehen auf „not yet measured". G-INLINE-Lauf in den Report einbauen (der Test `crates/tbd-inline/tests/golden_inline.rs` bindet `xtask/src/deviations.rs` per `#[path]` ein, Muster wie `tbd-markdown/tests/golden_export.rs`).
- Criterion-Bench `crates/tbd-inline/benches/tokenize.rs` (Task P1-14/P1-17) fehlt; derzeit nur der ignorierte Test `lexer_perf_probe` in `lexer.rs`.
- Search-Highlights (`applySearchHighlights`) sind bewusst Phase 2.
- `ReferenceDefinitionIndex` (Revision-Cache) existiert, ist aber ungetestet gegen einen echten Editor-Zyklus (kommt in P2).
- `docs/known-issues.md` aktuell halten (siehe dort: aider-Timeouts, Regex-Übersetzungsfehler, Testnamen-Schattierung, Emoji-Tabelle).

## 8. Empfehlung zum weiteren Vorgehen (Entscheidung liegt bei dir)
Die Einschätzung aus der Sitzung: Der Rest bis zu einer **nutzbaren App** (Importer, P2, P3, P4, Datei-IO) ist ein Aufwand von eher Monaten als Wochen; P4 (Eingabe/IME/Cursor) ist das größte Risiko, weil dort kein Golden-Prüfnetz existiert und ein kleines lokales Modell am schwächsten ist. Vorschlag: **Zweistufig fahren.**
1. Spike **P0-12** zuerst: den bestehenden MarkText-/Muya-Renderer (TypeScript) im Tauri-Fenster laufen lassen, Rust nur für Datei-IO/Backend. Vermutlich in Tagen bis wenigen Wochen eine benutzbare App (nicht geprüft).
2. Danach den fertigen Rust-Kern gezielt einhängen, wo er messbar etwas bringt (Export, Lexer, TOC), statt den Editor komplett neu zu bauen.
Entscheidungspunkt: Gate G0 (P0-11, RFC verabschieden).

## 9. So geht es weiter (Reihenfolge)
1. S2 neu starten (kleinere Portionen), Ergebnisse prüfen, Fehler vom Lexer vs. Testerwartung trennen.
2. Entscheiden: Empfehlung §8 annehmen? Falls ja → P0-12 (Spike S5) vorbereiten; sonst P0-09 (comrak-Spike) für den Importer.
3. P1-15 Rest + Report-Integration G-INLINE (kleine L-Tasks), Bench `tokenize` (P1-17-Teil).
4. Merge-Strategie klären: `task/P1-16-toc` → `main`, Push auf Anweisung.
5. Weitere Specs portieren (§6, Liste), Emoji-Tabelle ergänzen.

## 10. Arbeitsweise (Ablauf, den diese Session benutzt hat)
- Lokales Modell (aider + Strata Qwen3.6-35B, 65 k Kontext) schreibt Code; Claude schreibt Prompts, prüft, korrigiert mechanische Fehler von Hand und berichtet das.
- Prompt: `.orchestrate/<ID>/prompt*.md` (Kopie unter `docs/orchestration/<ID>/`). Aufruf im Hintergrund über Kettenskripte, z. B. `.orchestrate/P1-16/chain.sh`:
  `source <(grep '^export' ~/.bashrc | grep -E 'OPENAI|TBD'); aider --model "$TBD_MODEL" --no-show-model-warnings --map-tokens 0 --read AGENTS.md --read <Refs> --message-file <Prompt> <Zieldateien>`
- Danach immer: `cargo fmt`; `cargo clippy --workspace --all-targets --all-features -- -D warnings`; Task-Tests; `xtask check-wasm`, `check-deps`, `cargo deny check`; bei mechanischen Lints `cargo clippy --fix --allow-dirty --allow-staged`.
- Typische Fehler des Modells (in dieser Sitzung belegt): Borrow-/Lifetime-Fehler; fehlender Fortschritt in `while`-Schleifen (`continue` ohne Index-Schritt → Endlosschleife); vergessene Seiteneffekte (z. B. `consume_prefix` rückte den Cursor nicht vor; `consume_link` ließ Kinder bei Referenzlinks weg); `unwrap()`; falsche Testerwartungen; verstümmelte Regex-Literale (`\w`, `\d`, verschachtelte Klassen, fehlendes `^`); Testfunktionen mit gleichem Namen wie die getestete Funktion; Läufe mit ~1200 Zeilen Ausgabe laufen ins 40-Minuten-Timeout (kleiner schneiden, eine Datei pro Lauf).
- Regeln: nur auf Anweisung committen/pushen, nie `upstream/`, `fixtures/golden/`, `assets/` ändern, Goldens nie anpassen, keine neuen Dependencies ohne Freigabe, kein `unwrap()` außerhalb von Tests, Kern-Crates müssen für `wasm32-unknown-unknown` bauen und dürfen nicht von tauri*/wry/tbd-workspace/tbd-platform abhängen.

## 11. Menschliche Aufgaben (H)
P0-06 (Tauri-Baseline messen), P0-07 (IME testen), Gate G0 (P0-11), Entscheidung zu §8, Freigabe der Dependency-Änderung in §5.1, Remote-Backup/Push-Zeitpunkt.
