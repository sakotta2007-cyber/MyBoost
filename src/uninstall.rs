//! «Выпиливание» приложений: сбор установленных программ (Win32 из реестра
//! Uninstall + UWP/Store-пакеты) и полное удаление — штатный деинсталлятор
//! (или Remove-AppxPackage) и зачистка остатков: папки, ярлыки, ключи реестра,
//! службы и задачи планировщика, привязанные к удалённому приложению.
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::sys::{self, Hive};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone)]
pub enum AppSource {
    Win32 {
        hive: Hive,
        key: String,
        uninstall: String,
        quiet_uninstall: String,
        install_location: String,
    },
    Uwp {
        full_name: String,
        family: String,
    },
}

#[derive(Clone)]
pub struct AppEntry {
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub size_mb: Option<f64>,
    /// `true` — встроенное приложение Windows (UWP), раздел «Системные приложения».
    pub system: bool,
    pub source: AppSource,
}

impl AppEntry {
    pub fn source_label(&self) -> &'static str {
        match (&self.source, self.system) {
            (AppSource::Uwp { .. }, true) => "Встроенное приложение Windows",
            (AppSource::Uwp { .. }, false) => "Приложение из Store",
            (AppSource::Win32 { .. }, _) => "Программа",
        }
    }
}

#[derive(Clone)]
pub struct UninstallReport {
    pub app: String,
    pub success: bool,
    pub lines: Vec<String>,
}

// ============================================================
//  Сбор приложений
// ============================================================

