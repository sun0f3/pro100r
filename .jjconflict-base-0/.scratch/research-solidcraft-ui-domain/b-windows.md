# B. Окна и панели в SolidCraft (код + папки)

SolidCraft @ cf34b56f. Только чтение. Ссылки — `путь:строка`.

## 0. Главный вывод

Единого типа `Window` нет. «Окно» — **три независимых слоя**:

1. **Хром/хост**: `Container` + `Surface` — единственный способ построить любой внешний хост
   (`crates/ui-egui/src/ui_kit/container.rs:1-3`, `:518`): рамка, тень, z-order, модальность.
2. **Композиция контента**: `ui_kit::Panel`, `ui_kit::Window`, `Confirm`, `Menu` — рисуют
   заголовок/тело/футер поверх `Container`. Это **не** менеджеры окон.
3. **Домен раскладки**: `crates/engine/src/panels/` — `Zone`/`Section`/`Column`/`Layout`/`PanelSpec`,
   независим от egui (`crates/engine/src/panels/mod.rs:1-3`). Живой UI по умолчанию его **не
   использует**: рендер через него — opt-in (`crates/ui-egui/src/panel_runtime/app.rs:903-908`).

## 1. Container / Surface

`Surface` — 13 назначений (`container.rs:417-445`): `Panel, Feature, Palette, Chrome,
ApplicationBar, Window, Popup, Canvas, Toast, Navigation, ViewportStatus, Viewport, InputShield`.
«Surface declares purpose, not a second layout setting» (`:1-2`).

```rust
pub struct Container { surface: Surface, layout: LayoutMode, joined: Option<DockEdges> }
```
`container.rs:517-522`. Внутри:
- `LayoutMode { Floating, Docked }` (`:471-476`; serde `"compact"`, alias `"docked"`),
  публикуется раз за кадр в `ctx.data` (`:479-486`), читается в `Container::new` (`:525`).
- `floating()` = только `Panel|Feature|Palette|Chrome` и `LayoutMode::Floating` (`:663-665`);
  отсюда `gap()` 7.0 pt или 0 (`:489`, `:668`). `adaptive()` — те же 4 surface (`:716-718`).
- `frame()` — chrome по surface (`:673-694`), `edge_frame()` для докнутых (`:707`).
- `area()` — `Order::Background` для `Panel|ViewportStatus`, иначе `Middle` (`:891-899`).
- `edge()` → stock `egui::Panel` (`:1019-1027`), `window()` → stock `egui::Window` (`:1070`),
  `modal()` → `ModalHost` над `egui::Modal` (`:1116-1118`).

Единственность форсируется гейтом `cargo xtask ui-containers`: рекурсивный запрет сырых
`Area/Panel/Window/Modal/CentralPanel/Popup/SubMenu` во всех крейтах и приложениях, включая алиасы
и макросы; исключение — ровно `ui_kit/container.rs` (`docs/ui-container-audit.md:65-70`, `:9-13`).

## 2. Композиции: Panel / Window / Confirm / Menu

- `Panel<'a>` — `pub(crate)`, `panel.rs:297`, «bounded docked or floating card». Входы:
  `Panel::workspace` (грип + ресайз, `:445`, `:475`), `feature` (`:773`), `palette` (`:901`),
  `bottom_strip`, `stack_first_bounds`/`stack_next_bounds`. Рамки: `card_frame` (`:607`),
  `feature_frame` (`:613`), `palette_frame` (`:618`).
- `Window<'a>` — `pub`, `panel.rs:959`: 40 pt заголовок icon/title/close, bounded body, футер 48 pt,
  страницы (`show_pages`). **34** вызова `ui_kit::Window::new(...)` в `crates/ui-egui/src`
  (BOM, Preferences, Design Properties, update/install/recovery/crash/issue, point clouds, stand up…).- `Confirm<'a>` — `pub(crate)`, `confirm.rs:25`, тона Warning/Danger/Info; `show` идёт через
  `Window::surface(ctx, true, …)` → **это модалка**, не отдельное окно (`confirm.rs:68`, `:74`).
- `Menu`/`Item` — `ui_kit/menu.rs:12`, `mod.rs:94`; попапы — `Container::menu`/`context_menu`/
  `BackingPopup` (`container.rs:1101-1107`).
- Экспорт: `mod.rs:79`, `:105` (`panel::{DialogButtons, Window}`); `Panel` наружу не отдаётся.

«Existing `Panel`, `Window`, `Confirm` and `Menu` are content compositions over the universal
container, not alternative hosts» (`docs/ui-container-audit.md:27-30`).

