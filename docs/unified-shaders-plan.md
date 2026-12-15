# Единые шейдеры и материалы-данные: документ работ

Документ для того, кто продолжает работу (человек или агент) без контекста прежних обсуждений.
Он самодостаточен: что есть сейчас, что должно получиться, как это делать по этапам, как
проверять и на чём уже обжигались. Читать целиком перед первым изменением.

Состояние: этапы 0–2 сделаны (API шейдера, нативный рендерер читает шейдеры из файлов с
перезагрузкой, четыре слота текстур, время и оси камеры в кадре, материал
`fauri_material::ShaderMaterial` в обоих рендерерах и в общем редакторе; раздел «Shader API» в
`engine/README.md`). Этапы 3 и 4 сделаны: четыре материала Async Coop — файлы `fauri_material::ShaderMaterial` с
параметрами по именам и одним шейдером на оба рендерера; крейт `ac-materials` и
`assets/shaders/native` удалены. Этап 5 сделан: свет сцены — `fauri_graphics_core::SceneLightPlugin`,
общий `fauri-editor` показывает сцены игры как `ac-editor`. Цель раздела 1 достигнута. Глубина
сцены в нативном рендерере тоже сделана (решение 5.2, см. этап 3). Этап 6 сделан: шейдеры
движка — на том же API, портов для нативного рендерера не осталось; оба модуля API лежат в
крейте `fauri-shader-api`. Остаётся проверка и замер на Quest.

Разделы 2–6 описывают исходное состояние и решения (пути и имена в них — на момент написания);
что получилось и где лежит теперь — в итогах этапов раздела 7 и в `engine/README.md`.

## 1. Цель

Сейчас у каждого собственного материала игры три файла: Rust-структура, шейдер для рендерера
Bevy и порт для нативного рендерера. Редактору нужен код игры, чтобы показать сцену как в игре.

В конце должно быть так:

1. **Один файл на шейдер** (`assets/shaders/<имя>.wgsl`), он работает в обоих рендерерах.
2. **Материал — только файл данных**: шейдер, значения параметров, текстуры, состояние
   конвейера. Rust-структуры на материал нет.
3. **Новый материал или параметр — без пересборки**: появился файл — работает в редакторе и игре.
4. **Шейдеры перезагружаются на лету в обоих рендерерах** (сейчас нативные порты вкомпилированы).
5. **Свет сцены применяет движок**, а не игра.
6. **Общий `fauri-editor.exe` показывает сцены игры как в игре без кода игры.** Пакет редактора
   игры (`ac-editor`) остаётся необязательным: вид Слепого и виды с мест игроков.
7. Крейт `ac-materials` и папка `assets/shaders/native` исчезают.

Не цель: править значения из Inspector (он только показывает), менять `StandardMaterial`,
переводить логику игры в данные.

## 2. Репозиторий: что где

Корень: `D:\Projects\Empty\m3-bevy`. Общего Cargo workspace нет, их шесть:

| Workspace | Манифест | Что в нём |
|---|---|---|
| движок | `engine/Cargo.toml` | `engine/crates/*`, `engine/xr/*`, `engine/tools/*`; задаёт версию Bevy (0.19.1) и патч `bevy_mod_openxr` |
| редактор | `editor/Cargo.toml` | `fauri-editor-api`, `fauri-editor`, `app` (бинарник `fauri-editor`), `hub` (`fauri-hub`) |
| Async Coop | `games/async-coop/Cargo.toml` | крейты игры, `ac-desktop`, `editor` (`ac-editor`), `tools/bank-extract` |
| Async Coop XR | `games/async-coop/xr/Cargo.toml` | `app/ac-xr` |
| Match 3 Duel | `games/m3/Cargo.toml` | крейты игры, `m3-desktop`, инструменты |
| Match 3 Duel XR | `games/m3/xr/Cargo.toml` | `m3-xr`, `m3-android` |

Зависимости идут в одну сторону: игры → редактор → движок. Это проверяет
`pwsh engine/tools/check-deps.ps1`: движок не зависит ни от чего вне `engine/`, редактор — вне
`engine/` и `editor/`, и ни в одном файле `engine/` и `editor/` не должно быть слов игры
(`ac_game`, `async-coop`, `m3_` и т. п. — список в скрипте). **Новый код движка и редактора
нельзя привязывать к игре даже в комментариях.**

Каталог сборки общий: `target/` в корне (корневой `.cargo/config.toml`); сборки под Android —
`xr/target`. Списки фич Bevy повторены в шести манифестах (Cargo не наследует их между
workspace) — при добавлении фичи правьте нужный манифест, а не все.

Куда смотреть по этой задаче:

