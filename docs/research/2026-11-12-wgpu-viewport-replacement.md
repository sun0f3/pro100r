# 3D-вид pro100r на wgpu: замена CPU-живописи по образцу SolidCraft

- **Наш проект:** `pro100r`, egui/eframe **0.31.1**, сейчас — CPU-живопись через
  `egui::Painter` (glow-бэкенд eframe по умолчанию, `wgpu` в `Cargo.lock` есть,
  но фича не включена).
- **Референс:** `reference/solidcraft`, commit `cf34b56f` (shallow-клон,
  Apache-2.0), egui **0.37**, `egui-wgpu` 0.37, wgpu **30**. Номера строк — по
  этому клону; наш код — по текущему дереву.
- **Дата:** 2026-11-12.
- **Решения (2026-11-13):** основной режим примыканий — **площадка
  контакта**; текстуры — только **встроенные декоры**, в палитру
  добавляется **«дерево» с волокном вдоль длины**; рендерер — отдельный
  крейт **`pro100r-gpu`**.
- **Статус:** P0–P3 реализованы (2026-11-13). P0: `pro100r-gpu`,
  eframe/wgpu, offscreen reversed depth, MSAA и блит. P1: `Mat4`/
  `view_projection` в core, `RenderScene` (комната, сетка, оси, панели,
  рёбра, decals), GPU-путь по умолчанию, painter-fallback
  `PRO100R_PAINTER=1`. P2: экранные quad-линии с толщиной, hidden-line
  фильтр, near-клиппинг, hover/conflict и объём конфликта. P3:
  `ContactPatch` (0.5 мм tolerance), всегда видимые fill/rim, режимы
  Selected/All/Off и статус. P4: `Panel.decor` (flat/wood), бесшовная
  процедурная wood-текстура с mip/UV, tint и плитка «Дерево» с превью. P5:
  painter/`paint_order`/fallback удалены, viewport только wgpu, glow убран,
  ADR-0010 и GLOSSARY обновлены. P3b (AO) остаётся опциональной. Все
  утверждения о SolidCraft — чтение кода, не запуск.
- **Задача:** заменить способ рисования 3D-сцены, чтобы получить (1) настоящую
  глубину, (2) подсветку пятен примыкания панелей, (3) текстуры.

---

## 0. Резюме

Предлагается перестать сортировать панели на CPU и рисовать их
полупрозрачными полигонами, а рисовать ту же сцену настоящими треугольниками
через wgpu: в собственный offscreen-таргет с **`Depth32Float` и обращённой
глубиной** (1 у ближней плоскости, 0 у дальней), затем блитить результат в
`egui_wgpu` paint callback — ровно так, как это делает приложение SolidCraft
(его egui-проход намеренно без глубины и без MSAA).

| Задача | Сейчас | Предлагаемый механизм | Что получаем |
|---|---|---|---|
| **Глубина** | Нет depth-буфера. Порядок панелей считается SAT/Kahn на CPU (`crates/pro100r-core/src/scene/order.rs`), контракт точен только для непересекающихся боксов (ADR-0005) | `Depth32Float` + reversed depth, `FACE_BIAS`, аппаратный depth-тест, near/far от радиуса сцены | Пересекающиеся панели, T-стыки, панели за стенами и камера внутри комнаты — корректны. `paint_order` и O(n²) hull/SAT уходят |
| **Пятна примыкания** | Нет понятия; видны только линии рёбер, нарисованные в порядке painter'а | CPU-детекция площадки контакта + полупрозрачный decal/rim сквозь геометрию (основной режим); AO — опционально | Выбранная панель показывает точные площадки контакта, в т.ч. скрытые; все контакты — по тумблеру |
| **Текстуры** | Плоский цвет на грань (`lit_color`), без UV, сэмплера и mip-уровней | Встроенные декоры (flat + wood) + текстура дерева, sRGB, mip, анизотропия; planar-UV в локальных мм панели, U вдоль `length` | Дерево с линиями волокна вдоль длины, без растяжения; цвет панели — tint |

Ключевой вывод по референсу: **SolidCraft — это не «готовый текстурированный
рендерер»**. Его интерактивный viewport рисует только палитровые цвета; текстуры
живут в отдельном path-tracer'е для картинок-«продуктов». Из SolidCraft берём
**архитектуру и механику глубины/линий/AO/оверлеев**, а текстуры проектируем
сами — по его же planar-frame модели (мм, tile, grain), но на нормальных
wgpu-сэмплерах.

Порядок внедрения — §5: сначала глубина (P0–P1), затем рёбра/выделение (P2),
затем площадки контакта (P3), AO — отдельной опцией (P3b), затем встроенное
дерево (P4), затем удаление старого пути (P5).

---

## 1. Что и как мы рисуем сейчас

### 1.1 Поток кадра

`RootView` вызывает `viewport::show`, который каждый кадр собирает сцену и
рисует её примитивами egui:

1. `SceneDescription::build(project, camera, conflicts, options)` —
   `crates/pro100r-ui/src/app/viewport.rs:155-165`,
   `crates/pro100r-core/src/scene/describe.rs:94-227`.
2. Сцена — плоский `Vec<ScenePrimitive>`, где есть только `Quad { corners, color }`
   и `Line { from, to, color, width }` (`describe.rs:11-28`). Ни нормалей, ни UV,
   ни материала, ни глубины.
3. `paint_scene` обходит примитивы по порядку, режет квады по near-плоскости на
   CPU (`Camera::clip_polygon_near`, `camera.rs:170-207`), проецирует вершины и
   добавляет `egui::Shape::convex_polygon` / `line_segment`
   (`crates/pro100r-ui/src/app/viewport.rs:546-608`).
4. Порядок панелей — **back-to-front**, вычисленный на CPU: пары с
   пересекающимися силуэтами сравниваются SAT-тестом, затем Kahn-топосортировка
   (`crates/pro100r-core/src/scene/order.rs:1-51`); вызов —
   `describe.rs:144-148`.
5. Внутри панели — атомарная группа: видимые грани, рёбра, подсветка, конфликты;
   interleaving с другой панелью невозможен (GLOSSARY, «Panel group»).

Глубины нет вообще: ближняя панель видна потому, что нарисована позже. Это
зафиксировано в **ADR-0005** («Panel paint order is a geometric depth order, not
document order») и в GLOSSARY («Paint order»).

### 1.2 Почему это и есть «проблема глубины»

ADR-0005 честно перечисляет границы контракта:

- порядок **точен только для непересекающихся панелей**; пересекающиеся
  (Advanced mode, конфликты) сортируются по глубине центра и могут быть
  нарисованы неверно;
- **атомарные группы** не позволяют «переплести» две панели, если одна из них
  ближе в одном месте и дальше в другом;
- корректность **предполагает камеру строго вне панелей**: внутри/на
  поверхности порядок «детерминирован, но бессмысленен»;
- O(n²) пар SAT; на панель — выпуклая оболочка силуэта (один раз), затем
  топосортировка. Пересчёт на каждый кадр и на каждое движение мыши
  (drag/zoom), потому что `SceneDescription::build` вызывается в `show` без
  кэша.

Дополнительные следствия, которых ADR не перечисляет:

- **Комната и панели** упорядочены не глубиной, а тем, что комната рисуется
  первой. Панель за дальней стеной (или вне комнаты в Advanced mode) всё равно
  нарисуется поверх стены, если попадает в её экранный след.
- **Рёбра не тестируются глубиной.** Скрытые рёбра отсекаются эвристикой «есть
  ли видимая грань» (`describe.rs:177-188`), а не буфером. На стыке двух панелей
  то, какое ребро перекроет другое, решает порядок групп, а не геометрия.
- **Оверлеи** (выделение, hover, конфликтный объём) — тоже просто раскрашенные
  полигоны в painter-порядке. Полупрозрачный `SELECTION` (alpha 0.30) и
  `CONFLICT_VOLUME` не сортируются по глубине и не тестируются.
- **Настоящих теней, AO и освещения по пикселям нет.** `lit_color` — это
  фиксированная ламбертова раскраска грани плюс замена цвета на выделении
  (`describe.rs:612-624`). То, что в UI называется «Shadow», — Dev-режим,
  проецирующий footprint выбранной панели на видимые поверхности комнаты
  (`describe.rs:128-141`, GLOSSARY «Shadow»).
- **Текстур нет.** Даже плоские цвета задаются на грань; UV, сэмплер, mip и
  анизотропия отсутствуют как понятия.

Итог: нам нужен не «ещё один слой сортировки», а **аппаратный буфер глубины**,
и вместе с ним — конвейер, в котором рёбра, оверлеи и текстуры рисуются в одном
depth-корректном проходе.

### 1.3 Что уже готово к переходу

- `SceneDescription` — чистые данные без UI-тулкита; тесты сцены headless
  (без окна и GPU).
- Пикинг уже лучевой: `ray_aabb` + `pick_panel_hit`
  (`crates/pro100r-core/src/scene/pick.rs:227-285`), от painter-порядка не
  зависит. Его можно сохранить без изменений.
- Камера уже умеет перспективу и ортопроекцию (`Projection`,
  `camera.rs:30-33,52`), `project`/`unproject` — `camera.rs:280-334`.
- `Panel` уже хранит `orientation`, а `length` в домене определён как размер
  **вдоль текстуры материала** (`panel.rs:78-84`, GLOSSARY): это готовый
  источник направления волокна для UV.
- eframe 0.31.1 умеет wgpu-бэкенд, depth-буфер и MSAA
  (`eframe-0.31.1/src/epi.rs:307-312,371`), а `egui_wgpu` даёт
  `CallbackTrait` + `PaintCallbackInfo` для рисования в общий render pass.
- Токены сцены уже собраны в `theme::scene` (`theme.rs:132-152`).

---

## 2. Как это сделано в SolidCraft

### 2.1 Границы и интеграция

