# SolidCraft: граница «домен ↔ UI» на уровне крейтов

Клон: `/Users/sun/dev/pro100r/reference/solidcraft`, commit `cf34b56f`. Метод: только чтение, без cargo и без правок.
Пути — от корня клона.

Коротко: UI (egui) — лист `crates/ui-egui`; домен о нём не знает и отдаёт функциональность только через
1) реестр команд в `crates/engine`, 2) данные (id/params/JSON), 3) хуки, которые UI внедряет в движок.
Границу держат xtask-проверки (`layers`, `shared`, `ui-containers`), а не clippy и не типы.

---

## 1. Слои L0–L5 + shared + apps

Авторитет — `TABLE` в `xtask/src/layers.rs:43-88`; `docs/architecture.md:4-14` — подмножество (нет `smlib`, `step`,
`space-mouse`, `derive`, `3dx-client`, `profile`, `testkit`). Классы: `Layer(u8)`, `Standalone` (L0 без workspace-рёбер),
`Testkit` (по правилам L6), `Exempt`, `Shared` — `xtask/src/layers.rs:11-27`. Всего 29 записей = 25 `crates/*` + 3 apps + xtask.

| Слой | Крейты (путь) | Роль | Строки |
|---|---|---|---|
| L0 | `crates/geom`, `crates/space-mouse` | векторы/плоскости/меши/меры; дескрипторы 3D-мыши | `xtask/src/layers.rs:44-46`; `crates/geom/Cargo.toml:3` |
| L0 standalone | `crates/derive`, `crates/threedx-client`, `crates/profile` | proc-macro; клиент драйвера 3Dconnexion; профайлер-спаны | `xtask/src/layers.rs:47-52`; `crates/profile/Cargo.toml:17-20` |
| L1 | `crates/sketch`, `crates/smlib`, `crates/step`, `crates/kernel`, `crates/render`, `crates/dynamics` | решатель ограничений; safe-обёртка solidcore; STEP как данные; граница B-rep-ядра; view-математика и описание кадра; динамика | `xtask/src/layers.rs:53-61`; `docs/architecture.md:7` |
| L2 | `crates/doc` | параметры, выражения, таймлайн фич, инкрементальная пересборка | `xtask/src/layers.rs:62`; `docs/architecture.md:8` |
| L3 | `crates/io` | файлы проектов, STL/OBJ/STEP/3MF/glTF, импорт | `xtask/src/layers.rs:63`; `crates/io/Cargo.toml:3` |
| L4 | `crates/engine` | сессия, реестр команд, undo/redo, выделение | `xtask/src/layers.rs:64`; `crates/engine/Cargo.toml:3` |
| L5 | `crates/gpu`, `crates/ui-egui`, `crates/mcp` | GPU-конвейеры и оценка плана тесселяции; **egui-фронтенд**; MCP-инструменты | `xtask/src/layers.rs:65-67`; `docs/architecture.md:11` |
| shared | `crates/color`, `ui-registry`, `ui-text`, `mcp-server`, `theme`, `control`, `control-egui` | переиспользуемы другими фронтендами; тулкиты разрешены | `xtask/src/layers.rs:22-26,69-82`; `docs/architecture.md:12` |
| testkit | `crates/testkit` | может всё до L5; остальные — только dev-dependency | `xtask/src/layers.rs:17-18,32,68` |
| apps | `apps/solidcraft`, `solidcraft-cli`, `solidcraft-web` | desktop, headless CLI, web | `xtask/src/layers.rs:84-86`; `docs/architecture.md:13` |

Внутри слоя легальны только рёбра из `INTRA_LAYER_ORDER` (`xtask/src/layers.rs:90-93`): `gpu → ui-egui`, `gpu → mcp`,
`smlib → kernel`, `step → kernel`.

---

## 2. Направление зависимостей: цитаты из манифестов

Корень: `members = ["crates/*", "apps/*", "xtask"]`, `exclude = ["solidcore", "vendor"]` (`Cargo.toml:3-6`); внутренние
крейты — `[workspace.dependencies]` (`Cargo.toml:16-51`), solidcore — path внутри своего дерева (`Cargo.toml:46,49`).

