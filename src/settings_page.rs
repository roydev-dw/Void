//! Vista de configuración a pantalla completa, como una pestaña más de la
//! barra lateral: título centrado, navegación izquierda y contenido a la derecha.
//! Toda la página usa Inter (familia proporcional), como en la vista original.

use crate::widgets::TipExt;
use std::process::Command;
use std::sync::OnceLock;

use egui::{
    Align, Align2, Color32, FontId, Id, Layout, Rect, RichText, Sense, Stroke, Ui, UiBuilder, pos2,
    vec2,
};

use crate::app::{ACTIONS, Action, App, SettingsPage};
use crate::fonts::{medium, semibold};
use crate::icons;
use crate::model::{
    FONT_SIZE_MAX, FONT_SIZE_MIN, LINE_HEIGHT_MAX, LINE_HEIGHT_MIN, LINE_HEIGHT_STEP, NOTIFY_MIN_SECS_MAX, NOTIFY_MIN_SECS_STEP,
    MIN_CONTRAST_MAX, MIN_CONTRAST_OFF, MIN_CONTRAST_STEP, PROTECTOR_MINUTOS, Settings, SidebarSide,
};
use crate::shell;
use crate::theme::{self, Theme};
use crate::widgets;

const SECTIONS: &[(SettingsPage, &str)] = &[
    (SettingsPage::Account, "Cuenta"),
    (SettingsPage::Appearance, "Apariencia"),
    (SettingsPage::Features, "Funciones"),
    (SettingsPage::Keyboard, "Atajos de teclado"),
    (SettingsPage::Privacy, "Privacidad"),
    (SettingsPage::About, "Acerca de"),
];

/// Padding vertical de cada fila de ajuste.
const ROW_PAD_Y: f32 = 10.0;
/// Alto uniforme mínimo de las filas de ajuste.
const ROW_H: f32 = 56.0;
/// Alto de los botones de la página de ajustes y padding horizontal.
const BUTTON_H: f32 = 26.0;
const BUTTON_PAD_X: f32 = 12.0;
/// Margen a izquierda y derecha de la columna de contenido, y ancho máximo.
const CONTENT_MARGIN: f32 = 24.0;
const CONTENT_MAX_W: f32 = 1100.0;

/// Inter de la página de ajustes: familia proporcional, escalada con la
/// preferencia de fuente del terminal (~13.5 px con el tamaño por defecto).
fn inter(app: &App, delta: f32) -> FontId {
    FontId::proportional((app.settings.font_size + 0.5 + delta).max(9.0))
}

/// Inter Medium para valores y números de la página de ajustes.
fn inter_medium(app: &App, delta: f32) -> FontId {
    medium((app.settings.font_size + 0.5 + delta).max(9.0))
}

#[derive(Clone, Copy, PartialEq)]
pub enum ThemeFilter {
    Todos,
    Oscuros,
    Claros,
}

/// Espacio libre entre el contenido y la barra de scroll.
const SCROLL_GAP: f32 = 16.0;

/// El host se consulta una sola vez, en un hilo: la UI nunca espera a
/// `hostname`. Mientras no llega, se muestra "localhost".
fn host() -> String {
    static HOST: OnceLock<String> = OnceLock::new();
    static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if let Some(h) = HOST.get() {
        return h.clone();
    }
    if !STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        std::thread::spawn(|| {
            let mut cmd = Command::new("hostname");
            crate::updates::hide_console(&mut cmd);
            let h = cmd
                .arg("-s")
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "localhost".to_string());
            let _ = HOST.set(h);
        });
    }
    "localhost".to_string()
}

/// Interruptor redondeado de 34x18 px. Apagado: pista mezcla de surface y
/// foreground con borde, perilla del foreground al 80%. Encendido: pista
/// accent y perilla blanca.
fn switch(ui: &mut Ui, th: &Theme, on: &mut bool, id: Id) {
    let (r, resp) = ui.allocate_exact_size(vec2(34.0, 18.0), Sense::click());
    let (bg, knob) = if *on {
        (th.accent, Color32::WHITE)
    } else {
        (
            theme::mix(th.surface(), th.foreground, 0.18),
            th.foreground.gamma_multiply(0.8),
        )
    };
    ui.painter().rect_filled(r, 9.0, bg);
    ui.painter().rect_stroke(
        r,
        9.0,
        Stroke::new(1.0, th.border()),
        egui::StrokeKind::Inside,
    );
    let knob_x = if *on { r.right() - 9.0 } else { r.left() + 9.0 };
    ui.painter()
        .circle_filled(pos2(knob_x, r.center().y), 6.0, knob);
    if resp.clicked() {
        *on = !*on;
    }
    let _ = id;
}

/// Ancho de un botón de ajustes: texto + 12 px de padding a cada lado.
fn settings_button_width(ui: &Ui, font: &FontId, label: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE)
        .size()
        .x
        + 2.0 * BUTTON_PAD_X
}

/// Botón real de la página de ajustes: borde de 1 px, radio 6, padding
/// 12 px horizontal, 26 px de alto y texto en `color`. El hover tiñe el
/// fondo con un 12 % del color.
fn settings_button(
    ui: &mut Ui,
    th: &Theme,
    font: FontId,
    label: &str,
    color: Color32,
    id: Id,
) -> bool {
    settings_button_resp(ui, th, font, label, color, id).clicked()
}

/// Igual que `settings_button`, pero devuelve la `Response` (para tooltip y cursor).
fn settings_button_resp(
    ui: &mut Ui,
    th: &Theme,
    font: FontId,
    label: &str,
    color: Color32,
    id: Id,
) -> egui::Response {
    let width = settings_button_width(ui, &font, label);
    let (r, resp) = ui.allocate_exact_size(vec2(width, BUTTON_H), Sense::click());
    let bg = if resp.hovered() {
        theme::mix(th.surface(), color, 0.12)
    } else {
        theme::mix(th.surface(), th.foreground, 0.03)
    };
    ui.painter().rect_filled(r, 6.0, bg);
    ui.painter()
        .rect_stroke(r, 6.0, Stroke::new(1.0, color), egui::StrokeKind::Inside);
    ui.painter()
        .text(r.center(), Align2::CENTER_CENTER, label, font, color);
    let _ = id;
    resp
}

/// Fila de ajuste: etiqueta arriba, descripción muted debajo (si la hay),
/// control a la derecha centrado verticalmente y divisor al final de la fila.
fn row_inner(
    ui: &mut Ui,
    app: &App,
    th: &Theme,
    label: &str,
    desc: Option<&str>,
    add_control: impl FnOnce(&mut Ui),
) {
    let lf = inter(app, 0.0);
    let df = inter(app, -2.0);
    // El texto se envuelve antes de la zona del control (190 px + 16 de aire),
    // así una descripción larga nunca pasa por debajo del interruptor.
    let text_w = (ui.available_width() - 206.0).max(120.0);
    let lg = ui
        .painter()
        .layout(label.to_string(), lf, th.foreground, text_w);
    let dg = desc.map(|d| ui.painter().layout(d.to_string(), df, th.muted(), text_w));
    let text_h = lg.size().y + dg.as_ref().map_or(0.0, |g| g.size().y + 2.0);
    let row_h = (text_h + 2.0 * ROW_PAD_Y).max(ROW_H);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::hover());
    let y = r.top() + ROW_PAD_Y;
    let lh = lg.size().y;
    ui.painter().galley(pos2(r.left(), y), lg, th.foreground);
    if let Some(g) = dg {
        ui.painter()
            .galley(pos2(r.left(), y + lh + 2.0), g, th.muted());
    }
    // Zona del control: 190 px de ancho, borde derecho común en r.right()
    // (el mismo de los divisores), centrada verticalmente en la fila completa.
    let control_w = 190.0;
    let control_r = Rect::from_min_max(
        pos2(r.right() - control_w, r.top()),
        pos2(r.right(), r.bottom()),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(control_r)
            .layout(Layout::right_to_left(Align::Center)),
        add_control,
    );
    ui.painter()
        .hline(r.x_range(), r.bottom() + 1.0, Stroke::new(1.0, th.border()));
}

fn row(ui: &mut Ui, app: &App, th: &Theme, label: &str, add_control: impl FnOnce(&mut Ui)) {
    row_inner(ui, app, th, label, None, add_control);
}

fn row_with_desc(
    ui: &mut Ui,
    app: &App,
    th: &Theme,
    label: &str,
    desc: &str,
    add_control: impl FnOnce(&mut Ui),
) {
    row_inner(ui, app, th, label, Some(desc), add_control);
}

