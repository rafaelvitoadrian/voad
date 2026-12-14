mod read;

use crate::db::{editor, OracleBackend};
use crate::models::{
    AutoTraceStat, ColumnMeta, DataCompareResult, ExplainPlanNode, ExplainPlanResult,
    HealthCheckItem, HealthCheckRun, ObjectDetailResponse, ObjectDetailTab, QueryResult,
    SchemaCompareResult, SchemaDiffItem, SchemaObjectSummary, ScriptExecutionResult,
    ScriptStatementResult,
};
use crate::sql_engine::split_statements;
use anyhow::{anyhow, Result};
use async_trait::async_trait;
use chrono::Utc;
use regex::Regex;
use rusqlite::{types::ValueRef, Connection};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use uuid::Uuid;

struct SandboxSessionRow {
    sid: i64,
    serial: i64,
    username: String,
    status: String,
    osuser: String,
    machine: String,
    program: String,
    module: String,
    event: String,
    sql_id: String,
    current_sql: String,
    logon_time: String,
    last_call_et: i64,
    blocking_session: Option<i64>,
    trace_enabled: bool,
}

pub struct OracleSandbox {
    conn: Arc<Mutex<Connection>>,
    database_path: Option<std::path::PathBuf>,
    current_schema: Mutex<String>,
    read_only: bool,
    sessions: Mutex<Vec<SandboxSessionRow>>,
    invalid_recompiled: Mutex<bool>,
}

fn sqlite_val_to_json(v: ValueRef<'_>) -> serde_json::Value {
    match v {
        ValueRef::Null => serde_json::Value::Null,
        ValueRef::Integer(i) => serde_json::json!(i),
        ValueRef::Real(f) => serde_json::json!(f),
        ValueRef::Text(t) => serde_json::Value::String(String::from_utf8_lossy(t).to_string()),
        ValueRef::Blob(b) => serde_json::Value::String(format!("<BLOB {} bytes>", b.len())),
    }
}

fn col(name: &str, data_type: &str) -> ColumnMeta {
    ColumnMeta {
        name: name.into(),
        data_type: data_type.into(),
        nullable: true,
    }
}

impl OracleSandbox {
    pub fn open(user: &str, read_only: bool) -> Result<Self> {
        #[cfg(not(test))]
        let conn = {
            let dir = crate::paths::voad_data_dir();
            std::fs::create_dir_all(&dir)?;
            Connection::open(dir.join("sandbox.db"))?
        };
        #[cfg(test)]
        let conn = Connection::open_in_memory()?;
        Self::seed_schema(&conn)?;

        let schema = if user.trim().is_empty() {
            "HR".to_string()
        } else {
            user.trim().to_uppercase()
        };

        let sessions = vec![
            SandboxSessionRow {
                sid: 101,
                serial: 41203,
                username: schema.clone(),
                status: "ACTIVE".into(),
                osuser: "antigravity".into(),
                machine: "voad-workstation".into(),
                program: "voad.exe (Rust Toad IDE)".into(),
                module: "SQL Editor".into(),
                event: "SQL*Net message from client".into(),
                sql_id: "7g9k2m8x1p4qr".into(),
                current_sql: "SELECT e.employee_id, e.first_name, e.last_name, d.department_name, e.salary\n  FROM employees e\n  JOIN departments d ON e.department_id = d.department_id\n ORDER BY e.salary DESC".into(),
                logon_time: "2026-12-08 08:12:04".into(),
                last_call_et: 2,
                blocking_session: None,
                trace_enabled: false,
            },
            SandboxSessionRow {
                sid: 108,
                serial: 19844,
                username: "HR".into(),
                status: "ACTIVE".into(),
                osuser: "batch_svc".into(),
                machine: "app-srv-01.corp".into(),
                program: "JDBC Thin Client".into(),
                module: "PAYROLL_CALC".into(),
                event: "enq: TX - row lock contention".into(),
                sql_id: "3x8v9n1c5z2ab".into(),
                current_sql: "UPDATE employees SET salary = salary * 1.05 WHERE department_id = 60".into(),
                logon_time: "2026-12-08 07:45:19".into(),
                last_call_et: 742,
                blocking_session: Some(115),
                trace_enabled: false,
            },
            SandboxSessionRow {
                sid: 115,
                serial: 55102,
                username: "HR".into(),
                status: "INACTIVE".into(),
                osuser: "jdoe".into(),
                machine: "dev-laptop-14".into(),
                program: "Toad.exe".into(),
                module: "Schema Browser".into(),
                event: "SQL*Net message from client".into(),
                sql_id: "9p4w1q7m2n8kl".into(),
                current_sql: "SELECT * FROM employees WHERE department_id = 60 FOR UPDATE".into(),
                logon_time: "2026-12-08 07:30:00".into(),
                last_call_et: 890,
                blocking_session: None,
                trace_enabled: true,
            },
            SandboxSessionRow {
                sid: 124,
                serial: 30911,
                username: "SALES".into(),
                status: "ACTIVE".into(),
                osuser: "etl_runner".into(),
                machine: "etl-node-02.corp".into(),
                program: "python3@etl-node-02".into(),
                module: "DAILY_ORDER_SYNC".into(),
                event: "db file scattered read".into(),
                sql_id: "5m1t8r3w6y9cd".into(),
                current_sql: "SELECT c.customer_name, COUNT(o.order_id) AS orders, SUM(o.total_amount) AS revenue FROM orders o JOIN customers c ON o.customer_id = c.customer_id GROUP BY c.customer_name".into(),
                logon_time: "2026-12-08 08:01:33".into(),
                last_call_et: 48,
                blocking_session: None,
                trace_enabled: false,
            },
            SandboxSessionRow {
                sid: 132,
                serial: 8821,
                username: "SCOTT".into(),
                status: "INACTIVE".into(),
                osuser: "analyst".into(),
                machine: "bi-desktop-07".into(),
                program: "sqlplus@bi-desktop-07".into(),
                module: "SQL*Plus".into(),
                event: "SQL*Net message from client".into(),
                sql_id: "2k7j4h9f1d3sa".into(),
                current_sql: "SELECT e.ename, e.job, e.sal, d.dname FROM emp e JOIN dept d ON e.deptno = d.deptno".into(),
                logon_time: "2026-12-08 06:55:10".into(),
                last_call_et: 1520,
                blocking_session: None,
                trace_enabled: false,
            },
            SandboxSessionRow {
                sid: 145,
                serial: 60122,
                username: "SYS".into(),
                status: "ACTIVE".into(),
                osuser: "oracle".into(),
                machine: "oradb-prod-01".into(),
                program: "oracle@oradb-prod-01 (MMON)".into(),
                module: "MMON_SLAVE".into(),
                event: "rdbms ipc message".into(),
                sql_id: "0a1b2c3d4e5f6".into(),
                current_sql: "BEGIN DBMS_WORKLOAD_REPOSITORY.CREATE_SNAPSHOT(); END;".into(),
                logon_time: "2026-12-01 00:00:02".into(),
                last_call_et: 5,
                blocking_session: None,
                trace_enabled: false,
            },
        ];

        Ok(Self {
            database_path: conn.path().filter(|p| !p.is_empty()).map(Into::into),
            conn: Arc::new(Mutex::new(conn)),
            current_schema: Mutex::new(schema),
            read_only,
            sessions: Mutex::new(sessions),
            invalid_recompiled: Mutex::new(false),
        })
    }

    fn seed_schema(conn: &Connection) -> Result<()> {
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS REGIONS (
                REGION_ID INTEGER PRIMARY KEY,
                REGION_NAME TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS COUNTRIES (
                COUNTRY_ID TEXT PRIMARY KEY,
                COUNTRY_NAME TEXT NOT NULL,
                REGION_ID INTEGER REFERENCES REGIONS(REGION_ID)
            );
            CREATE TABLE IF NOT EXISTS LOCATIONS (
                LOCATION_ID INTEGER PRIMARY KEY,
                STREET_ADDRESS TEXT,
                POSTAL_CODE TEXT,
                CITY TEXT NOT NULL,
                STATE_PROVINCE TEXT,
                COUNTRY_ID TEXT REFERENCES COUNTRIES(COUNTRY_ID)
            );
            CREATE TABLE IF NOT EXISTS DEPARTMENTS (
                DEPARTMENT_ID INTEGER PRIMARY KEY,
                DEPARTMENT_NAME TEXT NOT NULL,
                MANAGER_ID INTEGER,
                LOCATION_ID INTEGER REFERENCES LOCATIONS(LOCATION_ID)
            );
            CREATE TABLE IF NOT EXISTS JOBS (
                JOB_ID TEXT PRIMARY KEY,
                JOB_TITLE TEXT NOT NULL,
                MIN_SALARY REAL,
                MAX_SALARY REAL
            );
            CREATE TABLE IF NOT EXISTS EMPLOYEES (
                EMPLOYEE_ID INTEGER PRIMARY KEY,
                FIRST_NAME TEXT,
                LAST_NAME TEXT NOT NULL,
                EMAIL TEXT UNIQUE NOT NULL,
                PHONE_NUMBER TEXT,
                HIRE_DATE TEXT NOT NULL,
                JOB_ID TEXT NOT NULL REFERENCES JOBS(JOB_ID),
                SALARY REAL,
                COMMISSION_PCT REAL,
                MANAGER_ID INTEGER,
                DEPARTMENT_ID INTEGER REFERENCES DEPARTMENTS(DEPARTMENT_ID)
            );
            CREATE TABLE IF NOT EXISTS JOB_HISTORY (
                EMPLOYEE_ID INTEGER NOT NULL,
                START_DATE TEXT NOT NULL,
                END_DATE TEXT NOT NULL,
                JOB_ID TEXT NOT NULL,
                DEPARTMENT_ID INTEGER,
                PRIMARY KEY (EMPLOYEE_ID, START_DATE)
            );
            CREATE INDEX IF NOT EXISTS IDX_EMP_DEPT ON EMPLOYEES(DEPARTMENT_ID);
            CREATE INDEX IF NOT EXISTS IDX_EMP_JOB ON EMPLOYEES(JOB_ID);
            CREATE INDEX IF NOT EXISTS IDX_EMP_NAME ON EMPLOYEES(LAST_NAME, FIRST_NAME);
            CREATE INDEX IF NOT EXISTS IDX_DEPT_LOC ON DEPARTMENTS(LOCATION_ID);

            CREATE VIEW IF NOT EXISTS EMP_DETAILS_VIEW AS
            SELECT e.EMPLOYEE_ID, e.FIRST_NAME, e.LAST_NAME, e.EMAIL, e.SALARY,
                   j.JOB_TITLE, d.DEPARTMENT_NAME, l.CITY, c.COUNTRY_NAME, r.REGION_NAME
            FROM EMPLOYEES e
            JOIN JOBS j ON e.JOB_ID = j.JOB_ID
            LEFT JOIN DEPARTMENTS d ON e.DEPARTMENT_ID = d.DEPARTMENT_ID
            LEFT JOIN LOCATIONS l ON d.LOCATION_ID = l.LOCATION_ID
            LEFT JOIN COUNTRIES c ON l.COUNTRY_ID = c.COUNTRY_ID
            LEFT JOIN REGIONS r ON c.REGION_ID = r.REGION_ID;

            CREATE VIEW IF NOT EXISTS DEPT_SUMMARY_VIEW AS
            SELECT d.DEPARTMENT_ID, d.DEPARTMENT_NAME,
                   COUNT(e.EMPLOYEE_ID) AS EMP_COUNT,
                   ROUND(AVG(e.SALARY), 2) AS AVG_SALARY,
                   SUM(e.SALARY) AS TOTAL_PAYROLL
            FROM DEPARTMENTS d
            LEFT JOIN EMPLOYEES e ON d.DEPARTMENT_ID = e.DEPARTMENT_ID
            GROUP BY d.DEPARTMENT_ID, d.DEPARTMENT_NAME;

            -- SCOTT Schema tables
            CREATE TABLE IF NOT EXISTS DEPT (
                DEPTNO INTEGER PRIMARY KEY,
                DNAME TEXT NOT NULL,
                LOC TEXT
            );
            CREATE TABLE IF NOT EXISTS EMP (
                EMPNO INTEGER PRIMARY KEY,
                ENAME TEXT NOT NULL,
                JOB TEXT,
                MGR INTEGER,
                HIREDATE TEXT,
                SAL REAL,
                COMM REAL,
                DEPTNO INTEGER REFERENCES DEPT(DEPTNO)
            );
            CREATE TABLE IF NOT EXISTS SALGRADE (
                GRADE INTEGER PRIMARY KEY,
                LOSAL REAL,
                HISAL REAL
            );
            CREATE TABLE IF NOT EXISTS BONUS (
                ENAME TEXT,
                JOB TEXT,
                SAL REAL,
                COMM REAL
            );
            CREATE VIEW IF NOT EXISTS V_EMP_DEPT AS
            SELECT e.EMPNO, e.ENAME, e.JOB, e.SAL, d.DNAME, d.LOC
            FROM EMP e JOIN DEPT d ON e.DEPTNO = d.DEPTNO;

            -- SALES Schema tables
            CREATE TABLE IF NOT EXISTS CUSTOMERS (
                CUSTOMER_ID INTEGER PRIMARY KEY,
                CUSTOMER_NAME TEXT NOT NULL,
                TIER TEXT NOT NULL,
                COUNTRY TEXT NOT NULL,
                CREDIT_LIMIT REAL NOT NULL
            );
            CREATE TABLE IF NOT EXISTS PRODUCTS (
                PRODUCT_ID INTEGER PRIMARY KEY,
                SKU TEXT UNIQUE NOT NULL,
                PRODUCT_NAME TEXT NOT NULL,
                CATEGORY TEXT NOT NULL,
                UNIT_PRICE REAL NOT NULL,
                STOCK_QTY INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS ORDERS (
                ORDER_ID INTEGER PRIMARY KEY,
                CUSTOMER_ID INTEGER NOT NULL REFERENCES CUSTOMERS(CUSTOMER_ID),
                ORDER_DATE TEXT NOT NULL,
                STATUS TEXT NOT NULL,
                TOTAL_AMOUNT REAL NOT NULL
            );
            CREATE TABLE IF NOT EXISTS ORDER_ITEMS (
                ORDER_ID INTEGER NOT NULL REFERENCES ORDERS(ORDER_ID),
                LINE_NO INTEGER NOT NULL,
                PRODUCT_ID INTEGER NOT NULL REFERENCES PRODUCTS(PRODUCT_ID),
                QUANTITY INTEGER NOT NULL,
                UNIT_PRICE REAL NOT NULL,
                PRIMARY KEY (ORDER_ID, LINE_NO)
            );

            -- Oracle-compatible metadata helper table
            CREATE TABLE IF NOT EXISTS DUAL (DUMMY TEXT);
            "#,
        )?;

        let dual_cnt: i64 = conn.query_row("SELECT COUNT(*) FROM DUAL", [], |r| r.get(0))?;
        if dual_cnt == 0 {
            conn.execute("INSERT INTO DUAL VALUES ('X')", [])?;
        }

        let emp_cnt: i64 = conn.query_row("SELECT COUNT(*) FROM EMPLOYEES", [], |r| r.get(0))?;
        if emp_cnt == 0 {
            conn.execute_batch(
                r#"
                INSERT INTO REGIONS VALUES (1,'Europe'),(2,'Americas'),(3,'Asia'),(4,'Middle East and Africa');
                INSERT INTO COUNTRIES VALUES ('US','United States of America',2),('UK','United Kingdom',1),('ID','Indonesia',3),('JP','Japan',3),('DE','Germany',1);
                INSERT INTO LOCATIONS VALUES
                  (1400,'2014 Jabberwocky Rd','26192','Southlake','Texas','US'),
                  (1700,'2004 Charade Rd','98199','Seattle','Washington','US'),
                  (2400,'8204 Arthur St','EC1','London','Greater London','UK'),
                  (3100,'Jl. Jend. Sudirman Kav 52','12190','Jakarta','DKI Jakarta','ID'),
                  (3200,'2017 Shinjuku-ku','1689','Tokyo','Tokyo Prefecture','JP');
                INSERT INTO DEPARTMENTS VALUES
                  (10,'Administration',200,1700),
                  (20,'Marketing',201,1700),
                  (30,'Purchasing',114,1700),
                  (50,'Shipping',121,1400),
                  (60,'IT Engineering',103,3100),
                  (80,'Sales',145,2400),
                  (90,'Executive',100,1700),
                  (100,'Finance',108,3200);
                INSERT INTO JOBS VALUES
                  ('AD_PRES','President',20080,40000),
                  ('AD_VP','Administration Vice President',15000,30000),
                  ('IT_PROG','Systems / Rust Engineer',6000,18000),
                  ('FI_MGR','Finance Manager',8200,16000),
                  ('FI_ACCOUNT','Accountant',4200,9000),
                  ('SA_MAN','Sales Manager',10000,20080),
                  ('SA_REP','Sales Representative',6000,12008),
                  ('MK_MAN','Marketing Manager',9000,15000),
                  ('PU_MAN','Purchasing Manager',8000,15000),
                  ('ST_MAN','Stock Manager',5500,8500);
                INSERT INTO EMPLOYEES VALUES
                  (100,'Steven','King','SKING','515.123.4567','2015-06-17','AD_PRES',24000,NULL,NULL,90),
                  (101,'Neena','Kochhar','NKOCHHAR','515.123.4568','2016-09-21','AD_VP',17000,NULL,100,90),
                  (102,'Lex','De Haan','LDEHAAN','515.123.4569','2017-01-13','AD_VP',17000,NULL,100,90),
                  (103,'Alexander','Hunold','AHUNOLD','590.423.4567','2018-01-03','IT_PROG',14500,NULL,102,60),
                  (104,'Bruce','Ernst','BERNST','590.423.4568','2019-05-21','IT_PROG',11200,NULL,103,60),
                  (105,'David','Austin','DAUSTIN','590.423.4569','2020-06-25','IT_PROG',9800,NULL,103,60),
                  (106,'Valli','Pataballa','VPATABAL','590.423.4560','2021-02-05','IT_PROG',9400,NULL,103,60),
                  (107,'Diana','Lorentz','DLORENTZ','590.423.5567','2022-02-07','IT_PROG',8600,NULL,103,60),
                  (108,'Nancy','Greenberg','NGREENBE','515.124.4569','2017-08-17','FI_MGR',12800,NULL,101,100),
                  (109,'Daniel','Faviet','DFAVIET','515.124.4169','2018-08-16','FI_ACCOUNT',9000,NULL,108,100),
                  (114,'Den','Raphaely','DRAPHEAL','515.127.4561','2018-12-07','PU_MAN',11000,NULL,100,30),
                  (121,'Adam','Fripp','AFRIPP','650.123.2234','2019-04-10','ST_MAN',8200,NULL,100,50),
                  (145,'John','Russell','JRUSSEL','011.44.1344','2017-10-01','SA_MAN',14000,0.4,100,80),
                  (146,'Karen','Partners','KPARTNER','011.44.1345','2018-01-05','SA_MAN',13500,0.3,100,80),
                  (150,'Peter','Tucker','PTUCKER','011.44.1346','2020-01-30','SA_REP',10000,0.3,145,80),
                  (200,'Jennifer','Whalen','JWHALEN','515.123.4444','2016-09-17','AD_VP',15200,NULL,101,10),
                  (201,'Michael','Hartstein','MHARTSTE','515.123.5555','2018-02-17','MK_MAN',13000,NULL,100,20);
                INSERT INTO JOB_HISTORY VALUES
                  (102,'2015-01-13','2016-12-31','IT_PROG',60),
                  (101,'2014-09-21','2016-09-20','FI_ACCOUNT',100),
                  (200,'2014-07-01','2016-09-16','FI_MGR',100);

                INSERT INTO DEPT VALUES (10,'ACCOUNTING','NEW YORK'),(20,'RESEARCH','DALLAS'),(30,'SALES','CHICAGO'),(40,'OPERATIONS','BOSTON');
                INSERT INTO EMP VALUES
                  (7369,'SMITH','CLERK',7902,'2018-12-17',800,NULL,20),
                  (7499,'ALLEN','SALESMAN',7698,'2019-02-20',1600,300,30),
                  (7521,'WARD','SALESMAN',7698,'2019-02-22',1250,500,30),
                  (7566,'JONES','MANAGER',7839,'2019-04-02',2975,NULL,20),
                  (7698,'BLAKE','MANAGER',7839,'2019-05-01',2850,NULL,30),
                  (7782,'CLARK','MANAGER',7839,'2019-06-09',2450,NULL,10),
                  (7788,'SCOTT','ANALYST',7566,'2020-04-19',3000,NULL,20),
                  (7839,'KING','PRESIDENT',NULL,'2017-11-17',5000,NULL,10),
                  (7844,'TURNER','SALESMAN',7698,'2019-09-08',1500,0,30),
                  (7902,'FORD','ANALYST',7566,'2019-12-03',3000,NULL,20);
                INSERT INTO SALGRADE VALUES (1,700,1200),(2,1201,1400),(3,1401,2000),(4,2001,3000),(5,3001,9999);

                INSERT INTO CUSTOMERS VALUES
                  (1001,'Nusantara Cloud Systems','ENTERPRISE','Indonesia',250000),
                  (1002,'Pacific FinTech Corp','ENTERPRISE','Singapore',500000),
                  (1003,'Alpine Analytics GmbH','MIDMARKET','Germany',150000),
                  (1004,'Sakura Robotics KK','ENTERPRISE','Japan',400000);
                INSERT INTO PRODUCTS VALUES
                  (501,'ORCL-EE-19','Database Enterprise License','Software',47500,100),
                  (502,'VOAD-PRO-01','Voad Rust IDE Subscription','Tools',499,999),
                  (503,'EXA-X10M','Exadata Storage Node','Hardware',125000,12),
                  (504,'OBS-AGENT','Telemetry Collector License','Software',2400,500);
                INSERT INTO ORDERS VALUES
                  (9001,1001,'2026-11-05','COMPLETED',52490),
                  (9002,1002,'2026-11-18','COMPLETED',129990),
                  (9003,1003,'2026-12-01','PROCESSING',4800),
                  (9004,1004,'2026-12-06','COMPLETED',95000);
                INSERT INTO ORDER_ITEMS VALUES
                  (9001,1,501,1,47500),(9001,2,502,10,499),
                  (9002,1,503,1,125000),(9002,2,502,10,499),
                  (9003,1,504,2,2400),
                  (9004,1,501,2,47500);
                "#,
            )?;
        }
        Ok(())
    }

    fn schema_tables(schema: &str) -> Vec<&'static str> {
        match schema.to_uppercase().as_str() {
            "HR" => vec!["COUNTRIES", "DEPARTMENTS", "EMPLOYEES", "JOBS", "JOB_HISTORY", "LOCATIONS", "REGIONS"],
            "SCOTT" => vec!["BONUS", "DEPT", "EMP", "SALGRADE"],
            "SALES" => vec!["CUSTOMERS", "ORDERS", "ORDER_ITEMS", "PRODUCTS"],
            "SYS" => vec!["DUAL"],
            _ => vec!["COUNTRIES", "DEPARTMENTS", "EMPLOYEES", "JOBS", "JOB_HISTORY", "LOCATIONS", "REGIONS"],
        }
    }