- Вся GPU-работа — в крейте `crates/gpu` (слой L5): пайплайны, сцена, AO,
  оверлеи, headless-снимки (`crates/gpu/src/lib.rs:1-10`). UI-крейт только
  передаёт device/render pass.
- Мост — `crates/ui-egui/src/gpu.rs`: `ViewportCallback(pub Frame)` и
  `Renderer`, положенный в `egui_wgpu` `callback_resources`
  (`gpu.rs:1-8,20-24,106-160`). `prepare` получает `&Device/&Queue` и
  **кодирует сцену в offscreen-таргет** (`Renderer::prepare`), `paint` только
  блитит готовую текстуру в `RenderPass` egui (`gpu.rs:414-460`).
- Приложение держит **egui-проход без глубины и без MSAA**:
  `depth_buffer: 0`, `stencil_buffer: 0`, `multisampling: 1`
  (`apps/solidcraft/src/main.rs:1067-1073`). Сцена рисуется в отдельный
  `GpuTarget { format, depth: Depth32Float(+S8), samples: 4 }`
  (`crates/ui-egui/src/lib.rs:1041-1053`). Поэтому цели всегда различаются и
  кадр всегда идёт через offscreen + blit (`view.rs:3572-3575, 4254-4390`);
  прямой путь существует, но приложением не используется.
- `GpuTarget { format, depth, samples, tess, oit }`
  (`crates/gpu/src/view.rs:2553-2565`) описывает цель: цвет, depth-формат,
  MSAA.
- Headless-снимки используют **те же** пайплайны через `capture.rs`, поэтому
  тесты и CLI видят ровно то же, что окно (`lib.rs:1-10`,
  `crates/gpu/tests/depth.rs:1-13`).
- Наш аналог: `egui_wgpu::CallbackTrait` из 0.31 —
  `prepare(&self, device, queue, screen_descriptor, egui_encoder,
  callback_resources) -> Vec<CommandBuffer>` и
  `paint(&self, info, render_pass, callback_resources)`
  (`egui-wgpu-0.31.1/src/renderer.rs:88-121`). egui сам ставит viewport в
  пикселях и scissor по clip-rect перед вызовом `paint`
  (`renderer.rs:494-530`).

### 2.2 Глубина: reversed depth и bias

**Формат.** `depth_format(device, stencil)` выбирает `Depth32Float` /
`Depth32FloatStencil8` (при наличии фичи) / `Depth24PlusStencil8`
(`crates/gpu/src/lib.rs:46-52`). Для viewport'а с секциями нужен stencil,
поэтому фактически `Depth32FloatStencil8`.

**Обращённая глубина.** Включается только для 32-битного float:
`reversed_depth(format)` (`view.rs:2567-2579`). Мотив — issue #1434: грань в
0.3 мм перед другой «рябила» на 10 м. С reversed depth шаг float
пропорционален расстоянию (~2⁻²⁴ от него), а не сгущается у near-плоскости.
Механика:

- projection остаётся «0 у near, 1 у far», а GPU-матрица получает
  `z' = w − z`: `gpu_view_proj(vp, reversed)` меняет столбцы
  `[c0, c1, c3 − c2, c3]` (`view.rs:2606-2615`);
- все сравнения переворачиваются: `Less ↔ Greater`, `LessEqual ↔
  GreaterEqual` (`depth_compare`, `view.rs:2582-2593`);
- знак `DepthBiasState` переворачивается (`depth_bias`, `view.rs:2595-2599`);
- far = 0, near = 1 (`far_depth`, `view.rs:2601-2604`).

**Near/far** берутся от радиуса сцены, а не константой:
`clip(radius)` даёт `near = max(distance − 2r, distance·1e-3, 1e-3)`,
`far = distance + 2r`; для ортопроекции — `distance ∓ 4r ∓ 1`
(`crates/render/src/camera.rs:286-306`); `clip_bounds` дополнительно
прижимает near к половине расстояния до ближайшей точки, чтобы камера внутри
сцены не отрезала передние детали (`camera.rs:308-325`). Это важный приём:
даже без reversed depth адаптивный near на порядки улучшает точность.

**Сброс глубины.** В собственном offscreen-проходе глубина просто очищается в
`far_depth` (0.0 при reversed) — сброс не нужен. В **прямом** варианте
(рисование в проход egui, которым приложение SolidCraft не пользуется)
egui-wgpu очищает свой depth к `1.0` (`egui-wgpu-0.31.1/src/winit.rs:460-480`),
а для reversed это near; тогда SolidCraft первым делом рисует полноэкранный
треугольник в far (0.0) с `Always`/записью глубины и без цвета
(`view.rs:2300-2325, 3300-3315`). Без этого 3D не прошёл бы тест `Greater`.

**Bias.** Лица отодвигаются от глаза, чтобы рёбра и оверлеи не топились в
гранях: `FACE_BIAS = { constant: 8, slope_scale: 1.0 }` (`view.rs:3252-3268`;
применение — `2708-2711`). Линии рисуются без bias, с `LessEqual`
(`view.rs:3096`). Для подсветки — наоборот, к глазу:
`HIGHLIGHT_BIAS = { constant: -8, slope_scale: -1.0 }`, без записи глубины
(`view.rs:3233-3250`). Это лечит «спеклы и клинья», когда копия грани
вычислена в f32 чуть иначе, чем оригинал.

**Секции/капы.** Для разрезов SolidCraft использует stencil-паритет, а не
сравнение глубины, именно потому, что касающиеся тела лежат в одной плоскости
(`view.rs:2136-2143`). Для нашей задачи (без сечений) stencil не нужен, но
сам факт полезен: в местах контакта **глубина не различает поверхности**, и
это надо решать bias'ом/порядком, а не точностью.

**Проверки.** `crates/gpu/tests/depth.rs`:
- метка 0.3 мм на 10 м не «рябит» только с reversed float (24 бита дают шаг
  ~0.6 мм) — `depth.rs:98-170`;
- ребро в 0.5 мм за гранью не просвечивает на дизайне в 34 м — `depth.rs:262-278`;
- ребро, лежащее на грани, рисуется целиком под любым углом — `depth.rs:171-206`;
- ближайшая грань не «пробивается» дальней при любом размере сцены —
  `depth.rs:75-96`.

### 2.3 Геометрия и проходы

- Вершина обычного треугольника — 28 байт: `pos(3×f32) + normal(3×f32) +
  palette(u32)` (`view.rs:32`, `2477-2480`). UV/материала в вершине нет.
- Инстанс — 52 байта: 3×`vec4` жёсткого преобразования + palette
  (`view.rs:38`, `2504-2507`).
- Цвет — палитра `Rg32Uint`, 2048 на строку, `textureLoad`
  (`viewport.wgsl:61-75`), а не uniforms на draw.
- Проходы (`view.rs:3985-4075`): непрозрачные тела (обычные, planned GPU-tess,
  instanced) → PBR-preview → подсветка тел (hover/selected) → скрытые рёбра
  (`Greater`, тусклые) → видимые рёбра → ground AO/reference images →
  ghost/transparent. Секции вставляют stencil-проходы.
- Кадр приложения идёт через **offscreen-таргет**: `sc_ssaa` с цветом
  `rs.target_format`, `Depth32FloatStencil8` (clear — far), MSAA 4× и resolve,
  затем блит в проход egui (`view.rs:4254-4390`). Прямой путь «в проход egui»
  начинается с depth-reset, потому что egui очищает глубину в 1.0
  (`view.rs:2300-2302, 3756-3758`).
- AO считается в single-sample до суперсэмплинга/основного прохода
  (`view.rs:3671-3722`).
- Для нас всё это избыточно: 100 боксов, один instanced draw. Берём порядок
  «opaque → подсветка → линии → оверлеи» и очистку глубины в far на старте
  своего прохода (вместо depth-reset).

### 2.4 Линии и рёбра

Рёбра — настоящая геометрия, а не screen-space edge detection:
телселятор отдаёт общие вершины рёбер, так что две грани сходятся
бит-в-бит (`crates/geom/src/tess.rs:1-9,64-90`), а сцена превращает их в
32-байтовые записи `{ a, b, palette, width_word }` (`view.rs:966-975`).

Вершинный шейдер разворачивает каждый отрезок в **квад в экранном
пространстве**, 6 вершин на отрезок (`viewport.wgsl:809-868`):

- ширина постоянна в пикселях: `half = screen.xy * 0.5`,
  `off = nrm·s·w/2 + dir·(t·2−1)·w/2` (`:854-863`);
- линия тоньше пикселя рисуется шириной 1 px и **затухает по alpha** на
  недостающую долю (`wa/wd`, `:846-865`) — иначе субпиксельная линия,
  попавшая между строками, исчезает (тест `reference/solidcraft/crates/gpu/tests/thin_lines.rs:1-4,47-53`);
- конец за near-плоскостью отсекается **в clip-space** интерполяцией
  (`:818-846`), а не отбрасывается целиком;
- для толстых подсветок шириной слово упаковывает ещё и нормали двух
  смежных граней (октаэдр, 12 бит), а `lifted_z` поднимает глубину на
  расстояние в пикселях с учётом grazing-угла (`view.rs:161-187`,
  `viewport.wgsl:772-807`). Это чтобы полоса подсветки на грани, видимой
  «с ребра», не утопала в ней.

Скрытые линии — отдельный пул с `CompareFunction::Greater` и тусклым цветом,
рисуется **до** видимых, чтобы видимая выигрывала общие пиксели
(`view.rs:3096-3097`, `4034-4044`).

### 2.5 Ambient occlusion

Три прохода (`crates/gpu/src/view/ao.rs:1-8`):

1. `sc_ao_prepass` — depth `Depth32Float` + **`R32Uint` с битами глубины**
   (переносимый `textureLoad`, GLSL не умеет читать depth-текстуру), single-sample,
   размер viewport'а, long side ≤ 2048 (`ao.rs:130-133,363-371`);
