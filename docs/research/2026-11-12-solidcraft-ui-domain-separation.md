# SolidCraft: как UI отделён от домена, как разбит на окна и меню

- **Источник:** `bherbruck/solidcraft` (в `Cargo.toml` — `repository = "https://github.com/bherbruck/solidcraft"`), ветка `main`, коммит `cf34b56f`, shallow-клон в `reference/solidcraft/`. Лицензия MIT OR Apache-2.0. Номера строк — по этому клону.
- **Наш проект:** `pro100r` — Rust + GPUI (`gpui-pre 0.3.11`), MVP мебельного CAD: комнаты, панели (ДСП/МДФ), коллизии.
- **Дата:** 2026-11-12.
- **Статус:** анализ кода и документации. Из SolidCraft ничего не запускалось, не собиралось и не копировалось.
- **Смежный отчёт:** `docs/research/2026-11-09-solidcraft-ui-viewport.md` (viewport, камера, токены, киты, сценарии тестов). Здесь — **границы крейтов и слой «окна/меню»**; то, что уже разобрано там, не повторяется.

---

## 0. TL;DR

1. **Разделение — на уровне Cargo-крейтов, а не модулей.** 25 крейтов + 3 приложения: домен (`geom → sketch/kernel/render → doc → io → engine`) физически не может импортировать UI, потому что `ui-egui` — отдельный пакет, который от него зависит, а не наоборот.
2. **`crates/ui-egui` — лист графа и единственное место egui.** Домен живёт без окна: `apps/solidcraft-cli` и `crates/mcp` гоняют те же команды headless (`apps/solidcraft-cli/Cargo.toml:30-36`, `crates/mcp/Cargo.toml:11-15`).
3. **Правило «ниже L5 нет egui/winit/wgpu/rfd» — исполняемое.** `UI_CRATES` + `UI_MIN_LAYER = 5` (`xtask/src/layers.rs:105-108`), проверка на графе из `cargo metadata`, падение сборки с внятным текстом (`:244-246`, `:177-179`).
4. **Новый крейт нельзя добавить молча:** он обязан получить строку в `TABLE` (`xtask/src/layers.rs:43-88`), иначе `Violation::Unregistered` (`:196-199`).
5. **Шов «домен ↔ UI» — реестр команд как чистые данные.** `CommandSpec` (`crates/engine/src/cmd/mod.rs:159-187`) содержит только `&'static str` и fn-указатели; один вход `Session::execute(id, params)` (`crates/engine/src/lib.rs:1659`); UI-обёртка `SolveApp::run` (`crates/ui-egui/src/lib.rs:1298-1334`).
6. **Два входа в команду:** программный (`engine.execute` / `app.run`, никогда не открывает диалоги) и интерактивный (`app.start`, запускает инструмент/диалог). Диалог — форма, собирающая параметры команды (`skills/solidcraft-commands/SKILL.md:22-26`).
7. **Единого типа «окно» нет.** Есть три независимых слоя: хром (`Container` + `Surface`), композиции контента (`Panel`/`Window`/`Confirm`/`Menu`), и доменная модель раскладки в движке (`crates/engine/src/panels/`, без egui).
8. **`ui_kit::Container` — единственный конструктор внешних хостов**, с 13 семантическими `Surface` (`crates/ui-egui/src/ui_kit/container.rs:417-445`). Сырые `egui::Window/Area/Panel/Modal/Popup` запрещены AST-сканером `cargo xtask ui-containers` (`docs/ui-container-audit.md:65-70`).
9. **Меню — данные.** Пункт — `ui_kit::Item` (`crates/ui-egui/src/ui_kit/menu.rs:12`) или `app_bar::FileRow` (`app_bar.rs:848`); доступность/иконка/подпись/шорткат по умолчанию приходят из `CommandSpec::info()` (`crates/engine/src/cmd/mod.rs:276,294-306`); диспатч — по строковому id в `app.run`/`app.start` (`context_menu.rs:1955-1957`).
10. **Лента — таблица id-строк в UI-крейте** (`SECTIONS`, `workspace.rs:108`) + склейка с реестром движка (`layout()`, `:534`); геометрия укладки — чистая функция `fit(panels, room)` (`ribbon.rs:106`), поэтому не мерцает.

Порядок внедрения у нас — §7. Цена и оговорки — §8.

---

## 1. Карта репозитория

### 1.1 Три уровня изоляции

```
reference/solidcraft/
├── Cargo.toml          workspace: members = ["crates/*", "apps/*", "xtask"]
├── crates/             25 крейтов: домен, движок, UI, shared-крейты
├── apps/               3 бинаря: desktop, CLI, web (wasm)
├── solidcore/          ЧУЖОЕ дерево: vendored B-rep-ядро, отдельный workspace, exclude
├── vendor/             чужие крейты с локальными патчами (egui-wgpu, winit), тоже exclude
├── xtask/              свои проверки: layers, shared, ui-containers, ci, wasm…
└── assets/, docs/, skills/, tests/
```

`members = ["crates/*", "apps/*", "xtask"]`, `exclude = ["solidcore", "vendor"]` (`Cargo.toml:3-6`). Чужое ядро — не член workspace, поэтому проверка слоёв его не классифицирует: к нему ведут отдельные проверки шва (`xtask/src/layers.rs:22-25`).

### 1.2 Слои — по реальной таблице, а не по докам

Авторитет — `TABLE` (`xtask/src/layers.rs:43-88`). `docs/architecture.md:4-14` — подмножество: в доке нет `smlib`, `step`, `space-mouse`, `derive`, `3dx-client`, `profile`, `testkit`.

| Слой | Крейты | Роль |
|---|---|---|
| L0 | `geom`, `space-mouse` | векторы, плоскости, профили, меши, меры; дескрипторы 3D-мыши |
| L0 standalone | `derive`, `3dx-client`, `profile` | proc-macro; клиент драйвера 3Dconnexion; профайлер (без workspace-зависимостей) |
| L1 | `sketch`, `smlib`, `step`, `kernel`, `render`, `dynamics` | солвер; safe-обёртка ядра; STEP как данные; граница B-rep; view-математика; динамика |
| L2 | `doc` | параметры, выражения, таймлайн фич, инкрементальный пересчёт |
| L3 | `io` | файлы проектов, STL/OBJ/STEP/3MF/glTF |
| L4 | `engine` | сессия, **реестр команд**, undo/redo, раскладка панелей |
| L5 | `gpu`, **`ui-egui`**, `mcp` | конвейеры GPU; **egui-фронтенд**; MCP-инструменты |
| shared | `color`, `ui-registry`, `ui-text`, `mcp-server`, `theme`, `control`, `control-egui` | переиспользуемо другими фронтендами; тулкиты разрешены |
| apps | `solidcraft`, `solidcraft-cli`, `solidcraft-web` | Exempt: правила слоёв на них не действуют |

Внутри слоя разрешены только рёбра из `INTRA_LAYER_ORDER` (`xtask/src/layers.rs:93`): `gpu → ui-egui`, `gpu → mcp`, `smlib → kernel`, `step → kernel`.

### 1.3 Масштаб, который не надо копировать

| Метрика | Значение |
|---|---|
| Наш код (`crates` + `apps` + `xtask`) | 1 991 `.rs`, ~1,10 млн строк |
| Vendored ядро `solidcore/` | 1 716 `.rs`, ~1,41 млн строк |
| `crates/ui-egui` | 500 `.rs`, ~393 тыс. строк |
| `crates/engine/src/panels/` (домен раскладки) | ~7,7 тыс. строк продакшена + 7,8 тыс. тестов |
| Крейтов / приложений | 25 / 3 |

