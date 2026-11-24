---
tags: [projeto, tbh, tauri, rust, sqlite]
criado: 2026-11-24
---
# TBH Inventory — otimizador de builds para Task Bar Hero

## Decisões
- Stack: Tauri 2 + React/TS + SQLite (rusqlite bundled); roda 100% local.
- Fonte do inventário: save do jogo `%USERPROFILE%\AppData\LocalLow\TesseractStudio\TaskbarHero\SaveFile_Live.es3`
  - Easy Save 3: IV = 16 primeiros bytes; chave = PBKDF2-HMAC-SHA1(senha, IV, 100 it., 16 bytes); AES-128-CBC/PKCS7.
  - Senha padrão: `emuMqG3bLYJ938ZDCfieWJ` (pode mudar em patch).
  - JSON: `PlayerSaveData.value` (string JSON) → `itemSaveDatas[{UniqueId, ItemKey, EnchantData[{StatType, ModType, Value, Tier}]}]`,
    `heroSaveDatas[{heroKey, IsUnLock, equippedItemIds[10]}]`, `attributeSaveDatas`, `RuneSaveData`, `stashSaveDatas`, `inventorySaveDatas`.
  - IDs com 16+ dígitos precisam ser lidos como string.
- Catálogo do jogo: `https://taskbarhero.wiki/data/{items,items_detail,gear_types,heroes,passive_skills,rune_tree}.json`.

## Mecânicas (taskbarhero.wiki/mechanics)
- final = (base + ΣFlat) × (1 + ΣAdd/1000) × Π(1 + Mult/1000); Flat ÷ escala do stat.
- DPS = AD × AS × (1 + CC × (CD − 1)); armadura: A/(A + 14·nível + 12), máx. 75%.
- 10 slots: arma principal, secundária, elmo, armadura, luvas, botas, amuleto, brinco, anel, bracelete.
- Heróis: 101 Knight (SWORD/SHIELD), 201 Ranger (BOW/ARROW), 301 Sorcerer (STAFF/ORB),
  401 Priest (SCEPTER/TOME), 501 Hunter (CROSSBOW/BOLT), 601 Slayer (AXE/HATCHET).
- Escalas inferidas: BlockChance raw/1000, DamageReduction raw/10.

## Otimizador
- Poda de itens dominados → descida coordenada (gulosa) → beam search com preenchimento guloso dos slots restantes.
- Testado contra força bruta; ~30 ms para 160 itens.

## Pendências / ideias
- Validar com um save real (só testado com save sintético).
- Mods únicos e bônus por tipo de dano ainda fora do cálculo.
- Planejar sockets (decoração, gravação, inscrição) com `socket_mods.json` da wiki.
