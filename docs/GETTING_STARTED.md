# Loslegen — TBD-Editor auf dem Linux-Laptop (Mint Cinnamon, NVIDIA)

Ziel dieser Anleitung: Werkzeuge installieren, Repo anlegen, lokales LLM an aider anbinden und die ersten Tasks aus Phase 0 ausführen. Alles bis Schritt 9 ist einmalig.

**Annahmen:** Linux Mint 22.x (Basis Ubuntu 24.04) oder 21.x (Ubuntu 22.04), proprietärer NVIDIA-Treiber installiert, das lokale LLM läuft über **Ollama** oder **llama.cpp (`llama-server`)** mit OpenAI-kompatibler API. Platzhalter in `<SPITZEN_KLAMMERN>` ersetzen.

---

## 1. System prüfen

```bash
cat /etc/upstream-release/lsb-release   # Ubuntu-Basis (DISTRIB_RELEASE=24.04 oder 22.04)
nvidia-smi                               # Treiber aktiv? Wie viel VRAM belegt das LLM schon?
echo $XDG_SESSION_TYPE                   # x11 oder wayland
```

## 2. Systempakete (Tauri, Build-Tools, Messwerkzeuge)

```bash
sudo apt update
sudo apt install -y \
  libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev \
  git pkg-config pipx binaryen psmisc jq
```

`binaryen` liefert `wasm-opt`, `psmisc` liefert `pstree` (für die Speichermessung in Schritt 11).

## 3. Rust

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"
rustup target add wasm32-unknown-unknown
rustup component add rustfmt clippy
cargo install --locked wasm-bindgen-cli cargo-deny
rustc --version && wasm-bindgen --version && cargo deny --version
```

Hinweis: Die genaue `wasm-bindgen-cli`-Version muss später zur `wasm-bindgen`-Version in `Cargo.lock` passen. Wenn `xtask build-wasm` eine Versionswarnung zeigt: `cargo install --locked wasm-bindgen-cli --version <VERSION_AUS_CARGO_LOCK>`.

## 4. Node 22 und pnpm

Mints `nodejs`-Paket ist zu alt. Über nvm:

```bash
curl -o- https://raw.githubusercontent.com/nvm-sh/nvm/v0.40.1/install.sh | bash
source ~/.bashrc
nvm install 22
nvm alias default 22
corepack enable
corepack prepare pnpm@10 --activate
node --version && pnpm --version     # erwartet v22.x und 10.x
```

## 5. aider (für das lokale LLM) und Claude Code (für Frontier-Tasks)

```bash
pipx ensurepath && source ~/.bashrc
pipx install aider-chat
aider --version

curl -fsSL https://claude.ai/install.sh | bash
claude --version
claude            # einmalig im Browser mit deinem Claude-Pro-Konto anmelden, dann /exit
```

Claude Code nutzt dein Pro-Abo direkt. aider bekommt **keinen** Zugriff auf diese Anmeldung; wenn du aider später mit einem Cloud-Modell nutzt (Architect-Modus), dann mit einem eigenen API-Schlüssel, z. B. über OpenRouter.

## 6. Repo anlegen

```bash
mkdir -p ~/code && cd ~/code
mkdir tbd-editor && cd tbd-editor
git init -b main

# Upstream als Submodul, auf den Spezifikations-Commit gepinnt
git submodule add https://github.com/marktext/marktext.git upstream/marktext
git -C upstream/marktext checkout a520befde7ec8ea911e738d53cb26bba64b28694

# Plandateien aus dem Zip hierher entpacken (docs/, tasks/, tools/, AGENTS.md)
unzip ~/Downloads/tbd-editor-plan.zip -d .
ln -s AGENTS.md CLAUDE.md

git add -A
git commit -m "chore: plan, upstream pin a520bef"
```

Prüfen:

```bash
git -C upstream/marktext rev-parse HEAD     # muss a520bef… ausgeben
ls docs tasks tools
```

## 7. Lokales LLM an aider anbinden

Für die Tasks braucht das Modell **mindestens 32 k Kontext**. Der häufigste Fehler ist ein zu kleines Kontextfenster: Das Modell „vergisst“ dann still die Hälfte des Tasks.

### Variante A: Ollama

```bash
ollama list                                   # Name deines Modells
export OLLAMA_API_BASE=http://127.0.0.1:11434
```

Kontextfenster für aider festlegen. Ohne diese Einstellung nutzt Ollama oft ein sehr kleines Fenster:

```bash
cat > .aider.model.settings.yml <<'EOF'
- name: ollama_chat/<MODELL>
  extra_params:
    num_ctx: 32768
