# engine — общий код игр на Bevy 0.19 (монитор и Meta Quest)

Всё, что не зависит от конкретной игры: ввод (мышь, тач, контроллеры, руки), 3D-интерфейс,
сцены из редактора Jackdaw, наборы ассетов по экранам, материалы и эффекты, подписанные
контент-пакеты и их жизнь в приложении, песочница для wasm-модулей, LAN-транспорт, оболочки
приложения для плоского экрана и для OpenXR, нативный Vulkan-рендер для всех платформ, инструменты
сборки.
Первая игра на нём — match-3 дуэль в [`games/m3`](../games/m3/README.md); вторая переносится
из Unity в соседнюю папку `games/`.

Префикс `eng-` временный (меняется одной заменой). Bevy закреплён на 0.19.1: `bevy_mod_openxr`
0.6 вышел только под него.

## Раскладка и два workspace

```
engine/
  crates/       крейты без OpenXR (собираются корневым workspace, Cargo.toml в корне репозитория),
                в том числе нативный рендер eng-graphics-native
  xr/           крейты OpenXR (собираются XR workspace, xr/Cargo.toml)
  vendor/       bevy_mod_openxr 0.6.0 с локальными доработками ([patch.crates-io] в xr/Cargo.toml)
  tools/        pack, asset-import, render-bench, quest/ (сборка APK и замеры), eos-probe-android,
                check-deps.ps1
  docs/         xr-performance.md — журнал оптимизации рендера на Quest
```

Workspace два, и оба собирают крейты и engine, и игры:

* **корневой** (`Cargo.toml`): `engine/crates/*`, `engine/tools/{pack,asset-import,render-bench}` и
  крейты игры;
  десктоп-сборка, тесты, инструменты;
* **XR и Android** (`xr/Cargo.toml`): `engine/xr/*`, проба EOS для Android
  (`engine/tools/eos-probe-android`), XR-приложение игры и её Android-приложение без XR. Отдельно, потому что OpenXR,
  Android-тулчейн, `[patch]` на `bevy_mod_openxr` и другой набор фич Bevy (`android-native-activity`,
  `tonemapping_luts`, `ktx2`…) не должны влиять на десктоп-сборку и её `Cargo.lock`. Участники вне
  `xr/` указывают `workspace = "<путь к xr>"` в `[package]`. Крейты из `engine/crates`, которые
  нужны XR (`eng-input-core`, `eng-ui-core`, `eng-graphics-core`…), XR workspace берёт как
  path-зависимости.

Новый крейт: `version.workspace = true`, `edition.workspace = true`, запись в `members` и в
`[workspace.dependencies]` нужного workspace (или обоих).

## Крейты по слоям

Крейт зависит только от слоёв ниже. Игра может зависеть от любого слоя, engine от игры — никогда.

| Слой | Крейт | Что делает |
|---|---|---|
| 0, без Bevy | `eng-codec` | `Reader` / `Writer` для байтовых протоколов: little-endian, без паники на мусоре, собирается в wasm32 |
| | `eng-net-link` | соединение с соперником для игры: `Link` (надёжные упорядоченные кадры + `Closed`), `BoxLink`, очередь для транспортов, которыми управляет чужой поток |
| | `eng-net-lan` | UDP-обнаружение хостов (`Discovery { magic, port, protocol }` задаёт игра) + кадрированный TCP-канал; реализует `Link` |
| | `eng-net-room` | комната на N игроков поверх `Link` (звезда): хост — слот 0, принимает `BoxLink` любого транспорта, проверяет тег и версию протокола игры (иначе отказ с причиной), раздаёт слоты, вход/выход; сообщения — непрозрачные байты: одному, всем, всем кроме одного; хост шлёт и себе через тот же API (`Room`) |
| | `eng-content-packs` | подписанные контент-пакеты: манифест, ed25519, проверка, кэш, скачивание и раздача по TCP и HTTP(S) |
| | `eng-module-host` | модуль «байты → байты»: встроенная функция или wasm в песочнице (wasmtime JIT / wasmi), топливо на вызов, лимит памяти |
| 1 | `eng-input-core` | указатели (мышь, тач, луч контроллера, щипок, палец) против 3D-интерактивов; сообщения `Interaction3d` |
| | `eng-app-screens` | переключение экранов любого `States` (`ScreenSwitch<S>`) с удержанием, пока следующий не готов |
| | `eng-scene` | сцены, префабы (`IsA`) и материалы Jackdaw (`.bsn`) через asset server, без рантайма редактора; материалы игры из файлов (`add_scene_material`); данные импортированных сцен (коллайдеры, свет сцены, камеры, клипы; фича `clips` — проигрывание glTF-клипов) |
| | `eng-graphics-native` | нативный Vulkan-рендер для всех платформ: `StandardMaterial` и материалы со своими шейдерами (регистрируются один раз, `add_native_material`), retained-отрисовка с instancing и отсечением, MSAA в тайлах; цель «окно» для монитора и телефона (`NativeWindowPlugin`) |
| 2 | `eng-input-desktop` | мышь и тач как указатели (Windows, Steam flat, Android, iOS); режим «сидя» — взгляд мышью, указатель из центра экрана, фокус правой кнопкой |
| | `eng-ui-core` | 3D-кнопки, текст-геометрия, контур наведения (шейдер встроен, порт для нативного рендера регистрирует сам) |
| | `eng-assets-core` | наборы ассетов по экранам (грузятся до входа, освобождаются после выхода) и активный `Content`: таблицы и файлы пакета |
| 3 | `eng-graphics-core` | PBR-материалы в духе Unity, многочастные модели (`Part`, `spawn_model`), свет и небо из настроек игры, клипы анимации из таблицы, `RoomView`, mip-уровни загруженных PNG (`MipmapPlugin`) |
| | `eng-graphics-fx` | эффекты из таблицы: всплески частиц, свечения, полёты, ленты; внешность берёт из `FxLooks` |
| 4 | `eng-content-store` | контент-пакеты в приложении: выбор пакета на старте, чистка кэша, фоновая загрузка с прогрессом, раздача по LAN, активация, отставка сломанного |
| | `eng-shell-desktop` | оболочка для плоского экрана (монитор, Android-телефон и эмулятор): окно, выбор backend или нативного рендера (`--native`: есть ли Vulkan, кэш пайплайнов, глубина), камера с мышью/тачем, скриптовые нажатия и скриншоты, замеры кадра и аллокаций |
| онлайн | `eng-online` | онлайн без имени поставщика: `Matchmaker` находит соперника и отдаёт `BoxLink` к нему; ресурс `Online` вставляет приложение |
| | `eng-online-eos` | Epic Online Services: свой срез C SDK, загружаемый во время работы; вход по Device ID, поиск соперника через лобби, матч по P2P (с реле); Java-инициализация на Android; проба SDK (README крейта) |
| XR | `eng-input-xr` | контроллеры, руки (щипок, poke), один активный источник на руку |
| | `eng-graphics-xr` | XR-цель нативного рендера: оба глаза multiview прямо в swapchain OpenXR, позы глаз, foveation, небо слоем компоновщика, passthrough, SpaceWarp |
| | `eng-graphics-xr-hands` | модель руки, луч, курсор и их шейдеры (обе версии, встроены); порты для нативного рендера регистрирует сам |
| | `eng-shell-xr` | OpenXR-сессия, eye-level, рендер по флагам отладки, ввод и руки, passthrough, запись паники, выход, профиль, bench |

