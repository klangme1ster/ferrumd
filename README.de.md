<img src="crates/ferrumd/assets/ferrumd.svg" width="96" height="96" alt="Logo: ein Hufeisenmagnet als Buchstabe D um ein M">

# FerruMD

[English](README.md) | **Deutsch**

Ein schneller Markdown-Betrachter und -Editor für Linux, Windows und macOS (Vorschau), in reinem
Rust geschrieben, mit [MarkText](https://github.com/marktext/marktext) als Vorbild. Kein Browser im Unterbau, kein
JavaScript: Das Programm startet in Sekundenbruchteilen, braucht wenig Speicher und lässt den
Rechner in Ruhe, wenn du nichts tust.

![Quelltext und formatierter Text nebeneinander, links der Dateibaum](docs/screenshot.png)

> [!NOTE]
> Dies ist eine frühe Version (0.4.0). Entwickelt und benutzt wird das Programm unter Linux. Für
> Windows wird es automatisch gebaut und getestet, und es wurde dort kurz von Hand ausprobiert.
> Die Fassung für macOS ist eine **Vorschau**: Sie wird automatisch gebaut und getestet, aber noch
> niemand hat damit gearbeitet. Rückmeldungen sind willkommen.
>
> Die Oberfläche des Programms ist englisch.

Warum noch eins? Die vorhandenen Betrachter und Editoren waren mir zu langsam, zu groß oder zu
umständlich. Ich wollte ein Programm, das sich leichtfüßig anfühlt: *snappy*.

Der Name verbindet *ferrum*, lateinisch für Eisen, das ja rostet, mit *MD* für Markdown.

## Funktionen

- **Schreiben im formatierten Text**: Markdown-Zeichen erscheinen nur dort, wo der Cursor steht
- **Drei Ansichten**: formatierter Text, Markdown-Quelltext oder beides nebeneinander
- **Tabs**, zwischen denen `Strg+Tab` in der Reihenfolge ihrer Benutzung wechselt, ein **Dateibaum** und eine **Gliederung** aus den Überschriften
- **Suchen und Ersetzen** im Text und **Suche in allen Dateien** eines Ordners, auch mit
  regulären Ausdrücken
- **Dein Markdown bleibt, wie du es geschrieben hast**: Das Programm formatiert keine Datei um
  und schreibt sie nur, wenn du speicherst
- **Macht dort weiter, wo du aufgehört hast**: Die Dateien vom letzten Mal sind wieder geöffnet
- **Kopien ungespeicherter Texte**, die einen Absturz überstehen
- **Bemerkt Änderungen durch andere Programme** und zeigt sie sofort
- **Elf Designs**, helle und dunkle, darunter One, Ayu, Solarized und die von VS Code
- **Schriftgröße** getrennt für formatierten Text und Quelltext, und eine Schriftart deiner Wahl für
  den Quelltext

Die Vorschau versteht GitHub Flavored Markdown (Tabellen, Aufgabenlisten, Durchstreichung,
einfache Webadressen) und dazu Fußnoten, Hinweiskästen wie `> [!TIP]`, `==Hervorhebungen==` und
Front Matter. Auch einfaches HTML wird angezeigt: zentrierter Text, Überschriften, Listen, Tabellen,
`<details>` (immer aufgeklappt) und Bilder mit vorgegebener Breite.

### Noch nicht unterstützt

- **Bilder** werden angezeigt, wenn es PNG-, JPEG- oder SVG-Dateien auf deinem Rechner sind. Von GIF
  und WebP erscheint nur die Beschreibung, `🖼 Text`. Das gilt mit Absicht auch für Bilder aus dem
  Internet: So erfährt kein Server, was du liest.
- **Mathematik und Diagramme** erscheinen als Quelltext, ebenso HTML-Blöcke, die mehr als einfache
  Elemente enthalten, zum Beispiel Formulare, Videos oder verbundene Tabellenzellen.
  `style`-Attribute wirken nicht.
- Die Syntaxfarben sind einfach: Kommentare, Zeichenketten, Zahlen, Schlüsselwörter und Schlüssel. Code in
  anderem Code, etwa Skripte in HTML, hat keine.
- Die Sprache eines Codeblocks und die Spalten einer Tabelle lassen sich nur im Quelltext ändern.
- Es gibt keinen Export nach HTML oder PDF und keine Rechtschreibprüfung.
- In der Quelltextansicht steht der Cursor in Texten, die von rechts nach links laufen, an der
  falschen Stelle.

## Installation

Lade das Programm von der Seite der
[Veröffentlichungen](https://github.com/klangme1ster/ferrumd/releases) herunter und entpacke es; zu
installieren ist nichts.

- **Linux** (x86-64, Ubuntu 22.04, Mint 21, Debian 12 oder neuer):
  `ferrumd-…-linux-x86_64.tar.gz`
- **Windows** (64 Bit): `ferrumd-…-windows-x86_64.zip`. Das Programm ist nicht signiert, deshalb
  warnt Windows vielleicht vor dem ersten Start.
- **macOS** (11 oder neuer, Apple- und Intel-Prozessoren; Vorschau):
  `ferrumd-…-macos-universal.tar.gz`. Verschiebe `FerruMD.app` in deine Programme. Das Programm ist
  nicht mit einem Apple-Entwicklerkonto signiert, deshalb verweigert macOS den ersten Start; erlaube
  ihn unter *Systemeinstellungen > Datenschutz & Sicherheit* mit *Dennoch öffnen*. Der erste Start
  kann mehrere Sekunden dauern.

Zum Selberbauen brauchst du [Rust](https://rustup.rs) (`rustup` holt
die passende Version von selbst) und die C-Werkzeuge zum Linken: `build-essential` unter Debian,
Ubuntu und Mint oder die
[Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) mit
"Desktopentwicklung mit C++" unter Windows.

```sh
git clone https://github.com/klangme1ster/ferrumd.git
cd ferrumd
cargo build --release
```

Das Programm ist danach eine einzige Datei, `target/release/ferrumd` (unter Windows
`ferrumd.exe`), rund 11 MB groß. Kopiere sie, wohin du willst, oder lege sie mit
`cargo install --path crates/ferrumd` in Cargos Programmordner ab.

Unter Linux läuft es mit Wayland und X11 und nutzt Bibliotheken, die jeder Desktop mitbringt
(`libxkbcommon`, `libwayland-client` oder `libX11`). Kopieren und Einfügen geht über X11, unter
Wayland ist dafür also XWayland nötig. Diese beiden Dateien bringen es mit seinem Symbol ins
Anwendungsmenü; erst dann zeigt Wayland das Symbol auch am Fenster. `ferrumd` muss dafür in einem
Ordner deines `PATH` liegen:

```sh
install -Dm644 crates/ferrumd/assets/ferrumd.svg ~/.local/share/icons/hicolor/scalable/apps/ferrumd.svg
install -Dm644 crates/ferrumd/assets/ferrumd.desktop ~/.local/share/applications/ferrumd.desktop
```

## Erste Schritte

```sh
ferrumd notizen.md            # eine Datei
ferrumd a.md b.md             # mehrere Dateien, jede in einem eigenen Tab
ferrumd ~/Notizen             # ein Ordner, angezeigt in der Seitenleiste
ferrumd --split notizen.md    # Quelltext und Vorschau nebeneinander
ferrumd neu.md                # eine neue Datei; sie entsteht beim Speichern
```

Alles ist über das Menü **☰** oben links erreichbar (oder mit `F10`). Oben rechts schaltest du
zwischen **Preview** (Vorschau), **Split** (geteilt) und **Source** (Quelltext) um. `F1` oder das
Menü **Help** zeigt eine englische Kurzfassung des Folgenden im Programm.

| Option | Wirkung |
| --- | --- |
| `--edit` | im Quelltext starten (gilt von selbst bei einer Datei, die es noch nicht gibt) |
| `--split` | mit Quelltext und Vorschau nebeneinander starten |
| `--sidebar` | mit Seitenleiste starten (gilt von selbst bei einem Ordner) |
| `--dark` | mit dunklem Design starten |
| `--theme NAME` | mit diesem Design aus dem Menü starten, zum Beispiel `"One Dark"` |
| `--size WxH` | Größe von Fenster oder Bild in Pixeln; sonst die letzte Größe, anfangs 1000x800 |
| `--at X,Y` | Platz des Fensters auf dem Bildschirm in Pixeln; gilt nur für diesen Start |
| `--screenshot OUT.ppm` | das Fenster als Bild speichern, ohne es zu öffnen |
| `--timing` | Zeit bis zum ersten Bild und Speicherbedarf ausgeben, dann beenden |
| `-h`, `--help` | Hilfe anzeigen |

## Bedienung

### Die Idee

- **Erst lesen, überall schreiben.** Eine Datei öffnet sich formatiert, und die Tasten blättern wie in
  einem Betrachter. Ein Klick in den Text macht ihn zum Editor, genau dort, wo du bist, ohne eigenes
  Fenster und ohne eigene Ansicht zum Schreiben.
- **Markdown bleibt sichtbar, wo du arbeitest.** Die Zeichen erscheinen am Cursor und sind sonst
  verborgen. So siehst du, was du schreibst und wie es aussehen wird. Wenn dir der reine Quelltext
  lieber ist, ist er einen Tastendruck entfernt, allein oder neben der Vorschau.
- **Deine Datei gehört dir.** Der Text ist das Dokument: Was du nicht anfasst, bleibt bis zum letzten
  Leerzeichen, wie es war. Geschrieben wird nur, wenn du speicherst, und Änderungen zu verwerfen
  musst du immer ein zweites Mal bestätigen.
- **Alles steht in einem Menü**, mit der Taste daneben. Du findest dich ohne Tasten zurecht und lernst
  die, die du oft brauchst, nebenbei.
- **Leicht und still.** Das Programm startet sofort, tut nichts, wenn du nichts tust, und verbindet
  sich nie von selbst mit dem Internet. Was es schwer machen würde, bleibt draußen.

### Schreiben

Klicke in den formatierten Text, um ihn zu bearbeiten; `Esc` führt zurück zum Lesen, wo die Tasten
blättern. Die Zeichen um fetten Text, Links usw. erscheinen, sobald der Cursor sie erreicht, und
lassen sich wie jeder andere Text ändern. Markdown wird beim Tippen erkannt:

| Eingabe | Ergebnis |
| --- | --- |
| `# `, `## ` … | eine Überschrift |
| `- `, `1. `, `- [ ] ` | eine Liste, nummerierte Liste, Aufgabenliste |
| `> ` | ein Zitat |
| drei Backticks | ein Codeblock |
| <code>&#124; a &#124; b &#124;</code> und `Enter` | eine Tabelle |
| `---` | eine Linie |

- `Enter` beginnt einen neuen Absatz, Listeneintrag oder eine Tabellenzeile; auf einem leeren
  Listeneintrag beendet es die Liste. `Umschalt+Enter` beginnt eine neue Zeile im selben Absatz.
- `Rücktaste` am Anfang von Überschrift, Listeneintrag oder Zitat macht daraus einen gewöhnlichen
  Absatz.
- `Tab` und `Umschalt+Tab` rücken einen Listeneintrag ein oder aus oder springen zur nächsten oder
  vorigen Tabellenzelle.
- Ein Klick auf ein Kästchen hakt es ab, auch beim Lesen.
- Ein HTML-Block erscheint als Quelltext, solange der Cursor darin steht.
- `Strg+C` kopiert die Auswahl beim Bearbeiten als Markdown, `Strg+Umschalt+C` als reinen Text.

### Dateien und Ordner

*Open File* (Datei öffnen), *Open Folder* (Ordner öffnen) und *Save As* (Speichern unter) nutzen
denselben Dialog: Tippe einen Pfad oder wähle aus der Liste. `Tab` ergänzt einen Namen, die
Pfeiltasten wählen aus, `Enter` öffnet. *Open Recent* zeigt die letzten 30 Dateien; tippe einen
beliebigen Teil des Pfads, um die Liste einzugrenzen.

Ohne Datei oder Ordner gestartet, öffnet das Programm wieder die Dateien vom letzten Mal, mit
demselben Tab im Vordergrund, und den Ordner der Seitenleiste. Nennst du beim Start Dateien oder einen
Ordner, wie es auch ein Doppelklick auf eine Datei tut, sind nur diese geöffnet, und was vorher offen
war, bleibt gemerkt. Bei mehreren Fenstern ohne genannte Dateien zählt das, in dem zuletzt eine Datei
geöffnet oder gespeichert oder das zuletzt geschlossen wurde.

Das Fenster erscheint wieder in seiner letzten Größe und an seinem letzten Platz. Unter Wayland
bleibt nur die Größe erhalten, denn Wayland verrät keinem Programm, wo sein Fenster steht. Mit
`env -u WAYLAND_DISPLAY ferrumd` läuft das Programm über XWayland und merkt sich auch den Platz,
wirkt auf skalierten Bildschirmen aber vielleicht weniger scharf.

Dateien, die du auf das Fenster ziehst, öffnen sich in Tabs, ein Ordner in der Seitenleiste.

Der Dateibaum zeigt Ordner, Markdown-Dateien (`.md`, `.markdown`, `.mdown`, `.mkd`, `.mkdn`, `.mdwn`,
`.mdx`, `.qmd`, `.rmd`), `.txt`, Code, Daten und Konfiguration in gängigen Sprachen sowie
Bilder (PNG, JPEG, SVG), die sich in einem eigenen Tab öffnen. *View > Only
Markdown and Text* lässt alles andere weg, auch bei den Suchen. Nur Markdown hat eine Vorschau; jede andere Textdatei wird so
gezeigt und bearbeitet, wie sie geschrieben ist, mit allen Zeilenumbrüchen. Neue Dateien erscheinen nach wenigen Sekunden.

Dateien und Gliederung teilen sich die Seitenleiste. **Files** und **Outline** oben darin blenden sie
ein und aus, und die Linie dazwischen lässt sich ziehen. Passen nicht alle Tabs in die Leiste,
verschiebst du sie mit dem Mausrad darüber oder mit den Pfeilen `‹` `›`.

Dateien, die kein gültiges UTF-8 sind, lassen sich lesen, aber nicht ändern, damit sie nicht
beschädigt werden.

### Links

Ein Klick im formatierten Text folgt einem Link, beim Bearbeiten mit gedrückter `Strg`-Taste. Links auf lokale Textdateien öffnen einen Tab, Links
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

Markdown fügt die Zeilen eines Absatzes zusammen, außer eine Zeile endet mit zwei Leerzeichen oder einem
`\`. *View > Keep Line Breaks* zeigt stattdessen jeden Zeilenumbruch, für Texte, die so geschrieben
sind. Die Datei bleibt dabei unverändert.

Code in einer bekannten Sprache ist eingefärbt, in Code-Dateien und in Codeblöcken, die ihre Sprache
hinter dem Zaun nennen, etwa ` ```rust `. *View > Syntax Colors* schaltet das ab. Bekannt sind Rust, Python,
JavaScript und TypeScript, C, C++, C#, Java, Kotlin, Go, Shell, PowerShell, Batch-Dateien, AutoHotkey,
JSON, YAML, TOML, INI, SQL, CSS, HTML und XML. Du kannst [eigene ergänzen](#eigene-sprachen).

`Strg+T` oder das Feld über dem Dateibaum findet Dateien des geöffneten Ordners über einen Teil ihres
Namens, oder ihres Pfads, wenn du einen `/` tippst. Die Pfeiltasten wählen aus, `Enter` öffnet und
zeigt wieder den Baum, `Esc` beendet die Suche. Versteckte Ordner, `target` und `node_modules` bleiben
außen vor.

`Strg+Umschalt+F` durchsucht alle Textdateien des geöffneten Ordners. Die Suche endet nach
2 Sekunden, 5000 Dateien oder 1000 Treffern (erkennbar am `+` hinter der Anzahl) und lässt
versteckte Dateien, Ordner namens `target` oder `node_modules` und Dateien über 4 MB aus.

### Wenn ein anderes Programm die Datei ändert

Die Datei, die du gerade siehst, wird einmal pro Sekunde geprüft.

- **Ohne ungespeicherte Änderungen** wird der neue Inhalt geladen. `Strg+Z` holt den alten zurück.
- **Mit ungespeicherten Änderungen** wird nichts überschrieben. Ein Hinweis mit `⚠` bleibt stehen,
  bis du entscheidest: Zweimal `Strg+S` behält deine Fassung, zweimal `F5` lädt die andere.

### Ungespeicherte Texte

Einen Tab oder das Fenster mit ungespeicherten Änderungen zu schließen, musst du ein zweites Mal
bestätigen. Bis zum Speichern werden wenige Sekunden nach dem Tippen Kopien der Texte abgelegt.
Stürzt das Programm oder der Rechner ab, sind sie beim nächsten Start wieder geöffnet.

## Tasten

| Taste | Wirkung |
| --- | --- |
| `F1` | Hilfe |
| `F10` | Menü |
| `Strg+N` | neuer Text |
| `Strg+O` / `Strg+Umschalt+O` / `Strg+R` | Datei / Ordner / zuletzt benutzte Datei öffnen |
| `Strg+S` / `Strg+Umschalt+S` | speichern / speichern unter |
| `F5` | Datei neu laden |
| `Strg+W` oder Mittelklick | Tab schließen; nach dem letzten bleibt das Programm offen |
| Tab ziehen | verschiebt ihn in der Leiste; außerhalb des Fensters losgelassen, öffnet er sich in einem neuen |
| Rechtsklick auf einen Tab oder im Dateibaum | Name oder Pfad kopieren, im Dateimanager zeigen, umbenennen, in neuem Fenster öffnen, Tabs schließen |
| Mauszeiger ruht auf einem Tab oder im Dateibaum | zeigt den ganzen Pfad |
| `Strg+Q` | beenden |
| `Strg+Tab` / `Strg+Umschalt+Tab` | zum zuvor benutzten Tab und zurück; weiteres `Tab` bei gehaltenem `Strg` geht weiter |
| `Strg+Bild ab` / `Strg+Bild auf` | nächster / voriger Tab in der Leiste |
| `Strg+E` | zwischen Vorschau und Quelltext wechseln |
| `Strg+P` | geteilte Ansicht ein und aus |
| `Strg+J` | Seitenleiste |
| `Strg+D` | zwischen hellem und dunklem Design wechseln |
| `Strg++` / `Strg+-` / `Strg+0` | Text größer / kleiner / normal in der Ansicht, in der du arbeitest |
| `Strg` und Mausrad | Schriftgröße der Ansicht unter dem Mauszeiger |
| `Strg+F` / `Strg+H` / `Strg+Umschalt+F` | suchen / ersetzen / im Ordner suchen |
| `F3` / `Umschalt+F3` | nächster / voriger Treffer |
| `Alt+Links` | zurück, nachdem du einem Link gefolgt bist (in der Vorschau) |
| `Esc` | Bearbeiten des formatierten Texts beenden |
| `Strg+B` / `Strg+I` / `` Strg+` `` | fett / kursiv / Code, an und aus |
| `Strg+Z` / `Strg+Y` | rückgängig / wiederholen, auch `Strg+Umschalt+Z` |
| `Strg+X` / `Strg+C` / `Strg+V` / `Strg+A` | ausschneiden / kopieren / einfügen / alles auswählen |
| `Strg+Umschalt+C` | ohne Markdown-Zeichen kopieren |
| `Tab` / `Umschalt+Tab` | einrücken / ausrücken |
| `Umschalt+Enter` | neue Zeile im selben Absatz (im formatierten Text) |

**Auf dem Mac** gilt `Cmd` statt `Strg`, außer bei `Ctrl+Tab` und `Ctrl+Bild auf`/`ab`. Diese Tasten weichen weiter ab:

| Taste auf dem Mac | Wirkung |
| --- | --- |
| `Cmd+Option+F` | ersetzen |
| `Cmd+G` / `Cmd+Umschalt+G` | nächster / voriger Treffer |
| `Cmd+Umschalt+Z` | wiederholen |
| `Cmd+Option+C` / `W` / `R` | die Optionen der Suchleiste |
| `Option` und Pfeile, `Cmd` und Pfeile | wortweise, an die Enden von Zeile und Text |
| `Cmd+Links` | zurück, nachdem du einem Link gefolgt bist (beim Lesen) |

Per Doppelklick im Finder öffnet das Programm noch keine Dateien: Nimm `Cmd+O` oder die
Befehlszeile mit `FerruMD.app/Contents/MacOS/ferrumd DATEI`.

Die Breiten änderst du, indem du den Rand der Seitenleiste oder die Linie zwischen den beiden
Ansichten ziehst.

### Schriftgröße und Schriftart

Formatierter Text und Quelltext haben je eine eigene Größe, die sich das Programm merkt. *Source
Font* im Menü **View** listet die installierten Schriften mit fester Breite; ein Teil des Namens
grenzt die Liste ein. Die Schrift gilt für den Quelltext und für Code im formatierten Text.

### Designs

Das Menü **Theme** bietet fünf helle und sechs dunkle Designs. Das Programm merkt sich je eines;
`Strg+D` wechselt zwischen den beiden. Solange du nicht selbst von Hell nach Dunkel oder zurück
gewechselt hast, entscheidet beim Start die Einstellung deines Systems, welches erscheint.

### Eigene Sprachen

Lege eine Textdatei mit beliebigem Namen in den Ordner `languages` neben den Einstellungen (siehe
[unten](#wo-was-gespeichert-wird)) und starte das Programm neu. Sie beschreibt eine oder mehrere Sprachen,
eine Eigenschaft pro Zeile:

```text
name lua
files lua
line --
block --[[ ]]
string " " \
words and do else end for function if local nil not or return then while
```

| Zeile | Bedeutung |
| --- | --- |
| `name` | beginnt eine Sprache |
| `files` | Endungen ihrer Dateien und andere Namen für sie |
| `line //` | ein Kommentar bis zum Zeilenende; `line_spaced` nur am Zeilenanfang oder nach einem Leerzeichen |
| `block /* */` | ein Kommentar mit Anfang und Ende |
| `string " " \` | eine Zeichenkette in einer Zeile; der dritte Teil, falls vorhanden, ist das Zeichen, das dem nächsten die Bedeutung nimmt |
| `text """ """` | eine Zeichenkette, die über mehrere Zeilen gehen darf |
| `char ' \` | ein Anführungszeichen um ein einzelnes Zeichen |
| `words` | hervorgehobene Wörter; darf mehrmals vorkommen |
| `letters $-` | weitere Zeichen, die zu Wörtern gehören |
| `case ignore` | Groß- und Kleinschreibung sind gleich |
| `key :` | das Zeichen zwischen Schlüssel und Wert |
| `section [` | Zeilen, die mit `[` beginnen, sind Überschriften |
| `tags yes` | Auszeichnung wie HTML |

Deine Sprachen gehen denen des Programms vor, wenn sie gleich heißen. Dateien mit einer Endung, die du
nennst, erscheinen im Dateibaum. Die [Sprachen des Programms](crates/ferrumd/assets/languages.txt) sind
genauso geschrieben und dienen als Beispiele.

## Wo was gespeichert wird

| | Linux | Windows | macOS |
| --- | --- | --- | --- |
| Einstellungen, offene und zuletzt benutzte Dateien | `~/.local/state/ferrumd/state` | `%APPDATA%\ferrumd\state` | `~/Library/Application Support/ferrumd/state` |
| Kopien ungespeicherter Texte | `~/.local/state/ferrumd/recovery` | `%APPDATA%\ferrumd\recovery` | `~/Library/Application Support/ferrumd/recovery` |

Ist `XDG_STATE_HOME` gesetzt, tritt es unter Linux an die Stelle von `~/.local/state`. Zu den Einstellungen
gehören Designs, Schriftgrößen, Schriftart, Seitenleiste, Breiten und Fenster; lösche die Datei, um sie zurückzusetzen und
die gemerkten Dateien zu vergessen. Das
Programm selbst baut keine Netzwerkverbindungen auf.

## Mithelfen mit einem Debug-Bericht

Ist das Programm langsam oder verhält es sich merkwürdig, benutze es eine Weile und wähle dann im
Menü **Help > Debug Report**. Es öffnet sich ein Text mit Messwerten: wie lange der Start, jede Art
von Eingabe und das Zeichnen gedauert haben, welche Momente langsam waren, dazu Angaben wie System,
Prozessor, Bildschirme, Speicher und die Größe der offenen Texte. Nach einem Absturz nennt er auch
die Stelle im Programm, an der er passiert ist.

Der Bericht enthält keine Namen und keine Inhalte von Dateien, und nichts wird verschickt. Lies ihn,
schreib dazu, was dir aufgefallen ist, speichere oder kopiere ihn und hänge ihn an ein
[Issue](https://github.com/klangme1ster/ferrumd/issues) an.

## Geschwindigkeit

Gemessen mit dem Release-Build auf dem Linux-Rechner des Entwicklers; mit `--timing` misst du
selbst.

| Datei | Erstes Bild | Speicher (PSS) | Ein Tastendruck |
| --- | --- | --- | --- |
| klein | rund 70 ms | 14 MB | 0,6 ms |
| 1 MB | rund 80 ms | 40 MB | 0,6 ms |
| 10 MB | rund 350 ms | 290 MB | 0,9 ms |

Die großen Dateien bestehen überwiegend aus kurzen Listeneinträgen, einem ungünstigen Fall. Die
Tastendrücke gelten für den Quelltext; im formatierten Text dauern sie 0,5 ms, 2 ms und 21 ms.

## Entwicklung

| Crate | Inhalt |
| --- | --- |
| `crates/ferrumd-syntax` | Block-Parser ohne Abhängigkeiten |
| `crates/ferrumd-inline` | Parser für Hervorhebungen, Links usw., portiert aus MarkText |
| `crates/ferrumd-editor` | Text, Cursor, Rückgängig und Suche ohne Oberfläche |
| `crates/ferrumd` | das Programm |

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

Die Designs One, Ayu, Solarized und Light/Dark Modern folgen den Originalen von GitHub, Ike Ku,
Ethan Schoonover und Microsoft; deren Lizenzen stehen in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

[MIT](LICENSE). Der Inline-Parser ist eine Portierung aus
[MarkText](https://github.com/marktext/marktext) von Luo Ran und den MarkText-Mitwirkenden,
ebenfalls unter der MIT-Lizenz. Dieses Projekt ist von MarkText unabhängig. Fenster, Text und
Zwischenablage beruhen auf [winit](https://github.com/rust-windowing/winit),
[softbuffer](https://github.com/rust-windowing/softbuffer),
[cosmic-text](https://github.com/pop-os/cosmic-text),
[resvg](https://github.com/linebender/resvg) und [arboard](https://github.com/1Password/arboard).
