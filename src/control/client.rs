//! Cliente de `void-rift ctl …`: habla con la app abierta por loopback.

use super::proto::{CtlCommand, Envelope, Request, parse_args};
use super::server::{ControlInfo, latest_file};
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

const READ_TIMEOUT: Duration = Duration::from_secs(130);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
pub const CLOSED: &str = "Void no está abierto";

pub fn exit_code_for(resp: &serde_json::Value) -> i32 {
    if resp["ok"].as_bool() == Some(true) {
        return 0;
    }
    match resp["error"].as_str() {
        Some("rechazado") => 2,
        Some("sin respuesta") => 3,
        _ => 1,
    }
}

pub fn send(info_path: &Path, req: &Request) -> Result<serde_json::Value, (i32, String)> {
    let closed = || (1, CLOSED.to_string());
    let raw = std::fs::read_to_string(info_path).map_err(|_| closed())?;
    let info: ControlInfo = serde_json::from_str(&raw).map_err(|_| closed())?;
    let addr = SocketAddr::from(([127, 0, 0, 1], info.port));
    let mut stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT).map_err(|_| closed())?;
    stream
        .set_read_timeout(Some(READ_TIMEOUT))
        .map_err(|e| (1, e.to_string()))?;
    let env = Envelope { token: info.token, req: req.clone() };
    let line = serde_json::to_string(&env).map_err(|e| (1, e.to_string()))?;
    writeln!(stream, "{line}")
        .and_then(|_| stream.flush())
        .map_err(|_| closed())?;
    let mut resp = String::new();
    let n = BufReader::new(stream)
        .read_line(&mut resp)
        .map_err(|_| (3, "sin respuesta".to_string()))?;
    if n == 0 || resp.trim().is_empty() {
        return Err((3, "sin respuesta".to_string()));
    }
    serde_json::from_str(resp.trim()).map_err(|_| (1, "respuesta inválida".to_string()))
}

/// Pid de la app abierta según `control.json` (Windows lo necesita para
/// `AllowSetForegroundWindow` antes de pedirle que pase al frente).
#[cfg(windows)]
pub fn app_pid(info_path: &Path) -> Option<u32> {
    let raw = std::fs::read_to_string(info_path).ok()?;
    serde_json::from_str::<ControlInfo>(&raw).ok().map(|i| i.pid)
}

pub fn run_cli(args: &[String]) -> i32 {
    let cwd = std::env::current_dir().unwrap_or_default();
    let home = dirs::home_dir().unwrap_or_default();
    let cmd = match parse_args(args, &cwd, &home) {
        Ok(c) => c,
        Err(msg) => {
            // Igual que los demás errores: JSON en stdout, mensaje en stderr.
            println!("{}", super::proto::err(&msg));
            eprintln!("{msg}");
            return 1;
        }
    };
    let req = match cmd {
        CtlCommand::InstallSkill => {
            return match super::skill::install(&home) {
                Ok(path) => {
                    println!("{}", path.display());
                    0
                }
                Err(e) => {
                    eprintln!("no se pudo instalar el skill: {e}");
                    1
                }
            };
        }
        CtlCommand::Send(r) => r,
    };
    // PROMSOLE_CONTROL: respaldo para pestañas abiertas con una versión anterior.
    let from_env = |k| std::env::var(k).ok().filter(|p| !p.is_empty());
    let info_path = match from_env("VOID_CONTROL").or_else(|| from_env("PROMSOLE_CONTROL")) {
        Some(p) => std::path::PathBuf::from(p),
        None => latest_file(),
    };
    match send(&info_path, &req) {
        Ok(resp) => {
            println!("{resp}");
            let code = exit_code_for(&resp);
            if code != 0 {
                if let Some(e) = resp["error"].as_str() {
                    eprintln!("{e}");
                }
            }
            code
        }
        Err((code, msg)) => {
            println!("{}", super::proto::err(&msg));
            eprintln!("{msg}");
            code
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::server::{start_at, test_dir};
    use serde_json::json;

    #[test]
    fn client_reports_closed_app() {
        let dir = test_dir();
        std::fs::create_dir_all(&dir).unwrap();
        // Puerto libre: si algo escucha justo ahí, se elige otro.
        let port = (0..20)
            .find_map(|_| {
                let l = std::net::TcpListener::bind("127.0.0.1:0").ok()?;
                let port = l.local_addr().ok()?.port();
                drop(l);
                std::net::TcpStream::connect_timeout(
                    &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
                    Duration::from_millis(200),
                )
                .is_err()
                .then_some(port)
            })
            .expect("no hay puerto libre");
        let path = dir.join("control.json");
        let info = ControlInfo { port, token: "t".into(), pid: 1 };
        std::fs::write(&path, serde_json::to_vec(&info).unwrap()).unwrap();
        let t = std::time::Instant::now();
        assert_eq!(send(&path, &Request::List), Err((1, CLOSED.to_string())));
        assert!(t.elapsed() < Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn client_maps_eof_to_no_answer() {
        let dir = test_dir();
        let srv = start_at(&dir, None).unwrap();
        let path = dir.join("control.json");
        let rx = srv.rx;
        let worker = std::thread::spawn(move || {
            drop(rx.recv().unwrap());
            rx
        });
        assert_eq!(send(&path, &Request::List), Err((3, "sin respuesta".to_string())));
        let _rx = worker.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exit_codes() {
        assert_eq!(exit_code_for(&json!({"ok": true})), 0);
        assert_eq!(exit_code_for(&json!({"ok": false, "error": "rechazado"})), 2);
        assert_eq!(exit_code_for(&json!({"ok": false, "error": "sin respuesta"})), 3);
        assert_eq!(exit_code_for(&json!({"ok": false, "error": "x"})), 1);
    }
}
