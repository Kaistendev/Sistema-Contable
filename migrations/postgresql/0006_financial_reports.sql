INSERT INTO permissions (code, description) VALUES
    ('company.reports.view', 'Generate, export, and review financial reports')
ON CONFLICT (code) DO NOTHING;

INSERT INTO role_permissions (organization_id, role_id, permission_code)
SELECT r.organization_id, r.id, p.code
FROM roles r
CROSS JOIN permissions p
WHERE r.code IN ('organization_owner', 'company_admin', 'accountant', 'assistant', 'auditor')
  AND p.code = 'company.reports.view'
ON CONFLICT DO NOTHING;

CREATE TABLE financial_report_runs (
    id UUID PRIMARY KEY,
    organization_id UUID NOT NULL,
    company_id UUID NOT NULL,
    report_type TEXT NOT NULL CHECK (report_type IN ('income_statement', 'balance_sheet')),
    parameters JSONB NOT NULL CHECK (jsonb_typeof(parameters) = 'object'),
    report_version TEXT NOT NULL CHECK (length(trim(report_version)) BETWEEN 1 AND 50),
    currency_code CHAR(3),
    generated_by UUID NOT NULL REFERENCES users(id),
    generated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    results JSONB NOT NULL CHECK (jsonb_typeof(results) = 'object'),
    UNIQUE (company_id, id),
    FOREIGN KEY (organization_id, company_id) REFERENCES companies(organization_id, id),
    FOREIGN KEY (company_id, currency_code) REFERENCES company_currencies(company_id, currency_code)
);

CREATE INDEX financial_report_runs_company_generated_idx
    ON financial_report_runs(company_id, generated_at DESC, id);

CREATE TABLE financial_report_sources (
    company_id UUID NOT NULL,
    report_id UUID NOT NULL,
    line_code TEXT NOT NULL,
    account_id UUID,
    journal_entry_id UUID NOT NULL,
    source_document_id UUID,
    source_treasury_transaction_id UUID,
    PRIMARY KEY (company_id, report_id, line_code, journal_entry_id),
    FOREIGN KEY (company_id, report_id) REFERENCES financial_report_runs(company_id, id),
    FOREIGN KEY (company_id, account_id) REFERENCES chart_accounts(company_id, id),
    FOREIGN KEY (company_id, journal_entry_id) REFERENCES journal_entries(company_id, id),
    FOREIGN KEY (company_id, source_document_id) REFERENCES commercial_documents(company_id, id),
    FOREIGN KEY (company_id, source_treasury_transaction_id) REFERENCES treasury_transactions(company_id, id),
    CHECK (source_document_id IS NULL OR source_treasury_transaction_id IS NULL)
);

CREATE INDEX financial_report_sources_journal_idx
    ON financial_report_sources(company_id, journal_entry_id, report_id);

CREATE FUNCTION protect_financial_report_run() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'financial report runs are immutable';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER financial_report_runs_immutable
    BEFORE UPDATE OR DELETE ON financial_report_runs
    FOR EACH ROW EXECUTE FUNCTION protect_financial_report_run();

CREATE FUNCTION protect_financial_report_source() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'financial report sources are immutable';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER financial_report_sources_immutable
    BEFORE UPDATE OR DELETE ON financial_report_sources
    FOR EACH ROW EXECUTE FUNCTION protect_financial_report_source();