EOF
echo 'export TBD_MODEL=ollama_chat/<MODELL>' >> ~/.bashrc && source ~/.bashrc
```

### Variante B: llama.cpp (`llama-server`)

```bash
# Beispielstart: komplette GPU-Auslagerung, 32 k Kontext
llama-server -m <PFAD/zum/modell.gguf> -c 32768 -ngl 99 --host 127.0.0.1 --port 8080 &

echo 'export OPENAI_API_BASE=http://127.0.0.1:8080/v1' >> ~/.bashrc
echo 'export OPENAI_API_KEY=local' >> ~/.bashrc
echo 'export TBD_MODEL=openai/<MODELL>' >> ~/.bashrc
source ~/.bashrc
```

Passt das Modell bei 32 k Kontext nicht vollständig in die 12 GB VRAM, `-ngl` reduzieren (Teil-Offload in den RAM) oder den KV-Cache quantisieren (`--cache-type-k q8_0 --cache-type-v q8_0`). `nvidia-smi` beobachten.

### Gemeinsame aider-Konfiguration fürs Repo

```bash
cat > .aider.conf.yml <<'EOF'
read: [AGENTS.md]
auto-commits: false        # Commits machst du selbst mit Task-Präfix
yes-always: true
map-tokens: 1024           # Repo-Map klein halten, Kontext ist knapp
EOF
echo ".aider*" >> .gitignore
```

Schnelltest:

```bash
aider --model "$TBD_MODEL" --message "Antworte nur mit OK." --no-git
```

## 8. Erster Task mit dem lokalen Modell: P0-01

Der Orchestrator (P0-13) existiert noch nicht. Bis dahin: Task-Abschnitt extrahieren und aider damit starten.

```bash
cd ~/code/tbd-editor
git switch -c task/P0-01
python3 tools/extract_task.py P0-01          # → .orchestrate/P0-01/task.md

aider --model "$TBD_MODEL" \
  --read docs/rfc/0001-architecture.md \
  --read upstream/marktext/LICENSE \
  --message-file .orchestrate/P0-01/task.md
```

Danach die Abnahmekriterien selbst ausführen (stehen am Ende des Tasks):

```bash
cargo build --workspace
cargo run -p xtask -- check-wasm
cargo run -p xtask -- check-deps
cargo test -p xtask
cargo clippy --workspace --all-targets -- -D warnings
grep -q "Luo Ran" LICENSE && grep -q "MarkText Contributors" LICENSE && echo LICENSE ok
```

Schlägt etwas fehl, die Fehlermeldung zurückgeben:

```bash
cargo clippy --workspace --all-targets -- -D warnings 2>&1 | tail -60 > /tmp/err.txt
aider --model "$TBD_MODEL" --read AGENTS.md \
  --message "Fix these errors without changing the task scope:
$(cat /tmp/err.txt)"
```

Nach drei erfolglosen Runden: abbrechen und an Claude Code eskalieren (Schritt 9). Halte fest, wie viele Runden das Modell brauchte. Das ist deine Kalibrierung (siehe `docs/plan/execution-framework.md` §4).

Wenn alles grün ist:

```bash
git add -A && git commit -m "[P0-01] Scaffold the Cargo workspace and xtask checks"
git switch main && git merge --ff-only task/P0-01
```

Dann genauso P0-02 und P0-14. P0-02 findet das Submodul schon vor; dort sind nur noch Lock-Datei und `xtask upstream verify` zu bauen.

## 9. Frontier-Tasks mit Claude Code (parallel)

In einem zweiten Terminal, im selben Repo, aber auf eigenem Branch:

```bash
cd ~/code/tbd-editor
git switch -c task/P0-04 main
claude
```

Prompt in Claude Code:

```
Lies AGENTS.md, docs/rfc/0001-architecture.md und den Abschnitt "Task P0-04" in tasks/P0.md.
Führe genau diesen Task aus. Ändere nur die dort genannten Target Files.
Führe am Ende alle Abnahmekriterien aus und berichte das Ergebnis.
```

Vor P0-04: Beim Installieren der Upstream-Abhängigkeiten wird sonst Electron (~100 MB) heruntergeladen. Das lässt sich überspringen:

```bash
export ELECTRON_SKIP_BINARY_DOWNLOAD=1
```

Reihenfolge für Claude Code: **P0-04** (Golden-Exporter) und **P0-10** (Issue-Analyse), nach P0-14 dann **P0-15** (Tauri + CI), danach **P0-06** (S1) und **P0-12** (S5).

Eskalation eines gescheiterten lokalen Tasks:

```
Der Task P0-01 in tasks/P0.md wurde vom lokalen Modell bearbeitet und scheitert.
Der aktuelle Stand ist auf dem Branch task/P0-01. Fehlerausgabe: <einfügen>.
Repariere den Task oder schlage vor, wie er geteilt bzw. präzisiert werden sollte.
```

## 10. Tauri-Fenster auf dem NVIDIA-Laptop (ab P0-15)

```bash
pnpm -C web install
pnpm -C web tauri dev
```

Bleibt das Fenster leer oder weiß, liegt das typischerweise am DMABUF-Renderer von WebKitGTK mit dem NVIDIA-Treiber:

```bash
WEBKIT_DISABLE_DMABUF_RENDERER=1 pnpm -C web tauri dev
```

Das Ergebnis (mit und ohne Variable, X11 und Wayland) gehört in den S1-Bericht.

## 11. Messhilfen für Spike S1 (P0-06)

Speicher (PSS) einer App inklusive aller WebKit-Kindprozesse:

```bash
pss_tree() {
  local sum=0
  for p in $(pstree -p "$1" | grep -o '([0-9]\+)' | tr -d '()'); do
    kb=$(awk '/^Pss:/ {print $2}' /proc/$p/smaps_rollup 2>/dev/null)
    sum=$((sum + ${kb:-0}))
  done
  echo "$((sum / 1024)) MB PSS (pid $1 + Kinder)"
}

