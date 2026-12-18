## General application strings (Ukrainian)

## Menus

menu-file = Файл
menu-edit = Редагування
menu-view = Вигляд
menu-clip = Кліп
menu-export = Експорт
menu-help = Довідка
menu-language = Мова
menu-recent-projects = Нещодавні проєкти
menu-no-recent = Немає нещодавніх проєктів
language-system = Як у системі ({ $language })

## Actions (menus, command palette, shortcuts)

action-new-project = Новий проєкт
action-open-project = Відкрити проєкт…
action-save-project = Зберегти проєкт
action-save-project-as = Зберегти проєкт як…
action-import-media = Імпортувати медіа…
action-export = Експорт…
action-record = Запис
action-undo = Скасувати
action-redo = Повторити
action-cut = Вирізати
action-copy = Копіювати
action-paste = Вставити
action-delete = Видалити
action-ripple-delete = Видалити зі зсувом
action-split = Розрізати за вказівником
action-select-all = Вибрати все
action-command-palette = Палітра команд…
action-preferences = Налаштування…
action-toggle-properties = Панель властивостей
action-toggle-tools = Панель інструментів
action-toggle-theme = Перемкнути світлу/темну тему
action-timeline-zoom-in = Збільшити шкалу часу
action-timeline-zoom-out = Зменшити шкалу часу
action-timeline-zoom-fit = Умістити шкалу часу
action-play-pause = Відтворення / пауза
action-about = Про програму { $app }
action-quit = Вихід
action-add-marker = Додати маркер
action-add-track = Додати доріжку
action-goto-start = Перейти на початок
action-goto-end = Перейти в кінець
action-prev-frame = Попередній кадр
action-next-frame = Наступний кадр
action-prev-edit-point = Попередня точка монтажу
action-next-edit-point = Наступна точка монтажу
action-prev-marker = Попередній маркер
action-next-marker = Наступний маркер
action-goto-time = Перейти до часу…
action-mark-in = Позначити початок
action-mark-out = Позначити кінець
action-loop-playback = Відтворення в циклі
action-nudge-left = Зсунути кліпи ліворуч
action-nudge-right = Зсунути кліпи праворуч
goto-time-title = Перейти до часу
goto-time-hint = Введіть час, наприклад 1:23;15 (кадри), 1:23.500 або 83 (секунди).
goto-time-invalid = Це некоректний час.
goto-time-go = Перейти
timeline-close-gap = Закрити проміжок
marker-copy-chapters = Копіювати список розділів
marker-copy-chapters-hint = Копіює по одному рядку на кожен розділ експорту, наприклад «0:00 Вступ», для описів відео.
marker-chapters-copied = Список розділів скопійовано.
marker-chapters-short = Список розділів скопійовано. Багато відеоплатформ показують розділи, лише якщо їх щонайменше 3 і кожен триває щонайменше 10 секунд.
marker-chapters-intro = Вступ
action-shortcuts = Сполучення клавіш

## Left tool tabs

tool-media = Медіа
tool-library = Бібліотека
tool-annotations = Анотації
tool-transitions = Переходи
tool-behaviors = Поведінка
tool-animations = Анімації
tool-cursor = Ефекти курсора
tool-narration = Озвучування
tool-audio-fx = Аудіоефекти
tool-visual-fx = Візуальні ефекти
tool-captions = Субтитри

## Panels

panel-properties = Властивості
panel-properties-empty = Виберіть елемент на полотні або на шкалі часу, щоб змінити його властивості.
panel-coming-soon = Цей інструмент з’явиться в одній із наступних версій.
panel-media-empty = Медіафайлів поки немає. Імпортуйте файли, перетягніть їх сюди або почніть запис.
media-items-count = { $count ->
    [one] { $count } елемент
    [few] { $count } елементи
    [many] { $count } елементів
   *[other] { $count } елемента
}

## Media bin

media-drop-hint = Перетягніть файли сюди, щоб імпортувати їх
media-preview = Попередній перегляд
media-remove = Видалити з медіатеки
media-close-preview = Закрити попередній перегляд
media-analyzing = Аналіз…
media-failed = Цей файл неможливо імпортувати
media-copy-refused = Цей файл не є робочою копією, створеною під час імпорту, тому він не відкривається. Робоча копія містить лише зображення FFV1 або звук PCM (32 біти, з рухомою комою) у контейнері Matroska.
media-provenance-badge = ШІ
media-provenance-synthetic = Створено ШІ: { $reasons }
media-provenance-declared = Заявлено як не створене ШІ
media-provenance-unknown = Походження не вказано
media-provenance-by-generator = Вказано програмою { $name }
media-provenance-by-user = Вказано: { $name }
media-provenance-segments = Вказівка стосується фрагментів файлу (кількість: { $count }).
media-path-unstorable = Ім’я файлу або назва теки містить символи, які проєкт не може зберегти. Змініть назву та спробуйте ще раз.
dialog-filter-media = Медіафайли
dialog-filter-all = Усі файли
canvas-preview-title = Попередній перегляд: { $name }

## Toolbar

toolbar-record = Запис
toolbar-export = Експорт
toolbar-untitled = Проєкт без назви
toolbar-unsaved = Незбережені зміни

## Canvas

canvas-zoom-fit = Умістити
canvas-empty-hint = Перетягніть медіа на шкалу часу, щоб почати монтаж.
canvas-mode-select = Вибір
canvas-mode-pan = Переміщення
canvas-mode-crop = Кадрування
canvas-zoom = Масштаб

## Timeline

timeline-track = Доріжка { $index }
timeline-empty-hint = Перетягніть медіа сюди, щоб почати монтаж.
timeline-lock-track = Заблокувати доріжку
timeline-hide-track = Приховати доріжку
timeline-mute-track = Вимкнути звук доріжки
timeline-magnetic = Магнітна доріжка
timeline-snapping = Прив’язка
timeline-zoom = Масштаб шкали часу
timeline-range-start = Початок діапазону
timeline-range-end = Кінець діапазону

## Command palette

palette-placeholder = Введіть команду…
palette-no-results = Немає відповідних команд

## Preferences

prefs-title = Налаштування
prefs-general = Загальні
prefs-language = Мова
prefs-theme = Тема
theme-dark = Темна
theme-light = Світла
theme-system = Як у системі
prefs-close = Закрити

## About

about-title = Про програму { $app }
about-version = Версія { $version }
about-companion = Супутня програма: { $name } — відеостудія зі ШІ, пакети сцен якої імпортує { $app }.
about-license = Вільне ПЗ за ліцензією GNU General Public License v3.0 або новішої версії.
about-ffmpeg = Використовує бібліотеки проєкту FFmpeg (ffmpeg.org) за ліцензією GNU GPL v3.
about-disclaimer = { $app } — незалежний проєкт із відкритим вихідним кодом. Він не пов’язаний із жодним виробником комерційного програмного забезпечення для запису екрана і не схвалений ним.
about-notice = Ліцензії сторонніх компонентів наведено у файлі NOTICE.

## Dialogs and status

dialog-ok = OK
dialog-cancel = Скасувати
dialog-yes = Так
dialog-no = Ні
status-ready = Готово

## Projects and editing

dialog-unsaved-title = Незбережені зміни
dialog-unsaved-body = Зберегти зміни в «{ $name }»?
dialog-save = Зберегти
dialog-dont-save = Не зберігати
close-stopping-work = Перед закриттям зупиняється поточний експорт або розпізнавання мовлення… Закрийте ще раз, щоб вийти негайно; тоді можуть залишитися незавершені файли.
dialog-filter-project = Проєкт { $app }
error-open-project = Не вдалося відкрити проєкт: { $error }
error-save-project = Не вдалося зберегти проєкт: { $error }
error-autosave = Не вдалося виконати автозбереження, тож у разі збою незбережені зміни може бути втрачено. Збережіть проєкт, щоб не втратити їх. ({ $error })
recover-title = Відновлення незбереженої роботи
recover-body = Програма { $app } знайшла незбережену роботу з попереднього сеансу.
recover-open = Відновити
recover-discard = Відкинути
edit-error-overlap = У цьому місці недостатньо простору.
edit-error-locked = Доріжку заблоковано.
edit-error-source = Медіафайл недостатньо довгий.
edit-error-generic = Ця зміна неможлива.
edit-error-clipboard-media = Скопійований кліп посилається на відсутній або неоднозначний елемент медіатеки.
edit-error-clipboard-matte = Скопіюйте доріжку маски разом із кліпом або вставте його на початкову монтажну шкалу.
media-in-use = Цей медіафайл використовується на шкалі часу.
media-missing = { $count ->
    [one] Відсутній { $count } медіафайл.
    [few] Відсутні { $count } медіафайли.
    [many] Відсутні { $count } медіафайлів.
   *[other] Відсутні { $count } медіафайлу.
}
cursor-data-missing = { $count ->
    [one] Відсутній { $count } файл даних курсора: вказівник миші не відображається.
    [few] Відсутні { $count } файли даних курсора: вказівник миші не відображається.
    [many] Відсутні { $count } файлів даних курсора: вказівник миші не відображається.
   *[other] Відсутні { $count } файлу даних курсора: вказівник миші не відображається.
}
media-add-to-timeline = Додати на шкалу часу за вказівником
timeline-insert-track-above = Вставити доріжку вище
timeline-insert-track-below = Вставити доріжку нижче
timeline-remove-track = Видалити доріжку
clip-detach-audio = Розділити відео й аудіо
marker-remove = Видалити маркер
prop-clip = Кліп
prop-name = Назва
prop-source = Джерело
prop-start = Початок
prop-duration = Тривалість
prop-media-in = Початкова точка в медіа
prop-track = Доріжка
prop-selected-clips = { $count ->
    [one] Вибрано { $count } кліп
    [few] Вибрано { $count } кліпи
    [many] Вибрано { $count } кліпів
   *[other] Вибрано { $count } кліпу
}

## Clip properties and canvas

prop-transform = Трансформація
prop-scale = Масштаб
prop-rotation = Поворот
prop-opacity = Непрозорість
prop-crop = Кадрування
prop-crop-left = Ліворуч
prop-crop-top = Згори
prop-crop-right = Праворуч
prop-crop-bottom = Знизу
prop-audio = Аудіо
prop-volume = Гучність
prop-keyframe-add = Додати ключовий кадр за вказівником
prop-keyframe-remove = Видалити ключовий кадр за вказівником
prop-reset = Скинути властивості
canvas-no-gpu = Попередній перегляд на GPU недоступний

## Export

action-export-frame = Експортувати кадр як зображення…
export-title = Експорт
export-format = Формат
export-file = Файл
export-browse = Огляд…
export-size = Розмір
export-size-project = Розмір проєкту
export-fps = Частота кадрів
export-fps-project = Як у проєкті
export-quality = Якість
quality-best = Найкраща
quality-high = Висока
quality-medium = Середня
quality-small = Малий файл
export-hardware = Апаратне кодування
export-hardware-none = Програмне
export-range = Діапазон
export-range-all = Уся шкала часу
export-range-selection = Виділене
export-chapters = Маркери як розділи
export-start = Експортувати
export-running = Експортування…
export-progress = Кадр { $done } з { $total } · залишилося близько { $remaining }
export-done = Експорт завершено
export-open-folder = Показати в папці
export-failed = Помилка експорту
export-failed-detail = Помилка експорту: { $error }
export-frame-done = Кадр збережено: { $path }
preset-mp4-h264 = MP4 – H.264 (найкраща сумісність)
preset-mp4-hevc = MP4 – H.265/HEVC (менші файли)
preset-mp4-av1 = MP4 – AV1 (найменші файли)
preset-webm = WebM – VP9 + Opus (веб)
preset-prores = MOV – ProRes 422 HQ (для монтажу)
preset-gif = Анімований GIF
preset-m4a = Лише аудіо – M4A (AAC)
preset-mp3 = Лише аудіо – MP3
preset-wav = Лише аудіо – WAV (без стиснення)

## Recorder

recorder-title = Новий запис
recorder-source = Записувати
source-display = Екран
source-window = Вікно
source-region = Область
recorder-pick-window = Виберіть вікно…
recorder-source-title = Виберіть джерело запису
recorder-full-screen = Весь екран
recorder-on-desktop = Вибрати на робочому столі
recorder-source-refresh = Оновити ескізи
recorder-source-empty = Немає доступних джерел. Відкрийте вікно й оновіть ескізи.
recorder-window-hint = Клацніть для вибору · Tab для переходу · Enter для підтвердження · Esc для скасування
recorder-window-display = Не вдалося показати це розташування екранів. Перевірте налаштування дисплея.
recorder-window-error = Не вдалося вибрати вікно: { $error }
recorder-pick-display = Виберіть екран…
recorder-choose-device = Виберіть пристрій…
recorder-saved-device-unavailable = Збережений пристрій недоступний
recorder-region-size = Розмір
recorder-region-custom = Власний
recorder-audio = Аудіо
recorder-mic = Мікрофон
recorder-default-device = Пристрій за замовчуванням
recorder-no-mic = Мікрофон не знайдено
recorder-system-audio = Системний звук
recorder-options = Параметри
recorder-fps = Частота кадрів
recorder-fps-output-help = Частота кадрів на виході. Екран може передавати менше різних кадрів.
recorder-fps-requested = Вихід { $fps } кадр/с · запитано інтервал захоплення
recorder-fps-output-only = Вихід { $fps } кадр/с · системний інтервал захоплення
recorder-countdown = Зворотний відлік (3 с)
recorder-remote-visible = Показувати панель запису під час віддаленого доступу
recorder-remote-visible-help = Зворотний відлік і елементи керування залишаються видимими під час трансляції екрана. Вони також можуть потрапити до запису.
recorder-keystrokes = Записувати натискання клавіш
recorder-keystrokes-privacy = Записує натиснуті клавіші (для підказок із клавішами). Введені паролі також записуються.
recorder-hotkeys = F9 — пауза або продовження, F10 — зупинка. Панель запису не потрапляє в запис.
recorder-start = Почати запис
recorder-starting-in = Запис почнеться через { $seconds }…
recorder-pause = Пауза
recorder-resume = Продовжити
recorder-stop = Зупинити
recorder-discard = Відкинути запис
recorder-failed = Помилка запису: { $error }
recorder-failed-partial = Запис зупинено: { $error }. Записане до цього моменту збережено в { $path }.
recorder-discard-confirm = Відкинути?
recorder-hotkey-unavailable = Гаряча клавіша { $key } недоступна (імовірно, її використовує інша програма).

## Annotations

annotations-callouts = Виноски
annotations-shapes = Фігури
annotations-arrows = Стрілки й лінії
annotations-effects = Розмиття й виділення
annotations-favorites = Вибране
annotations-hint = Клацніть, щоб додати за вказівником, або перетягніть на шкалу часу.
annotations-no-favorites = Вибраного поки немає. Виберіть анотацію й натисніть «Додати до вибраного» в її властивостях.
annotations-remove-favorite = Видалити з вибраного
annotations-add-favorite = Додати до вибраного
annotations-favorite-added = Додано до вибраного.
annotation-sample-text = Ваш текст
annotation-sample-title = Заголовок
annotation-text = Текст
annotation-arrow = Стрілка
annotation-line = Лінія
shape-rectangle = Прямокутник
shape-rounded = Заокруглений прямокутник
shape-ellipse = Еліпс
shape-triangle = Трикутник
shape-bubble = Хмаринка з текстом
effect-blur = Розмиття
effect-pixelate = Пікселізація
effect-highlight = Виділення
effect-spotlight = Прожектор
line-end-none = Немає
line-end-arrow = Стрілка
line-end-dot = Крапка
font-default = За замовчуванням (без засічок)
prop-text = Текст
prop-add-text = Додати текст
prop-font = Шрифт
prop-font-size = Розмір
prop-bold = Жирний
prop-italic = Курсив
prop-align = Вирівнювання
prop-outline = Контур
prop-dashed = Пунктир
prop-style = Стиль
prop-fill = Заливка
prop-border = Рамка
prop-line = Лінія
prop-line-start = Початок
prop-line-end = Кінець
prop-corner-radius = Радіус кутів
prop-shadow = Тінь
prop-shadow-blur = Розмиття тіні
prop-shadow-distance = Зміщення тіні
prop-effect = Ефект
prop-effect-type = Тип
prop-blur-radius = Радіус
prop-block-size = Розмір блоку
prop-strength = Сила
prop-dimming = Затемнення
prop-feather = М’який край
prop-effect-shape = Форма
prop-color = Колір
prop-size = Розмір
prop-width = Ширина
prop-height = Висота

## Transitions

transitions-hint = Клацніть, щоб додати перехід до обох кінців вибраних кліпів, або перетягніть його на край кліпу. Суміжні кліпи отримують один спільний перехід.
transitions-direction = Напрямок
transitions-duration = Тривалість
transitions-start = Початок
transitions-end = Кінець
transitions-select-clips = Спочатку виберіть один або кілька кліпів.
transition-none = Немає
transition-fade = Розчинення
transition-fade-black = Через чорний
transition-fade-white = Через білий
transition-slide = Ковзання
transition-push = Виштовхування
transition-wipe = Шторка
transition-zoom = Масштабування
direction-left = Ліворуч
direction-right = Праворуч
direction-up = Угору
direction-down = Униз
prop-transitions = Переходи

## Cursor effects

cursor-hint = Ефекти для записаного курсора вибраних кліпів запису.
cursor-select-recording = Спочатку виберіть кліп запису з даними курсора.
cursor-highlight = Підсвічування
cursor-spotlight = Прожектор
cursor-magnify = Лупа
cursor-clicks = Кільця клацань
cursor-smooth = Плавний рух
cursor-larger = Більший курсор
cursor-hide = Приховати курсор
cursor-show = Показати курсор
cursor-size = Розмір курсора
cursor-smoothing = Згладжування
cursor-left-click = Клацання лівою кнопкою
cursor-right-click = Клацання правою кнопкою
prop-cursor = Курсор

## Zoom and pan

zoom-hint = Перемістіть рамку або змініть її розмір, щоб визначити, що показує вибраний кліп. Зміна анімується від позиції вказівника.
zoom-select-clip = Виберіть кліп на шкалі часу, щоб наблизити його.
zoom-duration = Анімація
zoom-fit = Умістити
zoom-remove = Видалити масштабування й панорамування
zoom-auto = Наближення до клацань
zoom-auto-hint = Наближає місця, де ви клацали під час запису, а потім віддаляє. Замінює масштабування й панорамування цього кліпу.
zoom-level = Рівень наближення
zoom-auto-apply = Створити наближення за клацаннями
zoom-auto-none = У цьому кліпі запису немає клацань.
zoom-auto-done = { $count ->
    [one] Створено { $count } наближення.
    [few] Створено { $count } наближення.
    [many] Створено { $count } наближень.
   *[other] Створено { $count } наближення.
}

## Phase 8: fx

