//! Catálogo do jogo: itens, heróis, passivas e runas.
//!
//! O formato é o mesmo dos arquivos `/data/*.json` da taskbarhero.wiki.
//! Um snapshot reduzido vem embutido no executável, e o app também pode
//! baixar a versão mais recente da wiki ("Atualizar dados do jogo").

use rusqlite::{params, Connection};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::io::Read;

use crate::db;

const SNAPSHOT: &[u8] = include_bytes!("../resources/gamedata.json.gz");
pub const WIKI_BASE: &str = "https://taskbarhero.wiki/data";

pub const GRADES: &[&str] = &[
    "COMMON", "UNCOMMON", "RARE", "LEGENDARY", "IMMORTAL", "ARCANA", "BEYOND", "CELESTIAL", "DIVINE", "COSMIC",
];

pub fn grade_rank(g: &str) -> i64 {
    GRADES.iter().position(|x| x.eq_ignore_ascii_case(g)).unwrap_or(0) as i64
}

/// Tipos de equipamento aceitos em cada um dos 10 slots do herói.
/// Slots 0 e 1 dependem do herói (arma principal e secundária).
pub const FIXED_SLOTS: [Option<&str>; 10] = [
    None,
    None,
    Some("HELMET"),
    Some("ARMOR"),
    Some("GLOVES"),
    Some("BOOTS"),
    Some("AMULET"),
    Some("EARING"),
    Some("RING"),
    Some("BRACER"),
];

pub struct RawGameData {
    pub items: Vec<Value>,
    pub items_detail: Map<String, Value>,
    pub gear_types: Vec<Value>,
    pub heroes: Vec<Value>,
    pub passive_skills: Vec<Value>,
    pub rune_tree: Value,
    pub stages: Vec<Value>,
    pub monsters: Vec<Value>,
    pub skills: Vec<Value>,
}

fn as_vec(v: Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a,
        _ => vec![],
    }
}

impl RawGameData {
    pub fn snapshot() -> Result<RawGameData, String> {
        let mut s = String::new();
        flate2::read::GzDecoder::new(SNAPSHOT).read_to_string(&mut s).map_err(|e| e.to_string())?;
        let mut v: Value = serde_json::from_str(&s).map_err(|e| e.to_string())?;
        Ok(RawGameData {
            items: as_vec(v["items"].take()),
            items_detail: v["items_detail"].take().as_object().cloned().unwrap_or_default(),
            gear_types: as_vec(v["gear_types"].take()),
            heroes: as_vec(v["heroes"].take()),
            passive_skills: as_vec(v["passive_skills"].take()),
            rune_tree: v["rune_tree"].take(),
            stages: as_vec(v["stages"].take()),
            monsters: as_vec(v["monsters"].take()),
            skills: as_vec(v["skills"].take()),
        })
    }

    pub async fn download() -> Result<RawGameData, String> {
        let client = reqwest::Client::builder()
            .user_agent("tbh-inventory-desktop")
            .build()
            .map_err(|e| e.to_string())?;
        async fn get(client: &reqwest::Client, name: &str) -> Result<Value, String> {
            let url = format!("{WIKI_BASE}/{name}.json");
            let resp = client.get(&url).send().await.map_err(|e| format!("{url}: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("{url}: HTTP {}", resp.status()));
            }
            resp.json::<Value>().await.map_err(|e| format!("{url}: {e}"))
        }
        Ok(RawGameData {
            items: as_vec(get(&client, "items").await?),
            items_detail: get(&client, "items_detail").await?.as_object().cloned().unwrap_or_default(),
            gear_types: as_vec(get(&client, "gear_types").await?),
            heroes: as_vec(get(&client, "heroes").await?),
            passive_skills: as_vec(get(&client, "passive_skills").await?),
            rune_tree: get(&client, "rune_tree").await?,
            monsters: as_vec(get(&client, "monsters").await?),
            skills: as_vec(get(&client, "skills").await?),
            stages: {
                let list = as_vec(get(&client, "stages").await?);
                let mut out = Vec::with_capacity(list.len());
                for s in list {
                    if let Some(key) = s.get("key").and_then(|k| k.as_i64()) {
                        out.push(get(&client, &format!("stages/{key}")).await?);
                    }
                }
                out
            },
        })
    }
}

fn s(v: &Value, k: &str) -> Option<String> {
    match v.get(k) {
        Some(Value::String(x)) if !x.is_empty() && x != "NONE" => Some(x.clone()),
        _ => None,
    }
}

fn n(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0)
}

