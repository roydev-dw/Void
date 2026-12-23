//! Tabs, split panes, blocks, history and settings, plus how they are saved
//! so that tabs and history come back after the app is closed.

use std::collections::VecDeque;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, TimeZone};
use egui::Color32;
use serde::{Deserialize, Serialize};

use crate::git::GitStatus;
use crate::shell::{Shell, data_dir};
use crate::term::{OutputBuffer, Run};

/// Blocks kept per pane for restoring: the oldest is dropped past 100.
pub const MAX_RESTORED_BLOCKS: usize = 100;
/// Output lines kept per saved block: the last 5 000 rows.
pub const MAX_SAVED_LINES: usize = 5_000;
/// Commands kept in history: the oldest is dropped past 10 000.
pub const MAX_HISTORY: usize = 10_000;

// ---------------------------------------------------------------- blocks

pub struct GalleyCache {
    /// (versión del buffer, ancho, tamaño de fuente, tema, adaptar colores, contraste mínimo, interlineado).
    pub key: (u64, u32, u32, u64, bool, u32, u32),
    pub galley: Arc<egui::Galley>,
    /// Rangos de caracteres (índices en el texto del galley) con sus URIs (OSC 8).
    pub osc8_links: Vec<(Range<usize>, String)>,
    /// Caracteres de recuadro/bloque: (índice en el texto del galley, glifo, color original).
    pub box_chars: Vec<(usize, crate::boxdraw::BoxGlyph, Color32)>,
    /// Segmentos estructurados de las líneas visibles (misma versión del buffer).
    pub segments: Arc<Vec<crate::structured::Segment>>,
}

pub struct Block {
    pub command: String,
    pub output: OutputBuffer,
    pub exit_code: Option<i32>,
    pub cwd: String,
    pub git_branch: String,
    pub started: DateTime<Local>,
    pub finished: Option<DateTime<Local>>,
    pub restored: bool,
    pub cache: Option<GalleyCache>,
    /// `true` si durante este bloque el programa entró a pantalla alternativa
    /// (DECSET ?1049h/?1047h/?47h). Se usa para descartar bloques vacíos de
    /// programas fullscreen (claude, vim, htop, etc.) al terminar.
    pub used_alt: bool,
    /// `true` = texto original (por defecto); `false` = vista estructurada. No se persiste.
    pub raw_view: bool,
    /// Progreso del comando en curso (OSC 9;4). No se persiste.
    pub progress: Option<crate::term::Progress>,
    /// Última vez que el comando en curso sacó salida. No se persiste.
    pub last_output: Option<Instant>,
    /// `true` = bloque de `clear`/`cls`/`reset`: no se guarda al terminar.
    pub discard: bool,
}

impl Block {
    pub fn new(command: String, cwd: String, git_branch: String) -> Self {
        Self {
            command,
            output: OutputBuffer::new(),
            exit_code: None,
            cwd,
            git_branch,
            started: Local::now(),
            finished: None,
            restored: false,
            cache: None,
            used_alt: false,
            raw_view: true,
            progress: None,
            last_output: None,
            discard: false,
        }
    }

    pub fn failed(&self) -> bool {
        matches!(self.exit_code, Some(c) if c != 0)
    }

    fn to_saved(&self) -> SavedBlock {
        SavedBlock {
            command: self.command.clone(),
            output: self.output.to_runs(MAX_SAVED_LINES),
            exit_code: self.exit_code,
            cwd: self.cwd.clone(),
            git_branch: self.git_branch.clone(),
            started: self.started.timestamp_millis(),
            finished: self.finished.map(|t| t.timestamp_millis()),
            used_alt: self.used_alt,
        }
    }

    fn from_saved(s: &SavedBlock) -> Self {
        Self {
            command: s.command.clone(),
            output: OutputBuffer::from_runs(&s.output),
            exit_code: s.exit_code,
            cwd: s.cwd.clone(),
            git_branch: s.git_branch.clone(),
            started: ms_to_local(s.started),
            finished: s.finished.map(ms_to_local),
            restored: true,
            cache: None,
            used_alt: s.used_alt,
            raw_view: true,
            progress: None,
            last_output: None,
            discard: false,
        }
    }
}

/// `clear`, `cls` y `reset` vacían la conversación de bloques: el comando se
/// ejecuta igual en el shell, pero su bloque no se guarda. `clear -x` NO entra.
pub fn is_clear_command(command: &str) -> bool {
    matches!(command.trim(), "clear" | "cls" | "reset")
}

fn ms_to_local(ms: i64) -> DateTime<Local> {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .unwrap_or_else(Local::now)
}

// ---------------------------------------------------------------- panes

pub type PaneId = u64;

pub struct Pane {
    pub id: PaneId,
    pub shell: Option<Shell>,
    pub blocks: Vec<Block>,
    /// The command that is running now (its output lives in the shell stream).
    pub running: Option<Block>,
    pub cwd: PathBuf,
    pub git_branch: String,
    pub input: String,
    /// Commands typed before the shell was ready.
    pub queued: VecDeque<String>,
    pub ready: bool,
    /// El intérprete llegó a mostrar un prompt: distingue "salió" de
    /// "murió al arrancar" (en ese caso el panel se mantiene visible).
    pub shell_started: bool,
    pub selected_block: Option<usize>,
    pub restored_at: Option<DateTime<Local>>,
    pub scroll_to_bottom: bool,
    pub scroll_to_block: Option<usize>,
    pub program_title: String,
    pub spawn_error: Option<String>,
    pub content_h: f32,
    /// Versión activa de Node, informada por OSC 6974 (no se guarda).
    pub node_version: String,
    /// Resumen git del chip, calculado en un hilo de fondo (no se guarda).
    pub git_status: Option<GitStatus>,
    git_rx: Option<Receiver<Option<GitStatus>>>,
    git_pending: bool,
    git_needs_refresh: bool,
    last_git_check: Option<Instant>,
    /// Comando que se estaba ejecutando al cerrar la app (desde SavedPane.running).
    /// Si es `claude` y la opción está activada, se relanza con `--continue`.
    /// Para otros comandos, se muestra un aviso con botón "Volver a ejecutar".
    pub resume_notice: Option<String>,
    pub completions: Vec<crate::notify::CommandCompletion>,
    /// Última tecla/texto que el usuario mandó al programa en curso (no se guarda).
    pub last_key: Option<Instant>,
    /// URL local y puerto ocupado detectados en la salida (no se guarda).
    pub server: crate::services::ServerInfo,
}

fn line_string(line: &[crate::term::Cell]) -> String {
    line.iter().map(|c| c.ch).collect()
}

/// Ventana en que la salida se considera eco de lo que escribió el usuario.
const ECHO_WINDOW: Duration = Duration::from_millis(150);

/// La salida cuenta como actividad del programa salvo que sea eco de una tecla reciente.
fn counts_as_activity(now: Instant, last_key: Option<Instant>) -> bool {
    last_key.is_none_or(|k| now.saturating_duration_since(k) >= ECHO_WINDOW)
}

/// Lo que cambió al aplicar los marcadores de un frame.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct MarkersApplied {
    /// Algo que conviene guardar en la sesión.
    pub changed: bool,
    /// Cambió la carpeta de trabajo.
    pub cwd_changed: bool,
    /// Terminó al menos un comando.
    pub command_ended: bool,
}

/// Un programa de pantalla alternativa (vim, claude, htop…) que no dejó salida
/// normal no deja rastro: ni se guarda al terminar ni se persiste (estilo iTerm).
fn fullscreen_sin_rastro(used_alt: bool, normal_empty: bool) -> bool {
    used_alt && normal_empty
}

/// Tiempo sin salida tras el cual un comando sin progreso informado deja de
/// verse «trabajando» (un servidor quieto, o Claude esperando tu mensaje).
pub const ACTIVITY_WINDOW: Duration = Duration::from_secs(2);

impl Pane {
    /// El comando en curso pidió tu atención (progreso en pausa, OSC 9;4).
    pub fn needs_you(&self) -> bool {
        self.running.as_ref().is_some_and(|b| matches!(b.progress, Some(crate::term::Progress::Paused(_))))
    }

    /// El comando en curso sacó salida dentro de `ACTIVITY_WINDOW`.
    pub fn recently_active(&self, now: Instant) -> bool {
        self.running
            .as_ref()
            .and_then(|b| b.last_output)
            .is_some_and(|t| now.saturating_duration_since(t) < ACTIVITY_WINDOW)
    }
}

impl Pane {
    pub fn new(id: PaneId, cwd: PathBuf) -> Self {
        Self {
            id,
            shell: None,
            blocks: Vec::new(),
            running: None,
            cwd,
            git_branch: String::new(),
            input: String::new(),
            queued: VecDeque::new(),
            ready: false,
            shell_started: false,
            selected_block: None,
            restored_at: None,
            scroll_to_bottom: true,
            scroll_to_block: None,
            program_title: String::new(),
            spawn_error: None,
            content_h: 0.0,
            completions: Vec::new(),
            node_version: String::new(),
            git_status: None,
            git_rx: None,
            git_pending: false,
            git_needs_refresh: false,
            last_git_check: None,
            resume_notice: None,
            last_key: None,
            server: Default::default(),
        }
    }

