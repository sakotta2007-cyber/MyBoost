// Вкладка «Исправления»: диагностика типичных проблем Windows и их исправление.
// Рецепты взяты из BoosterX 2.4.2.4 (модуль Fixes). Опасные или лишние шаги
// заменены на более безопасные аналоги — подробности в `fix_note` и README.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use crate::sys::{self, Hive};

/// Категории (подвкладки) исправлений.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FixCategory {
    System,
    Security,
    Updates,
    Store,
    Games,
    Network,
}

impl FixCategory {
    pub const ALL: [FixCategory; 6] = [
        FixCategory::System,
        FixCategory::Security,
        FixCategory::Updates,
        FixCategory::Store,
        FixCategory::Games,
        FixCategory::Network,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FixCategory::System => "Система",
            FixCategory::Security => "Безопасность",
            FixCategory::Updates => "Обновления",
            FixCategory::Store => "Магазин",
            FixCategory::Games => "Игры",
            FixCategory::Network => "Сеть",
        }
    }

    pub fn icon(self) -> &'static str {
        use egui_phosphor::regular as r;
        match self {
            FixCategory::System => r::GEAR,
            FixCategory::Security => r::SHIELD_CHECK,
            FixCategory::Updates => r::ARROWS_CLOCKWISE,
            FixCategory::Store => r::SHOPPING_BAG,
            FixCategory::Games => r::GAME_CONTROLLER,
            FixCategory::Network => r::WIFI_HIGH,
        }
    }
}

/// Подвкладки раздела «Исправления».
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FixesTab {
    Found,
    All,
}

/// Сортировка карточек на вкладке «Исправления».
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FixSort {
    Priority,
    Name,
    Category,
    Status,
}

impl FixSort {
    pub const ALL: [FixSort; 4] = [
        FixSort::Priority,
        FixSort::Name,
        FixSort::Category,
        FixSort::Status,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FixSort::Priority => "По важности",
            FixSort::Name => "По названию",
            FixSort::Category => "По категории",
            FixSort::Status => "Сначала найденные",
        }
    }
}

fn cat_order(c: FixCategory) -> usize {
    FixCategory::ALL
        .iter()
        .position(|x| *x == c)
        .unwrap_or(usize::MAX)
}

/// Отбор и сортировка карточек для текущей подвкладки, категории и сортировки.
/// Используется в UI (`fixes_page`) и покрывается юнит-тестами.
pub fn list(
    tab: FixesTab,
    cat: Option<FixCategory>,
    sort: FixSort,
    found: &[FoundFix],
) -> Vec<&'static FixDef> {
    let mut items: Vec<&'static FixDef> = match tab {
        FixesTab::Found => found.iter().map(|f| f.def).collect(),
        FixesTab::All => FIXES.iter().collect(),
    };
    if let Some(c) = cat {
        items.retain(|d| d.category == c);
    }
    match sort {
        FixSort::Priority => items.sort_by(|a, b| {
            a.priority
                .cmp(&b.priority)
                .then_with(|| a.title.cmp(b.title))
        }),
        FixSort::Name => items.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase())),
        FixSort::Category => items.sort_by(|a, b| {
            cat_order(a.category)
                .cmp(&cat_order(b.category))
                .then_with(|| a.priority.cmp(&b.priority))
                .then_with(|| a.title.cmp(b.title))
        }),
        FixSort::Status => items.sort_by(|a, b| {
            let fa = found.iter().any(|f| f.def.id == a.id);
            let fb = found.iter().any(|f| f.def.id == b.id);
            fb.cmp(&fa)
                .then_with(|| a.priority.cmp(&b.priority))
                .then_with(|| a.title.cmp(b.title))
        }),
    }
    items
}

pub struct FixDef {
    pub id: &'static str,
    /// Код исправления в BoosterX (`WB...`).
    pub code: &'static str,
    pub category: FixCategory,
    /// Меньше — важнее (для сортировки «по важности»).
    pub priority: u8,
    pub title: &'static str,
    pub description: &'static str,
    /// Что именно сделает кнопка «Исправить» — простыми словами.
    pub fix_note: &'static str,
    /// `Some(проверка)` — исправление появляется во вкладке «Найденные», если
    /// проверка вернула детали проблемы. `None` — профилактическое исправление,
    /// доступное всегда (в «Найденные» не попадает).
    pub check: Option<fn() -> Option<String>>,
    pub apply: fn() -> Result<String, String>,
}

pub struct FoundFix {
    pub def: &'static FixDef,
    pub detail: String,
}

const SVC_BASE: &str = "SYSTEM\\CurrentControlSet\\Services\\";

fn svc_path(name: &str) -> String {
    format!("{}{}", SVC_BASE, name)
}

fn svc_exists(name: &str) -> bool {
    sys::reg_key_exists(Hive::Hklm, &svc_path(name))
}

fn svc_start(name: &str) -> Option<u32> {
    sys::reg_get_u32(Hive::Hklm, &svc_path(name), "Start")
}

fn start_label(v: Option<u32>) -> String {
    match v {
        Some(2) => "автозапуск".into(),
        Some(3) => "вручную".into(),
        Some(4) => "отключена".into(),
        Some(other) => format!("код {}", other),
        None => "не задан".into(),
    }
}

/// Меняет тип запуска существующей службы через `sc.exe config`.
fn set_svc_start(name: &str, start: u32) -> Result<(), String> {
    if !svc_exists(name) {
        return Ok(());
    }
    let word = match start {
        2 => "auto",
        3 => "demand",
        4 => "disabled",
        other => return Err(format!("неизвестный тип запуска {}", other)),
    };
    sys::run_sc(&["config", name, "start=", word]).map(|_| ())
}

fn start_svc(name: &str) {
    let _ = sys::run_sc(&["start", name]);
}

fn win_build() -> u32 {
    sys::reg_get_num(
        Hive::Hklm,
        "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion",
        "CurrentBuildNumber",
    )
    .unwrap_or(0)
}

fn system_root() -> PathBuf {
    PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()))
}

fn program_data() -> PathBuf {
    PathBuf::from(std::env::var("ProgramData").unwrap_or_else(|_| "C:\\ProgramData".into()))
}

fn local_app_data() -> PathBuf {
    PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_else(|_| {
        format!(
            "C:\\Users\\{}\\AppData\\Local",
            std::env::var("USERNAME").unwrap_or_default()
        )
    }))
}

fn hex_bytes(s: &str) -> Vec<u8> {
    let clean: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    clean
        .as_bytes()
        .chunks_exact(2)
        .filter_map(|pair| std::str::from_utf8(pair).ok().and_then(|h| u8::from_str_radix(h, 16).ok()))
        .collect()
}

/// Запуск процесса со скрытым окном и получением кода возврата и вывода.
fn run_status(program: &str, args: &[&str]) -> Result<(Option<i32>, String, String), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("{}: {}", program, e))?;
    Ok((
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    ))
}

fn tail_line(text: &str) -> String {
    text.lines()
        .rev()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .chars()
        .take(200)
        .collect()
}

fn task_exists(name: &str) -> bool {
    matches!(sys::run_hidden("schtasks.exe", &["/Query", "/TN", name]), Ok((true, _)))
}

