//! Маленькое окно выбора схемы электропитания для пункта контекстного меню
//! «MyBoost → Схема питания» (аналог окна BoosterX).

use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::Duration;

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect,
    RichText, ScrollArea, Sense, Stroke, Ui, Vec2, ViewportCommand,
};
use egui_phosphor::regular;

use crate::power::{self, PowerScheme};
use crate::widgets;
use crate::{
    app_icon, font_bold, setup_fonts, setup_style, ACCENT, ACCENT_LIGHT, ACCENT_SOFT, BG, CARD,
    CARD_HOVER, LINE, MUTED, RED, TEXT, TITLEBAR,
};

enum Msg {
    Schemes(Result<Vec<PowerScheme>, String>),
    Applied(Result<(), String>),
}

/// Запускает окно выбора схемы питания и возвращает код выхода.
pub fn run() -> i32 {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([470.0, 430.0])
            .with_min_inner_size([470.0, 430.0])
            .with_resizable(false)
            .with_decorations(false)
            .with_title("MyBoost — схема питания")
            .with_icon(app_icon()),
        centered: true,
        ..Default::default()
    };
    match eframe::run_native(
        "MyBoost — схема питания",
        options,
        Box::new(|cc| Ok(Box::new(PickerApp::new(cc)))),
    ) {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

struct PickerApp {
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    logo_tex: egui::TextureHandle,
    schemes: Vec<PowerScheme>,
    loading: bool,
    load_error: Option<String>,
    selected: Option<String>,
    applying: bool,
    apply_error: Option<String>,
}

impl PickerApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        setup_style(&cc.egui_ctx);
        let (tx, rx) = channel();
        let logo_tex = cc.egui_ctx.load_texture(
            "myboost_logo_picker",
            egui::ColorImage::from_rgba_unmultiplied(
                [128, 128],
                include_bytes!("../assets/logo_128.rgba"),
            ),
            egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear)),
        );
        let mut app = Self {
            tx,
            rx,
            logo_tex,
            schemes: Vec::new(),
            loading: true,
            load_error: None,
            selected: None,
            applying: false,
            apply_error: None,
        };
        app.spawn_load();
        app
    }

    fn spawn_load(&mut self) {
        self.loading = true;
        self.load_error = None;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = power::list_schemes();
            let _ = tx.send(Msg::Schemes(res));
        });
    }

    fn spawn_apply(&mut self, guid: String) {
        self.applying = true;
        self.apply_error = None;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = power::set_active_scheme(&guid);
            let _ = tx.send(Msg::Applied(res));
        });
    }

    fn pump(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Schemes(res) => {
                    self.loading = false;
                    match res {
                        Ok(mut list) => {
                            // Активная схема — первой, остальные в порядке Windows.
                            if let Some(pos) = list.iter().position(|s| s.active) {
                                let active = list.remove(pos);
                                list.insert(0, active);
                            }
                            self.selected = list
                                .iter()
                                .find(|s| s.active)
                                .map(|s| s.guid.clone())
                                .or_else(|| list.first().map(|s| s.guid.clone()));
                            self.schemes = list;
                            self.load_error = None;
                            self.apply_error = None;
                        }
                        Err(e) => self.load_error = Some(e),
                    }
                }
                Msg::Applied(res) => {
                    self.applying = false;
                    match res {
                        Ok(()) => ctx.send_viewport_cmd(ViewportCommand::Close),
                        Err(e) => self.apply_error = Some(e),
                    }
                }
            }
            ctx.request_repaint();
        }
    }

    fn title_bar(&mut self, ui: &mut Ui) {
        let bar = ui.max_rect();
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        painter.hline(bar.x_range(), bar.bottom() - 0.5, Stroke::new(1.0, LINE));

        let logo_rect = Rect::from_center_size(
            Pos2::new(bar.left() + 26.0, bar.center().y),
            Vec2::splat(24.0),
        );
        painter.image(
            self.logo_tex.id(),
            logo_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        let brand_galley = painter.layout_no_wrap("MyBoost".to_owned(), font_bold(14.0), TEXT);
        let brand_x = logo_rect.right() + 8.0;
        let brand_w = brand_galley.size().x;
        painter.galley(
            Pos2::new(brand_x, bar.center().y - brand_galley.size().y / 2.0),
            brand_galley,
            TEXT,
        );
        let sep_x = brand_x + brand_w + 10.0;
        painter.vline(
            sep_x,
            (bar.center().y - 9.0)..=(bar.center().y + 9.0),
            Stroke::new(1.0, LINE),
        );
        painter.text(
            Pos2::new(sep_x + 10.0, bar.center().y),
            Align2::LEFT_CENTER,
            "Схема питания",
            FontId::proportional(12.5),
            MUTED,
        );

        // Кнопка закрытия.
        let btn_rect = Rect::from_min_size(
            Pos2::new(bar.right() - 40.0, bar.center().y - 14.0),
            Vec2::new(32.0, 28.0),
        );
        let close = ui.interact(
            btn_rect,
            ui.scope_id().with("picker_close"),
            Sense::click(),
        );
        let hover_t = ctx.animate_bool(close.id.with("hover"), close.hovered());
        if close.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let hover_col = Color32::from_rgb(220, 68, 78);
        painter.rect_filled(
            btn_rect,
            CornerRadius::same(7),
            Color32::from_rgba_unmultiplied(
                hover_col.r(),
                hover_col.g(),
                hover_col.b(),
                (hover_t * 255.0).round() as u8,
            ),
        );
        painter.text(
            btn_rect.center(),
            Align2::CENTER_CENTER,
            regular::X,
            widgets::icon_font(14.0),
            if hover_t > 0.5 { Color32::WHITE } else { MUTED },
        );
        if close.clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }

        // Перетаскивание окна за свободную часть заголовка.
        let drag_rect = Rect::from_min_max(
            bar.min,
            Pos2::new(btn_rect.left() - 6.0, bar.max.y),
        );
        let drag = ui.interact(
            drag_rect,
            ui.scope_id().with("picker_drag"),
            Sense::click_and_drag(),
        );
        if drag.drag_started_by(egui::PointerButton::Primary) {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
    }

    fn body(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.label(
            RichText::new("Выберите схему питания")
                .font(font_bold(17.0))
                .color(TEXT),
        );
        ui.add_space(12.0);
        if self.loading {
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new("Загрузка схем электропитания…")
                        .size(12.5)
                        .color(MUTED),
                );
            });
            return;
        }
        if let Some(err) = &self.load_error {
            ui.label(RichText::new(err).size(12.0).color(RED));
            ui.add_space(8.0);
            if ui.button("Повторить").clicked() {
                self.spawn_load();
            }
            return;
        }
        let mut clicked: Option<String> = None;
        let list_h = (ui.available_height() - 4.0).max(120.0);
        ScrollArea::vertical()
            .id_salt("power_picker_list")
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for scheme in &self.schemes {
                    let selected = self.selected.as_deref() == Some(scheme.guid.as_str());
                    let resp =
                        power_option_row(ui, &scheme.name, scheme.active, selected, self.applying);
                    if resp.clicked() && !self.applying {
                        clicked = Some(scheme.guid.clone());
                    }
                    ui.add_space(8.0);
                }
            });
        if let Some(guid) = clicked {
            self.selected = Some(guid);
            self.apply_error = None;
        }
        if let Some(err) = &self.apply_error {
            ui.add_space(4.0);
            ui.label(RichText::new(err).size(12.0).color(RED));
        }
    }

    fn footer(&mut self, ui: &mut Ui) {
        let mut apply_clicked = false;
        let mut cancel_clicked = false;
        let can_apply = !self.applying && !self.loading && self.selected.is_some();
        let applying = self.applying;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let apply_btn = egui::Button::new(
                RichText::new(if applying {
                    "Применение…".to_string()
                } else {
                    "Применить".to_string()
                })
                .font(font_bold(13.0))
                .color(Color32::WHITE),
            )
            .fill(ACCENT)
            .stroke(Stroke::new(1.0, ACCENT_LIGHT))
            .corner_radius(CornerRadius::same(9));
            if ui
                .add_enabled_ui(can_apply, |ui| ui.add_sized([130.0, 38.0], apply_btn))
                .inner
                .clicked()
            {
                apply_clicked = true;
            }
            let cancel_btn = egui::Button::new(RichText::new("Отмена").size(13.0).color(TEXT))
                .fill(CARD)
                .stroke(Stroke::new(1.0, LINE))
                .corner_radius(CornerRadius::same(9));
            if ui.add_sized([110.0, 38.0], cancel_btn).clicked() {
                cancel_clicked = true;
            }
        });
        if cancel_clicked {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
        if apply_clicked {
            if let Some(guid) = self.selected.clone() {
                let is_current = self
                    .schemes
                    .iter()
                    .any(|s| s.guid == guid && s.active);
                if is_current {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                } else {
                    self.spawn_apply(guid);
                }
            }
        }
    }
}

