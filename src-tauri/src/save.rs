//! Leitura do save do jogo (`SaveFile_Live.es3`, formato Easy Save 3).
//!
//! Formato: os 16 primeiros bytes são o IV. A chave AES-128 é derivada com
//! PBKDF2-HMAC-SHA1 (salt = IV, 100 iterações). O resto é AES-128-CBC com
//! padding PKCS7. O texto decriptado é JSON (opcionalmente gzip).
//! Mesmo algoritmo do Save Inspector da taskbarhero.wiki.

use aes::Aes128;
use cbc::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};
use regex::Regex;
use serde_json::Value;
use std::io::Read;
use std::path::PathBuf;

/// Senha padrão do ES3 usada pelo jogo. Pode mudar após uma atualização.
pub const DEFAULT_PASSWORD: &str = "emuMqG3bLYJ938ZDCfieWJ";

type Aes128CbcDec = cbc::Decryptor<Aes128>;

pub fn default_save_path() -> Option<PathBuf> {
    let base = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(
        PathBuf::from(base)
            .join("AppData")
            .join("LocalLow")
            .join("TesseractStudio")
            .join("TaskbarHero")
            .join("SaveFile_Live.es3"),
    )
}

fn derive_key(password: &str, salt: &[u8]) -> [u8; 16] {
    let mut key = [0u8; 16];
    pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password.as_bytes(), salt, 100, &mut key);
    key
}

pub fn decrypt(bytes: &[u8], password: &str) -> Result<String, String> {
    if bytes.len() <= 16 {
        return Err("Arquivo pequeno demais para ser um save .es3.".into());
    }
    // Saves não criptografados já começam com '{'
    if bytes[0] == b'{' {
        return String::from_utf8(bytes.to_vec()).map_err(|e| e.to_string());
    }
    let (iv, data) = bytes.split_at(16);
    let key = derive_key(password, iv);
    let plain = Aes128CbcDec::new(&key.into(), iv.into())
        .decrypt_padded_vec_mut::<Pkcs7>(data)
        .map_err(|_| {
            "Falha ao decriptar: senha errada ou não é um save do TaskbarHero. \
             A senha pode mudar após uma atualização do jogo."
                .to_string()
        })?;
    let plain = if plain.starts_with(&[0x1f, 0x8b]) {
        let mut out = Vec::new();
        flate2::read::GzDecoder::new(&plain[..])
            .read_to_end(&mut out)
            .map_err(|e| format!("Falha ao descompactar o save: {e}"))?;
        out
    } else {
        plain
    };
    String::from_utf8(plain).map_err(|_| "Conteúdo decriptado não é UTF-8.".to_string())
}

