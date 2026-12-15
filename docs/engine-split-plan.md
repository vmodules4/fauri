# План разделения проекта на engine и игру m3

Состояние на 25.11.2026, ветка `main`, коммит `cdd7653`. Код не менялся — это план.

## 1. Цель и критерии готовности

Разделить репозиторий на `engine/` (всё, что пригодится следующим проектам) и `games/m3/`
(только match-3). Готово, когда выполняется всё из списка:

1. Ни один крейт `fauri-*` не зависит от крейтов `m3-*` (проверяется скриптом по `cargo metadata`).
2. В `engine/` нет слов и констант игры: `m3`, `M3XR`, `com.m3duel`, `Match 3 Duel`, `Screen::Game`,
   имён таблиц `items` / `rules`, путей к ассетам игры.
3. Engine собирается и проходит свои тесты без папки `games/` (временное переименование папки
   на проверке).
4. Игра ведёт себя как до разделения: тесты зелёные, golden-хэш симуляции тот же, скриншоты меню
   и матча совпадают, демо-пак с `rules.wasm` грузится, на Quest 3 те же 72 FPS и время GPU в
   пределах шума (±0,2 мс от цифр `docs/xr-performance.md`).
5. Тонкая оболочка новой игры — это плагин игры плюс вызов `fauri-shell-desktop` / `fauri-shell-xr`,
   без копирования кода.

## 2. Принятые решения

| Вопрос | Решение |
| --- | --- |
| Репозиторий | Один, папки `engine/` и `games/m3/`. Вынос engine в свой репозиторий — когда появится вторая игра |
| Имена | Префикс `fauri-` (тогда `eng-`, временный), дальше `<область>-<вариант>`: `fauri-graphics-core`, `fauri-graphics-xr` |
| Workspaces | Два, как сейчас: плоский в корне и XR. Оба собирают крейты из `engine/` и `games/m3/` |
| Паки контента | Формат, подпись, кэш, загрузка — в engine сразу. `ContentStore` — вторым этапом (фаза 6) |
| Порядок | Снизу вверх; после каждой фазы собираются Windows и APK, игра остаётся рабочей |
| Lockstep, сессия, cue | Остаются в игре. Обобщать без второй игры — угадывать её требования |

## 3. Целевая структура

```
Cargo.toml                    плоский workspace: engine/crates/*, engine/tools/*, games/m3/**
xr/Cargo.toml                 XR workspace: engine/xr/*, games/m3/app/m3-xr; [patch] bevy_mod_openxr

engine/
  crates/
    fauri-codec                 Reader / Writer для байтовых протоколов (без зависимостей, идёт в wasm)
    fauri-net-lan               UDP-обнаружение + кадрированный TCP
    fauri-content-packs         подписанные паки: манифест, кэш, TCP / HTTP
    fauri-module-host           wasm-модуль «байты -> байты»: JIT, интерпретатор, топливо, лимит памяти
    fauri-input-core            Pointer / Interactable / Interaction3d
    fauri-input-desktop         мышь и тач
    fauri-ui-core               3D-кнопки, текст-геометрия, контур наведения
    fauri-scene                 сцены, префабы и материалы .bsn
    fauri-app-screens           переключение экранов с удержанием до готовности
    fauri-assets-core           наборы ассетов по экранам, Content (таблицы + файлы пака)
    fauri-graphics-core         материалы, Part / spawn_model, свет и небо, клипы анимации, RoomView
    fauri-graphics-fx           эффекты из таблицы: всплески, свечения, полёты, ленты
    fauri-content-store         (фаза 6) выбор, загрузка и активация пака в приложении
    fauri-shell-desktop         окно, выбор backend, камера, автоматизация, замер кадров
  xr/
    fauri-input-xr              контроллеры, руки, poke, один источник на руку
    fauri-graphics-xr           нативный Vulkan-рендер: multiview, MSAA в тайлах, passthrough, SpaceWarp
    fauri-graphics-xr-hands     модель руки, луч, курсор и их шейдеры
    fauri-shell-xr              OpenXR-сессия, eye-level, флаги отладки, crash, выход, профиль, bench
  vendor/bevy_mod_openxr      патченная копия 0.6.0
  tools/
    asset-import              Unity FBX -> glb, небо, рука; список файлов — из файла игры
    pack                      ключи, сборка, проверка, раздача паков
    quest/                    build-quest.ps1, bench-quest.ps1/.py, шаблон манифеста, libopenxr_loader.so
  docs/                       xr-performance.md, описание рендера
  README.md

games/m3/
  crates/
    m3-sim  m3-duel  m3-bot  m3-stage  m3-rules  m3-rules-wasm     правила, без Bevy
    m3-proto                  ходы, снимок, cue (кодек берёт из fauri-codec)
    m3-rules-host             типизированный Rules поверх fauri-module-host
    m3-screens                enum Screen, STAGE, камера для монитора
    m3-assets                 таблица фишек, доска, HUD, UI-префабы, встроенные .ron
    m3-session  m3-view  m3-flow  m3-game
  app/
    m3-desktop                бинарник m3.exe + плагин для редактора Jackdaw
    m3-xr                     libm3_xr.so
  tools/prefab-export  tools/bench
  assets/  content/  android/ (манифест, ключ)  import.ron  build-quest.ps1  jackdaw.toml
  docs/  README.md
```

