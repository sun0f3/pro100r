# wgpu-рендерер pro100r: спецификация

**Status:** accepted (2026-11-13)

**Полное обоснование и разбор SolidCraft:**
`docs/research/2026-11-12-wgpu-viewport-replacement.md`.

## Решения

1. **Глубина.** Сцена рисуется в собственный offscreen-таргет `pro100r-gpu` с
   `Depth32Float` и **обращённой глубиной** (1 у near, 0 у far), затем
   блитится в `egui_wgpu` paint callback. Окно/egui остаются без глубины и без
   MSAA: `depth_buffer: 0`, `multisampling: 1`.
2. **Примыкания.** Основной режим — **площадка контакта**: точный
   прямоугольник пересечения двух панелей, полупрозрачный decal + контур,
   сквозь геометрию (`depth_compare: Always`, без записи глубины). Режимы
   `Выбранная` / `Все` / `Выкл`; AO — отдельная опция, по умолчанию выключен.
3. **Текстуры.** Только встроенные декоры: `Panel.decor: u8` (`0` — flat,
   `1` — дерево). `PanelFile.decor` с `#[serde(default)]`, `SCHEMA_VERSION`
   остаётся 1. Дерево — процедурная бесшовная текстура, волокно **вдоль U**,
   U = `length` панели; `tile_mm = [1200, 600]`. В палитру PropertyManager
   добавляется плитка «Дерево» с превью; цвет панели — tint.
4. **Код.** Отдельный крейт **`pro100r-gpu`** (layer 5). `pro100r-ui` —
   layer 6, зависит от `pro100r-gpu`. `UI_MIN_LAYER` остаётся 5. Таблица
   `xtask/src/layers.rs` обновляется в P0.
5. **Что не делаем в этой итерации:** пользовательские файлы-текстуры,
   библиотека декоров в JSON, AO по умолчанию, сечения/stencil, OIT,
   GPU-пикинг, былой painter-путь после P5.

## Прогресс

- **P0 — done (2026-11-13).**
  - `crates/pro100r-gpu` создан (layer 5); `pro100r-ui` переведён на layer 6;
    `UI_MIN_LAYER` остался 5; в `xtask` добавлен тест «UI может reach toolkit
    через shared crate».
  - eframe переведён на `Renderer::Wgpu`; окно без depth/MSAA.
  - offscreen color + `Depth32Float` (reversed, clear 0) + MSAA 4× (если
    формат поддерживает) с resolve; блит через `egui_wgpu::CallbackTrait`.
  - Spike-куб P0 (`PRO100R_GPU_SPIKE=1`) заменён в P1 реальной сценой;
    переключатель удалён.
  - Проверено: `cargo test` (все suites), `cargo xtask` (all contracts hold),
    `cargo clippy --workspace --all-targets --all-features -- -D warnings`,
    `cargo fmt --all --check`.
  - Headless: `cargo test -p pro100r-gpu` — near box occludes far box on Metal
    (readback пикселей), math-тесты reversed-проекции.
  - Скриншоты: `docs/screenshots/wgpu-spike.png` (spike) и штатный
    painter-путь на wgpu (проверен визуально, без регрессии).
  - Frame time не измерялся отдельно: сцена P0 — два бокса; бенчмарк — в P1.

- **P1 — done (2026-11-13).**
  - `Mat4` и `Camera::view_projection` в core; тесты совпадения с
    `Camera::project`, near/far от bounds, ortho.
  - `RenderScene` в core: комната, сетка, оси, панели-инстансы, рёбра и
    decals теней; near/far по bounds.
  - `pro100r-gpu` рисует `RenderScene`: room/panel/line/decal pipelines,
    reversed depth, FACE_BIAS; selection в шейдере, как у painter.
  - GPU-путь по умолчанию; painter-fallback `PRO100R_PAINTER=1` (и в
    headless UI-тестах без рендерера). `paint_order` остался только в
    fallback.
  - Headless: `cargo test -p pro100r-gpu` — near panel occludes far panel,
    orthographic Top view, translucent decal.
  - Скриншот: `docs/screenshots/wgpu-scene.png`; отличие от painter ~0.85 %
    (ширина рёбер 1 px, AA, selection).
  - Проверено: `cargo test`, `cargo xtask`, clippy, fmt — зелёные.
  - Не портировано в P1: толщина рёбер/selection и объём конфликта (P2),
    контакты (P3), текстуры (P4), удаление painter (P5).

