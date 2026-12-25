//! Переиспользуемые виджеты MyBoost: кастомный title bar, Donut Chart,
//! спарклайн, анимированный Toggle Switch, пункт списка категорий
//! и ручки изменения размера окна.
//!
//! Все виджеты рисуются напрямую через `egui::Painter` / `Context`,
//! поэтому не требуют `egui_plot` и легко переносятся в другой проект.

use std::collections::VecDeque;
use std::f32::consts::{FRAC_PI_2, TAU};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, PointerButton, Pos2,
    Rect, ResizeDirection, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, ViewportCommand,
};
use egui_phosphor::regular;

use crate::{
    font_bold, ACCENT, ACCENT_BLUE, ACCENT_LIGHT, LINE, MUTED, TEXT,
};

// ============================================================
//  Вспомогательные функции
// ============================================================

/// Шрифт иконок Phosphor. Семейство `"phosphor"` регистрирует
/// `egui_phosphor::add_to_fonts` в `setup_fonts`.
pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("phosphor".into()))
}

/// Линейная интерполяция цветов в (премультиплицированном) пространстве `Color32`.
fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

/// Полупрозрачный вариант непрозрачного цвета.
fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

// ============================================================
//  1. Кастомный заголовок окна
// ============================================================

/// Верхняя панель без системной рамки.
///
/// Требует `ViewportBuilder::with_decorations(false)`.
/// - перетаскивание окна за свободную часть панели (`StartDrag`);
/// - двойной клик по панели — развернуть / восстановить;
/// - кнопки «Свернуть», «Развернуть/Восстановить», «Закрыть».
pub fn title_bar(
    ui: &mut Ui,
    page_title: &str,
    page_icon: &str,
    logo: &egui::TextureHandle,
    minimize_to_tray: bool,
) {
    let bar = ui.max_rect();
    let ctx = ui.ctx().clone();
    let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

    let painter = ui.painter().clone();
    painter.hline(bar.x_range(), bar.bottom() - 0.5, Stroke::new(1.0, LINE));

    // --- логотип и название ---
    let logo_rect = Rect::from_center_size(
        Pos2::new(bar.left() + 28.0, bar.center().y),
        Vec2::splat(28.0),
    );
    painter.image(
        logo.id(),
        logo_rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );

    let brand_x = logo_rect.right() + 8.0;
    let brand_galley = painter.layout_no_wrap("MyBoost".to_owned(), font_bold(15.0), TEXT);
    let brand_w = brand_galley.size().x;
    painter.galley(
        Pos2::new(brand_x, bar.center().y - brand_galley.size().y / 2.0),
        brand_galley,
        TEXT,
    );

    // Версия берётся из Cargo.toml (одна константа для title bar и обновлятора).
    let version_galley = painter.layout_no_wrap(
        env!("CARGO_PKG_VERSION").to_owned(),
        FontId::proportional(9.5),
        MUTED,
    );
    let version_rect = Rect::from_min_size(
        Pos2::new(brand_x + brand_w + 8.0, bar.center().y - 8.0),
        Vec2::new((version_galley.size().x + 12.0).max(38.0), 16.0),
    );
    painter.rect_filled(version_rect, CornerRadius::same(5), Color32::from_rgb(24, 27, 36));
    painter.rect_stroke(
        version_rect,
        CornerRadius::same(5),
        Stroke::new(1.0, LINE),
        StrokeKind::Inside,
    );
    painter.galley(
        Pos2::new(
            version_rect.center().x - version_galley.size().x / 2.0,
            version_rect.center().y - version_galley.size().y / 2.0,
        ),
        version_galley,
        MUTED,
    );

    let sep_x = version_rect.right() + 12.0;
    painter.vline(sep_x, (bar.center().y - 10.0)..=(bar.center().y + 10.0), Stroke::new(1.0, LINE));

    // --- текущий раздел ---
    let section_x = sep_x + 13.0;
    painter.text(
        Pos2::new(section_x, bar.center().y),
        Align2::LEFT_CENTER,
        page_icon,
        icon_font(15.0),
        ACCENT_LIGHT,
    );
    painter.text(
        Pos2::new(section_x + 22.0, bar.center().y),
        Align2::LEFT_CENTER,
        page_title,
        FontId::proportional(13.0),
        MUTED,
    );

    // --- геометрия кнопок управления окном ---
    let (btn_w, btn_h, gap, right_pad) = (36.0, 28.0, 4.0, 8.0);
    let controls_w = btn_w * 3.0 + gap * 2.0;
    let controls_left = bar.right() - right_pad - controls_w;
    let buttons_top = bar.center().y - btn_h / 2.0;

    // Свободная область панели = зона перетаскивания окна.
    let drag_rect = Rect::from_min_max(
        bar.min,
        Pos2::new(controls_left - 6.0, bar.max.y),
    );
    let drag = ui.interact(
        drag_rect,
        ui.scope_id().with("title_bar_drag"),
        Sense::click_and_drag(),
    );
    if drag.double_clicked() {
        toggle_maximized(&ctx, is_maximized);
    }
    if drag.drag_started_by(PointerButton::Primary) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }

    // --- кнопки Свернуть / Развернуть / Закрыть ---
    for i in 0..3usize {
        let rect = Rect::from_min_size(
            Pos2::new(controls_left + i as f32 * (btn_w + gap), buttons_top),
            Vec2::new(btn_w, btn_h),
        );
        let response = ui.interact(rect, ui.scope_id().with(("window_button", i)), Sense::click());
        let hover_t = ctx.animate_bool(response.id.with("hover"), response.hovered());

        let (hover_fill, glyph, normal_icon, tooltip) = match i {
            0 => (
                Color32::from_rgb(34, 39, 53),
                regular::MINUS,
                MUTED,
                if minimize_to_tray {
                    "Свернуть в трей"
                } else {
                    "Свернуть"
                },
            ),
            1 => (
                Color32::from_rgb(34, 39, 53),
                if is_maximized { regular::COPY } else { regular::SQUARE },
                MUTED,
                if is_maximized { "Восстановить" } else { "Развернуть" },
            ),
            _ => (
                Color32::from_rgb(220, 68, 78),
                regular::X,
                MUTED,
                "Закрыть",
            ),
        };

        if response.hovered() {
            ctx.set_cursor_icon(CursorIcon::PointingHand);
        }
        painter.rect_filled(
            rect,
            CornerRadius::same(7),
            lerp_color(Color32::TRANSPARENT, hover_fill, hover_t),
        );
        let icon_color = if i == 2 {
            lerp_color(normal_icon, Color32::WHITE, hover_t)
        } else {
            lerp_color(normal_icon, TEXT, hover_t)
        };
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            glyph,
            icon_font(14.0),
            icon_color,
        );

        let response = response.on_hover_text(tooltip);
        if response.clicked() {
            match i {
                0 => {
                    if minimize_to_tray {
                        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                    } else {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                    }
                }
                1 => toggle_maximized(&ctx, is_maximized),
                _ => ctx.send_viewport_cmd(ViewportCommand::Close),
            }
        }
    }
}

