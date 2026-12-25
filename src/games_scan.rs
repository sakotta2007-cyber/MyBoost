//! Автопоиск установленных игр и их конфигов.
//!
//! Источники:
//! - Steam: `steamapps/libraryfolders.vdf` + `appmanifest_*.acf`;
//! - Epic Games: манифесты `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests\*.item`;
//! - реестр Windows: записи Uninstall с признаками игр.
//!
//! Поиск выполняется в фоновом потоке, результаты показываются в окне
//! «Найденные игры», откуда их можно добавить в MyBoost.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::sys::{self, Hive};

/// Найденная на компьютере игра.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetectedGame {
    pub name: String,
    /// Источник: «Steam», «Epic Games» или «Реестр».
    pub source: &'static str,
    /// Путь к exe для запуска (может быть пустым).
    pub exe: String,
    /// Найденный файл конфига (может быть пустым).
    pub config: String,
}

/// Сканирует Steam, Epic Games и реестр. Возвращает отсортированный список
/// без дублей.
pub fn detect_games() -> Vec<DetectedGame> {
    let bases = user_config_bases();
    let mut out = Vec::new();
    detect_steam(&mut out, &bases);
    detect_epic(&mut out, &bases);
    detect_gog(&mut out, &bases);
    detect_registry(&mut out, &bases);
    detect_drive_games(&mut out, &bases);
    dedupe(&mut out);
    out.sort_by_cached_key(|a| (a.name.to_lowercase(), a.source));
    out
}

fn dedupe(list: &mut Vec<DetectedGame>) {
    let mut seen: HashSet<String> = HashSet::new();
    list.retain(|g| {
        let key = if g.exe.trim().is_empty() {
            format!("name:{}", g.name.trim().to_lowercase())
        } else {
            format!("exe:{}", g.exe.trim().to_lowercase())
        };
        seen.insert(key)
    });
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var(name)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
}

fn read_text(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    Some(text.trim_start_matches('\u{feff}').to_string())
}

fn push_unique_dir(list: &mut Vec<PathBuf>, p: PathBuf) {
    if !p.is_dir() {
        return;
    }
    let s = p.to_string_lossy().to_lowercase();
    if !list
        .iter()
        .any(|x| x.to_string_lossy().to_lowercase() == s)
    {
        list.push(p);
    }
}

/// Папки в профиле пользователя, где игры обычно хранят настройки.
fn user_config_bases() -> Vec<PathBuf> {
    let mut bases = Vec::new();
    if let Some(p) = env_path("LOCALAPPDATA") {
        bases.push(p);
    }
    if let Some(p) = env_path("APPDATA") {
        bases.push(p);
    }
    if let Some(profile) = env_path("USERPROFILE") {
        bases.push(profile.join("Documents").join("My Games"));
        bases.push(profile.join("Saved Games"));
        bases.push(profile.join("Documents"));
    }
    bases
}

// ============================================================
//  VDF (Steam)
// ============================================================

#[derive(Debug, Clone, PartialEq)]
enum Vdf {
    Str(String),
    Obj(Vec<(String, Vdf)>),
}

impl Vdf {
    fn as_str(&self) -> Option<&str> {
        match self {
            Vdf::Str(s) => Some(s),
            _ => None,
        }
    }

    fn get(&self, key: &str) -> Option<&Vdf> {
        match self {
            Vdf::Obj(entries) => entries
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            _ => None,
        }
    }

    fn entries(&self) -> &[(String, Vdf)] {
        match self {
            Vdf::Obj(entries) => entries,
            _ => &[],
        }
    }
}

#[derive(Debug, PartialEq)]
enum VdfToken {
    Str(String),
    Open,
    Close,
}

fn tokenize_vdf(text: &str) -> Vec<VdfToken> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        if c == '{' {
            chars.next();
            out.push(VdfToken::Open);
            continue;
        }
        if c == '}' {
            chars.next();
            out.push(VdfToken::Close);
            continue;
        }
        if c == '"' {
            chars.next();
            let mut s = String::new();
            while let Some(ch) = chars.next() {
                match ch {
                    '"' => break,
                    '\\' => {
                        if let Some(next) = chars.next() {
                            match next {
                                '\\' => s.push('\\'),
                                '"' => s.push('"'),
                                'n' => s.push('\n'),
                                't' => s.push('\t'),
                                other => {
                                    s.push('\\');
                                    s.push(other);
                                }
                            }
                        }
                    }
                    other => s.push(other),
                }
            }
            out.push(VdfToken::Str(s));
            continue;
        }
        let mut s = String::new();
        while let Some(&ch) = chars.peek() {
            if ch.is_whitespace() || ch == '{' || ch == '}' || ch == '"' {
                break;
            }
            s.push(ch);
            chars.next();
        }
        if !s.is_empty() {
            out.push(VdfToken::Str(s));
        }
    }
    out
}

fn parse_vdf_object(tokens: &[VdfToken], pos: &mut usize) -> Vdf {
    let mut entries = Vec::new();
    while *pos < tokens.len() {
        match &tokens[*pos] {
            VdfToken::Close => {
                *pos += 1;
                break;
            }
            VdfToken::Open => {
                *pos += 1;
            }
            VdfToken::Str(key) => {
                let key = key.clone();
                *pos += 1;
                if *pos >= tokens.len() {
                    break;
                }
                let value = match &tokens[*pos] {
                    VdfToken::Open => {
                        *pos += 1;
                        parse_vdf_object(tokens, pos)
                    }
                    VdfToken::Str(v) => {
                        let v = v.clone();
                        *pos += 1;
                        Vdf::Str(v)
                    }
                    VdfToken::Close => {
                        *pos += 1;
                        Vdf::Str(String::new())
                    }
                };
                entries.push((key, value));
            }
        }
    }
    Vdf::Obj(entries)
}

fn parse_vdf(text: &str) -> Option<Vdf> {
    let tokens = tokenize_vdf(text);
    if tokens.is_empty() {
        return None;
    }
    let mut pos = 0usize;
    let obj = parse_vdf_object(&tokens, &mut pos);
    match &obj {
        Vdf::Obj(entries) if entries.is_empty() => None,
        _ => Some(obj),
    }
}

fn looks_like_path(s: &str) -> bool {
    let t = s.trim();
    let bytes = t.as_bytes();
    t.len() >= 3 && (bytes.get(1) == Some(&b':') || t.starts_with("\\\\"))
}

/// Библиотеки Steam из `libraryfolders.vdf` (новый и старый формат).
fn libraries_from_vdf(text: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Some(root) = parse_vdf(text) else {
        return out;
    };
    let Some(lf) = root.get("libraryfolders") else {
        return out;
    };
    for (key, val) in lf.entries() {
        let path = match val {
            Vdf::Str(s) => {
                // Старый формат: "1" "D:\\SteamLibrary".
                if key.chars().all(|c| c.is_ascii_digit()) && looks_like_path(s) {
                    Some(s.clone())
                } else {
                    None
                }
            }
            Vdf::Obj(_) => val.get("path").and_then(Vdf::as_str).map(str::to_string),
        };
        if let Some(p) = path {
            let p = p.trim().replace('/', "\\");
            if !p.is_empty() {
                out.push(PathBuf::from(p));
            }
        }
    }
    out
}

