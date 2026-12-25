//! Твики, перенесённые из Win 10 Tweaker 20.6, которых не было в MyBoost.
//!
//! Все функции чтения/применения собраны здесь, а карточки описаны в `tweaks.rs`.
//! Опасные твики помечены `warn: true` в каталоге (в UI — красный восклицательный знак).

use crate::sys::{self, Hive};
use crate::tweaks::{all_tasks_disabled, set_tasks_disabled, svc_key, svc_start};

// ============================================================
//  Конфиденциальность (Win 10 Tweaker)
// ============================================================

const W10T_ADVERTISING: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\AdvertisingInfo";
const W10T_ADVERTISING_POL: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\AdvertisingInfo";
const W10T_CDM: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager";
const W10T_CDM_VALUES: &[&str] = &[
    "SubscribedContent-338393Enabled",
    "SubscribedContent-353694Enabled",
    "SubscribedContent-353696Enabled",
    "SubscribedContent-338387Enabled",
    "SubscribedContent-338388Enabled",
    "SubscribedContent-338389Enabled",
    "SubscribedContent-310093Enabled",
    "SilentInstalledAppsEnabled",
    "PreInstalledAppsEnabled",
    "OemPreInstalledAppsEnabled",
];

/// Рекламный идентификатор и рекламные рекомендации (Win 10 Tweaker: Confidentiality1).
pub fn read_w10t_ad_id() -> Option<bool> {
    let enabled = sys::reg_get_u32(Hive::Hkcu, W10T_ADVERTISING, "Enabled");
    let policy = sys::reg_get_u32(Hive::Hklm, W10T_ADVERTISING_POL, "DisabledByGroupPolicy");
    let ads = sys::reg_get_u32(Hive::Hkcu, W10T_CDM, "SubscribedContent-338393Enabled");
    Some(enabled == Some(0) || policy == Some(1) || ads == Some(0))
}

pub fn apply_w10t_ad_id(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hkcu, W10T_ADVERTISING, "Enabled", 0)?;
        sys::reg_set_u32(Hive::Hklm, W10T_ADVERTISING_POL, "DisabledByGroupPolicy", 1)?;
        for name in W10T_CDM_VALUES {
            sys::reg_set_u32(Hive::Hkcu, W10T_CDM, name, 0)?;
        }
    } else {
        sys::reg_set_u32(Hive::Hkcu, W10T_ADVERTISING, "Enabled", 1)?;
        sys::reg_set_u32(Hive::Hklm, W10T_ADVERTISING_POL, "DisabledByGroupPolicy", 0)?;
        for name in W10T_CDM_VALUES {
            sys::reg_delete_val(Hive::Hkcu, W10T_CDM, name)?;
        }
    }
    Ok(())
}

const W10T_NV_TELEMETRY: &str = "NvTelemetryContainer";
const W10T_NV_TASKS: &[&str] = &[
    "\\NvTmRep_{B2FE1952-0186-46C3-BAEC-A80AA35AC5B8}",
    "\\NvTmRepOnLogon_{B2FE1952-0186-46C3-BAEC-A80AA35AC5B8}",
    "\\NvTmMon_{B2FE1952-0186-46C3-BAEC-A80AA35AC5B8}",
];

/// Телеметрия NVIDIA: служба NvTelemetryContainer и её задачи (Confidentiality4).
pub fn read_w10t_nv_telemetry() -> Option<bool> {
    let svc = svc_start(W10T_NV_TELEMETRY);
    let tasks = all_tasks_disabled(W10T_NV_TASKS);
    if svc.is_none() && tasks.is_none() {
        return None;
    }
    let svc_off = svc.is_none_or(|s| s == 4);
    let tasks_off = tasks.unwrap_or(true);
    Some(svc_off && tasks_off)
}

pub fn apply_w10t_nv_telemetry(on: bool) -> Result<(), String> {
    if svc_start(W10T_NV_TELEMETRY).is_some() {
        sys::reg_set_u32(
            Hive::Hklm,
            &svc_key(W10T_NV_TELEMETRY),
            "Start",
            if on { 4 } else { 2 },
        )?;
        if on {
            let _ = sys::run_sc(&["stop", W10T_NV_TELEMETRY]);
        }
    }
    set_tasks_disabled(W10T_NV_TASKS, on)
}