fn toggle_maximized(ctx: &egui::Context, is_maximized: bool) {
    ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
}

/// Невидимые ручки изменения размера по краям и углам окна.
/// Нужны потому, что `with_decorations(false)` убирает системную рамку,
/// вместе с которой Windows обычно теряет и область resize.
pub fn window_resize_handles(ctx: &egui::Context) {
    let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if is_maximized {
        return;
    }

    let screen = ctx.content_rect();
    let edge = 5.0;
    let corner = 11.0;
    let (xl, yt, xr, yb) = (screen.left(), screen.top(), screen.right(), screen.bottom());
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| {
        Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1))
    };

    let handles = [
        (ResizeDirection::NorthWest, rect(xl, yt, xl + corner, yt + corner), CursorIcon::ResizeNorthWest),
        (ResizeDirection::NorthEast, rect(xr - corner, yt, xr, yt + corner), CursorIcon::ResizeNorthEast),
        (ResizeDirection::SouthWest, rect(xl, yb - corner, xl + corner, yb), CursorIcon::ResizeSouthWest),
        (ResizeDirection::SouthEast, rect(xr - corner, yb - corner, xr, yb), CursorIcon::ResizeSouthEast),
        (ResizeDirection::North, rect(xl + corner, yt, xr - corner, yt + edge), CursorIcon::ResizeNorth),
        (ResizeDirection::South, rect(xl + corner, yb - edge, xr - corner, yb), CursorIcon::ResizeSouth),
        (ResizeDirection::West, rect(xl, yt + corner, xl + edge, yb - corner), CursorIcon::ResizeWest),
        (ResizeDirection::East, rect(xr - edge, yt + corner, xr, yb - corner), CursorIcon::ResizeEast),
    ];

    // Каждая ручка — отдельная маленькая Area на переднем плане.
    // Одну общую Area на всё окно использовать нельзя: её собственный
    // прямоугольник перехватывал бы все клики по интерфейсу.
    for (index, (direction, handle_rect, cursor)) in handles.into_iter().enumerate() {
        let response = egui::Area::new(egui::Id::unique(("myboost_resize_handle", index)))
            .order(egui::Order::Foreground)
            .fixed_pos(handle_rect.min)
            .sense(Sense::click_and_drag())
            .show(ctx, |ui| {
                ui.set_min_size(handle_rect.size());
            })
            .response;

        if response.hovered() || response.dragged() {
            ctx.set_cursor_icon(cursor);
        }
        // Начинаем resize сразу по нажатию, не дожидаясь движения мыши.
        if response.hovered() && ctx.input(|i| i.pointer.button_pressed(PointerButton::Primary)) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }
}