fn parse_appmanifest(text: &str) -> Option<(String, String, String)> {
    let root = parse_vdf(text)?;
    let state = root.get("AppState")?;
    let appid = state.get("appid").and_then(Vdf::as_str)?.trim().to_string();
    let name = state.get("name").and_then(Vdf::as_str)?.trim().to_string();
    let installdir = state
        .get("installdir")
        .and_then(Vdf::as_str)?
        .trim()
        .to_string();
    Some((appid, name, installdir))
}

fn steam_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut add = |p: String| {
        let s = p.trim().trim_matches('"').replace('/', "\\");
        if !s.is_empty() {
            push_unique_dir(&mut roots, PathBuf::from(s));
        }
    };
    if let Some(p) = sys::reg_get_str(Hive::Hkcu, "Software\\Valve\\Steam", "SteamPath") {
        add(p);
    }
    if let Some(p) = sys::reg_get_str(Hive::Hklm, "SOFTWARE\\WOW6432Node\\Valve\\Steam", "InstallPath")
    {
        add(p);
    }
    if let Some(p) = sys::reg_get_str(Hive::Hklm, "SOFTWARE\\Valve\\Steam", "InstallPath") {
        add(p);
    }
    for env in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(pf) = env_path(env) {
            add(pf.join("Steam").display().to_string());
        }
    }
    roots
}

fn detect_steam(out: &mut Vec<DetectedGame>, bases: &[PathBuf]) {
    for root in steam_roots() {
        out.extend(scan_steam_root(&root, bases));
    }
}

/// Игры из одной установки Steam (корень + библиотеки из `libraryfolders.vdf`).
fn scan_steam_root(root: &Path, bases: &[PathBuf]) -> Vec<DetectedGame> {
    let mut out = Vec::new();
    let mut libs: Vec<PathBuf> = Vec::new();
    push_unique_dir(&mut libs, root.to_path_buf());
    if let Some(text) = read_text(&root.join("steamapps").join("libraryfolders.vdf")) {
        for lib in libraries_from_vdf(&text) {
            push_unique_dir(&mut libs, lib);
        }
    }
    for lib in libs {
        let steamapps = lib.join("steamapps");
        let Ok(rd) = fs::read_dir(&steamapps) else {
            continue;
        };
        for entry in rd.flatten() {
            let file_name = entry.file_name().to_string_lossy().to_lowercase();
            if !(file_name.starts_with("appmanifest_") && file_name.ends_with(".acf")) {
                continue;
            }
            let Some(text) = read_text(&entry.path()) else {
                continue;
            };
            let Some((appid, name, installdir)) = parse_appmanifest(&text) else {
                continue;
            };
            if name.is_empty() || installdir.is_empty() || appid.is_empty() {
                continue;
            }
            let game_dir = steamapps.join("common").join(installdir.trim());
            if !game_dir.is_dir() {
                continue;
            }
            let exe = pick_game_exe(&game_dir, &name)
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            let config = find_config_hint_in(
                &name,
                Some(&game_dir),
                Some(&appid),
                Some(root),
                bases,
            )
            .map(|p| p.display().to_string())
            .unwrap_or_default();
            out.push(DetectedGame {
                name,
                source: "Steam",
                exe,
                config,
            });
        }
    }
    out
}

// ============================================================
//  Epic Games
// ============================================================

fn detect_epic(out: &mut Vec<DetectedGame>, bases: &[PathBuf]) {
    let program_data = env_path("ProgramData").unwrap_or_else(|| PathBuf::from("C:\\ProgramData"));
    let manifests = program_data
        .join("Epic")
        .join("EpicGamesLauncher")
        .join("Data")
        .join("Manifests");
    out.extend(scan_epic_manifests_dir(&manifests, bases));
}

fn scan_epic_manifests_dir(dir: &Path, bases: &[PathBuf]) -> Vec<DetectedGame> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else {
        return out;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let is_item = path
            .extension()
            .map(|e| e.to_string_lossy().eq_ignore_ascii_case("item"))
            .unwrap_or(false);
        if !is_item {
            continue;
        }
        let Some(text) = read_text(&path) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let name = val
            .get("DisplayName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let install = val
            .get("InstallLocation")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .replace('/', "\\");
        if name.is_empty() || install.is_empty() {
            continue;
        }
        let install_dir = PathBuf::from(install);
        if !install_dir.is_dir() {
            continue;
        }
        let mut exe = String::new();
        if let Some(rel) = val.get("LaunchExecutable").and_then(|v| v.as_str()) {
            let rel = rel.trim().replace('/', "\\");
            if !rel.is_empty() {
                let p = install_dir.join(rel);
                if p.is_file() {
                    exe = p.display().to_string();
                }
            }
        }
        if exe.is_empty() {
            exe = pick_game_exe(&install_dir, &name)
                .map(|p| p.display().to_string())
                .unwrap_or_default();
        }
        let config = find_config_hint_in(&name, Some(&install_dir), None, None, bases)
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        out.push(DetectedGame {
            name,
            source: "Epic Games",
            exe,
            config,
        });
    }
    out
}

// ============================================================
//  GOG и папки с играми на дисках
// ============================================================

fn detect_gog(out: &mut Vec<DetectedGame>, bases: &[PathBuf]) {
    let roots: [(Hive, &str); 3] = [
        (Hive::Hklm, "SOFTWARE\\WOW6432Node\\GOG.com\\Games"),
        (Hive::Hklm, "SOFTWARE\\GOG.com\\Games"),
        (Hive::Hkcu, "Software\\GOG.com\\Games"),
    ];
    for (hive, root_path) in roots {
        for sub in sys::reg_subkey_names(hive, root_path) {
            let key = format!("{}\\{}", root_path, sub);
            let name = sys::reg_get_str(hive, &key, "gameName")
                .unwrap_or_default()
                .trim()
                .to_string();
            let path = sys::reg_get_str(hive, &key, "path")
                .unwrap_or_default()
                .trim()
                .trim_matches('"')
                .replace('/', "\\");
            if name.is_empty() || path.is_empty() {
                continue;
            }
            let game_dir = PathBuf::from(&path);
            if !game_dir.is_dir() {
                continue;
            }
            let mut exe_path = sys::reg_get_str(hive, &key, "exe")
                .map(|s| s.trim().trim_matches('"').replace('/', "\\"))
                .filter(|s| !s.is_empty())
                .map(|s| game_dir.join(s))
                .filter(|p| p.is_file());
            if exe_path.is_none() {
                exe_path = pick_game_exe(&game_dir, &name);
            }
            let exe = exe_path
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            let config = find_config_hint_in(&name, Some(&game_dir), None, None, bases)
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            out.push(DetectedGame {
                name,
                source: "GOG",
                exe,
                config,
            });
        }
    }
}

fn fixed_drive_roots() -> Vec<PathBuf> {
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    const DRIVE_FIXED: u32 = 3;
    let mut out = Vec::new();
    for letter in b'C'..=b'Z' {
        let root = format!("{}:\\", letter as char);
        let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
        let ty = unsafe { GetDriveTypeW(wide.as_ptr()) };
        if ty == DRIVE_FIXED && Path::new(&root).is_dir() {
            out.push(PathBuf::from(root));
        }
    }
    out
}