| Что | Где |
|---|---|
| Собственные материалы игры (4 шт.) | `games/async-coop/crates/ac-materials/src/{gradient_surface,candle_flame,candle_glow,ground_fog}.rs`, `lib.rs` |
| Шейдеры для Bevy | `games/async-coop/assets/shaders/*.wgsl` |
| Порты для нативного рендерера | `games/async-coop/assets/shaders/native/*.wgsl` (вкомпилированы через `include_str!`) |
| Файлы материалов | `games/async-coop/assets/materials/*.bsn` (70 шт.: 48 `StandardMaterial`, 19 `GradientSurface`, по одному `CandleFlame`, `CandleGlow`, `GroundFog`) |
| Загрузчик материалов из `.bsn` | `engine/crates/fauri-scene/src/loader.rs` (`MaterialFileLoader<M>`), `lib.rs` (`SceneMaterialApp::add_scene_material`) |
| Нативный рендерер: свои материалы | `engine/crates/fauri-graphics-native/src/custom.rs` (`NativeMaterialDesc`, `add_native_material`, `MAX_UNIFORM = 256`), `customs.rs` (конвейеры), `shaders.rs` (`custom_source`, `validate_custom_shader`), `shaders/custom_prelude.wgsl`, `shaders/custom_skin.wgsl` |
| Свет сцены | компонент `SceneLighting` — `engine/crates/fauri-scene/src/data.rs`; применение — `games/async-coop/crates/ac-game/src/view.rs` (50 строк) |
| Что редактор берёт у игры | `games/async-coop/crates/ac-game/src/preview.rs` (`PreviewPlugin`), `games/async-coop/editor/src/main.rs` |
| Предпросмотр материала и поля в Inspector | `editor/crates/fauri-editor/src/material.rs`, `ui/inspect.rs` (`asset_section`) |
| Импорт материалов из Unity | `engine/tools/asset-import`, таблица `shaders:` в `games/async-coop/import.ron` (строки ~247–283) |
| Такая же двойственность в движке | `engine/crates/fauri-graphics-edges/src/shaders{,/native}`, `engine/crates/fauri-ui-core/src/shaders{,/native}`, `engine/xr/fauri-graphics-xr-hands/src/shaders{,/native}` |

## 3. Как устроено сейчас

### 3.1. Материал игры

Пример — Candle Glow (`ac-materials/src/candle_glow.rs`, ~110 строк):

- структура с именованными полями (`color`, `intensity`, `falloff`…), `derive(Asset, Reflect, AsBindGroup)`,
  `#[type_path = "ac_materials"]`;
- упаковка полей в uniform из четырёх `vec4` (`CandleGlowUniform`);
- `impl Material`: шейдер по пути `shaders/candle_glow.wgsl`, `AlphaMode::Add`, без prepass и теней,
  `specialize` выключает отсечение граней;
- `native()` → `NativeMaterialDesc { shader: NATIVE (include_str!), skinned, uniform: fn(&M) -> Vec<u8> (std140),
  texture: fn(&M) -> Option<AssetId<Image>>, state: fn(&M) -> CustomState { blend, cull, depth_write, color_write, order } }`;
- `MaterialsPlugin` регистрирует: `MaterialPlugin::<M>`, `add_native_material`, `add_scene_material::<M>()`,
  и систему `tick_time`, которая каждый кадр пишет время в материалы Candle Glow и Ground Fog
  (в данных кадра нативного рендерера времени нет).

Файл материала называет Rust-тип в первой строке и поля по именам:

```
// jackdaw asset ac_materials::GroundFog
#m_groundfog_halloween
ac_materials::GroundFog {
    noise: "textures/t_groundfognoise.png",
    density: 0.75,
    ...
}
```

Сцены ссылаются на материал по типу и пути:
`bevy_pbr::mesh_material::MeshMaterial3d<ac_materials::GroundFog>("materials/m_groundfog_halloween.bsn")`.
**Тип материала записан в сценах и префабах** — при смене типа их надо переписать (или научить
загрузчик читать старую запись).

### 3.2. Чем различаются две версии шейдера

Математика совпадает почти построчно. Расходится обвязка:

| Что | Bevy | Нативный (`custom_prelude.wgsl`) |
|---|---|---|
| Матрица модели | `mesh_functions::get_world_from_local(instance_index)` | `draw.model` (push-константы) |
| В экран | `position_world_to_clip(world)` | `frame.view_proj[v.view] * vec4(world, 1)` (`v.view` — индекс глаза, multiview) |
| Камера | `view.world_position`, `view.world_from_view[0..1]` | `frame.eye[v.view]`; осей нет — берутся из строк `view_proj` |
| Время | `globals.time` | нет; материал несёт `time` в своём uniform |
| Uniform материала | `@group(#{MATERIAL_BIND_GROUP}) @binding(0)` | `@group(2) @binding(0)`, не больше 256 байт |
| Текстуры | сколько угодно, `@binding(1..)` той же группы | одна: `@group(1) @binding(0)` + сэмплер `@binding(2)` |
| Вершина | свой `struct Vertex` c `@location` | `VertexIn { position, normal, uv, view }`, готовый `standard_vertex` |
| Свет | PBR Bevy (`apply_pbr_lighting`) | `scene_diffuse_light(n, world)`: ambient + 2 направленных + до 8 точечных, Ламберт |
| Глубина сцены | `prepass_depth` (нужен `DepthPrepass` на камере) | нет |
| Аддитивный вывод | альфа 0 (смешивание Bevy premultiplied) | альфа 1 |

По материалам:

| Материал | Особенность, которую надо сохранить |
|---|---|
| Candle Flame | самый простой: текстура × цвет, без света. С него начинать |
| Candle Glow | свой вершинный шейдер (билборд), время, оси камеры, аддитивный |
| Gradient Surface | три текстуры в Bevy (рампа, смещение, кривая блика), в нативном только рампа; в Bevy полный PBR, в нативном Ламберт. 19 материалов — основная масса |
| Ground Fog | глубина сцены в Bevy, «пол» `native_floor` в нативном; время; прозрачный |

### 3.3. Что редактор берёт у игры

`PreviewPlugin` (`ac-game/src/preview.rs`): `ScenePlugin`, `MaterialsPlugin` (материалы),
`view::plugin` (свет сцены), `blind::plugin` (вид Слепого), `markers::register` (типы компонентов).
`ac-editor` добавляет переключатель «Blind view» и виды с мест.

В сценах используются восемь игровых компонентов: `ObjectsLayer` (489), `BlindableObject` (273),
`BlindOutlineObject`, `Seat`, `FocusCamera`, `ManualRest`, `ManualOpen`, `BombAnchor`. Это
маркеры: на картинку они влияют только через вид Слепого. Без кода игры редактор показывает их
как «из файла, не применён» (`fauri_scene::UnknownComponents`) — это нормально.

### 3.4. Что материалы берут у рендерера (итог этапа 0)

| Материал | Берёт из API | Пример в `fauri-material/src/shaders/samples` |
|---|---|---|
| Candle Flame | `standard_vertex`, текстура × цвет | `textured_unlit.wgsl` |
| Candle Glow | свой вершинный: `model`, `time`, `camera_position/right/up`, `world_to_clip`; `additive` | `billboard_glow.wgsl` |
| Gradient Surface | нормаль объекта в своём выходе вершины, рампа, `diffuse_light`; в Bevy сейчас ещё две текстуры и полный PBR (решения 5.1, 5.3) | `lit_ramp.wgsl` |
| Ground Fog | `time`, `view_depth`, `scene_depth` под `FAURI_SCENE_DEPTH`, иначе «пол» из параметра; прозрачный (решение 5.2) | `height_fog.wgsl` |

## 4. Что уже проверено

**Один тип материала Bevy 0.19 может рисовать шейдером, заданным в экземпляре.** Проверено
одноразовым прототипом (удалён; код ниже). Три шара одного типа материала: два с одним
шейдером и разными параметрами, третий — с другим шейдером, собственным вершинным шейдером и
без отсечения граней. Правка файла шейдера (и фрагментной, и вершинной части) применялась без
перезапуска.

Почему это работает штатно:

- `MaterialPipelineKey<M> { mesh_key, bind_group_data: M::Data }` — ключ конвейера включает
  данные экземпляра; требования к `M::Data`: `Clone + Hash + PartialEq + Eq`. `Handle<Shader>`
  подходит;
- `Material::specialize(pipeline, descriptor, layout, key)` может заменить
  `descriptor.fragment.shader` и `descriptor.vertex.shader`;
- параметры идут блоком фиксированного размера (`[Vec4; N]` как `#[uniform(0)]`); шейдер
  объявляет в его начале структуру меньшего размера — проверка привязок это допускает.

Ядро прототипа:

```rust
#[derive(Asset, TypePath, AsBindGroup, Clone)]
#[bind_group_data(Key)]
struct ShaderMaterial {
    #[uniform(0)]
    params: [Vec4; 8],
    #[texture(1)]
    #[sampler(2)]
    texture: Option<Handle<Image>>,
    shader: Handle<Shader>,
    own_vertex: bool,
    double_sided: bool,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key { shader: Handle<Shader>, own_vertex: bool, double_sided: bool }

impl From<&ShaderMaterial> for Key { /* копирует три поля */ }

impl Material for ShaderMaterial {
    fn enable_prepass() -> bool { false }
    fn enable_shadows() -> bool { false }
    fn specialize(_: &MaterialPipeline, descriptor: &mut RenderPipelineDescriptor,
                  _: &MeshVertexBufferLayoutRef, key: MaterialPipelineKey<Self>)
                  -> Result<(), SpecializedMeshPipelineError> {
        let key = key.bind_group_data;
        if let Some(fragment) = descriptor.fragment.as_mut() { fragment.shader = key.shader.clone(); }
        if key.own_vertex { descriptor.vertex.shader = key.shader.clone(); }
        if key.double_sided { descriptor.primitive.cull_mode = None; }
        Ok(())
    }
}
```

Импорты: `bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin}`,
`bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError}`,
`bevy::mesh::MeshVertexBufferLayoutRef`, `bevy::shader::Shader`.

**Прототип не проверял:** чтение текстур шейдером, несколько текстур, режимы смешивания на
экземпляр (`alpha_mode(&self)`), глубину сцены, упаковку параметров по именам, нативный рендерер.

Попутно выяснено:

- перезагрузка файлов работает только с фичей Bevy `file_watcher`; её включает `fauri-editor`, у
  `fauri-shell-desktop` самой по себе её нет;
- `fauri-scene` умеет показывать сцену, собранную в коде (`SceneFile::from_text`) — на этом
  построен предпросмотр материала в редакторе;
