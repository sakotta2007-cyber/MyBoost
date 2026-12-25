// Каталог очистки: правила, подсчёт мусора и безопасное удаление.
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use egui_phosphor::regular;
use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDriveStringsW};

use crate::sys;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CleanupGroup {
    Windows,
    Graphics,
    Browsers,
    Development,
    Apps,
}

pub const CLEANUP_GROUPS: [CleanupGroup; 5] = [
    CleanupGroup::Windows,
    CleanupGroup::Graphics,
    CleanupGroup::Browsers,
    CleanupGroup::Development,
    CleanupGroup::Apps,
];

impl CleanupGroup {
    pub fn title(self) -> &'static str {
        match self {
            CleanupGroup::Windows => "Windows",
            CleanupGroup::Graphics => "Графика",
            CleanupGroup::Browsers => "Браузеры",
            CleanupGroup::Development => "Разработка",
            CleanupGroup::Apps => "Приложения",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Risk {
    Low,
    Medium,
    High,
}

impl Risk {
    pub fn label(self) -> &'static str {
        match self {
            Risk::Low => "низкий",
            Risk::Medium => "средний",
            Risk::High => "высокий",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Удаление файлов, подходящих под маску и возраст.
    Files,
    /// Очистка кэша Windows Update с временной остановкой служб.
    WindowsUpdate,
    /// Удаление файлов в WindowsApps с предварительным снятием ограничений ACL.
    AclFiles,
    /// Удаление целых каталогов-остатков пакетов из WindowsApps.
    UwpLeftovers,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Display {
    /// Показывать occupied size.
    Size,
    /// Показывать количество файлов («Можно очистить: N»).
    Count,
    /// Показывать количество найденных каталогов и размер.
    CountAndSize,
}

pub struct CleanupDef {
    pub id: &'static str,
    pub group: CleanupGroup,
    pub title: &'static str,
    pub icon: &'static str,
    pub desc: &'static str,
    pub risk: Risk,
    /// Маски файлов (без учёта регистра, `*` и `?`). Пустой список — любой файл.
    pub masks: &'static [&'static str],
    /// Минимальный возраст файла в днях (0 — без ограничения).
    pub min_age_days: u32,
    /// Искать ли во вложенных папках.
    pub recursive: bool,
    /// Процессы (имена без `.exe`, в нижнем регистре), блокирующие очистку.
    pub processes: &'static [&'static str],
    pub kind: Kind,
    pub display: Display,
}

impl CleanupDef {
    pub fn mask_text(&self) -> String {
        if self.masks.is_empty() {
            "*".to_string()
        } else {
            self.masks.join("|")
        }
    }

    /// Строка с правилами очистки для карточки.
    pub fn rules_line(&self) -> String {
        match self.kind {
            Kind::UwpLeftovers => {
                "каталоги пакетов в WindowsApps без установленного приложения".to_string()
            }
            Kind::WindowsUpdate => {
                "маска: * · вложенные папки · службы обновления останавливаются и возвращаются в исходное состояние".to_string()
            }
            _ => {
                let mut parts: Vec<String> = Vec::new();
                parts.push(format!("маска: {}", self.mask_text()));
                parts.push(if self.recursive {
                    "вложенные папки".to_string()
                } else {
                    "только указанная папка".to_string()
                });
                if self.min_age_days > 0 {
                    parts.push(format!("возраст от {} дн.", self.min_age_days));
                }
                parts.join(" · ")
            }
        }
    }
}

/// Каталог очистки (порядок карточек внутри групп — как в списке).
pub const CATALOG: &[CleanupDef] = &[
    // ---------- Windows ----------
    CleanupDef {
        id: "activity_history",
        group: CleanupGroup::Windows,
        title: "Очистка следов активности",
        icon: regular::CLOCK_COUNTER_CLOCKWISE,
        desc: "Удаляет списки недавно открытых файлов и другие записи истории активности. Это не ускоряет Windows и почти не освобождает место.",
        risk: Risk::Low,
        masks: &[],
        min_age_days: 0,
        recursive: true,
        processes: &[],
        kind: Kind::Files,
        display: Display::Count,
    },
    CleanupDef {
        id: "temp",
        group: CleanupGroup::Windows,
        title: "Временные файлы",
        icon: regular::FILES,
        desc: "Временные файлы, созданные приложениями, окнами и т.д.",
        risk: Risk::Low,
        masks: &[],
        min_age_days: 1,
        recursive: true,
        processes: &[],
        kind: Kind::Files,
        display: Display::Size,
    },
    CleanupDef {
        id: "thumbnails",
        group: CleanupGroup::Windows,
        title: "Кэш эскизов",
        icon: regular::IMAGE,
        desc: "Кэш эскизов, созданных Windows.",
        risk: Risk::Low,
        masks: &["thumbcache_*.db", "iconcache_*.db"],
        min_age_days: 0,
        recursive: false,
        processes: &[],
        kind: Kind::Files,
        display: Display::Size,
    },
    CleanupDef {
        id: "windows_update",
        group: CleanupGroup::Windows,
        title: "Кэш Windows Update",
        icon: regular::ARROWS_CLOCKWISE,
        desc: "Очищает только загруженные файлы обновлений. Службы временно останавливаются и возвращаются в исходное состояние; отключённые службы не включаются.",
        risk: Risk::Medium,
        masks: &[],
        min_age_days: 0,
        recursive: true,
        processes: &[],
        kind: Kind::WindowsUpdate,
        display: Display::Size,
    },
    CleanupDef {
        id: "uwp_deleted",
        group: CleanupGroup::Windows,
        title: "Удалённые UWP-приложения",
        icon: regular::APP_WINDOW,
        desc: "Windows сохраняет некоторые данные удалённого UWP-приложения. Это очистит все оставшиеся файлы.",
        risk: Risk::Medium,
        masks: &[],
        min_age_days: 0,
        recursive: true,
        processes: &[],
        kind: Kind::AclFiles,
        display: Display::Size,
    },
    CleanupDef {
        id: "setup_logs",
        group: CleanupGroup::Windows,
        title: "Файлы журнала установок",
        icon: regular::MONITOR,
        desc: "Файлы журналов, созданные Windows во время установки и обновления.",
        risk: Risk::Low,
        masks: &["*.log", "*.etl", "*.old", "setuplog.txt", "winnt32.log"],
        min_age_days: 14,
        recursive: true,
        processes: &[],
        kind: Kind::Files,
        display: Display::Size,
    },
    CleanupDef {
        id: "defender_logs",
        group: CleanupGroup::Windows,
        title: "Журналы Microsoft Defender",
        icon: regular::SHIELD,
        desc: "Удаляет старые журналы и временные файлы Defender, не затрагивая карантин, историю обнаружений и активные сигнатуры.",
        risk: Risk::Low,
        masks: &["*.log", "*.etl", "*.tmp"],
        min_age_days: 7,
        recursive: true,
        processes: &[],
        kind: Kind::Files,
        display: Display::Size,
    },
    CleanupDef {
        id: "crash_reports",
        group: CleanupGroup::Windows,
        title: "Отчёты об ошибках и дампы",
        icon: regular::BUG,
        desc: "Удаляет старые WER-отчёты, crash dumps, minidumps и LiveKernelReports. Свежие файлы сохраняются для диагностики.",
        risk: Risk::Low,
        masks: &["*.dmp", "*.hdmp", "*.mdmp", "*.wer", "*.xml", "*.tmp"],
        min_age_days: 7,
        recursive: true,
        processes: &[],
        kind: Kind::Files,
        display: Display::Size,
    },
    CleanupDef {
        id: "diagnosis_db",
        group: CleanupGroup::Windows,
        title: "Файлы базы данных программы просмотра диагностических данных",
        icon: regular::DATABASE,
        desc: "Файлы, основанные на отчётах об ошибках системы.",
        risk: Risk::Medium,
        masks: &[],
        min_age_days: 7,
        recursive: true,
        processes: &[],
        kind: Kind::Files,
        display: Display::Size,
    },
    CleanupDef {
        id: "chkdsk",
        group: CleanupGroup::Windows,
        title: "Старые файлы ChkDsk",
        icon: regular::HARD_DRIVES,
        desc: "Утилита ChkDsk помогает проверять и исправлять ошибки жёсткого диска и сохраняет системные данные. Это файлы, созданные ChkDsk.",
        risk: Risk::Low,
        masks: &["*.chk"],
        min_age_days: 30,
        recursive: true,
        processes: &[],
        kind: Kind::Files,
        display: Display::Size,
    },
    // ---------- Графика ----------
    CleanupDef {
        id: "shader_cache",
        group: CleanupGroup::Graphics,
        title: "DirectX Shader Cache",
        icon: regular::GRAPHICS_CARD,
        desc: "Файлы, созданные графической системой. Очистка может привести к ускорению загрузки приложения. При необходимости файлы будут созданы снова.",
        risk: Risk::High,
        masks: &[],
        min_age_days: 0,
        recursive: true,
        processes: &[],
        kind: Kind::Files,
        display: Display::Size,
    },
    CleanupDef {
        id: "nvidia_cache",
        group: CleanupGroup::Graphics,
        title: "Кэш, загрузки и журналы NVIDIA",
        icon: regular::FAN,
        desc: "Удаляет старые файлы NVIDIA App, Overlay, Downloader, Telemetry и crash dumps. Запущенные приложения NVIDIA блокируют очистку.",
        risk: Risk::Medium,
        masks: &[],
        min_age_days: 7,
        recursive: true,
        processes: &["nvidia app", "nvidia share", "nvidia web helper"],
        kind: Kind::Files,
        display: Display::Size,
    },
    // ---------- Браузеры ----------
    CleanupDef {
        id: "chrome",
        group: CleanupGroup::Browsers,
        title: "Кэш Google Chrome",
        icon: regular::BROWSER,
        desc: "Удаляет Cache, Code Cache, GPUCache и crash reports из всех найденных профилей. История, cookies, пароли и сессии не затрагиваются. Запущенный браузер блокирует очистку.",
        risk: Risk::Low,
        masks: &[],
        min_age_days: 0,
        recursive: true,
        processes: &["chrome"],
        kind: Kind::Files,
        display: Display::Size,
    },
    CleanupDef {
        id: "edge",
        group: CleanupGroup::Browsers,
        title: "Кэш Microsoft Edge",
        icon: regular::GLOBE_HEMISPHERE_WEST,
        desc: "Удаляет Cache, Code Cache, GPUCache и crash reports из всех найденных профилей. История, cookies, пароли и сессии не затрагиваются. Запущенный браузер блокирует очистку.",
        risk: Risk::Low,
        masks: &[],
        min_age_days: 0,
        recursive: true,
        processes: &["msedge"],
        kind: Kind::Files,
        display: Display::Size,
    },
    CleanupDef {
        id: "brave",
        group: CleanupGroup::Browsers,
        title: "Кэш Brave",
        icon: regular::COMPASS,
        desc: "Удаляет Cache, Code Cache, GPUCache и crash reports из всех найденных профилей. История, cookies, пароли и сессии не затрагиваются. Запущенный браузер блокирует очистку.",
        risk: Risk::Low,
        masks: &[],
        min_age_days: 0,
        recursive: true,
        processes: &["brave"],
        kind: Kind::Files,
        display: Display::Size,
    },
    CleanupDef {
        id: "vivaldi_opera",
        group: CleanupGroup::Browsers,
        title: "Кэш Vivaldi и Opera",
        icon: regular::BROWSERS,
        desc: "Удаляет Cache, Code Cache, GPUCache и crash reports из всех найденных профилей. История, cookies, пароли и сессии не затрагиваются. Запущенный браузер блокирует очистку.",
        risk: Risk::Low,
        masks: &[],
        min_age_days: 0,
        recursive: true,
        processes: &["vivaldi", "opera"],
        kind: Kind::Files,
        display: Display::Size,
    },
    CleanupDef {
        id: "firefox",
        group: CleanupGroup::Browsers,
        title: "Кэш Mozilla Firefox",
        icon: regular::FIRE,
        desc: "Удаляет кэш и crash reports из всех найденных профилей. История, cookies, пароли и сессии не затрагиваются. Запущенный браузер блокирует очистку.",
        risk: Risk::Low,
        masks: &[],
        min_age_days: 0,
        recursive: true,
        processes: &["firefox"],
        kind: Kind::Files,
        display: Display::Size,
    },
    // ---------- Разработка ----------
    CleanupDef {
        id: "vs_cache",
        group: CleanupGroup::Development,
        title: "Кэш Visual Studio",
        icon: regular::CODE,
        desc: "Удаляет устаревшие ComponentModelCache, ImageLibrary, SettingsLogs и временные файлы Visual Studio. Visual Studio и ServiceHub должны быть закрыты.",
        risk: Risk::Medium,
        masks: &[],
        min_age_days: 3,
        recursive: true,
        processes: &["devenv", "servicehub.host.dotnet.x64", "servicehub.identityhost"],
        kind: Kind::Files,
        display: Display::Size,
    },
    CleanupDef {
        id: "nuget_cache",
        group: CleanupGroup::Development,
        title: "Временный кэш NuGet",
        icon: regular::PACKAGE,
        desc: "Удаляет HTTP v3-cache и временные каталоги NuGet. Глобальный каталог установленных пакетов не затрагивается.",
        risk: Risk::Low,
        masks: &[],
        min_age_days: 7,
        recursive: true,
        processes: &[],
        kind: Kind::Files,
        display: Display::Size,
    },
    CleanupDef {
        id: "node_cache",
        group: CleanupGroup::Development,
        title: "Кэш npm, Yarn и pnpm",
        icon: regular::HEXAGON,
        desc: "Удаляет давно не использовавшиеся файлы кэша менеджеров Node.js. При следующей установке пакеты будут загружены повторно.",
        risk: Risk::Medium,
        masks: &[],
        min_age_days: 14,
        recursive: true,
        processes: &[],
        kind: Kind::Files,
        display: Display::Size,
    },
    CleanupDef {
        id: "dotnet_diag",
        group: CleanupGroup::Development,
        title: "Диагностические файлы .NET",
        icon: regular::DIAMOND,
        desc: "Удаляет старые журналы CLR и локальное хранилище телеметрии .NET, не затрагивая SDK, runtime и NuGet packages.",
        risk: Risk::Low,
        masks: &["*.log", "*.json", "*.tmp"],
        min_age_days: 14,
        recursive: true,
        processes: &["dotnet", "devenv"],
        kind: Kind::Files,
        display: Display::Size,
    },
    // ---------- Приложения ----------
    CleanupDef {
        id: "uwp_leftovers",
        group: CleanupGroup::Apps,
        title: "Остатки UWP",
        icon: regular::SQUARES_FOUR,
        desc: "Находит каталоги пакетов в WindowsApps, для которых больше нет установленного UWP-приложения. Раскройте список, чтобы проверить точный пакет и имя.",
        risk: Risk::Medium,
        masks: &[],
        min_age_days: 0,
        recursive: true,
        processes: &[],
        kind: Kind::UwpLeftovers,
        display: Display::CountAndSize,
    },
];

pub fn find_def(id: &str) -> Option<&'static CleanupDef> {
    CATALOG.iter().find(|d| d.id == id)
}

#[derive(Clone)]
pub struct TargetStat {
    pub path: String,
    pub bytes: u64,
    pub is_dir: bool,
    pub files: u64,
}

#[derive(Clone)]
pub struct ItemScan {
    pub id: &'static str,
    pub targets: Vec<TargetStat>,
    pub total_bytes: u64,
    pub files: u64,
    /// Количество единиц для отображения: файлы для истории активности, каталоги для остатков UWP.
    pub count: usize,
    /// Запущенный процесс, который блокирует очистку.
    pub blocked: Option<String>,
}

impl ItemScan {
    pub fn has_work(&self) -> bool {
        self.total_bytes > 0 || self.files > 0 || self.count > 0
    }
}

#[derive(Clone)]
pub struct CleanupScan {
    pub items: Vec<ItemScan>,
}

impl CleanupScan {
    pub fn item(&self, id: &str) -> Option<&ItemScan> {
        self.items.iter().find(|i| i.id == id)
    }
}

#[derive(Clone)]
pub struct CleanupReport {
    pub ok: bool,
    pub label: String,
    pub freed_bytes: u64,
    pub removed: u64,
    pub skipped: u64,
    pub messages: Vec<String>,
}

// ============================================================
//  Форматирование и имена процессов
// ============================================================

pub fn fmt_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if bytes == 0 {
        "0 Б".to_string()
    } else if b < KB {
        format!("{} Б", bytes)
    } else if b < MB {
        let kb = b / KB;
        if kb < 100.0 {
            format!("{:.2} КБ", kb)
        } else {
            format!("{:.1} КБ", kb)
        }
    } else if b < GB {
        let mb = b / MB;
        if mb < 100.0 {
            format!("{:.2} МБ", mb)
        } else {
            format!("{:.1} МБ", mb)
        }
    } else {
        format!("{:.2} ГБ", b / GB)
    }
}

