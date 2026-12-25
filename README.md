# MyBoost — своя панель оптимизации Windows

Небольшая настольная программа на Rust + egui в духе BoosterX: тёмный графитовый интерфейс (`#111318` / `#181B22`, акцент `#5B6CFF`), кастомная строка заголовка, боковое меню с контурными иконками, карточки, всё на русском. Данные читаются локально, наружу ничего не отправляется.

- **Готовый exe:** `C:\Programki\MyBoost\MyBoost.exe` (~13,4 МБ, один файл, зависимостей нет)
- **Ярлык:** на рабочем столе — «MyBoost»
- **Исходники:** `C:\Programki\MyBoost\src\` (`main.rs` — интерфейс и страницы, `widgets.rs` — кастомные виджеты, `sys.rs` — Win32/реестр/службы, `tweaks.rs` — список твиков, `power.rs` — схемы электропитания, `games.rs` — раздел «Игры», `cleanup.rs` — каталог очистки, `uninstall.rs` — выпиливание приложений, `update.rs` — обновления)

## Что умеет

| Раздел | Возможности |
|---|---|
| **Главная** | Верхний ряд: карточки ЦП / ОЗУ / диска / системы с бейджами и спарклайнами ЦП/ОЗУ; бейдж диска показывает процент занятости (как у ЦП и ОЗУ). Средний ряд: слева компактный Donut Chart «Индекс оптимизации» (104 px), крупная кнопка **«УСКОРИТЬ СИСТЕМУ»** (в один клик применяет только безопасные твики из белого списка `BOOST_TWEAKS`, ничего не очищая; тост показывает итог) и ссылка **«Настроить твики (X/104)»**; справа «Состояние системы»: видеокарта, загрузка GPU (`nvidia-smi`, иначе WMI GPU Engine), план питания, процессы, службы, автозагрузка, свободная / кэшированная ОЗУ (`GetPerformanceInfo`), commit, кэши. Нижний ряд: одна широкая панель «Быстрая очистка» с иконкой, общим размером мусора, строкой `TEMP … • D3D … • NVIDIA …` и кнопкой «Очистить всё» |
| **Оптимизация** | Категории: «Все твики» (104), «Базовое» (18), «Кастомизация» (23), «Приватность» (37), «Безопасность» (5), «Разное» (8), «Задачи» (13), «Электропитание» (панель схем Windows). Вкладки «Панель Nvidia», «Фоновая активность» и «Устройства» убраны. В подробных категориях («Базовое», «Кастомизация», «Приватность», «Безопасность», «Разное», «Задачи») — единый стиль карточек: шапка категории с иконкой и счётчиком «Включено X из Y», карточки с иконкой, названием и кареткой сворачивания, предупреждающим значком, статусом и синим/красным тумблером (или выпадающим списком), описанием, «Подробным описанием» со ссылкой-копированием, кнопками «Включить принудительно» / «Отключить принудительно»; группы «Службы и фоновые процессы», «Игры и графика», «Планировщик и память», «Диск и файловая система», «Обслуживание и диагностика», «Контекстное меню», «Диагностика и отчеты Windows», «Dev-инструменты и CLI», «Планировщик и фоновые задания», «Системная приватность», «Разрешения приложений», «Базовая защита Windows», «Усиление защиты (VBS/UAC)», «Микрокод и CPU-митигации», «Сеть, фильтры и DRM», «Защитник Windows», «Сеть и мультимедиа», «Процессор и память», «Питание и устройства ввода», «Безопасность загрузки», «Системные задачи», «Диагностика и анализ», «Сеть и корпоративные функции», «Обслуживание системы». Блоков «РЕКОМЕНДАЦИЯ», панели профилей и плашки «Рекомендуется нажать Оптимальное» нет. В остальных категориях — компактные карточки. Тумблеры и выпадающие списки только выбирают новое состояние («Будет применено» / «Будет отключено»), а применяют выбранное по кнопке «Применить · N» внизу панели категорий: перед этим автоматически создаётся точка восстановления Windows, в мини-окне показывается прогресс, после — «Готово» либо «Перезагрузить ПК» / «Перезагрузить позже», если нужна перезагрузка. Кнопки «Включить принудительно» / «Отключить принудительно» применяют твик сразу, минуя очередь и без точки восстановления |
| **Исправления** | Отдельная вкладка в левом меню (иконка аптечки, между «Оптимизацией» и «Играми»): подвкладки **«Найденные · N»** (только реально найденные проблемы) и **«Все исправления · 21»**, фильтр по 6 категориям (Система, Безопасность, Обновления, Магазин, Игры, Сеть) и сортировка (по важности / названию / категории / сначала найденные). Перенесены все 22 статических встроенных исправления BoosterX (`WB...`): проверки, описание, строка «что найдено», подсказка «что будет сделано» и кнопка «Исправить» (применение в фоне, тост, автоперепроверка). Кнопка «Проверить снова» и общая «Обновить» пересканируют систему; если проблем нет — зелёная карточка «Проблем не найдено». Рецепты взяты из BoosterX 2.4.2.4 (`src/fixes.rs`, скрипты в `assets/fixes/`), опасные шаги заменены на безопасные аналоги (см. раздел «Исправления» ниже) |
| **Игры** | Отдельная вкладка в левом меню (иконка геймпада): плитки игр (Fortnite + добавленные игры + плитка «Добавить игру»), по клику — страница игры с пресетами графики, редактором cfg/ini, импортом/экспортом `.cfg`, применением в игру с бэкапом и откатом. Встроенный пресет Fortnite — «Мой Fortnite cfg» |
| **Диспетчер** | Три подвкладки в одном разделе: **Процессы** — все процессы (имя, PID, RAM, ЦП %, потоки, путь), поиск, обновление каждые 2 с, завершение с подтверждением; **Службы** — все службы Windows (состояние и тип запуска), поиск, фильтры (работают / остановлены / отключены), для выбранной службы: запустить/остановить, Авто / Вручную / Отключить; **Автозагрузка** — всё, что автоматически стартует с ПК: реестр `Run` и `RunOnce` (HKCU, HKLM, WOW6432Node) и политики `Explorer\Run`, папки «Автозагрузка» пользователя и системы (кнопка «Убрать»), включённые задачи планировщика с триггерами входа в систему / загрузки (кнопка «Отключить») и службы с типом запуска «Авто» (кнопка «Отключить») |
| **Инструменты** | Две подвкладки: **Очистка** — 22 пункта в 5 группах (Windows, Графика, Браузеры, Разработка, Приложения): размер каждой категории, правила (маска, возраст файлов, закрыть процессы), кнопки «Очистить» у карточки, группы и «Очистить всё»; план электропитания и блок «О программе» из «Инструментов» убраны. **Выпиливание** — все приложения ПК, разделённые на «Системные приложения» (встроенные UWP Windows) и «Обычные приложения» (программы из реестра Uninstall + пользовательские приложения Store), поиск, полное удаление с остатками и отчётом |

## Исправления (отдельная вкладка)

Вкладка «Исправления» (`src/fixes.rs` + `fixes_page` в `src/main.rs`) перенесена из BoosterX 2.4.2.4 (модуль Fixes): **все 22 статических встроенных исправления** (`WB...`) — в 21 карточке (два одинаковых `FixTemp.bat`: `WB25022503` и `WB0x80070005` объединены). Динамические пункты BoosterX, которые генерируются из его собственного каталога твиков (`WillBrake` → откат твиков BoosterX), не переносились: у MyBoost другой набор твиков.

**Подвкладки и сортировка:**

- Верхние подвкладки: **«Найденные · N»** (по умолчанию; только проблемы, у которых проверка вернула детали) и **«Все исправления · 21»** (весь каталог, включая профилактические).
- Ряд фильтров-категорий (чипы с иконками и счётчиком для текущей подвкладки): «Все категории», «Система», «Безопасность», «Обновления», «Магазин», «Игры», «Сеть». Повторный клик по активной категории сбрасывает фильтр.
- Справа выпадающий список **«Сортировка»**: «По важности» (по умолчанию), «По названию», «По категории», «Сначала найденные».
- Кнопка «Проверить снова» (и общая «Обновить») перезапускает `fixes::scan()` в фоне; при входе на вкладку и каждые 30 с, пока она открыта, тоже идёт перепроверка. После применения исправления — тост, пересканирование, обновление служб/системы.
- Карточка: иконка, название, метка категории, описание, строка статуса (жёлтая «найдено» с деталями / зелёная «Проверка пройдена» / голубая «Профилактическое исправление — доступно всегда»), подсказка «что будет сделано» и кнопка **«Исправить»** (тултип с кодом BoosterX). Применение — в фоне (`Msg::FixDone`), на время операции кнопки блокируются.

| id | Код BoosterX | Категория | Проверка («Найденные») | Что делает «Исправить» |
|---|---|---|---|---|
| `windows_update` | `WBUpdatesFull` | Обновления | `wuauserv`/`UsoSvc`/`WaaSMedicSvc` в `Start=4` или `NoAutoUpdate=1` | Отключённым службам — штатный запуск (wuauserv/WaaSMedicSvc/bits=3, UsoSvc/cryptsvc/dosvc=2), удаляются `NoAutoUpdate`/`AUOptions`/`AutoInstallMinorUpdates`/`NoAutoRebootWithLoggedOnUsers`, `ExcludeWUDriversInQualityUpdate`, паузы `UX\Settings`; включение задач обновлений через `Get-ScheduledTask | Enable-ScheduledTask`; запуск служб |
| `defender_restore` | `WBDefender` | Безопасность | `DisableAntiSpyware=1`, `DisableRealtimeMonitoring=1` или `WinDefend Start=4` | Запускает встроенный `assets/fixes/DefenderEnable.bat` (из BoosterX `Defender/enable.bat`: снимает политики Defender, возвращает службы/задачи/PolicyManager-значения, `Set-MpPreference`), прописывает `CoreLocation` |
| `security_health` | `WBDefenderFix` | Безопасность | `SecurityHealthService` не в автозапуске/отсутствует или нет `Run\SecurityHealth` | `SecurityHealthService` → автозапуск + запуск, `Run\SecurityHealth = %windir%\system32\SecurityHealthSystray.exe` (REG_EXPAND_SZ), `StartupApproved\Run\SecurityHealth`, `CoreLocation` |
| `uac_dragdrop` | `WBWindows11DragAndDrop` | Безопасность | Windows 11 (build ≥ 22000) и `EnableLUA=0` | `EnableLUA=1`, `luafv\Start=2` |
| `iso_mount` | `WBISOMounting` | Система | `ShellHWDetection Start≠2` | `ShellHWDetection` → автозапуск + запуск |
| `url_assoc` | `WBInternetShortCut` | Система | `.URL` не ведёт на `InternetShortcut` (HKCU-перекрытие или HKLM) | Значение по умолчанию `InternetShortcut` для `.URL` в HKLM и (если ключ есть) HKCU |
| `night_light` | `WBNightLightFix` | Система | `CDPSvc Start≠2` или `NcbService`/`KeyIso`/`TokenBroker` в `Start=4` | `CDPSvc` → автозапуск + запуск, отключённые вспомогательные → ручной запуск, `CDPUserSvc_*` → `Start=2`; CloudStore не трогается |
| `bluetooth_handsfree` | `WBBluetoothHandsFree` | Система | WMI `Win32_PnPEntity` содержит имена «Hands-Free»/«Handsfree» | Отключает эти PnP-устройства через `Invoke-CimMethod Disable` |
| `nvidia_drs` | `WBNvidia3DAccessError` | Система | есть драйвер NVIDIA (`nvlddmkm`/`nvapi64.dll`), но нет `%ProgramData%\NVIDIA Corporation\Drs` | Создаёт папку `Drs`, если её нет |
| `temp_permissions` | `WB25022503` / `WB0x80070005` | Система | нет (профилактическое) | `takeown /r /a` + `icacls` для `%SystemRoot%\Temp`: inheritance:e и полные права Administrators, SYSTEM, текущему пользователю (SID из `whoami /user`), Authenticated Users |
| `store_services` | `WBMicrosoftStoreInstall` | Магазин | любая из 15 служб Магазина (`allServices.json`, WillBrakeLoc = `WBMicrosoft Store`) в `Start=4` | Возвращает штатные типы запуска службам Магазина, безопасно восстанавливает Центр обновления, запускает `WSReset.exe -i` |
| `store_full_repair` | `WBMicrosoftStoreFullRepair` | Магазин | нет (профилактическое) | Запускает встроенный `assets/fixes/Repair-MicrosoftStore.ps1` с `-DeepRepair -SkipLaunchCheck -NoElevation` (код 0/3010 — успех, 3010 = нужна перезагрузка) |
| `store_install` | `WBMicrosoftStoreInstall` | Магазин | нет (профилактическое) | Службы Магазина + восстановление обновлений + `WSReset.exe -i` |
| `appx_fix` | `WBAppxIncorrect` | Магазин | нет (профилактическое) | Запускает встроенный `assets/fixes/appxfixer.ps1` от SYSTEM (временная задача планировщика, аргумент — `%LOCALAPPDATA%`, чтобы скрипт не спрашивал имя папки пользователя; таймаут 15 мин, прогресс — спиннер) |
| `vpn_services` | `WBWARP` | Сеть | любая из 8 служб VPN (`BFE`, `Dnscache`, `IKEEXT`, `PNRPsvc`, `PolicyAgent`, `RasMan`, `SstpSvc`, `WinHttpAutoProxySvc`) в `Start=4` | Возвращает штатные типы запуска, запускает автоматические |
| `vanguard_cfg` | `Vanguard requires CFG enabled (Valorant)` | Игры | есть служба `vgc`/`vgk`, но у `IFEO\vgc.exe` не те `MitigationOptions`/`EAFModules` | Пишет в `HKLM\...\Image File Execution Options\vgc.exe`: `MitigationOptions` (24 байта, `...00010000...`), `MitigationAuditOptions` (24 нуля), `EAFModules = ""` |
| `bluestacks_autostart` | `WBBlueStacks` | Игры | BlueStacks установлен, но запись в `Run\Disabled`, нет в `Run` или задача `BlueStacksHelper_nxt` отключена | Удаляет `Run\Disabled\electron.app.BlueStacks Services`, пишет `Run\... = <путь> --hidden`, включает задачу `BlueStacksHelper_nxt` |
| `wsl3` | `WBWSL3` | Игры | нет (профилактическое) | DISM: `VirtualMachinePlatform`, `Microsoft-Windows-Subsystem-Linux`, `Microsoft-Hyper-V-All/-Tools-All/...`, `HostGuardian`; `Enable-PnpDevice` для `ROOT\CompositeBus`, `umbus`, `vdrvroot`, `NdisVirtualBus`; нужна перезагрузка |
| `eac_vbs` | `WBPatchedWindowsLoaderEAC` | Безопасность | нет (профилактическое) | `DeviceGuard\EnableVirtualizationBasedSecurity = 1`, `DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity\Enabled = 1`; нужна перезагрузка |
| `mstsc` | `WBMSTSC` | Сеть | нет (профилактическое) | `Terminal Server\fDenyTSConnections = 0` (разрешаем RDP), `RDPDR`/`TermService`/`UmRdpService` → ручной запуск, запуск `TermService` и `UmRdpService`; DISM-компонент не используется (см. ниже) |
| `sfc_scan` | `WB0x80004002` | Система | нет (профилактическое) | `sfc.exe /scannow` (скрыто, в фоне; может идти 5–15 минут) |
| `night_light_reset` | `WBNightLightFix2` | Система | нет (профилактическое) | Записывает стандартные `Data`-блобы `BlueLightDefault.bat` в `HKCU\...\CloudStore\...\bluelightreduction*` (сбрасывает настройки ночного света) |

Чем отличается от BoosterX (простым языком):

- **UAC/Drag & Drop**: BoosterX `WBWindows11DragAndDrop` заодно ставит `PromptOnSecureDesktop=0` и `ConsentPromptBehaviorAdmin=0` — это отключает защищённый рабочий стол и запрос подтверждения UAC, ослабляя защиту. MyBoost включает только `EnableLUA=1` и `luafv=2`.
- **ISO**: BoosterX `WBISOMounting` после включения службы ещё переустанавливает устройство `ROOT\vdrvroot\0000` через `pnputil`. MyBoost ограничивается службой `ShellHWDetection`.
- **Центр обновления**: BoosterX `WBUpdatesFull` запускает огромный `Updates\enable.bat`: переименовывает системные `WaaSMedicSvc.dll`/`wuaueng.dll` в `_BAK` (и обратно), вызывает `regsvr32` для ~30 DLL (часть отсутствует на современных Windows), делает `netsh winsock reset` (сброс сети и прокси, нужна перезагрузка), меняет SDDL служб через `sc sdset`, чистит `SoftwareDistribution`/`Catroot2`. MyBoost возвращает только переключатели: тип запуска службам, снимает блокирующие политики/паузу, включает задачи планировщика и запускает службы.
- **`.url`**: BoosterX вызывает `cmd /c assoc .URL=InternetShortcut`; MyBoost пишет то же значение прямо в реестр — без запуска консоли.
- **Ночной свет**: BoosterX `WBNightLightFix` перезаписывает бинарные ключи `CloudStore\...\bluelightreduction*` захардкоженными блобами — сбрасывает настройки и зависит от версии Windows. MyBoost `night_light` только включает `CDPSvc` и вспомогательные службы; отдельный `night_light_reset` (`WBNightLightFix2`) вынесен как явный сброс к стандартным значениям.
- **NVIDIA**: BoosterX `WBNvidia3DAccessError` всегда делает `rmdir /s /q Drs` и `mkdir` — стирает профили 3D. MyBoost создаёт папку только если её нет.
- **Безопасность Windows**: BoosterX `WBDefenderFix` пишет реестр через `reg.exe`; MyBoost делает то же через WinAPI реестра, а `CoreLocation` прописывает только если папка версии реально существует.
- **TEMP**: BoosterX запускает `FixTemp.bat` через `cmd`; MyBoost выполняет те же `takeown`/`icacls` напрямую (SID пользователя берётся из `whoami /user`) и показывает замечания, если что-то не применилось.
- **Bluetooth**: BoosterX делает WMI-запрос и `InvokeMethod("Disable")`; MyBoost делает то же через `Get-CimInstance` + `Invoke-CimMethod Disable`.
- **Магазин/AppX**: скрипты `Repair-MicrosoftStore.ps1` и `appxfixer.ps1` взяты из BoosterX без изменений (`assets/fixes/`). `appxfixer.ps1` в оригинале требует SYSTEM и спрашивает имя папки пользователя через `Read-Host` (в фоне это зависло бы) — MyBoost запускает его от SYSTEM через временную задачу планировщика и передаёт `%LOCALAPPDATA%` аргументом, поэтому вопрос не задаётся. `Repair-MicrosoftStore.ps1` запускается от администратора (MyBoost уже с правами админа) с `-SkipLaunchCheck`, поэтому не открывает Магазин.
- **Store install**: BoosterX `WBMicrosoftStoreInstall` перед `WSReset.exe -i` запускает тот же агрессивный `Updates\enable.bat`; MyBoost использует безопасное восстановление Центра обновления.
- **RDP (WBMSTSC)**: BoosterX запускает `dism /Online /Enable-Feature /FeatureName:Microsoft-RemoteDesktopConnection` — но на Windows 10/11 Client такого компонента нет (проверено на этой машине: `dism /Get-FeatureInfo` вернул `0x800f080c`), то есть исправление BoosterX там просто падает. MyBoost включает удалённый рабочий стол штатным клиентским способом: `fDenyTSConnections = 0` в `HKLM\SYSTEM\CurrentControlSet\Control\Terminal Server` + службы `RDPDR`/`TermService`/`UmRdpService` в ручной запуск и запуск.
- **Общее**: в BoosterX большинство встроенных `WB...` показываются всегда (без проверки), а `WB25022503` и `WB0x80070005` — два одинаковых запуска `FixTemp.bat`. В MyBoost проверки есть у 11 исправлений (остальные — профилактические в «Все исправления»), дубль объединён. Динамические `WillBrake`-исправления BoosterX (автооткат его твиков) не переносились.

Проверка (что реально прогонялось):

- `cargo test fixes::tests::` — 5 тестов: `catalog_ids_unique_and_scan_runs` (уникальные id, категории, `find`, `scan()` на этой машине находит 5 проблем), `helpers_work` (hex-парсер, подписи типов запуска, встроенные ассеты), `filtering_and_sorting_work` (все 4 сортировки, фильтр по каждой категории, «Найденные»/«Все», синтетическая находка), `vanguard_cfg_roundtrip_when_safe` (реальная запись `REG_BINARY`/`REG_SZ` в изолированный ключ IFEO vgc.exe с последующим удалением — выполняется только если Vanguard не установлен), `system_script_runner_works` (реальный запуск PowerShell от SYSTEM через временную задачу с аргументом, содержащим пробел — тот же механизм, что у `appx_fix`).
- Синтаксис `Repair-MicrosoftStore.ps1` и `appxfixer.ps1` проверен `System.Management.Automation.Language.Parser` (0 ошибок); `Repair-MicrosoftStore.ps1 -DiagnoseOnly` реально запущен — скрипт отработал и записал отчёт (код 2 = Store на этой машине отсутствует/повреждён, это ожидаемо).
- `dism /Get-FeatureInfo` в режиме только чтения: все 10 компонентов WSL/Hyper-V доступны на этой Windows; `Microsoft-RemoteDesktopConnection` отсутствует → `mstsc` переделан на `fDenyTSConnections`.
- Проверено наличие всех внешних команд (`sfc`, `dism`, `WSReset`, `whoami`, `takeown`, `icacls`, `schtasks`, `powershell`, `cmd`, `sc`, `pnputil`), командлета `Enable-PnpDevice`, путей `C:\Program Files\WindowsApps` и `%LOCALAPPDATA%\Packages`.
- Приложение собрано (`cargo build --release` без предупреждений), запущено — окно создаётся.
- Тяжёлые/изменяющие систему `apply` (SFC, WSL3, установка/починка Store, appxfixer, включение Defender/RDP, смена прав TEMP) намеренно не запускались автоматически, чтобы не менять систему без нажатия кнопки; их зависимости и скрипты проверены отдельно. Остальные `apply` используют те же проверенные примитивы (`sc`, реестр, `run_hidden`/`run_status`).

## Кнопка «УСКОРИТЬ СИСТЕМУ» (BOOST)

Кнопка на «Главной» **только применяет твики — файлы, кэши и ОЗУ не очищает** (для очистки есть отдельная кнопка «Очистить всё» внизу «Главной»):

1. Применяет безопасные твики из белого списка `BOOST_TWEAKS` (`src/tweaks.rs`) — только бесполезные фоновые функции, реклама, телеметрия, диагностика и подобное. Уже применённые твики пропускаются; ошибки по отдельным твикам не прерывают остальные.
2. Показывает тост: сколько твиков применено (или что они уже применены), сколько не удалось применить и нужно ли перезагрузить ПК.

В белый список (51 твик) **не входят** обновления Windows и драйверов, Defender/AMSI/Автошифрование/Spectre v2/HDCP, индексация, SysMain, HAGS, группировка служб, Win32PrioritySeparation, права приложений, геолокация, синхронизация в облаке, языковые задачи, обслуживание HDD, TSX и WPBT — всё, что может сломать систему или нужные функции.

| Категория | Твики в BOOST |
|---|---|
| Базовое (7) | Автообновление карт, Автообновление приложений магазина, Оптимизация доставки, Работа UWP приложений в фоне, Ускорение запуска и фоновая работа Edge, Игровой режим, Диагностические события |
| Кастомизация (16) | Уменьшить визуальные эффекты, Прозрачность Windows, Сжатие фона рабочего стола, Результаты из интернета в Поиске, WebView2 для Поиска, Customer Experience, Рекомендуемые приложения в меню Пуск, Spotlight, Скрыть наиболее используемые приложения, Отслеживание недавно открытых документов, Ускорить запуск Windows, Сбор текстовых сообщений и рукописного ввода, Обратная связь при вводе, Запись действий, Лента активности, Доступ сайтов к списку языков |
| Приватность (15) | Службы телеметрии, CEIP/SQM, Телеметрия влияния приложения, Телеметрия в политике сбора данных, Телеметрия лицензии, Отчет об ошибках Windows (WER), Inventory Collector, Телеметрия Dot Net, Телеметрия PowerShell, Телеметрия веб-камеры, Задача оценки совместимости Microsoft Compatibility Appraiser, Обновление данных CEIP, Напоминание о приложениях для улучшения производительности, Задачи CEIP, Обратная связь Windows и диагностика |
| Задачи (9) | Задачи Windows Insider (Flighting), Карты и локация, Мобильная сеть, Авто-проверка производительности, Microsoft Store, Задачи для анализа, Задачи для диагностики, Удалённое управление, Обновление политики |
| Разное (4) | NetworkThrottlingIndex → 0xFFFFFFFF, SystemResponsiveness → 10%, LargeSystemCache → выкл., Power Throttling → вкл. |

- Проверки: `boost_set_is_safe` (все 51 твика существуют, типы целей совпадают, нет предупреждающих/опасных), `live_boost_roundtrip` (применяет все твики BOOST, проверяет целевые значения и возвращает исходные; запускается вручную), в UI проверено нажатие кнопки: тост «Система ускорена: применено безопасных твиков: 3», размеры TEMP/D3D/NVIDIA и кэш ОЗУ при этом не меняются.

## Твики (раздел «Оптимизация»)

### Единый стиль карточек (запомнить для новых твиков/категорий)

- Подробные категории («Базовое», «Кастомизация», «Приватность», «Безопасность») используют одну и ту же шапку: иконка в квадрате, название категории, справа «Включено X из Y».
- Все карточки во всех подробных категориях («Базовое», «Кастомизация», «Приватность», «Безопасность») по умолчанию свёрнуты: при открытии вкладки видны только их шапки, а описание, «Подробное описание» и кнопки появляются после клика по названию (каретка `CARET_DOWN` → `CARET_UP`).
- Карточка: иконка, название, каретка сворачивания (`CARET_UP`/`CARET_DOWN`), при необходимости жёлтый предупреждающий значок; справа статус и тумблер (синий с галочкой — применён, красный с крестиком — нет) либо выпадающий список для числовых значений; если пользователь переключил тумблер или выбрал значение, но ещё не нажал «Применить», рядом жёлтым пишется «Будет применено» или «Будет отключено», а тумблер/список показывают выбранное состояние; описание; чип «ПОДРОБНОЕ ОПИСАНИЕ» с раскрытием текста и иконка-ссылка (копирует описание); кнопки «Включить принудительно» / «Отключить принудительно» (у выпадающего списка их нет).
- Никаких блоков «РЕКОМЕНДАЦИЯ», панелей профилей, плашек-рекомендаций, REG-карточек и «Показать что меняет» — только карточки и заголовки групп.
- Заголовки групп — по названию первого твика группы (`BASIC_GROUPS`, `CUSTOM_GROUPS`, `PRIVACY_GROUPS`, `SECURITY_GROUPS` в `main.rs`).
- В остальных категориях и в «Все твики» — компактные карточки (`compact_tweak_card`).
- Очередь изменений и кнопка «Применить · N»: выбранные, но не применённые изменения хранятся в памяти приложения (ключ — название твика; переживают переключение категорий). Внизу панели категорий слева — кнопка «Применить · N» (неактивна, когда изменений нет) и «Сбросить выбор» с подписью «Изменений: N». Повторное переключение твика обратно к текущему состоянию убирает его из очереди. В режиме «Все твики» компактные карточки работают так же: тумблер показывает выбранное состояние, рядом — «Будет применено» / «Будет отключено».
- Применение: по кнопке «Применить» открывается мини-окно «Применение изменений». Сначала в фоне создаётся точка восстановления Windows (`Checkpoint-Computer -RestorePointType MODIFY_SETTINGS`, описание «MyBoost: перед применением твиков»; на время вызова снимается суточное ограничение `SystemRestorePointCreationFrequency`, затем возвращается прежнее значение). Если защита системы отключена или создать точку не удалось, в окне появляется жёлтое предупреждение с причиной, а твики всё равно применяются. Затем по очереди применяются твики с индикацией статуса каждого (ожидает / применяется / готово / ошибка) и полосой прогресса. После завершения: если среди успешно применённых есть твики с флагом `needs_reboot` (их 13: Автообновление карт, Работа UWP приложений в фоне, Индексация, SysMain, Драйвера диагностики, HAGS, Группировка служб (svchosts.exe), Обновление последнего доступа NTFS, Службы телеметрии, Отчет об ошибках Windows (WER), Spectre v2, HDCP, Отключение дефендера Windows — перезагрузка предлагается и при включении, и при выключении такого твика), показываются кнопки «Перезагрузить ПК» (перезагружает сразу, без доп. подтверждения) и «Перезагрузить позже» (закрывает окно); иначе — одна кнопка «Готово». Старый блок перезагрузки в сайдбаре, предупреждающий значок в рельсе, окно подтверждения перезагрузки и флаг `HKCU\Software\MyBoost\PendingReboot` удалены.
- Кнопки «Включить принудительно» / «Отключить принудительно» применяют твик сразу, минуя очередь и без точки восстановления: открывается то же мини-окно с одним пунктом, и если твику нужна перезагрузка — появляются те же кнопки перезагрузки.

### Категория «Базовое» — 18 твиков

Тумблер в карточке показывает состояние твика: синий с галочкой — применён, красный с крестиком — нет; если выбор ещё не применён, тумблер показывает выбранное состояние, а подпись справа заменяется на жёлтую «Будет применено» / «Будет отключено». Без выбранного изменения подпись отражает состояние самой функции («Отключено» у автообновлений и акселерации мыши, «Включено» у паузы обновлений, игрового режима и HAGS). У `Win32PrioritySeparation` вместо тумблера — выпадающий список (`По умолчанию (Hex 02)` / `Hex 1A`).

| Твик | Что делает | Куда пишет |
|---|---|---|
| Акселерация мыши | Убирает ускорение курсора: `MouseSpeed=0`, `MouseThreshold1=0`, `MouseThreshold2=0` и сразу применяет `SPI_SETMOUSE`; выкл. — `1 / 6 / 10` | `HKCU\Control Panel\Mouse` |
| Автообновление драйверов при запуске системы | Запрещает Windows Update искать драйверы: `SearchOrderConfig=0`, `ExcludeWUDriversInQualityUpdate=1`; выкл. — `1` и удаление политики | `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\DriverSearching`, `HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate` |
| Автообновление карт | Отключает службу `MapsBroker` (выкл. — авто + запуск) | служба |
| Автообновление приложений магазина | `AutoDownload=2` в политике и в Windows Update магазина; выкл. — удаление политики и `4` | `HKLM\SOFTWARE\Policies\Microsoft\WindowsStore`, `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsStore\WindowsUpdate` |
| Приостановить Обновления Windows | Записывает даты паузы на 5000 дней (`Pause*StartTime` / `Pause*EndTime`); выкл. — удаляет их | `HKLM\SOFTWARE\Microsoft\WindowsUpdate\UX\Settings` |
| Оптимизация доставки | `DODownloadMode=0` (только HTTP, без P2P); выкл. — удаление политики и `1` в конфиге | `HKLM\SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization`, `…\DeliveryOptimization\Config` |
| Работа UWP приложений в фоне | `GlobalUserDisabled=1`, `BackgroundAppGlobalToggle=0`, служба `embeddedmode` → `Start=4`; выкл. — `0 / 1` и `Start=3` | `HKCU\…\BackgroundAccessApplications`, `HKCU\…\Search`, ключ службы `embeddedmode` |
| Индексация | Отключает службу `WSearch` (выкл. — авто + запуск) | служба |
| SysMain (Prefetch, Superfetch...) | `EnablePrefetcher=0`, `EnableSuperfetch=0`, служба `SysMain` отключена; выкл. — `3 / 3`, авто + запуск | `…\Memory Management\PrefetchParameters`, служба `SysMain` |
| Драйвера диагностики | Отключает службы `DiagTrack`, `dmwappushservice`, `DPS`, `WdiServiceHost`, `WdiSystemHost`, `WerSvc` (отсутствующие пропускаются); выкл. — возвращает авто/вручную и запускает авто-службы | службы |
| Ускорение запуска и фоновая работа Edge | `StartupBoostEnabled=0`, `BackgroundModeEnabled=0`; выкл. — удаляет значения | `HKLM\SOFTWARE\Policies\Microsoft\Edge` |
| Игровой режим | `AutoGameModeEnabled=1`, `AllowAutoGameMode=1`; выкл. — `0` и удаление второго значения | `HKCU\Software\Microsoft\GameBar` |
| HAGS | `HwSchMode=2` (вкл.) / `1` (выкл.), нужна перезагрузка | `HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers` |
| Win32PrioritySeparation | Выпадающий список: `2` (Hex 02, по умолчанию) или `26` (Hex 1A — длинные фиксированные кванты с максимальным foreground boost); по умолчанию, если значения нет, показывается 2 | `HKLM\SYSTEM\CurrentControlSet\Control\PriorityControl` |
| Группировка служб (svchosts.exe) | Выборочно возвращает группировку 85 проверенных служб `svchost.exe`: в ключ каждой существующей службы из списка пишется `SvcHostSplitDisable=1`; при выключении значения удаляются. Службы Xbox, критические системные, безопасности и пользовательские службы не затрагиваются; глобальный `SvcHostSplitThresholdInKB` не меняется. Статус «Включено» (positive = true), нужна перезагрузка | `HKLM\SYSTEM\CurrentControlSet\Services\<Служба>` |
| Обновление последнего доступа NTFS | `NtfsDisableLastAccessUpdate = 0x80000001` (пользовательское управление, обновления отключены) / `0x80000002` (системное управление, штатное); нужна перезагрузка | `HKLM\SYSTEM\CurrentControlSet\Control\FileSystem` |
| Конвенция имен файлов 8.3 | `NtfsDisable8dot3NameCreation = 1` (отключить создание коротких имён) / `2` (управление по каждому тому, штатное) | `HKLM\SYSTEM\CurrentControlSet\Control\FileSystem` |
| Диагностические события | Отключает (`wevtutil sl <канал> /e:false`) и возвращает (`/e:true`) каналы `Microsoft-Windows-SleepStudy/Diagnostic`, `Microsoft-Windows-Kernel-Processor-Power/Diagnostic`, `Microsoft-Windows-UserModePowerService/Diagnostic`; состояние читается через `wevtutil gl` | журналы событий Windows |

Кнопки «Включить принудительно» / «Отключить принудительно» применяют или откатывают твик независимо от текущего состояния; каретка в заголовке сворачивает и разворачивает карточку.

### Категория «Кастомизация» — 23 твика

Карточки в том же едином стиле, что и «Базовое», но с собственной группой «Контекстное меню». У «Задержки появления контекстного меню» вместо тумблера — выпадающий список (20 / 0 / 400 мс).

| Твик | Что делает | Куда пишет |
|---|---|---|
| Уменьшить визуальные эффекты | `VisualFXSetting=3`, `TurnOffSPIAnimations=1`, `TaskbarAnimations=0`, `AlwaysHibernateThumbnails=0`, `MinAnimate="0"`, `ListviewAlphaSelect=0`, `EnableAeroPeek=0`, бинарные `UserPreferencesMask` и `ShellState`; выкл. — обратные значения | `HKCU\…\Explorer\VisualEffects`, `HKLM\…\Policies\Explorer`, `HKCU\…\Explorer\Advanced`, `HKCU\…\DWM`, `Control Panel\Desktop`, `Control Panel\Desktop\WindowMetrics`, `HKCU\…\Explorer` |
| Прозрачность Windows | `EnableTransparency=0`, `EnableBlurBehind=0` (отсутствие `EnableBlurBehind` тоже считается применённым); выкл. — `1` и `1` | `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize` |
| Сжатие фона рабочего стола | `JPEGImportQuality=100`; выкл. — удаление значения | `HKCU\Control Panel\Desktop` |
| Результаты из интернета в Поиске | 9 значений: `DisableSearchBoxSuggestions=1`, `BingSearchEnabled=0` (HKCU и HKLM), `DisableWebSearch=1`, `AllowIndexingEncryptedStoresOrItems=0`, `AlwaysUseAutoLangDetection=0`, `AllowSearchToUseLocation=0`, `ConnectedSearchUseWeb=0`, `AllowCloudSearch=0`; выкл. — удаление | `HKCU\…\Policies\Microsoft\Windows\Explorer`, `HKCU/HKLM\…\CurrentVersion\Search`, `HKLM\SOFTWARE\Policies\Microsoft\Windows\Windows Search` |
| WebView2 для Поиска | `EnabledState=2` для функции `37926450`; выкл. — удаление значения | `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\FeatureManagement\Overrides\37926450` |
| Customer Experience | `DisableWindowsConsumerFeatures=1`; выкл. — удаление | `HKLM\SOFTWARE\Policies\Microsoft\Windows\CloudContent` |
| Рекомендуемые приложения в меню Пуск | `SystemPaneSuggestionsEnabled=0` / `1` | `HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\ContentDeliveryManager` |
| Spotlight | 5 политик `DisableWindowsSpotlight*` / `DisableThirdPartySuggestions` = 1 + скрытие значка Spotlight `{2cc5ca98-…}` = 1; выкл. — удаление | `HKCU\SOFTWARE\Policies\Microsoft\Windows\CloudContent`, `HKCU\…\HideDesktopIcons\NewStartPanel` |
| Скрыть наиболее используемые приложения | `Start_TrackProgs=0` / `1` | `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced` |
| Dual Boot в контекстном меню | Создаёт подменю `HKCU\Software\Classes\DesktopBackground\Shell\MyBoostDualBoot` со списком записей BCD (`bcdedit /enum /v`); пункт запускает `MyBoost.exe --ctx-boot {id}` (`bcdedit /bootsequence`); выкл. — удаляет ключ | `HKCU\Software\Classes\DesktopBackground\Shell\MyBoostDualBoot` |
| Очистка кэша ОЗУ в контекстном меню | Пункт `MyBoostRamClean` → `MyBoost.exe --ctx-ram` (сброс standby list через `NtSetSystemInformation`) | `HKCU\Software\Classes\DesktopBackground\Shell\MyBoostRamClean` |
| Очистка мусора в контекстном меню | Пункт `MyBoostTempClean` → `MyBoost.exe --ctx-temp` (очистка `%TEMP%` пользователя) | `HKCU\Software\Classes\DesktopBackground\Shell\MyBoostTempClean` |
| Схема питания в контекстном меню | Подменю `MyBoostPower` с тремя стандартными схемами → `powercfg.exe /setactive <guid>` | `HKCU\Software\Classes\DesktopBackground\Shell\MyBoostPower` |
| Отслеживание недавно открытых документов | `Start_TrackDocs=0`; выкл. — удаление | `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced` |
| Задержка появления контекстного меню | `MenuShowDelay` (REG_SZ): 20 / 0 / 400 мс; выбор через выпадающий список | `HKCU\Control Panel\Desktop` |
| Ускорить запуск Windows | `StartupDelayInMSec=0`, `WaitForIdleState=0`; выкл. — удаление | `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Serialize` |
| Экран блокировки | `NoLockScreen=1` / `0` | `HKLM\SOFTWARE\Policies\Microsoft\Windows\Personalization` |
| Залипание клавиш | `StickyKeys\Flags="506"`, `Keyboard Response\Flags="122"`, `ToggleKeys\Flags="58"`; выкл. — `"510" / "126" / "62"` | `HKCU\Control Panel\Accessibility\…` |
| Сбор текстовых сообщений и рукописного ввода | 10 значений: `RestrictImplicitInkCollection=1`, `RestrictImplicitTextCollection=1`, `PreventHandwritingErrorReports=1`, `PreventHandwritingDataSharing=1` (HKCU + HKLM), `AllowInputPersonalization=0`, `HarvestContacts=0`; выкл. — удаление | `HKCU/HKLM\…\Policies\Microsoft\…\InputPersonalization`, `…\HandwritingErrorReports`, `…\TabletPC`, `HKCU\SOFTWARE\Microsoft\InputPersonalization\TrainedDataStore` |
| Обратная связь при вводе | `Enabled=0` для HKLM и HKCU; выкл. — удаление | `HKLM/HKCU\SOFTWARE\Microsoft\Input\TIPC` |
| Запись действий | `DisableUAR=1`; выкл. — удаление | `HKLM\SOFTWARE\Policies\Microsoft\Windows\AppCompat` |
| Лента активности | `EnableActivityFeed=0`; выкл. — удаление | `HKLM\SOFTWARE\Policies\Microsoft\Windows\System` |
| Доступ сайтов к списку языков | `HttpAcceptLanguageOptOut=1`; выкл. — удаление | `HKCU\Control Panel\International\User Profile` |

### Категория «Приватность» — 37 твиков

Карточки в том же едином стиле; пять групп: «Диагностика и отчеты Windows» (7), «Dev-инструменты и CLI» (2), «Планировщик и фоновые задания» (6), «Системная приватность» (3), «Разрешения приложений» (19). Все твики, кроме «Отказ от согласия на конфиденциальность Windows», имеют статус «Отключено» при применении (positive = false); «Отказ от согласия» показывает «Включено». Задачи планировщика читаются и переключаются через `schtasks` (`sys::task_disabled` / `sys::set_task_enabled`, кэш состояний на время до изменения), службы — через `Start` в реестре.

| Твик | Что делает | Куда пишет |
|---|---|---|
| Службы телеметрии | `Start=4` для `DiagTrack`, `diagsvc`, `dmwappushservice`, `diagnosticshub.standardcollector.service`; выкл. — `2 / 3 / 3 / 2` | ключи служб |
| CEIP/SQM | `CEIPEnable=0` (политика), `CEIPEnabled=0` / `1` | `HKLM\Software\Policies\Microsoft\SQMClient\Windows`, `…\UnattendSettings\SQMClient` |
| Телеметрия влияния приложения | `AITEnable=0`; выкл. — удаление | `HKLM\SOFTWARE\Policies\Microsoft\Windows\AppCompat` |
| Телеметрия в политике сбора данных | `DisableAllUploads=1`, `AllowTelemetry=0` (3 ветки, включая Wow6432Node), `LimitEnhancedDiagnosticDataWindowsAnalytics=0` (в `CurrentVersion\Policies\DataCollection`); выкл. — удаление | `…\DiagTrack\TestHooks`, `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\DataCollection`, `HKLM\SOFTWARE\Policies\Microsoft\Windows\DataCollection` |
| Телеметрия лицензии | `NoGenTicket=1`; выкл. — удаление | `HKLM\SOFTWARE\Policies\Microsoft\Windows NT\CurrentVersion\Software Protection Platform` |
| Отчет об ошибках Windows (WER) | 8 проверяемых значений WER (`Disabled=1`, `AutoApproveOSDumps=0` в двух ветках, `DefaultConsent=1/4`, `DefaultOverrideBehavior=1`, `DontSendAdditionalData=1`, `LoggingDisabled=1` в двух ветках), безымянное значение `"0"` (REG_SZ) в политике Consent (пишется/удаляется, но не проверяется), отключение задачи `QueueReporting` и служб `wersvc`, `wercplsupport` | `HKLM\SOFTWARE\Microsoft\Windows\Windows Error Reporting*`, `HKLM\SOFTWARE\Policies\Microsoft\Windows\Windows Error Reporting*`, службы, планировщик |
| Inventory Collector | `DisableInventory=1`; задачи `Device Information\Device` и `Device User` отключены | `HKLM\SOFTWARE\Policies\Microsoft\Windows\AppCompat`, планировщик |
| Телеметрия Dot Net | `DOTNET_CLI_TELEMETRY_OPTOUT="1"` + рассылка `WM_SETTINGCHANGE` | `HKCU\Environment` |
| Телеметрия PowerShell | `POWERSHELL_TELEMETRY_OPTOUT="1"` + рассылка `WM_SETTINGCHANGE` | `HKCU\Environment` |
| Телеметрия веб-камеры | Задача `Device Information\Device` отключена | планировщик |
| Задача оценки совместимости Microsoft Compatibility Appraiser | `Debugger="C:\Windows\System32\taskkill.exe /F /IM CompatTelRunner.exe"`; выкл. — удаление | `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\CompatTelRunner.exe` |
| Обновление данных CEIP | Задача `Application Experience\ProgramDataUpdater` отключена | планировщик |
| Напоминание о приложениях для улучшения производительности | Задача `Application Experience\StartupAppTask` отключена | планировщик |
| Задачи CEIP | Отключены `Autochk\Proxy`, `…\Consolidator`, `…\UsbCeip`, `…\KernelCeipTask` (отсутствующие пропускаются) | планировщик |
| Обратная связь Windows и диагностика | `NumberOfSIUFInPeriod=0`, удаление `PeriodInNanoSeconds`, `DoNotShowFeedbackNotifications=1` (2 ветки), задачи `DmClient` и `DmClientOnScenarioDownload` отключены | `HKCU\SOFTWARE\Microsoft\Siuf\Rules`, `…\Policies\DataCollection`, планировщик |
| Поставщик местоположения Windows | `DisableWindowsLocationProvider=1`, `DisableLocationScripting=1`, `DisableLocation=1`, `SensorPermissionState=0/1`, `SensorPermissionState="Deny"` | `HKLM\SOFTWARE\Policies\Microsoft\Windows\LocationAndSensors`, `…\Sensor\Overrides\{BFA794E4-…}`, `HKCU\…\DeviceAccess\Global\{BFA794E4-…}` |
| Синхронизация в облаке | 22 значения SettingSync: `Disable*SettingSync=2`, `Disable*SettingSyncUserOverride=1`, `DisableSyncOnPaidNetwork=1`, `SyncPolicy=5`, `Groups\Credentials\Enabled=0`, `Groups\Language\Enabled=0`; выкл. — удаление | `HKLM\SOFTWARE\Policies\Microsoft\Windows\SettingSync`, `HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\SettingSync*` |
| Отказ от согласия на конфиденциальность Windows | `AcceptedPrivacyPolicy=0` / `1` (positive = true) | `HKCU\SOFTWARE\Microsoft\Personalization\Settings` |
| Доступ приложений к местоположению | `ConsentStore\location\Value="Deny"` / `"Allow"`, `lfsvc\Service\Configuration\Status=0`, `LetAppsAccessLocation=2` | `HKLM\…\CapabilityAccessManager\ConsentStore\location`, ключ службы `lfsvc`, `HKLM\SOFTWARE\Policies\Microsoft\Windows\AppPrivacy` |
| Доступ приложений к информации об учетной записи | `ConsentStore\userAccountInformation\Value` Deny/Allow + `LetAppsAccessAccountInfo=2` | ConsentStore, AppPrivacy |
| Доступ приложений к данным о движении | `ConsentStore\activity\Value` Deny/Allow + `LetAppsAccessMotion=2` | ConsentStore, AppPrivacy |
| Доступ приложений к телефону | `LetAppsAccessPhone=2` | AppPrivacy |
| Доступ приложений к доверенным устройствам | `LetAppsAccessTrustedDevices=2` | AppPrivacy |
| Доступ приложений к синхронизации с устройствами | `LetAppsSyncWithDevices=2` | AppPrivacy |
| Доступ приложений к диагностической информации о других приложениях | `ConsentStore\appDiagnostics\Value` Deny/Allow + `LetAppsGetDiagnosticInfo=2` | ConsentStore, AppPrivacy |
| Доступ приложений к контактам | `ConsentStore\contacts\Value` Deny/Allow + `LetAppsAccessContacts=2` | ConsentStore, AppPrivacy |
| Доступ приложений к календарю | `ConsentStore\appointments\Value` Deny/Allow + `LetAppsAccessCalendar=2` | ConsentStore, AppPrivacy |
| Доступ приложений к журналу вызовов | `ConsentStore\phoneCallHistory\Value` Deny/Allow + `LetAppsAccessCallHistory=2` | ConsentStore, AppPrivacy |
| Доступ приложений к электронной почте | `ConsentStore\email\Value` Deny/Allow + `LetAppsAccessEmail=2` | ConsentStore, AppPrivacy |
| Доступ приложений к задачам | `ConsentStore\userDataTasks\Value` Deny/Allow + `LetAppsAccessTasks=2` | ConsentStore, AppPrivacy |
| Доступ приложений к сообщениям | `ConsentStore\chat\Value` Deny/Allow + `LetAppsAccessMessaging=2` | ConsentStore, AppPrivacy |
| Доступ приложений к радио | `ConsentStore\radios\Value` Deny/Allow + `LetAppsAccessRadios=2` | ConsentStore, AppPrivacy |
| Доступ приложений к устройствам Bluetooth | `ConsentStore\bluetoothSync\Value` Deny/Allow | ConsentStore |
| Доступ приложений к папке "Документы" | `ConsentStore\documentsLibrary\Value` Deny/Allow | ConsentStore |
| Доступ приложений к папке "Изображения" | `ConsentStore\picturesLibrary\Value` Deny/Allow | ConsentStore |
| Доступ приложений к папке "Видео" | `ConsentStore\videosLibrary\Value` Deny/Allow | ConsentStore |
| Доступ приложений к другой файловой системе | `ConsentStore\broadFileSystemAccess\Value` Deny/Allow | ConsentStore |

Во всех твиках «Разрешения приложений» при выключении значение `ConsentStore\…\Value` возвращается в `"Allow"`, а политики `LetApps*` удаляются (как и параметры по умолчанию).

### Категория «Безопасность» — 5 твиков

Карточки в том же едином стиле; пять групп по одному твику:

| Группа | Твик | Что делает | Куда пишет |
|---|---|---|---|
| Базовая защита Windows | AMSI | `AmsiEnable=0` — отключает интерфейс проверки скриптов антивирусом; выкл. — удаление значения. Статус «Отключено» при применении (positive = false) | `HKLM\SOFTWARE\Microsoft\Wbem` |
| Усиление защиты (VBS/UAC) | Автошифрование | `PreventDeviceEncryption=1` — запрещает автоматическое шифрование BitLocker; выкл. — удаление. Статус «Отключено» (positive = false) | `HKLM\SYSTEM\CurrentControlSet\Control\BitLocker` |
| Микрокод и CPU-митигации | Spectre v2 | Оставляет защиту Spectre v2 включённой: при применении удаляет `FeatureSettingsOverride` / `FeatureSettingsOverrideMask` (действуют значения Windows по умолчанию); выкл. — `Override=2`, `Mask=3` (митигация Spectre v2 отключена). Статус «Включено» (positive = true). Нужна перезагрузка ПК | `HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management` |
| Сеть, фильтры и DRM | HDCP | Для всех веток NVIDIA в классе дисплеев (`{4d36e968-…}\0000`, …) пишет `RMHdcpKeyEnable=0`, `RMHdcpEnable=0`; отключает службы Intel HDCP `cphs`, `cplspcon` (если есть). Выкл. — удаляет значения и возвращает службам тип запуска `3`. Статус «Отключено» (positive = false). Нужна перезагрузка ПК | `HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0000`, ключи служб `cphs`, `cplspcon` |
| Защитник Windows | Отключение дефендера Windows | Полное отключение Microsoft Defender через SYSTEM-скрипт (`run_ps_as_system`): `TamperProtection=0` в `…\Windows Defender\Features`; политики `DisableAntiSpyware=1`, `DisableRealtimeMonitoring=1`, `DisableBehaviorMonitoring=1`, `DisableIOAVProtection=1`; службы `WinDefend`, `WdBoot`, `WdFilter`, `WdNisDrv` → `Start=3`, `WdNisSvc`, `Sense`, `SecurityHealthService`, `wscsvc` → `Start=4`; задачи в `\Microsoft\Windows\Windows Defender\*` отключаются, службы останавливаются. Файлы Defender не удаляются. Выкл. — удаляет политики, возвращает `TamperProtection=5` и штатные `Start` (2/0/0/1/3/3/2/2), включает задачи. Статус «Отключено» (positive = false). Нужна перезагрузка ПК; если Windows не даёт снять Tamper Protection, в окне применения показывается ошибка | `HKLM\SOFTWARE\Policies\Microsoft\Windows Defender*`, `HKLM\SOFTWARE\Microsoft\Windows Defender\Features`, `HKLM\SYSTEM\CurrentControlSet\Services\*`, планировщик задач |

### Категория «Разное» — 8 твиков

Подробная категория в «Оптимизации» (иконка `DOTS_THREE`, счётчик 8). Группы: «Сеть и мультимедиа», «Процессор и память», «Питание и устройства ввода», «Безопасность загрузки» (`MISC_GROUPS`).

| Группа | Твик | Тип и значения | Куда пишет |
|---|---|---|---|
| Сеть и мультимедиа | NetworkThrottlingIndex | Выпадающий список (REG_DWORD): «По умолчанию (10)» или «Наилучшее (0xFFFFFFFF)»; по умолчанию 10 | `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile` → `NetworkThrottlingIndex` |
| Сеть и мультимедиа | SystemResponsiveness | Выпадающий список (REG_DWORD): «По умолчанию (20%)» или «Наилучшее (10%)»; по умолчанию 20 | `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile` → `SystemResponsiveness` |
| Процессор и память | TSX | Тумблер (`positive = false`): вкл. → `DisableTsx = 1` (TSX отключён, статус «Отключено»), выкл. → удалить значение (по умолчанию TSX включён) | `HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\kernel` → `DisableTsx` |
| Процессор и память | LargeSystemCache | Тумблер (`positive = true`): вкл. → `LargeSystemCache = 1`, выкл. → удалить значение (по умолчанию 0) | `HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management` → `LargeSystemCache` |
| Питание и устройства ввода | Power Throttling | Тумблер (`positive = true`): вкл. → удалить `PowerThrottlingOff` (функция включена), выкл. → `PowerThrottlingOff = 1` (отключена) | `HKLM\SYSTEM\CurrentControlSet\Control\Power\PowerThrottling` → `PowerThrottlingOff` |
| Питание и устройства ввода | MouseDataQueueSize | Выпадающий список (REG_DWORD): «По умолчанию (не задано)» — удалить значение, «Наилучшее (0x64)» — записать 100 | `HKLM\SYSTEM\CurrentControlSet\Services\mouclass\Parameters` → `MouseDataQueueSize` |
| Питание и устройства ввода | KeyboardDataQueueSize | Выпадающий список (REG_DWORD): «По умолчанию (не задано)» — удалить значение, «Наилучшее (0x64)» — записать 100 | `HKLM\SYSTEM\CurrentControlSet\Services\kbdclass\Parameters` → `KeyboardDataQueueSize` |
| Безопасность загрузки | Windows Platform Binary Table | Тумблер (`positive = true`): вкл. → удалить `DisableWpbtExecution` (WPBT разрешён), выкл. → `DisableWpbtExecution = 1` (запуск файлов прошивки запрещён) | `HKLM\SYSTEM\CurrentControlSet\Control\Session Manager` → `DisableWpbtExecution` |

- Все 8 твиков входят в «Все твики» и учитываются в индексе оптимизации; для выпадающих списков работают очередь «Применить», «Будет применено» / «Будет отключено» и сброс выбора.
- Проверка: юнит-тесты `misc_category_matches_reference` (состав и порядок) и `misc_tweaks_toggle_and_revert` (каждый твик реально переключается и возвращается в исходное состояние); в UI проверены отображение категории и групп, выпадающий список NetworkThrottlingIndex («Будет применено», «Применить · 1», «Сбросить выбор»), нижние карточки KeyboardDataQueueSize и Windows Platform Binary Table.

### Категория «Задачи» — 13 твиков

Отдельная подробная категория в «Оптимизации» (иконка `CHECK_SQUARE_OFFSET`, счётчик 13): наборы фоновых заданий планировщика Windows. Каждый твик — карточка в едином стиле подробных категорий (`positive = false`: при применении задачи отключаются, статус «Отключено»; выключение твика включает задачи обратно). Состояние читается через `sys::task_disabled` (кэш `schtasks /Query`), применение — через `sys::set_task_enabled`; отсутствующие в системе задачи пропускаются. Группы: «Системные задачи», «Диагностика и анализ», «Сеть и корпоративные функции», «Обслуживание системы» (`TASK_GROUPS`).

| Группа | Твик | Задачи планировщика |
|---|---|---|
| Системные задачи | Задачи Windows Insider (Flighting) | `Flighting\OneSettings\RefreshCache`, `Flighting\FeatureConfig\UsageDataFlushing`, `ReconcileFeatures`, `UsageDataReporting` |
| Системные задачи | Карты и локация | `Maps\MapsToastTask`, `Maps\MapsUpdateTask`, `Location\Notifications`, `Location\WindowsActionDialog` |
| Системные задачи | Мобильная сеть | `Mobile Broadband Accounts\MNO Metadata Parser` |
| Системные задачи | Установка и удаление языков | `International\Synchronize Language Settings`, `LanguageComponentsInstaller\Installation`, `ReconcileLanguageResources`, `Uninstallation`, `MUI\LPRemove` |
| Системные задачи | Синхронизация Microsoft | `SettingSync\BackgroundUploadTask`, `SettingSync\NetworkStateChangeTask` |
| Системные задачи | Microsoft Store | `PushToInstall\Registration`, `PushToInstall\LoginCheck` |
| Диагностика и анализ | Авто-определение прокси | `Autochk\Proxy` |
| Диагностика и анализ | Авто-проверка производительности | `Maintenance\WinSAT` |
| Диагностика и анализ | Задачи для анализа | `Power Efficiency Diagnostics\AnalyzeSystem`, `AppListBackup\Backup` |
| Диагностика и анализ | Задачи для диагностики | `Chkdsk\ProactiveScan`, `Diagnosis\RecommendedTroubleshootingScanner`, `Diagnosis\Scheduled`, `DiskDiagnostic\Microsoft-Windows-DiskDiagnosticDataCollector`, `DiskDiagnosticResolver`, `DiskFootprint\Diagnostics`, `DiskFootprint\StorageSense`, `MemoryDiagnostic\RunFullMemoryDiagnostic`, `ProcessMemoryDiagnosticEvents`, `Power Efficiency Diagnostics\AnalyzeSystem`, `BrokerInfrastructure\BgTaskRegistrationMaintenanceTask`, `ApplicationData\appuriverifierdaily`, `appuriverifierinstall`, `WindowsColorSystem\Calibration Loader` |
| Сеть и корпоративные функции | Удалённое управление | `RemoteAssistance\RemoteAssistanceTask` |
| Сеть и корпоративные функции | Обновление политики | `AD RMS Rights Policy Template Management (Automated)` и `(Manual)`, `User Profile Service\HiveUploadTask`, `Work Folders\Work Folders Logon Synchronization` |
| Обслуживание системы | Задачи, связанные с HDD | `Data Integrity Scan\Data Integrity Scan`, `Data Integrity Scan for Crash Recovery`, `Data Integrity Check And Scan`, `Defrag\ScheduledDefrag` |

- Все пути — в ветке `\Microsoft\Windows\…`; подробное описание каждого твика перечисляет задачи и объясняет, за что они отвечают.
- Защищённые системные задачи (например, `SettingSync\BackgroundUploadTask` на Windows 10/11 не включается даже от администратора) не считаются ошибкой набора, если остальные его задачи перешли в целевое состояние; приложение показывает статус по фактическому состоянию задач.
- Живая проверка всех 13 наборов (включение → отключение → возврат исходного состояния каждой задачи): `cargo test --release live_tasks_category_roundtrip -- --ignored --nocapture` (на этом ПК найдено 45 из 45 задач, тест прошёл).

### Категория «Электропитание»

Отдельная панель в «Оптимизации» (не твики, в счётчик 104 не входит; иконка — батарея с молнией в списке категорий, счётчик показывает число схем):

- **Список схем Windows** (`powercfg` / WMI `Win32_PowerPlan`, названия читаются в UTF-8): у каждой строки название, синяя кнопка **«Выбрать»** (`powercfg /setactive <GUID>`) и красная **«Удалить»** (`powercfg /delete <GUID>`); у активной схемы дополнительно синяя подпись «Активная схема».
- Активную схему удалить нельзя — при нажатии «Удалить» показывается тост «Нельзя удалить активную схему — сначала выберите другую»; единственную схему тоже нельзя удалить. После выбора/удаления/импорта список перечитывается, а «План питания» на «Главной» обновляется.
- **«Схемы питания для импорта»**: 4 строки с иконкой батареи, названием и кареткой (клик по названию раскрывает описание) и кнопкой **«Импорт»**: «Максимальная производительность» (`e9a42b02-d5df-448d-aa00-03f14749eb61`), «Высокая производительность» (`8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c`), «Сбалансированная» (`381b4222-f694-41f0-9685-ff5bb260df2e`), «Экономия энергии» (`a1841308-3541-4fab-bc81-f71556f20b4a`).
- **Импорт работает всегда — даже если стандартная схема удалена из Windows.** В exe вшиты шаблоны `.pow` (`assets/power/ultimate.pow`, `high.pow`, `balanced.pow`, `saver.pow`, формат `powercfg /export`). По кнопке «Импорт» шаблон записывается во временный файл и выполняется `powercfg /import <файл> <новый GUID>` (GUID генерируется в `power::new_guid`): создаётся новый экземпляр схемы со стандартными настройками. Поэтому один шаблон можно импортировать сколько угодно раз, а удалённую стандартную схему можно вернуть той же кнопкой. Раньше использовался `powercfg /duplicatescheme`, который не работает, если оригинальная схема удалена (Windows удаляет её шаблон из реестра, и `duplicatescheme` отвечает «Схемы электропитания, подгруппы или определенной настройки не существует»).
- Все операции идут в фоне (`power.rs`), на время действия кнопки блокируются; ошибки Windows показываются тостом. Категория добавлена в `TWEAK_CATS` как `Электропитание`.

### Категории

В списке слева восемь пунктов: «Все твики» (104), «Базовое» (18), «Кастомизация» (23), «Приватность» (37), «Безопасность» (5), «Разное» (8), «Задачи» (13) и «Электропитание» (число схем Windows). Каждый твик относится ровно к одной категории; вкладки «Панель Nvidia», «Фоновая активность» и «Устройства» удалены (акселерация мыши, индексация, SysMain и HAGS теперь только в «Базовом»).

### Режимы командной строки (для контекстного меню)

`MyBoost.exe` понимает служебные аргументы и в этом случае работает без GUI:

- `--ctx-ram` — сбросить список ожидания (кэш ОЗУ);
- `--ctx-temp` — очистить временные файлы пользователя (`--dir <путь>` — другая папка);
- `--ctx-boot {guid} "Имя"` — выбрать запись BCD для следующей загрузки (`bcdedit /bootsequence`);
- `--no-ui` — не показывать окно с результатом (используется в автотестах).

При запуске из контекстного меню без прав администратора `require_admin` перезапускает процесс с UAC, сохраняя аргументы.

Очистка удаляет **содержимое** папок (сами папки остаются), занятые файлы пропускаются и считаются в отчёте.

## Игры (отдельная вкладка слева)

Пункт **«Игры»** с иконкой геймпада находится в левом меню между «Оптимизацией» и «Диспетчером» (не внутри «Оптимизации»).

- **Экран плиток**: крупные плитки игр в стиле приложения — встроенный **Fortnite** (статус «Конфиг найден / не найден», число пресетов), добавленные пользователем игры и плитка **«Добавить игру»**. Кнопка «Найти конфиги» пересканирует пути и процессы.
- **Страница игры** (открывается кликом по плитке, сверху кнопка «Все игры»):
  - шапка с иконкой, названием, путём к конфигу, кнопками «Указать путь», «Открыть папку» и (для своих игр) «Удалить игру»;
  - предупреждение **«Fortnite запущена — закройте игру перед применением настроек»**, если найден процесс `FortniteClient-Win64-Shipping` / `FortniteClient-Win64-Shipping_EAC` / `FortniteLauncher` (кнопка «Применить в игру» блокируется);
  - слева — список **пресетов** (встроенные + «мои»), кнопка «Сохранить как мой пресет», у своих пресетов — удаление крестиком; счётчик бэкапов и имя последнего;
  - справа — вкладки файлов (`Engine.ini` / `GameUserSettings.ini` для Fortnite, «Файл конфига» у своей игры), редактор текста, кнопки «Импорт .cfg» (системный диалог открытия), «Экспорт .cfg» (системный диалог сохранения), «Применить в игру» и «Откатить последний бэкап».
- **Встроенный пресет Fortnite «Мой Fortnite cfg»** (вшит в exe: `assets/games/fortnite_engine.ini` + `fortnite_gameusersettings.ini`):
  - `Engine.ini` — твой блок `[SystemSettings]` (FPS/задержка, пост-обработка, тени/свет/отражения, стриминг текстур и т.д.) — при применении секция `[SystemSettings]` заменяется целиком, остальные секции `Engine.ini` не трогаются;
  - `GameUserSettings.ini` — только ключи графики из твоего конфига (`bUseVSync=False`, `ResolutionSizeX/Y=1920/1080`, `FullscreenMode=0`, `FrameRateLimit=177.000000`, `bMotionBlur=False`, `FortAntiAliasingMethod=Disabled`, `TemporalSuperResolutionQuality=Custom`, `DLSSQuality=2`, `XeSSQuality=2`, `bUseNanite=False`, `LowInputLatencyModeIsEnabled=True`, `[ScalabilityGroups]` с `ViewDistance=1`, `Landscape=2`, остальные 0 и др.) — обновляются только эти ключи, остальные данные (аккаунт, звук, чат, HUD) сохраняются.
- **Свои игры**: «Добавить игру» → название + файл конфига (`.cfg` / `.ini` / `.txt`, можно выбрать через «Обзор…»); для своей игры применением записывается весь текст редактора в файл. Удаление игры из MyBoost не трогает файлы на диске.
- **Бэкапы**: перед каждым применением существующие файлы копируются в `%APPDATA%\MyBoost\backups\games\<id игры>\<дата>_<время>\` вместе с `manifest.txt`; хранятся последние 10 бэкапов на игру. «Откатить последний бэкап» восстанавливает файлы байт-в-байт (а созданные с нуля — удаляет). При ошибке записи откат выполняется автоматически.
- **Хранилище**: пользовательские игры, пресеты и ручные пути — в `%APPDATA%\MyBoost\games.json`.
- **Тесты** (`src/games.rs`): слияние секций `Engine.ini`, слияние ключей `GameUserSettings.ini` с сохранением чужих ключей, встроенный пресет, добавление/удаление пресетов и игр, применение и откат на временной копии реальных файлов Fortnite. Проверено в UI: плитки, страница Fortnite (обе вкладки), сохранение/удаление своего пресета, «Применить в игру» (бэкап и откат вернули исходные SHA-256 файлов), предупреждение при запущенной игре, окна «Добавить игру» и «Указать путь», добавление/удаление своей игры.

## Очистка (Инструменты → Очистка)

Подвкладка «Очистка» (`cleanup.rs`) устроена как каталог BoosterX: при открытии и по кнопке «Обновить»/«Сканировать» в фоне считается размер каждой категории, а карточки показывают правила и список путей с размерами. План электропитания из «Инструментов» убран (схема питания осталась в «Кастомизации» — «Схема питания в контекстном меню»), блок «О программе» тоже.

| Группа | Пункт | Пути | Правила |
|---|---|---|---|
| Windows | Очистка следов активности | `%APPDATA%\Microsoft\Windows\Recent` | все файлы, рекурсивно; в шапке — количество файлов |
| Windows | Временные файлы | `%TEMP%`, `C:\Windows\Temp`, `…\ServiceProfiles\NetworkService\AppData\Local\Temp` | маска `*`, старше 1 дня |
| Windows | Кэш эскизов | `%LOCALAPPDATA%\Microsoft\Windows\Explorer` | `thumbcache_*.db\|iconcache_*.db`, без вложенных папок |
| Windows | Кэш Windows Update | `C:\Windows\SoftwareDistribution\Download` | маска `*`; службы `wuauserv` и `bits` останавливаются и возвращаются в исходное состояние (отключённые не включаются) |
| Windows | Удалённые UWP-приложения | `…\WindowsApps\Deleted`, `…\WindowsApps\DeletedAllUserPackages` | маска `*`; перед удалением снимаются ограничения ACL (`takeown` + `icacls`), пустые каталоги пакетов убираются |
| Windows | Файлы журнала установок | `C:\Windows\Panther`, `…\Logs\MoSetup`, `…\setuplog.txt`, `…\winnt32.log` | `*.log\|*.etl\|*.old\|setuplog.txt\|winnt32.log`, старше 14 дней |
| Windows | Журналы Microsoft Defender | `%ProgramData%\Microsoft\Windows Defender\Support`, `…\LocalCopy` | `*.log\|*.etl\|*.tmp`, старше 7 дней |
| Windows | Отчёты об ошибках и дампы | `%LOCALAPPDATA%\CrashDumps`, `%ProgramData%\…\WER\ReportArchive/ReportQueue/Temp`, `C:\Windows\LiveKernelReports`, `C:\Windows\Minidump` | `*.dmp\|*.hdmp\|*.mdmp\|*.wer\|*.xml\|*.tmp`, старше 7 дней |
| Windows | Файлы базы данных программы просмотра диагностических данных | `%ProgramData%\Microsoft\Diagnosis\EventTranscript` | маска `*`, старше 7 дней |
| Windows | Старые файлы ChkDsk | каталоги `found.*` в корнях фиксированных дисков | `*.chk`, старше 30 дней |
| Графика | DirectX Shader Cache | `%LOCALAPPDATA%\D3DSCache`, `NVIDIA\DXCache/GLCache/ComputeCache`, `AMD\DxCache/GLCache/VkCache`, `Intel\GfxCache/ShaderCache` | маска `*`, риск высокий (жёлтый предупреждающий значок) |
| Графика | Кэш, загрузки и журналы NVIDIA | `NVIDIA Corporation\NVIDIA App\CefCache`, `NVIDIA Share\CefCache`, `GfSDK\CrashDumps`, `%ProgramData%\NVIDIA Corporation\Downloader`, `GeForce Experience\Update`, `NvTelemetry` | маска `*`, старше 7 дней; блокируется запущенными NVIDIA app / NVIDIA Share / NVIDIA Web Helper |
| Браузеры | Кэш Google Chrome, Microsoft Edge, Brave, Vivaldi и Opera, Mozilla Firefox | `Cache`, `Code Cache`, `GPUCache`, `GrShaderCache`, `ShaderCache`, `GraphiteDawnCache`, `DawnCache`, `DawnGraphiteCache`, `Crashpad\reports` во всех профилях Chromium; `Cache`, `Code Cache`, `GPUCache` в Opera Stable / Opera GX Stable; `cache2`, `startupCache`, `thumbnails` во всех профилях Firefox + `Crash Reports\pending` | маска `*`; история, cookies, пароли и сессии не затрагиваются; запущенный браузер блокирует очистку (в карточке жёлтое предупреждение) |
| Разработка | Кэш Visual Studio | `%LOCALAPPDATA%\Microsoft\VisualStudio\*\ComponentModelCache/ImageLibrary/SettingsLogs`, `%TEMP%\VSFeedback*` | маска `*`, старше 3 дней; блокируется `devenv`, `ServiceHub.Host.dotnet.x64`, `ServiceHub.IdentityHost` |
| Разработка | Временный кэш NuGet | `%LOCALAPPDATA%\NuGet\v3-cache`, `%TEMP%\NuGetScratch`, `%TEMP%\NuGet` | маска `*`, старше 7 дней |
| Разработка | Кэш npm, Yarn и pnpm | `%LOCALAPPDATA%\npm-cache`, `Yarn\Cache`, `pnpm-cache` | маска `*`, старше 14 дней |
| Разработка | Диагностические файлы .NET | `%LOCALAPPDATA%\Microsoft\CLR_v4.0\UsageLogs`, `%USERPROFILE%\.dotnet\TelemetryStorageService` | `*.log\|*.json\|*.tmp`, старше 14 дней; блокируется `dotnet`, `devenv` |
| Приложения | Остатки UWP | каталоги пакетов в `C:\Program Files\WindowsApps`, для которых нет установленного или провижиненного приложения (сверка по имени пакета через `Get-AppxPackage -AllUsers` и `Get-AppxProvisionedPackage`) | удаляются целиком после снятия ограничений ACL; служебные каталоги и не-пакетные имена игнорируются; при ошибке PowerShell список считается пустым |

- Удаление общее для всех файловых пунктов: остаются только файлы, подходящие под маску и возраст; занятые файлы пропускаются и учитываются в отчёте. Пустые подкаталоги не удаляются (кроме каталогов пакетов в `WindowsApps`).
- Все карточки очистки по умолчанию свёрнуты: при открытии видны только иконка, название с кареткой вниз, размер и кнопка «Очистить». Клик по названию разворачивает карточку — появляются описание, цветная метка риска, строка правил, при необходимости «Закрыть перед очисткой: …» или жёлтое «Запущено: … — закройте перед очисткой», и блок путей с размерами; повторный клик сворачивает обратно.
- Кнопка «Очистить» есть у карточки, у заголовка группы (чистит все пункты группы) и «Очистить всё» вверху. Во время очистки кнопки блокируются, вверху показывается «Очистка: …», после завершения — тост с освобождённым объёмом/пропущенными файлами, а размеры пересчитываются.
- Быстрая очистка на «Главной» (TEMP / D3DSCache / NVIDIA DXCache) осталась прежней и использует старую функцию `sys::clean_dir`.

## Выпиливание приложений (Инструменты → Выпиливание)

- **Сбор списка** (`uninstall::collect_apps`): Win32-программы из `HKLM/HKCU\…\Uninstall` (64/32-бит, скрытые `SystemComponent`, обновления и записи без деинсталлятора отбрасываются) + съёмные UWP-пакеты из `Get-AppxPackage` (фреймворки и защищённые системой пакеты с `NonRemovable=True` не показываются). Встроенные (провижиненные) UWP-приложения попадают в раздел «Системные приложения», остальные программы и пользовательские приложения Store — в «Обычные приложения».
- **Удаление UWP**: `Remove-AppxPackage -Package <FullName> -AllUsers` (с откатом на текущего пользователя) + `Remove-AppxProvisionedPackage -Online`, затем удаляется папка данных `%LOCALAPPDATA%\Packages\<PackageFamilyName>`.
- **Удаление Win32**: сначала запускается штатный деинсталлятор (`QuietUninstallString` тихо, `MsiExec` → `msiexec /x {GUID} /qn /norestart`, иначе `UninstallString`). Удаление подтверждается исчезновением записи из реестра Uninstall; если программа осталась (отмена/ошибка) — очистка остатков не выполняется. После успешного удаления чистятся: папка установки (`InstallLocation`), папки в `%LOCALAPPDATA%`, `%APPDATA%`, `%PROGRAMDATA%`, `Program Files`, `Program Files (x86)` с именем приложения (полное имя, имя без версии, первые два слова, последнее слово; общие с другими установленными приложениями имена и служебные слова вроде Microsoft/Windows/NVIDIA игнорируются), ярлыки в меню «Пуск» и на рабочем столе, ключи `HKCU/HKLM\Software\<имя>`, `HKLM\SOFTWARE\WOW6432Node\<имя>` и `…\<Издатель>\<имя>`, службы и задачи планировщика, чьи исполняемые файлы лежат в удалённых папках. Каталоги защищены проверкой `is_safe_dir` (не корни дисков, не `Windows`, не `Common Files` и т.п.).
- **Результат** каждого удаления показывается в окне «Результат выпиливания» (что запущено, какие папки/ярлыки/ключи/службы/задачи удалены или не удалось удалить).

## Интерфейс и виджеты

Вся кастомная графика собрана в `src/widgets.rs` и рисуется напрямую через `egui::Painter` (без `egui_plot` и других тяжёлых зависимостей):

| Что | Где | Как сделано |
|---|---|---|
| **Кастомный title bar** без системных декораций | `widgets::title_bar` | `ViewportBuilder::with_decorations(false)`; слева логотип MyBoost (текстура из `assets/logo_128.rgba`), название, версия и иконка текущего раздела; перетаскивание за свободную часть панели через `ViewportCommand::StartDrag`, двойной клик — развернуть/восстановить, кнопки «Свернуть» / «Развернуть-Восстановить» / «Закрыть» (`Minimized`, `Maximized`, `Close`). Невидимые ручки изменения размера по краям и углам (`widgets::window_resize_handles`, `ViewportCommand::BeginResize`) |
| **Donut Chart** «Индекс оптимизации» | `widgets::donut_chart` | Фоновая дорожка-кольцо, градиентная дуга (`Mesh` с плавным переходом цвета `#5B6CFF → #3B82F6` + мягкое свечение), скруглённые торцы, крупное число, подпись `/ 100` и статус по центру. Заполнение анимируется через `Context::animate_value_with_time` |
| **Спарклайны** ЦП и ОЗУ | `widgets::sparkline` | История `VecDeque<f64>` ровно на 60 точек (`HISTORY_LEN`), обновление каждые 2 с; сглаженная кривая Catmull-Rom с полупрозрачной градиентной заливкой, свечением и маркером последнего значения. Без осей, сетки и зума |
| **Анимированный Toggle Switch** | `widgets::toggle_switch` | Кастомный переключатель 46×26: бегунок и цвет трека плавно едут через `Context::animate_bool`, есть hover-подсветка, фокусная обводка и переключение с клавиатуры (Space / Enter) |
| **Toggle Switch для подробных карточек** | `widgets::toggle_switch_checked` | Вариант переключателя как в BoosterX: включён — синяя дорожка и галочка в бегунке, выключен — красная дорожка и крестик; используется в подробных карточках «Базового», «Кастомизации» и «Приватности» |
| **Чипы и выпадающий список** | `chip_button`, `force_pill`, `icon_link` (`main.rs`), `egui::ComboBox` | Чип «Подробное описание» с кареткой, кнопки принудительного переключения, иконка-ссылка и список значений для задержки контекстного меню |
| **Контурные иконки** | `egui_phosphor::regular::*`, `widgets::icon_font` | Шрифт Phosphor Regular (`egui-phosphor`) вшит в exe: иконки в сайдбаре (вместо точек), заголовке, карточках, кнопках и пустом состоянии |
| **Полоса прокрутки** | `setup_style` (`main.rs`) | На основе `ScrollStyle::thin()`: светло-серый ползунок на тёмном фоне, 9 px в покое и плавно расширяется до 14 px при наведении на полосу; под неё заранее зарезервирована полоса 14 px (`floating_allocated_width = bar_width`), поэтому она не перекрывает карточки, тумблеры и кнопки |
| **Сворачиваемая панель слева** | `sidebar_rail`, `sidebar_overlay`, `sidebar_rail_button`, `sidebar_overlay_item`, `sidebar_footer` (`main.rs`) | В обычном состоянии — узкий рельс 64 px с иконками разделов и индикатором прав; при наведении курсора рельс плавно расширяется вправо (`animate_bool_with_time`) до 236 px: кнопки, иконки и нижний индикатор прав остаются на тех же местах, что и в свёрнутом виде (выделение вытягивается вправо), а справа от иконок появляются подписи разделов и «Права администратора»; логотип MyBoost — в шапке окна; при уходе курсора панель сворачивается обратно. Блок перезагрузки в сайдбаре убран — перезагрузка предлагается в окне применения изменений |

