## General application strings (German)

## Menus

# Cursor replacement and recorded path editing.
cursor-image = Mauszeigerbild
cursor-image-original = Aufgezeichnete Form
cursor-image-arrow = Geometrischer Pfeil
cursor-image-ring = Ringzeiger
cursor-image-crosshair = Fadenkreuz
cursor-image-custom = Eigenes Bild
cursor-image-choose = Mauszeigerbild wählen…
cursor-image-files = Mauszeigerbilder
cursor-hotspot-x = Zeigerspitze X
cursor-hotspot-y = Zeigerspitze Y
cursor-image-fallback = Mauszeigerbild nicht verfügbar. Die aufgezeichnete Form wird verwendet.
cursor-edit-path = Mauszeigerpfad bearbeiten
cursor-edit-done = Pfadbearbeitung beenden
cursor-edit-hint = Wähle oder ziehe einen Punkt. Zeiten beziehen sich auf die Originalaufnahme. Wähle zwei Punkte, um ein Segment zu begradigen.
cursor-edit-unavailable = Für diesen Clip sind keine lesbaren Mausbewegungsdaten verfügbar.
cursor-edit-limit = Diese Bearbeitung überschreitet die unterstützten Koordinaten-, Zeit- oder Punktgrenzen.
cursor-point-row = Punkt bei { $time } s
cursor-point-handle = Mauszeigerpunkt bei { $time } s
cursor-point-x = Mauszeigerpunkt X
cursor-point-y = Mauszeigerpunkt Y
cursor-delete-point = Mauszeigerpunkt löschen
cursor-segment-start = Segment hier beginnen
cursor-straighten = Bis zum gewählten Punkt begradigen
cursor-reset-path = Mauszeigerpfad zurücksetzen

# Media replacement and missing-file relinking.
replace-title = Medien ersetzen…
replace-media-files = Mediendateien
replace-missing = Fehlt: { $name }
replace-relink = Datei suchen…
replace-explanation = Alle Verwendungen behalten ihre Schnitte, Effekte und Zeiten. Zu kurze Dateien oder fehlende benötigte Spuren werden abgelehnt.
replace-probing = Ersatzdatei wird analysiert…
replace-cursor-title = Aufgezeichnete Mauszeigerdaten – bitte auswählen:
replace-cursor-keep = Aktuelle Mauszeigerdaten behalten
replace-cursor-remove = Mauszeigerdaten entfernen
replace-cursor-adjacent = Passende Mauszeigerdaten neben der Ersatzdatei verwenden
replace-apply = Ersetzen
replace-probe-error = Die Ersatzdatei konnte nicht gelesen werden. Wähle eine unterstützte Mediendatei.
replace-stale = Dieses Medium wurde während der Vorbereitung geändert. Bitte erneut starten.
replace-incompatible = Wähle denselben Medientyp: Video, Audio oder Standbild.
replace-stream-missing = Der Ersatzdatei fehlt eine von einem Schnitt benötigte Video- oder Audiospur.
replace-too-short = Die Ersatzdatei ist für die vorhandenen Schnitte, Standbilder oder Masken zu kurz.
replace-complete = Medium ersetzt. Alle Bearbeitungen wurden beibehalten.

menu-file = Datei

## Captions export and matte sources
preset-mkv-h264 = MKV (H.264)
export-captions = Untertitel
export-captions-mode = Untertitel-Ausgabe
export-captions-off = Untertitel nicht exportieren
export-captions-burn = Ins Bild einbrennen
export-captions-soft = Weiche Untertitel (MP4-Text / MKV-SRT)
export-captions-ass = Weiche Untertitel (MKV-ASS)
matte-title = Spur- / Medien-Matte
matte-source = Matte-Quelle
matte-mode = Matte-Modus
matte-none = Keine Matte
matte-track = Spur
matte-media = Medium
matte-missing = Matte-Quelle fehlt
matte-alpha = Alpha
matte-alpha-inverted = Invertiertes Alpha
matte-luma = Helligkeit
matte-luma-inverted = Invertierte Helligkeit
matte-hint = Quellspuren wirken auch ausgeblendet. Medien nutzen die Quellzeit dieses Clips. Zyklen und fehlende Quellen sind transparent.
menu-edit = Bearbeiten
menu-view = Ansicht
menu-clip = Clip
menu-export = Exportieren
menu-help = Hilfe
menu-language = Sprache
menu-recent-projects = Zuletzt verwendete Projekte
menu-no-recent = Keine zuletzt verwendeten Projekte
language-system = Systemstandard ({ $language })

## Actions (menus, command palette, shortcuts)

action-new-project = Neues Projekt
action-open-project = Projekt öffnen…
action-save-project = Projekt speichern
action-save-project-as = Projekt speichern unter…
action-import-media = Medien importieren…
action-export = Exportieren…
action-record = Aufnehmen
action-undo = Rückgängig
action-redo = Wiederholen
action-cut = Ausschneiden
action-copy = Kopieren
action-paste = Einfügen
action-delete = Löschen
action-ripple-delete = Löschen und Lücke schließen
action-split = Am Abspielkopf teilen
action-select-all = Alles auswählen
action-command-palette = Befehlspalette…
action-preferences = Einstellungen…
action-toggle-properties = Eigenschaften-Bereich
action-toggle-tools = Werkzeug-Bereich
action-toggle-theme = Helles/dunkles Design umschalten
action-timeline-zoom-in = Zeitleiste vergrößern
action-timeline-zoom-out = Zeitleiste verkleinern
action-timeline-zoom-fit = Zeitleiste einpassen
action-play-pause = Wiedergabe / Pause
action-about = Über { $app }
action-quit = Beenden
action-add-marker = Marker hinzufügen
action-add-track = Spur hinzufügen
action-goto-start = Zum Anfang
action-goto-end = Zum Ende
action-prev-frame = Vorheriges Bild
action-next-frame = Nächstes Bild
# Transport navigation, range marks, gaps and chapter lists
action-prev-edit-point = Vorheriger Schnittpunkt
action-next-edit-point = Nächster Schnittpunkt
action-prev-marker = Vorheriger Marker
action-next-marker = Nächster Marker
action-goto-time = Gehe zu Zeit…
action-mark-in = In-Punkt setzen
action-mark-out = Out-Punkt setzen
action-loop-playback = Wiedergabe wiederholen
action-nudge-left = Clips nach links schieben
action-nudge-right = Clips nach rechts schieben
goto-time-title = Gehe zu Zeit
goto-time-hint = Gib eine Zeit ein, etwa 1:23;15 (Bilder), 1:23.500 oder 83 (Sekunden).
goto-time-invalid = Das ist keine gültige Zeit.
goto-time-go = Springen
timeline-close-gap = Lücke schließen
marker-copy-chapters = Kapitelliste kopieren
marker-copy-chapters-hint = Kopiert eine Zeile pro Exportkapitel, etwa „0:00 Intro“, für Videobeschreibungen.
marker-chapters-copied = Kapitelliste kopiert.
marker-chapters-short = Kapitelliste kopiert. Viele Videoplattformen zeigen Kapitel erst ab 3 Kapiteln mit je mindestens 10 Sekunden.
marker-chapters-intro = Intro
action-shortcuts = Tastenkürzel

## Left tool tabs

tool-media = Medien
tool-library = Bibliothek
tool-annotations = Anmerkungen
tool-transitions = Übergänge
tool-behaviors = Verhalten
tool-animations = Animationen
tool-cursor = Cursor-Effekte
tool-narration = Sprachaufnahme
tool-audio-fx = Audioeffekte
tool-visual-fx = Visuelle Effekte
tool-captions = Untertitel

## Panels

panel-properties = Eigenschaften
panel-properties-empty = Wähle ein Element auf der Leinwand oder in der Zeitleiste aus, um seine Eigenschaften zu bearbeiten.
panel-coming-soon = Dieses Werkzeug folgt in einer späteren Version.
panel-media-empty = Noch keine Medien. Importiere Dateien, ziehe sie hierher oder starte eine Aufnahme.
media-items-count = { $count ->
    [one] { $count } Element
   *[other] { $count } Elemente
}

## Media bin

media-drop-hint = Dateien hier ablegen, um sie zu importieren
media-preview = Vorschau
media-remove = Aus der Medienablage entfernen
media-close-preview = Vorschau schließen
media-analyzing = Wird analysiert…
media-failed = Diese Datei kann nicht importiert werden
media-copy-refused = Diese Datei ist nicht die Bearbeitungskopie, die der Import angelegt hat, und wird deshalb nicht geöffnet. Eine Bearbeitungskopie enthält FFV1-Bilder oder 32-Bit-Gleitkomma-PCM-Ton in Matroska und nichts anderes.
media-provenance-badge = KI
media-provenance-synthetic = KI-generiert: { $reasons }
media-provenance-declared = Als nicht KI-generiert erklärt
media-provenance-unknown = Herkunft nicht angegeben
media-provenance-by-generator = Angabe des Programms { $name }
media-provenance-by-user = Angabe von { $name }
media-provenance-segments = Die Angabe gilt für { $count } Abschnitte der Datei.
media-path-unstorable = Der Datei- oder Ordnername enthält Zeichen, die das Projekt nicht speichern kann. Benenne ihn um und versuche es erneut.
dialog-filter-media = Mediendateien
dialog-filter-all = Alle Dateien
canvas-preview-title = Vorschau: { $name }

## Toolbar

toolbar-record = Aufnehmen
toolbar-export = Exportieren
toolbar-untitled = Unbenanntes Projekt
toolbar-unsaved = Ungespeicherte Änderungen

## Canvas

canvas-zoom-fit = Einpassen
canvas-empty-hint = Ziehe Medien auf die Zeitleiste, um mit dem Schnitt zu beginnen.
canvas-mode-select = Auswählen
canvas-mode-pan = Verschieben
canvas-mode-crop = Zuschneiden
canvas-zoom = Zoom

## Timeline

timeline-track = Spur { $index }
timeline-empty-hint = Medien hier ablegen, um mit dem Schnitt zu beginnen.
timeline-lock-track = Spur sperren
timeline-hide-track = Spur ausblenden
timeline-mute-track = Spur stummschalten
timeline-magnetic = Magnetische Spur
timeline-snapping = Einrasten
timeline-zoom = Zeitleisten-Zoom
timeline-range-start = Bereichsanfang
timeline-range-end = Bereichsende

## Command palette

palette-placeholder = Befehl eingeben…
palette-no-results = Keine passenden Befehle

## Preferences

prefs-title = Einstellungen
prefs-cache-namespace-invalid = Der Cache-Unterordner muss ein beschreibbarer Ordner sein, keine Datei oder Verknüpfung: { $path }
prefs-region-outside = Der gespeicherte Bereich liegt teilweise außerhalb dieses Bildschirms. Wählen Sie eine passende Vorgabe oder bearbeiten Sie den Bereich vor der Aufnahme.
prefs-general = Allgemein
prefs-language = Sprache
prefs-theme = Design
theme-dark = Dunkel
theme-light = Hell
theme-system = Wie System
prefs-close = Schließen

# Paths, recording defaults and performance preferences
prefs-recording = Aufnahmevorgaben
prefs-performance = Leistung
prefs-apply = Übernehmen
prefs-saving = Ordner prüfen und speichern…
prefs-invalid = Die Aufnahmevorgaben oder das Cache-Limit liegen außerhalb des unterstützten Bereichs.
prefs-worker-error = Die Einstellungen konnten nicht vollständig gespeichert werden.
prefs-save-error = Einstellungen nicht übernommen: { $error }
settings-unreadable = Die gespeicherten Einstellungen konnten nicht gelesen werden, daher gelten die Standardwerte. Die bisherige Datei wurde als { $path } aufbewahrt.
prefs-absolute-folder = Einen absoluten Ordnerpfad wählen: { $path }
prefs-recordings-folder = Aufnahmeordner
prefs-cache-folder = Mediencache-Ordner
prefs-browse = Durchsuchen…
prefs-browse-folder = { $folder } auswählen
prefs-folder-default = Ein leeres Feld verwendet den Standardordner.
prefs-preview-quality = Vorschauauflösung
prefs-quality-full = Voll
prefs-quality-half = Halb
prefs-quality-quarter = Viertel
prefs-preview-help = Ändert das Rendern und Decodieren der Vorschau. Der Export behält die gewählte Auflösung.
prefs-filmstrips = Filmstreifen auf der Zeitleiste anzeigen
prefs-cache-limit = Diskcache-Limit (MiB)
prefs-cache-help = Speichert Vorschaubilder und Wellenformen. Null deaktiviert den Diskcache; vorhandene Dateien bleiben bis zur erneuten Nutzung erhalten.
prefs-auto-proxies = Vorschau-Proxys für rechenintensive Videos nach dem Import erstellen
prefs-auto-proxies-help = Neu importierte Videos über Full HD, mit mehr als 60 fps ab Full HD oder in HEVC, AV1 oder ProRes erhalten im Hintergrund einen 720p-Vorschau-Proxy. Dafür muss der Diskcache aktiv sein. Aufnahmen werden nicht automatisch umgewandelt; Exporte verwenden immer die Originale.
prefs-recording-help = Gilt für neue Aufnahmen. Vor dem Start können Sie diese Auswahl im Recorder ändern.
prefs-source = Standard-Aufnahmequelle
prefs-monitor = Standardbildschirm
prefs-window-fresh = Bei Fensteraufnahmen muss immer ein aktuelles Fenster ausgewählt werden.
prefs-region-x = Bereich links
prefs-region-y = Bereich oben
prefs-region-width = Bereichsbreite
prefs-region-height = Bereichshöhe
prefs-microphone-device = Standardmikrofon
prefs-camera-device = Standardkamera
prefs-custom-size = Eigene Größe
prefs-camera-width = Kamerabreite
prefs-camera-height = Kamerahöhe
prefs-device-missing = Nicht verfügbar: { $device }
prefs-device-unavailable = Gespeichertes Gerät nicht verfügbar: { $device }. Wählen Sie ein Gerät, bevor Sie diese Quelle verwenden.


## About

about-title = Über { $app }
about-version = Version { $version }
about-license = Freie Software unter der GNU General Public License v3.0 oder neuer.
about-ffmpeg = Verwendet Bibliotheken des FFmpeg-Projekts (ffmpeg.org) unter der GNU GPL v3.
about-disclaimer = { $app } ist ein unabhängiges Open-Source-Projekt. Es steht in keiner Verbindung zu Herstellern kommerzieller Bildschirmaufnahme-Software und wird von diesen nicht unterstützt.
about-notice = Lizenzen von Drittanbietern stehen in der Datei NOTICE.
about-companion = Begleit-App: { $name }, das KI-Videostudio, dessen Szenenpakete { $app } importiert.

## Dialogs and status

dialog-ok = OK
dialog-cancel = Abbrechen
dialog-yes = Ja
dialog-no = Nein
status-ready = Bereit

## Projects and editing

dialog-unsaved-title = Ungespeicherte Änderungen
dialog-unsaved-body = Möchtest du die Änderungen an „{ $name }“ speichern?
dialog-save = Speichern
dialog-dont-save = Nicht speichern
close-stopping-work = Der laufende Export bzw. die Spracherkennung wird vor dem Schließen abgebrochen … Erneut schließen, um sofort zu beenden; unfertige Dateien können dann zurückbleiben.
dialog-filter-project = { $app }-Projekt
error-open-project = Das Projekt konnte nicht geöffnet werden: { $error }
error-save-project = Das Projekt konnte nicht gespeichert werden: { $error }
error-autosave = Die automatische Sicherung ist fehlgeschlagen. Bei einem Absturz könnten ungespeicherte Änderungen verloren gehen. Speichere das Projekt, um sie zu behalten. ({ $error })
recover-title = Ungespeicherte Arbeit wiederherstellen
recover-body = { $app } hat ungespeicherte Arbeit aus einer früheren Sitzung gefunden.
recover-open = Wiederherstellen
recover-discard = Verwerfen
edit-error-overlap = An dieser Stelle ist nicht genug Platz.
edit-error-locked = Die Spur ist gesperrt.
edit-error-source = Das Medium ist nicht lang genug.
edit-error-generic = Diese Änderung ist nicht möglich.
edit-error-clipboard-media = Ein kopierter Clip verweist auf einen fehlenden oder mehrdeutigen Medieneintrag.
edit-error-clipboard-matte = Kopiere die Maskenspur zusammen mit dem Clip oder füge ihn in seiner ursprünglichen Timeline ein.
media-in-use = Dieses Medium wird in der Zeitleiste verwendet.
media-missing = { $count ->
    [one] { $count } Mediendatei fehlt.
   *[other] { $count } Mediendateien fehlen.
}
cursor-data-missing = { $count ->
    [one] { $count } Mauszeigerdatei fehlt, die Aufnahme zeigt daher keinen Mauszeiger.
   *[other] { $count } Mauszeigerdateien fehlen, die Aufnahmen zeigen daher keinen Mauszeiger.
}
media-add-to-timeline = Am Abspielkopf in die Zeitleiste einfügen
timeline-insert-track-above = Spur darüber einfügen
timeline-insert-track-below = Spur darunter einfügen
timeline-remove-track = Spur entfernen
clip-detach-audio = Video und Audio trennen
marker-remove = Marker entfernen
prop-clip = Clip
prop-name = Name
prop-source = Quelle
prop-start = Start
prop-duration = Dauer
prop-media-in = Startpunkt im Medium
prop-track = Spur
prop-selected-clips = { $count ->
    [one] { $count } Clip ausgewählt
   *[other] { $count } Clips ausgewählt
}

## Clip properties and canvas

prop-transform = Transformation
prop-scale = Skalierung
prop-rotation = Drehung
prop-opacity = Deckkraft
prop-crop = Zuschnitt
prop-crop-left = Links
prop-crop-top = Oben
prop-crop-right = Rechts
prop-crop-bottom = Unten
prop-audio = Audio
prop-volume = Lautstärke
prop-keyframe-add = Keyframe am Abspielkopf hinzufügen
prop-keyframe-remove = Keyframe am Abspielkopf entfernen
prop-reset = Eigenschaften zurücksetzen
canvas-no-gpu = GPU-Vorschau ist nicht verfügbar

## Export

action-export-frame = Einzelbild als Bild exportieren…
export-title = Exportieren
export-format = Format
export-file = Datei
export-browse = Durchsuchen…
export-size = Größe
export-size-project = Projektgröße
export-fps = Bildrate
export-fps-project = Projekt
export-quality = Qualität
quality-best = Beste
quality-high = Hoch
quality-medium = Mittel
quality-small = Kleine Datei
export-hardware = Hardware-Kodierung
export-hardware-none = Software
export-range = Bereich
export-range-all = Gesamte Zeitleiste
export-range-selection = Auswahl
export-chapters = Marker als Kapitel
export-start = Exportieren
export-running = Export läuft…
export-progress = Bild { $done } von { $total } · noch etwa { $remaining }
export-done = Export abgeschlossen
export-open-folder = Im Ordner anzeigen
export-failed = Export fehlgeschlagen
export-failed-detail = Export fehlgeschlagen: { $error }
export-frame-done = Bild gespeichert: { $path }
preset-mp4-h264 = MP4 – H.264 (am kompatibelsten)
preset-mp4-hevc = MP4 – H.265/HEVC (kleinere Dateien)
preset-mp4-av1 = MP4 – AV1 (kleinste Dateien)
preset-webm = WebM – VP9 + Opus (Web)
preset-prores = MOV – ProRes 422 HQ (Weiterbearbeitung)
preset-gif = Animiertes GIF
preset-m4a = Nur Audio – M4A (AAC)
preset-mp3 = Nur Audio – MP3
preset-wav = Nur Audio – WAV (unkomprimiert)

## Recorder

recorder-title = Neue Aufnahme
recorder-source = Aufnehmen
source-display = Bildschirm
source-window = Fenster
source-region = Bereich
recorder-pick-window = Fenster auswählen…
recorder-source-title = Aufnahmequelle auswählen
recorder-full-screen = Gesamter Bildschirm
recorder-on-desktop = Auf dem Desktop auswählen
recorder-source-refresh = Vorschauen aktualisieren
recorder-source-empty = Keine Quellen verfügbar. Öffne ein Fenster und aktualisiere die Vorschau.
recorder-window-hint = Klick oder Enter zum Auswählen · Tab zum Wechseln · Esc zum Abbrechen
recorder-window-display = Die Bildschirmanordnung lässt sich nicht darstellen. Prüfe die Anzeigeeinstellungen.
recorder-window-error = Fenster konnte nicht ausgewählt werden: { $error }
recorder-pick-display = Bildschirm auswählen…
recorder-choose-device = Gerät auswählen…
recorder-saved-device-unavailable = Gespeichertes Gerät nicht verfügbar
recorder-region-size = Größe
recorder-region-custom = Benutzerdefiniert
recorder-audio = Audio
recorder-mic = Mikrofon
recorder-default-device = Standardgerät
recorder-no-mic = Kein Mikrofon gefunden
recorder-system-audio = Systemaudio
recorder-options = Optionen
recorder-fps = Bildrate
recorder-fps-output-help = Ausgabebildrate. Der Bildschirm kann weniger unterschiedliche Bilder liefern.
recorder-fps-requested = { $fps } fps Ausgabe · Bildschirmintervall angefordert
recorder-fps-output-only = { $fps } fps Ausgabe · Bildschirmintervall des Systems
recorder-countdown = Countdown (3 s)
recorder-remote-visible = Aufnahmeleiste bei Fernwartung anzeigen
recorder-remote-visible-help = Countdown und Bedienelemente bleiben in Bildschirmübertragungen sichtbar. Sie können dadurch auch im Video erscheinen.
recorder-keystrokes = Tastenanschläge aufzeichnen
recorder-keystrokes-privacy = Protokolliert gedrückte Tasten (für Tastenanzeigen). Auch eingegebene Passwörter werden protokolliert.
recorder-hotkeys = F9 pausiert oder setzt fort, F10 beendet. Die Aufnahmeleiste ist in der Aufnahme nicht sichtbar.
recorder-start = Aufnahme starten
recorder-starting-in = Aufnahme beginnt in { $seconds }…
recorder-pause = Pause
recorder-resume = Fortsetzen
recorder-stop = Beenden
recorder-discard = Aufnahme verwerfen
recorder-failed = Aufnahme fehlgeschlagen: { $error }
recorder-failed-partial = Aufnahme abgebrochen: { $error }. Das bis dahin Aufgenommene liegt in { $path }.
recorder-discard-confirm = Verwerfen?
recorder-hotkey-unavailable = Tastenkürzel { $key } ist nicht verfügbar (vermutlich von einer anderen Anwendung belegt).

## Annotations