### Слои зависимостей engine

```
0  fauri-codec  fauri-net-lan  fauri-content-packs  fauri-module-host        без Bevy
1  fauri-input-core  fauri-app-screens  fauri-scene
2  fauri-input-desktop  fauri-ui-core  fauri-assets-core
3  fauri-graphics-core  ->  fauri-graphics-fx
4  fauri-content-store  fauri-shell-desktop
XR fauri-input-xr  fauri-graphics-xr  ->  fauri-graphics-xr-hands  ->  fauri-shell-xr
```

Крейт зависит только от слоёв ниже. Игра зависит от любого слоя, engine от игры — никогда.

## 4. Куда уходит каждый крейт

| Сейчас | Куда | Что делается |
| --- | --- | --- |
| `m3-interact` | `fauri-input-core` | перенос, переименование |
| `m3-input-desktop` | `fauri-input-desktop` | перенос |
| `m3-ui3d` | `fauri-ui-core` | перенос; шейдер контура встраивается в крейт (связь 7) |
| `m3-scene` | `fauri-scene` | перенос |
| `m3-content` | `fauri-content-packs` | перенос; `DEFAULT_CONTENT_PORT` уходит в игру |
| `m3-net` | `fauri-net-lan` | перенос; magic, порты, версия — параметры (связь 6) |
| `m3-fx` | `fauri-graphics-fx` | перенос; развязка от `ItemAssets` и `Screen` (связи 1, 2) |
| `m3-screens` | `fauri-app-screens` + `m3-screens` | механизм — в engine, `Screen` / `STAGE` / камера — в игре |
| `m3-assets` | `fauri-assets-core` + `fauri-graphics-core` + `m3-assets` | см. раздел 5, связи 1, 3, 4 |
| `m3-view` | `fauri-graphics-core` + `m3-view` | `anim/track`, `anim/clip`, `environment` — в engine; `board/*`, `idle_pose` — в игре |
| `m3-proto` | `fauri-codec` + `m3-proto` | `codec.rs` — в engine, остальное в игре |
| `m3-rules-host` | `fauri-module-host` + `m3-rules-host` | `sandbox`, `interpreter`, `backend`, `Error` — в engine; `Rules` — в игре |
| `m3-sim`, `m3-duel`, `m3-bot`, `m3-stage`, `m3-rules`, `m3-rules-wasm`, `m3-session`, `m3-flow`, `m3-game` | `games/m3/crates/` | только перенос и правка путей |
| `app/m3-desktop` | `fauri-shell-desktop` + `games/m3/app/m3-desktop` | `perf`, `automation`, окно, backend, общие флаги — в engine |
| `xr/m3-input-xr` | `fauri-input-xr` | перенос |
| `xr/m3-xr-render` | `fauri-graphics-xr` | перенос; порты шейдеров рук и контура уходят к владельцам |
| `xr/m3-xr-visuals` | `fauri-graphics-xr-hands` | перенос; ассеты встраиваются; сам регистрирует материалы в рендере |
| `xr/m3-xr` | `fauri-shell-xr` + `games/m3/app/m3-xr` | см. связь 5 |
| `xr/vendor` | `engine/vendor` | перенос, правка `[patch]` |
| `tools/asset-import` | `engine/tools/asset-import` + `games/m3/import.ron` | списки `MODELS` / `COPIES` / `SKYBOX` — в файл игры |
| `tools/pack` | `engine/tools/pack` | перенос |
| `tools/prefab-export`, `tools/bench` | `games/m3/tools/` | перенос |
| `xr/build-quest.ps1`, `bench-quest.*` | `engine/tools/quest/` | параметры вместо констант (связь 8) |