const W10T_POLICY_DEVICE_SYSTEM: &str = "SOFTWARE\\Microsoft\\PolicyManager\\current\\device\\System";

/// Экспериментальные вмешательства Microsoft (Confidentiality15).
pub fn read_w10t_experiments() -> Option<bool> {
    Some(
        sys::reg_get_u32(
            Hive::Hklm,
            W10T_POLICY_DEVICE_SYSTEM,
            "AllowExperimentation",
        ) == Some(0),
    )
}

pub fn apply_w10t_experiments(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(
            Hive::Hklm,
            W10T_POLICY_DEVICE_SYSTEM,
            "AllowExperimentation",
            0,
        )
    } else {
        sys::reg_delete_val(
            Hive::Hklm,
            W10T_POLICY_DEVICE_SYSTEM,
            "AllowExperimentation",
        )
    }
}

const W10T_TASK_SPEECH: &[&str] = &["\\Microsoft\\Windows\\Speech\\SpeechModelDownloadTask"];

/// Фоновое обновление синтеза речи (Confidentiality13).
pub fn read_w10t_speech_task() -> Option<bool> {
    all_tasks_disabled(W10T_TASK_SPEECH)
}

pub fn apply_w10t_speech_task(on: bool) -> Result<(), String> {
    set_tasks_disabled(W10T_TASK_SPEECH, on)
}

const W10T_OFFICE_TASKS: &[&str] = &[
    "\\Microsoft\\Office\\Office ClickToRun Service Monitor",
    "\\Microsoft\\Office\\OfficeTelemetry\\AgentFallBack2016",
    "\\Microsoft\\Office\\OfficeTelemetry\\OfficeTelemetryAgentLogOn2016",
    "\\Microsoft\\Office\\OfficeTelemetryAgentFallBack2016",
    "\\Microsoft\\Office\\OfficeTelemetryAgentLogOn2016",
    "\\Microsoft\\Office\\OfficeTelemetryAgentFallBack",
    "\\Microsoft\\Office\\OfficeTelemetryAgentLogOn",
    "\\Microsoft\\Office\\Office 15 Subscription Heartbeat",
];

/// Телеметрия Microsoft Office (задачи планировщика, часть Confidentiality3).
pub fn read_w10t_office_telemetry() -> Option<bool> {
    all_tasks_disabled(W10T_OFFICE_TASKS)
}

pub fn apply_w10t_office_telemetry(on: bool) -> Result<(), String> {
    set_tasks_disabled(W10T_OFFICE_TASKS, on)
}

/// Служба сбора данных журнала событий Windows (Confidentiality17).
pub fn read_w10t_wecsvc() -> Option<bool> {
    svc_start("Wecsvc").map(|s| s == 4)
}

pub fn apply_w10t_wecsvc(on: bool) -> Result<(), String> {
    if svc_start("Wecsvc").is_none() {
        return Ok(());
    }
    sys::reg_set_u32(
        Hive::Hklm,
        &svc_key("Wecsvc"),
        "Start",
        if on { 4 } else { 3 },
    )?;
    if on {
        let _ = sys::run_sc(&["stop", "Wecsvc"]);
    }
    Ok(())
}

// ============================================================
//  Контекстное меню (Win 10 Tweaker)
// ============================================================

fn verb_present(path: &str) -> bool {
    sys::reg_key_exists(Hive::Hkcu, path)
        && sys::reg_key_exists(Hive::Hkcu, &format!("{}\\command", path))
}

fn add_verb(path: &str, title: &str, icon: Option<&str>, shield: bool, cmd: &str) -> Result<(), String> {
    sys::reg_set_default_str(Hive::Hkcu, path, title)?;
    if let Some(ic) = icon {
        sys::reg_set_str(Hive::Hkcu, path, "Icon", ic)?;
    }
    if shield {
        sys::reg_set_str(Hive::Hkcu, path, "HasLUAShield", "")?;
    }
    sys::reg_set_default_str(Hive::Hkcu, &format!("{}\\command", path), cmd)
}