2. `sc_ao_term` — перерисовывает ту же непрозрачную геометрию с реальными
   нормалями (не восстанавливает их из depth!) и считает затенение
   `R8Unorm`;
3. `sc_ao_blur` — 4×4 depth-aware blur с проверкой плоскости
   (`viewport.wgsl:425-454`).

Сэмплы — косинусная полусфера, golden-angle, повёрнутая на 4×4 тайл, с
джиттером радиуса и **span-тестом толщины**: каждый сэмпл проецируется дважды
(в точку и в точку + back·radius), чтобы далёкий передний план не давал
тёмный ореол (`viewport.wgsl:478-532`). Сэмплов 32 в покое, 8 при движении
(`view.rs:1000-1006`).

AO умножает **только ambient/fill**, не key light:
`k = 0.42 + 0.38·diff + 0.25·fill − (0.42 + 0.25·fill)·(1−visibility)`
(`viewport.wgsl:742`); максимум снятия ambient — 85% (`:531`). Радиус в
viewport-настройках — 4% диагонали сцены (`crates/ui-egui/src/viewport.rs:428-433`),
выключается `radius = 0` (`view.rs:1057`).

Это **единственный механизм в референсе, который сам находит швы контакта без
знания модели**. Для мебели его надо брать с малым радиусом (десятки мм), а не
4% диагонали сцены.

### 2.6 Выделение и hover

- Тело перерисовывается своими же треугольниками поверх модели с
  `HIGHLIGHT_BIAS` к глазу, без записи глубины; hover — аддитивный подъём
  цвета, selection — замена цвета (`viewport.wgsl:624-636`,
  `view.rs:4004-4015`, `3233-3250`).
- Рёбра выделения — halo + core, плюс тусклая скрытая копия
  (`crates/ui-egui/src/viewport.rs:3763-3777`).
- `product_highlights.rs` — это **не** подсветка примыканий: это
  depth-correct прозрачный слой выделения поверх отдельно отрендеренной
  картинки «продукта», с собственным depth/MSAA
  (`reference/solidcraft/crates/gpu/src/view/product_highlights.rs:1-2,159-178`). Полезен как рецепт «прозрачный
  оверлей, который не светит сквозь окклюзию».

### 2.7 Текстуры: чего в viewport'е нет

Это важно для ожиданий:

- Интерактивный viewport **не текстурирован вообще**: только палитровые
  цвета. Единственный текстурный объект — `GpuImage` (24 байта на вершину:
  `pos(3×f32) + uv(2×f32) + opacity(f32)`), спрайт-квад для референсных
  картинок/декалей, `Rgba8`, кэш по `(id, version)`
  (`view.rs:983-997,3672-3705`; шейдер `viewport.wgsl:883-899`).
- Настоящие материалы/текстуры — в отдельном path-tracer'е
  (`crates/gpu/src/path/*`, `crates/render/src/raytrace`): per-triangle
  `OpaqueSurface { base_color, metallic, roughness, ior }`, карты
  base-color/normal/roughness/metallic, ручной WGSL-сэмплинг.
- Текстурные UV там — **planar frame на тело**: `origin + u + v` в мировых
  мм, `uv = ((p−origin)·u/|u|², (p−origin)·v/|v|²)`
  (`crates/render/src/job/textures.rs:56-89`, `reference/solidcraft/crates/gpu/src/path/textures.wgsl:116-120`).
  Масштаб задаётся `tile_mm` (у дерева 240×480 мм), направление волокна —
  поворотом frame'а в плоскости (`crates/engine/src/cmd/render/library.rs:570-604`), `flip_v` и
  `normal_strength` — параметры записи
  (`crates/render/src/job/textures.rs:214-226`).
- Когда-то задуманный трипланар (`crates/render/src/mapping.rs:59-74`) не
  используется: это эскиз, а не механизм.

Вывод: для панелей мы делаем **свой** простой текстурированный проход, а из
SolidCraft берём planar-frame модель (мм, tile, grain) и ограничения
(≤ 2048 px, sRGB для base color).

### 2.8 Что берём и что не берём

| Берём | Не берём |
|---|---|
| `egui_wgpu` callback + `callback_resources` + offscreen/блит | path tracer, product-highlight offscreen, GPU-tess, OIT |
| `Depth32Float` + reversed depth, сравнения/bias/far; в своём проходе clear = far | stencil-капы разрезов (пока нет сечений) |
| near/far от радиуса/blob, `clip_bounds` | 2048-палитра, 52-байтные инстансы, LOD |
| `FACE_BIAS` (грани назад) + линии без bias | суперсэмплинг, render bundles, chunks |
| экранные квады линий, near-clip в clip-space, sub-pixel fade, lifted highlight | ручной анизотропный сэмплинг path-tracer'а |
| AO: depth+normal prepass, term, depth-aware blur, ambient-only | AO 4% диагонали как универсальный радиус |
| depth-correct подсветка (bias к глазу, без depth-write) | «product highlights» как механизм примыканий |
| headless-снимки теми же пайплайнами | `GpuImage`-индирекция и storage-buffer-текстуры |

---

## 3. Предлагаемая архитектура

### 3.1 Где живёт код

**Решение:** отдельный крейт **`pro100r-gpu`** (`crates/pro100r-gpu`,
package `pro100r-gpu`).

Слои. `wgpu` и `egui-wgpu` входят в `UI_CRATES` и требуют layer ≥ 5
(`xtask/src/layers.rs:31-36,57-60`). Правило «зависимость только вниз»
запрещает и зависимость на том же layer'е, поэтому:

| Пакет | Layer | Зависит от |
|---|---|---|
| `pro100r-core` | 2 | — |
| `pro100r-engine` | 4 | core |
| **`pro100r-gpu`** | **5** | core, egui, egui-wgpu, wgpu, bytemuck, pollster |
| **`pro100r-ui`** | **6** | core, engine, gpu, egui |
| `pro100r` (app) | Exempt | core, engine, ui, gpu, eframe |

`UI_MIN_LAYER` остаётся 5: `pro100r-gpu` — первый слой, которому можно
трогать GPU/UI-крейты. `xtask/src/layers.rs` получает две строки в `TABLE`
(`pro100r-gpu` → 5, `pro100r-ui` → 6) и, если тесты таблицы перечисляют
пакеты, обновление ожидаемых значений. Это единственная правка инфраструктуры;
дальше зависимости идут вниз.

Почему не модуль в `pro100r-ui`:

- headless-снимки и пиксельные тесты не тянут egui-шелл;
- рендерер — самостоятельный потребитель (`apps/pro100r`, будущие
  CLI/миниатюры/экспорт), граница «core → gpu → ui» честная;
- UI-крейт остаётся про шелл и компоненты, а не про пайплайны;
- цена — один раз обновить таблицу слоёв, а не обходить правило.

Что в **core** (headless, без wgpu/egui):

- `scene::render` — построение `RenderScene` (панели-инстансы, рёбра,
  контакты, комната, оси) из `Project + Camera + SceneOptions`; чистые данные,
  тестируемые без GPU.
- `scene::contact` — детекция контактных площадок (§3.7).
- `scene::camera` — `Mat4`/`view_proj` (f64) и f32-версия; `project`/`unproject`
  переводятся на неё же.
- `Panel.decor: u8` и константы встроенных декоров (§3.9).
- `theme::scene` — цвета; токены остаются единственным источником.

Что в **`pro100r-gpu`**:

- `Renderer`: offscreen color/depth/MSAA-таргеты, пайплайны, буферы,
  bind groups, текстуры декоров, AO, контактные decal'ы, блит;
- `ViewportCallback` (`egui_wgpu::CallbackTrait`) и `install`;
- `capture` — headless-рендер для тестов;
- генерация встроенной текстуры дерева (те же байты отдаются UI для превью).

Что в **`pro100r-ui`**:

- строит `Frame`/`RenderScene`, кладёт callback в `ui.painter()`;
- палитра декоров и PropertyManager;
- ручки/докеры/модалки остаются egui.

### 3.2 eframe/wgpu: включение и кадр

**Зависимости.** В `Cargo.toml` воркспейса:

```toml
eframe = { version = "0.31", default-features = false, features = [
    "wgpu", "default_fonts", "accesskit", "x11", "wayland",
] }
# в pro100r-gpu:
egui = { workspace = true }
egui-wgpu = "0.31"
wgpu = "24"
bytemuck = { version = "1", features = ["derive"] }
pollster = "0.4"          # headless-инициализация в тестах

# в pro100r-ui:
pro100r-gpu = { workspace = true }
```

Важно: `default-features = false` без `winit/default` требует явных `x11` и
`wayland` на Linux (eframe форвардит их в `egui-winit`/winit); на macOS они
безвредны. Если не хочется трогать фичи — можно оставить дефолт и добавить
`wgpu`, но тогда в бинарь попадёт и glow. Решение фиксируем в ADR.

**Куда рисуем: offscreen-таргет, как в приложении SolidCraft.** Его окно
специально оставляет проход egui без глубины и без MSAA —
`depth_buffer: 0`, `stencil_buffer: 0`, `multisampling: 1`
(`apps/solidcraft/src/main.rs:1067-1073`). Причина записана в самом коде:
«The window's pass (egui's) has no depth and one sample: the viewport draws its
scene offscreen with its own depth and MSAA, then blits it, so the UI pass pays
for neither» (`main.rs:1068-1071`). Сцена рисуется в собственный
таргет `{ format: rs.target_format, depth: Depth32Float(+S8), samples: 4 }` и
затем блитится в проход egui (`crates/ui-egui/src/lib.rs:1041-1053`,
`crates/gpu/src/view.rs:3572-3575, 4254-4390`). Так же и нам:

```rust
let options = eframe::NativeOptions {
    renderer: eframe::Renderer::Wgpu,
    depth_buffer: 0,      // egui-проход без глубины
    stencil_buffer: 0,    // пока без сечений
    multisampling: 1,     // UI не сглаживаем лишний раз
    ..Default::default()
};
```