/// Stepper en cápsula: botones −/+ con el valor en el centro, todo en una
/// cápsula redondeada. Tipografía Inter en los botones, Inter Medium en el valor.
fn stepper(
    ui: &mut Ui,
    app: &App,
    th: &Theme,
    value: &mut f32,
    min: f32,
    max: f32,
    step: f32,
    id: Id,
    format: impl Fn(f32) -> String,
) {
    let capsule_w = 110.0;
    let btn_w = 30.0;
    let (r, _) = ui.allocate_exact_size(vec2(capsule_w, 28.0), Sense::hover());
    ui.painter().rect_filled(r, 14.0, th.surface2());
    ui.painter().rect_stroke(
        r,
        14.0,
        Stroke::new(1.0, th.border()),
        egui::StrokeKind::Inside,
    );

    let minus_r = Rect::from_min_size(r.min, vec2(btn_w, r.height()));
    let plus_r = Rect::from_min_size(pos2(r.right() - btn_w, r.top()), vec2(btn_w, r.height()));
    let value_r = Rect::from_min_max(
        pos2(minus_r.right(), r.top()),
        pos2(plus_r.left(), r.bottom()),
    );

    let font = inter(app, 0.0);
    let value_font = inter_medium(app, 0.0);

    // Botón menos
    let minus_id = id.with("minus");
    let minus_resp = ui.interact(minus_r, minus_id, Sense::click());
    if minus_resp.clicked() {
        *value = (*value - step).max(min);
    }
    let minus_bg = if minus_resp.hovered() {
        theme::mix(th.surface2(), th.foreground, 0.08)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(minus_r, 14.0, minus_bg);
    ui.painter().text(
        minus_r.center(),
        Align2::CENTER_CENTER,
        "−",
        font.clone(),
        th.foreground,
    );

    // Botón más
    let plus_id = id.with("plus");
    let plus_resp = ui.interact(plus_r, plus_id, Sense::click());
    if plus_resp.clicked() {
        *value = (*value + step).min(max);
    }
    let plus_bg = if plus_resp.hovered() {
        theme::mix(th.surface2(), th.foreground, 0.08)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(plus_r, 14.0, plus_bg);
    ui.painter().text(
        plus_r.center(),
        Align2::CENTER_CENTER,
        "+",
        font,
        th.foreground,
    );

    // Valor centrado
    ui.painter().text(
        value_r.center(),
        Align2::CENTER_CENTER,
        format(*value),
        value_font,
        th.foreground,
    );
}

/// Selector de pocas opciones en cápsula (el activo con el acento del tema).
fn segmented<T: PartialEq + Copy>(ui: &mut Ui, app: &App, th: &Theme, value: &mut T, options: &[(&str, T)], id: Id) {
    let seg_w = 84.0;
    let (r, _) = ui.allocate_exact_size(vec2(seg_w * options.len() as f32, 28.0), Sense::hover());
    ui.painter().rect_filled(r, 14.0, th.surface2());
    ui.painter().rect_stroke(r, 14.0, Stroke::new(1.0, th.border()), egui::StrokeKind::Inside);
    for (i, (label, v)) in options.iter().enumerate() {
        let sr = Rect::from_min_size(r.min + vec2(seg_w * i as f32, 0.0), vec2(seg_w, r.height()));
        let active = *value == *v;
        let resp = ui.interact(sr, id.with(i), Sense::click());
        if active {
            let inner = sr.shrink(2.0);
            ui.painter().rect_filled(inner, 12.0, theme::mix(th.surface2(), th.accent, 0.30));
        } else if resp.hovered() {
            ui.painter().rect_filled(sr.shrink(2.0), 12.0, theme::mix(th.surface2(), th.foreground, 0.08));
        }
        ui.painter().text(
            sr.center(),
            Align2::CENTER_CENTER,
            *label,
            inter(app, 0.0),
            if active { th.foreground } else { th.muted() },
        );
        if resp.clicked() {
            *value = *v;
        }
    }
}

/// Buscador de la página de ajustes: el mismo prompt que el resto de la UI,
/// pero en Inter para no romper la tipografía de Configuración.
fn settings_search(
    ui: &mut Ui,
    app: &App,
    id: Id,
    text: &mut String,
    placeholder: &str,
    width: f32,
) -> egui::Response {
    let th = &app.theme;
    let font = inter(app, -0.5);
    let (rect, _) =
        ui.allocate_exact_size(vec2(width.max(40.0), widgets::SEARCH_H), Sense::hover());
    ui.painter().text(
        pos2(rect.left() + 2.0, rect.center().y),
        Align2::LEFT_CENTER,
        "❯",
        app.font(),
        th.accent,
    );
    let resp = ui.put(
        rect,
        egui::TextEdit::singleline(text)
            .hint_text(
                RichText::new(placeholder)
                    .color(th.muted())
                    .font(font.clone()),
            )
            .font(font)
            .text_color(th.foreground)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                left: widgets::SEARCH_TEXT_X as i8,
                right: 8,
                top: 0,
                bottom: 0,
            }))
            .align(Align2::LEFT_CENTER)
            .desired_width(f32::INFINITY)
            .id(id),
    );
    ui.painter().hline(
        resp.rect.x_range(),
        resp.rect.bottom() - 0.5,
        Stroke::new(1.0, th.border()),
    );
    resp
}

/// Columna izquierda: buscador y lista de secciones, toda en Inter
/// (la activa en Inter Medium).
fn navigation(
    ui: &mut Ui,
    app: &App,
    th: &Theme,
    page: SettingsPage,
    query: &mut String,
    rect: egui::Rect,
) -> SettingsPage {
    ui.painter().rect_filled(rect, 0.0, th.surface());
    ui.painter().vline(
        rect.right() + 0.5,
        rect.y_range(),
        Stroke::new(1.0, th.border()),
    );

    // Mismos bordes izquierdo/derecho que el buscador: rect ± 12 px.
    let search_w = (rect.width() - 24.0).max(40.0);
    let search = Rect::from_min_size(
        rect.min + vec2(12.0, 14.0),
        vec2(search_w, widgets::SEARCH_H),
    );
    ui.scope_builder(UiBuilder::new().max_rect(search), |ui| {
        settings_search(
            ui,
            app,
            Id::new("settings_search"),
            query,
            "Buscar",
            search_w,
        );
    });

    let q = query.trim().to_lowercase();
    let mut y = search.bottom() + 16.0;
    let mut selected = page;
    for &(p, label) in SECTIONS {
        if !q.is_empty() && !label.to_lowercase().contains(&q) {
            continue;
        }
        let r = Rect::from_min_size(pos2(rect.left() + 12.0, y), vec2(rect.width() - 24.0, 30.0));
        let resp = ui.interact(r, Id::new(("settings_section", label)), Sense::click());
        let active = p == page;
        let bg = if active {
            theme::mix(th.surface(), th.accent, 0.35)
        } else if resp.hovered() {
            theme::mix(th.surface(), th.foreground, 0.08)
        } else {
            th.surface()
        };
        ui.painter().rect_filled(r, 6.0, bg);
        let color = if active || resp.hovered() {
            th.foreground
        } else {
            theme::mix(th.muted(), th.foreground, 0.35)
        };
        let font = if active {
            inter_medium(app, 0.0)
        } else {
            inter(app, 0.0)
        };
        ui.painter().text(
            r.left_center() + vec2(12.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            font,
            color,
        );
        if resp.clicked() {
            selected = p;
        }
        y += 34.0;
    }
    selected
}

/// Fila de Cuenta: etiqueta Inter a la izquierda, valor Inter Medium en
/// foreground a la derecha (mono sólo en rutas/comandos) y botón opcional.
fn account_row(
    ui: &mut Ui,
    app: &App,
    th: &Theme,
    label: &str,
    value: &str,
    button: Option<&str>,
    mono_value: bool,
) -> bool {
    let lf = inter(app, 0.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    let label_w = ui
        .painter()
        .layout_no_wrap(label.to_string(), lf.clone(), th.foreground)
        .size()
        .x;
    ui.painter().text(
        r.left_center(),
        Align2::LEFT_CENTER,
        label,
        lf,
        th.foreground,
    );
    // El botón va pegado al borde derecho; el valor, 12 px a su izquierda
    // (o al borde derecho si la fila no tiene control).
    let mut clicked = false;
    let mut value_right = r.right();
    if let Some(caption) = button {
        let bf = inter(app, -1.0);
        let bw = settings_button_width(ui, &bf, caption);
        let b = Rect::from_min_max(
            pos2(r.right() - bw, r.center().y - BUTTON_H / 2.0),
            pos2(r.right(), r.center().y + BUTTON_H / 2.0),
        );
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(b)
                .layout(Layout::right_to_left(Align::Center)),
            |ui| {
                clicked = settings_button(
                    ui,
                    th,
                    bf,
                    caption,
                    th.foreground,
                    Id::new(("account_button", label)),
                );
            },
        );
        value_right = b.left() - 12.0;
    }
    let value_left = r.left() + label_w + 24.0;
    let font = if mono_value {
        app.ui_font(-1.0)
    } else {
        inter_medium(app, -0.5)
    };
    let shown = widgets::truncate_left(
        ui.painter(),
        value,
        font.clone(),
        th.foreground,
        (value_right - value_left).max(40.0),
    );
    let vr = Rect::from_min_max(pos2(value_left, r.top()), pos2(value_right, r.bottom()));
    let _ = ui
        .interact(vr, Id::new(("account_value", label)), Sense::hover())
        .tip(value);
    ui.painter().text(
        pos2(value_right, r.center().y),
        Align2::RIGHT_CENTER,
        shown,
        font,
        th.foreground,
    );
    ui.painter()
        .hline(r.x_range(), r.bottom() + 1.0, Stroke::new(1.0, th.border()));
    clicked
}

fn account(ui: &mut Ui, app: &App, th: &Theme, s: &mut Settings, rect: egui::Rect, cfg: &mut Option<ConfigAction>) {
    let _ = rect;
    let name = &app.user_name;
    let user_host = format!(
        "{}@{}",
        std::env::var("USER").unwrap_or_else(|_| "usuario".to_string()),
        host()
    );
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 80.0), Sense::hover());
    let center = pos2(r.left() + 30.0, r.center().y);
    ui.painter()
        .circle_filled(center, 28.0, theme::mix(th.accent, Color32::BLACK, 0.35));
    ui.painter().text(
        center,
        Align2::CENTER_CENTER,
        crate::model::display_initials(name, s.initials.as_deref()),
        semibold(15.0),
        Color32::WHITE,
    );
    ui.painter().text(
        pos2(r.left() + 72.0, r.center().y - 10.0),
        Align2::LEFT_CENTER,
        name,
        inter_medium(app, 3.0),
        th.foreground,
    );
    ui.painter().text(
        pos2(r.left() + 72.0, r.center().y + 12.0),
        Align2::LEFT_CENTER,
        user_host,
        inter(app, -1.0),
        th.muted(),
    );
    ui.add_space(24.0);

    let mut custom = s.initials.clone().unwrap_or_default();
    row_with_desc(
        ui,
        app,
        th,
        "Iniciales",
        "Déjalo vacío para calcularlas a partir de tu nombre.",
        |ui| {
            let font = inter(app, 0.0);
            let w = &mut ui.visuals_mut().widgets;
            for v in [&mut w.inactive, &mut w.hovered] {
                v.bg_stroke = Stroke::new(1.0, th.border());
            }
            ui.add_sized(
                [60.0, BUTTON_H],
                egui::TextEdit::singleline(&mut custom)
                    .font(font)
                    .char_limit(2)
                    .hint_text(crate::model::name_initials(name))
                    .vertical_align(Align::Center)
                    .horizontal_align(Align::Center),
            );
        },
    );
    let custom = custom.trim().to_string();
    s.initials = if custom.is_empty() { None } else { Some(custom) };

    let ctx = ui.ctx().clone();
    let version = format!("v{}", env!("CARGO_PKG_VERSION"));
    if account_row(ui, app, th, "Versión", &version, Some("Copiar"), false) {
        ctx.copy_text(version.clone());
    }
    let dir = shell::data_dir().to_string_lossy().into_owned();
    if account_row(
        ui,
        app,
        th,
        "Carpeta de datos",
        &dir,
        Some(if cfg!(target_os = "windows") { "Abrir en el Explorador" } else { "Abrir en Finder" }),
        true,
    ) {
        #[cfg(target_os = "windows")]
        let mut open = {
            let mut c = Command::new("explorer");
            c.arg(&dir);
            c
        };
        #[cfg(not(target_os = "windows"))]
        let mut open = {
            let mut c = Command::new("open");
            c.arg(&dir);
            c
        };
        crate::updates::hide_console(&mut open);
        let _ = open.spawn();
    }
    let sh = shell::user_shell();
    account_row(ui, app, th, "Shell", &sh, None, true);
    config_section(ui, app, th, cfg);
}

