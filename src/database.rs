//! Explicit, one-shot database imports. Nothing in a Table remembers where the
//! rows came from, what query was run, or how the connection was authenticated.
use crate::locale::tr;
use crate::Table;
use std::{collections::HashSet, ffi::c_void, path::Path, ptr::null_mut};

type Handle = *mut c_void;
type Result<T> = std::result::Result<T, String>;
const MIB: usize = 1 << 20;
const MAX_COLS: usize = 512;
const MAX_ROWS: usize = crate::import::MAX_ROWS;
const MAX_CELLS: usize = crate::import::MAX_CELLS;
fn limit() -> &'static str {
    tr("Abfrage zu groß. Bitte auf 10 Millionen Zeilen, 512 Spalten, 40 Millionen Zellen und 512 MiB begrenzen.", "Query too large. Limit results to 10 million rows, 512 columns, 40 million cells and 512 MiB.")
}
fn invalid_query() -> &'static str {
    tr(
        "Bitte eine einzelne lesende SELECT-Abfrage ohne Kommentare eingeben.",
        "Enter one read-only SELECT query without comments.",
    )
}
fn text_error() -> &'static str {
    tr(
        "Der Wert ist kein gültiger Text. Bitte die Spalte in der Abfrage konvertieren.",
        "The value is not valid text. Convert this column in your query.",
    )
}

fn statement(sql: &str) -> Result<&str> {
    let sql = sql.trim();
    let sql = sql.strip_suffix(';').unwrap_or(sql).trim_end();
    if sql.is_empty() || sql.len() > 64 * 1024 || sql.contains('\0') {
        return Err(invalid_query().into());
    }
    Ok(sql)
}

struct Rows {
    table: Table,
    bytes: usize,
}

impl Rows {
    fn new(
        name: &str,
        count: usize,
        mut label: impl FnMut(usize) -> Result<String>,
    ) -> Result<Self> {
        if !(1..=MAX_COLS).contains(&count) {
            return Err(limit().into());
        }
        let mut used = HashSet::new();
        let mut columns = Vec::with_capacity(count);
        let mut bytes = 0;
        for i in 0..count {
            let raw = label(i)?;
            let base = if raw.trim().is_empty() {
                format!("{} {}", tr("Spalte", "Column"), i + 1)
            } else {
                raw.trim().to_owned()
            };
            let mut column = base.clone();
            let mut n = 2;
            while !used.insert(column.to_lowercase()) {
                column = format!("{base} ({n})");
                n += 1;
            }
            if column.len() > 4096 {
                return Err(tr(
                    "Spaltenname zu lang. Bitte in der Abfrage einen Alias verwenden.",
                    "Column name too long. Use an alias in your query.",
                )
                .into());
            }
            bytes += column.len();
            columns.push(column);
        }
        Ok(Self {
            table: Table {
                name: name.into(),
                columns,
                rows: Vec::new(),
            },
            bytes,
        })
    }

    fn push(&mut self, mut value: impl FnMut(usize) -> Result<String>) -> Result<()> {
        let n = self.table.rows.len() + 1;
        let width = self.table.columns.len();
        if n > MAX_ROWS || n * width > MAX_CELLS {
            return Err(limit().into());
        }
        let mut row = Vec::with_capacity(width);
        for col in 0..width {
            let cell = value(col)?;
            if cell.len() > MIB || cell.len() + self.bytes > 512 * MIB {
                return Err(limit().into());
            }
            self.bytes += cell.len();
            row.push(cell);
        }
        self.table.rows.push(row);
        Ok(())
    }
}

pub fn sqlite(path: &Path, sql: &str) -> Result<Table> {
    let path_name = path.to_str().ok_or(tr(
        "Bitte einen gültigen Dateipfad wählen.",
        "Choose a valid file path.",
    ))?;
    if !crate::model::local(path) || !path.is_file() {
        return Err(tr(
            "Bitte eine vorhandene lokale SQLite-Datei auswählen.",
            "Select an existing local SQLite file.",
        )
        .into());
    }
    local::read(path_name, statement(sql)?)
}

mod local {
    use super::*;
    use std::{
        ffi::{c_char, CStr, CString},
        ptr::null,
        time::Instant,
    };

