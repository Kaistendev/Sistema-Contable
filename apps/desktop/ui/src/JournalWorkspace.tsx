import { Fragment, useEffect, useState, type FormEvent } from "react";
import { request } from "./api";
import type { Company } from "./App";

type FiscalYear = { id: string; name: string; start_date: string; end_date: string; status: string };
type Period = { id: string; name: string; start_date: string; end_date: string; status: string };
type Account = {
  id: string;
  code: string;
  name: string;
  allows_posting: boolean;
  status: string;
};
type JournalEntry = {
  id: string;
  period_id: string;
  entry_date: string;
  reference: string | null;
  description: string;
  status: "draft" | "posted" | "reversed";
  reversal_of: string | null;
  created_at: string;
  posted_at: string | null;
  total_debit: string;
  total_credit: string;
  lines: JournalEntryLine[];
};
type JournalEntryLine = {
  line_number: number;
  account_id: string;
  account_code: string;
  account_name: string;
  description: string | null;
  debit: string;
  credit: string;
};
type EntryLineDraft = {
  id: string;
  account_id: string;
  description: string;
  debit: string;
  credit: string;
};
type LedgerLine = {
  journal_entry_id: string;
  entry_date: string;
  reference: string | null;
  description: string;
  line_description: string | null;
  debit: string;
  credit: string;
  running_balance: string;
};
type TrialBalanceRow = {
  account_id: string;
  code: string;
  name: string;
  debit_total: string;
  credit_total: string;
  balance_debit: string;
  balance_credit: string;
};
type ReportMode = "journal" | "ledger" | "trial";

type Props = {
  baseUrl: string;
  token: string;
  company: Company;
  onError: (message: string | null) => void;
};

