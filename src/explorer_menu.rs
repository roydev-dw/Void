//! Entrada «Abrir en Void» en el menú del clic derecho del Explorador de
//! Windows (carpetas y fondo de carpeta). Va en el registro del usuario (HKCU,
//! sin admin) y se escribe con `reg.exe`.

const CLAVES: [&str; 2] = [
    r"HKCU\Software\Classes\Directory\shell\Void",
    r"HKCU\Software\Classes\Directory\Background\shell\Void",
];

/// Argumentos de cada llamada a `reg add` que crea la entrada para `exe`.
/// Las comillas van tal cual: `Command` las escapa al armar la línea y
/// `reg.exe` las guarda en el valor, así que rutas con espacios funcionan.
pub fn args_de_alta(exe: &str) -> Vec<Vec<String>> {
    let comando = format!("\"{exe}\" --open-dir \"%V\"");
    let alta = |clave: String, valor: Option<&str>, dato: &str| -> Vec<String> {
        let mut a = vec!["add".to_string(), clave];
        a.extend(match valor {
            Some(v) => vec!["/v".to_string(), v.to_string()],
            None => vec!["/ve".to_string()],
        });
        a.extend(["/d".to_string(), dato.to_string(), "/f".to_string()]);
        a
    };
    CLAVES
        .iter()
        .flat_map(|c| {
            [
                alta(c.to_string(), None, "Abrir en Void"),
                alta(c.to_string(), Some("Icon"), exe),
                alta(format!(r"{c}\command"), None, &comando),
            ]
        })
        .collect()
}

/// Argumentos de cada llamada a `reg delete` que quita la entrada.
pub fn args_de_baja() -> Vec<Vec<String>> {
    CLAVES.iter().map(|c| vec!["delete".to_string(), c.to_string(), "/f".to_string()]).collect()
}

/// En la raíz de una unidad el Explorador pasa `"C:\"`, y la regla de
/// comillas de Windows convierte `\"` en una comilla: llega `C:"`. Se
/// devuelve `C:\` (sin la barra, `C:` sería la carpeta actual de la unidad).
pub fn ruta_de_argumento(raw: &str) -> String {
    match raw.strip_suffix('"') {
        Some(r) if r.ends_with(':') => format!("{r}\\"),
        Some(r) => r.to_string(),
        None => raw.to_string(),
    }
}

#[cfg(windows)]
const FALLO: &str = "No se pudo cambiar el menú del Explorador";

#[cfg(windows)]
fn reg(args: &[String]) -> bool {
    let mut cmd = std::process::Command::new("reg");
    cmd.args(args);
    crate::updates::hide_console(&mut cmd);
    cmd.output().is_ok_and(|o| o.status.success())
}

/// Escribe las claves para el exe actual.
#[cfg(windows)]
pub fn activar() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|_| FALLO.to_string())?;
    if args_de_alta(&exe.to_string_lossy()).iter().all(|a| reg(a)) { Ok(()) } else { Err(FALLO.to_string()) }
}

/// Borra las claves; si ya no existían no es un error.
#[cfg(windows)]
pub fn desactivar() -> Result<(), String> {
    for (a, clave) in args_de_baja().iter().zip(CLAVES) {
        let existe = reg(&["query".to_string(), clave.to_string()]);
        if existe && !reg(a) {
            return Err(FALLO.to_string());
        }
    }
    Ok(())
}

/// Reescribe las claves sin bloquear el arranque.
#[cfg(windows)]
pub fn reparar_en_segundo_plano() {
    std::thread::spawn(|| {
        let _ = activar();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Program Files\Void\void-rift.exe";

    #[test]
    fn alta_de_carpeta_y_de_fondo() {
        let a = args_de_alta(EXE);
        assert_eq!(a.len(), 6);
        let dir = r"HKCU\Software\Classes\Directory\shell\Void";
        assert_eq!(a[0], ["add", dir, "/ve", "/d", "Abrir en Void", "/f"]);
        assert_eq!(a[1], ["add", dir, "/v", "Icon", "/d", EXE, "/f"]);
        assert_eq!(a[2][1], format!(r"{dir}\command"));
        let fondo = r"HKCU\Software\Classes\Directory\Background\shell\Void";
        assert_eq!(a[3][1], fondo);
        assert_eq!(a[5][1], format!(r"{fondo}\command"));
    }

    #[test]
    fn comando_lleva_el_exe_entre_comillas_y_el_v() {
        let a = args_de_alta(EXE);
        let esperado = r#""C:\Program Files\Void\void-rift.exe" --open-dir "%V""#;
        assert_eq!(a[2][3..5], ["/d".to_string(), esperado.to_string()]);
        assert_eq!(a[5][3..5], ["/d".to_string(), esperado.to_string()]);
    }

    #[test]
    fn raiz_de_unidad_pierde_la_comilla_sobrante() {
        assert_eq!(ruta_de_argumento(r#"C:""#), r"C:\");
        assert_eq!(ruta_de_argumento(r"C:\Users\ana"), r"C:\Users\ana");
    }

    #[test]
    fn baja_borra_solo_las_dos_claves_de_void() {
        let b = args_de_baja();
        assert_eq!(b.len(), 2);
        assert_eq!(b[0], ["delete", r"HKCU\Software\Classes\Directory\shell\Void", "/f"]);
        assert_eq!(b[1], ["delete", r"HKCU\Software\Classes\Directory\Background\shell\Void", "/f"]);
    }
}
