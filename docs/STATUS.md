# STATUS — TBD-Editor (Stand 2026-11-09, abends)

Zum Weitermachen in einer neuen Session oder auf einem anderen Rechner. Plan-Dokumente: `docs/plan/roadmap.md`, `docs/plan/execution-framework.md`, `docs/rfc/0001-architecture.md`, `tasks/P0.md`, `tasks/P1.md`. Kurzüberblick: `docs/EXECUTIVE_SUMMARY.md`.

## Git-Stand
- Remote `origin` (GitHub, privat) existiert, `main` + Branches wurden gepusht (Stand bis P1-05-WIP). **Alles danach liegt UNCOMMITTED im Arbeitsbaum** (aktueller Branch `task/P1-15`, der aus `task/P1-12` ← `task/P1-11` ← `task/P1-06` ← `task/P1-05` entstanden ist; die Branches enthalten keine eigenen Commits, nur die Namen wurden gewechselt). Vorschlag: den Arbeitsbaum in Commits pro Task aufteilen: P1-05 Fix, P1-06, P1-11, P1-12 (A+B), P1-15 (erste Hälfte), Docs.
- `main` = grün bis P1-03. `task/P1-05` (gepusht) enthält P1-04 + P1-05-WIP (nicht kompilierfähig; im Arbeitsbaum behoben).
- `GETTING_STARTED.md` bleibt untracked.
- Gitignored: `.orchestrate/`; Prompts der Tasks liegen unter `docs/orchestration/` (P1-06, P1-11, P1-12, P1-15 noch nach dort kopieren: `for d in .orchestrate/*/; do ... prompt*.md fix*.md`).

## Erledigt
P0: 01, 02, 04, 10, 14, 15. P1: 01, 02, 03, 04, 05 (Exporter komplett, alle Goldens identisch), 06 (Harness + `xtask report` → `docs/conformance.md`), 11 (Token-Modell mit Golden-Round-Trip, Features, Profile, Regeln), 12 teilweise (Scanner: match_at, source_window, code_span, atomic_extension, precedence, raw_html, auto_link, link_destination), 15 erste Hälfte (markdown_escape + Entity-Tabelle, Label-Normalisierung, Referenzdefinitionen, collect_labels). Stand 2026-11-10 04:35: `cargo test --workspace --all-features` grün (115 Tests in tbd-inline), clippy/fmt/check-wasm/check-deps/deny grün.

## Als Nächstes
1. P1-12 Rest: `html_attributes`, `brackets`, `prefix` (jetzt möglich, weil `markdown_escape`, `refs::normalize_label` und `data/html5_entities.json` existieren; Entity-Daten per `tools/gen_entities.py` aus Pythons HTML5-Tabelle erzeugt).
2. P1-12 `delimiters` (+ `utils/delimiters.ts`), P1-13 (consume + Lexer-Frame), P1-14 (Lexer-Einstieg + Golden-Tests `inline.json`), P1-16 (TOC + Slugs, braucht P1-14).
3. P1-07..09 (Importer) blockiert durch Spike P0-09. P1-10, P1-17 danach.
Wichtig: Scanner arbeiten mit UTF-8-Byte-Offsets (Upstream: UTF-16), nur das Golden-JSON-Modell konvertiert (`Token::to_golden_json`).

## Arbeitsweise (Pflichtregeln)
Das **lokale LLM schreibt den Code**, Claude schreibt nur Task-Prompts, prüft Abnahmekriterien, gibt Fehler zurück (max. 3 Runden, dann parken in `docs/known-issues.md`).
- Prompt: `python3 tools/extract_task.py <ID>` → `.orchestrate/<ID>/task.md`; eigener Prompt `.orchestrate/<ID>/prompt.md` (Lesedateien, Zieldateien, Spezifikation, Verifikation). Beispiele in `docs/orchestration/`.
- aider-Aufruf (Env aus `~/.bashrc`: `OPENAI_API_BASE=http://127.0.0.1:8081/v1`, `OPENAI_API_KEY`, `TBD_MODEL=openai/qwen3.6-35b-a3b-ud-q4_k_xl`):
  `source <(grep '^export' ~/.bashrc | grep -E 'OPENAI|TBD'); aider --model "$TBD_MODEL" --no-show-model-warnings --read AGENTS.md --read <Ref-Dateien> --message-file .orchestrate/<ID>/prompt.md <Zieldateien>`
  Lange Läufe im Hintergrund (Vordergrund bricht nach 10 min ab). „Summarization failed … cannot schedule new futures" ist harmlos. `.aiderignore` enthält `upstream/`.
- Danach IMMER `cargo fmt`, dann: `cargo clippy --workspace --all-targets --all-features -- -D warnings`, Task-Tests, `cargo run -p xtask -- check-wasm`, `check-deps`, `cargo deny check`. Prüfen, dass die benannten Tests wirklich in der Ausgabe erscheinen (Falle: `proptest!`-Funktionen ohne `#[test]` laufen nie).
- Typische Fehler des lokalen Modells: Borrow-/Typfehler, `unwrap()` (Clippy verbietet es auch in Tests), `Option` ohne `skip_serializing_if`, falsche Test-Erwartungen gegenüber Upstream (immer gegen die TS-Referenz prüfen), Clippy-Kleinigkeiten (collapsible_if, div_ceil, manual range contains).
- Regeln: Commit nur auf Anweisung, nie pushen ohne Anweisung, nie `upstream/`, `fixtures/golden/`, `assets/` ändern, Goldens bei Abweichung nie anpassen (stoppen und berichten), keine neuen Dependencies außer im Task, kein `unwrap()` außerhalb Tests, Kern-Crates müssen für wasm32 bauen und dürfen nicht von tauri*/wry/tbd-workspace/tbd-platform abhängen, intern UTF-8-Offsets (UTF-16 nur in `tbd-core-wasm`), Portierte Dateien tragen `// Ported from marktext/marktext@a520bef <path> (MIT).`
- Aus Fehlern gelernt: kein Anfassen von L-Tasks durch Claude ohne Rückfrage (Ausnahme: rein mechanische Lint-Korrekturen nach 3 Runden, im Bericht benennen).

## Toolchain
Rust 1.99.1 (gepinnt), Edition 2024, cargo-deny 0.20.2, Node 22, pnpm 10.34.9, wasm-bindgen-cli 0.2.130, Playwright (chromium, webkit), Tauri v2. Golden-Pipeline: `cargo run -p xtask -- golden refresh|check` (4071 Dokumente × 3 Profile). Weitere xtask-Befehle: `check-deps`, `check-wasm`, `build-wasm`, `upstream verify`. Tauri-Fenster: `pnpm -C web tauri dev`.

## Offene Entscheidungen / Punkte für den Menschen
- Remote anlegen (GitHub o. ä.) oder `git bundle` als Backup.
- P0-Aufgaben für F bzw. H offen: P0-03, 05, 06, 07, 08, 09, 11, 12, 13 (siehe Executive Summary).
- Ungeprüft: Linux-/Windows-CI (kein Remote, Workflow nur syntaktisch geprüft); `string_width` nutzt eine angenäherte Mn/Me-Tabelle (keine neue Dependency erlaubt).
