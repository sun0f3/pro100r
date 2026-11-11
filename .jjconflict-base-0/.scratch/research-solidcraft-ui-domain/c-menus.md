# Меню и панели инструментов SolidCraft: как пункт меню связан с доменной командой

Клон: `/Users/sun/dev/pro100r/reference/solidcraft`, коммит `cf34b56f`. Только чтение.

## Резюме

Пункт меню — **данные**, а не код, знающий модель. Пункт — это `ui_kit::Item`
(`crates/ui-egui/src/ui_kit/menu.rs:12`): `id` + `label` + `shortcut` + `enabled` + `icon` +
`params` + `children`. Эти поля заполняются из **реестра движка** (`CommandSpec::info()`), а
отрисовка — чистый painter, который про приложение ничего не знает
(`crates/ui-egui/src/ribbon.rs:1-8`). Выбор команды — это `id` → `app.run(id, params)` /
`app.start(id)` (`crates/ui-egui/src/context_menu.rs:1955-1957`).

Но «данные» здесь не декларативный файл: списки пунктов **собираются кодом UI** (функции
`items()`, `SECTIONS`, `menu_bar()`), а не читаются из конфигурации. UI-код при этом **решает,
какие** команды предложить (читая выделение, режим, тип цели), но **не решает, доступна ли**
команда и как она называется/иконка/шорткат — это движок и keymap.

## 1. Четыре разных «меню» в коде

| Что | Где собирается | Тип | Данные/код |
|---|---|---|---|
| Меню-бар macOS | `apps/solidcraft/src/native_menu.rs:161` | `MenuBar` (`crates/ui-egui/src/window_chrome/native_menu.rs:22`) из `ui_kit::Item` | код UI-слоя, layout — статический |
| File-меню в app bar | `crates/ui-egui/src/toolbar.rs:436` | `app_bar::FileRow` (`crates/ui-egui/src/app_bar.rs:846`) | код, статический список |
| Контекстное меню | `crates/ui-egui/src/context_menu.rs:322` | `Vec<ui_kit::Item>` по `Target` | код + чтение модели |
| Лента (ribbon) | `crates/ui-egui/src/workspace.rs:108` + `layout()`:534 | `Section` + `&CommandSpec` | данные в UI-крейте, склейка по id |

Отдельной «модели меню» (структуры, описывающей меню декларативно) **не найдено** — grep по
`MenuModel|menu_model|struct MenuBar` даёт только `window_chrome/native_menu.rs:22`.

## 2. Меню-бар

### 2.1 Нативный (macOS)

Собирается в app-крейте статическим кодом:

```rust
// apps/solidcraft/src/native_menu.rs:161
fn menu_bar(app: &SolveApp, recent: &[String]) -> MenuBar {
    let mut file = vec![item(app.tr("ui.new_design"), &FileAction::New), …];
```

Строки `Item` создаются хелпером `item()` (`apps/solidcraft/src/native_menu.rs:140`), который
кладёт `id`, `params` и **шорткат как ускоритель меню** из таблицы `SHORTCUTS`
(`apps/solidcraft/src/native_menu.rs:129-138`) — здесь шорткаты захардкожены в UI, хотя для
команд есть `keymap` (см. §6). Раскладка в системные меню — `MenuTable::layout`
(`crates/ui-egui/src/window_chrome/native_menu.rs:106`); док говорит прямо: «The menu bar
itself is macOS's; the entries and their ids build everywhere» (`apps/solidcraft/src/native_menu.rs:14-15`).

Enabled считается в UI: `FileAction::menu_enabled(app, focus)`
(`crates/ui-egui/src/toolbar.rs:378`) — `self.enabled(app)`, т.е. UI-правила, не движок.
Диспатч: `entry_of(id, params)` → `FileAction::run` (`crates/ui-egui/src/toolbar.rs:383`), а там
`Self::Command(command) => app.start(command)` (`:401`) и `Self::Undo => app.run("edit.undo")`
(`:396`). То есть меню знает только `id`.

### 2.2 File-меню в приложении (кросс-платформенно)