## 3. Реестр панелей — два разных

**(а) Доменный (opt-in).** `PanelRegistry { specs: BTreeMap<PanelKind, PanelSpec> }`
(`engine/src/panels/model.rs:228`), `register/get/specs`. `PanelSpec` (`:184`) — «immutable
registration metadata, no callbacks, content state or model references»: `kind, title_key, icon,
allowed_zones, default_zone, min/default/max_size, edge_rule, surface, features,
side_height_policy, fixed_bottom_height, header_actions, text_heavy`; `PanelFeatures` (`:157`):
`collapsible, closable, hot_closable, popout, tabbable, multi_instance`. В рантайме реестр
дополняется биндингами: `PanelRuntime::register(PanelKind, ControllerBinding)`
(`panel_runtime/runtime.rs:378`, поле `bindings` `:296`).

**Зарегистрировано в production — ровно 4 панели**: `solidcraft.browser`, `solidcraft.history`,
`solidcraft.assistant`, `solidcraft.render_browser` (`panel_runtime/production.rs:22-24`, `:64-71`),
плюс 5 пресетов воркспейса `solidcraft.{classic,modelling,sketch,render,review}` (`:9-15`).

**(б) Живой (legacy) путь — реестра нет.** Панель сама измеряет себя и отдаёт факт:
`shell::register_panel(app, id: &'static str, rect, edge)` (`ui-egui/src/shell.rs:74`) →
`app.shell.workspace_panels: BTreeMap<&'static str, (Rect, Option<Edge>)>` (`shell.rs:51`).
Это де-факто реестр; id собираются из вызовов (`render:browser`, `render:appearances`,
`render:inspector`, `render:selection`, `render:shots_strip` — `render_ui/mod.rs:194-292`).
Видимость — булевы `UiState`: `show_browser`, `show_timeline` (`lib.rs:372-373`), `agent_chat.open`.

## 4. Docking: своя реализация, не egui_dock

`egui_dock` в зависимостях **не найдено** (`Cargo.toml`, `crates/ui-egui/Cargo.toml`,
`apps/solidcraft/Cargo.toml`). Механик три, и они сосуществуют:

**4.1. Докнутая панель = stock `egui::Panel`.** `Container::edge(Edge::{Left,Right,Top,Bottom})`
(`container.rs:1019`) + `show_edge`: «Stock Panel owns layout, persistence, interaction and its
unmodified semantic Frame» (`:1029-1030`). Используется: app bar `Top` (`toolbar.rs:202`), ribbon
`Top` (`toolbar.rs:915`), timeline `Bottom` (`timeline.rs:882`), левая History `Left`
(`timeline_left.rs:277`), status bar `Bottom` (`status_bar.rs:123`), Assistant `Left/Right`
(`agent_chat/panel.rs:500`). В компактном режиме egui сам режет место.

**4.2. Плавающая = `egui::Area` с `fixed_pos`, `movable(false)`.** Позицию считают `frame.rs` и
`Panel::workspace`: карточка **всегда** на `floating_card(Surface::Panel)` (`panel.rs:475`,
`:607-611`), бок — грип, ширина — внутренний ресайз (`docs/ui-kit.md:229-238`).

**4.3. Доменный докинг (opt-in, полноценный).** `Zone { Left, Right, Bottom, Floating, Window }`
(`model.rs:90-97`, `side()`/`docked()` `:99-105`; верхней зоны нет);
`SectionLocation { Dock{zone}, Floating{origin}, Window{host, origin, return_to} }` (`:285-292`);
`Section { id, location, tabs, active, size, collapsed, column, weight, preferred_extent,
extent_priority }` (`:366`); `Column { id, zone, width }` (`:464`);
`PanelInstance { id, kind, requested_open, memory }` (`:471`); `PlacementMemory` (`:387`);
`Layout { version, workspace, instances, sections, columns, … }` (`:613`).
Лимиты: `LAYOUT_VERSION = 2` (`:7`), `MAX_INSTANCES 128`, `MAX_SECTIONS 64`, `MAX_TABS 32` (`:11-13`).
Нативный pop-out описан данными: `SectionLocation::Window { host: HostId, origin, return_to:
DockReturn }` (`:285-291`), `DockReturn` помнит зону/индекс/размер/колонку/вес и `join`-таб, чтобы
вернуть панель на место (`:305-352`).