`ViewportRenderer` (в `pro100r-gpu`) владеет:

- `scene_color` — `rs.target_format`, `RENDER_ATTACHMENT | TEXTURE_BINDING`;
- `scene_depth` — `Depth32Float`, reversed (**clear = 0.0**, far), с тем же
  `sample_count = N`, что и цвет (при MSAA);
- `scene_msaa` — 4× `rs.target_format`, `resolve_target = scene_color`
  (если samples > 1; fallback на 1× при отказе, как `msaa_check.rs`);
  таргеты пересоздаются вместе при смене размера;
- `blit_pipeline` — полноэкранный треугольник, читает `scene_color` и пишет в
  проход egui без глубины.

Почему так, а не «прямо в egui-проход с `depth_buffer: 32`
`multisampling: 4`»:

- depth-формат, clear и MSAA не зависят от настроек eframe и не навязывают
  4× всему UI;
- clear глубины — наш (`0.0`), поэтому **depth-reset не нужен**;
- тот же код рисует headless-снимки для тестов (без окна), как
  `capture.rs` в SolidCraft;
- AO/оверлеи/будущий пост-процесс получают собственные таргеты;
- это ровно архитектура приложения-референса.

Цена — один fullscreen blit и пересоздание таргетов при resize (с клэмпом по
`max_texture_dimension_2d`). Прямой вариант остаётся как быстрый P0-шорткат:
`depth_buffer: 32`, `multisampling: 4`, рисование в проход egui; тогда
**обязателен** depth-reset (ниже), потому что egui очищает глубину в `1.0`
(= near при reversed, `egui-wgpu-0.31.1/src/winit.rs:460-480`).

**Целевой формат цвета.** `egui-wgpu` предпочитает **не-sRGB**
`Rgba8Unorm`/`Bgra8Unorm` (`lib.rs:353-366`), т.е. gamma-space. Сцена рисуется
в таргет того же формата, и фрагментный шейдер **сам** кодирует линейный цвет
в sRGB (как `linear_out` в SolidCraft: `view.rs:3217`,
`viewport.wgsl:689`). Блит — прямая копия без преобразований (sampler
`Nearest`, blend выключен). Если формат когда-то станет sRGB — флаг
переключается, а не шейдер переписывается.

**Установка рендерера.** `eframe::Frame::wgpu_render_state()` доступен при
фиче `wgpu` (`eframe-0.31.1/src/epi.rs:751-753`). На первом кадре:

```rust
pub fn install(rs: &egui_wgpu::RenderState) {
    let mut renderer = rs.renderer.write();
    if !renderer.callback_resources.contains::<ViewportRenderer>() {
        renderer.callback_resources.insert(ViewportRenderer::new(
            &rs.device, &rs.queue, rs.target_format, 4,
        ));
    }
}
```

`callback_resources` — type-map, ресурсы живут столько же, сколько egui-wgpu
renderer; device/queue принадлежат eframe, поэтому `ViewportRenderer` хранит
только `wgpu::*`-объекты, но не device.

**Кадр.**

1. UI строит `RenderScene` (core) из проекта, камеры, выбора/hover/конфликтов
   и опций. Кэш — по ревизии документа + камере (см. §3.11).
2. В `ui.allocate_exact_size` (как сейчас, `viewport.rs:171`) кладётся
   `egui::PaintCallback` с `rect` вьюпорта.
3. `prepare`: `queue.write_buffer` инстансов (≈ 8–16 КБ на 100 панелей),
   uniform (матрица, камера, параметры), затем — **один проход в
   `scene_color`/`scene_depth`**: при включённом AO сначала prepass/term/blur,
   потом комната → панели (instanced) → контактные decal'ы → рёбра (hidden,
   visible) → подсветка/оверлеи. Clear глубины — `0.0` (far).
4. `paint`: блит `scene_color` (после MSAA-resolve) полноэкранным
   треугольником в проход egui, в `info.viewport_in_pixels()`.
5. egui после callback'а рисует докеры/ручки/модалки — ADR-0001 не меняется
   (сцена занимает всё окно, докеры поверх).

**Depth-reset — только для прямого варианта:**

```wgsl
// Полноэкранный треугольник в far; цвет не пишем.
struct Out { @builtin(position) pos: vec4<f32> };
@vertex
fn vs(@builtin(vertex_index) i: u32) -> Out {
    var p = array<vec2<f32>, 3>(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    return Out(vec4<f32>(p[i], 0.0, 1.0)); // far для reversed = 0.0
}
@fragment
fn fs() -> @location(0) vec4<f32> { return vec4<f32>(0.0); }
```

Пайплайн: `depth_compare = Always`, `depth_write = true`, `color write mask =
empty`, `multisample.count = 4`. В offscreen-варианте этот проход не нужен:
глубина очищается на старте прохода.

**Viewport/scissor.** В `paint` egui уже ставит viewport в физических пикселях
и scissor по clip-rect (`renderer.rs:505-528`); блит рисует полноэкранный
треугольник в этом viewport. Для своих проходов viewport ставится явно по
размеру таргета.

**DPI.** `PaintCallbackInfo` даёт `viewport` в точках и
`screen_size_px`/`pixels_per_point` (`renderer.rs:500-508`). Матрица зависит
только от aspect (одинаков в точках и пикселях); ширины линий/AO-радиус
задаются в пикселях физического таргета, поэтому умножаем на
`pixels_per_point`.

**Скриншоты.** `eframe` при фиче `wgpu` поддерживает
`ViewportCommand::Screenshot` и `Event::Screenshot`; `apps/pro100r/examples/editor_preview.rs`
продолжит работать, но эталонные пиксели изменятся (появится depth-корректная
сцена). Тест-эталоны надо обновить один раз и хранить как артефакты.

### 3.3 Камера и матрица

Сейчас `Camera::project`/`unproject` считают вручную
(`camera.rs:280-334`). Добавляем в core `Mat4`/`ViewProj` (f64) и
`Camera::view_proj(aspect, scene_radius) -> Mat4` по той же схеме, что в
SolidCraft:

- перспектива (колонки, глубина 0..1, y вверх):
  `[t/aspect, 0, 0, 0]`, `[0, t, 0, 0]`, `[0, 0, f/(n−f), −1]`,
  `[0, 0, n·f/(n−f), 0]`, `t = 1/tan(fov/2)`
  (`crates/render/src/camera.rs:327-338`);
- ортопроекция: `[1/w, 0, 0, 0]`, `[0, 1/h, 0, 0]`, `[0, 0, 1/(n−f), 0]`,
  `[0, 0, n/(n−f), 1]` (`camera.rs:334-338`);
- near/far от bounds сцены (`clip_bounds`), а не от константы 0.5 мм
  (`camera.rs:24`); `h` в ортопроекции — `Camera::half_height()`, `w = h·aspect`;
- view-матрица — из `screen_basis()` (right/up), `back = −view_direction()` и
  `position()` (`camera.rs:107-118,340`);
- reversed-вариант для GPU: `[c0, c1, c3 − c2, c3]`
  (`view.rs:2606-2615`), но **только** на границе с GPU; CPU-проекция остаётся
  «0 near … 1 far».

Требование: `project`/`unproject` и GPU-вершины должны давать одну и ту же
точку. Тест: для случайных точек и обеих проекций
`camera.project(p, vp)` совпадает с `matrix * p` после деления и перевода в
пиксели с точностью 1e-9. Это ловит рассинхрон, который сейчас возможен между
`project` и будущим шейдером.

`f32` на масштабе комнаты (мм, до ~1e4) безопасен: позиции в мировых мм,
матрица в f64, на GPU — f32. Для больших проектов позже — camera-relative
рендеринг; сейчас не нужен.

### 3.4 Данные сцены для GPU

Новый чистый тип в core (имя рабочее):

```rust
pub struct RenderScene {
    pub room: RoomDraw,
    pub panels: Vec<PanelInstance>,
    pub edges: Vec<EdgeSegment>,
    pub contacts: Vec<ContactPatch>,
    pub axes: [EdgeSegment; 3],
}

pub struct PanelInstance {
    pub center: [f32; 3],
    pub half: [f32; 3],
    pub color_srgb: [u8; 4],
    pub length_axis: u8,       // 0=X, 1=Y, 2=Z: направление length/волокна
    pub width_axis: u8,        // 0=X, 1=Y, 2=Z: нужно для торцевых граней
    pub decor: u8,             // 0 = flat, 1 = wood (встроенные)
    pub flags: u8,             // SELECTED | HOVERED | CONFLICT
}

pub struct EdgeSegment {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub color: [f32; 4],       // linear later
    pub width_px: f32,
    pub kind: EdgeKind,        // Body | Selection | Hover | Conflict | Contact
}
```

- Панели — **инстансы единичного куба**: 24 вершины (позиция+нормаль),
  36 индексов; в GPU-буфере инстанс — `center`, `half`, `color`, `flags`,
  `decor`, `axes` (length|width<<2), `_pad` (48 байт, выравнивание 4). UV-начало
  (`aabb.min`) не хранится: это `center − half`. Back-face culling делает GPU;
  CPU больше не перебирает 6 граней на видимость.
- Комната — активные поверхности по ADR-0002 (3 в перспективе, 1 в
  стандартном виде) + сетка линиями. ADR-0002 сохраняется: near-стены
  по-прежнему не рисуются, иначе они закроют панели изнутри. Но теперь
  поверхности рисуются в любом порядке — depth решает.
- Оси — 3 отрезка.
- Рёбра — все 12 на панель; скрытые отсекает глубина, а не эвристика. Для
  «X-ray»/hidden-line режима — второй пул с `Greater`.
- Контакты — см. §3.7.

