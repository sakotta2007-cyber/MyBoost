// Сбор системной информации и системные действия (Win32 API + реестр + sc.exe)
use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, FreeLibrary, FILETIME, HANDLE, INVALID_HANDLE_VALUE, LUID,
};
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, GetTokenInformation, LookupPrivilegeValueW, TokenElevation,
    LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_ELEVATION,
    TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Console::{
    AllocConsole, FillConsoleOutputAttribute, FillConsoleOutputCharacterW,
    GetConsoleScreenBufferInfo, GetConsoleWindow, GetStdHandle, SetConsoleCursorPosition,
    SetConsoleTextAttribute, SetConsoleTitleW, WriteConsoleW, BACKGROUND_BLUE,
    CONSOLE_SCREEN_BUFFER_INFO, COORD, FOREGROUND_BLUE, FOREGROUND_GREEN, FOREGROUND_INTENSITY,
    FOREGROUND_RED, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::ProcessStatus::{
    GetPerformanceInfo, GetProcessMemoryInfo, PERFORMANCE_INFORMATION, PROCESS_MEMORY_COUNTERS,
};
use windows_sys::Win32::System::SystemInformation::{GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, GetSystemTimes, OpenProcess, OpenProcessToken,
    QueryFullProcessImageNameW, TerminateProcess, PROCESS_QUERY_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, PROCESS_VM_READ,
};
use windows_sys::Win32::UI::Shell::{SHLoadIndirectString, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, SendMessageTimeoutW, SystemParametersInfoW, HWND_BROADCAST, MB_ICONERROR,
    MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, SMTO_ABORTIFHUNG, SPIF_SENDCHANGE,
    SPIF_UPDATEINIFILE, SPI_SETMOUSE, SW_SHOWNORMAL, WM_SETTINGCHANGE,
};
use winreg::enums::*;
use winreg::{RegKey, RegValue};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, Debug)]
pub enum Hive {
    Hkcu,
    Hklm,
}

fn root(h: Hive) -> RegKey {
    match h {
        Hive::Hkcu => RegKey::predef(HKEY_CURRENT_USER),
        Hive::Hklm => RegKey::predef(HKEY_LOCAL_MACHINE),
    }
}

pub fn reg_get_u32(h: Hive, path: &str, name: &str) -> Option<u32> {
    root(h).open_subkey(path).ok()?.get_value::<u32, _>(name).ok()
}

pub fn reg_get_str(h: Hive, path: &str, name: &str) -> Option<String> {
    root(h).open_subkey(path).ok()?.get_value::<String, _>(name).ok()
}

pub fn reg_set_u32(h: Hive, path: &str, name: &str, val: u32) -> Result<(), String> {
    let (key, _) = root(h)
        .create_subkey(path)
        .map_err(|e| format!("реестр {}: {}", path, e))?;
    key.set_value(name, &val)
        .map_err(|e| format!("реестр {}\\{}: {}", path, name, e))
}

/// Читает число независимо от типа значения (REG_DWORD или REG_SZ).
pub fn reg_get_num(h: Hive, path: &str, name: &str) -> Option<u32> {
    let key = root(h).open_subkey(path).ok()?;
    if let Ok(v) = key.get_value::<u32, _>(name) {
        return Some(v);
    }
    key.get_value::<String, _>(name)
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
}

pub fn reg_set_str(h: Hive, path: &str, name: &str, val: &str) -> Result<(), String> {
    let (key, _) = root(h)
        .create_subkey(path)
        .map_err(|e| format!("реестр {}: {}", path, e))?;
    key.set_value(name, &val.to_string())
        .map_err(|e| format!("реестр {}\\{}: {}", path, name, e))
}

/// Записывает строку с типом REG_EXPAND_SZ (раскрываемое значение, например `%windir%\...`).
pub fn reg_set_expand_str(h: Hive, path: &str, name: &str, val: &str) -> Result<(), String> {
    let (key, _) = root(h)
        .create_subkey(path)
        .map_err(|e| format!("реестр {}: {}", path, e))?;
    let mut bytes = Vec::with_capacity(val.len() + 1);
    for unit in val.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes.extend_from_slice(&0u16.to_le_bytes());
    key.set_raw_value(
        name,
        &RegValue {
            bytes,
            vtype: REG_EXPAND_SZ,
        },
    )
    .map_err(|e| format!("реестр {}\\{}: {}", path, name, e))
}

/// Удаляет значение из ключа. Отсутствие ключа или значения ошибкой не считается.
pub fn reg_delete_val(h: Hive, path: &str, name: &str) -> Result<(), String> {
    let key = match root(h).open_subkey_with_flags(path, KEY_SET_VALUE) {
        Ok(k) => k,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("реестр {}: {}", path, e)),
    };
    match key.delete_value(name) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("реестр {}\\{}: {}", path, name, e)),
    }
}

/// Записывает значение REG_BINARY (создаёт ключ при необходимости).
pub fn reg_set_binary(h: Hive, path: &str, name: &str, bytes: &[u8]) -> Result<(), String> {
    let (key, _) = root(h)
        .create_subkey(path)
        .map_err(|e| format!("реестр {}: {}", path, e))?;
    key.set_raw_value(
        name,
        &RegValue {
            bytes: bytes.to_vec(),
            vtype: REG_BINARY,
        },
    )
    .map_err(|e| format!("реестр {}\\{}: {}", path, name, e))
}

pub fn reg_get_binary(h: Hive, path: &str, name: &str) -> Option<Vec<u8>> {
    root(h)
        .open_subkey(path)
        .ok()?
        .get_raw_value(name)
        .ok()
        .map(|v| v.bytes)
}

/// Удаляет ключ реестра вместе со всеми подключами. Отсутствие ключа не ошибка.
pub fn reg_delete_key_all(h: Hive, path: &str) -> Result<(), String> {
    match root(h).delete_subkey_all(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("реестр {}: {}", path, e)),
    }
}

/// Проверяет, существует ли ключ реестра.
pub fn reg_key_exists(h: Hive, path: &str) -> bool {
    root(h).open_subkey(path).is_ok()
}

/// Имена подключей верхнего уровня (без рекурсии).
pub fn reg_subkey_names(h: Hive, path: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(key) = root(h).open_subkey(path) {
        for name in key.enum_keys().flatten() {
            out.push(name);
        }
    }
    out
}

/// Записывает строковое значение по умолчанию (безымянное) для ключа.
pub fn reg_set_default_str(h: Hive, path: &str, val: &str) -> Result<(), String> {
    let (key, _) = root(h)
        .create_subkey(path)
        .map_err(|e| format!("реестр {}: {}", path, e))?;
    key.set_value("", &val.to_string())
        .map_err(|e| format!("реестр {}\\: {}", path, e))
}

/// Немедленно применяет параметры ускорения мыши (как SPI_SETMOUSE):
/// `on = true` — ускорение выключено (скорость 0, пороги 0/0),
/// `on = false` — стандартные значения Windows (скорость 1, пороги 6/10).
/// Без этого вызова запись в реестр вступает в силу только после перезахода в систему.
pub fn apply_mouse_accel_system(on: bool) {
    let (speed, t1, t2) = if on { (0u32, 0u32, 0u32) } else { (1, 6, 10) };
    // pvParam для SPI_SETMOUSE — массив из трёх DWORD: [порог1, порог2, ускорение].
    let mut params = [t1, t2, speed];
    unsafe {
        SystemParametersInfoW(
            SPI_SETMOUSE,
            0,
            params.as_mut_ptr().cast(),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        );
    }
}

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

