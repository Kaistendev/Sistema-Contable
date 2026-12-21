INSERT INTO permissions (code, description) VALUES
    ('company.assets.view', 'View fixed assets and depreciation schedules'),
    ('company.assets.manage', 'Manage fixed assets and depreciation schedules'),
    ('company.assets.approve', 'Approve asset depreciation methodologies'),
    ('company.labor.view', 'View employee and labor calculation records'),
    ('company.labor.manage', 'Manage employees and salary history'),
    ('company.labor.calculate', 'Record reviewed labor calculation results'),
    ('company.labor.approve', 'Approve labor methodologies'),
    ('company.costing.view', 'View cost structures and calculation runs'),
    ('company.costing.manage', 'Manage cost structures'),
    ('company.costing.calculate', 'Run cost calculations'),
    ('company.costing.approve', 'Approve cost methodologies')
ON CONFLICT (code) DO NOTHING;

INSERT INTO role_permissions (organization_id, role_id, permission_code)
SELECT r.organization_id, r.id, p.code
FROM roles r
CROSS JOIN permissions p
WHERE r.code IN ('organization_owner', 'company_admin', 'accountant', 'assistant', 'auditor')
  AND p.code IN ('company.assets.view', 'company.costing.view')
ON CONFLICT DO NOTHING;

INSERT INTO role_permissions (organization_id, role_id, permission_code)
SELECT r.organization_id, r.id, p.code
FROM roles r
CROSS JOIN permissions p
WHERE r.code IN ('organization_owner', 'company_admin', 'accountant')
  AND p.code IN ('company.assets.manage', 'company.costing.manage', 'company.costing.calculate')
ON CONFLICT DO NOTHING;

INSERT INTO role_permissions (organization_id, role_id, permission_code)
SELECT r.organization_id, r.id, p.code
FROM roles r
CROSS JOIN permissions p
WHERE r.code IN ('organization_owner', 'company_admin')
  AND p.code IN (
      'company.assets.approve',
      'company.labor.view', 'company.labor.manage', 'company.labor.calculate', 'company.labor.approve',
      'company.costing.approve'
  )
ON CONFLICT DO NOTHING;

CREATE TABLE business_methodologies (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL REFERENCES companies(id),
    module TEXT NOT NULL CHECK (module IN ('assets', 'labor', 'costing')),
    code TEXT NOT NULL CHECK (length(trim(code)) BETWEEN 1 AND 80),
    version TEXT NOT NULL CHECK (length(trim(version)) BETWEEN 1 AND 50),
    method TEXT NOT NULL CHECK (length(trim(method)) BETWEEN 1 AND 80),
    source TEXT NOT NULL CHECK (length(trim(source)) BETWEEN 1 AND 500),
    effective_from DATE NOT NULL,
    effective_to DATE,
    parameters JSONB NOT NULL CHECK (jsonb_typeof(parameters) = 'object'),
    status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'approved')),
    created_by UUID NOT NULL REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    approved_by UUID REFERENCES users(id),
    approved_at TIMESTAMPTZ,
    review_reference TEXT,
    UNIQUE (company_id, id),
    UNIQUE (company_id, module, code, version),
    CHECK (effective_to IS NULL OR effective_to >= effective_from),
    CHECK (
        (status = 'draft' AND approved_by IS NULL AND approved_at IS NULL AND review_reference IS NULL)
        OR
        (status = 'approved' AND approved_by IS NOT NULL AND approved_at IS NOT NULL AND review_reference IS NOT NULL)
    )
);

CREATE INDEX business_methodologies_company_module_idx
    ON business_methodologies(company_id, module, status, effective_from DESC);

CREATE FUNCTION protect_business_methodology() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' OR OLD.status <> 'draft' THEN
        RAISE EXCEPTION 'approved business methodologies are immutable';
    END IF;

    IF NEW.id <> OLD.id
       OR NEW.company_id <> OLD.company_id
       OR NEW.module <> OLD.module
       OR NEW.code <> OLD.code
       OR NEW.version <> OLD.version
       OR NEW.method <> OLD.method
       OR NEW.source <> OLD.source
       OR NEW.effective_from <> OLD.effective_from
       OR NEW.effective_to IS DISTINCT FROM OLD.effective_to
       OR NEW.parameters <> OLD.parameters
       OR NEW.created_by <> OLD.created_by
       OR NEW.created_at <> OLD.created_at
       OR NEW.status <> 'approved' THEN
        RAISE EXCEPTION 'business methodology may only transition from draft to approved';
    END IF;

    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER business_methodologies_protected
    BEFORE UPDATE OR DELETE ON business_methodologies
    FOR EACH ROW EXECUTE FUNCTION protect_business_methodology();

