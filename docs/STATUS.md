# STATUS — TBD-Editor (Stand 2026-11-09, ~02:45)

Zum Weitermachen in einer neuen Session oder auf einem anderen Rechner. Plan-Dokumente: `docs/plan/roadmap.md`, `docs/plan/execution-framework.md`, `docs/rfc/0001-architecture.md`, `tasks/P0.md`, `tasks/P1.md`. Kurzüberblick: `docs/EXECUTIVE_SUMMARY.md`.

## Git-Stand
- Es gibt **kein Git-Remote**. Gepusht wurde nichts (ohne `git remote add origin <url>` geht `git push` nicht).
- `main` = Stand nach `[P1-03] Add the block tree arena with stable ids` (c986ad3). Grün: fmt, clippy, Tests, check-wasm, check-deps, deny.
- Branch **`task/P1-05`** (aktueller Arbeitsstand, enthält alles danach):
  1. `[P1-03]` `insert_child` gibt jetzt `Result<BlockId, TreeError>` zurück (Runde 4, grün).
  2. `[P1-04]`+`[P1-05 WIP]` Exporter `crates/tbd-markdown`: Blattblöcke fertig und golden-grün, `util/{list_marker,string_width}` fertig, **aber** `export/{list,container,table}.rs` kompilieren nicht (22 Fehler). `cargo build -p tbd-markdown` schlägt auf diesem Branch fehl. NICHT nach `main` mergen, bevor P1-05 grün ist.
  3. Docs (diese Datei, Zusammenfassung, `docs/known-issues.md`, Prompts unter `docs/orchestration/`).
- `GETTING_STARTED.md` ist absichtlich untracked. Der Branch `task/P1-04` ist leer/überholt, ebenso `task/P1-03b`.
- Gitignored: `.orchestrate/` (Laufdaten, Referenz-Kopien aus Upstream), `target/`, `node_modules/`. Auf einem neuen Rechner: `git submodule update --init` (Upstream a520bef), dann Referenzen per `python3 tools/extract_task.py <ID>` und manuelles Kopieren der Upstream-Zeilenbereiche aus dem Task neu erzeugen.

## Erledigt
P0: 01, 02, 04, 10, 14, 15. P1: 01, 02, 03, 04. P1-05 Teil A (list_marker, string_width). Details siehe Executive Summary.

## Als Nächstes: P1-05 Teil B fertigstellen
Fehler: `.orchestrate/P1-05/fixB1.md` (lokal) bzw. `docs/orchestration/P1-05/fixB1.md`. Bekannte Ursachen: `State::children()` ist eine Methode; `BulletListState` hat `meta.marker`; `min_spaces_after_marker` liefert `u8`; `ListDelimiter`/`ListStyle` aus `tbd_model::state` importieren; `Vec::remove(0)` → `Option<String>`; `&mut ExportMarkdown` statt `&`.
Lehre: aider mit ~1200 Zeilen Ausgabe pro Lauf läuft in das 40-Minuten-Timeout. Teil B in **drei Prompts mit je einer Datei** (`container.rs`, `table.rs`, `list.rs`) plus `mod.rs`-Verdrahtung zerlegen. Akzeptanz: `cargo test -p tbd-markdown --test export_all` (alle Goldens), dazu die Tests `list_marker` und `string_width` (grün).
Danach: P1-06 (Golden-Harness mit Fehlerbericht), P1-11 → P1-16 (Inline-Lexer, `tbd-inline`). P1-07..09 (Importer) sind blockiert durch Spike P0-09.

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
