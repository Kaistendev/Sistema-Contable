import { useEffect, useState, type FormEvent } from "react";
import { request } from "./api";
import type { Company } from "./App";

type AdjustmentType = "fiscal_adjustment" | "financial_reexpression";
type Period = { id: string; name: string; start_date: string; end_date: string; status: string };
type Methodology = {
  id: string;
  adjustment_type: AdjustmentType;
  code: string;
  version: string;
  method: string;
  source: string;
  effective_from: string;
  effective_to: string | null;
  parameters: { index_code: string; rounding: string };
  status: string;
  review_reference: string | null;
};
type AdjustmentIndex = {
  id: string;
  index_code: string;
  index_date: string;
  index_value: string;
  source_reference: string;
  source_description: string;
  status: string;
  review_reference: string | null;
};
type Workpaper = {
  journal_entry_line_id: string;
  journal_entry_id: string;
  account_id: string;
  index_code: string;
  base_index_date: string;
  target_index_date: string;
  base_amount: string;
  base_index_value: string;
  base_index_source_reference: string;
  base_index_review_reference: string;
  target_index_value: string;
  target_index_source_reference: string;
  target_index_review_reference: string;
  indexed_amount: string;
  adjustment_amount: string;
  source_reference: string;
};
type AdjustmentRun = {
  id: string;
  adjustment_type: AdjustmentType;
  period_id: string;
  period_start: string;
  period_end: string;
  methodology_id: string;
  methodology_version: string;
  methodology_code: string;
  methodology_source: string;
  methodology_review_reference: string;
  index_code: string;
  total_adjustment: string;
  generated_at: string;
  status: string;
  reviewed_by: string | null;
  review_reference: string | null;
  workpapers: Workpaper[];
};

type Props = {
  baseUrl: string;
  token: string;
  company: Company;
  periods: Period[];
  onError: (message: string | null) => void;
};

function runPath(type: AdjustmentType): string {
  return type === "fiscal_adjustment" ? "fiscal-adjustment-runs" : "financial-reexpression-runs";
}