/// Все приложения: программы из реестра Uninstall + UWP-пакеты.
pub fn collect_apps() -> Vec<AppEntry> {
    let mut apps = Vec::new();
    collect_win32(&mut apps);
    collect_uwp(&mut apps);
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

fn collect_win32(out: &mut Vec<AppEntry>) {
    let roots: [(Hive, &str); 3] = [
        (
            Hive::Hklm,
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        ),
        (
            Hive::Hklm,
            "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        ),
        (
            Hive::Hkcu,
            "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        ),
    ];
    let mut seen: Vec<(String, String)> = Vec::new();
    for (hive, root_path) in roots {
        for sub in sys::reg_subkey_names(hive, root_path) {
            let key = format!("{}\\{}", root_path, sub);
            let Some(name) = sys::reg_get_str(hive, &key, "DisplayName") else {
                continue;
            };
            let name = name.trim().to_string();
            if name.is_empty() {
                continue;
            }
            // Скрытые системные компоненты и обновления не показываем.
            if sys::reg_get_num(hive, &key, "SystemComponent") == Some(1) {
                continue;
            }
            if sys::reg_get_str(hive, &key, "ParentKeyName").is_some_and(|s| !s.trim().is_empty()) {
                continue;
            }
            if let Some(rt) = sys::reg_get_str(hive, &key, "ReleaseType") {
                let rt = rt.to_lowercase();
                if rt.contains("update") || rt.contains("hotfix") || rt.contains("security") {
                    continue;
                }
            }
            let uninstall = sys::reg_get_str(hive, &key, "UninstallString")
                .unwrap_or_default()
                .trim()
                .to_string();
            let quiet = sys::reg_get_str(hive, &key, "QuietUninstallString")
                .unwrap_or_default()
                .trim()
                .to_string();
            if uninstall.is_empty() && quiet.is_empty() {
                continue;
            }
            let version = sys::reg_get_str(hive, &key, "DisplayVersion")
                .unwrap_or_default()
                .trim()
                .to_string();
            let publisher = sys::reg_get_str(hive, &key, "Publisher")
                .unwrap_or_default()
                .trim()
                .to_string();
            let install_location = sys::reg_get_str(hive, &key, "InstallLocation")
                .unwrap_or_default()
                .trim()
                .to_string();
            let size_mb = sys::reg_get_num(hive, &key, "EstimatedSize").map(|kb| kb as f64 / 1024.0);
            // Одна и та же программа может встречаться в 32- и 64-битных ветках.
            let sig = (name.to_lowercase(), version.to_lowercase());
            if seen.contains(&sig) {
                continue;
            }
            seen.push(sig);
            out.push(AppEntry {
                name,
                version,
                publisher,
                size_mb,
                system: false,
                source: AppSource::Win32 {
                    hive,
                    key,
                    uninstall,
                    quiet_uninstall: quiet,
                    install_location,
                },
            });
        }
    }
}

const UWP_COLLECT_SCRIPT: &str = r#"
$prov = @()
try { $prov = @(Get-AppxProvisionedPackage -Online -ErrorAction Stop | ForEach-Object { $_.PackageName }) } catch { }
$sys = @{}
foreach ($p in $prov) { $n = ($p -split '_')[0]; if ($n) { $sys[$n.ToLower()] = $true } }
$out = @(Get-AppxPackage | Where-Object { -not $_.IsFramework -and -not $_.NonRemovable } | ForEach-Object {
  $t = $_;
  $isSys = $sys.ContainsKey($t.Name.ToLower()) -or ([string]$t.SignatureKind -eq 'System');
  [pscustomobject]@{
    Name = [string]$t.Name;
    FullName = [string]$t.PackageFullName;
    Family = [string]$t.PackageFamilyName;
    Version = [string]$t.Version;
    Publisher = [string]$t.Publisher;
    IsSystem = [bool]$isSys
  }
})
ConvertTo-Json -InputObject $out -Compress -Depth 3
"#;

fn collect_uwp(out: &mut Vec<AppEntry>) {
    let raw = sys::run_ps(UWP_COLLECT_SCRIPT);
    let clean = raw.trim().trim_start_matches('\u{feff}').trim();
    let Ok(val) = serde_json::from_str::<serde_json::Value>(clean) else {
        return;
    };
    let arr: Vec<&serde_json::Value> = match &val {
        serde_json::Value::Array(a) => a.iter().collect(),
        serde_json::Value::Object(_) => vec![&val],
        _ => Vec::new(),
    };
    for v in arr {
        let name = v.get("Name").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
        let full = v.get("FullName").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
        let family = v.get("Family").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
        if name.is_empty() || full.is_empty() || family.is_empty() {
            continue;
        }
        let version = v.get("Version").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
        let publisher = short_publisher(v.get("Publisher").and_then(|x| x.as_str()).unwrap_or(""));
        let system = v.get("IsSystem").and_then(|x| x.as_bool()).unwrap_or(false);
        out.push(AppEntry {
            name,
            version,
            publisher,
            size_mb: None,
            system,
            source: AppSource::Uwp {
                full_name: full,
                family,
            },
        });
    }
}

/// "CN=Microsoft Corporation, O=..., C=US" → "Microsoft Corporation".
fn short_publisher(raw: &str) -> String {
    for part in raw.split(',') {
        let p = part.trim();
        if let Some(rest) = p.strip_prefix("CN=") {
            return rest.trim().to_string();
        }
    }
    raw.trim().to_string()
}

// ============================================================
//  Удаление приложения
// ============================================================

pub fn remove_app(app: &AppEntry) -> UninstallReport {
    match &app.source {
        AppSource::Uwp { full_name, family } => remove_uwp(app, full_name, family),
        AppSource::Win32 {
            hive,
            key,
            uninstall,
            quiet_uninstall,
            install_location,
        } => remove_win32(app, *hive, key, uninstall, quiet_uninstall, install_location),
    }
}

const UWP_REMOVE_SCRIPT: &str = r#"
$ErrorActionPreference = 'Continue'
$pkg = '{FULL}'
$name = '{NAME}'
$err = $null
try {
  Remove-AppxPackage -Package $pkg -AllUsers -ErrorAction Stop
} catch {
  try { Remove-AppxPackage -Package $pkg -ErrorAction Stop } catch { $err = $_.Exception.Message }
}
try {
  Get-AppxProvisionedPackage -Online -ErrorAction SilentlyContinue | Where-Object { ($_.PackageName -split '_')[0] -eq $name } | ForEach-Object {
    try { Remove-AppxProvisionedPackage -Online -PackageName $_.PackageName -ErrorAction Stop | Out-Null } catch { }
  }
} catch { }
if ($err) { Write-Output ('ERROR: ' + $err) } else { Write-Output 'OK' }
"#;

fn remove_uwp(app: &AppEntry, full_name: &str, family: &str) -> UninstallReport {
    let mut lines = Vec::new();
    let name = full_name.split('_').next().unwrap_or(full_name);
    let script = UWP_REMOVE_SCRIPT
        .replace("{FULL}", &full_name.replace('\'', "''"))
        .replace("{NAME}", &name.replace('\'', "''"));
    let out = sys::run_ps(&script);
    let ok = out.lines().any(|l| l.trim() == "OK");
    if ok {
        lines.push("Пакет удалён (Remove-AppxPackage + Remove-AppxProvisionedPackage).".into());
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let dir = PathBuf::from(local).join("Packages").join(family);
            if dir.exists() && is_safe_dir(&dir) {
                match std::fs::remove_dir_all(&dir) {
                    Ok(()) => lines.push(format!("Удалена папка данных: {}", dir.display())),
                    Err(e) => lines.push(format!("Не удалось удалить {}: {}", dir.display(), e)),
                }
            }
        }
    } else {
        let err = out
            .lines()
            .find_map(|l| l.trim().strip_prefix("ERROR:").map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "не удалось удалить пакет (возможно, он защищён системой)".into());
        lines.push(format!("Ошибка удаления пакета: {}", err));
    }
    UninstallReport {
        app: app.name.clone(),
        success: ok,
        lines,
    }
}

fn remove_win32(
    app: &AppEntry,
    hive: Hive,
    key: &str,
    uninstall: &str,
    quiet: &str,
    install_location: &str,
) -> UninstallReport {
    let mut lines: Vec<String> = Vec::new();
    let (cmd, silent) = if !quiet.trim().is_empty() {
        (quiet.trim(), true)
    } else {
        (uninstall.trim(), false)
    };
    if cmd.is_empty() {
        return UninstallReport {
            app: app.name.clone(),
            success: false,
            lines: vec!["Не найдена команда удаления.".into()],
        };
    }
    lines.push(format!(
        "Запуск штатного деинсталлятора{}: {}",
        if silent { " (тихий режим)" } else { "" },
        cmd
    ));
    let run_res = run_uninstaller(cmd, silent);
    // Подтверждаем удаление по исчезновению записи в списке установленных программ.
    let mut removed = !sys::reg_key_exists(hive, key);
    match run_res {
        Ok(note) => {
            lines.push(note);
            if !removed {
                std::thread::sleep(Duration::from_millis(800));
                removed = !sys::reg_key_exists(hive, key);
            }
        }
        Err(e) => lines.push(format!("Деинсталлятор не завершил удаление: {}", e)),
    }
    if !removed {
        lines.push(
            "Программа всё ещё числится установленной — очистка остатков отменена (удаление отменено или прервано)."
                .into(),
        );
        return UninstallReport {
            app: app.name.clone(),
            success: false,
            lines,
        };
    }

    let remaining = collect_apps();
    let mut cleanup = cleanup_leftovers(app, install_location, &remaining);
    lines.append(&mut cleanup);
    UninstallReport {
        app: app.name.clone(),
        success: true,
        lines,
    }
}

fn run_uninstaller(cmd: &str, silent: bool) -> Result<String, String> {
    let (program, args) = split_command(cmd);
    if program.is_empty() {
        return Err("пустая команда удаления".into());
    }
    let exe_name = program
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_lowercase();
    if exe_name.contains("msiexec") {
        let guid = extract_braced(cmd)
            .ok_or_else(|| "не удалось определить код продукта MSI".to_string())?;
        let code = run_process("msiexec.exe", &["/x", &guid, "/qn", "/norestart"], true, 300)?;
        if code == Some(0) || code == Some(3010) {
            Ok(format!("MSI-деинсталлятор завершён (код {})", code.unwrap_or(0)))
        } else {
            Err(format!("msiexec завершился с кодом {:?}", code))
        }
    } else {
        let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let timeout = if silent { 300 } else { 900 };
        let code = run_process(&program, &arg_refs, silent, timeout)?;
        Ok(format!("Деинсталлятор завершён (код {:?})", code))
    }
}

/// Запускает процесс и ждёт завершения (с таймаутом). `hidden = true` — без окна.
fn run_process(
    program: &str,
    args: &[&str],
    hidden: bool,
    timeout_secs: u64,
) -> Result<Option<i32>, String> {
    let mut c = Command::new(program);
    c.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if hidden {
        c.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = c
        .spawn()
        .map_err(|e| format!("не удалось запустить «{}»: {}", program, e))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) => return Ok(st.code()),
            Ok(None) => {
                if start.elapsed() > Duration::from_secs(timeout_secs) {
                    let _ = child.kill();
                    return Err(format!("превышено время ожидания ({} с)", timeout_secs));
                }
                std::thread::sleep(Duration::from_millis(150));
            }
            Err(e) => return Err(format!("ожидание процесса: {}", e)),
        }
    }
}