    /// Translates common Oracle SQL idioms into SQLite-executable equivalents for the sandbox.
    fn translate_oracle_sql(sql: &str) -> String {
        let mut s = sql.trim().trim_end_matches(';').trim().to_string();
        // Strip HR. / SCOTT. / SALES. / SYS. schema prefixes
        let re_schema =
            Regex::new(r#"(?i)(?:"(?:HR|SCOTT|SALES|SYS)"|\b(?:HR|SCOTT|SALES|SYS))\."#).unwrap();
        s = re_schema.replace_all(&s, "").to_string();
        // SYSDATE -> CURRENT_TIMESTAMP
        let re_sysdate = Regex::new(r"(?i)\bSYSDATE\b").unwrap();
        s = re_sysdate.replace_all(&s, "CURRENT_TIMESTAMP").to_string();
        // NVL( -> COALESCE(
        let re_nvl = Regex::new(r"(?i)\bNVL\s*\(").unwrap();
        s = re_nvl.replace_all(&s, "COALESCE(").to_string();
        // FETCH FIRST N ROWS ONLY -> LIMIT N
        let re_fetch = Regex::new(r"(?i)FETCH\s+FIRST\s+(\d+)\s+ROWS?\s+ONLY").unwrap();
        s = re_fetch.replace_all(&s, "LIMIT $1").to_string();
        // WHERE ROWNUM <= N -> LIMIT N (simple form)
        let re_rownum = Regex::new(r"(?i)\bWHERE\s+ROWNUM\s*<=\s*(\d+)").unwrap();
        s = re_rownum.replace_all(&s, "LIMIT $1").to_string();
        let re_and_rownum = Regex::new(r"(?i)\bAND\s+ROWNUM\s*<=\s*(\d+)").unwrap();
        if let Some(cap) = re_and_rownum.captures(&s) {
            let lim = cap[1].to_string();
            s = re_and_rownum.replace(&s, "").to_string();
            s.push_str(&format!(" LIMIT {}", lim));
        }
        // Oracle VARCHAR2 / NUMBER types in CREATE TABLE
        let re_v2 = Regex::new(r"(?i)\bVARCHAR2\s*\(\d+\)").unwrap();
        s = re_v2.replace_all(&s, "TEXT").to_string();
        let re_num = Regex::new(r"(?i)\bNUMBER(?:\s*\(\d+(?:\s*,\s*\d+)?\))?").unwrap();
        s = re_num.replace_all(&s, "REAL").to_string();
        s
    }

    fn execute_plsql_sandbox(&self, sql: &str) -> Result<QueryResult> {
        let start = Instant::now();
        let mut dbms_out = Vec::new();
        let re_put = Regex::new(r"(?i)DBMS_OUTPUT\.PUT_LINE\s*\(([^)]+)\)").unwrap();
        for cap in re_put.captures_iter(sql) {
            let expr = cap[1].trim();
            let cleaned = expr.trim_matches('\'').replace("''", "'");
            dbms_out.push(cleaned);
        }
        if dbms_out.is_empty() {
            dbms_out.push("PL/SQL procedure successfully completed.".into());
        }
        let elapsed = start.elapsed().as_millis() as u64;
        Ok(QueryResult {
            columns: Vec::new(),
            rows: Vec::new(),
            rows_affected: 0,
            elapsed_ms: elapsed,
            statement_type: "PL/SQL".into(),
            message: format!("PL/SQL procedure successfully completed in {} ms", elapsed),
            dbms_output: dbms_out,
            auto_trace: vec![
                AutoTraceStat { name: "recursive calls".into(), value: 3 },
                AutoTraceStat { name: "db block gets".into(), value: 0 },
                AutoTraceStat { name: "consistent gets".into(), value: 4 },
                AutoTraceStat { name: "physical reads".into(), value: 0 },
                AutoTraceStat { name: "SQL*Net roundtrips to/from client".into(), value: 1 },
            ],
            warnings: Vec::new(),
            editable_table: None,
        })
    }

    fn select_trace(cnt: usize) -> Vec<AutoTraceStat> {
        vec![
            AutoTraceStat {
                name: "recursive calls".into(),
                value: 0,
            },
            AutoTraceStat {
                name: "db block gets".into(),
                value: 0,
            },
            AutoTraceStat {
                name: "consistent gets".into(),
                value: (cnt as i64 / 4).max(2),
            },
            AutoTraceStat {
                name: "physical reads".into(),
                value: 0,
            },
            AutoTraceStat {
                name: "redo size".into(),
                value: 0,
            },
            AutoTraceStat {
                name: "bytes sent via SQL*Net to client".into(),
                value: (cnt as i64 * 148).max(256),
            },
            AutoTraceStat {
                name: "SQL*Net roundtrips to/from client".into(),
                value: 2,
            },
            AutoTraceStat {
                name: "rows processed".into(),
                value: cnt as i64,
            },
        ]
    }

    fn run_sqlite_select(conn: &Connection, sql: &str, max_rows: usize) -> Result<(Vec<ColumnMeta>, Vec<Vec<serde_json::Value>>)> {
        let mut stmt = conn.prepare(sql)?;
        let col_count = stmt.column_count();
        let mut columns = Vec::with_capacity(col_count);
        for i in 0..col_count {
            let name = stmt.column_name(i).unwrap_or("COL").to_string();
            columns.push(ColumnMeta {
                name,
                data_type: "ORACLE_VALUE".into(),
                nullable: true,
            });
        }
        let mut rows = Vec::new();
        let mut qrows = stmt.query([])?;
        while let Some(r) = qrows.next()? {
            if rows.len() >= max_rows {
                break;
            }
            let mut vals = Vec::with_capacity(col_count);
            for i in 0..col_count {
                vals.push(sqlite_val_to_json(r.get_ref(i)?));
            }
            rows.push(vals);
        }
        Ok((columns, rows))
    }

    fn detect_editable_table(sql: &str) -> Option<String> {
        let re = Regex::new(r"(?i)^\s*SELECT\s+\*\s+FROM\s+(?:[A-Za-z0-9_]+\.)?([A-Za-z0-9_]+)\s*(?:WHERE|ORDER|LIMIT|$)").ok()?;
        re.captures(sql).map(|c| c[1].to_uppercase())
    }

    fn catalog_objects(&self, schema: &str) -> Vec<(String, String, String, String)> {
        // (object_type, name, status, extra)
        let s = schema.to_uppercase();
        let recompiled = *self.invalid_recompiled.lock().unwrap();
        let inv_status = if recompiled { "VALID" } else { "INVALID" };
        let mut out = Vec::new();

        // Dynamically include any user-created SQLite tables too
        let mut tables: Vec<String> = Self::schema_tables(&s).into_iter().map(|x| x.to_string()).collect();
        if let Ok(conn) = self.conn.lock() {
            if let Ok(mut st) = conn.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'") {
                if let Ok(iter) = st.query_map([], |r| r.get::<_, String>(0)) {
                    let known_other: Vec<&str> = ["COUNTRIES","DEPARTMENTS","EMPLOYEES","JOBS","JOB_HISTORY","LOCATIONS","REGIONS","BONUS","DEPT","EMP","SALGRADE","CUSTOMERS","ORDERS","ORDER_ITEMS","PRODUCTS","DUAL"].to_vec();
                    for name in iter.flatten() {
                        let up = name.to_uppercase();
                        if !known_other.contains(&up.as_str()) && !tables.contains(&up) {
                            tables.push(up);
                        }
                    }
                }
            }
        }
        tables.sort();
        for t in tables {
            out.push(("TABLE".into(), t, "VALID".into(), "USERS".into()));
        }

        match s.as_str() {
            "HR" => {
                out.push(("VIEW".into(), "EMP_DETAILS_VIEW".into(), "VALID".into(), "10 cols".into()));
                out.push(("VIEW".into(), "DEPT_SUMMARY_VIEW".into(), "VALID".into(), "5 cols".into()));
                out.push(("INDEX".into(), "PK_EMPLOYEES".into(), "VALID".into(), "UNIQUE (EMPLOYEES)".into()));
                out.push(("INDEX".into(), "IDX_EMP_DEPT".into(), "VALID".into(), "NONUNIQUE (EMPLOYEES)".into()));
                out.push(("INDEX".into(), "IDX_EMP_JOB".into(), "VALID".into(), "NONUNIQUE (EMPLOYEES)".into()));
                out.push(("INDEX".into(), "IDX_EMP_NAME".into(), "VALID".into(), "NONUNIQUE (EMPLOYEES)".into()));
                out.push(("INDEX".into(), "IDX_DEPT_LOC".into(), "VALID".into(), "NONUNIQUE (DEPARTMENTS)".into()));
                out.push(("PROCEDURE".into(), "ADD_JOB_HISTORY".into(), "VALID".into(), "PL/SQL".into()));
                out.push(("PROCEDURE".into(), "GIVE_DEPARTMENT_RAISE".into(), "VALID".into(), "PL/SQL".into()));
                out.push(("PROCEDURE".into(), "SYNC_LEGACY_AUDIT".into(), inv_status.into(), "PL/SQL".into()));
                out.push(("FUNCTION".into(), "GET_ANNUAL_SALARY".into(), "VALID".into(), "RETURN NUMBER".into()));
                out.push(("FUNCTION".into(), "CALC_INCOME_TAX".into(), "VALID".into(), "RETURN NUMBER".into()));
                out.push(("PACKAGE".into(), "PKG_HR_PAYROLL".into(), "VALID".into(), "SPEC + BODY".into()));
                out.push(("PACKAGE".into(), "PKG_EMP_ANALYTICS".into(), "VALID".into(), "SPEC + BODY".into()));
                out.push(("TRIGGER".into(), "TRG_EMP_AUDIT".into(), "VALID".into(), "BEFORE INSERT OR UPDATE ON EMPLOYEES".into()));
                out.push(("TRIGGER".into(), "UPDATE_JOB_HISTORY".into(), "VALID".into(), "AFTER UPDATE ON EMPLOYEES".into()));
                out.push(("SEQUENCE".into(), "EMPLOYEES_SEQ".into(), "VALID".into(), "NEXT=210".into()));
                out.push(("SEQUENCE".into(), "DEPARTMENTS_SEQ".into(), "VALID".into(), "NEXT=280".into()));
                out.push(("SEQUENCE".into(), "LOCATIONS_SEQ".into(), "VALID".into(), "NEXT=3300".into()));
                out.push(("SYNONYM".into(), "EMP".into(), "VALID".into(), "-> HR.EMPLOYEES".into()));
                out.push(("MATERIALIZED VIEW".into(), "MV_DEPT_PAYROLL".into(), "VALID".into(), "REFRESH ON DEMAND".into()));
                out.push(("TYPE".into(), "T_EMPLOYEE_REC".into(), "VALID".into(), "OBJECT TYPE".into()));
                out.push(("CONSTRAINT".into(), "PK_EMPLOYEES".into(), "VALID".into(), "PRIMARY KEY".into()));
                out.push(("CONSTRAINT".into(), "FK_EMP_DEPT".into(), "VALID".into(), "FOREIGN KEY".into()));
                out.push(("CONSTRAINT".into(), "CHK_EMP_SALARY".into(), "VALID".into(), "CHECK (SALARY > 0)".into()));
                out.push(("DB LINK".into(), "FINANCE_PROD_LINK".into(), "VALID".into(), "db-prod.example.com".into()));
                out.push(("DIRECTORY".into(), "DATA_PUMP_DIR".into(), "VALID".into(), "/u01/app/oracle/dpdump".into()));
                out.push(("SCHEDULER JOB".into(), "JOB_NIGHTLY_PAYROLL_MV".into(), "VALID".into(), "DAILY 02:00".into()));
                out.push(("QUEUE".into(), "AQ_HR_EVENTS".into(), "VALID".into(), "NORMAL_QUEUE".into()));
                out.push(("QUEUE TABLE".into(), "QT_HR_EVENTS".into(), "VALID".into(), "MULTIPLE CONSUMERS".into()));
                out.push(("PACKAGE BODY".into(), "PKG_HR_PAYROLL".into(), "VALID".into(), "BODY".into()));
                out.push(("TYPE BODY".into(), "T_EMPLOYEE_REC".into(), "VALID".into(), "BODY".into()));
                out.push(("MVIEW LOG".into(), "MLOG$_EMPLOYEES".into(), "VALID".into(), "ROWID + SEQUENCE".into()));
                out.push(("CLUSTER".into(), "CLU_DEPT_EMP".into(), "VALID".into(), "INDEX CLUSTER".into()));
                out.push(("CONTEXT".into(), "CTX_HR_SECURITY".into(), "VALID".into(), "PKG_HR_PAYROLL".into()));
                out.push(("CREDENTIAL".into(), "CRED_CLOUD_BACKUP".into(), "VALID".into(), "OBJ_STORE".into()));
                out.push(("DIMENSION".into(), "DIM_ORG_TIME".into(), "VALID".into(), "3 HIERARCHIES".into()));
                out.push(("EDITION".into(), "ORA$BASE".into(), "VALID".into(), "DEFAULT EDITION".into()));
                out.push(("FLASHBACK ARCHIVE".into(), "FBA_HR_7YR".into(), "VALID".into(), "RETENTION 7 YEAR".into()));
                out.push(("JAVA SOURCE".into(), "HRJsonFormatter".into(), "VALID".into(), "JDK 11".into()));
                out.push(("LIBRARY".into(), "LIB_CRYPTO_EXT".into(), "VALID".into(), "DYNAMIC".into()));
                out.push(("POLICY".into(), "VPD_DEPT_ISOLATION".into(), "VALID".into(), "RLS ENABLED".into()));
                out.push(("POLICY GROUP".into(), "SYS_DEFAULT".into(), "VALID".into(), "DEFAULT GROUP".into()));
                out.push(("AUDIT POLICY".into(), "AUD_HR_SENSITIVE".into(), "VALID".into(), "UNIFIED".into()));
                out.push(("UNIFIED AUDIT POLICY".into(), "ORA_SECURECONFIG".into(), "VALID".into(), "ENABLED".into()));
                out.push(("REDACTION POLICY".into(), "REDACT_EMP_SALARY".into(), "VALID".into(), "FULL / PARTIAL".into()));
                out.push(("REFRESH GROUP".into(), "RG_HR_REPORTING".into(), "VALID".into(), "HOURLY".into()));
                out.push(("RESOURCE PLAN".into(), "DEFAULT_PLAN".into(), "VALID".into(), "ACTIVE".into()));
                out.push(("RESOURCE CONSUMER GROUP".into(), "OLTP_HIGH_PRIORITY".into(), "VALID".into(), "CPU 70%".into()));
                out.push(("CDB RESOURCE PLAN".into(), "DEFAULT_CDB_PLAN".into(), "VALID".into(), "SHARES=4".into()));
                out.push(("JOB CLASS".into(), "DEFAULT_JOB_CLASS".into(), "VALID".into(), "LOGGING=RUNS".into()));
                out.push(("PROGRAM".into(), "PRG_SYNC_DIRECTORY".into(), "VALID".into(), "STORED_PROCEDURE".into()));
                out.push(("SCHEDULE".into(), "SCH_WEEKDAY_02AM".into(), "VALID".into(), "FREQ=DAILY".into()));
                out.push(("CHAIN".into(), "CHN_PAYROLL_CLOSE".into(), "VALID".into(), "3 STEPS".into()));
                out.push(("WINDOW".into(), "MONDAY_WINDOW".into(), "VALID".into(), "DURATION 4H".into()));
                out.push(("WINDOW GROUP".into(), "MAINTENANCE_WINDOW_GROUP".into(), "VALID".into(), "7 WINDOWS".into()));
                out.push(("SEGMENT".into(), "EMPLOYEES".into(), "VALID".into(), "64 KB (USERS)".into()));
                out.push(("SYSTEM PRIVILEGE".into(), "CREATE SESSION".into(), "VALID".into(), "GRANTED".into()));
                out.push(("TRANSFORMATION".into(), "TF_AQ_JSON_PAYLOAD".into(), "VALID".into(), "AQ".into()));
                out.push(("ANALYTIC VIEW".into(), "AV_PAYROLL_CUBE".into(), "VALID".into(), "3 MEASURES".into()));
                out.push(("ATTRIBUTE DIMENSION".into(), "AD_DEPARTMENT".into(), "VALID".into(), "DEPARTMENTS".into()));
                out.push(("HIERARCHY".into(), "HIER_ORG_MANAGEMENT".into(), "VALID".into(), "AD_DEPARTMENT".into()));
                out.push(("ZONE MAP".into(), "ZM_EMPLOYEES_DEPT".into(), "VALID".into(), "CLUSTERING".into()));
                out.push(("RECYCLE BIN".into(), "BIN$TempBonus2025==$0".into(), "VALID".into(), "DROPPED TABLE".into()));
            }
            "SCOTT" => {
                out.push(("VIEW".into(), "V_EMP_DEPT".into(), "VALID".into(), "6 cols".into()));
                out.push(("INDEX".into(), "PK_EMP".into(), "VALID".into(), "UNIQUE (EMP)".into()));
                out.push(("INDEX".into(), "PK_DEPT".into(), "VALID".into(), "UNIQUE (DEPT)".into()));
                out.push(("PROCEDURE".into(), "PROMOTE_EMP".into(), "VALID".into(), "PL/SQL".into()));
                out.push(("SEQUENCE".into(), "SEQ_EMPNO".into(), "VALID".into(), "NEXT=8000".into()));
            }
            "SALES" => {
                out.push(("INDEX".into(), "PK_ORDERS".into(), "VALID".into(), "UNIQUE (ORDERS)".into()));
                out.push(("INDEX".into(), "PK_CUSTOMERS".into(), "VALID".into(), "UNIQUE (CUSTOMERS)".into()));
                out.push(("PACKAGE".into(), "PKG_ORDER_MGMT".into(), "VALID".into(), "SPEC + BODY".into()));
                out.push(("MATERIALIZED VIEW".into(), "MV_MONTHLY_SALES".into(), "VALID".into(), "REFRESH FAST".into()));
                out.push(("SEQUENCE".into(), "SEQ_ORDERS".into(), "VALID".into(), "NEXT=9100".into()));
            }
            _ => {}
        }
        out
    }