visual-fx-hint = Клацніть, щоб додати ефект до вибраних кліпів, або перетягніть його на кліп на шкалі часу.
visual-fx-select-clips = Спочатку виберіть один або кілька кліпів із відео, зображенням чи кольором.
visual-fx-effects = Ефекти
visual-fx-looks = Колірні стилі
visual-fx-chroma-key = Хромакей
visual-fx-chroma-key-hint = Видаляє зелений або синій фон
visual-fx-color = Корекція кольору
visual-fx-color-hint = Яскравість, контраст, насиченість, колірна температура
visual-fx-lut = Фільтр LUT
visual-fx-lut-hint = Колірна корекція з файлу .cube
visual-fx-mask = Маска
visual-fx-mask-hint = Показує лише частину кліпу
visual-fx-corners = Заокруглені кути
visual-fx-corners-hint = Заокруглює кути кліпу
visual-fx-border = Рамка
visual-fx-border-hint = Лінія вздовж краю кліпу
visual-fx-shadow = Відкинута тінь
visual-fx-shadow-hint = М’яка тінь позаду кліпу
visual-fx-glow = Світіння
visual-fx-glow-hint = Кольоровий ореол навколо кліпу
visual-fx-device-frame = Рамка пристрою
visual-fx-device-frame-hint = Показує кліп на ноутбуці, телефоні або у вікні браузера
color-preset-vivid = Яскравий
color-preset-warm = Теплий
color-preset-cool = Холодний
color-preset-mono = Чорно-білий
color-preset-faded = Вицвілий
color-preset-dramatic = Драматичний
prop-visual-fx = Візуальні ефекти
visual-fx-add = Додати
visual-fx-none = Візуальних ефектів немає. Додайте ефект тут або в інструменті «Візуальні ефекти».
visual-fx-remove = Видалити ефект
visual-fx-reset = Скинути налаштування
fx-look = Стиль
fx-look-custom = Власний
fx-brightness = Яскравість
fx-contrast = Контраст
fx-saturation = Насиченість
fx-temperature = Температура
fx-gamma = Гамма
fx-lut-file = Файл
fx-lut-choose = Вибрати…
fx-lut-dialog = Виберіть файл LUT
fx-lut-filter = Cube LUT
fx-lut-info = 3D LUT, { $size }×{ $size }×{ $size }
fx-lut-error-missing = Файл LUT відсутній.
fx-lut-error-read = Не вдалося прочитати файл LUT.
fx-lut-error-1d = 1D LUT не підтримуються. Виберіть 3D LUT.
fx-lut-error-no-size = Це не 3D LUT: відсутній LUT_3D_SIZE.
fx-lut-error-too-large = Розмір LUT { $size } завеликий: підтримується щонайбільше 65 точок на сторону.
fx-lut-error-too-small = Розмір LUT { $size } замалий.
fx-lut-error-syntax = Не вдалося прочитати рядок { $line } файлу LUT.
fx-lut-error-count = { $found ->
    [one] LUT містить { $found } запис замість { $expected }.
    [few] LUT містить { $found } записи замість { $expected }.
    [many] LUT містить { $found } записів замість { $expected }.
   *[other] LUT містить { $found } запису замість { $expected }.
}
fx-lut-error-domain = У LUT значення DOMAIN_MIN не менше за DOMAIN_MAX.
fx-key-color = Колір ключа
fx-key-green = Зелений
fx-key-blue = Синій
fx-tolerance = Допуск
fx-softness = М’якість
fx-despill = Усунення відтінку
fx-mask-shape = Форма
fx-mask-position = Положення
fx-invert = Інвертувати
fx-offset = Зміщення
fx-blur = Розмиття
fx-radius = Радіус
fx-intensity = Інтенсивність
fx-device = Пристрій
fx-device-laptop = Ноутбук
fx-device-monitor = Монітор
fx-device-phone = Телефон
fx-device-tablet = Планшет
fx-device-browser = Вікно браузера
fx-finish = Оздоблення
fx-finish-dark = Темне
fx-finish-light = Світле

## Phase 8: scene

backgrounds-title = Фони
backgrounds-hint = Клацніть, щоб додати фон за вказівником, позаду всіх інших кліпів.
background-gradient = Градієнт
background-radial = Радіальний
background-flow = Потік
background-waves = Хвилі
background-stripes = Смуги
background-bokeh = Боке
prop-background = Фон
prop-pattern = Візерунок
prop-colors = Кольори
prop-speed = Швидкість
prop-pattern-size = Розмір візерунка
prop-angle = Кут
prop-project = Проєкт
prop-canvas = Полотно
prop-frame-rate = Частота кадрів
prop-canvas-color = Колір фону
prop-watermark = Водяний знак
watermark-add = Додати водяний знак…
watermark-show = Показувати
watermark-image = Зображення
watermark-choose = Вибрати…
watermark-position = Положення
watermark-margin = Відступ
watermark-missing = Файл зображення не знайдено, тому водяний знак не відображається.
watermark-remove = Видалити водяний знак
anchor-top-left = Угорі ліворуч
anchor-top-right = Угорі праворуч
anchor-bottom-left = Унизу ліворуч
anchor-bottom-right = Унизу праворуч
anchor-center = По центру
dialog-filter-images = Зображення

## Phase 8: audio

audio-fx-hint = Клацніть, щоб застосувати до вибраних кліпів зі звуком. Їхні параметри — на панелі властивостей.
audio-select-clips = Спочатку виберіть один або кілька кліпів зі звуком.
audio-noise-removal = Шумозаглушення
audio-leveling = Вирівнювання гучності
audio-normalize = Нормалізація
audio-compressor = Компресор
audio-limiter = Лімітер
audio-fade-in = Плавне наростання
audio-fade-out = Плавне згасання
audio-ducking = Приглушення під час мовлення
audio-remove-effect = Видалити ефект
audio-no-effects = Аудіоефектів поки немає. Додайте їх на вкладці «Аудіоефекти».
audio-amount = Сила
audio-target = Цільовий рівень
audio-peak = Пік
audio-threshold = Поріг
audio-ratio = Співвідношення
audio-knee = Коліно
audio-attack = Атака
audio-release = Відновлення
audio-makeup = Компенсаційне підсилення
audio-ceiling = Стеля
audio-equalizer = Еквалайзер голосу
audio-eq-high-pass = Фільтр гулу
audio-eq-high-pass-hint = Прибирає низький гул, як-от шум від тримання пристрою, вітер або вуличний рух, нижче частоти зрізу.
audio-eq-cutoff = Частота зрізу
audio-eq-low = Низькі (200 Гц)
audio-eq-mid = Середні
audio-eq-mid-frequency = Частота середніх
audio-eq-high = Високі (8 кГц)
audio-channels = Канали
audio-channels-hint = Які вхідні канали кліп відтворює ліворуч і праворуч, наприклад коли мікрофон записано лише на один канал.
audio-channels-stereo = Стерео
audio-channels-left = Лівий на обидва
audio-channels-right = Правий на обидва
audio-channels-mono = Зведення в моно
audio-measuring = Вимірювання…
audio-measured = Виміряно { $value }, підсилення { $gain }
audio-unmeasurable = Надто тихо або надто коротко для вимірювання.
audio-envelope-hint = Гучність: перетягніть, щоб змінити; подвійне клацання додає точку.
audio-remove-point = Видалити точку гучності
timeline-track-volume = Гучність доріжки
timeline-ducking = Приглушувати цю доріжку, поки на інших звучить мовлення (клацніть правою кнопкою, щоб налаштувати)
ducking-depth = Зниження

## Phase 8: capture

recorder-camera = Камера
recorder-webcam = Вебкамера
recorder-no-camera = Камеру не знайдено
recorder-webcam-resolution = Роздільна здатність
recorder-webcam-default = Як у камері
recorder-webcam-starting = Запуск камери…
recorder-webcam-error = Камера недоступна: { $error }
recorder-webcam-failed = Запис із вебкамери зупинився: { $error }. Запис екрана збережено повністю.
narration-hint = Відтворює шкалу часу від вказівника й одночасно записує мікрофон. Озвучування розміщується на вільній доріжці там, де воно почалося. Призупинення відтворення завершує його.
narration-microphone = Мікрофон
narration-no-mic = Мікрофон не знайдено. Підключіть його й оновіть список.
narration-refresh = Оновити список пристроїв
narration-level = Вхідний рівень
narration-mute = Вимикати звук шкали часу під час запису
narration-start = Записати озвучування
narration-stop = Зупинити озвучування
narration-recording = Запис { $time }
narration-failed = Не вдалося записати озвучування: { $error }
narration-empty = Нічого не записано.

## Phase 8 fixes: capture

recorder-webcam-automatic = Автоматично (до Full HD)
recorder-webcam-stopped-live = Вебкамера зупинилася: { $error }. Запис екрана триває.
webcam-error-not-found = камеру не знайдено
webcam-error-disconnected = камеру від’єднано
webcam-error-no-picture = камера не передала зображення
webcam-error-stopped = камера перестала передавати зображення
webcam-error-unsupported = камера не пропонує жодного формату зображення, придатного для запису
webcam-error-faulty = камера повідомила про помилку
webcam-error-unavailable = у системі не встановлено мультимедійні компоненти, потрібні для роботи камер
webcam-error-encoder-stopped = кодувальник вебкамери неочікувано зупинився
effect-files-missing = { $count ->
    [one] Відсутній { $count } файл ефекту (таблиця корекції кольору або водяний знак): його ефект не застосовується.
    [few] Відсутні { $count } файли ефектів (таблиці корекції кольору або водяний знак): їхні ефекти не застосовуються.
    [many] Відсутні { $count } файлів ефектів (таблиці корекції кольору або водяний знак): їхні ефекти не застосовуються.
   *[other] Відсутні { $count } файлу ефектів (таблиці корекції кольору або водяний знак): їхні ефекти не застосовуються.
}

## Phase 8 fixes: audio

prop-reset-hint = Скидає положення, масштаб, поворот, непрозорість, кадрування та гучність. Ефекти, згасання й переходи зберігаються.

## Phase 8 fixes: scene

watermark-unreadable = Не вдалося прочитати файл зображення, тому водяний знак не відображається.

## Clip speed and freeze frames

action-freeze-frame = Стоп-кадр за вказівником
action-speed-up = Швидше
action-slow-down = Повільніше
action-normal-speed = Звичайна швидкість
action-hold-first-frame = Утримати перший кадр
action-hold-last-frame = Утримати останній кадр
key-ctrl = Ctrl
speed-normal = Звичайна
speed-custom = Власна…
speed-fit = Підігнати до
speed-fit-hint = Змінює швидкість так, щоб кліп тривав стільки часу. Діапазон медіа не змінюється.
speed-plays = Відтворює { $media } медіа за { $length }
speed-linked = Пов’язані кліпи на інших доріжках змінюються разом із ним.
speed-extreme-hint = На цій швидкості мовлення важко зрозуміти.
speed-silence-audio = Вимкнути звук
speed-badge-hint = Швидкість { $speed } · клацніть, щоб змінити
speed-drag = { $speed } · { $length }
speed-of-range = Швидкість діапазону
speed-range-faster = У { $factor } { $factor ->
    [one] раз
    [few] рази
    [many] разів
   *[other] раза
} швидше
speed-range-slower = У { $factor } { $factor ->
    [one] раз
    [few] рази
    [many] разів
   *[other] раза
} повільніше
audio-keep-pitch = Зберігати висоту тону
audio-keep-pitch-hint = Голоси зберігають природну висоту, коли кліп відтворюється швидше чи повільніше. Вимкнено: висота змінюється разом зі швидкістю.
audio-pitch = Висота тону
audio-pitch-hint = Зсуває висоту тону на півтони, не змінюючи швидкість
audio-semitones = { $value } півт.
timeline-edge-hint = Перетягніть, щоб обрізати. { $key }+перетягування змінює швидкість.
timeline-extend-hint = Тягніть далі, щоб утримати кадр
timeline-media-end = Кінець медіа
timeline-still-edge-hint = Перетягніть, щоб змінити, як довго кадр залишається нерухомим. Наступні кліпи зсуваються разом.
timeline-freeze = Стоп-кадр
prop-freeze = Стоп-кадр
prop-freeze-frame = Показує медіа в момент { $time }
freeze-no-video = Під вказівником немає відео для стоп-кадру.
edit-error-speed = Кліпи можуть відтворюватися зі швидкістю від 0,1× до 10× від звичайної.

## Freeze region

visual-fx-freeze = Заморожена область
visual-fx-freeze-hint = Зупиняє частину зображення, наприклад щоб приховати сповіщення
fx-freeze-frame = Заморожений кадр
fx-freeze-use-playhead = Взяти кадр за вказівником
fx-freeze-edit = Редагувати на полотні
fx-freeze-edit-hint = Перетягуйте область або її маркери на полотні; Shift зберігає пропорції, Esc завершує редагування
fx-freeze-video-only = Для замороженої області потрібен відеокліп.