/// Человеческое имя процесса для подсказок «Закройте …».
pub fn process_display(name: &str) -> &str {
    match name {
        "nvidia app" => "NVIDIA app",
        "nvidia share" => "NVIDIA Share",
        "nvidia web helper" => "NVIDIA Web Helper",
        "chrome" => "Google Chrome",
        "msedge" => "Microsoft Edge",
        "brave" => "Brave",
        "vivaldi" => "Vivaldi",
        "opera" => "Opera",
        "firefox" => "Mozilla Firefox",
        "devenv" => "Visual Studio",
        "servicehub.host.dotnet.x64" => "ServiceHub.Host.dotnet.x64",
        "servicehub.identityhost" => "ServiceHub.IdentityHost",
        other => other,
    }
}

// ============================================================
//  Правила: маски и возраст файлов
// ============================================================

/// Сравнение имени файла с маской без учёта регистра (`*` — любая строка, `?` — символ).
pub fn wildcard_match(text: &str, pattern: &str) -> bool {
    // Быстрый путь без аллокаций для ASCII-имён и масок (почти все файлы и все маски каталога).
    if text.is_ascii() && pattern.is_ascii() {
        let t = text.as_bytes();
        let p = pattern.as_bytes();
        let (mut ti, mut pi) = (0usize, 0usize);
        let mut star: Option<usize> = None;
        let mut mark = 0usize;
        while ti < t.len() {
            if pi < p.len() && (p[pi] == b'?' || p[pi].eq_ignore_ascii_case(&t[ti])) {
                ti += 1;
                pi += 1;
            } else if pi < p.len() && p[pi] == b'*' {
                star = Some(pi);
                mark = ti;
                pi += 1;
            } else if let Some(s) = star {
                pi = s + 1;
                mark += 1;
                ti = mark;
            } else {
                return false;
            }
        }
        while pi < p.len() && p[pi] == b'*' {
            pi += 1;
        }
        return pi == p.len();
    }
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let (mut ti, mut pi) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut mark = 0usize;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            ti += 1;
            pi += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn masks_match(name: &str, masks: &[&str]) -> bool {
    masks.is_empty() || masks.iter().any(|m| wildcard_match(name, m))
}

fn age_cutoff(min_age_days: u32) -> Option<SystemTime> {
    if min_age_days == 0 {
        None
    } else {
        SystemTime::now().checked_sub(Duration::from_secs(min_age_days as u64 * 86_400))
    }
}

fn old_enough(meta: &std::fs::Metadata, cutoff: Option<SystemTime>) -> bool {
    match cutoff {
        None => true,
        Some(c) => meta.modified().map(|m| m <= c).unwrap_or(false),
    }
}

fn walk_collect(
    dir: &Path,
    masks: &[&str],
    cutoff: Option<SystemTime>,
    recursive: bool,
    out: &mut Vec<(PathBuf, u64)>,
) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let path = e.path();
        let Ok(ft) = e.file_type() else {
            continue;
        };
        if ft.is_dir() {
            if recursive {
                walk_collect(&path, masks, cutoff, recursive, out);
            }
        } else if ft.is_file() {
            let fname = e.file_name();
            let name = fname.to_string_lossy();
            if masks_match(&name, masks) {
                if let Ok(meta) = e.metadata() {
                    if old_enough(&meta, cutoff) {
                        out.push((path, meta.len()));
                    }
                }
            }
        }
    }
}