CREATE TABLE fixed_assets (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL REFERENCES companies(id),
    code TEXT NOT NULL CHECK (length(trim(code)) BETWEEN 1 AND 80),
    name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 200),
    acquisition_date DATE NOT NULL,
    available_for_use_date DATE NOT NULL,
    cost NUMERIC(28, 8) NOT NULL CHECK (cost > 0),
    residual_value NUMERIC(28, 8) NOT NULL DEFAULT 0 CHECK (residual_value >= 0),
    useful_life_months INTEGER NOT NULL CHECK (useful_life_months BETWEEN 1 AND 1200),
    currency_code CHAR(3) NOT NULL,
    methodology_id UUID NOT NULL,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'disposed')),
    created_by UUID NOT NULL REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (company_id, id),
    UNIQUE (company_id, code),
    FOREIGN KEY (company_id, currency_code) REFERENCES company_currencies(company_id, currency_code),
    FOREIGN KEY (company_id, methodology_id) REFERENCES business_methodologies(company_id, id),
    CHECK (available_for_use_date >= acquisition_date),
    CHECK (residual_value <= cost)
);

CREATE TABLE asset_movements (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL,
    asset_id UUID NOT NULL,
    methodology_id UUID NOT NULL,
    movement_type TEXT NOT NULL CHECK (movement_type IN ('improvement')),
    effective_date DATE NOT NULL,
    amount NUMERIC(28, 8) NOT NULL CHECK (amount > 0),
    source_reference TEXT NOT NULL CHECK (length(trim(source_reference)) BETWEEN 1 AND 200),
    description TEXT NOT NULL CHECK (length(trim(description)) BETWEEN 1 AND 500),
    created_by UUID NOT NULL REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (company_id, id),
    FOREIGN KEY (company_id, asset_id) REFERENCES fixed_assets(company_id, id),
    FOREIGN KEY (company_id, methodology_id) REFERENCES business_methodologies(company_id, id)
);

CREATE INDEX asset_movements_effective_idx
    ON asset_movements(company_id, asset_id, effective_date, id);

CREATE TABLE asset_depreciation_runs (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL,
    asset_id UUID NOT NULL,
    methodology_id UUID NOT NULL,
    methodology_version TEXT NOT NULL,
    through_date DATE NOT NULL,
    depreciation_total NUMERIC(28, 8) NOT NULL CHECK (depreciation_total >= 0),
    source_snapshot JSONB NOT NULL CHECK (jsonb_typeof(source_snapshot) = 'object'),
    source_fingerprint BYTEA NOT NULL CHECK (octet_length(source_fingerprint) = 32),
    periods JSONB NOT NULL CHECK (jsonb_typeof(periods) = 'array'),
    generated_by UUID NOT NULL REFERENCES users(id),
    generated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (company_id, id),
    UNIQUE (company_id, asset_id, methodology_id, through_date, source_fingerprint),
    FOREIGN KEY (company_id, asset_id) REFERENCES fixed_assets(company_id, id),
    FOREIGN KEY (company_id, methodology_id) REFERENCES business_methodologies(company_id, id)
);

CREATE TABLE labor_employees (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL REFERENCES companies(id),
    employee_code TEXT NOT NULL CHECK (length(trim(employee_code)) BETWEEN 1 AND 80),
    display_name TEXT NOT NULL CHECK (length(trim(display_name)) BETWEEN 1 AND 200),
    job_title TEXT NOT NULL CHECK (length(trim(job_title)) BETWEEN 1 AND 200),
    hire_date DATE NOT NULL,
    termination_date DATE,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'inactive', 'terminated')),
    created_by UUID NOT NULL REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (company_id, id),
    UNIQUE (company_id, employee_code),
    CHECK (termination_date IS NULL OR termination_date >= hire_date)
);

CREATE TABLE labor_salary_history (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL,
    employee_id UUID NOT NULL,
    effective_from DATE NOT NULL,
    base_salary NUMERIC(28, 8) NOT NULL CHECK (base_salary >= 0),
    currency_code CHAR(3) NOT NULL,
    source_reference TEXT NOT NULL CHECK (length(trim(source_reference)) BETWEEN 1 AND 200),
    created_by UUID NOT NULL REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (company_id, id),
    UNIQUE (company_id, employee_id, effective_from),
    FOREIGN KEY (company_id, employee_id) REFERENCES labor_employees(company_id, id),
    FOREIGN KEY (company_id, currency_code) REFERENCES company_currencies(company_id, currency_code)
);

CREATE INDEX labor_salary_history_effective_idx
    ON labor_salary_history(company_id, employee_id, effective_from DESC);

CREATE TABLE labor_calculations (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL,
    employee_id UUID NOT NULL,
    calculation_type TEXT NOT NULL CHECK (length(trim(calculation_type)) BETWEEN 1 AND 80),
    methodology_id UUID NOT NULL,
    methodology_version TEXT NOT NULL,
    period_start DATE NOT NULL,
    period_end DATE NOT NULL,
    inputs JSONB NOT NULL CHECK (jsonb_typeof(inputs) = 'object'),
    result_amount NUMERIC(28, 8) NOT NULL CHECK (result_amount >= 0),
    currency_code CHAR(3) NOT NULL,
    generated_by UUID NOT NULL REFERENCES users(id),
    generated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (company_id, id),
    FOREIGN KEY (company_id, employee_id) REFERENCES labor_employees(company_id, id),
    FOREIGN KEY (company_id, methodology_id) REFERENCES business_methodologies(company_id, id),
    FOREIGN KEY (company_id, currency_code) REFERENCES company_currencies(company_id, currency_code),
    CHECK (period_end >= period_start)
);