// ============================================================
//  Права администратора
// ============================================================

pub fn is_elevated() -> bool {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elev = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elev as *mut _ as *mut _,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret,
        );
        CloseHandle(token);
        ok != 0 && elev.TokenIsElevated != 0
    }
}

/// Если приложение запущено без прав администратора — перезапускает себя с UAC,
/// сохраняя аргументы командной строки (нужно для пунктов контекстного меню).
pub fn require_admin() {
    if is_elevated() {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let verb = wide("runas");
        let file = wide(&exe.to_string_lossy());
        let params_str = std::env::args()
            .skip(1)
            .map(|a| format!("\"{}\"", a.replace('"', "\\\"")))
            .collect::<Vec<_>>()
            .join(" ");
        let params = wide(&params_str);
        let params_ptr = if params_str.is_empty() {
            std::ptr::null()
        } else {
            params.as_ptr()
        };
        unsafe {
            let r = ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                params_ptr,
                std::ptr::null(),
                SW_SHOWNORMAL,
            );
            if (r as isize) > 32 {
                std::process::exit(0);
            }
        }
    }
}

/// Простое информационное окно (для действий из контекстного меню).
pub fn message_box(text: &str, error: bool) {
    let t = wide(text);
    let cap = wide("MyBoost");
    let icon = if error { MB_ICONERROR } else { MB_ICONINFORMATION };
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            t.as_ptr(),
            cap.as_ptr(),
            MB_OK | MB_SETFOREGROUND | icon,
        );
    }
}

// ============================================================
//  Контекстное меню: привилегии, очистка кэша ОЗУ, BCD
// ============================================================

#[link(name = "ntdll")]
extern "system" {
    fn NtSetSystemInformation(
        system_information_class: u32,
        system_information: *mut core::ffi::c_void,
        system_information_length: u32,
    ) -> i32;
}

/// Включает привилегию текущего процесса (например, SeProfileSingleProcessPrivilege).
pub fn enable_privilege(name: &str) -> Result<(), String> {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        ) == 0
        {
            return Err(format!(
                "OpenProcessToken: {}",
                std::io::Error::last_os_error()
            ));
        }
        let mut luid: LUID = std::mem::zeroed();
        let wname = wide(name);
        if LookupPrivilegeValueW(std::ptr::null(), wname.as_ptr(), &mut luid) == 0 {
            let e = std::io::Error::last_os_error();
            CloseHandle(token);
            return Err(format!("LookupPrivilegeValueW({}): {}", name, e));
        }
        let tp = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: luid,
                Attributes: SE_PRIVILEGE_ENABLED,
            }],
        };
        let ok = AdjustTokenPrivileges(
            token,
            0,
            &tp,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        let err = std::io::Error::last_os_error();
        CloseHandle(token);
        if ok == 0 {
            return Err(format!("AdjustTokenPrivileges: {}", err));
        }
        // ERROR_NOT_ALL_ASSIGNED (1300) — токен не получил привилегию.
        if err.raw_os_error() == Some(1300) {
            return Err(format!("привилегия {} не назначена", name));
        }
        Ok(())
    }
}

/// Сбрасывает список ожидания (standby list) — освобождает «кэш» оперативной памяти.
pub fn purge_standby_list() -> Result<(), String> {
    enable_privilege("SeProfileSingleProcessPrivilege")?;
    const SYSTEM_MEMORY_LIST_INFORMATION: u32 = 80;
    const MEMORY_PURGE_STANDBY_LIST: u32 = 4;
    let mut command = MEMORY_PURGE_STANDBY_LIST;
    let status = unsafe {
        NtSetSystemInformation(
            SYSTEM_MEMORY_LIST_INFORMATION,
            (&mut command as *mut u32).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    if status < 0 {
        Err(format!(
            "NtSetSystemInformation: статус 0x{:08X}",
            status as u32
        ))
    } else {
        Ok(())
    }
}

/// Тон строки консольного отчёта.
#[derive(Clone, Copy)]
pub enum ConsoleTone {
    Header,
    Text,
    Success,
    Error,
}

/// Показывает отдельное консольное окно (как у BoosterX): синий фон в стиле
/// PowerShell, цветные строки отчёта и автоматиное закрытие через `hold_secs`.
pub fn console_report(title: &str, lines: &[(&str, ConsoleTone)], hold_secs: u64) {
    unsafe {
        let existing = GetConsoleWindow();
        let mut created = false;
        if existing.is_null() {
            if AllocConsole() == 0 {
                return;
            }
            created = true;
        }
        let title_w = wide(title);
        SetConsoleTitleW(title_w.as_ptr());
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        if out.is_null() || out == INVALID_HANDLE_VALUE {
            return;
        }
        const BG_BLUE: u16 = BACKGROUND_BLUE;
        const FG_WHITE: u16 = FOREGROUND_RED | FOREGROUND_GREEN | FOREGROUND_BLUE;
        const FG_CYAN: u16 = FOREGROUND_GREEN | FOREGROUND_BLUE | FOREGROUND_INTENSITY;
        const FG_GREEN: u16 = FOREGROUND_GREEN | FOREGROUND_INTENSITY;
        const FG_YELLOW: u16 = FOREGROUND_RED | FOREGROUND_GREEN | FOREGROUND_INTENSITY;
        if created {
            // Закрашиваем весь буфер синим фоном, как в окне PowerShell.
            let attr = BG_BLUE | FG_WHITE;
            let mut info: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
            if GetConsoleScreenBufferInfo(out, &mut info) != 0 {
                let cells = (info.dwSize.X.max(1) as u32)
                    .saturating_mul(info.dwSize.Y.max(1) as u32);
                let mut written = 0u32;
                FillConsoleOutputCharacterW(
                    out,
                    b' ' as u16,
                    cells,
                    COORD { X: 0, Y: 0 },
                    &mut written,
                );
                FillConsoleOutputAttribute(out, attr, cells, COORD { X: 0, Y: 0 }, &mut written);
                SetConsoleCursorPosition(out, COORD { X: 0, Y: 0 });
            }
            SetConsoleTextAttribute(out, attr);
        }
        for (text, tone) in lines {
            let fg = match tone {
                ConsoleTone::Header => FG_CYAN,
                ConsoleTone::Text => FG_WHITE,
                ConsoleTone::Success => FG_GREEN,
                ConsoleTone::Error => FG_YELLOW,
            };
            SetConsoleTextAttribute(out, BG_BLUE | fg);
            let w: Vec<u16> = text.encode_utf16().collect();
            let mut written = 0u32;
            WriteConsoleW(
                out,
                w.as_ptr(),
                w.len() as u32,
                &mut written,
                std::ptr::null(),
            );
            let nl: [u16; 2] = [b'\r' as u16, b'\n' as u16];
            WriteConsoleW(out, nl.as_ptr(), nl.len() as u32, &mut written, std::ptr::null());
        }
        SetConsoleTextAttribute(out, BG_BLUE | FG_WHITE);
    }
    if hold_secs > 0 {
        std::thread::sleep(std::time::Duration::from_secs(hold_secs));
    }
}

fn push_bcd(
    out: &mut Vec<(String, String)>,
    id: &mut String,
    desc: &mut String,
    is_os: &mut bool,
) {
    if !id.is_empty() && !desc.is_empty() && *is_os {
        out.push((id.clone(), desc.clone()));
    }
    id.clear();
    desc.clear();
    *is_os = false;
}

/// Загрузочные записи Windows из BCD: (идентификатор, описание).
/// Служебные записи без `osdevice` (диспетчер загрузки и т. п.) пропускаются.
pub fn bcd_entries() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Ok((true, text)) = run_hidden("bcdedit.exe", &["/enum", "/v"]) else {
        return out;
    };
    let mut id = String::new();
    let mut desc = String::new();
    let mut is_os = false;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            push_bcd(&mut out, &mut id, &mut desc, &mut is_os);
            continue;
        }
        // Формат bcdedit: «поле   значение» (без двоеточия). Названия полей
        // description/osdevice — латиница, а строка идентификатора локализована,
        // поэтому идентификатор — первое значение в фигурных скобках в блоке.
        let mut parts = line.splitn(2, char::is_whitespace);
        let key = parts.next().unwrap_or("").to_ascii_lowercase();
        let val = parts.next().unwrap_or("").trim();
        if id.is_empty() && val.starts_with('{') && val.ends_with('}') {
            id = val.to_string();
        } else if key == "description" {
            desc = val.to_string();
        } else if key == "osdevice" {
            is_os = true;
        }
    }
    push_bcd(&mut out, &mut id, &mut desc, &mut is_os);
    out
}