Список — `file_rows(app) -> Vec<app_bar::FileRow>` (`crates/ui-egui/src/toolbar.rs:436`), рисуется
`app_bar::file_menu` (`crates/ui-egui/src/app_bar.rs:909`). Тип ряда
(`crates/ui-egui/src/app_bar.rs:836-870`):

```rust
pub struct FileItem { pub id: String, pub label: String, pub key: String, pub icon: String, pub enabled: bool }
pub enum FileRow { Item(FileItem), Button { item: FileItem, tip: Option<String> }, Sub { label: String, rows: Vec<FileRow> }, Separator }
```

Ряды двух видов: **id команды** (`"file.insert_step"`, `"document.metadata"`) и **id действия UI**
(`"new"`, `"save"`, `"settings"`, `"quit"`). Диспатч — `run_file_row` (`crates/ui-egui/src/toolbar.rs:503`):
`"file.insert_step" => FileAction::Command("file.insert_step").run(app)`, а `"save" =>
FileAction::Save.run(app)`. Шорткат сохраняется командой: `crate::keymap::effective(app, id)`
(`crates/ui-egui/src/toolbar.rs:465`).

Вывод: меню-бар — **данные** (`Item`/`FileRow`), но собираются кодом UI с жёстким порядком;
enabled — UI; подпись/шорткат для командных рядов — каталог + keymap.

## 3. Лента (ribbon): табы/секции/кнопки

`crates/ui-egui/src/workspace.rs:1-2` — ключевое утверждение архитектуры:

> «Ribbon structure is UI data; command registrations retain their original placements.»

Структура (`crates/ui-egui/src/workspace.rs:91`, `:108`):

```rust
pub struct Section { pub tab: &'static str, pub panel: &'static str, pub promoted: usize, pub ids: &'static [&'static str] }
pub const SECTIONS: &[Section] = &[ Section { tab: "MODEL", panel: "CREATE", promoted: 3,
    ids: &["solid.extrude", "solid.revolve", "solid.hole"] }, … ];
```

Склейка «UI-данные × реестр движка» — `layout()` (`crates/ui-egui/src/workspace.rs:534`):

```rust
pub fn layout<'a>(tab: &str, panel: &str, specs: &[&'a CommandSpec]) -> Option<(Vec<&'a CommandSpec>, usize)> {
    let section = SECTIONS.iter().find(|s| s.tab == tab && s.panel == panel)?;
    let mut out: Vec<_> = section.ids.iter().filter_map(|id| specs.iter().find(|c| c.id == *id).copied()).collect();
    for c in specs.iter().filter(|c| destination(c) == Some((section.tab, section.panel))) { … }
```

Т.е. порядок задан **id-строками в UI-крейте**, а сами объекты команд приходят из
`command_specs()` (`crates/engine/src/cmd/mod.rs:323`); неизвестный id просто выпадает, новых
команд не выдумывается. Обратное направление — `destination()` (`crates/ui-egui/src/workspace.rs:511`)
по `PLACEMENTS` (`:478`) отображает «родное» место команды (`spec.tab/panel`) в секцию ленты, чтобы
команда, добавленная в движке, появилась без правок UI. Необязательные подзаголовки внутри секции —
`groups()` (`crates/ui-egui/src/workspace.rs:53`), и они есть только для MODEL/MODIFY; комментарий
`crates/ui-egui/src/workspace.rs:68`: «Menu order is independent of the ribbon's promoted-button order».

### Отдельная модель раскладки — есть, и она про геометрию

`ribbon.rs` — чистый painter: «It reads nothing of the app» (`crates/ui-egui/src/ribbon.rs:1-8`).
Вход — `Row` (`crates/ui-egui/src/ribbon.rs:375`), вкладки — `Tabs` (`:985`), пункт списка —
`MenuEntry` (`:1192`). Подгонка под ширину — `fit(panels: &[PanelSize], room: f32) -> Vec<Plan>`
(`crates/ui-egui/src/ribbon.rs:106`), где `PanelSize { buttons: Vec<ButtonSize> }` — **только
размеры, без команд**. Почему отдельно: результат зависит только от доступной ширины и не требует
состояния прошлых кадров — «The result depends only on `room` … so it never flickers» (`:100-105`);
деградация кнопки→collapse→» меню («Nothing is dropped», `:104`) при узком окне
(`docs/ribbon-layout.md:163`), и это покрыто тестами `panels_fill_the_room_they_have_at_every_width`
(`crates/ui-egui/src/ribbon_tests.rs:43`), `..._give_up_one_button_at_a_time_...` (`:14`).
Т.е. это layout-модель представления, а не модель меню.