CREATE TABLE cost_structures (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL REFERENCES companies(id),
    code TEXT NOT NULL CHECK (length(trim(code)) BETWEEN 1 AND 80),
    version TEXT NOT NULL CHECK (length(trim(version)) BETWEEN 1 AND 50),
    name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 200),
    output_unit TEXT NOT NULL CHECK (length(trim(output_unit)) BETWEEN 1 AND 50),
    methodology_id UUID NOT NULL,
    currency_code CHAR(3) NOT NULL,
    created_by UUID NOT NULL REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (company_id, id),
    UNIQUE (company_id, code, version),
    FOREIGN KEY (company_id, methodology_id) REFERENCES business_methodologies(company_id, id),
    FOREIGN KEY (company_id, currency_code) REFERENCES company_currencies(company_id, currency_code)
);

CREATE TABLE cost_structure_components (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL,
    structure_id UUID NOT NULL,
    line_number INTEGER NOT NULL CHECK (line_number BETWEEN 1 AND 200),
    code TEXT NOT NULL CHECK (length(trim(code)) BETWEEN 1 AND 80),
    description TEXT NOT NULL CHECK (length(trim(description)) BETWEEN 1 AND 200),
    component_type TEXT NOT NULL CHECK (component_type IN ('material', 'direct_labor', 'overhead')),
    quantity NUMERIC(28, 8) NOT NULL CHECK (quantity >= 0),
    unit_amount NUMERIC(28, 8) NOT NULL CHECK (unit_amount >= 0),
    allocation_basis NUMERIC(28, 8) NOT NULL CHECK (allocation_basis > 0),
    FOREIGN KEY (company_id, structure_id) REFERENCES cost_structures(company_id, id),
    UNIQUE (company_id, structure_id, line_number),
    UNIQUE (company_id, structure_id, code)
);

CREATE TABLE cost_calculation_runs (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL,
    structure_id UUID NOT NULL,
    methodology_id UUID NOT NULL,
    structure_version TEXT NOT NULL,
    methodology_version TEXT NOT NULL,
    effective_date DATE NOT NULL,
    output_quantity NUMERIC(28, 8) NOT NULL CHECK (output_quantity > 0),
    total_cost NUMERIC(28, 8) NOT NULL CHECK (total_cost >= 0),
    unit_cost NUMERIC(28, 8) NOT NULL CHECK (unit_cost >= 0),
    currency_code CHAR(3) NOT NULL,
    components JSONB NOT NULL CHECK (jsonb_typeof(components) = 'array'),
    generated_by UUID NOT NULL REFERENCES users(id),
    generated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (company_id, id),
    FOREIGN KEY (company_id, structure_id) REFERENCES cost_structures(company_id, id),
    FOREIGN KEY (company_id, methodology_id) REFERENCES business_methodologies(company_id, id),
    FOREIGN KEY (company_id, currency_code) REFERENCES company_currencies(company_id, currency_code)
);

CREATE FUNCTION protect_phase_six_snapshot() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'phase six snapshots are immutable';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER asset_depreciation_runs_immutable
    BEFORE UPDATE OR DELETE ON asset_depreciation_runs
    FOR EACH ROW EXECUTE FUNCTION protect_phase_six_snapshot();

CREATE TRIGGER fixed_assets_immutable
    BEFORE UPDATE OR DELETE ON fixed_assets
    FOR EACH ROW EXECUTE FUNCTION protect_phase_six_snapshot();

CREATE TRIGGER asset_movements_immutable
    BEFORE UPDATE OR DELETE ON asset_movements
    FOR EACH ROW EXECUTE FUNCTION protect_phase_six_snapshot();

CREATE TRIGGER labor_salary_history_immutable
    BEFORE UPDATE OR DELETE ON labor_salary_history
    FOR EACH ROW EXECUTE FUNCTION protect_phase_six_snapshot();

CREATE TRIGGER labor_calculations_immutable
    BEFORE UPDATE OR DELETE ON labor_calculations
    FOR EACH ROW EXECUTE FUNCTION protect_phase_six_snapshot();

CREATE TRIGGER cost_calculation_runs_immutable
    BEFORE UPDATE OR DELETE ON cost_calculation_runs
    FOR EACH ROW EXECUTE FUNCTION protect_phase_six_snapshot();

CREATE TRIGGER cost_structures_immutable
    BEFORE UPDATE OR DELETE ON cost_structures
    FOR EACH ROW EXECUTE FUNCTION protect_phase_six_snapshot();

CREATE TRIGGER cost_structure_components_immutable
    BEFORE UPDATE OR DELETE ON cost_structure_components
    FOR EACH ROW EXECUTE FUNCTION protect_phase_six_snapshot();