/// Acción pedida desde «Configuración»; `show` la ejecuta al final del cuadro
/// (los diálogos nativos son modales y abren en el hilo de la interfaz).
#[derive(Clone, Copy, PartialEq)]
enum ConfigAction {
    Exportar,
    Importar,
}

/// Mensaje del último export/import: (texto, éxito). Vive en la memoria de egui.
const CFG_MSG: &str = "cfg_msg";
const CFG_CONFIRM: &str = "cfg_confirm";

/// Sección «Configuración»: exportar e importar los ajustes (solo ajustes).
fn config_section(ui: &mut Ui, app: &App, th: &Theme, cfg: &mut Option<ConfigAction>) {
    let ctx = ui.ctx().clone();
    let confirm: bool = ctx.data_mut(|d| d.get_temp(Id::new(CFG_CONFIRM))).unwrap_or(false);
    let msg: Option<(String, bool)> = ctx.data_mut(|d| d.get_temp(Id::new(CFG_MSG)));
    section_heading(ui, th, "Configuración");
    row_with_desc(
        ui,
        app,
        th,
        "Exportar configuración",
        "Guarda tus ajustes en un archivo para restaurarlos después.",
        |ui| {
            if settings_button(ui, th, inter(app, -1.0), "Exportar…", th.foreground, Id::new("cfg_export")) {
                *cfg = Some(ConfigAction::Exportar);
            }
        },
    );
    row_with_desc(
        ui,
        app,
        th,
        "Importar configuración",
        "Reemplaza tus ajustes; antes se guarda una copia.",
        |ui| {
            if settings_button(ui, th, inter(app, -1.0), "Importar…", th.foreground, Id::new("cfg_import")) {
                ctx.data_mut(|d| d.insert_temp(Id::new(CFG_CONFIRM), true));
                ctx.data_mut(|d| d.remove::<(String, bool)>(Id::new(CFG_MSG)));
            }
        },
    );
    if confirm {
        row_with_desc(
            ui,
            app,
            th,
            "¿Reemplazar tus ajustes?",
            "Se guardará una copia de los actuales en la carpeta de datos.",
            |ui| {
                // right_to_left: el primero queda a la derecha.
                if settings_button(ui, th, inter(app, -1.0), "Elegir archivo…", th.accent, Id::new("cfg_go")) {
                    ctx.data_mut(|d| d.insert_temp(Id::new(CFG_CONFIRM), false));
                    *cfg = Some(ConfigAction::Importar);
                }
                if settings_button(ui, th, inter(app, -1.0), "Cancelar", th.foreground, Id::new("cfg_cancel")) {
                    ctx.data_mut(|d| d.insert_temp(Id::new(CFG_CONFIRM), false));
                }
            },
        );
    }
    if let Some((text, ok)) = msg {
        ui.add_space(8.0);
        ui.label(
            RichText::new(text)
                .font(inter(app, -0.5))
                .color(if ok { th.success() } else { th.error() }),
        );
    }
}

/// Ejecuta la acción de configuración y deja el mensaje para la página.
fn run_config_action(app: &mut App, ctx: &egui::Context, action: ConfigAction) {
    use crate::config_io as c;
    let result: Option<Result<&'static str, c::ErrorConfig>> = match action {
        ConfigAction::Exportar => c::elegir_destino()
            .map(|p| c::exportar_a(&p, &app.settings).map(|_| "Configuración exportada.")),
        ConfigAction::Importar => c::elegir_origen().map(|p| {
            c::importar_desde(&p, &app.settings).map(|nuevo| {
                app.apply_imported_settings(nuevo, ctx);
                "Configuración importada. La anterior quedó respaldada."
            })
        }),
    };
    // Cancelar el diálogo no deja mensaje.
    let msg = result.map(|r| match r {
        Ok(m) => (m.to_string(), true),
        Err(e) => (e.mensaje().to_string(), false),
    });
    ctx.data_mut(|d| match msg {
        Some(m) => {
            d.insert_temp(Id::new(CFG_MSG), m);
        }
        None => d.remove::<(String, bool)>(Id::new(CFG_MSG)),
    });
}

/// Slider de tamaño de fuente: pista con la parte recorrida en accent y
/// perilla rellena, sin el aspecto hueco del slider por defecto.
fn font_slider(ui: &mut Ui, app: &App, th: &Theme, value: &mut f32) {
    let (r, resp) = ui.allocate_exact_size(vec2(190.0, 28.0), Sense::click_and_drag());
    let rail = Rect::from_min_max(
        pos2(r.left() + 6.0, r.center().y - 3.0),
        pos2(r.right() - 38.0, r.center().y + 3.0),
    );
    let t = ((*value - FONT_SIZE_MIN) / (FONT_SIZE_MAX - FONT_SIZE_MIN)).clamp(0.0, 1.0);
    let knob = pos2(rail.left() + rail.width() * t, rail.center().y);
    ui.painter()
        .rect_filled(rail, 3.0, theme::mix(th.surface(), th.foreground, 0.14));
    let filled = Rect::from_min_max(rail.min, pos2(knob.x, rail.max.y));
    if filled.width() > 0.0 {
        ui.painter().rect_filled(filled, 3.0, th.accent);
    }
    ui.painter().circle_filled(knob, 7.0, th.accent);
    ui.painter()
        .circle_stroke(knob, 7.0, Stroke::new(1.0, th.foreground));
    let label = if value.fract() == 0.0 {
        format!("{}", *value as i32)
    } else {
        format!("{}", value)
    };
    ui.painter().text(
        pos2(r.right() - 2.0, r.center().y),
        Align2::RIGHT_CENTER,
        label,
        inter_medium(app, 0.0),
        th.foreground,
    );
    if resp.dragged() || resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            let nt = ((p.x - rail.left()) / rail.width()).clamp(0.0, 1.0);
            *value = (FONT_SIZE_MIN + nt * (FONT_SIZE_MAX - FONT_SIZE_MIN))
                .round()
                .clamp(FONT_SIZE_MIN, FONT_SIZE_MAX);
        }
    }
}

/// Dibuja un encabezado de sección con Inter SemiBold y separación con aire.
fn section_heading(ui: &mut Ui, th: &Theme, title: &str) {
    ui.add_space(28.0);
    ui.label(
        RichText::new(title)
            .font(semibold(16.0))
            .color(th.foreground),
    );
    ui.add_space(4.0);
    ui.painter().hline(
        ui.available_rect_before_wrap().x_range(),
        ui.cursor().top() - 4.0,
        Stroke::new(1.0, th.border()),
    );
    ui.add_space(8.0);
}

