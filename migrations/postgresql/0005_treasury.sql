INSERT INTO permissions (code, description) VALUES
    ('company.treasury.view', 'View treasury accounts, balances, and transactions'),
    ('company.treasury.manage', 'Manage treasury accounts and post treasury transactions')
ON CONFLICT (code) DO NOTHING;

INSERT INTO role_permissions (organization_id, role_id, permission_code)
SELECT r.organization_id, r.id, p.code
FROM roles r
CROSS JOIN permissions p
WHERE r.code IN ('organization_owner', 'company_admin', 'accountant')
  AND p.code IN ('company.treasury.view', 'company.treasury.manage')
ON CONFLICT DO NOTHING;

INSERT INTO role_permissions (organization_id, role_id, permission_code)
SELECT r.organization_id, r.id, p.code
FROM roles r
CROSS JOIN permissions p
WHERE r.code IN ('assistant', 'auditor')
  AND p.code = 'company.treasury.view'
ON CONFLICT DO NOTHING;

CREATE TABLE treasury_accounts (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL,
    name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 200),
    account_type TEXT NOT NULL CHECK (account_type IN ('bank', 'cash')),
    currency_code CHAR(3) NOT NULL,
    chart_account_id UUID NOT NULL,
    bank_name TEXT,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'inactive')),
    created_by UUID NOT NULL REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (company_id, id),
    UNIQUE (company_id, chart_account_id),
    FOREIGN KEY (company_id, currency_code) REFERENCES company_currencies(company_id, currency_code),
    FOREIGN KEY (company_id, chart_account_id) REFERENCES chart_accounts(company_id, id),
    CHECK (account_type = 'bank' OR bank_name IS NULL)
);

CREATE INDEX treasury_accounts_company_status_idx
    ON treasury_accounts(company_id, status, name);

CREATE TABLE treasury_transactions (
    id UUID PRIMARY KEY,
    organization_id UUID NOT NULL,
    company_id UUID NOT NULL,
    transaction_type TEXT NOT NULL CHECK (transaction_type IN ('receipt', 'payment', 'transfer')),
    accounting_period_id UUID NOT NULL,
    transaction_date DATE NOT NULL,
    treasury_account_id UUID NOT NULL,
    destination_account_id UUID,
    third_party_id UUID,
    currency_code CHAR(3) NOT NULL CHECK (currency_code ~ '^[A-Z]{3}$'),
    exchange_rate NUMERIC(28, 8) NOT NULL CHECK (exchange_rate > 0),
    amount NUMERIC(28, 8) NOT NULL CHECK (amount > 0),
    functional_amount NUMERIC(28, 8) NOT NULL CHECK (functional_amount > 0),
    reference TEXT CHECK (reference IS NULL OR length(trim(reference)) BETWEEN 1 AND 100),
    description TEXT NOT NULL CHECK (length(trim(description)) BETWEEN 1 AND 500),
    idempotency_key TEXT NOT NULL CHECK (length(trim(idempotency_key)) BETWEEN 1 AND 100),
    payload_hash BYTEA NOT NULL CHECK (octet_length(payload_hash) = 32),
    created_by UUID NOT NULL REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (company_id, id),
    UNIQUE (company_id, idempotency_key),
    FOREIGN KEY (organization_id, company_id) REFERENCES companies(organization_id, id),
    FOREIGN KEY (company_id, accounting_period_id) REFERENCES accounting_periods(company_id, id),
    FOREIGN KEY (company_id, treasury_account_id) REFERENCES treasury_accounts(company_id, id),
    FOREIGN KEY (company_id, destination_account_id) REFERENCES treasury_accounts(company_id, id),
    FOREIGN KEY (company_id, third_party_id) REFERENCES third_parties(company_id, id),
    CHECK ((transaction_type = 'transfer') = (destination_account_id IS NOT NULL)),
    CHECK (destination_account_id IS NULL OR destination_account_id <> treasury_account_id),
    CHECK ((transaction_type = 'transfer') = (third_party_id IS NULL))
);

CREATE INDEX treasury_transactions_company_date_idx
    ON treasury_transactions(company_id, transaction_date, id);
CREATE INDEX treasury_transactions_account_date_idx
    ON treasury_transactions(company_id, treasury_account_id, transaction_date, id);

CREATE TABLE treasury_transaction_applications (
    company_id UUID NOT NULL,
    transaction_id UUID NOT NULL,
    document_id UUID NOT NULL,
    amount NUMERIC(28, 8) NOT NULL CHECK (amount > 0),
    functional_amount NUMERIC(28, 8) NOT NULL CHECK (functional_amount > 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (company_id, transaction_id, document_id),
    FOREIGN KEY (company_id, transaction_id) REFERENCES treasury_transactions(company_id, id),
    FOREIGN KEY (company_id, document_id) REFERENCES commercial_documents(company_id, id)
);

CREATE INDEX treasury_applications_document_idx
    ON treasury_transaction_applications(company_id, document_id, transaction_id);

ALTER TABLE journal_entries
    ADD COLUMN source_treasury_transaction_id UUID;

ALTER TABLE journal_entries
    ADD CONSTRAINT journal_entries_source_treasury_transaction_fk
    FOREIGN KEY (company_id, source_treasury_transaction_id)
    REFERENCES treasury_transactions(company_id, id);

ALTER TABLE journal_entries
    ADD CONSTRAINT journal_entries_single_source_check
    CHECK (source_document_id IS NULL OR source_treasury_transaction_id IS NULL);

CREATE UNIQUE INDEX one_journal_entry_per_treasury_transaction
    ON journal_entries(company_id, source_treasury_transaction_id)
    WHERE source_treasury_transaction_id IS NOT NULL;

CREATE FUNCTION protect_journal_treasury_source() RETURNS trigger AS $$
BEGIN
    IF NEW.source_treasury_transaction_id IS DISTINCT FROM OLD.source_treasury_transaction_id THEN
        RAISE EXCEPTION 'journal entry treasury source is immutable';
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER journal_entries_treasury_source_protected
    BEFORE UPDATE OF source_treasury_transaction_id ON journal_entries
    FOR EACH ROW EXECUTE FUNCTION protect_journal_treasury_source();

CREATE FUNCTION protect_treasury_transaction() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'treasury transactions are immutable';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER treasury_transactions_immutable
    BEFORE UPDATE OR DELETE ON treasury_transactions
    FOR EACH ROW EXECUTE FUNCTION protect_treasury_transaction();

CREATE FUNCTION protect_treasury_application() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'treasury applications are immutable';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER treasury_applications_immutable
    BEFORE UPDATE OR DELETE ON treasury_transaction_applications
    FOR EACH ROW EXECUTE FUNCTION protect_treasury_application();