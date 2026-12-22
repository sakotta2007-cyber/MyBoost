//! Встроенный обновлятор MyBoost через GitHub Releases.
//!
//! Как работает:
//! 1. `check_for_update` запрашивает `GET /repos/{owner}/{repo}/releases/latest`
//!    и сравнивает `tag_name` с версией из `Cargo.toml` (`CURRENT_VERSION`).
//! 2. Если версия новее, в ассетах релиза ищется файл `MyBoost.exe`
//!    (см. `ASSET_NAME`).
//! 3. `download_update` скачивает его во временную папку и проверяет размер
//!    (и SHA-256, если GitHub вернул поле `digest`).
//! 4. `launch_installer` запускает копию текущего exe в режиме
//!    `--apply-update <pid> <новый exe> <версия>`, после чего приложение
//!    закрывается. Помощник ждёт выхода основного процесса, переименовывает
//!    старый exe в `MyBoost.exe.old`, кладёт на его место новый и запускает
//!    MyBoost заново. Старый файл удаляется при следующем старте.
//!
//! Сеть идёт только через системный `curl.exe` (есть в Windows 10 1803+ и
//! Windows 11), поэтому новых зависимостей в Cargo.toml не требуется.

use std::fs;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use serde_json::Value;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{
    OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
};

/// Владелец репозитория на GitHub (логин или организация).
/// ЗАМЕНИТЕ на свой, если репозиторий переименован или создан под другим аккаунтом.
pub const GITHUB_OWNER: &str = "sakotta2007-cyber";
/// Имя репозитория на GitHub, куда публикуются релизы.
pub const GITHUB_REPO: &str = "MyBoost";
/// Имя файла обновления среди ассетов GitHub Release.
pub const ASSET_NAME: &str = "MyBoost.exe";
/// Текущая версия приложения — берётся из `version` в `Cargo.toml`.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Результат проверки обновлений.
#[derive(Clone, Debug)]
pub enum CheckResult {
    /// Установлена последняя версия (или новее, чем в релизе).
    UpToDate { version: String },
    /// Доступна новая версия.
    Available(UpdateInfo),
    /// `GITHUB_OWNER` / `GITHUB_REPO` ещё не заполнены.
    NotConfigured,
}

/// Данные о доступном обновлении из GitHub Releases.
#[derive(Clone, Debug)]
pub struct UpdateInfo {
    pub version: String,
    pub tag: String,
    pub notes: String,
    pub page_url: String,
    pub asset_url: String,
    pub asset_size: u64,
    /// Ожидаемый SHA-256 (hex, нижний регистр), если GitHub его сообщил.
    pub sha256: Option<String>,
}

/// События фоновой проверки/загрузки (приходят в UI через канал).
pub enum UpdateEvent {
    Checked(Result<CheckResult, String>),
    Progress { downloaded: u64, total: u64 },
    Downloaded(Result<PathBuf, String>),
}

/// Владелец репозитория; для отладки можно переопределить переменной окружения
/// `MYBOOST_UPDATE_OWNER` (аналогично `MYBOOST_UPDATE_REPO` для имени репозитория).
fn repo_owner() -> String {
    std::env::var("MYBOOST_UPDATE_OWNER")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| GITHUB_OWNER.to_string())
        .trim()
        .to_string()
}

fn repo_name() -> String {
    std::env::var("MYBOOST_UPDATE_REPO")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| GITHUB_REPO.to_string())
        .trim()
        .to_string()
}

/// Заполнены ли владелец и репозиторий (не заглушка `OWNER`).
pub fn is_configured() -> bool {
    let owner = repo_owner();
    let repo = repo_name();
    !owner.is_empty()
        && !owner.eq_ignore_ascii_case("OWNER")
        && !repo.is_empty()
        && !repo.eq_ignore_ascii_case("OWNER")
}

fn curl_exe() -> String {
    let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let p = PathBuf::from(&sysroot).join("System32").join("curl.exe");
    if p.exists() {
        p.to_string_lossy().into_owned()
    } else {
        "curl.exe".to_owned()
    }
}

/// Достаёт версию из тега релиза: `v0.2.0` → `0.2.0`, `jq-1.8.2` → `1.8.2`.
fn normalize_version(tag: &str) -> String {
    let s = tag.trim().trim_start_matches(|c| c == 'v' || c == 'V');
    match s.find(|c: char| c.is_ascii_digit()) {
        Some(pos) => s[pos..].to_string(),
        None => s.to_string(),
    }
}

