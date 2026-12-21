import { useEffect, useState, type FormEvent } from "react";
import { request } from "./api";
import type { Company } from "./App";

type Module = "assets" | "labor" | "costing";
type Methodology = {
  id: string;
  module: Module;
  code: string;
  version: string;
  method: string;
  source: string;
  effective_from: string;
  status: "draft" | "approved";
  review_reference: string | null;
};
type Asset = {
  id: string;
  code: string;
  name: string;
  cost: string;
  residual_value: string;
  useful_life_months: number;
  currency_code: string;
  methodology_id: string;
};
type AssetMovement = {
  id: string;
  movement_type: string;
  effective_date: string;
  amount: string;
  source_reference: string;
  description: string;
};
type Employee = {
  id: string;
  employee_code: string;
  display_name: string;
  job_title: string;
  hire_date: string;
  status: string;
};
type Salary = {
  id: string;
  effective_from: string;
  base_salary: string;
  currency_code: string;
  source_reference: string;
};
type LaborCalculation = {
  id: string;
  calculation_type: string;
  period_start: string;
  period_end: string;
  result_amount: string;
  currency_code: string;
  methodology_version: string;
};
type CostStructure = {
  id: string;
  code: string;
  version: string;
  name: string;
  output_unit: string;
  methodology_id: string;
  currency_code: string;
};
type CostRun = {
  id: string;
  effective_date: string;
  total_cost: string;
  unit_cost: string;
  output_quantity: string;
  currency_code: string;
};
type ComponentDraft = {
  code: string;
  description: string;
  component_type: "material" | "direct_labor" | "overhead";
  quantity: string;
  unit_amount: string;
  allocation_basis: string;
};
type Props = {
  baseUrl: string;
  token: string;
  company: Company;
  onError: (message: string | null) => void;
};

function today(): string {
  const date = new Date();
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
}

const emptyComponent = (): ComponentDraft => ({
  code: "",
  description: "",
  component_type: "material",
  quantity: "1",
  unit_amount: "0",
  allocation_basis: "1",
});

