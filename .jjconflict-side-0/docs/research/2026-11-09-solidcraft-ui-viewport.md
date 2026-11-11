# SolidCraft: UI и viewport — как сделано и что взять

- **Источник:** `tangency-labs/solidcraft`, ветка `main`, коммит `cf34b56f`, shallow-клон в `reference/solidcraft/`. Лицензия Apache-2.0.
- **Наш проект:** `pro100r` — Rust + GPUI 0.3.11, MVP мебельного CAD (комнаты, панели, коллизии).
- **Дата:** 2026-11-09. Номера строк — по указанному клону; наш код — по текущему рабочему дереву.
- **Статус:** анализ кода и документации; ничего из SolidCraft не запускалось и не копировалось.

---

## 0. TL;DR — что реально стоит взять

1. **Тонкий UI + команды.** Панель читает состояние движка и вызывает `app.run(id, params)`; диалог — форма, собирающая параметры команды, а не второй редактор модели (`skills/solidcraft-commands/SKILL.md:8-24`).
2. **Один внешний контейнер.** `Container` + семантический `Surface` — единственный способ построить панель/окно/меню; геометрией владеет shell, не фича (`crates/ui-egui/src/ui_kit/container.rs:417-445`, `docs/ui-container-audit.md:9-13`).
3. **Контракт токенов.** Цвета, отступы, радиусы, типографика — только из `theme::Tokens`; в фичах нет литералов (`skills/solidcraft-ui/SKILL.md:17-18`).
4. **Один вход камеры.** `navigation::handle` с `NavCaps` и таблицей пресетов; hand-rolled ввод запрещён тестом (`crates/ui-egui/src/navigation.rs:576`, тест `hand_rolled_camera_input_is_rejected`).
5. **Камера как математика, а не как побочный эффект UI:** `zoom_at(anchor)`, `orbit_about(pivot)`, `pan` в пикселях, `fit_aspect`, интерполяция и `CameraAnim`, `view_angles` (`crates/render/src/camera.rs:349-625`).
6. **Пикинг — лучом в мире**, а не проекцией коробки на экран: `ray_box` со slab-тестом и допуском, кэш пиков, hover и выбор ближайшего (`crates/ui-egui/src/viewport.rs:2513-2940`).
7. **Проекция и layout разделены.** `Proj` даёт world↔screen; `Layout` резервирует место под HUD/панели, но **не меняет** проекцию и пикинг (`crates/ui-egui/src/viewport.rs:355-380`, `crates/ui-egui/src/viewport_layout.rs:1-30`).
8. **Навигационный куб** рисуется кодом: 6 граней, 8 углов, hover, клик-в-вид, крен/домой/fit, drag-to-orbit, перспективное сокращение (`crates/ui-egui/src/navigation_cube.rs:1-350`).
9. **Настройки — таблица**, одна строка даёт поле, дефолт, страницу для reset, валидацию и контрол (`crates/ui-egui/src/prefs.rs:861-928`).
10. **Headless-сценарии**: JSON-шаги по handles, семантические ожидания (`camera`, `bodies`, `errors`, `handle_order`), один файл = один тест (`crates/ui-egui/src/scenario.rs:1-43`, `crates/ui-egui/tests/scenarios/*.json`).
11. **Guard-тесты вместо договорённостей:** запрет сырых контейнеров, литеральных цветов, обхода кита, слоёв (`xtask/src/ui_containers.rs`, `crates/ui-egui/src/ui_kit_guard_tests.rs`).
12. **Тексты через каталоги** со стабильными id и pending-файлами — без merge-конфликтов (`skills/solidcraft-ui-text/SKILL.md:11-22`).

Порядок внедрения и конкретные шаги — в §6. Сначала — то, что лечит уже найденные у нас баги (§4).

---

## 1. Как устроен референс

### 1.1 Слои

| Слой | Крейты | Роль |
|---|---|---|
| L0 | `geom` | векторы, плоскости, профили, меши |
| L1 | `sketch`, `kernel`, `render`, `dynamics` | солвер, B-rep, view math, динамика |
| L2 | `doc` | параметры, timeline, инкрементальный пересчёт |
| L3 | `io` | форматы, импорт/экспорт |
| L4 | `engine` | сессия и **реестр команд** |
| L5 | `gpu`, `ui-egui`, `mcp` | фронтенды |
| shared | `theme`, `ui-text`, `ui-registry`, `control`, … | то, что переиспользуют фронтенды |
| apps | `solidcraft`, `solidcraft-cli` | desktop и CLI |

Источник: `docs/architecture.md:3-10`; правило «ниже L5 нет egui/winit/wgpu» — `skills/solidcraft-commands/SKILL.md:28-31`.

### 1.2 Масштаб, который не надо копировать

`crates/ui-egui` — ~475 `.rs` файлов, ~388 тыс. строк, 136 `*_tests.rs`; `viewport.rs` — 14 160 строк, `navigation.rs` — 3 122, `prefs.rs` — 11 803; 574 `CommandSpec`, 151 JSON-сценарий, 256 полей `Tokens`, 20 тем, 35 локалей. Это продуктовый масштаб. Переносить нужно **инварианты и приёмы**, не структуру каталогов и не объём.

### 1.3 Что у нас уже правильно

- `tests/no_gpu_in_domain.rs:20-35` — домен не знает GPUI; это тот же инстинкт, что L0–L5.
- `src/engine/command.rs:18-33` — команда умеет `apply`/`invert`, undo полный, а не частичный.
- `src/scene/describe.rs` — сцена как чистые примитивы без GPUI: правильный seam для тестов и будущих бэкендов.
- `src/engine/engine.rs:41-58` — единственная точка применения и записи в историю.

---

## 2. UI: механика

### 2.1 Токены: один контракт на всё

**Как сделано.** `Tokens` (`crates/theme/src/lib.rs:798-…`) — 256 полей: цвета по ролям (`panel`, `text`, `text_dim`, `accent`, `form_*`, `control_*`, `dialog_*`, `tab_*`, `nav_*`), **отступы** `space_2/3/4/6/8/10/12/14/16/24` (`:843-852`), **радиусы** `radius_sm/md/lg/xl` (`:853-856`), **типографика** `font_micro…font_display` (`:857-881`), `control_height` (`:883`). Доступ — `Tokens::get()` (`:1206-1208`); состояние темы (dark/light, colour-vision, кастомная палитра, тема вьюпорта) — thread-local (`:22-52`). Значения — в `palettes.rs`; внешние `solidcraft-theme/1` валидируются: неизвестные роли и невалидные цвета отвергаются, отсутствующие наследуют базу (`docs/theme-colour-audit.md:42-60`), контраст текста проверяется на 4.5:1 (`:60-72`).

