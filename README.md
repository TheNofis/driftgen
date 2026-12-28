<div align="center">

<img src="ui/logo.svg" width="88" alt="">

# DriftGen

**Процедурные живые обои для бесконечного холста [driftwm](https://github.com/malbiruk/driftwm)**

Сцена в TOML → один шейдер GLSL ES → фон, который движется вместе с камерой

[![CI](https://github.com/TheNofis/driftgen/actions/workflows/ci.yml/badge.svg)](https://github.com/TheNofis/driftgen/actions/workflows/ci.yml)
![Rust 2024](https://img.shields.io/badge/Rust-2024-f74c00?logo=rust&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-Wayland-1793d1?logo=linux&logoColor=white)
![GLSL ES](https://img.shields.io/badge/GLSL-ES-5586a4?logo=opengl&logoColor=white)
![16 сцен](https://img.shields.io/badge/сцен-16-86edd0)

[Быстрый старт](#быстрый-старт) · [Сцены](#сцены) · [Примеры](#примеры) · [Своя сцена](#своя-сцена) · [Руководство](docs/guide.md)

<img src="docs/hero.jpg" alt="Сцена Summit: рассвет над четырьмя горными хребтами">

</div>

## Возможности

- **Бесконечный рисунок.** У каждой точки холста свой узор. Одно и то же зерно всегда даёт один и тот же рельеф.
- **Реакция на камеру.** Параллакс, детализация по масштабу и отклик на скорость считаются прямо на GPU.
- **Редактор в браузере.** Живое превью, палитры, экспорт в PNG, TOML и GLSL. Интернет и Node.js для работы не нужны.
- **Безопасное применение.** Конфиг проверяется до замены, а `restore` возвращает прежний фон.
- **Рабочие зоны.** Подсветка окон и раскладка по зонам, по умолчанию только в виде плана.

## Быстрый старт

Понадобятся Linux, libEGL и Mesa. Редактор и экспорт работают сами по себе, для установки фона нужен запущенный driftwm.

### Готовая сборка

Скачай `driftgen-x86_64-linux.tar.gz` со страницы [Releases](https://github.com/TheNofis/driftgen/releases/latest). Сборка для x86_64 с glibc 2.39 или новее.

```bash
tar -xzf driftgen-x86_64-linux.tar.gz
cd driftgen-x86_64-linux
./driftgen ui
```

В архиве лежат бинарник, сцены и примеры. В командах ниже вместо `./target/release/driftgen` пиши `./driftgen`.

### Из исходников

Дополнительно нужны Rust 1.88+ и pkg-config.

```bash
git clone https://github.com/TheNofis/driftgen.git
cd driftgen
cargo build --release --locked
./target/release/driftgen ui
```

Редактор откроется в браузере. Выбери сцену, покрути настройки и нажми «Применить».

![Редактор DriftGen со сценой Clouds, лентой сцен и панелью настроек](docs/editor.png)

То же самое из терминала:

```bash
./target/release/driftgen enable scenes/clouds.toml   # поставить фон
./target/release/driftgen restore                     # вернуть прежний
```

## Сцены

[![Singularity — чёрная дыра с аккреционным диском и серебристые туманности](docs/scenes/singularity.jpg)](scenes/singularity.toml)

**[Singularity](scenes/singularity.toml)** · Одна чёрная дыра с вращающимся диском медленно смещается на фоне холодных туманностей. В редакторе можно отключить вертикальный параллакс. Посмотреть в отдельном окне можно командой `./target/release/driftgen demo scenes/singularity.toml`.

<table>
<tr>
<td align="center" width="33%"><a href="scenes/clouds.toml"><img src="docs/scenes/clouds.jpg" alt="Сцена Clouds"></a><br><b>Clouds</b><br><sub>Дневные кучевые облака</sub></td>
<td align="center" width="33%"><a href="scenes/summit.toml"><img src="docs/scenes/summit.jpg" alt="Сцена Summit"></a><br><b>Summit</b><br><sub>Рассвет над хребтами</sub></td>
<td align="center" width="33%"><a href="scenes/dusk.toml"><img src="docs/scenes/dusk.jpg" alt="Сцена Dusk"></a><br><b>Dusk</b><br><sub>Персиковый закат</sub></td>
</tr>
<tr>
<td align="center" width="33%"><a href="scenes/storm.toml"><img src="docs/scenes/storm.jpg" alt="Сцена Storm"></a><br><b>Storm</b><br><sub>Луна, тучи и дождь</sub></td>
<td align="center" width="33%"><a href="scenes/eclipse.toml"><img src="docs/scenes/eclipse.jpg" alt="Сцена Eclipse"></a><br><b>Eclipse</b><br><sub>Золотая корона</sub></td>
<td align="center" width="33%"><a href="scenes/lagoon.toml"><img src="docs/scenes/lagoon.jpg" alt="Сцена Lagoon"></a><br><b>Lagoon</b><br><sub>Блики на мелководье</sub></td>
</tr>
<tr>
<td align="center" width="33%"><a href="scenes/ember.toml"><img src="docs/scenes/ember.jpg" alt="Сцена Ember"></a><br><b>Ember</b><br><sub>Трещины в базальте</sub></td>
<td align="center" width="33%"><a href="scenes/dunes.toml"><img src="docs/scenes/dunes.jpg" alt="Сцена Dunes"></a><br><b>Dunes</b><br><sub>Барханы на ветру</sub></td>
<td align="center" width="33%"><a href="scenes/prism.toml"><img src="docs/scenes/prism.jpg" alt="Сцена Prism"></a><br><b>Prism</b><br><sub>Цветное стекло</sub></td>
</tr>
<tr>
<td align="center" width="33%"><a href="scenes/bokeh.toml"><img src="docs/scenes/bokeh.jpg" alt="Сцена Bokeh"></a><br><b>Bokeh</b><br><sub>Дрейфующие огни</sub></td>
<td align="center" width="33%"><a href="scenes/silk.toml"><img src="docs/scenes/silk.jpg" alt="Сцена Silk"></a><br><b>Silk</b><br><sub>Складки и медные блики</sub></td>
<td align="center" width="33%"><a href="scenes/flow.toml"><img src="docs/scenes/flow.jpg" alt="Сцена Flow"></a><br><b>Flow</b><br><sub>Рельеф и частицы</sub></td>
</tr>
<tr>
<td align="center" width="33%"><a href="scenes/tidal.toml"><img src="docs/scenes/tidal.jpg" alt="Сцена Tidal"></a><br><b>Tidal</b><br><sub>Архипелаг с изобатами</sub></td>
<td align="center" width="33%"><a href="scenes/aurora.toml"><img src="docs/scenes/aurora.jpg" alt="Сцена Aurora"></a><br><b>Aurora</b><br><sub>Сияние и звёзды</sub></td>
<td align="center" width="33%"><a href="scenes/studio.toml"><img src="docs/scenes/studio.jpg" alt="Сцена Studio"></a><br><b>Studio</b><br><sub>Рабочие зоны и окна</sub></td>
</tr>
</table>

## Примеры

### От архипелага до берега

Общий план показывает шельф и заливы, при приближении проступают острова, изобаты и блики.

```bash
./target/release/driftgen preview scenes/tidal.toml -o out/far.png  --seed 777 --center 12850,8620 --zoom 0.075
./target/release/driftgen preview scenes/tidal.toml -o out/near.png --seed 777 --center 12850,8620 --zoom 1
```

| Масштаб 7,5% | Масштаб 100% |
| :---: | :---: |
| ![Tidal, общий план](docs/overview.png) | ![Tidal, острова вблизи](docs/near.png) |

### Та же сцена, другая палитра

Скопируй `scenes/dusk.toml` и добавь в конец секцию `[style]`:

```toml
[style]
scale = 1.4
contrast = 1.1
palette = ["#080b1c", "#27235f", "#6954ab", "#c494ef", "#ffe6ef"]
```

| Оригинал | С палитрой |
| :---: | :---: |
| ![Dusk в исходных цветах](docs/dusk.jpg) | ![Dusk в фиолетовой палитре](docs/dusk-violet.jpg) |

### Окна по рабочим зонам

```bash
./target/release/driftgen layout scenes/studio.toml --state examples/windows.json
```

```text
4 перемещений (план)
#5  [820, 400] → [1174, 281]  Браузер
#2  [-180, 400] → [-1891, 281]  Код
#3  [360, -500] → [-692, 664]  Код
#4  [-1300, -320] → [-692, -103]  Код
```

![Studio: четыре окна разложены по двум зонам, окно в фокусе подсвечено](docs/zones.jpg)

Команда только показывает план. Настоящие окна двигает лишь `layout … --apply`.

### Ещё пара команд

```bash
# Посмотреть сцену в отдельном окне driftwm, не меняя фон
./target/release/driftgen demo scenes/storm.toml --seed 656

# Бесшовная плитка 2048×2048
./target/release/driftgen tile scenes/tidal.toml -o out/tile.png --seed 42

# Готовый шейдер для driftwm
./target/release/driftgen shader scenes/flow.toml -o out/flow.glsl
```

## Своя сцена

Сцена состоит из полей и цветных слоёв. Поле считает форму, слой раскрашивает её и накладывает поверх предыдущих. Вот целая сцена:

```toml
version = 1
seed = 7
background = "#0b1026"
panorama = true

[fields.sky]
kind = "clouds"
scale = 640
velocity = [-6.0, 0.4]
parallax = 0.55

[[layers]]
field = "sky"
stops = [[0.35, "#0b1026"], [0.6, "#6954ab"], [0.9, "#ffe6ef"]]
```

![Результат: сиреневые облака на тёмном фоне](docs/custom.jpg)

Сохрани её как `my.toml` и запусти `./target/release/driftgen preview my.toml -o out/my.png`. Все поля, параметры и режимы смешивания описаны в [руководстве](docs/guide.md#своя-сцена).

## Команды

| Команда | Что делает |
| --- | --- |
| `ui` | Открывает редактор |
| `demo` | Показывает сцену в отдельном окне driftwm |
| `enable` / `restore` | Ставит фон / возвращает прежний |
| `preview` | Сохраняет кадр в PNG |
| `tile` | Сохраняет бесшовную плитку в PNG |
| `shader` | Сохраняет шейдер GLSL |
| `layout` | Планирует раскладку окон по зонам |
| `watch` | Обновляет шейдер вслед за окнами |

Все флаги выводит `driftgen --help`.

## Разработка

```bash
cargo test --workspace --locked
```

CI собирает и тестирует каждый push в `main`. Чтобы выпустить релиз, обнови `version` в `Cargo.toml` и `Cargo.lock`, закоммить и запушь тег с той же версией, например `v0.1.0`.

| Путь | Содержимое |
| --- | --- |
| [`core/`](core) | Граф полей, генератор GLSL, планировщик окон |
| [`src/`](src) | CLI, рендер через EGL, связь с driftwm, сервер редактора |
| [`ui/`](ui) | Интерфейс редактора |
| [`scenes/`](scenes) | 16 готовых сцен |