Это продуктовый масштаб. Переносить надо **инварианты и приёмы**, не структуру каталогов и не объём.

---

## 2. Как домен и UI разведены на уровне крейтов

### 2.1 Направление зависимостей — читается из манифестов

**Домен (L4) не знает про UI** (`crates/engine/Cargo.toml:37-47`): `solidcore-record`, `solidcraft-color`, `-control`, `-geom`, `-sketch`, `-kernel`, `-doc`, `-io`, `-render`, `-profile` + внешние. Ни `egui`/`eframe`/`winit`/`wgpu`/`rfd`, ни `solidcraft-ui-*`, ни `solidcraft-theme`. Так же `doc` (`crates/doc/Cargo.toml:11-25`), `io`, `kernel`, `smlib`.

**UI (L5) зависит от домена** (`crates/ui-egui/Cargo.toml:11-25`):

```toml
solidcraft-engine = { workspace = true }
solidcraft-control = { workspace = true }
solidcraft-control-egui = { workspace = true }
solidcraft-ui-registry = { workspace = true }
solidcraft-color / -ui-text / -theme = ...
egui = { workspace = true }
egui-wgpu = { workspace = true }
solidcraft-gpu = { workspace = true }
```

Обратного ребра нет: строки `solidcraft-ui-egui` в `crates/engine/Cargo.toml` не существует, и появиться ей не даст `cargo xtask layers`.

Сам крейт объявляет себя тонким (проверено лично, `crates/ui-egui/src/lib.rs:1-8`):

> A thin shell over `solidcraft_engine::Session`: panels read engine state and act through commands (`SolveApp::run`). **Nothing here owns design data.**

**Кто вообще тянет тулкиты** (grep по `crates/*/Cargo.toml`): `egui` — `theme`, `ui-registry`, `control-egui`, `ui-egui`; `egui-wgpu` — `ui-egui`; `wgpu` — `gpu` (L5). Ни один крейт L0–L4 — нет.

### 2.2 Правило «домен не знает ни команд, ни UI»

`docs/book/src/dev/architecture.md:14-20` формулирует четыре следствия, и они проверяемы:

- **`crates/doc` не знает ни команд, ни UI** — только параметры, таймлайн и компонентное дерево.
- **Всё, что может сделать пользователь, — команда** в `crates/engine`.
- **Фронтенд сменяем**: ниже `ui-egui` нет egui; CLI и MCP работают на том же движке без окна.
- **Только `crates/kernel` касается `truck`** — оговорка: `truck` в дереве не найден вообще (0 в `Cargo.lock`), ядро на `solidcore`; доки здесь отстали.

### 2.3 Шов проверяется исполнением, а не декларацией

Три фронтенда над одним движком — это и есть доказательство, что граница настоящая:

| Фронтенд | Зависит от | UI-тулкит |
|---|---|---|
| `apps/solidcraft` (desktop) | `engine, control, gpu, ui-egui, ui-text, theme, space-mouse, eframe` | да |
| `apps/solidcraft-cli` (headless) | `engine, gpu, mcp` | нет |
| `apps/solidcraft-web` (wasm) | `engine, control, ui-egui, ui-text, egui` (eframe только wasm32) | да, в браузере |
| `crates/mcp` (L5) | `engine, control, mcp-server` | нет |

Плюс `crates/control` (протокол, «no UI toolkit», `crates/control/Cargo.toml:2-3`) отделён от `crates/control-egui` (только `ui.screenshot`/`ui.resize`, `crates/control-egui/src/lib.rs:1-3`). Один и тот же `Session::execute` доступен из CLI, из MCP по JSON-RPC и из канала управления.

---

## 3. Чем это держится принудительно

Разделение «на честном слове» разваливается за месяц. У SolidCraft оно превращено в проверки сборки.

### 3.1 `cargo xtask layers` — главный страж

Модель строится из `cargo metadata --format-version 1 --no-deps` (`xtask/src/main.rs:232-238,271-306`), дальше три проверки (`:291-294`), при нарушениях — печать и `ExitCode::FAILURE` (`:300-304`).

Правила — `check_with` (`xtask/src/layers.rs:188-252`), типы нарушений — `Violation` (`:152-160`), тексты (`:162-185`):

| Нарушение | Когда | Строки |
|---|---|---|
| `Unregistered` | крейт не описан в `TABLE` → «register it in xtask/src/layers.rs TABLE» | `:196-199` |
| `Upward` | ребро вверх или вбок вне `INTRA_LAYER_ORDER` | `:233-241` |
| `StandaloneHasWorkspaceDep` | standalone-крейт зависит от workspace-крейта | `:210-213` |
| `TestkitAsNormalDep` | `testkit` не как dev-dependency | `:227-230` |
| `SharedDependsOnApp` | shared-крейт зависит от не-shared | `:214-223` |
| `UiBelowL5` | L0–L4 зависит от тулкита | `:244-246` |

Ключевое правило «ниже L5 нет egui» — это данные, а не договорённость:

```rust
// xtask/src/layers.rs:105,108
pub const UI_CRATES: &[&str] = &["egui", "eframe", "egui-wgpu", "wgpu", "winit", "egui_kittest", "rfd", "bevy*"];
pub const UI_MIN_LAYER: u8 = 5;

// xtask/src/layers.rs:244-246
} else if class != Class::Shared && layer < UI_MIN_LAYER && is_ui_crate(&d.name) {
    out.push(Violation::UiBelowL5 { krate: c.name.clone(), dep: d.name.clone(), layer });
```

Свои же правила покрыты тестами: `ui_crates_below_l6_flagged` (`:545-553` — проверяет, что `solidcraft-engine → egui` даёт `layer: 4`), `upward_dependency_flagged` (`:523-526`), `shared_crate_must_not_depend_on_layered_crates` (`:577-584`), `unregistered_crate_is_error` (`:552-559`).

### 3.2 `cargo xtask shared` — доказательство извлекаемости

Список рёбер проверяет только то, что заявлено. Shared-крейты проверяются сильнее: крейт копируется вместе со своим shared-замыканием в `target/xtask-shared/<crate>/`, в манифесте выбрасываются все path-зависимости, кроме скопированных shared, и запускается `cargo test --workspace` (`xtask/src/shared.rs:1-12,71-74,94-160`). Скрытая связь с app-крейтом просто не соберётся. Плюс статические требования: `[lints] workspace = true`, лицензия, `README.md` рядом (`:167-205`).

### 3.3 `cargo xtask ui-containers` — guard на уровне AST

Единственный source-level гейт UI: рекурсивно парсит Rust всех крейтов и приложений (включая будущие) и запрещает сырые `Area`, `Panel`, `Window`, `Modal`, `CentralPanel`, `Popup`, `SubMenu`, алиасы, реэкспорты, ссылки на конструкторы, struct literals, хосты под макросами и приватные импорты. Единственное исключение — ровно `crates/ui-egui/src/ui_kit/container.rs` (`xtask/src/ui_containers.rs:1-3,323`; `docs/ui-container-audit.md:65-80`). Host API — default-deny: новый конструктор egui отвергается автоматически.

### 3.4 Где запускается