fn split_command(cmd: &str) -> (String, Vec<String>) {
    let mut tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    let mut has = false;
    for ch in cmd.chars() {
        match ch {
            '"' => {
                in_q = !in_q;
                has = true;
            }
            c if c.is_whitespace() && !in_q => {
                if has {
                    tokens.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            c => {
                cur.push(c);
                has = true;
            }
        }
    }
    if has {
        tokens.push(cur);
    }
    if tokens.is_empty() {
        (String::new(), Vec::new())
    } else {
        let p = tokens.remove(0);
        (p, tokens)
    }
}

fn extract_braced(s: &str) -> Option<String> {
    let start = s.find('{')?;
    let end = s[start..].find('}')? + start;
    Some(s[start..=end].to_string())
}

// ============================================================
//  Очистка остатков
// ============================================================

const GENERIC_NAMES: &[&str] = &[
    "microsoft",
    "windows",
    "nvidia",
    "intel",
    "amd",
    "apple",
    "google",
    "adobe",
    "common",
    "common files",
    "program",
    "programs",
    "program files",
    "program files (x86)",
    "update",
    "updater",
    "updates",
    "service",
    "services",
    "runtime",
    "runtimes",
    "driver",
    "drivers",
    "system",
    "system32",
    "software",
    "corporation",
    "corp",
    "inc",
    "ltd",
    "llc",
    "gmbh",
    "group",
    "technologies",
    "technology",
    "company",
    "studio",
    "studios",
    "launcher",
    "client",
    "helper",
    "center",
    "tool",
    "tools",
    "manager",
    "viewer",
    "player",
    "editor",
    "app",
    "apps",
    "free",
    "pro",
    "version",
    "desktop",
    "packages",
    "temp",
    "tmp",
    "cache",
];

fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let var = &after[..end];
            if let Ok(v) = std::env::var(var) {
                out.push_str(&v);
            } else {
                out.push('%');
                out.push_str(var);
                out.push('%');
            }
            rest = &after[end + 1..];
        } else {
            out.push('%');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn strip_brackets(s: &str) -> String {
    let mut out = String::new();
    let mut depth = 0i32;
    for ch in s.chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out.trim().to_string()
}

fn norm(p: &Path) -> String {
    p.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

fn protected_roots() -> Vec<String> {
    let mut v = vec![
        "c:\\windows".to_string(),
        "c:\\program files".to_string(),
        "c:\\program files (x86)".to_string(),
        "c:\\programdata".to_string(),
        "c:\\users".to_string(),
        "c:\\users\\public".to_string(),
    ];
    for var in [
        "SystemRoot",
        "windir",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
        "LOCALAPPDATA",
        "APPDATA",
        "USERPROFILE",
        "TEMP",
        "TMP",
        "PUBLIC",
    ] {
        if let Ok(x) = std::env::var(var) {
            v.push(norm(Path::new(&x)));
        }
    }
    if let (Ok(l), Ok(u), Ok(a)) = (
        std::env::var("LOCALAPPDATA"),
        std::env::var("USERPROFILE"),
        std::env::var("APPDATA"),
    ) {
        v.push(norm(&Path::new(&u).join("AppData").join("Local").join("Programs")));
        v.push(norm(&Path::new(&u).join("AppData").join("Local").join("Temp")));
        v.push(norm(&Path::new(&l).join("Programs")));
        v.push(norm(&Path::new(&a).join("Microsoft").join("Windows").join("Start Menu").join("Programs")));
        v.push(norm(&Path::new(&u).join("Desktop")));
        v.push(norm(&Path::new(&u).join("Documents")));
        v.push(norm(&Path::new(&u).join("Downloads")));
    }
    v
}

/// Можно ли безопасно удалять каталог целиком (не корень диска, не системная папка).
fn is_safe_dir(path: &Path) -> bool {
    if !path.is_dir() {
        return false;
    }
    let s = norm(path);
    if s.len() < 8 {
        return false;
    }
    // Минимум C:\Папка\Приложение (Prefix + RootDir + 2 компонента).
    if path.components().count() < 4 {
        return false;
    }
    for prot in protected_roots() {
        if s == prot {
            return false;
        }
    }
    if s.starts_with("c:\\windows\\") {
        return false;
    }
    if s.ends_with("\\common files") {
        return false;
    }
    true
}

fn search_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for var in ["LOCALAPPDATA", "APPDATA", "PROGRAMDATA", "ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(v) = std::env::var(var) {
            if !v.trim().is_empty() {
                roots.push(PathBuf::from(v));
            }
        }
    }
    if let Ok(v) = std::env::var("LOCALAPPDATA") {
        roots.push(PathBuf::from(v).join("Programs"));
    }
    roots
}

/// Кандидаты имён для поиска остатков: полное имя, имя без скобок и суффикса
/// версии, первые два слова и последнее слово (для однсловных имён — имя без
/// версии). Имена, общие с другими установленными приложениями, отбрасываются.
fn build_candidates(name: &str, remaining: &[AppEntry]) -> Vec<String> {
    let base = strip_brackets(name);
    let mut raw: Vec<String> = Vec::new();
    raw.push(base.clone());
    let mut cut = base.clone();
    for sep in [" - ", " – ", " — "] {
        if let Some(pos) = cut.find(sep) {
            cut.truncate(pos);
        }
    }
    raw.push(cut.clone());
    let parts: Vec<&str> = cut
        .split_whitespace()
        .filter(|p| !p.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-' || c == '_'))
        .collect();
    if parts.len() == 1 {
        let trimmed = parts[0]
            .trim_end_matches(|c: char| c.is_ascii_digit() || c == '-' || c == '.' || c == '_' || c == ',')
            .trim_end_matches(['-', '.', '_', ',']);
        if !trimmed.is_empty() {
            raw.push(trimmed.to_string());
        }
    } else if parts.len() >= 2 {
        // Имя без версии: «Zeta Test Tool 1.2.3» → «Zeta Test Tool».
        raw.push(parts.join(" "));
        raw.push(format!("{} {}", parts[0], parts[1]));
        raw.push(
            parts[parts.len() - 1]
                .trim_end_matches(['-', '.', ',', '_'])
                .to_string(),
        );
    }
    let mut out: Vec<String> = Vec::new();
    for c in raw {
        let c = c.trim().trim_end_matches(['.', ' ', '-', ',', '_']).to_string();
        if c.len() < 3 {
            continue;
        }
        let lc = c.to_lowercase();
        if GENERIC_NAMES.contains(&lc.as_str()) {
            continue;
        }
        if out.iter().any(|x| x.eq_ignore_ascii_case(&c)) {
            continue;
        }
        // Не трогаем имена, которые встречаются у других установленных приложений.
        let shared = remaining.iter().any(|other| {
            let on = other.name.to_lowercase();
            let op = other.publisher.to_lowercase();
            on == lc || (lc.len() >= 4 && (on.contains(&lc) || op.contains(&lc)))
        });
        if shared {
            continue;
        }
        out.push(c);
    }
    out
}

fn delete_dir_record(p: &Path, lines: &mut Vec<String>, removed: &mut Vec<String>) {
    let s = norm(p);
    if removed.contains(&s) {
        return;
    }
    match std::fs::remove_dir_all(p) {
        Ok(()) => lines.push(format!("Удалена папка: {}", p.display())),
        Err(e) => lines.push(format!("Не удалось полностью удалить {}: {}", p.display(), e)),
    }
    removed.push(s);
}

fn cleanup_leftovers(app: &AppEntry, install_location: &str, remaining: &[AppEntry]) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut removed_dirs: Vec<String> = Vec::new();
    let mut deleted_install: Option<String> = None;

    // 1. Папка установки.
    if !install_location.trim().is_empty() {
        let p = PathBuf::from(expand_env(install_location.trim()).trim_matches('"'));
        if p.exists() && is_safe_dir(&p) {
            deleted_install = Some(norm(&p));
            delete_dir_record(&p, &mut lines, &mut removed_dirs);
        }
    }

    // 2. Кандидаты имён и типовые папки (AppData, ProgramData, Program Files).
    let candidates = build_candidates(&app.name, remaining);
    for root in search_roots() {
        for cand in &candidates {
            let dir = root.join(cand);
            if !dir.exists() || !is_safe_dir(&dir) {
                continue;
            }
            let nd = norm(&dir);
            if deleted_install.as_deref() == Some(nd.as_str()) {
                continue;
            }
            if removed_dirs.contains(&nd) {
                continue;
            }
            delete_dir_record(&dir, &mut lines, &mut removed_dirs);
        }
    }

    // 3. Ярлыки в меню «Пуск» и на рабочем столе.
    remove_shortcuts(&candidates, &mut lines);

    // 4. Ключи реестра.
    remove_reg_keys(&candidates, app, &mut lines);

    // 5. Службы и задачи планировщика, привязанные к удалённым папкам.
    if !removed_dirs.is_empty() {
        remove_bound_services(&removed_dirs, &mut lines);
        remove_bound_tasks(&removed_dirs, &mut lines);
    }

    if !lines.iter().any(|l| {
        l.starts_with("Удален")
            || l.starts_with("Удалён")
            || l.starts_with("Удалена")
    }) {
        lines.push("Остатков не найдено.".into());
    }
    lines
}

fn scan_shortcuts(dir: &Path, cands: &[String], depth: usize, in_start_menu: bool, lines: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        let fname = p
            .file_name()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let stem = p
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let is_link = fname.ends_with(".lnk") || fname.ends_with(".url");
        let matched = cands.iter().any(|c| c.to_lowercase() == stem);
        let Ok(ft) = e.file_type() else { continue };
        if is_link && matched {
            match std::fs::remove_file(&p) {
                Ok(()) => lines.push(format!("Удалён ярлык: {}", p.display())),
                Err(err) => lines.push(format!("Не удалось удалить ярлык {}: {}", p.display(), err)),
            }
        } else if ft.is_dir() && depth < 2 {
            // Папку в меню «Пуск» с именем приложения удаляем целиком (в ней только ярлыки).
            if in_start_menu && cands.iter().any(|c| c.to_lowercase() == fname) {
                match std::fs::remove_dir_all(&p) {
                    Ok(()) => lines.push(format!("Удалена папка ярлыков: {}", p.display())),
                    Err(err) => lines.push(format!("Не удалось удалить {}: {}", p.display(), err)),
                }
            } else {
                scan_shortcuts(&p, cands, depth + 1, in_start_menu, lines);
            }
        }
    }
}

