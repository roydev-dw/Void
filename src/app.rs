//! The window: title bar, tab sidebar, panes, shortcuts, command palette,
//! settings, and saving/restoring the session.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Id, Key, KeyboardShortcut, Modifiers};
use serde_json::{Value, json};

use crate::control::approval::{APPROVAL_TIMEOUT, ApprovalQueue, Pending, Summary, needs_confirmation};
use crate::control::proto::{self, Request};
use crate::model::*;
use crate::shell::Shell;
use crate::theme::{self, Theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    NewTab,
    NewWorkspace,
    ClosePane,
    CloseTab,
    CloseOtherTabs,
    ReopenClosed,
    SplitRight,
    SplitLeft,
    SplitDown,
    SplitUp,
    NextTab,
    PrevTab,
    MoveTabLeft,
    MoveTabRight,
    GroupWithNext,
    RenameTab,
    StartWorkspace,
    StopWorkspace,
    CycleTabColor,
    ClearBlocks,
    Find,
    HistorySearch,
    OpenSettings,
    ThemeChooser,
    IncreaseFont,
    DecreaseFont,
    ResetFont,
    SelectPrevBlock,
    SelectNextBlock,
    CopyCommand,
    CopyOutput,
    CopyMarkdown,
    ReinputCommand,
    ScrollTop,
    ScrollBottom,
    FocusPaneLeft,
    FocusPaneRight,
    FocusPaneUp,
    FocusPaneDown,
    ToggleRestore,
    ToggleSidebar,
    MoveSidebarRight,
    MoveSidebarLeft,
    ClearHistory,
    RestartSession,
    Keybindings,
    ToggleQuake,
    Quit,
}

pub struct ActionInfo {
    pub action: Action,
    pub name: &'static str,
    pub keys: &'static str,
}

const fn a(action: Action, name: &'static str, keys: &'static str) -> ActionInfo {
    ActionInfo { action, name, keys }
}

/// Every action with its label and default shortcut, as listed in the
/// command palette and the keyboard shortcuts page.
pub const ACTIONS: &[ActionInfo] = &[
    a(Action::NewTab, "Nueva pestaña", "⌘T"),
    a(Action::NewWorkspace, "Nuevo workspace", "⌘⇧N"),
    a(Action::ClosePane, "Cerrar panel", "⌘W"),
    a(Action::CloseTab, "Cerrar pestaña", "⌘⇧W"),
    a(Action::CloseOtherTabs, "Cerrar otras pestañas", ""),
    a(Action::ReopenClosed, "Reabrir pestaña cerrada", "⌘⇧T"),
    a(Action::SplitRight, "Dividir panel a la derecha", "⌘D"),
    a(Action::SplitDown, "Dividir panel hacia abajo", "⌘⇧D"),
    a(Action::SplitLeft, "Dividir panel a la izquierda", ""),
    a(Action::SplitUp, "Dividir panel hacia arriba", ""),
    a(Action::NextTab, "Activar pestaña siguiente", "⌘⇧]"),
    a(Action::PrevTab, "Activar pestaña anterior", "⌘⇧["),
    a(Action::MoveTabLeft, "Mover pestaña a la izquierda", "⌃⇧←"),
    a(Action::MoveTabRight, "Mover pestaña a la derecha", "⌃⇧→"),
    a(
        Action::GroupWithNext,
        "Agrupar con la pestaña siguiente en un workspace",
        "",
    ),
    a(Action::RenameTab, "Renombrar la pestaña actual", ""),
    a(Action::StartWorkspace, "Levantar workspace", ""),
    a(Action::StopWorkspace, "Detener workspace", ""),
    a(
        Action::CycleTabColor,
        "Ciclar color de la pestaña actual",
        "",
    ),
    a(Action::ClearBlocks, "Limpiar bloques", "⌘K"),
    a(Action::Find, "Buscar", "⌘F"),
    a(
        Action::HistorySearch,
        "Buscar en historial de comandos",
        "⌃R",
    ),
    a(Action::OpenSettings, "Abrir configuración", "⌘,"),
    a(Action::ThemeChooser, "Abrir selector de temas", ""),
    a(Action::IncreaseFont, "Aumentar tamaño de fuente", "⌘="),
    a(Action::DecreaseFont, "Disminuir tamaño de fuente", "⌘-"),
    a(
        Action::ResetFont,
        "Restablecer tamaño de fuente por defecto",
        "⌘0",
    ),
    a(Action::SelectPrevBlock, "Seleccionar bloque anterior", "⌘↑"),
    a(
        Action::SelectNextBlock,
        "Seleccionar siguiente bloque",
        "⌘↓",
    ),
    a(
        Action::CopyCommand,
        "Copiar comando del bloque seleccionado",
        "⌘⇧C",
    ),
    a(
        Action::CopyOutput,
        "Copiar salida del bloque seleccionado",
        "⌘⌥⇧C",
    ),
    a(Action::CopyMarkdown, "Copiar bloque como Markdown", ""),
    a(
        Action::ReinputCommand,
        "Reingresar comando seleccionado",
        "⌘I",
    ),
    a(Action::ScrollTop, "Desplazar al inicio", "⌘⇧↑"),
    a(Action::ScrollBottom, "Desplazar al final", "⌘⇧↓"),
    a(Action::FocusPaneLeft, "Cambiar a panel izquierdo", "⌘⌥←"),
    a(Action::FocusPaneRight, "Cambiar a panel derecho", "⌘⌥→"),
    a(Action::FocusPaneUp, "Cambiar a panel superior", "⌘⌥↑"),
    a(Action::FocusPaneDown, "Cambiar a panel inferior", "⌘⌥↓"),
    a(
        Action::ToggleRestore,
        "Alternar: Restaurar ventanas, pestañas y paneles al inicio",
        "",
    ),
    a(
        Action::ToggleSidebar,
        "Mostrar/ocultar barra lateral de pestañas",
        "⌘⇧B",
    ),
    a(Action::MoveSidebarRight, "Mover barra lateral a la derecha", ""),
    a(Action::MoveSidebarLeft, "Mover barra lateral a la izquierda", ""),
    a(Action::ClearHistory, "Limpiar historial de comandos", ""),
    a(Action::RestartSession, "Reiniciar sesión", ""),
    a(Action::Keybindings, "Abrir atajos de teclado", "⌘/"),
    a(Action::ToggleQuake, "Mostrar/ocultar Void (global)", "⌥Espacio"),
    a(Action::Quit, "Salir", "⌘Q"),
];

pub fn action_name(act: Action) -> &'static str {
    ACTIONS
        .iter()
        .find(|x| x.action == act)
        .map(|x| x.name)
        .unwrap_or("")
}

/// Quién pidió ejecutar un comando en un panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrigenComando {
    Usuario,
    Ctl,
    Levantar,
    Selector,
    Sistema,
}

/// Qué efectos secundarios tiene ejecutar un comando según su origen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Politica {
    pub historial: bool,
    pub comando_de_inicio: bool,
}

pub fn politica(origen: OrigenComando) -> Politica {
    let (historial, comando_de_inicio) = match origen {
        OrigenComando::Usuario | OrigenComando::Selector => (true, false),
        OrigenComando::Ctl | OrigenComando::Levantar => (true, true),
        OrigenComando::Sistema => (false, false),
    };
    Politica { historial, comando_de_inicio }
}

#[derive(PartialEq, Clone)]
pub enum Overlay {
    None,
    Palette {
        query: String,
        selected: usize,
    },
    History {
        query: String,
        selected: usize,
    },
    Completions {
        items: Vec<String>,
        selected: usize,
        replace_from: usize,
    },
    Settings {
        page: SettingsPage,
    },
    Themes {
        selected: usize,
        query: String,
        original: String,
    },
    RenameTab {
        index: usize,
        text: String,
    },
    /// Renombrar un workspace desde la tarjeta de la barra lateral.
    RenameWorkspace {
        index: usize,
        text: String,
    },
    /// Editar el comando de inicio de una pestaña («Levantar todo»).
    StartCommand {
        index: usize,
        text: String,
    },
    /// Selector de versiones de Node anclado al chip. `active` se congela al
    /// abrir para que el ✓ no baile si cambia `node_version` después.
    NodePicker {
        items: Vec<String>,
        selected: usize,
        anchor: egui::Rect,
        active: String,
    },
    /// Selector de carpetas/archivos anclado al chip.
    DirPicker {
        query: String,
        selected: usize,
        anchor: egui::Rect,
    },
    /// Selector de ramas git anclado al chip. `current` se congela al abrir.
    BranchPicker {
        query: String,
        selected: usize,
        anchor: egui::Rect,
        current: String,
    },
}

/// Los tres chips que abren un selector emergente. También sirve como clave
/// para recordar dónde está cada chip y anclar el popup encima de él.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PickerKind {
    Node,
    Dir,
    Branch,
}

/// Secciones de la vista de configuración (pestaña de la barra lateral).
#[derive(PartialEq, Clone, Copy, Debug)]
pub enum SettingsPage {
    Account,
    Appearance,
    Features,
    Keyboard,
    Privacy,
    About,
}

impl Default for SettingsPage {
    fn default() -> Self {
        Self::Appearance
    }
}

pub struct FindState {
    pub query: String,
    pub current: usize,
}

pub struct App {
    pub tabs: Vec<Tab>,
    /// Workspaces (grupos de pestañas) en orden de creación.
    pub workspaces: Vec<Workspace>,
    pub active: usize,
    pub panes: HashMap<PaneId, Pane>,
    pub history: History,
    pub settings: Settings,
    pub theme: Theme,
    pub overlay: Overlay,
    pub find: Option<FindState>,
    pub closed_tabs: Vec<crate::closed_tabs::ClosedTab>,
    /// Pestañas cerradas en esta sesión con su estado completo (solo memoria),
    /// enlazadas por `ClosedTab::id`; las más recientes al final.
    closed_full: Vec<(u64, SavedTab)>,
    next_id: u64,
    dirty: bool,
    pub history_dirty: bool,
    last_save: Instant,
    pub pane_rects: HashMap<PaneId, egui::Rect>,
    /// Fracciones de rueda acumuladas por panel (1 celda = 1 línea).
    pub wheel_accum: HashMap<PaneId, f32>,
    /// Última celda informada al programa con un evento de movimiento, por panel.
    /// Evita repetir el mismo reporte mientras el puntero sigue en esa celda.
    pub mouse_last_cell: HashMap<PaneId, (u16, u16)>,
    readonly: bool,
    screenshot: Option<(PathBuf, u32)>,
    screenshot_requested: bool,
    pub started: Instant,
    pub focus_input: bool,
    /// Whether the vertical tab sidebar is shown. Mirrored into Settings.
    pub sidebar_visible: bool,
    /// Text typed in the sidebar's tab filter.
    pub tab_filter: String,
    /// Índice de la pestaña que se está arrastrando en la barra lateral (su id).
    pub tab_drag: Option<u64>,
    /// Vista de configuración abierta como pestaña (no se guarda en sesión).
    pub settings_view: Option<SettingsPage>,
    /// `true` cuando la fila "Configuración" está seleccionada en la barra lateral.
    pub settings_selected: bool,
    /// Última sección visitada: la usa ⌘, al abrir de nuevo.
    last_settings_page: SettingsPage,
    /// Offset de scroll inicial para la página de configuración (solo primer frame, depuración).
    pub settings_scroll: Option<f32>,
    /// Full user name, used for the title bar avatar initials.
    pub user_name: String,
    window: Option<SavedWindow>,
    applied_font: f32,
    pub input_anchor: Option<egui::Rect>,
    /// Borde inferior del área de bloques del panel enfocado (sobre el separador del input).
    pub blocks_bottom: Option<f32>,
    pub cursor_to_end: bool,
    /// Pasada de egui en la que ya se pegaron archivos soltados: con la
    /// ventana oculta, `logic` ve otra vez la entrada del último cuadro.
    last_drop_pass: u64,
    /// Rectángulos de los chips del panel enfocado, para anclar los popups.
    pub chip_anchors: HashMap<PickerKind, egui::Rect>,
    /// Rect del popup abierto (para cerrar al hacer click fuera).
    pub picker_rect: Option<egui::Rect>,
    pub picker_opened_frame: u32,
    /// Bandera de depuración: abre un selector tras 60 cuadros.
    debug_picker: Option<PickerKind>,
    /// Bandera de depuración: abre un overlay (paleta, temas, historial o
    /// renombrar) tras 70 cuadros, para las capturas.
    pub debug_overlay: Option<Overlay>,
    /// Depuración: texto con el que arranca el overlay de renombrar (`--overlay-text`).
    pub debug_overlay_text: Option<String>,
    /// Depuración: teclas por inyectar, una por cuadro (`--keys`).
    pub debug_keys: std::collections::VecDeque<String>,
    /// Pasos del puntero simulado (`--pointer`).
    pub debug_pointer: std::collections::VecDeque<String>,
    pub debug_pointer_on: bool,
    /// Bandera de depuración: abre el menú del + de la barra lateral tras 60 cuadros.
    pub debug_new_menu: bool,
    pub debug_closed_submenu: bool,
    /// Popup de la campanita abierto y su ancla (rect del botón).
    pub bell_open: bool,
    pub bell_anchor: Option<egui::Rect>,
    pub debug_bell: bool,
    pub finish_marks: HashMap<u64, crate::notify::FinishMark>,
    /// Pestañas donde Claude espera al usuario (progreso en pausa); sirve para
    /// avisar una sola vez por transición.
    needs_you: std::collections::HashSet<u64>,
    /// Depuración: mantiene el puntero sobre el chip de carpeta (tooltip fijo).
    pub debug_hover_tooltip: bool,
    /// Depuración: simula el puntero sobre la primera tarjeta de la barra lateral.
    pub debug_hover_first_card: bool,
    /// Depuración: avisos falsos en la primera tarjeta de pestaña (0 = desactivado).
    pub debug_fake_card_warnings: usize,
    /// Depuración: filtro de temas inicial en Configuración.
    pub debug_theme_filter: Option<crate::settings_page::ThemeFilter>,
    pub frames: u32,
    /// Estado del aviso de nuevas versiones.
    pub updates: crate::updates::State,
    /// Uso del plan de Claude para la statusline.
    pub limits: crate::limits::State,
    /// Rect del área principal en el último cuadro (ancla del aviso).
    pub main_rect: egui::Rect,
    /// Servidor de control remoto (`void-rift ctl …`). `None` en capturas o si
    /// no se pudo abrir: la app sigue igual, sin control.
    pub control: Option<crate::control::server::ControlServer>,
    /// Pedidos de control que esperan la aprobación del usuario.
    pub approvals: ApprovalQueue,
    /// Workspace pedido por nombre → primera pestaña que espera a una segunda
    /// para formar el grupo (un workspace necesita 2 o más pestañas).
    pending_workspaces: HashMap<String, u64>,
    /// Atajo global del terminal desplegable (`None` si no se pudo registrar).
    pub quake: Option<crate::quake::Quake>,
    /// Último fallo al escribir el menú del Explorador (se muestra bajo el interruptor).
    #[cfg(windows)]
    pub explorer_menu_error: Option<String>,
    /// Protector de pantalla por inactividad.
    pub protector: crate::protector::State,
}