fn version_parts(v: &str) -> (Vec<u64>, bool) {
    let s = v
        .trim()
        .trim_start_matches(|c| c == 'v' || c == 'V');
    let (core, is_pre) = match s.split_once('-') {
        Some((c, _)) => (c, true),
        None => (s, false),
    };
    let core = core.split('+').next().unwrap_or(core);
    let parts = core
        .split('.')
        .map(|p| p.trim().parse::<u64>().unwrap_or(0))
        .collect();
    (parts, is_pre)
}

/// `true`, если версия `latest` новее `current` (сравнение по числам `X.Y.Z`).
pub fn is_newer(latest: &str, current: &str) -> bool {
    let (a, a_pre) = version_parts(latest);
    let (b, b_pre) = version_parts(current);
    let n = a.len().max(b.len());
    for i in 0..n {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    if a_pre != b_pre {
        return !a_pre;
    }
    false
}

/// Проверяет последний опубликованный релиз на GitHub. Блокирующая функция —
/// вызывать из фонового потока.
pub fn check_for_update() -> Result<CheckResult, String> {
    if !is_configured() {
        return Ok(CheckResult::NotConfigured);
    }
    let url = format!(
        "https://api.github.com/repos/{}/{}/releases/latest",
        repo_owner(),
        repo_name()
    );
    let user_agent = format!("MyBoost/{}", CURRENT_VERSION);
    let output = Command::new(curl_exe())
        .args([
            "-sS",
            "-L",
            "--connect-timeout",
            "8",
            "--max-time",
            "20",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            &user_agent,
            "-H",
            "X-GitHub-Api-Version: 2022-11-28",
            "-w",
            "\n%{http_code}",
            &url,
        ])
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("не удалось запустить curl.exe: {}", e))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "нет связи с GitHub".to_owned()
        } else {
            format!("нет связи с GitHub: {}", stderr)
        });
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let (body, code_str) = match stdout.rsplit_once('\n') {
        Some(parts) => parts,
        None => ("", stdout.trim()),
    };
    let status: u16 = code_str.trim().parse().unwrap_or(0);
    match status {
        200 => {}
        404 => {
            return Err(
                "на GitHub ещё нет опубликованных релизов (или репозиторий не найден)".into(),
            )
        }
        403 => {
            return Err(
                "GitHub временно ограничил запросы (лимит API) — попробуйте позже".into(),
            )
        }
        _ => return Err(format!("GitHub ответил кодом {}", status)),
    }
    let json: Value = serde_json::from_str(body)
        .map_err(|e| format!("некорректный ответ GitHub: {}", e))?;
    let tag = json
        .get("tag_name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if tag.is_empty() {
        return Err("в ответе GitHub нет тега релиза".into());
    }
    let version = normalize_version(&tag);
    if !is_newer(&version, CURRENT_VERSION) {
        return Ok(CheckResult::UpToDate { version });
    }

    let mut asset_url = String::new();
    let mut asset_size = 0u64;
    let mut sha256 = None;
    if let Some(assets) = json.get("assets").and_then(Value::as_array) {
        let name_of = |a: &Value| {
            a.get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let found = assets
            .iter()
            .find(|a| name_of(a).eq_ignore_ascii_case(ASSET_NAME))
            .or_else(|| {
                assets
                    .iter()
                    .find(|a| name_of(a).to_ascii_lowercase().ends_with(".exe"))
            });
        if let Some(asset) = found {
            asset_url = asset
                .get("browser_download_url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            asset_size = asset.get("size").and_then(Value::as_u64).unwrap_or(0);
            if let Some(digest) = asset.get("digest").and_then(Value::as_str) {
                if let Some(hex) = digest.strip_prefix("sha256:") {
                    let hex = hex.trim();
                    if hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
                        sha256 = Some(hex.to_ascii_lowercase());
                    }
                }
            }
        }
    }

    Ok(CheckResult::Available(UpdateInfo {
        version,
        tag,
        notes: json
            .get("body")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string(),
        page_url: json
            .get("html_url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        asset_url,
        asset_size,
        sha256,
    }))
}

fn download_path(version: &str) -> PathBuf {
    let safe: String = version
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    std::env::temp_dir().join(format!("MyBoost-update-{}.exe", safe))
}

/// SHA-256 файла через `certutil -hashfile` (есть во всех Windows).
fn sha256_file(path: &Path) -> Result<String, String> {
    let output = Command::new("certutil.exe")
        .args(["-hashfile"])
        .arg(path)
        .arg("SHA256")
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("certutil.exe: {}", e))?;
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        if compact.len() == 64 && compact.chars().all(|c| c.is_ascii_hexdigit()) {
            return Ok(compact.to_ascii_lowercase());
        }
    }
    Err("не удалось вычислить SHA-256 скачанного файла".into())
}

