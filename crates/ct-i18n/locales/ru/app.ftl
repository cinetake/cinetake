## General application strings (Russian)

## Menus

# Cursor replacement and recorded path editing.
cursor-image = Изображение курсора
cursor-image-original = Записанная форма
cursor-image-arrow = Геометрическая стрелка
cursor-image-ring = Кольцевой указатель
cursor-image-crosshair = Перекрестие
cursor-image-custom = Своё изображение
cursor-image-choose = Выбрать изображение курсора…
cursor-image-files = Изображения курсора
cursor-hotspot-x = Точка указания X
cursor-hotspot-y = Точка указания Y
cursor-image-fallback = Изображение курсора недоступно. Используется записанная форма.
cursor-edit-path = Изменить путь курсора
cursor-edit-done = Завершить правку пути
cursor-edit-hint = Выберите или перетащите точку. Время относится к исходной записи. Выберите две точки для выпрямления участка.
cursor-edit-unavailable = Для этого клипа нет доступных данных о движении курсора.
cursor-edit-limit = Правка выходит за допустимые пределы координат, времени или числа точек.
cursor-point-row = Точка в { $time } с
cursor-point-handle = Точка курсора в { $time } с
cursor-point-x = Точка курсора X
cursor-point-y = Точка курсора Y
cursor-delete-point = Удалить точку курсора
cursor-segment-start = Начать участок здесь
cursor-straighten = Выпрямить до выбранной точки
cursor-reset-path = Сбросить путь курсора

# Media replacement and missing-file relinking.
replace-title = Заменить медиа…
replace-media-files = Медиафайлы
replace-missing = Отсутствует: { $name }
replace-relink = Найти файл…
replace-explanation = Во всех местах использования сохранятся монтаж, эффекты и время. Слишком короткие файлы или файлы без нужных потоков не принимаются.
replace-probing = Анализ замены…
replace-cursor-title = Запись курсора — выберите явно:
replace-cursor-keep = Сохранить текущие данные курсора
replace-cursor-remove = Удалить данные курсора
replace-cursor-adjacent = Использовать данные курсора рядом с новым файлом
replace-apply = Применить замену
replace-probe-error = Не удалось прочитать замену. Выберите поддерживаемый медиафайл.
replace-stale = Медиа изменилось во время подготовки замены. Начните заново.
replace-incompatible = Выберите тот же тип медиа: видео, аудио или изображение.
replace-stream-missing = В новом файле нет видео- или аудиопотока, используемого в монтаже.
replace-too-short = Новый файл слишком короткий для существующего монтажа, стоп-кадров или масок.
replace-complete = Медиа заменено. Все правки сохранены.

menu-file = Файл

## Captions export and matte sources
preset-mkv-h264 = MKV (H.264)
export-captions = Субтитры
export-captions-mode = Способ экспорта субтитров
export-captions-off = Не экспортировать субтитры
export-captions-burn = Впечатать в изображение
export-captions-soft = Мягкие субтитры (MP4-текст / MKV-SRT)
export-captions-ass = Мягкие субтитры (MKV-ASS)
matte-title = Маска из дорожки / медиа
matte-source = Источник маски
matte-mode = Режим маски
matte-none = Без маски
matte-track = Дорожка
matte-media = Медиа
matte-missing = Источник маски отсутствует
matte-alpha = Альфа
matte-alpha-inverted = Инвертированная альфа
matte-luma = Яркость
matte-luma-inverted = Инвертированная яркость
matte-hint = Дорожки работают и в скрытом состоянии. Медиа использует исходное время клипа. Циклы и отсутствующие источники прозрачны.
menu-edit = Правка
menu-view = Вид
menu-clip = Клип
menu-export = Экспорт
menu-help = Справка
menu-language = Язык
menu-recent-projects = Недавние проекты
menu-no-recent = Нет недавних проектов
language-system = Как в системе ({ $language })

## Actions (menus, command palette, shortcuts)

action-new-project = Новый проект
action-open-project = Открыть проект…
action-save-project = Сохранить проект
action-save-project-as = Сохранить проект как…
action-import-media = Импортировать медиа…
action-export = Экспорт…
action-record = Запись
action-undo = Отменить
action-redo = Повторить
action-cut = Вырезать
action-copy = Копировать
action-paste = Вставить
action-delete = Удалить
action-ripple-delete = Удалить со сдвигом
action-split = Разрезать по указателю
action-select-all = Выделить всё
action-command-palette = Палитра команд…
action-preferences = Настройки…
action-toggle-properties = Панель свойств
action-toggle-tools = Панель инструментов
action-toggle-theme = Переключить светлую/тёмную тему
action-timeline-zoom-in = Увеличить шкалу времени
action-timeline-zoom-out = Уменьшить шкалу времени
action-timeline-zoom-fit = Вписать шкалу времени
action-play-pause = Воспроизведение / пауза
action-about = О программе { $app }
action-quit = Выход
action-add-marker = Добавить маркер
action-add-track = Добавить дорожку
action-goto-start = В начало
action-goto-end = В конец
action-prev-frame = Предыдущий кадр
action-next-frame = Следующий кадр
# Transport navigation, range marks, gaps and chapter lists
action-prev-edit-point = Предыдущая точка монтажа
action-next-edit-point = Следующая точка монтажа
action-prev-marker = Предыдущий маркер
action-next-marker = Следующий маркер
action-goto-time = Перейти ко времени…
action-mark-in = Отметить начало
action-mark-out = Отметить конец
action-loop-playback = Повтор воспроизведения
action-nudge-left = Сдвинуть клипы влево
action-nudge-right = Сдвинуть клипы вправо
goto-time-title = Перейти ко времени
goto-time-hint = Введите время, например 1:23;15 (кадры), 1:23.500 или 83 (секунды).
goto-time-invalid = Это неверное время.
goto-time-go = Перейти
timeline-close-gap = Убрать промежуток
marker-copy-chapters = Копировать список глав
marker-copy-chapters-hint = Копирует по строке на каждую главу экспорта, например «0:00 Вступление», для описания видео.
marker-chapters-copied = Список глав скопирован.
marker-chapters-short = Список глав скопирован. Многие видеоплатформы показывают главы, только если их не меньше трёх и каждая длится не менее 10 секунд.
marker-chapters-intro = Вступление
action-shortcuts = Сочетания клавиш

## Left tool tabs

tool-media = Медиа
tool-library = Библиотека
tool-annotations = Аннотации
tool-transitions = Переходы
tool-behaviors = Поведение
tool-animations = Анимации
tool-cursor = Эффекты курсора
tool-narration = Озвучивание
tool-audio-fx = Аудиоэффекты
tool-visual-fx = Визуальные эффекты
tool-captions = Субтитры

## Panels

panel-properties = Свойства
panel-properties-empty = Выберите элемент на холсте или на шкале времени, чтобы изменить его свойства.
panel-coming-soon = Этот инструмент появится в следующей версии.
panel-media-empty = Медиафайлов пока нет. Импортируйте файлы, перетащите их сюда или начните запись.
media-items-count = { $count ->
    [one] { $count } элемент
    [few] { $count } элемента
    [many] { $count } элементов
   *[other] { $count } элемента
}

## Media bin

media-drop-hint = Перетащите файлы сюда, чтобы импортировать их
media-preview = Предпросмотр
media-remove = Удалить из медиатеки
media-close-preview = Закрыть предпросмотр
media-analyzing = Анализ…
media-failed = Этот файл невозможно импортировать
media-copy-refused = Этот файл не является рабочей копией, созданной при импорте, поэтому он не открывается. Рабочая копия содержит только изображение FFV1 или звук PCM (32 бита, с плавающей запятой) в контейнере Matroska.
media-provenance-badge = ИИ
media-provenance-synthetic = Создано ИИ: { $reasons }
media-provenance-declared = Заявлено как не созданное ИИ
media-provenance-unknown = Происхождение не указано
media-provenance-by-generator = Указано программой { $name }
media-provenance-by-user = Указано: { $name }
media-provenance-segments = Указание относится к фрагментам файла (количество: { $count }).
media-path-unstorable = Имя файла или папки содержит символы, которые проект не может сохранить. Переименуйте его и повторите попытку.
dialog-filter-media = Медиафайлы
dialog-filter-all = Все файлы
canvas-preview-title = Предпросмотр: { $name }

## Toolbar

toolbar-record = Запись
toolbar-export = Экспорт
toolbar-untitled = Проект без названия
toolbar-unsaved = Несохранённые изменения

## Canvas

canvas-zoom-fit = Вписать
canvas-empty-hint = Перетащите медиа на шкалу времени, чтобы начать монтаж.
canvas-mode-select = Выбор
canvas-mode-pan = Перемещение
canvas-mode-crop = Обрезка
canvas-zoom = Масштаб

## Timeline

timeline-track = Дорожка { $index }
timeline-empty-hint = Перетащите медиа сюда, чтобы начать монтаж.
timeline-lock-track = Заблокировать дорожку
timeline-hide-track = Скрыть дорожку
timeline-mute-track = Отключить звук дорожки
timeline-magnetic = Магнитная дорожка
timeline-snapping = Привязка
timeline-zoom = Масштаб шкалы времени
timeline-range-start = Начало диапазона
timeline-range-end = Конец диапазона

## Command palette

palette-placeholder = Введите команду…
palette-no-results = Подходящих команд нет

## Preferences

prefs-title = Настройки
prefs-cache-namespace-invalid = Подпапка кэша должна быть доступной для записи папкой, а не файлом или ссылкой: { $path }
prefs-region-outside = Сохранённая область выходит за границы этого экрана. Выберите подходящий размер или измените область перед записью.
prefs-general = Общие
prefs-language = Язык
prefs-theme = Тема
theme-dark = Тёмная
theme-light = Светлая
theme-system = Как в системе
prefs-close = Закрыть

# Paths, recording defaults and performance preferences
prefs-recording = Параметры записи
prefs-performance = Производительность
prefs-apply = Применить
prefs-saving = Проверка папок и сохранение…
prefs-invalid = Параметры записи или размер кэша выходят за допустимые пределы.
prefs-worker-error = Сохранение настроек не было завершено.
prefs-save-error = Настройки не применены: { $error }
settings-unreadable = Не удалось прочитать сохранённые настройки, поэтому используются значения по умолчанию. Прежний файл сохранён как { $path }.
prefs-absolute-folder = Выберите абсолютный путь к папке: { $path }
prefs-recordings-folder = Папка записей
prefs-cache-folder = Папка медиакэша
prefs-browse = Обзор…
prefs-browse-folder = Выбрать: { $folder }
prefs-folder-default = Оставьте поле пустым, чтобы использовать стандартную папку.
prefs-preview-quality = Разрешение предпросмотра
prefs-quality-full = Полное
prefs-quality-half = Половина
prefs-quality-quarter = Четверть
prefs-preview-help = Изменяет отрисовку и декодирование предпросмотра. Разрешение экспорта сохраняется.
prefs-filmstrips = Показывать кадры на временной шкале
prefs-cache-limit = Размер дискового кэша (МиБ)
prefs-cache-help = Хранит миниатюры и волновые формы. Ноль отключает дисковый кэш; существующие файлы сохраняются до повторного включения.
prefs-auto-proxies = Создавать прокси для предпросмотра тяжёлых видео после импорта
prefs-auto-proxies-help = Для вновь импортированных видео больше Full HD, с частотой выше 60 кадр/с при Full HD или в HEVC, AV1 или ProRes в фоне создаётся прокси 720p для предпросмотра. Нужен дисковый кэш. Записи не преобразуются автоматически; при экспорте всегда используются оригиналы.
prefs-recording-help = Для новых записей. Перед началом эти параметры можно изменить в окне записи.
prefs-source = Источник записи по умолчанию
prefs-monitor = Экран по умолчанию
prefs-window-fresh = Для записи окна всегда необходимо выбрать текущее окно.
prefs-region-x = Левая граница области
prefs-region-y = Верхняя граница области
prefs-region-width = Ширина области
prefs-region-height = Высота области
prefs-microphone-device = Микрофон по умолчанию
prefs-camera-device = Камера по умолчанию
prefs-custom-size = Свой размер
prefs-camera-width = Ширина кадра камеры
prefs-camera-height = Высота кадра камеры
prefs-device-missing = Недоступно: { $device }
prefs-device-unavailable = Сохранённое устройство недоступно: { $device }. Выберите устройство перед использованием этого источника.


## About

about-title = О программе { $app }
about-version = Версия { $version }
about-license = Свободное ПО под лицензией GNU General Public License v3.0 или более поздней.
about-ffmpeg = Использует библиотеки проекта FFmpeg (ffmpeg.org) под лицензией GNU GPL v3.
about-disclaimer = { $app } — независимый проект с открытым исходным кодом. Он не связан с производителями коммерческих программ для записи экрана и не одобрен ими.
about-notice = Лицензии сторонних компонентов перечислены в файле NOTICE.
about-companion = Приложение-компаньон: { $name } — ИИ-видеостудия, пакеты сцен которой импортирует { $app }.

## Dialogs and status

dialog-ok = ОК
dialog-cancel = Отмена
dialog-yes = Да
dialog-no = Нет
status-ready = Готово

## Projects and editing

dialog-unsaved-title = Несохранённые изменения
dialog-unsaved-body = Сохранить изменения в «{ $name }»?
dialog-save = Сохранить
dialog-dont-save = Не сохранять
close-stopping-work = Перед закрытием выполняется остановка текущего экспорта или распознавания речи… Закройте окно ещё раз, чтобы выйти сразу; незавершённые файлы могут остаться.
dialog-filter-project = Проект { $app }
error-open-project = Не удалось открыть проект: { $error }
error-save-project = Не удалось сохранить проект: { $error }
error-autosave = Автосохранение не удалось: при сбое несохранённые изменения могут быть потеряны. Сохраните проект, чтобы их сохранить. ({ $error })
recover-title = Восстановление несохранённой работы
recover-body = { $app } обнаружил несохранённую работу из предыдущего сеанса.
recover-open = Восстановить
recover-discard = Отбросить
edit-error-overlap = В этом месте недостаточно места.
edit-error-locked = Дорожка заблокирована.
edit-error-source = Медиафайл недостаточно длинный.
edit-error-generic = Это изменение невозможно.
edit-error-clipboard-media = Клип ссылается на отсутствующий или неоднозначный элемент медиатеки.
edit-error-clipboard-matte = Скопируйте дорожку маски вместе с клипом или вставьте его на исходную монтажную шкалу.
media-in-use = Этот медиафайл используется на шкале времени.
media-missing = { $count ->
    [one] Отсутствует { $count } медиафайл.
    [few] Отсутствуют { $count } медиафайла.
    [many] Отсутствуют { $count } медиафайлов.
   *[other] Отсутствуют { $count } медиафайла.
}
cursor-data-missing = { $count ->
    [one] Отсутствует { $count } файл данных курсора: указатель мыши не отображается.
    [few] Отсутствуют { $count } файла данных курсора: указатель мыши не отображается.
    [many] Отсутствуют { $count } файлов данных курсора: указатель мыши не отображается.
   *[other] Отсутствуют { $count } файла данных курсора: указатель мыши не отображается.
}
media-add-to-timeline = Добавить на шкалу времени по указателю
timeline-insert-track-above = Вставить дорожку выше
timeline-insert-track-below = Вставить дорожку ниже
timeline-remove-track = Удалить дорожку
clip-detach-audio = Разделить видео и звук
marker-remove = Удалить маркер
prop-clip = Клип
prop-name = Имя
prop-source = Источник
prop-start = Начало
prop-duration = Длительность
prop-media-in = Начальная точка в медиа
prop-track = Дорожка
prop-selected-clips = { $count ->
    [one] Выбран { $count } клип
    [few] Выбрано { $count } клипа
    [many] Выбрано { $count } клипов
   *[other] Выбрано { $count } клипа
}

## Clip properties and canvas

prop-transform = Трансформация
prop-scale = Масштаб
prop-rotation = Поворот
prop-opacity = Непрозрачность
prop-crop = Обрезка
prop-crop-left = Слева
prop-crop-top = Сверху
prop-crop-right = Справа
prop-crop-bottom = Снизу
prop-audio = Звук
prop-volume = Громкость
prop-keyframe-add = Добавить ключевой кадр по указателю
prop-keyframe-remove = Удалить ключевой кадр по указателю
prop-reset = Сбросить свойства
canvas-no-gpu = Предпросмотр на GPU недоступен

## Export

action-export-frame = Экспортировать кадр как изображение…
export-title = Экспорт
export-format = Формат
export-file = Файл
export-browse = Обзор…
export-size = Размер
export-size-project = Размер проекта
export-fps = Частота кадров
export-fps-project = Как в проекте
export-quality = Качество
quality-best = Наилучшее
quality-high = Высокое
quality-medium = Среднее
quality-small = Маленький файл
export-hardware = Аппаратное кодирование
export-hardware-none = Программное
export-range = Диапазон
export-range-all = Вся шкала времени
export-range-selection = Выделение
export-chapters = Маркеры как главы
export-start = Экспортировать
export-running = Идёт экспорт…
export-progress = Кадр { $done } из { $total } · осталось около { $remaining }
export-done = Экспорт завершён
export-open-folder = Показать в папке
export-failed = Ошибка экспорта
export-failed-detail = Ошибка экспорта: { $error }
export-frame-done = Кадр сохранён: { $path }
preset-mp4-h264 = MP4 – H.264 (максимальная совместимость)
preset-mp4-hevc = MP4 – H.265/HEVC (файлы меньше)
preset-mp4-av1 = MP4 – AV1 (самые маленькие файлы)
preset-webm = WebM – VP9 + Opus (веб)
preset-prores = MOV – ProRes 422 HQ (для монтажа)
preset-gif = Анимированный GIF
preset-m4a = Только звук – M4A (AAC)
preset-mp3 = Только звук – MP3
preset-wav = Только звук – WAV (без сжатия)

## Recorder

recorder-title = Новая запись
recorder-source = Записывать
source-display = Экран
source-window = Окно
source-region = Область
recorder-pick-window = Выберите окно…
recorder-source-title = Выберите источник записи
recorder-full-screen = Весь экран
recorder-on-desktop = Выбрать на рабочем столе
recorder-source-refresh = Обновить миниатюры
recorder-source-empty = Нет доступных источников. Откройте окно и обновите миниатюры.
recorder-window-hint = Щёлкните по окну или выберите его клавишей Tab и нажмите Enter · Esc для отмены
recorder-window-display = Не удаётся показать рабочий стол. Проверьте параметры экрана.
recorder-window-error = Не удалось выбрать окно: { $error }
recorder-pick-display = Выберите экран…
recorder-choose-device = Выберите устройство…
recorder-saved-device-unavailable = Сохранённое устройство недоступно
recorder-region-size = Размер
recorder-region-custom = Свой
recorder-audio = Звук
recorder-mic = Микрофон
recorder-default-device = Устройство по умолчанию
recorder-no-mic = Микрофон не найден
recorder-system-audio = Системный звук
recorder-options = Параметры
recorder-fps = Частота кадров
recorder-fps-output-help = Частота кадров на выходе. Экран может передавать меньше уникальных кадров.
recorder-fps-requested = Выход { $fps } кадр/с · запрошен интервал захвата
recorder-fps-output-only = Выход { $fps } кадр/с · системный интервал захвата
recorder-countdown = Обратный отсчёт (3 с)
recorder-remote-visible = Показывать панель записи при удалённом доступе
recorder-remote-visible-help = Обратный отсчёт и элементы управления остаются видимыми при трансляции экрана. Они также могут попасть в запись.
recorder-keystrokes = Записывать нажатия клавиш
recorder-keystrokes-privacy = Записывает нажатые клавиши (для подсказок о клавишах). Вводимые пароли тоже записываются.
recorder-hotkeys = F9 — пауза или продолжение, F10 — стоп. Панель записи не попадает в запись.
recorder-start = Начать запись
recorder-starting-in = Запись начнётся через { $seconds }…
recorder-pause = Пауза
recorder-resume = Продолжить
recorder-stop = Стоп
recorder-discard = Удалить запись
recorder-failed = Ошибка записи: { $error }
recorder-failed-partial = Запись остановлена: { $error }. Записанное до этого момента сохранено в { $path }.
recorder-discard-confirm = Удалить?
recorder-hotkey-unavailable = Горячая клавиша { $key } недоступна (вероятно, занята другим приложением).