## 4. Контекстное меню: где принимается решение

Точка входа — `items(app, target) -> Vec<Item>` (`crates/ui-egui/src/context_menu.rs:322`), где
`Target` (`:23-140`) описывает, **о чём** меню: `Viewport`, `Body{name}`, `Sketch{id}`,
`Feature{id}`, `Component{id}`, `Group{id,scope}`, `Units`, `Toolbar`, `ToolbarCommand{id}` и т.д.
`MenuState` (`:158`) хранит `target` между кадрами.

Решение «какие пункты» — это `match target` в `items()` (`:322-460`), внутри — чтение состояния
модели/выделения/инструмента. Пример (`crates/ui-egui/src/context_menu.rs:611-655`): при открытом
эскизе выдаётся меню эскиза; если выделена грань — `sketch.create`, `solid.extrude`,
`construct.plane.offset`, `solid.shell`, плюс `ui.editFeature`/`ui.lookAt` с `.on(...)`:

```rust
let solid = has(|s| matches!(s, Sel::Face{..} | Sel::Edge{..} | Sel::Vertex{..} | Sel::Body{..}));
if app.session.active_sketch.is_some() { … sketch_entity_items(app) … }
else if has(|s| matches!(s, Sel::Face { .. })) { v.push(cmd(app, "sketch.create", "Create Sketch")); … }
```

То есть **точка принятия решения — UI-функция, знающая домен** (полный разбор см. §8).

Каждый пункт-команда строится хелпером `cmd()` (`crates/ui-egui/src/context_menu.rs:131`):

```rust
pub(crate) fn cmd(app: &SolveApp, id: &str, label: &str) -> Item {
    let info = solidcraft_engine::find_command(id).map(|c| c.info(&app.session));
    let shortcut = … crate::keymap::display_for(app, id).unwrap_or_default();
    Item { id: id.into(), label: label.into(), shortcut,
           enabled: info.as_ref().is_some_and(|i| i.enabled),
           icon: info.map(|i| i.icon.to_string()).unwrap_or_default(), … }
}
```

Диспатч — `run_item` (`:1461`): guard `if !item.enabled { return; }`, затем большой `match` по
`ui.*` действиям, и фолбэк для команд (`:1955-1957`):

```rust
id if item.params.is_some() => { let _ = app.run(id, p); }
id => app.start(id),
```

`app.start` — интерактивный путь (инструмент/диалог), `app.run` — программный JSON-путь
(`crates/ui-egui/src/lib.rs:1711`, `:1755`), что совпадает с `skills/solidcraft-commands/SKILL.md`
(«Programmatic calls never open dialogs»).

Тот же механизм переиспользуется: радиальное меню `radial_items` (`:290`), статус-бар
(`crates/ui-egui/src/status_bar.rs:181-204` → `context_menu::toggle_for`, `:2256`), меню тулбара
через `Target::Toolbar`/`ToolbarCommand` (`:344-346`). Control channel отдаёт открытое меню как JSON
— `describe()` (`:2358`) и `pick()` (`:2403`), вход `ui.menu` (`crates/ui-egui/src/control.rs:1286`).

## 5. Связь с командами: `CommandSpec` и состояние

Реестр — `crates/engine/src/cmd/mod.rs`. Структура (`:159-192`): `id`, `label`, `tab`, `panel`,
`icon`, `shortcut`, `params`, `enabled: fn(&Session) -> Result<(), String>`, `run`, `undoable`,
`live`, `reads_model`, `planned`, `contract`, `output`. Билдеры — `.at(tab, panel)` (`:224`),
`.icon()` (`:229`), `.key()` (`:233`), `.enabled()`:

```rust
// crates/engine/src/cmd/features.rs:95-99
CommandSpec::new("solid.fillet", "Fillet", crate::checked!("solid.fillet", fillet))
    .at("SOLID", "MODIFY")
    .icon("fillet")
    .key("F")
```