**4.4. Persistence.** Раскладка **не** в файле дизайна, а в настройках приложения:
`LayoutEnvelope` (`engine/src/panels/persistence.rs:32`), формат `"solidcraft.panel-layout"` v2
(`:6-7`), ключ в prefs — `PREFERENCES_KEY = "panel_layout"`
(`panel_runtime/preferences.rs:12`); `encode` (`persistence.rs:503`) / `decode` (`:1655`) с
карантином неизвестных панелей (`QuarantinedPanel` `:12`) и `LoadOutcome` (`:487`).
Живой путь: `Prefs` (`ui-egui/src/prefs.rs`, ключ `"layout"` — `prefs.rs:4057`), режим —
`UiState::layout` (`lib.rs:358`, «saved preference; automation can override»).

## 5. Как панель получает место: reserve vs projection

**Живой путь.** Модуль рисует себя и меряет → `shell::register_panel` (`shell.rs:74`) →
`panel_bounds` (`:84`), `workspace_content` (`:211`), `content_rect` (`:201`) ужимают «свободный
контент», а `covered_rects`/`fit_rects`/`covered` (`:101`, `:106`, `:173`) — единый источник
окклюзии для навигации, пикинга и оверлеев. Порядок кадра задан в `lib.rs:3527-3684`: status bar →
app bar/ribbon → Assistant → timeline → browser → viewport → палитра → `view_confirm` → диалоги →
прочие окна. Затем препятствия становятся прямоугольниками вьюпорта: `viewport_layout::Layout`
{`viewport, drawable, middle, content, axis_view, navigation, confirm, usable`}
(`viewport_layout.rs:11-23`), строится `Layout::build`/`host` (`:72`, `:104`), на вход `docks: &[Rect]`
(`:192`).

**Ключевое разделение** (`viewport_layout.rs:1`):
> `//! Floating controls reserve drawing space without changing rendering or picking projection.`

Панели двигают `drawable`/`middle`/`axis_view`/`navigation` (место контролов, Fit, компас), но
**не** уменьшают `viewport` (= домен рендера и пикинга). Подтверждение — `docs/ui-kit.md:812-816`:
«the model render domain fills the area below the application bar in both layout modes, including
behind ribbon, docked and floating chrome. Paint/input footprints remain separate». Окклюзия
проявляется только через `shell::covered` (`lib.rs:3574-3579`).

**Opt-in путь.** `LayoutService`/`Layout` → `AllocationEnvironment` {capacity, direction,
header_height, footer_height, gap, min_viewport, scroll, available, content, content_revision}
(`geometry.rs:260-274`) → `allocate_layout` (`:624`: «authoritative allocation for committed
presentation and every proposal; extent independent of clipping») → `AllocatedGeometry` (`:283`) →
`ResolvedLayout` {panels, rails, unpresented} (`:205`) с `ResolvedPanel` {outer, body, painted,
input} (`:143`) и `UnpresentedReason` {MinimumOverflow, Unavailable, NativeUnsupported, Collapsed}
(`:191`); фасад — `resolve_geometry` (`:769`). Дальше `HostFrame`
(`panel_runtime/workspace.rs:175`) {layout, controls, events, preview, menu_bounds, owned_overlays};
`shell::host_usable` (`shell.rs:112`) и `occluding_rects` (`:134`) читают `frame.layout.occlusion` /
`frame.layout.input`; `viewport_layout::Layout::host` (`:72`) строит контролы из `usable`.
Жесты докинга (dock/split/tab targets) — `panel_runtime/interaction.rs:1457`, `:1571-1581`.

## 6. Диалоги: `dialog_descriptor.rs` — макрос-кодогенератор, не данные

`dialog_descriptor.rs:1-2`: «Typed records for dialogs whose defaults and scalar restoration are
mechanical. Selection, geometry, optional parameters and form rows stay with their callers.»
Это `macro_rules! dialog_descriptors` (`:4`), генерирующая из декларативного списка enum + 5
методов: `simple_start` (`:20`), `simple_inputs` (`:29`), `simple_metadata` (`:36`),
`fill_simple_params` (`:43`), `simple_restore` (`:59`). JSON-файла/рантайм-данных нет —
компайл-тайм код; нестандартные диалоги дописываются руками в секции `; custom { … }`.
Вариант = `(command_id, title, [(label, Accept, many)], FeatureKind<pattern>)` + поля
`field: Type = default => restore_expr` + `=> params_json`.