**L4, домен без UI** (`crates/engine/Cargo.toml:37-47`): `solidcore-record`, `solidcraft-color`, `-control`, `-geom`,
`-sketch`, `-kernel`, `-doc`, `-io`, `-render`, `-profile` + внешние. Ни `egui`/`eframe`/`winit`/`wgpu`/`rfd`, ни
`solidcraft-ui-*`/`theme`. Так же `crates/doc/Cargo.toml:11-25`, `crates/io/Cargo.toml:15-35`,
`crates/kernel/Cargo.toml:11-25`, `crates/smlib/Cargo.toml:12-18`.

**L5, UI — лист графа** (`crates/ui-egui/Cargo.toml:11-25`):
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
`ui-egui` зависит от домена, домен от `ui-egui` — нет. Декларация крейта: «A thin shell over `Session`: panels read
engine state and act through commands ([`SolveApp::run`]). Nothing here owns design data» (`crates/ui-egui/src/lib.rs:1-8`).

**Apps:** desktop → `engine, control, gpu, ui-egui, ui-text, theme, space-mouse, eframe, egui, rfd`
(`apps/solidcraft/Cargo.toml:32-46`); web → `engine, control, ui-egui, ui-text, egui` + `eframe` только для wasm32
(`apps/solidcraft-web/Cargo.toml:23-35`), тот же `SolveApp` (`apps/solidcraft-web/src/main.rs:3`).

**Кто тянет тулкиты** (grep `crates/*/Cargo.toml`): `egui` — `crates/theme/Cargo.toml:12`, `crates/ui-registry/Cargo.toml:12`,
`crates/control-egui/Cargo.toml:15`, `crates/ui-egui/Cargo.toml:22`; `egui-wgpu` — `crates/ui-egui/Cargo.toml:23`;
`wgpu` — `crates/gpu/Cargo.toml:17` (L5) и транзитивно `ui-egui`. **Ни один крейт L0–L4 не зависит от тулкита напрямую.**

Почему важно: домен живёт без окна — `apps/solidcraft-cli` headless, зависит от `engine`, `gpu`, `mcp`, но не от
`ui-egui`/`egui` (`apps/solidcraft-cli/Cargo.toml:30-36`); layout домена не знает egui — «deliberately independent of
Session and egui» (`crates/engine/src/panels/mod.rs:1`; упоминания egui в `crates/engine/src` — лишь комментарии и тест
лицензий, `crates/engine/src/licences.rs:23`); фронтенд сменяем (`docs/book/src/dev/architecture.md:20`).

---

## 3. Enforcement

### 3.1 `cargo xtask layers` — главный страж
`xtask/src/main.rs:271-306`: модель из `cargo metadata --format-version 1 --no-deps` (`:232-238,272`; разбор —
`xtask/src/layers.rs:254-286`), затем три проверки:
```rust
// xtask/src/main.rs:291-294
violations.extend(layers::check(&crates).iter().map(ToString::to_string));
violations.extend(layers::seam_check(&crates, &allow, &layers::read_public(&root())?));
violations.extend(layers::standalone_check(&layers::read_solidcore_manifests(&root())?));
```
Падение реальное: ошибка печатается, `main` отдаёт `ExitCode::FAILURE` (`xtask/src/main.rs:191-197,300-304`).

Правила — `check_with` (`xtask/src/layers.rs:188-252`), нарушения — `Violation` (`:152-160`, тексты `:162-185`):
- чужой крейт → `Unregistered`: «register it in xtask/src/layers.rs TABLE» (`:196-199`) — новый крейт обязан быть
  классифицирован;
- вверх/вбок → `Upward` (`:233-241`); равенство слоёв только через `INTRA_LAYER_ORDER` (`:95-101`);
- `Standalone` + workspace-dep → `StandaloneHasWorkspaceDep` (`:210-213`);
- `testkit` не dev-dep → `TestkitAsNormalDep` (`:227-230`);
- shared зависит от не-shared → `SharedDependsOnApp` (`:214-223`);
- **«ниже L5 нет egui»** → `UiBelowL5` (`:244-246`):
  ```rust
  } else if class != Class::Shared && layer < UI_MIN_LAYER && is_ui_crate(&d.name) {
      out.push(Violation::UiBelowL5 { krate: c.name.clone(), dep: d.name.clone(), layer });
  ```
  Источники: `UI_CRATES = ["egui","eframe","egui-wgpu","wgpu","winit","egui_kittest","rfd","bevy*"]` (`:105`),
  `UI_MIN_LAYER: u8 = 5` (`:108`). Вид зависимости (normal/dev/build) не различается.

