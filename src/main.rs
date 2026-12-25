#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cleanup;
mod fixes;
mod fixes_catalog;
mod games;
mod power;
mod sys;
mod tweaks;
mod uninstall;
mod update;
mod widgets;

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Layout, Margin, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2,
};
use egui_phosphor::regular;
use sys::{StartupSource, SvcAction, SvcInfo, StartupItem, SystemInfo};
use fixes::{FixSort, FixView};
use uninstall::{AppEntry, UninstallReport};

// ---------- палитра (графит + холодный сине-фиолетовый акцент) ----------
const BG: Color32 = Color32::from_rgb(17, 19, 24); // #111318
const SIDEBAR: Color32 = Color32::from_rgb(19, 21, 28); // #13151C
const TITLEBAR: Color32 = Color32::from_rgb(15, 17, 23); // #0F1117
const CARD: Color32 = Color32::from_rgb(24, 27, 34); // #181B22
const CARD_HOVER: Color32 = Color32::from_rgb(31, 35, 46); // #1F232E
const INPUT_BG: Color32 = Color32::from_rgb(20, 23, 30); // #14171E
const LINE: Color32 = Color32::from_rgb(38, 42, 54); // #262A36
const ACCENT: Color32 = Color32::from_rgb(91, 108, 255); // #5B6CFF
const ACCENT_BLUE: Color32 = Color32::from_rgb(59, 130, 246); // #3B82F6
const ACCENT_LIGHT: Color32 = Color32::from_rgb(147, 160, 255);
const ACCENT_SOFT: Color32 = Color32::from_rgb(31, 37, 74);
const CYAN: Color32 = Color32::from_rgb(56, 189, 248);
const GREEN: Color32 = Color32::from_rgb(52, 211, 153);
const YELLOW: Color32 = Color32::from_rgb(251, 191, 36);
const RED: Color32 = Color32::from_rgb(248, 113, 113);
const TEXT: Color32 = Color32::from_rgb(232, 234, 242);
const MUTED: Color32 = Color32::from_rgb(139, 147, 167);
const WHITE: Color32 = Color32::WHITE;

/// Сколько точек хранит каждый спарклайн (обновление раз в 2 с → 2 минуты).
const HISTORY_LEN: usize = 60;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Home,
    Tweaks,
    Fixes,
    Games,
    Dispatcher,
    Tools,
}

/// Подвкладки раздела «Диспетчер».
#[derive(Clone, Copy, PartialEq, Eq)]
enum DispatcherTab {
    Processes,
    Services,
    Startup,
}

/// Подвкладки раздела «Инструменты».
#[derive(Clone, Copy, PartialEq, Eq)]
enum ToolsTab {
    Cleanup,
    Uninstall,
}

const NAV: [(Page, &str, &str); 6] = [
    (Page::Home, "Главная", regular::HOUSE),
    (Page::Tweaks, "Оптимизация", regular::SLIDERS_HORIZONTAL),
    (Page::Fixes, "Исправления", regular::FIRST_AID_KIT),
    (Page::Dispatcher, "Диспетчер", regular::GAUGE),
    (Page::Tools, "Инструменты", regular::WRENCH),
    (Page::Games, "Игры", regular::GAME_CONTROLLER),
];

fn page_icon(page: Page) -> &'static str {
    NAV.iter()
        .find(|(p, _, _)| *p == page)
        .map(|(_, _, icon)| *icon)
        .unwrap_or(regular::HOUSE)
}

fn page_title(page: Page) -> &'static str {
    NAV.iter()
        .find(|(p, _, _)| *p == page)
        .map(|(_, title, _)| *title)
        .unwrap_or("MyBoost")
}

/// Фиксированный порядок пунктов левого меню вкладки «Исправления».
const FIX_MENU_ORDER: [FixView; 13] = [
    FixView::Possible,
    FixView::Category(fixes::FixCategory::Security),
    FixView::Category(fixes::FixCategory::System),
    FixView::Category(fixes::FixCategory::Applications),
    FixView::Category(fixes::FixCategory::Devices),
    FixView::Category(fixes::FixCategory::Updates),
    FixView::Category(fixes::FixCategory::Virtualization),
    FixView::Category(fixes::FixCategory::Storage),
    FixView::Category(fixes::FixCategory::Display),
    FixView::Category(fixes::FixCategory::Audio),
    FixView::Category(fixes::FixCategory::Gaming),
    FixView::Category(fixes::FixCategory::Networking),
    FixView::Category(fixes::FixCategory::Other),
];
/// Категория «Электропитание» — не твики, а отдельная панель управления схемами.
const POWER_CAT: &str = "Электропитание";

/// Категории вкладки «Оптимизация» в фиксированном порядке.
/// Пункт «Все твики» рисуется отдельно (первым).
const TWEAK_CATS: &[(&str, &str)] = &[
    ("Базовое", regular::WRENCH),
    ("Кастомизация", regular::PAINT_BRUSH),
    ("Приватность", regular::USER),
    ("Безопасность", regular::SHIELD_CHECK),
    ("Задачи", regular::CHECK_SQUARE_OFFSET),
    (POWER_CAT, regular::BATTERY_CHARGING_VERTICAL),
    ("Разное", regular::DOTS_THREE),
];

/// Ширина панели слева в свёрнутом (только иконки) и раскрытом виде.
const SIDEBAR_RAIL_W: f32 = 64.0;
const SIDEBAR_W: f32 = 236.0;

/// Ширина панели категорий и зазор до карточек на вкладке «Оптимизация».
const TWEAK_CAT_W: f32 = 232.0;
const TWEAK_CAT_GAP: f32 = 16.0;
/// Ширина левой панели вкладки «Исправления» (чуть шире из-за длинных названий пунктов).
const FIX_CAT_W: f32 = 252.0;

#[derive(Clone)]
struct TweakRow {
    t: &'static tweaks::Tweak,
    on: Option<bool>,
}

/// Изменение твика, выбранное пользователем, но ещё не применённое.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PendingChange {
    Toggle(bool),
    Choice(u32),
}

/// Статус пункта в окне применения изменений.
#[derive(Clone)]
enum ApplyStatus {
    Waiting,
    Running,
    Done,
    Failed(String),
}

/// Статус создания точки восстановления перед применением.
#[derive(Clone)]
enum RestoreStatus {
    Pending,
    Running,
    Done,
    Failed(String),
}

#[derive(Clone)]
struct ApplyItem {
    tweak: &'static tweaks::Tweak,
    change: PendingChange,
    status: ApplyStatus,
}

/// Задание на применение выбранных твиков (показывается в мини-окне).
struct ApplyJob {
    items: Vec<ApplyItem>,
    /// Статус точки восстановления; `None` — задание запущено без неё (принудительная кнопка).
    restore: Option<RestoreStatus>,
    finished: bool,
    reboot_needed: bool,
    done_count: usize,
    failed_count: usize,
}

/// События фонового применения твиков.
enum ApplyEvent {
    RestoreStarted,
    RestoreDone(Result<(), String>),
    Started(usize),
    Done(usize, Result<(), String>),
    Finished,
}

enum Msg {
    System(SystemInfo),
    Processes(Vec<sys::ProcInfo>),
    Services(Vec<SvcInfo>),
    Startup(Vec<StartupItem>),
    Apps(Vec<AppEntry>),
    UninstallDone(UninstallReport),
    CleanupScan(cleanup::CleanupScan),
    CleanupDone(cleanup::CleanupReport),
    ApplyEvent(ApplyEvent),
    Action(Result<String, String>),
    BoostDone(Result<String, String>),
    Update(update::UpdateEvent),
    PowerSchemes(Result<Vec<power::PowerScheme>, String>),
    PowerAction(Result<String, String>),
    FixesScan(Vec<fixes::FoundFix>),
    FixDone(Result<String, String>),
}

/// Состояние вкладки «Электропитание».
struct PowerUi {
    /// Схемы электропитания из Windows.
    schemes: Vec<power::PowerScheme>,
    /// Ошибка последней загрузки списка.
    load_error: Option<String>,
    /// Идёт чтение списка схем.
    loading: bool,
    /// Выполняется действие (выбрать / удалить / импортировать).
    busy: bool,
    /// Раскрытые описания в блоке «Схемы питания для импорта».
    expanded_templates: HashSet<&'static str>,
}

impl Default for PowerUi {
    fn default() -> Self {
        Self {
            schemes: Vec::new(),
            load_error: None,
            loading: false,
            busy: false,
            expanded_templates: HashSet::new(),
        }
    }
}

/// Действие со схемами электропитания (выполняется в фоновом потоке).
enum PowerActionKind {
    Select(String, String),
    Delete(String, String),
    Import(&'static power::PowerTemplate),
}

/// Состояние раздела «Игры».
struct GamesUi {
    store: games::Store,
    /// Выбранная игра; `None` — экран плиток.
    selected_game: Option<String>,
    /// Выбранный пресет в панели игры.
    selected_preset: Option<String>,
    /// Активная вкладка файла в редакторе (ключ из `editor_files`).
    active_file_key: String,
    /// Текущее содержимое редактора по файлам игры: (ключ, текст).
    editor_files: Vec<(String, String)>,
    /// Запущена ли игра (проверяется по процессам).
    running: bool,
    last_running_check: Instant,
    // Окно «Сохранить как мой пресет».
    save_dialog: bool,
    new_preset_name: String,
    save_error: Option<String>,
    // Окно «Добавить игру».
    add_dialog: bool,
    add_name: String,
    add_path: String,
    add_error: Option<String>,
    // Окно «Указать путь».
    path_dialog: bool,
    path_input: String,
    path_error: Option<String>,
    // Подтверждение удаления пользовательской игры.
    confirm_delete: Option<String>,
}

impl GamesUi {
    fn new() -> Self {
        let last_running_check = Instant::now()
            .checked_sub(Duration::from_secs(5))
            .unwrap_or_else(Instant::now);
        Self {
            store: games::load_store(),
            selected_game: None,
            selected_preset: None,
            active_file_key: String::new(),
            editor_files: Vec::new(),
            running: false,
            last_running_check,
            save_dialog: false,
            new_preset_name: String::new(),
            save_error: None,
            add_dialog: false,
            add_name: String::new(),
            add_path: String::new(),
            add_error: None,
            path_dialog: false,
            path_input: String::new(),
            path_error: None,
            confirm_delete: None,
        }
    }
}

/// Состояние встроенного обновлятора (GitHub Releases).
struct UpdateUi {
    /// Идёт запрос к GitHub.
    checking: bool,
    /// Результат последней успешной проверки.
    result: Option<update::CheckResult>,
    /// Последняя ошибка проверки / загрузки / установки.
    error: Option<String>,
    /// Идёт загрузка файла обновления.
    downloading: bool,
    downloaded: u64,
    total: u64,
    /// Скачанный exe, готовый к установке.
    downloaded_path: Option<PathBuf>,
    /// Пользователь нажал «Скачать и установить» — установить сразу после загрузки.
    auto_install: bool,
    /// Открыто ли окно «Обновления MyBoost».
    dialog_open: bool,
    /// Для какой версии пользователь скрыл плашку на «Главной».
    banner_dismissed: Option<String>,
}

impl Default for UpdateUi {
    fn default() -> Self {
        Self {
            checking: false,
            result: None,
            error: None,
            downloading: false,
            downloaded: 0,
            total: 0,
            downloaded_path: None,
            auto_install: false,
            dialog_open: false,
            banner_dismissed: None,
        }
    }
}

impl UpdateUi {
    fn available(&self) -> Option<&update::UpdateInfo> {
        match &self.result {
            Some(update::CheckResult::Available(info)) => Some(info),
            _ => None,
        }
    }
}

struct App {
    page: Page,
    /// Текстура логотипа MyBoost (шапка окна и раскрытая панель слева).
    logo_tex: egui::TextureHandle,
    /// Раскрыта ли левая панель (открывается при наведении на иконочный рельс).
    sidebar_open: bool,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    sysinfo: Option<SystemInfo>,
    procs: Vec<sys::ProcInfo>,
    services: Vec<SvcInfo>,
    startup: Vec<StartupItem>,
    /// Активная подвкладка «Инструментов».
    tools_tab: ToolsTab,
    /// Приложения для «Выпиливания» (Win32 + UWP).
    apps: Vec<AppEntry>,
    apps_busy: bool,
    app_search: String,
    /// Приложение, ожидающее подтверждения выпиливания.
    confirm_uninstall: Option<AppEntry>,
    /// Название приложения, которое сейчас выпиливается.
    uninstall_busy: Option<String>,
    /// Отчёт о последнем выпиливании.
    uninstall_report: Option<UninstallReport>,
    /// Результаты сканирования мусора для подвкладки «Очистка».
    cleanup_scan: Option<cleanup::CleanupScan>,
    cleanup_busy: bool,
    /// Название задачи очистки, которая выполняется прямо сейчас.
    cleanup_running: Option<String>,
    /// Раскрытые пользователем карточки очистки (id пункта каталога).
    /// По умолчанию пусто — все карточки в «Очистке» свёрнуты.
    cleanup_expanded: HashSet<&'static str>,
    proc_busy: bool,
    svc_busy: bool,
    startup_busy: bool,
    last_live: Instant,
    last_slow: Instant,
    prev_cpu: HashMap<u32, (f64, Instant)>,
    tweak_rows: Vec<TweakRow>,
    /// Выбранные, но ещё не применённые изменения твиков (ключ — название твика).
    pending_tweaks: HashMap<&'static str, PendingChange>,
    /// Текущее задание применения (мини-окно с прогрессом и кнопками перезагрузки).
    apply_job: Option<ApplyJob>,
    /// Выбранная категория на вкладке «Оптимизация»; `None` — «Все твики».
    tweak_cat: Option<&'static str>,
    /// Раскрытые пользователем карточки подробных категорий (ключ — название твика).
    /// По умолчанию пусто — все карточки во всех категориях свёрнуты.
    basic_expanded: HashSet<&'static str>,
    /// Карточки «Базового» с раскрытым «Подробным описанием».
    basic_detail_open: HashSet<&'static str>,
    proc_search: String,
    proc_selected: Option<u32>,
    confirm_kill: Option<(u32, String)>,
    /// Активная подвкладка «Диспетчера» (Процессы / Службы).
    dispatcher_tab: DispatcherTab,
    svc_search: String,
    svc_filter: u8,
    svc_selected: Option<String>,
    svc_action_busy: bool,
    toast: Option<(String, Instant, bool)>,
    /// Выполняется кнопка «УСКОРИТЬ СИСТЕМУ» (очистка ОЗУ и кэшей).
    boost_busy: bool,
    /// История загрузки ЦП, % (60 точек).
    cpu_history: VecDeque<f64>,
    /// История использования ОЗУ, % (60 точек).
    ram_history: VecDeque<f64>,
    /// Встроенный обновлятор.
    update: UpdateUi,
    /// Вкладка «Электропитание» в разделе «Оптимизация».
    power: PowerUi,
    /// Раздел «Игры» (плитки игр, пресеты и редактор cfg).
    games: GamesUi,
    /// Найденные проблемы на вкладке «Исправления».
    found_fixes: Vec<fixes::FoundFix>,
    fix_scan_busy: bool,
    /// id исправления, которое применяется прямо сейчас.
    fix_busy: Option<&'static str>,
    /// Выбранный пункт меню «Исправлений»: Возможные проблемы / категория.
    fix_view: FixView,
    fixes_sort: FixSort,
    /// Раскрытые карточки исправлений (по id).
    fix_expanded: HashSet<&'static str>,
}

fn app_icon() -> std::sync::Arc<egui::viewport::IconData> {
    std::sync::Arc::new(egui::viewport::IconData {
        rgba: include_bytes!("../assets/icon_64.rgba").to_vec(),
        width: 64,
        height: 64,
    })
}

/// Режимы для пунктов контекстного меню рабочего стола (запуск без GUI).
/// Возвращает `Some(код выхода)`, если приложение вызвано с `--ctx-*`.
fn run_cli_mode() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let first = args.first()?.as_str();
    if !first.starts_with("--ctx-") {
        return None;
    }
    let no_ui = args.iter().any(|a| a == "--no-ui");
    let report = |text: String, ok: bool| -> i32 {
        if !no_ui {
            sys::message_box(&text, !ok);
        }
        if ok {
            0
        } else {
            1
        }
    };
    match first {
        "--ctx-ram" => {
            sys::require_admin();
            match sys::purge_standby_list() {
                Ok(()) => Some(report("Кэш оперативной памяти очищен.".into(), true)),
                Err(e) => Some(report(format!("Не удалось очистить кэш ОЗУ: {}", e), false)),
            }
        }
        "--ctx-temp" => {
            // По умолчанию чистим TEMP пользователя; --dir удобно для проверки.
            let dir = match args.iter().position(|a| a == "--dir") {
                Some(pos) => args
                    .get(pos + 1)
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(sys::temp_dir),
                None => sys::temp_dir(),
            };
            let (freed, errs) = sys::clean_dir(&dir);
            let mb = freed as f64 / 1_048_576.0;
            let tail = if errs > 0 {
                format!("\nПропущено занятых файлов: {}", errs)
            } else {
                String::new()
            };
            Some(report(
                format!(
                    "Очистка временных файлов завершена.\nОсвобождено: {:.1} МБ{}",
                    mb, tail
                ),
                true,
            ))
        }
        "--ctx-boot" => {
            sys::require_admin();
            let Some(id) = args.get(1) else {
                return Some(report(
                    "Не указан идентификатор загрузочной записи.".into(),
                    false,
                ));
            };
            if !id.starts_with('{')
                || !id.ends_with('}')
                || !id
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() || c == '-' || c == '{' || c == '}')
            {
                return Some(report(
                    "Некорректный идентификатор загрузочной записи.".into(),
                    false,
                ));
            }
            match sys::run_hidden("bcdedit.exe", &["/bootsequence", id]) {
                Ok((true, _)) => Some(report(
                    "Запись выбрана для следующей загрузки Windows.".into(),
                    true,
                )),
                Ok((false, msg)) => {
                    Some(report(format!("Не удалось изменить загрузку: {}", msg), false))
                }
                Err(e) => Some(report(e, false)),
            }
        }
        other => Some(report(format!("Неизвестная команда: {}", other), false)),
    }
}

fn main() -> eframe::Result {
    // Помощник обновления: ждёт выхода основного процесса, подменяет exe и
    // перезапускает MyBoost. Работает без GUI и без повторного запроса UAC.
    if let Some(code) = update::run_apply_update_mode() {
        std::process::exit(code);
    }
    if let Some(code) = run_cli_mode() {
        std::process::exit(code);
    }
    sys::require_admin();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1210.0, 800.0])
            .with_min_inner_size([1000.0, 680.0])
            .with_decorations(false)
            .with_resizable(true)
            .with_title("MyBoost")
            .with_icon(app_icon()),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "MyBoost",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

// ============================================================
//  Оформление
// ============================================================

fn font_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Основной текст — Segoe UI (кириллица), моноширинный — Consolas.
    if let Ok(bytes) = std::fs::read("C:/Windows/Fonts/segoeui.ttf") {
        fonts
            .font_data
            .insert("segoe".to_owned(), FontData::from_owned(bytes).into());
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe".to_owned());
    }
    if let Ok(bytes) = std::fs::read("C:/Windows/Fonts/segoeuib.ttf") {
        fonts
            .font_data
            .insert("segoe_bold".to_owned(), FontData::from_owned(bytes).into());
    }
    if let Ok(bytes) = std::fs::read("C:/Windows/Fonts/consola.ttf") {
        fonts
            .font_data
            .insert("consolas".to_owned(), FontData::from_owned(bytes).into());
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "consolas".to_owned());
    }

    // Иконочный шрифт Phosphor Regular (контурные иконки).
    // `add_to_fonts` встраивает TTF в бинарник, добавляет его fallback'ом
    // в Proportional (иконки можно смешивать с текстом) и регистрирует
    // семейство FontFamily::Name("phosphor") для чисто иконочных надписей.
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);

    // Жирное начертание: Segoe UI Bold + вся цепочка fallback'ов (включая Phosphor).
    let has_bold = fonts.font_data.contains_key("segoe_bold");
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let bold = fonts
        .families
        .entry(FontFamily::Name("bold".into()))
        .or_default();
    bold.clear();
    if has_bold {
        bold.push("segoe_bold".to_owned());
    }
    for name in fallback {
        if !bold.contains(&name) {
            bold.push(name);
        }
    }

    ctx.set_fonts(fonts);
}

fn setup_style(ctx: &egui::Context) {
    // Всегда тёмная graphite-тема, независимо от темы Windows.
    ctx.set_theme(egui::ThemePreference::Dark);

    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.animation_time = 0.2;
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = BG;
    style.visuals.window_fill = CARD;
    style.visuals.window_stroke = Stroke::new(1.0, LINE);
    style.visuals.window_corner_radius = CornerRadius::same(12);
    style.visuals.menu_corner_radius = CornerRadius::same(10);
    style.visuals.extreme_bg_color = INPUT_BG;
    style.visuals.faint_bg_color = Color32::from_rgb(21, 24, 32);
    style.visuals.override_text_color = Some(TEXT);
    style.visuals.hyperlink_color = ACCENT_LIGHT;
    style.visuals.selection.bg_fill = ACCENT_SOFT;
    style.visuals.selection.stroke = Stroke::new(1.0, ACCENT);

    let w = &mut style.visuals.widgets;
    w.noninteractive.bg_fill = CARD;
    w.noninteractive.weak_bg_fill = CARD;
    w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    w.noninteractive.corner_radius = CornerRadius::same(8);

    w.inactive.bg_fill = Color32::from_rgb(30, 35, 48);
    w.inactive.weak_bg_fill = Color32::from_rgb(30, 35, 48);
    w.inactive.bg_stroke = Stroke::new(1.0, LINE);
    w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    w.inactive.corner_radius = CornerRadius::same(8);

    w.hovered.bg_fill = Color32::from_rgb(40, 46, 66);
    w.hovered.weak_bg_fill = Color32::from_rgb(40, 46, 66);
    w.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(78, 90, 150));
    w.hovered.fg_stroke = Stroke::new(1.0, WHITE);
    w.hovered.corner_radius = CornerRadius::same(8);

    w.active.bg_fill = ACCENT;
    w.active.weak_bg_fill = ACCENT;
    w.active.bg_stroke = Stroke::new(1.0, ACCENT_LIGHT);
    w.active.fg_stroke = Stroke::new(1.0, WHITE);
    w.active.corner_radius = CornerRadius::same(8);

    w.open.bg_fill = Color32::from_rgb(26, 31, 44);
    w.open.weak_bg_fill = Color32::from_rgb(26, 31, 44);
    w.open.bg_stroke = Stroke::new(1.0, LINE);
    w.open.fg_stroke = Stroke::new(1.0, TEXT);
    w.open.corner_radius = CornerRadius::same(8);

    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(14.0, 7.0);
    style.spacing.interact_size.y = 34.0;
    // Полоса прокрутки: шире и заметнее стандартной тонкой — светло-серый ползунок
    // на тёмном фоне, при наведении на полосу расширяется и становится ярче.
    // Место под полосу резервируется сразу по максимальной ширине (bar_width),
    // поэтому даже в раскрытом состоянии она не перекрывает карточки и кнопки.
    let mut scroll = egui::style::ScrollStyle::thin();
    scroll.bar_width = 14.0;
    scroll.floating_width = 9.0;
    scroll.floating_allocated_width = 14.0;
    scroll.foreground_color = true;
    scroll.dormant_handle_opacity = 0.55;
    scroll.active_handle_opacity = 0.8;
    scroll.interact_handle_opacity = 1.0;
    style.spacing.scroll = scroll;

    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
}

// ============================================================
//  Мелкие помощники
// ============================================================

fn fmt_uptime(secs: u64) -> String {
    let d = secs / 86400;
    let h = (secs % 86400) / 3600;
    let m = (secs % 3600) / 60;
    if d > 0 {
        format!("{} д {} ч", d, h)
    } else if h > 0 {
        format!("{} ч {} мин", h, m)
    } else {
        format!("{} мин", m)
    }
}

fn short_cpu(s: &str) -> String {
    let cleaned = s.replace("(R)", "").replace("(TM)", "").replace("CPU", "");
    let before_at = cleaned.split('@').next().unwrap_or(&cleaned);
    before_at.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn short_os(s: &str) -> String {
    s.replace(" (сборка", " ·").trim_end_matches(')').to_string()
}

fn truncate_chars(s: &str, max: usize) -> String {
    let count = s.chars().count();
    if count <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn fmt_mb(mb: f64) -> String {
    if mb >= 1024.0 {
        format!("{:.2} ГБ", mb / 1024.0)
    } else {
        format!("{:.0}", mb)
    }
}

/// Размер с единицами измерения: «18 МБ» или «1.25 ГБ».
fn fmt_size_mb(mb: f64) -> String {
    if mb >= 1024.0 {
        format!("{:.2} ГБ", mb / 1024.0)
    } else {
        format!("{} МБ", fmt_mb(mb))
    }
}

/// Кольцевой буфер истории для спарклайна ровно на `HISTORY_LEN` точек.
fn push_history(history: &mut VecDeque<f64>, value: f64) {
    if history.is_empty() {
        history.extend(std::iter::repeat_n(value, HISTORY_LEN));
    }
    if history.len() >= HISTORY_LEN {
        history.pop_front();
    }
    history.push_back(value);
}

fn score_color(score: u32) -> Color32 {
    if score >= 85 {
        GREEN
    } else if score >= 60 {
        ACCENT
    } else if score >= 35 {
        YELLOW
    } else {
        RED
    }
}

fn score_level(score: u32) -> &'static str {
    if score >= 85 {
        "Отлично"
    } else if score >= 60 {
        "Хорошо"
    } else if score >= 35 {
        "Средне"
    } else {
        "Низкий"
    }
}

fn score_detail(score: u32) -> &'static str {
    if score >= 85 {
        "Система настроена отлично"
    } else if score >= 60 {
        "Хороший уровень настройки"
    } else if score >= 35 {
        "Есть что улучшить"
    } else {
        "Требуется оптимизация"
    }
}

fn score_gradient(score: u32) -> (Color32, Color32) {
    if score >= 60 {
        (score_color(score), ACCENT_BLUE)
    } else {
        let c = score_color(score);
        (c, c)
    }
}

fn card_frame() -> Frame {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
}

fn card_frame_pad(pad: f32) -> Frame {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(pad.round() as i8))
}

fn card_slim() -> Frame {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(14, 10))
}

/// Карточка с вертикальной раскладкой внутри (Frame сам по себе наследует раскладку родителя).
fn card(ui: &mut Ui, frame: Frame, add: impl FnOnce(&mut Ui)) {
    frame.show(ui, |ui| {
        ui.with_layout(Layout::top_down(Align::LEFT), |ui| add(ui));
    });
}

fn progress_bar(ui: &mut Ui, width: f32, height: f32, frac: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let p = ui.painter();
    let radius = CornerRadius::same((height / 2.0).round().max(1.0) as u8);
    p.rect_filled(rect, radius, Color32::from_rgb(35, 40, 56));
    let f = frac.clamp(0.0, 1.0);
    if f > 0.0 {
        let mut r = rect;
        r.set_width((rect.width() * f).max(height));
        p.rect_filled(r, radius, color);
    }
}

/// Полупрозрачный оттенок непрозрачного цвета палитры.
fn tint(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

/// Маленькая скруглённая плашка-бейдж (например, «5 из 7» или «71%»).
fn badge(ui: &mut Ui, text: &str, color: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font_bold(10.5), color);
    let size = Vec2::new(galley.size().x + 14.0, 18.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(9), tint(color, 24));
    ui.painter().galley(
        Pos2::new(rect.left() + 7.0, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
}

/// Заголовок секции с контурной иконкой.
fn section_title(ui: &mut Ui, icon: &str, text: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(
            RichText::new(icon)
                .font(widgets::icon_font(13.0))
                .color(ACCENT_LIGHT),
        );
        ui.label(RichText::new(text).size(11.0).color(MUTED));
    });
}

/// Отрисовка таблицы со своим заголовком и прокруткой. Возвращает индекс кликнутой строки.
fn draw_table(
    ui: &mut Ui,
    cols: &[(&str, f32, bool)],
    rows: &[Vec<(String, Option<Color32>)>],
    selected: Option<usize>,
) -> Option<usize> {
    let avail = ui.available_width();
    let mut clicked: Option<usize> = None;
    let (hrect, _) = ui.allocate_exact_size(Vec2::new(avail, 26.0), Sense::hover());
    {
        let p = ui.painter();
        let mut x = hrect.left() + 10.0;
        for (i, (title, w, right)) in cols.iter().enumerate() {
            let cw = if i == cols.len() - 1 {
                (hrect.right() - x - 4.0).max(20.0)
            } else {
                *w
            };
            if *right {
                p.text(
                    Pos2::new(x + cw - 6.0, hrect.center().y),
                    Align2::RIGHT_CENTER,
                    *title,
                    FontId::proportional(12.0),
                    MUTED,
                );
            } else {
                p.text(
                    Pos2::new(x + 2.0, hrect.center().y),
                    Align2::LEFT_CENTER,
                    *title,
                    FontId::proportional(12.0),
                    MUTED,
                );
            }
            x += cw;
        }
        p.hline(hrect.x_range(), hrect.bottom() - 1.0, Stroke::new(1.0, LINE));
    }
    let row_h = 28.0;
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, row_h, rows.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for idx in range {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail, row_h), Sense::click());
                let p = ui.painter();
                if selected == Some(idx) {
                    p.rect_filled(rect, CornerRadius::same(6), ACCENT_SOFT);
                } else if resp.hovered() {
                    p.rect_filled(rect, CornerRadius::same(6), CARD_HOVER);
                }
                let mut x = rect.left() + 10.0;
                for (i, (_, w, right)) in cols.iter().enumerate() {
                    let cw = if i == cols.len() - 1 {
                        (rect.right() - x - 4.0).max(20.0)
                    } else {
                        *w
                    };
                    if let Some((text, col)) = rows[idx].get(i) {
                        let color = col.unwrap_or(TEXT);
                        if *right {
                            p.text(
                                Pos2::new(x + cw - 6.0, rect.center().y),
                                Align2::RIGHT_CENTER,
                                text,
                                FontId::proportional(13.5),
                                color,
                            );
                        } else {
                            let galley = p.layout_no_wrap(text.clone(), FontId::proportional(13.5), color);
                            let max_w = (cw - 8.0).max(10.0);
                            let pos = Pos2::new(x + 2.0, rect.center().y - galley.size().y / 2.0);
                            if galley.size().x > max_w {
                                let clip = Rect::from_min_size(
                                    Pos2::new(x + 2.0, rect.top()),
                                    Vec2::new(max_w, row_h),
                                );
                                p.with_clip_rect(clip).galley(pos, galley, color);
                            } else {
                                p.galley(pos, galley, color);
                            }
                        }
                    }
                    x += cw;
                }
                if resp.clicked() {
                    clicked = Some(idx);
                }
            }
        });
    clicked
}