/// Восстанавливает типы запуска службам из списка (имя, штатный Start).
fn restore_services(list: &[(&'static str, u32)]) -> (Vec<&'static str>, Vec<String>) {
    let mut changed: Vec<&'static str> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for &(name, want) in list {
        if !svc_exists(name) {
            continue;
        }
        if svc_start(name) != Some(want) {
            match set_svc_start(name, want) {
                Ok(()) => changed.push(name),
                Err(e) => errors.push(format!("{}: {}", name, e)),
            }
        }
    }
    (changed, errors)
}

/// Службы, отключение которых BoosterX помечает как ломающее Microsoft Store
/// (`allServices.json`, WillBrakeLoc = "WBMicrosoft Store").
const STORE_SERVICES: &[(&str, u32)] = &[
    ("AppReadiness", 3),
    ("AppXSvc", 3),
    ("BFE", 2),
    ("camsvc", 3),
    ("ClipSVC", 3),
    ("Dnscache", 2),
    ("InstallService", 3),
    ("LicenseManager", 3),
    ("mpssvc", 2),
    ("StorSvc", 2),
    ("TokenBroker", 3),
    ("wlidsvc", 3),
    ("wscsvc", 2),
    ("UnistoreSvc", 3),
    ("UserDataSvc", 3),
];

/// Службы, отключение которых BoosterX помечает как ломающее VPN
/// (`allServices.json`, WillBrakeLoc = "WBVPN"; исправление `WBWARP`).
const VPN_SERVICES: &[(&str, u32)] = &[
    ("BFE", 2),
    ("Dnscache", 2),
    ("IKEEXT", 3),
    ("PNRPsvc", 3),
    ("PolicyAgent", 3),
    ("RasMan", 3),
    ("SstpSvc", 3),
    ("WinHttpAutoProxySvc", 3),
];

static SCRIPT_SEQ: AtomicU32 = AtomicU32::new(0);

fn ps_escape(s: &str) -> String {
    s.replace('\'', "''")
}

/// Запускает PowerShell-скрипт от SYSTEM через временную задачу планировщика
/// и ждёт его завершения (в отличие от `sys::run_ps_as_system`, без лимита 30 с).
fn run_ps_script_as_system(
    script_text: &str,
    arg: Option<&str>,
    tag: &str,
    timeout_secs: u64,
) -> Result<String, String> {
    let root = system_root().join("Temp");
    let _ = std::fs::create_dir_all(&root);
    let n = SCRIPT_SEQ.fetch_add(1, Ordering::Relaxed);
    let base = format!("MyBoost_{}_{}_{}", tag, std::process::id(), n);
    let script_path = root.join(format!("{}.ps1", base));
    let wrapper_path = root.join(format!("{}_run.ps1", base));
    let out_path = root.join(format!("{}.out", base));
    let err_path = root.join(format!("{}.err", base));
    let done_path = root.join(format!("{}.done", base));
    let task = format!("MyBoostFix_{}_{}_{}", tag, std::process::id(), n);

    let write_bom = |path: &Path, text: &str| -> Result<(), String> {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(text.as_bytes());
        std::fs::write(path, bytes).map_err(|e| format!("не удалось записать {}: {}", path.display(), e))
    };
    write_bom(&script_path, script_text)?;

    let mut elems = vec![
        "'-NoProfile'".to_string(),
        "'-NonInteractive'".to_string(),
        "'-ExecutionPolicy'".to_string(),
        "'Bypass'".to_string(),
        "'-File'".to_string(),
        format!("'{}'", ps_escape(&script_path.to_string_lossy())),
    ];
    if let Some(a) = arg {
        elems.push(format!("'\"{}\"'", ps_escape(a)));
    }
    let wrapper = format!(
        "$ErrorActionPreference='Continue'\n\
try {{\n  \
$argList = @({elems})\n  \
$p = Start-Process -FilePath 'powershell.exe' -ArgumentList $argList -Wait -PassThru -WindowStyle Hidden -RedirectStandardOutput '{out}' -RedirectStandardError '{err}'\n  \
[IO.File]::WriteAllText('{done}', [string]$p.ExitCode)\n\
}} catch {{\n  \
[IO.File]::WriteAllText('{err}', $_.Exception.Message)\n  \
[IO.File]::WriteAllText('{done}', '-1')\n\
}}\n",
        elems = elems.join(","),
        out = ps_escape(&out_path.to_string_lossy()),
        err = ps_escape(&err_path.to_string_lossy()),
        done = ps_escape(&done_path.to_string_lossy()),
    );
    write_bom(&wrapper_path, &wrapper)?;

    let tr = format!(
        "powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File \"{}\"",
        wrapper_path.display()
    );
    let create = sys::run_hidden(
        "schtasks.exe",
        &[
            "/Create", "/TN", &task, "/TR", &tr, "/SC", "ONCE", "/ST", "23:59", "/RU", "SYSTEM",
            "/RL", "HIGHEST", "/F",
        ],
    );
    let created = matches!(&create, Ok((true, _)));
    let cleanup = |task: &str| {
        let _ = sys::run_hidden("schtasks.exe", &["/Delete", "/TN", task, "/F"]);
        let _ = std::fs::remove_file(&script_path);
        let _ = std::fs::remove_file(&wrapper_path);
        let _ = std::fs::remove_file(&out_path);
        let _ = std::fs::remove_file(&err_path);
        let _ = std::fs::remove_file(&done_path);
    };
    if !created {
        cleanup(&task);
        return Err(format!(
            "не удалось создать задачу SYSTEM: {}",
            match create {
                Ok((_, m)) if !m.is_empty() => m,
                Ok(_) => "ошибка schtasks".into(),
                Err(e) => e,
            }
        ));
    }
    let _ = sys::run_hidden("schtasks.exe", &["/Run", "/TN", &task]);

    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let mut done_code: Option<String> = None;
    while Instant::now() < deadline {
        if let Ok(code) = std::fs::read_to_string(&done_path) {
            done_code = Some(code.trim().to_string());
            break;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    let out = std::fs::read_to_string(&out_path).unwrap_or_default();
    let err = std::fs::read_to_string(&err_path).unwrap_or_default();
    cleanup(&task);

    match done_code {
        None => Err(format!(
            "скрипт не завершился за {} мин.",
            timeout_secs / 60
        )),
        Some(code) if code == "0" => Ok(out.trim().to_string()),
        Some(code) => {
            let detail = if !err.trim().is_empty() {
                tail_line(&err)
            } else {
                tail_line(&out)
            };
            Err(if detail.is_empty() {
                format!("скрипт завершился с кодом {}", code)
            } else {
                format!("скрипт завершился с кодом {}: {}", code, detail)
            })
        }
    }
}

const APPXFIXER_PS1: &str = include_str!("../assets/fixes/appxfixer.ps1");
const STORE_REPAIR_PS1: &str = include_str!("../assets/fixes/Repair-MicrosoftStore.ps1");
const DEFENDER_ENABLE_BAT: &[u8] = include_bytes!("../assets/fixes/DefenderEnable.bat");

// ---------- 1. UAC выключен в Windows 11 (не работает Drag & Drop) ----------

fn check_uac_dragdrop() -> Option<String> {
    let build = win_build();
    if build < 22000 {
        return None;
    }
    let lua = sys::reg_get_num(
        Hive::Hklm,
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System",
        "EnableLUA",
    );
    if lua == Some(0) {
        Some(format!(
            "Windows 11 (сборка {}), UAC отключён: EnableLUA = 0",
            build
        ))
    } else {
        None
    }
}

fn apply_uac_dragdrop() -> Result<String, String> {
    // В отличие от BoosterX не трогаем PromptOnSecureDesktop и ConsentPromptBehaviorAdmin:
    // они ослабляют UAC, а для Drag & Drop достаточно включить UAC и драйвер luafv.
    let policies = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System";
    sys::reg_set_u32(Hive::Hklm, policies, "EnableLUA", 1)?;
    sys::reg_set_u32(
        Hive::Hklm,
        "SYSTEM\\CurrentControlSet\\Services\\luafv",
        "Start",
        2,
    )?;
    Ok("UAC включён. Перезагрузите ПК, чтобы перетаскивание окон заработало.".into())
}

// ---------- 2. Служба ShellHWDetection отключена (не монтируются ISO) ----------

fn check_iso_mount() -> Option<String> {
    if !svc_exists("ShellHWDetection") {
        return None;
    }
    let start = svc_start("ShellHWDetection");
    if start == Some(2) {
        None
    } else {
        Some(format!("Служба ShellHWDetection: {}", start_label(start)))
    }
}

fn apply_iso_mount() -> Result<String, String> {
    set_svc_start("ShellHWDetection", 2)?;
    start_svc("ShellHWDetection");
    Ok("Служба ShellHWDetection переведена в автозапуск и запущена. Попробуйте смонтировать ISO ещё раз.".into())
}

// ---------- 3. Сломана ассоциация файлов .url ----------

fn check_url_assoc() -> Option<String> {
    let cu = sys::reg_get_str(Hive::Hkcu, "Software\\Classes\\.URL", "");
    let lm = sys::reg_get_str(Hive::Hklm, "SOFTWARE\\Classes\\.URL", "");
    let cu_ok = cu
        .as_deref()
        .map(|s| s.eq_ignore_ascii_case("InternetShortcut"))
        .unwrap_or(false);
    // Пользовательское значение в HKCU перекрывает HKLM, даже если оно неверное.
    let cu_bad = cu
        .as_deref()
        .map(|s| !s.trim().is_empty() && !cu_ok)
        .unwrap_or(false);
    let lm_ok = lm
        .as_deref()
        .map(|s| s.eq_ignore_ascii_case("InternetShortcut"))
        .unwrap_or(false);
    if cu_ok || (!cu_bad && lm_ok) {
        None
    } else {
        Some(format!(
            "Расширение .URL: HKCU = «{}», HKLM = «{}»",
            cu.unwrap_or_default(),
            lm.unwrap_or_default()
        ))
    }
}

fn apply_url_assoc() -> Result<String, String> {
    // Прямая запись в реестр вместо `assoc .URL=InternetShortcut` через cmd.exe:
    // тот же результат, но без лишнего запуска консоли.
    sys::reg_set_default_str(Hive::Hklm, "SOFTWARE\\Classes\\.URL", "InternetShortcut")?;
    if sys::reg_key_exists(Hive::Hkcu, "Software\\Classes\\.URL") {
        sys::reg_set_default_str(Hive::Hkcu, "Software\\Classes\\.URL", "InternetShortcut")?;
    }
    Ok("Ассоциация файлов .url восстановлена (InternetShortcut).".into())
}

// ---------- 4. Центр обновления Windows отключён ----------

fn check_windows_update() -> Option<String> {
    let mut issues: Vec<String> = Vec::new();
    for (name, label) in [
        ("wuauserv", "служба wuauserv"),
        ("UsoSvc", "служба UsoSvc"),
        ("WaaSMedicSvc", "служба WaaSMedicSvc"),
    ] {
        if svc_exists(name) && svc_start(name) == Some(4) {
            issues.push(format!("{} отключена", label));
        }
    }
    if sys::reg_get_num(
        Hive::Hklm,
        "SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsUpdate\\AU",
        "NoAutoUpdate",
    ) == Some(1)
    {
        issues.push("политика NoAutoUpdate = 1".into());
    }
    if issues.is_empty() {
        None
    } else {
        Some(issues.join("; "))
    }
}

fn apply_windows_update() -> Result<String, String> {
    let mut changed: Vec<&str> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    // Возвращаем штатный тип запуска только тем службам, которые были отключены.
    for (name, want) in [
        ("wuauserv", 3u32),
        ("UsoSvc", 2),
        ("WaaSMedicSvc", 3),
        ("bits", 3),
        ("cryptsvc", 2),
        ("dosvc", 2),
        ("TrustedInstaller", 3),
    ] {
        if !svc_exists(name) {
            continue;
        }
        if svc_start(name) == Some(4) {
            match set_svc_start(name, want) {
                Ok(()) => changed.push(name),
                Err(e) => errors.push(format!("{}: {}", name, e)),
            }
        }
    }

    // Убираем блокирующие политики и паузу обновлений.
    let au = "SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsUpdate\\AU";
    for v in [
        "NoAutoUpdate",
        "AUOptions",
        "AutoInstallMinorUpdates",
        "NoAutoRebootWithLoggedOnUsers",
    ] {
        let _ = sys::reg_delete_val(Hive::Hklm, au, v);
    }
    let _ = sys::reg_delete_val(
        Hive::Hklm,
        "SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsUpdate",
        "ExcludeWUDriversInQualityUpdate",
    );
    let ux = "SOFTWARE\\Microsoft\\WindowsUpdate\\UX\\Settings";
    for v in [
        "FlightSettingsMaxPauseDays",
        "PauseFeatureUpdatesStartTime",
        "PauseFeatureUpdatesEndTime",
        "PauseQualityUpdatesStartTime",
        "PauseQualityUpdatesEndTime",
        "PauseUpdatesStartTime",
        "PauseUpdatesExpiryTime",
    ] {
        let _ = sys::reg_delete_val(Hive::Hklm, ux, v);
    }

    // Включаем задачи планировщика, которые отвечают за обновления.
    let script = r#"$ErrorActionPreference='SilentlyContinue'; foreach ($p in @('\Microsoft\Windows\InstallService\*','\Microsoft\Windows\UpdateOrchestrator\*','\Microsoft\Windows\UpdateAssistant\*','\Microsoft\Windows\WaaSMedic\*','\Microsoft\Windows\WindowsUpdate\*','\Microsoft\WindowsUpdate\*','\Microsoft\Windows\WindowsUpdate\AU\*','\Microsoft\Windows\WaaSMedic\PerformRemediation')) { Get-ScheduledTask -TaskPath $p -ErrorAction SilentlyContinue | Enable-ScheduledTask -ErrorAction SilentlyContinue | Out-Null }"#;
    let _ = sys::run_ps(script);
    sys::invalidate_task_cache();

    // Запускаем основные службы (часть из них стартует по триггеру — ошибки не критичны).
    for name in ["wuauserv", "UsoSvc", "bits", "cryptsvc"] {
        if svc_exists(name) {
            start_svc(name);
        }
    }

    let mut msg = String::from(
        "Службы и политики Центра обновления Windows восстановлены, задачи планировщика включены.",
    );
    if !changed.is_empty() {
        msg.push_str(&format!(" Изменён запуск: {}.", changed.join(", ")));
    }
    if !errors.is_empty() {
        msg.push_str(&format!(" Замечания: {}.", errors.join("; ")));
    }
    Ok(msg)
}

// ---------- 5. Ночной свет не включается (CDPSvc и вспомогательные службы) ----------

fn check_night_light() -> Option<String> {
    let mut issues: Vec<String> = Vec::new();
    if svc_exists("CDPSvc") {
        let s = svc_start("CDPSvc");
        if s != Some(2) {
            issues.push(format!("служба CDPSvc: {}", start_label(s)));
        }
    }
    for s in ["NcbService", "KeyIso", "TokenBroker"] {
        if svc_exists(s) && svc_start(s) == Some(4) {
            issues.push(format!("служба {} отключена", s));
        }
    }
    if issues.is_empty() {
        None
    } else {
        Some(issues.join("; "))
    }
}

fn apply_night_light() -> Result<String, String> {
    // В отличие от BoosterX не перезаписываем бинарные ключи CloudStore
    // (bluelightreductionstate/settings): они версионнозависимы и сбрасывают
    // текущие настройки. Ограничиваемся возвратом нужных служб.
    if svc_exists("CDPSvc") {
        set_svc_start("CDPSvc", 2)?;
        start_svc("CDPSvc");
    }
    for s in ["NcbService", "KeyIso", "TokenBroker"] {
        if svc_exists(s) && svc_start(s) == Some(4) {
            let _ = set_svc_start(s, 3);
        }
    }
    // Экземпляры CDPUserSvc_* создаются на каждого пользователя.
    for sub in sys::reg_subkey_names(Hive::Hklm, "SYSTEM\\CurrentControlSet\\Services")
        .into_iter()
        .filter(|n| n.starts_with("CDPUserSvc"))
    {
        let path = svc_path(&sub);
        if sys::reg_get_u32(Hive::Hklm, &path, "Start") == Some(4) {
            let _ = sys::reg_set_u32(Hive::Hklm, &path, "Start", 2);
        }
    }
    Ok("Службы для «Ночного света» включены. Если режим не появился — перезагрузите ПК.".into())
}

// ---------- 5б. Сброс настроек ночного света (бывший WBNightLightFix2) ----------

fn apply_night_light_reset() -> Result<String, String> {
    let base = "Software\\Microsoft\\Windows\\CurrentVersion\\CloudStore\\Store\\DefaultAccount\\Current";
    let state = format!(
        "{}\\default$windows.data.bluelightreduction.bluelightreductionstate\\windows.data.bluelightreduction.bluelightreductionstate",
        base
    );
    let settings = format!(
        "{}\\default$windows.data.bluelightreduction.settings\\windows.data.bluelightreduction.settings",
        base
    );
    sys::reg_set_binary(
        Hive::Hkcu,
        &state,
        "Data",
        &hex_bytes("434201000a0201002a2a000000"),
    )?;
    sys::reg_set_binary(
        Hive::Hkcu,
        &settings,
        "Data",
        &hex_bytes("434201000a0201002a06f5adc2ac062a2b0e1543420100ca140e1500ca1e0e0700ca3200ca3c0000000000"),
    )?;
    Ok("Настройки «Ночного света» сброшены к стандартным. При необходимости перезапустите «Параметры».".into())
}

// ---------- 6. Ошибка доступа к параметрам 3D NVIDIA ----------

fn nvidia_drs_dir() -> PathBuf {
    program_data().join("NVIDIA Corporation").join("Drs")
}

fn check_nvidia_drs() -> Option<String> {
    let nv_driver =
        sys::reg_key_exists(Hive::Hklm, "SYSTEM\\CurrentControlSet\\Services\\nvlddmkm");
    let nv_api = system_root().join("System32").join("nvapi64.dll").exists();
    if !nv_driver && !nv_api {
        return None;
    }
    if nvidia_drs_dir().exists() {
        None
    } else {
        Some(format!(
            "Драйвер NVIDIA установлен, но папка {} отсутствует",
            nvidia_drs_dir().to_string_lossy()
        ))
    }
}

fn apply_nvidia_drs() -> Result<String, String> {
    // BoosterX всегда удаляет папку Drs и создаёт заново — это стирает профили
    // «Панели управления NVIDIA». Мы только создаём папку, если её нет.
    let dir: &Path = &nvidia_drs_dir();
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("не удалось создать {}: {}", dir.to_string_lossy(), e))?;
    Ok("Папка с настройками 3D NVIDIA создана.".into())
}

// ---------- 7. Отключён значок и центр безопасности Windows (WBDefenderFix) ----------

fn set_security_health_core_location() {
    let base = system_root().join("System32").join("SecurityHealth");
    if let Ok(rd) = std::fs::read_dir(&base) {
        let latest = rd
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| e.file_name().into_string().ok())
            .max();
        if let Some(v) = latest {
            let full = base.join(&v);
            let _ = sys::reg_set_str(
                Hive::Hklm,
                "SOFTWARE\\Microsoft\\Windows Security Health\\Platform",
                "CoreLocation",
                &full.to_string_lossy(),
            );
        }
    }
}

fn check_security_health() -> Option<String> {
    let mut issues: Vec<String> = Vec::new();
    if svc_exists("SecurityHealthService") {
        let s = svc_start("SecurityHealthService");
        if s != Some(2) {
            issues.push(format!("служба SecurityHealthService: {}", start_label(s)));
        }
    } else {
        issues.push("служба SecurityHealthService отсутствует".into());
    }
    let run_ok = sys::reg_get_str(
        Hive::Hklm,
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run",
        "SecurityHealth",
    )
    .map(|s| s.to_lowercase().contains("securityhealthsystray.exe"))
    .unwrap_or(false);
    if !run_ok {
        issues.push("нет автозапуска SecurityHealthSystray".into());
    }
    if issues.is_empty() {
        None
    } else {
        Some(issues.join("; "))
    }
}

fn apply_security_health() -> Result<String, String> {
    if svc_exists("SecurityHealthService") {
        set_svc_start("SecurityHealthService", 2)?;
        start_svc("SecurityHealthService");
    }
    sys::reg_set_expand_str(
        Hive::Hklm,
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run",
        "SecurityHealth",
        "%windir%\\system32\\SecurityHealthSystray.exe",
    )?;
    // Разрешаем автозапуск в «Диспетчере задач» (StartupApproved).
    let _ = sys::reg_set_binary(
        Hive::Hklm,
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run",
        "SecurityHealth",
        &[0x04, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    );
    set_security_health_core_location();
    Ok("Служба, автозапуск и значок «Безопасности Windows» восстановлены.".into())
}

// ---------- 8. Починка прав папки TEMP (WB25022503 / WB0x80070005) ----------

fn apply_temp_permissions() -> Result<String, String> {
    let target = system_root().join("Temp");
    let target_s = target.to_string_lossy().to_string();
    let mut user_sid = String::new();
    if let Ok((true, out)) = sys::run_hidden("whoami.exe", &["/user", "/fo", "csv", "/nh"]) {
        if let Some(line) = out.lines().rev().find(|l| !l.trim().is_empty()) {
            let fields: Vec<&str> = line.split(',').collect();
            if fields.len() >= 2 {
                user_sid = fields[1].trim().trim_matches('"').to_string();
            }
        }
    }
    let mut errors: Vec<String> = Vec::new();
    if let Ok((false, msg)) = sys::run_hidden("takeown.exe", &["/f", &target_s, "/r", "/d", "Y", "/a"]) {
        if !msg.trim().is_empty() {
            errors.push(format!("takeown: {}", tail_line(&msg)));
        }
    }
    let mut icacls = |args: &[&str]| {
        if let Ok((false, msg)) = sys::run_hidden("icacls.exe", args) {
            if !msg.trim().is_empty() {
                errors.push(format!("icacls {}: {}", args.get(1).copied().unwrap_or(""), tail_line(&msg)));
            }
        }
    };
    icacls(&[&target_s, "/inheritance:e", "/t", "/c"]);
    icacls(&[&target_s, "/grant", "*S-1-5-32-544:(OI)(CI)F", "/t", "/c"]);
    icacls(&[&target_s, "/grant", "*S-1-5-18:(OI)(CI)F", "/t", "/c"]);
    if !user_sid.is_empty() {
        let grant = format!("*{}:(OI)(CI)F", user_sid);
        icacls(&[&target_s, "/grant", &grant, "/t", "/c"]);
    }
    icacls(&[&target_s, "/grant", "*S-1-5-11:(OI)(CI)F", "/t", "/c"]);
    let mut msg = format!(
        "Права на {} восстановлены (Administrators, SYSTEM, Пользователь, Authenticated Users).",
        target_s
    );
    if !errors.is_empty() {
        msg.push_str(&format!(" Замечания: {}.", errors.join("; ")));
    }
    Ok(msg)
}

// ---------- 9. Проверка целостности системных файлов (WB0x80004002) ----------

fn apply_sfc_scan() -> Result<String, String> {
    let sfc = system_root().join("System32").join("sfc.exe");
    let sfc_s = sfc.to_string_lossy().to_string();
    match run_status(&sfc_s, &["/scannow"]) {
        Ok((Some(0), _, _)) => Ok(
            "Проверка SFC завершена. Если нарушения были найдены, подробности — в C:\\Windows\\Logs\\CBS\\CBS.log."
                .into(),
        ),
        Ok((code, _, _)) => Err(format!("SFC завершился с кодом {:?}", code)),
        Err(e) => Err(e),
    }
}

// ---------- 10. WSL / Hyper-V (WBWSL3) ----------

fn apply_wsl3() -> Result<String, String> {
    let features = [
        "VirtualMachinePlatform",
        "Microsoft-Windows-Subsystem-Linux",
        "Microsoft-Hyper-V-All",
        "Microsoft-Hyper-V",
        "Microsoft-Hyper-V-Tools-All",
        "Microsoft-Hyper-V-Management-PowerShell",
        "Microsoft-Hyper-V-Hypervisor",
        "Microsoft-Hyper-V-Services",
        "Microsoft-Hyper-V-Management-Clients",
        "HostGuardian",
    ];
    let mut unavailable: Vec<String> = Vec::new();
    for f in features {
        let arg = format!("/FeatureName:{}", f);
        match sys::run_hidden(
            "dism.exe",
            &["/Online", "/Enable-Feature", &arg, "/NoRestart"],
        ) {
            Ok((true, _)) => {}
            Ok((false, out)) => {
                let tail = tail_line(&out);
                // 0x800f080c — компонент отсутствует в данной редакции Windows.
                if tail.contains("0x800f080c") {
                    continue;
                }
                unavailable.push(format!("{}", f));
            }
            Err(e) => unavailable.push(format!("{}: {}", f, e)),
        }
    }
    // Как и BoosterX (PnpUtils), включаем виртуальные устройства Hyper-V/WSL.
    let _ = sys::run_ps(
        r#"$ErrorActionPreference='SilentlyContinue'; Get-PnpDevice | Where-Object { $_.InstanceId -match '^ROOT\\(CompositeBus|umbus|vdrvroot|NdisVirtualBus)' } | Enable-PnpDevice -Confirm:$false | Out-Null"#,
    );
    if unavailable.is_empty() {
        Ok("Компоненты WSL и Hyper-V включены. Нужна перезагрузка ПК.".into())
    } else {
        Ok(format!(
            "Компоненты WSL и Hyper-V включены (недоступны в этой редакции: {}). Нужна перезагрузка ПК.",
            unavailable.join(", ")
        ))
    }
}

// ---------- 11. Восстановление удалённого рабочего стола (WBMSTSC) ----------

fn apply_mstsc() -> Result<String, String> {
    // BoosterX (WBMSTSC) пытается включить компонент DISM
    // "Microsoft-RemoteDesktopConnection", но на Windows 10/11 Client такого
    // компонента нет (DISM возвращает 0x800f080c). Включаем RDP штатным для
    // клиентских Windows способом: fDenyTSConnections = 0 + службы RDP.
    sys::reg_set_u32(
        Hive::Hklm,
        "SYSTEM\\CurrentControlSet\\Control\\Terminal Server",
        "fDenyTSConnections",
        0,
    )?;
    let mut notes: Vec<String> = Vec::new();
    for svc in ["RDPDR", "TermService", "UmRdpService"] {
        if svc_exists(svc) {
            if let Err(e) = set_svc_start(svc, 3) {
                notes.push(format!("{}: {}", svc, e));
            }
        }
    }
    for svc in ["TermService", "UmRdpService"] {
        if svc_exists(svc) {
            start_svc(svc);
        }
    }
    if notes.is_empty() {
        Ok("Удалённый рабочий стол включён: fDenyTSConnections = 0, службы RDPDR/TermService/UmRdpService переведены в ручной запуск и запущены.".into())
    } else {
        Ok(format!(
            "Удалённый рабочий стол включён (fDenyTSConnections = 0), замечания: {}.",
            notes.join("; ")
        ))
    }
}

// ---------- 12. Устройства Bluetooth Hands-Free (WBBluetoothHandsFree) ----------

const BT_FILTER: &str = r#"Name LIKE '%Hands-Free%' OR Name LIKE '%Handsfree%'"#;

fn check_bluetooth_handsfree() -> Option<String> {
    let script = format!(
        "Get-CimInstance Win32_PnPEntity -Filter \"{}\" | Select-Object -ExpandProperty Name",
        BT_FILTER
    );
    let out = sys::run_ps(&script);
    let names: Vec<String> = out
        .lines()
        .map(|l| l.trim().trim_start_matches('\u{feff}').trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    if names.is_empty() {
        None
    } else {
        Some(format!("Найдены устройства Hands-Free: {}", names.join(", ")))
    }
}

fn apply_bluetooth_handsfree() -> Result<String, String> {
    let script = format!(
        "$ErrorActionPreference='SilentlyContinue'; Get-CimInstance Win32_PnPEntity -Filter \"{}\" | ForEach-Object {{ Invoke-CimMethod -InputObject $_ -MethodName Disable -ErrorAction SilentlyContinue | Out-Null }}",
        BT_FILTER
    );
    let _ = sys::run_ps(&script);
    Ok("Устройства «Hands-Free» отключены.".into())
}

// ---------- 13. Vanguard / Valorant: CFG для vgc.exe ----------

const VANGUARD_MITIGATION: &str = "000000000001000000000000000000000000000000000000";
const VANGUARD_MITIGATION_AUDIT: &str = "000000000000000000000000000000000000000000000000";

fn vanguard_installed() -> bool {
    svc_exists("vgc") || svc_exists("vgk")
}

fn vanguard_ifeo() -> &'static str {
    "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Image File Execution Options\\vgc.exe"
}

fn check_vanguard_cfg() -> Option<String> {
    if !vanguard_installed() {
        return None;
    }
    let expected = hex_bytes(VANGUARD_MITIGATION);
    let cur = sys::reg_get_binary(Hive::Hklm, vanguard_ifeo(), "MitigationOptions");
    let eaf = sys::reg_get_str(Hive::Hklm, vanguard_ifeo(), "EAFModules");
    if cur.as_deref() == Some(expected.as_slice()) && eaf.as_deref() == Some("") {
        None
    } else {
        Some("Vanguard установлен, но для vgc.exe не прописаны параметры CFG (MitigationOptions/EAFModules)".into())
    }
}

fn apply_vanguard_cfg() -> Result<String, String> {
    let key = vanguard_ifeo();
    sys::reg_set_binary(Hive::Hklm, key, "MitigationOptions", &hex_bytes(VANGUARD_MITIGATION))?;
    sys::reg_set_binary(
        Hive::Hklm,
        key,
        "MitigationAuditOptions",
        &hex_bytes(VANGUARD_MITIGATION_AUDIT),
    )?;
    sys::reg_set_str(Hive::Hklm, key, "EAFModules", "")?;
    Ok("Для vgc.exe включены параметры CFG. Перезапустите игру или перезагрузите ПК.".into())
}

// ---------- 14. VBS/HVCI для EAC (WBPatchedWindowsLoaderEAC) ----------

fn apply_eac_vbs() -> Result<String, String> {
    sys::reg_set_u32(
        Hive::Hklm,
        "SYSTEM\\CurrentControlSet\\Control\\DeviceGuard",
        "EnableVirtualizationBasedSecurity",
        1,
    )?;
    sys::reg_set_u32(
        Hive::Hklm,
        "SYSTEM\\CurrentControlSet\\Control\\DeviceGuard\\Scenarios\\HypervisorEnforcedCodeIntegrity",
        "Enabled",
        1,
    )?;
    Ok("Включены VBS и HVCI (проверка целостности кода гипервизором). Нужна перезагрузка ПК.".into())
}

// ---------- 15. Автозапуск BlueStacks (WBBlueStacks) ----------

const BLUESTACKS_RUN_NAME: &str = "electron.app.BlueStacks Services";
const BLUESTACKS_TASK: &str = "\\BlueStacksHelper_nxt";

fn bluestacks_exe() -> PathBuf {
    local_app_data()
        .join("Programs")
        .join("bluestacks-services")
        .join("BlueStacksServices.exe")
}

fn check_bluestacks() -> Option<String> {
    let exe = bluestacks_exe();
    if !exe.exists() && !task_exists(BLUESTACKS_TASK) && !task_exists("BlueStacksHelper_nxt") {
        return None;
    }
    let mut issues: Vec<String> = Vec::new();
    if sys::reg_get_str(
        Hive::Hkcu,
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run\\Disabled",
        BLUESTACKS_RUN_NAME,
    )
    .is_some()
    {
        issues.push("запись перенесена в Run\\Disabled".into());
    }
    let run_ok = sys::reg_get_str(
        Hive::Hkcu,
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run",
        BLUESTACKS_RUN_NAME,
    )
    .map(|s| s.to_lowercase().contains("bluestacks"))
    .unwrap_or(false);
    if !run_ok {
        issues.push("нет записи в Run".into());
    }
    if sys::task_disabled(BLUESTACKS_TASK) == Some(true) {
        issues.push("задача BlueStacksHelper_nxt отключена".into());
    }
    if issues.is_empty() {
        None
    } else {
        Some(format!("BlueStacks Services: {}", issues.join(", ")))
    }
}

fn apply_bluestacks() -> Result<String, String> {
    let exe = bluestacks_exe();
    if !exe.exists() {
        return Err(format!(
            "не найден {}",
            exe.to_string_lossy()
        ));
    }
    let _ = sys::reg_delete_val(
        Hive::Hkcu,
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run\\Disabled",
        BLUESTACKS_RUN_NAME,
    );
    sys::reg_set_str(
        Hive::Hkcu,
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run",
        BLUESTACKS_RUN_NAME,
        &format!("{} --hidden", exe.to_string_lossy()),
    )?;
    for tn in ["BlueStacksHelper_nxt", BLUESTACKS_TASK] {
        let _ = sys::run_hidden("schtasks.exe", &["/Change", "/TN", tn, "/Enable"]);
    }
    sys::invalidate_task_cache();
    Ok("Автозапуск BlueStacks Services восстановлен.".into())
}

// ---------- 16. Починка прав WindowsApps / AppX (WBAppxIncorrect) ----------

fn apply_appx_fix() -> Result<String, String> {
    let local = local_app_data();
    let local_s = local.to_string_lossy().to_string();
    let out = run_ps_script_as_system(APPXFIXER_PS1, Some(&local_s), "appxfix", 900)?;
    let tail = tail_line(&out);
    if tail.is_empty() {
        Ok("Права WindowsApps и AppData\\Packages восстановлены (скрипт выполнен от SYSTEM).".into())
    } else {
        Ok(format!("Права WindowsApps и AppData\\Packages восстановлены. {}", tail))
    }
}

// ---------- 17. Полная починка Microsoft Store (WBMicrosoftStoreFullRepair) ----------

fn apply_store_full_repair() -> Result<String, String> {
    let root = system_root().join("Temp");
    let _ = std::fs::create_dir_all(&root);
    let n = SCRIPT_SEQ.fetch_add(1, Ordering::Relaxed);
    let path = root.join(format!("MyBoost_store_repair_{}_{}.ps1", std::process::id(), n));
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(STORE_REPAIR_PS1.as_bytes());
    std::fs::write(&path, bytes)
        .map_err(|e| format!("не удалось записать скрипт починки Магазина: {}", e))?;
    let path_s = path.to_string_lossy().to_string();
    let res = run_status(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            &path_s,
            "-DeepRepair",
            "-SkipLaunchCheck",
            "-NoElevation",
        ],
    );
    let _ = std::fs::remove_file(&path);
    match res {
        Ok((Some(0), out, _)) => {
            let tail = tail_line(&out);
            if tail.is_empty() {
                Ok("Полная починка Microsoft Store завершена.".into())
            } else {
                Ok(tail)
            }
        }
        Ok((Some(3010), _, _)) => {
            Ok("Microsoft Store восстановлен. Для завершения нужна перезагрузка ПК.".into())
        }
        Ok((code, out, err)) => {
            let detail = if !err.trim().is_empty() {
                tail_line(&err)
            } else {
                tail_line(&out)
            };
            Err(if detail.is_empty() {
                format!("Repair-MicrosoftStore.ps1 завершился с кодом {:?}", code)
            } else {
                format!("Repair-MicrosoftStore.ps1: {}", detail)
            })
        }
        Err(e) => Err(e),
    }
}

// ---------- 18. Установка/сброс Microsoft Store + службы Магазина ----------

fn check_store_services() -> Option<String> {
    let mut off: Vec<&str> = Vec::new();
    for &(name, _) in STORE_SERVICES {
        if svc_exists(name) && svc_start(name) == Some(4) {
            off.push(name);
        }
    }
    if off.is_empty() {
        None
    } else {
        Some(format!("Отключены службы Магазина: {}", off.join(", ")))
    }
}

fn apply_store_install() -> Result<String, String> {
    let (changed, errors) = restore_services(STORE_SERVICES);
    // BoosterX перед WSReset -i запускает Updates/enable.bat; используем безопасное восстановление.
    let _ = apply_windows_update();
    let wsreset = system_root().join("System32").join("WSReset.exe");
    if !wsreset.exists() {
        return Err("WSReset.exe не найден".into());
    }
    let ws_s = wsreset.to_string_lossy().to_string();
    let res = run_status(&ws_s, &["-i"]);
    let mut msg = String::from("Службы Магазина восстановлены, запущен WSReset -i (сброс и переустановка Магазина).");
    if !changed.is_empty() {
        msg.push_str(&format!(" Включены службы: {}.", changed.join(", ")));
    }
    if !errors.is_empty() {
        msg.push_str(&format!(" Замечания: {}.", errors.join("; ")));
    }
    match res {
        Ok((Some(0), _, _)) => Ok(msg),
        Ok((code, _, _)) => Ok(format!("{} WSReset завершился с кодом {:?}.", msg, code)),
        Err(e) => Ok(format!("{} WSReset не запустился: {}.", msg, e)),
    }
}

// ---------- 19. Восстановление Защитника Windows (WBDefender) ----------

fn check_defender_restore() -> Option<String> {
    let mut issues: Vec<String> = Vec::new();
    if sys::reg_get_num(
        Hive::Hklm,
        "SOFTWARE\\Policies\\Microsoft\\Windows Defender",
        "DisableAntiSpyware",
    ) == Some(1)
    {
        issues.push("политика DisableAntiSpyware = 1".into());
    }
    if sys::reg_get_num(
        Hive::Hklm,
        "SOFTWARE\\Policies\\Microsoft\\Windows Defender\\Real-Time Protection",
        "DisableRealtimeMonitoring",
    ) == Some(1)
    {
        issues.push("политика DisableRealtimeMonitoring = 1".into());
    }
    if svc_exists("WinDefend") && svc_start("WinDefend") == Some(4) {
        issues.push("служба WinDefend отключена".into());
    }
    if issues.is_empty() {
        None
    } else {
        Some(issues.join("; "))
    }
}

fn apply_defender_restore() -> Result<String, String> {
    let root = system_root().join("Temp");
    let _ = std::fs::create_dir_all(&root);
    let n = SCRIPT_SEQ.fetch_add(1, Ordering::Relaxed);
    let path = root.join(format!("MyBoost_defender_enable_{}_{}.bat", std::process::id(), n));
    std::fs::write(&path, DEFENDER_ENABLE_BAT)
        .map_err(|e| format!("не удалось записать DefenderEnable.bat: {}", e))?;
    let path_s = path.to_string_lossy().to_string();
    let res = run_status("cmd.exe", &["/d", "/c", &path_s]);
    let _ = std::fs::remove_file(&path);
    set_security_health_core_location();
    sys::invalidate_task_cache();
    match res {
        Ok((Some(0), _, _)) => Ok(
            "Защитник Windows включён: политики сняты, службы и задачи восстановлены. Перезагрузите ПК."
                .into(),
        ),
        Ok((code, _, _)) => Ok(format!(
            "Скрипт включения Защитника выполнен (код {:?}); часть изменений могла быть заблокирована защитой от подмены. Перезагрузите ПК.",
            code
        )),
        Err(e) => Err(e),
    }
}

// ---------- 20. Службы VPN (WBWARP) ----------

fn check_vpn_services() -> Option<String> {
    let mut off: Vec<&str> = Vec::new();
    for &(name, _) in VPN_SERVICES {
        if svc_exists(name) && svc_start(name) == Some(4) {
            off.push(name);
        }
    }
    if off.is_empty() {
        None
    } else {
        Some(format!(
            "Отключены службы, нужные для VPN: {}",
            off.join(", ")
        ))
    }
}

fn apply_vpn_services() -> Result<String, String> {
    let (changed, errors) = restore_services(VPN_SERVICES);
    for &(name, want) in VPN_SERVICES {
        if want == 2 && svc_exists(name) {
            start_svc(name);
        }
    }
    let mut msg = String::from("Службы для VPN восстановлены.");
    if !changed.is_empty() {
        msg.push_str(&format!(" Включены: {}.", changed.join(", ")));
    }
    if !errors.is_empty() {
        msg.push_str(&format!(" Замечания: {}.", errors.join("; ")));
    }
    Ok(msg)
}

// ---------- Каталог ----------

pub const FIXES: &[FixDef] = &[
    FixDef {
        id: "windows_update",
        code: "WBUpdatesFull",
        category: FixCategory::Updates,
        priority: 1,
        title: "Центр обновления Windows отключён",
        description: "Службы обновлений отключены или включена политика NoAutoUpdate — Windows не может проверять и устанавливать обновления.",
        fix_note: "Возвращаем штатный запуск отключённым службам, убираем блокирующие политики и паузу, включаем задачи планировщика и запускаем службы. Без переименования системных DLL и сброса сети.",
        check: Some(check_windows_update),
        apply: apply_windows_update,
    },
    FixDef {
        id: "defender_restore",
        code: "WBDefender",
        category: FixCategory::Security,
        priority: 1,
        title: "Защитник Windows отключён",
        description: "Включены политики DisableAntiSpyware / DisableRealtimeMonitoring или служба WinDefend отключена — защита в реальном времени не работает.",
        fix_note: "Запускаем скрипт BoosterX Defender/enable.bat (снимает политики, возвращает службы, задачи и настройки PolicyManager) и прописываем CoreLocation для SecurityHealth.",
        check: Some(check_defender_restore),
        apply: apply_defender_restore,
    },
    FixDef {
        id: "security_health",
        code: "WBDefenderFix",
        category: FixCategory::Security,
        priority: 2,
        title: "Отключён значок и центр безопасности Windows",
        description: "Служба SecurityHealthService отключена или убрана из автозапуска — не открывается «Безопасность Windows» и пропал значок щита в трее.",
        fix_note: "Возвращаем службе SecurityHealthService автозапуск и запускаем её, восстанавливаем запись в Run и разрешение в StartupApproved, при наличии папки SecurityHealth прописываем CoreLocation.",
        check: Some(check_security_health),
        apply: apply_security_health,
    },
    FixDef {
        id: "uac_dragdrop",
        code: "WBWindows11DragAndDrop",
        category: FixCategory::Security,
        priority: 2,
        title: "В Windows 11 не работает перетаскивание (Drag & Drop)",
        description: "UAC отключён (EnableLUA = 0). В Windows 11 из-за этого окна не принимают файлы, перетащенные мышью.",
        fix_note: "Включаем UAC (EnableLUA = 1) и драйвер luafv (Start = 2). Настройки UAC не ослабляем.",
        check: Some(check_uac_dragdrop),
        apply: apply_uac_dragdrop,
    },
    FixDef {
        id: "iso_mount",
        code: "WBISOMounting",
        category: FixCategory::System,
        priority: 2,
        title: "Не монтируются ISO-образы и виртуальные диски",
        description: "Служба ShellHWDetection (обнаружение оборудования оболочки) отключена или переведена в ручной режим.",
        fix_note: "Переводим службу ShellHWDetection в автозапуск (Start = 2) и запускаем её.",
        check: Some(check_iso_mount),
        apply: apply_iso_mount,
    },
    FixDef {
        id: "url_assoc",
        code: "WBInternetShortCut",
        category: FixCategory::System,
        priority: 2,
        title: "Не открываются интернет-ярлыки (.url)",
        description: "Нарушена ассоциация файлов .url — Windows не знает, что их должен открывать InternetShortcut.",
        fix_note: "Прописываем для расширения .URL значение по умолчанию «InternetShortcut» напрямую в реестр.",
        check: Some(check_url_assoc),
        apply: apply_url_assoc,
    },
    FixDef {
        id: "night_light",
        code: "WBNightLightFix",
        category: FixCategory::System,
        priority: 2,
        title: "Не включается «Ночной свет»",
        description: "Служба CDPSvc не в автозапуске или вспомогательные службы (NcbService, KeyIso, TokenBroker) отключены — Windows не может применить режим ночного света.",
        fix_note: "Включаем автозапуск CDPSvc и запускаем её, отключённые вспомогательные службы переводим в ручной запуск. Настройки «Ночного света» не сбрасываем.",
        check: Some(check_night_light),
        apply: apply_night_light,
    },
    FixDef {
        id: "bluetooth_handsfree",
        code: "WBBluetoothHandsFree",
        category: FixCategory::System,
        priority: 2,
        title: "Устройства Bluetooth «Hands-Free» мешают звуку",
        description: "В системе найдены PnP-устройства с именем «Hands-Free» / «Handsfree» — они создают лишнее аудиоустройство и могут перехватывать звук.",
        fix_note: "Отключаем найденные устройства «Hands-Free» через WMI (как в BoosterX).",
        check: Some(check_bluetooth_handsfree),
        apply: apply_bluetooth_handsfree,
    },
    FixDef {
        id: "nvidia_drs",
        code: "WBNvidia3DAccessError",
        category: FixCategory::System,
        priority: 3,
        title: "Ошибка доступа к параметрам 3D NVIDIA",
        description: "Драйвер NVIDIA установлен, но папка с настройками 3D (ProgramData\\NVIDIA Corporation\\Drs) отсутствует — панель NVIDIA не может сохранить параметры.",
        fix_note: "Создаём папку Drs, только если её нет. Существующие профили NVIDIA не удаляем.",
        check: Some(check_nvidia_drs),
        apply: apply_nvidia_drs,
    },
    FixDef {
        id: "temp_permissions",
        code: "WB25022503 / WB0x80070005",
        category: FixCategory::System,
        priority: 3,
        title: "Починить права папки TEMP",
        description: "Ошибки установки/распаковки из-за поломанных прав на C:\\Windows\\Temp (BoosterX показывает это как два одинаковых исправления FixTemp.bat).",
        fix_note: "Как FixTemp.bat: takeown и icacls возвращают полные права Administrators, SYSTEM, текущему пользователю и Authenticated Users.",
        check: None,
        apply: apply_temp_permissions,
    },
    FixDef {
        id: "store_services",
        code: "WBMicrosoftStoreInstall",
        category: FixCategory::Store,
        priority: 2,
        title: "Службы Microsoft Store отключены",
        description: "Отключены службы, без которых не работает Магазин (StorSvc, InstallService, ClipSVC, AppXSvc и др.).",
        fix_note: "Возвращаем штатный запуск службам Магазина, безопасно восстанавливаем Центр обновления и запускаем WSReset.exe -i (сброс/переустановка Магазина).",
        check: Some(check_store_services),
        apply: apply_store_install,
    },
    FixDef {
        id: "store_full_repair",
        code: "WBMicrosoftStoreFullRepair",
        category: FixCategory::Store,
        priority: 2,
        title: "Полная починка Microsoft Store",
        description: "Магазин не запускается, зависает или повреждён — требуется глубокая починка пакетов и зависимостей.",
        fix_note: "Запускаем встроенный скрипт BoosterX Repair-MicrosoftStore.ps1 с параметрами -DeepRepair -SkipLaunchCheck -NoElevation (может занять несколько минут).",
        check: None,
        apply: apply_store_full_repair,
    },
    FixDef {
        id: "store_install",
        code: "WBMicrosoftStoreInstall",
        category: FixCategory::Store,
        priority: 3,
        title: "Установка / сброс Microsoft Store",
        description: "Магазин удалён или нужно сбросить его состояние (WSReset -i).",
        fix_note: "Восстанавливаем службы Магазина и Центр обновления, затем запускаем WSReset.exe -i.",
        check: None,
        apply: apply_store_install,
    },
    FixDef {
        id: "appx_fix",
        code: "WBAppxIncorrect",
        category: FixCategory::Store,
        priority: 3,
        title: "Починка прав WindowsApps / AppX",
        description: "Приложения из Магазина не запускаются или не устанавливаются из-за сломанных прав на C:\\Program Files\\WindowsApps и AppData\\Packages.",
        fix_note: "Запускаем встроенный скрипт BoosterX appxfixer.ps1 от имени SYSTEM (сначала делает резервную копию прав через icacls /save; может занять несколько минут).",
        check: None,
        apply: apply_appx_fix,
    },
    FixDef {
        id: "vpn_services",
        code: "WBWARP",
        category: FixCategory::Network,
        priority: 3,
        title: "Не работают VPN / интернет-подключения",
        description: "Отключены службы, нужные для VPN и сетевых подключений (BFE, IKEEXT, RasMan, SstpSvc, PolicyAgent, WinHttpAutoProxySvc и др.).",
        fix_note: "Возвращаем штатный тип запуска службам из списка BoosterX (WillBrakeLoc = WBVPN) и запускаем автоматические.",
        check: Some(check_vpn_services),
        apply: apply_vpn_services,
    },
    FixDef {
        id: "vanguard_cfg",
        code: "Vanguard requires CFG enabled (Valorant)",
        category: FixCategory::Games,
        priority: 2,
        title: "Valorant / Vanguard: требуется CFG",
        description: "Vanguard установлен, но для vgc.exe не прописаны параметры управления потоком (CFG) — игра не запускается.",
        fix_note: "Прописываем в Image File Execution Options для vgc.exe значения MitigationOptions, MitigationAuditOptions и EAFModules (как в BoosterX).",
        check: Some(check_vanguard_cfg),
        apply: apply_vanguard_cfg,
    },
    FixDef {
        id: "bluestacks_autostart",
        code: "WBBlueStacks",
        category: FixCategory::Games,
        priority: 3,
        title: "BlueStacks Services не запускается автоматически",
        description: "Автозапуск BlueStacks Services отключён (запись убрана в Run\\Disabled или задача BlueStacksHelper_nxt отключена).",
        fix_note: "Удаляем запись из Run\\Disabled, возвращаем BlueStacks Services в Run с ключом --hidden и включаем задачу BlueStacksHelper_nxt.",
        check: Some(check_bluestacks),
        apply: apply_bluestacks,
    },
    FixDef {
        id: "wsl3",
        code: "WBWSL3",
        category: FixCategory::Games,
        priority: 3,
        title: "Включить WSL и Hyper-V",
        description: "Нужны WSL, виртуальная машина Windows или Hyper-V (например, для WSL2/эмуляторов), но компоненты Windows отключены.",
        fix_note: "Через DISM включаем VirtualMachinePlatform, Microsoft-Windows-Subsystem-Linux, Hyper-V и HostGuardian, затем включаем виртуальные устройства (CompositeBus, umbus, vdrvroot, NdisVirtualBus). Нужна перезагрузка.",
        check: None,
        apply: apply_wsl3,
    },
    FixDef {
        id: "eac_vbs",
        code: "WBPatchedWindowsLoaderEAC",
        category: FixCategory::Security,
        priority: 4,
        title: "Включить VBS и HVCI (для EAC-игр)",
        description: "Игры с Easy Anti-Cheat на «пропатченном» Windows Loader требуют включённой виртуализации безопасности (VBS) и целостности кода (HVCI).",
        fix_note: "Включаем EnableVirtualizationBasedSecurity = 1 и HypervisorEnforcedCodeIntegrity\\Enabled = 1. Нужна перезагрузка.",
        check: None,
        apply: apply_eac_vbs,
    },
    FixDef {
        id: "mstsc",
        code: "WBMSTSC",
        category: FixCategory::Network,
        priority: 4,
        title: "Восстановить удалённый рабочий стол (RDP)",
        description: "Удалённый рабочий стол запрещён политикой fDenyTSConnections или службы RDP отключены.",
        fix_note: "Ставим fDenyTSConnections = 0 (разрешаем RDP), возвращаем службам RDPDR, TermService, UmRdpService ручной запуск и запускаем TermService/UmRdpService. Без DISM-компонента, которого нет в Windows 10/11 Client.",
        check: None,
        apply: apply_mstsc,
    },
    FixDef {
        id: "sfc_scan",
        code: "WB0x80004002",
        category: FixCategory::System,
        priority: 4,
        title: "Проверка целостности системных файлов (SFC)",
        description: "Ошибки Windows, повреждённые системные файлы, сбои после обновлений.",
        fix_note: "Запускаем sfc.exe /scannow (может занять 5–15 минут; окно скрыто, результат появится в тосте).",
        check: None,
        apply: apply_sfc_scan,
    },
    FixDef {
        id: "night_light_reset",
        code: "WBNightLightFix2",
        category: FixCategory::System,
        priority: 5,
        title: "Сбросить настройки «Ночного света»",
        description: "«Ночной свет» включён, но не меняет экран / зависло состояние режима.",
        fix_note: "Записываем стандартные значения BlueLightDefault.bat в CloudStore (сбрасывает текущие настройки ночного света к значениям по умолчанию).",
        check: None,
        apply: apply_night_light_reset,
    },
];

pub fn scan() -> Vec<FoundFix> {
    FIXES
        .iter()
        .filter_map(|def| {
            let check = def.check?;
            check().map(|detail| FoundFix { def, detail })
        })
        .collect()
}

pub fn find(id: &str) -> Option<&'static FixDef> {
    FIXES.iter().find(|f| f.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_ids_unique_and_scan_runs() {
        let mut seen = std::collections::HashSet::new();
        for f in FIXES {
            assert!(seen.insert(f.id), "повторяется id {}", f.id);
            assert!(!f.title.is_empty() && !f.description.is_empty() && !f.fix_note.is_empty());
            assert!(FixCategory::ALL.contains(&f.category));
            assert!(find(f.id).is_some());
            println!(
                "{} [{}, приоритет {}] проверка={} — {}",
                f.id,
                f.category.label(),
                f.priority,
                if f.check.is_some() { "да" } else { "нет" },
                f.title
            );
        }
        for cat in FixCategory::ALL {
            assert!(!cat.label().is_empty() && !cat.icon().is_empty());
        }
        let found = scan();
        for f in &found {
            println!("найдено: {} — {}", f.def.id, f.detail);
        }
    }

    #[test]
    fn helpers_work() {
        assert_eq!(hex_bytes("0000000000010000").len(), 8);
        assert_eq!(hex_bytes("00aB").as_slice(), &[0x00, 0xAB]);
        assert_eq!(hex_bytes("").len(), 0);
        assert_eq!(start_label(Some(2)), "автозапуск");
        assert_eq!(start_label(Some(3)), "вручную");
        assert_eq!(start_label(Some(4)), "отключена");
        assert_eq!(start_label(Some(9)), "код 9");
        assert_eq!(start_label(None), "не задан");
        // Все ассеты встроены и не пустые.
        assert!(APPXFIXER_PS1.len() > 1000);
        assert!(STORE_REPAIR_PS1.len() > 10000);
        assert!(DEFENDER_ENABLE_BAT.len() > 10000);
    }

    /// Проверка записи REG_BINARY/REG_SZ на изолированном ключе IFEO vgc.exe:
    /// выполняется только если Vanguard не установлен и ключа ещё нет; после
    /// проверки ключ удаляется.
    #[test]
    fn vanguard_cfg_roundtrip_when_safe() {
        if vanguard_installed() || sys::reg_key_exists(Hive::Hklm, vanguard_ifeo()) {
            return;
        }
        apply_vanguard_cfg().expect("apply_vanguard_cfg");
        assert_eq!(
            sys::reg_get_binary(Hive::Hklm, vanguard_ifeo(), "MitigationOptions").as_deref(),
            Some(hex_bytes(VANGUARD_MITIGATION).as_slice())
        );
        assert_eq!(
            sys::reg_get_str(Hive::Hklm, vanguard_ifeo(), "EAFModules").as_deref(),
            Some("")
        );
        sys::reg_delete_key_all(Hive::Hklm, vanguard_ifeo()).expect("cleanup vgc IFEO");
        assert!(!sys::reg_key_exists(Hive::Hklm, vanguard_ifeo()));
    }

    #[test]
    fn filtering_and_sorting_work() {
        let found = scan();
        // «Все» без фильтра — весь каталог.
        let all = list(FixesTab::All, None, FixSort::Priority, &found);
        assert_eq!(all.len(), FIXES.len());
        for w in all.windows(2) {
            assert!(w[0].priority <= w[1].priority, "сортировка по важности нарушена");
        }
        // Фильтр по каждой категории.
        for cat in FixCategory::ALL {
            let part = list(FixesTab::All, Some(cat), FixSort::Priority, &found);
            assert!(part.iter().all(|d| d.category == cat));
            assert_eq!(
                part.len(),
                FIXES.iter().filter(|d| d.category == cat).count()
            );
        }
        // По названию — алфавитный порядок.
        let by_name = list(FixesTab::All, None, FixSort::Name, &found);
        for w in by_name.windows(2) {
            assert!(w[0].title.to_lowercase() <= w[1].title.to_lowercase());
        }
        // По категории — неубывание номера категории.
        let by_cat = list(FixesTab::All, None, FixSort::Category, &found);
        for w in by_cat.windows(2) {
            assert!(cat_order(w[0].category) <= cat_order(w[1].category));
        }
        // «Найденные» — только найденные, пустой список при отсутствии находок.
        let found_only = list(FixesTab::Found, None, FixSort::Priority, &found);
        assert_eq!(found_only.len(), found.len());
        assert!(found_only.iter().all(|d| found.iter().any(|f| f.def.id == d.id)));
        assert!(list(FixesTab::Found, None, FixSort::Priority, &[]).is_empty());
        // «Сначала найденные»: если что-то найдено, первый элемент — найденный.
        if !found.is_empty() {
            let by_status = list(FixesTab::All, None, FixSort::Status, &found);
            assert!(found.iter().any(|f| f.def.id == by_status[0].id));
            // Последний элемент при неполном покрытии не найден (если есть ненайденные).
            if found.len() < FIXES.len() {
                let last = by_status.last().unwrap();
                assert!(!found.iter().any(|f| f.def.id == last.id));
            }
        }
        // Синтетическая находка для проверки сортировки независимо от системы.
        let target = &FIXES[FIXES.len() - 1];
        let fake = vec![FoundFix {
            def: target,
            detail: "тест".into(),
        }];
        let by_status = list(FixesTab::All, None, FixSort::Status, &fake);
        assert_eq!(by_status[0].id, target.id);
        assert_eq!(by_status.len(), FIXES.len());
    }

    /// Проверка запуска PowerShell от SYSTEM через временную задачу (тот же
    /// механизм, которым запускается appxfixer.ps1) — только под администратором.
    #[test]
    fn system_script_runner_works() {
        if !sys::is_elevated() {
            println!("пропущено: нет прав администратора");
            return;
        }
        let out = run_ps_script_as_system(
            "Write-Output ('val=' + $args[0])",
            Some("C:\\Test Path\\Local"),
            "selftest",
            60,
        )
        .expect("SYSTEM script runner");
        assert!(out.contains("val=C:\\Test Path\\Local"), "вывод: {}", out);
    }
}