    pub fn in_alt_screen(&self) -> bool {
        self.shell
            .as_ref()
            .map(|s| s.stream.in_alt)
            .unwrap_or(false)
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    pub fn alive(&self) -> bool {
        self.shell.as_ref().map(|s| s.alive).unwrap_or(false)
    }

    /// Marca el estado git como obsoleto (cambió de carpeta o terminó un
    /// comando). El hilo de la interfaz nunca ejecuta git directamente.
    pub fn invalidate_git(&mut self) {
        self.git_needs_refresh = true;
    }

    /// Lanza una consulta git en segundo plano, como máximo cada 5 s salvo
    /// que se fuerce por un cambio de carpeta o de comando.
    pub fn request_git_status(&mut self, ctx: &egui::Context, force: bool) {
        if self.git_pending {
            return;
        }
        if !force
            && self
                .last_git_check
                .map(|t| t.elapsed() < Duration::from_secs(5))
                .unwrap_or(false)
        {
            return;
        }
        self.last_git_check = Some(Instant::now());
        self.git_pending = true;
        let (tx, rx) = mpsc::channel();
        self.git_rx = Some(rx);
        let cwd = self.cwd.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let status = crate::git::status(&cwd);
            let _ = tx.send(status);
            ctx.request_repaint();
        });
    }

    /// Recoge el resultado del hilo git, si ya llegó. Devuelve true si cambió.
    pub fn take_git_status(&mut self) -> bool {
        let Some(rx) = self.git_rx.as_ref() else {
            return false;
        };
        match rx.try_recv() {
            Ok(status) => {
                let changed = self.git_status != status;
                self.git_status = status;
                self.git_pending = false;
                self.git_rx = None;
                changed
            }
            Err(TryRecvError::Empty) => false,
            Err(TryRecvError::Disconnected) => {
                self.git_pending = false;
                self.git_rx = None;
                false
            }
        }
    }

    /// Llamado una vez por cuadro: recoge resultados y programa la próxima
    /// consulta. Devuelve true si el estado git cambió (para repintar).
    pub fn poll_git(&mut self, ctx: &egui::Context) -> bool {
        let changed = self.take_git_status();
        if !self.git_pending {
            let force = self.git_needs_refresh;
            let due = self
                .last_git_check
                .map(|t| t.elapsed() >= Duration::from_secs(5))
                .unwrap_or(true);
            if force || due {
                self.git_needs_refresh = false;
                self.request_git_status(ctx, force);
            }
        }
        changed
    }

    pub fn cwd_string(&self) -> String {
        self.cwd.to_string_lossy().to_string()
    }

    /// Send a command to the shell (queued until it's ready).
    pub fn run(&mut self, command: &str) {
        if !self.ready {
            self.queued.push_back(command.to_string());
            return;
        }
        self.server.reset();
        let discard = is_clear_command(command);
        if discard {
            // `clear` borra también los bloques anteriores, como en una terminal normal.
            self.clear_blocks();
        }
        let mut block = Block::new(
            command.to_string(),
            self.cwd_string(),
            self.git_branch.clone(),
        );
        block.discard = discard;
        let Some(shell) = self.shell.as_mut() else {
            return;
        };
        self.running = Some(block);
        self.selected_block = None;
        self.scroll_to_bottom = true;
        shell.write(&crate::pty_input::command(command));
    }

    /// Máquina de estados del ciclo de vida del comando: aplica los marcadores
    /// del shell (y la salida de los comandos terminados, en orden) sin
    /// necesitar un pty real.
    pub fn apply_markers(
        &mut self,
        markers: Vec<crate::term::Marker>,
        finished: &mut VecDeque<OutputBuffer>,
    ) -> MarkersApplied {
        let mut applied = MarkersApplied::default();
        for m in markers {
            use crate::term::Marker::*;
            match m {
                PromptStart => {
                    if !self.ready {
                        self.ready = true;
                    }
                    self.shell_started = true;
                }
                CommandStart => {
                    if self.running.is_none() {
                        // Output the user didn't start from the input (rare).
                        let cwd = self.cwd.to_string_lossy().to_string();
                        self.server.reset();
                        self.running =
                            Some(Block::new(String::new(), cwd, self.git_branch.clone()));
                    } else if let Some(b) = &mut self.running {
                        // Comandos encolados (--run, reanudar): `run` pudo crear el
                        // bloque entre OSC 133;D y el OSC 6973 del precmd, con la
                        // rama del comando anterior. Al arrancar (C) el precmd ya
                        // terminó: la rama y la carpeta vigentes son las buenas.
                        b.git_branch = self.git_branch.clone();
                        b.cwd = self.cwd.to_string_lossy().to_string();
                    }
                }
                CommandEnd(code) => {
                    let out = finished.pop_front().unwrap_or_default();
                    applied.command_ended = true;
                    // Lo último que sacó el comando (p. ej. EADDRINUSE) llega junto al fin.
                    self.server.scan(out.version, out.dropped_lines(), out.lines.len(), |i| line_string(&out.lines[i]));
                    self.server.end_command();
                    if let Some(mut b) = self.running.take() {
                        b.output = out;
                        b.exit_code = Some(code);
                        let finished_at = Local::now();
                        b.finished = Some(finished_at);
                        self.completions.push(crate::notify::CommandCompletion {
                            command: b.command.clone(),
                            exit_code: code,
                            elapsed_secs: (finished_at - b.started).num_milliseconds().max(0) as f64 / 1000.0,
                            used_alt_screen: b.used_alt,
                        });
                        // Si el programa usó pantalla alternativa (vim, claude, htop…)
                        // y no dejó salida en pantalla normal, no guardamos el bloque
                        // (comportamiento estilo iTerm: no queda rastro).
                        let normal_empty = b.output.plain_text().trim().is_empty();
                        if !b.discard && !fullscreen_sin_rastro(b.used_alt, normal_empty) {
                            self.blocks.push(b);
                            applied.changed = true;
                        }
                        self.scroll_to_bottom = true;
                    }
                    self.program_title.clear();
                }
                Cwd(p) => {
                    let p = PathBuf::from(p);
                    if p != self.cwd {
                        self.cwd = p;
                        applied.cwd_changed = true;
                        applied.changed = true;
                    }
                }
                GitBranch(b) => {
                    self.git_branch = if b == "HEAD" {
                        "desvinculado".into()
                    } else {
                        b
                    }
                }
                NodeVersion(v) => self.node_version = v,
                AltScreen(on) => {
                    if on {
                        if let Some(b) = &mut self.running {
                            b.used_alt = true;
                        }
                    }
                }
                Title(t) => self.program_title = t,
                Progress(p) => {
                    if let Some(b) = &mut self.running {
                        b.progress = p;
                    }
                }
            }
        }
        applied
    }

    /// Handle everything the shell sent since the last frame. Returns true when
    /// something changed that should be saved.
    pub fn pump(&mut self, deadline: std::time::Instant) -> bool {
        let Some(shell) = self.shell.as_mut() else {
            return false;
        };
        if !shell.poll(deadline) {
            return false;
        }
        let markers = std::mem::take(&mut shell.stream.markers);
        let mut finished = std::mem::take(&mut shell.stream.finished);
        let applied = self.apply_markers(markers, &mut finished);
        let mut changed = applied.changed;
        let cwd_changed = applied.cwd_changed;
        let Some(shell) = self.shell.as_mut() else {
            return changed;
        };
        shell.stream.finished = finished;
        // El parser ya procesó todos los bytes antes de los marcadores: soltar el
        // ratón una vez al final equivale a hacerlo en cada fin de comando.
        if applied.command_ended {
            shell.stream.reset_mouse();
        }
        if self.running.is_some() {
            if let Some(cur) = shell.stream.current.as_ref() {
                self.server.scan(cur.version, cur.dropped_lines(), cur.lines.len(), |i| line_string(&cur.lines[i]));
            }
        }
        let now = Instant::now();
        if let Some(b) = self.running.as_mut().filter(|_| counts_as_activity(now, self.last_key)) {
            b.last_output = Some(now);
        }
        if !shell.alive {
            shell.stream.reset_mouse();
            self.running = None;
            self.server.end_command();
            self.ready = false;
            changed = true;
        }
        if cwd_changed {
            self.git_needs_refresh = true;
        }
        if self.ready && self.running.is_none() {
            if let Some(cmd) = self.queued.pop_front() {
                self.run(&cmd);
            }
        }
        changed
    }

    pub fn clear_blocks(&mut self) {
        self.blocks.clear();
        self.selected_block = None;
        self.restored_at = None;
    }

    fn to_saved(&self) -> SavedPane {
        let keep = MAX_RESTORED_BLOCKS - usize::from(self.running.is_some());
        let start = self.blocks.len().saturating_sub(keep);
        let mut blocks: Vec<SavedBlock> = self.blocks[start..]
            .iter()
            .filter(|b| {
                // Mismo criterio que al terminar el bloque.
                !fullscreen_sin_rastro(b.used_alt, b.output.plain_text().trim().is_empty())
            })
            .map(|b| b.to_saved())
            .collect();
        let running_cmd = self.running.as_ref().map(|r| r.command.clone());
        if let Some(r) = &self.running {
            // A command still running when the app closes is saved as it is.
            let mut b = Block::new(r.command.clone(), r.cwd.clone(), r.git_branch.clone());
            b.started = r.started;
            if let Some(out) = self.shell.as_ref().and_then(|s| s.stream.current.as_ref()) {
                b.output = out.clone();
            }
            blocks.push(b.to_saved());
        }
        SavedPane {
            cwd: self.cwd_string(),
            blocks,
            input: self.input.clone(),
            running: running_cmd,
        }
    }

    pub fn from_saved(id: PaneId, s: &SavedPane) -> Self {
        let mut p = Pane::new(id, PathBuf::from(&s.cwd));
        // Al cargar sesiones viejas, descartar bloques restaurados que usaron
        // pantalla alternativa y no tienen salida normal, y cuyo comando sea un
        // programa interactivo conocido (claude, vim, htop, etc.).
        fn first_token(cmd: &str) -> &str {
            cmd.split_whitespace()
                .next()
                .unwrap_or("")
                .split('/')
                .next_back()
                .unwrap_or("")
        }
        const INTERACTIVE: &[&str] = &[
            "claude", "vim", "nvim", "vi", "htop", "top", "less", "man", "hermes", "lazygit",
            "btop", "nano",
        ];
        p.blocks = s
            .blocks
            .iter()
            .filter(|b| {
                let normal_empty = b
                    .output
                    .iter()
                    .all(|line| line.iter().all(|run| run.t.trim().is_empty()));
                if fullscreen_sin_rastro(b.used_alt, normal_empty) {
                    let cmd = first_token(&b.command);
                    if INTERACTIVE.contains(&cmd) {
                        return false;
                    }
                }
                true
            })
            .map(Block::from_saved)
            .collect();
        if !p.blocks.is_empty() {
            p.restored_at = Some(Local::now());
        }
        p.input = s.input.clone();
        p
    }
}

