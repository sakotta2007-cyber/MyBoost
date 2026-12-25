// Набор твиков: чтение состояния + применение/откат.
//
// Категории (`cats`) — как в BoosterX: твик может входить в несколько категорий
// (например, «Акселерация мыши» есть и в «Базовом», и в «Устройствах»).
// Первая категория в списке — основная (для подписи в карточке).
use std::time::{SystemTime, UNIX_EPOCH};

use egui_phosphor::regular;

use crate::sys::{self, Hive};

/// Вариант значения для твиков с выпадающим списком (например, задержка меню).
#[derive(Clone, Copy)]
pub struct ChoiceOption {
    pub value: u32,
    pub label: &'static str,
}

/// Как показывать выбранное значение выпадающего списка.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChoiceDisplay {
    /// Миллисекунды: «20 миллисек.», в списке «Оптимальная — 20 мс».
    Milliseconds,
    /// Готовая подпись варианта (например, «По умолчанию (Hex 02)»).
    Label,
}

/// Тип элемента управления в подробной карточке.
#[derive(Clone, Copy)]
pub enum TweakKind {
    /// Обычный тумблер «применён / не применён».
    Toggle,
    /// Выпадающий список значений (для числовых настроек).
    Choice {
        options: &'static [ChoiceOption],
        /// Штатное значение (выключенное состояние твика).
        default: u32,
        read: fn() -> u32,
        apply: fn(u32) -> Result<(), String>,
        display: ChoiceDisplay,
    },
}

pub struct Tweak {
    pub title: &'static str,
    /// Короткое описание под заголовком карточки.
    pub desc: &'static str,
    /// Текст, который раскрывается кнопкой «Подробное описание».
    pub detail: &'static str,
    /// Категории, в которых показывается твик (первая — основная).
    pub cats: &'static [&'static str],
    pub note: &'static str,
    /// Жёлтый значок предупреждения рядом с заголовком карточки.
    pub warn: bool,
    /// `true`, если для полноценного применения твика нужна перезагрузка ПК.
    pub needs_reboot: bool,
    /// `true`, если включённое состояние означает «функция включена»
    /// («Включено»), `false` — «функция отключена» («Отключено»).
    pub positive: bool,
    /// Вариант управления в карточке (тумблер или выпадающий список).
    pub kind: TweakKind,
    /// Контурная иконка Phosphor для карточки.
    pub icon: &'static str,
    pub read: fn() -> Option<bool>,
    pub apply: fn(bool) -> Result<(), String>,
}

impl Tweak {
    pub fn in_cat(&self, cat: &str) -> bool {
        self.cats.iter().any(|c| *c == cat)
    }

    pub fn primary_cat(&self) -> &'static str {
        self.cats.first().copied().unwrap_or("Твики")
    }

    /// Подпись состояния справа от заголовка карточки.
    pub fn status_text(&self, on: Option<bool>) -> &'static str {
        match on {
            Some(true) if self.positive => "Включено",
            Some(true) => "Отключено",
            Some(false) if self.positive => "Отключено",
            Some(false) => "Включено",
            None => self.unavailable_text(),
        }
    }

    /// Короткая подпись вместо «Недоступно», когда в системе нет объектов твика.
    pub fn unavailable_text(&self) -> &'static str {
        match self.title {
            "Отключить телеметрию Microsoft Office" => "Office не найден",
            "Отключить телеметрию NVIDIA" => "NVIDIA не найдена",
            "Отключить фоновое обновление синтеза речи" => "Задача не найдена",
            "Отключить службу сбора журнала событий (Wecsvc)" => "Служба не найдена",
            "Классическое меню загрузки по F8" => "F8 не поддерживается",
            _ if self.primary_cat() == "Задачи" => "Задач нет в системе",
            _ => "Нет в системе",
        }
    }

    /// Подробное пояснение для подписи недоступного твика (во всплывающей подсказке).
    pub fn unavailable_hint(&self) -> &'static str {
        match self.title {
            "Отключить телеметрию Microsoft Office" => {
                "Microsoft Office или его задачи телеметрии не найдены в системе — отключать нечего."
            }
            "Отключить телеметрию NVIDIA" => {
                "Служба NvTelemetryContainer и задачи NVIDIA не найдены — вероятно, драйверы NVIDIA не установлены. Отключать нечего."
            }
            "Отключить фоновое обновление синтеза речи" => {
                "Задача планировщика SpeechModelDownloadTask не найдена в системе — отключать нечего."
            }
            "Отключить службу сбора журнала событий (Wecsvc)" => {
                "Служба Wecsvc не найдена в системе — отключать нечего."
            }
            "Классическое меню загрузки по F8" => {
                "Текущий загрузчик не поддерживает параметр bootmenupolicy (F8-меню)."
            }
            _ if self.primary_cat() == "Задачи" => {
                "Ни одной задачи из этого набора нет в системе — отключать нечего."
            }
            _ => "В системе не найдено то, чем управляет этот твик — менять нечего.",
        }
    }
}

// ============================================================
//  Общие пути реестра
// ============================================================

const EXP_ADV: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced";
const EXPLORER_KEY: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer";
const VISUAL_FX_KEY: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\VisualEffects";
const POL_EXPLORER: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer";
const DWM_KEY: &str = "SOFTWARE\\Microsoft\\Windows\\DWM";
const DESKTOP_KEY: &str = "Control Panel\\Desktop";
const WIN_METRICS: &str = "Control Panel\\Desktop\\WindowMetrics";
const PERSONALIZE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
const CLOUD_CONTENT_POL: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\CloudContent";
const HKCU_CLOUD_CONTENT: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\CloudContent";
const CDM: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager";
const HIDE_ICONS_NEW: &str =
    "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\HideDesktopIcons\\NewStartPanel";
const HKCU_POL_EXPLORER: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\Explorer";
const HKCU_SEARCH: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Search";
const HKLM_SEARCH: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Search";
const POL_SEARCH: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\Windows Search";
const FEATURE_OVERRIDES: &str =
    "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\FeatureManagement\\Overrides\\37926450";
const SERIALIZE_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Serialize";
const PERSONALIZATION_POL: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\Personalization";
const ACCESS_STICKY: &str = "Control Panel\\Accessibility\\StickyKeys";
const ACCESS_FILTER: &str = "Control Panel\\Accessibility\\Keyboard Response";
const ACCESS_TOGGLE: &str = "Control Panel\\Accessibility\\ToggleKeys";
const HKCU_POL_INPUT: &str = "Software\\Policies\\Microsoft\\InputPersonalization";
const HKLM_POL_INPUT: &str = "SOFTWARE\\Policies\\Microsoft\\InputPersonalization";
const HKCU_POL_HAND: &str = "Software\\Policies\\Microsoft\\Windows\\HandwritingErrorReports";
const HKLM_POL_HAND: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\HandwritingErrorReports";
const HKCU_POL_TABLET: &str = "Software\\Policies\\Microsoft\\Windows\\TabletPC";
const HKLM_POL_TABLET: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\TabletPC";
const TRAINED_STORE: &str = "SOFTWARE\\Microsoft\\InputPersonalization\\TrainedDataStore";
const TIPC_KEY: &str = "SOFTWARE\\Microsoft\\Input\\TIPC";
const APPCOMPAT_POL: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\AppCompat";
const SYSTEM_POL: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\System";
const USER_PROFILE: &str = "Control Panel\\International\\User Profile";
const CTX_SHELL: &str = "Software\\Classes\\DesktopBackground\\Shell";
const SQM_POL: &str = "Software\\Policies\\Microsoft\\SQMClient\\Windows";
const SQM_UNATTEND: &str =
    "Software\\Microsoft\\Windows NT\\CurrentVersion\\UnattendSettings\\SQMClient";
const DIAG_TESTHOOKS: &str =
    "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Diagnostics\\DiagTrack\\TestHooks";
const DC_WOW6432: &str =
    "SOFTWARE\\Wow6432Node\\Microsoft\\Windows\\CurrentVersion\\Policies\\DataCollection";
const DC_CUR_POL: &str =
    "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\DataCollection";
const DC_POL: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection";
const SPP_POL: &str =
    "SOFTWARE\\Policies\\Microsoft\\Windows NT\\CurrentVersion\\Software Protection Platform";
const WER_KEY: &str = "SOFTWARE\\Microsoft\\Windows\\Windows Error Reporting";
const WER_POL: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\Windows Error Reporting";
const WER_CONSENT: &str = "Software\\Microsoft\\Windows\\Windows Error Reporting\\Consent";
const WER_POL_CONSENT: &str =
    "SOFTWARE\\Policies\\Microsoft\\Windows\\Windows Error Reporting\\Consent";
const HKCU_ENV: &str = "Environment";
const IFEO_COMPAT: &str =
    "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Image File Execution Options\\CompatTelRunner.exe";
const SIUF_RULES: &str = "SOFTWARE\\Microsoft\\Siuf\\Rules";
const LOCATION_POL: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\LocationAndSensors";
const SENSOR_OVERRIDE: &str =
    "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Sensor\\Overrides\\{BFA794E4-F964-4FDB-90F6-51056BFE4B44}";
const DEVICE_LOCATION: &str =
    "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\DeviceAccess\\Global\\{BFA794E4-F964-4FDB-90F6-51056BFE4B44}";
const SETTINGSYNC_POL: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\SettingSync";
const SETTINGSYNC_CUR: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\SettingSync";
const PERSONALIZATION_SETTINGS: &str = "SOFTWARE\\Microsoft\\Personalization\\Settings";
const LFSVC_CONFIG: &str = "SYSTEM\\CurrentControlSet\\Services\\lfsvc\\Service\\Configuration";
const APP_PRIVACY: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\AppPrivacy";
const WBEM_KEY: &str = "SOFTWARE\\Microsoft\\Wbem";
const BITLOCKER_CTL: &str = "SYSTEM\\CurrentControlSet\\Control\\BitLocker";
const MEMORY_MANAGEMENT: &str =
    "SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Memory Management";
const DISPLAY_CLASS: &str =
    "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}";
const PRIORITY_CONTROL: &str = "SYSTEM\\CurrentControlSet\\Control\\PriorityControl";
const FILE_SYSTEM: &str = "SYSTEM\\CurrentControlSet\\Control\\FileSystem";
const DEFENDER_POLICY: &str = "SOFTWARE\\Policies\\Microsoft\\Windows Defender";
const DEFENDER_RT_POLICY: &str =
    "SOFTWARE\\Policies\\Microsoft\\Windows Defender\\Real-Time Protection";

/// Опции выпадающего списка для «Задержки появления контекстного меню».
const MENU_DELAY_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        value: 20,
        label: "Оптимальная",
    },
    ChoiceOption {
        value: 0,
        label: "Наилучшее",
    },
    ChoiceOption {
        value: 400,
        label: "По умолчанию",
    },
];

/// Опции Win32PrioritySeparation: штатное значение и альтернатива с длинными
/// фиксированными квантами (hex 1A = 26).
const WIN32_PRIORITY_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        value: 2,
        label: "По умолчанию (Hex 02)",
    },
    ChoiceOption {
        value: 26,
        label: "Hex 1A",
    },
];

/// NetworkThrottlingIndex: штатные 10 пакетов/с или полное отключение лимита.
const NETWORK_THROTTLING_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        value: 10,
        label: "По умолчанию (10)",
    },
    ChoiceOption {
        value: 0xFFFF_FFFF,
        label: "Наилучшее (0xFFFFFFFF)",
    },
];

/// SystemResponsiveness: штатные 20% или 10% для соревновательных игр.
const SYSTEM_RESPONSIVENESS_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        value: 20,
        label: "По умолчанию (20%)",
    },
    ChoiceOption {
        value: 10,
        label: "Наилучшее (10%)",
    },
];

/// Очереди ввода MouseDataQueueSize / KeyboardDataQueueSize: удалить параметр
/// (драйвер использует 100 событий) или явно записать 0x64 (100).
const DATA_QUEUE_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        value: 0,
        label: "По умолчанию (не задано)",
    },
    ChoiceOption {
        value: 100,
        label: "Наилучшее (0x64)",
    },
];

