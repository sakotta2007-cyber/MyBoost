//! Схемы электропитания Windows: список, переключение, удаление и импорт.
//!
//! Список читается через WMI (`Win32_PowerPlan`) в PowerShell с UTF-8, поэтому
//! русские названия схем не зависят от кодовой страницы консоли. Переключение и
//! удаление выполняются штатной утилитой `powercfg.exe`.
//!
//! Импорт стандартных схем не зависит от того, существуют ли они в Windows:
//! в exe вшиты их шаблоны `.pow` (`assets/power/*.pow`), и импорт всегда создаёт
//! новый экземпляр схемы через `powercfg /import <файл> <новый GUID>`. Поэтому
//! схему можно удалить и импортировать заново сколько угодно раз.

use std::hash::{BuildHasher, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::sys;

/// Встроенные (шаблонные) схемы Windows, которые можно импортировать.
pub const BALANCED_GUID: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
pub const HIGH_PERFORMANCE_GUID: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
pub const POWER_SAVER_GUID: &str = "a1841308-3541-4fab-bc81-f71556f20b4a";
pub const ULTIMATE_PERFORMANCE_GUID: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";

#[derive(Clone, Debug)]
pub struct PowerScheme {
    pub guid: String,
    pub name: String,
    pub active: bool,
}

/// Описание схемы, которую можно импортировать из встроенного шаблона `.pow`.
pub struct PowerTemplate {
    pub id: &'static str,
    pub title: &'static str,
    pub guid: &'static str,
    /// Содержимое стандартной схемы в формате `powercfg /export`.
    pub pow: &'static [u8],
    pub desc: &'static str,
}

/// Порядок как в референсе: от максимальной производительности к экономии.
pub const TEMPLATES: &[PowerTemplate] = &[
    PowerTemplate {
        id: "ultimate",
        title: "Максимальная производительность",
        guid: ULTIMATE_PERFORMANCE_GUID,
        pow: include_bytes!("../assets/power/ultimate.pow"),
        desc: "Самая агрессивная схема: процессор и накопители не переходят в энергосбережение. Даёт максимум отзывчивости в играх и тяжёлых задачах, но заметно повышает энергопотребление и нагрев — лучше для настольного ПК.",
    },
    PowerTemplate {
        id: "high",
        title: "Высокая производительность",
        guid: HIGH_PERFORMANCE_GUID,
        pow: include_bytes!("../assets/power/high.pow"),
        desc: "Процессор чаще работает на повышенных частотах, а система реже уходит в сон. Хороший компромисс между скоростью, нагревом и шумом вентиляторов.",
    },
    PowerTemplate {
        id: "balanced",
        title: "Сбалансированная",
        guid: BALANCED_GUID,
        pow: include_bytes!("../assets/power/balanced.pow"),
        desc: "Штатная схема Windows: производительность и энергопотребление подстраиваются под нагрузку автоматически. Подходит для большинства сценариев.",
    },
    PowerTemplate {
        id: "saver",
        title: "Экономия энергии",
        guid: POWER_SAVER_GUID,
        pow: include_bytes!("../assets/power/saver.pow"),
        desc: "Ограничивает частоты процессора и другие энергоёмкие функции, чтобы продлить работу от батареи. Полезна на ноутбуках и при тихом сценарии работы.",
    },
];

fn valid_guid(guid: &str) -> bool {
    guid.len() == 36
        && guid.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// Новый случайный GUID (версия 4) для импортируемой схемы.
fn new_guid() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let state = std::collections::hash_map::RandomState::new();
    let mut h1 = state.build_hasher();
    h1.write_u128(nanos);
    h1.write_u64(seq);
    h1.write_u32(std::process::id());
    let a = h1.finish();
    let mut h2 = state.build_hasher();
    h2.write_u64(a);
    h2.write_u64(seq ^ 0x9e37_79b9_7f4a_7c15);
    h2.write_u128(nanos);
    let b = h2.finish();

    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&a.to_le_bytes());
    bytes[8..].copy_from_slice(&b.to_le_bytes());
    bytes[6] = (bytes[6] & 0x0f) | 0x40; // версия 4
    bytes[8] = (bytes[8] & 0x3f) | 0x80; // вариант RFC 4122

    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

/// Все схемы электропитания Windows в порядке, который отдаёт WMI.
pub fn list_schemes() -> Result<Vec<PowerScheme>, String> {
    let script = r#"
$plans = @(Get-CimInstance -Namespace root/cimv2/power -ClassName Win32_PowerPlan | ForEach-Object {
    [pscustomobject]@{
        Guid = (($_.InstanceID -replace '^.*\{', '') -replace '\}.*$', '')
        Name = [string]$_.ElementName
        Active = [bool]$_.IsActive
    }
})
$plans | ConvertTo-Json -Compress -Depth 3
"#;
    let out = sys::run_ps(script);
    let text = out.trim().trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Err("Windows не вернула список схем электропитания".into());
    }
    let value: Value = serde_json::from_str(text)
        .map_err(|e| format!("некорректный ответ о схемах электропитания: {}", e))?;
    let items: Vec<&Value> = match &value {
        Value::Array(a) => a.iter().collect(),
        Value::Object(_) => vec![&value],
        _ => Vec::new(),
    };
    let mut schemes = Vec::new();
    for item in items {
        let guid = item
            .get("Guid")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if !valid_guid(&guid) {
            continue;
        }
        let name = item
            .get("Name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .trim_start_matches('\u{feff}')
            .to_string();
        let name = if name.is_empty() {
            "Схема электропитания".to_string()
        } else {
            name
        };
        let active = item
            .get("Active")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        schemes.push(PowerScheme { guid, name, active });
    }
    if schemes.is_empty() {
        return Err("схемы электропитания не найдены".into());
    }
    Ok(schemes)
}

/// Делает схему активной (`powercfg /setactive`).
pub fn set_active_scheme(guid: &str) -> Result<(), String> {
    if !valid_guid(guid) {
        return Err("некорректный идентификатор схемы электропитания".into());
    }
    match sys::run_hidden("powercfg.exe", &["/setactive", guid]) {
        Ok((true, _)) => Ok(()),
        Ok((false, _)) => Err("Windows не удалось сделать схему активной".into()),
        Err(e) => Err(e),
    }
}

/// Удаляет схему (`powercfg /delete`). Активную схему Windows удалить не даст.
/// Стандартные схемы удалять разрешено: их всегда можно импортировать заново
/// из встроенных шаблонов `.pow`.
pub fn delete_scheme(guid: &str) -> Result<(), String> {
    if !valid_guid(guid) {
        return Err("некорректный идентификатор схемы электропитания".into());
    }
    match sys::run_hidden("powercfg.exe", &["/delete", guid]) {
        Ok((true, _)) => Ok(()),
        Ok((false, _)) => Err(
            "Windows не удалось удалить схему (возможно, она активна или защищена системой)"
                .into(),
        ),
        Err(e) => Err(e),
    }
}

fn template_path(tpl: &PowerTemplate) -> PathBuf {
    std::env::temp_dir().join(format!(
        "MyBoost-power-{}-{}-{}.pow",
        tpl.id,
        std::process::id(),
        new_guid()
    ))
}

/// Создаёт новый экземпляр стандартной схемы из встроенного шаблона `.pow`:
/// `powercfg /import <файл> <новый GUID>`. Работает всегда — даже если
/// стандартная схема была удалена из Windows или изменена пользователем.
pub fn import_scheme(template: &PowerTemplate) -> Result<(), String> {
    let path = template_path(template);
    std::fs::write(&path, template.pow)
        .map_err(|e| format!("не удалось подготовить шаблон схемы «{}»: {}", template.title, e))?;
    let guid = new_guid();
    let res = sys::run_hidden(
        "powercfg.exe",
        &["/import", &path.to_string_lossy(), &guid],
    );
    let _ = std::fs::remove_file(&path);
    match res {
        Ok((true, _)) => Ok(()),
        Ok((false, _)) => Err(format!(
            "Windows не удалось импортировать схему «{}» (шаблон {})",
            template.title, template.guid
        )),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn validates_guid() {
        assert!(valid_guid(BALANCED_GUID));
        assert!(valid_guid(ULTIMATE_PERFORMANCE_GUID));
        assert!(!valid_guid("381b4222-f694-41f0-9685-ff5bb260df2"));
        assert!(!valid_guid("zzzzzzzz-f694-41f0-9685-ff5bb260df2e"));
        assert!(!valid_guid(""));
    }

    #[test]
    fn generates_unique_guids() {
        let mut seen = std::collections::HashSet::new();
        for _ in 0..100 {
            let g = new_guid().to_ascii_lowercase();
            assert!(valid_guid(&g), "некорректный GUID: {}", g);
            assert_eq!(&g[14..15], "4", "GUID должен быть версии 4: {}", g);
            assert!(seen.insert(g), "GUID повторился");
        }
    }

    #[test]
    fn templates_are_complete() {
        assert_eq!(TEMPLATES.len(), 4);
        for t in TEMPLATES {
            assert!(valid_guid(t.guid));
            assert_eq!(t.pow.len(), 8192, "{}: неожиданный размер .pow", t.title);
            assert_eq!(&t.pow[..4], b"regf", "{}: заголовок .pow", t.title);
            assert!(!t.desc.is_empty());
        }
    }

    /// Живая проверка импорта: каждый встроенный шаблон импортируется с новым
    /// GUID, появляется в списке с нужным названием, не становится активным и
    /// затем удаляется. Исходные схемы и активная схема не меняются.
    /// Запуск вручную: `cargo test --release live_import_templates -- --ignored --nocapture`
    #[test]
    #[ignore = "создаёт и удаляет тестовые схемы электропитания; запускать вручную"]
    fn live_import_templates() {
        let before = list_schemes().expect("список схем до теста");
        let active_before: Vec<String> = before
            .iter()
            .filter(|s| s.active)
            .map(|s| s.guid.clone())
            .collect();
        let mut existing: HashMap<String, String> = before
            .iter()
            .map(|s| (s.guid.clone(), s.name.clone()))
            .collect();
        for tpl in TEMPLATES {
            import_scheme(tpl).unwrap_or_else(|e| panic!("{}: {}", tpl.title, e));
            let after = list_schemes().expect("список схем после импорта");
            let added: Vec<&PowerScheme> = after
                .iter()
                .filter(|s| !existing.contains_key(&s.guid))
                .collect();
            assert_eq!(
                added.len(),
                1,
                "{}: должна появиться ровно одна новая схема",
                tpl.title
            );
            let new_scheme = added[0];
            println!(
                "{}: импортирована как {} ({})",
                tpl.title, new_scheme.name, new_scheme.guid
            );
            assert_eq!(new_scheme.name, tpl.title, "название импортированной схемы");
            assert!(!new_scheme.active, "импортированная схема не должна стать активной");
            delete_scheme(&new_scheme.guid).expect("удаление тестовой схемы");
            existing.insert(new_scheme.guid.clone(), new_scheme.name.clone());
            let restored = list_schemes().expect("список схем после удаления");
            let active_after: Vec<String> = restored
                .iter()
                .filter(|s| s.active)
                .map(|s| s.guid.clone())
                .collect();
            assert_eq!(active_after, active_before, "активная схема не должна меняться");
        }
        let final_list = list_schemes().expect("итоговый список схем");
        assert_eq!(final_list.len(), before.len());
    }
}