- **P2 — done (2026-11-13).**
  - Экранные quad-линии: инстанс на сегмент, расширение в vertex shader,
    толщина в логических пикселях (body 1, hover 2, selection 3, conflict 2).
  - Hidden-line: `visible_box_edges` рисует только рёбра видимых граней
    (xray возвращает все), поэтому толстые quad'ы не вылезают за силуэт;
    рёбра за другими панелями скрывает depth.
  - Near-клиппинг перспективных сегментов на CPU + unit-тесты; ortho не
    клиппится, как и painter.
  - Hover и conflict: цвет/толщина рёбер; выбранная конфликтная панель
    показывает полупрозрачный объём конфликта (decals).
  - Selection fill совпадает с painter: egui премультиплицирует цвет в
    линейном пространстве, формула повторена (`191,241,255` против
    `190,240,255`).
  - Headless: толщина 1 vs 3 px, линия за панелью скрыта, near-crossing
    линия рисуется; core-тесты hover/объёма конфликта.
  - Скриншот: `docs/screenshots/wgpu-lines.png`; отличие от painter ~1.2 %
    (толщина/AA/края линий).
  - Проверено: `cargo test`, `cargo xtask`, clippy, fmt — зелёные.
  - Не портировано: контакты (P3), текстуры (P4), удаление painter (P5);
    объём конфликта рисуется под линиями, а не над ними.

- **P3 — done (2026-11-13).**
  - `ContactPatch` в core: face-to-face AABB-контакт, tolerance `0.5 мм`,
    ровно один патч на пару, точный прямоугольник пересечения, нормаль и
    номера граней; объёмное пересечение и касание ребром/углом не считаются.
  - `RenderScene.contacts`: fill + rim; рендерер рисует их после обычных линий
    с `depth_compare: Always` и без записи глубины, поэтому площадка видна
    сквозь панели. Цвета `CONTACT` / `CONTACT_RIM` в палитре.
  - Режимы `Selected` / `All` / `Off` в Dev-вкладке и меню Tools; `AppState`
    хранит режим; `ContactMode::shows` общий для сцены и статуса.
  - Статус: `Contacts: N (mode)`, где N — число **показанных** площадок.
  - `editor_preview` складывает вторую панель на первую со сдвигом: площадка
    400 × 400 мм видна сквозь верхнюю панель.
  - Тесты: контакты (один патч, зазор/tolerance, пересечение, ребро),
    фильтрация режимов, команды/статус, GPU-тест «контакт поверх панели».
  - Скриншот: `docs/screenshots/wgpu-contacts.png`.
  - Проверено: `cargo test`, `cargo xtask`, clippy, fmt — зелёные.

- **P4 — done (2026-11-13).**
  - `Panel.decor: u8` (`0` flat, `1` wood); `PanelFile.decor` с
    `#[serde(default)]`, `SCHEMA_VERSION` остаётся 1. Старый JSON без поля
    открывается как flat.
  - `crates/pro100r-core/src/decor.rs`: бесшовная процедурная sRGB-текстура
    256×256, волокно вдоль U, `tile_mm = [1200, 600]`, mip-цепочка до 1×1.
  - UV: большие грани — length × width, боковые — length × thickness, торцы —
    width × thickness; волокно вдоль length при всех `Orientation`.
  - GPU: текстура `Rgba8UnormSrgb`, mip + анизотропия 8, `Repeat`, Linear;
    цвет панели — tint. Flat-декор не сэмплит (белый tint).
  - PropertyManager: ряд Decor с кнопкой Flat и плиткой Wood; превью строится
    из **тех же байтов**, что грузит GPU, и тонируется цветом панели.
  - Пример: отдельная wood-панель на полу плюс stacked-пара с контактом.
  - Тесты: непрозрачность/бесшовность/направление волокна/ mips текстуры,
    UV для больших/боковых/торцевых граней и повёрнутых ориентаций, IO
    roundtrip и старый JSON без `decor`, UI-переключение декора.
  - Скриншоты: `docs/screenshots/wgpu-wood.png`,
    `docs/screenshots/wgpu-wood-palette.png`.
  - Проверено: `cargo test`, `cargo xtask`, clippy, fmt — зелёные.