- горячая подмена кода систем (фича Bevy `hotpatching`) требует внешнего `dx`; от неё
  отказались, вместо неё в редакторе есть Rebuild (F5).

## 5. Решения, которые принимает владелец проекта

Приняты (перед этапом 3): 5.1 — общий рассеянный свет в обоих рендерерах; 5.2 — ветка
`FAURI_SCENE_DEPTH` в одном файле, **и** глубину сцены добавить в нативный рендерер с настройкой
проекта, которая её выключает, если она дорога для игры (отдельная работа, ещё не сделана, см.
этап 3); 5.3 — блик на шлеме не включать; тени — оставить (Gradient Surface и Candle Flame
отбрасывают и принимают тени в Bevy).

Их нельзя принимать молча. Спросить **до этапа 3**; до ответа делать этапы 0–2.

1. **Освещение Gradient Surface.** Один файл — одно поведение. Варианты:
   - (рекомендуется) общий упрощённый свет (ambient + направленные + точечные, Ламберт) в обоих
     рендерерах: монитор и редактор показывают то же, что шлем; картинка на мониторе немного изменится;
   - функция `lit()` разной точности: PBR в Bevy, Ламберт в нативном — картинки расходятся, как сейчас.
2. **Туман и глубина сцены.** Варианты:
   - добавить глубину сцены в нативный рендерер (дороже; туман станет точным и на шлеме; надо
     мерить кадр на Quest);
   - (рекомендуется для первого прохода) одна ветка под условием `FAURI_SCENE_DEPTH` в одном файле:
     с глубиной — как сейчас в Bevy, без неё — «пол» из параметра.
3. **Текстуры смещения и кривой блика в Gradient Surface на нативном рендерере.** Сейчас их там
   нет (в импортированных материалах смещение — белое, блик выключен). После перехода на общий
   формат несколько текстур станут доступны обоим рендерерам; включать ли блик на шлеме —
   решение по картинке и скорости.

## 6. Целевое устройство

### 6.1. Шейдер

Решено на этапе 0 (подробно — «Shader API» в `engine/README.md`): шейдер пишет `#import fauri` и
зовёт `fauri::standard_vertex(v)`, `fauri::time()`, `fauri::texture0`… Оба рендерера собирают файл
naga_oil, у каждого свой модуль `fauri` с одинаковыми именами: Bevy —
`fauri_bevy.wgsl` (`ShaderApiPlugin`), нативный — `fauri_native.wgsl` (`compose_material_shader`);
оба с этапа 6 в `engine/crates/fauri-shader-api/src/shaders`. Отличия
от черновика: текстуры — переменные `fauri::textureN`/`fauri::samplerN`, а не `fauri::sample(slot, uv)`
(WGSL не выбирает текстуру по значению); `diffuse_light` принимает ещё `frag_coord` (Bevy ищет по
нему кластер точечных источников); добавлена `view_depth(world)`; функции камеры — только в
вершинном шейдере (в нативном фрагментный шейдер не знает глаза). Оба входа (`vertex`,
`fragment`) обязательны.

Ограничения, которые диктует нативный рендерер: блок параметров ≤ 256 байт
(`MAX_UNIFORM`), число слотов текстур фиксировано (выбрать на этапе 1, ориентир — 4), скиннинг —
отдельный вариант вершины (`custom_skin.wgsl`).

В Bevy имена `fauri::*` — это модуль импорта (naga_oil, `#define_import_path`) или текстовая
подстановка; в нативном — текстовая прелюдия (naga без naga_oil). **Синтаксис должен
компилироваться обоими путями** — это главный вопрос этапа 0. Если `fauri::name` не проходит в
чистом naga, взять имена с префиксом (`fauri_time()`).

### 6.2. Материал

Один тип движка (рабочее название `fauri_material::ShaderMaterial`, в новом крейте
`engine/crates/fauri-material` или в `fauri-graphics-core`):

```
// jackdaw asset fauri_material::ShaderMaterial
#m_groundfog_halloween
fauri_material::ShaderMaterial {
    shader: "shaders/ground_fog.wgsl",
    blend: Blend,            // Opaque | Mask | Blend | Add
    cull: None,              // Back | Front | None
    depth_write: false,
    order: 0.0,
    params: { "density": 0.75, "bottom_color": [0.25, 0.37, 0.30, 1.0], ... },
    textures: { "noise": "textures/t_groundfognoise.png" },
}
```

Формат записи `params` и `textures` уточнить по возможностям `jackdaw_bsn` (словари,
вложенные значения) на этапе 4; если словарей нет — список пар.

Движок: читает `struct Material` из шейдера (naga: имена, типы, смещения), раскладывает
`params` в блок байтов по этим смещениям, незаданные поля — значения по умолчанию (нули или
из комментария-аннотации, решить на этапе 4). Один и тот же блок идёт в оба рендерера.

### 6.3. Свет сцены

`SceneLighting` применяет движок (новый плагин в `fauri-graphics-core` или `fauri-scene`): то, что
сейчас делает `ac-game/src/view.rs` — `GlobalAmbientLight`, `Exposure { UNIT_EXPOSURE_EV100 }`,
`Msaa::Sample4`, `Skybox` и превращение полосы из шести граней в кубическую текстуру.
`DepthPrepass` вешается на камеру, только если в сцене есть материал, которому нужна глубина.

