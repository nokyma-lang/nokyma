//! # `nokyma-postgres` — Driver Binario PostgreSQL v3.0 con Pool y `unique PgTx` Lineal
//!
//! Implementa autenticación `SCRAM-SHA-256` (RFC 5802), Extended Query Protocol anti-SQLi (`$1..$n`),
//! pool reutilizable de conexiones autenticadas, ejecución asíncrona en segundo plano y
//! transacciones lineales `PgTxHandle` que ejecutan `ROLLBACK` automático en `Drop`.

pub mod protocol;
pub mod scram;
pub mod wire;

use nokyma_json::JsonVal;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
pub use wire::{PgConn, PgConnConfig, PgSslMode};

const DEFAULT_MAX_IDLE_CONNS: usize = 8;

/// Configuración del pool de conexiones PostgreSQL para servicios en producción.
#[derive(Debug, Clone)]
pub struct PgPoolConfig {
    pub max_conns: usize,
    pub acquire_timeout_ms: u64,
    pub connect_timeout_ms: u64,
    pub read_timeout_ms: u64,
    pub write_timeout_ms: u64,
    pub ssl_mode: PgSslMode,
    pub ca_file: Option<String>,
}

impl Default for PgPoolConfig {
    fn default() -> Self {
        Self {
            max_conns: DEFAULT_MAX_IDLE_CONNS,
            acquire_timeout_ms: 5_000,
            connect_timeout_ms: 5_000,
            read_timeout_ms: 10_000,
            write_timeout_ms: 10_000,
            ssl_mode: PgSslMode::Disable,
            ca_file: None,
        }
    }
}

impl PgPoolConfig {
    pub fn conn_config(&self) -> PgConnConfig {
        PgConnConfig {
            connect_timeout_ms: self.connect_timeout_ms,
            read_timeout_ms: self.read_timeout_ms,
            write_timeout_ms: self.write_timeout_ms,
            ssl_mode: self.ssl_mode,
            ca_file: self.ca_file.clone(),
        }
    }
}

/// Instantánea de métricas del pool de conexiones PostgreSQL (útil para `/readyz` y Prometheus).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PgPoolStats {
    pub idle: usize,
    pub max_conns: usize,
    pub total_checkouts: u64,
}

/// Capacidad de conexión a PostgreSQL confinada por `NetCap` con pool interno de sockets autenticados.
#[derive(Clone)]
pub struct PgCapData {
    pub endpoint: String,
    pub user: String,
    pub password: String,
    pub database: String,
    max_conns: usize,
    conn_cfg: PgConnConfig,
    pool: Arc<Mutex<Vec<PgConn>>>,
    total_checkouts: Arc<AtomicU64>,
}

impl PgCapData {
    pub fn connect_pooled(
        endpoint: String,
        user: String,
        password: String,
        database: String,
    ) -> Result<Self, String> {
        Self::connect_with_config(endpoint, user, password, database, PgPoolConfig::default())
    }

    /// Conecta y crea un pool acotado con configuración explícita de producción (TLS + timeouts).
    pub fn connect_with_config(
        endpoint: String,
        user: String,
        password: String,
        database: String,
        cfg: PgPoolConfig,
    ) -> Result<Self, String> {
        let conn_cfg = cfg.conn_config();
        let initial =
            PgConn::connect_with_config(&endpoint, &user, &password, &database, &conn_cfg)?;
        Ok(Self {
            endpoint,
            user,
            password,
            database,
            max_conns: cfg.max_conns.max(1),
            conn_cfg,
            pool: Arc::new(Mutex::new(vec![initial])),
            total_checkouts: Arc::new(AtomicU64::new(0)),
        })
    }

    pub fn idle_pool_len(&self) -> usize {
        self.pool.lock().map(|g| g.len()).unwrap_or(0)
    }

    pub fn pool_stats(&self) -> PgPoolStats {
        PgPoolStats {
            idle: self.idle_pool_len(),
            max_conns: self.max_conns,
            total_checkouts: self.total_checkouts.load(Ordering::Relaxed),
        }
    }

    pub fn dial_fresh(&self) -> Result<PgConn, String> {
        PgConn::connect_with_config(
            &self.endpoint,
            &self.user,
            &self.password,
            &self.database,
            &self.conn_cfg,
        )
    }

