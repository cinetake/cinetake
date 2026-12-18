## General application strings (Polish)

## Menus

menu-file = Plik
menu-edit = Edycja
menu-view = Widok
menu-clip = Klip
menu-export = Eksport
menu-help = Pomoc
menu-language = Język
menu-recent-projects = Ostatnie projekty
menu-no-recent = Brak ostatnich projektów
language-system = Domyślny systemowy ({ $language })

## Actions (menus, command palette, shortcuts)

action-new-project = Nowy projekt
action-open-project = Otwórz projekt…
action-save-project = Zapisz projekt
action-save-project-as = Zapisz projekt jako…
action-import-media = Importuj multimedia…
action-export = Eksportuj…
action-record = Nagrywaj
action-undo = Cofnij
action-redo = Ponów
action-cut = Wytnij
action-copy = Kopiuj
action-paste = Wklej
action-delete = Usuń
action-ripple-delete = Usuń z przesunięciem
action-split = Podziel w miejscu głowicy
action-select-all = Zaznacz wszystko
action-command-palette = Paleta poleceń…
action-preferences = Ustawienia…
action-toggle-properties = Panel właściwości
action-toggle-tools = Panel narzędzi
action-toggle-theme = Przełącz motyw jasny/ciemny
action-timeline-zoom-in = Powiększ oś czasu
action-timeline-zoom-out = Pomniejsz oś czasu
action-timeline-zoom-fit = Dopasuj oś czasu
action-play-pause = Odtwórz / Wstrzymaj
action-about = O programie { $app }
action-quit = Zakończ
action-add-marker = Dodaj znacznik
action-add-track = Dodaj ścieżkę
action-goto-start = Przejdź do początku
action-goto-end = Przejdź do końca
action-prev-frame = Poprzednia klatka
action-next-frame = Następna klatka
action-prev-edit-point = Poprzedni punkt cięcia
action-next-edit-point = Następny punkt cięcia
action-prev-marker = Poprzedni znacznik
action-next-marker = Następny znacznik
action-goto-time = Przejdź do czasu…
action-mark-in = Ustaw punkt początkowy
action-mark-out = Ustaw punkt końcowy
action-loop-playback = Odtwarzanie w pętli
action-nudge-left = Przesuń klipy w lewo
action-nudge-right = Przesuń klipy w prawo
goto-time-title = Przejdź do czasu
goto-time-hint = Wpisz czas, np. 1:23;15 (klatki), 1:23.500 lub 83 (sekundy).
goto-time-invalid = To nie jest prawidłowy czas.
goto-time-go = Przejdź
timeline-close-gap = Zamknij lukę
marker-copy-chapters = Kopiuj listę rozdziałów
marker-copy-chapters-hint = Kopiuje po jednym wierszu na każdy rozdział eksportu, np. „0:00 Wstęp”, do opisów filmów.
marker-chapters-copied = Skopiowano listę rozdziałów.
marker-chapters-short = Skopiowano listę rozdziałów. Wiele platform wideo pokazuje rozdziały tylko wtedy, gdy są co najmniej 3 i każdy trwa co najmniej 10 sekund.
marker-chapters-intro = Wstęp
action-shortcuts = Skróty klawiszowe

## Left tool tabs

tool-media = Multimedia
tool-library = Biblioteka
tool-annotations = Adnotacje
tool-transitions = Przejścia
tool-behaviors = Zachowania
tool-animations = Animacje
tool-cursor = Efekty kursora
tool-narration = Narracja głosowa
tool-audio-fx = Efekty dźwiękowe
tool-visual-fx = Efekty wizualne
tool-captions = Napisy

## Panels

panel-properties = Właściwości
panel-properties-empty = Zaznacz element na kanwie lub na osi czasu, aby edytować jego właściwości.
panel-coming-soon = To narzędzie pojawi się w jednej z kolejnych wersji.
panel-media-empty = Brak multimediów. Zaimportuj pliki, upuść je tutaj lub rozpocznij nagrywanie.
media-items-count = { $count ->
    [one] { $count } element
    [few] { $count } elementy
    [many] { $count } elementów
   *[other] { $count } elementu
}

## Media bin

media-drop-hint = Upuść pliki, aby je zaimportować
media-preview = Podgląd
media-remove = Usuń z listy multimediów
media-close-preview = Zamknij podgląd
media-analyzing = Analizowanie…
media-failed = Nie można zaimportować tego pliku
media-copy-refused = Ten plik nie jest kopią roboczą utworzoną podczas importu, dlatego nie zostanie otwarty. Kopia robocza zawiera obraz FFV1 lub 32-bitowy zmiennoprzecinkowy dźwięk PCM w kontenerze Matroska i nic więcej.
media-provenance-badge = AI
media-provenance-synthetic = Wygenerowane przez AI: { $reasons }
media-provenance-declared = Zadeklarowane jako niewygenerowane przez AI
media-provenance-unknown = Pochodzenie nie zostało podane
media-provenance-by-generator = Podane przez program { $name }
media-provenance-by-user = Podane przez: { $name }
media-provenance-segments = Informacja dotyczy fragmentów pliku (liczba: { $count }).
media-path-unstorable = Nazwa pliku lub nazwa folderu zawiera znaki, których projekt nie może zapisać. Zmień nazwę i spróbuj ponownie.
dialog-filter-media = Pliki multimedialne
dialog-filter-all = Wszystkie pliki
canvas-preview-title = Podgląd: { $name }

## Toolbar

toolbar-record = Nagrywaj
toolbar-export = Eksportuj
toolbar-untitled = Projekt bez nazwy
toolbar-unsaved = Niezapisane zmiany

## Canvas

canvas-zoom-fit = Dopasuj
canvas-empty-hint = Przeciągnij multimedia na oś czasu, aby rozpocząć edycję.
canvas-mode-select = Zaznaczanie
canvas-mode-pan = Przesuwanie
canvas-mode-crop = Kadrowanie
canvas-zoom = Powiększenie

## Timeline

timeline-track = Ścieżka { $index }
timeline-empty-hint = Upuść tutaj multimedia, aby rozpocząć edycję.
timeline-lock-track = Zablokuj ścieżkę
timeline-hide-track = Ukryj ścieżkę
timeline-mute-track = Wycisz ścieżkę
timeline-magnetic = Ścieżka magnetyczna
timeline-snapping = Przyciąganie
timeline-zoom = Powiększenie osi czasu
timeline-range-start = Początek zakresu
timeline-range-end = Koniec zakresu

## Command palette

palette-placeholder = Wpisz polecenie…
palette-no-results = Brak pasujących poleceń

## Preferences

prefs-title = Ustawienia
prefs-general = Ogólne
prefs-language = Język
prefs-theme = Motyw
theme-dark = Ciemny
theme-light = Jasny
theme-system = Zgodnie z systemem
prefs-close = Zamknij

## About

about-title = O programie { $app }
about-version = Wersja { $version }
about-companion = Aplikacja towarzysząca: { $name }, studio wideo z AI, z którego { $app } importuje pakiety scen.
about-license = Wolne oprogramowanie na licencji GNU General Public License w wersji 3.0 lub późniejszej.
about-ffmpeg = Korzysta z bibliotek projektu FFmpeg (ffmpeg.org) na licencji GNU GPL v3.
about-disclaimer = { $app } jest niezależnym projektem open source. Nie jest powiązany z żadnym producentem komercyjnego oprogramowania do nagrywania ekranu ani przez niego wspierany.
about-notice = Licencje komponentów innych firm znajdują się w pliku NOTICE.

## Dialogs and status

dialog-ok = OK
dialog-cancel = Anuluj
dialog-yes = Tak
dialog-no = Nie
status-ready = Gotowy

## Projects and editing

dialog-unsaved-title = Niezapisane zmiany
dialog-unsaved-body = Czy zapisać zmiany w „{ $name }”?
dialog-save = Zapisz
dialog-dont-save = Nie zapisuj
close-stopping-work = Zatrzymywanie trwającego eksportu lub rozpoznawania mowy przed zamknięciem… Zamknij ponownie, aby zakończyć natychmiast; niedokończone pliki mogą wtedy pozostać.
dialog-filter-project = Projekt { $app }
error-open-project = Nie można otworzyć projektu: { $error }
error-save-project = Nie można zapisać projektu: { $error }
error-autosave = Autozapis nie powiódł się, więc w razie awarii niezapisane zmiany mogą zostać utracone. Zapisz projekt, aby je zachować. ({ $error })
recover-title = Odzyskaj niezapisaną pracę
recover-body = Znaleziono niezapisaną pracę z poprzedniej sesji programu { $app }.
recover-open = Odzyskaj
recover-discard = Odrzuć
edit-error-overlap = W tym miejscu jest za mało miejsca.
edit-error-locked = Ścieżka jest zablokowana.
edit-error-source = Materiał źródłowy jest za krótki.
edit-error-generic = Tej zmiany nie można wprowadzić.
edit-error-clipboard-media = Skopiowany klip odwołuje się do brakującego lub niejednoznacznego elementu multimedialnego.
edit-error-clipboard-matte = Skopiuj ścieżkę maski razem z klipem albo wklej go na pierwotnej osi czasu.
media-in-use = Ten plik multimedialny jest używany na osi czasu.
media-missing = { $count ->
    [one] Brakuje { $count } pliku multimedialnego.
    [few] Brakuje { $count } plików multimedialnych.
    [many] Brakuje { $count } plików multimedialnych.
   *[other] Brakuje { $count } pliku multimedialnego.
}
cursor-data-missing = { $count ->
    [one] Brakuje { $count } pliku danych kursora: wskaźnik myszy nie jest wyświetlany.
    [few] Brakuje { $count } plików danych kursora: wskaźnik myszy nie jest wyświetlany.
    [many] Brakuje { $count } plików danych kursora: wskaźnik myszy nie jest wyświetlany.
   *[other] Brakuje { $count } pliku danych kursora: wskaźnik myszy nie jest wyświetlany.
}
media-add-to-timeline = Dodaj do osi czasu w miejscu głowicy
timeline-insert-track-above = Wstaw ścieżkę powyżej
timeline-insert-track-below = Wstaw ścieżkę poniżej
timeline-remove-track = Usuń ścieżkę
clip-detach-audio = Rozdziel wideo i dźwięk
marker-remove = Usuń znacznik
prop-clip = Klip
prop-name = Nazwa
prop-source = Źródło
prop-start = Początek
prop-duration = Czas trwania
prop-media-in = Punkt początkowy w materiale
prop-track = Ścieżka
prop-selected-clips = { $count ->
    [one] Zaznaczono { $count } klip
    [few] Zaznaczono { $count } klipy
    [many] Zaznaczono { $count } klipów
   *[other] Zaznaczono { $count } klipu
}

## Clip properties and canvas

prop-transform = Przekształcenie
prop-scale = Skala
prop-rotation = Obrót
prop-opacity = Krycie
prop-crop = Kadrowanie
prop-crop-left = Z lewej
prop-crop-top = Z góry
prop-crop-right = Z prawej
prop-crop-bottom = Z dołu
prop-audio = Dźwięk
prop-volume = Głośność
prop-keyframe-add = Dodaj klatkę kluczową w miejscu głowicy
prop-keyframe-remove = Usuń klatkę kluczową w miejscu głowicy
prop-reset = Resetuj właściwości
canvas-no-gpu = Podgląd GPU jest niedostępny

## Export

action-export-frame = Eksportuj klatkę jako obraz…
export-title = Eksport
export-format = Format
export-file = Plik
export-browse = Przeglądaj…
export-size = Rozmiar
export-size-project = Rozmiar projektu
export-fps = Liczba klatek na sekundę
export-fps-project = Projekt
export-quality = Jakość
quality-best = Najlepsza
quality-high = Wysoka
quality-medium = Średnia
quality-small = Mały plik
export-hardware = Kodowanie sprzętowe
export-hardware-none = Programowe
export-range = Zakres
export-range-all = Cała oś czasu
export-range-selection = Zaznaczenie
export-chapters = Znaczniki jako rozdziały
export-start = Eksportuj
export-running = Eksportowanie…
export-progress = Klatka { $done } z { $total } · pozostało ok. { $remaining }
export-done = Eksport zakończony
export-open-folder = Pokaż w folderze
export-failed = Eksport nie powiódł się
export-failed-detail = Eksport nie powiódł się: { $error }
export-frame-done = Zapisano klatkę: { $path }
preset-mp4-h264 = MP4 – H.264 (największa zgodność)
preset-mp4-hevc = MP4 – H.265/HEVC (mniejsze pliki)
preset-mp4-av1 = MP4 – AV1 (najmniejsze pliki)
preset-webm = WebM – VP9 + Opus (internet)
preset-prores = MOV – ProRes 422 HQ (dalsza edycja)
preset-gif = Animowany GIF
preset-m4a = Tylko dźwięk – M4A (AAC)
preset-mp3 = Tylko dźwięk – MP3
preset-wav = Tylko dźwięk – WAV (bez kompresji)

## Recorder

recorder-title = Nowe nagranie
recorder-source = Nagrywaj
source-display = Ekran
source-window = Okno
source-region = Obszar
recorder-pick-window = Wybierz okno…
recorder-source-title = Wybierz źródło nagrania
recorder-full-screen = Cały ekran
recorder-on-desktop = Wybierz na pulpicie
recorder-source-refresh = Odśwież podgląd
recorder-source-empty = Brak dostępnych źródeł. Otwórz okno i odśwież podgląd.
recorder-window-hint = Kliknij, aby wybrać · Tab zmienia okno · Enter zatwierdza · Esc anuluje
recorder-window-display = Nie można wyświetlić tego układu ekranów. Sprawdź ustawienia wyświetlania.
recorder-window-error = Nie można wybrać okna: { $error }
recorder-pick-display = Wybierz ekran…
recorder-choose-device = Wybierz urządzenie…
recorder-saved-device-unavailable = Zapisane urządzenie jest niedostępne
recorder-region-size = Rozmiar
recorder-region-custom = Niestandardowy
recorder-audio = Dźwięk
recorder-mic = Mikrofon
recorder-default-device = Urządzenie domyślne
recorder-no-mic = Nie znaleziono mikrofonu
recorder-system-audio = Dźwięk systemowy
recorder-options = Opcje
recorder-fps = Liczba klatek na sekundę
recorder-fps-output-help = Liczba klatek na sekundę na wyjściu. Ekran może dostarczać mniej odrębnych klatek.
recorder-fps-requested = Wyjście { $fps } kl./s · zażądano odstępu między klatkami
recorder-fps-output-only = Wyjście { $fps } kl./s · systemowy odstęp między klatkami
recorder-countdown = Odliczanie (3 s)
recorder-remote-visible = Pokazuj pasek nagrywania podczas dostępu zdalnego
recorder-remote-visible-help = Odliczanie i elementy sterujące pozostają widoczne podczas udostępniania ekranu. Mogą też pojawić się w nagraniu.
recorder-keystrokes = Rejestruj naciśnięcia klawiszy
recorder-keystrokes-privacy = Rejestruje naciskane klawisze (aby można je było pokazać w filmie). Wpisywane hasła również są rejestrowane.
recorder-hotkeys = F9 wstrzymuje lub wznawia, F10 zatrzymuje. Pasek nagrywania nie jest widoczny w nagraniu.
recorder-start = Rozpocznij nagrywanie
recorder-starting-in = Nagrywanie rozpocznie się za { $seconds }…
recorder-pause = Wstrzymaj
recorder-resume = Wznów
recorder-stop = Zatrzymaj
recorder-discard = Odrzuć nagranie
recorder-failed = Nagrywanie nie powiodło się: { $error }
recorder-failed-partial = Nagrywanie przerwane: { $error }. Dotychczasowe nagranie znajduje się w { $path }.
recorder-discard-confirm = Odrzucić?
recorder-hotkey-unavailable = Skrót { $key } jest niedostępny (prawdopodobnie używa go inna aplikacja).

## Annotations

annotations-callouts = Objaśnienia
annotations-shapes = Kształty
annotations-arrows = Strzałki i linie
annotations-effects = Rozmycie i wyróżnienie
annotations-favorites = Ulubione
annotations-hint = Kliknij, aby dodać w miejscu głowicy, lub przeciągnij na oś czasu.
annotations-no-favorites = Brak ulubionych. Zaznacz adnotację i wybierz „Dodaj do ulubionych” w jej właściwościach.
annotations-remove-favorite = Usuń z ulubionych
annotations-add-favorite = Dodaj do ulubionych
annotations-favorite-added = Dodano do ulubionych.
annotation-sample-text = Twój tekst
annotation-sample-title = Tytuł
annotation-text = Tekst
annotation-arrow = Strzałka
annotation-line = Linia
shape-rectangle = Prostokąt
shape-rounded = Zaokrąglony prostokąt
shape-ellipse = Elipsa
shape-triangle = Trójkąt
shape-bubble = Dymek
effect-blur = Rozmycie
effect-pixelate = Pikselizacja
effect-highlight = Wyróżnienie
effect-spotlight = Reflektor
line-end-none = Brak
line-end-arrow = Strzałka
line-end-dot = Kropka
font-default = Domyślna (bezszeryfowa)
prop-text = Tekst
prop-add-text = Dodaj tekst
prop-font = Czcionka
prop-font-size = Rozmiar
prop-bold = Pogrubienie
prop-italic = Kursywa
prop-align = Wyrównanie
prop-outline = Obrys
prop-dashed = Przerywana
prop-style = Styl
prop-fill = Wypełnienie
prop-border = Obramowanie
prop-line = Linia
prop-line-start = Początek
prop-line-end = Koniec
prop-corner-radius = Promień narożników
prop-shadow = Cień
prop-shadow-blur = Rozmycie cienia
prop-shadow-distance = Odległość cienia
prop-effect = Efekt
prop-effect-type = Typ
prop-blur-radius = Promień
prop-block-size = Rozmiar bloku
prop-strength = Siła
prop-dimming = Przyciemnienie
prop-feather = Miękka krawędź
prop-effect-shape = Kształt
prop-color = Kolor
prop-size = Rozmiar
prop-width = Szerokość
prop-height = Wysokość

## Transitions

transitions-hint = Kliknij, aby dodać na obu końcach zaznaczonych klipów, lub przeciągnij na krawędź klipu. Stykające się klipy otrzymują jedno wspólne przejście.
transitions-direction = Kierunek
transitions-duration = Długość
transitions-start = Początek
transitions-end = Koniec
transitions-select-clips = Najpierw zaznacz co najmniej jeden klip.
transition-none = Brak
transition-fade = Przenikanie
transition-fade-black = Przez czerń
transition-fade-white = Przez biel
transition-slide = Wsuwanie
transition-push = Wypychanie
transition-wipe = Wymazywanie
transition-zoom = Powiększenie
direction-left = W lewo
direction-right = W prawo
direction-up = W górę
direction-down = W dół
prop-transitions = Przejścia

## Cursor effects

cursor-hint = Efekty dla nagranego kursora w zaznaczonych klipach nagrania.
cursor-select-recording = Najpierw zaznacz klip nagrania z danymi kursora.
cursor-highlight = Wyróżnienie
cursor-spotlight = Reflektor
cursor-magnify = Lupa
cursor-clicks = Pierścienie kliknięć
cursor-smooth = Płynny ruch
cursor-larger = Większy kursor
cursor-hide = Ukryj kursor
cursor-show = Pokaż kursor
cursor-size = Rozmiar kursora
cursor-smoothing = Wygładzanie
cursor-left-click = Lewy przycisk
cursor-right-click = Prawy przycisk
prop-cursor = Kursor

## Zoom and pan

zoom-hint = Przesuń ramkę lub zmień jej rozmiar, aby wybrać, co pokazuje zaznaczony klip. Zmiana jest animowana od miejsca głowicy.
zoom-select-clip = Zaznacz klip na osi czasu, aby go powiększyć.
zoom-duration = Animacja
zoom-fit = Dopasuj
zoom-remove = Usuń powiększenie i przesunięcie
zoom-auto = Powiększanie przy kliknięciach
zoom-auto-hint = Powiększa obraz w miejscach kliknięć podczas nagrania, a następnie go oddala. Zastępuje powiększenie i przesunięcie tego klipu.
zoom-level = Poziom powiększenia
zoom-auto-apply = Utwórz powiększenia z kliknięć
zoom-auto-none = Nagranie nie zawiera kliknięć w tym klipie.
zoom-auto-done = { $count ->
    [one] Utworzono jedno powiększenie.
    [few] Utworzono { $count } powiększenia.
    [many] Utworzono { $count } powiększeń.
   *[other] Utworzono { $count } powiększenia.
}

## Phase 8: fx

