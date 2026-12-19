import { useEffect, useState, type FormEvent } from "react";
import { request } from "./api";
import type { Company } from "./App";

type Props = {
  baseUrl: string;
  token: string;
  company: Company;
  onError: (message: string | null) => void;
};

type Account = {
  id: string;
  code: string;
  name: string;
  account_class: string;
  normal_balance: "debit" | "credit";
  allows_posting: boolean;
  status: string;
};
type Currency = { currency_code: string; name: string; enabled: boolean };
type Period = { id: string; name: string; start_date: string; end_date: string; status: string };
type ThirdParty = {
  id: string;
  identification_type: string;
  identification_number: string;
  display_name: string;
  roles: string[];
};
type TaxRule = {
  id: string;
  code: string;
  version: number;
  name: string;
  rule_type: "tax" | "retention";
  operation_type: "purchase" | "sale" | "both";
  rate: string;
  effective_from: string;
  effective_to: string | null;
  source_reference: string;
  source_version: string;
  status: string;
};
type CommercialDocument = {
  id: string;
  document_type: string;
  sequence_number: number;
  document_number: string;
  third_party_id: string;
  period_id: string;
  accounting_date: string;
  currency_code: string;
  subtotal: string;
  tax_total: string;
  withholding_total: string;
  total: string;
  status: string;
  journal_entry_id: string | null;
};
type BookRow = {
  document_id: string;
  sequence_number: number;
  document_number: string;
  document_type: string;
  third_party_id: string;
  issued_on: string;
  accounting_date: string;
  currency_code: string;
  subtotal: string;
  tax_total: string;
  withholding_total: string;
  total: string;
  journal_entry_id: string | null;
};

type Tab = "documents" | "third-parties" | "tax-rules";

const documentTypes = [
  ["purchase_invoice", "Factura de compra"],
  ["sales_invoice", "Factura de venta"],
  ["purchase_credit_note", "Nota de crédito de compra"],
  ["sales_credit_note", "Nota de crédito de venta"],
  ["purchase_debit_note", "Nota de débito de compra"],
  ["sales_debit_note", "Nota de débito de venta"],
] as const;

function operationOf(type: string) {
  return type.startsWith("purchase_") ? "purchase" : "sale";
}

