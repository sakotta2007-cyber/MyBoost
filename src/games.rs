//! Вкладка «Игры»: каталог игр, пресеты графики, редактор cfg/ini,
//! применение настроек с резервной копией и откатом.
//!
//! Для Fortnite настройки хранятся в двух файлах:
//! - `Engine.ini` — секции заменяются целиком (например, `[SystemSettings]`);
//! - `GameUserSettings.ini` — обновляются только указанные ключи в секциях,
//!   остальные данные (аккаунт, звук, чат, HUD) не затрагиваются.
//!
//! Пользовательские игры, пресеты и ручные пути лежат в
//! `%APPDATA%\MyBoost\games.json`, бэкапы — в
//! `%APPDATA%\MyBoost\backups\games\<id игры>\<дата>_<время>\`.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use egui_phosphor::regular;
use serde_json::{Map, Value};

use crate::sys;

pub const FORTNITE_ID: &str = "fortnite";
/// Ключ файла конфига у пользовательских игр.
pub const CUSTOM_FILE_KEY: &str = "config";

const FORTNITE_ENGINE_PRESET: &str = include_str!("../assets/games/fortnite_engine.ini");
const FORTNITE_GUS_PRESET: &str = include_str!("../assets/games/fortnite_gameusersettings.ini");

// ============================================================
//  Каталог встроенных игр
// ============================================================

#[derive(Clone, Copy)]
pub struct GameFileDef {
    pub key: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub file_name: &'static str,
}

#[derive(Clone, Copy)]
pub struct GameDef {
    pub id: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub icon: &'static str,
    /// Цвет акцента плитки (RGB).
    pub accent: (u8, u8, u8),
    /// Имена процессов игры в нижнем регистре без `.exe`.
    pub processes: &'static [&'static str],
    pub files: &'static [GameFileDef],
}

pub const BUILTIN_GAMES: &[GameDef] = &[GameDef {
    id: FORTNITE_ID,
    title: "Fortnite",
    subtitle: "Battle Royale · Epic Games",
    icon: regular::CROSSHAIR,
    accent: (108, 92, 255),
    processes: &[
        "fortniteclient-win64-shipping",
        "fortniteclient-win64-shipping_eac",
        "fortnitelauncher",
    ],
    files: &[
        GameFileDef {
            key: "Engine.ini",
            title: "Engine.ini",
            description: "Команды графики и оптимизации — секция [SystemSettings]",
            file_name: "Engine.ini",
        },
        GameFileDef {
            key: "GameUserSettings.ini",
            title: "GameUserSettings.ini",
            description: "Разрешение, качество, лимит FPS — ключи графики в секциях",
            file_name: "GameUserSettings.ini",
        },
    ],
}];

pub fn builtin_game(id: &str) -> Option<&'static GameDef> {
    BUILTIN_GAMES.iter().find(|g| g.id == id)
}

/// Встроенная игра по названию (без учёта регистра) — для сопоставления
/// с результатами автопоиска.
pub fn builtin_by_title(title: &str) -> Option<&'static GameDef> {
    let t = title.trim().to_lowercase();
    if t.is_empty() {
        return None;
    }
    BUILTIN_GAMES
        .iter()
        .find(|g| g.title.to_lowercase() == t)
}

// ============================================================
//  Данные: игры, пресеты, хранилище
// ============================================================

#[derive(Clone, Debug)]
pub struct CustomGame {
    pub id: String,
    pub name: String,
    /// Полный путь к файлу конфига игры.
    pub path: String,
    /// Путь к исполняемому файлу игры (необязательно).
    pub exe: String,
}

