# Executive Summary — TBD-Editor (Rust/Tauri-Port von MarkText)

Stand 2026-11-09. Ziel: ein MarkText-kompatibler Markdown-Editor mit Rust-Kern (läuft nativ und als WASM im WebView) in einer Tauri-Hülle. Das lokale LLM erzeugt den Großteil des Codes; ein Frontier-Modell prüft und eskaliert; Qualitätsnachweis sind aus dem Upstream erzeugte Golden-Dateien (4071 Dokumente × 3 Profile).

**Gesamtstand:** Phase 0 zu etwa 40 % (Fundament steht, Spikes offen), Phase 1 zu etwa 70 % (Datenmodell, Offsets, Baum, kompletter Exporter, Golden-Harness und der komplette Inline-Lexer fertig; alle Inline-Goldens identisch zum Upstream). Alles ab Phase 2 ist noch nicht begonnen. Es gibt noch keine bedienbare GUI; das erste sichtbare Ergebnis (Markdown laden, Round-trip) kommt nach Phase-1-Importer, ein editierbares Fenster erst nach P3/P4.

## Phasen und Schritte

| Phase | Inhalt | Stand |
|---|---|---|
| **P0 Fundament & Spikes** | Workspace (Cargo+pnpm+Tauri), Upstream-Pin, Golden-Pipeline, Orchestrator, fünf Machbarkeits-Spikes, Gate G0 | teilweise |
| **P1 Headless-Modell & Markdown-I/O** | State-Typen, Offsets, Baum, Exporter, Importer (comrak), Inline-Lexer, TOC, Perf-Budgets | läuft |
| **P2 Editierkern** | Selektion, Operationen/Transaktionen, Undo/Redo, Block-Befehle, Eingaberegeln, Clipboard, Suche | offen |
| **P3 WASM-Fassade & Rendering** | `tbd-core-wasm`-API (UTF-16-Grenze), Renderer mit Muya-Look, Virtualisierung | offen |
| **P4 Editor-UX** | Eingabe/IME, Cursor, Hit-Testing, Navigation, Drag&Drop, Muya-Floats | offen |
| **P6 Workspace/Dateisystem** | Datei-IO, Encodings, atomares Speichern, Watcher, Einstellungen, Ordnersuche | offen (parallel möglich) |
| **P5 Backend & Shell** | ~220 IPC-Kanäle als Rust-Commands, Menüs, Fenster/Tabs, Dialoge, CLI | offen |
| **P7 Rich Content** | KaTeX, Prism, Mermaid, Vega, Bilder u. a. als lazy Chunks | offen |
| **P8 Modi & Export** | Source-Mode, Fokus/Typewriter, HTML/PDF-Export, Print, Pandoc, Spellcheck | offen |
| **P9 Härtung & Release** | Perf/Soak, Barrierefreiheit, Paketierung, Branding, Lizenzaudit | offen |
| **P10 macOS** | WKWebView, Signierung/Notarisierung | offen |