/// Подходящие под правила файлы внутри одного пути (файла или каталога).
fn collect_matching_with(
    path: &Path,
    masks: &[&str],
    min_age_days: u32,
    recursive: bool,
) -> Vec<(PathBuf, u64)> {
    let cutoff = age_cutoff(min_age_days);
    let mut out = Vec::new();
    if path.is_file() {
        if let Ok(meta) = path.metadata() {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if masks_match(&name, masks) && old_enough(&meta, cutoff) {
                out.push((path.to_path_buf(), meta.len()));
            }
        }
    } else if path.is_dir() {
        walk_collect(path, masks, cutoff, recursive, &mut out);
    }
    out
}

fn collect_matching_files(path: &Path, def: &CleanupDef) -> Vec<(PathBuf, u64)> {
    collect_matching_with(path, def.masks, def.min_age_days, def.recursive)
}

/// Обход каталога с подсчётом подходящих файлов без сбора путей и имён в память.
fn walk_stats(
    dir: &Path,
    masks: &[&str],
    cutoff: Option<SystemTime>,
    recursive: bool,
    bytes: &mut u64,
    files: &mut u64,
) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else {
            continue;
        };
        if ft.is_dir() {
            if recursive {
                walk_stats(&e.path(), masks, cutoff, recursive, bytes, files);
            }
        } else if ft.is_file() {
            let fname = e.file_name();
            let name = fname.to_string_lossy();
            if masks_match(&name, masks) {
                if let Ok(meta) = e.metadata() {
                    if old_enough(&meta, cutoff) {
                        *bytes += meta.len();
                        *files += 1;
                    }
                }
            }
        }
    }
}