**Почему.** Иначе каждый новый диалог приносит свой серый, и «тёмная тема» становится отдельным проектом.

**У нас.** 33 вызова `rgb(...)`/`rgba(...)` в `src/app/` (например `src/app/toolbar.rs:22`, `src/app/viewport.rs:66`, `src/app/status_line.rs:46,53`, `src/app/settings.rs:76,82,139`) плюс 9 констант палитры сцены (`src/scene/describe.rs:38-52`). Смены темы нет.

**Что взять.**

```rust
// src/theme/mod.rs
#[derive(Clone, Copy)]
pub struct Tokens {
    pub bg: Hsla, pub panel: Hsla, pub raised: Hsla, pub overlay: Hsla,
    pub ink: Hsla, pub ink_dim: Hsla, pub ink_muted: Hsla,
    pub accent: Hsla, pub accent_soft: Hsla, pub on_accent: Hsla,
    pub selection: Hsla, pub conflict: Hsla, pub conflict_soft: Hsla, pub warning: Hsla,
    pub border: Hsla, pub focus_ring: Hsla,
    pub space_1: f32, pub space_2: f32, pub space_3: f32, pub space_4: f32, pub space_6: f32,
    pub radius_sm: f32, pub radius_md: f32, pub radius_lg: f32,
    pub font_micro: f32, pub font_small: f32, pub font_body: f32, pub font_label: f32, pub font_title: f32,
    pub control_h: f32,
    // роли 3D-сцены
    pub room: Hsla, pub room_grid: Hsla, pub edge: Hsla,
    pub axis_x: Hsla, pub axis_y: Hsla, pub axis_z: Hsla,
}
```

Плюс guard-тест в духе `no_gpu_in_domain.rs`: в `src/**` вне `src/theme/` запрещены `rgb(`, `rgba(`, `hsla(` и «магические» hex; палитра сцены тоже переезжает в токены. Сначала только dark; light — когда появится реальная потребность.

### 2.2 Один внешний контейнер

**Как сделано.** `ui_kit::Container` — единственный production-конструктор внешних хостов; `Surface` объявляет **назначение**, а не второй layout: `Panel`, `Feature`, `Palette`, `Chrome`, `ApplicationBar`, `Window`, `Popup`, `Canvas`, `Toast`, `Navigation`, `ViewportStatus`, `Viewport`, `InputShield` (`crates/ui-egui/src/ui_kit/container.rs:417-445`). Геометрией владеет shell: панель отдаёт контент, не раму, не тень, не скругления (`docs/ui-container-audit.md:9-13,23-30`). Политика floating/compact живёт в одном модуле; status bar встаёт `edge(Bottom)` (`crates/ui-egui/src/status_bar.rs:115-127`). Запрет enforced AST-сканером `cargo xtask ui-containers`: ловит сырые `Area/Panel/Window/Modal/Popup/CentralPanel`, алиасы, реэкспорты, ссылки на конструкторы и тела макросов (`docs/ui-container-audit.md:65-70`).

**Почему.** Без этого 20 фич-модулей начинают строить собственные окна со своими тенями — и «переключить layout» уже нельзя.

**У нас.** Контейнера нет: `RootView` строит колонку, `settings::modal` строит свой absolute-overlay и рамку, статус и тулбар — свои фоны. Каждый новый диалог повторит `settings.rs`.

**Что взять.** `src/ui/container.rs` с `Surface` и `fn window(cx, surface, content)`, `fn panel(...)`, `fn confirm(...)`, `fn menu(...)`. Правило: фича возвращает **контент**; размещение, фон, отступы, тень, скругление — контейнер. Guard — обычный grep-тест по `src/app/**` на `.absolute().size_full()` вне `src/ui/` (AST-тулкит не нужен на нашем размере). Layout-режимы floating/compact не тащить: у нас фиксированный shell + модалки.

### 2.3 Кит и формы: строки, панели, меню, подтверждения

**Как сделано.**

- `row(ui, label, …)` — колонка лейбла и контрол на `control_height` 28 pt; база 70/104 pt, gutter 8/10, лейбл не шире 1.6× базы и половины строки (`docs/ui-kit.md:213-228`). Есть `expr_row`, `hint_row`, `checked_row`, `count_row`, `text_row`, `choice_row` (`crates/ui-egui/src/ui_kit/layout.rs:188-261`).
- `checked_row` показывает warning **текстом и обводкой**, не только цветом (`layout.rs:245-251`); `status_line(ui, text, Tone::{Dim,Warning,Error})` — вне строки, растёт на всю ширину (`layout.rs:202-212`).
- Лейбл поля можно **scrub-драгать**: ±сотая размера за point, Shift ×10 точнее, Ctrl ×10 грубее, единицы и десятичный разделитель сохраняются (`docs/ui-kit.md:222-228`). Это дешёвый способ дать точный ввод без текстового поля.
- `Panel` (feature/palette/workspace, pinned actions, body_rows), `Window` (40 pt header, `WindowPage` как данные), `Confirm` (Tone, mono detail, Enter/Esc), `Menu` (Item{id,label,shortcut,enabled,icon,params,children}) — единый фрейм (`docs/ui-kit.md:242-273`).
- Порядок кнопок в заголовке — настройка `DialogButtons::Top`, те же кнопки/хендлы/клавиши (`docs/ui-kit.md:245-251`); тест проверяет `handle_order`.
- «Single validation point»: форма собирает значения, `apply`/validate один, команда не выполняется при ошибке, диалог остаётся открытым (`crates/ui-egui/src/dialogs.rs:5019-…`).

**Почему.** Одна сетка и один набор контролов убирают «пляшущие» лейблы и дублирующиеся стили; scrub + warning-text дают точность без ввода с клавиатуры.

**У нас.** `PanelSettingsState::apply` (`src/app/settings.rs:24-35`) — уже правильный single validation point. Но числовой ввод — только шаг ±1/±10/±100 (`:56-58`), строки собраны вручную, warning-текста нет, меню нет, `Confirm` нет. Текстового поля в `gpui-pre` нет (есть только платформенный IME-хук, `gpui-pre/src/platform.rs:2545`), поэтому:

**Что взять сначала:** `Button { primary, quiet, danger, disabled(reason) }`, `IconButton`, `Row { label, control, hint, warning }`, `Dialog { title, body, actions }`, `Menu`, `Tooltip`. Числа — scrub-драг по лейблу + степперы; настоящий `TextInput` (свой `Element` + IME) — отдельной задачей, иначе диалоги навсегда останутся «кнопочными». Warning — текст под полем + обводка (как у них).

### 2.4 Тулбар/лента: данные, не вёрстка

**Как сделано.** Лента — таблица команд по вкладкам/секциям (`docs/ribbon-layout.md:11-62`); **bold** = promoted-кнопка, всё остальное — в меню секции; пер-пользовательские `hidden_toolbar_tabs`, сохранённые пины с версией `{"version":2,"panels":{…}}` (`:5,131-135`). Укладка — **чистая** `fit(panels, room)`: сузить кнопки → последние в dropdown → панели в `»`; результат зависит только от места, поэтому не мерцает (`crates/ui-egui/src/ribbon.rs:97-120`). Tooltip — имя bold + keycap шортката (`docs/ribbon-layout.md:165`). Каждый элемент публикует automation handle (`ribbon:search`, `button:<id>`, `panel:TAB:SECTION`).

**Почему.** Toolbar с 10 командами легко сделать div-ами; с 60 — уже нужна чистая функция укладки и меню, иначе кнопки уезжают/обрезаются.

**У нас.** Плоский ряд кнопок с захардкоженным порядком, без иконок, групп, тултипов, overflow и причин disabled (`src/app/toolbar.rs`).

**Что взять сейчас:** группы (`Panel` / `Edit` / `View` / `File`), overflow `⋯` при нехватке ширины (чистая функция на `Vec<ButtonSpec>`), tooltip с шорткатом, `disabled` с причиной. Ribbon/compact не нужны.

### 2.5 Команды: единственная дверь к модели

**Как сделано.** `CommandSpec` (`crates/engine/src/cmd/mod.rs:159-187`): `id`, `label`, `tab`, `panel`, `icon`, `shortcut`, `params` (док), `enabled` (ошибка = tooltip выключенной кнопки), `run: fn(&mut Session, &Value) -> Result<Value>`, `undoable`, `live`, typed `contract`/`output`. `Session::execute(id, params)` — одна воронка (`crates/engine/src/lib.rs:1659`); диалоги и тулбары идут через `run`/`start`, а не мутируют документ (`crates/ui-egui/src/lib.rs:1299-1334,1755-1778`). Программный вызов **никогда** не открывает диалог; упавшая команда не меняет документ; undoable — по умолчанию (`skills/solidcraft-commands/SKILL.md:22-26`).

**Почему.** Один путь = шорткаты, поиск, меню, сценарии, CLI и будущий MCP не расходятся; id стабилен, параметры типизированы.

**У нас.** `Command` — только undo-запись трёх видов (`src/engine/command.rs:18-33`), а UI зовёт методы `Engine` напрямую (`add_panel`, `replace_panel`, …). Из-за этого нет ни поиска команд, ни единых причин disabled, ни тестирования сценариями, ни автоматизации.

**Что взять.** Отдельный от undo `UiCommand` (или `CommandRequest`):

```rust
pub enum UiCommand {
    AddPanel { surface: Option<ActiveSurface> },
    Delete { panel: Option<usize> },
    Move { dir: MoveDirection },
    Resize { axis: Axis, delta: f64 },
    SetView(View),
    Navigate(CameraRequest),          // orbit/pan/zoom/fit/home
    SetCollision(CollisionMode),
    SaveProject,
}
impl Engine { pub fn execute(&mut self, cmd: UiCommand) -> Result<CommandOutcome, CommandError>; }
```

`UiCommand` знает, что undoable (панель), а что нет (вид, режим, камера); UI-кнопка получает `enabled() -> Result<(), String>`; позже `serde` + JSON Schema — и тот же вход для агента. Не обязательно сразу 574 команды: 10–12 покрывают MVP.

### 2.6 Ввод и клавиши

**Как сделано.** Дефолтные шорткаты берутся из `CommandSpec.shortcut`; `keymap.rs` держит `RESERVED`-список (Esc, Ctrl+Z/Y/S/N/O/W, Delete, view-клавиши) и лимит 8 клавиш на команду; конфликт с чужой командой сообщается, а не молча перезаписывается (`crates/ui-egui/src/keymap.rs:18-54`). Порядок роутинга в кадре: completion → reserved host input → keymap-capture → tool shortcuts; `typing = ctx.egui_wants_keyboard_input()` — грубый, но единый гейт (`crates/ui-egui/src/lib.rs:3240-3343`). Esc — **один владелец на кадр** (`escape_owner` сбрасывается на первом проходе, `:3272-3280`), иначе модалка и вьюпорт гасят друг друга.

**Почему.** Без гейта «печатаю» шорткаты стреляют в поле ввода; без стека Esc закрывается не то окно.

**У нас.** Один `match key` на root (`src/app/root.rs:297-328`), без проверки фокуса/ввода; `window.focus` вызывается **каждый кадр** (`:941`), что украдёт фокус у первого же текстового поля; `D` сейчас двигает панель вправо, хотя issue 10 ждёт удаление (`:311-318`), а Esc разруливается вручную.

**Что взять.** Таблица `KeyBinding { context, chord, command }` + `KeyContext` в GPUI; `RESERVED`-константа и тест на конфликты; `EscapeScope`-стек (модалка → меню → тул → fullscreen); фокус — один раз при монтировании и по клику на пустое место, не в каждом `render`.

### 2.7 Настройки: таблица вместо кода

**Как сделано.** Макрос `preference_settings!` (`crates/ui-egui/src/prefs.rs:861-928`) из одной строки на поле генерирует: поле `Prefs`, дефолт, `FIELD_PAGES` (страница для «Restore Defaults»), `accepted` (валидация для control-канала), `setting` (контрол). Персистентность — `STORAGE_KEY` + legacy-ключ, `#[serde(default)]`, точечный `migrate()` (`:16-24,3754-3791`). Политика: изменил дефолт поведения — заведи настройку со старым значением и тест (`skills/solidcraft-preferences/SKILL.md:11-14`). Сброс страницы не трогает «данные» (калибровки, недавние) (`prefs.rs:1005-1018`).