annotations-callouts = Beschriftungen
annotations-visualizers = Audio-Visualisierungen
annotation-audio-level-bars = Stereo-Pegelbalken
audio-waveform-source = Zeigt beide Audiokanäle der Komposition für das gewählte Zeitfenster vor der aktuellen Position.
audio-waveform-window = Wellenform-Zeitfenster
audio-waveform-window-value = { $duration } ms
palette-waveform-window = Wellenform-Zeitfenster auf { $duration } ms setzen
annotation-audio-waveform = Stereo-Wellenform
audio-levels-source = Stereo-Spitzenpegel der angezeigten Komposition (−60 bis 0 dBFS).
audio-levels-pending = Audiovisualisierung wird vorbereitet…
audio-levels-failed = Die Audiovisualisierung ist nicht verfügbar.
audio-source-unavailable = Audioquelle nicht verfügbar.
audio-source-select = Audioquelle
audio-source-composition = Komposition
audio-source-unbound = Nicht zugewiesen
audio-source-track-hint = Verwendet Spureffekte und Lautstärke vor der abschließenden Pegelbegrenzung. Erzeugte Klickgeräusche sind ausgeschlossen.
audio-source-export-unavailable = Für den Video- und Bildexport benötigt jede Audiovisualisierung eine verfügbare, gültige Quelle.
export-source-unreadable = Die Quelldatei eines Clips lässt sich nicht dekodieren, daher würde der Clip im Export fehlen: { $path }
export-background-mask-unavailable = Ein Clip entfernt seinen Hintergrund, aber seine Maske wurde noch nicht berechnet oder ist nicht lesbar, daher würde der Export den Hintergrund zeigen: { $path }
audio-source-analysis-limit = Die Audiovisualisierung überschreitet die unterstützte Quellenanzahl oder Dauer.
audio-levels-limit = Die Audiovisualisierung überschreitet die unterstützte Zeitleistenlänge.
audio-levels-retry = Audioanalyse erneut versuchen
audio-levels-refresh = Audiovisualisierung aktualisieren
audio-levels-stale = Diese Vorschau hat sich geändert. Aktualisiere ihre Audiovisualisierung.
audio-levels-layout-refresh = Layoutvorschau aktualisieren
annotations-shapes = Formen
annotations-arrows = Pfeile & Linien
annotations-effects = Unschärfe & Hervorhebung
annotations-favorites = Favoriten
annotations-hint = Klicken fügt am Abspielkopf ein, oder auf die Zeitleiste ziehen.
annotations-no-favorites = Noch keine Favoriten. Wähle eine Anmerkung aus und klicke in den Eigenschaften auf „Zu Favoriten hinzufügen“.
annotations-remove-favorite = Aus Favoriten entfernen
annotations-add-favorite = Zu Favoriten hinzufügen
annotations-favorite-added = Zu Favoriten hinzugefügt.
annotation-sample-text = Dein Text hier
annotation-sample-title = Titel
annotation-text = Text
annotation-arrow = Pfeil
annotation-line = Linie
shape-rectangle = Rechteck
shape-rounded = Abgerundetes Rechteck
shape-ellipse = Ellipse
shape-triangle = Dreieck
shape-bubble = Sprechblase
effect-blur = Weichzeichnen
effect-pixelate = Verpixeln
effect-highlight = Hervorheben
effect-spotlight = Spotlight
line-end-none = Keins
line-end-arrow = Pfeil
line-end-dot = Punkt
font-default = Standard (serifenlos)
prop-text = Text
prop-add-text = Text hinzufügen
prop-font = Schrift
prop-font-size = Größe
prop-bold = Fett
prop-italic = Kursiv
prop-align = Ausrichtung
prop-outline = Kontur
prop-dashed = Gestrichelt
prop-style = Stil
prop-fill = Füllung
prop-border = Rahmen
prop-line = Linie
prop-line-start = Anfang
prop-line-end = Ende
prop-corner-radius = Eckenradius
prop-shadow = Schatten
prop-shadow-blur = Schattenunschärfe
prop-shadow-distance = Schattenabstand
prop-effect = Effekt
prop-effect-type = Art
prop-blur-radius = Radius
prop-block-size = Blockgröße
prop-strength = Stärke
prop-dimming = Abdunklung
prop-feather = Weiche Kante
prop-effect-shape = Form
prop-color = Farbe
prop-size = Größe
prop-width = Breite
prop-height = Höhe

## Transitions

transitions-hint = Klicken fügt den Übergang an beiden Enden der ausgewählten Clips ein, oder auf eine Clip-Kante ziehen. Aneinanderstoßende Clips erhalten einen gemeinsamen Übergang.
transitions-direction = Richtung
transitions-duration = Länge
transitions-start = Anfang
transitions-end = Ende
transitions-select-clips = Wähle zuerst einen oder mehrere Clips aus.
transition-none = Keiner
transition-fade = Überblenden
transition-fade-black = Über Schwarz
transition-fade-white = Über Weiß
transition-slide = Schieben
transition-push = Verdrängen
transition-wipe = Wischen
transition-zoom = Zoom
direction-left = Links
direction-right = Rechts
direction-up = Oben
direction-down = Unten
prop-transitions = Übergänge

## Cursor effects

cursor-hint = Effekte für den aufgezeichneten Mauszeiger der ausgewählten Aufnahme-Clips.
cursor-select-recording = Wähle zuerst einen Aufnahme-Clip mit Mauszeigerdaten aus.
cursor-highlight = Hervorhebung
cursor-spotlight = Spotlight
cursor-magnify = Lupe
cursor-clicks = Klick-Ringe
cursor-smooth = Bewegung glätten
cursor-larger = Größerer Zeiger
cursor-hide = Zeiger ausblenden
cursor-show = Zeiger anzeigen
cursor-size = Zeigergröße
cursor-smoothing = Glättung
cursor-left-click = Linksklick
cursor-right-click = Rechtsklick
prop-cursor = Mauszeiger

## Zoom and pan

zoom-hint = Verschiebe oder skaliere den Rahmen, um festzulegen, was der ausgewählte Clip zeigt. Die Änderung wird ab dem Abspielkopf animiert.
zoom-select-clip = Wähle einen Clip auf der Zeitleiste aus, um hineinzuzoomen.
zoom-duration = Animation
zoom-fit = Einpassen
zoom-remove = Zoom und Schwenk entfernen
zoom-auto = Zoom auf Klicks
zoom-auto-hint = Zoomt dorthin, wo während der Aufnahme geklickt wurde, und danach wieder heraus. Ersetzt Zoom und Schwenk dieses Clips.
zoom-level = Zoomstufe
zoom-auto-apply = Zooms aus Klicks erzeugen
zoom-auto-none = Die Aufnahme enthält in diesem Clip keine Klicks.
zoom-auto-done = { $count ->
    [one] Ein Zoom erstellt.
   *[other] { $count } Zooms erstellt.
}

## Phase 8: fx

visual-fx-hint = Klicken Sie, um einen Effekt zu den ausgewählten Clips hinzuzufügen, oder ziehen Sie ihn auf einen Clip in der Zeitleiste.
visual-fx-select-clips = Wählen Sie zuerst einen oder mehrere Video-, Bild- oder Farbclips aus.
visual-fx-effects = Effekte
visual-fx-looks = Farblooks
visual-fx-chroma-key = Chroma-Key
visual-fx-chroma-key-hint = Entfernt einen Green- oder Bluescreen
visual-fx-color = Farbkorrektur
visual-fx-color-hint = Helligkeit, Kontrast, Sättigung, Farbtemperatur
visual-fx-lut = LUT-Filter
visual-fx-lut-hint = Color Grading aus einer .cube-Datei
visual-fx-mask = Maske
visual-fx-mask-hint = Zeigt nur einen Teil des Clips
visual-fx-corners = Abgerundete Ecken
visual-fx-corners-hint = Rundet die Ecken des Clips ab
visual-fx-border = Rahmen
visual-fx-border-hint = Eine Linie entlang des Clip-Rands
visual-fx-shadow = Schlagschatten
visual-fx-shadow-hint = Ein weicher Schatten hinter dem Clip
visual-fx-glow = Leuchten
visual-fx-glow-hint = Ein farbiger Schein um den Clip
visual-fx-device-frame = Geräterahmen
visual-fx-device-frame-hint = Zeigt den Clip auf einem Laptop, Smartphone oder im Browser
color-preset-vivid = Lebendig
color-preset-warm = Warm
color-preset-cool = Kühl
color-preset-mono = Schwarzweiß
color-preset-faded = Verblasst
color-preset-dramatic = Dramatisch
prop-visual-fx = Visuelle Effekte
visual-fx-add = Hinzufügen
visual-fx-none = Keine visuellen Effekte. Fügen Sie hier oder im Werkzeug „Visuelle Effekte“ einen hinzu.
visual-fx-remove = Effekt entfernen
visual-fx-reset = Auf Standardwerte zurücksetzen
fx-look = Look
fx-look-custom = Eigener
fx-brightness = Helligkeit
fx-contrast = Kontrast
fx-saturation = Sättigung
fx-temperature = Farbtemperatur
fx-gamma = Gamma
fx-lut-file = Datei
fx-lut-choose = Auswählen…
fx-lut-dialog = LUT-Datei auswählen
fx-lut-filter = Cube-LUT
fx-lut-info = 3D-LUT, { $size }×{ $size }×{ $size }
fx-lut-error-missing = Die LUT-Datei fehlt.
fx-lut-error-read = Die LUT-Datei kann nicht gelesen werden.
fx-lut-error-1d = 1D-LUTs werden nicht unterstützt. Wählen Sie eine 3D-LUT.
fx-lut-error-no-size = Keine 3D-LUT: LUT_3D_SIZE fehlt.
fx-lut-error-too-large = Die LUT hat { $size } Punkte pro Seite; unterstützt werden höchstens 65.
fx-lut-error-too-small = Die LUT-Größe { $size } ist zu klein.
fx-lut-error-syntax = Zeile { $line } der LUT-Datei kann nicht gelesen werden.
fx-lut-error-count = { $found ->
    [one] Die LUT hat einen Eintrag statt { $expected }.
   *[other] Die LUT hat { $found } Einträge statt { $expected }.
}
fx-lut-error-domain = DOMAIN_MIN der LUT liegt nicht unter DOMAIN_MAX.
fx-key-color = Keyfarbe
fx-key-green = Grün
fx-key-blue = Blau
fx-tolerance = Toleranz
fx-softness = Weichheit
fx-despill = Farbstich entfernen
fx-mask-shape = Form
fx-mask-position = Position
fx-invert = Umkehren
fx-offset = Versatz
fx-blur = Unschärfe
fx-radius = Radius
fx-intensity = Intensität
fx-device = Gerät
fx-device-laptop = Laptop
fx-device-monitor = Monitor
fx-device-phone = Smartphone
fx-device-tablet = Tablet
fx-device-browser = Browserfenster
fx-finish = Ausführung
fx-finish-dark = Dunkel
fx-finish-light = Hell

## Phase 8: scene

backgrounds-title = Hintergründe
backgrounds-hint = Klicken fügt einen Hintergrund am Abspielkopf ein, hinter allen anderen Clips.
background-gradient = Verlauf
background-radial = Radial
background-flow = Fließend
background-waves = Wellen
background-stripes = Streifen
background-bokeh = Bokeh
prop-background = Hintergrund
prop-pattern = Muster
prop-colors = Farben
prop-speed = Geschwindigkeit
prop-pattern-size = Mustergröße
prop-angle = Winkel
prop-project = Projekt
prop-canvas = Leinwand
prop-frame-rate = Bildrate
prop-canvas-color = Hintergrundfarbe
prop-watermark = Wasserzeichen
watermark-add = Wasserzeichen hinzufügen…
watermark-show = Anzeigen
watermark-image = Bild
watermark-choose = Auswählen…
watermark-position = Position
watermark-margin = Randabstand
watermark-missing = Die Bilddatei wurde nicht gefunden, daher wird kein Wasserzeichen angezeigt.
watermark-remove = Wasserzeichen entfernen
anchor-top-left = Oben links
anchor-top-right = Oben rechts
anchor-bottom-left = Unten links
anchor-bottom-right = Unten rechts
anchor-center = Mitte
dialog-filter-images = Bilder

## Phase 8: audio

audio-fx-hint = Klicken wendet den Effekt auf die ausgewählten Clips mit Ton an. Die Einstellungen stehen in den Eigenschaften.
audio-select-clips = Wähle zuerst einen oder mehrere Clips mit Ton aus.
audio-noise-removal = Rauschentfernung
audio-leveling = Pegelangleichung
audio-normalize = Normalisieren
audio-compressor = Kompressor
audio-limiter = Limiter
audio-fade-in = Einblenden
audio-fade-out = Ausblenden
audio-ducking = Unter Sprache absenken
audio-remove-effect = Effekt entfernen
audio-no-effects = Noch keine Audioeffekte. Füge sie im Bereich „Audioeffekte“ hinzu.
audio-amount = Stärke
audio-target = Zielwert
audio-peak = Spitzenpegel
audio-threshold = Schwellenwert
audio-ratio = Verhältnis
audio-knee = Knie
audio-attack = Ansprechzeit
audio-release = Abklingzeit
audio-makeup = Aufholverstärkung
audio-ceiling = Obergrenze
audio-equalizer = Stimm-EQ
audio-eq-high-pass = Trittschallfilter
audio-eq-high-pass-hint = Entfernt tiefes Rumpeln wie Griffgeräusche, Wind oder Verkehr unterhalb der Grenzfrequenz.
audio-eq-cutoff = Grenzfrequenz
audio-eq-low = Tiefen (200 Hz)
audio-eq-mid = Mitten
audio-eq-mid-frequency = Mittenfrequenz
audio-eq-high = Höhen (8 kHz)
audio-channels = Kanäle
audio-channels-hint = Welche Eingangskanäle der Clip links und rechts abspielt, etwa bei einem Mikrofon, das nur auf einem Kanal aufgenommen wurde.
audio-channels-stereo = Stereo
audio-channels-left = Links auf beide
audio-channels-right = Rechts auf beide
audio-channels-mono = Mono-Mischung
audio-measuring = Wird gemessen …
audio-measured = Gemessen { $value }, Verstärkung { $gain }
audio-unmeasurable = Zu leise oder zu kurz zum Messen.
audio-envelope-hint = Lautstärke: Ziehen ändert sie, ein Doppelklick fügt einen Punkt hinzu.
audio-remove-point = Lautstärkepunkt entfernen
timeline-track-volume = Spurlautstärke
timeline-ducking = Diese Spur absenken, solange andere Spuren Sprache abspielen (Rechtsklick für Einstellungen)
ducking-depth = Absenkung

## Phase 8: capture

recorder-camera = Kamera
recorder-webcam = Webcam
recorder-no-camera = Keine Kamera gefunden
recorder-webcam-resolution = Auflösung
recorder-webcam-default = Kamera-Standard
recorder-webcam-starting = Kamera wird gestartet…
recorder-webcam-error = Kamera nicht verfügbar: { $error }
recorder-webcam-failed = Die Webcam-Aufnahme wurde beendet: { $error }. Die Bildschirmaufnahme ist vollständig.
narration-hint = Spielt die Zeitleiste ab dem Abspielkopf ab und nimmt dabei dein Mikrofon auf. Die Sprachaufnahme landet dort, wo sie begann, auf einer freien Spur. Pausieren der Wiedergabe beendet sie.
narration-microphone = Mikrofon
narration-no-mic = Kein Mikrofon gefunden. Schließe eines an und aktualisiere dann die Liste.
narration-refresh = Geräte aktualisieren
narration-level = Eingangspegel
narration-mute = Zeitleiste während der Aufnahme stummschalten
narration-start = Sprachaufnahme starten
narration-stop = Sprachaufnahme beenden
narration-recording = Aufnahme { $time }
narration-failed = Die Sprachaufnahme ist fehlgeschlagen: { $error }
narration-empty = Es wurde nichts aufgenommen.

## Phase 8 fixes: capture

recorder-webcam-automatic = Automatisch (bis Full HD)
recorder-webcam-stopped-live = Die Webcam ist ausgefallen: { $error }. Die Bildschirmaufnahme läuft weiter.
webcam-error-not-found = Die Kamera wurde nicht gefunden
webcam-error-disconnected = Die Kamera wurde getrennt
webcam-error-no-picture = Die Kamera hat kein Bild geliefert
webcam-error-stopped = Die Kamera liefert keine Bilder mehr
webcam-error-unsupported = Die Kamera bietet kein Bildformat, das sich aufnehmen lässt
webcam-error-faulty = Die Kamera hat einen Fehler gemeldet
webcam-error-unavailable = Die Medienkomponenten des Systems, die Kameras brauchen, sind nicht installiert
webcam-error-encoder-stopped = Der Webcam-Encoder wurde unerwartet beendet
effect-files-missing = { $count ->
    [one] { $count } Effektdatei (eine Farb-Lookup-Tabelle oder das Wasserzeichen) fehlt, ihr Effekt entfällt daher.
   *[other] { $count } Effektdateien (Farb-Lookup-Tabellen oder das Wasserzeichen) fehlen, ihre Effekte entfallen daher.
}

## Phase 8 fixes: audio

prop-reset-hint = Setzt Position, Größe, Drehung, Deckkraft, Zuschnitt und Lautstärke zurück. Effekte, Blenden und Übergänge bleiben erhalten.

## Phase 8 fixes: scene

watermark-unreadable = Die Bilddatei kann nicht gelesen werden, daher wird kein Wasserzeichen angezeigt.

## Clip speed and freeze frames

action-freeze-frame = Standbild am Abspielkopf
action-speed-up = Schneller
action-slow-down = Langsamer
action-normal-speed = Normale Geschwindigkeit
action-hold-first-frame = Erstes Bild halten
action-hold-last-frame = Letztes Bild halten
key-ctrl = Strg
speed-normal = Normal
speed-custom = Eigene…
speed-fit = Anpassen auf
speed-fit-hint = Ändert die Geschwindigkeit, sodass der Clip so lange dauert. Der Medienbereich bleibt gleich.
speed-plays = Spielt { $media } des Mediums in { $length }
speed-linked = Verknüpfte Clips auf anderen Spuren ändern sich mit.
speed-extreme-hint = Sprache ist bei dieser Geschwindigkeit schwer zu verstehen.
speed-silence-audio = Ton stummschalten
speed-badge-hint = Geschwindigkeit { $speed } · zum Ändern klicken
speed-drag = { $speed } · { $length }
speed-of-range = Geschwindigkeit des Bereichs
speed-range-faster = { $factor }× schneller
speed-range-slower = { $factor }× langsamer
audio-keep-pitch = Tonhöhe beibehalten
audio-keep-pitch-hint = Stimmen behalten ihre natürliche Tonhöhe, wenn der Clip schneller oder langsamer läuft. Aus: Die Tonhöhe folgt der Geschwindigkeit.
audio-pitch = Tonhöhe
audio-pitch-hint = Verschiebt die Tonhöhe in Halbtönen, ohne die Geschwindigkeit zu ändern
audio-semitones = { $value } HT
timeline-edge-hint = Ziehen zum Trimmen. { $key }+Ziehen ändert die Geschwindigkeit.
timeline-extend-hint = Weiterziehen, um das Bild zu halten
timeline-media-end = Ende des Mediums
timeline-still-edge-hint = Ziehen ändert, wie lange das Bild steht. Spätere Clips rücken mit.
timeline-freeze = Standbild
prop-freeze = Standbild
prop-freeze-frame = Zeigt das Medium bei { $time }
freeze-no-video = Unter dem Abspielkopf ist kein Video für ein Standbild.
edit-error-speed = Clips können mit 0,1× bis 10× ihrer normalen Geschwindigkeit laufen.

## Freeze region

visual-fx-freeze = Eingefrorener Bereich
visual-fx-freeze-hint = Hält einen Teil des Bildes still, z. B. um Benachrichtigungen zu verbergen
fx-freeze-frame = Eingefrorenes Bild
fx-freeze-use-playhead = Bild am Abspielkopf verwenden
fx-freeze-edit = Auf der Leinwand bearbeiten
fx-freeze-edit-hint = Bereich oder Griffe auf der Leinwand ziehen; Umschalt behält die Proportionen bei, Esc beendet die Bearbeitung
fx-freeze-video-only = Ein eingefrorener Bereich braucht einen Videoclip.

# Keystroke and sketch annotations
keystroke-category = Tasten
keystroke-hint = Bearbeitbare Text-Callouts aus dem Tastenprotokoll der ausgewählten Aufnahme erzeugen.
keystroke-window = Tasten zusammenfassen innerhalb
keystroke-duration = Anzeigedauer
keystroke-generate = Tasten-Callouts erzeugen
keystroke-select-recording = Einen Aufnahmeclip mit Eingabeprotokoll auswählen.
keystroke-read-error = Das Eingabeprotokoll der Aufnahme konnte nicht gelesen werden.
keystroke-empty = Im ausgewählten Clipabschnitt wurden keine Tasten aufgezeichnet.
keystroke-track = Tasten
sketch-category = Skizzen
sketch-circle = Skizzenkreis
sketch-arrow = Skizzenpfeil
sketch-line = Skizzenlinie
sketch-animate = Zeichnen animieren
sketch-duration = Zeichendauer

# Captions
cap-add = Untertitel hinzufügen
cap-import = Untertitel importieren…
cap-files = Untertiteldateien
cap-export-srt = SRT exportieren…
cap-export-vtt = WebVTT exportieren…
cap-import-error = Untertitel konnten nicht importiert werden
cap-export-error = Untertitel konnten nicht exportiert werden
cap-sample = Dein Untertitel
cap-timeline-hint = Doppelklick auf die Untertitelspur fügt einen Eintrag hinzu. Einträge oder ihre Kanten zum Verschieben oder Kürzen ziehen.
cap-empty = Untertitel hinzufügen oder eine SRT- oder WebVTT-Datei importieren.
cap-text = Untertiteltext
cap-start = Anfang (Sekunden)
cap-end = Ende (Sekunden)
cap-font = Schriftart
cap-size = Schriftgröße
cap-margin = Unterer Rand
cap-bold = Fett
cap-italic = Kursiv
cap-align-left = Linksbündig
cap-align-center = Zentriert
cap-align-right = Rechtsbündig
cap-color = Textfarbe
cap-background = Hintergrund
cap-delete = Untertitel löschen
cap-lane = Untertitelspur
cap-cue = Untertitel

# Behaviors, motion paths and corner pinning
behavior-hint = Voreinstellung auf den ausgewählten Clip anwenden oder auf die Leinwand ziehen.
behavior-select = Einen visuellen Clip oder eine Annotation auswählen.
behavior-fade = Blenden
behavior-pop = Aufspringen
behavior-slide = Gleiten
behavior-typewriter = Schreibmaschine
behavior-pulse = Pulsieren
behavior-shake = Schütteln
behavior-entry = Eintritt
behavior-during = Verlauf
behavior-exit = Austritt
behavior-start = Beginn (s)
behavior-duration = Dauer (s)
behavior-amount = Stärke
behavior-cycles = Wiederholungen
behavior-remove = Verhalten entfernen
behavior-easing = Verlauf des Verhaltens
behavior-linear = Linear
behavior-ease-in = Beschleunigen
behavior-ease-out = Abbremsen
behavior-ease-in-out = Beschleunigen und abbremsen
behavior-hold = Halten
path-title = Bewegungspfad
path-draw = Bewegungspfad zeichnen
path-edit = Pfadpunkte bearbeiten
path-done = Leinwandbearbeitung beenden
path-draw-hint = Ziehen, um eine Kurve zu zeichnen. Punkte zum Formen ziehen; Doppelklick fügt einen Punkt hinzu.
path-easing = Pfadverlauf
path-duration = Pfaddauer (s)
path-remove = Bewegungspfad entfernen
path-remove-point = Punkt entfernen
path-point = Pfadpunkt
path-x = X
path-y = Y
corner-title = Eckpunkt-Verzerrung
corner-edit = Perspektivecken bearbeiten
corner-keyframe = Eckpunkt-Keyframes hinzufügen
corner-remove-keyframe = Eckpunkt-Keyframes entfernen
corner-remove = Eckpunkt-Verzerrung entfernen
corner-top-left = Oben links
corner-top-right = Oben rechts
corner-bottom-right = Unten rechts
corner-bottom-left = Unten links
corner-invalid = Die Ecken müssen ein konvexes Viereck bilden. Dieses Bild verwendet das ursprüngliche Rechteck.
corner-handle = Perspektivgriff