#[derive(Clone, Debug)]
pub struct Preset {
    pub id: String,
    pub name: String,
    #[allow(dead_code)]
    pub builtin: bool,
    /// Содержимое файлов пресета: (ключ файла, текст).
    pub files: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct Store {
    pub custom_games: Vec<CustomGame>,
    /// Ручные пути к папкам конфигов встроенных игр (id игры → путь).
    pub overrides: std::collections::HashMap<String, String>,
    /// Пути к exe встроенных игр (id игры → путь), найденные автоопределением.
    pub exes: std::collections::HashMap<String, String>,
    /// Пользовательские пресеты по id игры.
    pub presets: std::collections::HashMap<String, Vec<Preset>>,
}

fn appdata_dir() -> PathBuf {
    if let Ok(p) = std::env::var("APPDATA") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    let profile = std::env::var("USERPROFILE").unwrap_or_default();
    PathBuf::from(profile).join("AppData").join("Roaming")
}

pub fn store_path() -> PathBuf {
    appdata_dir().join("MyBoost").join("games.json")
}

pub fn backups_root() -> PathBuf {
    appdata_dir().join("MyBoost").join("backups").join("games")
}

fn unique_id(prefix: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{}-{}-{}", prefix, ms, NEXT.fetch_add(1, Ordering::Relaxed))
}

pub fn load_store() -> Store {
    let mut store = Store::default();
    let Ok(text) = fs::read_to_string(store_path()) else {
        return store;
    };
    let Ok(root) = serde_json::from_str::<Value>(&text) else {
        return store;
    };
    if let Some(arr) = root.get("custom_games").and_then(Value::as_array) {
        for item in arr {
            let id = item.get("id").and_then(Value::as_str).unwrap_or("").trim();
            let name = item.get("name").and_then(Value::as_str).unwrap_or("").trim();
            let path = item.get("path").and_then(Value::as_str).unwrap_or("").trim();
            let exe = item.get("exe").and_then(Value::as_str).unwrap_or("").trim();
            if id.is_empty() || name.is_empty() {
                continue;
            }
            store.custom_games.push(CustomGame {
                id: id.to_string(),
                name: name.to_string(),
                path: path.to_string(),
                exe: exe.to_string(),
            });
        }
    }
    store.overrides = read_str_map(&root, "overrides");
    store.exes = read_str_map(&root, "exes");
    if let Some(obj) = root.get("presets").and_then(Value::as_object) {
        for (game_id, arr) in obj {
            let Some(arr) = arr.as_array() else { continue };
            let mut list = Vec::new();
            for item in arr {
                let id = item.get("id").and_then(Value::as_str).unwrap_or("").trim();
                let name = item.get("name").and_then(Value::as_str).unwrap_or("").trim();
                if id.is_empty() || name.is_empty() {
                    continue;
                }
                let mut files = Vec::new();
                if let Some(farr) = item.get("files").and_then(Value::as_array) {
                    for f in farr {
                        let key = f.get("key").and_then(Value::as_str).unwrap_or("");
                        let content = f.get("content").and_then(Value::as_str).unwrap_or("");
                        if !key.is_empty() {
                            files.push((key.to_string(), content.to_string()));
                        }
                    }
                }
                list.push(Preset {
                    id: id.to_string(),
                    name: name.to_string(),
                    builtin: false,
                    files,
                });
            }
            if !list.is_empty() {
                store.presets.insert(game_id.clone(), list);
            }
        }
    }
    store
}

fn read_str_map(root: &Value, key: &str) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    if let Some(obj) = root.get(key).and_then(Value::as_object) {
        for (k, v) in obj {
            if let Some(s) = v.as_str() {
                if !s.trim().is_empty() {
                    out.insert(k.clone(), s.to_string());
                }
            }
        }
    }
    out
}

fn string_map_value(map: &std::collections::HashMap<String, String>) -> Value {
    let mut obj = Map::new();
    for (k, v) in map {
        obj.insert(k.clone(), Value::String(v.clone()));
    }
    Value::Object(obj)
}

pub fn save_store(store: &Store) -> Result<(), String> {
    let mut root = Map::new();
    let custom: Vec<Value> = store
        .custom_games
        .iter()
        .map(|g| {
            serde_json::json!({
                "id": g.id,
                "name": g.name,
                "path": g.path,
                "exe": g.exe,
            })
        })
        .collect();
    root.insert("custom_games".into(), Value::Array(custom));
    root.insert("overrides".into(), string_map_value(&store.overrides));
    root.insert("exes".into(), string_map_value(&store.exes));
    let mut presets = Map::new();
    for (game_id, list) in &store.presets {
        let arr: Vec<Value> = list
            .iter()
            .map(|p| {
                let files: Vec<Value> = p
                    .files
                    .iter()
                    .map(|(k, v)| serde_json::json!({ "key": k, "content": v }))
                    .collect();
                serde_json::json!({
                    "id": p.id,
                    "name": p.name,
                    "files": files,
                })
            })
            .collect();
        presets.insert(game_id.clone(), Value::Array(arr));
    }
    root.insert("presets".into(), Value::Object(presets));
    let text = serde_json::to_string_pretty(&Value::Object(root))
        .map_err(|e| format!("не удалось сохранить настройки игр: {}", e))?;
    let path = store_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("не удалось создать {}: {}", parent.display(), e))?;
    }
    fs::write(&path, text).map_err(|e| format!("не удалось записать {}: {}", path.display(), e))
}

pub fn builtin_presets(game_id: &str) -> Vec<Preset> {
    if game_id == FORTNITE_ID {
        vec![Preset {
            id: "builtin-fortnite-my-cfg".to_string(),
            name: "Мой Fortnite cfg".to_string(),
            builtin: true,
            files: vec![
                (
                    "Engine.ini".to_string(),
                    FORTNITE_ENGINE_PRESET.replace("\r\n", "\n"),
                ),
                (
                    "GameUserSettings.ini".to_string(),
                    FORTNITE_GUS_PRESET.replace("\r\n", "\n"),
                ),
            ],
        }]
    } else {
        Vec::new()
    }
}

/// Встроенные пресеты + пользовательские пресеты игры.
pub fn all_presets(store: &Store, game_id: &str) -> Vec<Preset> {
    let mut out = builtin_presets(game_id);
    if let Some(list) = store.presets.get(game_id) {
        out.extend(list.iter().cloned());
    }
    out
}

/// Сколько пресетов у игры (без копирования содержимого cfg/ini).
pub fn preset_count(store: &Store, game_id: &str) -> usize {
    let builtin = if game_id == FORTNITE_ID { 1 } else { 0 };
    builtin + store.presets.get(game_id).map_or(0, Vec::len)
}