## Annotations

annotations-callouts = Выноски
annotations-visualizers = Аудиовизуализации
annotation-audio-level-bars = Стереоиндикатор уровня
audio-waveform-source = Показывает оба аудиоканала композиции за выбранный интервал перед текущей позицией.
audio-waveform-window = Окно осциллограммы
audio-waveform-window-value = { $duration } мс
palette-waveform-window = Установить окно осциллограммы на { $duration } мс
annotation-audio-waveform = Стереоволна
audio-levels-source = Пиковые уровни стереоканалов отображаемой композиции (от −60 до 0 dBFS).
audio-levels-pending = Подготовка визуализации звука…
audio-levels-failed = Визуализация звука недоступна.
audio-source-unavailable = Источник звука недоступен.
audio-source-select = Источник аудио
audio-source-composition = Композиция
audio-source-unbound = Не назначен
audio-source-track-hint = Использует эффекты и громкость дорожки до финального ограничения уровня. Сгенерированные звуки щелчков не учитываются.
audio-source-export-unavailable = Для экспорта видео и изображений каждой аудиовизуализации нужен доступный и допустимый источник.
export-source-unreadable = Не удаётся декодировать исходный файл клипа, поэтому этот клип отсутствовал бы в экспорте: { $path }
export-background-mask-unavailable = Клип удаляет свой фон, но его маска ещё не рассчитана или не читается, поэтому в экспорте был бы виден фон: { $path }
audio-source-analysis-limit = Аудиовизуализация превышает поддерживаемое число источников или длительность.
audio-levels-limit = Визуализация звука превышает поддерживаемую длину шкалы времени.
audio-levels-retry = Повторить анализ аудио
audio-levels-refresh = Обновить визуализацию звука
audio-levels-stale = Этот предпросмотр изменился. Обновите визуализацию звука.
audio-levels-layout-refresh = Обновить предпросмотр компоновки
annotations-shapes = Фигуры
annotations-arrows = Стрелки и линии
annotations-effects = Размытие и выделение
annotations-favorites = Избранное
annotations-hint = Щёлкните, чтобы добавить в позиции курсора, или перетащите на шкалу времени.
annotations-no-favorites = Избранного пока нет. Выберите аннотацию и нажмите «Добавить в избранное» в её свойствах.
annotations-remove-favorite = Удалить из избранного
annotations-add-favorite = Добавить в избранное
annotations-favorite-added = Добавлено в избранное.
annotation-sample-text = Ваш текст
annotation-sample-title = Заголовок
annotation-text = Текст
annotation-arrow = Стрелка
annotation-line = Линия
shape-rectangle = Прямоугольник
shape-rounded = Скруглённый прямоугольник
shape-ellipse = Эллипс
shape-triangle = Треугольник
shape-bubble = Речевое облачко
effect-blur = Размытие
effect-pixelate = Пикселизация
effect-highlight = Выделение
effect-spotlight = Прожектор
line-end-none = Нет
line-end-arrow = Стрелка
line-end-dot = Точка
font-default = По умолчанию (без засечек)
prop-text = Текст
prop-add-text = Добавить текст
prop-font = Шрифт
prop-font-size = Размер
prop-bold = Жирный
prop-italic = Курсив
prop-align = Выравнивание
prop-outline = Обводка
prop-dashed = Пунктир
prop-style = Стиль
prop-fill = Заливка
prop-border = Рамка
prop-line = Линия
prop-line-start = Начало
prop-line-end = Конец
prop-corner-radius = Радиус углов
prop-shadow = Тень
prop-shadow-blur = Размытие тени
prop-shadow-distance = Смещение тени
prop-effect = Эффект
prop-effect-type = Тип
prop-blur-radius = Радиус
prop-block-size = Размер блока
prop-strength = Сила
prop-dimming = Затемнение
prop-feather = Мягкий край
prop-effect-shape = Форма
prop-color = Цвет
prop-size = Размер
prop-width = Ширина
prop-height = Высота

## Transitions

transitions-hint = Щёлкните, чтобы добавить переход к обоим концам выбранных клипов, или перетащите его на край клипа. Соседние клипы получают общий переход.
transitions-direction = Направление
transitions-duration = Длительность
transitions-start = Начало
transitions-end = Конец
transitions-select-clips = Сначала выберите один или несколько клипов.
transition-none = Нет
transition-fade = Растворение
transition-fade-black = Через чёрный
transition-fade-white = Через белый
transition-slide = Наплыв
transition-push = Выталкивание
transition-wipe = Шторка
transition-zoom = Масштаб
direction-left = Влево
direction-right = Вправо
direction-up = Вверх
direction-down = Вниз
prop-transitions = Переходы

## Cursor effects

cursor-hint = Эффекты для записанного курсора выбранных клипов записи.
cursor-select-recording = Сначала выберите клип записи с данными курсора.
cursor-highlight = Подсветка
cursor-spotlight = Прожектор
cursor-magnify = Лупа
cursor-clicks = Кольца кликов
cursor-smooth = Плавное движение
cursor-larger = Крупный курсор
cursor-hide = Скрыть курсор
cursor-show = Показывать курсор
cursor-size = Размер курсора
cursor-smoothing = Сглаживание
cursor-left-click = Левый клик
cursor-right-click = Правый клик
prop-cursor = Курсор

## Zoom and pan

zoom-hint = Перемещайте рамку или меняйте её размер, чтобы выбрать, что показывает выбранный клип. Изменение анимируется от позиции курсора воспроизведения.
zoom-select-clip = Выберите клип на шкале времени, чтобы приблизить его.
zoom-duration = Анимация
zoom-fit = Вписать
zoom-remove = Удалить масштаб и панораму
zoom-auto = Приближение к кликам
zoom-auto-hint = Приближает места щелчков во время записи и затем отдаляет. Заменяет масштаб и панораму этого клипа.
zoom-level = Степень увеличения
zoom-auto-apply = Создать приближения по кликам
zoom-auto-none = В этом клипе записи нет щелчков.
zoom-auto-done = { $count ->
    [one] Создано { $count } приближение.
    [few] Создано { $count } приближения.
   *[other] Создано { $count } приближений.
}

## Phase 8: fx

visual-fx-hint = Щёлкните, чтобы добавить эффект к выбранным клипам, или перетащите его на клип на шкале времени.
visual-fx-select-clips = Сначала выберите один или несколько клипов с видео, изображением или цветом.
visual-fx-effects = Эффекты
visual-fx-looks = Цветовые стили
visual-fx-chroma-key = Хромакей
visual-fx-chroma-key-hint = Удаляет зелёный или синий фон
visual-fx-color = Цветокоррекция
visual-fx-color-hint = Яркость, контраст, насыщенность, цветовая температура
visual-fx-lut = Фильтр LUT
visual-fx-lut-hint = Цветокоррекция из файла .cube
visual-fx-mask = Маска
visual-fx-mask-hint = Показывает только часть клипа
visual-fx-corners = Скруглённые углы
visual-fx-corners-hint = Скругляет углы клипа
visual-fx-border = Обводка
visual-fx-border-hint = Линия вдоль края клипа
visual-fx-shadow = Тень
visual-fx-shadow-hint = Мягкая тень за клипом
visual-fx-glow = Свечение
visual-fx-glow-hint = Цветной ореол вокруг клипа
visual-fx-device-frame = Рамка устройства
visual-fx-device-frame-hint = Показывает клип на ноутбуке, телефоне или в окне браузера
color-preset-vivid = Яркий
color-preset-warm = Тёплый
color-preset-cool = Холодный
color-preset-mono = Чёрно-белый
color-preset-faded = Выцветший
color-preset-dramatic = Драматичный
prop-visual-fx = Визуальные эффекты
visual-fx-add = Добавить
visual-fx-none = Визуальных эффектов нет. Добавьте эффект здесь или в инструменте «Визуальные эффекты».
visual-fx-remove = Удалить эффект
visual-fx-reset = Сбросить настройки
fx-look = Стиль
fx-look-custom = Свой
fx-brightness = Яркость
fx-contrast = Контраст
fx-saturation = Насыщенность
fx-temperature = Температура
fx-gamma = Гамма
fx-lut-file = Файл
fx-lut-choose = Выбрать…
fx-lut-dialog = Выберите файл LUT
fx-lut-filter = Cube LUT
fx-lut-info = 3D LUT, { $size }×{ $size }×{ $size }
fx-lut-error-missing = Файл LUT не найден.
fx-lut-error-read = Не удаётся прочитать файл LUT.
fx-lut-error-1d = Одномерные LUT не поддерживаются. Выберите 3D LUT.
fx-lut-error-no-size = Это не 3D LUT: отсутствует LUT_3D_SIZE.
fx-lut-error-too-large = { $size ->
    [one] В таблице LUT { $size } точка на сторону, поддерживается не более 65.
    [few] В таблице LUT { $size } точки на сторону, поддерживается не более 65.
    [many] В таблице LUT { $size } точек на сторону, поддерживается не более 65.
   *[other] В таблице LUT { $size } точки на сторону, поддерживается не более 65.
}
fx-lut-error-too-small = Размер LUT { $size } слишком мал.
fx-lut-error-syntax = Не удаётся прочитать строку { $line } файла LUT.
fx-lut-error-count = { $found ->
    [one] В таблице LUT { $found } запись вместо { $expected }.
    [few] В таблице LUT { $found } записи вместо { $expected }.
    [many] В таблице LUT { $found } записей вместо { $expected }.
   *[other] В таблице LUT { $found } записи вместо { $expected }.
}
fx-lut-error-domain = В LUT значение DOMAIN_MIN не меньше DOMAIN_MAX.
fx-key-color = Цвет ключа
fx-key-green = Зелёный
fx-key-blue = Синий
fx-tolerance = Допуск
fx-softness = Мягкость
fx-despill = Убрать оттенок
fx-mask-shape = Форма
fx-mask-position = Положение
fx-invert = Инвертировать
fx-offset = Смещение
fx-blur = Размытие
fx-radius = Радиус
fx-intensity = Интенсивность
fx-device = Устройство
fx-device-laptop = Ноутбук
fx-device-monitor = Монитор
fx-device-phone = Телефон
fx-device-tablet = Планшет
fx-device-browser = Окно браузера
fx-finish = Исполнение
fx-finish-dark = Тёмное
fx-finish-light = Светлое

## Phase 8: scene

backgrounds-title = Фоны
backgrounds-hint = Щёлкните, чтобы добавить фон в позиции курсора воспроизведения, позади всех остальных клипов.
background-gradient = Градиент
background-radial = Радиальный
background-flow = Перетекание
background-waves = Волны
background-stripes = Полосы
background-bokeh = Боке
prop-background = Фон
prop-pattern = Узор
prop-colors = Цвета
prop-speed = Скорость
prop-pattern-size = Размер узора
prop-angle = Угол
prop-project = Проект
prop-canvas = Холст
prop-frame-rate = Частота кадров
prop-canvas-color = Цвет фона
prop-watermark = Водяной знак
watermark-add = Добавить водяной знак…
watermark-show = Показывать
watermark-image = Изображение
watermark-choose = Выбрать…
watermark-position = Положение
watermark-margin = Отступ
watermark-missing = Файл изображения не найден, поэтому водяной знак не показывается.
watermark-remove = Удалить водяной знак
anchor-top-left = Слева сверху
anchor-top-right = Справа сверху
anchor-bottom-left = Слева снизу
anchor-bottom-right = Справа снизу
anchor-center = По центру
dialog-filter-images = Изображения

## Phase 8: audio

audio-fx-hint = Щёлкните, чтобы применить эффект к выбранным клипам со звуком. Настройки — на панели свойств.
audio-select-clips = Сначала выберите один или несколько клипов со звуком.
audio-noise-removal = Шумоподавление
audio-leveling = Выравнивание громкости
audio-normalize = Нормализация
audio-compressor = Компрессор
audio-limiter = Лимитер
audio-fade-in = Плавное нарастание
audio-fade-out = Плавное затухание
audio-ducking = Приглушать под речью
audio-remove-effect = Удалить эффект
audio-no-effects = Аудиоэффектов пока нет. Добавьте их на вкладке «Аудиоэффекты».
audio-amount = Сила
audio-target = Целевой уровень
audio-peak = Пик
audio-threshold = Порог
audio-ratio = Степень сжатия
audio-knee = Колено
audio-attack = Атака
audio-release = Восстановление
audio-makeup = Компенсация усиления
audio-ceiling = Потолок
audio-equalizer = Эквалайзер голоса
audio-eq-high-pass = Фильтр гула
audio-eq-high-pass-hint = Убирает низкочастотный гул ниже частоты среза: шум от касаний, ветер или транспорт.
audio-eq-cutoff = Частота среза
audio-eq-low = Низкие (200 Гц)
audio-eq-mid = Средние
audio-eq-mid-frequency = Частота средних
audio-eq-high = Высокие (8 кГц)
audio-channels = Каналы
audio-channels-hint = Какие входные каналы клип воспроизводит слева и справа, например если микрофон записан только в один канал.
audio-channels-stereo = Стерео
audio-channels-left = Левый в оба
audio-channels-right = Правый в оба
audio-channels-mono = Моно-сведение
audio-measuring = Измерение…
audio-measured = Измерено { $value }, усиление { $gain }
audio-unmeasurable = Слишком тихо или слишком коротко для измерения.
audio-envelope-hint = Громкость: перетащите, чтобы изменить; двойной щелчок добавляет точку.
audio-remove-point = Удалить точку громкости
timeline-track-volume = Громкость дорожки
timeline-ducking = Приглушать эту дорожку, пока на других звучит речь (правый щелчок — настройки)
ducking-depth = Ослабление

## Phase 8: capture

recorder-camera = Камера
recorder-webcam = Веб-камера
recorder-no-camera = Камера не найдена
recorder-webcam-resolution = Разрешение
recorder-webcam-default = Как в камере
recorder-webcam-starting = Запуск камеры…
recorder-webcam-error = Камера недоступна: { $error }
recorder-webcam-failed = Запись с веб-камеры прервана: { $error }. Запись экрана сохранена полностью.
narration-hint = Воспроизводит шкалу времени от позиции курсора воспроизведения и одновременно записывает микрофон. Запись голоса помещается на свободную дорожку туда, где она началась. Пауза воспроизведения завершает её.
narration-microphone = Микрофон
narration-no-mic = Микрофон не найден. Подключите его и обновите список.
narration-refresh = Обновить список устройств
narration-level = Уровень входа
narration-mute = Отключать звук шкалы времени во время записи
narration-start = Записать озвучку
narration-stop = Остановить озвучку
narration-recording = Запись { $time }
narration-failed = Не удалось записать озвучку: { $error }
narration-empty = Ничего не записано.

## Phase 8 fixes: capture

recorder-webcam-automatic = Автоматически (до Full HD)
recorder-webcam-stopped-live = Веб-камера остановилась: { $error }. Запись экрана продолжается.
webcam-error-not-found = камера не найдена
webcam-error-disconnected = камера отключена
webcam-error-no-picture = камера не передала изображение
webcam-error-stopped = камера перестала передавать изображение
webcam-error-unsupported = камера не предлагает формата изображения, пригодного для записи
webcam-error-faulty = камера сообщила об ошибке
webcam-error-unavailable = в системе не установлены мультимедийные компоненты, нужные для работы камер
webcam-error-encoder-stopped = кодировщик веб-камеры неожиданно остановился
effect-files-missing = { $count ->
    [one] Отсутствует { $count } файл эффектов (таблица цветокоррекции или водяной знак): эффект не применяется.
    [few] Отсутствуют { $count } файла эффектов (таблицы цветокоррекции или водяной знак): эффекты не применяются.
    [many] Отсутствуют { $count } файлов эффектов (таблицы цветокоррекции или водяной знак): эффекты не применяются.
   *[other] Отсутствуют { $count } файла эффектов (таблицы цветокоррекции или водяной знак): эффекты не применяются.
}

## Phase 8 fixes: audio

prop-reset-hint = Сбрасывает положение, масштаб, поворот, непрозрачность, обрезку и громкость. Эффекты, затухания и переходы сохраняются.

## Phase 8 fixes: scene

watermark-unreadable = Не удаётся прочитать файл изображения, поэтому водяной знак не показывается.

## Clip speed and freeze frames

action-freeze-frame = Стоп-кадр по указателю
action-speed-up = Быстрее
action-slow-down = Медленнее
action-normal-speed = Обычная скорость
action-hold-first-frame = Удержать первый кадр
action-hold-last-frame = Удержать последний кадр
key-ctrl = Ctrl
speed-normal = Обычная
speed-custom = Другая…
speed-fit = Подогнать к
speed-fit-hint = Меняет скорость так, чтобы клип длился столько. Фрагмент медиа не меняется.
speed-plays = Воспроизводит { $media } медиа за { $length }
speed-linked = Связанные клипы на других дорожках меняются вместе с ним.
speed-extreme-hint = Речь трудно понять на этой скорости.
speed-silence-audio = Выключить звук
speed-badge-hint = Скорость { $speed } · нажмите, чтобы изменить
speed-drag = { $speed } · { $length }
speed-of-range = Скорость фрагмента
speed-range-faster = В { $factor } { $factor ->
    [few] раза
   *[other] раз
} быстрее
speed-range-slower = В { $factor } { $factor ->
    [few] раза
   *[other] раз
} медленнее
audio-keep-pitch = Сохранять высоту тона
audio-keep-pitch-hint = Голоса сохраняют естественную высоту при ускорении и замедлении. Выкл.: высота следует за скоростью.
audio-pitch = Высота тона
audio-pitch-hint = Сдвигает высоту тона на полутоны, не меняя скорость
audio-semitones = { $value } пт
timeline-edge-hint = Перетащите, чтобы обрезать. { $key }+перетаскивание меняет скорость.
timeline-extend-hint = Тяните дальше, чтобы удержать кадр
timeline-media-end = Конец медиа
timeline-still-edge-hint = Перетащите, чтобы изменить длительность стоп-кадра. Последующие клипы сдвинутся.
timeline-freeze = Стоп-кадр
prop-freeze = Стоп-кадр
prop-freeze-frame = Показывает медиа на { $time }
freeze-no-video = Под указателем нет видео для стоп-кадра.
edit-error-speed = Клипы могут воспроизводиться со скоростью от 0,1× до 10×.

## Freeze region

visual-fx-freeze = Замороженная область
visual-fx-freeze-hint = Останавливает часть изображения, например чтобы скрыть уведомления
fx-freeze-frame = Замороженный кадр
fx-freeze-use-playhead = Взять кадр по указателю
fx-freeze-edit = Править на холсте
fx-freeze-edit-hint = Перетаскивайте область или её маркеры на холсте; Shift сохраняет пропорции, Esc завершает редактирование
fx-freeze-video-only = Для замороженной области нужен видеоклип.

# Keystroke and sketch annotations
keystroke-category = Клавиши
keystroke-hint = Создать редактируемые текстовые выноски из журнала клавиш выбранной записи.
keystroke-window = Объединять клавиши в течение
keystroke-duration = Длительность показа
keystroke-generate = Создать выноски клавиш
keystroke-select-recording = Выберите клип записи с журналом ввода.
keystroke-read-error = Не удалось прочитать журнал ввода записи.
keystroke-empty = На выбранном участке клипа нет записанных нажатий клавиш.
keystroke-track = Клавиши
sketch-category = Эскизы
sketch-circle = Эскиз круга
sketch-arrow = Эскиз стрелки
sketch-line = Эскиз линии
sketch-animate = Анимировать рисование
sketch-duration = Длительность рисования

# Captions
cap-add = Добавить субтитр
cap-import = Импорт субтитров…
cap-files = Файлы субтитров
cap-export-srt = Экспорт SRT…
cap-export-vtt = Экспорт WebVTT…
cap-import-error = Не удалось импортировать субтитры
cap-export-error = Не удалось экспортировать субтитры
cap-sample = Ваш субтитр
cap-timeline-hint = Двойной щелчок на дорожке добавляет субтитр. Перетащите субтитр или его края для перемещения или обрезки.
cap-empty = Добавьте субтитр или импортируйте файл SRT или WebVTT.
cap-text = Текст субтитра
cap-start = Начало (секунды)
cap-end = Конец (секунды)
cap-font = Шрифт
cap-size = Размер текста
cap-margin = Нижний отступ
cap-bold = Полужирный
cap-italic = Курсив
cap-align-left = По левому краю
cap-align-center = По центру
cap-align-right = По правому краю
cap-color = Цвет текста
cap-background = Фон
cap-delete = Удалить субтитр
cap-lane = Дорожка субтитров
cap-cue = Субтитр