/// Перезагружает компьютер (shutdown.exe /r /t 0 /f).
pub fn reboot_pc() -> Result<String, String> {
    match run_hidden("shutdown.exe", &["/r", "/t", "0", "/f"]) {
        Ok((true, _)) => Ok("Перезагрузка запущена".into()),
        Ok((false, msg)) => Err(if msg.is_empty() {
            "shutdown.exe завершился с ошибкой".into()
        } else {
            msg
        }),
        Err(e) => Err(e),
    }
}

/// Сообщает системе, что изменились переменные окружения пользователя
/// (чтобы Проводник передал новые значения запускаемым процессам).
pub fn broadcast_environment_change() {
    let param = wide("Environment");
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            param.as_ptr() as isize,
            SMTO_ABORTIFHUNG,
            1000,
            std::ptr::null_mut(),
        );
    }
}

// ============================================================
//  Планировщик заданий: чтение состояния и переключение
// ============================================================

fn task_cache() -> &'static Mutex<Option<HashMap<String, bool>>> {
    static CACHE: OnceLock<Mutex<Option<HashMap<String, bool>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

pub fn invalidate_task_cache() {
    if let Ok(mut guard) = task_cache().lock() {
        *guard = None;
    }
}

/// Разбор одной строки CSV (поля в кавычках, кавычки удваиваются).
fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' {
            in_quotes = true;
        } else if c == ',' {
            fields.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    fields.push(cur);
    fields
}

fn load_task_states() -> HashMap<String, bool> {
    let mut map = HashMap::new();
    // chcp 65001 переводит вывод schtasks в UTF-8 и английские статусы (Ready/Disabled).
    let Ok((true, text)) = run_hidden(
        "cmd.exe",
        &["/c", "chcp 65001>nul & schtasks /Query /FO CSV /NH"],
    ) else {
        return map;
    };
    for line in text.lines() {
        let line = line.trim();
        if !line.starts_with('"') {
            continue;
        }
        let fields = parse_csv_line(line);
        if fields.len() < 3 {
            continue;
        }
        let name = fields[0].to_lowercase();
        let status = fields[fields.len() - 1].trim();
        let disabled = status.eq_ignore_ascii_case("disabled") || status == "Отключено";
        map.entry(name)
            .and_modify(|d: &mut bool| *d = *d && disabled)
            .or_insert(disabled);
    }
    map
}

/// Отключена ли задача планировщика (полный путь вида `\Microsoft\Windows\...`).
/// `None` — задачи нет в системе. Состояние всех задач кэшируется до изменения.
pub fn task_disabled(path: &str) -> Option<bool> {
    let key = path.to_lowercase();
    let mut guard = task_cache().lock().ok()?;
    if guard.is_none() {
        *guard = Some(load_task_states());
    }
    guard.as_ref()?.get(&key).copied()
}

/// Включает (`enabled = true`) или отключает задачу планировщика.
pub fn set_task_enabled(path: &str, enabled: bool) -> Result<(), String> {
    let flag = if enabled { "/Enable" } else { "/Disable" };
    let res = run_hidden("schtasks.exe", &["/Change", "/TN", path, flag]);
    invalidate_task_cache();
    match res {
        Ok((true, _)) => Ok(()),
        Ok((false, _)) => Err(format!(
            "не удалось {} задачу планировщика {} (она защищена Windows или нет прав)",
            if enabled { "включить" } else { "отключить" },
            path
        )),
        Err(e) => Err(e),
    }
}

// ============================================================
//  Процессы
// ============================================================

#[derive(Clone)]
pub struct ProcInfo {
    pub name: String,
    pub pid: u32,
    pub ws_mb: f32,
    pub cpu_secs: f64,
    pub cpu_pct: f32,
    pub threads: u32,
    pub path: String,
}

fn filetime_to_secs(ft: &FILETIME) -> f64 {
    (((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64) as f64 / 1e7
}

/// Имена запущенных процессов в нижнем регистре (без «.exe»).
pub fn running_process_names() -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::with_capacity(256);
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return out;
        }
        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut pe) != 0 {
            loop {
                let raw = from_wide(&pe.szExeFile);
                let lower = raw.to_lowercase();
                let name = lower.strip_suffix(".exe").unwrap_or(lower.as_str());
                if !name.is_empty() {
                    out.insert(name.to_string());
                }
                if Process32NextW(snap, &mut pe) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    out
}

/// Есть ли среди запущенных процессов хотя бы одно из имён (в нижнем регистре, без «.exe»).
/// Не строит HashSet всех процессов — быстрее для проверки игры или списка из 1–3 имён.
pub fn any_process_running(wanted: &[&str]) -> bool {
    if wanted.is_empty() {
        return false;
    }
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return false;
        }
        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = false;
        if Process32FirstW(snap, &mut pe) != 0 {
            loop {
                let raw = from_wide(&pe.szExeFile);
                let lower = if raw.is_ascii() {
                    let mut s = raw;
                    s.make_ascii_lowercase();
                    s
                } else {
                    raw.to_lowercase()
                };
                let name = lower.strip_suffix(".exe").unwrap_or(lower.as_str());
                if wanted.contains(&name) {
                    found = true;
                    break;
                }
                if Process32NextW(snap, &mut pe) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        found
    }
}

pub fn collect_processes() -> Vec<ProcInfo> {
    let mut out = Vec::with_capacity(256);
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return out;
        }
        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut pe) != 0 {
            loop {
                let pid = pe.th32ProcessID;
                if pid != 0 {
                    let name = from_wide(&pe.szExeFile);
                    let mut ws_mb = 0.0f32;
                    let mut cpu_secs = 0.0f64;
                    let mut path = String::new();

                    let mut h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid);
                    if h.is_null() {
                        h = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
                    }
                    if !h.is_null() {
                        let mut pmc: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
                        pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
                        if GetProcessMemoryInfo(h, &mut pmc, pmc.cb) != 0 {
                            ws_mb = (pmc.WorkingSetSize as f64 / 1_048_576.0) as f32;
                        }
                        let mut creation: FILETIME = std::mem::zeroed();
                        let mut exit: FILETIME = std::mem::zeroed();
                        let mut kernel: FILETIME = std::mem::zeroed();
                        let mut user: FILETIME = std::mem::zeroed();
                        if GetProcessTimes(h, &mut creation, &mut exit, &mut kernel, &mut user) != 0 {
                            cpu_secs = filetime_to_secs(&kernel) + filetime_to_secs(&user);
                        }
                        let mut buf = [0u16; 1024];
                        let mut len = buf.len() as u32;
                        if QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0 {
                            path = String::from_utf16_lossy(&buf[..len as usize]);
                        }
                        CloseHandle(h);
                    }

                    out.push(ProcInfo {
                        name,
                        pid,
                        ws_mb,
                        cpu_secs,
                        cpu_pct: 0.0,
                        threads: pe.cntThreads,
                        path,
                    });
                }
                if Process32NextW(snap, &mut pe) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    out.sort_by(|a, b| b.ws_mb.total_cmp(&a.ws_mb));
    out
}