visual-fx-hint = Kliknij, aby dodać efekt do zaznaczonych klipów, lub przeciągnij go na klip na osi czasu.
visual-fx-select-clips = Najpierw zaznacz co najmniej jeden klip wideo, obrazu lub koloru.
visual-fx-effects = Efekty
visual-fx-looks = Style kolorystyczne
visual-fx-chroma-key = Kluczowanie koloru
visual-fx-chroma-key-hint = Usuwa zielone lub niebieskie tło
visual-fx-color = Korekcja kolorów
visual-fx-color-hint = Jasność, kontrast, nasycenie, temperatura
visual-fx-lut = Filtr LUT
visual-fx-lut-hint = Gradacja kolorów z pliku .cube
visual-fx-mask = Maska
visual-fx-mask-hint = Pokazuje tylko część klipu
visual-fx-corners = Zaokrąglone narożniki
visual-fx-corners-hint = Zaokrągla narożniki klipu
visual-fx-border = Obramowanie
visual-fx-border-hint = Linia wzdłuż krawędzi klipu
visual-fx-shadow = Cień rzucany
visual-fx-shadow-hint = Miękki cień za klipem
visual-fx-glow = Poświata
visual-fx-glow-hint = Kolorowy blask wokół klipu
visual-fx-device-frame = Ramka urządzenia
visual-fx-device-frame-hint = Pokazuje klip na laptopie, telefonie lub w przeglądarce
color-preset-vivid = Żywy
color-preset-warm = Ciepły
color-preset-cool = Chłodny
color-preset-mono = Czarno-biały
color-preset-faded = Wyblakły
color-preset-dramatic = Dramatyczny
prop-visual-fx = Efekty wizualne
visual-fx-add = Dodaj
visual-fx-none = Brak efektów wizualnych. Dodaj efekt tutaj lub za pomocą narzędzia „Efekty wizualne”.
visual-fx-remove = Usuń efekt
visual-fx-reset = Przywróć wartości domyślne
fx-look = Styl
fx-look-custom = Niestandardowy
fx-brightness = Jasność
fx-contrast = Kontrast
fx-saturation = Nasycenie
fx-temperature = Temperatura
fx-gamma = Gamma
fx-lut-file = Plik
fx-lut-choose = Wybierz…
fx-lut-dialog = Wybierz plik LUT
fx-lut-filter = LUT Cube
fx-lut-info = LUT 3D, { $size }×{ $size }×{ $size }
fx-lut-error-missing = Brak pliku LUT.
fx-lut-error-read = Nie można odczytać pliku LUT.
fx-lut-error-1d = Tablice LUT 1D nie są obsługiwane. Wybierz LUT 3D.
fx-lut-error-no-size = To nie jest LUT 3D: brak LUT_3D_SIZE.
fx-lut-error-too-large = Liczba punktów na bok w tablicy LUT wynosi { $size }; obsługiwane jest maksymalnie 65.
fx-lut-error-too-small = Rozmiar LUT { $size } jest za mały.
fx-lut-error-syntax = Nie można odczytać wiersza { $line } pliku LUT.
fx-lut-error-count = { $found ->
    [one] Tablica LUT ma jeden wpis zamiast { $expected }.
    [few] Tablica LUT ma { $found } wpisy zamiast { $expected }.
    [many] Tablica LUT ma { $found } wpisów zamiast { $expected }.
   *[other] Tablica LUT ma { $found } wpisu zamiast { $expected }.
}
fx-lut-error-domain = W tablicy LUT wartość DOMAIN_MIN nie jest mniejsza niż DOMAIN_MAX.
fx-key-color = Kolor kluczowania
fx-key-green = Zielony
fx-key-blue = Niebieski
fx-tolerance = Tolerancja
fx-softness = Miękkość
fx-despill = Usuń przebarwienie
fx-mask-shape = Kształt
fx-mask-position = Położenie
fx-invert = Odwróć
fx-offset = Przesunięcie
fx-blur = Rozmycie
fx-radius = Promień
fx-intensity = Intensywność
fx-device = Urządzenie
fx-device-laptop = Laptop
fx-device-monitor = Monitor
fx-device-phone = Telefon
fx-device-tablet = Tablet
fx-device-browser = Okno przeglądarki
fx-finish = Wykończenie
fx-finish-dark = Ciemne
fx-finish-light = Jasne

## Phase 8: scene

backgrounds-title = Tła
backgrounds-hint = Kliknij, aby dodać tło w miejscu głowicy, za wszystkimi innymi klipami.
background-gradient = Gradient
background-radial = Promienisty
background-flow = Przepływ
background-waves = Fale
background-stripes = Paski
background-bokeh = Bokeh
prop-background = Tło
prop-pattern = Wzór
prop-colors = Kolory
prop-speed = Prędkość
prop-pattern-size = Rozmiar wzoru
prop-angle = Kąt
prop-project = Projekt
prop-canvas = Kanwa
prop-frame-rate = Liczba klatek na sekundę
prop-canvas-color = Kolor tła
prop-watermark = Znak wodny
watermark-add = Dodaj znak wodny…
watermark-show = Pokaż
watermark-image = Obraz
watermark-choose = Wybierz…
watermark-position = Położenie
watermark-margin = Margines
watermark-missing = Nie znaleziono pliku obrazu, więc znak wodny nie jest wyświetlany.
watermark-remove = Usuń znak wodny
anchor-top-left = Lewy górny róg
anchor-top-right = Prawy górny róg
anchor-bottom-left = Lewy dolny róg
anchor-bottom-right = Prawy dolny róg
anchor-center = Środek
dialog-filter-images = Obrazy

## Phase 8: audio

audio-fx-hint = Kliknij, aby zastosować do zaznaczonych klipów z dźwiękiem. Ich ustawienia znajdują się w panelu właściwości.
audio-select-clips = Najpierw zaznacz co najmniej jeden klip z dźwiękiem.
audio-noise-removal = Usuwanie szumów
audio-leveling = Wyrównanie głośności
audio-normalize = Normalizacja
audio-compressor = Kompresor
audio-limiter = Limiter
audio-fade-in = Narastanie
audio-fade-out = Zanikanie
audio-ducking = Ściszanie przy mowie
audio-remove-effect = Usuń efekt
audio-no-effects = Brak efektów dźwiękowych. Dodaj je na karcie „Efekty dźwiękowe”.
audio-amount = Siła
audio-target = Wartość docelowa
audio-peak = Szczyt
audio-threshold = Próg
audio-ratio = Współczynnik
audio-knee = Kolano
audio-attack = Atak
audio-release = Zwolnienie
audio-makeup = Wzmocnienie kompensujące
audio-ceiling = Pułap
audio-equalizer = Korektor głosu
audio-eq-high-pass = Filtr dudnienia
audio-eq-high-pass-hint = Usuwa niskie dudnienie, takie jak odgłosy trzymania sprzętu, wiatr czy ruch uliczny, poniżej częstotliwości odcięcia.
audio-eq-cutoff = Częstotliwość odcięcia
audio-eq-low = Niskie (200 Hz)
audio-eq-mid = Średnie
audio-eq-mid-frequency = Częstotliwość średnich
audio-eq-high = Wysokie (8 kHz)
audio-channels = Kanały
audio-channels-hint = Które kanały wejściowe klip odtwarza po lewej i po prawej stronie, np. gdy mikrofon nagrano tylko na jednym kanale.
audio-channels-stereo = Stereo
audio-channels-left = Lewy na oba
audio-channels-right = Prawy na oba
audio-channels-mono = Miks mono
audio-measuring = Pomiar…
audio-measured = Zmierzono { $value }, wzmocnienie { $gain }
audio-unmeasurable = Zbyt cichy lub zbyt krótki do pomiaru.
audio-envelope-hint = Głośność: przeciągnij, aby zmienić, kliknij dwukrotnie, aby dodać punkt.
audio-remove-point = Usuń punkt głośności
timeline-track-volume = Głośność ścieżki
timeline-ducking = Ściszaj tę ścieżkę, gdy na innych ścieżkach słychać mowę (kliknij prawym przyciskiem, aby zmienić ustawienia)
ducking-depth = Ściszenie

## Phase 8: capture

recorder-camera = Kamera
recorder-webcam = Kamera internetowa
recorder-no-camera = Nie znaleziono kamery
recorder-webcam-resolution = Rozdzielczość
recorder-webcam-default = Ustawienie domyślne kamery
recorder-webcam-starting = Uruchamianie kamery…
recorder-webcam-error = Kamera niedostępna: { $error }
recorder-webcam-failed = Nagrywanie z kamery internetowej zostało przerwane: { $error }. Nagranie ekranu jest kompletne.
narration-hint = Odtwarza oś czasu od miejsca głowicy, jednocześnie nagrywając dźwięk z mikrofonu. Narracja trafia na wolną ścieżkę w miejscu, w którym się zaczęła. Wstrzymanie odtwarzania kończy nagrywanie.
narration-microphone = Mikrofon
narration-no-mic = Nie znaleziono mikrofonu. Podłącz mikrofon, a następnie odśwież listę.
narration-refresh = Odśwież urządzenia
narration-level = Poziom wejściowy
narration-mute = Wycisz oś czasu podczas nagrywania
narration-start = Nagraj narrację
narration-stop = Zatrzymaj narrację
narration-recording = Nagrywanie { $time }
narration-failed = Nie udało się nagrać narracji: { $error }
narration-empty = Nic nie zostało nagrane.

## Phase 8 fixes: capture

recorder-webcam-automatic = Automatycznie (do Full HD)
recorder-webcam-stopped-live = Kamera internetowa przestała działać: { $error }. Nagrywanie ekranu trwa nadal.
webcam-error-not-found = nie znaleziono kamery
webcam-error-disconnected = kamera została odłączona
webcam-error-no-picture = kamera nie przekazała obrazu
webcam-error-stopped = kamera przestała przesyłać obraz
webcam-error-unsupported = kamera nie oferuje formatu obrazu, który można nagrać
webcam-error-faulty = kamera zgłosiła błąd
webcam-error-unavailable = nie zainstalowano składników multimedialnych systemu wymaganych przez kamery
webcam-error-encoder-stopped = koder kamery internetowej nieoczekiwanie przestał działać
effect-files-missing = { $count ->
    [one] Brakuje { $count } pliku efektu (tablicy kolorów LUT lub znaku wodnego): efekt jest pomijany.
    [few] Brakuje { $count } plików efektów (tablic kolorów LUT lub znaku wodnego): efekty są pomijane.
    [many] Brakuje { $count } plików efektów (tablic kolorów LUT lub znaku wodnego): efekty są pomijane.
   *[other] Brakuje { $count } pliku efektów (tablic kolorów LUT lub znaku wodnego): efekty są pomijane.
}

## Phase 8 fixes: audio

prop-reset-hint = Resetuje położenie, skalę, obrót, krycie, kadrowanie i głośność. Efekty, narastanie i zanikanie dźwięku oraz przejścia pozostają bez zmian.

## Phase 8 fixes: scene

watermark-unreadable = Nie można odczytać pliku obrazu, więc znak wodny nie jest wyświetlany.

## Clip speed and freeze frames

action-freeze-frame = Wstaw stopklatkę w miejscu głowicy
action-speed-up = Szybciej
action-slow-down = Wolniej
action-normal-speed = Normalna prędkość
action-hold-first-frame = Zamroź pierwszą klatkę
action-hold-last-frame = Zamroź ostatnią klatkę
key-ctrl = Ctrl
speed-normal = Normalna
speed-custom = Niestandardowa…
speed-fit = Dopasuj do
speed-fit-hint = Zmienia prędkość tak, aby klip trwał tyle. Zakres materiału pozostaje bez zmian.
speed-plays = Odtwarza { $media } materiału w czasie { $length }
speed-linked = Połączone klipy na innych ścieżkach zmieniają się razem z nim.
speed-extreme-hint = Przy tej prędkości trudno zrozumieć mowę.
speed-silence-audio = Wycisz dźwięk
speed-badge-hint = Prędkość { $speed } · kliknij, aby zmienić
speed-drag = { $speed } · { $length }
speed-of-range = Prędkość zakresu
speed-range-faster = { $factor }× szybciej
speed-range-slower = { $factor }× wolniej
audio-keep-pitch = Zachowaj wysokość tonu
audio-keep-pitch-hint = Głosy zachowują naturalną wysokość, gdy klip jest odtwarzany szybciej lub wolniej. Wyłączone: wysokość zmienia się wraz z prędkością.
audio-pitch = Wysokość tonu
audio-pitch-hint = Przesuwa wysokość tonu o półtony bez zmiany prędkości
audio-semitones = { $value } półt.
timeline-edge-hint = Przeciągnij, aby przyciąć. { $key }+przeciągnięcie zmienia prędkość.
timeline-extend-hint = Przeciągaj dalej, aby zamrozić klatkę
timeline-media-end = Koniec materiału
timeline-still-edge-hint = Przeciągnij, aby zmienić czas trwania stopklatki. Kolejne klipy przesuną się razem z nią.
timeline-freeze = Stopklatka
prop-freeze = Stopklatka
prop-freeze-frame = Pokazuje materiał w punkcie { $time }
freeze-no-video = Pod głowicą nie ma wideo, z którego można zrobić stopklatkę.
edit-error-speed = Klipy mogą być odtwarzane z prędkością od 0,1× do 10× normalnej.

## Freeze region

visual-fx-freeze = Zamrożony obszar
visual-fx-freeze-hint = Zatrzymuje część obrazu, np. aby ukryć powiadomienia
fx-freeze-frame = Zamrożona klatka
fx-freeze-use-playhead = Użyj klatki w miejscu głowicy
fx-freeze-edit = Edytuj na kanwie
fx-freeze-edit-hint = Przeciągnij obszar lub jego uchwyty na kanwie; Shift zachowuje proporcje, Esc kończy edycję
fx-freeze-video-only = Zamrożony obszar wymaga klipu wideo.


