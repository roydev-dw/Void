#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![allow(deprecated, dead_code)]
//! Void: a block-based terminal with tabs and split panes that
//! keeps its tabs and command history when it's closed.

mod app;
mod boxdraw;
mod approval_ui;
mod code_regions;
mod completado;
mod config_io;
mod closed_tabs;
mod cmdcheck;
mod context;
mod control;
mod explorer_menu;
mod fonts;
mod git;
mod icons;
mod limits;
mod links;
mod listnav;
#[cfg(target_os = "macos")]
mod macos_services;
#[cfg(target_os = "macos")]
mod macos_titlebar;
mod model;
mod mouse;
mod notify;
mod overlays;
mod pane_ui;
mod protector;
mod pty_input;
mod services;
mod shell;
mod settings_page;
mod sidebar;
mod stream;
mod structured;
mod tabstrip;
mod term;
mod theme;
mod titlebar;
mod updates;
mod widgets;
mod quake;
mod workspaces;

use std::path::PathBuf;

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn AttachConsole(pid: u32) -> i32;
}

// Deja que la app ya abierta pase al frente cuando le llega el pedido.
#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn AllowSetForegroundWindow(pid: u32) -> i32;
}

/// `--open-dir <ruta>`: si hay una instancia abierta le pasa la carpeta y
/// devuelve el código de salida; con `None` hay que arrancar la app normal.
fn reenviar_open_dir(dir: &std::path::Path) -> Option<i32> {
    let info_path = control::server::latest_file();
    #[cfg(windows)]
    if let Some(pid) = control::client::app_pid(&info_path) {
        unsafe {
            AllowSetForegroundWindow(pid);
        }
    }
    let req = control::proto::Request::OpenDir { cwd: dir.to_string_lossy().into_owned() };
    match control::client::send(&info_path, &req) {
        Ok(resp) => Some(control::client::exit_code_for(&resp)),
        Err((1, msg)) if msg == control::client::CLOSED => None,
        Err((code, _)) => Some(code),
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    // Modo cliente (`void-rift ctl …`): habla con la app abierta y sale; no crea ventana.
    if args.get(1).map(String::as_str) == Some("ctl") {
        #[cfg(windows)]
        unsafe {
            AttachConsole(u32::MAX);
        }
        std::process::exit(control::client::run_cli(&args[2..]));
    }
    // Depuración: exporta/importa los ajustes sin diálogos ni ventana.
    if args.iter().any(|a| a == "--export-config" || a == "--import-config") {
        #[cfg(windows)]
        unsafe {
            AttachConsole(u32::MAX);
        }
        if let Some(code) = config_io::cli(&args) {
            std::process::exit(code);
        }
    }
    if args.iter().any(|a| a == "--test-notification") {
        let sample = notify::CommandCompletion {
            command: "cargo build --release".to_string(),
            exit_code: 0,
            elapsed_secs: 12.0,
            used_alt_screen: false,
        };
        notify::send_system_notification(&notify::notification_content(&sample, Some("terminal-studio")));
        std::thread::sleep(std::time::Duration::from_secs(3));
        return Ok(());
    }

    // Menú del Explorador: abre una pestaña en la carpeta indicada.
    let open_dir = args.iter().position(|a| a == "--open-dir").and_then(|i| args.get(i + 1)).map(|raw| {
        #[cfg(windows)]
        let raw = &explorer_menu::ruta_de_argumento(raw);
        let cwd = std::env::current_dir().unwrap_or_default();
        control::proto::resolve_cwd(raw, &cwd, &dirs::home_dir().unwrap_or_default())
    });
    if let Some(dir) = &open_dir {
        if let Some(code) = reenviar_open_dir(dir) {
            std::process::exit(code);
        }
    }

    let screenshot = args
        .iter()
        .position(|a| a == "--screenshot")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);

    // Modo de depuración: abre una división a la derecha al arrancar.
    let debug_split = args.iter().any(|a| a == "--split");
    // Modo de depuración: 3 pestañas con las 2 últimas en un workspace activo.
    let demo_workspace = args.iter().any(|a| a == "--demo-workspace");
    // Modo de depuración: pedidos de control remoto falsos en el cuadro de
    // confirmación (`--demo-approval [1|2|3|long|close|multi|open]`).
    // También en release: las capturas se toman con el binario de release.
    let demo_approval = args.iter().position(|a| a == "--demo-approval").map(|i| {
        args.get(i + 1).filter(|v| !v.starts_with("--")).cloned().unwrap_or_else(|| "3".to_string())
    });

    // Modo de depuración: workspace con una sola pestaña.
    let demo_workspace_single = args.iter().any(|a| a == "--demo-workspace-single");
    // Modo de depuración: renombra la pestaña activa con este nombre.
    let demo_rename = args.iter().position(|a| a == "--demo-rename").and_then(|i| args.get(i + 1)).cloned();
    // Modo de depuración: abre el menú del + de la barra lateral.
    let hover_tooltip = args.iter().any(|a| a == "--hover-tooltip");
    // Modo de depuración: simula el puntero sobre la primera tarjeta de la barra lateral.
    let hover_first_card = args.iter().any(|a| a == "--hover-first-card");
    // Modo de depuración: avisos falsos en la primera tarjeta de pestaña.
    let fake_card_warnings = args
        .iter()
        .position(|a| a == "--fake-card-warnings")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    // Modo de depuración: fuerza la barra lateral a la derecha (para capturas).
    let sidebar_right = args.iter().any(|a| a == "--sidebar-right");
    let open_new_menu = args.iter().any(|a| a == "--open-new-menu" || a == "--open-plus-menu" || a == "--open-closed-submenu");
    let open_closed_submenu = args.iter().any(|a| a == "--open-closed-submenu");

    let debug_picker = args
        .iter()
        .position(|a| a == "--open-picker")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| match v.as_str() {
            "node" => Some(app::PickerKind::Node),
            "dir" => Some(app::PickerKind::Dir),
            "branch" => Some(app::PickerKind::Branch),
            _ => None,
        });

    // Modo de depuración: abre un overlay (paleta, temas, historial o
    // renombrar) tras un puñado de cuadros, para capturas.
    let debug_overlay = args
        .iter()
        .position(|a| a == "--open-overlay")
        .and_then(|i| args.get(i + 1))
        .filter(|v| !v.starts_with("--"))
        .and_then(|v| app::App::open_debug_overlay(v));

    // Depuración: `--overlay-text` rellena el texto del overlay de renombrar;
    // `--keys "Left Home x"` inyecta teclas, una por cuadro.
    let overlay_text = args.iter().position(|a| a == "--overlay-text").and_then(|i| args.get(i + 1)).cloned();
    // Modo de depuración: puntero simulado, un paso por cuadro desde el 90:
    // `--pointer "100,112,right ;; 140,150,click ;; wait ;; 205,106"` (mover,
    // `click`, `right` o `wait`). Sirve para menús contextuales y botones.
    let debug_pointer: std::collections::VecDeque<String> = args
        .iter()
        .position(|a| a == "--pointer")
        .and_then(|i| args.get(i + 1))
        .map(|v| v.split(" ;; ").map(|t| t.trim().to_string()).collect())
        .unwrap_or_default();
    let debug_keys: std::collections::VecDeque<String> = args
        .iter()
        .position(|a| a == "--keys")
        .and_then(|i| args.get(i + 1))
        .map(|v| v.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default();

    // Modo de depuración: abre directamente una sección de Configuración.
    let open_settings = args
        .iter()
        .position(|a| a == "--open-settings")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| match v.as_str() {
            "cuenta" => Some(app::SettingsPage::Account),
            "apariencia" => Some(app::SettingsPage::Appearance),
            "funciones" => Some(app::SettingsPage::Features),
            "atajos" => Some(app::SettingsPage::Keyboard),
            "privacidad" => Some(app::SettingsPage::Privacy),
            "acerca" => Some(app::SettingsPage::About),
            _ => None,
        });

    // Modo de depuración: scroll inicial en la página de Configuración (px).
    let settings_scroll = args
        .iter()
        .position(|a| a == "--settings-scroll")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse::<f32>().ok())
        .or_else(|| std::env::var("TS_SETTINGS_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()));

    // Modo de depuración: filtro de temas inicial (oscuros | claros).
    let theme_filter = args
        .iter()
        .position(|a| a == "--theme-filter")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| match v.as_str() {
            "oscuros" => Some(settings_page::ThemeFilter::Oscuros),
            "claros" => Some(settings_page::ThemeFilter::Claros),
            _ => None,
        });

    // Modo de depuración: simula que hay una versión nueva (sin red).
    let fake_update = args
        .iter()
        .position(|a| a == "--fake-update")
        .and_then(|i| args.get(i + 1))
        .filter(|v| updates::parse_version(v).is_some())
        .cloned();

    let fake_limits = args.iter().any(|a| a == "--fake-limits");

    let fake_restart = args
        .iter()
        .position(|a| a == "--fake-restart")
        .and_then(|i| args.get(i + 1))
        .filter(|v| updates::parse_version(v).is_some())
        .cloned();
    let auto_restart_test = args.iter().any(|a| a == "--auto-restart-test");

    let open_bell = args.iter().any(|a| a == "--open-bell");
    // Depuración: muestra el protector de pantalla de inmediato.
    let show_screensaver = args.iter().any(|a| a == "--screensaver");

    let mut run_cmds = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--run" {
            if let Some(c) = args.get(i + 1) {
                run_cmds.push(c.clone());
            }
            i += 1;
        }
        i += 1;
    }
    // Depuración: `--run-tab "cmd1 ;; cmd2"` abre una pestaña extra y encola esos
    // comandos en ella (repetible). La primera pestaña vuelve a ser la activa.
    let run_tabs: Vec<Vec<String>> = args
        .windows(2)
        .filter(|w| w[0] == "--run-tab")
        .map(|w| w[1].split(" ;; ").map(|c| c.trim().to_string()).collect())
        .collect();
    let session: model::SavedSession = model::load_json(&model::session_path());
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Void")
        .with_icon(
            eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png"))
                .expect("invalid window icon"),
        )
        .with_min_inner_size([480.0, 320.0])
        .with_inner_size([1100.0, 720.0]);
    if let Some(w) = session.window.as_ref().filter(|w| w.w > 200.0 && w.h > 150.0) {
        viewport = viewport.with_inner_size([w.w, w.h]).with_position([w.x, w.y]);
    }
    // Depuración: `--window-size AxB` fija el tamaño inicial (px lógicos).
    if let Some((w, h)) = args
        .iter()
        .position(|a| a == "--window-size")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.split_once('x'))
        .and_then(|(w, h)| Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?)))
    {
        viewport = viewport.with_inner_size([w, h]);
    }
    #[cfg(target_os = "macos")]
    {
        viewport = viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false);
    }
    // En Windows/Linux conservamos la barra de título nativa del sistema.
    #[cfg(not(target_os = "macos"))]
    {
        viewport = viewport.with_decorations(true);
    }
    if screenshot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }

    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    #[cfg(target_os = "macos")]
    if screenshot.is_some() {
        options.event_loop_builder = Some(Box::new(|builder| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            builder.with_activate_ignoring_other_apps(false);
        }));
    }

    eframe::run_native(
        "Void",
        options,
        Box::new(move |cc| {
            // Lo antes posible: con la app cerrada, macOS la lanza y luego entrega el Servicio.
            #[cfg(target_os = "macos")]
            macos_services::registrar(&cc.egui_ctx);
            fonts::install(&cc.egui_ctx);
            let mut app = app::App::new(cc, screenshot, run_cmds, debug_picker, settings_scroll);
            if let Some(dir) = &open_dir {
                if let Err(e) = app.abrir_carpeta(&cc.egui_ctx, dir) {
                    eprintln!("{e}");
                }
            }
            app.debug_overlay = debug_overlay;
            app.debug_overlay_text = overlay_text;
            app.debug_keys = debug_keys;
            app.debug_pointer_on = !debug_pointer.is_empty();
            app.debug_pointer = debug_pointer;
            if debug_split {
                app.do_action(app::Action::SplitRight, &cc.egui_ctx);
            }
            if !run_tabs.is_empty() {
                let first = app.active;
                for cmds in &run_tabs {
                    app.new_tab(&cc.egui_ctx, None);
                    if let Some(id) = app.focused_pane_id() {
                        for c in cmds {
                            app.ejecutar(id, app::OrigenComando::Sistema, c);
                        }
                    }
                }
                app.active = first;
            }
            if demo_workspace {
                app.demo_workspace(&cc.egui_ctx);
            }
            if let Some(name) = &demo_rename {
                let a = app.active;
                app.tabs[a].custom_title = Some(name.clone());
            }
            if demo_workspace_single {
                app.demo_workspace_single(&cc.egui_ctx);
            }
            app.debug_new_menu = open_new_menu;
            app.debug_closed_submenu = open_closed_submenu;
            app.debug_bell = open_bell;
            app.debug_hover_tooltip = hover_tooltip;
            app.debug_hover_first_card = hover_first_card;
            app.debug_fake_card_warnings = fake_card_warnings;
            if sidebar_right {
                app.settings.sidebar_side = model::SidebarSide::Right;
            }
            app.debug_theme_filter = theme_filter;
            if let Some(v) = fake_update {
                app.updates.set_fake(v);
            }
            if fake_limits {
                app.limits.set_fake();
            }
            if let Some(v) = fake_restart {
                app.updates.set_fake_restart(v);
            }
            if auto_restart_test {
                app.updates.watching = true;
                app.updates.auto_restart = true;
            }
            if let Some(spec) = &demo_approval {
                app.demo_approval(spec);
            }
            if show_screensaver {
                app.protector.locked = app.screenshot_on();
                app.protector.activate(std::time::Instant::now());
            }
            if let Some(page) = open_settings {
                app.open_settings(page);
            }
            Ok(Box::new(app))
        }),
    )
}