/// Категория «Базовое» — 18 твиков (13 из первого референса + 5 новых):
//   1. Акселерация мыши
//   2. Автообновление драйверов при запуске системы
//   3. Автообновление карт
//   4. Автообновление приложений магазина
//   5. Приостановить Обновления Windows
//   6. Оптимизация доставки
//   7. Работа UWP приложений в фоне
//   8. Индексация
//   9. SysMain (Prefetch, Superfetch...)
//  10. Драйвера диагностики
//  11. Ускорение запуска и фоновая работа Edge
//  12. Игровой режим
//  13. HAGS
//  14. Win32PrioritySeparation
//  15. Группировка служб (svchosts.exe)
//  16. Обновление последнего доступа NTFS
//  17. Конвенция имен файлов 8.3
//  18. Диагностические события
//
// Категория «Кастомизация» — 23 твика из референса (по порядку).
//
// Описания, подробные описания и рекомендации — авторские, не скопированы из BoosterX.
pub static TWEAKS: &[Tweak] = &[
    Tweak {
        title: "Акселерация мыши",
        desc: "Убирает программное ускорение курсора: указатель движется строго пропорционально руке.",
        detail: "По умолчанию Windows добавляет к перемещению мыши ускорение: чем резче движение, тем больший путь проходит курсор. Для обычной работы это удобно, но в прицеливании добавляет непредсказуемость. Твик обнуляет скорость и пороги ускорения, поэтому положение указателя меняется линейно. Настройка применяется сразу, перезапуск или повторный вход в систему не нужны.",
        cats: &["Разное"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::MOUSE,
        needs_reboot: false,
        read: read_mouse_accel,
        apply: apply_mouse_accel,
    },
    Tweak {
        title: "Автообновление драйверов при запуске системы",
        desc: "Запрещает Windows самостоятельно подбирать и скачивать драйверы через Центр обновления.",
        detail: "Центр обновления Windows умеет устанавливать драйверы устройств вместе с очередными патчами. Иногда свежий драйвер оказывается неудачным и ломает звук, сеть или стабильность игр. Твик отключает поиск драйверов через Windows Update и исключает их из обычных обновлений. Уже установленные драйверы остаются на месте; обновлять их можно вручную с сайта производителя.",
        cats: &["Базовое"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::ARROWS_CLOCKWISE,
        needs_reboot: false,
        read: read_driver_update,
        apply: apply_driver_update,
    },
    Tweak {
        title: "Автообновление карт",
        desc: "Запрещает приложению «Карты» заранее скачивать офлайн-карты в фоновом режиме.",
        detail: "Встроенные «Карты» Windows периодически обновляют загруженные регионы, даже если вы ими давно не пользуетесь. Это расходует место на диске, интернет и может будить систему. Твик прописывает запрет автоматического обновления карт; само приложение продолжает работать, а нужные карты можно загрузить вручную.",
        cats: &["Базовое"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::MAP_TRIFOLD,
        needs_reboot: true,
        read: read_maps_update,
        apply: apply_maps_update,
    },
    Tweak {
        title: "Автообновление приложений магазина",
        desc: "Останавливает фоновую установку обновлений для приложений из Microsoft Store.",
        detail: "Магазин Windows по умолчанию сам обновляет установленные приложения, когда появляется новая версия. Твик переводит эту функцию в ручной режим: приложения не обновляются в фоне без вашего участия. Магазин при этом не отключается, и обновления по-прежнему можно запускать вручную.",
        cats: &["Базовое"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::SHOPPING_BAG,
        needs_reboot: false,
        read: read_store_update,
        apply: apply_store_update,
    },
    Tweak {
        title: "Приостановить Обновления Windows",
        desc: "Ставит установку обновлений Windows на длительную паузу — на 5000 дней вперёд.",
        detail: "Твик записывает в настройки Центра обновления даты начала и окончания паузы, сдвигая её на 5000 дней. Windows перестаёт скачивать и устанавливать обновления в этот период. Настройка легко отменяется выключением тумблера: записи о паузе удаляются, и обновления снова работают как обычно.",
        cats: &["Базовое"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::PAUSE_CIRCLE,
        needs_reboot: false,
        read: read_pause_updates,
        apply: apply_pause_updates,
    },
    Tweak {
        title: "Оптимизация доставки",
        desc: "Отключает обмен обновлениями между компьютерами — Windows не раздаёт и не принимает пакеты по P2P.",
        detail: "Функция «Оптимизация доставки» позволяет Windows скачивать части обновлений с других компьютеров в локальной сети и из интернета, а также отдавать свои фрагменты. Твик переводит режим на обычную загрузку по HTTP и запрещает P2P-обмен. На скорость установки одиночного ПК это обычно не влияет, зато исчезает лишний исходящий трафик.",
        cats: &["Базовое"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::SHARE_NETWORK,
        needs_reboot: false,
        read: read_delivery_opt,
        apply: apply_delivery_opt,
    },
    Tweak {
        title: "Работа UWP приложений в фоне",
        desc: "Не даёт приложениям из Microsoft Store запускаться и работать в фоновом режиме.",
        detail: "Твик запрещает фоновую активность универсальных приложений: они не смогут незаметно просыпаться, обновлять плитки и синхронизировать данные, пока вы ими не пользуетесь. Дополнительно отключается служба, отвечающая за фоновые задачи этих приложений. Запуск по вашему клику и уведомления при этом сохраняются.",
        cats: &["Базовое"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::APP_WINDOW,
        needs_reboot: true,
        read: read_uwp_background,
        apply: apply_uwp_background,
    },
    Tweak {
        title: "Индексация",
        desc: "Отключает службу поискового индекса Windows и прекращает постоянное обновление базы файлов.",
        detail: "Служба Windows Search просматривает файлы и документы, чтобы поиск в меню «Пуск» и Проводнике работал быстро. На больших дисках она заметно нагружает процессор и накопитель. Твик отключает службу: поиск по имени файла остаётся доступен, но поиск по содержимому документов может работать медленнее.",
        cats: &["Базовое"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::FILE_MAGNIFYING_GLASS,
        needs_reboot: true,
        read: read_indexing,
        apply: apply_indexing,
    },
    Tweak {
        title: "SysMain (Prefetch, Superfetch...)",
        desc: "Останавливает службу SysMain и отключает механизмы Prefetch и Superfetch.",
        detail: "SysMain анализирует, какие программы вы запускаете чаще всего, и заранее подгружает их данные в память. На быстрых SSD выигрыш от этого невелик, зато служба периодически нагружает процессор и диск. Твик останавливает службу и обнуляет параметры Prefetch и Superfetch. На обычных жёстких дисках старый механизм иногда всё ещё помогает ускорить запуск приложений.",
        cats: &["Базовое"],
        note: "",
        warn: true,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::DATABASE,
        needs_reboot: true,
        read: read_sysmain,
        apply: apply_sysmain,
    },
    Tweak {
        title: "Драйвера диагностики",
        desc: "Отключает службы диагностики производительности: DPS, WdiServiceHost и WdiSystemHost.",
        detail: "Службы DPS (Diagnostic Policy Service), WdiServiceHost и WdiSystemHost собирают сведения о производительности и диагностике системы, периодически запускаются в фоне и расходуют ресурсы. Твик переводит доступные из них в отключённое состояние. Службы телеметрии (DiagTrack, dmwappushservice) относятся к твику «Службы телеметрии», а служба отчётов об ошибках WerSvc — к твику «Отчет об ошибках Windows (WER)». Отсутствующие в системе службы пропускаются.",
        cats: &["Базовое"],
        note: "",
        warn: true,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::STETHOSCOPE,
        needs_reboot: true,
        read: read_diagnostics,
        apply: apply_diagnostics,
    },
    Tweak {
        title: "Ускорение запуска и фоновая работа Edge",
        desc: "Запрещает Microsoft Edge автоматически стартовать при входе в Windows и висеть в фоне.",
        detail: "Edge по умолчанию запускает фоновые процессы при входе в систему и может оставаться активным после закрытия окна. Твик задаёт политику, которая отключает ускоренный запуск браузера и его фоновый режим. В результате после входа в Windows не тратятся ресурсы на браузер, которым вы пока не пользуетесь.",
        cats: &["Базовое"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::BROWSER,
        needs_reboot: false,
        read: read_edge_bg,
        apply: apply_edge_bg,
    },
    Tweak {
        title: "Игровой режим",
        desc: "Включает Windows Game Mode, который отдаёт приоритет игре в активном окне.",
        detail: "Игровой режим Windows следит за запущенной игрой и не позволяет фоновым задачам отнимать у неё ресурсы процессора и видеокарты. Твик делает значение AutoGameModeEnabled равным 1. В Windows по умолчанию режим уже активен, поэтому у большинства пользователей настройка остаётся включённой. На старых сборках Windows без поддержки Game Mode параметр ни на что не влияет.",
        cats: &["Базовое"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::GAME_CONTROLLER,
        needs_reboot: false,
        read: read_game_mode,
        apply: apply_game_mode,
    },
    Tweak {
        title: "HAGS",
        desc: "Включает аппаратное планирование GPU (Hardware-Accelerated GPU Scheduling).",
        detail: "HAGS позволяет видеокарте самостоятельно управлять очередью задач в видеопамяти, снижая нагрузку на планировщик процессора. Твик выставляет HwSchMode = 2; для вступления изменения в силу обычно требуется перезагрузить компьютер. На старых GPU или драйверах, не поддерживающих эту возможность, параметр может игнорироваться.",
        cats: &["Базовое"],
        note: "Нужна перезагрузка",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::GRAPHICS_CARD,
        needs_reboot: true,
        read: read_hags,
        apply: apply_hags,
    },
    Tweak {
        title: "Win32PrioritySeparation",
        desc: "Настраивает распределение процессорного времени между активным окном и фоновыми программами.",
        detail: "Параметр Win32PrioritySeparation управляет квантами планировщика и усилением приоритета активного окна. Hex 02 — штатная политика клиентских Windows 10 и 11 с максимальным усилением активного окна. Hex 1A задаёт длинные фиксированные кванты при том же усилении: это может пригодиться только в сценарии, где игра стабильно упирается в процессор, и не даёт универсального выигрыша. Меняйте значение только при воспроизводимой проблеме и сравнивайте результаты замеров; для большинства систем оставляйте «По умолчанию».",
        cats: &["Базовое"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Choice {
            options: WIN32_PRIORITY_OPTIONS,
            default: 2,
            read: read_win32_priority,
            apply: apply_win32_priority,
            display: ChoiceDisplay::Label,
        },
        icon: regular::SCALES,
        needs_reboot: false,
        read: read_win32_priority_flag,
        apply: apply_win32_priority_flag,
    },
    Tweak {
        title: "Группировка служб (svchosts.exe)",
        desc: "Объединяет часть проверенных служб Windows в общие процессы svchost.exe, уменьшая их количество и расход памяти.",
        detail: "Windows 10 и 11 на компьютерах с объёмом ОЗУ больше 3,5 ГБ запускают большинство служб в отдельных процессах svchost.exe. Твик выборочно возвращает группировку для списка проверенных служб: в их ключах реестра выставляется SvcHostSplitDisable = 1. Глобальный порог разделения (SvcHostSplitThresholdInKB) не меняется, а службы Xbox, критические системные и пользовательские службы не затрагиваются. Процессов svchost.exe становится меньше, но снижается изоляция сбоев: ошибка одной службы в общем процессе может затронуть соседние. Изменения вступают в силу после перезагрузки. Выключение твика удаляет выставленные значения и возвращает штатное разделение.",
        cats: &["Базовое"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::SQUARES_FOUR,
        needs_reboot: true,
        read: read_service_grouping,
        apply: apply_service_grouping,
    },
    Tweak {
        title: "Обновление последнего доступа NTFS",
        desc: "Запрещает NTFS обновлять время последнего обращения к файлу при каждом чтении, сокращая лишние операции записи.",
        detail: "При обращении к файлу NTFS может обновлять атрибут «дата последнего доступа». Твик переводит файловую систему в режим пользовательского управления с отключёнными обновлениями (NtfsDisableLastAccessUpdate = 0x80000001), что снижает число операций записи на диск. Штатное состояние — системное управление (0x80000002): Windows сама откладывает и объединяет такие обновления. Программы резервного копирования, архивирования и аудита могут полагаться на эту дату — если вы ими пользуетесь, лучше оставить штатное значение. Для применения изменения требуется перезагрузка.",
        cats: &["Базовое"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CLOCK_COUNTER_CLOCKWISE,
        needs_reboot: true,
        read: read_ntfs_last_access,
        apply: apply_ntfs_last_access,
    },
    Tweak {
        title: "Конвенция имен файлов 8.3",
        desc: "Отключает автоматическое создание коротких имён 8.3 для новых файлов, уменьшая накладные расходы NTFS.",
        detail: "Для совместимости со старыми программами NTFS создаёт рядом с длинным именем файла короткий псевдоним формата 8.3, что добавляет работу при каждой записи. Твик выставляет NtfsDisable8dot3NameCreation = 1 и полностью отключает создание таких имён на всех томах; штатное значение 2 означает управление по каждому тому. Уже существующие короткие имена сохраняются. Не включайте твик, если пользуетесь старыми играми, установщиками или корпоративным ПО, которые обращаются к коротким путям: новые файлы могут быть им недоступны.",
        cats: &["Базовое"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::FILE_TEXT,
        needs_reboot: false,
        read: read_ntfs_8dot3,
        apply: apply_ntfs_8dot3,
    },
    Tweak {
        title: "Диагностические события",
        desc: "Отключает подробные диагностические журналы сна и электропитания Windows, уменьшая размер журнала событий.",
        detail: "Windows ведёт отдельные диагностические каналы для изучения сна и энергопотребления: SleepStudy, Kernel-Processor-Power и UserModePowerService. Твик переводит их в отключённое состояние через wevtutil. Обычные системные журналы, события приложений и ошибки питания не затрагиваются. Если вы разбираетесь с зависаниями после выхода из сна или повышенным энергопотреблением, включите каналы обратно, чтобы не потерять данные для диагностики.",
        cats: &["Базовое"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::NOTEBOOK,
        needs_reboot: false,
        read: read_diag_events,
        apply: apply_diag_events,
    },
    // ============================================================
    //  Категория «Кастомизация» (23 твика)
    // ============================================================
    Tweak {
        title: "Уменьшить визуальные эффекты",
        desc: "Отключает большую часть анимаций и эффектов оформления Windows — интерфейс работает быстрее и проще выглядит.",
        detail: "Твик переводит параметры быстродействия в режим «Обеспечить наилучшее быстродействие»: гаснут анимации окон и панели задач, исчезают тени под курсором, отключаются Aero Peek и сглаживание значков в списках, ускоряется появление меню. Настройки хранятся в нескольких ветках реестра: VisualFXSetting, UserPreferencesMask, ShellState и других. Чтобы изменения внешнего вида применились целиком, может понадобиться перезапуск Проводника или выход из системы.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::SPARKLE,
        needs_reboot: false,
        read: read_visual_effects,
        apply: apply_visual_effects,
    },
    Tweak {
        title: "Прозрачность Windows",
        desc: "Управляет эффектом прозрачности и размытия панели задач, меню и окон.",
        detail: "Отключение убирает полупрозрачный акриловый фон: панель задач, меню «Пуск» и контекстные меню становятся непрозрачными. Это снижает нагрузку на графический процессор и немного ускоряет отрисовку рабочего стола; заодно меньше риск выгорания статичных элементов на OLED-экранах. Применяется после перезапуска Проводника или выхода из системы.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CIRCLE_HALF,
        needs_reboot: false,
        read: read_transparency,
        apply: apply_transparency,
    },
    Tweak {
        title: "Сжатие фона рабочего стола",
        desc: "Запрещает Windows пережимать фоновое изображение рабочего стола в JPEG.",
        detail: "При установке обоев система сохраняет сжатую копию картинки, из-за чего на градиентах и фотографиях появляются артефакты. Твик задаёт максимальное качество импорта (JPEGImportQuality = 100), и обои сохраняются без потерь. Чтобы новый режим сработал, выбранное изображение нужно назначить фоном ещё раз.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::IMAGE,
        needs_reboot: false,
        read: read_wallpaper_quality,
        apply: apply_wallpaper_quality,
    },
    Tweak {
        title: "Результаты из интернета в Поиске",
        desc: "Отключает веб-подсказки Bing и облачные результаты в поиске Windows.",
        detail: "Твик убирает из поиска на панели задач выдачу из интернета, поисковые подсказки, учёт местоположения и облачные источники. Поиск продолжает работать по локальным файлам, приложениям и настройкам. Набор политик и параметров зависит от версии Windows, поэтому на старых сборках часть значений может не использоваться.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::MAGNIFYING_GLASS,
        needs_reboot: false,
        read: read_search_web,
        apply: apply_search_web,
    },
    Tweak {
        title: "WebView2 для Поиска",
        desc: "Отключает встроенный браузер WebView2 в интерфейсе поиска Windows 11.",
        detail: "В Windows 11 поиск частично отрисовывается через WebView2, что расходует дополнительную память. Твик выставляет для компонента поиска принудительное отключение через механизм управления функциями Windows (Feature Management Overrides). Изменение рассчитано в первую очередь на Windows 11 24H2 и новее; на Windows 10 параметр может не оказывать влияния.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::GLOBE,
        needs_reboot: false,
        read: read_search_webview2,
        apply: apply_search_webview2,
    },
    Tweak {
        title: "Customer Experience",
        desc: "Отключает приветственные окна, подсказки и предложения по настройке после установки.",
        detail: "Политика DisableWindowsConsumerFeatures запрещает Windows показывать рекомендованные приложения, советы и предложения после обновлений и первой настройки. Значение действует на всех пользователей компьютера и вступает в силу полностью после перезапуска или следующего входа в систему.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::HEART,
        needs_reboot: false,
        read: read_customer_experience,
        apply: apply_customer_experience,
    },
    Tweak {
        title: "Рекомендуемые приложения в меню Пуск",
        desc: "Убирает из меню «Пуск» блок рекомендуемых и предлагаемых приложений.",
        detail: "Windows подгружает в меню «Пуск» карточки с предложениями установить приложения из Store. Твик отключает SystemPaneSuggestionsEnabled, и блок рекомендаций перестаёт появляться. Список закреплённых программ загружается чуть быстрее, особенно на медленных накопителях.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::SQUARES_FOUR,
        needs_reboot: false,
        read: read_start_suggestions,
        apply: apply_start_suggestions,
    },
    Tweak {
        title: "Spotlight",
        desc: "Выключает обои Windows Spotlight, рекламные подсказки и связанные с ними предложения.",
        detail: "Твик запрещает показ изображений Spotlight на экране блокировки и рабочем столе, отключает приветственные окна, подсказки в центре уведомлений и параметрах, сторонние рекомендации и значок Spotlight на рабочем столе. В результате экран блокировки быстрее выходит из спящего режима и не тянет рекламные материалы из сети.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::STAR,
        needs_reboot: false,
        read: read_spotlight,
        apply: apply_spotlight,
    },
    Tweak {
        title: "Скрыть наиболее используемые приложения",
        desc: "Прячет список часто запускаемых приложений из меню «Пуск».",
        detail: "Windows ведёт историю запусков, чтобы показывать часто используемые программы в меню «Пуск». Твик отключает этот учёт (Start_TrackProgs = 0): список перестаёт пополняться и отображаться, а меньше служебных записей пишется на диск. Уже накопленная история не удаляется.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::EYE_SLASH,
        needs_reboot: false,
        read: read_hide_most_used,
        apply: apply_hide_most_used,
    },
    Tweak {
        title: "Dual Boot в контекстном меню",
        desc: "Добавляет в контекстное меню рабочего стола выбор Windows для следующей загрузки.",
        detail: "В меню рабочего стола появляется подменю со списком установленных загрузочных записей Windows. Щелчок по нужной записи задаёт её для однократной следующей загрузки (bcdedit /bootsequence), не меняя порядок загрузки по умолчанию. Для изменения BCD нужны права администратора; список записей читается из BCD в момент включения твика.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::ARROWS_SPLIT,
        needs_reboot: false,
        read: read_ctx_dualboot,
        apply: apply_ctx_dualboot,
    },
    Tweak {
        title: "Очистка кэша ОЗУ в контекстном меню",
        desc: "Добавляет в контекстное меню рабочего стола команду быстрой очистки кэша оперативной памяти.",
        detail: "Команда сбрасывает список ожидания (standby list) — данные, которые Windows держит в свободной памяти на случай повторного обращения. Это помогает освободить память перед запуском тяжёлой задачи или диагностировать её нехватку. После очистки система снова наполняет кэш по мере работы, поэтому держать её включённой не обязательно.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::CPU,
        needs_reboot: false,
        read: read_ctx_ram,
        apply: apply_ctx_ram,
    },
    Tweak {
        title: "Очистка мусора в контекстном меню",
        desc: "Добавляет в контекстное меню рабочего стола команду быстрой очистки временных файлов.",
        detail: "Пункт меню запускает очистку папки временных файлов текущего пользователя (TEMP): удаляются временные файлы и папки программ, занятые файлы пропускаются. Корзина, загрузки, системные каталоги и данные приложений не затрагиваются. Результат показывается в отдельном сообщении.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::BROOM,
        needs_reboot: false,
        read: read_ctx_temp,
        apply: apply_ctx_temp,
    },
    Tweak {
        title: "Схема питания в контекстном меню",
        desc: "Добавляет в контекстное меню рабочего стола подменю для быстрого переключения схем электропитания.",
        detail: "В подменю собраны три стандартные схемы Windows: высокая производительность, сбалансированная и экономия энергии. Выбор пункта сразу активирует нужную схему через powercfg, что удобно при переходе между играми, работой и работой от батареи. Если схема с таким идентификатором отсутствует, Windows вернёт ошибку.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::POWER,
        needs_reboot: false,
        read: read_ctx_power,
        apply: apply_ctx_power,
    },
    Tweak {
        title: "Отслеживание недавно открытых документов",
        desc: "Отключает учёт недавно открытых файлов для меню «Пуск» и списка быстрого доступа.",
        detail: "Windows запоминает последние документы, чтобы показывать их в меню «Пуск» и Проводнике. Твик выставляет Start_TrackDocs = 0: новые открытые файлы перестают добавляться в историю, а профиль пользователя не разрастается лишними записями. Уже существующий список недавних документов не очищается.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CLOCK_COUNTER_CLOCKWISE,
        needs_reboot: false,
        read: read_track_docs,
        apply: apply_track_docs,
    },
    Tweak {
        title: "Задержка появления контекстного меню",
        desc: "Задаёт паузу в миллисекундах перед показом классических контекстных меню Windows.",
        detail: "Параметр MenuShowDelay определяет, через сколько миллисекунд после клика правой кнопкой появляется меню. Значение 400 соответствует стандартному поведению, 20 делает отклик заметно быстрее без ощущения «прыжка», а 0 показывает меню мгновенно. Новое значение подхватывается после перезапуска Проводника или повторного входа в систему.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Choice {
            options: MENU_DELAY_OPTIONS,
            default: 400,
            read: read_menu_delay,
            apply: apply_menu_delay,
            display: ChoiceDisplay::Milliseconds,
        },
        icon: regular::CURSOR,
        needs_reboot: false,
        read: read_menu_delay_flag,
        apply: apply_menu_delay_flag,
    },
    Tweak {
        title: "Ускорить запуск Windows",
        desc: "Отключает искусственную задержку запуска программ после входа в систему.",
        detail: "В старых версиях Windows Проводник выжидал несколько секунд перед автозапуском приложений, чтобы ускорить появление рабочего стола. Твик обнуляет StartupDelayInMSec и WaitForIdleState, убирая эту паузу. На актуальных сборках Windows параметры могут игнорироваться; заметный эффект обычно есть только на старых системах.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::GAUGE,
        needs_reboot: false,
        read: read_fast_startup,
        apply: apply_fast_startup,
    },
    Tweak {
        title: "Экран блокировки",
        desc: "Отключает экран блокировки при выходе из сна и входе в систему.",
        detail: "Политика NoLockScreen убирает заставку с часами и картинкой: после включения компьютера или выхода из спящего режима сразу открывается окно входа. Это экономит несколько секунд при загрузке, но на общих или корпоративных компьютерах может противоречить правилам безопасности. Обновления Windows иногда сбрасывают эту политику.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::LOCK_SIMPLE,
        needs_reboot: false,
        read: read_lock_screen,
        apply: apply_lock_screen,
    },
    Tweak {
        title: "Залипание клавиш",
        desc: "Отключает залипание клавиш, фильтрацию ввода и звуковые сигналы при нажатии Shift, Ctrl, Alt или Win.",
        detail: "Твик меняет флаги специальных возможностей для залипания клавиш, фильтрации ввода и переключения клавиш (StickyKeys, Keyboard Response, ToggleKeys), отключая их и убирая всплывающие приглашения. Это удобно для игроков и киберспортсменов, которым мешают случайные срабатывания. Если функции специальных возможностей вам необходимы, лучше оставить твик выключенным.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::KEYBOARD,
        needs_reboot: false,
        read: read_sticky_keys,
        apply: apply_sticky_keys,
    },
    Tweak {
        title: "Сбор текстовых сообщений и рукописного ввода",
        desc: "Запрещает Windows собирать набранный текст, рукописные данные и контакты для персонализации ввода.",
        detail: "Твик включает политики ограничения сбора рукописного и текстового ввода, запрещает отправку отчётов об ошибках рукописного ввода и передачу данных рукописного ввода, отключает персонализацию ввода и сбор контактов. Настройки записываются и для пользователя, и для компьютера. Каталог InputPersonalization перестаёт расти; на планшетах это может освободить до пары сотен мегабайт.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::NOTE_PENCIL,
        needs_reboot: false,
        read: read_input_collection,
        apply: apply_input_collection,
    },
    Tweak {
        title: "Обратная связь при вводе",
        desc: "Прекращает отправку телеметрии при наборе текста.",
        detail: "Служба ввода TIPC собирает статистику набора и отправляет её в Microsoft. Твик выставляет Enabled = 0 в ветках реестра для пользователя и системы, отключая эту телеметрию. На работу раскладки, клавиатуры и рукописного ввода это не влияет.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CHAT_CIRCLE_DOTS,
        needs_reboot: false,
        read: read_input_feedback,
        apply: apply_input_feedback,
    },
    Tweak {
        title: "Запись действий",
        desc: "Отключает средство записи действий пользователя для формирования отчётов.",
        detail: "Пошаговая запись действий (Steps Recorder, UAR) используется для диагностики и отчётов в службу поддержки. Политика DisableUAR запрещает запуск этого инструмента. Сама программа psr.exe не удаляется, службы не отключаются, а уже созданные отчёты остаются на месте.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::RECORD,
        needs_reboot: false,
        read: read_steps_recorder,
        apply: apply_steps_recorder,
    },
    Tweak {
        title: "Лента активности",
        desc: "Останавливает синхронизацию истории приложений и документов между устройствами.",
        detail: "Лента активности собирает сведения о запущенных программах и открытых файлах и может синхронизировать их между устройствами с одной учётной записью. Твик выставляет EnableActivityFeed = 0: история не собирается и не передаётся, а список недавних элементов в Alt+Tab становится чище.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CARDS,
        needs_reboot: false,
        read: read_activity_feed,
        apply: apply_activity_feed,
    },
    Tweak {
        title: "Доступ сайтов к списку языков",
        desc: "Запрещает веб-сайтам читать список предпочитаемых языков Windows.",
        detail: "Браузеры передают сайтам заголовок Accept-Language, и по нему можно определить регион и языковые предпочтения пользователя. Твик включает HttpAcceptLanguageOptOut: сайты перестают получать список языков системы, что немного повышает анонимность. На отображение самих сайтов и работу браузера это не влияет.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::TRANSLATE,
        needs_reboot: false,
        read: read_accept_language,
        apply: apply_accept_language,
    },
    // ============================================================
    //  Категория «Приватность» (37 твиков, порядок как в референсе)
    // ============================================================
    Tweak {
        title: "Службы телеметрии",
        desc: "Отключает основные службы сбора диагностики Windows.",
        detail: "Твик переводит в отключённое состояние службы DiagTrack, diagsvc, dmwappushservice и diagnosticshub.standardcollector.service. Они отвечают за сбор и отправку диагностических данных, а также за работу диагностических коллекторов. Службы, отсутствующие в вашей редакции Windows, пропускаются; после отключения может понадобиться перезагрузка.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::GEAR,
        needs_reboot: true,
        read: read_telemetry_services,
        apply: apply_telemetry_services,
    },
    Tweak {
        title: "CEIP/SQM",
        desc: "Запрещает участие в программе улучшения качества Windows через системные политики.",
        detail: "Твик отключает сбор статистики программы улучшения качества (Customer Experience Improvement Program) и отправку данных в SQM-клиенте: политика CEIPEnable получает значение 0, а CEIPEnabled в параметрах автоматической установки — 0. Это не отключает остальные каналы диагностики, которыми управляют другие твики категории.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::FLAG,
        needs_reboot: false,
        read: read_ceip,
        apply: apply_ceip,
    },
    Tweak {
        title: "Телеметрия влияния приложения",
        desc: "Отключает сбор статистики влияния приложений на энергопотребление и производительность.",
        detail: "Параметр AITEnable управляет работой Application Impact Telemetry — службы, которая оценивает, как программы влияют на систему. Твик записывает в политику AppCompat значение 0, и сбор такой статистики прекращается. Это также уменьшает число служебных записей в журнале событий.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::APP_WINDOW,
        needs_reboot: false,
        read: read_ait,
        apply: apply_ait,
    },
    Tweak {
        title: "Телеметрия в политике сбора данных",
        desc: "Ограничивает уровень диагностических данных и блокирует отправку данных DiagTrack.",
        detail: "Твик задаёт политики телеметрии в нескольких ветках реестра: запрещает загрузку диагностических данных (DisableAllUploads), переводит AllowTelemetry в 0 и отключает расширенную аналитику (LimitEnhancedDiagnosticDataWindowsAnalytics = 0). Значения записываются и в 32-битное представление реестра, чтобы политика действовала и для 32-битных компонентов. Полное отсутствие телеметрии не гарантируется — часть данных могут собирать другие службы.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CHART_BAR,
        needs_reboot: false,
        read: read_data_collection,
        apply: apply_data_collection,
    },
    Tweak {
        title: "Телеметрия лицензии",
        desc: "Запрещает генерацию билета активации для телеметрии лицензирования.",
        detail: "Политика NoGenTicket = 1 запрещает Windows создавать билет активации, который используется для проверки состояния лицензии и сбора связанной статистики. Полезно для офлайн-компьютеров и систем с OEM- или корпоративными ключами; на активацию уже установленной системы это не влияет.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CERTIFICATE,
        needs_reboot: false,
        read: read_license_telemetry,
        apply: apply_license_telemetry,
    },
    Tweak {
        title: "Отчет об ошибках Windows (WER)",
        desc: "Отключает отправку отчётов об ошибках и переводит службы отчётности в отключённое состояние.",
        detail: "Твик запрещает Windows Error Reporting отправлять отчёты и дампы, отключает автоматическое утверждение дампов, запись журнала и дополнительные данные, а также останавливает службы wersvc и wercplsupport и отключает задачу QueueReporting. Это избавляет от фоновых сжатий дампов и всплывающих окон с предложением отправить отчёт. Если вы сами анализируете сбои, часть данных журнала станет недоступна.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::BUG,
        needs_reboot: true,
        read: read_wer,
        apply: apply_wer,
    },
    Tweak {
        title: "Inventory Collector",
        desc: "Запрещает сбор аппаратной и программной инвентаризации и связанную задачу.",
        detail: "Твик включает политику DisableInventory и отключает задачу планировщика Device Information\\Device User, которая собирает сведения об устройствах и установленном ПО. Задача Device Information\\Device относится к твику «Телеметрия веб-камеры». Меньше служебных записей в системных каталогах и меньше фоновой активности; сторонние программы-обновляторы драйверов при этом продолжат работать по-своему.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CPU,
        needs_reboot: false,
        read: read_inventory,
        apply: apply_inventory,
    },
    Tweak {
        title: "Телеметрия Dot Net",
        desc: "Отключает телеметрию .NET CLI через переменную окружения DOTNET_CLI_TELEMETRY_OPTOUT.",
        detail: "Твик создаёт пользовательскую переменную окружения DOTNET_CLI_TELEMETRY_OPTOUT = 1. После этого инструменты .NET (dotnet CLI, MSBuild и связанные утилиты) не отправляют статистику использования. Изменение подхватывается новыми процессами; уже запущенные консоли и IDE нужно перезапустить.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CODE,
        needs_reboot: false,
        read: read_dotnet_telemetry,
        apply: apply_dotnet_telemetry,
    },
    Tweak {
        title: "Телеметрия PowerShell",
        desc: "Отключает телеметрию PowerShell переменной окружения POWERSHELL_TELEMETRY_OPTOUT.",
        detail: "Твик создаёт пользовательскую переменную окружения POWERSHELL_TELEMETRY_OPTOUT = 1, запрещая PowerShell 7+ отправлять сведения об использовании и случайные сетевые запросы при старте. На работу командлетов и профилей это не влияет; новое значение увидят только процессы, запущенные после изменения.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::TERMINAL_WINDOW,
        needs_reboot: false,
        read: read_powershell_telemetry,
        apply: apply_powershell_telemetry,
    },
    Tweak {
        title: "Телеметрия веб-камеры",
        desc: "Отключает задачу Device Information\\Device, связанную со сканированием устройств и веб-камер.",
        detail: "Задача планировщика Device Information\\Device периодически запускает сканирование подключённого оборудования. Твик переводит её в отключённое состояние, поэтому лишние пробуждения камеры и устройств прекращаются. Обратите внимание: ту же задачу использует твик Inventory Collector.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::WEBCAM,
        needs_reboot: false,
        read: read_webcam_telemetry,
        apply: apply_webcam_telemetry,
    },
    Tweak {
        title: "Задача оценки совместимости Microsoft Compatibility Appraiser",
        desc: "Не даёт задаче CompatTelRunner оценивать готовность компьютера к обновлению Windows.",
        detail: "Твик прописывает для CompatTelRunner.exe отладочный обработчик, который принудительно завершает процесс при запуске. В результате Microsoft Compatibility Appraiser перестаёт собирать сведения о совместимости с крупными обновлениями Windows и нагружать диск в фоне. Штатная задача в планировщике при этом остаётся включённой.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::PACKAGE,
        needs_reboot: false,
        read: read_compat_appraiser,
        apply: apply_compat_appraiser,
    },
    Tweak {
        title: "Обновление данных CEIP",
        desc: "Отключает задачу ProgramDataUpdater, связанную со сбором данных CEIP.",
        detail: "Задача планировщика ProgramDataUpdater из раздела Application Experience периодически обновляет данные программы улучшения качества. Твик переводит её в отключённое состояние: меньше фоновых запусков и обращений к диску, а файл статистики перестаёт разрастаться.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::ARROWS_CLOCKWISE,
        needs_reboot: false,
        read: read_ceip_updater,
        apply: apply_ceip_updater,
    },
    Tweak {
        title: "Напоминание о приложениях для улучшения производительности",
        desc: "Отключает задачу StartupAppTask с предложениями отключить приложения ради ускорения загрузки.",
        detail: "Windows периодически показывает уведомления с советами отключить программы из автозагрузки. Задача StartupAppTask отвечает за такие напоминания; твик отключает её, и всплывающие баннеры перестают появляться. Автозагрузку по-прежнему можно настроить вручную в разделе «Автозагрузка».",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::BELL_RINGING,
        needs_reboot: false,
        read: read_startup_app_task,
        apply: apply_startup_app_task,
    },
    Tweak {
        title: "Задачи CEIP",
        desc: "Отключает набор задач планировщика, обслуживающих программу улучшения качества Windows.",
        detail: "Твик переводит в отключённое состояние задачи Consolidator, KernelCeipTask и UsbCeip из раздела Customer Experience Improvement Program. Они запускаются в фоне для сбора и отправки статистики CEIP. Задача Autochk\\Proxy относится к твику «Авто-определение прокси». Отсутствующие в системе задачи пропускаются.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::FLAG,
        needs_reboot: false,
        read: read_ceip_tasks,
        apply: apply_ceip_tasks,
    },
    Tweak {
        title: "Обратная связь Windows и диагностика",
        desc: "Отключает сбор отзывов и связанные с ним задачи и политики.",
        detail: "Твик отключает задачи DmClient и DmClientOnScenarioDownload, задаёт нулевые правила SIUF (NumberOfSIUFInPeriod = 0 и удаление PeriodInNanoSeconds) и запрещает показ уведомлений с просьбой оставить отзыв через политики DoNotShowFeedbackNotifications. В результате Windows перестаёт беспокоить запросами «Расскажите о своём опыте» и реже обращается к службам телеметрии.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CHAT_CIRCLE,
        needs_reboot: false,
        read: read_feedback,
        apply: apply_feedback,
    },
    Tweak {
        title: "Поставщик местоположения Windows",
        desc: "Полностью отключает определение местоположения и связанные с ним сенсоры.",
        detail: "Твик запрещает службу определения местоположения (DisableWindowsLocationProvider), скриптовый доступ к геолокации и саму службу геолокации, а также закрывает доступ к датчику местоположения для классических и универсальных приложений. На стационарном ПК без GPS-модуля это убирает лишние фоновые запросы; на ноутбуке карты и погода перестанут определять город автоматически.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::MAP_PIN,
        needs_reboot: false,
        read: read_location_provider,
        apply: apply_location_provider,
    },
    Tweak {
        title: "Синхронизация в облаке",
        desc: "Запрещает синхронизацию параметров, паролей и оформления между устройствами через учётную запись Майкрософт.",
        detail: "Твик отключает всю подсистему Setting Sync: общие параметры, пароли, темы, оформление, язык, браузер, меню «Пуск» и другие категории, а также переопределения для пользователя. Настройки остаются локальными и не перезаписываются с других устройств. Если вы вошли в Windows с локальной учётной записью, синхронизация и так не работает, но фоновые попытки всё равно прекращаются.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CLOUD,
        needs_reboot: false,
        read: read_cloud_sync,
        apply: apply_cloud_sync,
    },
    Tweak {
        title: "Отказ от согласия на конфиденциальность Windows",
        desc: "Сбрасывает флаг принятия политики конфиденциальности, чтобы снова показать предложение принять её.",
        detail: "Значение AcceptedPrivacyPolicy = 0 означает, что согласие с политикой конфиденциальности не сохранено. При следующем входе или подходящем случае Windows снова предложит ознакомиться с условиями и выбрать параметры приватности. Полезно после переустановки или для сброса ранее данных согласий; на уже применяемые параметры телеметрии это не влияет.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::SHIELD_WARNING,
        needs_reboot: false,
        read: read_privacy_consent,
        apply: apply_privacy_consent,
    },
    Tweak {
        title: "Доступ приложений к местоположению",
        desc: "Запрещает приложениям получать координаты устройства.",
        detail: "Твик выставляет запрет для хранилища согласий (ConsentStore\\location = Deny), отключает службу геолокации lfsvc и задаёт политику LetAppsAccessLocation = 2 (запретить всем приложениям). Приложения не смогут запрашивать местоположение, а игры и карты не будут ждать ответа от службы геолокации.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CROSSHAIR,
        needs_reboot: false,
        read: read_perm_location,
        apply: apply_perm_location,
    },
    Tweak {
        title: "Доступ приложений к информации об учетной записи",
        desc: "Запрещает приложениям читать имя и аватар учётной записи.",
        detail: "Твик закрывает доступ к данным учётной записи через ConsentStore\\userAccountInformation и политику LetAppsAccessAccountInfo = 2. Игры и оверлеи перестают автоматически подставлять системное имя пользователя, а приложения не смогут прочитать аватар и другие данные профиля без вашего участия.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::IDENTIFICATION_CARD,
        needs_reboot: false,
        read: read_perm_account,
        apply: apply_perm_account,
    },
    Tweak {
        title: "Доступ приложений к данным о движении",
        desc: "Блокирует приложениям доступ к акселерометру, гироскопу и другим датчикам движения.",
        detail: "Твик запрещает доступ к датчикам движения через ConsentStore\\activity и политику LetAppsAccessMotion = 2. На ноутбуках и планшетах это уменьшает число пробуждений сенсоров и ложных срабатываний в простое; на настольных ПК датчиков обычно нет, но запрет всё равно применяется на уровне политики.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CIRCLE_NOTCH,
        needs_reboot: false,
        read: read_perm_motion,
        apply: apply_perm_motion,
    },
    Tweak {
        title: "Доступ приложений к телефону",
        desc: "Закрывает приложениям доступ к API телефонии.",
        detail: "Политика LetAppsAccessPhone = 2 запрещает всем приложениям доступ к телефонным функциям устройства. На настольном компьютере без модема это просто убирает лишние обращения приложений к службам телефонии и связанные записи в журнале событий.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::DEVICE_MOBILE,
        needs_reboot: false,
        read: read_perm_phone,
        apply: apply_perm_phone,
    },
    Tweak {
        title: "Доступ приложений к доверенным устройствам",
        desc: "Запрещает приложениям видеть доверенные устройства и подключаться к ним.",
        detail: "Твик задаёт политику LetAppsAccessTrustedDevices = 2, запрещая приложениям использовать доверенные устройства (USB-аксессуары, периферию и т. п.). Это уменьшает количество всплывающих уведомлений о новых устройствах; если вы настраиваете геймпады и оборудование через фирменные утилиты, доступ придётся вернуть.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CIRCLES_FOUR,
        needs_reboot: false,
        read: read_perm_trusted_devices,
        apply: apply_perm_trusted_devices,
    },
    Tweak {
        title: "Доступ приложений к синхронизации с устройствами",
        desc: "Запрещает приложениям синхронизировать данные с другими устройствами.",
        detail: "Политика LetAppsSyncWithDevices = 2 отключает для приложений возможность обмениваться данными с сопряжёнными устройствами. В домашней сети становится меньше служебных широковещательных пакетов и фоновых подключений; на работу Bluetooth-гарнитур и обычных USB-устройств это не влияет.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::DEVICES,
        needs_reboot: false,
        read: read_perm_sync_devices,
        apply: apply_perm_sync_devices,
    },
    Tweak {
        title: "Доступ приложений к диагностической информации о других приложениях",
        desc: "Запрещает приложениям читать диагностические данные и журналы других приложений.",
        detail: "Твик закрывает доступ через ConsentStore\\appDiagnostics и политику LetAppsGetDiagnosticInfo = 2. Сторонние программы больше не смогут запрашивать сведения о работе других приложений, а в журнале событий станет меньше служебных записей, связанных с этим API.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::APP_WINDOW,
        needs_reboot: false,
        read: read_perm_diagnostics,
        apply: apply_perm_diagnostics,
    },
    Tweak {
        title: "Доступ приложений к контактам",
        desc: "Закрывает приложениям доступ к списку контактов.",
        detail: "Твик выставляет запрет в ConsentStore\\contacts и политику LetAppsAccessContacts = 2. Почтовые клиенты и мессенджеры перестанут синхронизировать адресную книгу в фоне; на игры и браузеры это не влияет.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::ADDRESS_BOOK,
        needs_reboot: false,
        read: read_perm_contacts,
        apply: apply_perm_contacts,
    },
    Tweak {
        title: "Доступ приложений к календарю",
        desc: "Блокирует приложениям доступ к календарю.",
        detail: "Твик запрещает доступ к календарю через ConsentStore\\appointments и политику LetAppsAccessCalendar = 2. Приложения из Store и встроенный календарь не смогут читать события и напоминания, зато прекратятся фоновые синхронизации и лишние всплывающие уведомления.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CALENDAR,
        needs_reboot: false,
        read: read_perm_calendar,
        apply: apply_perm_calendar,
    },
    Tweak {
        title: "Доступ приложений к журналу вызовов",
        desc: "Запрещает приложениям читать историю звонков.",
        detail: "Политика LetAppsAccessCallHistory = 2 и запрет в ConsentStore\\phoneCallHistory закрывают приложениям доступ к журналу вызовов. На компьютере без телефонного модуля это убирает фоновые запросы к службе журнала звонков и связанные записи в событиях.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::PHONE_CALL,
        needs_reboot: false,
        read: read_perm_call_history,
        apply: apply_perm_call_history,
    },
    Tweak {
        title: "Доступ приложений к электронной почте",
        desc: "Запрещает приложениям читать и отправлять электронную почту.",
        detail: "Твик закрывает доступ к почтовому ящику для универсальных приложений: ConsentStore\\email = Deny и LetAppsAccessEmail = 2. Если вы пользуетесь почтой через браузер, это просто отключает фоновые IMAP-сессии почтового приложения; если почта настроена в приложении «Почта», оно перестанет получать письма.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::ENVELOPE,
        needs_reboot: false,
        read: read_perm_email,
        apply: apply_perm_email,
    },
    Tweak {
        title: "Доступ приложений к задачам",
        desc: "Запрещает приложениям читать и изменять список задач.",
        detail: "Твик выставляет запрет в ConsentStore\\userDataTasks и политику LetAppsAccessTasks = 2. Приложения не смогут обращаться к задачам Microsoft To Do и других совместимых сервисов, что убирает лишнюю фоновую синхронизацию.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CHECK_SQUARE,
        needs_reboot: false,
        read: read_perm_tasks,
        apply: apply_perm_tasks,
    },
    Tweak {
        title: "Доступ приложений к сообщениям",
        desc: "Блокирует приложениям доступ к SMS и MMS.",
        detail: "Твик задаёт запрет для ConsentStore\\chat и политику LetAppsAccessMessaging = 2. На настольном компьютере без модуля сотовой связи это отключает фоновые обращения приложений к службам обмена сообщениями и уменьшает число запущенных служебных процессов.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CHAT_TEXT,
        needs_reboot: false,
        read: read_perm_messaging,
        apply: apply_perm_messaging,
    },
    Tweak {
        title: "Доступ приложений к радио",
        desc: "Закрывает приложениям доступ к радиомодулям Wi-Fi и Bluetooth.",
        detail: "Твик запрещает доступ к радио через ConsentStore\\radios и политику LetAppsAccessRadios = 2. Приложения не смогут самостоятельно включать и сканировать беспроводные сети; это снижает риск фоновых сканирований и микролагов во время игры. Сами Wi-Fi и Bluetooth продолжат работать в обычном режиме.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::RADIO,
        needs_reboot: false,
        read: read_perm_radios,
        apply: apply_perm_radios,
    },
    Tweak {
        title: "Доступ приложений к устройствам Bluetooth",
        desc: "Запрещает приложениям видеть и использовать Bluetooth-устройства.",
        detail: "Твик выставляет запрет в ConsentStore\\bluetoothSync, закрывая приложениям доступ к Bluetooth-периферии. Меньше случайных подключений и опросов устройств; для проводных гарнитур и контроллеров это безопасно, а владельцам Bluetooth-геймпадов стоит проверить работу после включения.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::BLUETOOTH,
        needs_reboot: false,
        read: read_perm_bluetooth,
        apply: apply_perm_bluetooth,
    },
    Tweak {
        title: "Доступ приложений к папке \"Документы\"",
        desc: "Запрещает приложениям обращаться к папке «Документы».",
        detail: "Твик закрывает доступ к библиотеке документов через ConsentStore\\documentsLibrary. Приложения из Store не смогут читать и сохранять файлы в «Документах» без вашего участия; если вы храните там проекты и синхронизируете их с облаком, доступ лучше вернуть.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::FILE_TEXT,
        needs_reboot: false,
        read: read_perm_documents,
        apply: apply_perm_documents,
    },
    Tweak {
        title: "Доступ приложений к папке \"Изображения\"",
        desc: "Запрещает приложениям обращаться к папке «Изображения».",
        detail: "Твик выставляет запрет в ConsentStore\\picturesLibrary. Приложения не смогут автоматически подхватывать новые снимки и рисунки из папки «Изображения», а поиск по содержимому перестанет индексировать лишние файлы через этот канал.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::IMAGE,
        needs_reboot: false,
        read: read_perm_pictures,
        apply: apply_perm_pictures,
    },
    Tweak {
        title: "Доступ приложений к папке \"Видео\"",
        desc: "Закрывает приложениям доступ к папке «Видео».",
        detail: "Твик задаёт запрет для ConsentStore\\videosLibrary. Универсальные приложения перестанут сканировать папку «Видео» и обращаться к медиатеке; если вы пользуетесь сторонним плеером, он продолжит открывать файлы обычным способом.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::FILM_STRIP,
        needs_reboot: false,
        read: read_perm_videos,
        apply: apply_perm_videos,
    },
    Tweak {
        title: "Доступ приложений к другой файловой системе",
        desc: "Блокирует приложениям широкий доступ ко всей файловой системе.",
        detail: "Твик выставляет запрет в ConsentStore\\broadFileSystemAccess. Универсальные приложения лишаются возможности читать произвольные файлы за пределами своих папок; это полезно, если вы храните моды, конфиги и сохранения в отдельных каталогах и не хотите, чтобы приложения получали к ним доступ без спроса.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::FOLDERS,
        needs_reboot: false,
        read: read_perm_broad_fs,
        apply: apply_perm_broad_fs,
    },
    // ============================================================
    //  Категория «Безопасность» (5 твиков, 5 групп)
    // ============================================================
    Tweak {
        title: "AMSI",
        desc: "Отключает интерфейс AMSI, через который антивирусы и защитные механизмы проверяют скрипты перед выполнением.",
        detail: "AMSI (Antimalware Scan Interface) — это прослойка, к которой обращаются PowerShell, WSH, Office и другие компоненты, чтобы передать содержимое скрипта антивирусу на проверку. Твик записывает AmsiEnable = 0, и приложения перестают вызывать проверку. Скрипты запускаются быстрее, но снижается защита: вредоносный код может остаться незамеченным, а WmiPrvSE перестанет постоянно опрашивать антивирус. Включайте только если вы уверены в безопасности запускаемых скриптов и используете надёжный антивирус.",
        cats: &["Безопасность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::PLUGS_CONNECTED,
        needs_reboot: false,
        read: read_amsi,
        apply: apply_amsi,
    },
    Tweak {
        title: "Автошифрование",
        desc: "Предотвращает автоматическое шифрование диска BitLocker при установке Windows.",
        detail: "На современных компьютерах с TPM и входом через учётную запись Майкрософт установщик Windows может сам включить шифрование системного диска (BitLocker Device Encryption). Политика PreventDeviceEncryption = 1 запрещает это делать. Диск остаётся без прозрачного шифрования: исчезают накладные расходы на шифрование и привязка к ключам восстановления, но данные на украденном или потерянном устройстве оказываются менее защищёнными. Уже включённый BitLocker твик не отключает.",
        cats: &["Безопасность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::LOCK_SIMPLE,
        needs_reboot: false,
        read: read_auto_encryption,
        apply: apply_auto_encryption,
    },
    Tweak {
        title: "Spectre v2",
        desc: "Оставляет включённой защиту процессора от атаки Spectre Variant 2 (Branch Target Injection).",
        detail: "Spectre v2 использует спекулятивное выполнение процессора для утечки данных из памяти. Windows включает для неё барьеры (IBRS, retpoline и другие), которые на старых процессорах могут немного снижать производительность в играх. Твик не позволяет отключить эту защиту: в включённом состоянии параметры FeatureSettingsOverride и FeatureSettingsOverrideMask, отвечающие за обход митигаций, удаляются, и действуют значения Windows по умолчанию. На современных CPU с eIBRS (Intel Tiger/Alder/Raptor Lake и новее, AMD Ryzen 5000 и новее) заметного падения FPS обычно нет. Изменение вступает в силу после перезагрузки ПК.",
        cats: &["Безопасность"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::CPU,
        needs_reboot: true,
        read: read_spectre_v2,
        apply: apply_spectre_v2,
    },
    Tweak {
        title: "HDCP",
        desc: "Отключает защиту HDCP: прописывает нулевые значения RMHdcp* для NVIDIA и останавливает службы Intel HDCP.",
        detail: "HDCP — протокол защиты цифрового контента, которым шифруется видео при выводе через HDMI/DisplayPort. Твик выставляет параметры RMHdcpKeyEnable и RMHdcpEnable равными 0 во всех ветках драйвера NVIDIA в реестре и переводит службы Intel Content Protection (cphs, cplspcon) в отключённое состояние. Это может пригодиться для захвата и стриминга через HDMI-карту, подключения старых мониторов и VR-оборудования без поддержки HDCP. После обновления или переустановки драйверов значения нужно выставлять заново. Защищённые сервисы (Netflix, Blu-ray и подобные) могут перестать воспроизводить контент.",
        cats: &["Безопасность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::SHIELD_CHECK,
        needs_reboot: true,
        read: read_hdcp,
        apply: apply_hdcp,
    },
    Tweak {
        title: "Отключение дефендера Windows",
        desc: "Полностью отключает Microsoft Defender: защиту в реальном времени, службы, драйверы, задачи и уведомления Центра безопасности.",
        detail: "Твик переводит Защитник Windows в полностью отключённое состояние. Через SYSTEM-права снимается защита от подделки (TamperProtection = 0), прописываются политики DisableAntiSpyware и отключения защиты в реальном времени, поведения и проверки при открытии, службы WinDefend, WdNisSvc, Sense, SecurityHealthService и wscsvc переводятся в ручной или отключённый запуск, драйверы WdBoot, WdFilter и WdNisDrv — в ручной (не загружаются при старте), задачи Защитника отключаются. Файлы Defender остаются на диске. Изменения вступают в силу после перезагрузки ПК; выключение твика возвращает политики, службы, драйверы и Tamper Protection к штатным значениям. Внимание: без антивируса компьютер становится уязвимее — используйте только если понимаете риск или ставите сторонний антивирус.",
        cats: &["Безопасность"],
        note: "Нужна перезагрузка",
        warn: true,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::SHIELD_SLASH,
        needs_reboot: true,
        read: read_defender_disabled,
        apply: apply_defender_disabled,
    },
    // ---------- Категория «Разное» ----------
    Tweak {
        title: "NetworkThrottlingIndex",
        desc: "Ограничитель сетевой пропускной способности для потокового аудио/видео; в играх не участвует.",
        detail: "Параметр NetworkThrottlingIndex задаёт, сколько пакетов в секунду может обрабатывать потоковое мультимедиа в фоне (MMCSS). По умолчанию Windows ограничивает поток до 10 пакетов; значение 0xFFFFFFFF полностью снимает ограничение. В играх параметр не используется, а для стриминга и потокового видео на медленной сети отключение лимита может уменьшить заикания. Изменение применяется после перезагрузки Windows.",
        cats: &["Разное"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Choice {
            options: NETWORK_THROTTLING_OPTIONS,
            default: 10,
            read: read_network_throttling,
            apply: apply_network_throttling,
            display: ChoiceDisplay::Label,
        },
        icon: regular::WIFI_HIGH,
        needs_reboot: false,
        read: read_network_throttling_flag,
        apply: apply_network_throttling_flag,
    },
    Tweak {
        title: "SystemResponsiveness",
        desc: "Определяет, какую долю процессора Windows резервирует фоновым задачам мультимедиа.",
        detail: "SystemResponsiveness определяет долю процессорного времени (в процентах), которую Windows резервирует для фоновых задач мультимедиа. По умолчанию зарезервировано 20%; значение 10% отдаёт больше времени игре и часто используется в соревновательных настройках, значение 20% — штатное (например, для медиасервера). Параметр влияет на планировщик MMCSS и применяется после перезагрузки.",
        cats: &["Разное"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Choice {
            options: SYSTEM_RESPONSIVENESS_OPTIONS,
            default: 20,
            read: read_system_responsiveness,
            apply: apply_system_responsiveness,
            display: ChoiceDisplay::Label,
        },
        icon: regular::GAUGE,
        needs_reboot: false,
        read: read_system_responsiveness_flag,
        apply: apply_system_responsiveness_flag,
    },
    Tweak {
        title: "TSX",
        desc: "Включает или отключает аппаратную технологию Intel TSX; для игр почти не влияет.",
        detail: "Intel TSX (Transactional Synchronization Extensions) — аппаратная технология транзакционной памяти в процессорах Intel. Параметр DisableTsx = 1 запрещает её использование, пустое значение (по умолчанию) оставляет TSX включённой. На игры технология почти не влияет; отключение уменьшает поверхность атак и помогает избежать редких крашей в старых играх (например, Skylake), но может замедлить специализированные вычислительные библиотеки. Изменение вступает в силу после перезагрузки.",
        cats: &["Разное"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CPU,
        needs_reboot: false,
        read: read_tsx,
        apply: apply_tsx,
    },
    Tweak {
        title: "LargeSystemCache",
        desc: "Увеличивает системный кэш файлов — актуально для файловых серверов, не для игровых ПК.",
        detail: "Параметр LargeSystemCache = 1 увеличивает системный кэш файлов и заставляет Windows активнее держать файловые данные в оперативной памяти. Это полезно файловым серверам и системам с медленными HDD, но на игровых ПК не ускоряет игры и лишь расходует память. По умолчанию параметр отсутствует (0); удаление значения возвращает стандартное поведение. Требуется перезагрузка.",
        cats: &["Разное"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::DATABASE,
        needs_reboot: false,
        read: read_large_system_cache,
        apply: apply_large_system_cache,
    },
    Tweak {
        title: "Power Throttling",
        desc: "Оставляет включённым Windows Power Throttling, чтобы Windows могла сдерживать фоновые процессы через QoS и энергополитику.",
        detail: "Power Throttling позволяет Windows ограничивать фоновые процессы через QoS и энергополитику, чтобы активная игра получала больше ресурсов. По умолчанию функция включена (параметр PowerThrottlingOff отсутствует или равен 0); значение 1 полностью отключает Power Throttling. Оставляйте функцию включённой: современные версии Windows распознают игру и корректно приоритизируют её. Отключайте только для диагностики. Параметр не трогает PROCHOT, лимиты PTT/TDC/EDC, EPP, core parking и защиту от перегрева. Может потребоваться перезагрузка.",
        cats: &["Разное"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::LIGHTNING,
        needs_reboot: false,
        read: read_power_throttling,
        apply: apply_power_throttling,
    },
    Tweak {
        title: "MouseDataQueueSize",
        desc: "Определяет, сколько событий мыши хранится в буфере драйвера (по умолчанию 100).",
        detail: "MouseDataQueueSize задаёт размер буфера событий мыши в драйвере mouclass (в событиях). По умолчанию параметр отсутствует, и драйвер использует 100 событий (0x64). Наилучшее значение — 0x64 (100): занижать буфер нельзя, а повышать имеет смысл только при реальных ошибках переполнения в системном журнале; больший буфер помогает при нестабильном USB-питании. Изменение применяется после перезагрузки.",
        cats: &["Разное"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Choice {
            options: DATA_QUEUE_OPTIONS,
            default: 0,
            read: read_mouse_queue_size,
            apply: apply_mouse_queue_size,
            display: ChoiceDisplay::Label,
        },
        icon: regular::MOUSE,
        needs_reboot: false,
        read: read_mouse_queue_flag,
        apply: apply_mouse_queue_flag,
    },
    Tweak {
        title: "KeyboardDataQueueSize",
        desc: "Размер очереди событий клавиатуры; дефолт 100, трогать нет необходимости.",
        detail: "KeyboardDataQueueSize задаёт размер очереди событий клавиатуры в драйвере kbdclass. По умолчанию используется 100 событий (0x64); трогать параметр обычно не нужно. Увеличение иногда помогает старым PS/2-клавиатурам при спам-скриптах и предупреждениях «Keyboard ring buffer overflow» в журнале. Вариант «По умолчанию» удаляет значение, «Наилучшее» записывает 0x64 (100).",
        cats: &["Разное"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Choice {
            options: DATA_QUEUE_OPTIONS,
            default: 0,
            read: read_keyboard_queue_size,
            apply: apply_keyboard_queue_size,
            display: ChoiceDisplay::Label,
        },
        icon: regular::KEYBOARD,
        needs_reboot: false,
        read: read_keyboard_queue_flag,
        apply: apply_keyboard_queue_flag,
    },
    Tweak {
        title: "Windows Platform Binary Table",
        desc: "Запрещает Windows запускать исполняемый файл, опубликованный прошивкой через WPBT.",
        detail: "WPBT (Windows Platform Binary Table) позволяет прошивке материнской платы запускать исполняемый файл в Windows при загрузке. Параметр DisableWpbtExecution = 1 запрещает запуск такого файла; удаление значения (по умолчанию) оставляет WPBT включённым. Оставляйте значение по умолчанию, если используете OEM-утилиты; отключайте только после подтверждения, что прошивка запускает ненужное ПО. Настройка в UEFI предпочтительнее, если она доступна. Уже установленные программы и драйверы не удаляются.",
        cats: &["Разное"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::WINDOWS_LOGO,
        needs_reboot: false,
        read: read_wpbt,
        apply: apply_wpbt,
    },
    // ---------- Категория «Задачи»: задания планировщика Windows ----------
    Tweak {
        title: "Задачи Windows Insider (Flighting)",
        desc: "Фоновые задания программы Windows Insider подменяют системные компоненты и отправляют отчёты о тестировании новых функций.",
        detail: "Отключает четыре задачи: Flighting\\OneSettings\\RefreshCache, Flighting\\FeatureConfig\\UsageDataFlushing, Flighting\\FeatureConfig\\ReconcileFeatures и Flighting\\FeatureConfig\\UsageDataReporting. Они относятся к программе предпросмотра Windows Insider: обновляют конфигурацию функций, отправляют данные об использовании и согласуют набор компонентов. Если вы не участвуете в программе Insider, задачи можно спокойно отключить; отсутствующие в системе задачи пропускаются.",
        cats: &["Задачи"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::WINDOWS_LOGO,
        needs_reboot: false,
        read: read_tasks_flighting,
        apply: apply_tasks_flighting,
    },
    Tweak {
        title: "Карты и локация",
        desc: "Следит за актуальностью офлайн-карт и показывает системные уведомления о местоположении.",
        detail: "Отключает задачи MapsToastTask и MapsUpdateTask (загрузка офлайн-карт и уведомления приложения «Карты»), а также Location\\Notifications и Location\\WindowsActionDialog (системные уведомления и диалоги, связанные с геолокацией). На настольном ПК без GPS задачи обычно не нужны; после отключения перестанут приходить уведомления о местоположении и обновления карт.",
        cats: &["Задачи"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::MAP_TRIFOLD,
        needs_reboot: false,
        read: read_tasks_maps,
        apply: apply_tasks_maps,
    },
    Tweak {
        title: "Мобильная сеть",
        desc: "Обновляет метаданные операторов мобильной связи для сотовых модемов и SIM-карт.",
        detail: "Отключает задачу Mobile Broadband Accounts\\MNO Metadata Parser. Она периодически загружает справочник операторов (MNO) для мобильных широкополосных подключений. Если на ПК нет сотового модема или SIM-карты, задача не нужна.",
        cats: &["Задачи"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::BROADCAST,
        needs_reboot: false,
        read: read_tasks_mobile,
        apply: apply_tasks_mobile,
    },
    Tweak {
        title: "Авто-определение прокси",
        desc: "Задача Proxy инициирует быструю оценку томов Autochk сразу после входа в систему.",
        detail: "Отключает задачу Autochk\\Proxy. Она запускается после входа в систему и проверяет, не нужно ли выполнить отложенную проверку диска (chkdsk) при следующей перезагрузке, а также связана с определением параметров прокси. Если вы редко выключаете ПК кнопкой питания и не используете прокси, фоновую задачу можно отключить. При включённой задаче Windows проверяет тома после некорректного завершения работы.",
        cats: &["Задачи"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::GLOBE,
        needs_reboot: false,
        read: read_tasks_proxy,
        apply: apply_tasks_proxy,
    },
    Tweak {
        title: "Авто-проверка производительности",
        desc: "Режим простоя запускает тест WinSAT, оценивающий графику, память и SSD для индекса Experience Index.",
        detail: "Отключает задачу Maintenance\\WinSAT. Windows периодически запускает WinSAT в простое, чтобы измерить производительность процессора, памяти, графики и диска и обновить индекс производительности. Тест нагружает систему и может будить диски; ручной запуск WinSAT по-прежнему доступен.",
        cats: &["Задачи"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::GAUGE,
        needs_reboot: false,
        read: read_tasks_winsat,
        apply: apply_tasks_winsat,
    },
    Tweak {
        title: "Установка и удаление языков",
        desc: "Контролирует загрузку, синхронизацию и очистку языковых компонентов после изменения настроек региона.",
        detail: "Отключает пять задач: International\\Synchronize Language Settings, LanguageComponentsInstaller\\Installation, LanguageComponentsInstaller\\ReconcileLanguageResources, LanguageComponentsInstaller\\Uninstallation и MUI\\LPRemove. Они обслуживают установку, удаление и синхронизацию языковых пакетов и компонентов интерфейса. Если язык и раскладка уже настроены, задачи можно отключить; для установки нового языка их потребуется включить обратно.",
        cats: &["Задачи"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::TRANSLATE,
        needs_reboot: false,
        read: read_tasks_languages,
        apply: apply_tasks_languages,
    },
    Tweak {
        title: "Синхронизация Microsoft",
        desc: "Синхронизирует персональные настройки аккаунта Microsoft между устройствами.",
        detail: "Отключает задачи SettingSync\\BackgroundUploadTask и SettingSync\\NetworkStateChangeTask. Они запускают фоновую загрузку параметров учётной записи (темы, паролей, раскладки, настроек проводника) при изменении сети. Если вы используете локальную учётную запись или не хотите синхронизировать настройки между устройствами, задачи можно отключить.",
        cats: &["Задачи"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CLOUD_ARROW_UP,
        needs_reboot: false,
        read: read_tasks_settingsync,
        apply: apply_tasks_settingsync,
    },
    Tweak {
        title: "Microsoft Store",
        desc: "Контролирует лицензии Store, перечень запрещённых приложений и возможность пуш-установки программ.",
        detail: "Отключает задачи PushToInstall\\Registration и PushToInstall\\LoginCheck. Служба PushToInstall отвечает за удалённую установку приложений из Microsoft Store на устройство и проверку входа в учётную запись. Если вы не пользуетесь Store и ставите программы из других источников, задачи можно отключить; уже установленные приложения продолжат работать.",
        cats: &["Задачи"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::SHOPPING_BAG,
        needs_reboot: false,
        read: read_tasks_store,
        apply: apply_tasks_store,
    },
    Tweak {
        title: "Задачи для анализа",
        desc: "Комплект задач RAC и Power Efficiency собирает метрики быстродействия и энергоэффективности ПК во время простоя.",
        detail: "Отключает задачи Power Efficiency Diagnostics\\AnalyzeSystem (анализ энергоэффективности и сбор отчётов о причинах повышенного расхода энергии) и AppListBackup\\Backup (резервное копирование списка установленных приложений для восстановления и диагностики). После отключения Windows перестанет собирать эти метрики в фоне; отчёты можно запустить вручную.",
        cats: &["Задачи"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CHART_LINE_UP,
        needs_reboot: false,
        read: read_tasks_analysis,
        apply: apply_tasks_analysis,
    },
    Tweak {
        title: "Задачи для диагностики",
        desc: "Большой пул диагностических задач проверяет файловую систему, память и хранилище, планируя автоматический ремонт.",
        detail: "Отключает 15 задач диагностики и обслуживания: Chkdsk\\ProactiveScan, Diagnosis\\RecommendedTroubleshootingScanner, Diagnosis\\Scheduled, DiskDiagnostic\\Microsoft-Windows-DiskDiagnosticDataCollector и DiskDiagnosticResolver, DiskFootprint\\Diagnostics, DiskFootprint\\StorageSense, MemoryDiagnostic\\RunFullMemoryDiagnostic, MemoryDiagnostic\\ProcessMemoryDiagnosticEvents, MemoryDiagnostic\\CorruptionDetector, MemoryDiagnostic\\DecompressionFailureDetector, BrokerInfrastructure\\BgTaskRegistrationMaintenanceTask, ApplicationData\\appuriverifierdaily, ApplicationData\\appuriverifierinstall и WindowsColorSystem\\Calibration Loader. Они проверяют диски и память, собирают диагностические данные, запускают обслуживание и калибровку цветов. Задача Power Efficiency Diagnostics\\AnalyzeSystem относится к твику «Задачи для анализа». Отключение уменьшает фоновую активность и избавляет от внезапных проверок, но автоматическая диагностика проблем выполняться не будет. Отсутствующие в системе задачи пропускаются.",
        cats: &["Задачи"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::WRENCH,
        needs_reboot: false,
        read: read_tasks_diagnostics,
        apply: apply_tasks_diagnostics,
    },
    Tweak {
        title: "Удалённое управление",
        desc: "Задание RemoteAssistance готовит систему к сеансу помощи через msra.exe и прослушивает приглашения MSTSC.",
        detail: "Отключает задачу RemoteAssistance\\RemoteAssistanceTask. Она обслуживает встроенное «Удалённое управление» Windows: принимает приглашения на сеанс помощи и подготавливает окружение для msra.exe. Если вы не пользуетесь удалённой поддержкой, задача не нужна.",
        cats: &["Задачи"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::DESKTOP,
        needs_reboot: false,
        read: read_tasks_remote_assistance,
        apply: apply_tasks_remote_assistance,
    },
    Tweak {
        title: "Обновление политики",
        desc: "Корпоративные задания для AD Rights Management, Work Folders и профилей roaming.",
        detail: "Отключает четыре задачи: AD RMS Rights Policy Template Management (Automated) и (Manual) из папки Active Directory Rights Management Services Client, а также User Profile Service\\HiveUploadTask и Work Folders\\Work Folders Logon Synchronization. Они обновляют шаблоны политик AD RMS, выгружают профиль пользователя и синхронизируют рабочие папки при входе. На домашнем ПК без корпоративной инфраструктуры задачи можно отключить.",
        cats: &["Задачи"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::BUILDINGS,
        needs_reboot: false,
        read: read_tasks_policy,
        apply: apply_tasks_policy,
    },
    Tweak {
        title: "Задачи, связанные с HDD",
        desc: "Плановая дефрагментация и сканирование целостности данных классических HDD.",
        detail: "Отключает задачи Data Integrity Scan\\Data Integrity Scan, Data Integrity Scan\\Data Integrity Scan for Crash Recovery, Data Integrity Scan\\Data Integrity Check And Scan и Defrag\\ScheduledDefrag. Windows перестанет автоматически проверять целостность данных и запускать плановую дефрагментацию дисков (на SSD — оптимизацию/TRIM). Для SSD это допустимо, но на классических HDD лучше оставить задачу или запускать дефрагментацию вручную.",
        cats: &["Задачи"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::HARD_DRIVES,
        needs_reboot: false,
        read: read_tasks_hdd,
        apply: apply_tasks_hdd,
    },

    // ============================================================
    //  Конфиденциальность (перенесено из Win 10 Tweaker)
    // ============================================================
    Tweak {
        title: "Отключить рекламный идентификатор и рекламу",
        desc: "Убирает рекламный ID Windows и отключает рекламные рекомендации в меню Пуск, параметрах и уведомлениях.",
        detail: "Windows присваивает профилю рекламный идентификатор и использует его для подбора рекламы и рекомендаций. Твик обнуляет AdvertisingInfo\\Enabled, включает политику DisabledByGroupPolicy и выключает подписанные рекламные блоки ContentDeliveryManager. Обратное действие возвращает идентификатор и стандартное поведение рекомендаций.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::BROADCAST,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_ad_id,
        apply: crate::tweaks_extra::apply_w10t_ad_id,
    },
    Tweak {
        title: "Отключить телеметрию NVIDIA",
        desc: "Останавливает и отключает службу NvTelemetryContainer, а также задачи NvTmRep/NvTmMon/NvTmRepOnLogon.",
        detail: "Драйверы NVIDIA устанавливают службу телеметрии и несколько задач планировщика, которые собирают статистику использования. Твик переводит службу NvTelemetryContainer в отключённое состояние и выключает её задачи. Если компоненты NVIDIA не установлены, твик будет недоступен. GeForce Experience может перестать работать корректно.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::GRAPHICS_CARD,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_nv_telemetry,
        apply: crate::tweaks_extra::apply_w10t_nv_telemetry,
    },
    Tweak {
        title: "Отключить эксперименты Microsoft",
        desc: "Запрещает Windows проводить экспериментальные изменения и A/B-тесты на компьютере.",
        detail: "В PolicyManager есть параметр AllowExperimentation: при значении 1 Microsoft может удалённо включать экспериментальные функции и менять поведение системы. Твик записывает AllowExperimentation=0 в HKLM\\SOFTWARE\\Microsoft\\PolicyManager\\current\\device\\System. Возврат удаляет значение.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::SPARKLE,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_experiments,
        apply: crate::tweaks_extra::apply_w10t_experiments,
    },
    Tweak {
        title: "Отключить фоновое обновление синтеза речи",
        desc: "Отключает задачу SpeechModelDownloadTask, которая в фоне скачивает обновления моделей синтеза речи.",
        detail: "Задача \\Microsoft\\Windows\\Speech\\SpeechModelDownloadTask периодически загружает новые голосовые модели без ведома пользователя. Твик отключает её через планировщик заданий. Если задача отсутствует в системе, твик будет недоступен.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CHAT_CIRCLE_DOTS,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_speech_task,
        apply: crate::tweaks_extra::apply_w10t_speech_task,
    },
    Tweak {
        title: "Отключить телеметрию Microsoft Office",
        desc: "Выключает задачи планировщика, которые собирают и отправляют телеметрию Office.",
        detail: "Office устанавливает задачи OfficeTelemetryAgentLogOn/AgentFallBack, Office ClickToRun Service Monitor и Office 15 Subscription Heartbeat. Твик отключает все найденные задачи из этого набора. Если Office не установлен, твик будет недоступен.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::FILE_TEXT,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_office_telemetry,
        apply: crate::tweaks_extra::apply_w10t_office_telemetry,
    },
    Tweak {
        title: "Отключить службу сбора журнала событий (Wecsvc)",
        desc: "Останавливает и отключает службу Windows Event Collector, собирающую данные журнала событий.",
        detail: "Служба Wecsvc отвечает за сбор и пересылку событий журнала Windows. Твик переводит её в отключённое состояние (Start=4) и останавливает. При выключении возвращает ручной запуск (Start=3). Служба нужна только при централизованном сборе событий.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::NOTEBOOK,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_wecsvc,
        apply: crate::tweaks_extra::apply_w10t_wecsvc,
    },

    // ============================================================
    //  Контекстное меню (перенесено из Win 10 Tweaker)
    // ============================================================
    Tweak {
        title: "Стать владельцем и получить полный доступ",
        desc: "Добавляет в контекстное меню файлов и папок пункт для получения прав владельца и полного доступа.",
        detail: "Пункт запускает takeown и icacls от имени администратора с запросом UAC: объект становится доступен группе «Администраторы». Это удобно, когда система не даёт изменить или удалить файл. ВНИМАНИЕ: команда рекурсивно меняет владельца и права — применяйте только к тем объектам, с которыми действительно нужно работать.",
        cats: &["Кастомизация"],
        note: "Опасно: меняет владельца и права доступа к файлам.",
        warn: true,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::CERTIFICATE,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_take_ownership,
        apply: crate::tweaks_extra::apply_w10t_take_ownership,
    },
    Tweak {
        title: "Открыть командную строку в папке",
        desc: "Добавляет пункт «Открыть командную строку» в меню папок и фона папок.",
        detail: "В контекстном меню папок появляется команда, открывающая cmd.exe с переходом в текущую папку (pushd). Работает для обычного клика по папке и по свободному месту внутри папки.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::TERMINAL_WINDOW,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_cmd_here,
        apply: crate::tweaks_extra::apply_w10t_cmd_here,
    },
    Tweak {
        title: "Получить SHA-256 в контекстном меню",
        desc: "Добавляет в меню файлов пункт, который считает SHA-256 и копирует хеш в буфер обмена.",
        detail: "Пункт запускает PowerShell без окна: Get-FileHash -Algorithm SHA256 для выбранного файла, результат копируется в буфер обмена. В отличие от Win 10 Tweaker здесь один алгоритм SHA-256, а не подменю из MD5/SHA1/SHA256/SHA384/SHA512 — этого достаточно для проверки контрольной суммы.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::FILE_MAGNIFYING_GLASS,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_hash_verb,
        apply: crate::tweaks_extra::apply_w10t_hash_verb,
    },
    Tweak {
        title: "Копировать изображение в буфер обмена",
        desc: "Добавляет в контекстное меню изображений пункт, копирующий в буфер само изображение, а не файл.",
        detail: "Пункт (только для типов изображений, которые Windows распознаёт как image) запускает PowerShell: загружает картинку через System.Drawing и помещает её в буфер обмена. Удобно для вставки в редакторы и чаты без открытия файла.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::IMAGE,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_copy_image,
        apply: crate::tweaks_extra::apply_w10t_copy_image,
    },
    Tweak {
        title: "Открывать .nfo в Блокноте",
        desc: "Назначает файлам .nfo открытие в Блокноте в текущем профиле пользователя.",
        detail: "Windows считает .nfo системным файлом и открывает его не тем редактором. Твик создаёт пользовательское сопоставление HKCU\\Software\\Classes\\.nfo = txtfile, поэтому .nfo открывается Блокнотом. Настройка действует только для текущего пользователя и легко откатывается.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::NOTEBOOK,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_nfo_notepad,
        apply: crate::tweaks_extra::apply_w10t_nfo_notepad,
    },

    // ============================================================
    //  Интерфейс (перенесено из Win 10 Tweaker)
    // ============================================================
    Tweak {
        title: "Показывать расширения файлов",
        desc: "Отключает скрытие расширений в Проводнике: файлы снова показывают .exe, .txt и другие окончания.",
        detail: "По умолчанию Проводник скрывает расширения известных типов, из-за чего легко перепутать документ и исполняемый файл. Твик устанавливает HideFileExt=0 в HKCU\\...\\Explorer\\Advanced. Чтобы изменения сразу появились в уже открытых окнах, перезапустите Проводник или войдите заново.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::FILES,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_show_ext,
        apply: crate::tweaks_extra::apply_w10t_show_ext,
    },
    Tweak {
        title: "Открывать «Этот компьютер» по Win+E",
        desc: "Заставляет сочетание Win+E открывать «Этот компьютер», а не «Быстрый доступ».",
        detail: "Параметр LaunchTo=1 в HKCU\\...\\Explorer\\Advanced меняет стартовую папку Проводника для Win+E. Выключение удаляет значение и возвращает стандартное поведение Windows.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::FOLDER_OPEN,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_launch_to,
        apply: crate::tweaks_extra::apply_w10t_launch_to,
    },
    Tweak {
        title: "Показывать скрытые системные файлы",
        desc: "Включает отображение скрытых системных файлов и папок в Проводнике.",
        detail: "Устанавливает ShowSuperHidden=1 в HKCU\\...\\Explorer\\Advanced. Системные файлы вроде desktop.ini и папки с атрибутом «системный» становятся видимыми. Это аналог пункта контекстного меню Win 10 Tweaker «Показать/Скрыть системные папки», но в виде обычного переключателя.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::EYE_SLASH,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_super_hidden,
        apply: crate::tweaks_extra::apply_w10t_super_hidden,
    },
    Tweak {
        title: "Ярлыки без стрелок",
        desc: "Убирает стрелку-оверлей с ярлыков на рабочем столе и в Проводнике.",
        detail: "Твик прописывает в Shell Icons значение 29 с пустой иконкой shell32.dll,-50. Для применения перезапустите Проводник или выйдите из системы: кэш иконок обновляется при новом входе.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::LINK,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_no_shortcut_arrow,
        apply: crate::tweaks_extra::apply_w10t_no_shortcut_arrow,
    },
    Tweak {
        title: "Названия ярлыков без приставки «Ярлык для»",
        desc: "Убирает автоматическую приставку «Ярлык для» и суффикс «– Ярлык» у новых ярлыков.",
        detail: "Твик задаёт шаблон имени ShortcutNameTemplate=%s.lnk в HKCU\\...\\Explorer\\NamingTemplates. Новые ярлыки получают имя исходного файла без лишних слов; уже созданные ярлыки не переименовываются.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::NOTE_PENCIL,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_shortcut_suffix,
        apply: crate::tweaks_extra::apply_w10t_shortcut_suffix,
    },
    Tweak {
        title: "Классическое контекстное меню Windows 11",
        desc: "Возвращает в Windows 11 полное классическое контекстное меню вместо сокращённого.",
        detail: "Создаётся ключ CLSID {86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\\InprocServer32 в HKCU\\Software\\Classes, который отключает новое сокращённое меню Windows 11. На Windows 10 твик не даёт видимого эффекта. Для вступления в силу перезапустите Проводник.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::WINDOWS_LOGO,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_win11_context_menu,
        apply: crate::tweaks_extra::apply_w10t_win11_context_menu,
    },
    Tweak {
        title: "Ускорить появление превью на панели задач",
        desc: "Уменьшает задержку перед показом миниатюр окон при наведении на панель задач.",
        detail: "Параметр ExtendedUIHoverTime=50 (мс) ускоряет появление превью. Выключение удаляет значение, возвращая стандартную задержку Windows (около 400 мс).",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::LIGHTNING,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_taskbar_preview,
        apply: crate::tweaks_extra::apply_w10t_taskbar_preview,
    },
    Tweak {
        title: "Ускорить мерцание курсора",
        desc: "Увеличивает частоту мигания текстового курсора в полях ввода.",
        detail: "CursorBlinkRate=200 (мс) в HKCU\\Control Panel\\Desktop ускоряет мерцание курсора. Выключение удаляет значение и возвращает стандартные 530 мс. Изменение подхватывается после повторного входа в систему или перезапуска приложений.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CURSOR,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_cursor_blink,
        apply: crate::tweaks_extra::apply_w10t_cursor_blink,
    },
    Tweak {
        title: "Тонкий скроллбар",
        desc: "Делает полосы прокрутки в окнах тоньше примерно на 17%.",
        detail: "Параметры ScrollWidth и ScrollHeight в WindowMetrics меняются со стандартных -255 на -212. При выключении значения удаляются и возвращается стандартная ширина. Изменения видны после перезапуска приложений или повторного входа.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::MONITOR,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_thin_scrollbar,
        apply: crate::tweaks_extra::apply_w10t_thin_scrollbar,
    },

    // ============================================================
    //  Система (перенесено из Win 10 Tweaker)
    // ============================================================
    Tweak {
        title: "Отключить UAC (Контроль учётных записей)",
        desc: "Полностью отключает запросы UAC и уведомления контроля учётных записей.",
        detail: "Твик выключает EnableLUA, ConsentPromptBehaviorAdmin и PromptOnSecureDesktop. После перезагрузки Windows перестанет показывать запросы прав администратора и значки щита. ВНИМАНИЕ: это серьёзно снижает защиту системы — любая программа сможет повышать права без подтверждения. Включайте только осознанно.",
        cats: &["Безопасность"],
        note: "Опасно: отключает контроль учётных записей. Требуется перезагрузка.",
        warn: true,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::SHIELD_WARNING,
        needs_reboot: true,
        read: crate::tweaks_extra::read_w10t_uac,
        apply: crate::tweaks_extra::apply_w10t_uac,
    },
    Tweak {
        title: "Отключить SmartScreen",
        desc: "Отключает фильтр SmartScreen для приложений и проверку веб-содержимого.",
        detail: "Твик выключает SmartScreenEnabled в Explorer, политику EnableSmartScreen и проверку веб-контента в AppHost. Windows перестанет предупреждать о запуске неизвестных программ и опасных сайтах. ВНИМАНИЕ: снижает защиту от вредоносных файлов и фишинга.",
        cats: &["Безопасность"],
        note: "Опасно: отключает проверку SmartScreen.",
        warn: true,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::SHIELD_SLASH,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_smartscreen,
        apply: crate::tweaks_extra::apply_w10t_smartscreen,
    },
    Tweak {
        title: "Отключить Cortana",
        desc: "Запрещает Cortana и отключает её поиск в текущем профиле.",
        detail: "Устанавливается политика AllowCortana=0 и CortanaEnabled=0. Cortana перестаёт запускаться и отвечать на запросы; поиск Windows продолжает работать без ассистента. При выключении оба значения удаляются.",
        cats: &["Приватность"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::MAGNIFYING_GLASS,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_cortana,
        apply: crate::tweaks_extra::apply_w10t_cortana,
    },
    Tweak {
        title: "Запретить автозапуск съёмных носителей",
        desc: "Полностью отключает автозапуск (AutoRun) для всех типов дисков и флешек.",
        detail: "NoDriveTypeAutoRun=0xFF запрещает Windows автоматически открывать и запускать содержимое съёмных носителей. Это защищает от вредоносных autorun-файлов. При выключении возвращается стандартное значение 0x91.",
        cats: &["Безопасность"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::PLUGS_CONNECTED,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_no_autorun,
        apply: crate::tweaks_extra::apply_w10t_no_autorun,
    },
    Tweak {
        title: "Переключение раскладки по Ctrl+Shift",
        desc: "Меняет стандартное сочетание смены языка с Alt+Shift на Ctrl+Shift.",
        detail: "В HKCU\\Keyboard Layout\\Toggle записываются значения Hotkey, Language Hotkey и Layout Hotkey = 2 (Ctrl+Shift). Выключение удаляет значения и возвращает системные настройки по умолчанию.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::KEYBOARD,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_ctrl_shift,
        apply: crate::tweaks_extra::apply_w10t_ctrl_shift,
    },
    Tweak {
        title: "Отключить зарезервированное хранилище",
        desc: "Запрещает Windows резервировать несколько гигабайт диска под обновления и временные файлы.",
        detail: "Параметр ShippedWithReserves=0 в ReserveManager отключает зарезервированное хранилище. Место на системном диске освобождается, но обновлениям может потребоваться больше свободного места. Изменение вступает в силу после перезагрузки.",
        cats: &["Базовое"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::DATABASE,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_reserved_storage,
        apply: crate::tweaks_extra::apply_w10t_reserved_storage,
    },
    Tweak {
        title: "Отключить файл гибернации",
        desc: "Отключает гибернацию и удаляет файл hiberfil.sys, освобождая место на системном диске.",
        detail: "Выполняется команда powercfg /h off: гибернация и быстрый запуск перестают работать, файл hiberfil.sys удаляется. Включение возвращает гибернацию командой powercfg /h on. На ноутбуках отключать гибернацию стоит с осторожностью.",
        cats: &["Разное"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::POWER,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_hibernation,
        apply: crate::tweaks_extra::apply_w10t_hibernation,
    },
    Tweak {
        title: "Включать NumLock при загрузке",
        desc: "Автоматически включает NumLock при входе в Windows.",
        detail: "InitialKeyboardIndicators=2 в HKCU\\Control Panel\\Keyboard включает цифровой блок при загрузке. Выключение записывает 0. На некоторых системах с быстрым запуском настройка применяется после полной перезагрузки.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::KEYBOARD,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_numlock,
        apply: crate::tweaks_extra::apply_w10t_numlock,
    },
    Tweak {
        title: "Отключить центр уведомлений",
        desc: "Полностью отключает всплывающие уведомления и центр уведомлений Windows.",
        detail: "ToastEnabled=0 в PushNotifications запрещает показ любых тостовых уведомлений. Настройка обратима: выключение возвращает значение 1.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::BELL_RINGING,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_notification_center,
        apply: crate::tweaks_extra::apply_w10t_notification_center,
    },
    Tweak {
        title: "Отключить предложение завершить настройку",
        desc: "Убирает навязчивое предложение «Завершить настройку» после обновлений и перезагрузок.",
        detail: "ScoobeSystemSettingEnabled=0 в UserProfileEngagement отключает напоминания о завершении настройки Windows. Возврат записывает 1.",
        cats: &["Кастомизация"],
        note: "",
        warn: false,
        positive: false,
        kind: TweakKind::Toggle,
        icon: regular::CHECK_CIRCLE,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_scoobe,
        apply: crate::tweaks_extra::apply_w10t_scoobe,
    },
    Tweak {
        title: "Классическое меню загрузки по F8",
        desc: "Возвращает возможность вызывать меню дополнительных вариантов загрузки клавишей F8.",
        detail: "Команда bcdedit /set {current} bootmenupolicy legacy включает классическое меню загрузки с F8; standard возвращает меню Windows 10/11. ВНИМАНИЕ: изменение затрагивает конфигурацию загрузки BCD — применяйте, только если понимаете последствия.",
        cats: &["Разное"],
        note: "Опасно: изменяет конфигурацию загрузчика BCD.",
        warn: true,
        positive: true,
        kind: TweakKind::Toggle,
        icon: regular::GAUGE,
        needs_reboot: false,
        read: crate::tweaks_extra::read_w10t_f8_boot,
        apply: crate::tweaks_extra::apply_w10t_f8_boot,
    },
];

pub fn read_state(t: &Tweak) -> Option<bool> {
    (t.read)()
}

pub fn apply_tweak(t: &Tweak, on: bool) -> Result<(), String> {
    (t.apply)(on)
}

// ============================================================
//  Общие помощники для твиков с набором значений реестра
// ============================================================

type U32Val = (Hive, &'static str, &'static str, u32);
type DelVal = (Hive, &'static str, &'static str);

fn write_u32(vals: &[U32Val]) -> Result<(), String> {
    for &(h, k, n, v) in vals {
        sys::reg_set_u32(h, k, n, v)?;
    }
    Ok(())
}

fn delete_vals(vals: &[DelVal]) -> Result<(), String> {
    let mut first: Option<String> = None;
    for &(h, k, n) in vals {
        if let Err(e) = sys::reg_delete_val(h, k, n) {
            if first.is_none() {
                first = Some(e);
            }
        }
    }
    match first {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

fn u32_match(vals: &[U32Val]) -> bool {
    vals.iter()
        .all(|&(h, k, n, v)| sys::reg_get_u32(h, k, n) == Some(v))
}

fn keys_of(vals: &[U32Val]) -> Vec<DelVal> {
    vals.iter().map(|&(h, k, n, _)| (h, k, n)).collect()
}

/// Целевое значение одного параметра реестра для включённого и выключенного твика.
#[derive(Clone, Copy)]
enum RegTarget {
    U32(u32),
    Str(&'static str),
    Delete,
}

/// (куст, путь, имя значения, значение при вкл, значение при выкл).
type ValSpec = (Hive, &'static str, &'static str, RegTarget, RegTarget);

fn is_value_absent(h: Hive, key: &str, name: &str) -> bool {
    sys::reg_get_u32(h, key, name).is_none()
        && sys::reg_get_str(h, key, name).is_none()
        && sys::reg_get_binary(h, key, name).is_none()
}

fn apply_specs(on: bool, specs: &[ValSpec]) -> Result<(), String> {
    for &(h, key, name, on_v, off_v) in specs {
        match if on { on_v } else { off_v } {
            RegTarget::U32(x) => sys::reg_set_u32(h, key, name, x)?,
            RegTarget::Str(s) => sys::reg_set_str(h, key, name, s)?,
            RegTarget::Delete => sys::reg_delete_val(h, key, name)?,
        }
    }
    Ok(())
}

fn specs_match(on: bool, specs: &[ValSpec]) -> bool {
    specs.iter().all(|&(h, key, name, on_v, off_v)| match if on { on_v } else { off_v } {
        RegTarget::U32(x) => sys::reg_get_u32(h, key, name) == Some(x),
        RegTarget::Str(s) => sys::reg_get_str(h, key, name).as_deref() == Some(s),
        RegTarget::Delete => is_value_absent(h, key, name),
    })
}

// ============================================================
//  Общие помощники для твиков приватности (задачи и службы)
// ============================================================

/// Все существующие задачи из списка отключены. `None` — ни одной задачи нет.
pub(crate) fn all_tasks_disabled(paths: &[&str]) -> Option<bool> {
    let mut found = false;
    for p in paths {
        if let Some(disabled) = sys::task_disabled(p) {
            found = true;
            if !disabled {
                return Some(false);
            }
        }
    }
    found.then_some(true)
}

/// Отключает (`disabled = true`) или включает все существующие задачи из списка.
///
/// Некоторые системные задачи защищены Windows и не меняют состояние даже от
/// имени администратора («Отказано в доступе»). Если остальные задачи набора
/// успешно переведены в целевое состояние, такие задачи пропускаются; ошибка
/// возвращается только когда цель не достигнута.
pub(crate) fn set_tasks_disabled(paths: &[&str], disabled: bool) -> Result<(), String> {
    let existing: Vec<&str> = paths
        .iter()
        .copied()
        .filter(|p| sys::task_disabled(p).is_some())
        .collect();
    if existing.is_empty() {
        return Ok(());
    }
    let mut errors: Vec<String> = Vec::new();
    for p in &existing {
        if let Err(e) = sys::set_task_enabled(p, !disabled) {
            errors.push(e);
        }
    }
    sys::invalidate_task_cache();
    let reached = match all_tasks_disabled(paths) {
        Some(all_disabled) => all_disabled == disabled,
        None => true,
    };
    if reached {
        Ok(())
    } else {
        Err(errors.into_iter().next().unwrap_or_else(|| {
            "не удалось изменить задачи планировщика".to_string()
        }))
    }
}

/// Переводит существующие службы в отключённое состояние (`Start = 4`),
/// а при выключении твика возвращает им тип запуска по умолчанию.
fn set_services_disabled(services: &[(&str, u32)], disabled: bool) -> Result<(), String> {
    let present: Vec<&str> = services
        .iter()
        .filter(|(name, _)| svc_start(name).is_some())
        .map(|(name, _)| *name)
        .collect();
    for &(name, default_start) in services {
        if present.contains(&name) {
            let key = svc_key(name);
            sys::reg_set_u32(
                Hive::Hklm,
                &key,
                "Start",
                if disabled { 4 } else { default_start },
            )?;
        }
    }
    if disabled {
        for name in present {
            let _ = sys::run_sc(&["stop", name]);
        }
    }
    Ok(())
}

fn services_all_disabled(services: &[(&str, u32)]) -> Option<bool> {
    let mut found = false;
    for &(name, _) in services {
        if let Some(start) = svc_start(name) {
            found = true;
            if start != 4 {
                return Some(false);
            }
        }
    }
    found.then_some(true)
}

// ============================================================
//  Общие помощники для служб
// ============================================================

pub(crate) fn svc_key(name: &str) -> String {
    format!("SYSTEM\\CurrentControlSet\\Services\\{}", name)
}

/// Тип запуска службы из реестра (2 — авто, 3 — вручную, 4 — отключена).
/// `None` — службы нет в системе (например, DiagTrack вырезан сборкой).
pub(crate) fn svc_start(name: &str) -> Option<u32> {
    sys::reg_get_u32(Hive::Hklm, &svc_key(name), "Start")
}

/// Меняет тип запуска службы через `sc.exe` и при необходимости запускает/останавливает её.
/// `run`: `Some(true)` — запустить, `Some(false)` — остановить, `None` — не трогать.
fn svc_apply(name: &str, start: &str, run: Option<bool>) -> Result<(), String> {
    let res = sys::run_sc(&["config", name, "start=", start]);
    match run {
        Some(true) => {
            let _ = sys::run_sc(&["start", name]);
        }
        Some(false) => {
            let _ = sys::run_sc(&["stop", name]);
        }
        None => {}
    }
    res.map(|_| ())
}

// ============================================================
//  1. Акселерация мыши
// ============================================================

// Windows хранит эти параметры как REG_SZ ("0"/"6"/"10"), поэтому читаем и пишем строки.
const MOUSE_KEY: &str = "Control Panel\\Mouse";

fn read_mouse_accel() -> Option<bool> {
    let speed = sys::reg_get_num(Hive::Hkcu, MOUSE_KEY, "MouseSpeed").unwrap_or(1);
    let t1 = sys::reg_get_num(Hive::Hkcu, MOUSE_KEY, "MouseThreshold1").unwrap_or(6);
    let t2 = sys::reg_get_num(Hive::Hkcu, MOUSE_KEY, "MouseThreshold2").unwrap_or(10);
    Some(speed == 0 && t1 == 0 && t2 == 0)
}

fn apply_mouse_accel(on: bool) -> Result<(), String> {
    let (speed, t1, t2) = if on { ("0", "0", "0") } else { ("1", "6", "10") };
    sys::reg_set_str(Hive::Hkcu, MOUSE_KEY, "MouseSpeed", speed)?;
    sys::reg_set_str(Hive::Hkcu, MOUSE_KEY, "MouseThreshold1", t1)?;
    sys::reg_set_str(Hive::Hkcu, MOUSE_KEY, "MouseThreshold2", t2)?;
    // Применяем сразу, не дожидаясь перезахода в систему.
    sys::apply_mouse_accel_system(on);
    Ok(())
}

// ============================================================
//  2. Автообновление драйверов при запуске системы
// ============================================================

const DRIVER_SEARCH: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\DriverSearching";
const WU_POLICY: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsUpdate";

fn read_driver_update() -> Option<bool> {
    // Включено: Windows Update не ищет драйверы (0), а сами драйверы исключены из обновлений (1).
    let search = sys::reg_get_num(Hive::Hklm, DRIVER_SEARCH, "SearchOrderConfig").unwrap_or(1);
    let exclude = sys::reg_get_num(Hive::Hklm, WU_POLICY, "ExcludeWUDriversInQualityUpdate").unwrap_or(0);
    Some(search == 0 && exclude == 1)
}

fn apply_driver_update(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hklm, DRIVER_SEARCH, "SearchOrderConfig", 0)?;
        sys::reg_set_u32(Hive::Hklm, WU_POLICY, "ExcludeWUDriversInQualityUpdate", 1)
    } else {
        sys::reg_set_u32(Hive::Hklm, DRIVER_SEARCH, "SearchOrderConfig", 1)?;
        sys::reg_delete_val(Hive::Hklm, WU_POLICY, "ExcludeWUDriversInQualityUpdate")
    }
}

// ============================================================
//  3. Автообновление карт
// ============================================================

fn read_maps_update() -> Option<bool> {
    // MapsBroker отключена (Start = 4) — автоматическая подкачка офлайн-карт остановлена.
    svc_start("MapsBroker").map(|s| s == 4)
}

fn apply_maps_update(on: bool) -> Result<(), String> {
    if on {
        svc_apply("MapsBroker", "disabled", Some(false))
    } else {
        svc_apply("MapsBroker", "auto", Some(true))
    }
}

// ============================================================
//  4. Автообновление приложений магазина
// ============================================================

const STORE_POLICY: &str = "SOFTWARE\\Policies\\Microsoft\\WindowsStore";
const STORE_WU: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\WindowsStore\\WindowsUpdate";

fn read_store_update() -> Option<bool> {
    // AutoDownload = 2 — автообновление приложений Store выключено.
    let policy = sys::reg_get_u32(Hive::Hklm, STORE_POLICY, "AutoDownload");
    let store = sys::reg_get_u32(Hive::Hklm, STORE_WU, "AutoDownload");
    Some(policy == Some(2) || store == Some(2))
}

fn apply_store_update(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hklm, STORE_POLICY, "AutoDownload", 2)?;
        sys::reg_set_u32(Hive::Hklm, STORE_WU, "AutoDownload", 2)
    } else {
        sys::reg_delete_val(Hive::Hklm, STORE_POLICY, "AutoDownload")?;
        sys::reg_set_u32(Hive::Hklm, STORE_WU, "AutoDownload", 4)
    }
}

// ============================================================
//  5. Приостановить Обновления Windows (пауза на 5000 дней)
// ============================================================

const WU_UX: &str = "SOFTWARE\\Microsoft\\WindowsUpdate\\UX\\Settings";
const PAUSE_DAYS: u64 = 5000;
const PAUSE_START_VALUES: [&str; 3] = [
    "PauseUpdatesStartTime",
    "PauseFeatureUpdatesStartTime",
    "PauseQualityUpdatesStartTime",
];
const PAUSE_END_VALUES: [&str; 3] = [
    "PauseUpdatesExpiryTime",
    "PauseFeatureUpdatesEndTime",
    "PauseQualityUpdatesEndTime",
];

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Unix-время (секунды) → UTC-строка вида `2026-12-21T19:40:00Z`,
/// которую Windows Update ждёт в значениях Pause*Time.
fn iso_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Гражданская дата из числа дней от 1970-01-01 (алгоритм Ховарда Хиннанта).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year,
        month,
        day,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

fn is_future(value: Option<String>, now_iso: &str) -> bool {
    // Формат фиксированной длины, поэтому строки сравниваются как даты.
    value.is_some_and(|s| s.len() >= 20 && s.as_str() > now_iso)
}

fn read_pause_updates() -> Option<bool> {
    let now = iso_utc(now_unix());
    let expiry = is_future(sys::reg_get_str(Hive::Hklm, WU_UX, "PauseUpdatesExpiryTime"), &now);
    let feature = is_future(sys::reg_get_str(Hive::Hklm, WU_UX, "PauseFeatureUpdatesEndTime"), &now);
    let quality = is_future(sys::reg_get_str(Hive::Hklm, WU_UX, "PauseQualityUpdatesEndTime"), &now);
    Some(expiry && feature && quality)
}

fn apply_pause_updates(on: bool) -> Result<(), String> {
    if on {
        let now = now_unix();
        let start = iso_utc(now);
        let end = iso_utc(now + PAUSE_DAYS * 86_400);
        for name in PAUSE_START_VALUES {
            sys::reg_set_str(Hive::Hklm, WU_UX, name, &start)?;
        }
        for name in PAUSE_END_VALUES {
            sys::reg_set_str(Hive::Hklm, WU_UX, name, &end)?;
        }
        Ok(())
    } else {
        let mut res = Ok(());
        for name in PAUSE_START_VALUES.iter().chain(PAUSE_END_VALUES.iter()) {
            if let Err(e) = sys::reg_delete_val(Hive::Hklm, WU_UX, name) {
                res = Err(e);
            }
        }
        res
    }
}

// ============================================================
//  6. Оптимизация доставки (P2P)
// ============================================================

const DO_POLICY: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\DeliveryOptimization";
const DO_CONFIG: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\DeliveryOptimization\\Config";

fn read_delivery_opt() -> Option<bool> {
    // DODownloadMode = 0 — только HTTP, без P2P-раздачи другим ПК.
    let policy = sys::reg_get_u32(Hive::Hklm, DO_POLICY, "DODownloadMode");
    let config = sys::reg_get_u32(Hive::Hklm, DO_CONFIG, "DODownloadMode");
    Some(policy == Some(0) || config == Some(0))
}

fn apply_delivery_opt(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hklm, DO_POLICY, "DODownloadMode", 0)?;
        sys::reg_set_u32(Hive::Hklm, DO_CONFIG, "DODownloadMode", 0)
    } else {
        // Возвращаем режим по умолчанию — обмен внутри локальной сети (1).
        sys::reg_delete_val(Hive::Hklm, DO_POLICY, "DODownloadMode")?;
        sys::reg_set_u32(Hive::Hklm, DO_CONFIG, "DODownloadMode", 1)
    }
}

// ============================================================
//  7. Работа UWP приложений в фоне
// ============================================================

const BG_ACCESS: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\BackgroundAccessApplications";
const SEARCH_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Search";

fn read_uwp_background() -> Option<bool> {
    let disabled = sys::reg_get_u32(Hive::Hkcu, BG_ACCESS, "GlobalUserDisabled");
    let toggle = sys::reg_get_num(Hive::Hkcu, SEARCH_KEY, "BackgroundAppGlobalToggle");
    // Служба embeddedmode в свежих сборках может отсутствовать — тогда её просто не учитываем.
    let embedded_off = svc_start("embeddedmode").is_none_or(|s| s == 4);
    Some(disabled == Some(1) && toggle == Some(0) && embedded_off)
}

fn apply_uwp_background(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hkcu, BG_ACCESS, "GlobalUserDisabled", 1)?;
        sys::reg_set_u32(Hive::Hkcu, SEARCH_KEY, "BackgroundAppGlobalToggle", 0)?;
    } else {
        sys::reg_set_u32(Hive::Hkcu, BG_ACCESS, "GlobalUserDisabled", 0)?;
        sys::reg_set_u32(Hive::Hkcu, SEARCH_KEY, "BackgroundAppGlobalToggle", 1)?;
    }
    if svc_start("embeddedmode").is_some() {
        // Служба embeddedmode на некоторых сборках не даёт менять тип запуска
        // через `sc config` (ошибка 5 даже у администратора), поэтому пишем
        // значение Start в реестр напрямую: 4 — отключена, 3 — вручную.
        let key = svc_key("embeddedmode");
        sys::reg_set_u32(Hive::Hklm, &key, "Start", if on { 4 } else { 3 })?;
        if on {
            // Если служба была запущена — останавливаем (ошибку игнорируем).
            let _ = sys::run_sc(&["stop", "embeddedmode"]);
        }
    }
    Ok(())
}

// ============================================================
//  8. Индексация (служба WSearch)
// ============================================================

fn read_indexing() -> Option<bool> {
    svc_start("WSearch").map(|s| s == 4)
}

fn apply_indexing(on: bool) -> Result<(), String> {
    if on {
        svc_apply("WSearch", "disabled", Some(false))
    } else {
        svc_apply("WSearch", "auto", Some(true))
    }
}

// ============================================================
//  9. SysMain (Prefetch, Superfetch...)
// ============================================================

const PREFETCH: &str = "SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Memory Management\\PrefetchParameters";

fn read_sysmain() -> Option<bool> {
    // Включено: служба SysMain отключена, Prefetch и Superfetch — по нулям.
    let svc_off = svc_start("SysMain") == Some(4);
    let prefetcher = sys::reg_get_u32(Hive::Hklm, PREFETCH, "EnablePrefetcher");
    let superfetch = sys::reg_get_u32(Hive::Hklm, PREFETCH, "EnableSuperfetch");
    Some(svc_off && prefetcher == Some(0) && superfetch.is_none_or(|v| v == 0))
}

fn apply_sysmain(on: bool) -> Result<(), String> {
    let (value, start, run) = if on {
        (0u32, "disabled", Some(false))
    } else {
        (3u32, "auto", Some(true))
    };
    sys::reg_set_u32(Hive::Hklm, PREFETCH, "EnablePrefetcher", value)?;
    // EnableSuperfetch в новых Windows может отсутствовать — создаём/обновляем для полноты.
    sys::reg_set_u32(Hive::Hklm, PREFETCH, "EnableSuperfetch", value)?;
    svc_apply("SysMain", start, run)
}

// ============================================================
//  10. Драйвера диагностики
// ============================================================

/// Диагностические службы производительности и их тип запуска по умолчанию (для отката).
/// DiagTrack и dmwappushservice принадлежат «Службам телеметрии», WerSvc — твику WER.
/// Отсутствующие в системе службы пропускаются.
const DIAG_SERVICES: &[(&str, &str)] = &[
    ("DPS", "auto"),
    ("WdiServiceHost", "demand"),
    ("WdiSystemHost", "demand"),
];

fn read_diagnostics() -> Option<bool> {
    let mut found = false;
    for (name, _) in DIAG_SERVICES {
        if let Some(start) = svc_start(name) {
            found = true;
            if start != 4 {
                return Some(false);
            }
        }
    }
    found.then_some(true)
}

fn apply_diagnostics(on: bool) -> Result<(), String> {
    let mut first_err: Option<String> = None;
    for (name, default_start) in DIAG_SERVICES {
        if svc_start(name).is_none() {
            continue;
        }
        let res = if on {
            svc_apply(name, "disabled", Some(false))
        } else {
            let run = (*default_start == "auto").then_some(true);
            svc_apply(name, default_start, run)
        };
        if let Err(e) = res {
            if first_err.is_none() {
                first_err = Some(e);
            }
        }
    }
    match first_err {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

// ============================================================
//  11. Ускорение запуска и фоновая работа Edge
// ============================================================

const EDGE_POLICY: &str = "SOFTWARE\\Policies\\Microsoft\\Edge";

fn read_edge_bg() -> Option<bool> {
    let boost = sys::reg_get_num(Hive::Hklm, EDGE_POLICY, "StartupBoostEnabled");
    let background = sys::reg_get_num(Hive::Hklm, EDGE_POLICY, "BackgroundModeEnabled");
    match (boost, background) {
        (None, None) => Some(false),
        (boost, background) => Some(boost == Some(0) && background == Some(0)),
    }
}

fn apply_edge_bg(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hklm, EDGE_POLICY, "StartupBoostEnabled", 0)?;
        sys::reg_set_u32(Hive::Hklm, EDGE_POLICY, "BackgroundModeEnabled", 0)
    } else {
        sys::reg_delete_val(Hive::Hklm, EDGE_POLICY, "StartupBoostEnabled")?;
        sys::reg_delete_val(Hive::Hklm, EDGE_POLICY, "BackgroundModeEnabled")
    }
}

// ============================================================
//  12. Игровой режим (Windows Game Mode)
// ============================================================

const GAME_BAR: &str = "Software\\Microsoft\\GameBar";

fn read_game_mode() -> Option<bool> {
    Some(sys::reg_get_num(Hive::Hkcu, GAME_BAR, "AutoGameModeEnabled") == Some(1))
}

fn apply_game_mode(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hkcu, GAME_BAR, "AutoGameModeEnabled", 1)?;
        sys::reg_set_u32(Hive::Hkcu, GAME_BAR, "AllowAutoGameMode", 1)
    } else {
        sys::reg_set_u32(Hive::Hkcu, GAME_BAR, "AutoGameModeEnabled", 0)?;
        sys::reg_delete_val(Hive::Hkcu, GAME_BAR, "AllowAutoGameMode")
    }
}

// ============================================================
//  13. HAGS — аппаратное планирование GPU
// ============================================================

const GRAPHICS: &str = "SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers";

fn read_hags() -> Option<bool> {
    sys::reg_get_u32(Hive::Hklm, GRAPHICS, "HwSchMode").map(|v| v == 2)
}

fn apply_hags(on: bool) -> Result<(), String> {
    sys::reg_set_u32(Hive::Hklm, GRAPHICS, "HwSchMode", if on { 2 } else { 1 })
}

// ============================================================
//  14. Win32PrioritySeparation — кванты планировщика
// ============================================================

/// Текущее значение Win32PrioritySeparation (по умолчанию Hex 02 = 2).
pub fn read_win32_priority() -> u32 {
    sys::reg_get_u32(Hive::Hklm, PRIORITY_CONTROL, "Win32PrioritySeparation").unwrap_or(2)
}

/// Записывает Win32PrioritySeparation (Hex 02 — штатное, Hex 1A — длинные кванты).
pub fn apply_win32_priority(v: u32) -> Result<(), String> {
    sys::reg_set_u32(Hive::Hklm, PRIORITY_CONTROL, "Win32PrioritySeparation", v)
}

fn read_win32_priority_flag() -> Option<bool> {
    Some(read_win32_priority() == 0x1A)
}

fn apply_win32_priority_flag(on: bool) -> Result<(), String> {
    apply_win32_priority(if on { 0x1A } else { 0x02 })
}

// ============================================================
//  15. Группировка служб (svchost.exe) через SvcHostSplitDisable
// ============================================================

/// Проверенные службы, размещённые в svchost.exe, для которых безопасно вернуть
/// общий хост. Службы Xbox (XboxGipSvc и другие), критические системные,
/// безопасности и пользовательские службы (с суффиксом) в список не входят.
const SVCHOST_GROUP_SERVICES: &[&str] = &[
    "AJRouter",
    "AppReadiness",
    "AppIDSvc",
    "AppMgmt",
    "AssignedAccessManagerSvc",
    "Audiosrv",
    "autotimesvc",
    "AxInstSV",
    "BTAGService",
    "BthAvctpSvc",
    "bthserv",
    "cloudidsvc",
    "CscService",
    "dcsvc",
    "DeviceAssociationBrokerSvc",
    "DeviceInstall",
    "DevQueryBroker",
    "DialogBlockingService",
    "DmEnrollmentSvc",
    "DsmSvc",
    "DsSvc",
    "DusmSvc",
    "EntAppSvc",
    "fdPHost",
    "fhsvc",
    "FrameServer",
    "GraphicsPerfSvc",
    "icssvc",
    "IpxlatCfgSvc",
    "KtmRm",
    "lfsvc",
    "lltdsvc",
    "LxpSvc",
    "McpManagementService",
    "MessagingService",
    "MSiSCSI",
    "NaturalAuthentication",
    "NcaSvc",
    "Netman",
    "NetSetupSvc",
    "NetTcpPortSharing",
    "p2pimsvc",
    "p2psvc",
    "PeerDistSvc",
    "PhoneSvc",
    "PNRPAutoReg",
    "PNRPsvc",
    "PrintNotify",
    "PushToInstall",
    "QWAVE",
    "RasAuto",
    "RmSvc",
    "SDRSVC",
    "SEMgrSvc",
    "SensorService",
    "SensrSvc",
    "SharedAccess",
    "SharedRealitySvc",
    "shpamsvc",
    "smphost",
    "SmsRouter",
    "stisvc",
    "svsvc",
    "swprv",
    "TabletInputService",
    "TapiSrv",
    "TroubleshootingSvc",
    "tzautoupdate",
    "upnphost",
    "VacSvc",
    "W32Time",
    "WalletService",
    "WarpJITSvc",
    "Wcmsvc",
    "wcncsvc",
    "WebClient",
    "Wecsvc",
    "WFDSConMgrSvc",
    "WiaRpc",
    "wisvc",
    "WManSvc",
    "workfolderssvc",
    "WpcMonSvc",
    "WPDBusEnum",
    "WwanSvc",
];

/// Существующие в системе службы из списка, реально запускаемые через svchost.exe.
fn service_group_targets() -> Vec<&'static str> {
    SVCHOST_GROUP_SERVICES
        .iter()
        .copied()
        .filter(|name| {
            sys::reg_get_str(Hive::Hklm, &svc_key(name), "ImagePath")
                .map(|p| p.to_lowercase().contains("svchost.exe"))
                .unwrap_or(false)
        })
        .collect()
}

fn read_service_grouping() -> Option<bool> {
    let targets = service_group_targets();
    if targets.is_empty() {
        return None;
    }
    Some(targets.iter().all(|name| {
        sys::reg_get_u32(Hive::Hklm, &svc_key(name), "SvcHostSplitDisable") == Some(1)
    }))
}

fn apply_service_grouping(on: bool) -> Result<(), String> {
    let mut first_err: Option<String> = None;
    for name in service_group_targets() {
        let key = svc_key(name);
        let res = if on {
            sys::reg_set_u32(Hive::Hklm, &key, "SvcHostSplitDisable", 1)
        } else {
            sys::reg_delete_val(Hive::Hklm, &key, "SvcHostSplitDisable")
        };
        if let Err(e) = res {
            if first_err.is_none() {
                first_err = Some(e);
            }
        }
    }
    match first_err {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

// ============================================================
//  16. Обновление последнего доступа NTFS
// ============================================================

/// Пользовательское управление, обновления даты последнего доступа отключены.
const NTFS_LAST_ACCESS_OFF: u32 = 0x8000_0001;
/// Системное управление, обновления включены (штатное состояние Windows).
const NTFS_LAST_ACCESS_DEFAULT: u32 = 0x8000_0002;

fn read_ntfs_last_access() -> Option<bool> {
    Some(
        sys::reg_get_u32(Hive::Hklm, FILE_SYSTEM, "NtfsDisableLastAccessUpdate")
            == Some(NTFS_LAST_ACCESS_OFF),
    )
}

fn apply_ntfs_last_access(on: bool) -> Result<(), String> {
    let v = if on {
        NTFS_LAST_ACCESS_OFF
    } else {
        NTFS_LAST_ACCESS_DEFAULT
    };
    sys::reg_set_u32(Hive::Hklm, FILE_SYSTEM, "NtfsDisableLastAccessUpdate", v)
}

// ============================================================
//  17. Конвенция имён файлов 8.3
// ============================================================

fn read_ntfs_8dot3() -> Option<bool> {
    Some(
        sys::reg_get_u32(Hive::Hklm, FILE_SYSTEM, "NtfsDisable8dot3NameCreation") == Some(1),
    )
}

fn apply_ntfs_8dot3(on: bool) -> Result<(), String> {
    sys::reg_set_u32(
        Hive::Hklm,
        FILE_SYSTEM,
        "NtfsDisable8dot3NameCreation",
        if on { 1 } else { 2 },
    )
}

// ============================================================
//  18. Диагностические события (каналы журнала событий)
// ============================================================

const DIAG_EVENT_CHANNELS: &[&str] = &[
    "Microsoft-Windows-SleepStudy/Diagnostic",
    "Microsoft-Windows-Kernel-Processor-Power/Diagnostic",
    "Microsoft-Windows-UserModePowerService/Diagnostic",
];

/// Включён ли канал журнала событий. `None` — канала нет.
/// Быстрый путь — параметр `Enabled` в реестре каналов WINEVT; `wevtutil gl` — резерв.
fn event_channel_enabled(channel: &str) -> Option<bool> {
    let key = format!(
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\WINEVT\\Channels\\{}",
        channel
    );
    if let Some(enabled) = sys::reg_get_u32(Hive::Hklm, &key, "Enabled") {
        return Some(enabled != 0);
    }
    let (_, out) = sys::run_hidden("wevtutil.exe", &["gl", channel]).ok()?;
    for line in out.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        let Some((key, val)) = line.split_once(':') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case("enabled") {
            return match val.trim().to_ascii_lowercase().as_str() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            };
        }
    }
    None
}

fn read_diag_events() -> Option<bool> {
    let mut found = false;
    let mut all_disabled = true;
    for ch in DIAG_EVENT_CHANNELS {
        if let Some(enabled) = event_channel_enabled(ch) {
            found = true;
            if enabled {
                all_disabled = false;
            }
        }
    }
    found.then_some(all_disabled)
}

fn apply_diag_events(on: bool) -> Result<(), String> {
    let flag = if on { "/e:false" } else { "/e:true" };
    for ch in DIAG_EVENT_CHANNELS {
        if event_channel_enabled(ch).is_none() {
            continue; // канала нет в этой сборке Windows
        }
        match sys::run_hidden("wevtutil.exe", &["sl", ch, flag, "/q:true"]) {
            Ok((true, _)) => {}
            Ok((false, m)) => {
                return Err(if m.is_empty() {
                    format!("wevtutil: не удалось изменить канал {}", ch)
                } else {
                    format!("wevtutil {}: {}", ch, m)
                });
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

// ============================================================
//  Кастомизация: визуальные эффекты, прозрачность, обои
// ============================================================

const UPM_ON: [u8; 8] = [0x90, 0x12, 0x03, 0x80, 0x10, 0x00, 0x00, 0x00];
const UPM_OFF: [u8; 8] = [0x9E, 0x3E, 0x07, 0x80, 0x12, 0x00, 0x00, 0x00];
const SHELLSTATE_ON: [u8; 36] = [
    0x24, 0x00, 0x00, 0x00, 0x3E, 0xA8, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x13, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x73, 0x00, 0x00, 0x00,
];
const SHELLSTATE_OFF: [u8; 36] = [
    0x24, 0x00, 0x00, 0x00, 0x3E, 0xA8, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x13, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x63, 0x00, 0x00, 0x00,
];

fn read_visual_effects() -> Option<bool> {
    let vfx = sys::reg_get_u32(Hive::Hkcu, VISUAL_FX_KEY, "VisualFXSetting");
    let spi = sys::reg_get_u32(Hive::Hklm, POL_EXPLORER, "TurnOffSPIAnimations");
    let taskbar = sys::reg_get_u32(Hive::Hkcu, EXP_ADV, "TaskbarAnimations");
    let thumbs = sys::reg_get_u32(Hive::Hkcu, DWM_KEY, "AlwaysHibernateThumbnails");
    let min_anim = sys::reg_get_num(Hive::Hkcu, WIN_METRICS, "MinAnimate");
    let listview = sys::reg_get_u32(Hive::Hkcu, EXP_ADV, "ListviewAlphaSelect");
    let peek = sys::reg_get_u32(Hive::Hkcu, DWM_KEY, "EnableAeroPeek");
    let upm = sys::reg_get_binary(Hive::Hkcu, DESKTOP_KEY, "UserPreferencesMask");
    let shell = sys::reg_get_binary(Hive::Hkcu, EXPLORER_KEY, "ShellState");
    Some(
        vfx == Some(3)
            && spi == Some(1)
            && taskbar == Some(0)
            && thumbs == Some(0)
            && min_anim == Some(0)
            && listview == Some(0)
            && peek == Some(0)
            && upm.as_deref() == Some(&UPM_ON[..])
            && shell.as_deref() == Some(&SHELLSTATE_ON[..]),
    )
}

fn apply_visual_effects(on: bool) -> Result<(), String> {
    let (vfx, spi, taskbar, thumbs, min_anim, listview, peek) = if on {
        (3, 1, 0, 0, "0", 0, 0)
    } else {
        (0, 0, 1, 1, "1", 1, 1)
    };
    sys::reg_set_u32(Hive::Hkcu, VISUAL_FX_KEY, "VisualFXSetting", vfx)?;
    sys::reg_set_u32(Hive::Hklm, POL_EXPLORER, "TurnOffSPIAnimations", spi)?;
    sys::reg_set_u32(Hive::Hkcu, EXP_ADV, "TaskbarAnimations", taskbar)?;
    sys::reg_set_u32(Hive::Hkcu, DWM_KEY, "AlwaysHibernateThumbnails", thumbs)?;
    sys::reg_set_str(Hive::Hkcu, WIN_METRICS, "MinAnimate", min_anim)?;
    sys::reg_set_u32(Hive::Hkcu, EXP_ADV, "ListviewAlphaSelect", listview)?;
    sys::reg_set_u32(Hive::Hkcu, DWM_KEY, "EnableAeroPeek", peek)?;
    sys::reg_set_binary(
        Hive::Hkcu,
        DESKTOP_KEY,
        "UserPreferencesMask",
        if on { &UPM_ON } else { &UPM_OFF },
    )?;
    sys::reg_set_binary(
        Hive::Hkcu,
        EXPLORER_KEY,
        "ShellState",
        if on { &SHELLSTATE_ON } else { &SHELLSTATE_OFF },
    )?;
    Ok(())
}

fn read_transparency() -> Option<bool> {
    // Как в BoosterX: отсутствие EnableBlurBehind тоже считается отключённым размытием.
    let blur = sys::reg_get_u32(Hive::Hkcu, PERSONALIZE, "EnableBlurBehind");
    Some(
        sys::reg_get_u32(Hive::Hkcu, PERSONALIZE, "EnableTransparency") == Some(0)
            && matches!(blur, None | Some(0)),
    )
}

fn apply_transparency(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hkcu, PERSONALIZE, "EnableTransparency", 0)?;
        sys::reg_set_u32(Hive::Hkcu, PERSONALIZE, "EnableBlurBehind", 0)
    } else {
        sys::reg_set_u32(Hive::Hkcu, PERSONALIZE, "EnableTransparency", 1)?;
        sys::reg_set_u32(Hive::Hkcu, PERSONALIZE, "EnableBlurBehind", 1)
    }
}

fn read_wallpaper_quality() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hkcu, DESKTOP_KEY, "JPEGImportQuality") == Some(100))
}

fn apply_wallpaper_quality(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hkcu, DESKTOP_KEY, "JPEGImportQuality", 100)
    } else {
        sys::reg_delete_val(Hive::Hkcu, DESKTOP_KEY, "JPEGImportQuality")
    }
}

// ============================================================
//  Кастомизация: поиск и рекомендации
// ============================================================

const SEARCH_WEB_VALS: &[U32Val] = &[
    (
        Hive::Hkcu,
        HKCU_POL_EXPLORER,
        "DisableSearchBoxSuggestions",
        1,
    ),
    (Hive::Hkcu, HKCU_SEARCH, "BingSearchEnabled", 0),
    (
        Hive::Hklm,
        POL_SEARCH,
        "AllowIndexingEncryptedStoresOrItems",
        0,
    ),
    (Hive::Hklm, POL_SEARCH, "AlwaysUseAutoLangDetection", 0),
    (Hive::Hklm, POL_SEARCH, "AllowSearchToUseLocation", 0),
    (Hive::Hklm, POL_SEARCH, "DisableWebSearch", 1),
    (Hive::Hklm, POL_SEARCH, "ConnectedSearchUseWeb", 0),
    (Hive::Hklm, POL_SEARCH, "AllowCloudSearch", 0),
    (Hive::Hklm, HKLM_SEARCH, "BingSearchEnabled", 0),
];

fn read_search_web() -> Option<bool> {
    Some(u32_match(SEARCH_WEB_VALS))
}

fn apply_search_web(on: bool) -> Result<(), String> {
    if on {
        write_u32(SEARCH_WEB_VALS)
    } else {
        delete_vals(&keys_of(SEARCH_WEB_VALS))
    }
}

fn read_search_webview2() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hklm, FEATURE_OVERRIDES, "EnabledState") == Some(2))
}

fn apply_search_webview2(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hklm, FEATURE_OVERRIDES, "EnabledState", 2)
    } else {
        sys::reg_delete_val(Hive::Hklm, FEATURE_OVERRIDES, "EnabledState")
    }
}

fn read_customer_experience() -> Option<bool> {
    Some(
        sys::reg_get_u32(
            Hive::Hklm,
            CLOUD_CONTENT_POL,
            "DisableWindowsConsumerFeatures",
        ) == Some(1),
    )
}

fn apply_customer_experience(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(
            Hive::Hklm,
            CLOUD_CONTENT_POL,
            "DisableWindowsConsumerFeatures",
            1,
        )
    } else {
        sys::reg_delete_val(
            Hive::Hklm,
            CLOUD_CONTENT_POL,
            "DisableWindowsConsumerFeatures",
        )
    }
}

fn read_start_suggestions() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hkcu, CDM, "SystemPaneSuggestionsEnabled") == Some(0))
}

fn apply_start_suggestions(on: bool) -> Result<(), String> {
    sys::reg_set_u32(
        Hive::Hkcu,
        CDM,
        "SystemPaneSuggestionsEnabled",
        if on { 0 } else { 1 },
    )
}

const SPOTLIGHT_VALS: &[U32Val] = &[
    (
        Hive::Hkcu,
        HKCU_CLOUD_CONTENT,
        "DisableWindowsSpotlightFeatures",
        1,
    ),
    (
        Hive::Hkcu,
        HKCU_CLOUD_CONTENT,
        "DisableWindowsSpotlightWindowsWelcomeExperience",
        1,
    ),
    (
        Hive::Hkcu,
        HKCU_CLOUD_CONTENT,
        "DisableWindowsSpotlightOnActionCenter",
        1,
    ),
    (
        Hive::Hkcu,
        HKCU_CLOUD_CONTENT,
        "DisableWindowsSpotlightOnSettings",
        1,
    ),
    (
        Hive::Hkcu,
        HKCU_CLOUD_CONTENT,
        "DisableThirdPartySuggestions",
        1,
    ),
    (
        Hive::Hkcu,
        HIDE_ICONS_NEW,
        "{2cc5ca98-6485-489a-920e-b3e88a6ccce3}",
        1,
    ),
];

fn read_spotlight() -> Option<bool> {
    Some(u32_match(SPOTLIGHT_VALS))
}

fn apply_spotlight(on: bool) -> Result<(), String> {
    if on {
        write_u32(SPOTLIGHT_VALS)
    } else {
        delete_vals(&keys_of(SPOTLIGHT_VALS))
    }
}

fn read_hide_most_used() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hkcu, EXP_ADV, "Start_TrackProgs") == Some(0))
}

fn apply_hide_most_used(on: bool) -> Result<(), String> {
    sys::reg_set_u32(Hive::Hkcu, EXP_ADV, "Start_TrackProgs", if on { 0 } else { 1 })
}

// ============================================================
//  Кастомизация: контекстное меню рабочего стола
// ============================================================

/// Корневой пункт «MyBoost» в меню рабочего стола. Внутри — одно подменю
/// с пунктами Dual Boot, Очистить мусор, Схема питания и Очистить кэш ОЗУ.
const CTX_MENU_KEY: &str = "MyBoost";
const CTX_MENU_TITLE: &str = "MyBoost";
const CTX_ITEM_DUALBOOT: &str = "0_DualBoot";
const CTX_ITEM_TEMP: &str = "1_TempClean";
const CTX_ITEM_POWER: &str = "2_Power";
const CTX_ITEM_RAM: &str = "3_RamClean";

/// Старые отдельные пункты верхнего уровня (до объединения в подменю MyBoost).
const CTX_LEGACY_KEYS: &[&str] = &[
    "MyBoostDualBoot",
    "MyBoostPower",
    "MyBoostRamClean",
    "MyBoostTempClean",
];

const CTX_ICON_MYBOOST: &[u8] = include_bytes!("../assets/myboost.ico");

/// Иконка из системного файла Windows (как в пунктах BoosterX:
/// msconfig.exe, cleanmgr.exe, powercfg.cpl, Taskmgr.exe).
fn ctx_sys_icon(file: &str) -> String {
    let win = std::env::var("SystemRoot")
        .or_else(|_| std::env::var("windir"))
        .unwrap_or_else(|_| "C:\\Windows".to_string());
    format!("{}\\System32\\{},0", win, file)
}

fn ctx_exe() -> String {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| "MyBoost.exe".into())
}

fn ctx_key(name: &str) -> String {
    format!("{}\\{}", CTX_SHELL, name)
}

fn ctx_exists(name: &str) -> bool {
    sys::reg_key_exists(Hive::Hkcu, &ctx_key(name))
}

fn ctx_remove(name: &str) -> Result<(), String> {
    sys::reg_delete_key_all(Hive::Hkcu, &ctx_key(name))
}

fn ctx_menu_root() -> String {
    ctx_key(CTX_MENU_KEY)
}

fn ctx_item_key(item: &str) -> String {
    format!("{}\\shell\\{}", ctx_menu_root(), item)
}

/// Путь к .ico во `%APPDATA%\MyBoost\icons`; при необходимости файл
/// извлекается из встроенных ресурсов. При ошибке — запасной вариант exe.
fn ctx_icon_path(file: &str, bytes: &[u8]) -> String {
    let appdata = std::env::var("APPDATA")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            let profile = std::env::var("USERPROFILE").unwrap_or_default();
            std::path::PathBuf::from(profile)
                .join("AppData")
                .join("Roaming")
        });
    let dir = appdata.join("MyBoost").join("icons");
    let path = dir.join(file);
    if std::fs::create_dir_all(&dir).is_ok() {
        let need_write = std::fs::read(&path)
            .map(|existing| existing != bytes)
            .unwrap_or(true);
        if need_write {
            let _ = std::fs::write(&path, bytes);
        }
        if path.is_file() {
            return path.display().to_string();
        }
    }
    ctx_exe()
}

/// Убирает старые отдельные пункты меню верхнего уровня.
fn ctx_cleanup_legacy() {
    for name in CTX_LEGACY_KEYS {
        let _ = ctx_remove(name);
    }
}

fn ctx_ensure_menu_root() -> Result<(), String> {
    let root = ctx_menu_root();
    sys::reg_set_str(Hive::Hkcu, &root, "MUIVerb", CTX_MENU_TITLE)?;
    sys::reg_set_str(
        Hive::Hkcu,
        &root,
        "Icon",
        &ctx_icon_path("myboost.ico", CTX_ICON_MYBOOST),
    )?;
    sys::reg_set_str(Hive::Hkcu, &root, "SubCommands", "")
}

/// Создаёт пункт `shell\<item>` с названием, иконкой и порядком (без команды).
fn ctx_add_item(item: &str, label: &str, icon: &str, sort_order: u32) -> Result<String, String> {
    ctx_ensure_menu_root()?;
    let key = ctx_item_key(item);
    sys::reg_delete_key_all(Hive::Hkcu, &key)?;
    sys::reg_set_str(Hive::Hkcu, &key, "MUIVerb", label)?;
    sys::reg_set_str(Hive::Hkcu, &key, "Icon", icon)?;
    sys::reg_set_str(Hive::Hkcu, &key, "SortOrder", &sort_order.to_string())?;
    Ok(key)
}

/// Простой пункт подменю MyBoost → команда `MyBoost.exe <arg>`.
fn ctx_add_command(
    item: &str,
    label: &str,
    icon: &str,
    sort_order: u32,
    command: &str,
) -> Result<(), String> {
    let key = ctx_add_item(item, label, icon, sort_order)?;
    sys::reg_set_default_str(Hive::Hkcu, &format!("{}\\command", key), command)
}

/// Убирает пункт из подменю; если пунктов не осталось — удаляет и корень.
fn ctx_remove_item(item: &str) -> Result<(), String> {
    let key = ctx_item_key(item);
    sys::reg_delete_key_all(Hive::Hkcu, &key)?;
    let shell = format!("{}\\shell", ctx_menu_root());
    if sys::reg_subkey_names(Hive::Hkcu, &shell).is_empty() {
        sys::reg_delete_key_all(Hive::Hkcu, &ctx_menu_root())?;
    }
    Ok(())
}

/// Подпункт подменю `root\shell\<i>`: название, иконка и команда.
fn ctx_sub_item(
    root: &str,
    index: usize,
    label: &str,
    icon: &str,
    command: &str,
) -> Result<(), String> {
    let key = format!("{}\\shell\\{}", root, index);
    sys::reg_set_str(Hive::Hkcu, &key, "MUIVerb", label)?;
    sys::reg_set_str(Hive::Hkcu, &key, "Icon", icon)?;
    sys::reg_set_default_str(Hive::Hkcu, &format!("{}\\command", key), command)
}

fn read_ctx_ram() -> Option<bool> {
    Some(
        sys::reg_key_exists(Hive::Hkcu, &ctx_item_key(CTX_ITEM_RAM))
            || ctx_exists("MyBoostRamClean"),
    )
}

fn apply_ctx_ram(on: bool) -> Result<(), String> {
    ctx_cleanup_legacy();
    if !on {
        return ctx_remove_item(CTX_ITEM_RAM);
    }
    let exe = ctx_exe();
    ctx_add_command(
        CTX_ITEM_RAM,
        "Очистить кэш ОЗУ",
        &ctx_sys_icon("Taskmgr.exe"),
        40,
        &format!("\"{}\" --ctx-ram", exe),
    )
}

fn read_ctx_temp() -> Option<bool> {
    Some(
        sys::reg_key_exists(Hive::Hkcu, &ctx_item_key(CTX_ITEM_TEMP))
            || ctx_exists("MyBoostTempClean"),
    )
}

fn apply_ctx_temp(on: bool) -> Result<(), String> {
    ctx_cleanup_legacy();
    if !on {
        return ctx_remove_item(CTX_ITEM_TEMP);
    }
    let exe = ctx_exe();
    ctx_add_command(
        CTX_ITEM_TEMP,
        "Очистить мусор",
        &ctx_sys_icon("cleanmgr.exe"),
        20,
        &format!("\"{}\" --ctx-temp", exe),
    )
}

fn read_ctx_power() -> Option<bool> {
    Some(
        sys::reg_key_exists(Hive::Hkcu, &ctx_item_key(CTX_ITEM_POWER))
            || ctx_exists("MyBoostPower"),
    )
}

fn apply_ctx_power(on: bool) -> Result<(), String> {
    ctx_cleanup_legacy();
    if !on {
        return ctx_remove_item(CTX_ITEM_POWER);
    }
    let exe = ctx_exe();
    // Открывает маленькое окно выбора схемы питания (как у BoosterX),
    // а не вложенное подменю со стандартными схемами.
    ctx_add_command(
        CTX_ITEM_POWER,
        "Схема питания",
        &ctx_sys_icon("powercfg.cpl"),
        30,
        &format!("\"{}\" --ctx-power", exe),
    )
}

fn read_ctx_dualboot() -> Option<bool> {
    Some(
        sys::reg_key_exists(Hive::Hkcu, &ctx_item_key(CTX_ITEM_DUALBOOT))
            || ctx_exists("MyBoostDualBoot"),
    )
}

fn apply_ctx_dualboot(on: bool) -> Result<(), String> {
    ctx_cleanup_legacy();
    if !on {
        return ctx_remove_item(CTX_ITEM_DUALBOOT);
    }
    let entries = sys::bcd_entries();
    if entries.is_empty() {
        return Err("не удалось прочитать список загрузочных записей BCD".into());
    }
    let exe = ctx_exe();
    let icon = ctx_sys_icon("msconfig.exe");
    let root = ctx_add_item(CTX_ITEM_DUALBOOT, "Dual Boot", &icon, 10)?;
    sys::reg_set_str(Hive::Hkcu, &root, "SubCommands", "")?;
    for (i, (id, desc)) in entries.iter().enumerate() {
        let label = format!("{} — следующая загрузка", desc);
        let cmd = format!("\"{}\" --ctx-boot {} \"{}\"", exe, id, desc.replace('"', " "));
        ctx_sub_item(&root, i, &label, &icon, &cmd)?;
    }
    Ok(())
}

/// Переносит старые отдельные пункты контекстного меню (Dual Boot, схема
/// питания, очистка ОЗУ/мусора) в единое подменю MyBoost.
pub fn migrate_legacy_ctx_menu() {
    let flags = [
        (
            ctx_exists("MyBoostDualBoot"),
            apply_ctx_dualboot as fn(bool) -> Result<(), String>,
        ),
        (ctx_exists("MyBoostPower"), apply_ctx_power),
        (ctx_exists("MyBoostRamClean"), apply_ctx_ram),
        (ctx_exists("MyBoostTempClean"), apply_ctx_temp),
    ];
    let had_legacy = flags.iter().any(|(exists, _)| *exists);
    if had_legacy {
        for (exists, apply) in flags {
            if exists {
                let _ = apply(true);
            }
        }
        ctx_cleanup_legacy();
    }
    // Старый формат «Схема питания» был вложенным подменю со схемами;
    // теперь это команда --ctx-power, открывающая окно выбора схемы.
    if sys::reg_key_exists(Hive::Hkcu, &ctx_item_key(CTX_ITEM_POWER)) {
        let _ = apply_ctx_power(true);
    }
}

// ============================================================
//  Кастомизация: проводник, меню, экран блокировки
// ============================================================

fn read_track_docs() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hkcu, EXP_ADV, "Start_TrackDocs") == Some(0))
}

fn apply_track_docs(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hkcu, EXP_ADV, "Start_TrackDocs", 0)
    } else {
        sys::reg_delete_val(Hive::Hkcu, EXP_ADV, "Start_TrackDocs")
    }
}

/// Текущая задержка появления контекстного меню, мс (по умолчанию 400).
pub fn read_menu_delay() -> u32 {
    sys::reg_get_num(Hive::Hkcu, DESKTOP_KEY, "MenuShowDelay").unwrap_or(400)
}

/// Записывает задержку появления контекстного меню (REG_SZ).
pub fn apply_menu_delay(ms: u32) -> Result<(), String> {
    sys::reg_set_str(Hive::Hkcu, DESKTOP_KEY, "MenuShowDelay", &ms.to_string())
}

fn read_menu_delay_flag() -> Option<bool> {
    Some(read_menu_delay() < 400)
}

fn apply_menu_delay_flag(on: bool) -> Result<(), String> {
    apply_menu_delay(if on { 20 } else { 400 })
}

const SERIALIZE_VALS: &[U32Val] = &[
    (Hive::Hkcu, SERIALIZE_KEY, "StartupDelayInMSec", 0),
    (Hive::Hkcu, SERIALIZE_KEY, "WaitForIdleState", 0),
];

fn read_fast_startup() -> Option<bool> {
    Some(u32_match(SERIALIZE_VALS))
}

fn apply_fast_startup(on: bool) -> Result<(), String> {
    if on {
        write_u32(SERIALIZE_VALS)
    } else {
        delete_vals(&keys_of(SERIALIZE_VALS))
    }
}

fn read_lock_screen() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hklm, PERSONALIZATION_POL, "NoLockScreen") == Some(1))
}

fn apply_lock_screen(on: bool) -> Result<(), String> {
    sys::reg_set_u32(
        Hive::Hklm,
        PERSONALIZATION_POL,
        "NoLockScreen",
        if on { 1 } else { 0 },
    )
}

// ============================================================
//  Кастомизация: специальные возможности и ввод
// ============================================================

fn read_sticky_keys() -> Option<bool> {
    Some(
        sys::reg_get_str(Hive::Hkcu, ACCESS_STICKY, "Flags").as_deref() == Some("506")
            && sys::reg_get_str(Hive::Hkcu, ACCESS_FILTER, "Flags").as_deref() == Some("122")
            && sys::reg_get_str(Hive::Hkcu, ACCESS_TOGGLE, "Flags").as_deref() == Some("58"),
    )
}

fn apply_sticky_keys(on: bool) -> Result<(), String> {
    let (sticky, filter, toggle) = if on {
        ("506", "122", "58")
    } else {
        ("510", "126", "62")
    };
    sys::reg_set_str(Hive::Hkcu, ACCESS_STICKY, "Flags", sticky)?;
    sys::reg_set_str(Hive::Hkcu, ACCESS_FILTER, "Flags", filter)?;
    sys::reg_set_str(Hive::Hkcu, ACCESS_TOGGLE, "Flags", toggle)
}

const INPUT_COLLECT_VALS: &[U32Val] = &[
    (
        Hive::Hkcu,
        HKCU_POL_INPUT,
        "RestrictImplicitInkCollection",
        1,
    ),
    (
        Hive::Hklm,
        HKLM_POL_INPUT,
        "RestrictImplicitInkCollection",
        1,
    ),
    (
        Hive::Hkcu,
        HKCU_POL_INPUT,
        "RestrictImplicitTextCollection",
        1,
    ),
    (
        Hive::Hklm,
        HKLM_POL_INPUT,
        "RestrictImplicitTextCollection",
        1,
    ),
    (
        Hive::Hkcu,
        HKCU_POL_HAND,
        "PreventHandwritingErrorReports",
        1,
    ),
    (
        Hive::Hklm,
        HKLM_POL_HAND,
        "PreventHandwritingErrorReports",
        1,
    ),
    (
        Hive::Hkcu,
        HKCU_POL_TABLET,
        "PreventHandwritingDataSharing",
        1,
    ),
    (
        Hive::Hklm,
        HKLM_POL_TABLET,
        "PreventHandwritingDataSharing",
        1,
    ),
    (Hive::Hklm, HKLM_POL_INPUT, "AllowInputPersonalization", 0),
    (Hive::Hkcu, TRAINED_STORE, "HarvestContacts", 0),
];

fn read_input_collection() -> Option<bool> {
    Some(u32_match(INPUT_COLLECT_VALS))
}

fn apply_input_collection(on: bool) -> Result<(), String> {
    if on {
        write_u32(INPUT_COLLECT_VALS)
    } else {
        delete_vals(&keys_of(INPUT_COLLECT_VALS))
    }
}

const TIPC_VALS: &[U32Val] = &[
    (Hive::Hklm, TIPC_KEY, "Enabled", 0),
    (Hive::Hkcu, TIPC_KEY, "Enabled", 0),
];

fn read_input_feedback() -> Option<bool> {
    Some(u32_match(TIPC_VALS))
}

fn apply_input_feedback(on: bool) -> Result<(), String> {
    if on {
        write_u32(TIPC_VALS)
    } else {
        delete_vals(&keys_of(TIPC_VALS))
    }
}

fn read_steps_recorder() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hklm, APPCOMPAT_POL, "DisableUAR") == Some(1))
}

fn apply_steps_recorder(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hklm, APPCOMPAT_POL, "DisableUAR", 1)
    } else {
        sys::reg_delete_val(Hive::Hklm, APPCOMPAT_POL, "DisableUAR")
    }
}

fn read_activity_feed() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hklm, SYSTEM_POL, "EnableActivityFeed") == Some(0))
}

fn apply_activity_feed(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hklm, SYSTEM_POL, "EnableActivityFeed", 0)
    } else {
        sys::reg_delete_val(Hive::Hklm, SYSTEM_POL, "EnableActivityFeed")
    }
}

