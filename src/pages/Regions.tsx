import { useEffect, useMemo, useState } from "react";
import { api, errMsg, type HeroStage, type HeroView, type RegionReport } from "../api";
import { fmtNum, formationLabel, heroName } from "../labels";

interface Props {
  heroes: HeroView[];
  hasItems: boolean;
  notify: (msg: string, kind?: "ok" | "err") => void;
}

const DIFFICULTIES: [string, string][] = [
  ["NORMAL", "Normal"],
  ["NIGHTMARE", "Pesadelo"],
  ["HELL", "Inferno"],
  ["TORMENT", "Tormento"],
];
const DIFF_LABEL = Object.fromEntries(DIFFICULTIES);

const VERDICT: Record<HeroStage["verdict"], { label: string; cls: string }> = {
  facil: { label: "Fácil", cls: "v-upgrade" },
  ok: { label: "OK", cls: "v-equipped" },
  arriscado: { label: "Arriscado", cls: "v-locked" },
  impossivel: { label: "Não aguenta", cls: "v-discard" },
};

const ELEMENT_LABEL: Record<string, string> = {
  Physical: "Físico",
  Fire: "Fogo",
  Cold: "Gelo",
  Lightning: "Raio",
  Chaos: "Caos",
};

function fmtTime(s: number | null | undefined): string {
  if (s == null || !isFinite(s)) return "—";
  if (s < 60) return `${Math.max(1, Math.round(s))}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m${String(Math.round(s % 60)).padStart(2, "0")}`;
  return `${(s / 3600).toFixed(1)}h`;
}

export default function Regions({ heroes, hasItems, notify }: Props) {
  const [suggested, setSuggested] = useState(true);
  const [rep, setRep] = useState<RegionReport | null>(null);
  const [diff, setDiff] = useState("NORMAL");
  const [busy, setBusy] = useState(false);
  const heroByKey = useMemo(() => new Map(heroes.map((h) => [h.heroKey, h])), [heroes]);

  async function load(useSuggested: boolean) {
    setBusy(true);
    try {
      const r = await api.regionReport(useSuggested);
      setRep(r);
      // abre na dificuldade mais alta que alguém ainda aguenta
      const top = [...r.stages].reverse().find((s) => s.party.length > 0);
      if (top) setDiff(top.difficulty);
    } catch (e) {
      notify(errMsg(e), "err");
    } finally {
      setBusy(false);
    }
  }

  useEffect(() => {
    if (hasItems) load(suggested);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [suggested, hasItems]);

  if (!hasItems) return <div className="page empty">Importe seu save na aba Início primeiro.</div>;

  const stages = (rep?.stages ?? []).filter((s) => s.difficulty === diff);
  const order = rep?.heroes.map((h) => h.heroKey) ?? [];

  return (
    <div className="page">
      <section className="card market-head">
        <div>
          <h2>Melhores heróis por região</h2>
          <p className="muted small">
            Para cada estágio, estima quanto tempo cada herói leva para limpar as ondas e o chefe, e se aguenta o dano
            dos monstros daquela região, com armadura contra o nível do estágio e resistência ao elemento do monstro.
            O grupo sugerido usa até {rep?.partySize ?? 2} heróis (o número de vagas que as suas runas liberam).
          </p>
        </div>
        <div className="auto-controls">
          <div className="seg">
            <button className={suggested ? "active" : ""} onClick={() => setSuggested(true)}>
              Builds sugeridas
            </button>
            <button className={!suggested ? "active" : ""} onClick={() => setSuggested(false)}>
              Builds atuais
            </button>
          </div>
        </div>
      </section>

      {busy && <p className="busy">Calculando…</p>}

      {rep && (
        <div className="stat-row">
          {rep.heroes.map((h) => (
            <div className="card stat" key={h.heroKey}>
              <span className="muted small">
                {heroName(heroByKey.get(h.heroKey))} · {formationLabel(heroByKey.get(h.heroKey))} — mais longe que aguenta sozinho
              </span>
              <b>
                {h.bestStageNamePt ? `${h.bestStageNamePt} · nv ${h.bestStageLevel}` : "nenhum estágio"}
              </b>
              <span className="muted small">
                {h.bestStageDifficulty ? DIFF_LABEL[h.bestStageDifficulty] : ""} · DPS {fmtNum(h.dps, 1)} · Vida{" "}
                {fmtNum(h.maxHp)}
              </span>
            </div>
          ))}
        </div>
      )}

      {rep && (
        <p className="muted small">
          Sua formação hoje:{" "}
          <b>
            {heroes
              .filter((h) => h.formationPos != null)
              .sort((a, b) => (a.formationPos ?? 0) - (b.formationPos ?? 0))
              .map((h) => heroName(h))
              .join(" → ") || "não encontrada no save"}
          </b>{" "}
          · o jogo libera {rep.partySize} vagas com as suas runas.
        </p>
      )}

      <div className="build-tabs">
        {DIFFICULTIES.map(([k, label]) => (
          <button key={k} className={diff === k ? "active" : ""} onClick={() => setDiff(k)}>
            {label}
          </button>
        ))}
      </div>

      <table className="grid regions">
        <thead>
          <tr>
            <th>Nv</th>
            <th>Região</th>
            <th>Monstros</th>
            <th>Grupo sugerido</th>
            <th>Tempo do grupo</th>
            {order.map((k) => (
              <th key={k}>{heroName(heroByKey.get(k))}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {stages.map((s) => (
            <tr key={s.key} className={s.kind === "ACTBOSS" ? "boss-row" : ""}>
              <td>{s.level}</td>
              <td>
                <b>{s.namePt || s.nameEn}</b>
                <div className="muted small">
                  Ato {s.act} · {s.kind === "ACTBOSS" ? "Chefe de ato" : `estágio ${s.no}`}
                  {s.bossNamePt ? ` · chefe: ${s.bossNamePt}` : ""}
                </div>
              </td>
              <td>
                {s.elements.map((el) => (
                  <span key={el} className={`elem elem-${el.toLowerCase()}`}>
                    {ELEMENT_LABEL[el] ?? el}
                  </span>
                ))}
                {s.waves > 0 && (
                  <div className="muted small">
                    {s.waves} ondas × {s.perWave}
                  </div>
                )}
              </td>
              <td>
                {s.party.length ? (
                  s.party.map((k, i) => (
                    <span key={k}>
                      {i > 0 && " + "}
                      <b>{heroName(heroByKey.get(k))}</b>
                    </span>
                  ))
                ) : (
                  <span className="neg">ninguém aguenta</span>
                )}
              </td>
              <td>{fmtTime(s.partyClearSecs)}</td>
              {order.map((k) => {
                const h = s.ranking.find((r) => r.heroKey === k);
                if (!h) return <td key={k}></td>;
                const v = VERDICT[h.verdict];
                const margins = [h.waveMargin, h.bossMargin].filter((m): m is number => m != null);
                const worst = margins.length ? Math.min(...margins) : null;
                return (
                  <td key={k} title={`Margem de sobrevivência: ${worst == null ? "—" : worst >= 99 ? "sobra muito" : worst.toFixed(2) + "×"}`}>
                    <span className={`verdict ${v.cls}`}>{v.label}</span>
                    <div className="muted small">{fmtTime(h.clearSecs)}</div>
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>

      <p className="muted small">
        Estimativa de combate alvo único: não considera habilidades ativas, dano em área (que favorece Sorcerer e
        Slayer em ondas grandes), mods únicos nem o tanque puxando os ataques no grupo. Use para comparar heróis entre
        si e ver até onde cada um vai, não como tempo exato.
      </p>
    </div>
  );
}