# Behaviors, motion paths and corner pinning
behavior-hint = Примените шаблон к выбранному клипу или перетащите его на холст.
behavior-select = Выберите видеоклип или аннотацию.
behavior-fade = Плавное появление
behavior-pop = Всплытие
behavior-slide = Скольжение
behavior-typewriter = Печатная машинка
behavior-pulse = Пульсация
behavior-shake = Дрожание
behavior-entry = Вход
behavior-during = Основная часть
behavior-exit = Выход
behavior-start = Начало (с)
behavior-duration = Длительность (с)
behavior-amount = Сила
behavior-cycles = Повторы
behavior-remove = Удалить поведение
behavior-easing = Сглаживание поведения
behavior-linear = Линейное
behavior-ease-in = Ускорение
behavior-ease-out = Замедление
behavior-ease-in-out = Ускорение и замедление
behavior-hold = Удержание
path-title = Траектория движения
path-draw = Нарисовать траекторию
path-edit = Изменить точки траектории
path-done = Завершить редактирование холста
path-draw-hint = Рисуйте кривую перетаскиванием. Перемещайте её точки; двойной щелчок добавляет точку.
path-easing = Сглаживание траектории
path-duration = Длительность траектории (с)
path-remove = Удалить траекторию
path-remove-point = Удалить точку
path-point = Точка траектории
path-x = X
path-y = Y
corner-title = Перспектива по углам
corner-edit = Изменить углы перспективы
corner-keyframe = Добавить ключевые кадры углов
corner-remove-keyframe = Удалить ключевые кадры углов
corner-remove = Удалить перспективу
corner-top-left = Верхний левый
corner-top-right = Верхний правый
corner-bottom-right = Нижний правый
corner-bottom-left = Нижний левый
corner-invalid = Углы должны образовывать выпуклый четырёхугольник. Используется исходный прямоугольник.
corner-handle = Маркер перспективы

# Nested timeline groups
group-selection = Сгруппировать клипы
group-open = Открыть группу
group-ungroup = Разгруппировать
group-default-name = Группа
group-main-timeline = Главная шкала времени
group-name = Название группы
group-close-tab = Закрыть вкладку { $name }
group-local-time = Локальное время { $time }
group-export-root = Экспортируется весь проект. Чтобы экспортировать его часть, выделите диапазон на главной шкале времени.
group-unsupported = Эта операция изменила бы изображение или звук. Группируйте связанные клипы и источники масок вместе. Эффекты группы, изменения времени или перекрывающие слои могут мешать разгруппировке.
group-tab = Вкладка шкалы времени: { $name }
group-depth-limit = Достигнута максимальная глубина вложенности групп.
library-name = Название элемента библиотеки
library-search = Поиск в библиотеке
library-save-selection = Сохранить выделение
library-save-effects = Сохранить набор эффектов
library-saving = Копирование файлов…
library-cancel = Отменить сохранение
library-cancelled = Сохранение элемента библиотеки отменено.
library-saved = Элемент сохранён в библиотеку.
library-refresh = Обновить библиотеку
library-composition = Композиция
library-effects = Набор эффектов
library-insert = Вставить у указателя
library-apply = Применить к выбранным клипам
library-rename = Переименовать элемент
library-remove = Удалить из библиотеки
library-remove-hint = Используемые файлы сохраняются, чтобы существующие проекты продолжали работать.
library-empty = Сохраните выбранные клипы или набор эффектов для других проектов. Перетащите элемент на шкалу времени или холст, чтобы вставить его.
library-unavailable = Папка данных приложения недоступна.
library-invalid-entries = Некоторые элементы библиотеки не удалось прочитать. Их файлы сохранены.
library-error-name = Введите название длиной от 1 до 120 символов без управляющих символов.
library-error-duplicate = Элемент с таким названием уже существует. Выберите другое название.
library-error-invalid = Элемент библиотеки повреждён или содержит недопустимые ссылки на файлы.
library-error-newer = Для этого элемента библиотеки требуется более новая версия приложения.
library-error-missing = Не найден необходимый файл. Восстановите исходные медиафайлы или сохраните элемент заново.
library-error-selection = Выберите клипы вместе со связанными клипами и источниками маски. Набору эффектов нужен один клип без маски дорожки.
library-error-io = Не удалось прочитать или записать файлы библиотеки. Проверьте место на диске и доступ к папке.

# Project annotation themes
project-theme-title = Тема проекта
project-theme-description = Применить цвета и шрифт ко всем аннотациям, в том числе в группах. Новые аннотации также будут использовать эту тему.
project-theme-count = Аннотаций в проекте: { $count }
project-theme-presets = Палитры
project-theme-preset-studio = Студия
project-theme-preset-paper = Бумага
project-theme-preset-ember = Угли
project-theme-fill = Цвет заливки
project-theme-text = Цвет текста
project-theme-stroke = Цвет линий и обводки
project-theme-shadow = Цвет тени
project-theme-font = Семейство шрифтов
project-theme-installed-fonts = Установленные шрифты
project-theme-choose-font = Выбрать шрифт
project-theme-font-hint = Шрифты не включаются в проект. Если шрифт недоступен, используется резервный шрифт средства отрисовки.
project-theme-invalid-font = Введите название семейства шрифтов длиной от 1 до 256 символов без управляющих символов.
project-theme-apply = Применить тему
project-theme-stop = Больше не использовать тему
project-theme-stop-hint = Стили существующих аннотаций сохранятся. Новые аннотации будут использовать стили своих шаблонов.
project-theme-cancel = Отмена
project-theme-applied = Тема применена к аннотациям: { $count }.
project-theme-sample = Ваша история — понятно и ясно
project-theme-preview = Предпросмотр стиля аннотации

# Project templates and portable archives.
library-save-template = Сохранить шаблон проекта
library-template = Шаблон проекта
library-new-from-template = Новый проект из шаблона
package-pack = Упаковать проект…
package-unpack = Открыть пакет проекта…
package-filter = Пакет проекта
package-destination = Выберите родительскую папку для распакованного проекта
package-packing = Упаковка проекта
package-unpacking = Распаковка проекта
package-progress-hint = Полная копия станет доступна после завершения операции.
package-saved = Пакет проекта сохранён.
package-cancelled = Операция с пакетом проекта отменена.
package-error = Не удалось обработать пакет проекта. Проверьте файлы, папку назначения, свободное место и формат архива. Существующие файлы не перезаписываются.
package-missing = Отсутствует нужный файл: { $path }. Восстановите связь перед упаковкой.
package-exists = Путь назначения уже существует: { $path }. Выберите новый файл или папку.

# Batch project export
batch-title = Пакетный экспорт
batch-hint = Экспортируются сохранённые файлы проектов без несохранённых изменений в редакторе. Отсутствующие файлы останавливают только этот проект. Существующие выходные файлы не заменяются.
batch-project-filter = Файлы проектов
batch-add = Добавить проекты…
batch-folder = Папка вывода…
batch-up = Выше
batch-down = Ниже
batch-remove = Удалить
batch-start = Запустить очередь
batch-cancel = Отменить очередь
batch-close = Закрыть
batch-edit = Изменить очередь
batch-output-name = Имя выходного файла
batch-pending = Ожидание
batch-running = Экспорт
batch-completed = Готово
batch-failed = Ошибка
batch-cancelled = Отменено
batch-eta = Осталось: { $time }
batch-count = Обработано проектов: { $done } из { $total }
batch-summary = Экспортировано проектов: { $done } из { $total }
batch-missing-file = Отсутствует файл: { $path }
batch-output-exists = Выходной файл уже существует: { $path }
batch-output-duplicate = Два задания используют один выходной файл: { $path }
batch-output-invalid = Расширение файла должно соответствовать формату: { $path }
batch-project-error = Не удалось открыть проект: { $error }
batch-error-detail = Ошибка экспорта: { $error }
batch-worker-ended = Экспорт неожиданно завершился.
batch-short-side = { $size } пикселей по короткой стороне

# Post-recording layout.
quick-layout-title = Макет записи
quick-layout-description = Попробуйте макет перед монтажом. Запись останется прежней до применения изменений.
quick-layout-aspect = Соотношение сторон
quick-layout-current = Текущее
quick-layout-landscape = Альбомное 16:9
quick-layout-portrait = Портретное 9:16
quick-layout-square = Квадрат 1:1
quick-layout-background = Цвет фона
quick-layout-padding = Поля вокруг экрана
quick-layout-frame = Рамка экрана
quick-layout-frame-none = Без рамки
quick-layout-frame-border = Контур
quick-layout-frame-soft = Мягкая рамка
quick-layout-camera = Камера
quick-layout-camera-rectangle = Прямоугольник
quick-layout-camera-circle = Круг
quick-layout-camera-hidden = Скрыта
quick-layout-camera-size = Размер камеры
quick-layout-camera-position = Положение камеры
quick-layout-top-left = Сверху слева
quick-layout-top-right = Сверху справа
quick-layout-bottom-left = Снизу слева
quick-layout-bottom-right = Снизу справа
quick-layout-apply = Применить макет
quick-layout-skip = Сохранить исходный макет
quick-layout-preview = Предпросмотр макета записи
quick-layout-error = Не удалось применить макет. Проверьте, что клипы записи доступны и разблокированы.
quick-layout-source-stale = Источник или время предпросмотра изменились. Обновите предпросмотр макета перед его применением.

# Keyboard shortcut preferences
shortcut-title = Сочетания клавиш
shortcut-help = Нажмите «Изменить», затем сочетание клавиш. Esc отменяет ввод. Клавиши записи действуют глобально во время записи; изменения применяются к следующей записи.
shortcut-search = Найти команду
shortcut-unassigned = Не назначено
shortcut-change = Изменить
shortcut-clear = Удалить
shortcut-reset = Сбросить
shortcut-change-action = Изменить сочетание для { $action }
shortcut-clear-action = Удалить сочетание для { $action }
shortcut-reset-action = Сбросить сочетание для { $action }
shortcut-reset-all = Сбросить все сочетания
shortcut-back = Назад к настройкам
shortcut-capturing = Нажмите сочетание для { $action } (Esc для отмены).
shortcut-conflict = Это сочетание назначено команде { $action }. Сначала удалите её назначение.
shortcut-invalid = Эту клавишу нельзя назначить. Esc без модификаторов зарезервирована для закрытия инструментов.
shortcut-global-unsupported = Для записи доступны буквы, цифры, функциональные клавиши и клавиши навигации. Выберите другую клавишу.
shortcut-recorder-pause = Запись: Пауза или продолжение
shortcut-recorder-stop = Запись: Завершить
shortcut-recording-hint = Пауза или продолжение: { $pause } · Завершить: { $stop } · Маркер: { $marker }. Настройка: Настройки → Сочетания клавиш.
shortcut-recorder-marker = Запись: Добавить маркер
recorder-marker-add = Добавить маркер записи
recorder-marker-paused = Возобновите запись, чтобы добавить маркер.
recorder-marker-count = Маркеры: { $count }
recorder-marker-label = Маркер { $number }
recorder-marker-not-saved = Маркер не сохранён
recorder-marker-failed = Не удалось сохранить маркер записи: { $error }
recorder-marker-recovery-failed = Не удалось восстановить маркеры записи: { $error }
# Track names of a placed recording; they must fit into the track header.
recording-part-screen = Экран
recording-part-microphone = Микрофон
recording-part-system-audio = Звук системы
recording-part-camera = Камера
recording-part-audio = Звук
recording-length-unknown = Не удалось прочитать длительность { $files }, поэтому запись добавлена с предполагаемой длительностью. Перетащите её конец туда, где она действительно заканчивается.
recording-length-unknown-part = Не удалось прочитать длительность { $files }, поэтому части этого файла добавлены той же длины, что и остальная запись. Если файл заканчивается раньше, заблокируйте дорожки остальных частей и перетащите конец его частей туда, где он действительно заканчивается.

# Searchable editor commands.
palette-named-command = { $category }: { $name }
palette-numbered-preset = { $name } { $index }
palette-open-tool = Открыть инструмент
palette-unavailable = Для команды нужны подходящее выделение или доступное устройство.

# Context commands in the command palette
palette-detach-audio = Отделить звук выбранных клипов
palette-replace-media = Заменить или переподключить выбранный медиафайл…
palette-project-properties = Показать свойства проекта
palette-track-matte = Выбрать маску дорожки…
palette-media-matte = Выбрать маску из медиа…
palette-matte-alpha = Маска: Альфа
palette-matte-alpha-inverted = Маска: Инвертированная альфа
palette-matte-luma = Маска: Яркость
palette-matte-luma-inverted = Маска: Инвертированная яркость
palette-clear-matte = Удалить маску
library-enter-name = Введите имя в панели библиотеки, затем сохраните элемент.

## Project format
project-format-title = Формат проекта
clip-link = Связать клипы
clip-unlink = Разъединить клипы
project-format-description = Размер холста и частота кадров для всего проекта. Группы с собственным холстом сохранят свои размеры.
project-format-use-monitor = Использовать разрешение экрана
project-format-monitor-hint = Использовать разрешение в физических пикселях экрана с этим окном редактора: { $width } × { $height }.
project-format-monitor-unavailable = Разрешение экрана с этим окном редактора недоступно.
project-format-preset = Шаблон холста
project-format-custom = Свои размеры
project-format-width = Ширина холста
project-format-height = Высота холста
project-format-frame-rate = Частота кадров
project-format-rate-numerator = Числитель FPS
project-format-rate-denominator = Знаменатель FPS
project-format-timing-hint = Положение и длительность клипов не изменятся. Частота кадров задаёт предпросмотр, покадровый шаг и частоту экспорта по умолчанию.
project-format-apply = Применить формат проекта
project-format-cancel = Отмена
project-format-invalid-canvas = От 2 до 8192 пикселей по каждой стороне, всего не более 33,5 миллиона пикселей.
project-format-invalid-rate = От 1 до 240 кадров/с; числитель и знаменатель должны быть от 1 до 1 000 000.
project-format-landscape-720 = Альбомный 16:9 · 1280 × 720
project-format-landscape-1080 = Альбомный 16:9 · 1920 × 1080
project-format-landscape-2160 = Альбомный 16:9 · 4K · 3840 × 2160
project-format-portrait-720 = Портретный 9:16 · 720 × 1280
project-format-portrait-1080 = Портретный 9:16 · 1080 × 1920
project-format-portrait-2160 = Портретный 9:16 · 2160 × 3840
project-format-square-720 = Квадратный 1:1 · 720 × 720
project-format-square-1080 = Квадратный 1:1 · 1080 × 1080
project-format-square-2160 = Квадратный 1:1 · 2160 × 2160
project-format-classic-720 = Классический 4:3 · 960 × 720
project-format-classic-1080 = Классический 4:3 · 1440 × 1080
project-format-classic-2160 = Классический 4:3 · 2880 × 2160
project-format-landscape-1440 = Альбомный 16:9 · 2560 × 1440
project-format-wide-1200 = Широкий 16:10 · 1920 × 1200
project-format-wide-1600 = Широкий 16:10 · 2560 × 1600
project-format-ultrawide-1080 = Сверхширокий · 2560 × 1080
project-format-ultrawide-1440 = Сверхширокий · 3440 × 1440
project-format-ultrawide-1600 = Сверхширокий · 3840 × 1600
project-format-superwide-1440 = Суперширокий 32:9 · 5120 × 1440
project-format-ultrawide-2160 = Сверхширокий · 5120 × 2160


action-duplicate = Дублировать клипы

media-search = Поиск медиа
media-filter = Фильтр медиа
media-sort = Сортировка медиа
media-filter-all = Все медиа
media-filter-video = Видео
media-filter-audio = Аудио
media-filter-images = Изображения
media-filter-used = Используемые
media-filter-unused = Неиспользуемые
media-sort-imported = Порядок импорта
media-sort-name = Название
media-sort-duration = Длительность
media-sort-kind = Тип медиа
media-reverse = Обратный порядок
media-remove-unused = Удалить неиспользуемые медиа
media-remove-unused-hint = Удаляет неиспользуемые элементы из проекта. Исходные файлы сохраняются на диске. Отмена восстанавливает элементы.
media-no-results = Нет медиа, соответствующих поиску и фильтру.

# Advanced export
export-flac = Аудио FLAC
export-custom = Настроить
export-preset = Предустановка
export-preset-project = Размер проекта
export-preset-1080 = 1080p · MP4 H.264
export-preset-4k = 4K · MP4 H.264
export-preset-720 = 720p · MP4 H.264
export-preset-vertical = Вертикальное 9:16
export-preset-web = Веб · быстрый старт MP4
export-preset-archive = Архив · ProRes HQ
export-container = Контейнер
export-video-codec = Видеокодек
export-audio-codec = Аудиокодек
export-codec-none = Нет
export-width = Ширина (пиксели)
export-height = Высота (пиксели)
export-fps-numerator = Частота кадров: числитель
export-fps-denominator = Частота кадров: знаменатель
export-fit = Вписывание холста
export-fit-contain = Вписать весь холст
export-fit-cover = Заполнить и обрезать
export-fit-stretch = Растянуть по размеру
export-fast-start = Быстрый старт для веба
export-marking = Помечать контент ИИ
export-marking-found = Этот экспорт содержит контент, созданный ИИ ({ $reasons }); файл сообщает об этом в метаданных.
export-marking-off = Без пометки файл не сообщает, что содержит контент, созданный ИИ. Больше в экспорте ничего не меняется.
export-marking-impossible = Этот формат не может содержать пометку: файл не сообщит, что содержит контент, созданный ИИ ({ $reasons }).
export-marking-comment-only = Этот формат сохраняет пометку только как комментарий, а не как отдельные поля.
export-frame-unmarked = Контент, созданный ИИ ({ $reasons }): файл PNG не может содержать пометку.
export-rate-mode = Управление битрейтом
export-rate-auto = Предустановка качества
export-rate-quality = Постоянное качество (CRF/CQ)
export-rate-cbr = Постоянный битрейт (CBR)
export-rate-vbr = Переменный битрейт (VBR)
export-quality-value = Значение качества
export-bitrate = Битрейт (бит/с)
export-max-bitrate = Максимальный битрейт (бит/с)
export-buffer-size = Буфер битрейта (биты)
export-audio-bitrate = Битрейт аудио (бит/с)
export-two-pass = Кодирование в два прохода
export-invalid-dimensions = Используйте чётные размеры от 2 до 16384 пикселей.
export-invalid-fps = Выберите частоту от 1 до 240 кадров/с.
export-invalid-range = Выберите непустой диапазон экспорта.
export-gif-too-long = Этот GIF слишком длинный или большой для кодирования в памяти. Сократите диапазон, уменьшите частоту кадров или размер вывода.
export-invalid-codecs = Контейнер не поддерживает выбранные кодеки. Выберите другую комбинацию.
export-invalid-rate = Выбранный битрейт или уровень качества не поддерживается.
export-invalid-passes = Два прохода требуют программного H.264, HEVC или VP9 с VBR. Отключите аппаратное кодирование.
export-invalid-captions = Мягкие субтитры требуют MP4/MOV или MKV; ASS требует MKV.
export-invalid-fast-start = Быстрый старт требует MP4 или MOV.
export-protected-path = Выберите новый файл. Файлы проекта и исходные материалы защищены.
export-output-exists = Выходной файл уже существует. Выберите другое имя.
export-invalid-path = Выберите допустимый путь выходного файла.
export-output-access = Нет доступа к месту сохранения.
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
track-settings-title = Настройки дорожки
track-settings-hint = Измените название дорожки или её высоту на шкале времени. Клипы и их время не изменятся.
track-settings-name = Название дорожки
track-settings-default-name = Автоматическое название
track-settings-height = Высота (пункты)
track-settings-reset-height = Высота по умолчанию
track-settings-apply = Применить настройки дорожки
sequence-title = Импорт последовательности изображений
sequence-description = Создаёт 8-битную видеокопию с прозрачностью, закодированную без потерь. Исходные изображения не меняются. Копия требует дополнительного места; последующие изменения изображений в неё не попадут.
sequence-choose-first = Выбрать первое изображение…
sequence-image-files = Файлы изображений
sequence-summary = Кадров: { $count } · от { $first } до { $last }
sequence-name = Название медиа
sequence-rate = Частота кадров последовательности
sequence-rate-num = Числитель частоты кадров
sequence-rate-den = Знаменатель частоты кадров
sequence-storage = Папка для видеокопии
sequence-choose-folder = Выбрать папку…
sequence-scanning = Проверка нумерации изображений…
sequence-progress = Создание видеокопии: { $done } / { $total }
sequence-import = Создать и импортировать видео
sequence-cancel = Отмена
sequence-complete = Последовательность импортирована. Добавьте её на шкалу времени из раздела «Медиа».
sequence-error-numbered = Выберите изображение с номером кадра в имени файла.
sequence-error-duplicate = Номер кадра { $number } встречается несколько раз. Уберите дубликат из этой папки.
sequence-error-gap = Отсутствует кадр с номером { $number }. Используйте непрерывную последовательность.
sequence-error-count = Выберите последовательность от 1 до 100 000 кадров.
sequence-error-rate = Введите частоту кадров от 1 до 240 кадров/с.
sequence-error-image = Файл { $file } должен содержать ровно одно изображение без звука.
sequence-error-size = Файл { $file } имеет другой размер. Размеры всех изображений должны совпадать; ничего не импортировано.
sequence-error-io = Не удалось прочитать последовательность или сохранить видеокопию. Проверьте файлы, папку назначения и свободное место.
sequence-cancelled = Импорт последовательности отменён.