/// Краткая информация о пресете для списка в UI (без содержимого файлов).
#[derive(Clone, Debug)]
pub struct PresetSummary {
    pub id: String,
    pub name: String,
    pub builtin: bool,
}

/// Список пресетов игры без копирования больших текстов конфигов.
pub fn preset_summaries(store: &Store, game_id: &str) -> Vec<PresetSummary> {
    let mut out = Vec::with_capacity(preset_count(store, game_id));
    if game_id == FORTNITE_ID {
        out.push(PresetSummary {
            id: "builtin-fortnite-my-cfg".to_string(),
            name: "Мой Fortnite cfg".to_string(),
            builtin: true,
        });
    }
    if let Some(list) = store.presets.get(game_id) {
        out.extend(list.iter().map(|p| PresetSummary {
            id: p.id.clone(),
            name: p.name.clone(),
            builtin: false,
        }));
    }
    out
}

/// Сохраняет текущее содержимое редактора как пользовательский пресет.
pub fn add_user_preset(
    store: &mut Store,
    game_id: &str,
    name: &str,
    files: &[(String, String)],
) -> Result<Preset, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Введите название пресета".into());
    }
    let lower = name.to_lowercase();
    if all_presets(store, game_id)
        .iter()
        .any(|p| p.name.to_lowercase() == lower)
    {
        return Err("Пресет с таким названием уже существует".into());
    }
    let preset = Preset {
        id: unique_id("user"),
        name: name.to_string(),
        builtin: false,
        files: files.to_vec(),
    };
    store
        .presets
        .entry(game_id.to_string())
        .or_default()
        .push(preset.clone());
    Ok(preset)
}

pub fn delete_user_preset(store: &mut Store, game_id: &str, preset_id: &str) -> bool {
    let Some(list) = store.presets.get_mut(game_id) else {
        return false;
    };
    let before = list.len();
    list.retain(|p| p.id != preset_id);
    let removed = list.len() != before;
    if list.is_empty() {
        store.presets.remove(game_id);
    }
    removed
}

/// Добавляет свою игру. Допустимо не указывать конфиг, если указан exe
/// (например, для игры, найденной автопоиском).
pub fn add_custom_game_with_exe(
    store: &mut Store,
    name: &str,
    path: &str,
    exe: &str,
) -> Result<CustomGame, String> {
    let name = name.trim();
    let path = path.trim();
    let exe = exe.trim();
    if name.is_empty() {
        return Err("Введите название игры".into());
    }
    if path.is_empty() && exe.is_empty() {
        return Err("Укажите путь к файлу конфига или файл запуска игры".into());
    }
    let game = CustomGame {
        id: unique_id("custom"),
        name: name.to_string(),
        path: path.to_string(),
        exe: exe.to_string(),
    };
    store.custom_games.push(game.clone());
    Ok(game)
}

pub fn delete_custom_game(store: &mut Store, game_id: &str) -> bool {
    let before = store.custom_games.len();
    store.custom_games.retain(|g| g.id != game_id);
    store.presets.remove(game_id);
    store.overrides.remove(game_id);
    store.custom_games.len() != before
}

// ============================================================
//  Пути к конфигам игр
// ============================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplyMode {
    /// Fortnite `Engine.ini`: заменить/добавить секции из пресета.
    FortniteEngine,
    /// Fortnite `GameUserSettings.ini`: обновить только указанные ключи.
    FortniteGus,
    /// Пользовательский файл: записать содержимое целиком.
    Raw,
}

#[derive(Clone, Debug)]
pub struct ApplyFile {
    pub key: String,
    pub path: PathBuf,
    pub mode: ApplyMode,
}

pub fn default_fortnite_dir() -> PathBuf {
    let local = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let profile = std::env::var("USERPROFILE").unwrap_or_default();
            PathBuf::from(profile)
                .join("AppData")
                .join("Local")
        });
    local
        .join("FortniteGame")
        .join("Saved")
        .join("Config")
        .join("WindowsClient")
}

pub fn resolve_fortnite_dir(store: &Store) -> PathBuf {
    if let Some(over) = store.overrides.get(FORTNITE_ID) {
        let trimmed = over.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_file() {
                if let Some(parent) = p.parent() {
                    return parent.to_path_buf();
                }
            }
            return p;
        }
    }
    default_fortnite_dir()
}

/// Файлы конфигурации игры, в которые пишет MyBoost.
pub fn resolve_targets(
    game_id: &str,
    custom: Option<&CustomGame>,
    store: &Store,
) -> Vec<ApplyFile> {
    if let Some(def) = builtin_game(game_id) {
        let dir = resolve_fortnite_dir(store);
        return def
            .files
            .iter()
            .map(|f| ApplyFile {
                key: f.key.to_string(),
                path: dir.join(f.file_name),
                mode: if f.key == "Engine.ini" {
                    ApplyMode::FortniteEngine
                } else {
                    ApplyMode::FortniteGus
                },
            })
            .collect();
    }
    if let Some(game) = custom {
        let trimmed = game.path.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        return vec![ApplyFile {
            key: CUSTOM_FILE_KEY.to_string(),
            path: PathBuf::from(trimmed),
            mode: ApplyMode::Raw,
        }];
    }
    Vec::new()
}