/// Dado el comando que se estaba ejecutando al cerrar y la opción
/// `resume_claude`, devuelve el comando para relanzar automáticamente
/// (`Some(cmd)`) o `None` para mostrar el aviso genérico.
/// Reglas:
/// - `claude` (o ruta terminada en `claude`): si `resume_claude=true` y no
///   tiene flags no interactivos (`-c`, `--continue`, `-r`, `--resume`,
///   `-p`, `--print` ni subcomandos `mcp`, `config`, `update`, `doctor`),
///   añade ` --continue`.
/// - Cualquier otro comando (`hermes`, `vim`, `sleep`, etc.): `None` (aviso genérico).
pub fn resume_command(saved_cmd: &str, resume_claude: bool) -> Option<String> {
    let first = saved_cmd
        .split_whitespace()
        .next()
        .unwrap_or("")
        .split('/')
        .next_back()
        .unwrap_or("");

    if first == "claude" && resume_claude {
        let has_continue = saved_cmd
            .split_whitespace()
            .any(|w| matches!(w, "-c" | "--continue" | "-r" | "--resume"));
        let has_print = saved_cmd
            .split_whitespace()
            .any(|w| matches!(w, "-p" | "--print"));
        let has_subcommand = saved_cmd
            .split_whitespace()
            .skip(1)
            .any(|w| matches!(w, "mcp" | "config" | "update" | "doctor"));
        if has_print || has_subcommand {
            None
        } else if has_continue {
            // Ya tiene -c/--continue/-r/--resume: se relanza tal cual.
            Some(saved_cmd.trim().to_string())
        } else {
            Some(format!("{} --continue", saved_cmd.trim()))
        }
    } else {
        None
    }
}

// ---------------------------------------------------------------- layout

#[derive(Clone, Debug)]
pub enum Node {
    Leaf(PaneId),
    Split {
        horizontal: bool,
        ratio: f32,
        a: Box<Node>,
        b: Box<Node>,
    },
}

impl Node {
    pub fn leaves(&self, out: &mut Vec<PaneId>) {
        match self {
            Node::Leaf(id) => out.push(*id),
            Node::Split { a, b, .. } => {
                a.leaves(out);
                b.leaves(out);
            }
        }
    }

    /// Replace leaf `target` with a split holding it and `new`.
    pub fn split(
        &mut self,
        target: PaneId,
        new: PaneId,
        horizontal: bool,
        new_first: bool,
    ) -> bool {
        match self {
            Node::Leaf(id) if *id == target => {
                let (a, b) = if new_first {
                    (Node::Leaf(new), Node::Leaf(target))
                } else {
                    (Node::Leaf(target), Node::Leaf(new))
                };
                *self = Node::Split {
                    horizontal,
                    ratio: 0.5,
                    a: Box::new(a),
                    b: Box::new(b),
                };
                true
            }
            Node::Leaf(_) => false,
            Node::Split { a, b, .. } => {
                a.split(target, new, horizontal, new_first)
                    || b.split(target, new, horizontal, new_first)
            }
        }
    }

    /// Remove a leaf; returns false if it was the only one.
    pub fn remove(&mut self, target: PaneId) -> bool {
        match self {
            Node::Leaf(_) => false,
            Node::Split { a, b, .. } => {
                if matches!(**a, Node::Leaf(id) if id == target) {
                    *self = (**b).clone();
                    return true;
                }
                if matches!(**b, Node::Leaf(id) if id == target) {
                    *self = (**a).clone();
                    return true;
                }
                a.remove(target) || b.remove(target)
            }
        }
    }
}

pub const TAB_COLORS: usize = 6;

pub struct Tab {
    pub id: u64,
    pub custom_title: Option<String>,
    /// Index into the theme's ANSI colors 1..=6 (red..cyan).
    pub color: Option<usize>,
    pub root: Node,
    pub focused: PaneId,
    /// Comando que levanta esta pestaña («Levantar todo» del workspace).
    pub start_command: Option<String>,
}

/// Grupo de pestañas que se muestra como una sola tarjeta en la barra lateral.
/// `tabs` contiene ids de `Tab` en orden y `active` es un índice dentro de él.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    pub id: u64,
    pub name: String,
    pub color: Option<usize>,
    pub tabs: Vec<u64>,
    pub active: usize,
}

// ---------------------------------------------------------------- history

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistEntry {
    pub command: String,
    #[serde(default)]
    pub exit_code: Option<i32>,
    #[serde(default)]
    pub cwd: String,
    #[serde(default)]
    pub git_branch: String,
    /// Milliseconds since the epoch.
    #[serde(default)]
    pub ts: i64,
    /// Origen: "promsole" (valor histórico de las entradas propias), "zsh" o "bash". Vacío en historiales antiguos: ahí
    /// se deduce (sin carpeta ni código de salida = importada).
    #[serde(default)]
    pub source: String,
}