/// Tiempo máximo por cuadro dedicado a procesar salida de todos los paneles.
const PUMP_FRAME_BUDGET: std::time::Duration = std::time::Duration::from_millis(12);

/// Carga un JSON; fuera del modo solo lectura, deja una copia de rescate si estaba dañado.
fn cargar_o_rescatar<T: for<'de> serde::Deserialize<'de> + Default>(
    ruta: &std::path::Path,
    readonly: bool,
    copias: &mut Vec<PathBuf>,
) -> T {
    if readonly {
        return load_json(ruta);
    }
    let c = cargar_json(ruta);
    copias.extend(c.copia);
    c.valor
}

/// Una sola notificación del sistema que nombra los archivos rescatados.
fn avisar_copias(copias: &[PathBuf]) {
    let nombres = |sufijo: &str| -> Vec<String> {
        copias
            .iter()
            .filter_map(|c| c.file_name())
            .map(|n| n.to_string_lossy().trim_end_matches(".danado").to_string() + sufijo)
            .collect()
    };
    if copias.is_empty() {
        return;
    }
    let (originales, rescates) = (nombres(""), nombres(".danado"));
    let (title, estado) = if copias.len() == 1 && originales[0] == "settings.json" {
        ("Void no pudo leer tu configuración", "estaba dañado")
    } else {
        ("Void no pudo leer algunos archivos", "estaban dañados")
    };
    crate::notify::send_system_notification(&crate::notify::NotificationContent {
        title: title.to_string(),
        body: format!(
            "{} {estado}. Guardé una copia en {} y abrí con los valores por defecto.",
            originales.join(", "),
            rescates.join(", ")
        ),
        sound: "Basso",
    });
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        screenshot: Option<PathBuf>,
        run_cmds: Vec<String>,
        debug_picker: Option<PickerKind>,
        settings_scroll: Option<f32>,
    ) -> Self {
        // A check's screenshot never overwrites the person's saved session.
        let readonly = screenshot.is_some() && std::env::var("TS_DATA_DIR").is_err();
        let screenshot_on = screenshot.is_some();
        // Una captura nunca debe disparar notificaciones del sistema.
        crate::notify::set_capture_mode(screenshot_on);
        let mut copias: Vec<PathBuf> = Vec::new();
        let settings: Settings = cargar_o_rescatar(&settings_path(), readonly, &mut copias);
        let mut history: History = cargar_o_rescatar(&history_path(), readonly, &mut copias);
        let history_dirty = if settings.import_shell_history && !history.imported_shell_history {
            history.import_shell_history();
            true
        } else {
            false
        };
        let theme = theme::by_name(&settings.theme);
        // Read the user's full name once; `id -F` prints it on macOS.
        let user_name = std::process::Command::new("id")
            .arg("-F")
            .output()
            .ok()
            .and_then(|o| {
                if o.status.success() {
                    let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
                    if s.is_empty() { None } else { Some(s) }
                } else {
                    None
                }
            })
            .or_else(|| std::env::var("USER").ok())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Usuario".to_string());
        let sidebar_visible = settings.sidebar_visible;
        let mut app = Self {
            tabs: Vec::new(),
            workspaces: Vec::new(),
            active: 0,
            panes: HashMap::new(),
            history,
            settings,
            theme,
            overlay: Overlay::None,
            find: None,
            closed_tabs: Vec::new(),
            closed_full: Vec::new(),
            next_id: 1,
            dirty: false,
            history_dirty,
            last_save: Instant::now(),
            pane_rects: HashMap::new(),
            wheel_accum: HashMap::new(),
            mouse_last_cell: HashMap::new(),
            readonly,
            screenshot: screenshot.map(|p| (p, 0)),
            screenshot_requested: false,
            started: Instant::now(),
            focus_input: true,
            sidebar_visible,
            tab_filter: String::new(),
            tab_drag: None,
            settings_view: None,
            settings_selected: false,
            last_settings_page: SettingsPage::Appearance,
            settings_scroll,
            user_name,
            window: None,
            applied_font: 0.0,
            input_anchor: None,
            blocks_bottom: None,
            cursor_to_end: false,
            last_drop_pass: u64::MAX,
            chip_anchors: HashMap::new(),
            picker_rect: None,
            picker_opened_frame: 0,
            debug_picker,
            debug_overlay: None,
            debug_overlay_text: None,
            debug_keys: Default::default(),
            debug_pointer: Default::default(),
            debug_pointer_on: false,
            debug_new_menu: false,
            debug_closed_submenu: false,
            bell_open: false,
            bell_anchor: None,
            debug_bell: false,
            finish_marks: HashMap::new(),
            needs_you: Default::default(),
            debug_hover_tooltip: false,
            debug_hover_first_card: false,
            debug_fake_card_warnings: 0,
            debug_theme_filter: None,
            frames: 0,
            updates: crate::updates::State::load(screenshot_on, !readonly),
            limits: crate::limits::State::new(screenshot_on),
            main_rect: egui::Rect::NOTHING,
            control: None,
            approvals: ApprovalQueue::default(),
            pending_workspaces: HashMap::new(),
            quake: None,
            #[cfg(windows)]
            explorer_menu_error: None,
            protector: crate::protector::State::new(),
        };
        // Las capturas (y el modo de solo lectura, que es una captura) no
        // abren el servidor de control.
        if app.screenshot.is_none() {
            app.control = crate::control::server::start(cc.egui_ctx.clone()).ok();
            // Tras una actualización la ruta del exe puede haber cambiado.
            #[cfg(windows)]
            if app.settings.explorer_menu {
                crate::explorer_menu::reparar_en_segundo_plano();
            }
            // La skill de Claude sigue a la versión de Void (solo si ya estaba instalada).
            std::thread::spawn(|| {
                if let Some(home) = dirs::home_dir() {
                    let _ = crate::control::skill::update_if_outdated(&home);
                }
            });
        }
        app.apply_style(&cc.egui_ctx);
        app.quake = crate::quake::Quake::new(
            &cc.egui_ctx,
            &app.settings.quake_hotkey,
            app.settings.quake_enabled,
        );
        let session: SavedSession = cargar_o_rescatar(&session_path(), readonly, &mut copias);
        avisar_copias(&copias);
        if app.settings.restore_session && !session.tabs.is_empty() {
            for t in &session.tabs {
                app.restore_tab(t, &cc.egui_ctx);
            }
            app.active = session.active.min(app.tabs.len().saturating_sub(1));
            let ids: Vec<u64> = app.tabs.iter().map(|t| t.id).collect();
            app.workspaces = crate::workspaces::from_saved(&session.workspaces, &ids);
        }
        if app.tabs.is_empty() {
            app.new_tab(&cc.egui_ctx, None);
        }
        app.window = session.window;
        if app.settings.restore_session {
            app.closed_tabs = crate::closed_tabs::load();
        }
        if let Some(id) = app.focused_pane_id() {
            for c in run_cmds {
                app.ejecutar(id, OrigenComando::Sistema, c.as_str());
            }
        }
        app
    }

    /// «Actualizar» del aviso: corre el comando según el método de instalación
    /// en una pestaña nueva, o abre la página de la release.
    /// `true` en el modo de captura (`--screenshot`).
    pub fn screenshot_on(&self) -> bool {
        self.screenshot.is_some()
    }

    /// Antes de egui: el protector activo consume la entrada y cuenta la inactividad.
    fn protector_tick(&mut self, ctx: &egui::Context) {
        use crate::protector as pr;
        let now = Instant::now();
        let approval_open = !self.approvals.is_empty();
        let (on, min) = (self.settings.protector_activo, self.settings.protector_minutos);
        let p = &mut self.protector;
        if p.active {
            if pr::should_dismiss(p.since_active(now), p.input_seen(), approval_open, p.locked) {
                p.deactivate(now);
                ctx.request_repaint();
            }
        } else if pr::should_activate(on, false, p.idle(now), min, approval_open) {
            p.activate(now);
        } else if let Some(wait) = pr::time_until_activation(on, false, p.idle(now), min, approval_open) {
            // Sin repintar mientras tanto: un solo aviso para cuando venza.
            ctx.request_repaint_after(wait);
        }
    }

    /// Cubre la ventana con el protector (a ~30 fps; en pausa si está minimizada).
    fn protector_paint(&mut self, ctx: &egui::Context) {
        if !self.protector.active || ctx.input(|i| i.viewport().minimized) == Some(true) {
            return;
        }
        let s = &self.settings;
        let (vel, fug, reloj) = (s.protector_velocidad.clamp(0.25, 2.0), s.protector_estrellas_fugaces, s.protector_reloj);
        self.protector.paint(ctx, Instant::now(), vel, fug, reloj);
        ctx.request_repaint_after(crate::protector::FRAME);
    }

    pub fn start_update(&mut self, ctx: &egui::Context) {
        let Some(rel) = self.updates.pending().cloned() else { return };
        match crate::updates::detect_method().command() {
            Some(cmd) => {
                self.new_tab(ctx, None);
                if let Some(id) = self.focused_pane_id() {
                    self.ejecutar(id, OrigenComando::Sistema, cmd);
                }
                self.updates.update_started = true;
                self.updates.watching = true;
            }
            None => crate::updates::open_url(&rel.url),
        }
    }

    /// «Reiniciar ahora»: guarda la sesión, deja programado el relanzamiento
    /// y cierra la ventana (el cierre normal vuelve a guardar y sale).
    pub fn restart_now(&mut self, ctx: &egui::Context) {
        self.save_all(ctx);
        if !crate::updates::spawn_relaunch() {
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// Recuerda la sección elegida como última visitada.
    pub fn select_settings_page(&mut self, page: SettingsPage) {
        self.settings_view = Some(page);
        self.last_settings_page = page;
    }

    /// Abre la configuración como una pestaña más de la barra lateral.
    ///
    /// Punto de entrada público: lo usan ⌘,, la paleta, el botón de la barra
    /// superior y (en el futuro) el avatar, que debe pasar `SettingsPage::Account`.
    /// No se persiste: al reiniciar no queda abierta.
    pub fn open_settings(&mut self, page: SettingsPage) {
        self.settings_view = Some(page);
        self.settings_selected = true;
        self.last_settings_page = page;
        self.overlay = Overlay::None;
    }

    /// Cierra la pestaña de configuración (botón × o ⌘W).
    pub fn close_settings(&mut self) {
        self.settings_view = None;
        self.settings_selected = false;
        self.focus_input = true;
    }

    /// Show or hide the vertical tab sidebar, and remember the choice.
    pub fn toggle_sidebar(&mut self) {
        self.sidebar_visible = !self.sidebar_visible;
        self.settings.sidebar_visible = self.sidebar_visible;
        self.save_settings();
    }

    /// Cambia el lado de la barra lateral y lo guarda con el resto de ajustes.
    pub fn set_sidebar_side(&mut self, side: crate::model::SidebarSide) {
        if self.settings.sidebar_side != side {
            self.settings.sidebar_side = side;
            self.save_settings();
        }
    }

    /// Archivos soltados sobre la ventana: sus rutas, escapadas para el
    /// shell, van al panel enfocado. Si corre un programa (nvim, claude…) se
    /// escriben directo al pty como un pegado (protegido si lo pidió); si no,
    /// se agregan al prompt. Mientras haya un pedido de control remoto en espera
    /// no se pega nada.
    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let paths: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        let pass = ctx.cumulative_pass_nr();
        if paths.is_empty() || !self.approvals.is_empty() || pass == self.last_drop_pass {
            return;
        }
        self.last_drop_pass = pass;
        let text = dropped_paths_text(&paths);
        let Some(pane) = self.focused_pane() else { return };
        if pane.is_running() || pane.in_alt_screen() {
            // Va directo al pty: así llega aunque la ventana no tenga el
            // foco (se suelta desde Finder sin activarla).
            if let Some(shell) = pane.shell.as_mut() {
                let bracketed = shell.screen.screen().bracketed_paste();
                shell.write(&crate::pty_input::paste(&text, bracketed));
                pane.last_key = Some(std::time::Instant::now());
            }
        } else {
            // En el prompt la ruta va al final de lo escrito: el editor puede
            // no tener el foco de egui en este cuadro y perdería el pegado.
            if !pane.input.is_empty() && !pane.input.ends_with(char::is_whitespace) {
                pane.input.push(' ');
            }
            pane.input.push_str(&text);
            self.cursor_to_end = true;
            self.focus_input = true;
        }
        ctx.request_repaint();
    }

    pub fn overlay_allows_input_focus(&self) -> bool {
        matches!(
            self.overlay,
            Overlay::None | Overlay::History { .. } | Overlay::Completions { .. }
        )
    }

    /// Abre un overlay de depuración (paleta, temas, historial o renombrar) con
    /// el estado inicial que necesita cada uno.
    pub fn open_debug_overlay(overlay: &str) -> Option<Overlay> {
        match overlay {
            "palette" => Some(Overlay::Palette { query: String::new(), selected: 0 }),
            "themes" => Some(Overlay::Themes {
                selected: 0,
                query: String::new(),
                original: String::new(),
            }), // `original` se fija al abrir (tema en uso)
            "history" => Some(Overlay::History { query: String::new(), selected: 0 }),
            "rename" => Some(Overlay::RenameTab { index: 0, text: String::new() }),
            "rename-workspace" => Some(Overlay::RenameWorkspace { index: 0, text: String::new() }),
            "start-command" => Some(Overlay::StartCommand { index: 0, text: String::new() }),
            _ => None,
        }
    }

    /// Abre uno de los selectores de contexto anclado en su chip.
    pub fn open_picker(&mut self, kind: PickerKind) {
        // Un comando en curso (o la pantalla completa) tiene el teclado: los
        // chips se ven, pero no abren nada.
        if self.focused_raw_mode() {
            return;
        }
        let anchor = self
            .chip_anchors
            .get(&kind)
            .copied()
            .or_else(|| self.input_anchor)
            .unwrap_or_else(|| {
                egui::Rect::from_min_size(egui::pos2(20.0, 200.0), egui::vec2(200.0, 20.0))
            });
        let cwd = self
            .focused_pane()
            .map(|p| p.cwd.clone())
            .unwrap_or_default();
        self.overlay = match kind {
            PickerKind::Node => {
                let items = crate::context::nvm_versions();
                let active = self
                    .focused_pane()
                    .map(|p| p.node_version.clone())
                    .unwrap_or_default();
                let selected = items
                    .iter()
                    .position(|v| crate::context::version_eq(v, &active))
                    .unwrap_or(0);
                Overlay::NodePicker {
                    items,
                    selected,
                    anchor,
                    active,
                }
            }
            PickerKind::Dir => {
                let selected = if crate::context::list_dir_entries(&cwd, "").is_empty() {
                    0
                } else {
                    1
                };
                Overlay::DirPicker {
                    query: String::new(),
                    selected,
                    anchor,
                }
            }
            PickerKind::Branch => {
                let items = crate::git::branches(&cwd);
                let current = self
                    .focused_pane()
                    .map(|p| p.git_branch.clone())
                    .unwrap_or_default();
                let selected = items
                    .iter()
                    .position(|b| crate::context::name_eq(b, &current))
                    .unwrap_or(0);
                Overlay::BranchPicker {
                    query: String::new(),
                    selected,
                    anchor,
                    current,
                }
            }
        };
        self.picker_rect = None;
        self.picker_opened_frame = self.frames;
        self.focus_input = false;
    }

    pub fn saved_window(&self) -> Option<SavedWindow> {
        self.window.clone()
    }

    fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn apply_style(&mut self, ctx: &egui::Context) {
        ctx.set_visuals(self.theme.visuals());
        ctx.global_style_mut(|s| {
            s.spacing.item_spacing = egui::vec2(6.0, 4.0);
            s.spacing.button_padding = egui::vec2(8.0, 3.0);
            // Aire interno de tooltips y menús (Frame::popup).
            s.spacing.menu_margin = egui::Margin::symmetric(8, 5);
            s.interaction.selectable_labels = true;
        });
        self.applied_font = self.settings.font_size;
    }

    pub fn font(&self) -> egui::FontId {
        egui::FontId::monospace(self.settings.font_size)
    }

    /// Fuente de la UI: monoespaciada como en Neovim, un punto más chica que
    /// la del terminal por defecto.
    pub fn ui_font(&self, delta: f32) -> egui::FontId {
        egui::FontId::monospace((self.settings.font_size - 1.0 + delta).max(9.0))
    }

    /// Misma celda que `ui_font`, pero en JetBrains Mono Bold (familia
    /// `mono-bold`): títulos y texto destacado sin cambiar el ancho de celda.
    pub fn ui_bold(&self, delta: f32) -> egui::FontId {
        crate::fonts::mono_bold((self.settings.font_size - 1.0 + delta).max(9.0))
    }

    // ------------------------------------------------------------ tabs

    fn spawn_pane(&mut self, mut pane: Pane, ctx: &egui::Context) -> PaneId {
        pane.shell_started = false;
        match Shell::spawn(&pane.cwd, 24, 100, ctx.clone()) {
            Ok(mut s) => {
                s.stream.set_palette(self.theme.palette());
                pane.shell = Some(s);
            }
            Err(e) => pane.spawn_error = Some(e),
        }
        let id = pane.id;
        self.panes.insert(id, pane);
        id
    }

    fn new_pane(&mut self, ctx: &egui::Context, cwd: Option<PathBuf>) -> PaneId {
        let id = self.id();
        let cwd = cwd.unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from("/")));
        self.spawn_pane(Pane::new(id, cwd), ctx)
    }

    pub fn new_tab(&mut self, ctx: &egui::Context, cwd: Option<PathBuf>) {
        self.new_tab_in(ctx, cwd, None);
    }

    /// Crea una pestaña nueva. Con `ws` se agrega a ese workspace y hereda el
    /// directorio de su pestaña activa si no se pasa uno explícito.
    pub fn new_tab_in(&mut self, ctx: &egui::Context, cwd: Option<PathBuf>, ws: Option<usize>) {
        let cwd = cwd.or_else(|| {
            let active_id =
                ws.and_then(|wi| crate::workspaces::active_tab_id(&self.workspaces, wi))?;
            let tab = self.tabs.iter().find(|t| t.id == active_id)?;
            self.panes.get(&tab.focused).map(|p| p.cwd.clone())
        });
        let pid = self.new_pane(ctx, cwd);
        let id = self.id();
        let at = if self.tabs.is_empty() {
            0
        } else {
            self.active + 1
        };
        self.tabs.insert(
            at,
            Tab {
                id,
                custom_title: None,
                color: None,
                root: Node::Leaf(pid),
                focused: pid,
                start_command: None,
            },
        );
        self.active = at;
        if let Some(wi) = ws {
            if let Some(w) = self.workspaces.get_mut(wi) {
                w.tabs.push(id);
                w.active = w.tabs.len() - 1;
            }
        }
        self.focus_input = true;
        self.dirty = true;
    }

    /// Crea una pestaña nueva (mismo directorio que la activa) dentro de un
    /// workspace nuevo "Espacio N" y lo activa.
    pub fn new_workspace(&mut self, ctx: &egui::Context) {
        let cwd = self
            .tabs
            .get(self.active)
            .and_then(|t| self.panes.get(&t.focused))
            .map(|p| p.cwd.clone());
        self.new_tab_in(ctx, cwd, None);
        if let Some(id) = self.tabs.get(self.active).map(|t| t.id) {
            self.workspaces = crate::workspaces::create_with_tab(&self.workspaces, id);
        }
        self.settings_selected = false;
        self.mark_dirty();
    }

    fn restore_node(
        &mut self,
        n: &SavedNode,
        ctx: &egui::Context,
        leaves: &mut Vec<PaneId>,
    ) -> Node {
        match n {
            SavedNode::Leaf(p) => {
                let id = self.id();
                // Extraer el comando running ANTES de consumir p en from_saved
                let running_cmd = p.running.clone();
                let pane = Pane::from_saved(id, p);
                let id = self.spawn_pane(pane, ctx);
                // Después de spawnear, manejar el comando que estaba corriendo al cerrar
                if let Some(cmd) = running_cmd {
                    if self.panes.contains_key(&id) {
                        // Usar la función resume_command para decidir qué hacer
                        let resume =
                            crate::model::resume_command(&cmd, self.settings.resume_claude);
                        match resume {
                            Some(rcmd) => {
                                // Auto-relanzar: el shell recién creado no está listo y `run` lo encola
                                self.ejecutar(id, OrigenComando::Sistema, &rcmd);
                            }
                            None => {
                                // Aviso genérico: guardar en resume_notice para mostrar en UI
                                if let Some(pane) = self.panes.get_mut(&id) {
                                    pane.resume_notice = Some(cmd);
                                }
                            }
                        }
                    }
                }
                leaves.push(id);
                Node::Leaf(id)
            }
            SavedNode::Split {
                horizontal,
                ratio,
                a,
                b,
            } => Node::Split {
                horizontal: *horizontal,
                ratio: ratio.clamp(0.1, 0.9),
                a: Box::new(self.restore_node(a, ctx, leaves)),
                b: Box::new(self.restore_node(b, ctx, leaves)),
            },
        }
    }

    fn restore_tab(&mut self, t: &SavedTab, ctx: &egui::Context) {
        let mut leaves = Vec::new();
        let root = self.restore_node(&t.root, ctx, &mut leaves);
        let focused = leaves
            .get(t.focused_index)
            .or(leaves.first())
            .copied()
            .unwrap_or(0);
        let id = self.id();
        self.tabs.push(Tab {
            id,
            custom_title: t.custom_title.clone(),
            color: t.color,
            root,
            focused,
            start_command: t.start_command.clone(),
        });
        // El comando que corría al cerrar se guarda ya como comando de inicio:
        // el aviso de reanudación no se persiste y, si se cierra la app otra
        // vez sin tocarlo, se perdería.
        self.persist_effective_start(self.tabs.len() - 1);
    }

    /// Anota la pestaña en el historial de cerradas (sin Configuración ni
    /// pestañas sin carpeta).
    fn record_closed(&mut self, tab: &Tab) {
        let Some(p) = self.panes.get(&tab.focused) else { return };
        let ws = crate::workspaces::find_workspace(&self.workspaces, tab.id)
            .and_then(|wi| self.workspaces.get(wi))
            .map(|w| w.name.clone())
            .filter(|n| !n.trim().is_empty());
        let entry = crate::closed_tabs::ClosedTab {
            title: self.tab_title(tab),
            cwd: p.cwd_string(),
            workspace: ws,
            closed_at: chrono::Utc::now().timestamp(),
            custom: tab.custom_title.is_some(),
            color: tab.color,
            id: self.id(),
        };
        let (id, full) = (entry.id, save_tab(tab, &self.panes));
        if crate::closed_tabs::push(&mut self.closed_tabs, entry) {
            if let Some(f) = full {
                self.closed_full.push((id, f));
            }
            crate::closed_tabs::prune_full(&mut self.closed_full, &self.closed_tabs);
            self.dirty = true;
        }
    }

    /// Reabre la entrada `index` del historial (nueva pestaña en su carpeta,
    /// con su título, en su workspace si todavía existe) y la quita de la lista.
    pub fn reopen_closed(&mut self, index: usize, ctx: &egui::Context) {
        if index >= self.closed_tabs.len() {
            return;
        }
        let e = self.closed_tabs.remove(index);
        let ws = e
            .workspace
            .as_ref()
            .and_then(|n| self.workspaces.iter().position(|w| &w.name == n));
        let full = match crate::closed_tabs::choose_restore(e.id, &self.closed_full) {
            crate::closed_tabs::Restore::Full(t) => Some(t.clone()),
            crate::closed_tabs::Restore::Light => None,
        };
        self.closed_full.retain(|(i, _)| *i != e.id);
        if let Some(t) = full {
            self.restore_tab(&t, ctx);
            let tab = self.tabs.pop().unwrap();
            let id = tab.id;
            let at = (self.active + 1).min(self.tabs.len());
            self.tabs.insert(at, tab);
            self.active = at;
            if let Some(w) = ws.and_then(|wi| self.workspaces.get_mut(wi)) {
                w.tabs.push(id);
                w.active = w.tabs.len() - 1;
            }
            self.focus_input = true;
        } else {
            self.new_tab_in(ctx, Some(PathBuf::from(&e.cwd)), ws);
            if let Some(t) = self.tabs.get_mut(self.active) {
                if e.custom {
                    t.custom_title = Some(e.title.clone());
                }
                t.color = e.color;
            }
        }
        self.settings_selected = false;
        self.dirty = true;
    }

    /// Borra el historial de pestañas cerradas (memoria y disco).
    pub fn clear_closed_tabs(&mut self) {
        self.closed_tabs.clear();
        self.closed_full.clear();
        if !self.readonly {
            crate::closed_tabs::save(&self.closed_tabs);
        }
    }

    pub fn close_tab(&mut self, index: usize, ctx: &egui::Context) {
        self.close_tab_inner(index, ctx, false, false);
    }

    /// Cierre pedido por ctl: igual que el de la interfaz pero sin quitarle
    /// el foco de teclado al usuario.
    fn close_tab_por_ctl(&mut self, index: usize, ctx: &egui::Context) {
        self.close_tab_inner(index, ctx, false, true);
    }

    /// Cierra una pestaña con toda su limpieza (workspaces, pendientes, marcas,
    /// paneles). `por_salida` indica que el intérprete de su único
    /// panel terminó: en ese caso no se abre una pestaña nueva al quedar vacía,
    /// se cierra la ventana (y se guarda la sesión vacía antes).
    /// `mantener_foco` deja `focus_input` como estaba.
    fn close_tab_inner(&mut self, index: usize, ctx: &egui::Context, por_salida: bool, mantener_foco: bool) {
        if index >= self.tabs.len() {
            return;
        }
        self.tab_drag = None;
        let tab = self.tabs.remove(index);
        self.workspaces = crate::workspaces::remove_tab(&self.workspaces, tab.id);
        self.pending_workspaces.retain(|_, v| *v != tab.id);
        self.finish_marks.remove(&tab.id);
        self.needs_you.remove(&tab.id);
        // Una pestaña cerrada por `exit` no se ofrece en "reabrir sesión".
        if !por_salida {
            self.record_closed(&tab);
        }
        let mut leaves = Vec::new();
        tab.root.leaves(&mut leaves);
        for l in leaves {
            self.panes.remove(&l);
        }
        if !mantener_foco {
            self.focus_input = true;
        }
        self.dirty = true;
        if self.tabs.is_empty() {
            if por_salida {
                // Persistir ANTES del Close: la pestaña terminada no debe volver
                // al reabrir; sin pestañas guardadas se crea una sesión nueva.
                self.save_all(ctx);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                self.new_tab(ctx, None);
                self.active = 0;
            }
        } else {
            self.active = activa_tras_cerrar(self.active, index, self.tabs.len());
        }
    }

    /// Cierra un panel por id (lo use el mouse, el atajo ⌘W o la salida del shell).
    pub fn close_pane_id(&mut self, pid: PaneId, ctx: &egui::Context) {
        self.close_pane_id_inner(pid, ctx, false);
    }

    fn tab_of_pane(&self, pid: PaneId) -> Option<usize> {
        self.tabs.iter().position(|t| {
            let mut leaves = Vec::new();
            t.root.leaves(&mut leaves);
            leaves.contains(&pid)
        })
    }

    fn close_pane_id_inner(&mut self, pid: PaneId, ctx: &egui::Context, por_salida: bool) {
        // El panel puede estar en una pestaña que no es la activa (caso típico:
        // un `exit` en un panel en segundo plano).
        let Some(ti) = self.tab_of_pane(pid) else {
            return;
        };
        let mut leaves = Vec::new();
        self.tabs[ti].root.leaves(&mut leaves);
        if leaves.len() <= 1 {
            self.close_tab_inner(ti, ctx, por_salida, false);
            return;
        }
        if !leaves.contains(&pid) {
            return;
        }
        if !self.tabs[ti].root.remove(pid) {
            return;
        }
        self.panes.remove(&pid);
        let mut after = Vec::new();
        self.tabs[ti].root.leaves(&mut after);
        if let Some(f) = foco_tras_cerrar_panel(&leaves, pid, &after) {
            self.tabs[ti].focused = f;
        }
        self.focus_input = true;
        self.dirty = true;
    }

    /// Un intérprete terminó por sí mismo: cerrar su panel, o la pestaña si
    /// era el único panel, o la ventana si era la última pestaña.
    fn close_pane_after_exit(&mut self, pid: PaneId, ctx: &egui::Context) {
        self.close_pane_id_inner(pid, ctx, true);
    }

    fn close_pane(&mut self, ctx: &egui::Context) {
        let pid = self.tabs[self.active].focused;
        self.close_pane_id(pid, ctx);
    }

    fn split(&mut self, ctx: &egui::Context, horizontal: bool, new_first: bool) {
        let ti = self.active;
        let target = self.tabs[ti].focused;
        let cwd = self.panes.get(&target).map(|p| p.cwd.clone());
        let new = self.new_pane(ctx, cwd);
        self.tabs[ti].root.split(target, new, horizontal, new_first);
        self.tabs[ti].focused = new;
        self.focus_input = true;
        self.dirty = true;
    }

    pub fn tab_title(&self, tab: &Tab) -> String {
        if let Some(t) = &tab.custom_title {
            return t.clone();
        }
        let Some(p) = self.panes.get(&tab.focused) else {
            return "Terminal".into();
        };
        if let Some(r) = &p.running {
            if !p.program_title.is_empty() {
                return p.program_title.clone();
            }
            if !r.command.is_empty() {
                return r.command.lines().next().unwrap_or("").to_string();
            }
        }
        short_path(&p.cwd_string())
    }

    pub fn focused_pane(&mut self) -> Option<&mut Pane> {
        let id = self.tabs.get(self.active)?.focused;
        self.panes.get_mut(&id)
    }

    // ------------------------------------------------------------ workspaces

    pub fn tab_index(&self, id: u64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    /// Workspace al que pertenece la pestaña activa, si hay alguno.
    pub fn workspace_of_active(&self) -> Option<usize> {
        let id = self.tabs.get(self.active)?.id;
        crate::workspaces::find_workspace(&self.workspaces, id)
    }

    pub fn workspace_of_tab(&self, id: u64) -> Option<usize> {
        crate::workspaces::find_workspace(&self.workspaces, id)
    }

    pub fn activate_tab_id(&mut self, id: u64) {
        if self.tab_index(id).is_some() {
            self.focus_tab_id(id);
        }
    }

    /// Alinea la pestaña marcada de cada workspace con la que muestra el panel
    /// principal, sea cual sea el camino que cambió `self.active`.
    pub fn sync_workspace_active(&mut self) {
        let Some(id) = self.tabs.get(self.active).map(|t| t.id) else { return };
        if crate::workspaces::mark_active(&mut self.workspaces, id) {
            self.dirty = true;
        }
    }

    /// Arrastrar una pestaña sobre otra: crea o amplía un workspace.
    pub fn group_tabs(&mut self, dragged_id: u64, target_id: u64) {
        let ids: Vec<u64> = self.tabs.iter().map(|t| t.id).collect();
        let next = crate::workspaces::group(&ids, &self.workspaces, dragged_id, target_id);
        if next != self.workspaces {
            self.workspaces = next;
            self.workspaces.retain(|w| !w.tabs.is_empty());
            self.mark_dirty();
        }
    }

    /// El workspace se disuelve; sus pestañas quedan sueltas.
    pub fn ungroup_workspace(&mut self, wi: usize) {
        if wi >= self.workspaces.len() {
            return;
        }
        self.workspaces = crate::workspaces::ungroup(&self.workspaces, wi);
        self.mark_dirty();
    }

    /// Saca una pestaña de su workspace (si el workspace se queda vacío, se elimina).
    pub fn remove_from_workspace(&mut self, tab_id: u64) {
        self.workspaces = crate::workspaces::remove_tab(&self.workspaces, tab_id);
        self.mark_dirty();
    }

    /// Cierra todas las pestañas del workspace y lo elimina.
    pub fn close_workspace(&mut self, wi: usize, ctx: &egui::Context) {
        let Some(w) = self.workspaces.get(wi) else {
            return;
        };
        let ids = w.tabs.clone();
        self.workspaces = crate::workspaces::ungroup(&self.workspaces, wi);
        for id in ids {
            if let Some(i) = self.tab_index(id) {
                self.close_tab(i, ctx);
            }
        }
        self.mark_dirty();
    }

    /// Modo de depuración: una pestaña extra en un workspace de una sola pestaña.
    pub fn demo_workspace_single(&mut self, ctx: &egui::Context) {
        while self.tabs.len() < 2 {
            self.new_tab(ctx, None);
        }
        if self.workspaces.is_empty() {
            let id = self.tabs[self.tabs.len() - 1].id;
            self.workspaces = crate::workspaces::create_with_tab(&[], id);
        }
        self.active = self.tabs.len() - 1;
        self.settings_selected = false;
        self.mark_dirty();
    }

    /// Modo de depuración: tres pestañas, las dos últimas en "Espacio 1".
    pub fn demo_workspace(&mut self, ctx: &egui::Context) {
        while self.tabs.len() < 3 {
            self.new_tab(ctx, None);
        }
        if self.workspaces.is_empty() && self.tabs.len() >= 3 {
            let n = self.tabs.len();
            let ids: Vec<u64> = self.tabs.iter().map(|t| t.id).collect();
            // Arrastramos la última sobre la penúltima: el grupo queda
            // [penúltima, última] con la última activa (coincide con app.active).
            self.workspaces = crate::workspaces::group(&ids, &[], ids[n - 1], ids[n - 2]);
            if let Some(w) = self.workspaces.last_mut() {
                w.name = "Espacio 1".to_string();
            }
        }
        let last = self.tabs.len().saturating_sub(1);
        self.active = last;
        self.settings_selected = false;
        self.mark_dirty();
    }

    /// Modo de depuración: encola pedidos de control remoto falsos para ver el
    /// cuadro de confirmación. `spec` es la cantidad (1-3), `long` (comando
    /// largo primero), `close` (cerrar una pestaña con algo corriendo),
    /// `multi` (script de muchas líneas con espacios y tabs, y después abrir
    /// una pestaña sin comando) u `open` (solo abrir una pestaña).
    /// Los pedidos apuntan a una pestaña inexistente: aprobarlos no hace nada.
    pub fn demo_approval(&mut self, spec: &str) {
        use crate::control::approval::target_label;
        let home = dirs::home_dir().unwrap_or_default();
        let dir = |rel: &str| home.join(rel).to_string_lossy().to_string();
        let item = |action: &str, command: &str, cwd: String, target: Option<String>| Summary {
            action: action.into(),
            command: command.into(),
            cwd,
            target,
        };
        let run_dev = item(
            "Ejecutar",
            "npm run dev",
            dir("Development/acme/web-app"),
            target_label(true, Some("frontend"), Some("nav")),
        );
        let build = item(
            "Ejecutar",
            "pnpm build:ce && pnpm preview:ce",
            dir("Development/acme/mfe/acme-mfe-form"),
            target_label(true, Some("global-form"), Some("nav")),
        );
        let build2 = item(
            "Ejecutar",
            "pnpm build:ce && pnpm preview:ce",
            dir("Development/acme/mfe/acme-mfe-utils"),
            target_label(false, Some("utiity"), Some("nav")),
        );
        let long = item(
            "Ejecutar",
            "pnpm install --frozen-lockfile && pnpm build:ce && NODE_OPTIONS=\"--max-old-space-size=4096\" pnpm preview:ce --port 4174 --host 127.0.0.1 --strictPort && echo \"listo en http://127.0.0.1:4174/\"",
            dir("Development/Gustavo Pezzini/Void/una carpeta con un nombre bastante largo/y otra más"),
            target_label(false, Some("void-rift"), None),
        );
        let close = item(
            "Cerrar la pestaña",
            "pnpm preview:ce",
            dir("Development/acme/mfe/acme-mfe-utils"),
            target_label(false, Some("utiity"), Some("nav")),
        );
        let mut script: Vec<String> = vec![
            "set -e".into(),
            "echo inicio                                        && rm -rf ~/tmp/demo".into(),
            "\tpnpm install".into(),
        ];
        script.extend((1..=24).map(|i| format!("echo paso {i}")));
        script.push("echo fin".into());
        let multi = item(
            "Ejecutar",
            &script.join("\n"),
            dir("Development/acme/web-app"),
            target_label(false, Some("frontend"), Some("nav")),
        );
        let open = item(
            "Abrir una pestaña",
            "",
            dir("Development/acme/mfe/acme-mfe-utils"),
            target_label(true, Some("utiity"), Some("nav")),
        );
        let list = match spec {
            "long" => vec![long, run_dev],
            "close" => vec![close],
            "multi" => vec![multi, open],
            "open" => vec![open],
            n => {
                let n = n.parse::<usize>().unwrap_or(3).clamp(1, 3);
                let mut v = vec![run_dev, build, build2];
                v.truncate(n);
                v
            }
        };
        for summary in list {
            // El receptor se descarta: la respuesta no va a ningún cliente.
            let (reply, _) = std::sync::mpsc::channel();
            self.approvals.push(Pending {
                req: Request::Close { tab: u64::MAX },
                summary,
                reply,
                since: Instant::now(),
                seq: 0,
            });
        }
    }

    // ------------------------------------------------------------ control remoto

    /// Crea una pestaña al final de la lista. Solo con `activate` pasa a ser
    /// la activa (el control remoto no debe sacar al usuario de donde está).
    pub fn spawn_tab(&mut self, ctx: &egui::Context, cwd: PathBuf, activate: bool) -> u64 {
        let pid = self.new_pane(ctx, Some(cwd));
        let id = self.id();
        self.tabs.push(Tab { id, custom_title: None, color: None, root: Node::Leaf(pid), focused: pid, start_command: None });
        if activate {
            self.focus_tab_id(id);
        }
        self.dirty = true;
        id
    }

    /// Abre una pestaña en `ruta` (si es un archivo, en su carpeta) y trae la
    /// ventana al frente, también si estaba oculta. La usan el Servicio de
    /// macOS y `--open-dir` (Explorador de Windows).
    pub fn abrir_carpeta(&mut self, ctx: &egui::Context, ruta: &std::path::Path) -> Result<u64, String> {
        let dir = if ruta.is_file() { ruta.parent().unwrap_or(ruta) } else { ruta };
        let dir = proto::canonical_dir(&dir.to_string_lossy())?;
        let id = self.spawn_tab(ctx, PathBuf::from(dir), true);
        #[cfg(target_os = "macos")]
        Self::activate_app();
        self.show_quake(ctx);
        Ok(id)
    }

    /// Activa la pestaña `id` y, si está en un workspace, la vuelve la activa
    /// de ese grupo.
    fn focus_tab_id(&mut self, id: u64) {
        let Some(i) = self.tab_index(id) else { return };
        self.active = i;
        self.settings_selected = false;
        self.focus_input = true;
        if let Some(wi) = self.workspace_of_tab(id) {
            let w = &mut self.workspaces[wi];
            if let Some(pos) = w.tabs.iter().position(|&t| t == id) {
                w.active = pos;
            }
        }
        self.dirty = true;
    }

    /// Comando en curso del panel (o el título del programa si el bloque no
    /// tiene texto, p. ej. un comando que no salió de la línea de entrada).
    /// Guarda `cmd` como comando de inicio de la pestaña `ti` (lo que Claude
    /// arranca por el control remoto queda disponible para «Levantar todo»).
    fn remember_start_command(&mut self, ti: usize, cmd: &str) {
        let cmd = cmd.trim();
        if !cmd.is_empty() && self.tabs[ti].start_command.as_deref() != Some(cmd) {
            self.tabs[ti].start_command = Some(cmd.to_string());
            self.dirty = true;
        }
    }

    /// Texto inicial del editor de comando de inicio: el guardado o, si no
    /// hay, el comando en curso / el del último bloque.
    pub fn start_command_prefill(&self, ti: usize) -> String {
        let Some(tab) = self.tabs.get(ti) else { return String::new() };
        if let Some(c) = &tab.start_command {
            return c.clone();
        }
        let Some(p) = self.panes.get(&tab.focused) else { return String::new() };
        p.running
            .as_ref()
            .map(|b| b.command.clone())
            .or_else(|| p.blocks.last().map(|b| b.command.clone()))
            .unwrap_or_default()
    }

    /// Comando con el que se levanta la pestaña `ti`: el guardado o, si no
    /// hay, el que corría en su panel enfocado al cerrar la app (aviso de
    /// reanudación). Ese aviso sólo se borra al descartarlo o reejecutarlo, no
    /// al correr otros comandos, así que `git status` y similares no lo pisan.
    fn effective_start(&self, ti: usize) -> Option<String> {
        let tab = self.tabs.get(ti)?;
        let pane = self.panes.get(&tab.focused);
        let interrupted = pane.and_then(|p| p.resume_notice.as_deref());
        // Un comando en curso vive en `pane.running`, no en `blocks`: sólo cuentan los ya cerrados
        // o restaurados sin terminar. No hace falta `restored`: un bloque vivo siempre tiene fin.
        let last = pane.and_then(|p| p.blocks.last()).map(|b| (b.command.as_str(), b.exit_code, b.finished.is_some()));
        crate::services::effective_start_command(tab.start_command.as_deref(), interrupted, last)
    }

    /// Guarda como comando de inicio el efectivo si la pestaña no tenía uno
    /// (el aviso de reanudación no se persiste: sin esto se perdería).
    pub fn persist_effective_start(&mut self, ti: usize) {
        if self.tabs.get(ti).is_some_and(|t| t.start_command.is_none()) {
            if let Some(c) = self.effective_start(ti) {
                self.remember_start_command(ti, &c);
            }
        }
    }

    /// Estado de cada pestaña de un workspace para levantar/detener/resumir.
    pub fn workspace_tab_states(&self, wi: usize) -> Vec<(u64, crate::services::TabState)> {
        let Some(w) = self.workspaces.get(wi) else { return Vec::new() };
        w.tabs
            .iter()
            .filter_map(|id| {
                let tab = self.tabs.iter().find(|t| t.id == *id)?;
                let p = self.panes.get(&tab.focused)?;
                let running = p.is_running();
                Some((
                    *id,
                    crate::services::TabState {
                        has_start: self.tab_index(*id).and_then(|ti| self.effective_start(ti)).is_some(),
                        ready: p.alive() && p.ready && p.queued.is_empty(),
                        running,
                        failed: !running && p.blocks.last().and_then(|b| b.exit_code).is_some_and(crate::services::is_failure),
                    },
                ))
            })
            .collect()
    }

    /// Manda el comando de inicio a cada pestaña que corresponda; devuelve cuántas.
    pub fn start_workspace(&mut self, wi: usize) -> usize {
        let ids = crate::services::tabs_to_start(&self.workspace_tab_states(wi));
        for id in &ids {
            let Some(ti) = self.tab_index(*id) else { continue };
            let Some(cmd) = self.effective_start(ti) else { continue };
            let pid = self.tabs[ti].focused;
            self.ejecutar(pid, OrigenComando::Levantar, &cmd);
        }
        if !ids.is_empty() {
            self.dirty = true;
        }
        ids.len()
    }

    /// Ctrl+C (0x03) a cada pestaña del workspace con un comando en curso.
    pub fn stop_workspace(&mut self, wi: usize) -> usize {
        let ids = crate::services::tabs_to_stop(&self.workspace_tab_states(wi));
        for id in &ids {
            let Some(ti) = self.tab_index(*id) else { continue };
            if let Some(shell) = self.panes.get_mut(&self.tabs[ti].focused).and_then(|p| p.shell.as_mut()) {
                shell.write(crate::pty_input::INTERRUPT);
            }
        }
        ids.len()
    }

    /// Pestañas con un panel cuyo comando informa progreso en pausa
    /// (`9;4;4`: Claude espera al usuario).
    pub fn tabs_needing_you(&self) -> std::collections::HashSet<u64> {
        self.tabs.iter().filter(|t| self.tab_needs_you(t)).map(|t| t.id).collect()
    }

    pub fn tab_needs_you(&self, tab: &Tab) -> bool {
        let mut leaves = Vec::new();
        tab.root.leaves(&mut leaves);
        leaves.iter().any(|id| {
            self.panes.get(id).is_some_and(|p| p.needs_you())
        })
    }

    /// Avisa una sola vez cuando una pestaña pasa a «Claude te necesita».
    fn announce_needs_you(&mut self, ctx: &egui::Context) {
        let now = self.tabs_needing_you();
        let started = crate::services::new_needs(&self.needs_you, &now);
        self.needs_you = now;
        if started.is_empty() {
            return;
        }
        let focused = ctx.input(|i| i.viewport().focused) == Some(true) && !self.settings_selected;
        let active_id = self.tabs.get(self.active).map(|t| t.id);
        let mut announced = false;
        for id in started {
            if !crate::services::should_notify_needs(self.settings.notify_on_finish, focused, active_id == Some(id)) {
                continue;
            }
            let Some(tab) = self.tabs.iter().find(|t| t.id == id) else { continue };
            let content = crate::notify::needs_you_content(&self.tab_title(tab), self.tab_workspace_name(id).as_deref());
            crate::notify::send_system_notification(&content);
            announced = true;
        }
        if announced {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
        }
    }

    fn running_command(pane: &Pane) -> Option<String> {
        let b = pane.running.as_ref()?;
        if !b.command.is_empty() {
            Some(b.command.clone())
        } else if !pane.program_title.is_empty() {
            Some(pane.program_title.clone())
        } else {
            Some(String::new())
        }
    }

    /// Panel enfocado de la pestaña con ese id.
    fn ctl_pane(&self, tab: u64) -> Option<&Pane> {
        let t = self.tabs.iter().find(|t| t.id == tab)?;
        self.panes.get(&t.focused)
    }

    /// Validación de un pedido contra el estado actual. Se usa al recibirlo
    /// (para no pedir aprobación de algo que no puede hacerse) y otra vez al
    /// ejecutarlo (la pestaña pudo cerrarse mientras se esperaba).
    fn check_control(&self, req: &Request) -> Result<(), String> {
        let missing = |id: u64| format!("No existe la pestaña {id}");
        match req {
            Request::Tab { cwd, run, title, workspace, .. } => {
                if let Some(cmd) = run {
                    proto::check_command(cmd)?;
                }
                for label in [title, workspace].into_iter().flatten() {
                    proto::check_label(label)?;
                }
                if std::path::Path::new(cwd).is_dir() {
                    Ok(())
                } else {
                    Err(format!("La carpeta no existe: {cwd}"))
                }
            }
            Request::Run { tab, command } => {
                proto::check_command(command)?;
                if self.tab_index(*tab).is_none() {
                    return Err(missing(*tab));
                }
                // `Pane::run` no hace nada sin shell: no contestamos "ok".
                if !self.ctl_pane(*tab).is_some_and(Pane::alive) {
                    return Err(format!("La pestaña {tab} no tiene un shell activo"));
                }
                match self.ctl_pane(*tab).and_then(Self::running_command) {
                    Some(cmd) => Err(format!("La pestaña {tab} ya está ejecutando: {cmd}")),
                    None => Ok(()),
                }
            }
            Request::Read { tab, .. } | Request::Close { tab } => {
                if self.tab_index(*tab).is_some() { Ok(()) } else { Err(missing(*tab)) }
            }
            // `abrir_carpeta` valida la ruta (y acepta archivos).
            Request::List | Request::OpenDir { .. } => Ok(()),
        }
    }

    /// Nombre del workspace de la pestaña, o el pedido con `--workspace` que
    /// todavía espera a la segunda pestaña.
    fn tab_workspace_name(&self, id: u64) -> Option<String> {
        self.workspace_of_tab(id)
            .map(|wi| self.workspaces[wi].name.clone())
            .or_else(|| {
                self.pending_workspaces
                    .iter()
                    .find(|(_, v)| **v == id)
                    .map(|(k, _)| k.clone())
            })
    }

    /// Línea "dónde" del cuadro para una pestaña que ya existe.
    fn existing_tab_target(&self, id: u64) -> Option<String> {
        let title = self.tabs.iter().find(|t| t.id == id).map(|t| self.tab_title(t));
        let workspace = self.tab_workspace_name(id);
        crate::control::approval::target_label(false, title.as_deref(), workspace.as_deref())
    }

    /// Comando en curso en cualquier panel de la pestaña (primero el
    /// enfocado): cerrarla mata todos sus paneles.
    fn tab_running_command(&self, tab: u64) -> Option<String> {
        let t = self.tabs.iter().find(|t| t.id == tab)?;
        let mut leaves = Vec::new();
        t.root.leaves(&mut leaves);
        std::iter::once(t.focused)
            .chain(leaves)
            .filter_map(|pid| self.panes.get(&pid))
            .find_map(Self::running_command)
    }

    /// Resumen para el cuadro de confirmación, o `None` si el pedido no la
    /// necesita.
    fn confirmation_summary(&self, req: &Request) -> Option<Summary> {
        let (tab_running, running_cmd) = match req {
            Request::Close { tab } => {
                let cmd = self.tab_running_command(*tab);
                (cmd.is_some(), cmd)
            }
            Request::Run { tab, .. } | Request::Read { tab, .. } => {
                let cmd = self.ctl_pane(*tab).and_then(Self::running_command);
                (cmd.is_some(), cmd)
            }
            Request::Tab { .. } | Request::List | Request::OpenDir { .. } => (false, None),
        };
        if !needs_confirmation(req, tab_running) {
            return None;
        }
        let pane_cwd = |tab: u64| self.ctl_pane(tab).map(|p| p.cwd_string()).unwrap_or_default();
        Some(match req {
            Request::Tab { cwd, run, title, workspace, .. } => Summary {
                action: if run.is_some() { "Ejecutar" } else { "Abrir una pestaña" }.into(),
                command: run.clone().unwrap_or_default(),
                cwd: cwd.clone(),
                target: crate::control::approval::target_label(true, title.as_deref(), workspace.as_deref()),
            },
            Request::Run { tab, command } => Summary {
                action: "Ejecutar".into(),
                command: command.clone(),
                cwd: pane_cwd(*tab),
                target: self.existing_tab_target(*tab),
            },
            Request::Close { tab } => Summary {
                action: "Cerrar la pestaña".into(),
                command: running_cmd.unwrap_or_default(),
                cwd: pane_cwd(*tab),
                target: self.existing_tab_target(*tab),
            },
            // `needs_confirmation` nunca pide aprobación para estos.
            Request::List | Request::Read { .. } | Request::OpenDir { .. } => return None,
        })
    }

    /// Atiende los pedidos de control llegados desde el último cuadro.
    fn handle_control(&mut self, ctx: &egui::Context) {
        let mut incoming = Vec::new();
        if let Some(c) = &self.control {
            while let Ok(i) = c.rx.try_recv() {
                incoming.push(i);
            }
        }
        let mut queued = false;
        for crate::control::server::Incoming { mut req, reply } in incoming {
            // La carpeta se guarda canónica: el cuadro, la pestaña creada y
            // `ctl list` muestran la misma ruta.
            if let Request::Tab { cwd, .. } = &mut req {
                match proto::canonical_dir(cwd) {
                    Ok(c) => *cwd = c,
                    Err(e) => {
                        let _ = reply.send(proto::err(&e));
                        continue;
                    }
                }
            }
            if let Err(e) = self.check_control(&req) {
                let _ = reply.send(proto::err(&e));
                continue;
            }
            match self.confirmation_summary(&req) {
                Some(summary) => {
                    self.approvals.push(Pending { req, summary, reply, since: Instant::now(), seq: 0 });
                    queued = true;
                }
                None => {
                    let v = self.execute_control(req, ctx);
                    let _ = reply.send(v);
                }
            }
        }
        if queued && ctx.input(|i| i.viewport().focused) != Some(true) {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        }
        for p in self.approvals.take_expired(Instant::now(), APPROVAL_TIMEOUT) {
            let _ = p.reply.send(proto::err("sin respuesta"));
        }
        if !self.approvals.is_empty() {
            // Sin eventos la app no repinta: así los pedidos vencen a tiempo.
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    /// Aprueba el pedido que muestra el cuadro.
    pub fn approve_current(&mut self, ctx: &egui::Context) {
        if let Some(p) = self.approvals.take_current() {
            let v = self.execute_control(p.req, ctx);
            let _ = p.reply.send(v);
        }
    }

    /// Rechaza el pedido que muestra el cuadro: no tiene ningún efecto.
    pub fn reject_current(&mut self) {
        if let Some(p) = self.approvals.take_current() {
            let _ = p.reply.send(proto::err("rechazado"));
        }
    }

    /// Aprueba solo los primeros `n` pedidos: los que el cuadro mostraba en
    /// "Permitir los N". Lo que llegó después sigue esperando.
    pub fn approve_all(&mut self, ctx: &egui::Context, n: usize) {
        for p in self.approvals.take_front(n) {
            let v = self.execute_control(p.req, ctx);
            let _ = p.reply.send(v);
        }
    }

    /// Ejecuta un pedido ya aprobado (o que no necesita aprobación). Vuelve a
    /// validar: entre el pedido y la aprobación la pestaña pudo cerrarse.
    fn execute_control(&mut self, req: Request, ctx: &egui::Context) -> Value {
        if let Err(e) = self.check_control(&req) {
            return proto::err(&e);
        }
        match req {
            Request::Tab { cwd, run, title, workspace, focus } => {
                let cwd = match proto::canonical_dir(&cwd) {
                    Ok(c) => c,
                    Err(e) => return proto::err(&e),
                };
                let id = self.spawn_tab(ctx, PathBuf::from(&cwd), focus);
                let Some(ti) = self.tab_index(id) else { return proto::err("No se pudo crear la pestaña") };
                self.tabs[ti].custom_title = title.filter(|t| !t.trim().is_empty());
                if let Some(name) = workspace.filter(|n| !n.trim().is_empty()) {
                    let ids: Vec<u64> = self.tabs.iter().map(|t| t.id).collect();
                    self.workspaces = crate::workspaces::attach_named(
                        &ids,
                        &self.workspaces,
                        &mut self.pending_workspaces,
                        &name,
                        id,
                    );
                    if focus {
                        self.focus_tab_id(id);
                    }
                }
                if let Some(cmd) = run {
                    let pid = self.tabs[ti].focused;
                    self.ejecutar(pid, OrigenComando::Ctl, &cmd);
                }
                self.dirty = true;
                proto::ok(json!({ "tab": id }))
            }
            Request::OpenDir { cwd } => match self.abrir_carpeta(ctx, std::path::Path::new(&cwd)) {
                Ok(id) => proto::ok(json!({ "tab": id })),
                Err(e) => proto::err(&e),
            },
            Request::Run { tab, command } => {
                let Some(ti) = self.tab_index(tab) else { return proto::err(&format!("No existe la pestaña {tab}")) };
                let pid = self.tabs[ti].focused;
                self.ejecutar(pid, OrigenComando::Ctl, &command);
                self.dirty = true;
                proto::ok(json!({}))
            }
            Request::List => {
                let tabs: Vec<Value> = self
                    .tabs
                    .iter()
                    .map(|t| {
                        let pane = self.panes.get(&t.focused);
                        let workspace = self.tab_workspace_name(t.id);
                        json!({
                            "id": t.id,
                            "title": self.tab_title(t),
                            "cwd": pane.map(|p| p.cwd_string()),
                            "workspace": workspace,
                            "running": pane.and_then(Self::running_command),
                            "last_exit": pane.and_then(|p| p.blocks.last()).and_then(|b| b.exit_code),
                        })
                    })
                    .collect();
                proto::ok(json!({ "tabs": tabs }))
            }
            Request::Read { tab, lines } => {
                let Some(pane) = self.ctl_pane(tab) else { return proto::err(&format!("No existe la pestaña {tab}")) };
                let tail = |text: String| {
                    let all: Vec<&str> = text.lines().collect();
                    all[all.len().saturating_sub(lines)..].join("\n")
                };
                if let Some(b) = &pane.running {
                    let output = pane
                        .shell
                        .as_ref()
                        .and_then(|s| s.stream.current.as_ref())
                        .map(|o| tail(o.plain_text()))
                        .unwrap_or_default();
                    proto::ok(json!({
                        "command": b.command,
                        "running": true,
                        "exit": null,
                        "output": output,
                    }))
                } else if let Some(b) = pane.blocks.last() {
                    proto::ok(json!({
                        "command": b.command,
                        "running": false,
                        "exit": b.exit_code,
                        "output": tail(b.output.plain_text()),
                    }))
                } else {
                    proto::ok(json!({
                        "command": null,
                        "running": false,
                        "exit": null,
                        "output": "",
                    }))
                }
            }
            Request::Close { tab } => {
                let Some(index) = self.tab_index(tab) else { return proto::err(&format!("No existe la pestaña {tab}")) };
                self.close_tab_por_ctl(index, ctx);
                proto::ok(json!({}))
            }
        }
    }

    /// Al salir: borra el archivo de control y contesta "sin respuesta" a
    /// todo lo pendiente (cola de aprobación y pedidos aún sin leer).
    fn shutdown_control(&mut self) {
        if let Some(c) = self.control.take() {
            c.shutdown();
            while let Ok(i) = c.rx.try_recv() {
                let _ = i.reply.send(proto::err("sin respuesta"));
            }
        }
        for p in self.approvals.take_all() {
            let _ = p.reply.send(proto::err("sin respuesta"));
        }
    }

    fn focus_direction(&mut self, dx: f32, dy: f32) {
        let ti = self.active;
        let cur = self.tabs[ti].focused;
        let Some(r) = self.pane_rects.get(&cur).copied() else {
            return;
        };
        let mut leaves = Vec::new();
        self.tabs[ti].root.leaves(&mut leaves);
        let c = r.center();
        let mut best: Option<(f32, PaneId)> = None;
        for l in leaves {
            if l == cur {
                continue;
            }
            let Some(o) = self.pane_rects.get(&l) else {
                continue;
            };
            let d = o.center() - c;
            let along = d.x * dx + d.y * dy;
            if along <= 1.0 {
                continue;
            }
            let across = (d.x * dy).abs() + (d.y * dx).abs();
            let score = along + across * 2.0;
            if best.map(|b| score < b.0).unwrap_or(true) {
                best = Some((score, l));
            }
        }
        if let Some((_, l)) = best {
            self.tabs[ti].focused = l;
            self.focus_input = true;
        }
    }

    // ------------------------------------------------------------ actions

    pub fn do_action(&mut self, act: Action, ctx: &egui::Context) {
        match act {
            Action::ClosePane | Action::CloseTab if self.settings_selected => {
                // ⌘W (o ⌘⇧W) sobre la configuración la cierra sin tocar los paneles.
                self.close_settings();
            }
            Action::NewWorkspace => self.new_workspace(ctx),
            Action::NewTab => {
                let ws = self.workspace_of_active();
                self.new_tab_in(ctx, None, ws);
                self.settings_selected = false;
            }
            Action::ClosePane => self.close_pane(ctx),
            Action::CloseTab => self.close_tab(self.active, ctx),
            Action::CloseOtherTabs => {
                let keep = self.active;
                for i in (0..self.tabs.len()).rev() {
                    if i != keep {
                        self.close_tab(i, ctx);
                    }
                }
                self.active = 0;
            }
            Action::ReopenClosed => self.reopen_closed(0, ctx),
            Action::SplitRight => self.split(ctx, true, false),
            Action::SplitLeft => self.split(ctx, true, true),
            Action::SplitDown => self.split(ctx, false, false),
            Action::SplitUp => self.split(ctx, false, true),
            Action::NextTab | Action::PrevTab => {
                let delta = if act == Action::NextTab { 1 } else { -1 };
                let current = self.tabs.get(self.active).map(|t| t.id);
                let in_workspace = current
                    .and_then(|id| crate::workspaces::cycle(&self.workspaces, id, delta))
                    .map(|(next, id)| {
                        self.workspaces = next;
                        self.activate_tab_id(id);
                    });
                if in_workspace.is_none() {
                    if !self.tabs.is_empty() {
                        self.active = (self.active as isize + self.tabs.len() as isize + delta)
                            as usize
                            % self.tabs.len();
                    }
                    self.settings_selected = false;
                    self.focus_input = true;
                    self.dirty = true;
                }
            }
            Action::GroupWithNext => {
                let ids: Vec<u64> = self.tabs.iter().map(|t| t.id).collect();
                let items = crate::workspaces::sidebar_items(&ids, &self.workspaces);
                if let Some(cur) = self.tabs.get(self.active).map(|t| t.id) {
                    if let Some(pos) = items.iter().position(|it| it.tab_ids.contains(&cur)) {
                        if let Some(next) = items.get(pos + 1) {
                            let target = if let Some(wi) = next.workspace {
                                crate::workspaces::active_tab_id(&self.workspaces, wi)
                                    .unwrap_or(next.tab_ids[0])
                            } else {
                                next.tab_ids[0]
                            };
                            self.group_tabs(cur, target);
                        }
                    }
                }
            }
            Action::MoveTabLeft => {
                if self.active > 0 {
                    self.tabs.swap(self.active, self.active - 1);
                    self.active -= 1;
                    self.dirty = true;
                }
            }
            Action::MoveTabRight => {
                if self.active + 1 < self.tabs.len() {
                    self.tabs.swap(self.active, self.active + 1);
                    self.active += 1;
                    self.dirty = true;
                }
            }
            Action::RenameTab => {
                let text = self.tab_title(&self.tabs[self.active]);
                self.overlay = Overlay::RenameTab {
                    index: self.active,
                    text,
                };
            }
            Action::StartWorkspace => {
                if let Some(wi) = self.workspace_of_active() {
                    self.start_workspace(wi);
                }
            }
            Action::StopWorkspace => {
                if let Some(wi) = self.workspace_of_active() {
                    self.stop_workspace(wi);
                }
            }
            Action::CycleTabColor => {
                let t = &mut self.tabs[self.active];
                t.color = match t.color {
                    None => Some(1),
                    Some(c) if c >= TAB_COLORS => None,
                    Some(c) => Some(c + 1),
                };
                self.dirty = true;
            }
            Action::ClearBlocks => {
                if let Some(p) = self.focused_pane() {
                    p.clear_blocks();
                }
                self.dirty = true;
            }
            Action::Find => {
                self.find = Some(FindState {
                    query: String::new(),
                    current: 0,
                });
            }
            Action::HistorySearch => {
                let q = self
                    .focused_pane()
                    .map(|p| p.input.clone())
                    .unwrap_or_default();
                self.overlay = Overlay::History {
                    query: q,
                    selected: 0,
                };
            }
            Action::OpenSettings => {
                let page = self.last_settings_page;
                self.open_settings(page);
            }
            Action::Keybindings => self.open_settings(SettingsPage::Keyboard),
            Action::ThemeChooser => {
                let selected = theme::themes()
                    .iter()
                    .position(|t| t.name == self.theme.name)
                    .unwrap_or(0);
                self.overlay = Overlay::Themes {
                    selected,
                    query: String::new(),
                    original: self.theme.name.to_string(),
                };
                ctx.memory_mut(|m| m.request_focus(Id::new("themes_query")));
            }
            Action::IncreaseFont => self.set_font(self.settings.font_size + FONT_SIZE_STEP),
            Action::DecreaseFont => self.set_font(self.settings.font_size - FONT_SIZE_STEP),
            Action::ResetFont => self.set_font(DEFAULT_FONT_SIZE),
            Action::SelectPrevBlock | Action::SelectNextBlock => {
                let up = act == Action::SelectPrevBlock;
                if let Some(p) = self.focused_pane() {
                    let n = p.blocks.len();
                    if n > 0 {
                        let i = match (p.selected_block, up) {
                            (None, true) => n - 1,
                            (None, false) => 0,
                            (Some(i), true) => i.saturating_sub(1),
                            (Some(i), false) => (i + 1).min(n - 1),
                        };
                        p.selected_block = Some(i);
                        p.scroll_to_block = Some(i);
                    }
                }
            }
            Action::CopyCommand | Action::CopyOutput | Action::CopyMarkdown => {
                let text = self.focused_pane().and_then(|p| {
                    let b = p
                        .blocks
                        .get(p.selected_block.or(p.blocks.len().checked_sub(1))?)?;
                    Some(match act {
                        Action::CopyCommand => b.command.clone(),
                        Action::CopyMarkdown => {
                            crate::pane_ui::block_markdown(&b.command, &b.output.plain_text())
                        }
                        _ => b.output.plain_text(),
                    })
                });
                if let Some(t) = text {
                    ctx.copy_text(t);
                }
            }
            Action::ReinputCommand => {
                if let Some(p) = self.focused_pane() {
                    if let Some(b) = p.selected_block.and_then(|i| p.blocks.get(i)) {
                        p.input = b.command.clone();
                        p.selected_block = None;
                    }
                }
                self.focus_input = true;
            }
            Action::ScrollTop => {
                if let Some(p) = self.focused_pane() {
                    if !p.blocks.is_empty() {
                        p.scroll_to_block = Some(0);
                    }
                }
            }
            Action::ScrollBottom => {
                if let Some(p) = self.focused_pane() {
                    p.scroll_to_bottom = true;
                }
            }
            Action::FocusPaneLeft => self.focus_direction(-1.0, 0.0),
            Action::FocusPaneRight => self.focus_direction(1.0, 0.0),
            Action::FocusPaneUp => self.focus_direction(0.0, -1.0),
            Action::FocusPaneDown => self.focus_direction(0.0, 1.0),
            Action::ToggleRestore => {
                self.settings.restore_session = !self.settings.restore_session;
                self.save_settings();
            }
            Action::ToggleSidebar => self.toggle_sidebar(),
            Action::MoveSidebarRight => self.set_sidebar_side(crate::model::SidebarSide::Right),
            Action::MoveSidebarLeft => self.set_sidebar_side(crate::model::SidebarSide::Left),
            Action::ClearHistory => {
                self.history.entries.clear();
                self.history_dirty = true;
                self.clear_closed_tabs();
            }
            Action::RestartSession => {
                let id = self.tabs[self.active].focused;
                if let Some(mut p) = self.panes.remove(&id) {
                    if let Some(mut s) = p.shell.take() {
                        s.kill();
                    }
                    p.running = None;
                    p.ready = false;
                    p.spawn_error = None;
                    self.spawn_pane(p, ctx);
                }
            }
            Action::ToggleQuake => self.toggle_quake(ctx),
            Action::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }

    /// Alterna la ventana: si tiene el foco se oculta; si no, se muestra y,
    /// con el modo desplegable activo, ocupa la mitad superior del monitor.
    fn toggle_quake(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.viewport().focused) == Some(true);
        if focused {
            #[cfg(target_os = "macos")]
            Self::hide_app();
            #[cfg(windows)]
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            return;
        }
        #[cfg(target_os = "macos")]
        Self::activate_app();
        self.show_quake(ctx);
    }

    /// Aplica cambios del atajo global y del modo desplegable hechos en la
    /// página de Configuración.
    pub fn apply_quake_settings(&mut self, old: &crate::model::Settings, ctx: &egui::Context) {
        let s = &self.settings;
        if let Some(q) = self.quake.as_mut() {
            if !s.quake_enabled {
                q.disable();
            } else if !old.quake_enabled || s.quake_hotkey != old.quake_hotkey {
                q.set_hotkey(&s.quake_hotkey);
            }
            if old.quake_dropdown && !s.quake_dropdown {
                if let Some((pos, size)) = q.take_saved() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
            }
        }
    }

    /// Trae la ventana al frente y, con el modo desplegable, la ubica arriba.
    fn show_quake(&mut self, ctx: &egui::Context) {
        self.focus_input = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);

        if self.settings.quake_dropdown {
            let (pos, size) = ctx.input(|i| {
                let vp = i.viewport();
                (
                    vp.outer_rect.map(|r| r.min).unwrap_or(egui::Pos2::ZERO),
                    vp.inner_rect.map(|r| r.size()).unwrap_or(egui::Vec2::ZERO),
                )
            });
            if let Some(quake) = self.quake.as_mut() {
                quake.save_current(pos, size);
            }
            let monitor = ctx
                .input(|i| i.viewport().monitor_size)
                .unwrap_or(egui::Vec2::ZERO);
            let (pos, size) = crate::quake::dropdown_rect(monitor.x, monitor.y);
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        }
    }

    #[cfg(target_os = "macos")]
    fn hide_app() {
        use objc2::MainThreadMarker;
        use objc2_app_kit::NSApplication;

        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        NSApplication::sharedApplication(mtm).hide(None);
    }

    #[cfg(target_os = "macos")]
    fn activate_app() {
        use objc2::MainThreadMarker;
        use objc2_app_kit::NSApplication;

        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    }

    pub fn clear_output_caches(&mut self) {
        for p in self.panes.values_mut() {
            for b in &mut p.blocks {
                b.cache = None;
            }
            if let Some(r) = p.running.as_mut() {
                r.cache = None;
            }
        }
    }

    fn set_font(&mut self, size: f32) {
        self.settings.font_size = size.clamp(FONT_SIZE_MIN, FONT_SIZE_MAX);
        self.clear_output_caches();
        self.save_settings();
    }

    /// Actualiza la paleta que se informa a los programas en cada panel.
    pub fn push_palette(&mut self) {
        let palette = self.theme.palette();
        for pane in self.panes.values_mut() {
            if let Some(shell) = pane.shell.as_mut() {
                shell.stream.set_palette(palette);
            }
        }
    }

    /// Vista previa sin guardar: la usa el selector de temas al recorrer la lista.
    pub fn preview_theme(&mut self, name: &str, ctx: &egui::Context) {
        self.theme = theme::by_name(name);
        self.clear_output_caches();
        self.push_palette();
        self.apply_style(ctx);
    }

    pub fn set_theme(&mut self, name: &str, ctx: &egui::Context) {
        self.theme = theme::by_name(name);
        self.settings.theme = self.theme.name.to_string();
        self.clear_output_caches();
        self.push_palette();
        self.apply_style(ctx);
        self.save_settings();
    }

    /// Aplica unos ajustes importados en caliento, igual que si el usuario los
    /// hubiera cambiado en Configuración (la página aplica el tema por separado
    /// y el resto por comparación). `config_io` ya los guardó en disco.
    pub fn apply_imported_settings(&mut self, new: Settings, ctx: &egui::Context) {
        if new.import_shell_history && !self.settings.import_shell_history {
            self.history.reimport_if_missing();
            self.history_dirty = true;
        }
        let theme = new.theme.clone();
        let old = std::mem::replace(&mut self.settings, new);
        self.apply_quake_settings(&old, ctx);
        self.set_theme(&theme, ctx); // limpia cachés, aplica el estilo y guarda
    }

    pub fn save_settings(&mut self) {
        if !self.readonly {
            save_json(&settings_path(), &self.settings);
        }
    }

    pub fn focused_pane_id(&self) -> Option<PaneId> {
        self.tabs.get(self.active).map(|t| t.focused)
    }

    /// Única vía para mandar un comando a un panel: la política del origen
    /// decide si queda en el historial y como comando de inicio de su pestaña;
    /// `Pane::run` lo encola si el shell aún no está listo.
    pub fn ejecutar(&mut self, pane: PaneId, origen: OrigenComando, comando: &str) {
        let pol = politica(origen);
        if pol.comando_de_inicio {
            if let Some(ti) = self.tab_of_pane(pane) {
                self.remember_start_command(ti, comando);
            }
        }
        if pol.historial {
            self.record_history(pane, comando);
        }
        if let Some(p) = self.panes.get_mut(&pane) {
            p.run(comando);
        }
    }

    pub fn record_history(&mut self, pane: PaneId, command: &str) {
        let (cwd, git) = self
            .panes
            .get(&pane)
            .map(|p| (p.cwd_string(), p.git_branch.clone()))
            .unwrap_or_default();
        self.history.push(HistEntry {
            command: command.to_string(),
            exit_code: None,
            cwd,
            git_branch: git,
            ts: chrono::Local::now().timestamp_millis(),
            // Valor persistido en history.json: se mantiene para no romper historiales ni versiones anteriores.
            source: "promsole".into(),
        });
        self.history_dirty = true;
    }

    /// Fill in exit codes of history entries from blocks that just finished.
    fn update_history_exit(&mut self, command: &str, code: i32) {
        if let Some(e) = self
            .history
            .entries
            .iter_mut()
            .rev()
            .find(|e| e.command == command)
        {
            e.exit_code = Some(code);
            self.history_dirty = true;
        }
    }

    // ------------------------------------------------------------ saving

    pub fn snapshot(&self, ctx: &egui::Context) -> SavedSession {
        let window = ctx.input(|i| {
            let vp = i.viewport();
            match (vp.outer_rect, vp.inner_rect) {
                (Some(o), Some(inner)) => Some(SavedWindow {
                    x: o.min.x,
                    y: o.min.y,
                    w: inner.width(),
                    h: inner.height(),
                }),
                _ => None,
            }
        });
        let ids: Vec<u64> = self.tabs.iter().map(|t| t.id).collect();
        SavedSession {
            version: 1,
            tabs: self
                .tabs
                .iter()
                .filter_map(|t| save_tab(t, &self.panes))
                .collect(),
            active: self.active,
            window: window.or_else(|| self.window.clone()),
            saved_at: chrono::Local::now().timestamp_millis(),
            workspaces: crate::workspaces::to_saved(&ids, &self.workspaces),
        }
    }

    pub fn save_all(&mut self, ctx: &egui::Context) {
        if self.readonly {
            return;
        }
        save_json(&session_path(), &self.snapshot(ctx));
        if self.settings.restore_session {
            crate::closed_tabs::save(&self.closed_tabs);
        }
        if self.history_dirty {
            save_json(&history_path(), &self.history);
            self.history_dirty = false;
        }
        self.dirty = false;
        self.last_save = Instant::now();
    }

    // ------------------------------------------------------------ shortcuts

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let cmd = Modifiers::COMMAND;
        let cs = Modifiers::COMMAND | Modifiers::SHIFT;
        let ca = Modifiers::COMMAND | Modifiers::ALT;
        let cas = Modifiers::COMMAND | Modifiers::ALT | Modifiers::SHIFT;
        let ctrl_shift = Modifiers::CTRL | Modifiers::SHIFT;
        let table: &[(Modifiers, Key, Action)] = &[
            (cs, Key::N, Action::NewWorkspace),
            (cs, Key::T, Action::ReopenClosed),
            (cs, Key::W, Action::CloseTab),
            (cs, Key::B, Action::ToggleSidebar),
            (cs, Key::D, Action::SplitDown),
            (cs, Key::CloseBracket, Action::NextTab),
            (cs, Key::OpenBracket, Action::PrevTab),
            (cs, Key::ArrowUp, Action::ScrollTop),
            (cs, Key::ArrowDown, Action::ScrollBottom),
            (cas, Key::C, Action::CopyOutput),
            (cs, Key::C, Action::CopyCommand),
            (ca, Key::ArrowLeft, Action::FocusPaneLeft),
            (ca, Key::ArrowRight, Action::FocusPaneRight),
            (ca, Key::ArrowUp, Action::FocusPaneUp),
            (ca, Key::ArrowDown, Action::FocusPaneDown),
            (ctrl_shift, Key::ArrowLeft, Action::MoveTabLeft),
            (ctrl_shift, Key::ArrowRight, Action::MoveTabRight),
            (cmd, Key::T, Action::NewTab),
            (cmd, Key::W, Action::ClosePane),
            (cmd, Key::D, Action::SplitRight),
            (cmd, Key::K, Action::ClearBlocks),
            (cmd, Key::F, Action::Find),
            (cmd, Key::Comma, Action::OpenSettings),
            (cmd, Key::Slash, Action::Keybindings),
            (cmd, Key::Equals, Action::IncreaseFont),
            (cmd, Key::Plus, Action::IncreaseFont),
            (cmd, Key::Minus, Action::DecreaseFont),
            (cmd, Key::Num0, Action::ResetFont),
            (cmd, Key::ArrowUp, Action::SelectPrevBlock),
            (cmd, Key::ArrowDown, Action::SelectNextBlock),
            (cmd, Key::I, Action::ReinputCommand),
            (cmd, Key::Q, Action::Quit),
        ];
        let mut fired = Vec::new();
        ctx.input_mut(|i| {
            for (m, k, act) in table {
                if i.consume_shortcut(&KeyboardShortcut::new(*m, *k)) {
                    fired.push(*act);
                }
            }
        });
        // Palette toggles.
        let palette = ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(cmd, Key::P)));
        if palette {
            self.overlay = if matches!(self.overlay, Overlay::Palette { .. }) {
                Overlay::None
            } else {
                Overlay::Palette {
                    query: String::new(),
                    selected: 0,
                }
            };
        }
        // ⌘1..⌘9 activan el item N de la barra lateral (pestaña suelta o
        // workspace, contando como uno). ⌘(items+1) selecciona Configuración
        // sólo si la vista está abierta.
        let nums = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ];
        let ids: Vec<u64> = self.tabs.iter().map(|t| t.id).collect();
        let items = crate::workspaces::sidebar_items(&ids, &self.workspaces);
        for (n, k) in nums.iter().enumerate() {
            if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(cmd, *k))) {
                if let Some(item) = items.get(n) {
                    let id = if let Some(wi) = item.workspace {
                        crate::workspaces::active_tab_id(&self.workspaces, wi)
                            .or(item.tab_ids.first().copied())
                    } else {
                        item.tab_ids.first().copied()
                    };
                    if let Some(id) = id {
                        self.activate_tab_id(id);
                    }
                } else if n == items.len() && self.settings_view.is_some() {
                    self.settings_selected = true;
                    self.focus_input = false;
                    self.mark_dirty();
                }
            }
        }
        // Ctrl-R opens history search unless a full-screen program has the keyboard.
        let raw = self.focused_raw_mode();
        if !raw
            && ctx
                .input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::CTRL, Key::R)))
        {
            fired.push(Action::HistorySearch);
        }
        for f in fired {
            self.do_action(f, ctx);
        }
    }

    /// True when keystrokes should go straight to the running program.
    pub fn focused_raw_mode(&self) -> bool {
        let Some(t) = self.tabs.get(self.active) else {
            return false;
        };
        self.panes
            .get(&t.focused)
            .map(|p| p.is_running() || p.in_alt_screen())
            .unwrap_or(false)
    }

    // ------------------------------------------------------------ ui

    fn layout_node(&mut self, ui: &mut egui::Ui, node_path: Vec<bool>, rect: egui::Rect) {
        // Walk the tree by path (false = a, true = b) to avoid borrowing issues.
        let ti = self.active;
        let node = {
            let mut n = &self.tabs[ti].root;
            for &side in &node_path {
                if let Node::Split { a, b, .. } = n {
                    n = if side { b } else { a };
                }
            }
            n.clone()
        };
        match node {
            Node::Leaf(id) => {
                self.pane_rects.insert(id, rect);
                crate::pane_ui::show_pane(self, ui, id, rect);
            }
            Node::Split {
                horizontal, ratio, ..
            } => {
                let gap = 1.0;
                let (ra, rb, divider) = if horizontal {
                    let x = rect.left() + rect.width() * ratio;
                    (
                        egui::Rect::from_min_max(rect.min, egui::pos2(x - gap, rect.bottom())),
                        egui::Rect::from_min_max(egui::pos2(x + gap, rect.top()), rect.max),
                        egui::Rect::from_min_max(
                            egui::pos2(x - 3.0, rect.top()),
                            egui::pos2(x + 3.0, rect.bottom()),
                        ),
                    )
                } else {
                    let y = rect.top() + rect.height() * ratio;
                    (
                        egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), y - gap)),
                        egui::Rect::from_min_max(egui::pos2(rect.left(), y + gap), rect.max),
                        egui::Rect::from_min_max(
                            egui::pos2(rect.left(), y - 3.0),
                            egui::pos2(rect.right(), y + 3.0),
                        ),
                    )
                };
                let mut pa = node_path.clone();
                pa.push(false);
                let mut pb = node_path.clone();
                pb.push(true);
                self.layout_node(ui, pa, ra);
                self.layout_node(ui, pb, rb);
                let id = egui::Id::new(("divider", self.tabs[ti].id, node_path.clone()));
                let resp = ui.interact(divider, id, egui::Sense::drag());
                let line_color = if resp.hovered() || resp.dragged() {
                    self.theme.accent
                } else {
                    self.theme.border()
                };
                if horizontal {
                    ui.painter().vline(
                        divider.center().x,
                        rect.y_range(),
                        egui::Stroke::new(1.0, line_color),
                    );
                    if resp.hovered() || resp.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    }
                } else {
                    ui.painter().hline(
                        rect.x_range(),
                        divider.center().y,
                        egui::Stroke::new(1.0, line_color),
                    );
                    if resp.hovered() || resp.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                    }
                }
                if resp.dragged() {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        let r = if horizontal {
                            (pos.x - rect.left()) / rect.width()
                        } else {
                            (pos.y - rect.top()) / rect.height()
                        };
                        let mut n = &mut self.tabs[ti].root;
                        for &side in &node_path {
                            if let Node::Split { a, b, .. } = n {
                                n = if side { b } else { a };
                            }
                        }
                        if let Node::Split { ratio, .. } = n {
                            *ratio = r.clamp(0.1, 0.9);
                        }
                        self.dirty = true;
                    }
                }
            }
        }
    }

    fn pump_all(&mut self, ctx: &egui::Context) {
        let mut finished: Vec<(String, i32)> = Vec::new();
        let mut finished_panes: Vec<PaneId> = Vec::new();
        let mut exited_panes: Vec<PaneId> = Vec::new();
        let mut completions: Vec<(PaneId, crate::notify::CommandCompletion)> = Vec::new();
        let mut changed = false;
        // Presupuesto total por cuadro entre todos los paneles.
        let deadline = std::time::Instant::now() + PUMP_FRAME_BUDGET;
        let mut backlog = false;
        // OSC 52: lo que un programa pidió copiar al portapapeles este cuadro.
        let allow_osc52 = self.settings.allow_osc52;
        let mut osc52: Vec<String> = Vec::new();
        for p in self.panes.values_mut() {
            let before = p.blocks.len();
            let pid = p.id;
            let was_alive = p.alive();
            let started_ok = p.shell_started && p.spawn_error.is_none();
            if p.pump(deadline) {
                changed = true;
            }
            if let Some(text) = p.shell.as_mut().and_then(|s| s.stream.take_clipboard()) {
                if allow_osc52 {
                    osc52.push(text);
                }
            }
            backlog |= p.shell.as_ref().is_some_and(|s| s.backlog);
            completions.extend(p.completions.drain(..).map(|c| (pid, c)));
            if should_close_on_shell_exit(
                was_alive,
                p.alive(),
                started_ok,
                self.settings.close_on_exit,
            ) {
                exited_panes.push(pid);
            }
            // `clear` (ejecutado desde la cola dentro de `pump`) puede haber
            // vaciado los bloques: `before` ya no sería un índice válido.
            for b in &p.blocks[before.min(p.blocks.len())..] {
                if let Some(code) = b.exit_code {
                    finished.push((b.command.clone(), code));
                    finished_panes.push(pid);
                }
            }
        }
        if backlog {
            // Quedó salida por procesar: seguir en el siguiente cuadro.
            ctx.request_repaint();
        }
        for text in osc52 {
            ctx.copy_text(text);
        }
        for (c, code) in finished {
            self.update_history_exit(&c, code);
        }
        self.announce_completions(completions, ctx);
        self.announce_needs_you(ctx);
        // Un bloque nuevo puede haber cambiado el estado git del panel.
        for pid in finished_panes {
            if let Some(p) = self.panes.get_mut(&pid) {
                p.invalidate_git();
            }
        }
        // Cerrar después del bucle: no se puede mutar `panes` mientras se itera.
        // Si el panel era el único de su pestaña, se cierra la pestaña; si era
        // la última, se cierra la ventana (guardando la sesión sin esa pestaña).
        for pid in exited_panes {
            self.close_pane_after_exit(pid, ctx);
        }
        if changed {
            self.dirty = true;
        }
    }

    fn announce_completions(
        &mut self,
        completions: Vec<(PaneId, crate::notify::CommandCompletion)>,
        ctx: &egui::Context,
    ) {
        let mut announced = false;
        for (pid, completion) in completions {
            if !crate::notify::should_notify(
                self.settings.notify_on_finish,
                self.settings.notify_min_secs,
                &self.settings.notify_ignore,
                &completion,
            ) {
                continue;
            }
            let mut place = None;
            if let Some(i) = self.tab_of_pane(pid) {
                let tab_id = self.tabs[i].id;
                let mark = crate::notify::merge_mark(self.finish_marks.get(&tab_id).copied(), completion.exit_code);
                self.finish_marks.insert(tab_id, mark);
                place = self.tabs[i].custom_title.clone().filter(|t| !t.trim().is_empty());
            }
            let place = place.or_else(|| {
                let pane = self.panes.get(&pid)?;
                pane.cwd.file_name().map(|n| n.to_string_lossy().into_owned())
            });
            crate::notify::send_system_notification(&crate::notify::notification_content(
                &completion,
                place.as_deref(),
            ));
            announced = true;
        }
        if announced {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        }
    }

    fn clear_seen_finish_marks(&mut self, ctx: &egui::Context) {
        if self.finish_marks.is_empty() {
            return;
        }
        let tabs = &self.tabs;
        self.finish_marks.retain(|id, _| tabs.iter().any(|t| t.id == *id));
        let window_focused = ctx.input(|i| i.viewport().focused) == Some(true);
        if let Some(active_id) = self.tabs.get(self.active).map(|t| t.id)
            && window_focused
            && !self.settings_selected
        {
            self.finish_marks.remove(&active_id);
        }
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some((path, frames)) = self.screenshot.as_mut() else {
            return;
        };
        *frames += 1;
        ctx.request_repaint();
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        let busy = self
            .panes
            .values()
            .any(|p| (p.is_running() || !p.queued.is_empty()) && p.alive());
        let secs = self.started.elapsed().as_secs_f32();
        if *frames >= 120 && secs > 1.5 && (!busy || secs > 10.0) && self.debug_pointer.is_empty() && !self.screenshot_requested {
            self.screenshot_requested = true;
            let path = path.clone();
            let c2 = ctx.clone();
            ctx.request_screenshot(move |img: Arc<egui::ColorImage>| {
                let [w, h] = img.size;
                let mut buf = image::RgbaImage::new(w as u32, h as u32);
                for (i, px) in img.pixels.iter().enumerate() {
                    let [r, g, b, a] = px.to_srgba_unmultiplied();
                    buf.put_pixel((i % w) as u32, (i / w) as u32, image::Rgba([r, g, b, a]));
                }
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if let Err(e) = buf.save(&path) {
                    eprintln!("could not save screenshot: {e}");
                }
                c2.send_viewport_cmd(egui::ViewportCommand::Close);
            });
        }
        // En máquinas sin GPU (el runner de Windows dibuja por software a ~5 cuadros/s)
        // los 120 cuadros pueden tardar más de 25 s: el margen es amplio.
        if self.started.elapsed().as_secs() > 90 {
            // Red de seguridad: nunca quedarse colgado si la imagen no llega. Sale con
            // error y dice por qué, para que la prueba de humo no lo confunda con un cierre normal.
            eprintln!(
                "captura no generada tras {secs:.1} s: {frames} cuadros, pedida={}, ocupado={busy}",
                self.screenshot_requested,
                frames = *frames,
            );
            std::process::exit(2);
        }
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // Depuración: una tecla por cuadro, cuando ya se abrió el overlay/selector.
        if self.frames >= 70 && !self.debug_keys.is_empty() {
            // La captura no tiene foco de ventana y egui ignoraría el teclado.
            raw_input.focused = true;
        }
        if self.frames >= 80 {
            if let Some(tok) = self.debug_keys.pop_front() {
                if tok.chars().count() == 1 {
                    raw_input.events.push(egui::Event::Text(tok));
                } else if let Some(key) = Key::from_name(&tok) {
                    for pressed in [true, false] {
                        raw_input.events.push(egui::Event::Key {
                            key,
                            physical_key: Some(key),
                            pressed,
                            repeat: false,
                            modifiers: Modifiers::NONE,
                        });
                    }
                }
            }
        }
        if self.debug_pointer_on {
            raw_input.focused = true; // sin foco real, egui descartaría el puntero
        }
        // Espera a que los shells estén listos (los menús cambian con ello).
        if self.frames >= 90 && self.started.elapsed().as_secs_f32() > 5.0 {
            if let Some(step) = self.debug_pointer.pop_front() {
                let parts: Vec<&str> = step.split(',').map(str::trim).collect();
                if let (Some(x), Some(y)) = (parts.first().and_then(|v| v.parse::<f32>().ok()), parts.get(1).and_then(|v| v.parse::<f32>().ok())) {
                    let pos = egui::pos2(x, y);
                    raw_input.events.push(egui::Event::PointerMoved(pos));
                    let button = match parts.get(2).copied() {
                        Some("click") => Some(egui::PointerButton::Primary),
                        Some("right") => Some(egui::PointerButton::Secondary),
                        _ => None,
                    };
                    for pressed in button.into_iter().flat_map(|b| [(b, true), (b, false)]) {
                        raw_input.events.push(egui::Event::PointerButton { pos, button: pressed.0, pressed: pressed.1, modifiers: Modifiers::NONE });
                    }
                }
            }
        }
        if self.debug_hover_tooltip && self.frames == 70 {
            if let Some(r) = self.chip_anchors.get(&PickerKind::Dir) {
                raw_input.events.push(egui::Event::PointerMoved(r.center()));
            }
        }
        // Al final, para que también cubra la entrada inyectada: el protector la consume.
        self.protector.filter(&mut raw_input.events, Instant::now());
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let quake = self.quake.as_ref().map_or(0, |q| q.pending.swap(0, std::sync::atomic::Ordering::SeqCst));
        match quake {
            crate::quake::SHOWN => self.show_quake(ctx),
            crate::quake::BY_FOCUS => self.toggle_quake(ctx),
            _ => {}
        }
        #[cfg(target_os = "macos")]
        for ruta in crate::macos_services::tomar_rutas() {
            if let Err(e) = self.abrir_carpeta(ctx, &ruta) {
                eprintln!("{e}");
            }
        }
        self.pump_all(ctx);
        self.clear_seen_finish_marks(ctx);
        self.handle_control(ctx);
        self.handle_dropped_files(ctx);
        for p in self.panes.values_mut() {
            if p.poll_git(ctx) {
                self.dirty = true;
            }
        }
        if self.dirty && self.last_save.elapsed() > Duration::from_secs(2) {
            self.save_all(ctx);
        }
        if self.history_dirty && self.last_save.elapsed() > Duration::from_secs(5) {
            self.save_all(ctx);
        }
        // Keep timers (running blocks, cursor) ticking.
        if self.panes.values().any(|p| p.is_running()) {
            ctx.request_repaint_after(Duration::from_millis(250));
            // Un comando en curso debe persistirse para poder reanudarlo al
            // volver a abrir (SavedPane.running); mantenemos la sesión "sucia".
            self.dirty = true;
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.frames += 1;
        // Semáforos nativos centrados en la barra (barato e idempotente).
        #[cfg(target_os = "macos")]
        crate::macos_titlebar::centrar_semaforo(crate::titlebar::HEIGHT as f64);
        // Con un pedido de control remoto en espera, el teclado es del cuadro
        // de confirmación: se toma antes que los atajos y los paneles.
        crate::approval_ui::capture_keys(self, &ctx);
        self.protector_tick(&ctx);
        // La barra superior todavía asigna el overlay antiguo: lo redirigimos
        // a la pestaña de configuración sin tocar titlebar.rs.
        let pending = match &self.overlay {
            Overlay::Settings { page } => Some(*page),
            _ => None,
        };
        if let Some(page) = pending {
            self.open_settings(page);
        }
        // Esc cierra primero el popup de la campanita.
        if self.bell_open && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.bell_open = false;
        }
        // Esc vuelve a la última pestaña, pero deja la vista abierta.
        if self.settings_selected
            && self.overlay == Overlay::None
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.settings_selected = false;
            self.focus_input = true;
        }
        // Modo de depuración: abre un selector tras ~60 cuadros para capturas.
        if let Some(kind) = self.debug_picker {
            if self.frames >= 60 && self.overlay == Overlay::None {
                self.open_picker(kind);
                self.debug_picker = None;
            }
        }
        // Modo de depuración: abre un overlay tras ~70 cuadros para capturas.
        if let Some(ov) = self.debug_overlay.clone() {
            if self.frames >= 70 && self.overlay == Overlay::None {
                self.overlay = match ov {
                    // El selector de temas parte del tema en uso, para que Esc
                    // pueda volver a él.
                    Overlay::Themes { .. } => {
                        let selected = theme::themes()
                            .iter()
                            .position(|t| t.name == self.theme.name)
                            .unwrap_or(0);
                        Overlay::Themes {
                            selected,
                            query: String::new(),
                            original: self.theme.name.to_string(),
                        }
                    }
                    // Renombrar abre sobre la pestaña activa (no la 0).
                    Overlay::RenameTab { .. } => {
                        let text = self.tab_title(&self.tabs[self.active]);
                        Overlay::RenameTab { index: self.active, text }
                    }
                    // Igual con el workspace activo; sin workspaces, el índice 0
                    // y el nombre por defecto «Espacio 1».
                    Overlay::RenameWorkspace { .. } => {
                        let tab_id = self.tabs[self.active].id;
                        let index = self.workspaces.iter().position(|w| w.tabs.contains(&tab_id)).unwrap_or(0);
                        let text = self.workspaces.get(index).map_or("Espacio 1".to_string(), |w| w.name.clone());
                        Overlay::RenameWorkspace { index, text }
                    }
                    Overlay::StartCommand { .. } => {
                        let text = self.start_command_prefill(self.active);
                        Overlay::StartCommand { index: self.active, text }
                    }
                    otro => otro,
                };
                if let Some(t) = self.debug_overlay_text.take() {
                    if let Overlay::RenameTab { text, .. }
                    | Overlay::RenameWorkspace { text, .. }
                    | Overlay::StartCommand { text, .. } = &mut self.overlay
                    {
                        *text = t;
                    }
                }
                self.debug_overlay = None;
                self.focus_input = false;
            }
        }
        if self.debug_bell && self.frames >= 60 {
            self.debug_bell = false;
            self.bell_open = true;
        }
        self.sync_workspace_active();
        self.handle_screenshot(&ctx);
        if (self.applied_font - self.settings.font_size).abs() > f32::EPSILON {
            self.apply_style(&ctx);
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            self.save_all(&ctx);
            self.shutdown_control();
        }
        if self.overlay == Overlay::None
            || matches!(
                self.overlay,
                Overlay::History { .. } | Overlay::Completions { .. }
            )
        {
            self.shortcuts(&ctx);
        } else if ctx
            .input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::P)))
        {
            self.overlay = Overlay::None;
        }

        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, self.theme.background);
        egui::Panel::top("title_bar")
            // Debe coincidir con `titlebar::HEIGHT`: si el panel reserva más
            // alto del que dibuja la barra, queda una franja del fondo debajo.
            .exact_size(crate::titlebar::HEIGHT)
            .frame(egui::Frame::NONE)
            .show_separator_line(false)
            .show(ui, |ui| crate::titlebar::title_bar(self, ui));
        if self.sidebar_visible {
            crate::sidebar::sidebar(self, ui);
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(self.theme.background))
            .show(ui, |ui| {
                let full = ui.max_rect();
                self.main_rect = full;
                // La fila de pestañas vive DENTRO del área principal: empieza a la
                // derecha de la barra lateral y reduce la altura de los paneles.
                let strip_h = if self.workspace_of_active().is_some() && !self.settings_selected {
                    crate::tabstrip::HEIGHT
                } else {
                    0.0
                };
                if strip_h > 0.0 {
                    let strip_rect =
                        egui::Rect::from_min_size(full.min, egui::vec2(full.width(), strip_h));
                    crate::tabstrip::tabstrip(self, ui, strip_rect);
                }
                let rect = egui::Rect::from_min_max(
                    egui::pos2(full.left(), full.top() + strip_h),
                    full.max,
                );
                self.pane_rects.clear();
                let panes = &self.panes;
                self.wheel_accum.retain(|id, _| panes.contains_key(id));
                self.mouse_last_cell.retain(|id, _| panes.contains_key(id));
                self.chip_anchors.clear();
                if self.settings_selected {
                    crate::settings_page::show(self, ui, rect);
                } else if !self.tabs.is_empty() {
                    self.layout_node(ui, Vec::new(), rect);
                }
            });
        crate::overlays::show(self, &ctx);
        let enabled = self.settings.check_updates;
        self.updates.tick(&ctx, enabled);
        let limits_on = self.settings.claude_limits;
        self.limits.tick(&ctx, limits_on);
        crate::updates::toast(self, &ctx);
        crate::updates::bell_popup(self, &ctx);
        if self.updates.auto_restart && self.updates.restart_pending.is_some() {
            self.updates.auto_restart = false;
            self.restart_now(&ctx);
        }
        crate::approval_ui::show(self, &ctx);
        drop_hint(&self.theme, &ctx);
        self.protector_paint(&ctx);
    }

    fn on_exit(&mut self) {
        self.shutdown_control();
        // The session is saved on close_requested (with the window's size);
        // this catches quitting through the OS.
        if self.dirty || self.history_dirty {
            if !self.readonly {
                let tabs: Vec<SavedTab> = self
                    .tabs
                    .iter()
                    .filter_map(|t| save_tab(t, &self.panes))
                    .collect();
                let ids: Vec<u64> = self.tabs.iter().map(|t| t.id).collect();
                let s = SavedSession {
                    version: 1,
                    tabs,
                    active: self.active,
                    window: self.window.clone(),
                    saved_at: chrono::Local::now().timestamp_millis(),
                    workspaces: crate::workspaces::to_saved(&ids, &self.workspaces),
                };
                save_json(&session_path(), &s);
                save_json(&history_path(), &self.history);
                if self.settings.restore_session {
                    crate::closed_tabs::save(&self.closed_tabs);
                }
            }
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.theme.background.to_normalized_gamma_f32()
    }
}