- CI «Format and repository checks»: `cargo xtask layers` (`.github/workflows/ci.yml:424-425`), `cargo xtask ui-containers` + тесты (`:426-429`).
- Локально `cargo xtask ci`: fmt, assets, icons, licences, lists, skills, **layers**, shared, ui-containers, mesh-decisions, clippy `-D warnings`, затем тесты (`xtask/src/main.rs:468-489`).
- `cargo xtask wasm` — все `Layer`/`Shared` + web под wasm32 (`:441-464`).

### 3.5 Где правило **не** обеспечено (важно не идеализировать)

1. **Проверка смотрит только прямые рёбра** (`xtask/src/layers.rs:204-247`). Утверждение `docs/layers.md:22` — «The check follows workspace dependencies, so a crate below L5 cannot reach a toolkit through a shared crate either» — кодом **не обеспечено**: `theme`/`ui-registry`/`control-egui` — shared, зависят от egui, а любой слой вправе зависеть от shared (`:226`). Инвариант сегодня держится составом дерева: единственный потребитель этих трёх крейтов — `ui-egui`. Первый же `doc → theme` пройдёт проверку и притащит egui в L2.
2. **`Class::Exempt`** — `apps/*` и `xtask` вне правил (`:20-21,84-87,200-202`): ничто не мешает CLI потянуть egui.
3. **Shared-крейты вне порядка слоёв** и им можно egui/wgpu/winit (`:22-26,36`).
4. Доки расходятся с кодом: `AGENTS.md:15` и `docs/book/src/dev/architecture.md:14` всё ещё говорят про `truck`.

Вывод для нас: у правил должен быть **транзитивный** вариант проверки (замыкание зависимостей по тулкитам), иначе дыра №1 воспроизведётся у нас на первом же «удобном» крейте.

---

## 4. Шов «домен ↔ UI»: команды

### 4.1 `CommandSpec` — данные, в которых нет ни одного типа тулкита

`crates/engine/src/cmd/mod.rs:159-187`:

```rust
pub struct CommandSpec {
    pub id: &'static str,
    pub label: &'static str,
    /// Toolbar tab (`SOLID`, `SKETCH`…); empty = not on the toolbar.
    pub tab: &'static str,
    /// Toolbar panel (`CREATE`, `MODIFY`…).
    pub panel: &'static str,
    pub icon: &'static str,
    pub shortcut: Option<&'static str>,
    pub params: &'static str,          // однострочная документация параметров
    pub enabled: Enabled,              // fn(&Session) -> Result<(), String>; Err = tooltip выключенной кнопки
    pub run: Run,                      // fn(&mut Session, &Value) -> Result<Value>
    pub undoable: bool,
    pub live: Option<LiveRun>,
    pub reads_model: bool,
    pub planned: Option<&'static str>,
    pub contract: Option<&'static dyn crate::schema::Contract>,
    pub output: Option<SchemaFn>,
}
```

Здесь же лежат **UI-подсказки**: вкладка, панель, иконка, шорткат по умолчанию, док-строка параметров. То есть меню и лента не хранят своё описание команд — они его *читают*. Объявление команды (`docs/book/src/dev/commands.md:8-15`):

```rust
CommandSpec::new("solid.fillet", "Fillet", fillet)
    .at("SOLID", "MODIFY")      // вкладка и панель ленты ("" = не на ленте)
    .icon("fillet")
    .key("F")                   // шорткат по умолчанию
    .params("edges: [[x,y,z] | {body, index}]; radius: expr; …"),
```

Реестр отдаёт наружу `Vec<CommandInfo>` (в т.ч. командой `engine.commands`, `crates/engine/src/cmd/inspect.rs:153,722`), поэтому «что умеет домен» может спросить любой фронтенд — и спросить без egui.

### 4.2 Один вход: `Session::execute`

```rust
// crates/engine/src/lib.rs:1659
pub fn execute(&mut self, id: &str, params: &Value) -> Result<Value> {
```

Внутри, до `run`: `enabled`, проверка хоста, снимок документа для undo, маппинг пиков в систему компонента, `catch_unwind` (`:1679-1712`). Контракт: упавшая или паникующая команда **не меняет документ** (`:1648-1651`); undoable — по умолчанию (снимок документа перед запуском). Ошибки типизированы: `UnknownCommand`, `Disabled`, `BadParams`, `Refused`, `Internal` (`crates/engine/src/lib.rs:82`, `crates/engine/src/cmd/mod.rs:261-269`).

### 4.3 Два входа из UI: программный и интерактивный

`SolveApp::run` (`crates/ui-egui/src/lib.rs:1298-1334`) — тонкая обёртка: панельные проверки, защита от файловых операций, затем

```rust
let r = self.session.execute(id, &params).map_err(|e| e.to_string())
    .and_then(|reply| { render_workspace::apply_command(self, id, &reply)?; Ok(reply) });
```

— то есть UI добавляет **только пост-эффекты** (камера, fit, render workspace, тосты), не логику команды.

`SolveApp::start` (`:1709-1713`) — второй вход: «Start a command the way a toolbar click does». Инвариант из `skills/solidcraft-commands/SKILL.md:22-26`:

> `engine.execute` runs the JSON form. **Only toolbar clicks (`ui.start`) start interactive tools and dialogs**, which then run commands. A dialog is a front-end form that builds the parameters.

Отсюда: искать в UI «второй редактор модели» бессмысленно — диалог не мутирует документ, он собирает JSON и отдаёт команде.

### 4.4 Обратная инверсия: домен объявляет хук, UI подставляет замыкание

Домену иногда нужно спросить UI, не зная про него: `CommandCheck = Arc<dyn Fn(&str, &Value, &Session) -> Result<(), String>>` (`crates/engine/src/lib.rs:460-463`, установка `:946-967`), `EasyPrintUpload` (`:466-468`), `set_render_viewport` (`:1049`). На стороне UI — `Services` с замыканиями для файловых диалогов, HTTP, keychain, установки (`crates/ui-egui/src/lib.rs:457-508`).

Это правильный способ инверсии: **тип-замыкание в домене, реализация в UI**, а не trait с типами тулкита.

### 4.5 `crates/ui-registry` — ручки виджетов отдельно от приложения

Реестр кадра: `publish_handle/publish_rect/publish_count`, чтение `handle_at/rect_of/count_of`, очистка в начале кадра (`crates/ui-registry/src/lib.rs:1-19,23-79`). Зависимость ровно одна — `egui` (`crates/ui-registry/Cargo.toml:11-12`). Смысл отдельного shared-крейта: «It depends only on `egui` and holds no app types, so any UI component can publish without depending on the app» (`crates/ui-registry/README.md:1-6`).

Практический выигрыш: сценарии, тесты и канал управления адресуют виджеты **по имени, а не по пикселям** — отсюда 151 JSON-сценарий в `crates/ui-egui/tests/scenarios/`.

---

## 5. Как UI разбит на окна

### 5.1 Главный ответ: единого `Window` нет — есть три слоя

| Слой | Что это | Где живёт | Кто владеет |
|---|---|---|---|
| **1. Хром** | `Container` + `Surface`: рамка, тень, скругления, z-order, модальность, blur | `crates/ui-egui/src/ui_kit/container.rs` | UI-кит (единственная фабрика) |
| **2. Композиция контента** | `Panel` (карточка/панель), `Window` (системное окно), `Confirm` (модалка), `Menu` | `ui_kit/panel.rs`, `confirm.rs`, `menu.rs` | UI-кит, поверх `Container` |
| **3. Домен раскладки** | `Zone`, `Section`, `Column`, `Layout`, `PanelSpec`, `PanelRegistry` | `crates/engine/src/panels/` | Движок, **без egui** |