function localDate(date: Date): string {
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

function newEntryLine(): EntryLineDraft {
  return { id: crypto.randomUUID(), account_id: "", description: "", debit: "0", credit: "0" };
}

function currentMonthStart(): string {
  const today = new Date();
  return `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, "0")}-01`;
}

export default function JournalWorkspace({ baseUrl, token, company, onError }: Props) {
  const [years, setYears] = useState<FiscalYear[]>([]);
  const [periods, setPeriods] = useState<Period[]>([]);
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [selectedYearId, setSelectedYearId] = useState("");
  const [selectedPeriodId, setSelectedPeriodId] = useState("");
  const [entryDate, setEntryDate] = useState(() => localDate(new Date()));
  const [reference, setReference] = useState("");
  const [description, setDescription] = useState("");
  const [lines, setLines] = useState<EntryLineDraft[]>(() => [newEntryLine(), newEntryLine()]);
  const [idempotencyKey, setIdempotencyKey] = useState(() => crypto.randomUUID());
  const [pendingDraft, setPendingDraft] = useState<JournalEntry | null>(null);
  const [entries, setEntries] = useState<JournalEntry[]>([]);
  const [ledger, setLedger] = useState<LedgerLine[]>([]);
  const [trialBalance, setTrialBalance] = useState<TrialBalanceRow[]>([]);
  const [reportMode, setReportMode] = useState<ReportMode>("journal");
  const [selectedAccountId, setSelectedAccountId] = useState("");
  const [fromDate, setFromDate] = useState(currentMonthStart);
  const [toDate, setToDate] = useState(() => localDate(new Date()));
  const [reversal, setReversal] = useState<{ entry: JournalEntry; date: string; reason: string } | null>(null);
  const [loading, setLoading] = useState(true);
  const [reportLoading, setReportLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    async function loadSupport() {
      setLoading(true);
      onError(null);
      try {
        const [yearList, accountList] = await Promise.all([
          request<FiscalYear[]>(baseUrl, `/api/v1/companies/${company.id}/fiscal-years`, token),
          request<Account[]>(baseUrl, `/api/v1/companies/${company.id}/accounts`, token),
        ]);
        if (!active) return;
        setYears(yearList);
        setAccounts(accountList);
        const today = localDate(new Date());
        const currentYear = yearList.find((year) => year.start_date <= today && year.end_date >= today);
        setSelectedYearId(currentYear?.id ?? yearList[0]?.id ?? "");
        setSelectedAccountId((current) =>
          accountList.some((account) => account.id === current && account.allows_posting && account.status === "active")
            ? current
            : accountList.find((account) => account.allows_posting && account.status === "active")?.id ?? "",
        );
      } catch (reason) {
        if (active) onError(reason instanceof Error ? reason.message : "No se pudo cargar la configuración contable.");
      } finally {
        if (active) setLoading(false);
      }
    }
    void loadSupport();
    return () => { active = false; };
  }, [baseUrl, token, company.id, onError]);

  useEffect(() => {
    if (!selectedYearId) {
      setPeriods([]);
      setSelectedPeriodId("");
      return;
    }
    let active = true;
    async function loadPeriods() {
      try {
        const result = await request<Period[]>(
          baseUrl,
          `/api/v1/companies/${company.id}/fiscal-years/${selectedYearId}/periods`,
          token,
        );
        if (!active) return;
        setPeriods(result);
        setSelectedPeriodId((current) =>
          result.some((period) => period.id === current && period.status === "open")
            ? current
            : result.find((period) => period.status === "open")?.id ?? "",
        );
      } catch (reason) {
        if (active) onError(reason instanceof Error ? reason.message : "No se pudieron cargar los períodos.");
      }
    }
    void loadPeriods();
    return () => { active = false; };
  }, [baseUrl, token, company.id, selectedYearId, onError]);

  const selectedPeriod = periods.find((period) => period.id === selectedPeriodId);
  const activeAccounts = accounts.filter((account) => account.allows_posting && account.status === "active");

  useEffect(() => {
    if (!selectedPeriod) return;
    setEntryDate((current) =>
      current >= selectedPeriod.start_date && current <= selectedPeriod.end_date
        ? current
        : selectedPeriod.start_date,
    );
  }, [selectedPeriod]);

  async function loadReport() {
    if (!fromDate || !toDate || fromDate > toDate) {
      onError("El rango de fechas del reporte no es válido.");
      return;
    }
    setReportLoading(true);
    onError(null);
    const range = `?from=${encodeURIComponent(fromDate)}&to=${encodeURIComponent(toDate)}`;
    try {
      if (reportMode === "journal") {
        setEntries(await request<JournalEntry[]>(baseUrl, `/api/v1/companies/${company.id}/journal-entries${range}`, token));
      } else if (reportMode === "ledger") {
        if (!selectedAccountId) {
          onError("Selecciona una cuenta para consultar el mayor.");
          return;
        }
        setLedger(await request<LedgerLine[]>(
          baseUrl,
          `/api/v1/companies/${company.id}/accounts/${selectedAccountId}/ledger${range}`,
          token,
        ));
      } else {
        setTrialBalance(await request<TrialBalanceRow[]>(baseUrl, `/api/v1/companies/${company.id}/trial-balance${range}`, token));
      }
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo generar el reporte.");
    } finally {
      setReportLoading(false);
    }
  }

  async function postDraft(entry: JournalEntry) {
    setSaving(true);
    onError(null);
    try {
      await request<JournalEntry>(
        baseUrl,
        `/api/v1/companies/${company.id}/journal-entries/${entry.id}/post`,
        token,
        { method: "POST" },
      );
      setPendingDraft(null);
      setNotice("Asiento contabilizado correctamente.");
      await loadReport();
    } catch (reason) {
      onError(reason instanceof Error
        ? `El borrador ${entry.id} está guardado, pero no se pudo contabilizar: ${reason.message}`
        : `El borrador ${entry.id} está guardado y requiere contabilización.`);
    } finally {
      setSaving(false);
    }
  }

  async function createEntry(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!selectedPeriodId) {
      onError("Selecciona un período abierto antes de crear el asiento.");
      return;
    }
    setSaving(true);
    setNotice(null);
    onError(null);
    try {
      const draft = await request<JournalEntry>(
        baseUrl,
        `/api/v1/companies/${company.id}/journal-entries`,
        token,
        {
          method: "POST",
          body: JSON.stringify({
            idempotency_key: idempotencyKey,
            period_id: selectedPeriodId,
            entry_date: entryDate,
            reference: reference.trim() || null,
            description: description.trim(),
            lines: lines.map((line) => ({
              account_id: line.account_id,
              description: line.description.trim() || null,
              debit: line.debit,
              credit: line.credit,
            })),
          }),
        },
      );
      setPendingDraft(draft);
      setIdempotencyKey(crypto.randomUUID());
      setReference("");
      setDescription("");
      setLines([newEntryLine(), newEntryLine()]);
      await postDraft(draft);
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo guardar el asiento.");
    } finally {
      setSaving(false);
    }
  }

  async function reverseEntry(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!reversal) return;
    setSaving(true);
    onError(null);
    try {
      await request<JournalEntry>(
        baseUrl,
        `/api/v1/companies/${company.id}/journal-entries/${reversal.entry.id}/reverse`,
        token,
        {
          method: "POST",
          body: JSON.stringify({
            idempotency_key: crypto.randomUUID(),
            reversal_date: reversal.date,
            reason: reversal.reason.trim(),
          }),
        },
      );
      setReversal(null);
      setNotice("Reverso registrado y auditado.");
      await loadReport();
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo registrar el reverso.");
    } finally {
      setSaving(false);
    }
  }

  const changeLine = (id: string, field: keyof Omit<EntryLineDraft, "id">, value: string) => {
    setLines((current) => current.map((line) => line.id === id ? { ...line, [field]: value } : line));
  };

  return (
    <>
      <section className="panel">
        <p className="eyebrow">Partida doble</p>
        <h3>Crear y contabilizar asiento manual</h3>
        <p className="muted">Los importes se envían como decimales exactos. El servidor valida Debe = Haber y conserva la trazabilidad del asiento.</p>
        {loading ? <p className="muted">Cargando períodos y cuentas…</p> : (
          <form className="stack-form" onSubmit={createEntry}>
            <div className="form-grid">
              <label>Ejercicio<select value={selectedYearId} onChange={(event) => setSelectedYearId(event.target.value)} required>
                <option value="">Seleccionar ejercicio</option>
                {years.map((year) => <option key={year.id} value={year.id}>{year.name} · {year.status}</option>)}
              </select></label>
              <label>Período<select value={selectedPeriodId} onChange={(event) => setSelectedPeriodId(event.target.value)} required>
                <option value="">Seleccionar período abierto</option>
                {periods.filter((period) => period.status === "open").map((period) => (
                  <option key={period.id} value={period.id}>{period.name} · {period.start_date} – {period.end_date}</option>
                ))}
              </select></label>
              <label>Fecha<input type="date" value={entryDate} min={selectedPeriod?.start_date} max={selectedPeriod?.end_date} onChange={(event) => setEntryDate(event.target.value)} required /></label>
              <label>Referencia (opcional)<input value={reference} onChange={(event) => setReference(event.target.value)} maxLength={100} /></label>
              <label className="wide">Descripción<input value={description} onChange={(event) => setDescription(event.target.value)} maxLength={500} required /></label>
            </div>
            <div className="table-wrap">
              <table className="journal-lines-table">
                <thead><tr><th>Cuenta</th><th>Detalle</th><th>Debe</th><th>Haber</th><th>Acción</th></tr></thead>
                <tbody>{lines.map((line, index) => (
                  <tr key={line.id}>
                    <td><select aria-label={`Cuenta de línea ${index + 1}`} value={line.account_id} onChange={(event) => changeLine(line.id, "account_id", event.target.value)} required>
                      <option value="">Seleccionar cuenta</option>
                      {activeAccounts.map((account) => <option key={account.id} value={account.id}>{account.code} · {account.name}</option>)}
                    </select></td>
                    <td><input aria-label={`Detalle de línea ${index + 1}`} value={line.description} onChange={(event) => changeLine(line.id, "description", event.target.value)} maxLength={500} /></td>
                    <td><input aria-label={`Debe de línea ${index + 1}`} inputMode="decimal" value={line.debit} onChange={(event) => changeLine(line.id, "debit", event.target.value)} required /></td>
                    <td><input aria-label={`Haber de línea ${index + 1}`} inputMode="decimal" value={line.credit} onChange={(event) => changeLine(line.id, "credit", event.target.value)} required /></td>
                    <td><button className="table-button" type="button" disabled={lines.length <= 2} onClick={() => setLines((current) => current.filter((item) => item.id !== line.id))}>Quitar</button></td>
                  </tr>
                ))}</tbody>
              </table>
            </div>
            <div className="inline-form">
              <button className="secondary" type="button" onClick={() => setLines((current) => [...current, newEntryLine()])} disabled={lines.length >= 200}>Añadir línea</button>
              <button type="submit" disabled={saving || !selectedPeriodId || activeAccounts.length === 0}>{saving ? "Procesando…" : "Crear y contabilizar"}</button>
            </div>
          </form>
        )}
        {pendingDraft && <div className="pending-draft">
          <p>El borrador <strong>{pendingDraft.reference || pendingDraft.id}</strong> quedó guardado y todavía no está contabilizado.</p>
          <button type="button" disabled={saving} onClick={() => void postDraft(pendingDraft)}>Reintentar contabilización</button>
        </div>}
        {notice && <p className="success-notice" role="status">{notice}</p>}
      </section>

      <section className="panel">
        <div className="card-heading"><div><p className="eyebrow">Solo movimientos contabilizados</p><h3>Libros y reportes</h3></div></div>
        <div className="form-grid report-filters">
          <label>Reporte<select value={reportMode} onChange={(event) => setReportMode(event.target.value as ReportMode)}>
            <option value="journal">Libro Diario</option>
            <option value="ledger">Libro Mayor</option>
            <option value="trial">Balance de comprobación</option>
          </select></label>
          {reportMode === "ledger" && <label>Cuenta<select value={selectedAccountId} onChange={(event) => setSelectedAccountId(event.target.value)}>
            <option value="">Seleccionar cuenta</option>
            {accounts.map((account) => <option key={account.id} value={account.id}>{account.code} · {account.name}</option>)}
          </select></label>}
          <label>Desde<input type="date" value={fromDate} onChange={(event) => setFromDate(event.target.value)} required /></label>
          <label>Hasta<input type="date" value={toDate} onChange={(event) => setToDate(event.target.value)} required /></label>
          <button type="button" disabled={reportLoading} onClick={() => void loadReport()}>{reportLoading ? "Generando…" : "Generar reporte"}</button>
        </div>

        {reportMode === "journal" && <div className="table-wrap"><table>
          <thead><tr><th>Fecha</th><th>Referencia</th><th>Descripción</th><th>Debe</th><th>Haber</th><th>Estado</th><th>Acción</th></tr></thead>
          <tbody>{entries.map((entry) => <Fragment key={entry.id}>
            <tr>
              <td>{entry.entry_date}</td><td>{entry.reference || "—"}</td><td>{entry.description}</td>
              <td>{entry.total_debit}</td><td>{entry.total_credit}</td><td>{entry.status}</td>
              <td>{entry.status === "posted" && <button className="table-button" type="button" onClick={() => setReversal({ entry, date: entry.entry_date, reason: "" })}>Reversar</button>}</td>
            </tr>
            <tr className="journal-entry-detail"><td colSpan={7}><table>
              <thead><tr><th>Línea</th><th>Cuenta</th><th>Detalle</th><th>Debe</th><th>Haber</th></tr></thead>
              <tbody>{entry.lines.map((line) => <tr key={line.line_number}>
                <td>{line.line_number}</td><td>{line.account_code} · {line.account_name}</td><td>{line.description || "—"}</td>
                <td>{line.debit}</td><td>{line.credit}</td>
              </tr>)}</tbody>
            </table></td></tr>
          </Fragment>)}</tbody>
        </table>{entries.length === 0 && <p className="empty-state">No hay asientos contabilizados para ese rango.</p>}</div>}

        {reportMode === "ledger" && <div className="table-wrap"><table>
          <thead><tr><th>Fecha</th><th>Asiento</th><th>Descripción</th><th>Debe</th><th>Haber</th><th>Saldo según naturaleza</th></tr></thead>
          <tbody>{ledger.map((line, index) => <tr key={`${line.journal_entry_id}-${index}`}>
            <td>{line.entry_date}</td><td>{line.reference || line.journal_entry_id}</td><td>{line.line_description || line.description}</td>
            <td>{line.debit}</td><td>{line.credit}</td><td>{line.running_balance}</td>
          </tr>)}</tbody>
        </table>{ledger.length === 0 && <p className="empty-state">No hay movimientos para esa cuenta y rango.</p>}</div>}

        {reportMode === "trial" && <div className="table-wrap"><table>
          <thead><tr><th>Código</th><th>Cuenta</th><th>Total Debe</th><th>Total Haber</th><th>Saldo Debe</th><th>Saldo Haber</th></tr></thead>
          <tbody>{trialBalance.map((row) => <tr key={row.account_id}>
            <td>{row.code}</td><td>{row.name}</td><td>{row.debit_total}</td><td>{row.credit_total}</td><td>{row.balance_debit}</td><td>{row.balance_credit}</td>
          </tr>)}</tbody>
        </table>{trialBalance.length === 0 && <p className="empty-state">No hay movimientos para ese rango.</p>}</div>}

        {reversal && <form className="form-grid reversal-form" onSubmit={reverseEntry}>
          <p className="muted wide">Reversar {reversal.entry.reference || reversal.entry.id}; se creará un asiento inverso vinculado y el original quedará protegido.</p>
          <label>Fecha del reverso<input type="date" value={reversal.date} onChange={(event) => setReversal({ ...reversal, date: event.target.value })} required /></label>
          <label>Motivo<input value={reversal.reason} onChange={(event) => setReversal({ ...reversal, reason: event.target.value })} minLength={3} maxLength={500} required /></label>
          <div className="inline-form wide"><button disabled={saving} type="submit">Confirmar reverso</button><button className="secondary" type="button" onClick={() => setReversal(null)}>Cancelar</button></div>
        </form>}
      </section>
    </>
  );
}