fn remove_shortcuts(cands: &[String], lines: &mut Vec<String>) {
    let mut menu_dirs: Vec<PathBuf> = Vec::new();
    if let Ok(a) = std::env::var("APPDATA") {
        menu_dirs.push(Path::new(&a).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    if let Ok(p) = std::env::var("ProgramData") {
        menu_dirs.push(Path::new(&p).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    for d in &menu_dirs {
        if d.is_dir() {
            scan_shortcuts(d, cands, 0, true, lines);
        }
    }
    let mut desktop_dirs: Vec<PathBuf> = Vec::new();
    if let Ok(u) = std::env::var("USERPROFILE") {
        desktop_dirs.push(Path::new(&u).join("Desktop"));
    }
    if let Ok(p) = std::env::var("PUBLIC") {
        desktop_dirs.push(Path::new(&p).join("Desktop"));
    }
    for d in &desktop_dirs {
        if d.is_dir() {
            scan_shortcuts(d, cands, 0, false, lines);
        }
    }
}

fn remove_reg_keys(cands: &[String], app: &AppEntry, lines: &mut Vec<String>) {
    let mut keys: Vec<(Hive, String)> = Vec::new();
    for c in cands {
        keys.push((Hive::Hkcu, format!("Software\\{}", c)));
        keys.push((Hive::Hklm, format!("SOFTWARE\\{}", c)));
        keys.push((Hive::Hklm, format!("SOFTWARE\\WOW6432Node\\{}", c)));
    }
    let pub_clean = strip_brackets(app.publisher.split(',').next().unwrap_or("").trim());
    if pub_clean.len() >= 3 {
        let lp = pub_clean.to_lowercase();
        for c in cands {
            if c.to_lowercase() == lp {
                continue;
            }
            keys.push((Hive::Hkcu, format!("Software\\{}\\{}", pub_clean, c)));
            keys.push((Hive::Hklm, format!("SOFTWARE\\{}\\{}", pub_clean, c)));
            keys.push((Hive::Hklm, format!("SOFTWARE\\WOW6432Node\\{}\\{}", pub_clean, c)));
        }
    }
    let mut done: Vec<String> = Vec::new();
    for (hive, k) in keys {
        let full = format!("{}:{}", if matches!(hive, Hive::Hkcu) { "HKCU" } else { "HKLM" }, k.to_lowercase());
        if done.contains(&full) {
            continue;
        }
        done.push(full);
        if sys::reg_key_exists(hive, &k) {
            match sys::reg_delete_key_all(hive, &k) {
                Ok(()) => lines.push(format!(
                    "Удалён ключ реестра: {} ({})",
                    k,
                    if matches!(hive, Hive::Hkcu) { "HKCU" } else { "HKLM" }
                )),
                Err(e) => lines.push(format!("Не удалось удалить ключ {}: {}", k, e)),
            }
        }
    }
}

fn remove_bound_services(dirs: &[String], lines: &mut Vec<String>) {
    for sub in sys::reg_subkey_names(Hive::Hklm, "SYSTEM\\CurrentControlSet\\Services") {
        let key = format!("SYSTEM\\CurrentControlSet\\Services\\{}", sub);
        let Some(img) = sys::reg_get_str(Hive::Hklm, &key, "ImagePath") else {
            continue;
        };
        let img_l = img.replace('/', "\\").to_lowercase();
        if dirs.iter().any(|d| img_l.contains(d.as_str())) {
            let _ = sys::run_sc(&["stop", &sub]);
            match sys::run_sc(&["delete", &sub]) {
                Ok(_) => lines.push(format!("Удалена служба: {}", sub)),
                Err(e) => lines.push(format!("Не удалось удалить службу {}: {}", sub, e)),
            }
        }
    }
}

const TASK_CLEANUP_SCRIPT: &str = r#"
$paths = @({DIRS})
Get-ScheduledTask | Where-Object {
  $ex = @($_.Actions | ForEach-Object { $_.Execute })
  $hit = $false
  foreach ($p in $paths) {
    foreach ($e in $ex) {
      if ($e -and $e.Replace('/', '\').ToLower().Contains($p)) { $hit = $true }
    }
  }
  $hit
} | ForEach-Object {
  $tp = $_.TaskPath; $tn = $_.TaskName
  try {
    Unregister-ScheduledTask -TaskName $tn -TaskPath $tp -Confirm:$false -ErrorAction Stop
    Write-Output ($tp + $tn)
  } catch {
    Write-Output ('ERR:' + $tp + $tn)
  }
}
"#;

fn remove_bound_tasks(dirs: &[String], lines: &mut Vec<String>) {
    let arr = dirs
        .iter()
        .map(|d| format!("'{}'", d.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(",");
    let script = TASK_CLEANUP_SCRIPT.replace("{DIRS}", &arr);
    let out = sys::run_ps(&script);
    for line in out.lines() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        if let Some(rest) = l.strip_prefix("ERR:") {
            lines.push(format!("Не удалось удалить задачу планировщика: {}", rest));
        } else {
            lines.push(format!("Удалена задача планировщика: {}", l));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_command_handles_quotes() {
        let (p, a) = split_command(r#""C:\Program Files\App\uninst.exe" /S /run"#);
        assert_eq!(p, r"C:\Program Files\App\uninst.exe");
        assert_eq!(a, vec!["/S", "/run"]);
    }

    #[test]
    fn extract_guid_from_msi() {
        assert_eq!(
            extract_braced("MsiExec.exe /I{90160000-0000-0000-0000-000000000000}").as_deref(),
            Some("{90160000-0000-0000-0000-000000000000}")
        );
        assert_eq!(extract_braced("no guid"), None);
    }

    #[test]
    fn candidates_are_conservative() {
        let c = build_candidates("MyBoost Fake App", &[]);
        assert!(c.iter().any(|x| x == "MyBoost Fake App"));
        assert!(c.iter().any(|x| x == "MyBoost Fake"));
        assert!(!c.iter().any(|x| x.eq_ignore_ascii_case("MyBoost")));
        let z = build_candidates("Zeta Test Tool 1.2.3", &[]);
        assert!(z.iter().any(|x| x == "Zeta Test Tool"));
        let single = build_candidates("Lightshot-5.5.0.7", &[]);
        assert!(single.iter().any(|x| x == "Lightshot"));
        let w = build_candidates("WinRAR 7.30 (x64)", &[]);
        assert!(w.iter().any(|x| x == "WinRAR"));
        let epic = build_candidates("Epic Games Launcher", &[]);
        assert!(epic.iter().any(|x| x == "Epic Games"));
        assert!(!epic.iter().any(|x| x == "Launcher"));
    }

    #[test]
    fn short_publisher_extracts_cn() {
        assert_eq!(
            short_publisher("CN=Microsoft Corporation, O=Microsoft Corporation, C=US"),
            "Microsoft Corporation"
        );
        assert_eq!(short_publisher("Valve"), "Valve");
    }
}
