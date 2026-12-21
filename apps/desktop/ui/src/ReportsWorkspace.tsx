import { useState, type FormEvent } from "react";
import { request } from "./api";
import type { Company } from "./App";

type StatementType = "income_statement" | "balance_sheet";
type ReportSource = {
  journal_entry_id: string;
  source_document_id: string | null;
  source_treasury_transaction_id: string | null;
};
type StatementLine = {
  account_id: string | null;
  code: string;
  name: string;
  account_class: string;
  debit_total: string;
  credit_total: string;
  net_amount: string;
  source_journal_entry_ids: string[];
  source_document_ids: string[];
  source_treasury_transaction_ids: string[];
  source_entries: ReportSource[];
};
type FinancialReport = {
  id: string;
  report_type: StatementType;
  parameters: { from: string; to: string; basis: string };
  report_version: string;
  currency_code: string | null;
  generated_by: string;
  generated_at: string;
  totals: Record<string, string>;
  lines: StatementLine[];
};

type Props = {
  baseUrl: string;
  token: string;
  company: Company;
  onError: (message: string | null) => void;
};

function currentMonthStart(): string {
  const today = new Date();
  return `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, "0")}-01`;
}

function currentDate(): string {
  const today = new Date();
  return `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, "0")}-${String(today.getDate()).padStart(2, "0")}`;
}

export default function ReportsWorkspace({ baseUrl, token, company, onError }: Props) {
  const [statement, setStatement] = useState<StatementType>("income_statement");
  const [fromDate, setFromDate] = useState(currentMonthStart);
  const [toDate, setToDate] = useState(currentDate);
  const [report, setReport] = useState<FinancialReport | null>(null);
  const [loading, setLoading] = useState(false);

  async function generateReport(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setLoading(true);
    onError(null);
    try {
      const query = new URLSearchParams({ statement, from: fromDate, to: toDate });
      const result = await request<FinancialReport>(
        baseUrl,
        `/api/v1/companies/${company.id}/financial-statements?${query}`,
        token,
      );
      setReport(result);
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo generar el reporte.");
    } finally {
      setLoading(false);
    }
  }

  async function exportCsv() {
    const query = new URLSearchParams({ statement, from: fromDate, to: toDate });
    setLoading(true);
    onError(null);
    try {
      const response = await fetch(
        `${baseUrl.replace(/\/$/, "")}/api/v1/companies/${company.id}/financial-statements/export.csv?${query}`,
        { headers: { Authorization: `Bearer ${token}` } },
      );
      if (!response.ok) {
        const body = await response.json().catch(() => ({})) as { message?: string };
        throw new Error(`${body.message ?? "La exportación falló."} (${response.status})`);
      }
      const file = URL.createObjectURL(await response.blob());
      const link = document.createElement("a");
      link.href = file;
      link.download = `reporte-${statement}-${fromDate}-${toDate}.csv`;
      link.click();
      window.setTimeout(() => URL.revokeObjectURL(file), 1000);
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo exportar el reporte.");
    } finally {
      setLoading(false);
    }
  }

  return (
    <div className="reports-workspace">
      <section className="panel">
        <div className="panel-heading">
          <div>
            <p className="eyebrow">Reportes financieros</p>
            <h2>Estados financieros y trazabilidad</h2>
          </div>
          <span className="status-chip">{company.functional_currency_code || "Moneda sin configurar"}</span>
        </div>
        <p className="muted">Cada ejecución conserva sus parámetros, versión y vínculos a los asientos y documentos fuente. El balance se presenta acumulado hasta la fecha final.</p>
        <form className="form-grid report-filters" onSubmit={generateReport}>
          <label>Estado financiero<select value={statement} onChange={(event) => setStatement(event.target.value as StatementType)}>
            <option value="income_statement">Estado de resultados</option>
            <option value="balance_sheet">Estado de situación financiera</option>
          </select></label>
          <label>Desde<input type="date" value={fromDate} onChange={(event) => setFromDate(event.target.value)} required /></label>
          <label>Hasta<input type="date" value={toDate} onChange={(event) => setToDate(event.target.value)} required /></label>
          <div className="report-actions">
            <button disabled={loading} type="submit">Generar reporte</button>
            <button className="secondary" disabled={loading} type="button" onClick={() => void exportCsv()}>Exportar CSV</button>
          </div>
        </form>
      </section>

      {report && <section className="panel">
        <div className="panel-heading">
          <div><p className="eyebrow">{report.report_type === "income_statement" ? "Estado de resultados" : "Estado de situación financiera"}</p><h2>Resultado generado</h2></div>
          <span className="status-chip">Versión {report.report_version}</span>
        </div>
        <dl className="details-grid report-metadata">
          <div><dt>Identificador</dt><dd>{report.id}</dd></div>
          <div><dt>Generado</dt><dd>{new Date(report.generated_at).toLocaleString()}</dd></div>
          <div><dt>Usuario</dt><dd>{report.generated_by}</dd></div>
          <div><dt>Parámetros</dt><dd>{report.parameters.from} — {report.parameters.to} · {report.parameters.basis}</dd></div>
        </dl>
        <div className="summary-row report-totals">
          {Object.entries(report.totals).map(([key, value]) => <div className="summary-card" key={key}>
            <span className="muted">{key.replaceAll("_", " ")}</span><strong>{value} {report.currency_code}</strong>
          </div>)}
        </div>
        <div className="table-wrap"><table>
          <thead><tr><th>Cuenta</th><th>Clase</th><th>Debe</th><th>Haber</th><th>Saldo</th><th>Fuentes trazables</th></tr></thead>
          <tbody>{report.lines.map((line) => <tr key={`${line.code}-${line.account_id ?? "derived"}`}>
            <td>{line.code} · {line.name}</td><td>{line.account_class}</td><td>{line.debit_total}</td><td>{line.credit_total}</td><td>{line.net_amount}</td>
            <td>{line.source_entries.length === 0 ? "—" : <details>
              <summary>{line.source_entries.length} asiento(s)</summary>
              <ul>{line.source_entries.map((source) => <li key={source.journal_entry_id}>
                Asiento {source.journal_entry_id}
                {source.source_document_id && <> · Documento {source.source_document_id}</>}
                {source.source_treasury_transaction_id && <> · Tesorería {source.source_treasury_transaction_id}</>}
              </li>)}</ul>
            </details>}</td>
          </tr>)}</tbody>
        </table></div>
      </section>}
    </div>
  );
}