# Additional editor and recording translations.
cursor-image = Obraz kursora
cursor-image-original = Zarejestrowany kształt
cursor-image-arrow = Strzałka geometryczna
cursor-image-ring = Wskaźnik pierścieniowy
cursor-image-crosshair = Celownik
cursor-image-custom = Własny obraz
cursor-image-choose = Wybierz obraz kursora…
cursor-image-files = Obrazy kursora
cursor-hotspot-x = Punkt aktywny X
cursor-hotspot-y = Punkt aktywny Y
cursor-image-fallback = Obraz kursora jest niedostępny. Używany jest zarejestrowany kształt.
cursor-edit-path = Edytuj ścieżkę kursora
cursor-edit-done = Zakończ edycję ścieżki kursora
cursor-edit-hint = Zaznacz lub przeciągnij punkt. Czasy odnoszą się do oryginalnego nagrania. Wybierz dwa punkty, aby wyprostować odcinek.
cursor-edit-unavailable = Ten klip nie zawiera czytelnych danych ruchu kursora.
cursor-edit-limit = Ta edycja kursora przekracza obsługiwane limity współrzędnych, czasu lub liczby punktów.
cursor-point-row = Punkt w { $time } s
cursor-point-handle = Uchwyt kursora w { $time } s
cursor-point-x = Punkt kursora X
cursor-point-y = Punkt kursora Y
cursor-delete-point = Usuń punkt kursora
cursor-segment-start = Rozpocznij odcinek tutaj
cursor-straighten = Wyprostuj do zaznaczonego punktu
cursor-reset-path = Zresetuj ścieżkę kursora
replace-title = Zastąp multimedia…
replace-media-files = Pliki multimedialne
replace-missing = Brak: { $name }
replace-relink = Znajdź plik…
replace-explanation = Wszystkie wystąpienia tych multimediów zachowają edycje, efekty i czasy. Krótsze pliki lub pliki bez wymaganych strumieni zostaną odrzucone.
replace-probing = Analizowanie pliku zastępczego…
replace-cursor-title = Dane kursora z nagrania — wybierz sposób postępowania:
replace-cursor-keep = Zachowaj bieżące dane kursora
replace-cursor-remove = Usuń dane kursora
replace-cursor-adjacent = Użyj pasujących danych kursora obok pliku zastępczego
replace-apply = Zastosuj zastąpienie
replace-probe-error = Nie można odczytać pliku zastępczego. Wybierz obsługiwany plik multimedialny.
replace-stale = Te multimedia zmieniły się podczas przygotowywania zastąpienia. Rozpocznij ponownie.
replace-incompatible = Wybierz ten sam rodzaj multimediów: wideo, dźwięk lub obraz nieruchomy.
replace-stream-missing = W pliku zastępczym brakuje strumienia wideo lub dźwięku używanego w montażu.
replace-too-short = Plik zastępczy jest zbyt krótki dla istniejącego montażu, stopklatek lub masek.
replace-complete = Multimedia zastąpione. Wszystkie zmiany zostały zachowane.
preset-mkv-h264 = MKV (H.264)
export-captions = Napisy
export-captions-mode = Tryb eksportu napisów
export-captions-off = Nie eksportuj napisów
export-captions-burn = Wtop w obraz
export-captions-soft = Oddzielny strumień napisów (tekst MP4 / MKV SRT)
export-captions-ass = Oddzielny strumień napisów (MKV ASS)
matte-title = Maska ze ścieżki / multimediów
matte-source = Źródło maski
matte-mode = Tryb maski
matte-none = Bez maski
matte-track = Ścieżka
matte-media = Multimedia
matte-missing = Brak źródła maski
matte-alpha = Alfa
matte-alpha-inverted = Odwrócona alfa
matte-luma = Luminancja
matte-luma-inverted = Odwrócona luminancja
matte-hint = Ścieżki źródłowe działają także po ukryciu. Multimedia używają czasu źródłowego tego klipu. Cykle i brakujące źródła są przezroczyste.
prefs-cache-namespace-invalid = Podfolder pamięci podręcznej musi być zapisywalnym katalogiem, a nie plikiem ani łączem: { $path }
prefs-region-outside = Zapisany obszar wykracza poza ten ekran. Wybierz pasujący preset lub zmień obszar przed nagrywaniem.
prefs-recording = Domyślne ustawienia nagrywania
prefs-performance = Wydajność
prefs-apply = Zastosuj
prefs-saving = Sprawdzanie folderów i zapisywanie…
prefs-invalid = Domyślne ustawienia nagrywania lub limit pamięci podręcznej są poza obsługiwanym zakresem.
prefs-worker-error = Proces obsługi preferencji zakończył się przed zapisaniem.
prefs-save-error = Nie zastosowano preferencji: { $error }
settings-unreadable = Nie można odczytać zapisanych ustawień, dlatego używane są wartości domyślne. Poprzedni plik zachowano jako { $path }.
prefs-absolute-folder = Wybierz bezwzględną ścieżkę folderu: { $path }
prefs-recordings-folder = Folder nagrań
prefs-cache-folder = Folder pamięci podręcznej multimediów
prefs-browse = Przeglądaj…
prefs-browse-folder = Przeglądaj: { $folder }
prefs-folder-default = Pozostaw pole folderu puste, aby użyć domyślnej lokalizacji.
prefs-preview-quality = Rozdzielczość podglądu
prefs-quality-full = Pełna
prefs-quality-half = Połowa
prefs-quality-quarter = Ćwierć
prefs-preview-help = Zmienia renderowanie i dekodowanie podglądu. Eksport zachowuje wybraną rozdzielczość.
prefs-filmstrips = Pokaż miniatury klatek na osi czasu
prefs-cache-limit = Limit pamięci podręcznej na dysku (MiB)
prefs-cache-help = Przechowuje miniatury i przebiegi dźwięku. Zero wyłącza pamięć podręczną na dysku; istniejące pliki pozostają do ponownego włączenia.
prefs-auto-proxies = Po imporcie twórz proxy podglądu dla wymagających filmów
prefs-auto-proxies-help = Nowo zaimportowane filmy powyżej Full HD, powyżej 60 kl./s w Full HD lub w formacie HEVC, AV1 albo ProRes otrzymują w tle proxy podglądu 720p. Wymaga pamięci podręcznej na dysku. Nagrania nie są konwertowane automatycznie; eksport zawsze korzysta z oryginałów.
prefs-recording-help = Używane dla nowych nagrań. Możesz zmienić te ustawienia w rejestratorze przed rozpoczęciem.
prefs-source = Domyślne źródło nagrywania
prefs-monitor = Domyślny ekran
prefs-window-fresh = Nagrywanie okna zawsze wymaga wybrania aktualnie otwartego okna.
prefs-region-x = Lewa krawędź obszaru
prefs-region-y = Górna krawędź obszaru
prefs-region-width = Szerokość obszaru
prefs-region-height = Wysokość obszaru
prefs-microphone-device = Domyślny mikrofon
prefs-camera-device = Domyślna kamera
prefs-custom-size = Własny rozmiar
prefs-camera-width = Szerokość obrazu kamery
prefs-camera-height = Wysokość obrazu kamery
prefs-device-missing = Niedostępne: { $device }
prefs-device-unavailable = Zapisane urządzenie jest niedostępne: { $device }. Wybierz urządzenie przed użyciem tego źródła.
keystroke-category = Naciśnięcia klawiszy
keystroke-hint = Utwórz edytowalne objaśnienia tekstowe z dziennika klawiszy zaznaczonego nagrania.
keystroke-window = Łącz klawisze w przedziale
keystroke-duration = Czas wyświetlania
keystroke-generate = Utwórz objaśnienia klawiszy
keystroke-select-recording = Wybierz klip nagrania z dziennikiem wejścia.
keystroke-read-error = Nie można odczytać dziennika wejścia nagrania.
keystroke-empty = W zaznaczonym przedziale klipu nie ma zarejestrowanych klawiszy.
keystroke-track = Naciśnięcia klawiszy
sketch-category = Szkice
sketch-circle = Szkic okręgu
sketch-arrow = Szkic strzałki
sketch-line = Szkic linii
sketch-animate = Animuj rysowanie
sketch-duration = Czas rysowania
cap-add = Dodaj napis
cap-import = Importuj napisy…
cap-files = Pliki napisów
cap-export-srt = Eksportuj SRT…
cap-export-vtt = Eksportuj WebVTT…
cap-import-error = Nie można zaimportować napisów
cap-export-error = Nie można wyeksportować napisów
cap-sample = Twój napis
cap-timeline-hint = Kliknij dwukrotnie pas napisów, aby dodać wpis. Przeciągaj wpisy lub ich krawędzie, aby je przesuwać lub przycinać.
cap-empty = Dodaj napis lub zaimportuj plik SRT albo WebVTT.
cap-text = Tekst napisu
cap-start = Początek (sekundy)
cap-end = Koniec (sekundy)
cap-font = Czcionka
cap-size = Rozmiar tekstu
cap-margin = Dolny margines
cap-bold = Pogrubienie
cap-italic = Kursywa
cap-align-left = Wyrównaj do lewej
cap-align-center = Wyśrodkuj
cap-align-right = Wyrównaj do prawej
cap-color = Kolor tekstu
cap-background = Tło
cap-delete = Usuń napis
cap-lane = Pas napisów
cap-cue = Napis
behavior-hint = Zastosuj preset do zaznaczonego klipu lub przeciągnij go na płótno.
behavior-select = Zaznacz klip obrazu lub adnotację.
behavior-fade = Zanikanie
behavior-pop = Wyskakiwanie
behavior-slide = Przesunięcie
behavior-typewriter = Maszyna do pisania
behavior-pulse = Pulsowanie
behavior-shake = Drganie
behavior-entry = Wejście
behavior-during = Przebieg
behavior-exit = Wyjście
behavior-start = Początek (s)
behavior-duration = Czas trwania (s)
behavior-amount = Intensywność
behavior-cycles = Cykle
behavior-remove = Usuń zachowanie
behavior-easing = Krzywa zachowania
behavior-linear = Liniowo
behavior-ease-in = Łagodny początek
behavior-ease-out = Łagodny koniec
behavior-ease-in-out = Łagodny początek i koniec
behavior-hold = Zatrzymanie
path-title = Ścieżka ruchu
path-draw = Rysuj ścieżkę ruchu
path-edit = Edytuj punkty ścieżki
path-done = Zakończ edycję na płótnie
path-draw-hint = Przeciągnij, aby narysować krzywą. Przeciągaj punkty, aby zmienić jej kształt; kliknij dwukrotnie, aby dodać punkt.
path-easing = Krzywa ruchu
path-duration = Czas ruchu (s)
path-remove = Usuń ścieżkę ruchu
path-remove-point = Usuń punkt
path-point = Punkt ścieżki
path-x = X
path-y = Y
corner-title = Perspektywa narożników
corner-edit = Edytuj narożniki perspektywy
corner-keyframe = Dodaj klatki kluczowe narożników
corner-remove-keyframe = Usuń klatki kluczowe narożników
corner-remove = Usuń perspektywę narożników
corner-top-left = Lewy górny
corner-top-right = Prawy górny
corner-bottom-right = Prawy dolny
corner-bottom-left = Lewy dolny
corner-invalid = Narożniki muszą tworzyć wypukły czworokąt. W tej klatce używany jest pierwotny prostokąt.
corner-handle = Uchwyt perspektywy
group-selection = Grupuj klipy
group-open = Otwórz grupę
group-ungroup = Rozgrupuj
group-default-name = Grupa
group-main-timeline = Główna oś czasu
group-name = Nazwa grupy
group-close-tab = Zamknij kartę { $name }
group-local-time = Czas lokalny { $time }
group-export-root = Eksport obejmuje cały projekt. Aby wyeksportować jego część, zaznacz zakres na głównej osi czasu.
group-unsupported = Ta operacja zmieniłaby obraz lub dźwięk. Grupuj połączone klipy razem ze źródłami masek. Efekty grupy, ustawienia czasu lub nakładające się warstwy mogą uniemożliwiać rozgrupowanie.
group-tab = Karta osi czasu: { $name }
group-depth-limit = Ta grupa osiągnęła maksymalną głębokość zagnieżdżenia.
library-name = Nazwa zasobu biblioteki
library-search = Szukaj w bibliotece
library-save-selection = Zapisz zaznaczenie
library-save-effects = Zapisz preset efektów
library-saving = Kopiowanie plików zasobu…
library-cancel = Anuluj zapisywanie
library-cancelled = Anulowano zapisywanie zasobu biblioteki.
library-saved = Zapisano zasób w bibliotece.
library-refresh = Odśwież bibliotekę
library-composition = Kompozycja
library-effects = Preset efektów
library-insert = Wstaw w pozycji głowicy
library-apply = Zastosuj do zaznaczonych klipów
library-rename = Zmień nazwę zasobu
library-remove = Usuń z biblioteki
library-remove-hint = Pliki, do których istnieją odwołania, zostaną zachowane, aby istniejące projekty nadal działały.
library-empty = Zapisz zaznaczone klipy lub preset efektów, aby używać ich w innych projektach. Przeciągnij zasób na oś czasu lub płótno, aby go wstawić.
library-unavailable = Folder danych aplikacji jest niedostępny.
library-invalid-entries = Nie udało się odczytać niektórych pozycji biblioteki. Ich pliki zostały zachowane.
library-error-name = Wpisz nazwę zawierającą od 1 do 120 znaków, bez znaków sterujących.
library-error-duplicate = Zasób o tej nazwie już istnieje. Wybierz inną nazwę.
library-error-invalid = Ten zasób biblioteki jest uszkodzony lub zawiera nieprawidłowe odwołania do plików.
library-error-newer = Ten zasób biblioteki wymaga nowszej wersji aplikacji.
library-error-missing = Brakuje pliku wymaganego przez ten zasób. Przywróć jego media lub zapisz zasób ponownie.
library-error-selection = Zaznacz klipy wraz z połączonymi klipami i źródłami masek. Presety efektów wymagają jednego klipu bez maski ze ścieżki.
library-error-io = Biblioteka nie mogła odczytać lub zapisać plików. Sprawdź wolne miejsce na dysku i dostęp do folderu.
project-theme-title = Motyw projektu
project-theme-description = Zastosuj kolory i czcionkę do wszystkich adnotacji, także wewnątrz grup. Nowe adnotacje również będą używać tego motywu.
project-theme-count = Adnotacje w projekcie: { $count }
project-theme-presets = Palety
project-theme-preset-studio = Studio
project-theme-preset-paper = Papier
project-theme-preset-ember = Żar
project-theme-fill = Kolor wypełnienia
project-theme-text = Kolor tekstu
project-theme-stroke = Kolor linii i obrysu
project-theme-shadow = Kolor cienia
project-theme-font = Rodzina czcionek
project-theme-installed-fonts = Zainstalowane czcionki
project-theme-choose-font = Wybierz czcionkę
project-theme-font-hint = Czcionki nie są dołączane. Niedostępne czcionki zostaną zastąpione czcionką zastępczą renderera.
project-theme-invalid-font = Wpisz rodzinę czcionek zawierającą od 1 do 256 znaków, bez znaków sterujących.
project-theme-apply = Zastosuj motyw
project-theme-stop = Przestań używać motywu
project-theme-stop-hint = Zachowaj obecne style adnotacji. Nowe adnotacje będą używać stylów swoich presetów.
project-theme-cancel = Anuluj
project-theme-applied = Zastosowano motyw do { $count } adnotacji.
project-theme-sample = Twoja historia, jasno opowiedziana
project-theme-preview = Podgląd stylu adnotacji
library-save-template = Zapisz szablon projektu
library-template = Szablon projektu
library-new-from-template = Nowy projekt z szablonu
package-pack = Spakuj projekt…
package-unpack = Otwórz pakiet projektu…
package-filter = Pakiet projektu
package-destination = Wybierz folder nadrzędny dla rozpakowanego projektu
package-packing = Pakowanie projektu
package-unpacking = Rozpakowywanie projektu
package-progress-hint = Po zakończeniu operacji zostanie udostępniona kompletna kopia.
package-saved = Zapisano pakiet projektu.
package-cancelled = Anulowano operację na pakiecie projektu.
package-error = Nie udało się przetworzyć pakietu projektu. Sprawdź pliki, miejsce docelowe, wolne miejsce i format archiwum. Istniejące pliki nie są nadpisywane.
package-missing = Brakuje wymaganego pliku: { $path }. Połącz go ponownie przed pakowaniem.
package-exists = Miejsce docelowe już istnieje: { $path }. Wybierz nowy plik lub folder.
batch-title = Eksport wsadowy
batch-hint = Eksportowane są zapisane pliki projektów; niezapisane zmiany w edytorze nie są uwzględniane. Brakujące pliki zatrzymują eksport danego projektu. Istniejące pliki wynikowe nigdy nie są zastępowane.
batch-project-filter = Pliki projektów
batch-add = Dodaj projekty…
batch-folder = Folder wyjściowy…
batch-up = Przenieś w górę
batch-down = Przenieś w dół
batch-remove = Usuń
batch-start = Uruchom kolejkę
batch-cancel = Anuluj kolejkę
batch-close = Zamknij
batch-edit = Edytuj kolejkę
batch-output-name = Nazwa pliku wyjściowego
batch-pending = Oczekiwanie
batch-running = Eksportowanie
batch-completed = Ukończono
batch-failed = Błąd
batch-cancelled = Anulowano
batch-eta = Pozostało: { $time }
batch-count = Przetworzono { $done } z { $total } projektów
batch-summary = Wyeksportowano { $done } z { $total } projektów
batch-missing-file = Brak pliku: { $path }
batch-output-exists = Plik wyjściowy już istnieje: { $path }
batch-output-duplicate = Dwie pozycje kolejki używają tego samego pliku wyjściowego: { $path }
batch-output-invalid = Rozszerzenie pliku wyjściowego musi odpowiadać formatowi: { $path }
batch-project-error = Nie można otworzyć projektu: { $error }
batch-error-detail = Błąd eksportu: { $error }
batch-worker-ended = Proces eksportu nieoczekiwanie się zatrzymał.
batch-short-side = { $size } pikseli na krótszym boku
quick-layout-title = Układ nagrania
quick-layout-description = Wypróbuj układ przed edycją. Nagranie pozostanie bez zmian, dopóki go nie zastosujesz.
quick-layout-aspect = Proporcje obrazu
quick-layout-current = Zachowaj obecne
quick-layout-landscape = Poziome 16:9
quick-layout-portrait = Pionowe 9:16
quick-layout-square = Kwadrat 1:1
quick-layout-background = Kolor tła
quick-layout-padding = Odstęp wokół ekranu
quick-layout-frame = Ramka ekranu
quick-layout-frame-none = Bez ramki
quick-layout-frame-border = Obramowanie
quick-layout-frame-soft = Miękka ramka
quick-layout-camera = Kamera
quick-layout-camera-rectangle = Prostokąt
quick-layout-camera-circle = Koło
quick-layout-camera-hidden = Ukryta
quick-layout-camera-size = Rozmiar kamery
quick-layout-camera-position = Położenie kamery
quick-layout-top-left = Lewy górny
quick-layout-top-right = Prawy górny
quick-layout-bottom-left = Lewy dolny
quick-layout-bottom-right = Prawy dolny
quick-layout-apply = Zastosuj układ
quick-layout-skip = Zachowaj układ nagrania
quick-layout-preview = Podgląd układu nagrania
quick-layout-error = Nie udało się zastosować układu. Sprawdź, czy nagrane klipy są dostępne i odblokowane.
quick-layout-source-stale = Źródło lub czas podglądu uległy zmianie. Odśwież układ przed jego zastosowaniem.
shortcut-title = Skróty klawiaturowe
shortcut-help = Wybierz Zmień, a następnie naciśnij kombinację klawiszy. Esc anuluje. Skróty nagrywania działają globalnie podczas nagrywania; zmiany obowiązują od następnego nagrania.
shortcut-search = Znajdź polecenie
shortcut-unassigned = Nieprzypisany
shortcut-change = Zmień
shortcut-clear = Wyczyść
shortcut-reset = Przywróć
shortcut-change-action = Zmień skrót dla: { $action }
shortcut-clear-action = Wyczyść skrót dla: { $action }
shortcut-reset-action = Przywróć skrót dla: { $action }
shortcut-reset-all = Przywróć wszystkie skróty
shortcut-back = Wróć do preferencji
shortcut-capturing = Naciśnij kombinację dla: { $action } (Esc anuluje).
shortcut-conflict = Ta kombinacja jest przypisana do: { $action }. Najpierw usuń tamto przypisanie.
shortcut-invalid = Nie można przypisać tego klawisza. Esc bez modyfikatorów jest zarezerwowany do zamykania narzędzi.
shortcut-global-unsupported = Skróty nagrywania obsługują litery, cyfry, klawisze funkcyjne i nawigacyjne. Wybierz inny klawisz.
shortcut-recorder-pause = Nagrywanie: Wstrzymaj lub wznów
shortcut-recorder-stop = Nagrywanie: Zatrzymaj
shortcut-recording-hint = Wstrzymaj lub wznów: { $pause } · Zatrzymaj: { $stop } · Znacznik: { $marker }. Zmień je w Preferencje → Skróty klawiaturowe.
shortcut-recorder-marker = Nagrywanie: Dodaj znacznik
recorder-marker-add = Dodaj znacznik nagrania
recorder-marker-paused = Wznów nagrywanie, aby dodać znacznik.
recorder-marker-count = Znaczniki: { $count }
recorder-marker-label = Znacznik { $number }
recorder-marker-not-saved = Znacznik nie został zapisany
recorder-marker-failed = Nie udało się zapisać znacznika nagrania: { $error }
recorder-marker-recovery-failed = Nie udało się odzyskać znaczników nagrania: { $error }
recording-part-screen = Ekran
recording-part-microphone = Mikrofon
recording-part-system-audio = Dźwięk systemowy
recording-part-camera = Kamera
recording-part-audio = Dźwięk
recording-length-unknown = Nie udało się odczytać długości { $files }, więc nagranie wstawiono z przyjętą długością. Przeciągnij jego koniec do rzeczywistego zakończenia.
recording-length-unknown-part = Nie udało się odczytać długości { $files }, więc części tego pliku wstawiono na całą długość pozostałego nagrania. Jeśli plik kończy się wcześniej, zablokuj ścieżki pozostałych części i przeciągnij końce jego części do rzeczywistego zakończenia.
palette-named-command = { $category }: { $name }
palette-numbered-preset = { $name } { $index }
palette-open-tool = Otwórz narzędzie
palette-unavailable = To polecenie wymaga zgodnego zaznaczenia lub dostępnego urządzenia.
palette-detach-audio = Oddziel dźwięk od zaznaczonych klipów
palette-replace-media = Zastąp lub połącz ponownie zaznaczone media…
palette-project-properties = Pokaż właściwości projektu
palette-track-matte = Wybierz maskę ze ścieżki…
palette-media-matte = Wybierz maskę z mediów…
palette-matte-alpha = Maska: Alfa
palette-matte-alpha-inverted = Maska: Odwrócona alfa
palette-matte-luma = Maska: Luminancja
palette-matte-luma-inverted = Maska: Odwrócona luminancja
palette-clear-matte = Usuń maskę
library-enter-name = Wpisz nazwę w panelu Biblioteka, a następnie zapisz zasób.
project-format-title = Format projektu
clip-link = Połącz klipy
clip-unlink = Rozłącz klipy
project-format-description = Ustaw płótno i liczbę klatek na sekundę dla całego projektu. Grupy z własnym płótnem zachowają swoje wymiary.
project-format-use-monitor = Użyj rozdzielczości ekranu
project-format-monitor-hint = Używa rozdzielczości w fizycznych pikselach ekranu z tym oknem edytora: { $width } × { $height }.
project-format-monitor-unavailable = Rozdzielczość ekranu z tym oknem edytora jest niedostępna.
project-format-preset = Preset płótna
project-format-custom = Własne wymiary
project-format-width = Szerokość płótna
project-format-height = Wysokość płótna
project-format-frame-rate = Liczba klatek na sekundę
project-format-rate-numerator = Licznik liczby klatek/s
project-format-rate-denominator = Mianownik liczby klatek/s
project-format-timing-hint = Położenia i czas trwania klipów pozostaną bez zmian. Liczba klatek na sekundę określa podgląd, przechodzenie między klatkami i domyślne ustawienia czasowe eksportu.
project-format-apply = Zastosuj format projektu
project-format-cancel = Anuluj
project-format-invalid-canvas = Użyj od 2 do 8192 pikseli na bok, łącznie do 33,5 miliona pikseli.
project-format-invalid-rate = Użyj od 1 do 240 klatek/s, z licznikiem i mianownikiem od 1 do 1 000 000.
project-format-landscape-720 = Poziome 16:9 · 1280 × 720
project-format-landscape-1080 = Poziome 16:9 · 1920 × 1080
project-format-landscape-2160 = Poziome 16:9 · 4K · 3840 × 2160
project-format-portrait-720 = Pionowe 9:16 · 720 × 1280
project-format-portrait-1080 = Pionowe 9:16 · 1080 × 1920
project-format-portrait-2160 = Pionowe 9:16 · 2160 × 3840
project-format-square-720 = Kwadrat 1:1 · 720 × 720
project-format-square-1080 = Kwadrat 1:1 · 1080 × 1080
project-format-square-2160 = Kwadrat 1:1 · 2160 × 2160
project-format-classic-720 = Klasyczne 4:3 · 960 × 720
project-format-classic-1080 = Klasyczne 4:3 · 1440 × 1080
project-format-classic-2160 = Klasyczne 4:3 · 2880 × 2160
project-format-landscape-1440 = Poziome 16:9 · 2560 × 1440
project-format-wide-1200 = Szerokie 16:10 · 1920 × 1200
project-format-wide-1600 = Szerokie 16:10 · 2560 × 1600
project-format-ultrawide-1080 = Ultraszerokie · 2560 × 1080
project-format-ultrawide-1440 = Ultraszerokie · 3440 × 1440
project-format-ultrawide-1600 = Ultraszerokie · 3840 × 1600
project-format-superwide-1440 = Superultraszerokie 32:9 · 5120 × 1440
project-format-ultrawide-2160 = Ultraszerokie · 5120 × 2160
action-duplicate = Duplikuj klipy
media-search = Szukaj mediów
media-filter = Filtruj media
media-sort = Sortuj media
media-filter-all = Wszystkie media
media-filter-video = Wideo
media-filter-audio = Dźwięk
media-filter-images = Obrazy
media-filter-used = Używane
media-filter-unused = Nieużywane
media-sort-imported = Kolejność importu
media-sort-name = Nazwa
media-sort-duration = Czas trwania
media-sort-kind = Typ mediów
media-reverse = Odwróć kolejność
media-remove-unused = Usuń nieużywane media
media-remove-unused-hint = Usuń nieużywane elementy z projektu. Pliki źródłowe pozostaną na dysku. Cofnięcie przywróci elementy.
media-no-results = Żadne media nie pasują do wyszukiwania i filtra.
export-flac = Dźwięk FLAC
export-custom = Własne
export-preset = Preset
export-preset-project = Rozmiar projektu
export-preset-1080 = 1080p · MP4 H.264
export-preset-4k = 4K · MP4 H.264
export-preset-720 = 720p · MP4 H.264
export-preset-vertical = Pionowe 9:16
export-preset-web = Internet · MP4 z szybkim startem
export-preset-archive = Archiwum · ProRes HQ
export-container = Kontener
export-video-codec = Kodek wideo
export-audio-codec = Kodek dźwięku
export-codec-none = Brak
export-width = Szerokość (piksele)
export-height = Wysokość (piksele)
export-fps-numerator = Licznik liczby klatek/s
export-fps-denominator = Mianownik liczby klatek/s
export-fit = Dopasowanie płótna
export-fit-contain = Zmieść całe płótno
export-fit-cover = Wypełnij i przytnij
export-fit-stretch = Rozciągnij do rozmiaru
export-fast-start = Szybki start w internecie
export-marking = Oznacz treści AI
export-marking-found = Ten eksport zawiera treści wygenerowane przez AI ({ $reasons }); plik podaje to w metadanych.
export-marking-off = Bez oznaczenia plik nie podaje, że zawiera treści wygenerowane przez AI. Poza tym eksport się nie zmienia.
export-marking-impossible = Ten format nie może zawierać oznaczenia: plik nie poda, że zawiera treści wygenerowane przez AI ({ $reasons }).
export-marking-comment-only = Ten format zachowuje oznaczenie tylko jako komentarz, nie jako osobne pola.
export-frame-unmarked = Treści wygenerowane przez AI ({ $reasons }): plik PNG nie może zawierać oznaczenia.
export-rate-mode = Sterowanie przepływnością
export-rate-auto = Preset jakości
export-rate-quality = Stała jakość (CRF/CQ)
export-rate-cbr = Stała przepływność (CBR)
export-rate-vbr = Zmienna przepływność (VBR)
export-quality-value = Wartość jakości
export-bitrate = Przepływność (bit/s)
export-max-bitrate = Maksymalna przepływność (bit/s)
export-buffer-size = Bufor przepływności (bity)
export-audio-bitrate = Przepływność dźwięku (bit/s)
export-two-pass = Kodowanie dwuprzebiegowe
export-invalid-dimensions = Użyj parzystych wymiarów od 2 do 16384 pikseli.
export-invalid-fps = Wybierz liczbę klatek na sekundę od 1 do 240.
export-invalid-range = Wybierz niepusty zakres eksportu.
export-gif-too-long = Ten GIF jest zbyt długi lub zbyt duży, aby zakodować go w pamięci. Skróć zakres, zmniejsz liczbę klatek na sekundę lub rozmiar wyjściowy.
export-invalid-codecs = Ten kontener nie obsługuje wybranych kodeków. Wybierz inną kombinację.
export-invalid-rate = Wybrana przepływność lub wartość jakości nie jest obsługiwana.
export-invalid-passes = Dwa przebiegi wymagają programowego H.264, HEVC lub VP9 ze zmienną przepływnością. Wyłącz kodowanie sprzętowe.
export-invalid-captions = Napisy miękkie wymagają MP4/MOV lub MKV; ASS wymaga MKV.
export-invalid-fast-start = Szybki start w internecie wymaga MP4 lub MOV.
export-protected-path = Wybierz nowy plik wyjściowy. Pliki projektu i pliki źródłowe są chronione.
export-output-exists = Plik wyjściowy już istnieje. Wybierz nową nazwę pliku.
export-invalid-path = Wybierz prawidłową ścieżkę pliku wyjściowego.
export-output-access = Nie można uzyskać dostępu do miejsca docelowego.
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
track-settings-title = Ustawienia ścieżki
track-settings-hint = Zmień nazwę ścieżki lub jej wysokość na osi czasu. Klipy i ich ustawienia czasowe pozostaną bez zmian.
track-settings-name = Nazwa ścieżki
track-settings-default-name = Automatyczna nazwa ścieżki
track-settings-height = Wysokość (punkty)
track-settings-reset-height = Domyślna wysokość
track-settings-apply = Zastosuj ustawienia ścieżki
sequence-title = Importuj sekwencję obrazów
sequence-description = Utwórz bezstratnie zakodowaną 8-bitową kopię wideo z przezroczystością. Oryginalne obrazy pozostaną bez zmian. Kopia wymaga dodatkowego miejsca na dysku; późniejsze zmiany obrazów jej nie zaktualizują.
sequence-choose-first = Wybierz pierwszy obraz…
sequence-image-files = Pliki obrazów
sequence-summary = { $count } klatek · od { $first } do { $last }
sequence-name = Nazwa mediów
sequence-rate = Liczba klatek sekwencji na sekundę
sequence-rate-num = Licznik liczby klatek na sekundę
sequence-rate-den = Mianownik liczby klatek na sekundę
sequence-storage = Lokalizacja kopii wideo
sequence-choose-folder = Wybierz folder…
sequence-scanning = Sprawdzanie ponumerowanych obrazów…
sequence-progress = Tworzenie kopii wideo: { $done } / { $total }
sequence-import = Utwórz i importuj wideo
sequence-cancel = Anuluj
sequence-complete = Zaimportowano sekwencję obrazów. Dodaj ją z panelu Media do osi czasu.
sequence-error-numbered = Wybierz obraz z numerem klatki w nazwie.
sequence-error-duplicate = Numer klatki { $number } występuje więcej niż raz. Usuń duplikat z tego folderu.
sequence-error-gap = Brakuje klatki numer { $number }. Użyj ciągłej sekwencji.
sequence-error-count = Wybierz sekwencję zawierającą od 1 do 100 000 klatek.
sequence-error-rate = Wpisz prawidłową liczbę klatek na sekundę od 1 do 240.
sequence-error-image = { $file } musi zawierać dokładnie jeden obraz i nie może zawierać dźwięku.
sequence-error-size = { $file } ma inne wymiary. Wszystkie obrazy muszą mieć ten sam rozmiar; niczego nie zaimportowano.
sequence-error-io = Nie udało się odczytać sekwencji lub zapisać kopii wideo. Sprawdź pliki, miejsce docelowe i wolne miejsce.
sequence-cancelled = Anulowano import sekwencji obrazów.
marker-add-clip = Dodaj znacznik klipu
marker-manage = Zarządzaj znacznikami
marker-edit-title = Edytuj znaczniki
marker-clip-list = Znaczniki klipu
marker-untitled = Znacznik bez nazwy
marker-label = Etykieta znacznika
marker-source-time = Czas źródłowy
marker-seconds-suffix = { " s" }
marker-timeline-time = Czas na osi czasu
marker-clock-hint = Znaczniki klipu podążają za klatką źródłową. Znaczniki osi czasu używają czasu bieżącej osi. Zagnieżdżone znaczniki są uwzględniane w rozdziałach eksportu.
marker-scope-clip = Znacznik klipu
marker-scope-timeline = Znacznik osi czasu
marker-empty = Brak widocznych znaczników. Dodaj znacznik w pozycji głowicy.
marker-frozen-hint = Znacznik na zamrożonej próbce pojawia się raz na początku stopklatki.
canvas-safe-areas = Obszary bezpieczne (5% / 10%)
canvas-snap-guides = Przyciągaj do płótna i klipów (Alt pomija)
canvas-crop-reset = Wyzeruj przycięcie
canvas-crop-hint = Przeciągnij krawędź lub narożnik, aby przyciąć obraz.
canvas-crop-annotation = Adnotacje używają ustawień rozmiaru. Wybierz obraz lub grupę, aby przyciąć.
canvas-crop-select = Zaznacz jeden widoczny obraz lub grupę na odblokowanej ścieżce, aby przyciąć.
canvas-crop-top-left = Przytnij lewy górny narożnik
canvas-crop-top = Przytnij górę
canvas-crop-top-right = Przytnij prawy górny narożnik
canvas-crop-right = Przytnij prawą krawędź
canvas-crop-bottom-right = Przytnij prawy dolny narożnik
canvas-crop-bottom = Przytnij dół
canvas-crop-bottom-left = Przytnij lewy dolny narożnik
canvas-crop-left = Przytnij lewą krawędź
action-fullscreen-preview = Podgląd pełnoekranowy
fullscreen-preview-title = Podgląd · { $name }
fullscreen-preview-exit = Zamknij podgląd (Esc)
fullscreen-preview-seek = Pozycja podglądu
crop-keyframes-previous = Poprzednia klatka kluczowa przycięcia
crop-keyframes-toggle = Przełącz klatkę kluczową przycięcia
crop-keyframes-next = Następna klatka kluczowa przycięcia
crop-keyframes-add = Dodaj klatkę kluczową przycięcia
crop-keyframes-remove = Usuń klatkę kluczową przycięcia
crop-keyframes-easing = Krzywa przycięcia
transition-iris = Irys
transition-blur = Przenikanie z rozmyciem
transition-cube = Sześcian
transition-page-flip = Przewracanie strony
transition-easing = Krzywa przejścia
transition-easing-default = Klasyczna płynność
transition-seconds = { " " }s
cursor-click-style = Wygląd kliknięcia
cursor-click-style-rings = Pierścienie
cursor-click-target = Cel kliknięcia
cursor-click-sound = Dźwięk kliknięcia
cursor-click-sound-off = Wyłącz dźwięk kliknięcia
cursor-click-sound-volume = Głośność kliknięcia
recording-recovery-title = Odzyskaj nagrania
recording-recovery-dismiss = Nie odzyskuj
recording-recovery-dismiss-all = Odrzuć wszystkie
recording-recovery-dismiss-hint = Odrzucone nagrania nie będą ponownie proponowane. Ich oryginalne pliki zostaną zachowane.
recording-recovery-dismiss-error = Nie udało się zapisać odrzucenia: { $error }
recording-recovery-dismissing = Zapisywanie odrzucenia…
recording-recovery-explanation = Te nagrania zostały przerwane lub nie zostały jeszcze zapisane w projekcie edytora. Odzyskiwanie zachowuje oryginalne pliki.
recording-recovery-interrupted = Przerwane nagranie
recording-recovery-ready = Gotowe do otwarcia w edytorze
recording-recovery-unavailable = Nie można odczytać tej sesji: { $error }
recording-recovery-recover = Odzyskaj i otwórz
recording-recovery-later = Później
recording-recovery-cancel = Anuluj
recording-recovery-discovering = Wyszukiwanie przerwanych nagrań…
recording-recovery-working = Odzyskiwanie nagrania…
recording-recovery-cancelling = Anulowanie; pliki nagrania zostaną zachowane…
recording-recovery-error = Odzyskiwanie nie powiodło się: { $error }
recording-recovery-worker-error = Proces odzyskiwania nieoczekiwanie się zatrzymał.
recording-recovery-sidecar-truncated = Dziennik wejścia zakończył się przedwcześnie. Odzyskano kompletne wpisy kursora, klawiszy i znaczników.
recording-recovery-sidecar-missing = Brakuje dziennika wejścia. Odzyskane nagranie nie zawiera zarejestrowanego kursora ani zdarzeń wejściowych.
recording-recovery-sidecar-invalid = Nie udało się odczytać dziennika wejścia. Oryginalny dziennik został zachowany.
recording-recovery-media-interrupted = Na końcu znaleziono uszkodzone dane mediów. Odzyskano wcześniejsze kompletne pakiety.
recording-handoff-not-placed = Nie udało się wstawić nagrania. Jego pliki zostały zachowane, a przy następnym uruchomieniu będzie można je odzyskać.
recording-handoff-checkpoint-failed = Nagranie jest dostępne, ale nie udało się ukończyć jego automatycznego przekazania do projektu. Zapisz projekt. { $error }
recording-audio-dropped = Wejście dźwięku było przeciążone: { $count } ramek próbek zastąpiono ciszą. Sprawdź nagranie.
recording-managed-failed = Nagrywanie zatrzymało się z błędem. Oryginalne pliki zachowano do odzyskania. { $error }
recording-discard-failed = Nie udało się całkowicie odrzucić nagrania. Pozostałe pliki zachowano do odzyskania. { $error }
recording-recovery-action = Odzyskaj nagrania…
recorder-region-action = Wybierz obszar nagrywania…
recorder-region-selection = Wybór na ekranie
recorder-region-select = Wybierz obszar na ekranie
recorder-region-title = Wybierz obszar nagrywania
recorder-region-hint = Przeciągnij róg lub krawędź, aby zmienić rozmiar. Przeciągnij wnętrze obszaru, aby go przesunąć. Przytrzymaj Shift i przeciągnij w dowolnym miejscu, aby zaznaczyć nowy obszar. Naciśnij Esc, aby anulować.
recorder-region-surface = Obszar nagrywania
recorder-region-values = X: { $x } · Y: { $y } · { $width } × { $height } pikseli
recorder-region-use = Użyj tego obszaru
recorder-region-positioning = Przygotowywanie ekranu…
recorder-region-display-changed = Układ ekranów uległ zmianie. Anuluj i wybierz ekran ponownie.
recorder-region-error = Nie udało się wybrać obszaru nagrywania: { $error }
recorder-region-invalid = Wybierz obszar wewnątrz tego ekranu o parzystej szerokości i wysokości wynoszących co najmniej 2 piksele.
recorder-region-invalid-display = Nie można użyć tego ekranu do wyboru obszaru. Anuluj i wybierz inny ekran.
recorder-region-invalid-scale = Nie udało się odczytać skali ekranu. Anuluj i wybierz ekran ponownie.
recorder-region-missing-display = Ten ekran nie jest już dostępny lub nie można go jednoznacznie zidentyfikować. Anuluj i wybierz ekran ponownie.
camera-title = Kamera kompozycji
camera-clip-zoom = Powiększenie klipu
camera-open = Otwórz kamerę kompozycji
camera-enable = Włącz kamerę kompozycji
camera-remove = Usuń kamerę kompozycji
camera-reset = Wyzeruj kadr kamery
camera-hint = Kadruj tę oś czasu niezależnie od jej klipów. Dodaj klatki kluczowe, aby animować; przeciągnij ramkę podglądu, aby przesuwać, lub jej narożnik, aby zmieniać powiększenie. Nieruchome ścieżki zachowują kolejność warstw.
camera-overview = Obszar widzenia kamery
camera-center-x = Środek kamery X
camera-center-y = Środek kamery Y
camera-zoom = Powiększenie kamery
camera-percent-suffix = { " %" }
camera-add-key = Dodaj klatkę kluczową kamery
camera-remove-key = Usuń klatkę kluczową kamery
camera-previous-key = Poprzednia klatka kluczowa kamery
camera-next-key = Następna klatka kluczowa kamery
camera-easing = Krzywa ruchu kamery
camera-tracks = Ścieżki podążające za tą kamerą
camera-track-follow = { $name }: podążaj za kamerą
camera-follow = Podążaj za kamerą kompozycji
camera-selected-track-follow = Ustaw podążanie zaznaczonej ścieżki za kamerą
camera-selected-track-fixed = Zachowaj zaznaczoną ścieżkę nieruchomo na ekranie
camera-captions-follow = Napisy podążają za kamerą
camera-captions-follow-hint = Dotyczy podglądu i wtopionych napisów. Napisy miękkie są pozycjonowane przez odtwarzacz wideo.
camera-captions-fixed = Zachowaj napisy nieruchomo na ekranie
camera-error-mixed-tracks = Te ścieżki różnie reagują na kamerę. Przed grupowaniem ustaw dla nich taki sam tryb kamery albo zapisz zaznaczenie w bibliotece.
camera-error-caption-ownership = Grupowanie zmieniłoby kamerę poruszającą napisami. Pozostaw napisy poza tą grupą lub zmień ich ustawienie podążania za kamerą.
camera-error-active-child = Ta grupa ma własną ruchomą kamerę. Usuń ją przed rozgrupowaniem.
camera-error-precision = Ta zmiana przekroczyłaby limit animacji kamery. Najpierw uprość animację kamery.
camera-error-view = Kadr kamery musi pozostawać wewnątrz płótna przy powiększeniu od 100 do 2000%.
camera-error-keys = Klatki kluczowe kamery muszą mieć różne, rosnące czasy nie mniejsze niż zero.
camera-error-time = Nie można przenieść animacji kamery poza obsługiwany zakres czasu osi.
palette-motion-point-remove = Usuń punkt ścieżki ruchu { $index }
palette-open-category = Otwórz kategorię adnotacji: { $name }
palette-remove-favorite = Usuń ulubione { $index }: { $name }
palette-insert-favorite = Wstaw ulubione { $index }: { $name }
palette-marker-edit = Edytuj zaznaczony znacznik
palette-marker-close = Zamknij edytor znaczników
palette-language = Język: { $name }
palette-clear-selection = Wyczyść zaznaczenie klipów i zakresu
palette-recent-project = Otwórz ostatni projekt: { $name }
palette-group-parent = Otwórz nadrzędną oś czasu
palette-group-close-current = Zamknij bieżącą kartę grupy
palette-property-position = Położenie
palette-property-key-add = Dodaj klatkę kluczową: { $property }
palette-property-key-remove = Usuń klatkę kluczową: { $property }
palette-property-axis-key = { $command } ({ $axis })
palette-visual-reset = Wyzeruj efekt: { $effect }
palette-visual-remove = Usuń efekt: { $effect }
palette-visual-choose-lut = Wybierz plik LUT…
palette-visual-edit-freeze = Edytuj obszar zamrożenia na płótnie
palette-visual-finish-freeze = Zakończ edycję obszaru zamrożenia
palette-visual-normal = Zwykłe pokrycie
palette-audio-remove = Usuń efekt: { $effect }
palette-audio-reset-pitch = Wyzeruj wysokość dźwięku
palette-audio-allow-pitch = Pozwól zmieniać wysokość dźwięku wraz z prędkością
palette-audio-channels = Kanały dźwięku: { $mode }
palette-behavior-remove = Usuń zachowanie: { $kind } · { $phase } · { $index }
palette-watermark-choose = Wybierz obraz znaku wodnego…
palette-watermark-hide = Ukryj znak wodny
palette-watermark-show = Pokaż znak wodny
palette-track-ducking-settings = Ustawienia przyciszania ścieżki
palette-cursor-apply-preset = Zastosuj preset kursora: { $name }
palette-cursor-remove-highlight = Wyłącz podświetlenie kursora
palette-cursor-remove-spotlight = Wyłącz reflektor kursora
palette-cursor-remove-magnify = Wyłącz lupę kursora
palette-cursor-remove-clicks = Wyłącz efekty kliknięć
recorder-palette-title = Polecenia nagrywania
recorder-palette-local-hint = Wyszukiwanie dotyczy tego nagrania. Escape zamyka listę poleceń.
palette-transition-start = Przejście początkowe: { $name }
palette-transition-end = Przejście końcowe: { $name }
palette-transition-remove-start = Usuń przejście początkowe
palette-transition-remove-end = Usuń przejście końcowe
palette-transition-start-title = Przejście początkowe
palette-clip-zoom-fit = Dopasuj klip do płótna
palette-group-target = { $name } · Karta { $index }
palette-transition-end-title = Przejście końcowe
narration-not-placed = Nie udało się wstawić narracji do jej pierwotnej osi czasu. Nadal jest dostępna w mediach; dodaj ją tam, gdzie potrzebujesz. Plik: { $path }