fn detect_drive_games(out: &mut Vec<DetectedGame>, bases: &[PathBuf]) {
    for drive in fixed_drive_roots() {
        for folder_name in ["Games", "Game", "XboxGames"] {
            let root = drive.join(folder_name);
            if root.is_dir() {
                out.extend(scan_games_folder(&root, bases));
            }
        }
    }
}

/// Игры в папке вида `C:\Games\<Игра>`.
fn scan_games_folder(root: &Path, bases: &[PathBuf]) -> Vec<DetectedGame> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(root) else {
        return out;
    };
    let mut scanned = 0usize;
    for entry in rd.flatten() {
        if scanned >= 100 {
            break;
        }
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        scanned += 1;
        let game_dir = entry.path();
        let name = entry.file_name().to_string_lossy().trim().to_string();
        if name.is_empty() || name.starts_with('.') || name.starts_with('_') {
            continue;
        }
        let Some(exe) = pick_game_exe(&game_dir, &name) else {
            continue;
        };
        let config = find_config_hint_in(&name, Some(&game_dir), None, None, bases)
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        if config.is_empty() && !looks_like_game_dir(&game_dir) {
            continue;
        }
        out.push(DetectedGame {
            name,
            source: "Папка игр",
            exe: exe.display().to_string(),
            config,
        });
    }
    out
}

fn looks_like_game_dir(dir: &Path) -> bool {
    let Ok(rd) = fs::read_dir(dir) else {
        return false;
    };
    for (i, e) in rd.flatten().enumerate() {
        if i > 400 {
            break;
        }
        if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_lowercase();
        if name.ends_with("_data")
            || matches!(
                name.as_str(),
                "content"
                    | "binaries"
                    | "engine"
                    | "saved"
                    | "streamingassets"
                    | "paks"
                    | "resources"
                    | "game"
                    | "data"
                    | "cfg"
                    | "config"
                    | "system"
            )
        {
            return true;
        }
    }
    false
}

// ============================================================
//  Реестр Windows (Uninstall)
// ============================================================

fn detect_registry(out: &mut Vec<DetectedGame>, bases: &[PathBuf]) {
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
            if sys::reg_get_num(hive, &key, "SystemComponent") == Some(1) {
                continue;
            }
            let publisher = sys::reg_get_str(hive, &key, "Publisher").unwrap_or_default();
            let install_location = sys::reg_get_str(hive, &key, "InstallLocation")
                .unwrap_or_default()
                .trim()
                .trim_matches('"')
                .replace('/', "\\");
            if !is_registry_game(&name, &publisher, &install_location) {
                continue;
            }
            let install_dir = PathBuf::from(&install_location);
            let mut exe = sys::reg_get_str(hive, &key, "DisplayIcon")
                .and_then(|icon| exe_from_display_icon(&icon))
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            if exe.is_empty() && install_dir.is_dir() {
                exe = pick_game_exe(&install_dir, &name)
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
            }
            let config = find_config_hint_in(
                &name,
                if install_dir.is_dir() {
                    Some(install_dir.as_path())
                } else {
                    None
                },
                None,
                None,
                bases,
            )
            .map(|p| p.display().to_string())
            .unwrap_or_default();
            // Запись без exe и без конфига для MyBoost бесполезна.
            if exe.is_empty() && config.is_empty() {
                continue;
            }
            out.push(DetectedGame {
                name,
                source: "Реестр",
                exe,
                config,
            });
        }
    }
}

fn is_registry_game(name: &str, publisher: &str, install_location: &str) -> bool {
    let n = name.to_lowercase();
    let p = publisher.to_lowercase();
    let loc = install_location.to_lowercase();
    const EXCLUDE: &[&str] = &[
        "launcher",
        "redistributable",
        "runtime",
        "sdk",
        "driver",
        "anti-cheat",
        "anticheat",
        "easy anti-cheat",
        "punkbuster",
        "social club",
        "game center",
        "mod manager",
        "connect",
        "galaxy",
        "battle.net",
        "riot client",
        "steam",
        "epic games launcher",
        "uplay",
        "companion",
        "overwolf",
        "curseforge",
    ];
    if EXCLUDE.iter().any(|w| n.contains(w)) {
        return false;
    }
    if matches!(n.as_str(), "ea app" | "origin") {
        return false;
    }
    if loc.contains("steamapps\\common")
        || loc.contains("\\epic games\\")
        || loc.contains("\\gog games\\")
        || loc.contains("\\games\\")
    {
        return true;
    }
    const PUBLISHERS: &[&str] = &[
        "ubisoft",
        "rockstar games",
        "2k games",
        "take-two",
        "bethesda",
        "sega",
        "capcom",
        "bandai namco",
        "square enix",
        "riot games",
        "blizzard",
        "wargaming",
        "mojang",
        "electronic arts",
        "cd projekt",
        "warner bros",
        "thq",
        "deep silver",
        "focus entertainment",
        "paradox interactive",
        "techland",
        "crytek",
        "bohemia interactive",
        "krafton",
        "nexon",
        "smilegate",
        "gaijin",
        "valve",
        "epic games",
        "gog.com",
        "larian",
        "remedy",
        "devolver",
        "team17",
        "innogames",
        "my.games",
        "1c-sa",
        "tripwire",
        "coffee stain",
    ];
    if PUBLISHERS.iter().any(|w| p.contains(w)) {
        return true;
    }
    const GAME_NAMES: &[&str] = &[
        "minecraft",
        "grand theft auto",
        "gta v",
        "gta iv",
        "gta san",
        "counter-strike",
        "dota 2",
        "pubg",
        "valorant",
        "league of legends",
        "world of warcraft",
        "overwatch",
        "diablo",
        "call of duty",
        "fortnite",
        "roblox",
        "warframe",
        "destiny 2",
        "apex legends",
        "rust",
        "escape from tarkov",
        "s.t.a.l.k.e.r",
        "stalker",
        "the witcher",
        "cyberpunk 2077",
        "metro exodus",
        "battlefield",
        "need for speed",
        "the sims",
        "star wars",
        "hogwarts legacy",
        "elden ring",
        "baldur's gate",
        "palworld",
        "helldivers",
        "war thunder",
        "crossout",
        "world of tanks",
        "world of warships",
        "mir tankov",
    ];
    GAME_NAMES.iter().any(|w| n.contains(w))
}

/// Извлекает путь к exe из `DisplayIcon` вида `"C:\Game\game.exe",0`.
fn exe_from_display_icon(raw: &str) -> Option<PathBuf> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    let path_part = if let Some(rest) = t.strip_prefix('"') {
        rest.split('"').next().unwrap_or("")
    } else {
        t.split(',').next().unwrap_or(t).trim()
    };
    if !path_part.to_lowercase().ends_with(".exe") {
        return None;
    }
    let p = PathBuf::from(path_part);
    if p.is_file() {
        Some(p)
    } else {
        None
    }
}

// ============================================================
//  Выбор исполняемого файла игры
// ============================================================