    fn sample_source(schema: &str, obj_type: &str, name: &str) -> String {
        match (obj_type.to_uppercase().as_str(), name.to_uppercase().as_str()) {
            ("PROCEDURE", "ADD_JOB_HISTORY") => format!(
                "CREATE OR REPLACE PROCEDURE {}.ADD_JOB_HISTORY (\n  p_emp_id          IN job_history.employee_id%TYPE,\n  p_start_date      IN job_history.start_date%TYPE,\n  p_end_date        IN job_history.end_date%TYPE,\n  p_job_id          IN job_history.job_id%TYPE,\n  p_department_id   IN job_history.department_id%TYPE\n) IS\nBEGIN\n  INSERT INTO job_history (employee_id, start_date, end_date, job_id, department_id)\n  VALUES (p_emp_id, p_start_date, p_end_date, p_job_id, p_department_id);\n  DBMS_OUTPUT.PUT_LINE('Recorded job history for employee ' || p_emp_id);\nEND ADD_JOB_HISTORY;\n/",
                schema
            ),
            ("PROCEDURE", "GIVE_DEPARTMENT_RAISE") => format!(
                "CREATE OR REPLACE PROCEDURE {}.GIVE_DEPARTMENT_RAISE (\n  p_dept_id IN NUMBER,\n  p_pct     IN NUMBER DEFAULT 5\n) IS\n  v_updated NUMBER := 0;\nBEGIN\n  UPDATE employees\n     SET salary = ROUND(salary * (1 + p_pct / 100), 2)\n   WHERE department_id = p_dept_id;\n  v_updated := SQL%ROWCOUNT;\n  DBMS_OUTPUT.PUT_LINE('Updated ' || v_updated || ' employee(s) in dept ' || p_dept_id);\nEXCEPTION\n  WHEN OTHERS THEN\n    DBMS_OUTPUT.PUT_LINE('Error: ' || SQLERRM);\n    RAISE;\nEND GIVE_DEPARTMENT_RAISE;\n/",
                schema
            ),
            ("FUNCTION", "GET_ANNUAL_SALARY") => format!(
                "CREATE OR REPLACE FUNCTION {}.GET_ANNUAL_SALARY (\n  p_emp_id IN employees.employee_id%TYPE\n) RETURN NUMBER IS\n  v_sal  employees.salary%TYPE;\n  v_comm employees.commission_pct%TYPE;\nBEGIN\n  SELECT salary, NVL(commission_pct, 0)\n    INTO v_sal, v_comm\n    FROM employees\n   WHERE employee_id = p_emp_id;\n  RETURN (v_sal * 12) * (1 + v_comm);\nEND GET_ANNUAL_SALARY;\n/",
                schema
            ),
            ("PACKAGE", "PKG_HR_PAYROLL") => format!(
                "CREATE OR REPLACE PACKAGE {}.PKG_HR_PAYROLL AS\n  c_default_tax_rate CONSTANT NUMBER := 0.22;\n  FUNCTION calc_net_pay(p_emp_id IN NUMBER) RETURN NUMBER;\n  PROCEDURE run_monthly_payroll(p_dept_id IN NUMBER);\nEND PKG_HR_PAYROLL;\n/\n\nCREATE OR REPLACE PACKAGE BODY {}.PKG_HR_PAYROLL AS\n  FUNCTION calc_net_pay(p_emp_id IN NUMBER) RETURN NUMBER IS\n    v_gross NUMBER;\n  BEGIN\n    v_gross := get_annual_salary(p_emp_id) / 12;\n    RETURN ROUND(v_gross * (1 - c_default_tax_rate), 2);\n  END calc_net_pay;\n\n  PROCEDURE run_monthly_payroll(p_dept_id IN NUMBER) IS\n  BEGIN\n    FOR rec IN (SELECT employee_id, first_name, last_name FROM employees WHERE department_id = p_dept_id) LOOP\n      DBMS_OUTPUT.PUT_LINE(rec.first_name || ' ' || rec.last_name || ': ' || calc_net_pay(rec.employee_id));\n    END LOOP;\n  END run_monthly_payroll;\nEND PKG_HR_PAYROLL;\n/",
                schema, schema
            ),
            ("TRIGGER", "TRG_EMP_AUDIT") => format!(
                "CREATE OR REPLACE TRIGGER {}.TRG_EMP_AUDIT\nBEFORE INSERT OR UPDATE ON {}.EMPLOYEES\nFOR EACH ROW\nBEGIN\n  IF :NEW.SALARY <= 0 THEN\n    RAISE_APPLICATION_ERROR(-20001, 'Salary must be strictly positive');\n  END IF;\n  :NEW.EMAIL := UPPER(:NEW.EMAIL);\nEND TRG_EMP_AUDIT;\n/",
                schema, schema
            ),
            _ => format!(
                "CREATE OR REPLACE {} {}.{} AS\nBEGIN\n  DBMS_OUTPUT.PUT_LINE('Executing {}.{}');\nEND {};\n/",
                obj_type, schema, name, schema, name, name
            ),
        }
    }
}

#[async_trait]
impl OracleBackend for OracleSandbox {
    async fn execute_editor(
        &self,
        sql: &str,
        settings: &editor::Settings,
        cancel: editor::Cancel,
        emit: editor::Emit<'_>,
    ) -> Result<editor::Outcome> {
        if *cancel.borrow() {
            return Ok(editor::Outcome::cancelled());
        }
        anyhow::ensure!(
            settings.bindings.is_empty(),
            "Bind values require a live Oracle connection"
        );
        let effective = crate::sql_engine::strip_leading_comments(sql.trim());
        let upper = effective.to_ascii_uppercase();
        if (upper.starts_with("SELECT") || upper.starts_with("WITH"))
            && !["V$SESSION", "DBA_TABLESPACE", "V$VERSION"]
                .iter()
                .any(|key| upper.contains(key))
        {
            return self
                .stream_read(effective, settings.worker_schema.is_some(), cancel, emit)
                .await;
        }
        // Keep virtual Oracle views, DESCRIBE, PL/SQL and writes on their original paths.
        let result = self.execute_statement(sql, usize::MAX).await?;
        if !result.columns.is_empty() {
            if *cancel.borrow() {
                return Ok(editor::Outcome::cancelled());
            }
            emit(editor::Page {
                columns: result.columns,
                rows: result.rows,
                first_ms: result.elapsed_ms,
                more: false,
            });
        }
        Ok(editor::Outcome {
            rows_affected: result.rows_affected,
            elapsed_ms: result.elapsed_ms,
            message: result.message,
            dbms_output: result.dbms_output,
            trace: result.auto_trace,
            cancelled: false,
        })
    }