/// Найден ли конфиг игры (существует папка/файл).
pub fn targets_found(targets: &[ApplyFile]) -> bool {
    if targets.iter().any(|t| t.path.exists()) {
        return true;
    }
    targets
        .first()
        .and_then(|t| t.path.parent())
        .map(|p| !p.as_os_str().is_empty() && p.exists())
        .unwrap_or(false)
}

/// Найден ли конфиг игры — без построения списка `ApplyFile` и лишних аллокаций.
/// Семантика совпадает с `targets_found(&resolve_targets(...))`.
pub fn config_found(game_id: &str, custom: Option<&CustomGame>, store: &Store) -> bool {
    if builtin_game(game_id).is_some() {
        return resolve_fortnite_dir(store).exists();
    }
    if let Some(game) = custom {
        let trimmed = game.path.trim();
        if trimmed.is_empty() {
            return false;
        }
        let path = Path::new(trimmed);
        if path.exists() {
            return true;
        }
        return path
            .parent()
            .map(|p| !p.as_os_str().is_empty() && p.exists())
            .unwrap_or(false);
    }
    false
}

/// Запущен ли процесс игры (по списку имён процессов).
pub fn processes_running(processes: &[&str]) -> bool {
    sys::any_process_running(processes)
}

/// Имена процессов игры в нижнем регистре без `.exe`.
/// Для встроенных игр берётся список из `GameDef`, для своих — имя exe.
pub fn process_names(game_id: &str, custom: Option<&CustomGame>) -> Vec<String> {
    if let Some(def) = builtin_game(game_id) {
        return def.processes.iter().map(|p| p.to_string()).collect();
    }
    if let Some(game) = custom {
        let exe = game.exe.trim();
        if !exe.is_empty() {
            if let Some(stem) = Path::new(exe).file_stem().and_then(|s| s.to_str()) {
                let stem = stem.trim().to_lowercase();
                if !stem.is_empty() {
                    return vec![stem];
                }
            }
        }
    }
    Vec::new()
}

/// Запущена ли игра (встроенная или своя).
pub fn game_running(game_id: &str, custom: Option<&CustomGame>) -> bool {
    if let Some(def) = builtin_game(game_id) {
        return processes_running(def.processes);
    }
    let names = process_names(game_id, custom);
    if names.is_empty() {
        return false;
    }
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    processes_running(&refs)
}

/// Путь к exe игры: у своих игр — из записи, у встроенных — из `Store.exes`.
pub fn game_exe(game_id: &str, custom: Option<&CustomGame>, store: &Store) -> String {
    if let Some(game) = custom {
        return game.exe.clone();
    }
    store.exes.get(game_id).cloned().unwrap_or_default()
}

/// Запускает игру из указанного exe.
pub fn launch_game(exe: &str) -> Result<(), String> {
    let exe = exe.trim();
    if exe.is_empty() {
        return Err("Не указан файл запуска игры".into());
    }
    let path = Path::new(exe);
    if !path.is_file() {
        return Err(format!("Файл запуска не найден: {}", exe));
    }
    let mut cmd = std::process::Command::new(path);
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            cmd.current_dir(dir);
        }
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("не удалось запустить {}: {}", path.display(), e))
}

// ============================================================
//  INI: слияние секций и ключей
// ============================================================

struct IniSection {
    header: String,
    body: Vec<String>,
}

fn section_name(line: &str) -> Option<String> {
    let t = line.trim();
    if t.len() > 2 && t.starts_with('[') && t.ends_with(']') {
        Some(t[1..t.len() - 1].trim().to_ascii_lowercase())
    } else {
        None
    }
}

fn parse_sections(text: &str) -> (Vec<String>, Vec<IniSection>) {
    let mut preamble: Vec<String> = Vec::new();
    let mut sections: Vec<IniSection> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r').to_string();
        if section_name(&line).is_some() {
            sections.push(IniSection {
                header: line.trim().to_string(),
                body: Vec::new(),
            });
        } else if let Some(sec) = sections.last_mut() {
            sec.body.push(line);
        } else {
            preamble.push(line);
        }
    }
    (preamble, sections)
}

