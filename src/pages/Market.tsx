import { useEffect, useMemo, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errMsg, type HeroView, type MarketReport } from "../api";
import { GearLabel, GradeBadge, ItemName } from "../components";
import { CURRENCIES, LOCATION_LABELS, fmtMoney, heroName } from "../labels";

interface Props {
  heroes: HeroView[];
  hasItems: boolean;
  notify: (msg: string, kind?: "ok" | "err") => void;
}

export default function Market({ heroes, hasItems, notify }: Props) {
  const [rep, setRep] = useState<MarketReport | null>(null);
  const [currency, setCurrency] = useState(7);
  const [busy, setBusy] = useState(false);
  const [onlySell, setOnlySell] = useState(false);
  const heroByKey = useMemo(() => new Map(heroes.map((h) => [h.heroKey, h])), [heroes]);

  async function load() {
    try {
      const r = await api.marketReport();
      setRep(r);
      if (r.currency) setCurrency(r.currency);
    } catch (e) {
      notify(errMsg(e), "err");
    }
  }
  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function refresh() {
    setBusy(true);
    try {
      const n = await api.refreshPrices(currency);
      notify(`Preços atualizados para ${n} tipos de item.`);
      await load();
    } catch (e) {
      notify(errMsg(e), "err");
    } finally {
      setBusy(false);
    }
  }

  const value = (c: { lowestCents: number | null; medianCents: number | null }) => c.lowestCents ?? c.medianCents ?? 0;
  const rows = useMemo(() => (rep?.items ?? []).filter((i) => !onlySell || i.discardable), [rep, onlySell]);
  const top = rows.find((i) => value(i) > 0);

  if (!hasItems) return <div className="page empty">Importe seu save na aba Início primeiro.</div>;

  return (
    <div className="page">
      <section className="card market-head">
        <div>
          <h2>Mercado da Steam</h2>
          <p className="muted small">
            Preços dos itens negociáveis do seu inventário no Mercado da Steam, consultados pela taskbarhero.wiki (que
            acompanha o mercado e entrega os preços em lote). Clique num item para abrir a busca dele no Mercado da Steam.
          </p>
        </div>
        <div className="auto-controls">
          <select value={currency} onChange={(e) => setCurrency(Number(e.target.value))}>
            {Object.entries(CURRENCIES).map(([k, v]) => (
              <option key={k} value={k}>
                {v}
              </option>
            ))}
          </select>
          <button className="primary" disabled={busy} onClick={refresh}>
            {busy ? "Consultando…" : "Atualizar preços"}
          </button>
        </div>
      </section>

      {rep && (
        <div className="stat-row">
          <div className="card stat">
            <span className="muted small">Valor total (menor oferta)</span>
            <b>{fmtMoney(rep.totalCents, rep.currency)}</b>
          </div>
          <div className="card stat">
            <span className="muted small">Pode vender sem perder nada</span>
            <b className="pos">{fmtMoney(rep.discardableCents, rep.currency)}</b>
          </div>
          <div className="card stat">
            <span className="muted small">Item mais valioso</span>
            <b>{top ? `${top.namePt || top.nameEn} · ${fmtMoney(value(top), rep.currency)}` : "—"}</b>
          </div>
          <div className="card stat">
            <span className="muted small">Itens com preço</span>
            <b>
              {rep.pricedItems} / {rep.marketableItems}
            </b>
            <span className="muted small">{rep.fetchedAt ? `atualizado ${rep.fetchedAt}` : "sem preços ainda"}</span>
          </div>
        </div>
      )}

      <div className="toolbar">
        <label className="inline">
          <input type="checkbox" checked={onlySell} onChange={(e) => setOnlySell(e.target.checked)} />
          Mostrar só os que posso vender (descartáveis)
        </label>
      </div>

      <table className="grid items">
        <thead>
          <tr>
            <th>Item</th>
            <th>Tipo</th>
            <th>Raridade</th>
            <th>Nv</th>
            <th>Onde</th>
            <th>Menor oferta</th>
            <th>Mediana</th>
            <th>Sugestão</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((i) => (
            <tr key={i.uid} onClick={() => openUrl(i.steamUrl).catch((e) => notify(errMsg(e), "err"))} title="Abrir no Mercado da Steam">
              <td>
                <ItemName name={i.namePt || i.nameEn} grade={i.grade} />
                <div className="muted small">{i.nameEn}</div>
              </td>
              <td>
                <GearLabel gear={i.gear} />
              </td>
              <td>
                <GradeBadge grade={i.grade} />
              </td>
              <td>{i.level}</td>
              <td>
                {i.location === "equipped" && i.heroKey != null ? `Equipado · ${heroName(heroByKey.get(i.heroKey))}` : LOCATION_LABELS[i.location]}
              </td>
              <td>
                <b>{fmtMoney(i.lowestCents, rep?.currency)}</b>
              </td>
              <td className="muted">{fmtMoney(i.medianCents, rep?.currency)}</td>
              <td>
                {i.discardable ? (
                  <span className="verdict v-upgrade" title="Há itens iguais ou melhores para todos os heróis que usam este tipo">
                    Vender
                  </span>
                ) : i.location === "equipped" ? (
                  <span className="verdict v-equipped">Em uso</span>
                ) : i.locked ? (
                  <span className="verdict v-locked">Protegido</span>
                ) : (
                  <span className="verdict v-keep" title="Ainda pode ser útil para algum herói">Guardar</span>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {rep && !rows.length && <div className="empty">Nenhum item negociável{onlySell ? " descartável" : ""} no inventário.</div>}
    </div>
  );
}