impl HistEntry {
    pub fn is_imported(&self) -> bool {
        match self.source.as_str() {
            "" => self.cwd.is_empty() && self.exit_code.is_none(),
            "promsole" => false,
            _ => true,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct History {
    pub entries: Vec<HistEntry>,
    #[serde(default)]
    pub imported_shell_history: bool,
}

impl History {
    pub fn push(&mut self, e: HistEntry) {
        if e.command.trim().is_empty() {
            return;
        }
        // Every run is stored; when full, the oldest is removed first.
        while self.entries.len() >= MAX_HISTORY {
            self.entries.remove(0);
        }
        self.entries.push(e);
    }

    /// Cuántas entradas vienen del historial importado de zsh/bash.
    pub fn imported_count(&self) -> usize {
        self.entries.iter().filter(|e| e.is_imported()).count()
    }

    /// Entradas generadas en Void.
    pub fn own_count(&self) -> usize {
        self.entries.len() - self.imported_count()
    }

    /// Nombre del shell de origen de lo importado: "zsh", "bash" o "zsh/bash"
    /// (también cuando no se sabe, en historiales antiguos).
    pub fn imported_shell_label(&self) -> &'static str {
        let (mut zsh, mut bash) = (false, false);
        for e in self.entries.iter().filter(|e| e.is_imported()) {
            match e.source.as_str() {
                "zsh" => zsh = true,
                "bash" => bash = true,
                _ => return "zsh/bash",
            }
        }
        match (zsh, bash) {
            (true, false) => "zsh",
            (false, true) => "bash",
            _ => "zsh/bash",
        }
    }

    /// Cantidad visible según la opción de importar.
    pub fn visible_count(&self, use_imported: bool) -> usize {
        if use_imported { self.entries.len() } else { self.own_count() }
    }

    /// Newest-first matches containing `query` (case-insensitive), one per
    /// command text. Si `use_imported` es falso se ignoran las importadas.
    pub fn search(&self, query: &str, use_imported: bool) -> Vec<&HistEntry> {
        let q = query.to_lowercase();
        let mut seen = std::collections::HashSet::new();
        self.entries
            .iter()
            .rev()
            .filter(|e| use_imported || !e.is_imported())
            .filter(|e| q.is_empty() || e.command.to_lowercase().contains(&q))
            .filter(|e| seen.insert(e.command.as_str()))
            .collect()
    }

    /// The newest command that starts with `prefix` and is longer (autosuggestion).
    pub fn suggest(&self, prefix: &str, use_imported: bool) -> Option<&str> {
        if prefix.is_empty() {
            return None;
        }
        self.entries
            .iter()
            .rev()
            .filter(|e| use_imported || !e.is_imported())
            .find(|e| e.command.starts_with(prefix) && e.command.len() > prefix.len())
            .map(|e| &e.command[prefix.len()..])
    }

    /// Vuelve a importar si la opción se enciende y ya no queda nada importado.
    pub fn reimport_if_missing(&mut self) {
        if self.imported_count() == 0 {
            self.imported_shell_history = false;
            self.import_shell_history();
        }
    }

    /// Bring in the shell's own history once, so the first run isn't empty.
    pub fn import_shell_history(&mut self) {
        if self.imported_shell_history {
            return;
        }
        self.imported_shell_history = true;
        let Some(home) = dirs::home_dir() else { return };
        let mut imported: Vec<HistEntry> = Vec::new();
        for (file, zsh) in [(".zsh_history", true), (".bash_history", false)] {
            let source = if zsh { "zsh" } else { "bash" };
            let Ok(bytes) = std::fs::read(home.join(file)) else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes);
            let mut pending = String::new();
            for line in text.lines() {
                let mut l = line.to_string();
                if !pending.is_empty() {
                    pending.push('\n');
                    l = std::mem::take(&mut pending) + &l;
                }
                if l.ends_with('\\') {
                    l.pop();
                    pending = l;
                    continue;
                }
                let (ts, cmd) = if zsh && l.starts_with(": ") {
                    match l.split_once(';') {
                        Some((meta, cmd)) => {
                            let ts = meta[2..]
                                .split(':')
                                .next()
                                .unwrap_or("0")
                                .trim()
                                .parse::<i64>()
                                .unwrap_or(0);
                            (ts * 1000, cmd.to_string())
                        }
                        None => (0, l.clone()),
                    }
                } else {
                    (0, l.clone())
                };
                if cmd.trim().is_empty() || cmd.starts_with('#') {
                    continue;
                }
                imported.push(HistEntry {
                    command: cmd,
                    exit_code: None,
                    cwd: String::new(),
                    git_branch: String::new(),
                    ts,
                    source: source.into(),
                });
            }
        }
        let start = imported.len().saturating_sub(MAX_HISTORY);
        let mut old = std::mem::take(&mut self.entries);
        for e in imported.drain(start..) {
            self.push(e);
        }
        for e in old.drain(..) {
            self.push(e);
        }
    }
}

// ------------------------------------------------------------ salida del intérprete

/// Decisión pura para cerrar un panel cuando su intérprete termina.
/// Sólo vale la transición vivo → muerto de un shell que llegó a arrancar;
/// un fallo de arranque deja el panel visible con el error correspondiente.
pub fn should_close_on_shell_exit(
    was_alive: bool,
    is_alive: bool,
    started_ok: bool,
    close_on_exit: bool,
) -> bool {
    close_on_exit && started_ok && was_alive && !is_alive
}

// ---------------------------------------------------------------- settings

/// Lado de la ventana donde se ubica la barra lateral de pestañas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SidebarSide {
    #[default]
    Left,
    Right,
}

impl SidebarSide {
    /// El lado contrario.
    pub fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub font_size: f32,
    pub restore_session: bool,
    pub autosuggestions: bool,
    pub dim_inactive_panes: bool,
    pub compact_mode: bool,
    pub show_block_timestamps: bool,
    /// Uso del plan de Claude (5 horas y semana) en la statusline.
    pub claude_limits: bool,
    pub sidebar_visible: bool,
    /// Lado de la ventana donde va la barra lateral.
    #[serde(default)]
    pub sidebar_side: SidebarSide,
    /// Reanudar automáticamente `claude --continue` al volver a abrir
    /// si había una sesión de Claude Code corriendo al cerrar.
    pub resume_claude: bool,
    /// Espacio entre líneas de la terminal, como múltiplo del alto de fila
    /// de la fuente (1.0 = sin espacio extra).
    #[serde(default = "default_line_height")]
    pub line_height: f32,
    /// Adaptar el truecolor fijo de los programas a la paleta del tema.
    #[serde(default = "default_adapt_colors")]
    pub adapt_colors: bool,
    /// Contraste WCAG mínimo del texto de los programas sobre el fondo.
    /// 1.0 desactiva el ajuste.
    #[serde(default = "default_min_contrast")]
    pub min_contrast: f32,
    /// Dibuja una línea tenue antes de cada mensaje que envías en programas
    /// como Claude Code, para separar la pregunta de la respuesta.
    #[serde(alias = "code_blocks", default = "default_separate_prompts")]
    pub separate_prompts: bool,
    /// Cerrar el panel (o la pestaña/ventana) cuando termina el intérprete.
    #[serde(default = "default_close_on_exit")]
    pub close_on_exit: bool,
    /// Iniciales del avatar escritas a mano (máx. 2 caracteres); si están
    /// definidas reemplazan a las calculadas desde el nombre.
    #[serde(default)]
    pub initials: Option<String>,
    /// Usar el historial de zsh/bash (sugerencias, búsqueda, contador).
    #[serde(default = "default_import_shell_history")]
    pub import_shell_history: bool,
    /// Consultar una vez al día si hay una versión nueva.
    #[serde(default = "default_check_updates")]
    pub check_updates: bool,
    #[serde(default = "default_notify_on_finish")]
    pub notify_on_finish: bool,
    #[serde(default)]
    pub notify_min_secs: f32,
    #[serde(default = "default_notify_ignore")]
    pub notify_ignore: Vec<String>,
    /// Permitir que un programa copie texto al portapapeles con OSC 52
    /// (`ESC ]52;c;<base64> ST`). Nunca se responde a lecturas (`?`).
    #[serde(default = "default_allow_osc52")]
    pub allow_osc52: bool,
    /// Comando para abrir archivos con ⌘+clic. `{file}` y `{line}` se
    /// sustituyen; `{line}` vale 1 si el enlace no trae línea.
    #[serde(default = "default_editor_command")]
    pub editor_command: String,
    /// Terminal desplegable: registrar el atajo global y alternar la ventana.
    #[serde(default)]
    pub quake_enabled: bool,
    /// Windows: entrada «Abrir en Void» en el menú del Explorador. Apagada de fábrica.
    #[serde(default)]
    pub explorer_menu: bool,
    /// Atajo global del terminal desplegable ("Alt+Space" por defecto).
    #[serde(default)]
    pub quake_hotkey: String,
    /// Mostrar la ventana como desplegable en la mitad superior del monitor.
    #[serde(default)]
    pub quake_dropdown: bool,
    /// Protector de pantalla tras un rato sin usar la ventana.
    #[serde(default = "default_true")]
    pub protector_activo: bool,
    /// Minutos sin teclado ni ratón antes de mostrarlo.
    #[serde(default = "default_protector_minutos")]
    pub protector_minutos: u32,
    /// Multiplicador del giro y el parpadeo (0.5 lenta, 1.0 normal, 1.5 rápida).
    #[serde(default = "default_protector_velocidad")]
    pub protector_velocidad: f32,
    #[serde(default = "default_true")]
    pub protector_estrellas_fugaces: bool,
    /// Hora y pista «pulsa cualquier tecla» al pie del protector.
    #[serde(default = "default_true")]
    pub protector_reloj: bool,
}

fn default_true() -> bool {
    true
}

/// Opciones del selector de minutos del protector.
pub const PROTECTOR_MINUTOS: [u32; 7] = [1, 2, 5, 10, 15, 30, 60];
fn default_protector_minutos() -> u32 {
    5
}
fn default_protector_velocidad() -> f32 {
    1.0
}

fn default_editor_command() -> String {
    crate::links::DEFAULT_EDITOR_COMMAND.to_string()
}

fn default_notify_on_finish() -> bool {
    true
}