Инструменты: `engine/tools/pack` (пакет `eng-pack`), `engine/tools/asset-import`
(`eng-asset-import`), `engine/tools/quest/` (скрипты PowerShell).

## Граница engine ↔ игра

```
pwsh engine/tools/check-deps.ps1
```

Падает (код 1), если (а) пакет `eng-*` зависит от крейта игры (любой вид зависимости, оба
workspace, по `cargo metadata`), или (б) файл в `engine/` (кроме `engine/vendor`, `target` и самого
скрипта) содержит слово игры: имена её крейтов, magic LAN-протокола, Android-пакет, название,
имена её экранов. Единственное исключение — заголовок манифеста пакета, замороженный формат.
Запускать после каждой правки engine.

Всё, что знает игру, приходит параметрами: имя приложения и свойство флагов (`XrShell`), magic и
порты (`Discovery`, `StoreConfig`), префикс экспортов wasm (`eng-module-host`), экраны наборов
ассетов (`add_asset_set::<T, S>(&[…])`), значения света и неба (`EnvironmentPlugin`), внешность
эффектов (`FxLooks`), ключ и встроенный контент (`StoreConfig`), список импорта (`import.ron`),
пакет и пути APK (`build-quest.ps1`).

## Как подключить новую игру

Игра — это свой `States` экранов, плагин игры и тонкие бинарники, которые зовут оболочку.
Ниже — то, что делают приложения m3 (`games/m3/app/`, монитор и XR), без игровых подробностей.

### Монитор

```rust
use bevy::prelude::*;
use eng_shell_desktop::{CountingAllocator, DesktopShell, ShellArgs};

#[derive(States, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
enum Screen { #[default] Menu, Play }

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator; // аллокации на кадр для --perf

fn main() -> AppExit {
    eng_shell_desktop::mark_start();
    // Флаги оболочки забирает она сама, остальное — игре.
    let (shell_args, game_args) = ShellArgs::parse(std::env::args().skip(1));
    let options = parse_my_flags(game_args);
    DesktopShell {
        title: "My Game".into(),
        size: (1280, 720),
        camera: Transform::from_xyz(0.0, 1.6, 2.0).looking_at(Vec3::new(0.0, 1.2, 0.0), Vec3::Y),
        fov_degrees: 45.0,
        dev_assets: concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"),
        no_vsync_env: "MY_GAME_NO_VSYNC",
    }
    .run::<Screen>(
        shell_args,
        |app| { /* до плагинов движка: источники ассетов, например eng_assets_core::register_pack_source */ },
        |app| { app.add_plugins(MyGamePlugin { options }); },
    )
}
```

### Meta Quest / PC VR

```rust
use bevy::prelude::*;
use eng_shell_xr::{Flags, XrShell};

#[bevy_main]
fn main() { run(); }

pub fn run() -> AppExit {
    XrShell {
        app_name: "My Game",
        flags_property: "debug.mygame.flags",  // adb shell setprop debug.mygame.flags bot,msaa=2
        flags_env: "MY_GAME_FLAGS",            // то же на PC VR
        dev_assets: concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"),
        eyes: Vec3::new(0.0, 1.32, 0.55),      // где глаза игрока относительно сцены (eye level)
        action_set: "mygame_pointers",
        eye_resolution: UVec2::new(1680, 1760), // рекомендованное разрешение глаза Quest 3
        foveation_level: 0,
    }
    .run(
        |app, flags| { /* до плагинов движка: источники ассетов */ },
        |app, flags| { app.add_plugins(MyGamePlugin { options: my_options(flags) }); },
    )
}
```

Крейт приложения — `crate-type = ["cdylib", "rlib"]`, участник `xr/Cargo.toml`. APK собирает
`engine/tools/quest/build-quest.ps1` (см. ниже), манифест — из `AndroidManifest.template.xml`.
Папку данных приложения даёт `eng_shell_xr::data_dir("<имя>")`.

### Контент-пакеты в игре