Стиль задаётся в `setup_style` (`src/main.rs`) через `Context::set_theme(ThemePreference::Dark)` и `set_style_of(Theme::Dark, …)`; шрифты — в `setup_fonts`: Segoe UI / Segoe UI Bold / Consolas из `C:\Windows\Fonts` + `egui_phosphor::add_to_fonts(&mut fonts, Variant::Regular)`.

## Зависимости

| Крейт | Версия | Назначение |
|---|---|---|
| `eframe` | 0.38.1 (`glow`, `default_fonts`) | окно, OpenGL-рендер, цикл событий |
| `egui` | 0.38.1 | интерфейс и виджеты |
| `egui-phosphor` | 0.15.0 | иконочный шрифт Phosphor Regular |
| `winreg` | 0.52 | чтение/запись реестра |
| `serde_json` | 1 | разбор JSON от GitHub API и PowerShell (`Get-CimInstance`) |
| `windows-sys` | 0.59 | Win32 API: процессы, память, диск, `GetSystemTimes` (загрузка ЦП), права администратора, привилегии токена, `MessageBoxW`, `SystemParametersInfoW` |

Встроенный обновлятор (`src/update.rs`) не добавляет крейтов: для HTTPS используется системный `curl.exe` (есть в Windows 10 1803+ и Windows 11), для проверки SHA-256 — `certutil.exe`.