// ============================================================
//  2. Donut Chart («Индекс оптимизации»)
// ============================================================

/// Параметры кольцевого индикатора.
pub struct DonutChart<'a> {
    pub value: f32,
    pub max: f32,
    /// Подпись под числом, например `"/ 100"`.
    pub caption: &'a str,
    /// Короткий статус по центру, например `"Хорошо"`.
    pub status: &'a str,
    /// Начальный цвет градиента дуги.
    pub from: Color32,
    /// Конечный цвет градиента дуги (им же подсвечивается статус).
    pub to: Color32,
    /// Диаметр виджета в точках.
    pub size: f32,
}

/// Кольцевой прогресс: фоновая дорожка, градиентная дуга с плавным
/// заполнением через `animate_value_with_time`, крупное число и статус внутри.
pub fn donut_chart(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    cfg: DonutChart<'_>,
) -> Response {
    let size = cfg.size.max(96.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter_at(rect);
    let ctx = ui.ctx().clone();

    let target = (cfg.value / cfg.max.max(f32::EPSILON)).clamp(0.0, 1.0);
    let progress = ctx.animate_value_with_time(
        ui.make_persistent_id(id_salt).with("animated_progress"),
        target,
        0.75,
    );

    let center = rect.center();
    let thickness = (size * 0.066).clamp(8.0, 11.0);
    let radius = size * 0.5 - thickness * 0.5 - 5.0;

    // Фоновая дорожка кольца.
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(thickness, Color32::from_rgb(38, 43, 58)),
    );
    // Тонкая внутренняя окантовка для «стеклянного» объёма.
    painter.circle_stroke(
        center,
        radius - thickness * 0.5 - 1.0,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 8)),
    );

    let sweep = TAU * progress.clamp(0.0, 1.0);
    if sweep > 0.001 {
        let start = -FRAC_PI_2; // 12 часов
        let end = start + sweep;

        // Мягкое свечение под дугой.
        painter.add(arc_mesh(
            center,
            radius,
            thickness + 6.0,
            start,
            sweep,
            with_alpha(cfg.from, 26),
            with_alpha(cfg.to, 26),
        ));
        // Основная градиентная дуга.
        painter.add(arc_mesh(
            center,
            radius,
            thickness,
            start,
            sweep,
            cfg.from,
            cfg.to,
        ));
        // Скруглённые торцы дуги.
        let start_dir = Vec2::new(start.cos(), start.sin());
        let end_dir = Vec2::new(end.cos(), end.sin());
        painter.circle_filled(center + start_dir * radius, thickness * 0.5, cfg.from);
        painter.circle_filled(center + end_dir * radius, thickness * 0.5, cfg.to);
    }

    // Число, подпись и статус по центру кольца.
    let shown = (progress * cfg.max).round().max(0.0) as i32;
    painter.text(
        Pos2::new(center.x, center.y - size * 0.085),
        Align2::CENTER_CENTER,
        shown.to_string(),
        font_bold((size * 0.29).clamp(30.0, 47.0)),
        TEXT,
    );
    painter.text(
        Pos2::new(center.x, center.y + size * 0.125),
        Align2::CENTER_CENTER,
        cfg.caption,
        FontId::proportional((size * 0.078).clamp(10.0, 12.0)),
        MUTED,
    );
    painter.text(
        Pos2::new(center.x, center.y + size * 0.245),
        Align2::CENTER_CENTER,
        cfg.status,
        font_bold((size * 0.084).clamp(11.0, 13.0)),
        cfg.to,
    );

    response
}