**Почему.** Иначе настройки превращаются в 2 тыс. строк ручных чекбоксов и «забытых» сбросов.

**У нас.** Настроек нет вовсе; модалка панели — не preference.

**Что взять.** `Prefs { theme, language, units, grid_step, snap, nav_preset, collision_mode, autosave }` + `serde(default)` + файл + `migrate()` + `reset_page(page)`; UI — обычный `Window` со списком страниц позже. Сразу закладывайте `field → page`, иначе «Restore Defaults» появится с опозданием и будет сбрасывать лишнее.

### 2.8 Тексты и i18n

**Как сделано.** Каталоги — статические `include_str!` (`crates/ui-text/src/lib.rs:1-35`), API `tr(id)`, `format(id, args)`, английский — fallback, неизвестный id читается как сам id. Новые строки идут **не** в `en.json`, а в новый `assets/locales/pending/<slug>.json`; после мержа `main` их складывает `fold-pending` (`skills/solidcraft-ui-text/SKILL.md:11-22`). Стабильные id: меняешь формулировку — не меняешь ключ. `cmd.<id>` и `help.<id>` проверяются тестами.

**Почему.** Два PR не редактируют один и тот же гигантский JSON; сортировка не нужна в PR.

**У нас.** Строки захардкожены и смешаны: «Add Panel» и «Недопустимые размеры комнаты» (`src/app/root.rs:435`, toolbar).

**Что взять.** `src/i18n/mod.rs` с `tr(id)` и `en.json` + `ru.json` (даже если пока один язык); все подписи через id. Pending-файлы — когда над строками начнут работать параллельно; до этого достаточно двух каталогов и теста «нет литеральных подписей в `src/app/**`».

### 2.9 Иконки и ассеты

**Как сделано.** SVG-мастера с ролями палитры (не с цветом), `palette.toml`, проверки `cargo xtask icons/assets`, каждая строка — в `ATTRIBUTION.md`; стиль-гайд отдельно (`assets/icons/ui/STYLE_GUIDE.md`), авторские иконки запрещены (`skills/solidcraft-ground-rules/SKILL.md`).

**Что взять.** Один хелпер `icon(name)` + ~20 оригинальных stroke-иконок, размеры из токенов; не тащить чужую CAD-графику. Иконки — не приоритет MVP.

### 2.10 Тесты UI

**Как сделано.** `scenario.rs` запускает настоящий `SolveApp` в egui-контексте без окна, 60 Гц, 1600×1000, с подменёнными файловыми диалогами (`crates/ui-egui/src/scenario.rs:88-200`). DSL: `{"click": {"handle"| "world" | "sketch" | …}}`, `{"key": "E", "shift": true}`, `{"move"}`, `{"frames"}`, `{"expect": {"camera": {...}, "bodies": 2, "errors": [], "handle_order": [...]}}`; `{"pending": "why"}` — известный баг, становится `#[ignore]` (`crates/ui-egui/build.rs:104-132`). Handles («scenario handles and accessible labels are API», `docs/ui-kit.md:290-291`) публикуют сами виджеты; те же сценарии гоняются через control-канал для скриншотов.

**Почему дёшево:** нет goldens и селекторов, утверждения семантические; файл = тест без регистрации; рефакторинг вёрстки не ломает сценарии.

**У нас.** Два smoke-теста (`tests/app_ui.rs:13-29`): «что-то нарисовалось» и «статус содержит строки». Для GPUI `TestAppContext` есть `window.simulate_input` / `dispatch_event` (`gpui-pre/src/platform/test/window.rs:297`, `src/window.rs:5842`), так что сценарии возможны.

**Что взять.** Сначала Rust-таблица шагов (без JSON-парсера): `set_camera`, `click_local`, `key`, `expect(selected, conflicts, camera.yaw/pitch, status)`. Затем — JSON, если понадобится внешний раннер. 8–10 сценариев («добавить панель в пол», «выбрать/удалить», «двигать мышью», «resize», «коллизия», «undo», «стандартный вид», «fullscreen/Esc») дадут больше, чем 100 тестов вёрстки.

---

## 3. Viewport: механика

### 3.1 Модель камеры

**Как сделано.** `Camera { target, yaw, pitch, roll, distance, fov, up }` (`crates/render/src/camera.rs:223-246`). Ключевое:

- `fov == 0` означает **ортографическую** проекцию; одна ветка в `half_height/clip/proj/ray` (`:283-365`).
- `basis()` — right/up/back с учётом `roll`; `eye() = target + back·distance` (`:266-280`).
- `clip(radius)` / `clip_bounds(bounds)` считают near/far от сцены, включая случай «камера почти в геометрии» (`:287-325`).
- `to_screen` и `ray` — из одной view-projection; depth в 0..1 (`:349-372`).
- `zoom_at(factor, anchor)`: точка под курсором **остаётся на месте** (`:373-381`).
- `pan(dx, dy, viewport_h)`: масштаб `2·half_height / h`, то есть панорамирование в мировых единицах, а не «на глаз» (`:382-388`).
- `orbit` с ограничением полюса, `orbit_about(pivot)` — жёсткий поворот вокруг точки под курсором (`:389-412`).
- `roll_by`, `rotate_in_view` — вращение вокруг экранных осей с пересчётом yaw/pitch/roll, без полюсного разрыва (`:414-458`); `orbit_unlimited` — переворот через полюс (`:451-458`).
- `set_view(StandardView)` сбрасывает roll (`:460-469`); `aligned_standard_view` — «какой вид сейчас» с допуском (`:471-497`).
- `fit(bounds)` по bounding sphere; `fit_aspect(bounds, aspect)` отодвигает камеру для портретного окна и **отказывается**, если фит невалиден (`:499-529`).
- `interpolate(a,b,s)` — линейно по target/distance/fov и по кратчайшей дуге yaw/roll, без quaternion-скачка у полюса (`:549-570`); `CameraAnim` + `ease_in_out` дают 0.45–0.5 с анимацию (`:79-188`).
- `view_angles` / `with_view_angles` — углы в градусах для HUD и для команд (`:585-625`); `is_valid()` — единая проверка на NaN/невалидность (`:572-583`).