# Recording finalization
recorder-finishing = Kończenie nagrania…
recorder-discarding = Odrzucanie nagrania…
recorder-finalizer-start-failed = Nie można rozpocząć kończenia nagrania. Pliki nagrania pozostają chronione. { $error }
recorder-finalizer-retry = Ponów kończenie nagrania
recorder-finalizer-worker-failed = Kończenie nagrania zostało nieoczekiwanie przerwane. Sprawdź pozostałe pliki w oknie odzyskiwania nagrań.

recorder-window-missing = Wybrane okno nie jest już dostępne. Wybierz inne okno.
recorder-window-minimized = Wybrane okno jest zminimalizowane. Przywróć je i spróbuj ponownie.

# Recording startup
recorder-starting = Uruchamianie nagrywania…
recorder-start-canceling = Anulowanie uruchamiania nagrywania…
recorder-start-retry = Spróbuj ponownie
recorder-start-background-failed = Nie można kontynuować operacji. Spróbuj ponownie. { $error }
recorder-start-worker-failed = Uruchamianie nagrywania zostało nieoczekiwanie przerwane. Sprawdź pozostałe pliki w oknie odzyskiwania nagrań.

# Native input logging startup diagnostics.
recorder-hook-mouse-failed = Nie udało się rozpocząć rejestrowania myszy (błąd Windows { $code }).
recorder-hook-keyboard-failed = Nie udało się rozpocząć rejestrowania klawiszy (błąd Windows { $code }).
recorder-hook-worker-stopped = Rejestrowanie wejścia zakończyło się przed uzyskaniem gotowości.

annotations-visualizers = Wizualizacje dźwięku
annotation-audio-level-bars = Słupki poziomu stereo
audio-waveform-source = Pokazuje oba kanały dźwięku kompozycji w wybranym przedziale przed bieżącą pozycją.
audio-waveform-window = Okno przebiegu fali
audio-waveform-window-value = { $duration } ms
palette-waveform-window = Ustaw okno przebiegu fali na { $duration } ms
annotation-audio-waveform = Przebieg stereo
audio-levels-source = Szczytowe poziomy stereo wyświetlanej kompozycji (od −60 do 0 dBFS).
audio-levels-pending = Przygotowywanie wizualizacji dźwięku…
audio-levels-failed = Wizualizacja dźwięku jest niedostępna.
audio-source-unavailable = Źródło dźwięku jest niedostępne.
audio-source-select = Źródło dźwięku
audio-source-composition = Kompozycja
audio-source-unbound = Nieprzypisane
audio-source-track-hint = Używa efektów i głośności ścieżki przed końcowym ograniczeniem poziomu wyjściowego. Wygenerowane dźwięki kliknięć są pomijane.
audio-source-export-unavailable = Eksport wideo i obrazów wymaga dostępnego, prawidłowego źródła dla każdej wizualizacji dźwięku.
export-source-unreadable = Nie można zdekodować pliku źródłowego klipu, więc zabrakłoby go w eksporcie: { $path }
audio-source-analysis-limit = Wizualizacja dźwięku przekracza obsługiwaną liczbę źródeł lub czas trwania.
audio-levels-limit = Wizualizacja dźwięku przekracza obsługiwaną długość osi czasu.
audio-levels-retry = Ponów analizę dźwięku
audio-levels-refresh = Odśwież wizualizację dźwięku
audio-levels-stale = Ten podgląd się zmienił. Odśwież wizualizację dźwięku.
audio-levels-layout-refresh = Odśwież podgląd układu
export-worker-failed = Eksport został nieoczekiwanie zatrzymany. Spróbuj ponownie.

# Caption animation
cap-animation = Animacja
cap-animation-none = Brak
cap-animation-fade = Pojawianie i zanikanie
cap-fade-durations-edit = Ustaw czas pojawiania i zanikania…
cap-fade-duration-entry = Pojawianie (ms)
cap-fade-duration-exit = Zanikanie (ms)
cap-fade-durations-apply = Zastosuj pojawianie i zanikanie
cap-fade-durations-cancel = Anuluj
cap-fade-durations-custom = Ten efekt został zmodyfikowany. Zastosowanie zastąpi go nowymi czasami pojawiania i zanikania.
cap-animation-static-output = Animacja jest widoczna w podglądzie i w filmie z wtopionymi napisami, ale nie w plikach napisów ani w oddzielnych ścieżkach napisów.

# Source-audio quiet-section review
silence-title = Ciche fragmenty
silence-source-hint = Analizuje dźwięk źródłowy przed efektami; pozostałe ścieżki są pomijane. Wybierz wynik, aby sprawdzić go na osi czasu.
silence-threshold = Próg (dBFS)
silence-minimum = Minimalny czas (ms)
silence-padding = Zachowaj na każdym końcu (ms)
silence-analyze = Analizuj dźwięk źródłowy
silence-cancel = Anuluj analizę
silence-retry = Analizuj ponownie
silence-pending = Analizowanie dźwięku źródłowego…
silence-selection = Wybierz jeden klip z dźwiękiem mono lub stereo. Stop-klatki nie są obsługiwane.
silence-cancelled = Analiza anulowana.
silence-failed = Nie udało się zakończyć analizy dźwięku. Spróbuj ponownie lub wybierz inne źródło.
silence-limit = Osiągnięto limit analizy. Użyj krótszego źródła.
silence-layout = To źródło nie jest stale mono ani stereo. Wybierz inne źródło.
silence-stale = Wybór, źródło lub ustawienia uległy zmianie. Uruchom analizę ponownie.
silence-empty = W klipie nie ma cichych fragmentów pasujących do tych ustawień.
silence-quantized = Znaczniki czasu nagrania mogą ograniczać dokładność tych sugestii.
silence-select-range = Wybierz { $start } – { $end }

# Stereo spectrum visualizer
annotation-audio-spectrum = Widmo stereo
audio-spectrum-source = Dźwięk stereo wyświetlanej kompozycji. Niskie częstotliwości po lewej, wysokie po prawej.

# Quiet-result review navigation
silence-previous = Poprzedni cichy fragment
silence-next = Następny cichy fragment
silence-position = Wynik { $current } z { $total }
silence-count = Wyniki: { $total }

# Editable drawings made during recording.
recorder-drawing-tools = Narzędzia rysowania
recorder-draw-pointer = Mysz
recorder-draw-width = Grubość
recorder-draw-block = Rozmiar piksela
recorder-draw-undo = Cofnij ostatni rysunek
recorder-draw-clear = Ukryj wszystko
recorder-draw-hint = Przeciągnij, aby rysować. Esc/prawy przycisk: mysz. Edytuj później wewnątrz grupy nagrania; oryginał pozostaje bez pikselizacji.
recorder-draw-paused = Wznów nagrywanie, aby rysować.
recorder-draw-failed = Nie udało się wyświetlić lub zapisać rysunku. Najedź wskaźnikiem, aby zobaczyć szczegóły.
recorder-draw-red = Czerwony
recorder-draw-yellow = Żółty
recorder-draw-green = Zielony
recorder-draw-blue = Niebieski
recorder-draw-white = Biały
recording-part-drawings = Rysunki na żywo
recorder-metadata-recovery-failed = Nie udało się odzyskać znaczników lub rysunków nagrania: { $error }

# Reviewed quiet-range editing
silence-cut-title = Sprawdzone cięcie
silence-cut-start = Początek (sekundy)
silence-cut-end = Koniec (sekundy)
silence-cut-apply = Zastosuj sprawdzone cięcie
silence-cut-scope = Usuwa ten zakres ze wszystkich odblokowanych ścieżek wyświetlanej kompozycji i zamyka lukę. Pozostałe ścieżki nie były analizowane; zablokowane klipy pozostają na miejscu.
silence-batch-title = Sprawdzone wycięcia
silence-batch-mark = Dodaj ten zakres
silence-batch-update = Zaktualizuj dodany zakres
silence-batch-mark-command = Dodaj lub zaktualizuj sprawdzony zakres
silence-batch-remove = Usuń ten zakres z listy
silence-batch-clear = Wyczyść dodane zakresy
silence-batch-apply = Zastosuj sprawdzone wycięcia
silence-batch-included = Dodany
silence-batch-count = Dodane zakresy: { $count }
silence-batch-included-range = Dodany zakres: { $start } – { $end }
silence-batch-empty = Dodaj co najmniej jeden sprawdzony zakres.
silence-batch-limit = Dodane zakresy przekraczają limit przetwarzania. Dodaj mniej zakresów lub uprość oś czasu.
silence-batch-overlap = Dodane zakresy nie mogą się nakładać.
silence-batch-scope = Przeanalizowano tylko wybrane źródło. Te wycięcia usuwają czas ze wszystkich odblokowanych ścieżek tej kompozycji. Inne ścieżki lub efekty mogą zawierać dźwięk.
silence-cut-stale = Przeanalizuj źródło i wybierz aktualną propozycję przed zastosowaniem cięcia.
silence-cut-range = Wybierz niepusty zakres wewnątrz jednej aktualnej propozycji.
silence-cut-locked = Analizowany klip lub zawierająca go grupa jest zablokowana.
silence-cut-fragment = Dostosuj granice, aby żaden pozostały fragment klipu nie był krótszy niż 1 ms.