fn read_accept_language() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hkcu, USER_PROFILE, "HttpAcceptLanguageOptOut") == Some(1))
}

fn apply_accept_language(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hkcu, USER_PROFILE, "HttpAcceptLanguageOptOut", 1)
    } else {
        sys::reg_delete_val(Hive::Hkcu, USER_PROFILE, "HttpAcceptLanguageOptOut")
    }
}

// ============================================================
//  Приватность: диагностика и отчёты Windows
// ============================================================

const TELEMETRY_SERVICES: &[(&str, u32)] = &[
    ("DiagTrack", 2),
    ("diagsvc", 3),
    ("dmwappushservice", 3),
    ("diagnosticshub.standardcollector.service", 2),
];

const WER_SERVICES: &[(&str, u32)] = &[("wersvc", 3), ("wercplsupport", 3)];

const TASK_QUEUE_REPORTING: &[&str] = &[
    "\\Microsoft\\Windows\\Windows Error Reporting\\QueueReporting",
    "\\Microsoft\\Windows\\Error Reporting\\QueueReporting",
];
const TASK_DEVICE: &[&str] = &["\\Microsoft\\Windows\\Device Information\\Device"];
const INVENTORY_TASKS: &[&str] = &["\\Microsoft\\Windows\\Device Information\\Device User"];
const TASK_PROGRAM_DATA: &[&str] =
    &["\\Microsoft\\Windows\\Application Experience\\ProgramDataUpdater"];