Документ фиксирует эту иерархию явно: «Existing `Panel`, `Window`, `Confirm` and `Menu` are content compositions over the universal container, **not alternative hosts**» (`docs/ui-container-audit.md:27-30`).

### 5.2 `Container` + `Surface`: один хост на всё

`Surface` — 13 назначений, объявляющих **цель**, а не вторую раскладку: `Panel, Feature, Palette, Chrome, ApplicationBar, Window, Popup, Canvas, Toast, Navigation, ViewportStatus, Viewport, InputShield` (`crates/ui-egui/src/ui_kit/container.rs:417-445`).

```rust
pub struct Container { surface: Surface, layout: LayoutMode, joined: Option<DockEdges> }  // :517-522
```

Внутри — вся политика в одном месте:

- `LayoutMode { Floating, Docked }` (`:471-476`) публикуется раз за кадр в `ctx.data` (`:479-486`);
- `floating()` разрешён только для `Panel|Feature|Palette|Chrome` (`:663-665`), от этого зависит `gap()` 7.0 pt или 0;
- `frame()` — chrome по `Surface` (`:673-694`), `edge_frame()` — для докнутых (`:707`);
- `area()` — `Order::Background` для `Panel|ViewportStatus`, иначе `Middle` (`:891-899`);
- `edge()` → сток `egui::Panel` (`:1019-1027`), `window()` → сток `egui::Window` (`:1070`), `modal()` → `ModalHost` над `egui::Modal` (`:1116-1118`).

Правило, которое делает это архитектурой, а не стилем: **фича возвращает контент, размещение/фон/отступы/тень/скругление — контейнер** (`docs/ui-container-audit.md:9-13`), и это форсируется `cargo xtask ui-containers` (§3.3).

### 5.3 Три механики «места» (докинг свой, не `egui_dock`)

`egui_dock` в зависимостях нет. Механик три, и они сосуществуют:

1. **Докнутая панель = сток `egui::Panel`.** `Container::edge(Edge::{Left,Right,Top,Bottom})` (`container.rs:1019`) + `show_edge`: «Stock Panel owns layout, persistence, interaction and its unmodified semantic Frame» (`:1029-1030`). Так живут app bar (`toolbar.rs:202`), лента (`toolbar.rs:915`), таймлайн (`timeline.rs:882`), левая History (`timeline_left.rs:277`), статус-бар (`status_bar.rs:123`), Assistant (`agent_chat/panel.rs:500`).
2. **Плавающая карточка = `egui::Area` с `fixed_pos`, `movable(false)`.** Позицию считают `frame.rs` и `Panel::workspace`; карточка всегда на `floating_card(Surface::Panel)` (`panel.rs:475,607-611`).
3. **Системное окно/модалка** — `Container::window()`/`modal()`; `Confirm` — это модалка (`Window::surface(ctx, true, …)`, `confirm.rs:68,74`).

### 5.4 Как панель получает место и почему это не ломает 3D

Живой путь: модуль рисует себя и меряет → `shell::register_panel(app, id, rect, edge)` (`crates/ui-egui/src/shell.rs:74`) → `app.shell.workspace_panels: BTreeMap<&'static str, (Rect, Option<Edge>)>` (`:51`) → `panel_bounds`/`content_rect`/`covered_rects` (`:84,201,101,173`) ужимают «свободный контент» и служат единым источником окклюзии.

Ключевое разделение (`crates/ui-egui/src/viewport_layout.rs:1`):

> Floating controls **reserve drawing space without changing rendering or picking projection**.

То есть панели двигают `drawable`/`middle`/`axis_view`/`navigation` (место контролов, Fit, компас), но **не** `viewport` — домен рендера и пикинга. Подтверждение: «the model render domain fills the area below the application bar in both layout modes, включая место за лентой, докнутыми и плавающими панелями. Paint/input footprints remain separate» (`docs/ui-kit.md:812-816`). Окклюзия проявляется только через `shell::covered` (`lib.rs:3574-3579`).

Для нас это прямой урок: `Docker` в pro100r уже «висит над viewport» (ADR-0001), но стоит зафиксировать инвариант «панели не меняют проекцию» отдельным тестом.

### 5.5 Сколько окон

**Одно нативное окно.** `app_viewport()` собирает один `ViewportBuilder` (`apps/solidcraft/src/main.rs:909-916`), `NativeOptions { viewport, .. }` (`:1067-1068`), `eframe::run_native(...)` (`:1124`). Всё прочее — одна egui-композиция внутри root-вьюпорта.

**Ровно один дополнительный нативный вьюпорт** — pop-out Assistant: `ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("sc_agent_chat_window"), …)` (`crates/ui-egui/src/agent_chat/panel.rs:995`, билдер `:974-984`) — единственное место с `show_viewport_immediate`/`CreateWindow` во всём `crates` + `apps`. Без нативных окон тот же код рисует Assistant внутри приложения (`ViewportClass::EmbeddedWindow`, `:1000-1010`).

**Нативные окна предусмотрены доменом, но выключены:** `SectionLocation::Window { host, origin, return_to }` (`crates/engine/src/panels/model.rs:285-291`), `HostEffect::{Create,Rebind,Release}Native`, `NativeHostAdapter` (`panel_runtime/host.rs:244`); дефолтный `InAppNativeAdapter` отвечает `HostCapabilities { native_windows: false, persistence: false, max_native_hosts: 0 }` (`host.rs:250-257`).

**macOS-меню — нативное, но не окно:** `window_chrome/native_menu.rs` строит `MenuBar`/`MenuTable` из тех же `ui_kit::Item` (`:22,88`) и на macOS создаёт `muda::NativeMenu` (`:179,208`). Windows/Linux своего меню-бара не имеют (`:1-10`).

### 5.6 Диалог — форма параметров, а не второе окно модели

Два уровня:

- **Ручные диалоги** — `crates/ui-egui/src/dialogs.rs` (8,5 тыс. строк) + `dialogs_*.rs` по темам; тип состояния `Dialog { kind, inputs, active, error, editing, collapsed, … }` (`dialogs.rs:503`), рисуется `Panel::feature`; показ `dialogs::show` (`:3770`), докинг `docks()` (`:3722`), уголковые OK/Cancel во вьюпорте `corner_confirms` (`:3755`).
- **Механические диалоги** — `dialog_descriptor.rs`: это **макрос-кодогенератор**, а не данные. `macro_rules! dialog_descriptors` (`:4`) из декларативного списка генерирует enum + 5 методов (`simple_start` `:20`, `simple_inputs` `:29`, `simple_metadata` `:36`, `fill_simple_params` `:43`, `simple_restore` `:59`). Пример (`dialogs.rs:115-118`):

```rust
Shell("solid.shell", "SHELL", [("Faces/Body", FACES | BODIES, true)],
    FeatureKind::Shell { thickness, .. }) {
    thickness: String = "2 mm".into() => shown_expr(thickness, ValueKind::Length),
} => json!({"thickness": thickness});
```

Один вход на диалог: форма собирает значения → `params_json` → команда. Ошибка валидации оставляет диалог открытым и команду не выполняет.

Плюс отдельный режим «диалог в левой колонке» (`dialog_column.rs`, `DialogPlace { Edge, LeftColumn }` `:27`), где открытый диалог **занимает место** browser/History, не меняя их ширину и fold-состояние (`:1-15,94,101`).