marker-add-clip = Добавить маркер клипа
marker-manage = Управление маркерами
marker-edit-title = Редактирование маркеров
marker-clip-list = Маркеры клипа
marker-untitled = Маркер без названия
marker-label = Название маркера
marker-source-time = Время источника
marker-seconds-suffix = { " с" }
marker-timeline-time = Время шкалы
marker-clock-hint = Маркеры клипа следуют за кадром источника. Маркеры шкалы используют время текущей шкалы. Вложенные маркеры экспортируются как главы.
marker-scope-clip = Маркер клипа
marker-scope-timeline = Маркер шкалы
marker-empty = Нет видимых маркеров. Добавьте маркер в позиции воспроизведения.
marker-frozen-hint = Маркер замороженного кадра появляется один раз в начале стоп-кадра.

canvas-safe-areas = Безопасные области (5% / 10%)
canvas-snap-guides = Привязка к холсту и клипам (Alt отключает)
canvas-crop-reset = Сбросить обрезку
canvas-crop-hint = Перетащите край или угол, чтобы обрезать изображение.
canvas-crop-annotation = Размер аннотаций задаётся отдельно. Для обрезки выберите изображение или группу.
canvas-crop-select = Для обрезки выберите видимое изображение или группу на незаблокированной дорожке.
canvas-crop-top-left = Обрезка сверху слева
canvas-crop-top = Обрезка сверху
canvas-crop-top-right = Обрезка сверху справа
canvas-crop-right = Обрезка справа
canvas-crop-bottom-right = Обрезка снизу справа
canvas-crop-bottom = Обрезка снизу
canvas-crop-bottom-left = Обрезка снизу слева
canvas-crop-left = Обрезка слева

action-fullscreen-preview = Полноэкранный просмотр
fullscreen-preview-title = Просмотр · { $name }
fullscreen-preview-exit = Выйти из просмотра (Esc)
fullscreen-preview-seek = Позиция просмотра
crop-keyframes-previous = Предыдущий ключ обрезки
crop-keyframes-toggle = Переключить ключ обрезки
crop-keyframes-next = Следующий ключ обрезки
crop-keyframes-add = Добавить ключ обрезки
crop-keyframes-remove = Удалить ключ обрезки
crop-keyframes-easing = Интерполяция обрезки

transition-iris = Диафрагма
transition-blur = Размытие
transition-cube = Куб
transition-page-flip = Перелистывание
transition-easing = Кривая перехода
transition-easing-default = Плавная классическая
transition-seconds = { " " }с
cursor-click-style = Вид щелчка
cursor-click-style-rings = Кольца
cursor-click-target = Мишень щелчка
cursor-click-sound = Звук щелчка
cursor-click-sound-off = Выключить звук щелчка
cursor-click-sound-volume = Громкость щелчка

# Interrupted recording recovery
recording-recovery-title = Восстановление записей
recording-recovery-dismiss = Не восстанавливать
recording-recovery-dismiss-all = Отклонить все
recording-recovery-dismiss-hint = Отклонённые записи больше не будут предлагаться для восстановления. Исходные файлы сохранятся.
recording-recovery-dismiss-error = Не удалось сохранить отказ: { $error }
recording-recovery-dismissing = Сохранение отказа…
recording-recovery-explanation = Эти записи были прерваны или ещё не сохранены в проекте редактора. Исходные файлы сохраняются при восстановлении.
recording-recovery-interrupted = Прерванная запись
recording-recovery-ready = Готово к открытию в редакторе
recording-recovery-unavailable = Не удалось прочитать сеанс: { $error }
recording-recovery-recover = Восстановить и открыть
recording-recovery-later = Позже
recording-recovery-cancel = Отмена
recording-recovery-discovering = Поиск прерванных записей…
recording-recovery-working = Восстановление записи…
recording-recovery-cancelling = Отмена; файлы записи сохраняются…
recording-recovery-error = Ошибка восстановления: { $error }
recording-recovery-worker-error = Процесс восстановления неожиданно завершился.
recording-recovery-sidecar-truncated = Журнал ввода завершился раньше времени. Полные записи курсора, клавиш и маркеров восстановлены.
recording-recovery-sidecar-missing = Журнал ввода отсутствует. В восстановленной записи нет записанных событий курсора и ввода.
recording-recovery-sidecar-invalid = Не удалось прочитать журнал ввода. Исходный журнал сохранён.
recording-recovery-media-interrupted = В конце обнаружены повреждённые медиаданные. Предыдущие полные пакеты восстановлены.
recording-handoff-not-placed = Не удалось добавить запись. Файлы сохранены; восстановление будет предложено при следующем запуске.
recording-handoff-checkpoint-failed = Запись доступна, но её автоматическую передачу в проект не удалось завершить. Сохраните проект. { $error }
recording-audio-dropped = Аудиовход был перегружен: { $count } кадров отсчётов заменены тишиной. Проверьте запись.
recording-managed-failed = Запись остановлена из-за ошибки. Исходные файлы сохранены для восстановления. { $error }
recording-discard-failed = Не удалось полностью удалить запись. Оставшиеся файлы сохранены для восстановления. { $error }
recording-recovery-action = Восстановить записи…

# Recording region selection
recorder-region-action = Выбрать область записи…
recorder-region-selection = Выбор на экране
recorder-region-select = Выбрать область на экране
recorder-region-title = Выбор области записи
recorder-region-hint = Потяните за угол или сторону, чтобы изменить размер. Перетаскивайте область за её середину, чтобы переместить. Удерживайте Shift, чтобы выделить новую область в любом месте. Esc — отмена.
recorder-region-surface = Область записи
recorder-region-values = X: { $x } · Y: { $y } · { $width } × { $height } пикселей
recorder-region-use = Использовать эту область
recorder-region-positioning = Подготовка экрана…
recorder-region-display-changed = Расположение экранов изменилось. Отмените выбор и выберите экран снова.
recorder-region-error = Не удалось выбрать область записи: { $error }

recorder-region-invalid = Область должна быть внутри экрана, с чётной шириной и высотой не менее 2 пикселей.
recorder-region-invalid-display = На этом экране нельзя выбрать область записи. Отмените выбор и выберите другой экран.
recorder-region-invalid-scale = Не удалось определить масштаб экрана. Отмените выбор и выберите экран снова.
recorder-region-missing-display = Этот экран больше недоступен или его нельзя однозначно определить. Отмените выбор и выберите экран снова.

# Independent composition camera.
camera-title = Камера композиции
camera-clip-zoom = Масштаб клипа
camera-open = Открыть камеру композиции
camera-enable = Включить камеру композиции
camera-remove = Удалить камеру композиции
camera-reset = Сбросить кадр камеры
camera-hint = Выберите кадр этой шкалы времени независимо от её клипов. Добавьте ключевые кадры для анимации; перетаскивайте рамку обзора для панорамирования или её угол для масштаба. Фиксированные дорожки сохраняют порядок слоёв.
camera-overview = Кадр камеры
camera-center-x = Центр камеры X
camera-center-y = Центр камеры Y
camera-zoom = Масштаб камеры
camera-percent-suffix = { " %" }
camera-add-key = Добавить ключевой кадр камеры
camera-remove-key = Удалить ключевой кадр камеры
camera-previous-key = Предыдущий ключевой кадр камеры
camera-next-key = Следующий ключевой кадр камеры
camera-easing = Интерполяция камеры
camera-tracks = Дорожки, следующие за камерой
camera-track-follow = { $name }: следовать за камерой
camera-follow = Следовать за камерой композиции
camera-selected-track-follow = Выбранная дорожка следует за камерой
camera-selected-track-fixed = Зафиксировать выбранную дорожку на экране
camera-captions-follow = Субтитры следуют за камерой
camera-captions-follow-hint = Применяется к предпросмотру и вшитым субтитрам. Положение мягких субтитров определяет видеоплеер.
camera-captions-fixed = Зафиксировать субтитры на экране
camera-error-mixed-tracks = Эти дорожки по-разному следуют за камерой. Задайте им одинаковый режим перед группировкой или сохраните выделение в библиотеку.
camera-error-caption-ownership = Группировка изменит камеру, управляющую субтитрами. Оставьте субтитры вне группы или измените их режим следования за камерой.
camera-error-active-child = У группы есть собственная движущаяся камера. Удалите её перед разгруппировкой.
camera-error-precision = Это изменение превысит лимит анимации камеры. Сначала упростите анимацию камеры.
camera-error-view = Кадр камеры должен оставаться внутри холста при масштабе 100–2000 %.
camera-error-keys = Ключевым кадрам камеры нужны разные возрастающие отметки времени, начиная с нуля.
camera-error-time = Анимацию камеры нельзя переместить за пределы поддерживаемого диапазона времени шкалы.

# Additional command palette operations.
palette-motion-point-remove = Удалить точку пути движения { $index }
palette-open-category = Открыть категорию аннотаций: { $name }
palette-remove-favorite = Удалить из избранного { $index }: { $name }
palette-insert-favorite = Вставить избранное { $index }: { $name }
palette-marker-edit = Изменить выбранный маркер
palette-marker-close = Закрыть редактор маркеров
palette-language = Язык: { $name }
palette-clear-selection = Снять выделение клипов и диапазона
palette-recent-project = Открыть недавний проект: { $name }
palette-group-parent = Открыть родительскую временную шкалу
palette-group-close-current = Закрыть текущую вкладку группы
palette-property-position = Положение
palette-property-key-add = Добавить ключевой кадр: { $property }
palette-property-key-remove = Удалить ключевой кадр: { $property }
palette-property-axis-key = { $command } ({ $axis })
palette-visual-reset = Сбросить эффект: { $effect }
palette-visual-remove = Удалить эффект: { $effect }
palette-visual-choose-lut = Выбрать файл LUT…
palette-visual-edit-freeze = Редактировать область стоп-кадра на холсте
palette-visual-finish-freeze = Завершить редактирование области стоп-кадра
palette-visual-normal = Обычная маска
palette-audio-remove = Удалить эффект: { $effect }
palette-audio-reset-pitch = Сбросить высоту тона
palette-audio-allow-pitch = Менять высоту тона со скоростью
palette-audio-channels = Аудиоканалы: { $mode }
palette-behavior-remove = Удалить поведение: { $kind } · { $phase } · { $index }
palette-watermark-choose = Выбрать изображение водяного знака…
palette-watermark-hide = Скрыть водяной знак
palette-watermark-show = Показать водяной знак
palette-track-ducking-settings = Приглушение дорожки
palette-cursor-apply-preset = Применить пресет курсора: { $name }
palette-cursor-remove-highlight = Отключить подсветку курсора
palette-cursor-remove-spotlight = Отключить прожектор курсора
palette-cursor-remove-magnify = Отключить лупу курсора
palette-cursor-remove-clicks = Отключить эффекты щелчков
recorder-palette-title = Команды записи
palette-transition-start = Переход в начале: { $name }
palette-transition-end = Переход в конце: { $name }
palette-transition-remove-start = Удалить переход в начале
palette-transition-remove-end = Удалить переход в конце
palette-transition-start-title = Переход в начале
palette-clip-zoom-fit = Вписать клип в холст
palette-group-target = { $name } · Вкладка { $index }
palette-transition-end-title = Переход в конце
recorder-palette-local-hint = Поиск команд для этой записи. Escape закрывает список команд.
narration-not-placed = Не удалось поместить голосовую запись на исходную шкалу времени. Она доступна среди медиафайлов: добавьте её в нужное место. Файл: { $path }

# Recording finalization
recorder-finishing = Завершение записи…
recorder-discarding = Удаление записи…
recorder-finalizer-start-failed = Не удалось начать завершение. Файлы записи остаются защищены. { $error }
recorder-finalizer-retry = Повторить завершение
recorder-finalizer-worker-failed = Завершение неожиданно прервалось. Проверьте оставшиеся файлы в разделе восстановления записей.

recorder-window-missing = Выбранное окно больше недоступно. Выберите другое окно.
recorder-window-minimized = Выбранное окно свёрнуто. Разверните его и попробуйте снова.

# Recording startup
recorder-starting = Запись запускается…
recorder-start-canceling = Запуск записи отменяется…
recorder-start-retry = Повторить попытку
recorder-start-background-failed = Не удалось продолжить операцию. Повторите попытку. { $error }
recorder-start-worker-failed = Запуск записи неожиданно прервался. Проверьте оставшиеся файлы в разделе восстановления записей.

# Native input logging startup diagnostics.
recorder-hook-mouse-failed = Не удалось начать запись действий мыши (ошибка Windows { $code }).
recorder-hook-keyboard-failed = Не удалось начать запись нажатий клавиш (ошибка Windows { $code }).
recorder-hook-worker-stopped = Запись ввода завершилась до готовности.

export-worker-failed = Экспорт неожиданно прервался. Повторите попытку.

# Caption animation
cap-animation = Анимация
cap-animation-none = Нет
cap-animation-fade = Появление и исчезновение
cap-fade-durations-edit = Задать длительность появления и исчезновения…
cap-fade-duration-entry = Появление (мс)
cap-fade-duration-exit = Исчезновение (мс)
cap-fade-durations-apply = Применить появление и исчезновение
cap-fade-durations-cancel = Отмена
cap-fade-durations-custom = Этот эффект был изменён. При применении он будет заменён эффектом с новой длительностью появления и исчезновения.
cap-animation-static-output = Анимация видна в предпросмотре и в видео с вшитыми субтитрами, но не в файлах субтитров или отдельных дорожках субтитров.

# Source-audio quiet-section review
silence-title = Тихие участки
silence-source-hint = Анализируется исходный звук до эффектов; другие дорожки не учитываются. Выберите результат для проверки на шкале времени.
silence-threshold = Порог (dBFS)
silence-minimum = Минимальная длительность (мс)
silence-padding = Сохранить с каждого края (мс)
silence-analyze = Анализировать исходный звук
silence-cancel = Отменить анализ
silence-retry = Анализировать снова
silence-pending = Анализ исходного звука…
silence-selection = Выберите один клип с моно- или стереозвуком. Стоп-кадры не поддерживаются.
silence-cancelled = Анализ отменён.
silence-failed = Не удалось завершить анализ звука. Повторите попытку или выберите другой источник.
silence-limit = Достигнут предел анализа. Выберите более короткий источник.
silence-layout = Источник не является моно или стерео на всём протяжении. Выберите другой источник.
silence-stale = Выделение, источник или настройки изменились. Запустите анализ снова.
silence-empty = В этом клипе нет тихих участков, соответствующих настройкам.
silence-quantized = Метки времени записи могут ограничивать точность этих предложений.
silence-select-range = Выбрать { $start } – { $end }

# Stereo spectrum visualizer
annotation-audio-spectrum = Стереоспектр
audio-spectrum-source = Стереозвук отображаемой композиции. Низкие частоты слева, высокие справа.

# Quiet-result review navigation
silence-previous = Предыдущий тихий участок
silence-next = Следующий тихий участок
silence-position = Результат { $current } из { $total }
silence-count = Результаты: { $total }

# Editable drawings made during recording.
recorder-drawing-tools = Инструменты рисования
recorder-draw-pointer = Мышь
recorder-draw-width = Толщина
recorder-draw-block = Размер пикселя
recorder-draw-undo = Отменить последний рисунок
recorder-draw-clear = Скрыть всё
recorder-draw-hint = Перетащите для рисования. Esc/правая кнопка: мышь. Позже можно изменить элементы внутри группы записи; оригинал остаётся без пикселизации.
recorder-draw-paused = Продолжите запись, чтобы рисовать.
recorder-draw-failed = Не удалось показать или сохранить рисунок. Наведите указатель для подробностей.
recorder-draw-red = Красный
recorder-draw-yellow = Жёлтый
recorder-draw-green = Зелёный
recorder-draw-blue = Синий
recorder-draw-white = Белый
recording-part-drawings = Рисунки при записи
recorder-metadata-recovery-failed = Не удалось восстановить маркеры или рисунки записи: { $error }

# Reviewed quiet-range editing
silence-cut-title = Проверенный вырез
silence-cut-start = Начало (секунды)
silence-cut-end = Конец (секунды)
silence-cut-apply = Применить проверенный вырез
silence-cut-scope = Удаляет этот диапазон со всех разблокированных дорожек показанной композиции и закрывает промежуток. Другие дорожки не анализировались; заблокированные клипы остаются на месте.
silence-batch-title = Проверенные участки для вырезания
silence-batch-mark = Добавить этот участок
silence-batch-update = Обновить добавленный участок
silence-batch-mark-command = Добавить или обновить проверенный участок
silence-batch-remove = Убрать этот участок
silence-batch-clear = Очистить добавленные участки
silence-batch-apply = Вырезать добавленные участки
silence-batch-included = Добавлен
silence-batch-count = Добавлено участков: { $count }
silence-batch-included-range = Добавленный участок: { $start } – { $end }
silence-batch-empty = Добавьте хотя бы один проверенный участок.
silence-batch-limit = Добавленные участки превышают предел обработки. Добавьте меньше участков или упростите шкалу времени.
silence-batch-overlap = Добавленные участки не должны перекрываться.
silence-batch-scope = Проанализирован только выбранный источник. Эти участки будут вырезаны из всех разблокированных дорожек композиции. На других дорожках или в эффектах может быть звук.
silence-cut-stale = Перед вырезом проанализируйте источник и выберите актуальный вариант.
silence-cut-range = Выберите непустой диапазон внутри одного актуального варианта.
silence-cut-locked = Анализируемый клип или содержащая его группа заблокированы.
silence-cut-fragment = Измените границы так, чтобы оставшиеся части клипов были не короче 1 мс.

# Runtime preview proxies
proxy-title = Прокси для предпросмотра
proxy-generate = Создать прокси для предпросмотра (720p)
proxy-use = Использовать прокси
proxy-original = Использовать исходное видео
proxy-cancel = Отменить создание прокси
proxy-remove = Удалить прокси
proxy-hint = Видео с пониженным разрешением для монтажа. Для звука и экспорта используются оригиналы.
proxy-none = Прокси для предпросмотра нет
proxy-working = Создание прокси для предпросмотра…
proxy-ready = Прокси для предпросмотра готов
proxy-active = Используется прокси для предпросмотра
proxy-error = Прокси для предпросмотра недоступен: { $error }
proxy-cache-required = Включите медиакэш в настройках, чтобы создавать прокси для предпросмотра.
proxy-cancelling = Завершение отмены создания прокси…
proxy-frames = Обработано кадров: { $frames }
proxy-partial = Часть видеопотоков использует оригинал: { $count }
proxy-error-budget = Недостаточно места в кэше для этого прокси. Увеличьте лимит кэша или удалите другие прокси.
proxy-error-busy = Другая задача обработки прокси ещё завершается.
proxy-error-stale = Исходный медиафайл изменился. Создайте прокси заново.
proxy-error-cancelled = Создание прокси отменено.
proxy-error-worker = Ошибка обработки прокси. Попробуйте ещё раз.