/// Строит полосу-сектор кольца как Mesh с градиентом по углу.
fn arc_mesh(
    center: Pos2,
    radius: f32,
    thickness: f32,
    start_angle: f32,
    sweep: f32,
    from: Color32,
    to: Color32,
) -> Shape {
    let steps = (((sweep / TAU) * 160.0).ceil() as usize).max(2);
    let inner = radius - thickness * 0.5;
    let outer = radius + thickness * 0.5;

    let mut mesh = egui::epaint::Mesh::default();
    mesh.reserve_vertices((steps + 1) * 2);
    mesh.reserve_triangles(steps * 2);

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let angle = start_angle + sweep * t;
        let dir = Vec2::new(angle.cos(), angle.sin());
        let color = lerp_color(from, to, t);
        mesh.colored_vertex(center + dir * inner, color);
        mesh.colored_vertex(center + dir * outer, color);

        if i > 0 {
            let b = ((i - 1) * 2) as u32;
            mesh.add_triangle(b, b + 1, b + 2);
            mesh.add_triangle(b + 1, b + 3, b + 2);
        }
    }

    Shape::mesh(mesh)
}

// ============================================================
//  3. Спарклайн (мини-график нагрузки)
// ============================================================

/// Плавный мини-график без осей, сетки и зума.
///
/// `values` — история из `VecDeque<f64>` (например, 60 точек),
/// `max_value` — верх шкалы (для нагрузки 0–100% это `100.0`).
/// Под линией рисуется вертикальный градиент; последняя точка подсвечена.
pub fn sparkline(
    ui: &mut Ui,
    values: &VecDeque<f64>,
    height: f32,
    color: Color32,
    max_value: f64,
) -> Response {
    let width = ui.available_width().max(32.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter_at(rect);

    // Тёмная «подушка» графика.
    painter.rect_filled(rect, CornerRadius::same(8), Color32::from_rgb(20, 23, 31));
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, Color32::from_rgb(30, 35, 47)),
        StrokeKind::Inside,
    );

    if values.is_empty() {
        return response;
    }

    let plot = rect.shrink2(Vec2::new(5.0, 6.0));
    let max_value = max_value.max(f64::EPSILON);
    let y_for = |value: f64| -> f32 {
        let norm = (value / max_value).clamp(0.0, 1.0) as f32;
        plot.bottom() - norm * plot.height()
    };

    // Сглаживание Catmull-Rom по исходным 60 точкам.
    const SUBDIVISIONS: usize = 6;
    let samples: Vec<f64> = values.iter().copied().collect();
    let count = samples.len();
    let dx = if count > 1 {
        plot.width() / (count - 1) as f32
    } else {
        0.0
    };

    let mut smooth: Vec<Pos2> = Vec::with_capacity((count - 1) * SUBDIVISIONS + 2);
    if count == 1 {
        smooth.push(Pos2::new(plot.center().x, y_for(samples[0])));
    } else {
        for i in 0..count - 1 {
            let p0 = samples[i.saturating_sub(1)];
            let p1 = samples[i];
            let p2 = samples[i + 1];
            let p3 = samples[(i + 2).min(count - 1)];
            for s in 0..SUBDIVISIONS {
                let t = s as f32 / SUBDIVISIONS as f32;
                let x = plot.left() + (i as f32 + t) * dx;
                smooth.push(Pos2::new(x, y_for(catmull_rom(p0, p1, p2, p3, t as f64))));
            }
        }
        smooth.push(Pos2::new(plot.right(), y_for(samples[count - 1])));
    }

    if smooth.len() >= 2 {
        // Полупрозрачная заливка: цвет линии сверху → прозрачный низ.
        let mut fill = egui::epaint::Mesh::default();
        fill.reserve_vertices(smooth.len() * 2);
        fill.reserve_triangles((smooth.len() - 1) * 2);
        let top_color = with_alpha(color, 72);
        let bottom_color = with_alpha(color, 0);
        let baseline = plot.bottom();

        for point in &smooth {
            fill.colored_vertex(*point, top_color);
            fill.colored_vertex(Pos2::new(point.x, baseline), bottom_color);
        }
        for i in 0..smooth.len() - 1 {
            let b = (i * 2) as u32;
            fill.add_triangle(b, b + 1, b + 2);
            fill.add_triangle(b + 1, b + 3, b + 2);
        }
        painter.add(Shape::mesh(fill));

        // Мягкое свечение и сама линия.
        painter.line(smooth.clone(), Stroke::new(5.0, with_alpha(color, 22)));
        painter.line(smooth.clone(), Stroke::new(1.8, color));

        // Маркер последнего значения.
        let last = *smooth.last().unwrap_or(&plot.center());
        painter.circle_filled(last, 5.0, with_alpha(color, 34));
        painter.circle_filled(last, 2.3, color);
    } else if let Some(&point) = smooth.first() {
        painter.circle_filled(point, 2.6, color);
    }

    response
}