### 3.2 Шов к solidcore
- Публичные крейты — данные: `xtask/solidcore-public.txt:1-7` (`solidcore-ops`, `-tess`, `-record`); читается из
  `solidcore/public-crates.txt`, если появится (`xtask/src/layers.rs:288-313`). В клоне этого файла **нет** — работает
  fallback на xtask-список.
- Список исключений, который **только сокращается**: `xtask/solidcore-seam.txt:1-6` (одна строка `crates/smlib -> solidcore`).
  `seam_check` (`xtask/src/layers.rs:325-380`): неизвестное использование — ошибка «call solidcore-ops or solidcore-tess
  instead» (`:365-368`); исчезнувшее — тоже ошибка «is no longer used; remove it» (`:372-376`).
- Автономность чужого дерева: `standalone_check` (`:429-456`) запрещает под `solidcore/` любую `path`-зависимость за его
  пределы и любую `solidcraft-*` (в т.ч. через `package =`); обход — `read_solidcore_manifests` (`:460-484`);
  отдельный workspace `solidcore/Cargo.toml:1-4`.
- solidcore-крейты — не члены корневого workspace, потому `TABLE` их не классифицирует: в metadata они «внешние»
  (`xtask/src/layers.rs:22-25,274`), их рёбра регулируют seam/standalone-проверки.

### 3.3 `cargo xtask shared` — доказательство извлекаемости
`xtask/src/shared.rs:1-12`: доказать, что shared-крейт соберётся после извлечения. Сначала статические правила
(`:167-205`): `[lints] workspace = true`, лицензия, `README.md`, отсутствие `include_str!/include_bytes!` за пределы
каталога (разбор токенов, `:217-265`). Затем копия крейта и его shared-замыкания (`:94-105`) в
`target/xtask-shared/<crate>/` с манифестом, где **выброшены все path-зависимости кроме скопированных shared**
(`:108-160`), и `cargo test --workspace` (`:71-74`). Скрытая связь с app-крейтом просто не соберётся.

### 3.4 `cargo xtask ui-containers` — единственный source-level guard
`xtask/src/ui_containers.rs:1-3`: «Mandatory source-level boundary for the universal UI container. Runs in fast CI».
Парсит токены (`syn::visit`), ловит `egui::Window/Area/Panel/Popup/Frame…`, алиасы, glob-импорты и конструкторы внутри
макросов (`:7-27,56-84,86-144`); единственная разрешённая фабрика — `crates/ui-egui/src/ui_kit/container.rs` (`:323`).
Это защита «одной оболочки UI», но рабочий шаблон AST-guard'а с тестами (`:340-470`).

### 3.5 Где запускается
- CI «Format and repository checks»: `cargo xtask layers` — `.github/workflows/ci.yml:424-425`;
  `cargo xtask ui-containers` + `cargo test -p xtask ui_containers --locked` (`:426-429`).
- Локально `cargo xtask ci`: fmt, assets, icons, licences, lists, skills, **layers**, shared, ui-containers,
  mesh-decisions, clippy `-D warnings`, затем тесты (`xtask/src/main.rs:468-489`, layers на `:477`).
- `cargo xtask wasm`: все `Layer`/`Shared` + web под wasm32 (`xtask/src/main.rs:441-464`).
- Тесты самих правил: `xtask/src/layers.rs:497-766` (`upward_dependency_flagged:523-526`,
  `ui_crates_below_l6_flagged:545-553`, `shared_crate_must_not_depend_on_layered_crates:577-584`).

### 3.6 Послабления и дырки
1. `Class::Exempt` — `apps/*` и `xtask` вне правил (`xtask/src/layers.rs:20-21,84-87,200-202`; тест `:570-575`): ничто не
   мешает CLI потянуть egui (сегодня не тянет).