    const SQLITE_ROW: i32 = 100;
    const SQLITE_DONE: i32 = 101;
    const SQLITE_OPEN_READONLY: i32 = 1;
    fn failure() -> &'static str {
        tr("SQLite-Abfrage fehlgeschlagen. Bitte Datei, Tabellennamen und SELECT-Anweisung prüfen.", "SQLite query failed. Check the file, table names and SELECT statement.")
    }
    type Authorizer = unsafe extern "system" fn(
        Handle,
        i32,
        *const c_char,
        *const c_char,
        *const c_char,
        *const c_char,
    ) -> i32;

    #[link(name = "winsqlite3")]
    extern "system" {
        fn sqlite3_open_v2(
            name: *const c_char,
            db: *mut Handle,
            flags: i32,
            vfs: *const c_char,
        ) -> i32;
        fn sqlite3_close(db: Handle) -> i32;
        fn sqlite3_limit(db: Handle, kind: i32, cap: i32) -> i32;
        fn sqlite3_set_authorizer(db: Handle, callback: Authorizer, arg: Handle) -> i32;
        fn sqlite3_progress_handler(
            db: Handle,
            ops: i32,
            callback: unsafe extern "system" fn(Handle) -> i32,
            arg: Handle,
        );
        fn sqlite3_prepare_v2(
            db: Handle,
            sql: *const c_char,
            bytes: i32,
            stmt: *mut Handle,
            tail: *mut *const c_char,
        ) -> i32;
        fn sqlite3_stmt_readonly(stmt: Handle) -> i32;
        fn sqlite3_finalize(stmt: Handle) -> i32;
        fn sqlite3_step(stmt: Handle) -> i32;
        fn sqlite3_column_count(stmt: Handle) -> i32;
        fn sqlite3_column_name(stmt: Handle, col: i32) -> *const c_char;
        fn sqlite3_column_text(stmt: Handle, col: i32) -> *const u8;
        fn sqlite3_column_bytes(stmt: Handle, col: i32) -> i32;
        fn sqlite3_column_type(stmt: Handle, col: i32) -> i32;
    }

    struct Database(Handle);
    impl Drop for Database {
        fn drop(&mut self) {
            unsafe { sqlite3_close(self.0) };
        }
    }
    struct Query(Handle);
    impl Drop for Query {
        fn drop(&mut self) {
            unsafe { sqlite3_finalize(self.0) };
        }
    }

    unsafe extern "system" fn authorize(
        _: Handle,
        action: i32,
        _: *const c_char,
        arg: *const c_char,
        _: *const c_char,
        _: *const c_char,
    ) -> i32 {
        // SQLite authorizer actions. In particular, ATTACH, PRAGMA, DDL and
        // changes to temporary tables are refused even on a read-only database.
        match action {
            20 | 21 | 33 => 0, // READ, SELECT, RECURSIVE
            31 if !arg.is_null() => {
                // FUNCTION
                let name = unsafe { CStr::from_ptr(arg) }.to_bytes();
                i32::from(name.eq_ignore_ascii_case(b"load_extension"))
            }
            _ => 1, // SQLITE_DENY
        }
    }

    unsafe extern "system" fn expired(arg: Handle) -> i32 {
        // read() keeps the Instant alive until the statement and DB are dropped.
        i32::from(unsafe { &*arg.cast::<Instant>() }.elapsed().as_secs() >= 30)
    }

    fn open(path: &str, flags: i32) -> Result<Database> {
        let path = CString::new(path).map_err(|_| failure())?;
        let mut db = null_mut();
        let status = unsafe { sqlite3_open_v2(path.as_ptr(), &mut db, flags, null()) };
        if db.is_null() {
            return Err(failure().into());
        }
        // sqlite3_open_v2 may return an owned handle even on errors.
        let db = Database(db);
        if status != 0 {
            return Err(tr(
                "SQLite-Datei konnte nicht geöffnet werden.",
                "Could not open the SQLite file.",
            )
            .into());
        }
        Ok(db)
    }

    fn prepare(db: &Database, sql: &str) -> Result<Query> {
        let sql = CString::new(sql).map_err(|_| invalid_query())?;
        let (mut stmt, mut tail) = (null_mut(), null());
        let status = unsafe { sqlite3_prepare_v2(db.0, sql.as_ptr(), -1, &mut stmt, &mut tail) };
        if status != 0 || stmt.is_null() {
            return Err(failure().into());
        }
        let stmt = Query(stmt);
        // tail points into the live, terminated CString above.
        if tail.is_null() || unsafe { *tail } != 0 {
            return Err(invalid_query().into());
        }
        Ok(stmt)
    }

    impl Query {
        fn label(&self, index: usize) -> Result<String> {
            let name = unsafe { sqlite3_column_name(self.0, index as i32) };
            if name.is_null() {
                return Err(failure().into());
            }
            unsafe { CStr::from_ptr(name) }
                .to_str()
                .map(str::to_owned)
                .map_err(|_| text_error().into())
        }

        fn value(&self, index: usize) -> Result<String> {
            let col = index as i32;
            match unsafe { sqlite3_column_type(self.0, col) } {
                5 => return Ok(String::new()),        // NULL
                4 => return Err(text_error().into()), // BLOB
                _ => {}
            }
            // Read the UTF-8 byte count AFTER conversion. Copy before the next
            // call to sqlite3_step. Lengths retain any embedded NULs.
            let data = unsafe { sqlite3_column_text(self.0, col) };
            if data.is_null() {
                return Err(failure().into());
            }
            let size = unsafe { sqlite3_column_bytes(self.0, col) } as usize;
            if size > MIB {
                return Err(limit().into());
            }
            let bytes = unsafe { std::slice::from_raw_parts(data, size) };
            std::str::from_utf8(bytes)
                .map(str::to_owned)
                .map_err(|_| text_error().into())
        }
    }

    pub(super) fn read(path: &str, sql: &str) -> Result<Table> {
        let start = Instant::now();
        let db = open(path, SQLITE_OPEN_READONLY)?;
        unsafe {
            sqlite3_limit(db.0, 0, 16 * MIB as i32); // SQLITE_LIMIT_LENGTH
            sqlite3_limit(db.0, 7, 0); // SQLITE_LIMIT_ATTACHED
            sqlite3_progress_handler(
                db.0,
                10_000,
                expired,
                std::ptr::from_ref(&start).cast_mut().cast(),
            );
            if sqlite3_set_authorizer(db.0, authorize, null_mut()) != 0 {
                return Err(failure().into());
            }
        }
        let stmt = prepare(&db, sql)?;
        if unsafe { sqlite3_stmt_readonly(stmt.0) } == 0 {
            return Err(invalid_query().into());
        }
        let columns = unsafe { sqlite3_column_count(stmt.0) };
        let mut result = Rows::new("SQLite", columns as usize, |col| stmt.label(col))?;
        loop {
            match unsafe { sqlite3_step(stmt.0) } {
                SQLITE_ROW => result.push(|col| stmt.value(col))?,
                SQLITE_DONE => return Ok(result.table),
                9 => {
                    return Err(tr(
                        "Zeitlimit der SQLite-Abfrage erreicht (30 Sekunden).",
                        "The SQLite query timed out after 30 seconds.",
                    )
                    .into())
                }
                _ => return Err(failure().into()),
            }
        }
    }

    #[cfg(test)]
    #[test]
    fn sqlite_utf8_projection_aggregate_and_read_only() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("März-{}.sqlite", std::process::id()));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::File::create_new(&path).unwrap();
        {
            // The test fixture is the only database opened for writing.
            let db = open(path.to_str().unwrap(), 6).unwrap();
            for statement in [
                "CREATE TABLE data(Ort TEXT, Wert INTEGER)",
                "INSERT INTO data VALUES ('Köln', 12), ('Köln', 4), ('Berlin', NULL)",
            ] {
                let stmt = prepare(&db, statement).unwrap();
                assert_eq!(unsafe { sqlite3_step(stmt.0) }, SQLITE_DONE);
            }
        }
        let old = std::fs::read(&path).unwrap();
        let out = sqlite(
            &path,
            "SELECT Ort, SUM(Wert) AS Wert, COUNT(*) AS wert FROM data GROUP BY Ort ORDER BY Ort;",
        )
        .unwrap();
        assert_eq!(out.columns, ["Ort", "Wert", "wert (2)"]);
        assert_eq!(out.rows[0], ["Berlin", "", "1"]);
        assert_eq!(out.rows[1], ["Köln", "16", "2"]);
        for invalid in [
            "UPDATE data SET Wert = 42",
            "SELECT 1; SELECT 2",
            "PRAGMA user_version=1",
            "CREATE TEMP TABLE found(x)",
            "SELECT x'FF'",
            "SELECT * FROM unknown_table",
            "SELECT 'x' AS too_big WHERE 1; DELETE FROM data",
        ] {
            assert!(sqlite(&path, invalid).is_err());
        }
        assert_eq!(std::fs::read(&path).unwrap(), old);
        std::fs::remove_file(&path).unwrap();
        assert!(sqlite(&path, "SELECT 1").is_err());
        assert!(!path.exists());
    }
}