- **P5 — done (2026-11-13).**
  - Удалены painter-путь, `SceneDescription`, `ScenePrimitive`,
    `scene::describe`, `scene::order`/`paint_order`, core-тест
    `scene_occlusion` и пример `preview_scene`.
  - Viewport рисует только GPU-сцену; фон остаётся egui-заливкой (её видят
    headless-тесты без GPU). `PRO100R_PAINTER`/`render_mode` удалены,
    painter-only `Camera::clip_polygon_near` тоже.
  - `SceneOptions` вынесены в `scene/options.rs`, геометрия — в
    `scene/geometry.rs`; `RenderScene` — единственная модель сцены.
  - eframe переведён на `default-features = false` + wgpu/default_fonts/
    accesskit/wayland/x11; `glow` больше не в активном графе зависимостей.
  - Добавлены `docs/adr/0010-wgpu-viewport.md` (ADR-0005 помечен superseded),
    обновлён `GLOSSARY.md` (depth, RenderScene, Contact patch, Decor,
    Viewport) и `docs/screenshots/editor.png`.
  - Тесты: `cargo test` (core/GPU/UI), `cargo xtask`, clippy, fmt — зелёные.
  - P3b (AO Off/Low/High) остаётся опциональной будущей фазой; обязательные
    P0–P5 закрыты.

## Архитектура (кратко)

```
crates/pro100r-core   RenderScene, ContactPatch, Mat4/view_proj, Panel.decor
        │
crates/pro100r-gpu    Renderer, offscreen targets, pipelines, wood texture,
        │             ViewportCallback (egui_wgpu), headless capture
        ▼
crates/pro100r-ui     Frame/callback placement, палитра, ручки, докеры
        │
apps/pro100r          eframe + Renderer::Wgpu
```

Ключевые механизмы:

- reversed depth: projection `z' = w − z`, compare/bias переворачиваются,
  clear глубины = `0.0`;
- `FACE_BIAS` на непрозрачных гранях, линии без bias; подсветка — bias к
  глазу, без записи глубины;
- линии — инстансные экранные квады (6 вершин на отрезок), ширина в px,
  near-clip в clip-space, sub-pixel fade;
- площадки контакта — O(n²) AABB-тестов в core, decal'ы в основном проходе;
- дерево — одна `texture_2d` + константный белый для flat, sRGB, mip,
  `Repeat`, анизотропия 8;
- UV: `(p − (center−half)) · u,v / tile_mm`, U вдоль `length`; для торцов
  U = width.

## Фазы

| # | Задача | Результат |
|---|---|---|
| P0 | Крейт `pro100r-gpu`, слои, eframe/wgpu, offscreen + блит, тестовый куб | `cargo run -p pro100r` на wgpu; `cargo xtask` зелёный |
| P1 | `Mat4`/`view_proj`, `RenderScene`, комната + панели instanced, near/far от bounds | depth-корректная сцена вместо painter'а |
| P2 | Экранные линии, hidden-line пул, selection/hover, конфликтный объём | рёбра не тонут и не мерцают |
| P3 | `ContactPatch` + decal/rim, режимы, `CONTACT`, статус | площадка контакта видна сквозь |
| P3b | AO prepass/term/blur, Off/Low/High (по умолчанию Off) | опциональные тёмные швы |
| P4 | `Panel.decor`, wood texture, палитра «Дерево», UV/tint | дерево вдоль длины |
| P5 | Удаление painter/`paint_order`, ADR-0010, GLOSSARY, тесты | старый путь удалён |

## Критерии приёмки

- Панель за панелью не просвечивает; пересекающиеся панели корректны в любом
  порядке вставки; камера внутри комнаты видит дальнюю стену.
- Две панели лицом к лицу → ровно один face-`ContactPatch`; зазор ≤
  tolerance есть, больше — нет; площадка не мерцает; скрытая видна сквозь.
- Дерево: волокно вдоль `length` при всех `Orientation`; квадрат `tile_mm`
  остаётся квадратом в мм; старый JSON без `decor` открывается flat; превью
  палитры совпадает с 3D.
- `cargo test`, `cargo xtask`, `cargo clippy -- -D warnings`,
  `cargo fmt --check` зелёные.

## Проверка

- Чистые тесты: матрица vs `project`, контакты, UV/декор, сериализация.
- Headless GPU: offscreen-рендер, readback, пиксельные проверки; без адаптера
  — skip с причиной, `PRO100R_REQUIRE_GPU=1` — падение.
- Скриншот: `editor_preview`/`PRO100R_SHOT` на wgpu.