# Offline HTML5 export and player
export-delivery = Тип результата
export-delivery-file = Видео- или аудиофайл
export-delivery-html = Пакет HTML5 (ZIP)
export-html-profile = MP4 · H.264 · AAC (необязательно)
export-html-toc = Включить оглавление
export-html-packaging = Упаковка экспорта HTML5…
export-html-publishing = Завершение пакета HTML5…
export-html-invalid-profile = Пакетам HTML5 нужен MP4 с видео H.264 и необязательным звуком AAC. Субтитры могут быть отключёнными, вшитыми или переключаемыми; ASS не поддерживается.
export-html-metadata-limit = Название проекта, метаданные глав или текст субтитров слишком велики для пакета HTML5.
export-html-file-limit = Отрисованное видео слишком велико для пакета HTML5.
export-html-zip-required = Выберите имя файла с расширением .zip для пакета HTML5.
html-player-video = Видео
html-player-contents = Оглавление
html-player-chapter = Глава { $number }
html-player-usage = Распакуйте ZIP, затем откройте index.html в браузере.
html-player-unsupported = Этот браузер не может воспроизвести экспортированное видео.

# Explicit switchable browser captions in HTML5 delivery.
html-player-captions = Субтитры
html-player-captions-unsupported = Этот браузер не может показывать переключаемые субтитры.
export-html-caption-hint = Субтитры в браузере можно включать и выключать. Шрифт, положение и оформление могут отличаться от холста. Чтобы сохранить оформление и анимацию, вшейте субтитры в изображение.
export-html-caption-time = Время субтитра нельзя безопасно представить в пакете HTML5.
export-html-captions-soft = Переключаемые субтитры браузера

# Timeline editing relationships
timeline-linked-clip = Связанный клип
timeline-linked-partner = Клип, связанный для редактирования
timeline-linked-locked = Заблокированный связанный клип
timeline-linked-scope = Контур показывает связи для редактирования, а не все затрагиваемые клипы. Перемещение или удаление может затронуть связанные клипы; свойства изменяют выбранный клип. Для операций с диапазоном и магнитных дорожек действуют отдельные правила.
timeline-linked-locked-hint = Этот связанный клип заблокирован. Некоторые операции со связанными клипами недоступны.
timeline-clip-name = Клип на временной шкале: { $name }
recorder-draw-pen = Фломастер
recorder-draw-too-long = Этот штрих слишком длинный. Отпустите кнопку мыши и начните новый штрих.

# Transform motion blur (editor-applied motion only).
visual-fx-motion-blur = Размытие трансформации
visual-fx-motion-blur-hint = Размывает анимированные перемещение, масштаб и поворот.
fx-motion-exposure = Выдержка (мс)
fx-motion-blur-scope = Использует изображение у курсора воспроизведения. Движение внутри видео не меняется; другие эффекты и родительские камеры сохраняют текущий вид.

# Spectrum display geometry
audio-spectrum-bands = Полосы спектра
audio-spectrum-bands-hint = Полосы на канал. Каждый столбец показывает максимальный уровень в своём диапазоне частот.
palette-spectrum-bands = Спектр: { $count } полос на канал

# Spectrum styles (radial, line)
audio-spectrum-style = Стиль спектра
audio-spectrum-style-hint = Все стили показывают одни и те же полосы из одного источника звука; меняется только отрисовка.
audio-spectrum-style-bars = Столбцы
audio-spectrum-style-radial = Круговой
audio-spectrum-style-line = Линия
audio-spectrum-inner-radius = Внутренний радиус
audio-spectrum-inner-radius-none = Нет
audio-spectrum-inner-radius-value = { $percent } %
audio-spectrum-line-fill = Заливка под линией
audio-spectrum-radial-source = Стереозвук отображаемой композиции. Левый канал — на левой половине, правый — на правой, низкие частоты вверху.
palette-spectrum-style = Стиль спектра: { $style }
palette-spectrum-inner-radius = Круговой спектр: внутренний радиус { $percent } %
annotation-audio-spectrum-radial = Круговой спектр
annotation-audio-spectrum-line = Спектр в виде линии

# Explicit preview representation sizes
proxy-generate-360 = Создать прокси для предпросмотра (360p)
proxy-generate-1080 = Создать прокси для предпросмотра (1080p)
proxy-profile-current = Текущий профиль: { $height }p

# Explicit preview proxy batch selection and progress.
proxy-batch-open = Создать пакет прокси…
proxy-batch-cancel = Отменить пакет прокси
proxy-batch-title = Создать прокси для предпросмотра
proxy-batch-alias-hint = Элементы с одним источником используют общий прокси предпросмотра.
proxy-batch-include = Включить { $name }
proxy-batch-include-path = Включить { $name } — { $path }
proxy-batch-include-id = Включить { $name } — { $path } — #{ $id }
proxy-batch-empty = Нет проанализированных видео.
proxy-batch-source-changed = Источник изменён
proxy-batch-limit = Выберите не более { $count } элементов.
proxy-batch-count = Выбрано элементов: { $items } · Источников: { $sources }
proxy-batch-stale-hint = Снимите выбор с изменённых элементов и выберите их заново.
proxy-batch-start = Запустить пакет прокси
proxy-batch-start-changed = Выбор или кэш изменился. Проверьте пакет перед запуском.
proxy-batch-draft-changed = Документ или кэш изменился. Откройте новый пакет прокси.
proxy-batch-show = Показать пакет прокси
proxy-batch-progress = Пакет прокси предпросмотра
proxy-batch-waiting = Ожидание
proxy-batch-working = Поток { $stream } · Обработано кадров: { $frames }
proxy-batch-ready = Готово · Видеопотоков: { $count }
proxy-batch-partial = Частично · Прокси-потоков: { $ready } · Исходных потоков: { $original }
proxy-batch-skipped = Пропущено · источник изменён
proxy-batch-not-started = Не запущено · пакет остановлен
proxy-batch-running = Пакет прокси обрабатывается.
proxy-batch-finished = Обработка пакета прокси завершена.
proxy-batch-dismiss = Убрать отчёт о пакете прокси
proxy-batch-hide = Скрыть пакет прокси

# Reviewed offline caption generation
cap-generate = Создать субтитры
cap-generate-title = Автоматические субтитры
cap-generate-setup = Выберите существующие файлы моделей small-q8 и Silero VAD или явно загрузите поддерживаемую пару ниже.

# Explicit optional model setup; opening the window never starts a download.
cap-model-download-open = Загрузить поддерживаемые модели…
cap-model-download-title = Необязательная настройка моделей
cap-model-download-review = Два закреплённых файла, около 253,1 МиБ, от указанных ниже издателей. Их карточки моделей указывают лицензию MIT. Кнопка «Загрузить» начинает передачу; распознавание остаётся локальным. Модели не включены в комплект.
cap-model-download-file = { $name } · { $bytes } байт
cap-model-download-hash = SHA-256: { $hash }
cap-model-download-destination-note = Выберите локальную родительскую папку. В ней будет создана новая папка caption-models-small-q8; существующие файлы и папки не заменяются.
cap-model-download-choose = Выбрать папку назначения…
cap-model-download-destination = Назначение: { $path }
cap-model-download-windows = Загрузка моделей пока доступна только в Windows. Существующие файлы моделей по-прежнему можно выбрать.
cap-model-download-start = Загрузить и выбрать для этого сеанса
cap-model-download-cancel = Отменить загрузку
cap-model-download-close = Закрыть настройку моделей
cap-model-download-progress = Получено { $done } из { $total } байт
cap-model-download-cancelling = Отмена… Новая загрузка будет доступна после завершения текущего соединения и фонового задания.
cap-model-download-cancelled = Загрузка отменена. Модели не выбраны.
cap-model-download-saved = Модели проверены и сохранены, но не выбраны: настройка закрыта или отменена либо выбор моделей изменился. Сохранённые файлы можно выбрать выше.
cap-model-download-selected = Модели проверены и выбраны для этого сеанса. Распознавание начнётся только после нажатия «Начать распознавание».
cap-model-download-failed = Не удалось загрузить модели. Существующие файлы и текущий выбор моделей сохранены.
cap-model-download-network-error = Ответ или перенаправление издателя отклонены. Допускаются только поддерживаемые источники HTTPS.
cap-model-download-timeout = Превышено время передачи моделей. Можно начать новую загрузку.
cap-model-download-folder-error = Выберите доступную папку на локальном диске без ссылок и перенаправленных родительских папок.
cap-model-download-stage-error = Временная папка загрузки неожиданно изменилась. Неизвестные файлы сохранены.
cap-model-download-collision = Папка назначения уже существует. Выберите другую родительскую папку или существующие файлы моделей.
cap-model-download-integrity-error = Размер или SHA-256 полученного файла не совпадают с поддерживаемыми значениями. Пара моделей не опубликована.
bgr-model-title = Модель удаления фона
bgr-model-review = Для удаления фона используется модель Robust Video Matting (MobileNetV3): один закреплённый файл размером около 14,3 МиБ от издателя на GitHub под лицензией GPL-3.0. Она работает локально; ничего не отправляется в сеть. Модель не входит в комплект: скачайте её здесь или выберите имеющуюся копию.
bgr-model-license = Лицензия (GPL-3.0)
bgr-model-file = { $name } · { $bytes } байт
bgr-model-hash = SHA-256: { $hash }
bgr-model-none = Модель ещё не настроена.
bgr-model-checking = Проверяется { $path }…
bgr-model-ready = Готово: { $path }
bgr-model-invalid = Настроенный файл модели больше нельзя использовать ({ $reason }): { $path }
bgr-model-forget = Больше не использовать этот файл
bgr-model-select-existing = Выбрать имеющийся файл модели…
bgr-model-destination-note = Или скачайте её: выберите локальную родительскую папку. В ней будет создана новая папка background-removal-rvm-mobilenetv3; существующие файлы и папки никогда не заменяются.
bgr-model-choose-folder = Выбрать папку назначения…
bgr-model-destination = Назначение: { $path }
bgr-model-windows = Скачивание модели пока доступно только в Windows. Имеющийся файл модели по-прежнему можно выбрать.
bgr-model-start = Скачать и использовать
bgr-model-cancel = Отменить скачивание
bgr-model-progress = Получено { $done } / { $total } байт
bgr-model-cancelling = Отмена… Новое скачивание начнётся только после закрытия текущего соединения.
bgr-model-cancelled = Скачивание отменено. Настройка модели не изменена.
bgr-model-saved = Модель проверена и сохранена, но не настроена, так как скачивание было отменено или окно настройки закрыто: { $path }
bgr-model-selected = Модель проверена и настроена: { $path }
bgr-model-select-failed = Этот файл не является поддерживаемой моделью: { $reason }
bgr-model-missing = файл не существует или не является обычным файлом
bgr-model-wrong-size = размер файла { $bytes } байт вместо { $expected }
bgr-model-wrong-content = его содержимое не совпадает с контрольной суммой SHA-256 поддерживаемой модели
bgr-model-unreadable = не удаётся прочитать файл: { $error }
bgr-model-network-error = Ответ или перенаправление издателя отклонены. Принимаются только поддерживаемые источники HTTPS.
bgr-model-timeout = Достигнут лимит времени передачи модели. Можно начать новое скачивание.
bgr-model-folder-error = Выберите доступную локальную папку на диске без ссылок и перенаправленных родительских папок.
bgr-model-stage-error = Временная папка скачивания неожиданно изменилась. Неизвестные файлы сохранены.
bgr-model-collision = Папка назначения уже существует. Выберите другую родительскую папку или имеющийся файл модели.
bgr-model-integrity-error = Полученный файл не совпадает с поддерживаемым размером или SHA-256. Ничего не сохранено.
bgr-model-failed = Не удалось скачать модель. Имеющиеся файлы и настройка модели сохранены.
visual-fx-background-removal = Удаление фона
visual-fx-background-removal-hint = Оставляет людей и убирает всё, что за ними, без хромакея.
fx-bgr-mask = Маска
fx-bgr-edge = Край
fx-bgr-status-no-model = Модель удаления фона не настроена.
fx-bgr-status-no-cache = Для удаления фона нужен дисковый кэш. Задайте размер дискового кэша в разделе «Настройки > Производительность».
fx-bgr-status-unavailable = Видео клипа ещё не готово.
fx-bgr-status-waiting = Маска скоро будет рассчитана.
fx-bgr-status-running = Маска рассчитывается…
fx-bgr-status-ready = Маска готова.
fx-bgr-status-failed = Не удалось рассчитать маску: { $reason }
fx-bgr-cancel = Отменить расчёт маски
fx-bgr-retry = Рассчитать маску снова
fx-bgr-failure-budget = Размер дискового кэша слишком мал для этой маски.
fx-bgr-failure-cancelled = Отменено.
fx-bgr-failure-busy = Медиафайл или кэш тем временем изменились; попробуйте снова.
fx-bgr-failure-worker = Анализ неожиданно прервался.
bgr-preview-analysing = Удаление фона: маски рассчитываются ({ $percent } %). До этого клип показывается с фоном.
bgr-preview-missing = Удаление фона: маска отсутствует, поэтому клип показывается с фоном.
cap-generate-choose-model = Выбрать речевую модель…
cap-generate-choose-vad = Выбрать модель VAD…
cap-generate-model = Речевая модель
cap-generate-vad = Модель VAD
cap-generate-not-configured = Не выбрано
cap-generate-source-limit = Выберите один незаблокированный клип с привязанным моно- или стереопотоком. Полный источник может длиться до 10 минут; выбранный фрагмент должен укладываться в предел выбранного профиля модели.
cap-generate-complete-limit = Полностью декодированный источник превышает 10 минут.
cap-generate-request-limit = Выбранный аудиофрагмент превышает 60 секунд.
cap-generate-audio-stream = Аудиопоток (индекс в файле)
cap-generate-language = Язык распознавания
cap-generate-en = Английский
cap-generate-de = Немецкий
cap-generate-cancel = Отменить создание
cap-generate-apply = Применить проверенные субтитры
cap-generate-review = Проверить субтитры
cap-generate-include = Включить субтитр
cap-generate-edit-text = Черновой текст субтитра
cap-generate-empty = Речевые субтитры не получены.
cap-generate-preparing = Подготовка исходного аудио…
cap-generate-starting = Загрузка речевых моделей…
cap-generate-recognizing = Распознавание речи…
cap-generate-cancelling = Отмена и ожидание завершения распознавания…
cap-generate-cancelled = Создание отменено.
cap-generate-stale = Источник или контекст редактирования изменился. Создайте новый черновик.
cap-generate-failed = Не удалось создать субтитры.
cap-generate-applied = Проверенные субтитры добавлены. Имеющиеся субтитры сохранены.
cap-generate-invalid-cues = Каждый включённый субтитр должен находиться в выбранном клипе, длиться не менее 1 мс и содержать текст. Предел: 4096 субтитров, 64 КиБ на субтитр и 1 МиБ текста всего.

cap-generate-start = Начать распознавание
cap-generate-original-source = Анализируется исходный звук до громкости, отключения звука и аудиоэффектов.
cap-generate-runtime-missing = Проверенная программа распознавания недоступна. Используйте полный пакет приложения.
cap-generate-model-mismatch = Выбранные файлы не соответствуют поддерживаемым моделям small-q8 и Silero VAD.

# Explicit clip-bound audio stream selection.
prop-audio-stream = Аудиопоток
prop-audio-stream-option = Поток { $index } · { $channels } кан. · { $rate } Гц
prop-audio-stream-missing = Поток { $index } недоступен
prop-audio-stream-help = Меняет воспроизведение, экспорт и последующее создание субтитров. Существующие субтитры не меняются.
prop-audio-stream-unsupported = Можно выбрать только моно- или стереопоток с допустимой частотой дискретизации.
prop-audio-stream-unavailable = Выбор потока недоступен для этого источника или заблокированного клипа.
prop-audio-stream-stale = Источник изменился. Откройте меню аудиопотока снова.

## Reviewed audio alignment
align-audio = Выровнять звук
align-audio-help = Выберите два клипа с обычной скоростью и моно- или стереозвуком, выделив в каждом источнике от 3 до 60 секунд. Каждый полный источник должен быть не длиннее 600 секунд. Перед анализом подтвердите аудиопотоки.
align-audio-batch-help = Выберите один опорный клип и до { $max } клипов для перемещения. Используйте моно- или стереоклипы с обычной скоростью и выбранными отрезками по 3–60 секунд из источников не длиннее 600 секунд. Подтвердите показанные аудиопотоки. Все выбранные целевые клипы должны быть допустимы; иначе изменения не применяются ни к одному.
align-audio-audition-target = Отрезок предпрослушивания { $index }: { $name }
align-audio-batch-audition-help = Выберите отрезок предпрослушивания целевого клипа, затем сравните полное исходное или выровненное сведение. Выбор другого клипа останавливает текущее предпрослушивание.
align-audio-reference = Опорный клип
align-audio-target = Перемещаемый клип
align-audio-confirm-streams = Подтверждаю показанные аудиопотоки и их индексы в файле
align-audio-analyze = Анализировать
align-audio-cancel = Отмена
align-audio-original = Слушать оригинал
align-audio-aligned = Слушать выравнивание
align-audio-stop = Остановить прослушивание
align-audio-apply = Применить выравнивание
align-audio-idle = Выберите опорный и перемещаемый клипы, затем подтвердите их аудиопотоки.
align-audio-analyzing = Анализ исходного звука…
align-audio-cancelling = Остановка анализа и прослушивания…
align-audio-cancelled = Отменено. Новая работа начнётся после завершения текущей обработки.
align-audio-stale = Источник или состояние редактора изменились. Повторите анализ.
align-audio-failed = Не удалось завершить операцию.
align-audio-ready = Выравнивание готово к проверке.
align-audio-applied = Выравнивание применено.
align-audio-offset = Предлагаемый сдвиг
align-audio-similarity = Сходство
align-audio-margin = Отрыв от других сдвигов
align-audio-overlap = Совпадающее перекрытие
align-audio-audition-help = Сравнивается только звук, не более 10 секунд. Исходное изображение и сохранённая позиция воспроизведения не меняются. Сходство и отрыв не являются вероятностями.
align-audio-details = Технические сведения

# Timed screen/camera layouts
timed-layout-title = Макеты по времени
timed-layout-help = Выберите экран и камеру, затем проверьте редактируемую последовательность макетов. Скрытые изображения сохраняют звук.
timed-layout-screen = Экран
timed-layout-camera = Камера
timed-layout-camera-missing = Файл камеры отсутствует. Переподключите его или проверьте макет только с экраном.
timed-layout-review-screen-only = Проверить запасной макет только с экраном
timed-layout-screen-only-help = Этот черновик использует экран на всём интервале макета. При применении изменяется только макет. Переподключите файл камеры, чтобы восстановить её изображение и звук, если он сохранён в файле.
timed-layout-review = Проверить выбранную пару
timed-layout-add = Добавить смену макета у указателя
timed-layout-segments = Смены макета
timed-layout-start = Начало последовательности
timed-layout-end = Конец последовательности
timed-layout-boundary = Время смены
timed-layout-preset = Шаблон макета
timed-layout-transition = Длительность перехода
timed-layout-limited = Переход ограничен следующей сменой или концом последовательности.
timed-layout-aspect = Формат макета
timed-layout-aspect-canvas = Холст проекта
timed-layout-preserve = Сохранить текущую форму
timed-layout-rounded = Скруглённый прямоугольник
timed-layout-shape-whole = Форма камеры действует на весь клип камеры, включая время вне последовательности.
timed-layout-overrides = Настройки
timed-layout-position = Смещение позиции (холст)
timed-layout-stale = Черновик устарел. Проверьте выбранную пару заново.
timed-layout-source = Выберите два доступных видеоисточника.
timed-layout-locked = Разблокируйте обе дорожки и содержащую группу.
timed-layout-detach = Отсоединить рецепт макета
timed-layout-detach-help = Удаляются только метаданные макета. Созданные ключевые кадры остаются для ручного редактирования.
timed-layout-preview = Предпросмотр черновика
timed-layout-preview-time = Время предпросмотра
timed-layout-pip = Картинка в картинке
timed-layout-side-by-side = Рядом
timed-layout-top-bottom = Сверху и снизу
timed-layout-screen-only = Только экран
timed-layout-camera-only = Только камера

