//! Regras de negócio: importação, consultas, otimização e análise.
//! Tudo aqui recebe `&Connection`, então pode ser testado sem o Tauri.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::gamedata::{FIXED_SLOTS, GRADES};
use crate::optimizer::{self, Goal, ItemCand, OptOptions, OptStats};
use crate::save::{self, ParsedSave};
use crate::stats::{self, format_mod, stat_type_name, Mod, ModKind, StatSet, Summary};

pub type Res<T> = Result<T, String>;

fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

// ---------------------------------------------------------------------------
// Tipos expostos ao frontend
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportInfo {
    pub file: String,
    pub imported_at: String,
    pub items: i64,
    pub heroes: i64,
    pub unknown_items: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStatus {
    pub game_data_source: String,
    pub game_items: i64,
    pub last_import: Option<ImportInfo>,
    pub default_save_path: Option<String>,
    pub default_save_exists: bool,
    pub db_path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModView {
    pub src: String,
    pub stat: String,
    pub kind: ModKind,
    pub raw: f64,
    pub display: String,
    pub tier: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemView {
    pub uid: String,
    pub item_key: i64,
    pub known: bool,
    pub name_en: String,
    pub name_pt: String,
    pub grade: String,
    pub grade_rank: i64,
    pub gear: String,
    pub level: i64,
    pub icon: Option<String>,
    pub unique_mod: Option<String>,
    pub marketable: bool,
    pub location: String,
    pub hero_key: Option<i64>,
    pub slot: Option<i64>,
    pub locked: bool,
    pub note: String,
    pub mods: Vec<ModView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeroView {
    pub hero_key: i64,
    pub class: String,
    pub name_en: String,
    pub name_pt: String,
    pub main_gear: String,
    pub sub_gear: String,
    pub unlocked: bool,
    /// Posição na formação do jogo (1 = primeiro), se estiver nela
    pub formation_pos: Option<i64>,
    pub equipped: Vec<Option<String>>,
    pub summary: Summary,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptimizeRequest {
    pub hero_key: i64,
    pub goal: Goal,
    #[serde(default)]
    pub include_other_heroes: bool,
    #[serde(default)]
    pub include_trading: bool,
    #[serde(default)]
    pub top_n: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PickView {
    pub slot: usize,
    pub gear: Option<String>,
    pub uid: Option<String>,
    pub item_key: Option<i64>,
    pub name_en: Option<String>,
    pub name_pt: Option<String>,
    pub grade: Option<String>,
    pub level: Option<i64>,
    pub icon: Option<String>,
    pub changed: bool,
    /// Herói que está usando este item hoje, se for outro
    pub taken_from_hero: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildView {
    pub picks: Vec<PickView>,
    pub summary: Summary,
    pub value: f64,
    pub meets: bool,
    pub delta_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OptimizeResponse {
    pub hero_key: i64,
    pub current: BuildView,
    pub builds: Vec<BuildView>,
    pub stats: OptStats,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemAdvice {
    pub uid: String,
    pub slot: Option<usize>,
    pub swap_delta_pct: Option<f64>,
    pub dominated_by: usize,
    pub usable_heroes: usize,
    pub verdict: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedBuild {
    pub id: i64,
    pub name: String,
    pub hero_key: i64,
    pub objective: String,
    pub score: f64,
    pub build: BuildView,
    pub created_at: String,
}

// ---------------------------------------------------------------------------
// Importação do save
// ---------------------------------------------------------------------------

pub fn import_save_file(conn: &mut Connection, path: &Path, password: Option<&str>) -> Res<ImportInfo> {
    let bytes = std::fs::read(path).map_err(|err| format!("Não foi possível ler {}: {err}", path.display()))?;
    let parsed = save::load(&bytes, password.filter(|p| !p.trim().is_empty()).unwrap_or(save::DEFAULT_PASSWORD))?;
    let file = path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    import_parsed(conn, &parsed, &file)
}

pub fn import_parsed(conn: &mut Connection, save: &ParsedSave, file: &str) -> Res<ImportInfo> {
    let mut equipped: HashMap<&str, (i64, usize)> = HashMap::new();
    for h in &save.heroes {
        for (slot, uid) in h.equipped.iter().enumerate() {
            if let Some(uid) = uid {
                equipped.entry(uid.as_str()).or_insert((h.hero_key, slot));
            }
        }
    }
    let stash: HashSet<&str> = save.stash.iter().map(|s| s.as_str()).collect();
    let inventory: HashSet<&str> = save.inventory.iter().map(|s| s.as_str()).collect();
    let trading: HashSet<&str> = save.trading.iter().map(|s| s.as_str()).collect();

    let tx = conn.transaction().map_err(e)?;
    tx.execute_batch(
        "DELETE FROM inv_items; DELETE FROM inv_enchants; DELETE FROM acc_heroes; DELETE FROM acc_attributes; DELETE FROM acc_runes;",
    )
    .map_err(e)?;
    let known: HashSet<i64> = {
        let mut st = tx.prepare("SELECT id FROM g_items").map_err(e)?;
        let rows = st.query_map([], |r| r.get(0)).map_err(e)?;
        rows.filter_map(Result::ok).collect()
    };
    let mut unknown = 0i64;
    let mut gear_items = 0i64;
    {
        let mut ins = tx
            .prepare("INSERT OR REPLACE INTO inv_items(uid, item_key, location, hero_key, slot) VALUES (?1, ?2, ?3, ?4, ?5)")
            .map_err(e)?;
        let mut ins_e = tx
            .prepare("INSERT INTO inv_enchants(uid, ord, stat, mod, raw, tier) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")
            .map_err(e)?;
        for it in &save.items {
            if !known.contains(&it.item_key) {
                // Materiais, caixas ou equipamentos novos que o catálogo ainda
                // não conhece (resolve com "Atualizar dados do jogo").
                unknown += 1;
                continue;
            }
            gear_items += 1;
            let u = it.uid.as_str();
            let (loc, hero, slot) = if let Some((h, s)) = equipped.get(u) {
                ("equipped", Some(*h), Some(*s as i64))
            } else if stash.contains(u) {
                ("stash", None, None)
            } else if inventory.contains(u) {
                ("inventory", None, None)
            } else if trading.contains(u) {
                ("trading", None, None)
            } else {
                ("other", None, None)
            };
            ins.execute(params![it.uid, it.item_key, loc, hero, slot]).map_err(e)?;
            for (ord, en) in it.enchants.iter().enumerate() {
                let Some(stat) = stat_type_name(en.stat_type) else { continue };
                ins_e
                    .execute(params![it.uid, ord as i64, stat, ModKind::from_int(en.mod_type).as_str(), en.value, en.tier])
                    .map_err(e)?;
            }
        }
        let mut ins_h = tx
            .prepare("INSERT OR REPLACE INTO acc_heroes(hero_key, unlocked, equipped_json, formation_pos) VALUES (?1, ?2, ?3, ?4)")
            .map_err(e)?;
        for h in &save.heroes {
            let pos = save.formation.iter().position(|k| *k == h.hero_key).map(|p| p as i64 + 1);
            ins_h
                .execute(params![h.hero_key, h.unlocked, serde_json::to_string(&h.equipped).map_err(e)?, pos])
                .map_err(e)?;
        }
        let mut ins_a = tx.prepare("INSERT OR REPLACE INTO acc_attributes(key, level) VALUES (?1, ?2)").map_err(e)?;
        for (k, l) in &save.attributes {
            ins_a.execute(params![k, l]).map_err(e)?;
        }
        let mut ins_r = tx.prepare("INSERT OR REPLACE INTO acc_runes(key, level) VALUES (?1, ?2)").map_err(e)?;
        for (k, l) in &save.runes {
            ins_r.execute(params![k, l]).map_err(e)?;
        }
    }
    tx.execute(
        "INSERT INTO imports(file, items, heroes, unknown_items) VALUES (?1, ?2, ?3, ?4)",
        params![file, gear_items, save.heroes.len() as i64, unknown],
    )
    .map_err(e)?;
    tx.commit().map_err(e)?;
    last_import(conn)?.ok_or_else(|| "importação não registrada".into())
}

fn last_import(conn: &Connection) -> Res<Option<ImportInfo>> {
    conn.query_row(
        "SELECT file, imported_at, items, heroes, unknown_items FROM imports ORDER BY id DESC LIMIT 1",
        [],
        |r| {
            Ok(ImportInfo {
                file: r.get(0)?,
                imported_at: r.get(1)?,
                items: r.get(2)?,
                heroes: r.get(3)?,
                unknown_items: r.get(4)?,
            })
        },
    )
    .optional()
    .map_err(e)
}

pub fn status(conn: &Connection, db_path: &str) -> Res<AppStatus> {
    let save_path = save::default_save_path();
    Ok(AppStatus {
        game_data_source: crate::db::get_meta(conn, "game_data_source").unwrap_or_default(),
        game_items: conn.query_row("SELECT COUNT(*) FROM g_items", [], |r| r.get(0)).map_err(e)?,
        last_import: last_import(conn)?,
        default_save_exists: save_path.as_ref().map(|p| p.exists()).unwrap_or(false),
        default_save_path: save_path.map(|p| p.to_string_lossy().to_string()),
        db_path: db_path.to_string(),
    })
}

// ---------------------------------------------------------------------------
// Leitura de itens e heróis
// ---------------------------------------------------------------------------

struct ItemData {
    view: ItemView,
    mods: Vec<Mod>,
    /// Itens com a mesma assinatura (mesmo ID e mesmos stats) são equivalentes
    sig: String,
}

fn signature(item_key: i64, mods: &[Mod]) -> String {
    let mut parts: Vec<String> = mods.iter().map(|m| format!("{}:{}:{}", m.stat, m.kind.as_str(), m.raw)).collect();
    parts.sort();
    format!("{item_key}|{}", parts.join(","))
}

fn load_items(conn: &Connection) -> Res<Vec<ItemData>> {
    let mut game_mods: HashMap<i64, Vec<(String, String, String, f64)>> = HashMap::new();
    {
        let mut st = conn
            .prepare("SELECT item_id, src, stat, mod, raw FROM g_item_mods WHERE item_id IN (SELECT item_key FROM inv_items)")
            .map_err(e)?;
        let rows = st
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .map_err(e)?;
        for row in rows {
            let (id, src, stat, m, raw) = row.map_err(e)?;
            game_mods.entry(id).or_default().push((src, stat, m, raw));
        }
    }
    let mut enchants: HashMap<String, Vec<(String, String, f64, i64)>> = HashMap::new();
    {
        let mut st = conn.prepare("SELECT uid, stat, mod, raw, tier FROM inv_enchants ORDER BY uid, ord").map_err(e)?;
        let rows = st
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .map_err(e)?;
        for row in rows {
            let (uid, stat, m, raw, tier) = row.map_err(e)?;
            enchants.entry(uid).or_default().push((stat, m, raw, tier));
        }
    }
    let mut st = conn
        .prepare(
            "SELECT i.uid, i.item_key, i.location, i.hero_key, i.slot,
                    g.id IS NOT NULL, COALESCE(g.name_en, ''), COALESCE(g.name_pt, ''), COALESCE(g.grade, 'COMMON'),
                    COALESCE(g.grade_rank, 0), COALESCE(g.gear, ''), COALESCE(g.level, 0), g.icon, g.unique_mod,
                    COALESCE(f.locked, 0), COALESCE(f.note, ''), COALESCE(g.marketable, 0)
             FROM inv_items i
             LEFT JOIN g_items g ON g.id = i.item_key
             LEFT JOIN item_flags f ON f.uid = i.uid
             ORDER BY g.grade_rank DESC, g.level DESC, g.name_en",
        )
        .map_err(e)?;
    let rows = st
        .query_map([], |r| {
            Ok(ItemView {
                uid: r.get(0)?,
                item_key: r.get(1)?,
                location: r.get(2)?,
                hero_key: r.get(3)?,
                slot: r.get(4)?,
                known: r.get(5)?,
                name_en: r.get(6)?,
                name_pt: r.get(7)?,
                grade: r.get(8)?,
                grade_rank: r.get(9)?,
                gear: r.get(10)?,
                level: r.get(11)?,
                icon: r.get(12)?,
                unique_mod: r.get(13)?,
                locked: r.get(14)?,
                note: r.get(15)?,
                marketable: r.get(16)?,
                mods: vec![],
            })
        })
        .map_err(e)?;
    let mut out = Vec::new();
    for row in rows {
        let mut view = row.map_err(e)?;
        if view.name_en.is_empty() {
            view.name_en = format!("Item #{}", view.item_key);
            view.name_pt = view.name_en.clone();
        }
        let mut mods = Vec::new();
        for (src, stat, m, raw) in game_mods.get(&view.item_key).into_iter().flatten() {
            let kind = ModKind::parse(m);
            if let Some(md) = Mod::new(stat, kind, *raw) {
                mods.push(md);
            }
            view.mods.push(ModView {
                src: src.clone(),
                stat: stat.clone(),
                kind,
                raw: *raw,
                display: format_mod(stat, kind, *raw),
                tier: None,
            });
        }
        for (stat, m, raw, tier) in enchants.get(&view.uid).into_iter().flatten() {
            let kind = ModKind::parse(m);
            if let Some(md) = Mod::new(stat, kind, *raw) {
                mods.push(md);
            }
            view.mods.push(ModView {
                src: "enchant".into(),
                stat: stat.clone(),
                kind,
                raw: *raw,
                display: format_mod(stat, kind, *raw),
                tier: Some(*tier),
            });
        }
        let sig = signature(view.item_key, &mods);
        out.push(ItemData { view, mods, sig });
    }
    Ok(out)
}

pub fn inventory(conn: &Connection) -> Res<Vec<ItemView>> {
    Ok(load_items(conn)?.into_iter().map(|i| i.view).collect())
}

struct HeroData {
    view: HeroView,
    base: serde_json::Map<String, serde_json::Value>,
    attribute_keys: Vec<i64>,
}

impl HeroData {
    fn slot_gear(&self, slot: usize) -> Option<&str> {
        match slot {
            0 => Some(self.view.main_gear.as_str()).filter(|s| !s.is_empty()),
            1 => Some(self.view.sub_gear.as_str()).filter(|s| !s.is_empty()),
            s => FIXED_SLOTS.get(s).copied().flatten(),
        }
    }
    fn accepts(&self, gear: &str) -> Option<usize> {
        (0..10).find(|s| self.slot_gear(*s) == Some(gear))
    }
}

fn load_heroes(conn: &Connection) -> Res<Vec<HeroData>> {
    let mut st = conn
        .prepare(
            "SELECT h.hero_key, h.class, h.name_en, h.name_pt, h.main_gear, h.sub_gear, h.base_json, h.attribute_keys,
                    COALESCE(a.unlocked, 0), COALESCE(a.equipped_json, '[]'), a.formation_pos
             FROM g_heroes h LEFT JOIN acc_heroes a ON a.hero_key = h.hero_key
             ORDER BY a.formation_pos IS NULL, a.formation_pos, COALESCE(a.unlocked, 0) DESC, h.hero_key",
        )
        .map_err(e)?;
    let rows = st
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, bool>(8)?,
                r.get::<_, String>(9)?,
                r.get::<_, Option<i64>>(10)?,
            ))
        })
        .map_err(e)?;
    let mut out = Vec::new();
    for row in rows {
        let (hero_key, class, name_en, name_pt, main_gear, sub_gear, base, attrs, unlocked, equipped, formation_pos) =
            row.map_err(e)?;
        let mut equipped: Vec<Option<String>> = serde_json::from_str(&equipped).unwrap_or_default();
        equipped.resize(10, None);
        out.push(HeroData {
            view: HeroView {
                hero_key,
                class,
                name_en,
                name_pt,
                main_gear,
                sub_gear,
                unlocked,
                formation_pos,
                equipped,
                summary: Summary::default(),
            },
            base: serde_json::from_str(&base).unwrap_or_default(),
            attribute_keys: serde_json::from_str(&attrs).unwrap_or_default(),
        });
    }
    Ok(out)
}

/// Mods fora dos itens: base do herói, passivas da árvore e runas da conta.
fn hero_backdrop(conn: &Connection, hero: &HeroData) -> Res<Vec<Mod>> {
    hero_backdrop_opt(conn, hero, true)
}

fn hero_backdrop_opt(conn: &Connection, hero: &HeroData, with_passives: bool) -> Res<Vec<Mod>> {
    let mut mods = Vec::new();
    for (stat, v) in &hero.base {
        if let Some(m) = Mod::new(stat, ModKind::Flat, v.as_f64().unwrap_or(0.0)) {
            mods.push(m);
        }
    }
    let levels: HashMap<i64, i64> = {
        let mut st = conn.prepare("SELECT key, level FROM acc_attributes").map_err(e)?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(e)?;
        rows.filter_map(Result::ok).collect()
    };
    let mut st = conn.prepare("SELECT stat, mod, value FROM g_passives WHERE key = ?1").map_err(e)?;
    for key in hero.attribute_keys.iter().filter(|_| with_passives) {
        let lvl = levels.get(key).copied().unwrap_or(0);
        if lvl <= 0 {
            continue;
        }
        let row: Option<(Option<String>, Option<String>, f64)> =
            st.query_row([key], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional().map_err(e)?;
        if let Some((Some(stat), m, value)) = row {
            if let Some(md) = Mod::new(&stat, ModKind::parse(m.as_deref().unwrap_or("FLAT")), value * lvl as f64) {
                mods.push(md);
            }
        }
    }
    // Runas da conta (valem para todos os heróis)
    let mut st = conn
        .prepare("SELECT g.stat, g.levels_json, a.level FROM acc_runes a JOIN g_runes g ON g.key = a.key WHERE a.level > 0")
        .map_err(e)?;
    let rows = st
        .query_map([], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))
        .map_err(e)?;
    for row in rows {
        let (stat, levels_json, level) = row.map_err(e)?;
        let Some(stat) = stat else { continue };
        let (target, kind) = match stat.as_str() {
            "AllHeroAttackDamage" => ("AttackDamage", ModKind::Flat),
            "AllHeroAttackDamagePercent" => ("AttackDamage", ModKind::Additive),
            "AllHeroArmor" => ("Armor", ModKind::Flat),
            "AllHeroArmorPercent" => ("Armor", ModKind::Additive),
            "AllHeroAttackSpeed" => ("AttackSpeed", ModKind::Additive),
            "AllHeroMoveSpeed" => ("MovementSpeed", ModKind::Additive),
            "IncreaseExpAmount" | "IncreaseGoldAmount" | "AdditionalExp" | "AdditionalGold" => (stat.as_str(), ModKind::Flat),
            _ => continue,
        };
        let lv: Vec<serde_json::Value> = serde_json::from_str(&levels_json).unwrap_or_default();
        let mut seen = HashSet::new();
        let mut raw = 0.0;
        for l in lv {
            let lvl = l["level"].as_f64().unwrap_or(0.0) as i64;
            if lvl <= level && seen.insert(lvl) {
                raw += l["value"].as_f64().unwrap_or(0.0);
            }
        }
        if let Some(md) = Mod::new(target, kind, raw) {
            mods.push(md);
        }
    }
    Ok(mods)
}

fn build_mods(backdrop: &[Mod], picks: &[Option<String>], items: &HashMap<&str, &ItemData>) -> Vec<Mod> {
    let mut mods = backdrop.to_vec();
    for uid in picks.iter().flatten() {
        if let Some(it) = items.get(uid.as_str()) {
            mods.extend(it.mods.iter().copied());
        }
    }
    mods
}

pub fn heroes(conn: &Connection) -> Res<Vec<HeroView>> {
    let items = load_items(conn)?;
    let by_uid: HashMap<&str, &ItemData> = items.iter().map(|i| (i.view.uid.as_str(), i)).collect();
    let mut out = Vec::new();
    for h in load_heroes(conn)? {
        let bd = hero_backdrop(conn, &h)?;
        let mut v = h.view.clone();
        v.summary = stats::summarize(&build_mods(&bd, &h.view.equipped, &by_uid), 50.0);
        out.push(v);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Otimização
// ---------------------------------------------------------------------------

fn make_build(
    picks: &[Option<String>],
    hero: &HeroData,
    backdrop: &[Mod],
    items: &HashMap<&str, &ItemData>,
    goal: &Goal,
    current_value: Option<f64>,
) -> BuildView {
    // Se o item sugerido é idêntico ao que o herói já usa no slot, mantém o atual
    let picks: Vec<Option<String>> = (0..10)
        .map(|slot| {
            let pick = picks.get(slot).cloned().flatten();
            let cur = hero.view.equipped[slot].as_deref();
            match (&pick, cur) {
                (Some(p), Some(c)) if p != c && items.get(p.as_str()).map(|i| &i.sig) == items.get(c).map(|i| &i.sig) => {
                    Some(c.to_string())
                }
                _ => pick,
            }
        })
        .collect();
    let picks = &picks[..];
    let mods = build_mods(backdrop, picks, items);
    let (value, meets) = optimizer::evaluate(&mods, goal);
    let picks = (0..10)
        .map(|slot| {
            let uid = picks.get(slot).cloned().flatten();
            let it = uid.as_deref().and_then(|u| items.get(u));
            let taken = it.and_then(|i| i.view.hero_key).filter(|h| *h != hero.view.hero_key);
            PickView {
                slot,
                gear: hero.slot_gear(slot).map(String::from),
                changed: uid != hero.view.equipped[slot],
                item_key: it.map(|i| i.view.item_key),
                name_en: it.map(|i| i.view.name_en.clone()),
                name_pt: it.map(|i| i.view.name_pt.clone()),
                grade: it.map(|i| i.view.grade.clone()),
                level: it.map(|i| i.view.level),
                icon: it.and_then(|i| i.view.icon.clone()),
                taken_from_hero: taken,
                uid,
            }
        })
        .collect();
    BuildView {
        picks,
        summary: stats::summarize(&mods, goal.stage_level),
        value,
        meets,
        delta_pct: current_value.filter(|c| *c > 0.0).map(|c| (value / c - 1.0) * 100.0),
    }
}

fn slot_candidates(hero: &HeroData, items: &[ItemData], keep: impl Fn(&ItemData) -> bool) -> Vec<Vec<ItemCand>> {
    (0..10)
        .map(|slot| {
            let Some(gear) = hero.slot_gear(slot) else { return vec![] };
            // Entre itens idênticos o otimizador fica com o primeiro da lista:
            // o que o herói já usa neste slot, depois um livre, por último um de outro herói.
            let mut list: Vec<&ItemData> =
                items.iter().filter(|i| i.view.known && i.view.gear == gear && keep(i)).collect();
            let rank = |i: &ItemData| {
                if hero.view.equipped[slot].as_deref() == Some(i.view.uid.as_str()) {
                    0
                } else if i.view.hero_key.is_none() {
                    1
                } else if i.view.hero_key == Some(hero.view.hero_key) {
                    2
                } else {
                    3
                }
            };
            list.sort_by_key(|i| rank(i));
            list.into_iter().map(|i| ItemCand { id: i.view.uid.clone(), mods: i.mods.clone() }).collect()
        })
        .collect()
}

pub fn optimize(conn: &Connection, req: &OptimizeRequest) -> Res<OptimizeResponse> {
    let heroes = load_heroes(conn)?;
    let hero = heroes.iter().find(|h| h.view.hero_key == req.hero_key).ok_or("Herói não encontrado")?;
    let items = load_items(conn)?;
    let by_uid: HashMap<&str, &ItemData> = items.iter().map(|i| (i.view.uid.as_str(), i)).collect();
    let backdrop = hero_backdrop(conn, hero)?;

    let slots = slot_candidates(hero, &items, |i| {
        (req.include_trading || i.view.location != "trading")
            && (req.include_other_heroes || i.view.hero_key.is_none() || i.view.hero_key == Some(hero.view.hero_key))
    });

    let current = make_build(&hero.view.equipped, hero, &backdrop, &by_uid, &req.goal, None);
    let opts = OptOptions { top_n: req.top_n.unwrap_or(5).clamp(1, 20), ..Default::default() };
    let (found, info) = optimizer::optimize(&backdrop, &slots, &req.goal, &opts);
    let builds = found
        .iter()
        .map(|b| make_build(&b.picks, hero, &backdrop, &by_uid, &req.goal, Some(current.value)))
        .collect();
    Ok(OptimizeResponse { hero_key: hero.view.hero_key, current, builds, stats: info })
}

// ---------------------------------------------------------------------------
// Análise de itens: upgrade / manter / descartável
// ---------------------------------------------------------------------------

/// Para cada item: (quantos itens do mesmo tipo o dominam em todos os stats,
/// quantos heróis desbloqueados podem usar o tipo). Se o primeiro número for
/// maior ou igual ao segundo, o item nunca é necessário: é descartável.
fn discard_info(heroes: &[HeroData], items: &[ItemData]) -> Vec<(usize, usize)> {
    let any_unlocked = heroes.iter().any(|h| h.view.unlocked);
    let pool: Vec<&HeroData> = heroes.iter().filter(|h| h.view.unlocked || !any_unlocked).collect();
    let all = StatSet::all();
    let accs: Vec<stats::Acc> = items.iter().map(|i| all.acc_from(&i.mods)).collect();
    let mut by_gear: HashMap<&str, Vec<usize>> = HashMap::new();
    for (idx, it) in items.iter().enumerate() {
        by_gear.entry(it.view.gear.as_str()).or_default().push(idx);
    }
    items
        .iter()
        .enumerate()
        .map(|(idx, it)| {
            let v = &it.view;
            let dominated = by_gear
                .get(v.gear.as_str())
                .map(|same| {
                    same.iter()
                        .filter(|&&j| j != idx)
                        .filter(|&&j| v.unique_mod.is_none() || items[j].view.unique_mod == v.unique_mod)
                        .filter(|&&j| accs[j].dominates(&accs[idx]))
                        .count()
                })
                .unwrap_or(0);
            let usable = pool.iter().filter(|h| h.accepts(&v.gear).is_some()).count();
            (dominated, usable)
        })
        .collect()
}

pub fn analyze(conn: &Connection, hero_key: i64, goal: &Goal) -> Res<Vec<ItemAdvice>> {
    let heroes = load_heroes(conn)?;
    let hero = heroes.iter().find(|h| h.view.hero_key == hero_key).ok_or("Herói não encontrado")?;
    let items = load_items(conn)?;
    let by_uid: HashMap<&str, &ItemData> = items.iter().map(|i| (i.view.uid.as_str(), i)).collect();
    let backdrop = hero_backdrop(conn, hero)?;
    let current_mods = build_mods(&backdrop, &hero.view.equipped, &by_uid);
    let (current_value, _) = optimizer::evaluate(&current_mods, goal);

    let discard = discard_info(&heroes, &items);

    let mut out = Vec::with_capacity(items.len());
    for (idx, it) in items.iter().enumerate() {
        let v = &it.view;
        let slot = if v.known { hero.accepts(&v.gear) } else { None };
        let swap_delta_pct = slot.and_then(|s| {
            if hero.view.equipped[s].as_deref() == Some(v.uid.as_str()) {
                return None;
            }
            let mut picks = hero.view.equipped.clone();
            picks[s] = Some(v.uid.clone());
            let (val, _) = optimizer::evaluate(&build_mods(&backdrop, &picks, &by_uid), goal);
            (current_value > 0.0).then(|| (val / current_value - 1.0) * 100.0)
        });
        let (dominated_by, usable_heroes) = discard[idx];
        let verdict = if v.location == "equipped" {
            "equipped"
        } else if v.locked {
            "locked"
        } else if swap_delta_pct.map(|d| d > 0.05).unwrap_or(false) {
            "upgrade"
        } else if v.known && usable_heroes > 0 && dominated_by >= usable_heroes {
            "discard"
        } else {
            "keep"
        };
        out.push(ItemAdvice {
            uid: v.uid.clone(),
            slot,
            swap_delta_pct,
            dominated_by,
            usable_heroes,
            verdict: verdict.into(),
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Dados do usuário
// ---------------------------------------------------------------------------

pub fn set_item_flag(conn: &Connection, uid: &str, locked: bool, note: &str) -> Res<()> {
    conn.execute(
        "INSERT INTO item_flags(uid, locked, note) VALUES (?1, ?2, ?3)
         ON CONFLICT(uid) DO UPDATE SET locked = excluded.locked, note = excluded.note",
        params![uid, locked, note],
    )
    .map_err(e)?;
    Ok(())
}

pub fn save_build(conn: &Connection, name: &str, hero_key: i64, objective: &str, build: &BuildView) -> Res<i64> {
    conn.execute(
        "INSERT INTO builds(name, hero_key, objective, score, build_json) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![name, hero_key, objective, build.value, serde_json::to_string(build).map_err(e)?],
    )
    .map_err(e)?;
    Ok(conn.last_insert_rowid())
}

pub fn list_builds(conn: &Connection) -> Res<Vec<SavedBuild>> {
    let mut st = conn
        .prepare("SELECT id, name, hero_key, objective, score, build_json, created_at FROM builds ORDER BY id DESC")
        .map_err(e)?;
    let rows = st
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, f64>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
            ))
        })
        .map_err(e)?;
    let mut out = Vec::new();
    for row in rows {
        let (id, name, hero_key, objective, score, json, created_at) = row.map_err(e)?;
        if let Ok(build) = serde_json::from_str(&json) {
            out.push(SavedBuild { id, name, hero_key, objective, score, build, created_at });
        }
    }
    Ok(out)
}

pub fn delete_build(conn: &Connection, id: i64) -> Res<()> {
    conn.execute("DELETE FROM builds WHERE id = ?1", [id]).map_err(e)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Configurador automático: papel por classe + distribuição de itens entre heróis
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatGain {
    pub label: String,
    pub gain_pct: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoHero {
    pub hero_key: i64,
    pub role: String,
    pub reason: String,
    pub goal: Goal,
    pub current: BuildView,
    pub suggested: BuildView,
    /// Ganho no objetivo do herói com um pouco a mais de cada stat
    pub priorities: Vec<StatGain>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoResponse {
    pub heroes: Vec<AutoHero>,
    pub rounds: usize,
}

/// Papel, peso do DPS (0 = só sobrevivência, 1 = só dano) e justificativa.
pub fn class_profile(class: &str) -> (&'static str, f64, &'static str) {
    match class {
        "Knight" => (
            "Tanque",
            0.35,
            "Tem a maior vida e armadura base do jogo, além de passivas de bloqueio e redução de dano. É quem segura a linha de frente, então a prioridade é sobreviver sem zerar o dano.",
        ),
        "Priest" => (
            "Suporte",
            0.5,
            "Cura e bênçãos só ajudam o time se ele estiver vivo. Equilíbrio entre dano e sobrevivência.",
        ),
        "Slayer" => (
            "Lutador",
            0.7,
            "Corpo a corpo com vida razoável e o maior dano crítico base (180%). Foco em dano, com resistência para aguentar o contato.",
        ),
        "Ranger" => (
            "Dano à distância",
            0.85,
            "Ataca de longe com a maior velocidade de ataque, mas tem pouca vida. Dano em primeiro lugar, com o mínimo de sobrevivência para estágios altos.",
        ),
        "Hunter" => (
            "Dano à distância",
            0.85,
            "Besteiro de alta chance crítica e torretas. Frágil, então o foco é dano com um pouco de sobrevivência.",
        ),
        "Sorcerer" => (
            "Dano em área",
            0.85,
            "Magias em área com o maior dano crítico de passiva, mas a menor vida e armadura do jogo. Foco em dano, com o mínimo de proteção.",
        ),
        _ => ("Geral", 0.6, "Classe sem perfil definido: equilíbrio entre dano e sobrevivência."),
    }
}

fn stat_priorities(mods: &[Mod], goal: &Goal) -> Vec<StatGain> {
    let (base, _) = optimizer::evaluate(mods, goal);
    let mut out: Vec<StatGain> = [
        ("Chance crítica +5%", "CriticalChance", ModKind::Flat, 50.0),
        ("Dano crítico +50%", "CriticalDamage", ModKind::Flat, 500.0),
        ("Vel. de ataque +10%", "AttackSpeed", ModKind::Additive, 100.0),
        ("Dano de ataque +10%", "AttackDamage", ModKind::Additive, 100.0),
        ("Vida máx. +10%", "MaxHp", ModKind::Additive, 100.0),
        ("Armadura +10%", "Armor", ModKind::Additive, 100.0),
    ]
    .iter()
    .filter_map(|(label, stat, kind, raw)| {
        let mut m = mods.to_vec();
        m.push(Mod::new(stat, *kind, *raw)?);
        let (v, _) = optimizer::evaluate(&m, goal);
        Some(StatGain { label: label.to_string(), gain_pct: if base > 0.0 { (v / base - 1.0) * 100.0 } else { 0.0 } })
    })
    .collect();
    out.sort_by(|a, b| b.gain_pct.total_cmp(&a.gain_pct));
    out
}

pub fn auto_configure(conn: &Connection, stage_level: f64, include_trading: bool) -> Res<AutoResponse> {
    let heroes = load_heroes(conn)?;
    let active: Vec<&HeroData> = heroes.iter().filter(|h| h.view.unlocked).collect();
    if active.is_empty() {
        return Err("Nenhum herói desbloqueado. Importe o save primeiro.".into());
    }
    let items = load_items(conn)?;
    let by_uid: HashMap<&str, &ItemData> = items.iter().map(|i| (i.view.uid.as_str(), i)).collect();
    let n = active.len();
    let mut backdrops = Vec::with_capacity(n);
    let mut goals = Vec::with_capacity(n);
    for h in &active {
        backdrops.push(hero_backdrop(conn, h)?);
        let (_, w, _) = class_profile(&h.view.class);
        goals.push(Goal { objective: optimizer::Objective::Balanced { dps_weight: w }, stage_level, min_ehp: None });
    }
    // Quem depende mais de dano escolhe primeiro na 1ª rodada; depois cada
    // herói é reotimizado com os itens que os outros não estão usando, até estabilizar.
    // Heróis na formação escolhem antes dos reservas
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|a, b| {
        let fa = active[*a].view.formation_pos.unwrap_or(i64::MAX);
        let fb = active[*b].view.formation_pos.unwrap_or(i64::MAX);
        fa.cmp(&fb).then(class_profile(&active[*b].view.class).1.total_cmp(&class_profile(&active[*a].view.class).1))
    });
    let mut assign: Vec<Vec<Option<String>>> = vec![vec![None; 10]; n];
    let opts = OptOptions { top_n: 1, ..Default::default() };
    let mut rounds = 0;
    for _ in 0..5 {
        rounds += 1;
        let mut changed = false;
        for &i in &order {
            let taken: HashSet<String> = assign
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .flat_map(|(_, a)| a.iter().flatten().cloned())
                .collect();
            let slots = slot_candidates(active[i], &items, |it| {
                !taken.contains(&it.view.uid) && (include_trading || it.view.location != "trading")
            });
            let (found, _) = optimizer::optimize(&backdrops[i], &slots, &goals[i], &opts);
            let picks = found.into_iter().next().map(|b| b.picks).unwrap_or_else(|| vec![None; 10]);
            if picks != assign[i] {
                assign[i] = picks;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // Troca entre itens idênticos não muda nada: se um herói recebeu a cópia
    // que está com outro e o seu próprio item equivalente foi para lá, desfaz a troca.
    let sig = |uid: &str| by_uid.get(uid).map(|i| i.sig.as_str());
    loop {
        let mut changed = false;
        for i in 0..n {
            for s in 0..10 {
                let (Some(x), Some(y)) = (assign[i][s].clone(), active[i].view.equipped[s].clone()) else { continue };
                if x == y || sig(&x) != sig(&y) {
                    continue;
                }
                if let Some((j, t)) =
                    (0..n).flat_map(|j| (0..10).map(move |t| (j, t))).find(|(j, t)| assign[*j][*t].as_deref() == Some(y.as_str()))
                {
                    assign[j][t] = Some(x.clone());
                }
                assign[i][s] = Some(y);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut out = Vec::with_capacity(n);
    for (i, h) in active.iter().enumerate() {
        let (role, _, reason) = class_profile(&h.view.class);
        let current = make_build(&h.view.equipped, h, &backdrops[i], &by_uid, &goals[i], None);
        let suggested = make_build(&assign[i], h, &backdrops[i], &by_uid, &goals[i], Some(current.value));
        let priorities = stat_priorities(&build_mods(&backdrops[i], &assign[i], &by_uid), &goals[i]);
        out.push(AutoHero {
            hero_key: h.view.hero_key,
            role: role.into(),
            reason: reason.into(),
            goal: goals[i].clone(),
            current,
            suggested,
            priorities,
        });
    }
    Ok(AutoResponse { heroes: out, rounds })
}

// ---------------------------------------------------------------------------
// Mercado da Steam
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketItem {
    pub uid: String,
    pub item_key: i64,
    pub name_en: String,
    pub name_pt: String,
    pub grade: String,
    pub gear: String,
    pub level: i64,
    pub location: String,
    pub hero_key: Option<i64>,
    pub locked: bool,
    pub marketable: bool,
    pub lowest_cents: Option<i64>,
    pub median_cents: Option<i64>,
    pub discardable: bool,
    pub steam_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketReport {
    pub currency: Option<i64>,
    pub fetched_at: Option<String>,
    pub total_cents: i64,
    pub discardable_cents: i64,
    pub priced_items: usize,
    pub marketable_items: usize,
    pub items: Vec<MarketItem>,
}

fn title_case(grade: &str) -> String {
    let mut c = grade.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase(),
        None => String::new(),
    }
}

fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Link de busca no Mercado da Steam. No mercado, o nome segue o formato
/// "Nome (Raridade) X", em que X é uma letra de variante.
pub fn steam_search_url(name_en: &str, grade: &str) -> String {
    format!(
        "https://steamcommunity.com/market/search?appid={}&q={}",
        crate::market::STEAM_APP_ID,
        url_encode(&format!("\"{} ({})\"", name_en, title_case(grade)))
    )
}

/// Tipos de item do inventário que podem ser negociados (para buscar preço).
pub fn marketable_keys(conn: &Connection) -> Res<Vec<i64>> {
    let mut st = conn
        .prepare("SELECT DISTINCT i.item_key FROM inv_items i JOIN g_items g ON g.id = i.item_key WHERE g.marketable = 1")
        .map_err(e)?;
    let rows = st.query_map([], |r| r.get(0)).map_err(e)?;
    Ok(rows.filter_map(Result::ok).collect())
}

pub fn store_prices(conn: &mut Connection, currency: i64, prices: &[crate::market::Price]) -> Res<usize> {
    let tx = conn.transaction().map_err(e)?;
    {
        let mut st = tx
            .prepare(
                "INSERT INTO market_prices(item_key, currency, lowest_cents, median_cents, fetched_at)
                 VALUES (?1, ?2, ?3, ?4, datetime('now', 'localtime'))
                 ON CONFLICT(item_key) DO UPDATE SET currency = excluded.currency, lowest_cents = excluded.lowest_cents,
                     median_cents = excluded.median_cents, fetched_at = excluded.fetched_at",
            )
            .map_err(e)?;
        for p in prices {
            st.execute(params![p.item_key, currency, p.lowest_cents, p.median_cents]).map_err(e)?;
        }
    }
    tx.commit().map_err(e)?;
    Ok(prices.len())
}

pub fn market_report(conn: &Connection) -> Res<MarketReport> {
    let heroes = load_heroes(conn)?;
    let items = load_items(conn)?;
    let discard = discard_info(&heroes, &items);
    let mut prices: HashMap<i64, (i64, Option<i64>, Option<i64>, String)> = HashMap::new();
    {
        let mut st = conn.prepare("SELECT item_key, currency, lowest_cents, median_cents, fetched_at FROM market_prices").map_err(e)?;
        let rows = st
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))))
            .map_err(e)?;
        for row in rows {
            let (k, v) = row.map_err(e)?;
            prices.insert(k, v);
        }
    }
    let mut out = Vec::new();
    let (mut currency, mut fetched_at) = (None, None::<String>);
    for (idx, it) in items.iter().enumerate() {
        let v = &it.view;
        let price = prices.get(&v.item_key);
        if !v.marketable && price.is_none() {
            continue;
        }
        if let Some((c, _, _, f)) = price {
            currency = Some(*c);
            if fetched_at.as_deref().map(|x| f.as_str() > x).unwrap_or(true) {
                fetched_at = Some(f.clone());
            }
        }
        let (dom, usable) = discard[idx];
        out.push(MarketItem {
            uid: v.uid.clone(),
            item_key: v.item_key,
            name_en: v.name_en.clone(),
            name_pt: v.name_pt.clone(),
            grade: v.grade.clone(),
            gear: v.gear.clone(),
            level: v.level,
            location: v.location.clone(),
            hero_key: v.hero_key,
            locked: v.locked,
            marketable: v.marketable,
            lowest_cents: price.and_then(|p| p.1),
            median_cents: price.and_then(|p| p.2),
            discardable: v.location != "equipped" && !v.locked && usable > 0 && dom >= usable,
            steam_url: steam_search_url(&v.name_en, &v.grade),
        });
    }
    let value = |m: &MarketItem| m.lowest_cents.or(m.median_cents).unwrap_or(0);
    out.sort_by(|a, b| value(b).cmp(&value(a)).then(b.grade.cmp(&a.grade)));
    Ok(MarketReport {
        currency,
        fetched_at,
        total_cents: out.iter().map(value).sum(),
        discardable_cents: out.iter().filter(|m| m.discardable).map(value).sum(),
        priced_items: out.iter().filter(|m| m.lowest_cents.is_some() || m.median_cents.is_some()).count(),
        marketable_items: out.iter().filter(|m| m.marketable).count(),
        items: out,
    })
}

// ---------------------------------------------------------------------------
// Regiões: quais heróis rendem mais em cada estágio
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StageEval {
    pub key: i64,
    pub act: i64,
    pub no: i64,
    pub level: i64,
    pub difficulty: String,
    pub kind: String,
    pub name_en: String,
    pub name_pt: String,
    pub waves: i64,
    pub per_wave: i64,
    pub elements: Vec<String>,
    pub boss_name_pt: Option<String>,
    /// Sua formação atual lutando junta
    pub formation: Option<crate::regions::HeroStage>,
    /// Cada herói sozinho
    pub ranking: Vec<crate::regions::HeroStage>,
    /// Melhor grupo possível (entre os heróis desbloqueados) que aguenta
    pub party: Vec<i64>,
    pub party_clear_secs: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeroRegionSummary {
    pub hero_key: i64,
    pub dps: f64,
    pub aoe_dps: f64,
    pub max_hp: f64,
    /// Estágio mais alto que o herói aguenta sozinho (veredito ok ou fácil)
    pub best_stage: Option<i64>,
    pub best_stage_name_pt: Option<String>,
    pub best_stage_level: Option<i64>,
    pub best_stage_difficulty: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegionReport {
    pub use_suggested: bool,
    pub party_size: usize,
    /// Heróis da formação considerados (na ordem do jogo)
    pub formation: Vec<i64>,
    /// Estágio mais alto que a formação aguenta
    pub formation_best_stage: Option<i64>,
    pub reference_stage: Option<i64>,
    /// Fator aplicado às margens para que o estágio de referência seja "aguenta"
    pub calibration: f64,
    pub heroes: Vec<HeroRegionSummary>,
    pub stages: Vec<StageEval>,
}

fn party_size(conn: &Connection) -> Res<usize> {
    let mut st = conn
        .prepare("SELECT g.levels_json, a.level FROM acc_runes a JOIN g_runes g ON g.key = a.key WHERE g.stat = 'UnlockArrangeSlotCount' AND a.level > 0")
        .map_err(e)?;
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).map_err(e)?;
    let mut extra = 0.0;
    for row in rows {
        let (json, level) = row.map_err(e)?;
        let lv: Vec<serde_json::Value> = serde_json::from_str(&json).unwrap_or_default();
        let mut seen = HashSet::new();
        for l in lv {
            let n = l["level"].as_f64().unwrap_or(0.0) as i64;
            if n <= level && seen.insert(n) {
                extra += l["value"].as_f64().unwrap_or(1.0);
            }
        }
    }
    Ok(2 + extra.round().max(0.0) as usize)
}

struct StageRow {
    key: i64,
    act: i64,
    no: i64,
    level: i64,
    difficulty: String,
    kind: String,
    name_en: String,
    name_pt: String,
    waves: i64,
    per_wave: i64,
    monsters: Vec<crate::regions::Enemy>,
    boss: Option<crate::regions::Enemy>,
}

fn load_stages(conn: &Connection) -> Res<Vec<StageRow>> {
    let mut st = conn
        .prepare(
            "SELECT key, act, no, level, difficulty, type, name_en, name_pt, waves, per_wave, monsters_json, boss_json
             FROM g_stages ORDER BY level, key",
        )
        .map_err(e)?;
    let rows = st
        .query_map([], |r| {
            Ok(StageRow {
                key: r.get(0)?,
                act: r.get(1)?,
                no: r.get(2)?,
                level: r.get(3)?,
                difficulty: r.get(4)?,
                kind: r.get(5)?,
                name_en: r.get(6)?,
                name_pt: r.get(7)?,
                waves: r.get(8)?,
                per_wave: r.get(9)?,
                monsters: serde_json::from_str(&r.get::<_, String>(10)?).unwrap_or_default(),
                boss: r.get::<_, Option<String>>(11)?.and_then(|b| serde_json::from_str(&b).ok()),
            })
        })
        .map_err(e)?;
    rows.collect::<Result<_, _>>().map_err(e)
}

fn combinations(n: usize, k: usize) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    let mut cur = Vec::new();
    fn rec(start: usize, n: usize, k: usize, cur: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        if cur.len() == k {
            out.push(cur.clone());
            return;
        }
        for i in start..n {
            cur.push(i);
            rec(i + 1, n, k, cur, out);
            cur.pop();
        }
    }
    rec(0, n, k.min(n), &mut cur, &mut out);
    out
}

pub fn region_report(conn: &Connection, use_suggested: bool, reference_stage: Option<i64>) -> Res<RegionReport> {
    use crate::regions::{evaluate_group, verdict_for, Fighter, HeroStage, StageInput};
    let heroes = load_heroes(conn)?;
    let active: Vec<&HeroData> = heroes.iter().filter(|h| h.view.unlocked).collect();
    if active.is_empty() {
        return Err("Nenhum herói desbloqueado. Importe o save primeiro.".into());
    }
    let items = load_items(conn)?;
    let by_uid: HashMap<&str, &ItemData> = items.iter().map(|i| (i.view.uid.as_str(), i)).collect();
    let suggested: HashMap<i64, Vec<Option<String>>> = if use_suggested {
        auto_configure(conn, 50.0, false)?
            .heroes
            .into_iter()
            .map(|h| (h.hero_key, h.suggested.picks.into_iter().map(|p| p.uid).collect()))
            .collect()
    } else {
        HashMap::new()
    };
    let slots = skill_slots(conn)?;
    let mut fighters: Vec<(i64, Fighter)> = Vec::with_capacity(active.len());
    for h in &active {
        let picks = suggested.get(&h.view.hero_key).unwrap_or(&h.view.equipped);
        fighters.push((h.view.hero_key, hero_fighter(conn, h, picks, &by_uid, slots)?));
    }
    let size = party_size(conn)?;
    // Formação: heróis desbloqueados na ordem do jogo, até o número de vagas
    let mut formation: Vec<usize> = (0..active.len()).filter(|i| active[*i].view.formation_pos.is_some()).collect();
    formation.sort_by_key(|i| active[*i].view.formation_pos);
    formation.truncate(size);
    let stages = load_stages(conn)?;
    let input = |s: &StageRow| -> (Vec<crate::regions::Enemy>, Option<crate::regions::Enemy>) { (s.monsters.clone(), s.boss.clone()) };
    let worst = |h: &HeroStage| [h.wave_margin, h.boss_margin].into_iter().flatten().fold(f64::INFINITY, f64::min);

    // Calibração: a formação limpa o estágio de referência, então ele precisa dar margem ≥ 1
    let mut calibration = 1.0;
    if let (Some(rk), false) = (reference_stage, formation.is_empty()) {
        if let Some(s) = stages.iter().find(|s| s.key == rk) {
            let (m, b) = input(s);
            let st = StageInput { level: s.level as f64, waves: s.waves as f64, per_wave: s.per_wave as f64, monsters: &m, boss: b.as_ref() };
            let group: Vec<&Fighter> = formation.iter().map(|i| &fighters[*i].1).collect();
            let w = worst(&evaluate_group(0, &group, &st, 1.0));
            // pequena folga para o próprio estágio de referência contar como "aguenta"
            if w.is_finite() && w > 0.0 && w < 1.05 {
                calibration = 1.05 / w;
            }
        }
    }

    let combos = combinations(fighters.len(), size);
    let viable = |v: &str| v == "facil" || v == "ok";
    let mut out = Vec::with_capacity(stages.len());
    for s in &stages {
        let (m, b) = input(s);
        let st = StageInput { level: s.level as f64, waves: s.waves as f64, per_wave: s.per_wave as f64, monsters: &m, boss: b.as_ref() };
        let mut ranking: Vec<HeroStage> = fighters.iter().map(|(k, f)| evaluate_group(*k, &[f], &st, calibration)).collect();
        ranking.sort_by(|a, b| {
            viable(&b.verdict)
                .cmp(&viable(&a.verdict))
                .then_with(|| if viable(&a.verdict) { a.clear_secs.total_cmp(&b.clear_secs) } else { worst(b).total_cmp(&worst(a)) })
        });
        let formation_eval = (!formation.is_empty()).then(|| {
            let group: Vec<&Fighter> = formation.iter().map(|i| &fighters[*i].1).collect();
            evaluate_group(0, &group, &st, calibration)
        });
        // Melhor grupo: entre todas as combinações do tamanho permitido, o mais rápido que aguenta
        let mut best: Option<(Vec<usize>, HeroStage)> = None;
        for c in &combos {
            let group: Vec<&Fighter> = c.iter().map(|i| &fighters[*i].1).collect();
            let ev = evaluate_group(0, &group, &st, calibration);
            if !viable(&ev.verdict) {
                continue;
            }
            if best.as_ref().map(|(_, b)| ev.clear_secs < b.clear_secs).unwrap_or(true) {
                best = Some((c.clone(), ev));
            }
        }
        let mut elements: Vec<String> = m.iter().chain(b.iter()).map(|x| x.element.clone()).collect();
        elements.sort();
        elements.dedup();
        out.push(StageEval {
            key: s.key,
            act: s.act,
            no: s.no,
            level: s.level,
            difficulty: s.difficulty.clone(),
            kind: s.kind.clone(),
            name_en: s.name_en.clone(),
            name_pt: s.name_pt.clone(),
            waves: s.waves,
            per_wave: s.per_wave,
            elements,
            boss_name_pt: b.as_ref().map(|x| if x.name_pt.is_empty() { x.name_en.clone() } else { x.name_pt.clone() }),
            formation: formation_eval,
            party: best.as_ref().map(|(c, _)| c.iter().map(|i| fighters[*i].0).collect()).unwrap_or_default(),
            party_clear_secs: best.map(|(_, ev)| ev.clear_secs),
            ranking,
        });
    }
    let heroes_out = fighters
        .iter()
        .map(|(k, f)| {
            let best = out
                .iter()
                .filter(|s| s.ranking.iter().any(|h| h.hero_key == *k && viable(&h.verdict)))
                .max_by_key(|s| (s.level, s.key));
            HeroRegionSummary {
                hero_key: *k,
                dps: f.dps,
                aoe_dps: f.aoe_dps,
                max_hp: f.hp,
                best_stage: best.map(|s| s.key),
                best_stage_name_pt: best.map(|s| if s.name_pt.is_empty() { s.name_en.clone() } else { s.name_pt.clone() }),
                best_stage_level: best.map(|s| s.level),
                best_stage_difficulty: best.map(|s| s.difficulty.clone()),
            }
        })
        .collect();
    let formation_best_stage = out
        .iter()
        .filter(|s| s.formation.as_ref().map(|f| viable(&f.verdict)).unwrap_or(false))
        .max_by_key(|s| (s.level, s.key))
        .map(|s| s.key);
    let _ = verdict_for;
    Ok(RegionReport {
        use_suggested,
        party_size: size,
        formation: formation.iter().map(|i| fighters[*i].0).collect(),
        formation_best_stage,
        reference_stage,
        calibration,
        heroes: heroes_out,
        stages: out,
    })
}

// ---------------------------------------------------------------------------
// Habilidades: distribuição recomendada de pontos e ativas para as vagas
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillNodeView {
    pub key: i64,
    pub active: bool,
    pub name_pt: String,
    pub name_en: String,
    pub detail: String,
    pub category: Option<crate::skills::Category>,
    pub tier: i64,
    pub group_req: i64,
    pub max_level: i64,
    pub current_level: i64,
    pub recommended_level: i64,
    pub equipped_recommended: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillPlan {
    pub hero_key: i64,
    pub role: String,
    pub budget: i64,
    pub current_points: i64,
    pub slots: usize,
    pub nodes: Vec<SkillNodeView>,
    pub current: crate::skills::Evaluation,
    pub recommended: crate::skills::Evaluation,
    pub delta_pct: f64,
}

fn skill_slots(conn: &Connection) -> Res<usize> {
    let extra: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(a.level), 0) FROM acc_runes a JOIN g_runes g ON g.key = a.key WHERE g.stat = 'UnlockSkillSlotCount'",
            [],
            |r| r.get(0),
        )
        .map_err(e)?;
    Ok(2 + extra.max(0) as usize)
}

fn load_tree(conn: &Connection, hero_key: i64) -> Res<Vec<crate::skills::TreeNode>> {
    use crate::skills::{NodeKind, SkillDef, TreeNode};
    let tree: Vec<serde_json::Value> = {
        let json: String = conn
            .query_row("SELECT tree_json FROM g_heroes WHERE hero_key = ?1", [hero_key], |r| r.get(0))
            .map_err(e)?;
        serde_json::from_str(&json).unwrap_or_default()
    };
    let mut nodes = Vec::new();
    for x in &tree {
        let Some(key) = x["key"].as_i64() else { continue };
        let group_req = x["groupReq"].as_f64().unwrap_or(0.0) as i64;
        let max_level = x["maxLevel"].as_f64().unwrap_or(1.0) as i64;
        let kind = if x["type"].as_str() == Some("ACTIVESKILL") {
            let def: Option<SkillDef> = conn
                .query_row("SELECT def_json FROM g_skills WHERE attribute_key = ?1", [key], |r| r.get::<_, String>(0))
                .optional()
                .map_err(e)?
                .and_then(|j| serde_json::from_str(&j).ok());
            match def {
                Some(d) => NodeKind::Active(d),
                None => continue,
            }
        } else {
            let row: Option<(Option<String>, Option<String>, f64, Option<String>)> = conn
                .query_row("SELECT stat, mod, value, name_pt FROM g_passives WHERE key = ?1", [key], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })
                .optional()
                .map_err(e)?;
            match row {
                Some((Some(stat), m, value, name_pt)) => NodeKind::Passive {
                    stat,
                    kind: ModKind::parse(m.as_deref().unwrap_or("FLAT")),
                    value,
                    name_pt: name_pt.unwrap_or_default(),
                },
                _ => continue,
            }
        };
        nodes.push(TreeNode { key, group_req, max_level, kind });
    }

    Ok(nodes)
}

fn current_skill_levels(conn: &Connection, nodes: &[crate::skills::TreeNode]) -> Res<HashMap<i64, i64>> {
    let mut st = conn.prepare("SELECT key, level FROM acc_attributes").map_err(e)?;
    let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).map_err(e)?;
    let keys: HashSet<i64> = nodes.iter().map(|n| n.key).collect();
    Ok(rows.filter_map(Result::ok).filter(|(k, l)| keys.contains(k) && *l > 0).collect())
}

/// Combatente com o DPS que o herói tem hoje, contando as habilidades ativas
/// nos níveis do save (as melhores que cabem nas vagas).
fn hero_fighter(
    conn: &Connection,
    hero: &HeroData,
    picks: &[Option<String>],
    by_uid: &HashMap<&str, &ItemData>,
    slots: usize,
) -> Res<crate::regions::Fighter> {
    let full = build_mods(&hero_backdrop(conn, hero)?, picks, by_uid);
    let mut f = crate::regions::Fighter::from_mods(&full);
    let nodes = load_tree(conn, hero.view.hero_key)?;
    if !nodes.is_empty() {
        let fixed = build_mods(&hero_backdrop_opt(conn, hero, false)?, picks, by_uid);
        let levels = current_skill_levels(conn, &nodes)?;
        let planner = crate::skills::Planner { fixed: &fixed, nodes: &nodes, slots, dps_weight: 1.0, stage_level: 50.0 };
        let ev = planner.evaluate(&levels);
        f.dps = ev.dps.max(f.dps);
        f.aoe_dps = ev.aoe_dps;
    }
    Ok(f)
}

pub fn skill_plan(conn: &Connection, hero_key: i64, budget: Option<i64>, slots: Option<usize>, use_suggested: bool) -> Res<SkillPlan> {
    use crate::skills::{NodeKind, Planner};
    let heroes = load_heroes(conn)?;
    let hero = heroes.iter().find(|h| h.view.hero_key == hero_key).ok_or("Herói não encontrado")?;
    let items = load_items(conn)?;
    let by_uid: HashMap<&str, &ItemData> = items.iter().map(|i| (i.view.uid.as_str(), i)).collect();
    let picks: Vec<Option<String>> = if use_suggested {
        auto_configure(conn, 50.0, false)
            .ok()
            .and_then(|a| a.heroes.into_iter().find(|h| h.hero_key == hero_key))
            .map(|h| h.suggested.picks.into_iter().map(|p| p.uid).collect())
            .unwrap_or_else(|| hero.view.equipped.clone())
    } else {
        hero.view.equipped.clone()
    };
    let fixed = build_mods(&hero_backdrop_opt(conn, hero, false)?, &picks, &by_uid);

    let nodes = load_tree(conn, hero_key)?;
    let current_levels = current_skill_levels(conn, &nodes)?;
    let current_points: i64 = current_levels.values().sum();
    let budget = budget.filter(|b| *b > 0).unwrap_or(current_points).min(nodes.iter().map(|n| n.max_level).sum());
    let slots = slots.filter(|s| *s > 0).unwrap_or(skill_slots(conn)?);
    let (role, w, _) = class_profile(&hero.view.class);
    let planner = Planner { fixed: &fixed, nodes: &nodes, slots, dps_weight: w, stage_level: 50.0 };
    let rec_levels = planner.plan(budget);
    let current = planner.evaluate(&current_levels);
    let recommended = planner.evaluate(&rec_levels);

    let mut tiers: Vec<i64> = nodes.iter().map(|n| n.group_req).collect();
    tiers.sort();
    tiers.dedup();
    let views = nodes
        .iter()
        .map(|n| {
            let (active, name_pt, name_en, detail, category) = match &n.kind {
                NodeKind::Active(d) => (
                    true,
                    if d.name_pt.is_empty() { d.name_en.clone() } else { d.name_pt.clone() },
                    d.name_en.clone(),
                    {
                        let desc = if d.desc_pt.is_empty() { &d.desc_en } else { &d.desc_pt };
                        let v = rec_levels.get(&n.key).copied().unwrap_or(1).max(1);
                        let val = d.levels.get((v - 1) as usize).copied().unwrap_or(0.0);
                        let pct = desc.contains("{0}%");
                        let shown = if pct { val / 10.0 } else { val };
                        let s = if (shown - shown.round()).abs() < 1e-9 { format!("{}", shown.round()) } else { format!("{shown:.1}") };
                        desc.replace("{0}", &s)
                    },
                    Some(d.category()),
                ),
                NodeKind::Passive { stat, kind, value, name_pt } => (
                    false,
                    if name_pt.is_empty() { stat.clone() } else { name_pt.clone() },
                    stat.clone(),
                    match kind {
                        ModKind::Flat => format!("{} por nível", crate::stats::format_mod(stat, *kind, *value)),
                        ModKind::Additive => format!("{} aumentado por nível", crate::stats::format_mod(stat, *kind, *value)),
                        ModKind::Multiplicative => format!("{} multiplicativo por nível", crate::stats::format_mod(stat, *kind, *value)),
                    },
                    None,
                ),
            };
            SkillNodeView {
                key: n.key,
                active,
                name_pt,
                name_en,
                detail,
                category,
                tier: tiers.iter().position(|t| *t == n.group_req).unwrap_or(0) as i64 + 1,
                group_req: n.group_req,
                max_level: n.max_level,
                current_level: current_levels.get(&n.key).copied().unwrap_or(0),
                recommended_level: rec_levels.get(&n.key).copied().unwrap_or(0),
                equipped_recommended: recommended.equipped.contains(&n.key),
            }
        })
        .collect();
    let delta_pct = if current.score > 0.0 { (recommended.score / current.score - 1.0) * 100.0 } else { 0.0 };
    Ok(SkillPlan { hero_key, role: role.into(), budget, current_points, slots, nodes: views, current, recommended, delta_pct })
}

pub fn grades() -> Vec<&'static str> {
    GRADES.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::optimizer::Objective;
    use crate::save::{SaveEnchant, SaveHero, SaveItem};

    fn setup() -> Connection {
        let mut conn = crate::db::open_in_memory().unwrap();
        crate::gamedata::ensure_loaded(&mut conn).unwrap();
        conn
    }

    fn ids_for(conn: &Connection, gear: &str, n: usize) -> Vec<i64> {
        let mut st = conn.prepare("SELECT id FROM g_items WHERE gear = ?1 ORDER BY level, id").unwrap();
        let v: Vec<i64> = st.query_map([gear], |r| r.get(0)).unwrap().filter_map(Result::ok).collect();
        // pega itens espalhados entre os níveis
        (0..n).map(|i| v[i * (v.len() - 1) / (n - 1).max(1)]).collect()
    }

    #[test]
    fn import_optimize_analyze() {
        let mut conn = setup();
        let mut items = Vec::new();
        let mut uid = 1_000_000_000_000_000u64;
        let mut next = |key: i64, enchants: Vec<SaveEnchant>| {
            uid += 1;
            items.push(SaveItem { uid: uid.to_string(), item_key: key, enchants });
            uid.to_string()
        };
        let swords = ids_for(&conn, "SWORD", 3);
        let shields = ids_for(&conn, "SHIELD", 2);
        let helmets = ids_for(&conn, "HELMET", 2);
        let rings = ids_for(&conn, "RING", 2);
        let weak_sword = next(swords[0], vec![]);
        let _mid_sword = next(swords[1], vec![]);
        let _best_sword = next(swords[2], vec![SaveEnchant { stat_type: 3, mod_type: 0, value: 50.0, tier: 1 }]);
        let shield = next(shields[0], vec![]);
        let _shield2 = next(shields[1], vec![]);
        let _h1 = next(helmets[0], vec![]);
        let _h2 = next(helmets[1], vec![]);
        let _r1 = next(rings[0], vec![]);
        let _r2 = next(rings[1], vec![]);
        let save = ParsedSave {
            items,
            heroes: vec![SaveHero {
                hero_key: 101,
                unlocked: true,
                equipped: {
                    let mut v = vec![None; 10];
                    v[0] = Some(weak_sword.clone());
                    v[1] = Some(shield.clone());
                    v
                },
            }],
            attributes: vec![(101001, 3)],
            runes: vec![],
            inventory: vec![],
            stash: vec![],
            trading: vec![],
            formation: vec![101],
        };
        let info = import_parsed(&mut conn, &save, "teste.es3").unwrap();
        assert_eq!(info.items, 9);
        assert_eq!(info.unknown_items, 0);

        let inv = inventory(&conn).unwrap();
        assert_eq!(inv.len(), 9);
        let ws = inv.iter().find(|i| i.uid == weak_sword).unwrap();
        assert_eq!(ws.location, "equipped");
        assert!(ws.mods.iter().any(|m| m.src == "base" && m.stat == "AttackDamage"));

        let goal = Goal { objective: Objective::Dps, stage_level: 50.0, min_ehp: None };
        let res = optimize(&conn, &OptimizeRequest { hero_key: 101, goal: goal.clone(), include_other_heroes: false, include_trading: false, top_n: Some(3) }).unwrap();
        let best = &res.builds[0];
        assert!(best.value >= res.current.value);
        assert!(best.delta_pct.unwrap() > 0.0, "a espada de nível alto deve aumentar o DPS");
        assert!(best.picks[0].changed);

        let advice = analyze(&conn, 101, &goal).unwrap();
        let w = advice.iter().find(|a| a.uid == weak_sword).unwrap();
        assert_eq!(w.verdict, "equipped");
        assert!(advice.iter().any(|a| a.verdict == "upgrade"));

        // Reimportação preserva flags do usuário
        set_item_flag(&conn, &weak_sword, true, "favorita").unwrap();
        import_parsed(&mut conn, &save, "teste.es3").unwrap();
        let inv = inventory(&conn).unwrap();
        assert!(inv.iter().find(|i| i.uid == weak_sword).unwrap().locked);

        let auto = auto_configure(&conn, 50.0, false).unwrap();
        assert_eq!(auto.heroes.len(), 1);
        assert_eq!(auto.heroes[0].role, "Tanque");
        assert!(auto.heroes[0].suggested.value >= auto.heroes[0].current.value - 1e-9);
        assert!(!auto.heroes[0].priorities.is_empty());

        // Mercado: preços fictícios para um item do inventário
        let key = inv.iter().find(|i| i.uid == weak_sword).unwrap().item_key;
        conn.execute("UPDATE g_items SET marketable = 1 WHERE id = ?1", [key]).unwrap();
        store_prices(&mut conn, 7, &[crate::market::Price { item_key: key, lowest_cents: Some(1234), median_cents: Some(1100) }]).unwrap();
        let rep = market_report(&conn).unwrap();
        assert_eq!(rep.total_cents, 1234);
        assert_eq!(rep.items[0].item_key, key);
        assert!(rep.items[0].steam_url.contains("appid=3678970"));

        let reg = region_report(&conn, true, None).unwrap();
        assert_eq!(reg.stages.len(), 120);
        assert_eq!(reg.party_size, 2);
        assert!(reg.stages[0].ranking[0].verdict == "facil", "o estágio 1 deve ser fácil");

        let plan = skill_plan(&conn, 101, Some(30), None, false).unwrap();
        assert_eq!(plan.nodes.iter().map(|n| n.recommended_level).sum::<i64>(), 30);
        assert!(plan.recommended.score >= plan.current.score);
        assert!(plan.nodes.iter().any(|n| n.active && n.equipped_recommended));

        let id = save_build(&conn, "DPS", 101, "dps", best).unwrap();
        assert_eq!(list_builds(&conn).unwrap()[0].id, id);
        delete_build(&conn, id).unwrap();
        assert!(list_builds(&conn).unwrap().is_empty());
    }
}

#[cfg(test)]
mod duplicate_tests {
    use super::*;
    use crate::save::{SaveHero, SaveItem};

    #[test]
    fn identical_items_are_not_swapped_between_heroes() {
        let mut conn = crate::db::open_in_memory().unwrap();
        crate::gamedata::ensure_loaded(&mut conn).unwrap();
        let helmet: i64 = conn.query_row("SELECT id FROM g_items WHERE gear='HELMET' ORDER BY level DESC LIMIT 1", [], |r| r.get(0)).unwrap();
        // Duas cópias idênticas do mesmo elmo, uma em cada herói, e uma terceira livre
        let items = vec![
            SaveItem { uid: "1000000000000000001".into(), item_key: helmet, enchants: vec![] },
            SaveItem { uid: "1000000000000000002".into(), item_key: helmet, enchants: vec![] },
            SaveItem { uid: "1000000000000000003".into(), item_key: helmet, enchants: vec![] },
        ];
        let eq = |uid: &str| {
            let mut v = vec![None; 10];
            v[2] = Some(uid.to_string());
            v
        };
        let save = ParsedSave {
            items,
            heroes: vec![
                SaveHero { hero_key: 101, unlocked: true, equipped: eq("1000000000000000002") },
                SaveHero { hero_key: 201, unlocked: true, equipped: eq("1000000000000000001") },
            ],
            formation: vec![201, 101],
            ..Default::default()
        };
        import_parsed(&mut conn, &save, "x.es3").unwrap();

        let hs = heroes(&conn).unwrap();
        assert_eq!(hs[0].hero_key, 201, "a lista segue a formação");
        assert_eq!(hs[0].formation_pos, Some(1));

        let auto = auto_configure(&conn, 50.0, false).unwrap();
        let mut used = HashSet::new();
        for h in &auto.heroes {
            let helm = &h.suggested.picks[2];
            assert!(!helm.changed, "herói {} não deve trocar por um elmo idêntico", h.hero_key);
            assert!(used.insert(helm.uid.clone().unwrap()), "o mesmo item não pode ir para dois heróis");
        }
        for hk in [101, 201] {
            let goal = Goal { objective: crate::optimizer::Objective::Dps, stage_level: 50.0, min_ehp: None };
            let r = optimize(&conn, &OptimizeRequest { hero_key: hk, goal, include_other_heroes: true, include_trading: false, top_n: Some(1) }).unwrap();
            assert!(!r.builds[0].picks[2].changed, "otimizador manual também não troca por item idêntico");
        }
    }
}

#[cfg(test)]
mod demo_dump {
    use super::*;
    use crate::optimizer::Objective;
    use crate::save::{SaveEnchant, SaveHero, SaveItem};

    /// Gera um inventário fictício e grava as respostas da API em JSON.
    /// Uso: TBH_DUMP_DIR=/tmp/x cargo test demo_dump -- --ignored
    #[test]
    #[ignore]
    fn dump() {
        let dir = std::env::var("TBH_DUMP_DIR").expect("TBH_DUMP_DIR");
        let mut conn = crate::db::open_in_memory().unwrap();
        crate::gamedata::ensure_loaded(&mut conn).unwrap();
        let mut seed = 42u64;
        let mut rnd = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as f64 / (1u64 << 31) as f64
        };
        let mut st = conn.prepare("SELECT id, gear FROM g_items WHERE level BETWEEN 30 AND 70").unwrap();
        let pool: Vec<(i64, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().filter_map(Result::ok).collect();
        drop(st);
        let mut items = Vec::new();
        for i in 0..160 {
            let (key, _) = &pool[(rnd() * pool.len() as f64) as usize % pool.len()];
            let n = (rnd() * 3.0) as usize;
            let enchants = (0..n)
                .map(|_| SaveEnchant {
                    stat_type: [1, 2, 3, 4, 5, 6][(rnd() * 6.0) as usize % 6],
                    mod_type: (rnd() * 2.0) as i64,
                    value: (rnd() * 200.0).round() + 10.0,
                    tier: 1 + (rnd() * 3.0) as i64,
                })
                .collect();
            items.push(SaveItem { uid: format!("6388000000000{i:05}"), item_key: *key, enchants });
        }
        let gear_of = |uid: &str, items: &Vec<SaveItem>, pool: &Vec<(i64, String)>| {
            let k = items.iter().find(|i| i.uid == uid).unwrap().item_key;
            pool.iter().find(|p| p.0 == k).unwrap().1.clone()
        };
        let mut heroes = Vec::new();
        let mut used = HashSet::new();
        for (hk, main, sub) in [(101, "SWORD", "SHIELD"), (201, "BOW", "ARROW"), (301, "STAFF", "ORB")] {
            let wanted = [main, sub, "HELMET", "ARMOR", "GLOVES", "BOOTS", "AMULET", "EARING", "RING", "BRACER"];
            let mut eq = vec![None; 10];
            for (s, g) in wanted.iter().enumerate() {
                if let Some(it) = items.iter().find(|it| !used.contains(&it.uid) && gear_of(&it.uid, &items, &pool) == *g && rnd() < 0.8) {
                    used.insert(it.uid.clone());
                    eq[s] = Some(it.uid.clone());
                }
            }
            heroes.push(SaveHero { hero_key: hk, unlocked: true, equipped: eq });
        }
        let save = ParsedSave {
            stash: items.iter().filter(|i| !used.contains(&i.uid)).map(|i| i.uid.clone()).collect(),
            items,
            heroes,
            attributes: vec![(101001, 3), (101002, 8)],
            runes: vec![(408, 3)],
            inventory: vec![],
            trading: vec![],
            formation: vec![101, 201, 301],
        };
        import_parsed(&mut conn, &save, "SaveFile_Live.es3").unwrap();
        let w = |name: &str, v: serde_json::Value| std::fs::write(format!("{dir}/{name}.json"), v.to_string()).unwrap();
        w("status", serde_json::to_value(status(&conn, "C:\\Users\\voce\\AppData\\Roaming\\dev.local.tbh-inventory\\tbh.db").unwrap()).unwrap());
        w("heroes", serde_json::to_value(super::heroes(&conn).unwrap()).unwrap());
        w("inventory", serde_json::to_value(inventory(&conn).unwrap()).unwrap());
        let goal = Goal { objective: Objective::Dps, stage_level: 50.0, min_ehp: None };
        let req = OptimizeRequest { hero_key: 101, goal: goal.clone(), include_other_heroes: false, include_trading: false, top_n: Some(5) };
        let t = std::time::Instant::now();
        w("optimize", serde_json::to_value(optimize(&conn, &req).unwrap()).unwrap());
        eprintln!("optimize took {:?}", t.elapsed());
        w("analyze", serde_json::to_value(analyze(&conn, 101, &goal).unwrap()).unwrap());
        w("auto", serde_json::to_value(auto_configure(&conn, 50.0, false).unwrap()).unwrap());
        // Preços reais (opcional): JSON da API de preços salvo em TBH_PRICES_JSON
        let keys = marketable_keys(&conn).unwrap();
        std::fs::write(format!("{dir}/keys.txt"), keys.iter().map(|k| k.to_string()).collect::<Vec<_>>().join(",")).unwrap();
        if let Ok(p) = std::env::var("TBH_PRICES_JSON") {
            let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
            let prices: Vec<crate::market::Price> = v["prices"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, p)| crate::market::Price { item_key: k.parse().unwrap(), lowest_cents: p["lowestCents"].as_i64(), median_cents: p["medianCents"].as_i64() })
                .collect();
            store_prices(&mut conn, 7, &prices).unwrap();
        }
        w("market", serde_json::to_value(market_report(&conn).unwrap()).unwrap());
        w("regions", serde_json::to_value(region_report(&conn, true, None).unwrap()).unwrap());
        w("regions_current", serde_json::to_value(region_report(&conn, false, None).unwrap()).unwrap());
        w("regions_cal", serde_json::to_value(region_report(&conn, false, Some(4203)).unwrap()).unwrap());
        for hk in [101, 201, 301] {
            w(&format!("skills_{hk}"), serde_json::to_value(skill_plan(&conn, hk, Some(60), None, true).unwrap()).unwrap());
        }
    }
}

#[cfg(test)]
mod class_report {
    use super::*;
    use crate::optimizer::Objective;

    /// Melhor build teórica por classe com o catálogo inteiro (até Celestial)
    /// e valor marginal de cada stat. Uso:
    /// TBH_HEROES_JSON=.../heroes.json cargo test --release class_report -- --ignored --nocapture
    #[test]
    #[ignore]
    fn report() {
        let raw: Vec<serde_json::Value> =
            serde_json::from_str(&std::fs::read_to_string(std::env::var("TBH_HEROES_JSON").unwrap()).unwrap()).unwrap();
        let mut conn = crate::db::open_in_memory().unwrap();
        crate::gamedata::ensure_loaded(&mut conn).unwrap();
        let mut st = conn.prepare("SELECT id, gear, name_en, grade, level FROM g_items WHERE grade_rank <= 7").unwrap();
        let cat: Vec<(i64, String, String, String, i64)> =
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).unwrap().filter_map(Result::ok).collect();
        drop(st);
        let mut mods_of: HashMap<i64, Vec<Mod>> = HashMap::new();
        let mut st = conn.prepare("SELECT item_id, stat, mod, raw FROM g_item_mods").unwrap();
        for r in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, f64>(3)?))).unwrap() {
            let (id, s, m, raw) = r.unwrap();
            if let Some(md) = Mod::new(&s, ModKind::parse(&m), raw) {
                mods_of.entry(id).or_default().push(md);
            }
        }
        let slots_names = ["main", "sub", "HELMET", "ARMOR", "GLOVES", "BOOTS", "AMULET", "EARING", "RING", "BRACER"];
        for h in &raw {
            let class = h["ClassType"].as_str().unwrap();
            let mut bd: Vec<Mod> = ["AttackDamage", "AttackSpeed", "CriticalChance", "CriticalDamage", "MaxHp", "Armor", "MovementSpeed", "CastSpeed"]
                .iter()
                .filter_map(|s| Mod::new(s, ModKind::Flat, h[*s].as_f64().unwrap_or(0.0)))
                .collect();
            let mut pts = 0;
            for a in h["attributes"].as_array().unwrap() {
                let p = &a["passive"];
                let (Some(stat), Some(v)) = (p["stat"].as_str(), p["value"].as_str()) else { continue };
                let lv = a["maxLevel"].as_f64().unwrap_or(0.0);
                pts += lv as i64;
                let key = a["key"].as_i64().unwrap();
                let (m, val): (String, f64) = conn
                    .query_row("SELECT mod, value FROM g_passives WHERE key=?1", [key], |r| Ok((r.get::<_, Option<String>>(0)?.unwrap_or_default(), r.get(1)?)))
                    .unwrap_or_default();
                let _ = v;
                if let Some(md) = Mod::new(stat, ModKind::parse(&m), val * lv) {
                    bd.push(md);
                }
            }
            let main = h["MainWeaponGearType"].as_str().unwrap();
            let sub = h["SubWeaponGearType"].as_str().unwrap();
            let slots: Vec<Vec<ItemCand>> = slots_names
                .iter()
                .map(|s| {
                    let g = match *s { "main" => main, "sub" => sub, x => x };
                    cat.iter().filter(|c| c.1 == g).map(|c| ItemCand { id: c.0.to_string(), mods: mods_of.get(&c.0).cloned().unwrap_or_default() }).collect()
                })
                .collect();
            let goal = Goal { objective: Objective::Dps, stage_level: 80.0, min_ehp: None };
            let (b, _) = optimizer::optimize(&bd, &slots, &goal, &OptOptions { top_n: 1, beam_width: 3000, per_slot_limit: 40 });
            let mut mods = bd.clone();
            println!("\n=== {class} (base AD {} AS {} CC {} CD {}; pontos de passiva p/ maximizar: {pts})", h["AttackDamage"], h["AttackSpeed"], h["CriticalChance"], h["CriticalDamage"]);
            for (i, p) in b[0].picks.iter().enumerate() {
                let id: i64 = p.as_ref().unwrap().parse().unwrap();
                let c = cat.iter().find(|c| c.0 == id).unwrap();
                println!("  {:<7} {} [{} nv{}]", slots_names[i], c.2, c.3, c.4);
                mods.extend(mods_of[&id].iter().copied());
            }
            let s = stats::summarize(&mods, 80.0);
            println!("  DPS {:.0} | AD {:.0} AS {:.2} CC {:.1}% CD {:.0}% | HP {:.0} Armor {:.0} EHP {:.0}", s.dps, s.attack_damage, s.attack_speed, s.crit_chance * 100.0, s.crit_damage * 100.0, s.max_hp, s.armor, s.ehp);
            let base = s.dps;
            for (label, stat, kind, raw) in [
                ("+10% Dano (aditivo)", "AttackDamage", ModKind::Additive, 100.0),
                ("+10% Vel. ataque (aditivo)", "AttackSpeed", ModKind::Additive, 100.0),
                ("+5% Chance crítica", "CriticalChance", ModKind::Flat, 50.0),
                ("+50% Dano crítico", "CriticalDamage", ModKind::Flat, 500.0),
                ("+100 Dano flat", "AttackDamage", ModKind::Flat, 100.0),
            ] {
                let mut m2 = mods.clone();
                m2.push(Mod::new(stat, kind, raw).unwrap());
                println!("    {label:<28} {:+.2}% DPS", (stats::summarize(&m2, 80.0).dps / base - 1.0) * 100.0);
            }
        }
    }
}