# Nested timeline groups
group-selection = Clips gruppieren
group-open = Gruppe öffnen
group-ungroup = Gruppierung aufheben
group-default-name = Gruppe
group-main-timeline = Hauptzeitleiste
group-name = Gruppenname
group-close-tab = Tab { $name } schließen
group-local-time = Lokale Zeit { $time }
group-export-root = Exportiert wird das gesamte Projekt. Wähle einen Bereich in der Hauptzeitleiste, um einen Teil zu exportieren.
group-unsupported = Dieser Vorgang würde Bild oder Ton verändern. Gruppiere verknüpfte Clips und Matte-Quellen zusammen. Gruppeneffekte, Zeitänderungen oder überlagerte Ebenen können das Auflösen verhindern.
group-tab = Zeitleisten-Tab: { $name }
group-depth-limit = Diese Gruppe hat die maximale Verschachtelungstiefe erreicht.
library-name = Name des Bibliothekselements
library-search = Bibliothek durchsuchen
library-save-selection = Auswahl speichern
library-save-effects = Effektvorgabe speichern
library-saving = Dateien werden kopiert…
library-cancel = Speichern abbrechen
library-cancelled = Das Speichern in der Bibliothek wurde abgebrochen.
library-saved = Element in der Bibliothek gespeichert.
library-refresh = Bibliothek aktualisieren
library-composition = Komposition
library-effects = Effektvorgabe
library-insert = Am Abspielkopf einfügen
library-apply = Auf ausgewählte Clips anwenden
library-rename = Element umbenennen
library-remove = Aus Bibliothek entfernen
library-remove-hint = Verwendete Dateien bleiben erhalten, damit bestehende Projekte weiter funktionieren.
library-empty = Speichere ausgewählte Clips oder eine Effektvorgabe zur Wiederverwendung in anderen Projekten. Ziehe ein Element auf die Zeitleiste oder Leinwand, um es einzufügen.
library-unavailable = Der Anwendungsdatenordner ist nicht verfügbar.
library-invalid-entries = Einige Bibliothekselemente konnten nicht gelesen werden. Ihre Dateien bleiben erhalten.
library-error-name = Gib einen Namen mit 1–120 Zeichen ohne Steuerzeichen ein.
library-error-duplicate = Ein Element mit diesem Namen existiert bereits. Wähle einen anderen Namen.
library-error-invalid = Dieses Bibliothekselement ist beschädigt oder enthält ungültige Dateiverweise.
library-error-newer = Dieses Bibliothekselement benötigt eine neuere Programmversion.
library-error-missing = Eine benötigte Datei fehlt. Stelle die Medien wieder her oder speichere das Element erneut.
library-error-selection = Wähle Clips zusammen mit ihren verknüpften Clips und Matte-Quellen. Effektvorgaben benötigen einen Clip ohne Spur-Matte.
library-error-io = Die Bibliotheksdateien konnten nicht gelesen oder geschrieben werden. Prüfe Speicherplatz und Ordnerzugriff.

# Project annotation themes
project-theme-title = Projektstil
project-theme-description = Farben und Schrift auf alle Annotationen anwenden, auch in Gruppen. Neue Annotationen verwenden diesen Stil ebenfalls.
project-theme-count = { $count } Annotationen im Projekt
project-theme-presets = Paletten
project-theme-preset-studio = Studio
project-theme-preset-paper = Papier
project-theme-preset-ember = Glut
project-theme-fill = Füllfarbe
project-theme-text = Textfarbe
project-theme-stroke = Linien- und Konturfarbe
project-theme-shadow = Schattenfarbe
project-theme-font = Schriftfamilie
project-theme-installed-fonts = Installierte Schriften
project-theme-choose-font = Schrift auswählen
project-theme-font-hint = Schriften werden nicht mitgeliefert. Fehlende Schriften werden durch die Standardschrift des Renderers ersetzt.
project-theme-invalid-font = Eine Schriftfamilie mit 1–256 Zeichen ohne Steuerzeichen eingeben.
project-theme-apply = Stil anwenden
project-theme-stop = Stil nicht mehr verwenden
project-theme-stop-hint = Bestehende Annotationen behalten ihren Stil. Neue Annotationen verwenden den Stil ihrer Vorlage.
project-theme-cancel = Abbrechen
project-theme-applied = Stil auf { $count } Annotationen angewendet.
project-theme-sample = Ihre Geschichte, klar erzählt
project-theme-preview = Vorschau des Annotationsstils

# Project templates and portable archives.
library-save-template = Projektvorlage speichern
library-template = Projektvorlage
library-new-from-template = Neues Projekt aus Vorlage
package-pack = Projekt packen…
package-unpack = Projektpaket öffnen…
package-filter = Projektpaket
package-destination = Übergeordneten Ordner für das entpackte Projekt wählen
package-packing = Projekt wird gepackt
package-unpacking = Projekt wird entpackt
package-progress-hint = Die vollständige Kopie wird nach Abschluss bereitgestellt.
package-saved = Projektpaket gespeichert.
package-cancelled = Projektpaket-Vorgang abgebrochen.
package-error = Das Projektpaket konnte nicht verarbeitet werden. Dateien, Zielordner, freien Speicherplatz und Archivformat prüfen. Vorhandene Dateien werden nicht überschrieben.
package-missing = Eine benötigte Datei fehlt: { $path }. Vor dem Packen neu verknüpfen.
package-exists = Das Ziel existiert bereits: { $path }. Eine neue Datei oder einen neuen Ordner wählen.

# Batch project export
batch-title = Stapelexport
batch-hint = Exportiert gespeicherte Projektdateien ohne ungespeicherte Änderungen im Editor. Fehlende Dateien stoppen das betroffene Projekt. Vorhandene Ausgabedateien werden nicht ersetzt.
batch-project-filter = Projektdateien
batch-add = Projekte hinzufügen…
batch-folder = Ausgabeordner…
batch-up = Nach oben
batch-down = Nach unten
batch-remove = Entfernen
batch-start = Warteschlange starten
batch-cancel = Warteschlange abbrechen
batch-close = Schließen
batch-edit = Warteschlange bearbeiten
batch-output-name = Name der Ausgabedatei
batch-pending = Wartet
batch-running = Wird exportiert
batch-completed = Fertig
batch-failed = Fehlgeschlagen
batch-cancelled = Abgebrochen
batch-eta = Verbleibend: { $time }
batch-count = { $done } von { $total } Projekten bearbeitet
batch-summary = { $done } von { $total } Projekten exportiert
batch-missing-file = Fehlende Datei: { $path }
batch-output-exists = Die Ausgabedatei existiert bereits: { $path }
batch-output-duplicate = Zwei Aufträge verwenden dieselbe Ausgabedatei: { $path }
batch-output-invalid = Die Dateiendung muss zum Format passen: { $path }
batch-project-error = Projekt kann nicht geöffnet werden: { $error }
batch-error-detail = Exportfehler: { $error }
batch-worker-ended = Der Export wurde unerwartet beendet.
batch-short-side = { $size } Pixel an der kürzeren Seite

# Post-recording layout.
quick-layout-title = Aufnahme-Layout
quick-layout-description = Probiere ein Layout vor dem Bearbeiten aus. Die Aufnahme bleibt bis zum Anwenden unverändert.
quick-layout-aspect = Seitenverhältnis
quick-layout-current = Beibehalten
quick-layout-landscape = Querformat 16:9
quick-layout-portrait = Hochformat 9:16
quick-layout-square = Quadrat 1:1
quick-layout-background = Hintergrundfarbe
quick-layout-padding = Rand um den Bildschirm
quick-layout-frame = Bildschirmrahmen
quick-layout-frame-none = Ohne Rahmen
quick-layout-frame-border = Umrandung
quick-layout-frame-soft = Weicher Rahmen
quick-layout-camera = Kamera
quick-layout-camera-rectangle = Rechteck
quick-layout-camera-circle = Kreis
quick-layout-camera-hidden = Ausgeblendet
quick-layout-camera-size = Kameragröße
quick-layout-camera-position = Kameraposition
quick-layout-top-left = Oben links
quick-layout-top-right = Oben rechts
quick-layout-bottom-left = Unten links
quick-layout-bottom-right = Unten rechts
quick-layout-apply = Layout anwenden
quick-layout-skip = Aufnahme-Layout beibehalten
quick-layout-preview = Vorschau des Aufnahme-Layouts
quick-layout-error = Das Layout konnte nicht angewendet werden. Prüfe, ob die Aufnahme-Clips verfügbar und entsperrt sind.
quick-layout-source-stale = Die Vorschauquelle oder der Zeitpunkt wurde geändert. Aktualisieren Sie die Layout-Vorschau, bevor Sie sie anwenden.

# Keyboard shortcut preferences
shortcut-title = Tastenkürzel
shortcut-help = Wähle Ändern und drücke eine Tastenkombination. Esc bricht ab. Aufnahme-Kürzel gelten während der Aufnahme systemweit; Änderungen gelten ab der nächsten Aufnahme.
shortcut-search = Befehl suchen
shortcut-unassigned = Nicht zugewiesen
shortcut-change = Ändern
shortcut-clear = Entfernen
shortcut-reset = Zurücksetzen
shortcut-change-action = Tastenkürzel für { $action } ändern
shortcut-clear-action = Tastenkürzel für { $action } entfernen
shortcut-reset-action = Tastenkürzel für { $action } zurücksetzen
shortcut-reset-all = Alle Tastenkürzel zurücksetzen
shortcut-back = Zurück zu Einstellungen
shortcut-capturing = Drücke eine Kombination für { $action } (Esc zum Abbrechen).
shortcut-conflict = Diese Kombination ist { $action } zugewiesen. Entferne zuerst diese Zuweisung.
shortcut-invalid = Diese Taste kann nicht zugewiesen werden. Esc ohne Zusatztasten ist zum Schließen von Werkzeugen reserviert.
shortcut-global-unsupported = Aufnahme-Kürzel unterstützen Buchstaben, Ziffern, Funktions- und Navigationstasten. Wähle eine andere Taste.
shortcut-recorder-pause = Aufnahme: Pause oder Fortsetzen
shortcut-recorder-stop = Aufnahme: Beenden
shortcut-recording-hint = Pause oder Fortsetzen: { $pause } · Beenden: { $stop } · Marker: { $marker }. Änderbar unter Einstellungen → Tastenkürzel.
shortcut-recorder-marker = Aufnahme: Marker setzen
recorder-marker-add = Aufnahmemarker setzen
recorder-marker-paused = Aufnahme fortsetzen, um einen Marker zu setzen.
recorder-marker-count = Marker: { $count }
recorder-marker-label = Marker { $number }
recorder-marker-not-saved = Marker nicht gespeichert
recorder-marker-failed = Der Aufnahmemarker konnte nicht gespeichert werden: { $error }
recorder-marker-recovery-failed = Aufnahmemarker konnten nicht wiederhergestellt werden: { $error }
# Track names of a placed recording; they must fit into the track header.
recording-part-screen = Bildschirm
recording-part-microphone = Mikrofon
recording-part-system-audio = Systemaudio
recording-part-camera = Kamera
recording-part-audio = Audio
recording-length-unknown = Die Länge von { $files } konnte nicht gelesen werden, daher wurde die Aufnahme mit einer angenommenen Länge eingefügt. Ziehen Sie ihr Ende dorthin, wo sie tatsächlich endet.
recording-length-unknown-part = Die Länge von { $files } konnte nicht gelesen werden, daher wurden die Teile dieser Datei so lang wie der Rest der Aufnahme eingefügt. Endet die Datei früher, sperren Sie die Spuren der anderen Teile und ziehen Sie das Ende ihrer Teile dorthin, wo sie tatsächlich endet.

# Searchable editor commands.
palette-named-command = { $category }: { $name }
palette-numbered-preset = { $name } { $index }
palette-open-tool = Werkzeug öffnen
palette-unavailable = Dieser Befehl benötigt eine passende Auswahl oder ein verfügbares Gerät.

# Context commands in the command palette
palette-detach-audio = Audio ausgewählter Clips trennen
palette-replace-media = Ausgewähltes Medium ersetzen oder neu verknüpfen…
palette-project-properties = Projekteigenschaften anzeigen
palette-track-matte = Spur-Matte wählen…
palette-media-matte = Medien-Matte wählen…
palette-matte-alpha = Matte: Alpha
palette-matte-alpha-inverted = Matte: Invertiertes Alpha
palette-matte-luma = Matte: Luminanz
palette-matte-luma-inverted = Matte: Invertierte Luminanz
palette-clear-matte = Matte entfernen
library-enter-name = Gib in der Bibliothek einen Namen ein und speichere dann das Element.

## Project format
project-format-title = Projektformat
clip-link = Clips verknüpfen
clip-unlink = Clips trennen
project-format-description = Leinwand und Bildrate für das gesamte Projekt festlegen. Gruppen mit eigener Leinwand behalten ihre Abmessungen.
project-format-use-monitor = Bildschirmauflösung übernehmen
project-format-monitor-hint = Übernimmt die Auflösung in physischen Pixeln des Bildschirms mit diesem Editorfenster: { $width } × { $height }.
project-format-monitor-unavailable = Die Auflösung des Bildschirms mit diesem Editorfenster ist nicht verfügbar.
project-format-preset = Leinwandvorlage
project-format-custom = Eigene Abmessungen
project-format-width = Leinwandbreite
project-format-height = Leinwandhöhe
project-format-frame-rate = Bildrate
project-format-rate-numerator = FPS-Zähler
project-format-rate-denominator = FPS-Nenner
project-format-timing-hint = Positionen und Dauer der Clips bleiben gleich. Die Bildrate bestimmt Vorschau, Einzelbildschritte und die Standardbildrate beim Export.
project-format-apply = Projektformat anwenden
project-format-cancel = Abbrechen
project-format-invalid-canvas = Pro Seite sind 2–8192 Pixel erlaubt, insgesamt bis zu 33,5 Millionen Pixel.
project-format-invalid-rate = Erlaubt sind 1–240 fps mit Zähler und Nenner zwischen 1 und 1.000.000.
project-format-landscape-720 = Querformat 16:9 · 1280 × 720
project-format-landscape-1080 = Querformat 16:9 · 1920 × 1080
project-format-landscape-2160 = Querformat 16:9 · 4K · 3840 × 2160
project-format-portrait-720 = Hochformat 9:16 · 720 × 1280
project-format-portrait-1080 = Hochformat 9:16 · 1080 × 1920
project-format-portrait-2160 = Hochformat 9:16 · 2160 × 3840
project-format-square-720 = Quadrat 1:1 · 720 × 720
project-format-square-1080 = Quadrat 1:1 · 1080 × 1080
project-format-square-2160 = Quadrat 1:1 · 2160 × 2160
project-format-classic-720 = Klassisch 4:3 · 960 × 720
project-format-classic-1080 = Klassisch 4:3 · 1440 × 1080
project-format-classic-2160 = Klassisch 4:3 · 2880 × 2160
project-format-landscape-1440 = Querformat 16:9 · 2560 × 1440
project-format-wide-1200 = Breitformat 16:10 · 1920 × 1200
project-format-wide-1600 = Breitformat 16:10 · 2560 × 1600
project-format-ultrawide-1080 = Ultrabreit · 2560 × 1080
project-format-ultrawide-1440 = Ultrabreit · 3440 × 1440
project-format-ultrawide-1600 = Ultrabreit · 3840 × 1600
project-format-superwide-1440 = Super-Ultrabreit 32:9 · 5120 × 1440
project-format-ultrawide-2160 = Ultrabreit · 5120 × 2160


action-duplicate = Clips duplizieren

media-search = Medien suchen
media-filter = Medien filtern
media-sort = Medien sortieren
media-filter-all = Alle Medien
media-filter-video = Video
media-filter-audio = Audio
media-filter-images = Bilder
media-filter-used = Verwendet
media-filter-unused = Unverwendet
media-sort-imported = Importreihenfolge
media-sort-name = Name
media-sort-duration = Dauer
media-sort-kind = Medientyp
media-reverse = Umgekehrte Reihenfolge
media-remove-unused = Unverwendete Medien entfernen
media-remove-unused-hint = Entfernt ungenutzte Einträge aus diesem Projekt. Die Quelldateien bleiben erhalten. Rückgängig stellt die Einträge wieder her.
media-no-results = Keine Medien passen zur Suche und zum Filter.

# Advanced export
export-flac = FLAC-Audio
export-custom = Benutzerdefiniert
export-preset = Voreinstellung
export-preset-project = Projektgröße
export-preset-1080 = 1080p · MP4 H.264
export-preset-4k = 4K · MP4 H.264
export-preset-720 = 720p · MP4 H.264
export-preset-vertical = Hochformat 9:16
export-preset-web = Web · MP4-Schnellstart
export-preset-archive = Archiv · ProRes HQ
export-container = Container
export-video-codec = Videocodec
export-audio-codec = Audiocodec
export-codec-none = Keine
export-width = Breite (Pixel)
export-height = Höhe (Pixel)
export-fps-numerator = Bildrate: Zähler
export-fps-denominator = Bildrate: Nenner
export-fit = Leinwandanpassung
export-fit-contain = Gesamte Leinwand einpassen
export-fit-cover = Füllen und beschneiden
export-fit-stretch = Auf Größe strecken
export-fast-start = Web-Schnellstart
export-marking = KI-Inhalte kennzeichnen
export-marking-found = Dieser Export enthält KI-generierte Inhalte ({ $reasons }); die Datei gibt das in ihren Metadaten an.
export-marking-off = Ohne Kennzeichnung gibt die Datei nicht an, dass sie KI-generierte Inhalte enthält. Sonst ändert sich am Export nichts.
export-marking-impossible = Dieses Format kann die Kennzeichnung nicht aufnehmen: Die Datei gibt nicht an, dass sie KI-generierte Inhalte enthält ({ $reasons }).
export-marking-comment-only = Dieses Format nimmt die Kennzeichnung nur als Kommentar auf, nicht als eigene Felder.
export-frame-unmarked = KI-generierte Inhalte ({ $reasons }): Eine PNG-Datei kann die Kennzeichnung nicht aufnehmen.
export-rate-mode = Bitratensteuerung
export-rate-auto = Qualitätsvorgabe
export-rate-quality = Konstante Qualität (CRF/CQ)
export-rate-cbr = Konstante Bitrate (CBR)
export-rate-vbr = Variable Bitrate (VBR)
export-quality-value = Qualitätswert
export-bitrate = Bitrate (Bit/s)
export-max-bitrate = Maximale Bitrate (Bit/s)
export-buffer-size = Bitratenpuffer (Bit)
export-audio-bitrate = Audiobitrate (Bit/s)
export-two-pass = Zwei Durchläufe
export-invalid-dimensions = Gerade Abmessungen von 2 bis 16384 Pixeln verwenden.
export-invalid-fps = Eine Bildrate von 1 bis 240 wählen.
export-invalid-range = Einen nicht leeren Exportbereich wählen.
export-gif-too-long = Dieses GIF ist zu lang oder zu groß, um es im Arbeitsspeicher zu kodieren. Den Bereich kürzen, die Bildrate senken oder die Ausgabegröße verringern.
export-invalid-codecs = Der Container unterstützt die gewählten Codecs nicht. Eine andere Kombination wählen.
export-invalid-rate = Die gewählte Bitrate oder der Qualitätswert wird nicht unterstützt.
export-invalid-passes = Zwei Durchläufe benötigen Software-H.264, HEVC oder VP9 mit VBR. Hardware-Kodierung ausschalten.
export-invalid-captions = Weiche Untertitel benötigen MP4/MOV oder MKV; ASS benötigt MKV.
export-invalid-fast-start = Web-Schnellstart benötigt MP4 oder MOV.
export-protected-path = Eine neue Ausgabedatei wählen. Projekt- und Quelldateien sind geschützt.
export-output-exists = Die Ausgabe existiert bereits. Einen neuen Dateinamen wählen.
export-invalid-path = Einen gültigen Ausgabepfad wählen.
export-output-access = Auf den Ausgabeort kann nicht zugegriffen werden.
export-container-mp4 = MP4
export-container-mkv = MKV
export-container-mov = MOV
export-container-webm = WebM
export-container-avi = AVI
export-container-gif = GIF
export-container-wav = WAV
export-container-mp3 = MP3
export-container-flac = FLAC
export-container-ogg = Ogg
export-video-h264 = H.264
export-video-hevc = HEVC
export-video-av1 = AV1
export-video-vp9 = VP9
export-video-prores = ProRes
export-video-dnxhr = DNxHR
export-audio-aac = AAC
export-audio-opus = Opus
export-audio-mp3 = MP3
export-audio-flac = FLAC
export-audio-pcm = PCM

# Track display settings
track-settings-title = Spureinstellungen
track-settings-hint = Benenne diese Spur um oder ändere ihre Höhe in der Zeitleiste. Clips und ihre Zeiten bleiben unverändert.
track-settings-name = Spurname
track-settings-default-name = Automatischer Spurname
track-settings-height = Höhe (Punkte)
track-settings-reset-height = Standardhöhe
track-settings-apply = Spureinstellungen anwenden
sequence-title = Bildsequenz importieren
sequence-description = Erstellt eine verlustfrei kodierte 8-Bit-Videokopie mit Transparenz. Originalbilder bleiben unverändert. Die Kopie benötigt zusätzlichen Speicherplatz; spätere Bildänderungen werden nicht übernommen.
sequence-choose-first = Erstes Bild auswählen…
sequence-image-files = Bilddateien
sequence-summary = { $count } Bilder · { $first } bis { $last }
sequence-name = Medienname
sequence-rate = Bildrate der Sequenz
sequence-rate-num = Zähler der Bildrate
sequence-rate-den = Nenner der Bildrate
sequence-storage = Speicherort der Videokopie
sequence-choose-folder = Ordner auswählen…
sequence-scanning = Nummerierte Bilder werden geprüft…
sequence-progress = Videokopie erstellen: { $done } / { $total }
sequence-import = Video erstellen und importieren
sequence-cancel = Abbrechen
sequence-complete = Bildsequenz importiert. Füge sie aus Medien zur Zeitleiste hinzu.
sequence-error-numbered = Wähle ein Bild mit einer Bildnummer im Dateinamen.
sequence-error-duplicate = Die Bildnummer { $number } kommt mehrfach vor. Entferne das Duplikat aus diesem Ordner.
sequence-error-gap = Die Bildnummer { $number } fehlt. Verwende eine lückenlose Sequenz.
sequence-error-count = Wähle eine Sequenz mit 1 bis 100.000 Bildern.
sequence-error-rate = Gib eine gültige Bildrate zwischen 1 und 240 fps ein.
sequence-error-image = { $file } muss genau ein Bild und kein Audio enthalten.
sequence-error-size = { $file } hat andere Abmessungen. Alle Bilder müssen gleich groß sein; es wurde nichts importiert.
sequence-error-io = Die Sequenz konnte nicht gelesen oder die Videokopie nicht gespeichert werden. Prüfe Dateien, Zielordner und freien Speicherplatz.
sequence-cancelled = Import der Bildsequenz abgebrochen.

marker-add-clip = Clip-Marke hinzufügen
marker-manage = Marken verwalten
marker-edit-title = Marken bearbeiten
marker-clip-list = Clip-Marken
marker-untitled = Unbenannte Marke
marker-label = Markenname
marker-source-time = Quellzeit
marker-seconds-suffix = { " s" }
marker-timeline-time = Zeitleistenzeit
marker-clock-hint = Clip-Marken folgen ihrem Quellbild. Zeitleistenmarken verwenden die Zeit der aktuellen Zeitleiste. Verschachtelte Marken werden als Kapitel exportiert.
marker-scope-clip = Clip-Marke
marker-scope-timeline = Zeitleistenmarke
marker-empty = Keine sichtbaren Marken. Eine Marke am Abspielkopf hinzufügen.
marker-frozen-hint = Eine Marke auf einem eingefrorenen Bild erscheint einmal am Anfang des Standbilds.

