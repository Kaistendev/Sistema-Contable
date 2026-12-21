INSERT INTO permissions (code, description) VALUES
    ('company.adjustments.view', 'View fiscal adjustments and financial reexpression'),
    ('company.adjustments.manage', 'Manage adjustment methodologies and source indices'),
    ('company.adjustments.approve', 'Approve adjustment methodologies, indices, and workpapers'),
    ('company.adjustments.calculate', 'Generate fiscal adjustment and reexpression runs')
ON CONFLICT (code) DO NOTHING;

INSERT INTO role_permissions (organization_id, role_id, permission_code)
SELECT r.organization_id, r.id, 'company.adjustments.view'
FROM roles r
WHERE r.code IN ('organization_owner', 'company_admin', 'accountant', 'assistant', 'auditor')
ON CONFLICT DO NOTHING;

INSERT INTO role_permissions (organization_id, role_id, permission_code)
SELECT r.organization_id, r.id, p.code
FROM roles r
CROSS JOIN (VALUES ('company.adjustments.manage'), ('company.adjustments.calculate')) AS p(code)
WHERE r.code IN ('organization_owner', 'company_admin', 'accountant')
ON CONFLICT DO NOTHING;

INSERT INTO role_permissions (organization_id, role_id, permission_code)
SELECT r.organization_id, r.id, 'company.adjustments.approve'
FROM roles r
WHERE r.code IN ('organization_owner', 'company_admin')
ON CONFLICT DO NOTHING;

CREATE TABLE adjustment_methodologies (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL REFERENCES companies(id),
    adjustment_type TEXT NOT NULL CHECK (adjustment_type IN ('fiscal_adjustment', 'financial_reexpression')),
    code TEXT NOT NULL CHECK (length(trim(code)) BETWEEN 1 AND 80),
    version TEXT NOT NULL CHECK (length(trim(version)) BETWEEN 1 AND 50),
    method TEXT NOT NULL CHECK (method = 'indexed_amount'),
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
    UNIQUE (company_id, id, adjustment_type),
    UNIQUE (company_id, adjustment_type, code, version),
    CHECK (effective_to IS NULL OR effective_to >= effective_from),
    CHECK (COALESCE(length(trim(parameters->>'index_code')) BETWEEN 1 AND 80, FALSE)),
    CHECK (COALESCE(parameters->>'rounding' = 'exact_eight_decimal_places', FALSE)),
    CHECK (
        (status = 'draft' AND approved_by IS NULL AND approved_at IS NULL AND review_reference IS NULL)
        OR
        (status = 'approved' AND approved_by IS NOT NULL AND approved_at IS NOT NULL AND review_reference IS NOT NULL)
    )
);

CREATE INDEX adjustment_methodologies_company_type_idx
    ON adjustment_methodologies(company_id, adjustment_type, status, effective_from DESC);

CREATE FUNCTION protect_adjustment_methodology() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' OR OLD.status <> 'draft' THEN
        RAISE EXCEPTION 'approved adjustment methodologies are immutable';
    END IF;

    IF NEW.id <> OLD.id
       OR NEW.company_id <> OLD.company_id
       OR NEW.adjustment_type <> OLD.adjustment_type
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
        RAISE EXCEPTION 'adjustment methodology may only transition from draft to approved';
    END IF;

    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER adjustment_methodologies_protected
    BEFORE UPDATE OR DELETE ON adjustment_methodologies
    FOR EACH ROW EXECUTE FUNCTION protect_adjustment_methodology();

CREATE TABLE adjustment_indices (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL REFERENCES companies(id),
    index_code TEXT NOT NULL CHECK (length(trim(index_code)) BETWEEN 1 AND 80),
    index_date DATE NOT NULL,
    index_value NUMERIC(28, 8) NOT NULL CHECK (index_value > 0),
    source_reference TEXT NOT NULL CHECK (length(trim(source_reference)) BETWEEN 1 AND 200),
    source_description TEXT NOT NULL CHECK (length(trim(source_description)) BETWEEN 1 AND 500),
    status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'approved')),
    created_by UUID NOT NULL REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    approved_by UUID REFERENCES users(id),
    approved_at TIMESTAMPTZ,
    review_reference TEXT,
    UNIQUE (company_id, id),
    UNIQUE (company_id, index_code, index_date),
    CHECK (
        (status = 'draft' AND approved_by IS NULL AND approved_at IS NULL AND review_reference IS NULL)
        OR
        (status = 'approved' AND approved_by IS NOT NULL AND approved_at IS NOT NULL AND review_reference IS NOT NULL)
    )
);

