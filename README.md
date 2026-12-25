# MyBoost

Настольная программа для Windows (Rust + egui): оптимизация и обслуживание системы. Требуются права администратора.

## Сборка

Rust установлен в `C:\Programki\Rust` (GNU-тулчейн).

- `build.cmd` — release-сборка; готовый файл копируется в `MyBoost.exe` в корне проекта. Перед сборкой закройте запущенный `MyBoost.exe`.
- Для отладки: `cargo build` / `cargo run` с переменными окружения из `build.cmd` (`RUSTUP_HOME`, `CARGO_HOME`, `PATH`).

## Тесты

```powershell
cargo test fixes::tests::
cargo test menu_order_tests::
```

Часть тестов твиков проверяет реальное состояние реестра машины.

## Структура

| Путь | Назначение |
|---|---|
| `src/main.rs` | Окно, `App`, страницы UI, сайдбар, окна применения и обновления |
| `src/fixes.rs` | Движок «Исправлений»: модели, проверки и применение, список/сортировка |
| `src/fixes_catalog.rs` | Сгенерированный каталог динамических исправлений из BoosterX |
| `src/tweaks.rs` | Каталог твиков и чтение/применение |
| `src/sys.rs` | Win32, реестр, службы, процессы, системная информация |
| `src/power.rs` | Схемы электропитания |
| `src/games.rs` | Игровые пресеты, cfg-файлы, store |
| `src/cleanup.rs` | Сканирование и очистка мусора |
| `src/uninstall.rs` | Удаление приложений |
| `src/update.rs` | Обновление через GitHub Releases |
| `src/widgets.rs` | Кастомные виджеты egui |
| `assets/` | Логотип, иконки, скрипты исправлений (`assets/fixes/`) |
| `dev/` | `mb_ui.ps1` (отладка UI), `make_icon.ps1` (сборка иконок) |
| `site/` | Отдельная статическая страница (`site/README.md`) |

## Релиз

1. Поднять версию в `Cargo.toml`.
2. Запустить `publish.cmd` (нужны `git` и авторизованный `gh`): сборка, коммит, push в `main`, GitHub Release `vX.Y.Z` с `MyBoost.exe`.
3. Приложение проверяет `releases/latest` репозитория `sakotta2007-cyber/MyBoost` (`src/update.rs`).

## Референс BoosterX

Разобранные данные BoosterX 2.4.2.4: `C:\Programki\BoosterX-REF` (декомпилированный код, ресурсы, локализация, `ru-ru.tsv`). Используется для переноса твиков/исправлений и генерации `src/fixes_catalog.rs`.