canvas-safe-areas = Sicherheitsbereiche (5% / 10%)
canvas-snap-guides = An Leinwand und Clips einrasten (Alt umgeht)
canvas-crop-reset = Zuschnitt zurücksetzen
canvas-crop-hint = Eine Kante oder Ecke ziehen, um das Bild zuzuschneiden.
canvas-crop-annotation = Anmerkungen haben Größenregler. Zum Zuschneiden ein Bild oder eine Gruppe wählen.
canvas-crop-select = Zum Zuschneiden ein sichtbares Bild oder eine Gruppe auf einer entsperrten Spur wählen.
canvas-crop-top-left = Zuschnitt oben links
canvas-crop-top = Zuschnitt oben
canvas-crop-top-right = Zuschnitt oben rechts
canvas-crop-right = Zuschnitt rechts
canvas-crop-bottom-right = Zuschnitt unten rechts
canvas-crop-bottom = Zuschnitt unten
canvas-crop-bottom-left = Zuschnitt unten links
canvas-crop-left = Zuschnitt links

action-fullscreen-preview = Vollbildvorschau
fullscreen-preview-title = Vorschau · { $name }
fullscreen-preview-exit = Vorschau verlassen (Esc)
fullscreen-preview-seek = Vorschauposition
crop-keyframes-previous = Vorheriger Zuschnitt-Keyframe
crop-keyframes-toggle = Zuschnitt-Keyframe umschalten
crop-keyframes-next = Nächster Zuschnitt-Keyframe
crop-keyframes-add = Zuschnitt-Keyframe hinzufügen
crop-keyframes-remove = Zuschnitt-Keyframe entfernen
crop-keyframes-easing = Zuschnitt-Interpolation

transition-iris = Iris
transition-blur = Unschärfeblende
transition-cube = Würfel
transition-page-flip = Umblättern
transition-easing = Übergangskurve
transition-easing-default = Klassisch weich
transition-seconds = { " " }s
cursor-click-style = Klickdarstellung
cursor-click-style-rings = Ringe
cursor-click-target = Klickziel
cursor-click-sound = Klickton
cursor-click-sound-off = Klickton ausschalten
cursor-click-sound-volume = Klicklautstärke

# Interrupted recording recovery
recording-recovery-title = Aufnahmen wiederherstellen
recording-recovery-dismiss = Nicht wiederherstellen
recording-recovery-dismiss-all = Alle ablehnen
recording-recovery-dismiss-hint = Abgelehnte Aufnahmen werden nicht erneut angeboten. Ihre Originaldateien bleiben erhalten.
recording-recovery-dismiss-error = Ablehnung konnte nicht gespeichert werden: { $error }
recording-recovery-dismissing = Ablehnung wird gespeichert…
recording-recovery-explanation = Diese Aufnahmen wurden unterbrochen oder noch nicht in einem Editorprojekt gespeichert. Die Wiederherstellung behält die Originaldateien.
recording-recovery-interrupted = Unterbrochene Aufnahme
recording-recovery-ready = Bereit zum Öffnen im Editor
recording-recovery-unavailable = Sitzung kann nicht gelesen werden: { $error }
recording-recovery-recover = Wiederherstellen und öffnen
recording-recovery-later = Später
recording-recovery-cancel = Abbrechen
recording-recovery-discovering = Unterbrochene Aufnahmen werden gesucht…
recording-recovery-working = Aufnahme wird wiederhergestellt…
recording-recovery-cancelling = Abbruch läuft; Aufnahmedateien bleiben erhalten…
recording-recovery-error = Wiederherstellung fehlgeschlagen: { $error }
recording-recovery-worker-error = Der Wiederherstellungsprozess wurde unerwartet beendet.
recording-recovery-sidecar-truncated = Das Eingabeprotokoll endete vorzeitig. Vollständige Cursor-, Tasten- und Markereinträge wurden wiederhergestellt.
recording-recovery-sidecar-missing = Das Eingabeprotokoll fehlt. Die wiederhergestellte Aufnahme enthält keine aufgezeichneten Cursor- oder Eingabeereignisse.
recording-recovery-sidecar-invalid = Das Eingabeprotokoll konnte nicht gelesen werden. Das Originalprotokoll bleibt erhalten.
recording-recovery-media-interrupted = Am Ende wurden beschädigte Mediendaten gefunden. Vollständige frühere Datenpakete wurden wiederhergestellt.
recording-handoff-not-placed = Die Aufnahme konnte nicht eingefügt werden. Ihre Dateien bleiben erhalten; beim nächsten Start wird die Wiederherstellung angeboten.
recording-handoff-checkpoint-failed = Die Aufnahme ist verfügbar, aber ihre automatische Übergabe an das Projekt konnte nicht abgeschlossen werden. Speichere das Projekt. { $error }
recording-audio-dropped = Der Audioeingang war überlastet: { $count } Sample-Frames wurden durch Stille ersetzt. Bitte prüfe die Aufnahme.
recording-managed-failed = Die Aufnahme wurde mit einem Fehler beendet. Die Originaldateien bleiben zur Wiederherstellung erhalten. { $error }
recording-discard-failed = Die Aufnahme konnte nicht vollständig verworfen werden. Verbleibende Dateien bleiben zur Wiederherstellung erhalten. { $error }
recording-recovery-action = Aufnahmen wiederherstellen…

# Recording region selection
recorder-region-action = Aufnahmebereich wählen…
recorder-region-selection = Auswahl auf dem Bildschirm
recorder-region-select = Bereich auf dem Bildschirm wählen
recorder-region-title = Aufnahmebereich wählen
recorder-region-hint = Ziehe an einer Ecke oder Kante, um die Größe zu ändern. Ziehe im Bereich, um ihn zu verschieben. Mit gedrückter Umschalttaste ziehst du überall einen neuen Bereich auf. Esc bricht ab.
recorder-region-surface = Aufnahmebereich
recorder-region-values = X: { $x } · Y: { $y } · { $width } × { $height } Pixel
recorder-region-use = Diesen Bereich verwenden
recorder-region-positioning = Bildschirm wird vorbereitet…
recorder-region-display-changed = Die Bildschirmanordnung hat sich geändert. Brich ab und wähle den Bildschirm erneut.
recorder-region-error = Der Aufnahmebereich konnte nicht ausgewählt werden: { $error }

recorder-region-invalid = Wähle einen Bereich innerhalb dieses Bildschirms mit gerader Breite und Höhe von mindestens 2 Pixeln.
recorder-region-invalid-display = Auf diesem Bildschirm kann kein Bereich ausgewählt werden. Brich ab und wähle einen anderen Bildschirm.
recorder-region-invalid-scale = Die Bildschirmskalierung konnte nicht gelesen werden. Brich ab und wähle den Bildschirm erneut.
recorder-region-missing-display = Dieser Bildschirm ist nicht mehr verfügbar oder lässt sich nicht eindeutig zuordnen. Brich ab und wähle den Bildschirm erneut.

# Independent composition camera.
camera-title = Kompositionskamera
camera-clip-zoom = Clip-Zoom
camera-open = Kompositionskamera öffnen
camera-enable = Kompositionskamera aktivieren
camera-remove = Kompositionskamera entfernen
camera-reset = Kamerabildausschnitt zurücksetzen
camera-hint = Wähle den Bildausschnitt dieser Zeitleiste unabhängig von ihren Clips. Keyframes animieren ihn; ziehe den Übersichtsrahmen zum Schwenken oder seine Ecke zum Zoomen. Feste Spuren behalten ihre Ebenenreihenfolge.
camera-overview = Kamerabildausschnitt
camera-center-x = Kameramitte X
camera-center-y = Kameramitte Y
camera-zoom = Kamerazoom
camera-percent-suffix = { " %" }
camera-add-key = Kamera-Keyframe hinzufügen
camera-remove-key = Kamera-Keyframe entfernen
camera-previous-key = Vorheriger Kamera-Keyframe
camera-next-key = Nächster Kamera-Keyframe
camera-easing = Kamera-Interpolation
camera-tracks = Spuren, die dieser Kamera folgen
camera-track-follow = { $name }: Kamera folgen
camera-follow = Kompositionskamera folgen
camera-selected-track-follow = Ausgewählte Spur der Kamera folgen lassen
camera-selected-track-fixed = Ausgewählte Spur auf dem Bildschirm fixieren
camera-captions-follow = Untertitel folgen der Kamera
camera-captions-follow-hint = Gilt für die Vorschau und eingebrannte Untertitel. Weiche Untertitel werden vom Videoplayer positioniert.
camera-captions-fixed = Untertitel auf dem Bildschirm fixieren
camera-error-mixed-tracks = Diese Spuren folgen der Kamera unterschiedlich. Gib ihnen vor dem Gruppieren dieselbe Kameraeinstellung oder speichere die Auswahl in der Bibliothek.
camera-error-caption-ownership = Gruppieren würde ändern, welche Kamera die Untertitel bewegt. Lass die Untertitel außerhalb dieser Gruppe oder ändere ihre Kameraeinstellung.
camera-error-active-child = Diese Gruppe hat eine eigene bewegte Kamera. Entferne diese Kamera, bevor du die Gruppe auflöst.
camera-error-precision = Diese Änderung würde das Limit der Kameraanimation überschreiten. Vereinfache zuerst die Kameraanimation.
camera-error-view = Der Kamerabildausschnitt muss bei 100–2000 % Zoom innerhalb der Leinwand bleiben.
camera-error-keys = Kamera-Keyframes brauchen unterschiedliche, aufsteigende Zeiten ab null.
camera-error-time = Die Kameraanimation kann nicht außerhalb des unterstützten Zeitbereichs der Zeitleiste verschoben werden.

# Additional command palette operations.
palette-motion-point-remove = Bewegungspfadpunkt { $index } entfernen
palette-open-category = Annotationskategorie öffnen: { $name }
palette-remove-favorite = Favorit { $index } entfernen: { $name }
palette-insert-favorite = Favorit { $index } einfügen: { $name }
palette-marker-edit = Ausgewählten Marker bearbeiten
palette-marker-close = Marker-Editor schließen
palette-language = Sprache: { $name }
palette-clear-selection = Clip- und Bereichsauswahl aufheben
palette-recent-project = Zuletzt verwendetes Projekt öffnen: { $name }
palette-group-parent = Übergeordnete Zeitleiste öffnen
palette-group-close-current = Aktuellen Gruppen-Tab schließen
palette-property-position = Position
palette-property-key-add = Keyframe für { $property } hinzufügen
palette-property-key-remove = Keyframe für { $property } entfernen
palette-property-axis-key = { $command } ({ $axis })
palette-visual-reset = { $effect } zurücksetzen
palette-visual-remove = { $effect } entfernen
palette-visual-choose-lut = LUT-Datei auswählen…
palette-visual-edit-freeze = Standbildbereich auf der Leinwand bearbeiten
palette-visual-finish-freeze = Bearbeitung des Standbildbereichs beenden
palette-visual-normal = Normale Abdeckung
palette-audio-remove = { $effect } entfernen
palette-audio-reset-pitch = Tonhöhe zurücksetzen
palette-audio-allow-pitch = Tonhöhe mit der Geschwindigkeit ändern
palette-audio-channels = Audiokanäle: { $mode }
palette-behavior-remove = Verhalten entfernen: { $kind } · { $phase } · { $index }
palette-watermark-choose = Wasserzeichenbild auswählen…
palette-watermark-hide = Wasserzeichen ausblenden
palette-watermark-show = Wasserzeichen einblenden
palette-track-ducking-settings = Ducking-Einstellungen der Spur
palette-cursor-apply-preset = Cursor-Voreinstellung anwenden: { $name }
palette-cursor-remove-highlight = Cursor-Hervorhebung deaktivieren
palette-cursor-remove-spotlight = Cursor-Scheinwerfer deaktivieren
palette-cursor-remove-magnify = Cursor-Lupe deaktivieren
palette-cursor-remove-clicks = Klickeffekte deaktivieren
recorder-palette-title = Aufnahmebefehle
palette-transition-start = Übergang am Anfang: { $name }
palette-transition-end = Übergang am Ende: { $name }
palette-transition-remove-start = Übergang am Anfang entfernen
palette-transition-remove-end = Übergang am Ende entfernen
palette-transition-start-title = Übergang am Anfang
palette-clip-zoom-fit = Clip in die Leinwand einpassen
palette-group-target = { $name } · Tab { $index }
palette-transition-end-title = Übergang am Ende
recorder-palette-local-hint = Die Suche gilt für diese Aufnahme. Escape schließt die Befehlsliste.
narration-not-placed = Die Sprachaufnahme konnte nicht in ihrer ursprünglichen Zeitleiste eingefügt werden. Sie bleibt als Medium verfügbar und kann an der gewünschten Stelle eingefügt werden. Datei: { $path }

# Recording finalization
recorder-finishing = Aufnahme wird fertiggestellt…
recorder-discarding = Aufnahme wird verworfen…
recorder-finalizer-start-failed = Die Fertigstellung konnte nicht gestartet werden. Die Aufnahmedateien bleiben geschützt. { $error }
recorder-finalizer-retry = Fertigstellung erneut versuchen
recorder-finalizer-worker-failed = Die Fertigstellung wurde unerwartet beendet. Prüfe die Aufnahmewiederherstellung auf verbliebene Dateien.

recorder-window-missing = Das ausgewählte Fenster ist nicht mehr verfügbar. Wähle ein anderes Fenster.
recorder-window-minimized = Das ausgewählte Fenster ist minimiert. Stelle es wieder her und versuche es erneut.

# Recording startup
recorder-starting = Aufnahme wird gestartet…
recorder-start-canceling = Aufnahmestart wird abgebrochen…
recorder-start-retry = Erneut versuchen
recorder-start-background-failed = Der Vorgang konnte nicht fortgesetzt werden. Versuche es erneut. { $error }
recorder-start-worker-failed = Der Aufnahmestart wurde unerwartet beendet. Prüfe die Aufnahmewiederherstellung auf verbliebene Dateien.

# Native input logging startup diagnostics.
recorder-hook-mouse-failed = Die Aufzeichnung der Mausaktionen konnte nicht gestartet werden (Windows-Fehler { $code }).
recorder-hook-keyboard-failed = Die Aufzeichnung der Tastenanschläge konnte nicht gestartet werden (Windows-Fehler { $code }).
recorder-hook-worker-stopped = Die Eingabeaufzeichnung wurde beendet, bevor sie bereit war.

export-worker-failed = Der Export wurde unerwartet beendet. Bitte erneut versuchen.

# Caption animation
cap-animation = Animation
cap-animation-none = Keine
cap-animation-fade = Ein-/Ausblenden
cap-fade-durations-edit = Ein- und Ausblenddauer festlegen…
cap-fade-duration-entry = Einblenden (ms)
cap-fade-duration-exit = Ausblenden (ms)
cap-fade-durations-apply = Ein-/Ausblenden anwenden
cap-fade-durations-cancel = Abbrechen
cap-fade-durations-custom = Diese Ein-/Ausblendung wurde bearbeitet. Beim Anwenden wird sie durch die neuen Ein- und Ausblenddauern ersetzt.
cap-animation-static-output = Die Animation erscheint in der Vorschau und im Video mit eingebrannten Untertiteln, aber nicht in Untertiteldateien oder weichen Untertiteln.

# Source-audio quiet-section review
silence-title = Leise Abschnitte
silence-source-hint = Analysiert das Quellaudio vor Effekten; andere Spuren werden nicht berücksichtigt. Wähle ein Ergebnis zur Prüfung auf der Zeitleiste.
silence-threshold = Schwelle (dBFS)
silence-minimum = Mindestdauer (ms)
silence-padding = An jedem Ende behalten (ms)
silence-analyze = Quellaudio analysieren
silence-cancel = Analyse abbrechen
silence-retry = Erneut analysieren
silence-pending = Quellaudio wird analysiert…
silence-selection = Wähle einen Clip mit Mono- oder Stereo-Audio. Standbilder werden nicht unterstützt.
silence-cancelled = Analyse abgebrochen.
silence-failed = Die Audioanalyse konnte nicht abgeschlossen werden. Versuche es erneut oder wähle eine andere Quelle.
silence-limit = Die Analysegrenze wurde erreicht. Verwende eine kürzere Quelle.
silence-layout = Diese Quelle ist nicht durchgehend Mono oder Stereo. Wähle eine andere Quelle.
silence-stale = Auswahl, Quelle oder Einstellungen wurden geändert. Analysiere erneut.
silence-empty = In diesem Clip entsprechen keine leisen Abschnitte diesen Einstellungen.
silence-quantized = Die Zeitstempel der Aufnahme können die Genauigkeit dieser Vorschläge begrenzen.
silence-select-range = { $start } – { $end } auswählen

# Stereo spectrum visualizer
annotation-audio-spectrum = Stereo-Spektrum
audio-spectrum-source = Stereo-Audio der angezeigten Komposition. Tiefe Frequenzen links, hohe Frequenzen rechts.

# Quiet-result review navigation
silence-previous = Vorheriger stiller Abschnitt
silence-next = Nächster stiller Abschnitt
silence-position = Ergebnis { $current } von { $total }
silence-count = Ergebnisse: { $total }

# Editable drawings made during recording.
recorder-drawing-tools = Zeichenwerkzeuge
recorder-draw-pointer = Maus
recorder-draw-width = Strichstärke
recorder-draw-block = Pixelgröße
recorder-draw-undo = Letzte Zeichnung rückgängig
recorder-draw-clear = Alle ausblenden
recorder-draw-hint = Ziehen zum Zeichnen. Esc/Rechtsklick: Maus. Später in der Aufnahmegruppe bearbeitbar; das Original bleibt unverpixelt.
recorder-draw-paused = Aufnahme fortsetzen, um zu zeichnen.
recorder-draw-failed = Die Zeichnung konnte nicht angezeigt oder gespeichert werden. Details beim Darüberfahren.
recorder-draw-red = Rot
recorder-draw-yellow = Gelb
recorder-draw-green = Grün
recorder-draw-blue = Blau
recorder-draw-white = Weiß
recording-part-drawings = Live-Zeichnungen
recorder-metadata-recovery-failed = Aufnahmemarker oder Zeichnungen konnten nicht wiederhergestellt werden: { $error }

# Reviewed quiet-range editing
silence-cut-title = Geprüfter Schnitt
silence-cut-start = Anfang (Sekunden)
silence-cut-end = Ende (Sekunden)
silence-cut-apply = Geprüften Schnitt anwenden
silence-cut-scope = Entfernt diesen Bereich aus allen entsperrten Spuren der angezeigten Komposition und schließt die Lücke. Andere Spuren wurden nicht analysiert; gesperrte Clips bleiben an ihrer Position.
silence-batch-title = Vorgemerkte Schnitte
silence-batch-mark = Bereich vormerken
silence-batch-update = Vormerkung aktualisieren
silence-batch-mark-command = Geprüften Bereich vormerken oder aktualisieren
silence-batch-remove = Vormerkung entfernen
silence-batch-clear = Alle Vormerkungen löschen
silence-batch-apply = Vorgemerkte Schnitte anwenden
silence-batch-included = Vorgemerkt
silence-batch-count = Vorgemerkte Schnitte: { $count }
silence-batch-included-range = Vorgemerkter Bereich: { $start } – { $end }
silence-batch-empty = Mindestens einen geprüften Bereich vormerken.
silence-batch-limit = Die vorgemerkten Schnitte überschreiten die Verarbeitungsgrenze. Weniger Bereiche vormerken oder die Zeitleiste vereinfachen.
silence-batch-overlap = Vorgemerkte Bereiche dürfen sich nicht überschneiden.
silence-batch-scope = Nur die ausgewählte Quelle wurde analysiert. Diese Schnitte entfernen Zeit aus allen entsperrten Spuren dieser Komposition. Andere Spuren oder Effekte können hörbar sein.
silence-cut-stale = Analysiere die Quelle und wähle vor dem Schnitt einen aktuellen Vorschlag.
silence-cut-range = Wähle einen nicht leeren Bereich innerhalb eines aktuellen Vorschlags.
silence-cut-locked = Der analysierte Clip oder seine übergeordnete Gruppe ist gesperrt.
silence-cut-fragment = Passe die Grenzen an, sodass kein verbleibendes Clipstück kürzer als 1 ms ist.

# Runtime preview proxies
proxy-title = Vorschau-Proxy
proxy-generate = Vorschau-Proxy erstellen (720p)
proxy-use = Vorschau-Proxy verwenden
proxy-original = Originalvideo verwenden
proxy-cancel = Proxy-Erstellung abbrechen
proxy-remove = Vorschau-Proxy entfernen
proxy-hint = Video mit geringerer Auflösung zum Bearbeiten. Audio und Exporte verwenden die Originale.
proxy-none = Kein Vorschau-Proxy
proxy-working = Vorschau-Proxy wird erstellt…
proxy-ready = Vorschau-Proxy ist bereit
proxy-active = Vorschau-Proxy wird verwendet
proxy-error = Vorschau-Proxy nicht verfügbar: { $error }
proxy-cache-required = Aktiviere den Mediencache in den Einstellungen, um Vorschau-Proxys zu erstellen.
proxy-cancelling = Proxy-Erstellung wird abgebrochen…
proxy-frames = Verarbeitete Bilder: { $frames }
proxy-partial = Für einige Videostreams wird das Original verwendet: { $count }
proxy-error-budget = Nicht genug Cache-Speicher für diesen Proxy. Erhöhen Sie das Cache-Limit oder entfernen Sie andere Proxys.
proxy-error-busy = Ein anderer Proxy-Auftrag wird noch beendet.
proxy-error-stale = Die Medienquelle wurde geändert. Erstellen Sie den Proxy erneut.
proxy-error-cancelled = Die Proxy-Erstellung wurde abgebrochen.
proxy-error-worker = Die Proxy-Verarbeitung ist fehlgeschlagen. Versuchen Sie es erneut.

# Offline HTML5 export and player
export-delivery = Ausgabeart
export-delivery-file = Video- oder Audiodatei
export-delivery-html = HTML5-Paket (ZIP)
export-html-profile = MP4 · H.264 · AAC (optional)
export-html-toc = Inhaltsverzeichnis einschließen
export-html-packaging = HTML5-Export wird verpackt…
export-html-publishing = HTML5-Paket wird fertiggestellt…
export-html-invalid-profile = HTML5-Pakete benötigen MP4 mit H.264-Video und optionalem AAC-Audio. Untertitel können deaktiviert, eingebrannt oder zuschaltbar sein; ASS wird nicht unterstützt.
export-html-metadata-limit = Der Projekttitel, die Kapitelmetadaten oder die Untertiteltexte sind zu groß für ein HTML5-Paket.
export-html-file-limit = Das gerenderte Video ist zu groß für ein HTML5-Paket.
export-html-zip-required = Wähle einen Dateinamen mit .zip für das HTML5-Paket.
html-player-video = Video
html-player-contents = Inhaltsverzeichnis
html-player-chapter = Kapitel { $number }
html-player-usage = Entpacke die ZIP-Datei und öffne anschließend index.html in einem Browser.
html-player-unsupported = Dieser Browser kann das exportierte Video nicht abspielen.

# Explicit switchable browser captions in HTML5 delivery.
html-player-captions = Untertitel
html-player-captions-unsupported = Dieser Browser kann keine zuschaltbaren Untertitel anzeigen.
export-html-caption-hint = Browser-Untertitel lassen sich ein- und ausschalten. Schrift, Position und Gestaltung können von der Leinwand abweichen. Zum Erhalten von Gestaltung und Animation die Untertitel ins Bild einbrennen.
export-html-caption-time = Eine Untertitelzeit lässt sich in einem HTML5-Paket nicht sicher darstellen.
export-html-captions-soft = Zuschaltbare Browser-Untertitel