pub fn default_notify_ignore() -> Vec<String> {
    [
        "cd", "ls", "ll", "la", "l", "dir", "pwd", "clear", "cls", "echo", "cat", "bat", "less", "more", "head",
        "tail", "man", "which", "where", "type", "whoami", "history", "exit", "z", "zi", "j", "source", "export",
        "alias", "unalias", "set", "env", "printenv", "code", "open", "explorer", "Set-Location", "sl",
        "Get-ChildItem", "gci", "Get-Location", "gl", "Clear-Host",
    ]
    .into_iter()
    .map(String::from)
    .collect()
}

fn default_allow_osc52() -> bool {
    true
}

pub const NOTIFY_MIN_SECS_MAX: f32 = 600.0;
pub const NOTIFY_MIN_SECS_STEP: f32 = 1.0;

fn default_check_updates() -> bool {
    true
}

fn default_import_shell_history() -> bool {
    true
}

/// Default font size.
pub const DEFAULT_FONT_SIZE: f32 = 13.0;
fn default_adapt_colors() -> bool {
    true
}
pub const MIN_CONTRAST_OFF: f32 = 1.0;
pub const MIN_CONTRAST_DEFAULT: f32 = 4.5;
pub const MIN_CONTRAST_STEP: f32 = 0.5;
pub const MIN_CONTRAST_MAX: f32 = 10.0;
fn default_min_contrast() -> f32 {
    MIN_CONTRAST_DEFAULT
}
fn default_separate_prompts() -> bool {
    true
}
fn default_close_on_exit() -> bool {
    true
}
/// Interlineado de la terminal: valor por defecto, límites y paso del control.
pub const LINE_HEIGHT_DEFAULT: f32 = 1.25;
pub const LINE_HEIGHT_MIN: f32 = 1.0;
pub const LINE_HEIGHT_MAX: f32 = 1.8;
pub const LINE_HEIGHT_STEP: f32 = 0.05;
fn default_line_height() -> f32 {
    LINE_HEIGHT_DEFAULT
}
/// Font size bounds and step: ±1.0, clamped to 5.0..=25.0.
pub const FONT_SIZE_MIN: f32 = 5.0;
pub const FONT_SIZE_MAX: f32 = 25.0;
pub const FONT_SIZE_STEP: f32 = 1.0;

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "Voidwalker".into(),
            font_size: DEFAULT_FONT_SIZE,
            restore_session: true,
            autosuggestions: true,
            dim_inactive_panes: true,
            compact_mode: false,
            show_block_timestamps: true,
            claude_limits: true,
            sidebar_visible: true,
            sidebar_side: SidebarSide::Left,
            resume_claude: true,
            line_height: LINE_HEIGHT_DEFAULT,
            adapt_colors: true,
            min_contrast: MIN_CONTRAST_DEFAULT,
            separate_prompts: true,
            close_on_exit: true,
            initials: None,
            import_shell_history: true,
            check_updates: true,
            notify_on_finish: true,
            notify_min_secs: 0.0,
            notify_ignore: default_notify_ignore(),
            allow_osc52: true,
            editor_command: default_editor_command(),
            quake_enabled: true,
            explorer_menu: false,
            quake_hotkey: "Alt+Space".into(),
            quake_dropdown: false,
            protector_activo: true,
            protector_minutos: 5,
            protector_velocidad: 1.0,
            protector_estrellas_fugaces: true,
            protector_reloj: true,
        }
    }
}

// ---------------------------------------------------------------- saved form

#[derive(Clone, Serialize, Deserialize)]
pub struct SavedBlock {
    pub command: String,
    pub output: Vec<Vec<Run>>,
    pub exit_code: Option<i32>,
    pub cwd: String,
    #[serde(default)]
    pub git_branch: String,
    pub started: i64,
    pub finished: Option<i64>,
    #[serde(default)]
    pub used_alt: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct SavedPane {
    pub cwd: String,
    pub blocks: Vec<SavedBlock>,
    #[serde(default)]
    pub input: String,
    /// Comando que se estaba ejecutando al guardar la sesión (si hay alguno
    /// sin `finished`). Se usa para reanudar automáticamente `claude --continue`
    /// o mostrar aviso genérico para otros comandos.
    #[serde(default)]
    pub running: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub enum SavedNode {
    Leaf(SavedPane),
    Split {
        horizontal: bool,
        ratio: f32,
        a: Box<SavedNode>,
        b: Box<SavedNode>,
    },
}

#[derive(Clone, Serialize, Deserialize)]
pub struct SavedTab {
    pub custom_title: Option<String>,
    pub color: Option<usize>,
    pub root: SavedNode,
    /// Position of the focused pane among the tab's panes.
    pub focused_index: usize,
    #[serde(default)]
    pub start_command: Option<String>,
}

/// Forma persistida de un workspace: ids de pestaña reemplazados por índices
/// en `SavedSession.tabs`, para no depender de los ids en memoria.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct SavedWorkspace {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: Option<usize>,
    #[serde(default)]
    pub tab_indices: Vec<usize>,
    #[serde(default)]
    pub active: usize,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct SavedWindow {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct SavedSession {
    pub version: u32,
    pub tabs: Vec<SavedTab>,
    pub active: usize,
    pub window: Option<SavedWindow>,
    #[serde(default)]
    pub saved_at: i64,
    /// Ausente en las sesiones guardadas antes de los workspaces.
    #[serde(default)]
    pub workspaces: Vec<SavedWorkspace>,
}

pub fn save_node(
    node: &Node,
    panes: &std::collections::HashMap<PaneId, Pane>,
) -> Option<SavedNode> {
    match node {
        Node::Leaf(id) => panes.get(id).map(|p| SavedNode::Leaf(p.to_saved())),
        Node::Split {
            horizontal,
            ratio,
            a,
            b,
        } => Some(SavedNode::Split {
            horizontal: *horizontal,
            ratio: *ratio,
            a: Box::new(save_node(a, panes)?),
            b: Box::new(save_node(b, panes)?),
        }),
    }
}

pub fn save_tab(tab: &Tab, panes: &std::collections::HashMap<PaneId, Pane>) -> Option<SavedTab> {
    let mut leaves = Vec::new();
    tab.root.leaves(&mut leaves);
    Some(SavedTab {
        custom_title: tab.custom_title.clone(),
        color: tab.color,
        root: save_node(&tab.root, panes)?,
        focused_index: leaves.iter().position(|&p| p == tab.focused).unwrap_or(0),
        start_command: tab.start_command.clone(),
    })
}

// ---------------------------------------------------------------- files

pub fn session_path() -> PathBuf {
    data_dir().join("session.json")
}
pub fn history_path() -> PathBuf {
    data_dir().join("history.json")
}
pub fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

pub fn load_json<T: for<'de> Deserialize<'de> + Default>(path: &Path) -> T {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Resultado de `cargar_json`: el valor y, si el archivo estaba dañado,
/// la ruta de la copia de rescate.
pub struct Cargado<T> {
    pub valor: T,
    pub copia: Option<PathBuf>,
}

/// Como `load_json`, pero si el archivo existe y no se puede leer o parsear
/// guarda una copia en `<nombre>.danado` antes de que el próximo guardado
/// lo sobrescriba.
pub fn cargar_json<T: for<'de> Deserialize<'de> + Default>(path: &Path) -> Cargado<T> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Cargado { valor: T::default(), copia: None };
        }
        Err(_) => Vec::new(),
    };
    if let Ok(valor) = serde_json::from_slice(&bytes) {
        return Cargado { valor, copia: None };
    }
    let mut nombre = path.file_name().unwrap_or_default().to_os_string();
    nombre.push(".danado");
    let destino = path.with_file_name(nombre);
    let copia = std::fs::copy(path, &destino).ok().map(|_| destino);
    Cargado { valor: T::default(), copia }
}

/// Write atomically (temp file + rename) so a crash never leaves half a file.
pub fn save_json<T: Serialize>(path: &Path, value: &T) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let Ok(bytes) = serde_json::to_vec(value) else {
        return;
    };
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, bytes).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

#[cfg(test)]
mod tests {
    #[derive(Debug, Default, PartialEq, serde::Deserialize)]
    struct Prueba {
        #[serde(default)]
        n: u32,
    }