# Runtime preview proxies
proxy-title = Proxy podglądu
proxy-generate = Utwórz proxy podglądu (720p)
proxy-use = Użyj proxy podglądu
proxy-original = Użyj oryginalnego wideo
proxy-cancel = Anuluj tworzenie proxy
proxy-remove = Usuń proxy podglądu
proxy-hint = Wideo o niższej rozdzielczości do montażu. Dźwięk i eksport korzystają z oryginałów.
proxy-none = Brak proxy podglądu
proxy-working = Tworzenie proxy podglądu…
proxy-ready = Proxy podglądu gotowe
proxy-active = Używane jest proxy podglądu
proxy-error = Proxy podglądu niedostępne: { $error }
proxy-cache-required = Włącz pamięć podręczną multimediów w Ustawieniach, aby tworzyć proxy podglądu.
proxy-cancelling = Kończenie anulowania tworzenia proxy…
proxy-frames = Przetworzone klatki: { $frames }
proxy-partial = Niektóre strumienie wideo korzystają z oryginału: { $count }
proxy-error-budget = Za mało miejsca w pamięci podręcznej na ten plik proxy. Zwiększ limit pamięci podręcznej lub usuń inne pliki proxy.
proxy-error-busy = Inne zadanie dotyczące proxy jest jeszcze kończone.
proxy-error-stale = Źródłowy plik multimedialny uległ zmianie. Wygeneruj proxy ponownie.
proxy-error-cancelled = Generowanie proxy zostało anulowane.
proxy-error-worker = Przetwarzanie proxy nie powiodło się. Spróbuj ponownie.

# Offline HTML5 export and player
export-delivery = Rodzaj wyniku
export-delivery-file = Plik wideo lub audio
export-delivery-html = Pakiet HTML5 (ZIP)
export-html-profile = MP4 · H.264 · AAC (opcjonalnie)
export-html-toc = Dołącz spis treści
export-html-packaging = Pakowanie eksportu HTML5…
export-html-publishing = Kończenie pakietu HTML5…
export-html-invalid-profile = Pakiety HTML5 wymagają MP4 z wideo H.264 i opcjonalnym dźwiękiem AAC. Napisy mogą być wyłączone, wtopione lub przełączane; ASS nie jest obsługiwany.
export-html-metadata-limit = Tytuł projektu, metadane rozdziałów lub tekst napisów są zbyt duże dla pakietu HTML5.
export-html-file-limit = Wyrenderowane wideo jest zbyt duże dla pakietu HTML5.
export-html-zip-required = Wybierz nazwę pliku z rozszerzeniem .zip dla pakietu HTML5.
html-player-video = Wideo
html-player-contents = Spis treści
html-player-chapter = Rozdział { $number }
html-player-usage = Rozpakuj ZIP, a następnie otwórz index.html w przeglądarce.
html-player-unsupported = Ta przeglądarka nie może odtworzyć wyeksportowanego wideo.

# Explicit switchable browser captions in HTML5 delivery.
html-player-captions = Napisy
html-player-captions-unsupported = Ta przeglądarka nie może wyświetlać przełączanych napisów.
export-html-caption-hint = Napisy w przeglądarce można włączać i wyłączać. Czcionka, pozycja i styl mogą różnić się od płótna. Aby zachować styl i animację, wtop napisy w obraz.
export-html-caption-time = Czasu napisu nie można bezpiecznie przedstawić w pakiecie HTML5.
export-html-captions-soft = Przełączane napisy przeglądarki

# Timeline editing relationships
timeline-linked-clip = Połączony klip
timeline-linked-partner = Klip połączony do edycji
timeline-linked-locked = Zablokowany połączony klip
timeline-linked-scope = Obrys pokazuje powiązania edycji, a nie wszystkie klipy objęte operacją. Przenoszenie lub usuwanie może obejmować połączone klipy; właściwości zmieniają wybrany klip. Edycja zakresów i ścieżki magnetyczne działają według własnych zasad.
timeline-linked-locked-hint = Ten połączony klip jest zablokowany. Niektóre operacje na połączonych klipach są niedostępne.
timeline-clip-name = Klip na osi czasu: { $name }
recorder-draw-pen = Flamaster
recorder-draw-too-long = Ta kreska jest zbyt długa. Zwolnij przycisk myszy i rozpocznij nową kreskę.

# Transform motion blur (editor-applied motion only).
visual-fx-motion-blur = Rozmycie transformacji
visual-fx-motion-blur-hint = Rozmywa animowane położenie, skalę i obrót.
fx-motion-exposure = Ekspozycja (ms)
fx-motion-blur-scope = Używa obrazu spod głowicy odtwarzania. Ruch wewnątrz filmu nie zmienia się; inne efekty i kamery nadrzędne zachowują bieżący wygląd.

# Spectrum display geometry
audio-spectrum-bands = Pasma widma
audio-spectrum-bands-hint = Pasma na kanał. Każdy słupek pokazuje najwyższy poziom w swoim zakresie częstotliwości.
palette-spectrum-bands = Widmo: { $count } pasm na kanał
audio-spectrum-style = Styl widma
audio-spectrum-style-hint = Każdy styl pokazuje te same pasma z tego samego źródła dźwięku; zmienia się tylko sposób rysowania.
audio-spectrum-style-bars = Słupki
audio-spectrum-style-radial = Kołowy
audio-spectrum-style-line = Linia
audio-spectrum-inner-radius = Promień wewnętrzny
audio-spectrum-inner-radius-none = Brak
audio-spectrum-inner-radius-value = { $percent }%
audio-spectrum-line-fill = Wypełnij pod linią
audio-spectrum-radial-source = Dźwięk stereo wyświetlanej kompozycji. Lewy kanał na lewej połowie, prawy kanał na prawej połowie, niskie częstotliwości u góry.
palette-spectrum-style = Styl widma: { $style }
palette-spectrum-inner-radius = Widmo kołowe: promień wewnętrzny { $percent }%
annotation-audio-spectrum-radial = Widmo kołowe
annotation-audio-spectrum-line = Widmo liniowe

# Explicit preview representation sizes
proxy-generate-360 = Utwórz proxy podglądu (360p)
proxy-generate-1080 = Utwórz proxy podglądu (1080p)
proxy-profile-current = Bieżący profil: { $height }p

# Explicit preview proxy batch selection and progress.
proxy-batch-open = Utwórz serię plików proxy…
proxy-batch-cancel = Anuluj serię plików proxy
proxy-batch-title = Utwórz pliki proxy podglądu
proxy-batch-alias-hint = Elementy z tym samym źródłem współdzielą plik proxy podglądu.
proxy-batch-include = Uwzględnij { $name }
proxy-batch-include-path = Uwzględnij { $name } — { $path }
proxy-batch-include-id = Uwzględnij { $name } — { $path } — #{ $id }
proxy-batch-empty = Brak przeanalizowanych filmów.
proxy-batch-source-changed = Źródło zmienione
proxy-batch-limit = Wybierz maksymalnie { $count } elementów multimedialnych.
proxy-batch-count = Wybrane elementy: { $items } · Źródła: { $sources }
proxy-batch-stale-hint = Odznacz zmienione elementy i wybierz je ponownie przed rozpoczęciem.
proxy-batch-start = Rozpocznij tworzenie serii proxy
proxy-batch-start-changed = Wybór lub pamięć podręczna uległy zmianie. Sprawdź serię przed rozpoczęciem.
proxy-batch-draft-changed = Dokument lub pamięć podręczna uległy zmianie. Otwórz nową serię proxy.
proxy-batch-show = Pokaż serię proxy
proxy-batch-progress = Seria plików proxy podglądu
proxy-batch-waiting = Oczekiwanie
proxy-batch-working = Strumień { $stream } · Przetworzone klatki: { $frames }
proxy-batch-ready = Gotowe · Strumienie wideo: { $count }
proxy-batch-partial = Częściowo · Strumienie proxy: { $ready } · Oryginalne: { $original }
proxy-batch-skipped = Pominięto · źródło zmienione
proxy-batch-not-started = Nie rozpoczęto · seria zatrzymana
proxy-batch-running = Trwa tworzenie serii proxy.
proxy-batch-finished = Tworzenie serii proxy zakończone.
proxy-batch-dismiss = Usuń raport serii proxy
proxy-batch-hide = Ukryj serię proxy

# Reviewed offline caption generation
cap-generate = Generuj napisy
cap-generate-title = Automatyczne napisy
cap-generate-setup = Wybierz istniejące pliki modeli small-q8 i Silero VAD albo świadomie pobierz obsługiwaną parę poniżej.

# Explicit optional model setup; opening the window never starts a download.
cap-model-download-open = Pobierz obsługiwane modele…
cap-model-download-title = Opcjonalna konfiguracja modeli
cap-model-download-review = Dwa pliki w ustalonych wersjach, około 253,1 MiB, od dostawców wskazanych poniżej. Ich karty modeli deklarują licencję MIT. Pobierz rozpoczyna przesyłanie; rozpoznawanie nadal odbywa się lokalnie. Modele nie są dołączone do programu.
cap-model-download-file = { $name } · { $bytes } bajtów
cap-model-download-hash = SHA-256: { $hash }
cap-model-download-destination-note = Wybierz lokalny folder nadrzędny. Zostanie w nim utworzony nowy folder caption-models-small-q8; istniejące pliki i foldery nigdy nie są zastępowane.
cap-model-download-choose = Wybierz folder docelowy…
cap-model-download-destination = Miejsce docelowe: { $path }
cap-model-download-windows = Pobieranie modeli wymaga obecnie systemu Windows. Nadal możesz wybierać istniejące pliki modeli.
cap-model-download-start = Pobierz i wybierz na tę sesję
cap-model-download-cancel = Anuluj pobieranie
cap-model-download-close = Zamknij konfigurację modeli
cap-model-download-progress = Odebrano { $done } / { $total } bajtów
cap-model-download-cancelling = Anulowanie… Nowe pobieranie zaczeka na zakończenie bieżącego połączenia i zadania w tle.
cap-model-download-cancelled = Pobieranie anulowane. Nie wybrano żadnych modeli.
cap-model-download-saved = Modele zweryfikowano i zapisano, ale nie wybrano ich, ponieważ konfigurację zamknięto lub anulowano albo zmieniono wybór modeli. Możesz wybrać zapisane pliki powyżej.
cap-model-download-selected = Modele zweryfikowano i wybrano na tę sesję. Rozpoznawanie rozpocznie się dopiero po wybraniu Rozpocznij rozpoznawanie.
cap-model-download-failed = Pobieranie modeli nie powiodło się. Zachowano istniejące pliki i obecny wybór modeli.
cap-model-download-network-error = Odrzucono odpowiedź lub przekierowanie dostawcy. Akceptowane są tylko obsługiwane źródła HTTPS.
cap-model-download-timeout = Osiągnięto limit czasu przesyłania modelu. Możesz rozpocząć nowe pobieranie.
cap-model-download-folder-error = Wybierz dostępny folder na dysku lokalnym, bez dowiązań ani przekierowanych folderów nadrzędnych.
cap-model-download-stage-error = Tymczasowy folder pobierania zmienił się nieoczekiwanie. Zachowano nieznane pliki.
cap-model-download-collision = Miejsce docelowe już istnieje. Wybierz inny folder nadrzędny lub istniejące pliki modeli.
cap-model-download-integrity-error = Odebrany plik nie ma dokładnie obsługiwanego rozmiaru lub wartości SHA-256. Nie udostępniono pary modeli.
cap-generate-choose-model = Wybierz model mowy…
cap-generate-choose-vad = Wybierz model VAD…
cap-generate-model = Model mowy
cap-generate-vad = Model VAD
cap-generate-not-configured = Nie wybrano
cap-generate-source-limit = Wybierz jeden odblokowany klip z przypisanym strumieniem audio mono lub stereo. Całe źródło może trwać do 10 minut; wybrany fragment musi mieścić się w limicie wybranego profilu modelu.
cap-generate-complete-limit = Całkowicie zdekodowane źródło przekracza 10 minut.
cap-generate-request-limit = Wybrany fragment audio przekracza 60 sekund.
cap-generate-audio-stream = Strumień audio (indeks w pliku)
cap-generate-language = Język rozpoznawania
cap-generate-en = Angielski
cap-generate-de = Niemiecki
cap-generate-cancel = Anuluj generowanie
cap-generate-apply = Zastosuj sprawdzone napisy
cap-generate-review = Sprawdź napisy
cap-generate-include = Uwzględnij napis
cap-generate-edit-text = Tekst szkicu napisu
cap-generate-empty = Nie zwrócono napisów mowy.
cap-generate-preparing = Przygotowywanie oryginalnego dźwięku…
cap-generate-starting = Ładowanie modeli mowy…
cap-generate-recognizing = Rozpoznawanie mowy…
cap-generate-cancelling = Anulowanie i oczekiwanie na zakończenie rozpoznawania…
cap-generate-cancelled = Generowanie anulowane.
cap-generate-stale = Źródło lub kontekst edycji uległ zmianie. Wygeneruj nowy szkic.
cap-generate-failed = Nie udało się wygenerować napisów.
cap-generate-applied = Dodano sprawdzone napisy. Istniejące napisy zachowano.
cap-generate-invalid-cues = Każdy uwzględniony napis musi mieścić się w wybranym klipie, trwać co najmniej 1 ms i zawierać tekst. Limit: 4096 napisów, 64 KiB na napis i łącznie 1 MiB tekstu.

cap-generate-start = Rozpocznij rozpoznawanie
cap-generate-original-source = Analizuje oryginalne źródło przed głośnością, wyciszeniem i efektami dźwiękowymi.
cap-generate-runtime-missing = Zweryfikowany program rozpoznawania jest niedostępny. Użyj pełnego pakietu aplikacji.
cap-generate-model-mismatch = Wybrane pliki nie odpowiadają obsługiwanym modelom small-q8 i Silero VAD.

# Explicit clip-bound audio stream selection.
prop-audio-stream = Ścieżka audio
prop-audio-stream-option = Ścieżka { $index } · { $channels } kan. · { $rate } Hz
prop-audio-stream-missing = Ścieżka { $index } niedostępna
prop-audio-stream-help = Zmienia odtwarzanie, eksport i przyszłe generowanie napisów. Istniejące napisy pozostają bez zmian.
prop-audio-stream-unsupported = Można wybrać tylko ścieżki mono lub stereo z prawidłową częstotliwością próbkowania.
prop-audio-stream-unavailable = Wybór ścieżki jest niedostępny dla tego źródła lub zablokowanego klipu.
prop-audio-stream-stale = Źródło się zmieniło. Otwórz ponownie menu ścieżki audio.

## Reviewed audio alignment
align-audio = Wyrównaj dźwięk
align-audio-help = Wybierz dwa klipy z normalną prędkością i dźwiękiem mono lub stereo oraz zakres 3–60 sekund w każdym źródle. Każde pełne źródło może trwać najwyżej 600 sekund. Przed analizą potwierdź strumienie audio.
align-audio-batch-help = Wybierz jeden klip odniesienia i maksymalnie { $max } klipów do przesunięcia. Użyj klipów mono lub stereo z normalną prędkością oraz wybranymi fragmentami po 3–60 sekund ze źródeł nie dłuższych niż 600 sekund. Potwierdź wyświetlone strumienie audio. Wszystkie wybrane klipy docelowe muszą być prawidłowe; w przeciwnym razie żaden nie zostanie zmieniony.
align-audio-audition-target = Fragment odsłuchu { $index }: { $name }
align-audio-batch-audition-help = Wybierz fragment odsłuchu klipu docelowego, a następnie porównaj pełny miks pierwotny lub wyrównany. Wybranie innego klipu zatrzymuje bieżący odsłuch.
align-audio-reference = Odniesienie
align-audio-target = Klip do przesunięcia
align-audio-confirm-streams = Potwierdzam wyświetlone strumienie audio i indeksy w pliku
align-audio-analyze = Analizuj
align-audio-cancel = Anuluj
align-audio-original = Odsłuchaj oryginał
align-audio-aligned = Odsłuchaj wyrównanie
align-audio-stop = Zatrzymaj odsłuch
align-audio-apply = Zastosuj wyrównanie
align-audio-idle = Wybierz odniesienie i cel, a następnie potwierdź ich strumienie audio.
align-audio-analyzing = Analizowanie oryginalnego dźwięku…
align-audio-cancelling = Zatrzymywanie analizy i odsłuchu…
align-audio-cancelled = Anulowano. Nowe zadanie czeka na zakończenie bieżącego przetwarzania.
align-audio-stale = Źródło lub stan edytora uległ zmianie. Przeprowadź analizę ponownie.
align-audio-failed = Nie udało się ukończyć operacji.
align-audio-ready = Wyrównanie jest gotowe do sprawdzenia.
align-audio-applied = Wyrównanie zastosowano.
align-audio-offset = Proponowane przesunięcie
align-audio-similarity = Podobieństwo
align-audio-margin = Przewaga nad innymi przesunięciami
align-audio-overlap = Zgodny zakres nakładania
align-audio-audition-help = Porównanie samego dźwięku, do 10 sekund. Oryginalny obraz i zapisana pozycja odtwarzania pozostają bez zmian. Podobieństwo i przewaga nie są prawdopodobieństwami.
align-audio-details = Szczegóły techniczne

# Timed screen/camera layouts
timed-layout-title = Układy w czasie
timed-layout-help = Wybierz ekran i kamerę, a następnie sprawdź edytowalną sekwencję układów. Ukryte obrazy zachowują dźwięk.
timed-layout-screen = Ekran
timed-layout-camera = Kamera
timed-layout-camera-missing = Brakuje pliku kamery. Połącz go ponownie lub sprawdź układ tylko z ekranem.
timed-layout-review-screen-only = Sprawdź wariant zastępczy tylko z ekranem
timed-layout-screen-only-help = Ten szkic używa ekranu przez cały przedział czasu układu. Zastosowanie zmienia tylko układ. Połącz ponownie plik kamery, aby przywrócić jej obraz i ewentualny dźwięk zapisany w pliku.
timed-layout-review = Sprawdź wybraną parę
timed-layout-add = Dodaj zmianę przy głowicy
timed-layout-segments = Zmiany układu
timed-layout-start = Początek sekwencji
timed-layout-end = Koniec sekwencji
timed-layout-boundary = Zmiana w
timed-layout-preset = Szablon układu
timed-layout-transition = Czas przejścia
timed-layout-limited = Przejście ogranicza następna zmiana lub koniec sekwencji.
timed-layout-aspect = Format układu
timed-layout-aspect-canvas = Obszar projektu
timed-layout-preserve = Zachowaj obecną formę
timed-layout-rounded = Zaokrąglony prostokąt
timed-layout-shape-whole = Kształt kamery dotyczy całego klipu kamery, również poza sekwencją.
timed-layout-overrides = Ustawienia
timed-layout-position = Przesunięcie pozycji (obszar)
timed-layout-stale = Ten szkic jest nieaktualny. Sprawdź ponownie wybraną parę.
timed-layout-source = Wybierz dwa dostępne źródła wideo.
timed-layout-locked = Odblokuj obie ścieżki i grupę nadrzędną.
timed-layout-detach = Odłącz przepis układu
timed-layout-detach-help = Usuwane są tylko metadane układu. Klatki kluczowe pozostają do ręcznej edycji.
timed-layout-preview = Podgląd szkicu
timed-layout-preview-time = Czas podglądu
timed-layout-pip = Obraz w obrazie
timed-layout-side-by-side = Obok siebie
timed-layout-top-bottom = Góra i dół
timed-layout-screen-only = Tylko ekran
timed-layout-camera-only = Tylko kamera

timed-layout-error-same = Ekran i kamera muszą być różnymi klipami.
timed-layout-error-order = Umieść kamerę na ścieżce nad ekranem lub zamień role.
timed-layout-error-overlap = Klipy nie mają wspólnego widocznego przedziału.
timed-layout-error-range = Granice układu muszą mieścić się w obu klipach.
timed-layout-error-options = Obszar, kadrowanie lub przesunięcie jest nieprawidłowe.
timed-layout-error-animation = Ręczna animacja, obrót lub inne sterowanie geometrią koliduje z układem.
timed-layout-error-recipe = Przepis nie pasuje już do klipów. Odłącz metadane, zachowując klatki kluczowe; brakujący partner nie jest automatycznie zastępowany.

# Explicit local automation session and output grants.
automation-title = Automatyzacja lokalna
automation-off = Automatyzacja jest wyłączona
automation-help = Udostępnij bieżący projekt jednemu zaufanemu klientowi lokalnemu do podglądu i dozwolonych edycji, w tym tekstu napisów. Dodatkowe pliki i jednorazowe nagranie obszaru wymagają wyraźnej zgody.
automation-share = Udostępnij bieżący projekt
automation-disable = Wyłącz automatyzację
automation-waiting = Oczekiwanie na uwierzytelnionego klienta
automation-connected = Klient połączony
automation-retiring = Kończenie aktywnej pracy…
automation-connection = Połączenie
automation-copy-connection = Kopiuj połączenie
automation-secret = Sekret sesji
automation-reveal = Pokaż sekret
automation-hide = Ukryj sekret
automation-copy-secret = Kopiuj sekret
automation-secret-hidden = Sekret ukryty
automation-secret-help = Nie ujawniaj tego sekretu. Wyłączenie automatyzacji go unieważnia. Zamknięcie tego okna pozostawia sesję aktywną.
automation-targets = Zatwierdzone miejsca docelowe
automation-grant-help = Wybierz nowy plik. Zgoda dotyczy tylko tego dokładnego miejsca; istniejące pliki nie są nadpisywane.
automation-save-target = Kopia projektu
automation-export-target = Eksport MP4
automation-grant-save = Wybierz miejsce zapisu projektu…
automation-grant-export = Wybierz miejsce eksportu…
automation-no-target = Brak zatwierdzonego miejsca
automation-export-profile = Eksport: cały projekt główny, bieżące płótno i liczba klatek, MP4 H.264/AAC.
automation-last-command = Ostatnie polecenie
automation-error = Szczegóły
automation-close = Zamknij okno
automation-edit = Edycja automatyczna
automation-job = Ostatnie zadanie
automation-cancel-job = Anuluj zadanie
automation-enable-failed = Nie można uruchomić lokalnej automatyzacji.

# Explicit approval of exact automation inputs.
automation-inputs = Zatwierdzone pliki wejściowe
automation-input-help = Wybierz projekt lub multimedia, a następnie sprawdź i zatwierdź wszystkie pliki na liście. Sam wybór nie otwiera ani nie importuje plików.
automation-project-dirty-help = Przed otwarciem zatwierdzonego projektu zapisz lub odrzuć bieżące zmiany za pomocą zwykłych funkcji projektu. Automatyzacja nie może ich odrzucić.
automation-project-input = Projekt do otwarcia
automation-media-input = Multimedia do importu
automation-no-input = Nie zatwierdzono plików wejściowych
automation-choose-project = Wybierz projekt do otwarcia…
automation-choose-media = Wybierz multimedia do importu…
automation-pending-input = Sprawdź dostęp do plików
automation-pending-help = Zgoda pozwala tej sesji odczytywać wszystkie poniższe pliki. Klient nadal musi zażądać ich otwarcia lub importu.
automation-approve-input = Zatwierdź wszystkie pliki z listy
automation-cancel-input = Anuluj zatwierdzanie plików
automation-input-lifetime = Zatwierdzone pliki zasobów pozostają zablokowane przed zmianą i usunięciem do zamknięcia aplikacji, nawet po wyłączeniu automatyzacji. Pliki towarzyszące nie są wczytywane automatycznie.
automation-input-resource = Zasób projektu
automation-input-cursor-data = Zarejestrowane dane wskaźnika