## 7. Этапы

Порядок важен: каждый этап оставляет игру рабочей. После каждого — раздел 8 (проверки) и коммит.

### Этап 0. Спецификация API (1–2 дня) — сделан

- Выписать для четырёх материалов всё, что они берут у рендерера (таблица 3.2 — основа).
- Проверить, как одно и то же имя функции/структуры объявить для Bevy (naga_oil) и для
  нативного (naga, `custom_source` в `fauri-graphics-native/src/shaders.rs`). Написать по одной
  пробной прелюдии и скомпилировать Candle Flame обоими путями (для нативного —
  `validate_custom_shader`).
- Результат: раздел «API шейдера» в `engine/README.md` и ответ на вопрос о синтаксисе.
- Готово, когда: Candle Flame из одного файла компилируется обоими путями (ещё без отрисовки).

### Этап 1. Нативный рендерер (2–4 дня) — сделан

Итог: `NativeMaterialDesc { shader: NativeShader::Text | NativeShader::Asset(path), textures: fn -> Textures, .. }`;
`shader_sync.rs` копирует текст файла в мир рендера, `Customs::pipeline` компилирует новую
версию (ошибка — в лог, конвейер прежний; старые конвейеры уничтожаются через несколько кадров);
текстуры — `TEXTURE_SLOTS = 4` (слот `i`: `@binding(2i)`, сэмплер `2i + 1`; сэмплер у всех
один, линейный с обрезкой — повтор UV, как у шума тумана в Bevy, ещё не поддержан); в `Frame`
добавлены `forward`, `time`, `right[2]`, `up[2]`; `tick_time` и поле `time` у материалов игры
убраны, порты игры грузятся из `assets/shaders/native` и перезагружаются. Проверено: правка порта
Candle Flame при работающем редакторе с `--native` — «compiled again», сломанная правка —
ошибка в логе без падения, откат — снова собран. Картинку нативного рендерера глазами и на
шлеме не проверял.

Исходный план этапа:

Файлы: `fauri-graphics-native/src/{custom.rs, customs.rs, shaders.rs, extract.rs, uniforms.rs,
material_shader.rs}`, `shaders/custom_prelude.wgsl`, `shaders/fauri_api.wgsl`.

- Своим материалам на API собирать шейдер через `compose_material_shader` (уже есть, этап 0);
  `fauri::time()` в нативном модуле пока возвращает 0 — подставить время из кадра. Разметку
  `Frame` держать одинаковой в `custom_prelude.wgsl`, `fauri_api.wgsl` и Rust.
- Скиннинг на API: вариант `fauri::VertexIn` с суставами (сейчас `custom_skin.wgsl` только для портов).

- Шейдер — не `&'static str`, а текст из ассета: `CustomShaders` хранит источник по ключу
  (путь или `AssetId<Shader>`), `Customs::pipeline` пересобирает модули и конвейеры при смене
  текста. Ошибка компиляции — сообщение в лог и прежний конвейер, не падение.
- Несколько текстур (фиксированное число слотов) вместо одной.
- В данные кадра (`Frame`): время и оси камеры на глаз. Убрать `time` из материалов и
  систему `tick_time`.
- Готово, когда: существующие четыре порта работают по-прежнему (снимки совпадают), правка
  файла порта при работающем редакторе с `--native` меняет картинку.
- Нативный рендерер не попадает на снимки оболочки (`--screenshot` снимает рендерер Bevy) —
  нативную картинку проверять глазами или на шлеме; автоматом проверяется только компиляция
  (`validate_custom_shader`, тест `native_ports_compile`).

### Этап 2. Материал Bevy (1–2 дня) — сделан

Итог: `engine/crates/fauri-material/src/{material.rs, native.rs}`, `ShaderMaterialPlugin` (Bevy,
нативный через `NativeShader::PerMaterial`, `add_scene_material`, `Handle<Shader>` из пути в
файле); `fauri-editor` подключает его сам. `params: Vec<Vec4>` — пока вектора по порядку, имена —
этап 4. Загрузчик материалов `fauri-scene` теперь заранее грузит как картинки только пути с
расширениями картинок. Важно для этапа 3: `enable_prepass` и `enable_shadows` выключены (иначе
Bevy отдал бы шейдер материала проходам prepass и теней) — у нынешнего Gradient Surface они
включены (и у Candle Flame); перенося их, решить, нужны ли им тени и глубина в prepass (для тумана), и если да —
поддержать `prepass_vertex_shader` и отдельный вход шейдера.

Исходный план этапа:

- Тип `ShaderMaterial` по образцу прототипа (раздел 4): блок параметров, слоты текстур,
  шейдер и состояние конвейера в ключе; `alpha_mode(&self)` из `blend`.
- Регистрация в `fauri-scene` (`add_scene_material::<ShaderMaterial>()`) и в нативном рендерере
  (одна регистрация на тип вместо четырёх).