/// (байты, количество файлов) по правилам очистки — без аллокаций под пути.
fn matching_stats(path: &Path, def: &CleanupDef) -> (u64, u64) {
    let cutoff = age_cutoff(def.min_age_days);
    if path.is_file() {
        if let Ok(meta) = path.metadata() {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if masks_match(&name, def.masks) && old_enough(&meta, cutoff) {
                return (meta.len(), 1);
            }
        }
    } else if path.is_dir() {
        let mut bytes = 0u64;
        let mut files = 0u64;
        walk_stats(path, def.masks, cutoff, def.recursive, &mut bytes, &mut files);
        return (bytes, files);
    }
    (0, 0)
}

fn dir_size_files(dir: &Path) -> (u64, u64) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return (0, 0);
    };
    let mut bytes = 0u64;
    let mut files = 0u64;
    for e in rd.flatten() {
        let path = e.path();
        let Ok(ft) = e.file_type() else {
            continue;
        };
        if ft.is_dir() {
            let (b, f) = dir_size_files(&path);
            bytes += b;
            files += f;
        } else if ft.is_file() {
            if let Ok(meta) = e.metadata() {
                bytes += meta.len();
                files += 1;
            }
        }
    }
    (bytes, files)
}

// ============================================================
//  Пути-кандидаты для каждого пункта каталога
// ============================================================

fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn windows_dir() -> PathBuf {
    env_path("SystemRoot")
        .or_else(|| env_path("windir"))
        .unwrap_or_else(|| PathBuf::from("C:\\Windows"))
}

fn temp_dir() -> PathBuf {
    env_path("TEMP")
        .or_else(|| env_path("TMP"))
        .unwrap_or_else(|| windows_dir().join("Temp"))
}

fn windows_apps_dir() -> PathBuf {
    env_path("ProgramFiles")
        .unwrap_or_else(|| PathBuf::from("C:\\Program Files"))
        .join("WindowsApps")
}

fn push_existing(out: &mut Vec<PathBuf>, path: PathBuf) {
    if path.exists() {
        out.push(path);
    }
}

fn push_matching_dirs(out: &mut Vec<PathBuf>, base: &Path, pred: impl Fn(&str) -> bool) {
    let Ok(rd) = std::fs::read_dir(base) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| {
            e.path().is_dir() && pred(&e.file_name().to_string_lossy().to_lowercase())
        })
        .map(|e| e.path())
        .collect();
    dirs.sort();
    out.extend(dirs);
}

/// Кэши Chromium-браузеров (Chrome, Edge, Brave, Vivaldi) во всех найденных профилях.
fn chromium_cache_targets(user_data: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if !user_data.is_dir() {
        return out;
    }
    let mut profiles: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(user_data) {
        for e in rd.flatten() {
            if !e.path().is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            let is_profile = name.eq_ignore_ascii_case("Default")
                || name.to_lowercase().starts_with("profile ")
                || name.eq_ignore_ascii_case("Guest Profile")
                || name.eq_ignore_ascii_case("System Profile");
            if is_profile {
                profiles.push(e.path());
            }
        }
    }
    profiles.sort();
    for p in profiles {
        for sub in ["Cache", "Code Cache", "GPUCache"] {
            push_existing(&mut out, p.join(sub));
        }
    }
    for sub in [
        "Crashpad\\reports",
        "GrShaderCache",
        "ShaderCache",
        "GraphiteDawnCache",
        "DawnCache",
        "DawnGraphiteCache",
    ] {
        push_existing(&mut out, user_data.join(sub));
    }
    out
}