fn appearance(
    ui: &mut Ui,
    app: &App,
    th: &Theme,
    s: &mut Settings,
    theme_pick: &mut Option<String>,
    theme_query: &mut String,
    filter: &mut ThemeFilter,
    preview_saver: &mut bool,
) {
    // --- Tema ---
    section_heading(ui, th, "Tema");

    let avail = ui.available_width();
    settings_search(
        ui,
        app,
        Id::new("themes_search"),
        theme_query,
        "Buscar temas…",
        avail,
    );
    ui.add_space(8.0);

    // Filtros en segmentos: Todos · Oscuros · Claros.
    let gap = 8.0;
    let seg_w = (avail - gap * 2.0) / 3.0;
    let seg_row = ui.allocate_exact_size(vec2(avail, 28.0), Sense::hover()).0;
    let all_themes = theme::themes();
    let n_dark = all_themes.iter().filter(|t| t.dark).count();
    for (i, (label, kind)) in [
        (format!("Todos {}", all_themes.len()), ThemeFilter::Todos),
        (format!("Oscuros {}", n_dark), ThemeFilter::Oscuros),
        (format!("Claros {}", all_themes.len() - n_dark), ThemeFilter::Claros),
    ]
    .into_iter()
    .enumerate()
    {
        let r = Rect::from_min_size(
            seg_row.min + vec2((seg_w + gap) * i as f32, 0.0),
            vec2(seg_w, 28.0),
        );
        let active = *filter == kind;
        let resp = ui.interact(r, Id::new(("theme_filter", i)), Sense::click());
        let fill = if active {
            theme::mix(th.surface(), th.accent, 0.30)
        } else if resp.hovered() {
            th.surface2()
        } else {
            theme::mix(th.surface(), th.foreground, 0.04)
        };
        ui.painter().rect_filled(r, 5.0, fill);
        ui.painter().rect_stroke(
            r,
            5.0,
            Stroke::new(
                if active { 1.5 } else { 1.0 },
                if active { th.accent } else { th.border() },
            ),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            &label,
            inter(app, 0.0),
            if active { th.foreground } else { th.muted() },
        );
        if resp.clicked() {
            *filter = kind;
        }
    }
    ui.add_space(16.0);

    let q = theme_query.trim().to_lowercase();
    let all = theme::themes();
    let filtered: Vec<&Theme> = all
        .iter()
        .filter(|t| {
            let matches_filter = match filter {
                ThemeFilter::Todos => true,
                ThemeFilter::Oscuros => t.dark,
                ThemeFilter::Claros => !t.dark,
            };
            let matches_query = q.is_empty()
                || t.name.to_lowercase().contains(&q)
                || theme::display_name(t.name).to_lowercase().contains(&q);
            matches_filter && matches_query
        })
        .collect();
    if filtered.is_empty() {
        ui.label(RichText::new("No hay temas que coincidan.").color(th.muted()));
    }
    let own = theme::own_count();
    let by_name_idx: Vec<(usize, &Theme)> = filtered.iter().map(|t| (all.iter().position(|x| x.name == t.name).unwrap_or(0), *t)).collect();
    let mut groups: [Vec<&Theme>; 2] = [Vec::new(), Vec::new()];
    for (i, t) in by_name_idx {
        groups[(i >= own) as usize].push(t);
    }
    // Voidwalker va primero entre los propios.
    if let Some(p) = groups[0].iter().position(|t| t.name == "Voidwalker") {
        let v = groups[0].remove(p);
        groups[0].insert(0, v);
    }

    // Panel de vista previa: se reserva primero y se pinta al final, cuando ya se sabe qué fila tiene el puntero.
    let gap = 16.0;
    let prev_h = 150.0 + 5.0 + 34.0;
    let wide = avail >= 560.0;
    let (prev_w, list_w) = if wide { (280.0, avail - 280.0 - gap) } else { (avail, avail) };
    let prev_rect_narrow = if wide { None } else { Some(ui.allocate_exact_size(vec2(avail, prev_h), Sense::hover()).0) };
    if !wide {
        ui.add_space(12.0);
    }
    let top = ui.cursor().min;
    let mut hovered: Option<&Theme> = None;
    let list = ui.scope_builder(
        egui::UiBuilder::new().max_rect(Rect::from_min_size(top, vec2(list_w, 10000.0))),
        |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            egui::ScrollArea::vertical()
                .id_salt("themes_list")
                .max_height(336.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let w = ui.available_width();
                    for (gi, group) in groups.iter().enumerate() {
                        if group.is_empty() {
                            continue;
                        }
                        let (hr, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
                        ui.painter().text(
                            hr.left_center() + vec2(8.0, 2.0),
                            Align2::LEFT_CENTER,
                            format!("{} · {}", if gi == 0 { "Propios de Void" } else { "Importados" }, group.len()),
                            inter(app, -2.0),
                            th.muted(),
                        );
                        for t in group {
                            let (r, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click());
                            let selected = t.name == s.theme;
                            if resp.hovered() {
                                hovered = Some(*t);
                                ui.painter().rect_filled(r, 6.0, th.hoverline());
                            } else if selected {
                                ui.painter().rect_filled(r, 6.0, th.surface2());
                            }
                            let cy = r.center().y;
                            let mut x = r.min.x + 8.0;
                            let sw = Rect::from_min_size(pos2(x, cy - 7.0), vec2(22.0, 14.0));
                            ui.painter().rect_filled(sw, 3.0, t.background);
                            ui.painter().rect_stroke(
                                sw,
                                3.0,
                                Stroke::new(1.0, theme::mix(th.background, th.foreground, 0.13)),
                                egui::StrokeKind::Inside,
                            );
                            ui.painter().rect_filled(
                                Rect::from_min_size(sw.min + vec2(4.0, 4.0), vec2(4.0, 6.0)),
                                1.0,
                                t.accent,
                            );
                            x += 22.0 + 8.0;
                            for ci in 1..=6usize {
                                ui.painter().rect_filled(
                                    Rect::from_min_size(pos2(x, cy - 6.0), vec2(6.0, 12.0)),
                                    2.0,
                                    t.ansi[ci],
                                );
                                x += 8.0;
                            }
                            x += 6.0;
                            ui.painter().text(
                                pos2(x, cy),
                                Align2::LEFT_CENTER,
                                theme::display_name(t.name),
                                inter(app, 0.0),
                                th.foreground,
                            );
                            ui.painter().text(
                                pos2(r.max.x - 8.0 - 12.0 - 8.0, cy),
                                Align2::RIGHT_CENTER,
                                if t.dark { "Oscuro" } else { "Claro" },
                                inter(app, -2.0),
                                th.muted(),
                            );
                            if selected {
                                icons::check(
                                    ui.painter(),
                                    Rect::from_center_size(pos2(r.max.x - 8.0 - 6.0, cy), vec2(12.0, 12.0)),
                                    th.accent,
                                    2.0,
                                );
                            }
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                *theme_pick = Some(t.name.to_string());
                            }
                        }
                    }
                });
        },
    );
    let list_h = list.response.rect.height();
    if wide && list_h < prev_h {
        ui.add_space(prev_h - list_h);
    }

    // Vista previa: el tema bajo el puntero, o el que está en uso.
    if let Some(shown) = hovered.or_else(|| all.iter().find(|t| t.name == s.theme)).filter(|_| !filtered.is_empty()) {
        let pr = prev_rect_narrow
            .unwrap_or_else(|| Rect::from_min_size(top + vec2(list_w + gap, 0.0), vec2(prev_w, prev_h)));
        let p = ui.painter();
        let block = Rect::from_min_size(pr.min, vec2(prev_w, 150.0));
        p.rect_filled(block, 8.0, shown.background);
        p.rect_stroke(block, 8.0, Stroke::new(1.0, theme::mix(shown.background, shown.foreground, 0.2)), egui::StrokeKind::Inside);
        let f = FontId::monospace(12.0);
        let dim = theme::mix(shown.foreground, shown.background, 0.4);
        let lines: [Vec<(&str, Color32)>; 6] = [
            vec![("❯ ", shown.accent), ("pnpm --filter api test", shown.foreground)],
            vec![("✓ 48 tests pasaron", shown.ansi[2])],
            vec![("✗ auth.guard.spec.ts · 1 falló", shown.ansi[1])],
            vec![("  esperaba 401, recibió 200", dim)],
            vec![("❯ ", shown.accent), ("git status ", shown.foreground), ("main ", shown.ansi[6]), ("+2 ~1", shown.ansi[3])],
            vec![("❯ ", shown.accent)],
        ];
        let mut y = block.min.y + 12.0;
        for line in &lines {
            let mut x = block.min.x + 14.0;
            for (txt, col) in line {
                let g = p.layout_no_wrap(txt.to_string(), f.clone(), *col);
                let w = g.size().x;
                p.galley(pos2(x, y), g, *col);
                x += w;
            }
            y += 20.0;
        }
        // Cursor de bloque tras el último prompt.
        p.rect_filled(Rect::from_min_size(pos2(block.min.x + 14.0 + 14.5, y - 20.0 + 2.0), vec2(7.0, 15.0)), 1.0, shown.accent);
        let strip = Rect::from_min_size(pr.min + vec2(0.0, 155.0), vec2(prev_w, 5.0));
        let seg = strip.width() / 8.0;
        for (k, ci) in [1usize, 2, 3, 4, 5, 6, 7, 0].iter().enumerate() {
            p.rect_filled(
                Rect::from_min_size(strip.min + vec2(seg * k as f32, 0.0), vec2(seg + 0.5, 5.0)),
                0.0,
                shown.ansi[*ci],
            );
        }
        let foot = Rect::from_min_size(pr.min + vec2(0.0, 160.0), vec2(prev_w, 34.0));
        p.rect_filled(foot, 6.0, th.surface());
        p.text(foot.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, theme::display_name(shown.name), inter(app, 0.0), th.foreground);
        p.text(
            foot.right_center() - vec2(10.0, 0.0),
            Align2::RIGHT_CENTER,
            if shown.name == s.theme { "En uso" } else { "Clic para usar" },
            inter(app, -2.0),
            th.muted(),
        );
    }
    ui.add_space(20.0);

    // --- Barra lateral ---
    section_heading(ui, th, "Barra lateral");

    row_with_desc(
        ui,
        app,
        th,
        "Posición de la barra lateral",
        "Elige en qué lado de la ventana van las pestañas.",
        |ui| {
            segmented(
                ui,
                app,
                th,
                &mut s.sidebar_side,
                &[("Izquierda", SidebarSide::Left), ("Derecha", SidebarSide::Right)],
                Id::new("set_sidebar_side"),
            );
        },
    );

    // --- Texto ---
    section_heading(ui, th, "Texto");

    row(ui, app, th, "Tamaño de fuente", |ui| {
        font_slider(ui, app, th, &mut s.font_size);
    });

    row_with_desc(
        ui,
        app,
        th,
        "Interlineado",
        "Espacio entre líneas de la terminal (1.0 = sin espacio extra).",
        |ui| {
            stepper(
                ui,
                app,
                th,
                &mut s.line_height,
                LINE_HEIGHT_MIN,
                LINE_HEIGHT_MAX,
                LINE_HEIGHT_STEP,
                Id::new("set_line_height"),
                |v| format!("{:.2}", v),
            );
        },
    );

    row_with_desc(
        ui,
        app,
        th,
        "Contraste mínimo del texto",
        "Aclara u oscurece el texto de los programas cuando casi no se distingue del fondo. 1.0 desactiva.",
        |ui| {
            stepper(
                ui,
                app,
                th,
                &mut s.min_contrast,
                MIN_CONTRAST_OFF,
                MIN_CONTRAST_MAX,
                MIN_CONTRAST_STEP,
                Id::new("set_min_contrast"),
                |v| {
                    if v == MIN_CONTRAST_OFF {
                        "Off".to_string()
                    } else {
                        format!("{:.1}", v)
                    }
                },
            );
        },
    );

    // --- Contenido ---
    section_heading(ui, th, "Contenido");

    row_with_desc(
        ui,
        app,
        th,
        "Adaptar los colores de los programas al tema",
        "Convierte los colores fijos (RGB) de programas como Claude Code a la paleta del tema.",
        |ui| switch(ui, th, &mut s.adapt_colors, Id::new("set_adapt_colors")),
    );
    row(ui, app, th, "Separar preguntas y respuestas", |ui| {
        switch(
            ui,
            th,
            &mut s.separate_prompts,
            Id::new("set_separate_prompts"),
        );
    });

    // --- Bloques ---
    section_heading(ui, th, "Bloques");

    row(ui, app, th, "Modo compacto", |ui| {
        switch(ui, th, &mut s.compact_mode, Id::new("set_compact"));
    });
    row(
        ui,
        app,
        th,
        "Mostrar hora y duración en los bloques",
        |ui| {
            switch(
                ui,
                th,
                &mut s.show_block_timestamps,
                Id::new("set_timestamps"),
            );
        },
    );
    row_with_desc(
        ui,
        app,
        th,
        "Mostrar límites de Claude",
        "En la barra de estado, el uso de tu plan de Claude (ventana de 5 horas y semana) con su hora de reinicio. Lee la sesión de Claude Code; nunca la modifica.",
        |ui| switch(ui, th, &mut s.claude_limits, Id::new("set_claude_limits")),
    );

    // --- Paneles ---
    section_heading(ui, th, "Paneles");

    row(ui, app, th, "Atenuar paneles inactivos", |ui| {
        switch(ui, th, &mut s.dim_inactive_panes, Id::new("set_dim"));
    });

    // --- Protector de pantalla ---
    section_heading(ui, th, "Protector de pantalla");

    row_with_desc(
        ui,
        app,
        th,
        "Activar el protector",
        "Tapa la ventana con una animación cuando no la usas. Los comandos siguen corriendo debajo; cualquier tecla o movimiento del ratón lo cierra.",
        |ui| switch(ui, th, &mut s.protector_activo, Id::new("set_protector")),
    );
    row_with_desc(ui, app, th, "Esperar antes de mostrarlo", "Minutos sin teclado ni ratón en la ventana.", |ui| {
        let start = PROTECTOR_MINUTOS.iter().position(|m| *m >= s.protector_minutos).unwrap_or(2) as f32;
        let mut idx = start;
        stepper(ui, app, th, &mut idx, 0.0, (PROTECTOR_MINUTOS.len() - 1) as f32, 1.0, Id::new("set_protector_min"), |v| {
            format!("{} min", PROTECTOR_MINUTOS[v as usize])
        });
        if idx != start {
            s.protector_minutos = PROTECTOR_MINUTOS[idx as usize];
        }
    });
    row_with_desc(ui, app, th, "Velocidad de la animación", "Giro del disco y de la esfera, y parpadeo de las estrellas.", |ui| {
        stepper(ui, app, th, &mut s.protector_velocidad, 0.5, 1.5, 0.5, Id::new("set_protector_vel"), |v| {
            if v < 0.75 { "Lenta" } else if v > 1.25 { "Rápida" } else { "Normal" }.to_string()
        });
    });
    row_with_desc(
        ui,
        app,
        th,
        "Estrellas fugaces",
        "De vez en cuando cruza una por el fondo.",
        |ui| switch(ui, th, &mut s.protector_estrellas_fugaces, Id::new("set_protector_fugaces")),
    );
    row_with_desc(
        ui,
        app,
        th,
        "Mostrar la hora",
        "La hora y el aviso para volver, al pie de la pantalla.",
        |ui| switch(ui, th, &mut s.protector_reloj, Id::new("set_protector_reloj")),
    );
    row_with_desc(ui, app, th, "Probar el protector", "Lo muestra ahora; se cierra con cualquier tecla o movimiento.", |ui| {
        let font = inter(app, 0.0);
        if settings_button(ui, th, font, "Probar ahora", th.foreground, Id::new("set_protector_probar")) {
            *preview_saver = true;
        }
    });
}