const TASK_STARTUP_APP: &[&str] =
    &["\\Microsoft\\Windows\\Application Experience\\StartupAppTask"];
const TASK_CEIP: &[&str] = &[
    "\\Microsoft\\Windows\\Customer Experience Improvement Program\\Consolidator",
    "\\Microsoft\\Windows\\Customer Experience Improvement Program\\UsbCeip",
    "\\Microsoft\\Windows\\Customer Experience Improvement Program\\KernelCeipTask",
];
const TASK_FEEDBACK: &[&str] = &[
    "\\Microsoft\\Windows\\Feedback\\Siuf\\DmClient",
    "\\Microsoft\\Windows\\Feedback\\Siuf\\DmClientOnScenarioDownload",
];

const CEIP_SPECS: &[ValSpec] = &[
    (
        Hive::Hklm,
        SQM_POL,
        "CEIPEnable",
        RegTarget::U32(0),
        RegTarget::Delete,
    ),
    (
        Hive::Hklm,
        SQM_UNATTEND,
        "CEIPEnabled",
        RegTarget::U32(0),
        RegTarget::U32(1),
    ),
];

const AIT_SPECS: &[ValSpec] = &[(
    Hive::Hklm,
    APPCOMPAT_POL,
    "AITEnable",
    RegTarget::U32(0),
    RegTarget::Delete,
)];