/// Кэши Opera / Opera GX (каталог профиля лежит сразу в `Opera Software\\…`).
fn opera_cache_targets(profile: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if !profile.is_dir() {
        return out;
    }
    for sub in [
        "Cache",
        "Code Cache",
        "GPUCache",
        "GrShaderCache",
        "ShaderCache",
        "Crashpad\\reports",
    ] {
        push_existing(&mut out, profile.join(sub));
    }
    out
}

fn fixed_drive_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    unsafe {
        let mut buf = [0u16; 512];
        let len = GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr());
        if len == 0 || len as usize >= buf.len() {
            return roots;
        }
        for part in buf[..len as usize].split(|c| *c == 0) {
            if part.is_empty() {
                continue;
            }
            let mut s = String::from_utf16_lossy(part);
            if !s.ends_with('\\') {
                s.push('\\');
            }
            let wide: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
            // DRIVE_FIXED = 3
            if GetDriveTypeW(wide.as_ptr()) == 3 {
                roots.push(PathBuf::from(s));
            }
        }
    }
    roots
}

/// Имена установленных и провижиненных UWP-пакетов (в нижнем регистре).
/// При ошибке PowerShell возвращается пустое множество — остатки тогда не ищутся.
fn installed_appx_names() -> HashSet<String> {
    let raw = sys::run_ps(
        "$n = @(); \
$n += (Get-AppxPackage -AllUsers -ErrorAction SilentlyContinue | ForEach-Object { $_.Name }); \
$n += (Get-AppxPackage -ErrorAction SilentlyContinue | ForEach-Object { $_.Name }); \
$n += (Get-AppxProvisionedPackage -Online -ErrorAction SilentlyContinue | ForEach-Object { ($_.PackageName -split '_')[0] }); \
$n | Sort-Object -Unique",
    );
    raw.lines()
        .map(|l| l.trim().trim_start_matches('\u{feff}').to_lowercase())
        .filter(|l| !l.is_empty())
        .collect()
}

/// Каталоги пакетов в WindowsApps, для которых нет установленного приложения.
fn uwp_leftover_dirs() -> Vec<PathBuf> {
    let wa = windows_apps_dir();
    if !wa.is_dir() {
        return Vec::new();
    }
    let installed = installed_appx_names();
    if installed.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&wa) {
        for e in rd.flatten() {
            let path = e.path();
            if !path.is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_string();
            let pkg = name.split('_').next().unwrap_or("").to_lowercase();
            // Служебные каталоги и всё, что не похоже на имя пакета, не трогаем.
            if !pkg.contains('.') || installed.contains(&pkg) {
                continue;
            }
            out.push(path);
        }
    }
    out.sort();
    out
}