## 5. Восемь связей и как они рвутся

### 5.1. `Screen` зашит в наборы ассетов, эффекты и замер кадров

Сейчас: `AssetSet::SCREENS: &[Screen]`, `OnEnter(Screen::Menu)` / `OnEnter(Screen::Game)` в
`sets.rs`, `run_if(in_state(Screen::Game))` в `m3-fx`, `Screen` в `perf.rs`.

Станет:
* `fauri-app-screens`: `ScreenSwitch<S>`, `ScreensPlugin<S>`, `ScreenSystems` — обобщены по
  `S: States + Copy`. Логика `commit` не меняется.
* `fauri-assets-core`: экраны набора — аргумент регистрации, а не константа трейта:
  `app.add_asset_set::<FxAssets, Screen>(&[Screen::Game])`. Так игра назначает экраны и наборам
  engine. Освобождение — одна система на смену состояния `S` вместо двух `OnEnter`.
* `fauri-graphics-fx`: системы работают, пока существует ресурс `FxAssets`
  (`resource_exists`), состояние им не нужно.
* `fauri-shell-desktop`: `PerfPlugin<S>`.
* Игра: `m3-screens` оставляет `enum Screen`, `STAGE`, `desktop_camera_transform`,
  `DESKTOP_FOV_DEGREES` и псевдоним `type ScreenSwitch = fauri_app_screens::ScreenSwitch<Screen>`,
  чтобы остальной код игры не менялся.

### 5.2. Эффекты берут модель и цвет из `ItemAssets`

Сейчас `m3-fx` берёт у `ItemAssets` три вещи по номеру фишки: `tint`, материал осколков `shard`,
части модели `parts` (`spawn/mod.rs`, `Looks`).

Станет: в `fauri-graphics-fx` ресурс `FxLooks` — таблица «номер -> { tint, shard, parts }».
Заполняет игра (в `m3-assets`, при загрузке и перезагрузке `ItemAssets`). `spawn()` принимает
`&FxLooks`. `Part` и `spawn_model` переезжают в `fauri-graphics-core`.

### 5.3. `Content::builtin` вшивает таблицы m3

Сейчас: `include_str!` шести `.ron` в `content.rs`, константы `BUILTIN_CONTENT_VERSION`,
`CONTENT_LEVEL`, метод `rules_wasm()`.

Станет: `fauri-assets-core::Content::builtin(tables, version)`; `rules_wasm()` заменяется общим
`file("rules.wasm")`. Список таблиц, версия и уровень контента — в `m3-assets`
(`m3_assets::builtin_content()`), ею пользуются `m3-session` и `m3-game`.

### 5.4. Константы доски в ассетах

`CELL`, `BOARD_SCALE` остаются в `m3-assets`. `CELL` продублирован в `m3-proto` — оставляю один
источник (`m3-proto`, он нужен и wasm-модулю), `m3-assets` реэкспортирует.

### 5.5. XR-оболочка знает игру

Сейчас `xr/m3-xr/src/lib.rs` собирает `GameOptions`, знает `STAGE`, `RoomView`, `BoardAssets`,
`QuickStart`, имя приложения, свойство `debug.m3.flags`, папку `M3Duel`.

Станет:
* `fauri-shell-xr::XrShell` — конфигурация: имя приложения, имя свойства и переменной для флагов,
  папка данных, позиция глаз игрока, разрешение на глаз, уровень фовеации. `XrShell::run(|app,
  flags| …)` поднимает сессию, рендер, ввод, руки, выход, отладку и отдаёт игре `App` и `Flags`.
* В engine уходят целиком: `debug.rs`, `crash.rs`, `exit.rs`, `profile.rs`, `bench.rs`, `room.rs`,
  регистрация материалов рук и контура.
* `RoomView` (переключатель passthrough) переезжает из `m3-flow` в `fauri-graphics-core`: меню игры
  его переключает, оболочка читает.
* В `games/m3/app/m3-xr` остаётся: разбор игровых флагов (`bot`, `host`, `join`, `autoplay`,
  `seed`, `content`, `interp`) в `GameOptions`, `GamePlugin`, система `board_lit_per_vertex`.
  Около 60 строк.