fn name_words(name: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in name.chars() {
        if ch.is_alphanumeric() {
            cur.extend(ch.to_lowercase());
        } else if !cur.is_empty() {
            words.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        words.push(cur);
    }
    words
        .into_iter()
        .filter(|w| {
            w.len() >= 3
                && !matches!(
                    w.as_str(),
                    "the"
                        | "and"
                        | "for"
                        | "with"
                        | "game"
                        | "edition"
                        | "definitive"
                        | "remastered"
                        | "deluxe"
                        | "ultimate"
                        | "complete"
                        | "gold"
                        | "goty"
                        | "demo"
                        | "beta"
                )
        })
        .collect()
}

/// Слова из имени папки/файла: учитывает пробелы, дефисы и camelCase.
fn identifier_words(s: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut prev_lower_or_digit = false;
    for ch in s.chars() {
        if !ch.is_alphanumeric() {
            if !cur.is_empty() {
                words.push(std::mem::take(&mut cur));
            }
            prev_lower_or_digit = false;
        } else {
            if ch.is_uppercase() && prev_lower_or_digit && !cur.is_empty() {
                words.push(std::mem::take(&mut cur));
            }
            cur.extend(ch.to_lowercase());
            prev_lower_or_digit = ch.is_lowercase() || ch.is_numeric();
        }
    }
    if !cur.is_empty() {
        words.push(cur);
    }
    words
}

/// Слова из части пути (имя exe/папки) для поиска конфига по exe.
fn path_words(s: &str) -> Vec<String> {
    const IGNORE: &[&str] = &[
        "win64",
        "win32",
        "x64",
        "x86",
        "shipping",
        "binaries",
        "binary",
        "bin",
        "client",
        "launcher",
        "steam",
        "epic",
        "common",
        "program",
        "files",
        "users",
        "windows",
        "system32",
        "syswow64",
        "appdata",
        "local",
        "roaming",
        "programdata",
        "steamapps",
        "game",
        "games",
        "exe",
        "dll",
    ];
    identifier_words(s)
        .into_iter()
        .filter(|w| {
            w.len() >= 2
                && !matches!(
                    w.as_str(),
                    "the"
                        | "and"
                        | "for"
                        | "with"
                        | "of"
                        | "in"
                        | "to"
                        | "on"
                        | "at"
                        | "by"
                        | "an"
                        | "a"
                )
                && !IGNORE.contains(&w.as_str())
        })
        .collect()
}

/// Выбирает наиболее вероятный исполняемый файл игры в папке установки.
fn pick_game_exe(game_dir: &Path, name: &str) -> Option<PathBuf> {
    let words = name_words(name);
    let mut found: Vec<(i32, PathBuf)> = Vec::new();
    let mut visited = 0usize;
    collect_game_exes(game_dir, 0, &words, &mut found, &mut visited);
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    found.into_iter().find(|c| c.0 > 0).map(|c| c.1)
}

fn collect_game_exes(
    dir: &Path,
    depth: usize,
    words: &[String],
    out: &mut Vec<(i32, PathBuf)>,
    visited: &mut usize,
) {
    if depth > 4 || *visited > 300 || out.len() > 200 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    *visited += 1;
    for entry in rd.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        let lower = entry.file_name().to_string_lossy().to_lowercase();
        let path = entry.path();
        if ft.is_dir() {
            if matches!(
                lower.as_str(),
                "redist"
                    | "_commonredist"
                    | "directx"
                    | "dxsetup"
                    | "vcredist"
                    | "dotnet"
                    | "support"
                    | "tools"
                    | "extras"
                    | "bonus"
                    | "soundtrack"
                    | "manual"
                    | "docs"
                    | "sdk"
                    | "crashreports"
                    | "crashreport"
                    | "easyanticheat"
                    | "eac"
                    | "battleye"
                    | "installers"
                    | "install"
                    | "prerequisites"
                    | "__installer"
                    | "engine"
            ) {
                continue;
            }
            collect_game_exes(&path, depth + 1, words, out, visited);
        } else if ft.is_file() && lower.ends_with(".exe") {
            let stem = lower.trim_end_matches(".exe").to_string();
            let score = score_exe(&stem, depth, &path, words);
            if score > 0 {
                out.push((score, path));
            }
        }
    }
}

fn score_exe(stem: &str, depth: usize, path: &Path, words: &[String]) -> i32 {
    let mut score = 0;
    let matched = words.iter().filter(|w| stem.contains(w.as_str())).count();
    if matched > 0 {
        score += 40 + matched as i32 * 10;
    }
    if matches!(stem, "game" | "start" | "play" | "launch" | "run") {
        score += 10;
    }
    if depth == 0 {
        score += 12;
    }
    if stem.contains("shipping") {
        score += 20;
    }
    const PENALTIES: &[(&str, i32)] = &[
        ("unins", -150),
        ("setup", -120),
        ("install", -100),
        ("redist", -150),
        ("crash", -100),
        ("report", -80),
        ("handler", -80),
        ("error", -60),
        ("eac", -120),
        ("easyanticheat", -150),
        ("battleye", -150),
        ("beclient", -120),
        ("helper", -60),
        ("service", -50),
        ("update", -50),
        ("config", -40),
        ("settings", -40),
        ("vcredist", -150),
        ("dotnet", -150),
        ("prereq", -120),
        ("benchmark", -30),
        ("editor", -60),
        ("server", -25),
        ("dedicated", -60),
    ];
    for (pat, pen) in PENALTIES {
        if stem.contains(pat) {
            score += pen;
        }
    }
    if stem.contains("launcher") {
        score -= 15;
    }
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if size >= 1_000_000 {
        score += 8;
    }
    if size >= 10_000_000 {
        score += 12;
    }
    score
}

// ============================================================
//  Поиск файла конфига
// ============================================================

fn find_config_hint_in(
    name: &str,
    install_dir: Option<&Path>,
    appid: Option<&str>,
    steam_root: Option<&Path>,
    bases: &[PathBuf],
) -> Option<PathBuf> {
    // 1. Папки в профиле пользователя (LOCALAPPDATA, My Games и т.п.).
    if let Some(p) = find_user_config(name, bases) {
        return Some(p);
    }
    // 2. Steam userdata: <Steam>\userdata\<account>\<appid>\local\cfg\*.cfg.
    if let (Some(root), Some(appid)) = (steam_root, appid) {
        if let Some(p) = best_steam_userdata_config(root, appid) {
            return Some(p);
        }
    }
    // 3. Файлы конфигов внутри установленной игры.
    if let Some(dir) = install_dir {
        let tokens = name_words(name);
        if let Some(p) = best_install_config(dir, &tokens) {
            return Some(p);
        }
    }
    None
}

fn consider_config_dir(cand: &Path, tokens: &[String], best: &mut Option<(usize, PathBuf)>) {
    let Some(folder) = cand.file_name() else {
        return;
    };
    let dir_words = identifier_words(&folder.to_string_lossy());
    let matched = tokens
        .iter()
        .filter(|t| dir_words.iter().any(|w| w == *t))
        .count();
    if matched == 0 {
        return;
    }
    if let Some(cfg) = best_config_file(cand) {
        let score = matched * 10 + if matched == tokens.len() { 5 } else { 0 };
        if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
            *best = Some((score, cfg));
        }
    }
}