fn resolve_targets(id: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    match id {
        "activity_history" => {
            if let Some(a) = env_path("APPDATA") {
                push_existing(&mut out, a.join("Microsoft").join("Windows").join("Recent"));
            }
        }
        "temp" => {
            push_existing(&mut out, temp_dir());
            let win = windows_dir();
            push_existing(&mut out, win.join("Temp"));
            push_existing(
                &mut out,
                win.join("ServiceProfiles")
                    .join("NetworkService")
                    .join("AppData")
                    .join("Local")
                    .join("Temp"),
            );
        }
        "thumbnails" => {
            if let Some(l) = env_path("LOCALAPPDATA") {
                push_existing(&mut out, l.join("Microsoft").join("Windows").join("Explorer"));
            }
        }
        "windows_update" => {
            push_existing(
                &mut out,
                windows_dir().join("SoftwareDistribution").join("Download"),
            );
        }
        "uwp_deleted" => {
            let wa = windows_apps_dir();
            push_existing(&mut out, wa.join("Deleted"));
            push_existing(&mut out, wa.join("DeletedAllUserPackages"));
        }
        "setup_logs" => {
            let win = windows_dir();
            push_existing(&mut out, win.join("Panther"));
            push_existing(&mut out, win.join("Logs").join("MoSetup"));
            push_existing(&mut out, win.join("setuplog.txt"));
            push_existing(&mut out, win.join("winnt32.log"));
        }
        "defender_logs" => {
            if let Some(pd) = env_path("ProgramData") {
                let base = pd.join("Microsoft").join("Windows Defender");
                push_existing(&mut out, base.join("Support"));
                push_existing(&mut out, base.join("LocalCopy"));
            }
        }
        "crash_reports" => {
            if let Some(l) = env_path("LOCALAPPDATA") {
                push_existing(&mut out, l.join("CrashDumps"));
            }
            if let Some(pd) = env_path("ProgramData") {
                let wer = pd.join("Microsoft").join("Windows").join("WER");
                push_existing(&mut out, wer.join("ReportArchive"));
                push_existing(&mut out, wer.join("ReportQueue"));
                push_existing(&mut out, wer.join("Temp"));
            }
            let win = windows_dir();
            push_existing(&mut out, win.join("LiveKernelReports"));
            push_existing(&mut out, win.join("Minidump"));
        }
        "diagnosis_db" => {
            if let Some(pd) = env_path("ProgramData") {
                push_existing(
                    &mut out,
                    pd.join("Microsoft").join("Diagnosis").join("EventTranscript"),
                );
            }
        }
        "chkdsk" => {
            for root in fixed_drive_roots() {
                let Ok(rd) = std::fs::read_dir(&root) else {
                    continue;
                };
                let mut dirs: Vec<PathBuf> = rd
                    .flatten()
                    .filter(|e| {
                        e.file_name()
                            .to_string_lossy()
                            .to_lowercase()
                            .starts_with("found.")
                            && e.path().is_dir()
                    })
                    .map(|e| e.path())
                    .collect();
                dirs.sort();
                out.extend(dirs);
            }
        }
        "shader_cache" => {
            if let Some(l) = env_path("LOCALAPPDATA") {
                for p in [
                    l.join("D3DSCache"),
                    l.join("NVIDIA").join("DXCache"),
                    l.join("NVIDIA").join("GLCache"),
                    l.join("NVIDIA").join("ComputeCache"),
                    l.join("AMD").join("DxCache"),
                    l.join("AMD").join("GLCache"),
                    l.join("AMD").join("VkCache"),
                    l.join("Intel").join("GfxCache"),
                    l.join("Intel").join("ShaderCache"),
                ] {
                    push_existing(&mut out, p);
                }
            }
        }
        "nvidia_cache" => {
            if let Some(l) = env_path("LOCALAPPDATA") {
                let base = l.join("NVIDIA Corporation");
                push_existing(&mut out, base.join("NVIDIA App").join("CefCache"));
                push_existing(&mut out, base.join("NVIDIA Share").join("CefCache"));
                push_existing(&mut out, base.join("GfSDK").join("CrashDumps"));
            }
            if let Some(pd) = env_path("ProgramData") {
                let base = pd.join("NVIDIA Corporation");
                push_existing(&mut out, base.join("Downloader"));
                push_existing(&mut out, base.join("GeForce Experience").join("Update"));
                push_existing(&mut out, base.join("NvTelemetry"));
            }
        }
        "chrome" => {
            if let Some(l) = env_path("LOCALAPPDATA") {
                out.extend(chromium_cache_targets(
                    &l.join("Google").join("Chrome").join("User Data"),
                ));
            }
        }
        "edge" => {
            if let Some(l) = env_path("LOCALAPPDATA") {
                out.extend(chromium_cache_targets(
                    &l.join("Microsoft").join("Edge").join("User Data"),
                ));
            }
        }
        "brave" => {
            if let Some(l) = env_path("LOCALAPPDATA") {
                out.extend(chromium_cache_targets(
                    &l.join("BraveSoftware").join("Brave-Browser").join("User Data"),
                ));
            }
        }
        "vivaldi_opera" => {
            if let Some(l) = env_path("LOCALAPPDATA") {
                out.extend(chromium_cache_targets(&l.join("Vivaldi").join("User Data")));
                let opera = l.join("Opera Software");
                out.extend(opera_cache_targets(&opera.join("Opera Stable")));
                out.extend(opera_cache_targets(&opera.join("Opera GX Stable")));
            }
        }
        "firefox" => {
            if let Some(l) = env_path("LOCALAPPDATA") {
                let profiles = l.join("Mozilla").join("Firefox").join("Profiles");
                let mut dirs: Vec<PathBuf> = std::fs::read_dir(&profiles)
                    .map(|rd| {
                        rd.flatten()
                            .map(|e| e.path())
                            .filter(|p| p.is_dir())
                            .collect()
                    })
                    .unwrap_or_default();
                dirs.sort();
                for p in dirs {
                    for sub in ["cache2", "startupCache", "thumbnails"] {
                        push_existing(&mut out, p.join(sub));
                    }
                }
            }
            if let Some(a) = env_path("APPDATA") {
                push_existing(
                    &mut out,
                    a.join("Mozilla")
                        .join("Firefox")
                        .join("Crash Reports")
                        .join("pending"),
                );
            }
        }
        "vs_cache" => {
            if let Some(l) = env_path("LOCALAPPDATA") {
                let vs = l.join("Microsoft").join("VisualStudio");
                let mut dirs: Vec<PathBuf> = std::fs::read_dir(&vs)
                    .map(|rd| {
                        rd.flatten()
                            .map(|e| e.path())
                            .filter(|p| p.is_dir())
                            .collect()
                    })
                    .unwrap_or_default();
                dirs.sort();
                for p in dirs {
                    for sub in ["ComponentModelCache", "ImageLibrary", "SettingsLogs"] {
                        push_existing(&mut out, p.join(sub));
                    }
                }
                push_matching_dirs(&mut out, &temp_dir(), |name| {
                    name.starts_with("vsfeedback")
                });
            }
        }
        "nuget_cache" => {
            if let Some(l) = env_path("LOCALAPPDATA") {
                let temp = temp_dir();
                push_existing(&mut out, l.join("NuGet").join("v3-cache"));
                push_existing(&mut out, temp.join("NuGetScratch"));
                push_existing(&mut out, temp.join("NuGet"));
            }
        }
        "node_cache" => {
            if let Some(l) = env_path("LOCALAPPDATA") {
                push_existing(&mut out, l.join("npm-cache"));
                push_existing(&mut out, l.join("Yarn").join("Cache"));
                push_existing(&mut out, l.join("pnpm-cache"));
            }
        }
        "dotnet_diag" => {
            if let Some(l) = env_path("LOCALAPPDATA") {
                push_existing(
                    &mut out,
                    l.join("Microsoft").join("CLR_v4.0").join("UsageLogs"),
                );
            }
            if let Some(u) = env_path("USERPROFILE") {
                push_existing(
                    &mut out,
                    u.join(".dotnet").join("TelemetryStorageService"),
                );
            }
        }
        "uwp_leftovers" => {
            out = uwp_leftover_dirs();
        }
        _ => {}
    }
    let mut seen = HashSet::new();
    out.retain(|p| seen.insert(p.to_string_lossy().to_lowercase()));
    out
}

// ============================================================
//  Сканирование
// ============================================================

fn scan_item_with_running(
    def: &CleanupDef,
    running: Option<&HashSet<String>>,
) -> ItemScan {
    let targets = resolve_targets(def.id);
    let mut stats: Vec<TargetStat> = Vec::new();
    let mut total_bytes = 0u64;
    let mut files = 0u64;
    let mut count = 0usize;
    match def.kind {
        Kind::UwpLeftovers => {
            for t in targets {
                let (bytes, n) = dir_size_files(&t);
                stats.push(TargetStat {
                    path: t.to_string_lossy().to_string(),
                    bytes,
                    is_dir: true,
                    files: n,
                });
                total_bytes += bytes;
                files += n;
                count += 1;
            }
        }
        _ => {
            for t in targets {
                let (bytes, n) = matching_stats(&t, def);
                let is_dir = t.is_dir();
                stats.push(TargetStat {
                    path: t.to_string_lossy().to_string(),
                    bytes,
                    is_dir,
                    files: n,
                });
                total_bytes += bytes;
                files += n;
                count += n as usize;
            }
        }
    }
    let blocked = if def.processes.is_empty() {
        None
    } else {
        let owned;
        let running = match running {
            Some(r) => r,
            None => {
                owned = sys::running_process_names();
                &owned
            }
        };
        def.processes
            .iter()
            .find(|p| running.contains(**p))
            .map(|p| process_display(p).to_string())
    };
    ItemScan {
        id: def.id,
        targets: stats,
        total_bytes,
        files,
        count,
        blocked,
    }
}

pub fn scan_all() -> CleanupScan {
    let running = sys::running_process_names();
    CleanupScan {
        items: CATALOG
            .iter()
            .map(|d| scan_item_with_running(d, Some(&running)))
            .collect(),
    }
}

// ============================================================
//  Очистка
// ============================================================