export default function CommercialWorkspace({ baseUrl, token, company, onError }: Props) {
  const [tab, setTab] = useState<Tab>("documents");
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [currencies, setCurrencies] = useState<Currency[]>([]);
  const [periods, setPeriods] = useState<Period[]>([]);
  const [thirdParties, setThirdParties] = useState<ThirdParty[]>([]);
  const [taxRules, setTaxRules] = useState<TaxRule[]>([]);
  const [documents, setDocuments] = useState<CommercialDocument[]>([]);
  const [bookRows, setBookRows] = useState<BookRow[]>([]);
  const [bookType, setBookType] = useState<"purchase" | "sales">("purchase");
  const [bookFrom, setBookFrom] = useState("2026-01-01");
  const [bookTo, setBookTo] = useState("2026-12-31");
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  const [identificationType, setIdentificationType] = useState("rif");
  const [identificationNumber, setIdentificationNumber] = useState("");
  const [thirdPartyName, setThirdPartyName] = useState("");
  const [thirdPartyEmail, setThirdPartyEmail] = useState("");
  const [isSupplier, setIsSupplier] = useState(true);
  const [isCustomer, setIsCustomer] = useState(false);

  const [ruleCode, setRuleCode] = useState("");
  const [ruleName, setRuleName] = useState("");
  const [ruleType, setRuleType] = useState<"tax" | "retention">("tax");
  const [ruleOperation, setRuleOperation] = useState<"purchase" | "sale" | "both">("purchase");
  const [ruleRate, setRuleRate] = useState("");
  const [ruleEffectiveFrom, setRuleEffectiveFrom] = useState("2026-01-01");
  const [ruleEffectiveTo, setRuleEffectiveTo] = useState("");
  const [ruleSource, setRuleSource] = useState("");
  const [ruleSourceVersion, setRuleSourceVersion] = useState("");
  const [liabilityAccountId, setLiabilityAccountId] = useState("");
  const [recoverableAccountId, setRecoverableAccountId] = useState("");

  const [documentType, setDocumentType] = useState("purchase_invoice");
  const [documentNumber, setDocumentNumber] = useState("");
  const [documentThirdPartyId, setDocumentThirdPartyId] = useState("");
  const [controlAccountId, setControlAccountId] = useState("");
  const [relatedDocumentId, setRelatedDocumentId] = useState("");
  const [periodId, setPeriodId] = useState("");
  const [issuedOn, setIssuedOn] = useState("2026-01-01");
  const [accountingDate, setAccountingDate] = useState("2026-01-01");
  const [dueOn, setDueOn] = useState("");
  const [currencyCode, setCurrencyCode] = useState(company.functional_currency_code ?? "VES");
  const [exchangeRate, setExchangeRate] = useState("1");
  const [documentDescription, setDocumentDescription] = useState("");
  const [lineAccountId, setLineAccountId] = useState("");
  const [lineTaxRuleId, setLineTaxRuleId] = useState("");
  const [quantity, setQuantity] = useState("1");
  const [unitPrice, setUnitPrice] = useState("");
  const [discount, setDiscount] = useState("0");

  useEffect(() => {
    void refresh();
  }, [company.id]);

  async function refresh() {
    setLoading(true);
    onError(null);
    try {
      const [accountRows, currencyRows, fiscalYears, partyRows, ruleRows, documentRows] = await Promise.all([
        request<Account[]>(baseUrl, `/api/v1/companies/${company.id}/accounts`, token),
        request<Currency[]>(baseUrl, `/api/v1/companies/${company.id}/currencies`, token),
        request<Array<{ id: string }>>(baseUrl, `/api/v1/companies/${company.id}/fiscal-years`, token),
        request<ThirdParty[]>(baseUrl, `/api/v1/companies/${company.id}/third-parties`, token),
        request<TaxRule[]>(baseUrl, `/api/v1/companies/${company.id}/tax-rules`, token),
        request<CommercialDocument[]>(baseUrl, `/api/v1/companies/${company.id}/commercial-documents`, token),
      ]);
      const periodRows = (await Promise.all(
        fiscalYears.map((year) =>
          request<Period[]>(baseUrl, `/api/v1/companies/${company.id}/fiscal-years/${year.id}/periods`, token),
        ),
      )).flat();
      setAccounts(accountRows);
      setCurrencies(currencyRows.filter((currency) => currency.enabled));
      setPeriods(periodRows);
      setThirdParties(partyRows);
      setTaxRules(ruleRows);
      setDocuments(documentRows);
      setPeriodId((current) => current && periodRows.some((period) => period.id === current && period.status === "open")
        ? current
        : periodRows.find((period) => period.status === "open")?.id ?? "");
      setCurrencyCode((current) => current || currencyRows.find((currency) => currency.currency_code === company.functional_currency_code)?.currency_code || currencyRows[0]?.currency_code || "");
      setDocumentThirdPartyId((current) => current || partyRows[0]?.id || "");
      setLineAccountId((current) => current || accountRows.find((account) => account.allows_posting && account.status === "active")?.id || "");
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo cargar compras y ventas.");
    } finally {
      setLoading(false);
    }
  }

  async function saveThirdParty(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const roles = [isSupplier && "supplier", isCustomer && "customer"].filter(Boolean);
    if (roles.length === 0) {
      onError("Selecciona al menos un tipo de tercero.");
      return;
    }
    setSaving(true);
    onError(null);
    try {
      await request(baseUrl, `/api/v1/companies/${company.id}/third-parties`, token, {
        method: "POST",
        body: JSON.stringify({
          identification_type: identificationType,
          identification_number: identificationNumber,
          display_name: thirdPartyName,
          email: thirdPartyEmail || null,
          phone: null,
          address: null,
          payment_terms_days: 0,
          roles,
        }),
      });
      setIdentificationNumber("");
      setThirdPartyName("");
      setThirdPartyEmail("");
      setNotice("Tercero guardado.");
      await refresh();
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo guardar el tercero.");
    } finally {
      setSaving(false);
    }
  }

  async function saveTaxRule(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setSaving(true);
    onError(null);
    try {
      await request(baseUrl, `/api/v1/companies/${company.id}/tax-rules`, token, {
        method: "POST",
        body: JSON.stringify({
          code: ruleCode,
          name: ruleName,
          rule_type: ruleType,
          operation_type: ruleOperation,
          rate: ruleRate,
          effective_from: ruleEffectiveFrom,
          effective_to: ruleEffectiveTo || null,
          source_reference: ruleSource,
          source_version: ruleSourceVersion,
          published_on: null,
          liability_account_id: liabilityAccountId || null,
          recoverable_account_id: recoverableAccountId || null,
        }),
      });
      setRuleCode("");
      setRuleName("");
      setRuleRate("");
      setRuleSource("");
      setRuleSourceVersion("");
      setNotice("Regla creada en espera de aprobación; todavía no puede calcular documentos.");
      await refresh();
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo guardar la regla tributaria.");
    } finally {
      setSaving(false);
    }
  }

  async function approveTaxRule(rule: TaxRule) {
    const approvalNote = window.prompt("Motivo de aprobación profesional:");
    if (!approvalNote?.trim()) return;
    setSaving(true);
    onError(null);
    try {
      await request(baseUrl, `/api/v1/companies/${company.id}/tax-rules/${rule.id}/approve`, token, {
        method: "POST",
        body: JSON.stringify({ approval_note: approvalNote.trim() }),
      });
      setNotice(`Regla ${rule.code} v${rule.version} aprobada.`);
      await refresh();
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo aprobar la regla.");
    } finally {
      setSaving(false);
    }
  }

  async function saveDocument(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setSaving(true);
    onError(null);
    try {
      await request(baseUrl, `/api/v1/companies/${company.id}/commercial-documents`, token, {
        method: "POST",
        body: JSON.stringify({
          idempotency_key: crypto.randomUUID(),
          document_type: documentType,
          document_number: documentNumber,
          third_party_id: documentThirdPartyId,
          control_account_id: controlAccountId,
          related_document_id: relatedDocumentId || null,
          period_id: periodId,
          issued_on: issuedOn,
          received_on: operationOf(documentType) === "purchase" ? accountingDate : null,
          due_on: dueOn || null,
          accounting_date: accountingDate,
          currency_code: currencyCode,
          exchange_rate: exchangeRate,
          description: documentDescription,
          lines: [{
            description: documentDescription,
            quantity,
            unit_price: unitPrice,
            discount,
            account_id: lineAccountId,
            tax_rule_id: lineTaxRuleId || null,
          }],
        }),
      });
      setDocumentNumber("");
      setDocumentDescription("");
      setUnitPrice("");
      setNotice("Documento guardado como borrador.");
      await refresh();
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo guardar el documento.");
    } finally {
      setSaving(false);
    }
  }

  async function advanceDocument(document: CommercialDocument) {
    const action = document.status === "draft" ? "submit" : document.status === "pending_approval" ? "approve" : "post";
    setSaving(true);
    onError(null);
    try {
      await request(baseUrl, `/api/v1/companies/${company.id}/commercial-documents/${document.id}/${action}`, token, {
        method: "POST",
        ...(action === "post" ? { body: JSON.stringify({ idempotency_key: crypto.randomUUID() }) } : {}),
      });
      setNotice(`Documento ${document.document_number}: ${action === "post" ? "contabilizado" : action === "approve" ? "aprobado" : "enviado a revisión"}.`);
      await refresh();
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo avanzar el documento.");
    } finally {
      setSaving(false);
    }
  }

  async function loadBook() {
    setLoading(true);
    onError(null);
    try {
      const rows = await request<BookRow[]>(
        baseUrl,
        `/api/v1/companies/${company.id}/${bookType}-book?from=${bookFrom}&to=${bookTo}`,
        token,
      );
      setBookRows(rows);
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo generar el libro.");
    } finally {
      setLoading(false);
    }
  }

  const activeAccounts = accounts.filter((account) => account.status === "active" && account.allows_posting);
  const operation = operationOf(documentType);
  const expectedControlClass = operation === "purchase" ? "liability" : "asset";
  const expectedControlBalance = operation === "purchase" ? "credit" : "debit";
  const controlAccounts = activeAccounts.filter((account) =>
    account.account_class.toLowerCase() === expectedControlClass && account.normal_balance === expectedControlBalance,
  );
  const compatibleRules = taxRules.filter((rule) =>
    rule.status === "approved" && (rule.operation_type === "both" || rule.operation_type === operation),
  );
  const requiredPartyRole = operation === "purchase" ? "supplier" : "customer";
  const relatedDocuments = documents.filter((document) =>
    document.third_party_id === documentThirdPartyId &&
    document.status === "posted" &&
    document.document_type === (operation === "purchase" ? "purchase_invoice" : "sales_invoice"),
  );

  return (
    <div className="commercial-workspace">
      <nav className="commercial-tabs" aria-label="Compras, ventas y tributación">
        <button className={tab === "documents" ? "active" : ""} onClick={() => setTab("documents")}>Documentos y libros</button>
        <button className={tab === "third-parties" ? "active" : ""} onClick={() => setTab("third-parties")}>Terceros</button>
        <button className={tab === "tax-rules" ? "active" : ""} onClick={() => setTab("tax-rules")}>Reglas tributarias</button>
        <button className="secondary" disabled={loading} onClick={() => void refresh()}>Actualizar</button>
      </nav>
      {notice && <p className="success-notice" role="status">{notice}</p>}

      {tab === "third-parties" && <>
        <section className="panel">
          <div className="panel-heading"><div><p className="eyebrow">Catálogo por empresa</p><h2>Nuevo tercero</h2></div></div>
          <form className="form-grid" onSubmit={saveThirdParty}>
            <label>Tipo de identificación<input value={identificationType} onChange={(event) => setIdentificationType(event.target.value)} required /></label>
            <label>Identificación<input value={identificationNumber} onChange={(event) => setIdentificationNumber(event.target.value)} required /></label>
            <label>Nombre o razón social<input value={thirdPartyName} onChange={(event) => setThirdPartyName(event.target.value)} required /></label>
            <label>Correo electrónico<input type="email" value={thirdPartyEmail} onChange={(event) => setThirdPartyEmail(event.target.value)} /></label>
            <label className="checkbox-label"><input type="checkbox" checked={isSupplier} onChange={(event) => setIsSupplier(event.target.checked)} /> Proveedor</label>
            <label className="checkbox-label"><input type="checkbox" checked={isCustomer} onChange={(event) => setIsCustomer(event.target.checked)} /> Cliente</label>
            <button disabled={saving} type="submit">Guardar tercero</button>
          </form>
        </section>
        <section className="panel">
          <h2>Terceros registrados</h2>
          <div className="table-wrap"><table><thead><tr><th>Identificación</th><th>Nombre</th><th>Roles</th></tr></thead><tbody>
            {thirdParties.map((party) => <tr key={party.id}><td>{party.identification_type} · {party.identification_number}</td><td>{party.display_name}</td><td>{party.roles.join(", ")}</td></tr>)}
          </tbody></table></div>
          {thirdParties.length === 0 && <p className="empty-state">Aún no hay terceros.</p>}
        </section>
      </>}

      {tab === "tax-rules" && <>
        <section className="panel">
          <div className="panel-heading"><div><p className="eyebrow">Versionadas y auditables</p><h2>Nueva regla</h2></div></div>
          <p className="muted">La tasa se expresa como fracción decimal (por ejemplo, 0.16 representa 16%). Cada regla requiere fuente, versión y aprobación profesional antes de usarse.</p>
          <form className="form-grid" onSubmit={saveTaxRule}>
            <label>Código<input value={ruleCode} onChange={(event) => setRuleCode(event.target.value)} required /></label>
            <label>Nombre<input value={ruleName} onChange={(event) => setRuleName(event.target.value)} required /></label>
            <label>Tipo<select value={ruleType} onChange={(event) => setRuleType(event.target.value as "tax" | "retention")}><option value="tax">Impuesto</option><option value="retention">Retención</option></select></label>
            <label>Operación<select value={ruleOperation} onChange={(event) => setRuleOperation(event.target.value as "purchase" | "sale" | "both")}><option value="purchase">Compra</option><option value="sale">Venta</option><option value="both">Ambas</option></select></label>
            <label>Tasa decimal<input inputMode="decimal" value={ruleRate} onChange={(event) => setRuleRate(event.target.value)} placeholder="0.16" required /></label>
            <label>Vigente desde<input type="date" value={ruleEffectiveFrom} onChange={(event) => setRuleEffectiveFrom(event.target.value)} required /></label>
            <label>Vigente hasta<input type="date" value={ruleEffectiveTo} onChange={(event) => setRuleEffectiveTo(event.target.value)} /></label>
            <label>Versión de fuente<input value={ruleSourceVersion} onChange={(event) => setRuleSourceVersion(event.target.value)} required /></label>
            <label className="wide">Fuente / referencia<input value={ruleSource} onChange={(event) => setRuleSource(event.target.value)} required /></label>
            <label>Cuenta de impuesto por pagar<select value={liabilityAccountId} onChange={(event) => setLiabilityAccountId(event.target.value)}><option value="">Seleccionar cuenta…</option>{activeAccounts.map((account) => <option key={account.id} value={account.id}>{account.code} · {account.name}</option>)}</select></label>
            <label>Cuenta recuperable / retención<select value={recoverableAccountId} onChange={(event) => setRecoverableAccountId(event.target.value)}><option value="">Seleccionar cuenta…</option>{activeAccounts.map((account) => <option key={account.id} value={account.id}>{account.code} · {account.name}</option>)}</select></label>
            <button disabled={saving} type="submit">Guardar en borrador</button>
          </form>
        </section>
        <section className="panel">
          <h2>Reglas de la empresa</h2>
          <div className="table-wrap"><table><thead><tr><th>Código / versión</th><th>Tipo</th><th>Tasa</th><th>Vigencia</th><th>Estado</th><th>Fuente</th><th>Acción</th></tr></thead><tbody>
            {taxRules.map((rule) => <tr key={rule.id}>
              <td>{rule.code} · v{rule.version}</td><td>{rule.rule_type === "tax" ? "Impuesto" : "Retención"}</td><td>{rule.rate}</td>
              <td>{rule.effective_from} – {rule.effective_to ?? "abierta"}</td><td>{rule.status}</td><td>{rule.source_reference} · {rule.source_version}</td>
              <td>{rule.status === "pending_approval" && <button className="table-button" disabled={saving} onClick={() => void approveTaxRule(rule)}>Aprobar</button>}</td>
            </tr>)}
          </tbody></table></div>
        </section>
      </>}

      {tab === "documents" && <>
        <section className="panel">
          <div className="panel-heading"><div><p className="eyebrow">Compra o venta</p><h2>Registrar documento</h2></div></div>
          <form className="form-grid" onSubmit={saveDocument}>
            <label>Tipo<select value={documentType} onChange={(event) => { setDocumentType(event.target.value); setRelatedDocumentId(""); setControlAccountId(""); setLineTaxRuleId(""); }}>
              {documentTypes.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
            </select></label>
            <label>Número externo<input value={documentNumber} onChange={(event) => setDocumentNumber(event.target.value)} required /></label>
            <label>Tercero<select value={documentThirdPartyId} onChange={(event) => { setDocumentThirdPartyId(event.target.value); setRelatedDocumentId(""); }} required><option value="">Seleccionar…</option>{thirdParties.filter((party) => party.roles.includes(requiredPartyRole)).map((party) => <option key={party.id} value={party.id}>{party.display_name} · {party.identification_number}</option>)}</select></label>
            <label>Cuenta de control<select value={controlAccountId} onChange={(event) => setControlAccountId(event.target.value)} required><option value="">Seleccionar cuenta {operation === "purchase" ? "por pagar" : "por cobrar"}…</option>{controlAccounts.map((account) => <option key={account.id} value={account.id}>{account.code} · {account.name}</option>)}</select></label>
            {(documentType.includes("credit_note") || documentType.includes("debit_note")) && <label>Documento original<select value={relatedDocumentId} onChange={(event) => setRelatedDocumentId(event.target.value)} required><option value="">Seleccionar…</option>{relatedDocuments.map((document) => <option key={document.id} value={document.id}>{document.document_number}</option>)}</select></label>}
            <label>Período abierto<select value={periodId} onChange={(event) => setPeriodId(event.target.value)} required><option value="">Seleccionar…</option>{periods.filter((period) => period.status === "open").map((period) => <option key={period.id} value={period.id}>{period.name} · {period.start_date}–{period.end_date}</option>)}</select></label>
            <label>Fecha de emisión<input type="date" value={issuedOn} onChange={(event) => setIssuedOn(event.target.value)} required /></label>
            <label>Fecha contable<input type="date" value={accountingDate} onChange={(event) => setAccountingDate(event.target.value)} required /></label>
            <label>Vencimiento<input type="date" value={dueOn} onChange={(event) => setDueOn(event.target.value)} /></label>
            <label>Moneda<select value={currencyCode} onChange={(event) => setCurrencyCode(event.target.value)} required><option value="">Seleccionar…</option>{currencies.map((currency) => <option key={currency.currency_code} value={currency.currency_code}>{currency.currency_code} · {currency.name}</option>)}</select></label>
            <label>Tasa de cambio<input inputMode="decimal" value={exchangeRate} onChange={(event) => setExchangeRate(event.target.value)} required /></label>
            <label>Descripción<input value={documentDescription} onChange={(event) => setDocumentDescription(event.target.value)} required /></label>
            <label>Cuenta de línea<select value={lineAccountId} onChange={(event) => setLineAccountId(event.target.value)} required><option value="">Seleccionar…</option>{activeAccounts.map((account) => <option key={account.id} value={account.id}>{account.code} · {account.name}</option>)}</select></label>
            <label>Regla aprobada<select value={lineTaxRuleId} onChange={(event) => setLineTaxRuleId(event.target.value)}><option value="">Sin regla</option>{compatibleRules.map((rule) => <option key={rule.id} value={rule.id}>{rule.code} v{rule.version} · {rule.rate}</option>)}</select></label>
            <label>Cantidad<input inputMode="decimal" value={quantity} onChange={(event) => setQuantity(event.target.value)} required /></label>
            <label>Precio unitario<input inputMode="decimal" value={unitPrice} onChange={(event) => setUnitPrice(event.target.value)} required /></label>
            <label>Descuento<input inputMode="decimal" value={discount} onChange={(event) => setDiscount(event.target.value)} required /></label>
            <button disabled={saving || !periodId || !controlAccountId || !lineAccountId} type="submit">Guardar borrador</button>
          </form>
        </section>
        <section className="panel">
          <div className="panel-heading"><div><p className="eyebrow">Trazabilidad</p><h2>Documentos registrados</h2></div></div>
          <div className="table-wrap"><table><thead><tr><th>Número</th><th>Tipo</th><th>Tercero</th><th>Fecha</th><th>Total</th><th>Estado</th><th>Acción</th></tr></thead><tbody>
            {documents.map((document) => <tr key={document.id}>
              <td>{document.document_number}<small className="table-subline">Secuencia {document.sequence_number}</small></td>
              <td>{documentTypes.find(([value]) => value === document.document_type)?.[1] ?? document.document_type}</td>
              <td>{thirdParties.find((party) => party.id === document.third_party_id)?.display_name ?? "—"}</td>
              <td>{document.accounting_date}</td><td>{document.currency_code} {document.total}</td><td>{document.status}</td>
              <td>{["draft", "pending_approval", "approved"].includes(document.status) && <button className="table-button" disabled={saving} onClick={() => void advanceDocument(document)}>{document.status === "draft" ? "Enviar" : document.status === "pending_approval" ? "Aprobar" : "Contabilizar"}</button>}</td>
            </tr>)}
          </tbody></table></div>
          {documents.length === 0 && <p className="empty-state">Aún no hay documentos.</p>}
        </section>
        <section className="panel">
          <div className="panel-heading"><div><p className="eyebrow">Reportes de fase 3</p><h2>Libros de compras y ventas</h2></div></div>
          <div className="inline-form report-filters">
            <label>Libro<select value={bookType} onChange={(event) => setBookType(event.target.value as "purchase" | "sales")}><option value="purchase">Compras</option><option value="sales">Ventas</option></select></label>
            <label>Desde<input type="date" value={bookFrom} onChange={(event) => setBookFrom(event.target.value)} /></label>
            <label>Hasta<input type="date" value={bookTo} onChange={(event) => setBookTo(event.target.value)} /></label>
            <button disabled={loading} onClick={() => void loadBook()}>Generar libro</button>
          </div>
          <div className="table-wrap"><table><thead><tr><th>Fecha</th><th>Número</th><th>Tercero</th><th>Base</th><th>Impuesto</th><th>Total</th></tr></thead><tbody>
            {bookRows.map((row) => <tr key={row.document_id}><td>{row.accounting_date}</td><td>{row.document_number}</td><td>{thirdParties.find((party) => party.id === row.third_party_id)?.display_name ?? "—"}</td><td>{row.subtotal}</td><td>{row.tax_total}</td><td>{row.currency_code} {row.total}</td></tr>)}
          </tbody></table></div>
          {bookRows.length === 0 && <p className="empty-state">Genera un libro para el rango seleccionado.</p>}
        </section>
      </>}
    </div>
  );
}