## Обновления через GitHub Releases

MyBoost умеет проверять и устанавливать обновления прямо из приложения:

- при запуске в фоне запрашивается последний релиз GitHub (`GET /repos/{owner}/{repo}/releases/latest`), без запроса ничего не скачивается;
- если новая версия новее текущей (`version` из `Cargo.toml`), на «Главной» появляется плашка «Доступно обновление», а внизу слева у пункта **«Обновления»** — жёлтая точка и синяя подложка;
- пункт «Обновления» в сайдбаре (и кнопка «Обновить» на плашке) открывает окно «Обновления MyBoost»: текущая версия, список изменений релиза, кнопки «Проверить обновления», «Скачать и установить» и ссылка на релиз;
- **«Скачать и установить»**: exe скачивается в `%TEMP%\MyBoost-update-<версия>.exe` с индикатором прогресса, проверяется размер (и SHA-256, если GitHub вернул поле `digest`), затем запускается помощник обновления — копия текущего exe с аргументом `--apply-update`. Приложение закрывается, помощник ждёт выхода процесса, переименовывает старый exe в `MyBoost.exe.old`, кладёт на его место новый и запускает MyBoost заново. После обновления показывается тост «MyBoost обновлён до версии X», а `MyBoost.exe.old` удаляется при следующем старте;
- если закрыть окно во время загрузки, приложение не перезапустится неожиданно: после догрузки в окне останется кнопка «Установить и перезапустить»;
- при ошибке (нет сети, нет релизов, лимит GitHub API, не совпала контрольная сумма, файл занят) текст ошибки показывается в окне обновлений; при ошибке подмены exe помощник возвращает старую версию и запускает её с тостом «Не удалось установить обновление: …».