2. `Shared` вне порядка слоёв (`:36`) и **может** зависеть от egui/wgpu/winit (`:22-26`; тесты `:593-607`).
3. `INTRA_LAYER_ORDER` — легальные внутрислойные рёбра (`:93`).
4. Самозависимость в dev-deps игнорируется (`:205-207`).
5. Проверка видит **только прямые рёбра** (`:204-247`), транзитивной нет. Утверждение `docs/layers.md:22` («cannot reach a
   toolkit through a shared crate») кодом не обеспечивается: `theme`/`ui-registry`/`control-egui` — shared, зависят от egui,
   а любой слой вправе зависеть от shared (`:226`, тест `:586-591`). Сегодня инвариант держится составом дерева:
   единственный потребитель этих трёх ниже `apps` — `ui-egui` (`crates/ui-egui/Cargo.toml:15,17,21`; других grep не нашёл).
6. Отдельного clippy-линта / `deny`-правила / `compile_error!` на «egui ниже L5» **не найдено**: `deny.toml` — про
   лицензии/источники, `clippy.toml` — про тесты; `#![forbid(unsafe_code)]` (`Cargo.toml:127-128`) — про unsafe.
7. Доки отстают: `AGENTS.md:15`, `docs/book/src/dev/architecture.md:14` — «only `crates/kernel` uses truck»; в дереве
   `truck` **не найден** (0 в `Cargo.lock`, нет в `crates/kernel/Cargo.toml:11-25`) — ядро на `solidcore`.

---

## 4. Шов «домен ↔ UI»

### 4.1 Реестр команд — данные, живущие в домене
`crates/engine/src/cmd/mod.rs:1-3`: «The command registry. Ids are SolidCraft's own dotted ids». Типы:
`Run = fn(&mut Session, &Value) -> Result<Value>`, `LiveRun`, `Enabled`, `SchemaFn` (`:151-157`). `CommandSpec`
(`:159-187`):
```rust
pub struct CommandSpec {
    pub id: &'static str, pub label: &'static str,
    /// Toolbar tab (`SOLID`, `SKETCH`…); empty = not on the toolbar.
    pub tab: &'static str, pub panel: &'static str,
    pub icon: &'static str, pub shortcut: Option<&'static str>,
    pub params: &'static str, pub enabled: Enabled, pub run: Run, pub undoable: bool,
```
UI-подсказки (`tab/panel/icon/shortcut/params`) — статические строки, ни одного egui-типа: UI генерируется из реестра.
Схемы: `contract: Option<&'static dyn schema::Contract>` и `output: Option<SchemaFn>` (`:183-186`) — JSON Schema из
`schemars` (`crates/engine/src/schema/mod.rs:1-44`; `docs/book/src/dev/schemas.md:1-13`).

Список — `command_specs()` из `COMMANDS` каждого файла (`:322-387`), поиск — `find_command` с регистронезависимым fallback
(`:389-392`). Реестр отдаётся командой `engine.commands` (`crates/engine/src/cmd/inspect.rs:153,720-722`) как
`Vec<CommandInfo>` (`crates/engine/src/cmd/mod.rs:293-306`) — любой фронтенд может спросить домен о его возможностях.

### 4.2 Как UI вызывает команду
Единственный путь — `Session::execute(&mut self, id: &str, params: &Value) -> Result<Value>`
(`crates/engine/src/lib.rs:1659`). Внутри до `run`: `enabled`, хост-проверка, снимок для undo, маппинг пиков в систему
компонента, `catch_unwind` (`:1679-1712`); «failing or panicking command leaves it unchanged» (`:1648-1651`). Ошибки
типизированы (`UnknownCommand`, `Disabled`, `BadParams`, `Refused`, `Internal` — `crates/engine/src/lib.rs:82`,
`crates/engine/src/cmd/mod.rs:261-269`).

Обёртка UI — `SolveApp::run` (`crates/ui-egui/src/lib.rs:1298-1334`): проверки панельных команд, защита от файловых
операций, затем
```rust
let r = self.session.execute(id, &params).map_err(|e| e.to_string())
    .and_then(|reply| { render_workspace::apply_command(self, id, &reply)?; Ok(reply) });
```
— UI добавляет только пост-эффекты (камера, fit, рендер-воркспейс, тосты). Интерактив — отдельный вход `SolveApp::start`
(«Start a command the way a toolbar click does», `crates/ui-egui/src/lib.rs:1709-1713`): `engine.execute` никогда не
открывает диалоги, `ui.start` запускает инструмент (`skills/solidcraft-commands/SKILL.md:22-23`).