CREATE INDEX adjustment_indices_company_series_idx
    ON adjustment_indices(company_id, index_code, index_date, status);

CREATE FUNCTION protect_adjustment_index() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' OR OLD.status <> 'draft' THEN
        RAISE EXCEPTION 'approved adjustment indices are immutable';
    END IF;

    IF NEW.id <> OLD.id
       OR NEW.company_id <> OLD.company_id
       OR NEW.index_code <> OLD.index_code
       OR NEW.index_date <> OLD.index_date
       OR NEW.index_value <> OLD.index_value
       OR NEW.source_reference <> OLD.source_reference
       OR NEW.source_description <> OLD.source_description
       OR NEW.created_by <> OLD.created_by
       OR NEW.created_at <> OLD.created_at
       OR NEW.status <> 'approved' THEN
        RAISE EXCEPTION 'adjustment index may only transition from draft to approved';
    END IF;

    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER adjustment_indices_protected
    BEFORE UPDATE OR DELETE ON adjustment_indices
    FOR EACH ROW EXECUTE FUNCTION protect_adjustment_index();

ALTER TABLE journal_entry_lines
    ADD CONSTRAINT journal_entry_lines_company_id_id_unique UNIQUE (company_id, id);

CREATE TABLE adjustment_runs (
    id UUID PRIMARY KEY,
    organization_id UUID NOT NULL,
    company_id UUID NOT NULL,
    adjustment_type TEXT NOT NULL CHECK (adjustment_type IN ('fiscal_adjustment', 'financial_reexpression')),
    accounting_period_id UUID NOT NULL,
    methodology_id UUID NOT NULL,
    methodology_version TEXT NOT NULL,
    methodology_code TEXT NOT NULL,
    methodology_source TEXT NOT NULL,
    methodology_review_reference TEXT NOT NULL,
    methodology_effective_from DATE NOT NULL,
    methodology_effective_to DATE,
    method TEXT NOT NULL CHECK (method = 'indexed_amount'),
    index_code TEXT NOT NULL,
    period_start DATE NOT NULL,
    period_end DATE NOT NULL,
    idempotency_key TEXT NOT NULL CHECK (length(idempotency_key) BETWEEN 1 AND 100),
    payload_hash BYTEA NOT NULL CHECK (octet_length(payload_hash) = 32),
    total_adjustment NUMERIC(28, 8) NOT NULL,
    generated_by UUID NOT NULL REFERENCES users(id),
    generated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    status TEXT NOT NULL DEFAULT 'pending_review' CHECK (status IN ('pending_review', 'reviewed')),
    reviewed_by UUID REFERENCES users(id),
    reviewed_at TIMESTAMPTZ,
    review_reference TEXT,
    FOREIGN KEY (organization_id, company_id) REFERENCES companies(organization_id, id),
    FOREIGN KEY (company_id, accounting_period_id) REFERENCES accounting_periods(company_id, id),
    FOREIGN KEY (company_id, methodology_id, adjustment_type)
        REFERENCES adjustment_methodologies(company_id, id, adjustment_type),
    UNIQUE (company_id, id),
    UNIQUE (company_id, idempotency_key),
    CHECK (period_end >= period_start),
    CHECK (
        (status = 'pending_review' AND reviewed_by IS NULL AND reviewed_at IS NULL AND review_reference IS NULL)
        OR
        (status = 'reviewed' AND reviewed_by IS NOT NULL AND reviewed_at IS NOT NULL AND review_reference IS NOT NULL)
    )
);