### Как публиковать обновления

1. Репозиторий на GitHub: `sakotta2007-cyber/MyBoost` (уже прописан в `GITHUB_OWNER` / `GITHUB_REPO` в `src/update.rs`; если репозиторий переименован или создан под другим аккаунтом — поправьте эти константы). Репозиторий должен быть **публичным**: приватные релизы без токена не скачиваются.
2. Поднимите `version` в `Cargo.toml`, например `0.1.0` → `0.2.0` (версия в шапке окна берётся оттуда же), и соберите `build.cmd` — готовый файл `MyBoost.exe` лежит в корне проекта.
3. На GitHub: **Releases → Draft a new release**. Тег — `v0.2.0` (ведущая `v` необязательна; цифры тега должны совпадать с версией из `Cargo.toml`). В поле описания — список изменений (он показывается в окне обновлений). Прикрепите к релизу файл **`MyBoost.exe`** (именно с таким именем; если имени нет, обновлятор возьмёт первый `.exe` из ассетов). Опубликуйте релиз — не оставляйте его черновиком (draft) и не ставьте галочку pre-release, иначе `/releases/latest` его не увидит.
4. Всё: установленные версии с обновлятором сами увидят релиз при следующем запуске или по кнопке «Проверить обновления». Первую версию с обновлятором пользователям нужно один раз поставить вручную — дальше обновления идут внутри приложения.
5. Быстрая публикация: поднимите версию в `Cargo.toml`, затем запустите `publish.cmd` — скрипт соберёт `MyBoost.exe`, закоммитит изменения, отправит их в `main` и создаст релиз `v<версия>` с прикреплённым exe через GitHub CLI (`gh`). Для этого один раз нужны установленные Git и GitHub CLI и выполненный `gh auth login`.