## Phase 0 im Detail (Fundament)
Erledigt: **P0-01** Cargo-Workspace + xtask-Prüfungen (check-deps/check-wasm), **P0-02** Upstream als Submodul auf Commit `a520bef` mit SHA-Prüfung, **P0-04** Golden-Pipeline (State, Export, Inline-Tokens; 12 214 Dateien, 50 MB, committed), **P0-10** Auswertung des Upstream-Issue-Trackers (Anhang zum RFC), **P0-14** pnpm-Web-Workspace mit WASM-Smoke-Test (Vitest + Playwright Chromium/WebKit), **P0-15** Tauri-v2-App (Fenster „TBD-Editor 0.1.0") + CI-Workflow (lokal nicht ausgeführt, kein Remote) inkl. Toolchain-Anhebung auf Rust 1.99.1 und gültiger `deny.toml`.
Offen: **P0-03** Upstream-Symbolindex, **P0-05** Spike Edit-Szenarien-Goldens, **P0-06** Spike S1 Tauri-Baseline (Start, Speicher, Linux/NVIDIA; Messung durch Mensch), **P0-07** Spike S2 Eingabe/IME (Mensch testet), **P0-08** Spike S3 WASM-Grenze (Größe, Latenz), **P0-09** Spike S4 comrak-sourcepos → Muya-State, **P0-12** Spike S5 Upstream-Renderer auf Tauri + IPC-Inventar, **P0-13** Orchestrator-Skript (bis dahin: `tools/extract_task.py` + aider), **P0-11** Gate G0 (RFC verabschieden). P0-09 blockiert den Importer (P1-07..09).

## Phase 1 im Detail (Modell & Markdown-I/O, Ziel: 85 % durch lokales LLM)
Erledigt: **P1-01** State-Typen, die jedes Golden verlustfrei round-trippen; **P1-02** UTF-8↔UTF-16-Offset-Werkzeuge (inkl. Proptests); **P1-03** Block-Baum (Arena, stabile IDs, move/insert/remove; `insert_child` liefert Fehler statt Panic); **P1-04** Exporter: Dokument, Blockgrenzen, Blattblöcke (Golden-Vergleich über alle nicht-verschachtelten Dokumente bestanden); **P1-05 Teil A** Listenmarker (römisch/alpha/Delimiter/Nullpolsterung) und Zeichenbreite.
**P1-05 Teil B** Container, Listen, Tabellen: fertig, alle Goldens in allen Profilen exportieren identisch (der Exporter ist damit komplett). **P1-06** Golden-Harness mit Deviation-Lock (`fixtures/deviations.toml`) und `xtask report` → `docs/conformance.md` (1357 Dokumente × 3 Profile, 0 Abweichungen). **P1-11** Inline-Token-Modell (alle 7000+ Golden-Tokens round-trippen), Features, Profile, 25 Regex-Regeln. **P1-12** alle Scanner (Code-Spans, Atomic-Extensions, Präzedenz, Raw-HTML, Autolinks, Link-Ziele, Brackets, Delimiter). **P1-13/P1-14** consume-Funktionen, Lexer-Einstieg `tokenize`, Plain-Text-Projektion; Golden-Inline: 3 Profile × 1357 Dokumente, 0 Abweichungen. **P1-15 erste Hälfte** Entity-Decoding, Label-Normalisierung (Unicode-Case-Folding), Referenzdefinitionen.
Geplant: **P1-06** Golden-Harness mit Fehlerbericht; **P1-07..09** Importer (comrak: Blattblöcke, Container/Listen/Tabellen/Alerts/Fußnoten, Referenzdefinitionen/Optionen; durch Spike S4 blockiert); **P1-10** Round-trip-Invarianten + Konformitätsbericht; **P1-15** Referenzdefinitionen/Label-Folding; **P1-16** Inhaltsverzeichnis + GitHub-Slugs; **P1-17** Performance-Budgets in CI. **Gate G1:** G-STATE/G-EXPORT/G-INLINE grün, Round-trip-Proptests, 1 MB Import+Export < 50 ms nativ / < 150 ms WASM.

## Prozess und Qualität
- Lokale Modell-Trefferquote (P1): erste Läufe liefern selten kompilierfähigen Code; mit Fehlerrückmeldung genügen meist 2–3 Runden. Große Mehrdatei-Aufgaben (~1200 Zeilen) laufen in das aider-Timeout und müssen kleiner geschnitten werden — das kalibriert das L/F-Verhältnis für P2+.
- Qualitätsnetz: Goldens aus Upstream, Clippy `-D warnings`, kein `unwrap`, wasm32-Build, Dependency-Grenzen (`check-deps`), cargo-deny.
- Nicht gesichert/ungeprüft: CI nie real gelaufen, kein Remote/Backup, Linux-NVIDIA-/IME-Verhalten ungemessen.