Пример (`crates/ui-egui/src/dialogs.rs:115-118`):
```rust
Shell("solid.shell", "SHELL", [("Faces/Body", FACES | BODIES, true)],
    FeatureKind::Shell { thickness, .. }) {
    thickness: String = "2 mm".into() => shown_expr(thickness, ValueKind::Length),
} => json!({"thickness": thickness});
```
Вызов макроса — `dialogs.rs:112` (ещё `dialogs_surface.rs:23`, `dialogs_plastic.rs:18`,
`dialogs_sheet.rs:59`). Из дескриптора в форму: `Dialog { kind, inputs, active, error, editing,
collapsed, … }` (`dialogs.rs:503`) — состояние; рисует `Panel::feature`/`Panel` с `feature_frame`;
показ — `dialogs::show` (`:3770`), ширина — `card_width` (`:3727`), докинг — `docks()` (`:3722`,
ложь для `ConfirmDelete` → центрированный промпт), уголковые OK/Cancel во вьюпорте —
`corner_confirms` (`:3755`). Отдельно `dialog_column.rs`: режим «диалог в левой колонке»
(`DialogPlace { Edge, LeftColumn }` `:27`) — открытый диалог **занимает место** browser/History
(`layout` `:94`, `rect` `:50`, `bounds` `:101`), «no width, fold or collapsed state changes» (`:1-15`).

## 7. Модалки, оверлеи, z-order, focus, hit-testing

- **Модальность**: `Container::modal(id)` → `ModalHost` (`container.rs:276-313`, `:1116`):
  blur-backing, backdrop `tab_on_fill_dark * 0.35`, затем нативный `egui::Modal` (focus,
  input-shield, закрытие). «Constructing a modal alone never changes the input context»
  (`:274-275`). `modal_input_blocked` = текущий show-intent ИЛИ `memory.top_modal_layer()`
  (`:981-986`); Escape, зарезервированный панелью, один раз передаётся модалке (`:301-310`,
  `:988-1016`).
- **z-order**: база — `Order::Background` для `Panel`/`ViewportStatus`, иначе `Middle` (`:897`);
  поднятие — `bring_to_front` с ограниченным журналом на пасс (`MAX_LAYER_RAISES_PER_PASS = 256`,
  `:948-978`); backing `FeatureWindow` — `Order::Middle` (`:356`), попапы — `Order::Foreground` (`:123`).
- **Focus**: `Window` владеет Enter/Esc (`enter_submits`/`escape_closes` `panel.rs:969-970`,
  `fields()` `:1036`, `keep_open_on_escape()` `:1043`); при `DialogButtons::Top` кнопки уезжают в
  заголовок (`docs/ui-kit.md:246-252`). В opt-in фокус явный: `LocalRequest::{KeyboardOwner, Focus,
  ReleaseKeyboard}` (`panel_runtime/host.rs:84-93`), `ContentFocus` (`workspace.rs:219`).
- **Hit-testing**: живой путь — `shell::covered(pos)` по `occluding_rects(app, fitting=false,
  input=true, …)`, где `input` берёт `frame.layout.input` вместо `occlusion` (`shell.rs:134-137`,
  `:173`); применяется к пикингу/навигации (`edit_clipboard.rs:492`, `joint_handles.rs:598`,
  `lib.rs:3574`). Opt-in: `ResolvedPanel::consumes_pointer` (`geometry.rs:184`),
  `InputRole { Surface, Header, Tab, Sash, Action, Rail, Overlay }` (`:110`), проверка «input must be
  contained in painted area» (`:178-180`).
- **Оверлеи и shield**: `Surface::Canvas` регистрируется в `CANVAS_AREAS`, чтобы колесо/трекпад
  работали под редактором значения (`container.rs:492-513`); `Surface::InputShield` +
  `set_input_blocked` — единственный surface, игнорирующий блокировку ввода (`:494-507`, `:1124-1126`).

## 8. Сколько «окон»: одно нативное + один pop-out

**Основное приложение — одно нативное окно.** `app_viewport()` собирает один `ViewportBuilder`
(`apps/solidcraft/src/main.rs:909-916`; билдер — `ui-egui/src/window_chrome.rs:45-56`),
`NativeOptions { viewport, .. }` (`main.rs:1067-1068`), `eframe::run_native(...)` (`main.rs:1124`).
Всё прочее — **одна egui-композиция внутри root-вьюпорта**: панели, диалоги, системные окна,
модалки. Юзер-док описывает именно зоны одного окна (`docs/book/src/guide/ui-tour.md:1`
«A tour of the window», `:207`).