Для отладки владельца и репозиторий можно переопределить переменными окружения `MYBOOST_UPDATE_OWNER` и `MYBOOST_UPDATE_REPO` (например, проверить обновлятор на чужом публичном релизе, не меняя код).

## Важно

- Программа просит права администратора при старте (UAC) — иначе нельзя управлять службами и писать в HKLM. Запуск из-под обычного пользователя: приложение само перезапустится с запросом UAC.
- Твики меняют реальные настройки системы. Выбранные изменения применяются только по кнопке «Применить» (с автоматической точкой восстановления Windows), после чего откатываются выключением тумблера и повторным применением (для служб — кнопкой «Авто»/«Вручную»). Точка восстановления не создаётся при нажатии «Включить принудительно» / «Отключить принудительно».
- Шрифты берутся из `C:\Windows\Fonts` (Segoe UI, Segoe UI Bold, Consolas), поэтому интерфейс корректно показывает кириллицу; иконочный шрифт Phosphor Regular встроен в бинарник.

## Сборка

Требуется окружение из `C:\Programki\Rust` (rustup + GNU-тулчейн `x86_64-pc-windows-gnu`).

```bat
cd /d C:\Programki\MyBoost
build.cmd
```

`build.cmd` сам выставляет `RUSTUP_HOME`, `CARGO_HOME`, `PATH` и после `cargo build --release` копирует `target\release\myboost.exe` в `MyBoost.exe`.