**У нас.** `Camera { target, distance, yaw, pitch, fov_degrees }` (`src/scene/camera.rs:17-39`); `orbit`/`zoom`/`pan`/`fit_room`/`project`/`unproject` есть (`:98-161`), но нет roll, ортопроекции, near/far, `zoom_at`, `orbit_about`, `fit_aspect`, углов вида, анимации; `constrain_to_room` запрещает камере быть внутри комнаты (`:173-183`).

**Что взять по приоритету:**

1. `zoom_at` (курсор под Zoom — базовая привычка CAD).
2. `pan` в пикселях через `2·half_height / viewport_h` (сейчас `room.width/1000`, `src/app/viewport.rs:108` — неверно при зуме).
3. `fit_aspect` + `fit` от bounds выбранного/всей сцены.
4. `view_angles` + `set_view` (HUD «Yaw/Pitch/Roll» и сценарии).
5. `interpolate` + `CameraAnim` для стандартных видов/Home/Fit; отмена любым вводом.
6. `roll` и ортопроекция — когда появятся фасады/развёртки; поле `fov = 0` уже совместимо.
7. Убрать `constrain_to_room`, добавить near-plane клиппинг (см. 3.4/3.5) — иначе внутрь комнаты не заглянуть.

### 3.2 Один вход навигации и пресеты

**Как сделано.** `NavCaps { orbit, pick }` — что странице можно (`crates/ui-egui/src/navigation.rs:26-50`). `handle(app, ui, rect, resp, caps) -> CameraInput` — единственная точка ввода (`:576`); правило «не читай drags/wheel сам» проверяется тестом `hand_rolled_camera_input_is_rejected` (`:2036`). Пресеты — таблица `NavPreset { id, label, reverse_zoom, reverse_drag_zoom, middle_double_click, right_drag_orbits, bindings }`, где `bindings: &[NavBinding { button, keys, mode }]`, «самый специфичный первый» (`crates/ui-egui/src/prefs.rs:91-260`): Fusion, SolidWorks, Creo, NX, Inventor, Alias, Maya, Blender, Tinkercad, OpenSCAD, HFSS, Touchpad.

Порядок приоритетов (упрощённо, `navigation.rs:576-960`):

1. HUD/панель/меню под курсором → камера не получает ввод (`inside`, `covered`).
2. Space удерживается (и не печатается текст) → momentary **pan**, перекрывает всё.
3. Явный режим (navigation bar / spin) → он.
4. Zoom-shortcut drag → zoom от точки нажатия.
5. Left press: пресет (Alias/Maya) или Ctrl/Cmd+left по пустому месту → orbit; по геометрии — tool drag/selection.
6. Middle/right drag по пресету; режим **фиксируется на всё время drag** (отпустил Shift — не превратилось в pan).
7. Wheel/pinch → zoom с якорем под курсором; trackpad → pan/orbit.
8. Стрелки/Ctrl+цифры → анимированные виды.

Плюс важные мелочи: «нажатие ещё может стать кликом» (`could_any_button_be_click`) — правый drag начинает навигацию только после порога, а не съедает контекстное меню; `press_origin` — drag-zoom не уезжает за курсором; wrap курсора у края при orbit; middle-double-click = Fit; любой ввод отменяет анимацию; невалидная камера сбрасывается и фитится.

**Почему это работает:** один код на все камеры (viewport, Render, flat-страницы с `orbit: false`), пресеты — данные, а не ветвления; тесты проверяют таблицу, а не пиксели.

**У нас.** Ad-hoc в `Viewport::new` (`src/app/viewport.rs:63-256`): Alt+LMB orbit, MMB pan, wheel ±10%. Состояние `Gesture` есть, но **`Gesture::Drag` нигде не создаётся** — мышью панель не подвинуть (см. §4). Нет порогов, press-origin, приоритетов с тул-драгами, anchor-zoom, отмены анимации (её нет), пресетов.

**Что взять.** `src/scene/navigation.rs`:

```rust
pub struct NavCaps { pub orbit: bool, pub pick: bool }
pub enum NavMode { Orbit, Pan, Zoom }
pub struct NavBinding { button: MouseButton, mods: Mods, mode: NavMode }
pub struct NavPreset { id, bindings: &'static [NavBinding], reverse_zoom: bool, .. }
pub enum Gesture {
    None,
    Press { start: Point<Pixels>, count: usize },   // ещё не drag
    Orbit { pivot: Option<Vec3> },
    Pan { last: Point<Pixels> },
    Zoom { anchor: Option<Vec3> },
    ToolDrag { .. },                                 // панель/ручка
}
```

`handle(...)` возвращает `CameraInput` (hover, inside, mode, delta, pressed/released); `viewport.rs` только рисует и раздаёт `ToolDrag`. Дефолтный пресет — текущая раскладка (`pro100`: Alt+LMB orbit, MMB pan, wheel zoom), затем добавляем Fusion-подобный (MMB orbit / Shift+MMB pan, опционально). Пресеты — таблица на 3–5 записей, не 12.

### 3.3 Навигационный куб

**Как сделано.** Код рисует куб 112 px (`DESIGN_SIZE 164`, `HALF 40`, `INSET 0.68`): 6 квадратных граней по 9 копланарных патчей (центральный + 4 стороны + 4 угла), углы — отдельные цели; невидимые picking-регионы совпадают с проекцией (`crates/ui-egui/src/navigation_cube.rs:1-127`). Грани сортируются по глубине и отсеиваются, если смотрят от камеры; перспективное сокращение считается вручную (`project`, `inverse_focal_length`), поэтому куб не зависит от зума модели. Hover → подсветка и tooltip; клик → `navigate(app, None, Some(direction))`; вокруг — 4 стрелки орбиты, 2 крен-стрелки, Home и Fit; drag по кубу — орбита; подписи `FRONT · TOP` строятся из направления; всё работает при Y-up (`:218-350`). Каждый элемент публикует handle (`navigation_cube:top`, `axis_view:x`, `axis_view:home`).

**Почему.** Куб — дешёвый и точный способ «вернуться в вид» без клавиш; hover/подписи объясняют, куда попадёшь.

**У нас.** Нет ни триады, ни куба.

