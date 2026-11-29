#!/usr/bin/env python3
"""Gera src-tauri/resources/gamedata.json.gz a partir dos JSON de dados da wiki
(https://taskbarhero.wiki/data/*.json), mantendo o mesmo schema mas só com os
campos e idiomas (en-US, pt-BR) que o app usa.

Uso: python3 scripts/build_gamedata.py <pasta_com_os_json_da_wiki>
A pasta deve conter: items.json, items_detail.json, gear_types.json,
heroes.json, passive_skills.json, rune_tree.json, monsters.json, skills.json e a subpasta
stages/ com um <id>.json por estágio (https://taskbarhero.wiki/data/stages/<id>.json)
"""
import gzip, json, os, sys

LANGS = ("en-US", "pt-BR")


def i18n(d):
    if not isinstance(d, dict):
        return d
    return {k: v for k, v in d.items() if k in LANGS}


def main(src):
    load = lambda n: json.load(open(os.path.join(src, n), encoding="utf-8"))
    items = [
        {"id": i["id"], "name": i18n(i.get("name")), "grade": i.get("grade"),
         "type": i.get("type"), "gear": i.get("gear"), "level": i.get("level"),
         "icon": i.get("icon"), "affix": i.get("affix"), "marketable": bool(i.get("marketable"))}
        for i in load("items.json") if i.get("type") == "GEAR"
    ]
    gear_ids = {str(i["id"]) for i in items}
    details = {k: {"stats": v.get("stats"), "uniqueMod": v.get("uniqueMod")}
               for k, v in load("items_detail.json").items() if k in gear_ids}
    heroes = []
    for h in load("heroes.json"):
        heroes.append({k: (i18n(v) if k.endswith("_i18n") else v) for k, v in h.items()
                       if k in ("HeroKey", "HeroNameKey_i18n", "ClassType", "MainWeaponGearType",
                                "SubWeaponGearType", "AttackDamage", "AttackSpeed", "CastSpeed",
                                "CriticalChance", "CriticalDamage", "MaxHp", "Armor",
                                "CooldownReduction", "MovementSpeed", "attribute_keys", "IsAvailable")})
        heroes[-1]["attributes"] = [
            {"key": a["key"], "type": a.get("type"), "groupReq": a.get("groupReq", 0), "maxLevel": a.get("maxLevel", 1),
             "activeKey": (a.get("activeSkill") or {}).get("key")}
            for a in h.get("attributes") or []]
    passives = [{"PassiveSkillKey": p["PassiveSkillKey"], "STATTYPE": p.get("STATTYPE"),
                 "MODTYPE": p.get("MODTYPE"), "Value": p.get("Value"),
                 "SkillNameKey_i18n": i18n(p.get("SkillNameKey_i18n"))}
                for p in load("passive_skills.json")]
    rt = load("rune_tree.json")
    runes = {"nodes": [{"key": n["key"], "stat": n.get("stat"), "name": i18n(n.get("name")),
                        "levels": [{"level": l["level"], "value": l.get("value")} for l in n.get("levels") or []]}
                       for n in rt["nodes"]]}
    def tr(v):
        if isinstance(v, dict) and "en-US" in v:
            return i18n(v)
        return v

    def mon(m):
        return {k: tr(m.get(k)) for k in ("key", "name", "hp", "atk", "spawnPct", "type")} if m else None

    stages = []
    sdir = os.path.join(src, "stages")
    for f in sorted(os.listdir(sdir)):
        s = json.load(open(os.path.join(sdir, f), encoding="utf-8"))
        stages.append({
            "key": s["key"], "act": s.get("act"), "no": s.get("no"), "level": s.get("level"),
            "type": s.get("type"), "difficulty": s.get("difficulty"), "name": i18n(s.get("name")),
            "waves": s.get("waves"), "perWave": s.get("perWave"),
            "monsters": [mon(m) for m in s.get("monsters") or [] if m.get("hp") is not None],
            "boss": mon(s.get("boss")),
        })
    monsters = [{"MonsterKey": m["MonsterKey"], "AttackSpeed": m.get("AttackSpeed"),
                 "attackElements": m.get("attackElements")} for m in load("monsters.json")]
    skills = [{"SkillKey": int(str(s["SkillKey"]).strip()), "name": i18n(s.get("SkillNameKey_i18n")),
               "desc": i18n(s.get("SkillDescriptionKey_i18n")), "ACTIVATIONTYPE": s.get("ACTIVATIONTYPE"),
               "ActivationValue": s.get("ActivationValue"), "Param1": s.get("Param1"),
               "DamageType": s.get("DamageType"), "DamageDeliveryType": s.get("DamageDeliveryType"),
               "AttributeKey": s.get("AttributeKey"), "levels": [l.get("value") for l in s.get("levels") or []]}
              for s in load("skills.json") if s.get("AttributeKey")]
    out = {"skills": skills, "stages": stages, "monsters": monsters, "items": items, "items_detail": details, "gear_types": load("gear_types.json"),
           "heroes": heroes, "passive_skills": passives, "rune_tree": runes}
    dst = os.path.join(os.path.dirname(__file__), "..", "src-tauri", "resources", "gamedata.json.gz")
    raw = json.dumps(out, ensure_ascii=False, separators=(",", ":")).encode()
    with gzip.open(dst, "wb", compresslevel=9) as f:
        f.write(raw)
    print(f"{len(items)} itens, {len(heroes)} heróis -> {dst} ({os.path.getsize(dst)//1024} KiB, {len(raw)//1024} KiB raw)")


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else ".")