```rust
let config = eng_content_store::StoreConfig {
    public_key: include_str!("../content/pack.pub").to_owned(), // ключ издателя (pack keygen)
    level: 1,                                // уровень клиента: пакеты с requires выше отклоняются
    builtin: my_builtin_content,             // fn() -> Content: таблицы, вшитые в сборку, и их версия
    keep_in_memory: &["rules.wasm"],         // файлы пакета, читаемые сразу (Content::file)
    fetch_timeout: Duration::from_secs(8),
    keep_packs: 2,                           // сколько скачанных пакетов хранить кроме активного
    lan_port: 47332,                         // сервер пакета у LAN-хоста
};
let (store, content) = ContentStore::open(config, cache_dir);
app.insert_resource(store).insert_resource(content);
```

Дальше игра сама решает, когда звать `fetch_from(source)` / `fetch_from_host(addr)` (результат —
`poll()` раз в кадр, ход загрузки — `progress()`), `activate(pack)` (возвращает `Content` для
ресурса; замена ресурса перечитывает всё, что из него построено), `serve()` (пока хостит),
`use_builtin()`, `report_broken(dir, reason, &content)` + `must_leave()` / `leave_broken()`
(сломанный пакет откладывается навсегда, на встроенный контент — когда это безопасно).
Что показывать игроку во время загрузки — тоже решает игра.

## Ввод

* Ни один игровой крейт не знает про мышь, тач и XR. Любое устройство — backend, который
  обновляет сущности `Pointer` (`eng-input-core`); игра читает только `Interaction3d` и
  `ButtonActivated` (`eng-ui-core`). Новая платформа — новый backend указателей + тонкая оболочка.
* `eng-input-desktop`: мышь и тач, указатель от камеры (`PointerCamera`).
* Режим «сидя» на мониторе (`eng_input_desktop::seated`, плагин `SeatedLookPlugin`) — для игр,
  где игрок сидит на месте и осматривается:
  * камера с компонентом `SeatedLook { seat, limits, degrees_per_pixel, fov_degrees,
    zoom_fov_degrees, focus, angles, focus_angles, hold, focused }` стоит в `seat` (глаза и
    «вперёд» — её −Z) и поворачивается мышью: `LookAngles { yaw, pitch }` в градусах вокруг
    этого «вперёд» (рысканье + вправо, тангаж + вверх, без крена), ограничения `LookLimits`
    (`SEATED` — ±120°/±60°), по умолчанию 0,16°/пиксель и FOV 70;
  * пока зажата правая кнопка (или `hold` — для скриптов), камера переходит в `focus:
    Some(FocusPose { pose, fov_degrees, limits })` и смотрит вокруг неё (`LookLimits::FOCUS` —
    ±40°/±35°; углы фокуса каждый раз начинаются с нуля), отпустил — вернулась на место с
    прежним взглядом; без позы фокуса удержание только сужает FOV до `zoom_fov_degrees`
    (`Some(35)`; `None` — ничего не делает). `focused` система пишет сама;
  * `look_at(point)` / `focus_look_at(point)` — повернуть взгляд к точке мира (в пределах),
    `view()` — поза и FOV при текущих углах;
  * курсор захвачен и скрыт, указатель мыши (`Pointer` из `eng-input-core`) — луч через центр
    экрана, левая кнопка — нажатие; игра по-прежнему читает только `Interaction3d`, а в шлеме
    те же интерактивы нажимают его собственные указатели без правок;
  * ресурс `SeatedInput { active, released, mouse }`: `active = false` — режим выключен
    игрой (свободный курсор, например над панелью итога), Esc переключает `released`
    (отпустить/захватить курсор; паузы нет), `mouse = false` — без настоящей мыши и захвата
    курсора (скриптовые прогоны нескольких окон на одном рабочем столе); `engaged()` — режим
    сейчас работает. Геймпад не поддержан.
* `eng-input-xr`: контроллер — луч + курок; рука — луч + щипок (pinch) издалека и нажатие
  кончиком указательного пальца вблизи. У каждой руки один активный источник: контроллер, пока
  рантайм считает его активным, иначе отслеживаемая рука. XR-ввод ничего не рисует: он публикует
  `XrHands` и помечает указатели `XrPointer`, а `eng-graphics-xr-hands` рисует по ним руку, луч и
  курсор.
* Прямое управление (Poke, по образцу `PokeInteractor` / `PokeInteractableVisual` /
  `HandPokeLimiterVisual` из Meta Interaction SDK), кончик указательного пальца руки или руки,
  держащей контроллер:
  * кнопка подсвечивается с 6 см (`EnterHoverNormal`), с касания её крышка едет под пальцем и
    срабатывает на глубине, заданной `Interactable::poke_travel` (у кнопок m3 — 6 мм, в Meta SDK —
    «Set Surface Press Depth»); отпускается, когда палец почти вышел;
  * нажать можно только спереди: палец, прошедший сзади или съехавший сбоку уже утопленным,
    не нажимает;
  * интерактив с ходом 0 срабатывает на касание (так устроена доска m3);
  * рука на поверхности не останавливается (`HandPokeLimiter` не используется).
* Луч и Poke переключаются сами для каждой руки (как interactor group в Meta SDK и
  `NearFarInteractor` в XRI): кончик пальца ближе 20 см к любому интерактивному объекту — луч
  и щипок этой руки выключаются, работает только палец; дальше 25 см — луч возвращается.
  Начатое нажатие (лучом или пальцем) удерживает свой режим до отпускания. Константы —
  `NEAR_ENTER` / `NEAR_EXIT` в `eng-input-xr`. Чтобы до сцены доставал палец, игра ставит её
  близко к глазам (`XrShell::eyes`; m3 — 0,55 м).
