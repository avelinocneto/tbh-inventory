//! Preços do Mercado da Steam.
//!
//! A API pública da Steam (`/market/priceoverview`) exige o nome exato do item
//! no mercado ("Nome (Raridade) X"), e a letra final X não pode ser deduzida
//! dos dados do jogo. Por isso os preços vêm da taskbarhero.wiki, que
//! acompanha o Mercado da Steam e devolve preços em lote por ID de item, na
//! moeda pedida (códigos de moeda da Steam: 1 = USD, 3 = EUR, 7 = BRL).

use serde::Deserialize;
use std::collections::HashMap;

pub const STEAM_APP_ID: u32 = 3678970;
const PRICES_URL: &str = "https://taskbarhero.wiki/market/prices";
const BATCH: usize = 80;

#[derive(Debug, Clone)]
pub struct Price {
    pub item_key: i64,
    pub lowest_cents: Option<i64>,
    pub median_cents: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPrice {
    lowest_cents: Option<i64>,
    median_cents: Option<i64>,
}

#[derive(Deserialize)]
struct RawResponse {
    ok: bool,
    #[serde(default)]
    prices: HashMap<String, RawPrice>,
}

pub async fn fetch_prices(keys: &[i64], currency: i64) -> Result<Vec<Price>, String> {
    let client = reqwest::Client::builder()
        .user_agent("tbh-inventory-desktop")
        .build()
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for chunk in keys.chunks(BATCH) {
        let list = chunk.iter().map(|k| k.to_string()).collect::<Vec<_>>().join(",");
        let url = format!("{PRICES_URL}?cur={currency}&keys={list}");
        let resp = client.get(&url).send().await.map_err(|e| format!("Falha ao buscar preços: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Falha ao buscar preços: HTTP {}", resp.status()));
        }
        let body: RawResponse = resp.json().await.map_err(|e| format!("Resposta de preços inválida: {e}"))?;
        if !body.ok {
            return Err("O serviço de preços recusou a consulta.".into());
        }
        for (k, p) in body.prices {
            if let Ok(item_key) = k.parse() {
                out.push(Price { item_key, lowest_cents: p.lowest_cents, median_cents: p.median_cents });
            }
        }
    }
    Ok(out)
}
