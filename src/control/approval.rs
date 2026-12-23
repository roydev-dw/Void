use std::collections::VecDeque;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use super::proto::Request;

pub const APPROVAL_TIMEOUT: Duration = Duration::from_secs(120);

/// Whether a request must be approved by the user before it is executed.
pub fn needs_confirmation(req: &Request, tab_running: bool) -> bool {
    match req {
        // Abrir una terminal ya ejecuta código: el rc del shell y `git status`
        // en esa carpeta (que puede correr hooks del repositorio).
        Request::Tab { .. } => true,
        Request::Run { .. } => true,
        Request::Close { .. } => tab_running,
        Request::List | Request::Read { .. } => false,
        // Sin comando: solo una carpeta que ya existe y que el usuario eligió con un clic.
        Request::OpenDir { .. } => false,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub action: String,
    /// Comando a ejecutar (o el que está corriendo, al cerrar). Vacío al
    /// abrir una pestaña sin `--run`: el cuadro no muestra bloque.
    pub command: String,
    pub cwd: String,
    /// Pestaña y workspace afectados, ya formateados (ver `target_label`).
    pub target: Option<String>,
}

/// Línea "dónde" del cuadro: `pestaña «frontend» · workspace «nav»`. `new` es
/// para `ctl tab` (la pestaña todavía no existe).
pub fn target_label(new: bool, title: Option<&str>, workspace: Option<&str>) -> Option<String> {
    let title = title.map(str::trim).filter(|t| !t.is_empty());
    let workspace = workspace.map(str::trim).filter(|w| !w.is_empty());
    let mut parts = Vec::new();
    match (new, title) {
        (true, Some(t)) => parts.push(format!("pestaña nueva «{t}»")),
        (true, None) => parts.push("pestaña nueva".to_string()),
        (false, Some(t)) => parts.push(format!("pestaña «{t}»")),
        (false, None) => {}
    }
    if let Some(w) = workspace {
        parts.push(format!("workspace «{w}»"));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

pub struct Pending {
    pub req: Request,
    pub summary: Summary,
    pub reply: Sender<serde_json::Value>,
    pub since: Instant,
    /// Número único del pedido, asignado por `ApprovalQueue::push`: el
    /// cuadro lo usa para saber cuándo cambió el pedido que muestra.
    pub seq: u64,
}

#[derive(Default)]
pub struct ApprovalQueue {
    items: VecDeque<Pending>,
    next_seq: u64,
}

impl ApprovalQueue {
    pub fn push(&mut self, mut p: Pending) {
        p.seq = self.next_seq;
        self.next_seq += 1;
        self.items.push_back(p);
    }

    pub fn current(&self) -> Option<&Pending> {
        self.items.front()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn take_current(&mut self) -> Option<Pending> {
        self.items.pop_front()
    }

    pub fn take_all(&mut self) -> Vec<Pending> {
        self.items.drain(..).collect()
    }

    /// Los primeros `n` pedidos (los que el cuadro mostraba); lo que llegó
    /// después queda en la cola.
    pub fn take_front(&mut self, n: usize) -> Vec<Pending> {
        let n = n.min(self.items.len());
        self.items.drain(..n).collect()
    }

    pub fn take_expired(&mut self, now: Instant, max: Duration) -> Vec<Pending> {
        let (expired, kept): (Vec<_>, Vec<_>) = self
            .items
            .drain(..)
            .partition(|p| now.saturating_duration_since(p.since) > max);
        self.items = kept.into();
        expired
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn pending(tab: u64, since: Instant) -> Pending {
        let (tx, _rx) = mpsc::channel();
        Pending {
            req: Request::Close { tab },
            summary: Summary { action: "Cerrar la pestaña".into(), command: String::new(), cwd: String::new(), target: None },
            reply: tx,
            since,
            seq: 0,
        }
    }

    fn tabs(v: &[Pending]) -> Vec<Request> {
        v.iter().map(|p| p.req.clone()).collect()
    }

    #[test]
    fn needs_confirmation_rules() {
        assert!(needs_confirmation(&Request::Tab{cwd:"/a".into(),run:Some("ls".into()),title:None,workspace:None,focus:false}, false));
        // Abrir una pestaña siempre pide aprobación, aun sin --run.
        assert!(needs_confirmation(&Request::Tab{cwd:"/a".into(),run:None,title:None,workspace:None,focus:false}, false));
        assert!(needs_confirmation(&Request::Run{tab:1,command:"ls".into()}, false));
        assert!(needs_confirmation(&Request::Close{tab:1}, true));
        assert!(!needs_confirmation(&Request::Close{tab:1}, false));
        assert!(!needs_confirmation(&Request::List, false));
        assert!(!needs_confirmation(&Request::Read{tab:1,lines:40}, true));
        assert!(!needs_confirmation(&Request::OpenDir{cwd:"/a".into()}, false));
    }

    #[test]
    fn queue_order_and_take_all_only_takes_queued() {
        let now = Instant::now();
        let mut q = ApprovalQueue::default();
        q.push(pending(1, now));
        q.push(pending(2, now));
        assert_eq!(q.take_current().unwrap().req, Request::Close { tab: 1 });
        q.push(pending(3, now));
        let all = q.take_all();
        assert_eq!(tabs(&all), vec![Request::Close { tab: 2 }, Request::Close { tab: 3 }]);
        assert!(q.is_empty());
    }

    #[test]
    fn take_front_only_takes_the_shown_ones() {
        let now = Instant::now();
        let mut q = ApprovalQueue::default();
        q.push(pending(1, now));
        q.push(pending(2, now));
        // Llegó un tercero después de dibujar "Permitir los 2".
        q.push(pending(3, now));
        assert_eq!(tabs(&q.take_front(2)), vec![Request::Close { tab: 1 }, Request::Close { tab: 2 }]);
        assert_eq!(q.len(), 1);
        assert_eq!(q.current().unwrap().req, Request::Close { tab: 3 });
        assert_eq!(q.take_front(10).len(), 1);
        assert!(q.is_empty());
    }

    #[test]
    fn push_assigns_increasing_seq() {
        let now = Instant::now();
        let mut q = ApprovalQueue::default();
        q.push(pending(1, now));
        q.push(pending(2, now));
        let a = q.take_current().unwrap().seq;
        let b = q.current().unwrap().seq;
        assert!(b > a);
        q.push(pending(3, now));
        assert!(q.take_all().last().unwrap().seq > b);
    }

    #[test]
    fn target_label_formats() {
        assert_eq!(target_label(false, Some("frontend"), Some("nav")).as_deref(), Some("pestaña «frontend» · workspace «nav»"));
        assert_eq!(target_label(false, Some("frontend"), None).as_deref(), Some("pestaña «frontend»"));
        assert_eq!(target_label(true, None, None).as_deref(), Some("pestaña nueva"));
        assert_eq!(target_label(true, Some("mfe"), Some(" nav ")).as_deref(), Some("pestaña nueva «mfe» · workspace «nav»"));
        assert_eq!(target_label(false, Some("  "), None), None);
    }

    #[test]
    fn take_expired_removes_only_old() {
        let now = Instant::now();
        let mut q = ApprovalQueue::default();
        q.push(pending(1, now - Duration::from_secs(121)));
        q.push(pending(2, now));
        let exp = q.take_expired(now, APPROVAL_TIMEOUT);
        assert_eq!(tabs(&exp), vec![Request::Close { tab: 1 }]);
        assert_eq!(q.len(), 1);
        assert_eq!(q.current().unwrap().req, Request::Close { tab: 2 });
    }
}