fn rebuild_ini(preamble: &[String], sections: &[IniSection], crlf: bool) -> String {
    let nl = if crlf { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = preamble.to_vec();
    for sec in sections {
        lines.push(sec.header.clone());
        lines.extend(sec.body.iter().cloned());
    }
    while lines.last().map(|l| l.trim().is_empty()).unwrap_or(false) {
        lines.pop();
    }
    let mut out = lines.join(nl);
    out.push_str(nl);
    out
}

/// Заменяет в `existing` секции, которые есть в `preset` (или добавляет их).
/// Секции и комментарии вне этих секций сохраняются как были.
pub fn merge_ini_sections(existing: &str, preset: &str) -> String {
    let crlf = existing.contains("\r\n");
    let (_, preset_sections) = parse_sections(preset);
    let (preamble, mut sections) = parse_sections(existing);
    for ps in preset_sections {
        let pname = section_name(&ps.header).unwrap_or_default();
        if let Some(es) = sections
            .iter_mut()
            .find(|s| section_name(&s.header).as_deref() == Some(pname.as_str()))
        {
            es.header = ps.header;
            es.body = ps.body;
        } else {
            // Перед новой секцией оставляем пустую строку для читаемости.
            if let Some(last) = sections.last_mut() {
                if !last.body.last().map(|l| l.trim().is_empty()).unwrap_or(true) {
                    last.body.push(String::new());
                }
            }
            sections.push(ps);
        }
    }
    rebuild_ini(&preamble, &sections, crlf)
}

fn merge_section_keys(body: &mut Vec<String>, overrides: &[(String, String)]) {
    for (key, raw) in overrides {
        let mut found = false;
        for line in body.iter_mut() {
            let t = line.trim();
            if t.starts_with(';') || t.starts_with('#') {
                continue;
            }
            if let Some((k, _)) = t.split_once('=') {
                if k.trim() == key {
                    *line = raw.clone();
                    found = true;
                    break;
                }
            }
        }
        if !found {
            let mut idx = body.len();
            while idx > 0 && body[idx - 1].trim().is_empty() {
                idx -= 1;
            }
            body.insert(idx, raw.clone());
        }
    }
}

/// Обновляет в `existing` только ключи из `overrides` (с сохранением всех
/// остальных ключей, секций и комментариев). Недостающие секции добавляются.
pub fn merge_ini_keys(existing: &str, overrides: &str) -> String {
    let crlf = existing.contains("\r\n");
    let (_, ov_sections) = parse_sections(overrides);
    let (preamble, mut sections) = parse_sections(existing);
    for os in ov_sections {
        let oname = section_name(&os.header).unwrap_or_default();
        let pairs: Vec<(String, String)> = os
            .body
            .iter()
            .filter_map(|line| {
                let t = line.trim();
                if t.is_empty() || t.starts_with(';') || t.starts_with('#') {
                    return None;
                }
                let (k, _) = t.split_once('=')?;
                let k = k.trim();
                if k.is_empty() {
                    return None;
                }
                Some((k.to_string(), t.to_string()))
            })
            .collect();
        if let Some(es) = sections
            .iter_mut()
            .find(|s| section_name(&s.header).as_deref() == Some(oname.as_str()))
        {
            merge_section_keys(&mut es.body, &pairs);
        } else {
            if let Some(last) = sections.last_mut() {
                if !last.body.last().map(|l| l.trim().is_empty()).unwrap_or(true) {
                    last.body.push(String::new());
                }
            }
            sections.push(IniSection {
                header: os.header.clone(),
                body: pairs.into_iter().map(|(_, raw)| raw).collect(),
            });
        }
    }
    rebuild_ini(&preamble, &sections, crlf)
}

// ============================================================
//  Бэкапы и применение
// ============================================================

fn local_stamp() -> String {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut st) };
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
    )
}

fn backup_dirs(game_id: &str) -> Vec<PathBuf> {
    let root = backups_root().join(game_id);
    let Ok(read) = fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = read
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    dirs
}

/// Количество бэкапов и имя последнего за одно чтение каталога.
pub fn backup_info(game_id: &str) -> (usize, Option<String>) {
    let dirs = backup_dirs(game_id);
    let count = dirs.len();
    let latest = dirs
        .last()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
    (count, latest)
}

fn prune_backups(game_id: &str) {
    let dirs = backup_dirs(game_id);
    if dirs.len() <= 10 {
        return;
    }
    let remove = dirs.len() - 10;
    for d in dirs.into_iter().take(remove) {
        let _ = fs::remove_dir_all(d);
    }
}

fn read_text_lossy(path: &Path) -> String {
    fs::read(path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default()
}

fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("не удалось создать папку {}: {}", parent.display(), e))?;
        }
    }
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "config".to_string());
    let tmp = path.with_file_name(format!("{}.myboost.tmp", file_name));
    fs::write(&tmp, bytes).map_err(|e| format!("не удалось записать {}: {}", tmp.display(), e))?;
    if fs::rename(&tmp, path).is_err() {
        // На случай, если переименование поверх существующего файла не удалось.
        let _ = fs::remove_file(path);
        fs::rename(&tmp, path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("не удалось заменить {}: {}", path.display(), e)
        })?;
    }
    Ok(())
}