pub fn kill_process(pid: u32) -> Result<String, String> {
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if h.is_null() {
            return Err(format!(
                "нет доступа к процессу (код {})",
                std::io::Error::last_os_error()
            ));
        }
        let ok = TerminateProcess(h, 1);
        CloseHandle(h);
        if ok != 0 {
            Ok(format!("Процесс PID {} завершён", pid))
        } else {
            Err(format!(
                "не удалось завершить процесс (код {})",
                std::io::Error::last_os_error()
            ))
        }
    }
}

// ============================================================
//  Системная сводка
// ============================================================

#[derive(Clone)]
pub struct SystemInfo {
    pub os_name: String,
    pub cpu_name: String,
    pub gpu_name: String,
    /// Загрузка видеокарты, 0–100 % (nvidia-smi или WMI GPU Engine).
    pub gpu_load_pct: f32,
    /// Текущая частота чипа GPU, МГц (nvidia-smi; 0 — недоступно).
    pub gpu_core_mhz: u32,
    /// Текущая частота памяти GPU, МГц (nvidia-smi; 0 — недоступно).
    pub gpu_mem_mhz: u32,
    pub ram_total_mb: f64,
    pub ram_used_mb: f64,
    /// Свободная (доступная) физическая память, МБ.
    pub ram_free_mb: f64,
    /// Кэшированная память (системный кэш), МБ.
    pub ram_cached_mb: f64,
    pub commit_used_mb: f64,
    pub commit_total_mb: f64,
    pub uptime_secs: u64,
    pub disk_total_gb: f64,
    pub disk_free_gb: f64,
    pub disk_free_pct: f32,
    pub temp_mb: f64,
    pub d3d_mb: f64,
    pub nv_mb: f64,
    pub power_plan: String,
    pub power_guid: String,
    pub cpu_count: usize,
    /// Номинальная тактовая частота процессора, МГц (0 — неизвестно).
    pub cpu_mhz: u32,
    /// Загрузка процессора за интервал между двумя замерами, 0–100 %.
    pub cpu_load_pct: f32,
    /// Сырые счётчики `GetSystemTimes` для расчёта следующего замера.
    cpu_idle_ticks: u64,
    cpu_kernel_ticks: u64,
    cpu_user_ticks: u64,
}

fn filetime_u64(ft: &FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64
}

/// (idle, kernel, user) в 100-нс тиках. В `kernel` время простоя входит.
fn system_cpu_times() -> (u64, u64, u64) {
    unsafe {
        let mut idle: FILETIME = std::mem::zeroed();
        let mut kernel: FILETIME = std::mem::zeroed();
        let mut user: FILETIME = std::mem::zeroed();
        if GetSystemTimes(&mut idle, &mut kernel, &mut user) == 0 {
            return (0, 0, 0);
        }
        (filetime_u64(&idle), filetime_u64(&kernel), filetime_u64(&user))
    }
}

fn dir_size(p: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            if let Ok(ft) = e.file_type() {
                if ft.is_dir() {
                    total += dir_size(&e.path());
                } else if ft.is_file() {
                    total += e.metadata().map(|m| m.len()).unwrap_or(0);
                }
            }
        }
    }
    total
}

pub fn temp_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("TEMP").unwrap_or_else(|_| "C:\\Windows\\Temp".into()))
}

pub fn paths_d3d() -> std::path::PathBuf {
    std::path::PathBuf::from(
        std::env::var("LOCALAPPDATA").unwrap_or_default() + "\\D3DSCache",
    )
}

pub fn paths_nv() -> std::path::PathBuf {
    std::path::PathBuf::from(
        std::env::var("LOCALAPPDATA").unwrap_or_default() + "\\NVIDIA\\DXCache",
    )
}

pub fn dir_size_mb(p: &Path) -> f64 {
    (dir_size(p) as f64 / 1_048_576.0 * 10.0).round() / 10.0
}

/// Удаляет содержимое папки (саму папку не трогает). Возвращает (освобождено байт, ошибок).
pub fn clean_dir(p: &Path) -> (u64, u32) {
    let mut freed = 0u64;
    let mut errs = 0u32;
    if !p.exists() {
        return (0, 0);
    }
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            let path = e.path();
            match e.file_type() {
                Ok(ft) if ft.is_dir() => {
                    let sz = dir_size(&path);
                    if std::fs::remove_dir_all(&path).is_ok() {
                        freed += sz;
                    } else {
                        errs += 1;
                    }
                }
                Ok(ft) if ft.is_file() => {
                    let len = e.metadata().map(|m| m.len()).unwrap_or(0);
                    if std::fs::remove_file(&path).is_ok() {
                        freed += len;
                    } else {
                        errs += 1;
                    }
                }
                _ => {}
            }
        }
    }
    (freed, errs)
}

/// Номера точек восстановления MyBoost (по описанию `MyBoost:*`), по возрастанию.
fn myboost_restore_points() -> Vec<u32> {
    let script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ProgressPreference='SilentlyContinue'; \
Get-CimInstance -Namespace root/default -ClassName SystemRestore -ErrorAction SilentlyContinue | \
Where-Object { $_.Description -like 'MyBoost:*' } | Sort-Object SequenceNumber | \
ForEach-Object { $_.SequenceNumber }";
    let Ok((true, out)) = run_hidden(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ],
    ) else {
        return Vec::new();
    };
    out.lines()
        .filter_map(|l| l.trim().trim_start_matches('\u{feff}').parse::<u32>().ok())
        .collect()
}

/// Удаляет конкретную точку восстановления через `SRRemoveRestorePoint`.
fn remove_restore_point(seq: u32) -> Result<(), String> {
    type SrRemoveRestorePoint = unsafe extern "system" fn(u32) -> u32;
    let dll: Vec<u16> = "srclient.dll"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let module = LoadLibraryW(dll.as_ptr());
        if module.is_null() {
            return Err("не удалось загрузить srclient.dll".into());
        }
        let proc = GetProcAddress(module, b"SRRemoveRestorePoint\0".as_ptr());
        let Some(proc) = proc else {
            FreeLibrary(module);
            return Err("в srclient.dll нет SRRemoveRestorePoint".into());
        };
        let func: SrRemoveRestorePoint = std::mem::transmute(proc);
        let code = func(seq);
        FreeLibrary(module);
        if code == 0 {
            Ok(())
        } else {
            Err(format!("SRRemoveRestorePoint({}) вернул {}", seq, code))
        }
    }
}