Сборка `RenderScene` — O(n) по панелям; контакты — O(n²) дешёвых AABB-тестов,
но с кэшем по ревизии. `SceneOptions` переиспользуется (selection/hover/
conflicts/xray/shadows) — API UI не меняется.

### 3.5 Пайплайны и порядок проходов

N — число MSAA-сэмплов сцены (4). Пайплайны **offscreen-прохода сцены**
обязаны иметь `multisample.count = N`; блит-пайплайн живёт в проходе egui
(1×, без глубины) и имеет `count = 1`. Это два разных набора пайплайнов, и
путать их нельзя.

| # | Проход (внутри scene pass) | depth compare | depth write | blend | примечание |
|---|---|---|---|---|---|
| 0 | clear глубины | — | — | — | `0.0` = far (reversed), делается при старте прохода |
| 1 | комната (opaque) | GreaterEqual (reversed) | да | нет | cull back, Lambert |
| 2 | панели (instanced opaque) | GreaterEqual | да | нет | cull back |
| 3 | подсветка тел (selected/hover) | GreaterEqual + bias к глазу | нет | alpha | перерисовка тех же инстансов |
| 4 | контактные decal'ы | GreaterEqual + bias | нет | alpha | по режиму |
| 5 | скрытые рёбра | Less (reversed) | нет | alpha | тусклые, если включён hidden-line |
| 6 | видимые рёбра | GreaterEqual | нет | alpha | ширина в px |
| 7 | конфликтные объёмы | GreaterEqual | нет | alpha | как сейчас |
| 8 | X-ray/сквозные оверлеи | Always | нет | alpha | только в режиме инспекции |
| 9 | блит в egui-проход | нет depth | нет | нет | fullscreen tri, `count = 1` |

Линии и decal'ы рисуются **после** граней; грани отодвинуты `FACE_BIAS`,
поэтому рёбра не тонут. В отличие от SolidCraft, нам не нужны отдельные
проходы для PBR/ghost/stencil/ground AO — только опциональный AO-prepass,
который кодируется в `prepare` до scene pass.

**Bias-константы** (подбираются на Metal, значения — стартовые из референса):

```rust
const FACE_BIAS: wgpu::DepthBiasState =
    wgpu::DepthBiasState { constant: 8, slope_scale: 1.0, clamp: 0.0 };
const HIGHLIGHT_BIAS: wgpu::DepthBiasState =
    wgpu::DepthBiasState { constant: -8, slope_scale: -1.0, clamp: 0.0 };
```

Для reversed depth знак переворачивается (как `view.rs:2595-2599`), т.е.
`constant: -8` у граней фактически отодвигает их, а `+8` у подсветки —
приближает.

**Почему касающиеся панели не мерцают друг сквозь друга (z-fighting).** У двух соприкасающихся
граней нормали противоположны: грань A, смотрящая на B, отсекается
back-face culling'ом с той стороны, откуда мы смотрим, а вторая грань закрыта
телом. Совпадающие по глубине поверхности оказываются либо back-face, либо
внутри тела. Видимый шов — это ребро, а не совпадающая грань; его рисует
линейный проход поверх отодвинутых граней. Для пересекающихся панелей
(конфликтов) depth-тест решает корректно, без сортировки.

### 3.6 Рёбра и стыки

Рекомендуется сразу делать **экранные квады**, а не `LineList`:
`LineList` в wgpu даёт только 1 px, без управления шириной и с артефактами
субпиксельных линий. Рецепт SolidCraft переносится почти дословно:

- запись `{a, b, color, width_word}` (32 байта), `step_mode = Instance`,
  6 вершин на отрезок;
- ширина — в пикселях: обычные рёбра 1.2, hover 2.0, selection 3.0 (core/halo
  — 6.0), контактный контур 2.0;
- near-clip в clip-space;
- sub-pixel alpha-fade;
- для selection/hover — `lifted` слово с нормалями смежных граней и
  `lifted_z`, чтобы полоса не утопала в грани, видимой с ребра.

Рёбра панели — все 12; depth-тест сам скроет невидимые. Для технического
режима «hidden line» — второй пул с `CompareFunction::Less` (reversed) и
тусклым цветом, до видимых.

Стык двух панелей — это ребро одной панели, лежащее на грани другой. С
`FACE_BIAS` оно рисуется целиком; именно это сейчас ломается на порядке
painter'а. Отдельная подсветка контакта — §3.7.

### 3.7 Пятна примыкания: детекция и подсветка

**Решение:** основной режим — **площадка контакта**. Показываем точный
прямоугольник, по которому две панели соприкасаются, а не «тёмный шов» и не
подсветку граней. Площадка часто скрыта внутри стыка, поэтому рисуем её
сквозь геометрию (depth `Always`), чтобы её было видно; это осознанный режим
инспекции, а не ошибка глубины.

- Для выбранной панели площадки показываются автоматически.
- Тумблер `Примыкания`: `Выбранная` / `Все` / `Выкл`.
- Шов (AO) и подсветка граней остаются вторичными: AO — отдельная опция
  (§3.8), рёбра уже рисуются depth-корректно.

**Детекция (core, чистая, тестируемая).** Панели — axis-aligned boxes, поэтому
контакт — это пересечение проекций на две оси и равенство/малый зазор на
третьей:

```rust
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactPatch {
    pub panels: (usize, usize), // a, b
    pub axis: Axis,             // нормаль плоскости контакта
    pub plane: f64,             // координата вдоль axis
    pub rect_min: Vec3,         // прямоугольник (нулевая толщина по axis)
    pub rect_max: Vec3,
    pub gap: f64,               // 0 для касания, >0 для зазора
    pub kind: ContactKind,      // Face | Edge (Corner — позже)
}

pub fn contact_patches(panels: &[Panel], tolerance: f64) -> Vec<ContactPatch> {
    let mut out = Vec::new();
    for i in 0..panels.len() {
        for j in (i + 1)..panels.len() {
            let (a, b) = (panels[i].aabb(), panels[j].aabb());
            for axis in [Axis::X, Axis::Y, Axis::Z] {
                let k = axis.index();
                // Разделение вдоль оси: b выше a, a выше b, или пересечение.
                // Нахлёст по оси — это Conflict, а не контакт; пропускаем.
                let separated = b.min.component(k) >= a.max.component(k)
                    || a.min.component(k) >= b.max.component(k);
                if !separated { continue; }
                let gap = if b.min.component(k) >= a.max.component(k) {
                    b.min.component(k) - a.max.component(k)
                } else {
                    a.min.component(k) - b.max.component(k)
                };
                if gap > tolerance { continue; }
                // Пересечение по двум другим осям с положительной площадью.
                let (mut lo, mut hi) = (Vec3::ZERO, Vec3::ZERO);
                let mut area_axes = 0;
                for other in [Axis::X, Axis::Y, Axis::Z] {
                    if other == axis { continue; }
                    let o = other.index();
                    let l = a.min.component(o).max(b.min.component(o));
                    let h = a.max.component(o).min(b.max.component(o));
                    if h <= l { continue; }
                    lo = lo.with_component(o, l);
                    hi = hi.with_component(o, h);
                    area_axes += 1;
                }
                if area_axes == 0 { continue; } // касание углом/ребром — отдельный kind
                let plane = 0.5 * (a.max.component(k).min(b.max.component(k))
                    + a.min.component(k).max(b.min.component(k)));
                // ... заполнить ContactPatch, kind по area_axes
                out.push(ContactPatch { panels: (i, j), axis, plane, rect_min: lo,
                    rect_max: hi, gap, kind: if area_axes == 2 { ContactKind::Face }
                        else { ContactKind::Edge } });
            }
        }
    }
    out
}
```

Детали, которые надо решить тестами:

- `tolerance` — 0.1–1.0 мм (стык «заподлицо» и технологический зазор);
- отрицательный gap (нахлёст) — это Conflict, не контакт; для Advanced mode
  можно подсвечивать отдельно;
- контакт «ребро-в-ребро» (area_axes = 0) — линия, отдельный `ContactKind`;
- при контакте ребром цикл по осям даёт **два** вырожденных патча на одно
  ребро — дедуп по геометрии (или брать только ось с ненулевой шириной);
- не считать контактом две панели, стоящие рядом без соприкосновения
  (проверка площади > 0);
- `rect_min/rect_max` нулевые по `axis`; при рендере координата берётся из
  `plane`;
- кэш по ревизии документа.

**Почему CPU-детекция, а не screen-space edge detection.** Разрывы
глубины/нормалей в экранном пространстве (как silhouette-подчёркивание в
SolidCraft) находят все силуэты, но не дают точной площадки контакта и не
работают для скрытых стыков; CPU-патчи точны, тестируемы без GPU и дают
площадь/зазор для статуса. Screen-space можно добавить позже как
«технический» режим.

**Рендер площадки контакта.**

- Для каждой `ContactPatch` выбранной панели (или всех пар, по режиму) —
  заполненный quad: alpha 0.35, цвет `theme::scene::CONTACT` (новый токен),
  плюс контур 2 px тем же цветом.
- Decal кладётся ровно на плоскость контакта (`plane`), нулевой толщины;
  depth compare `Always`, depth write off, blend alpha. Поэтому площадка
  видна и тогда, когда она внутри стыка, и не мерцает с гранями.
- Площадка не должна «светиться» за пределами своей пары: контур — по
  `rect_min/rect_max`, не по всему пересечению экранных силуэтов.
- Обычный depth-тест — опция `только видимые` (если пользователь не хочет
  просвечивания); по умолчанию — сквозь.
- Контакты ребром/углом — вырожденные площадки: рисуем линию/точку тем же
  цветом; это следующая итерация, в MVP — только face-контакты.

UI: тумблер `Примыкания` (`Выбранная` по умолчанию / `Все` / `Выкл`),
счётчик `Contacts: N` в статусе для выбранной панели (позже).

**Приёмка:**

- две панели, поставленные встык лицом к лицу, дают ровно один face-патч
  с площадью, равной пересечению граней;