timed-layout-error-same = Экран и камера должны быть разными клипами.
timed-layout-error-order = Поместите камеру на дорожку выше экрана или поменяйте роли.
timed-layout-error-overlap = У выбранных клипов нет общего видимого интервала.
timed-layout-error-range = Границы макета должны находиться внутри обоих клипов.
timed-layout-error-options = Неверная область, обрезка или смещение макета.
timed-layout-error-animation = Ручная анимация, вращение или другое управление геометрией конфликтует с макетом.
timed-layout-error-recipe = Рецепт больше не соответствует клипам. Отсоедините метаданные, сохранив ключевые кадры; отсутствующий партнёр автоматически не заменяется.

# Explicit local automation session and output grants.
automation-title = Локальная автоматизация
automation-off = Автоматизация выключена
automation-help = Предоставьте текущий проект одному доверенному локальному клиенту для просмотра и разрешённых правок, включая текст субтитров. Дополнительные файлы и однократная запись области требуют явного разрешения.
automation-share = Предоставить доступ к проекту
automation-disable = Выключить автоматизацию
automation-waiting = Ожидание аутентифицированного клиента
automation-connected = Клиент подключён
automation-retiring = Завершение активной работы…
automation-connection = Подключение
automation-copy-connection = Копировать подключение
automation-secret = Секрет сеанса
automation-reveal = Показать секрет
automation-hide = Скрыть секрет
automation-copy-secret = Копировать секрет
automation-secret-hidden = Секрет скрыт
automation-secret-help = Не раскрывайте этот секрет. Выключение автоматизации делает его недействительным. Закрытие окна оставляет сеанс активным.
automation-targets = Разрешённые назначения
automation-grant-help = Выберите новый файл. Разрешение действует только для этого точного назначения; существующие файлы не перезаписываются.
automation-save-target = Копия проекта
automation-export-target = Экспорт MP4
automation-grant-save = Выбрать место сохранения проекта…
automation-grant-export = Выбрать место экспорта…
automation-no-target = Назначение не разрешено
automation-export-profile = Экспорт: весь корневой проект, текущий холст и частота кадров, MP4 H.264/AAC.
automation-last-command = Последняя команда
automation-error = Подробности
automation-close = Закрыть окно
automation-edit = Автоматизированное изменение
automation-job = Последнее задание
automation-cancel-job = Отменить задание
automation-enable-failed = Не удалось запустить локальную автоматизацию.

# Explicit approval of exact automation inputs.
automation-inputs = Разрешённые входные файлы
automation-input-help = Выберите проект или медиафайлы, затем проверьте и разрешите все файлы в списке. Сам выбор не открывает и не импортирует их.
automation-project-dirty-help = Перед открытием разрешённого проекта сохраните или отмените текущие изменения обычными средствами проекта. Автоматизация не может отменить их за вас.
automation-project-input = Проект для открытия
automation-media-input = Медиафайлы для импорта
automation-no-input = Входные файлы не разрешены
automation-choose-project = Выбрать проект для открытия…
automation-choose-media = Выбрать медиафайлы для импорта…
automation-pending-input = Проверка доступа к файлам
automation-pending-help = Разрешение даёт этому сеансу право читать все файлы ниже. Клиент всё равно должен отдельно запросить открытие или импорт.
automation-approve-input = Разрешить все файлы в списке
automation-cancel-input = Отменить разрешение файлов
automation-input-lifetime = Разрешённые файлы ресурсов защищены от изменения и удаления до закрытия приложения, даже после отключения автоматизации. Сопутствующие файлы не загружаются автоматически.
automation-input-resource = Ресурс проекта
automation-input-cursor-data = Записанные данные указателя

# Root-time HTML training authoring and player.
training-title = Обучение в HTML
training-add-question = Добавить вопрос у курсора
training-add-hotspot = Добавить активную область у курсора
training-questions = Вопросы
training-hotspots = Области навигации
training-new-question = Новый вопрос
training-new-hotspot = Новая область
training-prompt = Текст вопроса
training-choice = Вариант
training-correct-choice = Правильный вариант
training-correct = Правильно
training-add-choice = Добавить вариант
training-remove-choice = Удалить вариант
training-feedback-correct = Отзыв при правильном ответе
training-feedback-incorrect = Отзыв при неправильном ответе
training-label = Подпись области
training-time = Время вопроса
training-start = Начало
training-end = Конец
training-target = Время перехода
training-rectangle = Прямоугольник в видео (0–1)
training-x = X
training-y = Y
training-width = Ширина
training-height = Высота
training-threshold = Порог прохождения
training-preview = Схема расположения (без видео)
training-preview-time = Время предпросмотра
training-up = Вверх
training-down = Вниз
training-delete = Удалить элемент
training-apply = Применить обучение
training-cancel = Отменить обучение
training-help = Вопросы и навигация предназначены только для экспорта HTML. Время закреплено в основной композиции; правки клипов его не сдвигают. Все основные дорожки должны быть разблокированы.
training-stale = Проект, выбор или состояние редактирования изменились. Отмените и заново откройте редактор.
training-invalid = Исправьте неверные поля перед применением.
training-outside = Некоторые моменты находятся за пределами проекта. Метаданные можно применить, но перед экспортом HTML нужно исправить время.
training-question-type = Тип вопроса
training-type-single = Один ответ
training-type-multiple = Несколько ответов
training-type-true-false = Верно/Неверно
training-weight = Баллы
training-true = Верно
training-false = Неверно
training-multiple-help = Правильные ответы: отметьте каждый правильный вариант. Баллы начисляются только при точном совпадении выбора.
training-needs-correct = Отметьте хотя бы один правильный ответ.
html-player-training = Обучение
html-player-questions = Вопросы
html-player-navigation = Навигация
html-player-submit-answer = Отправить ответ
html-player-continue-video = Продолжить видео
html-player-restart-attempt = Начать заново
html-player-correct = Правильно
html-player-incorrect = Неправильно
html-player-unanswered = Нет ответа
html-player-answered = Ответ дан
html-player-completed = Завершено
html-player-incomplete = Не завершено
html-player-passed = Пройдено
html-player-failed = Не пройдено
html-player-score = Баллы
html-player-answer-progress = Ответы
html-player-select-answer = Выберите ответ перед отправкой.
html-player-no-hotspots = В этот момент нет областей навигации.
html-player-training-unavailable = Для интерактивного обучения нужен JavaScript в этом браузере.
html-player-training-usage = Ответы остаются в этой вкладке. Перезапуск очищает попытку. Кнопки навигации сохраняют состояние воспроизведения. Используйте вид страницы для вопросов и областей; встроенный полноэкранный режим видео может скрыть их.
html-player-true = Верно
html-player-false = Неверно
html-player-select-all = Выберите все правильные ответы.
export-html-training-invalid = Исправьте вопросы или время областей перед экспортом HTML.
export-html-training-range = Видимая область навигации ведёт за пределы диапазона экспорта.
export-html-training-time = Время обучения нельзя безопасно представить в HTML-плеере.

# Explicit SCORM 1.2 delivery and LMS session messages.
export-delivery-scorm12 = SCORM 1.2 (Предварительная версия)
export-scorm-profile = Предварительная версия SCORM 1.2 с одним SCO для загрузки в LMS. Без LMS доступна практика без учёта результатов. SCORM 2004 не поддерживается; сертификация не заявляется.
html-scorm-title = Учёт результатов в LMS
html-scorm-help = Предварительная версия: соответствие вспомогательных управляющих XML-файлов требованиям и совместимость с реальными LMS ещё не проверены. Явная замена перезаписывает ранее сохранённые результаты этой локальной попыткой.
html-scorm-retry = Повторить сохранение
html-scorm-exit = Сохранить и завершить
html-scorm-practice = Продолжить без учёта
html-scorm-replace = Перезаписать сохранённые результаты этой попыткой
html-scorm-restart = Начать практику заново
export-scorm-title = Заголовок содержит символы, которые невозможно представить в XML 1.0.
export-scorm-size = SCORM 1.2 требует пакет ZIP32 размером менее 4 ГиБ, включая все файлы и метаданные архива.
html-scorm-saved = Результаты сохранены.
html-scorm-save-failed = Не удалось сохранить результаты. Повторите сохранение явно.
html-scorm-finished = Сеанс LMS завершён.
html-scorm-finish-unsaved = Сеанс LMS завершён с несохранёнными результатами.
html-scorm-finish-failed = Не удалось завершить сеанс LMS.
html-scorm-practice-unsaved = Практика без учёта; предыдущие результаты не сохранены.
html-scorm-untracked-practice = Практика без учёта результатов.
html-scorm-relaunch-required = Запустите материал заново из LMS, чтобы начать сеанс с учётом результатов.
html-scorm-resume-conflict = Сохранённые результаты недействительны или относятся к другому экспорту. Выберите практику без учёта либо явно перезапишите результаты этой локальной попыткой.
html-scorm-api-unavailable = API LMS не найден. Результаты этой практики не учитываются.
html-scorm-initialize-failed = Не удалось начать сеанс LMS. Результаты этой практики не учитываются.
html-scorm-read-only-mode = Режим просмотра или повторения LMS: практика без учёта результатов.
html-scorm-video-metadata = Ожидание метаданных видео.
html-scorm-read-failed = Не удалось прочитать результаты из LMS. Результаты этой практики не учитываются.

html-scorm-training-help = Проверяйте сохранение прогресса по статусу учебной платформы ниже. «Начать практику заново» завершает отслеживание перед очисткой локальной попытки. Используйте вид страницы для вопросов и активных областей; встроенный полноэкранный режим видео может скрыть их.

# Embedded static SVG artwork.
svg-import-title = Импортировать SVG-графику
svg-artwork = SVG-графика
svg-import-unavailable = В текущем состоянии редактирования нельзя вставить SVG-графику. Завершите активную операцию и выберите незаблокированную композицию.
svg-import-size-limit = Выберите обычный SVG-файл размером не более 2 МиБ.
svg-import-read-error = Не удалось прочитать SVG-файл: { $details }
svg-import-invalid = Этот SVG выходит за пределы поддерживаемого статического подмножества или содержит ошибки: { $details }
svg-import-time-limit = На шкале времени недостаточно представимого времени для статичного SVG-клипа.
svg-colors = Цвета SVG
svg-colors-help = Сплошную заливку и обводку каждой фигуры можно менять независимо. Сброс возвращает импортированный цвет; непрозрачность краски сохраняется.
svg-paint-fill = Фигура { $number }: заливка
svg-paint-stroke = Фигура { $number }: обводка
svg-original-color = Импортированный цвет: { $color }
svg-reset-color = Сбросить

# Embedded Lottie shape animation.
lottie-import-title = Импортировать анимацию Lottie
lottie-artwork = Анимация Lottie
lottie-import-unavailable = В текущем состоянии редактирования нельзя вставить Lottie. Завершите активную операцию и выберите незаблокированную композицию.
lottie-import-size-limit = Выберите обычный JSON-файл Lottie размером не более 2 МиБ; поддерживаемые пакеты dotLottie v2 с одной анимацией могут быть размером не более 8 МиБ.
lottie-import-read-error = Не удалось прочитать JSON-файл Lottie: { $details }
lottie-import-invalid = Этот файл Lottie выходит за пределы поддерживаемой анимации фигур или содержит ошибки: { $details }
lottie-import-time-limit = На шкале времени недостаточно представимого времени для анимации Lottie.
lottie-colors = Цвета Lottie
lottie-import-help = Встроенная анимация фигур использует исходную длительность без автоматического повтора. Принимаются JSON и поддерживаемые пакеты dotLottie v2 ровно с одной анимацией; внешние ресурсы, темы и конечные автоматы не поддерживаются.
lottie-paint-fill = Слой { $layer }, фигура { $number }: заливка
lottie-paint-stroke = Слой { $layer }, фигура { $number }: обводка


# Screenshot tutorial authoring
tutorial-title = Создать урок из снимков экрана
tutorial-help = Расположите до 32 снимков экрана как редактируемые клипы. Подписи, области внимания и метки щелчков необязательны. Файлы изображений остаются внешними. Время задаётся в миллисекундах.
tutorial-add = Добавить снимки экрана…
tutorial-steps = Шаги
tutorial-duration = Длительность шага
tutorial-label = Подпись
tutorial-focus = Выделить область внимания
tutorial-x = X
tutorial-y = Y
tutorial-width = Ширина
tutorial-height = Высота
tutorial-click = Показать метку щелчка
tutorial-click-time = Время щелчка в шаге
tutorial-transition = Переход к следующему шагу
tutorial-cut = Склейка
tutorial-dissolve = Наплыв
tutorial-dissolve-time = Длительность наплыва
tutorial-effective-dissolve = Фактический наплыв в предпросмотре
tutorial-last-cut = У последнего шага нет исходящего перехода.
tutorial-preview = Предпросмотр урока
tutorial-preview-time = Время предпросмотра
tutorial-total = Общая длительность
tutorial-placement = Вставить на новых дорожках с
tutorial-up = Переместить раньше
tutorial-down = Переместить позже
tutorial-remove = Удалить шаг
tutorial-insert = Вставить урок
tutorial-close = Закрыть
tutorial-loading = Чтение снимков экрана…
tutorial-empty = Добавьте файлы PNG, JPEG или BMP и проверьте их порядок.
tutorial-stale = Документ или контекст редактирования изменился. Закройте этот черновик и откройте новый урок.
tutorial-error = Не удалось создать урок: { $details }
tutorial-cancelled = Загрузка снимков экрана отменена.
tutorial-unavailable = Уроки из снимков экрана недоступны в текущем контексте редактирования.

# Custom color effect review
custom-color-title = Пользовательский цветовой эффект
custom-color-import = Импортировать пакет эффекта…
custom-color-enabled = Эффект включён
custom-color-defaults = Сбросить параметры
custom-color-remove = Удалить эффект
custom-color-preview = Предпросмотр эффекта
custom-color-pause = Для предпросмотра остановитесь на видимом кадре выбранного клипа.


# Explicit one-shot automation recording
automation-session-help = Предоставьте текущий проект и его открытые ресурсы одному локальному клиенту. Другие файлы требуют явного разрешения. В Windows для записи нужно отдельное одноразовое разрешение ниже.
automation-recording-title = Одноразовая запись экрана
automation-recording-help = Выберите область и папку, затем разрешите одну запись. После этого её может запустить только аутентифицированный клиент. Только видео, 30 кадров/с, отсчёт 3 секунды; без звука и веб-камеры.
automation-recording-lifetime = Отключение клиента или автоматизации безопасно останавливает её активную запись. Закрытие этого окна не отключает сеанс. Разрешение не сохраняется для будущих сеансов.
automation-recording-region = Выбранная область экрана
automation-recording-choose-region = Выбрать область записи…
automation-recording-directory = Папка управляемых записей
automation-recording-choose-directory = Выбрать папку записи…
automation-recording-none = Не выбрано
automation-recording-managed = В этой папке сохраняются пронумерованные управляемые записи. Движения курсора и щелчки сохраняются вместе с видео.
automation-recording-approve = Разрешить один раз
automation-recording-approved = Одна запись разрешена; ожидание запроса клиента.
automation-recording-cancel = Отозвать разрешение на запись
automation-recording-active = Запись через автоматизацию
automation-recording-queued = Запрос записи в очереди
automation-recording-countdown = Отсчёт перед записью
automation-recording-starting = Запуск записи…
automation-recording-recording = Идёт запись
automation-recording-paused = Запись приостановлена
automation-recording-retiring = Остановка и завершение записи…
automation-recording-importing = Импорт записи…
automation-recording-completed = Запись завершена
automation-recording-failed = Ошибка записи
automation-recording-recoverable = Запись требует восстановления
automation-recording-cancelled = Запись отменена

recorder-mic-test-start = Проверить микрофон
recorder-mic-test-stop = Остановить проверку
recorder-mic-test-opening = Открытие микрофона…
recorder-mic-test-stopping = Остановка проверки микрофона…
recorder-mic-test-help = Показывает текущий уровень сигнала выбранного микрофона.
recorder-mic-test-level = Уровень входа { $db } дБ
recorder-mic-test-error = Ошибка проверки микрофона — { $details }
recorder-mic-test-before-recording = Остановите проверку микрофона перед записью.

scene-package-title = Scene Package с записью
scene-package-private = Закрытый технический формат: recording-basic-1. Экспортируется зафиксированная корневая композиция, а не проект или пакет исходных материалов.
scene-package-prepare = Подготовить запись
scene-package-publish = Подтвердить и создать пакет
scene-package-idle = Выберите хранилище рендеров, затем подготовьте запись.
scene-package-preparing = Подготовка полной записи…
scene-package-publishing = Создание пакета…
scene-package-cancelled = Отменено. Перед повторным запуском дождитесь завершения фонового процесса.
scene-package-stale = Исходный документ или выделение изменились. Закройте эту проверку и откройте её снова.
scene-package-ready = Запись подготовлена. Проверьте изображение, звук и заявления для отправки.
scene-package-reused = Проверенная сохранённая запись использована повторно без перекодирования.
scene-package-saved = Пакет создан.
scene-package-failed = Операция завершилась ошибкой. Существующие файлы сохранены.
scene-package-worker-failed = Фоновый процесс подготовки записи неожиданно завершился.
scene-package-render = Зафиксированный рендер
scene-package-store-note = Выберите постоянную папку, которую вы контролируете. Для неизменённого зафиксированного содержимого повторно используется сохранённый MP4, в том числе после повторного открытия проекта. Если известная запись отсутствует или изменена, операция отклоняется; такие записи никогда не заменяются без уведомления.
scene-package-store = Выбрать хранилище рендеров…
scene-package-initialize = Инициализировать выбранную пустую папку как новое хранилище рендеров
scene-package-marked = Использовать отмеченный диапазон корневой шкалы времени
scene-package-codec = Оригинальные материалы · текущий холст и частота кадров · H264/AAC, 48 kHz, стерео · встроенные в изображение субтитры · главы в манифесте
scene-package-outgoing = Отправляемая запись и главы
scene-package-inventory = Состав: manifest.json, media/recording.mp4 и текст лицензии, только если он прикреплён. Без оригиналов, файла проекта, транскрипта и журналов ввода.
scene-package-preview = Проверить изображение и звук
scene-package-play = Воспроизвести для проверки
scene-package-pause = Приостановить проверку
scene-package-position = Позиция проверки
scene-package-sound = Включить звук для этой проверки
scene-package-silent = Проверять без звука
scene-package-destination = Место сохранения нового пакета — существующие файлы не перезаписываются
scene-package-choose-output = Выбрать место сохранения пакета…
scene-package-name = Название пакета (необязательно)
scene-package-language = Код языка речи (необязательно, например de или en)
scene-package-rights = Права и приложенная лицензия
scene-package-rights-note = Это ваши заявления. Разрешение распространять отрендеренную запись отдельным файлом отличается от разрешения редактировать, рендерить или публиковать её исходные материалы.
scene-package-redistributable = Я разрешаю распространять отрендеренную запись отдельным файлом
scene-package-license = Идентификатор лицензии или undeclared
scene-package-source = Источник сведений о правах
scene-package-attribution = Указание авторства (необязательно)
scene-package-license-attach = Прикрепить следующий текст лицензии в UTF8
scene-package-license-text = Точный отправляемый текст лицензии (до 1 MiB)
scene-package-declarations = Заявления о происхождении и раскрытии информации
scene-package-provenance-note = По умолчанию происхождение неизвестно, а раскрытие информации не проверено. Имена, способы записи и хеши файлов не подтверждают происхождение. Приведённые ниже заявления приписываются вам и не удостоверяются приложением.
scene-package-unknown = Происхождение неизвестно
scene-package-nonsynthetic = Я заявляю, что эта запись не является синтетической
scene-package-synthetic = Я заявляю о наличии синтетического содержимого в этой записи
scene-package-declarer = Имя пользователя, делающего заявление
scene-package-confirmer = Имя человека, подтверждающего сведения об ИИ
scene-package-confirmer-required = Пакет указывает части записи, созданные ИИ, и того, кто это подтверждает. Введите своё имя, чтобы создать пакет.
scene-package-reason = Код причины синтетического содержимого (строчные буквы и дефисы)
scene-package-deepfake = Решение о маркировке дипфейка
scene-package-genai = Решение о раскрытии использования генеративного ИИ на YouTube
scene-package-unreviewed = Не проверено
scene-package-yes = Да
scene-package-no = Нет
scene-package-reviewer = Имя проверяющего пользователя
scene-package-reviewed = Я проверил(а) эту отправляемую запись, её состав и свои заявления.