/// Оставляет только самую свежую точку восстановления MyBoost: старые удаляются,
/// чтобы каждая очередная «Применить» заменяла предыдущую, а не копила точки.
fn prune_old_myboost_restore_points() {
    let points = myboost_restore_points();
    if points.len() <= 1 {
        return;
    }
    for seq in &points[..points.len() - 1] {
        let _ = remove_restore_point(*seq);
    }
}

/// Создаёт точку восстановления Windows с указанным описанием.
/// На время вызова снимает суточное ограничение частоты точек восстановления
/// (`SystemRestorePointCreationFrequency`), затем возвращает прежнее значение.
/// Предыдущие точки восстановления MyBoost заменяются новой (остаётся одна).
pub fn create_restore_point(description: &str) -> Result<(), String> {
    const SR_KEY: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\SystemRestore";
    let prev_freq = reg_get_u32(Hive::Hklm, SR_KEY, "SystemRestorePointCreationFrequency");
    let _ = reg_set_u32(Hive::Hklm, SR_KEY, "SystemRestorePointCreationFrequency", 0);
    let desc = description.replace('\'', "''");
    let script = format!(
        "[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ProgressPreference='SilentlyContinue'; \
try {{ Checkpoint-Computer -Description '{desc}' -RestorePointType 'MODIFY_SETTINGS' -ErrorAction Stop; Write-Output 'OK' }} \
catch {{ Write-Output ('ERR:' + $_.Exception.Message); exit 1 }}"
    );
    let result = match run_hidden(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ],
    ) {
        Ok((true, _)) => Ok(()),
        Ok((false, out)) => {
            let msg = out
                .lines()
                .find_map(|l| l.trim().trim_start_matches('\u{feff}').strip_prefix("ERR:"))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    if out.trim().is_empty() {
                        "Checkpoint-Computer завершился с ошибкой".to_string()
                    } else {
                        out.trim().trim_start_matches('\u{feff}').to_string()
                    }
                });
            Err(msg)
        }
        Err(e) => Err(e),
    };
    match prev_freq {
        Some(v) => {
            let _ = reg_set_u32(Hive::Hklm, SR_KEY, "SystemRestorePointCreationFrequency", v);
        }
        None => {
            let _ = reg_delete_val(Hive::Hklm, SR_KEY, "SystemRestorePointCreationFrequency");
        }
    }
    if result.is_ok() {
        prune_old_myboost_restore_points();
    }
    result
}

/// Выполняет PowerShell-скрипт от имени SYSTEM через временную задачу планировщика.
/// Нужен для защищённых ключей реестра (например, Tamper Protection в Defender),
/// которые администратор не может изменить напрямую. Возвращает вывод скрипта;
/// ошибка скрипта возвращается как `Err`.
pub fn run_ps_as_system(script: &str, tag: &str) -> Result<String, String> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let win_dir = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let temp = std::path::PathBuf::from(win_dir).join("Temp");
    let base = format!("MyBoost_sys_{}_{}_{}", tag, pid, n);
    let ps1 = temp.join(format!("{}.ps1", base));
    let out = temp.join(format!("{}.out", base));
    let task = format!("MyBoostSys_{}_{}_{}", tag, pid, n);

    let out_q = out.to_string_lossy().replace('\'', "''");
    let wrapped = format!(
        "[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ProgressPreference='SilentlyContinue'; $ErrorActionPreference='Stop'; \
try {{ $__r = & {{ {script} }} | Out-String; [IO.File]::WriteAllText('{out_q}', ('OK' + [Environment]::NewLine + $__r), [Text.Encoding]::UTF8) }} \
catch {{ [IO.File]::WriteAllText('{out_q}', ('ERR' + [Environment]::NewLine + $_.Exception.Message), [Text.Encoding]::UTF8) }}"
    );
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(wrapped.as_bytes());
    std::fs::write(&ps1, &bytes).map_err(|e| format!("не удалось записать скрипт SYSTEM: {}", e))?;

    let tr = format!(
        "powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File \"{}\"",
        ps1.to_string_lossy()
    );
    let create = run_hidden(
        "schtasks.exe",
        &[
            "/Create", "/TN", &task, "/TR", &tr, "/SC", "ONCE", "/ST", "23:59", "/RU", "SYSTEM",
            "/RL", "HIGHEST", "/F",
        ],
    );
    let ok_create = matches!(&create, Ok((true, _)));
    if !ok_create {
        let _ = std::fs::remove_file(&ps1);
        return Err(match create {
            Ok((_, m)) if !m.is_empty() => format!("не удалось создать задачу SYSTEM: {}", m),
            Ok(_) => "не удалось создать задачу SYSTEM".into(),
            Err(e) => e,
        });
    }
    let _ = run_hidden("schtasks.exe", &["/Run", "/TN", &task]);

    let mut result: Option<String> = None;
    for _ in 0..150 {
        std::thread::sleep(std::time::Duration::from_millis(200));
        if let Ok(text) = std::fs::read_to_string(&out) {
            result = Some(text);
            break;
        }
    }
    let _ = run_hidden("schtasks.exe", &["/Delete", "/TN", &task, "/F"]);
    let _ = std::fs::remove_file(&ps1);
    let _ = std::fs::remove_file(&out);

    let Some(text) = result else {
        return Err("скрипт SYSTEM не завершился за 30 секунд".into());
    };
    let text = text.trim_start_matches('\u{feff}');
    if let Some(rest) = text.strip_prefix("OK") {
        Ok(rest.trim_start_matches(['\r', '\n']).trim().to_string())
    } else if let Some(rest) = text.strip_prefix("ERR") {
        let msg = rest.trim_start_matches(['\r', '\n']).trim();
        Err(if msg.is_empty() {
            "скрипт SYSTEM завершился с ошибкой".into()
        } else {
            msg.to_string()
        })
    } else {
        Err(format!("неожиданный ответ скрипта SYSTEM: {}", text.trim()))
    }
}

pub fn run_hidden(program: &str, args: &[&str]) -> Result<(bool, String), String> {
    let mut cmd = Command::new(program);
    cmd.args(args).creation_flags(CREATE_NO_WINDOW);
    match cmd.output() {
        Ok(o) => {
            let mut text = String::from_utf8_lossy(&o.stdout).trim().to_string();
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            if !err.is_empty() {
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(&err);
            }
            Ok((o.status.success(), text))
        }
        Err(e) => Err(format!("{}: {}", program, e)),
    }
}

pub fn run_ps(script: &str) -> String {
    let full = format!(
        "[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ProgressPreference='SilentlyContinue'; {}",
        script
    );
    match run_hidden(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &full,
        ],
    ) {
        Ok((_, text)) => text,
        Err(_) => String::new(),
    }
}

/// Свободная и кэшированная память в МБ через `GetPerformanceInfo` (быстро, без WMI).
fn performance_memory_mb() -> (f64, f64) {
    unsafe {
        let mut pi: PERFORMANCE_INFORMATION = std::mem::zeroed();
        pi.cb = std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32;
        if GetPerformanceInfo(&mut pi, pi.cb) != 0 && pi.PageSize > 0 {
            let mb_per_page = pi.PageSize as f64 / 1_048_576.0;
            return (
                pi.PhysicalAvailable as f64 * mb_per_page,
                pi.SystemCache as f64 * mb_per_page,
            );
        }
    }
    (0.0, 0.0)
}

