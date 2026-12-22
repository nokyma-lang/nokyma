//! Deterministic SQL migration engine (`nokymac migrate up|status|verify`).
//!
//! Uses `nokyma-postgres` (zero external dependencies) with linear `PgTxHandle` RAII rollback
//! and `nokyma-sec` SHA-256 checksum verification to guarantee transactional, tamper-evident
//! schema evolution.

use nokyma_json::JsonVal;
use nokyma_postgres::{PgCapData, PgTxState};
use nokyma_sec::{bytes_to_hex, sha256_bytes};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub const DEFAULT_MIGRATIONS_TABLE: &str = "nokyma_schema_migrations";

#[derive(Debug, Clone, Serialize)]
pub struct MigrationFile {
    pub version: String,
    pub checksum: String,
    #[serde(skip_serializing)]
    pub sql: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MigrationState {
    Applied,
    Pending,
    ChecksumMismatch,
}

#[derive(Debug, Clone, Serialize)]
pub struct MigrationStatusEntry {
    pub version: String,
    pub checksum: String,
    pub state: MigrationState,
}

#[derive(Debug, Clone, Serialize)]
pub struct MigrateUpReport {
    pub ok: bool,
    pub applied: Vec<String>,
    pub skipped: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MigrateStatusReport {
    pub ok: bool,
    pub applied_count: usize,
    pub pending_count: usize,
    pub mismatch_count: usize,
    pub migrations: Vec<MigrationStatusEntry>,
}

/// Discovers and sorts `*.sql` migration files deterministically with SHA-256 checksums.
pub fn load_migrations(dir: &Path) -> Result<Vec<MigrationFile>, String> {
    if !dir.exists() || !dir.is_dir() {
        return Err(format!(
            "Migration directory '{}' does not exist or is not a directory",
            dir.display()
        ));
    }
    let mut entries: Vec<_> = fs::read_dir(dir)
        .map_err(|e| format!("Failed reading '{}': {}", dir.display(), e))?
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.path().is_file()
                && e.path()
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.eq_ignore_ascii_case("sql"))
                    .unwrap_or(false)
        })
        .collect();

    entries.sort_by_key(|e| e.file_name());

    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let path = entry.path();
        let version = entry.file_name().to_string_lossy().into_owned();
        let sql = fs::read_to_string(&path)
            .map_err(|e| format!("Failed reading migration '{}': {}", path.display(), e))?;
        let checksum = bytes_to_hex(&sha256_bytes(sql.as_bytes()));
        out.push(MigrationFile {
            version,
            checksum,
            sql,
        });
    }
    Ok(out)
}

/// Ensures the schema tracking table exists.
pub fn ensure_migrations_table(pool: &PgCapData, table: &str) -> Result<(), String> {
    validate_ident(table)?;
    let ddl = format!(
        "CREATE TABLE IF NOT EXISTS {} (\
         version TEXT PRIMARY KEY, \
         checksum TEXT NOT NULL, \
         applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW()\
         )",
        table
    );
    pool.exec_pooled(&ddl, &[]).map(|_| ())
}

fn validate_ident(name: &str) -> Result<(), String> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!("Invalid SQL identifier '{}'", name));
    }
    Ok(())
}

fn fetch_applied(pool: &PgCapData, table: &str) -> Result<BTreeMap<String, String>, String> {
    ensure_migrations_table(pool, table)?;
    let sql = format!(
        "SELECT version, checksum FROM {} ORDER BY version ASC",
        table
    );
    let rows = pool.query_rows_pooled(&sql, &[])?;
    let mut map = BTreeMap::new();
    for row in rows {
        if let JsonVal::Obj(entries) = row {
            let mut ver = None;
            let mut sum = None;
            for (k, v) in entries {
                if k == "version" {
                    if let JsonVal::Str(s) = v {
                        ver = Some(s);
                    }
                } else if k == "checksum"
                    && let JsonVal::Str(s) = v
                {
                    sum = Some(s);
                }
            }
            if let (Some(v), Some(s)) = (ver, sum) {
                map.insert(v, s);
            }
        }
    }
    Ok(map)
}

/// Returns status of every migration file against the database.
pub fn migrate_status(
    pool: &PgCapData,
    dir: &Path,
    table: &str,
) -> Result<MigrateStatusReport, String> {
    let files = load_migrations(dir)?;
    let applied = fetch_applied(pool, table)?;

    let mut migrations = Vec::with_capacity(files.len());
    let mut applied_count = 0;
    let mut pending_count = 0;
    let mut mismatch_count = 0;

    for f in files {
        let state = match applied.get(&f.version) {
            Some(db_sum) if db_sum == &f.checksum => {
                applied_count += 1;
                MigrationState::Applied
            }
            Some(_) => {
                mismatch_count += 1;
                MigrationState::ChecksumMismatch
            }
            None => {
                pending_count += 1;
                MigrationState::Pending
            }
        };
        migrations.push(MigrationStatusEntry {
            version: f.version,
            checksum: f.checksum,
            state,
        });
    }

    Ok(MigrateStatusReport {
        ok: mismatch_count == 0,
        applied_count,
        pending_count,
        mismatch_count,
        migrations,
    })
}