const DATA_COLLECTION_SPECS: &[ValSpec] = &[
    (
        Hive::Hklm,
        DIAG_TESTHOOKS,
        "DisableAllUploads",
        RegTarget::U32(1),
        RegTarget::Delete,
    ),
    (
        Hive::Hklm,
        DC_WOW6432,
        "AllowTelemetry",
        RegTarget::U32(0),
        RegTarget::Delete,
    ),
    (
        Hive::Hklm,
        DC_CUR_POL,
        "AllowTelemetry",
        RegTarget::U32(0),
        RegTarget::Delete,
    ),
    (
        Hive::Hklm,
        DC_POL,
        "AllowTelemetry",
        RegTarget::U32(0),
        RegTarget::Delete,
    ),
    (
        Hive::Hklm,
        DC_CUR_POL,
        "LimitEnhancedDiagnosticDataWindowsAnalytics",
        RegTarget::U32(0),
        RegTarget::Delete,
    ),
];

const LICENSE_SPECS: &[ValSpec] = &[(
    Hive::Hklm,
    SPP_POL,
    "NoGenTicket",
    RegTarget::U32(1),
    RegTarget::Delete,
)];

const WER_SPECS: &[ValSpec] = &[
    (
        Hive::Hklm,
        WER_KEY,
        "Disabled",
        RegTarget::U32(1),
        RegTarget::Delete,
    ),
    (
        Hive::Hklm,
        WER_KEY,
        "AutoApproveOSDumps",
        RegTarget::U32(0),
        RegTarget::Delete,
    ),
    (
        Hive::Hklm,
        WER_POL,
        "AutoApproveOSDumps",
        RegTarget::U32(0),
        RegTarget::Delete,
    ),
    (
        Hive::Hklm,
        WER_CONSENT,
        "DefaultConsent",
        RegTarget::U32(1),
        RegTarget::U32(4),
    ),
    (
        Hive::Hklm,
        WER_CONSENT,
        "DefaultOverrideBehavior",
        RegTarget::U32(1),
        RegTarget::Delete,
    ),
    (
        Hive::Hklm,
        WER_KEY,
        "DontSendAdditionalData",
        RegTarget::U32(1),
        RegTarget::Delete,
    ),
    (
        Hive::Hklm,
        WER_KEY,
        "LoggingDisabled",
        RegTarget::U32(1),
        RegTarget::Delete,
    ),
    (
        Hive::Hklm,
        WER_POL,
        "LoggingDisabled",
        RegTarget::U32(1),
        RegTarget::Delete,
    ),
];

