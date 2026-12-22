//! Схемы электропитания Windows: список, переключение, удаление и импорт.
//!
//! Список читается через WMI (`Win32_PowerPlan`) в PowerShell с UTF-8, поэтому
//! русские названия схем не зависят от кодовой страницы консоли. Переключение,
//! удаление и импорт выполняются штатной утилитой `powercfg.exe`.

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

/// Описание схемы, которую можно импортировать (продублировать из шаблона Windows).
pub struct PowerTemplate {
    pub id: &'static str,
    pub title: &'static str,
    pub guid: &'static str,
    pub desc: &'static str,
}

/// Порядок как в референсе: от максимальной производительности к экономии.
pub const TEMPLATES: &[PowerTemplate] = &[
    PowerTemplate {
        id: "ultimate",
        title: "Максимальная производительность",
        guid: ULTIMATE_PERFORMANCE_GUID,
        desc: "Самая агрессивная схема: процессор и накопители не переходят в энергосбережение. Даёт максимум отзывчивости в играх и тяжёлых задачах, но заметно повышает энергопотребление и нагрев — лучше для настольного ПК.",
    },
    PowerTemplate {
        id: "high",
        title: "Высокая производительность",
        guid: HIGH_PERFORMANCE_GUID,
        desc: "Процессор чаще работает на повышенных частотах, а система реже уходит в сон. Хороший компромисс между скоростью, нагревом и шумом вентиляторов.",
    },
    PowerTemplate {
        id: "balanced",
        title: "Сбалансированная",
        guid: BALANCED_GUID,
        desc: "Штатная схема Windows: производительность и энергопотребление подстраиваются под нагрузку автоматически. Подходит для большинства сценариев.",
    },
    PowerTemplate {
        id: "saver",
        title: "Экономия энергии",
        guid: POWER_SAVER_GUID,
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
        Ok((false, _)) => {
            Err("Windows не удалось сделать схему активной".into())
        }
        Err(e) => Err(e),
    }
}

/// Удаляет схему (`powercfg /delete`). Активную схему Windows удалить не даст.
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

/// Создаёт копию встроенной схемы Windows (`powercfg /duplicatescheme`).
pub fn import_scheme(template_guid: &str) -> Result<(), String> {
    if !valid_guid(template_guid) {
        return Err("некорректный идентификатор шаблона схемы".into());
    }
    match sys::run_hidden("powercfg.exe", &["/duplicatescheme", template_guid]) {
        Ok((true, _)) => Ok(()),
        Ok((false, _)) => Err(
            "Windows не удалось импортировать схему электропитания (она может быть недоступна в этой редакции Windows)"
                .into(),
        ),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_guid() {
        assert!(valid_guid(BALANCED_GUID));
        assert!(valid_guid(ULTIMATE_PERFORMANCE_GUID));
        assert!(!valid_guid("381b4222-f694-41f0-9685-ff5bb260df2"));
        assert!(!valid_guid("zzzzzzzz-f694-41f0-9685-ff5bb260df2e"));
        assert!(!valid_guid(""));
    }
}