/// Размер системного кэша (включая standby-список), МБ.
pub fn system_cache_mb() -> f64 {
    performance_memory_mb().1
}

fn nvidia_smi_path() -> &'static str {
    static PATH: OnceLock<String> = OnceLock::new();
    PATH.get_or_init(|| {
        let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        let smi_path = Path::new(&sysroot)
            .join("System32")
            .join("nvidia-smi.exe");
        if smi_path.is_file() {
            smi_path.to_string_lossy().into_owned()
        } else {
            "nvidia-smi.exe".to_string()
        }
    })
}

/// Метрики GPU за один вызов `nvidia-smi`: (загрузка %, частота чипа МГц, частота памяти МГц).
/// Если `nvidia-smi` недоступен, загрузка берётся через WMI GPU Engine, частоты — 0.
/// WMI-запрос кэшируется на 15 секунд: запуск PowerShell каждые 2 секунды
/// на системах без NVIDIA слишком дорогой.
fn gpu_metrics() -> (f32, u32, u32) {
    if let Ok((true, out)) = run_hidden(
        nvidia_smi_path(),
        &[
            "--query-gpu=utilization.gpu,clocks.current.graphics,clocks.current.memory",
            "--format=csv,noheader,nounits",
        ],
    ) {
        if let Some(line) = out.lines().find(|l| !l.trim().is_empty()) {
            let mut parts = line.split(',').map(|s| s.trim());
            if let Some(load_tok) = parts.next() {
                if let Ok(load) = load_tok.parse::<f32>() {
                    let core = parts
                        .next()
                        .and_then(|s| s.parse::<u32>().ok())
                        .unwrap_or(0);
                    let mem = parts
                        .next()
                        .and_then(|s| s.parse::<u32>().ok())
                        .unwrap_or(0);
                    return (load.clamp(0.0, 100.0), core, mem);
                }
            }
        }
    }
    static FALLBACK: OnceLock<Mutex<Option<(Instant, (f32, u32, u32))>>> = OnceLock::new();
    let cache = FALLBACK.get_or_init(|| Mutex::new(None));
    let now = Instant::now();
    if let Ok(guard) = cache.lock() {
        if let Some((at, val)) = *guard {
            if now.duration_since(at) < Duration::from_secs(15) {
                return val;
            }
        }
    }
    let raw = run_ps(
        "(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -ErrorAction SilentlyContinue | Measure-Object -Property UtilizationPercentage -Sum).Sum",
    );
    let load = raw
        .trim()
        .trim_start_matches('\u{feff}')
        .trim()
        .parse::<f32>()
        .unwrap_or(0.0)
        .clamp(0.0, 100.0);
    let result = (load, 0, 0);
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((now, result));
    }
    result
}

pub fn collect_system(slow: bool, prev: Option<&SystemInfo>) -> SystemInfo {
    let mut ram_total_mb = 0.0;
    let mut ram_used_mb = 0.0;
    let mut commit_used_mb = 0.0;
    let mut commit_total_mb = 0.0;
    unsafe {
        let mut ms: MEMORYSTATUSEX = std::mem::zeroed();
        ms.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut ms) != 0 {
            ram_total_mb = ms.ullTotalPhys as f64 / 1_048_576.0;
            ram_used_mb = (ms.ullTotalPhys - ms.ullAvailPhys) as f64 / 1_048_576.0;
            commit_total_mb = ms.ullTotalPageFile as f64 / 1_048_576.0;
            commit_used_mb = (ms.ullTotalPageFile - ms.ullAvailPageFile) as f64 / 1_048_576.0;
        }
    }
    let uptime_secs = unsafe { GetTickCount64() / 1000 };

    // Загрузка ЦП = 100% − доля idle в разнице счётчиков двух замеров.
    // kernel time уже включает idle, поэтому total = Δkernel + Δuser.
    let (idle_ticks, kernel_ticks, user_ticks) = system_cpu_times();
    let cpu_load_pct = prev.map_or(0.0, |p| {
        let d_idle = idle_ticks.saturating_sub(p.cpu_idle_ticks);
        let d_kernel = kernel_ticks.saturating_sub(p.cpu_kernel_ticks);
        let d_user = user_ticks.saturating_sub(p.cpu_user_ticks);
        let total = d_kernel + d_user;
        if total == 0 {
            p.cpu_load_pct
        } else {
            ((1.0 - d_idle as f64 / total as f64).clamp(0.0, 1.0) * 100.0) as f32
        }
    });

    let mut disk_total_gb = 0.0;
    let mut disk_free_gb = 0.0;
    unsafe {
        let drive = wide("C:\\");
        let mut free_avail = 0u64;
        let mut total = 0u64;
        let mut total_free = 0u64;
        if GetDiskFreeSpaceExW(drive.as_ptr(), &mut free_avail, &mut total, &mut total_free) != 0 {
            disk_total_gb = total as f64 / 1_073_741_824.0;
            disk_free_gb = total_free as f64 / 1_073_741_824.0;
        }
    }
    let disk_free_pct = if disk_total_gb > 0.0 {
        (disk_free_gb / disk_total_gb * 100.0) as f32
    } else {
        0.0
    };
    let (ram_free_mb, ram_cached_mb) = performance_memory_mb();
    let (gpu_load_pct, gpu_core_mhz, gpu_mem_mhz) = gpu_metrics();

    let mut info = SystemInfo {
        os_name: String::new(),
        cpu_name: String::new(),
        gpu_name: String::new(),
        gpu_load_pct,
        gpu_core_mhz,
        gpu_mem_mhz,
        ram_total_mb,
        ram_used_mb,
        ram_free_mb,
        ram_cached_mb,
        commit_used_mb,
        commit_total_mb,
        uptime_secs,
        disk_total_gb,
        disk_free_gb,
        disk_free_pct,
        temp_mb: 0.0,
        d3d_mb: 0.0,
        nv_mb: 0.0,
        power_plan: String::new(),
        power_guid: String::new(),
        cpu_count: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(8),
        cpu_mhz: 0,
        cpu_load_pct,
        cpu_idle_ticks: idle_ticks,
        cpu_kernel_ticks: kernel_ticks,
        cpu_user_ticks: user_ticks,
    };

    if slow {
        const NT: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
        let product = reg_get_str(Hive::Hklm, NT, "ProductName").unwrap_or_else(|| "Windows".into());
        let disp = reg_get_str(Hive::Hklm, NT, "DisplayVersion").unwrap_or_default();
        let build = reg_get_str(Hive::Hklm, NT, "CurrentBuild").unwrap_or_default();
        info.os_name = if disp.is_empty() {
            format!("{} (сборка {})", product, build)
        } else {
            format!("{} {} (сборка {})", product, disp, build)
        };
        info.cpu_name = reg_get_str(
            Hive::Hklm,
            "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0",
            "ProcessorNameString",
        )
        .unwrap_or_else(|| "Неизвестный ЦП".into())
        .trim()
        .to_string();
        info.cpu_mhz = reg_get_u32(
            Hive::Hklm,
            "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0",
            "~MHz",
        )
        .unwrap_or(0);
        info.gpu_name = reg_get_str(
            Hive::Hklm,
            "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0000",
            "DriverDesc",
        )
        .unwrap_or_else(|| "Неизвестно".into());
        // Размеры кэшей считаются отдельным фоновым потоком (см. CleanupSizes),
        // чтобы не задерживать первый снимок системы на «Главной».
        let (plan, plan_guid) = active_power_plan();
        info.power_plan = if plan.is_empty() {
            "Неизвестно".into()
        } else {
            plan
        };
        info.power_guid = plan_guid;
    }
    // Медленный замер обновляет статичные поля сам; живой — берёт их из прошлого снимка.
    // Размеры кэшей приходят отдельным сообщением, поэтому всегда сохраняем их из прошлого.
    if let Some(p) = prev {
        info.temp_mb = p.temp_mb;
        info.d3d_mb = p.d3d_mb;
        info.nv_mb = p.nv_mb;
        if !slow {
            info.os_name = p.os_name.clone();
            info.cpu_name = p.cpu_name.clone();
            info.cpu_mhz = p.cpu_mhz;
            info.gpu_name = p.gpu_name.clone();
            info.power_plan = p.power_plan.clone();
            info.power_guid = p.power_guid.clone();
        }
    }
    info
}