fn catmull_rom(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

// ============================================================
//  4. Анимированный Toggle Switch
// ============================================================

/// Кастомный переключатель 46×26 с плавным ходом бегунка и сменой цвета.
/// Анимация хранится в `egui::Context` по id ответа и идёт через
/// `ctx.animate_bool(...)`, поэтому переживает перерисовки без состояния в App.
pub fn toggle_switch(ui: &mut Ui, on: bool) -> Response {
    let desired_size = Vec2::new(46.0, 26.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());

    // Поддержка клавиатуры: Space / Enter на сфокусированном переключателе.
    if response.has_focus()
        && ui.input(|i| i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter))
    {
        response.mark_changed();
    }

    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let ctx = ui.ctx().clone();
    // 0.0 — выключено, 1.0 — включено; значение плавно едет к цели.
    let t = ctx.animate_bool(response.id.with("knob"), on);
    let hover = ctx.animate_bool(response.id.with("hover"), response.hovered());
    let painter = ui.painter();

    // Фокусная обводка для клавиатурной навигации.
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(15),
            Stroke::new(1.5, with_alpha(ACCENT_LIGHT, 190)),
            StrokeKind::Outside,
        );
    }

    let track_rect = rect.shrink(1.0);
    let off_track = Color32::from_rgb(43, 49, 66);
    let on_track = lerp_color(ACCENT, ACCENT_BLUE, 0.25);
    let mut track = lerp_color(off_track, on_track, t);
    if hover > 0.0 {
        let hover_tint = if on {
            ACCENT_LIGHT
        } else {
            Color32::from_rgb(86, 96, 124)
        };
        track = lerp_color(track, hover_tint, hover * 0.22);
    }

    painter.rect_filled(track_rect, CornerRadius::same(12), track);
    painter.rect_stroke(
        track_rect,
        CornerRadius::same(12),
        Stroke::new(
            1.0,
            lerp_color(
                Color32::from_rgb(58, 65, 86),
                with_alpha(ACCENT_LIGHT, 150),
                t,
            ),
        ),
        StrokeKind::Inside,
    );

    // Бегунок: x плавно едет слева направо, цвет — от серого к белому.
    let knob_radius = 9.5;
    let travel_left = rect.left() + 13.0;
    let travel_right = rect.right() - 13.0;
    let knob_center = Pos2::new(
        travel_left + (travel_right - travel_left) * t,
        rect.center().y,
    );
    painter.circle_filled(
        knob_center + Vec2::new(0.0, 1.2),
        knob_radius + 0.8,
        Color32::from_rgba_unmultiplied(0, 0, 0, 55),
    );
    painter.circle_filled(
        knob_center,
        knob_radius,
        lerp_color(Color32::from_rgb(196, 203, 220), Color32::WHITE, t),
    );

    response
}