fn features(ui: &mut Ui, app: &App, th: &Theme, s: &mut Settings, clear_history: &mut bool) {
    section_heading(ui, th, "Sesión");

    row_with_desc(
        ui,
        app,
        th,
        "Restaurar ventanas, pestañas y paneles al inicio",
        "Las pestañas, paneles divididos, sus carpetas y sus bloques vuelven cuando la app se abre de nuevo.",
        |ui| switch(ui, th, &mut s.restore_session, Id::new("set_restore")),
    );

    row_with_desc(
        ui,
        app,
        th,
        "Cerrar el panel al salir del intérprete",
        "Al escribir exit, el panel o la pestaña se cierran como en otras terminales.",
        |ui| switch(ui, th, &mut s.close_on_exit, Id::new("set_close_on_exit")),
    );

    section_heading(ui, th, "Terminal desplegable");

    row_with_desc(
        ui,
        app,
        th,
        "Atajo global para mostrar u ocultar Void",
        "Funciona desde cualquier app: si Void está al frente se oculta, si no, aparece con el cursor listo para escribir.",
        |ui| switch(ui, th, &mut s.quake_enabled, Id::new("set_quake_enabled")),
    );

    if s.quake_enabled {
        row_with_desc(
            ui,
            app,
            th,
            "Atajo",
            "Elige una combinación que no use otra app.",
            |ui| {
                let font = inter(app, 0.0);
                ui.horizontal(|ui| {
                    for (value, label) in crate::quake::HOTKEY_CHOICES {
                        let color = if s.quake_hotkey == *value { th.accent } else { th.muted() };
                        if settings_button(ui, th, font.clone(), label, color, Id::new(("set_quake_key", *value))) {
                            s.quake_hotkey = value.to_string();
                        }
                    }
                });
            },
        );
        if let Some(err) = app.quake.as_ref().and_then(|q| q.error.as_deref()) {
            ui.label(egui::RichText::new(err).color(th.error()).font(inter(app, 0.0)));
        }
        row_with_desc(
            ui,
            app,
            th,
            "Desplegar desde arriba (estilo Quake)",
            "Al mostrarla, la ventana ocupa la mitad superior de la pantalla, a todo el ancho y siempre encima de las demás.",
            |ui| switch(ui, th, &mut s.quake_dropdown, Id::new("set_quake_dropdown")),
        );
    }

    #[cfg(windows)]
    {
        section_heading(ui, th, "Explorador");
        row_with_desc(
            ui,
            app,
            th,
            "Abrir en Void desde el Explorador",
            "Agrega «Abrir en Void» al menú del clic derecho sobre una carpeta o su fondo.",
            |ui| switch(ui, th, &mut s.explorer_menu, Id::new("set_explorer_menu")),
        );
        if let Some(err) = app.explorer_menu_error.as_deref() {
            ui.label(egui::RichText::new(err).color(th.error()).font(inter(app, 0.0)));
        }
    }

    section_heading(ui, th, "Avisos");

    row_with_desc(
        ui,
        app,
        th,
        "Avisar cuando termina un comando",
        "Notificación del sistema con sonido, rebote del ícono en el Dock y un punto en la pestaña: verde si salió bien, rojo si falló.",
        |ui| switch(ui, th, &mut s.notify_on_finish, Id::new("set_notify_on_finish")),
    );

    if s.notify_on_finish {
        row_with_desc(
            ui,
            app,
            th,
            "Duración mínima del comando",
            "Solo avisa si el comando tardó al menos este tiempo. 0 s avisa de todos.",
            |ui| {
                stepper(
                    ui,
                    app,
                    th,
                    &mut s.notify_min_secs,
                    0.0,
                    NOTIFY_MIN_SECS_MAX,
                    NOTIFY_MIN_SECS_STEP,
                    Id::new("set_notify_min_secs"),
                    |v| format!("{v:.0} s"),
                );
            },
        );

        let buf_id = Id::new("set_notify_ignore_text");
        let mut text: String = ui
            .ctx()
            .data_mut(|d| d.get_temp::<String>(buf_id))
            .filter(|t| crate::notify::parse_ignore_list(t) == s.notify_ignore)
            .unwrap_or_else(|| s.notify_ignore.join(", "));
        row_with_desc(
            ui,
            app,
            th,
            "No notificar estos comandos",
            "Separados por coma. Igual avisa si el comando hace algo más (por ejemplo cd app && make).",
            |ui| {
                let font = inter(app, 0.0);
                ui.horizontal(|ui| {
                    if settings_button(
                        ui,
                        th,
                        font.clone(),
                        "Restablecer",
                        th.muted(),
                        Id::new("set_notify_ignore_reset"),
                    ) {
                        s.notify_ignore = crate::model::default_notify_ignore();
                        text = s.notify_ignore.join(", ");
                    }
                    let w = &mut ui.visuals_mut().widgets;
                    for v in [&mut w.inactive, &mut w.hovered] {
                        v.bg_stroke = Stroke::new(1.0, th.border());
                    }
                    let resp = ui.add_sized(
                        [240.0, BUTTON_H],
                        egui::TextEdit::singleline(&mut text)
                            .font(font)
                            .vertical_align(Align::Center),
                    );
                    if resp.changed() {
                        s.notify_ignore = crate::notify::parse_ignore_list(&text);
                    }
                });
            },
        );
        ui.ctx().data_mut(|d| d.insert_temp(buf_id, text));
    }

    section_heading(ui, th, "Portapapeles");

    row_with_desc(
        ui,
        app,
        th,
        "Permitir que los programas copien al portapapeles (OSC 52)",
        "Los programas pueden usar OSC 52 para escribir texto en el portapapeles. Nunca se responde a las lecturas.",
        |ui| switch(ui, th, &mut s.allow_osc52, Id::new("set_allow_osc52")),
    );

    section_heading(ui, th, "Enlaces");

    row_with_desc(
        ui,
        app,
        th,
        "Comando para abrir archivos",
        "Usa {file} y {line}.",
        |ui| {
            let font = inter(app, 0.0);
            let w = &mut ui.visuals_mut().widgets;
            for v in [&mut w.inactive, &mut w.hovered] {
                v.bg_stroke = Stroke::new(1.0, th.border());
            }
            ui.add_sized(
                [240.0, BUTTON_H],
                egui::TextEdit::singleline(&mut s.editor_command)
                    .font(font)
                    .hint_text(crate::links::DEFAULT_EDITOR_COMMAND)
                    .vertical_align(Align::Center),
            );
        },
    );

    section_heading(ui, th, "Reanudación");

    row_with_desc(
        ui,
        app,
        th,
        "Reanudar Claude Code al volver a abrir",
        "Si Claude Code estaba corriendo al cerrar, se relanza con claude --continue al abrir de nuevo.",
        |ui| switch(ui, th, &mut s.resume_claude, Id::new("set_resume_claude")),
    );

    claude_skill(ui, app, th);
    claude_hooks(ui, app, th);

    section_heading(ui, th, "Entrada");

    row(
        ui,
        app,
        th,
        "Mostrar autocompletado del historial (→ para aceptar)",
        |ui| {
            switch(ui, th, &mut s.autosuggestions, Id::new("set_autosuggest"));
        },
    );

    section_heading(ui, th, "Historial");

    row_with_desc(
        ui,
        app,
        th,
        "Importar historial de zsh/bash",
        "Usa los comandos de tu terminal anterior para sugerencias y búsqueda.",
        |ui| switch(ui, th, &mut s.import_shell_history, Id::new("set_import_history")),
    );

    let own = app.history.own_count();
    let count_text = if s.import_shell_history && app.history.imported_count() > 0 {
        format!(
            "{} en Void · {} importados de {}",
            thousands(own),
            thousands(app.history.imported_count()),
            app.history.imported_shell_label()
        )
    } else {
        format!("{} en Void", thousands(own))
    };
    row_with_desc(
        ui,
        app,
        th,
        "Comandos en el historial",
        "Para sugerencias y búsqueda.",
        |ui| {
            ui.label(
                RichText::new(count_text)
                    .font(inter_medium(app, 0.0))
                    .color(th.foreground),
            );
        },
    );
    if settings_button(
        ui,
        th,
        inter(app, 0.0),
        "Limpiar historial de comandos",
        th.error(),
        Id::new("clear_history"),
    ) {
        *clear_history = true;
    }
    if s.import_shell_history {
        ui.label(
            RichText::new("Borra todo el historial. No se vuelve a importar de zsh/bash al limpiar; apaga y enciende la opción si quieres traerlo de nuevo.")
                .font(inter(app, -1.0))
                .color(th.muted()),
        );
    }
}

