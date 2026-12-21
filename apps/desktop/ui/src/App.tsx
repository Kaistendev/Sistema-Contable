import { lazy, Suspense, useEffect, useState, type FormEvent } from "react";
import { request } from "./api";

const CompanyWorkspace = lazy(() => import("./CompanyWorkspace"));

type Session = {
  access_token: string;
  user_id: string;
  display_name: string;
  must_change_password: boolean;
};

type UserProfile = {
  id: string;
  email: string;
  display_name: string;
  must_change_password: boolean;
};

export type Company = {
  id: string;
  legal_name: string;
  trade_name: string | null;
  tax_identifier: string | null;
  country_code: string;
  functional_currency_code: string | null;
  accounting_framework: string | null;
  entity_classification: string | null;
  tax_profile: string | null;
  status: string;
};

const DEFAULT_API_URL = "http://127.0.0.1:8080";

export default function App() {
  const [baseUrl, setBaseUrl] = useState(DEFAULT_API_URL);
  const [token, setToken] = useState<string | null>(null);
  const [mustChangePassword, setMustChangePassword] = useState(false);
  const [profile, setProfile] = useState<UserProfile | null>(null);
  const [companies, setCompanies] = useState<Company[]>([]);
  const [selectedCompany, setSelectedCompany] = useState<Company | null>(null);
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [legalName, setLegalName] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!token || mustChangePassword) return;
    void refreshSessionData();
  }, [token, mustChangePassword]);

  async function refreshSessionData() {
    if (!token) return;
    setBusy(true);
    setError(null);
    try {
      const [currentUser, companyList] = await Promise.all([
        request<UserProfile>(baseUrl, "/api/v1/users/me", token),
        request<Company[]>(baseUrl, "/api/v1/companies", token),
      ]);
      setProfile(currentUser);
      setMustChangePassword(currentUser.must_change_password);
      setCompanies(companyList);
      setSelectedCompany((current) =>
        current ? companyList.find((company) => company.id === current.id) ?? null : null,
      );
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "No se pudo cargar la organización.");
      if (reason instanceof Error && reason.message.includes("401")) signOut();
    } finally {
      setBusy(false);
    }
  }

  async function signIn(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const session = await request<Session>(baseUrl, "/api/v1/auth/sessions", null, {
        method: "POST",
        body: JSON.stringify({ email, password }),
      });
      setToken(session.access_token);
      setMustChangePassword(session.must_change_password);
      if (!session.must_change_password) setPassword("");
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "No se pudo iniciar sesión.");
    } finally {
      setBusy(false);
    }
  }

  async function changePassword(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!token) return;
    if (newPassword !== confirmPassword) {
      setError("Las contraseñas nuevas no coinciden.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await request<void>(baseUrl, "/api/v1/users/me/password", token, {
        method: "POST",
        body: JSON.stringify({ current_password: password, new_password: newPassword }),
      });
      setPassword("");
      setNewPassword("");
      setConfirmPassword("");
      setMustChangePassword(false);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "No se pudo cambiar la contraseña.");
    } finally {
      setBusy(false);
    }
  }

  async function createCompany(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!token || !legalName.trim()) return;
    setBusy(true);
    setError(null);
    try {
      await request<Company>(baseUrl, "/api/v1/companies", token, {
        method: "POST",
        body: JSON.stringify({ legal_name: legalName.trim() }),
      });
      setLegalName("");
      await refreshSessionData();
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "No se pudo crear la empresa.");
    } finally {
      setBusy(false);
    }
  }

  async function signOut() {
    if (token) {
      try {
        await request<void>(baseUrl, "/api/v1/auth/sessions/current", token, { method: "DELETE" });
      } catch {
        // The local session is discarded even when the server is unreachable.
      }
    }
    setToken(null);
    setMustChangePassword(false);
    setProfile(null);
    setCompanies([]);
    setSelectedCompany(null);
  }

  if (token && mustChangePassword) {
    return (
      <main className="login-layout">
        <section className="login-card">
          <div className="brand-mark">SC</div>
          <p className="eyebrow">Seguridad de la cuenta</p>
          <h1>Cambia tu contraseña</h1>
          <p className="muted">Debes reemplazar la contraseña temporal antes de continuar.</p>
          <form onSubmit={changePassword} className="stack-form">
            <label>Contraseña temporal<input type="password" autoComplete="current-password" value={password} onChange={(event) => setPassword(event.target.value)} required /></label>
            <label>Nueva contraseña<input type="password" autoComplete="new-password" value={newPassword} onChange={(event) => setNewPassword(event.target.value)} minLength={12} required /></label>
            <label>Confirmar nueva contraseña<input type="password" autoComplete="new-password" value={confirmPassword} onChange={(event) => setConfirmPassword(event.target.value)} minLength={12} required /></label>
            {error && <p className="alert" role="alert">{error}</p>}
            <button disabled={busy} type="submit">{busy ? "Guardando…" : "Actualizar contraseña"}</button>
            <button className="secondary" type="button" onClick={() => void signOut()}>Cerrar sesión</button>
          </form>
          <p className="security-note">La contraseña debe tener entre 12 y 1024 caracteres.</p>
        </section>
      </main>
    );
  }

  if (!token) {
    return (
      <main className="login-layout">
        <section className="login-card">
          <div className="brand-mark">SC</div>
          <p className="eyebrow">Gestión contable multiempresa</p>
          <h1>Bienvenido</h1>
          <p className="muted">Conéctate al servicio local de tu despacho.</p>
          <form onSubmit={signIn} className="stack-form">
            <label>
              Dirección del servidor
              <input value={baseUrl} onChange={(event) => setBaseUrl(event.target.value)} required />
            </label>
            <label>
              Correo electrónico
              <input type="email" autoComplete="username" value={email} onChange={(event) => setEmail(event.target.value)} required />
            </label>
            <label>
              Contraseña
              <input type="password" autoComplete="current-password" value={password} onChange={(event) => setPassword(event.target.value)} required />
            </label>
            {error && <p className="alert" role="alert">{error}</p>}
            <button disabled={busy} type="submit">{busy ? "Conectando…" : "Iniciar sesión"}</button>
          </form>
          <p className="security-note">La sesión permanece en memoria y se descarta al cerrar la aplicación.</p>
        </section>
      </main>
    );
  }

  return (
    <main className="app-shell">
      <aside className="sidebar">
        <div className="brand-row"><div className="brand-mark small">SC</div><span>Sistema Contable</span></div>
        <p className="eyebrow">Organización</p>
        <button className="nav-item active" onClick={() => setSelectedCompany(null)}>Empresas</button>
        {selectedCompany && <button className="nav-item" onClick={() => void refreshSessionData()}>Actualizar</button>}
        <div className="sidebar-footer">
          <span className="muted">{profile?.display_name ?? "Usuario"}</span>
          <button className="text-button" onClick={() => void signOut()}>Cerrar sesión</button>
        </div>
      </aside>
      <section className="content-area">
        <header className="topbar">
          <div><p className="eyebrow">Despacho</p><h1>{selectedCompany?.legal_name ?? "Empresas"}</h1></div>
          <span className="connection-pill">Servicio local</span>
        </header>
        {error && <p className="alert content-alert" role="alert">{error}</p>}
        {selectedCompany ? (
          <Suspense fallback={<section className="panel" role="status">Cargando empresa…</section>}>
            <CompanyWorkspace
              baseUrl={baseUrl}
              token={token}
              company={selectedCompany}
              onBack={() => setSelectedCompany(null)}
              onError={setError}
            />
          </Suspense>
        ) : (
          <>
            <section className="summary-row">
              <div className="summary-card"><span className="muted">Empresas autorizadas</span><strong>{companies.length}</strong></div>
              <div className="summary-card"><span className="muted">Jurisdicción inicial</span><strong>Venezuela</strong></div>
            </section>
            <section className="panel">
              <div className="panel-heading"><div><p className="eyebrow">Organización</p><h2>Empresas</h2></div><button className="secondary" disabled={busy} onClick={() => void refreshSessionData()}>Actualizar</button></div>
              {companies.length ? (
                <div className="company-list">
                  {companies.map((company) => (
                    <button className="company-row" key={company.id} onClick={() => setSelectedCompany(company)}>
                      <span className="company-icon">{company.legal_name.slice(0, 1).toUpperCase()}</span>
                      <span className="company-copy"><strong>{company.legal_name}</strong><small>{company.tax_identifier || "RIF pendiente"}</small></span>
                      <span className="status-chip">{company.status}</span>
                      <span className="row-arrow">›</span>
                    </button>
                  ))}
                </div>
              ) : <p className="empty-state">Aún no hay empresas registradas.</p>}
            </section>
            <section className="panel create-panel">
              <div><p className="eyebrow">Configuración inicial</p><h2>Agregar empresa</h2><p className="muted">Los datos contables y el acceso se mantienen separados por empresa.</p></div>
              <form className="inline-form" onSubmit={createCompany}>
                <label className="grow">Razón social<input value={legalName} onChange={(event) => setLegalName(event.target.value)} placeholder="Nombre legal" required /></label>
                <button disabled={busy} type="submit">Crear empresa</button>
              </form>
            </section>
          </>
        )}
      </section>
    </main>
  );
}