**Что взять.** Сначала — триада осей в углу (6 кликабельных концов: ±X/±Y/±Z + Home/Fit), рисуется кодом по `camera.basis()`; hit-test — по экранным отрезкам с допуском. Куб — позже, когда появятся ортовиды: реализация сводится к проекции 6 граней и 8 углов, но требует аккуратной сортировки/отсечения. Не тащить текстуры и анимацию куба в MVP.

### 3.4 Проекция, layout и DPI

**Как сделано.** `Proj { cam, vp, rect }` — world↔screen на кадр: `to_screen` и `ray` из одного `view_proj` (`crates/ui-egui/src/viewport.rs:355-380`). `Layout` разделяет: `viewport` (полный контур), `drawable` (без навигации/компаса), `middle` (где центр модели), `content`, `axis_view`, `navigation`, `confirm`, `usable` (`crates/ui-egui/src/viewport_layout.rs:8-30`). **Overlay резервирует место, но не меняет проекцию и пикинг** (`:1`); `free_rect` ищет свободный прямоугольник для плавающих панелей (`:40-80`); DPI учитывается через `pixels_per_point` отдельно от логических точек.

**Почему.** Иначе панель/лента «сдвигают» сцену и клики перестают попадать; фит начинает учитывать не ту геометрию.

**У нас — баг координатных пространств.** Обработчики мыши берут `event.position` (координаты окна) и `window.viewport_size()` (`src/app/viewport.rs:121-127,187-203,209-219`), а живопись проектирует в **размер окна** и прибавляет `bounds.origin` (`:242-256,334-390`). Canvas начинается ниже тулбара, поэтому нарисованная точка и луч клика расходятся на `bounds.origin`; аспект тоже считается по окну, а не по canvas. Тест «что-то нарисовалось» этого не ловит.

**Что взять.** Один `ViewportRect { origin, size }`, сохраняемый из `canvas` в `Rc<Cell<…>>`; все события переводятся в локальные координаты, `Proj`/камера работают только с `size`; HUD-зоны исключаются из `inside`. Отдельно: не перефичивать камеру на каждый resize (см. §4).

### 3.5 Пикинг, hover, overlays, gizmos

**Как сделано.**

- `ray_box(o, d, aabb, pad)` — slab-тест с допуском, возвращает `t` входа (`crates/ui-egui/src/viewport.rs:2513-2528`).
- `pick_cached` кэширует результат на кадр/позицию; `pick_hits` собирает кандидатов (body/face/edge/vertex/sketch/…) с `Near<T>` (ближайший или все, дедуп по target) (`:2573-2760`).
- Допуск пикинга — **от размера тела** (`pick_slack(size)`, `DisplayQuality::chord·4`), а не от камеры: иначе в большой сборке «пробиваешь» мелкую деталь (`:449-470`).
- `pick_through` — 9 фиксированных лучей в экранном диске ±6 px для «Select Other» (`:2642-2656`).
- Hover: `hover_highlight` рисует подсветку до/вместе с selection; selection-обводки рисуются поверх, включая скрытую моделью геометрию (`:6807`, `overlays` `:6944`); box-selection — лучами через углы рамки (`:5669`).
- Gizmos/ручки: отдельные hit-регионы в экранном пространстве, drag начинается только по ним; drag сцены — луч против плоскости (как и у нас), но через общий `Proj`.

**Почему.** Проекция коробки + «расстояние до центра» ошибается при окклюзии и частичном выходе за экран; луч в мире — точный и дешёвый для AABB (наши панели — ровно AABB).

**У нас.** `pick_panel` проецирует 8 углов, отбрасывает панель, если хоть один угол за камерой, проверяет выпуклую оболочку и выбирает по расстоянию камера→центр (`src/app/viewport.rs:262-291`). Нет hover, нет допуска, нет приоритета «панель vs стена» по `t`, нет окклюзии. Сценарии «панель за панелью» и «панель частично за камерой» дадут неверный выбор.

**Что взять.** `ray_box` + нормаль грани из slab (для drag-плоскости), выбор по минимальному `t > 0`, `hover: Option<usize>` в состоянии, подсветка (другой цвет грани/контура), клик-слоп 3 px (у нас есть, `:18`), drag — луч против плоскости ближайшей грани с `t > 0`. Допуск — 0.5–1 px в экранном пространстве только для курса, в мире — 0 (AABB точный).

### 3.6 Камера как команда

**Как сделано.** `view.navigate` (`crates/engine/src/cmd/view_navigation.rs:514-632`) принимает `camera` + `viewport` и один из вариантов: `motion: pan|orbit|zoom` + `delta`/`factor`/`pivot`/`anchor`/`free_orbit`, либо `action: left|right|up|down|clockwise|counterclockwise|home|fit`, либо `direction`; возвращает новую камеру и `fit`. Валидация жёсткая: камера finite, `0 ≤ fov < π`, `|pitch| ≤ π/2`, delta ≤ 10⁴ px, factor 0.05–20, viewport 1..10⁶; невалидный результат — ошибка, а не «как получилось». UI-путь `camera_motion` подставляет `projection(app, rect).cam` и `viewport` и вызывает `app.run("view.navigate", …)` (`crates/ui-egui/src/navigation.rs:539-547`).

**Почему.** Камера — тоже состояние; если UI двигает её напрямую, агент/скрипт/тест не могут повторить вид, а undo/сценарии расходятся.

**У нас.** Камера — публичное поле `AppState`, мутируется из обработчиков и тулбара напрямую (`src/app/viewport.rs:99,109,240`; `src/app/root.rs:801`).

**Что взять.** `CameraRequest { Orbit { delta, pivot }, Pan { delta_px }, ZoomAt { factor, anchor }, SetView { view }, Fit { bounds }, Home }` + `Camera::apply(request, viewport)`; UI и тесты зовут одно и то же. JSON/Schema — позже, когда появится автоматизация; enum уже даёт детерминизм.

### 3.7 Производительность

**Как сделано.** Сцена кэшируется; перетаскиваемая деталь рисуется отдельным слоем: статическая сцена не пересобирается, двигается только матрица на GPU (`crates/ui-egui/src/viewport_drag_layer.rs:1-15`). Near/far и AO берутся из bounds сцены. Пики кэшируются. Перерисовка — по событию/анимации, не «каждый кадр всегда».