# Session-only shotlist metadata guide.
shotlist-title = Список съёмки…
shotlist-session-note = Приватный справочник метаданных на эту сессию. Проект, медиа и история отмены не меняются.
shotlist-choose = Выбрать пакет…
shotlist-analyze = Проверить пакет
shotlist-confirm = Принять список
shotlist-idle = Выберите пакет и проверьте его.
shotlist-analyzing = Проверка метаданных, архива и хешей файлов…
shotlist-verifying = Повторная проверка удерживаемого пакета перед принятием…
shotlist-ready = Проверьте список и изменения перед принятием.
shotlist-cancelled = Отменено. Предыдущий список сохранён.
shotlist-stale = Редактор или выделение изменились. Повторите проверку.
shotlist-no-change = Изменений нет. Сохранены прежний пакет и выбор кадра.
shotlist-adopted = Список принят на эту сессию.
shotlist-refused = Пакет или обновление отклонены. Предыдущий список сохранён.
shotlist-progress = Файлы { $files }/{ $total } · байты { $bytes }/{ $all }
shotlist-candidate = Предлагаемый список
shotlist-separate = Для этого проекта будет отдельный список. Прежние сохранятся.
shotlist-update-summary = Добавлено { $added } · удалено { $removed } · пересмотрено { $revised } · изменений оформления { $presentation }
shotlist-update-details = Подробности обновления
shotlist-canvas-change = Целевой холст изменён; привязки существующих дублей остались бы прежними.
shotlist-forget = Закрыть этот список сессии
shotlist-report = Отчёт проверки
shotlist-accepted = Принято профилем метаданных.
shotlist-unperformed = Не выполнено:
shotlist-guide-empty = В этом списке нет кадров.
shotlist-guide-previous = Предыдущий кадр
shotlist-guide-next = Следующий кадр
shotlist-guide-position = Кадр { $position } из { $total }
shotlist-guide-canvas = Целевой холст: { $width } × { $height } · { $num }/{ $den } кадр/с · { $rate } Гц
shotlist-guide-media-ignored = Для медиа проверены только хеши. Они не декодируются и не отображаются.
shotlist-guide-scene = Сцена
shotlist-guide-shot-title = Название кадра
shotlist-guide-instruction = Указания для записи
shotlist-guide-narration = Текст телесуфлёра
shotlist-guide-target = Целевая длительность: { $seconds } с · { $ticks } фликов
shotlist-guide-reference-ignored = У кадра есть референсное изображение. Профиль shotlist-meta-1 его не показывает.

# Guided take-session panel. Recording is always an explicit controller action.
take-session-title = Сеанс дублей по плану
take-session-note = Данные сеанса хранятся в выбранной папке отдельно от истории отмены редактора. Отклонение дубля сохраняет исходные записи; номера дублей не используются повторно.
take-session-create = Создать папку сеанса…
take-session-open = Открыть папку сеанса…
take-session-update-guide = Обновить из текущего плана
take-session-prepare = Подготовить оставленные дубли
take-session-review = Проверить исходящий пакет
take-session-new-workspace = Новое рабочее пространство дубля
take-session-record-setup = Настроить запись…
take-session-record-note = Запись начинается только через элементы управления записью. Микрофон, камера, системный звук и клавиши остаются выключенными, пока вы явно не выберете их там.
take-session-open-take = Открыть редактируемый проект дубля
take-session-discard = Отклонить дубль
take-session-restore = Восстановить дубль
take-session-preferred = Предпочтительный дубль этого плана
take-session-rerender = Создать новый вариант в текущем формате
take-session-folder = Папка сеанса
take-session-identity = ID сеанса
take-session-no-session = Создайте или откройте папку сеанса для сохранения идентификаторов и истории дублей.
take-session-no-guide = Сначала выберите принятый список съёмочных планов.
take-session-guide = Текущий принятый список планов
take-session-package-id = ID пакета списка планов
take-session-project-ref = Ссылка на исходный проект
take-session-guide-revision = Ревизия списка планов
take-session-select-shot = Выбрать план
take-session-shot-id = ID плана
take-session-shot-revision = Ревизия плана
take-session-captured-revision = Ревизия плана на момент записи
take-session-workspace = Рабочее пространство дубля по плану
take-session-takes = Дубли сеанса
take-session-no-takes = Дублей нет. Само рабочее пространство не является записью.
take-session-row = Дубль { $number } · план { $shot } · { $id }
take-session-take-id = Неизменяемый ID дубля
take-session-number = Номер дубля: { $number }
take-session-kept = Оставлен
take-session-discarded = Отклонён — исключён из экспорта
take-session-finalizing = Завершение записи
take-session-recovery = Требуется восстановление
take-session-revised-binding = Этот дубль сохраняет прежнюю ревизию плана. Обновление списка не меняет его привязку.
take-session-removed-binding = Этого плана больше нет в списке. Дубль и его исходная привязка сохранены.
take-session-recorded-at = Начало записи
take-session-no-recorded-at = Время начала записи недоступно.
take-session-format = { $width } × { $height } · { $num }/{ $den } кадр/с · { $rate } Гц
take-session-opening = Открытие сеанса…
take-session-updating = Обновление снимка списка планов…
take-session-preparing = Подготовка версий оставленных дублей…
take-session-verifying = Проверка сохранённых исходящих медиа…
take-session-publishing = Публикация нового пакета…
take-session-retiring = Ожидание завершения запущенной работы…
take-session-progress = Завершено { $done }/{ $total }
take-session-outgoing = Проверка исходящих дублей
take-session-confirm = Подтвердить новый пакет
take-session-inventory-note = Передаются только оставленные отрендеренные дубли, manifest.json и указанные файлы лицензий. Исходные записи, редактируемые проекты и журналы исключены. Существующие файлы назначения никогда не заменяются.
take-session-mixed-formats = Повторно используемые версии сохраняют формат записи. Изменённое или явно заново отрендеренное содержимое использует текущий формат плана. Проверьте каждый формат ниже.
take-session-version = Версия содержимого: { $version }
take-session-reused = Повторное использование точных сохранённых байтов медиа
take-session-new-render = Новая отрендеренная версия содержимого
take-session-media-size = Длительность: { $ticks } flicks · { $bytes } байт
take-session-media-hash = SHA256 отрендеренных медиа
take-session-content-hash = Хеш содержимого дубля
take-session-preview = Проверить этот исходящий дубль
take-session-files = Указанные исходящие файлы
take-session-file-bytes = { $bytes } байт
take-session-reviewed = Я проверил все исходящие дубли, привязки, версии, форматы и свои заявления.
take-session-rights-note = Эти заявления относятся ко всем включённым отрендеренным дублям. Разрешение распространять отдельный файл отличается от разрешения редактировать, рендерить или публиковать его источники.
take-session-redistributable = Я разрешаю распространять включённые отрендеренные дубли как отдельные файлы
take-session-license-limit = Размер приложенного текста лицензии в UTF8 не должен превышать 1 MiB.
take-session-declarer-required = Для заявления о происхождении нужно имя пользователя, делающего заявление.
take-session-declarations-invalid = Проверьте права и происхождение: лицензия и источник сведений о правах не должны быть пустыми, код причины содержит только строчные латинские буквы, цифры и дефисы, а приложенный текст лицензии не должен быть пустым.
take-session-provenance = Заявления о происхождении исходящих медиа
take-session-unmarked-only = Следующее заявление относится только к дублям без маркировки в готовом файле.
take-session-provenance-note = По умолчанию происхождение неизвестно. Имена, способы записи и хеши файлов не подтверждают происхождение. Приложение не удостоверяет ваши явные заявления.
take-session-nonsynthetic = Я заявляю, что включённые дубли не являются синтетическими
take-session-synthetic = Я заявляю о наличии синтетического содержимого во включённых дублях

take-session-recording-active = Запись управляемого дубля

take-session-pending-title = Неопределённый результат предыдущей публикации
take-session-pending-note = Предыдущая попытка могла опубликовать пакет до прерывания. Отсутствие файлов не доказывает сбой. Сохраните предложенные версии консервативно, чтобы не использовать их идентификаторы повторно. Это не утверждение о доказанной публикации архива.
take-session-pending-ack = Я понимаю, что эти версии будут сохранены как возможно опубликованные.
take-session-pending-keep = Сохранить возможно опубликованные версии

take-session-recover-take = Восстановить дубль
take-session-confirm-recovery = Подтвердить сохранённый проект
take-session-recovery-note = При восстановлении сохраняются исходный номер дубля и время начала. Проверьте и сохраните его рабочий проект, прежде чем подтвердить восстановленную запись.
take-session-recovery-unavailable = Для этого дубля нет проверяемой связи с управляемой записью. Сохраните его файлы и проверьте рабочий проект или обычные варианты восстановления; для новой записи создайте другой дубль. Нельзя завершить эту запись резервирования, привязав другой проект.

# Explicit session-only speech model profiles.
cap-generate-profile = Профиль модели распознавания речи
cap-generate-profile-small = Small Q8
cap-generate-profile-turbo = Large v3 Turbo Q8
cap-generate-profile-limit = Выберите один незаблокированный клип с моно- или стереозвуком. Весь источник: до 10 минут. Выбранный участок источника: до { $seconds } секунд.
cap-generate-profile-session = Этот выбор действует только в текущем сеансе. При смене профиля сбрасываются выбранная модель речи и созданные предложения; выберите подходящий файл модели.
cap-generate-profile-setup = Выберите существующие файлы выбранной модели речи и Silero VAD. Перед распознаванием файлы проверяются; автоматическая загрузка и подмена модели не выполняются.
cap-generate-profile-small-download = Эта необязательная загрузка содержит только Small Q8 и Silero VAD. Для неё выберите Small Q8.
cap-generate-profile-mismatch = Выбранные файлы не соответствуют этому профилю модели речи и поддерживаемой модели Silero VAD.
cap-generate-turbo-request-limit = Для Large v3 Turbo Q8 и весь источник, и выбранный участок источника должны быть не длиннее 10 минут.
cap-generate-recognizing-part = Распознавание речи, часть { $part } из { $total }…
cap-generate-profile-limit-long = Выберите один незаблокированный клип с моно- или стереозвуком. Large v3 Turbo Q8 принимает источники длительностью до двух часов и распознаёт всё, что длиннее 10 минут, по частям.
cap-generate-long-limit = Полностью декодированный источник длиннее двух часов.

# Stored source transcripts (Stage A).
transcript-title = Транскрипты источников
transcript-open = Открыть транскрипты источников
transcript-save = Сохранить проверенный транскрипт источника
transcript-save-all = Сохраняются все проверенные строки, включая исключённые из субтитров. Сохранение завершает работу с черновиком; применение субтитров — отдельный выбор.
transcript-replace-title = Заменить существующий транскрипт источника?
transcript-replace-note = Будет заменена вся запись для этого источника и аудиопотока. Более короткий анализ также заменит прежний охват. Существующие субтитры и аудио не изменятся.
transcript-replace-confirm = Подтвердить замену транскрипта
transcript-search = Поиск по тексту транскрипта
transcript-empty = В проекте нет сохранённых транскриптов источников.
transcript-source = { $media } · аудиопоток { $stream }
transcript-coverage = Проанализированный диапазон: { $start } – { $end }
transcript-incoming-coverage = Новый диапазон анализа: { $start } – { $end }
transcript-gaps = Времена сегментов не являются границами слов. Неанализированные промежутки остаются неизвестными.
transcript-provenance = Происхождение анализа
transcript-verify = Проверить исходный файл
transcript-cancel-verify = Отменить проверку источника
transcript-verifying = Проверка источника…
transcript-verified = Исходный файл проверен
transcript-unverified = Источник не проверен · только чтение
transcript-unavailable = Источник отсутствует, изменён или не прошёл проверку. Сохранённый текст не изменён.
transcript-seek = Перейти к сегменту выбранного клипа
transcript-correct = Применить проверенный текст
transcript-reviewed = Проверенный текст
transcript-original = Исходный распознанный текст
transcript-refused = Изменение транскрипта отклонено. Проверьте источник, ограничения текста и текущее выделение.
transcript-readonly = Сохранённый текст доступен без моделей. Для перехода или исправления проверьте источник и выберите один подходящий незаблокированный клип.
transcript-clock-exact = Время источника: точные данные декодирования
transcript-clock-quantized = Время источника: согласованные квантованные метки
transcript-saved = Транскрипт источника сохранён

# Source-segment range preview and bounded audition
transcript-span-start = Задать начало диапазона
transcript-span-end = Задать конец диапазона
transcript-span-preview = Показать диапазон
transcript-span-audition = Прослушать микс таймлайна
transcript-span-stop = Остановить прослушивание
transcript-span-clear = Сбросить предпросмотр
transcript-span-help = Выберите начальный и конечный сегменты в сохранённом порядке. Это временные границы сегментов, а не слов. Выберите один проверенный клип на основном таймлайне.
transcript-span-marked-start = Начало диапазона: { $time }
transcript-span-marked-end = Конец диапазона: { $time }
transcript-span-source = Диапазон источника: { $start }–{ $end }
transcript-span-timeline = Диапазон таймлайна: { $start }–{ $end }
transcript-span-gaps = Диапазон включает промежутки между сегментами. Их содержимое неизвестно.
transcript-span-clipped = Диапазон ограничен видимым интервалом источника выбранного клипа.
transcript-span-incomplete = Задайте обе границы по порядку в пределах выбранного проверенного клипа.
transcript-span-audition-help = Прослушивание воспроизводит микс основного таймлайна, включая эффекты и другие слышимые дорожки. С каждой стороны добавляется 250 мс контекста в пределах выбранного клипа; общая длительность с контекстом — не более 10 секунд. Более длинные диапазоны по-прежнему можно просматривать.
transcript-span-rendering = Подготовка микса таймлайна…
transcript-span-playing = Воспроизводится микс таймлайна
transcript-span-cancelling = Остановка прослушивания; ожидание завершения фоновой задачи…
transcript-span-stopped = Прослушивание остановлено.
transcript-span-finished = Прослушивание завершено.
transcript-span-stale = Этот диапазон больше не актуален. Проверьте выбранный источник и задайте диапазон заново.
transcript-span-failed = Прослушивание недоступно. Проверьте источник и устройство вывода звука.

# Explicit project-local source transcript removal
transcript-remove = Удалить сохранённую расшифровку
transcript-remove-confirm = Подтвердить удаление расшифровки
transcript-remove-cancel = Отменить удаление расшифровки
transcript-remove-title = Удалить эту сохранённую расшифровку источника?
transcript-remove-note = Из проекта будут удалены только этот сохранённый анализ и его отредактированный текст. Исходные файлы, клипы, субтитры и другие расшифровки останутся без изменений. Удаление можно отменить.
transcript-remove-record = Сохранённая запись: { $id } · редакция { $revision }
transcript-remove-source = Источник: { $media } · глобальный аудиопоток { $stream }

# Estimated original-word navigation.
cap-generate-profile-words = Turbo · примерные позиции слов (20 с)
cap-generate-word-points-help = Оценить позиции исходных слов на участке источника длиной до 20 секунд. Это точки навигации, а не окончания слов или границы разрезов.
cap-generate-word-request-limit = Примерные позиции слов поддерживаются для выбранного исходного аудио длиной не более 20 секунд.
transcript-word-positions = Исходные слова · примерные позиции
transcript-word-warning = Эти примерные моменты относятся к исходным словам. Исправления проверенного текста не сдвигают их. Они не определяют окончания слов или границы разрезов.
transcript-filler-word = { $word } · Возможное слово-паразит
transcript-filler-help = Подсказки основаны на исходной расшифровке. Прослушайте звук и задайте начало и конец в окне «Проверка вырезания по транскрипту».
transcript-word-seek-help = Щёлкните для перехода к этой приблизительной позиции в источнике. Shift+щелчок выделяет исходные слова; обе границы вырезания задаются вручную.
transcript-seek-word = Перейти к выбранной примерной позиции слова
transcript-cut-title = Проверка вырезания по транскрипту
transcript-cut-help = Задайте обе границы вручную. Приблизительные позиции слов не обозначают их окончания. Прослушайте оба варианта, затем подтвердите интервал перед применением.
transcript-cut-start = Начало (мс)
transcript-cut-end = Конец (мс)
transcript-cut-start-playhead = Начало по позиции воспроизведения
transcript-cut-end-playhead = Конец по позиции воспроизведения
transcript-cut-unset = Не задано
transcript-cut-context = Контекст с каждой стороны (мс)
transcript-cut-scope = Этот монтаж удалит интервал со всей основной шкалы времени и сдвинет последующее содержимое влево. Он может затронуть другие клипы, субтитры, маркеры и движение камеры. Исходные файлы и сохранённые транскрипты не изменятся.
transcript-cut-affected = Затронуто клипов: { $clips } · дорожек: { $tracks }
transcript-cut-confirm = Я проверил обе границы и затрагиваемое содержимое шкалы времени.
transcript-cut-original = Прослушать оригинал
transcript-cut-after = Прослушать после вырезания
transcript-cut-apply = Применить проверенное вырезание
transcript-cut-close = Закрыть проверку
transcript-cut-source-refused = Перед проверкой вырезания проверьте выбранный источник.
transcript-cut-ordinary-root = Выберите один медиаклип на основной шкале времени.
transcript-cut-bounds-refused = Задайте начало раньше конца так, чтобы обе границы находились и в выбранном клипе, и в проанализированной части источника.
transcript-cut-locked = Затрагиваемая дорожка или связанный клип заблокированы.
transcript-cut-window-limit = Вырезаемый интервал вместе с контекстом не должен превышать 10 секунд.
transcript-cut-linked-refused = При таком вырезании невозможно сохранить связанные клипы или оставшиеся фрагменты клипов.
transcript-cut-audio-failed = Не удалось подготовить или воспроизвести прослушивание. Проверьте источник и аудиовыход.
transcript-cut-stale = Эта проверка устарела. Откройте её заново для выбранного клипа с проверенным источником.
transcript-word-selection-title = Выбор исходных слов
transcript-word-selection-first = Отметить текущее слово первым
transcript-word-selection-last = Отметить текущее слово последним
transcript-word-selection-clear = Снять выделение слов
transcript-word-selection-first-label = Первое слово: { $word }
transcript-word-selection-last-label = Последнее слово: { $word }
transcript-word-selection-count = Выбрано исходных слов: { $count }
transcript-word-selection-incomplete = Отметьте первое и последнее слово в исходном порядке.
transcript-word-selection-help = Здесь выбирается исходный текст и выполняется переход к приблизительным позициям слов. Обе временные границы вырезания по-прежнему нужно задать явно.
transcript-cut-preview-range = Показать ручной диапазон вырезания
transcript-cut-clear-range = Снять предпросмотр диапазона
transcript-cut-pictures = Просмотр кадров разреза
transcript-cut-pictures-clear = Закрыть сравнение кадров
transcript-cut-picture-before = До разреза
transcript-cut-picture-after = После планируемого разреза
transcript-cut-pictures-waiting = Ожидание исходных кадров…
transcript-cut-pictures-retiring = Закрытие видеодекодеров…
transcript-cut-pictures-unavailable = Сравнение кадров недоступно. Проверьте исходные файлы и эффекты.
transcript-cut-pictures-audio-reactive = Это сравнение без звука не поддерживает композиции, реагирующие на аудио.
transcript-cut-pictures-time = Оба кадра в позиции { $time } на шкале времени
transcript-cut-pictures-help = Сравнение оригинала и планируемого результата без звука точно в начале вручную заданного разреза. Пропорции кадра проекта сохраняются.

lottie-animated-paints-help = Изменение анимированного цвета заменяет его для всего клипа. Сброс восстанавливает исходную анимацию цвета.

cap-typewriter = Пишущая машинка
cap-typewriter-enable = Включить пишущую машинку
cap-typewriter-clear = Убрать пишущую машинку
cap-typewriter-help = Только визуальное появление символов, без привязки ко времени слов или речи. Субтитры Soft/ASS/SRT/VTT остаются статичными.
cap-slide-in = Появление сбоку
cap-slide-in-enable = Включить появление субтитров сбоку
cap-slide-in-clear = Отключить появление субтитров сбоку
cap-motion = Появление
cap-motion-pop = Всплывание
cap-motion-grow = Увеличение
cap-motion-bounce = Подпрыгивание
cap-motion-rise = Подъём
cap-motion-duration = Длительность анимации (с)
cap-motion-exit = Также при исчезновении
cap-motion-exit-no-room = Нет места для исчезновения: субтитр заканчивается раньше, чем завершается появление.
cap-motion-custom = Это движение сохраняет тайминг после разрезания, обрезки или изменения скорости. Если изменить длительность, появление начнётся заново с начала субтитра.