export default function AdjustmentsWorkspace({ baseUrl, token, company, periods, onError }: Props) {
  const [adjustmentType, setAdjustmentType] = useState<AdjustmentType>("fiscal_adjustment");
  const [methodologies, setMethodologies] = useState<Methodology[]>([]);
  const [indices, setIndices] = useState<AdjustmentIndex[]>([]);
  const [runs, setRuns] = useState<AdjustmentRun[]>([]);
  const [selectedPeriodId, setSelectedPeriodId] = useState("");
  const [methodologyCode, setMethodologyCode] = useState("");
  const [methodologyVersion, setMethodologyVersion] = useState("1.0");
  const [methodologySource, setMethodologySource] = useState("");
  const [effectiveFrom, setEffectiveFrom] = useState("");
  const [effectiveTo, setEffectiveTo] = useState("");
  const [indexCode, setIndexCode] = useState("");
  const [indexDate, setIndexDate] = useState("");
  const [indexValue, setIndexValue] = useState("");
  const [indexSourceReference, setIndexSourceReference] = useState("");
  const [indexSourceDescription, setIndexSourceDescription] = useState("");
  const [selectedMethodologyId, setSelectedMethodologyId] = useState("");
  const [sourceLineId, setSourceLineId] = useState("");
  const [baseAmount, setBaseAmount] = useState("");
  const [baseIndexDate, setBaseIndexDate] = useState("");
  const [workpaperSource, setWorkpaperSource] = useState("");
  const [reviewReference, setReviewReference] = useState("");
  const [saving, setSaving] = useState(false);

  const closedPeriods = periods.filter((period) => period.status === "closed");
  const selectedPeriod = closedPeriods.find((period) => period.id === selectedPeriodId);
  const collectionPath = `/api/v1/companies/${company.id}`;

  useEffect(() => {
    const loadWorkspace = async () => {
      onError(null);
      try {
        const [methodologyList, indexList, runList] = await Promise.all([
          request<Methodology[]>(baseUrl, `${collectionPath}/adjustment-methodologies?adjustment_type=${adjustmentType}`, token),
          request<AdjustmentIndex[]>(baseUrl, `${collectionPath}/adjustment-indices`, token),
          request<AdjustmentRun[]>(baseUrl, `${collectionPath}/${runPath(adjustmentType)}`, token),
        ]);
        setMethodologies(methodologyList);
        setIndices(indexList);
        setRuns(runList);
        setSelectedMethodologyId((current) => methodologyList.some((item) => item.id === current && item.status === "approved")
          ? current
          : methodologyList.find((item) => item.status === "approved")?.id ?? "");
      } catch (reason) {
        onError(reason instanceof Error ? reason.message : "No se pudo cargar el espacio de ajustes.");
      }
    };
    void loadWorkspace();
  }, [baseUrl, collectionPath, token, adjustmentType, onError]);

  useEffect(() => {
    setSelectedPeriodId((current) => closedPeriods.some((period) => period.id === current)
      ? current
      : closedPeriods[0]?.id ?? "");
  }, [periods]);

  async function refresh() {
    const [methodologyList, indexList, runList] = await Promise.all([
      request<Methodology[]>(baseUrl, `${collectionPath}/adjustment-methodologies?adjustment_type=${adjustmentType}`, token),
      request<AdjustmentIndex[]>(baseUrl, `${collectionPath}/adjustment-indices`, token),
      request<AdjustmentRun[]>(baseUrl, `${collectionPath}/${runPath(adjustmentType)}`, token),
    ]);
    setMethodologies(methodologyList);
    setIndices(indexList);
    setRuns(runList);
    setSelectedMethodologyId((current) => methodologyList.some((item) => item.id === current && item.status === "approved")
      ? current
      : methodologyList.find((item) => item.status === "approved")?.id ?? "");
  }

  async function save(action: () => Promise<void>, fallback: string) {
    setSaving(true);
    onError(null);
    try {
      await action();
      await refresh();
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : fallback);
    } finally {
      setSaving(false);
    }
  }

  function createMethodology(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    void save(async () => {
      await request<Methodology>(baseUrl, `${collectionPath}/adjustment-methodologies`, token, {
        method: "POST",
        body: JSON.stringify({
          adjustment_type: adjustmentType,
          code: methodologyCode,
          version: methodologyVersion,
          method: "indexed_amount",
          source: methodologySource,
          effective_from: effectiveFrom,
          effective_to: effectiveTo || null,
          parameters: { index_code: indexCode, rounding: "exact_eight_decimal_places" },
        }),
      });
      setMethodologyCode("");
      setMethodologySource("");
    }, "No se pudo crear la metodología.");
  }

  function createIndex(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    void save(async () => {
      await request<AdjustmentIndex>(baseUrl, `${collectionPath}/adjustment-indices`, token, {
        method: "POST",
        body: JSON.stringify({
          index_code: indexCode,
          index_date: indexDate,
          index_value: indexValue,
          source_reference: indexSourceReference,
          source_description: indexSourceDescription,
        }),
      });
      setIndexValue("");
      setIndexSourceReference("");
      setIndexSourceDescription("");
    }, "No se pudo registrar el índice.");
  }

  async function approve(path: string) {
    if (!reviewReference.trim()) {
      onError("Indica la referencia documental de la revisión profesional.");
      return;
    }
    await save(async () => {
      await request(baseUrl, path, token, {
        method: "POST",
        body: JSON.stringify({ adjustment_type: adjustmentType, review_reference: reviewReference }),
      });
    }, "No se pudo registrar la aprobación.");
  }

  function createRun(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!selectedPeriod || !selectedMethodologyId) {
      onError("Selecciona un período cerrado y una metodología aprobada.");
      return;
    }
    void save(async () => {
      await request<AdjustmentRun>(baseUrl, `${collectionPath}/${runPath(adjustmentType)}`, token, {
        method: "POST",
        body: JSON.stringify({
          period_id: selectedPeriod.id,
          methodology_id: selectedMethodologyId,
          idempotency_key: crypto.randomUUID(),
          workpapers: [{
            journal_entry_line_id: sourceLineId,
            base_amount: baseAmount,
            base_index_date: baseIndexDate,
            target_index_date: selectedPeriod.end_date,
            source_reference: workpaperSource,
          }],
        }),
      });
      setSourceLineId("");
      setBaseAmount("");
      setWorkpaperSource("");
    }, "No se pudo calcular el ajuste.");
  }

  async function reviewRun(run: AdjustmentRun) {
    if (!reviewReference.trim()) {
      onError("Indica la referencia documental de la revisión profesional.");
      return;
    }
    await save(async () => {
      await request(baseUrl, `${collectionPath}/${runPath(adjustmentType)}/${run.id}/review`, token, {
        method: "POST",
        body: JSON.stringify({ review_reference: reviewReference }),
      });
    }, "No se pudo registrar la revisión.");
  }

  return (
    <div className="adjustments-workspace">
      <section className="panel">
        <div className="panel-heading">
          <div><p className="eyebrow">Ajustes y reexpresión</p><h2>Corridas separadas del mayor histórico</h2></div>
          <span className="status-chip">{company.functional_currency_code || "Moneda sin configurar"}</span>
        </div>
        <p className="muted">Las corridas son papeles de trabajo inmutables: no contabilizan ni cambian reportes históricos. Solo se habilita el método genérico de indexación exacta; usa fuentes e índices aprobados por el despacho.</p>
        <div className="phase-six-tabs">
          <button className={adjustmentType === "fiscal_adjustment" ? "active" : "secondary"} onClick={() => setAdjustmentType("fiscal_adjustment")}>Ajuste fiscal</button>
          <button className={adjustmentType === "financial_reexpression" ? "active" : "secondary"} onClick={() => setAdjustmentType("financial_reexpression")}>Reexpresión financiera</button>
        </div>
      </section>

      <section className="panel">
        <div className="panel-heading"><div><p className="eyebrow">Metodología versionada</p><h2>{adjustmentType === "fiscal_adjustment" ? "Ajuste fiscal" : "Reexpresión financiera"}</h2></div></div>
        <form className="form-grid" onSubmit={createMethodology}>
          <label>Código<input value={methodologyCode} onChange={(event) => setMethodologyCode(event.target.value)} required /></label>
          <label>Versión<input value={methodologyVersion} onChange={(event) => setMethodologyVersion(event.target.value)} required /></label>
          <label>Fuente / política aprobada<input value={methodologySource} onChange={(event) => setMethodologySource(event.target.value)} required /></label>
          <label>Código del índice<input value={indexCode} onChange={(event) => setIndexCode(event.target.value)} required /></label>
          <label>Vigente desde<input type="date" value={effectiveFrom} onChange={(event) => setEffectiveFrom(event.target.value)} required /></label>
          <label>Vigente hasta (opcional)<input type="date" value={effectiveTo} onChange={(event) => setEffectiveTo(event.target.value)} /></label>
          <button disabled={saving} type="submit">Crear metodología borrador</button>
        </form>
        <div className="adjustment-list">
          {methodologies.length === 0 ? <p className="empty-state">Aún no hay metodologías para este proceso.</p> : methodologies.map((methodology) => <article className="adjustment-item" key={methodology.id}>
            <div><strong>{methodology.code} · versión {methodology.version}</strong><p className="muted">{methodology.method} · Índice {methodology.parameters.index_code} · {methodology.effective_from} a {methodology.effective_to ?? "sin vencimiento"}</p><p className="muted">Fuente: {methodology.source}</p></div>
            <span className="status-chip">{methodology.status}</span>
            {methodology.status === "draft" && <button className="table-button" disabled={saving} onClick={() => void approve(`${collectionPath}/adjustment-methodologies/${methodology.id}/approve`)}>Aprobar metodología</button>}
            {methodology.status === "approved" && <label className="adjustment-select">Usar en corrida<select value={selectedMethodologyId} onChange={(event) => setSelectedMethodologyId(event.target.value)}><option value="">Seleccionar…</option>{methodologies.filter((item) => item.status === "approved").map((item) => <option key={item.id} value={item.id}>{item.code} · {item.version}</option>)}</select></label>}
          </article>)}
        </div>
      </section>

      <section className="panel">
        <div className="panel-heading"><div><p className="eyebrow">Series de índices</p><h2>Fuentes referenciadas y aprobadas</h2></div></div>
        <form className="form-grid" onSubmit={createIndex}>
          <label>Código<input value={indexCode} onChange={(event) => setIndexCode(event.target.value)} required /></label>
          <label>Fecha del índice<input type="date" value={indexDate} onChange={(event) => setIndexDate(event.target.value)} required /></label>
          <label>Valor decimal<input inputMode="decimal" value={indexValue} onChange={(event) => setIndexValue(event.target.value)} required /></label>
          <label>Referencia de fuente<input value={indexSourceReference} onChange={(event) => setIndexSourceReference(event.target.value)} required /></label>
          <label className="wide">Descripción de la fuente<input value={indexSourceDescription} onChange={(event) => setIndexSourceDescription(event.target.value)} required /></label>
          <button disabled={saving} type="submit">Registrar índice borrador</button>
        </form>
        <div className="table-wrap"><table><thead><tr><th>Serie / fecha</th><th>Valor</th><th>Fuente</th><th>Estado</th><th>Acción</th></tr></thead><tbody>
          {indices.map((index) => <tr key={index.id}><td>{index.index_code} · {index.index_date}</td><td>{index.index_value}</td><td>{index.source_reference} · {index.source_description}</td><td>{index.status}</td><td>{index.status === "draft" && <button className="table-button" disabled={saving} onClick={() => void approve(`${collectionPath}/adjustment-indices/${index.id}/approve`)}>Aprobar índice</button>}</td></tr>)}
        </tbody></table></div>
      </section>

      <section className="panel">
        <div className="panel-heading"><div><p className="eyebrow">Papeles de trabajo</p><h2>Generar corrida</h2></div></div>
        <p className="muted">Se requiere un período cerrado y una línea de asiento contabilizado en esa empresa y período. El importe debe coincidir con la línea fuente y los índices deben estar aprobados en las fechas indicadas.</p>
        <form className="form-grid" onSubmit={createRun}>
          <label>Período cerrado<select value={selectedPeriodId} onChange={(event) => setSelectedPeriodId(event.target.value)} required><option value="">Seleccionar…</option>{closedPeriods.map((period) => <option key={period.id} value={period.id}>{period.name} · {period.start_date} — {period.end_date}</option>)}</select></label>
          <label>Metodología aprobada<select value={selectedMethodologyId} onChange={(event) => setSelectedMethodologyId(event.target.value)} required><option value="">Seleccionar…</option>{methodologies.filter((item) => item.status === "approved").map((item) => <option key={item.id} value={item.id}>{item.code} · {item.version}</option>)}</select></label>
          <label>UUID de línea contable<input value={sourceLineId} onChange={(event) => setSourceLineId(event.target.value)} required /></label>
          <label>Importe base (Debe − Haber)<input inputMode="decimal" value={baseAmount} onChange={(event) => setBaseAmount(event.target.value)} required /></label>
          <label>Fecha índice base<input type="date" value={baseIndexDate} onChange={(event) => setBaseIndexDate(event.target.value)} required /></label>
          <label>Fecha índice final<input value={selectedPeriod?.end_date ?? "Selecciona un período"} readOnly /></label>
          <label className="wide">Referencia del papel de trabajo<input value={workpaperSource} onChange={(event) => setWorkpaperSource(event.target.value)} required /></label>
          <button disabled={saving || !closedPeriods.length} type="submit">Calcular sin contabilizar</button>
        </form>
        <label className="adjustment-review-reference">Referencia de revisión profesional<input value={reviewReference} onChange={(event) => setReviewReference(event.target.value)} placeholder="Informe, expediente o constancia" /></label>
        <div className="adjustment-list">
          {runs.length === 0 ? <p className="empty-state">No hay corridas para este proceso.</p> : runs.map((run) => <article className="adjustment-item adjustment-run" key={run.id}>
            <div className="panel-heading"><div><strong>{run.period_start} — {run.period_end} · {run.total_adjustment}</strong><p className="muted">Metodología {run.methodology_code} v{run.methodology_version} · {run.methodology_source} · revisión {run.methodology_review_reference}</p><p className="muted">Índice {run.index_code} · Generado {new Date(run.generated_at).toLocaleString()}</p></div><span className="status-chip">{run.status}</span></div>
            <p className="muted">Corrida {run.id}</p>
            {run.status === "pending_review" && <button className="table-button" disabled={saving} onClick={() => void reviewRun(run)}>Registrar revisión</button>}
            <div className="table-wrap"><table><thead><tr><th>Línea fuente</th><th>Importe base</th><th>Índices</th><th>Importe indexado</th><th>Ajuste</th><th>Referencia</th></tr></thead><tbody>
              {run.workpapers.map((paper) => <tr key={paper.journal_entry_line_id}><td>{paper.journal_entry_line_id}</td><td>{paper.base_amount}</td><td>{paper.base_index_value} ({paper.base_index_date}) · {paper.base_index_source_reference} / revisión {paper.base_index_review_reference} → {paper.target_index_value} ({paper.target_index_date}) · {paper.target_index_source_reference} / revisión {paper.target_index_review_reference}</td><td>{paper.indexed_amount}</td><td>{paper.adjustment_amount}</td><td>{paper.source_reference}</td></tr>)}
            </tbody></table></div>
            {run.review_reference && <p className="muted">Revisión profesional: {run.review_reference}</p>}
          </article>)}
        </div>
      </section>
    </div>
  );
}