    async fn execute_statement(&self, sql: &str, max_rows: usize) -> Result<QueryResult> {
        let trimmed = sql.trim();
        if trimmed.is_empty() {
            return Err(anyhow!("Empty SQL statement"));
        }
        let effective = crate::sql_engine::strip_leading_comments(trimmed);
        if effective.is_empty() {
            return Err(anyhow!("Statement contains only comments"));
        }
        let upper = effective.to_uppercase();

        // Handle DESCRIBE <obj>
        if upper.starts_with("DESC ") || upper.starts_with("DESCRIBE ") {
            let target = trimmed.split_whitespace().nth(1).unwrap_or("").trim_end_matches(';');
            let schema = self.current_schema.lock().unwrap().clone();
            let detail = self.get_object_detail(&schema, "TABLE", target).await?;
            let first = detail.tabs.into_iter().next().unwrap_or(ObjectDetailTab {
                tab_id: "columns".into(),
                label: "Columns".into(),
                kind: "grid".into(),
                columns: vec![],
                rows: vec![],
                text: None,
                kv: vec![],
            });
            return Ok(QueryResult {
                columns: first.columns,
                rows: first.rows,
                rows_affected: 0,
                elapsed_ms: 2,
                statement_type: "DESCRIBE".into(),
                message: format!("Described object {}", target.to_uppercase()),
                dbms_output: Vec::new(),
                auto_trace: Vec::new(),
                warnings: Vec::new(),
                editable_table: None,
            });
        }

        // Handle PL/SQL anonymous blocks & CREATE OR REPLACE PROCEDURE/FUNCTION/PACKAGE/TRIGGER
        if upper.starts_with("BEGIN")
            || upper.starts_with("DECLARE")
            || upper.starts_with("CREATE OR REPLACE PROCEDURE")
            || upper.starts_with("CREATE OR REPLACE FUNCTION")
            || upper.starts_with("CREATE OR REPLACE PACKAGE")
            || upper.starts_with("CREATE OR REPLACE TRIGGER")
        {
            if self.read_only && upper.starts_with("CREATE") {
                return Err(anyhow!("Session is Read-Only: DDL statements are blocked."));
            }
            return self.execute_plsql_sandbox(trimmed);
        }

        // Handle virtual V$ queries in sandbox
        if upper.contains("V$SESSION") {
            let sess = self.sessions.lock().unwrap();
            let columns = vec![
                col("SID", "NUMBER"),
                col("SERIAL#", "NUMBER"),
                col("USERNAME", "VARCHAR2"),
                col("STATUS", "VARCHAR2"),
                col("OSUSER", "VARCHAR2"),
                col("MACHINE", "VARCHAR2"),
                col("PROGRAM", "VARCHAR2"),
                col("MODULE", "VARCHAR2"),
                col("EVENT", "VARCHAR2"),
            ];
            let rows = sess
                .iter()
                .map(|s| {
                    vec![
                        serde_json::json!(s.sid),
                        serde_json::json!(s.serial),
                        serde_json::json!(s.username),
                        serde_json::json!(s.status),
                        serde_json::json!(s.osuser),
                        serde_json::json!(s.machine),
                        serde_json::json!(s.program),
                        serde_json::json!(s.module),
                        serde_json::json!(s.event),
                    ]
                })
                .collect::<Vec<_>>();
            let cnt = rows.len();
            return Ok(QueryResult {
                columns,
                rows,
                rows_affected: cnt as u64,
                elapsed_ms: 3,
                statement_type: "SELECT".into(),
                message: format!("{} row(s) fetched from V$SESSION in 3 ms", cnt),
                dbms_output: vec![],
                auto_trace: vec![
                    AutoTraceStat { name: "consistent gets".into(), value: 12 },
                    AutoTraceStat { name: "physical reads".into(), value: 0 },
                    AutoTraceStat { name: "sorts (memory)".into(), value: 1 },
                ],
                warnings: vec![],
                editable_table: None,
            });
        }
        if upper.contains("DBA_TABLESPACE") || upper.contains("V$VERSION") {
            if upper.contains("V$VERSION") {
                return Ok(QueryResult {
                    columns: vec![col("BANNER", "VARCHAR2")],
                    rows: vec![vec![serde_json::json!("Oracle Database 19c Enterprise Edition Release 19.0.0.0.0 - Production (Voad Rust Sandbox)")]],
                    rows_affected: 1,
                    elapsed_ms: 1,
                    statement_type: "SELECT".into(),
                    message: "1 row fetched in 1 ms".into(),
                    dbms_output: vec![],
                    auto_trace: vec![],
                    warnings: vec![],
                    editable_table: None,
                });
            }
            let ts = self.get_tablespaces().await?;
            let cols: Vec<ColumnMeta> = serde_json::from_value(ts["space"]["columns"].clone()).unwrap_or_default();
            let rows: Vec<Vec<serde_json::Value>> = serde_json::from_value(ts["space"]["rows"].clone()).unwrap_or_default();
            let cnt = rows.len();
            return Ok(QueryResult {
                columns: cols,
                rows,
                rows_affected: cnt as u64,
                elapsed_ms: 2,
                statement_type: "SELECT".into(),
                message: format!("{} tablespace(s) fetched in 2 ms", cnt),
                dbms_output: vec![],
                auto_trace: vec![],
                warnings: vec![],
                editable_table: None,
            });
        }

        let translated = Self::translate_oracle_sql(effective);
        let translated = if translated
            .to_ascii_uppercase()
            .starts_with("TRUNCATE TABLE ")
        {
            format!("DELETE FROM {}", &translated["TRUNCATE TABLE ".len()..])
        } else {
            translated
        };
        let up_t = translated.to_uppercase();
        let is_select = up_t.starts_with("SELECT") || up_t.starts_with("WITH") || up_t.starts_with("PRAGMA");
        if self.read_only && !is_select {
            return Err(anyhow!("Session is Read-Only: DML/DDL statements are blocked."));
        }

        let start = Instant::now();
        let conn = self.conn.lock().unwrap();
        if is_select {
            let (columns, rows) = Self::run_sqlite_select(&conn, &translated, max_rows)
                .map_err(|e| anyhow!("ORA-00900 / Sandbox SQL Error: {e}"))?;
            let elapsed = start.elapsed().as_millis() as u64;
            let cnt = rows.len();
            let editable_table = Self::detect_editable_table(&translated);
            Ok(QueryResult {
                columns,
                rows,
                rows_affected: cnt as u64,
                elapsed_ms: elapsed,
                statement_type: "SELECT".into(),
                message: format!("{} row(s) fetched in {} ms", cnt, elapsed),
                dbms_output: Vec::new(),
                auto_trace: Self::select_trace(cnt),
                warnings: Vec::new(),
                editable_table,
            })
        } else {
            let affected = conn
                .execute(&translated, [])
                .map_err(|e| anyhow!("ORA-00900 / Sandbox SQL Error: {e}"))? as u64;
            let elapsed = start.elapsed().as_millis() as u64;
            let stype = up_t.split_whitespace().next().unwrap_or("SQL").to_string();
            Ok(QueryResult {
                columns: Vec::new(),
                rows: Vec::new(),
                rows_affected: affected,
                elapsed_ms: elapsed,
                statement_type: stype.clone(),
                message: format!("{} completed ({} row(s) affected) in {} ms", stype, affected, elapsed),
                dbms_output: Vec::new(),
                auto_trace: vec![
                    AutoTraceStat { name: "db block gets".into(), value: affected.max(1) as i64 },
                    AutoTraceStat { name: "redo size".into(), value: (affected.max(1) * 512) as i64 },
                    AutoTraceStat { name: "rows processed".into(), value: affected as i64 },
                ],
                warnings: Vec::new(),
                editable_table: None,
            })
        }
    }

    async fn execute_script(&self, script: &str, max_rows: usize) -> Result<ScriptExecutionResult> {
        let start = Instant::now();
        let stmts = split_statements(script);
        let mut results = Vec::new();
        let mut out_text = String::new();
        let mut dbms_all = Vec::new();
        let mut errors = 0;

        for (i, stmt) in stmts.iter().enumerate() {
            match self.execute_statement(stmt, max_rows).await {
                Ok(qr) => {
                    out_text.push_str(&format!("-- Statement {} ({} ms): {}\n", i + 1, qr.elapsed_ms, qr.message));
                    if !qr.columns.is_empty() {
                        let hdr: Vec<&str> = qr.columns.iter().map(|c| c.name.as_str()).collect();
                        out_text.push_str(&hdr.join(" | "));
                        out_text.push('\n');
                        out_text.push_str(&"-".repeat(hdr.join(" | ").len().min(90)));
                        out_text.push('\n');
                        for row in qr.rows.iter().take(25) {
                            let cells: Vec<String> = row
                                .iter()
                                .map(|v| match v {
                                    serde_json::Value::Null => "(null)".into(),
                                    serde_json::Value::String(s) => s.clone(),
                                    other => other.to_string(),
                                })
                                .collect();
                            out_text.push_str(&cells.join(" | "));
                            out_text.push('\n');
                        }
                        if qr.rows.len() > 25 {
                            out_text.push_str(&format!("... ({} more rows)\n", qr.rows.len() - 25));
                        }
                    }
                    out_text.push('\n');
                    dbms_all.extend(qr.dbms_output);
                    results.push(ScriptStatementResult {
                        partial: false,
                        cancelled: false,
                        index: i + 1,
                        sql: stmt.clone(),
                        ok: true,
                        elapsed_ms: qr.elapsed_ms,
                        message: qr.message,
                        rows_affected: qr.rows_affected,
                        row_count: qr.rows.len(),
                        columns: qr.columns,
                        rows: qr.rows,
                    });
                }
                Err(e) => {
                    errors += 1;
                    let msg = format!("ERROR at line {}: {}", i + 1, e);
                    out_text.push_str(&format!("-- Statement {} FAILED: {}\n\n", i + 1, msg));
                    results.push(ScriptStatementResult {
                        partial: false,
                        cancelled: false,
                        index: i + 1,
                        sql: stmt.clone(),
                        ok: false,
                        elapsed_ms: 0,
                        message: msg,
                        rows_affected: 0,
                        row_count: 0,
                        columns: vec![],
                        rows: vec![],
                    });
                }
            }
        }
        Ok(ScriptExecutionResult {
            environment:Default::default(),
            statements: results,
            script_output: out_text,
            dbms_output: dbms_all,
            total_elapsed_ms: start.elapsed().as_millis() as u64,
            error_count: errors,
        })
    }

    async fn explain_plan(&self, sql: &str) -> Result<ExplainPlanResult> {
        let start = Instant::now();
        let effective = crate::sql_engine::strip_leading_comments(sql);
        let translated = Self::translate_oracle_sql(effective);
        let conn = self.conn.lock().unwrap();
        let mut nodes = vec![ExplainPlanNode {
            id: 0,
            parent_id: None,
            depth: 0,
            operation: "SELECT STATEMENT".into(),
            options: String::new(),
            object_owner: String::new(),
            object_name: String::new(),
            object_type: String::new(),
            cost: 4,
            cardinality: 17,
            bytes: 1428,
            cpu_cost: 38412,
            io_cost: 4,
            access_predicates: String::new(),
            filter_predicates: String::new(),
            optimizer: "ALL_ROWS".into(),
        }];

        let mut xplan_lines = vec![
            "Plan hash value: 3849201742".to_string(),
            String::new(),
            "--------------------------------------------------------------------------------------------".to_string(),
            "| Id  | Operation                    | Name              | Rows  | Bytes | Cost (%CPU)|".to_string(),
            "--------------------------------------------------------------------------------------------".to_string(),
            "|   0 | SELECT STATEMENT             |                   |    17 |  1428 |     4   (0)|".to_string(),
        ];

        if let Ok((_, qrows)) = Self::run_sqlite_select(&conn, &format!("EXPLAIN QUERY PLAN {}", translated), 100) {
            for (idx, r) in qrows.iter().enumerate() {
                let detail = r.get(3).and_then(|v| v.as_str()).unwrap_or("TABLE ACCESS FULL");
                let (op, opt, obj_name, pred) = if detail.contains("SEARCH") {
                    let t = detail.split_whitespace().nth(1).unwrap_or("").to_uppercase();
                    ("INDEX", "UNIQUE SCAN", t.clone(), format!("PK_{} (INDEX ACCESS)", t))
                } else if detail.contains("SCAN") {
                    let t = detail.split_whitespace().nth(1).unwrap_or("").to_uppercase();
                    ("TABLE ACCESS", "FULL", t.clone(), format!("FULL SCAN ON {}", t))
                } else if detail.contains("TEMP B-TREE") {
                    ("SORT", "ORDER BY", String::new(), "SORT ORDER BY".to_string())
                } else {
                    ("EXECUTION STEP", "", String::new(), detail.to_string())
                };
                let nid = (idx + 1) as i32;
                let cost = if op == "INDEX" { 2 } else { 3 };
                nodes.push(ExplainPlanNode {
                    id: nid,
                    parent_id: Some(0),
                    depth: 1,
                    operation: op.into(),
                    options: opt.into(),
                    object_owner: if obj_name.is_empty() { String::new() } else { self.current_schema.lock().unwrap().clone() },
                    object_name: obj_name.clone(),
                    object_type: if op == "INDEX" { "INDEX".into() } else if !obj_name.is_empty() { "TABLE".into() } else { String::new() },
                    cost,
                    cardinality: 17,
                    bytes: 1024,
                    cpu_cost: 18420,
                    io_cost: cost,
                    access_predicates: pred,
                    filter_predicates: String::new(),
                    optimizer: "ANALYZED".into(),
                });
                let full_op = format!("{} {}", op, opt);
                xplan_lines.push(format!(
                    "| {:3} |   {:<26} | {:<17} | {:5} | {:5} | {:5}   (0)|",
                    nid,
                    &full_op[..full_op.len().min(26)],
                    &obj_name[..obj_name.len().min(17)],
                    17,
                    1024,
                    cost
                ));
            }
        }
        xplan_lines.push("--------------------------------------------------------------------------------------------".to_string());
        Ok(ExplainPlanResult {
            sql: sql.trim().into(),
            nodes,
            dbms_xplan_text: xplan_lines.join("\n"),
            elapsed_ms: start.elapsed().as_millis() as u64,
        })
    }

    async fn commit(&self) -> Result<String> {
        Ok("Commit complete.".into())
    }

    async fn rollback(&self) -> Result<String> {
        Ok("Rollback complete.".into())
    }

    async fn ping(&self) -> Result<String> {
        Ok("OK (1 msec) — ORCL_SANDBOX responsive".into())
    }

    async fn set_current_schema(&self, schema: &str) -> Result<()> {
        *self.current_schema.lock().unwrap() = schema.to_uppercase();
        Ok(())
    }

    async fn list_schemas(&self, _only_with_objects: bool) -> Result<Vec<String>> {
        Ok(vec!["HR".into(), "SCOTT".into(), "SALES".into(), "SYS".into(), "SYSTEM".into()])
    }

    async fn list_objects(
        &self,
        schema: &str,
        object_type: &str,
        filter: Option<&str>,
    ) -> Result<Vec<SchemaObjectSummary>> {
        let s = schema.to_uppercase();
        let ot = object_type.to_uppercase();
        let f = filter.unwrap_or("").to_lowercase();

        if ot == "USERS" {
            let users = vec![
                ("HR", "OPEN", "USERS", "TEMP"),
                ("SCOTT", "OPEN", "USERS", "TEMP"),
                ("SALES", "OPEN", "DATA_TS", "TEMP"),
                ("SYS", "OPEN", "SYSTEM", "TEMP"),
                ("SYSTEM", "OPEN", "SYSTEM", "TEMP"),
                ("DBSNMP", "LOCKED", "SYSAUX", "TEMP"),
            ];
            return Ok(users
                .into_iter()
                .filter(|(u, ..)| f.is_empty() || u.to_lowercase().contains(&f))
                .map(|(u, st, ts, _)| SchemaObjectSummary {
                    owner: "SYS".into(),
                    name: u.into(),
                    object_type: "USER".into(),
                    status: st.into(),
                    created: "2024-01-15".into(),
                    last_ddl: "2026-11-02".into(),
                    extra: format!("Default TS: {}", ts),
                })
                .collect());
        }
        if ot == "TABLESPACES" {
            let tss = vec![
                ("SYSTEM", "ONLINE", "PERMANENT"),
                ("SYSAUX", "ONLINE", "PERMANENT"),
                ("UNDOTBS1", "ONLINE", "UNDO"),
                ("TEMP", "ONLINE", "TEMPORARY"),
                ("USERS", "ONLINE", "PERMANENT"),
                ("DATA_TS", "ONLINE", "PERMANENT"),
                ("INDX_TS", "ONLINE", "PERMANENT"),
            ];
            return Ok(tss
                .into_iter()
                .filter(|(t, ..)| f.is_empty() || t.to_lowercase().contains(&f))
                .map(|(t, st, c)| SchemaObjectSummary {
                    owner: "SYS".into(),
                    name: t.into(),
                    object_type: "TABLESPACE".into(),
                    status: st.into(),
                    created: "2024-01-15".into(),
                    last_ddl: "2026-12-01".into(),
                    extra: c.into(),
                })
                .collect());
        }
        if ot == "ROLES" {
            return Ok(vec!["CONNECT", "RESOURCE", "DBA", "SELECT_CATALOG_ROLE", "HR_APP_ROLE", "SALES_RO_ROLE"]
                .into_iter()
                .filter(|r| f.is_empty() || r.to_lowercase().contains(&f))
                .map(|r| SchemaObjectSummary {
                    owner: "SYS".into(),
                    name: r.into(),
                    object_type: "ROLE".into(),
                    status: "VALID".into(),
                    created: "2024-01-15".into(),
                    last_ddl: "2024-01-15".into(),
                    extra: "Role".into(),
                })
                .collect());
        }
        if ot == "PROFILES" {
            return Ok(vec!["DEFAULT", "APP_USER_PROFILE", "DBA_STRICT_PROFILE"]
                .into_iter()
                .map(|r| SchemaObjectSummary {
                    owner: "SYS".into(),
                    name: r.into(),
                    object_type: "PROFILE".into(),
                    status: "VALID".into(),
                    created: "2024-01-15".into(),
                    last_ddl: "2024-01-15".into(),
                    extra: "Profile".into(),
                })
                .collect());
        }

        let catalog = self.catalog_objects(&s);
        let mapped_type = match ot.as_str() {
            "TABLES" => "TABLE",
            "VIEWS" => "VIEW",
            "INDEXES" => "INDEX",
            "PROCEDURES" => "PROCEDURE",
            "FUNCTIONS" => "FUNCTION",
            "PACKAGES" => "PACKAGE",
            "PACKAGE BODIES" => "PACKAGE BODY",
            "TRIGGERS" => "TRIGGER",
            "SEQUENCES" => "SEQUENCE",
            "SYNONYMS" => "SYNONYM",
            "MATERIALIZED VIEWS" => "MATERIALIZED VIEW",
            "MVIEW LOGS" => "MVIEW LOG",
            "TYPES" => "TYPE",
            "TYPE BODIES" => "TYPE BODY",
            "CONSTRAINTS" => "CONSTRAINT",
            "DB LINKS" => "DB LINK",
            "DIRECTORIES" => "DIRECTORY",
            "SCHEDULER JOBS" | "JOBS" => "SCHEDULER JOB",
            "JOB CLASSES" => "JOB CLASS",
            "PROGRAMS" => "PROGRAM",
            "SCHEDULES" => "SCHEDULE",
            "CHAINS" => "CHAIN",
            "WINDOWS" => "WINDOW",
            "WINDOW GROUPS" => "WINDOW GROUP",
            "QUEUES" => "QUEUE",
            "QUEUE TABLES" => "QUEUE TABLE",
            "TRANSFORMATIONS" => "TRANSFORMATION",
            "SEGMENTS" => "SEGMENT",
            "CLUSTERS" => "CLUSTER",
            "CONTEXTS" => "CONTEXT",
            "CREDENTIALS" => "CREDENTIAL",
            "DIMENSIONS" => "DIMENSION",
            "EDITIONS" => "EDITION",
            "FLASHBACK ARCHIVES" => "FLASHBACK ARCHIVE",
            "JAVA SOURCES" => "JAVA SOURCE",
            "LIBRARIES" => "LIBRARY",
            "POLICIES" => "POLICY",
            "POLICY GROUPS" => "POLICY GROUP",
            "AUDIT POLICIES" => "AUDIT POLICY",
            "UNIFIED AUDIT POLICIES" => "UNIFIED AUDIT POLICY",
            "REDACTION POLICIES" => "REDACTION POLICY",
            "REFRESH GROUPS" => "REFRESH GROUP",
            "RESOURCE PLANS" => "RESOURCE PLAN",
            "RESOURCE CONSUMER GROUPS" => "RESOURCE CONSUMER GROUP",
            "CDB RESOURCE PLANS" => "CDB RESOURCE PLAN",
            "SYSTEM PRIVILEGES" => "SYSTEM PRIVILEGE",
            "ANALYTIC VIEWS" => "ANALYTIC VIEW",
            "ATTRIBUTE DIMENSIONS" => "ATTRIBUTE DIMENSION",
            "HIERARCHIES" => "HIERARCHY",
            "ZONE MAPS" => "ZONE MAP",
            "RECYCLE BIN" => "RECYCLE BIN",
            "INVALID OBJECTS" => "INVALID",
            other => other,
        };

        Ok(catalog
            .into_iter()
            .filter(|(t, name, status, _)| {
                let type_ok = if mapped_type == "INVALID" {
                    status != "VALID"
                } else {
                    t == mapped_type
                };
                type_ok && (f.is_empty() || name.to_lowercase().contains(&f))
            })
            .map(|(t, name, status, extra)| SchemaObjectSummary {
                owner: s.clone(),
                name,
                object_type: t,
                status,
                created: "2025-03-10".into(),
                last_ddl: "2026-11-28".into(),
                extra,
            })
            .collect())
    }