fn del_verb(path: &str) -> Result<(), String> {
    sys::reg_delete_key_all(Hive::Hkcu, path)
}

const W10T_VERB_OWN_FILE: &str = "Software\\Classes\\*\\shell\\TakeOwnership";
const W10T_VERB_OWN_DIR: &str = "Software\\Classes\\Directory\\shell\\TakeOwnership";
const W10T_OWN_CMD: &str =
    "cmd.exe /c takeown /f \"%1\" /r /d y && icacls \"%1\" /grant *S-1-5-32-544:F /t /c";

/// Пункт «Стать владельцем и получить полный доступ» (ContextMenu1), опасный.
pub fn read_w10t_take_ownership() -> Option<bool> {
    Some(verb_present(W10T_VERB_OWN_FILE) && verb_present(W10T_VERB_OWN_DIR))
}

pub fn apply_w10t_take_ownership(on: bool) -> Result<(), String> {
    if on {
        add_verb(W10T_VERB_OWN_FILE, "Стать владельцем и получить полный доступ", None, true, W10T_OWN_CMD)?;
        add_verb(W10T_VERB_OWN_DIR, "Стать владельцем и получить полный доступ", None, true, W10T_OWN_CMD)
    } else {
        del_verb(W10T_VERB_OWN_FILE)?;
        del_verb(W10T_VERB_OWN_DIR)
    }
}

const W10T_VERB_CMD_DIR: &str = "Software\\Classes\\Directory\\shell\\OpenCmdHere";
const W10T_VERB_CMD_BG: &str = "Software\\Classes\\Directory\\Background\\shell\\OpenCmdHere";

/// Пункт «Открыть командную строку» для папок и фона папок (ContextMenu3).
pub fn read_w10t_cmd_here() -> Option<bool> {
    Some(verb_present(W10T_VERB_CMD_DIR) && verb_present(W10T_VERB_CMD_BG))
}

pub fn apply_w10t_cmd_here(on: bool) -> Result<(), String> {
    if on {
        add_verb(
            W10T_VERB_CMD_DIR,
            "Открыть командную строку",
            Some("%SystemRoot%\\System32\\imageres.dll,-5323"),
            false,
            "cmd.exe /k pushd \"%1\"",
        )?;
        add_verb(
            W10T_VERB_CMD_BG,
            "Открыть командную строку",
            Some("%SystemRoot%\\System32\\imageres.dll,-5323"),
            false,
            "cmd.exe /k pushd \"%V\"",
        )
    } else {
        del_verb(W10T_VERB_CMD_DIR)?;
        del_verb(W10T_VERB_CMD_BG)
    }
}

const W10T_VERB_HASH: &str = "Software\\Classes\\*\\shell\\GetSha256";
const W10T_HASH_CMD: &str = "powershell.exe -NoProfile -WindowStyle Hidden -Command \"Get-FileHash -Algorithm SHA256 -LiteralPath '%1' | ForEach-Object { $_.Hash } | Set-Clipboard\"";

/// Пункт «Получить SHA-256» для файлов (аналог ContextMenu12).
pub fn read_w10t_hash_verb() -> Option<bool> {
    Some(verb_present(W10T_VERB_HASH))
}

pub fn apply_w10t_hash_verb(on: bool) -> Result<(), String> {
    if on {
        add_verb(W10T_VERB_HASH, "Получить SHA-256 (в буфер)", Some("%SystemRoot%\\System32\\shell32.dll,-16712"), false, W10T_HASH_CMD)
    } else {
        del_verb(W10T_VERB_HASH)
    }
}

const W10T_VERB_COPYIMG: &str = "Software\\Classes\\SystemFileAssociations\\image\\shell\\CopyImage";
const W10T_COPYIMG_CMD: &str = "powershell.exe -NoProfile -WindowStyle Hidden -Command \"Add-Type -AssemblyName System.Windows.Forms; Add-Type -AssemblyName System.Drawing; [System.Windows.Forms.Clipboard]::SetImage([System.Drawing.Image]::FromFile('%1'))\"";

/// Пункт «Копировать изображение в буфер» (ContextMenu6).
pub fn read_w10t_copy_image() -> Option<bool> {
    Some(verb_present(W10T_VERB_COPYIMG))
}

