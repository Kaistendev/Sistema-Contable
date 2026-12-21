import { useEffect, useMemo, useState, type FormEvent } from "react";
import { request } from "./api";
import type { Company } from "./App";

type Props = {
  baseUrl: string;
  token: string;
  company: Company;
  onError: (message: string | null) => void;
};

type Currency = { currency_code: string; name: string; enabled: boolean };
type FiscalYear = { id: string; name: string; status: string };
type Period = { id: string; name: string; start_date: string; end_date: string; status: string };
type ChartAccount = {
  id: string;
  code: string;
  name: string;
  account_class: string;
  normal_balance: "debit" | "credit";
  allows_posting: boolean;
  status: string;
};
type TreasuryAccount = {
  id: string;
  name: string;
  account_type: "bank" | "cash";
  currency_code: string;
  chart_account_id: string;
  bank_name: string | null;
  status: string;
  balance: string;
  ledger_balance: string;
};
type OpenBalance = {
  document_id: string;
  document_number: string;
  document_type: string;
  direction: "receivable" | "payable";
  third_party_id: string;
  third_party_name: string;
  issued_on: string;
  due_on: string | null;
  accounting_date: string;
  currency_code: string;
  exchange_rate: string;
  original_amount: string;
  balance: string;
  status: string;
  control_account_id: string;
};
type TreasuryTransaction = {
  id: string;
  transaction_type: "receipt" | "payment" | "transfer";
  period_id: string;
  transaction_date: string;
  treasury_account_id: string;
  destination_account_id: string | null;
  third_party_id: string | null;
  currency_code: string;
  exchange_rate: string;
  amount: string;
  functional_amount: string;
  reference: string | null;
  description: string;
  status: string;
  journal_entry_id: string;
  applications: { document_id: string; amount: string; functional_amount: string }[];
};

type TransactionType = TreasuryTransaction["transaction_type"];

function localDate() {
  const date = new Date();
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
}

function sumDecimals(values: string[]): string | null {
  let total = 0n;
  for (const value of values) {
    if (!/^\d+(\.\d{1,8})?$/.test(value)) return null;
    const [whole, fraction = ""] = value.split(".");
    total += BigInt(whole) * 100_000_000n + BigInt(fraction.padEnd(8, "0"));
  }
  const whole = total / 100_000_000n;
  const fraction = String(total % 100_000_000n).padStart(8, "0").replace(/0+$/, "");
  return fraction ? `${whole}.${fraction}` : String(whole);
}

function typeLabel(type: TransactionType) {
  return type === "receipt" ? "Cobro" : type === "payment" ? "Pago" : "Transferencia";
}