const INVENTORY_SPECS: &[ValSpec] = &[(
    Hive::Hklm,
    APPCOMPAT_POL,
    "DisableInventory",
    RegTarget::U32(1),
    RegTarget::Delete,
)];

const DOTNET_SPECS: &[ValSpec] = &[(
    Hive::Hkcu,
    HKCU_ENV,
    "DOTNET_CLI_TELEMETRY_OPTOUT",
    RegTarget::Str("1"),
    RegTarget::Delete,
)];

const POWERSHELL_SPECS: &[ValSpec] = &[(
    Hive::Hkcu,
    HKCU_ENV,
    "POWERSHELL_TELEMETRY_OPTOUT",
    RegTarget::Str("1"),
    RegTarget::Delete,
)];

const COMPAT_APPRAISER_SPECS: &[ValSpec] = &[(
    Hive::Hklm,
    IFEO_COMPAT,
    "Debugger",
    RegTarget::Str("C:\\Windows\\System32\\taskkill.exe /F /IM CompatTelRunner.exe"),
    RegTarget::Delete,
)];

const FEEDBACK_SPECS: &[ValSpec] = &[
    (
        Hive::Hkcu,
        SIUF_RULES,
        "NumberOfSIUFInPeriod",
        RegTarget::U32(0),
        RegTarget::Delete,
    ),
    (
        Hive::Hkcu,
        SIUF_RULES,
        "PeriodInNanoSeconds",
        RegTarget::Delete,
        RegTarget::Delete,
    ),
    (
        Hive::Hklm,
        DC_CUR_POL,
        "DoNotShowFeedbackNotifications",
        RegTarget::U32(1),
        RegTarget::Delete,
    ),
    (
        Hive::Hklm,
        DC_POL,
        "DoNotShowFeedbackNotifications",
        RegTarget::U32(1),
        RegTarget::Delete,
    ),
];

const LOCATION_PROVIDER_SPECS: &[ValSpec] = &[
    (
        Hive::Hklm,
        LOCATION_POL,
        "DisableWindowsLocationProvider",
        RegTarget::U32(1),
        RegTarget::Delete,
    ),
    (
        Hive::Hklm,
        LOCATION_POL,
        "DisableLocationScripting",
        RegTarget::U32(1),
        RegTarget::Delete,
    ),
    (
        Hive::Hklm,
        LOCATION_POL,
        "DisableLocation",
        RegTarget::U32(1),
        RegTarget::Delete,
    ),
    (
        Hive::Hklm,
        SENSOR_OVERRIDE,
        "SensorPermissionState",
        RegTarget::U32(0),
        RegTarget::U32(1),
    ),
    (
        Hive::Hkcu,
        DEVICE_LOCATION,
        "SensorPermissionState",
        RegTarget::Str("Deny"),
        RegTarget::Delete,
    ),
];

const CLOUD_SYNC_SPECS: &[ValSpec] = &[
    (Hive::Hklm, SETTINGSYNC_POL, "DisableSettingSync", RegTarget::U32(2), RegTarget::Delete),
    (Hive::Hklm, SETTINGSYNC_POL, "DisableSettingSyncUserOverride", RegTarget::U32(1), RegTarget::Delete),
    (Hive::Hklm, SETTINGSYNC_POL, "DisableSyncOnPaidNetwork", RegTarget::U32(1), RegTarget::Delete),
    (Hive::Hkcu, SETTINGSYNC_CUR, "SyncPolicy", RegTarget::U32(5), RegTarget::Delete),
    (Hive::Hklm, SETTINGSYNC_POL, "DisableApplicationSettingSync", RegTarget::U32(2), RegTarget::Delete),
    (Hive::Hklm, SETTINGSYNC_POL, "DisableApplicationSettingSyncUserOverride", RegTarget::U32(1), RegTarget::Delete),
    (Hive::Hklm, SETTINGSYNC_POL, "DisableAppSyncSettingSync", RegTarget::U32(2), RegTarget::Delete),
    (Hive::Hklm, SETTINGSYNC_POL, "DisableAppSyncSettingSyncUserOverride", RegTarget::U32(1), RegTarget::Delete),
    (Hive::Hklm, SETTINGSYNC_POL, "DisableCredentialsSettingSync", RegTarget::U32(2), RegTarget::Delete),
    (Hive::Hklm, SETTINGSYNC_POL, "DisableCredentialsSettingSyncUserOverride", RegTarget::U32(1), RegTarget::Delete),
    (Hive::Hkcu, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\SettingSync\\Groups\\Credentials", "Enabled", RegTarget::U32(0), RegTarget::Delete),
    (Hive::Hklm, SETTINGSYNC_POL, "DisableDesktopThemeSettingSync", RegTarget::U32(2), RegTarget::Delete),
    (Hive::Hklm, SETTINGSYNC_POL, "DisableDesktopThemeSettingSyncUserOverride", RegTarget::U32(1), RegTarget::Delete),
    (Hive::Hklm, SETTINGSYNC_POL, "DisablePersonalizationSettingSync", RegTarget::U32(2), RegTarget::Delete),
    (Hive::Hklm, SETTINGSYNC_POL, "DisablePersonalizationSettingSyncUserOverride", RegTarget::U32(1), RegTarget::Delete),
    (Hive::Hklm, SETTINGSYNC_POL, "DisableStartLayoutSettingSync", RegTarget::U32(2), RegTarget::Delete),
    (Hive::Hklm, SETTINGSYNC_POL, "DisableStartLayoutSettingSyncUserOverride", RegTarget::U32(1), RegTarget::Delete),
    (Hive::Hklm, SETTINGSYNC_POL, "DisableWebBrowserSettingSync", RegTarget::U32(2), RegTarget::Delete),
    (Hive::Hklm, SETTINGSYNC_POL, "DisableWebBrowserSettingSyncUserOverride", RegTarget::U32(1), RegTarget::Delete),
    (Hive::Hklm, SETTINGSYNC_POL, "DisableWindowsSettingSync", RegTarget::U32(2), RegTarget::Delete),
    (Hive::Hklm, SETTINGSYNC_POL, "DisableWindowsSettingSyncUserOverride", RegTarget::U32(1), RegTarget::Delete),
    (Hive::Hkcu, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\SettingSync\\Groups\\Language", "Enabled", RegTarget::U32(0), RegTarget::Delete),
];

const PRIVACY_CONSENT_SPECS: &[ValSpec] = &[(
    Hive::Hkcu,
    PERSONALIZATION_SETTINGS,
    "AcceptedPrivacyPolicy",
    RegTarget::U32(0),
    RegTarget::U32(1),
)];

// --- Разрешения приложений ---

const PERM_LOCATION_SPECS: &[ValSpec] = &[
    (Hive::Hklm, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\location", "Value", RegTarget::Str("Deny"), RegTarget::Str("Allow")),
    (Hive::Hklm, LFSVC_CONFIG, "Status", RegTarget::U32(0), RegTarget::Delete),
    (Hive::Hklm, APP_PRIVACY, "LetAppsAccessLocation", RegTarget::U32(2), RegTarget::Delete),
];

const PERM_ACCOUNT_SPECS: &[ValSpec] = &[
    (Hive::Hklm, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\userAccountInformation", "Value", RegTarget::Str("Deny"), RegTarget::Str("Allow")),
    (Hive::Hklm, APP_PRIVACY, "LetAppsAccessAccountInfo", RegTarget::U32(2), RegTarget::Delete),
];

const PERM_MOTION_SPECS: &[ValSpec] = &[
    (Hive::Hklm, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\activity", "Value", RegTarget::Str("Deny"), RegTarget::Str("Allow")),
    (Hive::Hklm, APP_PRIVACY, "LetAppsAccessMotion", RegTarget::U32(2), RegTarget::Delete),
];

const PERM_PHONE_SPECS: &[ValSpec] = &[(
    Hive::Hklm,
    APP_PRIVACY,
    "LetAppsAccessPhone",
    RegTarget::U32(2),
    RegTarget::Delete,
)];

const PERM_TRUSTED_DEVICES_SPECS: &[ValSpec] = &[(
    Hive::Hklm,
    APP_PRIVACY,
    "LetAppsAccessTrustedDevices",
    RegTarget::U32(2),
    RegTarget::Delete,
)];

const PERM_SYNC_DEVICES_SPECS: &[ValSpec] = &[(
    Hive::Hklm,
    APP_PRIVACY,
    "LetAppsSyncWithDevices",
    RegTarget::U32(2),
    RegTarget::Delete,
)];

const PERM_DIAGNOSTICS_SPECS: &[ValSpec] = &[
    (Hive::Hklm, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\appDiagnostics", "Value", RegTarget::Str("Deny"), RegTarget::Str("Allow")),
    (Hive::Hklm, APP_PRIVACY, "LetAppsGetDiagnosticInfo", RegTarget::U32(2), RegTarget::Delete),
];

const PERM_CONTACTS_SPECS: &[ValSpec] = &[
    (Hive::Hklm, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\contacts", "Value", RegTarget::Str("Deny"), RegTarget::Str("Allow")),
    (Hive::Hklm, APP_PRIVACY, "LetAppsAccessContacts", RegTarget::U32(2), RegTarget::Delete),
];

const PERM_CALENDAR_SPECS: &[ValSpec] = &[
    (Hive::Hklm, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\appointments", "Value", RegTarget::Str("Deny"), RegTarget::Str("Allow")),
    (Hive::Hklm, APP_PRIVACY, "LetAppsAccessCalendar", RegTarget::U32(2), RegTarget::Delete),
];

const PERM_CALL_HISTORY_SPECS: &[ValSpec] = &[
    (Hive::Hklm, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\phoneCallHistory", "Value", RegTarget::Str("Deny"), RegTarget::Str("Allow")),
    (Hive::Hklm, APP_PRIVACY, "LetAppsAccessCallHistory", RegTarget::U32(2), RegTarget::Delete),
];

const PERM_EMAIL_SPECS: &[ValSpec] = &[
    (Hive::Hklm, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\email", "Value", RegTarget::Str("Deny"), RegTarget::Str("Allow")),
    (Hive::Hklm, APP_PRIVACY, "LetAppsAccessEmail", RegTarget::U32(2), RegTarget::Delete),
];

const PERM_TASKS_SPECS: &[ValSpec] = &[
    (Hive::Hklm, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\userDataTasks", "Value", RegTarget::Str("Deny"), RegTarget::Str("Allow")),
    (Hive::Hklm, APP_PRIVACY, "LetAppsAccessTasks", RegTarget::U32(2), RegTarget::Delete),
];

const PERM_MESSAGING_SPECS: &[ValSpec] = &[
    (Hive::Hklm, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\chat", "Value", RegTarget::Str("Deny"), RegTarget::Str("Allow")),
    (Hive::Hklm, APP_PRIVACY, "LetAppsAccessMessaging", RegTarget::U32(2), RegTarget::Delete),
];

const PERM_RADIOS_SPECS: &[ValSpec] = &[
    (Hive::Hklm, "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\radios", "Value", RegTarget::Str("Deny"), RegTarget::Str("Allow")),
    (Hive::Hklm, APP_PRIVACY, "LetAppsAccessRadios", RegTarget::U32(2), RegTarget::Delete),
];

const PERM_BLUETOOTH_SPECS: &[ValSpec] = &[(
    Hive::Hklm,
    "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\bluetoothSync",
    "Value",
    RegTarget::Str("Deny"),
    RegTarget::Str("Allow"),
)];

const PERM_DOCUMENTS_SPECS: &[ValSpec] = &[(
    Hive::Hklm,
    "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\documentsLibrary",
    "Value",
    RegTarget::Str("Deny"),
    RegTarget::Str("Allow"),
)];

const PERM_PICTURES_SPECS: &[ValSpec] = &[(
    Hive::Hklm,
    "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\picturesLibrary",
    "Value",
    RegTarget::Str("Deny"),
    RegTarget::Str("Allow"),
)];

const PERM_VIDEOS_SPECS: &[ValSpec] = &[(
    Hive::Hklm,
    "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\videosLibrary",
    "Value",
    RegTarget::Str("Deny"),
    RegTarget::Str("Allow"),
)];

const PERM_BROAD_FS_SPECS: &[ValSpec] = &[(
    Hive::Hklm,
    "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\broadFileSystemAccess",
    "Value",
    RegTarget::Str("Deny"),
    RegTarget::Str("Allow"),
)];

// --- Функции чтения и применения ---

fn read_telemetry_services() -> Option<bool> {
    services_all_disabled(TELEMETRY_SERVICES)
}

fn apply_telemetry_services(on: bool) -> Result<(), String> {
    set_services_disabled(TELEMETRY_SERVICES, on)
}

fn read_ceip() -> Option<bool> {
    Some(specs_match(true, CEIP_SPECS))
}

fn apply_ceip(on: bool) -> Result<(), String> {
    apply_specs(on, CEIP_SPECS)
}

fn read_ait() -> Option<bool> {
    Some(specs_match(true, AIT_SPECS))
}

fn apply_ait(on: bool) -> Result<(), String> {
    apply_specs(on, AIT_SPECS)
}

fn read_data_collection() -> Option<bool> {
    Some(specs_match(true, DATA_COLLECTION_SPECS))
}

fn apply_data_collection(on: bool) -> Result<(), String> {
    apply_specs(on, DATA_COLLECTION_SPECS)
}

fn read_license_telemetry() -> Option<bool> {
    Some(specs_match(true, LICENSE_SPECS))
}

fn apply_license_telemetry(on: bool) -> Result<(), String> {
    apply_specs(on, LICENSE_SPECS)
}

fn read_wer() -> Option<bool> {
    Some(
        specs_match(true, WER_SPECS)
            && all_tasks_disabled(TASK_QUEUE_REPORTING).unwrap_or(true)
            && services_all_disabled(WER_SERVICES).unwrap_or(true),
    )
}

fn apply_wer(on: bool) -> Result<(), String> {
    apply_specs(on, WER_SPECS)?;
    // Безымянное (по умолчанию) значение REG_SZ в политике Consent:
    // BoosterX не проверяет этот шаг, поэтому в read_wer оно не участвует.
    if on {
        sys::reg_set_default_str(Hive::Hklm, WER_POL_CONSENT, "0")?;
    } else {
        sys::reg_delete_val(Hive::Hklm, WER_POL_CONSENT, "")?;
    }
    set_tasks_disabled(TASK_QUEUE_REPORTING, on)?;
    set_services_disabled(WER_SERVICES, on)
}

fn read_inventory() -> Option<bool> {
    Some(
        specs_match(true, INVENTORY_SPECS)
            && all_tasks_disabled(INVENTORY_TASKS).unwrap_or(true),
    )
}

fn apply_inventory(on: bool) -> Result<(), String> {
    apply_specs(on, INVENTORY_SPECS)?;
    set_tasks_disabled(INVENTORY_TASKS, on)
}

fn read_dotnet_telemetry() -> Option<bool> {
    Some(specs_match(true, DOTNET_SPECS))
}

fn apply_dotnet_telemetry(on: bool) -> Result<(), String> {
    apply_specs(on, DOTNET_SPECS)?;
    sys::broadcast_environment_change();
    Ok(())
}

fn read_powershell_telemetry() -> Option<bool> {
    Some(specs_match(true, POWERSHELL_SPECS))
}

fn apply_powershell_telemetry(on: bool) -> Result<(), String> {
    apply_specs(on, POWERSHELL_SPECS)?;
    sys::broadcast_environment_change();
    Ok(())
}

fn read_webcam_telemetry() -> Option<bool> {
    all_tasks_disabled(TASK_DEVICE)
}

fn apply_webcam_telemetry(on: bool) -> Result<(), String> {
    set_tasks_disabled(TASK_DEVICE, on)
}

fn read_compat_appraiser() -> Option<bool> {
    Some(specs_match(true, COMPAT_APPRAISER_SPECS))
}

fn apply_compat_appraiser(on: bool) -> Result<(), String> {
    apply_specs(on, COMPAT_APPRAISER_SPECS)
}

fn read_ceip_updater() -> Option<bool> {
    all_tasks_disabled(TASK_PROGRAM_DATA)
}

fn apply_ceip_updater(on: bool) -> Result<(), String> {
    set_tasks_disabled(TASK_PROGRAM_DATA, on)
}

fn read_startup_app_task() -> Option<bool> {
    all_tasks_disabled(TASK_STARTUP_APP)
}

fn apply_startup_app_task(on: bool) -> Result<(), String> {
    set_tasks_disabled(TASK_STARTUP_APP, on)
}

fn read_ceip_tasks() -> Option<bool> {
    all_tasks_disabled(TASK_CEIP)
}

fn apply_ceip_tasks(on: bool) -> Result<(), String> {
    set_tasks_disabled(TASK_CEIP, on)
}

fn read_feedback() -> Option<bool> {
    Some(
        specs_match(true, FEEDBACK_SPECS)
            && all_tasks_disabled(TASK_FEEDBACK).unwrap_or(true),
    )
}

fn apply_feedback(on: bool) -> Result<(), String> {
    apply_specs(on, FEEDBACK_SPECS)?;
    set_tasks_disabled(TASK_FEEDBACK, on)
}

fn read_location_provider() -> Option<bool> {
    Some(specs_match(true, LOCATION_PROVIDER_SPECS))
}

fn apply_location_provider(on: bool) -> Result<(), String> {
    apply_specs(on, LOCATION_PROVIDER_SPECS)
}

fn read_cloud_sync() -> Option<bool> {
    Some(specs_match(true, CLOUD_SYNC_SPECS))
}

fn apply_cloud_sync(on: bool) -> Result<(), String> {
    apply_specs(on, CLOUD_SYNC_SPECS)
}

fn read_privacy_consent() -> Option<bool> {
    Some(specs_match(true, PRIVACY_CONSENT_SPECS))
}

fn apply_privacy_consent(on: bool) -> Result<(), String> {
    apply_specs(on, PRIVACY_CONSENT_SPECS)
}

fn read_perm_location() -> Option<bool> {
    Some(specs_match(true, PERM_LOCATION_SPECS))
}
fn apply_perm_location(on: bool) -> Result<(), String> {
    apply_specs(on, PERM_LOCATION_SPECS)
}

fn read_perm_account() -> Option<bool> {
    Some(specs_match(true, PERM_ACCOUNT_SPECS))
}
fn apply_perm_account(on: bool) -> Result<(), String> {
    apply_specs(on, PERM_ACCOUNT_SPECS)
}

fn read_perm_motion() -> Option<bool> {
    Some(specs_match(true, PERM_MOTION_SPECS))
}
fn apply_perm_motion(on: bool) -> Result<(), String> {
    apply_specs(on, PERM_MOTION_SPECS)
}

fn read_perm_phone() -> Option<bool> {
    Some(specs_match(true, PERM_PHONE_SPECS))
}
fn apply_perm_phone(on: bool) -> Result<(), String> {
    apply_specs(on, PERM_PHONE_SPECS)
}

fn read_perm_trusted_devices() -> Option<bool> {
    Some(specs_match(true, PERM_TRUSTED_DEVICES_SPECS))
}
fn apply_perm_trusted_devices(on: bool) -> Result<(), String> {
    apply_specs(on, PERM_TRUSTED_DEVICES_SPECS)
}

fn read_perm_sync_devices() -> Option<bool> {
    Some(specs_match(true, PERM_SYNC_DEVICES_SPECS))
}
fn apply_perm_sync_devices(on: bool) -> Result<(), String> {
    apply_specs(on, PERM_SYNC_DEVICES_SPECS)
}

fn read_perm_diagnostics() -> Option<bool> {
    Some(specs_match(true, PERM_DIAGNOSTICS_SPECS))
}
fn apply_perm_diagnostics(on: bool) -> Result<(), String> {
    apply_specs(on, PERM_DIAGNOSTICS_SPECS)
}

fn read_perm_contacts() -> Option<bool> {
    Some(specs_match(true, PERM_CONTACTS_SPECS))
}
fn apply_perm_contacts(on: bool) -> Result<(), String> {
    apply_specs(on, PERM_CONTACTS_SPECS)
}

fn read_perm_calendar() -> Option<bool> {
    Some(specs_match(true, PERM_CALENDAR_SPECS))
}
fn apply_perm_calendar(on: bool) -> Result<(), String> {
    apply_specs(on, PERM_CALENDAR_SPECS)
}

fn read_perm_call_history() -> Option<bool> {
    Some(specs_match(true, PERM_CALL_HISTORY_SPECS))
}
fn apply_perm_call_history(on: bool) -> Result<(), String> {
    apply_specs(on, PERM_CALL_HISTORY_SPECS)
}

fn read_perm_email() -> Option<bool> {
    Some(specs_match(true, PERM_EMAIL_SPECS))
}
fn apply_perm_email(on: bool) -> Result<(), String> {
    apply_specs(on, PERM_EMAIL_SPECS)
}

fn read_perm_tasks() -> Option<bool> {
    Some(specs_match(true, PERM_TASKS_SPECS))
}
fn apply_perm_tasks(on: bool) -> Result<(), String> {
    apply_specs(on, PERM_TASKS_SPECS)
}

fn read_perm_messaging() -> Option<bool> {
    Some(specs_match(true, PERM_MESSAGING_SPECS))
}
fn apply_perm_messaging(on: bool) -> Result<(), String> {
    apply_specs(on, PERM_MESSAGING_SPECS)
}

fn read_perm_radios() -> Option<bool> {
    Some(specs_match(true, PERM_RADIOS_SPECS))
}
fn apply_perm_radios(on: bool) -> Result<(), String> {
    apply_specs(on, PERM_RADIOS_SPECS)
}

fn read_perm_bluetooth() -> Option<bool> {
    Some(specs_match(true, PERM_BLUETOOTH_SPECS))
}
fn apply_perm_bluetooth(on: bool) -> Result<(), String> {
    apply_specs(on, PERM_BLUETOOTH_SPECS)
}

fn read_perm_documents() -> Option<bool> {
    Some(specs_match(true, PERM_DOCUMENTS_SPECS))
}
fn apply_perm_documents(on: bool) -> Result<(), String> {
    apply_specs(on, PERM_DOCUMENTS_SPECS)
}

fn read_perm_pictures() -> Option<bool> {
    Some(specs_match(true, PERM_PICTURES_SPECS))
}
fn apply_perm_pictures(on: bool) -> Result<(), String> {
    apply_specs(on, PERM_PICTURES_SPECS)
}

fn read_perm_videos() -> Option<bool> {
    Some(specs_match(true, PERM_VIDEOS_SPECS))
}
fn apply_perm_videos(on: bool) -> Result<(), String> {
    apply_specs(on, PERM_VIDEOS_SPECS)
}

fn read_perm_broad_fs() -> Option<bool> {
    Some(specs_match(true, PERM_BROAD_FS_SPECS))
}
fn apply_perm_broad_fs(on: bool) -> Result<(), String> {
    apply_specs(on, PERM_BROAD_FS_SPECS)
}

// ============================================================
//  Безопасность: AMSI, автошифрование, Spectre v2, HDCP, Defender
// ============================================================

fn read_amsi() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hklm, WBEM_KEY, "AmsiEnable") == Some(0))
}

fn apply_amsi(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hklm, WBEM_KEY, "AmsiEnable", 0)
    } else {
        sys::reg_delete_val(Hive::Hklm, WBEM_KEY, "AmsiEnable")
    }
}

fn read_auto_encryption() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hklm, BITLOCKER_CTL, "PreventDeviceEncryption") == Some(1))
}

fn apply_auto_encryption(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hklm, BITLOCKER_CTL, "PreventDeviceEncryption", 1)
    } else {
        sys::reg_delete_val(Hive::Hklm, BITLOCKER_CTL, "PreventDeviceEncryption")
    }
}

fn read_spectre_v2() -> Option<bool> {
    let override_val =
        sys::reg_get_u32(Hive::Hklm, MEMORY_MANAGEMENT, "FeatureSettingsOverride").unwrap_or(0);
    let mask =
        sys::reg_get_u32(Hive::Hklm, MEMORY_MANAGEMENT, "FeatureSettingsOverrideMask").unwrap_or(3);
    // Бит 1 (значение 2) отвечает за отключение митигации Spectre Variant 2.
    Some(override_val & mask & 2 == 0)
}

fn apply_spectre_v2(on: bool) -> Result<(), String> {
    if on {
        sys::reg_delete_val(Hive::Hklm, MEMORY_MANAGEMENT, "FeatureSettingsOverride")?;
        sys::reg_delete_val(Hive::Hklm, MEMORY_MANAGEMENT, "FeatureSettingsOverrideMask")
    } else {
        sys::reg_set_u32(Hive::Hklm, MEMORY_MANAGEMENT, "FeatureSettingsOverride", 2)?;
        sys::reg_set_u32(Hive::Hklm, MEMORY_MANAGEMENT, "FeatureSettingsOverrideMask", 3)
    }
}

const HDCP_VALUES: &[&str] = &["RMHdcpKeyEnable", "RMHdcpEnable"];
const INTEL_HDCP_SERVICES: &[(&str, u32)] = &[("cphs", 3), ("cplspcon", 3)];

/// Ветки реестра NVIDIA в классе дисплеев (0000, 0001, ...).
fn nvidia_display_keys() -> Vec<String> {
    let mut keys = Vec::new();
    for sub in sys::reg_subkey_names(Hive::Hklm, DISPLAY_CLASS) {
        let full = format!("{}\\{}", DISPLAY_CLASS, sub);
        let desc = sys::reg_get_str(Hive::Hklm, &full, "DriverDesc").unwrap_or_default();
        let provider = sys::reg_get_str(Hive::Hklm, &full, "ProviderName").unwrap_or_default();
        if format!("{} {}", desc, provider).to_lowercase().contains("nvidia") {
            keys.push(full);
        }
    }
    keys
}

fn read_hdcp() -> Option<bool> {
    let nvidia = nvidia_display_keys();
    let mut found = !nvidia.is_empty();
    for key in &nvidia {
        for name in HDCP_VALUES {
            if sys::reg_get_u32(Hive::Hklm, key, name) != Some(0) {
                return Some(false);
            }
        }
    }
    let intel = services_all_disabled(INTEL_HDCP_SERVICES);
    if intel.is_some() {
        found = true;
    }
    if intel == Some(false) {
        return Some(false);
    }
    found.then_some(true)
}

fn apply_hdcp(on: bool) -> Result<(), String> {
    let nvidia = nvidia_display_keys();
    if on {
        for key in &nvidia {
            for name in HDCP_VALUES {
                sys::reg_set_u32(Hive::Hklm, key, name, 0)?;
            }
        }
    } else {
        for key in &nvidia {
            for name in HDCP_VALUES {
                sys::reg_delete_val(Hive::Hklm, key, name)?;
            }
        }
    }
    set_services_disabled(INTEL_HDCP_SERVICES, on)
}

// ============================================================
//  Безопасность: полное отключение Microsoft Defender
// ============================================================

/// Политики, которые выставляются при отключении Defender (и удаляются при возврате).
const DEFENDER_POLICY_VALUES: &[(&str, &str, u32)] = &[
    (DEFENDER_POLICY, "DisableAntiSpyware", 1),
    (DEFENDER_RT_POLICY, "DisableRealtimeMonitoring", 1),
    (DEFENDER_RT_POLICY, "DisableBehaviorMonitoring", 1),
    (DEFENDER_RT_POLICY, "DisableIOAVProtection", 1),
];

fn read_defender_disabled() -> Option<bool> {
    let policies_ok = DEFENDER_POLICY_VALUES
        .iter()
        .all(|&(key, name, val)| sys::reg_get_u32(Hive::Hklm, key, name) == Some(val));
    let start = |name: &str| sys::reg_get_u32(Hive::Hklm, &svc_key(name), "Start");
    let win_ok = matches!(start("WinDefend"), Some(3) | Some(4));
    let drivers_ok = ["WdBoot", "WdFilter", "WdNisDrv"]
        .iter()
        .all(|n| start(n).is_none_or(|v| v >= 3));
    let extra_ok = ["WdNisSvc", "Sense", "SecurityHealthService", "wscsvc"]
        .iter()
        .all(|n| start(n).is_none_or(|v| v == 4));
    Some(policies_ok && win_ok && drivers_ok && extra_ok)
}

/// PowerShell-скрипт для запуска от SYSTEM: полное отключение Defender (`on = true`)
/// или возврат политик, служб, драйверов и Tamper Protection к штатным значениям.
fn defender_script(on: bool) -> &'static str {
    if on {
        r#"
$feat = 'HKLM:\SOFTWARE\Microsoft\Windows Defender\Features'
if (-not (Test-Path -LiteralPath $feat)) { New-Item -Path $feat -Force | Out-Null }
Set-ItemProperty -LiteralPath $feat -Name 'TamperProtection' -Value 0 -Type DWord

$pol = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows Defender'
if (-not (Test-Path -LiteralPath $pol)) { New-Item -Path $pol -Force | Out-Null }
Set-ItemProperty -LiteralPath $pol -Name 'DisableAntiSpyware' -Value 1 -Type DWord
$rt = Join-Path $pol 'Real-Time Protection'
if (-not (Test-Path -LiteralPath $rt)) { New-Item -Path $rt -Force | Out-Null }
foreach ($n in 'DisableRealtimeMonitoring','DisableBehaviorMonitoring','DisableIOAVProtection') {
    Set-ItemProperty -LiteralPath $rt -Name $n -Value 1 -Type DWord
}

$svc = 'HKLM:\SYSTEM\CurrentControlSet\Services'
$targets = [ordered]@{ WinDefend = 3; WdBoot = 3; WdFilter = 3; WdNisDrv = 3; WdNisSvc = 4; Sense = 4; SecurityHealthService = 4; wscsvc = 4 }
foreach ($name in $targets.Keys) {
    $p = Join-Path $svc $name
    if (Test-Path -LiteralPath $p) { Set-ItemProperty -LiteralPath $p -Name 'Start' -Value $targets[$name] -Type DWord }
}

Get-ScheduledTask -TaskPath '\Microsoft\Windows\Windows Defender\*' -ErrorAction SilentlyContinue | ForEach-Object {
    try { Disable-ScheduledTask -TaskName $_.TaskName -TaskPath $_.TaskPath -ErrorAction Stop | Out-Null } catch {}
}
foreach ($name in 'WinDefend','WdNisSvc','Sense','SecurityHealthService','wscsvc') {
    & sc.exe stop $name 2>$null | Out-Null
}

$t = (Get-ItemProperty -LiteralPath $feat -Name 'TamperProtection' -ErrorAction SilentlyContinue).TamperProtection
if ($t -ne 0) { throw "Не удалось отключить защиту от подделки (TamperProtection=$t). Отключите её вручную в Безопасность Windows и повторите." }
if ((Get-ItemProperty -LiteralPath $pol -Name 'DisableAntiSpyware' -ErrorAction SilentlyContinue).DisableAntiSpyware -ne 1) { throw 'Не удалось записать политику DisableAntiSpyware' }
foreach ($name in @('DisableRealtimeMonitoring','DisableBehaviorMonitoring','DisableIOAVProtection')) {
    if ((Get-ItemProperty -LiteralPath $rt -Name $name -ErrorAction SilentlyContinue).$name -ne 1) { throw "Не удалось записать политику $name" }
}
foreach ($name in $targets.Keys) {
    $p = Join-Path $svc $name
    if (Test-Path -LiteralPath $p) {
        $v = (Get-ItemProperty -LiteralPath $p -Name 'Start' -ErrorAction SilentlyContinue).Start
        if ($v -ne $targets[$name]) { throw "Не удалось изменить запуск службы $name (Start=$v)" }
    }
}
'Defender disabled'
"#
    } else {
        r#"
$feat = 'HKLM:\SOFTWARE\Microsoft\Windows Defender\Features'
if (Test-Path -LiteralPath $feat) { Set-ItemProperty -LiteralPath $feat -Name 'TamperProtection' -Value 5 -Type DWord }

$pol = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows Defender'
if (Test-Path -LiteralPath $pol) {
    foreach ($n in 'DisableAntiSpyware','DisableAntiVirus') { Remove-ItemProperty -LiteralPath $pol -Name $n -ErrorAction SilentlyContinue }
    $rt = Join-Path $pol 'Real-Time Protection'
    if (Test-Path -LiteralPath $rt) {
        foreach ($n in 'DisableRealtimeMonitoring','DisableBehaviorMonitoring','DisableIOAVProtection','DisableScanOnRealtimeEnable') { Remove-ItemProperty -LiteralPath $rt -Name $n -ErrorAction SilentlyContinue }
    }
}

$svc = 'HKLM:\SYSTEM\CurrentControlSet\Services'
$targets = [ordered]@{ WinDefend = 2; WdBoot = 0; WdFilter = 0; WdNisDrv = 1; WdNisSvc = 3; Sense = 3; SecurityHealthService = 2; wscsvc = 2 }
foreach ($name in $targets.Keys) {
    $p = Join-Path $svc $name
    if (Test-Path -LiteralPath $p) { Set-ItemProperty -LiteralPath $p -Name 'Start' -Value $targets[$name] -Type DWord }
}

Get-ScheduledTask -TaskPath '\Microsoft\Windows\Windows Defender\*' -ErrorAction SilentlyContinue | ForEach-Object {
    try { Enable-ScheduledTask -TaskName $_.TaskName -TaskPath $_.TaskPath -ErrorAction Stop | Out-Null } catch {}
}

foreach ($name in $targets.Keys) {
    $p = Join-Path $svc $name
    if (Test-Path -LiteralPath $p) {
        $v = (Get-ItemProperty -LiteralPath $p -Name 'Start' -ErrorAction SilentlyContinue).Start
        if ($v -ne $targets[$name]) { throw "Не удалось вернуть запуск службы $name (Start=$v)" }
    }
}
if (Test-Path -LiteralPath $feat) {
    if ((Get-ItemProperty -LiteralPath $feat -Name 'TamperProtection' -ErrorAction SilentlyContinue).TamperProtection -ne 5) { throw 'Не удалось вернуть защиту от подделки' }
}
'Defender enabled'
"#
    }
}

fn apply_defender_disabled(on: bool) -> Result<(), String> {
    sys::run_ps_as_system(defender_script(on), "defender").map(|_| ())
}

// ============================================================
//  Задачи: наборы заданий планировщика Windows
// ============================================================

const TASKS_FLIGHTING: &[&str] = &[
    "\\Microsoft\\Windows\\Flighting\\OneSettings\\RefreshCache",
    "\\Microsoft\\Windows\\Flighting\\FeatureConfig\\UsageDataFlushing",
    "\\Microsoft\\Windows\\Flighting\\FeatureConfig\\ReconcileFeatures",
    "\\Microsoft\\Windows\\Flighting\\FeatureConfig\\UsageDataReporting",
];

const TASKS_MAPS: &[&str] = &[
    "\\Microsoft\\Windows\\Maps\\MapsToastTask",
    "\\Microsoft\\Windows\\Maps\\MapsUpdateTask",
    "\\Microsoft\\Windows\\Location\\Notifications",
    "\\Microsoft\\Windows\\Location\\WindowsActionDialog",
];

const TASKS_MOBILE: &[&str] =
    &["\\Microsoft\\Windows\\Mobile Broadband Accounts\\MNO Metadata Parser"];

const TASKS_PROXY: &[&str] = &["\\Microsoft\\Windows\\Autochk\\Proxy"];

const TASKS_WINSAT: &[&str] = &["\\Microsoft\\Windows\\Maintenance\\WinSAT"];

const TASKS_LANGUAGES: &[&str] = &[
    "\\Microsoft\\Windows\\International\\Synchronize Language Settings",
    "\\Microsoft\\Windows\\LanguageComponentsInstaller\\Installation",
    "\\Microsoft\\Windows\\LanguageComponentsInstaller\\ReconcileLanguageResources",
    "\\Microsoft\\Windows\\LanguageComponentsInstaller\\Uninstallation",
    "\\Microsoft\\Windows\\MUI\\LPRemove",
];

const TASKS_SETTINGSYNC: &[&str] = &[
    "\\Microsoft\\Windows\\SettingSync\\BackgroundUploadTask",
    "\\Microsoft\\Windows\\SettingSync\\NetworkStateChangeTask",
];

const TASKS_STORE: &[&str] = &[
    "\\Microsoft\\Windows\\PushToInstall\\Registration",
    "\\Microsoft\\Windows\\PushToInstall\\LoginCheck",
];

const TASKS_ANALYSIS: &[&str] = &[
    "\\Microsoft\\Windows\\Power Efficiency Diagnostics\\AnalyzeSystem",
    "\\Microsoft\\Windows\\AppListBackup\\Backup",
];

const TASKS_DIAGNOSTICS: &[&str] = &[
    "\\Microsoft\\Windows\\Chkdsk\\ProactiveScan",
    "\\Microsoft\\Windows\\Diagnosis\\RecommendedTroubleshootingScanner",
    "\\Microsoft\\Windows\\Diagnosis\\Scheduled",
    "\\Microsoft\\Windows\\DiskDiagnostic\\Microsoft-Windows-DiskDiagnosticDataCollector",
    "\\Microsoft\\Windows\\DiskDiagnostic\\Microsoft-Windows-DiskDiagnosticResolver",
    "\\Microsoft\\Windows\\DiskFootprint\\Diagnostics",
    "\\Microsoft\\Windows\\DiskFootprint\\StorageSense",
    "\\Microsoft\\Windows\\MemoryDiagnostic\\RunFullMemoryDiagnostic",
    "\\Microsoft\\Windows\\MemoryDiagnostic\\ProcessMemoryDiagnosticEvents",
    "\\Microsoft\\Windows\\MemoryDiagnostic\\CorruptionDetector",
    "\\Microsoft\\Windows\\MemoryDiagnostic\\DecompressionFailureDetector",
    "\\Microsoft\\Windows\\BrokerInfrastructure\\BgTaskRegistrationMaintenanceTask",
    "\\Microsoft\\Windows\\ApplicationData\\appuriverifierdaily",
    "\\Microsoft\\Windows\\ApplicationData\\appuriverifierinstall",
    "\\Microsoft\\Windows\\WindowsColorSystem\\Calibration Loader",
];

const TASKS_REMOTE_ASSISTANCE: &[&str] =
    &["\\Microsoft\\Windows\\RemoteAssistance\\RemoteAssistanceTask"];

const TASKS_POLICY: &[&str] = &[
    "\\Microsoft\\Windows\\Active Directory Rights Management Services Client\\AD RMS Rights Policy Template Management (Automated)",
    "\\Microsoft\\Windows\\Active Directory Rights Management Services Client\\AD RMS Rights Policy Template Management (Manual)",
    "\\Microsoft\\Windows\\User Profile Service\\HiveUploadTask",
    "\\Microsoft\\Windows\\Work Folders\\Work Folders Logon Synchronization",
];

const TASKS_HDD: &[&str] = &[
    "\\Microsoft\\Windows\\Data Integrity Scan\\Data Integrity Scan",
    "\\Microsoft\\Windows\\Data Integrity Scan\\Data Integrity Scan for Crash Recovery",
    "\\Microsoft\\Windows\\Data Integrity Scan\\Data Integrity Check And Scan",
    "\\Microsoft\\Windows\\Defrag\\ScheduledDefrag",
];

/// Пары функций «прочитать состояние / переключить задачи» для каждого набора.
macro_rules! task_bundle {
    ($read:ident, $apply:ident, $tasks:ident) => {
        fn $read() -> Option<bool> {
            all_tasks_disabled($tasks)
        }
        fn $apply(on: bool) -> Result<(), String> {
            set_tasks_disabled($tasks, on)
        }
    };
}

task_bundle!(read_tasks_flighting, apply_tasks_flighting, TASKS_FLIGHTING);
task_bundle!(read_tasks_maps, apply_tasks_maps, TASKS_MAPS);
task_bundle!(read_tasks_mobile, apply_tasks_mobile, TASKS_MOBILE);
task_bundle!(read_tasks_proxy, apply_tasks_proxy, TASKS_PROXY);
task_bundle!(read_tasks_winsat, apply_tasks_winsat, TASKS_WINSAT);
task_bundle!(read_tasks_languages, apply_tasks_languages, TASKS_LANGUAGES);
task_bundle!(read_tasks_settingsync, apply_tasks_settingsync, TASKS_SETTINGSYNC);
task_bundle!(read_tasks_store, apply_tasks_store, TASKS_STORE);
task_bundle!(read_tasks_analysis, apply_tasks_analysis, TASKS_ANALYSIS);
task_bundle!(read_tasks_diagnostics, apply_tasks_diagnostics, TASKS_DIAGNOSTICS);
task_bundle!(
    read_tasks_remote_assistance,
    apply_tasks_remote_assistance,
    TASKS_REMOTE_ASSISTANCE
);
task_bundle!(read_tasks_policy, apply_tasks_policy, TASKS_POLICY);
task_bundle!(read_tasks_hdd, apply_tasks_hdd, TASKS_HDD);

// ============================================================
//  Разное: сеть, мультимедиа, память, ввод, WPBT
// ============================================================

const MEDIA_SYSTEM_PROFILE: &str =
    "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Multimedia\\SystemProfile";
const TSX_KERNEL_KEY: &str = "SYSTEM\\CurrentControlSet\\Control\\Session Manager\\kernel";
const POWER_THROTTLING_KEY: &str = "SYSTEM\\CurrentControlSet\\Control\\Power\\PowerThrottling";
const MOUCLASS_PARAMS: &str = "SYSTEM\\CurrentControlSet\\Services\\mouclass\\Parameters";
const KBDCLASS_PARAMS: &str = "SYSTEM\\CurrentControlSet\\Services\\kbdclass\\Parameters";
const SESSION_MANAGER_KEY: &str = "SYSTEM\\CurrentControlSet\\Control\\Session Manager";

// --- NetworkThrottlingIndex ---

pub fn read_network_throttling() -> u32 {
    sys::reg_get_u32(Hive::Hklm, MEDIA_SYSTEM_PROFILE, "NetworkThrottlingIndex").unwrap_or(10)
}

pub fn apply_network_throttling(v: u32) -> Result<(), String> {
    sys::reg_set_u32(
        Hive::Hklm,
        MEDIA_SYSTEM_PROFILE,
        "NetworkThrottlingIndex",
        v,
    )
}

fn read_network_throttling_flag() -> Option<bool> {
    Some(read_network_throttling() == 0xFFFF_FFFF)
}

fn apply_network_throttling_flag(on: bool) -> Result<(), String> {
    apply_network_throttling(if on { 0xFFFF_FFFF } else { 10 })
}

// --- SystemResponsiveness ---

pub fn read_system_responsiveness() -> u32 {
    sys::reg_get_u32(Hive::Hklm, MEDIA_SYSTEM_PROFILE, "SystemResponsiveness").unwrap_or(20)
}

pub fn apply_system_responsiveness(v: u32) -> Result<(), String> {
    sys::reg_set_u32(
        Hive::Hklm,
        MEDIA_SYSTEM_PROFILE,
        "SystemResponsiveness",
        v,
    )
}

fn read_system_responsiveness_flag() -> Option<bool> {
    Some(read_system_responsiveness() == 10)
}

fn apply_system_responsiveness_flag(on: bool) -> Result<(), String> {
    apply_system_responsiveness(if on { 10 } else { 20 })
}

// --- TSX (DisableTsx) ---

fn read_tsx() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hklm, TSX_KERNEL_KEY, "DisableTsx") == Some(1))
}

