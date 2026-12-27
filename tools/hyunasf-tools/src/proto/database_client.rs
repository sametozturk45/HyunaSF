//! Reading the proto tables from MariaDB for `proto db-diff` (the I/O part of [`super::database`]).
//!
//! Connection settings come from the db service's config (`tools/docker/config/db.conf`, read with
//! `hyunasf_common::config::LegacyConfig`): the `SQL_PLAYER` endpoint (where the original mirrored the protos),
//! `LOCALE` as the connection character set and `TABLE_POSTFIX`. The host in that file is the compose service name, so
//! the tool replaces host and port with where the container is published on this machine (`127.0.0.1:3306` by
//! default). The password is only handed to the driver; it is never printed.

use std::path::Path;

use anyhow::{Context, Result, bail};
use hyunasf_common::config::{LegacyConfig, SqlEndpoint};
use hyunasf_common::database::connect_options;
use sqlx::{ConnectOptions, Row};

use super::database::{CellValue, ColumnKind, ColumnSpec, RecordsByVnum};

/// Config key of the schema holding `item_proto` / `mob_proto`.
const PROTO_SCHEMA_KEY: &str = "SQL_PLAYER";

/// How long a connection attempt may take.
pub(crate) const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

/// Where and how to connect.
pub struct DatabaseTarget {
    endpoint: SqlEndpoint,
    charset: String,
    table_postfix: String,
}

impl DatabaseTarget {
    /// Reads `config_path` and points the `SQL_PLAYER` endpoint at `host:port`.
    pub fn from_config(config_path: &Path, host: &str, port: u16) -> Result<Self> {
        Self::from_config_key(config_path, PROTO_SCHEMA_KEY, host, port)
    }

    /// The same for the endpoint of another key (`SQL_ACCOUNT`, `SQL_LOG`, ...).
    pub fn from_config_key(config_path: &Path, schema_key: &str, host: &str, port: u16) -> Result<Self> {
        let config = LegacyConfig::load(config_path).with_context(|| format!("{} okunamadı", config_path.display()))?;
        let value = config.get(schema_key).with_context(|| format!("{} içinde {schema_key} yok", config_path.display()))?;
        // The error of the parser would quote the whole value, password included; report only the key.
        let mut endpoint = SqlEndpoint::parse_db_order(schema_key, value)
            .map_err(|_| anyhow::anyhow!("{} içindeki {schema_key} değeri okunamadı (beklenen: host veritabanı kullanıcı parola port)", config_path.display()))?;
        endpoint.host = host.to_string();
        endpoint.port = port;
        let table_postfix = config.get("TABLE_POSTFIX").unwrap_or_default().to_string();
        if !table_postfix.chars().all(|character| character.is_ascii_alphanumeric() || character == '_') {
            bail!("TABLE_POSTFIX geçersiz karakter içeriyor");
        }
        Ok(Self { endpoint, charset: config.get("LOCALE").unwrap_or("latin1").to_string(), table_postfix })
    }

    /// `user@host:port/database`, without the password.
    pub fn describe(&self) -> String {
        format!("{}@{}:{}/{}", self.endpoint.user, self.endpoint.host, self.endpoint.port, self.endpoint.database)
    }

    pub fn database_name(&self) -> &str {
        &self.endpoint.database
    }

    pub fn table_postfix(&self) -> &str {
        &self.table_postfix
    }

    /// What the driver needs to connect, password included (it has no way out of the driver's type).
    pub(crate) fn connect_options(&self) -> sqlx::mysql::MySqlConnectOptions {
        connect_options(&self.endpoint, Some(&self.charset))
    }

    /// Opens a connection (the password goes to the driver only). Gives up after [`CONNECT_TIMEOUT`], so a stopped
    /// container is noticed quickly.
    pub(crate) async fn connect(&self) -> Result<sqlx::MySqlConnection> {
        let unreachable = || format!("veritabanına bağlanılamadı ({}); container ayakta mı?", self.describe());
        match tokio::time::timeout(CONNECT_TIMEOUT, self.connect_options().connect()).await {
            Ok(connection) => connection.with_context(unreachable),
            Err(_) => bail!("{} (zaman aşımı)", unreachable()),
        }
    }

    /// The table name with the configured postfix (`item_proto`, `item_proto_test`).
    pub fn table_name(&self, base: &str) -> String {
        format!("{base}{}", self.table_postfix)
    }
}

/// Reads every row of `table` (base name) in the compared form of `columns`. The first column must be `vnum`.
pub fn fetch_records<T>(target: &DatabaseTarget, table: &str, columns: &[ColumnSpec<T>]) -> Result<RecordsByVnum> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    runtime.block_on(fetch_records_async(target, table, columns))
}

async fn fetch_records_async<T>(target: &DatabaseTarget, table: &str, columns: &[ColumnSpec<T>]) -> Result<RecordsByVnum> {
    let expressions: Vec<String> = columns.iter().map(ColumnSpec::select_expression).collect();
    let query = format!("SELECT {} FROM `{}`", expressions.join(", "), target.table_name(table));
    let mut connection = connect_options(&target.endpoint, Some(&target.charset))
        .connect()
        .await
        .with_context(|| format!("veritabanına bağlanılamadı ({}); container ayakta mı?", target.describe()))?;
    let rows = sqlx::query(&query).fetch_all(&mut connection).await.with_context(|| format!("{} okunamadı", target.table_name(table)))?;

    let mut records = RecordsByVnum::new();
    for row in rows {
        let mut cells = Vec::with_capacity(columns.len());
        for (index, column) in columns.iter().enumerate() {
            let cell = match column.kind {
                ColumnKind::Integer => row.try_get::<Option<i64>, _>(index)?.map_or(CellValue::Null, CellValue::Integer),
                ColumnKind::Float => row.try_get::<Option<f64>, _>(index)?.map_or(CellValue::Null, CellValue::Float),
                ColumnKind::Text => row.try_get::<Option<Vec<u8>>, _>(index)?.map_or(CellValue::Null, CellValue::Text),
            };
            cells.push(cell);
        }
        let CellValue::Integer(vnum) = cells[0] else { bail!("{}: vnum okunamadı", target.table_name(table)) };
        records.insert(u32::try_from(vnum).with_context(|| format!("geçersiz vnum {vnum}"))?, cells);
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_is_read_without_exposing_the_password() {
        let directory = std::env::temp_dir().join(format!("hyunasf-tools-db-config-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join("db.conf");
        std::fs::write(&path, "SQL_PLAYER = \"mariadb srv1_player tester secret-value 3307\"\nLOCALE = \"latin1\"\nTABLE_POSTFIX = \"\"\n").unwrap();
        let target = DatabaseTarget::from_config(&path, "127.0.0.1", 3306).unwrap();
        assert_eq!(target.describe(), "tester@127.0.0.1:3306/srv1_player");
        assert!(!target.describe().contains("secret"));
        assert_eq!(target.table_name("item_proto"), "item_proto");

        std::fs::write(&path, "SQL_PLAYER = \"mariadb srv1_player tester secret-value\"\n").unwrap();
        let error = DatabaseTarget::from_config(&path, "127.0.0.1", 3306).err().unwrap();
        assert!(!format!("{error:#}").contains("secret"));
        std::fs::remove_dir_all(&directory).unwrap();
    }
}