/// Скачивает exe обновления во временную папку. Блокирующая функция —
/// вызывать из фонового потока. `progress(скачано, всего)` вызывается по мере
/// загрузки (`всего` = 0, если размер неизвестен).
pub fn download_update(
    info: &UpdateInfo,
    progress: impl Fn(u64, u64),
) -> Result<PathBuf, String> {
    if info.asset_url.is_empty() {
        return Err(format!(
            "в релизе {} не найден файл {}",
            info.tag, ASSET_NAME
        ));
    }
    let path = download_path(&info.version);
    let _ = fs::remove_file(&path);
    let total = info.asset_size;
    let user_agent = format!("MyBoost/{}", CURRENT_VERSION);
    let mut cmd = Command::new(curl_exe());
    cmd.args([
        "-L",
        "--fail",
        "--silent",
        "--show-error",
        "--retry",
        "2",
        "--retry-delay",
        "1",
        "--connect-timeout",
        "15",
        "--max-time",
        "900",
        "-H",
        &user_agent,
        "-o",
        &path.to_string_lossy(),
        &info.asset_url,
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::piped())
    .creation_flags(CREATE_NO_WINDOW);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("не удалось запустить curl.exe: {}", e))?;
    progress(0, total);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if let Ok(md) = fs::metadata(&path) {
                    progress(md.len(), total);
                }
                thread::sleep(Duration::from_millis(120));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = fs::remove_file(&path);
                return Err(format!("ошибка загрузки: {}", e));
            }
        }
    };
    if !status.success() {
        let mut err = String::new();
        if let Some(mut stderr) = child.stderr.take() {
            let _ = stderr.read_to_string(&mut err);
        }
        let _ = fs::remove_file(&path);
        let msg = err.trim();
        return Err(if msg.is_empty() {
            "не удалось скачать файл обновления".into()
        } else {
            format!("не удалось скачать файл обновления: {}", msg)
        });
    }
    let len = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    if len == 0 {
        let _ = fs::remove_file(&path);
        return Err("скачанный файл пуст".into());
    }
    if total > 0 && len != total {
        let _ = fs::remove_file(&path);
        return Err(format!(
            "размер скачанного файла ({} байт) не совпадает с ожидаемым ({} байт)",
            len, total
        ));
    }
    if let Some(expected) = &info.sha256 {
        let actual = sha256_file(&path)?;
        if !actual.eq_ignore_ascii_case(expected) {
            let _ = fs::remove_file(&path);
            return Err("контрольная сумма SHA-256 скачанного файла не совпадает".into());
        }
    }
    progress(len, total.max(len));
    Ok(path)
}

/// Запускает помощника обновления (копию текущего exe с `--apply-update`).
/// После успешного запуска приложение должно закрыться.
pub fn launch_installer(new_exe: &Path, version: &str) -> Result<(), String> {
    let current = std::env::current_exe()
        .map_err(|e| format!("не удалось определить путь к MyBoost.exe: {}", e))?;
    Command::new(&current)
        .arg("--apply-update")
        .arg(std::process::id().to_string())
        .arg(new_exe)
        .arg(version)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("не удалось запустить установщик обновления: {}", e))?;
    Ok(())
}