- Проверить то, чего не проверял прототип: чтение текстуры, две текстуры, `Blend` и `Add`.
- Готово, когда: тестовый материал с текстурой и прозрачностью рисуется в редакторе на шаре
  (предпросмотр материала уже есть), правка шейдера применяется на лету.

### Этап 3. Перенос четырёх материалов (3–5 дней) — сделан

Итог: `games/async-coop/assets/shaders/*.wgsl` — по одному файлу на API; типы `ac-materials`
ставят его вершинным и фрагментным, зовут `fauri_material::api_defs` (с этапа 6 — `fauri_shader_api::api_pipeline`) в `specialize`, в нативный
рендерер регистрируют тот же путь. `ShaderMaterial` и такие типы теперь в depth prepass и
отбрасывают тени шейдерами Bevy (`specialize` пропускает конвейер `prepass_pipeline`);
полупрозрачные `ShaderMaterial` получают `NotShadowCaster`. `fauri::diffuse_light` в Bevy — свет
Bevy белой матовой поверхности без зеркального отражения (с тенями), а не полный PBR.
Сравнение с эталоном (снимки редактора, рендерер Bevy): сцена `minivan` с трёх мест совпадает
(разница ≤ 2 из 255), Gradient Surface на шаре — без блика (до 17 из 255), Ground Fog на шаре
изменился: у камеры предпросмотра нет глубины, и вместо «сцены бесконечно ниже» туман теперь
видит пол на `native_floor`, как на шлеме. Нативная картинка глазами и на шлеме не проверена;
замер кадра на Quest (`bench-quest.ps1`) не делался.

По решению 5.2 сделано позже: глубина сцены в нативном рендерере — отдельный проход
глубины перед проходом кадра (`fauri-graphics-native/src/depth_pass.rs`; WGSL/naga не умеют
input attachments, поэтому не подпроход), включается тем же `DepthPrepass` на камере, что и в
Bevy, то есть `scene_depth` проекта выключает её в обоих рендерерах. API: `fauri::view_index(v)`,
`fauri::view_depth(world, view)`, `fauri::scene_depth(frag_coord, view)` (глаз передаётся во
фрагментный шейдер flat-варьингом). Проверено на ПК снимком окна (`PrintWindow`): с глубиной
туман тает у штор и сиденья, как в Bevy; без неё — плоский срез. Не проверено: шлем (multiview,
foveation: проход глубины идёт без карты плотности, в полном разрешении) и цена кадра на Quest
(`bench-quest.ps1` с `scene_depth` и без).

Исходный план этапа:

Порядок: Candle Flame → Candle Glow → Gradient Surface → Ground Fog.

- Для каждого: один шейдер против API, удалить порт из `shaders/native`, сравнить снимки.
- Эталонные снимки снять **до** начала этапа (раздел 8.3) и положить вне репозитория.
- Готово, когда: `assets/shaders/native` пуст, сцена `minivan` на рендерере Bevy отличается от
  эталона только там, где это следует из решения 5.1, нативная картинка проверена глазами.

### Этап 4. Материал как данные (2–3 дня) — сделан

Итог: `params: HashMap<String, Vec<f32>>` в файле — `map[("density", [0.75]), ...]`;
`fauri_material::params` читает структуру в `@binding(0)` группы материала из модуля, собранного
нативным компоновщиком (имя, тип, смещение), `pack_params` раскладывает значения в
`ShaderMaterial::block` при правке материала или шейдера (лишнее имя, не то число значений —
предупреждение в логе). Скаляры — `f32`/`i32`/`u32`, векторы до 4; матриц и массивов нет.
Текстуры остались слотами `texture0`..`texture3` (имена слотов — в комментарии шейдера).
Шейдеры игры объявляют параметры именованными полями; 22 файла переведены скриптом (значения
по умолчанию прежних типов вписаны явно), ссылки в 21 сцене и префабе —
`MeshMaterial3d<fauri_material::ShaderMaterial>`. Код игры: `GradientSurface` →
`ShaderMaterial`; что пропускает брошенный предмет — по шейдеру материала
(`throwables/passable.rs`). Импортёр: `shaders:` в `import.ron` — `wgsl`, `blend`, `cull`,
`depth_write`, поля → параметры по имени или слот текстуры; проверено запуском на настоящем
Unity-проекте во временную папку: все 22 файла совпали по значениям (кроме `native_floor`,
которого в Unity нет, — 0 в обоих), сцены и префабы — по содержимому (порядок строк
эмиттера разный и раньше). Inspector показывает словарь по строке на ключ
(`params.density`), короткие списки — значениями. Тест `ac-game/tests/materials.rs`
сверяет каждый файл материала с его шейдером. Снимки `minivan` с трёх мест совпадают с этапом 3.

Исходный план этапа:

- Чтение `struct Material` из шейдера, раскладка `params` по именам.
- Переписать 22 файла материалов игры в новый формат и ссылки на них в 21 файле сцен и префабов
  (`MeshMaterial3d<ac_materials::X>` → `MeshMaterial3d<fauri_material::ShaderMaterial>`) —
  скриптом, не руками; проверить `git diff --stat` на разумность.
- `engine/tools/asset-import`: таблица `shaders:` в `import.ron` называет файл шейдера и
  соответствие свойств Unity параметрам, а не Rust-тип.