    async fn get_object_detail(
        &self,
        schema: &str,
        object_type: &str,
        name: &str,
    ) -> Result<ObjectDetailResponse> {
        let s = schema.to_uppercase();
        let n = name.to_uppercase();
        let ot = object_type.to_uppercase();

        // TABLE — Exact 14 tabs from TFRMTABLEOBJECT.dfm, ActivePage = 'columns'
        if ot == "TABLE" || ot == "TABLES" {
            let conn = self.conn.lock().unwrap();
            let (_, pragma_rows) = Self::run_sqlite_select(&conn, &format!("PRAGMA table_info(\"{}\")", n), 200)
                .unwrap_or_default();
            if pragma_rows.is_empty() {
                return Err(anyhow!("Object {s}.{n} does not exist"));
            }
            let col_rows: Vec<Vec<serde_json::Value>> = pragma_rows
                .iter()
                .map(|r| {
                    let cid = r.first().and_then(|v| v.as_i64()).unwrap_or(0) + 1;
                    let cname = r.get(1).and_then(|v| v.as_str()).unwrap_or("");
                    let raw_type = r.get(2).and_then(|v| v.as_str()).unwrap_or("TEXT").to_uppercase();
                    let ctype = match raw_type.as_str() {
                        "INTEGER" => "NUMBER(10)",
                        "REAL" => "NUMBER(12,2)",
                        "TEXT" => "VARCHAR2(100)",
                        other => other,
                    };
                    let notnull = r.get(3).and_then(|v| v.as_i64()).unwrap_or(0);
                    let pk = r.get(5).and_then(|v| v.as_i64()).unwrap_or(0);
                    vec![
                        serde_json::json!(cid),
                        serde_json::json!(cname),
                        serde_json::json!(ctype),
                        serde_json::json!(if notnull == 1 || pk > 0 { "N" } else { "Y" }),
                        serde_json::json!(if pk > 0 { format!("PK ({})", pk) } else { String::new() }),
                        r.get(4).cloned().unwrap_or(serde_json::Value::Null),
                    ]
                })
                .collect();

            let (_, idx_list) = Self::run_sqlite_select(&conn, &format!("PRAGMA index_list(\"{}\")", n), 50).unwrap_or_default();
            let idx_rows: Vec<Vec<serde_json::Value>> = idx_list
                .iter()
                .map(|r| {
                    let iname = r.get(1).and_then(|v| v.as_str()).unwrap_or("");
                    let uniq = r.get(2).and_then(|v| v.as_i64()).unwrap_or(0);
                    vec![
                        serde_json::json!(iname),
                        serde_json::json!("NORMAL"),
                        serde_json::json!(if uniq == 1 { "UNIQUE" } else { "NONUNIQUE" }),
                        serde_json::json!("VALID"),
                        serde_json::json!("INDX_TS"),
                    ]
                })
                .collect();

            let (_, fk_list) = Self::run_sqlite_select(&conn, &format!("PRAGMA foreign_key_list(\"{}\")", n), 50).unwrap_or_default();
            let mut cons_rows = vec![vec![
                serde_json::json!(format!("PK_{}", n)),
                serde_json::json!("Primary Key"),
                serde_json::json!("ENABLED"),
                serde_json::json!("VALIDATED"),
                serde_json::json!(""),
            ]];
            for (i, fk) in fk_list.iter().enumerate() {
                let ref_tbl = fk.get(2).and_then(|v| v.as_str()).unwrap_or("");
                let from_col = fk.get(3).and_then(|v| v.as_str()).unwrap_or("");
                let to_col = fk.get(4).and_then(|v| v.as_str()).unwrap_or("");
                cons_rows.push(vec![
                    serde_json::json!(format!("FK_{}_{}", n, i + 1)),
                    serde_json::json!("Foreign Key"),
                    serde_json::json!("ENABLED"),
                    serde_json::json!("VALIDATED"),
                    serde_json::json!(format!("({}) REFERENCES {}.{} ({})", from_col, s, ref_tbl, to_col)),
                ]);
            }

            let (data_cols, data_rows) = Self::run_sqlite_select(&conn, &format!("SELECT * FROM \"{}\" LIMIT 200", n), 200)
                .unwrap_or_default();

            let ddl: String = conn
                .query_row("SELECT sql FROM sqlite_master WHERE type='table' AND UPPER(name)=?1", [n.as_str()], |r| r.get(0))
                .unwrap_or_else(|_| format!("-- DDL for {}.{}", s, n));
            let oracle_ddl = format!(
                "-- Generated by Voad Schema Browser (Oracle DDL)\n{};\n\nALTER TABLE {}.{} LOGGING NOCOMPRESS NOCACHE;\n",
                ddl.replace("INTEGER", "NUMBER(10)").replace("REAL", "NUMBER(12,2)").replace("TEXT", "VARCHAR2(100)"),
                s,
                n
            );

            let tabs = vec![
                ObjectDetailTab {
                    tab_id: "columns".into(), label: "Columns".into(), kind: "grid".into(),
                    columns: vec![col("ID","NUMBER"), col("COLUMN_NAME","VARCHAR2"), col("DATA_TYPE","VARCHAR2"), col("NULLABLE","VARCHAR2"), col("PK","VARCHAR2"), col("DATA_DEFAULT","VARCHAR2")],
                    rows: col_rows, text: None, kv: vec![],
                },
                ObjectDetailTab {
                    tab_id: "indexes".into(), label: "Indexes".into(), kind: "grid".into(),
                    columns: vec![col("INDEX_NAME","VARCHAR2"), col("INDEX_TYPE","VARCHAR2"), col("UNIQUENESS","VARCHAR2"), col("STATUS","VARCHAR2"), col("TABLESPACE","VARCHAR2")],
                    rows: idx_rows, text: None, kv: vec![],
                },
                ObjectDetailTab {
                    tab_id: "constraints".into(), label: "Constraints".into(), kind: "grid".into(),
                    columns: vec![col("CONSTRAINT_NAME","VARCHAR2"), col("TYPE","VARCHAR2"), col("STATUS","VARCHAR2"), col("VALIDATED","VARCHAR2"), col("DEFINITION","VARCHAR2")],
                    rows: cons_rows.clone(), text: None, kv: vec![],
                },
                ObjectDetailTab {
                    tab_id: "triggers".into(), label: "Triggers".into(), kind: "grid".into(),
                    columns: vec![col("TRIGGER_NAME","VARCHAR2"), col("TYPE","VARCHAR2"), col("EVENT","VARCHAR2"), col("STATUS","VARCHAR2")],
                    rows: if n == "EMPLOYEES" {
                        vec![
                            vec![serde_json::json!("TRG_EMP_AUDIT"), serde_json::json!("BEFORE EACH ROW"), serde_json::json!("INSERT OR UPDATE"), serde_json::json!("ENABLED")],
                            vec![serde_json::json!("UPDATE_JOB_HISTORY"), serde_json::json!("AFTER EACH ROW"), serde_json::json!("UPDATE OF JOB_ID, DEPARTMENT_ID"), serde_json::json!("ENABLED")],
                        ]
                    } else { vec![] },
                    text: None, kv: vec![],
                },
                ObjectDetailTab {
                    tab_id: "data".into(), label: "Data".into(), kind: "grid".into(),
                    columns: data_cols, rows: data_rows.clone(), text: None, kv: vec![],
                },
                ObjectDetailTab {
                    tab_id: "script".into(), label: "Script".into(), kind: "code".into(),
                    columns: vec![], rows: vec![], text: Some(oracle_ddl), kv: vec![],
                },
                ObjectDetailTab {
                    tab_id: "partitioning".into(), label: "Partitioning".into(), kind: "kv".into(),
                    columns: vec![], rows: vec![], text: None,
                    kv: vec![("Partitioned".into(), "NO".into()), ("Partitioning Type".into(), "NONE".into()), ("Subpartitioning Type".into(), "NONE".into())],
                },
                ObjectDetailTab {
                    tab_id: "grants".into(), label: "Grants".into(), kind: "grid".into(),
                    columns: vec![col("GRANTEE","VARCHAR2"), col("GRANTOR","VARCHAR2"), col("PRIVILEGE","VARCHAR2"), col("GRANTABLE","VARCHAR2")],
                    rows: vec![
                        vec![serde_json::json!("HR_APP_ROLE"), serde_json::json!(s), serde_json::json!("SELECT"), serde_json::json!("NO")],
                        vec![serde_json::json!("HR_APP_ROLE"), serde_json::json!(s), serde_json::json!("INSERT"), serde_json::json!("NO")],
                        vec![serde_json::json!("HR_APP_ROLE"), serde_json::json!(s), serde_json::json!("UPDATE"), serde_json::json!("NO")],
                    ],
                    text: None, kv: vec![],
                },
                ObjectDetailTab {
                    tab_id: "synonyms".into(), label: "Synonyms".into(), kind: "grid".into(),
                    columns: vec![col("OWNER","VARCHAR2"), col("SYNONYM_NAME","VARCHAR2"), col("TABLE_NAME","VARCHAR2")],
                    rows: if n == "EMPLOYEES" { vec![vec![serde_json::json!("HR"), serde_json::json!("EMP"), serde_json::json!("EMPLOYEES")]] } else { vec![] },
                    text: None, kv: vec![],
                },
                ObjectDetailTab {
                    tab_id: "stats".into(), label: "Stats/Size".into(), kind: "kv".into(),
                    columns: vec![], rows: vec![], text: None,
                    kv: vec![
                        ("Tablespace".into(), "USERS".into()),
                        ("Num Rows".into(), data_rows.len().to_string()),
                        ("Blocks".into(), "8".into()),
                        ("Avg Row Len".into(), "76 bytes".into()),
                        ("Segment Size".into(), "64 KB".into()),
                        ("Last Analyzed".into(), "2026-12-08 02:00:11".into()),
                        ("Compression".into(), "DISABLED".into()),
                        ("Logging".into(), "YES".into()),
                    ],
                },
                ObjectDetailTab {
                    tab_id: "referential".into(), label: "Referential".into(), kind: "grid".into(),
                    columns: vec![col("CONSTRAINT_NAME","VARCHAR2"), col("TYPE","VARCHAR2"), col("STATUS","VARCHAR2"), col("VALIDATED","VARCHAR2"), col("REFERENCE","VARCHAR2")],
                    rows: cons_rows, text: None, kv: vec![],
                },
                ObjectDetailTab {
                    tab_id: "used_by".into(), label: "Used By".into(), kind: "grid".into(),
                    columns: vec![col("OWNER","VARCHAR2"), col("NAME","VARCHAR2"), col("TYPE","VARCHAR2"), col("STATUS","VARCHAR2")],
                    rows: if n == "EMPLOYEES" {
                        vec![
                            vec![serde_json::json!("HR"), serde_json::json!("EMP_DETAILS_VIEW"), serde_json::json!("VIEW"), serde_json::json!("VALID")],
                            vec![serde_json::json!("HR"), serde_json::json!("DEPT_SUMMARY_VIEW"), serde_json::json!("VIEW"), serde_json::json!("VALID")],
                            vec![serde_json::json!("HR"), serde_json::json!("PKG_HR_PAYROLL"), serde_json::json!("PACKAGE BODY"), serde_json::json!("VALID")],
                            vec![serde_json::json!("HR"), serde_json::json!("GET_ANNUAL_SALARY"), serde_json::json!("FUNCTION"), serde_json::json!("VALID")],
                        ]
                    } else { vec![] },
                    text: None, kv: vec![],
                },
                ObjectDetailTab {
                    tab_id: "policies".into(), label: "Policies".into(), kind: "grid".into(),
                    columns: vec![col("POLICY_GROUP","VARCHAR2"), col("POLICY_NAME","VARCHAR2"), col("FUNCTION","VARCHAR2"), col("ENABLE","VARCHAR2")],
                    rows: vec![], text: None, kv: vec![],
                },
                ObjectDetailTab {
                    tab_id: "auditing".into(), label: "Auditing".into(), kind: "kv".into(),
                    columns: vec![], rows: vec![], text: None,
                    kv: vec![("ALT".into(), "-/-".into()), ("AUD".into(), "-/-".into()), ("DEL".into(), "A/A".into()), ("INS".into(), "-/-".into()), ("SEL".into(), "-/-".into()), ("UPD".into(), "A/A".into())],
                },
            ];
            return Ok(ObjectDetailResponse { owner: s, name: n, object_type: "TABLE".into(), active_tab: "columns".into(), tabs });
        }

        // VIEW — Exact 12 tabs from TFRMVIEWOBJECT.dfm, ActivePage = 'columns'
        if ot == "VIEW" || ot == "VIEWS" {
            let conn = self.conn.lock().unwrap();
            let (dcols, drows) = Self::run_sqlite_select(&conn, &format!("SELECT * FROM \"{}\" LIMIT 200", n), 200).unwrap_or_default();
            let col_rows: Vec<Vec<serde_json::Value>> = dcols.iter().enumerate().map(|(i, c)| vec![serde_json::json!(i+1), serde_json::json!(c.name), serde_json::json!("VARCHAR2 / NUMBER"), serde_json::json!("Y")]).collect();
            let ddl: String = conn.query_row("SELECT sql FROM sqlite_master WHERE type='view' AND UPPER(name)=?1", [n.as_str()], |r| r.get(0)).unwrap_or_else(|_| format!("CREATE OR REPLACE VIEW {}.{} AS SELECT 1 FROM DUAL;", s, n));
            let tabs = vec![
                ObjectDetailTab { tab_id: "columns".into(), label: "Columns".into(), kind: "grid".into(), columns: vec![col("ID","NUMBER"), col("COLUMN_NAME","VARCHAR2"), col("DATA_TYPE","VARCHAR2"), col("NULLABLE","VARCHAR2")], rows: col_rows, text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "script".into(), label: "Script".into(), kind: "code".into(), columns: vec![], rows: vec![], text: Some(format!("{};\n", ddl)), kv: vec![] },
                ObjectDetailTab { tab_id: "data".into(), label: "Data".into(), kind: "grid".into(), columns: dcols, rows: drows, text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "grants".into(), label: "Grants".into(), kind: "grid".into(), columns: vec![col("GRANTEE","VARCHAR2"), col("PRIVILEGE","VARCHAR2")], rows: vec![vec![serde_json::json!("PUBLIC"), serde_json::json!("SELECT")]], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "synonyms".into(), label: "Synonyms".into(), kind: "grid".into(), columns: vec![col("SYNONYM_NAME","VARCHAR2")], rows: vec![], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "uses".into(), label: "Deps (Uses)".into(), kind: "grid".into(), columns: vec![col("OWNER","VARCHAR2"), col("NAME","VARCHAR2"), col("TYPE","VARCHAR2")], rows: vec![vec![serde_json::json!(s), serde_json::json!("EMPLOYEES"), serde_json::json!("TABLE")]], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "used_by".into(), label: "Deps (Used by)".into(), kind: "grid".into(), columns: vec![col("OWNER","VARCHAR2"), col("NAME","VARCHAR2")], rows: vec![], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "triggers".into(), label: "Triggers".into(), kind: "grid".into(), columns: vec![col("TRIGGER_NAME","VARCHAR2")], rows: vec![], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "constraints".into(), label: "Constraints".into(), kind: "grid".into(), columns: vec![col("CONSTRAINT_NAME","VARCHAR2")], rows: vec![], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "errors".into(), label: "Errors".into(), kind: "grid".into(), columns: vec![col("LINE","NUMBER"), col("TEXT","VARCHAR2")], rows: vec![], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "auditing".into(), label: "Auditing".into(), kind: "kv".into(), columns: vec![], rows: vec![], text: None, kv: vec![("SEL".into(), "-/-".into())] },
                ObjectDetailTab { tab_id: "policies".into(), label: "Policies".into(), kind: "grid".into(), columns: vec![col("POLICY_NAME","VARCHAR2")], rows: vec![], text: None, kv: vec![] },
            ];
            return Ok(ObjectDetailResponse { owner: s, name: n, object_type: "VIEW".into(), active_tab: "columns".into(), tabs });
        }

        // PROCEDURES / FUNCTIONS / PACKAGES — Exact 9 tabs from TFRMPROCOBJECT.dfm, ActivePage = 'source'
        if matches!(ot.as_str(), "PROCEDURE" | "PROCEDURES" | "FUNCTION" | "FUNCTIONS" | "PACKAGE" | "PACKAGES") {
            let clean_t = ot.trim_end_matches('S');
            let src = Self::sample_source(&s, clean_t, &n);
            let is_inv = n == "SYNC_LEGACY_AUDIT" && !*self.invalid_recompiled.lock().unwrap();
            let err_rows = if is_inv {
                vec![vec![serde_json::json!(14), serde_json::json!(5), serde_json::json!("PLS-00201: identifier 'LEGACY_AUDIT_LOG' must be declared")]]
            } else { vec![] };
            let tabs = vec![
                ObjectDetailTab { tab_id: "source".into(), label: "Source".into(), kind: "code".into(), columns: vec![], rows: vec![], text: Some(src), kv: vec![] },
                ObjectDetailTab { tab_id: "arguments".into(), label: "Arguments".into(), kind: "grid".into(), columns: vec![col("ARGUMENT_NAME","VARCHAR2"), col("IN_OUT","VARCHAR2"), col("DATA_TYPE","VARCHAR2"), col("DEFAULTED","VARCHAR2")], rows: vec![vec![serde_json::json!("P_EMP_ID"), serde_json::json!("IN"), serde_json::json!("NUMBER"), serde_json::json!("N")]], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "uses".into(), label: "Deps (Uses)".into(), kind: "grid".into(), columns: vec![col("OWNER","VARCHAR2"), col("NAME","VARCHAR2"), col("TYPE","VARCHAR2")], rows: vec![vec![serde_json::json!(s), serde_json::json!("EMPLOYEES"), serde_json::json!("TABLE")]], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "used_by".into(), label: "Deps (Used By)".into(), kind: "grid".into(), columns: vec![col("OWNER","VARCHAR2"), col("NAME","VARCHAR2"), col("TYPE","VARCHAR2")], rows: vec![], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "errors".into(), label: "Errors".into(), kind: "grid".into(), columns: vec![col("LINE","NUMBER"), col("POSITION","NUMBER"), col("TEXT","VARCHAR2")], rows: err_rows, text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "grants".into(), label: "Grants".into(), kind: "grid".into(), columns: vec![col("GRANTEE","VARCHAR2"), col("PRIVILEGE","VARCHAR2")], rows: vec![vec![serde_json::json!("HR_APP_ROLE"), serde_json::json!("EXECUTE")]], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "code_roles".into(), label: "Code Role Grants".into(), kind: "grid".into(), columns: vec![col("ROLE","VARCHAR2")], rows: vec![], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "synonyms".into(), label: "Synonyms".into(), kind: "grid".into(), columns: vec![col("SYNONYM_NAME","VARCHAR2")], rows: vec![], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "auditing".into(), label: "Auditing".into(), kind: "kv".into(), columns: vec![], rows: vec![], text: None, kv: vec![("EXE".into(), "-/-".into())] },
            ];
            return Ok(ObjectDetailResponse { owner: s, name: n, object_type: clean_t.into(), active_tab: "source".into(), tabs });
        }

        // TRIGGERS — Exact 3 tabs from TFRMTRIGGEROBJECT.dfm, ActivePage = 'source'
        if ot == "TRIGGER" || ot == "TRIGGERS" {
            let src = Self::sample_source(&s, "TRIGGER", &n);
            let tabs = vec![
                ObjectDetailTab { tab_id: "source".into(), label: "Source".into(), kind: "code".into(), columns: vec![], rows: vec![], text: Some(src), kv: vec![] },
                ObjectDetailTab { tab_id: "columns".into(), label: "Columns".into(), kind: "grid".into(), columns: vec![col("TABLE_NAME","VARCHAR2"), col("COLUMN_NAME","VARCHAR2"), col("COLUMN_LIST","VARCHAR2")], rows: vec![vec![serde_json::json!("EMPLOYEES"), serde_json::json!("SALARY"), serde_json::json!("YES")]], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "errors".into(), label: "Errors".into(), kind: "grid".into(), columns: vec![col("LINE","NUMBER"), col("TEXT","VARCHAR2")], rows: vec![], text: None, kv: vec![] },
            ];
            return Ok(ObjectDetailResponse { owner: s, name: n, object_type: "TRIGGER".into(), active_tab: "source".into(), tabs });
        }

        // USERS — Exact 11 tabs from TFRMUSEROBJECT.dfm, ActivePage = 'role_grants'
        if ot == "USER" || ot == "USERS" {
            let tabs = vec![
                ObjectDetailTab { tab_id: "info".into(), label: "Info".into(), kind: "kv".into(), columns: vec![], rows: vec![], text: None, kv: vec![("Username".into(), n.clone()), ("Account Status".into(), "OPEN".into()), ("Default Tablespace".into(), "USERS".into()), ("Temporary Tablespace".into(), "TEMP".into()), ("Profile".into(), "DEFAULT".into()), ("Authentication".into(), "PASSWORD".into())] },
                ObjectDetailTab { tab_id: "role_grants".into(), label: "Role Grants".into(), kind: "grid".into(), columns: vec![col("GRANTED_ROLE","VARCHAR2"), col("ADMIN_OPTION","VARCHAR2"), col("DEFAULT_ROLE","VARCHAR2")], rows: vec![vec![serde_json::json!("CONNECT"), serde_json::json!("NO"), serde_json::json!("YES")], vec![serde_json::json!("RESOURCE"), serde_json::json!("NO"), serde_json::json!("YES")]], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "code_roles".into(), label: "Code Role Grants".into(), kind: "grid".into(), columns: vec![col("GRANTED_ROLE","VARCHAR2")], rows: vec![], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "sys_privs".into(), label: "System Privileges".into(), kind: "grid".into(), columns: vec![col("PRIVILEGE","VARCHAR2"), col("ADMIN_OPTION","VARCHAR2")], rows: vec![vec![serde_json::json!("CREATE SESSION"), serde_json::json!("NO")], vec![serde_json::json!("CREATE TABLE"), serde_json::json!("NO")], vec![serde_json::json!("CREATE VIEW"), serde_json::json!("NO")], vec![serde_json::json!("CREATE PROCEDURE"), serde_json::json!("NO")]], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "obj_grants".into(), label: "Object Grants".into(), kind: "grid".into(), columns: vec![col("OWNER","VARCHAR2"), col("TABLE_NAME","VARCHAR2"), col("PRIVILEGE","VARCHAR2")], rows: vec![], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "objects".into(), label: "Objects".into(), kind: "grid".into(), columns: vec![col("OBJECT_TYPE","VARCHAR2"), col("COUNT","NUMBER")], rows: vec![vec![serde_json::json!("TABLE"), serde_json::json!(7)], vec![serde_json::json!("VIEW"), serde_json::json!(2)], vec![serde_json::json!("PACKAGE"), serde_json::json!(2)]], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "quotas".into(), label: "Quotas".into(), kind: "grid".into(), columns: vec![col("TABLESPACE_NAME","VARCHAR2"), col("BYTES_MB","NUMBER"), col("MAX_BYTES","VARCHAR2")], rows: vec![vec![serde_json::json!("USERS"), serde_json::json!(18.4), serde_json::json!("UNLIMITED")]], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "res_groups".into(), label: "Resource Groups".into(), kind: "grid".into(), columns: vec![col("CONSUMER_GROUP","VARCHAR2")], rows: vec![vec![serde_json::json!("DEFAULT_CONSUMER_GROUP")]], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "proxies".into(), label: "Proxies".into(), kind: "grid".into(), columns: vec![col("PROXY","VARCHAR2")], rows: vec![], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "cdb".into(), label: "Container Data Restrictions".into(), kind: "grid".into(), columns: vec![col("CONTAINER","VARCHAR2")], rows: vec![vec![serde_json::json!("FREEPDB1")]], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "script".into(), label: "Script".into(), kind: "code".into(), columns: vec![], rows: vec![], text: Some(format!("CREATE USER {} IDENTIFIED BY \"<password>\"\n  DEFAULT TABLESPACE USERS\n  TEMPORARY TABLESPACE TEMP\n  PROFILE DEFAULT\n  ACCOUNT UNLOCK;\nGRANT CONNECT, RESOURCE TO {};\n", n, n)), kv: vec![] },
            ];
            return Ok(ObjectDetailResponse { owner: "SYS".into(), name: n, object_type: "USER".into(), active_tab: "role_grants".into(), tabs });
        }

        // TABLESPACES — Exact 7 tabs from TFRMSPACEOBJECT.dfm, ActivePage = 'datafiles'
        if ot == "TABLESPACE" || ot == "TABLESPACES" {
            let tabs = vec![
                ObjectDetailTab { tab_id: "datafiles".into(), label: "Datafiles".into(), kind: "grid".into(), columns: vec![col("FILE_ID","NUMBER"), col("FILE_NAME","VARCHAR2"), col("SIZE_MB","NUMBER"), col("AUTOEXTEND","VARCHAR2"), col("STATUS","VARCHAR2")], rows: vec![vec![serde_json::json!(4), serde_json::json!(format!("/u01/app/oracle/oradata/ORCL/{}.dbf", n.to_lowercase())), serde_json::json!(512), serde_json::json!("YES"), serde_json::json!("AVAILABLE")]], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "free_space".into(), label: "Free Space".into(), kind: "kv".into(), columns: vec![], rows: vec![], text: None, kv: vec![("Total MB".into(), "512.0".into()), ("Used MB".into(), "184.5".into()), ("Free MB".into(), "327.5".into()), ("Used %".into(), "36.0%".into())] },
                ObjectDetailTab { tab_id: "fragmentation".into(), label: "Fragmentation".into(), kind: "kv".into(), columns: vec![], rows: vec![], text: None, kv: vec![("Free Extents".into(), "3".into()), ("Largest Free Extent".into(), "290 MB".into()), ("Fragmentation Index".into(), "98.2% (Healthy)".into())] },
                ObjectDetailTab { tab_id: "objects".into(), label: "Objects".into(), kind: "grid".into(), columns: vec![col("OWNER","VARCHAR2"), col("SEGMENT_NAME","VARCHAR2"), col("SEGMENT_TYPE","VARCHAR2"), col("MB","NUMBER")], rows: vec![vec![serde_json::json!("HR"), serde_json::json!("EMPLOYEES"), serde_json::json!("TABLE"), serde_json::json!(2.5)]], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "quotas".into(), label: "Quotas".into(), kind: "grid".into(), columns: vec![col("USERNAME","VARCHAR2"), col("MAX_BYTES","VARCHAR2")], rows: vec![vec![serde_json::json!("HR"), serde_json::json!("UNLIMITED")]], text: None, kv: vec![] },
                ObjectDetailTab { tab_id: "properties".into(), label: "Properties".into(), kind: "kv".into(), columns: vec![], rows: vec![], text: None, kv: vec![("Block Size".into(), "8192".into()), ("Extent Management".into(), "LOCAL".into()), ("Segment Space Mgmt".into(), "AUTO".into()), ("Bigfile".into(), "NO".into())] },
                ObjectDetailTab { tab_id: "script".into(), label: "Script".into(), kind: "code".into(), columns: vec![], rows: vec![], text: Some(format!("CREATE TABLESPACE {} DATAFILE '/u01/app/oracle/oradata/ORCL/{}.dbf'\n  SIZE 512M AUTOEXTEND ON NEXT 64M MAXSIZE UNLIMITED\n  LOGGING EXTENT MANAGEMENT LOCAL SEGMENT SPACE MANAGEMENT AUTO;\n", n, n.to_lowercase())), kv: vec![] },
            ];
            return Ok(ObjectDetailResponse { owner: "SYS".into(), name: n, object_type: "TABLESPACE".into(), active_tab: "datafiles".into(), tabs });
        }

        // Generic object detail (Indexes, Sequences, MViews, Types, Constraints, DB Links, etc.)
        let tabs = vec![
            ObjectDetailTab {
                tab_id: "info".into(), label: "Info".into(), kind: "kv".into(), columns: vec![], rows: vec![], text: None,
                kv: vec![
                    ("Owner".into(), s.clone()),
                    ("Object Name".into(), n.clone()),
                    ("Object Type".into(), ot.clone()),
                    ("Status".into(), "VALID".into()),
                    ("Created".into(), "2025-03-10 09:15:00".into()),
                    ("Last DDL Time".into(), "2026-11-28 14:22:09".into()),
                ],
            },
            ObjectDetailTab {
                tab_id: "script".into(), label: "Script".into(), kind: "code".into(), columns: vec![], rows: vec![],
                text: Some(format!("-- Oracle DDL for {} {}.{}\nCREATE {} {}.{} /* ... */;\n", ot, s, n, ot.trim_end_matches('S'), s, n)),
                kv: vec![],
            },
        ];
        Ok(ObjectDetailResponse { owner: s, name: n, object_type: ot, active_tab: "info".into(), tabs })
    }