Состояние для UI отдаёт **движок**, а не UI: `CommandSpec::info(&Session) -> CommandInfo`
(`crates/engine/src/cmd/mod.rs:276`) вызывает `(self.enabled)(s)` и кладёт результат в
`enabled` + `disabled_reason`. `CommandInfo` (`:294-306`):

```rust
pub struct CommandInfo { pub id, label, tab, panel, icon: &'static str, pub shortcut: Option<&'static str>,
  pub params: &'static str, pub enabled: bool, pub disabled_reason: Option<String>, pub planned: Option<&'static str> }
```

Важно: **поля `checked` в `CommandInfo` нет**. Проверка доступности — движковая: `in_sketch`
(`crates/engine/src/cmd/mod.rs:312`), `not_in_sketch` (`:320`), плюс точечные замыкания
(`crates/engine/src/cmd/motion.rs:198` `has_parts_to_explode`, `crates/engine/src/cmd/materials.rs:39`
`has_user_materials`, `crates/engine/src/cmd/render_ui.rs:56` `results_ready`). Строка ошибки —
текст подсказки у неактивной кнопки (`skills/solidcraft-commands/SKILL.md`;
`.enabled(|_| Err("not supported yet …"))` для `planned!`, `crates/engine/src/cmd/mod.rs:18`).

### Checked (галочка) — двумя способами, оба в UI

1. **Частичное состояние через sentinel**: UI ставит `shortcut = "current"`, painter читает это как
   галочку — `kit_item` (`crates/ui-egui/src/context_menu.rs:2801-2810`):
   `shortcut: if item.shortcut == "current" { "" } else { … }, checked: (item.shortcut == "current").then_some(true)`;
   и `crates/ui-egui/src/ui_kit/menu.rs:501` `let current = item.shortcut == "current";`. Кто ставит:
   UI, сравнивая своё состояние — `Target::Units` (`:385`, `app.session.doc.units == *u`),
   `Navigation` (`:392`), `VisualStyle` (`:417`), `ViewTool` (`:435`), `SelectionFilter` (`:449`),
   `Workspace` (`:370-373`). Хак, но честно локализованный в UI.
2. **Persistent-команды**: `RowData::new` (`crates/ui-egui/src/toolbar.rs:1790`) считает
   `checked = Some(persistent_pressed(app, c.id))` (`:1795`) или `app.preferences.render_shots_strip`;
   в `MenuEntry.checked` (`crates/ui-egui/src/ribbon.rs:1200`). Тоже UI.

## 6. Шорткаты: владеет UI (keymap), значения по умолчанию — движок

`crates/ui-egui/src/keymap.rs:1-5` (doc): «every command's default key comes from its `CommandSpec`;
the user can rebind or clear any of them». Реализация: `app.keymap.custom: BTreeMap<String, Vec<String>>`
— «Only the changed ones» (`:57-60`). Чтение: `keys()` (`:372`) берёт `custom`, иначе
`find_command(id).shortcut`; `effective()` (`:367`) — первый ключ; `display_for()` (`:415`) —
платформенное форматирование (`Cmd` на macOS); `commands_for(key)` (`:420`) — обратный поиск по
`command_specs()`; `command_for(app, key)` (`:464`) фильтрует по `.enabled` и по scope (Sketch/Model/
Render/Everywhere), `press()` (`:493`) → `app.start(...)`.

Persist: снимок предпочтений содержит `keys: app.keymap.custom.clone()`
(`crates/ui-egui/src/prefs.rs:1813`), загрузка — `:1846`. Как меню показывает клавишу — `Item.shortcut`
заполняется `display_for` (§4); хорда/аккордеон рисуется как right-aligned mono в меню
(`docs/ui-kit.md:347`) и как keycap в тултипе ленты (`crates/ui-egui/src/toolbar.rs:1937`).

## 7. Локализация меню

Подписи приходят из каталогов двумя путями:

- **Стабильные id** для собственных сообщений UI: `app.tr("ui.preferences")` / `Locale::format`
  (`docs/localization.md:19-26`).