pub fn apply_w10t_copy_image(on: bool) -> Result<(), String> {
    if on {
        add_verb(W10T_VERB_COPYIMG, "Копировать в буфер", Some("%SystemRoot%\\System32\\shell32.dll,-5301"), false, W10T_COPYIMG_CMD)
    } else {
        del_verb(W10T_VERB_COPYIMG)
    }
}

const W10T_NFO_KEY: &str = "Software\\Classes\\.nfo";

/// Открывать .nfo и неизвестные файлы Блокнотом (ContextMenu13).
pub fn read_w10t_nfo_notepad() -> Option<bool> {
    Some(sys::reg_get_str(Hive::Hkcu, W10T_NFO_KEY, "").as_deref() == Some("txtfile"))
}

pub fn apply_w10t_nfo_notepad(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_default_str(Hive::Hkcu, W10T_NFO_KEY, "txtfile")
    } else {
        sys::reg_delete_key_all(Hive::Hkcu, W10T_NFO_KEY)
    }
}

// ============================================================
//  Интерфейс (Win 10 Tweaker)
// ============================================================

const W10T_ADV: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced";

/// Показывать расширения файлов (Interface12, Check72).
pub fn read_w10t_show_ext() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hkcu, W10T_ADV, "HideFileExt").unwrap_or(1) == 0)
}

pub fn apply_w10t_show_ext(on: bool) -> Result<(), String> {
    sys::reg_set_u32(Hive::Hkcu, W10T_ADV, "HideFileExt", if on { 0 } else { 1 })
}

/// Открывать «Этот компьютер» по Win+E (Interface12, Check73).
pub fn read_w10t_launch_to() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hkcu, W10T_ADV, "LaunchTo") == Some(1))
}

pub fn apply_w10t_launch_to(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hkcu, W10T_ADV, "LaunchTo", 1)
    } else {
        sys::reg_delete_val(Hive::Hkcu, W10T_ADV, "LaunchTo")
    }
}

/// Показывать скрытые системные файлы (аналог пункта контекстного меню ContextMenu5).
pub fn read_w10t_super_hidden() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hkcu, W10T_ADV, "ShowSuperHidden").unwrap_or(0) == 1)
}

pub fn apply_w10t_super_hidden(on: bool) -> Result<(), String> {
    sys::reg_set_u32(Hive::Hkcu, W10T_ADV, "ShowSuperHidden", if on { 1 } else { 0 })
}

const W10T_SHELL_ICONS: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Icons";
const W10T_NO_ARROW: &str = "%windir%\\System32\\shell32.dll,-50";

/// Убрать стрелки с ярлыков (Interface6).
pub fn read_w10t_no_shortcut_arrow() -> Option<bool> {
    Some(sys::reg_get_str(Hive::Hkcu, W10T_SHELL_ICONS, "29").as_deref() == Some(W10T_NO_ARROW))
}

pub fn apply_w10t_no_shortcut_arrow(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_str(Hive::Hkcu, W10T_SHELL_ICONS, "29", W10T_NO_ARROW)
    } else {
        sys::reg_delete_val(Hive::Hkcu, W10T_SHELL_ICONS, "29")
    }
}

const W10T_NAMING: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\NamingTemplates";

/// Убрать приставку «Ярлык для» / суффикс «– Ярлык» (Interface7).
pub fn read_w10t_shortcut_suffix() -> Option<bool> {
    Some(sys::reg_get_str(Hive::Hkcu, W10T_NAMING, "ShortcutNameTemplate").as_deref() == Some("%s.lnk"))
}

pub fn apply_w10t_shortcut_suffix(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_str(Hive::Hkcu, W10T_NAMING, "ShortcutNameTemplate", "%s.lnk")
    } else {
        sys::reg_delete_val(Hive::Hkcu, W10T_NAMING, "ShortcutNameTemplate")
    }
}

/// Классическое (расширенное) контекстное меню Windows 11 (Personal11OldContextMenu).
pub fn read_w10t_win11_context_menu() -> Option<bool> {
    Some(sys::reg_key_exists(
        Hive::Hkcu,
        "Software\\Classes\\CLSID\\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\\InprocServer32",
    ))
}