fn apply_tsx(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hklm, TSX_KERNEL_KEY, "DisableTsx", 1)
    } else {
        sys::reg_delete_val(Hive::Hklm, TSX_KERNEL_KEY, "DisableTsx")
    }
}

// --- LargeSystemCache ---

fn read_large_system_cache() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hklm, MEMORY_MANAGEMENT, "LargeSystemCache") == Some(1))
}

fn apply_large_system_cache(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hklm, MEMORY_MANAGEMENT, "LargeSystemCache", 1)
    } else {
        sys::reg_delete_val(Hive::Hklm, MEMORY_MANAGEMENT, "LargeSystemCache")
    }
}

// --- Power Throttling ---

fn read_power_throttling() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hklm, POWER_THROTTLING_KEY, "PowerThrottlingOff") != Some(1))
}

fn apply_power_throttling(on: bool) -> Result<(), String> {
    if on {
        sys::reg_delete_val(Hive::Hklm, POWER_THROTTLING_KEY, "PowerThrottlingOff")
    } else {
        sys::reg_set_u32(Hive::Hklm, POWER_THROTTLING_KEY, "PowerThrottlingOff", 1)
    }
}

// --- MouseDataQueueSize / KeyboardDataQueueSize ---

pub fn read_mouse_queue_size() -> u32 {
    sys::reg_get_u32(Hive::Hklm, MOUCLASS_PARAMS, "MouseDataQueueSize").unwrap_or(0)
}

pub fn apply_mouse_queue_size(v: u32) -> Result<(), String> {
    if v == 0 {
        sys::reg_delete_val(Hive::Hklm, MOUCLASS_PARAMS, "MouseDataQueueSize")
    } else {
        sys::reg_set_u32(Hive::Hklm, MOUCLASS_PARAMS, "MouseDataQueueSize", v)
    }
}

fn read_mouse_queue_flag() -> Option<bool> {
    Some(read_mouse_queue_size() == 100)
}

fn apply_mouse_queue_flag(on: bool) -> Result<(), String> {
    apply_mouse_queue_size(if on { 100 } else { 0 })
}

pub fn read_keyboard_queue_size() -> u32 {
    sys::reg_get_u32(Hive::Hklm, KBDCLASS_PARAMS, "KeyboardDataQueueSize").unwrap_or(0)
}

pub fn apply_keyboard_queue_size(v: u32) -> Result<(), String> {
    if v == 0 {
        sys::reg_delete_val(Hive::Hklm, KBDCLASS_PARAMS, "KeyboardDataQueueSize")
    } else {
        sys::reg_set_u32(Hive::Hklm, KBDCLASS_PARAMS, "KeyboardDataQueueSize", v)
    }
}

fn read_keyboard_queue_flag() -> Option<bool> {
    Some(read_keyboard_queue_size() == 100)
}

fn apply_keyboard_queue_flag(on: bool) -> Result<(), String> {
    apply_keyboard_queue_size(if on { 100 } else { 0 })
}

// --- Windows Platform Binary Table (DisableWpbtExecution) ---

fn read_wpbt() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hklm, SESSION_MANAGER_KEY, "DisableWpbtExecution") != Some(1))
}

fn apply_wpbt(on: bool) -> Result<(), String> {
    if on {
        sys::reg_delete_val(Hive::Hklm, SESSION_MANAGER_KEY, "DisableWpbtExecution")
    } else {
        sys::reg_set_u32(Hive::Hklm, SESSION_MANAGER_KEY, "DisableWpbtExecution", 1)
    }
}

// ============================================================
//  Кнопка «УСКОРИТЬ СИСТЕМУ»: только безопасные твики
// ============================================================

/// Целевое состояние твика при ускорении.
#[derive(Clone, Copy)]
pub enum BoostTarget {
    /// Тумблер: `true` — применить (для positive = false это отключение функции,
    /// для positive = true — включение полезной функции).
    Toggle(bool),
    /// Выпадающий список: записать указанное значение.
    Choice(u32),
}

pub struct BoostTweak {
    pub title: &'static str,
    pub target: BoostTarget,
}