fn name(v: Option<&Value>, lang: &str) -> String {
    v.and_then(|x| x.get(lang).or_else(|| x.get("en-US")))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string()
}

/// Grava o catálogo no banco (substitui o anterior). Retorna nº de itens.
pub fn ingest(conn: &mut Connection, raw: &RawGameData, source: &str) -> rusqlite::Result<usize> {
    let tx = conn.transaction()?;
    tx.execute_batch(
        "DELETE FROM g_items; DELETE FROM g_item_mods; DELETE FROM g_heroes; DELETE FROM g_passives; DELETE FROM g_runes;",
    )?;

    let gear_types: HashMap<String, &Value> =
        raw.gear_types.iter().filter_map(|g| Some((s(g, "GearType")?, g))).collect();

    let mut count = 0;
    {
        let mut ins_item = tx.prepare(
            "INSERT INTO g_items(id, name_en, name_pt, grade, grade_rank, gear, level, icon, affix, unique_mod, marketable)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        )?;
        let mut ins_mod =
            tx.prepare("INSERT INTO g_item_mods(item_id, src, stat, mod, raw) VALUES (?1, ?2, ?3, ?4, ?5)")?;

        for it in &raw.items {
            if it.get("type").and_then(|t| t.as_str()) != Some("GEAR") {
                continue;
            }
            let Some(id) = it.get("id").and_then(|x| x.as_i64()) else { continue };
            let gear = s(it, "gear").unwrap_or_default();
            let grade = s(it, "grade").unwrap_or_else(|| "COMMON".into());
            let detail = raw.items_detail.get(&id.to_string());
            let stats = detail.and_then(|d| d.get("stats"));
            let unique = detail.and_then(|d| s(d, "uniqueMod"));
            ins_item.execute(params![
                id,
                name(it.get("name"), "en-US"),
                name(it.get("name"), "pt-BR"),
                grade,
                grade_rank(&grade),
                gear,
                n(it, "level") as i64,
                s(it, "icon"),
                s(it, "affix"),
                unique,
                it.get("marketable").and_then(|m| m.as_bool()).unwrap_or(false),
            ])?;
            count += 1;

            let Some(stats) = stats else { continue };
            if let Some(gt) = gear_types.get(&gear) {
                for i in [1, 2] {
                    if let Some(stat) = s(gt, &format!("BaseStat{i}_STATTYPE")) {
                        let m = s(gt, &format!("BaseStat{i}_MODTYPE")).unwrap_or_else(|| "FLAT".into());
                        ins_mod.execute(params![id, "base", stat, m, n(stats, &format!("BaseStat{i}_Value"))])?;
                    }
                }
            }
            for i in [1, 2, 3] {
                if let Some(stat) = s(stats, &format!("InherentStat{i}_STATTYPE")) {
                    let m = s(stats, &format!("InherentStat{i}_MODTYPE")).unwrap_or_else(|| "FLAT".into());
                    ins_mod.execute(params![id, "inherent", stat, m, n(stats, &format!("InherentStat{i}_Value"))])?;
                }
            }
        }

        let mut ins_hero = tx.prepare(
            "INSERT INTO g_heroes(hero_key, class, name_en, name_pt, main_gear, sub_gear, base_json, attribute_keys, tree_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )?;
        for h in &raw.heroes {
            let Some(key) = h.get("HeroKey").and_then(|x| x.as_i64()) else { continue };
            let mut base = Map::new();
            for st in [
                "AttackDamage", "AttackSpeed", "CriticalChance", "CriticalDamage", "MaxHp", "Armor",
                "MovementSpeed", "CooldownReduction", "CastSpeed",
            ] {
                base.insert(st.into(), Value::from(n(h, st)));
            }
            let attrs = h.get("attribute_keys").cloned().unwrap_or(Value::Array(vec![]));
            // Árvore: aceita o formato reduzido do snapshot e o completo da wiki
            let tree: Vec<Value> = h
                .get("attributes")
                .and_then(|a| a.as_array())
                .map(|a| {
                    a.iter()
                        .map(|x| {
                            serde_json::json!({
                                "key": x.get("key"),
                                "type": x.get("type"),
                                "groupReq": n(x, "groupReq"),
                                "maxLevel": n(x, "maxLevel"),
                                "activeKey": x.get("activeKey").cloned()
                                    .or_else(|| x.get("activeSkill").and_then(|s| s.get("key")).cloned()),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            ins_hero.execute(params![
                key,
                s(h, "ClassType").unwrap_or_default(),
                name(h.get("HeroNameKey_i18n"), "en-US"),
                name(h.get("HeroNameKey_i18n"), "pt-BR"),
                s(h, "MainWeaponGearType").unwrap_or_default(),
                s(h, "SubWeaponGearType").unwrap_or_default(),
                Value::Object(base).to_string(),
                attrs.to_string(),
                Value::Array(tree).to_string(),
            ])?;
        }

        let mut ins_passive = tx.prepare(
            "INSERT OR REPLACE INTO g_passives(key, stat, mod, value, name_en, name_pt) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        for p in &raw.passive_skills {
            let Some(key) = p.get("PassiveSkillKey").and_then(|x| x.as_i64()) else { continue };
            ins_passive.execute(params![
                key,
                s(p, "STATTYPE"),
                s(p, "MODTYPE"),
                n(p, "Value"),
                name(p.get("SkillNameKey_i18n"), "en-US"),
                name(p.get("SkillNameKey_i18n"), "pt-BR"),
            ])?;
        }

        let mut ins_rune = tx.prepare(
            "INSERT OR REPLACE INTO g_runes(key, stat, name_en, name_pt, levels_json) VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for r in raw.rune_tree.get("nodes").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
            let Some(key) = r.get("key").and_then(|x| x.as_i64()) else { continue };
            let levels: Vec<Value> = r
                .get("levels")
                .and_then(|x| x.as_array())
                .map(|a| {
                    a.iter()
                        .map(|l| serde_json::json!({"level": n(l, "level"), "value": n(l, "value")}))
                        .collect()
                })
                .unwrap_or_default();
            ins_rune.execute(params![
                key,
                s(r, "stat"),
                name(r.get("name"), "en-US"),
                name(r.get("name"), "pt-BR"),
                Value::Array(levels).to_string(),
            ])?;
        }
    }
    {
        tx.execute("DELETE FROM g_stages", [])?;
        let mons: HashMap<i64, &Value> =
            raw.monsters.iter().filter_map(|m| Some((m.get("MonsterKey")?.as_i64()?, m))).collect();
        let conv = |m: &Value| -> Option<Value> {
            let hp = m.get("hp")?.as_f64()?;
            let key = m.get("key").and_then(|k| k.as_i64()).unwrap_or(0);
            let base = mons.get(&key);
            Some(serde_json::json!({
                "name_en": name(m.get("name"), "en-US"),
                "name_pt": name(m.get("name"), "pt-BR"),
                "hp": hp,
                "atk": n(m, "atk"),
                "attack_speed": base.map(|b| n(b, "AttackSpeed")).unwrap_or(100.0) / 100.0,
                "element": base
                    .and_then(|b| b.get("attackElements")?.as_array()?.first()?.as_str().map(String::from))
                    .unwrap_or_else(|| "Physical".into()),
                "spawn_pct": n(m, "spawnPct"),
            }))
        };
        let mut ins = tx.prepare(
            "INSERT OR REPLACE INTO g_stages(key, act, no, level, difficulty, type, name_en, name_pt, waves, per_wave, monsters_json, boss_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        )?;
        for st in &raw.stages {
            let Some(key) = st.get("key").and_then(|k| k.as_i64()) else { continue };
            let monsters: Vec<Value> = st
                .get("monsters")
                .and_then(|m| m.as_array())
                .map(|a| a.iter().filter_map(conv).collect())
                .unwrap_or_default();
            let boss = st.get("boss").and_then(conv);
            ins.execute(params![
                key,
                n(st, "act") as i64,
                n(st, "no") as i64,
                n(st, "level") as i64,
                s(st, "difficulty").unwrap_or_default(),
                s(st, "type").unwrap_or_default(),
                name(st.get("name"), "en-US"),
                name(st.get("name"), "pt-BR"),
                n(st, "waves") as i64,
                n(st, "perWave") as i64,
                Value::Array(monsters).to_string(),
                boss.map(|b| b.to_string()),
            ])?;
        }
    }
    {
        tx.execute("DELETE FROM g_skills", [])?;
        let mut ins = tx.prepare("INSERT OR REPLACE INTO g_skills(key, attribute_key, def_json) VALUES (?1, ?2, ?3)")?;
        let txt = |v: Option<&Value>, lang: &str| -> String {
            match v {
                Some(Value::String(s)) => s.clone(),
                other => name(other, lang),
            }
        };
        for sk in &raw.skills {
            let key = match sk.get("SkillKey") {
                Some(Value::Number(x)) => x.as_i64(),
                Some(Value::String(x)) => x.trim().parse().ok(),
                _ => None,
            };
            let (Some(key), Some(attr)) = (key, sk.get("AttributeKey").and_then(|a| a.as_i64())) else { continue };
            let names = sk.get("name").or_else(|| sk.get("SkillNameKey_i18n"));
            let descs = sk.get("desc").or_else(|| sk.get("SkillDescriptionKey_i18n"));
            let levels: Vec<f64> = sk
                .get("levels")
                .and_then(|l| l.as_array())
                .map(|a| a.iter().map(|x| x.as_f64().unwrap_or_else(|| n(x, "value"))).collect())
                .unwrap_or_default();
            let def = crate::skills::SkillDef {
                key,
                name_en: txt(names, "en-US"),
                name_pt: txt(names, "pt-BR"),
                desc_en: txt(descs, "en-US"),
                desc_pt: txt(descs, "pt-BR"),
                activation: s(sk, "ACTIVATIONTYPE").unwrap_or_default(),
                activation_value: n(sk, "ActivationValue"),
                param1: n(sk, "Param1"),
                damage_type: s(sk, "DamageType").unwrap_or_else(|| "Physical".into()),
                delivery: s(sk, "DamageDeliveryType").unwrap_or_default(),
                levels,
            };
            ins.execute(params![key, attr, serde_json::to_string(&def).unwrap_or_default()])?;
        }
    }
    db::set_meta(&tx, "game_data_source", source)?;
    db::set_meta(&tx, "game_data_items", &count.to_string())?;
    db::set_meta(&tx, "game_data_schema", "4")?;
    tx.commit()?;
    Ok(count)
}

/// Garante que o catálogo existe (na primeira execução usa o snapshot).
pub fn ensure_loaded(conn: &mut Connection) -> Result<(), String> {
    if db::get_meta(conn, "game_data_source").is_some() && db::get_meta(conn, "game_data_schema").as_deref() == Some("4") {
        return Ok(());
    }
    let raw = RawGameData::snapshot()?;
    ingest(conn, &raw, "snapshot embutido").map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_ingests() {
        let mut conn = db::open_in_memory().unwrap();
        ensure_loaded(&mut conn).unwrap();
        let items: i64 = conn.query_row("SELECT COUNT(*) FROM g_items", [], |r| r.get(0)).unwrap();
        assert!(items > 5000, "items = {items}");
        let heroes: i64 = conn.query_row("SELECT COUNT(*) FROM g_heroes", [], |r| r.get(0)).unwrap();
        assert_eq!(heroes, 6);
        // Limitless Bow (316141): base AttackDamage 712 + inherent CriticalChance 26
        let base: f64 = conn
            .query_row(
                "SELECT raw FROM g_item_mods WHERE item_id = 316141 AND src='base' AND stat='AttackDamage'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(base, 712.0);
        let stages: i64 = conn.query_row("SELECT COUNT(*) FROM g_stages", [], |r| r.get(0)).unwrap();
        assert_eq!(stages, 120);
        let (lvl, mons): (i64, String) = conn
            .query_row("SELECT level, monsters_json FROM g_stages WHERE key = 4209", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!(lvl, 90);
        assert!(mons.contains("Fire"));
        let skills: i64 = conn.query_row("SELECT COUNT(*) FROM g_skills", [], |r| r.get(0)).unwrap();
        assert_eq!(skills, 36);
    }
}