pub fn apply_w10t_win11_context_menu(on: bool) -> Result<(), String> {
    let clsid = "Software\\Classes\\CLSID\\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}";
    if on {
        sys::reg_set_default_str(Hive::Hkcu, &format!("{}\\InprocServer32", clsid), "")
    } else {
        sys::reg_delete_key_all(Hive::Hkcu, clsid)
    }
}

/// Ускорить появление превью на панели задач (Interface9).
pub fn read_w10t_taskbar_preview() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hkcu, W10T_ADV, "ExtendedUIHoverTime") == Some(50))
}

pub fn apply_w10t_taskbar_preview(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hkcu, W10T_ADV, "ExtendedUIHoverTime", 50)
    } else {
        sys::reg_delete_val(Hive::Hkcu, W10T_ADV, "ExtendedUIHoverTime")
    }
}

const W10T_DESKTOP: &str = "Control Panel\\Desktop";

/// Ускорить частоту мерцания курсора (Interface8).
pub fn read_w10t_cursor_blink() -> Option<bool> {
    Some(sys::reg_get_str(Hive::Hkcu, W10T_DESKTOP, "CursorBlinkRate").as_deref() == Some("200"))
}

pub fn apply_w10t_cursor_blink(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_str(Hive::Hkcu, W10T_DESKTOP, "CursorBlinkRate", "200")
    } else {
        sys::reg_delete_val(Hive::Hkcu, W10T_DESKTOP, "CursorBlinkRate")
    }
}

const W10T_METRICS: &str = "Control Panel\\Desktop\\WindowMetrics";

/// Тонкий скроллбар (Interface14): ширина/высота на 17% меньше стандартных -255.
pub fn read_w10t_thin_scrollbar() -> Option<bool> {
    Some(
        sys::reg_get_str(Hive::Hkcu, W10T_METRICS, "ScrollWidth").as_deref() == Some("-212")
            && sys::reg_get_str(Hive::Hkcu, W10T_METRICS, "ScrollHeight").as_deref() == Some("-212"),
    )
}

pub fn apply_w10t_thin_scrollbar(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_str(Hive::Hkcu, W10T_METRICS, "ScrollWidth", "-212")?;
        sys::reg_set_str(Hive::Hkcu, W10T_METRICS, "ScrollHeight", "-212")
    } else {
        sys::reg_delete_val(Hive::Hkcu, W10T_METRICS, "ScrollWidth")?;
        sys::reg_delete_val(Hive::Hkcu, W10T_METRICS, "ScrollHeight")
    }
}

// ============================================================
//  Система (Win 10 Tweaker)
// ============================================================

const W10T_POL_SYSTEM: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System";

/// Полное отключение UAC (System4). ОПАСНО: снижает защиту системы.
pub fn read_w10t_uac() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hklm, W10T_POL_SYSTEM, "EnableLUA").map(|v| v == 0).unwrap_or(false))
}

pub fn apply_w10t_uac(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hklm, W10T_POL_SYSTEM, "EnableLUA", 0)?;
        sys::reg_set_u32(Hive::Hklm, W10T_POL_SYSTEM, "ConsentPromptBehaviorAdmin", 0)?;
        sys::reg_set_u32(Hive::Hklm, W10T_POL_SYSTEM, "PromptOnSecureDesktop", 0)
    } else {
        sys::reg_set_u32(Hive::Hklm, W10T_POL_SYSTEM, "EnableLUA", 1)?;
        sys::reg_set_u32(Hive::Hklm, W10T_POL_SYSTEM, "ConsentPromptBehaviorAdmin", 5)?;
        sys::reg_set_u32(Hive::Hklm, W10T_POL_SYSTEM, "PromptOnSecureDesktop", 1)
    }
}

const W10T_EXPLORER_HKLM: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer";
const W10T_SMART_POL: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\System";
const W10T_APPHOST: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\AppHost";

/// Отключение SmartScreen (часть System3). ОПАСНО: снижает защиту системы.
pub fn read_w10t_smartscreen() -> Option<bool> {
    Some(
        sys::reg_get_str(Hive::Hklm, W10T_EXPLORER_HKLM, "SmartScreenEnabled").as_deref() == Some("Off"),
    )
}