struct StatCard<'a> {
    title: &'a str,
    icon: &'a str,
    value: &'a str,
    sub: &'a str,
    accent: Color32,
    badge: Option<(&'a str, Color32)>,
    frac: Option<(f32, Color32)>,
    /// История значений для спарклайна и верх шкалы (например, 100.0 для процентов).
    spark: Option<(&'a VecDeque<f64>, f64)>,
}

fn stat_card(ui: &mut Ui, w: f32, h: f32, cfg: StatCard<'_>) {
    card(ui, card_frame(), |ui| {
        let inner_w = (w - 32.0).max(10.0);
        ui.set_width(inner_w);
        ui.set_height((h - 32.0).max(10.0));
        // На узком окне (4 карточки в ряд) чуть уменьшаем кегль значения,
        // чтобы название процессора/версия Windows не обрезались многоточием.
        let value_size = if inner_w < 142.0 {
            12.5
        } else if inner_w < 158.0 {
            14.0
        } else {
            16.0
        };
        ui.spacing_mut().item_spacing.y = 0.0;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
            ui.painter()
                .rect_filled(icon_rect, CornerRadius::same(6), tint(cfg.accent, 28));
            ui.painter().text(
                icon_rect.center(),
                Align2::CENTER_CENTER,
                cfg.icon,
                widgets::icon_font(13.0),
                cfg.accent,
            );
            ui.label(RichText::new(cfg.title).size(10.5).color(MUTED));
            if let Some((text, color)) = cfg.badge {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    badge(ui, text, color);
                });
            }
        });
        ui.add_space(5.0);
        ui.add(
            egui::Label::new(RichText::new(cfg.value).font(font_bold(value_size)).color(TEXT))
                .truncate(),
        );
        if let Some((frac, col)) = cfg.frac {
            ui.add_space(7.0);
            progress_bar(ui, ui.available_width(), 6.0, frac, col);
        }
        if let Some((history, max)) = cfg.spark {
            ui.add_space(5.0);
            widgets::sparkline(ui, history, 34.0, cfg.accent, max);
        }
        // Подпись прижата к низу карточки, чтобы все четыре карточки выглядели ровно.
        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            ui.add(
                egui::Label::new(RichText::new(cfg.sub).size(11.5).color(MUTED)).truncate(),
            );
        });
    });
}

fn info_row(ui: &mut Ui, label: &str, value: &str) {
    // ui.horizontal создаёт строку высотой spacing.interact_size.y, поэтому уменьшаем его заранее
    let old = ui.spacing().interact_size.y;
    ui.spacing_mut().interact_size.y = 18.0;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.0).color(MUTED));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(truncate_chars(value, 48)).size(13.0).color(TEXT));
        });
    });
    ui.spacing_mut().interact_size.y = old;
}

// ---------- карточки вкладки «Оптимизация» ----------

/// Заголовки групп внутри категории «Базовое» (как в BoosterX):
/// (заголовок, твик, перед которым он выводится).
const BASIC_GROUPS: &[(&str, &str)] = &[
    ("Службы и фоновые процессы", "Работа UWP приложений в фоне"),
    ("Игры и графика", "Игровой режим"),
    ("Планировщик и память", "Win32PrioritySeparation"),
    ("Диск и файловая система", "Обновление последнего доступа NTFS"),
    ("Обслуживание и диагностика", "Диагностические события"),
];

/// Заголовки групп внутри категории «Кастомизация» (как в BoosterX).
const CUSTOM_GROUPS: &[(&str, &str)] = &[("Контекстное меню", "Dual Boot в контекстном меню")];

/// Заголовки групп внутри категории «Приватность» (как в BoosterX).
const PRIVACY_GROUPS: &[(&str, &str)] = &[
    ("Диагностика и отчеты Windows", "Службы телеметрии"),
    ("Dev-инструменты и CLI", "Телеметрия Dot Net"),
    ("Планировщик и фоновые задания", "Телеметрия веб-камеры"),
    ("Системная приватность", "Поставщик местоположения Windows"),
    ("Разрешения приложений", "Доступ приложений к местоположению"),
];

/// Заголовки групп внутри категории «Безопасность» (как в BoosterX).
const SECURITY_GROUPS: &[(&str, &str)] = &[
    ("Базовая защита Windows", "AMSI"),
    ("Усиление защиты (VBS/UAC)", "Автошифрование"),
    ("Микрокод и CPU-митигации", "Spectre v2"),
    ("Сеть, фильтры и DRM", "HDCP"),
    ("Защитник Windows", "Отключение дефендера Windows"),
];

/// Заголовки групп внутри категории «Разное».
const MISC_GROUPS: &[(&str, &str)] = &[
    ("Сеть и мультимедиа", "NetworkThrottlingIndex"),
    ("Процессор и память", "TSX"),
    ("Питание и устройства ввода", "Power Throttling"),
    ("Безопасность загрузки", "Windows Platform Binary Table"),
];

/// Заголовки групп внутри категории «Задачи».
const TASK_GROUPS: &[(&str, &str)] = &[
    ("Системные задачи", "Задачи Windows Insider (Flighting)"),
    ("Диагностика и анализ", "Авто-определение прокси"),
    ("Сеть и корпоративные функции", "Удалённое управление"),
    ("Обслуживание системы", "Задачи, связанные с HDD"),
];

/// Заголовок группы карточек внутри категории «Базовое».
fn group_heading(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (bar, _) = ui.allocate_exact_size(Vec2::new(3.0, 14.0), Sense::hover());
        ui.painter().rect_filled(bar, CornerRadius::same(2), ACCENT);
        ui.label(RichText::new(text).font(font_bold(14.5)).color(TEXT));
    });
}

/// Маленькая контурная иконка-ссылка (например, цепочка возле заголовка).
fn icon_link(ui: &mut Ui, glyph: &str, tooltip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let col = if resp.hovered() { ACCENT_LIGHT } else { ACCENT_BLUE };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        widgets::icon_font(15.0),
        col,
    );
    resp.on_hover_text(tooltip)
}

/// Маленькая кнопка-чип «ПОДРОБНОЕ ОПИСАНИЕ» с кареткой.
fn chip_button(ui: &mut Ui, label: &str, trailing: &str) -> egui::Response {
    let text_col = Color32::from_rgb(226, 232, 240);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_bold(10.5), text_col);
    let w = 11.0 + galley.size().x + 5.0 + 12.0 + 10.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 25.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter();
    let fill = if resp.hovered() {
        Color32::from_rgb(43, 50, 70)
    } else {
        Color32::from_rgb(31, 36, 50)
    };
    p.rect_filled(rect, CornerRadius::same(7), fill);
    p.rect_stroke(rect, CornerRadius::same(7), Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
    p.galley(
        Pos2::new(rect.left() + 11.0, rect.center().y - galley.size().y / 2.0),
        galley,
        text_col,
    );
    p.text(
        Pos2::new(rect.right() - 16.0, rect.center().y),
        Align2::CENTER_CENTER,
        trailing,
        widgets::icon_font(11.0),
        MUTED,
    );
    resp
}

/// Тёмная пилюля принудительного включения/отключения твика.
fn force_pill(ui: &mut Ui, label: &str) -> egui::Response {
    let text_col = Color32::from_rgb(226, 232, 240);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(12.5), text_col);
    let w = 24.0 + galley.size().x;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 27.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter();
    let (fill, border) = if resp.hovered() {
        (Color32::from_rgb(43, 50, 72), Color32::from_rgb(84, 98, 150))
    } else {
        (Color32::from_rgb(30, 35, 50), LINE)
    };
    p.rect_filled(rect, CornerRadius::same(8), fill);
    p.rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0, border), egui::StrokeKind::Inside);
    p.galley(
        Pos2::new(rect.left() + 12.0, rect.center().y - galley.size().y / 2.0),
        galley,
        text_col,
    );
    resp
}

/// Подпись выбранного значения в выпадающем списке твика.
fn choice_selected_text(
    options: &[tweaks::ChoiceOption],
    display: tweaks::ChoiceDisplay,
    current: u32,
) -> String {
    match display {
        tweaks::ChoiceDisplay::Milliseconds => format!("{} миллисек.", current),
        tweaks::ChoiceDisplay::Label => options
            .iter()
            .find(|o| o.value == current)
            .map(|o| o.label.to_string())
            .unwrap_or_else(|| format!("Hex {:02X}", current)),
    }
}

/// Подпись варианта в раскрытом выпадающем списке твика.
fn choice_option_text(opt: &tweaks::ChoiceOption, display: tweaks::ChoiceDisplay) -> String {
    match display {
        tweaks::ChoiceDisplay::Milliseconds => format!("{} — {} мс", opt.label, opt.value),
        tweaks::ChoiceDisplay::Label => opt.label.to_string(),
    }
}

/// Подпись выбранного значения для тоста после изменения выпадающего списка.
fn choice_toast_value(
    options: &[tweaks::ChoiceOption],
    display: tweaks::ChoiceDisplay,
    value: u32,
) -> String {
    match display {
        tweaks::ChoiceDisplay::Milliseconds => format!("{} мс", value),
        tweaks::ChoiceDisplay::Label => options
            .iter()
            .find(|o| o.value == value)
            .map(|o| o.label.to_string())
            .unwrap_or_else(|| format!("Hex {:02X}", value)),
    }
}

/// Действие, выбранное пользователем в rich-карточке «Базового» / «Кастомизации».
#[derive(Clone, Copy, PartialEq, Eq)]
enum CardAction {
    /// Выбрать новое состояние тумблера (попадёт в очередь «Будет применено»).
    Select(bool),
    /// Применить/откатить немедленно (кнопки «принудительно»).
    Force(bool),
    /// Выбрать значение из выпадающего списка (попадёт в очередь).
    SelectChoice(u32),
    /// Свернуть/развернуть карточку.
    ToggleCollapse,
    /// Показать/скрыть «Подробное описание».
    ToggleDetail,
    /// Скопировать описание твика в буфер обмена.
    CopyInfo,
}

/// Включённое ли состояние выбирает пользователь для отложенного изменения.
fn pending_turns_on(t: &'static tweaks::Tweak, change: PendingChange) -> bool {
    match change {
        PendingChange::Toggle(b) => b,
        PendingChange::Choice(v) => match t.kind {
            tweaks::TweakKind::Choice { default, .. } => v != default,
            tweaks::TweakKind::Toggle => true,
        },
    }
}

/// Подпись рядом с твиком, ожидающим применения.
fn pending_label(t: &'static tweaks::Tweak, change: PendingChange) -> &'static str {
    if pending_turns_on(t, change) {
        "Будет применено"
    } else {
        "Будет отключено"
    }
}

/// Описание действия для списка в окне применения.
fn apply_action_text(t: &'static tweaks::Tweak, change: PendingChange) -> String {
    match change {
        PendingChange::Toggle(true) => "Включить".to_string(),
        PendingChange::Toggle(false) => "Отключить".to_string(),
        PendingChange::Choice(v) => match t.kind {
            tweaks::TweakKind::Choice {
                options, display, ..
            } => format!("Выбрать: {}", choice_toast_value(options, display, v)),
            tweaks::TweakKind::Toggle => format!("Значение: {}", v),
        },
    }
}

/// Применяет одно изменение твика.
fn apply_change(t: &'static tweaks::Tweak, change: PendingChange) -> Result<(), String> {
    match change {
        PendingChange::Toggle(on) => tweaks::apply_tweak(t, on),
        PendingChange::Choice(v) => match t.kind {
            tweaks::TweakKind::Choice { apply, .. } => apply(v),
            tweaks::TweakKind::Toggle => Err("твик не поддерживает выбор значения".into()),
        },
    }
}

/// Нужна ли перезагрузка после применения этого изменения.
/// Флаг `needs_reboot` означает, что перезагрузка нужна для вступления изменения
/// в силу в любую сторону (например, возврат служб и драйверов Defender).
fn change_needs_reboot(t: &'static tweaks::Tweak, _change: PendingChange) -> bool {
    t.needs_reboot
}

/// Развёрнутая карточка твика подробных категорий («Базовое», «Кастомизация»):
/// шапка с иконкой, названием, кареткой и предупреждением; статус и тумблер
/// (или выпадающий список); описание; чип «Подробное описание» со ссылкой;
/// кнопки «Включить принудительно» / «Отключить принудительно».
fn basic_tweak_card(
    ui: &mut Ui,
    t: &'static tweaks::Tweak,
    on: Option<bool>,
    pending: Option<PendingChange>,
    collapsed: bool,
    detail_open: bool,
) -> Option<CardAction> {
    let mut action = None;
    card(ui, card_frame(), |ui| {
        ui.set_width(ui.available_width());

        // ----- Шапка: слева иконка, название с кареткой и предупреждением,
        // справа статус и тумблер. -----
        ui.horizontal(|ui| {
            let right_w = match t.kind {
                tweaks::TweakKind::Choice { .. } if pending.is_some() => 336.0,
                tweaks::TweakKind::Choice { .. } => 222.0,
                tweaks::TweakKind::Toggle => 176.0,
            };
            let col_w = (ui.available_width() - right_w).max(140.0);
            ui.vertical(|ui| {
                ui.set_width(col_w);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (irect, _) = ui.allocate_exact_size(Vec2::new(20.0, 22.0), Sense::hover());
                    ui.painter().text(
                        irect.center(),
                        Align2::CENTER_CENTER,
                        t.icon,
                        widgets::icon_font(18.0),
                        ACCENT_LIGHT,
                    );

                    // Заголовок, каретка и (при необходимости) предупреждение —
                    // одним LayoutJob, чтобы каретка шла сразу за текстом
                    // и переносилась вместе с длинным названием.
                    let mut job = egui::text::LayoutJob::default();
                    let text_fmt = |color: Color32, bold: bool| egui::TextFormat {
                        font_id: if bold {
                            font_bold(15.5)
                        } else {
                            FontId::proportional(15.5)
                        },
                        color,
                        ..Default::default()
                    };
                    job.append(t.title, 0.0, text_fmt(TEXT, true));
                    job.append("  ", 0.0, text_fmt(TEXT, false));
                    let caret = if collapsed {
                        regular::CARET_DOWN
                    } else {
                        regular::CARET_UP
                    };
                    job.append(
                        caret,
                        0.0,
                        egui::TextFormat {
                            font_id: widgets::icon_font(13.0),
                            color: ACCENT_LIGHT,
                            ..Default::default()
                        },
                    );
                    if t.warn {
                        job.append("  ", 0.0, text_fmt(TEXT, false));
                        job.append(
                            regular::WARNING,
                            0.0,
                            egui::TextFormat {
                                font_id: widgets::icon_font(15.0),
                                color: YELLOW,
                                ..Default::default()
                            },
                        );
                    }
                    let title_resp =
                        ui.add(egui::Label::new(job).wrap().sense(Sense::click()));
                    if title_resp.clicked() {
                        action = Some(CardAction::ToggleCollapse);
                    }
                    if title_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let tip = if collapsed {
                        "Развернуть карточку"
                    } else {
                        "Свернуть карточку"
                    };
                    title_resp.on_hover_text(tip);
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| match t.kind {
                tweaks::TweakKind::Toggle => {
                    let actual = on == Some(true);
                    // Тумблер показывает выбранное пользователем состояние,
                    // даже если изменение ещё не применено.
                    let active = match pending {
                        Some(PendingChange::Toggle(b)) => b,
                        _ => actual,
                    };
                    let resp = widgets::toggle_switch_checked(ui, active);
                    // `clicked()` — мышь, `changed()` — Space/Enter на сфокусированном тумблере.
                    if resp.clicked() || resp.changed() {
                        action = Some(CardAction::Select(!active));
                    }
                    let (txt, col) = match pending {
                        Some(p) => (pending_label(t, p), YELLOW),
                        None if active => (t.status_text(on), ACCENT_BLUE),
                        None => (t.status_text(on), RED),
                    };
                    ui.label(RichText::new(txt).font(font_bold(12.5)).color(col));
                }
                tweaks::TweakKind::Choice {
                    options,
                    read,
                    display,
                    ..
                } => {
                    let actual = read();
                    let current = match pending {
                        Some(PendingChange::Choice(v)) => v,
                        _ => actual,
                    };
                    let width = match display {
                        tweaks::ChoiceDisplay::Milliseconds => 126.0,
                        tweaks::ChoiceDisplay::Label => 196.0,
                    };
                    egui::ComboBox::from_id_salt(("tweak_choice", t.title))
                        .selected_text(choice_selected_text(options, display, current))
                        .width(width)
                        .show_ui(ui, |ui| {
                            for opt in options {
                                let text = choice_option_text(opt, display);
                                if ui.selectable_label(current == opt.value, text).clicked()
                                    && opt.value != current
                                {
                                    action = Some(CardAction::SelectChoice(opt.value));
                                }
                            }
                        });
                    if let Some(p) = pending {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(pending_label(t, p))
                                .font(font_bold(12.5))
                                .color(YELLOW),
                        );
                    }
                }
            });
        });

        if collapsed {
            return;
        }

        ui.add_space(7.0);
        ui.add(
            egui::Label::new(
                RichText::new(t.desc)
                    .size(13.5)
                    .color(Color32::from_rgb(203, 209, 222)),
            )
            .wrap(),
        );

        if !t.detail.is_empty() {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let caret = if detail_open {
                    regular::CARET_UP
                } else {
                    regular::CARET_DOWN
                };
                if chip_button(ui, "ПОДРОБНОЕ ОПИСАНИЕ", caret).clicked() {
                    action = Some(CardAction::ToggleDetail);
                }
                if icon_link(ui, regular::LINK, "Скопировать описание в буфер обмена").clicked()
                {
                    action = Some(CardAction::CopyInfo);
                }
            });
            if detail_open {
                ui.add_space(8.0);
                Frame::new()
                    .fill(Color32::from_rgb(19, 22, 30))
                    .stroke(Stroke::new(1.0, LINE))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(t.detail)
                                        .size(12.5)
                                        .color(Color32::from_rgb(182, 190, 208)),
                                )
                                .wrap(),
                            );
                        });
                    });
            }
        }

        // У твиков с выпадающим списком нет кнопок принудительного переключения.
        if matches!(t.kind, tweaks::TweakKind::Toggle) {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if force_pill(ui, "Включить принудительно").clicked() {
                    action = Some(CardAction::Force(true));
                }
                if force_pill(ui, "Отключить принудительно").clicked() {
                    action = Some(CardAction::Force(false));
                }
                if !t.note.is_empty() {
                    ui.label(
                        RichText::new(format!("• {}", t.note))
                            .size(11.5)
                            .color(YELLOW),
                    );
                }
            });
        } else if !t.note.is_empty() {
            ui.add_space(8.0);
            ui.label(
                RichText::new(format!("• {}", t.note))
                    .size(11.5)
                    .color(YELLOW),
            );
        }
    });
    action
}

/// Компактная карточка твика для остальных категорий и списка «Все твики».
/// `show_cat` — показать категорию-подпись над названием (в режиме «Все твики»).
/// Возвращает `Some(новое_состояние)` при переключении тумблера.
fn compact_tweak_card(
    ui: &mut Ui,
    t: &'static tweaks::Tweak,
    on: Option<bool>,
    pending: Option<PendingChange>,
    show_cat: bool,
) -> Option<bool> {
    let mut toggled = None;
    card(ui, card_frame(), |ui| {
        ui.horizontal(|ui| {
            let sw_space = 118.0;
            let col_w = (ui.available_width() - sw_space).max(180.0);
            // `ui.vertical` сам растягивается по высоте контента,
            // поэтому длинные описания переносятся без обрезки.
            ui.vertical(|ui| {
                ui.set_width(col_w);
                ui.spacing_mut().item_spacing.y = 2.0;
                if show_cat {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        ui.label(
                            RichText::new(t.icon)
                                .font(widgets::icon_font(12.0))
                                .color(ACCENT_LIGHT),
                        );
                        ui.label(
                            RichText::new(t.primary_cat())
                                .size(11.0)
                                .color(ACCENT_LIGHT),
                        );
                    });
                }
                ui.add(
                    egui::Label::new(RichText::new(t.title).font(font_bold(15.5)).color(TEXT))
                        .wrap(),
                );
                ui.add(egui::Label::new(RichText::new(t.desc).size(12.5).color(MUTED)).wrap());
                if !t.note.is_empty() {
                    ui.label(RichText::new(format!("• {}", t.note)).size(11.5).color(YELLOW));
                }
            });
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                let actual = on == Some(true);
                let active = match pending {
                    Some(PendingChange::Toggle(b)) => b,
                    Some(PendingChange::Choice(v)) => match t.kind {
                        tweaks::TweakKind::Choice { default, .. } => v != default,
                        tweaks::TweakKind::Toggle => actual,
                    },
                    None => actual,
                };
                let resp = widgets::toggle_switch(ui, active);
                // `clicked()` — мышь, `changed()` — Space/Enter на сфокусированном тумблере.
                if resp.clicked() || resp.changed() {
                    toggled = Some(!active);
                }
                ui.add_space(2.0);
                let (txt, col) = match pending {
                    Some(p) => (pending_label(t, p), YELLOW),
                    None => match on {
                        Some(true) => ("Активно", GREEN),
                        Some(false) => ("Выключено", MUTED),
                        None => ("Недоступно", RED),
                    },
                };
                ui.label(RichText::new(txt).size(11.5).color(col));
            });
        });
    });
    toggled
}

/// Подвкладка «Диспетчера»: иконка, название и счётчик элементов.
fn dispatcher_tab_pill(
    ui: &mut Ui,
    icon: &str,
    label: &str,
    count: Option<usize>,
    active: bool,
) -> egui::Response {
    let text = match count {
        Some(c) => format!("{}  ·  {}", label, c),
        None => label.to_string(),
    };
    let text_col = if active { Color32::WHITE } else { TEXT };
    let font = if active {
        font_bold(13.5)
    } else {
        FontId::proportional(13.5)
    };
    let galley = ui.painter().layout_no_wrap(text, font, text_col);
    let w = 13.0 + 16.0 + 7.0 + galley.size().x + 15.0;
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::click());
    if response.has_focus()
        && ui.input(|i| i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter))
    {
        response.mark_changed();
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let (fill, border, icon_col) = if active {
        (ACCENT, ACCENT_LIGHT, Color32::WHITE)
    } else if response.hovered() {
        (CARD_HOVER, Color32::from_rgb(70, 82, 125), ACCENT_LIGHT)
    } else {
        (CARD, LINE, ACCENT_LIGHT)
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(10), fill);
    p.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    p.text(
        Pos2::new(rect.left() + 21.0, rect.center().y),
        Align2::CENTER_CENTER,
        icon,
        widgets::icon_font(15.0),
        icon_col,
    );
    p.galley(
        Pos2::new(rect.left() + 36.0, rect.center().y - galley.size().y / 2.0),
        galley,
        text_col,
    );
    response
}

// ---------- карточки подвкладки «Очистка» ----------

#[derive(Clone, Copy, PartialEq, Eq)]
enum CleanupCardAction {
    ToggleCollapse,
    Clean,
}

fn cleanup_risk_color(risk: cleanup::Risk) -> Color32 {
    match risk {
        cleanup::Risk::Low => GREEN,
        cleanup::Risk::Medium => YELLOW,
        cleanup::Risk::High => RED,
    }
}

fn cleanup_display_text(def: &cleanup::CleanupDef, s: &cleanup::ItemScan) -> String {
    match def.display {
        cleanup::Display::Size => cleanup::fmt_bytes(s.total_bytes),
        cleanup::Display::Count => format!("Можно очистить: {}", s.count),
        cleanup::Display::CountAndSize => {
            format!("Найдено: {} · {}", s.count, cleanup::fmt_bytes(s.total_bytes))
        }
    }
}

fn plural_files(n: u64) -> String {
    let n10 = n % 10;
    let n100 = n % 100;
    let word = if n10 == 1 && n100 != 11 {
        "файл"
    } else if (2..=4).contains(&n10) && !(12..=14).contains(&n100) {
        "файла"
    } else {
        "файлов"
    };
    format!("{} {}", n, word)
}

/// Кнопка «Очистить» с синей обводкой (карточки и заголовок подвкладки).
fn cleanup_outline_button(ui: &mut Ui, text: String, enabled: bool) -> egui::Response {
    let btn = egui::Button::new(
        RichText::new(text)
            .font(font_bold(12.5))
            .color(Color32::WHITE),
    )
    .fill(Color32::from_rgb(28, 34, 58))
    .stroke(Stroke::new(1.0, ACCENT))
    .corner_radius(CornerRadius::same(9));
    ui.add_enabled(enabled, btn)
}

/// Основная синяя кнопка (например, «Очистить всё» или группа).
fn cleanup_primary_button(ui: &mut Ui, text: String, enabled: bool) -> egui::Response {
    let btn = egui::Button::new(
        RichText::new(text)
            .font(font_bold(12.5))
            .color(Color32::WHITE),
    )
    .fill(ACCENT)
    .stroke(Stroke::new(1.0, ACCENT_LIGHT))
    .corner_radius(CornerRadius::same(9));
    ui.add_enabled(enabled, btn)
}

/// Строка пути в раскрытой карточке очистки: иконка, путь (с обрезкой) и размер справа.
fn cleanup_path_row(ui: &mut Ui, icon: &str, text: &str, right: &str, active: bool) {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
    {
        let p = ui.painter();
        p.text(
            Pos2::new(rect.left() + 2.0, rect.center().y),
            Align2::LEFT_CENTER,
            icon,
            widgets::icon_font(13.0),
            MUTED,
        );
        let right_col = if active { TEXT } else { MUTED };
        let rg = p.layout_no_wrap(right.to_owned(), FontId::proportional(12.0), right_col);
        let right_x = rect.right() - 2.0 - rg.size().x;
        let right_pos = Pos2::new(right_x, rect.center().y - rg.size().y / 2.0);
        p.galley(right_pos, rg.clone(), right_col);

        let text_left = rect.left() + 22.0;
        let max_w = (right_x - 14.0 - text_left).max(24.0);
        let col = Color32::from_rgb(190, 198, 216);
        let galley = p.layout_no_wrap(text.to_owned(), FontId::proportional(12.0), col);
        let pos = Pos2::new(text_left, rect.center().y - galley.size().y / 2.0);
        if galley.size().x > max_w {
            let clip = Rect::from_min_size(
                Pos2::new(text_left, rect.top()),
                Vec2::new(max_w, rect.height()),
            );
            p.with_clip_rect(clip).galley(pos, galley, col);
        } else {
            p.galley(pos, galley, col);
        }
    }
    resp.on_hover_text(text);
}