/// Разворачивает MUI-ссылку вида `@C:\Windows\...\powrprof.dll,-19` в локализованную строку.
fn resolve_mui_string(raw: &str) -> Option<String> {
    if !raw.starts_with('@') {
        return Some(raw.to_string());
    }
    // В реестре путь часто записан как `@%SystemRoot%\system32\powrprof.dll,-19`;
    // SHLoadIndirectString не раскрывает переменные окружения сам.
    let lower = raw.to_ascii_lowercase();
    let source = if let Some(pos) = lower.find("%systemroot%") {
        let sysroot = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        let token_len = "%systemroot%".len();
        let mut s = String::with_capacity(raw.len() + sysroot.len());
        s.push_str(&raw[..pos]);
        s.push_str(&sysroot);
        s.push_str(&raw[pos + token_len..]);
        s
    } else {
        raw.to_string()
    };
    let load = |spec: &str| -> Option<String> {
        let src = wide(spec);
        let mut buf = [0u16; 512];
        let hr = unsafe {
            SHLoadIndirectString(
                src.as_ptr(),
                buf.as_mut_ptr(),
                buf.len() as u32,
                std::ptr::null(),
            )
        };
        if hr < 0 {
            return None;
        }
        let text = from_wide(&buf);
        let text = text.trim();
        if text.is_empty() {
            None
        } else {
            Some(text.to_string())
        }
    };
    if let Some(text) = load(&source) {
        return Some(text);
    }
    // Некоторые значения в реестре содержат после ресурса текст-подсказку
    // (`@...dll,-19,Ultimate Performance`) — SHLoadIndirectString его не принимает.
    if let Some(first) = source.find(',') {
        if let Some(second) = source[first + 1..].find(',').map(|i| first + 1 + i) {
            if let Some(text) = load(&source[..second]) {
                return Some(text);
            }
        }
    }
    None
}

/// Активная схема электропитания: (локализованное название, GUID).
/// Быстрый путь — реестр + SHLoadIndirectString; WMI/PowerShell только как резерв.
fn active_power_plan() -> (String, String) {
    const KEY: &str = "SYSTEM\\CurrentControlSet\\Control\\Power\\User\\PowerSchemes";
    let mut guid = reg_get_str(Hive::Hklm, KEY, "ActivePowerScheme")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let mut name = String::new();
    if !guid.is_empty() {
        let sub = format!("{}\\{}", KEY, guid);
        if let Some(raw) = reg_get_str(Hive::Hklm, &sub, "FriendlyName") {
            if let Some(resolved) = resolve_mui_string(&raw) {
                name = resolved;
            }
        }
    }
    if name.is_empty() {
        name = run_ps(
            "(Get-CimInstance -Namespace root/cimv2/power -ClassName Win32_PowerPlan -Filter 'IsActive=True').ElementName",
        )
        .trim()
        .trim_start_matches('\u{feff}')
        .to_string();
    }
    if guid.is_empty() {
        if let Ok((_, out)) = run_hidden("powercfg.exe", &["/getactivescheme"]) {
            guid = out
                .split_whitespace()
                .map(|t| t.trim_matches(|c: char| !c.is_ascii_hexdigit() && c != '-'))
                .find(|t| t.len() == 36 && t.matches('-').count() == 4)
                .unwrap_or("")
                .to_ascii_lowercase();
        }
    }
    (name, guid)
}

/// Суммарный размер временных файлов и кэшей шейдеров, МБ (для «Главной»).
/// Три каталога обходятся параллельно, чтобы не ждать самый большой из них.
pub fn collect_cleanup_sizes() -> (f64, f64, f64) {
    std::thread::scope(|s| {
        let temp = s.spawn(|| dir_size_mb(&temp_dir()));
        let d3d = s.spawn(|| dir_size_mb(&paths_d3d()));
        let nv = dir_size_mb(&paths_nv());
        (
            temp.join().unwrap_or(0.0),
            d3d.join().unwrap_or(0.0),
            nv,
        )
    })
}

// ============================================================
//  Службы
// ============================================================

#[derive(Clone)]
pub struct SvcInfo {
    pub name: String,
    pub display: String,
    pub state: String,
    pub start: String,
    pub path: String,
}

