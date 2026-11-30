//! Schema e acesso ao SQLite local.

use rusqlite::{params, Connection};
use std::path::Path;

const MIGRATIONS: &[&str] = &[r#"
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);

-- Catálogo do jogo (vem da wiki / snapshot embutido)
CREATE TABLE g_items (
    id INTEGER PRIMARY KEY,
    name_en TEXT NOT NULL,
    name_pt TEXT NOT NULL,
    grade TEXT NOT NULL,
    grade_rank INTEGER NOT NULL,
    gear TEXT NOT NULL,
    level INTEGER NOT NULL,
    icon TEXT,
    affix TEXT,
    unique_mod TEXT
);
CREATE TABLE g_item_mods (
    item_id INTEGER NOT NULL,
    src TEXT NOT NULL,          -- 'base' | 'inherent'
    stat TEXT NOT NULL,
    mod TEXT NOT NULL,          -- FLAT | ADDITIVE | MULTIPLICATIVE
    raw REAL NOT NULL
);
CREATE INDEX idx_g_item_mods ON g_item_mods(item_id);
CREATE TABLE g_heroes (
    hero_key INTEGER PRIMARY KEY,
    class TEXT NOT NULL,
    name_en TEXT NOT NULL,
    name_pt TEXT NOT NULL,
    main_gear TEXT NOT NULL,
    sub_gear TEXT NOT NULL,
    base_json TEXT NOT NULL,     -- {"AttackDamage": 2, ...} raw
    attribute_keys TEXT NOT NULL -- [101001, ...]
);
CREATE TABLE g_passives (
    key INTEGER PRIMARY KEY,
    stat TEXT,
    mod TEXT,
    value REAL,
    name_en TEXT,
    name_pt TEXT
);
CREATE TABLE g_runes (
    key INTEGER PRIMARY KEY,
    stat TEXT,
    name_en TEXT,
    name_pt TEXT,
    levels_json TEXT NOT NULL    -- [{"level":1,"value":30}, ...]
);

-- Estado da conta (substituído a cada importação do save)
CREATE TABLE inv_items (
    uid TEXT PRIMARY KEY,
    item_key INTEGER NOT NULL,
    location TEXT NOT NULL,      -- equipped | inventory | stash | trading | other
    hero_key INTEGER,
    slot INTEGER
);
CREATE TABLE inv_enchants (
    uid TEXT NOT NULL,
    ord INTEGER NOT NULL,
    stat TEXT NOT NULL,
    mod TEXT NOT NULL,
    raw REAL NOT NULL,
    tier INTEGER NOT NULL
);
CREATE INDEX idx_inv_enchants ON inv_enchants(uid);
CREATE TABLE acc_heroes (
    hero_key INTEGER PRIMARY KEY,
    unlocked INTEGER NOT NULL,
    equipped_json TEXT NOT NULL
);
CREATE TABLE acc_attributes (key INTEGER PRIMARY KEY, level INTEGER NOT NULL);
CREATE TABLE acc_runes (key INTEGER PRIMARY KEY, level INTEGER NOT NULL);

-- Dados do usuário (preservados entre importações)
CREATE TABLE item_flags (
    uid TEXT PRIMARY KEY,
    locked INTEGER NOT NULL DEFAULT 0,
    note TEXT NOT NULL DEFAULT ''
);
CREATE TABLE imports (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    file TEXT NOT NULL,
    imported_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime')),
    items INTEGER NOT NULL,
    heroes INTEGER NOT NULL,
    unknown_items INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE builds (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    hero_key INTEGER NOT NULL,
    objective TEXT NOT NULL,
    score REAL NOT NULL,
    build_json TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);
"#,
    r#"
ALTER TABLE g_items ADD COLUMN marketable INTEGER NOT NULL DEFAULT 0;
-- Preços do Mercado da Steam (via taskbarhero.wiki), por tipo de item
CREATE TABLE market_prices (
    item_key INTEGER PRIMARY KEY,
    currency INTEGER NOT NULL,
    lowest_cents INTEGER,
    median_cents INTEGER,
    fetched_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);
"#,
    r#"
-- Estágios (regiões) e seus monstros, com HP/ataque já escalados pelo nível
CREATE TABLE g_stages (
    key INTEGER PRIMARY KEY,
    act INTEGER NOT NULL,
    no INTEGER NOT NULL,
    level INTEGER NOT NULL,
    difficulty TEXT NOT NULL,
    type TEXT NOT NULL,
    name_en TEXT NOT NULL,
    name_pt TEXT NOT NULL,
    waves INTEGER NOT NULL,
    per_wave INTEGER NOT NULL,
    monsters_json TEXT NOT NULL,  -- [{name_en, name_pt, hp, atk, attack_speed, element, spawn_pct}]
    boss_json TEXT                -- mesmo formato, ou NULL
);
"#,
    r#"
-- Árvore de habilidades de cada herói e definição das habilidades ativas
ALTER TABLE g_heroes ADD COLUMN tree_json TEXT NOT NULL DEFAULT '[]';
CREATE TABLE g_skills (
    key INTEGER PRIMARY KEY,
    attribute_key INTEGER NOT NULL,
    def_json TEXT NOT NULL
);
"#,
    r#"
-- Posição do herói na formação do jogo (1 = primeiro); NULL = fora da formação
ALTER TABLE acc_heroes ADD COLUMN formation_pos INTEGER;
"#,
];

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    init(&conn)?;
    Ok(conn)
}

pub fn open_in_memory() -> rusqlite::Result<Connection> {
    let conn = Connection::open_in_memory()?;
    init(&conn)?;
    Ok(conn)
}

fn init(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
        conn.execute_batch(&format!("BEGIN; {sql} PRAGMA user_version = {}; COMMIT;", i + 1))?;
    }
    Ok(())
}

pub fn get_meta(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).ok()
}

pub fn set_meta(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO meta(key, value) VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}
