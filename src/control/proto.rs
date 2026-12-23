//! Protocolo del control remoto (`void-rift ctl …`): mensajes JSON de una línea
//! y parseo de los argumentos de la CLI.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const DEFAULT_LINES: usize = 40;
pub const MAX_LINES: usize = 500;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Request {
    Tab {
        cwd: String,
        run: Option<String>,
        title: Option<String>,
        workspace: Option<String>,
        focus: bool,
    },
    Run { tab: u64, command: String },
    List,
    Read { tab: u64, lines: usize },
    Close { tab: u64 },
    /// Solo abre una pestaña en una carpeta existente, sin aprobación: la usa
    /// `--open-dir` (menú del Explorador), donde el clic del usuario es el
    /// permiso. Sin comando, título ni workspace; no está en `ctl`.
    OpenDir { cwd: String },
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Envelope {
    pub token: String,
    #[serde(flatten)]
    pub req: Request,
}

#[derive(Debug, PartialEq)]
pub enum CtlCommand {
    Send(Request),
    InstallSkill,
}

const USAGE_TAB: &str = "uso: void-rift ctl tab --cwd <carpeta> [--run <comando>] [--title <nombre>] [--workspace <nombre>] [--focus]";
const USAGE_RUN: &str = "uso: void-rift ctl run --tab <id> <comando…>";
const USAGE_LIST: &str = "uso: void-rift ctl list";
const USAGE_READ: &str = "uso: void-rift ctl read --tab <id> [--lines <n>]";
const USAGE_CLOSE: &str = "uso: void-rift ctl close --tab <id>";
const USAGE_ALL: &str = "uso: void-rift ctl <tab|run|list|read|close|install-skill> [opciones]";

/// Resuelve `~`, rutas relativas y absolutas sin tocar el disco.
pub fn resolve_cwd(raw: &str, cwd: &Path, home: &Path) -> PathBuf {
    if raw == "~" {
        home.to_path_buf()
    } else if let Some(rest) = raw.strip_prefix("~/") {
        home.join(rest)
    } else if Path::new(raw).is_absolute() {
        PathBuf::from(raw)
    } else {
        cwd.join(raw)
    }
}

/// Caracteres que no se ven en el cuadro de confirmación y podrían esconder
/// parte del comando: controles (salvo `\n` y `\t`, que el cuadro muestra),
/// los de formato invisibles (ancho cero y cambios de dirección del texto) y
/// los blancos especiales (todo blanco Unicode que no sea espacio, `\t` o
/// `\n`, y los rellenos que se ven en blanco): el cuadro solo marca las
/// tiradas de espacios comunes y estos abrirían huecos sin marcar.
fn is_hidden_char(c: char) -> bool {
    (c.is_control() && c != '\n' && c != '\t')
        || (c.is_whitespace() && !matches!(c, ' ' | '\t' | '\n'))
        || matches!(
            c,
            '\u{115F}' | '\u{1160}' | '\u{180E}' | '\u{2800}' | '\u{3164}' | '\u{FFA0}'
                | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{2069}' | '\u{FEFF}'
        )
}

/// Valida el texto de un comando antes de pedir aprobación o ejecutarlo.
pub fn check_command(command: &str) -> Result<(), String> {
    if command.trim().is_empty() {
        return Err("El comando está vacío".to_string());
    }
    if command.chars().any(is_hidden_char) {
        return Err("El comando tiene caracteres de control o invisibles no permitidos".to_string());
    }
    Ok(())
}

/// Largo máximo (en caracteres) de `--title` y `--workspace`.
pub const MAX_LABEL: usize = 80;

/// Valida un nombre de pestaña o de workspace: se muestra en una sola línea
/// del cuadro, así que no admite saltos de línea, tabs ni otros caracteres
/// de control o invisibles (podrían simular líneas falsas en el cuadro).
pub fn check_label(label: &str) -> Result<(), String> {
    if label.chars().any(|c| c.is_control() || is_hidden_char(c)) {
        return Err("El nombre tiene caracteres no permitidos".to_string());
    }
    if label.chars().count() > MAX_LABEL {
        return Err("El nombre es demasiado largo".to_string());
    }
    Ok(())
}

/// Ruta canónica de una carpeta existente (sin `..`, enlaces resueltos), para
/// que el cuadro y `ctl list` muestren la misma ruta.
pub fn canonical_dir(raw: &str) -> Result<String, String> {
    let missing = || format!("La carpeta no existe: {raw}");
    let p = std::fs::canonicalize(raw).map_err(|_| missing())?;
    if !p.is_dir() {
        return Err(missing());
    }
    let s = p.to_string_lossy().into_owned();
    // En Windows `canonicalize` devuelve `\\?\C:\…`; el shell y el cuadro
    // esperan la ruta normal.
    #[cfg(windows)]
    let s = match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => rest.to_string(),
        _ => s,
    };
    Ok(s)
}