### 5.7 Модальность, z-order, focus, hit-testing

- **Модальность:** `Container::modal(id)` → `ModalHost` (`container.rs:276-313,1116`): blur-backing, backdrop, затем нативный `egui::Modal` (focus, input-shield, закрытие). «Constructing a modal alone never changes the input context» (`:274-275`). `modal_input_blocked` = текущий show-intent **или** `memory.top_modal_layer()` (`:981-986`); Escape, зарезервированный панелью, один раз передаётся модалке (`:301-310,988-1016`).
- **z-order:** база — `Order::Background` для `Panel`/`ViewportStatus`, иначе `Middle` (`:897`); поднятие — `bring_to_front` с ограниченным журналом на пасс (`MAX_LAYER_RAISES_PER_PASS = 256`, `:948-978`); попапы — `Order::Foreground` (`:123`).
- **Focus:** `Window` владеет Enter/Esc (`enter_submits`/`escape_closes`, `panel.rs:969-970`), `fields()` (`:1036`), `keep_open_on_escape()` (`:1043`).
- **Hit-testing:** `shell::covered(pos)` по `occluding_rects(..., input=true)` (`shell.rs:134-137,173`); применяется к пикингу и навигации (`edit_clipboard.rs:492`, `joint_handles.rs:598`, `lib.rs:3574`).
- **InputShield:** единственный `Surface`, игнорирующий блокировку ввода (`container.rs:494-507,1124-1126`) — нужен, чтобы окно загрузки было кликабельно, когда CAD-ввод заблокирован.

### 5.8 Самый интересный для нас слой: домен раскладки в движке (opt-in)

В `crates/engine/src/panels/` (L4, без egui) лежит полноценная модель раскладки:

```rust
// crates/engine/src/panels/mod.rs:1-3
//! Application/workspace layout, deliberately independent of Session and egui.
//! Consumers must use `LayoutService` (or its `ActionSink`) for committed mutations.
//! The serde values are wire data, not proof of validity; see `validate` and `decode`.
```

- `Zone { Left, Right, Bottom, Floating, Window }` (`model.rs:90-97`; верхней зоны нет);
- `SectionLocation { Dock{zone}, Floating{origin}, Window{host, origin, return_to} }` (`:285-292`);
- `Section { id, location, tabs, active, size, collapsed, column, weight, preferred_extent, extent_priority }` (`:366`), `Column { id, zone, width }` (`:464`), `PanelInstance { id, kind, requested_open, memory }` (`:471`);
- `Layout { version, workspace, instances, sections, columns, … }` (`:613`), `LAYOUT_VERSION = 2`, лимиты `MAX_INSTANCES 128`, `MAX_SECTIONS 64`, `MAX_TABS 32` (`:7,11-13`);
- `DockReturn` помнит зону/индекс/размер/колонку/вес и join-таб, чтобы панель вернулась на место (`:305-352`);
- `PanelSpec` — «immutable registration metadata, no callbacks, content state or model references» (`:184`): `kind, title_key, icon, allowed_zones, default_zone, min/default/max_size, edge_rule, surface, features, …`; `PanelFeatures { collapsible, closable, hot_closable, popout, tabbable, multi_instance }` (`:157`);
- геометрия: `AllocationEnvironment` → `allocate_layout` («authoritative allocation for committed presentation and every proposal; extent independent of clipping», `geometry.rs:624`) → `AllocatedGeometry` → `ResolvedLayout { panels, rails, unpresented }` с `ResolvedPanel { outer, body, painted, input }` и причиной непоказа (`MinimumOverflow`, `Unavailable`, `NativeUnsupported`, `Collapsed`) (`geometry.rs:110-283`);
- persistence: `LayoutEnvelope`, формат `"solidcraft.panel-layout"` v2, ключ prefs `"panel_layout"` (`persistence.rs:6-7,32`; `panel_runtime/preferences.rs:12`), карантин неизвестных панелей (`QuarantinedPanel`, `:12`).

**Но живой UI по умолчанию им не пользуется.** Мост — `crates/ui-egui/src/panel_runtime/` (13 файлов): `enable_panel_runtime` помечен «Internal opt-in only» (`panel_runtime/app.rs:903-908`), и в продакшене его никто не включает; вызовы есть только в тестах и в control-harness (`control.rs:1552`, `panel_runtime/tests.rs`, `shell_tests.rs:1149`). Включается настройкой `shared_panel_layout: bool = false` (`crates/ui-egui/src/prefs.rs:1181`, гейт `panel_runtime/app.rs:956`: `if app.preferences.shared_panel_layout && app.panel_runtime.is_none()`).

В production-реестре домена — **ровно 4 панели**: `solidcraft.browser`, `solidcraft.history`, `solidcraft.assistant`, `solidcraft.render_browser` (`panel_runtime/production.rs:22-24,64-71`) и 5 пресетов воркспейса (`:9-15`).

Как это читать: **доменная модель раскладки — рабочий прототип «правильного» будущего**, где зоны/табы/докинг/pop-out описаны данными в движке, а egui — только рендерер. Сегодняшний UI — гибрид: классическая оболочка + саморегистрация прямоугольников. Это не «долг, который забыли»: `panel_runtime` активно тестируется (7,8 тыс. строк тестов) и заведён под фича-флаг, чтобы миграция шла по панелям, а не большим взрывом.

---

## 6. Как UI разбит на меню

### 6.1 Четыре разных «меню» в коде

| Что | Где собирается | Тип | Природа |
|---|---|---|---|
| Меню-бар macOS | `apps/solidcraft/src/native_menu.rs:161` | `MenuBar` из `ui_kit::Item` (`window_chrome/native_menu.rs:22`) | код UI-слоя, порядок статический |
| File-меню в app bar (кросс-платформенно) | `crates/ui-egui/src/toolbar.rs:436` | `app_bar::FileRow` (`app_bar.rs:848`) | код, статический список |
| Контекстное меню | `crates/ui-egui/src/context_menu.rs:322` | `Vec<ui_kit::Item>` по `Target` | код + чтение модели |
| Лента | `workspace.rs:108` + `layout()` `:534` | `Section` + `&CommandSpec` | данные в UI-крейте, склейка по id |

Отдельной декларативной «модели меню» (JSON/TOML) **нет** — и это осознанно: списки собираются кодом, но элементы — данные, а правила доступности — движок.

### 6.2 Пункт меню — данные

```rust
// crates/ui-egui/src/ui_kit/menu.rs:12-24
pub struct Item {
    pub id: String, pub label: String, pub shortcut: String, pub enabled: bool,
    pub icon: String, pub params: Option<Value>, pub children: Vec<Item>,
    pub swatch: Option<[u8; 3]>,
    // + why_disabled/причина
}
```

Painter меню не знает ни приложения, ни домена: «Command dispatch stays with callers» (`ui_kit/menu.rs:1`). Пункт-команда строится хелпером (`context_menu.rs:131`):

```rust
pub(crate) fn cmd(app: &SolveApp, id: &str, label: &str) -> Item {
    let info = solidcraft_engine::find_command(id).map(|c| c.info(&app.session));
    let shortcut = crate::keymap::display_for(app, id).unwrap_or_default();
    Item { id: id.into(), label: label.into(), shortcut,
           enabled: info.as_ref().is_some_and(|i| i.enabled),
           icon: info.map(|i| i.icon.to_string()).unwrap_or_default(), … }
}
```