impl eframe::App for PickerApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.pump(&ctx);
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        egui::Panel::top("picker_title")
            .exact_size(42.0)
            .show_separator_line(false)
            .frame(Frame::new().fill(TITLEBAR).inner_margin(Margin::same(0)))
            .show(ui, |ui| self.title_bar(ui));
        egui::Panel::bottom("picker_footer")
            .exact_size(62.0)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(BG)
                    .inner_margin(Margin {
                        left: 20,
                        right: 20,
                        top: 0,
                        bottom: 14,
                    }),
            )
            .show(ui, |ui| self.footer(ui));
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(BG)
                    .inner_margin(Margin {
                        left: 20,
                        right: 20,
                        top: 12,
                        bottom: 0,
                    }),
            )
            .show(ui, |ui| self.body(ui));
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

fn power_option_row(
    ui: &mut Ui,
    name: &str,
    active: bool,
    selected: bool,
    disabled: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 48.0),
        if disabled {
            Sense::hover()
        } else {
            Sense::click()
        },
    );
    let hover = ui
        .ctx()
        .animate_bool(resp.id.with("hover"), resp.hovered() && !disabled);
    if resp.hovered() && !disabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter();
    let bg = if selected {
        ACCENT_SOFT
    } else if hover > 0.5 {
        CARD_HOVER
    } else {
        CARD
    };
    let stroke_col = if selected { ACCENT } else { LINE };
    p.rect_filled(rect, CornerRadius::same(12), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, stroke_col),
        egui::StrokeKind::Inside,
    );
    let cx = rect.left() + 22.0;
    let cy = rect.center().y;
    p.circle_stroke(
        Pos2::new(cx, cy),
        8.0,
        Stroke::new(1.5, if selected { ACCENT_LIGHT } else { MUTED }),
    );
    if selected {
        p.circle_filled(Pos2::new(cx, cy), 4.0, ACCENT_LIGHT);
    }
    let name_col = if disabled { MUTED } else { TEXT };
    let max_text_w = (rect.right() - (rect.left() + 44.0) - if active { 100.0 } else { 12.0 })
        .max(80.0);
    let galley = p.layout(name.to_owned(), font_bold(13.5), name_col, max_text_w);
    p.galley(
        Pos2::new(rect.left() + 44.0, cy - galley.size().y / 2.0),
        galley,
        name_col,
    );
    if active {
        let text_galley = p.layout_no_wrap("Активна".to_owned(), font_bold(10.5), ACCENT_LIGHT);
        let w = text_galley.size().x + 16.0;
        let badge_rect = Rect::from_min_size(
            Pos2::new(rect.right() - 12.0 - w, cy - 10.0),
            Vec2::new(w, 20.0),
        );
        p.rect_filled(badge_rect, CornerRadius::same(8), Color32::from_rgb(28, 43, 86));
        p.galley(
            Pos2::new(badge_rect.left() + 8.0, cy - text_galley.size().y / 2.0),
            text_galley,
            ACCENT_LIGHT,
        );
    }
    resp
}