fn find_user_config(name: &str, bases: &[PathBuf]) -> Option<PathBuf> {
    let tokens = name_words(name);
    find_user_config_by_tokens(&tokens, bases)
}

fn find_user_config_by_tokens(tokens: &[String], bases: &[PathBuf]) -> Option<PathBuf> {
    if tokens.is_empty() {
        return None;
    }
    let mut best: Option<(usize, PathBuf)> = None;
    // 1. Непосредственно подпапки баз: LOCALAPPDATA\<Игра>, My Games\<Игра>.
    for base in bases {
        let Ok(rd) = fs::read_dir(base) else {
            continue;
        };
        for (i, e) in rd.flatten().enumerate() {
            if i >= 400 {
                break;
            }
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                consider_config_dir(&e.path(), tokens, &mut best);
            }
        }
    }
    // 2. Второй уровень для Documents: Documents\<Издатель>\<Игра>.
    for base in bases {
        let is_documents = base
            .file_name()
            .map(|n| n.eq_ignore_ascii_case("Documents"))
            .unwrap_or(false);
        if !is_documents {
            continue;
        }
        let Ok(rd) = fs::read_dir(base) else {
            continue;
        };
        for (i, e) in rd.flatten().enumerate() {
            if i >= 80 {
                break;
            }
            if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let Ok(sub) = fs::read_dir(e.path()) else {
                continue;
            };
            for (j, se) in sub.flatten().enumerate() {
                if j >= 40 {
                    break;
                }
                if se.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    consider_config_dir(&se.path(), tokens, &mut best);
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

fn best_steam_userdata_config(steam_root: &Path, appid: &str) -> Option<PathBuf> {
    let rd = fs::read_dir(steam_root.join("userdata")).ok()?;
    let mut best: Option<PathBuf> = None;
    for user in rd.flatten() {
        let local = user.path().join(appid).join("local");
        for rel in ["cfg\\autoexec.cfg", "cfg\\config.cfg", "cfg\\user.cfg"] {
            let p = local.join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
        let cfg_dir = local.join("cfg");
        if let Ok(cfg_rd) = fs::read_dir(&cfg_dir) {
            let mut files: Vec<PathBuf> = cfg_rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension()
                        .map(|e| e.to_string_lossy().eq_ignore_ascii_case("cfg"))
                        .unwrap_or(false)
                })
                .collect();
            files.sort();
            if let Some(p) = files.into_iter().next() {
                best.get_or_insert(p);
            }
        }
    }
    best
}

fn best_install_config(install_dir: &Path, tokens: &[String]) -> Option<PathBuf> {
    let mut found: Vec<(i32, PathBuf)> = Vec::new();
    let mut visited = 0usize;
    collect_install_cfg(install_dir, 0, &mut found, &mut visited);
    found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    if let Some((_, p)) = found.into_iter().next() {
        return Some(p);
    }
    // Запасной вариант: .ini/.cfg в других папках игры (StreamingAssets, UserData и т.п.).
    let mut any: Vec<(i32, PathBuf)> = Vec::new();
    let mut visited = 0usize;
    collect_install_any_config(install_dir, 0, tokens, &mut any, &mut visited);
    any.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    any.into_iter().find(|c| c.0 > 0).map(|c| c.1)
}

fn collect_install_any_config(
    dir: &Path,
    depth: usize,
    tokens: &[String],
    out: &mut Vec<(i32, PathBuf)>,
    visited: &mut usize,
) {
    if depth > 4 || *visited > 250 || out.len() > 120 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    *visited += 1;
    let dir_name = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    for (i, entry) in rd.flatten().enumerate() {
        if i >= 400 || out.len() > 120 {
            break;
        }
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        let lower = entry.file_name().to_string_lossy().to_lowercase();
        let path = entry.path();
        if ft.is_dir() {
            if matches!(
                lower.as_str(),
                "content"
                    | "paks"
                    | "maps"
                    | "sounds"
                    | "textures"
                    | "models"
                    | "audio"
                    | "video"
                    | "movies"
                    | "localization"
                    | "shaders"
                    | "materials"
                    | "animations"
                    | "characters"
                    | "weapons"
                    | "logs"
                    | "cache"
                    | "webcache"
                    | "shadercache"
                    | "crashes"
                    | "crashreports"
                    | "redist"
                    | "redistributable"
                    | "_commonredist"
                    | "directx"
                    | "vcredist"
                    | "dotnet"
                    | "engine"
                    | "binaries"
                    | "managed"
                    | "mono"
                    | "il2cpp_data"
                    | "node_modules"
            ) {
                continue;
            }
            collect_install_any_config(&path, depth + 1, tokens, out, visited);
        } else if ft.is_file() {
            let ext = lower.rsplit('.').next().unwrap_or("");
            if ext == "ini" || ext == "cfg" {
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                let score = score_install_config(&lower, &dir_name, depth, tokens, size);
                if score > 0 {
                    out.push((score, path));
                }
            }
        }
    }
}

fn score_install_config(
    file_lower: &str,
    dir_lower: &str,
    depth: usize,
    tokens: &[String],
    size: u64,
) -> i32 {
    if file_lower.starts_with("default") {
        return -1000;
    }
    let stem = file_lower.rsplit_once('.').map(|(s, _)| s).unwrap_or(file_lower);
    let mut score = 0;
    for t in tokens {
        if t.len() >= 2 && stem.contains(t.as_str()) {
            score += 20;
        }
    }
    if ["config", "settings", "options", "preferences", "user"]
        .iter()
        .any(|k| stem.contains(k))
    {
        score += 15;
    }
    if file_lower == "autoexec.cfg" {
        score += 30;
    }
    match dir_lower {
        "config" | "cfg" | "configs" | "settings" | "userdata" | "streamingassets" => {
            score += 12
        }
        "saved" | "save" | "saves" => score += 6,
        _ => {}
    }
    if dir_lower.ends_with("_data") {
        score += 4;
    }
    if depth == 0 {
        score += 5;
    } else {
        score -= depth as i32 * 3;
    }
    const BAD: &[(&str, i32)] = &[
        ("steam", -60),
        ("fix", -50),
        ("codex", -80),
        ("goldberg", -80),
        ("onlinefix", -80),
        ("cream", -60),
        ("redist", -100),
        ("unins", -100),
        ("setup", -80),
        ("readme", -100),
        ("license", -80),
        ("eula", -80),
        ("achievement", -30),
        ("stats", -25),
        ("cache", -40),
        ("log", -40),
    ];
    for (pat, pen) in BAD {
        if stem.contains(pat) {
            score += pen;
        }
    }
    if size == 0 {
        score -= 15;
    }
    if size > 2_000_000 {
        score -= 30;
    }
    score
}

fn candidate_game_roots(exe_dir: &Path) -> Vec<PathBuf> {
    const CONTAINERS: &[&str] = &[
        "common",
        "steamapps",
        "games",
        "program files",
        "program files (x86)",
        "programdata",
        "users",
        "windows",
        "appdata",
        "local",
        "roaming",
        "local settings",
        "downloads",
        "desktop",
        "documents",
    ];
    let first_name = exe_dir
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    // Поднимаемся выше только если exe лежит в типичной папке с бинарниками
    // (UE: Binaries\Win64, Source: game\bin\win64 и т.п.).
    let nested = matches!(
        first_name.as_str(),
        "win64" | "win32" | "bin" | "binaries" | "x64" | "x86" | "win64_shipping" | "win32_shipping"
    );
    let mut roots = Vec::new();
    let mut cur = Some(exe_dir);
    while let Some(dir) = cur {
        if roots.len() >= 4 {
            break;
        }
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if name.is_empty() || CONTAINERS.contains(&name.as_str()) {
            break;
        }
        roots.push(dir.to_path_buf());
        if !nested {
            break;
        }
        cur = dir.parent();
    }
    roots
}

fn push_token_set(sets: &mut Vec<Vec<String>>, s: &str) {
    let words = path_words(s);
    if !words.is_empty() && !sets.contains(&words) {
        sets.push(words);
    }
}

fn path_token_sets(exe_path: &Path, roots: &[PathBuf]) -> Vec<Vec<String>> {
    let mut sets: Vec<Vec<String>> = Vec::new();
    if let Some(stem) = exe_path.file_stem() {
        push_token_set(&mut sets, &stem.to_string_lossy());
    }
    if let Some(dir) = exe_path.parent().and_then(|p| p.file_name()) {
        push_token_set(&mut sets, &dir.to_string_lossy());
    }
    for root in roots {
        if let Some(name) = root.file_name() {
            push_token_set(&mut sets, &name.to_string_lossy());
        }
    }
    sets
}

/// Возвращает appid игры, если exe лежит в библиотеке Steam
/// (`steamapps\common\<Игра>\...`).
fn steam_appid_for_exe(exe_path: &Path) -> Option<String> {
    let comps: Vec<String> = exe_path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let idx = comps
        .iter()
        .position(|c| c.eq_ignore_ascii_case("steamapps"))?;
    if !comps
        .get(idx + 1)
        .map(|c| c.eq_ignore_ascii_case("common"))
        .unwrap_or(false)
    {
        return None;
    }
    let game_folder = comps.get(idx + 2)?;
    let mut library_root = PathBuf::new();
    for c in exe_path.components().take(idx) {
        library_root.push(c.as_os_str());
    }
    let rd = fs::read_dir(library_root.join("steamapps")).ok()?;
    for e in rd.flatten() {
        let fname = e.file_name().to_string_lossy().to_lowercase();
        if !(fname.starts_with("appmanifest_") && fname.ends_with(".acf")) {
            continue;
        }
        let Some(text) = read_text(&e.path()) else {
            continue;
        };
        let Some((appid, _name, installdir)) = parse_appmanifest(&text) else {
            continue;
        };
        if installdir.eq_ignore_ascii_case(game_folder) {
            return Some(appid);
        }
    }
    None
}

fn find_config_for_exe_in(
    exe_path: &Path,
    bases: &[PathBuf],
    steam_roots_list: &[PathBuf],
) -> Option<PathBuf> {
    let exe_dir = exe_path.parent()?;
    if exe_dir.as_os_str().is_empty() {
        return None;
    }
    let roots = candidate_game_roots(exe_dir);
    let token_sets = path_token_sets(exe_path, &roots);
    // 1. Папки в профиле пользователя по имени exe / папки игры.
    for tokens in &token_sets {
        if let Some(cfg) = find_user_config_by_tokens(tokens, bases) {
            return Some(cfg);
        }
    }
    // 2. Steam userdata, если exe лежит в steamapps\common\<Игра>.
    if let Some(appid) = steam_appid_for_exe(exe_path) {
        for root in steam_roots_list {
            if let Some(cfg) = best_steam_userdata_config(root, &appid) {
                return Some(cfg);
            }
        }
    }
    // 3. Файлы конфигов внутри папки установки игры.
    let mut all_tokens: Vec<String> = Vec::new();
    for set in &token_sets {
        for t in set {
            if !all_tokens.contains(t) {
                all_tokens.push(t.clone());
            }
        }
    }
    for root in &roots {
        if let Some(cfg) = best_install_config(root, &all_tokens) {
            return Some(cfg);
        }
    }
    None
}

/// Ищет файл конфига игры только по пути к её exe (без названия игры).
/// Проверяет профиль пользователя (имя exe/папки), Steam userdata и
/// файлы .ini/.cfg внутри папки установки.
pub fn find_config_for_exe(exe: &str) -> Option<PathBuf> {
    let exe = exe.trim().trim_matches('"');
    if exe.is_empty() {
        return None;
    }
    let bases = user_config_bases();
    let roots = steam_roots();
    find_config_for_exe_in(Path::new(exe), &bases, &roots)
}

fn collect_install_cfg(
    dir: &Path,
    depth: usize,
    out: &mut Vec<(i32, PathBuf)>,
    visited: &mut usize,
) {
    if depth > 3 || *visited > 150 || out.len() > 80 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    *visited += 1;
    for entry in rd.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        let lower = entry.file_name().to_string_lossy().to_lowercase();
        let path = entry.path();
        if ft.is_dir() {
            if matches!(lower.as_str(), "cfg" | "config" | "configs" | "settings") {
                let mut files: Vec<(i32, PathBuf)> = Vec::new();
                collect_config_files(&path, 0, &mut files);
                found_extend(out, files, depth);
            } else if !matches!(
                lower.as_str(),
                "content"
                    | "paks"
                    | "data"
                    | "maps"
                    | "sounds"
                    | "textures"
                    | "models"
                    | "audio"
                    | "video"
                    | "movies"
                    | "localization"
                    | "shaders"
                    | "materials"
                    | "animations"
                    | "characters"
                    | "weapons"
                    | "save"
                    | "saves"
                    | "logs"
                    | "cache"
                    | "webcache"
            ) {
                collect_install_cfg(&path, depth + 1, out, visited);
            }
        }
    }
}

fn found_extend(out: &mut Vec<(i32, PathBuf)>, mut files: Vec<(i32, PathBuf)>, depth: usize) {
    for (score, p) in files.drain(..) {
        if out.len() >= 80 {
            break;
        }
        out.push((score + depth as i32, p));
    }
}

/// Ищет подходящий файл конфига в каталоге игры (профиль пользователя).
fn best_config_file(dir: &Path) -> Option<PathBuf> {
    const KNOWN: &[&str] = &[
        "Saved\\Config\\WindowsClient\\GameUserSettings.ini",
        "Saved\\Config\\Windows\\GameUserSettings.ini",
        "Saved\\Config\\WindowsNoEditor\\GameUserSettings.ini",
        "Saved\\Config\\WindowsClient\\Engine.ini",
        "Saved\\Config\\Windows\\Engine.ini",
        "Saved\\Config\\WindowsNoEditor\\Engine.ini",
        "config.ini",
        "Config\\config.ini",
        "settings.ini",
        "Config\\settings.ini",
        "user.cfg",
        "autoexec.cfg",
        "config.cfg",
    ];
    for rel in KNOWN {
        let p = dir.join(rel);
        if p.is_file() {
            return Some(p);
        }
    }
    let mut found: Vec<(i32, PathBuf)> = Vec::new();
    collect_config_files(dir, 0, &mut found);
    found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    found.into_iter().next().map(|(_, p)| p)
}

fn collect_config_files(dir: &Path, depth: usize, out: &mut Vec<(i32, PathBuf)>) {
    if depth > 3 || out.len() > 200 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut count = 0usize;
    for entry in rd.flatten() {
        count += 1;
        if count > 300 || out.len() > 200 {
            break;
        }
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        let lower = entry.file_name().to_string_lossy().to_lowercase();
        let path = entry.path();
        if ft.is_dir() {
            if matches!(
                lower.as_str(),
                "logs"
                    | "crashes"
                    | "cache"
                    | "webcache"
                    | "shadercache"
                    | "binaries"
                    | "content"
                    | "paks"
                    | "node_modules"
            ) {
                continue;
            }
            collect_config_files(&path, depth + 1, out);
        } else if ft.is_file() {
            let ext = lower.rsplit('.').next().unwrap_or("");
            if (ext == "ini" || ext == "cfg") && !lower.starts_with("default") {
                let rank = match lower.as_str() {
                    "gameusersettings.ini" => 0,
                    "engine.ini" => 1,
                    "autoexec.cfg" => 2,
                    "config.cfg" => 3,
                    "settings.ini" => 4,
                    "user.cfg" => 5,
                    _ => 10,
                };
                out.push((rank + depth as i32, path));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Mutex;

    static NEXT: AtomicU64 = AtomicU64::new(0);
    static LOCK: Mutex<()> = Mutex::new(());

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "myboost-scan-{}-{}-{}",
            tag,
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, text: &str) {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p).unwrap();
        }
        fs::write(path, text).unwrap();
    }

    #[test]
    fn parses_library_folders_new_and_old_format() {
        let new = r#"
"libraryfolders"
{
    "0"
    {
        "path" "C:\\Program Files (x86)\\Steam"
        "label" ""
        "apps" { "730" "123" }
    }
    "1"
    {
        "path" "D:\\SteamLibrary"
    }
}
"#;
        assert_eq!(
            libraries_from_vdf(new),
            vec![
                PathBuf::from(r"C:\Program Files (x86)\Steam"),
                PathBuf::from(r"D:\SteamLibrary"),
            ]
        );
        let old = r#"
"libraryfolders"
{
    "TimeNextStatsReport" "123"
    "ContentStatsID" "-42"
    "1" "E:\\Games\\Steam"
}
"#;
        assert_eq!(
            libraries_from_vdf(old),
            vec![PathBuf::from(r"E:\Games\Steam")]
        );
    }

    #[test]
    fn scans_steam_root_with_library() {
        let _g = LOCK.lock().unwrap();
        let root = temp_dir("steam");
        let lib2 = temp_dir("steamlib");
        let vdf = format!(
            "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
            root.display().to_string().replace('\\', "\\\\"),
            lib2.display().to_string().replace('\\', "\\\\")
        );
        write(&root.join("steamapps").join("libraryfolders.vdf"), &vdf);
        write(
            &root.join("steamapps").join("appmanifest_100.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"100\"\n\t\"name\"\t\t\"Test Game\"\n\t\"installdir\"\t\t\"TestGame\"\n}\n",
        );
        write(&root.join("steamapps").join("common").join("TestGame").join("TestGame.exe"), "MZ");
        write(
            &lib2.join("steamapps").join("appmanifest_200.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"200\"\n\t\"name\"\t\t\"Second Game\"\n\t\"installdir\"\t\t\"Second\"\n}\n",
        );
        write(&lib2.join("steamapps").join("common").join("Second").join("Second.exe"), "MZ");
        // Нет installdir на диске — манифест должен быть пропущен.
        write(
            &root.join("steamapps").join("appmanifest_300.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"300\"\n\t\"name\"\t\t\"Missing Game\"\n\t\"installdir\"\t\t\"Missing\"\n}\n",
        );

        let games = scan_steam_root(&root, &[]);
        assert_eq!(games.len(), 2);
        let g1 = games.iter().find(|g| g.name == "Test Game").unwrap();
        assert_eq!(g1.source, "Steam");
        assert_eq!(
            PathBuf::from(&g1.exe),
            root.join("steamapps")
                .join("common")
                .join("TestGame")
                .join("TestGame.exe")
        );
        let g2 = games.iter().find(|g| g.name == "Second Game").unwrap();
        assert_eq!(
            PathBuf::from(&g2.exe),
            lib2.join("steamapps")
                .join("common")
                .join("Second")
                .join("Second.exe")
        );

        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&lib2);
    }

    #[test]
    fn finds_config_in_user_profile_dir() {
        let _g = LOCK.lock().unwrap();
        let base = temp_dir("cfgbase");
        let cfg_dir = base
            .join("FortniteGame")
            .join("Saved")
            .join("Config")
            .join("WindowsClient");
        let expected = cfg_dir.join("GameUserSettings.ini");
        write(&expected, "[/Script/FortniteGame.FortGameUserSettings]\n");
        write(&cfg_dir.join("Engine.ini"), "[SystemSettings]\n");
        let found = find_config_hint_in("Fortnite", None, None, None, &[base.clone()]).unwrap();
        assert_eq!(found, expected);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn finds_config_in_documents_publisher_game_dir() {
        let _g = LOCK.lock().unwrap();
        let docs = temp_dir("docs").join("Documents");
        let game_dir = docs.join("Rockstar Games").join("GTA V Test");
        let expected = game_dir.join("settings.ini");
        write(&expected, "[Settings]\n");
        let found = find_config_hint_in("GTA V Test", None, None, None, &[docs.clone()]).unwrap();
        assert_eq!(found, expected);
        let _ = fs::remove_dir_all(docs.parent().unwrap());
    }

    #[test]
    fn finds_config_in_steam_userdata() {
        let _g = LOCK.lock().unwrap();
        let root = temp_dir("steamuser");
        let expected = root
            .join("userdata")
            .join("12345")
            .join("730")
            .join("local")
            .join("cfg")
            .join("autoexec.cfg");
        write(&expected, "volume 1\n");
        let found = find_config_hint_in("Counter-Strike 2", None, Some("730"), Some(&root), &[]).unwrap();
        assert_eq!(found, expected);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn finds_config_inside_install_dir() {
        let _g = LOCK.lock().unwrap();
        let game_dir = temp_dir("installcfg");
        let expected = game_dir
            .join("game")
            .join("csgo")
            .join("cfg")
            .join("autoexec.cfg");
        write(&expected, "volume 1\n");
        let found = find_config_hint_in("CS Test", Some(&game_dir), None, None, &[]).unwrap();
        assert_eq!(found, expected);
        let _ = fs::remove_dir_all(&game_dir);
    }

    #[test]
    fn scans_epic_manifests() {
        let _g = LOCK.lock().unwrap();
        let root = temp_dir("epic");
        let manifests = root.join("manifests");
        let game_dir = root.join("GameInstall");
        fs::create_dir_all(&game_dir).unwrap();
        fs::write(game_dir.join("Game.exe"), "MZ").unwrap();
        let item = serde_json::json!({
            "DisplayName": "Epic Test Game",
            "InstallLocation": game_dir.display().to_string(),
            "LaunchExecutable": "Game.exe",
        });
        write(&manifests.join("abc.item"), &item.to_string());
        // Битый манифест не должен ломать сканирование.
        write(&manifests.join("broken.item"), "{not json");
        let list = scan_epic_manifests_dir(&manifests, &[]);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Epic Test Game");
        assert_eq!(list[0].source, "Epic Games");
        assert_eq!(PathBuf::from(&list[0].exe), game_dir.join("Game.exe"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn pick_game_exe_prefers_main_executable() {
        let _g = LOCK.lock().unwrap();
        let dir = temp_dir("exe");
        for rel in [
            "unins000.exe",
            "CrashReportClient.exe",
            "Redist\\dxsetup.exe",
            "Launcher.exe",
        ] {
            write(&dir.join(rel), "MZ");
        }
        let main = dir
            .join("Binaries")
            .join("Win64")
            .join("CoolGame-Win64-Shipping.exe");
        write(&main, "MZ");
        assert_eq!(pick_game_exe(&dir, "Cool Game").unwrap(), main);

        let dir2 = temp_dir("exe2");
        let root_exe = dir2.join("CoolGame.exe");
        write(&root_exe, "MZ");
        write(&dir2.join("Launcher.exe"), "MZ");
        assert_eq!(pick_game_exe(&dir2, "Cool Game").unwrap(), root_exe);

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&dir2);
    }

    #[test]
    fn parses_display_icon() {
        let _g = LOCK.lock().unwrap();
        let dir = temp_dir("icon");
        let exe = dir.join("game.exe");
        write(&exe, "MZ");
        assert_eq!(
            exe_from_display_icon(&format!("\"{}\",0", exe.display())),
            Some(exe.clone())
        );
        assert_eq!(
            exe_from_display_icon(&format!("{},0", exe.display())),
            Some(exe.clone())
        );
        assert_eq!(exe_from_display_icon("C:\\Windows\\System32\\shell32.dll,0"), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn registry_filter_skips_launchers_and_utilities() {
        assert!(is_registry_game(
            "Cyberpunk 2077",
            "CD PROJEKT RED",
            r"D:\Games\Cyberpunk 2077"
        ));
        assert!(is_registry_game("The Witcher 3", "CD PROJEKT RED", ""));
        assert!(is_registry_game(
            "Some Indie Game",
            "Unknown Studio",
            r"D:\SteamLibrary\steamapps\common\SomeGame"
        ));
        assert!(is_registry_game(
            "Repack Game",
            "FreeTP.Org",
            r"C:\Games\Repack Game\"
        ));
        assert!(!is_registry_game(
            "Steam",
            "Valve Corporation",
            r"C:\Program Files (x86)\Steam"
        ));
        assert!(!is_registry_game(
            "Epic Games Launcher",
            "Epic Games, Inc.",
            ""
        ));
        assert!(!is_registry_game("Ubisoft Connect", "Ubisoft", ""));
        assert!(!is_registry_game("EA app", "Electronic Arts", ""));
        assert!(!is_registry_game(
            "Microsoft Visual C++ 2015 Redistributable",
            "Microsoft Corporation",
            ""
        ));
        assert!(!is_registry_game(
            "Google Chrome",
            "Google LLC",
            r"C:\Program Files\Google\Chrome"
        ));
    }

    #[test]
    fn scans_games_folder_and_skips_non_games() {
        let _g = LOCK.lock().unwrap();
        let root = temp_dir("gamesfolder");
        let game_dir = root.join("My Cool Game");
        write(&game_dir.join("MyCoolGame.exe"), "MZ");
        let cfg = game_dir
            .join("MyCoolGame_Data")
            .join("settings.ini");
        write(&cfg, "[Settings]\n");
        fs::create_dir_all(root.join("Docs")).unwrap();
        write(&root.join("Utility").join("tool.exe"), "MZ");
        let list = scan_games_folder(&root, &[]);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "My Cool Game");
        assert_eq!(list[0].source, "Папка игр");
        assert_eq!(PathBuf::from(&list[0].exe), game_dir.join("MyCoolGame.exe"));
        assert_eq!(PathBuf::from(&list[0].config), cfg);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn finds_config_by_exe_inside_install_dir() {
        let _g = LOCK.lock().unwrap();
        let root = temp_dir("byexe");
        let game_dir = root.join("We Were Here Tomorrow");
        let exe = game_dir.join("We Were Here Tomorrow.exe");
        write(&exe, "MZ");
        let expected = game_dir
            .join("We Were Here Tomorrow_Data")
            .join("StreamingAssets")
            .join("WeWereHereTomorrow.ini");
        write(&expected, "[Settings]\n");
        write(&game_dir.join("SteamFix.ini"), "[Steam]\n");
        write(
            &game_dir.join("FreeTP").join("UserData").join("Stats.ini"),
            "[Stats]\n",
        );
        let found = find_config_for_exe_in(&exe, &[], &[]).unwrap();
        assert_eq!(found, expected);
        // Обычный exe без конфигов рядом — None, а не случайный файл.
        let empty_dir = root.join("EmptyGame");
        let empty_exe = empty_dir.join("EmptyGame.exe");
        write(&empty_exe, "MZ");
        assert!(find_config_for_exe_in(&empty_exe, &[], &[]).is_none());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn finds_config_by_exe_in_user_profile() {
        let _g = LOCK.lock().unwrap();
        let root = temp_dir("byexe-profile");
        let base = root.join("Local");
        let cfg_dir = base
            .join("CoolGame")
            .join("Saved")
            .join("Config")
            .join("WindowsClient");
        let expected = cfg_dir.join("GameUserSettings.ini");
        write(&expected, "[Settings]\n");
        let exe = root.join("CoolGame.exe");
        write(&exe, "MZ");
        let found = find_config_for_exe_in(&exe, &[base], &[]).unwrap();
        assert_eq!(found, expected);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn finds_config_by_exe_in_steam_userdata() {
        let _g = LOCK.lock().unwrap();
        let root = temp_dir("byexe-steam");
        let steam_root = root.join("Steam");
        let lib = root.join("Library");
        let game_dir = lib.join("steamapps").join("common").join("CSTest");
        let exe = game_dir.join("game").join("bin").join("win64").join("cs2.exe");
        write(&exe, "MZ");
        write(
            &lib.join("steamapps").join("appmanifest_730.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"730\"\n\t\"name\"\t\t\"CS Test\"\n\t\"installdir\"\t\t\"CSTest\"\n}\n",
        );
        let expected = steam_root
            .join("userdata")
            .join("123")
            .join("730")
            .join("local")
            .join("cfg")
            .join("autoexec.cfg");
        write(&expected, "volume 1\n");
        let found = find_config_for_exe_in(&exe, &[], &[steam_root]).unwrap();
        assert_eq!(found, expected);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn dedupe_prefers_first_source() {
        let mut list = vec![
            DetectedGame {
                name: "Game".into(),
                source: "Steam",
                exe: r"D:\Game\game.exe".into(),
                config: String::new(),
            },
            DetectedGame {
                name: "Game".into(),
                source: "Реестр",
                exe: r"d:\game\GAME.EXE".into(),
                config: String::new(),
            },
            DetectedGame {
                name: "Other".into(),
                source: "Реестр",
                exe: String::new(),
                config: String::new(),
            },
        ];
        dedupe(&mut list);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].source, "Steam");
    }
}