# Additional editor and recording translations.
cursor-image = Зображення курсора
cursor-image-original = Записана форма
cursor-image-arrow = Геометрична стрілка
cursor-image-ring = Кільцевий вказівник
cursor-image-crosshair = Перехрестя
cursor-image-custom = Власне зображення
cursor-image-choose = Вибрати зображення курсора…
cursor-image-files = Зображення курсора
cursor-hotspot-x = Активна точка X
cursor-hotspot-y = Активна точка Y
cursor-image-fallback = Зображення курсора недоступне. Використовується записана форма.
cursor-edit-path = Редагувати траєкторію курсора
cursor-edit-done = Завершити редагування траєкторії курсора
cursor-edit-hint = Виберіть або перетягніть точку. Часові позначки стосуються оригінального запису. Виберіть дві точки, щоб випрямити відрізок.
cursor-edit-unavailable = Для цього кліпу немає придатних для читання даних руху курсора.
cursor-edit-limit = Ця зміна курсора перевищує підтримувані межі координат, часу або кількості точок.
cursor-point-row = Точка на { $time } с
cursor-point-handle = Маркер курсора на { $time } с
cursor-point-x = Точка курсора X
cursor-point-y = Точка курсора Y
cursor-delete-point = Видалити точку курсора
cursor-segment-start = Почати відрізок тут
cursor-straighten = Випрямити до вибраної точки
cursor-reset-path = Скинути траєкторію курсора
replace-title = Замінити медіа…
replace-media-files = Медіафайли
replace-missing = Відсутнє: { $name }
replace-relink = Знайти файл…
replace-explanation = Усі використання цього медіафайлу збережуть зміни, ефекти й часові параметри. Коротші файли або файли без потрібних потоків буде відхилено.
replace-probing = Аналіз заміни…
replace-cursor-title = Дані курсора із запису — оберіть спосіб обробки:
replace-cursor-keep = Зберегти поточні дані курсора
replace-cursor-remove = Видалити дані курсора
replace-cursor-adjacent = Використати відповідні дані курсора поруч із файлом заміни
replace-apply = Застосувати заміну
replace-probe-error = Не вдалося прочитати файл заміни. Виберіть підтримуваний медіафайл.
replace-stale = Цей медіафайл змінився під час підготовки заміни. Почніть знову.
replace-incompatible = Виберіть той самий тип медіа: відео, аудіо або нерухоме зображення.
replace-stream-missing = У файлі заміни немає відео- або аудіопотоку, використаного в монтажі.
replace-too-short = Файл заміни закороткий для наявного монтажу, стоп-кадрів або масок.
replace-complete = Медіафайл замінено. Усі зміни збережено.
preset-mkv-h264 = MKV (H.264)
export-captions = Субтитри
export-captions-mode = Режим експорту субтитрів
export-captions-off = Не експортувати субтитри
export-captions-burn = Вбудувати в зображення
export-captions-soft = Окремий потік субтитрів (текст MP4 / MKV SRT)
export-captions-ass = Окремий потік субтитрів (MKV ASS)
matte-title = Маска з доріжки / медіа
matte-source = Джерело маски
matte-mode = Режим маски
matte-none = Без маски
matte-track = Доріжка
matte-media = Медіа
matte-missing = Відсутнє джерело маски
matte-alpha = Альфа
matte-alpha-inverted = Інвертована альфа
matte-luma = Яскравість
matte-luma-inverted = Інвертована яскравість
matte-hint = Доріжки-джерела працюють і в прихованому стані. Медіа використовують вихідний час цього кліпу. Циклічні посилання та відсутні джерела прозорі.
prefs-cache-namespace-invalid = Підтека кешу має бути каталогом із доступом для запису, а не файлом чи посиланням: { $path }
prefs-region-outside = Збережена область виходить за межі цього екрана. Перед записом виберіть відповідний шаблон або змініть область.
prefs-recording = Типові налаштування запису
prefs-performance = Продуктивність
prefs-apply = Застосувати
prefs-saving = Перевірка тек і збереження…
prefs-invalid = Типові налаштування запису або ліміт кешу виходять за підтримувані межі.
prefs-worker-error = Фоновий процес налаштувань завершився до збереження.
prefs-save-error = Налаштування не застосовано: { $error }
settings-unreadable = Не вдалося прочитати збережені налаштування, тому використовуються типові значення. Попередній файл збережено як { $path }.
prefs-absolute-folder = Виберіть абсолютний шлях до теки: { $path }
prefs-recordings-folder = Тека записів
prefs-cache-folder = Тека кешу медіа
prefs-browse = Огляд…
prefs-browse-folder = Вибрати теку: { $folder }
prefs-folder-default = Залиште поле теки порожнім, щоб використати типове розташування.
prefs-preview-quality = Роздільність перегляду
prefs-quality-full = Повна
prefs-quality-half = Половина
prefs-quality-quarter = Чверть
prefs-preview-help = Змінює рендеринг і декодування перегляду. Для експорту залишається вибрана роздільність.
prefs-filmstrips = Показувати мініатюри кадрів на часовій шкалі
prefs-cache-limit = Ліміт дискового кешу (МіБ)
prefs-cache-help = Зберігає мініатюри та звукові хвилі. Нуль вимикає дисковий кеш; наявні файли залишаються до його повторного ввімкнення.
prefs-auto-proxies = Створювати проксі попереднього перегляду для важких відео після імпорту
prefs-auto-proxies-help = Нові імпортовані відео з роздільністю понад Full HD, із частотою понад 60 кадрів/с у Full HD або у форматі HEVC, AV1 чи ProRes отримують у фоновому режимі проксі попереднього перегляду 720p. Потрібен дисковий кеш. Записи не перетворюються автоматично; для експорту завжди використовуються оригінали.
prefs-recording-help = Використовуються для нових записів. Перед початком їх можна змінити у вікні запису.
prefs-source = Типове джерело запису
prefs-monitor = Типовий екран
prefs-window-fresh = Для запису вікна завжди потрібно вибрати відкрите зараз вікно.
prefs-region-x = Лівий край області
prefs-region-y = Верхній край області
prefs-region-width = Ширина області
prefs-region-height = Висота області
prefs-microphone-device = Типовий мікрофон
prefs-camera-device = Типова камера
prefs-custom-size = Власний розмір
prefs-camera-width = Ширина зображення камери
prefs-camera-height = Висота зображення камери
prefs-device-missing = Недоступно: { $device }
prefs-device-unavailable = Збережений пристрій недоступний: { $device }. Виберіть пристрій перед використанням цього джерела.
keystroke-category = Натискання клавіш
keystroke-hint = Створіть редаговані текстові виноски з журналу клавіш вибраного запису.
keystroke-window = Об’єднувати клавіші в межах
keystroke-duration = Тривалість показу
keystroke-generate = Створити виноски натискань клавіш
keystroke-select-recording = Виберіть кліп запису з журналом введення.
keystroke-read-error = Не вдалося прочитати журнал введення запису.
keystroke-empty = У вибраному проміжку кліпу немає записаних натискань клавіш.
keystroke-track = Натискання клавіш
sketch-category = Ескізи
sketch-circle = Ескіз кола
sketch-arrow = Ескіз стрілки
sketch-line = Ескіз лінії
sketch-animate = Анімувати малювання
sketch-duration = Тривалість малювання
cap-add = Додати субтитр
cap-import = Імпортувати субтитри…
cap-files = Файли субтитрів
cap-export-srt = Експортувати SRT…
cap-export-vtt = Експортувати WebVTT…
cap-import-error = Не вдалося імпортувати субтитри
cap-export-error = Не вдалося експортувати субтитри
cap-sample = Ваш субтитр
cap-timeline-hint = Двічі клацніть смугу субтитрів, щоб додати репліку. Перетягуйте репліки або їхні краї, щоб пересувати чи обрізати їх.
cap-empty = Додайте субтитр або імпортуйте файл SRT чи WebVTT.
cap-text = Текст субтитру
cap-start = Початок (секунди)
cap-end = Кінець (секунди)
cap-font = Шрифт
cap-size = Розмір тексту
cap-margin = Нижнє поле
cap-bold = Жирний
cap-italic = Курсив
cap-align-left = Вирівняти ліворуч
cap-align-center = Вирівняти по центру
cap-align-right = Вирівняти праворуч
cap-color = Колір тексту
cap-background = Тло
cap-delete = Видалити субтитр
cap-lane = Смуга субтитрів
cap-cue = Субтитр
behavior-hint = Застосуйте набір налаштувань до вибраного кліпу або перетягніть його на полотно.
behavior-select = Виберіть відеокліп або анотацію.
behavior-fade = Згасання
behavior-pop = Поява зі збільшенням
behavior-slide = Ковзання
behavior-typewriter = Друкарська машинка
behavior-pulse = Пульсація
behavior-shake = Тремтіння
behavior-entry = Вхід
behavior-during = Протягом кліпу
behavior-exit = Вихід
behavior-start = Початок (с)
behavior-duration = Тривалість (с)
behavior-amount = Інтенсивність
behavior-cycles = Цикли
behavior-remove = Видалити поведінку
behavior-easing = Плавність поведінки
behavior-linear = Лінійно
behavior-ease-in = Плавний початок
behavior-ease-out = Плавне завершення
behavior-ease-in-out = Плавний початок і завершення
behavior-hold = Утримання
path-title = Траєкторія руху
path-draw = Намалювати траєкторію руху
path-edit = Редагувати точки траєкторії
path-done = Завершити редагування на полотні
path-draw-hint = Перетягніть, щоб намалювати криву. Перетягуйте її точки, щоб змінити форму; двічі клацніть, щоб додати точку.
path-easing = Плавність руху
path-duration = Тривалість руху (с)
path-remove = Видалити траєкторію руху
path-remove-point = Видалити точку
path-point = Точка траєкторії
path-x = X
path-y = Y
corner-title = Перспектива за кутами
corner-edit = Редагувати кути перспективи
corner-keyframe = Додати ключові кадри кутів
corner-remove-keyframe = Видалити ключові кадри кутів
corner-remove = Видалити перспективу за кутами
corner-top-left = Верхній лівий
corner-top-right = Верхній правий
corner-bottom-right = Нижній правий
corner-bottom-left = Нижній лівий
corner-invalid = Кути мають утворювати опуклий чотирикутник. У цьому кадрі використовується початковий прямокутник.
corner-handle = Маркер перспективи
group-selection = Згрупувати кліпи
group-open = Відкрити групу
group-ungroup = Розгрупувати
group-default-name = Група
group-main-timeline = Головна шкала часу
group-name = Назва групи
group-close-tab = Закрити вкладку { $name }
group-local-time = Локальний час { $time }
group-export-root = Експорт охоплює весь проєкт. Щоб експортувати його частину, виберіть діапазон на головній шкалі часу.
group-unsupported = Ця операція змінила б зображення або звук. Групуйте пов’язані кліпи разом із джерелами масок. Ефекти групи, часові налаштування або накладені шари можуть перешкоджати розгрупуванню.
group-tab = Вкладка шкали часу: { $name }
group-depth-limit = Ця група досягла максимальної глибини вкладеності.
library-name = Назва ресурсу бібліотеки
library-search = Пошук у бібліотеці
library-save-selection = Зберегти вибране
library-save-effects = Зберегти набір ефектів
library-saving = Копіювання файлів ресурсу…
library-cancel = Скасувати збереження
library-cancelled = Збереження ресурсу бібліотеки скасовано.
library-saved = Ресурс збережено в бібліотеці.
library-refresh = Оновити бібліотеку
library-composition = Композиція
library-effects = Набір ефектів
library-insert = Вставити в позиції курсора відтворення
library-apply = Застосувати до вибраних кліпів
library-rename = Перейменувати ресурс
library-remove = Видалити з бібліотеки
library-remove-hint = Файли, на які є посилання, залишаться, щоб наявні проєкти продовжували працювати.
library-empty = Збережіть вибрані кліпи або набір ефектів для інших проєктів. Перетягніть ресурс на шкалу часу або полотно, щоб вставити його.
library-unavailable = Тека даних застосунку недоступна.
library-invalid-entries = Деякі записи бібліотеки не вдалося прочитати. Їхні файли збережено.
library-error-name = Введіть назву від 1 до 120 символів без керувальних символів.
library-error-duplicate = Ресурс із такою назвою вже існує. Виберіть іншу назву.
library-error-invalid = Цей ресурс бібліотеки пошкоджено або він містить некоректні посилання на файли.
library-error-newer = Для цього ресурсу бібліотеки потрібна новіша версія застосунку.
library-error-missing = Відсутній файл, потрібний цьому ресурсу. Відновіть його медіафайли або збережіть ресурс знову.
library-error-selection = Виберіть кліпи разом із пов’язаними кліпами та джерелами масок. Для наборів ефектів потрібен один кліп без маски з доріжки.
library-error-io = Бібліотеці не вдалося прочитати або записати файли. Перевірте вільне місце на диску та доступ до теки.
project-theme-title = Тема проєкту
project-theme-description = Застосуйте кольори та шрифт до всіх анотацій, зокрема в групах. Нові анотації також використовуватимуть цю тему.
project-theme-count = Анотацій у проєкті: { $count }
project-theme-presets = Палітри
project-theme-preset-studio = Студія
project-theme-preset-paper = Папір
project-theme-preset-ember = Жар
project-theme-fill = Колір заливки
project-theme-text = Колір тексту
project-theme-stroke = Колір лінії та контуру
project-theme-shadow = Колір тіні
project-theme-font = Родина шрифтів
project-theme-installed-fonts = Установлені шрифти
project-theme-choose-font = Вибрати шрифт
project-theme-font-hint = Шрифти не додаються. Недоступні шрифти замінюються резервним шрифтом засобу візуалізації.
project-theme-invalid-font = Введіть родину шрифтів від 1 до 256 символів без керувальних символів.
project-theme-apply = Застосувати тему
project-theme-stop = Припинити використання теми
project-theme-stop-hint = Зберегти поточні стилі анотацій. Нові анотації використовуватимуть стилі своїх наборів налаштувань.
project-theme-cancel = Скасувати
project-theme-applied = Тему застосовано до { $count } анотацій.
project-theme-sample = Ваша історія, розказана зрозуміло
project-theme-preview = Попередній перегляд стилю анотації
library-save-template = Зберегти шаблон проєкту
library-template = Шаблон проєкту
library-new-from-template = Новий проєкт із шаблону
package-pack = Упакувати проєкт…
package-unpack = Відкрити пакет проєкту…
package-filter = Пакет проєкту
package-destination = Виберіть батьківську теку для розпакованого проєкту
package-packing = Пакування проєкту
package-unpacking = Розпакування проєкту
package-progress-hint = Після завершення операції буде доступна повна копія.
package-saved = Пакет проєкту збережено.
package-cancelled = Операцію з пакетом проєкту скасовано.
package-error = Не вдалося обробити пакет проєкту. Перевірте файли, місце призначення, вільне місце та формат архіву. Наявні файли не перезаписуються.
package-missing = Відсутній потрібний файл: { $path }. Відновіть зв’язок із ним перед пакуванням.
package-exists = Місце призначення вже існує: { $path }. Виберіть новий файл або теку.
batch-title = Пакетний експорт
batch-hint = Експортуються збережені файли проєктів; незбережені зміни в редакторі не враховуються. Відсутні файли зупиняють експорт відповідного проєкту. Наявні вихідні файли ніколи не замінюються.
batch-project-filter = Файли проєктів
batch-add = Додати проєкти…
batch-folder = Вихідна тека…
batch-up = Перемістити вгору
batch-down = Перемістити вниз
batch-remove = Видалити
batch-start = Запустити чергу
batch-cancel = Скасувати чергу
batch-close = Закрити
batch-edit = Редагувати чергу
batch-output-name = Назва вихідного файлу
batch-pending = Очікування
batch-running = Експортування
batch-completed = Завершено
batch-failed = Помилка
batch-cancelled = Скасовано
batch-eta = Залишилося: { $time }
batch-count = Оброблено { $done } із { $total } проєктів
batch-summary = Експортовано { $done } із { $total } проєктів
batch-missing-file = Відсутній файл: { $path }
batch-output-exists = Вихідний файл уже існує: { $path }
batch-output-duplicate = Два елементи черги використовують той самий вихідний файл: { $path }
batch-output-invalid = Розширення вихідного файлу має відповідати формату: { $path }
batch-project-error = Не вдалося відкрити проєкт: { $error }
batch-error-detail = Помилка експорту: { $error }
batch-worker-ended = Процес експорту несподівано зупинився.
batch-short-side = { $size } пікселів уздовж коротшої сторони
quick-layout-title = Компонування запису
quick-layout-description = Спробуйте компонування перед редагуванням. Запис залишиться незмінним, доки ви його не застосуєте.
quick-layout-aspect = Співвідношення сторін
quick-layout-current = Зберегти поточне
quick-layout-landscape = Горизонтальне 16:9
quick-layout-portrait = Вертикальне 9:16
quick-layout-square = Квадрат 1:1
quick-layout-background = Колір тла
quick-layout-padding = Відступ навколо екрана
quick-layout-frame = Рамка екрана
quick-layout-frame-none = Без рамки
quick-layout-frame-border = Облямівка
quick-layout-frame-soft = М’яка рамка
quick-layout-camera = Камера
quick-layout-camera-rectangle = Прямокутник
quick-layout-camera-circle = Коло
quick-layout-camera-hidden = Прихована
quick-layout-camera-size = Розмір зображення камери
quick-layout-camera-position = Положення зображення камери
quick-layout-top-left = Верхній лівий
quick-layout-top-right = Верхній правий
quick-layout-bottom-left = Нижній лівий
quick-layout-bottom-right = Нижній правий
quick-layout-apply = Застосувати компонування
quick-layout-skip = Зберегти компонування запису
quick-layout-preview = Попередній перегляд компонування запису
quick-layout-error = Не вдалося застосувати компонування. Перевірте, чи записані кліпи доступні та розблоковані.
quick-layout-source-stale = Джерело або час попереднього перегляду змінилися. Оновіть макет перед застосуванням.
shortcut-title = Клавіатурні скорочення
shortcut-help = Виберіть «Змінити», а потім натисніть комбінацію клавіш. Esc скасовує дію. Скорочення запису діють глобально під час записування; зміни набудуть чинності з наступного запису.
shortcut-search = Знайти команду
shortcut-unassigned = Не призначено
shortcut-change = Змінити
shortcut-clear = Очистити
shortcut-reset = Відновити
shortcut-change-action = Змінити скорочення для: { $action }
shortcut-clear-action = Очистити скорочення для: { $action }
shortcut-reset-action = Відновити скорочення для: { $action }
shortcut-reset-all = Відновити всі скорочення
shortcut-back = Повернутися до налаштувань
shortcut-capturing = Натисніть комбінацію для: { $action } (Esc для скасування).
shortcut-conflict = Цю комбінацію призначено для: { $action }. Спочатку видаліть попереднє призначення.
shortcut-invalid = Цю клавішу не можна призначити. Esc без модифікаторів зарезервовано для закриття інструментів.
shortcut-global-unsupported = Скорочення запису підтримують літери, цифри, функціональні та навігаційні клавіші. Виберіть іншу клавішу.
shortcut-recorder-pause = Запис: Призупинити або продовжити
shortcut-recorder-stop = Запис: Зупинити
shortcut-recording-hint = Призупинити або продовжити: { $pause } · Зупинити: { $stop } · Позначка: { $marker }. Змініть їх у Налаштування → Клавіатурні скорочення.
shortcut-recorder-marker = Запис: Додати позначку
recorder-marker-add = Додати позначку запису
recorder-marker-paused = Продовжте запис, щоб додати позначку.
recorder-marker-count = Позначки: { $count }
recorder-marker-label = Позначка { $number }
recorder-marker-not-saved = Позначку не збережено
recorder-marker-failed = Не вдалося зберегти позначку запису: { $error }
recorder-marker-recovery-failed = Не вдалося відновити позначки запису: { $error }
recording-part-screen = Екран
recording-part-microphone = Мікрофон
recording-part-system-audio = Системний звук
recording-part-camera = Камера
recording-part-audio = Звук
recording-length-unknown = Не вдалося визначити тривалість { $files }, тому запис розміщено з припущеною тривалістю. Перетягніть його кінець до фактичного завершення.
recording-length-unknown-part = Не вдалося визначити тривалість { $files }, тому частини цього файлу розміщено на всю тривалість решти запису. Якщо файл закінчується раніше, заблокуйте доріжки інших частин і перетягніть кінці його частин до фактичного завершення.
palette-named-command = { $category }: { $name }
palette-numbered-preset = { $name } { $index }
palette-open-tool = Відкрити інструмент
palette-unavailable = Для цієї команди потрібен сумісний вибір або доступний пристрій.
palette-detach-audio = Відокремити звук від вибраних кліпів
palette-replace-media = Замінити вибрані медіафайли або відновити зв’язок із ними…
palette-project-properties = Показати властивості проєкту
palette-track-matte = Вибрати маску з доріжки…
palette-media-matte = Вибрати маску з медіафайлу…
palette-matte-alpha = Маска: Альфа
palette-matte-alpha-inverted = Маска: Інвертована альфа
palette-matte-luma = Маска: Яскравість
palette-matte-luma-inverted = Маска: Інвертована яскравість
palette-clear-matte = Видалити маску
library-enter-name = Введіть назву на панелі «Бібліотека», а потім збережіть ресурс.
project-format-title = Формат проєкту
clip-link = Пов’язати кліпи
clip-unlink = Від’єднати кліпи
project-format-description = Налаштуйте полотно та частоту кадрів для всього проєкту. Групи з власним полотном збережуть свої розміри.
project-format-use-monitor = Використати роздільність екрана
project-format-monitor-hint = Використовує роздільність у фізичних пікселях екрана з цим вікном редактора: { $width } × { $height }.
project-format-monitor-unavailable = Роздільність екрана з цим вікном редактора недоступна.
project-format-preset = Набір розмірів полотна
project-format-custom = Власні розміри
project-format-width = Ширина полотна
project-format-height = Висота полотна
project-format-frame-rate = Частота кадрів
project-format-rate-numerator = Чисельник частоти кадрів
project-format-rate-denominator = Знаменник частоти кадрів
project-format-timing-hint = Позиції та тривалість кліпів залишаться незмінними. Частота кадрів визначає попередній перегляд, покадрове переміщення та типові часові налаштування експорту.
project-format-apply = Застосувати формат проєкту
project-format-cancel = Скасувати
project-format-invalid-canvas = Використовуйте від 2 до 8192 пікселів на сторону, загалом не більше ніж 33,5 мільйона пікселів.
project-format-invalid-rate = Використовуйте від 1 до 240 кадрів/с із чисельником і знаменником від 1 до 1 000 000.
project-format-landscape-720 = Горизонтальне 16:9 · 1280 × 720
project-format-landscape-1080 = Горизонтальне 16:9 · 1920 × 1080
project-format-landscape-2160 = Горизонтальне 16:9 · 4K · 3840 × 2160
project-format-portrait-720 = Вертикальне 9:16 · 720 × 1280
project-format-portrait-1080 = Вертикальне 9:16 · 1080 × 1920
project-format-portrait-2160 = Вертикальне 9:16 · 2160 × 3840
project-format-square-720 = Квадрат 1:1 · 720 × 720
project-format-square-1080 = Квадрат 1:1 · 1080 × 1080
project-format-square-2160 = Квадрат 1:1 · 2160 × 2160
project-format-classic-720 = Класичне 4:3 · 960 × 720
project-format-classic-1080 = Класичне 4:3 · 1440 × 1080
project-format-classic-2160 = Класичне 4:3 · 2880 × 2160
project-format-landscape-1440 = Горизонтальне 16:9 · 2560 × 1440
project-format-wide-1200 = Широке 16:10 · 1920 × 1200
project-format-wide-1600 = Широке 16:10 · 2560 × 1600
project-format-ultrawide-1080 = Надшироке · 2560 × 1080
project-format-ultrawide-1440 = Надшироке · 3440 × 1440
project-format-ultrawide-1600 = Надшироке · 3840 × 1600
project-format-superwide-1440 = Супершироке 32:9 · 5120 × 1440
project-format-ultrawide-2160 = Надшироке · 5120 × 2160
action-duplicate = Дублювати кліпи
media-search = Пошук медіафайлів
media-filter = Фільтрувати медіафайли
media-sort = Сортувати медіафайли
media-filter-all = Усі медіафайли
media-filter-video = Відео
media-filter-audio = Звук
media-filter-images = Зображення
media-filter-used = Використані
media-filter-unused = Невикористані
media-sort-imported = Порядок імпорту
media-sort-name = Назва
media-sort-duration = Тривалість
media-sort-kind = Тип медіафайлу
media-reverse = Зворотний порядок
media-remove-unused = Видалити невикористані медіафайли
media-remove-unused-hint = Видалити невикористані елементи з проєкту. Вихідні файли залишаться на диску. Скасування дії відновить елементи.
media-no-results = Жоден медіафайл не відповідає пошуку та фільтру.
export-flac = Звук FLAC
export-custom = Власні
export-preset = Набір налаштувань
export-preset-project = Розмір проєкту
export-preset-1080 = 1080p · MP4 H.264
export-preset-4k = 4K · MP4 H.264
export-preset-720 = 720p · MP4 H.264
export-preset-vertical = Вертикальне 9:16
export-preset-web = Інтернет · MP4 зі швидким початком
export-preset-archive = Архів · ProRes HQ
export-container = Контейнер
export-video-codec = Відеокодек
export-audio-codec = Аудіокодек
export-codec-none = Немає
export-width = Ширина (пікселі)
export-height = Висота (пікселі)
export-fps-numerator = Чисельник частоти кадрів
export-fps-denominator = Знаменник частоти кадрів
export-fit = Масштабування полотна
export-fit-contain = Вмістити все полотно
export-fit-cover = Заповнити й обрізати
export-fit-stretch = Розтягнути до розміру
export-fast-start = Швидкий початок в інтернеті
export-marking = Позначати вміст ШІ
export-marking-found = Цей експорт містить вміст, створений ШІ ({ $reasons }); файл повідомляє про це в метаданих.
export-marking-off = Без позначки файл не повідомляє, що містить вміст, створений ШІ. Більше в експорті нічого не змінюється.
export-marking-impossible = Цей формат не може містити позначку: файл не повідомить, що містить вміст, створений ШІ ({ $reasons }).
export-marking-comment-only = Цей формат зберігає позначку лише як коментар, а не як окремі поля.
export-frame-unmarked = Вміст, створений ШІ ({ $reasons }): файл PNG не може містити позначку.
export-rate-mode = Керування бітрейтом
export-rate-auto = Набір налаштувань якості
export-rate-quality = Стала якість (CRF/CQ)
export-rate-cbr = Сталий бітрейт (CBR)
export-rate-vbr = Змінний бітрейт (VBR)
export-quality-value = Значення якості
export-bitrate = Бітрейт (біт/с)
export-max-bitrate = Максимальний бітрейт (біт/с)
export-buffer-size = Буфер бітрейту (біти)
export-audio-bitrate = Бітрейт звуку (біт/с)
export-two-pass = Двопрохідне кодування
export-invalid-dimensions = Використовуйте парні розміри від 2 до 16384 пікселів.
export-invalid-fps = Виберіть частоту від 1 до 240 кадрів/с.
export-invalid-range = Виберіть непорожній діапазон експорту.
export-gif-too-long = Цей GIF задовгий або завеликий для кодування в пам’яті. Скоротіть діапазон, зменште частоту кадрів або розмір вихідного зображення.
export-invalid-codecs = Цей контейнер не підтримує вибрані кодеки. Виберіть іншу комбінацію.
export-invalid-rate = Вибраний бітрейт або значення якості не підтримується.
export-invalid-passes = Для двох проходів потрібне програмне кодування H.264, HEVC або VP9 зі змінним бітрейтом. Вимкніть апаратне кодування.
export-invalid-captions = Окремі субтитри потребують MP4/MOV або MKV; ASS потребує MKV.
export-invalid-fast-start = Для швидкого початку в інтернеті потрібен MP4 або MOV.
export-protected-path = Виберіть новий вихідний файл. Файли проєкту та джерел захищено.
export-output-exists = Вихідний файл уже існує. Виберіть нову назву файлу.
export-invalid-path = Виберіть коректний шлях вихідного файлу.
export-output-access = Немає доступу до місця призначення.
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
track-settings-title = Налаштування доріжки
track-settings-hint = Змініть назву доріжки або її висоту на шкалі часу. Кліпи та їхні часові налаштування залишаться незмінними.
track-settings-name = Назва доріжки
track-settings-default-name = Автоматична назва доріжки
track-settings-height = Висота (пункти)
track-settings-reset-height = Типова висота
track-settings-apply = Застосувати налаштування доріжки
sequence-title = Імпортувати послідовність зображень
sequence-description = Створіть 8-бітну відеокопію, закодовану без втрат, із прозорістю. Оригінальні зображення залишаться незмінними. Копія потребує додаткового місця на диску; подальші зміни зображень не оновлюватимуть її.
sequence-choose-first = Вибрати перше зображення…
sequence-image-files = Файли зображень
sequence-summary = { $count } кадрів · від { $first } до { $last }
sequence-name = Назва медіафайлу
sequence-rate = Частота кадрів послідовності
sequence-rate-num = Чисельник частоти кадрів
sequence-rate-den = Знаменник частоти кадрів
sequence-storage = Розташування відеокопії
sequence-choose-folder = Вибрати теку…
sequence-scanning = Перевірка пронумерованих зображень…
sequence-progress = Створення відеокопії: { $done } / { $total }
sequence-import = Створити й імпортувати відео
sequence-cancel = Скасувати
sequence-complete = Послідовність зображень імпортовано. Додайте її з панелі медіафайлів на шкалу часу.
sequence-error-numbered = Виберіть зображення з номером кадру в назві.
sequence-error-duplicate = Номер кадру { $number } повторюється. Видаліть дублікат із цієї теки.
sequence-error-gap = Відсутній кадр номер { $number }. Використовуйте неперервну послідовність.
sequence-error-count = Виберіть послідовність від 1 до 100 000 кадрів.
sequence-error-rate = Введіть коректну частоту від 1 до 240 кадрів/с.
sequence-error-image = { $file } має містити рівно одне зображення й не містити звуку.
sequence-error-size = { $file } має інші розміри. Усі зображення мають бути одного розміру; нічого не імпортовано.
sequence-error-io = Не вдалося прочитати послідовність або зберегти відеокопію. Перевірте файли, місце призначення та вільне місце.
sequence-cancelled = Імпорт послідовності зображень скасовано.
marker-add-clip = Додати позначку кліпу
marker-manage = Керувати позначками
marker-edit-title = Редагувати позначки
marker-clip-list = Позначки кліпу
marker-untitled = Позначка без назви
marker-label = Назва позначки
marker-source-time = Час джерела
marker-seconds-suffix = { " с" }
marker-timeline-time = Час на шкалі часу
marker-clock-hint = Позначки кліпу слідують за кадром джерела. Позначки шкали часу використовують час поточної шкали. Вкладені позначки включаються до розділів експорту.
marker-scope-clip = Позначка кліпу
marker-scope-timeline = Позначка шкали часу
marker-empty = Немає видимих позначок. Додайте позначку в позиції курсора відтворення.
marker-frozen-hint = Позначка на замороженому кадрі з’являється один раз на початку стоп-кадру.
canvas-safe-areas = Безпечні зони (5% / 10%)
canvas-snap-guides = Прив’язувати до полотна та кліпів (Alt вимикає)
canvas-crop-reset = Скинути обрізання
canvas-crop-hint = Перетягніть край або кут, щоб обрізати зображення.
canvas-crop-annotation = Для анотацій використовуються налаштування розміру. Виберіть зображення або групу для обрізання.
canvas-crop-select = Для обрізання виберіть одне видиме зображення або групу на розблокованій доріжці.
canvas-crop-top-left = Обрізати верхній лівий кут
canvas-crop-top = Обрізати згори
canvas-crop-top-right = Обрізати верхній правий кут
canvas-crop-right = Обрізати справа
canvas-crop-bottom-right = Обрізати нижній правий кут
canvas-crop-bottom = Обрізати знизу
canvas-crop-bottom-left = Обрізати нижній лівий кут
canvas-crop-left = Обрізати зліва
action-fullscreen-preview = Повноекранний перегляд
fullscreen-preview-title = Перегляд · { $name }
fullscreen-preview-exit = Вийти з перегляду (Esc)
fullscreen-preview-seek = Позиція перегляду
crop-keyframes-previous = Попередній ключовий кадр обрізання
crop-keyframes-toggle = Перемкнути ключовий кадр обрізання
crop-keyframes-next = Наступний ключовий кадр обрізання
crop-keyframes-add = Додати ключовий кадр обрізання
crop-keyframes-remove = Видалити ключовий кадр обрізання
crop-keyframes-easing = Плавність обрізання
transition-iris = Діафрагма
transition-blur = Розчинення з розмиттям
transition-cube = Куб
transition-page-flip = Перегортання сторінки
transition-easing = Плавність переходу
transition-easing-default = Класична плавність
transition-seconds = { " " }с
cursor-click-style = Вигляд клацання
cursor-click-style-rings = Кільця
cursor-click-target = Мішень клацання
cursor-click-sound = Звук клацання
cursor-click-sound-off = Вимкнути звук клацання
cursor-click-sound-volume = Гучність клацання
recording-recovery-title = Відновити записи
recording-recovery-dismiss = Не відновлювати
recording-recovery-dismiss-all = Відхилити всі
recording-recovery-dismiss-hint = Відхилені записи більше не пропонуватимуться для відновлення. Оригінальні файли буде збережено.
recording-recovery-dismiss-error = Не вдалося зберегти відмову: { $error }
recording-recovery-dismissing = Збереження відмови…
recording-recovery-explanation = Ці записи було перервано або ще не збережено в проєкті редактора. Відновлення зберігає оригінальні файли.
recording-recovery-interrupted = Перерваний запис
recording-recovery-ready = Готово до відкриття в редакторі
recording-recovery-unavailable = Не вдалося прочитати цей сеанс: { $error }
recording-recovery-recover = Відновити й відкрити
recording-recovery-later = Пізніше
recording-recovery-cancel = Скасувати
recording-recovery-discovering = Пошук перерваних записів…
recording-recovery-working = Відновлення запису…
recording-recovery-cancelling = Скасування; файли запису буде збережено…
recording-recovery-error = Не вдалося відновити запис: { $error }
recording-recovery-worker-error = Процес відновлення несподівано зупинився.
recording-recovery-sidecar-truncated = Журнал введення обірвався. Відновлено повні записи курсора, клавіш і позначок.
recording-recovery-sidecar-missing = Журнал введення відсутній. Відновлений запис не містить записаного курсора або подій введення.
recording-recovery-sidecar-invalid = Не вдалося прочитати журнал введення. Оригінальний журнал збережено.
recording-recovery-media-interrupted = Наприкінці виявлено пошкоджені медіадані. Відновлено попередні повні пакети.
recording-handoff-not-placed = Не вдалося розмістити запис. Його файли збережено, а під час наступного запуску буде запропоновано відновлення.
recording-handoff-checkpoint-failed = Запис доступний, але його автоматичне передавання до проєкту не вдалося завершити. Збережіть проєкт. { $error }
recording-audio-dropped = Аудіовхід було перевантажено: { $count } кадрів семплів замінено тишею. Перевірте запис.
recording-managed-failed = Запис зупинився з помилкою. Оригінальні файли збережено для відновлення. { $error }
recording-discard-failed = Не вдалося повністю відкинути запис. Решту файлів збережено для відновлення. { $error }
recording-recovery-action = Відновити записи…
recorder-region-action = Вибрати область запису…
recorder-region-selection = Вибір на екрані
recorder-region-select = Вибрати область на екрані
recorder-region-title = Виберіть область запису
recorder-region-hint = Потягніть за кут або край, щоб змінити розмір. Перетягніть область за середину, щоб перемістити її. Утримуйте Shift і тягніть у будь-якому місці, щоб виділити нову область. Esc — скасування.
recorder-region-surface = Область запису
recorder-region-values = X: { $x } · Y: { $y } · { $width } × { $height } пікселів
recorder-region-use = Використати цю область
recorder-region-positioning = Підготовка дисплея…
recorder-region-display-changed = Розташування дисплеїв змінилося. Скасуйте й виберіть дисплей знову.
recorder-region-error = Не вдалося вибрати область запису: { $error }
recorder-region-invalid = Виберіть область у межах цього дисплея з парними шириною та висотою щонайменше 2 пікселі.
recorder-region-invalid-display = Цей дисплей не можна використати для вибору області. Скасуйте й виберіть інший дисплей.
recorder-region-invalid-scale = Не вдалося визначити масштаб дисплея. Скасуйте й виберіть дисплей знову.
recorder-region-missing-display = Цей дисплей більше недоступний або його неможливо однозначно визначити. Скасуйте й виберіть дисплей знову.
camera-title = Камера композиції
camera-clip-zoom = Масштаб кліпу
camera-open = Відкрити камеру композиції
camera-enable = Увімкнути камеру композиції
camera-remove = Видалити камеру композиції
camera-reset = Скинути кадр камери
camera-hint = Кадруйте цю шкалу часу незалежно від її кліпів. Додайте ключові кадри для анімації; перетягуйте рамку огляду для панорамування або її кут для масштабування. Нерухомі доріжки зберігають порядок шарів.
camera-overview = Область огляду камери
camera-center-x = Центр камери X
camera-center-y = Центр камери Y
camera-zoom = Масштаб камери
camera-percent-suffix = { " %" }
camera-add-key = Додати ключовий кадр камери
camera-remove-key = Видалити ключовий кадр камери
camera-previous-key = Попередній ключовий кадр камери
camera-next-key = Наступний ключовий кадр камери
camera-easing = Плавність руху камери
camera-tracks = Доріжки, що слідують за цією камерою
camera-track-follow = { $name }: слідувати за камерою
camera-follow = Слідувати за камерою композиції
camera-selected-track-follow = Увімкнути слідування вибраної доріжки за камерою
camera-selected-track-fixed = Залишити вибрану доріжку нерухомою на екрані
camera-captions-follow = Субтитри слідують за камерою
camera-captions-follow-hint = Застосовується до перегляду та вбудованих у зображення субтитрів. Окремі субтитри розміщує відеопрогравач.
camera-captions-fixed = Залишити субтитри нерухомими на екрані
camera-error-mixed-tracks = Ці доріжки по-різному слідують за камерою. Перед групуванням установіть для них однакові налаштування камери або збережіть вибране в бібліотеці.
camera-error-caption-ownership = Групування змінило б камеру, яка рухає субтитри. Залиште субтитри поза цією групою або змініть їхнє налаштування слідування за камерою.
camera-error-active-child = Ця група має власну рухому камеру. Видаліть її перед розгрупуванням.
camera-error-precision = Ця зміна перевищила б обмеження анімації камери. Спочатку спростіть анімацію камери.
camera-error-view = Кадр камери має залишатися в межах полотна за масштабу від 100 до 2000%.
camera-error-keys = Ключові кадри камери мають мати різні, зростаючі часові позиції, не менші за нуль.
camera-error-time = Анімацію камери не можна перемістити за межі підтримуваного часового діапазону шкали.
palette-motion-point-remove = Видалити точку траєкторії руху { $index }
palette-open-category = Відкрити категорію анотацій: { $name }
palette-remove-favorite = Видалити улюблене { $index }: { $name }
palette-insert-favorite = Вставити улюблене { $index }: { $name }
palette-marker-edit = Редагувати вибрану позначку
palette-marker-close = Закрити редактор позначок
palette-language = Мова: { $name }
palette-clear-selection = Скасувати вибір кліпів і діапазону
palette-recent-project = Відкрити нещодавній проєкт: { $name }
palette-group-parent = Відкрити батьківську шкалу часу
palette-group-close-current = Закрити поточну вкладку групи
palette-property-position = Положення
palette-property-key-add = Додати ключовий кадр: { $property }
palette-property-key-remove = Видалити ключовий кадр: { $property }
palette-property-axis-key = { $command } ({ $axis })
palette-visual-reset = Скинути ефект: { $effect }
palette-visual-remove = Видалити ефект: { $effect }
palette-visual-choose-lut = Вибрати файл LUT…
palette-visual-edit-freeze = Редагувати область заморожування на полотні
palette-visual-finish-freeze = Завершити редагування області заморожування
palette-visual-normal = Звичайне покриття
palette-audio-remove = Видалити ефект: { $effect }
palette-audio-reset-pitch = Скинути висоту тону
palette-audio-allow-pitch = Дозволити зміну висоти тону зі швидкістю
palette-audio-channels = Аудіоканали: { $mode }
palette-behavior-remove = Видалити поведінку: { $kind } · { $phase } · { $index }
palette-watermark-choose = Вибрати зображення водяного знака…
palette-watermark-hide = Приховати водяний знак
palette-watermark-show = Показати водяний знак
palette-track-ducking-settings = Налаштування приглушення доріжки
palette-cursor-apply-preset = Застосувати набір налаштувань курсора: { $name }
palette-cursor-remove-highlight = Вимкнути підсвічування курсора
palette-cursor-remove-spotlight = Вимкнути прожектор курсора
palette-cursor-remove-magnify = Вимкнути лупу курсора
palette-cursor-remove-clicks = Вимкнути ефекти клацань
recorder-palette-title = Команди запису
recorder-palette-local-hint = Пошук стосується цього запису. Escape закриває список команд.
palette-transition-start = Початковий перехід: { $name }
palette-transition-end = Кінцевий перехід: { $name }
palette-transition-remove-start = Видалити початковий перехід
palette-transition-remove-end = Видалити кінцевий перехід
palette-transition-start-title = Початковий перехід
palette-clip-zoom-fit = Вписати кліп у полотно
palette-group-target = { $name } · Вкладка { $index }
palette-transition-end-title = Кінцевий перехід
narration-not-placed = Не вдалося розмістити озвучення на початковій шкалі часу. Воно залишається доступним серед медіафайлів; додайте його в потрібне місце. Файл: { $path }