# Root-time HTML training authoring and player.
training-title = Szkolenie HTML
training-add-question = Dodaj pytanie przy głowicy
training-add-hotspot = Dodaj hotspot przy głowicy
training-questions = Pytania
training-hotspots = Hotspoty nawigacyjne
training-new-question = Nowe pytanie
training-new-hotspot = Nowy hotspot
training-prompt = Treść pytania
training-choice = Odpowiedź
training-correct-choice = Prawidłowa odpowiedź
training-correct = Prawidłowa
training-add-choice = Dodaj odpowiedź
training-remove-choice = Usuń odpowiedź
training-feedback-correct = Informacja po prawidłowej odpowiedzi
training-feedback-incorrect = Informacja po błędnej odpowiedzi
training-label = Etykieta hotspotu
training-time = Czas pytania
training-start = Początek
training-end = Koniec
training-target = Cel skoku
training-rectangle = Prostokąt w obrazie wideo (0–1)
training-x = X
training-y = Y
training-width = Szerokość
training-height = Wysokość
training-threshold = Próg zaliczenia
training-preview = Szkic układu (bez wideo)
training-preview-time = Czas podglądu
training-up = Przesuń w górę
training-down = Przesuń w dół
training-delete = Usuń element
training-apply = Zastosuj szkolenie
training-cancel = Anuluj szkolenie
training-help = Pytania i nawigacja dotyczą tylko eksportu HTML. Czasy są stałe w głównej kompozycji; edycja klipów ich nie przesuwa. Wszystkie główne ścieżki muszą być odblokowane.
training-stale = Projekt, wybór lub stan edycji się zmienił. Anuluj i otwórz edytor ponownie.
training-invalid = Popraw nieprawidłowe pola przed zastosowaniem.
training-outside = Niektóre czasy wykraczają poza bieżący projekt. Możesz zastosować metadane, ale popraw czasy przed eksportem HTML.
training-question-type = Typ pytania
training-type-single = Jednokrotny wybór
training-type-multiple = Wiele odpowiedzi
training-type-true-false = Prawda/fałsz
training-weight = Punkty
training-true = Prawda
training-false = Fałsz
training-multiple-help = Prawidłowe odpowiedzi: zaznacz każdą prawidłową odpowiedź. Uczestnicy zdobywają punkty tylko wtedy, gdy ich wybór dokładnie się zgadza.
training-needs-correct = Zaznacz co najmniej jedną prawidłową odpowiedź.
html-player-training = Szkolenie
html-player-questions = Pytania
html-player-navigation = Nawigacja
html-player-submit-answer = Zatwierdź odpowiedź
html-player-continue-video = Kontynuuj wideo
html-player-restart-attempt = Rozpocznij próbę ponownie
html-player-correct = Prawidłowa
html-player-incorrect = Nieprawidłowa
html-player-unanswered = Bez odpowiedzi
html-player-answered = Odpowiedziano
html-player-completed = Ukończono
html-player-incomplete = Nie ukończono
html-player-passed = Zaliczono
html-player-failed = Nie zaliczono
html-player-score = Wynik
html-player-answer-progress = Odpowiedzi
html-player-select-answer = Wybierz odpowiedź przed zatwierdzeniem.
html-player-no-hotspots = W tej chwili nie ma hotspotów nawigacyjnych.
html-player-training-unavailable = Interaktywne szkolenie wymaga JavaScript w tej przeglądarce.
html-player-training-usage = Odpowiedzi pozostają w tej karcie. Ponowny start usuwa próbę. Przyciski nawigacji zachowują stan odtwarzania. Pytań i hotspotów używaj w widoku strony; natywny pełny ekran wideo może je ukryć.
html-player-true = Prawda
html-player-false = Fałsz
html-player-select-all = Zaznacz wszystkie prawidłowe odpowiedzi.
export-html-training-invalid = Popraw pytania lub czasy hotspotów przed eksportem HTML.
export-html-training-range = Widoczny hotspot nawigacyjny wskazuje czas poza zakresem eksportu.
export-html-training-time = Czasów szkolenia nie można bezpiecznie przedstawić w odtwarzaczu HTML.

# Explicit SCORM 1.2 delivery and LMS session messages.
export-delivery-scorm12 = SCORM 1.2 (Wersja wstępna)
export-scorm-profile = Wstępny pakiet SCORM 1.2 z jednym SCO do przesłania do LMS. Bez LMS strona umożliwia ćwiczenie bez śledzenia wyników. Bez obsługi SCORM 2004 ani deklaracji certyfikacji.
html-scorm-title = Śledzenie w LMS
html-scorm-help = Wersja rozwojowa: zgodność dodatkowych plików kontrolnych XML i współpraca z rzeczywistymi systemami LMS nie zostały jeszcze zweryfikowane. Jawne zastąpienie nadpisuje wcześniejsze zapisane postępy bieżącą lokalną próbą.
html-scorm-retry = Ponów zapis
html-scorm-exit = Zapisz i zakończ
html-scorm-practice = Kontynuuj bez śledzenia
html-scorm-replace = Nadpisz zapisane postępy tą próbą
html-scorm-restart = Rozpocznij ćwiczenie od nowa
export-scorm-title = Tytuł zawiera znaki, których nie można przedstawić w XML 1.0.
export-scorm-size = SCORM 1.2 wymaga pakietu ZIP32 mniejszego niż 4 GiB, wraz ze wszystkimi plikami i metadanymi archiwum.
html-scorm-saved = Postępy zapisane.
html-scorm-save-failed = Nie udało się zapisać postępów. Jawnie ponów zapis.
html-scorm-finished = Sesja LMS zakończona.
html-scorm-finish-unsaved = Sesja LMS zakończona z niezapisanymi postępami.
html-scorm-finish-failed = Nie udało się zakończyć sesji LMS.
html-scorm-practice-unsaved = Ćwiczenie bez śledzenia; poprzednie postępy nie zostały zapisane.
html-scorm-untracked-practice = Ćwiczenie bez śledzenia wyników.
html-scorm-relaunch-required = Uruchom ponownie z LMS, aby rozpocząć sesję ze śledzeniem wyników.
html-scorm-resume-conflict = Zapisane postępy są nieprawidłowe lub należą do innego eksportu. Wybierz ćwiczenie bez śledzenia albo jawnie nadpisz postępy tą lokalną próbą.
html-scorm-api-unavailable = Nie znaleziono API LMS. To ćwiczenie nie śledzi wyników.
html-scorm-initialize-failed = Nie udało się rozpocząć sesji LMS. To ćwiczenie nie śledzi wyników.
html-scorm-read-only-mode = Tryb przeglądania lub powtórki LMS: ćwiczenie bez śledzenia wyników.
html-scorm-video-metadata = Oczekiwanie na metadane wideo.
html-scorm-read-failed = Nie udało się odczytać postępów z LMS. To ćwiczenie nie śledzi wyników.

html-scorm-training-help = Sprawdź poniżej status platformy edukacyjnej, aby upewnić się, że postęp został zapisany. „Rozpocznij ćwiczenie od nowa” kończy śledzenie przed usunięciem lokalnej próby. Pytań i hotspotów używaj w widoku strony; natywny pełny ekran wideo może je ukryć.

# Embedded static SVG artwork.
svg-import-title = Importuj grafikę SVG
svg-artwork = Grafika SVG
svg-import-unavailable = Nie można wstawić SVG w bieżącym stanie edycji. Zakończ aktywną operację i użyj odblokowanej kompozycji.
svg-import-size-limit = Wybierz zwykły plik SVG o rozmiarze do 2 MiB.
svg-import-read-error = Nie udało się odczytać pliku SVG: { $details }
svg-import-invalid = Ten SVG wykracza poza obsługiwany statyczny podzbiór lub jest nieprawidłowy: { $details }
svg-import-time-limit = Na osi czasu nie ma dość reprezentowalnego czasu na nieruchomy klip SVG.
svg-colors = Kolory SVG
svg-colors-help = Jednolite wypełnienie i obrys każdej figury można zmieniać osobno. Reset przywraca zaimportowany kolor, zachowując krycie farby.
svg-paint-fill = Figura { $number }: wypełnienie
svg-paint-stroke = Figura { $number }: obrys
svg-original-color = Zaimportowany kolor: { $color }
svg-reset-color = Resetuj

# Embedded Lottie shape animation.
lottie-import-title = Importuj animację Lottie
lottie-artwork = Animacja Lottie
lottie-import-unavailable = Nie można wstawić Lottie w bieżącym stanie edycji. Zakończ aktywną operację i użyj odblokowanej kompozycji.
lottie-import-size-limit = Wybierz zwykły plik JSON Lottie o rozmiarze do 2 MiB; obsługiwane pakiety dotLottie v2 z jedną animacją mogą mieć do 8 MiB.
lottie-import-read-error = Nie udało się odczytać pliku JSON Lottie: { $details }
lottie-import-invalid = Ten plik Lottie wykracza poza obsługiwany podzbiór animacji figur lub jest nieprawidłowy: { $details }
lottie-import-time-limit = Na osi czasu nie ma dość reprezentowalnego czasu na animację Lottie.
lottie-colors = Kolory Lottie
lottie-import-help = Osadzona animacja figur używa czasu źródłowego bez automatycznego zapętlania. Obsługiwane są pliki JSON i zgodne pakiety dotLottie v2 z jedną animacją; zasoby zewnętrzne, motywy i maszyny stanów nie są obsługiwane.
lottie-paint-fill = Warstwa { $layer }, figura { $number }: wypełnienie
lottie-paint-stroke = Warstwa { $layer }, figura { $number }: obrys


# Screenshot tutorial authoring
tutorial-title = Utwórz samouczek ze zrzutów ekranu
tutorial-help = Ułóż do 32 zrzutów jako edytowalne klipy. Podpisy, wyróżnione obszary i znaczniki kliknięć są opcjonalne. Pliki obrazów pozostają zewnętrzne. Czasy edytuje się w milisekundach.
tutorial-add = Dodaj zrzuty ekranu…
tutorial-steps = Kroki
tutorial-duration = Czas trwania kroku
tutorial-label = Podpis
tutorial-focus = Wyróżnij obszar
tutorial-x = X
tutorial-y = Y
tutorial-width = Szerokość
tutorial-height = Wysokość
tutorial-click = Pokaż znacznik kliknięcia
tutorial-click-time = Czas kliknięcia w kroku
tutorial-transition = Przejście do następnego kroku
tutorial-cut = Cięcie
tutorial-dissolve = Przenikanie
tutorial-dissolve-time = Czas przenikania
tutorial-effective-dissolve = Rzeczywiste przenikanie w podglądzie
tutorial-last-cut = Ostatni krok nie ma przejścia wyjściowego.
tutorial-preview = Podgląd samouczka
tutorial-preview-time = Czas podglądu
tutorial-total = Łączny czas
tutorial-placement = Wstaw na nowych ścieżkach od
tutorial-up = Przesuń wcześniej
tutorial-down = Przesuń później
tutorial-remove = Usuń krok
tutorial-insert = Wstaw samouczek
tutorial-close = Zamknij
tutorial-loading = Odczytywanie zrzutów…
tutorial-empty = Dodaj pliki PNG, JPEG lub BMP i sprawdź ich kolejność.
tutorial-stale = Dokument lub kontekst edycji uległ zmianie. Zamknij ten szkic i otwórz nowy samouczek.
tutorial-error = Nie udało się utworzyć samouczka: { $details }
tutorial-cancelled = Anulowano wczytywanie zrzutów ekranu.
tutorial-unavailable = Samouczki ze zrzutów ekranu są niedostępne w bieżącym kontekście edycji.

# Custom color effect review
custom-color-title = Własny efekt koloru
custom-color-import = Importuj pakiet efektu…
custom-color-enabled = Efekt włączony
custom-color-defaults = Zresetuj parametry
custom-color-remove = Usuń efekt
custom-color-preview = Podgląd efektu
custom-color-pause = Aby wyświetlić podgląd, wstrzymaj na widocznej klatce wybranego klipu.


# Explicit one-shot automation recording
automation-session-help = Udostępnij bieżący projekt i jego otwarte zasoby jednemu lokalnemu klientowi. Dodatkowe pliki wymagają wyraźnej zgody. W Windows nagrywanie wymaga osobnej, jednorazowej zgody poniżej.
automation-recording-title = Jednorazowe nagranie ekranu
automation-recording-help = Wybierz obszar i folder, a następnie zezwól na jedno nagranie. Dopiero po zatwierdzeniu może je rozpocząć uwierzytelniony klient. Tylko wideo, 30 kl./s, odliczanie 3 sekund; bez dźwięku i kamery internetowej.
automation-recording-lifetime = Rozłączenie lub wyłączenie automatyzacji bezpiecznie zatrzymuje jej aktywne nagranie. Zamknięcie tego okna nie kończy sesji. Zgoda nie jest zapisywana dla przyszłych sesji.
automation-recording-region = Wybrany obszar ekranu
automation-recording-choose-region = Wybierz obszar nagrania…
automation-recording-directory = Folder zarządzanych nagrań
automation-recording-choose-directory = Wybierz folder nagrania…
automation-recording-none = Nie wybrano
automation-recording-managed = Numerowane, zarządzane nagrania są zapisywane w tym folderze. Ruchy kursora i kliknięcia są zapisywane razem z filmem.
automation-recording-approve = Zezwól jeden raz
automation-recording-approved = Zezwolono na jedno nagranie; oczekiwanie na żądanie klienta.
automation-recording-cancel = Cofnij zgodę na nagrywanie
automation-recording-active = Nagrywanie przez automatyzację
automation-recording-queued = Żądanie nagrania w kolejce
automation-recording-countdown = Odliczanie przed nagraniem
automation-recording-starting = Uruchamianie nagrania…
automation-recording-recording = Nagrywanie trwa
automation-recording-paused = Nagranie wstrzymane
automation-recording-retiring = Zatrzymywanie i finalizowanie nagrania…
automation-recording-importing = Importowanie nagrania…
automation-recording-completed = Nagranie ukończone
automation-recording-failed = Nagranie nie powiodło się
automation-recording-recoverable = Nagranie wymaga odzyskania
automation-recording-cancelled = Nagranie anulowane

recorder-mic-test-start = Testuj mikrofon
recorder-mic-test-stop = Zatrzymaj test
recorder-mic-test-opening = Otwieranie mikrofonu…
recorder-mic-test-stopping = Zatrzymywanie testu mikrofonu…
recorder-mic-test-help = Pokazuje bieżący poziom sygnału wybranego mikrofonu.
recorder-mic-test-level = Poziom wejściowy { $db } dB
recorder-mic-test-error = Test mikrofonu nie powiódł się — { $details }
recorder-mic-test-before-recording = Zatrzymaj test mikrofonu przed nagrywaniem.

scene-package-title = Scene Package z nagraniem
scene-package-private = Prywatny format techniczny: recording-basic-1. Eksportuje utrwaloną kompozycję główną, a nie projekt ani pakiet źródeł.
scene-package-prepare = Przygotuj nagranie
scene-package-publish = Potwierdź i utwórz pakiet
scene-package-idle = Wybierz magazyn renderów, a następnie przygotuj nagranie.
scene-package-preparing = Przygotowywanie pełnego nagrania…
scene-package-publishing = Tworzenie pakietu…
scene-package-cancelled = Anulowano. Przed ponownym rozpoczęciem poczekaj na zakończenie zadania w tle.
scene-package-stale = Dokument źródłowy lub zaznaczenie uległy zmianie. Zamknij ten przegląd i otwórz go ponownie.
scene-package-ready = Nagranie przygotowane. Sprawdź obraz, dźwięk i deklaracje przeznaczone do wysłania.
scene-package-reused = Zweryfikowane zapisane nagranie użyte ponownie bez ponownego kodowania.
scene-package-saved = Pakiet utworzony.
scene-package-failed = Operacja nie powiodła się. Istniejące pliki zostały zachowane.
scene-package-worker-failed = Zadanie przygotowania nagrania nieoczekiwanie się zatrzymało.
scene-package-render = Utrwalony render
scene-package-store-note = Wybierz trwały folder, którym zarządzasz. Niezmieniona utrwalona zawartość ponownie wykorzystuje zapisany MP4, także po ponownym otwarciu projektu. Jeśli znane nagranie zniknie lub zostanie zmienione, operacja zostaje odrzucona; takie nagrania nigdy nie są zastępowane bez powiadomienia.
scene-package-store = Wybierz magazyn renderów…
scene-package-initialize = Zainicjuj wybrany pusty folder jako nowy magazyn renderów
scene-package-marked = Użyj zaznaczonego zakresu głównej osi czasu
scene-package-codec = Oryginalne media · bieżące płótno i liczba klatek na sekundę · H264/AAC, 48 kHz, stereo · napisy wtopione w obraz · rozdziały w manifeście
scene-package-outgoing = Wysyłane nagranie i rozdziały
scene-package-inventory = Zawartość: manifest.json, media/recording.mp4 i tekst licencji tylko wtedy, gdy został dołączony. Bez oryginałów, pliku projektu, transkrypcji i dzienników danych wejściowych.
scene-package-preview = Sprawdź obraz i dźwięk
scene-package-play = Odtwórz do przeglądu
scene-package-pause = Wstrzymaj przegląd
scene-package-position = Pozycja przeglądu
scene-package-sound = Włącz dźwięk podczas tego przeglądu
scene-package-silent = Przeglądaj bez dźwięku
scene-package-destination = Miejsce docelowe nowego pakietu — istniejące pliki nie będą nadpisywane
scene-package-choose-output = Wybierz miejsce docelowe pakietu…
scene-package-name = Tytuł pakietu (opcjonalnie)
scene-package-language = Kod języka mówionego (opcjonalnie, na przykład de lub en)
scene-package-rights = Prawa i załączona licencja
scene-package-rights-note = To Twoje deklaracje. Zezwolenie na rozpowszechnianie wyrenderowanego nagrania jako osobnego pliku jest odrębne od zezwolenia na edycję, renderowanie lub publikowanie jego źródeł.
scene-package-redistributable = Zezwalam na rozpowszechnianie wyrenderowanego nagrania jako osobnego pliku
scene-package-license = Identyfikator licencji lub undeclared
scene-package-source = Źródło informacji o prawach
scene-package-attribution = Uznanie autorstwa (opcjonalnie)
scene-package-license-attach = Dołącz poniższy tekst licencji w UTF8
scene-package-license-text = Dokładny tekst wysyłanej licencji (do 1 MiB)
scene-package-declarations = Deklaracje pochodzenia i ujawnienia informacji
scene-package-provenance-note = Domyślnie pochodzenie jest nieznane, a ujawnienie informacji niezweryfikowane. Nazwy, metody nagrywania i skróty plików nie potwierdzają pochodzenia. Poniższe deklaracje są przypisywane Tobie, a aplikacja nie potwierdza ich autentyczności.
scene-package-unknown = Pochodzenie nieznane
scene-package-nonsynthetic = Oświadczam, że to nagranie nie jest syntetyczne
scene-package-synthetic = Oświadczam, że to nagranie zawiera treści syntetyczne
scene-package-declarer = Imię i nazwisko osoby składającej deklarację
scene-package-confirmer = Imię i nazwisko osoby potwierdzającej informacje o AI
scene-package-confirmer-required = Pakiet wskazuje części nagrania wygenerowane przez AI oraz osobę, która to potwierdza. Wpisz swoje imię i nazwisko, aby utworzyć pakiet.
scene-package-reason = Kod przyczyny treści syntetycznych (małe litery i łączniki)
scene-package-deepfake = Decyzja o ujawnieniu użycia deepfake
scene-package-genai = Decyzja o ujawnieniu użycia generatywnej AI w YouTube
scene-package-unreviewed = Niezweryfikowane
scene-package-yes = Tak
scene-package-no = Nie
scene-package-reviewer = Imię i nazwisko osoby sprawdzającej
scene-package-reviewed = Sprawdziłem(-am) to nagranie do wysłania, jego zawartość i moje deklaracje.

# Session-only shotlist metadata guide.
shotlist-title = Przewodnik po liście ujęć…
shotlist-session-note = Prywatny przewodnik oparty wyłącznie na metadanych, dostępny w tej sesji. Projekt, media i historia cofania pozostają bez zmian.
shotlist-choose = Wybierz pakiet…
shotlist-analyze = Przeanalizuj pakiet
shotlist-confirm = Zatwierdź przewodnik
shotlist-idle = Wybierz pakiet, a następnie go przeanalizuj.
shotlist-analyzing = Sprawdzanie metadanych, archiwum i skrótów plików…
shotlist-verifying = Ponowne sprawdzanie zachowanego pakietu przed zatwierdzeniem…
shotlist-ready = Przejrzyj proponowany przewodnik i zmiany przed zatwierdzeniem.
shotlist-cancelled = Anulowano. Poprzedni przewodnik pozostaje bez zmian.
shotlist-stale = Edytor lub zaznaczenie uległy zmianie. Przeanalizuj ponownie przed zatwierdzeniem.
shotlist-no-change = Brak zmian w przewodniku. Istniejący pakiet i zaznaczenie zostają zachowane.
shotlist-adopted = Przewodnik zatwierdzony na czas tej sesji.
shotlist-refused = Pakiet lub aktualizacja zostały odrzucone. Poprzedni przewodnik pozostaje bez zmian.
shotlist-progress = Pliki { $files }/{ $total } · bajty { $bytes }/{ $all }
shotlist-candidate = Proponowany przewodnik
shotlist-separate = Ten projekt otrzyma osobny przewodnik. Istniejące przewodniki zostają zachowane.
shotlist-update-summary = Dodane { $added } · usunięte { $removed } · zmienione { $revised } · zmiany prezentacji { $presentation }
shotlist-update-details = Przejrzyj szczegóły aktualizacji
shotlist-canvas-change = Docelowy obszar obrazu ulega zmianie; istniejące powiązania z nagranymi dublami pozostałyby bez zmian.
shotlist-forget = Zamknij ten przewodnik sesji
shotlist-report = Raport weryfikacji
shotlist-accepted = Zaakceptowano przez profil obsługujący wyłącznie metadane.
shotlist-unperformed = Nie wykonano:
# Session-only shotlist guide. Foreign field values are displayed separately.
shotlist-guide-empty = W tym przewodniku nie ma dostępnych ujęć.
shotlist-guide-previous = Poprzednie ujęcie
shotlist-guide-next = Następne ujęcie
shotlist-guide-position = Ujęcie { $position } z { $total }
shotlist-guide-canvas = Docelowy obszar obrazu: { $width } × { $height } · { $num }/{ $den } fps · { $rate } Hz
shotlist-guide-media-ignored = Wymienione media sprawdzono wyłącznie na podstawie skrótów. Ten przewodnik nie dekoduje ani nie wyświetla mediów.
shotlist-guide-scene = Scena
shotlist-guide-shot-title = Tytuł ujęcia
shotlist-guide-instruction = Instrukcje nagrywania
shotlist-guide-narration = Tekst telepromptera
shotlist-guide-target = Docelowy czas trwania: { $seconds } s · { $ticks } flicks
shotlist-guide-reference-ignored = To ujęcie ma obraz referencyjny. Nie jest on wyświetlany w profilu shotlist-meta-1.

