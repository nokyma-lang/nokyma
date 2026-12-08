//! # `nokyma-email` — Pasarela SMTP/Spool Anti-Exfiltración y Anti-CRLF

use nokyma_sec::{FsCapData, NetCapData, bytes_to_hex, sha256_bytes};
use std::collections::HashSet;
use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct EmailCapData {
    pub smtp_endpoint: String,
    pub allowed_domains: HashSet<String>,
    pub spool: Arc<FsCapData>,
    pub sent_count: AtomicUsize,
}

#[derive(Clone)]
pub struct EmailCapHandle(pub Arc<EmailCapData>);

impl EmailCapHandle {
    pub fn sandbox(
        net: &NetCapData,
        smtp_endpoint: String,
        allowed_domains: HashSet<String>,
        spool: Arc<FsCapData>,
    ) -> Result<Self, String> {
        if !net.allows(&smtp_endpoint) {
            return Err(format!(
                "Violación NetCap en email_sandbox: servidor SMTP '{}' no autorizado",
                smtp_endpoint
            ));
        }
        if spool.read_only {
            return Err("email_sandbox requiere un FsCap de escritura para spool".into());
        }
        Ok(Self(Arc::new(EmailCapData {
            smtp_endpoint,
            allowed_domains,
            spool,
            sent_count: AtomicUsize::new(0),
        })))
    }

    pub fn send(&self, to_addr: &str, subject: &str, body: &str) -> Result<bool, String> {
        if to_addr.contains(['\r', '\n']) || subject.contains(['\r', '\n']) {
            return Err("Violación EmailCap: inyección de cabeceras CRLF bloqueada".into());
        }
        let (_, domain) = match to_addr.split_once('@') {
            Some((local, dom)) if !local.is_empty() && !dom.is_empty() => (local, dom),
            _ => return Err(format!("Dirección de correo inválida: '{}'", to_addr)),
        };
        if !self
            .0
            .allowed_domains
            .contains(&domain.to_ascii_lowercase())
        {
            return Err(format!(
                "Violación EmailCap (anti-exfiltración): dominio destinatario '{}' no autorizado",
                domain
            ));
        }
        let idx = self.0.sent_count.fetch_add(1, Ordering::SeqCst) + 1;
        let eml_name = format!("msg_{:04}.eml", idx);
        let target = self.0.spool.resolve_confined(&eml_name, true)?;
        let rfc5322 = format!(
            "X-SMTP-Endpoint: {}\r\nTo: {}\r\nSubject: {}\r\nContent-SHA256: {}\r\n\r\n{}",
            self.0.smtp_endpoint,
            to_addr,
            subject,
            bytes_to_hex(&sha256_bytes(body.as_bytes())),
            body
        );
        fs::write(&target, rfc5322.as_bytes())
            .map(|_| true)
            .map_err(|e| format!("Error guardando correo en spool: {}", e))
    }

    pub fn sent_count(&self) -> usize {
        self.0.sent_count.load(Ordering::SeqCst)
    }
}