/// Открывает ссылку в браузере по умолчанию.
pub fn open_in_browser(url: &str) {
    if url.is_empty() {
        return;
    }
    let _ = Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", url])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

fn old_path(exe: &Path) -> PathBuf {
    let mut os = exe.as_os_str().to_os_string();
    os.push(".old");
    PathBuf::from(os)
}

/// Удаляет `MyBoost.exe.old`, оставшийся после обновления. Вызывается при
/// старте приложения (в фоне: помощник обновления мог ещё не успеть выйти).
pub fn cleanup_old_files() {
    thread::spawn(|| {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let old = old_path(&exe);
        for _ in 0..60 {
            if !old.exists() {
                break;
            }
            if fs::remove_file(&old).is_ok() {
                break;
            }
            thread::sleep(Duration::from_millis(150));
        }
    });
}

/// Режим помощника обновления. Возвращает `Some(код выхода)`, если процесс
/// запущен с `--apply-update`; иначе `None` (обычный запуск GUI).
pub fn run_apply_update_mode() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) != Some("--apply-update") {
        return None;
    }
    Some(apply_update(&args))
}

fn wait_for_pid(pid: u32) {
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !handle.is_null() {
            // Ждём выхода основного окна (не дольше минуты).
            WaitForSingleObject(handle, 60_000);
            CloseHandle(handle);
        }
    }
}

/// Перезапускает старую версию с сообщением об ошибке обновления.
fn relaunch_with_error(exe: &Path, message: &str) -> i32 {
    let mut cmd = Command::new(exe);
    cmd.arg("--update-failed").arg(message);
    let ok = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok();
    if ok {
        1
    } else {
        2
    }
}

fn apply_update(args: &[String]) -> i32 {
    let Some(pid) = args.get(2).and_then(|s| s.parse::<u32>().ok()) else {
        return 2;
    };
    let Some(new_exe) = args.get(3).map(PathBuf::from) else {
        return 2;
    };
    let new_version = args.get(4).cloned().unwrap_or_default();
    let Ok(current) = std::env::current_exe() else {
        return 2;
    };

    wait_for_pid(pid);
    // Даём основному процессу полностью завершиться и отпустить файл.
    thread::sleep(Duration::from_millis(250));

    let old = old_path(&current);
    let mut renamed = false;
    for _ in 0..80 {
        let _ = fs::remove_file(&old);
        if fs::rename(&current, &old).is_ok() {
            renamed = true;
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    if !renamed {
        return relaunch_with_error(
            &current,
            "не удалось заменить файл программы (он занят другим процессом)",
        );
    }

    let mut copied = false;
    let mut last_err = String::new();
    for _ in 0..80 {
        match fs::copy(&new_exe, &current) {
            Ok(_) => {
                copied = true;
                break;
            }
            Err(e) => {
                last_err = e.to_string();
                thread::sleep(Duration::from_millis(100));
            }
        }
    }
    if !copied {
        let _ = fs::rename(&old, &current);
        return relaunch_with_error(
            &current,
            &format!("не удалось скопировать новую версию: {}", last_err),
        );
    }
    let _ = fs::remove_file(&new_exe);

    let mut spawned = false;
    for _ in 0..20 {
        let mut cmd = Command::new(&current);
        if !new_version.is_empty() {
            cmd.arg("--just-updated").arg(&new_version);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        match cmd.spawn() {
            Ok(_) => {
                spawned = true;
                break;
            }
            Err(e) => {
                last_err = e.to_string();
                thread::sleep(Duration::from_millis(150));
            }
        }
    }
    if !spawned {
        // Возвращаем старую версию на место и запускаем её с ошибкой.
        let _ = fs::remove_file(&current);
        let _ = fs::rename(&old, &current);
        return relaunch_with_error(
            &current,
            &format!("не удалось запустить новую версию: {}", last_err),
        );
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("v1.10.0", "1.9.9"));
        assert!(is_newer("0.1.0", "0.1.0-beta"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1.0", "0.2.0"));
        assert!(!is_newer("0.1.0-beta", "0.1.0"));
        assert!(is_newer("1.0", "0.9.9"));
    }

    #[test]
    fn normalizes_tags() {
        assert_eq!(normalize_version(" v0.2.0 "), "0.2.0");
        assert_eq!(normalize_version("V1.0.0"), "1.0.0");
        assert_eq!(normalize_version("0.3.1"), "0.3.1");
        assert_eq!(normalize_version("jq-1.8.2"), "1.8.2");
        assert_eq!(normalize_version("release-v2.10.0"), "2.10.0");
        assert_eq!(normalize_version("v1.0.0-beta"), "1.0.0-beta");
    }
}