pub fn apply_w10t_smartscreen(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_str(Hive::Hklm, W10T_EXPLORER_HKLM, "SmartScreenEnabled", "Off")?;
        sys::reg_set_u32(Hive::Hklm, W10T_SMART_POL, "EnableSmartScreen", 0)?;
        sys::reg_set_u32(Hive::Hkcu, W10T_APPHOST, "EnableWebContentEvaluation", 0)
    } else {
        sys::reg_delete_val(Hive::Hklm, W10T_EXPLORER_HKLM, "SmartScreenEnabled")?;
        sys::reg_delete_val(Hive::Hklm, W10T_SMART_POL, "EnableSmartScreen")?;
        sys::reg_delete_val(Hive::Hkcu, W10T_APPHOST, "EnableWebContentEvaluation")
    }
}

const W10T_SEARCH_POL: &str = "SOFTWARE\\Policies\\Microsoft\\Windows\\Windows Search";
const W10T_SEARCH_CUR: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Search";

/// Отключение Cortana (System9).
pub fn read_w10t_cortana() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hklm, W10T_SEARCH_POL, "AllowCortana").map(|v| v == 0).unwrap_or(false))
}

pub fn apply_w10t_cortana(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hklm, W10T_SEARCH_POL, "AllowCortana", 0)?;
        sys::reg_set_u32(Hive::Hkcu, W10T_SEARCH_CUR, "CortanaEnabled", 0)
    } else {
        sys::reg_delete_val(Hive::Hklm, W10T_SEARCH_POL, "AllowCortana")?;
        sys::reg_delete_val(Hive::Hkcu, W10T_SEARCH_CUR, "CortanaEnabled")
    }
}

const W10T_POL_EXPLORER: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer";

/// Запрет автозапуска съёмных носителей (System15).
pub fn read_w10t_no_autorun() -> Option<bool> {
    Some(
        sys::reg_get_u32(Hive::Hklm, W10T_POL_EXPLORER, "NoDriveTypeAutoRun") == Some(0xFF)
            || sys::reg_get_u32(Hive::Hkcu, W10T_POL_EXPLORER, "NoDriveTypeAutoRun") == Some(0xFF),
    )
}

pub fn apply_w10t_no_autorun(on: bool) -> Result<(), String> {
    if on {
        sys::reg_set_u32(Hive::Hklm, W10T_POL_EXPLORER, "NoDriveTypeAutoRun", 0xFF)?;
        sys::reg_set_u32(Hive::Hkcu, W10T_POL_EXPLORER, "NoDriveTypeAutoRun", 0xFF)
    } else {
        sys::reg_set_u32(Hive::Hklm, W10T_POL_EXPLORER, "NoDriveTypeAutoRun", 0x91)?;
        sys::reg_delete_val(Hive::Hkcu, W10T_POL_EXPLORER, "NoDriveTypeAutoRun")
    }
}

const W10T_KEYBOARD_TOGGLE: &str = "Keyboard Layout\\Toggle";

/// Переключение раскладки по Ctrl+Shift (System5).
pub fn read_w10t_ctrl_shift() -> Option<bool> {
    let a = sys::reg_get_u32(Hive::Hkcu, W10T_KEYBOARD_TOGGLE, "Hotkey");
    let b = sys::reg_get_u32(Hive::Hkcu, W10T_KEYBOARD_TOGGLE, "Language Hotkey");
    let c = sys::reg_get_u32(Hive::Hkcu, W10T_KEYBOARD_TOGGLE, "Layout Hotkey");
    Some(a == Some(2) && b == Some(2) && c == Some(2))
}

pub fn apply_w10t_ctrl_shift(on: bool) -> Result<(), String> {
    for name in ["Hotkey", "Language Hotkey", "Layout Hotkey"] {
        if on {
            sys::reg_set_u32(Hive::Hkcu, W10T_KEYBOARD_TOGGLE, name, 2)?;
        } else {
            sys::reg_delete_val(Hive::Hkcu, W10T_KEYBOARD_TOGGLE, name)?;
        }
    }
    Ok(())
}