fn ps_quote(s: &str) -> String {
    s.replace('\'', "''")
}

fn delete_files(files: &[(PathBuf, u64)], rep: &mut CleanupReport) {
    for (path, len) in files {
        match std::fs::remove_file(path) {
            Ok(()) => {
                rep.freed_bytes += *len;
                rep.removed += 1;
            }
            Err(_) => rep.skipped += 1,
        }
    }
}

/// Снимает ограничения ACL с каталогов WindowsApps (владелец — текущий админ,
/// полный доступ — группе «Администраторы»), чтобы файлы можно было удалить.
fn take_ownership(dirs: &[PathBuf]) -> bool {
    if dirs.is_empty() {
        return true;
    }
    let mut script = String::from(
        "[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ProgressPreference='SilentlyContinue'; ",
    );
    for d in dirs {
        let q = ps_quote(&d.to_string_lossy());
        script.push_str(&format!(
            "if (Test-Path -LiteralPath '{q}') {{ & takeown.exe /F '{q}' /R /D Y 2>$null | Out-Null; & icacls.exe '{q}' /grant '*S-1-5-32-544:(OI)(CI)F' /T /C /Q 2>$null | Out-Null }}; "
        ));
    }
    script.push_str("exit 0");
    sys::run_hidden(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ],
    )
    .is_ok()
}

/// Убирает пустые дочерние каталоги внутри `root` (сам `root` не трогает).
fn remove_empty_subdirs(root: &Path) {
    let Ok(rd) = std::fs::read_dir(root) else {
        return;
    };
    for e in rd.flatten() {
        if e.path().is_dir() {
            let _ = std::fs::remove_dir(e.path());
        }
    }
}

fn update_service_states() -> Vec<(String, String, String)> {
    let raw = sys::run_ps(
        "foreach ($n in 'wuauserv','bits') { $s = Get-Service -Name $n -ErrorAction SilentlyContinue; if ($s) { \"$($s.Name)|$($s.Status)|$($s.StartType)\" } }",
    );
    raw.lines()
        .filter_map(|line| {
            let line = line.trim().trim_start_matches('\u{feff}');
            let mut parts = line.split('|');
            let name = parts.next()?.trim().to_string();
            let status = parts.next()?.trim().to_string();
            let start = parts.next().unwrap_or("").trim().to_string();
            if name.is_empty() {
                None
            } else {
                Some((name, status, start))
            }
        })
        .collect()
}

fn service_running(name: &str) -> bool {
    let raw = sys::run_ps(&format!(
        "(Get-Service -Name '{}' -ErrorAction SilentlyContinue).Status",
        ps_quote(name)
    ));
    raw.trim()
        .trim_start_matches('\u{feff}')
        .eq_ignore_ascii_case("Running")
}