/// Sección "Claude Code": estado de la skill de Void y botón para
/// instalarla o actualizarla. El estado se relee del disco cada 2 s como
/// mucho, así refleja también una instalación hecha desde `ctl install-skill`.
fn claude_skill(ui: &mut Ui, app: &App, th: &Theme) {
    use crate::control::skill::{self, SkillStatus};

    section_heading(ui, th, "Claude Code");
    let Some(home) = dirs::home_dir() else {
        ui.label(
            RichText::new("No se encontró la carpeta de usuario, así que no se puede instalar la skill.")
                .font(inter(app, -1.0))
                .color(th.muted()),
        );
        return;
    };

    let ctx = ui.ctx().clone();
    let now = ui.input(|i| i.time);
    let status_id = Id::new("claude_skill_status");
    let msg_id = Id::new("claude_skill_msg");
    let cached: Option<(f64, SkillStatus)> = ctx.data_mut(|d| d.get_temp(status_id));
    let mut status = match cached {
        Some((t, st)) if now - t < 2.0 => st,
        _ => {
            let st = skill::status(&home);
            ctx.data_mut(|d| d.insert_temp(status_id, (now, st)));
            st
        }
    };

    let state = match status {
        SkillStatus::Missing => "Todavía no está instalada.",
        SkillStatus::Outdated => "La instalada es de otra versión de Void; actualízala.",
        SkillStatus::Installed => "Instalada en ~/.claude/skills/void-rift.",
    };
    let desc = format!(
        "Permite que Claude Code abra pestañas, levante servidores y prepare workspaces en Void. Cada acción la apruebas aquí. {state}"
    );
    let label = match status {
        SkillStatus::Missing => "Instalar",
        SkillStatus::Outdated => "Actualizar",
        SkillStatus::Installed => "Reinstalar",
    };
    let color = if status == SkillStatus::Installed { th.foreground } else { th.accent };
    let mut clicked = false;
    row_with_desc(ui, app, th, "Skill de Void para Claude Code", &desc, |ui| {
        clicked = settings_button(ui, th, inter(app, 0.0), label, color, Id::new("install_skill"));
    });

    if clicked {
        let msg: (bool, String) = match skill::install(&home) {
            Ok(_) => {
                status = SkillStatus::Installed;
                (
                    true,
                    "Lista. Abre claude en una pestaña de Void y pídele, por ejemplo, que te prepare un workspace."
                        .to_string(),
                )
            }
            Err(e) => {
                status = skill::status(&home);
                (false, format!("No se pudo instalar la skill: {e}"))
            }
        };
        ctx.data_mut(|d| {
            d.insert_temp(status_id, (now, status));
            d.insert_temp(msg_id, msg);
        });
    }
    if let Some((ok, msg)) = ctx.data_mut(|d| d.get_temp::<(bool, String)>(msg_id)) {
        ui.add_space(6.0);
        ui.label(
            RichText::new(msg)
                .font(inter(app, -1.0))
                .color(if ok { th.muted() } else { th.error() }),
        );
    }
}

/// Fila «Mostrar cuándo Claude está trabajando»: activa o quita los hooks de
/// Claude Code en ~/.claude/settings.json. Solo actúa al pulsar el botón.
fn claude_hooks(ui: &mut Ui, app: &App, th: &Theme) {
    use crate::control::claude_hooks::{self as hooks, HooksStatus};

    let Some(home) = dirs::home_dir() else { return };
    let ctx = ui.ctx().clone();
    let now = ui.input(|i| i.time);
    let status_id = Id::new("claude_hooks_status");
    let msg_id = Id::new("claude_hooks_msg");
    let cached: Option<(f64, HooksStatus)> = ctx.data_mut(|d| d.get_temp(status_id));
    let mut status = match cached {
        Some((t, st)) if now - t < 2.0 => st,
        _ => {
            let st = hooks::status(&home);
            ctx.data_mut(|d| d.insert_temp(status_id, (now, st)));
            st
        }
    };

    let desc = match status {
        HooksStatus::Installed => "Void muestra la barra de actividad mientras Claude Code trabaja y avisa cuando te necesita. Hay hooks en ~/.claude/settings.json; desactívalo para quitarlos.",
        HooksStatus::Outdated => "Los hooks de ~/.claude/settings.json son de otra versión de Void; vuelve a activarlos para actualizarlos.",
        HooksStatus::NotInstalled => "La barra de la pestaña se mueve solo mientras Claude Code trabaja, y avisa cuando te necesita. Añade hooks a ~/.claude/settings.json; puedes quitarlos aquí.",
    };
    let label = match status {
        HooksStatus::Installed => "Desactivar",
        HooksStatus::Outdated => "Actualizar",
        HooksStatus::NotInstalled => "Activar",
    };
    let color = if status == HooksStatus::NotInstalled { th.accent } else { th.foreground };
    let mut clicked = false;
    row_with_desc(ui, app, th, "Mostrar cuándo Claude está trabajando", desc, |ui| {
        clicked = settings_button(ui, th, inter(app, 0.0), label, color, Id::new("toggle_claude_hooks"));
    });

    if clicked {
        let res = if status == HooksStatus::Installed { hooks::uninstall(&home) } else { hooks::install(&home) };
        status = hooks::status(&home);
        let msg: (bool, String) = match res {
            Ok(()) => (true, "Listo. Las sesiones de Claude ya abiertas lo aplican al reiniciarlas.".to_string()),
            Err(e) => (false, e),
        };
        ctx.data_mut(|d| {
            d.insert_temp(status_id, (now, status));
            d.insert_temp(msg_id, msg);
        });
    }
    if let Some((ok, msg)) = ctx.data_mut(|d| d.get_temp::<(bool, String)>(msg_id)) {
        ui.add_space(6.0);
        ui.label(RichText::new(msg).font(inter(app, -1.0)).color(if ok { th.muted() } else { th.error() }));
    }
}

/// Miles con punto: 1043 → "1.043".
fn thousands(n: usize) -> String {
    let d = n.to_string();
    let mut out = String::new();
    for (i, c) in d.chars().enumerate() {
        if i > 0 && (d.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

fn keyboard(ui: &mut Ui, app: &App, th: &Theme) {
    egui::Grid::new("settings_keys")
        .num_columns(2)
        .spacing(vec2(40.0, 6.0))
        .striped(true)
        .show(ui, |ui| {
            for a in ACTIONS.iter().filter(|a| !a.keys.is_empty()) {
                ui.label(RichText::new(a.name).font(inter(app, 0.0)));
                ui.label(
                    RichText::new(widgets::shortcut_label(a.keys).as_ref())
                        .font(app.ui_font(0.0))
                        .color(th.foreground),
                );
                ui.end_row();
            }
            ui.label(RichText::new("Paleta de comandos").font(inter(app, 0.0)));
            ui.label(
                RichText::new(widgets::shortcut_label("⌘P").as_ref())
                    .font(app.ui_font(0.0))
                    .color(th.foreground),
            );
            ui.end_row();
            ui.label(RichText::new("Activar pestaña 1…8 / última pestaña").font(inter(app, 0.0)));
            ui.label(
                RichText::new(widgets::shortcut_label("⌘1…⌘8 / ⌘9").as_ref())
                    .font(app.ui_font(0.0))
                    .color(th.foreground),
            );
            ui.end_row();
            ui.label(RichText::new("Aceptar autocompletado").font(inter(app, 0.0)));
            ui.label(
                RichText::new("→")
                    .font(app.ui_font(0.0))
                    .color(th.foreground),
            );
            ui.end_row();
            ui.label(RichText::new("Menú de historial").font(inter(app, 0.0)));
            ui.label(
                RichText::new("↑")
                    .font(app.ui_font(0.0))
                    .color(th.foreground),
            );
            ui.end_row();
            ui.label(RichText::new("Nueva línea en la entrada").font(inter(app, 0.0)));
            ui.label(
                RichText::new(widgets::shortcut_label("⇧Enter").as_ref())
                    .font(app.ui_font(0.0))
                    .color(th.foreground),
            );
            ui.end_row();
        });
}

fn privacy(
    ui: &mut Ui,
    app: &App,
    th: &Theme,
    s: &mut Settings,
    clear_history: &mut bool,
    check_now: &mut bool,
) {
    ui.label(
        RichText::new("Void no envía datos a ningún servidor. Tu historial, pestañas y configuración se guardan sólo en este equipo.")
            .color(th.muted())
            .size(13.0),
    );
    ui.add_space(24.0);
    row(ui, app, th, "Borrar historial de comandos", |ui| {
        if settings_button(
            ui,
            th,
            inter(app, 0.0),
            "Borrar",
            th.error(),
            Id::new("privacy_clear_history"),
        ) {
            *clear_history = true;
        }
    });
    section_heading(ui, th, "Actualizaciones");
    row_with_desc(
        ui,
        app,
        th,
        "Buscar actualizaciones",
        "Consulta una vez al día en GitHub si hay una versión nueva. No se envía ningún dato tuyo.",
        |ui| switch(ui, th, &mut s.check_updates, Id::new("set_check_updates")),
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if settings_button(
            ui,
            th,
            inter(app, 0.0),
            "Buscar ahora",
            th.foreground,
            Id::new("check_updates_now"),
        ) {
            *check_now = true;
        }
        if let Some(msg) = &app.updates.status {
            ui.add_space(8.0);
            ui.label(RichText::new(msg).font(inter(app, -1.0)).color(th.muted()));
        }
    });
}

/// Personas de «Creado por»: (nombre, usuario, URL, rol).
/// El repo fuente (roydev-dw/Promsole) es privado, así que la lista no se
/// puede leer en ejecución: se actualiza a mano con
/// `gh api repos/roydev-dw/Promsole/contributors`.
const PEOPLE: &[(&str, &str, &str, &str)] = &[
    ("Gustavo Pezzini", "roydev-dw", "https://github.com/roydev-dw", "Diseño y desarrollo"),
    ("Jonathan Leiva", "jonathanleivag", "https://github.com/jonathanleivag", "Contribuidores"),
];

const LINKS: &[(&str, &str)] = &[
    ("Reportar un problema", "https://github.com/roydev-dw/void-rift-releases/issues/new"),
    ("Licencia MIT", "https://github.com/roydev-dw/void-rift-releases/blob/main/LICENSE"),
];

/// Cuántas versiones de CHANGELOG.md se muestran en «Novedades».
const NOVEDADES_N: usize = 3;

/// Plataforma que se muestra junto a la versión. Cada binario solo conoce su
/// propia arquitectura (el de macOS se distribuye universal).
fn platform_label() -> &'static str {
    if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") { "macOS · Apple Silicon" } else { "macOS · Intel" }
    } else if cfg!(windows) {
        "Windows x64"
    } else {
        "Linux"
    }
}