- Inspector: раздел материала показывает параметры по именам (сейчас — поля через рефлексию).
- Удалить крейт `ac-materials` (и из `games/async-coop/Cargo.toml`, и из зависимостей `ac-game`).
- Готово, когда: новый материал создаётся добавлением `.wgsl` и `.bsn` без сборки и виден в редакторе.

### Этап 5. Свет сцены в движок, редактор без кода игры (1–2 дня) — сделан

Итог: `engine/crates/fauri-graphics-core/src/scene_light.rs` — `SceneLightPlugin { scene_depth }`
(ambient, небо из полосы граней, экспозиция, MSAA 4x, `DepthPrepass`, если `scene_depth`), на
камерах, которые есть в момент появления `SceneLighting` (как было в игре: камеры меню и вида
Слепого игра ведёт сама). Игра подключает его (`ac-game/src/lib.rs`), `view.rs` удалён;
`fauri-editor` подключает его сам с `scene_depth` из `project.ron` (новое поле, по умолчанию
`true`) — это и есть настройка проекта из решения 5.2 (пока действует на рендерер Bevy; в
нативном глубины ещё нет). `PreviewPlugin` игры больше не добавляет свет. Проверено: снимок
`minivan` в общем `fauri-editor` и в `ac-editor` с одной точки совпадает попиксельно; `ac-editor`
с мест игроков совпадает с эталоном этапа 3.

Исходный план этапа:

- Перенести `view.rs` в движок (6.3), игра его только подключает.
- `fauri-editor` подключает свет и `ShaderMaterial` сам.
- Готово, когда: `fauri-editor.exe --project games/async-coop --open scenes/minivan.bsn`
  (без `ac-editor`) даёт ту же картинку, что `ac-editor.exe`, кроме вида Слепого.
- Обновить `project.ron` и README: `editor: Some("ac-editor")` остаётся, но описан как необязательный.

### Этап 6. Шейдеры движка (3–5 дней) — сделан

Итог: обводка, заливка и контур (`fauri-graphics-edges`), наведение (`fauri-ui-core`), руки и курсор
луча (`fauri-graphics-xr-hands`) — по одному файлу WGSL на API; папки `shaders/native` и
прелюдия портов (`custom_prelude.wgsl`, `custom_skin.wgsl`, `validate_custom_shader`) удалены,
нативный рендерер собирает только шейдеры на API. Что для этого изменилось:

- Новый крейт `fauri-shader-api`: оба модуля `fauri` рядом (`fauri_bevy.wgsl`, `fauri_native.wgsl`),
  `ShaderApiPlugin` и `add_shader_api`, `api_pipeline` (вместо `fauri_material::api_defs`: ставит
  определения и вершинный формат API, для меша без нормалей или UV подставляет позиции). Тест
  сверяет имена и сигнатуры двух модулей. Крейты материалов больше не зависят ради API от
  `fauri-material`.
- API расширен: `SkinIn` и `skin_model` (под `SKINNED`), `model_vertex`, `normal_matrix`,
  `viewport_size`. Положение глаза во фрагментный шейдер передаётся flat-варьингом.
- Нативный рендерер: `ShaderVariant { skinned, scene_depth }` — шейдер собирается в нужном варианте,
  `validate_material_shader` проверяет все четыре. `ShaderMaterial` зарегистрирован и для
  скиновых мешей. `CustomState::scene_depth` решает, рисуется ли материал в глубину сцены:
  `ShaderMaterial` (непрозрачный и с маской) — да, материалы движка — нет, как в prepass Bevy
  (до этого в нативную глубину попадали все непрозрачные свои материалы).

Проверено на ПК снимками до и после (редактор игры, оба рендерера; нативный — снимком окна):
вид Слепого сцены `minivan` (рёбра и заливка) совпал попиксельно в обоих; временная сцена со
всеми материалами движка на обычных и скиновых мешах (три прохода руки, заливка с рёбрами,
контур, наведение, курсор, меш из одних позиций) — в нативном попиксельно, в Bevy разница до
9 из 255 на «руке» (её вершины теперь идут через API, а не через вершинный шейдер Bevy). Не
проверено: шлем (руки в игре, multiview) и материалы на зеркальных объектах.

Итого без этапа 6: 10–18 дней. Оценки грубые.

## 8. Проверки

Команды — из корня репозитория, в PowerShell или Git Bash.

### 8.1. После каждого изменения

```
cargo check --manifest-path engine/Cargo.toml
cargo check --manifest-path editor/Cargo.toml
cargo check --manifest-path games/async-coop/Cargo.toml
cargo check --manifest-path games/async-coop/xr/Cargo.toml
cargo check --manifest-path games/m3/Cargo.toml
pwsh engine/tools/check-deps.ps1
```

### 8.2. Тесты

```
cargo test --manifest-path engine/Cargo.toml -p fauri-graphics-native -p fauri-scene
cargo test --manifest-path editor/Cargo.toml
cargo test --manifest-path games/async-coop/Cargo.toml      # сейчас 299 тестов
cargo test --manifest-path games/m3/Cargo.toml              # сейчас 50; идёт около 10 минут
```