fn clean_windows_update(def: &CleanupDef, rep: &mut CleanupReport) {
    let states = update_service_states();
    let mut to_restart: Vec<String> = Vec::new();
    for (name, status, start) in &states {
        let disabled = start.eq_ignore_ascii_case("Disabled");
        if status.eq_ignore_ascii_case("Running") && !disabled {
            let _ = sys::run_ps(&format!(
                "Stop-Service -Name '{}' -Force -ErrorAction SilentlyContinue",
                ps_quote(name)
            ));
            to_restart.push(name.clone());
        }
    }
    // Ждём остановки служб (обычно мгновенно, но обновления могут держать файлы).
    for _ in 0..12 {
        if to_restart.iter().all(|n| !service_running(n)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    for t in resolve_targets(def.id) {
        let matched = collect_matching_files(&t, def);
        delete_files(&matched, rep);
    }
    for name in to_restart {
        let _ = sys::run_ps(&format!(
            "Start-Service -Name '{}' -ErrorAction SilentlyContinue",
            ps_quote(&name)
        ));
    }
}

pub fn clean(ids: &[&'static str], label: &str) -> CleanupReport {
    let mut rep = CleanupReport {
        ok: true,
        label: label.to_string(),
        freed_bytes: 0,
        removed: 0,
        skipped: 0,
        messages: Vec::new(),
    };
    let running = sys::running_process_names();
    for id in ids {
        let Some(def) = find_def(id) else {
            continue;
        };
        if let Some(p) = def.processes.iter().find(|p| running.contains(**p)) {
            rep.ok = false;
            // Для одиночной карточки название уже есть в подписи отчёта,
            // для группы/«всего» указываем, какой именно пункт заблокирован.
            let prefix = if ids.len() > 1 {
                format!("«{}»: ", def.title)
            } else {
                String::new()
            };
            rep.messages
                .push(format!("{}закройте {}", prefix, process_display(p)));
            continue;
        }
        match def.kind {
            Kind::WindowsUpdate => clean_windows_update(def, &mut rep),
            Kind::UwpLeftovers => {
                let dirs = resolve_targets(def.id);
                if dirs.is_empty() {
                    continue;
                }
                let _ = take_ownership(&dirs);
                for d in dirs {
                    let (bytes, _) = dir_size_files(&d);
                    match std::fs::remove_dir_all(&d) {
                        Ok(()) => {
                            rep.freed_bytes += bytes;
                            rep.removed += 1;
                        }
                        Err(_) => rep.skipped += 1,
                    }
                }
            }
            Kind::AclFiles => {
                let roots = resolve_targets(def.id);
                for root in roots {
                    let matched = collect_matching_files(&root, def);
                    if matched.is_empty() {
                        continue;
                    }
                    let mut acl_dirs: Vec<PathBuf> = Vec::new();
                    if root.is_dir() {
                        if let Ok(rd) = std::fs::read_dir(&root) {
                            for e in rd.flatten() {
                                if e.path().is_dir() {
                                    acl_dirs.push(e.path());
                                }
                            }
                        }
                    } else {
                        acl_dirs.push(root.clone());
                    }
                    let _ = take_ownership(&acl_dirs);
                    delete_files(&matched, &mut rep);
                    if root.is_dir() {
                        remove_empty_subdirs(&root);
                    }
                }
            }
            Kind::Files => {
                for t in resolve_targets(def.id) {
                    let matched = collect_matching_files(&t, def);
                    delete_files(&matched, &mut rep);
                }
            }
        }
    }
    if rep.skipped > 0 && rep.removed == 0 && rep.messages.is_empty() {
        rep.ok = false;
        rep.messages.push(format!(
            "не удалось удалить ({}) — возможно, файлы заняты",
            rep.skipped
        ));
    }
    rep
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set_age_days(path: &Path, days: u64) {
        let f = std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .expect("open for set_modified");
        let t = SystemTime::now() - Duration::from_secs(days * 86_400);
        f.set_modified(t).expect("set_modified");
    }

    #[test]
    fn wildcard_masks() {
        assert!(wildcard_match("thumbcache_96.db", "thumbcache_*.db"));
        assert!(wildcard_match("ICONCACHE_32.DB", "iconcache_*.db"));
        assert!(wildcard_match("file0001.CHK", "*.chk"));
        assert!(wildcard_match("setupact.log", "*.log"));
        assert!(wildcard_match("setuplog.txt", "setuplog.txt"));
        assert!(!wildcard_match("thumbcache_96.db.bak", "thumbcache_*.db"));
        assert!(!wildcard_match("readme.txt", "*.log"));
        assert!(wildcard_match("a.txt", "a?txt"));
    }

    #[test]
    fn bytes_are_formatted() {
        assert_eq!(fmt_bytes(0), "0 Б");
        assert_eq!(fmt_bytes(512), "512 Б");
        assert_eq!(fmt_bytes(1536), "1.50 КБ");
        assert_eq!(fmt_bytes(5 * 1024 * 1024), "5.00 МБ");
        assert_eq!(fmt_bytes(200 * 1024 * 1024), "200.0 МБ");
        assert_eq!(fmt_bytes(1536 * 1024 * 1024), "1.50 ГБ");
    }

    #[test]
    fn catalog_is_complete() {
        let mut ids = HashSet::new();
        for d in CATALOG {
            assert!(ids.insert(d.id), "дублирующийся id {}", d.id);
            assert!(!d.title.is_empty());
            assert!(!d.icon.is_empty());
        }
        let count = |g: CleanupGroup| CATALOG.iter().filter(|d| d.group == g).count();
        assert_eq!(count(CleanupGroup::Windows), 10);
        assert_eq!(count(CleanupGroup::Graphics), 2);
        assert_eq!(count(CleanupGroup::Browsers), 5);
        assert_eq!(count(CleanupGroup::Development), 4);
        assert_eq!(count(CleanupGroup::Apps), 1);
        assert_eq!(CATALOG.len(), 22);
    }

    #[test]
    fn rules_respect_mask_recursion_and_age() {
        let dir = std::env::temp_dir().join(format!(
            "myboost_cleanup_rules_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let nested = dir.join("nested");
        std::fs::create_dir_all(&nested).unwrap();
        let old_thumb = dir.join("thumbcache_1.db");
        let fresh_thumb = dir.join("thumbcache_2.db");
        let old_txt = dir.join("notes.txt");
        let nested_old = nested.join("iconcache_9.db");
        for p in [&old_thumb, &fresh_thumb, &old_txt, &nested_old] {
            std::fs::write(p, b"0123456789").unwrap();
        }
        set_age_days(&old_thumb, 30);
        set_age_days(&old_txt, 30);
        set_age_days(&nested_old, 30);

        // Маска эскизов, без вложенных папок.
        let got: Vec<PathBuf> = collect_matching_with(&dir, &["thumbcache_*.db"], 0, false)
            .into_iter()
            .map(|(p, _)| p)
            .collect();
        assert_eq!(got.len(), 2);
        assert!(got.contains(&old_thumb) && got.contains(&fresh_thumb));

        // Любые файлы старше 7 дней, рекурсивно: свежий thumbcache_2.db не попадает.
        let old: Vec<PathBuf> = collect_matching_with(&dir, &[], 7, true)
            .into_iter()
            .map(|(p, _)| p)
            .collect();
        assert_eq!(old.len(), 3);
        assert!(old.contains(&old_thumb) && old.contains(&old_txt) && old.contains(&nested_old));
        assert!(!old.contains(&fresh_thumb));

        // Удаление найденного: остаётся только свежий файл.
        let matched = collect_matching_with(&dir, &[], 7, true);
        let mut rep = CleanupReport {
            ok: true,
            label: "test".into(),
            freed_bytes: 0,
            removed: 0,
            skipped: 0,
            messages: Vec::new(),
        };
        delete_files(&matched, &mut rep);
        assert_eq!(rep.removed, 3);
        assert_eq!(rep.skipped, 0);
        assert!(!old_thumb.exists() && !old_txt.exists() && !nested_old.exists());
        assert!(fresh_thumb.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn chromium_profiles_are_resolved() {
        let base = std::env::temp_dir().join(format!(
            "myboost_cleanup_chromium_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        for sub in [
            "Default\\Cache",
            "Default\\Code Cache",
            "Profile 1\\GPUCache",
            "Crashpad\\reports",
            "NotAProfile\\Cache",
        ] {
            std::fs::create_dir_all(base.join(sub)).unwrap();
        }
        let targets = chromium_cache_targets(&base);
        let names: Vec<String> = targets
            .iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect();
        assert!(names.iter().any(|n| n.ends_with("Default\\Cache")));
        assert!(names.iter().any(|n| n.ends_with("Default\\Code Cache")));
        assert!(names.iter().any(|n| n.ends_with("Profile 1\\GPUCache")));
        assert!(names.iter().any(|n| n.ends_with("Crashpad\\reports")));
        assert!(!names.iter().any(|n| n.contains("NotAProfile")));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn acl_take_ownership_allows_delete() {
        let dir = std::env::temp_dir().join(format!(
            "myboost_cleanup_acl_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let sub = dir.join("pkg");
        std::fs::create_dir_all(&sub).unwrap();
        let file = sub.join("data.bin");
        std::fs::write(&file, b"locked").unwrap();
        // Снимаем наследование и оставляем администраторам только чтение (как в WindowsApps).
        let dir_s = dir.to_string_lossy().to_string();
        let status = std::process::Command::new("icacls.exe")
            .args([
                dir_s.as_str(),
                "/inheritance:r",
                "/grant:r",
                "*S-1-5-32-544:(OI)(CI)(RX)",
                "/T",
                "/C",
                "/Q",
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .expect("icacls");
        assert!(status.success(), "не удалось выставить тестовые ACL");
        assert!(
            std::fs::remove_file(&file).is_err(),
            "без прав на запись файл не должен удаляться"
        );
        assert!(take_ownership(&[dir.clone()]), "take_ownership вернул ошибку");
        assert!(
            std::fs::remove_file(&file).is_ok(),
            "после снятия ACL файл должен удаляться"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