`enabled`/`icon`/`label`/`shortcut` приходят из движка через `CommandSpec::info(&Session)` (`crates/engine/src/cmd/mod.rs:276`), а `shortcut` — из keymap (пользовательский ребинд важнее дефолта). Диспатч — по строковому id (`context_menu.rs:1955-1957`):

```rust
id if item.params.is_some() => { let _ = app.run(id, p); }   // программный путь с JSON
id => app.start(id),                                          // интерактивный путь (инструмент/диалог)
```

### 6.3 File-меню: `FileRow` как данные, два вида id

```rust
// crates/ui-egui/src/app_bar.rs:838-870
pub struct FileItem { pub id: String, pub label: String, pub key: String, pub icon: String, pub enabled: bool }
pub enum FileRow {
    Item(FileItem),
    Button { item: FileItem, tip: Option<String> },
    Sub { label: String, rows: Vec<FileRow> },
    Separator,
}
```

Список — `file_rows(app) -> Vec<FileRow>` (`toolbar.rs:436`), рисует `app_bar::file_menu(ctx, rows, at, id, just_opened) -> FileMenuOut` (`app_bar.rs:909`) — функция чистого рендера + возврат выбора. Диспатч — `run_file_row` (`toolbar.rs:503`); ряды бывают двух видов: **id команды** (`"file.insert_step"`) и **id действия UI** (`"save"`, `"settings"`, `"quit"`). Шорткат в ряду — `keymap::effective(app, id)` (`toolbar.rs:465`), не хардкод.

### 6.4 Лента: UI-данные × реестр движка, геометрия — чистая функция

Структура объявлена как данные, по id-строкам (`workspace.rs:91-108`):

```rust
pub struct Section { pub tab: &'static str, pub panel: &'static str, pub promoted: usize, pub ids: &'static [&'static str] }

pub const SECTIONS: &[Section] = &[
    Section { tab: "MODEL", panel: "SKETCH", promoted: 1, ids: &["sketch.create", …] },
    …
];
```

Склейка с реестром — `layout()` (`:534`): берёт id из `Section`, ищет их объекты в `command_specs()` (`crates/engine/src/cmd/mod.rs:323-387`); **неизвестный id просто выпадает**, новых команд не выдумывается. Обратное направление — `destination()` (`:511`) по `PLACEMENTS` (`:478`), чтобы команда, добавленная в движке с `.at(tab, panel)`, появилась на ленте без правки UI. Исключение «только для агентов» — `AGENT_ONLY` (`:106`: `sketch.solve`, `sketch.move3d` не показываются людям, но остаются в поиске/скриптах).

Укладка — отдельная модель **только геометрии**, без команд: `fit(panels: &[PanelSize], room: f32) -> Vec<Plan>` (`ribbon.rs:106`), где `PanelSize { buttons: Vec<ButtonSize> }`. Результат зависит только от доступной ширины и не требует состояния прошлых кадров — «The result depends only on `room` … so it never flickers» (`:100-105`); деградация кнопка → collapse → `»`-меню, «Nothing is dropped» (`:104`). Покрыто тестами `panels_fill_the_room_they_have_at_every_width` (`ribbon_tests.rs:43`), `..._give_up_one_button_at_a_time_...` (`:14`).

Кастомизация: `ToolbarCustom { panels: BTreeMap<String, Vec<String>>, gallery_buttons, quick_access, customizing }` с версией формата (`toolbar_custom.rs:39-50`), ключ `"DESIGN/<tab>/<panel>"` (`:201-203`); скрытые табы — `preferences.hidden_toolbar_tabs` (`prefs.rs:1218`); экспорт настроек — `export()` (`toolbar_custom.rs:442`). Менять можно состав/порядок/видимость/шорткаты; **нельзя** — сами табы и секции (`&'static` в `SECTIONS`).

Описание для пользователя — `docs/ribbon-layout.md` (174 строки): таблица «tab → section → command ids», bold = promoted-кнопка, остальное в меню секции; там же миграция старых раскладок (`:131-137`) и automation-handles (`tab:MODEL`, `panel:TAB:SECTION`, `button:<id>`, `ribbon:search`).

### 6.5 Контекстное меню: решение принимает UI, но правилами команд не владеет

`items(app, target) -> Vec<Item>` (`context_menu.rs:322`), где `Target` описывает, **о чём** меню: `Viewport`, `Body{name}`, `Sketch{id}`, `Feature{id}`, `Component{id}`, `Group`, `Units`, `Toolbar`, `ToolbarCommand{id}` и т.д. (`:23-140`); `MenuState` хранит `target` между кадрами (`:158`).

Внутри — `match target` и чтение модели/выделения/инструмента (`:597-655,737,786`): при активном эскизе — меню эскиза; при выделенной грани — `sketch.create`, `solid.extrude`, `construct.plane.offset`, `solid.shell` плюс UI-действия `ui.editFeature`/`ui.lookAt`. То есть **«что предложить в этом контексте» решает UI**, а **«можно ли запустить и как это называется»** — движок.

Тот же механизм переиспользуется: радиальное меню (`:290`), меню статус-бара (`status_bar.rs:181-204` → `context_menu::toggle_for`), меню тулбара (`Target::Toolbar`/`ToolbarCommand` `:344-346`). Канал управления отдаёт открытое меню как JSON — `describe()` (`:2358`) и `pick()` (`:2403`), вход `ui.menu` (`control.rs:1286`).

### 6.6 Что решает UI, а что движок — граница

| Вопрос | Кто отвечает | Доказательство |
|---|---|---|
| Можно ли запустить команду и почему нет | **движок** | `(self.enabled)(s)` внутри `info()` (`cmd/mod.rs:276`); `in_sketch`/`not_in_sketch` (`:312,320`) |
| Подпись, иконка, шорткат по умолчанию, док-строка | **движок** (`CommandSpec`) | `cmd/mod.rs:159-187` |
| Пользовательский ребинд клавиши | **UI** (keymap) | `keymap.rs:57-60,367-420` |
| Какие пункты предложить в этом контексте | **UI** (по `Target` + модель) | `context_menu.rs:322-460` |
| Порядок и группировка на ленте | **UI-данные** (`SECTIONS`) | `workspace.rs:108,534` |
| «Нажато/выбрано» (галочка) | **UI** | см. ниже |
| Владелец Esc/Enter в окне | **UI-кит** (`Window`) | `panel.rs:969-970` |

**Галочка (`checked`) — слабое место дизайна.** В `CommandInfo` поля `checked` нет — движок не умеет сказать «эта команда сейчас включена как режим». UI решает это двумя способами, оба — в UI-слое:

1. sentinel в шорткате: UI пишет `shortcut = "current"`, painter читает это как галочку (`context_menu.rs:2801-2810`, `ui_kit/menu.rs:501`); кто ставит — UI, сравнивая своё состояние (`Target::Units` `:385`, `Navigation` `:392`, `VisualStyle` `:417`, `SelectionFilter` `:449`);
2. persistent-команды: `RowData::new` считает `checked = persistent_pressed(app, c.id)` (`toolbar.rs:1790-1795`), поле `MenuEntry.checked` (`ribbon.rs:1200`).

Хак локализован в UI и не течёт в домен, но при проектировании своего реестра `checked` лучше предусмотреть сразу: `fn checked(&Session) -> Option<bool>` в `CommandSpec` убирает и sentinel, и дублирование правил.

