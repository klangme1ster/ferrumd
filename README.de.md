# tbd

[English](README.md) | **Deutsch**

Ein schneller Markdown-Betrachter und -Editor für Linux und Windows, in reinem Rust geschrieben,
mit [MarkText](https://github.com/marktext/marktext) als Vorbild. Kein Browser im Unterbau, kein
JavaScript: Das Programm startet in Sekundenbruchteilen, braucht wenig Speicher und lässt den
Rechner in Ruhe, wenn du nichts tust.

![Quelltext und formatierter Text nebeneinander, links der Dateibaum](docs/screenshot.png)

> [!NOTE]
> Dies ist eine frühe Version (0.1.0), und "tbd" ist ein Arbeitstitel. Entwickelt und benutzt
> wird das Programm unter Linux. Für Windows wird es automatisch gebaut und getestet, aber von
> Hand wurde es dort kaum ausprobiert. macOS ist ungetestet.
>
> Die Oberfläche des Programms ist englisch.

## Funktionen

- **Drei Ansichten**: formatierte Vorschau, Markdown-Quelltext oder beides nebeneinander
- **Tabs**, ein **Dateibaum** und eine **Gliederung** aus den Überschriften
- **Suchen und Ersetzen** im Text und **Suche in allen Dateien** eines Ordners, auch mit
  regulären Ausdrücken
- **Dein Markdown bleibt, wie du es geschrieben hast**: Das Programm formatiert keine Datei um
  und schreibt sie nur, wenn du speicherst
- **Kopien ungespeicherter Texte**, die einen Absturz überstehen
- **Bemerkt Änderungen durch andere Programme** und zeigt sie sofort
- Helles und dunkles Design, Zoom

Die Vorschau versteht GitHub Flavored Markdown (Tabellen, Aufgabenlisten, Durchstreichung,
einfache Webadressen) und dazu Fußnoten, Hinweiskästen wie `> [!TIP]`, `==Hervorhebungen==` und
Front Matter.

### Noch nicht unterstützt

- **Bilder** werden nicht angezeigt, nur ihre Beschreibung: `🖼 Text`.
- **Mathematik, Diagramme und HTML-Blöcke** erscheinen als Quelltext.
- Hoch- und Tiefgestelltes ist kleiner, aber nicht versetzt.
- Codeblöcke haben keine Syntaxfarben.
- Die Vorschau lässt sich nicht bearbeiten; geschrieben wird im Quelltext.
- Es gibt keinen Export nach HTML oder PDF und keine Rechtschreibprüfung.
- In der Quelltextansicht steht der Cursor in Texten, die von rechts nach links laufen, an der
  falschen Stelle.

## Installation

Fertige Pakete gibt es noch nicht. Zum Bauen brauchst du [Rust](https://rustup.rs) (`rustup` holt
die passende Version von selbst) und die C-Werkzeuge zum Linken: `build-essential` unter Debian,
Ubuntu und Mint oder die
[Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) mit
"Desktopentwicklung mit C++" unter Windows.

```sh
git clone https://github.com/klangme1ster/marktext-le.git
cd marktext-le
cargo build --release
```

Das Programm ist danach eine einzige Datei, `target/release/tbd-app` (unter Windows
`tbd-app.exe`), rund 8 MB groß. Kopiere sie, wohin du willst, oder lege sie mit
`cargo install --path crates/tbd-app` in Cargos Programmordner ab.

Unter Linux läuft es mit Wayland und X11 und nutzt Bibliotheken, die jeder Desktop mitbringt
(`libxkbcommon`, `libwayland-client` oder `libX11`). Kopieren und Einfügen geht über X11, unter
Wayland ist dafür also XWayland nötig.

## Erste Schritte

```sh
tbd-app notizen.md            # eine Datei
tbd-app a.md b.md             # mehrere Dateien, jede in einem eigenen Tab
tbd-app ~/Notizen             # ein Ordner, angezeigt in der Seitenleiste
tbd-app --split notizen.md    # Quelltext und Vorschau nebeneinander
tbd-app neu.md                # eine neue Datei; sie entsteht beim Speichern
```

Alles ist über das Menü **☰** oben links erreichbar (oder mit `F10`). Oben rechts schaltest du
zwischen **Preview** (Vorschau), **Split** (geteilt) und **Source** (Quelltext) um.

| Option | Wirkung |
| --- | --- |
| `--edit` | im Quelltext starten (gilt von selbst bei einer Datei, die es noch nicht gibt) |
| `--split` | mit Quelltext und Vorschau nebeneinander starten |
| `--sidebar` | mit Seitenleiste starten (gilt von selbst bei einem Ordner) |
| `--dark` | mit dunklem Design starten |
| `--size WxH` | Größe von Fenster oder Bild in Pixeln, sonst 1000x800 |
| `--screenshot OUT.ppm` | das Fenster als Bild speichern, ohne es zu öffnen |
| `--timing` | Zeit bis zum ersten Bild und Speicherbedarf ausgeben, dann beenden |
| `-h`, `--help` | Hilfe anzeigen |

## Bedienung

### Dateien und Ordner

*Open File* (Datei öffnen), *Open Folder* (Ordner öffnen) und *Save As* (Speichern unter) nutzen
denselben Dialog: Tippe einen Pfad oder wähle aus der Liste. `Tab` ergänzt einen Namen, die
Pfeiltasten wählen aus, `Enter` öffnet. *Open Recent* zeigt die letzten 30 Dateien; tippe einen
beliebigen Teil des Pfads, um die Liste einzugrenzen.

Der Dateibaum zeigt Ordner und Dateien mit den Endungen `.md`, `.markdown`, `.mdown`, `.mkd` und
`.txt`. Neue Dateien erscheinen nach wenigen Sekunden.

Dateien, die kein gültiges UTF-8 sind, lassen sich lesen, aber nicht ändern, damit sie nicht
beschädigt werden.

### Links

Ein Klick in der Vorschau folgt einem Link. Links auf lokale Textdateien öffnen einen Tab, Links
auf eine Überschrift springen dorthin, Web- und Mailadressen öffnen sich im gewohnten Programm.
Alles andere wird aus Sicherheitsgründen nicht geöffnet. `Alt+Links` führt zurück.

### Suchen und Ersetzen

`Strg+F` öffnet die Suchleiste, `Strg+H` blendet zusätzlich das Feld für die Ersetzung ein. In der
Leiste gilt:

| Taste | Wirkung |
| --- | --- |
| `Enter` / `Umschalt+Enter` | nächster / voriger Treffer |
| `Tab` | zwischen den beiden Feldern wechseln |
| `Enter` im Ersetzungsfeld | diesen Treffer ersetzen |
| `Strg+Enter` | alle Treffer ersetzen; ein `Strg+Z` macht es rückgängig |
| `Alt+C` | Groß- und Kleinschreibung beachten |
| `Alt+W` | nur ganze Wörter |
| `Alt+R` | regulärer Ausdruck |
| `Esc` | Leiste schließen |

In der Ersetzung zu einem regulären Ausdruck steht `$1` oder `${name}` für eine Gruppe. Die
[Syntax](https://docs.rs/regex/latest/regex/#syntax) kennt weder Look-around noch
Rückwärtsverweise; dafür kann kein Muster das Programm einfrieren.

`Strg+Umschalt+F` durchsucht alle Textdateien des geöffneten Ordners. Die Suche endet nach
2 Sekunden, 5000 Dateien oder 1000 Treffern (erkennbar am `+` hinter der Anzahl) und lässt
versteckte Dateien, Ordner namens `target` oder `node_modules` und Dateien über 4 MB aus.

### Wenn ein anderes Programm die Datei ändert

Die Datei, die du gerade siehst, wird einmal pro Sekunde geprüft.

- **Ohne ungespeicherte Änderungen** wird der neue Inhalt geladen. `Strg+Z` im Quelltext holt den
  alten zurück.
- **Mit ungespeicherten Änderungen** wird nichts überschrieben. Ein Hinweis mit `⚠` bleibt stehen,
  bis du entscheidest: Zweimal `Strg+S` behält deine Fassung, zweimal `F5` lädt die andere.

### Ungespeicherte Texte

Einen Tab oder das Fenster mit ungespeicherten Änderungen zu schließen, musst du ein zweites Mal
bestätigen. Bis zum Speichern werden wenige Sekunden nach dem Tippen Kopien der Texte abgelegt.
Stürzt das Programm oder der Rechner ab, sind sie beim nächsten Start wieder geöffnet.

## Tasten

| Taste | Wirkung |
| --- | --- |
| `F10` | Menü |
| `Strg+N` | neuer Text |
| `Strg+O` / `Strg+Umschalt+O` / `Strg+R` | Datei / Ordner / zuletzt benutzte Datei öffnen |
| `Strg+S` / `Strg+Umschalt+S` | speichern / speichern unter |
| `F5` | Datei neu laden |
| `Strg+W` oder Mittelklick | Tab schließen |
| `Strg+Q` | beenden |
| `Strg+Tab` / `Strg+Umschalt+Tab` | nächster / voriger Tab, auch `Strg+Bild ab` / `Strg+Bild auf` |
| `Strg+E` | zwischen Vorschau und Quelltext wechseln |
| `Strg+P` | geteilte Ansicht ein und aus |
| `Strg+B` | Seitenleiste |
| `Strg+D` | dunkles Design |
| `Strg++` / `Strg+-` / `Strg+0` | größer / kleiner / Normalgröße |
| `Strg+F` / `Strg+H` / `Strg+Umschalt+F` | suchen / ersetzen / im Ordner suchen |
| `F3` / `Umschalt+F3` | nächster / voriger Treffer |
| `Alt+Links` | zurück, nachdem du einem Link gefolgt bist (in der Vorschau) |
| `Strg+Z` / `Strg+Y` | rückgängig / wiederholen, auch `Strg+Umschalt+Z` |
| `Strg+X` / `Strg+C` / `Strg+V` / `Strg+A` | ausschneiden / kopieren / einfügen / alles auswählen |
| `Tab` / `Umschalt+Tab` | einrücken / ausrücken (im Quelltext) |

Die Breiten änderst du, indem du den Rand der Seitenleiste oder die Linie zwischen den beiden
Ansichten ziehst.

## Wo was gespeichert wird

| | Linux | Windows |
| --- | --- | --- |
| Einstellungen, zuletzt benutzte Dateien | `~/.local/state/tbd/state` | `%APPDATA%\tbd\state` |
| Kopien ungespeicherter Texte | `~/.local/state/tbd/recovery` | `%APPDATA%\tbd\recovery` |

Ist `XDG_STATE_HOME` gesetzt, tritt es an die Stelle von `~/.local/state`. Zu den Einstellungen
gehören Design, Zoom, Seitenleiste und Breiten; lösche die Datei, um sie zurückzusetzen. Das
Programm selbst baut keine Netzwerkverbindungen auf.

## Geschwindigkeit

Gemessen mit dem Release-Build auf dem Linux-Rechner des Entwicklers; mit `--timing` misst du
selbst.

| Datei | Erstes Bild | Speicher (PSS) | Ein Tastendruck |
| --- | --- | --- | --- |
| klein | rund 70 ms | 14 MB | 0,6 ms |
| 1 MB | rund 80 ms | 40 MB | 0,6 ms |
| 10 MB | rund 350 ms | 290 MB | 0,9 ms |

Die großen Dateien bestehen überwiegend aus kurzen Listeneinträgen, einem ungünstigen Fall. In der
geteilten Ansicht folgt die Vorschau bei Texten über 200 KB erst kurz nach dem Tippen.

## Entwicklung

| Crate | Inhalt |
| --- | --- |
| `crates/tbd-syntax` | Block-Parser ohne Abhängigkeiten |
| `crates/tbd-inline` | Parser für Hervorhebungen, Links usw., portiert aus MarkText |
| `crates/tbd-editor` | Text, Cursor, Rückgängig und Suche ohne Oberfläche |
| `crates/tbd-app` | das Programm |

```sh
git submodule update --init          # MarkText; einer der Tests braucht dessen Testdaten
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo doc --workspace --no-deps --document-private-items --open
```

Die Gründe für den Aufbau stehen in
[docs/adr/0001-native-rust-text-first.md](docs/adr/0001-native-rust-text-first.md), bekannte
Probleme in [docs/known-issues.md](docs/known-issues.md) (beides auf Englisch).

## Lizenz und Dank

[MIT](LICENSE). Der Inline-Parser ist eine Portierung aus
[MarkText](https://github.com/marktext/marktext) von Luo Ran und den MarkText-Mitwirkenden,
ebenfalls unter der MIT-Lizenz. Dieses Projekt ist von MarkText unabhängig. Fenster, Text und
Zwischenablage beruhen auf [winit](https://github.com/rust-windowing/winit),
[softbuffer](https://github.com/rust-windowing/softbuffer),
[cosmic-text](https://github.com/pop-os/cosmic-text) und
[arboard](https://github.com/1Password/arboard).