/// Создаёт резервную копию всех существующих файлов конфигурации игры.
pub fn backup_targets(game_id: &str, targets: &[ApplyFile]) -> Result<PathBuf, String> {
    let root = backups_root().join(game_id);
    fs::create_dir_all(&root)
        .map_err(|e| format!("не удалось создать папку бэкапов {}: {}", root.display(), e))?;
    let base = local_stamp();
    let mut dir = root.join(&base);
    let mut n = 2;
    while dir.exists() {
        dir = root.join(format!("{}_{}", base, n));
        n += 1;
    }
    fs::create_dir_all(&dir)
        .map_err(|e| format!("не удалось создать бэкап {}: {}", dir.display(), e))?;
    let mut manifest = String::new();
    for t in targets {
        if t.path.is_file() {
            fs::copy(&t.path, dir.join(&t.key))
                .map_err(|e| format!("не удалось сохранить бэкап {}: {}", t.key, e))?;
            manifest.push_str(&t.key);
            manifest.push('\n');
        }
    }
    fs::write(dir.join("manifest.txt"), manifest)
        .map_err(|e| format!("не удалось записать манифест бэкапа: {}", e))?;
    prune_backups(game_id);
    Ok(dir)
}

fn restore_from_dir(dir: &Path, targets: &[ApplyFile]) -> Result<(), String> {
    let manifest = fs::read_to_string(dir.join("manifest.txt")).unwrap_or_default();
    let existed: HashSet<&str> = manifest.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    for t in targets {
        let bk = dir.join(&t.key);
        if bk.is_file() {
            let bytes = fs::read(&bk)
                .map_err(|e| format!("не удалось прочитать бэкап {}: {}", bk.display(), e))?;
            write_bytes_atomic(&t.path, &bytes)?;
        } else if !existed.contains(t.key.as_str()) {
            // Файла не было до применения — убираем созданный.
            let _ = fs::remove_file(&t.path);
        }
    }
    Ok(())
}

/// Откатывает последний бэкап игры. Возвращает папку использованного бэкапа.
pub fn rollback_last(game_id: &str, targets: &[ApplyFile]) -> Result<PathBuf, String> {
    let Some(dir) = backup_dirs(game_id).pop() else {
        return Err("резервных копий пока нет".into());
    };
    restore_from_dir(&dir, targets)?;
    Ok(dir)
}

/// Применяет содержимое редактора к файлам игры. Перед записью делает бэкап;
/// при ошибке записи автоматически восстанавливает файлы из бэкапа.
pub fn apply_configs(
    game_id: &str,
    targets: &[ApplyFile],
    buffers: &[(String, String)],
) -> Result<PathBuf, String> {
    if targets.is_empty() {
        return Err("конфиг игры не найден — укажите путь".into());
    }
    let backup = backup_targets(game_id, targets)?;
    for t in targets {
        let Some((_, content)) = buffers.iter().find(|(k, _)| *k == t.key) else {
            continue;
        };
        let new_text = match t.mode {
            ApplyMode::FortniteEngine => {
                let existing = read_text_lossy(&t.path);
                merge_ini_sections(&existing, content)
            }
            ApplyMode::FortniteGus => {
                let existing = read_text_lossy(&t.path);
                merge_ini_keys(&existing, content)
            }
            ApplyMode::Raw => {
                let mut s = content.clone();
                if !s.ends_with('\n') {
                    s.push('\n');
                }
                s
            }
        };
        if let Err(e) = write_bytes_atomic(&t.path, new_text.as_bytes()) {
            let _ = restore_from_dir(&backup, targets);
            return Err(format!("ошибка записи {}: {}", t.path.display(), e));
        }
    }
    Ok(backup)
}

// ============================================================
//  Системные диалоги выбора файла (Windows)
// ============================================================

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn dialog_filter(filter_name: &str, patterns: &str) -> Vec<u16> {
    let mut v = Vec::new();
    for part in [filter_name, patterns, "Все файлы (*.*)", "*.*"] {
        v.extend(part.encode_utf16());
        v.push(0);
    }
    v.push(0);
    v
}

/// Диалог «Открыть файл». Возвращает выбранный путь или `None` при отмене.
pub fn pick_open_file(title: &str, filter_name: &str, patterns: &str) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST,
        OPENFILENAMEW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    let filter = dialog_filter(filter_name, patterns);
    let title_w = wide(title);
    let mut buf = [0u16; 1024];
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = unsafe { GetForegroundWindow() };
    ofn.lpstrFilter = filter.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = buf.as_mut_ptr();
    ofn.nMaxFile = buf.len() as u32;
    ofn.lpstrTitle = title_w.as_ptr();
    ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    if len == 0 {
        None
    } else {
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
    }
}

/// Диалог «Сохранить файл». Возвращает выбранный путь или `None` при отмене.
pub fn pick_save_file(
    title: &str,
    filter_name: &str,
    patterns: &str,
    default_name: &str,
) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetSaveFileNameW, OFN_EXPLORER, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST,
        OPENFILENAMEW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    let filter = dialog_filter(filter_name, patterns);
    let title_w = wide(title);
    let mut buf = [0u16; 1024];
    for (i, c) in default_name.encode_utf16().take(buf.len() - 1).enumerate() {
        buf[i] = c;
    }
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = unsafe { GetForegroundWindow() };
    ofn.lpstrFilter = filter.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = buf.as_mut_ptr();
    ofn.nMaxFile = buf.len() as u32;
    ofn.lpstrTitle = title_w.as_ptr();
    ofn.Flags = OFN_EXPLORER | OFN_PATHMUSTEXIST | OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR;
    let ok = unsafe { GetSaveFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    if len == 0 {
        None
    } else {
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
    }
}