Тонкости окружения:
- В `...\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained\` лежит `as.exe` — без него `dlltool` не собирает импорт-библиотеки для `windows-sys` (raw-dylib). Не удалять.
- `rustup component list` ругается на манифест (установка чинилась вручную), но `rustc`/`cargo`/`ld`/`dlltool` работают. `rustup update` без необходимости не запускать.
- Версии зафиксированы в `Cargo.lock` (`eframe/egui 0.38.1`, `egui-phosphor 0.15.0`, `winreg 0.52`, `windows-sys 0.59`, `serde_json 1`).

## Сайт

В папке `site/` — статический лендинг MyBoost: возможности, скриншоты разделов, описание встроенных обновлений, скачивание последнего релиза и FAQ. Без сборщика и внешних CDN.

- Локальный запуск: `site\serve.cmd` → **http://localhost:8080/** (мини-сервер на PowerShell, Python/Node и права администратора не нужны; другой порт — `site\serve.cmd -Port 8090`).
- Страница сама запрашивает последний релиз через GitHub API и подставляет версию, дату, размер, ссылку на `MyBoost.exe`, SHA-256 и список изменений. Если API недоступен, используются запасные данные версии `0.1.0` из `site/js/main.js`.
- Публикация: достаточно выложить содержимое `site/` на любой статический хостинг (GitHub Pages, Cloudflare Pages, Netlify, nginx). Подробнее — `site/README.md`.

## Структура проекта

```
C:\Programki\MyBoost\
├─ MyBoost.exe        готовая программа (результат build.cmd)
├─ build.cmd          сборка release + копирование exe
├─ publish.cmd        сборка + git push + GitHub Release текущей версии
├─ Cargo.toml, Cargo.lock
├─ site\              статический сайт-лендинг: index.html, css\, js\, assets\, serve.cmd/ps1
├─ src\
│  ├─ main.rs         egui-интерфейс: палитра, стили, страницы, фоновые потоки
│  ├─ widgets.rs      кастомные виджеты: title bar, Donut Chart, спарклайн, Toggle Switch, ручки resize
│  ├─ sys.rs          Win32 API (процессы, память, диск, загрузка ЦП, права), реестр, sc.exe, powercfg, автозагрузка, задачи планировщика, очистка
│  ├─ update.rs       обновления через GitHub Releases: проверка, загрузка, помощник подмены exe и перезапуска
│  ├─ power.rs        схемы электропитания: список, выбор, удаление и импорт шаблонов через powercfg
│  ├─ games.rs        раздел «Игры»: плитки, пресеты, INI-слияние, бэкапы/откат, диалоги файлов
│  ├─ tweaks.rs       список твиков: чтение состояния и применение/откат
│  ├─ cleanup.rs      «Очистка»: каталог из 22 пунктов, правила, сканирование и удаление
│  └─ uninstall.rs    «Выпиливание»: сбор Win32/UWP-приложений, удаление и чистка остатков
├─ assets\
│  ├─ logo_src.jpg    исходник логотипа MB (1024×1024)
│  ├─ logo.png        логотип без фона, 512×512 (мастер)
│  ├─ logo_128.rgba   логотип для шапки окна и сайдбара (вшит через include_bytes!)
│  ├─ myboost.ico     иконка для ярлыка (16…256)
│  ├─ icon_256.png    превью иконки (256×256, прозрачный фон)
│  ├─ icon_64.rgba    иконка окна/панели задач (вшита в exe через include_bytes!)
│  ├─ power\          шаблоны .pow для импорта схем электропитания: balanced, high, saver, ultimate (вшиты в exe)
│  └─ games\          пресет «Мой Fortnite cfg»: fortnite_engine.ini и fortnite_gameusersettings.ini (вшиты в exe)
└─ dev\               служебные скрипты (make_icon.ps1 — генератор иконок и логотипа из logo_src.jpg, mb_ui.ps1 — помощник для UI-тестов)
```

## Как добавить новый твик

1. В `src/tweaks.rs` добавить функцию `read_xxx() -> Option<bool>` и `apply_xxx(on: bool) -> Result<(), String>`.
2. Добавить запись в `TWEAKS` (название, краткое и подробное описание, категории, иконка, флаги `warn` / `positive`, `kind: TweakKind::Toggle`). Для выпадающего списка используется `TweakKind::Choice { options, default, read, apply, display }`. Блок рекомендаций не нужен.
3. Пересобрать `build.cmd` — карточка появится в разделе «Оптимизация», а индекс на главной сам пересчитается.

Полезные функции в `sys.rs`: `reg_get_u32`, `reg_get_num` (DWORD или строка), `reg_set_u32`, `reg_set_str`, `reg_set_binary`, `reg_delete_val`, `reg_delete_key_all`, `run_hidden`, `run_ps`, `run_sc`, `task_disabled`, `set_task_enabled`, `broadcast_environment_change`, `create_restore_point` (точка восстановления Windows через `Checkpoint-Computer`), `run_ps_as_system` (выполнение PowerShell от SYSTEM через временную задачу планировщика), `reboot_pc`.

## Идеи на будущее

- Резервная копия изменяемых параметров перед применением и экспорт отчёта.
- Сетевые твики (TCP/UDP параметры, план питания, отключение Nagle), отключение ненужных задач планировщика.
- Автозагрузка: не только удаление, но и отключение через `StartupApproved`.
- Динамический список планов электропитания из `powercfg /list`.
- Сворачивание в трей и запуск свёрнутым.