    pub fn acquire_conn(&self) -> Result<PgConn, String> {
        self.total_checkouts.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut guard) = self.pool.lock()
            && let Some(conn) = guard.pop()
        {
            return Ok(conn);
        }
        self.dial_fresh()
    }

    pub fn release_conn(&self, conn: PgConn) {
        if let Ok(mut guard) = self.pool.lock()
            && guard.len() < self.max_conns
        {
            guard.push(conn);
        }
    }

    /// Ejecuta una sentencia usando el pool preservando `DriverError` tipado.
    pub fn exec_pooled_typed(
        &self,
        sql: &str,
        params: &[String],
    ) -> Result<u64, nokyma_driver_error::DriverError> {
        use nokyma_driver_error::{DriverError, FailurePhase};
        let mut conn = self.acquire_conn().map_err(|e| {
            DriverError::new(
                classify_pg_connect_err(&e),
                FailurePhase::Connecting,
                e,
            )
        })?;
        let res = if params.is_empty() {
            conn.simple_exec(sql)
        } else {
            conn.query_params(sql, params).map(|(n, _)| n)
        };
        match res {
            Ok(n) => {
                self.release_conn(conn);
                Ok(n)
            }
            // The request may already have reached PostgreSQL. Do not execute it again
            // on a fresh connection when its response is missing.
            Err(e) => Err(e),
        }
    }

    /// Ejecuta una sentencia usando el pool (reconectando de forma transparente si un socket inactivo expiró).
    pub fn exec_pooled(&self, sql: &str, params: &[String]) -> Result<u64, String> {
        self.exec_pooled_typed(sql, params)
            .map_err(|e| e.to_string())
    }

    /// Ejecuta un `SELECT` parametrizado preservando `DriverError` tipado.
    pub fn query_rows_pooled_typed(
        &self,
        sql: &str,
        params: &[String],
    ) -> Result<Vec<JsonVal>, nokyma_driver_error::DriverError> {
        use nokyma_driver_error::{DriverError, FailurePhase};
        let mut conn = self.acquire_conn().map_err(|e| {
            DriverError::new(
                classify_pg_connect_err(&e),
                FailurePhase::Connecting,
                e,
            )
        })?;
        match conn.query_params(sql, params) {
            Ok((_, rows)) => {
                self.release_conn(conn);
                Ok(rows)
            }
            // A lost response is not evidence that the server did not execute SQL.
            Err(e) => Err(e),
        }
    }

    /// Ejecuta un `SELECT` parametrizado sobre el pool devolviendo filas `JsonVal` directamente en memoria.
    pub fn query_rows_pooled(&self, sql: &str, params: &[String]) -> Result<Vec<JsonVal>, String> {
        self.query_rows_pooled_typed(sql, params)
            .map_err(|e| e.to_string())
    }

    /// Lanza una consulta parametrizada asíncrona sobre el pool en un hilo dedicado.
    pub fn query_rows_async(
        &self,
        sql: String,
        params: Vec<String>,
    ) -> JoinHandle<Result<Vec<JsonVal>, String>> {
        let cap = self.clone();
        std::thread::spawn(move || cap.query_rows_pooled(&sql, &params))
    }

    pub fn begin_tx_typed(&self) -> Result<PgTxHandle, nokyma_driver_error::DriverError> {
        use nokyma_driver_error::{DriverError, ErrorKind, FailurePhase};
        let mut conn = self.acquire_conn().map_err(|e| {
            DriverError::new(
                classify_pg_connect_err(&e),
                FailurePhase::Connecting,
                e,
            )
        })?;
        // If the BEGIN response is lost, the transaction state on the server is
        // unknown. Discard this connection; do not issue BEGIN a second time.
        conn.simple_exec("BEGIN")?;
        if conn.transaction_status() != Some(wire::ReadyForQueryStatus::InTransaction) {
            return Err(DriverError::new(
                ErrorKind::AmbiguousWrite,
                FailurePhase::ProcessingResponse,
                "PostgreSQL: BEGIN no confirmó estado InTransaction",
            ));
        }
        Ok(PgTxHandle(Arc::new(Mutex::new(PgTxInner {
            conn: Some(conn),
            pool: Some(Arc::clone(&self.pool)),
            state: PgTxState::Active,
        }))))
    }

    pub fn begin_tx(&self) -> Result<PgTxHandle, String> {
        self.begin_tx_typed().map_err(|e| e.to_string())
    }
}

