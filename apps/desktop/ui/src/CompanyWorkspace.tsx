import { lazy, Suspense, useEffect, useState, type FormEvent } from "react";
import { request } from "./api";
import type { Company } from "./App";

const AdjustmentsWorkspace = lazy(() => import("./AdjustmentsWorkspace"));
const CommercialWorkspace = lazy(() => import("./CommercialWorkspace"));
const JournalWorkspace = lazy(() => import("./JournalWorkspace"));
const PhaseSixWorkspace = lazy(() => import("./PhaseSixWorkspace"));
const ReportsWorkspace = lazy(() => import("./ReportsWorkspace"));
const TreasuryWorkspace = lazy(() => import("./TreasuryWorkspace"));

type Section = "overview" | "currencies" | "periods" | "accounts" | "journal" | "commercial" | "treasury" | "reports" | "phase-six" | "adjustments" | "access" | "audit";
type Currency = { currency_code: string; name: string; enabled: boolean; is_functional: boolean };
type FiscalYear = { id: string; name: string; start_date: string; end_date: string; status: string };
type Period = {
  id: string;
  fiscal_year_id: string;
  name: string;
  start_date: string;
  end_date: string;
  status: string;
  closed_by: string | null;
  closed_at: string | null;
};
type Account = {
  id: string;
  parent_account_id: string | null;
  code: string;
  name: string;
  account_class: string;
  normal_balance: "debit" | "credit";
  allows_posting: boolean;
  status: string;
};
type User = { id: string; email: string; display_name: string; status: string; must_change_password: boolean };
type Role = { id: string; code: string; name: string; is_system: boolean; permissions: string[] };
type Member = { user_id: string; email: string; display_name: string; role_ids: string[] };
type AuditEvent = {
  id: string;
  actor_user_id: string | null;
  action: string;
  entity_type: string;
  entity_id: string | null;
  occurred_at: string;
};

type Props = {
  baseUrl: string;
  token: string;
  company: Company;
  onBack: () => void;
  onError: (message: string | null) => void;
};

const sections: { id: Section; label: string }[] = [
  { id: "overview", label: "Resumen y configuración" },
  { id: "currencies", label: "Monedas" },
  { id: "periods", label: "Ejercicios y períodos" },
  { id: "accounts", label: "Plan de cuentas" },
  { id: "journal", label: "Asientos y libros" },
  { id: "commercial", label: "Compras y ventas" },
  { id: "treasury", label: "Tesorería y saldos" },
  { id: "reports", label: "Reportes y cierres" },
  { id: "phase-six", label: "Activos, laboral y costos" },
  { id: "adjustments", label: "Ajustes y reexpresión" },
  { id: "access", label: "Usuarios y accesos" },
  { id: "audit", label: "Auditoría" },
];

const workspaceLoadingFallback = <section className="panel" role="status">Cargando módulo…</section>;