/// Lee las `n` primeras versiones del CHANGELOG: secciones `## x.y.z` con
/// viñetas `- `. Tolera líneas en blanco y une las líneas de continuación.
fn parse_novedades(md: &str, n: usize) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for line in md.lines().map(str::trim) {
        if let Some(v) = line.strip_prefix("## ") {
            if out.len() == n {
                break;
            }
            out.push((v.trim().to_string(), Vec::new()));
        } else if let Some((_, items)) = out.last_mut() {
            if let Some(b) = line.strip_prefix("- ") {
                items.push(b.trim().to_string());
            } else if !line.is_empty() {
                if let Some(last) = items.last_mut() {
                    last.push(' ');
                    last.push_str(line);
                }
            }
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum UpdateTone {
    Ok,
    New,
    Muted,
}

/// Texto y tono del estado de actualización de «Acerca de».
fn update_status(
    checking: bool,
    pending: Option<&str>,
    started: bool,
    failed: bool,
    auto_check: bool,
) -> (String, UpdateTone) {
    if checking {
        ("Buscando…".into(), UpdateTone::Muted)
    } else if let Some(v) = pending {
        if started {
            ("Actualizando: al terminar, cierra y vuelve a abrir Void".into(), UpdateTone::Muted)
        } else {
            (format!("Hay una versión nueva: {v}"), UpdateTone::New)
        }
    } else if failed {
        ("Sin conexión".into(), UpdateTone::Muted)
    } else if !auto_check {
        ("Búsqueda automática desactivada".into(), UpdateTone::Muted)
    } else {
        ("Estás al día".into(), UpdateTone::Ok)
    }
}

/// Icono de la app como textura (se decodifica una sola vez).
fn app_icon(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let id = Id::new("about_icon_tex");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(t);
    }
    let img = image::load_from_memory(include_bytes!("../assets/icon-256.png")).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let tex = ctx.load_texture(
        "about_icon",
        egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()),
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}

/// Etiqueta de botón: la completa si cabe en el ancho disponible, si no la corta.
fn fit_label<'a>(ui: &Ui, font: &FontId, full: &'a str, short: &'a str) -> &'a str {
    if settings_button_width(ui, font, full) <= ui.available_width() { full } else { short }
}

/// Texto que abre una URL: acento al pasar el puntero, cursor de mano y
/// tooltip con la dirección.
fn link_text(ui: &mut Ui, th: &Theme, font: FontId, text: &str, url: &str) {
    let g = ui.painter().layout_no_wrap(text.to_string(), font, th.foreground);
    let (r, resp) = ui.allocate_exact_size(g.size(), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(url);
    let col = if resp.hovered() { th.accent } else { th.foreground };
    ui.painter().galley(r.min, g, col);
    if resp.hovered() {
        ui.painter().hline(r.x_range(), r.bottom() - 1.0, Stroke::new(1.0, col));
    }
    if resp.clicked() {
        crate::updates::open_url(url);
    }
}

/// Fila «rol → persona». Si no caben en una línea, la persona baja debajo.
fn person_row(ui: &mut Ui, app: &App, th: &Theme, role: &str, text: &str, url: &str) {
    let font = inter(app, 0.0);
    let w = ui.available_width();
    let rw = ui.painter().layout_no_wrap(role.to_string(), font.clone(), th.foreground).size().x;
    let tw = ui.painter().layout_no_wrap(text.to_string(), font.clone(), th.foreground).size().x;
    let one_line = rw + tw + 24.0 <= w;
    let line_h = ui.painter().layout_no_wrap("A".into(), font.clone(), th.foreground).size().y;
    let h = if one_line { ROW_H - 12.0 } else { 2.0 * line_h + 2.0 * ROW_PAD_Y + 4.0 };
    let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let mut child = ui.new_child(UiBuilder::new().max_rect(r).layout(Layout::top_down(Align::Min)));
    if one_line {
        ui.painter().text(pos2(r.left(), r.center().y), Align2::LEFT_CENTER, role, font.clone(), th.foreground);
        let lr = Rect::from_center_size(pos2(r.right() - tw / 2.0, r.center().y), vec2(tw, line_h));
        let mut c = ui.new_child(UiBuilder::new().max_rect(lr));
        link_text(&mut c, th, font, text, url);
    } else {
        ui.painter().text(pos2(r.left(), r.top() + ROW_PAD_Y), Align2::LEFT_TOP, role, font.clone(), th.muted());
        child.add_space(ROW_PAD_Y + line_h + 4.0);
        link_text(&mut child, th, font, text, url);
    }
    ui.painter().hline(r.x_range(), r.bottom() + 1.0, Stroke::new(1.0, th.border()));
}

fn about(ui: &mut Ui, app: &App, th: &Theme, check_now: &mut bool, do_update: &mut bool) {
    // ---- Cabecera: icono, nombre, lema, versión y estado de actualización.
    ui.horizontal_top(|ui| {
        match app_icon(ui.ctx()) {
            Some(tex) => {
                ui.add(egui::Image::new(&tex).fit_to_exact_size(vec2(64.0, 64.0)));
            }
            None => {
                ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
            }
        }
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.label(RichText::new("Void").font(semibold(24.0)).color(th.foreground));
            ui.label(
                RichText::new("Terminal de bloques simple para el día a día.")
                    .font(inter(app, 0.0))
                    .color(th.muted()),
            );
        });
    });
    ui.add_space(14.0);
    let pending = app.updates.pending().map(|r| r.version.clone());
    let started = app.updates.update_started;
    let checking = app.updates.checking();
    let (text, tone) = update_status(
        checking,
        pending.as_deref(),
        started,
        app.updates.failed,
        app.settings.check_updates,
    );
    ui.horizontal_wrapped(|ui| {
        let mut pill = format!("v{} · {}", crate::updates::CURRENT, platform_label());
        let pf = FontId::monospace(12.0);
        let mut g = ui.painter().layout_no_wrap(pill.clone(), pf.clone(), th.foreground);
        // Ventana estrecha: solo la versión (la plataforma queda en el tooltip).
        let narrow = g.size().x + 16.0 > ui.available_width();
        if narrow {
            pill = format!("v{}", crate::updates::CURRENT);
            g = ui.painter().layout_no_wrap(pill, pf, th.foreground);
        }
        let (r, resp) = ui.allocate_exact_size(g.size() + vec2(16.0, 8.0), Sense::hover());
        if narrow {
            resp.tip(platform_label());
        }
        ui.painter().rect_filled(r, 6.0, th.surface2());
        ui.painter().rect_stroke(r, 6.0, Stroke::new(1.0, th.border()), egui::StrokeKind::Inside);
        ui.painter().galley(r.center() - g.size() / 2.0, g, th.foreground);
        ui.add_space(6.0);
        let col = match tone {
            UpdateTone::Ok => th.success(),
            UpdateTone::New => th.accent,
            UpdateTone::Muted => th.muted(),
        };
        ui.label(RichText::new(text).font(inter(app, -1.0)).color(col));
    });
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        if pending.is_some() && !started {
            if settings_button(ui, th, inter(app, 0.0), "Actualizar", th.accent, Id::new("about_update")) {
                *do_update = true;
            }
        }
        let f = inter(app, 0.0);
        let label = if checking { "Buscando…" } else { fit_label(ui, &f, "Buscar actualizaciones", "Buscar") };
        let r = settings_button_resp(ui, th, inter(app, 0.0), label, th.foreground, Id::new("about_check"));
        if r.clicked() && !checking {
            *check_now = true;
        }
    });

    // ---- Novedades: las últimas versiones del CHANGELOG (embebido al compilar).
    section_heading(ui, th, "Novedades");
    let bf = inter(app, 0.0);
    for (i, (version, items)) in parse_novedades(include_str!("../CHANGELOG.md"), NOVEDADES_N).iter().enumerate() {
        if i > 0 {
            ui.add_space(14.0);
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(version).font(semibold(14.0)).color(th.foreground));
            if version == crate::updates::CURRENT {
                ui.label(RichText::new("esta versión").font(inter(app, -1.0)).color(th.muted()));
            }
        });
        ui.add_space(4.0);
        for item in items {
            let w = ui.available_width();
            let g = ui.painter().layout(item.clone(), bf.clone(), th.foreground, (w - 16.0).max(80.0));
            let (r, _) = ui.allocate_exact_size(vec2(w, g.size().y + 3.0), Sense::hover());
            ui.painter().text(r.left_top() + vec2(4.0, 0.0), Align2::LEFT_TOP, "•", bf.clone(), th.muted());
            ui.painter().galley(r.left_top() + vec2(16.0, 0.0), g, th.foreground);
        }
    }
    ui.add_space(10.0);
    let all = crate::updates::RELEASES_URL;
    let f = inter(app, 0.0);
    let label = fit_label(ui, &f, "Ver todas las novedades", "Ver todas");
    let r = settings_button_resp(ui, th, inter(app, 0.0), label, th.foreground, Id::new("about_notes"));
    if r.on_hover_cursor(egui::CursorIcon::PointingHand).tip(all).clicked() {
        crate::updates::open_url(all);
    }

    // ---- Creado por
    section_heading(ui, th, "Creado por");
    for (name, handle, url, role) in PEOPLE {
        person_row(ui, app, th, role, &format!("{name} · {handle}"), url);
    }

    // ---- Enlaces
    section_heading(ui, th, "Enlaces");
    let latest = format!("{}/latest", crate::updates::RELEASES_URL);
    ui.horizontal_wrapped(|ui| {
        let mut links: Vec<(&str, &str)> = vec![("Página de descargas", latest.as_str())];
        links.extend(LINKS.iter().copied());
        for (label, url) in links {
            let r = settings_button_resp(ui, th, inter(app, 0.0), label, th.foreground, Id::new(("about_link", label)));
            if r.on_hover_cursor(egui::CursorIcon::PointingHand).tip(url).clicked() {
                crate::updates::open_url(url);
            }
        }
    });
    ui.add_space(24.0);
}