fn cleanup_card(
    ui: &mut Ui,
    def: &'static cleanup::CleanupDef,
    st: Option<&cleanup::ItemScan>,
    collapsed: bool,
    busy: bool,
) -> Option<CleanupCardAction> {
    let mut action: Option<CleanupCardAction> = None;
    let has_work = st.is_some_and(|s| s.has_work());
    card(ui, card_frame(), |ui| {
        ui.set_width(ui.available_width());

        // Шапка: иконка, название с кареткой, справа размер и кнопка «Очистить».
        ui.horizontal(|ui| {
            let right_w = 236.0;
            let col_w = (ui.available_width() - right_w).max(150.0);
            ui.vertical(|ui| {
                ui.set_width(col_w);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 9.0;
                    let (irect, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                    ui.painter()
                        .rect_filled(irect, CornerRadius::same(8), tint(ACCENT, 26));
                    ui.painter().text(
                        irect.center(),
                        Align2::CENTER_CENTER,
                        def.icon,
                        widgets::icon_font(15.0),
                        ACCENT_LIGHT,
                    );
                    let mut job = egui::text::LayoutJob::default();
                    let text_fmt = |color: Color32, bold: bool| egui::TextFormat {
                        font_id: if bold {
                            font_bold(15.5)
                        } else {
                            FontId::proportional(15.5)
                        },
                        color,
                        ..Default::default()
                    };
                    job.append(def.title, 0.0, text_fmt(TEXT, true));
                    job.append("  ", 0.0, text_fmt(TEXT, false));
                    let caret = if collapsed {
                        regular::CARET_DOWN
                    } else {
                        regular::CARET_UP
                    };
                    job.append(
                        caret,
                        0.0,
                        egui::TextFormat {
                            font_id: widgets::icon_font(13.0),
                            color: ACCENT_LIGHT,
                            ..Default::default()
                        },
                    );
                    if def.risk == cleanup::Risk::High {
                        job.append("  ", 0.0, text_fmt(TEXT, false));
                        job.append(
                            regular::WARNING,
                            0.0,
                            egui::TextFormat {
                                font_id: widgets::icon_font(15.0),
                                color: YELLOW,
                                ..Default::default()
                            },
                        );
                    }
                    let title_resp =
                        ui.add(egui::Label::new(job).wrap().sense(Sense::click()));
                    if title_resp.clicked() {
                        action = Some(CleanupCardAction::ToggleCollapse);
                    }
                    if title_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    title_resp.on_hover_text(if collapsed {
                        "Развернуть карточку"
                    } else {
                        "Свернуть карточку"
                    });
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if cleanup_outline_button(ui, "Очистить".to_string(), has_work && !busy)
                    .clicked()
                {
                    action = Some(CleanupCardAction::Clean);
                }
                ui.add_space(8.0);
                let (text, color) = match st {
                    None => ("…".to_string(), MUTED),
                    Some(s) => {
                        let t = cleanup_display_text(def, s);
                        if s.has_work() {
                            (t, CYAN)
                        } else {
                            (t, MUTED)
                        }
                    }
                };
                ui.label(RichText::new(text).font(font_bold(12.5)).color(color));
            });
        });

        if collapsed {
            return;
        }

        ui.add_space(7.0);
        ui.add(
            egui::Label::new(
                RichText::new(def.desc)
                    .size(13.0)
                    .color(Color32::from_rgb(203, 209, 222)),
            )
            .wrap(),
        );
        ui.add_space(7.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                RichText::new(format!("Риск: {}", def.risk.label()))
                    .font(font_bold(11.5))
                    .color(cleanup_risk_color(def.risk)),
            );
            ui.label(RichText::new("·").size(11.5).color(MUTED));
            ui.label(RichText::new(def.rules_line()).size(11.5).color(MUTED));
        });
        if !def.processes.is_empty() {
            ui.add_space(3.0);
            if let Some(blocked) = st.and_then(|s| s.blocked.as_ref()) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.label(
                        RichText::new(regular::WARNING)
                            .font(widgets::icon_font(12.5))
                            .color(YELLOW),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Запущено: {} — закройте перед очисткой",
                            blocked
                        ))
                        .size(11.5)
                        .color(YELLOW),
                    );
                });
            } else {
                let names: Vec<&str> = def
                    .processes
                    .iter()
                    .map(|p| cleanup::process_display(p))
                    .collect();
                ui.label(
                    RichText::new(format!("Закрыть перед очисткой: {}", names.join(", ")))
                        .size(11.5)
                        .color(MUTED),
                );
            }
        }

        let Some(s) = st else {
            return;
        };
        if s.targets.is_empty() {
            ui.add_space(5.0);
            ui.label(
                RichText::new("Ничего не найдено")
                    .size(11.5)
                    .color(MUTED),
            );
            return;
        }
        ui.add_space(8.0);
        Frame::new()
            .fill(Color32::from_rgb(19, 22, 30))
            .stroke(Stroke::new(1.0, LINE))
            .corner_radius(CornerRadius::same(9))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for t in &s.targets {
                        let icon = if t.is_dir { regular::FOLDER } else { regular::FILE };
                        let right = match def.display {
                            cleanup::Display::Count => plural_files(t.files),
                            _ => cleanup::fmt_bytes(t.bytes),
                        };
                        cleanup_path_row(ui, icon, &t.path, &right, t.bytes > 0 || t.files > 0);
                    }
                });
            });
    });
    action
}

// ============================================================
//  Приложение
// ============================================================

/// Карточка приложения в подвкладке «Выпиливание». Возвращает `true` по клику «Выпилить».
fn uninstall_app_card(ui: &mut Ui, app: &AppEntry, busy: bool) -> bool {
    let mut clicked = false;
    card(ui, card_slim(), |ui| {
        ui.horizontal(|ui| {
            let bw = 122.0;
            let cw = (ui.available_width() - bw).max(170.0);
            ui.allocate_ui_with_layout(
                Vec2::new(cw, 56.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(cw);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(
                        egui::Label::new(
                            RichText::new(&app.name).font(font_bold(14.5)).color(TEXT),
                        )
                        .truncate(),
                    );
                    let mut meta = String::new();
                    if !app.version.is_empty() {
                        meta.push_str(&format!("v{}", app.version));
                    }
                    if !app.publisher.is_empty() {
                        if !meta.is_empty() {
                            meta.push_str("  ·  ");
                        }
                        meta.push_str(&app.publisher);
                    }
                    if let Some(mb) = app.size_mb {
                        if !meta.is_empty() {
                            meta.push_str("  ·  ");
                        }
                        meta.push_str(&format!("{} МБ", (mb * 10.0).round() / 10.0));
                    }
                    ui.add(
                        egui::Label::new(
                            RichText::new(truncate_chars(&meta, 110))
                                .size(12.0)
                                .color(MUTED),
                        )
                        .truncate(),
                    );
                    ui.label(
                        RichText::new(app.source_label())
                            .size(10.5)
                            .color(CYAN),
                    );
                },
            );
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    let btn = egui::Button::new(
                        RichText::new(format!("{}  Выпилить", regular::TRASH))
                            .font(font_bold(12.5))
                            .color(RED),
                    )
                    .fill(Color32::from_rgb(46, 28, 36))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(80, 40, 52)))
                    .corner_radius(CornerRadius::same(8));
                    if ui.add(btn).clicked() {
                        clicked = true;
                    }
                });
            });
        });
    });
    clicked
}

/// Кнопка-иконка в свёрнутой левой панели (рельсе).
fn sidebar_rail_button(ui: &mut Ui, icon: &str, selected: bool, id_key: &str) -> egui::Response {
    let width = ui.available_width();
    let (outer, _) = ui.allocate_exact_size(Vec2::new(width, 44.0), Sense::hover());
    let rect = Rect::from_center_size(outer.center(), Vec2::splat(42.0));
    let resp = ui.interact(rect, ui.scope_id().with(("rail_btn", id_key)), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, CornerRadius::same(12), ACCENT);
        p.rect_stroke(
            rect,
            CornerRadius::same(12),
            Stroke::new(1.0, ACCENT_LIGHT),
            egui::StrokeKind::Inside,
        );
    } else if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(12), CARD_HOVER);
    }
    let color = if selected {
        Color32::WHITE
    } else if resp.hovered() {
        ACCENT_LIGHT
    } else {
        MUTED
    };
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon,
        widgets::icon_font(19.0),
        color,
    );
    resp
}

/// Пункт навигации в раскрытой панели: ячейка 44 px и иконка на том же месте,
/// что и в свёрнутом рельсе; при увеличении ширины панели справа появляется подпись.
fn sidebar_overlay_item(
    ui: &mut Ui,
    page: Page,
    current: Page,
    icon: &str,
    title: &str,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let selected = page == current;
    // Фон: при ширине рельса (48 px) это тот же квадрат 42×42, что и в рельсе,
    // а при раскрытии панели он плавно вытягивается вправо.
    let bg = Rect::from_min_max(
        Pos2::new(rect.left() + 3.0, rect.top() + 1.0),
        Pos2::new(rect.right() - 3.0, rect.bottom() - 1.0),
    );
    let icon_center = Pos2::new(rect.left() + 24.0, rect.center().y);
    let p = ui.painter();
    if selected {
        p.rect_filled(bg, CornerRadius::same(12), ACCENT);
        p.rect_stroke(
            bg,
            CornerRadius::same(12),
            Stroke::new(1.0, ACCENT_LIGHT),
            egui::StrokeKind::Inside,
        );
    } else if resp.hovered() {
        p.rect_filled(bg, CornerRadius::same(12), CARD_HOVER);
    }
    let icon_color = if selected {
        Color32::WHITE
    } else if resp.hovered() {
        ACCENT_LIGHT
    } else {
        MUTED
    };
    p.text(
        icon_center,
        Align2::CENTER_CENTER,
        icon,
        widgets::icon_font(19.0),
        icon_color,
    );
    let text_color = if selected {
        Color32::WHITE
    } else if resp.hovered() {
        TEXT
    } else {
        MUTED
    };
    let font = if selected {
        font_bold(14.5)
    } else {
        FontId::proportional(14.5)
    };
    p.text(
        Pos2::new(rect.left() + 56.0, rect.center().y),
        Align2::LEFT_CENTER,
        title,
        font,
        text_color,
    );
    resp.clicked()
}

/// Нижняя часть панели: пункт «Обновления» и индикатор прав администратора.
/// В рельсе — только иконки (у «Обновлений» жёлтая точка и синяя подложка,
/// если доступно обновление), в раскрытой панели — иконки и подписи.
/// Возвращает `true`, если нажали «Обновления».
fn sidebar_footer(
    ui: &mut Ui,
    show_label: bool,
    update_version: Option<&str>,
    update_checking: bool,
) -> bool {
    let update_available = update_version.is_some();
    let mut update_clicked = false;
    ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
        ui.add_space(2.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), Sense::hover());
        let p = ui.painter();
        p.text(
            Pos2::new(rect.left() + 24.0, rect.center().y),
            Align2::CENTER_CENTER,
            regular::SHIELD_CHECK,
            widgets::icon_font(16.0),
            GREEN,
        );
        if show_label {
            p.text(
                Pos2::new(rect.left() + 56.0, rect.center().y),
                Align2::LEFT_CENTER,
                "Права администратора",
                FontId::proportional(11.5),
                MUTED,
            );
        }

        ui.add_space(4.0);

        // Пункт «Обновления» (над индикатором прав).
        let (outer, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::hover());
        let bg = Rect::from_min_max(
            Pos2::new(outer.left() + 3.0, outer.top() + 1.0),
            Pos2::new(outer.right() - 3.0, outer.bottom() - 1.0),
        );
        let resp = ui.interact(
            bg,
            ui.scope_id().with("sidebar_update_btn"),
            Sense::click(),
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let p = ui.painter();
        if update_available {
            p.rect_filled(bg, CornerRadius::same(12), ACCENT_SOFT);
            p.rect_stroke(
                bg,
                CornerRadius::same(12),
                Stroke::new(1.0, ACCENT),
                egui::StrokeKind::Inside,
            );
        } else if resp.hovered() {
            p.rect_filled(bg, CornerRadius::same(12), CARD_HOVER);
        }
        let icon_color = if update_available {
            ACCENT_LIGHT
        } else if resp.hovered() {
            TEXT
        } else {
            MUTED
        };
        let icon_center = Pos2::new(outer.left() + 24.0, outer.center().y);
        p.text(
            icon_center,
            Align2::CENTER_CENTER,
            if update_available {
                regular::DOWNLOAD_SIMPLE
            } else {
                regular::ARROWS_CLOCKWISE
            },
            widgets::icon_font(19.0),
            icon_color,
        );
        if update_available {
            p.circle_filled(Pos2::new(icon_center.x + 9.0, icon_center.y - 9.0), 3.5, YELLOW);
        }
        if show_label {
            let title = if update_available {
                "Доступно обновление"
            } else {
                "Обновления"
            };
            let sub = if let Some(v) = update_version {
                format!("Версия {}", v)
            } else if update_checking {
                "Проверка…".to_string()
            } else {
                "Проверить наличие".to_string()
            };
            p.text(
                Pos2::new(outer.left() + 56.0, outer.center().y - 7.5),
                Align2::LEFT_CENTER,
                title,
                if update_available {
                    font_bold(13.0)
                } else {
                    FontId::proportional(13.0)
                },
                if update_available || resp.hovered() {
                    TEXT
                } else {
                    MUTED
                },
            );
            p.text(
                Pos2::new(outer.left() + 56.0, outer.center().y + 7.5),
                Align2::LEFT_CENTER,
                sub,
                FontId::proportional(10.5),
                if update_available { ACCENT_LIGHT } else { MUTED },
            );
        }
        update_clicked = resp.clicked();
        let _ = resp.on_hover_text("Обновления");
    });
    update_clicked
}

/// Плитка игры на экране раздела «Игры».
fn game_tile(
    ui: &mut Ui,
    w: f32,
    h: f32,
    title: &str,
    subtitle: &str,
    icon: &str,
    accent: (u8, u8, u8),
    status: &str,
    found: bool,
    presets_label: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool(resp.id.with("game_tile_hover"), resp.hovered());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let accent_col = Color32::from_rgb(accent.0, accent.1, accent.2);
    let p = ui.painter();
    let bg = if hover > 0.5 {
        Color32::from_rgb(31, 35, 48)
    } else {
        Color32::from_rgb(24, 27, 36)
    };
    p.rect_filled(rect, CornerRadius::same(18), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(18),
        Stroke::new(1.0, if hover > 0.01 { accent_col } else { LINE }),
        egui::StrokeKind::Inside,
    );
    let icon_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 18.0, rect.top() + 18.0),
        Vec2::splat(50.0),
    );
    p.rect_filled(icon_rect, CornerRadius::same(14), tint(accent_col, 46));
    p.rect_stroke(
        icon_rect,
        CornerRadius::same(14),
        Stroke::new(1.0, tint(accent_col, 150)),
        egui::StrokeKind::Inside,
    );
    p.text(
        icon_rect.center(),
        Align2::CENTER_CENTER,
        icon,
        widgets::icon_font(26.0),
        accent_col,
    );
    p.text(
        Pos2::new(rect.right() - 18.0, rect.top() + 30.0),
        Align2::RIGHT_CENTER,
        presets_label,
        FontId::proportional(11.0),
        MUTED,
    );
    let title_galley = p.layout_no_wrap(title.to_owned(), font_bold(21.0), TEXT);
    let title_pos = Pos2::new(rect.left() + 18.0, rect.top() + 86.0);
    let max_w = (rect.width() - 36.0).max(40.0);
    if title_galley.size().x > max_w {
        let clip = Rect::from_min_size(title_pos, Vec2::new(max_w, 28.0));
        p.with_clip_rect(clip).galley(title_pos, title_galley, TEXT);
    } else {
        p.galley(title_pos, title_galley, TEXT);
    }
    p.text(
        Pos2::new(rect.left() + 18.0, rect.top() + 118.0),
        Align2::LEFT_CENTER,
        subtitle,
        FontId::proportional(12.0),
        MUTED,
    );
    let sep_y = rect.bottom() - 52.0;
    p.hline(
        (rect.left() + 18.0)..=(rect.right() - 18.0),
        sep_y,
        Stroke::new(1.0, tint(Color32::WHITE, 16)),
    );
    let cy = rect.bottom() - 28.0;
    let dot = if found { GREEN } else { YELLOW };
    p.circle_filled(Pos2::new(rect.left() + 23.0, cy), 4.0, dot);
    p.text(
        Pos2::new(rect.left() + 33.0, cy),
        Align2::LEFT_CENTER,
        status,
        FontId::proportional(11.5),
        if found { GREEN } else { YELLOW },
    );
    p.text(
        Pos2::new(rect.right() - 18.0, cy),
        Align2::RIGHT_CENTER,
        "Настроить  →",
        font_bold(12.0),
        if hover > 0.5 { Color32::WHITE } else { ACCENT_LIGHT },
    );
    resp
}