- **Адаптер по английскому тексту** для таблиц движка/UI: `tr_label(label)` →
  `Locale::label()` (`crates/ui-text/src/lib.rs:350`, `:241`). Командные подписи живут под
  `cmd.<command id>` (`crates/ui-egui/src/i18n.rs:372`), и без этой записи подпись осталась бы
  английской во всех языках — тест `every_command_label_is_in_the_english_catalog`
  (`docs/localization.md:74`, реализация `crates/ui-egui/src/i18n.rs:545-560`). Табы/секции ленты —
  `every_toolbar_tab_and_panel_is_in_the_english_catalog` (`docs/localization.md:69`). Контекстное
  меню — `every_menu_label_is_in_the_english_catalog` (`crates/ui-egui/src/i18n_menu_tests.rs:1-11`,
  `:105`): обходит все `Target`, включает обе ветки условных подписей и падает на подписи, которой нет
  в `en.json`.

Почему не строки в UI-коде: меню строятся из английских литералов и подписей движка, и «a label the
catalog has never seen comes straight back as English and stays English in every locale, with nothing
in the build to say so» (`crates/ui-egui/src/i18n_menu_tests.rs:2-6`). Т.е. тесты превращают
«строка в коде» в ошибку сборки. Лента: подписи кнопок — `app.tr_label(info.label)`
(`crates/ui-egui/src/toolbar.rs:1790`, `RowData::new`), компактные подписи только для нарисованных
кнопок — `RIBBON_LABELS` (`crates/ui-egui/src/workspace.rs:387`), меню/поиск/тултипы остаются на
подписи движка (`:384-386`).

## 8. Кастомизация: что пользователь может менять и где хранится

`crates/ui-egui/src/toolbar_custom.rs:1-15` (doc): пин/снятие команд, перетаскивание кнопок между
секциями, меню тулбара (показать/скрыть табы, Customize Toolbar…, Reset Toolbar). Хранилище
(`crates/ui-egui/src/toolbar_custom.rs:39-50`):

```rust
pub struct ToolbarCustom { pub panels: BTreeMap<String, Vec<String>>, pub gallery_buttons: BTreeMap<String, Vec<String>>,
  pub quick_access: Vec<String>, pub customizing: bool }
pub fn prefs(&self) -> Value { json!({"version": 3, "panels": …, "gallery_buttons": …, "quick_access": …}) }
```

Ключ — `"DESIGN/<tab>/<panel>"` → список id (`:201-203`). Применение: `buttons()`
(`crates/ui-egui/src/toolbar_custom.rs:206`) — «the user's list, or the first `promoted` commands of
the panel»; `panel_lists()` (`:220`) строит панели из `layout()`, кешируя (регистр и лента не меняются
на ходу, `:213-218`). Скрытые табы — `app.preferences.hidden_toolbar_tabs`
(`crates/ui-egui/src/prefs.rs:1218`, `crates/ui-egui/src/workspace.rs:667-675`). Экспорт/импорт
настроек — `export()` (`crates/ui-egui/src/toolbar_custom.rs:442`): `shortcuts` + `favourites` (S-box)
+ `toolbar` + `navigation_bar`; миграция старых карт описана в `docs/ribbon-layout.md:133-135`.
Т.е. **менять можно состав/порядок кнопок, видимость табов, быстрый доступ и шорткаты; нельзя менять
табы/секции как таковые** — они `&'static` в `SECTIONS`.

## 9. Доказательства разделения (в обе стороны)

**За: меню не знает модель, только команды/состояние**

- Пункт — данные: `Item` (`crates/ui-egui/src/ui_kit/menu.rs:12`), painter команд не видит:
  «Command dispatch stays with callers» (`crates/ui-egui/src/ui_kit/menu.rs:1`).
- Ribbon-painter «reads nothing of the app» (`crates/ui-egui/src/ribbon.rs:1-8`), вход — `Row`.
- Enabled/иконка/подпись/шорткат-по-умолчанию — из `CommandSpec::info()`
  (`crates/engine/src/cmd/mod.rs:276`), т.е. вычисляет движок.
