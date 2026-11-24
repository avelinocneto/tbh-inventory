import { useEffect, useMemo, useState } from "react";
import { api, errMsg, type BuildView, type Goal, type HeroView, type OptimizeResponse } from "../api";
import { GearLabel, GoalForm, GradeBadge, ItemName, SummaryTable } from "../components";
import { SLOT_LABELS, fmtNum, fmtPct, goalLabel, heroName } from "../labels";

interface Props {
  heroes: HeroView[];
  goal: Goal;
  setGoal: (g: Goal) => void;
  heroKey: number | null;
  setHeroKey: (k: number) => void;
  notify: (msg: string, kind?: "ok" | "err") => void;
}

export default function Optimizer({ heroes, goal, setGoal, heroKey, setHeroKey, notify }: Props) {
  const [includeOthers, setIncludeOthers] = useState(false);
  const [includeTrading, setIncludeTrading] = useState(false);
  const [res, setRes] = useState<OptimizeResponse | null>(null);
  const [sel, setSel] = useState(0);
  const [busy, setBusy] = useState(false);
  const [saveName, setSaveName] = useState("");

  const available = heroes.filter((h) => h.unlocked).length ? heroes.filter((h) => h.unlocked) : heroes;
  const heroByKey = useMemo(() => new Map(heroes.map((h) => [h.heroKey, h])), [heroes]);

  useEffect(() => {
    if (heroKey == null && available.length) setHeroKey(available[0].heroKey);
  }, [available, heroKey, setHeroKey]);

  async function run() {
    if (heroKey == null) return;
    setBusy(true);
    try {
      const r = await api.optimize({ heroKey, goal, includeOtherHeroes: includeOthers, includeTrading, topN: 5 });
      setRes(r);
      setSel(0);
    } catch (e) {
      notify(errMsg(e), "err");
    } finally {
      setBusy(false);
    }
  }

  async function save(b: BuildView) {
    if (heroKey == null) return;
    const name = saveName.trim() || `${heroName(heroByKey.get(heroKey))} — ${goalLabel(goal)}`;
    try {
      await api.saveBuild(name, heroKey, goalLabel(goal), b);
      notify("Build salva.");
      setSaveName("");
    } catch (e) {
      notify(errMsg(e), "err");
    }
  }

  const best = res?.builds[sel];

  return (
    <div className="page optimizer">
      <aside className="card side">
        <h2>Otimizar build</h2>
        <label>
          Herói
          <select value={heroKey ?? ""} onChange={(e) => setHeroKey(Number(e.target.value))}>
            {available.map((h) => (
              <option key={h.heroKey} value={h.heroKey}>
                {heroName(h)} ({h.class})
              </option>
            ))}
          </select>
        </label>
        <GoalForm goal={goal} onChange={setGoal} />
        <label className="inline">
          <input type="checkbox" checked={includeOthers} onChange={(e) => setIncludeOthers(e.target.checked)} />
          Pegar itens equipados em outros heróis
        </label>
        <label className="inline">
          <input type="checkbox" checked={includeTrading} onChange={(e) => setIncludeTrading(e.target.checked)} />
          Incluir itens no navio de troca
        </label>
        <button className="primary" disabled={busy || heroKey == null} onClick={run}>
          {busy ? "Calculando…" : "Encontrar melhores combinações"}
        </button>
        {res && (
          <p className="muted small">
            {res.stats.evaluated.toLocaleString("pt-BR")} combinações avaliadas ·{" "}
            {res.stats.exhaustive ? "busca exata" : "busca heurística (beam)"}
            <br />
            Candidatos por slot após cortar dominados: {res.stats.afterPruning.join(" · ")}
          </p>
        )}
      </aside>

      <section className="results">
        {!res && <div className="empty">Escolha o herói e o objetivo, depois clique em “Encontrar melhores combinações”.</div>}
        {res && best && (
          <>
            <div className="build-tabs">
              {res.builds.map((b, i) => (
                <button key={i} className={i === sel ? "active" : ""} onClick={() => setSel(i)}>
                  #{i + 1} <b className={b.deltaPct && b.deltaPct > 0.05 ? "pos" : "muted"}>{fmtPct(b.deltaPct)}</b>
                  {!b.meets && <span className="neg"> ⚠</span>}
                </button>
              ))}
            </div>
            {!best.meets && <p className="warn">Nenhuma combinação atinge o EHP mínimo. Esta é a mais próxima.</p>}
            <div className="cols">
              <div className="card">
                <h3>
                  Build #{sel + 1} <span className="muted">{goalLabel(goal)}</span>
                </h3>
                <table className="grid picks">
                  <thead>
                    <tr>
                      <th>Slot</th>
                      <th>Atual</th>
                      <th>Sugerido</th>
                    </tr>
                  </thead>
                  <tbody>
                    {best.picks.map((p) => {
                      const cur = res.current.picks[p.slot];
                      return (
                        <tr key={p.slot} className={p.changed ? "changed" : ""}>
                          <td>
                            {SLOT_LABELS[p.slot]}
                            <div className="muted small">
                              <GearLabel gear={p.gear} />
                            </div>
                          </td>
                          <td>
                            {cur.uid ? (
                              <>
                                <ItemName name={cur.namePt || cur.nameEn || "?"} grade={cur.grade ?? "COMMON"} />{" "}
                                <span className="muted small">nv {cur.level}</span>
                              </>
                            ) : (
                              <span className="muted">vazio</span>
                            )}
                          </td>
                          <td>
                            {p.uid ? (
                              <>
                                {p.changed && <span className="arrow">→ </span>}
                                <ItemName name={p.namePt || p.nameEn || "?"} grade={p.grade ?? "COMMON"} /> <GradeBadge grade={p.grade} />{" "}
                                <span className="muted small">nv {p.level}</span>
                                {p.takenFromHero != null && (
                                  <div className="warn small">tirar de {heroName(heroByKey.get(p.takenFromHero))}</div>
                                )}
                              </>
                            ) : (
                              <span className="muted">— sem item disponível —</span>
                            )}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
                <div className="actions">
                  <input
                    placeholder={`${heroName(heroByKey.get(heroKey ?? 0))} — ${goalLabel(goal)}`}
                    value={saveName}
                    onChange={(e) => setSaveName(e.target.value)}
                  />
                  <button onClick={() => save(best)}>Salvar build</button>
                </div>
              </div>
              <div className="card">
                <h3>Stats: sugerida vs. atual</h3>
                <SummaryTable s={best.summary} compare={res.current.summary} />
                <p className="muted small">
                  Pontuação do objetivo: {fmtNum(best.value, 2)} (atual {fmtNum(res.current.value, 2)})
                </p>
              </div>
            </div>
          </>
        )}
      </section>
    </div>
  );
}