/// Переключатель для карточек категории «Базовое» (как в BoosterX):
/// включён — синяя дорожка и галочка в бегунке, выключен — красная дорожка
/// и крестик. Анимация и управление с клавиатуры — как у `toggle_switch`.
pub fn toggle_switch_checked(ui: &mut Ui, on: bool) -> Response {
    let desired_size = Vec2::new(46.0, 26.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());

    if response.has_focus()
        && ui.input(|i| i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter))
    {
        response.mark_changed();
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let ctx = ui.ctx().clone();
    let t = ctx.animate_bool(response.id.with("knob"), on);
    let hover = ctx.animate_bool(response.id.with("hover"), response.hovered());
    let painter = ui.painter();

    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(15),
            Stroke::new(1.5, with_alpha(ACCENT_LIGHT, 190)),
            StrokeKind::Outside,
        );
    }

    let track_rect = rect.shrink(1.0);
    let off_track = Color32::from_rgb(232, 68, 68);
    let on_track = ACCENT_BLUE;
    let mut track = lerp_color(off_track, on_track, t);
    if hover > 0.0 {
        let hover_tint = if on {
            ACCENT_LIGHT
        } else {
            Color32::from_rgb(252, 165, 165)
        };
        track = lerp_color(track, hover_tint, hover * 0.2);
    }

    painter.rect_filled(track_rect, CornerRadius::same(12), track);
    painter.rect_stroke(
        track_rect,
        CornerRadius::same(12),
        Stroke::new(
            1.0,
            if on {
                with_alpha(ACCENT_LIGHT, 170)
            } else {
                with_alpha(Color32::from_rgb(254, 202, 202), 150)
            },
        ),
        StrokeKind::Inside,
    );

    let knob_radius = 9.5;
    let travel_left = rect.left() + 13.0;
    let travel_right = rect.right() - 13.0;
    let knob_center = Pos2::new(
        travel_left + (travel_right - travel_left) * t,
        rect.center().y,
    );
    painter.circle_filled(
        knob_center + Vec2::new(0.0, 1.2),
        knob_radius + 0.8,
        Color32::from_rgba_unmultiplied(0, 0, 0, 55),
    );
    painter.circle_filled(knob_center, knob_radius, Color32::WHITE);

    // Галочка / крестик внутри бегунка.
    let (glyph, glyph_size, glyph_col) = if on {
        (
            regular::CHECK,
            11.5,
            lerp_color(Color32::from_rgb(185, 28, 28), Color32::from_rgb(37, 99, 235), t),
        )
    } else {
        (
            regular::X,
            10.5,
            lerp_color(Color32::from_rgb(37, 99, 235), Color32::from_rgb(185, 28, 28), t),
        )
    };
    painter.text(
        knob_center,
        Align2::CENTER_CENTER,
        glyph,
        icon_font(glyph_size),
        glyph_col,
    );

    response
}

// ============================================================
//  5. Пункт списка категорий (вкладка «Оптимизация»)
// ============================================================

/// Строка категории: контурная иконка, название и счётчик твиков справа.
///
/// Выбранная строка заливается акцентом (белый текст на синей плашке),
/// у остальных — плавная hover-подсветка через `animate_bool`.
/// Клик мышью → `clicked()`, Space/Enter с клавиатуры → `changed()`.
pub fn category_item(
    ui: &mut Ui,
    icon: &str,
    title: &str,
    count: usize,
    selected: bool,
) -> Response {
    let width = ui.available_width();
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(width, 38.0), Sense::click());

    if response.has_focus()
        && ui.input(|i| i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter))
    {
        response.mark_changed();
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let ctx = ui.ctx().clone();
    let hover = ctx.animate_bool(response.id.with("cat_hover"), response.hovered());
    let painter = ui.painter();

    // Фон строки.
    if selected {
        painter.rect_filled(rect, CornerRadius::same(10), ACCENT);
    } else if hover > 0.001 {
        painter.rect_filled(
            rect,
            CornerRadius::same(10),
            with_alpha(Color32::WHITE, (hover * 12.0).round() as u8),
        );
    }

    // Иконка: у выбранной строки — светлая плашка-квадрат, как в референсе.
    let icon_center = Pos2::new(rect.left() + 24.0, rect.center().y);
    if selected {
        painter.rect_filled(
            Rect::from_center_size(icon_center, Vec2::splat(24.0)),
            CornerRadius::same(7),
            with_alpha(Color32::WHITE, 40),
        );
    }
    let icon_color = if selected {
        Color32::WHITE
    } else if response.hovered() {
        TEXT
    } else {
        MUTED
    };
    painter.text(
        icon_center,
        Align2::CENTER_CENTER,
        icon,
        icon_font(16.0),
        icon_color,
    );

    // Название.
    let font = if selected {
        font_bold(13.5)
    } else {
        FontId::proportional(13.5)
    };
    let text_color = if selected || response.hovered() {
        Color32::WHITE
    } else {
        TEXT
    };
    painter.text(
        Pos2::new(rect.left() + 46.0, rect.center().y),
        Align2::LEFT_CENTER,
        title,
        font,
        text_color,
    );

    // Счётчик твиков в категории.
    painter.text(
        Pos2::new(rect.right() - 12.0, rect.center().y),
        Align2::RIGHT_CENTER,
        count.to_string(),
        FontId::proportional(11.5),
        if selected {
            with_alpha(Color32::WHITE, 210)
        } else {
            MUTED
        },
    );

    response
}
