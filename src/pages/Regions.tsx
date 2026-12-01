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
  const [suggested, setSuggested] = useState(false);
  const [refStage, setRefStage] = useState<number | null>(() => {
    try {
      const v = localStorage.getItem("tbh.refStage");
      return v ? Number(v) : null;
    } catch {
      return null;
    }
  });
  const [rep, setRep] = useState<RegionReport | null>(null);
  const [diff, setDiff] = useState("NORMAL");
  const [busy, setBusy] = useState(false);
  const heroByKey = useMemo(() => new Map(heroes.map((h) => [h.heroKey, h])), [heroes]);

  async function load(useSuggested: boolean) {
    setBusy(true);
    try {
      const r = await api.regionReport(useSuggested, refStage);
      setRep(r);
      // abre na dificuldade mais alta que alguém ainda aguenta
      const top =
        r.stages.find((s) => s.key === r.formationBestStage) ?? [...r.stages].reverse().find((s) => s.party.length > 0);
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
  }, [suggested, hasItems, refStage]);

  function chooseRef(v: string) {
    const n = v ? Number(v) : null;
    setRefStage(n);
    try {
      if (n) localStorage.setItem("tbh.refStage", String(n));
      else localStorage.removeItem("tbh.refStage");
    } catch {
      /* armazenamento indisponível */
    }
  }

  if (!hasItems) return <div className="page empty">Importe seu save na aba Início primeiro.</div>;

  const stages = (rep?.stages ?? []).filter((s) => s.difficulty === diff);
  const order = rep?.heroes.map((h) => h.heroKey) ?? [];

  return (
    <div className="page">
      <section className="card market-head">
        <div>
          <h2>Melhores heróis por região</h2>
          <p className="muted small">
            Estima se a sua formação aguenta cada estágio, lutando junta: soma o dano (com habilidades ativas e área) e
            divide o dano recebido, com armadura contra o nível do estágio e resistência ao elemento dos monstros. Para
            ficar realista, informe o estágio mais difícil que você já limpa: o modelo se calibra por ele.
          </p>
        </div>
        <div className="auto-controls">
          <label>
            Estágio mais difícil que você já limpa
            <select value={refStage ?? ""} onChange={(e) => chooseRef(e.target.value)}>
              <option value="">— não calibrar —</option>
              {(rep?.stages ?? []).map((s) => (
                <option key={s.key} value={s.key}>
                  {DIFF_LABEL[s.difficulty]} {s.act}-{s.kind === "ACTBOSS" ? "chefe" : s.no} · {s.namePt || s.nameEn} (nv {s.level})
                </option>
              ))}
            </select>
          </label>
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
        <div className="card formation-card">
          <span className="muted small">Sua formação ({rep.formation.map((k) => heroName(heroByKey.get(k))).join(" + ") || "não encontrada no save"}) aguenta até</span>
          <b>
            {(() => {
              const s = rep.stages.find((x) => x.key === rep.formationBestStage);
              return s ? `${DIFF_LABEL[s.difficulty]} ${s.act}-${s.kind === "ACTBOSS" ? "chefe" : s.no} · ${s.namePt || s.nameEn} (nv ${s.level})` : "—";
            })()}
          </b>
          <span className="muted small">
            {rep.referenceStage
              ? rep.calibration > 1.001
                ? `Calibrado pelo seu progresso (margens × ${rep.calibration.toFixed(1)}).`
                : "O modelo já concorda com o seu progresso, sem ajuste."
              : "Sem calibração: escolha acima o estágio mais difícil que você já limpa."}
          </span>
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
            <th>Sua formação</th>
            <th>Melhor grupo</th>
            {order.map((k) => (
              <th key={k}>
                {heroName(heroByKey.get(k))}
                <div className="muted small">sozinho</div>
              </th>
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
                {s.formation ? (
                  <>
                    <span className={`verdict ${VERDICT[s.formation.verdict].cls}`}>{VERDICT[s.formation.verdict].label}</span>
                    <div className="muted small">{fmtTime(s.formation.clearSecs)}</div>
                  </>
                ) : (
                  <span className="muted">—</span>
                )}
              </td>
              <td>
                {s.party.length ? (
                  <>
                    {s.party.map((k, i) => (
                      <span key={k}>
                        {i > 0 && " + "}
                        <b>{heroName(heroByKey.get(k))}</b>
                      </span>
                    ))}
                    <div className="muted small">{fmtTime(s.partyClearSecs)}</div>
                  </>
                ) : (
                  <span className="neg">ninguém aguenta</span>
                )}
              </td>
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
        Estimativa: o dano das habilidades ativas usa os níveis do seu save; habilidades em área contam como atingindo
        até 3 monstros. Não simula o tanque puxando os ataques, os mods únicos nem efeitos como congelamento. Por isso a
        calibração pelo seu progresso real é recomendada. Os tempos são aproximados.
      </p>
    </div>
  );
}