### 6.7 Шорткаты: дефолт из движка, владение — UI

`crates/ui-egui/src/keymap.rs:1-5`: «every command's default key comes from its `CommandSpec`; the user can rebind or clear any of them». Реализация: `custom: BTreeMap<String, Vec<String>>` — только изменённые (`:57-60`); `keys()` (`:372`) — `custom`, иначе `find_command(id).shortcut`; `display_for()` (`:415`) — платформенное форматирование (`Cmd` на macOS); `commands_for(key)` (`:420`) — обратный поиск; `command_for(app, key)` (`:464`) фильтрует по `.enabled` и scope (Sketch/Model/Render/Everywhere); `press()` (`:493`) → `app.start(...)`. Есть `RESERVED`-список и лимит клавиш на команду; конфликт с чужой командой сообщается, а не молча перезаписывается.

Persist — снимок предпочтений содержит `keys: app.keymap.custom.clone()` (`prefs.rs:1813,1846`).

### 6.8 Локализация меню: тест превращает «строку в коде» в ошибку сборки

- Свои сообщения UI — по стабильным id: `app.tr("ui.preferences")` (`docs/localization.md:19-26`).
- Подписи команд — `cmd.<command id>` (`i18n.rs:372`), и есть тест `every_command_label_is_in_the_english_catalog` (`:545-560`): без записи в каталоге подпись молча осталась бы английской во всех локалях.
- Табы/секции ленты — `every_toolbar_tab_and_panel_is_in_the_english_catalog` (`docs/localization.md:69`).
- Контекстные меню — `every_menu_label_is_in_the_english_catalog` (`i18n_menu_tests.rs:1-11,105`): обходит **все** `Target`, включая обе ветки условных подписей.
- help-тексты ленты — `help.<command id>` + список `DOCUMENTED` (`command_help.rs:10,328-334`), тест `every_toolbar_command_has_help`.

Новые строки идут не в общий `en.json`, а в `assets/locales/pending/<slug>.json` — чтобы два PR не правили один гигантский JSON (`skills/solidcraft-ui-text/SKILL.md:11-22`).

---

## 7. Что из этого применимо к pro100r (Rust + GPUI)

Сейчас у нас **один крейт**: `src/{app, document, engine, geometry, io, scene, theme}.rs` (~13 тыс. строк), граница домена держится текстовым тестом `tests/no_gpu_in_domain.rs` (модули `geometry/document/engine/io/scene` не должны содержать `gpui`). Это тот же инстинкт, что L0–L5, но он не масштабируется: внутри одного пакета любой `use` доступен всем.

### 7.1 Разрез на крейты (минимальный, 4 пакета)

```
pro100r/
├── Cargo.toml            [workspace] members = ["crates/*", "apps/*"]
├── crates/
│   ├── pro100r-core/     domain: geometry, document, expression, scene (описание сцены), io
│   ├── pro100r-engine/   L4: Engine, Command (undo), реестр UiCommand, сессии; зависит от core
│   └── pro100r-ui/       L5: GPUI: RootView, docker, viewport, toolbar, модалки; зависит от engine
└── apps/pro100r/         main.rs: окно GPUI, wiring
```

Правила (те же, что у них):

- `pro100r-core` не знает ни `gpui`, ни `gpui_platform`, ни `pro100r-engine`;
- `pro100r-engine` не знает `gpui` и `pro100r-ui`; владеет реестром команд;
- `pro100r-ui` — лист; никто не зависит от него;
- `theme` выносится в `pro100r-ui` или в отдельный shared-крейт только когда появится второй фронтенд (тесты, CLI).

### 7.2 Аналог `xtask layers` — 150 строк и три теста

Не нужно тащить 766 строк. Минимум:

```rust
// xtask/src/layers.rs (или tests/layers.rs в корне)
enum Class { Layer(u8), Shared, Exempt }
const TABLE: &[(&str, Class)] = &[
    ("pro100r-core", Class::Layer(2)), ("pro100r-engine", Class::Layer(4)),
    ("pro100r-ui", Class::Layer(5)), ("pro100r", Class::Exempt),
];
const UI_CRATES: &[&str] = &["gpui", "gpui-pre", "gpui_platform", "winit", "wgpu"];
const UI_MIN_LAYER: u8 = 5;
```

Проверки: (1) крейт не в `TABLE` → ошибка; (2) ребро вверх → ошибка; (3) тулкит ниже L5 → ошибка; (4) **транзитивно** — замыкание зависимостей по именам `UI_CRATES` (это закрывает дыру §3.5.1, которую у SolidCraft код не закрывает). Модель берётся из `cargo metadata --no-deps` — тот же приём, что `xtask/src/main.rs:271-306`.

Пока workspace нет, тот же тест можно повесить на `cargo metadata` одного пакета, но текстовый `no_gpu_in_domain.rs` стоит заменить на проверку **рёбер зависимостей**: текстовый поиск ловит `use gpui`, но не ловит `gpui::` через реэкспорт или макрос.

### 7.3 `CommandSpec`-лайт в движке

Наш `Command` (`src/engine/command.rs:18-33`) — это undo-запись (`AddPanel`/`DeletePanel`/`ReplacePanel`), а не запрос пользователя. UI зовёт методы `Engine` напрямую (`add_panel`, `replace_panel`, …). Из-за этого нет ни поиска команд, ни единых причин disabled, ни сценариев, ни автоматизации.

Шов, который стоит завести (10–12 команд покрывают MVP):

```rust
// crates/pro100r-engine/src/cmd.rs
pub struct CommandSpec {
    pub id: &'static str,                 // "panel.add", "panel.resize", "view.set"
    pub label: &'static str,              // ключ каталога позже
    pub group: &'static str,              // "Panel" | "Edit" | "View" | "File"
    pub icon: &'static str,
    pub shortcut: Option<&'static str>,
    pub enabled: fn(&Engine) -> Result<(), String>,   // Err = tooltip выключенной кнопки
    pub run: fn(&mut Engine, &serde_json::Value) -> Result<serde_json::Value, String>,
}
pub fn specs() -> &'static [CommandSpec];
pub fn find(id: &str) -> Option<&'static CommandSpec>;
```

Плюс два входа, как у них: `Engine::execute(id, json)` (никогда не открывает модалку) и `Engine::start(id)` (интерактив: арм «добавить панель», открыть модалку настроек). Undo остаётся внутри `execute` — наш `Engine::apply` уже правильная единственная точка (`src/engine/engine.rs`).

### 7.4 Окно/панель на GPUI: один хост + семантические назначения

GPUI не даёт egui-хостов, но приём переносится:

- `src/ui/container.rs`: `enum Surface { Panel, Chrome, ApplicationBar, Dialog, Popup, Toast, Viewport, InputShield }` + `fn surface(cx, surface, content) -> Div`, который один владеет фоном, рамкой, радиусом, тенью и отступами. Фича возвращает **контент**.
- `fn panel(...)`, `fn dialog(...)`, `fn menu(...)`, `fn confirm(...)` — композиции поверх `surface`, не альтернативные хосты.
- Guard — обычный grep-тест по `src/app/**`: запрет `.absolute().size_full()`/ручных `bg(...)`+`border(...)` вне `src/ui/` (на нашем размере AST не нужен). У нас уже есть прецеденты таких тестов: `tests/no_gpu_in_domain.rs`, `tests/no_hardcoded_colors.rs` — механизм тот же.
- Инвариант из §5.4 закрепить тестом: «dockers меняют `ViewInsets`, но не `Camera`/проекцию» — у нас это уже так (`src/app/docker.rs`, ADR-0001), надо чтобы осталось.