# Timeline editing relationships
timeline-linked-clip = Verknüpfter Clip
timeline-linked-partner = Verknüpfter Partnerclip
timeline-linked-locked = Gesperrter verknüpfter Clip
timeline-linked-scope = Die Umrandung zeigt Bearbeitungsverknüpfungen, nicht alle betroffenen Clips. Beim Verschieben oder Löschen können verknüpfte Clips einbezogen werden; Eigenschaften ändern den ausgewählten Clip. Für Bereichsbearbeitungen und magnetische Spuren gelten eigene Regeln.
timeline-linked-locked-hint = Dieser verknüpfte Clip ist gesperrt. Einige Bearbeitungen verknüpfter Clips sind nicht verfügbar.
timeline-clip-name = Clip auf der Zeitleiste: { $name }
recorder-draw-pen = Filzstift
recorder-draw-too-long = Dieser Strich ist zu lang. Lass die Maustaste los und beginne einen neuen Strich.

# Transform motion blur (editor-applied motion only).
visual-fx-motion-blur = Transformationsunschärfe
visual-fx-motion-blur-hint = Animierte Position, Skalierung und Drehung weichzeichnen.
fx-motion-exposure = Belichtungszeit (ms)
fx-motion-blur-scope = Verwendet das Bild am Abspielkopf. Bewegungen im Video bleiben unverändert; andere Effekte und übergeordnete Kameras behalten ihre aktuelle Darstellung.

# Spectrum display geometry
audio-spectrum-bands = Spektrum-Bänder
audio-spectrum-bands-hint = Bänder pro Kanal. Jeder Balken zeigt den höchsten Pegel in seinem Frequenzbereich.
palette-spectrum-bands = Spektrum: { $count } Bänder pro Kanal

# Spectrum styles (radial, line)
audio-spectrum-style = Spektrum-Stil
audio-spectrum-style-hint = Alle Stile zeigen dieselben Bänder derselben Audioquelle; nur die Darstellung ändert sich.
audio-spectrum-style-bars = Balken
audio-spectrum-style-radial = Radial
audio-spectrum-style-line = Linie
audio-spectrum-inner-radius = Innenradius
audio-spectrum-inner-radius-none = Keiner
audio-spectrum-inner-radius-value = { $percent } %
audio-spectrum-line-fill = Fläche unter der Linie füllen
audio-spectrum-radial-source = Stereo-Audio der angezeigten Komposition. Linker Kanal auf der linken Hälfte, rechter Kanal auf der rechten Hälfte, tiefe Frequenzen oben.
palette-spectrum-style = Spektrum-Stil: { $style }
palette-spectrum-inner-radius = Radiales Spektrum: Innenradius { $percent } %
annotation-audio-spectrum-radial = Radiales Spektrum
annotation-audio-spectrum-line = Linienspektrum

# Explicit preview representation sizes
proxy-generate-360 = Vorschau-Proxy erstellen (360p)
proxy-generate-1080 = Vorschau-Proxy erstellen (1080p)
proxy-profile-current = Aktuelles Profil: { $height }p

# Explicit preview proxy batch selection and progress.
proxy-batch-open = Proxy-Stapel erstellen…
proxy-batch-cancel = Proxy-Stapel abbrechen
proxy-batch-title = Vorschau-Proxys erstellen
proxy-batch-alias-hint = Einträge mit derselben Quelle teilen sich einen Vorschau-Proxy.
proxy-batch-include = { $name } einbeziehen
proxy-batch-include-path = { $name } einbeziehen — { $path }
proxy-batch-include-id = { $name } einbeziehen — { $path } — #{ $id }
proxy-batch-empty = Keine analysierten Videos verfügbar.
proxy-batch-source-changed = Quelle geändert
proxy-batch-limit = Wähle höchstens { $count } Medieneinträge aus.
proxy-batch-count = Ausgewählte Einträge: { $items } · Quellen: { $sources }
proxy-batch-stale-hint = Wähle geänderte Einträge erst ab und dann erneut aus.
proxy-batch-start = Proxy-Stapel starten
proxy-batch-start-changed = Auswahl oder Cache geändert. Prüfe den Stapel vor dem Start.
proxy-batch-draft-changed = Dokument oder Cache geändert. Öffne einen neuen Proxy-Stapel.
proxy-batch-show = Proxy-Stapel anzeigen
proxy-batch-progress = Vorschau-Proxy-Stapel
proxy-batch-waiting = Wartet
proxy-batch-working = Spur { $stream } · Verarbeitete Frames: { $frames }
proxy-batch-ready = Bereit · Videospuren: { $count }
proxy-batch-partial = Teilweise · Proxy-Spuren: { $ready } · Originalspuren: { $original }
proxy-batch-skipped = Übersprungen · Quelle geändert
proxy-batch-not-started = Nicht gestartet · Stapel gestoppt
proxy-batch-running = Proxy-Stapel wird verarbeitet.
proxy-batch-finished = Proxy-Stapel abgeschlossen.
proxy-batch-dismiss = Stapelbericht verwerfen
proxy-batch-hide = Proxy-Stapel ausblenden

# Reviewed offline caption generation
cap-generate = Untertitel erzeugen
cap-generate-title = Automatische Untertitel
cap-generate-setup = Vorhandene small-q8- und Silero-VAD-Modelldateien auswählen oder das unterstützte Modellpaar unten ausdrücklich herunterladen.

# Explicit optional model setup; opening the window never starts a download.
cap-model-download-open = Unterstützte Modelle herunterladen…
cap-model-download-title = Optionale Modelleinrichtung
cap-model-download-review = Zwei festgelegte Dateien, etwa 253,1 MiB, von den unten genannten Herausgebern. Ihre Modellkarten nennen die MIT-Lizenz. Herunterladen startet die Übertragung; die Erkennung bleibt lokal. Modelle sind nicht mitgeliefert.
cap-model-download-file = { $name } · { $bytes } Bytes
cap-model-download-hash = SHA-256: { $hash }
cap-model-download-destination-note = Wähle einen lokalen übergeordneten Ordner. Darin wird caption-models-small-q8 neu angelegt; vorhandene Dateien oder Ordner werden nie ersetzt.
cap-model-download-choose = Zielordner auswählen…
cap-model-download-destination = Ziel: { $path }
cap-model-download-windows = Der Modelldownload benötigt derzeit Windows. Vorhandene Modelldateien können weiterhin ausgewählt werden.
cap-model-download-start = Herunterladen und für diese Sitzung auswählen
cap-model-download-cancel = Download abbrechen
cap-model-download-close = Modelleinrichtung schließen
cap-model-download-progress = { $done } / { $total } Bytes empfangen
cap-model-download-cancelling = Wird abgebrochen… Ein neuer Download wartet, bis die aktuelle Verbindung und der Hintergrundauftrag beendet sind.
cap-model-download-cancelled = Download abgebrochen. Es wurden keine Modelle ausgewählt.
cap-model-download-saved = Modelle geprüft und gespeichert, aber nicht ausgewählt: Die Einrichtung wurde geschlossen oder abgebrochen, oder die Modellauswahl hat sich geändert. Die gespeicherten Dateien können oben ausgewählt werden.
cap-model-download-selected = Modelle geprüft und für diese Sitzung ausgewählt. Die Erkennung beginnt erst mit Erkennung starten.
cap-model-download-failed = Modelldownload fehlgeschlagen. Vorhandene Dateien und die aktuelle Modellauswahl wurden beibehalten.
cap-model-download-network-error = Die Antwort oder Weiterleitung des Herausgebers wurde abgelehnt. Nur die unterstützten HTTPS-Quellen sind zulässig.
cap-model-download-timeout = Das Zeitlimit für die Modellübertragung wurde erreicht. Ein neuer Download kann gestartet werden.
cap-model-download-folder-error = Wähle einen verfügbaren lokalen Festplattenordner ohne Verknüpfungen oder umgeleitete übergeordnete Ordner.
cap-model-download-stage-error = Der temporäre Downloadordner wurde unerwartet verändert. Unbekannte Dateien wurden beibehalten.
cap-model-download-collision = Das Ziel ist bereits vorhanden. Wähle einen anderen übergeordneten Ordner oder vorhandene Modelldateien.
cap-model-download-integrity-error = Die empfangene Datei stimmt nicht mit der unterstützten Größe oder SHA-256-Prüfsumme überein. Es wurde kein Modellpaar veröffentlicht.
bgr-model-title = Modell für Hintergrundentfernung
bgr-model-review = Die Hintergrundentfernung nutzt das Modell Robust Video Matting (MobileNetV3): eine festgelegte Datei von etwa 14,3 MiB vom Herausgeber auf GitHub, lizenziert unter GPL-3.0. Es läuft lokal; nichts wird hochgeladen. Das Modell ist nicht mitgeliefert: Lade es hier herunter oder wähle eine vorhandene Kopie.
bgr-model-license = Lizenz (GPL-3.0)
bgr-model-file = { $name } · { $bytes } Bytes
bgr-model-hash = SHA-256: { $hash }
bgr-model-none = Noch kein Modell eingerichtet.
bgr-model-checking = { $path } wird geprüft…
bgr-model-ready = Bereit: { $path }
bgr-model-invalid = Die eingerichtete Modelldatei ist nicht mehr nutzbar ({ $reason }): { $path }
bgr-model-forget = Diese Datei nicht mehr verwenden
bgr-model-select-existing = Vorhandene Modelldatei auswählen…
bgr-model-destination-note = Oder herunterladen: Wähle einen lokalen übergeordneten Ordner. Darin wird background-removal-rvm-mobilenetv3 neu angelegt; vorhandene Dateien oder Ordner werden nie ersetzt.
bgr-model-choose-folder = Zielordner auswählen…
bgr-model-destination = Ziel: { $path }
bgr-model-windows = Der Modelldownload benötigt derzeit Windows. Eine vorhandene Modelldatei kann weiterhin ausgewählt werden.
bgr-model-start = Herunterladen und verwenden
bgr-model-cancel = Download abbrechen
bgr-model-progress = { $done } / { $total } Bytes empfangen
bgr-model-cancelling = Wird abgebrochen… Ein neuer Download wartet, bis die aktuelle Verbindung beendet ist.
bgr-model-cancelled = Download abgebrochen. Die Modelleinstellung wurde nicht geändert.
bgr-model-saved = Das Modell wurde geprüft und gespeichert, aber nicht eingerichtet, weil der Download abgebrochen oder die Einrichtung geschlossen wurde: { $path }
bgr-model-selected = Modell geprüft und eingerichtet: { $path }
bgr-model-select-failed = Diese Datei ist nicht das unterstützte Modell: { $reason }
bgr-model-missing = die Datei existiert nicht oder ist keine normale Datei
bgr-model-wrong-size = die Datei hat { $bytes } Bytes statt { $expected }
bgr-model-wrong-content = ihr Inhalt stimmt nicht mit der SHA-256-Prüfsumme des unterstützten Modells überein
bgr-model-unreadable = die Datei kann nicht gelesen werden: { $error }
bgr-model-network-error = Die Antwort oder Weiterleitung des Herausgebers wurde abgelehnt. Nur die unterstützten HTTPS-Quellen sind zulässig.
bgr-model-timeout = Das Zeitlimit für die Modellübertragung wurde erreicht. Ein neuer Download kann gestartet werden.
bgr-model-folder-error = Wähle einen verfügbaren lokalen Festplattenordner ohne Verknüpfungen oder umgeleitete übergeordnete Ordner.
bgr-model-stage-error = Der temporäre Downloadordner wurde unerwartet verändert. Unbekannte Dateien wurden beibehalten.
bgr-model-collision = Das Ziel ist bereits vorhanden. Wähle einen anderen übergeordneten Ordner oder eine vorhandene Modelldatei.
bgr-model-integrity-error = Die empfangene Datei stimmt nicht mit der unterstützten Größe oder SHA-256-Prüfsumme überein. Es wurde nichts gespeichert.
bgr-model-failed = Modelldownload fehlgeschlagen. Vorhandene Dateien und die Modelleinstellung wurden beibehalten.
visual-fx-background-removal = Hintergrund entfernen
visual-fx-background-removal-hint = Behält die Personen und entfernt, was dahinter ist – ohne Greenscreen.
fx-bgr-mask = Maske
fx-bgr-edge = Kante
fx-bgr-status-no-model = Für die Hintergrundentfernung ist kein Modell eingerichtet.
fx-bgr-status-no-cache = Die Hintergrundentfernung braucht den Diskcache. Lege unter Einstellungen > Leistung ein Diskcache-Limit fest.
fx-bgr-status-unavailable = Das Video des Clips ist noch nicht bereit.
fx-bgr-status-waiting = Die Maske wird gleich berechnet.
fx-bgr-status-running = Maske wird berechnet…
fx-bgr-status-ready = Maske bereit.
fx-bgr-status-failed = Die Maske konnte nicht berechnet werden: { $reason }
fx-bgr-cancel = Maskenberechnung abbrechen
fx-bgr-retry = Maske erneut berechnen
fx-bgr-failure-budget = Das Diskcache-Limit ist für diese Maske zu klein.
fx-bgr-failure-cancelled = Abgebrochen.
fx-bgr-failure-busy = Medium oder Cache haben sich zwischenzeitlich geändert; versuche es erneut.
fx-bgr-failure-worker = Die Analyse wurde unerwartet beendet.
bgr-preview-analysing = Hintergrundentfernung: Masken werden berechnet ({ $percent } %). Bis dahin zeigt der Clip seinen Hintergrund.
bgr-preview-missing = Hintergrundentfernung: Eine Maske fehlt, daher zeigt der Clip seinen Hintergrund.
cap-generate-choose-model = Sprachmodell auswählen…
cap-generate-choose-vad = VAD-Modell auswählen…
cap-generate-model = Sprachmodell
cap-generate-vad = VAD-Modell
cap-generate-not-configured = Nicht ausgewählt
cap-generate-source-limit = Wähle einen entsperrten Clip mit gebundener Mono- oder Stereo-Audiospur. Die vollständige Quelle darf bis zu 10 Minuten lang sein; der gewählte Quellausschnitt muss innerhalb der Grenze des gewählten Modellprofils liegen.
cap-generate-complete-limit = Die vollständig dekodierte Quelle überschreitet 10 Minuten.
cap-generate-request-limit = Der ausgewählte Audioabschnitt überschreitet 60 Sekunden.
cap-generate-audio-stream = Audiospur (Dateiindex)
cap-generate-language = Erkennungssprache
cap-generate-en = Englisch
cap-generate-de = Deutsch
cap-generate-cancel = Erzeugung abbrechen
cap-generate-apply = Geprüfte Untertitel übernehmen
cap-generate-review = Untertitel prüfen
cap-generate-include = Untertitel einbeziehen
cap-generate-edit-text = Entwurfstext des Untertitels
cap-generate-empty = Es wurden keine Sprachuntertitel zurückgegeben.
cap-generate-preparing = Originalaudio wird vorbereitet…
cap-generate-starting = Sprachmodelle werden geladen…
cap-generate-recognizing = Sprache wird erkannt…
cap-generate-cancelling = Abbruch; auf das Ende der Spracherkennung wird gewartet…
cap-generate-cancelled = Erzeugung abgebrochen.
cap-generate-stale = Quelle oder Bearbeitungskontext geändert. Einen neuen Entwurf erzeugen.
cap-generate-failed = Untertitel konnten nicht erzeugt werden.
cap-generate-applied = Geprüfte Untertitel hinzugefügt. Vorhandene Untertitel bleiben erhalten.
cap-generate-invalid-cues = Jeder einbezogene Untertitel muss innerhalb des ausgewählten Clips liegen, mindestens 1 ms dauern und Text enthalten. Grenze: 4096 Untertitel, 64 KiB je Untertitel und 1 MiB Text insgesamt.

cap-generate-start = Erkennung starten
cap-generate-original-source = Analysiert die Originalquelle vor Lautstärke, Stummschaltung und Audioeffekten.
cap-generate-runtime-missing = Das geprüfte Spracherkennungsprogramm fehlt. Das vollständige Anwendungspaket verwenden.
cap-generate-model-mismatch = Die ausgewählten Dateien entsprechen nicht den unterstützten small-q8- und Silero-VAD-Modellen.

# Explicit clip-bound audio stream selection.
prop-audio-stream = Audiospur
prop-audio-stream-option = Spur { $index } · Kanäle: { $channels } · { $rate } Hz
prop-audio-stream-missing = Spur { $index } nicht verfügbar
prop-audio-stream-help = Ändert Wiedergabe, Export und künftige Untertitelgenerierung. Vorhandene Untertitel bleiben unverändert.
prop-audio-stream-unsupported = Nur Mono- oder Stereospuren mit gültiger Abtastrate können ausgewählt werden.
prop-audio-stream-unavailable = Die Spurauswahl ist für diese Quelle oder den gesperrten Clip nicht verfügbar.
prop-audio-stream-stale = Die Quelle hat sich geändert. Öffne das Audiospurmenü erneut.

## Reviewed audio alignment
align-audio = Audio ausrichten
align-audio-help = Wähle zwei Clips mit normaler Geschwindigkeit, Mono- oder Stereo-Audio und jeweils 3–60 Sekunden ausgewähltem Quellbereich. Jede vollständige Quelle darf höchstens 600 Sekunden lang sein. Bestätige vor der Analyse die Audiospuren.
align-audio-batch-help = Wähle eine Referenz und bis zu { $max } zu verschiebende Clips. Verwende Mono- oder Stereoclips mit normaler Geschwindigkeit und je 3–60 ausgewählten Sekunden aus höchstens 600 Sekunden langen Quellen. Bestätige die angezeigten Audiospuren. Alle gewählten Ziele müssen gültig sein; andernfalls wird keines angewendet.
align-audio-audition-target = Vorschauabschnitt { $index }: { $name }
align-audio-batch-audition-help = Wähle den Vorschauabschnitt eines Ziels und vergleiche dann die vollständige ursprüngliche oder ausgerichtete Mischung. Die Wahl eines anderen Ziels stoppt die laufende Vorschau.
align-audio-reference = Referenz
align-audio-target = Zu verschiebender Clip
align-audio-confirm-streams = Ich bestätige die angezeigten Audiospuren und Dateiindizes
align-audio-analyze = Analysieren
align-audio-cancel = Abbrechen
align-audio-original = Original anhören
align-audio-aligned = Ausrichtung anhören
align-audio-stop = Vorschau stoppen
align-audio-apply = Ausrichtung anwenden
align-audio-idle = Wähle Referenz und Ziel und bestätige ihre Audiospuren.
align-audio-analyzing = Original-Audio wird analysiert…
align-audio-cancelling = Analyse und Audiovorschau werden beendet…
align-audio-cancelled = Abgebrochen. Neue Arbeit wartet, bis der laufende Vorgang beendet ist.
align-audio-stale = Quelle oder Editorzustand geändert. Bitte erneut analysieren.
align-audio-failed = Der Vorgang konnte nicht abgeschlossen werden.
align-audio-ready = Ausrichtung zur Prüfung bereit.
align-audio-applied = Ausrichtung angewendet.
align-audio-offset = Vorgeschlagene Verschiebung
align-audio-similarity = Ähnlichkeit
align-audio-margin = Abstand zu anderen Versätzen
align-audio-overlap = Übereinstimmende Überlappung
align-audio-audition-help = Reiner Audiovergleich von bis zu 10 Sekunden. Originalvorschau und gespeicherte Abspielposition bleiben unverändert. Ähnlichkeit und Abstand sind keine Wahrscheinlichkeiten.
align-audio-details = Technische Details

# Timed screen/camera layouts
timed-layout-title = Zeitliche Layouts
timed-layout-help = Wähle Bildschirm und Kamera und prüfe dann ihre bearbeitbare Layoutfolge. Ausgeblendete Bilder behalten ihren Ton.
timed-layout-screen = Bildschirm
timed-layout-camera = Kamera
timed-layout-camera-missing = Die Kameradatei fehlt. Verknüpfe sie neu oder prüfe ein Layout nur mit Bildschirm.
timed-layout-review-screen-only = Alternative nur mit Bildschirm prüfen
timed-layout-screen-only-help = Dieser Entwurf zeigt im gesamten Layoutzeitraum den Bildschirm. Beim Anwenden wird nur das Layout geändert. Verknüpfe die Kameradatei neu, um ihr Bild und gegebenenfalls darin gespeicherten Ton wiederherzustellen.
timed-layout-review = Ausgewähltes Paar prüfen
timed-layout-add = Layoutwechsel am Abspielkopf hinzufügen
timed-layout-segments = Layoutwechsel
timed-layout-start = Beginn der Folge
timed-layout-end = Ende der Folge
timed-layout-boundary = Wechsel bei
timed-layout-preset = Layoutvorlage
timed-layout-transition = Übergangsdauer
timed-layout-limited = Der nächste Wechsel oder das Folgenende begrenzt den Übergang.
timed-layout-aspect = Layoutformat
timed-layout-aspect-canvas = Projektfläche
timed-layout-preserve = Vorhandene Form behalten
timed-layout-rounded = Abgerundetes Rechteck
timed-layout-shape-whole = Die Kameraform gilt für den gesamten Kameraclip, auch außerhalb der Layoutfolge.
timed-layout-overrides = Anpassungen
timed-layout-position = Positionsversatz (Projektfläche)
timed-layout-stale = Dieser Entwurf ist veraltet. Prüfe das ausgewählte Paar erneut.
timed-layout-source = Wähle zwei verfügbare Videoquellen.
timed-layout-locked = Entsperre beide Spuren und die übergeordnete Gruppe.
timed-layout-detach = Layoutrezept lösen
timed-layout-detach-help = Lösen entfernt nur die Layoutmetadaten. Die erzeugten Keyframes bleiben manuell bearbeitbar.
timed-layout-preview = Entwurfsvorschau
timed-layout-preview-time = Vorschauzeit
timed-layout-pip = Bild im Bild
timed-layout-side-by-side = Nebeneinander
timed-layout-top-bottom = Oben und unten
timed-layout-screen-only = Nur Bildschirm
timed-layout-camera-only = Nur Kamera

timed-layout-error-same = Bildschirm und Kamera müssen unterschiedliche Clips sein.
timed-layout-error-order = Lege die Kamera auf eine Spur über dem Bildschirm oder tausche die Rollen.
timed-layout-error-overlap = Die ausgewählten Clips haben keinen gemeinsamen sichtbaren Zeitraum.
timed-layout-error-range = Die Layoutgrenzen müssen innerhalb beider Clips liegen.
timed-layout-error-options = Layoutfläche, Zuschnitt oder Versatz ist ungültig.
timed-layout-error-animation = Manuelle Animation, Drehung oder eine andere Geometriesteuerung steht im Konflikt mit diesem Layout.
timed-layout-error-recipe = Das gespeicherte Rezept passt nicht mehr zu den Clips. Löse die Metadaten, um die erzeugten Keyframes zu behalten; ein fehlender Partner wird nicht automatisch ersetzt.