То же для монитора: `fauri-shell-desktop::DesktopShell { title, size, camera, fov }` и разбор общих
флагов (`--perf`, `--screenshot`, `--exit-after`, `--tap`, `--drag`, размер окна); нераспознанные
флаги возвращаются игре. `DesktopGamePlugin` и связка с Jackdaw остаются в `m3-desktop`.

### 5.6. Сетевые константы

`MAGIC = b"M3XR"`, `DISCOVERY_PORT`, `PROTOCOL_VERSION`, `DEFAULT_GAME_PORT` в `m3-net`.

Станет: `fauri_net_lan::Discovery { magic, port, protocol }` — аргумент `Beacon` и `Scanner`.
Значения m3 лежат в `m3-session`. Формат пакетов не меняется, старые сборки видят новые.

### 5.7. Ассеты и шейдеры engine лежат в папке игры

Сейчас крейты, уходящие в engine, грузят из `assets/` игры: `shaders/hover_outline.wgsl`,
`shaders/hand_*.wgsl`, `shaders/ray_cursor.wgsl`, `models/hands/*.hand` (2 × 418 КБ),
`textures/hand_glow_mask.png`, `textures/reticle_dot.png`. Порты тех же шейдеров для нативного
рендера лежат в `m3-xr-render/src/shaders/`.

Станет:
* Каждый крейт несёт свои файлы в себе и встраивает их (`embedded_asset!`, путь `embedded://`).
  Работает одинаково из папки, из APK и в редакторе; сборочный скрипт про них не знает.
* Обе версии шейдера лежат рядом, в крейте-владельце материала: `fauri-ui-core` — контур,
  `fauri-graphics-xr-hands` — рука, луч, курсор. В `fauri-graphics-xr` остаются только свои:
  `standard`, `sky`, `motion`, `custom_prelude`, `custom_skin`.
* `fauri-graphics-xr-hands` сам регистрирует свои материалы в нативном рендере. Контур из
  `fauri-ui-core` (плоский workspace, про рендер не знает) регистрирует `fauri-shell-xr`.

### 5.8. Сборка APK знает игру

`build-quest.ps1`: `-p m3-xr`, `libm3_xr.so`, `com.m3duel.quest`, `$root\assets`,
`M3Duel-quest.apk`. То же в `bench-quest.ps1`.

Станет: `engine/tools/quest/build-quest.ps1 -Package -Crate -Manifest -Assets -Out`
(+ `-Install`, `-Debug`). `games/m3/build-quest.ps1` — обёртка из пяти строк с значениями m3.
`AndroidManifest.xml` и `debug.keystore` остаются у игры; в engine кладётся шаблон манифеста с
комментариями, что менять.

### Дополнительно: модуль правил

* `fauri-module-host` получает общий `Module::call(op, bytes) -> (bytes, fuel)` с двумя видами
  начинки: встроенная функция и wasm. Лимиты (`CALL_FUEL`, память) — параметры.
* Имена экспортов `m3_alloc` / `m3_call` — параметр (префикс), значение m3 остаётся `m3`.
  Уже собранные `rules.wasm` продолжают работать, ABI не меняется.
* `m3-rules-host` сохраняет публичный API (`Rules`, `Runtime`, `Program`, `fingerprint`) —
  `m3-session` и `tools/bench` не трогаются.

## 6. Фазы

Работа идёт в ветке `engine-split`, один коммит на шаг, перенос файлов через `git mv` (история
сохраняется). После каждой фазы — проверка из раздела 7.

### Фаза 0. Подготовка

1. Снять эталон: `cargo test` (число тестов), скриншоты меню и матча
   (`m3 --bot --autoplay --seed 1 --screenshot …`), `bench-quest.ps1` (GPU, CPU), размер APK и exe.
2. Проверить на пустых крейтах, что XR workspace в `xr/` принимает участников вне своей папки
   (`members = ["../engine/xr/…"]` плюс `package.workspace` в участнике). Если cargo откажет —
   запасной вариант: у `engine/xr/` свой workspace, у `games/m3/app/m3-xr` свой, `[patch]` и
   профили повторяются в workspace игры.
3. Проверить, что Jackdaw открывает проект с `jackdaw.toml` и `assets/` внутри `games/m3/`. Если
   нет — `jackdaw.toml` остаётся в корне и указывает путь к ассетам.
4. Скрипт `engine/tools/check-deps.ps1`: падает, если `fauri-*` зависит от `m3-*` или в `engine/`
   встречаются слова игры.

**Итог фазы 0** (цифры — в `docs/engine-split-baseline.md`):