Обратная инверсия: домен объявляет типы хуков, UI их подставляет — `CommandCheck = Arc<dyn Fn(&str,&Value,&Session) ->
Result<(),String>>` (`crates/engine/src/lib.rs:460-463`, установка `:946-967`), `EasyPrintUpload` (`:466-468`), дескриптор
рендерера `set_render_viewport` (`:1049`); на стороне UI — `Services` с замыканиями для диалогов файлов, HTTP, keychain,
установки (`crates/ui-egui/src/lib.rs:457-508`).

### 4.3 `crates/ui-registry`
Реестр виджетов кадра: `publish_handle/publish_rect/publish_count`, чтение `handle_at/rect_of/count_of`, очистка в начале
кадра (`crates/ui-registry/src/lib.rs:1-19,23-79`). Смысл отдельного крейта: «It depends only on `egui` and holds no app
types, so any UI component can publish without depending on the app» (`crates/ui-registry/README.md:1-6`); зависимость ровно
одна — `egui` (`crates/ui-registry/Cargo.toml:11-12`). Потому это `Shared`, хотя потребитель один — `ui-egui`
(`crates/ui-egui/Cargo.toml:17`). Выигрыш: сценарии, тесты и control-канал ищут виджеты **по имени, не по пикселям**
(151 JSON-сценарий в `crates/ui-egui/tests/scenarios/`).

### 4.4 control-протокол — «второй фронтенд» без тулкита
Два крейта намеренно:
- `crates/control` — протокол, «no UI toolkit» (`crates/control/Cargo.toml:2-3`): токен и файлы, loopback-сервер,
  `ControlRequest { method, params, reply }` (`crates/control/src/request.rs:12-27`), `Effect`, `DocumentWatch`
  (`crates/control/src/lib.rs:1-17`). Зависимости — `serde`, `serde_json` (+`getrandom` не-wasm) (`Cargo.toml:11-18`).
- `crates/control-egui` — egui-часть окна: `ui.screenshot`, `ui.resize` (`crates/control-egui/src/lib.rs:1-3`;
  `Cargo.toml:11-16`), потребитель — `ui-egui` (`crates/ui-egui/Cargo.toml:15`).

Протокол становится командами в диспетчере `ui-egui` (таблица методов, `crates/ui-egui/src/control.rs:1-46`):
```rust
// crates/ui-egui/src/control.rs:737-740
"engine.execute" | "command" => {
    let Some(id) = s("command").or(s("id")) else { return err("missing `command`") };
    wrap(execute(app, id, step_params(p)))
}
```
где `execute(...)` — «Run one command as `engine.execute` does: through `app.run`» (`crates/ui-egui/src/control.rs:173-178`).

**Доказательство разделения:** `crates/mcp` (L5) без egui — `engine + control + mcp-server + serde_json`
(`crates/mcp/Cargo.toml:11-15`), те же команды по JSON-RPC (`docs/architecture.md:11`); `apps/solidcraft-cli` headless без
`ui-egui`/`egui` (`apps/solidcraft-cli/Cargo.toml:30-36`); `mcp-server` — shared без UI (`crates/mcp-server/Cargo.toml:11-12`).
То есть UI — сменный адаптер над `Session::execute` + схемами, и это доказано исполнением, а не декларацией.

---

## 5. Переносимые приёмы для Rust-CAD на GPUI

1. **Шов — реестр команд как данные, два входа.** `CommandSpec` без типов тулкита (`crates/engine/src/cmd/mod.rs:159-187`)
   + `execute` (программно, без диалогов) vs `start` (интерактив) (`crates/engine/src/lib.rs:1659`,
   `crates/ui-egui/src/lib.rs:1709-1713`). В GPUI — `fn run(&mut self, id, params)` в оболочке окна.
2. **Проверка слоёв из `cargo metadata` + обязательная классификация.** `TABLE`, неизвестный крейт = ошибка
   (`xtask/src/layers.rs:43-88,196-199`) + белый список внутрислойных рёбер (`:93`). Новый крейт не проскочит молча.