# Explicit local automation session and output grants.
automation-title = Lokale Automatisierung
automation-off = Automatisierung ist ausgeschaltet
automation-help = Gib das aktuelle Projekt für einen vertrauenswürdigen lokalen Client zur Einsicht und für freigegebene Bearbeitungen einschließlich Untertiteltext frei. Weitere Dateien und eine einmalige Bereichsaufnahme benötigen eine ausdrückliche Freigabe.
automation-share = Aktuelles Projekt freigeben
automation-disable = Automatisierung ausschalten
automation-waiting = Warten auf einen authentifizierten Client
automation-connected = Client verbunden
automation-retiring = Aktive Arbeit wird beendet…
automation-connection = Verbindung
automation-copy-connection = Verbindung kopieren
automation-secret = Sitzungsgeheimnis
automation-reveal = Geheimnis anzeigen
automation-hide = Geheimnis verbergen
automation-copy-secret = Geheimnis kopieren
automation-secret-hidden = Geheimnis verborgen
automation-secret-help = Halte dieses Geheimnis privat. Beim Ausschalten wird es ungültig. Das Schließen dieses Fensters lässt die Sitzung aktiv.
automation-targets = Freigegebene Ziele
automation-grant-help = Wähle eine neue Datei. Die Freigabe gilt nur für genau dieses Ziel; vorhandene Dateien werden nicht überschrieben.
automation-save-target = Projektkopie
automation-export-target = MP4-Export
automation-grant-save = Projektziel wählen…
automation-grant-export = Exportziel wählen…
automation-no-target = Kein Ziel freigegeben
automation-export-profile = Export: gesamtes Hauptprojekt, aktuelle Leinwand und Bildrate, H.264/AAC-MP4.
automation-last-command = Letzter Befehl
automation-error = Details
automation-close = Fenster schließen
automation-edit = Automatisierte Bearbeitung
automation-job = Letzter Auftrag
automation-cancel-job = Auftrag abbrechen
automation-enable-failed = Die lokale Automatisierung konnte nicht gestartet werden.

# Explicit approval of exact automation inputs.
automation-inputs = Freigegebene Eingabedateien
automation-input-help = Wähle ein Projekt oder Medien aus und prüfe und bestätige alle aufgeführten Dateien. Die Auswahl allein öffnet oder importiert sie nicht.
automation-project-dirty-help = Speichere oder verwirf aktuelle Änderungen über die normalen Projektfunktionen, bevor du ein freigegebenes Projekt öffnest. Die Automatik kann sie nicht verwerfen.
automation-project-input = Zu öffnendes Projekt
automation-media-input = Zu importierende Medien
automation-no-input = Keine Eingabe freigegeben
automation-choose-project = Projekt zum Öffnen wählen…
automation-choose-media = Medien zum Importieren wählen…
automation-pending-input = Dateizugriff prüfen
automation-pending-help = Die Freigabe erlaubt dieser Sitzung den Lesezugriff auf alle folgenden Dateien. Der Client muss Öffnen oder Importieren weiterhin ausdrücklich anfordern.
automation-approve-input = Alle aufgeführten Dateien freigeben
automation-cancel-input = Dateifreigabe abbrechen
automation-input-lifetime = Freigegebene Ressourcendateien bleiben bis zum Schließen der App gegen Änderungen und Löschen gesperrt, auch nach dem Deaktivieren der Automatik. Begleitdateien werden nicht automatisch geladen.
automation-input-resource = Projektressource
automation-input-cursor-data = Aufgezeichnete Zeigerdaten

# Root-time HTML training authoring and player.
training-title = HTML-Lernelemente
training-add-question = Frage am Abspielkopf hinzufügen
training-add-hotspot = Hotspot am Abspielkopf hinzufügen
training-questions = Fragen
training-hotspots = Navigations-Hotspots
training-new-question = Neue Frage
training-new-hotspot = Neuer Hotspot
training-prompt = Fragetext
training-choice = Antwort
training-correct-choice = Richtige Antwort
training-correct = Richtig
training-add-choice = Antwort hinzufügen
training-remove-choice = Antwort entfernen
training-feedback-correct = Rückmeldung bei richtiger Antwort
training-feedback-incorrect = Rückmeldung bei falscher Antwort
training-label = Hotspot-Beschriftung
training-time = Fragezeitpunkt
training-start = Beginn
training-end = Ende
training-target = Sprungziel
training-rectangle = Rechteck im Video (0–1)
training-x = X
training-y = Y
training-width = Breite
training-height = Höhe
training-threshold = Bestehensgrenze
training-preview = Layoutskizze (ohne Video)
training-preview-time = Vorschauzeitpunkt
training-up = Nach oben
training-down = Nach unten
training-delete = Element löschen
training-apply = Lernelemente übernehmen
training-cancel = Lernelemente abbrechen
training-help = Fragen und Navigation gelten nur für den HTML-Export. Zeiten bleiben in der Hauptkomposition fest; Clip-Bearbeitungen verschieben sie nicht. Alle Hauptspuren müssen entsperrt sein.
training-stale = Projekt, Auswahl oder Bearbeitungszustand haben sich geändert. Abbrechen und diesen Editor erneut öffnen.
training-invalid = Korrigiere die ungültigen Felder vor dem Übernehmen.
training-outside = Einige Zeiten liegen außerhalb des aktuellen Projekts. Du kannst diese Metadaten übernehmen, musst die Zeiten aber vor dem HTML-Export korrigieren.
training-question-type = Fragetyp
training-type-single = Einfachauswahl
training-type-multiple = Mehrfachauswahl
training-type-true-false = Wahr/Falsch
training-weight = Punkte
training-true = Wahr
training-false = Falsch
training-multiple-help = Richtige Antworten: Markiere jede richtige Antwort. Punkte gibt es nur, wenn die Auswahl genau übereinstimmt.
training-needs-correct = Markiere mindestens eine richtige Antwort.
html-player-training = Lernelemente
html-player-questions = Fragen
html-player-navigation = Navigation
html-player-submit-answer = Antwort abgeben
html-player-continue-video = Video fortsetzen
html-player-restart-attempt = Versuch neu starten
html-player-correct = Richtig
html-player-incorrect = Falsch
html-player-unanswered = Nicht beantwortet
html-player-answered = Beantwortet
html-player-completed = Abgeschlossen
html-player-incomplete = Nicht abgeschlossen
html-player-passed = Bestanden
html-player-failed = Nicht bestanden
html-player-score = Punktzahl
html-player-answer-progress = Antworten
html-player-select-answer = Wähle vor dem Abgeben eine Antwort.
html-player-no-hotspots = Derzeit keine Navigations-Hotspots.
html-player-training-unavailable = Interaktive Lernelemente benötigen JavaScript in diesem Browser.
html-player-training-usage = Antworten bleiben in diesem Browser-Tab. Neustart löscht den Versuch. Navigationsschaltflächen behalten den Wiedergabestatus bei. Nutze die Seitenansicht für Fragen und Hotspots; der native Video-Vollbildmodus kann sie verdecken.
html-player-true = Wahr
html-player-false = Falsch
html-player-select-all = Wähle alle richtigen Antworten aus.
export-html-training-invalid = Korrigiere die Lernfragen oder Hotspot-Zeiten vor dem HTML-Export.
export-html-training-range = Ein sichtbarer Navigations-Hotspot verweist auf eine Zeit außerhalb des Exportbereichs.
export-html-training-time = Die Zeiten der Lernelemente lassen sich im HTML-Player nicht sicher darstellen.

# Explicit SCORM 1.2 delivery and LMS session messages.
export-delivery-scorm12 = SCORM 1.2 (Vorschau)
export-scorm-profile = SCORM-1.2-Vorschau mit einem SCO zum Hochladen ins LMS. Ohne LMS bietet die Seite eine Übung ohne Erfassung. Keine Unterstützung für SCORM 2004 und kein Zertifizierungsanspruch.
html-scorm-title = LMS-Erfassung
html-scorm-help = Entwicklungsvorschau: Die Konformität der ergänzenden XML-Kontrolldateien und die Kompatibilität mit tatsächlichen LMS-Produkten sind noch ungeprüft. Das ausdrückliche Ersetzen überschreibt den zuvor gespeicherten Lernfortschritt mit diesem lokalen Versuch.
html-scorm-retry = Speichern erneut versuchen
html-scorm-exit = Speichern und beenden
html-scorm-practice = Ohne Erfassung fortfahren
html-scorm-replace = Gespeicherten Fortschritt mit diesem Versuch überschreiben
html-scorm-restart = Übung neu starten
export-scorm-title = Der Titel enthält Zeichen, die XML 1.0 nicht darstellen kann.
export-scorm-size = SCORM 1.2 erfordert ein ZIP32-Paket unter 4 GiB, einschließlich aller Dateien und Archivmetadaten.
html-scorm-saved = Fortschritt gespeichert.
html-scorm-save-failed = Der Fortschritt konnte nicht gespeichert werden. Erneutes Speichern ausdrücklich starten.
html-scorm-finished = LMS-Sitzung beendet.
html-scorm-finish-unsaved = LMS-Sitzung mit ungespeichertem Fortschritt beendet.
html-scorm-finish-failed = Die LMS-Sitzung konnte nicht beendet werden.
html-scorm-practice-unsaved = Übung ohne Erfassung; der vorherige Fortschritt wurde nicht gespeichert.
html-scorm-untracked-practice = Übung ohne Erfassung.
html-scorm-relaunch-required = Vom LMS aus erneut starten, um eine erfasste Sitzung zu beginnen.
html-scorm-resume-conflict = Der gespeicherte Fortschritt ist ungültig oder gehört zu einem anderen Export. Ohne Erfassung üben oder den gespeicherten Fortschritt ausdrücklich mit diesem lokalen Versuch überschreiben.
html-scorm-api-unavailable = Keine LMS-API gefunden. Diese Übung wird nicht erfasst.
html-scorm-initialize-failed = Die LMS-Sitzung konnte nicht gestartet werden. Diese Übung wird nicht erfasst.
html-scorm-read-only-mode = LMS-Browse- oder Wiederholungsmodus: Übung ohne Erfassung.
html-scorm-video-metadata = Videometadaten werden erwartet.
html-scorm-read-failed = Der LMS-Fortschritt konnte nicht gelesen werden. Diese Übung wird nicht erfasst.

html-scorm-training-help = Ob dein Fortschritt gespeichert ist, siehst du unten am Status der Lernplattform. „Übung neu starten“ beendet zuerst die Erfassung und löscht dann den lokalen Versuch. Nutze die Seitenansicht für Fragen und Hotspots; der native Video-Vollbildmodus kann sie verdecken.

# Embedded static SVG artwork.
svg-import-title = SVG-Grafik importieren
svg-artwork = SVG-Grafik
svg-import-unavailable = Die SVG-Grafik kann im aktuellen Bearbeitungszustand nicht eingefügt werden. Beende den aktiven Vorgang und verwende eine entsperrte Komposition.
svg-import-size-limit = Wähle eine reguläre SVG-Datei mit höchstens 2 MiB.
svg-import-read-error = Die SVG-Datei konnte nicht gelesen werden: { $details }
svg-import-invalid = Diese SVG-Datei liegt außerhalb des unterstützten statischen Umfangs oder ist ungültig: { $details }
svg-import-time-limit = Für den SVG-Standbildclip ist nicht genügend darstellbare Zeitleistenzeit verfügbar.
svg-colors = SVG-Farben
svg-colors-help = Einfarbige Füllungen und Konturen jeder Form sind unabhängig änderbar. Zurücksetzen stellt die importierte Farbe wieder her; die Farbdeckkraft bleibt erhalten.
svg-paint-fill = Form { $number }: Füllung
svg-paint-stroke = Form { $number }: Kontur
svg-original-color = Importierte Farbe: { $color }
svg-reset-color = Zurücksetzen

# Embedded Lottie shape animation.
lottie-import-title = Lottie-Animation importieren
lottie-artwork = Lottie-Animation
lottie-import-unavailable = Lottie kann im aktuellen Bearbeitungszustand nicht eingefügt werden. Beende den aktiven Vorgang und verwende eine entsperrte Komposition.
lottie-import-size-limit = Wähle eine reguläre Lottie-JSON-Datei mit höchstens 2 MiB; unterstützte dotLottie-v2-Pakete mit genau einer Animation dürfen höchstens 8 MiB groß sein.
lottie-import-read-error = Die Lottie-JSON-Datei konnte nicht gelesen werden: { $details }
lottie-import-invalid = Diese Lottie-Datei liegt außerhalb der unterstützten Formanimationen oder ist ungültig: { $details }
lottie-import-time-limit = Für die Lottie-Animation ist nicht genügend darstellbare Zeitleistenzeit verfügbar.
lottie-colors = Lottie-Farben
lottie-import-help = Die eingebettete Formanimation verwendet ihre Quelldauer ohne automatische Wiederholung. JSON und unterstützte dotLottie-v2-Pakete mit genau einer Animation werden akzeptiert; externe Assets, Themes und Zustandsautomaten werden nicht unterstützt.
lottie-paint-fill = Ebene { $layer }, Form { $number }: Füllung
lottie-paint-stroke = Ebene { $layer }, Form { $number }: Kontur


# Screenshot tutorial authoring
tutorial-title = Screenshot-Tutorial erstellen
tutorial-help = Bis zu 32 Screenshots als bearbeitbare Clips anordnen. Beschriftungen, Fokusbereiche und Klickmarkierungen sind optional. Die Bilddateien bleiben extern. Zeiten werden in Millisekunden bearbeitet.
tutorial-add = Screenshots hinzufügen…
tutorial-steps = Schritte
tutorial-duration = Schrittdauer
tutorial-label = Beschriftung
tutorial-focus = Fokusbereich hervorheben
tutorial-x = X
tutorial-y = Y
tutorial-width = Breite
tutorial-height = Höhe
tutorial-click = Klickmarkierung anzeigen
tutorial-click-time = Klickzeit im Schritt
tutorial-transition = Übergang zum nächsten Schritt
tutorial-cut = Schnitt
tutorial-dissolve = Überblenden
tutorial-dissolve-time = Überblendungsdauer
tutorial-effective-dissolve = Effektive Überblendung in der Vorschau
tutorial-last-cut = Der letzte Schritt hat keinen ausgehenden Übergang.
tutorial-preview = Tutorial-Vorschau
tutorial-preview-time = Vorschauzeit
tutorial-total = Gesamtdauer
tutorial-placement = Auf neuen Spuren einfügen bei
tutorial-up = Nach vorne
tutorial-down = Nach hinten
tutorial-remove = Schritt entfernen
tutorial-insert = Tutorial einfügen
tutorial-close = Schließen
tutorial-loading = Screenshots werden gelesen…
tutorial-empty = PNG-, JPEG- oder BMP-Dateien hinzufügen und die Reihenfolge prüfen.
tutorial-stale = Das Dokument oder der Bearbeitungskontext hat sich geändert. Diesen Entwurf schließen und ein neues Tutorial öffnen.
tutorial-error = Das Tutorial konnte nicht erstellt werden: { $details }
tutorial-cancelled = Das Laden der Screenshots wurde abgebrochen.
tutorial-unavailable = Screenshot-Tutorials sind im aktuellen Bearbeitungskontext nicht verfügbar.

# Custom color effect review
custom-color-title = Eigener Farbeffekt
custom-color-import = Effektpaket importieren…
custom-color-enabled = Effekt aktiviert
custom-color-defaults = Parameter zurücksetzen
custom-color-remove = Effekt entfernen
custom-color-preview = Effektvorschau
custom-color-pause = Für die Vorschau auf einem sichtbaren Bild des ausgewählten Clips pausieren.


# Explicit one-shot automation recording
automation-session-help = Das aktuelle Projekt und seine geöffneten Ressourcen mit einem lokalen Client teilen. Weitere Dateien benötigen eine ausdrückliche Freigabe. Unter Windows erfordert eine Aufnahme die separate einmalige Freigabe unten.
automation-recording-title = Einmalige Bildschirmaufnahme
automation-recording-help = Bereich und Ordner wählen, dann eine Aufnahme freigeben. Erst danach kann der authentifizierte Client sie starten. Nur Video, 30 fps, 3 Sekunden Countdown; ohne Audio oder Webcam.
automation-recording-lifetime = Trennen oder Deaktivieren der Automation beendet deren aktive Aufnahme sicher. Beim Schließen dieses Fensters bleibt die Sitzung aktiv. Die Freigabe wird nicht für spätere Sitzungen gespeichert.
automation-recording-region = Gewählter Bildschirmbereich
automation-recording-choose-region = Aufnahmebereich wählen…
automation-recording-directory = Ordner für verwaltete Aufnahmen
automation-recording-choose-directory = Aufnahmeordner wählen…
automation-recording-none = Nicht gewählt
automation-recording-managed = Nummerierte verwaltete Aufnahmen werden in diesem Ordner gespeichert. Mausbewegungen und Klicks werden zusammen mit dem Video gespeichert.
automation-recording-approve = Einmal freigeben
automation-recording-approved = Eine Aufnahme ist freigegeben; wartet auf die Client-Anfrage.
automation-recording-cancel = Aufnahmefreigabe aufheben
automation-recording-active = Automation nimmt auf
automation-recording-queued = Aufnahmeanfrage eingereiht
automation-recording-countdown = Aufnahme-Countdown
automation-recording-starting = Aufnahme wird gestartet…
automation-recording-recording = Aufnahme läuft
automation-recording-paused = Aufnahme pausiert
automation-recording-retiring = Aufnahme wird beendet und abgeschlossen…
automation-recording-importing = Aufnahme wird importiert…
automation-recording-completed = Aufnahme abgeschlossen
automation-recording-failed = Aufnahme fehlgeschlagen
automation-recording-recoverable = Aufnahme muss wiederhergestellt werden
automation-recording-cancelled = Aufnahme abgebrochen

recorder-mic-test-start = Mikrofon testen
recorder-mic-test-stop = Test stoppen
recorder-mic-test-opening = Mikrofon wird geöffnet…
recorder-mic-test-stopping = Mikrofontest wird beendet…
recorder-mic-test-help = Zeigt den aktuellen Eingangspegel des gewählten Mikrofons.
recorder-mic-test-level = Eingangspegel { $db } dB
recorder-mic-test-error = Mikrofontest fehlgeschlagen — { $details }
recorder-mic-test-before-recording = Beende den Mikrofontest vor der Aufnahme.

scene-package-title = Scene Package für Aufnahmen
scene-package-private = Privates technisches Format: recording-basic-1. Exportiert wird die erfasste Hauptkomposition, kein Projekt- oder Quellpaket.
scene-package-prepare = Aufnahme vorbereiten
scene-package-publish = Bestätigen und Paket erstellen
scene-package-idle = Wähle einen Render-Speicher und bereite dann die Aufnahme vor.
scene-package-preparing = Die vollständige Aufnahme wird vorbereitet…
scene-package-publishing = Das Paket wird erstellt…
scene-package-cancelled = Abgebrochen. Warte, bis der Hintergrundprozess beendet ist, bevor du neu startest.
scene-package-stale = Das Quelldokument oder die Auswahl wurde geändert. Schließe diese Prüfung und öffne sie erneut.
scene-package-ready = Aufnahme vorbereitet. Prüfe Bild, Ton und Angaben für die Ausgabe.
scene-package-reused = Verifizierte gespeicherte Aufnahme ohne erneutes Kodieren wiederverwendet.
scene-package-saved = Paket erstellt.
scene-package-failed = Der Vorgang ist fehlgeschlagen. Vorhandene Dateien wurden beibehalten.
scene-package-worker-failed = Der Hintergrundprozess für die Aufnahme wurde unerwartet beendet.
scene-package-render = Erfasster Renderstand
scene-package-store-note = Wähle einen dauerhaft verfügbaren Ordner unter deiner Kontrolle. Unveränderte erfasste Inhalte verwenden die gespeicherte MP4-Datei erneut, auch nach erneutem Öffnen des Projekts. Fehlen bekannte Aufnahmen oder wurden sie verändert, wird der Vorgang verweigert; sie werden niemals stillschweigend ersetzt.
scene-package-store = Render-Speicher wählen…
scene-package-initialize = Den gewählten leeren Ordner als neuen Render-Speicher initialisieren
scene-package-marked = Den markierten Bereich der Hauptzeitleiste verwenden
scene-package-codec = Originalmedien · aktuelle Leinwand und Bildrate · H264/AAC, 48 kHz, Stereo · eingebrannte Untertitel · Kapitel im Manifest
scene-package-outgoing = Ausgehende Aufnahme und Kapitel
scene-package-inventory = Inhalt: manifest.json, media/recording.mp4 und der Lizenztext nur dann, wenn er angehängt wurde. Keine Originaldateien, Projektdatei, Transkripte oder Eingabeprotokolle.
scene-package-preview = Bild und Ton prüfen
scene-package-play = Prüfwiedergabe starten
scene-package-pause = Prüfwiedergabe pausieren
scene-package-position = Prüfposition
scene-package-sound = Ton für diese Prüfung aktivieren
scene-package-silent = Ohne Ton prüfen
scene-package-destination = Ziel für das neue Paket — vorhandene Dateien werden nicht überschrieben
scene-package-choose-output = Paketziel wählen…
scene-package-name = Pakettitel (optional)
scene-package-language = Code der gesprochenen Sprache (optional, zum Beispiel de oder en)
scene-package-rights = Rechte und Lizenzanhang
scene-package-rights-note = Dies sind deine Angaben. Die Erlaubnis, die gerenderte Aufnahme als separate Datei weiterzugeben, ist von der Erlaubnis zum Bearbeiten, Rendern oder Veröffentlichen ihrer Quellen zu unterscheiden.
scene-package-redistributable = Ich erlaube die Weitergabe der gerenderten Aufnahme als separate Datei
scene-package-license = Lizenzkennung oder undeclared
scene-package-source = Quelle der Rechteangaben
scene-package-attribution = Urheberangabe (optional)
scene-package-license-attach = Den folgenden UTF8-Lizenztext anhängen
scene-package-license-text = Genauer ausgehender Lizenztext (bis zu 1 MiB)
scene-package-declarations = Angaben zu Herkunft und Kennzeichnung
scene-package-provenance-note = Standardmäßig gelten Herkunft und Kennzeichnung als unbekannt beziehungsweise ungeprüft. Namen, Aufnahmemethoden und Datei-Hashes belegen keine Herkunft. Die folgenden Angaben werden dir zugeschrieben und nicht von der Anwendung authentifiziert.
scene-package-unknown = Herkunft unbekannt
scene-package-nonsynthetic = Ich erkläre diese Aufnahme für nicht synthetisch
scene-package-synthetic = Ich erkläre, dass diese Aufnahme synthetische Inhalte enthält
scene-package-declarer = Name der erklärenden Person
scene-package-confirmer = Name der Person, die die KI-Angaben bestätigt
scene-package-confirmer-required = Das Paket nennt die KI-generierten Teile der Aufnahme und wer sie bestätigt. Gib deinen Namen ein, um das Paket zu erstellen.
scene-package-reason = Begründungscode für synthetische Inhalte (Kleinbuchstaben und Bindestriche)
scene-package-deepfake = Entscheidung zur Deepfake-Kennzeichnung
scene-package-genai = Entscheidung zur YouTube-Kennzeichnung generativer KI
scene-package-unreviewed = Ungeprüft
scene-package-yes = Ja
scene-package-no = Nein
scene-package-reviewer = Name der prüfenden Person
scene-package-reviewed = Ich habe diese ausgehende Aufnahme, ihren Inhalt und meine Angaben geprüft.