/// Verifies checksum integrity for all applied migrations. Fails if any applied migration was modified.
pub fn migrate_verify(
    pool: &PgCapData,
    dir: &Path,
    table: &str,
) -> Result<MigrateStatusReport, String> {
    let report = migrate_status(pool, dir, table)?;
    if report.mismatch_count > 0 {
        return Err(format!(
            "Migration checksum mismatch detected in {} file(s): refusing to proceed",
            report.mismatch_count
        ));
    }
    Ok(report)
}

/// Applies all pending migrations inside individual linear PostgreSQL transactions (`PgTxHandle`).
/// Any SQL error triggers an automatic RAII `ROLLBACK`, leaving the database completely consistent.
pub fn migrate_up(pool: &PgCapData, dir: &Path, table: &str) -> Result<MigrateUpReport, String> {
    let files = load_migrations(dir)?;
    let applied_map = fetch_applied(pool, table)?;

    // First verify all already-applied migrations match their recorded SHA-256 checksum
    for f in &files {
        if let Some(db_sum) = applied_map.get(&f.version)
            && db_sum != &f.checksum
        {
            return Err(format!(
                "Checksum mismatch for already-applied migration '{}': expected {}, found {}",
                f.version, db_sum, f.checksum
            ));
        }
    }

    let mut applied = Vec::new();
    let mut skipped = Vec::new();

    for f in files {
        if applied_map.contains_key(&f.version) {
            skipped.push(f.version);
            continue;
        }

        let tx = pool.begin_tx()?;
        {
            let mut guard =
                tx.0.lock()
                    .map_err(|_| "PgTx mutex poisoned during migration".to_string())?;
            let conn = guard
                .conn
                .as_mut()
                .ok_or_else(|| "PgTx missing active connection".to_string())?;

            // Execute migration SQL; on failure, RAII rollback is attempted only while the
            // connection still has a confirmed transactional state.
            conn.simple_exec(&f.sql)
                .map_err(|e| format!("Migration '{}' failed (rolled back): {}", f.version, e))?;

            let insert_sql = format!("INSERT INTO {} (version, checksum) VALUES ($1, $2)", table);
            conn.query_params(&insert_sql, &[f.version.clone(), f.checksum.clone()])
                .map_err(|e| {
                    format!(
                        "Failed recording migration '{}' (rolled back): {}",
                        f.version, e
                    )
                })?;

            conn.simple_exec("COMMIT")
                .map_err(|e| format!("Failed committing migration '{}': {}", f.version, e))?;

            if conn.transaction_status()
                == Some(nokyma_postgres::wire::ReadyForQueryStatus::Idle)
            {
                guard.state = PgTxState::Finalized;
                if let Some(conn_owned) = guard.conn.take() {
                    guard.return_to_pool(conn_owned);
                }
            } else {
                // COMMIT without a confirmed ReadyForQuery(I) is not reusable.
                guard.state = PgTxState::Uncertain;
                guard.conn.take();
                return Err(format!(
                    "Migration '{}' commit did not confirm an idle PostgreSQL connection",
                    f.version
                ));
            }
        }
        applied.push(f.version);
    }

    Ok(MigrateUpReport {
        ok: true,
        applied,
        skipped,
    })
}

/// Parses a `postgres://user:pass@host:port/db` connection URL into `(endpoint, user, pass, db)`.
pub fn parse_postgres_url(url: &str) -> Result<(String, String, String, String), String> {
    let rest = url
        .strip_prefix("postgres://")
        .or_else(|| url.strip_prefix("postgresql://"))
        .ok_or_else(|| "URL must start with postgres:// or postgresql://".to_string())?;
    let (creds, host_db) = rest
        .split_once('@')
        .ok_or_else(|| "Postgres URL missing '@' separating credentials and host".to_string())?;
    let (user, pass) = creds.split_once(':').unwrap_or((creds, ""));
    let (host_port, db) = host_db
        .split_once('/')
        .ok_or_else(|| "Postgres URL missing '/<database>'".to_string())?;
    let endpoint = if host_port.contains(':') {
        host_port.to_string()
    } else {
        format!("{}:5432", host_port)
    };
    let db_clean = db.split('?').next().unwrap_or(db);
    Ok((
        endpoint,
        user.to_string(),
        pass.to_string(),
        db_clean.to_string(),
    ))
}