Тесты `ac-materials` (`native_ports_compile`, `shaders_are_in_the_assets`) при удалении крейта
перенести: проверка «каждый шейдер из ассетов компилируется обоими путями» должна остаться.

### 8.3. Снимки

Редактор умеет работать без человека:

```
cargo run --manifest-path games/async-coop/Cargo.toml -p ac-editor -- --project games/async-coop `
    --open scenes/minivan.bsn --view 1 --background --mute --screenshot 6:<файл.png> --exit-after 8
```

- `--open <путь в ассетах>` — сцена, префаб или материал (материал открывается на шаре);
- `--view <n>` — вид камеры (1–3: места Слепого, Глухого, Немого);
- `--select <путь имён>` — выбрать объект (Inspector); `--source <шейдер>` — показать текст шейдера;
- `--switch "Blind view"` — включить переключатель; `--native` — нативный рендерер (на снимке будет чёрно);
- `--background --mute` — обязательно для запусков без человека (окно вне экрана, без звука).

Полезные материалы для проверки: `materials/blue_button.bsn` (Gradient Surface),
`materials/m_groundfog_halloween.bsn` (Ground Fog); сцена `scenes/minivan.bsn` содержит все четыре.

Перезагрузка на лету: запустить редактор со снимками на 3-й и 10-й секунде, на 6-й секунде
поправить файл, сравнить снимки. Редактор должен быть уже собран, иначе правка случится раньше старта.
Правку настоящего файла откатывать через `git checkout -- <файл>`; для материалов удобнее
временная копия файла.

### 8.4. Шлем

```
pwsh games/async-coop/build-quest.ps1 -Fast            # APK в dist/, без установки
```

Нативный рендерер — основной на Quest, там же проверяется скорость. Правила работы со шлемом —
в разделе 9. После этапов 1 и 3 нужен замер кадра (`games/async-coop/bench-quest.ps1`) и
сравнение с прежним.

## 9. Правила проекта

- С пользователем — по-русски; код, комментарии в коде и сообщения коммитов — по-английски.
- Коммит: одна строка, с заглавной, с точкой, в повелительном наклонении, до 15 слов, без тела
  и подписей; автор `Volcov Oleg <bojikch15@gmail.com>`. Коммитить, только когда попросили.
  Не коммитить `.claude/`, `.eos/`, `dist/`, keystore.
- Одна сборка cargo за раз, `-j 8` (`CARGO_BUILD_JOBS=8`): параллельные сборки вешали машину.
- Не запускать `cargo fmt`: длинные строки держатся вручную, fmt переписывает целые крейты.
- Файл длиннее 150–200 строк кода — делить.
- Комментарии объясняют «почему» и «что это», без истории правок.
- Шлем: не удалять приложение, не менять разрешения и настройки; ставить через `adb install -r`.
  Не собирать APK для установки, пока исправление не проверено на ПК.
- Запуски игры и редактора без человека — только с `--background --mute`.
- Не останавливать чужие процессы: у пользователя могут быть открыты хаб и редактор из `dist/Hub`.
  Запущенный exe нельзя перезаписать, но можно переименовать — так делают `editor/build-hub.ps1` и Rebuild.
- Отчитываться честно: что проверено запуском, что только собрано, что не проверено.

## 10. На чём уже обжигались

- В Git Bash `grep -r -- '<шаблон>' --include=...` уходит в `target/` и висит минутами. Искать
  через `git grep`.
- В PowerShell `$flags = if (...) { @() } else { @('--release') }` даёт строку, а не массив;
  при `@flags` cargo получает её по буквам. Собирать массив через `+=`.
- Формат флага снимка — `--screenshot <секунды>:<файл>` (одним аргументом).
- `check-deps` ловит слова игры в `engine/` и `editor/`, включая комментарии и скрипты.
- Загрузчиков для `.bsn` несколько (сцена и по одному на тип материала); `server.load` выбирает
  по запрошенному типу. `load_untyped` для `.bsn` неоднозначен — не использовать.
- Материал, тип которого редактор не знает, попадает в `UnknownComponents`, шар остаётся пустым,
  в статусе — сообщение. После этапа 5 для материалов игры этого быть не должно.
- `Cargo.lock` у каждого workspace свой: новая зависимость в движке меняет lock-файлы всех, кто
  его использует. Это ожидаемо, коммитить их вместе.
- Релизная сборка игры идёт с `lto = "fat"` и занимает минуты; редакторы собираются с
  `CARGO_PROFILE_RELEASE_LTO=off` (см. `editor/build-hub.ps1`).

## 11. Связанные документы

- `engine/README.md` — раскладка, слои крейтов, нативный рендерер, инструменты.
- `editor/README.md` — хаб, редактор, сборка `dist/Hub`, Rebuild.
- `games/async-coop/README.md` — игра, свои материалы (точность портов), редактор, сборка под Quest.
- `engine/docs/xr-performance.md` — журнал оптимизации рендера на Quest.
- план редактора `editor/docs/blender-editor-plan.md` — план Blender как редактора сцен (этап 1 сделан; дальше — конвертер в `.bsn`).