# Recording finalization
recorder-finishing = Завершення запису…
recorder-discarding = Видалення запису…
recorder-finalizer-start-failed = Не вдалося почати завершення. Файли запису залишаються захищеними. { $error }
recorder-finalizer-retry = Повторити завершення
recorder-finalizer-worker-failed = Завершення несподівано перервалося. Перевірте решту файлів у розділі відновлення записів.

recorder-window-missing = Вибране вікно більше недоступне. Виберіть інше вікно.
recorder-window-minimized = Вибране вікно згорнуто. Розгорніть його та спробуйте знову.

# Recording startup
recorder-starting = Запуск запису…
recorder-start-canceling = Скасування запуску запису…
recorder-start-retry = Спробувати ще раз
recorder-start-background-failed = Не вдалося продовжити операцію. Спробуйте ще раз. { $error }
recorder-start-worker-failed = Запуск запису несподівано перервався. Перевірте решту файлів у розділі відновлення записів.

# Native input logging startup diagnostics.
recorder-hook-mouse-failed = Не вдалося почати запис дій миші (помилка Windows { $code }).
recorder-hook-keyboard-failed = Не вдалося почати запис натискань клавіш (помилка Windows { $code }).
recorder-hook-worker-stopped = Запис вводу завершився до готовності.

annotations-visualizers = Аудіовізуалізації
annotation-audio-level-bars = Стереосмуги рівня
audio-waveform-source = Показує обидва аудіоканали композиції за вибраний проміжок перед поточною позицією.
audio-waveform-window = Вікно форми хвилі
audio-waveform-window-value = { $duration } мс
palette-waveform-window = Установити вікно форми хвилі на { $duration } мс
annotation-audio-waveform = Стереохвиля
audio-levels-source = Пікові рівні стерео показаної композиції (від −60 до 0 dBFS).
audio-levels-pending = Підготовка візуалізації звуку…
audio-levels-failed = Візуалізація звуку недоступна.
audio-source-unavailable = Джерело звуку недоступне.
audio-source-select = Джерело аудіо
audio-source-composition = Композиція
audio-source-unbound = Не призначено
audio-source-track-hint = Використовує ефекти й гучність доріжки до кінцевого обмеження рівня. Згенеровані звуки клацань не враховуються.
audio-source-export-unavailable = Для експорту відео й зображень кожна аудіовізуалізація потребує доступного й допустимого джерела.
export-source-unreadable = Не вдається декодувати вихідний файл кліпу, тому цього кліпу не було б в експорті: { $path }
audio-source-analysis-limit = Аудіовізуалізація перевищує підтримувану кількість джерел або тривалість.
audio-levels-limit = Візуалізація звуку перевищує підтримувану довжину шкали часу.
audio-levels-retry = Повторити аналіз звуку
audio-levels-refresh = Оновити візуалізацію звуку
audio-levels-stale = Цей попередній перегляд змінився. Оновіть візуалізацію звуку.
audio-levels-layout-refresh = Оновити попередній перегляд компонування
export-worker-failed = Експорт несподівано зупинився. Спробуйте ще раз.

# Caption animation
cap-animation = Анімація
cap-animation-none = Немає
cap-animation-fade = Плавна поява й зникнення
cap-fade-durations-edit = Задати тривалість появи й зникнення…
cap-fade-duration-entry = Поява (мс)
cap-fade-duration-exit = Зникнення (мс)
cap-fade-durations-apply = Застосувати появу й зникнення
cap-fade-durations-cancel = Скасувати
cap-fade-durations-custom = Цей ефект було змінено. Після застосування його буде замінено ефектом із новою тривалістю появи й зникнення.
cap-animation-static-output = Анімація відображається в попередньому перегляді та у відео з вбудованими в зображення субтитрами, але не у файлах чи окремих доріжках субтитрів.

# Source-audio quiet-section review
silence-title = Тихі ділянки
silence-source-hint = Аналізує вихідний звук до ефектів; інші доріжки не враховуються. Виберіть результат для перевірки на шкалі часу.
silence-threshold = Поріг (dBFS)
silence-minimum = Мінімальна тривалість (мс)
silence-padding = Зберегти з кожного краю (мс)
silence-analyze = Аналізувати вихідний звук
silence-cancel = Скасувати аналіз
silence-retry = Аналізувати знову
silence-pending = Аналіз вихідного звуку…
silence-selection = Виберіть один кліп із моно- або стереозвуком. Стоп-кадри не підтримуються.
silence-cancelled = Аналіз скасовано.
silence-failed = Не вдалося завершити аналіз звуку. Повторіть спробу або виберіть інше джерело.
silence-limit = Досягнуто межі аналізу. Виберіть коротше джерело.
silence-layout = Джерело не є моно або стерео протягом усього запису. Виберіть інше джерело.
silence-stale = Виділення, джерело або налаштування змінилися. Запустіть аналіз знову.
silence-empty = У цьому кліпі немає тихих ділянок, що відповідають налаштуванням.
silence-quantized = Часові мітки запису можуть обмежувати точність цих пропозицій.
silence-select-range = Вибрати { $start } – { $end }

# Stereo spectrum visualizer
annotation-audio-spectrum = Стереоспектр
audio-spectrum-source = Стереозвук відображуваної композиції. Низькі частоти ліворуч, високі праворуч.

# Quiet-result review navigation
silence-previous = Попередня тиха ділянка
silence-next = Наступна тиха ділянка
silence-position = Результат { $current } із { $total }
silence-count = Результати: { $total }

# Editable drawings made during recording.
recorder-drawing-tools = Інструменти малювання
recorder-draw-pointer = Миша
recorder-draw-width = Товщина
recorder-draw-block = Розмір пікселя
recorder-draw-undo = Скасувати останній малюнок
recorder-draw-clear = Приховати все
recorder-draw-hint = Перетягніть, щоб малювати. Esc/права кнопка: миша. Згодом можна редагувати в групі запису; оригінал залишається без пікселізації.
recorder-draw-paused = Продовжте запис, щоб малювати.
recorder-draw-failed = Не вдалося показати або зберегти малюнок. Наведіть вказівник, щоб переглянути подробиці.
recorder-draw-red = Червоний
recorder-draw-yellow = Жовтий
recorder-draw-green = Зелений
recorder-draw-blue = Синій
recorder-draw-white = Білий
recording-part-drawings = Малюнки під час запису
recorder-metadata-recovery-failed = Не вдалося відновити маркери або малюнки запису: { $error }

# Reviewed quiet-range editing
silence-cut-title = Перевірений виріз
silence-cut-start = Початок (секунди)
silence-cut-end = Кінець (секунди)
silence-cut-apply = Застосувати перевірений виріз
silence-cut-scope = Видаляє цей діапазон з усіх розблокованих доріжок показаної композиції та закриває проміжок. Інші доріжки не аналізувалися; заблоковані кліпи залишаються на місці.
silence-batch-title = Перевірені ділянки для вирізання
silence-batch-mark = Додати цю ділянку
silence-batch-update = Оновити додану ділянку
silence-batch-mark-command = Додати або оновити перевірену ділянку
silence-batch-remove = Прибрати цю ділянку
silence-batch-clear = Очистити додані ділянки
silence-batch-apply = Вирізати додані ділянки
silence-batch-included = Додано
silence-batch-count = Додано ділянок: { $count }
silence-batch-included-range = Додана ділянка: { $start } – { $end }
silence-batch-empty = Додайте хоча б одну перевірену ділянку.
silence-batch-limit = Додані ділянки перевищують межу обробки. Додайте менше ділянок або спростіть шкалу часу.
silence-batch-overlap = Додані ділянки не повинні перекриватися.
silence-batch-scope = Проаналізовано лише вибране джерело. Ці ділянки буде вирізано з усіх розблокованих доріжок композиції. На інших доріжках або в ефектах може бути звук.
silence-cut-stale = Перед вирізанням проаналізуйте джерело та виберіть актуальну пропозицію.
silence-cut-range = Виберіть непорожній діапазон у межах однієї актуальної пропозиції.
silence-cut-locked = Аналізований кліп або групу, що його містить, заблоковано.
silence-cut-fragment = Змініть межі так, щоб жодна частина кліпу, що залишається, не була коротшою за 1 мс.