* Раскладка workspace из раздела 3 работает как задумано: участники XR workspace вне `xr/`
  получают `workspace = "<путь к xr>"` в `[package]`; запасной вариант не нужен.
* `jackdaw.toml` остаётся в корне: редактор требует `Cargo.toml` рядом с ним. К ассетам игры
  ведёт `assets_dir = "games/m3/assets"`. Запуск редактора с этой настройкой руками не проверен.
* Скриншоты снимаются по времени и побайтно не повторяются — сравниваются глазами.
* Тест детерминизма лежит в `m3-sim/src/tests/determinism.rs`; папки `tests/` есть только у
  `m3-content`, `m3-interact`, `m3-rules-host`.

### Фаза 1. Раскладка по папкам без изменения кода

1. Создать `engine/` и `games/m3/`, перенести все крейты по таблице раздела 4 под старыми именами.
2. Перенести `assets/`, `content/`, `jackdaw.toml`, `xr/android/` в `games/m3/`; `xr/vendor` в
   `engine/vendor`.
3. Поправить пути: оба `Cargo.toml` workspace, `[patch]`, все `include_str!` / `include_bytes!` /
   `CARGO_MANIFEST_DIR` (11 мест: `m3-assets/content.rs`, `m3-flow/content/mod.rs`,
   `m3-fx/tests`, `m3-game` (шрифт), `m3-rules/tests`, `m3-rules-host/tests/lan_content.rs`,
   `m3-desktop/main.rs`, `m3-xr/lib.rs`, `tools/bench`, `tools/prefab-export`),
   `build-quest.ps1`, `bench-quest.ps1`, `content/build-pack.ps1`, `.gitignore`.
4. Результат: тот же код, новая раскладка, всё собирается.

### Фаза 2. Чистые крейты: переименование

Переименовать и перевести в `fauri-*` девять крейтов без игровых зависимостей: `m3-interact`,
`m3-input-desktop`, `m3-ui3d`, `m3-scene`, `m3-content`, `m3-input-xr`, `m3-xr-render`,
`m3-xr-visuals`, `tools/pack`. По одному крейту на коммит: имя пакета, `use m3_x` -> `use fauri_x`
во всех зависимых, запись в `workspace.dependencies`.

### Фаза 3. Нижний слой: кодек, сеть, модуль, экраны

1. `fauri-codec` из `m3-proto/codec.rs`; `m3-proto` реэкспортирует `Reader` / `Writer` / `Malformed`.
2. `fauri-net-lan` из `m3-net` с `Discovery` (связь 6).
3. `fauri-module-host` из `m3-rules-host` (доп. раздел).
4. `fauri-app-screens` из `m3-screens` (связь 1, первая часть).

### Фаза 4. Ассеты, графика, эффекты

1. `fauri-assets-core`: `sets.rs`, `loader.rs`, `content.rs`, `register_pack_source` (связи 1, 3).
2. `fauri-graphics-core`: `material.rs`, `model.rs` (`Part`, `Shadow`, `Spin`, `spawn_model`),
   небо, `environment` как `EnvironmentPlugin { ambient, lights, sky, clear_color, hide_sky }` со
   значениями m3 в `m3-view`; `anim/track.rs` и `anim/clip.rs` (поля `land` / `land_soft` уходят
   в доску игры); `RoomView`.
3. `fauri-graphics-fx`: `FxLooks`, запуск по наличию ресурса (связи 1, 2). Тесты, читающие таблицу
   эффектов m3, переезжают в игру; в engine остаётся маленькая своя таблица.
4. `m3-assets` сжимается до: `items`, `table`, `board`, `hud`, `ui`, встроенный контент, `CELL`.

### Фаза 5. Оболочки и собственные ассеты engine

1. Встроить шейдеры, модели рук и текстуры в крейты-владельцы; перенести порты шейдеров и
   регистрацию материалов (связь 7). Убрать эти файлы из `games/m3/assets`.
2. `fauri-shell-xr` (связь 5). `lib.rs` оболочки сейчас 227 строк — при переносе делится на
   `session.rs` (расширения, сессия, разрешение), `render.rs` (настройки рендера из флагов),
   `lib.rs` (`XrShell`).
3. `fauri-shell-desktop` (связь 5).
4. `games/m3/app/m3-desktop` и `m3-xr` сводятся к разбору игровых флагов и `GamePlugin`.

### Фаза 6. Инструменты, паки, документы