* Визуал ввода (`eng-graphics-xr-hands`) — из `AvatarHolder` Meta Interaction SDK:
  * рука — `OpenXRLeftHand.fbx` / `OpenXRRightHand.fbx` (конвертер `eng-asset-import --bin hand`
    → `engine/xr/eng-graphics-xr-hands/src/assets/*.hand`, встроены в крейт), скиннинг прямо на
    26 суставов OpenXR;
  * шейдер `OculusHand.shader` (`OculusHand.mat`) — три прохода одного скинового меша: глубина,
    заливка (френель между двумя тёмно-серыми, затухание к запястью по `fingers_glow_mask.png`),
    обводка (раздутая по нормалям оболочка, отсечение лицевых граней) с подсветкой щипка
    `HandRayPinchGlow`; шейдеры в `eng-graphics-xr-hands/src/shaders/hand_*.wgsl` (порты для
    нативного рендера — в `shaders/native/`), встроены в крейт (`embedded://`);
  * с контроллерами показывается та же рука в позе хвата (`XR_EXT_hand_tracking_data_source`,
    в Meta SDK — Controller Driven Hands: Natural); отдельной модели контроллера нет;
  * луч `ControllerRayVisual` (`AvatarRayVisuals`): 1 мм, проявляется и гаснет на первой
    половине длины (0,5 м при попадании, 1 м без), белый, синий при нажатии;
  * курсор `RayCursorView` + `OculusHandCursor.shader` (`shaders/ray_cursor.wgsl`): только на
    интерактивном объекте, сжимается со щипком/курком; при нажатии — синяя точка `Reticle-Dot`.
* Подсветка наведения (`eng-ui-core/src/highlight.rs`, для любого указателя, в том числе мыши):
  как `RayInteractablesSelector` + Linework Lite «Free Outline» — контур модели 5 px (белый,
  альфа 0,3, выдавливание по нормали в clip space, `eng-ui-core/src/shaders/hover_outline.wgsl`,
  встроен в крейт) и лёгкое затемнение.
* Пространство — `LOCAL` (аналог Tracking Origin = Eye Level в Meta XR для Unity): отсчёт от
  шлема, а не от пола. Сцена появляется перед глазами при любом росте и позе, системная
  центровка (долгое нажатие кнопки Meta) возвращает её туда же.

## Экраны, ассеты, сцены

* `eng-app-screens`: экраны не знают, что на них стоит — каждый крейт сам вешает своё содержимое на
  `OnEnter / OnExit(S)`. Переход запрашивается через `ScreenSwitch::go(screen)`, и любой крейт
  может придержать его (`hold()`), пока следующий экран не готов.
* `eng-assets-core`: набор ассетов — ресурс с хэндлами плюс список экранов, которым он нужен
  (`app.add_asset_set::<T, S>(&[экраны])`). При запросе перехода набор целевого экрана начинает
  грузиться, а сам переход ждёт, пока всё загрузится (ошибка загрузки переход не блокирует). При
  входе на экран ненужные ему наборы удаляются: это последние сильные хэндлы, и движок
  освобождает меши, текстуры и звуки. Наборы с `FROM_CONTENT` перестраиваются при замене ресурса
  `Content`. Текстуры после загрузки в GPU не остаются в RAM (`SetLoader::load_texture`).
  Счётчики ассетов — в логе на уровне debug (`RUST_LOG=info,eng_assets_core=debug`).
* `Content` (`eng-assets-core`): таблицы RON (встроенные или из пакета; сломанная таблица
  заменяется пустой с ошибкой в логе), файлы пакета, `asset_path()` — откуда грузить арт (пакет,
  источник `pack://`, если файл в нём есть, иначе ассеты приложения). Источник `pack://`
  регистрирует `register_pack_source(app, cache)` до плагинов движка.