export default function CompanyWorkspace({ baseUrl, token, company, onBack, onError }: Props) {
  const [section, setSection] = useState<Section>("overview");
  const [companyData, setCompanyData] = useState(company);
  const [currencies, setCurrencies] = useState<Currency[]>([]);
  const [years, setYears] = useState<FiscalYear[]>([]);
  const [periods, setPeriods] = useState<Period[]>([]);
  const [selectedYearId, setSelectedYearId] = useState("");
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [users, setUsers] = useState<User[]>([]);
  const [roles, setRoles] = useState<Role[]>([]);
  const [members, setMembers] = useState<Member[]>([]);
  const [auditEvents, setAuditEvents] = useState<AuditEvent[]>([]);
  const [currencyCode, setCurrencyCode] = useState("");
  const [currencyName, setCurrencyName] = useState("");
  const [functionalCurrency, setFunctionalCurrency] = useState("");
  const [yearName, setYearName] = useState("");
  const [yearStart, setYearStart] = useState("");
  const [yearEnd, setYearEnd] = useState("");
  const [periodName, setPeriodName] = useState("");
  const [periodStart, setPeriodStart] = useState("");
  const [periodEnd, setPeriodEnd] = useState("");
  const [accountCode, setAccountCode] = useState("");
  const [accountName, setAccountName] = useState("");
  const [accountClass, setAccountClass] = useState("");
  const [normalBalance, setNormalBalance] = useState<"debit" | "credit">("debit");
  const [accountParentId, setAccountParentId] = useState("");
  const [allowsPosting, setAllowsPosting] = useState(true);
  const [userEmail, setUserEmail] = useState("");
  const [userName, setUserName] = useState("");
  const [initialPassword, setInitialPassword] = useState("");
  const [memberRoleId, setMemberRoleId] = useState("");
  const [memberUserId, setMemberUserId] = useState("");
  const [roleCode, setRoleCode] = useState("");
  const [roleName, setRoleName] = useState("");
  const [rolePermissions, setRolePermissions] = useState("");
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    setCompanyData(company);
  }, [company]);

  useEffect(() => {
    if (section === "overview" || section === "commercial" || section === "treasury" || section === "reports" || section === "phase-six") return;
    void loadSection();
  }, [section, selectedYearId, company.id]);

  async function loadSection() {
    setLoading(true);
    onError(null);
    try {
      if (section === "currencies") {
        const result = await request<Currency[]>(baseUrl, `/api/v1/companies/${company.id}/currencies`, token);
        setCurrencies(result);
        setFunctionalCurrency(result.find((item) => item.is_functional)?.currency_code ?? "");
      } else if (section === "periods" || section === "adjustments") {
        const result = await request<FiscalYear[]>(baseUrl, `/api/v1/companies/${company.id}/fiscal-years`, token);
        setYears(result);
        const yearId = selectedYearId && result.some((year) => year.id === selectedYearId)
          ? selectedYearId
          : result[0]?.id ?? "";
        if (yearId !== selectedYearId) setSelectedYearId(yearId);
        setPeriods(yearId
          ? await request<Period[]>(baseUrl, `/api/v1/companies/${company.id}/fiscal-years/${yearId}/periods`, token)
          : []);
      } else if (section === "accounts") {
        setAccounts(await request<Account[]>(baseUrl, `/api/v1/companies/${company.id}/accounts`, token));
      } else if (section === "access") {
        const [userList, roleList, memberList] = await Promise.all([
          request<User[]>(baseUrl, "/api/v1/users", token),
          request<Role[]>(baseUrl, "/api/v1/roles", token),
          request<Member[]>(baseUrl, `/api/v1/companies/${company.id}/members`, token),
        ]);
        setUsers(userList);
        setRoles(roleList);
        setMembers(memberList);
        setMemberRoleId((current) => current || roleList.find((role) => role.code === "accountant")?.id || "");
      } else if (section === "audit") {
        setAuditEvents(await request<AuditEvent[]>(baseUrl, `/api/v1/companies/${company.id}/audit-events?limit=50`, token));
      }
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo cargar la información de la empresa.");
    } finally {
      setLoading(false);
    }
  }

  async function saveCompany(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setSaving(true);
    onError(null);
    try {
      const updated = await request<Company>(baseUrl, `/api/v1/companies/${company.id}`, token, {
        method: "PATCH",
        body: JSON.stringify({
          trade_name: companyData.trade_name ?? "",
          tax_identifier: companyData.tax_identifier ?? "",
          accounting_framework: companyData.accounting_framework ?? "",
          entity_classification: companyData.entity_classification ?? "",
          tax_profile: companyData.tax_profile ?? "",
        }),
      });
      setCompanyData(updated);
      setNotice("Configuración guardada.");
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo guardar la configuración.");
    } finally {
      setSaving(false);
    }
  }

  async function addCurrency(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const code = currencyCode.trim().toUpperCase();
    if (!code || !currencyName.trim()) return;
    if (currencies.some((currency) => currency.currency_code === code)) {
      onError("Ese código de moneda ya está en la lista.");
      return;
    }
    setCurrencies((current) => [...current, { currency_code: code, name: currencyName.trim(), enabled: true, is_functional: false }]);
    if (!functionalCurrency) setFunctionalCurrency(code);
    setCurrencyCode("");
    setCurrencyName("");
    onError(null);
  }

  async function saveCurrencies() {
    if (!currencies.some((currency) => currency.currency_code === functionalCurrency && currency.enabled)) {
      onError("Selecciona una moneda funcional habilitada.");
      return;
    }
    setSaving(true);
    onError(null);
    try {
      const result = await request<Currency[]>(baseUrl, `/api/v1/companies/${company.id}/currencies`, token, {
        method: "PUT",
        body: JSON.stringify({
          functional_currency_code: functionalCurrency,
          currencies: currencies.map(({ currency_code, name, enabled }) => ({ currency_code, name, enabled })),
        }),
      });
      setCurrencies(result);
      setCompanyData((current) => ({ ...current, functional_currency_code: functionalCurrency }));
      setNotice("Monedas guardadas.");
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudieron guardar las monedas.");
    } finally {
      setSaving(false);
    }
  }

  async function createFiscalYear(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setSaving(true);
    onError(null);
    try {
      const year = await request<FiscalYear>(baseUrl, `/api/v1/companies/${company.id}/fiscal-years`, token, {
        method: "POST",
        body: JSON.stringify({ name: yearName, start_date: yearStart, end_date: yearEnd }),
      });
      setYearName("");
      setYears((current) => [...current, year].sort((a, b) => a.start_date.localeCompare(b.start_date)));
      setSelectedYearId(year.id);
      setNotice("Ejercicio creado.");
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo crear el ejercicio.");
    } finally {
      setSaving(false);
    }
  }

  async function createPeriod(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!selectedYearId) return;
    setSaving(true);
    onError(null);
    try {
      const period = await request<Period>(baseUrl, `/api/v1/companies/${company.id}/fiscal-years/${selectedYearId}/periods`, token, {
        method: "POST",
        body: JSON.stringify({ name: periodName, start_date: periodStart, end_date: periodEnd }),
      });
      setPeriods((current) => [...current, period].sort((a, b) => a.start_date.localeCompare(b.start_date)));
      setPeriodName("");
      setNotice("Período creado.");
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo crear el período.");
    } finally {
      setSaving(false);
    }
  }

  async function updatePeriodState(period: Period, action: "close" | "reopen") {
    const reason = window.prompt(action === "close" ? "Motivo del cierre" : "Motivo de la reapertura");
    if (!reason?.trim()) return;
    setSaving(true);
    onError(null);
    try {
      const updated = await request<Period>(baseUrl, `/api/v1/companies/${company.id}/periods/${period.id}/${action}`, token, {
        method: "POST",
        body: JSON.stringify({ reason }),
      });
      setPeriods((current) => current.map((item) => item.id === updated.id ? updated : item));
      setNotice(action === "close" ? "Período cerrado." : "Período reabierto.");
    } catch (error) {
      onError(error instanceof Error ? error.message : "No se pudo cambiar el estado del período.");
    } finally {
      setSaving(false);
    }
  }

  async function createAccount(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setSaving(true);
    onError(null);
    try {
      const account = await request<Account>(baseUrl, `/api/v1/companies/${company.id}/accounts`, token, {
        method: "POST",
        body: JSON.stringify({
          code: accountCode,
          name: accountName,
          account_class: accountClass,
          normal_balance: normalBalance,
          allows_posting: allowsPosting,
          parent_account_id: accountParentId || null,
        }),
      });
      setAccounts((current) => [...current, account].sort((a, b) => a.code.localeCompare(b.code)));
      setAccountCode("");
      setAccountName("");
      setNotice("Cuenta creada.");
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo crear la cuenta.");
    } finally {
      setSaving(false);
    }
  }

  async function createUser(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!memberRoleId) {
      onError("Selecciona el rol inicial del usuario.");
      return;
    }
    setSaving(true);
    onError(null);
    try {
      const user = await request<User>(baseUrl, "/api/v1/users", token, {
        method: "POST",
        body: JSON.stringify({ email: userEmail, display_name: userName, initial_password: initialPassword }),
      });
      await request<void>(baseUrl, `/api/v1/companies/${company.id}/members`, token, {
        method: "POST",
        body: JSON.stringify({ user_id: user.id, role_ids: [memberRoleId] }),
      });
      setUserEmail("");
      setUserName("");
      setInitialPassword("");
      await loadSection();
      setNotice("Usuario creado y autorizado para esta empresa.");
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo crear el usuario.");
    } finally {
      setSaving(false);
    }
  }

  async function assignRole(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!memberUserId || !memberRoleId) return;
    setSaving(true);
    onError(null);
    try {
      await request<void>(baseUrl, `/api/v1/companies/${company.id}/members/${memberUserId}/roles`, token, {
        method: "PUT",
        body: JSON.stringify({ role_ids: [memberRoleId] }),
      });
      await loadSection();
      setNotice("Acceso de empresa actualizado.");
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo actualizar el acceso.");
    } finally {
      setSaving(false);
    }
  }

  async function createRole(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const permissions = rolePermissions.split(",").map((item) => item.trim()).filter(Boolean);
    setSaving(true);
    onError(null);
    try {
      await request<Role>(baseUrl, "/api/v1/roles", token, {
        method: "POST",
        body: JSON.stringify({ code: roleCode, name: roleName, permissions }),
      });
      setRoleCode("");
      setRoleName("");
      setRolePermissions("");
      await loadSection();
      setNotice("Rol creado.");
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo crear el rol.");
    } finally {
      setSaving(false);
    }
  }

  const selectedLabel = sections.find((item) => item.id === section)?.label ?? "Empresa";

  return (
    <div className="workspace">
      <nav className="workspace-nav" aria-label="Secciones de empresa">
        {sections.map((item) => (
          <button key={item.id} className={section === item.id ? "workspace-nav-item selected" : "workspace-nav-item"} onClick={() => { setSection(item.id); setNotice(null); }}>
            {item.label}
          </button>
        ))}
        <button className="workspace-nav-item back" onClick={onBack}>← Volver a empresas</button>
      </nav>
      <section className="workspace-content">
        <div className="panel-heading workspace-heading">
          <div><p className="eyebrow">{company.legal_name}</p><h2>{selectedLabel}</h2></div>
          {loading && <span className="muted">Cargando…</span>}
        </div>
        {notice && <p className="success-notice" role="status">{notice}</p>}
        {section === "overview" && (
          <section className="panel">
            <div className="card-heading"><div><p className="eyebrow">Datos de empresa</p><h2>{companyData.legal_name}</h2></div><span className="status-chip">{companyData.status}</span></div>
            <dl className="details-grid">
              <div><dt>RIF</dt><dd>{companyData.tax_identifier || "Sin configurar"}</dd></div>
              <div><dt>Jurisdicción</dt><dd>{companyData.country_code}</dd></div>
              <div><dt>Moneda funcional</dt><dd>{companyData.functional_currency_code || "Sin configurar"}</dd></div>
              <div><dt>Marco contable</dt><dd>{companyData.accounting_framework || "Pendiente de validar"}</dd></div>
            </dl>
            <form className="stack-form" onSubmit={saveCompany}>
              <div className="form-grid">
                <label>Nombre comercial<input value={companyData.trade_name ?? ""} onChange={(event) => setCompanyData({ ...companyData, trade_name: event.target.value || null })} /></label>
                <label>RIF<input value={companyData.tax_identifier ?? ""} onChange={(event) => setCompanyData({ ...companyData, tax_identifier: event.target.value || null })} /></label>
                <label>Marco contable<input value={companyData.accounting_framework ?? ""} onChange={(event) => setCompanyData({ ...companyData, accounting_framework: event.target.value || null })} /></label>
                <label>Clasificación de entidad<input value={companyData.entity_classification ?? ""} onChange={(event) => setCompanyData({ ...companyData, entity_classification: event.target.value || null })} /></label>
                <label>Perfil tributario<input value={companyData.tax_profile ?? ""} onChange={(event) => setCompanyData({ ...companyData, tax_profile: event.target.value || null })} /></label>
              </div>
              <p className="muted">Los perfiles son datos de configuración; no activan cálculos normativos.</p>
              <button disabled={saving} type="submit">Guardar configuración</button>
            </form>
          </section>
        )}
        {section === "currencies" && (
          <section className="panel">
            <p className="muted">Define los códigos y la moneda funcional. No se configuran tasas de cambio en esta fase.</p>
            <form className="inline-form" onSubmit={addCurrency}>
              <label>Código<input value={currencyCode} onChange={(event) => setCurrencyCode(event.target.value)} maxLength={3} placeholder="XXX" required /></label>
              <label className="grow">Nombre<input value={currencyName} onChange={(event) => setCurrencyName(event.target.value)} required /></label>
              <button type="submit">Añadir</button>
            </form>
            {currencies.length > 0 && <div className="table-wrap"><table><thead><tr><th>Código</th><th>Nombre</th><th>Habilitada</th><th>Funcional</th></tr></thead><tbody>
              {currencies.map((currency) => <tr key={currency.currency_code}>
                <td>{currency.currency_code}</td><td>{currency.name}</td>
                <td><input aria-label={`Habilitar ${currency.currency_code}`} type="checkbox" checked={currency.enabled} onChange={(event) => setCurrencies((current) => current.map((item) => item.currency_code === currency.currency_code ? { ...item, enabled: event.target.checked } : item))} /></td>
                <td><input aria-label={`Moneda funcional ${currency.currency_code}`} type="radio" name="functional-currency" checked={functionalCurrency === currency.currency_code} disabled={!currency.enabled} onChange={() => setFunctionalCurrency(currency.currency_code)} /></td>
              </tr>)}
            </tbody></table></div>}
            <button disabled={saving || currencies.length === 0} onClick={() => void saveCurrencies()}>Guardar monedas</button>
          </section>
        )}
        {section === "periods" && (
          <section className="panel">
            <h3>Ejercicios</h3>
            <form className="inline-form" onSubmit={createFiscalYear}>
              <label className="grow">Nombre<input value={yearName} onChange={(event) => setYearName(event.target.value)} required /></label>
              <label>Desde<input type="date" value={yearStart} onChange={(event) => setYearStart(event.target.value)} required /></label>
              <label>Hasta<input type="date" value={yearEnd} onChange={(event) => setYearEnd(event.target.value)} required /></label>
              <button disabled={saving} type="submit">Crear</button>
            </form>
            <div className="year-list">{years.map((year) => <button key={year.id} className={selectedYearId === year.id ? "year-chip active" : "year-chip"} onClick={() => setSelectedYearId(year.id)}>{year.name} · {year.status}</button>)}</div>
            {selectedYearId && <>
              <h3>Períodos del ejercicio</h3>
              <form className="inline-form" onSubmit={createPeriod}>
                <label className="grow">Nombre<input value={periodName} onChange={(event) => setPeriodName(event.target.value)} required /></label>
                <label>Desde<input type="date" value={periodStart} onChange={(event) => setPeriodStart(event.target.value)} required /></label>
                <label>Hasta<input type="date" value={periodEnd} onChange={(event) => setPeriodEnd(event.target.value)} required /></label>
                <button disabled={saving} type="submit">Crear período</button>
              </form>
              <div className="table-wrap"><table><thead><tr><th>Período</th><th>Desde</th><th>Hasta</th><th>Estado</th><th>Acción</th></tr></thead><tbody>
                {periods.map((period) => <tr key={period.id}><td>{period.name}</td><td>{period.start_date}</td><td>{period.end_date}</td><td>{period.status}</td><td>
                  <button className="table-button" disabled={saving} onClick={() => void updatePeriodState(period, period.status === "open" ? "close" : "reopen")}>{period.status === "open" ? "Cerrar" : "Reabrir"}</button>
                </td></tr>)}
              </tbody></table></div>
            </>}
          </section>
        )}
        {section === "accounts" && (
          <section className="panel">
            <p className="muted">El plan es independiente por empresa. Valida categorías y naturaleza con el profesional contable del despacho.</p>
            <form className="form-grid account-form" onSubmit={createAccount}>
              <label>Código<input value={accountCode} onChange={(event) => setAccountCode(event.target.value)} required /></label>
              <label>Nombre<input value={accountName} onChange={(event) => setAccountName(event.target.value)} required /></label>
              <label>Clase<input value={accountClass} onChange={(event) => setAccountClass(event.target.value)} placeholder="Clasificación aprobada" required /></label>
              <label>Naturaleza<select value={normalBalance} onChange={(event) => setNormalBalance(event.target.value as "debit" | "credit")}><option value="debit">Deudora</option><option value="credit">Acreedora</option></select></label>
              <label>Cuenta padre<select value={accountParentId} onChange={(event) => setAccountParentId(event.target.value)}><option value="">Sin cuenta padre</option>{accounts.filter((account) => !account.allows_posting && account.status === "active").map((account) => <option key={account.id} value={account.id}>{account.code} · {account.name}</option>)}</select></label>
              <label className="checkbox-label"><input type="checkbox" checked={allowsPosting} onChange={(event) => setAllowsPosting(event.target.checked)} /> Acepta movimientos</label>
              <button disabled={saving} type="submit">Crear cuenta</button>
            </form>
            <div className="table-wrap"><table><thead><tr><th>Código</th><th>Cuenta</th><th>Clase</th><th>Naturaleza</th><th>Movimientos</th><th>Estado</th></tr></thead><tbody>
              {accounts.map((account) => <tr key={account.id}><td>{account.code}</td><td>{account.name}</td><td>{account.account_class}</td><td>{account.normal_balance === "debit" ? "Deudora" : "Acreedora"}</td><td>{account.allows_posting ? "Sí" : "No"}</td><td>{account.status}</td></tr>)}
            </tbody></table></div>
          </section>
        )}
        {section === "journal" && (
          <Suspense fallback={workspaceLoadingFallback}>
            <JournalWorkspace
              baseUrl={baseUrl}
              token={token}
              company={company}
              onError={onError}
            />
          </Suspense>
        )}
        {section === "commercial" && (
          <Suspense fallback={workspaceLoadingFallback}>
            <CommercialWorkspace
              baseUrl={baseUrl}
              token={token}
              company={company}
              onError={onError}
            />
          </Suspense>
        )}
        {section === "treasury" && (
          <Suspense fallback={workspaceLoadingFallback}>
            <TreasuryWorkspace
              baseUrl={baseUrl}
              token={token}
              company={company}
              onError={onError}
            />
          </Suspense>
        )}
        {section === "reports" && (
          <Suspense fallback={workspaceLoadingFallback}>
            <ReportsWorkspace
              baseUrl={baseUrl}
              token={token}
              company={company}
              onError={onError}
            />
          </Suspense>
        )}
        {section === "phase-six" && (
          <Suspense fallback={workspaceLoadingFallback}>
            <PhaseSixWorkspace
              baseUrl={baseUrl}
              token={token}
              company={company}
              onError={onError}
            />
          </Suspense>
        )}
        {section === "adjustments" && (
          <Suspense fallback={workspaceLoadingFallback}>
            <AdjustmentsWorkspace
              baseUrl={baseUrl}
              token={token}
              company={company}
              periods={periods}
              onError={onError}
            />
          </Suspense>
        )}
        {section === "access" && (
          <section className="panel">
            <p className="muted">Los usuarios se crean dentro del despacho y reciben acceso solo a las empresas asignadas.</p>
            <form className="form-grid" onSubmit={createUser}>
              <label>Nombre<input value={userName} onChange={(event) => setUserName(event.target.value)} required /></label>
              <label>Correo<input type="email" value={userEmail} onChange={(event) => setUserEmail(event.target.value)} required /></label>
              <label>Contraseña inicial<input type="password" value={initialPassword} onChange={(event) => setInitialPassword(event.target.value)} minLength={12} required /></label>
              <label>Rol para esta empresa<select value={memberRoleId} onChange={(event) => setMemberRoleId(event.target.value)} required><option value="">Seleccionar…</option>{roles.map((role) => <option key={role.id} value={role.id}>{role.name}</option>)}</select></label>
              <button disabled={saving} type="submit">Crear usuario y dar acceso</button>
            </form>
            <h3>Usuarios autorizados</h3>
            <div className="table-wrap"><table><thead><tr><th>Nombre</th><th>Correo</th><th>Roles de empresa</th></tr></thead><tbody>
              {members.map((member) => <tr key={member.user_id}><td>{member.display_name}</td><td>{member.email}</td><td>{member.role_ids.map((id) => roles.find((role) => role.id === id)?.name ?? id).join(", ")}</td></tr>)}
            </tbody></table></div>
            {users.length > 0 && <form className="inline-form role-assign-form" onSubmit={assignRole}>
              <label className="grow">Usuario<select value={memberUserId} onChange={(event) => setMemberUserId(event.target.value)} required><option value="">Seleccionar…</option>{users.filter((user) => user.status === "active").map((user) => <option key={user.id} value={user.id}>{user.display_name} · {user.email}</option>)}</select></label>
              <label className="grow">Rol<select value={memberRoleId} onChange={(event) => setMemberRoleId(event.target.value)} required><option value="">Seleccionar…</option>{roles.map((role) => <option key={role.id} value={role.id}>{role.name}</option>)}</select></label>
              <button disabled={saving} type="submit">Asignar rol</button>
            </form>}
            <details className="role-create">
              <summary>Crear rol personalizado</summary>
              <form className="form-grid" onSubmit={createRole}>
                <label>Código<input value={roleCode} onChange={(event) => setRoleCode(event.target.value)} placeholder="rol_personalizado" required /></label>
                <label>Nombre<input value={roleName} onChange={(event) => setRoleName(event.target.value)} required /></label>
                <label className="wide">Permisos separados por coma<input value={rolePermissions} onChange={(event) => setRolePermissions(event.target.value)} placeholder="company.view,company.accounts.view" required /></label>
                <button disabled={saving} type="submit">Crear rol</button>
              </form>
            </details>
          </section>
        )}
        {section === "audit" && (
          <section className="panel">
            <p className="muted">Eventos recientes de esta empresa. La bitácora no puede editarse desde la aplicación.</p>
            <div className="table-wrap"><table><thead><tr><th>Fecha</th><th>Acción</th><th>Tipo</th><th>Registro</th><th>Usuario</th></tr></thead><tbody>
              {auditEvents.map((event) => <tr key={event.id}><td>{new Date(event.occurred_at).toLocaleString()}</td><td>{event.action}</td><td>{event.entity_type}</td><td>{event.entity_id ?? "—"}</td><td>{event.actor_user_id ?? "Sistema"}</td></tr>)}
            </tbody></table></div>
          </section>
        )}
      </section>
    </div>
  );
}