export default function TreasuryWorkspace({ baseUrl, token, company, onError }: Props) {
  const [accounts, setAccounts] = useState<TreasuryAccount[]>([]);
  const [currencies, setCurrencies] = useState<Currency[]>([]);
  const [periods, setPeriods] = useState<Period[]>([]);
  const [chartAccounts, setChartAccounts] = useState<ChartAccount[]>([]);
  const [receivables, setReceivables] = useState<OpenBalance[]>([]);
  const [payables, setPayables] = useState<OpenBalance[]>([]);
  const [transactions, setTransactions] = useState<TreasuryTransaction[]>([]);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [transactionType, setTransactionType] = useState<TransactionType>("receipt");
  const [periodId, setPeriodId] = useState("");
  const [transactionDate, setTransactionDate] = useState(localDate());
  const [treasuryAccountId, setTreasuryAccountId] = useState("");
  const [destinationAccountId, setDestinationAccountId] = useState("");
  const [transferAmount, setTransferAmount] = useState("");
  const [transferRate, setTransferRate] = useState("1");
  const [applicationAmounts, setApplicationAmounts] = useState<Record<string, string>>({});
  const [description, setDescription] = useState("");
  const [reference, setReference] = useState("");
  const [accountName, setAccountName] = useState("");
  const [accountType, setAccountType] = useState<"bank" | "cash">("bank");
  const [accountCurrency, setAccountCurrency] = useState("");
  const [ledgerAccountId, setLedgerAccountId] = useState("");
  const [bankName, setBankName] = useState("");

  const balances = transactionType === "receipt" ? receivables : payables;
  const activeAccounts = accounts.filter((account) => account.status === "active");
  const sourceAccount = activeAccounts.find((account) => account.id === treasuryAccountId);
  const eligibleDocuments = useMemo(() => {
    const selected = balances.find((document) => applicationAmounts[document.document_id] !== undefined);
    if (!selected) return balances;
    return balances.filter((document) =>
      document.third_party_id === selected.third_party_id
      && document.currency_code.trim() === selected.currency_code.trim()
      && document.exchange_rate === selected.exchange_rate,
    );
  }, [applicationAmounts, balances]);
  const selectedApplications = balances
    .filter((document) => applicationAmounts[document.document_id] !== undefined)
    .map((document) => ({ document, amount: applicationAmounts[document.document_id] }));
  const appliedTotal = sumDecimals(selectedApplications
    .map((application) => application.amount)
    .filter((amount) => amount.trim().length > 0));
  const openPeriods = periods.filter((period) => period.status === "open");
  const selectedPeriod = openPeriods.find((period) => period.id === periodId);
  const postableAssets = chartAccounts.filter((account) =>
    account.account_class === "asset"
    && account.normal_balance === "debit"
    && account.allows_posting
    && account.status === "active",
  );

  async function load() {
    setLoading(true);
    onError(null);
    try {
      const companyPath = `/api/v1/companies/${company.id}`;
      const [accountRows, currencyRows, fiscalYears, chartRows, receivableRows, payableRows, transactionRows] = await Promise.all([
        request<TreasuryAccount[]>(baseUrl, `${companyPath}/treasury-accounts`, token),
        request<Currency[]>(baseUrl, `${companyPath}/currencies`, token),
        request<FiscalYear[]>(baseUrl, `${companyPath}/fiscal-years`, token),
        request<ChartAccount[]>(baseUrl, `${companyPath}/accounts`, token).catch(() => [] as ChartAccount[]),
        request<OpenBalance[]>(baseUrl, `${companyPath}/treasury-balances?direction=receivable`, token),
        request<OpenBalance[]>(baseUrl, `${companyPath}/treasury-balances?direction=payable`, token),
        request<TreasuryTransaction[]>(baseUrl, `${companyPath}/treasury-transactions`, token),
      ]);
      const periodGroups = await Promise.all(fiscalYears.map((year) =>
        request<Period[]>(baseUrl, `${companyPath}/fiscal-years/${year.id}/periods`, token),
      ));
      const openPeriodRows = periodGroups.flat().filter((period) => period.status === "open");
      setAccounts(accountRows);
      setCurrencies(currencyRows.filter((currency) => currency.enabled));
      setPeriods(openPeriodRows);
      setChartAccounts(chartRows);
      setReceivables(receivableRows);
      setPayables(payableRows);
      setTransactions(transactionRows);
      setTreasuryAccountId((current) => current || accountRows.find((account) => account.status === "active")?.id || "");
      setPeriodId((current) => current || openPeriodRows[0]?.id || "");
      setAccountCurrency((current) => current || currencyRows.find((currency) => currency.enabled)?.currency_code || "");
      setLedgerAccountId((current) => current || chartRows.find((account) => account.account_class === "asset" && account.normal_balance === "debit" && account.allows_posting && account.status === "active")?.id || "");
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo cargar la tesorería.");
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    void load();
  }, [baseUrl, token, company.id]);

  useEffect(() => {
    if (!selectedPeriod) return;
    if (transactionDate < selectedPeriod.start_date || transactionDate > selectedPeriod.end_date) {
      setTransactionDate(selectedPeriod.start_date);
    }
  }, [selectedPeriod, transactionDate]);

  useEffect(() => {
    if (sourceAccount?.currency_code === company.functional_currency_code) {
      setTransferRate("1");
    }
  }, [sourceAccount?.currency_code, company.functional_currency_code]);

  async function createAccount(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setSaving(true);
    onError(null);
    try {
      await request<TreasuryAccount>(baseUrl, `/api/v1/companies/${company.id}/treasury-accounts`, token, {
        method: "POST",
        body: JSON.stringify({
          name: accountName,
          account_type: accountType,
          currency_code: accountCurrency,
          chart_account_id: ledgerAccountId,
          bank_name: accountType === "bank" ? bankName : null,
        }),
      });
      setAccountName("");
      setBankName("");
      await load();
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo crear la cuenta de tesorería.");
    } finally {
      setSaving(false);
    }
  }

  async function postTransaction(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!sourceAccount || !periodId || !description.trim()) return;
    const applications = selectedApplications.filter((application) => application.amount.trim());
    const amount = transactionType === "transfer" ? transferAmount : appliedTotal;
    if (!amount || amount === "0" || (transactionType !== "transfer" && (applications.length === 0 || !appliedTotal))) {
      onError("Selecciona documentos abiertos e indica importes válidos.");
      return;
    }
    setSaving(true);
    onError(null);
    try {
      const firstApplication = applications[0]?.document;
      await request<TreasuryTransaction>(baseUrl, `/api/v1/companies/${company.id}/treasury-transactions`, token, {
        method: "POST",
        body: JSON.stringify({
          idempotency_key: `${transactionType}-${crypto.randomUUID()}`,
          transaction_type: transactionType,
          period_id: periodId,
          transaction_date: transactionDate,
          treasury_account_id: treasuryAccountId,
          destination_account_id: transactionType === "transfer" ? destinationAccountId : null,
          third_party_id: transactionType === "transfer" ? null : firstApplication?.third_party_id,
          reference: reference.trim() || null,
          description: description.trim(),
          amount,
          exchange_rate: transactionType === "transfer" ? transferRate : firstApplication?.exchange_rate,
          applications: transactionType === "transfer"
            ? []
            : applications.map(({ document, amount: applicationAmount }) => ({
              document_id: document.document_id,
              amount: applicationAmount,
            })),
        }),
      });
      setDescription("");
      setReference("");
      setApplicationAmounts({});
      setTransferAmount("");
      await load();
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo contabilizar el movimiento.");
    } finally {
      setSaving(false);
    }
  }

  function updateApplication(document: OpenBalance, checked: boolean) {
    setApplicationAmounts((current) => {
      const updated = { ...current };
      if (checked) updated[document.document_id] = document.balance;
      else delete updated[document.document_id];
      return updated;
    });
  }

  return (
    <div className="treasury-workspace">
      <section className="panel">
        <div className="panel-heading">
          <div><p className="eyebrow">Bancos, caja y auxiliares</p><h3>Cuentas de tesorería</h3></div>
          <button className="secondary" disabled={loading} onClick={() => void load()}>Actualizar</button>
        </div>
        <p className="muted">El saldo de movimientos está expresado en la moneda de la cuenta; el saldo contable se presenta en moneda funcional.</p>
        {accounts.length ? (
          <div className="table-wrap"><table><thead><tr><th>Cuenta</th><th>Tipo</th><th>Moneda</th><th>Saldo de movimientos</th><th>Saldo contable funcional</th><th>Estado</th></tr></thead><tbody>
            {accounts.map((account) => <tr key={account.id}>
              <td>{account.name}{account.bank_name && <small className="table-subline">{account.bank_name}</small>}</td>
              <td>{account.account_type === "bank" ? "Banco" : "Caja"}</td>
              <td>{account.currency_code}</td>
              <td>{account.balance} {account.currency_code}</td>
              <td>{account.ledger_balance}</td>
              <td>{account.status}</td>
            </tr>)}
          </tbody></table></div>
        ) : <p className="empty-state">Aún no hay cuentas de tesorería.</p>}
        <details className="role-create">
          <summary>Registrar cuenta de banco o caja</summary>
          <form className="form-grid" onSubmit={createAccount}>
            <label>Nombre<input value={accountName} onChange={(event) => setAccountName(event.target.value)} maxLength={200} required /></label>
            <label>Tipo<select value={accountType} onChange={(event) => setAccountType(event.target.value as "bank" | "cash")}><option value="bank">Banco</option><option value="cash">Caja</option></select></label>
            {accountType === "bank" && <label>Banco<input value={bankName} onChange={(event) => setBankName(event.target.value)} maxLength={200} required /></label>}
            <label>Moneda<select value={accountCurrency} onChange={(event) => setAccountCurrency(event.target.value)} required><option value="">Seleccionar…</option>{currencies.map((currency) => <option key={currency.currency_code} value={currency.currency_code}>{currency.currency_code} · {currency.name}</option>)}</select></label>
            <label>Cuenta contable<select value={ledgerAccountId} onChange={(event) => setLedgerAccountId(event.target.value)} required><option value="">Seleccionar…</option>{postableAssets.map((account) => <option key={account.id} value={account.id}>{account.code} · {account.name}</option>)}</select></label>
            <button disabled={saving || !postableAssets.length || !currencies.length} type="submit">Crear cuenta</button>
          </form>
        </details>
      </section>

      <section className="panel">
        <div className="panel-heading"><div><p className="eyebrow">Operación contabilizada</p><h3>Registrar movimiento</h3></div></div>
        <p className="muted">Los cobros y pagos se aplican íntegramente a documentos abiertos. Para pagos en moneda extranjera, la tasa debe coincidir con la del documento; no se calculan diferencias cambiarias en esta fase.</p>
        <form className="stack-form" onSubmit={postTransaction}>
          <div className="form-grid">
            <label>Movimiento<select value={transactionType} onChange={(event) => { setTransactionType(event.target.value as TransactionType); setApplicationAmounts({}); }}><option value="receipt">Cobro</option><option value="payment">Pago</option><option value="transfer">Transferencia entre cuentas</option></select></label>
            <label>Cuenta de origen<select value={treasuryAccountId} onChange={(event) => { setTreasuryAccountId(event.target.value); setApplicationAmounts({}); }} required><option value="">Seleccionar…</option>{activeAccounts.map((account) => <option key={account.id} value={account.id}>{account.name} · {account.currency_code}</option>)}</select></label>
            <label>Período contable<select value={periodId} onChange={(event) => setPeriodId(event.target.value)} required><option value="">Seleccionar…</option>{openPeriods.map((period) => <option key={period.id} value={period.id}>{period.name} ({period.start_date}–{period.end_date})</option>)}</select></label>
            <label>Fecha<input type="date" value={transactionDate} min={selectedPeriod?.start_date} max={selectedPeriod?.end_date} onChange={(event) => setTransactionDate(event.target.value)} required /></label>
            {transactionType === "transfer" ? <>
              <label>Cuenta de destino<select value={destinationAccountId} onChange={(event) => setDestinationAccountId(event.target.value)} required><option value="">Seleccionar…</option>{activeAccounts.filter((account) => account.id !== treasuryAccountId && account.currency_code === sourceAccount?.currency_code).map((account) => <option key={account.id} value={account.id}>{account.name} · {account.currency_code}</option>)}</select></label>
              <label>Importe<input inputMode="decimal" value={transferAmount} onChange={(event) => setTransferAmount(event.target.value)} pattern="[0-9]+(\.[0-9]{1,8})?" required /></label>
              <label>Tasa a moneda funcional<input inputMode="decimal" value={transferRate} onChange={(event) => setTransferRate(event.target.value)} pattern="[0-9]+(\.[0-9]{1,8})?" required /></label>
            </> : <p className="muted">Selecciona uno o varios documentos del mismo tercero, moneda y tasa para definir la aplicación del {transactionType === "receipt" ? "cobro" : "pago"}.</p>}
            <label>Referencia<input value={reference} onChange={(event) => setReference(event.target.value)} maxLength={100} /></label>
            <label>Descripción<input value={description} onChange={(event) => setDescription(event.target.value)} maxLength={500} required /></label>
          </div>

          {transactionType !== "transfer" && (
            <div className="table-wrap"><table><thead><tr><th>Aplicar</th><th>Documento</th><th>Tercero</th><th>Vence</th><th>Saldo</th><th>Importe a aplicar</th></tr></thead><tbody>
              {eligibleDocuments.filter((document) => !sourceAccount || document.currency_code.trim() === sourceAccount.currency_code.trim()).map((document) => {
                const checked = applicationAmounts[document.document_id] !== undefined;
                return <tr key={document.document_id}>
                  <td><input aria-label={`Aplicar ${document.document_number}`} type="checkbox" checked={checked} onChange={(event) => updateApplication(document, event.target.checked)} /></td>
                  <td>{document.document_number}<small className="table-subline">{document.document_type} · tasa {document.exchange_rate}</small></td>
                  <td>{document.third_party_name}</td>
                  <td>{document.due_on ?? "—"}</td>
                  <td>{document.balance} {document.currency_code}</td>
                  <td><input aria-label={`Importe de ${document.document_number}`} inputMode="decimal" value={applicationAmounts[document.document_id] ?? ""} disabled={!checked} pattern="[0-9]+(\.[0-9]{1,8})?" onChange={(event) => setApplicationAmounts((current) => ({ ...current, [document.document_id]: event.target.value }))} /></td>
                </tr>;
              })}
              {!eligibleDocuments.length && <tr><td colSpan={6}>No hay documentos abiertos compatibles con la moneda de la cuenta.</td></tr>}
            </tbody></table></div>
          )}
          {transactionType !== "transfer" && <p className="muted">Total de aplicación: {appliedTotal ?? "Importes inválidos"} {selectedApplications[0]?.document.currency_code ?? ""}</p>}
          <button disabled={saving || loading || !sourceAccount || !periodId || !description.trim() || (transactionType === "transfer" ? !destinationAccountId || !transferAmount : !selectedApplications.length || !appliedTotal)} type="submit">{saving ? "Contabilizando…" : `Contabilizar ${typeLabel(transactionType).toLowerCase()}`}</button>
        </form>
      </section>

      <section className="panel">
        <div className="panel-heading"><div><p className="eyebrow">Historial inmutable</p><h3>Movimientos recientes</h3></div></div>
        {transactions.length ? <div className="table-wrap"><table><thead><tr><th>Fecha</th><th>Tipo</th><th>Cuenta</th><th>Importe</th><th>Aplicaciones</th><th>Asiento</th></tr></thead><tbody>
          {transactions.map((transaction) => <tr key={transaction.id}>
            <td>{transaction.transaction_date}</td>
            <td>{typeLabel(transaction.transaction_type)}<small className="table-subline">{transaction.description}</small></td>
            <td>{accounts.find((account) => account.id === transaction.treasury_account_id)?.name ?? transaction.treasury_account_id}</td>
            <td>{transaction.amount} {transaction.currency_code}</td>
            <td>{transaction.applications.length ? transaction.applications.map((application) => `${application.amount} (${application.document_id.slice(0, 8)})`).join(", ") : transaction.destination_account_id ? accounts.find((account) => account.id === transaction.destination_account_id)?.name ?? "Transferencia" : "—"}</td>
            <td>{transaction.journal_entry_id.slice(0, 8)}</td>
          </tr>)}
        </tbody></table></div> : <p className="empty-state">Aún no hay movimientos de tesorería.</p>}
      </section>
    </div>
  );
}