    /// Directorio temporal propio de cada prueba (se pueden ejecutar en paralelo).
    fn tmp(nombre: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("void-rift_model_{nombre}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn cargar_json_sin_archivo_da_default_sin_copia() {
        let d = tmp("falta");
        let c = super::cargar_json::<Prueba>(&d.join("a.json"));
        assert_eq!(c.valor, Prueba::default());
        assert!(c.copia.is_none());
    }

    #[test]
    fn cargar_json_valido_da_el_valor_sin_copia() {
        let d = tmp("valido");
        std::fs::write(d.join("a.json"), br#"{"n": 7}"#).unwrap();
        let c = super::cargar_json::<Prueba>(&d.join("a.json"));
        assert_eq!(c.valor, Prueba { n: 7 });
        assert!(c.copia.is_none());
        assert!(!d.join("a.json.danado").exists());
    }

    #[test]
    fn cargar_json_danado_o_vacio_guarda_copia_y_deja_el_original() {
        for (nombre, bytes) in [("roto", &b"{roto"[..]), ("vacio", &b""[..])] {
            let d = tmp(nombre);
            let ruta = d.join("a.json");
            std::fs::write(&ruta, bytes).unwrap();
            std::fs::write(d.join("a.json.danado"), b"copia vieja").unwrap();
            let c = super::cargar_json::<Prueba>(&ruta);
            assert_eq!(c.valor, Prueba::default());
            assert_eq!(c.copia, Some(d.join("a.json.danado")));
            assert_eq!(std::fs::read(d.join("a.json.danado")).unwrap(), bytes);
            assert_eq!(std::fs::read(&ruta).unwrap(), bytes);
        }
    }

    #[test]
    fn detecta_comandos_clear() {
        use super::is_clear_command as c;
        assert!(c("clear") && c("  cls ") && c("reset"));
        assert!(!c("clear -x") && !c("clearx") && !c("echo clear") && !c("git clear") && !c(""));
    }

    use super::*;

    #[test]
    fn sesion_antigua_sin_comando_de_inicio_carga() {
        let old = r#"{"version":1,"active":0,"window":null,"tabs":[{"custom_title":"api","color":null,
            "root":{"Leaf":{"cwd":"/tmp","blocks":[]}},"focused_index":0}]}"#;
        let s: SavedSession = serde_json::from_str(old).unwrap();
        assert_eq!(s.tabs[0].start_command, None);
        let mut t = s.tabs[0].clone();
        t.start_command = Some("npm run dev".into());
        let back: SavedTab = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
        assert_eq!(back.start_command.as_deref(), Some("npm run dev"));
    }

    #[test]
    fn settings_sin_sidebar_side_usa_izquierda() {
        let s: Settings = serde_json::from_str(r#"{"theme":"Dark"}"#).unwrap();
        assert_eq!(s.sidebar_side, SidebarSide::Left);
    }

    #[test]
    fn sidebar_side_ida_y_vuelta() {
        let s = Settings { sidebar_side: SidebarSide::Right, ..Settings::default() };
        let json = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.sidebar_side, SidebarSide::Right);
        assert_eq!(SidebarSide::Right.other(), SidebarSide::Left);
    }

    #[test]
    fn imported_count_separa_propios_de_importados() {
        let mk = |cwd: &str, code: Option<i32>| HistEntry {
            command: "ls".into(),
            exit_code: code,
            cwd: cwd.into(),
            git_branch: String::new(),
            ts: 0,
            source: String::new(),
        };
        let mut h = History::default();
        h.entries.push(mk("", None));
        h.entries.push(mk("", None));
        h.entries.push(mk("/tmp", Some(0)));
        assert_eq!(h.imported_count(), 2);
        assert_eq!(h.entries.len(), 3);
    }

    fn entry(c: &str) -> HistEntry {
        HistEntry {
            command: c.into(),
            exit_code: None,
            cwd: String::new(),
            git_branch: String::new(),
            ts: 0,
            source: "promsole".into(),
        }
    }

    fn imp(c: &str, shell: &str) -> HistEntry {
        HistEntry { source: shell.into(), ..entry(c) }
    }

    #[test]
    fn origen_explicito_y_entradas_antiguas() {
        let old: HistEntry = serde_json::from_str(r#"{"command":"ls"}"#).unwrap();
        assert!(old.is_imported(), "sin carpeta ni código = importada");
        let old_own: HistEntry =
            serde_json::from_str(r#"{"command":"ls","cwd":"/tmp","exit_code":0}"#).unwrap();
        assert!(!old_own.is_imported());
        assert!(!entry("ls").is_imported(), "promsole sin cwd sigue siendo propia");
        assert!(imp("ls", "zsh").is_imported());
    }

    #[test]
    fn contadores_y_etiqueta_de_shell() {
        let mut h = History::default();
        h.push(entry("a"));
        h.push(imp("b", "zsh"));
        h.push(imp("c", "zsh"));
        assert_eq!((h.own_count(), h.imported_count()), (1, 2));
        assert_eq!(h.imported_shell_label(), "zsh");
        h.push(imp("d", "bash"));
        assert_eq!(h.imported_shell_label(), "zsh/bash");
        assert_eq!(h.visible_count(true), 4);
        assert_eq!(h.visible_count(false), 1);
    }

    #[test]
    fn opcion_de_importar_filtra_busqueda_y_sugerencias() {
        let mut h = History::default();
        h.push(imp("git status", "zsh"));
        h.push(entry("git log"));
        assert_eq!(h.search("git", true).len(), 2);
        let s: Vec<&str> = h.search("git", false).iter().map(|e| e.command.as_str()).collect();
        assert_eq!(s, vec!["git log"]);
        assert_eq!(h.suggest("git s", true), Some("tatus"));
        assert_eq!(h.suggest("git s", false), None);
    }

    #[test]
    fn ajuste_importar_viene_activo_por_defecto() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert!(s.import_shell_history);
    }

    #[test]
    fn cerrar_al_salir_solo_en_la_transicion_y_si_arranco() {
        use crate::model::should_close_on_shell_exit as close;
        // Transición real: el shell estaba vivo y acaba de morir.
        assert!(close(true, false, true, true));
        // Ya estaba muerto: no volver a cerrar.
        assert!(!close(false, false, true, true));
        // Sigue vivo.
        assert!(!close(true, true, true, true));
        // Falló al arrancar: se mantiene el panel con el error.
        assert!(!close(true, false, false, true));
        // Opción desactivada: se mantiene el panel con el aviso de reinicio.
        assert!(!close(true, false, true, false));
    }

    #[test]
    fn ajuste_cerrar_al_salir_viene_activo_por_defecto() {
        assert!(Settings::default().close_on_exit);
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert!(
            s.close_on_exit,
            "un settings.json antiguo debe cerrar el panel"
        );
    }

    #[test]
    fn legacy_settings_enable_finish_notifications_and_default_ignored_commands() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert!(s.notify_on_finish);
        assert_eq!(s.notify_min_secs, 0.0);
        assert_eq!(
            s.notify_ignore,
            [
                "cd", "ls", "ll", "la", "l", "dir", "pwd", "clear", "cls", "echo", "cat", "bat", "less",
                "more", "head", "tail", "man", "which", "where", "type", "whoami", "history", "exit", "z", "zi",
                "j", "source", "export", "alias", "unalias", "set", "env", "printenv", "code", "open", "explorer",
                "Set-Location", "sl", "Get-ChildItem", "gci", "Get-Location", "gl", "Clear-Host",
            ]
        );
    }

    #[test]
    fn limites_de_claude_activos_por_defecto_y_en_ajustes_viejos() {
        assert!(Settings::default().claude_limits);
        let s: Settings = serde_json::from_str(r#"{"theme":"Void"}"#).unwrap();
        assert!(s.claude_limits);
        let s: Settings = serde_json::from_str(r#"{"claude_limits":false}"#).unwrap();
        assert!(!s.claude_limits);
    }

    #[test]
    fn menu_del_explorador_apagado_por_defecto_y_en_ajustes_viejos() {
        assert!(!Settings::default().explorer_menu);
        let s: Settings = serde_json::from_str(r#"{"theme":"Void"}"#).unwrap();
        assert!(!s.explorer_menu);
        let s: Settings = serde_json::from_str(r#"{"explorer_menu":true}"#).unwrap();
        assert!(s.explorer_menu);
    }

    #[test]
    fn protector_con_valores_por_defecto_y_en_ajustes_viejos() {
        let s: Settings = serde_json::from_str(r#"{"theme":"Void"}"#).unwrap();
        assert!(s.protector_activo && s.protector_estrellas_fugaces && s.protector_reloj);
        assert_eq!(s.protector_minutos, 5);
        assert!((s.protector_velocidad - 1.0).abs() < f32::EPSILON);
        let d = Settings::default();
        assert_eq!((d.protector_minutos, d.protector_activo), (5, true));
        let s: Settings = serde_json::from_str(r#"{"protector_activo":false,"protector_minutos":15}"#).unwrap();
        assert!(!s.protector_activo);
        assert_eq!(s.protector_minutos, 15);
    }

    #[test]
    fn osc_52_esta_permitido_por_defecto() {
        assert!(Settings::default().allow_osc52);
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert!(s.allow_osc52);
    }

    #[test]
    fn editor_command_tiene_valor_por_defecto() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.editor_command, "code -g {file}:{line}");
    }

    #[test]
    fn history_keeps_10000_and_drops_oldest() {
        let mut h = History::default();
        for i in 0..(MAX_HISTORY + 5) {
            h.push(entry(&format!("cmd {i}")));
        }
        assert_eq!(h.entries.len(), MAX_HISTORY);
        assert_eq!(h.entries[0].command, "cmd 5");
    }

    #[test]
    fn history_menu_shows_each_command_once_newest_first() {
        let mut h = History::default();
        for c in ["ls", "pwd", "ls"] {
            h.push(entry(c));
        }
        assert_eq!(h.entries.len(), 3); // every run stored
        let s: Vec<&str> = h.search("", true).iter().map(|e| e.command.as_str()).collect();
        assert_eq!(s, vec!["ls", "pwd"]);
    }

    #[test]
    fn saved_pane_keeps_last_100_blocks() {
        let mut p = Pane::new(1, PathBuf::from("/tmp"));
        for i in 0..130 {
            p.blocks.push(Block::new(
                format!("echo {i}"),
                "/tmp".into(),
                String::new(),
            ));
        }
        let s = p.to_saved();
        assert_eq!(s.blocks.len(), MAX_RESTORED_BLOCKS);
        assert_eq!(s.blocks[0].command, "echo 30");
    }

    #[test]
    fn remove_middle_leaf_of_three_keeps_a_valid_tree() {
        let mut root = Node::Leaf(1);
        assert!(root.split(1, 2, false, false));
        assert!(root.split(2, 3, false, false));
        let mut leaves = Vec::new();
        root.leaves(&mut leaves);
        assert_eq!(leaves, vec![1, 2, 3]);
        assert!(root.remove(2));
        leaves.clear();
        root.leaves(&mut leaves);
        assert_eq!(leaves, vec![1, 3]);
        assert!(!root.remove(2));
    }

    #[test]
    fn separar_prompts_esta_activo_por_defecto_y_acepta_el_alias_antiguo() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert!(s.separate_prompts);
        assert!(Settings::default().separate_prompts);
        let viejo: Settings = serde_json::from_str("{\"code_blocks\":false}").unwrap();
        assert!(!viejo.separate_prompts);
    }

    #[test]
    fn interlineado_por_defecto_y_rango() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.line_height, LINE_HEIGHT_DEFAULT);
        assert_eq!(Settings::default().line_height, 1.25);
        assert_eq!((0.5f32).clamp(LINE_HEIGHT_MIN, LINE_HEIGHT_MAX), 1.0);
        assert_eq!((2.0f32).clamp(LINE_HEIGHT_MIN, LINE_HEIGHT_MAX), 1.8);
        assert!(
            ((1.25f32 + LINE_HEIGHT_STEP * 2.0).clamp(LINE_HEIGHT_MIN, LINE_HEIGHT_MAX) - 1.35)
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn font_rules() {
        assert_eq!(DEFAULT_FONT_SIZE, 13.0);
        assert_eq!((30.0f32).clamp(FONT_SIZE_MIN, FONT_SIZE_MAX), 25.0);
        assert_eq!((2.0f32).clamp(FONT_SIZE_MIN, FONT_SIZE_MAX), 5.0);
    }

    #[test]
    fn block_used_alt_empty_normal_is_dropped_on_finish() {
        // Bloque que usó pantalla alternativa y terminó sin salida normal: no se
        // persiste (to_saved) ni se guarda al terminar (apply_markers).
        let mut p = Pane::new(1, PathBuf::from("/tmp"));
        let mut b = Block::new("claude".into(), "/tmp".into(), String::new());
        b.used_alt = true;
        b.exit_code = Some(0);
        b.finished = Some(Local::now());
        p.blocks.push(b);
        assert_eq!(p.blocks.len(), 1);
        let saved = p.to_saved();
        assert_eq!(
            saved.blocks.len(),
            0,
            "bloque used_alt + vacío no debe persistirse"
        );
    }

    fn aplicar(p: &mut Pane, markers: Vec<crate::term::Marker>, salidas: Vec<OutputBuffer>) -> MarkersApplied {
        p.apply_markers(markers, &mut VecDeque::from(salidas))
    }

    fn salida(texto: &str) -> OutputBuffer {
        OutputBuffer::from_runs(&[vec![Run { t: texto.into(), s: Default::default() }]])
    }

    #[test]
    fn command_start_sin_bloque_en_curso_crea_uno() {
        use crate::term::Marker::*;
        let mut p = Pane::new(1, PathBuf::from("/tmp"));
        aplicar(&mut p, vec![CommandStart], vec![]);
        let b = p.running.as_ref().expect("debe haber un bloque en curso");
        assert!(b.command.is_empty());
        assert_eq!(b.cwd, "/tmp");
    }

    #[test]
    fn apply_markers_pantalla_alternativa_vacia_se_descarta_pero_notifica() {
        use crate::term::Marker::*;
        let mut p = Pane::new(1, PathBuf::from("/tmp"));
        let r = aplicar(&mut p, vec![CommandStart, AltScreen(true), CommandEnd(0)], vec![OutputBuffer::new()]);
        assert!(p.blocks.is_empty());
        assert!(p.running.is_none());
        assert!(!r.changed && r.command_ended);
        assert_eq!(p.completions.len(), 1);
        assert!(p.completions[0].used_alt_screen);
    }

    #[test]
    fn apply_markers_con_salida_normal_guarda_con_codigo_de_salida() {
        use crate::term::Marker::*;
        let mut p = Pane::new(1, PathBuf::from("/tmp"));
        let r = aplicar(&mut p, vec![CommandStart, AltScreen(true), CommandEnd(3)], vec![salida("adiós")]);
        assert!(r.changed);
        assert_eq!(p.blocks.len(), 1);
        assert_eq!(p.blocks[0].exit_code, Some(3));
        assert!(p.blocks[0].finished.is_some());
        assert_eq!(p.completions[0].exit_code, 3);
    }

    #[test]
    fn apply_markers_bloque_clear_no_se_guarda() {
        use crate::term::Marker::*;
        let mut p = Pane::new(1, PathBuf::from("/tmp"));
        let mut b = Block::new("clear".into(), "/tmp".into(), String::new());
        b.discard = true;
        p.running = Some(b);
        aplicar(&mut p, vec![CommandStart, CommandEnd(0)], vec![salida("x")]);
        assert!(p.blocks.is_empty());
        assert_eq!(p.completions.len(), 1);
    }

    #[test]
    fn apply_markers_comando_encolado_corrige_rama_y_carpeta_en_command_start() {
        use crate::term::Marker::*;
        let mut p = Pane::new(1, PathBuf::from("/tmp"));
        // `run` creó el bloque con la rama y carpeta del comando anterior.
        p.running = Some(Block::new("ls".into(), "/tmp".into(), "vieja".into()));
        aplicar(&mut p, vec![GitBranch("main".into()), Cwd("/srv".into())], vec![]);
        let b = p.running.as_ref().unwrap();
        assert_eq!((b.git_branch.as_str(), b.cwd.as_str()), ("vieja", "/tmp"));
        aplicar(&mut p, vec![CommandStart], vec![]);
        let b = p.running.as_ref().unwrap();
        assert_eq!((b.git_branch.as_str(), b.cwd.as_str()), ("main", "/srv"));
    }

    #[test]
    fn apply_markers_cwd_distinto_marca_el_cambio() {
        use crate::term::Marker::*;
        let mut p = Pane::new(1, PathBuf::from("/tmp"));
        let r = aplicar(&mut p, vec![Cwd("/tmp".into())], vec![]);
        assert!(!r.cwd_changed && !r.changed);
        let r = aplicar(&mut p, vec![Cwd("/otra".into())], vec![]);
        assert!(r.cwd_changed && r.changed);
        assert_eq!(p.cwd, PathBuf::from("/otra"));
    }

    #[test]
    fn needs_you_y_recently_active() {
        use crate::term::Marker::*;
        let mut p = Pane::new(1, PathBuf::from("/tmp"));
        assert!(!p.needs_you() && !p.recently_active(Instant::now()));
        aplicar(&mut p, vec![CommandStart, Progress(Some(crate::term::Progress::Paused(100)))], vec![]);
        assert!(p.needs_you());
        aplicar(&mut p, vec![Progress(Some(crate::term::Progress::Normal(50)))], vec![]);
        assert!(!p.needs_you());
        let t0 = Instant::now();
        p.running.as_mut().unwrap().last_output = Some(t0);
        assert!(p.recently_active(t0 + ACTIVITY_WINDOW - Duration::from_millis(1)));
        assert!(!p.recently_active(t0 + ACTIVITY_WINDOW));
    }

    #[test]
    fn block_used_alt_with_normal_output_is_kept() {
        // Bloque que usó alt screen PERO tiene salida normal (ej. mensaje al salir).
        let mut p = Pane::new(1, PathBuf::from("/tmp"));
        let mut b = Block::new("claude".into(), "/tmp".into(), String::new());
        b.used_alt = true;
        b.exit_code = Some(0);
        b.finished = Some(Local::now());
        // Agregar algo de salida normal
        b.output.print('h');
        b.output.print('i');
        p.blocks.push(b);
        let saved = p.to_saved();
        assert_eq!(
            saved.blocks.len(),
            1,
            "bloque used_alt + salida normal debe persistirse"
        );
        assert!(saved.blocks[0].used_alt);
    }

    #[test]
    fn block_without_used_alt_always_kept() {
        // Bloque normal sin alt screen siempre se guarda aunque salida vacía.
        let mut p = Pane::new(1, PathBuf::from("/tmp"));
        let b = Block::new("echo hola".into(), "/tmp".into(), String::new());
        p.blocks.push(b);
        let saved = p.to_saved();
        assert_eq!(saved.blocks.len(), 1);
    }

    #[test]
    fn from_saved_drops_old_interactive_alt_empty_blocks() {
        // Cargar sesión vieja con bloque claude usado alt + vacío -> debe descartarse
        let mut saved = SavedPane {
            cwd: "/tmp".into(),
            blocks: vec![],
            input: String::new(),
            running: None,
        };
        let b = SavedBlock {
            command: "claude".into(),
            output: vec![],
            exit_code: Some(0),
            cwd: "/tmp".into(),
            git_branch: String::new(),
            started: 0,
            finished: Some(0),
            used_alt: true,
        };
        saved.blocks.push(b);
        // vim también
        let b2 = SavedBlock {
            command: "/usr/bin/vim".into(),
            output: vec![],
            exit_code: Some(0),
            cwd: "/tmp".into(),
            git_branch: String::new(),
            started: 0,
            finished: Some(0),
            used_alt: true,
        };
        saved.blocks.push(b2);
        // htop también
        let b3 = SavedBlock {
            command: "htop".into(),
            output: vec![],
            exit_code: Some(0),
            cwd: "/tmp".into(),
            git_branch: String::new(),
            started: 0,
            finished: Some(0),
            used_alt: true,
        };
        saved.blocks.push(b3);
        // Comando normal con used_alt pero SIN salida vacía -> se queda
        let b4 = SavedBlock {
            command: "claude".into(),
            output: vec![vec![crate::term::Run {
                t: "salida normal".into(),
                s: Default::default(),
            }]],
            exit_code: Some(0),
            cwd: "/tmp".into(),
            git_branch: String::new(),
            started: 0,
            finished: Some(0),
            used_alt: true,
        };
        saved.blocks.push(b4);
        // Comando normal SIN used_alt -> se queda
        let b5 = SavedBlock {
            command: "ls".into(),
            output: vec![],
            exit_code: Some(0),
            cwd: "/tmp".into(),
            git_branch: String::new(),
            started: 0,
            finished: Some(0),
            used_alt: false,
        };
        saved.blocks.push(b5);

        let p = Pane::from_saved(1, &saved);
        // Deben quedar solo b4 (used_alt + salida) y b5 (sin used_alt)
        assert_eq!(p.blocks.len(), 2);
        assert_eq!(p.blocks[0].command, "claude");
        assert!(p.blocks[0].used_alt);
        assert_eq!(p.blocks[1].command, "ls");
        assert!(!p.blocks[1].used_alt);
    }

    #[test]
    fn from_saved_keeps_unknown_interactive_even_if_alt_empty() {
        // Programa interactivo desconocido (no en la lista) con used_alt + vacío -> se queda
        let mut saved = SavedPane {
            cwd: "/tmp".into(),
            blocks: vec![],
            input: String::new(),
            running: None,
        };
        let b = SavedBlock {
            command: "mi-editor-raro".into(),
            output: vec![],
            exit_code: Some(0),
            cwd: "/tmp".into(),
            git_branch: String::new(),
            started: 0,
            finished: Some(0),
            used_alt: true,
        };
        saved.blocks.push(b);
        let p = Pane::from_saved(1, &saved);
        assert_eq!(p.blocks.len(), 1, "comando desconocido no debe filtrarse");
    }

    #[test]
    fn resume_command_claude_plain_adds_continue() {
        assert_eq!(
            resume_command("claude", true),
            Some("claude --continue".into())
        );
        assert_eq!(
            resume_command("/opt/homebrew/bin/claude", true),
            Some("/opt/homebrew/bin/claude --continue".into())
        );
    }

    #[test]
    fn resume_command_claude_with_model_adds_continue() {
        assert_eq!(
            resume_command("claude --model opus", true),
            Some("claude --model opus --continue".into())
        );
    }

    #[test]
    fn resume_command_claude_with_c_flag_kept_as_is() {
        assert_eq!(resume_command("claude -c", true), Some("claude -c".into()));
        assert_eq!(
            resume_command("claude --continue", true),
            Some("claude --continue".into())
        );
        assert_eq!(resume_command("claude -r", true), Some("claude -r".into()));
        assert_eq!(
            resume_command("claude --resume", true),
            Some("claude --resume".into())
        );
    }

    #[test]
    fn resume_command_claude_with_print_no_continue() {
        assert_eq!(resume_command("claude -p hola", true), None);
        assert_eq!(resume_command("claude --print hola", true), None);
    }

    #[test]
    fn resume_command_claude_subcommands_no_continue() {
        assert_eq!(resume_command("claude mcp list", true), None);
        assert_eq!(resume_command("claude config set", true), None);
        assert_eq!(resume_command("claude update", true), None);
        assert_eq!(resume_command("claude doctor", true), None);
    }

    #[test]
    fn resume_command_other_commands_returns_none() {
        assert_eq!(resume_command("vim x", true), None);
        assert_eq!(resume_command("hermes", true), None);
        assert_eq!(resume_command("sleep 100", true), None);
        assert_eq!(resume_command("htop", true), None);
    }

    #[test]
    fn resume_command_disabled_returns_none() {
        assert_eq!(resume_command("claude", false), None);
    }
}

// ---------------------------------------------------------------- iniciales

/// Partículas que no cuentan como apellido ("de la", "van", …).
const NAME_PARTICLES: [&str; 9] = ["de", "del", "la", "las", "los", "y", "da", "van", "von"];

fn upper_first(w: &str) -> String {
    w.chars()
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default()
}

/// Iniciales de nombre + apellido. Nombre = 1ª palabra; apellido = la 2ª
/// con 2 o 3 palabras, o la de posición len-2 con 4 o más (dos nombres y dos
/// apellidos). Las partículas se pegan al apellido que las sigue y se ignoran.
pub fn name_initials(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let Some(first) = words.first() else {
        return "U".to_string();
    };
    // Palabras significativas: sin partículas (salvo la primera).
    let sig: Vec<&str> = std::iter::once(*first)
        .chain(
            words[1..]
                .iter()
                .copied()
                .filter(|w| !NAME_PARTICLES.contains(&w.to_lowercase().as_str())),
        )
        .collect();
    let mut out = upper_first(first);
    let surname = match sig.len() {
        0 | 1 => None,
        2 | 3 => Some(sig[1]),
        n => Some(sig[n - 2]),
    };
    if let Some(w) = surname {
        out.push_str(&upper_first(w));
    }
    out
}

/// Iniciales a mostrar: las definidas por el usuario o las calculadas.
pub fn display_initials(name: &str, custom: Option<&str>) -> String {
    match custom.map(str::trim).filter(|c| !c.is_empty()) {
        Some(c) => c.chars().take(2).flat_map(char::to_uppercase).collect(),
        None => name_initials(name),
    }
}

#[cfg(test)]
mod initials_tests {
    use super::*;

    #[test]
    fn casos() {
        assert_eq!(name_initials("Gustavo"), "G");
        assert_eq!(name_initials("Gustavo Pezzini"), "GP");
        assert_eq!(name_initials("Gustavo Pezzini Rojas"), "GP");
        assert_eq!(name_initials("Gustavo Andrés Pezzini Rojas"), "GP");
        assert_eq!(name_initials("Ana María Luisa Pérez Soto"), "AP");
        assert_eq!(name_initials("María de los Ángeles García López"), "MG");
        assert_eq!(name_initials("Juan de la Cruz"), "JC");
        assert_eq!(name_initials("Ángela Ñuñez"), "ÁÑ");
        assert_eq!(name_initials("  gustavo   pezzini "), "GP");
        assert_eq!(name_initials(""), "U");
    }

    #[test]
    fn personalizadas() {
        assert_eq!(display_initials("Gustavo Pezzini", Some("xy")), "XY");
        assert_eq!(display_initials("Gustavo Pezzini", Some("abc")), "AB");
        assert_eq!(display_initials("Gustavo Pezzini", Some("  ")), "GP");
        assert_eq!(display_initials("Gustavo Pezzini", None), "GP");
    }

    #[test]
    fn el_eco_de_una_tecla_no_cuenta_como_actividad() {
        let t0 = Instant::now();
        assert!(counts_as_activity(t0, None));
        assert!(!counts_as_activity(t0 + Duration::from_millis(50), Some(t0)));
        assert!(counts_as_activity(t0 + Duration::from_millis(200), Some(t0)));
    }
}