# Session-only shotlist metadata guide.
shotlist-title = Aufnahmeliste…
shotlist-session-note = Privater Metadaten-Leitfaden für diese Sitzung. Projekt, Medien und Undo-Verlauf bleiben unverändert.
shotlist-choose = Paket wählen…
shotlist-analyze = Paket prüfen
shotlist-confirm = Leitfaden übernehmen
shotlist-idle = Paket wählen und anschließend prüfen.
shotlist-analyzing = Metadaten, Archiv und Dateihashes werden geprüft…
shotlist-verifying = Gehaltenes Paket wird vor der Übernahme erneut geprüft…
shotlist-ready = Kandidaten und Änderungen vor der Übernahme prüfen.
shotlist-cancelled = Abgebrochen. Der bisherige Leitfaden bleibt erhalten.
shotlist-stale = Editor oder Auswahl geändert. Vor Übernahme erneut prüfen.
shotlist-no-change = Keine Änderungen. Bisheriges Paket und Auswahl bleiben erhalten.
shotlist-adopted = Leitfaden für diese Sitzung übernommen.
shotlist-refused = Paket oder Update abgewiesen. Bisheriger Leitfaden bleibt erhalten.
shotlist-progress = Dateien { $files }/{ $total } · Bytes { $bytes }/{ $all }
shotlist-candidate = Vorgeschlagener Leitfaden
shotlist-separate = Dieses Projekt erhält einen eigenen Leitfaden. Vorhandene bleiben erhalten.
shotlist-update-summary = Neu { $added } · entfernt { $removed } · überarbeitet { $revised } · Darstellung { $presentation }
shotlist-update-details = Änderungsdetails prüfen
shotlist-canvas-change = Ziel-Canvas geändert; bestehende Take-Bindungen blieben unverändert.
shotlist-forget = Diesen Sitzungsleitfaden schließen
shotlist-report = Prüfbericht
shotlist-accepted = Vom Metadatenprofil angenommen.
shotlist-unperformed = Nicht ausgeführt:
shotlist-guide-empty = Keine Shots in diesem Leitfaden.
shotlist-guide-previous = Vorheriger Shot
shotlist-guide-next = Nächster Shot
shotlist-guide-position = Shot { $position } von { $total }
shotlist-guide-canvas = Ziel-Canvas: { $width } × { $height } · { $num }/{ $den } fps · { $rate } Hz
shotlist-guide-media-ignored = Medien wurden nur per Hash geprüft. Sie werden weder dekodiert noch angezeigt.
shotlist-guide-scene = Szene
shotlist-guide-shot-title = Shot-Titel
shotlist-guide-instruction = Aufnahmehinweise
shotlist-guide-narration = Teleprompter-Text
shotlist-guide-target = Zieldauer: { $seconds } s · { $ticks } Flicks
shotlist-guide-reference-ignored = Dieser Shot hat ein Referenzbild. Es wird im Profil shotlist-meta-1 nicht angezeigt.

# Guided take-session panel. Recording is always an explicit controller action.
take-session-title = Geführte Take-Sitzung
take-session-note = Sitzungsdaten werden im gewählten Ordner gespeichert, getrennt vom Rückgängig-Verlauf des Editors. Verwerfen behält Quelldateien; Take-Nummern werden nie erneut vergeben.
take-session-create = Sitzungsordner erstellen…
take-session-open = Sitzungsordner öffnen…
take-session-update-guide = Aus aktuellem Leitfaden aktualisieren
take-session-prepare = Behaltene Takes vorbereiten
take-session-review = Ausgehendes Paket prüfen
take-session-new-workspace = Neuer Take-Arbeitsbereich
take-session-record-setup = Aufnahme einrichten…
take-session-record-note = Die Aufnahme startet nur über die Aufnahmesteuerung. Mikrofon, Kamera, Systemton und Tasten bleiben ausgeschaltet, bis sie dort ausdrücklich gewählt werden.
take-session-open-take = Bearbeitbares Take-Projekt öffnen
take-session-discard = Take verwerfen
take-session-restore = Take wiederherstellen
take-session-preferred = Für diese Einstellung bevorzugt
take-session-rerender = Als neuen Inhalt im aktuellen Format rendern
take-session-folder = Sitzungsordner
take-session-identity = Sitzungs-ID
take-session-no-session = Erstelle oder öffne einen Sitzungsordner, um Take-Identitäten und Verlauf aufzubewahren.
take-session-no-guide = Wähle zuerst einen zugelassenen Einstellungsleitfaden.
take-session-guide = Aktueller zugelassener Leitfaden
take-session-package-id = Einstellungslisten-Paket-ID
take-session-project-ref = Referenz des Quellprojekts
take-session-guide-revision = Leitfadenrevision
take-session-select-shot = Einstellung wählen
take-session-shot-id = Einstellungs-ID
take-session-shot-revision = Einstellungsrevision
take-session-captured-revision = Bei Aufnahme gebundene Einstellungsrevision
take-session-workspace = Arbeitsbereich für geführten Take
take-session-takes = Takes der Sitzung
take-session-no-takes = Keine Takes vorhanden. Ein Arbeitsbereich allein ist keine Aufnahme.
take-session-row = Take { $number } · Einstellung { $shot } · { $id }
take-session-take-id = Unveränderliche Take-ID
take-session-number = Take-Nummer: { $number }
take-session-kept = Behalten
take-session-discarded = Verworfen — vom Export ausgeschlossen
take-session-finalizing = Aufnahme wird abgeschlossen
take-session-recovery = Wiederherstellung erforderlich
take-session-revised-binding = Dieser Take behält eine frühere Einstellungsrevision. Eine Leitfadenaktualisierung ändert diese Bindung nicht.
take-session-removed-binding = Diese Einstellung ist nicht mehr im Leitfaden. Take und ursprüngliche Bindung bleiben erhalten.
take-session-recorded-at = Aufnahmestart
take-session-no-recorded-at = Der Zeitstempel des Aufnahmestarts ist nicht verfügbar.
take-session-format = { $width } × { $height } · { $num }/{ $den } fps · { $rate } Hz
take-session-opening = Sitzung wird geöffnet…
take-session-updating = Leitfadenstand wird aktualisiert…
take-session-preparing = Versionen behaltener Takes werden vorbereitet…
take-session-verifying = Aufbewahrte ausgehende Medien werden geprüft…
take-session-publishing = Neues Paket wird veröffentlicht…
take-session-retiring = Ausstehende eigene Arbeit wird abgeschlossen…
take-session-progress = Abgeschlossen: { $done }/{ $total }
take-session-outgoing = Ausgehende Takes prüfen
take-session-confirm = Neues Paket bestätigen
take-session-inventory-note = Nur behaltene gerenderte Takes, manifest.json und angegebene Lizenzdateien werden ausgegeben. Quellaufnahmen, bearbeitbare Projekte und Protokolle sind ausgeschlossen. Vorhandene Zieldateien werden nie ersetzt.
take-session-mixed-formats = Wiederverwendete Versionen behalten ihr Aufnahmeformat. Bearbeitete oder ausdrücklich neu gerenderte Inhalte verwenden das aktuelle Leitfadenformat. Prüfe unten jedes Format.
take-session-version = Inhaltsversion: { $version }
take-session-reused = Exakte gespeicherte Mediendaten werden wiederverwendet
take-session-new-render = Neu gerenderte Inhaltsversion
take-session-media-size = Dauer: { $ticks } Flicks · { $bytes } Bytes
take-session-media-hash = SHA256 der gerenderten Medien
take-session-content-hash = Take-Inhaltshash
take-session-preview = Diesen ausgehenden Take prüfen
take-session-files = Angegebene ausgehende Dateien
take-session-file-bytes = { $bytes } Bytes
take-session-reviewed = Ich habe alle ausgehenden Takes, Zuordnungen, Versionen, Formate und meine Angaben geprüft.
take-session-rights-note = Diese Angaben gelten für alle enthaltenen gerenderten Takes. Die Erlaubnis zur Weitergabe einer separaten Datei unterscheidet sich von der Erlaubnis, ihre Quellen zu bearbeiten, zu rendern oder zu veröffentlichen.
take-session-redistributable = Ich erlaube die Weitergabe der enthaltenen gerenderten Takes als separate Dateien
take-session-license-limit = Der angehängte UTF8-Lizenztext darf höchstens 1 MiB groß sein.
take-session-declarer-required = Eine Herkunftserklärung braucht den Namen der erklärenden Person.
take-session-declarations-invalid = Prüfe Rechte und Herkunft: Lizenz und Quelle der Rechteangaben dürfen nicht leer sein, der Begründungscode besteht nur aus Kleinbuchstaben, Ziffern und Bindestrichen, und ein angehängter Lizenztext darf nicht leer sein.
take-session-provenance = Herkunftsangaben für die Ausgabe
take-session-unmarked-only = Die folgende Herkunftsangabe gilt nur für Takes ohne Kennzeichnung in der gerenderten Datei.
take-session-provenance-note = Die Voreinstellung ist unbekannt. Namen, Aufnahmemethoden und Datei-Hashes belegen keine Herkunft. Deine ausdrücklichen Angaben werden von der Anwendung nicht authentifiziert.
take-session-nonsynthetic = Ich erkläre die enthaltenen Takes für nicht synthetisch
take-session-synthetic = Ich erkläre, dass die enthaltenen Takes synthetische Inhalte enthalten

take-session-recording-active = Geführte Take-Aufnahme

take-session-pending-title = Ungeklärte frühere Veröffentlichung
take-session-pending-note = Der vorige Versuch könnte vor der Unterbrechung veröffentlicht worden sein. Fehlende Dateien belegen keinen Fehlschlag. Behalte die vorgeschlagenen Versionen vorsorglich, damit ihre Identitäten nicht erneut verwendet werden. Dies behauptet keine nachgewiesene Veröffentlichung eines Archivs.
take-session-pending-ack = Ich verstehe, dass diese Versionen als möglicherweise veröffentlicht erhalten bleiben.
take-session-pending-keep = Möglicherweise veröffentlichte Versionen behalten

take-session-recover-take = Take wiederherstellen
take-session-confirm-recovery = Gespeicherten Stand bestätigen
take-session-recovery-note = Die Wiederherstellung behält die ursprüngliche Take-Nummer und Startzeit. Prüfe und speichere das zugehörige Arbeitsprojekt, bevor du die wiederhergestellte Aufnahme bestätigst.
take-session-recovery-unavailable = Diesem Take ist keine verwaltete Aufnahme nachweisbar zugeordnet. Behalte seine Dateien und prüfe das gespeicherte Arbeitsprojekt oder die normale Wiederherstellung. Erstelle für eine weitere Aufnahme einen neuen Take. Ein anderes Projekt kann diese Reservierung nicht abschließen.

# Explicit session-only speech model profiles.
cap-generate-profile = Sprachmodell-Profil
cap-generate-profile-small = Small Q8
cap-generate-profile-turbo = Large v3 Turbo Q8
cap-generate-profile-limit = Wähle einen entsperrten Clip mit Mono- oder Stereo-Audio. Gesamte Quelle: höchstens 10 Minuten. Gewählter Quellabschnitt: höchstens { $seconds } Sekunden.
cap-generate-profile-session = Diese Wahl gilt nur für diese Sitzung. Ein Wechsel entfernt das gewählte Sprachmodell und erzeugte Vorschläge; wähle die passende Modelldatei.
cap-generate-profile-setup = Wähle vorhandene Dateien für das gewählte Sprachmodell und Silero VAD. Die Dateien werden vor der Erkennung geprüft; es gibt keinen automatischen Download oder Modellwechsel.
cap-generate-profile-small-download = Dieser optionale Download enthält nur Small Q8 und Silero VAD. Wähle dafür Small Q8.
cap-generate-profile-mismatch = Die gewählten Dateien passen nicht zu diesem Sprachmodell-Profil und dem unterstützten Silero VAD.
cap-generate-turbo-request-limit = Bei Large v3 Turbo Q8 dürfen sowohl die gesamte Quelle als auch der gewählte Quellabschnitt höchstens 10 Minuten lang sein.
cap-generate-recognizing-part = Sprache wird erkannt, Teil { $part } von { $total }…
cap-generate-profile-limit-long = Wähle einen entsperrten Clip mit Mono- oder Stereo-Audio. Large v3 Turbo Q8 verarbeitet Quellen bis zu zwei Stunden und erkennt alles über 10 Minuten in Teilen.
cap-generate-long-limit = Die vollständig dekodierte Quelle ist länger als zwei Stunden.

# Stored source transcripts (Stage A).
transcript-title = Quelltranskripte
transcript-open = Quelltranskripte öffnen
transcript-save = Geprüftes Quelltranskript speichern
transcript-save-all = Speichert alle geprüften Zeilen, auch für Untertitel abgewählte. Das Speichern verbraucht diesen Entwurf; Untertitel anwenden ist eine separate Wahl.
transcript-replace-title = Vorhandenes Quelltranskript ersetzen?
transcript-replace-note = Ersetzt den gesamten Datensatz dieser Quelle und Audiospur. Eine kürzere Analyse ersetzt auch die bisherige Abdeckung. Vorhandene Untertitel und Audio bleiben unverändert.
transcript-replace-confirm = Transkriptersetzung bestätigen
transcript-search = Transkripttext durchsuchen
transcript-empty = In diesem Projekt sind keine Quelltranskripte gespeichert.
transcript-source = { $media } · Audiospur { $stream }
transcript-coverage = Analysierter Bereich: { $start } – { $end }
transcript-incoming-coverage = Neuer Analysebereich: { $start } – { $end }
transcript-gaps = Segmentzeiten sind keine Wortgrenzen. Nicht analysierte Lücken bleiben unbekannt.
transcript-provenance = Herkunft der Analyse
transcript-verify = Originalquelle prüfen
transcript-cancel-verify = Quellprüfung abbrechen
transcript-verifying = Quelle wird geprüft…
transcript-verified = Originalquelle geprüft
transcript-unverified = Quelle ungeprüft · nur lesbar
transcript-unavailable = Die Quelle fehlt, wurde geändert oder konnte nicht geprüft werden. Der gespeicherte Text bleibt unverändert.
transcript-seek = Ausgewählten Clip zum Segment bewegen
transcript-correct = Geprüften Text übernehmen
transcript-reviewed = Geprüfter Text
transcript-original = Ursprünglich erkannter Text
transcript-refused = Die Transkriptänderung wurde abgelehnt. Quelle, Textgrenzen und aktuelle Auswahl prüfen.
transcript-readonly = Gespeicherter Text ist ohne Modelle lesbar. Zum Navigieren oder Korrigieren die Quelle prüfen und genau einen passenden, entsperrten Clip auswählen.
transcript-clock-exact = Quellzeit: exakte dekodierte Zeitangaben
transcript-clock-quantized = Quellzeit: konsistente quantisierte Zeitstempel
transcript-saved = Quelltranskript gespeichert

# Source-segment range preview and bounded audition
transcript-span-start = Bereichsanfang setzen
transcript-span-end = Bereichsende setzen
transcript-span-preview = Bereich anzeigen
transcript-span-audition = Timeline-Mix vorhören
transcript-span-stop = Vorhören stoppen
transcript-span-clear = Bereichsvorschau aufheben
transcript-span-help = Wähle Anfangs- und Endsegment in der gespeicherten Reihenfolge. Dies sind Segmentzeiten, keine Wortzeiten. Wähle einen verifizierten Clip in der Haupt-Timeline.
transcript-span-marked-start = Bereichsanfang: { $time }
transcript-span-marked-end = Bereichsende: { $time }
transcript-span-source = Quellbereich: { $start }–{ $end }
transcript-span-timeline = Timeline-Bereich: { $start }–{ $end }
transcript-span-gaps = Dieser Bereich enthält Lücken zwischen Segmenten. Ihr Inhalt ist unbekannt.
transcript-span-clipped = Der Bereich wird auf das sichtbare Quellintervall des gewählten Clips begrenzt.
transcript-span-incomplete = Setze beide Endpunkte in der richtigen Reihenfolge innerhalb des verifizierten, gewählten Clips.
transcript-span-audition-help = Das Vorhören spielt den Mix der Haupt-Timeline einschließlich Effekten und anderer hörbarer Spuren. Es ergänzt auf jeder Seite 250 ms Kontext, begrenzt auf den gewählten Clip, und dauert einschließlich Kontext höchstens 10 Sekunden. Längere Bereiche können weiterhin angezeigt werden.
transcript-span-rendering = Timeline-Mix wird vorbereitet…
transcript-span-playing = Timeline-Mix wird abgespielt
transcript-span-cancelling = Vorhören wird gestoppt; der Hintergrundauftrag wird noch beendet…
transcript-span-stopped = Vorhören gestoppt.
transcript-span-finished = Vorhören beendet.
transcript-span-stale = Diese Bereichsprüfung ist nicht mehr aktuell. Verifiziere die gewählte Quelle und setze den Bereich erneut.
transcript-span-failed = Vorhören ist nicht verfügbar. Prüfe die Quelle und die Audioausgabe.

# Explicit project-local source transcript removal
transcript-remove = Gespeichertes Transkript entfernen
transcript-remove-confirm = Entfernen des Transkripts bestätigen
transcript-remove-cancel = Entfernen des Transkripts abbrechen
transcript-remove-title = Dieses gespeicherte Quelltranskript entfernen?
transcript-remove-note = Nur diese gespeicherte Analyse und ihr überarbeiteter Text werden aus dem Projekt entfernt. Originaldateien, Clips, Untertitel und andere Transkripte bleiben unverändert. Du kannst das Entfernen rückgängig machen.
transcript-remove-record = Gespeicherter Datensatz: { $id } · Revision { $revision }
transcript-remove-source = Quelle: { $media } · globaler Audiostream { $stream }

# Estimated original-word navigation.
cap-generate-profile-words = Turbo · geschätzte Wortpositionen (20 s)
cap-generate-word-points-help = Positionen der ursprünglichen Wörter für einen Quellenausschnitt von höchstens 20 Sekunden schätzen. Dies sind Navigationspunkte, keine Wortenden oder Schnittgrenzen.
cap-generate-word-request-limit = Geschätzte Wortpositionen unterstützen höchstens 20 Sekunden übernommenes Quellenaudio.
transcript-word-positions = Ursprüngliche Wörter · geschätzte Positionen
transcript-word-warning = Diese geschätzten Zeitpunkte beziehen sich auf die ursprünglichen Wörter. Korrekturen am geprüften Text verschieben sie nicht. Sie legen weder Wortenden noch Schnittgrenzen fest.
transcript-filler-word = { $word } · Mögliches Füllwort
transcript-filler-help = Die Hinweise beruhen auf der ursprünglichen Transkription. Höre die Stelle an und lege im Dialog „Transkriptschnitt prüfen“ beide Schnittzeiten selbst fest.
transcript-word-seek-help = Klicken, um diese geschätzte Quellposition anzusteuern. Umschalt+Klick wählt Originalwörter aus; beide Schnittzeiten bleiben manuell.
transcript-seek-word = Zur ausgewählten geschätzten Wortposition springen
transcript-cut-title = Transkriptschnitt prüfen
transcript-cut-help = Lege beide Grenzen selbst fest. Geschätzte Wortpositionen kennzeichnen keine Wortenden. Höre beide Fassungen an und bestätige dann den Bereich, bevor du ihn anwendest.
transcript-cut-start = Anfang (ms)
transcript-cut-end = Ende (ms)
transcript-cut-start-playhead = Anfang am Abspielkopf setzen
transcript-cut-end-playhead = Ende am Abspielkopf setzen
transcript-cut-unset = Nicht festgelegt
transcript-cut-context = Kontext auf jeder Seite (ms)
transcript-cut-scope = Dieser Schnitt entfernt den Bereich aus der gesamten Hauptzeitleiste und zieht spätere Inhalte nach vorne. Andere Clips, Untertitel, Marker und Kamerabewegungen können betroffen sein. Quelldateien und gespeicherte Transkripte bleiben unverändert.
transcript-cut-affected = Betroffene Clips: { $clips } · Spuren: { $tracks }
transcript-cut-confirm = Ich habe beide Grenzen und die betroffenen Inhalte der Zeitleiste geprüft.
transcript-cut-original = Original anhören
transcript-cut-after = Fassung nach dem Schnitt anhören
transcript-cut-apply = Geprüften Schnitt anwenden
transcript-cut-close = Prüfung schließen
transcript-cut-source-refused = Überprüfe die ausgewählte Quelldatei, bevor du einen Schnitt vorbereitest.
transcript-cut-ordinary-root = Wähle einen Medienclip in der Hauptzeitleiste aus.
transcript-cut-bounds-refused = Lege einen Anfang vor dem Ende fest. Beide müssen innerhalb des ausgewählten Clips und des analysierten Quellabschnitts liegen.
transcript-cut-locked = Eine betroffene Spur oder ein verknüpfter Clip ist gesperrt.
transcript-cut-window-limit = Der Schnitt einschließlich Kontext darf höchstens 10 Sekunden umfassen.
transcript-cut-linked-refused = Dieser Schnitt kann verknüpfte Clips oder verbleibende Clipteile nicht erhalten.
transcript-cut-audio-failed = Die Hörprobe konnte nicht vorbereitet oder abgespielt werden. Prüfe die Quelle und die Audioausgabe.
transcript-cut-stale = Diese Prüfung ist nicht mehr aktuell. Öffne sie erneut über den ausgewählten Clip mit geprüfter Quelle.
transcript-word-selection-title = Originalwörter auswählen
transcript-word-selection-first = Aktuelles Wort als erstes markieren
transcript-word-selection-last = Aktuelles Wort als letztes markieren
transcript-word-selection-clear = Wortauswahl aufheben
transcript-word-selection-first-label = Erstes Wort: { $word }
transcript-word-selection-last-label = Letztes Wort: { $word }
transcript-word-selection-count = Ausgewählte Originalwörter: { $count }
transcript-word-selection-incomplete = Markiere ein erstes und ein letztes Wort in der ursprünglichen Reihenfolge.
transcript-word-selection-help = Dies wählt Originaltext aus und navigiert zu geschätzten Wortpositionen. Beide Schnittzeiten müssen weiterhin ausdrücklich festgelegt werden.
transcript-cut-preview-range = Manuellen Schnittbereich anzeigen
transcript-cut-clear-range = Schnittbereich-Vorschau aufheben
transcript-cut-pictures = Schnittbilder vorschauen
transcript-cut-pictures-clear = Bildvergleich schließen
transcript-cut-picture-before = Vor dem Schnitt
transcript-cut-picture-after = Nach dem geplanten Schnitt
transcript-cut-pictures-waiting = Quellbilder werden geladen…
transcript-cut-pictures-retiring = Bilddecoder werden geschlossen…
transcript-cut-pictures-unavailable = Bildvergleich nicht verfügbar. Quelldateien und Effekte prüfen.
transcript-cut-pictures-audio-reactive = Dieser stumme Bildvergleich unterstützt keine auf Audio reagierenden Kompositionen.
transcript-cut-pictures-time = Beide Bilder bei Timeline { $time }
transcript-cut-pictures-help = Stummer Vergleich von Original und Planung genau am manuell gesetzten Schnittanfang. Das Seitenverhältnis des Projektbilds bleibt erhalten.

lottie-animated-paints-help = Eine Farbänderung ersetzt die animierte Farbe im gesamten Clip. Zurücksetzen stellt die ursprüngliche Farbanimation wieder her.

cap-typewriter = Schreibmaschine
cap-typewriter-enable = Schreibmaschinenstil aktivieren
cap-typewriter-clear = Schreibmaschinenstil entfernen
cap-typewriter-help = Rein visuelle Zeichenenthüllung, ohne Wort- oder Sprachzeitmessung. Soft-/ASS-/SRT-/VTT-Untertitel bleiben statisch.
cap-slide-in = Seitlich einschieben
cap-slide-in-enable = Untertitel seitlich einschieben
cap-slide-in-clear = Seitliches Einschieben ausschalten
cap-motion = Auftritt
cap-motion-pop = Aufploppen
cap-motion-grow = Wachsen
cap-motion-bounce = Hüpfen
cap-motion-rise = Aufsteigen
cap-motion-duration = Auftrittsdauer (s)
cap-motion-exit = Auch beim Abgang
cap-motion-exit-no-room = Kein Platz für einen Abgang: Der Untertitel endet, bevor sein Auftritt fertig ist.
cap-motion-custom = Diese Bewegung behält das Timing einer Teilung, Kürzung oder Tempoänderung. Wenn du die Dauer änderst, beginnt der Auftritt neu am Anfang des Untertitels.