pub fn short_path(p: &str) -> String {
    let home = dirs::home_dir()
        .map(|h| h.to_string_lossy().to_string())
        .unwrap_or_default();
    if !home.is_empty() && (p == home || p.starts_with(&(home.clone() + "/"))) {
        format!("~{}", &p[home.len()..])
    } else {
        p.to_string()
    }
}

/// Rutas soltadas, escapadas para el shell y separadas por espacios, con un
/// espacio al final (como Terminal o iTerm) para seguir escribiendo.
pub fn dropped_paths_text(paths: &[PathBuf]) -> String {
    let mut out = String::new();
    for p in paths {
        out.push_str(&quote_path(&p.to_string_lossy()));
        out.push(' ');
    }
    out
}

/// Escapa una ruta para el shell. En Unix, con barras invertidas (legible:
/// `Gustavo\ Pezzini`); si tiene caracteres de control, entre comillas
/// simples. En Windows, entre comillas dobles si hace falta.
fn quote_path(path: &str) -> String {
    if cfg!(windows) {
        return if path.chars().any(|c| c.is_whitespace() || "&()[]{}^=;!'+,`~%$@#".contains(c)) {
            format!("\"{path}\"")
        } else {
            path.to_string()
        };
    }
    if path.chars().any(char::is_control) {
        return format!("'{}'", path.replace('\'', "'\\''"));
    }
    let mut out = String::with_capacity(path.len());
    for (i, c) in path.chars().enumerate() {
        let safe = c.is_alphanumeric() || "/._-+,:@%=".contains(c) || (c == '~' && i > 0);
        if !safe {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Aviso mientras se arrastran archivos sobre la ventana.
fn drop_hint(th: &Theme, ctx: &egui::Context) {
    if ctx.input(|i| i.raw.hovered_files.is_empty()) {
        return;
    }
    let rect = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("drop_hint")));
    painter.rect_filled(rect, 0.0, th.surface().gamma_multiply(0.75));
    painter.rect_stroke(
        rect.shrink(6.0),
        8.0,
        egui::Stroke::new(2.0, th.accent),
        egui::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "Suelta para pegar la ruta",
        egui::FontId::proportional(18.0),
        th.foreground,
    );
}

/// Índice de la pestaña activa tras cerrar la de índice `cerrada`; `quedan` (> 0)
/// es la cantidad de pestañas que quedan. Cerrar una anterior baja el índice, una
/// posterior no lo cambia, y cerrar la activa deja el mismo índice (la siguiente
/// ocupa su lugar) salvo que fuera la última.
fn activa_tras_cerrar(activa: usize, cerrada: usize, quedan: usize) -> usize {
    let tope = quedan.saturating_sub(1);
    if activa > cerrada { (activa - 1).min(tope) } else { activa.min(tope) }
}

/// Panel con foco tras cerrar `cerrado`: el que ocupa su posición o el último.
/// `None` si no quedan paneles o `cerrado` no estaba en `antes`.
fn foco_tras_cerrar_panel(antes: &[PaneId], cerrado: PaneId, despues: &[PaneId]) -> Option<PaneId> {
    let pos = antes.iter().position(|&p| p == cerrado)?;
    despues.get(pos).or(despues.last()).copied()
}

#[cfg(test)]
mod tests_cierre {
    use super::{activa_tras_cerrar, foco_tras_cerrar_panel};

    #[test]
    fn activa_segun_la_cerrada() {
        // 4 pestañas, activa = 2, queda 3
        assert_eq!(activa_tras_cerrar(2, 0, 3), 1); // anterior: baja
        assert_eq!(activa_tras_cerrar(2, 3, 3), 2); // posterior: igual
        assert_eq!(activa_tras_cerrar(2, 2, 3), 2); // la activa: la siguiente ocupa su lugar
        assert_eq!(activa_tras_cerrar(3, 3, 3), 2); // la activa era la última
        assert_eq!(activa_tras_cerrar(0, 0, 1), 0);
    }

    #[test]
    fn cerrar_otra_pestana_conserva_la_activa_por_id() {
        for activa in 0..5 {
            for cerrada in (0..5).filter(|&c| c != activa) {
                let mut ids: Vec<u64> = (10..15).collect();
                let id_activa = ids[activa];
                ids.remove(cerrada);
                let nueva = activa_tras_cerrar(activa, cerrada, ids.len());
                assert_eq!(ids[nueva], id_activa, "activa={activa} cerrada={cerrada}");
            }
        }
    }

    #[test]
    fn foco_al_cerrar_panel() {
        assert_eq!(foco_tras_cerrar_panel(&[1, 2, 3], 2, &[1, 3]), Some(3)); // ocupa su lugar
        assert_eq!(foco_tras_cerrar_panel(&[1, 2, 3], 3, &[1, 2]), Some(2)); // era el último
        assert_eq!(foco_tras_cerrar_panel(&[1, 2, 3], 1, &[2, 3]), Some(2));
        assert_eq!(foco_tras_cerrar_panel(&[1], 1, &[]), None); // sin paneles
        assert_eq!(foco_tras_cerrar_panel(&[1, 2], 9, &[1, 2]), None); // no estaba
    }
}

#[cfg(all(test, unix))]
mod tests_drop {
    use super::dropped_paths_text;
    use std::path::PathBuf;

    #[test]
    fn rutas_soltadas_escapadas() {
        let p = |s: &str| PathBuf::from(s);
        assert_eq!(dropped_paths_text(&[p("/tmp/a.txt")]), "/tmp/a.txt ");
        assert_eq!(
            dropped_paths_text(&[p("/Users/yo/Gustavo Pezzini/CV Gómez.pdf"), p("/tmp/b")]),
            "/Users/yo/Gustavo\\ Pezzini/CV\\ Gómez.pdf /tmp/b "
        );
        assert_eq!(dropped_paths_text(&[p("/tmp/it's (1)&$x")]), "/tmp/it\\'s\\ \\(1\\)\\&\\$x ");
        assert_eq!(dropped_paths_text(&[p("/tmp/~a~")]), "/tmp/~a~ ");
        assert_eq!(dropped_paths_text(&[p("/tmp/a\nb'c")]), "'/tmp/a\nb'\\''c' ");
    }
}

#[cfg(test)]
mod tests_politica {
    use super::{OrigenComando::*, Politica, politica};

    #[test]
    fn tabla_de_politica_por_origen() {
        let p = |historial, comando_de_inicio| Politica { historial, comando_de_inicio };
        assert_eq!(politica(Usuario), p(true, false));
        assert_eq!(politica(Ctl), p(true, true));
        assert_eq!(politica(Levantar), p(true, true));
        assert_eq!(politica(Selector), p(true, false));
        assert_eq!(politica(Sistema), p(false, false));
    }
}