/// Белый список для BOOST: отключаем только бесполезные фоновые функции,
/// рекламу, телеметрию и диагностику. Сюда сознательно НЕ входят:
/// обновления Windows и драйверов, Defender/AMSI/Spectre/HDCP, индексация,
/// SysMain, HAGS, группировка служб, права приложений, геолокация, языковые
/// задачи и обслуживание HDD — то, что может сломать систему или нужные функции.
pub const BOOST_TWEAKS: &[BoostTweak] = &[
    // --- Базовое: фоновая активность и реклама ---
    BoostTweak { title: "Автообновление карт", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Автообновление приложений магазина", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Оптимизация доставки", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Работа UWP приложений в фоне", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Ускорение запуска и фоновая работа Edge", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Игровой режим", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Диагностические события", target: BoostTarget::Toggle(true) },
    // --- Кастомизация: визуальный шум и навязчивые функции ---
    BoostTweak { title: "Уменьшить визуальные эффекты", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Прозрачность Windows", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Сжатие фона рабочего стола", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Результаты из интернета в Поиске", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "WebView2 для Поиска", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Customer Experience", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Рекомендуемые приложения в меню Пуск", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Spotlight", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Скрыть наиболее используемые приложения", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Отслеживание недавно открытых документов", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Ускорить запуск Windows", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Сбор текстовых сообщений и рукописного ввода", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Обратная связь при вводе", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Запись действий", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Лента активности", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Доступ сайтов к списку языков", target: BoostTarget::Toggle(true) },
    // --- Приватность: телеметрия, отчёты и CEIP ---
    BoostTweak { title: "Службы телеметрии", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "CEIP/SQM", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Телеметрия влияния приложения", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Телеметрия в политике сбора данных", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Телеметрия лицензии", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Отчет об ошибках Windows (WER)", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Inventory Collector", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Телеметрия Dot Net", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Телеметрия PowerShell", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Телеметрия веб-камеры", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Задача оценки совместимости Microsoft Compatibility Appraiser", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Обновление данных CEIP", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Напоминание о приложениях для улучшения производительности", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Задачи CEIP", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Обратная связь Windows и диагностика", target: BoostTarget::Toggle(true) },
    // --- Задачи планировщика: только явно лишние ---
    BoostTweak { title: "Задачи Windows Insider (Flighting)", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Карты и локация", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Мобильная сеть", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Авто-проверка производительности", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Microsoft Store", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Задачи для анализа", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Задачи для диагностики", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Удалённое управление", target: BoostTarget::Toggle(true) },
    BoostTweak { title: "Обновление политики", target: BoostTarget::Toggle(true) },
    // --- Разное: безопасные настройки производительности ---
    BoostTweak { title: "NetworkThrottlingIndex", target: BoostTarget::Choice(0xFFFF_FFFF) },
    BoostTweak { title: "SystemResponsiveness", target: BoostTarget::Choice(10) },
    BoostTweak { title: "LargeSystemCache", target: BoostTarget::Toggle(false) },
    BoostTweak { title: "Power Throttling", target: BoostTarget::Toggle(true) },
];

#[derive(Clone, Debug, Default)]
pub struct BoostReport {
    pub applied: usize,
    pub skipped: usize,
    pub failed: usize,
    pub needs_reboot: bool,
    pub errors: Vec<String>,
}

/// Применяет безопасные твики из `BOOST_TWEAKS`. Уже применённые пропускает.
/// Блокирующая функция — вызывать из фонового потока.
pub fn apply_boost_tweaks() -> BoostReport {
    let mut report = BoostReport::default();
    for spec in BOOST_TWEAKS {
        let Some(t) = TWEAKS.iter().find(|t| t.title == spec.title) else {
            report.failed += 1;
            report.errors.push(format!("{}: твик не найден", spec.title));
            continue;
        };
        let result: Result<bool, String> = match (spec.target, t.kind) {
            (BoostTarget::Toggle(target), TweakKind::Toggle) => {
                let Some(current) = (t.read)() else {
                    report.skipped += 1;
                    continue;
                };
                if current == target {
                    report.skipped += 1;
                    continue;
                }
                (t.apply)(target).map(|()| true)
            }
            (BoostTarget::Choice(target), TweakKind::Choice { read, apply, .. }) => {
                if read() == target {
                    report.skipped += 1;
                    continue;
                }
                apply(target).map(|()| true)
            }
            _ => Err("неверный тип цели для твика".to_string()),
        };
        match result {
            Ok(true) => {
                report.applied += 1;
                if t.needs_reboot {
                    report.needs_reboot = true;
                }
            }
            Ok(false) => report.skipped += 1,
            Err(e) => {
                report.failed += 1;
                report.errors.push(format!("{}: {}", t.title, e));
            }
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Твики категории в том же порядке, в каком их показывает UI (по раскладке).
    fn ordered_in_cat(cat: &str) -> Vec<&'static Tweak> {
        let order = crate::tweak_layout_order();
        let mut list: Vec<&'static Tweak> = TWEAKS.iter().filter(|t| t.in_cat(cat)).collect();
        list.sort_by_key(|t| {
            order
                .get(t.title)
                .copied()
                .unwrap_or((usize::MAX, usize::MAX))
        });
        list
    }

    /// Категория «Базовое»: 18 твиков по группам (обновления, службы, игры,
    /// планировщик, диск, диагностика), у каждого заполнены тексты и иконка.
    #[test]
    fn basic_category_matches_reference() {
        let basic = ordered_in_cat("Базовое");
        let titles: Vec<&str> = basic.iter().map(|t| t.title).collect();
        assert_eq!(
            titles,
            vec![
                "Автообновление драйверов при запуске системы",
                "Приостановить Обновления Windows",
                "Оптимизация доставки",
                "Отключить зарезервированное хранилище",
                "Работа UWP приложений в фоне",
                "Автообновление приложений магазина",
                "Автообновление карт",
                "Индексация",
                "SysMain (Prefetch, Superfetch...)",
                "Ускорение запуска и фоновая работа Edge",
                "Игровой режим",
                "HAGS",
                "Win32PrioritySeparation",
                "Группировка служб (svchosts.exe)",
                "Обновление последнего доступа NTFS",
                "Конвенция имен файлов 8.3",
                "Драйвера диагностики",
                "Диагностические события",
            ]
        );
        // В «Базовом» два выпадающих списка: Win32PrioritySeparation (Hex 02 / Hex 1A).
        let choices: Vec<&str> = basic
            .iter()
            .filter(|t| matches!(t.kind, TweakKind::Choice { .. }))
            .map(|t| t.title)
            .collect();
        assert_eq!(choices, vec!["Win32PrioritySeparation"]);
        for t in &basic {
            assert!(!t.desc.is_empty(), "{}: пустое описание", t.title);
            assert!(!t.detail.is_empty(), "{}: пустое подробное описание", t.title);
            assert!(!t.icon.is_empty(), "{}: нет иконки", t.title);
        }
        // Остальные категории не затронуты.
        assert!(TWEAKS.iter().any(|t| t.in_cat("Приватность")));
    }

    /// Категория «Кастомизация»: 35 твиков по группам (оформление, Проводник,
    /// панель задач, Пуск, подсказки, контекстное меню, запуск, ввод).
    #[test]
    fn customization_category_matches_reference() {
        let custom = ordered_in_cat("Кастомизация");
        let titles: Vec<&str> = custom.iter().map(|t| t.title).collect();
        assert_eq!(
            titles,
            vec![
                "Уменьшить визуальные эффекты",
                "Прозрачность Windows",
                "Сжатие фона рабочего стола",
                "Тонкий скроллбар",
                "Ускорить мерцание курсора",
                "Показывать расширения файлов",
                "Открывать «Этот компьютер» по Win+E",
                "Показывать скрытые системные файлы",
                "Ярлыки без стрелок",
                "Названия ярлыков без приставки «Ярлык для»",
                "Ускорить появление превью на панели задач",
                "Отключить центр уведомлений",
                "Результаты из интернета в Поиске",
                "WebView2 для Поиска",
                "Рекомендуемые приложения в меню Пуск",
                "Скрыть наиболее используемые приложения",
                "Customer Experience",
                "Spotlight",
                "Отключить предложение завершить настройку",
                "Dual Boot в контекстном меню",
                "Очистка кэша ОЗУ в контекстном меню",
                "Очистка мусора в контекстном меню",
                "Схема питания в контекстном меню",
                "Задержка появления контекстного меню",
                "Классическое контекстное меню Windows 11",
                "Открыть командную строку в папке",
                "Получить SHA-256 в контекстном меню",
                "Копировать изображение в буфер обмена",
                "Открывать .nfo в Блокноте",
                "Стать владельцем и получить полный доступ",
                "Ускорить запуск Windows",
                "Экран блокировки",
                "Залипание клавиш",
                "Переключение раскладки по Ctrl+Shift",
                "Включать NumLock при загрузке",
            ]
        );
        for t in &custom {
            assert!(!t.desc.is_empty(), "{}: пустое описание", t.title);
            assert!(!t.detail.is_empty(), "{}: пустое подробное описание", t.title);
            assert!(!t.icon.is_empty(), "{}: нет иконки", t.title);
        }
        // Единственный твик с выпадающим списком — задержка контекстного меню.
        let choices = custom
            .iter()
            .filter(|t| matches!(t.kind, TweakKind::Choice { .. }))
            .count();
        assert_eq!(choices, 1);
    }

    fn toggle_and_revert(t: &Tweak) {
        if let TweakKind::Choice {
            read, apply, options, ..
        } = t.kind
        {
            let initial = read();
            let probe = options
                .iter()
                .map(|o| o.value)
                .find(|v| *v != initial)
                .unwrap_or_else(|| panic!("{}: нет альтернативного значения", t.title));
            apply(probe).unwrap_or_else(|e| panic!("{}: ошибка установки: {}", t.title, e));
            assert_eq!(read(), probe, "{}: значение после установки", t.title);
            apply(initial).unwrap_or_else(|e| panic!("{}: ошибка отката: {}", t.title, e));
            assert_eq!(read(), initial, "{}: значение после отката", t.title);
            return;
        }
        let Some(initial) = read_state(t) else {
            return; // твик недоступен на этой сборке Windows
        };
        let flipped = !initial;

        apply_tweak(t, flipped)
            .unwrap_or_else(|e| panic!("{}: ошибка включения: {}", t.title, e));
        assert_eq!(
            read_state(t),
            Some(flipped),
            "{}: состояние после переключения",
            t.title
        );

        apply_tweak(t, initial)
            .unwrap_or_else(|e| panic!("{}: ошибка отката: {}", t.title, e));
        assert_eq!(
            read_state(t),
            Some(initial),
            "{}: состояние после отката",
            t.title
        );
    }

    /// Каждый твик категории «Базовое» реально переключается и откатывается:
    /// применяем противоположное состояние → чтение подтверждает → возвращаем исходное.
    /// Нужны права администратора (как и самому приложению) и настоящая Windows.
    #[test]
    fn basic_tweaks_toggle_and_revert() {
        for t in TWEAKS.iter().filter(|t| t.in_cat("Базовое")) {
            toggle_and_revert(t);
        }
    }

    /// То же для всех твиков категории «Кастомизация», включая пункты контекстного
    /// меню (они создаются в HKCU и затем удаляются) и выпадающий список задержки.
    #[test]
    fn customization_tweaks_toggle_and_revert() {
        for t in TWEAKS.iter().filter(|t| t.in_cat("Кастомизация")) {
            toggle_and_revert(t);
        }
    }

    /// Список загрузочных записей BCD читается (нужен для «Dual Boot в контекстном меню»).
    #[test]
    fn bcd_entries_are_readable() {
        let entries = sys::bcd_entries();
        assert!(!entries.is_empty(), "BCD не вернул ни одной загрузочной записи");
        for (id, desc) in &entries {
            assert!(id.starts_with('{') && id.ends_with('}'), "странный id: {}", id);
            assert!(!desc.is_empty(), "пустое описание записи");
        }
    }

    /// Категория «Приватность»: 50 твиков по группам (телеметрия, Dev-инструменты,
    /// планировщик, реклама/поиск, системная приватность, разрешения приложений).
    #[test]
    fn privacy_category_matches_reference() {
        let privacy = ordered_in_cat("Приватность");
        let titles: Vec<&str> = privacy.iter().map(|t| t.title).collect();
        assert_eq!(
            titles,
            vec![
                "Службы телеметрии",
                "Отключить телеметрию NVIDIA",
                "CEIP/SQM",
                "Телеметрия влияния приложения",
                "Телеметрия в политике сбора данных",
                "Телеметрия лицензии",
                "Отчет об ошибках Windows (WER)",
                "Inventory Collector",
                "Отключить службу сбора журнала событий (Wecsvc)",
                "Телеметрия Dot Net",
                "Телеметрия PowerShell",
                "Телеметрия веб-камеры",
                "Задача оценки совместимости Microsoft Compatibility Appraiser",
                "Обновление данных CEIP",
                "Напоминание о приложениях для улучшения производительности",
                "Задачи CEIP",
                "Обратная связь Windows и диагностика",
                "Отключить телеметрию Microsoft Office",
                "Отключить фоновое обновление синтеза речи",
                "Отключить рекламный идентификатор и рекламу",
                "Отключить эксперименты Microsoft",
                "Отключить Cortana",
                "Доступ сайтов к списку языков",
                "Поставщик местоположения Windows",
                "Синхронизация в облаке",
                "Отказ от согласия на конфиденциальность Windows",
                "Отслеживание недавно открытых документов",
                "Запись действий",
                "Лента активности",
                "Сбор текстовых сообщений и рукописного ввода",
                "Обратная связь при вводе",
                "Доступ приложений к местоположению",
                "Доступ приложений к информации об учетной записи",
                "Доступ приложений к данным о движении",
                "Доступ приложений к телефону",
                "Доступ приложений к доверенным устройствам",
                "Доступ приложений к синхронизации с устройствами",
                "Доступ приложений к диагностической информации о других приложениях",
                "Доступ приложений к контактам",
                "Доступ приложений к календарю",
                "Доступ приложений к журналу вызовов",
                "Доступ приложений к электронной почте",
                "Доступ приложений к задачам",
                "Доступ приложений к сообщениям",
                "Доступ приложений к радио",
                "Доступ приложений к устройствам Bluetooth",
                "Доступ приложений к папке \"Документы\"",
                "Доступ приложений к папке \"Изображения\"",
                "Доступ приложений к папке \"Видео\"",
                "Доступ приложений к другой файловой системе",
            ]
        );
        for t in &privacy {
            assert!(!t.desc.is_empty(), "{}: пустое описание", t.title);
            assert!(!t.detail.is_empty(), "{}: пустое подробное описание", t.title);
            assert!(!t.icon.is_empty(), "{}: нет иконки", t.title);
        }
        // Всего твиков: 104 базовых категорий + 31 перенесённый из Win 10 Tweaker
        // (диагностика памяти вошла в существующую «Задачи для диагностики»).
        assert_eq!(TWEAKS.len(), 135);
        // «Отказ от согласия» — единственный твик категории с положительным статусом.
        let positive: Vec<&str> = privacy
            .iter()
            .filter(|t| t.positive)
            .map(|t| t.title)
            .collect();
        assert_eq!(
            positive,
            vec!["Отказ от согласия на конфиденциальность Windows"]
        );
    }

    /// Все твики «Приватности» реально переключаются и откатываются
    /// (значения реестра, задачи планировщика и службы).
    #[test]
    fn privacy_tweaks_toggle_and_revert() {
        for t in TWEAKS.iter().filter(|t| t.in_cat("Приватность")) {
            toggle_and_revert(t);
        }
    }

    /// Шесть категорий твиков: «Базовое», «Кастомизация», «Приватность»,
    /// «Безопасность», «Разное» и «Задачи»; каждый твик относится ровно к одной.
    #[test]
    fn only_three_categories_are_used() {
        let mut cats: Vec<&str> = TWEAKS.iter().flat_map(|t| t.cats.iter().copied()).collect();
        cats.sort_unstable();
        cats.dedup();
        assert_eq!(
            cats,
            vec![
                "Базовое",
                "Безопасность",
                "Задачи",
                "Кастомизация",
                "Приватность",
                "Разное"
            ]
        );
        for t in TWEAKS {
            assert_eq!(
                t.cats.len(),
                1,
                "{}: твик должен относиться только к одной категории",
                t.title
            );
        }
    }

    /// Категория «Безопасность»: 8 твиков по группам (базовая защита, UAC,
    /// Defender/SmartScreen, шифрование и CPU-митигации, сеть/DRM).
    #[test]
    fn security_category_matches_reference() {
        let security = ordered_in_cat("Безопасность");
        let titles: Vec<&str> = security.iter().map(|t| t.title).collect();
        assert_eq!(
            titles,
            vec![
                "AMSI",
                "Запретить автозапуск съёмных носителей",
                "Отключить UAC (Контроль учётных записей)",
                "Отключить SmartScreen",
                "Отключение дефендера Windows",
                "Автошифрование",
                "Spectre v2",
                "HDCP",
            ]
        );
        for t in &security {
            assert!(!t.desc.is_empty(), "{}: пустое описание", t.title);
            assert!(!t.detail.is_empty(), "{}: пустое подробное описание", t.title);
            assert!(!t.icon.is_empty(), "{}: нет иконки", t.title);
        }
        let positive: Vec<&str> = security
            .iter()
            .filter(|t| t.positive)
            .map(|t| t.title)
            .collect();
        assert_eq!(
            positive,
            vec!["Запретить автозапуск съёмных носителей", "Spectre v2"]
        );
    }

    /// Все твики «Безопасности» реально переключаются и откатываются.
    #[test]
    fn security_tweaks_toggle_and_revert() {
        for t in TWEAKS.iter().filter(|t| t.in_cat("Безопасность")) {
            toggle_and_revert(t);
        }
    }

    /// Твики, требующие перезагрузки ПК для полного применения (для блока перезагрузки).
    #[test]
    fn reboot_tweaks_are_marked() {
        let titles: Vec<&str> = TWEAKS
            .iter()
            .filter(|t| t.needs_reboot)
            .map(|t| t.title)
            .collect();
        assert_eq!(
            titles,
            vec![
                "Автообновление карт",
                "Работа UWP приложений в фоне",
                "Индексация",
                "SysMain (Prefetch, Superfetch...)",
                "Драйвера диагностики",
                "HAGS",
                "Группировка служб (svchosts.exe)",
                "Обновление последнего доступа NTFS",
                "Службы телеметрии",
                "Отчет об ошибках Windows (WER)",
                "Spectre v2",
                "HDCP",
                "Отключение дефендера Windows",
                "Отключить UAC (Контроль учётных записей)",
            ]
        );
    }

    /// Список служб для группировки: без дублей, без служб Xbox и пользовательских
    /// экземпляров; все перечисленные службы есть в системе и запускаются через svchost.exe.
    #[test]
    fn service_grouping_list_is_safe() {
        let mut seen = std::collections::HashSet::new();
        for name in SVCHOST_GROUP_SERVICES {
            assert!(!name.is_empty());
            assert!(seen.insert(*name), "дубль службы {}", name);
            let lower = name.to_lowercase();
            assert!(
                !lower.contains("xbox") && !lower.starts_with("xbl"),
                "служба Xbox не должна группироваться: {}",
                name
            );
            assert!(
                !lower.contains('_'),
                "пользовательские экземпляры служб не трогаем: {}",
                name
            );
        }
        assert!(SVCHOST_GROUP_SERVICES.len() >= 50);
        // На этой Windows все перечисленные службы существуют и хостятся в svchost.exe.
        assert_eq!(
            service_group_targets().len(),
            SVCHOST_GROUP_SERVICES.len(),
            "часть служб из списка отсутствует или не использует svchost.exe"
        );
    }

    /// Регрессия: пути значений соответствуют референсу BoosterX
    /// (LimitEnhancedDiagnosticDataWindowsAnalytics — в CurrentVersion\Policies\DataCollection).
    #[test]
    fn reference_registry_paths_regression() {
        let before = read_data_collection();
        apply_data_collection(true).unwrap();
        assert_eq!(
            sys::reg_get_u32(
                Hive::Hklm,
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\DataCollection",
                "LimitEnhancedDiagnosticDataWindowsAnalytics"
            ),
            Some(0)
        );
        assert_eq!(
            sys::reg_get_u32(
                Hive::Hklm,
                "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection",
                "AllowTelemetry"
            ),
            Some(0)
        );
        assert_eq!(read_data_collection(), Some(true));
        if before != Some(true) {
            apply_data_collection(false).unwrap();
        }
        // WER: безымянное значение Consent пишется, но не мешает проверке состояния.
        apply_wer(true).unwrap();
        assert_eq!(
            sys::reg_get_str(
                Hive::Hklm,
                "SOFTWARE\\Policies\\Microsoft\\Windows\\Windows Error Reporting\\Consent",
                ""
            )
            .as_deref(),
            Some("0")
        );
        assert_eq!(read_wer(), Some(true));
    }

    /// Состояние твиков читается заново после «перезапуска» (сброса кэша задач):
    /// применённое состояние сохраняется, откат тоже.
    #[test]
    fn state_survives_restart() {
        let titles = [
            "Прозрачность Windows",
            "Телеметрия лицензии",
            "Задачи CEIP",
            "Службы телеметрии",
            "Телеметрия Dot Net",
        ];
        for title in titles {
            let t = TWEAKS
                .iter()
                .find(|t| t.title == title)
                .unwrap_or_else(|| panic!("нет твика {}", title));
            let Some(initial) = read_state(t) else {
                continue;
            };
            let flipped = !initial;
            apply_tweak(t, flipped).unwrap();
            // Имитация перезапуска приложения: свежее чтение без кэша задач.
            sys::invalidate_task_cache();
            assert_eq!(read_state(t), Some(flipped), "{}: после применения", title);
            apply_tweak(t, initial).unwrap();
            sys::invalidate_task_cache();
            assert_eq!(read_state(t), Some(initial), "{}: после отката", title);
        }
    }

    /// Белый список BOOST: все твики существуют, типы целей совпадают, нет
    /// предупреждающих и опасных твиков (безопасность, обновления, службы и т.п.).
    #[test]
    fn boost_set_is_safe() {
        assert_eq!(BOOST_TWEAKS.len(), 51);
        let mut seen = std::collections::HashSet::new();
        for spec in BOOST_TWEAKS {
            let t = TWEAKS
                .iter()
                .find(|t| t.title == spec.title)
                .unwrap_or_else(|| panic!("твик из BOOST не найден: {}", spec.title));
            assert!(seen.insert(spec.title), "дубль в BOOST: {}", spec.title);
            assert!(!t.warn, "предупреждающий твик в BOOST: {}", spec.title);
            assert!(!t.in_cat("Безопасность"), "твик безопасности в BOOST: {}", spec.title);
            match (spec.target, t.kind) {
                (BoostTarget::Toggle(_), TweakKind::Toggle) => {}
                (BoostTarget::Choice(_), TweakKind::Choice { .. }) => {}
                _ => panic!("{}: тип цели не совпадает с типом твика", spec.title),
            }
        }
        let forbidden = [
            "Приостановить Обновления Windows",
            "Автообновление драйверов при запуске системы",
            "Индексация",
            "SysMain (Prefetch, Superfetch...)",
            "HAGS",
            "Группировка служб (svchosts.exe)",
            "Отключение дефендера Windows",
            "AMSI",
            "Автошифрование",
            "Spectre v2",
            "HDCP",
            "Поставщик местоположения Windows",
            "Синхронизация в облаке",
            "Установка и удаление языков",
            "Задачи, связанные с HDD",
            "Windows Platform Binary Table",
            "TSX",
        ];
        for title in forbidden {
            assert!(!seen.contains(title), "опасный/неподходящий твик в BOOST: {}", title);
        }
    }

    /// Живая проверка BOOST: применяет все безопасные твики, проверяет целевые
    /// состояния и возвращает исходные значения. Запуск вручную:
    /// `cargo test --release live_boost_roundtrip -- --ignored --nocapture`
    #[test]
    #[ignore = "применяет безопасные твики BOOST и возвращает исходное состояние; запускать вручную"]
    fn live_boost_roundtrip() {
        #[derive(Clone, Copy)]
        enum Init {
            Toggle(Option<bool>),
            Choice(u32),
        }
        let mut initial: Vec<(&'static str, Init)> = Vec::new();
        for spec in BOOST_TWEAKS {
            let t = TWEAKS
                .iter()
                .find(|t| t.title == spec.title)
                .expect("твик BOOST");
            match (spec.target, t.kind) {
                (BoostTarget::Toggle(_), TweakKind::Toggle) => {
                    initial.push((t.title, Init::Toggle((t.read)())));
                }
                (BoostTarget::Choice(_), TweakKind::Choice { read, .. }) => {
                    initial.push((t.title, Init::Choice(read())));
                }
                _ => panic!("{}: неверный тип", t.title),
            }
        }

        let report = apply_boost_tweaks();
        println!(
            "BOOST: применено {}, пропущено {}, ошибок {}",
            report.applied, report.skipped, report.failed
        );
        for e in &report.errors {
            println!("  ошибка: {}", e);
        }
        assert_eq!(report.failed, 0, "ошибки применения: {:?}", report.errors);

        for spec in BOOST_TWEAKS {
            let t = TWEAKS
                .iter()
                .find(|t| t.title == spec.title)
                .expect("твик BOOST");
            match (spec.target, t.kind) {
                (BoostTarget::Toggle(target), TweakKind::Toggle) => {
                    assert_eq!(
                        (t.read)(),
                        Some(target),
                        "{}: цель BOOST не достигнута",
                        t.title
                    );
                }
                (BoostTarget::Choice(target), TweakKind::Choice { read, .. }) => {
                    assert_eq!(read(), target, "{}: цель BOOST не достигнута", t.title);
                }
                _ => {}
            }
        }

        // Возвращаем исходные значения всех твиков.
        let mut restore_errors: Vec<String> = Vec::new();
        for (title, init) in &initial {
            let t = TWEAKS
                .iter()
                .find(|t| t.title == *title)
                .expect("твик BOOST");
            let res = match (init, t.kind) {
                (Init::Toggle(Some(v)), TweakKind::Toggle) => {
                    if (t.read)() != Some(*v) {
                        (t.apply)(*v)
                    } else {
                        Ok(())
                    }
                }
                (Init::Toggle(None), TweakKind::Toggle) => Ok(()),
                (Init::Choice(v), TweakKind::Choice { apply, .. }) => apply(*v),
                _ => Ok(()),
            };
            if let Err(e) = res {
                restore_errors.push(format!("{}: {}", title, e));
            }
        }
        assert!(
            restore_errors.is_empty(),
            "ошибки восстановления: {:?}",
            restore_errors
        );
        for (title, init) in &initial {
            let t = TWEAKS
                .iter()
                .find(|t| t.title == *title)
                .expect("твик BOOST");
            match (init, t.kind) {
                (Init::Toggle(v), TweakKind::Toggle) => {
                    assert_eq!((t.read)(), *v, "{}: состояние не восстановлено", title);
                }
                (Init::Choice(v), TweakKind::Choice { read, .. }) => {
                    assert_eq!(read(), *v, "{}: значение не восстановлено", title);
                }
                _ => {}
            }
        }
        println!("BOOST: исходные значения всех {} твиков восстановлены", initial.len());
    }

    /// Категория «Разное»: 11 твиков по группам (сеть/мультимедиа, процессор/память,
    /// питание/ввод, загрузка/безопасность), у всех заполнены тексты и иконки.
    #[test]
    fn misc_category_matches_reference() {
        let misc = ordered_in_cat("Разное");
        let titles: Vec<&str> = misc.iter().map(|t| t.title).collect();
        assert_eq!(
            titles,
            vec![
                "NetworkThrottlingIndex",
                "SystemResponsiveness",
                "TSX",
                "LargeSystemCache",
                "Power Throttling",
                "Отключить файл гибернации",
                "Акселерация мыши",
                "MouseDataQueueSize",
                "KeyboardDataQueueSize",
                "Windows Platform Binary Table",
                "Классическое меню загрузки по F8",
            ]
        );
        for t in &misc {
            assert!(!t.desc.is_empty(), "{}: пустое описание", t.title);
            assert!(!t.detail.is_empty(), "{}: пустое подробное описание", t.title);
            assert!(!t.icon.is_empty(), "{}: нет иконки", t.title);
            assert!(!t.needs_reboot, "{}: перезагрузка не должна требоваться", t.title);
        }
    }

    /// Все твики «Разного» реально переключаются и откатываются.
    #[test]
    fn misc_tweaks_toggle_and_revert() {
        for t in TWEAKS.iter().filter(|t| t.in_cat("Разное")) {
            toggle_and_revert(t);
        }
    }

    /// Категория «Задачи»: 13 твиков по порядку, у всех заполнены тексты и иконки.
    #[test]
    fn tasks_category_matches_reference() {
        let tasks = ordered_in_cat("Задачи");
        let titles: Vec<&str> = tasks.iter().map(|t| t.title).collect();
        assert_eq!(
            titles,
            vec![
                "Задачи Windows Insider (Flighting)",
                "Карты и локация",
                "Мобильная сеть",
                "Авто-определение прокси",
                "Авто-проверка производительности",
                "Задачи для анализа",
                "Задачи для диагностики",
                "Установка и удаление языков",
                "Microsoft Store",
                "Задачи, связанные с HDD",
                "Синхронизация Microsoft",
                "Удалённое управление",
                "Обновление политики",
            ]
        );
        for t in &tasks {
            assert!(!t.desc.is_empty(), "{}: пустое описание", t.title);
            assert!(!t.detail.is_empty(), "{}: пустое подробное описание", t.title);
            assert!(!t.icon.is_empty(), "{}: нет иконки", t.title);
            assert!(!t.positive, "{}: задачи должны иметь positive = false", t.title);
            assert!(!t.needs_reboot, "{}: задачам не нужна перезагрузка", t.title);
        }
    }

    /// Живая проверка категории «Задачи»: для каждого набора реально включает,
    /// затем отключает все его задачи и возвращает исходное состояние каждой задачи.
    /// Меняет планировщик, поэтому запускается только вручную:
    /// `cargo test --release live_tasks_category_roundtrip -- --ignored --nocapture`
    #[test]
    #[ignore = "меняет задачи планировщика и возвращает их обратно; запускать вручную"]
    fn live_tasks_category_roundtrip() {
        let tasks: Vec<&Tweak> = TWEAKS.iter().filter(|t| t.in_cat("Задачи")).collect();
        assert_eq!(tasks.len(), 13);
        let mut total_found = 0usize;
        let mut total_paths = 0usize;
        for t in tasks {
            let paths: &[&str] = match t.title {
                "Задачи Windows Insider (Flighting)" => TASKS_FLIGHTING,
                "Карты и локация" => TASKS_MAPS,
                "Мобильная сеть" => TASKS_MOBILE,
                "Авто-определение прокси" => TASKS_PROXY,
                "Авто-проверка производительности" => TASKS_WINSAT,
                "Установка и удаление языков" => TASKS_LANGUAGES,
                "Синхронизация Microsoft" => TASKS_SETTINGSYNC,
                "Microsoft Store" => TASKS_STORE,
                "Задачи для анализа" => TASKS_ANALYSIS,
                "Задачи для диагностики" => TASKS_DIAGNOSTICS,
                "Удалённое управление" => TASKS_REMOTE_ASSISTANCE,
                "Обновление политики" => TASKS_POLICY,
                "Задачи, связанные с HDD" => TASKS_HDD,
                other => panic!("неизвестный набор задач: {}", other),
            };
            let initial_state = read_state(t);
            let initial: Vec<(&str, Option<bool>)> = paths
                .iter()
                .map(|p| (*p, sys::task_disabled(p)))
                .collect();
            let existing: Vec<(&str, bool)> = initial
                .iter()
                .filter_map(|(p, s)| s.map(|d| (*p, d)))
                .collect();
            total_paths += paths.len();
            total_found += existing.len();
            assert!(
                !existing.is_empty(),
                "{}: ни одна задача не найдена в системе",
                t.title
            );
            println!(
                "{}: найдено {} из {} задач",
                t.title,
                existing.len(),
                paths.len()
            );
            for (p, _) in &initial {
                if sys::task_disabled(p).is_none() {
                    println!("  отсутствует: {}", p);
                }
            }

            // Включаем все существующие задачи набора.
            apply_tweak(t, false).unwrap();
            sys::invalidate_task_cache();
            assert_eq!(read_state(t), Some(false), "{}: не включились задачи", t.title);

            // Отключаем все существующие задачи набора.
            apply_tweak(t, true).unwrap();
            sys::invalidate_task_cache();
            assert_eq!(read_state(t), Some(true), "{}: не отключились задачи", t.title);

            // Возвращаем исходное состояние каждой существующей задачи.
            // Защищённую задачу Windows может не дать включить — тогда она
            // остаётся в исходном отключённом состоянии, и это нормально.
            for (p, was_disabled) in &existing {
                if sys::set_task_enabled(p, !*was_disabled).is_err() {
                    sys::invalidate_task_cache();
                    assert_eq!(
                        sys::task_disabled(p),
                        Some(*was_disabled),
                        "{}: задача {} не восстановлена",
                        t.title,
                        p
                    );
                }
            }
            sys::invalidate_task_cache();
            for (p, was_disabled) in &existing {
                assert_eq!(
                    sys::task_disabled(p),
                    Some(*was_disabled),
                    "{}: задача {} не восстановлена",
                    t.title,
                    p
                );
            }
            assert_eq!(
                read_state(t),
                initial_state,
                "{}: состояние набора не восстановлено",
                t.title
            );
        }
        println!(
            "Итого: найдено {} из {} задач в {} наборах",
            total_found,
            total_paths,
            TWEAKS.iter().filter(|t| t.in_cat("Задачи")).count()
        );
    }

    /// Все 31 твик, перенесённые из Win 10 Tweaker.
    const W10T_TITLES: &[&str] = &[
        "Отключить рекламный идентификатор и рекламу",
        "Отключить телеметрию NVIDIA",
        "Отключить эксперименты Microsoft",
        "Отключить фоновое обновление синтеза речи",
        "Отключить телеметрию Microsoft Office",
        "Отключить службу сбора журнала событий (Wecsvc)",
        "Стать владельцем и получить полный доступ",
        "Открыть командную строку в папке",
        "Получить SHA-256 в контекстном меню",
        "Копировать изображение в буфер обмена",
        "Открывать .nfo в Блокноте",
        "Показывать расширения файлов",
        "Открывать «Этот компьютер» по Win+E",
        "Показывать скрытые системные файлы",
        "Ярлыки без стрелок",
        "Названия ярлыков без приставки «Ярлык для»",
        "Классическое контекстное меню Windows 11",
        "Ускорить появление превью на панели задач",
        "Ускорить мерцание курсора",
        "Тонкий скроллбар",
        "Отключить UAC (Контроль учётных записей)",
        "Отключить SmartScreen",
        "Отключить Cortana",
        "Запретить автозапуск съёмных носителей",
        "Переключение раскладки по Ctrl+Shift",
        "Отключить зарезервированное хранилище",
        "Отключить файл гибернации",
        "Включать NumLock при загрузке",
        "Отключить центр уведомлений",
        "Отключить предложение завершить настройку",
        "Классическое меню загрузки по F8",
    ];

    /// Твики из Win 10 Tweaker разложены по тематическим категориям,
    /// а не лежат в отдельных «окнах»-дублях.
    #[test]
    fn w10t_tweaks_are_sorted_into_categories() {
        let expected: [(&str, &[&str]); 5] = [
            (
                "Приватность",
                &[
                    "Отключить рекламный идентификатор и рекламу",
                    "Отключить телеметрию NVIDIA",
                    "Отключить эксперименты Microsoft",
                    "Отключить фоновое обновление синтеза речи",
                    "Отключить телеметрию Microsoft Office",
                    "Отключить службу сбора журнала событий (Wecsvc)",
                    "Отключить Cortana",
                ],
            ),
            (
                "Кастомизация",
                &[
                    "Показывать расширения файлов",
                    "Открывать «Этот компьютер» по Win+E",
                    "Показывать скрытые системные файлы",
                    "Ярлыки без стрелок",
                    "Названия ярлыков без приставки «Ярлык для»",
                    "Классическое контекстное меню Windows 11",
                    "Ускорить появление превью на панели задач",
                    "Ускорить мерцание курсора",
                    "Тонкий скроллбар",
                    "Стать владельцем и получить полный доступ",
                    "Открыть командную строку в папке",
                    "Получить SHA-256 в контекстном меню",
                    "Копировать изображение в буфер обмена",
                    "Открывать .nfo в Блокноте",
                    "Переключение раскладки по Ctrl+Shift",
                    "Включать NumLock при загрузке",
                    "Отключить центр уведомлений",
                    "Отключить предложение завершить настройку",
                ],
            ),
            (
                "Безопасность",
                &[
                    "Отключить UAC (Контроль учётных записей)",
                    "Отключить SmartScreen",
                    "Запретить автозапуск съёмных носителей",
                ],
            ),
            ("Базовое", &["Отключить зарезервированное хранилище"]),
            (
                "Разное",
                &[
                    "Отключить файл гибернации",
                    "Классическое меню загрузки по F8",
                ],
            ),
        ];
        let mut covered = 0usize;
        for (cat, titles) in expected {
            for title in titles {
                covered += 1;
                let t = TWEAKS
                    .iter()
                    .find(|t| t.title == *title)
                    .unwrap_or_else(|| panic!("нет твика {}", title));
                assert!(t.in_cat(cat), "{}: должен быть в категории {}", title, cat);
                assert!(!t.desc.is_empty(), "{}: пустое описание", title);
                assert!(!t.detail.is_empty(), "{}: пустое подробное описание", title);
                assert!(!t.icon.is_empty(), "{}: нет иконки", title);
                assert!(matches!(t.kind, TweakKind::Toggle), "{}: ожидался Toggle", title);
            }
        }
        assert_eq!(covered, W10T_TITLES.len());
        for title in W10T_TITLES {
            let t = TWEAKS
                .iter()
                .find(|t| t.title == *title)
                .unwrap_or_else(|| panic!("нет твика {}", title));
            assert!(
                !matches!(
                    t.primary_cat(),
                    "Интерфейс" | "Контекстное меню" | "Конфиденциальность" | "Система"
                ),
                "{}: остался в старой категории {}",
                title,
                t.primary_cat()
            );
        }
        let warn: Vec<&str> = TWEAKS
            .iter()
            .filter(|t| W10T_TITLES.contains(&t.title) && t.warn)
            .map(|t| t.title)
            .collect();
        assert_eq!(
            warn,
            vec![
                "Стать владельцем и получить полный доступ",
                "Отключить UAC (Контроль учётных записей)",
                "Отключить SmartScreen",
                "Классическое меню загрузки по F8",
            ]
        );
    }

    /// Отдельная живая проверка гибернации: создаёт и удаляет hiberfil.sys,
    /// поэтому не входит в общий прогон. Запускать вручную при желании.
    #[test]
    #[ignore = "создаёт/удаляет hiberfil.sys; запускать вручную"]
    fn live_hibernation_toggle_and_revert() {
        let t = TWEAKS
            .iter()
            .find(|t| t.title == "Отключить файл гибернации")
            .expect("твик гибернации");
        toggle_and_revert(t);
    }

    /// Живая проверка перенесённых из Win 10 Tweaker твиков:
    /// переключает каждый доступный твик и возвращает исходное состояние.
    /// Гибернация пропускается, чтобы не создавать/не удалять hiberfil.sys.
    #[test]
    fn w10t_tweaks_toggle_and_revert() {
        for t in TWEAKS.iter().filter(|t| W10T_TITLES.contains(&t.title)) {
            if t.title == "Отключить файл гибернации" {
                continue;
            }
            toggle_and_revert(t);
        }
    }

    /// Живая проверка на пересечения: если включение одного твика меняет
    /// состояние другого твика — это дубликат или частичное наложение.
    /// Запускать вручную: `cargo test live_cross_tweak_overlaps -- --ignored --nocapture`
    #[test]
    #[ignore = "переключает все доступные твики и возвращает их обратно; запускать вручную"]
    fn live_cross_tweak_overlaps() {
        let tweaks: Vec<&Tweak> = TWEAKS.iter().collect();
        let mut overlaps: Vec<String> = Vec::new();
        let mut checked = 0usize;
        for a in &tweaks {
            if !matches!(a.kind, TweakKind::Toggle) {
                continue;
            }
            if a.title == "Отключить файл гибернации" {
                continue;
            }
            let Some(initial) = read_state(a) else {
                continue;
            };
            let target = !initial;
            let before: Vec<Option<bool>> = tweaks.iter().map(|t| read_state(t)).collect();
            if apply_tweak(a, target).is_err() {
                continue;
            }
            checked += 1;
            for (i, b) in tweaks.iter().enumerate() {
                if b.title == a.title {
                    continue;
                }
                let after = read_state(b);
                if after != before[i] {
                    overlaps.push(format!(
                        "«{}» ({:?}→{:?}) меняет «{}» ({:?}→{:?})",
                        a.title, before[i], target, b.title, before[i], after
                    ));
                }
            }
            // Возвращаем исходное состояние.
            let _ = apply_tweak(a, initial);
        }
        overlaps.sort();
        overlaps.dedup();
        println!("Проверено твиков: {}", checked);
        for o in &overlaps {
            println!("ПЕРЕСЕЧЕНИЕ: {}", o);
        }
        assert!(overlaps.is_empty(), "найдены пересечения твиков: {:#?}", overlaps);
    }

    /// Заголовки твиков уникальны, а пути задач не повторяются между наборами.
    #[test]
    fn titles_and_task_paths_are_unique() {
        let mut titles = std::collections::HashSet::new();
        for t in TWEAKS {
            assert!(titles.insert(t.title), "дублирующийся твик: {}", t.title);
        }
        let lists: &[(&str, &[&str])] = &[
            ("INVENTORY_TASKS", INVENTORY_TASKS),
            ("TASK_CEIP", TASK_CEIP),
            ("TASK_DEVICE", TASK_DEVICE),
            ("TASK_FEEDBACK", TASK_FEEDBACK),
            ("TASK_PROGRAM_DATA", TASK_PROGRAM_DATA),
            ("TASK_QUEUE_REPORTING", TASK_QUEUE_REPORTING),
            ("TASK_STARTUP_APP", TASK_STARTUP_APP),
            ("TASKS_ANALYSIS", TASKS_ANALYSIS),
            ("TASKS_DIAGNOSTICS", TASKS_DIAGNOSTICS),
            ("TASKS_FLIGHTING", TASKS_FLIGHTING),
            ("TASKS_HDD", TASKS_HDD),
            ("TASKS_LANGUAGES", TASKS_LANGUAGES),
            ("TASKS_MAPS", TASKS_MAPS),
            ("TASKS_MOBILE", TASKS_MOBILE),
            ("TASKS_POLICY", TASKS_POLICY),
            ("TASKS_PROXY", TASKS_PROXY),
            ("TASKS_REMOTE_ASSISTANCE", TASKS_REMOTE_ASSISTANCE),
            ("TASKS_SETTINGSYNC", TASKS_SETTINGSYNC),
            ("TASKS_STORE", TASKS_STORE),
            ("TASKS_WINSAT", TASKS_WINSAT),
        ];
        let mut owners: std::collections::HashMap<&str, &str> = std::collections::HashMap::new();
        for (name, list) in lists {
            let mut local = std::collections::HashSet::new();
            for path in *list {
                assert!(local.insert(*path), "{}: дубль внутри набора: {}", name, path);
                if let Some(prev) = owners.insert(path, name) {
                    panic!("задача {} встречается в {} и {}", path, prev, name);
                }
            }
        }
    }

    /// Службы не должны одновременно управляться несколькими твиками.
    #[test]
    fn service_lists_have_no_overlaps() {
        let mut owners: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        let mut add = |list: &str, name: &str| {
            let key = name.to_lowercase();
            if let Some(prev) = owners.insert(key, list.to_string()) {
                panic!("служба {} встречается в {} и {}", name, prev, list);
            }
        };
        for (name, _) in DIAG_SERVICES {
            add("DIAG_SERVICES", name);
        }
        for (name, _) in TELEMETRY_SERVICES {
            add("TELEMETRY_SERVICES", name);
        }
        for (name, _) in WER_SERVICES {
            add("WER_SERVICES", name);
        }
        for (name, _) in INTEL_HDCP_SERVICES {
            add("INTEL_HDCP_SERVICES", name);
        }
        for name in [
            "MapsBroker",
            "WSearch",
            "SysMain",
            "embeddedmode",
            "NvTelemetryContainer",
            "Wecsvc",
        ] {
            add("одиночный твик", name);
        }
    }

    /// Вместо безликого «Недоступно» у каждого твика понятная причина:
    /// что именно не найдено в системе и почему менять нечего.
    #[test]
    fn unavailable_status_is_explanatory() {
        for t in TWEAKS {
            let label = t.status_text(None);
            assert!(!label.is_empty(), "{}: пустая подпись", t.title);
            assert_ne!(label, "Недоступно", "{}: старая подпись", t.title);
            assert!(!t.unavailable_hint().is_empty(), "{}: нет пояснения", t.title);
        }
        let find = |title: &str| TWEAKS.iter().find(|t| t.title == title).unwrap();
        assert_eq!(
            find("Отключить телеметрию Microsoft Office").unavailable_text(),
            "Office не найден"
        );
        assert_eq!(
            find("Отключить телеметрию NVIDIA").unavailable_text(),
            "NVIDIA не найдена"
        );
        assert_eq!(
            find("Отключить фоновое обновление синтеза речи").unavailable_text(),
            "Задача не найдена"
        );
        assert_eq!(
            find("Задачи Windows Insider (Flighting)").unavailable_text(),
            "Задач нет в системе"
        );
    }
}
