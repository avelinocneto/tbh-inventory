import { useEffect, useMemo, useState } from "react";
import { api, errMsg, type Goal, type HeroView, type ItemAdvice, type ItemView } from "../api";
import { GearLabel, GoalForm, GradeBadge, ItemName, ModsList } from "../components";
import { SLOT_LABELS, fmtPct, heroName } from "../labels";

interface Props {
  items: ItemView[];
  heroes: HeroView[];
  goal: Goal;
  setGoal: (g: Goal) => void;
  heroKey: number | null;
  setHeroKey: (k: number) => void;
  notify: (msg: string, kind?: "ok" | "err") => void;
}

const VERDICTS: Record<ItemAdvice["verdict"], { label: string; cls: string; help: string }> = {
  upgrade: { label: "Upgrade", cls: "v-upgrade", help: "Trocar pelo item equipado melhora o objetivo deste herói" },
  equipped: { label: "Equipado", cls: "v-equipped", help: "Em uso por algum herói" },
  keep: { label: "Manter", cls: "v-keep", help: "Não é upgrade agora, mas não há itens suficientes melhores em tudo" },
  discard: {
    label: "Descartável",
    cls: "v-discard",
    help: "Há itens do mesmo tipo melhores ou iguais em todos os stats para cada herói que pode usá-lo: alquimia, venda ou cubo",
  },
  locked: { label: "Protegido", cls: "v-locked", help: "Marcado com cadeado por você" },
};

export default function Analysis({ items, heroes, goal, setGoal, heroKey, setHeroKey, notify }: Props) {
  const [advice, setAdvice] = useState<ItemAdvice[] | null>(null);
  const [filter, setFilter] = useState<string>("upgrade");
  const [busy, setBusy] = useState(false);
  const available = heroes.filter((h) => h.unlocked).length ? heroes.filter((h) => h.unlocked) : heroes;
  const itemByUid = useMemo(() => new Map(items.map((i) => [i.uid, i])), [items]);

  useEffect(() => {
    if (heroKey == null && available.length) setHeroKey(available[0].heroKey);
  }, [available, heroKey, setHeroKey]);

  async function run() {
    if (heroKey == null) return;
    setBusy(true);
    try {
      setAdvice(await api.analyze(heroKey, goal));
    } catch (e) {
      notify(errMsg(e), "err");
    } finally {
      setBusy(false);
    }
  }

  useEffect(() => {
    if (heroKey != null && items.length) run();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [heroKey, items]);

  const counts = useMemo(() => {
    const c: Record<string, number> = {};
    for (const a of advice ?? []) c[a.verdict] = (c[a.verdict] ?? 0) + 1;
    return c;
  }, [advice]);

  const rows = useMemo(() => {
    const list = (advice ?? []).filter((a) => !filter || a.verdict === filter);
    return list.sort(
      (a, b) =>
        (b.swapDeltaPct ?? -1e9) - (a.swapDeltaPct ?? -1e9) ||
        (itemByUid.get(b.uid)?.gradeRank ?? 0) - (itemByUid.get(a.uid)?.gradeRank ?? 0),
    );
  }, [advice, filter, itemByUid]);

  if (!items.length) return <div className="page empty">Importe seu save na aba Início primeiro.</div>;

  return (
    <div className="page optimizer">
      <aside className="card side">
        <h2>Análise de itens</h2>
        <label>
          Herói de referência
          <select value={heroKey ?? ""} onChange={(e) => setHeroKey(Number(e.target.value))}>
            {available.map((h) => (
              <option key={h.heroKey} value={h.heroKey}>
                {heroName(h)} ({h.class})
              </option>
            ))}
          </select>
        </label>
        <GoalForm goal={goal} onChange={setGoal} />
        <button className="primary" disabled={busy} onClick={run}>
          {busy ? "Analisando…" : "Reanalisar"}
        </button>
        <p className="muted small">
          <b>Upgrade</b> compara trocar um único item na build atual do herói escolhido. <b>Descartável</b> não depende
          do objetivo: o item é dominado em todos os stats por pelo menos tantos itens do mesmo tipo quanto o número
          de heróis desbloqueados que podem usá-lo. Itens com mod único (★) só são dominados por itens com o mesmo
          mod.
        </p>
      </aside>
      <section className="results">
        <div className="build-tabs">
          {(["upgrade", "discard", "keep", "equipped", "locked", ""] as const).map((v) => (
            <button key={v} className={filter === v ? "active" : ""} onClick={() => setFilter(v)} title={v ? VERDICTS[v].help : ""}>
              {v ? VERDICTS[v].label : "Todos"}{" "}
              <span className="muted">{v ? counts[v] ?? 0 : advice?.length ?? 0}</span>
            </button>
          ))}
        </div>
        <table className="grid items">
          <thead>
            <tr>
              <th>Veredito</th>
              <th>Item</th>
              <th>Tipo</th>
              <th>Raridade</th>
              <th>Nv</th>
              <th title="Variação do objetivo ao trocar só este item na build atual do herói">Troca</th>
              <th title="Itens do mesmo tipo iguais ou melhores em todos os stats / heróis que usam o tipo">Dominado</th>
              <th>Stats</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((a) => {
              const it = itemByUid.get(a.uid);
              if (!it) return null;
              const v = VERDICTS[a.verdict];
              return (
                <tr key={a.uid}>
                  <td>
                    <span className={`verdict ${v.cls}`} title={v.help}>
                      {v.label}
                    </span>
                  </td>
                  <td>
                    <ItemName name={it.namePt || it.nameEn} grade={it.grade} />
                    {a.slot != null && <div className="muted small">{SLOT_LABELS[a.slot]}</div>}
                  </td>
                  <td>
                    <GearLabel gear={it.gear} />
                  </td>
                  <td>
                    <GradeBadge grade={it.grade} />
                  </td>
                  <td>{it.level}</td>
                  <td className={a.swapDeltaPct == null ? "muted" : a.swapDeltaPct > 0.05 ? "pos" : a.swapDeltaPct < -0.05 ? "neg" : "muted"}>
                    {a.slot == null ? "não usa" : fmtPct(a.swapDeltaPct)}
                  </td>
                  <td>
                    {a.dominatedBy} / {a.usableHeroes}
                  </td>
                  <td>
                    <ModsList item={it} compact />
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
        {advice && !rows.length && <div className="empty">Nada nesta categoria.</div>}
      </section>
    </div>
  );
}