3. **Denylist тулкитов с минимальным слоем** (`UI_CRATES`/`UI_MIN_LAYER`, `xtask/src/layers.rs:105-108,244-246`) и класс
   `Exempt` для apps — вместо `compile_error!` в каждом крейте. Аналог: `["gpui","gpui-component","winit","wgpu"]`, `=5`.
4. **Класс Shared + конструктивное доказательство извлекаемости** (`xtask/src/shared.rs:1-12,26-78,167-205`): собрать и
   прогнать тесты крейта в workspace только из shared-зависимостей. Сильнее списка рёбер, ловит скрытые связи.
5. **Инверсия зависимостей через типы-замыкания в домене, а не traits с gpui** (`CommandCheck`, `EasyPrintUpload`,
   `set_render_viewport` — `crates/engine/src/lib.rs:460-468,946-967,1049`; `Services` — `crates/ui-egui/src/lib.rs:457-508`).
6. **Отделить протокол от тулкит-адаптера** (`control` vs `control-egui`): протокол переиспользуют headless-инструменты,
   тулкит-специфика — в маленьком крейте (`crates/control/src/lib.rs:1-6`, `crates/control-egui/src/lib.rs:1-3`).
7. **Реестр виджетов кадра без типов приложения** (`crates/ui-registry/src/lib.rs:1-19`): тесты/сценарии/агенты адресуют
   элементы по имени; при смене тулкита меняются только типы `Pos2`/`Rect`.
8. **Списки UI генерировать из реестра**: `docs/features.md` из `command_specs()` (`crates/engine/src/cmd/mod.rs:322-387`),
   ключи `cmd.<id>` (`skills/solidcraft-commands/SKILL.md:16`), `DOCUMENTED` (`CONTRIBUTING.md:160-165`), тест схем
   (`crates/engine/src/schema/mod.rs:40-44`). Меню GPUI строится обходом реестра — дрейф невозможен.

Не копировать целиком: `xtask/src/layers.rs` (766 строк с тестами) — хватит `Class`+`TABLE`+`check`+`INTRA_LAYER_ORDER`
(~150 строк) и трёх тестов; и не верить докам вместо кода (пп. 3.6.5, 3.6.7).

---

## 6. Ключевые файлы

**Правила:** `xtask/src/layers.rs`, `xtask/src/shared.rs`, `xtask/src/ui_containers.rs`,
`xtask/src/main.rs:271-306,441-489`, `xtask/solidcore-public.txt`, `xtask/solidcore-seam.txt`,
`solidcore/Cargo.toml`, `solidcore/docs/layers.md`, `.github/workflows/ci.yml:401-444`.

**Доки (сверять с кодом):** `docs/layers.md`, `docs/architecture.md`, `CONTRIBUTING.md:100-129`, `AGENTS.md:13-16`,
`docs/book/src/dev/{architecture,commands,schemas}.md`, `skills/solidcraft-{commands,layers,ui}/SKILL.md`.

**Шов:** `crates/engine/src/cmd/mod.rs`, `crates/engine/src/cmd/inspect.rs:153,720-722`,
`crates/engine/src/lib.rs:460-468,473-564,946-967,1659-1712`, `crates/engine/src/schema/mod.rs`,
`crates/ui-egui/src/lib.rs:1-8,457-508,1298-1334,1709-1713`, `crates/ui-egui/src/control.rs:1-46,173-178,737-761`,
`crates/ui-egui/src/keymap.rs:10` (`command_specs`), `crates/ui-egui/src/toolbar.rs:1415,1648` (`find_command`/`info`),
`crates/ui-registry/{src/lib.rs,README.md}`,
`crates/control/{src/lib.rs,src/request.rs,README.md}`, `crates/control-egui/src/lib.rs`, `crates/theme/README.md`,
`crates/ui-text/`, `crates/color/`.

**Границы ядра:** `crates/kernel/src/lib.rs:1-13`, `crates/smlib/src/lib.rs:1-6`, `crates/geom/Cargo.toml`,
`crates/doc/Cargo.toml`, `crates/io/Cargo.toml`.

**Фронтенды-доказательства:** `apps/solidcraft-cli/Cargo.toml`, `apps/solidcraft-web/src/main.rs:1-8`,
`apps/solidcraft/src/main.rs:1-15`, `crates/mcp/Cargo.toml`, `crates/mcp-server/Cargo.toml`.