**У нас.** `SceneDescription::build` вызывается на каждый `render` (`src/app/viewport.rs:55-60`), при этом каждый mouse-move вызывает `replace_panel` + `refresh_conflicts` + перерисовку — на 100+ панелях это заметно. `refresh_conflicts` пересчитывает всё.

**Что взять (после MVP-корректности):** кэш сцены по `(project revision, camera yaw/pitch/distance/target, selection, conflicts)`; при drag панели — рисовать сцену без перетаскиваемой + её примитивы со смещением; конфликты пересчитывать по изменённым парам, а не всё. Не тащить GPU drag layer.

---

## 4. Найденные у нас баги и разрывы, которые лечатся этими практиками

| # | Что | Где | Почему это баг | Как лечить |
|---|---|---|---|---|
| 1 | Клик и живопись в разных координатах | `src/app/viewport.rs:121-127,187-203,209-219` vs `:242-256,334-390` | Проекция считается по размеру окна и сдвигается на `bounds.origin`, события — в координатах окна без сдвига; клик по панели ниже тулбара попадает мимо | Один `ViewportRect`, локальные координаты, `Proj` |
| 2 | Перетаскивание панели мышью недостижимо | `Gesture::Drag` только матчится (`src/app/viewport.rs:111`), не создаётся | Press → mouse_up = выбор; drag-ветка мертва | Машина состояний `Press → threshold → ToolDrag` |
| 3 | Камера сбрасывается при любом resize | `src/app/root.rs:447-456` | Окно/полноэкран/панель меняют размер → `fit_room` затирает зум пользователя | Fit один раз или по команде; хранить камеру |
| 4 | Фокус крадётся каждый кадр | `src/app/root.rs:941` | Будущий ввод текста/меню не получит фокус | `focus` при монтировании/клике |
| 5 | Пикинг по оболочке и центру | `src/app/viewport.rs:262-291` | Окклюзия/частичный выход/перекрытие дают неверную панель; нет hover | `ray_box` в мире, `t`, hover |
| 6 | Нет near-клиппинга; камера заперта снаружи комнаты | `src/app/viewport.rs:349-358`; `src/scene/camera.rs:173-183` | Внутрь комнаты не заглянуть, квад с углом за камерой исчезает целиком | Клиппинг полигона; убрать constrain |
| 7 | Панорамирование неверного масштаба | `src/app/viewport.rs:108` (`room.width/1000`) + `camera.rs:111` | При зуме скорость пана не меняется | `2·half_height / viewport_h` |
| 8 | Зум без якоря и без величины дельты | `src/app/viewport.rs:233-241` | Trackpad шлёт много мелких дельт → скачки; зум всегда в центр | `exp(k·delta)` + `zoom_at(cursor)` |
| 9 | Resize-ручки не рисуются | `src/app/root.rs:341-381`; ни одного использования вне тестов | Модель есть, UI нет | Ручки в overlays + hit-test |
| 10 | 33 литеральных цвета | `src/app/toolbar.rs:22`, `status_line.rs:46,53`, `settings.rs:76,82,139…`, `viewport.rs:66` | Тема/контраст невозможны; цвета расходятся | `Tokens` + guard-тест |
| 11 | Клавиши без гейта ввода и конфликт `D` | `src/app/root.rs:297-328` | `D` двигает вместо удаления (issue 10), шорткаты сработают в поле ввода | `KeyMap` + contexts + reserved |
| 12 | Двойной клик по невыбранной панели ничего не открывает | `src/app/viewport.rs:179-182` | `open_settings` требует `selected`, а выбор происходит ниже | Сначала pick, потом действие |

Отдельно: `resize_handles` пересчитываются на каждый кадр и не кэшируются; статусная строка — одна строка текста, режим дублируется в тулбаре; меню/тултипов/курсоров нет. Это не «баги», но прямые кандидаты на кит.

---

## 5. Приоритеты: что брать и в каком порядке

| # | Практика | Impact | Effort | Первый шаг |
|---|---|---|---|---|
| 1 | Токены + guard на литералы | High | S | `src/theme`, замена 33 цветов, тест-скан |
| 2 | `ViewportRect` + локальные координаты | High | S | `Proj`-аналог, починить клики/аспект |
| 3 | Камера: `zoom_at`, `pan_px`, `fit_aspect`, `view_angles` | High | S | методы + unit-тесты |
| 4 | `ray_box`-пикинг + hover | High | S | `src/scene/picking.rs`, переписать `pick_panel` |
| 5 | Машина состояний ввода + drag панели | High | M | `src/scene/navigation.rs`, `Gesture`/порог/плоскость |
| 6 | Near-клиппинг + камера внутри комнаты | High | S–M | клиппинг квадов, убрать `constrain_to_room` |
| 7 | `UiCommand` + `Engine::execute` | High | M | 10 команд, enabled-причины, undo-флаг |
| 8 | Кит: Button/Row/Dialog/Menu/Tooltip | High | M | `src/ui/` + перенос настроек панели |
| 9 | Структурный status bar (items + actions) | Med | S | `StatusItem`, клики, конфликты |
| 10 | `Prefs` + serde + migrate | Med | M | таблица полей, файл, reset |
| 11 | Сценарные тесты (Rust-таблица) | High | M | 8 сценариев на `TestAppContext` |
| 12 | Анимация видов + Home/Fit | Med | S | `CameraAnim`-аналог на таймере |
| 13 | Нав-триада (потом куб) | Med | M | 6 целей + Home/Fit |
| 14 | Layout insets для будущих панелей | Low | M | `Layout { viewport, drawable }` |
| 15 | i18n по id | Med | S | `tr()` + en/ru |
| 16 | Light-тема, toolbar overflow, куб, JSON-сценарии | Low | L | после MVP |

---

## 6. План внедрения

### Фаза A — «перестать врать в координатах и камере» (S, ~1–2 дня)

