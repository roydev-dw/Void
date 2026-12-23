//! Autocompletado (Tab) del prompt: candidatos y reemplazo del texto, sin tocar la interfaz.
//! PATH y home entran por parámetro; lo único que lee es el disco.

use std::path::{Path, PathBuf};

/// Máximo de elementos que se muestran en el menú.
const MAX_MENU: usize = 200;

/// Candidatos para la palabra bajo el cursor (la última del prompt).
pub struct Completado {
    /// Posición (en bytes) del prompt donde empieza la palabra a reemplazar.
    pub reemplazar_desde: usize,
    pub items: Vec<String>,
}

/// `/` siempre separa; `\` solo en Windows.
fn es_separador(c: char, windows: bool) -> bool {
    c == '/' || (windows && c == '\\')
}

/// Ruta absoluta: empieza por separador o, en Windows, por `C:`. Solo depende
/// de `windows`, no del sistema donde corre (los tests prueban los dos modos).
fn es_absoluta(s: &str, windows: bool) -> bool {
    let mut cs = s.chars();
    let primero = cs.next();
    primero.is_some_and(|c| es_separador(c, windows))
        || (windows && primero.is_some_and(|c| c.is_ascii_alphabetic()) && cs.next() == Some(':'))
}

/// Un nombre con espacios, listo para escribir en el prompt: `\ ` en Unix, comillas en Windows.
fn escapar(prefijo: &str, nombre: &str, es_dir: bool, windows: bool) -> String {
    let barra = if es_dir { "/" } else { "" };
    if !windows {
        return format!("{prefijo}{}{barra}", nombre.replace(' ', "\\ "));
    }
    if nombre.contains(' ') {
        // Una carpeta deja la comilla abierta para seguir escribiendo dentro de ella.
        let cierre = if es_dir { "" } else { "\"" };
        format!("\"{prefijo}{nombre}{barra}{cierre}")
    } else {
        format!("{prefijo}{nombre}{barra}")
    }
}

pub fn candidatos(input: &str, cwd: &Path, home: Option<&Path>, path_dirs: &[PathBuf]) -> Completado {
    candidatos_en(input, cwd, home, path_dirs, cfg!(windows))
}

fn candidatos_en(
    input: &str,
    cwd: &Path,
    home: Option<&Path>,
    path_dirs: &[PathBuf],
    windows: bool,
) -> Completado {
    let desde = input.rfind([' ', '\n']).map(|i| i + 1).unwrap_or(0);
    let word = &input[desde..];
    let primera = !input[..desde].chars().any(|c| !c.is_whitespace());
    let mut items: Vec<String> = Vec::new();
    let hecho = |items: Vec<String>| Completado { reemplazar_desde: desde, items };
    let es_sep = |c: char| es_separador(c, windows);

    // `~` solo es el home si es la palabra entera o va seguido de separador.
    let con_home = match (word.strip_prefix('~'), home) {
        (Some(""), _) => return hecho(vec!["~/".to_string()]),
        (Some(resto), Some(h)) if resto.starts_with(es_sep) => {
            Some(format!("{}{resto}", h.to_string_lossy()))
        }
        _ => None,
    };

    if primera && !word.is_empty() && !word.contains(es_sep) {
        for dir in path_dirs {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let n = e.file_name().to_string_lossy().to_string();
                    if n.starts_with(word) && !items.contains(&n) {
                        items.push(n);
                    }
                }
            }
        }
    }

    // Rutas.
    let expandida = con_home.unwrap_or_else(|| word.to_string());
    let (dir_part, name_part) = match expandida.rfind(es_sep) {
        Some(i) => (&expandida[..=i], &expandida[i + 1..]),
        None => ("", expandida.as_str()),
    };
    let prefijo_escrito = match word.rfind(es_sep) {
        Some(i) => &word[..=i],
        None => "",
    };
    let base = if es_absoluta(dir_part, windows) {
        PathBuf::from(dir_part)
    } else {
        cwd.join(dir_part)
    };
    if let Ok(rd) = std::fs::read_dir(&base) {
        let mut v: Vec<String> = Vec::new();
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with(name_part) && (name_part.starts_with('.') || !n.starts_with('.')) {
                v.push(escapar(prefijo_escrito, &n, e.path().is_dir(), windows));
            }
        }
        v.sort();
        items.extend(v);
    }
    items.sort();
    items.dedup();
    hecho(items)
}

/// Prefijo común de todos los elementos, recortado por caracteres.
fn prefijo_comun(items: &[String]) -> String {
    let mut prefijo = items[0].clone();
    for it in &items[1..] {
        let n = prefijo.chars().zip(it.chars()).take_while(|(a, b)| a == b).count();
        prefijo = prefijo.chars().take(n).collect();
    }
    prefijo
}

/// Nuevo texto del prompt y, si hay varios candidatos, los elementos del menú.
pub fn aplicar(input: &str, c: &Completado) -> (String, Option<Vec<String>>) {
    let Some(base) = input.get(..c.reemplazar_desde) else {
        return (input.to_string(), None);
    };
    let word = &input[c.reemplazar_desde..];
    match c.items.as_slice() {
        [] => (input.to_string(), None),
        [uno] => {
            let sufijo = if uno.ends_with('/') { "" } else { " " };
            (format!("{base}{uno}{sufijo}"), None)
        }
        items => {
            let prefijo = prefijo_comun(items);
            let texto = if prefijo.chars().count() > word.chars().count() {
                format!("{base}{prefijo}")
            } else {
                input.to_string()
            };
            (texto, Some(items.iter().take(MAX_MENU).cloned().collect()))
        }
    }
}