**Ровно один дополнительный нативный вьюпорт** — pop-out Assistant:
`ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("sc_agent_chat_window"), builder, …)`
(`agent_chat/panel.rs:995`, билдер `:974-984`) — единственное место с `show_viewport_immediate`/
`CreateWindow` в `crates/`+`apps/`; без нативных окон тот же код рисует его внутри приложения через
`ViewportClass::EmbeddedWindow` (`agent_chat/panel.rs:1000-1010`).

Доменно нативные окна предусмотрены, но выключены: `SectionLocation::Window{host}` (`model.rs:285`),
`HostEffect::{Create,Rebind,Release}Native`, `NativeHostAdapter` (`panel_runtime/host.rs:244`);
дефолтный `InAppNativeAdapter` отвечает `HostCapabilities { native_windows: false, persistence:
false, max_native_hosts: 0 }` (`host.rs:250-257`).

**macOS-меню — нативное, но не окно.** `window_chrome/native_menu.rs` строит `MenuBar`/`MenuTable`
из `ui_kit::Item` (`:22`, `:88`), на macOS через `muda` создаёт `NativeMenu` (`:179`, `:208`) и
ставит его менюбаром приложения; Windows/Linux менюбара не имеют (`:1-10`). Раскладку даёт
`apps/solidcraft/src/native_menu.rs:1-16` (`menu.file`, `menu.edit`, `menu.window`, `menu.help`).

## 9. Папки/файлы → ответственность

| Путь | За что отвечает |
| --- | --- |
| `ui_kit/container.rs` | Единственный конструктор внешних хостов: `Surface`-политика, Floating/Compact, модалки, z-order, blur-backing. |
| `ui_kit/panel.rs` | Композиции `Panel` (воркспейс-карточка, feature, palette, bottom-strip) и `Window` (системное окно/модалка). |
| `ui_kit/confirm.rs` | Модальные подтверждения (Warning/Danger/Info) поверх `Window`. |
| `engine/src/panels/` | Домен раскладки без egui: `Zone`/`Section`/`Column`/`Layout`, `PanelSpec`/`PanelRegistry`, аллокатор, docks, persistence-envelope. |
| `ui-egui/src/panel_runtime/` | Opt-in мост «домен ↔ egui»: `WorkspacePanelHost`, `HostFrame`, контроллеры контента, запись раскладки в prefs. |
| `ui-egui/src/shell.rs` | Фактическая геометрия оболочки: регистрация панелей, окклюзия/pick-shielding, резервы и общие колонки. |
| `ui-egui/src/viewport_layout.rs` | Превращает препятствия в прямоугольники вьюпорта (`drawable`/`middle`/`axis`/`nav`/`confirm`); проекция не меняется. |
| `ui-egui/src/dialogs.rs` (+ `dialogs_*.rs`) | Командные диалоги: тип `Dialog`, показ/докинг, валидация, OK/Cancel. |
| `ui-egui/src/dialog_descriptor.rs` | Макрос декларативных дескрипторов диалогов (enum + defaults/restore/params). |
| `ui-egui/src/dialog_column.rs` | Режим «диалог в левой колонке» вместо browser/History. |
| `ui-egui/src/window_chrome.rs` (+ `window_chrome/`) | Нативный хром окна (заголовок, caption-кнопки, ресайз-бордер) и macOS-менюбар. |
| `apps/solidcraft/src/main.rs` (+ `native_frame`, `nav_bridge`, `control_server`) | eframe-приложение: одно нативное окно, запуск, канал управления, OS-интеграция. |

## 10. Ловушки источников (проверено)

- `docs/design-container.md` — про **контейнер файла** (.sc ZIP, blob'ы, кэш модели), не про UI.
- `docs/frames.md` — про **каркасы/сварные конструкции** (`frame.member`), не про UI-фреймы.
- `crates/ui-egui/src/workspace.rs` — **данные ribbon'а** (табы `MODEL/SURFACE/…`, группы команд),
  а не раскладка окон (`workspace.rs:1-2`, `:40`).
- `ui-egui/src/deferred.rs` — отложенный **пересчёт истории вне UI-потока**, не «отложенные окна».
- `ui_kit::Confirm` — модалка (`Window::surface(ctx, true, …)`), а не немодальное окно.

**Не найдено:** `egui_dock` (своя реализация); тип `Region` (есть `ResolvedPanel`/`InputRegion`);
единый реестр панелей для живого UI (только `shell.workspace_panels` по факту регистрации +
4 доменных `PanelKind` в opt-in); сериализация раскладки в файл дизайна (только в prefs).