# Runtime preview proxies
proxy-title = Проксі попереднього перегляду
proxy-generate = Створити проксі попереднього перегляду (720p)
proxy-use = Використовувати проксі
proxy-original = Використовувати оригінальне відео
proxy-cancel = Скасувати створення проксі
proxy-remove = Видалити проксі
proxy-hint = Відео зі зниженою роздільністю для монтажу. Для звуку й експорту використовуються оригінали.
proxy-none = Немає проксі попереднього перегляду
proxy-working = Створення проксі попереднього перегляду…
proxy-ready = Проксі попереднього перегляду готовий
proxy-active = Використовується проксі попереднього перегляду
proxy-error = Проксі попереднього перегляду недоступний: { $error }
proxy-cache-required = Увімкніть кеш медіа в Налаштуваннях, щоб створювати проксі попереднього перегляду.
proxy-cancelling = Завершення скасування створення проксі…
proxy-frames = Оброблено кадрів: { $frames }
proxy-partial = Для деяких відеопотоків використовується оригінал: { $count }
proxy-error-budget = Недостатньо місця в кеші для цього проксі. Збільште ліміт кешу або видаліть інші проксі.
proxy-error-busy = Інше завдання обробки проксі ще завершується.
proxy-error-stale = Вихідний медіафайл змінився. Створіть проксі заново.
proxy-error-cancelled = Створення проксі скасовано.
proxy-error-worker = Не вдалося обробити проксі. Спробуйте ще раз.

# Offline HTML5 export and player
export-delivery = Тип результату
export-delivery-file = Відео- або аудіофайл
export-delivery-html = Пакет HTML5 (ZIP)
export-html-profile = MP4 · H.264 · AAC (необов’язково)
export-html-toc = Додати зміст
export-html-packaging = Пакування експорту HTML5…
export-html-publishing = Завершення пакета HTML5…
export-html-invalid-profile = Пакети HTML5 потребують MP4 з відео H.264 та необов’язковим звуком AAC. Субтитри можуть бути вимкнені, вбудовані в зображення або перемикні; ASS не підтримується.
export-html-metadata-limit = Назва проєкту, метадані розділів або текст субтитрів завеликі для пакета HTML5.
export-html-file-limit = Відтворене відео завелике для пакета HTML5.
export-html-zip-required = Виберіть назву файлу з розширенням .zip для пакета HTML5.
html-player-video = Відео
html-player-contents = Зміст
html-player-chapter = Розділ { $number }
html-player-usage = Розпакуйте ZIP, а потім відкрийте index.html у браузері.
html-player-unsupported = Цей браузер не може відтворити експортоване відео.

# Explicit switchable browser captions in HTML5 delivery.
html-player-captions = Субтитри
html-player-captions-unsupported = Цей браузер не може показувати перемикні субтитри.
export-html-caption-hint = Субтитри в браузері можна вмикати й вимикати. Шрифт, розташування та оформлення можуть відрізнятися від полотна. Щоб зберегти оформлення й анімацію, вбудуйте субтитри в зображення.
export-html-caption-time = Час субтитру неможливо безпечно представити в пакеті HTML5.
export-html-captions-soft = Перемикні субтитри браузера

# Timeline editing relationships
timeline-linked-clip = Пов’язаний кліп
timeline-linked-partner = Кліп, пов’язаний для редагування
timeline-linked-locked = Заблокований пов’язаний кліп
timeline-linked-scope = Контур показує зв’язки для редагування, а не всі кліпи, яких торкнеться операція. Переміщення або видалення може охоплювати пов’язані кліпи; властивості змінюють вибраний кліп. Для операцій із діапазоном і магнітних доріжок діють окремі правила.
timeline-linked-locked-hint = Цей пов’язаний кліп заблоковано. Деякі операції з пов’язаними кліпами недоступні.
timeline-clip-name = Кліп на часовій шкалі: { $name }
recorder-draw-pen = Фломастер
recorder-draw-too-long = Цей штрих задовгий. Відпустіть кнопку миші й почніть новий штрих.

# Transform motion blur (editor-applied motion only).
visual-fx-motion-blur = Розмиття трансформації
visual-fx-motion-blur-hint = Розмиває анімовані переміщення, масштаб і поворот.
fx-motion-exposure = Витримка (мс)
fx-motion-blur-scope = Використовує зображення біля курсора відтворення. Рух усередині відео не змінюється; інші ефекти й батьківські камери зберігають поточний вигляд.

# Spectrum display geometry
audio-spectrum-bands = Смуги спектра
audio-spectrum-bands-hint = Смуги на канал. Кожен стовпець показує максимальний рівень у своєму діапазоні частот.
palette-spectrum-bands = Спектр: { $count } смуг на канал
audio-spectrum-style = Стиль спектра
audio-spectrum-style-hint = Усі стилі показують ті самі смуги з того самого джерела звуку; змінюється лише спосіб малювання.
audio-spectrum-style-bars = Стовпці
audio-spectrum-style-radial = Радіальний
audio-spectrum-style-line = Лінія
audio-spectrum-inner-radius = Внутрішній радіус
audio-spectrum-inner-radius-none = Немає
audio-spectrum-inner-radius-value = { $percent }%
audio-spectrum-line-fill = Заливка під лінією
audio-spectrum-radial-source = Стереозвук відображуваної композиції. Лівий канал — на лівій половині, правий — на правій, низькі частоти вгорі.
palette-spectrum-style = Стиль спектра: { $style }
palette-spectrum-inner-radius = Радіальний спектр: внутрішній радіус { $percent }%
annotation-audio-spectrum-radial = Радіальний спектр
annotation-audio-spectrum-line = Лінійний спектр

# Explicit preview representation sizes
proxy-generate-360 = Створити проксі попереднього перегляду (360p)
proxy-generate-1080 = Створити проксі попереднього перегляду (1080p)
proxy-profile-current = Поточний профіль: { $height }p

# Explicit preview proxy batch selection and progress.
proxy-batch-open = Створити пакет проксі…
proxy-batch-cancel = Скасувати пакет проксі
proxy-batch-title = Створити проксі для перегляду
proxy-batch-alias-hint = Елементи з одним джерелом використовують спільний проксі перегляду.
proxy-batch-include = Додати { $name }
proxy-batch-include-path = Додати { $name } — { $path }
proxy-batch-include-id = Додати { $name } — { $path } — #{ $id }
proxy-batch-empty = Немає проаналізованих відео.
proxy-batch-source-changed = Джерело змінено
proxy-batch-limit = Виберіть не більше { $count } медіаелементів.
proxy-batch-count = Вибрано елементів: { $items } · Джерел: { $sources }
proxy-batch-stale-hint = Зніміть вибір зі змінених елементів і виберіть їх знову перед запуском.
proxy-batch-start = Запустити пакет проксі
proxy-batch-start-changed = Вибір або кеш змінено. Перевірте пакет перед запуском.
proxy-batch-draft-changed = Документ або кеш змінено. Відкрийте новий пакет проксі.
proxy-batch-show = Показати пакет проксі
proxy-batch-progress = Пакет проксі перегляду
proxy-batch-waiting = Очікування
proxy-batch-working = Потік { $stream } · Оброблено кадрів: { $frames }
proxy-batch-ready = Готово · Відеопотоків: { $count }
proxy-batch-partial = Частково · Проксі-потоків: { $ready } · Початкових потоків: { $original }
proxy-batch-skipped = Пропущено · джерело змінено
proxy-batch-not-started = Не запущено · пакет зупинено
proxy-batch-running = Триває обробка пакета проксі.
proxy-batch-finished = Обробку пакета проксі завершено.
proxy-batch-dismiss = Прибрати звіт пакета проксі
proxy-batch-hide = Приховати пакет проксі

# Reviewed offline caption generation
cap-generate = Створити субтитри
cap-generate-title = Автоматичні субтитри
cap-generate-setup = Виберіть наявні файли моделей small-q8 і Silero VAD або явно завантажте підтримувану пару нижче.

# Explicit optional model setup; opening the window never starts a download.
cap-model-download-open = Завантажити підтримувані моделі…
cap-model-download-title = Необов’язкове налаштування моделей
cap-model-download-review = Два файли зафіксованих версій, приблизно 253,1 MiB, від зазначених нижче постачальників. У картках моделей вказано ліцензію MIT. Завантажити розпочинає передавання; розпізнавання залишається локальним. Моделі не входять до складу програми.
cap-model-download-file = { $name } · { $bytes } байтів
cap-model-download-hash = SHA-256: { $hash }
cap-model-download-destination-note = Виберіть локальну батьківську теку. У ній буде створено нову теку caption-models-small-q8; наявні файли й теки ніколи не замінюються.
cap-model-download-choose = Вибрати теку призначення…
cap-model-download-destination = Призначення: { $path }
cap-model-download-windows = Завантаження моделей наразі потребує Windows. Наявні файли моделей можна вибирати й надалі.
cap-model-download-start = Завантажити й вибрати для цього сеансу
cap-model-download-cancel = Скасувати завантаження
cap-model-download-close = Закрити налаштування моделей
cap-model-download-progress = Отримано { $done } / { $total } байтів
cap-model-download-cancelling = Скасування… Нове завантаження чекатиме завершення поточного з’єднання й фонового завдання.
cap-model-download-cancelled = Завантаження скасовано. Жодної моделі не вибрано.
cap-model-download-saved = Моделі перевірено й збережено, але не вибрано, оскільки налаштування закрито чи скасовано або змінено вибір моделей. Ви можете вибрати збережені файли вище.
cap-model-download-selected = Моделі перевірено й вибрано для цього сеансу. Розпізнавання почнеться лише після вибору Почати розпізнавання.
cap-model-download-failed = Не вдалося завантажити моделі. Наявні файли й поточний вибір моделей збережено.
cap-model-download-network-error = Відповідь або перенаправлення постачальника відхилено. Приймаються лише підтримувані джерела HTTPS.
cap-model-download-timeout = Досягнуто обмеження часу передавання моделі. Ви можете почати нове завантаження.
cap-model-download-folder-error = Виберіть доступну теку на локальному диску без посилань і перенаправлених батьківських тек.
cap-model-download-stage-error = Тимчасова тека завантаження несподівано змінилася. Невідомі файли збережено.
cap-model-download-collision = Місце призначення вже існує. Виберіть іншу батьківську теку або наявні файли моделей.
cap-model-download-integrity-error = Отриманий файл не відповідає точному підтримуваному розміру або SHA-256. Пару моделей не було надано для використання.
cap-generate-choose-model = Вибрати мовну модель…
cap-generate-choose-vad = Вибрати модель VAD…
cap-generate-model = Мовна модель
cap-generate-vad = Модель VAD
cap-generate-not-configured = Не вибрано
cap-generate-source-limit = Виберіть один розблокований кліп із прив’язаним моно- або стереопотоком. Повне джерело може тривати до 10 хвилин; вибраний фрагмент має вкладатися в обмеження вибраного профілю моделі.
cap-generate-complete-limit = Повністю декодоване джерело перевищує 10 хвилин.
cap-generate-request-limit = Вибраний аудіофрагмент перевищує 60 секунд.
cap-generate-audio-stream = Аудіопотік (індекс у файлі)
cap-generate-language = Мова розпізнавання
cap-generate-en = Англійська
cap-generate-de = Німецька
cap-generate-cancel = Скасувати створення
cap-generate-apply = Застосувати перевірені субтитри
cap-generate-review = Перевірити субтитри
cap-generate-include = Включити субтитр
cap-generate-edit-text = Чернетковий текст субтитра
cap-generate-empty = Мовних субтитрів не отримано.
cap-generate-preparing = Підготовка оригінального аудіо…
cap-generate-starting = Завантаження мовних моделей…
cap-generate-recognizing = Розпізнавання мовлення…
cap-generate-cancelling = Скасування та очікування завершення розпізнавання…
cap-generate-cancelled = Створення скасовано.
cap-generate-stale = Джерело або контекст редагування змінився. Створіть нову чернетку.
cap-generate-failed = Не вдалося створити субтитри.
cap-generate-applied = Перевірені субтитри додано. Наявні субтитри збережено.
cap-generate-invalid-cues = Кожен включений субтитр має бути в межах вибраного кліпу, тривати щонайменше 1 мс і містити текст. Межа: 4096 субтитрів, 64 КіБ на субтитр і 1 МіБ тексту загалом.

cap-generate-start = Почати розпізнавання
cap-generate-original-source = Аналізує оригінальне джерело до гучності, вимкнення звуку й аудіоефектів.
cap-generate-runtime-missing = Перевірена програма розпізнавання недоступна. Використовуйте повний пакет застосунку.
cap-generate-model-mismatch = Вибрані файли не відповідають підтримуваним моделям small-q8 і Silero VAD.

# Explicit clip-bound audio stream selection.
prop-audio-stream = Аудіопотік
prop-audio-stream-option = Потік { $index } · { $channels } кан. · { $rate } Гц
prop-audio-stream-missing = Потік { $index } недоступний
prop-audio-stream-help = Змінює відтворення, експорт і подальше створення субтитрів. Наявні субтитри не змінюються.
prop-audio-stream-unsupported = Можна вибрати лише моно- або стереопотоки з допустимою частотою дискретизації.
prop-audio-stream-unavailable = Вибір потоку недоступний для цього джерела або заблокованого кліпу.
prop-audio-stream-stale = Джерело змінилося. Відкрийте меню аудіопотоку знову.

## Reviewed audio alignment
align-audio = Вирівняти звук
align-audio-help = Виберіть два кліпи зі звичайною швидкістю та моно- або стереозвуком, виділивши в кожному джерелі від 3 до 60 секунд. Кожне повне джерело має тривати не більше 600 секунд. Перед аналізом підтвердьте аудіопотоки.
align-audio-batch-help = Виберіть один опорний кліп і до { $max } кліпів для переміщення. Використовуйте моно- або стереокліпи зі звичайною швидкістю та вибраними уривками по 3–60 секунд із джерел тривалістю не більше 600 секунд. Підтвердьте показані аудіопотоки. Усі вибрані цільові кліпи мають бути допустимими; інакше зміни не застосовуються до жодного.
align-audio-audition-target = Уривок попереднього прослуховування { $index }: { $name }
align-audio-batch-audition-help = Виберіть уривок попереднього прослуховування цільового кліпу, а потім порівняйте повне початкове або вирівняне зведення. Вибір іншого кліпу зупиняє поточне прослуховування.
align-audio-reference = Опорний кліп
align-audio-target = Кліп для переміщення
align-audio-confirm-streams = Підтверджую показані аудіопотоки та їхні індекси у файлі
align-audio-analyze = Аналізувати
align-audio-cancel = Скасувати
align-audio-original = Слухати оригінал
align-audio-aligned = Слухати вирівнювання
align-audio-stop = Зупинити прослуховування
align-audio-apply = Застосувати вирівнювання
align-audio-idle = Виберіть опорний і цільовий кліпи, а потім підтвердьте їхні аудіопотоки.
align-audio-analyzing = Аналіз вихідного звуку…
align-audio-cancelling = Зупинення аналізу та прослуховування…
align-audio-cancelled = Скасовано. Нова робота почнеться після завершення поточної обробки.
align-audio-stale = Джерело або стан редактора змінилися. Повторіть аналіз.
align-audio-failed = Не вдалося завершити операцію.
align-audio-ready = Вирівнювання готове до перевірки.
align-audio-applied = Вирівнювання застосовано.
align-audio-offset = Запропонований зсув
align-audio-similarity = Подібність
align-audio-margin = Відрив від інших зсувів
align-audio-overlap = Збіжне перекриття
align-audio-audition-help = Порівнюється лише звук, не більше 10 секунд. Вихідне зображення та збережена позиція відтворення не змінюються. Подібність і відрив не є ймовірностями.
align-audio-details = Технічні відомості

# Timed screen/camera layouts
timed-layout-title = Макети в часі
timed-layout-help = Виберіть екран і камеру, а потім перевірте редаговану послідовність макетів. Приховані зображення зберігають звук.
timed-layout-screen = Екран
timed-layout-camera = Камера
timed-layout-camera-missing = Файл камери відсутній. Відновіть зв’язок із ним або перевірте макет лише з екраном.
timed-layout-review-screen-only = Перевірити альтернативний макет лише з екраном
timed-layout-screen-only-help = Ця чернетка використовує екран протягом усього інтервалу макета. Застосування змінює лише макет. Відновіть зв’язок із файлом камери, щоб повернути її зображення та звук, якщо його збережено у файлі.
timed-layout-review = Перевірити вибрану пару
timed-layout-add = Додати зміну біля вказівника
timed-layout-segments = Зміни макета
timed-layout-start = Початок послідовності
timed-layout-end = Кінець послідовності
timed-layout-boundary = Час зміни
timed-layout-preset = Шаблон макета
timed-layout-transition = Тривалість переходу
timed-layout-limited = Перехід обмежено наступною зміною або кінцем послідовності.
timed-layout-aspect = Формат макета
timed-layout-aspect-canvas = Полотно проєкту
timed-layout-preserve = Зберегти поточну форму
timed-layout-rounded = Заокруглений прямокутник
timed-layout-shape-whole = Форма камери діє на весь кліп камери, зокрема поза послідовністю.
timed-layout-overrides = Налаштування
timed-layout-position = Зміщення позиції (полотно)
timed-layout-stale = Ця чернетка застаріла. Перевірте вибрану пару знову.
timed-layout-source = Виберіть два доступні відеоджерела.
timed-layout-locked = Розблокуйте обидві доріжки та батьківську групу.
timed-layout-detach = Від’єднати рецепт макета
timed-layout-detach-help = Видаляються лише метадані макета. Ключові кадри залишаються для ручного редагування.
timed-layout-preview = Перегляд чернетки
timed-layout-preview-time = Час перегляду
timed-layout-pip = Зображення в зображенні
timed-layout-side-by-side = Поруч
timed-layout-top-bottom = Зверху і знизу
timed-layout-screen-only = Лише екран
timed-layout-camera-only = Лише камера

timed-layout-error-same = Екран і камера мають бути різними кліпами.
timed-layout-error-order = Розмістіть камеру на доріжці вище екрана або поміняйте ролі.
timed-layout-error-overlap = Вибрані кліпи не мають спільного видимого інтервалу.
timed-layout-error-range = Межі макета мають бути всередині обох кліпів.
timed-layout-error-options = Неприпустима область, обтинання або зміщення.
timed-layout-error-animation = Ручна анімація, обертання чи інше керування геометрією конфліктує з макетом.
timed-layout-error-recipe = Рецепт більше не відповідає кліпам. Від’єднайте метадані, зберігши ключові кадри; відсутній партнер автоматично не замінюється.

# Explicit local automation session and output grants.
automation-title = Локальна автоматизація
automation-off = Автоматизацію вимкнено
automation-help = Надайте поточний проєкт одному довіреному локальному клієнту для перегляду й дозволених змін, зокрема тексту субтитрів. Додаткові файли та одноразовий запис області потребують явного дозволу.
automation-share = Надати доступ до проєкту
automation-disable = Вимкнути автоматизацію
automation-waiting = Очікування автентифікованого клієнта
automation-connected = Клієнт підключено
automation-retiring = Завершення активної роботи…
automation-connection = Підключення
automation-copy-connection = Копіювати підключення
automation-secret = Секрет сеансу
automation-reveal = Показати секрет
automation-hide = Приховати секрет
automation-copy-secret = Копіювати секрет
automation-secret-hidden = Секрет приховано
automation-secret-help = Не розголошуйте цей секрет. Вимкнення автоматизації робить його недійсним. Закриття вікна залишає сеанс активним.
automation-targets = Дозволені призначення
automation-grant-help = Виберіть новий файл. Дозвіл діє лише для цього точного призначення; наявні файли не перезаписуються.
automation-save-target = Копія проєкту
automation-export-target = Експорт MP4
automation-grant-save = Вибрати місце збереження проєкту…
automation-grant-export = Вибрати місце експорту…
automation-no-target = Призначення не дозволено
automation-export-profile = Експорт: увесь кореневий проєкт, поточне полотно та частота кадрів, MP4 H.264/AAC.
automation-last-command = Остання команда
automation-error = Подробиці
automation-close = Закрити вікно
automation-edit = Автоматизоване редагування
automation-job = Останнє завдання
automation-cancel-job = Скасувати завдання
automation-enable-failed = Не вдалося запустити локальну автоматизацію.