/// Reemplaza la palabra desde `reemplazar_desde` por `item` (teclado y ratón del menú).
/// Un índice fuera de rango o en medio de un carácter no entra en pánico: deja el texto igual.
pub fn aceptar(input: &str, reemplazar_desde: usize, item: &str) -> String {
    match input.get(..reemplazar_desde) {
        Some(base) => format!("{base}{item}"),
        None => input.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Directorio temporal propio de cada prueba (se pueden ejecutar en paralelo).
    fn tmp(nombre: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("void-rift_completado_{nombre}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn toca(d: &Path, rel: &str) {
        let p = d.join(rel);
        if let Some(padre) = p.parent() {
            std::fs::create_dir_all(padre).unwrap();
        }
        std::fs::write(p, "x").unwrap();
    }

    #[test]
    fn comandos_de_un_path_con_dos_carpetas() {
        let d = tmp("path");
        toca(&d, "bin1/cargo-a");
        toca(&d, "bin1/ls");
        toca(&d, "bin2/cargo-b");
        toca(&d, "bin2/cargo-a");
        let dirs = [d.join("bin1"), d.join("bin2")];
        let c = candidatos("car", &d, None, &dirs);
        assert_eq!(c.reemplazar_desde, 0);
        assert_eq!(c.items, ["cargo-a", "cargo-b"]);
        // Solo la primera palabra busca comandos.
        assert!(candidatos("echo car", &d, None, &dirs).items.is_empty());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn carpeta_lleva_barra_final_y_no_espacio() {
        let d = tmp("carpeta");
        toca(&d, "src/main.rs");
        let c = candidatos("cd sr", &d, None, &[]);
        assert_eq!(c.reemplazar_desde, 3);
        assert_eq!(c.items, ["src/"]);
        assert_eq!(aplicar("cd sr", &c), ("cd src/".to_string(), None));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn archivo_unico_anade_espacio_y_espacios_se_escapan() {
        let d = tmp("archivo");
        toca(&d, "mi nota.txt");
        let c = candidatos_en("cat mi", &d, None, &[], false);
        assert_eq!(c.items, ["mi\\ nota.txt"]);
        assert_eq!(aplicar("cat mi", &c).0, "cat mi\\ nota.txt ");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn prefijo_comun_con_acentos_no_corta_un_caracter() {
        let d = tmp("acentos");
        toca(&d, "canción1.txt");
        toca(&d, "canción2.txt");
        let c = candidatos("ls can", &d, None, &[]);
        let (texto, menu) = aplicar("ls can", &c);
        assert_eq!(texto, "ls canción");
        assert_eq!(menu.unwrap().len(), 2);
        // Prefijo que termina justo antes de un carácter multibyte distinto.
        let c2 = Completado { reemplazar_desde: 0, items: vec!["aé".into(), "aê".into()] };
        assert_eq!(aplicar("", &c2).0, "a");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn sin_prefijo_nuevo_el_texto_no_cambia_y_sin_candidatos_tampoco() {
        let d = tmp("igual");
        toca(&d, "a1");
        toca(&d, "a2");
        let c = candidatos("a", &d, None, &[]);
        let (texto, menu) = aplicar("a", &c);
        assert_eq!(texto, "a");
        assert_eq!(menu.unwrap(), ["a1", "a2"]);
        let nada = candidatos("zzz", &d, None, &[]);
        assert_eq!(aplicar("zzz", &nada), ("zzz".to_string(), None));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn ocultos_solo_si_el_nombre_empieza_por_punto() {
        let d = tmp("ocultos");
        toca(&d, ".env");
        toca(&d, ".git/HEAD");
        toca(&d, "visible");
        assert_eq!(candidatos("", &d, None, &[]).items, ["visible"]);
        assert_eq!(candidatos("ls .", &d, None, &[]).items, [".env", ".git/"]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn tilde_se_expande_al_home() {
        let d = tmp("tilde");
        toca(&d, "home/Docs/a.txt");
        let home = d.join("home");
        let c = candidatos("ls ~/Do", &d, Some(&home), &[]);
        assert_eq!(c.items, ["~/Docs/"]);
        assert_eq!(candidatos("ls ~", &d, Some(&home), &[]).items, ["~/"]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn windows_separador_barra_invertida_y_comillas() {
        let d = tmp("windows");
        toca(&d, "mis docs/a b.txt");
        toca(&d, "mis docs/sub/x");
        let tex = candidatos_en("type mis docs", &d, None, &[], true);
        assert!(tex.items.is_empty());
        // El prefijo escrito se conserva tal cual (con `\` no se puede leer el disco en macOS,
        // por eso `\` se prueba abajo solo con es_separador y es_absoluta).
        let c = candidatos_en("dir sub/", &d.join("mis docs"), None, &[], true);
        assert_eq!(c.items, ["sub/x"]);
        // Un archivo con espacios va entre comillas dobles, sin `\ `.
        let c = candidatos_en("type a", &d.join("mis docs"), None, &[], true);
        assert_eq!(c.items, ["\"a b.txt\""]);
        // Una carpeta con espacios deja la comilla abierta y barra final.
        let c = candidatos_en("cd mi", &d, None, &[], true);
        assert_eq!(c.items, ["\"mis docs/"]);
        // En Unix, `\` no separa.
        assert!(!es_separador('\\', false) && es_separador('\\', true) && es_separador('/', false));
        assert!(es_absoluta("C:\\Users\\", true) && es_absoluta("\\\\srv\\x", true));
        assert!(!es_absoluta("C:\\Users\\", false) && !es_absoluta("src/", true));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn aceptar_con_indice_invalido_no_entra_en_panico() {
        assert_eq!(aceptar("git sta", 4, "status "), "git status ");
        assert_eq!(aceptar("git", 99, "x"), "git");
        // 1 cae en medio de la «é» (2 bytes).
        assert_eq!(aceptar("é", 1, "x"), "é");
    }
}
