# Эталон перед разделением на engine и игру (фаза 0)

Снят 25.11.2026 на ветке `engine-split`, коммит `2e6f2ab` (код игры тот же, что в `cdd7653`).
Windows 11, 16 ядер, 31 ГБ, `rustc 1.99.1`, `cargo 1.99.1`. Все команды — из корня репозитория.

## 1. Тесты

`cargo test --no-fail-fast` — код выхода 0, сборка тестов 12 мин 37 с (с нуля после правок).

**Итого: 83 теста прошли, 0 упали, 1 пропущен** (doc-тест `m3-screens`, помечен `ignore`).
Тестовых бинарников 56 (35 unit / integration + 21 doc-тест; doc-тесты, кроме `m3-screens`, пустые).

| Крейт | Прошло | Где |
| --- | --- | --- |
| `m3-sim` | 23 | unit (`src/tests/*`, в т. ч. `determinism`) |
| `m3-content` | 26 | `tests/lifecycle` 6, `tests/manifest` 6, `tests/network` 6, `tests/pack` 8 |
| `m3-fx` | 11 | unit |
| `m3-rules-host` | 6 | `tests/lan_content` 1, `tests/limits` 5 |
| `m3-interact` | 5 | `tests/pointers` |
| `m3-duel` | 4 | unit |
| `m3-rules` | 4 | unit |
| `m3-bot` | 2 | unit |
| `m3-net` | 1 | unit |
| `m3-session` | 1 | unit |
| остальные (`m3-assets`, `m3-proto`, `m3-stage`, `m3-scene`, `m3-screens`, `m3-ui3d`, `m3-view`, `m3-flow`, `m3-game`, `m3-input-desktop`, `m3-rules-wasm`, `m3-desktop`, `asset-import`, `pack`, `prefab-export`, `bench`) | 0 | тестов нет |

Падений нет. Golden-хэш симуляции: `GOLDEN_HASH = 0xe20e_b3a1_4984_b2e4`
(`crates/m3-sim/src/tests/determinism.rs`, тест `golden_hash_guards_against_accidental_rule_changes` — ok).

Критерий для следующих фаз: не меньше 83 прошедших тестов, 0 упавших, golden-хэш не менялся.

## 2. Windows-сборка

`cargo build --release -p m3-desktop` — код выхода 0, 13 мин 33 с (fat LTO, фича `editor` по
умолчанию включена).

* `target/release/m3.exe` — **109 401 088 байт (104,3 МБ)**.

### Скриншоты

Папка `shots/baseline/` (в `.gitignore`), окно 1280×720. Команды (Git Bash, корень репозитория):

```sh
mkdir -p shots/baseline
./target/release/m3.exe --no-content --screenshot 3:shots/baseline/menu.png --exit-after 4
./target/release/m3.exe --no-content --bot --autoplay --seed 1 \
    --screenshot 3:shots/baseline/match_03s.png --screenshot 10:shots/baseline/match_10s.png --exit-after 11
```

`--no-content` — только встроенный контент, чтобы скачанный пак из `%LOCALAPPDATA%\M3Duel\packs`
не влиял на картинку. Путь в `--screenshot` должен быть относительным: значение режется по первому
`:`, `C:\...` не пройдёт.

| Файл | Что на нём |
| --- | --- |
| `menu.png` | меню: заголовок MATCH 3 DUEL, ряд из 10 фишек и бустеров, кнопки PLAY VS BOT, BOT: NORMAL, HOST LAN GAME, JOIN LAN GAME, QUIT, небо |
| `match_03s.png` | матч против бота, раунд 1/5, ход бота, счёт 0 : 33, таймер 29, ракеты в полёте с частицами |
| `match_10s.png` | тот же матч: счёт 0 : 70, таймер 28, MOVES 2, доска 7×7 с пустыми клетками после каскада, колор-бомба и ракета на поле |

Повторяемость: второй прогон той же команды дал визуально ту же картинку `match_10s.png` (счёт,
таймер, расклад фишек совпали), но файлы побайтно разные (кадр снимается по времени, а не по номеру
кадра). Сравнивать с эталоном глазами, не по хэшу.

## 3. XR / Android

Переменные NDK — как в `xr/build-quest.ps1`: SDK, NDK и JDK из Unity
`C:\Program Files\Unity\Hub\Editor\6000.3.9f1\Editor\Data\PlaybackEngines\AndroidPlayer`, NDK через
junction `xr\target\ndk`, линкер `aarch64-linux-android29-clang.cmd`.

* `pwsh xr/build-quest.ps1` (без `-Install`) — код выхода 0. `libm3_xr.so` уже был собран от
  текущего кода (cargo: `Finished release in 1.71s`), скрипт упаковал и подписал APK.
  * `dist/M3Duel-quest.apk` — **40 683 777 байт (38,8 МБ)**.
  * `libm3_xr.so` после strip — 87 106 824 байт; до strip — 162 201 872 байт;
    `libopenxr_loader.so` — 1 656 736 байт.
* `cargo check --manifest-path xr/Cargo.toml --workspace --target aarch64-linux-android` (с теми же
  переменными) — код выхода 0, 12 мин 01 с с нуля. Предупреждения только в
  `xr/vendor/bevy_mod_openxr` (2 × `unused variable: env`, `render.rs:360` и `:371`).

PowerShell-команда для `cargo check` (повторять дословно):

```powershell
$ndk = 'D:\Projects\Empty\m3-bevy\xr\target\ndk'
$tc = "$ndk\toolchains\llvm\prebuilt\windows-x86_64\bin"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = "$tc\aarch64-linux-android29-clang.cmd"
$env:CC_aarch64_linux_android = "$tc\aarch64-linux-android29-clang.cmd"
$env:CXX_aarch64_linux_android = "$tc\aarch64-linux-android29-clang++.cmd"
$env:AR_aarch64_linux_android = "$tc\llvm-ar.exe"
$env:ANDROID_NDK_HOME = $ndk; $env:ANDROID_NDK_ROOT = $ndk
cargo check --manifest-path xr/Cargo.toml --workspace --target aarch64-linux-android
```

## 4. Шлем

`adb devices -l`: подключён `<serial> device product:eureka model:Quest_3`. Ничего не
устанавливалось и не запускалось; замеры на устройстве (`bench-quest.ps1`, FPS, время GPU) в этом
эталоне не сняты — эталон производительности остаётся `docs/xr-performance.md`.

## 5. Проверка границы

`pwsh engine/tools/check-deps.ps1` → `check-deps: OK (0 fauri-* crates, 0 engine files scanned,
2 workspaces)`, код выхода 0. На тестовой раскладке вне репозитория скрипт ловит зависимость
`fauri-* -> m3-*` (в т. ч. dev) и слова игры в файлах `engine/`, пропуская `engine/vendor` и `target`.