# Explicit approval of exact automation inputs.
automation-inputs = Дозволені вхідні файли
automation-input-help = Виберіть проєкт або медіафайли, потім перевірте й дозвольте всі файли у списку. Сам вибір не відкриває та не імпортує їх.
automation-project-dirty-help = Перед відкриттям дозволеного проєкту збережіть або відкиньте поточні зміни звичайними засобами проєкту. Автоматизація не може відкинути їх за вас.
automation-project-input = Проєкт для відкриття
automation-media-input = Медіафайли для імпорту
automation-no-input = Вхідні файли не дозволено
automation-choose-project = Вибрати проєкт для відкриття…
automation-choose-media = Вибрати медіафайли для імпорту…
automation-pending-input = Перевірка доступу до файлів
automation-pending-help = Дозвіл надає цьому сеансу право читати всі файли нижче. Клієнт однаково має окремо надіслати запит на відкриття або імпорт.
automation-approve-input = Дозволити всі файли у списку
automation-cancel-input = Скасувати дозвіл на файли
automation-input-lifetime = Дозволені файли ресурсів захищено від зміни та видалення до закриття застосунку, навіть після вимкнення автоматизації. Супровідні файли не завантажуються автоматично.
automation-input-resource = Ресурс проєкту
automation-input-cursor-data = Записані дані вказівника

# Root-time HTML training authoring and player.
training-title = Навчання в HTML
training-add-question = Додати запитання біля курсора
training-add-hotspot = Додати активну область біля курсора
training-questions = Запитання
training-hotspots = Області навігації
training-new-question = Нове запитання
training-new-hotspot = Нова область
training-prompt = Текст запитання
training-choice = Варіант
training-correct-choice = Правильний варіант
training-correct = Правильно
training-add-choice = Додати варіант
training-remove-choice = Видалити варіант
training-feedback-correct = Відгук за правильної відповіді
training-feedback-incorrect = Відгук за неправильної відповіді
training-label = Підпис області
training-time = Час запитання
training-start = Початок
training-end = Кінець
training-target = Час переходу
training-rectangle = Прямокутник у відео (0–1)
training-x = X
training-y = Y
training-width = Ширина
training-height = Висота
training-threshold = Поріг проходження
training-preview = Схема розташування (без відео)
training-preview-time = Час попереднього перегляду
training-up = Угору
training-down = Униз
training-delete = Видалити елемент
training-apply = Застосувати навчання
training-cancel = Скасувати навчання
training-help = Запитання й навігація призначені лише для експорту HTML. Час закріплено в головній композиції; редагування кліпів його не зсуває. Усі головні доріжки мають бути розблоковані.
training-stale = Проєкт, вибір або стан редагування змінилися. Скасуйте й знову відкрийте редактор.
training-invalid = Виправте некоректні поля перед застосуванням.
training-outside = Деякі моменти виходять за межі проєкту. Метадані можна застосувати, але перед експортом HTML потрібно виправити час.
training-question-type = Тип запитання
training-type-single = Одна відповідь
training-type-multiple = Кілька відповідей
training-type-true-false = Правда/неправда
training-weight = Бали
training-true = Правда
training-false = Неправда
training-multiple-help = Правильні відповіді: позначте кожен правильний варіант. Учасники отримують бали, лише якщо їхній вибір точно збігається.
training-needs-correct = Позначте принаймні одну правильну відповідь.
html-player-training = Навчання
html-player-questions = Запитання
html-player-navigation = Навігація
html-player-submit-answer = Надіслати відповідь
html-player-continue-video = Продовжити відео
html-player-restart-attempt = Почати заново
html-player-correct = Правильно
html-player-incorrect = Неправильно
html-player-unanswered = Без відповіді
html-player-answered = Відповідь надано
html-player-completed = Завершено
html-player-incomplete = Не завершено
html-player-passed = Пройдено
html-player-failed = Не пройдено
html-player-score = Бали
html-player-answer-progress = Відповіді
html-player-select-answer = Виберіть відповідь перед надсиланням.
html-player-no-hotspots = Зараз немає областей навігації.
html-player-training-unavailable = Для інтерактивного навчання потрібен JavaScript у цьому браузері.
html-player-training-usage = Відповіді залишаються в цій вкладці. Перезапуск очищує спробу. Кнопки навігації зберігають стан відтворення. Використовуйте вигляд сторінки для запитань та областей; вбудований повноекранний режим відео може їх приховати.
html-player-true = Правда
html-player-false = Неправда
html-player-select-all = Виберіть усі правильні відповіді.
export-html-training-invalid = Виправте запитання або час областей перед експортом HTML.
export-html-training-range = Видима область навігації веде за межі діапазону експорту.
export-html-training-time = Час навчання неможливо безпечно подати в HTML-програвачі.

# Explicit SCORM 1.2 delivery and LMS session messages.
export-delivery-scorm12 = SCORM 1.2 (Попередня версія)
export-scorm-profile = Попередня версія SCORM 1.2 з одним SCO для завантаження в LMS. Без LMS сторінка пропонує практику без обліку. SCORM 2004 не підтримується; сертифікація не заявляється.
html-scorm-title = Облік результатів у LMS
html-scorm-help = Попередня версія: відповідність допоміжних керувальних XML-файлів вимогам і сумісність із реальними LMS ще не перевірені. Явна заміна перезаписує раніше збережені результати цією локальною спробою.
html-scorm-retry = Повторити збереження
html-scorm-exit = Зберегти й завершити
html-scorm-practice = Продовжити без обліку
html-scorm-replace = Перезаписати збережені результати цією спробою
html-scorm-restart = Почати практику заново
export-scorm-title = Заголовок містить символи, які неможливо подати в XML 1.0.
export-scorm-size = SCORM 1.2 вимагає пакета ZIP32 розміром менш ніж 4 ГіБ, разом з усіма файлами та метаданими архіву.
html-scorm-saved = Результати збережено.
html-scorm-save-failed = Не вдалося зберегти результати. Повторіть збереження явно.
html-scorm-finished = Сеанс LMS завершено.
html-scorm-finish-unsaved = Сеанс LMS завершено з незбереженими результатами.
html-scorm-finish-failed = Не вдалося завершити сеанс LMS.
html-scorm-practice-unsaved = Практика без обліку; попередні результати не збережено.
html-scorm-untracked-practice = Практика без обліку результатів.
html-scorm-relaunch-required = Запустіть матеріал знову з LMS, щоб почати сеанс з обліком результатів.
html-scorm-resume-conflict = Збережені результати недійсні або належать іншому експорту. Виберіть практику без обліку або явно перезапишіть результати цією локальною спробою.
html-scorm-api-unavailable = API LMS не знайдено. Результати цієї практики не обліковуються.
html-scorm-initialize-failed = Не вдалося почати сеанс LMS. Результати цієї практики не обліковуються.
html-scorm-read-only-mode = Режим перегляду або повторення LMS: практика без обліку результатів.
html-scorm-video-metadata = Очікування метаданих відео.
html-scorm-read-failed = Не вдалося прочитати результати з LMS. Результати цієї практики не обліковуються.

html-scorm-training-help = Перевіряйте збереження поступу за статусом навчальної платформи нижче. «Почати практику заново» завершує відстеження перед очищенням локальної спроби. Використовуйте вигляд сторінки для запитань та активних областей; вбудований повноекранний режим відео може їх приховати.

# Embedded static SVG artwork.
svg-import-title = Імпортувати SVG-графіку
svg-artwork = SVG-графіка
svg-import-unavailable = У поточному стані редагування неможливо вставити SVG. Завершіть активну операцію та виберіть розблоковану композицію.
svg-import-size-limit = Виберіть звичайний SVG-файл розміром до 2 МіБ.
svg-import-read-error = Не вдалося прочитати SVG-файл: { $details }
svg-import-invalid = Цей SVG виходить за межі підтримуваної статичної підмножини або містить помилки: { $details }
svg-import-time-limit = На шкалі часу недостатньо поданого часу для статичного SVG-кліпу.
svg-colors = Кольори SVG
svg-colors-help = Суцільну заливку й обведення кожної фігури можна змінювати окремо. Скидання повертає імпортований колір; непрозорість фарби зберігається.
svg-paint-fill = Фігура { $number }: заливка
svg-paint-stroke = Фігура { $number }: обведення
svg-original-color = Імпортований колір: { $color }
svg-reset-color = Скинути

# Embedded Lottie shape animation.
lottie-import-title = Імпортувати анімацію Lottie
lottie-artwork = Анімація Lottie
lottie-import-unavailable = У поточному стані редагування неможливо вставити Lottie. Завершіть активну операцію та виберіть розблоковану композицію.
lottie-import-size-limit = Виберіть звичайний JSON-файл Lottie розміром до 2 МіБ; підтримувані пакети dotLottie v2 з однією анімацією можуть мати розмір до 8 МіБ.
lottie-import-read-error = Не вдалося прочитати JSON-файл Lottie: { $details }
lottie-import-invalid = Цей файл Lottie виходить за межі підтримуваної анімації фігур або містить помилки: { $details }
lottie-import-time-limit = На шкалі часу недостатньо поданого часу для анімації Lottie.
lottie-colors = Кольори Lottie
lottie-import-help = Вбудована анімація фігур використовує вихідну тривалість без автоматичного повторення. Підтримуються JSON і сумісні пакети dotLottie v2 з однією анімацією; зовнішні ресурси, теми й автомати станів не підтримуються.
lottie-paint-fill = Шар { $layer }, фігура { $number }: заливка
lottie-paint-stroke = Шар { $layer }, фігура { $number }: обведення


# Screenshot tutorial authoring
tutorial-title = Створити урок зі знімків екрана
tutorial-help = Упорядкуйте до 32 знімків як редаговані кліпи. Підписи, виділені області й позначки клацань необов’язкові. Файли зображень залишаються зовнішніми. Час редагується в мілісекундах.
tutorial-add = Додати знімки екрана…
tutorial-steps = Кроки
tutorial-duration = Тривалість кроку
tutorial-label = Підпис
tutorial-focus = Виділити область уваги
tutorial-x = X
tutorial-y = Y
tutorial-width = Ширина
tutorial-height = Висота
tutorial-click = Показати позначку клацання
tutorial-click-time = Час клацання в кроці
tutorial-transition = Перехід до наступного кроку
tutorial-cut = Склейка
tutorial-dissolve = Наплив
tutorial-dissolve-time = Тривалість напливу
tutorial-effective-dissolve = Фактичний наплив у перегляді
tutorial-last-cut = Останній крок не має вихідного переходу.
tutorial-preview = Перегляд уроку
tutorial-preview-time = Час перегляду
tutorial-total = Загальна тривалість
tutorial-placement = Вставити на нових доріжках з
tutorial-up = Перемістити раніше
tutorial-down = Перемістити пізніше
tutorial-remove = Видалити крок
tutorial-insert = Вставити урок
tutorial-close = Закрити
tutorial-loading = Читання знімків екрана…
tutorial-empty = Додайте файли PNG, JPEG або BMP і перевірте їхній порядок.
tutorial-stale = Документ або контекст редагування змінився. Закрийте цю чернетку й відкрийте новий урок.
tutorial-error = Не вдалося створити урок: { $details }
tutorial-cancelled = Завантаження знімків екрана скасовано.
tutorial-unavailable = Уроки зі знімків екрана недоступні в поточному контексті редагування.

# Custom color effect review
custom-color-title = Власний колірний ефект
custom-color-import = Імпортувати пакет ефекту…
custom-color-enabled = Ефект увімкнено
custom-color-defaults = Скинути параметри
custom-color-remove = Видалити ефект
custom-color-preview = Перегляд ефекту
custom-color-pause = Для перегляду призупиніть відтворення на видимому кадрі вибраного кліпу.


# Explicit one-shot automation recording
automation-session-help = Надайте поточний проєкт і його відкриті ресурси одному локальному клієнту. Додаткові файли потребують явного дозволу. У Windows для запису потрібен окремий одноразовий дозвіл нижче.
automation-recording-title = Одноразовий запис екрана
automation-recording-help = Виберіть область і папку, а потім дозвольте один запис. Лише автентифікований клієнт може запустити його після підтвердження. Тільки відео, 30 кадрів/с, відлік 3 секунди; без звуку й вебкамери.
automation-recording-lifetime = Від’єднання або вимкнення автоматизації безпечно зупиняє її активний запис. Закриття цього вікна залишає сеанс увімкненим. Дозвіл не зберігається для наступних сеансів.
automation-recording-region = Вибрана область екрана
automation-recording-choose-region = Вибрати область запису…
automation-recording-directory = Папка керованих записів
automation-recording-choose-directory = Вибрати папку запису…
automation-recording-none = Не вибрано
automation-recording-managed = У цій папці зберігаються пронумеровані керовані записи. Рухи курсора й клацання зберігаються разом із відео.
automation-recording-approve = Дозволити один раз
automation-recording-approved = Один запис дозволено; очікування запиту клієнта.
automation-recording-cancel = Відкликати дозвіл на запис
automation-recording-active = Запис через автоматизацію
automation-recording-queued = Запит запису в черзі
automation-recording-countdown = Відлік перед записом
automation-recording-starting = Запуск запису…
automation-recording-recording = Триває запис
automation-recording-paused = Запис призупинено
automation-recording-retiring = Зупинка й завершення запису…
automation-recording-importing = Імпортування запису…
automation-recording-completed = Запис завершено
automation-recording-failed = Помилка запису
automation-recording-recoverable = Запис потребує відновлення
automation-recording-cancelled = Запис скасовано

recorder-mic-test-start = Перевірити мікрофон
recorder-mic-test-stop = Зупинити перевірку
recorder-mic-test-opening = Відкриття мікрофона…
recorder-mic-test-stopping = Зупинка перевірки мікрофона…
recorder-mic-test-help = Показує поточний рівень сигналу вибраного мікрофона.
recorder-mic-test-level = Рівень входу { $db } дБ
recorder-mic-test-error = Помилка перевірки мікрофона — { $details }
recorder-mic-test-before-recording = Зупиніть перевірку мікрофона перед записом.

scene-package-title = Scene Package із записом
scene-package-private = Приватний технічний формат: recording-basic-1. Експортується зафіксована коренева композиція, а не проєкт чи пакет джерел.
scene-package-prepare = Підготувати запис
scene-package-publish = Підтвердити й створити пакет
scene-package-idle = Виберіть сховище рендерів, а потім підготуйте запис.
scene-package-preparing = Підготовка повного запису…
scene-package-publishing = Створення пакета…
scene-package-cancelled = Скасовано. Перш ніж починати знову, дочекайтеся завершення фонового процесу.
scene-package-stale = Вихідний документ або виділення змінилися. Закрийте цей перегляд і відкрийте його знову.
scene-package-ready = Запис підготовлено. Перевірте зображення, звук і заяви для надсилання.
scene-package-reused = Перевірений збережений запис використано повторно без перекодування.
scene-package-saved = Пакет створено.
scene-package-failed = Операція завершилася помилкою. Наявні файли збережено.
scene-package-worker-failed = Фоновий процес підготовки запису несподівано зупинився.
scene-package-render = Зафіксований рендер
scene-package-store-note = Виберіть постійну папку під вашим контролем. Незмінений зафіксований вміст повторно використовує збережений MP4 навіть після повторного відкриття проєкту. Якщо відомий запис відсутній або змінений, операцію буде відхилено; такі записи ніколи не замінюються без повідомлення.
scene-package-store = Вибрати сховище рендерів…
scene-package-initialize = Ініціалізувати вибрану порожню папку як нове сховище рендерів
scene-package-marked = Використовувати позначений діапазон кореневої шкали часу
scene-package-codec = Оригінальні медіа · поточне полотно й частота кадрів · H264/AAC, 48 kHz, стерео · вбудовані в зображення субтитри · розділи в маніфесті
scene-package-outgoing = Запис і розділи для надсилання
scene-package-inventory = Склад: manifest.json, media/recording.mp4 і текст ліцензії лише за умови його долучення. Без оригіналів, файла проєкту, транскрипту чи журналів введення.
scene-package-preview = Перевірити зображення та звук
scene-package-play = Відтворити для перевірки
scene-package-pause = Призупинити перевірку
scene-package-position = Позиція перевірки
scene-package-sound = Увімкнути звук для цієї перевірки
scene-package-silent = Перевіряти без звуку
scene-package-destination = Місце збереження нового пакета — наявні файли не перезаписуються
scene-package-choose-output = Вибрати місце збереження пакета…
scene-package-name = Назва пакета (необов’язково)
scene-package-language = Код мови мовлення (необов’язково, наприклад de або en)
scene-package-rights = Права й долучена ліцензія
scene-package-rights-note = Це ваші заяви. Дозвіл поширювати відрендерений запис як окремий файл відрізняється від дозволу редагувати, рендерити або публікувати його джерела.
scene-package-redistributable = Я дозволяю поширювати відрендерений запис як окремий файл
scene-package-license = Ідентифікатор ліцензії або undeclared
scene-package-source = Джерело відомостей про права
scene-package-attribution = Зазначення авторства (необов’язково)
scene-package-license-attach = Долучити наведений нижче текст ліцензії в UTF8
scene-package-license-text = Точний текст ліцензії для надсилання (до 1 MiB)
scene-package-declarations = Заяви про походження та розкриття інформації
scene-package-provenance-note = Типово походження невідоме, а розкриття інформації не перевірено. Назви, методи запису й хеші файлів не підтверджують походження. Наведені нижче заяви приписуються вам і не засвідчуються застосунком.
scene-package-unknown = Походження невідоме
scene-package-nonsynthetic = Я заявляю, що цей запис не є синтетичним
scene-package-synthetic = Я заявляю про наявність синтетичного вмісту в цьому записі
scene-package-declarer = Ім’я користувача, який робить заяву
scene-package-confirmer = Ім’я людини, яка підтверджує відомості про ШІ
scene-package-confirmer-required = Пакет зазначає частини запису, створені ШІ, і того, хто це підтверджує. Введіть своє ім’я, щоб створити пакет.
scene-package-reason = Код причини синтетичного вмісту (малі літери й дефіси)
scene-package-deepfake = Рішення щодо позначення дипфейку
scene-package-genai = Рішення щодо розкриття використання генеративного ШІ на YouTube
scene-package-unreviewed = Не перевірено
scene-package-yes = Так
scene-package-no = Ні
scene-package-reviewer = Ім’я користувача, який виконує перевірку
scene-package-reviewed = Я перевірив(-ла) цей запис для надсилання, його склад і свої заяви.

# Session-only shotlist metadata guide.
shotlist-title = Навігатор списку кадрів…
shotlist-session-note = Приватний навігатор лише за метаданими на час цього сеансу. Проєкт, медіа й історія скасування залишаються без змін.
shotlist-choose = Вибрати пакет…
shotlist-analyze = Проаналізувати пакет
shotlist-confirm = Підтвердити навігатор
shotlist-idle = Виберіть пакет, а потім проаналізуйте його.
shotlist-analyzing = Перевірка метаданих, архіву та хешів файлів…
shotlist-verifying = Повторна перевірка утримуваного пакета перед підтвердженням…
shotlist-ready = Перегляньте запропонований навігатор і зміни перед підтвердженням.
shotlist-cancelled = Скасовано. Попередній навігатор не змінено.
shotlist-stale = Редактор або виділення змінилися. Перед підтвердженням повторіть аналіз.
shotlist-no-change = Змін у навігаторі немає. Наявний пакет і виділення збережено.
shotlist-adopted = Навігатор підтверджено на час цього сеансу.
shotlist-refused = Пакет або оновлення відхилено. Попередній навігатор не змінено.
shotlist-progress = Файли { $files }/{ $total } · байти { $bytes }/{ $all }
shotlist-candidate = Запропонований навігатор
shotlist-separate = Цей проєкт отримає окремий навігатор. Наявні навігатори буде збережено.
shotlist-update-summary = Додано { $added } · видалено { $removed } · оновлено { $revised } · змін у поданні { $presentation }
shotlist-update-details = Переглянути подробиці оновлення
shotlist-canvas-change = Цільове полотно змінюється; наявні прив’язки записаних дублів залишилися б без змін.
shotlist-forget = Закрити цей навігатор сеансу
shotlist-report = Звіт про перевірку
shotlist-accepted = Прийнято профілем, що обробляє лише метадані.
shotlist-unperformed = Не виконано:
# Session-only shotlist guide. Foreign field values are displayed separately.
shotlist-guide-empty = У цьому навігаторі немає кадрів.
shotlist-guide-previous = Попередній кадр
shotlist-guide-next = Наступний кадр
shotlist-guide-position = Кадр { $position } із { $total }
shotlist-guide-canvas = Цільове полотно: { $width } × { $height } · { $num }/{ $den } fps · { $rate } Hz
shotlist-guide-media-ignored = Перелічені медіа перевірено лише за хешами. У цьому навігаторі медіа не декодуються й не відображаються.
shotlist-guide-scene = Сцена
shotlist-guide-shot-title = Назва кадру
shotlist-guide-instruction = Інструкції для запису
shotlist-guide-narration = Текст телесуфлера
shotlist-guide-target = Цільова тривалість: { $seconds } s · { $ticks } flicks
shotlist-guide-reference-ignored = Цей кадр має зображення-зразок. Воно не відображається в профілі shotlist-meta-1.