/// Coloca entre aspas inteiros com 16+ dígitos (IDs únicos), para não perder
/// precisão. Equivalente ao regex com lookahead usado pela wiki.
fn quote_big_ints(s: &str) -> String {
    let re = Regex::new(r#"([:\[,]\s*)(-?\d{16,})(\s*[,\]}])"#).unwrap();
    let mut cur = s.to_string();
    // Matches adjacentes compartilham o separador; repetir até estabilizar.
    loop {
        let next = re.replace_all(&cur, "$1\"$2\"$3").into_owned();
        if next == cur {
            return cur;
        }
        cur = next;
    }
}

fn unwrap_value(v: Option<&Value>) -> Result<Value, String> {
    let Some(v) = v else { return Ok(Value::Null) };
    let inner = match v.get("value") {
        Some(inner) => inner,
        None => v,
    };
    match inner {
        Value::String(s) => {
            let t = s.trim();
            if t.starts_with('{') || t.starts_with('[') {
                serde_json::from_str(&quote_big_ints(t)).map_err(|e| format!("JSON interno inválido: {e}"))
            } else {
                Ok(inner.clone())
            }
        }
        other => Ok(other.clone()),
    }
}

// ---------------------------------------------------------------------------
// Estruturas normalizadas do save
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct SaveEnchant {
    pub stat_type: i64,
    pub mod_type: i64,
    pub value: f64,
    pub tier: i64,
}

#[derive(Debug, Clone)]
pub struct SaveItem {
    pub uid: String,
    pub item_key: i64,
    pub enchants: Vec<SaveEnchant>,
}

#[derive(Debug, Clone)]
pub struct SaveHero {
    pub hero_key: i64,
    pub unlocked: bool,
    /// 10 posições: arma principal, secundária, elmo, armadura, luvas, botas,
    /// amuleto, brinco, anel, bracelete. `None` = vazio.
    pub equipped: Vec<Option<String>>,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedSave {
    pub items: Vec<SaveItem>,
    pub heroes: Vec<SaveHero>,
    pub attributes: Vec<(i64, i64)>,
    pub runes: Vec<(i64, i64)>,
    pub inventory: Vec<String>,
    pub stash: Vec<String>,
    pub trading: Vec<String>,
    /// Heróis na formação, na ordem do jogo (commonSaveData.arrangedHeroKey)
    pub formation: Vec<i64>,
}

fn id_str(v: &Value) -> Option<String> {
    let s = match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    if s.is_empty() || s == "0" {
        None
    } else {
        Some(s)
    }
}

fn int(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Number(n)) => n.as_i64().unwrap_or_else(|| n.as_f64().unwrap_or(0.0) as i64),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        Some(Value::Bool(b)) => *b as i64,
        _ => 0,
    }
}

fn float(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn arr<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[])
}

/// Busca um campo aceitando variações de capitalização (heroKey / HeroKey).
fn field<'a>(v: &'a Value, names: &[&str]) -> Option<&'a Value> {
    names.iter().find_map(|n| v.get(*n))
}

fn uid_list(v: &Value, key: &str) -> Vec<String> {
    arr(v, key)
        .iter()
        .filter_map(|e| field(e, &["ItemUniqueId", "itemUniqueId", "UniqueId"]).and_then(id_str))
        .collect()
}

pub fn parse_player(player: &Value) -> Result<ParsedSave, String> {
    if !player.is_object() {
        return Err("PlayerSaveData não encontrado no save.".into());
    }
    let items = arr(player, "itemSaveDatas")
        .iter()
        .filter_map(|it| {
            let uid = field(it, &["UniqueId", "uniqueId"]).and_then(id_str)?;
            let item_key = int(field(it, &["ItemKey", "itemKey"]));
            let enchants = arr(it, "EnchantData")
                .iter()
                .filter(|e| int(e.get("StatType")) != 0 && e.get("StatModKey").map(|k| int(Some(k)) != 0 || k.is_string()).unwrap_or(false))
                .map(|e| SaveEnchant {
                    stat_type: int(e.get("StatType")),
                    mod_type: int(e.get("ModType")),
                    value: float(e.get("Value")),
                    tier: int(e.get("Tier")),
                })
                .collect();
            Some(SaveItem { uid, item_key, enchants })
        })
        .collect();

    let heroes = arr(player, "heroSaveDatas")
        .iter()
        .map(|h| SaveHero {
            hero_key: int(field(h, &["heroKey", "HeroKey"])),
            unlocked: int(field(h, &["IsUnLock", "IsUnlock", "isUnlock"])) != 0,
            equipped: {
                let mut eq: Vec<Option<String>> = arr(h, "equippedItemIds").iter().map(id_str).collect();
                eq.resize(10, None);
                eq.truncate(10);
                eq
            },
        })
        .collect();

    let pairs = |key: &str, k: &[&str], l: &[&str]| -> Vec<(i64, i64)> {
        arr(player, key).iter().map(|e| (int(field(e, k)), int(field(e, l)))).collect()
    };

    Ok(ParsedSave {
        items,
        heroes,
        attributes: pairs("attributeSaveDatas", &["Key", "key"], &["Level", "level"]),
        runes: pairs("RuneSaveData", &["RuneKey", "runeKey"], &["Level", "level"]),
        inventory: uid_list(player, "inventorySaveDatas"),
        stash: uid_list(player, "stashSaveDatas"),
        trading: uid_list(player, "tradingStashSaveDatas"),
        formation: player
            .get("commonSaveData")
            .map(|c| arr(c, "arrangedHeroKey").iter().map(|v| int(Some(v))).filter(|k| *k > 0).collect())
            .unwrap_or_default(),
    })
}