- Диспатч — по строковому id: `app.run(id, p)` / `app.start(id)`
  (`crates/ui-egui/src/context_menu.rs:1955-1957`); меню не вызывает доменных функций напрямую.
- `docs/book/src/dev/commands.md:3-6`: «The toolbar, dialogs, marking menu, S box, scripts, the CLI,
  the control channel and MCP all run commands through `Session::execute(id, params)`».
- Реестр — единственный источник списка: UI идёт по `command_specs()` и ищет `.at()`/id; `AGENT_ONLY`
  (`crates/ui-egui/src/workspace.rs:104`) — единственное UI-исключение «не показывать людям».

**Против: UI всё же знает домен**

- «Какие пункты предложить» решает UI по `Target` и по модели: `items()` читает
  `app.session.selection`, `active_sketch`, `visibility.hidden_bodies`, `FeatureKind`
  (`crates/ui-egui/src/context_menu.rs:597-655`, `:737`, `:786`).
- Контекстные табы ленты — UI-логика поверх домена: `contextual_tab` = SKETCH или
  `("SHEET METAL" && workspace::sheet_body(app).is_some())` (`crates/ui-egui/src/toolbar.rs:768`);
  `sheet_body`/`frame_body` читают `state.sheets`/`FeatureKind` (`crates/ui-egui/src/workspace.rs:645-670`).
- Нажатое состояние кнопки — UI: `shows_pressed`/`running_command` смотрят `app.tool`, `app.dialog`,
  `last_command`, `active_analysis` (`crates/ui-egui/src/toolbar.rs:52-70`).
- «Checked» — целиком UI (§5): sentinel `"current"` и `persistent_pressed`; в `CommandInfo` поля нет.
- Меню-бар: порядок и enabled для File — UI (`crates/ui-egui/src/toolbar.rs:378`, `:436-500`),
  шорткаты-ускорители захардкожены (`apps/solidcraft/src/native_menu.rs:129-138`).

Иными словами: граница проходит по линии «что команда умеет и можно ли её сейчас запустить» (движок)
vs «что предложить в этом контексте и как это выглядит» (UI). Модель данных UI читает, но командных
правил не дублирует.

## 10. Прочее и «не найдено»

- Плагины: `docs/plugins.md:1-3` — целиком перенесено в `docs/rfcs/0002-plugins.md`; вхождений
  `menu|toolbar|ribbon` в RFC нет, т.е. **расширение меню плагинами не найдено**.
- `crates/ui-registry` — не реестр меню, а реестр **виджетов**: публикует handles/rects/counts для
  тестов, сценариев и control channel (`crates/ui-registry/src/lib.rs:1-8`). Именно поэтому пункты
  меню доступны автотестам: рисование публикует `menu:<id>`, `toolbar:*`, `dropdown:*`
  (`crates/ui-egui/src/context_menu.rs:2790`, `docs/ribbon-layout.md:143`).
- `docs/action-matrix.md` — матрица тестирования kernel-действий (fillet/chamfer и пр. на корпусе
  моделей), к меню отношения не имеет.
- `crates/ui-egui/src/shell.rs` меню не собирает (это геометрия оболочки/скруглений); вызовы —
  `crate::toolbar::app_bar` (`crates/ui-egui/src/lib.rs:3492`) и `toolbar::toolbar` (`:3535`, `:3589`)
  из титульной панели/раскладки.
- `help.rs` — меню Help (пункты `docs/updates/shortcuts/messages/report/crashes/install_cli`,
  `apps/solidcraft/src/native_menu.rs:75-77`); `command_help.rs` — тексты `help.<id>` для тултипов
  ленты, `DOCUMENTED` (`crates/ui-egui/src/command_help.rs:10`), ищутся по ключу `help.<command>`
  (`:328-334`). К «меню команд» отношения не имеют, только к подсказкам.
- `status_bar.rs`/`navigation_bar.rs` собственных «меню-баров» не строят: статус-бар переиспользует
  `context_menu` (§4); навигационная панель имеет свои контекстные меню (`docs/ui-kit.md:513`).
- Не найдено: единого декларативного описания меню (JSON/TOML); `checked` в движке; механики
  вкладов в меню от плагинов; отдельного «menu model» типа, кроме `MenuBar` для macOS.
