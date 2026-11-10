# STATUS — TBD-Editor (Stand 2026-11-10, abends)

**Ausführlicher Status gegen Plan: `docs/STATUS_DETAILED.md`.** Zum Weitermachen in einer neuen Session oder auf einem anderen Rechner. Plan-Dokumente: `docs/plan/roadmap.md`, `docs/plan/execution-framework.md`, `docs/rfc/0001-architecture.md`, `tasks/P0.md`, `tasks/P1.md`. Kurzüberblick: `docs/EXECUTIVE_SUMMARY.md`.

## Git-Stand
- Remote `origin` (GitHub, privat) existiert. Gepusht ist nur der Stand bis P1-05-WIP. **Alles danach ist lokal committet, nicht gepusht**: 14 Commits vor `origin/main`, aktueller Branch `task/P1-16-toc` (lineare Kette `task/P1-11` → `P1-12` → `P1-12-rest` → `P1-12-brackets` → `P1-12-delimiters` → `P1-13-consume` → `P1-14-lexer` → `P1-16-toc`; `task/P1-15` zweigt davon früher ab). Merge nach `main` und Push nur auf Anweisung.
- `GETTING_STARTED.md` bleibt untracked.
- Gitignored: `.orchestrate/`; die Prompts liegen unter `docs/orchestration/<ID>/`.

## Erledigt
P0: 01, 02, 04, 10, 14, 15. P1: 01–06, 11, 12 (alle Scanner inkl. `brackets` und `delimiters`), 13 (`frame.rs`, `consume.rs`), 14 (`lexer.rs`, `projection.rs`, Golden-Test `tests/golden_inline.rs`: **alle 4071 Dokumente identisch zum Upstream, keine Deviations**), 15 erste Hälfte (Entities, Label-Normalisierung, Referenzdefinitionen, `collect_labels`). Stand 2026-11-10 20:20: `cargo test --workspace --all-features` grün (284 Tests), clippy/fmt/check-wasm/check-deps/deny grün.

## Als Nächstes
1. P1-16 ist fertig. P1-15 zweite Hälfte (Golden-Inline-Tests mit Labels; die Upstream-Goldens laufen ohne Labels).
2. Lexer-Lücken: Emoji-Tabelle fehlt (`tokens_to_plain_text` liefert für Emojis den Raw-Text), `applySearchHighlights` ist Phase 2, Bench `tokenize` (10 000 Zeichen: ~1,6 ms Fließtext, ~6 ms bei 2500 Emphasen, Release) noch nicht als Criterion-Bench.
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