CREATE INDEX adjustment_runs_company_type_period_idx
    ON adjustment_runs(company_id, adjustment_type, accounting_period_id, generated_at DESC);

CREATE FUNCTION protect_adjustment_run() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'adjustment runs are immutable';
    END IF;

    IF OLD.status = 'pending_review' AND NEW.status = 'reviewed'
       AND NEW.id = OLD.id
       AND NEW.organization_id = OLD.organization_id
       AND NEW.company_id = OLD.company_id
       AND NEW.adjustment_type = OLD.adjustment_type
       AND NEW.accounting_period_id = OLD.accounting_period_id
       AND NEW.methodology_id = OLD.methodology_id
       AND NEW.methodology_version = OLD.methodology_version
       AND NEW.methodology_code = OLD.methodology_code
       AND NEW.methodology_source = OLD.methodology_source
       AND NEW.methodology_review_reference = OLD.methodology_review_reference
       AND NEW.methodology_effective_from = OLD.methodology_effective_from
       AND NEW.methodology_effective_to IS NOT DISTINCT FROM OLD.methodology_effective_to
       AND NEW.method = OLD.method
       AND NEW.index_code = OLD.index_code
       AND NEW.period_start = OLD.period_start
       AND NEW.period_end = OLD.period_end
       AND NEW.idempotency_key = OLD.idempotency_key
       AND NEW.payload_hash = OLD.payload_hash
       AND NEW.total_adjustment = OLD.total_adjustment
       AND NEW.generated_by = OLD.generated_by
       AND NEW.generated_at = OLD.generated_at
       AND NEW.reviewed_by IS NOT NULL
       AND NEW.reviewed_at IS NOT NULL
       AND NEW.review_reference IS NOT NULL THEN
        RETURN NEW;
    END IF;

    RAISE EXCEPTION 'adjustment runs are immutable except for professional review';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER adjustment_runs_protected
    BEFORE UPDATE OR DELETE ON adjustment_runs
    FOR EACH ROW EXECUTE FUNCTION protect_adjustment_run();

CREATE TABLE adjustment_workpapers (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL,
    adjustment_run_id UUID NOT NULL,
    journal_entry_line_id UUID NOT NULL,
    index_code TEXT NOT NULL,
    base_index_date DATE NOT NULL,
    target_index_date DATE NOT NULL,
    base_amount NUMERIC(28, 8) NOT NULL,
    base_index_value NUMERIC(28, 8) NOT NULL CHECK (base_index_value > 0),
    base_index_source_reference TEXT NOT NULL,
    base_index_review_reference TEXT NOT NULL,
    target_index_value NUMERIC(28, 8) NOT NULL CHECK (target_index_value > 0),
    target_index_source_reference TEXT NOT NULL,
    target_index_review_reference TEXT NOT NULL,
    indexed_amount NUMERIC(28, 8) NOT NULL,
    adjustment_amount NUMERIC(28, 8) NOT NULL,
    source_reference TEXT NOT NULL CHECK (length(trim(source_reference)) BETWEEN 1 AND 200),
    FOREIGN KEY (company_id, adjustment_run_id) REFERENCES adjustment_runs(company_id, id),
    FOREIGN KEY (company_id, journal_entry_line_id)
        REFERENCES journal_entry_lines(company_id, id),
    FOREIGN KEY (company_id, index_code, base_index_date)
        REFERENCES adjustment_indices(company_id, index_code, index_date),
    FOREIGN KEY (company_id, index_code, target_index_date)
        REFERENCES adjustment_indices(company_id, index_code, index_date),
    UNIQUE (company_id, adjustment_run_id, journal_entry_line_id)
);

CREATE INDEX adjustment_workpapers_company_run_idx
    ON adjustment_workpapers(company_id, adjustment_run_id, id);

CREATE FUNCTION protect_adjustment_workpaper() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'adjustment workpapers are immutable';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER adjustment_workpapers_protected
    BEFORE UPDATE OR DELETE ON adjustment_workpapers
    FOR EACH ROW EXECUTE FUNCTION protect_adjustment_workpaper();