const W10T_RESERVE: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\ReserveManager";

/// Отключение зарезервированного хранилища (PersonalStorage).
pub fn read_w10t_reserved_storage() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hklm, W10T_RESERVE, "ShippedWithReserves") == Some(0))
}

pub fn apply_w10t_reserved_storage(on: bool) -> Result<(), String> {
    sys::reg_set_u32(
        Hive::Hklm,
        W10T_RESERVE,
        "ShippedWithReserves",
        if on { 0 } else { 1 },
    )
}

const W10T_POWER: &str = "SYSTEM\\CurrentControlSet\\Control\\Power";

/// Отключение файла гибернации (PersonalHiberfil).
pub fn read_w10t_hibernation() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hklm, W10T_POWER, "HibernateEnabled").map(|v| v == 0).unwrap_or(false))
}

pub fn apply_w10t_hibernation(on: bool) -> Result<(), String> {
    match sys::run_hidden("powercfg.exe", &["/h", if on { "off" } else { "on" }]) {
        Ok((true, _)) => Ok(()),
        Ok((false, out)) => Err(format!("powercfg /h {}: {}", if on { "off" } else { "on" }, out.trim())),
        Err(e) => Err(e),
    }
}

const W10T_KEYBOARD_CUR: &str = "Control Panel\\Keyboard";

/// Включать NumLock при загрузке (PersonalNumLock).
pub fn read_w10t_numlock() -> Option<bool> {
    Some(sys::reg_get_str(Hive::Hkcu, W10T_KEYBOARD_CUR, "InitialKeyboardIndicators").as_deref() == Some("2"))
}

pub fn apply_w10t_numlock(on: bool) -> Result<(), String> {
    sys::reg_set_str(
        Hive::Hkcu,
        W10T_KEYBOARD_CUR,
        "InitialKeyboardIndicators",
        if on { "2" } else { "0" },
    )
}

const W10T_PUSH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\PushNotifications";

/// Отключение центра уведомлений (PersonalNC).
pub fn read_w10t_notification_center() -> Option<bool> {
    Some(sys::reg_get_u32(Hive::Hkcu, W10T_PUSH, "ToastEnabled").map(|v| v == 0).unwrap_or(false))
}

pub fn apply_w10t_notification_center(on: bool) -> Result<(), String> {
    sys::reg_set_u32(Hive::Hkcu, W10T_PUSH, "ToastEnabled", if on { 0 } else { 1 })
}

const W10T_PROFILE: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\UserProfileEngagement";

/// Отключение предложения «Завершить настройку» (PersonalLetsFinish).
pub fn read_w10t_scoobe() -> Option<bool> {
    Some(
        sys::reg_get_u32(Hive::Hkcu, W10T_PROFILE, "ScoobeSystemSettingEnabled")
            .map(|v| v == 0)
            .unwrap_or(false),
    )
}

pub fn apply_w10t_scoobe(on: bool) -> Result<(), String> {
    sys::reg_set_u32(
        Hive::Hkcu,
        W10T_PROFILE,
        "ScoobeSystemSettingEnabled",
        if on { 0 } else { 1 },
    )
}

fn bcd_legacy_state() -> Option<bool> {
    let (ok, out) = sys::run_hidden("bcdedit.exe", &["/enum", "{current}"]).ok()?;
    if !ok {
        return None;
    }
    let text = out.to_lowercase();
    if !text.contains("bootmenupolicy") {
        return None;
    }
    Some(text.contains("legacy"))
}

/// Классическое меню загрузки по F8 (PersonalF8). ОПАСНО: меняет конфигурацию BCD.
pub fn read_w10t_f8_boot() -> Option<bool> {
    bcd_legacy_state()
}

pub fn apply_w10t_f8_boot(on: bool) -> Result<(), String> {
    let val = if on { "legacy" } else { "standard" };
    match sys::run_hidden("bcdedit.exe", &["/set", "{current}", "bootmenupolicy", val]) {
        Ok((true, _)) => Ok(()),
        Ok((false, out)) => Err(format!("bcdedit: {}", out.trim())),
        Err(e) => Err(e),
    }
}