# Guided take-session controls; translated from the approved 71-key block.
take-session-title = Сеанс дублів за планом
take-session-note = Метадані сеансу зберігаються у вибраній папці окремо від історії скасування редактора. Відхилення дубля зберігає вихідні записи, а номери дублів ніколи не використовуються повторно.
take-session-create = Створити папку сеансу…
take-session-open = Відкрити папку сеансу…
take-session-update-guide = Оновити з поточного плану
take-session-prepare = Підготувати залишені дублі
take-session-review = Перевірити вихідний пакет
take-session-new-workspace = Новий робочий простір дубля
take-session-record-setup = Налаштувати запис…
take-session-record-note = Запис починається лише через елементи керування записом. Мікрофон, камера, системний звук і запис натискань клавіш залишаються вимкненими, доки ви явно не виберете їх у цих елементах.
take-session-open-take = Відкрити редагований проєкт дубля
take-session-discard = Відхилити дубль
take-session-restore = Відновити дубль
take-session-preferred = Бажаний дубль для цього плану
take-session-rerender = Відрендерити як новий вміст на поточному полотні
take-session-folder = Папка сеансу
take-session-identity = ID сеансу
take-session-no-session = Створіть або відкрийте папку сеансу, щоб зберігати ідентичність та історію дублів.
take-session-no-guide = Спочатку виберіть прийнятий список знімальних планів.
take-session-guide = Поточний прийнятий список планів
take-session-package-id = ID пакета списку планів
take-session-project-ref = Посилання на вихідний проєкт
take-session-guide-revision = Ревізія списку планів
take-session-select-shot = Вибрати план
take-session-shot-id = ID плану
take-session-shot-revision = Ревізія плану
take-session-captured-revision = Ревізія плану на момент запису
take-session-workspace = Робочий простір дубля за планом
take-session-takes = Дублі сеансу
take-session-no-takes = Дублів немає. Сам робочий простір не є записом.
take-session-row = Дубль { $number } · план { $shot } · { $id }
take-session-take-id = Незмінний ID дубля
take-session-number = Номер дубля: { $number }
take-session-kept = Залишено
take-session-discarded = Відхилено — виключено з експорту
take-session-finalizing = Завершення запису
take-session-recovery = Потрібне відновлення
take-session-revised-binding = Цей дубль зберігає попередню ревізію плану. Оновлення списку не змінює його прив’язку.
take-session-removed-binding = Цього плану більше немає у списку. Його дубль і прив’язку на момент запису збережено.
take-session-recorded-at = Початок запису
take-session-no-recorded-at = Часова мітка початку запису недоступна.
take-session-format = { $width } × { $height } · { $num }/{ $den } кадр/с · { $rate } Гц
take-session-opening = Відкриття сеансу…
take-session-updating = Оновлення знімка списку планів…
take-session-preparing = Підготовка версій залишених дублів…
take-session-verifying = Перевірка збережених медіа для відправлення…
take-session-publishing = Публікація нового пакета…
take-session-retiring = Очікування завершення розпочатої роботи…
take-session-progress = Завершено { $done }/{ $total }
take-session-outgoing = Перевірити дублі для відправлення
take-session-confirm = Підтвердити новий пакет
take-session-inventory-note = Передаються лише залишені відрендерені дублі, manifest.json та заявлені файли ліцензій. Вихідні записи, редаговані проєкти й журнали не включаються. Наявні файли призначення ніколи не замінюються.
take-session-mixed-formats = Повторно використані версії зберігають формат запису. Змінений або явно заново відрендерений вміст використовує полотно поточного плану; перевірте кожен формат нижче.
take-session-version = Версія вмісту: { $version }
take-session-reused = Повторне використання точних збережених байтів медіа
take-session-new-render = Нова відрендерена версія вмісту
take-session-media-size = Тривалість: { $ticks } flicks · { $bytes } байтів
take-session-media-hash = SHA256 відрендерених медіа
take-session-content-hash = Хеш вмісту дубля
take-session-preview = Перевірити цей дубль для відправлення
take-session-files = Заявлені файли для відправлення
take-session-file-bytes = { $bytes } байтів
take-session-reviewed = Я перевірив усі дублі для відправлення, прив’язки, версії, формати та свої заяви.
take-session-rights-note = Ці заяви стосуються всіх включених відрендерених дублів. Дозвіл на розповсюдження окремого файла відрізняється від дозволу редагувати, рендерити або публікувати його джерела.
take-session-redistributable = Я дозволяю розповсюджувати включені відрендерені дублі як окремі файли
take-session-license-limit = Розмір доданої ліцензії в UTF8 не має перевищувати 1 MiB.
take-session-declarer-required = Для заяви про походження потрібне ім’я користувача, який робить заяву.
take-session-declarations-invalid = Перевірте права й походження: ліцензія та джерело відомостей про права не можуть бути порожніми, код причини містить лише малі латинські літери, цифри й дефіси, а долучена ліцензія не може бути порожньою.
take-session-provenance = Заяви про походження вихідного вмісту
take-session-unmarked-only = Наведена нижче заява стосується лише дублів без позначки у відрендереному файлі.
take-session-provenance-note = За замовчуванням походження невідоме. Назви, способи захоплення та хеші файлів не доводять походження. Застосунок не засвідчує ваші явні заяви.
take-session-nonsynthetic = Я заявляю, що включені дублі не є синтетичними
take-session-synthetic = Я заявляю про наявність синтетичного вмісту у включених дублях
take-session-recording-active = Запис дубля за планом

# Explicit acknowledgement of an uncertain earlier publication.
take-session-pending-title = Результат попередньої публікації не з’ясовано
take-session-pending-note = Під час попередньої спроби архів міг бути опублікований до переривання. Відсутність файлів не доводить невдачу. З міркувань обережності збережіть запропоновані версії, щоб не використовувати їхні ідентичності повторно; це не є підтвердженням того, що архів було опубліковано.
take-session-pending-ack = Я розумію, що ці версії буде збережено як такі, що могли бути опубліковані.
take-session-pending-keep = Зберегти версії, які могли бути опубліковані

# Explicit recovery of the originally assigned take recording.
take-session-recover-take = Відновити дубль
take-session-confirm-recovery = Підтвердити збережену контрольну точку
take-session-recovery-note = Відновлення зберігає початковий номер і час початку цього дубля. Перегляньте та збережіть призначений йому робочий простір, перш ніж підтверджувати відновлений запис.
take-session-recovery-unavailable = Цей дубль не має зв’язку з керованим записом, який можна перевірити. Збережіть його файли й перегляньте збережений робочий простір або звичайні пропозиції відновлення; для іншого запису створіть новий дубль. Це резервування не можна завершити, прив’язавши інший проєкт.

# Explicit session-only speech model profiles.
cap-generate-profile = Профіль моделі розпізнавання мовлення
cap-generate-profile-small = Small Q8
cap-generate-profile-turbo = Large v3 Turbo Q8
cap-generate-profile-limit = Виберіть один незаблокований кліп із моно- або стереозвуком. Усе джерело: до 10 хвилин. Вибрана ділянка джерела: до { $seconds } секунд.
cap-generate-profile-session = Цей вибір діє лише в поточному сеансі. Його зміна скидає вибрану модель мовлення та створені пропозиції; виберіть відповідний файл моделі.
cap-generate-profile-setup = Виберіть наявні файли вибраної моделі мовлення та Silero VAD. Перед розпізнаванням файли перевіряються; автоматичного завантаження чи переходу на іншу модель немає.
cap-generate-profile-small-download = Це необов’язкове завантаження містить лише Small Q8 і Silero VAD. Щоб скористатися ним, виберіть Small Q8.
cap-generate-profile-mismatch = Вибрані файли не відповідають цьому профілю моделі мовлення та підтримуваній моделі Silero VAD.
cap-generate-turbo-request-limit = Для Large v3 Turbo Q8 і все джерело, і вибрана ділянка джерела мають тривати не більше 10 хвилин.
cap-generate-recognizing-part = Розпізнавання мовлення, частина { $part } з { $total }…
cap-generate-profile-limit-long = Виберіть один розблокований кліп із моно- або стереозвуком. Large v3 Turbo Q8 приймає джерела тривалістю до двох годин і розпізнає все, що довше за 10 хвилин, частинами.
cap-generate-long-limit = Повністю декодоване джерело довше за дві години.

# Stored source transcripts (Stage A).
transcript-title = Транскрипти джерел
transcript-open = Відкрити транскрипти джерел
transcript-save = Зберегти перевірений транскрипт джерела
transcript-save-all = Зберігає всі перевірені рядки, зокрема виключені із субтитрів. Збереження завершує роботу із цією чернеткою; застосування субтитрів — окремий вибір.
transcript-replace-title = Замінити наявний транскрипт джерела?
transcript-replace-note = Замінює весь запис цього джерела й аудіопотоку. Коротший аналіз також замінює попереднє охоплення. Наявні субтитри й аудіо залишаються без змін.
transcript-replace-confirm = Підтвердити заміну транскрипту
transcript-search = Пошук у тексті транскрипту
transcript-empty = У цьому проєкті немає збережених транскриптів джерел.
transcript-source = { $media } · аудіопотік { $stream }
transcript-coverage = Проаналізований діапазон: { $start } – { $end }
transcript-incoming-coverage = Новий діапазон аналізу: { $start } – { $end }
transcript-gaps = Часи сегментів не є межами слів. Непроаналізовані проміжки залишаються невідомими.
transcript-provenance = Походження аналізу
transcript-verify = Перевірити вихідне джерело
transcript-cancel-verify = Скасувати перевірку джерела
transcript-verifying = Перевірка джерела…
transcript-verified = Вихідне джерело перевірено
transcript-unverified = Джерело не перевірене · лише читання
transcript-unavailable = Джерело відсутнє, змінене або не пройшло перевірку. Збережений текст не змінено.
transcript-seek = Перейти до сегмента вибраного кліпу
transcript-correct = Застосувати перевірений текст
transcript-reviewed = Перевірений текст
transcript-original = Початковий розпізнаний текст
transcript-refused = Зміну транскрипту відхилено. Перевірте джерело, обмеження тексту й поточне виділення.
transcript-readonly = Збережений текст доступний без моделей. Для переходу чи виправлення перевірте джерело й виберіть один відповідний незаблокований кліп.
transcript-clock-exact = Час джерела: точні дані декодування
transcript-clock-quantized = Час джерела: узгоджені квантовані позначки
transcript-saved = Транскрипт джерела збережено

# Source-segment range preview and bounded audition
transcript-span-start = Задати початок діапазону
transcript-span-end = Задати кінець діапазону
transcript-span-preview = Переглянути діапазон
transcript-span-audition = Прослухати мікс таймлайна
transcript-span-stop = Зупинити прослуховування
transcript-span-clear = Скинути попередній перегляд
transcript-span-help = Виберіть початковий і кінцевий сегменти у збереженому порядку. Це часові межі сегментів, а не слів. Виберіть один перевірений кліп на основному таймлайні.
transcript-span-marked-start = Початок діапазону: { $time }
transcript-span-marked-end = Кінець діапазону: { $time }
transcript-span-source = Діапазон джерела: { $start }–{ $end }
transcript-span-timeline = Діапазон таймлайна: { $start }–{ $end }
transcript-span-gaps = Цей діапазон охоплює проміжки між сегментами. Їхній вміст невідомий.
transcript-span-clipped = Діапазон обмежено видимим інтервалом джерела вибраного кліпу.
transcript-span-incomplete = Задайте обидві межі по порядку в межах вибраного перевіреного кліпу.
transcript-span-audition-help = Прослуховування відтворює мікс основного таймлайна, включно з ефектами та іншими чутними доріжками. З кожного боку додається 250 мс контексту в межах вибраного кліпу; загальна тривалість із контекстом — не більше 10 секунд. Довші діапазони й надалі можна переглядати.
transcript-span-rendering = Підготовка міксу таймлайна…
transcript-span-playing = Відтворення міксу таймлайна
transcript-span-cancelling = Зупинення прослуховування; очікування завершення фонового завдання…
transcript-span-stopped = Прослуховування зупинено.
transcript-span-finished = Прослуховування завершено.
transcript-span-stale = Цей діапазон більше не актуальний. Перевірте вибране джерело та задайте діапазон знову.
transcript-span-failed = Прослуховування недоступне. Перевірте джерело та аудіовихід.

# Explicit project-local source transcript removal
transcript-remove = Видалити збережену транскрипцію
transcript-remove-confirm = Підтвердити видалення транскрипції
transcript-remove-cancel = Скасувати видалення транскрипції
transcript-remove-title = Видалити цю збережену транскрипцію джерела?
transcript-remove-note = З проєкту буде видалено лише цей збережений аналіз і його відредагований текст. Оригінальні файли, кліпи, субтитри та інші транскрипції залишаться без змін. Видалення можна скасувати.
transcript-remove-record = Збережений запис: { $id } · редакція { $revision }
transcript-remove-source = Джерело: { $media } · глобальний аудіопотік { $stream }

# Estimated original-word navigation.
cap-generate-profile-words = Turbo · приблизні позиції слів (20 с)
cap-generate-word-points-help = Оцінити позиції початкових слів у фрагменті джерела тривалістю до 20 секунд. Це точки навігації, а не закінчення слів чи межі розрізів.
cap-generate-word-request-limit = Приблизні позиції слів підтримуються для вибраного вихідного аудіо тривалістю не більш як 20 секунд.
transcript-word-positions = Початкові слова · приблизні позиції
transcript-word-warning = Ці приблизні моменти стосуються початкових слів. Виправлення перевіреного тексту не зсувають їх. Вони не визначають закінчення слів чи межі розрізів.
transcript-filler-word = { $word } · Можливе слово-паразит
transcript-filler-help = Підказки ґрунтуються на початковому транскрипті. Прослухайте звук і задайте обидва моменти у вікні «Перевірка вирізання за транскриптом».
transcript-word-seek-help = Клацніть для переходу до цієї приблизної позиції джерела. Shift+клацання виділяє початкові слова; обидві межі вирізання задаються вручну.
transcript-seek-word = Перейти до вибраної приблизної позиції слова
transcript-cut-title = Перевірка вирізання за транскриптом
transcript-cut-help = Установіть обидві межі вручну. Приблизні позиції слів не позначають їхніх закінчень. Прослухайте обидва варіанти, а потім підтвердьте інтервал перед застосуванням.
transcript-cut-start = Початок (мс)
transcript-cut-end = Кінець (мс)
transcript-cut-start-playhead = Початок за позицією відтворення
transcript-cut-end-playhead = Кінець за позицією відтворення
transcript-cut-unset = Не задано
transcript-cut-context = Контекст з кожного боку (мс)
transcript-cut-scope = Це вирізання вилучить інтервал з усієї основної шкали часу й посуне подальший вміст раніше. Воно може вплинути на інші кліпи, субтитри, маркери та рух камери. Вихідні файли й збережені транскрипти залишаться без змін.
transcript-cut-affected = Зачеплено кліпів: { $clips } · доріжок: { $tracks }
transcript-cut-confirm = Обидві межі й зачеплений вміст шкали часу перевірено мною.
transcript-cut-original = Прослухати оригінал
transcript-cut-after = Прослухати після вирізання
transcript-cut-apply = Застосувати перевірене вирізання
transcript-cut-close = Закрити перевірку
transcript-cut-source-refused = Перш ніж перевіряти вирізання, перевірте вибране джерело.
transcript-cut-ordinary-root = Виберіть один медіакліп на основній шкалі часу.
transcript-cut-bounds-refused = Установіть початок раніше кінця так, щоб обидві межі були і в межах вибраного кліпу, і в проаналізованій частині джерела.
transcript-cut-locked = Зачеплену доріжку або пов’язаний кліп заблоковано.
transcript-cut-window-limit = Вирізуваний інтервал разом із контекстом не має перевищувати 10 секунд.
transcript-cut-linked-refused = За такого вирізання неможливо зберегти пов’язані кліпи або їхні залишкові фрагменти.
transcript-cut-audio-failed = Не вдалося підготувати або відтворити прослуховування. Перевірте джерело й аудіовихід.
transcript-cut-stale = Ця перевірка вже не актуальна. Відкрийте її знову для вибраного кліпу з перевіреним джерелом.
transcript-word-selection-title = Вибір оригінальних слів
transcript-word-selection-first = Позначити поточне слово першим
transcript-word-selection-last = Позначити поточне слово останнім
transcript-word-selection-clear = Скасувати виділення слів
transcript-word-selection-first-label = Перше слово: { $word }
transcript-word-selection-last-label = Останнє слово: { $word }
transcript-word-selection-count = Вибрано оригінальних слів: { $count }
transcript-word-selection-incomplete = Позначте перше й останнє слово в оригінальному порядку.
transcript-word-selection-help = Тут вибирається оригінальний текст і виконується перехід до приблизних позицій слів. Обидві часові межі вирізання все одно потрібно задати явно.
transcript-cut-preview-range = Показати ручний діапазон вирізання
transcript-cut-clear-range = Прибрати попередній перегляд діапазону
transcript-cut-pictures = Переглянути кадри розрізу
transcript-cut-pictures-clear = Закрити порівняння кадрів
transcript-cut-picture-before = До розрізу
transcript-cut-picture-after = Після запланованого розрізу
transcript-cut-pictures-waiting = Очікування вихідних кадрів…
transcript-cut-pictures-retiring = Закриття відеодекодерів…
transcript-cut-pictures-unavailable = Порівняння кадрів недоступне. Перевірте вихідні файли та ефекти.
transcript-cut-pictures-audio-reactive = Це порівняння без звуку не підтримує композиції, що реагують на аудіо.
transcript-cut-pictures-time = Обидва кадри в позиції { $time } на часовій шкалі
transcript-cut-pictures-help = Порівняння оригіналу та запланованого результату без звуку точно на початку вручну заданого розрізу. Пропорції кадру проєкту збережено.

lottie-animated-paints-help = Зміна анімованого кольору замінює його для всього кліпу. Скидання відновлює початкову анімацію кольору.

cap-typewriter = Друкарська машинка
cap-typewriter-enable = Увімкнути друкарську машинку
cap-typewriter-clear = Прибрати друкарську машинку
cap-typewriter-help = Лише візуальна поява символів, без прив’язки до часу слів або мовлення. Субтитри Soft/ASS/SRT/VTT залишаються статичними.
cap-slide-in = Поява збоку
cap-slide-in-enable = Увімкнути появу субтитрів збоку
cap-slide-in-clear = Вимкнути появу субтитрів збоку
cap-motion = Поява
cap-motion-pop = Спливання
cap-motion-grow = Збільшення
cap-motion-bounce = Підстрибування
cap-motion-rise = Підйом
cap-motion-duration = Тривалість появи (с)
cap-motion-exit = Також під час зникнення
cap-motion-exit-no-room = Немає місця для зникнення: субтитр закінчується раніше, ніж завершується поява.
cap-motion-custom = Цей рух зберігає таймінг після розрізання, обрізання або зміни швидкості. Якщо змінити тривалість, поява почнеться заново з початку субтитру.