/// Плитка «Добавить игру».
fn add_game_tile(ui: &mut Ui, w: f32, h: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let hover = ui
        .ctx()
        .animate_bool(resp.id.with("game_tile_add_hover"), resp.hovered());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter();
    p.rect_filled(
        rect,
        CornerRadius::same(18),
        if hover > 0.5 {
            CARD_HOVER
        } else {
            Color32::from_rgb(20, 23, 30)
        },
    );
    p.rect_stroke(
        rect,
        CornerRadius::same(18),
        Stroke::new(1.0, if hover > 0.01 { ACCENT } else { LINE }),
        egui::StrokeKind::Inside,
    );
    let center = Pos2::new(rect.center().x, rect.center().y - 18.0);
    p.circle_filled(center, 26.0, tint(ACCENT, 36));
    p.circle_stroke(center, 26.0, Stroke::new(1.0, tint(ACCENT_LIGHT, 150)));
    p.text(
        center,
        Align2::CENTER_CENTER,
        regular::PLUS,
        widgets::icon_font(22.0),
        ACCENT_LIGHT,
    );
    p.text(
        Pos2::new(rect.center().x, rect.center().y + 28.0),
        Align2::CENTER_CENTER,
        "Добавить игру",
        font_bold(15.0),
        TEXT,
    );
    p.text(
        Pos2::new(rect.center().x, rect.center().y + 50.0),
        Align2::CENTER_CENTER,
        "Своя игра и cfg-файл",
        FontId::proportional(11.5),
        MUTED,
    );
    resp
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        setup_style(&cc.egui_ctx);
        let (tx, rx) = channel();
        let now = Instant::now();
        let logo_tex = cc.egui_ctx.load_texture(
            "myboost_logo",
            egui::ColorImage::from_rgba_unmultiplied(
                [128, 128],
                include_bytes!("../assets/logo_128.rgba"),
            ),
            egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear)),
        );
        let mut app = App {
            page: Page::Home,
            logo_tex,
            sidebar_open: false,
            tx: tx.clone(),
            rx,
            sysinfo: None,
            procs: Vec::new(),
            services: Vec::new(),
            startup: Vec::new(),
            tools_tab: ToolsTab::Cleanup,
            apps: Vec::new(),
            apps_busy: false,
            app_search: String::new(),
            confirm_uninstall: None,
            uninstall_busy: None,
            uninstall_report: None,
            cleanup_scan: None,
            cleanup_busy: false,
            cleanup_running: None,
            cleanup_expanded: HashSet::new(),
            proc_busy: false,
            svc_busy: false,
            startup_busy: false,
            last_live: now,
            last_slow: now,
            prev_cpu: HashMap::new(),
            tweak_rows: Vec::new(),
            pending_tweaks: HashMap::new(),
            apply_job: None,
            tweak_cat: Some("Базовое"),
            basic_expanded: HashSet::new(),
            basic_detail_open: HashSet::new(),
            proc_search: String::new(),
            proc_selected: None,
            confirm_kill: None,
            dispatcher_tab: DispatcherTab::Processes,
            svc_search: String::new(),
            svc_filter: 0,
            svc_selected: None,
            svc_action_busy: false,
            toast: None,
            boost_busy: false,
            cpu_history: VecDeque::with_capacity(HISTORY_LEN),
            ram_history: VecDeque::with_capacity(HISTORY_LEN),
            update: UpdateUi::default(),
            power: PowerUi::default(),
            games: GamesUi::new(),
            found_fixes: Vec::new(),
            fix_scan_busy: false,
            fix_busy: None,
            fix_view: FixView::Possible,
            fixes_sort: FixSort::Priority,
            fix_expanded: HashSet::new(),
        };
        app.reload_tweaks();
        app.spawn_power_schemes();
        app.spawn_system(true);
        app.proc_busy = true;
        app.spawn_processes();
        app.svc_busy = true;
        app.spawn_services();
        app.startup_busy = true;
        app.spawn_startup();
        app.apps_busy = true;
        app.spawn_apps();
        app.cleanup_busy = true;
        app.spawn_cleanup_scan();

        // Убираем exe предыдущей версии, оставшийся после обновления.
        update::cleanup_old_files();
        // Сообщения от помощника обновления (аргументы передаёт новая версия).
        let args: Vec<String> = std::env::args().collect();
        if let Some(i) = args.iter().position(|a| a == "--just-updated") {
            if let Some(v) = args.get(i + 1) {
                app.set_toast(format!("MyBoost обновлён до версии {}", v), false);
            }
        }
        if let Some(i) = args.iter().position(|a| a == "--update-failed") {
            let msg = args
                .get(i + 1)
                .cloned()
                .unwrap_or_else(|| "неизвестная ошибка".into());
            app.set_toast(format!("Не удалось установить обновление: {}", msg), true);
        }
        // Тихая проверка обновлений при запуске.
        if update::is_configured() {
            app.check_updates();
        }
        app
    }

    fn set_toast(&mut self, text: impl Into<String>, err: bool) {
        self.toast = Some((text.into(), Instant::now(), err));
    }

    fn reload_tweaks(&mut self) {
        self.tweak_rows = tweaks::TWEAKS
            .iter()
            .map(|t| TweakRow {
                t,
                on: tweaks::read_state(t),
            })
            .collect();
    }

    fn score(&self) -> (u32, usize, usize) {
        let total = self.tweak_rows.len();
        let done = self.tweak_rows.iter().filter(|r| r.on == Some(true)).count();
        let score = if total > 0 { (done * 100 / total) as u32 } else { 0 };
        (score, done, total)
    }

    fn spawn_system(&self, slow: bool) {
        let tx = self.tx.clone();
        let prev = self.sysinfo.clone();
        thread::spawn(move || {
            let info = sys::collect_system(slow, prev.as_ref());
            let _ = tx.send(Msg::System(info));
        });
    }

    fn spawn_processes(&self) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let list = sys::collect_processes();
            let _ = tx.send(Msg::Processes(list));
        });
    }

    fn spawn_services(&self) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let list = sys::collect_services();
            let _ = tx.send(Msg::Services(list));
        });
    }

    fn spawn_startup(&self) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let list = sys::collect_startup();
            let _ = tx.send(Msg::Startup(list));
        });
    }

    fn spawn_apps(&self) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let list = uninstall::collect_apps();
            let _ = tx.send(Msg::Apps(list));
        });
    }

    fn spawn_cleanup_scan(&self) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let scan = cleanup::scan_all();
            let _ = tx.send(Msg::CleanupScan(scan));
        });
    }

    fn spawn_cleanup_job(&self, ids: Vec<&'static str>, label: String) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let report = cleanup::clean(&ids, &label);
            let _ = tx.send(Msg::CleanupDone(report));
        });
    }

    fn spawn_fixes_scan(&self) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let list = fixes::scan();
            let _ = tx.send(Msg::FixesScan(list));
        });
    }

    fn spawn_fix_apply(&mut self, id: &'static str) {
        self.fix_busy = Some(id);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = match fixes::find(id) {
                Some(def) => def.run_apply(),
                None => Err("исправление не найдено".into()),
            };
            let _ = tx.send(Msg::FixDone(result));
        });
    }

    fn refresh_all(&mut self) {
        if !self.fix_scan_busy {
            self.fix_scan_busy = true;
            self.spawn_fixes_scan();
        }
        self.proc_busy = true;
        self.spawn_processes();
        self.svc_busy = true;
        self.spawn_services();
        self.startup_busy = true;
        self.spawn_startup();
        self.spawn_system(true);
        if !self.cleanup_busy && self.cleanup_running.is_none() {
            self.cleanup_busy = true;
            self.spawn_cleanup_scan();
        }
        self.last_slow = Instant::now();
        self.reload_tweaks();
    }

    // ---------- игры ----------

    fn refresh_games_running(&mut self) {
        self.games.last_running_check = Instant::now();
        self.games.running = self
            .games
            .selected_game
            .as_deref()
            .and_then(games::builtin_game)
            .map(|def| games::processes_running(def.processes))
            .unwrap_or(false);
    }

    fn game_custom(&self, game_id: &str) -> Option<games::CustomGame> {
        self.games
            .store
            .custom_games
            .iter()
            .find(|g| g.id == game_id)
            .cloned()
    }

    fn game_title(&self, game_id: &str) -> String {
        if let Some(def) = games::builtin_game(game_id) {
            def.title.to_string()
        } else {
            self.game_custom(game_id)
                .map(|g| g.name)
                .unwrap_or_else(|| "Игра".to_string())
        }
    }

    fn game_targets(&self, game_id: &str) -> Vec<games::ApplyFile> {
        let custom = self.game_custom(game_id);
        games::resolve_targets(game_id, custom.as_ref(), &self.games.store)
    }

    /// Открывает страницу игры: выбирает первый пресет или текущий файл конфига.
    fn open_game(&mut self, game_id: &str) {
        self.games.selected_game = Some(game_id.to_string());
        self.games.save_dialog = false;
        self.games.save_error = None;
        self.games.path_dialog = false;
        let presets = games::all_presets(&self.games.store, game_id);
        if let Some(first) = presets.first() {
            let id = first.id.clone();
            self.select_game_preset(&id);
        } else {
            let targets = self.game_targets(game_id);
            self.games.selected_preset = None;
            self.games.editor_files = targets
                .iter()
                .map(|t| {
                    let content = if t.path.is_file() {
                        std::fs::read(&t.path)
                            .map(|b| String::from_utf8_lossy(&b).into_owned())
                            .unwrap_or_default()
                    } else {
                        String::new()
                    };
                    (t.key.clone(), content)
                })
                .collect();
            self.games.active_file_key = self
                .games
                .editor_files
                .first()
                .map(|(k, _)| k.clone())
                .unwrap_or_default();
        }
        self.refresh_games_running();
    }

    fn select_game_preset(&mut self, preset_id: &str) {
        let Some(game_id) = self.games.selected_game.clone() else {
            return;
        };
        let presets = games::all_presets(&self.games.store, &game_id);
        let Some(preset) = presets.into_iter().find(|p| p.id == preset_id) else {
            return;
        };
        let targets = self.game_targets(&game_id);
        let mut files: Vec<(String, String)> = targets
            .iter()
            .map(|t| {
                let content = preset
                    .files
                    .iter()
                    .find(|(k, _)| *k == t.key)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default();
                (t.key.clone(), content)
            })
            .collect();
        if files.is_empty() {
            files = preset.files.clone();
        }
        self.games.editor_files = files;
        if !self
            .games
            .editor_files
            .iter()
            .any(|(k, _)| *k == self.games.active_file_key)
        {
            self.games.active_file_key = self
                .games
                .editor_files
                .first()
                .map(|(k, _)| k.clone())
                .unwrap_or_default();
        }
        self.games.selected_preset = Some(preset.id);
    }

    fn open_add_game_dialog(&mut self) {
        self.games.add_dialog = true;
        self.games.add_name.clear();
        self.games.add_path.clear();
        self.games.add_error = None;
    }

    fn apply_game_configs(&mut self, game_id: &str) {
        if let Some(def) = games::builtin_game(game_id) {
            if games::processes_running(def.processes) {
                self.games.running = true;
                self.set_toast("Игра запущена — закройте её перед применением настроек", true);
                return;
            }
        }
        let custom = self.game_custom(game_id);
        let targets = games::resolve_targets(game_id, custom.as_ref(), &self.games.store);
        if !games::targets_found(&targets) {
            self.set_toast("Конфиг игры не найден — укажите путь", true);
            return;
        }
        let buffers = self.games.editor_files.clone();
        match games::apply_configs(game_id, &targets, &buffers) {
            Ok(backup) => {
                let name = backup
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let title = self.game_title(game_id);
                self.set_toast(
                    format!("Настройки применены: {} · бэкап {}", title, name),
                    false,
                );
            }
            Err(e) => self.set_toast(format!("Ошибка применения: {}", e), true),
        }
    }

    fn rollback_game_configs(&mut self, game_id: &str) {
        let custom = self.game_custom(game_id);
        let targets = games::resolve_targets(game_id, custom.as_ref(), &self.games.store);
        match games::rollback_last(game_id, &targets) {
            Ok(dir) => {
                let name = dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.set_toast(format!("Конфиг восстановлен из бэкапа {}", name), false);
            }
            Err(e) => self.set_toast(format!("Ошибка отката: {}", e), true),
        }
    }

    fn games_page(&mut self, ui: &mut Ui) {
        if self.games.last_running_check.elapsed() >= Duration::from_secs(1) {
            self.refresh_games_running();
        }
        let mut add_clicked = false;
        let mut rescan_clicked = false;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Игры").font(font_bold(25.0)).color(TEXT));
                ui.add_space(1.0);
                ui.label(
                    RichText::new("Пресеты, свои cfg и настройки графики")
                        .size(12.5)
                        .color(MUTED),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let add_btn = egui::Button::new(
                    RichText::new(format!("{}  Добавить игру", regular::PLUS))
                        .font(font_bold(13.0))
                        .color(Color32::WHITE),
                )
                .fill(ACCENT)
                .stroke(Stroke::new(1.0, ACCENT_LIGHT))
                .corner_radius(CornerRadius::same(9));
                if ui.add(add_btn).clicked() {
                    add_clicked = true;
                }
                if self.games.selected_game.is_some() {
                    let back_btn = egui::Button::new(
                        RichText::new(format!("{}  Все игры", regular::ARROW_LEFT))
                            .size(13.0)
                            .color(TEXT),
                    )
                    .fill(CARD)
                    .stroke(Stroke::new(1.0, LINE))
                    .corner_radius(CornerRadius::same(9));
                    if ui.add(back_btn).clicked() {
                        self.games.selected_game = None;
                        self.games.selected_preset = None;
                        self.games.editor_files.clear();
                        self.games.active_file_key.clear();
                    }
                }
                let rescan_btn = egui::Button::new(
                    RichText::new(format!("{}  Найти конфиги", regular::ARROWS_CLOCKWISE))
                        .size(13.0)
                        .color(TEXT),
                )
                .fill(CARD)
                .stroke(Stroke::new(1.0, LINE))
                .corner_radius(CornerRadius::same(9));
                if ui.add(rescan_btn).clicked() {
                    rescan_clicked = true;
                }
            });
        });
        ui.add_space(12.0);
        if rescan_clicked {
            self.games.last_running_check = Instant::now()
                .checked_sub(Duration::from_secs(5))
                .unwrap_or_else(Instant::now);
            self.set_toast("Конфиги игр проверены", false);
        }
        if add_clicked {
            self.open_add_game_dialog();
        }
        if self.games.selected_game.is_some() {
            self.game_detail_view(ui);
        } else {
            self.games_tiles_view(ui);
        }
    }

    fn games_tiles_view(&mut self, ui: &mut Ui) {
        let avail_w = ui.available_width();
        let gap = 16.0;
        let tile_w = ((avail_w - gap * 2.0) / 3.0).clamp(220.0, 340.0);
        let tile_h = 190.0;
        let mut open_id: Option<String> = None;
        let mut add_clicked = false;
        let store = &self.games.store;
        ScrollArea::vertical()
            .id_salt("games_tiles_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                    for def in games::BUILTIN_GAMES {
                        let targets = games::resolve_targets(def.id, None, store);
                        let found = games::targets_found(&targets);
                        let presets_count = games::all_presets(store, def.id).len();
                        let status = if found {
                            "Конфиг найден".to_string()
                        } else {
                            "Конфиг не найден".to_string()
                        };
                        let presets_label = format!("Пресетов: {}", presets_count);
                        if game_tile(
                            ui,
                            tile_w,
                            tile_h,
                            def.title,
                            def.subtitle,
                            def.icon,
                            def.accent,
                            &status,
                            found,
                            &presets_label,
                        )
                        .clicked()
                        {
                            open_id = Some(def.id.to_string());
                        }
                    }
                    for g in &store.custom_games {
                        let targets = games::resolve_targets(&g.id, Some(g), store);
                        let found = games::targets_found(&targets);
                        let presets_count = games::all_presets(store, &g.id).len();
                        let status = if g.path.trim().is_empty() {
                            "Путь не указан".to_string()
                        } else if found {
                            "Конфиг найден".to_string()
                        } else {
                            "Конфиг не найден".to_string()
                        };
                        let presets_label = format!("Пресетов: {}", presets_count);
                        if game_tile(
                            ui,
                            tile_w,
                            tile_h,
                            &g.name,
                            "Своя игра",
                            regular::GAME_CONTROLLER,
                            (56, 189, 248),
                            &status,
                            found,
                            &presets_label,
                        )
                        .clicked()
                        {
                            open_id = Some(g.id.clone());
                        }
                    }
                    if add_game_tile(ui, tile_w, tile_h).clicked() {
                        add_clicked = true;
                    }
                });
            });
        if let Some(id) = open_id {
            self.open_game(&id);
        }
        if add_clicked {
            self.open_add_game_dialog();
        }
    }

    fn game_detail_view(&mut self, ui: &mut Ui) {
        let Some(game_id) = self.games.selected_game.clone() else {
            return;
        };
        let def = games::builtin_game(&game_id).copied();
        let custom = self.game_custom(&game_id);
        let title = def
            .map(|d| d.title.to_string())
            .or_else(|| custom.as_ref().map(|c| c.name.clone()))
            .unwrap_or_else(|| "Игра".to_string());
        let subtitle = def
            .map(|d| d.subtitle.to_string())
            .unwrap_or_else(|| "Своя игра".to_string());
        let icon = def.map(|d| d.icon).unwrap_or(regular::GAME_CONTROLLER);
        let accent = def.map(|d| d.accent).unwrap_or((56, 189, 248));
        let targets = self.game_targets(&game_id);
        let found = games::targets_found(&targets);
        let running = self.games.running;
        let presets = games::all_presets(&self.games.store, &game_id);
        let backup_cnt = games::backup_count(&game_id);
        let latest_bk = games::latest_backup_name(&game_id);

        let mut path_clicked = false;
        let mut open_dir_clicked = false;
        let mut delete_game_clicked = false;
        let mut preset_select: Option<String> = None;
        let mut preset_delete: Option<String> = None;
        let mut save_preset_clicked = false;
        let mut apply_clicked = false;
        let mut rollback_clicked = false;
        let mut import_clicked = false;
        let mut export_clicked = false;
        let mut tab_clicked: Option<String> = None;

        // Шапка игры: иконка, название, кнопки.
        ui.horizontal(|ui| {
            let accent_col = Color32::from_rgb(accent.0, accent.1, accent.2);
            let (irect, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
            ui.painter()
                .rect_filled(irect, CornerRadius::same(12), tint(accent_col, 42));
            ui.painter().rect_stroke(
                irect,
                CornerRadius::same(12),
                Stroke::new(1.0, tint(accent_col, 120)),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                irect.center(),
                Align2::CENTER_CENTER,
                icon,
                widgets::icon_font(21.0),
                accent_col,
            );
            ui.vertical(|ui| {
                ui.label(RichText::new(&title).font(font_bold(21.0)).color(TEXT));
                ui.label(RichText::new(&subtitle).size(11.5).color(MUTED));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if custom.is_some() {
                    let del = egui::Button::new(
                        RichText::new(format!("{}  Удалить игру", regular::TRASH))
                            .size(12.5)
                            .color(RED),
                    )
                    .fill(Color32::from_rgb(38, 24, 28))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(92, 40, 48)))
                    .corner_radius(CornerRadius::same(9));
                    if ui.add(del).clicked() {
                        delete_game_clicked = true;
                    }
                }
                if found
                    || targets
                        .iter()
                        .any(|t| t.path.parent().map(|p| p.exists()).unwrap_or(false))
                {
                    let open = egui::Button::new(
                        RichText::new(format!("{}  Открыть папку", regular::FOLDER_OPEN))
                            .size(12.5)
                            .color(TEXT),
                    )
                    .fill(CARD)
                    .stroke(Stroke::new(1.0, LINE))
                    .corner_radius(CornerRadius::same(9));
                    if ui.add(open).clicked() {
                        open_dir_clicked = true;
                    }
                }
                let path_btn = egui::Button::new(
                    RichText::new(format!("{}  Указать путь", regular::FOLDER_SIMPLE_PLUS))
                        .size(12.5)
                        .color(TEXT),
                )
                .fill(CARD)
                .stroke(Stroke::new(1.0, LINE))
                .corner_radius(CornerRadius::same(9));
                if ui.add(path_btn).clicked() {
                    path_clicked = true;
                }
            });
        });
        ui.add_space(8.0);

        // Строка пути к конфигу.
        let path_text = targets
            .iter()
            .map(|t| t.path.display().to_string())
            .collect::<Vec<_>>()
            .join("  ·  ");
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(if found {
                    "Конфиг найден:"
                } else {
                    "Конфиг не найден:"
                })
                .size(12.0)
                .color(if found { GREEN } else { YELLOW }),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(if path_text.is_empty() {
                        "путь не указан".to_string()
                    } else {
                        path_text
                    })
                    .size(11.5)
                    .color(MUTED),
                )
                .truncate(),
            );
        });
        if running {
            ui.add_space(6.0);
            Frame::new()
                .fill(Color32::from_rgb(52, 40, 22))
                .stroke(Stroke::new(1.0, YELLOW))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(regular::WARNING)
                                .font(widgets::icon_font(14.0))
                                .color(YELLOW),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} запущена — закройте игру перед применением настроек.",
                                title
                            ))
                            .size(12.5)
                            .color(TEXT),
                        );
                    });
                });
        } else if !found {
            ui.add_space(6.0);
            Frame::new()
                .fill(Color32::from_rgb(52, 40, 22))
                .stroke(Stroke::new(1.0, YELLOW))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(regular::INFO)
                                .font(widgets::icon_font(14.0))
                                .color(YELLOW),
                        );
                        ui.label(
                            RichText::new(
                                "Конфиг не найден. Нажмите «Указать путь» и выберите папку или файл конфига — при применении файлы будут созданы.",
                            )
                            .size(12.5)
                            .color(TEXT),
                        );
                    });
                });
        }
        ui.add_space(10.0);

        let avail_h = ui.available_height().max(320.0);
        let left_w = 270.0;
        let gap = 16.0;
        let right_w = (ui.available_width() - left_w - gap).max(320.0);
        let gui = &mut self.games;

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(gap, 0.0);

            // --- левая колонка: пресеты ---
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, avail_h),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(left_w);
                    ui.set_height(avail_h);
                    card(ui, card_frame_pad(14.0), |ui| {
                        ui.set_min_width(left_w - 28.0);
                        ui.set_min_height(avail_h - 28.0);
                        ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                            ui.label(RichText::new("Пресеты").font(font_bold(15.0)).color(TEXT));
                            ui.label(
                                RichText::new("Встроенные и ваши сохранённые cfg")
                                    .size(11.0)
                                    .color(MUTED),
                            );
                            ui.add_space(8.0);
                            ScrollArea::vertical()
                                .id_salt("game_presets_scroll")
                                .max_height((avail_h - 140.0).max(120.0))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    if presets.is_empty() {
                                        ui.label(
                                            RichText::new(
                                                "Пока нет пресетов — отредактируйте cfg и сохраните как свой.",
                                            )
                                            .size(11.5)
                                            .color(MUTED),
                                        );
                                    }
                                    for p in &presets {
                                        let selected = gui.selected_preset.as_deref()
                                            == Some(p.id.as_str());
                                        let row_icon = if selected {
                                            regular::CHECK_CIRCLE
                                        } else {
                                            regular::FILE_CODE
                                        };
                                        let btn = egui::Button::new(
                                            RichText::new(format!("{}  {}", row_icon, p.name))
                                                .size(12.5)
                                                .color(if selected {
                                                    Color32::WHITE
                                                } else {
                                                    TEXT
                                                }),
                                        )
                                        .fill(if selected {
                                            ACCENT
                                        } else {
                                            Color32::from_rgb(28, 32, 44)
                                        })
                                        .stroke(Stroke::new(
                                            1.0,
                                            if selected { ACCENT_LIGHT } else { LINE },
                                        ))
                                        .corner_radius(CornerRadius::same(9));
                                        if p.builtin {
                                            if ui
                                                .add_sized([ui.available_width(), 36.0], btn)
                                                .clicked()
                                            {
                                                preset_select = Some(p.id.clone());
                                            }
                                        } else {
                                            ui.horizontal(|ui| {
                                                let w = (ui.available_width() - 32.0).max(80.0);
                                                if ui.add_sized([w, 36.0], btn).clicked() {
                                                    preset_select = Some(p.id.clone());
                                                }
                                                let del = egui::Button::new(
                                                    RichText::new(regular::X)
                                                        .font(widgets::icon_font(12.0))
                                                        .color(MUTED),
                                                )
                                                .fill(Color32::TRANSPARENT)
                                                .stroke(Stroke::NONE)
                                                .corner_radius(CornerRadius::same(8));
                                                if ui
                                                    .add(del)
                                                    .on_hover_text("Удалить пресет")
                                                    .clicked()
                                                {
                                                    preset_delete = Some(p.id.clone());
                                                }
                                            });
                                        }
                                        ui.add_space(4.0);
                                    }
                                });
                            ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                                let save_btn = egui::Button::new(
                                    RichText::new(format!(
                                        "{}  Сохранить как мой пресет",
                                        regular::PLUS
                                    ))
                                    .size(12.0)
                                    .color(TEXT),
                                )
                                .fill(Color32::from_rgb(28, 32, 44))
                                .stroke(Stroke::new(1.0, LINE))
                                .corner_radius(CornerRadius::same(9));
                                if ui
                                    .add_sized([ui.available_width(), 34.0], save_btn)
                                    .clicked()
                                {
                                    save_preset_clicked = true;
                                }
                                if let Some(bk) = &latest_bk {
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "Бэкапов: {} · последний {}",
                                            backup_cnt, bk
                                        ))
                                        .size(10.5)
                                        .color(MUTED),
                                    );
                                }
                            });
                        });
                    });
                },
            );

            // --- правая колонка: редактор и применение ---
            ui.allocate_ui_with_layout(
                Vec2::new(right_w, avail_h),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(right_w);
                    ui.set_height(avail_h);
                    card(ui, card_frame_pad(16.0), |ui| {
                        ui.set_min_width(right_w - 32.0);
                        ui.set_min_height(avail_h - 32.0);
                        ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                            let keys: Vec<String> =
                                gui.editor_files.iter().map(|(k, _)| k.clone()).collect();
                            if keys.len() > 1 {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    for key in &keys {
                                        let active = *key == gui.active_file_key;
                                        let label = def
                                            .and_then(|d| {
                                                d.files
                                                    .iter()
                                                    .find(|f| f.key == key.as_str())
                                                    .map(|f| f.title)
                                            })
                                            .unwrap_or("Файл конфига");
                                        let btn = egui::Button::new(
                                            RichText::new(label)
                                                .size(12.5)
                                                .color(if active { Color32::WHITE } else { MUTED }),
                                        )
                                        .fill(if active {
                                            ACCENT_SOFT
                                        } else {
                                            Color32::TRANSPARENT
                                        })
                                        .stroke(Stroke::new(1.0, if active { ACCENT } else { LINE }))
                                        .corner_radius(CornerRadius::same(8));
                                        if ui.add(btn).clicked() && !active {
                                            tab_clicked = Some(key.clone());
                                        }
                                    }
                                });
                                ui.add_space(6.0);
                            }
                            let active_key = gui.active_file_key.clone();
                            let desc = def
                                .and_then(|d| {
                                    d.files
                                        .iter()
                                        .find(|f| f.key == active_key)
                                        .map(|f| f.description)
                                })
                                .unwrap_or("Содержимое файла конфига игры");
                            ui.label(RichText::new(desc).size(11.5).color(MUTED));
                            ui.add_space(6.0);

                            let editor_h = (avail_h - 200.0).max(170.0);
                            if let Some(idx) = gui
                                .editor_files
                                .iter()
                                .position(|(k, _)| *k == active_key)
                            {
                                let buf = &mut gui.editor_files[idx].1;
                                ScrollArea::vertical()
                                    .id_salt((
                                        "game_editor_scroll",
                                        active_key.clone(),
                                        game_id.clone(),
                                    ))
                                    .max_height(editor_h)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::TextEdit::multiline(buf)
                                                .font(FontId::monospace(12.5))
                                                .code_editor()
                                                .desired_width(f32::INFINITY)
                                                .desired_rows(14),
                                        );
                                    });
                            } else {
                                ui.label(
                                    RichText::new("Нет файла для редактирования")
                                        .size(12.5)
                                        .color(MUTED),
                                );
                            }
                            ui.add_space(10.0);

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                let import_btn = egui::Button::new(
                                    RichText::new(format!(
                                        "{}  Импорт .cfg",
                                        regular::FOLDER_OPEN
                                    ))
                                    .size(12.0)
                                    .color(TEXT),
                                )
                                .fill(Color32::from_rgb(28, 32, 44))
                                .stroke(Stroke::new(1.0, LINE))
                                .corner_radius(CornerRadius::same(8));
                                if ui.add(import_btn).clicked() {
                                    import_clicked = true;
                                }
                                let export_btn = egui::Button::new(
                                    RichText::new(format!(
                                        "{}  Экспорт .cfg",
                                        regular::FLOPPY_DISK
                                    ))
                                    .size(12.0)
                                    .color(TEXT),
                                )
                                .fill(Color32::from_rgb(28, 32, 44))
                                .stroke(Stroke::new(1.0, LINE))
                                .corner_radius(CornerRadius::same(8));
                                if ui.add(export_btn).clicked() {
                                    export_clicked = true;
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let can_apply = found && !running;
                                    let apply_btn = egui::Button::new(
                                        RichText::new(format!(
                                            "{}  Применить в игру",
                                            regular::LIGHTNING
                                        ))
                                        .font(font_bold(13.0))
                                        .color(Color32::WHITE),
                                    )
                                    .fill(ACCENT)
                                    .stroke(Stroke::new(1.0, ACCENT_LIGHT))
                                    .corner_radius(CornerRadius::same(9));
                                    if ui
                                        .add_enabled_ui(can_apply, |ui| {
                                            ui.add_sized([190.0, 36.0], apply_btn)
                                        })
                                        .inner
                                        .clicked()
                                    {
                                        apply_clicked = true;
                                    }
                                });
                            });
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                let backup_text = match &latest_bk {
                                    Some(bk) => format!(
                                        "Перед применением создаётся бэкап · всего: {} · последний: {}",
                                        backup_cnt, bk
                                    ),
                                    None => "Бэкапов пока нет — он создастся перед первым применением".to_string(),
                                };
                                ui.label(RichText::new(backup_text).size(11.0).color(MUTED));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let rb = egui::Button::new(
                                        RichText::new(format!(
                                            "{}  Откатить последний бэкап",
                                            regular::ARROW_COUNTER_CLOCKWISE
                                        ))
                                        .size(12.0)
                                        .color(TEXT),
                                    )
                                    .fill(Color32::from_rgb(28, 32, 44))
                                    .stroke(Stroke::new(1.0, LINE))
                                    .corner_radius(CornerRadius::same(8));
                                    if ui
                                        .add_enabled_ui(backup_cnt > 0, |ui| ui.add(rb))
                                        .inner
                                        .clicked()
                                    {
                                        rollback_clicked = true;
                                    }
                                });
                            });
                        });
                    });
                },
            );
        });

        // --- обработка действий после отрисовки ---
        if let Some(key) = tab_clicked {
            self.games.active_file_key = key;
        }
        if let Some(id) = preset_select {
            self.select_game_preset(&id);
        }
        if let Some(id) = preset_delete {
            if games::delete_user_preset(&mut self.games.store, &game_id, &id) {
                let _ = games::save_store(&self.games.store);
                if self.games.selected_preset.as_deref() == Some(id.as_str()) {
                    let first = games::all_presets(&self.games.store, &game_id)
                        .first()
                        .map(|p| p.id.clone());
                    if let Some(first_id) = first {
                        self.select_game_preset(&first_id);
                    } else {
                        self.games.selected_preset = None;
                        let targets = self.game_targets(&game_id);
                        self.games.editor_files = targets
                            .iter()
                            .map(|t| {
                                let content = if t.path.is_file() {
                                    std::fs::read(&t.path)
                                        .map(|b| String::from_utf8_lossy(&b).into_owned())
                                        .unwrap_or_default()
                                } else {
                                    String::new()
                                };
                                (t.key.clone(), content)
                            })
                            .collect();
                    }
                }
                self.set_toast("Пресет удалён", false);
            }
        }
        if save_preset_clicked {
            let n = self
                .games
                .store
                .presets
                .get(&game_id)
                .map(|v| v.len())
                .unwrap_or(0);
            self.games.new_preset_name = format!("Мой пресет {}", n + 1);
            self.games.save_error = None;
            self.games.save_dialog = true;
        }
        if import_clicked {
            if let Some(path) = games::pick_open_file(
                "Импорт cfg",
                "Файлы конфигов (*.cfg; *.ini; *.txt)",
                "*.cfg;*.ini;*.txt",
            ) {
                match std::fs::read(&path) {
                    Ok(bytes) => {
                        let text = String::from_utf8_lossy(&bytes).into_owned();
                        let key = self.games.active_file_key.clone();
                        if let Some(idx) = self
                            .games
                            .editor_files
                            .iter()
                            .position(|(k, _)| *k == key)
                        {
                            self.games.editor_files[idx].1 = text;
                            self.set_toast(format!("Импортировано: {}", path.display()), false);
                        }
                    }
                    Err(e) => self.set_toast(format!("Не удалось прочитать файл: {}", e), true),
                }
            }
        }
        if export_clicked {
            let key = self.games.active_file_key.clone();
            if let Some((_, content)) = self
                .games
                .editor_files
                .iter()
                .find(|(k, _)| *k == key)
                .cloned()
            {
                let default_name = targets
                    .iter()
                    .find(|t| t.key == key)
                    .and_then(|t| t.path.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| {
                        if key == games::CUSTOM_FILE_KEY {
                            "config.cfg".to_string()
                        } else {
                            key.clone()
                        }
                    });
                if let Some(path) = games::pick_save_file(
                    "Экспорт cfg",
                    "Файлы конфигов (*.cfg; *.ini; *.txt)",
                    "*.cfg;*.ini;*.txt",
                    &default_name,
                ) {
                    match std::fs::write(&path, content) {
                        Ok(()) => self.set_toast(format!("Сохранено: {}", path.display()), false),
                        Err(e) => self
                            .set_toast(format!("Не удалось сохранить файл: {}", e), true),
                    }
                }
            }
        }
        if apply_clicked {
            self.apply_game_configs(&game_id);
        }
        if rollback_clicked {
            self.rollback_game_configs(&game_id);
        }
        if open_dir_clicked {
            if let Some(t) = targets.first() {
                games::open_in_explorer(&t.path);
            }
        }
        if path_clicked {
            let current = if def.is_some() {
                games::resolve_fortnite_dir(&self.games.store)
                    .display()
                    .to_string()
            } else {
                custom.as_ref().map(|c| c.path.clone()).unwrap_or_default()
            };
            self.games.path_input = current;
            self.games.path_error = None;
            self.games.path_dialog = true;
        }
        if delete_game_clicked {
            if let Some(c) = &custom {
                self.games.confirm_delete = Some(c.id.clone());
            }
        }
    }

    fn games_add_window(&mut self, ctx: &egui::Context) {
        if !self.games.add_dialog {
            return;
        }
        let mut close = false;
        let mut submit = false;
        let mut browse = false;
        {
            let st = &mut self.games;
            egui::Window::new("Добавить игру")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(520.0);
                    ui.add_space(4.0);
                    ui.label(RichText::new("Название игры").size(12.0).color(MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut st.add_name)
                            .desired_width(f32::INFINITY)
                            .hint_text("Например, Counter-Strike 2"),
                    );
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("Файл конфига игры (.cfg / .ini / .txt)")
                            .size(12.0)
                            .color(MUTED),
                    );
                    ui.horizontal(|ui| {
                        let w = (ui.available_width() - 102.0).max(120.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut st.add_path)
                                .desired_width(w)
                                .hint_text("C:\\...\\autoexec.cfg"),
                        );
                        let browse_btn = egui::Button::new(
                            RichText::new(format!("{}  Обзор…", regular::FOLDER_OPEN))
                                .size(12.0)
                                .color(TEXT),
                        )
                        .fill(CARD)
                        .stroke(Stroke::new(1.0, LINE))
                        .corner_radius(CornerRadius::same(8));
                        if ui.add(browse_btn).clicked() {
                            browse = true;
                        }
                    });
                    if let Some(err) = &st.add_error {
                        ui.add_space(6.0);
                        ui.label(RichText::new(err).size(12.0).color(RED));
                    }
                    ui.add_space(8.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "MyBoost запоминает путь к конфигу и перед каждым применением делает резервную копию. При добавлении игры её файлы не изменяются.",
                            )
                            .size(11.5)
                            .color(MUTED),
                        )
                        .wrap(),
                    );
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if ui.button("Отмена").clicked() {
                            close = true;
                        }
                        let add_btn = egui::Button::new(
                            RichText::new("Добавить")
                                .font(font_bold(13.0))
                                .color(Color32::WHITE),
                        )
                        .fill(ACCENT)
                        .stroke(Stroke::new(1.0, ACCENT_LIGHT))
                        .corner_radius(CornerRadius::same(8));
                        if ui.add(add_btn).clicked() {
                            submit = true;
                        }
                    });
                });
        }
        if browse {
            if let Some(p) = games::pick_open_file(
                "Выберите файл конфига игры",
                "Файлы конфигов (*.cfg; *.ini; *.txt)",
                "*.cfg;*.ini;*.txt",
            ) {
                self.games.add_path = p.display().to_string();
            }
        }
        if close {
            self.games.add_dialog = false;
        }
        if submit {
            let name = self.games.add_name.clone();
            let path = self.games.add_path.clone();
            match games::add_custom_game(&mut self.games.store, &name, &path) {
                Ok(game) => match games::save_store(&self.games.store) {
                    Ok(()) => {
                        self.games.add_dialog = false;
                        self.games.add_error = None;
                        self.set_toast(format!("Игра добавлена: {}", game.name), false);
                        self.open_game(&game.id);
                    }
                    Err(e) => self.games.add_error = Some(e),
                },
                Err(e) => self.games.add_error = Some(e),
            }
        }
    }

    fn games_save_preset_window(&mut self, ctx: &egui::Context) {
        if !self.games.save_dialog {
            return;
        }
        let Some(game_id) = self.games.selected_game.clone() else {
            self.games.save_dialog = false;
            return;
        };
        let mut close = false;
        let mut submit = false;
        {
            let st = &mut self.games;
            egui::Window::new("Сохранить как мой пресет")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(440.0);
                    ui.add_space(4.0);
                    ui.label(RichText::new("Название пресета").size(12.0).color(MUTED));
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut st.new_preset_name)
                            .desired_width(f32::INFINITY),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        submit = true;
                    }
                    if let Some(err) = &st.save_error {
                        ui.add_space(6.0);
                        ui.label(RichText::new(err).size(12.0).color(RED));
                    }
                    ui.add_space(8.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Текущее содержимое редактора (все вкладки файлов) сохранится в новый пресет. Встроенные пресеты не изменяются.",
                            )
                            .size(11.5)
                            .color(MUTED),
                        )
                        .wrap(),
                    );
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if ui.button("Отмена").clicked() {
                            close = true;
                        }
                        let save_btn = egui::Button::new(
                            RichText::new("Сохранить")
                                .font(font_bold(13.0))
                                .color(Color32::WHITE),
                        )
                        .fill(ACCENT)
                        .stroke(Stroke::new(1.0, ACCENT_LIGHT))
                        .corner_radius(CornerRadius::same(8));
                        if ui.add(save_btn).clicked() {
                            submit = true;
                        }
                    });
                });
        }
        if close {
            self.games.save_dialog = false;
            self.games.save_error = None;
        }
        if submit {
            let name = self.games.new_preset_name.clone();
            let files = self.games.editor_files.clone();
            match games::add_user_preset(&mut self.games.store, &game_id, &name, &files) {
                Ok(preset) => match games::save_store(&self.games.store) {
                    Ok(()) => {
                        self.games.save_dialog = false;
                        self.games.save_error = None;
                        self.games.selected_preset = Some(preset.id);
                        self.set_toast(format!("Пресет сохранён: {}", preset.name), false);
                    }
                    Err(e) => self.games.save_error = Some(e),
                },
                Err(e) => self.games.save_error = Some(e),
            }
        }
    }

    fn games_path_window(&mut self, ctx: &egui::Context) {
        if !self.games.path_dialog {
            return;
        }
        let Some(game_id) = self.games.selected_game.clone() else {
            self.games.path_dialog = false;
            return;
        };
        let is_builtin = games::builtin_game(&game_id).is_some();
        let title = self.game_title(&game_id);
        let default_dir = games::default_fortnite_dir().display().to_string();
        let mut close = false;
        let mut save = false;
        let mut browse = false;
        let mut reset = false;
        {
            let st = &mut self.games;
            egui::Window::new(format!("Путь к конфигу — {}", title))
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(540.0);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(if is_builtin {
                            "Папка с конфигами игры (Engine.ini и GameUserSettings.ini)"
                        } else {
                            "Файл конфига игры"
                        })
                        .size(12.0)
                        .color(MUTED),
                    );
                    ui.horizontal(|ui| {
                        let w = if is_builtin {
                            ui.available_width()
                        } else {
                            (ui.available_width() - 102.0).max(120.0)
                        };
                        ui.add(
                            egui::TextEdit::singleline(&mut st.path_input)
                                .desired_width(w)
                                .hint_text("C:\\..."),
                        );
                        if !is_builtin {
                            let browse_btn = egui::Button::new(
                                RichText::new(format!("{}  Обзор…", regular::FOLDER_OPEN))
                                    .size(12.0)
                                    .color(TEXT),
                            )
                            .fill(CARD)
                            .stroke(Stroke::new(1.0, LINE))
                            .corner_radius(CornerRadius::same(8));
                            if ui.add(browse_btn).clicked() {
                                browse = true;
                            }
                        }
                    });
                    if is_builtin {
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("По умолчанию: {}", default_dir))
                                    .size(11.0)
                                    .color(MUTED),
                            )
                            .wrap(),
                        );
                        ui.add_space(4.0);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Сбросить на автоопределение").clicked() {
                                reset = true;
                            }
                        });
                    }
                    if let Some(err) = &st.path_error {
                        ui.add_space(6.0);
                        ui.label(RichText::new(err).size(12.0).color(RED));
                    }
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if ui.button("Отмена").clicked() {
                            close = true;
                        }
                        let save_btn = egui::Button::new(
                            RichText::new("Сохранить")
                                .font(font_bold(13.0))
                                .color(Color32::WHITE),
                        )
                        .fill(ACCENT)
                        .stroke(Stroke::new(1.0, ACCENT_LIGHT))
                        .corner_radius(CornerRadius::same(8));
                        if ui.add(save_btn).clicked() {
                            save = true;
                        }
                    });
                });
        }
        if browse {
            if let Some(p) = games::pick_open_file(
                "Выберите файл конфига игры",
                "Файлы конфигов (*.cfg; *.ini; *.txt)",
                "*.cfg;*.ini;*.txt",
            ) {
                self.games.path_input = p.display().to_string();
            }
        }
        if reset {
            self.games.store.overrides.remove(&game_id);
            let _ = games::save_store(&self.games.store);
            self.games.path_dialog = false;
            self.set_toast("Путь сброшен на автоопределение", false);
        }
        if close {
            self.games.path_dialog = false;
            self.games.path_error = None;
        }
        if save && !reset {
            let val = self.games.path_input.trim().to_string();
            let mut error: Option<String> = None;
            if is_builtin {
                if val.is_empty() {
                    self.games.store.overrides.remove(&game_id);
                } else {
                    let p = PathBuf::from(&val);
                    let dir = if p.is_file() || p.extension().is_some() {
                        p.parent().map(|x| x.to_path_buf()).unwrap_or(p)
                    } else {
                        p
                    };
                    if !dir.exists() {
                        error = Some("Папка с конфигами не найдена".to_string());
                    } else {
                        self.games
                            .store
                            .overrides
                            .insert(game_id.clone(), dir.display().to_string());
                    }
                }
            } else if val.is_empty() {
                error = Some("Укажите путь к файлу конфига".to_string());
            } else if let Some(g) = self
                .games
                .store
                .custom_games
                .iter_mut()
                .find(|g| g.id == game_id)
            {
                g.path = val;
            }
            if let Some(e) = error {
                self.games.path_error = Some(e);
            } else {
                match games::save_store(&self.games.store) {
                    Ok(()) => {
                        self.games.path_dialog = false;
                        self.games.path_error = None;
                        self.set_toast("Путь сохранён", false);
                    }
                    Err(e) => self.games.path_error = Some(e),
                }
            }
        }
    }

    fn games_delete_window(&mut self, ctx: &egui::Context) {
        let Some(game_id) = self.games.confirm_delete.clone() else {
            return;
        };
        let name = self.game_title(&game_id);
        let mut close = false;
        let mut confirm = false;
        egui::Window::new("Удалить игру из MyBoost?")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(440.0);
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("Удалить «{}» из MyBoost?", name))
                        .size(14.0)
                        .color(TEXT),
                );
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Запись об игре и её пресеты будут удалены из MyBoost. Файлы игры и конфиг на диске останутся без изменений.",
                        )
                        .size(12.0)
                        .color(MUTED),
                    )
                    .wrap(),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if ui.button("Отмена").clicked() {
                        close = true;
                    }
                    let del = egui::Button::new(
                        RichText::new("Удалить")
                            .font(font_bold(13.0))
                            .color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(170, 52, 64))
                    .corner_radius(CornerRadius::same(8));
                    if ui.add(del).clicked() {
                        confirm = true;
                        close = true;
                    }
                });
            });
        if close {
            self.games.confirm_delete = None;
        }
        if confirm {
            games::delete_custom_game(&mut self.games.store, &game_id);
            let _ = games::save_store(&self.games.store);
            if self.games.selected_game.as_deref() == Some(game_id.as_str()) {
                self.games.selected_game = None;
                self.games.selected_preset = None;
                self.games.editor_files.clear();
                self.games.active_file_key.clear();
            }
            self.set_toast(format!("Игра удалена из MyBoost: {}", name), false);
        }
    }

    // ---------- обновления (GitHub Releases) ----------

    /// Запускает фоновую проверку обновлений.
    fn check_updates(&mut self) {
        if self.update.checking || self.update.downloading {
            return;
        }
        self.update.checking = true;
        self.update.error = None;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = update::check_for_update();
            let _ = tx.send(Msg::Update(update::UpdateEvent::Checked(res)));
        });
    }

    /// Открывает окно «Обновления MyBoost»; если проверки ещё не было — запускает её.
    fn open_update_dialog(&mut self) {
        self.update.dialog_open = true;
        if self.update.result.is_none() && !self.update.checking && !self.update.downloading {
            self.check_updates();
        }
    }

    /// Начинает загрузку доступного обновления; после успешной загрузки
    /// `auto_install` сразу запустит установку и перезапуск.
    fn start_update_download(&mut self) {
        if self.update.downloading {
            return;
        }
        let Some(info) = self.update.available().cloned() else {
            return;
        };
        if info.asset_url.is_empty() {
            self.update.error = Some(format!(
                "В релизе {} не найден файл {} — скачайте его вручную со страницы релиза.",
                info.tag,
                update::ASSET_NAME
            ));
            return;
        }
        self.update.downloading = true;
        self.update.downloaded = 0;
        self.update.total = info.asset_size;
        self.update.downloaded_path = None;
        self.update.error = None;
        self.update.auto_install = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let tx_progress = tx.clone();
            let res = update::download_update(&info, |downloaded, total| {
                let _ = tx_progress.send(Msg::Update(update::UpdateEvent::Progress {
                    downloaded,
                    total,
                }));
            });
            let _ = tx.send(Msg::Update(update::UpdateEvent::Downloaded(res)));
        });
    }

    /// Запускает помощника обновления и закрывает приложение.
    fn install_downloaded_update(&mut self, ctx: &egui::Context) {
        let Some(path) = self.update.downloaded_path.clone() else {
            self.update.auto_install = false;
            self.update.error = Some("Файл обновления не найден — скачайте его заново.".into());
            return;
        };
        if !path.exists() {
            self.update.downloaded_path = None;
            self.update.auto_install = false;
            self.update.error = Some("Файл обновления был удалён — скачайте его заново.".into());
            return;
        }
        let version = self
            .update
            .available()
            .map(|i| i.version.clone())
            .unwrap_or_default();
        match update::launch_installer(&path, &version) {
            Ok(()) => {
                self.update.auto_install = false;
                self.update.dialog_open = false;
                // Помощник ждёт выхода процесса, подменяет exe и перезапускает MyBoost.
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => {
                self.update.auto_install = false;
                self.update.error = Some(format!("Не удалось запустить установку: {}", e));
            }
        }
    }

    // ---------- электропитание ----------

    /// Загружает список схем электропитания Windows в фоне.
    fn spawn_power_schemes(&mut self) {
        if self.power.loading {
            return;
        }
        self.power.loading = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = power::list_schemes();
            let _ = tx.send(Msg::PowerSchemes(res));
        });
    }

    /// Запускает действие со схемой в фоне (выбрать / удалить / импортировать).
    fn spawn_power_action(&mut self, kind: PowerActionKind) {
        if self.power.busy {
            return;
        }
        self.power.busy = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = match &kind {
                PowerActionKind::Select(guid, name) => power::set_active_scheme(guid)
                    .map(|()| format!("Активная схема: {}", name)),
                PowerActionKind::Delete(guid, name) => {
                    power::delete_scheme(guid).map(|()| format!("Схема удалена: {}", name))
                }
                PowerActionKind::Import(tpl) => power::import_scheme(tpl)
                    .map(|()| format!("Схема импортирована: {}", tpl.title)),
            };
            let _ = tx.send(Msg::PowerAction(res));
        });
    }

    /// Правая колонка категории «Электропитание»: список схем и импорт шаблонов.
    fn power_panel(&mut self, ui: &mut Ui) {
        let busy = self.power.loading || self.power.busy;
        let mut select_req: Option<(String, String)> = None;
        let mut delete_req: Option<(String, String)> = None;
        let mut import_req: Option<&'static power::PowerTemplate> = None;
        let mut toggle_tpl: Option<&'static str> = None;

        ScrollArea::vertical()
            .id_salt("power_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if let Some(err) = &self.power.load_error {
                    Frame::new()
                        .fill(Color32::from_rgb(52, 28, 32))
                        .stroke(Stroke::new(1.0, RED))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(12, 9))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(regular::WARNING)
                                        .font(widgets::icon_font(14.0))
                                        .color(RED),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "Не удалось загрузить схемы: {}",
                                            err
                                        ))
                                        .size(12.5)
                                        .color(TEXT),
                                    )
                                    .wrap(),
                                );
                            });
                        });
                    ui.add_space(10.0);
                }

                if self.power.schemes.is_empty() {
                    if self.power.loading {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                RichText::new("Загрузка схем электропитания…")
                                    .size(13.0)
                                    .color(MUTED),
                            );
                        });
                    } else if self.power.load_error.is_none() {
                        ui.label(
                            RichText::new("Схемы электропитания не найдены.")
                                .size(13.0)
                                .color(MUTED),
                        );
                    }
                }

                // Существующие схемы: название, отметка активной, «Выбрать» и «Удалить».
                for scheme in &self.power.schemes {
                    Frame::new()
                        .fill(CARD)
                        .stroke(Stroke::new(1.0, LINE))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&scheme.name).size(13.5).color(TEXT));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    let del_btn = egui::Button::new(
                                        RichText::new("Удалить").size(12.0).color(Color32::WHITE),
                                    )
                                    .fill(Color32::from_rgb(228, 64, 72))
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(8));
                                    if ui
                                        .add_enabled_ui(!busy, |ui| {
                                            ui.add_sized([84.0, 28.0], del_btn)
                                        })
                                        .inner
                                        .clicked()
                                    {
                                        delete_req =
                                            Some((scheme.guid.clone(), scheme.name.clone()));
                                    }
                                    let sel_btn = egui::Button::new(
                                        RichText::new("Выбрать").size(12.0).color(Color32::WHITE),
                                    )
                                    .fill(Color32::from_rgb(45, 107, 255))
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(8));
                                    if ui
                                        .add_enabled_ui(!busy, |ui| {
                                            ui.add_sized([84.0, 28.0], sel_btn)
                                        })
                                        .inner
                                        .clicked()
                                    {
                                        select_req =
                                            Some((scheme.guid.clone(), scheme.name.clone()));
                                    }
                                    if scheme.active {
                                        ui.label(
                                            RichText::new("Активная схема")
                                                .size(12.5)
                                                .color(Color32::from_rgb(86, 132, 255)),
                                        );
                                    }
                                });
                            });
                        });
                    ui.add_space(8.0);
                }

                ui.add_space(14.0);
                ui.label(
                    RichText::new("Схемы питания для импорта")
                        .font(font_bold(15.0))
                        .color(TEXT),
                );
                ui.add_space(8.0);

                // Шаблоны для импорта: иконка, название с кареткой и кнопка «Импорт».
                for tpl in power::TEMPLATES {
                    let expanded = self.power.expanded_templates.contains(tpl.id);
                    Frame::new()
                        .fill(CARD)
                        .stroke(Stroke::new(1.0, LINE))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(regular::BATTERY_VERTICAL_FULL)
                                        .font(widgets::icon_font(17.0))
                                        .color(TEXT),
                                );
                                let title_btn = egui::Button::new(
                                    RichText::new(format!(
                                        "{}  {}",
                                        tpl.title,
                                        if expanded {
                                            regular::CARET_UP
                                        } else {
                                            regular::CARET_DOWN
                                        }
                                    ))
                                    .size(13.5)
                                    .color(TEXT),
                                )
                                .frame(false);
                                let resp = ui.add(title_btn);
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if resp.clicked() {
                                    toggle_tpl = Some(tpl.id);
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    let imp_btn = egui::Button::new(
                                        RichText::new("Импорт")
                                            .font(font_bold(12.0))
                                            .color(Color32::from_rgb(104, 137, 255)),
                                    )
                                    .fill(Color32::from_rgb(17, 20, 28))
                                    .stroke(Stroke::new(1.0, Color32::from_rgb(70, 110, 255)))
                                    .corner_radius(CornerRadius::same(8));
                                    if ui
                                        .add_enabled_ui(!busy, |ui| {
                                            ui.add_sized([86.0, 30.0], imp_btn)
                                        })
                                        .inner
                                        .clicked()
                                    {
                                        import_req = Some(tpl);
                                    }
                                });
                            });
                            if expanded {
                                ui.add_space(6.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(tpl.desc).size(12.0).color(MUTED),
                                    )
                                    .wrap(),
                                );
                            }
                        });
                    ui.add_space(8.0);
                }
            });

        if let Some(id) = toggle_tpl {
            if !self.power.expanded_templates.remove(id) {
                self.power.expanded_templates.insert(id);
            }
        }
        if let Some((guid, name)) = select_req {
            self.spawn_power_action(PowerActionKind::Select(guid, name));
        }
        if let Some((guid, name)) = delete_req {
            let active = self
                .power
                .schemes
                .iter()
                .any(|s| s.guid == guid && s.active);
            if active {
                self.set_toast(
                    "Нельзя удалить активную схему — сначала выберите другую",
                    true,
                );
            } else if self.power.schemes.len() <= 1 {
                self.set_toast("Нельзя удалить единственную схему электропитания", true);
            } else {
                self.spawn_power_action(PowerActionKind::Delete(guid, name));
            }
        }
        if let Some(tpl) = import_req {
            self.spawn_power_action(PowerActionKind::Import(tpl));
        }
    }

    fn spawn_service_action(&self, name: String, act: SvcAction) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let r = sys::service_action(&name, act);
            let _ = tx.send(Msg::Action(r));
        });
    }

    /// Быстрая очистка всех трёх категорий с «Главной» (TEMP, D3DSCache, NVIDIA DXCache).
    fn spawn_cleanup_all(&self) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let mut freed = 0u64;
            let mut errs = 0u32;
            for path in [sys::temp_dir(), sys::paths_d3d(), sys::paths_nv()] {
                let (f, e) = sys::clean_dir(&path);
                freed += f;
                errs += e;
            }
            let msg = format!(
                "Быстрая очистка: освобождено {}{}",
                cleanup::fmt_bytes(freed),
                if errs > 0 {
                    format!(" (пропущено занятых файлов: {})", errs)
                } else {
                    String::new()
                }
            );
            let _ = tx.send(Msg::Action(Ok(msg)));
        });
    }

    /// «УСКОРИТЬ СИСТЕМУ»: только применяет безопасные твики из белого списка
    /// `BOOST_TWEAKS` (фоновая активность, реклама, телеметрия, диагностика).
    /// Файлы и кэш ОЗУ не трогает — для очистки есть «Очистить всё» ниже.
    fn spawn_boost(&mut self) {
        if self.boost_busy {
            return;
        }
        self.boost_busy = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let report = tweaks::apply_boost_tweaks();
            let mut parts: Vec<String> = Vec::new();
            if report.applied > 0 {
                parts.push(format!("применено безопасных твиков: {}", report.applied));
            } else if report.failed == 0 {
                parts.push("безопасные твики уже применены".to_string());
            }
            if report.failed > 0 {
                parts.push(format!("не удалось применить твиков: {}", report.failed));
            }
            if report.needs_reboot {
                parts.push("часть твиков заработает после перезагрузки".to_string());
            }
            let result = if report.failed == 0 {
                Ok(format!("Система ускорена: {}", parts.join(" · ")))
            } else {
                Err(format!("Система ускорена не полностью: {}", parts.join(" · ")))
            };
            let _ = tx.send(Msg::BoostDone(result));
        });
    }

    fn pump(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::System(info) => {
                    let cpu = info.cpu_load_pct.clamp(0.0, 100.0) as f64;
                    let ram = if info.ram_total_mb > 0.0 {
                        (info.ram_used_mb / info.ram_total_mb * 100.0).clamp(0.0, 100.0)
                    } else {
                        0.0
                    };
                    push_history(&mut self.cpu_history, cpu);
                    push_history(&mut self.ram_history, ram);
                    self.sysinfo = Some(info);
                }
                Msg::Processes(mut list) => {
                    let now = Instant::now();
                    let ncpu = self
                        .sysinfo
                        .as_ref()
                        .map(|s| s.cpu_count)
                        .unwrap_or(8)
                        .max(1) as f64;
                    let mut new_prev = HashMap::with_capacity(list.len());
                    for p in &mut list {
                        if let Some((old_cpu, old_t)) = self.prev_cpu.get(&p.pid) {
                            let dt = now.duration_since(*old_t).as_secs_f64();
                            if dt > 0.05 {
                                let pct = ((p.cpu_secs - old_cpu) / dt) * 100.0 / ncpu;
                                p.cpu_pct = pct.clamp(0.0, 100.0) as f32;
                            }
                        }
                        new_prev.insert(p.pid, (p.cpu_secs, now));
                    }
                    self.prev_cpu = new_prev;
                    self.procs = list;
                    self.proc_busy = false;
                }
                Msg::Services(list) => {
                    self.services = list;
                    self.svc_busy = false;
                    self.svc_action_busy = false;
                }
                Msg::Startup(list) => {
                    self.startup = list;
                    self.startup_busy = false;
                }
                Msg::Apps(list) => {
                    self.apps = list;
                    self.apps_busy = false;
                }
                Msg::UninstallDone(report) => {
                    self.uninstall_busy = None;
                    let ok = report.success;
                    let text = if ok {
                        format!("Выпилено: {}", report.app)
                    } else {
                        format!("Не удалось выпилить: {}", report.app)
                    };
                    self.uninstall_report = Some(report);
                    self.set_toast(text, !ok);
                    self.apps_busy = true;
                    self.spawn_apps();
                    self.svc_busy = true;
                    self.spawn_services();
                    self.startup_busy = true;
                    self.spawn_startup();
                    self.spawn_system(true);
                    self.last_slow = Instant::now();
                }
                Msg::CleanupScan(scan) => {
                    self.cleanup_scan = Some(scan);
                    self.cleanup_busy = false;
                }
                Msg::CleanupDone(report) => {
                    self.cleanup_running = None;
                    let ok = report.ok;
                    let mut parts: Vec<String> = Vec::new();
                    if report.removed > 0 {
                        parts.push(format!(
                            "освобождено {}",
                            cleanup::fmt_bytes(report.freed_bytes)
                        ));
                    }
                    if report.skipped > 0 {
                        parts.push(format!("пропущено файлов: {}", report.skipped));
                    }
                    parts.extend(report.messages.iter().cloned());
                    if parts.is_empty() {
                        parts.push("очищать нечего".to_string());
                    }
                    self.set_toast(format!("{}: {}", report.label, parts.join(" · ")), !ok);
                    self.cleanup_busy = true;
                    self.spawn_cleanup_scan();
                    self.spawn_system(true);
                    self.last_slow = Instant::now();
                }
                Msg::ApplyEvent(ev) => {
                    match ev {
                        ApplyEvent::RestoreStarted => {
                            if let Some(job) = &mut self.apply_job {
                                job.restore = Some(RestoreStatus::Running);
                            }
                        }
                        ApplyEvent::RestoreDone(res) => {
                            if let Some(job) = &mut self.apply_job {
                                job.restore = Some(match res {
                                    Ok(()) => RestoreStatus::Done,
                                    Err(e) => RestoreStatus::Failed(e),
                                });
                            }
                        }
                        ApplyEvent::Started(i) => {
                            if let Some(job) = &mut self.apply_job {
                                if let Some(item) = job.items.get_mut(i) {
                                    item.status = ApplyStatus::Running;
                                }
                            }
                        }
                        ApplyEvent::Done(i, res) => {
                            let mut applied_ok: Option<(&'static str, PendingChange)> = None;
                            let mut reboot = false;
                            if let Some(job) = &mut self.apply_job {
                                if let Some(item) = job.items.get_mut(i) {
                                    match res {
                                        Ok(()) => {
                                            item.status = ApplyStatus::Done;
                                            job.done_count += 1;
                                            applied_ok = Some((item.tweak.title, item.change));
                                            reboot = change_needs_reboot(item.tweak, item.change);
                                        }
                                        Err(e) => {
                                            item.status = ApplyStatus::Failed(e);
                                            job.failed_count += 1;
                                        }
                                    }
                                }
                                if reboot {
                                    job.reboot_needed = true;
                                }
                            }
                            if let Some((title, change)) = applied_ok {
                                if self.pending_tweaks.get(title) == Some(&change) {
                                    self.pending_tweaks.remove(title);
                                }
                            }
                        }
                        ApplyEvent::Finished => {
                            if let Some(job) = &mut self.apply_job {
                                job.finished = true;
                            }
                            self.reload_tweaks();
                            self.svc_busy = true;
                            self.spawn_services();
                            self.spawn_system(true);
                            self.last_slow = Instant::now();
                        }
                    }
                    ctx.request_repaint();
                }
                Msg::Update(ev) => {
                    match ev {
                        update::UpdateEvent::Checked(res) => {
                            self.update.checking = false;
                            match res {
                                Ok(result) => {
                                    let old_version =
                                        self.update.available().map(|i| i.version.clone());
                                    let new_version = match &result {
                                        update::CheckResult::Available(info) => {
                                            Some(info.version.clone())
                                        }
                                        _ => None,
                                    };
                                    if old_version != new_version {
                                        self.update.downloaded_path = None;
                                        self.update.downloaded = 0;
                                        self.update.total = 0;
                                        self.update.auto_install = false;
                                    }
                                    self.update.error = None;
                                    self.update.result = Some(result);
                                }
                                Err(e) => {
                                    // Если ранее обновление уже было найдено — не теряем его.
                                    self.update.error = Some(e);
                                }
                            }
                        }
                        update::UpdateEvent::Progress { downloaded, total } => {
                            self.update.downloaded = downloaded;
                            self.update.total = total;
                        }
                        update::UpdateEvent::Downloaded(res) => {
                            self.update.downloading = false;
                            match res {
                                Ok(path) => {
                                    self.update.downloaded_path = Some(path);
                                    self.update.error = None;
                                }
                                Err(e) => {
                                    self.update.auto_install = false;
                                    self.update.error = Some(e);
                                }
                            }
                        }
                    }
                    ctx.request_repaint();
                }
                Msg::PowerSchemes(res) => {
                    self.power.loading = false;
                    self.power.busy = false;
                    match res {
                        Ok(list) => {
                            self.power.schemes = list;
                            self.power.load_error = None;
                        }
                        Err(e) => {
                            self.power.load_error = Some(e);
                        }
                    }
                    ctx.request_repaint();
                }
                Msg::PowerAction(res) => {
                    match res {
                        Ok(msg) => self.set_toast(msg, false),
                        Err(e) => self.set_toast(format!("Ошибка: {}", e), true),
                    }
                    // Перечитываем список схем и обновляем план питания на «Главной».
                    self.spawn_power_schemes();
                    self.spawn_system(true);
                    self.last_slow = Instant::now();
                    ctx.request_repaint();
                }
                Msg::BoostDone(res) => {
                    self.boost_busy = false;
                    match res {
                        Ok(msg) => self.set_toast(msg, false),
                        Err(e) => self.set_toast(e, true),
                    }
                    self.reload_tweaks();
                    self.spawn_system(true);
                    self.svc_busy = true;
                    self.spawn_services();
                    self.last_slow = Instant::now();
                    ctx.request_repaint();
                }
                Msg::Action(res) => {
                    self.svc_action_busy = false;
                    match res {
                        Ok(msg) => {
                            self.set_toast(msg, false);
                            self.refresh_all();
                        }
                        Err(e) => self.set_toast(format!("Ошибка: {}", e), true),
                    }
                }
                Msg::FixesScan(list) => {
                    self.found_fixes = list;
                    self.fix_scan_busy = false;
                    ctx.request_repaint();
                }
                Msg::FixDone(res) => {
                    self.fix_busy = None;
                    match res {
                        Ok(msg) => self.set_toast(msg, false),
                        Err(e) => self.set_toast(format!("Не удалось исправить: {}", e), true),
                    }
                    self.fix_scan_busy = true;
                    self.spawn_fixes_scan();
                    self.spawn_system(true);
                    self.svc_busy = true;
                    self.spawn_services();
                    self.last_slow = Instant::now();
                    ctx.request_repaint();
                }
            }
        }
        let now = Instant::now();
        if !self.proc_busy && now.duration_since(self.last_live) >= Duration::from_secs(2) {
            self.proc_busy = true;
            self.spawn_processes();
            self.spawn_system(false);
            self.last_live = now;
        }
        if now.duration_since(self.last_slow) >= Duration::from_secs(30) {
            self.spawn_system(true);
            if self.page == Page::Dispatcher {
                if matches!(
                    self.dispatcher_tab,
                    DispatcherTab::Services | DispatcherTab::Startup
                ) && !self.svc_busy
                {
                    self.svc_busy = true;
                    self.spawn_services();
                }
                if self.dispatcher_tab == DispatcherTab::Startup && !self.startup_busy {
                    self.startup_busy = true;
                    self.spawn_startup();
                }
            }
            if self.page == Page::Fixes && !self.fix_scan_busy && self.fix_busy.is_none() {
                self.fix_scan_busy = true;
                self.spawn_fixes_scan();
            }
            self.last_slow = now;
        }
        ctx.request_repaint_after(Duration::from_millis(400));
    }

    // ---------- боковая панель ----------

    fn switch_page(&mut self, page: Page) {
        if self.page == page {
            return;
        }
        self.page = page;
        if page == Page::Tweaks {
            self.reload_tweaks();
        }
        if page == Page::Fixes && !self.fix_scan_busy && self.fix_busy.is_none() {
            self.fix_scan_busy = true;
            self.spawn_fixes_scan();
        }
        if page == Page::Games {
            self.games.last_running_check = Instant::now()
                .checked_sub(Duration::from_secs(5))
                .unwrap_or_else(Instant::now);
        }
        if page == Page::Dispatcher && !self.svc_busy {
            self.svc_busy = true;
            self.spawn_services();
        }
        if page == Page::Tools && self.cleanup_scan.is_none() && !self.cleanup_busy {
            self.cleanup_busy = true;
            self.spawn_cleanup_scan();
        }
    }

    /// Свёрнутая левая панель: только иконки разделов и индикатор прав.
    fn sidebar_rail(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.add_space(8.0);
        for (page, title, icon) in NAV {
            if sidebar_rail_button(ui, icon, self.page == page, title).clicked() {
                self.switch_page(page);
            }
        }
        let update_version = self.update.available().map(|i| i.version.clone());
        if sidebar_footer(ui, false, update_version.as_deref(), self.update.checking) {
            self.open_update_dialog();
        }
    }

    /// Раскрытая панель поверх контента при наведении: рельс плавно расширяется вправо,
    /// кнопки и иконки остаются на тех же местах, что и в свёрнутом рельсе,
    /// а справа от них появляются подписи разделов.
    fn sidebar_overlay(&mut self, ctx: &egui::Context, t: f32) {
        if t <= 0.001 {
            return;
        }
        let screen = ctx.content_rect();
        let top = 46.0;
        let full_h = (screen.height() - top).max(0.0);
        let anim_w = SIDEBAR_RAIL_W + (SIDEBAR_W - SIDEBAR_RAIL_W) * t;
        let pos = Pos2::new(screen.left(), screen.top() + top);
        let current_page = self.page;
        let mut clicked_page: Option<Page> = None;
        let update_version = self.update.available().map(|i| i.version.clone());
        let update_checking = self.update.checking;
        let mut update_clicked = false;

        egui::Area::new(egui::Id::unique("sidebar_expand_overlay"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                // Фон и содержимое считаем от одной и той же ширины anim_w в текущем кадре,
                // чтобы панель расширялась синхронно, без отставания подложки.
                let outer = Rect::from_min_size(pos, Vec2::new(anim_w, full_h));
                ui.set_clip_rect(outer);
                // Перехватываем клики по пустым местам панели, чтобы они не уходили под неё.
                let _block = ui.interact(outer, ui.scope_id().with("block"), Sense::click());
                let corner = CornerRadius {
                    nw: 0,
                    sw: 0,
                    ne: 14,
                    se: 14,
                };
                let p = ui.painter();
                p.rect_filled(outer, corner, SIDEBAR);
                p.rect_stroke(
                    outer,
                    corner,
                    Stroke::new(1.0, LINE),
                    egui::StrokeKind::Inside,
                );

                let inner = Rect::from_min_max(
                    Pos2::new(outer.left() + 8.0, outer.top() + 12.0),
                    Pos2::new(
                        (outer.right() - 8.0).max(outer.left() + 8.0),
                        (outer.bottom() - 12.0).max(outer.top() + 12.0),
                    ),
                );
                let builder = egui::UiBuilder::new()
                    .max_rect(inner)
                    .layout(Layout::top_down(Align::LEFT));
                ui.scope_builder(builder, |ui| {
                    ui.set_clip_rect(outer.intersect(inner));
                    ui.set_width(inner.width().max(0.0));
                    ui.set_height(inner.height().max(0.0));
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.add_space(8.0);
                    for (page, title, icon) in NAV {
                        if sidebar_overlay_item(ui, page, current_page, icon, title) {
                            clicked_page = Some(page);
                        }
                    }
                    update_clicked = sidebar_footer(
                        ui,
                        true,
                        update_version.as_deref(),
                        update_checking,
                    );
                });
            });

        if let Some(page) = clicked_page {
            self.switch_page(page);
        }
        if update_clicked {
            self.open_update_dialog();
        }
    }

    fn header(&mut self, ui: &mut Ui, title: &str, subtitle: &str) {
        let mut refresh = false;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(title).font(font_bold(25.0)).color(TEXT));
                ui.add_space(1.0);
                ui.label(RichText::new(subtitle).size(12.5).color(MUTED));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let btn = egui::Button::new(
                    RichText::new(format!("{}  Обновить", regular::ARROWS_CLOCKWISE))
                        .size(13.0)
                        .color(TEXT),
                )
                .fill(CARD)
                .stroke(Stroke::new(1.0, LINE))
                .corner_radius(CornerRadius::same(9));
                if ui.add(btn).clicked() {
                    refresh = true;
                }
            });
        });
        if refresh {
            self.refresh_all();
            self.set_toast("Данные обновляются…", false);
        }
        ui.add_space(12.0);
    }

    // ---------- Главная ----------

    fn home(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            self.update_banner(ui);
            self.home_body(ui);
        });
    }

    /// Плашка «Доступно обновление» вверху «Главной».
    fn update_banner(&mut self, ui: &mut Ui) {
        let Some(info) = self.update.available().cloned() else {
            return;
        };
        if self.update.banner_dismissed.as_deref() == Some(info.version.as_str()) {
            return;
        }
        let mut open_dialog = false;
        let mut dismiss = false;
        Frame::new()
            .fill(ACCENT_SOFT)
            .stroke(Stroke::new(1.0, ACCENT))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(regular::DOWNLOAD_SIMPLE)
                            .font(widgets::icon_font(20.0))
                            .color(ACCENT_LIGHT),
                    );
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "Доступно обновление MyBoost {}",
                                info.version
                            ))
                            .font(font_bold(14.0))
                            .color(TEXT),
                        );
                        ui.label(
                            RichText::new(
                                "Вышла новая версия — обновитесь прямо из приложения.",
                            )
                            .size(12.0)
                            .color(MUTED),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let close_btn = egui::Button::new(
                            RichText::new(regular::X)
                                .font(widgets::icon_font(12.0))
                                .color(MUTED),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(8));
                        if ui.add(close_btn).on_hover_text("Скрыть").clicked() {
                            dismiss = true;
                        }
                        ui.add_space(4.0);
                        let update_btn = egui::Button::new(
                            RichText::new(format!("{}  Обновить", regular::DOWNLOAD_SIMPLE))
                                .font(font_bold(12.5))
                                .color(Color32::WHITE),
                        )
                        .fill(ACCENT)
                        .stroke(Stroke::new(1.0, ACCENT_LIGHT))
                        .corner_radius(CornerRadius::same(8));
                        if ui.add(update_btn).clicked() {
                            open_dialog = true;
                        }
                    });
                });
            });
        ui.add_space(12.0);
        if open_dialog {
            self.open_update_dialog();
        }
        if dismiss {
            self.update.banner_dismissed = Some(info.version);
        }
    }

    fn home_body(&mut self, ui: &mut Ui) {
        let Some(info) = self.sysinfo.clone() else {
            ui.add_space(60.0);
            ui.vertical_centered(|ui| {
                ui.spinner();
                ui.label(RichText::new("Собираем данные о системе…").size(14.0).color(MUTED));
            });
            return;
        };

        let cpu_frac = (info.cpu_load_pct / 100.0).clamp(0.0, 1.0);
        let ram_frac = (info.ram_used_mb / info.ram_total_mb.max(1.0)) as f32;
        let ram_col = if ram_frac < 0.75 {
            CYAN
        } else if ram_frac < 0.9 {
            YELLOW
        } else {
            RED
        };
        let disk_used_frac = (1.0 - info.disk_free_gb / info.disk_total_gb.max(0.1)) as f32;
        let disk_col = if info.disk_free_pct > 25.0 {
            GREEN
        } else if info.disk_free_pct > 15.0 {
            YELLOW
        } else {
            RED
        };

        // --- верхний ряд: 4 карточки с иконками, бейджами и спарклайнами ---
        // Высота с запасом, чтобы нижние подписи не наезжали на спарклайны и полосы.
        let card_h = 166.0;
        let cpu_badge = format!("{:.0}%", info.cpu_load_pct);
        let ram_badge = format!("{:.0}%", ram_frac * 100.0);
        // Бейдж показывает процент занятости диска — как у ЦП и ОЗУ.
        let disk_badge = format!("{:.0}%", disk_used_frac * 100.0);
        let os_short = short_os(&info.os_name);
        let os_main = os_short.split(" · ").next().unwrap_or("Windows").to_string();
        let os_build = os_short
            .split(" · ")
            .nth(1)
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let sys_sub = if os_build.is_empty() {
            format!("Аптайм: {}", fmt_uptime(info.uptime_secs))
        } else {
            format!("Сборка {} · {}", os_build, fmt_uptime(info.uptime_secs))
        };
        let ram_value = format!(
            "{:.1} / {:.1} ГБ",
            info.ram_used_mb / 1024.0,
            info.ram_total_mb / 1024.0
        );
        let disk_value = format!("{:.1} ГБ свободно", info.disk_free_gb);
        let disk_sub = format!("из {:.0} ГБ · занято {:.0}%", info.disk_total_gb, disk_used_frac * 100.0);
        let cpu_name = short_cpu(&info.cpu_name);
        let cpu_sub = format!("{} логических потоков", info.cpu_count);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let w = ((ui.available_width() - 36.0) / 4.0).floor();
            stat_card(
                ui,
                w,
                card_h,
                StatCard {
                    title: "ПРОЦЕССОР",
                    icon: regular::CPU,
                    value: &cpu_name,
                    sub: &cpu_sub,
                    accent: ACCENT,
                    badge: Some((&cpu_badge, ACCENT_LIGHT)),
                    frac: Some((cpu_frac, ACCENT)),
                    spark: Some((&self.cpu_history, 100.0)),
                },
            );
            stat_card(
                ui,
                w,
                card_h,
                StatCard {
                    title: "ПАМЯТЬ",
                    icon: regular::MEMORY,
                    value: &ram_value,
                    sub: &format!("занято {:.0}%", ram_frac * 100.0),
                    accent: CYAN,
                    badge: Some((&ram_badge, CYAN)),
                    frac: Some((ram_frac, ram_col)),
                    spark: Some((&self.ram_history, 100.0)),
                },
            );
            stat_card(
                ui,
                w,
                card_h,
                StatCard {
                    title: "ДИСК C:",
                    icon: regular::HARD_DRIVES,
                    value: &disk_value,
                    sub: &disk_sub,
                    accent: GREEN,
                    badge: Some((&disk_badge, GREEN)),
                    frac: Some((disk_used_frac, disk_col)),
                    spark: None,
                },
            );
            stat_card(
                ui,
                w,
                card_h,
                StatCard {
                    title: "СИСТЕМА",
                    icon: regular::DESKTOP,
                    value: &os_main,
                    sub: &sys_sub,
                    accent: YELLOW,
                    badge: None,
                    frac: None,
                    spark: None,
                },
            );
        });
        ui.add_space(14.0);

        let total_w = ui.available_width();
        let left_w = (total_w * 0.44).floor();
        let right_w = total_w - left_w - 12.0;
        let (score, done, total) = self.score();
        let (grad_from, grad_to) = score_gradient(score);
        let running = self.services.iter().filter(|s| s.state == "Running").count();
        let disabled = self.services.iter().filter(|s| s.start == "Disabled").count();
        let threads: u32 = self.procs.iter().map(|p| p.threads).sum();
        let mut go_tweaks = false;
        let mut boost_clicked = false;
        let boost_busy = self.boost_busy;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;

            // --- Hero-блок: компактный «Индекс оптимизации» + BOOST в один клик ---
            card(ui, card_frame_pad(18.0), |ui| {
                ui.set_width((left_w - 36.0).max(10.0));
                ui.set_min_height(236.0);
                section_title(ui, regular::SLIDERS_HORIZONTAL, "ИНДЕКС ОПТИМИЗАЦИИ");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    widgets::donut_chart(
                        ui,
                        "home_score",
                        widgets::DonutChart {
                            value: score as f32,
                            max: 100.0,
                            caption: "/ 100",
                            status: score_level(score),
                            from: grad_from,
                            to: grad_to,
                            size: 104.0,
                        },
                    );
                    ui.vertical(|ui| {
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(score_detail(score))
                                .font(font_bold(14.5))
                                .color(TEXT),
                        );
                        ui.add_space(6.0);
                        ui.label(RichText::new("Активно твиков").size(11.0).color(MUTED));
                        ui.label(
                            RichText::new(format!("{} из {}", done, total))
                                .font(font_bold(19.0))
                                .color(TEXT),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(format!(
                                "Осталось включить: {}",
                                total.saturating_sub(done)
                            ))
                            .size(11.0)
                            .color(MUTED),
                        );
                    });
                });
                ui.add_space(10.0);
                let boost_label = if boost_busy {
                    format!("{}  УСКОРЕНИЕ…", regular::LIGHTNING)
                } else {
                    format!("{}  УСКОРИТЬ СИСТЕМУ", regular::LIGHTNING)
                };
                let boost_btn = egui::Button::new(
                    RichText::new(boost_label)
                        .font(font_bold(14.5))
                        .color(Color32::WHITE),
                )
                .fill(ACCENT)
                .stroke(Stroke::new(1.0, ACCENT_LIGHT))
                .corner_radius(CornerRadius::same(10));
                if ui
                    .add_enabled_ui(!boost_busy, |ui| {
                        ui.add_sized([ui.available_width(), 44.0], boost_btn)
                    })
                    .inner
                    .on_hover_text(
                        "Применить безопасные твики (реклама, телеметрия, фоновые задачи, Microsoft Store и т.п.). Файлы и кэш ОЗУ не затрагиваются",
                    )
                    .clicked()
                {
                    boost_clicked = true;
                }
                ui.add_space(7.0);
                ui.vertical_centered(|ui| {
                    let link = egui::Button::new(
                        RichText::new(format!(
                            "{}  Настроить твики ({}/{})",
                            regular::SLIDERS_HORIZONTAL,
                            done,
                            total
                        ))
                        .size(12.5)
                        .color(ACCENT_LIGHT),
                    )
                    .frame(false);
                    let resp = ui.add(link);
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        go_tweaks = true;
                    }
                });
            });

            // --- Сводка состояния системы ---
            card(ui, card_frame_pad(18.0), |ui| {
                ui.set_width((right_w - 36.0).max(10.0));
                ui.set_min_height(236.0);
                ui.spacing_mut().item_spacing.y = 4.0;
                section_title(ui, regular::PULSE, "СОСТОЯНИЕ СИСТЕМЫ");
                info_row(ui, "Видеокарта", &info.gpu_name);
                info_row(
                    ui,
                    "Загрузка видеокарты (GPU)",
                    &format!("{:.0}%", info.gpu_load_pct),
                );
                info_row(
                    ui,
                    "Частота чипа (GPU)",
                    &if info.gpu_core_mhz > 0 {
                        format!("{} МГц", info.gpu_core_mhz)
                    } else {
                        "—".to_string()
                    },
                );
                info_row(
                    ui,
                    "Частота памяти (GPU)",
                    &if info.gpu_mem_mhz > 0 {
                        format!("{} МГц", info.gpu_mem_mhz)
                    } else {
                        "—".to_string()
                    },
                );
                info_row(ui, "План питания", &info.power_plan);
                info_row(
                    ui,
                    "Процессов",
                    &format!("{} (потоков: {})", self.procs.len(), threads),
                );
                info_row(
                    ui,
                    "Служб работает",
                    &format!(
                        "{} из {} (отключено: {})",
                        running,
                        self.services.len(),
                        disabled
                    ),
                );
                info_row(ui, "Автозагрузка", &format!("{} элем.", self.startup.len()));
                info_row(
                    ui,
                    "Свободная / кэшированная ОЗУ",
                    &format!(
                        "{:.1} / {:.1} ГБ",
                        info.ram_free_mb / 1024.0,
                        info.ram_cached_mb / 1024.0
                    ),
                );
                info_row(
                    ui,
                    "Выделено памяти (commit)",
                    &format!(
                        "{:.1} / {:.1} ГБ",
                        info.commit_used_mb / 1024.0,
                        info.commit_total_mb / 1024.0
                    ),
                );
                info_row(
                    ui,
                    "Кэши",
                    &format!(
                        "TEMP {} МБ · D3D {} МБ · NVIDIA {} МБ",
                        info.temp_mb, info.d3d_mb, info.nv_mb
                    ),
                );
            });
        });
        if boost_clicked {
            self.spawn_boost();
        }
        if go_tweaks {
            self.page = Page::Tweaks;
            self.reload_tweaks();
        }
        ui.add_space(14.0);

        // --- Быстрая очистка: одна широкая панель ---
        section_title(ui, regular::BROOM, "БЫСТРАЯ ОЧИСТКА");
        ui.add_space(6.0);
        let total_mb = info.temp_mb + info.d3d_mb + info.nv_mb;
        let quick_w = ui.available_width();
        let mut quick_all = false;
        card(ui, card_frame_pad(16.0), |ui| {
            ui.set_width((quick_w - 32.0).max(10.0));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                ui.painter()
                    .rect_filled(icon_rect, CornerRadius::same(12), tint(ACCENT, 30));
                ui.painter().text(
                    icon_rect.center(),
                    Align2::CENTER_CENTER,
                    regular::BROOM,
                    widgets::icon_font(20.0),
                    ACCENT_LIGHT,
                );
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(
                            RichText::new(fmt_size_mb(total_mb))
                                .font(font_bold(21.0))
                                .color(CYAN),
                        );
                        ui.label(
                            RichText::new("мусора можно очистить")
                                .size(12.0)
                                .color(MUTED),
                        );
                    });
                    ui.label(
                        RichText::new(format!(
                            "TEMP {}  •  D3D {}  •  NVIDIA {}",
                            fmt_size_mb(info.temp_mb),
                            fmt_size_mb(info.d3d_mb),
                            fmt_size_mb(info.nv_mb)
                        ))
                        .size(11.5)
                        .color(MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let btn = egui::Button::new(
                        RichText::new(format!("{}  Очистить всё", regular::TRASH))
                            .font(font_bold(13.0))
                            .color(Color32::WHITE),
                    )
                    .fill(ACCENT)
                    .stroke(Stroke::new(1.0, ACCENT_LIGHT))
                    .corner_radius(CornerRadius::same(9));
                    if ui.add_sized([168.0, 38.0], btn).clicked() {
                        quick_all = true;
                    }
                });
            });
        });
        if quick_all {
            self.spawn_cleanup_all();
            self.set_toast("Очистка выполняется…", false);
        }
    }

    // ---------- Оптимизация ----------

    /// Запускает фоновое применение списка изменений и открывает мини-окно прогресса.
    /// `with_restore` — сначала создать точку восстановления Windows (для кнопки «Применить»).
    fn start_apply_job(
        &mut self,
        jobs: Vec<(&'static tweaks::Tweak, PendingChange)>,
        with_restore: bool,
    ) {
        if jobs.is_empty() || self.apply_job.is_some() {
            return;
        }
        let items: Vec<ApplyItem> = jobs
            .iter()
            .map(|(t, change)| ApplyItem {
                tweak: t,
                change: *change,
                status: ApplyStatus::Waiting,
            })
            .collect();
        self.apply_job = Some(ApplyJob {
            items,
            restore: if with_restore {
                Some(RestoreStatus::Pending)
            } else {
                None
            },
            finished: false,
            reboot_needed: false,
            done_count: 0,
            failed_count: 0,
        });
        let tx = self.tx.clone();
        thread::spawn(move || {
            if with_restore {
                let _ = tx.send(Msg::ApplyEvent(ApplyEvent::RestoreStarted));
                let res = sys::create_restore_point("MyBoost: перед применением твиков");
                let _ = tx.send(Msg::ApplyEvent(ApplyEvent::RestoreDone(res)));
            }
            for (i, (t, change)) in jobs.into_iter().enumerate() {
                let _ = tx.send(Msg::ApplyEvent(ApplyEvent::Started(i)));
                let res = apply_change(t, change);
                let _ = tx.send(Msg::ApplyEvent(ApplyEvent::Done(i, res)));
            }
            let _ = tx.send(Msg::ApplyEvent(ApplyEvent::Finished));
        });
    }

    // ---------- Исправления ----------

    fn fixes_page(&mut self, ui: &mut Ui) {
        let avail_w = ui.available_width();
        let avail_h = ui.available_height().max(240.0);
        let right_w = (avail_w - FIX_CAT_W - TWEAK_CAT_GAP).max(260.0);

        let selected_view = self.fix_view;
        let sort_now = self.fixes_sort;
        let scanning = self.fix_scan_busy;
        let busy_id = self.fix_busy;
        let found_map: HashMap<&'static str, String> = self
            .found_fixes
            .iter()
            .map(|f| (f.def.id, f.detail.clone()))
            .collect();
        let items = fixes::list(selected_view, sort_now, &self.found_fixes);
        let expanded = self.fix_expanded.clone();

        let counts: Vec<(FixView, usize)> = FIX_MENU_ORDER
            .iter()
            .copied()
            .map(|v| (v, fixes::view_count(v, &self.found_fixes)))
            .collect();

        let mut new_view: Option<FixView> = None;
        let mut new_sort: Option<FixSort> = None;
        let mut clicked_id: Option<&'static str> = None;
        let mut expand_toggle: Option<&'static str> = None;
        let mut rescan = false;

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(TWEAK_CAT_GAP, 0.0);

            // --- левая колонка: меню разделов/категорий и кнопка «Проверить снова» ---
            ui.allocate_ui_with_layout(
                Vec2::new(FIX_CAT_W, avail_h),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(FIX_CAT_W);
                    ui.set_height(avail_h);
                    card(ui, card_frame_pad(10.0), |ui| {
                        ui.set_min_width(FIX_CAT_W - 20.0);
                        ui.set_min_height(avail_h - 20.0);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let list_h = (avail_h - 20.0 - 42.0).max(120.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(ui.available_width(), list_h),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ScrollArea::vertical()
                                    .id_salt("fixes_cats_scroll")
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        for (view, count) in &counts {
                                            let resp = widgets::category_item(
                                                ui,
                                                view.icon(),
                                                &view.label(),
                                                *count,
                                                selected_view == *view,
                                            );
                                            if resp.clicked() || resp.changed() {
                                                new_view = Some(*view);
                                            }
                                        }
                                    });
                            },
                        );
                        ui.add_space(4.0);
                        let btn = egui::Button::new(
                            RichText::new(format!(
                                "{}  Проверить снова",
                                regular::STETHOSCOPE
                            ))
                            .font(font_bold(13.5))
                            .color(Color32::WHITE),
                        )
                        .fill(ACCENT)
                        .stroke(Stroke::new(1.0, ACCENT_LIGHT))
                        .corner_radius(CornerRadius::same(10));
                        let clicked = ui
                            .add_enabled_ui(!scanning, |ui| {
                                ui.add_sized([ui.available_width(), 36.0], btn).clicked()
                            })
                            .inner;
                        if clicked {
                            rescan = true;
                        }
                    });
                },
            );

            // --- правая колонка: шапка раздела, сортировка и карточки ---
            ui.allocate_ui_with_layout(
                Vec2::new(right_w, avail_h),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(right_w);
                    ui.set_height(avail_h);
                    let found_in_items =
                        items.iter().filter(|d| found_map.contains_key(d.id)).count();
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 9.0;
                        let (irect, _) =
                            ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                        ui.painter().rect_filled(
                            irect,
                            CornerRadius::same(9),
                            tint(ACCENT, 30),
                        );
                        ui.painter().text(
                            irect.center(),
                            Align2::CENTER_CENTER,
                            selected_view.icon(),
                            widgets::icon_font(16.0),
                            ACCENT_LIGHT,
                        );
                        ui.label(
                            RichText::new(selected_view.label())
                                .font(font_bold(16.0))
                                .color(TEXT),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let summary = if selected_view == FixView::Possible {
                                format!("Найдено проблем: {}", items.len())
                            } else {
                                format!("Найдено {} из {}", found_in_items, items.len())
                            };
                            ui.label(RichText::new(summary).size(12.0).color(MUTED));
                        });
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            egui::ComboBox::from_id_salt("fixes_sort")
                                .selected_text(format!(
                                    "{}  {}",
                                    regular::ARROWS_DOWN_UP,
                                    sort_now.label()
                                ))
                                .width(176.0)
                                .show_ui(ui, |ui| {
                                    for s in FixSort::ALL {
                                        if ui.selectable_label(sort_now == s, s.label()).clicked() {
                                            new_sort = Some(s);
                                        }
                                    }
                                });
                            ui.label(RichText::new("Сортировка:").size(12.0).color(MUTED));
                        });
                    });
                    ui.add_space(4.0);

                    ScrollArea::vertical()
                        .id_salt(("fixes_scroll", selected_view))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if items.is_empty() {
                                card(ui, card_frame(), |ui| {
                                    ui.horizontal(|ui| {
                                        if scanning && selected_view == FixView::Possible {
                                            ui.spinner();
                                            ui.vertical(|ui| {
                                                ui.label(
                                                    RichText::new("Проверяем систему…")
                                                        .font(font_bold(15.0))
                                                        .color(TEXT),
                                                );
                                                ui.label(
                                                    RichText::new("Ищем типичные проблемы Windows")
                                                        .size(12.0)
                                                        .color(MUTED),
                                                );
                                            });
                                        } else if selected_view == FixView::Possible {
                                            ui.label(
                                                RichText::new(regular::CHECK_CIRCLE)
                                                    .font(widgets::icon_font(28.0))
                                                    .color(GREEN),
                                            );
                                            ui.add_space(4.0);
                                            ui.vertical(|ui| {
                                                ui.label(
                                                    RichText::new("Проблем не найдено")
                                                        .font(font_bold(15.0))
                                                        .color(TEXT),
                                                );
                                                ui.label(
                                                    RichText::new(
                                                        "Система в порядке — типичные проблемы, которые умеет исправлять MyBoost, не обнаружены.",
                                                    )
                                                    .size(12.0)
                                                    .color(MUTED),
                                                );
                                            });
                                        } else {
                                            ui.label(
                                                RichText::new(regular::INFO)
                                                    .font(widgets::icon_font(28.0))
                                                    .color(MUTED),
                                            );
                                            ui.add_space(4.0);
                                            ui.vertical(|ui| {
                                                ui.label(
                                                    RichText::new("В этом разделе нет исправлений")
                                                        .font(font_bold(15.0))
                                                        .color(TEXT),
                                                );
                                                ui.label(
                                                    RichText::new(
                                                        "Выберите другой раздел в меню слева.",
                                                    )
                                                    .size(12.0)
                                                    .color(MUTED),
                                                );
                                            });
                                        }
                                    });
                                });
                                return;
                            }

                            for def in &items {
                                let is_open = expanded.contains(def.id);
                                let found_detail = found_map.get(def.id);
                                card(ui, card_frame(), |ui| {
                                    ui.horizontal(|ui| {
                                        let right_w = 232.0;
                                        let col_w =
                                            (ui.available_width() - right_w).max(180.0);
                                        ui.vertical(|ui| {
                                            ui.set_width(col_w);
                                            ui.spacing_mut().item_spacing.y = 2.0;
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 7.0;
                                                let (irect, _) = ui.allocate_exact_size(
                                                    Vec2::splat(24.0),
                                                    Sense::hover(),
                                                );
                                                ui.painter().rect_filled(
                                                    irect,
                                                    CornerRadius::same(7),
                                                    tint(ACCENT, 26),
                                                );
                                                ui.painter().text(
                                                    irect.center(),
                                                    Align2::CENTER_CENTER,
                                                    def.category.icon(),
                                                    widgets::icon_font(13.0),
                                                    ACCENT_LIGHT,
                                                );
                                                let title_resp = ui.add(
                                                    egui::Label::new(
                                                        RichText::new(def.title)
                                                            .font(font_bold(15.0))
                                                            .color(TEXT),
                                                    )
                                                    .truncate()
                                                    .sense(Sense::click()),
                                                );
                                                let caret = if is_open {
                                                    regular::CARET_UP
                                                } else {
                                                    regular::CARET_DOWN
                                                };
                                                let caret_resp = ui.add(
                                                    egui::Label::new(
                                                        RichText::new(caret)
                                                            .font(widgets::icon_font(13.0))
                                                            .color(MUTED),
                                                    )
                                                    .sense(Sense::click()),
                                                );
                                                if title_resp.clicked()
                                                    || caret_resp.clicked()
                                                    || title_resp.changed()
                                                    || caret_resp.changed()
                                                {
                                                    expand_toggle = Some(def.id);
                                                }
                                            });
                                            if is_open {
                                                ui.add_space(4.0);
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(def.description)
                                                            .size(12.5)
                                                            .color(MUTED),
                                                    )
                                                    .wrap(),
                                                );
                                                if let Some(detail) = found_detail {
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(format!(
                                                                "{}  {}",
                                                                regular::WARNING,
                                                                detail
                                                            ))
                                                            .size(12.0)
                                                            .color(YELLOW),
                                                        )
                                                        .wrap(),
                                                    );
                                                } else if def.has_check() {
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(format!(
                                                                "{}  Проверка пройдена — проблема не найдена",
                                                                regular::CHECK_CIRCLE
                                                            ))
                                                            .size(12.0)
                                                            .color(GREEN),
                                                        )
                                                        .wrap(),
                                                    );
                                                } else {
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(format!(
                                                                "{}  Профилактическое исправление — доступно всегда",
                                                                regular::INFO
                                                            ))
                                                            .size(12.0)
                                                            .color(CYAN),
                                                        )
                                                        .wrap(),
                                                    );
                                                }
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(format!(
                                                            "{}  {}",
                                                            regular::LIGHTBULB,
                                                            def.fix_note
                                                        ))
                                                        .size(11.5)
                                                        .color(MUTED),
                                                    )
                                                    .wrap(),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} · {}",
                                                        def.category.label(),
                                                        def.code
                                                    ))
                                                    .size(10.5)
                                                    .color(MUTED),
                                                );
                                            }
                                        });
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                let applying = busy_id == Some(def.id);
                                                ui.add_enabled_ui(busy_id.is_none(), |ui| {
                                                    let label = if applying {
                                                        format!(
                                                            "{}  Исправляется…",
                                                            regular::SPINNER
                                                        )
                                                    } else {
                                                        format!(
                                                            "{}  Исправить",
                                                            regular::WRENCH
                                                        )
                                                    };
                                                    let btn = egui::Button::new(
                                                        RichText::new(label)
                                                            .font(font_bold(12.5))
                                                            .color(WHITE),
                                                    )
                                                    .fill(ACCENT)
                                                    .stroke(Stroke::new(1.0, ACCENT_LIGHT))
                                                    .corner_radius(CornerRadius::same(8))
                                                    .min_size(Vec2::new(132.0, 32.0));
                                                    let resp = ui.add(btn).on_hover_text(format!(
                                                        "Рецепт BoosterX: {}",
                                                        def.code
                                                    ));
                                                    if resp.clicked() {
                                                        clicked_id = Some(def.id);
                                                    }
                                                });
                                                if applying {
                                                    ui.spinner();
                                                }
                                                let (txt, col) = if found_detail.is_some() {
                                                    ("Найдено", YELLOW)
                                                } else if def.has_check() {
                                                    ("Нет проблемы", GREEN)
                                                } else {
                                                    ("Доступно", CYAN)
                                                };
                                                ui.add_space(4.0);
                                                ui.label(
                                                    RichText::new(txt)
                                                        .font(font_bold(12.0))
                                                        .color(col),
                                                );
                                            },
                                        );
                                    });
                                });
                                ui.add_space(6.0);
                            }
                        });
                },
            );
        });
        if let Some(v) = new_view {
            self.fix_view = v;
        }
        if let Some(s) = new_sort {
            self.fixes_sort = s;
        }
        if let Some(id) = expand_toggle {
            if self.fix_expanded.contains(id) {
                self.fix_expanded.remove(id);
            } else {
                self.fix_expanded.insert(id);
            }
        }
        if rescan {
            self.fix_scan_busy = true;
            self.spawn_fixes_scan();
        }
        if let Some(id) = clicked_id {
            self.spawn_fix_apply(id);
        }
    }

    fn tweaks_page(&mut self, ui: &mut Ui) {
        let avail_w = ui.available_width();
        let avail_h = ui.available_height().max(240.0);
        let right_w = (avail_w - TWEAK_CAT_W - TWEAK_CAT_GAP).max(260.0);
        let selected_cat = self.tweak_cat;
        let is_power = selected_cat == Some(POWER_CAT);
        if is_power
            && self.power.schemes.is_empty()
            && !self.power.loading
            && self.power.load_error.is_none()
        {
            self.spawn_power_schemes();
        }
        let rich = matches!(
            selected_cat,
            Some("Базовое")
                | Some("Кастомизация")
                | Some("Приватность")
                | Some("Безопасность")
                | Some("Разное")
                | Some("Задачи")
        );
        let job_active = self.apply_job.is_some();
        let pending_count = self.pending_tweaks.len();

        // Слева — категории твиков и отдельная панель «Электропитание».
        let cats: Vec<(&'static str, &'static str)> = TWEAK_CATS
            .iter()
            .filter(|(cat, _)| {
                *cat == POWER_CAT || self.tweak_rows.iter().any(|r| r.t.in_cat(cat))
            })
            .copied()
            .collect();

        // Справа — карточки выбранной категории (или все, если выбрано «Все твики»).
        let visible: Vec<usize> = self
            .tweak_rows
            .iter()
            .enumerate()
            .filter(|(_, r)| selected_cat.is_none_or(|c| r.t.in_cat(c)))
            .map(|(i, _)| i)
            .collect();

        let mut new_cat: Option<Option<&'static str>> = None;
        let mut select_toggle: Option<(&'static tweaks::Tweak, bool)> = None;
        let mut select_choice: Option<(&'static tweaks::Tweak, u32)> = None;
        let mut force_apply: Option<(&'static tweaks::Tweak, bool)> = None;
        let mut apply_clicked = false;
        let mut reset_clicked = false;
        let mut copy_text: Option<String> = None;
        let mut collapse_toggle: Option<&'static str> = None;
        let mut detail_toggle: Option<&'static str> = None;

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(TWEAK_CAT_GAP, 0.0);

            // --- левая колонка: список категорий и кнопка «Применить» внизу ---
            ui.allocate_ui_with_layout(
                Vec2::new(TWEAK_CAT_W, avail_h),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(TWEAK_CAT_W);
                    ui.set_height(avail_h);
                    card(ui, card_frame_pad(10.0), |ui| {
                        ui.set_min_width(TWEAK_CAT_W - 20.0);
                        ui.set_min_height(avail_h - 20.0);
                        ui.spacing_mut().item_spacing.y = 2.0;

                        let all = widgets::category_item(
                            ui,
                            regular::LIST_CHECKS,
                            "Все твики",
                            self.tweak_rows.len(),
                            selected_cat.is_none(),
                        );
                        if all.clicked() || all.changed() {
                            new_cat = Some(None);
                        }
                        ui.add_space(6.0);

                        for (cat, icon) in &cats {
                            let count = if *cat == POWER_CAT {
                                self.power.schemes.len()
                            } else {
                                self.tweak_rows
                                    .iter()
                                    .filter(|r| r.t.in_cat(cat))
                                    .count()
                            };
                            let resp = widgets::category_item(
                                ui,
                                icon,
                                cat,
                                count,
                                selected_cat == Some(*cat),
                            );
                            if resp.clicked() || resp.changed() {
                                new_cat = Some(Some(*cat));
                            }
                        }

                        // Кнопка «Применить» прижата к низу панели категорий.
                        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                            let can_apply = pending_count > 0 && !job_active;
                            let text = if pending_count > 0 {
                                format!("{}  Применить · {}", regular::LIGHTNING, pending_count)
                            } else {
                                format!("{}  Применить", regular::LIGHTNING)
                            };
                            let btn = egui::Button::new(
                                RichText::new(text)
                                    .font(font_bold(13.5))
                                    .color(Color32::WHITE),
                            )
                            .fill(ACCENT)
                            .stroke(Stroke::new(1.0, ACCENT_LIGHT))
                            .corner_radius(CornerRadius::same(10));
                            let clicked = ui
                                .add_enabled_ui(can_apply, |ui| {
                                    ui.add_sized([ui.available_width(), 38.0], btn).clicked()
                                })
                                .inner;
                            if clicked {
                                apply_clicked = true;
                            }
                            if pending_count > 0 {
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    if !job_active && force_pill(ui, "Сбросить выбор").clicked() {
                                        reset_clicked = true;
                                    }
                                    ui.label(
                                        RichText::new(format!("Изменений: {}", pending_count))
                                            .size(11.5)
                                            .color(YELLOW),
                                    );
                                });
                            }
                        });
                    });
                },
            );

            // --- правая колонка: заголовок категории и карточки твиков ---
            ui.allocate_ui_with_layout(
                Vec2::new(right_w, avail_h),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(right_w);
                    ui.set_height(avail_h);

                    // Единая шапка категории: иконка, название и счётчик включённых.
                    let (title, icon) = match selected_cat {
                        Some(c) => TWEAK_CATS
                            .iter()
                            .find(|(name, _)| *name == c)
                            .copied()
                            .unwrap_or(("Твики", regular::SLIDERS_HORIZONTAL)),
                        None => ("Все твики", regular::LIST_CHECKS),
                    };
                    let enabled = visible
                        .iter()
                        .filter(|&&i| self.tweak_rows[i].on == Some(true))
                        .count();

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 9.0;
                        let (irect, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                        ui.painter().rect_filled(
                            irect,
                            CornerRadius::same(9),
                            tint(ACCENT, 30),
                        );
                        ui.painter().text(
                            irect.center(),
                            Align2::CENTER_CENTER,
                            icon,
                            widgets::icon_font(16.0),
                            ACCENT_LIGHT,
                        );
                        ui.label(RichText::new(title).font(font_bold(16.0)).color(TEXT));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let summary = if is_power {
                                if self.power.schemes.is_empty() && self.power.loading {
                                    "Загрузка…".to_string()
                                } else {
                                    format!("Схем: {}", self.power.schemes.len())
                                }
                            } else {
                                format!("Включено {} из {}", enabled, visible.len())
                            };
                            ui.label(RichText::new(summary).size(12.0).color(MUTED));
                        });
                    });
                    ui.add_space(10.0);

                    if is_power {
                        // «Электропитание» — отдельная панель схем, а не карточки твиков.
                        self.power_panel(ui);
                    } else {
                    // В подробных категориях («Базовое», «Кастомизация») — карточки
                    // в едином стиле (без блоков «РЕКОМЕНДАЦИЯ»), в остальных — компактные.
                    // У каждой категории своя позиция прокрутки: при переключении
                    // новая категория открывается сверху, а прежняя помнит своё место.
                    ScrollArea::vertical()
                        .id_salt(("tweaks_scroll", selected_cat.unwrap_or("Все твики")))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for &i in &visible {
                                let t = self.tweak_rows[i].t;
                                let on = self.tweak_rows[i].on;
                                let pending = self.pending_tweaks.get(t.title).copied();
                                if rich {
                                    let groups: &[(&str, &str)] = match selected_cat {
                                        Some("Базовое") => BASIC_GROUPS,
                                        Some("Кастомизация") => CUSTOM_GROUPS,
                                        Some("Приватность") => PRIVACY_GROUPS,
                                        Some("Безопасность") => SECURITY_GROUPS,
                                        Some("Разное") => MISC_GROUPS,
                                        Some("Задачи") => TASK_GROUPS,
                                        _ => &[],
                                    };
                                    if let Some((heading, _)) =
                                        groups.iter().find(|(_, first)| *first == t.title)
                                    {
                                        if i != visible[0] {
                                            ui.add_space(4.0);
                                        }
                                        group_heading(ui, heading);
                                        ui.add_space(4.0);
                                    }
                                    let collapsed = !self.basic_expanded.contains(t.title);
                                    let detail_open = self.basic_detail_open.contains(t.title);
                                    match basic_tweak_card(
                                        ui, t, on, pending, collapsed, detail_open,
                                    ) {
                                        Some(CardAction::Select(state)) => {
                                            select_toggle = Some((t, state))
                                        }
                                        Some(CardAction::Force(state)) => {
                                            force_apply = Some((t, state))
                                        }
                                        Some(CardAction::SelectChoice(v)) => {
                                            select_choice = Some((t, v))
                                        }
                                        Some(CardAction::ToggleCollapse) => {
                                            collapse_toggle = Some(t.title)
                                        }
                                        Some(CardAction::ToggleDetail) => {
                                            detail_toggle = Some(t.title)
                                        }
                                        Some(CardAction::CopyInfo) => {
                                            let mut text = format!("{}\n\n{}", t.title, t.desc);
                                            if !t.detail.is_empty() {
                                                text.push_str("\n\n");
                                                text.push_str(t.detail);
                                            }
                                            copy_text = Some(text);
                                        }
                                        None => {}
                                    }
                                    ui.add_space(10.0);
                                } else {
                                    if let Some(new_state) = compact_tweak_card(
                                        ui,
                                        t,
                                        on,
                                        pending,
                                        selected_cat.is_none(),
                                    ) {
                                        match t.kind {
                                            tweaks::TweakKind::Choice {
                                                options, default, ..
                                            } => {
                                                let target = if new_state {
                                                    options
                                                        .iter()
                                                        .map(|o| o.value)
                                                        .find(|v| *v != default)
                                                        .unwrap_or(default)
                                                } else {
                                                    default
                                                };
                                                select_choice = Some((t, target));
                                            }
                                            tweaks::TweakKind::Toggle => {
                                                select_toggle = Some((t, new_state))
                                            }
                                        }
                                    }
                                    ui.add_space(10.0);
                                }
                            }
                        });
                    }
                },
            );
        });
        if let Some(cat) = new_cat {
            self.tweak_cat = cat;
            if cat == Some(POWER_CAT)
                && self.power.schemes.is_empty()
                && !self.power.loading
                && self.power.load_error.is_none()
            {
                self.spawn_power_schemes();
            }
        }
        if let Some(title) = collapse_toggle {
            if !self.basic_expanded.remove(title) {
                self.basic_expanded.insert(title);
            }
        }
        if let Some(title) = detail_toggle {
            if !self.basic_detail_open.remove(title) {
                self.basic_detail_open.insert(title);
            }
        }
        if let Some(text) = copy_text {
            ui.ctx().copy_text(text);
            self.set_toast("Описание скопировано в буфер обмена", false);
        }
        if job_active {
            // Пока открыто окно применения, выбор твиков не меняем.
            return;
        }
        if reset_clicked {
            self.pending_tweaks.clear();
        }
        if let Some((t, desired)) = select_toggle {
            let actual = self
                .tweak_rows
                .iter()
                .find(|r| r.t.title == t.title)
                .and_then(|r| r.on);
            if actual == Some(desired) {
                self.pending_tweaks.remove(t.title);
            } else {
                self.pending_tweaks
                    .insert(t.title, PendingChange::Toggle(desired));
            }
        }
        if let Some((t, value)) = select_choice {
            let actual = match t.kind {
                tweaks::TweakKind::Choice { read, .. } => read(),
                tweaks::TweakKind::Toggle => value,
            };
            if value == actual {
                self.pending_tweaks.remove(t.title);
            } else {
                self.pending_tweaks
                    .insert(t.title, PendingChange::Choice(value));
            }
        }
        if let Some((t, state)) = force_apply {
            // Принудительные кнопки применяются сразу, минуя очередь и без точки восстановления.
            self.pending_tweaks.remove(t.title);
            self.start_apply_job(vec![(t, PendingChange::Toggle(state))], false);
        } else if apply_clicked {
            let jobs: Vec<(&'static tweaks::Tweak, PendingChange)> = self
                .tweak_rows
                .iter()
                .filter_map(|r| self.pending_tweaks.get(r.t.title).map(|c| (r.t, *c)))
                .collect();
            self.start_apply_job(jobs, true);
        }
    }

    // ---------- Диспетчер ----------

    fn dispatcher_page(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let proc_active = self.dispatcher_tab == DispatcherTab::Processes;
            let proc_resp = dispatcher_tab_pill(
                ui,
                regular::PULSE,
                "Процессы",
                Some(self.procs.len()),
                proc_active,
            );
            if proc_resp.clicked() || proc_resp.changed() {
                self.dispatcher_tab = DispatcherTab::Processes;
            }
            let svc_active = self.dispatcher_tab == DispatcherTab::Services;
            let svc_resp = dispatcher_tab_pill(
                ui,
                regular::GEAR,
                "Службы",
                Some(self.services.len()),
                svc_active,
            );
            if svc_resp.clicked() || svc_resp.changed() {
                self.dispatcher_tab = DispatcherTab::Services;
                if !self.svc_busy {
                    self.svc_busy = true;
                    self.spawn_services();
                }
            }
            let auto_services = self.services.iter().filter(|s| s.start == "Auto").count();
            let startup_active = self.dispatcher_tab == DispatcherTab::Startup;
            let startup_resp = dispatcher_tab_pill(
                ui,
                regular::ROCKET,
                "Автозагрузка",
                Some(self.startup.len() + auto_services),
                startup_active,
            );
            if startup_resp.clicked() || startup_resp.changed() {
                self.dispatcher_tab = DispatcherTab::Startup;
                if !self.startup_busy {
                    self.startup_busy = true;
                    self.spawn_startup();
                }
                if !self.svc_busy {
                    self.svc_busy = true;
                    self.spawn_services();
                }
            }
        });
        ui.add_space(10.0);
        match self.dispatcher_tab {
            DispatcherTab::Processes => self.processes_page(ui),
            DispatcherTab::Services => self.services_page(ui),
            DispatcherTab::Startup => self.startup_page(ui),
        }
    }

    // ---------- Процессы ----------

    fn processes_page(&mut self, ui: &mut Ui) {
        let mut refresh_clicked = false;
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.proc_search)
                    .hint_text("Поиск по имени или PID…")
                    .desired_width(250.0),
            );
            if ui.button("Обновить").clicked() {
                refresh_clicked = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let sel = self.proc_selected;
                let found = sel.and_then(|pid| self.procs.iter().find(|p| p.pid == pid));
                if let Some(p) = found {
                    let danger = egui::Button::new(
                        RichText::new("Завершить процесс").size(13.5).color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(170, 52, 64));
                    if ui.add(danger).clicked() {
                        self.confirm_kill = Some((p.pid, p.name.clone()));
                    }
                }
                let total_ram: f32 = self.procs.iter().map(|p| p.ws_mb).sum();
                ui.label(
                    RichText::new(format!(
                        "Процессов: {}  ·  Σ RAM: {:.0} МБ",
                        self.procs.len(),
                        total_ram
                    ))
                    .size(12.5)
                    .color(MUTED),
                );
            });
        });
        if refresh_clicked {
            self.proc_busy = true;
            self.spawn_processes();
            self.spawn_system(false);
        }
        ui.add_space(8.0);

        let q = self.proc_search.trim().to_lowercase();
        let filtered: Vec<&sys::ProcInfo> = self
            .procs
            .iter()
            .filter(|p| {
                q.is_empty()
                    || p.name.to_lowercase().contains(&q)
                    || p.pid.to_string().contains(&q)
            })
            .collect();
        let mut rows: Vec<Vec<(String, Option<Color32>)>> = Vec::with_capacity(filtered.len());
        let mut pids: Vec<u32> = Vec::with_capacity(filtered.len());
        for p in &filtered {
            pids.push(p.pid);
            let ram_col = if p.ws_mb >= 300.0 { Some(YELLOW) } else { None };
            let cpu_col = if p.cpu_pct >= 15.0 { Some(YELLOW) } else { None };
            rows.push(vec![
                (p.name.clone(), Some(TEXT)),
                (p.pid.to_string(), Some(MUTED)),
                (format!("{:.1}", p.ws_mb), ram_col),
                (format!("{:.1}", p.cpu_pct), cpu_col),
                (p.threads.to_string(), Some(MUTED)),
                (p.path.clone(), Some(MUTED)),
            ]);
        }
        let selected_idx = self
            .proc_selected
            .and_then(|pid| pids.iter().position(|&x| x == pid));
        let cols: [(&str, f32, bool); 6] = [
            ("Имя", 205.0, false),
            ("PID", 62.0, true),
            ("RAM, МБ", 88.0, true),
            ("ЦП, %", 76.0, true),
            ("Потоки", 68.0, true),
            ("Путь", 120.0, false),
        ];
        if let Some(i) = draw_table(ui, &cols, &rows, selected_idx) {
            self.proc_selected = Some(pids[i]);
        }
    }

    // ---------- Службы ----------

    fn services_page(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.svc_search)
                    .hint_text("Поиск службы…")
                    .desired_width(230.0),
            );
            for (val, label) in [
                (0u8, "Все"),
                (1, "Работают"),
                (2, "Остановлены"),
                (3, "Отключены"),
            ] {
                if ui.selectable_label(self.svc_filter == val, label).clicked() {
                    self.svc_filter = val;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.svc_busy {
                    ui.spinner();
                    ui.label(RichText::new("Загрузка служб…").size(12.5).color(MUTED));
                } else {
                    let running = self.services.iter().filter(|s| s.state == "Running").count();
                    ui.label(
                        RichText::new(format!("Работает {} из {}", running, self.services.len()))
                            .size(12.5)
                            .color(MUTED),
                    );
                }
            });
        });
        ui.add_space(8.0);

        // панель действий для выбранной службы
        let selected_svc = self.svc_selected.clone();
        if let Some(sel) = selected_svc {
            if let Some(svc) = self.services.iter().find(|s| s.name == sel).cloned() {
                card(ui, card_slim(), |ui| {
                        ui.horizontal(|ui| {
                            let bw = 420.0;
                            let tw = (ui.available_width() - bw).max(120.0);
                            ui.allocate_ui_with_layout(
                                Vec2::new(tw, 40.0),
                                Layout::top_down(Align::LEFT),
                                |ui| {
                                    ui.set_width(tw);
                                    ui.label(RichText::new(&svc.display).font(font_bold(14.5)).color(TEXT));
                                    ui.label(
                                        RichText::new(format!(
                                            "{}  ·  {}",
                                            svc.name,
                                            truncate_chars(&svc.path, 60)
                                        ))
                                        .size(11.5)
                                        .color(MUTED),
                                    );
                                },
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let busy = self.svc_action_busy;
                                let mut act: Option<SvcAction> = None;
                                ui.add_enabled_ui(!busy, |ui| {
                                    if ui.button("Отключить").clicked() {
                                        act = Some(SvcAction::StartDisabled);
                                    }
                                    if ui.button("Вручную").clicked() {
                                        act = Some(SvcAction::StartManual);
                                    }
                                    if ui.button("Авто").clicked() {
                                        act = Some(SvcAction::StartAuto);
                                    }
                                    if svc.state == "Running" {
                                        if ui.button("Остановить").clicked() {
                                            act = Some(SvcAction::Stop);
                                        }
                                    } else if ui.button("Запустить").clicked() {
                                        act = Some(SvcAction::Start);
                                    }
                                });
                                if let Some(a) = act {
                                    self.spawn_service_action(svc.name.clone(), a);
                                    self.svc_action_busy = true;
                                }
                            });
                        });
                    });
                ui.add_space(8.0);
            }
        }

        let q = self.svc_search.trim().to_lowercase();
        let filtered: Vec<&SvcInfo> = self
            .services
            .iter()
            .filter(|s| {
                let ok_q = q.is_empty()
                    || s.name.to_lowercase().contains(&q)
                    || s.display.to_lowercase().contains(&q);
                let ok_f = match self.svc_filter {
                    1 => s.state == "Running",
                    2 => s.state == "Stopped",
                    3 => s.start == "Disabled",
                    _ => true,
                };
                ok_q && ok_f
            })
            .collect();
        let mut rows: Vec<Vec<(String, Option<Color32>)>> = Vec::with_capacity(filtered.len());
        for s in &filtered {
            let (st_txt, st_col) = match s.state.as_str() {
                "Running" => ("Работает", GREEN),
                "Stopped" => ("Остановлена", MUTED),
                other => (other, TEXT),
            };
            let (start_txt, start_col) = match s.start.as_str() {
                "Auto" => ("Авто", CYAN),
                "Manual" => ("Вручную", MUTED),
                "Disabled" => ("Отключена", RED),
                "Boot" => ("Загрузка", YELLOW),
                "System" => ("Система", YELLOW),
                other => (other, TEXT),
            };
            rows.push(vec![
                (s.name.clone(), Some(TEXT)),
                (s.display.clone(), Some(TEXT)),
                (st_txt.to_string(), Some(st_col)),
                (start_txt.to_string(), Some(start_col)),
            ]);
        }
        let selected_idx = self
            .svc_selected
            .as_ref()
            .and_then(|name| filtered.iter().position(|s| &s.name == name));
        let cols: [(&str, f32, bool); 4] = [
            ("Имя", 205.0, false),
            ("Отображаемое имя", 310.0, false),
            ("Состояние", 110.0, false),
            ("Запуск", 100.0, false),
        ];
        if let Some(i) = draw_table(ui, &cols, &rows, selected_idx) {
            self.svc_selected = Some(filtered[i].name.clone());
        }
    }

    // ---------- Автозагрузка (подвкладка «Диспетчера») ----------

    fn startup_page(&mut self, ui: &mut Ui) {
        let auto_services: Vec<&SvcInfo> = self
            .services
            .iter()
            .filter(|s| s.start == "Auto")
            .collect();
        let program_items: Vec<&StartupItem> = self.startup.iter().filter(|i| !i.is_task()).collect();
        let task_items: Vec<&StartupItem> = self.startup.iter().filter(|i| i.is_task()).collect();
        let total = program_items.len() + task_items.len() + auto_services.len();

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("Автозапуск с Windows: {} элем.", total))
                    .size(12.5)
                    .color(MUTED),
            );
            if self.startup_busy || self.svc_busy {
                ui.spinner();
            }
        });
        ui.add_space(8.0);

        let mut remove: Option<StartupItem> = None;
        let mut disable_service: Option<String> = None;

        ScrollArea::vertical()
            .id_salt("startup_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // 1. Реестр (Run, RunOnce, политики) и папки автозагрузки.
                group_heading(ui, &format!("Программы и ярлыки · {}", program_items.len()));
                ui.add_space(4.0);
                if program_items.is_empty() {
                    ui.label(
                        RichText::new("Записей в реестре и папках автозагрузки нет")
                            .size(12.5)
                            .color(MUTED),
                    );
                    ui.add_space(4.0);
                }
                for item in &program_items {
                    let mut clicked = false;
                    card(ui, card_slim(), |ui| {
                        ui.horizontal(|ui| {
                            let bw = 110.0;
                            let cw = (ui.available_width() - bw).max(150.0);
                            ui.allocate_ui_with_layout(
                                Vec2::new(cw, 56.0),
                                Layout::top_down(Align::LEFT),
                                |ui| {
                                    ui.set_width(cw);
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&item.name)
                                                .font(font_bold(14.5))
                                                .color(TEXT),
                                        )
                                        .truncate(),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(truncate_chars(&item.cmd, 120))
                                                .size(12.0)
                                                .color(MUTED),
                                        )
                                        .truncate(),
                                    );
                                    ui.label(RichText::new(&item.location).size(10.5).color(CYAN));
                                },
                            );
                            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                                let btn = egui::Button::new(
                                    RichText::new("Убрать").size(12.5).color(RED),
                                )
                                .fill(Color32::from_rgb(46, 28, 36))
                                .stroke(Stroke::new(1.0, Color32::from_rgb(80, 40, 52)));
                                if ui.add(btn).clicked() {
                                    clicked = true;
                                }
                            });
                        });
                    });
                    if clicked {
                        remove = Some((*item).clone());
                    }
                    ui.add_space(8.0);
                }

                // 2. Задачи планировщика с триггерами входа / загрузки.
                ui.add_space(4.0);
                group_heading(ui, &format!("Планировщик задач · {}", task_items.len()));
                ui.add_space(4.0);
                if task_items.is_empty() {
                    ui.label(
                        RichText::new("Задач с автозапуском при входе или загрузке нет")
                            .size(12.5)
                            .color(MUTED),
                    );
                    ui.add_space(4.0);
                }
                for item in &task_items {
                    let mut clicked = false;
                    let full_path = match &item.source {
                        StartupSource::ScheduledTask { path } => path.as_str(),
                        _ => "",
                    };
                    card(ui, card_slim(), |ui| {
                        ui.horizontal(|ui| {
                            let bw = 110.0;
                            let cw = (ui.available_width() - bw).max(150.0);
                            ui.allocate_ui_with_layout(
                                Vec2::new(cw, 56.0),
                                Layout::top_down(Align::LEFT),
                                |ui| {
                                    ui.set_width(cw);
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    let name_resp = ui.add(
                                        egui::Label::new(
                                            RichText::new(&item.name)
                                                .font(font_bold(14.5))
                                                .color(TEXT),
                                        )
                                        .truncate(),
                                    );
                                    if !full_path.is_empty() {
                                        name_resp.on_hover_text(full_path);
                                    }
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(truncate_chars(&item.cmd, 120))
                                                .size(12.0)
                                                .color(MUTED),
                                        )
                                        .truncate(),
                                    );
                                    ui.label(RichText::new(&item.location).size(10.5).color(CYAN));
                                },
                            );
                            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                                let btn = egui::Button::new(
                                    RichText::new("Отключить").size(12.5).color(RED),
                                )
                                .fill(Color32::from_rgb(46, 28, 36))
                                .stroke(Stroke::new(1.0, Color32::from_rgb(80, 40, 52)));
                                if ui.add(btn).clicked() {
                                    clicked = true;
                                }
                            });
                        });
                    });
                    if clicked {
                        remove = Some((*item).clone());
                    }
                    ui.add_space(8.0);
                }

                // 3. Службы с типом запуска «Авто».
                ui.add_space(4.0);
                group_heading(ui, &format!("Службы с автозапуском · {}", auto_services.len()));
                ui.add_space(4.0);
                if auto_services.is_empty() {
                    ui.label(
                        RichText::new("Служб с автоматическим запуском нет")
                            .size(12.5)
                            .color(MUTED),
                    );
                    ui.add_space(4.0);
                }
                for svc in &auto_services {
                    let mut clicked = false;
                    card(ui, card_slim(), |ui| {
                        ui.horizontal(|ui| {
                            let bw = 110.0;
                            let cw = (ui.available_width() - bw).max(150.0);
                            ui.allocate_ui_with_layout(
                                Vec2::new(cw, 56.0),
                                Layout::top_down(Align::LEFT),
                                |ui| {
                                    ui.set_width(cw);
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&svc.display)
                                                .font(font_bold(14.5))
                                                .color(TEXT),
                                        )
                                        .truncate(),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(truncate_chars(
                                                &format!("{}  ·  {}", svc.name, svc.path),
                                                120,
                                            ))
                                            .size(12.0)
                                            .color(MUTED),
                                        )
                                        .truncate(),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "Служба · {}",
                                            if svc.state == "Running" {
                                                "работает"
                                            } else {
                                                "остановлена"
                                            }
                                        ))
                                        .size(10.5)
                                        .color(CYAN),
                                    );
                                },
                            );
                            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                                let btn = egui::Button::new(
                                    RichText::new("Отключить").size(12.5).color(RED),
                                )
                                .fill(Color32::from_rgb(46, 28, 36))
                                .stroke(Stroke::new(1.0, Color32::from_rgb(80, 40, 52)));
                                if ui.add(btn).clicked() {
                                    clicked = true;
                                }
                            });
                        });
                    });
                    if clicked {
                        disable_service = Some(svc.name.clone());
                    }
                    ui.add_space(8.0);
                }
            });

        if let Some(it) = remove {
            let tx = self.tx.clone();
            thread::spawn(move || {
                let r = sys::delete_startup(&it);
                let _ = tx.send(Msg::Action(r));
            });
        }
        if let Some(name) = disable_service {
            self.svc_action_busy = true;
            self.spawn_service_action(name, SvcAction::StartDisabled);
        }
    }

    // ---------- Инструменты ----------

    fn tools_page(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let cleanup_active = self.tools_tab == ToolsTab::Cleanup;
            let r1 = dispatcher_tab_pill(ui, regular::BROOM, "Очистка", None, cleanup_active);
            if r1.clicked() || r1.changed() {
                self.tools_tab = ToolsTab::Cleanup;
            }
            let un_active = self.tools_tab == ToolsTab::Uninstall;
            let r2 = dispatcher_tab_pill(
                ui,
                regular::TRASH,
                "Выпиливание",
                Some(self.apps.len()),
                un_active,
            );
            if r2.clicked() || r2.changed() {
                self.tools_tab = ToolsTab::Uninstall;
                if !self.apps_busy {
                    self.apps_busy = true;
                    self.spawn_apps();
                }
            }
        });
        ui.add_space(10.0);
        match self.tools_tab {
            ToolsTab::Cleanup => self.tools_cleanup_page(ui),
            ToolsTab::Uninstall => self.uninstall_page(ui),
        }
    }

    /// Подвкладка «Выпиливание»: все приложения, разделённые на системные и обычные.
    fn uninstall_page(&mut self, ui: &mut Ui) {
        let sys_count = self.apps.iter().filter(|a| a.system).count();
        let normal_count = self.apps.len() - sys_count;

        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.app_search)
                    .hint_text("Поиск приложения…")
                    .desired_width(260.0),
            );
            let btn = egui::Button::new(
                RichText::new(format!("{}  Обновить", regular::ARROWS_CLOCKWISE))
                    .size(13.0)
                    .color(TEXT),
            )
            .fill(CARD)
            .stroke(Stroke::new(1.0, LINE))
            .corner_radius(CornerRadius::same(9));
            if ui.add_enabled(!self.apps_busy, btn).clicked() {
                self.apps_busy = true;
                self.spawn_apps();
            }
            if self.apps_busy {
                ui.spinner();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let txt = if let Some(name) = &self.uninstall_busy {
                    format!("Удаляется: {}…", name)
                } else {
                    format!("Системных: {} · Обычных: {}", sys_count, normal_count)
                };
                ui.label(RichText::new(txt).size(12.0).color(MUTED));
            });
        });
        ui.add_space(8.0);

        let q = self.app_search.trim().to_lowercase();
        let matches = |a: &AppEntry| {
            q.is_empty()
                || a.name.to_lowercase().contains(&q)
                || a.publisher.to_lowercase().contains(&q)
        };
        let system_apps: Vec<AppEntry> = self
            .apps
            .iter()
            .filter(|a| a.system && matches(a))
            .cloned()
            .collect();
        let normal_apps: Vec<AppEntry> = self
            .apps
            .iter()
            .filter(|a| !a.system && matches(a))
            .cloned()
            .collect();
        let busy = self.uninstall_busy.is_some();
        let mut to_remove: Option<AppEntry> = None;

        ScrollArea::vertical()
            .id_salt("uninstall_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.apps_busy && self.apps.is_empty() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            RichText::new("Собираем список приложений…")
                                .size(12.5)
                                .color(MUTED),
                        );
                    });
                    ui.add_space(6.0);
                }

                group_heading(ui, &format!("Системные приложения · {}", system_apps.len()));
                ui.add_space(4.0);
                if system_apps.is_empty() {
                    ui.label(
                        RichText::new("Встроенных приложений Windows не найдено")
                            .size(12.0)
                            .color(MUTED),
                    );
                    ui.add_space(4.0);
                }
                for app in &system_apps {
                    if uninstall_app_card(ui, app, busy) {
                        to_remove = Some(app.clone());
                    }
                    ui.add_space(8.0);
                }

                ui.add_space(6.0);
                group_heading(ui, &format!("Обычные приложения · {}", normal_apps.len()));
                ui.add_space(4.0);
                if normal_apps.is_empty() {
                    ui.label(
                        RichText::new("Обычных приложений не найдено")
                            .size(12.0)
                            .color(MUTED),
                    );
                    ui.add_space(4.0);
                }
                for app in &normal_apps {
                    if uninstall_app_card(ui, app, busy) {
                        to_remove = Some(app.clone());
                    }
                    ui.add_space(8.0);
                }
            });

        if let Some(app) = to_remove {
            self.confirm_uninstall = Some(app);
        }
    }

    fn tools_cleanup_page(&mut self, ui: &mut Ui) {
        let scan = self.cleanup_scan.clone();
        let running = self.cleanup_running.clone();
        let busy = self.cleanup_busy || running.is_some();
        let mut rescan = false;
        let mut job: Option<(Vec<&'static str>, String)> = None;
        let mut toggle: Option<&'static str> = None;
        let expanded_set = &self.cleanup_expanded;

        ScrollArea::vertical()
            .id_salt("cleanup_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Верхняя строка: сколько всего найдено и общие действия.
                ui.horizontal(|ui| {
                    if let Some(name) = &running {
                        ui.spinner();
                        ui.label(
                            RichText::new(format!("Очистка: {}…", name))
                                .size(12.5)
                                .color(MUTED),
                        );
                    } else if self.cleanup_busy || scan.is_none() {
                        ui.spinner();
                        ui.label(
                            RichText::new("Сканируем кэши и временные файлы…")
                                .size(12.5)
                                .color(MUTED),
                        );
                    } else if let Some(s) = &scan {
                        let total: u64 = s.items.iter().map(|i| i.total_bytes).sum();
                        ui.label(RichText::new("Найдено к очистке:").size(12.5).color(MUTED));
                        ui.label(
                            RichText::new(cleanup::fmt_bytes(total))
                                .font(font_bold(15.0))
                                .color(CYAN),
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let all_ids: Vec<&'static str> =
                            cleanup::CATALOG.iter().map(|d| d.id).collect();
                        let can_all = !busy
                            && scan
                                .as_ref()
                                .is_some_and(|s| s.items.iter().any(|i| i.has_work()));
                        if cleanup_primary_button(
                            ui,
                            format!("{}  Очистить всё", regular::BROOM),
                            can_all,
                        )
                        .clicked()
                        {
                            job = Some((all_ids, "Вся очистка".to_string()));
                        }
                        ui.add_space(8.0);
                        let rescan_btn = egui::Button::new(
                            RichText::new(format!("{}  Сканировать", regular::ARROWS_CLOCKWISE))
                                .size(12.5)
                                .color(TEXT),
                        )
                        .fill(CARD)
                        .stroke(Stroke::new(1.0, LINE))
                        .corner_radius(CornerRadius::same(9));
                        if ui.add_enabled(!busy, rescan_btn).clicked() {
                            rescan = true;
                        }
                    });
                });
                ui.add_space(14.0);

                for group in cleanup::CLEANUP_GROUPS {
                    let defs: Vec<&'static cleanup::CleanupDef> = cleanup::CATALOG
                        .iter()
                        .filter(|d| d.group == group)
                        .collect();
                    let mut group_bytes = 0u64;
                    let mut group_has = false;
                    for d in &defs {
                        if let Some(st) = scan.as_ref().and_then(|s| s.item(d.id)) {
                            group_bytes += st.total_bytes;
                            group_has |= st.has_work();
                        }
                    }
                    let mut group_clicked = false;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let (bar, _) = ui.allocate_exact_size(Vec2::new(3.0, 14.0), Sense::hover());
                        ui.painter().rect_filled(bar, CornerRadius::same(2), ACCENT);
                        ui.label(RichText::new(group.title()).font(font_bold(14.5)).color(TEXT));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if cleanup_primary_button(
                                ui,
                                format!("{}  Очистить", regular::BROOM),
                                !busy && group_has,
                            )
                            .clicked()
                            {
                                group_clicked = true;
                            }
                            if group_bytes > 0 {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(cleanup::fmt_bytes(group_bytes))
                                        .size(12.0)
                                        .color(MUTED),
                                );
                            }
                        });
                    });
                    if group_clicked {
                        let ids: Vec<&'static str> = defs.iter().map(|d| d.id).collect();
                        job = Some((ids, format!("Группа «{}»", group.title())));
                    }
                    ui.add_space(6.0);
                    for def in defs {
                        let st = scan.as_ref().and_then(|s| s.item(def.id));
                        let collapsed = !expanded_set.contains(def.id);
                        match cleanup_card(ui, def, st, collapsed, busy) {
                            Some(CleanupCardAction::ToggleCollapse) => toggle = Some(def.id),
                            Some(CleanupCardAction::Clean) => {
                                job = Some((vec![def.id], format!("«{}»", def.title)));
                            }
                            None => {}
                        }
                        ui.add_space(8.0);
                    }
                    ui.add_space(10.0);
                }
            });

        if let Some(id) = toggle {
            if !self.cleanup_expanded.remove(id) {
                self.cleanup_expanded.insert(id);
            }
        }
        if rescan && !busy {
            self.cleanup_busy = true;
            self.spawn_cleanup_scan();
        }
        if let Some((ids, label)) = job {
            if !busy {
                self.cleanup_running = Some(label.clone());
                self.spawn_cleanup_job(ids, label);
            }
        }
    }

    // ---------- всплывающие сообщения и подтверждение ----------

    fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some((pid, name)) = self.confirm_kill.clone() else {
            return;
        };
        let mut close = false;
        egui::Window::new("Завершить процесс?")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("Завершить «{}» (PID {})?", name, pid))
                        .size(14.5)
                        .color(TEXT),
                );
                ui.label(
                    RichText::new("Несохранённые данные процесса будут потеряны.")
                        .size(12.0)
                        .color(MUTED),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("Отмена").clicked() {
                        close = true;
                    }
                    let danger = egui::Button::new(
                        RichText::new("Завершить").size(13.5).color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(170, 52, 64));
                    if ui.add(danger).clicked() {
                        let tx = self.tx.clone();
                        thread::spawn(move || {
                            let r = sys::kill_process(pid);
                            let _ = tx.send(Msg::Action(r));
                        });
                        close = true;
                    }
                });
            });
        if close {
            self.confirm_kill = None;
        }
    }

    /// Мини-окно применения изменений: точка восстановления, прогресс по твикам,
    /// итог и кнопки перезагрузки (если она нужна).
    fn apply_window(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.apply_job else {
            return;
        };
        let total = job.items.len();
        let finished_count = job.done_count + job.failed_count;
        let finished = job.finished;
        let reboot_needed = job.reboot_needed;
        let restore = job.restore.clone();
        let mut close = false;
        let mut reboot = false;

        egui::Window::new("Применение изменений")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(480.0);
                ui.add_space(4.0);
                let restoring = matches!(
                    restore,
                    Some(RestoreStatus::Pending) | Some(RestoreStatus::Running)
                );
                if !finished {
                    if restoring {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                RichText::new("Создание точки восстановления Windows…")
                                    .font(font_bold(13.5))
                                    .color(TEXT),
                            );
                        });
                    } else {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                RichText::new(format!(
                                    "Применяется {} из {}…",
                                    (finished_count + 1).min(total.max(1)),
                                    total
                                ))
                                .font(font_bold(13.5))
                                .color(TEXT),
                            );
                        });
                        ui.add_space(6.0);
                        let frac = if total > 0 {
                            finished_count as f32 / total as f32
                        } else {
                            0.0
                        };
                        progress_bar(ui, ui.available_width(), 6.0, frac, ACCENT);
                    }
                    ui.add_space(10.0);
                } else {
                    let (title, color) = if job.failed_count == 0 {
                        (
                            format!("Готово: применено {} из {}", job.done_count, total),
                            GREEN,
                        )
                    } else {
                        (
                            format!(
                                "Применено {} из {}, ошибок: {}",
                                job.done_count, total, job.failed_count
                            ),
                            YELLOW,
                        )
                    };
                    ui.label(RichText::new(title).font(font_bold(14.5)).color(color));
                    ui.add_space(8.0);
                }

                ScrollArea::vertical()
                    .id_salt("apply_log_scroll")
                    .max_height(300.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if let Some(r) = &restore {
                            ui.horizontal(|ui| {
                                ui.set_min_height(22.0);
                                match r {
                                    RestoreStatus::Pending | RestoreStatus::Running => {
                                        ui.spinner();
                                        ui.label(
                                            RichText::new("Точка восстановления Windows")
                                                .size(13.0)
                                                .color(TEXT),
                                        );
                                    }
                                    RestoreStatus::Done => {
                                        ui.label(
                                            RichText::new(regular::CHECK)
                                                .font(widgets::icon_font(14.0))
                                                .color(GREEN),
                                        );
                                        ui.label(
                                            RichText::new(
                                                "Точка восстановления Windows создана",
                                            )
                                            .size(13.0)
                                            .color(TEXT),
                                        );
                                    }
                                    RestoreStatus::Failed(_) => {
                                        ui.label(
                                            RichText::new(regular::WARNING)
                                                .font(widgets::icon_font(14.0))
                                                .color(YELLOW),
                                        );
                                        ui.label(
                                            RichText::new("Точка восстановления не создана")
                                                .size(13.0)
                                                .color(YELLOW),
                                        );
                                    }
                                }
                            });
                            if let RestoreStatus::Failed(e) = r {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "{} (твики будут применены без точки восстановления)",
                                            e
                                        ))
                                        .size(11.5)
                                        .color(MUTED),
                                    )
                                    .wrap(),
                                );
                            }
                            ui.add_space(4.0);
                            ui.separator();
                            ui.add_space(4.0);
                        }

                        for item in &job.items {
                            let action_text = apply_action_text(item.tweak, item.change);
                            ui.horizontal(|ui| {
                                ui.set_min_height(22.0);
                                match &item.status {
                                    ApplyStatus::Waiting => {
                                        ui.label(
                                            RichText::new(regular::CIRCLE)
                                                .font(widgets::icon_font(14.0))
                                                .color(MUTED),
                                        );
                                    }
                                    ApplyStatus::Running => {
                                        ui.spinner();
                                    }
                                    ApplyStatus::Done => {
                                        ui.label(
                                            RichText::new(regular::CHECK)
                                                .font(widgets::icon_font(14.0))
                                                .color(GREEN),
                                        );
                                    }
                                    ApplyStatus::Failed(_) => {
                                        ui.label(
                                            RichText::new(regular::X)
                                                .font(widgets::icon_font(14.0))
                                                .color(RED),
                                        );
                                    }
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(action_text).size(12.0).color(MUTED),
                                    );
                                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(item.tweak.title)
                                                    .size(13.0)
                                                    .color(TEXT),
                                            )
                                            .wrap(),
                                        );
                                    });
                                });
                            });
                            if let ApplyStatus::Failed(e) = &item.status {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("Ошибка: {}", e))
                                            .size(11.5)
                                            .color(RED),
                                    )
                                    .wrap(),
                                );
                            }
                            ui.add_space(4.0);
                        }
                    });

                if finished {
                    ui.add_space(10.0);
                    if reboot_needed {
                        ui.label(
                            RichText::new(
                                "Чтобы изменения вступили в силу, перезагрузите компьютер.",
                            )
                            .size(12.5)
                            .color(YELLOW),
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let reboot_btn = egui::Button::new(
                                RichText::new(format!("{}  Перезагрузить ПК", regular::POWER))
                                    .font(font_bold(13.0))
                                    .color(Color32::from_rgb(24, 22, 16)),
                            )
                            .fill(YELLOW)
                            .stroke(Stroke::new(1.0, Color32::from_rgb(253, 224, 71)))
                            .corner_radius(CornerRadius::same(8));
                            if ui.add(reboot_btn).clicked() {
                                reboot = true;
                            }
                            let later_btn = egui::Button::new(
                                RichText::new("Перезагрузить позже").size(13.0).color(TEXT),
                            )
                            .fill(Color32::from_rgb(30, 35, 50))
                            .stroke(Stroke::new(1.0, LINE))
                            .corner_radius(CornerRadius::same(8));
                            if ui.add(later_btn).clicked() {
                                close = true;
                            }
                        });
                    } else {
                        let ok_btn = egui::Button::new(
                            RichText::new("Готово")
                                .font(font_bold(13.0))
                                .color(Color32::WHITE),
                        )
                        .fill(ACCENT)
                        .stroke(Stroke::new(1.0, ACCENT_LIGHT))
                        .corner_radius(CornerRadius::same(8));
                        if ui.add(ok_btn).clicked() {
                            close = true;
                        }
                    }
                }
            });

        if reboot {
            // По решению пользователя перезагружаем сразу, без дополнительного подтверждения.
            self.apply_job = None;
            if let Err(e) = sys::reboot_pc() {
                self.set_toast(format!("Не удалось перезагрузить ПК: {}", e), true);
            }
        } else if close {
            self.apply_job = None;
        }
    }

    fn uninstall_confirm_window(&mut self, ctx: &egui::Context) {
        let Some(app) = self.confirm_uninstall.clone() else {
            return;
        };
        let mut close = false;
        let mut go = false;
        egui::Window::new("Выпилить приложение?")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("Выпилить «{}»?", app.name))
                        .size(14.5)
                        .color(TEXT),
                );
                let warn = if app.system {
                    "Встроенное приложение Windows будет удалено вместе с данными. Действие необратимо."
                } else {
                    "Сначала запустится штатный деинсталлятор, затем будут удалены остатки: папки, ярлыки, ключи реестра, службы и задачи. Действие необратимо."
                };
                ui.add(
                    egui::Label::new(RichText::new(warn).size(12.0).color(MUTED)).wrap(),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("Отмена").clicked() {
                        close = true;
                    }
                    let btn = egui::Button::new(
                        RichText::new(format!("{}  Выпилить", regular::TRASH))
                            .font(font_bold(13.0))
                            .color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(170, 52, 64))
                    .corner_radius(CornerRadius::same(8));
                    if ui.add(btn).clicked() {
                        go = true;
                        close = true;
                    }
                });
            });
        if go {
            self.uninstall_busy = Some(app.name.clone());
            self.set_toast(format!("Выпиливание «{}»…", app.name), false);
            let tx = self.tx.clone();
            thread::spawn(move || {
                let report = uninstall::remove_app(&app);
                let _ = tx.send(Msg::UninstallDone(report));
            });
        }
        if close {
            self.confirm_uninstall = None;
        }
    }

    fn uninstall_report_window(&mut self, ctx: &egui::Context) {
        let Some(report) = self.uninstall_report.clone() else {
            return;
        };
        let mut close = false;
        egui::Window::new("Результат выпиливания")
            .collapsible(false)
            .resizable(true)
            .default_width(580.0)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!(
                        "{}: {}",
                        report.app,
                        if report.success {
                            "удалено"
                        } else {
                            "не удалено"
                        }
                    ))
                    .font(font_bold(14.5))
                    .color(if report.success { GREEN } else { RED }),
                );
                ui.add_space(6.0);
                ScrollArea::vertical()
                    .id_salt("uninstall_report_scroll")
                    .max_height(300.0)
                    .show(ui, |ui| {
                        for line in &report.lines {
                            ui.add(
                                egui::Label::new(RichText::new(line).size(12.0).color(TEXT))
                                    .wrap(),
                            );
                        }
                    });
                ui.add_space(8.0);
                if ui.button("Закрыть").clicked() {
                    close = true;
                }
            });
        if close {
            self.uninstall_report = None;
        }
    }

    /// Окно «Обновления MyBoost»: проверка, описание релиза, загрузка и установка.
    fn update_window(&mut self, ctx: &egui::Context) {
        if !self.update.dialog_open {
            return;
        }
        let mut do_check = false;
        let mut do_download = false;
        let mut do_install_ready = false;
        let mut do_close = false;
        let mut open_url: Option<String> = None;

        {
            let st = &self.update;
            egui::Window::new("Обновления MyBoost")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(500.0);
                    ui.add_space(2.0);
                    // Шапка: текущая версия.
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(regular::ROCKET_LAUNCH)
                                .font(widgets::icon_font(20.0))
                                .color(ACCENT_LIGHT),
                        );
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(format!("MyBoost {}", update::CURRENT_VERSION))
                                    .font(font_bold(15.0))
                                    .color(TEXT),
                            );
                            ui.label(
                                RichText::new("Обновления загружаются с GitHub Releases")
                                    .size(11.5)
                                    .color(MUTED),
                            );
                        });
                    });
                    ui.add_space(10.0);
                    ui.separator();
                    ui.add_space(8.0);

                    match &st.result {
                        Some(update::CheckResult::Available(info)) => {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(regular::DOWNLOAD_SIMPLE)
                                        .font(widgets::icon_font(18.0))
                                        .color(ACCENT_LIGHT),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "Доступно обновление {}",
                                        info.version
                                    ))
                                    .font(font_bold(15.0))
                                    .color(ACCENT_LIGHT),
                                );
                            });
                            let size_text = if info.asset_size > 0 {
                                format!(" · {}", cleanup::fmt_bytes(info.asset_size))
                            } else {
                                String::new()
                            };
                            ui.label(
                                RichText::new(format!(
                                    "У вас {} → новая версия {}{}",
                                    update::CURRENT_VERSION,
                                    info.version,
                                    size_text
                                ))
                                .size(12.0)
                                .color(MUTED),
                            );
                            ui.add_space(8.0);

                            if info.asset_url.is_empty() {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "В релизе {} не найден файл {} — его можно скачать вручную на GitHub.",
                                            info.tag,
                                            update::ASSET_NAME
                                        ))
                                        .size(12.5)
                                        .color(YELLOW),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(6.0);
                            } else if st.downloading {
                                let frac = if st.total > 0 {
                                    (st.downloaded as f32 / st.total as f32).clamp(0.0, 1.0)
                                } else {
                                    0.0
                                };
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    let text = if st.total > 0 {
                                        format!(
                                            "Загрузка… {} из {} ({}%)",
                                            cleanup::fmt_bytes(st.downloaded),
                                            cleanup::fmt_bytes(st.total),
                                            (frac * 100.0).round() as u32
                                        )
                                    } else {
                                        format!(
                                            "Загрузка… {}",
                                            cleanup::fmt_bytes(st.downloaded)
                                        )
                                    };
                                    ui.label(
                                        RichText::new(text).font(font_bold(12.5)).color(TEXT),
                                    );
                                });
                                ui.add_space(6.0);
                                progress_bar(ui, ui.available_width(), 6.0, frac, ACCENT);
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(
                                        "После загрузки приложение установит обновление и перезапустится.",
                                    )
                                    .size(11.5)
                                    .color(MUTED),
                                );
                            } else if st.downloaded_path.is_some() {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(regular::CHECK)
                                            .font(widgets::icon_font(14.0))
                                            .color(GREEN),
                                    );
                                    ui.label(
                                        RichText::new(
                                            "Обновление скачано и готово к установке",
                                        )
                                        .size(12.5)
                                        .color(TEXT),
                                    );
                                });
                            }
                            ui.add_space(8.0);

                            if !info.notes.is_empty() {
                                section_title(ui, regular::NOTE_PENCIL, "Что нового");
                                ui.add_space(4.0);
                                Frame::new()
                                    .fill(CARD)
                                    .stroke(Stroke::new(1.0, LINE))
                                    .corner_radius(CornerRadius::same(10))
                                    .inner_margin(Margin::same(12))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ScrollArea::vertical()
                                            .id_salt("update_notes_scroll")
                                            .max_height(200.0)
                                            .auto_shrink([false, true])
                                            .show(ui, |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&info.notes)
                                                            .size(12.5)
                                                            .color(TEXT),
                                                    )
                                                    .wrap(),
                                                );
                                            });
                                    });
                                ui.add_space(8.0);
                            }
                        }
                        Some(update::CheckResult::UpToDate { version }) => {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(regular::CHECK_CIRCLE)
                                        .font(widgets::icon_font(20.0))
                                        .color(GREEN),
                                );
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new("Установлена последняя версия")
                                            .font(font_bold(14.5))
                                            .color(TEXT),
                                    );
                                    let extra = if version != update::CURRENT_VERSION {
                                        format!(" (на GitHub {})", version)
                                    } else {
                                        String::new()
                                    };
                                    ui.label(
                                        RichText::new(format!(
                                            "MyBoost {} — это последний релиз{}",
                                            update::CURRENT_VERSION,
                                            extra
                                        ))
                                        .size(12.0)
                                        .color(MUTED),
                                    );
                                });
                            });
                        }
                        Some(update::CheckResult::NotConfigured) => {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(regular::INFO)
                                        .font(widgets::icon_font(20.0))
                                        .color(YELLOW),
                                );
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new("Обновления не настроены")
                                            .font(font_bold(14.5))
                                            .color(TEXT),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(
                                                "Укажите GITHUB_OWNER и GITHUB_REPO в src/update.rs и публикуйте релизы на GitHub с файлом MyBoost.exe. После этого здесь появится кнопка «Проверить обновления».",
                                            )
                                            .size(12.0)
                                            .color(MUTED),
                                        )
                                        .wrap(),
                                    );
                                });
                            });
                        }
                        None => {
                            if st.checking {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(
                                        RichText::new("Проверка обновлений…")
                                            .font(font_bold(13.5))
                                            .color(TEXT),
                                    );
                                });
                            } else if st.error.is_none() {
                                ui.label(
                                    RichText::new(
                                        "Нажмите «Проверить обновления», чтобы узнать о новой версии.",
                                    )
                                    .size(12.5)
                                    .color(MUTED),
                                );
                            }
                        }
                    }

                    // Ошибка (проверки / загрузки / установки).
                    if let Some(err) = &st.error {
                        ui.add_space(8.0);
                        Frame::new()
                            .fill(Color32::from_rgb(52, 28, 32))
                            .stroke(Stroke::new(1.0, RED))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(regular::WARNING)
                                            .font(widgets::icon_font(14.0))
                                            .color(RED),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(err).size(12.0).color(TEXT),
                                        )
                                        .wrap(),
                                    );
                                });
                            });
                    }

                    ui.add_space(12.0);

                    // Кнопки.
                    let busy = st.checking || st.downloading;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if let Some(info) = st.available() {
                            if !info.asset_url.is_empty() {
                                if st.downloaded_path.is_some() {
                                    let btn = egui::Button::new(
                                        RichText::new(format!(
                                            "{}  Установить и перезапустить",
                                            regular::ROCKET_LAUNCH
                                        ))
                                        .font(font_bold(13.0))
                                        .color(Color32::WHITE),
                                    )
                                    .fill(ACCENT)
                                    .stroke(Stroke::new(1.0, ACCENT_LIGHT))
                                    .corner_radius(CornerRadius::same(8));
                                    if ui.add_enabled(!st.downloading, btn).clicked() {
                                        do_install_ready = true;
                                    }
                                } else {
                                    let label = if st.downloading {
                                        format!("{}  Загрузка…", regular::CLOUD_ARROW_DOWN)
                                    } else {
                                        format!(
                                            "{}  Скачать и установить",
                                            regular::DOWNLOAD_SIMPLE
                                        )
                                    };
                                    let btn = egui::Button::new(
                                        RichText::new(label)
                                            .font(font_bold(13.0))
                                            .color(Color32::WHITE),
                                    )
                                    .fill(ACCENT)
                                    .stroke(Stroke::new(1.0, ACCENT_LIGHT))
                                    .corner_radius(CornerRadius::same(8));
                                    if ui.add_enabled(!busy, btn).clicked() {
                                        do_download = true;
                                    }
                                }
                            }
                        }
                        let check_label = if st.checking {
                            "Проверка…".to_string()
                        } else {
                            format!("{}  Проверить обновления", regular::ARROWS_CLOCKWISE)
                        };
                        let check_btn = egui::Button::new(
                            RichText::new(check_label).size(13.0).color(TEXT),
                        )
                        .fill(Color32::from_rgb(30, 35, 50))
                        .stroke(Stroke::new(1.0, LINE))
                        .corner_radius(CornerRadius::same(8));
                        if ui.add_enabled(!busy, check_btn).clicked() {
                            do_check = true;
                        }
                    });

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if let Some(info) = st.available() {
                            if !info.page_url.is_empty() {
                                let link = ui.add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "{}  Открыть релиз на GitHub",
                                            regular::GITHUB_LOGO
                                        ))
                                        .size(12.0)
                                        .color(ACCENT_LIGHT),
                                    )
                                    .sense(Sense::click()),
                                );
                                if link.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if link.clicked() {
                                    open_url = Some(info.page_url.clone());
                                }
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Закрыть").clicked() {
                                do_close = true;
                            }
                        });
                    });
                });
        }

        if do_close {
            self.update.dialog_open = false;
            // Закрыли окно во время загрузки — не перезапускаем приложение
            // неожиданно: после догрузки останется кнопка «Установить и перезапустить».
            if self.update.downloading {
                self.update.auto_install = false;
            }
        }
        if let Some(url) = open_url {
            update::open_in_browser(&url);
        }
        if do_check {
            self.check_updates();
        }
        if do_download {
            self.start_update_download();
        }
        if do_install_ready {
            self.install_downloaded_update(ctx);
        }
    }

    fn toast_overlay(&mut self, ctx: &egui::Context) {
        let Some((text, at, err)) = self.toast.clone() else {
            return;
        };
        if at.elapsed() > Duration::from_secs(5) {
            self.toast = None;
            return;
        }
        egui::Area::new(egui::Id::unique("myboost_toast"))
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-22.0, -18.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (bg, border) = if err {
                    (Color32::from_rgb(70, 26, 34), RED)
                } else {
                    (Color32::from_rgb(22, 54, 46), GREEN)
                };
                Frame::new()
                    .fill(bg)
                    .stroke(Stroke::new(1.0, border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.set_max_width(520.0);
                        ui.label(RichText::new(text).size(13.5).color(Color32::WHITE));
                    });
            });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.pump(&ctx);

        // Загрузка завершена и пользователь нажал «Скачать и установить» —
        // запускаем помощника и закрываем окно (он подменит exe и перезапустит MyBoost).
        if self.update.auto_install
            && !self.update.downloading
            && self.update.downloaded_path.is_some()
        {
            self.install_downloaded_update(&ctx);
        }

        // Левая панель свёрнута в иконочный рельс и раскрывается при наведении.
        let pointer = ctx.input(|i| i.pointer.hover_pos());
        let hover_zone_w = if self.sidebar_open {
            SIDEBAR_W
        } else {
            SIDEBAR_RAIL_W + 6.0
        };
        self.sidebar_open = pointer.is_some_and(|p| {
            p.y >= 46.0 && p.x >= ctx.content_rect().left() && p.x <= ctx.content_rect().left() + hover_zone_w
        });

        // Кастомный заголовок вместо системных декораций.
        egui::Panel::top("title_bar")
            .exact_size(46.0)
            .show_separator_line(false)
            .frame(Frame::new().fill(TITLEBAR).inner_margin(Margin::same(0)))
            .show(ui, |ui| {
                widgets::title_bar(
                    ui,
                    page_title(self.page),
                    page_icon(self.page),
                    &self.logo_tex,
                );
            });

        egui::Panel::left("sidebar_rail")
            .exact_size(SIDEBAR_RAIL_W)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(SIDEBAR)
                    .inner_margin(Margin::symmetric(8, 12)),
            )
            .show(ui, |ui| self.sidebar_rail(ui));

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(BG)
                    .inner_margin(Margin {
                        left: 26,
                        right: 26,
                        top: 20,
                        bottom: 16,
                    }),
            )
            .show(ui, |ui| {
                match self.page {
                    Page::Home => {
                        let home_subtitle = format!(
                            "Состояние компьютера в реальном времени · v{}",
                            env!("CARGO_PKG_VERSION")
                        );
                        self.header(ui, "Главная", &home_subtitle);
                        self.home(ui);
                    }
                    Page::Tweaks => {
                        self.header(
                            ui,
                            "Оптимизация",
                            "Отметь нужные твики и нажми «Применить» — изменения вступят в силу после применения.",
                        );
                        self.tweaks_page(ui);
                    }
                    Page::Fixes => {
                        self.header(
                            ui,
                            "Исправления",
                            "Найденные проблемы Windows и их исправление в один клик",
                        );
                        self.fixes_page(ui);
                    }
                    Page::Games => {
                        self.games_page(ui);
                    }
                    Page::Dispatcher => {
                        self.header(ui, "Диспетчер", "Процессы и службы Windows в одной вкладке");
                        self.dispatcher_page(ui);
                    }
                    Page::Tools => {
                        self.header(
                            ui,
                            "Инструменты",
                            "Очистка мусора и выпиливание приложений",
                        );
                        self.tools_page(ui);
                    }
                }
            });

        // Раскрытая панель навигации поверх контента (плавная анимация ширины).
        let t = ctx.animate_bool_with_time(egui::Id::unique("sidebar_expand"), self.sidebar_open, 0.16);
        self.sidebar_overlay(&ctx, t);

        self.confirm_window(&ctx);
        self.uninstall_confirm_window(&ctx);
        self.uninstall_report_window(&ctx);
        self.apply_window(&ctx);
        self.update_window(&ctx);
        self.games_add_window(&ctx);
        self.games_save_preset_window(&ctx);
        self.games_path_window(&ctx);
        self.games_delete_window(&ctx);
        self.toast_overlay(&ctx);
        widgets::window_resize_handles(&ctx);
    }
}

#[cfg(test)]
mod menu_order_tests {
    use super::*;

    #[test]
    fn menu_orders_are_fixed_as_requested() {
        let nav: Vec<Page> = NAV.iter().map(|(p, _, _)| *p).collect();
        assert_eq!(
            nav,
            vec![
                Page::Home,
                Page::Tweaks,
                Page::Fixes,
                Page::Dispatcher,
                Page::Tools,
                Page::Games,
            ]
        );

        let tweak_names: Vec<&str> = TWEAK_CATS.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            tweak_names,
            vec![
                "Базовое",
                "Кастомизация",
                "Приватность",
                "Безопасность",
                "Задачи",
                "Электропитание",
                "Разное",
            ]
        );

        let fix_labels: Vec<String> = FIX_MENU_ORDER.iter().map(|v| v.label()).collect();
        assert_eq!(
            fix_labels,
            vec![
                "Возможные проблемы",
                "Безопасность",
                "Система",
                "Программы",
                "Устройства",
                "Обновления",
                "Виртуализация",
                "Хранение",
                "Дисплей",
                "Звук",
                "Игры",
                "Сеть",
                "Другое",
            ]
        );
    }
}