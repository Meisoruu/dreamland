# dreamland: исходный код

Воксельная игра для Windows и Linux на Rust. Картинку рисует видеокарта через Vulkan, в Windows — ещё и через DirectX 12 (библиотека `wgpu`), меню и инвентарь тоже рисует сама игра. Браузера внутри нет.

До версии 1.23.1 игра была на JavaScript (Electron и three.js). Начиная с 2.0.0 она написана заново: миры, настройки и сообщения между игроками те же, поэтому старые миры открываются, а по сети версия 2.0.0 играет вместе с 1.23.0 и 1.23.1.

## Собрать и запустить

### Windows

1. Поставьте [Rust](https://rustup.rs). Нужная версия указана в `rust-toolchain.toml` и скачается сама.
2. Поставьте Visual Studio 2022 или Build Tools: «Разработка классических приложений на C++» и отдельный компонент «ATL для v143». Он нужен компилятору шейдеров DirectX.
3. Выполните в папке проекта:

```powershell
cargo run --release -p dreamland
```

При первой сборке один раз скачивается готовый DirectX Shader Compiler, архив сверяется по отпечатку.

Игра хранит миры и настройки в `%APPDATA%\Kubomir`. Чтобы не трогать их при проверках, укажите другую папку:

```powershell
$env:KUBOMIR_DATA_DIR = "$pwd\tmp\data"; cargo run --profile quick -p dreamland
```

`quick` собирается быстрее и работает почти так же быстро, как `release`.

### Linux

Нужны [Rust](https://rustup.rs), clang, lld и заголовки ALSA. В Ubuntu и Debian:

```sh
sudo apt install build-essential clang lld pkg-config libasound2-dev
cargo run --release -p dreamland
```

Для запуска нужна видеокарта с драйвером Vulkan. Миры и настройки лежат в `~/.local/share/dreamland`, другую папку задаёт та же `KUBOMIR_DATA_DIR`. Файл для раздачи собирайте в Ubuntu 22.04: собранный в более новой системе в старых не запустится.

## Проверить

| Что | Команда |
|---|---|
| Все проверки | `cargo test --profile quick --workspace` |
| Разбор кода | `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check` |
| Проверка FPS сразу после запуска | `dreamland --check [--full] [--vulkan\|--dx12]` |
| Игра без окна по записке: действия и снимки | `dreamland --play записка.txt`, список действий — в начале `crates/app/src/play.rs` |
| Корова против Blender: 1138 кадров, вершины, лица, картинки | `cargo cow-validate <папка art/Cow>` |
| Просмотр коровы: клипы, лица, скелет, рядом — GIF автора | `cargo cow-preview <папка art/Cow>` |
| Сколько стоит стадо коров серверу | `cargo run --profile quick -p dreamland-server --example herd` |
| Скорость генерации и сборки чанка | `cargo run --release -p dreamland-core --example speed` |
| Сервер без окна | `cargo run --release -p dreamland-server -- --world <папка мира> --port 25565` |
| Файл для раздачи | `node tools/release.mjs` → в Windows `dist\dreamland-<версия>-portable.exe`, в Linux `dist/dreamland-<версия>-linux-x64` |

Проверки сверяют новую игру с прежней: генерацию мира, свет и модель каждого чанка, движение, предметы, животных, врагов и разговоры с сервером. Эталоны лежат в `golden`. Снимают их скрипты `golden/*.mjs` из прежней игры; для этого в `reference` нужно положить её остальные папки — они есть в истории репозитория, в коммите `e2dba68c`.

## Где что лежит

| Папка | Что внутри |
|---|---|
| `crates/core` | правила, общие для игры и сервера: блоки, генерация мира, свет и модель чанка, физика, предметы, выживание, животные и враги, сообщения |
| `crates/server` | мир: вода, лава, листва, хозяйство, игроки, запись на диск, сеть, поиск игр |
| `crates/client` | всё, что знает игра без окна: мир у игрока, управление, меню, инвентарь, рука, чат |
| `crates/art` | рисунки плиток, значков и скинов: блоки — картинка `data/blocks.png` из Blockbench, дёрн, песок и значки рисует код |
| `crates/audio` | звук и музыка |
| `crates/render` | картинка: чанки, небо, вода, тени, облака |
| `crates/app` | окно, журнал, запуск |
| `crates/check` | сверка коровы с Blender |
| `art` | проекты Blockbench: блоки, саженцы, медвежий ковёр, какашки. После правки `art/blocks.bbmodel` — `node tools/blocks-art.mjs` |
| `golden` | эталоны прежней игры и скрипты, которые их снимают |
| `launcher-linux` | лаунчер для Linux |
| `reference` | прежняя игра: клиент на JavaScript (по нему в мир заходят с телефона) и лаунчер |
| `vendor` | пакет с компилятором шейдеров DirectX, исправлен: архив скачивается один раз |

## Лаунчер

Лаунчеры — на Electron, для каждой системы свой.

- Windows: из папки `reference` — `npm ci`, потом `npm run launcher`; сборка — `npm run dist:launcher`.
- Linux: свои файлы — в `launcher-linux`, рисунки и страница берутся из `reference/launcher`. Сборка в Linux (нужны Node.js, `unzip` и `squashfs-tools`): `node tools/launcher-linux.mjs` → `dist/dreamland-launcher-linux.AppImage`.

## Лицензия

Игра — под [MIT](LICENSE). Чужие библиотеки и их лицензии — в [THIRD-PARTY.md](THIRD-PARTY.md), тексты лицензий вшиты в программу: `dreamland --licenses файл.txt`. Откуда звуки — в `reference/game/audio/CREDITS.md`.