    async fn primary_key_columns(&self, _schema: &str, table: &str) -> Result<Vec<String>> {
        let conn = self.conn.lock().unwrap();
        let table = super::sql_identifier(table);
        let (_, rows) =
            Self::run_sqlite_select(&conn, &format!("PRAGMA table_info({table})"), 200)?;
        let mut keys: Vec<_> = rows
            .iter()
            .filter_map(|row| {
                let position = row.get(5)?.as_i64()?;
                (position > 0).then_some((position, row.get(1)?.as_str()?.to_owned()))
            })
            .collect();
        keys.sort_unstable();
        Ok(keys.into_iter().map(|(_, name)| name).collect())
    }

    async fn edit_table_row(
        &self,
        schema: &str,
        table: &str,
        action: &str,
        keys: &HashMap<String, serde_json::Value>,
        values: &HashMap<String, serde_json::Value>,
    ) -> Result<String> {
        if self.read_only {
            return Err(anyhow!("Session is Read-Only: edits are disabled."));
        }
        if matches!(action, "update" | "delete") {
            let expected = self.primary_key_columns(schema, table).await?;
            if expected.is_empty()
                || keys.len() != expected.len()
                || expected
                    .iter()
                    .any(|column| !keys.keys().any(|key| key.eq_ignore_ascii_case(column)))
            {
                return Err(anyhow!(
                    "A complete primary key is required for {schema}.{table}"
                ));
            }
        }
        let sql = super::table_edit_sql(&super::sql_identifier(table), action, keys, values)?;
        let conn = self.conn.lock().unwrap();
        let affected = conn.execute(&sql, [])?;
        if affected == 0 {
            return Err(anyhow!("The selected row no longer exists"));
        }
        Ok(format!("{affected} row(s) affected on {table}"))
    }

    async fn compile_invalid_objects(&self, schema: &str) -> Result<serde_json::Value> {
        if self.read_only {
            return Err(anyhow!("Session is Read-Only: compiling invalid objects is disabled"));
        }
        let mut flag = self.invalid_recompiled.lock().unwrap();
        let compiled = if *flag { 0 } else { 1 };
        *flag = true;
        Ok(serde_json::json!({
            "schema": schema,
            "total": compiled,
            "compiled": compiled,
            "failed": 0,
            "message": format!("Compiled {} invalid object(s) in schema {}.", compiled, schema)
        }))
    }