### 7.5 Меню как данные, а не как вёрстка

- `enum MenuEntry { Command { id, label, shortcut, enabled, checked, reason }, Separator, Sub { label, items } }` — то, что рисует один painter.
- Список собирается функцией `menu(&AppState) -> Vec<MenuEntry>` — по образцу `file_rows(app) -> Vec<FileRow>` (`toolbar.rs:436`) и `items(app, target)` (`context_menu.rs:322`).
- `enabled`/`checked` берутся из реестра команд (`spec.enabled(&engine)`), а не пишутся в меню руками: у нас сейчас `file_menu_open: bool` и ручные ветки (`src/app/root.rs`).
- Тулбар: сейчас плоский ряд с захардкоженным порядком (`src/app/toolbar.rs`). Следующий шаг — группы (`Panel`/`Edit`/`View`/`File`), overflow `⋯` как чистая функция от ширины, tooltip с шорткатом, disabled с причиной.

### 7.6 Порядок работ

1. **Cargo workspace + `tests/layers.rs`** (полдня): 4 пакета, правила из §7.2, CI-джоб. Это фундамент — всё остальное опирается на него.
2. **Реестр команд в `pro100r-engine`** (§7.3): 10–12 команд, `find/specs`, `enabled` с причиной. UI продолжает работать, но кнопки начинают ходить через `execute/start`.
3. **`src/ui/container.rs` + `Surface`** (§7.4) и перевод существующих модалок (`settings`, `variables`, `save_as`, `open`) на него.
4. **Меню/тулбар как данные** (§7.5): `MenuEntry`, `menu(app)`, группы и overflow.
5. **Тесты-гейты**: `no_gpu_in_domain` → проверка рёбер; запрет сырых хостов; «панели не меняют проекцию»; «нет литеральных подписей/цветов в `src/app/**`».
6. **Опционально позже**: доменная модель раскладки (как `crates/engine/src/panels/`), если появится docking/floating/pop-out. Не начинать с неё: у SolidCraft это 7,7 тыс. строк и фича-флаг.

**Чего не делать:** не копировать ribon-таблицу на 60 команд, не вводить `Zone/Section/Column` до появления второго типа панелей, не тащить `checked`-sentinel — сразу поле `checked` в своём `CommandSpec`.

---

## 8. Оговорки

1. **Масштаб.** `ui-egui` — 393 тыс. строк на 500 файлов. Любая «повторим структуру папок» обречена; переносить надо инварианты (§0) и guard-тесты (§3).
2. **Доки местами расходятся с кодом.** `docs/layers.md:22` обещает транзитивную проверку тулкитов — код проверяет только прямые рёбра (§3.5.1). `AGENTS.md:15`/`docs/book/src/dev/architecture.md:14` говорят про `truck`, которого в дереве нет. Верить коду.
3. **Доменная раскладка — прототип, а не текущая архитектура.** `panel_runtime` включается флагом `shared_panel_layout` (по умолчанию `false`), в продакшене не задействован; живой UI — классическая оболочка + `shell::register_panel`. Читать её как образец «как правильно», не как «как сделано по умолчанию».
4. **`checked` в движке отсутствует** — в UI два разных механизма (§6.6). Это единственное место, где шов «данные vs правила» протекает.
5. Исследование — чтение кода и доков; ничего не собиралось и не запускалось, поведение UI восстановлено по коду. Пути `docs/book/src/dev/ui-kit.md` и `docs/book/src/dev/control-protocol.md` — однострочные include-заглушки на корневые доки.

---

## 9. Ключевые файлы

**Границы и правила**

- `xtask/src/layers.rs` — `TABLE`, `Class`, `INTRA_LAYER_ORDER`, `UI_CRATES`, `Violation`, `check_with` (строки 43-88, 93, 105-108, 152-160, 188-252)
- `xtask/src/main.rs:271-306` — сборка модели из `cargo metadata` и запуск проверок
- `xtask/src/shared.rs` — изоляция shared-крейта и `cargo test` в своём workspace
- `xtask/src/ui_containers.rs` — AST-guard единственного контейнера
- `docs/layers.md`, `docs/architecture.md`, `docs/book/src/dev/architecture.md`, `docs/book/src/dev/commands.md`
- `skills/solidcraft-commands/SKILL.md`, `skills/solidcraft-ui/SKILL.md`, `skills/solidcraft-ground-rules/SKILL.md`

**Шов «домен ↔ UI»**

- `crates/engine/src/cmd/mod.rs` — `CommandSpec` (`:159-187`), `info()` (`:276`), `CommandInfo` (`:294-306`), `command_specs()` (`:323-387`)
- `crates/engine/src/lib.rs` — `Session::execute` (`:1659`), хуки (`:460-468,946-967,1049`)
- `crates/ui-egui/src/lib.rs:1-8,1298-1334,1709-1713` — тонкость крейта, `run`, `start`
- `crates/ui-registry/src/lib.rs` + `README.md` — ручки виджетов по имени
- `crates/control/` vs `crates/control-egui/` — протокол vs egui-адаптер

**Окна**

- `crates/ui-egui/src/ui_kit/container.rs` — `Surface` (`:417-445`), `Container` (`:517-522`), `LayoutMode`, `edge/window/modal`, z-order, модалки
- `crates/ui-egui/src/ui_kit/panel.rs` — `Panel` (`:297`), `Window` (`:959`); `confirm.rs` — модалка
- `crates/ui-egui/src/shell.rs` — `register_panel` (`:74`), окклюзия (`:101-173`)
- `crates/ui-egui/src/viewport_layout.rs:1-23` — reserve vs projection
- `crates/ui-egui/src/dialogs.rs`, `dialog_descriptor.rs`, `dialog_column.rs`
- `crates/engine/src/panels/` — домен раскладки (`mod.rs`, `model.rs`, `geometry.rs`, `persistence.rs`, `reducer.rs`)
- `crates/ui-egui/src/panel_runtime/` — opt-in мост домен ↔ egui
- `docs/ui-container-audit.md`, `docs/ui-kit.md`

**Меню**

- `crates/ui-egui/src/ui_kit/menu.rs` — `Item` (`:12`)
- `crates/ui-egui/src/app_bar.rs` — `FileItem`/`FileRow` (`:838-870`), `file_menu` (`:909`)
- `crates/ui-egui/src/toolbar.rs` — `file_rows` (`:436`), `run_file_row` (`:503`)
- `crates/ui-egui/src/workspace.rs` — `Section`/`SECTIONS` (`:91-108`), `layout()` (`:534`), `destination()` (`:511`)
- `crates/ui-egui/src/ribbon.rs` — painter без приложения, `fit()` (`:106`)
- `crates/ui-egui/src/context_menu.rs` — `Target` (`:23-140`), `items()` (`:322`), `cmd()` (`:131`), диспатч (`:1955-1957`)
- `crates/ui-egui/src/keymap.rs` — дефолты из движка, кастом в UI
- `crates/ui-egui/src/toolbar_custom.rs` — пины, порядок, hidden tabs, экспорт
- `apps/solidcraft/src/native_menu.rs`, `crates/ui-egui/src/window_chrome/native_menu.rs` — macOS-меню из тех же `Item`
- `docs/ribbon-layout.md`, `docs/localization.md`