composition-silence-title = Тиша в міксі композиції
composition-silence-scope = Аналізує весь локальний мікс показаної композиції після мастера, від 0 до кінця вмісту. Пов’язані джерела з увімкненим звуком мають бути готові, включно з обрізаними джерелами груп. Під час тиші зображення може лишатися активним.
composition-silence-limits = Вміст і використані джерела ≤600с, ≤512 кліпів, ≤128 вхідних файлів із журналами курсора, ≤16 рівнів груп. Вирівнювання/нормалізація медіа й груп і звуки клацань враховуються. Журнали разом ≤8MiB, ≤65 536 натискань і ≤65 536 розгорнутих подій. Некоректні/відсутні налаштовані журнали та ліміти вимірювання/роботи спричиняють відмову.
composition-silence-minimum = Мікс: мінімальна тиша (мс)
composition-silence-padding = Мікс: збережені краї (мс)
composition-silence-threshold = Мікс: поріг (дБ)
composition-silence-analyze = Аналізувати мікс композиції
composition-silence-cancel = Скасувати аналіз міксу
composition-silence-close = Закрити перевірку міксу
composition-silence-pending = Аналіз усього локального міксу…
composition-silence-cancelled = Аналіз міксу скасовано.
composition-silence-refused = Перевірку джерела, DSP або області відхилено; ділянки тиші не приймаються.
composition-silence-stale = Ця перевірка композиції змінилася або недоступна. Проаналізуйте мікс знову.
composition-silence-retiring = Очікування фактичного завершення завдання міксу…
composition-silence-admission = Завершіть редагування, аналіз джерела та очікувані дублі. Потрібне підтримуване готове пов’язане аудіо з увімкненим звуком; помилки джерела/DSP не є тишею.
composition-silence-empty = У локальному міксі немає тихих ділянок, що відповідають налаштуванням.
composition-silence-previous = Попередня ділянка міксу
composition-silence-next = Наступна ділянка міксу
composition-silence-select = Перевірити мікс { $start }–{ $end }
composition-silence-start = Початок розрізу міксу (секунди)
composition-silence-end = Кінець розрізу міксу (секунди)
composition-silence-cut-scope = Один явний розріз зі зсувом вилучає локальний діапазон разом із зображеннями й субтитрами. Усі зайняті доріжки й батьківські групи мають бути розблоковані. Вихідні файли не змінюються.
composition-silence-apply = Застосувати один розріз композиції
composition-silence-locked = Перед застосуванням розблокуйте зайняті доріжки міксу та батьківські групи.

composition-silence-batch-title = Включені розрізи композиції
composition-silence-batch-include = Включити/оновити поточний розріз міксу
composition-silence-batch-remove = Прибрати поточний розріз міксу
composition-silence-batch-clear = Очистити включені розрізи міксу
composition-silence-batch-apply = Застосувати перевірені розрізи міксу
composition-silence-batch-count = Включено { $count } із 64 розрізів міксу
composition-silence-batch-row = Включений розріз міксу #{ $index }: { $start }–{ $end }
composition-silence-batch-empty = Явно включіть принаймні один поточний діапазон міксу.
composition-silence-batch-limit = Межа перевірки: до 64 розрізів та обмежений обсяг обробки метаданих. Включіть менше розрізів або зменште дані проєкту.
composition-silence-batch-overlap = Включені діапазони міксу перекриваються. Перевірте їхні межі.
composition-silence-batch-source = Метадані джерела змінилися; проаналізуйте мікс знову. Включені розрізи зберігаються до зміни або закриття перевірки.
composition-silence-batch-hint = Застосовуються лише явно включені поточні діапазони, в одній атомарній операції зі зсувом та одним скасуванням. Чернеткові позначки не редагують проєкт. Зображення й субтитри можуть видалитися; усі зайняті доріжки й групи мають бути розблоковані.

# Explicit visual Typewriter duration draft.
cap-typewriter-duration-edit = Задати тривалість появи…
cap-typewriter-duration = Тривалість появи (мс)
cap-typewriter-duration-apply = Застосувати час появи
cap-typewriter-duration-cancel = Скасувати налаштування
cap-typewriter-duration-custom = Цю появу змінено або обрізано. Застосування замінить її новою лінійною появою.
cap-typewriter-duration-help = Нуль одразу показує весь текст. Тривалість появи не може перевищувати тривалість субтитру.

transcript-draft-switch-title = Незастосоване виправлення транскрипту
transcript-draft-switch-note = Цей виправлений текст ще не застосовано. Продовжте редагування або явно відкиньте цю локальну чернетку та змініть вибір. Збережений транскрипт не зміниться.
transcript-draft-switch-keep = Продовжити редагування
transcript-draft-switch-discard = Відкинути чернетку й перейти
transcript-draft-switch-stale = Запитаний перехід більше не актуальний. Жодну чернетку не було відкинуто.

transcript-previous-segment = Попередній сегмент
transcript-next-segment = Наступний сегмент
tutorial-duplicate-step = Дублювати крок

lottie-group-sample-unavailable = Перетворення групи Lottie неможливо відобразити в поточному вихідному кадрі.

svg-gradient-help = Змінюйте кожну точку градієнта в непрозорому RGB. Скидання відновлює лише цю точку; позиції точок, геометрія градієнта й непрозорість не змінюються.
svg-gradient-stop = { $paint }: точка { $number }

# Stored transcript caption append review; no source linkage.
transcript-caption-prepare = Переглянути як субтитри…
transcript-caption-append-title = Додати перевірені субтитри
transcript-caption-append-help = Перевірте вибраний сегмент або явно позначений неперервний діапазон до 64 сегментів. Час джерела обмежується обрізкою кліпу та переноситься на локальну шкалу часу. Включені рядки стануть незалежними ручними субтитрами; наявні збережуться.
transcript-caption-append-apply = Додати включені субтитри
transcript-caption-append-close = Закрити перевірку субтитрів
transcript-caption-append-count = Включено { $included } із { $total }
transcript-caption-append-include = Включити субтитр { $number }
transcript-caption-append-text = Текст субтитра { $number }
transcript-caption-append-time = Субтитр { $number }: { $start }–{ $end }
transcript-caption-append-clipped = Цей інтервал джерела обмежено обрізкою кліпу.
transcript-caption-append-preview = Попередній перегляд субтитра { $number }
transcript-caption-append-stop-preview = Зупинити перегляд субтитрів
transcript-caption-append-preview-help = Беззвучний перегляд показує композицію з включеними чернетковими субтитрами в цьому рядку. Проєкт не редагується.
transcript-caption-append-empty = Включіть принаймні один перевірений рядок.
transcript-caption-append-stale = Джерело або редактор змінилися. Перевірте джерело та підготуйте перегляд знову.
transcript-caption-append-limit = Вибір перевищує підтримувані межі перевірки (до 64 послідовних сегментів).
transcript-caption-append-invalid-text = Включені рядки мають містити непорожній буквальний текст у межах підтримуваного обмеження.
transcript-caption-append-invalid-range = Деякий вибраний час джерела неможливо безпечно додати до цього кліпу.
transcript-caption-append-preview-unavailable = Перегляд субтитрів недоступний.
transcript-captions-preview-image = Беззвучний перегляд композиції з чернетковими субтитрами
transcript-captions-preview-waiting = Підготовка беззвучного перегляду субтитрів…
transcript-captions-preview-unavailable = Перегляд субтитрів недоступний.

# Owning-composition camera motion blur.
fx-motion-include-camera = Ураховувати камеру композиції
fx-motion-camera-scope = Ураховує рух камери композиції, що містить кліп. Переходи зображення/3D із рухомою камерою можуть забороняти перегляд або експорт; рух у відео та камери батьківських композицій не змінюються.
fx-motion-camera-unavailable = Розмиття з камерою композиції не може відтворити цей кадр. Вимкніть опцію камери або змініть камеру чи перетворення кліпу.
fx-motion-camera-transition-unavailable = Цей перехід зображення/3D із рухомою камерою не можна відтворити з розмиттям камери композиції. Вимкніть опцію камери або змініть перехід.
fx-motion-exclude-camera = Не враховувати камеру композиції

fx-motion-camera-blur-note = Переходи з розмиттям підтримують розмиття камери, лише якщо положення, масштаб і поворот кліпу в усіх вибірках залишаються сталими.
fx-motion-include-content = Враховувати анімований вміст
fx-motion-exclude-content = Не враховувати анімований вміст
fx-motion-content-scope = Заново відтворює весь кліп у кожній вибірці експозиції: непрозорість, обрізання, кутові точки, прості переходи, курсор, анімацію тексту й Lottie, а також рух усередині груп. Кадри відео залишаються зображенням під курсором відтворення, тож рух усередині відео не змінюється. Відтворення може тривати до дев’яти разів довше.

# Explicit offline HTML automation grant.
automation-grant-html = Вибрати місце для HTML…
automation-html-profile = Експорт HTML: увесь кореневий проєкт, поточні полотно й частота кадрів, H.264/AAC, автономний ZIP зі змістом, запитаннями/активними зонами та субтитрами, які можна вимкнути.

# Explicit existing SCORM 1.2 Preview automation grant.
automation-grant-scorm-preview = Вибрати місце для SCORM Preview…
automation-scorm-preview-profile = SCORM 1.2 Preview: увесь кореневий проєкт, поточні полотно й частота кадрів, H.264/AAC і субтитри, які можна вимкнути. Контрольні XML-файли та перевірка в реальній LMS ще не завершені.

# Explicit consent before leaving a source transcript correction.
transcript-leave-title = Незастосоване виправлення транскрипту
transcript-leave-body = Продовжте редагувати це виправлення або відхиліть його перед виходом із поточного проєкту.
transcript-leave-discard = Відхилити виправлення й продовжити

# Explicitly reset only the owned unapplied transcript text.
transcript-discard-correction = Відкинути незастосований текст
transcript-discard-body = Відкинути це локальне виправлення й повернутися до збереженого перевіреного тексту?

automation-grant-frame-png = Вибрати місце для кадру PNG…
automation-frame-png-profile = Кадр PNG: коренева композиція в поточній призупиненій позиції кореневої шкали часу з поточним розміром полотна.


# Explicit one-file LUT approval and owned asynchronous preparation.
automation-choose-lut = Вибрати LUT…
automation-lut-input = Дозволена LUT кліпу
automation-lut-help = Перевірте цей локальний файл .cube (до 16 МіБ). Підтвердження запускає підготовку; одноразовий дозвіл з’явиться після перевірки. Скасування або закриття панелі відкликає невикористані дозволи.
automation-lut-preparing = Підготовка дозволеної LUT… Можна скасувати.
automation-lut-ready = LUT готова. Одноразовий дозвіл: { $grant }
automation-lut-failed = Не вдалося підготувати LUT. Виберіть знову або скасуйте.
automation-approve-lut = Дозволити LUT
automation-cancel-lut = Скасувати дозвіл LUT


# Explicit package metadata review before an opaque human-review grant.
automation-choose-color-effect = Вибрати пакет кольору…
automation-color-effect-input = Перевірка власного пакета кольору
automation-color-effect-help = Вибір читає лише цей локальний файл .ctfx (до 16 КіБ). Перевірте назву, автора й ліцензію та дозвольте одноразове відкриття ручної перевірки. Метадані не підтверджують права публікації. Локальні попередній перегляд і застосування залишаються обов’язковими.
automation-color-effect-preparing = Підготовка метаданих… Можна скасувати.
automation-color-effect-ready = Пакет готовий. Одноразовий дозвіл перевірки: { $grant }
automation-color-effect-failed = Не вдалося підготувати пакет. Виберіть знову або скасуйте.
automation-approve-color-effect = Дозволити перевірку пакета
automation-cancel-color-effect = Скасувати дозвіл пакета


automation-grant-audio-wav = Вибрати місце для WAV-аудіо…
automation-audio-wav-profile = WAV-аудіо: вся коренева шкала часу з оригінальних медіа; PCM16, 48 кГц, стерео. Розмір RIFF менше 4 ГіБ, з резервом 1 МіБ для заголовків і метаданих.


# Explicit host-approved fixed FLAC export destination.
automation-grant-audio-flac = Схвалити новий файл FLAC…
automation-audio-flac-profile = Уся коренева шкала часу · FLAC · стерео 48 кГц · перевірена 36-бітна межа кількості відліків


# Fixed host-approved animated GIF export
automation-grant-animated-gif = Вибрати місце для анімованого GIF…
automation-animated-gif-profile = GIF: увесь кореневий проєкт, поточне полотно/FPS (GIF не більше 25 fps), вбудовані субтитри, без звуку/розділів. Заплановані вхідні кадри RGBA понад 256 MiB відхиляються; це не межа загальної пам’яті.


automation-grant-audio-m4a = Вибрати місце для аудіо M4A…
automation-audio-m4a-profile = Аудіо M4A: уся коренева шкала часу з оригінальних медіа; AAC, 256 кбіт/с, 48 кГц, стерео. Із втратами; застосовуються затримка й доповнення кодека. Фіксовані обмеження тривалості.
automation-grant-audio-mp3 = Вибрати місце для аудіо MP3…
automation-audio-mp3-profile = Аудіо MP3: уся коренева шкала часу з оригінальних медіа; 256 кбіт/с, 48 кГц, стерео. Із втратами; застосовуються затримка й доповнення кодека. Фіксовані обмеження тривалості та метаданих.


# Fixed host-approved software WebM export
automation-grant-software-webm = Вибрати місце для програмного WebM…
automation-software-webm-profile = Програмний WebM: увесь кореневий проєкт, поточне полотно/FPS, VP9 + Opus, вбудовані субтитри; без розділів. Звичайний профіль із втратами.


# Explicit host-approved ordinary software MKV export.
automation-grant-software-mkv = Схвалити новий файл MKV…
automation-software-mkv-profile = Уся коренева шкала часу · програмні H.264/AAC · поточне полотно/FPS · розділи за маркерами

# Fixed host-approved HEVC, AV1 and ProRes export presets.
automation-grant-fixed-video = Вибрати місце для відео в іншому форматі…
automation-fixed-video-profile = Програмний експорт відео: увесь кореневий проєкт, поточне полотно та частота кадрів, { $format }.

# Import of a Scene Package project as a new project folder (behind a development switch).
project-import-title = Імпортувати Scene Package як проєкт…
project-import-filter = Scene Package
project-import-note = Створює нову теку проєкту зі Scene Package. Медіафайли перевіряє та копіює окремий ізольований процес. Відкритий документ не змінюється, доки новий проєкт не буде готовий.
project-import-destination = Вибрати теку призначення…
project-import-name = Назва теки проєкту
project-import-folder = Проєкт буде створено в: { $folder }
project-import-start = Імпортувати
project-import-open = Відкрити проєкт
project-import-idle = Виберіть пакет.
project-import-reading = Перевірка метаданих, архіву та хешів файлів…
project-import-ready = Прочитайте звіт, виберіть місце для теки проєкту, а потім імпортуйте.
project-import-refused = Пакет не імпортовано.
project-import-failed = Нічого не імпортовано і нічого не створено.
project-import-done = Теку проєкту створено: { $folder }
project-import-stage-staging = Розпакування пакета…
project-import-stage-media = Перевірка медіафайлів і запис робочих копій…
project-import-stage-copies = Перевірка робочих копій…
project-import-stage-project = Побудова проєкту…
project-import-stage-publishing = Публікація теки проєкту…
project-import-accepted = Прийнято профілем для готових відео.
project-import-line-approximation = Наближено: { $subject }
project-import-line-discarded = Не імпортовано: { $subject }
project-import-line-ignored = Дані розширення пропущено: { $subject }
project-import-line-synthetic = Синтетичний медіафайл: { $subject }
project-import-line-unreviewed = Не перевірено: { $subject }
project-import-note-sound-fades = Згасання звуку збережено як прямі ключові кадри гучності.
project-import-note-muted-items = Вимкнені елементи — це кліпи з нульовою гучністю; їхнє підсилення та згасання не зберігаються.
project-import-note-caption-language = Мова субтитрів не зберігається.
project-import-note-caption-placement = Субтитри, які пакет розміщує нижче, ніж редактор може розташувати текст, стоять біля нижнього краю кадру.
project-import-media-report = Перевірка медіафайлів
project-import-left-behind = Не вдалося вилучити: { $path }
project-import-issue-json = Маніфест не є коректним строгим JSON.
project-import-issue-sch-001 = Значення в маніфесті не відповідає формату.
project-import-issue-sch-002 = Маніфест містить елемент, невідомий цій версії формату.
project-import-issue-sch-003 = Це не маніфест Scene Package.
project-import-issue-ver-001 = Ця основна версія формату не підтримується.
project-import-issue-ver-002 = Пакет має новішу додаткову версію. Те, що цьому редактору невідоме, ігнорується.
project-import-issue-sem = Маніфест порушує правило формату.
project-import-issue-sem-note = Правила формату містять зауваження щодо цього.
project-import-issue-sem-016 = Субтитри без часових позначок слів залишаються нерухомими.
project-import-issue-sem-020 = Медіафайл заявлено як створений ШІ.
project-import-issue-sem-022 = Функцію оголошено, але не використано, або використано, але не оголошено.
project-import-issue-sem-033 = Медіафайл ніде в пакеті не використовується.
project-import-issue-rdr-001 = Пакет вимагає функцію, яку цей імпорт не підтримує.
project-import-issue-rdr-002 = Необов’язкову функцію відтворено наближено.
project-import-issue-rdr-003 = Необов’язкова функція невідома. Те, що її використовує, повертається до типового значення.
project-import-issue-prf-001 = Цей імпорт приймає лише Scene Package виду «project». Пакет іншого виду далі не перевіряється.
project-import-issue-prf-002 = Імпорт не може відтворити це точно, тому пакет не імпортується.
project-import-issue-prf-011-font = Редактор замінює шрифт із пакета стандартним шрифтом.
project-import-issue-prf-011-words = Текст і час показу субтитрів імпортуються. Час окремих слів пропускається.
project-import-issue-prf-011-scenes = Групування за сценами пропускається. Кліпи залишаються на часовій шкалі.
project-import-issue-prf-011-shots = Групування за планами пропускається. Кліпи залишаються на часовій шкалі.
project-import-issue-prf-011-tail = Часова шкала закінчується останнім елементом. Порожній інтервал у кінці пропускається.
project-import-issue-zip = Архів пошкоджено або він не відповідає правилам формату.
project-import-issue-zip-07 = Файли в архіві не збігаються зі списком файлів у маніфесті.
project-import-issue-med = Медіафайл не відповідає заявленому в маніфесті або дозволеному форматом.
project-import-issue-med-004 = Тривалість медіафайлу відрізняється від заявленої в маніфесті.
project-import-issue-med-008 = У кліпі не вказано, які кольори він використовує. Приймається BT.709.
project-import-issue-med-013 = Виміряна частота кадрів відрізняється від заявленої.
project-import-issue-sbx-001 = Ізольовану перевірку медіафайлів не вдалося виконати безпечно.
project-import-issue-sbx-002 = Перевірка медіафайлів перевищила ліміт пам’яті.
project-import-issue-sbx-003 = Перевірка медіафайлів перевищила ліміт часу.
project-import-issue-sbx-004 = Перевірка медіафайлів завершилася без результату.
project-import-issue-sbx-005 = Робоча копія не відповідає запитаному.
project-import-issue-sbx-006 = Недостатньо місця на диску для робочих копій: потрібно { $first }, вільно { $second }.
project-import-issue-sbx-007 = Перевірка медіафайлів записала більше даних, ніж дозволяють заявлені медіафайли.
project-import-issue-io-read = Пакет не вдалося прочитати, або він змінився під час читання.
project-import-issue-io-010 = Не вдалося скопіювати файл пакета до робочої теки.
project-import-issue-io-011 = Місце призначення не можна використати: воно вже існує або не є назвою теки.
project-import-issue-io-012 = Не вдалося створити теку проєкту.
project-import-issue-limit = Пакет перевищує обмеження цього імпорту.
project-import-issue-cancelled = Скасовано.

# Windows application updates
action-check-for-updates = Перевірити оновлення
prefs-auto-check-updates = Автоматично перевіряти оновлення під час запуску
updates-checking = Перевірка оновлень…
updates-available = Доступна версія { $version }.
updates-open-release = Відкрити сторінку завантаження
updates-current = У вас найновіша версія.
updates-unconfigured = Для цієї збірки не налаштовано джерело оновлень.
updates-failed = Не вдалося перевірити оновлення. Спробуйте ще раз пізніше.
updates-available-notice = Доступна версія { $version }. Відкрийте Довідка → Перевірити оновлення.