pub fn odbc(conn: &str, sql: &str) -> Result<Table> {
    let sql = statement(sql)?;
    remote::validate_sql(sql)?;
    remote::validate_connection(conn)?;
    remote::read(conn, sql)
}

mod remote {
    use super::*;
    use std::{mem::size_of_val, ptr::null_mut};

    fn connection_error() -> &'static str {
        tr("Bitte einen ODBC-Verbindungstext mit DSN oder installiertem Treiber und einem Konto mit reinen Leserechten verwenden. Dateipfade, Protokollierung und Startbefehle sind nicht zulässig.", "Enter an ODBC connection string with a DSN or an installed driver and a read-only account. File paths, logging and startup commands are not supported.")
    }
    fn readonly_error() -> &'static str {
        tr("Der Treiber hat den angeforderten Lesezugriff nicht bestätigt. Bitte einen kompatiblen 64-Bit-ODBC-Treiber und ein Lesekonto verwenden.", "The driver did not confirm read-only access. Use a compatible 64-bit ODBC driver and a read-only account.")
    }
    const ENV: i16 = 1;
    const DBC: i16 = 2;
    const STMT: i16 = 3;
    const SQL_ACCESS_MODE: i32 = 101;
    const SQL_MODE_READ_ONLY: u32 = 1;
    const SQL_NO_DATA: i16 = 100;
    const SQL_NTS: i16 = -3;
    const SQL_C_WCHAR: i16 = -8;

    // This narrows the query UI to SELECT. It is not a permission boundary:
    // SELECT may call server functions. A read-only server account is required.
    pub(super) fn validate_sql(sql: &str) -> Result<()> {
        if sql.contains([';', '#', '{', '}', '\\']) || sql.contains("--") || sql.contains("/*") {
            return Err(invalid_query().into());
        }
        let mut words = sql
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|w| !w.is_empty());
        if !words
            .next()
            .is_some_and(|s| s.eq_ignore_ascii_case("SELECT"))
        {
            return Err(invalid_query().into());
        }
        for word in words {
            let word = word.to_ascii_uppercase();
            if word.starts_with("XP_")
                || matches!(
                    word.as_str(),
                    "INTO"
                        | "CALL"
                        | "EXEC"
                        | "EXECUTE"
                        | "UPDATE"
                        | "DELETE"
                        | "INSERT"
                        | "MERGE"
                        | "DROP"
                        | "ALTER"
                        | "CREATE"
                        | "TRUNCATE"
                        | "GRANT"
                        | "REVOKE"
                        | "BEGIN"
                        | "COMMIT"
                        | "ROLLBACK"
                        | "LOCK"
                        | "SET"
                        | "COPY"
                        | "BULK"
                        | "OPENQUERY"
                        | "OPENROWSET"
                        | "OPENDATASOURCE"
                        | "LOAD_FILE"
                        | "NEXTVAL"
                        | "SETVAL"
                        | "NEXT"
                        | "OUTFILE"
                        | "DUMPFILE"
                )
            {
                return Err(invalid_query().into());
            }
        }
        Ok(())
    }

    // Only settings needed for a direct, non-interactive connection are
    // forwarded. In particular no SAVEFILE, FILEDSN, tracing or startup SQL.
    pub(super) fn validate_connection(conn: &str) -> Result<()> {
        if conn.len() > 4096 || conn.chars().any(char::is_control) {
            return Err(connection_error().into());
        }
        let mut rest = conn.trim();
        let mut keys = HashSet::new();
        while !rest.is_empty() {
            let (key, tail) = rest.split_once('=').ok_or(connection_error())?;
            let key = key.trim().to_ascii_uppercase();
            let tail = tail.trim_start();
            let value;
            if let Some(braced) = tail.strip_prefix('{') {
                // In a braced password '}}' denotes one literal closing brace.
                let mut pos = 0;
                loop {
                    pos += braced[pos..].find('}').ok_or(connection_error())?;
                    if braced[pos + 1..].starts_with('}') {
                        pos += 2;
                    } else {
                        break;
                    }
                }
                value = &braced[..pos];
                rest = braced[pos + 1..].trim_start();
                if !rest.is_empty() {
                    rest = rest
                        .strip_prefix(';')
                        .ok_or(connection_error())?
                        .trim_start();
                }
            } else {
                let (v, r) = tail.split_once(';').unwrap_or((tail, ""));
                if v.contains(['{', '}']) {
                    return Err(connection_error().into());
                }
                value = v.trim();
                rest = r.trim_start();
            }
            match key.as_str() {
                "DRIVER" | "DSN" if !value.is_empty() && !value.contains(['/', '\\', ':', ';']) => {
                }
                "SERVER"
                | "SERVERNAME"
                | "HOST"
                | "PORT"
                | "DATABASE"
                | "DB"
                | "USER"
                | "USERNAME"
                | "USER ID"
                | "UID"
                | "PASSWORD"
                | "PWD"
                | "TRUSTED_CONNECTION"
                | "TRUSTSERVERCERTIFICATE"
                | "ENCRYPT"
                | "SSLMODE"
                | "SSL"
                | "CHARSET"
                | "AUTHENTICATION" => {}
                "APPLICATIONINTENT" if value.eq_ignore_ascii_case("ReadOnly") => {}
                "READONLY" if value == "1" || value.eq_ignore_ascii_case("yes") => {}
                _ => return Err(connection_error().into()),
            }
            if !keys.insert(key) {
                return Err(connection_error().into());
            }
        }
        if keys.contains("DRIVER") == keys.contains("DSN") {
            return Err(connection_error().into());
        }
        Ok(())
    }

    #[link(name = "odbc32")]
    extern "system" {
        fn SQLAllocHandle(kind: i16, input: Handle, out: *mut Handle) -> i16;
        fn SQLFreeHandle(kind: i16, h: Handle) -> i16;
        fn SQLDisconnect(h: Handle) -> i16;
        fn SQLSetEnvAttr(h: Handle, attr: i32, value: Handle, length: i32) -> i16;
        fn SQLSetConnectAttrW(h: Handle, attr: i32, value: Handle, length: i32) -> i16;
        fn SQLGetConnectAttrW(
            h: Handle,
            attr: i32,
            value: *mut u32,
            length: i32,
            size: *mut i32,
        ) -> i16;
        fn SQLDriverConnectW(
            h: Handle,
            window: Handle,
            conn: *const u16,
            len: i16,
            out: *mut u16,
            capacity: i16,
            written: *mut i16,
            completion: u16,
        ) -> i16;
        fn SQLSetStmtAttrW(h: Handle, attr: i32, value: Handle, length: i32) -> i16;
        fn SQLExecDirectW(h: Handle, query: *const u16, len: i32) -> i16;
        fn SQLNumResultCols(h: Handle, count: *mut i16) -> i16;
        fn SQLDescribeColW(
            h: Handle,
            col: u16,
            name: *mut u16,
            len: i16,
            written: *mut i16,
            datatype: *mut i16,
            size: *mut usize,
            decimal: *mut i16,
            nullable: *mut i16,
        ) -> i16;
        fn SQLFetch(h: Handle) -> i16;
        fn SQLGetData(
            h: Handle,
            col: u16,
            kind: i16,
            output: *mut u16,
            capacity: isize,
            length: *mut isize,
        ) -> i16;
        fn SQLGetDiagRecW(
            kind: i16,
            h: Handle,
            rec: i16,
            state: *mut u16,
            error: *mut i32,
            message: *mut u16,
            capacity: i16,
            written: *mut i16,
        ) -> i16;
    }

    struct Odbc {
        kind: i16,
        h: Handle,
        connected: bool,
    }

    impl Drop for Odbc {
        fn drop(&mut self) {
            unsafe {
                if self.connected {
                    SQLDisconnect(self.h);
                }
                SQLFreeHandle(self.kind, self.h);
            }
        }
    }

    impl Odbc {
        fn new(kind: i16, parent: Handle) -> Result<Self> {
            let mut h = null_mut();
            if !matches!(unsafe { SQLAllocHandle(kind, parent, &mut h) }, 0 | 1) || h.is_null() {
                return Err(tr(
                    "ODBC konnte nicht initialisiert werden.",
                    "Could not initialize ODBC.",
                )
                .into());
            }
            Ok(Self {
                kind,
                h,
                connected: false,
            })
        }

        // Driver diagnostic messages can contain server names, queries and
        // credentials. Request only the 5-character standardized state code.
        fn state(&self) -> String {
            let mut state = [0u16; 6];
            let rc = unsafe {
                SQLGetDiagRecW(
                    self.kind,
                    self.h,
                    1,
                    state.as_mut_ptr(),
                    null_mut(),
                    null_mut(),
                    0,
                    null_mut(),
                )
            };
            let code = String::from_utf16_lossy(&state[..5]);
            if matches!(rc, 0 | 1) && code.bytes().all(|b| b.is_ascii_alphanumeric()) {
                code
            } else {
                "HY000".into()
            }
        }

        fn check(&self, rc: i16) -> Result<()> {
            if matches!(rc, 0 | 1) {
                Ok(())
            } else {
                let hint = match self.kind {
                    DBC => tr(
                        "Bitte 64-Bit-Treiber, Server, Datenbank und Anmeldung prüfen.",
                        "Check the 64-bit driver, server, database and sign-in details.",
                    ),
                    STMT => tr(
                        "Bitte Abfrage, Spalten und Leserechte prüfen.",
                        "Check the query, columns and read permissions.",
                    ),
                    _ => tr(
                        "Bitte ODBC-Installation prüfen.",
                        "Check your ODBC installation.",
                    ),
                };
                Err(format!(
                    "{} ({}). {hint}",
                    tr("ODBC-Fehler", "ODBC error"),
                    self.state()
                ))
            }
        }

        fn optional_timeout(&self, rc: i16) -> Result<()> {
            // Some ODBC drivers (e.g. ACE) do not implement timeouts. This
            // exception is never used for SQL_ACCESS_MODE or for queries.
            if rc == -1 && matches!(self.state().as_str(), "HYC00" | "IM001" | "HY092") {
                return Ok(());
            }
            self.check(rc)
        }

        fn connect(&mut self, conn: &str) -> Result<()> {
            // Connect synchronously with SQL_DRIVER_NOPROMPT. No completed
            // connection string is requested and no Windows dialog is opened.
            unsafe {
                self.optional_timeout(SQLSetConnectAttrW(self.h, 103, 10usize as Handle, 0))?;
                self.check(SQLSetConnectAttrW(
                    self.h,
                    SQL_ACCESS_MODE,
                    SQL_MODE_READ_ONLY as usize as Handle,
                    0,
                ))?;
            }
            let mut connection: Vec<u16> = conn.encode_utf16().chain([0]).collect();
            let status = unsafe {
                SQLDriverConnectW(
                    self.h,
                    null_mut(),
                    connection.as_ptr(),
                    SQL_NTS,
                    null_mut(),
                    0,
                    null_mut(),
                    0,
                )
            };
            for unit in &mut connection {
                unsafe { std::ptr::write_volatile(unit, 0) };
            }
            self.check(status)?;
            self.connected = true;
            let mut mode = 0;
            let status =
                unsafe { SQLGetConnectAttrW(self.h, SQL_ACCESS_MODE, &mut mode, 4, null_mut()) };
            if !matches!(status, 0 | 1) || mode != SQL_MODE_READ_ONLY {
                return Err(readonly_error().into());
            }
            Ok(())
        }

        fn label(&self, index: usize) -> Result<String> {
            let mut name = [0u16; 4097];
            let mut len = 0;
            let mut datatype = 0;
            self.check(unsafe {
                SQLDescribeColW(
                    self.h,
                    index as u16 + 1,
                    name.as_mut_ptr(),
                    name.len() as i16,
                    &mut len,
                    &mut datatype,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            })?;
            if len < 0 || len as usize >= name.len() {
                return Err(limit().into());
            }
            if matches!(datatype, -4..=-2) {
                // SQL_LONGVARBINARY, SQL_VARBINARY, SQL_BINARY
                return Err(text_error().into());
            }
            String::from_utf16(&name[..len as usize]).map_err(|_| text_error().into())
        }

        fn value(&self, index: usize) -> Result<String> {
            let mut value = Vec::new();
            let mut buf = [0u16; 2048];
            loop {
                let mut bytes = 0isize;
                let rc = unsafe {
                    SQLGetData(
                        self.h,
                        index as u16 + 1,
                        SQL_C_WCHAR,
                        buf.as_mut_ptr(),
                        size_of_val(&buf) as isize,
                        &mut bytes,
                    )
                };
                self.check(rc)?;
                if bytes == -1 {
                    // SQL_NULL_DATA
                    return Ok(String::new());
                }
                // ODBC returns bytes, excluding the terminator. For long fields
                // the *remaining* length may be unknown (SQL_NO_TOTAL).
                let count = if rc == 1 && self.state() == "01004" {
                    let end = buf.iter().position(|&w| w == 0).ok_or(text_error())?;
                    if end == 0 || bytes > (2 * MIB) as isize {
                        return Err(limit().into());
                    }
                    end
                } else if rc == 0
                    && bytes >= 0
                    && bytes % 2 == 0
                    && (bytes as usize) < size_of_val(&buf)
                {
                    bytes as usize / 2
                } else {
                    return Err(text_error().into());
                };
                if value.len() + count > MIB {
                    return Err(limit().into());
                }
                value.extend_from_slice(&buf[..count]);
                if rc == 0 {
                    return String::from_utf16(&value).map_err(|_| text_error().into());
                }
            }
        }
    }

    pub(super) fn read(conn: &str, sql: &str) -> Result<Table> {
        // Locals are released in reverse order, statement before connection,
        // connection before environment. No handles leave this thread.
        let env = Odbc::new(ENV, null_mut())?;
        env.check(unsafe { SQLSetEnvAttr(env.h, 200, 3usize as Handle, 0) })?; // ODBC 3
        let mut db = Odbc::new(DBC, env.h)?;
        db.connect(conn)?;
        let stmt = Odbc::new(STMT, db.h)?;
        let query: Vec<u16> = sql.encode_utf16().chain([0]).collect();
        let mut width = 0;
        unsafe {
            stmt.optional_timeout(SQLSetStmtAttrW(stmt.h, 0, 30usize as Handle, 0))?;
            stmt.check(SQLExecDirectW(stmt.h, query.as_ptr(), SQL_NTS.into()))?;
            stmt.check(SQLNumResultCols(stmt.h, &mut width))?;
        }
        let mut result = Rows::new("ODBC", width as usize, |c| stmt.label(c))?;
        loop {
            let rc = unsafe { SQLFetch(stmt.h) };
            if rc == SQL_NO_DATA {
                return Ok(result.table);
            }
            stmt.check(rc)?;
            result.push(|c| stmt.value(c))?;
        }
    }

    #[cfg(test)]
    #[test]
    fn connection_and_query_validation_never_contacts_external_servers() {
        for conn in [
            "DRIVER={ODBC Driver 18 for SQL Server};Server=localhost;Trusted_Connection=Yes;Encrypt=Yes;",
            "Driver={PostgreSQL Unicode(x64)};Server=localhost;Port=5432;Database=db;Uid=reader;SSLmode=require",
            "Driver={MySQL ODBC 8.0 Unicode Driver};Server=localhost;Uid=reader;Pwd={hello;A}}B};",
            "DSN=Local test;UID=report",
        ] {
            validate_connection(conn).unwrap();
        }
        for conn in [
            "DSN=one;DSN=two",
            "DSN=;",
            "DSN=x;SaveFile=credentials.dsn",
            "DSN=x;Trace=1",
            "FileDSN=file",
            "DSN=x;PWD={secret};InitStmt=anything",
            "Driver={C:\\example.dll};",
            "DSN=x;UID=a\0b",
        ] {
            let err = validate_connection(conn).unwrap_err();
            assert!(!err.contains("secret"));
        }
        for query in [
            "select * from daten",
            "SELECT TOP 10 preis, name FROM produkte ORDER BY preis",
        ] {
            validate_sql(query).unwrap();
        }
        for query in [
            "",
            "DELETE FROM data",
            "select 1; select 2",
            "SELECT * INTO neuer FROM tab",
            "SELECT 1 /* test */",
            "SELECT x FOR UPDATE",
        ] {
            assert!(validate_sql(query).is_err());
        }
    }

    #[cfg(test)]
    #[test]
    #[ignore = "Requires the installed 64-bit Microsoft Excel ODBC driver (ACE)"]
    fn ace_local_xlsx_read_only() {
        // cargo test --locked --offline database::remote::ace_local_xlsx_read_only -- --ignored --exact
        // A local, unique fixture needs no DSN or connection to a database server.
        use std::{fs, path::PathBuf};
        struct Fixture(PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
            }
        }
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        fs::create_dir_all(&target).unwrap();
        let file = target.join(format!("ACE-{}.xlsx", std::process::id()));
        assert!(!file.exists());
        let fixture = Fixture(file);
        let table = Table {
            name: "Report".into(),
            columns: vec!["City".into(), "Value".into(), "Comment".into()],
            rows: vec![
                vec!["Köln".into(), "13.5".into(), "Z".repeat(6800)],
                vec!["München".into(), "57".into(), "bleibt lokal".into()],
            ],
        };
        crate::xlsx::export(&table, &fixture.0).unwrap();
        let original = fs::read(&fixture.0).unwrap();
        let path = fixture.0.to_str().unwrap();
        assert!(!path.contains([';', '{', '}']));
        // DBQ is confined to this test. Production connection strings use
        // a driver or preconfigured DSN and do not accept local DBQ files.
        let connection = format!(
            "DRIVER={{Microsoft Excel Driver (*.xls, *.xlsx, *.xlsm, *.xlsb)}};DBQ={path};READONLY=1;"
        );
        let sql = "SELECT [City], [Value], [Comment] FROM [Report$] ORDER BY [Value]";
        validate_sql(sql).unwrap();
        let result = read(&connection, sql).unwrap();
        assert_eq!(result.columns, table.columns);
        assert_eq!(result.rows.len(), table.rows.len());
        for (row, expected) in result.rows.iter().zip(&table.rows) {
            assert_eq!(row[0], expected[0]);
            // ACE may render a numeric cell as either "57" or "57.0".
            assert_eq!(
                row[1].parse::<f64>().unwrap(),
                expected[1].parse::<f64>().unwrap()
            );
            assert_eq!(row[2], expected[2]);
        }
        assert_eq!(fs::read(&fixture.0).unwrap(), original);
        fs::remove_file(&fixture.0).unwrap();
        assert!(!fixture.0.exists());
    }

    #[cfg(test)]
    #[test]
    fn local_driver_manager_returns_no_credentials_on_missing_driver() {
        // This driver is intentionally nonexistent. No DSN or address is used.
        let err = odbc(
            "DRIVER={InsightCraft-Missing-Driver-716bb5f7};PWD={private test marker}",
            "SELECT 1",
        )
        .unwrap_err();
        assert!(err.contains("ODBC"));
        assert!(!err.contains("private test marker"));
        assert!(!err.contains("716bb5f7"));
    }
}

#[cfg(test)]
#[test]
fn database_result_limits_and_row_atomicity() {
    assert!(Rows::new("x", MAX_COLS + 1, |_| Ok("x".into())).is_err());
    let mut result = Rows::new("x", 2, |_| Ok(String::new())).unwrap();
    assert_eq!(result.table.columns, ["Spalte 1", "Spalte 2"]);
    assert!(result.push(|_| Ok("a".repeat(MIB + 1))).is_err());
    result.bytes = 512 * MIB - 1;
    assert!(result.push(|_| Ok("a".to_owned())).is_err());
    assert!(result.table.rows.is_empty());
    assert!(statement(" \t").is_err());
    assert_eq!(statement(" SELECT 1; \r\n").unwrap(), "SELECT 1");
}
