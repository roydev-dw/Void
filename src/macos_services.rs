//! Servicio de macOS «Nueva pestaña de Void en la carpeta» (menú Servicios del
//! Finder). `Info.plist` lo declara con `NSMessage = openTab`; aquí vive el
//! objeto que recibe el mensaje. Las rutas van a una cola y la interfaz las
//! abre en su propio hilo (`tomar_rutas`).

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{AnyThread, MainThreadMarker, define_class, msg_send};
use objc2_app_kit::{NSApplication, NSPasteboard};
use objc2_foundation::{NSString, NSURL};

static COLA: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static CONTEXTO: OnceLock<egui::Context> = OnceLock::new();

/// Decodifica `%20` y similares; `None` si el resultado no es UTF-8.
fn decodificar_porcentaje(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Una línea del pasteboard (URL `file://…` o ruta absoluta) → ruta.
pub fn ruta_desde_texto(linea: &str) -> Option<PathBuf> {
    let t = linea.trim();
    let ruta = match t.strip_prefix("file://") {
        // `file://localhost/ruta` y `file:///ruta` son la misma.
        Some(r) => decodificar_porcentaje(r.strip_prefix("localhost").unwrap_or(r))?,
        None => t.to_string(),
    };
    ruta.starts_with('/').then(|| PathBuf::from(ruta))
}

/// Todas las rutas válidas de un texto, una por línea.
pub fn rutas_desde_texto(texto: &str) -> Vec<PathBuf> {
    texto.lines().filter_map(ruta_desde_texto).collect()
}

/// Una URL `file://` del pasteboard → ruta real. Finder entrega URLs de
/// referencia (`file:///.file/id=…`), que solo macOS sabe resolver.
fn ruta_de_url(texto: &NSString) -> Option<PathBuf> {
    let url = NSURL::URLWithString(texto)?;
    let ruta = url.filePathURL()?.path()?;
    Some(PathBuf::from(ruta.to_string()))
}

/// Rutas del pasteboard: URLs de archivo de cada elemento o, si no hay, el
/// texto plano.
fn rutas_del_pasteboard(pb: &NSPasteboard) -> Vec<PathBuf> {
    let url = NSString::from_str("public.file-url");
    let mut rutas: Vec<PathBuf> = pb
        .pasteboardItems()
        .map(|items| items.iter().filter_map(|i| i.stringForType(&url)).filter_map(|s| ruta_de_url(&s)).collect())
        .unwrap_or_default();
    if rutas.is_empty() {
        if let Some(texto) = pb.stringForType(&NSString::from_str("public.utf8-plain-text")) {
            rutas = rutas_desde_texto(&texto.to_string());
        }
    }
    rutas
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "VoidServicesProvider"]
    struct ServicesProvider;

    unsafe impl NSObjectProtocol for ServicesProvider {}

    impl ServicesProvider {
        #[unsafe(method(openTab:userData:error:))]
        fn open_tab(&self, pboard: &NSPasteboard, _user_data: &NSString, _error: *mut *mut NSString) {
            let rutas = rutas_del_pasteboard(pboard);
            if rutas.is_empty() {
                return;
            }
            if let Ok(mut cola) = COLA.lock() {
                cola.extend(rutas);
            }
            // Con la app oculta egui no pinta: se muestra antes de pedir el cuadro.
            if let Some(mtm) = MainThreadMarker::new() {
                let app = NSApplication::sharedApplication(mtm);
                app.unhide(None);
                app.activateIgnoringOtherApps(true);
            }
            if let Some(ctx) = CONTEXTO.get() {
                ctx.request_repaint();
            }
        }
    }
);

struct Proveedor(Retained<ServicesProvider>);

// El objeto no tiene estado: solo se guarda para que viva toda la app.
unsafe impl Send for Proveedor {}
unsafe impl Sync for Proveedor {}

/// Registra el proveedor de Servicios. Debe llamarse lo antes posible, en el
/// hilo principal: con la app cerrada macOS la lanza y luego entrega el mensaje.
pub fn registrar(ctx: &egui::Context) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let _ = CONTEXTO.set(ctx.clone());
    // NSApplication no retiene al proveedor: se guarda aquí.
    static PROVEEDOR: OnceLock<Proveedor> = OnceLock::new();
    let p = PROVEEDOR.get_or_init(|| {
        let this = ServicesProvider::alloc();
        Proveedor(unsafe { msg_send![this, init] })
    });
    let obj: &AnyObject = &p.0;
    unsafe { NSApplication::sharedApplication(mtm).setServicesProvider(Some(obj)) };
}

/// Vacía la cola de rutas recibidas desde el Finder.
pub fn tomar_rutas() -> Vec<PathBuf> {
    COLA.lock().map(|mut c| std::mem::take(&mut *c)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_de_archivo_se_decodifica() {
        assert_eq!(ruta_desde_texto("file:///Users/ana/Mi%20Carpeta/"), Some(PathBuf::from("/Users/ana/Mi Carpeta/")));
        assert_eq!(ruta_desde_texto("file://localhost/tmp/a%C3%B1o"), Some(PathBuf::from("/tmp/año")));
        assert_eq!(ruta_desde_texto("  file:///tmp/x\n"), Some(PathBuf::from("/tmp/x")));
    }

    #[test]
    fn texto_plano_solo_si_es_ruta_absoluta() {
        assert_eq!(ruta_desde_texto("/Users/ana/a b"), Some(PathBuf::from("/Users/ana/a b")));
        assert_eq!(ruta_desde_texto("hola mundo"), None);
        assert_eq!(ruta_desde_texto("relativa/ruta"), None);
        assert_eq!(ruta_desde_texto(""), None);
    }

    #[test]
    fn porcentaje_invalido_se_descarta() {
        assert_eq!(ruta_desde_texto("file:///tmp/%zz"), None);
        assert_eq!(ruta_desde_texto("file:///tmp/%"), None);
        assert_eq!(ruta_desde_texto("file:///tmp/%FF"), None);
    }

    // Finder no entrega la ruta: entrega `file:///.file/id=…`.
    #[test]
    fn url_de_referencia_de_finder_se_resuelve() {
        let d = std::env::temp_dir().join(format!("void-servicio-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let real = std::fs::canonicalize(&d).unwrap();
        let url = NSURL::fileURLWithPath(&NSString::from_str(&real.to_string_lossy()));
        let referencia = url.fileReferenceURL().unwrap().absoluteString().unwrap();
        assert!(referencia.to_string().starts_with("file:///.file/id="));
        assert_eq!(ruta_de_url(&referencia), Some(real));
        assert_eq!(ruta_de_url(&NSString::from_str("file:///tmp/a%20b")), Some(PathBuf::from("/tmp/a b")));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn varias_lineas_dan_varias_rutas() {
        assert_eq!(
            rutas_desde_texto("/a\nno es ruta\nfile:///b%20c\n"),
            vec![PathBuf::from("/a"), PathBuf::from("/b c")]
        );
    }
}