/// Dibuja la vista de configuración dentro del `CentralPanel`.
pub fn show(app: &mut App, ui: &mut egui::Ui, rect: egui::Rect) {
    let ctx = ui.ctx().clone();
    let th = app.theme.clone();
    let page = app.settings_view.unwrap_or_default();
    let mut s = app.settings.clone();
    // Estado de los buscadores y del filtro: vive en la memoria de egui para
    // que sobreviva entre cuadros (antes se recreaba en cada cuadro).
    let mut query: String = ctx.data_mut(|d| d.get_temp(Id::new("settings_nav_query"))).unwrap_or_default();
    let mut theme_query: String = ctx.data_mut(|d| d.get_temp(Id::new("settings_theme_query"))).unwrap_or_default();
    let mut theme_filter: ThemeFilter = ctx
        .data_mut(|d| d.get_temp(Id::new("settings_theme_filter")))
        .unwrap_or_else(|| app.debug_theme_filter.unwrap_or(ThemeFilter::Todos));
    let mut theme_pick: Option<String> = None;
    let mut clear_history = false;
    let mut check_now = false;
    let mut do_update = false;
    let mut preview_saver = false;
    let mut config_action: Option<ConfigAction> = None;

    // ------------------------------------------------------ título centrado
    let header = egui::Rect::from_min_size(rect.min, vec2(rect.width(), 36.0));
    ui.painter().rect_filled(header, 0.0, th.surface());
    ui.painter().text(
        header.center(),
        Align2::CENTER_CENTER,
        "Configuración",
        inter(app, 1.0),
        th.muted(),
    );
    ui.painter().hline(
        header.x_range(),
        header.bottom() - 0.5,
        Stroke::new(1.0, th.border()),
    );

    let body = egui::Rect::from_min_max(pos2(rect.min.x, header.bottom()), rect.max);
    let nav_w = 210.0_f32.min(body.width() * 0.4);
    let nav_rect = egui::Rect::from_min_size(body.min, vec2(nav_w, body.height()));

    // ----------------------------------------------------- columna izquierda
    let selected = navigation(ui, app, &th, page, &mut query, nav_rect);

    // ------------------------------------------------------------ contenido
    let outer = egui::Rect::from_min_max(pos2(body.min.x + nav_w, body.top()), body.max);
    // Columna a todo el ancho del panel: mismo margen a ambos lados (la barra
    // de scroll ocupa parte del derecho, ver SCROLL_GAP).
    let inner_w = (outer.width() - 2.0 * CONTENT_MARGIN + SCROLL_GAP)
        .min(CONTENT_MAX_W + SCROLL_GAP)
        .max(160.0);
    let content = egui::Rect::from_min_size(
        pos2(outer.left() + CONTENT_MARGIN, outer.top() + 24.0),
        vec2(inner_w, (outer.height() - 48.0).max(40.0)),
    );
    let title = SECTIONS
        .iter()
        .find(|(p, _)| *p == selected)
        .map(|(_, l)| *l)
        .unwrap_or("Configuración");
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(content)
            .layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.label(
                RichText::new(title)
                    .font(semibold(22.0))
                    .color(th.foreground),
            );
            ui.add_space(20.0);
            let mut scroll_area = egui::ScrollArea::vertical().auto_shrink([false, false]);
            if let Some(offset) = app.settings_scroll.take() {
                scroll_area = scroll_area.vertical_scroll_offset(offset);
            }
            scroll_area.show(ui, |ui| {
                // Margen entre el contenido y la barra de scroll.
                ui.set_max_width((ui.available_width() - SCROLL_GAP).max(120.0));
                match selected {
                SettingsPage::Account => account(ui, app, &th, &mut s, content, &mut config_action),
                SettingsPage::Appearance => appearance(
                    ui,
                    app,
                    &th,
                    &mut s,
                    &mut theme_pick,
                    &mut theme_query,
                    &mut theme_filter,
                    &mut preview_saver,
                ),
                SettingsPage::Features => features(ui, app, &th, &mut s, &mut clear_history),
                SettingsPage::Keyboard => keyboard(ui, app, &th),
                SettingsPage::Privacy => privacy(ui, app, &th, &mut s, &mut clear_history, &mut check_now),
                SettingsPage::About => about(ui, app, &th, &mut check_now, &mut do_update),
                }
            });
        },
    );

    ctx.data_mut(|d| {
        d.insert_temp(Id::new("settings_nav_query"), query.clone());
        d.insert_temp(Id::new("settings_theme_query"), theme_query.clone());
        d.insert_temp(Id::new("settings_theme_filter"), theme_filter);
    });

    // ------------------------------------------------------ aplicar cambios
    if selected != page {
        app.select_settings_page(selected);
    }
    let changed_font = (s.font_size - app.settings.font_size).abs() > f32::EPSILON;
    let changed_adapt = s.adapt_colors != app.settings.adapt_colors;
    let changed_contrast = (s.min_contrast - app.settings.min_contrast).abs() > f32::EPSILON;
    let changed_line_height = (s.line_height - app.settings.line_height).abs() > f32::EPSILON;
    let changed = changed_font
        || changed_adapt
        || changed_contrast
        || changed_line_height
        || s.restore_session != app.settings.restore_session
        || s.resume_claude != app.settings.resume_claude
        || s.autosuggestions != app.settings.autosuggestions
        || s.dim_inactive_panes != app.settings.dim_inactive_panes
        || s.compact_mode != app.settings.compact_mode
        || s.show_block_timestamps != app.settings.show_block_timestamps
        || s.claude_limits != app.settings.claude_limits
        || s.sidebar_side != app.settings.sidebar_side
        || s.separate_prompts != app.settings.separate_prompts
        || s.close_on_exit != app.settings.close_on_exit
        || s.import_shell_history != app.settings.import_shell_history
        || s.check_updates != app.settings.check_updates
        || s.notify_on_finish != app.settings.notify_on_finish
        || (s.notify_min_secs - app.settings.notify_min_secs).abs() > f32::EPSILON
        || s.notify_ignore != app.settings.notify_ignore
        || s.initials != app.settings.initials
        || s.allow_osc52 != app.settings.allow_osc52
        || s.editor_command != app.settings.editor_command
        || s.quake_enabled != app.settings.quake_enabled
        || s.explorer_menu != app.settings.explorer_menu
        || s.quake_hotkey != app.settings.quake_hotkey
        || s.quake_dropdown != app.settings.quake_dropdown
        || s.protector_activo != app.settings.protector_activo
        || s.protector_minutos != app.settings.protector_minutos
        || (s.protector_velocidad - app.settings.protector_velocidad).abs() > f32::EPSILON
        || s.protector_estrellas_fugaces != app.settings.protector_estrellas_fugaces
        || s.protector_reloj != app.settings.protector_reloj;
    if changed {
        if s.import_shell_history && !app.settings.import_shell_history {
            app.history.reimport_if_missing();
            app.history_dirty = true;
        }
        let old = std::mem::replace(&mut app.settings, s);
        app.apply_quake_settings(&old, &ctx);
        #[cfg(windows)]
        if app.settings.explorer_menu != old.explorer_menu {
            let res = if app.settings.explorer_menu {
                crate::explorer_menu::activar()
            } else {
                crate::explorer_menu::desactivar()
            };
            // Si falla, el interruptor vuelve a lo que de verdad hay en el registro.
            app.explorer_menu_error = res.err();
            if app.explorer_menu_error.is_some() {
                app.settings.explorer_menu = old.explorer_menu;
            }
        }
        if changed_font || changed_adapt || changed_contrast || changed_line_height {
            app.clear_output_caches();
        }
        app.save_settings();
    }
    if let Some(t) = theme_pick {
        app.set_theme(&t, &ctx);
    }
    if check_now {
        app.updates.check_now(&ctx);
    }
    if do_update {
        app.start_update(&ctx);
    }
    if preview_saver {
        app.protector.activate(std::time::Instant::now());
    }
    if clear_history {
        app.do_action(Action::ClearHistory, &ctx);
    }
    // Al final: `s` (copia anterior) ya no se usa y no pisa lo importado.
    if let Some(a) = config_action {
        run_config_action(app, &ctx, a);
    }
}

#[cfg(test)]
mod tests_hist {
    use super::thousands;

    #[test]
    fn miles_con_punto() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1043), "1.043");
        assert_eq!(thousands(1234567), "1.234.567");
    }
}

#[cfg(test)]
mod tests_about {
    use super::*;

    const MD: &str = "# Novedades de Void\n\n## 0.2.10\n\n- Uno.\n\n- Dos\n  continúa.\n\n## 0.2.9\n- Tres.\n## 0.2.8\n- Cuatro.\n## 0.2.7\n- Cinco.\n";

    #[test]
    fn toma_las_primeras_versiones() {
        let v = parse_novedades(MD, 3);
        assert_eq!(v.len(), 3);
        assert_eq!(v[0].0, "0.2.10");
        assert_eq!(v[0].1, vec!["Uno.", "Dos continúa."]);
        assert_eq!(v[2].0, "0.2.8");
        assert!(parse_novedades("", 3).is_empty());
        assert!(parse_novedades("sin secciones\n- x", 3).is_empty());
    }

    #[test]
    fn changelog_real_trae_la_version_actual() {
        let v = parse_novedades(include_str!("../CHANGELOG.md"), 3);
        assert_eq!(v.len(), 3);
        assert!(v.iter().all(|(_, items)| !items.is_empty()));
    }

    #[test]
    fn estado_de_actualizacion() {
        use UpdateTone::*;
        assert_eq!(update_status(true, None, false, false, true).0, "Buscando…");
        assert_eq!(update_status(false, Some("9.9.9"), false, false, true), ("Hay una versión nueva: 9.9.9".into(), New));
        assert_eq!(update_status(false, None, false, true, true), ("Sin conexión".into(), Muted));
        assert_eq!(update_status(false, None, false, false, true), ("Estás al día".into(), Ok));
        assert_eq!(update_status(false, None, false, false, false).1, Muted);
    }
}