export default function PhaseSixWorkspace({ baseUrl, token, company, onError }: Props) {
  const [activeModule, setActiveModule] = useState<Module>("assets");
  const [methodologies, setMethodologies] = useState<Methodology[]>([]);
  const [assets, setAssets] = useState<Asset[]>([]);
  const [assetMovements, setAssetMovements] = useState<AssetMovement[]>([]);
  const [selectedMovementAsset, setSelectedMovementAsset] = useState<Asset | null>(null);
  const [employees, setEmployees] = useState<Employee[]>([]);
  const [salaryHistory, setSalaryHistory] = useState<Salary[]>([]);
  const [calculations, setCalculations] = useState<LaborCalculation[]>([]);
  const [structures, setStructures] = useState<CostStructure[]>([]);
  const [costRuns, setCostRuns] = useState<CostRun[]>([]);
  const [selectedEmployeeId, setSelectedEmployeeId] = useState("");
  const [selectedStructureId, setSelectedStructureId] = useState("");
  const [components, setComponents] = useState<ComponentDraft[]>([emptyComponent()]);
  const [throughDate, setThroughDate] = useState(today());
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [scheduleResult, setScheduleResult] = useState<{ depreciation_total: string; periods: { period_start: string; depreciation_amount: string }[] } | null>(null);

  const companyPath = `/api/v1/companies/${company.id}`;

  async function loadModule() {
    setLoading(true);
    try {
      const methodRows = await request<Methodology[]>(
        baseUrl,
        `${companyPath}/business-methodologies?module=${activeModule}`,
        token,
      );
      setMethodologies(methodRows);
      if (activeModule === "assets") {
        setAssets(await request<Asset[]>(baseUrl, `${companyPath}/assets`, token));
      } else if (activeModule === "labor") {
        const rows = await request<Employee[]>(baseUrl, `${companyPath}/employees`, token);
        setEmployees(rows);
        setSelectedEmployeeId((current) => current && rows.some((row) => row.id === current) ? current : rows[0]?.id ?? "");
      } else {
        const rows = await request<CostStructure[]>(baseUrl, `${companyPath}/cost-structures`, token);
        setStructures(rows);
        setSelectedStructureId((current) => current && rows.some((row) => row.id === current) ? current : rows[0]?.id ?? "");
      }
      onError(null);
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo cargar el módulo.");
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    void loadModule();
  }, [activeModule, company.id, baseUrl, token]);

  useEffect(() => {
    if (activeModule !== "labor" || !selectedEmployeeId) return;
    void Promise.all([
      request<Salary[]>(baseUrl, `${companyPath}/employees/${selectedEmployeeId}/salary-history`, token),
      request<LaborCalculation[]>(baseUrl, `${companyPath}/employees/${selectedEmployeeId}/labor-calculations`, token),
    ]).then(([salaryRows, calculationRows]) => {
      setSalaryHistory(salaryRows);
      setCalculations(calculationRows);
    }).catch((reason: unknown) => {
      onError(reason instanceof Error ? reason.message : "No se pudo cargar el historial laboral.");
    });
  }, [activeModule, selectedEmployeeId, company.id, baseUrl, token]);

  useEffect(() => {
    if (activeModule !== "costing" || !selectedStructureId) return;
    void request<CostRun[]>(baseUrl, `${companyPath}/cost-structures/${selectedStructureId}/runs`, token)
      .then(setCostRuns)
      .catch((reason: unknown) => onError(reason instanceof Error ? reason.message : "No se pudieron cargar las corridas de costos."));
  }, [activeModule, selectedStructureId, company.id, baseUrl, token]);

  async function createMethodology(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    const method = activeModule === "assets" ? "straight_line_monthly" : activeModule === "labor" ? "recorded_result" : "component_sum";
    const parameters = activeModule === "assets"
      ? { rounding: "exact_minor_unit_distribution", period_convention: "full_calendar_months" }
      : activeModule === "labor"
        ? { calculation: "externally_reviewed_result" }
        : { allocation_basis: "explicit_component_quantities_and_rates" };
    setSaving(true);
    try {
      await request(baseUrl, `${companyPath}/business-methodologies`, token, {
        method: "POST",
        body: JSON.stringify({
          module: activeModule,
          code: form.get("code"),
          version: form.get("version"),
          method,
          source: form.get("source"),
          effective_from: form.get("effective_from"),
          parameters,
        }),
      });
      await loadModule();
      onError(null);
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo crear la metodología.");
    } finally {
      setSaving(false);
    }
  }

  async function approveMethodology(event: FormEvent<HTMLFormElement>, methodology: Methodology) {
    event.preventDefault();
    const reviewReference = new FormData(event.currentTarget).get("review_reference");
    setSaving(true);
    try {
      await request(baseUrl, `${companyPath}/business-methodologies/${methodology.id}/approve`, token, {
        method: "POST",
        body: JSON.stringify({ module: activeModule, review_reference: reviewReference }),
      });
      await loadModule();
      onError(null);
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo aprobar la metodología.");
    } finally {
      setSaving(false);
    }
  }

  async function createAsset(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const formElement = event.currentTarget;
    const form = new FormData(formElement);
    setSaving(true);
    try {
      await request(baseUrl, `${companyPath}/assets`, token, {
        method: "POST",
        body: JSON.stringify({
          code: form.get("code"),
          name: form.get("name"),
          acquisition_date: form.get("acquisition_date"),
          available_for_use_date: form.get("available_for_use_date"),
          cost: form.get("cost"),
          residual_value: form.get("residual_value"),
          useful_life_months: Number(form.get("useful_life_months")),
          currency_code: form.get("currency_code"),
          methodology_id: form.get("methodology_id"),
        }),
      });
      formElement.reset();
      await loadModule();
      onError(null);
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo registrar el activo.");
    } finally {
      setSaving(false);
    }
  }

  async function createAssetMovement(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const formElement = event.currentTarget;
    const form = new FormData(formElement);
    const assetId = String(form.get("asset_id"));
    setSaving(true);
    try {
      await request(baseUrl, `${companyPath}/assets/${assetId}/movements`, token, {
        method: "POST",
        body: JSON.stringify({
          movement_type: "improvement",
          effective_date: form.get("effective_date"),
          amount: form.get("amount"),
          source_reference: form.get("source_reference"),
          description: form.get("description"),
        }),
      });
      formElement.reset();
      await loadModule();
      onError(null);
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo registrar el movimiento del activo.");
    } finally {
      setSaving(false);
    }
  }

  async function generateSchedule(asset: Asset) {
    setSaving(true);
    try {
      const result = await request<typeof scheduleResult>(
        baseUrl,
        `${companyPath}/assets/${asset.id}/depreciation-schedule`,
        token,
        { method: "POST", body: JSON.stringify({ through: throughDate }) },
      );
      setScheduleResult(result);
      onError(null);
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo generar el calendario.");
    } finally {
      setSaving(false);
    }
  }

  async function loadAssetMovements(asset: Asset) {
    setSelectedMovementAsset(asset);
    try {
      setAssetMovements(await request<AssetMovement[]>(baseUrl, `${companyPath}/assets/${asset.id}/movements`, token));
      onError(null);
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudieron cargar los movimientos del activo.");
    }
  }

  async function createEmployee(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const formElement = event.currentTarget;
    const form = new FormData(formElement);
    setSaving(true);
    try {
      await request(baseUrl, `${companyPath}/employees`, token, {
        method: "POST",
        body: JSON.stringify({
          employee_code: form.get("employee_code"),
          display_name: form.get("display_name"),
          job_title: form.get("job_title"),
          hire_date: form.get("hire_date"),
          status: "active",
        }),
      });
      formElement.reset();
      await loadModule();
      onError(null);
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo registrar al empleado.");
    } finally {
      setSaving(false);
    }
  }

  async function createSalary(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const formElement = event.currentTarget;
    const form = new FormData(formElement);
    if (!selectedEmployeeId) return;
    setSaving(true);
    try {
      await request(baseUrl, `${companyPath}/employees/${selectedEmployeeId}/salary-history`, token, {
        method: "POST",
        body: JSON.stringify({
          effective_from: form.get("effective_from"),
          base_salary: form.get("base_salary"),
          currency_code: form.get("currency_code"),
          source_reference: form.get("source_reference"),
        }),
      });
      formElement.reset();
      const rows = await request<Salary[]>(baseUrl, `${companyPath}/employees/${selectedEmployeeId}/salary-history`, token);
      setSalaryHistory(rows);
      onError(null);
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo guardar el historial salarial.");
    } finally {
      setSaving(false);
    }
  }

  async function createLaborCalculation(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const formElement = event.currentTarget;
    const form = new FormData(formElement);
    if (!selectedEmployeeId) return;
    setSaving(true);
    try {
      await request(baseUrl, `${companyPath}/employees/${selectedEmployeeId}/labor-calculations`, token, {
        method: "POST",
        body: JSON.stringify({
          calculation_type: form.get("calculation_type"),
          methodology_id: form.get("methodology_id"),
          period_start: form.get("period_start"),
          period_end: form.get("period_end"),
          inputs: { base_salary: form.get("base_salary"), review_reference: form.get("basis_reference") },
          result_amount: form.get("result_amount"),
          currency_code: form.get("currency_code"),
        }),
      });
      formElement.reset();
      const rows = await request<LaborCalculation[]>(baseUrl, `${companyPath}/employees/${selectedEmployeeId}/labor-calculations`, token);
      setCalculations(rows);
      onError(null);
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo registrar el cálculo revisado.");
    } finally {
      setSaving(false);
    }
  }

  async function createStructure(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const formElement = event.currentTarget;
    const form = new FormData(formElement);
    setSaving(true);
    try {
      await request(baseUrl, `${companyPath}/cost-structures`, token, {
        method: "POST",
        body: JSON.stringify({
          code: form.get("code"),
          version: form.get("version"),
          name: form.get("name"),
          output_unit: form.get("output_unit"),
          methodology_id: form.get("methodology_id"),
          currency_code: form.get("currency_code"),
          components,
        }),
      });
      formElement.reset();
      setComponents([emptyComponent()]);
      await loadModule();
      onError(null);
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo guardar la estructura de costos.");
    } finally {
      setSaving(false);
    }
  }

  async function createCostRun(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    const structureId = String(form.get("structure_id"));
    setSaving(true);
    try {
      await request(baseUrl, `${companyPath}/cost-structures/${structureId}/runs`, token, {
        method: "POST",
        body: JSON.stringify({ output_quantity: form.get("output_quantity"), effective_date: form.get("effective_date") }),
      });
      setSelectedStructureId(structureId);
      const rows = await request<CostRun[]>(baseUrl, `${companyPath}/cost-structures/${structureId}/runs`, token);
      setCostRuns(rows);
      onError(null);
    } catch (reason) {
      onError(reason instanceof Error ? reason.message : "No se pudo calcular el costo.");
    } finally {
      setSaving(false);
    }
  }

  const approvedMethods = methodologies.filter((methodology) => methodology.status === "approved");
  const currencyCode = company.functional_currency_code ?? "";

  return (
    <div className="phase-six-workspace">
      <section className="panel">
        <div className="panel-heading">
          <div><p className="eyebrow">Fase 6</p><h2>Activos, gestión laboral y costos</h2></div>
          <span className="status-chip">{loading ? "Cargando" : "Metodologías revisadas"}</span>
        </div>
        <p className="muted">Las reglas requieren versión, fuente, vigencia y aprobación. Las corridas laborales registran resultados revisados; no calculan prestaciones o vacaciones legales automáticamente.</p>
        <nav className="phase-six-tabs" aria-label="Módulos de la fase 6">
          {(["assets", "labor", "costing"] as Module[]).map((module) => (
            <button className={activeModule === module ? "active" : "secondary"} key={module} onClick={() => setActiveModule(module)} type="button">
              {module === "assets" ? "Activos" : module === "labor" ? "Laboral" : "Costos"}
            </button>
          ))}
        </nav>
      </section>

      <section className="panel">
        <div className="panel-heading"><div><p className="eyebrow">Control de reglas</p><h3>Metodologías · {activeModule}</h3></div></div>
        <form className="form-grid" onSubmit={createMethodology}>
          <label>Código<input name="code" maxLength={80} required /></label>
          <label>Versión<input name="version" defaultValue="1.0" maxLength={50} required /></label>
          <label>Vigente desde<input name="effective_from" type="date" defaultValue={today()} required /></label>
          <label>Fuente / aprobación<input name="source" maxLength={500} required /></label>
          <button disabled={saving} type="submit">Guardar borrador</button>
        </form>
        <div className="phase-six-methodologies">
          {methodologies.map((methodology) => <article className="phase-six-methodology" key={methodology.id}>
            <div><strong>{methodology.code} · v{methodology.version}</strong><p className="muted">{methodology.method} · {methodology.source} · vigente desde {methodology.effective_from}</p></div>
            <span className="status-chip">{methodology.status === "approved" ? "Aprobada" : "Borrador"}</span>
            {methodology.status === "draft" && <form className="phase-six-approval" onSubmit={(event) => void approveMethodology(event, methodology)}>
              <input aria-label="Referencia de revisión profesional" name="review_reference" placeholder="Referencia de revisión" maxLength={200} required />
              <button className="secondary" disabled={saving} type="submit">Aprobar</button>
            </form>}
          </article>)}
          {methodologies.length === 0 && <p className="muted">No hay metodologías registradas para este módulo.</p>}
        </div>
      </section>

      {activeModule === "assets" && <>
        <section className="panel">
          <h3>Registrar activo fijo</h3>
          <form className="form-grid" onSubmit={createAsset}>
            <label>Código<input name="code" maxLength={80} required /></label>
            <label>Descripción<input name="name" maxLength={200} required /></label>
            <label>Fecha de adquisición<input name="acquisition_date" type="date" defaultValue={today()} required /></label>
            <label>Disponible para uso<input name="available_for_use_date" type="date" defaultValue={today()} required /></label>
            <label>Costo<input name="cost" inputMode="decimal" required /></label>
            <label>Valor residual<input name="residual_value" inputMode="decimal" defaultValue="0" required /></label>
            <label>Vida útil (meses)<input name="useful_life_months" type="number" min="1" max="1200" required /></label>
            <label>Moneda<input name="currency_code" maxLength={3} defaultValue={currencyCode} required /></label>
            <label>Metodología<select name="methodology_id" required defaultValue="">
              <option value="" disabled>Seleccionar</option>
              {methodologies.map((methodology) => <option key={methodology.id} value={methodology.id}>{methodology.code} · {methodology.version} ({methodology.status})</option>)}
            </select></label>
            <button disabled={saving} type="submit">Guardar activo</button>
          </form>
        </section>
        <section className="panel">
          <div className="panel-heading"><div><h3>Activos y depreciación</h3><p className="muted">El calendario usa meses calendario completos y distribuye residuos a ocho decimales según la metodología aprobada.</p></div></div>
          <label>Calcular hasta<input type="date" value={throughDate} onChange={(event) => setThroughDate(event.target.value)} /></label>
          <div className="table-wrap"><table><thead><tr><th>Código</th><th>Activo</th><th>Costo</th><th>Residual</th><th>Vida útil</th><th>Acciones</th></tr></thead>
            <tbody>{assets.map((asset) => <tr key={asset.id}><td>{asset.code}</td><td>{asset.name}</td><td>{asset.cost} {asset.currency_code}</td><td>{asset.residual_value}</td><td>{asset.useful_life_months} meses</td><td><div className="report-actions"><button className="secondary" disabled={saving} onClick={() => void generateSchedule(asset)} type="button">Generar calendario</button><button className="secondary" onClick={() => void loadAssetMovements(asset)} type="button">Movimientos</button></div></td></tr>)}</tbody>
          </table></div>
          {assets.length === 0 && <p className="muted">No hay activos registrados.</p>}
          {scheduleResult && <p className="notice">Depreciación acumulada: <strong>{scheduleResult.depreciation_total}</strong> · {scheduleResult.periods.length} períodos</p>}
          {selectedMovementAsset && <div className="phase-six-movement-list"><h4>Movimientos · {selectedMovementAsset.code}</h4>
            {assetMovements.length === 0 ? <p className="muted">No hay movimientos registrados para este activo.</p> : <ul>{assetMovements.map((movement) => <li key={movement.id}>{movement.effective_date} · Mejora {movement.amount} {selectedMovementAsset.currency_code} · {movement.description} · {movement.source_reference}</li>)}</ul>}
          </div>}
        </section>
        <section className="panel">
          <h3>Registrar mejora</h3>
          <form className="form-grid" onSubmit={createAssetMovement}>
            <label>Activo<select name="asset_id" required defaultValue=""><option value="" disabled>Seleccionar</option>{assets.map((asset) => <option key={asset.id} value={asset.id}>{asset.code} · {asset.name}</option>)}</select></label>
            <label>Fecha efectiva<input name="effective_date" type="date" defaultValue={today()} required /></label>
            <label>Importe<input name="amount" inputMode="decimal" required /></label>
            <label>Documento fuente<input name="source_reference" maxLength={200} required /></label>
            <label>Descripción<input name="description" maxLength={500} required /></label>
            <button disabled={saving || assets.length === 0} type="submit">Guardar mejora</button>
          </form>
        </section>
      </>}

      {activeModule === "labor" && <>
        <section className="panel">
          <h3>Empleados</h3>
          <form className="form-grid" onSubmit={createEmployee}>
            <label>Código<input name="employee_code" maxLength={80} required /></label>
            <label>Nombre<input name="display_name" maxLength={200} required /></label>
            <label>Cargo<input name="job_title" maxLength={200} required /></label>
            <label>Fecha de ingreso<input name="hire_date" type="date" defaultValue={today()} required /></label>
            <button disabled={saving} type="submit">Registrar empleado</button>
          </form>
          <div className="table-wrap"><table><thead><tr><th>Código</th><th>Empleado</th><th>Cargo</th><th>Ingreso</th><th>Estado</th></tr></thead>
            <tbody>{employees.map((employee) => <tr key={employee.id}><td>{employee.employee_code}</td><td>{employee.display_name}</td><td>{employee.job_title}</td><td>{employee.hire_date}</td><td>{employee.status}</td></tr>)}</tbody>
          </table></div>
          {employees.length === 0 && <p className="muted">No hay empleados registrados.</p>}
        </section>
        {employees.length > 0 && <label className="panel">Empleado seleccionado<select value={selectedEmployeeId} onChange={(event) => setSelectedEmployeeId(event.target.value)}>{employees.map((employee) => <option key={employee.id} value={employee.id}>{employee.employee_code} · {employee.display_name}</option>)}</select></label>}
        {selectedEmployeeId && <>
          <section className="panel">
            <h3>Historial salarial</h3>
            <form className="form-grid" onSubmit={createSalary}>
              <label>Vigente desde<input name="effective_from" type="date" defaultValue={today()} required /></label>
              <label>Salario base<input name="base_salary" inputMode="decimal" required /></label>
              <label>Moneda<input name="currency_code" maxLength={3} defaultValue={currencyCode} required /></label>
              <label>Referencia del contrato<input name="source_reference" maxLength={200} required /></label>
              <button disabled={saving} type="submit">Añadir salario</button>
            </form>
            <ul>{salaryHistory.map((salary) => <li key={salary.id}>{salary.effective_from}: {salary.base_salary} {salary.currency_code} · {salary.source_reference}</li>)}</ul>
          </section>
          <section className="panel">
            <h3>Registrar resultado laboral revisado</h3>
            <p className="muted">El sistema conserva el resultado y sus bases; no determina prestaciones, vacaciones ni liquidaciones.</p>
            <form className="form-grid" onSubmit={createLaborCalculation}>
              <label>Tipo de cálculo<input name="calculation_type" maxLength={80} required /></label>
              <label>Metodología aprobada<select name="methodology_id" required defaultValue=""><option value="" disabled>Seleccionar</option>{approvedMethods.map((methodology) => <option key={methodology.id} value={methodology.id}>{methodology.code} · v{methodology.version}</option>)}</select></label>
              <label>Desde<input name="period_start" type="date" defaultValue={today()} required /></label>
              <label>Hasta<input name="period_end" type="date" defaultValue={today()} required /></label>
              <label>Salario base usado<input name="base_salary" inputMode="decimal" required /></label>
              <label>Referencia de la base<input name="basis_reference" required /></label>
              <label>Resultado revisado<input name="result_amount" inputMode="decimal" required /></label>
              <label>Moneda<input name="currency_code" maxLength={3} defaultValue={currencyCode} required /></label>
              <button disabled={saving || approvedMethods.length === 0} type="submit">Guardar cálculo</button>
            </form>
            <ul>{calculations.map((calculation) => <li key={calculation.id}>{calculation.calculation_type} · {calculation.period_start}–{calculation.period_end}: {calculation.result_amount} {calculation.currency_code} · metodología v{calculation.methodology_version}</li>)}</ul>
          </section>
        </>}
      </>}

      {activeModule === "costing" && <>
        <section className="panel">
          <h3>Estructura de costos</h3>
          <form className="form-grid" onSubmit={createStructure}>
            <label>Código<input name="code" maxLength={80} required /></label>
            <label>Versión<input name="version" defaultValue="1.0" maxLength={50} required /></label>
            <label>Servicio / producto<input name="name" maxLength={200} required /></label>
            <label>Unidad de salida<input name="output_unit" maxLength={50} required /></label>
            <label>Metodología aprobada<select name="methodology_id" required defaultValue=""><option value="" disabled>Seleccionar</option>{approvedMethods.map((methodology) => <option key={methodology.id} value={methodology.id}>{methodology.code} · v{methodology.version}</option>)}</select></label>
            <label>Moneda<input name="currency_code" maxLength={3} defaultValue={currencyCode} required /></label>
            <div className="phase-six-components">
              <div className="panel-heading"><strong>Componentes (cantidad × tarifa × base explícita)</strong><button className="secondary" onClick={() => setComponents((items) => [...items, emptyComponent()])} type="button">Añadir componente</button></div>
              {components.map((component, index) => <div className="form-grid phase-six-component" key={index}>
                <label>Código<input value={component.code} onChange={(event) => setComponents((items) => items.map((item, row) => row === index ? { ...item, code: event.target.value } : item))} required /></label>
                <label>Descripción<input value={component.description} onChange={(event) => setComponents((items) => items.map((item, row) => row === index ? { ...item, description: event.target.value } : item))} required /></label>
                <label>Tipo<select value={component.component_type} onChange={(event) => setComponents((items) => items.map((item, row) => row === index ? { ...item, component_type: event.target.value as ComponentDraft["component_type"] } : item))}><option value="material">Material</option><option value="direct_labor">Mano de obra directa</option><option value="overhead">Indirecto</option></select></label>
                <label>Cantidad<input value={component.quantity} onChange={(event) => setComponents((items) => items.map((item, row) => row === index ? { ...item, quantity: event.target.value } : item))} required /></label>
                <label>Tarifa unitaria<input value={component.unit_amount} onChange={(event) => setComponents((items) => items.map((item, row) => row === index ? { ...item, unit_amount: event.target.value } : item))} required /></label>
                <label>Base de asignación<input value={component.allocation_basis} onChange={(event) => setComponents((items) => items.map((item, row) => row === index ? { ...item, allocation_basis: event.target.value } : item))} required /></label>
                {components.length > 1 && <button className="secondary" onClick={() => setComponents((items) => items.filter((_, row) => row !== index))} type="button">Quitar</button>}
              </div>)}
            </div>
            <button disabled={saving || approvedMethods.length === 0} type="submit">Guardar estructura</button>
          </form>
        </section>
        <section className="panel">
          <h3>Corrida de costos</h3>
          <form className="form-grid" onSubmit={createCostRun}>
            <label>Estructura<select name="structure_id" required value={selectedStructureId} onChange={(event) => setSelectedStructureId(event.target.value)}><option value="" disabled>Seleccionar</option>{structures.map((structure) => <option key={structure.id} value={structure.id}>{structure.code} · v{structure.version}</option>)}</select></label>
            <label>Cantidad de salida<input name="output_quantity" defaultValue="1" required /></label>
            <label>Fecha efectiva<input name="effective_date" type="date" defaultValue={today()} required /></label>
            <button disabled={saving || structures.length === 0} type="submit">Calcular costo</button>
          </form>
          <div className="table-wrap"><table><thead><tr><th>Fecha</th><th>Cantidad</th><th>Costo total</th><th>Costo unitario</th><th>Moneda</th></tr></thead>
            <tbody>{costRuns.map((run) => <tr key={run.id}><td>{run.effective_date}</td><td>{run.output_quantity}</td><td>{run.total_cost}</td><td>{run.unit_cost}</td><td>{run.currency_code}</td></tr>)}</tbody>
          </table></div>
        </section>
      </>}
    </div>
  );
}