# Guided take-session controls; translated from the approved 71-key block.
take-session-title = Sesja dubli z przewodnikiem
take-session-note = Metadane sesji są zapisywane w wybranym folderze, oddzielnie od historii cofania edytora. Odrzucenie zachowuje nagrania źródłowe, a numery dubli nigdy nie są używane ponownie.
take-session-create = Utwórz folder sesji…
take-session-open = Otwórz folder sesji…
take-session-update-guide = Aktualizuj z bieżącego przewodnika
take-session-prepare = Przygotuj zachowane duble
take-session-review = Sprawdź pakiet do wysłania
take-session-new-workspace = Nowy obszar roboczy dubla
take-session-record-setup = Konfiguruj nagrywanie…
take-session-record-note = Nagrywanie rozpoczyna się wyłącznie z poziomu jego elementów sterujących. Mikrofon, kamera, dźwięk systemowy i rejestrowanie klawiszy pozostają wyłączone do czasu ich jawnego wybrania w tych elementach.
take-session-open-take = Otwórz edytowalny projekt dubla
take-session-discard = Odrzuć dubel
take-session-restore = Przywróć dubel
take-session-preferred = Preferowany dla tego ujęcia
take-session-rerender = Renderuj jako nową zawartość na bieżącym płótnie
take-session-folder = Folder sesji
take-session-identity = ID sesji
take-session-no-session = Utwórz lub otwórz folder sesji, aby zachować tożsamości i historię dubli.
take-session-no-guide = Najpierw wybierz zaakceptowany przewodnik po ujęciach.
take-session-guide = Bieżący zaakceptowany przewodnik
take-session-package-id = ID pakietu listy ujęć
take-session-project-ref = Odwołanie do projektu źródłowego
take-session-guide-revision = Rewizja przewodnika
take-session-select-shot = Wybierz ujęcie
take-session-shot-id = ID ujęcia
take-session-shot-revision = Rewizja ujęcia
take-session-captured-revision = Rewizja ujęcia w chwili nagrania
take-session-workspace = Obszar roboczy dubla z przewodnikiem
take-session-takes = Duble sesji
take-session-no-takes = Brak dostępnych dubli. Sam obszar roboczy nie jest nagraniem.
take-session-row = Dubel { $number } · ujęcie { $shot } · { $id }
take-session-take-id = Niezmienny ID dubla
take-session-number = Numer dubla: { $number }
take-session-kept = Zachowany
take-session-discarded = Odrzucony — pomijany w eksporcie
take-session-finalizing = Finalizowanie nagrania
take-session-recovery = Wymagane odzyskiwanie
take-session-revised-binding = Ten dubel zachowuje wcześniejszą rewizję ujęcia. Aktualizacja przewodnika nie zmienia jego powiązania.
take-session-removed-binding = Tego ujęcia nie ma już w przewodniku. Dubel i powiązanie z chwili nagrania zostają zachowane.
take-session-recorded-at = Rozpoczęcie nagrania
take-session-no-recorded-at = Znacznik czasu rozpoczęcia nagrania jest niedostępny.
take-session-format = { $width } × { $height } · { $num }/{ $den } kl./s · { $rate } Hz
take-session-opening = Otwieranie sesji…
take-session-updating = Aktualizowanie migawki przewodnika…
take-session-preparing = Przygotowywanie wersji zachowanych dubli…
take-session-verifying = Weryfikowanie zachowanych mediów do wysłania…
take-session-publishing = Publikowanie nowego pakietu…
take-session-retiring = Oczekiwanie na zakończenie uruchomionej pracy…
take-session-progress = Ukończono { $done }/{ $total }
take-session-outgoing = Sprawdź duble do wysłania
take-session-confirm = Potwierdź nowy pakiet
take-session-inventory-note = Wysyłane są tylko zachowane, wyrenderowane duble, manifest.json i zadeklarowane pliki licencji. Nagrania źródłowe, edytowalne projekty i dzienniki są wykluczone. Istniejące pliki docelowe nigdy nie są zastępowane.
take-session-mixed-formats = Ponownie użyte wersje zachowują zapisany format. Edytowana lub świadomie ponownie wyrenderowana zawartość używa płótna bieżącego przewodnika; sprawdź każdy format poniżej.
take-session-version = Wersja zawartości: { $version }
take-session-reused = Ponowne użycie dokładnie tych samych zapisanych bajtów mediów
take-session-new-render = Nowo wyrenderowana wersja zawartości
take-session-media-size = Czas trwania: { $ticks } flicks · { $bytes } bajtów
take-session-media-hash = SHA256 wyrenderowanych mediów
take-session-content-hash = Skrót zawartości dubla
take-session-preview = Sprawdź ten dubel do wysłania
take-session-files = Zadeklarowane pliki do wysłania
take-session-file-bytes = { $bytes } bajtów
take-session-reviewed = Potwierdzam sprawdzenie wszystkich wysyłanych dubli, przypisań, wersji, formatów i moich deklaracji.
take-session-rights-note = Te deklaracje dotyczą wszystkich dołączonych, wyrenderowanych dubli. Zgoda na rozpowszechnianie osobnego pliku jest odrębna od zgody na edycję, renderowanie lub publikowanie jego źródeł.
take-session-redistributable = Zezwalam na rozpowszechnianie dołączonych, wyrenderowanych dubli jako osobnych plików
take-session-license-limit = Dołączona licencja UTF8 nie może przekraczać 1 MiB.
take-session-declarer-required = Deklaracja pochodzenia wymaga imienia i nazwiska osoby składającej deklarację.
take-session-declarations-invalid = Sprawdź prawa i pochodzenie: licencja i źródło informacji o prawach nie mogą być puste, kod przyczyny zawiera tylko małe litery, cyfry i łączniki, a dołączona licencja nie może być pusta.
take-session-provenance = Deklaracje pochodzenia wysyłanej zawartości
take-session-unmarked-only = Poniższa deklaracja dotyczy tylko dubli bez oznaczenia w wyrenderowanym pliku.
take-session-provenance-note = Domyślnie pochodzenie jest nieznane. Nazwy, metody rejestrowania i skróty plików nie dowodzą pochodzenia. Aplikacja nie uwierzytelnia Twoich jawnych deklaracji.
take-session-nonsynthetic = Deklaruję, że dołączone duble nie są syntetyczne
take-session-synthetic = Deklaruję obecność syntetycznej zawartości w dołączonych dublach
take-session-recording-active = Nagrywanie dubla z przewodnikiem

# Explicit acknowledgement of an uncertain earlier publication.
take-session-pending-title = Nierozstrzygnięta wcześniejsza publikacja
take-session-pending-note = Poprzednia próba mogła zakończyć się opublikowaniem archiwum przed przerwaniem. Brak plików nie dowodzi niepowodzenia. Na wszelki wypadek zachowaj proponowane wersje, aby uniknąć ponownego użycia ich tożsamości; nie oznacza to potwierdzenia, że archiwum zostało opublikowane.
take-session-pending-ack = Rozumiem, że te wersje zostaną zachowane jako potencjalnie opublikowane.
take-session-pending-keep = Zachowaj potencjalnie opublikowane wersje

# Explicit recovery of the originally assigned take recording.
take-session-recover-take = Odzyskaj dubel
take-session-confirm-recovery = Potwierdź zapisany punkt przywracania
take-session-recovery-note = Odzyskiwanie zachowuje pierwotny numer i czas rozpoczęcia tego dubla. Przejrzyj i zapisz przypisany mu obszar roboczy przed potwierdzeniem odzyskanego nagrania.
take-session-recovery-unavailable = Ten dubel nie ma możliwego do zweryfikowania powiązania z zarządzanym nagraniem. Zachowaj jego pliki i przejrzyj zapisany obszar roboczy lub standardowe propozycje odzyskiwania; utwórz nowy dubel dla innego nagrania. Tej rezerwacji nie można dokończyć przez powiązanie innego projektu.

# Explicit session-only speech model profiles.
cap-generate-profile = Profil modelu mowy
cap-generate-profile-small = Small Q8
cap-generate-profile-turbo = Large v3 Turbo Q8
cap-generate-profile-limit = Wybierz jeden odblokowany klip z dźwiękiem mono lub stereo. Całe źródło: do 10 minut. Wybrany fragment źródła: do { $seconds } sekund.
cap-generate-profile-session = Ten wybór obowiązuje tylko w bieżącej sesji. Jego zmiana usuwa wybór modelu mowy i wygenerowane propozycje; wybierz odpowiedni plik modelu.
cap-generate-profile-setup = Wybierz istniejące pliki wybranego modelu mowy i Silero VAD. Pliki są weryfikowane przed rozpoznawaniem; nie są automatycznie pobierane ani zastępowane innym modelem.
cap-generate-profile-small-download = To opcjonalne pobieranie obejmuje tylko Small Q8 i Silero VAD. Aby z niego skorzystać, wybierz Small Q8.
cap-generate-profile-mismatch = Wybrane pliki nie odpowiadają temu profilowi modelu mowy i obsługiwanemu Silero VAD.
cap-generate-turbo-request-limit = Large v3 Turbo Q8 wymaga, aby zarówno całe źródło, jak i wybrany fragment źródła trwały najwyżej 10 minut.
cap-generate-recognizing-part = Rozpoznawanie mowy, część { $part } z { $total }…
cap-generate-profile-limit-long = Wybierz jeden odblokowany klip z dźwiękiem mono lub stereo. Large v3 Turbo Q8 obsługuje źródła do dwóch godzin, a dłuższe niż 10 minut rozpoznaje w częściach.
cap-generate-long-limit = Całe zdekodowane źródło przekracza dwie godziny.

# Stored source transcripts (Stage A).
transcript-title = Transkrypcje źródłowe
transcript-open = Otwórz transkrypcje źródłowe
transcript-save = Zapisz sprawdzoną transkrypcję źródłową
transcript-save-all = Zapisuje wszystkie sprawdzone wiersze, także odznaczone dla napisów. Zapis zużywa tę wersję roboczą; zastosowanie napisów jest osobnym wyborem.
transcript-replace-title = Zastąpić istniejącą transkrypcję źródłową?
transcript-replace-note = Zastępuje cały wpis tego źródła i strumienia audio. Krótsza analiza zastępuje również poprzedni zakres. Istniejące napisy i dźwięk pozostają bez zmian.
transcript-replace-confirm = Potwierdź zastąpienie transkrypcji
transcript-search = Szukaj w tekście transkrypcji
transcript-empty = Ten projekt nie zawiera zapisanych transkrypcji źródłowych.
transcript-source = { $media } · strumień audio { $stream }
transcript-coverage = Przeanalizowany zakres: { $start } – { $end }
transcript-incoming-coverage = Nowy zakres analizy: { $start } – { $end }
transcript-gaps = Czasy segmentów nie są granicami słów. Nieprzeanalizowane przerwy pozostają nieznane.
transcript-provenance = Pochodzenie analizy
transcript-verify = Sprawdź oryginalne źródło
transcript-cancel-verify = Anuluj sprawdzanie źródła
transcript-verifying = Sprawdzanie źródła…
transcript-verified = Oryginalne źródło sprawdzone
transcript-unverified = Źródło niesprawdzone · tylko odczyt
transcript-unavailable = Źródło nie istnieje, zmieniło się lub nie można go sprawdzić. Zapisany tekst pozostaje bez zmian.
transcript-seek = Przejdź do segmentu wybranego klipu
transcript-correct = Zastosuj sprawdzony tekst
transcript-reviewed = Sprawdzony tekst
transcript-original = Pierwotnie rozpoznany tekst
transcript-refused = Odrzucono zmianę transkrypcji. Sprawdź źródło, ograniczenia tekstu i bieżące zaznaczenie.
transcript-readonly = Zapisany tekst można czytać bez modeli. Aby nawigować lub poprawiać tekst, sprawdź źródło i wybierz jeden pasujący odblokowany klip.
transcript-clock-exact = Zegar źródła: dokładne czasy dekodowania
transcript-clock-quantized = Zegar źródła: spójne skwantowane znaczniki czasu
transcript-saved = Transkrypcja źródłowa zapisana

# Source-segment range preview and bounded audition
transcript-span-start = Ustaw początek zakresu
transcript-span-end = Ustaw koniec zakresu
transcript-span-preview = Podgląd zakresu
transcript-span-audition = Odsłuch miksu osi czasu
transcript-span-stop = Zatrzymaj odsłuch
transcript-span-clear = Wyczyść podgląd
transcript-span-help = Wybierz segment początkowy i końcowy w zapisanej kolejności. Są to czasy segmentów, a nie słów. Wybierz jeden zweryfikowany klip na głównej osi czasu.
transcript-span-marked-start = Początek zakresu: { $time }
transcript-span-marked-end = Koniec zakresu: { $time }
transcript-span-source = Zakres źródłowy: { $start }–{ $end }
transcript-span-timeline = Zakres na osi czasu: { $start }–{ $end }
transcript-span-gaps = Ten zakres obejmuje przerwy między segmentami. Ich zawartość jest nieznana.
transcript-span-clipped = Zakres jest ograniczony do widocznego przedziału źródła wybranego klipu.
transcript-span-incomplete = Ustaw obie granice w odpowiedniej kolejności w obrębie wybranego, zweryfikowanego klipu.
transcript-span-audition-help = Odsłuch odtwarza miks głównej osi czasu wraz z efektami i innymi słyszalnymi ścieżkami. Dodaje po 250 ms kontekstu z każdej strony, w granicach wybranego klipu, i trwa maksymalnie 10 sekund wraz z kontekstem. Dłuższe zakresy nadal można podejrzeć.
transcript-span-rendering = Przygotowywanie miksu osi czasu…
transcript-span-playing = Odtwarzanie miksu osi czasu
transcript-span-cancelling = Zatrzymywanie odsłuchu; oczekiwanie na zakończenie zadania w tle…
transcript-span-stopped = Odsłuch zatrzymany.
transcript-span-finished = Odsłuch zakończony.
transcript-span-stale = Ten zakres nie jest już aktualny. Zweryfikuj wybrane źródło i ustaw zakres ponownie.
transcript-span-failed = Odsłuch jest niedostępny. Sprawdź źródło i wyjście dźwięku.

# Explicit project-local source transcript removal
transcript-remove = Usuń zapisany transkrypt
transcript-remove-confirm = Potwierdź usunięcie transkryptu
transcript-remove-cancel = Anuluj usunięcie transkryptu
transcript-remove-title = Usunąć ten zapisany transkrypt źródłowy?
transcript-remove-note = Z projektu zostaną usunięte tylko ta zapisana analiza i jej poprawiony tekst. Pliki źródłowe, klipy, napisy i inne transkrypty pozostaną bez zmian. Usunięcie można cofnąć.
transcript-remove-record = Zapisany rekord: { $id } · rewizja { $revision }
transcript-remove-source = Źródło: { $media } · globalny strumień audio { $stream }

# Estimated original-word navigation.
cap-generate-profile-words = Turbo · szacowane pozycje słów (20 s)
cap-generate-word-points-help = Oszacuj pozycje oryginalnych słów we fragmencie źródła trwającym do 20 sekund. Są to punkty nawigacji, a nie końce słów ani granice cięć.
cap-generate-word-request-limit = Szacowane pozycje słów obsługują najwyżej 20 sekund wybranego dźwięku źródłowego.
transcript-word-positions = Oryginalne słowa · szacowane pozycje
transcript-word-warning = Te szacowane chwile odnoszą się do oryginalnych słów. Poprawki sprawdzonego tekstu nie przesuwają ich. Nie wyznaczają końców słów ani granic cięć.
transcript-filler-word = { $word } · Możliwe słowo wypełniające
transcript-filler-help = Wskazówki pochodzą z pierwotnej transkrypcji. Odsłuchaj fragment i ustaw oba czasy w oknie „Sprawdź wycięcie według transkrypcji”.
transcript-word-seek-help = Kliknij, aby przejść do tej szacowanej pozycji źródła. Shift+kliknięcie zaznacza oryginalne słowa; obie granice cięcia nadal ustawia się ręcznie.
transcript-seek-word = Przejdź do wybranej szacowanej pozycji słowa
transcript-cut-title = Sprawdź wycięcie według transkrypcji
transcript-cut-help = Ustaw obie granice samodzielnie. Szacowane pozycje słów nie wskazują ich końców. Odsłuchaj obie wersje, a następnie potwierdź przedział przed zastosowaniem.
transcript-cut-start = Początek (ms)
transcript-cut-end = Koniec (ms)
transcript-cut-start-playhead = Ustaw początek w pozycji odtwarzania
transcript-cut-end-playhead = Ustaw koniec w pozycji odtwarzania
transcript-cut-unset = Nie ustawiono
transcript-cut-context = Kontekst z każdej strony (ms)
transcript-cut-scope = To wycięcie usunie przedział z całej głównej osi czasu i przesunie późniejszą zawartość wcześniej. Może wpłynąć na inne klipy, napisy, znaczniki i ruch kamery. Pliki źródłowe i zapisane transkrypcje pozostaną bez zmian.
transcript-cut-affected = Objęte klipy: { $clips } · ścieżki: { $tracks }
transcript-cut-confirm = Obie granice i objęta zmianą zawartość osi czasu zostały przeze mnie sprawdzone.
transcript-cut-original = Odsłuchaj oryginał
transcript-cut-after = Odsłuchaj po wycięciu
transcript-cut-apply = Zastosuj sprawdzone wycięcie
transcript-cut-close = Zamknij sprawdzanie
transcript-cut-source-refused = Zweryfikuj wybrane źródło przed sprawdzeniem wycięcia.
transcript-cut-ordinary-root = Wybierz jeden klip multimedialny na głównej osi czasu.
transcript-cut-bounds-refused = Ustaw początek przed końcem tak, aby obie granice mieściły się zarówno w wybranym klipie, jak i w przeanalizowanej części źródła.
transcript-cut-locked = Objęta zmianą ścieżka lub powiązany klip są zablokowane.
transcript-cut-window-limit = Wycięcie wraz z kontekstem musi mieścić się w 10 sekundach.
transcript-cut-linked-refused = To wycięcie nie pozwala zachować powiązanych klipów lub ich pozostałych fragmentów.
transcript-cut-audio-failed = Nie udało się przygotować lub odtworzyć odsłuchu. Sprawdź źródło i wyjście audio.
transcript-cut-stale = To sprawdzenie jest już nieaktualne. Otwórz je ponownie z wybranego klipu o zweryfikowanym źródle.
transcript-word-selection-title = Wybór oryginalnych słów
transcript-word-selection-first = Oznacz bieżące słowo jako pierwsze
transcript-word-selection-last = Oznacz bieżące słowo jako ostatnie
transcript-word-selection-clear = Wyczyść zaznaczenie słów
transcript-word-selection-first-label = Pierwsze słowo: { $word }
transcript-word-selection-last-label = Ostatnie słowo: { $word }
transcript-word-selection-count = Wybrane oryginalne słowa: { $count }
transcript-word-selection-incomplete = Oznacz pierwsze i ostatnie słowo w oryginalnej kolejności.
transcript-word-selection-help = Ta funkcja wybiera oryginalny tekst i przechodzi do szacowanych pozycji słów. Oba czasy graniczne wycięcia nadal trzeba ustawić jawnie.
transcript-cut-preview-range = Pokaż ręczny zakres cięcia
transcript-cut-clear-range = Wyczyść podgląd zakresu cięcia
transcript-cut-pictures = Podgląd obrazów cięcia
transcript-cut-pictures-clear = Zamknij porównanie obrazów
transcript-cut-picture-before = Przed cięciem
transcript-cut-picture-after = Po planowanym cięciu
transcript-cut-pictures-waiting = Oczekiwanie na obrazy źródłowe…
transcript-cut-pictures-retiring = Zamykanie dekoderów obrazu…
transcript-cut-pictures-unavailable = Porównanie obrazów jest niedostępne. Sprawdź pliki źródłowe i efekty.
transcript-cut-pictures-audio-reactive = To ciche porównanie obrazów nie obsługuje kompozycji reagujących na dźwięk.
transcript-cut-pictures-time = Oba obrazy w pozycji { $time } na osi czasu
transcript-cut-pictures-help = Ciche porównanie oryginału i planowanego wyniku dokładnie na ręcznie ustawionym początku cięcia. Proporcje obrazu projektu są zachowane.

lottie-animated-paints-help = Zmiana animowanego koloru zastępuje go w całym klipie. Resetowanie przywraca oryginalną animację koloru.

cap-typewriter = Maszyna do pisania
cap-typewriter-enable = Włącz maszynę do pisania
cap-typewriter-clear = Usuń maszynę do pisania
cap-typewriter-help = Tylko wizualne pojawianie się znaków, bez synchronizacji słów ani mowy. Napisy Soft/ASS/SRT/VTT pozostają statyczne.
cap-slide-in = Wsuwanie
cap-slide-in-enable = Włącz wsuwanie napisów
cap-slide-in-clear = Wyłącz wsuwanie napisów
cap-motion = Wejście
cap-motion-pop = Wyskakiwanie
cap-motion-grow = Powiększanie
cap-motion-bounce = Podskakiwanie
cap-motion-rise = Wznoszenie
cap-motion-duration = Czas trwania wejścia (s)
cap-motion-exit = Także przy wyjściu
cap-motion-exit-no-room = Brak miejsca na wyjście: napis kończy się, zanim zakończy się jego wejście.
cap-motion-custom = Ten ruch zachowuje synchronizację po podziale, przycięciu lub zmianie prędkości. Zmiana czasu trwania rozpoczyna nowe wejście od początku napisu.