* `eng-scene`: файлы `.bsn` редактора [Jackdaw](https://github.com/jbuehler23/jackdaw)
  `v0.19.0-rc.10` — последней версии под Bevy 0.19 (0.20.x требует Bevy 0.20, для которого нет
  `bevy_mod_openxr`). `SceneInstance(handle)` — породить сцену или префаб; парсер `.bsn` и
  разрешение `IsA` берутся из `jackdaw_bsn` и `jackdaw_prefab`, всё грузится через asset server
  (на Quest — прямо из APK). Рантайм Jackdaw (`jackdaw_runtime`: Bevy UI, шрифты, анимация, basis
  — +48 МБ к библиотеке) в игру не попадает: его подключает только фича `editor` оболочки
  монитора (поиск компонентов и `pie` — запуск игры внутри редактора).
  * Чтобы компонент был виден в редакторе и загружался из сцены, ему нужны
    `#[derive(Reflect)]`, `#[reflect(Component, Default)]` и `app.register_type::<T>()`.
  * `cull_mode` у `StandardMaterial` в Bevy 0.19 не сериализуется; у материалов из файлов
    `double_sided: true` означает «без отсечения граней».

## Контент-пакеты и песочница модулей

* **Пакет** (`eng-content-packs`): каталог + `pack.manifest` (имя, версия, необязательная строка
  `requires N`, sha256 каждого файла) + `pack.sig` (ed25519). Клиент открывает только пакеты,
  подписанные ключом, вшитым в сборку; подпись проверяется до скачивания файлов, хэши — при
  записи на диск.
* **Совместимость**: `requires N` — пакету нужен клиент с уровнем контента не ниже N
  (`StoreConfig::level`). Клиент ниже уровнем пакет не скачивает (`Error::NeedsNewerClient`).
* **Кэш**: `<кэш>/<короткий id>/`, `broken.list` — отложенные пакеты (не выбираются и не
  скачиваются ни с какого сервера). Скачиваются только файлы, которых нет в кэше; чистка
  оставляет N последних и активный.
* **Откуда**: свой TCP-сервер (`pack serve`, `Server`) или **любой веб-сервер / CDN**:
  `https://cdn/path` читает `<url>/latest` (имя каталога версии) и файлы пакета обычными GET
  (rustls, без OpenSSL). В LAN-игре хост раздаёт активный пакет на `StoreConfig::lan_port`.
  В логе обеих сторон — строка о передаче: что пришло, сколько КБ реально скачано и сколько отдано.
* **Песочница** (`eng-module-host`): модуль ничего не импортирует — он физически может только
  превратить байты запроса в байты ответа. wasmtime (JIT) или wasmi (интерпретатор: iOS) с
  лимитом памяти и **лимитом «топлива» на вызов**: зациклившийся модуль останавливается, а не
  вешает игру. Топливо считается по инструкциям, а не по времени, поэтому у двух LAN-игроков на
  одном модуле лимит срабатывает на одном и том же вызове. Имена экспортов — `<префикс>_alloc` /
  `<префикс>_call`, префикс задаёт игра.
* iOS: хост модулей собирается без wasmtime, только на wasmi.

## Монитор: оболочка `eng-shell-desktop`

Флаги оболочки (остальные `ShellArgs::parse` возвращает игре): `--windowed <w>x<h>`, `--perf`,
`--native` (нативный рендер, см. ниже), `--no-vsync` (как переменная ниже, но и на Android),
`--screenshot <сек>:<файл.png>` (можно несколько; путь относительный — значение режется по
первому `:`), `--exit-after <сек>`, `--tap <сек>:<x>,<y>`, `--drag <сек>:<x1>,<y1>:<x2>,<y2>`.
Переменная из `DesktopShell::no_vsync_env` выключает vsync (замер стоимости кадра, а не частоты
дисплея).

`--perf` пишет в лог время запуска по этапам (`startup:`), переходы между экранами (`switch:`) и
раз в секунду — время кадра, аллокации на кадр и размер кучи (`perf`; аллокации считает
`CountingAllocator`, его ставит приложение). В Rust нет сборщика мусора: пауз GC не бывает, следить
стоит за трафиком кучи.

Что оболочка делает для скорости запуска и памяти:

* один графический бэкенд вместо перебора всех (Vulkan, если установлен, иначе DX12;
  `WGPU_BACKEND` переопределяет) — около −200 мс запуска;
* из Bevy подключены только нужные подсистемы (список в корневом `Cargo.toml`), в том числе без
  опроса системной информации (−140 мс запуска на Windows);
* один кластер света на камеру (`ClusterConfig::Single`) — −0,25 МБ аллокаций на кадр.

Что осталось и почему: из ~450 мс запуска около 210 мс — создание Vulkan-устройства и около
150 мс — создание поверхности окна, это время внутри драйвера. Около 2000 аллокаций и 0,8 МБ на
кадр делает сам рендер Bevy даже на пустой сцене (буфер индексов кластеров фиксированного
размера); убрать это можно только правкой движка. Куча при этом стабильна, рывков кадра нет.

Фича `editor` (по умолчанию у приложения m3) связывает оболочку с Jackdaw; для сборки игрокам её
отключают (`--no-default-features`).

## Нативный рендер: `eng-graphics-native` и его цели

Один рендер для всех платформ, своё у каждой — только цель (куда рисовать) и решения платформы:

| Что | Где |
| --- | --- |
| GPU-ресурсы, загрузка мешей и текстур, материалы, пайплайны, шейдеры, retained-отрисовка, instancing, отсечение, проход кадра, регистрация материалов со своими шейдерами | `eng-graphics-native` (все платформы) |
| цель «окно»: изображение окна Bevy, один вид, present | `eng-graphics-native::NativeWindowPlugin` (монитор и телефон) |
| включать ли (`--native`), есть ли Vulkan (Windows: `vulkan-1.dll`, Android: `libvulkan.so`, Apple: нет), фича `MULTIVIEW`, путь кэша пайплайнов, 32-битная глубина, камера (`NativeView`, ничего не видящая камера Bevy) | `eng-shell-desktop/src/native.rs` (монитор и телефон) |
| цель XR: swapchain OpenXR, оба глаза multiview, позы глаз, foveation, небо слоем компоновщика, passthrough, SpaceWarp | `eng-graphics-xr` |
| настройки XR из флагов, кэш пайплайнов во внутреннем хранилище шлема | `eng-shell-xr/src/render.rs` |

**Скиновые меши в нативном рендере** — пробел для XR: он скинит только свои материалы рук
(`eng-graphics-xr-hands`, `skinned: true`), а `StandardMaterial` с `SkinnedMesh` (аватары из
Unity) рисует без скиннинга. На мониторе такие меши рисует рендер Bevy; для шлема нужен
скиннинг стандартного материала в нативном рендере (суставы — тот же буфер, что у рук).

Материал со своим шейдером пишется один раз для Bevy и портом для нативного рендера; порт
регистрирует крейт материала (`app.add_native_material::<M>(..)` — `eng-ui-core`,
`eng-graphics-xr-hands`). Регистрация работает в любом порядке плагинов и ничего не делает, если
нативного рендера в приложении нет; тест крейта компилирует порт на ПК.

`StandardMaterial`-отрисовка хранится в мире рендера между кадрами (`retained`): из мира Bevy
переносится только изменившееся (сдвиг, смена меша или материала, видимость, добавление и
удаление). Каждая пара «материал + меш» — одна instanced-отрисовка из своего буфера видимых
экземпляров (отсечение по frustum, ближние первыми); буфер перестраивается, только если
изменилась группа или камера.

На мониторе и телефоне (`--native`, только Vulkan) камера Bevy остаётся, но ничего не видит:
она только получает изображение окна; подготовка мешей и материалов Bevy, их перенос в мир
рендера и расчёт видимости выключены. Нативный рендер рисует в изображение окна и сам его
показывает (present).

Замеры на мониторе (RTX 5070 Ti, Ryzen 7 9800X3D, 1920×1080, MSAA 4x, без vsync,
`engine/tools/render-bench`; в нативном — та же модель освещения, что у Bevy: `--light 0 --f32`):

| Сцена | Bevy | Нативный |
| --- | --- | --- |
| пустая | 1,05 мс | 0,65 мс |
| 2000 шаров | 1,37 мс | 0,79 мс |
| 20 000 простых шаров, вращаются все | 2,15 мс | 1,33 мс |
| 20 000 простых шаров, вращается 5% | 1,41 мс | 0,92 мс |
| то же, камера облетает сцену | 1,42 мс (медиана) | 0,86 мс |
| 20 000 детальных шаров (46 млн треугольников) | 4,58 мс | 3,81 мс |
| 8000 шаров + 24 полупрозрачных слоя | 4,40 мс (медиана) | 2,56 мс |

```
cargo build --release -p render-bench                    # Bevy
cargo build --release -p render-bench --features native  # нативный
render-bench --count 20000 --layers 0 --segments 12 --moving 0.05 [--orbit] [--profile]
```

## Рендер на шлеме: XR-цель (`engine/xr/eng-graphics-xr`)

Полный журнал оптимизации (что дало результат, что нет, как мерили):
[docs/xr-performance.md](docs/xr-performance.md).

Рендерер Bevy рисует каждый глаз отдельной камерой в несколько проходов, в промежуточную
текстуру с копией в swapchain. На тайловом GPU Quest каждая граница прохода выгружает MSAA-тайлы
в память и читает обратно, поэтому кадр стоил 10–16 мс GPU (пики до 25 мс). Вместо этого
`eng-graphics-xr` рисует XR-виды нативным рендером (`eng-graphics-native`), на Vulkan-устройстве,
которое создал wgpu (`as_hal`):

* один проход на кадр, оба глаза сразу (multiview, view mask `0b11`, слои swapchain);
* MSAA 4x и глубина только в тайловой памяти (`LAZILY_ALLOCATED`, без store), resolve прямо в
  изображение swapchain, без промежуточной текстуры и копии;
* освещение PBR в половинной точности (f16; Adreno считает её вдвое быстрее, кадр −0,3 мс).
  На Quest нет 16-битных uniform-буферов, поэтому wgpu не включает `SHADER_F16`: локальная
  доработка `bevy_mod_openxr` включает только `shaderFloat16`, а из SPIR-V naga убираются
  ненужные 16-битные storage-возможности;
* облегчённое освещение (`light=0..3`, по умолчанию 3; уровень 3 берёт рассеянный свет из
  вершин, материалы из списка `VertexLitMaterials` освещаются в вершинах целиком — m3 кладёт туда
  плиту доски): быстрые формулы Smith и Schlick из мобильного PBR Filament и заполняющий свет
  без бликов (он втрое тусклее основного). −0,3 мс, на скриншотах разницы не видно; без
  освещения кадр стоил бы 2,7 мс из 4,4;
* непрозрачная геометрия рисуется спереди назад (ранний тест глубины отсекает скрытое, −0,45 мс);
* ассеты лежат на GPU один раз: взятые нативным рендером меши и текстуры помечаются
  `MAIN_WORLD`, и Bevy их не загружает (его камеры не рисуют). Блоки памяти — 32/16 МБ у своего
  аллокатора и `MemoryHints::MemoryUsage` у wgpu (было 256/64 МБ и 192 МБ резерва под 4 МБ).
  Память процесса m3: PSS 945 → 530 МБ, графика 731 → 343 МБ;
* кэш пайплайнов `pipelines.bin` во внутреннем хранилище приложения: создание пайплайнов
  180 мс → 2–3 мс со второго запуска, без рывков в первых кадрах;
* наборы систем рендера Bevy, готовящие кадр, который он не рисует (`PrepareAssets` … `Prepare`),
  в нативном режиме выключены: render-расписание 2,6 → 1,6 мс, CPU процесса 75% → 56% ядра;
* fixed foveated rendering Meta (`XR_FB_foveation` + `VK_EXT_fragment_density_map`) есть, но
  уровень по умолчанию задаёт игра (`XrShell::foveation_level`; у m3 выключен, `fov=1..4`
  включает): на уровне high он экономил ~0,1 мс. Это локальная доработка `bevy_mod_openxr` в
  `engine/vendor` (`foveation.rs`; `[patch.crates-io]` в `xr/Cargo.toml`);
* `StandardMaterial` (PBR как у Bevy: направленный свет, ambient, emission, текстуры, режимы
  альфы), `Skybox` камеры и материалы со своими шейдерами — руки (3 прохода, скиннинг), курсор
  луча, контур наведения. Порты их WGSL лежат рядом с материалами (`shaders/native/` в
  `eng-graphics-xr-hands` и `eng-ui-core`), регистрация — `NativeMaterialApp::add_native_material`
  (крейт материала сам: руки и контур наведения).

Игра, ассеты и сессия OpenXR остаются у Bevy; XR-камеры Bevy только несут позы и не рисуют.
Замеры на Quest 3 (сцена m3, `bench-quest.ps1`, статичная доска, GPU зафиксирован на уровне 4,
545 МГц), возможности включаются по одной:

| Настройки | Bevy | Нативный | Выигрыш |
| --- | --- | --- | --- |
| Без MSAA, без неба | 6,99 мс | 3,05 мс | в 2,3 раза |
| + MSAA 4x | 12,29 мс | 4,20 мс | в 2,9 раза |
| + небо (как в игре) | 12,55 мс (пики 20, загрузка GPU 96%) | 4,75 мс (загрузка 42%) | в 2,6 раза |

Главное — MSAA: у Bevy он стоит 5,3 мс (тайлы выгружаются на каждой границе прохода), здесь
1,15 мс. Если частоты выбирает система, она держит GPU на уровне 2 из 4 при 72 FPS без stale.

Для сборки PC VR под Windows нужен CMake (статическая сборка OpenXR loader).

### Флаги отладки XR-оболочки

Флаги задаются системным свойством (`XrShell::flags_property`, у m3 — `debug.m3.flags`) или на
PC VR переменной (`flags_env`) и читаются при старте; флаги игры идут в той же строке
(`adb shell setprop <свойство> diag,nosky`). Флаги оболочки — `engine/xr/eng-shell-xr/src/debug.rs`,
`render.rs`, `session.rs`, `lib.rs`:

* `diag` — раз в секунду кадры / поза головы / указатели в logcat;
* `nogame` — тестовый куб вместо игры; `gizmo`, `novisuals`;
* `hide_blend|opaque|tex|notex|text|all` — скрыть класс геометрии;
* `handalpha=0.6` — прозрачность заливки руки; `handdemo` — обе руки в позе перед сценой с
  лучами, чтобы проверить отрисовку по скриншоту без надетого шлема;
* рендер: `bevyrender` — рендерер Bevy вместо нативного, `msaa=1|2|4`, `fov=0..4` — уровень
  foveation, `nof16` — освещение в f32 вместо f16, `light=0` — освещение как у Bevy, `d32` —
  глубина 32 бита вместо 16, `res=0.8` — доля рекомендуемого разрешения, `skylayer` — небо
  отдельным слоем компоновщика, `asw` — Application SpaceWarp (рендер 36 кадров, остальные
  достраивает шлем), `mvtest=xy`, `mvdbg=<биты>`, `yaw=`, `spin=`, `spinstep=`/`spinsteps=` —
  отладка его векторов (см. [docs/xr-performance.md](docs/xr-performance.md));
* `panic=6` — намеренная паника через 6 с (проверка записи причины падения:
  `adb shell cat /sdcard/Android/data/<пакет>/files/panic.txt`, следующий запуск повторяет файл
  в журнале);
* `passthrough` — комната вместо неба с самого старта (как переключатель `RoomView`), `noroom` —
  без расширения passthrough;
* для рендерера Bevy: `msaa1`, `indirect` — GPU-driven отрисовка (по умолчанию на Android
  выключена, она подвешивает драйвер Adreno);
* `cputime` — раз в 5 с время CPU за кадр: игровой мир, render-расписание по наборам систем,
  нативный рендер;
* замеры: `benchpose`, `freeze=<с>`, `stages=a+b`, `quit=<с>` (их ставит `bench-quest.ps1`).

## Инструменты

### `engine/tools/pack` — контент-пакеты

```
cargo run --release -p eng-pack -- keygen <pack.key> <pack.pub>
cargo run --release -p eng-pack -- build <каталог> <пакет> --name <имя> --version <N> --key <pack.key> [--requires <N>]
cargo run --release -p eng-pack -- serve <пакет> [порт]          # TCP-сервер, по умолчанию :47332
cargo run --release -p eng-pack -- verify <пакет> --pub <pack.pub>
cargo run --release -p eng-pack -- prune <кэш> --pub <pack.pub> [--keep 2]
cargo run --release -p eng-pack -- fetch https://... <кэш> --pub <pack.pub>
```

### `engine/tools/asset-import` — арт из Unity-проекта

```
cargo run --release -p eng-asset-import -- <import.ron> <Unity-проект> <каталог ассетов>
cargo run --release -p eng-asset-import --bin hand -- <Unity-проект> [каталог] [--dump]
```

FBX → `.glb` (по файлу на узел и слот материала, список — в `<ассеты>/models/MANIFEST.txt`),
копии текстур / звуков / шрифтов, панорамный skybox → cubemap-полоса с запечёнными поворотом,
сдвигом и насыщенностью исходного шейдера. Что брать — список игры (`import.ron`, схема в
`src/config.rs`): `generator`, `models: [(source, name, scale)]` (имя на `_mirror` — меш,
зеркальный по X), `copies: [(source, target)]`, `skybox: Some((source, target, face,
rotation_degrees, vertical_offset, saturation))`. Координаты: Unity левосторонняя, glTF
правосторонняя; FBX-геометрия переводится поворотом на 180° вокруг Y, без зеркала.

Раздел `unity: Some((...))` того же списка (схема и пример — `src/config_unity.rs`) переводит
целые сцены и префабы Unity в сцены Jackdaw (`.bsn`, редактируются в редакторе; запись —
писателем Jackdaw из headless-мира, как сохраняет сам редактор):

* разбор Unity YAML (`src/unity/yaml.rs`): документы `--- !u!<класс> &<fileID>`, иерархия
  Transform, компоненты; `PrefabInstance` разворачивается на месте с модификациями, удалёнными и
  добавленными объектами; GUID → путь по всем `.meta` проекта и кэша пакетов;
* координаты: позиция `(x, y, -z)`, поворот `(-x, -y, z, w)`, масштаб как есть — та же
  смена базиса, что у геометрии FBX (поворот на 180° вокруг Y), проверено тестом на объекте
  сцены; камеры и свет без поправок;
* меши: FBX через тот же конвертер, по `.glb` на подмеш (`models/<файл>/`). В `.meta` нет
  таблицы имён (`fileIdsGeneration: 2`, id — хэши), поэтому id разрешается исключением: в FBX
  ровно один меш и все ссылки на этот FBX — одним id (иначе, если таблица в `.meta` есть, —
  по ней); всё прочее — ошибка импорта. Встроенные Cube / Capsule / Plane (10×10 м, 11×11
  вершин) / Quad строятся с размерами и UV Unity (`models/builtin/`);
* материалы URP Lit / Simple Lit / Unlit → `StandardMaterial` (`materials/*.bsn`): base map ×
  цвет (sRGB), тайлинг, metallic, `1 - smoothness`, эмиссия (карта × HDR-цвет), alpha clip /
  blend / premultiply / add / multiply, `Cull Off` → двусторонний. Материалы своих шейдеров —
  в тип материала игры по таблице полей списка (`shaders`: текстура, число, цвет → линейный,
  вектор, направление → оси Bevy); файл `// jackdaw asset <тип>`, тип регистрирует игра
  (`eng_scene::SceneMaterialApp::add_scene_material`);
* текстуры — по мере надобности материалам, `textures/<имя>.png`: размер не больше
  `maxTextureSize` импорта Unity (сначала переопределение Standalone) и `max_texture_size`
  списка (Lanczos-3); рядом Bevy-`.meta` с настройками Unity: sRGB или линейные данные, wrap,
  point / bilinear; текстурам с mip-уровнями в Unity — трилинейная фильтрация и анизотропия 8,
  цепочку mip-уровней строит `eng_graphics_core::MipmapPlugin` при загрузке;
* свет (точечный, прожектор, направленный; интенсивность URP × 4π² лм / × π лк при экспозиции
  1), коллайдеры (box / sphere / capsule / mesh — данные `eng_scene::data`), камеры
  (`SceneCamera`: поза и FOV), тени рендереров, неактивные объекты (`Visibility::Hidden` или
  пропуск — `drop_inactive`), выключенные рендереры не переносятся, поддеревья по имени —
  `drop`;
* компоненты игры: по скрипту MonoBehaviour, слою или имени объекта список добавляет
  компоненты в синтаксисе BSN (`components`), движок их типов не знает;
* клипы `.anim` → glTF-анимация (`clips/*.glb`, корень узлов `eng_scene::CLIP_ROOT`): кривые
  позиции / кватерниона / масштаба — те же сплайны Эрмита (`CUBICSPLINE`), Euler-кривые —
  выборка в кватернионы, кривая из одного ключа — один сэмпл; объект с компонентом `Animation`
  получает `SceneClips`, проигрывает `eng_scene::PlaySceneClip` (фича `clips`). Почему glTF:
  Bevy проигрывает её сам, и скиновые меши идут тем же путём (кожа + анимация в одном формате);
* скиновые меши (`SkinnedMeshRenderer`): FBX → `.glb` по подмешу с кожей — `JOINTS_0` /
  `WEIGHTS_0` (4 сильнейших влияния, нормированы), узел-сустав на каждый кластер с именем
  кости, обратные bind-матрицы из bind-позы FBX (`geometry_to_bone`), переведённые той же
  сменой базиса, что и геометрия: `C·G·C⁻¹`, `C = масштаб·diag(-1, 1, -1)` (проверено тестом на
  настоящей кости руки). Кости остаются объектами сцены: сущность рендерера получает
  `eng_scene::SceneSkin` (файл `.glb` и пути к костям по именам от неё, `..` — родитель), а
  `eng-scene` после порождения сцены делает из него `SkinnedMesh` Bevy (обратные bind-матрицы —
  `Skin0/InverseBindMatrices` того же `.glb`, границы — динамические по костям). Корневая
  кость, AABB и качество рендерера не переносятся;
* `Animator` → `eng_scene::SceneAnimator`: состояния базового слоя контроллера, чьи клипы есть
  в списке (имя, клип, длина, скорость, зацикленность), состояние по умолчанию и переход по
  времени выхода без условий (`m_ExitTime` в длинах клипа, кроссфейд `m_TransitionDuration`).
  Параметры, условия, Any State, вложенные машины, blend tree и прочие слои не переносятся — в
  отчёте сказано, что отброшено. В игре (фича `clips`) аниматор играет состояние по умолчанию,
  `PlaySceneState { state, at }` — переход без смешивания (как `Animator.Play`), дальше
  состояния уходят сами по времени выхода; вложенный объект со своим аниматором ведёт своё
  поддерево сам;
* градиентное небо (`gradient_sky`: имя шейдера и свойств) запекается в cubemap-полосу той же
  формулой (рампа по `dot(dir, axis(yaw, pitch))`, дизеринг), сцена получает
  `SceneLighting` (плоский ambient и небо) на сущности `RenderSettings`.

Итог печатается: что записано, что пропущено и почему, какие типы компонентов не переносятся.

`hand` переводит модель руки Meta Interaction SDK в свой формат скинового меша (в пространстве
OpenXR, 26 суставов) прямо в `engine/xr/eng-graphics-xr-hands/src/assets`.

### `engine/tools/quest/` — APK для Quest и замеры GPU

`build-quest.ps1` собирает библиотеку приложения под `aarch64-linux-android`, упаковывает её с
OpenXR loader (`libs/arm64-v8a/libopenxr_loader.so` 1.1.54, взят из пакета Unity OpenXR) и
ассетами в корне `assets/` APK, выравнивает и подписывает:

```
pwsh engine/tools/quest/build-quest.ps1 -Workspace xr/Cargo.toml -Package my-xr [-Library my_xr] `
    -AppId com.example.quest -AndroidManifest my/android/AndroidManifest.xml -Assets my/assets `
    -Keystore my/android/debug.keystore -Out dist/My-quest.apk [-NativeLibs <dir>] [-Install] [-Debug]
```

SDK / NDK / JDK берутся из `ANDROID_HOME` / `ANDROID_NDK_HOME` / `JAVA_HOME`, а если их нет — из
Unity-редактора с Android Build Support. Нужен `rustup target add aarch64-linux-android`. NDK из
пути с пробелами подключается через junction `<xr>/target/ndk`. Отсутствующий keystore создаётся
как debug-ключ. Приложение чисто нативное (`NativeActivity`, без Java); манифест —
по образцу `AndroidManifest.template.xml` (что менять — в комментарии в его начале).

`bench-quest.ps1 -AppId <пакет> -FlagsProperty <свойство> [-Flags ...] [-Seconds 30] [-Log ...]` —
GPU за кадр на подключённом шлеме, который никто не носит: держит датчик приближения «надетым»,
ставит флаги (плюс `benchpose`), пишет logcat, `bench-quest.py` печатает по этапам `stages=`
FPS, stale, время GPU (медиана и максимум), загрузку, уровень и частоту GPU. Шлем должен лежать
лицом к освещённой комнате: без трекинга приложение закрывает системный диалог.

Обычно эти скрипты зовёт обёртка игры (`games/m3/build-quest.ps1`, `games/m3/bench-quest.ps1`).

### `engine/tools/check-deps.ps1`

Проверка границы engine ↔ игра, см. выше.