/// Открывает папку (или папку с файлом) в Проводнике.
pub fn open_in_explorer(path: &Path) {
    let dir = if path.is_file() || path.extension().is_some() {
        path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| path.to_path_buf())
    } else {
        path.to_path_buf()
    };
    if !dir.as_os_str().is_empty() {
        let _ = std::process::Command::new("explorer.exe").arg(&dir).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_sections_and_keeps_other_sections() {
        let existing = "[SystemSettings]\r\nr.Old=1\r\n\r\n[Other]\r\nKeep=1\r\n";
        let preset = "[SystemSettings]\nt.MaxFPS=177\nr.VSync=0\n";
        let merged = merge_ini_sections(existing, preset);
        assert!(merged.contains("t.MaxFPS=177"));
        assert!(merged.contains("r.VSync=0"));
        assert!(!merged.contains("r.Old=1"));
        assert!(merged.contains("[Other]\r\nKeep=1"));
        assert!(merged.contains("\r\n"));
    }

    #[test]
    fn merge_sections_adds_missing_section() {
        let merged = merge_ini_sections("[Core]\nA=1\n", "[SystemSettings]\nt.MaxFPS=177\n");
        assert!(merged.contains("[Core]\nA=1"));
        assert!(merged.contains("[SystemSettings]\nt.MaxFPS=177"));
    }

    #[test]
    fn merges_keys_and_preserves_unrelated_data() {
        let existing = ";METADATA=(Diff=true)\r\n[/Script/FortniteGame.FortGameUserSettings]\r\nSettingsId=ABC\r\nFrameRateLimit=60.0\r\nbMotionBlur=True\r\n\r\n[ChatSettings]\r\nShowFPS=True\r\n";
        let overrides = "[/Script/FortniteGame.FortGameUserSettings]\nFrameRateLimit=177.000000\nbMotionBlur=False\nNewKey=1\n\n[ScalabilityGroups]\nsg.ShadowQuality=0\n";
        let merged = merge_ini_keys(existing, overrides);
        assert!(merged.contains(";METADATA=(Diff=true)"));
        assert!(merged.contains("SettingsId=ABC"));
        assert!(merged.contains("FrameRateLimit=177.000000"));
        assert!(merged.contains("bMotionBlur=False"));
        assert!(merged.contains("NewKey=1"));
        assert!(merged.contains("[ChatSettings]\r\nShowFPS=True"));
        assert!(merged.contains("[ScalabilityGroups]\r\nsg.ShadowQuality=0"));
        assert!(!merged.contains("FrameRateLimit=60.0"));
    }

    #[test]
    fn merges_keys_into_empty_file() {
        let merged = merge_ini_keys("", "[/Script/FortniteGame.FortGameUserSettings]\nFrameRateLimit=177.0\n");
        assert_eq!(
            merged,
            "[/Script/FortniteGame.FortGameUserSettings]\nFrameRateLimit=177.0\n"
        );
    }

    #[test]
    fn builtin_fortnite_preset_is_ready() {
        let presets = builtin_presets(FORTNITE_ID);
        assert_eq!(presets.len(), 1);
        let p = &presets[0];
        assert_eq!(p.name, "Мой Fortnite cfg");
        assert!(p.builtin);
        let engine = p.files.iter().find(|(k, _)| k == "Engine.ini").unwrap();
        assert!(engine.1.contains("[SystemSettings]"));
        assert!(engine.1.contains("t.MaxFPS=177"));
        let gus = p
            .files
            .iter()
            .find(|(k, _)| k == "GameUserSettings.ini")
            .unwrap();
        assert!(gus.1.contains("FrameRateLimit=177.000000"));
        assert!(gus.1.contains("[ScalabilityGroups]"));
        assert!(gus.1.contains("sg.ShadowQuality=0"));
    }

    #[test]
    fn user_presets_are_added_and_removed() {
        use std::sync::Mutex;
        static LOCK: Mutex<()> = Mutex::new(());
        let _g = LOCK.lock().unwrap();
        let mut store = Store::default();
        let files = vec![("config".to_string(), "r.Test=1\n".to_string())];
        let p = add_user_preset(&mut store, "custom-test", "  Мой пресет  ", &files).unwrap();
        assert_eq!(p.name, "Мой пресет");
        assert!(add_user_preset(&mut store, "custom-test", "мой пресет", &files).is_err());
        assert!(add_user_preset(&mut store, "custom-test", "   ", &files).is_err());
        let all = all_presets(&store, "custom-test");
        assert_eq!(all.len(), 1);
        assert!(delete_user_preset(&mut store, "custom-test", &p.id));
        assert!(all_presets(&store, "custom-test").is_empty());
        assert!(!delete_user_preset(&mut store, "custom-test", &p.id));
    }

    #[test]
    fn custom_game_add_and_delete() {
        let mut store = Store::default();
        assert!(add_custom_game_with_exe(&mut store, "", "C:\\a.cfg", "").is_err());
        assert!(add_custom_game_with_exe(&mut store, "Game", "  ", "").is_err());
        let g = add_custom_game_with_exe(&mut store, "My Game", "C:\\Games\\a.cfg", "").unwrap();
        assert_eq!(store.custom_games.len(), 1);
        assert!(g.exe.is_empty());
        assert!(delete_custom_game(&mut store, &g.id));
        assert!(store.custom_games.is_empty());
    }

    #[test]
    fn custom_game_with_exe_allows_empty_config() {
        let mut store = Store::default();
        assert!(add_custom_game_with_exe(&mut store, "Game", "", "").is_err());
        let g = add_custom_game_with_exe(
            &mut store,
            "  Detected  ",
            "",
            "  C:\\Games\\Detected\\game.exe  ",
        )
        .unwrap();
        assert_eq!(g.name, "Detected");
        assert!(g.path.is_empty());
        assert_eq!(g.exe, "C:\\Games\\Detected\\game.exe");
    }

    #[test]
    fn process_names_for_builtin_and_custom() {
        assert!(process_names(FORTNITE_ID, None)
            .iter()
            .any(|p| p == "fortniteclient-win64-shipping"));
        let custom = CustomGame {
            id: "custom-1".into(),
            name: "My Game".into(),
            path: String::new(),
            exe: "C:\\Games\\My Game\\MyGame.exe".into(),
        };
        assert_eq!(
            process_names("custom-1", Some(&custom)),
            vec!["mygame".to_string()]
        );
        assert!(process_names("custom-2", None).is_empty());
        let empty_exe = CustomGame {
            exe: String::new(),
            ..custom
        };
        assert!(process_names("custom-1", Some(&empty_exe)).is_empty());
    }

    #[test]
    fn game_exe_resolves_for_builtin_and_custom() {
        let mut store = Store::default();
        store
            .exes
            .insert(FORTNITE_ID.to_string(), "C:\\Game\\Fortnite.exe".into());
        assert_eq!(
            game_exe(FORTNITE_ID, None, &store),
            "C:\\Game\\Fortnite.exe"
        );
        let custom = CustomGame {
            id: "custom-1".into(),
            name: "Game".into(),
            path: String::new(),
            exe: "C:\\Game\\game.exe".into(),
        };
        assert_eq!(game_exe("custom-1", Some(&custom), &store), "C:\\Game\\game.exe");
        assert!(game_exe("custom-2", None, &store).is_empty());
    }

    /// Проверка применения и отката на временной папке с копиями реальных
    /// файлов Fortnite (если они есть на этом ПК) — реальные файлы не меняются.
    #[test]
    fn apply_and_rollback_on_temp_copy() {
        let dir = std::env::temp_dir().join(unique_id("myboost-games-test"));
        fs::create_dir_all(&dir).unwrap();
        let real_dir = default_fortnite_dir();
        let engine_src = real_dir.join("Engine.ini");
        let gus_src = real_dir.join("GameUserSettings.ini");
        let engine_orig = if engine_src.is_file() {
            fs::read(&engine_src).unwrap()
        } else {
            b"[SystemSettings]\r\nr.Old=1\r\n\r\n[Other]\r\nKeep=1\r\n".to_vec()
        };
        let gus_orig = if gus_src.is_file() {
            fs::read(&gus_src).unwrap()
        } else {
            b"[/Script/FortniteGame.FortGameUserSettings]\r\nSettingsId=ABC\r\nFrameRateLimit=60.0\r\n\r\n[ChatSettings]\r\nShowTimeStamps=True\r\n".to_vec()
        };
        fs::write(dir.join("Engine.ini"), &engine_orig).unwrap();
        fs::write(dir.join("GameUserSettings.ini"), &gus_orig).unwrap();
        let targets = vec![
            ApplyFile {
                key: "Engine.ini".into(),
                path: dir.join("Engine.ini"),
                mode: ApplyMode::FortniteEngine,
            },
            ApplyFile {
                key: "GameUserSettings.ini".into(),
                path: dir.join("GameUserSettings.ini"),
                mode: ApplyMode::FortniteGus,
            },
        ];
        let preset = &builtin_presets(FORTNITE_ID)[0];
        let game_id = unique_id("test-game");
        // Бэкапы пишутся в %APPDATA%\MyBoost\backups\games\<test id>, после теста удаляем.
        let backup = apply_configs(&game_id, &targets, &preset.files).unwrap();
        assert!(backup.is_dir());
        let engine_now = fs::read_to_string(dir.join("Engine.ini")).unwrap();
        assert!(engine_now.contains("t.MaxFPS=177"));
        let gus_now = fs::read_to_string(dir.join("GameUserSettings.ini")).unwrap();
        assert!(gus_now.contains("FrameRateLimit=177.000000"));
        assert!(gus_now.contains("SettingsId="));
        assert!(gus_now.contains("ShowTimeStamps=True"));
        let rolled = rollback_last(&game_id, &targets).unwrap();
        assert_eq!(rolled, backup);
        assert_eq!(fs::read(dir.join("Engine.ini")).unwrap(), engine_orig);
        assert_eq!(fs::read(dir.join("GameUserSettings.ini")).unwrap(), gus_orig);
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(backups_root().join(&game_id));
    }
}