composition-silence-title = Stille im Kompositionsmix
composition-silence-scope = Analysiert den gesamten lokalen Audiomix der angezeigten Komposition nach dem Master, von 0 bis zum Inhaltsende. Alle ungemuteten gebundenen Quellen müssen bereit sein, auch weggetrimmte Gruppenquellen. Bei stiller Tonspur können Bilder weiter aktiv sein.
composition-silence-limits = Inhalt und genutzte Quellen ≤600s, ≤512 Clips, ≤128 Eingabedateien einschließlich Cursorlogs, ≤16 Gruppenebenen. Medien-/Gruppen-Pegelangleichung, Normalisierung und Klicktöne werden berücksichtigt. Logs zusammen ≤8MiB, ≤65.536 Klick-Downs und ≤65.536 expandierte Vorkommen. Ungültige/fehlende konfigurierte Logs sowie Mess-/Arbeitslimits führen zur Ablehnung.
composition-silence-minimum = Mix: Mindeststille (ms)
composition-silence-padding = Mix: beibehaltene Ränder (ms)
composition-silence-threshold = Mix: Schwelle (dB)
composition-silence-analyze = Kompositionsmix analysieren
composition-silence-cancel = Mixanalyse abbrechen
composition-silence-close = Mixprüfung schließen
composition-silence-pending = Gesamter lokaler Mix wird analysiert…
composition-silence-cancelled = Mixanalyse abgebrochen.
composition-silence-refused = Quellen-, DSP- oder Bereichsprüfung abgelehnt; es werden keine stillen Bereiche übernommen.
composition-silence-stale = Diese Kompositionsprüfung wurde geändert oder ist nicht mehr verfügbar. Mix erneut analysieren.
composition-silence-retiring = Warten auf das tatsächliche Ende des Mix-Tasks…
composition-silence-admission = Laufende Bearbeitung, Quellenanalyse und ausstehende Takes abschließen. Eine unterstützte, bereite, ungemutete Audiobindung ist nötig; Quellen-/DSP-Fehler sind keine Stille.
composition-silence-empty = Keine stillen Bereiche im lokalen Mix entsprechen diesen Einstellungen.
composition-silence-previous = Vorheriger Mixbereich
composition-silence-next = Nächster Mixbereich
composition-silence-select = Mix prüfen: { $start }–{ $end }
composition-silence-start = Mix-Schnittanfang (Sekunden)
composition-silence-end = Mix-Schnittende (Sekunden)
composition-silence-cut-scope = Ein ausdrücklicher Ripple-Schnitt entfernt diesen lokalen Bereich einschließlich Bildern und Untertiteln. Alle belegten Spuren und übergeordneten Gruppen müssen entsperrt sein. Quelldateien bleiben unverändert.
composition-silence-apply = Einen Kompositionsschnitt anwenden
composition-silence-locked = Vor dem Anwenden alle belegten Mixspuren und übergeordneten Gruppen entsperren.

composition-silence-batch-title = Eingeschlossene Kompositionsschnitte
composition-silence-batch-include = Aktuellen Mixschnitt einschließen/aktualisieren
composition-silence-batch-remove = Aktuellen Mixschnitt entfernen
composition-silence-batch-clear = Eingeschlossene Mixschnitte leeren
composition-silence-batch-apply = Geprüfte Mixschnitte anwenden
composition-silence-batch-count = { $count } von 64 Mixschnitten eingeschlossen
composition-silence-batch-row = Eingeschlossener Mixschnitt #{ $index }: { $start }–{ $end }
composition-silence-batch-empty = Mindestens einen aktuellen Mixbereich ausdrücklich einschließen.
composition-silence-batch-limit = Prüflimit erreicht: höchstens 64 Schnitte und begrenzte Metadatenarbeit. Weniger Schnitte einschließen oder Projektdaten reduzieren.
composition-silence-batch-overlap = Eingeschlossene Mixbereiche überlappen. Grenzen prüfen.
composition-silence-batch-source = Quellmetadaten geändert; Mix erneut analysieren. Eingeschlossene Schnitte bleiben bis zur Änderung oder Schließung der Prüfung erhalten.
composition-silence-batch-hint = Nur ausdrücklich eingeschlossene aktuelle Bereiche werden mit einer atomaren Ripple-Transaktion und einem Undo angewendet. Entwurfsmarkierungen ändern das Projekt nicht. Bilder/Untertitel können entfallen; alle belegten Spuren und Gruppen müssen entsperrt sein.

# Explicit visual Typewriter duration draft.
cap-typewriter-duration-edit = Schreibdauer festlegen…
cap-typewriter-duration = Schreibdauer (ms)
cap-typewriter-duration-apply = Schreibdauer anwenden
cap-typewriter-duration-cancel = Zeitentwurf verwerfen
cap-typewriter-duration-custom = Dieser Verlauf wurde bearbeitet oder zugeschnitten. Anwenden ersetzt ihn durch einen neuen linearen Verlauf.
cap-typewriter-duration-help = Null zeigt sofort den vollständigen Text. Die Schreibdauer darf höchstens der Untertiteldauer entsprechen.

transcript-draft-switch-title = Nicht übernommene Transkriptkorrektur
transcript-draft-switch-note = Diese Textkorrektur wurde noch nicht übernommen. Weiterbearbeiten oder diesen lokalen Entwurf ausdrücklich verwerfen und wechseln. Das gespeicherte Transkript bleibt unverändert.
transcript-draft-switch-keep = Weiterbearbeiten
transcript-draft-switch-discard = Entwurf verwerfen und wechseln
transcript-draft-switch-stale = Der angefragte Wechsel ist nicht mehr aktuell. Es wurde kein Entwurf verworfen.

transcript-previous-segment = Vorheriger Abschnitt
transcript-next-segment = Nächster Abschnitt
tutorial-duplicate-step = Schritt duplizieren

lottie-group-sample-unavailable = Diese Lottie-Gruppentransformation kann im aktuellen Quellframe nicht gerendert werden.

svg-gradient-help = Bearbeite jeden Verlaufsstopp als deckendes RGB. Zurücksetzen stellt nur diesen Stopp wieder her; Stopppositionen, Verlaufsgeometrie und Deckkraft bleiben unverändert.
svg-gradient-stop = { $paint }: Stopp { $number }

# Stored transcript caption append review; no source linkage.
transcript-caption-prepare = Als Untertitel prüfen…
transcript-caption-append-title = Geprüfte Untertitel anhängen
transcript-caption-append-help = Prüfe das gewählte Segment oder einen ausdrücklich markierten zusammenhängenden Bereich mit höchstens 64 Segmenten. Quellzeiten werden auf den Clip-Zuschnitt begrenzt und auf die lokale Zeitleiste abgebildet. Eingeschlossene Zeilen werden eigenständige manuelle Untertitel; vorhandene bleiben erhalten.
transcript-caption-append-apply = Eingeschlossene Untertitel anhängen
transcript-caption-append-close = Untertitelprüfung schließen
transcript-caption-append-count = { $included } von { $total } eingeschlossen
transcript-caption-append-include = Untertitel { $number } einschließen
transcript-caption-append-text = Text für Untertitel { $number }
transcript-caption-append-time = Untertitel { $number }: { $start }–{ $end }
transcript-caption-append-clipped = Dieses Quellintervall wurde auf den Clip-Zuschnitt begrenzt.
transcript-caption-append-preview = Vorschau für Untertitel { $number }
transcript-caption-append-stop-preview = Untertitelvorschau stoppen
transcript-caption-append-preview-help = Die stumme Vorschau zeigt die Komposition mit den eingeschlossenen Entwurfsuntertiteln an dieser Zeile. Das Projekt wird nicht bearbeitet.
transcript-caption-append-empty = Schließe mindestens eine geprüfte Zeile ein.
transcript-caption-append-stale = Quelle oder Editor haben sich geändert. Verifiziere die Quelle und bereite die Prüfung erneut vor.
transcript-caption-append-limit = Die Auswahl überschreitet die unterstützten Prüfgrenzen (höchstens 64 zusammenhängende Segmente).
transcript-caption-append-invalid-text = Eingeschlossene Zeilen benötigen nichtleeren wörtlichen Text innerhalb der unterstützten Textgrenze.
transcript-caption-append-invalid-range = Einige gewählte Quellzeiten lassen sich diesem Clip nicht sicher als Untertitel hinzufügen.
transcript-caption-append-preview-unavailable = Die Untertitelvorschau ist nicht verfügbar.
transcript-captions-preview-image = Stumme Kompositionsvorschau mit Entwurfsuntertiteln
transcript-captions-preview-waiting = Stumme Untertitelvorschau wird vorbereitet…
transcript-captions-preview-unavailable = Die Untertitelvorschau ist nicht verfügbar.

# Owning-composition camera motion blur.
fx-motion-include-camera = Kompositionskamera einbeziehen
fx-motion-camera-scope = Bezieht die Kamerabewegung der zugehörigen Komposition ein. Bei bewegter Kamera mit Bild-/3D-Übergängen können Vorschau oder Export verweigert werden; Videobewegungen und übergeordnete Kameras bleiben unverändert.
fx-motion-camera-unavailable = Die Bewegungsunschärfe mit Kompositionskamera kann dieses Bild nicht rendern. Deaktiviere die Kameraoption oder passe Kamera bzw. Cliptransformation an.
fx-motion-camera-transition-unavailable = Dieser Bild-/3D-Übergang mit bewegter Kamera lässt sich nicht mit Kompositionskamera-Unschärfe rendern. Deaktiviere die Kameraoption oder ändere den Übergang.
fx-motion-exclude-camera = Kompositionskamera ausschließen

fx-motion-camera-blur-note = Unschärfeübergänge unterstützen Kameraunschärfe nur, wenn Position, Skalierung und Drehung des Clips bei allen Abtastungen konstant bleiben.
fx-motion-include-content = Animierte Inhalte einbeziehen
fx-motion-exclude-content = Animierte Inhalte ausschließen
fx-motion-content-scope = Rendert den ganzen Clip zu jeder Belichtungsprobe neu: Deckkraft, Zuschnitt, Eckpunkte, einfache Übergänge, Cursor, Text- und Lottie-Animation sowie Bewegung in Gruppen. Videobilder bleiben das Bild am Abspielkopf, Bewegungen im Video bleiben also unverändert. Das Rendern kann bis zu neunmal länger dauern.

# Explicit offline HTML automation grant.
automation-grant-html = HTML-Ziel wählen…
automation-html-profile = HTML-Export: gesamtes Hauptprojekt, aktuelle Leinwand und Bildrate, H.264/AAC, Offline-ZIP mit Inhaltsverzeichnis, Fragen/Hotspots und zuschaltbaren Untertiteln.

# Explicit existing SCORM 1.2 Preview automation grant.
automation-grant-scorm-preview = SCORM-Preview-Ziel wählen…
automation-scorm-preview-profile = SCORM 1.2 Preview: gesamtes Hauptprojekt, aktuelle Leinwand und Bildrate, H.264/AAC und zuschaltbare Untertitel. XML-Kontrolldateien und tatsächliche LMS-Abnahme stehen noch aus.

# Explicit consent before leaving a source transcript correction.
transcript-leave-title = Nicht angewendete Transkriptkorrektur
transcript-leave-body = Diese Korrektur weiter bearbeiten oder vor dem Verlassen des aktuellen Projekts verwerfen.
transcript-leave-discard = Korrektur verwerfen und fortfahren

# Explicitly reset only the owned unapplied transcript text.
transcript-discard-correction = Nicht angewendeten Text verwerfen
transcript-discard-body = Diese lokale Textkorrektur verwerfen und zum gespeicherten geprüften Text zurückkehren?

automation-grant-frame-png = PNG-Einzelbildziel wählen…
automation-frame-png-profile = PNG-Einzelbild: Stammkomposition an der aktuellen pausierten Stamm-Abspielposition und in der aktuellen Bildgröße.


# Explicit one-file LUT approval and owned asynchronous preparation.
automation-choose-lut = LUT auswählen…
automation-lut-input = Freigegebene Clip-LUT
automation-lut-help = Prüfe diese lokale .cube-Datei (bis 16 MiB). Freigeben startet die Vorbereitung; erst nach erfolgreicher Prüfung steht eine einmalige Freigabe bereit. Abbrechen oder Schließen dieses Fensters widerruft ungenutzte Freigaben.
automation-lut-preparing = Freigegebene LUT wird vorbereitet… Abbrechen bleibt möglich.
automation-lut-ready = LUT bereit. Einmalige Freigabe: { $grant }
automation-lut-failed = LUT-Vorbereitung fehlgeschlagen. Erneut auswählen oder abbrechen.
automation-approve-lut = LUT freigeben
automation-cancel-lut = LUT-Freigabe abbrechen


# Explicit package metadata review before an opaque human-review grant.
automation-choose-color-effect = Farbpaket auswählen…
automation-color-effect-input = Benutzerdefiniertes Farbpaket prüfen
automation-color-effect-help = Auswählen liest nur diese lokale .ctfx-Deklaration (bis 16 KiB). Prüfe Name, Autor und Lizenz und erlaube dann einmalig das Öffnen der manuellen Prüfung. Metadaten bestätigen keine Veröffentlichungsrechte. Lokale Vorschau und Anwenden bleiben erforderlich.
automation-color-effect-preparing = Paketmetadaten werden vorbereitet… Abbrechen bleibt möglich.
automation-color-effect-ready = Paket bereit. Einmalige Prüffreigabe: { $grant }
automation-color-effect-failed = Paketvorbereitung fehlgeschlagen. Erneut auswählen oder abbrechen.
automation-approve-color-effect = Paketprüfung freigeben
automation-cancel-color-effect = Paketfreigabe abbrechen


automation-grant-audio-wav = WAV-Audioziel wählen…
automation-audio-wav-profile = Audio-WAV: gesamte Stamm-Zeitleiste aus Originalmedien; PCM16, 48 kHz, Stereo. RIFF-Grenze unter 4 GiB, davon 1 MiB für Header und Metadaten reserviert.


# Explicit host-approved fixed FLAC export destination.
automation-grant-audio-flac = Neues FLAC-Ziel freigeben…
automation-audio-flac-profile = Gesamte Hauptzeitleiste · FLAC · 48 kHz Stereo · geprüfte 36-Bit-Samplegrenze


# Fixed host-approved animated GIF export
automation-grant-animated-gif = Ziel für animiertes GIF wählen…
automation-animated-gif-profile = GIF: gesamtes Hauptprojekt, aktuelle Leinwand/Bildrate (GIF höchstens 25 fps), eingebrannte Untertitel, kein Ton/keine Kapitel. Geplante RGBA-Bildeingaben über 256 MiB werden abgelehnt; keine Grenze für den Gesamtspeicher.


automation-grant-audio-m4a = Ziel für M4A-Audio wählen…
automation-audio-m4a-profile = M4A-Audio: gesamte Hauptzeitleiste aus Originalmedien; AAC, 256 kbit/s, 48 kHz, Stereo. Verlustbehaftet; Codec-Verzögerung und Auffüllung gelten. Feste Dauergrenzen.
automation-grant-audio-mp3 = Ziel für MP3-Audio wählen…
automation-audio-mp3-profile = MP3-Audio: gesamte Hauptzeitleiste aus Originalmedien; 256 kbit/s, 48 kHz, Stereo. Verlustbehaftet; Codec-Verzögerung und Auffüllung gelten. Feste Dauer- und Metadatengrenzen.


# Fixed host-approved software WebM export
automation-grant-software-webm = Ziel für Software-WebM wählen…
automation-software-webm-profile = Software-WebM: gesamtes Hauptprojekt, aktuelle Leinwand/Bildrate, VP9 + Opus, eingebrannte Untertitel; ohne Kapitel. Verwendet die normale verlustbehaftete Vorgabe.


# Explicit host-approved ordinary software MKV export.
automation-grant-software-mkv = Neues MKV-Ziel freigeben…
automation-software-mkv-profile = Gesamte Hauptzeitleiste · Software H.264/AAC · aktuelle Bildgröße/FPS · Markerkapitel

# Fixed host-approved HEVC, AV1 and ProRes export presets.
automation-grant-fixed-video = Ziel für ein weiteres Videoformat wählen…
automation-fixed-video-profile = Software-Video: gesamtes Hauptprojekt, aktuelle Leinwand und Bildrate, { $format }.

# Import of a Scene Package project as a new project folder (behind a development switch).
project-import-title = Scene Package als Projekt importieren…
project-import-filter = Scene Package
project-import-note = Erstellt aus einem Scene Package einen neuen Projektordner. Die Medien werden von einem getrennten, abgeschotteten Prozess geprüft und kopiert. Das geöffnete Dokument bleibt unverändert, bis das neue Projekt fertig ist.
project-import-destination = Zielordner wählen…
project-import-name = Name des Projektordners
project-import-folder = Das Projekt wird erstellt in: { $folder }
project-import-start = Importieren
project-import-open = Projekt öffnen
project-import-idle = Paket wählen.
project-import-reading = Metadaten, Archiv und Dateihashes werden geprüft…
project-import-ready = Bericht lesen, Ort für den Projektordner wählen und anschließend importieren.
project-import-refused = Das Paket wird nicht importiert.
project-import-failed = Es wurde nichts importiert und nichts erstellt.
project-import-done = Projektordner erstellt: { $folder }
project-import-stage-staging = Paket wird entpackt…
project-import-stage-media = Medien werden geprüft und Bearbeitungskopien geschrieben…
project-import-stage-copies = Bearbeitungskopien werden überprüft…
project-import-stage-project = Projekt wird aufgebaut…
project-import-stage-publishing = Projektordner wird veröffentlicht…
project-import-accepted = Vom Profil für fertige Videos angenommen.
project-import-line-approximation = Angenähert: { $subject }
project-import-line-discarded = Nicht importiert: { $subject }
project-import-line-ignored = Ignorierte Erweiterungsdaten: { $subject }
project-import-line-synthetic = Synthetisches Medium: { $subject }
project-import-line-unreviewed = Nicht geprüft: { $subject }
project-import-note-sound-fades = Tonblenden werden als gerade Lautstärke-Keyframes gespeichert.
project-import-note-muted-items = Stummgeschaltete Elemente sind Clips mit Lautstärke null; ihre Verstärkung und ihre Blenden bleiben nicht erhalten.
project-import-note-caption-language = Die Sprache der Untertitel wird nicht gespeichert.
project-import-note-caption-placement = Untertitel, die das Paket tiefer setzt, als der Editor Text platzieren kann, stehen am unteren Bildrand.
project-import-media-report = Medienprüfung
project-import-left-behind = Konnte nicht entfernt werden: { $path }
project-import-issue-json = Das Manifest ist kein gültiges striktes JSON.
project-import-issue-sch-001 = Ein Wert im Manifest entspricht nicht dem Format.
project-import-issue-sch-002 = Das Manifest enthält ein Element, das diese Version des Formats nicht kennt.
project-import-issue-sch-003 = Dies ist kein Manifest eines Scene Package.
project-import-issue-ver-001 = Diese Hauptversion des Formats wird nicht unterstützt.
project-import-issue-ver-002 = Das Paket hat eine neuere Nebenversion. Was dieser Editor davon nicht kennt, wird ignoriert.
project-import-issue-sem = Das Manifest verletzt eine Regel des Formats.
project-import-issue-sem-note = Die Regeln des Formats haben hierzu einen Hinweis.
project-import-issue-sem-016 = Untertitel ohne Wortzeiten bleiben während der Einblendung statisch.
project-import-issue-sem-020 = Das Medium ist als KI-generiert angegeben.
project-import-issue-sem-022 = Eine Funktion ist angegeben, aber nicht verwendet, oder verwendet, aber nicht angegeben.
project-import-issue-sem-033 = Das Medium wird im Paket nirgends verwendet.
project-import-issue-rdr-001 = Das Paket verlangt eine Funktion, die dieser Import nicht unterstützt.
project-import-issue-rdr-002 = Eine optionale Funktion wird angenähert.
project-import-issue-rdr-003 = Eine optionale Funktion ist unbekannt. Was sie nutzt, fällt auf den Standard zurück.
project-import-issue-prf-001 = Dieser Import nimmt nur Scene Packages der Art „project“ an. Ein Paket anderer Art wird nicht weiter geprüft.
project-import-issue-prf-002 = Der Import kann dies nicht exakt darstellen; das Paket wird deshalb nicht importiert.
project-import-issue-prf-011-font = Für diese Paketschrift verwendet der Editor seine Standardschrift.
project-import-issue-prf-011-words = Untertiteltext und Einblendzeiten werden übernommen. Die Zeitangaben einzelner Wörter entfallen.
project-import-issue-prf-011-scenes = Die Szenengruppierung entfällt. Die Clips bleiben auf der Zeitleiste.
project-import-issue-prf-011-shots = Die Einteilung in Einstellungen entfällt. Die Clips bleiben auf der Zeitleiste.
project-import-issue-prf-011-tail = Die importierte Zeitleiste endet mit dem letzten Element. Der leere Nachlauf entfällt.
project-import-issue-zip = Das Archiv ist beschädigt oder entspricht nicht den Regeln des Formats.
project-import-issue-zip-07 = Die Dateien im Archiv stimmen nicht mit der Dateiliste des Manifests überein.
project-import-issue-med = Eine Mediendatei entspricht nicht den Angaben des Manifests oder den Regeln des Formats.
project-import-issue-med-004 = Die Mediendatei ist nicht so lang, wie das Manifest angibt.
project-import-issue-med-008 = Der Clip gibt nicht an, welche Farben er verwendet. BT.709 wird angenommen.
project-import-issue-med-013 = Die gemessene Bildrate weicht von der angegebenen ab.
project-import-issue-sbx-001 = Die abgeschottete Medienprüfung konnte nicht sicher ausgeführt werden.
project-import-issue-sbx-002 = Die Medienprüfung hat ihre Speichergrenze überschritten.
project-import-issue-sbx-003 = Die Medienprüfung hat ihre Zeitgrenze überschritten.
project-import-issue-sbx-004 = Die Medienprüfung endete ohne Ergebnis.
project-import-issue-sbx-005 = Eine Bearbeitungskopie ist nicht das, was angefordert wurde.
project-import-issue-sbx-006 = Für die Bearbeitungskopien ist nicht genug Speicherplatz frei: { $first } werden benötigt, { $second } sind frei.
project-import-issue-sbx-007 = Die Medienprüfung hat mehr Daten geschrieben, als die angegebenen Medien zulassen.
project-import-issue-io-read = Das Paket konnte nicht gelesen werden oder hat sich beim Lesen geändert.
project-import-issue-io-010 = Eine Datei des Pakets konnte nicht in den Arbeitsordner kopiert werden.
project-import-issue-io-011 = Das Ziel kann nicht verwendet werden: Es existiert bereits oder ist kein Ordnername.
project-import-issue-io-012 = Der Projektordner konnte nicht erstellt werden.
project-import-issue-limit = Das Paket überschreitet eine Grenze dieses Imports.
project-import-issue-cancelled = Abgebrochen.

# Windows application updates
action-check-for-updates = Nach Updates suchen
action-background-model = Modell für Hintergrundentfernung…
prefs-auto-check-updates = Beim Start automatisch nach Updates suchen
updates-checking = Suche nach Updates …
updates-available = Version { $version } ist verfügbar.
updates-open-release = Downloadseite öffnen
updates-current = Cinetake ist auf dem neuesten Stand.
updates-unconfigured = Für diesen Build ist keine Update-Quelle eingerichtet.
updates-failed = Die Suche nach Updates ist fehlgeschlagen. Versuche es später erneut.
updates-available-notice = Version { $version } ist verfügbar. Öffne Hilfe → Nach Updates suchen.