- зазор 0.5 мм при `tolerance = 1.0` — контакт есть, 2 мм — нет;
- панель, стоящая рядом без касания, контакта не даёт;
- подсветка не мерцает с гранью и не просвечивает сквозь постороннюю панель в
  обычном режиме;
- в режиме «сквозь» видна вся площадка, включая скрытую;
- ортопроекция и перспектива, а также камера внутри комнаты — одинаково
  корректны.

### 3.8 AO — опция (по умолчанию выключен)

AO не обязателен для площадки контакта и в первой версии **выключен**;
включается настройкой как дополнительная реалистичность. Механизм — упрощённый
вариант SolidCraft:

- `prepare` (до основного прохода) в offscreen-таргеты размером
  `min(viewport_px, 2048)` single-sample:
  1. depth+normal prepass той же геометрии (normal — `Rgba16Float` или
     `Rgba8Unorm` с кодировкой; depth — `Depth32Float`, reversed, свой);
  2. term `R8Unorm`: 16 сэмплов в полусфере вокруг нормали (8 при движении),
     радиус в **миллиметрах** (30–80 мм), golden-angle + поворот на 4×4,
     span-тест толщины;
  3. blur `R8Unorm`: 4×4 depth-aware.
- В основном фрагменте: `ambient *= mix(1.0, ao, strength)`; key light не
  трогаем. `strength` 0.6–0.85.
- Настройки: Off / Low (8 сэмплов) / High (16–32); авто-понижение при
  движении; выключение при wireframe.
- Стоимость на 1200×800: prepass + term ≈ 1–2 мс на Apple Silicon; при
  half-res — меньше. Для 100 панелей это доминирующая часть кадра, но всё
  равно дешевле текущего O(n²) SAT на каждый кадр.

Площадки контакта (§3.7) работают без AO; тёмные «естественные» швы
появляются только при его включении.

### 3.9 Текстуры: встроенный декор «дерево»

**Решение:** без библиотеки декоров и без смены схемы. `Panel` получает
`decor: u8`: `0` — плоский цвет, `1` — встроенное дерево. `PanelFile.decor`
сериализуется с `#[serde(default)]`, `SCHEMA_VERSION` остаётся **1**:

- старый файл без `decor` читается как `0` (flat);
- новый файл со старым бинарём: `serde` по умолчанию игнорирует неизвестное
  поле, панель останется flat — приемлемая деградация;
- миграции и `decor_library` в JSON нет.

Изменения в core:

```rust
// document/panel.rs
pub const DECOR_FLAT: u8 = 0;
pub const DECOR_WOOD: u8 = 1;

pub struct Panel {
    // ...
    pub decor: u8, // Panel::new -> DECOR_FLAT
}
```

`PanelFile` получает то же поле; `from_project`/`into_project` его переносят.
`Panel` — публичная структура, поэтому все её литералы `Panel { .. }` в коде и
тестах нужно дополнить `decor` (или строить через `Panel::new` и менять поля).

**Текстура дерева.** `pro100r-gpu` генерирует её детерминированно при старте:
512×512 (или 1024×1024) RGBA8, sRGB, бесшовная по обеим осям. Рисунок —
продольные линии волокна **вдоль U** с лёгким периодическим шумом; по V
линии повторяются с шагом `tile_mm`, поэтому на панели они идут вдоль
`length`. Базовая текстура нейтрально-светлая, чтобы `Panel.color` работал
как tint (по умолчанию — тёплый цвет ДСП).

- `tile_mm = [1200, 600]`: U — вдоль `length`, V — поперёк.
- генератор экспортирует и байты (`wood_rgba()`), и текстурный объект;
  UI берёт те же байты для превью в палитре, GPU — для сэмплера; расхождений
  «превью ≠ 3D» нет.
- тест: детерминированность (один seed → одни байты), период на границах,
  заметно больше вариации по V, чем по U (линии вдоль U).

**Палитра.** В PropertyManager к цветовым swatch'ам добавляется отдельная
плитка **«Дерево»** (превью из `wood_rgba()`), потому что это декор, а не
цвет:

- «Дерево» → `decor = DECOR_WOOD`, `color = DEFAULT_COLOR` (тёплый тон);
- любой цветовой swatch → `decor = DECOR_FLAT`, `color = swatch`;
- в 3D дерево = `texture.rgb * linear(color)`, т.е. оттенок можно менять,
  не теряя волокно.

**GPU.**

- MVP: одна `texture_2d` (wood) + константный белый для flat; ветвления
  вокруг `textureSample` нет: `base = select(vec3(1.0), wood.rgb, decor == 1)`.
  Когда декоров станет больше — `texture_2d_array` (все слои одного размера).
- `Rgba8UnormSrgb`, mip-цепочка на CPU (box-фильтр) и `queue.write_texture`
  по уровням, `mip_level_count = log2(max(w,h)) + 1`.
- Сэмплер: `AddressMode::Repeat` по U/V, `FilterMode::Linear` (trilinear),
  `anisotropy_clamp = 8` (при отсутствии
  `DownlevelFlags::ANISOTROPIC_FILTERING` драйвер молча оставит 1),
  `lod_max_clamp = 16`.
- Лимиты: edge ≤ 2048, одна текстура — 512²/1024²; память незначительна.
- Пользовательские файлы-текстуры в этой итерации не поддерживаются.

**UV: локальные мм панели, U вдоль `length`.** Из домена: `length` — размер
вдоль текстуры (`crates/pro100r-core/src/document/panel.rs:78-84`), значит
U = ось `length` (волокно), V — ось `width`; для торцевых граней (нормаль
вдоль length) U = width. Масштаб — `tile_mm` (1200×600 мм для дерева).

```wgsl
// p — world position, origin = center - half, n — нормаль грани.
fn panel_uv(p: vec3<f32>, origin: vec3<f32>, n: vec3<f32>,
            length_axis: vec3<f32>, width_axis: vec3<f32>,
            tile: vec2<f32>) -> vec2<f32> {
    // U вдоль волокна. На торце (n ∥ length) U идёт по width, иначе
    // cross(n, length_axis) был бы нулевым.
    var u = length_axis;
    if (abs(dot(u, n)) > 0.9) { u = width_axis; }
    u = normalize(u - n * dot(u, n));   // гарантированно в плоскости грани
    let v = normalize(cross(n, u));
    let d = p - origin;
    return vec2(dot(d, u), dot(d, v)) / tile;
}
```

Это metric mapping: на мм приходится фиксированное число текселей, ничего не
растягивается. Origin — `aabb.min` панели (`center − half`), чтобы текстура
была стабильна при движении/копировании (не «плыла» за камерой). На торцах
толщиной 16 мм получается узкая полоска того же дерева; отдельная кромка
(edge banding) — следующая итерация (второй декор и переключение по нормали).

SolidCraft хранит frame в мировых мм и ребейзит к камере для f32
(`reference/solidcraft/crates/gpu/src/path/textures.rs:136-138`); нам это не
нужно на масштабе комнаты.

**Освещение.** Для мебели достаточно:

```
albedo = texture(decor) * linear(tint)
diff   = max(dot(n, key_dir), 0)
fill   = 0.5 + 0.5 * dot(n, up)
light  = albedo * (0.55 * diff + 0.35 * fill * ao_visibility)
         + specular (опционально, Блинн с малой силой)
```

`ao_visibility` — из §3.8 (1.0, пока AO выключен). sRGB-выход — по флагу
формата (§3.2).

**Выделение на текстуре.** Не заменять цвет (потеряется декор): смешивать
`albedo = mix(albedo, selection_linear, 0.35)` + жирное ребро; hover —
`albedo * 1.08` + ребро 2 px. Так selection читается и на дереве.

**Приёмка:**

- `decor = 1` на панели 600×400 даёт волокно вдоль `length` при всех
  `Orientation`; волокно не растянуто (квадрат `tile_mm` — квадрат в мм);
- смена цвета меняет оттенок, но не рисунок; смена декора не пересобирает
  геометрию;
- старый JSON без `decor` открывается и выглядит как раньше;
- превью в палитре совпадает с текстурой в 3D.

### 3.10 Пикинг, выделение, ручки

- Пикинг остаётся **CPU ray-AABB** (`pick.rs:227-285`). GPU-пикинг не нужен:
  100 панелей — это 100 slab-тестов на клик, дешевле id-буфера.
- Hover/selection продолжают жить в `RootView` и попадать в `RenderScene`
  флагами инстансов; никакого второго источника истины.