    async fn get_sessions(&self, filter: Option<&str>) -> Result<serde_json::Value> {
        let sess = self.sessions.lock().unwrap();
        let f = filter.unwrap_or("").to_lowercase();
        let cols = vec![
            col("SID", "NUMBER"), col("SERIAL#", "NUMBER"), col("USERNAME", "VARCHAR2"),
            col("STATUS", "VARCHAR2"), col("OSUSER", "VARCHAR2"), col("MACHINE", "VARCHAR2"),
            col("PROGRAM", "VARCHAR2"), col("MODULE", "VARCHAR2"), col("EVENT", "VARCHAR2"),
            col("LAST_CALL_ET", "NUMBER"), col("BLOCKING_SESSION", "NUMBER"), col("TRACE", "VARCHAR2"),
        ];
        let rows: Vec<Vec<serde_json::Value>> = sess
            .iter()
            .filter(|s| {
                if f.is_empty() {
                    return true;
                }
                if f == "preset:toad" {
                    return s.program.to_lowercase().contains("toad")
                        || s.program.to_lowercase().contains("voad");
                }
                if f == "preset:wait_lock" {
                    return s.blocking_session.is_some();
                }
                if f == "preset:last_call_10m" {
                    return s.last_call_et > 600;
                }
                if f == "preset:active" {
                    return s.status == "ACTIVE";
                }
                if f == "preset:user" {
                    return !s.username.is_empty() && s.username != "SYS";
                }
                s.username.to_lowercase().contains(&f)
                    || s.osuser.to_lowercase().contains(&f)
                    || s.program.to_lowercase().contains(&f)
                    || s.machine.to_lowercase().contains(&f)
                    || s.status.to_lowercase().contains(&f)
                    || s.sid.to_string().contains(&f)
            })
            .map(|s| {
                vec![
                    serde_json::json!(s.sid),
                    serde_json::json!(s.serial),
                    serde_json::json!(s.username),
                    serde_json::json!(s.status),
                    serde_json::json!(s.osuser),
                    serde_json::json!(s.machine),
                    serde_json::json!(s.program),
                    serde_json::json!(s.module),
                    serde_json::json!(s.event),
                    serde_json::json!(s.last_call_et),
                    serde_json::json!(s.blocking_session),
                    serde_json::json!(if s.trace_enabled { "ON" } else { "OFF" }),
                ]
            })
            .collect();

        Ok(serde_json::json!({
            "sessions": { "columns": cols, "rows": rows },
            "locks": {
                "columns": [col("SID","NUMBER"), col("USERNAME","VARCHAR2"), col("TYPE","VARCHAR2"), col("OBJECT_NAME","VARCHAR2"), col("LMODE","VARCHAR2"), col("REQUEST","VARCHAR2"), col("BLOCK","VARCHAR2")],
                "rows": [
                    [115, "HR", "TX", "EMPLOYEES", "Exclusive (6)", "None (0)", "BLOCKING"],
                    [108, "HR", "TX", "EMPLOYEES", "None (0)", "Exclusive (6)", "WAITING (Blocked by 115)"],
                    [115, "HR", "TM", "EMPLOYEES", "Row Exclusive (3)", "None (0)", "NO"],
                ]
            },
            "rbs_usage": {
                "columns": [col("INST_ID","NUMBER"), col("SID","NUMBER"), col("SEGMENT_NAME","VARCHAR2"), col("TABLESPACE_NAME","VARCHAR2"), col("STATUS","VARCHAR2"), col("USED_UBLK","NUMBER"), col("START_TIME","VARCHAR2")],
                "rows": [
                    [1, 115, "_SYSSMU4_1948271$", "UNDOTBS1", "ONLINE", 18, "2026-12-08 07:42:10"],
                    [1, 108, "_SYSSMU7_3829104$", "UNDOTBS1", "ONLINE", 4, "2026-12-08 07:45:21"],
                ]
            },
            "waits": {
                "columns": [col("EVENT","VARCHAR2"), col("WAIT_CLASS","VARCHAR2"), col("SESSIONS","NUMBER"), col("TOTAL_WAIT_MS","NUMBER"), col("PCT_TIME","NUMBER")],
                "rows": [
                    ["enq: TX - row lock contention", "Application", 1, 742000, 62.4],
                    ["db file scattered read", "User I/O", 1, 48200, 18.9],
                    ["log file sync", "Commit", 2, 12400, 9.5],
                    ["SQL*Net message from client", "Idle", 3, 2410000, 9.2],
                ]
            }
        }))
    }

    async fn get_session_detail(&self, sid: i64) -> Result<serde_json::Value> {
        let sess = self.sessions.lock().unwrap();
        let s = sess
            .iter()
            .find(|x| x.sid == sid)
            .ok_or_else(|| anyhow!("Session SID {sid} not found"))?;
        Ok(serde_json::json!({
            "sid": s.sid,
            "serial": s.serial,
            "session_kv": [
                ["SID / Serial#", format!("{}, {}", s.sid, s.serial)],
                ["Username", &s.username],
                ["Status", &s.status],
                ["OS User", &s.osuser],
                ["Machine", &s.machine],
                ["Program", &s.program],
                ["Module", &s.module],
                ["Logon Time", &s.logon_time],
                ["Last Call (sec)", s.last_call_et.to_string()],
                ["SQL Trace", if s.trace_enabled { "ENABLED (10046)" } else { "DISABLED" }],
            ],
            "process_kv": [
                ["SPID (OS PID)", format!("{}", 14000 + s.sid)],
                ["PID", format!("{}", s.sid - 80)],
                ["PGA Used Mem", "14.8 MB"],
                ["PGA Alloc Mem", "22.4 MB"],
                ["Background", if s.username == "SYS" { "YES" } else { "NO" }],
            ],
            "io": [
                ["Block Gets", "1,482"],
                ["Consistent Gets", "42,910"],
                ["Physical Reads", "318"],
                ["Block Changes", "912"],
                ["Buffer Hit Ratio", "99.28%"],
            ],
            "waits": {
                "columns": [col("EVENT","VARCHAR2"), col("LAST_CALL_ET","NUMBER")],
                "rows": [[s.event, s.last_call_et]]
            },
            "rbs_usage": {
                "columns": [col("SEGMENT_NAME","VARCHAR2"), col("USED_UBLK","NUMBER")],
                "rows": if matches!(s.sid, 108 | 115) { vec![serde_json::json!(["_SYSSMU4_1948271$", 18])] } else { vec![] }
            },
            "current_statement": s.current_sql,
            "open_cursors": {
                "columns": [col("SID","NUMBER"), col("USER_NAME","VARCHAR2"), col("SQL_ID","VARCHAR2"), col("SQL_TEXT","VARCHAR2")],
                "rows": [
                    [s.sid, s.username, s.sql_id, s.current_sql],
                    [s.sid, s.username, "4a8b1c9d2e3f4", "SELECT department_id, department_name FROM departments ORDER BY 1"],
                ]
            },
            "access": {
                "columns": [col("SID","NUMBER"), col("OWNER","VARCHAR2"), col("TYPE","VARCHAR2"), col("OBJECT","VARCHAR2")],
                "rows": [
                    [s.sid, "HR", "TABLE", "EMPLOYEES"],
                    [s.sid, "HR", "TABLE", "DEPARTMENTS"],
                ]
            },
            "locks": {
                "columns": [col("TYPE","VARCHAR2"), col("OBJECT","VARCHAR2"), col("LMODE","VARCHAR2"), col("REQUEST","VARCHAR2"), col("BLOCK","VARCHAR2")],
                "rows": if s.sid == 115 || s.sid == 108 {
                    vec![vec![serde_json::json!("TX"), serde_json::json!("HR.EMPLOYEES"), serde_json::json!(if s.sid == 115 { "Exclusive (6)" } else { "None" }), serde_json::json!(if s.sid == 108 { "Exclusive (6)" } else { "None" }), serde_json::json!(if s.sid == 115 { "BLOCKING 108" } else { "BLOCKED BY 115" })]]
                } else { vec![] }
            },
            "long_ops": {
                "columns": [col("INST_ID","NUMBER"), col("SID","NUMBER"), col("OPNAME","VARCHAR2"), col("% COMPLETE","NUMBER"), col("ELAPSED_SEC","NUMBER"), col("TIME_REMAINING","NUMBER"), col("MESSAGE","VARCHAR2")],
                "rows": [
                    [1, s.sid, "Table Scan", 74.5, 42, 14, "Table Scan: HR.EMPLOYEES: 7450 out of 10000 Blocks done"]
                ]
            },
            "statistics": {
                "columns": [col("CLASS","VARCHAR2"), col("NAME","VARCHAR2"), col("VALUE","NUMBER")],
                "rows": [
                    ["User", "user calls", 348],
                    ["User", "user commits", 29],
                    ["User", "user rollbacks", 1],
                    ["SQL", "parse count (total)", 184],
                    ["SQL", "parse count (hard)", 6],
                    ["SQL", "execute count", 512],
                    ["Cache", "session logical reads", 44392],
                    ["Redo", "redo size (bytes)", 284920],
                ]
            }
        }))
    }

    async fn session_action(&self, sid: i64, serial: i64, action: &str) -> Result<String> {
        if self.read_only {
            return Err(anyhow!(
                "Session is Read-Only: session actions are disabled"
            ));
        }
        if !matches!(
            action,
            "kill"
                | "disconnect"
                | "cancel_sql"
                | "trace_on"
                | "trace_off"
                | "start_trace"
                | "stop_trace"
        ) {
            return Err(anyhow!("Unsupported session action: {action}"));
        }
        let mut sessions = self.sessions.lock().unwrap();
        let session = sessions
            .iter_mut()
            .find(|session| session.sid == sid && session.serial == serial)
            .ok_or_else(|| anyhow!("Session SID {sid}, serial {serial} not found"))?;
        match action {
            "kill" | "disconnect" => {
                session.status = "KILLED".into();
                session.blocking_session = None;
            }
            "cancel_sql" => {
                session.status = "INACTIVE".into();
                session.event = "SQL*Net message from client".into();
            }
            "trace_on" | "start_trace" => session.trace_enabled = true,
            "trace_off" | "stop_trace" => session.trace_enabled = false,
            _ => unreachable!(),
        }
        Ok(format!(
            "{action} completed for SID {sid}, serial {serial}."
        ))
    }

    async fn get_database_browser(&self) -> Result<serde_json::Value> {
        Ok(serde_json::json!({
            "active_tab": "pluggable",
            "overview": {
                "sga_total_mb": 2048,
                "sga_used_mb": 1412,
                "pga_target_mb": 768,
                "pga_used_mb": 312,
                "buffer_cache_hit": 99.4,
                "library_cache_hit": 98.9,
                "active_sessions": 4,
                "total_sessions": 6,
                "db_size_gb": 14.6,
                "uptime": "7d 14h 58m"
            },
            "pluggable_dbs": {
                "columns": [col("CON_ID","NUMBER"), col("NAME","VARCHAR2"), col("OPEN_MODE","VARCHAR2"), col("RESTRICTED","VARCHAR2"), col("TOTAL_SIZE_MB","NUMBER"), col("OPEN_TIME","VARCHAR2")],
                "rows": [
                    [2, "PDB$SEED", "READ ONLY", "NO", 1024, "2026-12-01 00:00:05"],
                    [3, "ORCL_SANDBOX", "READ WRITE", "NO", 4820, "2026-12-01 00:00:08"],
                    [4, "FINANCE_PDB", "READ WRITE", "NO", 8756, "2026-12-01 00:00:11"],
                ]
            },
            "instance": {
                "columns": [col("PARAMETER","VARCHAR2"), col("VALUE","VARCHAR2")],
                "rows": [
                    ["INSTANCE_NAME", "ORCL1"],
                    ["HOST_NAME", "oradb-sandbox-01"],
                    ["VERSION", "19.24.0.0.0"],
                    ["STATUS", "OPEN"],
                    ["ARCHIVER", "STARTED"],
                    ["LOGINS", "ALLOWED"],
                    ["DATABASE_STATUS", "ACTIVE"],
                    ["STARTUP_TIME", "2026-12-01 00:00:02"],
                ]
            },
            "database": {
                "columns": [col("PROPERTY","VARCHAR2"), col("VALUE","VARCHAR2")],
                "rows": [
                    ["DB_NAME", "ORCL"],
                    ["DB_UNIQUE_NAME", "ORCL_SANDBOX"],
                    ["LOG_MODE", "ARCHIVELOG"],
                    ["OPEN_MODE", "READ WRITE"],
                    ["DATABASE_ROLE", "PRIMARY"],
                    ["CHARACTERSET", "AL32UTF8"],
                    ["FLASHBACK_ON", "YES"],
                    ["CDB", "YES"],
                ]
            },
            "options": {
                "columns": [col("PARAMETER","VARCHAR2"), col("VALUE","VARCHAR2")],
                "rows": [
                    ["Partitioning", "TRUE"],
                    ["Advanced Compression", "TRUE"],
                    ["Real Application Clusters", "FALSE"],
                    ["In-Memory Column Store", "TRUE"],
                    ["Transparent Data Encryption", "TRUE"],
                    ["Spatial and Graph", "TRUE"],
                ]
            },
            "parameters": {
                "columns": [col("NAME","VARCHAR2"), col("VALUE","VARCHAR2"), col("ISDEFAULT","VARCHAR2"), col("DESCRIPTION","VARCHAR2")],
                "rows": [
                    ["db_block_size", "8192", "TRUE", "Size of database block in bytes"],
                    ["disk_asynch_io", "TRUE", "TRUE", "Use asynch I/O for random access devices"],
                    ["db_writer_processes", "2", "FALSE", "Number of background database writer processes"],
                    ["sga_target", "2G", "FALSE", "Target size of SGA"],
                    ["pga_aggregate_target", "768M", "FALSE", "Target size for the aggregate PGA memory"],
                    ["open_cursors", "300", "FALSE", "Max # cursors per session"],
                    ["processes", "300", "FALSE", "User processes"],
                    ["optimizer_mode", "ALL_ROWS", "TRUE", "Optimizer mode"],
                    ["undo_retention", "900", "TRUE", "Undo retention in seconds"],
                    ["audit_trail", "DB", "FALSE", "Enable system auditing"],
                ]
            },
            "redo_logs": {
                "columns": [col("GROUP#","NUMBER"), col("THREAD#","NUMBER"), col("SEQUENCE#","NUMBER"), col("SIZE_MB","NUMBER"), col("MEMBERS","NUMBER"), col("ARCHIVED","VARCHAR2"), col("STATUS","VARCHAR2")],
                "rows": [
                    [1, 1, 412, 200, 2, "YES", "INACTIVE"],
                    [2, 1, 413, 200, 2, "YES", "ACTIVE"],
                    [3, 1, 414, 200, 2, "NO", "CURRENT"],
                ]
            }
        }))
    }

    async fn get_tablespaces(&self) -> Result<serde_json::Value> {
        Ok(serde_json::json!({
            "active_tab": "space",
            "space": {
                "columns": [col("TABLESPACE_NAME","VARCHAR2"), col("STATUS","VARCHAR2"), col("CONTENTS","VARCHAR2"), col("TOTAL_MB","NUMBER"), col("USED_MB","NUMBER"), col("FREE_MB","NUMBER"), col("PCT_USED","NUMBER"), col("EXTENT_MGMT","VARCHAR2")],
                "rows": [
                    ["SYSTEM", "ONLINE", "PERMANENT", 1024, 742, 282, 72.5, "LOCAL"],
                    ["SYSAUX", "ONLINE", "PERMANENT", 1024, 610, 414, 59.6, "LOCAL"],
                    ["UNDOTBS1", "ONLINE", "UNDO", 512, 168, 344, 32.8, "LOCAL"],
                    ["TEMP", "ONLINE", "TEMPORARY", 512, 48, 464, 9.4, "LOCAL"],
                    ["USERS", "ONLINE", "PERMANENT", 512, 184, 328, 35.9, "LOCAL"],
                    ["DATA_TS", "ONLINE", "PERMANENT", 2048, 1792, 256, 87.5, "LOCAL"],
                    ["INDX_TS", "ONLINE", "PERMANENT", 1024, 496, 528, 48.4, "LOCAL"],
                ]
            },
            "files": {
                "columns": [col("FILE_ID","NUMBER"), col("TABLESPACE_NAME","VARCHAR2"), col("FILE_NAME","VARCHAR2"), col("SIZE_MB","NUMBER"), col("MAX_MB","NUMBER"), col("AUTOEXTEND","VARCHAR2"), col("STATUS","VARCHAR2")],
                "rows": [
                    [1, "SYSTEM", "/u01/app/oracle/oradata/ORCL/system01.dbf", 1024, 32768, "YES", "AVAILABLE"],
                    [2, "SYSAUX", "/u01/app/oracle/oradata/ORCL/sysaux01.dbf", 1024, 32768, "YES", "AVAILABLE"],
                    [3, "UNDOTBS1", "/u01/app/oracle/oradata/ORCL/undotbs01.dbf", 512, 16384, "YES", "AVAILABLE"],
                    [4, "USERS", "/u01/app/oracle/oradata/ORCL/users01.dbf", 512, 16384, "YES", "AVAILABLE"],
                    [5, "DATA_TS", "/u01/app/oracle/oradata/ORCL/data_ts01.dbf", 2048, 32768, "YES", "AVAILABLE"],
                    [6, "INDX_TS", "/u01/app/oracle/oradata/ORCL/indx_ts01.dbf", 1024, 16384, "YES", "AVAILABLE"],
                ]
            },
            "objects": {
                "columns": [col("TABLESPACE_NAME","VARCHAR2"), col("OWNER","VARCHAR2"), col("SEGMENT_NAME","VARCHAR2"), col("SEGMENT_TYPE","VARCHAR2"), col("EXTENTS","NUMBER"), col("MB","NUMBER")],
                "rows": [
                    ["USERS", "HR", "EMPLOYEES", "TABLE", 4, 2.5],
                    ["USERS", "HR", "DEPARTMENTS", "TABLE", 1, 0.25],
                    ["DATA_TS", "SALES", "ORDERS", "TABLE", 38, 640.0],
                    ["DATA_TS", "SALES", "ORDER_ITEMS", "TABLE", 64, 1152.0],
                    ["INDX_TS", "SALES", "PK_ORDERS", "INDEX", 18, 288.0],
                ]
            },
            "free_space": {
                "columns": [col("TABLESPACE_NAME","VARCHAR2"), col("FILE_ID","NUMBER"), col("FREE_MB","NUMBER")],
                "rows": [["SYSTEM", 1, 282], ["SYSAUX", 2, 414], ["UNDOTBS1", 3, 344], ["USERS", 4, 328], ["DATA_TS", 5, 256], ["INDX_TS", 6, 16]]
            },
            "io_stats": {
                "columns": [col("TABLESPACE_NAME","VARCHAR2"), col("FILE_ID","NUMBER"), col("PHYSICAL_READS","NUMBER"), col("PHYSICAL_WRITES","NUMBER"), col("AVG_READ_MS","NUMBER")],
                "rows": [["DATA_TS", 5, 148200, 54120, 3.2], ["INDX_TS", 6, 89400, 21900, 2.1], ["USERS", 4, 12850, 4810, 1.4]]
            }
        }))
    }