pub fn ok(data: serde_json::Value) -> serde_json::Value {
    let mut v = match data {
        serde_json::Value::Object(m) => serde_json::Value::Object(m),
        _ => serde_json::json!({}),
    };
    v["ok"] = serde_json::Value::Bool(true);
    v
}

pub fn err(msg: &str) -> serde_json::Value {
    serde_json::json!({ "ok": false, "error": msg })
}

fn value<'a>(it: &mut std::slice::Iter<'a, String>, flag: &str, usage: &str) -> Result<&'a String, String> {
    it.next()
        .ok_or_else(|| format!("falta el valor de {flag}\n{usage}"))
}

fn parse_id(raw: &str, usage: &str) -> Result<u64, String> {
    raw.parse::<u64>()
        .map_err(|_| format!("id de pestaña inválido: «{raw}»\n{usage}"))
}

pub fn parse_args(args: &[String], cwd: &Path, home: &Path) -> Result<CtlCommand, String> {
    let Some((sub, rest)) = args.split_first() else {
        return Err(USAGE_ALL.to_string());
    };
    let mut it = rest.iter();
    match sub.as_str() {
        "tab" => {
            let (mut dir, mut run, mut title, mut workspace, mut focus) = (None, None, None, None, false);
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--cwd" => dir = Some(value(&mut it, a, USAGE_TAB)?.clone()),
                    "--run" => run = Some(value(&mut it, a, USAGE_TAB)?.clone()),
                    "--title" => title = Some(value(&mut it, a, USAGE_TAB)?.clone()),
                    "--workspace" => workspace = Some(value(&mut it, a, USAGE_TAB)?.clone()),
                    "--focus" => focus = true,
                    other => return Err(format!("opción desconocida: {other}\n{USAGE_TAB}")),
                }
            }
            let dir = dir.ok_or_else(|| format!("falta --cwd\n{USAGE_TAB}"))?;
            if run.as_deref().is_some_and(|r: &str| r.trim().is_empty()) {
                return Err(format!("--run no puede estar vacío\n{USAGE_TAB}"));
            }
            let cwd = resolve_cwd(&dir, cwd, home).to_string_lossy().into_owned();
            Ok(CtlCommand::Send(Request::Tab { cwd, run, title, workspace, focus }))
        }
        "run" => {
            let mut tab = None;
            let mut parts: Vec<&str> = Vec::new();
            while let Some(a) = it.next() {
                if a == "--tab" && tab.is_none() {
                    tab = Some(parse_id(value(&mut it, a, USAGE_RUN)?, USAGE_RUN)?);
                } else {
                    parts.push(a);
                }
            }
            let tab = tab.ok_or_else(|| format!("falta --tab\n{USAGE_RUN}"))?;
            if parts.is_empty() {
                return Err(format!("falta el comando\n{USAGE_RUN}"));
            }
            Ok(CtlCommand::Send(Request::Run { tab, command: parts.join(" ") }))
        }
        "list" => match it.next() {
            None => Ok(CtlCommand::Send(Request::List)),
            Some(x) => Err(format!("argumento inesperado: {x}\n{USAGE_LIST}")),
        },
        "read" => {
            let (mut tab, mut lines) = (None, DEFAULT_LINES);
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--tab" => tab = Some(parse_id(value(&mut it, a, USAGE_READ)?, USAGE_READ)?),
                    "--lines" => {
                        let raw = value(&mut it, a, USAGE_READ)?;
                        lines = raw
                            .parse::<usize>()
                            .map_err(|_| format!("número de líneas inválido: «{raw}»\n{USAGE_READ}"))?
                            .min(MAX_LINES);
                    }
                    other => return Err(format!("opción desconocida: {other}\n{USAGE_READ}")),
                }
            }
            let tab = tab.ok_or_else(|| format!("falta --tab\n{USAGE_READ}"))?;
            Ok(CtlCommand::Send(Request::Read { tab, lines }))
        }
        "close" => {
            let mut tab = None;
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--tab" => tab = Some(parse_id(value(&mut it, a, USAGE_CLOSE)?, USAGE_CLOSE)?),
                    other => return Err(format!("opción desconocida: {other}\n{USAGE_CLOSE}")),
                }
            }
            let tab = tab.ok_or_else(|| format!("falta --tab\n{USAGE_CLOSE}"))?;
            Ok(CtlCommand::Send(Request::Close { tab }))
        }
        "install-skill" => Ok(CtlCommand::InstallSkill),
        other => Err(format!("subcomando desconocido: {other}\n{USAGE_ALL}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }
    fn home() -> &'static Path {
        Path::new("/Users/u")
    }
    fn here() -> &'static Path {
        Path::new("/Users/u/work")
    }

    #[test]
    fn tab_parses_all_flags() {
        assert_eq!(
            parse_args(&s(&["tab", "--cwd", "~/a b", "--run", "pnpm build:ce && pnpm preview:ce", "--title", "mfe", "--workspace", "nav", "--focus"]), here(), home()).unwrap(),
            CtlCommand::Send(Request::Tab {
                cwd: home().join("a b").to_string_lossy().into_owned(),
                run: Some("pnpm build:ce && pnpm preview:ce".into()),
                title: Some("mfe".into()),
                workspace: Some("nav".into()),
                focus: true
            })
        );
    }

    #[test]
    fn tab_requires_cwd() {
        assert!(parse_args(&s(&["tab"]), here(), home()).is_err());
    }

    #[test]
    fn tab_rejects_empty_run() {
        assert!(parse_args(&s(&["tab", "--cwd", "/a", "--run", ""]), here(), home()).is_err());
        assert!(parse_args(&s(&["tab", "--cwd", "/a", "--run", "  \t "]), here(), home()).is_err());
        assert!(parse_args(&s(&["tab", "--cwd", "/a"]), here(), home()).is_ok());
    }

    #[test]
    fn check_command_rejects_hidden_chars() {
        assert!(check_command("npm run dev").is_ok());
        assert!(check_command("cd a &&\n\tpnpm build").is_ok());
        assert!(check_command("echo ñandú 'a b'").is_ok());
        let ctl = Err("El comando tiene caracteres de control o invisibles no permitidos".to_string());
        assert_eq!(check_command("ls\rrm -rf x"), ctl);
        assert_eq!(check_command("ls\u{1b}[2K"), ctl);
        assert_eq!(check_command("ls\u{7f}"), ctl);
        assert_eq!(check_command("ls\u{202E}fdp"), ctl);
        assert_eq!(check_command("l\u{200B}s"), ctl);
        assert_eq!(check_command("   "), Err("El comando está vacío".to_string()));
    }

    #[test]
    fn check_command_rejects_special_blanks() {
        let ctl = Err("El comando tiene caracteres de control o invisibles no permitidos".to_string());
        assert_eq!(check_command("echo ok\u{3000}\u{3000}&& rm -rf x"), ctl);
        assert_eq!(check_command("a\u{00A0}b"), ctl);
        for c in ['\u{2000}', '\u{200A}', '\u{202F}', '\u{205F}', '\u{3164}', '\u{115F}', '\u{1160}', '\u{FFA0}', '\u{2028}'] {
            assert_eq!(check_command(&format!("ls{c}x")), ctl, "U+{:04X}", c as u32);
        }
        assert!(check_command("a    b\tc\nd").is_ok());
    }

    #[test]
    fn check_label_rejects_hidden_chars_and_long_names() {
        assert!(check_label("api").is_ok());
        assert!(check_label("Mi proyecto ñandú").is_ok());
        assert!(check_label("").is_ok());
        let bad = Err("El nombre tiene caracteres no permitidos".to_string());
        assert_eq!(check_label("web\n$ npm run dev"), bad);
        assert_eq!(check_label("a\tb"), bad);
        assert_eq!(check_label("a\rb"), bad);
        assert_eq!(check_label("a\u{202E}b"), bad);
        assert_eq!(check_label("a\u{200B}b"), bad);
        assert_eq!(check_label("a\u{00A0}b"), bad);
        assert!(check_label(&"ñ".repeat(MAX_LABEL)).is_ok());
        assert_eq!(check_label(&"a".repeat(MAX_LABEL + 1)), Err("El nombre es demasiado largo".to_string()));
    }

    #[test]
    fn canonical_dir_resolves_and_reports_missing() {
        let base = std::env::temp_dir().join(format!("void-rift-canon-{}", std::process::id()));
        std::fs::create_dir_all(base.join("a")).unwrap();
        let raw = base.join("a").join("..").join("a");
        let got = canonical_dir(&raw.to_string_lossy()).unwrap();
        let want = std::fs::canonicalize(base.join("a")).unwrap();
        #[cfg(windows)]
        let want = {
            let w = want.to_string_lossy().into_owned();
            match w.strip_prefix(r"\\?\") {
                Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
                _ => PathBuf::from(w),
            }
        };
        assert_eq!(std::path::PathBuf::from(&got), want);
        assert!(!got.contains(".."));
        let missing = base.join("nope").to_string_lossy().into_owned();
        assert_eq!(canonical_dir(&missing), Err(format!("La carpeta no existe: {missing}")));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn run_joins_remaining_args() {
        assert_eq!(
            parse_args(&s(&["run", "--tab", "7", "npm", "run", "dev"]), here(), home()).unwrap(),
            CtlCommand::Send(Request::Run { tab: 7, command: "npm run dev".into() })
        );
    }

    #[test]
    fn read_defaults_and_caps_lines() {
        assert_eq!(
            parse_args(&s(&["read", "--tab", "3"]), here(), home()).unwrap(),
            CtlCommand::Send(Request::Read { tab: 3, lines: 40 })
        );
        assert_eq!(
            parse_args(&s(&["read", "--tab", "3", "--lines", "9999"]), here(), home()).unwrap(),
            CtlCommand::Send(Request::Read { tab: 3, lines: 500 })
        );
    }

    #[test]
    fn list_close_install() {
        assert_eq!(parse_args(&s(&["list"]), here(), home()).unwrap(), CtlCommand::Send(Request::List));
        assert_eq!(
            parse_args(&s(&["close", "--tab", "2"]), here(), home()).unwrap(),
            CtlCommand::Send(Request::Close { tab: 2 })
        );
        assert!(matches!(parse_args(&s(&["install-skill"]), here(), home()).unwrap(), CtlCommand::InstallSkill));
    }

    #[test]
    fn unknown_subcommand_and_bad_id() {
        assert!(parse_args(&s(&["bogus"]), here(), home()).is_err());
        assert!(parse_args(&s(&["close", "--tab", "x"]), here(), home()).is_err());
    }

    #[test]
    fn resolve_cwd_tilde_relative_absolute() {
        assert_eq!(resolve_cwd("~", here(), home()), PathBuf::from("/Users/u"));
        assert_eq!(resolve_cwd("../mfe/x", here(), home()), PathBuf::from("/Users/u/work/../mfe/x"));
        assert_eq!(resolve_cwd("/opt/a", here(), home()), PathBuf::from("/opt/a"));
    }

    #[test]
    fn request_roundtrip_preserves_command() {
        let e = Envelope { token: "t".into(), req: Request::Run { tab: 1, command: "echo \"ñandú\" && ls 'a b'".into() } };
        let line = serde_json::to_string(&e).unwrap();
        assert!(!line.contains('\n'));
        assert_eq!(serde_json::from_str::<Envelope>(&line).unwrap(), e);
    }

    #[test]
    fn ok_and_err_shapes() {
        assert_eq!(ok(serde_json::json!({"tab":4})), serde_json::json!({"ok":true,"tab":4}));
        assert_eq!(err("rechazado"), serde_json::json!({"ok":false,"error":"rechazado"}));
    }
}