/// Decripta e interpreta um arquivo de save completo.
pub fn load(bytes: &[u8], password: &str) -> Result<ParsedSave, String> {
    let text = decrypt(bytes, password)?;
    // O nível externo não é pré-processado: o JSON interno vem como string
    // escapada, e as aspas inseridas quebrariam essa string.
    let root: Value = serde_json::from_str(&text)
        .map_err(|e| format!("O conteúdo decriptado não é JSON válido: {e}"))?;
    let player = unwrap_value(root.get("PlayerSaveData"))?;
    parse_player(&player)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cbc::cipher::BlockEncryptMut;

    fn encrypt(plain: &str, password: &str) -> Vec<u8> {
        let iv: [u8; 16] = *b"0123456789abcdef";
        let key = derive_key(password, &iv);
        let ct = cbc::Encryptor::<Aes128>::new(&key.into(), &iv.into())
            .encrypt_padded_vec_mut::<Pkcs7>(plain.as_bytes());
        [iv.to_vec(), ct].concat()
    }

    const SAMPLE_PLAYER: &str = r#"{"itemSaveDatas":[{"UniqueId":638812345678901234,"ItemKey":316141,"EnchantData":[{"StatType":3,"StatModKey":5001,"ModType":0,"Value":30,"Tier":2},{"StatType":0,"StatModKey":0,"ModType":0,"Value":0,"Tier":0}]},{"UniqueId":638812345678901235,"ItemKey":10011,"EnchantData":[]}],
        "heroSaveDatas":[{"heroKey":101,"IsUnLock":true,"equippedItemIds":[638812345678901234,0,0,0,0,0,0,0,0,0]}],
        "attributeSaveDatas":[{"Key":101001,"Level":3}],"RuneSaveData":[{"RuneKey":408,"Level":2}],
        "inventorySaveDatas":[{"ItemUniqueId":638812345678901235,"IsUnlock":true}],"stashSaveDatas":[],"tradingStashSaveDatas":[],
        "commonSaveData":{"arrangedHeroKey":[301,101,0]}}"#;

    #[test]
    fn roundtrip_decrypt_and_parse() {
        let outer = serde_json::json!({
            "PlayerSaveData": { "__type": "string", "value": SAMPLE_PLAYER },
            "SystemInfo": { "value": "{}" }
        })
        .to_string();
        let file = encrypt(&outer, DEFAULT_PASSWORD);
        let save = load(&file, DEFAULT_PASSWORD).unwrap();
        assert_eq!(save.items.len(), 2);
        assert_eq!(save.items[0].uid, "638812345678901234");
        assert_eq!(save.items[0].enchants.len(), 1);
        assert_eq!(save.heroes[0].equipped[0].as_deref(), Some("638812345678901234"));
        assert_eq!(save.heroes[0].equipped[1], None);
        assert_eq!(save.inventory, vec!["638812345678901235"]);
        assert_eq!(save.attributes, vec![(101001, 3)]);
        assert_eq!(save.runes, vec![(408, 2)]);
        assert_eq!(save.formation, vec![301, 101]);
        assert!(load(&file, "senha-errada").is_err());
    }

    #[test]
    fn big_ints_are_quoted() {
        let s = quote_big_ints("[1234567890123456,1234567890123457, 12]");
        assert_eq!(s, r#"["1234567890123456","1234567890123457", 12]"#);
    }
}