    async fn run_health_check(&self, checked_ids: Option<Vec<String>>) -> Result<HealthCheckRun> {
        let recompiled = *self.invalid_recompiled.lock().unwrap();
        let all_items = vec![
            HealthCheckItem {
                id: "hc_ts_space".into(),
                category: "Storage & Tablespaces".into(),
                name: "Tablespace Usage > 85%".into(),
                severity: "WARNING".into(),
                observed: "DATA_TS at 87.5% (1792 / 2048 MB)".into(),
                threshold: "< 85%".into(),
                recommendation: "Add a datafile or verify AUTOEXTEND headroom on DATA_TS.".into(),
                checked: true,
            },
            HealthCheckItem {
                id: "hc_invalid_objs".into(),
                category: "Schema Integrity".into(),
                name: "Invalid Database Objects".into(),
                severity: if recompiled { "OK" } else { "WARNING" }.into(),
                observed: if recompiled { "0 invalid objects".into() } else { "1 invalid object: HR.SYNC_LEGACY_AUDIT (PROCEDURE)".into() },
                threshold: "0".into(),
                recommendation: "Run Schema Browser -> Compile Invalid Objects to revalidate.".into(),
                checked: true,
            },
            HealthCheckItem {
                id: "hc_blocking_locks".into(),
                category: "Sessions & Locking".into(),
                name: "Blocking Row Lock Contention".into(),
                severity: "CRITICAL".into(),
                observed: "SID 115 (HR) is blocking SID 108 (HR) on HR.EMPLOYEES for 742s".into(),
                threshold: "0 blocking sessions > 60s".into(),
                recommendation: "Inspect SID 115 in Session Browser -> Locks and commit/kill idle blocker.".into(),
                checked: true,
            },
            HealthCheckItem {
                id: "hc_async_io".into(),
                category: "Database Probe — I/O".into(),
                name: "Async IO Check (DISK_ASYNCH_IO)".into(),
                severity: "OK".into(),
                observed: "DISK_ASYNCH_IO = TRUE".into(),
                threshold: "TRUE".into(),
                recommendation: "Keep DISK_ASYNCH_IO = TRUE for optimal DBWR throughput.".into(),
                checked: true,
            },
            HealthCheckItem {
                id: "hc_dbwr_slaves".into(),
                category: "Database Probe — Processes".into(),
                name: "DBWR Processes vs Slaves".into(),
                severity: "OK".into(),
                observed: "DB_WRITER_PROCESSES = 2, DBWR_IO_SLAVES = 0".into(),
                threshold: "Do not combine >1 DBWR with >0 slaves".into(),
                recommendation: "Healthy configuration.".into(),
                checked: true,
            },
            HealthCheckItem {
                id: "hc_buffer_hit".into(),
                category: "Memory & SGA".into(),
                name: "Buffer Cache Hit Ratio".into(),
                severity: "OK".into(),
                observed: "99.4%".into(),
                threshold: ">= 95%".into(),
                recommendation: "SGA buffer cache sizing is optimal.".into(),
                checked: true,
            },
            HealthCheckItem {
                id: "hc_fk_no_index".into(),
                category: "Schema Performance".into(),
                name: "Foreign Keys Without Indexes".into(),
                severity: "INFO".into(),
                observed: "ORDER_ITEMS.PRODUCT_ID has no supporting B-Tree index".into(),
                threshold: "0 unindexed FKs on high-DML tables".into(),
                recommendation: "Create index IDX_ORDER_ITEMS_PROD ON SALES.ORDER_ITEMS(PRODUCT_ID).".into(),
                checked: true,
            },
            HealthCheckItem {
                id: "hc_archivelog".into(),
                category: "Backup & Recovery".into(),
                name: "ARCHIVELOG & Flashback Mode".into(),
                severity: "OK".into(),
                observed: "ARCHIVELOG = YES, FLASHBACK_ON = YES".into(),
                threshold: "ARCHIVELOG enabled".into(),
                recommendation: "Point-in-time recovery ready.".into(),
                checked: true,
            },
        ];

        let items: Vec<HealthCheckItem> = if let Some(ids) = checked_ids {
            all_items.into_iter().filter(|i| ids.contains(&i.id)).collect()
        } else {
            all_items
        };
        Ok(HealthCheckRun {
            run_id: Uuid::new_v4().to_string(),
            timestamp: Utc::now().to_rfc3339(),
            database: "ORCL_SANDBOX".into(),
            summary_ok: items.iter().filter(|i| i.severity == "OK").count(),
            summary_warn: items.iter().filter(|i| i.severity == "WARNING").count(),
            summary_crit: items.iter().filter(|i| i.severity == "CRITICAL").count(),
            items,
        })
    }

    async fn object_search(
        &self,
        term: &str,
        schemas: &[String],
        search_objects: bool,
        search_columns: bool,
        search_source: bool,
    ) -> Result<Vec<serde_json::Value>> {
        let q = term.to_lowercase();
        if q.is_empty() {
            return Ok(vec![]);
        }
        let target_schemas = if schemas.is_empty() {
            vec!["HR".into(), "SCOTT".into(), "SALES".into()]
        } else {
            schemas.to_vec()
        };
        let mut hits = Vec::new();
        let conn = self.conn.lock().unwrap();

        for sc in &target_schemas {
            let cat = self.catalog_objects(sc);
            for (otype, name, status, extra) in cat {
                if search_objects && name.to_lowercase().contains(&q) {
                    hits.push(serde_json::json!({
                        "match_in": "Object Name",
                        "owner": sc,
                        "name": name,
                        "object_type": otype,
                        "detail": format!("Status: {} ({})", status, extra)
                    }));
                }
                if search_columns && otype == "TABLE" {
                    if let Ok((_, cols)) = Self::run_sqlite_select(&conn, &format!("PRAGMA table_info(\"{}\")", name), 100) {
                        for r in cols {
                            let cname = r.get(1).and_then(|v| v.as_str()).unwrap_or("");
                            if cname.to_lowercase().contains(&q) {
                                hits.push(serde_json::json!({
                                    "match_in": "Column Name",
                                    "owner": sc,
                                    "name": format!("{}.{}", name, cname),
                                    "object_type": "COLUMN",
                                    "detail": format!("Table {}.{}", sc, name)
                                }));
                            }
                        }
                    }
                }
                if search_source && matches!(otype.as_str(), "PROCEDURE" | "FUNCTION" | "PACKAGE" | "TRIGGER") {
                    let src = Self::sample_source(sc, &otype, &name);
                    if src.to_lowercase().contains(&q) {
                        let line_hit = src.lines().enumerate().find(|(_, l)| l.to_lowercase().contains(&q));
                        hits.push(serde_json::json!({
                            "match_in": "PL/SQL Source",
                            "owner": sc,
                            "name": name,
                            "object_type": otype,
                            "detail": line_hit.map(|(i, l)| format!("Line {}: {}", i + 1, l.trim())).unwrap_or_default()
                        }));
                    }
                }
            }
        }
        Ok(hits)
    }

    async fn compare_schemas(&self, source_schema: &str, target_schema: &str) -> Result<SchemaCompareResult> {
        let src_s = source_schema.to_uppercase();
        let tgt_s = target_schema.to_uppercase();
        let src_objs = self.catalog_objects(&src_s);
        let tgt_objs = self.catalog_objects(&tgt_s);

        let mut items = Vec::new();
        let mut sync_script = format!("-- Voad Compare Schemas Sync Script: {} -> {}\n-- Generated {}\n\n", src_s, tgt_s, Utc::now().to_rfc3339());
        let mut src_only = 0usize;
        let mut tgt_only = 0usize;
        let mut modified = 0usize;

        for (ot, name, _, _) in &src_objs {
            if !tgt_objs.iter().any(|(t2, n2, ..)| t2 == ot && n2 == name) {
                src_only += 1;
                let ddl = format!("-- Create {} {}.{} (present in {})\nCREATE {} {}.{} /* copy definition from {}.{} */;\n", ot, tgt_s, name, src_s, ot, tgt_s, name, src_s, name);
                sync_script.push_str(&ddl);
                sync_script.push('\n');
                items.push(SchemaDiffItem {
                    object_type: ot.clone(),
                    object_name: name.clone(),
                    diff_kind: "SOURCE_ONLY".into(),
                    detail: format!("Exists in {} only; missing in {}", src_s, tgt_s),
                    sync_sql: ddl,
                });
            } else {
                modified += 1;
                items.push(SchemaDiffItem {
                    object_type: ot.clone(),
                    object_name: name.clone(),
                    diff_kind: "IDENTICAL".into(),
                    detail: format!("Present in both {} and {}", src_s, tgt_s),
                    sync_sql: String::new(),
                });
            }
        }
        for (ot, name, _, _) in &tgt_objs {
            if !src_objs.iter().any(|(t2, n2, ..)| t2 == ot && n2 == name) {
                tgt_only += 1;
                let ddl = format!("-- Drop extra {} {}.{} (not in {})\nDROP {} {}.{};\n", ot, tgt_s, name, src_s, ot, tgt_s, name);
                sync_script.push_str(&ddl);
                sync_script.push('\n');
                items.push(SchemaDiffItem {
                    object_type: ot.clone(),
                    object_name: name.clone(),
                    diff_kind: "TARGET_ONLY".into(),
                    detail: format!("Exists in {} only; not in {}", tgt_s, src_s),
                    sync_sql: ddl,
                });
            }
        }

        let mut summary = HashMap::new();
        summary.insert("source_only".into(), src_only);
        summary.insert("target_only".into(), tgt_only);
        summary.insert("identical".into(), modified);
        Ok(SchemaCompareResult {
            source_schema: src_s,
            target_schema: tgt_s,
            summary,
            items,
            sync_script,
        })
    }

    async fn compare_data(
        &self,
        source_schema: &str,
        source_table: &str,
        target_schema: &str,
        target_table: &str,
    ) -> Result<DataCompareResult> {
        let conn = self.conn.lock().unwrap();
        let st = source_table.to_uppercase();
        let tt = target_table.to_uppercase();
        let (scols, srows) = Self::run_sqlite_select(&conn, &format!("SELECT * FROM \"{}\" LIMIT 200", st), 200)?;
        let (tcols, trows) = Self::run_sqlite_select(&conn, &format!("SELECT * FROM \"{}\" LIMIT 200", tt), 200)?;

        let row_to_obj = |cols: &[ColumnMeta], r: &[serde_json::Value]| -> serde_json::Value {
            let mut m = serde_json::Map::new();
            for (i, c) in cols.iter().enumerate() {
                m.insert(c.name.clone(), r.get(i).cloned().unwrap_or(serde_json::Value::Null));
            }
            serde_json::Value::Object(m)
        };

        let mut t_by_pk: HashMap<String, Vec<serde_json::Value>> = HashMap::new();
        for r in &trows {
            let key = r.first().map(|v| v.to_string()).unwrap_or_default();
            t_by_pk.insert(key, r.clone());
        }

        let mut matches = 0usize;
        let mut source_only = Vec::new();
        let mut differences = Vec::new();
        let mut sync = format!("-- Voad Compare Data Sync Script: {}.{} -> {}.{}\n", source_schema, st, target_schema, tt);
        let mut seen_pks = std::collections::HashSet::new();

        for r in &srows {
            let key = r.first().map(|v| v.to_string()).unwrap_or_default();
            seen_pks.insert(key.clone());
            if let Some(tr) = t_by_pk.get(&key) {
                if tr == r {
                    matches += 1;
                } else {
                    differences.push(serde_json::json!({
                        "pk": key,
                        "source": row_to_obj(&scols, r),
                        "target": row_to_obj(&tcols, tr)
                    }));
                    sync.push_str(&format!("-- UPDATE {}.{} WHERE PK = {};\n", target_schema, tt, key));
                }
            } else {
                source_only.push(row_to_obj(&scols, r));
                sync.push_str(&format!("-- INSERT INTO {}.{} (PK = {});\n", target_schema, tt, key));
            }
        }

        let mut target_only = Vec::new();
        for r in &trows {
            let key = r.first().map(|v| v.to_string()).unwrap_or_default();
            if !seen_pks.contains(&key) {
                target_only.push(row_to_obj(&tcols, r));
                sync.push_str(&format!("-- DELETE FROM {}.{} WHERE PK = {};\n", target_schema, tt, key));
            }
        }

        Ok(DataCompareResult {
            source_table: format!("{}.{}", source_schema.to_uppercase(), st),
            target_table: format!("{}.{}", target_schema.to_uppercase(), tt),
            source_count: srows.len(),
            target_count: trows.len(),
            matches_count: matches,
            source_only,
            target_only,
            differences,
            sync_script: sync,
        })
    }

    async fn export_ddl(&self, schema: &str, object_types: &[String], object_names: &[String]) -> Result<String> {
        let s = schema.to_uppercase();
        let types = if object_types.is_empty() {
            vec!["TABLES".into(), "VIEWS".into(), "PROCEDURES".into(), "FUNCTIONS".into(), "PACKAGES".into(), "TRIGGERS".into()]
        } else {
            object_types.to_vec()
        };
        let mut out = format!(
            "-- ============================================================\n\
             -- Voad Export DDL / Generate Schema Script\n\
             -- Schema: {}   Generated: {}\n\
             -- ============================================================\n\n",
            s,
            Utc::now().to_rfc3339()
        );
        for ot in types {
            let objs = self.list_objects(&s, &ot, None).await?;
            for obj in objs {
                if !object_names.is_empty() && !object_names.iter().any(|n| n.eq_ignore_ascii_case(&obj.name)) {
                    continue;
                }
                let det = self.get_object_detail(&s, &ot, &obj.name).await?;
                if let Some(tab) = det.tabs.iter().find(|t| t.tab_id == "script" || t.tab_id == "source") {
                    if let Some(txt) = &tab.text {
                        out.push_str(&format!("-- {} {}.{}\n", obj.object_type, s, obj.name));
                        out.push_str(txt);
                        out.push_str("\n\n");
                    }
                }
            }
        }
        Ok(out)
    }

    async fn verify_statement(&self, sql: &str) -> Result<()> {
        let sql = super::editor::verifiable_sql(sql)?;
        let db = self.conn.lock().unwrap();
        db.prepare(&Self::translate_oracle_sql(&sql))?;
        Ok(())
    }

    async fn schema_catalog(&self, owner: &str) -> Result<super::catalog::Catalog> {
        use super::catalog::{Catalog, Column, ForeignKey};
        let db = self.conn.lock().unwrap();
        let tables = Self::schema_tables(owner);
        let mut catalog = Catalog { owner: owner.into(), ..Catalog::default() };
        for table in &tables {
            let mut statement = db.prepare("SELECT name, type, pk FROM pragma_table_info(?1) ORDER BY cid")?;
            let columns = statement.query_map([table], |row| Ok(Column {
                name: row.get(0)?, data_type: row.get(1)?, primary: row.get::<_, i64>(2)? > 0,
            }))?.collect::<rusqlite::Result<Vec<_>>>()?;
            catalog.tables.insert((*table).into(), columns);
            let mut statement = db.prepare(
                "SELECT id, \"table\", \"from\", \"to\" FROM pragma_foreign_key_list(?1) ORDER BY id, seq",
            )?;
            let mut keys = std::collections::BTreeMap::<i64, ForeignKey>::new();
            for row in statement.query_map([table], |row| Ok((
                row.get::<_, i64>(0)?, row.get::<_, String>(1)?,
                row.get::<_, String>(2)?, row.get::<_, String>(3)?,
            )))? {
                let (id, target, source_column, target_column) = row?;
                if !tables.contains(&target.as_str()) { continue; }
                keys.entry(id).or_insert_with(|| ForeignKey {
                    name: format!("{table}/{id}"), from: (*table).into(), to: target, columns: Vec::new(),
                }).columns.push((source_column, target_column));
            }
            catalog.relations.extend(keys.into_values());
        }
        Ok(catalog)
    }

    async fn close(&self) -> Result<()> {
        Ok(())
    }
}