composition-silence-title = Cisza w miksie kompozycji
composition-silence-scope = Analizuje cały lokalny miks wyświetlanej kompozycji po masterze, od 0 do końca treści. Niewyciszone powiązane źródła muszą być gotowe, także przycięte w grupach. Podczas ciszy obrazy nadal mogą być aktywne.
composition-silence-limits = Treść i używane źródła ≤600s, ≤512 klipów, ≤128 plików wejściowych z logami kursora, ≤16 poziomów grup. Wyrównywanie/normalizacja mediów i grup oraz dźwięki kliknięć są uwzględniane. Logi łącznie ≤8MiB, ≤65 536 naciśnięć i ≤65 536 rozwiniętych wystąpień. Nieprawidłowe/brakujące skonfigurowane logi i limity pomiaru/pracy powodują odmowę.
composition-silence-minimum = Miks: minimalna cisza (ms)
composition-silence-padding = Miks: zachowane brzegi (ms)
composition-silence-threshold = Miks: próg (dB)
composition-silence-analyze = Analizuj miks kompozycji
composition-silence-cancel = Anuluj analizę miksu
composition-silence-close = Zamknij przegląd miksu
composition-silence-pending = Analizowanie całego lokalnego miksu…
composition-silence-cancelled = Analiza miksu anulowana.
composition-silence-refused = Odrzucono kontrolę źródła, DSP lub zakresu; żadne odcinki ciszy nie zostaną przyjęte.
composition-silence-stale = Ten przegląd kompozycji zmienił się lub jest niedostępny. Przeanalizuj miks ponownie.
composition-silence-retiring = Oczekiwanie na faktyczne zakończenie zadania miksu…
composition-silence-admission = Zakończ edycję, analizę źródła i oczekujące duble. Wymagane jest obsługiwane, gotowe, niewyciszone powiązane audio; błędy źródła/DSP nie są ciszą.
composition-silence-empty = Żaden cichy odcinek lokalnego miksu nie pasuje do tych ustawień.
composition-silence-previous = Poprzedni odcinek miksu
composition-silence-next = Następny odcinek miksu
composition-silence-select = Przejrzyj miks { $start }–{ $end }
composition-silence-start = Początek cięcia miksu (sekundy)
composition-silence-end = Koniec cięcia miksu (sekundy)
composition-silence-cut-scope = Jedno jawne cięcie z dosunięciem usuwa ten lokalny zakres wraz z obrazami i napisami. Wszystkie zajęte ścieżki i grupy nadrzędne muszą być odblokowane. Pliki źródłowe nie zmieniają się.
composition-silence-apply = Zastosuj jedno cięcie kompozycji
composition-silence-locked = Przed zastosowaniem odblokuj wszystkie zajęte ścieżki miksu i grupy nadrzędne.

composition-silence-batch-title = Uwzględnione cięcia kompozycji
composition-silence-batch-include = Uwzględnij/zaktualizuj bieżące cięcie miksu
composition-silence-batch-remove = Usuń bieżące cięcie miksu
composition-silence-batch-clear = Wyczyść uwzględnione cięcia miksu
composition-silence-batch-apply = Zastosuj sprawdzone cięcia miksu
composition-silence-batch-count = Uwzględniono { $count } z 64 cięć miksu
composition-silence-batch-row = Uwzględnione cięcie miksu #{ $index }: { $start }–{ $end }
composition-silence-batch-empty = Jawnie uwzględnij przynajmniej jeden bieżący zakres miksu.
composition-silence-batch-limit = Limit przeglądu: maksymalnie 64 cięcia i ograniczona praca nad metadanymi. Uwzględnij mniej cięć lub zmniejsz dane projektu.
composition-silence-batch-overlap = Uwzględnione zakresy miksu nakładają się. Sprawdź ich granice.
composition-silence-batch-source = Metadane źródła zmieniły się; przeanalizuj miks ponownie. Uwzględnione cięcia pozostają do zmiany lub zamknięcia przeglądu.
composition-silence-batch-hint = Stosowane są tylko jawnie uwzględnione bieżące zakresy, w jednej niepodzielnej operacji z dosunięciem i jednym Cofnij. Robocze znaczniki nie edytują projektu. Obrazy i napisy mogą zostać usunięte; wszystkie zajęte ścieżki i grupy muszą być odblokowane.

# Explicit visual Typewriter duration draft.
cap-typewriter-duration-edit = Ustaw czas pojawiania się…
cap-typewriter-duration = Czas pojawiania się (ms)
cap-typewriter-duration-apply = Zastosuj czas pojawiania
cap-typewriter-duration-cancel = Anuluj ustawienie czasu
cap-typewriter-duration-custom = Ten przebieg został zmieniony lub przycięty. Zastosowanie zastąpi go nowym liniowym pojawianiem się.
cap-typewriter-duration-help = Zero pokazuje od razu cały tekst. Pojawianie się nie może trwać dłużej niż napis.

transcript-draft-switch-title = Niezastosowana korekta transkrypcji
transcript-draft-switch-note = Poprawiony tekst nie został zastosowany. Kontynuuj edycję albo jawnie odrzuć ten lokalny szkic i zmień wybór. Zapisana transkrypcja pozostanie bez zmian.
transcript-draft-switch-keep = Kontynuuj edycję
transcript-draft-switch-discard = Odrzuć szkic i zmień wybór
transcript-draft-switch-stale = Oczekująca zmiana wyboru nie jest już aktualna. Żaden szkic nie został odrzucony.

transcript-previous-segment = Poprzedni segment
transcript-next-segment = Następny segment
tutorial-duplicate-step = Powiel krok

lottie-group-sample-unavailable = Nie można wyrenderować tego przekształcenia grupy Lottie w bieżącej klatce źródłowej.

svg-gradient-help = Edytuj każdy punkt gradientu jako nieprzezroczysty RGB. Reset przywraca tylko ten punkt; pozycje punktów, geometria gradientu i krycie nie zmieniają się.
svg-gradient-stop = { $paint }: punkt { $number }

# Stored transcript caption append review; no source linkage.
transcript-caption-prepare = Przejrzyj jako napisy…
transcript-caption-append-title = Dodaj przejrzane napisy
transcript-caption-append-help = Przejrzyj wybrany segment lub jawnie zaznaczony ciąg do 64 segmentów. Czasy źródła są ograniczane do przycięcia klipu i mapowane na lokalną oś czasu. Uwzględnione wiersze stają się niezależnymi napisami ręcznymi; istniejące napisy pozostają.
transcript-caption-append-apply = Dodaj uwzględnione napisy
transcript-caption-append-close = Zamknij przegląd napisów
transcript-caption-append-count = Uwzględniono { $included } z { $total }
transcript-caption-append-include = Uwzględnij napis { $number }
transcript-caption-append-text = Tekst napisu { $number }
transcript-caption-append-time = Napis { $number }: { $start }–{ $end }
transcript-caption-append-clipped = Ten przedział źródła ograniczono do przycięcia klipu.
transcript-caption-append-preview = Podgląd napisu { $number }
transcript-caption-append-stop-preview = Zatrzymaj podgląd napisów
transcript-caption-append-preview-help = Cichy podgląd pokazuje kompozycję z uwzględnionymi napisami roboczymi w tym wierszu. Nie edytuje projektu.
transcript-caption-append-empty = Uwzględnij co najmniej jeden przejrzany wiersz.
transcript-caption-append-stale = Źródło lub edytor uległy zmianie. Zweryfikuj źródło i przygotuj przegląd ponownie.
transcript-caption-append-limit = Wybór przekracza obsługiwane limity przeglądu (do 64 kolejnych segmentów).
transcript-caption-append-invalid-text = Uwzględnione wiersze wymagają niepustego tekstu mieszczącego się w obsługiwanym limicie.
transcript-caption-append-invalid-range = Niektórych wybranych czasów źródła nie można bezpiecznie dodać do tego klipu.
transcript-caption-append-preview-unavailable = Podgląd napisów jest niedostępny.
transcript-captions-preview-image = Cichy podgląd kompozycji z napisami roboczymi
transcript-captions-preview-waiting = Przygotowywanie cichego podglądu napisów…
transcript-captions-preview-unavailable = Podgląd napisów jest niedostępny.

# Owning-composition camera motion blur.
fx-motion-include-camera = Uwzględnij kamerę kompozycji
fx-motion-camera-scope = Uwzględnia ruch kamery kompozycji zawierającej klip. Przejścia obrazu/3D z ruchomą kamerą mogą uniemożliwić podgląd lub eksport; ruch w filmie i kamery nadrzędne pozostają bez zmian.
fx-motion-camera-unavailable = Rozmycie z kamerą kompozycji nie może wyrenderować tej klatki. Wyłącz opcję kamery lub dostosuj kamerę albo przekształcenie klipu.
fx-motion-camera-transition-unavailable = Tego przejścia obrazu/3D z ruchomą kamerą nie można renderować z rozmyciem kamery kompozycji. Wyłącz opcję kamery lub zmień przejście.
fx-motion-exclude-camera = Pomiń kamerę kompozycji

fx-motion-camera-blur-note = Przejścia z rozmyciem obsługują rozmycie kamery tylko wtedy, gdy próbkowane położenie, skala i obrót klipu pozostają stałe.
fx-motion-include-content = Uwzględnij animowaną zawartość
fx-motion-exclude-content = Wyklucz animowaną zawartość
fx-motion-content-scope = Ponownie renderuje cały klip w każdej próbce ekspozycji: krycie, kadrowanie, narożniki, proste przejścia, kursor, animację tekstu i Lottie oraz ruch wewnątrz grup. Klatki wideo pozostają obrazem przy głowicy odtwarzania, więc ruch wewnątrz wideo się nie zmienia. Renderowanie może trwać nawet dziewięć razy dłużej.

# Explicit offline HTML automation grant.
automation-grant-html = Wybierz miejsce docelowe HTML…
automation-html-profile = Eksport HTML: cały projekt główny, bieżące płótno i liczba klatek na sekundę, H.264/AAC, ZIP offline ze spisem treści, quizami/obszarami aktywnymi i włączanymi napisami.

# Explicit existing SCORM 1.2 Preview automation grant.
automation-grant-scorm-preview = Wybierz miejsce docelowe SCORM Preview…
automation-scorm-preview-profile = SCORM 1.2 Preview: cały projekt główny, bieżące płótno i liczba klatek na sekundę, H.264/AAC oraz włączane napisy. Pliki sterujące XML i akceptacja w rzeczywistym LMS pozostają do sprawdzenia.

# Explicit consent before leaving a source transcript correction.
transcript-leave-title = Niezastosowana korekta transkrypcji
transcript-leave-body = Kontynuuj edycję tej korekty albo odrzuć ją przed opuszczeniem bieżącego projektu.
transcript-leave-discard = Odrzuć korektę i kontynuuj

# Explicitly reset only the owned unapplied transcript text.
transcript-discard-correction = Odrzuć niezastosowany tekst
transcript-discard-body = Odrzucić tę lokalną korektę i przywrócić zapisany sprawdzony tekst?

automation-grant-frame-png = Wybierz miejsce docelowe klatki PNG…
automation-frame-png-profile = Klatka PNG: kompozycja główna w bieżącej wstrzymanej pozycji głównej osi czasu, z bieżącym rozmiarem płótna.


# Explicit one-file LUT approval and owned asynchronous preparation.
automation-choose-lut = Wybierz LUT…
automation-lut-input = Zatwierdzona LUT klipu
automation-lut-help = Sprawdź ten lokalny plik .cube (do 16 MiB). Zatwierdzenie rozpoczyna przygotowanie; jednorazowe uprawnienie pojawi się po weryfikacji. Anulowanie lub zamknięcie panelu wycofuje niewykorzystane uprawnienia.
automation-lut-preparing = Przygotowywanie zatwierdzonej LUT… Nadal można anulować.
automation-lut-ready = LUT gotowa. Jednorazowe uprawnienie: { $grant }
automation-lut-failed = Przygotowanie LUT nie powiodło się. Wybierz ponownie lub anuluj.
automation-approve-lut = Zatwierdź LUT
automation-cancel-lut = Anuluj uprawnienie LUT


# Explicit package metadata review before an opaque human-review grant.
automation-choose-color-effect = Wybierz pakiet koloru…
automation-color-effect-input = Przegląd własnego pakietu koloru
automation-color-effect-help = Wybór odczytuje tylko ten lokalny plik .ctfx (do 16 KiB). Sprawdź nazwę, autora i licencję, a następnie zezwól na jednorazowe otwarcie ręcznego przeglądu. Metadane nie potwierdzają praw do publikacji. Lokalny Podgląd i Zastosuj pozostają wymagane.
automation-color-effect-preparing = Przygotowywanie metadanych… Nadal można anulować.
automation-color-effect-ready = Pakiet gotowy. Jednorazowe uprawnienie przeglądu: { $grant }
automation-color-effect-failed = Przygotowanie pakietu nie powiodło się. Wybierz ponownie lub anuluj.
automation-approve-color-effect = Zatwierdź przegląd pakietu
automation-cancel-color-effect = Anuluj uprawnienie pakietu


automation-grant-audio-wav = Wybierz miejsce docelowe dźwięku WAV…
automation-audio-wav-profile = Dźwięk WAV: cała główna oś czasu z oryginalnych mediów; PCM16, 48 kHz, stereo. Limit RIFF poniżej 4 GiB, z rezerwą 1 MiB na nagłówki i metadane.


# Explicit host-approved fixed FLAC export destination.
automation-grant-audio-flac = Zatwierdź nowy plik docelowy FLAC…
automation-audio-flac-profile = Cała główna oś czasu · FLAC · stereo 48 kHz · sprawdzony 36-bitowy limit próbek


# Fixed host-approved animated GIF export
automation-grant-animated-gif = Wybierz miejsce animowanego GIF-a…
automation-animated-gif-profile = GIF: cały projekt główny, bieżące płótno/FPS (GIF maksymalnie 25 fps), wtopione napisy, bez dźwięku/rozdziałów. Planowane dane klatek RGBA powyżej 256 MiB są odrzucane; to nie limit całej pamięci.


automation-grant-audio-m4a = Wybierz miejsce zapisu dźwięku M4A…
automation-audio-m4a-profile = Dźwięk M4A: cała główna oś czasu z oryginalnych mediów; AAC, 256 kb/s, 48 kHz, stereo. Kompresja stratna; obowiązują opóźnienie i dopełnienie kodeka. Stałe limity czasu trwania.
automation-grant-audio-mp3 = Wybierz miejsce zapisu dźwięku MP3…
automation-audio-mp3-profile = Dźwięk MP3: cała główna oś czasu z oryginalnych mediów; 256 kb/s, 48 kHz, stereo. Kompresja stratna; obowiązują opóźnienie i dopełnienie kodeka. Stałe limity czasu trwania i metadanych.


# Fixed host-approved software WebM export
automation-grant-software-webm = Wybierz miejsce programowego WebM…
automation-software-webm-profile = Programowy WebM: cały projekt główny, bieżące płótno/FPS, VP9 + Opus, wtopione napisy; bez rozdziałów. Używa zwykłego stratnego ustawienia.


# Explicit host-approved ordinary software MKV export.
automation-grant-software-mkv = Zatwierdź nowy plik docelowy MKV…
automation-software-mkv-profile = Cała główna oś czasu · programowe H.264/AAC · bieżący obszar/FPS · rozdziały ze znaczników

# Fixed host-approved HEVC, AV1 and ProRes export presets.
automation-grant-fixed-video = Wybierz miejsce docelowe dla innego formatu wideo…
automation-fixed-video-profile = Programowy eksport wideo: cały projekt główny, bieżące płótno i liczba klatek na sekundę, { $format }.

# Import of a Scene Package project as a new project folder (behind a development switch).
project-import-title = Importuj Scene Package jako projekt…
project-import-filter = Scene Package
project-import-note = Tworzy nowy folder projektu ze Scene Package. Multimedia sprawdza i kopiuje osobny, odizolowany proces. Otwarty dokument pozostaje bez zmian, dopóki nowy projekt nie będzie gotowy.
project-import-destination = Wybierz folder docelowy…
project-import-name = Nazwa folderu projektu
project-import-folder = Projekt zostanie utworzony w: { $folder }
project-import-start = Importuj
project-import-open = Otwórz projekt
project-import-idle = Wybierz pakiet.
project-import-reading = Sprawdzanie metadanych, archiwum i skrótów plików…
project-import-ready = Przeczytaj raport, wybierz miejsce na folder projektu, a następnie zaimportuj.
project-import-refused = Pakiet nie został zaimportowany.
project-import-failed = Niczego nie zaimportowano ani nie utworzono.
project-import-done = Utworzono folder projektu: { $folder }
project-import-stage-staging = Rozpakowywanie pakietu…
project-import-stage-media = Sprawdzanie multimediów i zapisywanie kopii roboczych…
project-import-stage-copies = Weryfikowanie kopii roboczych…
project-import-stage-project = Tworzenie projektu…
project-import-stage-publishing = Publikowanie folderu projektu…
project-import-accepted = Zaakceptowano przez profil dla gotowych filmów.
project-import-line-approximation = Przybliżono: { $subject }
project-import-line-discarded = Nie zaimportowano: { $subject }
project-import-line-ignored = Pominięto dane rozszerzenia: { $subject }
project-import-line-synthetic = Syntetyczne medium: { $subject }
project-import-line-unreviewed = Nie sprawdzono: { $subject }
project-import-note-sound-fades = Przejścia głośności dźwięku są zapisane jako liniowe klatki kluczowe głośności.
project-import-note-muted-items = Wyciszone elementy to klipy o zerowej głośności; ich wzmocnienie i przejścia nie są zachowywane.
project-import-note-caption-language = Język napisów nie jest zapisywany.
project-import-note-caption-placement = Napisy, które pakiet umieszcza niżej, niż edytor może umieścić tekst, stoją przy dolnej krawędzi obrazu.
project-import-media-report = Sprawdzanie multimediów
project-import-left-behind = Nie udało się usunąć: { $path }
project-import-issue-json = Manifest nie jest poprawnym ścisłym JSON-em.
project-import-issue-sch-001 = Wartość w manifeście nie jest zgodna z formatem.
project-import-issue-sch-002 = Manifest zawiera element nieznany w tej wersji formatu.
project-import-issue-sch-003 = To nie jest manifest Scene Package.
project-import-issue-ver-001 = Ta główna wersja formatu nie jest obsługiwana.
project-import-issue-ver-002 = Pakiet ma nowszą wersję pomocniczą. To, czego ten edytor nie zna, jest pomijane.
project-import-issue-sem = Manifest narusza regułę formatu.
project-import-issue-sem-note = Reguły formatu zawierają uwagę na ten temat.
project-import-issue-sem-016 = Napisy bez czasów poszczególnych słów pozostają statyczne.
project-import-issue-sem-020 = Ten materiał jest zadeklarowany jako wygenerowany przez AI.
project-import-issue-sem-022 = Funkcja jest zadeklarowana, ale nieużywana, albo używana, ale niezadeklarowana.
project-import-issue-sem-033 = Ten materiał nie jest nigdzie używany w pakiecie.
project-import-issue-rdr-001 = Pakiet wymaga funkcji, której ten import nie obsługuje.
project-import-issue-rdr-002 = Opcjonalna funkcja jest odwzorowana w przybliżeniu.
project-import-issue-rdr-003 = Opcjonalna funkcja jest nieznana. To, co z niej korzysta, wraca do ustawienia domyślnego.
project-import-issue-prf-001 = Ten import przyjmuje tylko Scene Package rodzaju „project”. Pakiet innego rodzaju nie jest dalej sprawdzany.
project-import-issue-prf-002 = Import nie może tego dokładnie odwzorować, dlatego pakiet nie zostanie zaimportowany.
project-import-issue-prf-011-font = Edytor zastępuje czcionkę z pakietu czcionką domyślną.
project-import-issue-prf-011-words = Tekst i czasy wyświetlania napisów są importowane. Czasy poszczególnych słów są pomijane.
project-import-issue-prf-011-scenes = Grupowanie według scen jest pomijane. Klipy pozostają na osi czasu.
project-import-issue-prf-011-shots = Grupowanie według ujęć jest pomijane. Klipy pozostają na osi czasu.
project-import-issue-prf-011-tail = Oś czasu kończy się na ostatnim elemencie. Pusty odcinek na końcu jest pomijany.
project-import-issue-zip = Archiwum jest uszkodzone lub niezgodne z regułami formatu.
project-import-issue-zip-07 = Pliki w archiwum nie zgadzają się z listą plików w manifeście.
project-import-issue-med = Plik multimedialny nie zgadza się z deklaracją w manifeście lub z regułami formatu.
project-import-issue-med-004 = Długość pliku multimedialnego różni się od zadeklarowanej w manifeście.
project-import-issue-med-008 = Klip nie podaje, jakich kolorów używa. Przyjęto BT.709.
project-import-issue-med-013 = Zmierzona liczba klatek na sekundę różni się od zadeklarowanej.
project-import-issue-sbx-001 = Odizolowanego sprawdzania multimediów nie udało się bezpiecznie wykonać.
project-import-issue-sbx-002 = Sprawdzanie multimediów przekroczyło limit pamięci.
project-import-issue-sbx-003 = Sprawdzanie multimediów przekroczyło limit czasu.
project-import-issue-sbx-004 = Sprawdzanie multimediów zakończyło się bez wyniku.
project-import-issue-sbx-005 = Kopia robocza nie jest tym, o co proszono.
project-import-issue-sbx-006 = Brakuje miejsca na dysku na kopie robocze: potrzeba { $first }, wolne jest { $second }.
project-import-issue-sbx-007 = Sprawdzanie multimediów zapisało więcej danych, niż pozwalają zadeklarowane multimedia.
project-import-issue-io-read = Nie udało się odczytać pakietu albo zmienił się on podczas odczytu.
project-import-issue-io-010 = Nie udało się skopiować pliku z pakietu do folderu roboczego.
project-import-issue-io-011 = Nie można użyć miejsca docelowego: już istnieje albo nie jest nazwą folderu.
project-import-issue-io-012 = Nie udało się utworzyć folderu projektu.
project-import-issue-limit = Pakiet przekracza limit tego importu.
project-import-issue-cancelled = Anulowano.

# Windows application updates
action-check-for-updates = Sprawdź aktualizacje
prefs-auto-check-updates = Sprawdzaj aktualizacje automatycznie przy uruchamianiu
updates-checking = Sprawdzanie aktualizacji…
updates-available = Dostępna jest wersja { $version }.
updates-open-release = Otwórz stronę pobierania
updates-current = Masz najnowszą wersję.
updates-unconfigured = W tej kompilacji nie skonfigurowano źródła aktualizacji.
updates-failed = Nie udało się sprawdzić aktualizacji. Spróbuj ponownie później.
updates-available-notice = Dostępna jest wersja { $version }. Otwórz Pomoc → Sprawdź aktualizacje.