1. `engine/tools/quest/` с параметрами, обёртка игры (связь 8).
2. `engine/tools/asset-import` читает `games/m3/import.ron`.
3. `fauri-content-store` из `m3-flow/content/`: кэш, фоновая загрузка, раздача по LAN, активация,
   отставка сломанного пака. Ключ, уровень контента, порт — параметры. В `m3-flow` остаются экран
   загрузки и передача `rules.wasm` в `RulesModule`.
4. Документы: `engine/README.md` (слои, как подключить игру), `games/m3/README.md` (правила,
   запуск, флаги), `docs/xr-performance.md` -> `engine/docs/`.
5. Финальная проверка критериев раздела 1, включая сборку engine без папки `games/`.

## 7. Проверка после каждой фазы

| Что | Как | С какой фазы |
| --- | --- | --- |
| Тесты | `cargo test` в корне: число тестов не меньше эталона | 1 |
| Детерминизм | golden-хэш в `m3-sim/tests/determinism.rs` не менялся | 1 |
| Windows | `cargo build --release -p m3-desktop`, скриптовый матч со скриншотами, сравнение с эталоном | 1 |
| XR-сборка | `cargo check` XR workspace под `aarch64-linux-android` | 1 |
| APK | сборка и запуск на шлеме: меню, матч с ботом, руки и контроллер, passthrough | 1, 2, 5, 6 |
| Производительность | `bench-quest.ps1`: GPU и CPU против `docs/xr-performance.md` | 2, 5 |
| Паки | тесты `lan_content`, сборка демо-пака `build-pack.ps1`, загрузка в игре | 3, 4, 6 |
| Редактор | Jackdaw открывает `menu.bsn`, Play запускает игру | 1, 5 |
| Граница | `check-deps.ps1` | 2 и далее |

Проверки на шлеме требуют, чтобы он был подключён и надет (или `guardian_pause`); без шлема фаза
считается проверенной только по сборке, и это отмечается в коммите.

## 8. Риски

| Риск | Чем грозит | Что делаем |
| --- | --- | --- |
| XR workspace не принимает участников вне своей папки | другая раскладка манифестов | проверка в фазе 0, запасной вариант описан там же |
| Jackdaw ждёт `assets/` в корне проекта | редактор не открывает сцены | проверка в фазе 0 |
| Обобщение `ScreenSwitch<S>` меняет порядок систем | экран входит до загрузки ассетов | тест на удержание переключения в `fauri-assets-core`; замер `--perf` до и после |
| Встроенные ассеты рук (0,8 МБ) раздувают `.so` | +0,8 МБ к библиотеке, −0,8 МБ из assets | размер APK сверяется с эталоном |
| `embedded://` шейдеры и горячая перезагрузка | правка шейдера требует пересборки | принято; для отладки — фича `file_watcher` Bevy |
| Смена путей ломает уже установленные паки | игрок теряет скачанный контент | пути внутри пака не меняются; тест `lan_content` со старым демо-паком |
| Параллельные сессии правят тот же репозиторий | конфликты при `git mv` | фаза 1 выполняется, когда остальные сессии простаивают; после неё все работают от новой раскладки |
| Переименование 20 крейтов | долгая пересборка, опечатки в `use` | по одному крейту на коммит, `cargo check` после каждого |

## 9. Что сознательно не входит

* Обобщение lockstep и сессии (`m3-session`), языка cue (`m3-proto`), виджетов меню
  (`m3-flow/widgets`). Кандидаты в engine, когда появится вторая игра и станет видно, что у них
  общего.
* Новые возможности engine (физика, звук-микшер, сохранения, локализация).
* Отдельный репозиторий и публикация крейтов.
* Смена версии Bevy (остаётся 0.19.1, пока `bevy_mod_openxr` не выйдет под 0.20).

## 10. Объём

| Фаза | Объём | Главная сложность |
| --- | --- | --- |
| 0 | малый | две проверки инструментов |
| 1 | средний | пути в манифестах и скриптах |
| 2 | средний | механическое переименование |
| 3 | средний | `fauri-module-host`, обобщение экранов |
| 4 | большой | разрез `m3-assets`, развязка эффектов |
| 5 | большой | две оболочки, перенос шейдеров, проверка на шлеме |
| 6 | средний | `ContentStore`, скрипты |

После фаз 1–2 в engine уже лежат девять крейтов (ввод, UI, сцены, паки, XR-рендер, руки) — ими
можно пользоваться в новом проекте, не дожидаясь остального.