- Resize-ручки остаются egui-оверлеем поверх 3D (они и сейчас рисуются
  painter'ом, `viewport.rs:610-640`). После перехода на callback их можно
  оставить как есть: они должны быть поверх сцены, depth им не нужен.
  Hit-test — прежний, в экранных пикселях.
- Конфликты — `EngineConflictReport` без изменений; красный цвет и объём
  переезжают в инстансы/оверлеи.

### 3.11 Производительность и кэш

- Draw calls: ≤ 9 (комната, панели, подсветка, decal'ы, 2 линии, оверлеи,
  блит). Панели — **один** instanced draw.
- CPU: сборка `RenderScene` O(n); контакты O(n²), но только при изменении
  документа; `paint_order`/SAT/оболочки удаляются.
- Upload: инстансы 100 × 64 Б = 6.4 КБ на кадр; можно писать каждый кадр без
  кэша. Позже — dirty-флаг по ревизии.
- Память GPU: vertex cube 24×24 Б + индексы; глубина 32F на 1200×800×4 ≈
  15 МБ; AO-карты при включении ≈ 3 × 1–4 МБ; текстуры — по §3.9.
- Время кадра: сцена тривиальна; доминируют AO (если включён) и заливка.
  Текущий painter на 100 панелях тратит O(n²) SAT на каждый кадр — это
  заметно на drag.

---

## 4. Три задачи: механизм и критерии приёмки

| Задача | Механизм | Критерий приёмки (проверяемый) |
|---|---|---|
| **Глубина** | `Depth32Float`, reversed, near/far от bounds, `FACE_BIAS`, аппаратный тест | Пиксельный тест: панель A за панелью B не просвечивает; пересекающиеся панели корректны в обоих порядках вставки; камера внутри комнаты видит дальнюю стену; на 8 м различие 0.3 мм не «рябит»; `paint_order` не вызывается |
| **Примыкания** | `contact_patches` (core) + decal/rim сквозь геометрию (основной режим); AO — опция | Две панели встык → 1 face-патч с площадью пересечения; зазор ≤ tolerance → есть, > → нет; площадка видна сквозь по умолчанию и не мерцает; режимы Выбранная/Все/Выкл |
| **Текстуры** | встроенное дерево + planar UV (U вдоль length) + tint + sRGB/mip/aniso | Дерево на панели 600×400 не растянуто (квадрат `tile_mm` — квадрат в мм); волокно вдоль `length` при всех `Orientation`; смена цвета — только оттенок, смена декора — без пересборки геометрии; нет mip-муара; старый JSON без `decor` открывается flat |

---

## 5. План внедрения

Оценки — грубые, для одного разработчика; каждая фаза оставляет приложение
рабочим. Задачи для трекера — `.scratch/wgpu-viewport/spec.md`.

### P0. `pro100r-gpu` + wgpu-бэкенд + offscreen/блит (1–2 дня)

- создать `crates/pro100r-gpu` (layer 5); в `xtask/src/layers.rs` добавить
  `pro100r-gpu → 5`, `pro100r-ui → 6`, обновить тесты таблицы; обновить
  `AGENTS.md` (слои);
- включить фичу `wgpu`, `Renderer::Wgpu`; окно оставить `depth_buffer: 0`,
  `multisampling: 1` (egui-проход без глубины);
- `Renderer` в `pro100r-gpu`: offscreen `scene_color` (`rs.target_format`) +
  `scene_depth` (`Depth32Float`, clear 0.0) + MSAA 4× с resolve + блит;
- `ViewportCallback` там же; UI ставит его на тестовый куб;
- проверить на macOS Metal: depth-тест, reversed-матрицу, MSAA, скриншот через
  `ViewportCommand::Screenshot`;
- **DoD:** куб с правильной окклюзией; `cargo run -p pro100r` не падает;
  `cargo xtask` зелёный; скриншот снимается; замер кадра записан.

### P1. Глубина вместо painter'а (3–5 дней)

- `Mat4`/`ViewProj` в core, `project`/`unproject` через неё; тесты
  эквивалентности;
- `RenderScene` (панели-инстансы, комната, оси, рёбра);
- пайплайны opaque + camera uniform + блит; unit cube + instancing;
- пересоздание таргетов по размеру, клэмп по `max_texture_dimension_2d`,
  fallback MSAA;
- удалить `paint_order` из UI-пути (оставить за флагом/фичей на 1 фазу);
- **DoD:** сцена визуально совпадает с текущей на непересекающихся панелях;
  пересекающиеся корректны; `paint_order` не вызывается; headless-тест
  «панель за панелью».

### P2. Рёбра, выделение, hover, конфликты (2–3 дня)

- экранные квады линий, ширины, near-clip, sub-pixel fade;
- hidden-line пул (опция), `FACE_BIAS`;
- подсветка тел (bias к глазу, без depth-write);
- конфликтный объём;
- ручки/ховер остаются egui;
- **DoD:** рёбра не мерцают и не тонут на гранях под любым углом; selection
  читается на текстуре и без; hidden edges не видны.

### P3. Площадки контакта (2–3 дня)

- `contact_patches` + тесты (core); tolerance, дедуп, лицо/ребро;
- decal/rim, depth `Always` (сквозь) + опция «только видимые»;
- тумблер `Выбранная/Все/Выкл`, токен `CONTACT`, счётчик в статусе;
- **DoD:** критерии §4; площадка точно совпадает с пересечением граней;
  не мерцает; скрытая видна сквозь; режимы переключаются.

### P3b. AO — опция (2–3 дня)

- prepass/term/blur, настройки Off/Low/High, авто-понижение при движении;
- по умолчанию **Off** (площадка контакта от AO не зависит);
- **DoD:** включение/выключение не ломает контактные decal'ы; нет ореолов;
  замер стоимости.

### P4. Встроенное дерево (2–3 дня)

- `Panel.decor: u8` + `PanelFile` с `#[serde(default)]`, без смены
  `SCHEMA_VERSION`;
- генератор `wood_rgba()` в `pro100r-gpu`, текстура/мипы/сэмплер;
- палитра «Дерево» с превью; цвет — tint;
- UV по `length_axis`/`width_axis` и `center − half`;
- **DoD:** критерии §4; старый JSON открывается; превью = 3D.

### P5. Уборка и документация (1–2 дня)

- удалить `crates/pro100r-core/src/scene/order.rs`, `SceneDescription::build`/painter-путь, старый
  `describe`-тест на paint order (или переписать его на GPU-контракт);
- обновить ADR-0005 → **superseded by ADR-0010** «3D-вид рисуется wgpu с
  depth-буфером»; ADR-0002 оставить (active surfaces);
- обновить GLOSSARY: Paint order → устаревший термин, Panel group → GPU
  instance, Shadow → AO/contact, X-ray;
- обновить `crates/pro100r-ui/tests/app_ui.rs`, `apps/pro100r/examples/editor_preview.rs`, эталоны
  скриншотов; удалить/переписать `crates/pro100r-core/tests/scene_occlusion.rs`;
- **DoD:** `cargo test`, `cargo xtask`, `cargo clippy -- -D warnings`,
  `cargo fmt --check` зелёные; приложение запускается и снимает скриншот.

---

## 6. Тесты

### 6.1 Чистые (без GPU)

- **Матрица:** `project(p)` == `view_proj * p` для перспективы и ортопроекции,
  случайные точки/камеры, допуск 1e-9; reversed-вариант совпадает с
  `z' = w − z`.
- **Контакты:** face-face встык; частичное перекрытие; зазор 0/0.5/2 мм;
  панели рядом без касания; нахлёст (Conflict) не считается контактом;
  ребро-в-ребро; tolerance.
- **UV:** для каждой `Orientation` U идёт вдоль `length`; квадрат `tile_mm`
  проецируется в квадрат на грани; торцевая грань переключает ось.
- **Инстансы:** размер/выравнивание структур, порядок полей, `bytemuck`
  round-trip.
- **RenderScene:** число инстансов = числу панелей; рёбра = 12 × n;
  контакты кэшируются.
- **Декор:** `decor` round-trip в `PanelFile`; JSON без `decor` → 0;
  генератор дерева детерминирован, бесшовный, вариация по V больше, чем по U;
  для каждой `Orientation` U идёт вдоль `length`.

### 6.2 Headless GPU (macOS Metal, Linux Vulkan/GL при наличии)

Харнесс — по образцу `crates/gpu/src/capture.rs` и `reference/solidcraft/crates/gpu/tests/depth.rs`:

```rust
let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
let adapter = pollster::block_on(instance.request_adapter(
    &wgpu::RequestAdapterOptions::default(),
)).expect("adapter");                       // wgpu 24: Option<Adapter>
let (device, queue) = pollster::block_on(adapter.request_device(
    &wgpu::DeviceDescriptor::default(), None, // wgpu 24: trace_path
)).expect("device");
// рендер в Rgba8Unorm (usage: RENDER_ATTACHMENT | COPY_SRC) + Depth32Float,
// copy_texture_to_buffer, readback.
```

Правила:

- без адаптера тест **пропускается** с причиной (как `or_skip` в
  `reference/solidcraft/crates/gpu/tests/depth.rs:22-33`); `PRO100R_REQUIRE_GPU=1` превращает пропуск в
  падение;
- пиксельные проверки — по цветам/областям, не по всему кадру:
  - панель за панелью: цвет дальней не появляется;
  - ребро на грани: доля пикселей ребра ≥ 90% от нарисованного «сверху»;
  - selection: пиксели выбранной панели смешаны с accent, скрытые — нет;
  - контакт: прямоугольник виден сквозь по умолчанию; в режиме «только
    видимые» скрыт, если перекрыт панелью;
  - копланарный контакт: дисперсия цвета в области шва ниже порога (нет
    спеклов);
  - reversed depth: 0.3 мм на 8 м (адаптация теста #1434).
- MSAA: тот же тест при samples = 1 и 4 (пайплайны не должны падать).
- Визуальный регресс: `PRO100R_SHOT`/`editor_preview` — снимок окна; хранить
  эталон и сравнивать с допуском (позже; не блокирует P1).

### 6.3 Интеграционные (egui, без окна)

- `egui::Context` + `egui_wgpu::Renderer` + headless device: собрать UI,
  получить `PaintCallback`, выполнить `prepare`/`paint` в offscreen-проход;
  проверить, что callback установлен и ресурсы на месте (как
  `render_workspace_tests.rs` в SolidCraft).
- `app_ui`: сцена рисуется, hover/selection меняют `RenderScene`, клики
  работают; тест (`crates/pro100r-ui/tests/app_ui.rs`) придётся обновить:
  `SceneDescription` больше не единственный источник.

---

## 7. Риски и открытые вопросы

1. **Версии.** Мы на egui/eframe 0.31.1 + wgpu 24, SolidCraft — 0.37 + wgpu 30.
   API, который нам нужен (`CallbackTrait`, `PaintCallbackInfo`,
   `depth_format_from_bits`, `NativeOptions.depth_buffer/multisampling`),
   есть в 0.31. Код референса нельзя копировать дословно (поля
   `immediate_size`, `multiview_mask`, `TexelCopy*` и т.п. отличаются), но
   идеи переносятся. Апгрейд egui — отдельная задача, не блокер.
2. **Glow vs wgpu.** Отказ от glow уменьшает бинарь, но требует проверки
   macOS/Linux и скриншот-пути. На первом шаге можно оставить обе фичи и
   выбрать `Renderer::Wgpu`; после P1 — убрать glow.
3. **Bias-константы** зависят от реализации (для float depth constant —
   в единицах 2^(exp−23)); стартовые 8/1.0 надо подобрать на Metal и
   зафиксировать тестом. Слишком большой bias «отрывает» рёбра от граней.
4. **AO-радиус.** 4% диагонали (SolidCraft) для комнаты 4 м — это ~200 мм,
   слишком много для швов панелей; берём 30–80 мм и настраиваем. Слишком
   малый радиус даёт шум; half-res + blur.
5. **Дерево: вид и масштаб.** Текстура процедурная (без лицензий), 512²/1024²,
   `tile_mm = 1200×600`; тон/контраст/частота линий подбираются визуально.
   Пользовательские PNG и импорт — следующая итерация.
6. **Схема проекта.** Принято: `decor: u8` с `#[serde(default)]`,
   `SCHEMA_VERSION` остаётся 1; тест «старый JSON без `decor` → flat».
   Библиотека декоров/файлы — только если понадобятся, тогда version 2.
7. **Примыкания.** Принята площадка контакта. Осталось: по умолчанию только
   выбранная панель или все; контакты ребром/углом — линия/точка; нужен ли
   режим «только видимые» в UI.
8. **Слои.** Решено: `pro100r-gpu` — layer 5, `pro100r-ui` — layer 6,
   `UI_MIN_LAYER = 5`. Правка `xtask/src/layers.rs`, `AGENTS.md` и тестов
   таблицы — часть P0.
9. **Скриншоты/тесты.** Текущие тесты завязаны на `SceneDescription`
   (`crates/pro100r-ui/tests/app_ui.rs`,
   `crates/pro100r-core/tests/scene_occlusion.rs`, `describe.rs`). Их придётся
   переписать; это не «побочный» объём, а часть P5.
10. **MSAA сцены.** egui-проход остаётся 1×/без depth; MSAA — только у
    offscreen-таргета сцены. Если 4× на драйвере не создаётся, нужен fallback
    на 1× (проверка пробным проходом, как
    `reference/solidcraft/crates/gpu/src/view/msaa_check.rs`). Пайплайны
    сцены и блита — разные наборы с разным `sample_count`.
11. **f32 и большие координаты.** На комнате 4 м всё хорошо; при
    экспорте/импорте дизайна в 30 м (как в тестах SolidCraft) позиции в f32
    ещё ок, но при 1e7 мм начнутся артефакты. Camera-relative рендеринг —
    заложить в будущее, не в P1.

---

## 8. Приложение: эскизы

### 8.1 Установка и callback (в `pro100r-gpu`)

```rust
pub struct ViewportCallback {
    pub scene_key: u64,
    pub scene: Arc<Mutex<Option<RenderScene>>>,
    pub camera: [[f32; 4]; 4], // reversed, column-major
    pub rect: egui::Rect,      // в точках; prepare переводит в пиксели
    pub contacts: bool,
}

impl egui_wgpu::CallbackTrait for ViewportCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(renderer) = resources.get_mut::<ViewportRenderer>() else {
            return Vec::new();
        };
        // Таргеты пересоздаются при смене размера; сцена рисуется целиком здесь,
        // в собственный color/depth, с очисткой глубины в 0.0 (far).
        renderer.render_to_target(device, queue, encoder, screen, self);
        Vec::new()
    }

    fn paint(
        &self,
        info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let Some(renderer) = resources.get::<ViewportRenderer>() {
            // Полноэкранный треугольник: scene_color -> проход egui (1x, без depth).
            renderer.blit(pass, &info);
        }
    }
}
```

`prepare` также кодирует AO-проходы в `encoder` (они выполнятся до scene pass,
в том же порядке кодирования).

### 8.2 Reversed-матрица

```rust
/// Столбцы, depth 0 у near и 1 у far, как у CPU.
pub fn gpu_view_proj(vp: [[f32; 4]; 4], reversed: bool) -> [[f32; 4]; 4] {
    if !reversed { return vp; }
    vp.map(|c| [c[0], c[1], c[3] - c[2], c[3]])
}
```

Сравнения/bias/far — из `depth_compare`/`depth_bias`/`far_depth`
(`view.rs:2582-2604`) или их локальные копии.

### 8.3 Инстанс

```rust
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuPanelInstance {
    pub center: [f32; 3],
    pub flags: u32,        // SELECTED | HOVERED | CONFLICT | EDGE_FACE
    pub half: [f32; 3],
    pub decor: u32,        // 0 = flat
    pub color: [u8; 4],    // sRGB tint
    pub axes: u32,         // length_axis | width_axis << 2
    pub _pad: [u8; 8],
}
```

Шаг 48 байт; `vertex_attr_array![2 => Float32x3, 3 => Uint32,
4 => Float32x3, 5 => Uint32, 6 => Unorm8x4, 7 => Uint32]`,
`step_mode = Instance`. Это GPU-упаковка; core-структура `PanelInstance`
хранит `u8/u16` и конвертируется при загрузке.

### 8.4 Контактный decal

```rust
// Прямоугольник на плоскости контакта; alpha 0.35, depth write off.
// Основной режим — depth_compare = Always (сквозь); «только видимые» —
// HIGHLIGHT_BIAS + GreaterEqual.
let corners = patch_corners(patch, camera_side);
pass.set_pipeline(&self.contact_pipeline);
pass.set_vertex_buffer(0, contact_vertices.slice(..));
pass.draw(0..6, 0..1);
```

В режиме «сквозь» — `depth_compare = Always` и `depth_write = false`; в
обычном — `GreaterEqual` + `HIGHLIGHT_BIAS`.

### 8.5 Headless-харнесс

```rust
struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    color: wgpu::Texture,
    color_view: wgpu::TextureView,
    depth: wgpu::Texture,
    depth_view: wgpu::TextureView,
    renderer: ViewportRenderer,
}
// render() → copy_texture_to_buffer → map_async → Vec<u8>.
```

### 8.6 Файлы (ориентир)

```
crates/pro100r-core/src/scene/render.rs        // RenderScene, PanelInstance, EdgeSegment
crates/pro100r-core/src/scene/contact.rs       // ContactPatch + детекция
crates/pro100r-core/src/scene/matrix.rs        // Mat4, ViewProj
crates/pro100r-core/src/scene/camera.rs        // + view_proj
crates/pro100r-core/src/document/panel.rs      // + decor: u8
crates/pro100r-core/src/io/schema.rs           // + PanelFile.decor (serde default)
crates/pro100r-gpu/src/lib.rs                  // Renderer, Frame, public API
crates/pro100r-gpu/src/target.rs               // offscreen color/depth/MSAA + resize
crates/pro100r-gpu/src/pipelines.rs            // pipelines, buffers, bind groups
crates/pro100r-gpu/src/callback.rs             // egui-wgpu мост, install
crates/pro100r-gpu/src/ao.rs                   // опциональный prepass/term/blur
crates/pro100r-gpu/src/decor.rs                // wood_rgba(), мипы, сэмплер
crates/pro100r-gpu/src/capture.rs              // headless
crates/pro100r-gpu/src/shaders/*.wgsl          // scene, lines, contact, blit
crates/pro100r-ui/src/app/viewport.rs          // ставит callback вместо paint_scene
crates/pro100r-ui/src/app/property_manager.rs  // плитка «Дерево»
xtask/src/layers.rs                            // pro100r-gpu 5, pro100r-ui 6
```

---

## 9. Источники

**SolidCraft (reference/solidcraft @ cf34b56f):**

- `reference/solidcraft/crates/gpu/src/lib.rs` — device, depth-форматы,
  public API.
- `reference/solidcraft/crates/gpu/src/view.rs` — сцена, пайплайны,
  reversed depth, bias, линии, проходы.
- `reference/solidcraft/crates/gpu/src/view/ao.rs` — AO-карты и prepass.
- `reference/solidcraft/crates/gpu/src/view/product_highlights.rs` —
  depth-correct оверлей выделения (не примыкания).
- `reference/solidcraft/crates/gpu/src/path/textures.rs`,
  `reference/solidcraft/crates/gpu/src/path/textures.wgsl`,
  `reference/solidcraft/crates/render/src/job/textures.rs` — planar frame,
  tile_mm, grain, материалы path-tracer'а.
- `reference/solidcraft/assets/shaders/viewport.wgsl` — освещение, AO,
  линии, подсветка.
- `reference/solidcraft/crates/gpu/tests/depth.rs`,
  `reference/solidcraft/crates/gpu/tests/thin_lines.rs` — воспроизведения
  #1434/#2823/#6328 и проверки линий.
- `reference/solidcraft/crates/ui-egui/src/gpu.rs`,
  `reference/solidcraft/crates/ui-egui/src/render_workspace.rs` — интеграция
  с egui-wgpu.
- `reference/solidcraft/crates/render/src/camera.rs` — clip/clip_bounds/
  view_proj.

**Наш код:**

- `crates/pro100r-ui/src/app/viewport.rs` — текущий painter.
- `crates/pro100r-core/src/scene/describe.rs`, `order.rs`,
  `camera.rs`, `pick.rs`.
- `crates/pro100r-core/src/document/panel.rs`, `crates/pro100r-core/src/io/schema.rs`.
- `docs/adr/0005-panel-paint-order.md`, `0002-room-surfaces-visible-from-the-camera.md`.
- `GLOSSARY.md` (Paint order, Panel group, Material, Shadow).
- `xtask/src/layers.rs`.

**Версии:** egui/eframe 0.31.1, egui-wgpu 0.31.1, wgpu 24.0.5 (lock);
SolidCraft — egui 0.37, wgpu 30, egui-wgpu 0.37.