1. `src/theme/mod.rs`: `Tokens` (~30 ролей), dark-палитра, роли сцены; заменить литералы в `src/app/**` и `src/scene/describe.rs`.
2. Guard-тесты: нет `rgb(`/`rgba(`/`hsla(` вне `src/theme` (обход `std::fs`, как `no_gpu_in_domain`); нет `gpui::` в `document/engine/geometry/tests`.
3. `ViewportRect`: сохранять `bounds` canvas (`Rc<Cell<Option<Bounds<Pixels>>>>`), перевести события и проекцию в локальные координаты; аспект — от canvas.
4. `Proj`-аналог: `to_screen`, `ray`, `pick` по лучу; hover-состояние; убрать hull-пикинг.
5. Камера: `zoom_at`, `pan_pixels`, `fit_bounds(aspect)`, `view_angles`, `interpolate`/`CameraAnim`, `ray`; тесты «якорь зуме не уезжает», «пан 1:1 при двух зумах», «fit при aspect < 1», «полюс не даёт NaN».
6. Клиппинг near: квады режутся по near-плоскости (Sutherland–Hodgman в view space), камера может войти в комнату; `constrain_to_room` удалить (тест «камера внутри комнаты видит дальнюю стену»).
7. Починить `refit_if_resized` (только первый кадр/явный Fit) и `window.focus` (один раз).
8. Drag: `Press → (порог 3 px) → ToolDrag`, плоскость по ближайшей грани и `ray-plane`, отмена по Esc.

**DoD:** клик по панели при непустом тулбаре выбирает её; drag двигает; зум к курсору; resize окна не сбрасывает вид; изнутри комнаты видно интерьер; тесты на каждый пункт.

### Фаза B — «команды и кит» (M, ~3–4 дня)

1. `UiCommand` + `Engine::execute`; перевести тулбар, меню, клавиши, настройки; `enabled()` с причиной.
2. `src/ui/`: `Button`, `Row`/`Field` (scrub + stepper), `Dialog`/`Confirm`, `Menu`, `Tooltip`; переписать модалку панели на кит, один validate.
3. Status bar: `StatusItem { kind, label, value, action }`, конфликты кликабельны (цикл по конфликтным панелям), mode — меню.
4. `Prefs` + файл + `migrate` + reset page; настройки — `Window` со страницами (пока 3–4).
5. Клавиатура: `KeyMap`-таблица, `RESERVED`, contexts, `EscapeScope`; решить конфликт `D` (issue 10 требует delete — вернуть Delete/Backspace + D по спецификации).
6. Сценарии: Rust-раннер + 8 сценариев (add/select/delete/drag/resize/collision/undo/view/fullscreen).
7. Триада осей + Home/Fit в углу; hover/курсоры (`Grab`, `Grabbing`, `ZoomIn`, `PointingHand`).

**DoD:** ни один клик/шорткат не мутирует модель в обход `execute`; диалог — форма; статус кликабелен; 8 сценариев зелёные.

### Фаза C — «продуктовые удобства» (M–L, после MVP)

- Навигационный куб (грани/углы/крен), ортопроекция и вид-углы в HUD.
- Кэш сцены и раздельная отрисовка перетаскиваемой панели; пересчёт конфликтов по изменённым.
- i18n (en/ru + ids), light-тема, overflow тулбара, поиск команд (палитра), JSON-сценарии/handles, схема команд для агента.
- Не раньше: ribbon/compact, 20 тем, control-канал, 3D mouse, wasm.

---

## 7. Что не копировать

- **256 токенов × 20 тем × colour-vision.** Нам хватит 25–35 ролей и двух тем.
- **Universal panel host** (dock/float/split/tab, `panel_host.rs` 451 стр.): у нас фиксированный shell и модалки.
- **AST-guard `xtask ui-containers`** (~1k строк на `syn`): правило — да, инструмент — нет; grep-тест достаточен.
- **574 команды, 151 сценарий, `prefs.rs` 11.8k, gallery 3.2k, control-канал/MCP, 3D mouse, trackpad coast, cursor wrap, drag layer на GPU, wasm.**
- **Дизайн-система ради дизайн-системы:** галерея всех элементов и CPU-скриншоты — не для MVP.
- **Архитектурный перфекционизм:** не заводить 5 крейтов сейчас; достаточно модулей `theme`, `ui`, `scene/navigation`, `scene/picking`, `engine/command`.

---

## 8. Лицензия и границы

SolidCraft — **Apache-2.0**. Идеи, алгоритмы и архитектурные приёмы можно использовать свободно; **прямое копирование кода** требует сохранения copyright/NOTICE и указания изменений — проще писать своё по мотивам. Их собственные правила (clean-room, запрет GPL/LGPL и копирования чужих CAD) — не наши обязательства, но полезный ориентир: не тащить иконки/тексты/шаблоны из коммерческих CAD.

---

## 9. Опорные файлы

**UI**

- `skills/solidcraft-ui/SKILL.md`, `skills/solidcraft-commands/SKILL.md`, `skills/solidcraft-ui-text/SKILL.md`, `skills/solidcraft-preferences/SKILL.md`, `skills/solidcraft-tests/SKILL.md`
- `docs/ui-kit.md`, `docs/ribbon-layout.md`, `docs/ui-container-audit.md`, `docs/theme-colour-audit.md`
- `crates/theme/src/lib.rs`, `crates/theme/src/palettes.rs`
- `crates/ui-egui/src/ui_kit/container.rs`, `layout.rs`, `panel.rs`, `confirm.rs`, `menu.rs`, `viewport_status.rs`
- `crates/ui-egui/src/status_bar.rs`, `ribbon.rs`, `prefs.rs`, `keymap.rs`, `scenario.rs`
- `crates/engine/src/cmd/mod.rs`, `crates/engine/src/lib.rs:1659`
- `xtask/src/ui_containers.rs`, `crates/ui-egui/src/ui_kit_guard_tests.rs`

**Viewport**

- `crates/render/src/camera.rs`
- `crates/ui-egui/src/navigation.rs`, `navigation_cube.rs`, `viewport_layout.rs`, `viewport.rs` (фрагменты), `viewport_drag_layer.rs`
- `crates/engine/src/cmd/view_navigation.rs`, `crates/engine/src/schema/view_navigation.rs`
- `crates/ui-egui/tests/scenarios/navigation_cube_*.json`, `crates/ui-egui/src/scenario.rs`

**Наш код, который это лечит**

- `src/app/viewport.rs`, `src/app/root.rs`, `src/app/toolbar.rs`, `src/app/status_line.rs`, `src/app/settings.rs`
- `src/scene/camera.rs`, `src/scene/describe.rs`, `src/scene/pick.rs`
- `src/engine/command.rs`, `src/engine/engine.rs`, `src/app/mod.rs`
- `tests/no_gpu_in_domain.rs`, `tests/app_ui.rs`