pub fn collect_services() -> Vec<SvcInfo> {
    let raw = run_ps(
        "Get-CimInstance Win32_Service | Select-Object Name,DisplayName,State,StartMode,PathName | ConvertTo-Json -Compress",
    );
    let clean = raw.trim().trim_start_matches('\u{feff}').trim();
    let val: serde_json::Value = match serde_json::from_str(clean) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let arr: Vec<&serde_json::Value> = match &val {
        serde_json::Value::Array(a) => a.iter().collect(),
        serde_json::Value::Object(_) => vec![&val],
        _ => Vec::new(),
    };
    let mut out: Vec<SvcInfo> = arr
        .iter()
        .map(|v| SvcInfo {
            name: v.get("Name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            display: v.get("DisplayName").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            state: v.get("State").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            start: v.get("StartMode").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            path: v.get("PathName").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        })
        .collect();
    out.sort_by_cached_key(|s| s.display.to_lowercase());
    out
}

#[derive(Clone, Copy)]
pub enum SvcAction {
    Start,
    Stop,
    StartAuto,
    StartManual,
    StartDisabled,
}

pub fn run_sc(args: &[&str]) -> Result<String, String> {
    match run_hidden("sc.exe", args) {
        Ok((true, _)) => Ok("Готово".into()),
        Ok((false, msg)) => Err(if msg.is_empty() { "sc.exe завершился с ошибкой".into() } else { msg }),
        Err(e) => Err(e),
    }
}

pub fn service_action(name: &str, action: SvcAction) -> Result<String, String> {
    let label = match action {
        SvcAction::Start => format!("Служба {} запускается", name),
        SvcAction::Stop => format!("Служба {} останавливается", name),
        SvcAction::StartAuto => format!("Служба {}: автозапуск", name),
        SvcAction::StartManual => format!("Служба {}: ручной запуск", name),
        SvcAction::StartDisabled => format!("Служба {} отключена", name),
    };
    match action {
        SvcAction::Start => run_sc(&["start", name]),
        SvcAction::Stop => run_sc(&["stop", name]),
        SvcAction::StartAuto => run_sc(&["config", name, "start=", "auto"]),
        SvcAction::StartManual => run_sc(&["config", name, "start=", "demand"]),
        SvcAction::StartDisabled => run_sc(&["config", name, "start=", "disabled"]),
    }
    .map(|_| label)
}

// ============================================================
//  Автозагрузка
// ============================================================

#[derive(Clone)]
pub enum StartupSource {
    Registry { hive: Hive, key: String, value: String },
    File(String),
    /// Задача планировщика с триггером входа в систему / загрузки.
    ScheduledTask { path: String },
}

#[derive(Clone)]
pub struct StartupItem {
    pub name: String,
    pub cmd: String,
    pub location: String,
    pub source: StartupSource,
}

impl StartupItem {
    /// Задача планировщика (отключается, а не удаляется).
    pub fn is_task(&self) -> bool {
        matches!(self.source, StartupSource::ScheduledTask { .. })
    }
}

fn decode_sz(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes.len() % 2 == 0 {
        let u: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&u).trim_end_matches('\0').to_string()
    } else {
        String::from_utf8_lossy(bytes).to_string()
    }
}

pub fn collect_startup() -> Vec<StartupItem> {
    let mut items = Vec::new();
    // Все ветки реестра, откуда Windows запускает программы при входе в систему.
    let keys: [(Hive, &str, &str); 8] = [
        (Hive::Hkcu, "Software\\Microsoft\\Windows\\CurrentVersion\\Run", "Реестр · пользователь"),
        (Hive::Hklm, "Software\\Microsoft\\Windows\\CurrentVersion\\Run", "Реестр · система"),
        (
            Hive::Hklm,
            "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run",
            "Реестр · система (32 бит)",
        ),
        (
            Hive::Hkcu,
            "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce",
            "Реестр RunOnce · пользователь",
        ),
        (
            Hive::Hklm,
            "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce",
            "Реестр RunOnce · система",
        ),
        (
            Hive::Hklm,
            "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\RunOnce",
            "Реестр RunOnce · система (32 бит)",
        ),
        (
            Hive::Hkcu,
            "Software\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer\\Run",
            "Политика Run · пользователь",
        ),
        (
            Hive::Hklm,
            "Software\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer\\Run",
            "Политика Run · система",
        ),
    ];
    for (hive, path, loc) in keys {
        if let Ok(key) = root(hive).open_subkey(path) {
            for (name, val) in key.enum_values().flatten() {
                let display_name = if name.is_empty() { "(без имени)".to_string() } else { name.clone() };
                items.push(StartupItem {
                    name: display_name,
                    cmd: decode_sz(&val.bytes),
                    location: loc.to_string(),
                    source: StartupSource::Registry {
                        hive,
                        key: path.to_string(),
                        value: name,
                    },
                });
            }
        }
    }
    let folders: [(Option<String>, &str); 2] = [
        (
            std::env::var("APPDATA")
                .ok()
                .map(|p| format!("{}\\Microsoft\\Windows\\Start Menu\\Programs\\Startup", p)),
            "Папка автозагрузки · пользователь",
        ),
        (
            std::env::var("ProgramData")
                .ok()
                .map(|p| format!("{}\\Microsoft\\Windows\\Start Menu\\Programs\\Startup", p)),
            "Папка автозагрузки · система",
        ),
    ];
    for (dir, loc) in folders {
        if let Some(dir) = dir {
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for e in rd.flatten() {
                    let fname = e.file_name().to_string_lossy().to_string();
                    if fname.eq_ignore_ascii_case("desktop.ini") {
                        continue;
                    }
                    let p = e.path();
                    let name = p
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| fname.clone());
                    items.push(StartupItem {
                        name,
                        cmd: p.to_string_lossy().to_string(),
                        location: loc.to_string(),
                        source: StartupSource::File(p.to_string_lossy().to_string()),
                    });
                }
            }
        }
    }
    items.extend(collect_startup_tasks());
    items
}

/// Задачи планировщика, автоматически запускаемые при входе в систему или загрузке ПК.
fn collect_startup_tasks() -> Vec<StartupItem> {
    let raw = run_ps(
        "$out = @(Get-ScheduledTask | Where-Object { $_.State -ne 'Disabled' } | ForEach-Object { \
$t = $_; \
$tr = @($t.Triggers | Where-Object { $_.CimClass.CimClassName -match 'LogonTrigger|BootTrigger' }); \
if ($tr.Count -eq 0) { return }; \
$act = @($t.Actions) | Select-Object -First 1; \
$cmd = ''; \
if ($act) { if ($act.Execute) { $cmd = (([string]$act.Execute + ' ' + [string]$act.Arguments).Trim()) } elseif ($act.ClassId) { $cmd = 'COM-обработчик: ' + [string]$act.ClassId } }; \
if (-not $cmd) { $cmd = [string]$t.Description }; \
[pscustomobject]@{ Name = [string]$t.TaskName; Full = [string]($t.TaskPath + $t.TaskName); Cmd = $cmd } }); \
ConvertTo-Json -InputObject $out -Compress -Depth 3",
    );
    let clean = raw.trim().trim_start_matches('\u{feff}').trim();
    let Ok(val) = serde_json::from_str::<serde_json::Value>(clean) else {
        return Vec::new();
    };
    let arr: Vec<&serde_json::Value> = match &val {
        serde_json::Value::Array(a) => a.iter().collect(),
        serde_json::Value::Object(_) => vec![&val],
        _ => Vec::new(),
    };
    arr.iter()
        .filter_map(|v| {
            let name = v.get("Name").and_then(|x| x.as_str())?.trim().to_string();
            let full = v.get("Full").and_then(|x| x.as_str())?.trim().to_string();
            if name.is_empty() || full.is_empty() {
                return None;
            }
            let cmd = v
                .get("Cmd")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            Some(StartupItem {
                name,
                cmd,
                location: "Планировщик задач".to_string(),
                source: StartupSource::ScheduledTask { path: full },
            })
        })
        .collect()
}

pub fn delete_startup(item: &StartupItem) -> Result<String, String> {
    match &item.source {
        StartupSource::Registry { hive, key, value } => {
            let k = root(*hive)
                .open_subkey_with_flags(key, KEY_SET_VALUE)
                .map_err(|e| format!("реестр {}: {}", key, e))?;
            k.delete_value(value)
                .map_err(|e| format!("не удалось удалить «{}»: {}", item.name, e))?;
        }
        StartupSource::File(p) => {
            std::fs::remove_file(p).map_err(|e| format!("не удалось удалить {}: {}", p, e))?;
        }
        StartupSource::ScheduledTask { path } => {
            set_task_enabled(path, false)?;
            return Ok(format!("Задача отключена: {}", item.name));
        }
    }
    Ok(format!("Убрано из автозагрузки: {}", item.name))
}

#[cfg(test)]
mod power_plan_tests {
    use super::*;

    #[test]
    fn active_power_plan_is_detected() {
        let (name, _guid) = active_power_plan();
        assert!(!name.is_empty());
    }
}

#[cfg(test)]
mod restore_point_tests {
    use super::*;

    #[test]
    #[ignore = "создаёт новую точку восстановления и удаляет старые точки MyBoost; запускать вручную"]
    fn live_create_restore_point_replaces_old() {
        create_restore_point("MyBoost: перед применением твиков").unwrap();
        let points = myboost_restore_points();
        println!("MyBoost restore points after replace: {:?}", points);
        assert_eq!(points.len(), 1);
    }
}