composition-silence-title = Тишина в миксе композиции
composition-silence-scope = Анализирует весь локальный микс показанной композиции после мастера, от 0 до конца содержимого. Привязанные источники с включённым звуком должны быть готовы, включая обрезанные источники групп. Во время тишины изображение может оставаться активным.
composition-silence-limits = Содержимое и используемые источники ≤600с, ≤512 клипов, ≤128 входных файлов с журналами курсора, ≤16 уровней групп. Выравнивание/нормализация медиа и групп и звуки щелчков учитываются. Журналы суммарно ≤8MiB, ≤65 536 нажатий и ≤65 536 развёрнутых событий. Некорректные/отсутствующие настроенные журналы и лимиты измерения/работы приводят к отказу.
composition-silence-minimum = Микс: минимальная тишина (мс)
composition-silence-padding = Микс: сохраняемые края (мс)
composition-silence-threshold = Микс: порог (дБ)
composition-silence-analyze = Анализировать микс композиции
composition-silence-cancel = Отменить анализ микса
composition-silence-close = Закрыть проверку микса
composition-silence-pending = Анализ всего локального микса…
composition-silence-cancelled = Анализ микса отменён.
composition-silence-refused = Проверка источника, DSP или области отклонена; участки тишины не принимаются.
composition-silence-stale = Проверка композиции изменилась или недоступна. Проанализируйте микс заново.
composition-silence-retiring = Ожидание фактического завершения задачи микса…
composition-silence-admission = Завершите редактирование, анализ источника и ожидающие дубли. Нужен поддерживаемый готовый привязанный аудиоисточник с включённым звуком; ошибки источника/DSP не являются тишиной.
composition-silence-empty = В локальном миксе нет тихих участков, отвечающих настройкам.
composition-silence-previous = Предыдущий участок микса
composition-silence-next = Следующий участок микса
composition-silence-select = Проверить микс { $start }–{ $end }
composition-silence-start = Начало разреза микса (секунды)
composition-silence-end = Конец разреза микса (секунды)
composition-silence-cut-scope = Один явный разрез со сдвигом удаляет локальный диапазон, включая изображение и субтитры. Все занятые дорожки и содержащие группы должны быть разблокированы. Исходные файлы не меняются.
composition-silence-apply = Применить один разрез композиции
composition-silence-locked = Перед применением разблокируйте занятые дорожки микса и содержащие группы.

composition-silence-batch-title = Включённые разрезы композиции
composition-silence-batch-include = Включить/обновить текущий разрез микса
composition-silence-batch-remove = Убрать текущий разрез микса
composition-silence-batch-clear = Очистить включённые разрезы микса
composition-silence-batch-apply = Применить проверенные разрезы микса
composition-silence-batch-count = Включено { $count } из 64 разрезов микса
composition-silence-batch-row = Включённый разрез микса #{ $index }: { $start }–{ $end }
composition-silence-batch-empty = Явно включите хотя бы один текущий диапазон микса.
composition-silence-batch-limit = Предел проверки: до 64 разрезов и ограниченный объём обработки метаданных. Включите меньше разрезов или сократите данные проекта.
composition-silence-batch-overlap = Включённые диапазоны микса перекрываются. Проверьте их границы.
composition-silence-batch-source = Метаданные источника изменились; проанализируйте микс заново. Включённые разрезы сохраняются до изменения или закрытия проверки.
composition-silence-batch-hint = Применяются только явно включённые текущие диапазоны, в одной атомарной операции со сдвигом и одним действием отмены. Черновые отметки не редактируют проект. Изображение и субтитры могут удалиться; все занятые дорожки и группы должны быть разблокированы.

# Explicit visual Typewriter duration draft.
cap-typewriter-duration-edit = Задать длительность появления…
cap-typewriter-duration = Длительность появления (мс)
cap-typewriter-duration-apply = Применить время появления
cap-typewriter-duration-cancel = Отменить настройку
cap-typewriter-duration-custom = Этот эффект изменён или обрезан. Применение заменит его новым линейным появлением.
cap-typewriter-duration-help = Ноль сразу показывает весь текст. Длительность появления не может превышать длительность субтитра.

transcript-draft-switch-title = Неприменённая правка транскрипта
transcript-draft-switch-note = Этот исправленный текст ещё не применён. Продолжите редактирование либо явно отбросьте этот локальный черновик и смените выбор. Сохранённый транскрипт не изменится.
transcript-draft-switch-keep = Продолжить редактирование
transcript-draft-switch-discard = Отбросить черновик и перейти
transcript-draft-switch-stale = Запрошенный переход больше не актуален. Ни один черновик не был отброшен.

transcript-previous-segment = Предыдущий сегмент
transcript-next-segment = Следующий сегмент
tutorial-duplicate-step = Дублировать шаг

lottie-group-sample-unavailable = Преобразование группы Lottie невозможно отобразить в текущем исходном кадре.

svg-gradient-help = Изменяйте каждую точку градиента в непрозрачном RGB. Сброс восстанавливает только эту точку; позиции точек, геометрия градиента и непрозрачность не меняются.
svg-gradient-stop = { $paint }: точка { $number }

# Stored transcript caption append review; no source linkage.
transcript-caption-prepare = Проверить как субтитры…
transcript-caption-append-title = Добавить проверенные субтитры
transcript-caption-append-help = Проверьте выбранный сегмент или явно отмеченный непрерывный диапазон до 64 сегментов. Время источника ограничивается обрезкой клипа и переносится на локальную шкалу времени. Включённые строки станут независимыми ручными субтитрами; существующие сохранятся.
transcript-caption-append-apply = Добавить включённые субтитры
transcript-caption-append-close = Закрыть проверку субтитров
transcript-caption-append-count = Включено { $included } из { $total }
transcript-caption-append-include = Включить субтитр { $number }
transcript-caption-append-text = Текст субтитра { $number }
transcript-caption-append-time = Субтитр { $number }: { $start }–{ $end }
transcript-caption-append-clipped = Этот интервал источника ограничен обрезкой клипа.
transcript-caption-append-preview = Предпросмотр субтитра { $number }
transcript-caption-append-stop-preview = Остановить предпросмотр субтитров
transcript-caption-append-preview-help = Беззвучный предпросмотр показывает композицию с включёнными черновыми субтитрами в этой строке. Проект не редактируется.
transcript-caption-append-empty = Включите хотя бы одну проверенную строку.
transcript-caption-append-stale = Источник или редактор изменился. Проверьте источник и подготовьте проверку заново.
transcript-caption-append-limit = Выбор превышает поддерживаемые пределы проверки (до 64 последовательных сегментов).
transcript-caption-append-invalid-text = Включённые строки должны содержать непустой буквальный текст в пределах поддерживаемого ограничения.
transcript-caption-append-invalid-range = Некоторые выбранные времена источника нельзя безопасно добавить к этому клипу.
transcript-caption-append-preview-unavailable = Предпросмотр субтитров недоступен.
transcript-captions-preview-image = Беззвучный предпросмотр композиции с черновыми субтитрами
transcript-captions-preview-waiting = Подготовка беззвучного предпросмотра субтитров…
transcript-captions-preview-unavailable = Предпросмотр субтитров недоступен.

# Owning-composition camera motion blur.
fx-motion-include-camera = Учитывать камеру композиции
fx-motion-camera-scope = Учитывает движение камеры композиции, содержащей клип. Переходы изображения/3D с движущейся камерой могут запрещать предпросмотр или экспорт; движение в видео и камеры родительских композиций не меняются.
fx-motion-camera-unavailable = Размытие с камерой композиции не может отрисовать этот кадр. Отключите учёт камеры или измените камеру либо преобразование клипа.
fx-motion-camera-transition-unavailable = Этот переход изображения/3D с движущейся камерой нельзя отрисовать с размытием камеры композиции. Отключите учёт камеры или измените переход.
fx-motion-exclude-camera = Не учитывать камеру композиции

fx-motion-camera-blur-note = Переходы с размытием поддерживают размытие камеры, только если положение, масштаб и поворот клипа во всех выборках остаются постоянными.
fx-motion-include-content = Учитывать анимированное содержимое
fx-motion-exclude-content = Не учитывать анимированное содержимое
fx-motion-content-scope = Заново отрисовывает весь клип в каждой выборке экспозиции: непрозрачность, обрезку, угловые точки, простые переходы, курсор, анимацию текста и Lottie, а также движение внутри групп. Кадры видео остаются изображением под указателем воспроизведения, поэтому движение внутри видео не меняется. Отрисовка может занять до девяти раз больше времени.

# Explicit offline HTML automation grant.
automation-grant-html = Выбрать место для HTML…
automation-html-profile = Экспорт HTML: весь корневой проект, текущие холст и частота кадров, H.264/AAC, автономный ZIP с оглавлением, вопросами/активными зонами и отключаемыми субтитрами.

# Explicit existing SCORM 1.2 Preview automation grant.
automation-grant-scorm-preview = Выбрать место для SCORM Preview…
automation-scorm-preview-profile = SCORM 1.2 Preview: весь корневой проект, текущие холст и частота кадров, H.264/AAC и отключаемые субтитры. Контрольные XML-файлы и проверка в реальной LMS ещё не готовы.

# Explicit consent before leaving a source transcript correction.
transcript-leave-title = Неприменённая правка транскрипта
transcript-leave-body = Продолжите редактирование этой правки или отбросьте её перед выходом из текущего проекта.
transcript-leave-discard = Отбросить правку и продолжить

# Explicitly reset only the owned unapplied transcript text.
transcript-discard-correction = Отбросить неприменённый текст
transcript-discard-body = Отбросить эту локальную правку и вернуться к сохранённому проверенному тексту?

automation-grant-frame-png = Выбрать место для кадра PNG…
automation-frame-png-profile = Кадр PNG: корневая композиция в текущей приостановленной позиции корневой шкалы времени с текущим размером холста.


# Explicit one-file LUT approval and owned asynchronous preparation.
automation-choose-lut = Выбрать LUT…
automation-lut-input = Разрешённая LUT клипа
automation-lut-help = Проверьте выбранный локальный файл .cube (до 16 МиБ). Подтверждение запускает подготовку; одноразовое разрешение появится после проверки. Отмена или закрытие панели отзывает неиспользованное разрешение.
automation-lut-preparing = Подготовка разрешённой LUT… Можно отменить.
automation-lut-ready = LUT готова. Одноразовое разрешение: { $grant }
automation-lut-failed = Не удалось подготовить LUT. Выберите снова или отмените.
automation-approve-lut = Разрешить LUT
automation-cancel-lut = Отменить разрешение LUT


# Explicit package metadata review before an opaque human-review grant.
automation-choose-color-effect = Выбрать цветовой пакет…
automation-color-effect-input = Проверка пользовательского цветового пакета
automation-color-effect-help = Выбор читает только этот локальный файл .ctfx (до 16 КиБ). Проверьте имя, автора и лицензию, затем разрешите однократное открытие ручной проверки. Метаданные не подтверждают права публикации. Локальные предпросмотр и применение по-прежнему обязательны.
automation-color-effect-preparing = Подготовка метаданных пакета… Можно отменить.
automation-color-effect-ready = Пакет готов. Одноразовое разрешение проверки: { $grant }
automation-color-effect-failed = Не удалось подготовить пакет. Выберите снова или отмените.
automation-approve-color-effect = Разрешить проверку пакета
automation-cancel-color-effect = Отменить разрешение пакета


automation-grant-audio-wav = Выбрать место для WAV-аудио…
automation-audio-wav-profile = WAV-аудио: вся корневая шкала времени из исходных медиа; PCM16, 48 кГц, стерео. Размер RIFF менее 4 ГиБ, с резервом 1 МиБ для заголовков и метаданных.


# Explicit host-approved fixed FLAC export destination.
automation-grant-audio-flac = Разрешить новый файл FLAC…
automation-audio-flac-profile = Вся корневая шкала времени · FLAC · стерео 48 кГц · проверенный 36-битный предел числа отсчётов


# Fixed host-approved animated GIF export
automation-grant-animated-gif = Выбрать место для анимированного GIF…
automation-animated-gif-profile = GIF: весь корневой проект, текущий холст/FPS (GIF не более 25 fps), встроенные субтитры, без звука/глав. Планируемые входные кадры RGBA свыше 256 MiB отклоняются; это не предел общей памяти.


automation-grant-audio-m4a = Выбрать место для аудио M4A…
automation-audio-m4a-profile = Аудио M4A: вся корневая шкала времени из исходных медиа; AAC, 256 кбит/с, 48 кГц, стерео. С потерями; применяются задержка и дополнение кодека. Фиксированные ограничения длительности.
automation-grant-audio-mp3 = Выбрать место для аудио MP3…
automation-audio-mp3-profile = Аудио MP3: вся корневая шкала времени из исходных медиа; 256 кбит/с, 48 кГц, стерео. С потерями; применяются задержка и дополнение кодека. Фиксированные ограничения длительности и метаданных.


# Fixed host-approved software WebM export
automation-grant-software-webm = Выбрать место для программного WebM…
automation-software-webm-profile = Программный WebM: весь корневой проект, текущий холст/FPS, VP9 + Opus, встроенные субтитры; без глав. Обычный профиль с потерями.


# Explicit host-approved ordinary software MKV export.
automation-grant-software-mkv = Разрешить новый файл MKV…
automation-software-mkv-profile = Вся корневая шкала времени · программные H.264/AAC · текущий холст/FPS · главы по маркерам

# Fixed host-approved HEVC, AV1 and ProRes export presets.
automation-grant-fixed-video = Выбрать место для видео в другом формате…
automation-fixed-video-profile = Программный экспорт видео: весь корневой проект, текущий холст и частота кадров, { $format }.

# Import of a Scene Package project as a new project folder (behind a development switch).
project-import-title = Импортировать Scene Package как проект…
project-import-filter = Scene Package
project-import-note = Создаёт новую папку проекта из Scene Package. Медиафайлы проверяет и копирует отдельный изолированный процесс. Открытый документ не меняется, пока новый проект не будет готов.
project-import-destination = Выбрать папку назначения…
project-import-name = Имя папки проекта
project-import-folder = Проект будет создан в: { $folder }
project-import-start = Импортировать
project-import-open = Открыть проект
project-import-idle = Выберите пакет.
project-import-reading = Проверка метаданных, архива и хешей файлов…
project-import-ready = Прочитайте отчёт, выберите место для папки проекта и запустите импорт.
project-import-refused = Пакет не импортирован.
project-import-failed = Ничего не импортировано и ничего не создано.
project-import-done = Папка проекта создана: { $folder }
project-import-stage-staging = Распаковка пакета…
project-import-stage-media = Проверка медиафайлов и запись рабочих копий…
project-import-stage-copies = Проверка рабочих копий…
project-import-stage-project = Сборка проекта…
project-import-stage-publishing = Публикация папки проекта…
project-import-accepted = Принято профилем для готовых видео.
project-import-line-approximation = Приближённо: { $subject }
project-import-line-discarded = Не импортировано: { $subject }
project-import-line-ignored = Данные расширения пропущены: { $subject }
project-import-line-synthetic = Синтетический медиафайл: { $subject }
project-import-line-unreviewed = Не проверено: { $subject }
project-import-note-sound-fades = Затухания звука сохранены как прямые ключевые кадры громкости.
project-import-note-muted-items = Отключённые элементы — это клипы с нулевой громкостью; их усиление и затухания не сохраняются.
project-import-note-caption-language = Язык субтитров не сохраняется.
project-import-note-caption-placement = Субтитры, которые пакет помещает ниже, чем редактор может расположить текст, стоят у нижнего края кадра.
project-import-media-report = Проверка медиафайлов
project-import-left-behind = Не удалось удалить: { $path }
project-import-issue-json = Манифест не является корректным строгим JSON.
project-import-issue-sch-001 = Значение в манифесте не соответствует формату.
project-import-issue-sch-002 = Манифест содержит элемент, неизвестный этой версии формата.
project-import-issue-sch-003 = Это не манифест Scene Package.
project-import-issue-ver-001 = Эта основная версия формата не поддерживается.
project-import-issue-ver-002 = Пакет имеет более новую дополнительную версию. То, что этому редактору неизвестно, игнорируется.
project-import-issue-sem = Манифест нарушает правило формата.
project-import-issue-sem-note = В правилах формата есть замечание по этому поводу.
project-import-issue-sem-016 = Субтитры без временных отметок слов остаются статичными.
project-import-issue-sem-020 = Медиафайл заявлен как созданный ИИ.
project-import-issue-sem-022 = Функция объявлена, но не используется, либо используется, но не объявлена.
project-import-issue-sem-033 = Медиафайл нигде в пакете не используется.
project-import-issue-rdr-001 = Пакет требует функцию, которую этот импорт не поддерживает.
project-import-issue-rdr-002 = Необязательная функция воспроизводится приближённо.
project-import-issue-rdr-003 = Необязательная функция неизвестна. То, что её использует, возвращается к значению по умолчанию.
project-import-issue-prf-001 = Этот импорт принимает только Scene Package вида «project». Пакет другого вида дальше не проверяется.
project-import-issue-prf-002 = Импорт не может воспроизвести это точно, поэтому пакет не импортируется.
project-import-issue-prf-011-font = Вместо шрифта из пакета используется стандартный шрифт редактора.
project-import-issue-prf-011-words = Текст и время показа субтитров сохраняются. Время отдельных слов опускается.
project-import-issue-prf-011-scenes = Группировка по сценам опускается. Клипы остаются на шкале времени.
project-import-issue-prf-011-shots = Группировка по планам опускается. Клипы остаются на шкале времени.
project-import-issue-prf-011-tail = Шкала времени заканчивается последним элементом. Пустой интервал в конце опускается.
project-import-issue-zip = Архив повреждён или не соответствует правилам формата.
project-import-issue-zip-07 = Файлы в архиве не совпадают со списком файлов в манифесте.
project-import-issue-med = Медиафайл не соответствует заявленному в манифесте или допустимому форматом.
project-import-issue-med-004 = Длительность медиафайла отличается от заявленной в манифесте.
project-import-issue-med-008 = В клипе не указано, какие цвета он использует. Принимается BT.709.
project-import-issue-med-013 = Измеренная частота кадров отличается от заявленной.
project-import-issue-sbx-001 = Изолированную проверку медиафайлов не удалось выполнить безопасно.
project-import-issue-sbx-002 = Проверка медиафайлов превысила лимит памяти.
project-import-issue-sbx-003 = Проверка медиафайлов превысила лимит времени.
project-import-issue-sbx-004 = Проверка медиафайлов завершилась без результата.
project-import-issue-sbx-005 = Рабочая копия не соответствует запрошенному.
project-import-issue-sbx-006 = Недостаточно места на диске для рабочих копий: требуется { $first }, свободно { $second }.
project-import-issue-sbx-007 = Проверка медиафайлов записала больше данных, чем допускают заявленные медиафайлы.
project-import-issue-io-read = Пакет не удалось прочитать, либо он изменился во время чтения.
project-import-issue-io-010 = Не удалось скопировать файл пакета в рабочую папку.
project-import-issue-io-011 = Место назначения использовать нельзя: оно уже существует или не является именем папки.
project-import-issue-io-012 = Не удалось создать папку проекта.
project-import-issue-limit = Пакет превышает ограничение этого импорта.
project-import-issue-cancelled = Отменено.

# Windows application updates
action-check-for-updates = Проверить обновления
action-background-model = Модель удаления фона…
prefs-auto-check-updates = Автоматически проверять обновления при запуске
updates-checking = Проверка обновлений…
updates-available = Доступна версия { $version }.
updates-open-release = Открыть страницу загрузки
updates-current = У вас актуальная версия.
updates-unconfigured = Для этой сборки не настроен источник обновлений.
updates-failed = Не удалось проверить обновления. Повторите попытку позже.
updates-available-notice = Доступна версия { $version }. Откройте Справка → Проверить обновления.