pub fn classify_pg_connect_err(msg: &str) -> nokyma_driver_error::ErrorKind {
    use nokyma_driver_error::ErrorKind;
    let lower = msg.to_ascii_lowercase();
    if lower.contains("28p01")
        || lower.contains("28000")
        || lower.contains("auth")
        || lower.contains("scram")
        || lower.contains("password")
    {
        ErrorKind::AuthFailed
    } else if lower.contains("timed out") || lower.contains("timeout") || lower.contains("wouldblock") {
        ErrorKind::Timeout
    } else if lower.contains("tls") || lower.contains("ssl") || lower.contains("pem") {
        ErrorKind::Unavailable
    } else if lower.contains("refused")
        || lower.contains("reset")
        || lower.contains("conectando")
        || lower.contains("resolviendo")
        || lower.contains("unreachable")
        || lower.contains("eof")
    {
        ErrorKind::Unavailable
    } else if lower.contains("inválido") || lower.contains("invalid") {
        ErrorKind::InvalidInput
    } else {
        ErrorKind::Internal
    }
}

/// Estado interno de una transacción PostgreSQL. Solo ReadyForQuery puede
/// confirmar que la sesión sigue dentro de una transacción o ha vuelto a idle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PgTxState {
    Active,
    Aborted,
    Uncertain,
    Finalized,
}

/// Transacción relacional lineal (`unique PgTx`) sobre PostgreSQL real.
pub struct PgTxInner {
    pub conn: Option<PgConn>,
    pub pool: Option<Arc<Mutex<Vec<PgConn>>>>,
    pub state: PgTxState,
}

impl PgTxInner {
    pub fn return_to_pool(&mut self, conn: PgConn) {
        if let Some(pool) = &self.pool
            && let Ok(mut guard) = pool.lock()
            && guard.len() < DEFAULT_MAX_IDLE_CONNS
        {
            guard.push(conn);
        }
    }

    /// Sincroniza el estado lógico con el último ReadyForQuery confirmado.
    /// La ausencia de estado confirmado invalida y descarta la conexión.
    pub fn sync_state_from_connection(&mut self) {
        match self.conn.as_ref().and_then(PgConn::transaction_status) {
            Some(wire::ReadyForQueryStatus::InTransaction) => {
                self.state = PgTxState::Active;
            }
            Some(wire::ReadyForQueryStatus::FailedTransaction) => {
                self.state = PgTxState::Aborted;
            }
            Some(wire::ReadyForQueryStatus::Idle) => {
                self.state = PgTxState::Finalized;
                if let Some(conn) = self.conn.take() {
                    self.return_to_pool(conn);
                }
            }
            None => {
                self.state = PgTxState::Uncertain;
                self.conn.take();
            }
        }
    }

    pub fn can_execute(&self) -> bool {
        self.state == PgTxState::Active && self.conn.is_some()
    }

    pub fn can_rollback(&self) -> bool {
        matches!(self.state, PgTxState::Active | PgTxState::Aborted) && self.conn.is_some()
    }
}

impl Drop for PgTxInner {
    fn drop(&mut self) {
        if matches!(self.state, PgTxState::Active | PgTxState::Aborted) {
            if let Some(mut conn) = self.conn.take() {
                let status = conn.transaction_status();
                if matches!(
                    status,
                    Some(
                        wire::ReadyForQueryStatus::InTransaction
                            | wire::ReadyForQueryStatus::FailedTransaction
                    )
                ) && conn.simple_exec("ROLLBACK").is_ok()
                    && conn.transaction_status() == Some(wire::ReadyForQueryStatus::Idle)
                {
                    self.return_to_pool(conn);
                }
            }
        } else {
            // Uncertain and Finalized connections are never sent SQL or recycled.
            self.conn.take();
        }
        self.state = PgTxState::Finalized;
    }
}

#[derive(Clone)]
pub struct PgTxHandle(pub Arc<Mutex<PgTxInner>>);