# Beispiel: 10 s nach dem Start messen
./src-tauri/target/release/tbd-app & APP=$!
sleep 10 && pss_tree $APP
```

Startzeit grob von außen (präziser misst der Spike intern):

```bash
/usr/bin/time -f "%e s, max RSS %M KB" ./src-tauri/target/release/tbd-app --exit-after-first-paint
```

(`--exit-after-first-paint` baut der Spike ein; ohne diese Option misst `time` bis zum Schließen.)

Für die Messung den Rechner nicht mit dem LLM teilen: LLM-Server vorher stoppen, sonst verfälschen GPU- und RAM-Konkurrenz die Zahlen.

## 12. IME für Spike S2 (P0-07)

fcitx5 mit Pinyin und Mozc (Japanisch):

```bash
sudo apt install -y fcitx5 fcitx5-chinese-addons fcitx5-mozc fcitx5-config-qt im-config
im-config -n fcitx5
# ab- und wieder anmelden, dann in fcitx5-configtool Pinyin und Mozc hinzufügen
```

IBus als zweite Variante (`ibus-libpinyin`, `ibus-anthy`) mit `im-config -n ibus` umschalten. Jeweils neu anmelden.

Wayland: Mint 22 Cinnamon bietet im Anmeldebildschirm eine experimentelle Wayland-Sitzung. Ist sie zu instabil, eine GNOME-Wayland-Sitzung verwenden (z. B. Live-USB von Ubuntu 24.04) oder den Wayland-Teil in S1/S2 als „nicht getestet“ markieren.

## 13. Optional: Repo auf GitHub für CI

Die CI aus P0-15 läuft erst, wenn das Repo auf GitHub liegt:

```bash
git remote add origin git@github.com:<DEIN_ACCOUNT>/tbd-editor.git
git push -u origin main
```

## Häufige Probleme

| Symptom | Ursache / Abhilfe |
|---|---|
| aider ignoriert Teile des Tasks | Kontextfenster zu klein (Schritt 7), oder zu viele `--read`-Dateien. Nur die Dateien aus „Context Budget“ mitgeben. |
| aider ändert Dateien außerhalb des Tasks | Mit `git diff --stat` prüfen, Änderungen verwerfen (`git checkout -- <datei>`), Task-Nachricht um „Modify only: …“ ergänzen. |
| `wasm-bindgen` Versionskonflikt | CLI-Version an `Cargo.lock` angleichen (Schritt 3). |
| `pnpm: command not found` in neuem Terminal | `corepack enable` erneut, oder `source ~/.bashrc`. |
| Tauri-Fenster leer | `WEBKIT_DISABLE_DMABUF_RENDERER=1` (Schritt 10). |
| CUDA out of memory beim LLM | Kontext oder `-ngl` reduzieren, KV-Cache quantisieren, Tauri/Browser schließen. |
| Playwright findet WebKit nicht | `pnpm -C web exec playwright install webkit chromium`. Systemabhängigkeiten: `pnpm -C web exec playwright install-deps` — auf Mint ggf. Warnung „unsupported distribution“; fehlende Pakete laut Fehlermeldung per apt nachinstallieren. |
