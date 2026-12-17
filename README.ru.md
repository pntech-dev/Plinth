# Plinth

[English version](README.md)

**Plinth** (`plinth.exe`) — нативное десктопное приложение для Windows (x64) на Rust для создания пошаговых инструкций по сборке 3D-изделий из CAD-моделей (начиная с формата STEP).

Импортируйте 3D-сборку STEP, изолируйте и смещайте детали по шагам, получайте чёткие технические иллюстрации и экспортируйте структурированное руководство по сборке в A4 PDF.

## Статус проекта

🚧 **Активная разработка (ветка `dev` — базовый функционал `v0.1.0-beta` реализован)**

Все основные подсистемы десктопного приложения реализованы и покрыты тестами (16 unit-тестов в workspace проходят). При запуске автоматически загружается процедурная тестовая сборка — весь рабочий процесс (3D-вьюпорт, выделение, гизмо, дерево, шаги, `.plinth`, экспорт PDF) работает «из коробки» даже без сборки C++-сайдкара OpenCascade.

## Текущие возможности

- **3D-вьюпорт технической иллюстрации (`wgpu` DX12):**
  - Двухпроходный шейдер `tech_illust.wgsl` (flat/cel-шейдинг + экранные контуры по буферам глубины, нормалей и `part_id`).
  - Орбитальная камера: вращение (`MMB` / `Alt+LMB`), панорамирование (`Shift+MMB` / `RMB`), зум (`Scroll`), центрирование (`F`).
- **GPU Picking и 3D-манипуляции:**
  - Мгновенное $O(1)$ выделение деталей через `R32Uint` буфер (`LMB`, мультивыбор `Ctrl+LMB`, сброс `Esc`) и всплывающий hover-HUD с именем детали.
  - 3D-гизмо перемещения по осям `X/Y/Z` и точный ввод смещений `ΔX / ΔY / ΔZ` (мм) + `Reset Offset` в инспекторе.
- **Виртуализированное дерево сборки и лента шагов:**
  - Дерево сборки (`ScrollArea::show_rows`) с поиском в реальном времени, переключением видимости (`👁` / `H`) и двусторонней синхронизацией с 3D.
  - Лента шагов (`+ Add`, `Duplicate`, `◀/▶`, `Delete`, стрелки `Left/Right`), кнопка `Update Step State` и отслеживание несохранённых изменений.
- **Проекты и бинарный кэш геометрии:**
  - Файлы проектов `.plinth` в JSON (`Ctrl+O`, `Ctrl+S`, `Ctrl+Shift+S`).
  - Сжатый бинарный кэш `.pcache` (`bincode` + `lz4_flex`) с проверкой SHA-256 исходного STEP.
- **Встроенный экспорт A4 PDF и автообновление:**
  - Offscreen-рендер каждого шага в 1920×1080 PNG + встроенная компиляция A4 PDF через `typst-as-lib` + `typst-pdf` (внешний `typst.exe` не требуется) с таблицами мини-BOM.
  - Фоновая проверка релизов на GitHub и самообновление бинарника на Windows.
- **Встроенная локализация:** английский (по умолчанию) и русский (`locales/en.toml`, `locales/ru.toml`), переключение на лету кнопкой `EN`/`RU`.

## Зависимости для сборки

- **Rust (Stable)** (`x86_64-pc-windows-msvc`, компоненты `rustfmt` и `clippy`)
- **Visual Studio 2022 Build Tools** (*Разработка классических приложений на C++* — линкер `link.exe` + Windows SDK)
- **Для импорта реальных `.step` / `.stp` файлов (опционально):** CMake + `vcpkg` + OpenCascade (`opencascade:x64-windows`)

## Сборка и запуск

### 1. Запуск приложения

```powershell
cargo run
```

*(Если в обычном терминале `rustc` сообщает `linker 'link.exe' not found`, запускай из **x64 Native Tools Command Prompt for VS 2022** или предварительно вызови `vcvars64.bat`.)*

### 2. Подключение импорта реальных STEP-моделей (OpenCascade-сайдкар)

OpenCascade (OCCT) изолирован в отдельный CLI-пайплайн (`plinth-cad-import.exe` → `occt-extract.exe`), чтобы C++-зависимости не замедляли сборку Rust и не роняли интерфейс:

```powershell
# 1. Собрать Rust-обёртку сайдкара (создаст target\debug\plinth-cad-import.exe)
cargo build -p plinth-cad-import

# 2. Установить OpenCascade через vcpkg (один раз, например в D:\Tools\vcpkg)
git clone https://github.com/microsoft/vcpkg.git D:\Tools\vcpkg
D:\Tools\vcpkg\bootstrap-vcpkg.bat
D:\Tools\vcpkg\vcpkg.exe install opencascade:x64-windows

# 3. Собрать C++ OCCT-экстрактор и скопировать его + DLL рядом с plinth.exe
cmake -B sidecar\occt-extract\build -S sidecar\occt-extract -DCMAKE_TOOLCHAIN_FILE=D:\Tools\vcpkg\scripts\buildsystems\vcpkg.cmake
cmake --build sidecar\occt-extract\build --config Release
Copy-Item sidecar\occt-extract\build\Release\occt-extract.exe target\debug\
Copy-Item D:\Tools\vcpkg\installed\x64-windows\bin\*.dll target\debug\
```

### 3. Проверки кода и тесты

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Структура репозитория

- `src/` — основное приложение на Rust (`ui/`, `render/`, `cad/`, `export/`, `project.rs`, `i18n.rs`, `updater.rs`).
- `sidecar/plinth-cad-import/` — Rust CLI-сайдкар, упаковывающий данные OCCT в `.pcache`.
- `sidecar/occt-extract/` — C++17 / CMake экстрактор STEP-моделей на OpenCascade.
- `locales/` — встроенные файлы локализации (`en.toml`, `ru.toml`).
- `.github/workflows/release.yml` — CI и автоматические релизы под Windows (ветка `main` и теги `v*`).
- `AGENTS.md` и `AGENTS/` — правила архитектуры, дизайн-токены ([`DESIGN.md`](AGENTS/DESIGN.md)), спецификация ([`SPEC.md`](AGENTS/SPEC.md)) и память проекта.

## Ветвление и коммиты

- `main` — только проверенный релизный код и теги `v*`.
- `dev` — основная ветка разработки.
- Коммиты оформляются в стиле **Conventional Commits** (`feat(...)`, `fix(...)`, `chore(...)`, `ci(...)`).
