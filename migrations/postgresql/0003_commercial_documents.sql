INSERT INTO permissions (code, description) VALUES
    ('company.commercial_documents.view', 'View commercial documents and purchase/sales books'),
    ('company.commercial_documents.manage', 'Create and submit commercial documents'),
    ('company.commercial_documents.approve', 'Approve commercial documents'),
    ('company.tax_rules.view', 'View tax rules'),
    ('company.tax_rules.manage', 'Create tax rules'),
    ('company.tax_rules.approve', 'Approve tax rules')
ON CONFLICT (code) DO NOTHING;

INSERT INTO role_permissions (organization_id, role_id, permission_code)
SELECT r.organization_id, r.id, p.code
FROM roles r
CROSS JOIN permissions p
WHERE r.code IN ('organization_owner', 'company_admin')
  AND p.code IN (
      'company.commercial_documents.view',
      'company.commercial_documents.manage',
      'company.commercial_documents.approve',
      'company.tax_rules.view',
      'company.tax_rules.manage',
      'company.tax_rules.approve'
  )
ON CONFLICT DO NOTHING;

INSERT INTO role_permissions (organization_id, role_id, permission_code)
SELECT r.organization_id, r.id, p.code
FROM roles r
CROSS JOIN permissions p
WHERE r.code = 'accountant'
  AND p.code IN (
      'company.commercial_documents.view',
      'company.commercial_documents.manage',
      'company.tax_rules.view',
      'company.tax_rules.manage'
  )
ON CONFLICT DO NOTHING;

INSERT INTO role_permissions (organization_id, role_id, permission_code)
SELECT r.organization_id, r.id, p.code
FROM roles r
CROSS JOIN permissions p
WHERE r.code IN ('assistant', 'auditor')
  AND p.code IN ('company.commercial_documents.view', 'company.tax_rules.view')
ON CONFLICT DO NOTHING;

CREATE TABLE third_parties (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL REFERENCES companies(id),
    identification_type TEXT NOT NULL CHECK (length(trim(identification_type)) BETWEEN 1 AND 30),
    identification_number TEXT NOT NULL CHECK (length(trim(identification_number)) BETWEEN 1 AND 50),
    display_name TEXT NOT NULL CHECK (length(trim(display_name)) BETWEEN 1 AND 200),
    email TEXT,
    phone TEXT,
    address TEXT,
    payment_terms_days INTEGER NOT NULL DEFAULT 0 CHECK (payment_terms_days BETWEEN 0 AND 3650),
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'inactive')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (company_id, id),
    UNIQUE (company_id, identification_type, identification_number)
);

CREATE TABLE third_party_roles (
    company_id UUID NOT NULL,
    third_party_id UUID NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('customer', 'supplier')),
    PRIMARY KEY (company_id, third_party_id, role),
    FOREIGN KEY (company_id, third_party_id) REFERENCES third_parties(company_id, id)
);

CREATE INDEX third_parties_company_name_idx ON third_parties(company_id, display_name);

CREATE TABLE tax_rules (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL REFERENCES companies(id),
    code TEXT NOT NULL CHECK (length(trim(code)) BETWEEN 1 AND 50),
    version INTEGER NOT NULL CHECK (version > 0),
    name TEXT NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 200),
    rule_type TEXT NOT NULL CHECK (rule_type IN ('tax', 'retention')),
    operation_type TEXT NOT NULL CHECK (operation_type IN ('purchase', 'sale', 'both')),
    rate NUMERIC(18, 8) NOT NULL CHECK (rate >= 0 AND rate <= 100),
    effective_from DATE NOT NULL,
    effective_to DATE,
    source_reference TEXT NOT NULL CHECK (length(trim(source_reference)) BETWEEN 1 AND 1000),
    source_version TEXT NOT NULL CHECK (length(trim(source_version)) BETWEEN 1 AND 100),
    published_on DATE,
    liability_account_id UUID,
    recoverable_account_id UUID,
    status TEXT NOT NULL DEFAULT 'pending_approval'
        CHECK (status IN ('pending_approval', 'approved', 'rejected')),
    approval_note TEXT,
    approved_by UUID REFERENCES users(id),
    approved_at TIMESTAMPTZ,
    created_by UUID NOT NULL REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (company_id, id),
    UNIQUE (company_id, code, version),
    FOREIGN KEY (company_id, liability_account_id) REFERENCES chart_accounts(company_id, id),
    FOREIGN KEY (company_id, recoverable_account_id) REFERENCES chart_accounts(company_id, id),
    CHECK (effective_to IS NULL OR effective_to >= effective_from),
    CHECK ((status = 'approved') = (approved_at IS NOT NULL)),
    CHECK ((approved_at IS NULL) = (approved_by IS NULL)),
    CHECK (status <> 'approved' OR length(trim(coalesce(approval_note, ''))) > 0),
    CHECK (liability_account_id IS NULL OR recoverable_account_id IS NULL OR liability_account_id <> recoverable_account_id)
);

CREATE INDEX tax_rules_company_effective_idx
    ON tax_rules(company_id, code, effective_from, effective_to, status);

CREATE TABLE commercial_document_sequences (
    company_id UUID NOT NULL REFERENCES companies(id),
    document_type TEXT NOT NULL CHECK (document_type IN (
        'purchase_invoice', 'sales_invoice', 'purchase_credit_note', 'sales_credit_note',
        'purchase_debit_note', 'sales_debit_note'
    )),
    sequence_year INTEGER NOT NULL CHECK (sequence_year BETWEEN 1900 AND 9999),
    next_value BIGINT NOT NULL DEFAULT 1 CHECK (next_value > 0),
    PRIMARY KEY (company_id, document_type, sequence_year)
);

CREATE TABLE commercial_documents (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL REFERENCES companies(id),
    third_party_id UUID NOT NULL,
    control_account_id UUID NOT NULL,
    accounting_period_id UUID NOT NULL,
    document_type TEXT NOT NULL CHECK (document_type IN (
        'purchase_invoice', 'sales_invoice', 'purchase_credit_note', 'sales_credit_note',
        'purchase_debit_note', 'sales_debit_note'
    )),
    sequence_number BIGINT NOT NULL CHECK (sequence_number > 0),
    document_number TEXT NOT NULL CHECK (length(trim(document_number)) BETWEEN 1 AND 100),
    related_document_id UUID,
    idempotency_key TEXT NOT NULL CHECK (length(trim(idempotency_key)) BETWEEN 1 AND 100),
    payload_hash BYTEA NOT NULL CHECK (octet_length(payload_hash) = 32),
    issued_on DATE NOT NULL,
    received_on DATE,
    due_on DATE,
    accounting_date DATE NOT NULL,
    currency_code CHAR(3) NOT NULL CHECK (currency_code ~ '^[A-Z]{3}$'),
    exchange_rate NUMERIC(28, 8) NOT NULL DEFAULT 1 CHECK (exchange_rate > 0),
    description TEXT NOT NULL CHECK (length(trim(description)) BETWEEN 1 AND 500),
    subtotal NUMERIC(28, 8) NOT NULL CHECK (subtotal >= 0),
    tax_total NUMERIC(28, 8) NOT NULL CHECK (tax_total >= 0),
    withholding_total NUMERIC(28, 8) NOT NULL DEFAULT 0 CHECK (withholding_total >= 0),
    total NUMERIC(28, 8) NOT NULL CHECK (total >= 0),
    tax_details JSONB NOT NULL DEFAULT '[]'::jsonb CHECK (jsonb_typeof(tax_details) = 'array'),
    status TEXT NOT NULL DEFAULT 'draft'
        CHECK (status IN ('draft', 'pending_approval', 'approved', 'posted', 'void', 'reversed')),
    journal_entry_id UUID,
    posting_idempotency_key TEXT,
    created_by UUID NOT NULL REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    submitted_by UUID REFERENCES users(id),
    submitted_at TIMESTAMPTZ,
    approved_by UUID REFERENCES users(id),
    approved_at TIMESTAMPTZ,
    posted_at TIMESTAMPTZ,
    UNIQUE (company_id, id),
    UNIQUE (company_id, idempotency_key),
    UNIQUE (company_id, document_type, document_number),
    UNIQUE (company_id, document_type, sequence_number),
    FOREIGN KEY (company_id, third_party_id) REFERENCES third_parties(company_id, id),
    FOREIGN KEY (company_id, control_account_id) REFERENCES chart_accounts(company_id, id),
    FOREIGN KEY (company_id, accounting_period_id) REFERENCES accounting_periods(company_id, id),
    FOREIGN KEY (company_id, related_document_id) REFERENCES commercial_documents(company_id, id),
    CHECK ((document_type IN ('purchase_credit_note', 'sales_credit_note', 'purchase_debit_note', 'sales_debit_note')) = (related_document_id IS NOT NULL)),
    CHECK (total = subtotal + tax_total - withholding_total),
    CHECK ((status IN ('pending_approval', 'approved', 'posted')) = (submitted_at IS NOT NULL)),
    CHECK ((submitted_at IS NULL) = (submitted_by IS NULL)),
    CHECK ((status IN ('approved', 'posted')) = (approved_at IS NOT NULL)),
    CHECK ((approved_at IS NULL) = (approved_by IS NULL)),
    CHECK ((status = 'posted') = (posted_at IS NOT NULL))
);

CREATE INDEX commercial_documents_company_date_idx
    ON commercial_documents(company_id, accounting_date, document_type, status);
CREATE INDEX commercial_documents_third_party_idx
    ON commercial_documents(company_id, third_party_id, accounting_date);

CREATE TABLE commercial_document_lines (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL,
    document_id UUID NOT NULL,
    line_number INTEGER NOT NULL CHECK (line_number BETWEEN 1 AND 200),
    description TEXT NOT NULL CHECK (length(trim(description)) BETWEEN 1 AND 500),
    quantity NUMERIC(28, 8) NOT NULL CHECK (quantity > 0),
    unit_price NUMERIC(28, 8) NOT NULL CHECK (unit_price >= 0),
    discount NUMERIC(28, 8) NOT NULL DEFAULT 0 CHECK (discount >= 0),
    net_amount NUMERIC(28, 8) NOT NULL CHECK (net_amount >= 0),
    tax_amount NUMERIC(28, 8) NOT NULL DEFAULT 0 CHECK (tax_amount >= 0),
    account_id UUID NOT NULL,
    tax_rule_id UUID,
    tax_rule_version INTEGER,
    tax_rule_type TEXT CHECK (tax_rule_type IS NULL OR tax_rule_type IN ('tax', 'retention')),
    tax_rate NUMERIC(18, 8),
    withholding_amount NUMERIC(28, 8) NOT NULL DEFAULT 0 CHECK (withholding_amount >= 0),
    tax_source_reference TEXT,
    tax_source_version TEXT,
    FOREIGN KEY (company_id, document_id) REFERENCES commercial_documents(company_id, id),
    FOREIGN KEY (company_id, account_id) REFERENCES chart_accounts(company_id, id),
    FOREIGN KEY (company_id, tax_rule_id) REFERENCES tax_rules(company_id, id),
    UNIQUE (company_id, document_id, line_number),
    CHECK (discount <= quantity * unit_price),
    CHECK ((tax_rule_id IS NULL) = (tax_rule_version IS NULL)),
    CHECK ((tax_rule_id IS NULL) = (tax_rule_type IS NULL)),
    CHECK ((tax_rule_id IS NULL) = (tax_rate IS NULL)),
    CHECK ((tax_rule_id IS NULL) = (tax_source_reference IS NULL)),
    CHECK ((tax_rule_id IS NULL) = (tax_source_version IS NULL))
);

CREATE TABLE commercial_document_balances (
    company_id UUID NOT NULL,
    document_id UUID NOT NULL,
    direction TEXT NOT NULL CHECK (direction IN ('receivable', 'payable')),
    original_amount NUMERIC(28, 8) NOT NULL CHECK (original_amount >= 0),
    balance NUMERIC(28, 8) NOT NULL CHECK (balance >= 0 AND balance <= original_amount),
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'partial', 'settled', 'void')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (company_id, document_id),
    FOREIGN KEY (company_id, document_id) REFERENCES commercial_documents(company_id, id)
);

ALTER TABLE journal_entries
    ADD COLUMN source_document_id UUID;

ALTER TABLE journal_entries
    ADD CONSTRAINT journal_entries_source_document_fk
    FOREIGN KEY (company_id, source_document_id) REFERENCES commercial_documents(company_id, id);

ALTER TABLE commercial_documents
    ADD CONSTRAINT commercial_documents_journal_entry_fk
    FOREIGN KEY (company_id, journal_entry_id) REFERENCES journal_entries(company_id, id);

CREATE UNIQUE INDEX one_journal_entry_per_source_document
    ON journal_entries(company_id, source_document_id) WHERE source_document_id IS NOT NULL;

CREATE FUNCTION protect_tax_rule() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'tax rules cannot be deleted';
    END IF;
    IF OLD.status = 'pending_approval' AND NEW.status IN ('pending_approval', 'approved', 'rejected')
       AND NEW.id = OLD.id
       AND NEW.company_id = OLD.company_id
       AND NEW.code = OLD.code
       AND NEW.version = OLD.version
       AND NEW.name = OLD.name
       AND NEW.rule_type = OLD.rule_type
       AND NEW.operation_type = OLD.operation_type
       AND NEW.rate = OLD.rate
       AND NEW.effective_from = OLD.effective_from
       AND NEW.effective_to IS NOT DISTINCT FROM OLD.effective_to
       AND NEW.source_reference = OLD.source_reference
       AND NEW.source_version = OLD.source_version
       AND NEW.published_on IS NOT DISTINCT FROM OLD.published_on
       AND NEW.liability_account_id IS NOT DISTINCT FROM OLD.liability_account_id
       AND NEW.recoverable_account_id IS NOT DISTINCT FROM OLD.recoverable_account_id
       AND NEW.created_by = OLD.created_by
       AND NEW.created_at = OLD.created_at THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'approved tax rules are immutable; create a new version';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER tax_rules_protected
    BEFORE UPDATE OR DELETE ON tax_rules
    FOR EACH ROW EXECUTE FUNCTION protect_tax_rule();

CREATE FUNCTION protect_commercial_document() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'commercial documents cannot be deleted';
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.status <> 'draft' THEN
            RAISE EXCEPTION 'commercial documents must be created as drafts';
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.status = 'draft' AND NEW.status IN ('draft', 'pending_approval')
       AND NEW.id = OLD.id
       AND NEW.company_id = OLD.company_id
       AND NEW.third_party_id = OLD.third_party_id
       AND NEW.control_account_id = OLD.control_account_id
       AND NEW.accounting_period_id = OLD.accounting_period_id
       AND NEW.document_type = OLD.document_type
       AND NEW.sequence_number = OLD.sequence_number
       AND NEW.document_number = OLD.document_number
       AND NEW.related_document_id IS NOT DISTINCT FROM OLD.related_document_id
       AND NEW.idempotency_key = OLD.idempotency_key
       AND NEW.payload_hash = OLD.payload_hash
       AND NEW.issued_on = OLD.issued_on
       AND NEW.received_on IS NOT DISTINCT FROM OLD.received_on
       AND NEW.due_on IS NOT DISTINCT FROM OLD.due_on
       AND NEW.accounting_date = OLD.accounting_date
       AND NEW.currency_code = OLD.currency_code
       AND NEW.exchange_rate = OLD.exchange_rate
       AND NEW.description = OLD.description
       AND NEW.subtotal = OLD.subtotal
       AND NEW.tax_total = OLD.tax_total
       AND NEW.withholding_total = OLD.withholding_total
       AND NEW.total = OLD.total
       AND NEW.tax_details = OLD.tax_details
       AND NEW.created_by = OLD.created_by
       AND NEW.created_at = OLD.created_at
       AND NEW.approved_by IS NULL AND NEW.approved_at IS NULL
       AND NEW.posted_at IS NULL AND NEW.journal_entry_id IS NULL
       AND NEW.posting_idempotency_key IS NULL
       AND ((NEW.status = 'draft' AND NEW.submitted_by IS NULL AND NEW.submitted_at IS NULL)
            OR (NEW.status = 'pending_approval' AND NEW.submitted_by IS NOT NULL AND NEW.submitted_at IS NOT NULL)) THEN
        RETURN NEW;
    END IF;
    IF OLD.status = 'pending_approval' AND NEW.status IN ('pending_approval', 'approved')
       AND NEW.id = OLD.id
       AND NEW.company_id = OLD.company_id
       AND NEW.third_party_id = OLD.third_party_id
       AND NEW.control_account_id = OLD.control_account_id
       AND NEW.accounting_period_id = OLD.accounting_period_id
       AND NEW.document_type = OLD.document_type
       AND NEW.sequence_number = OLD.sequence_number
       AND NEW.document_number = OLD.document_number
       AND NEW.related_document_id IS NOT DISTINCT FROM OLD.related_document_id
       AND NEW.idempotency_key = OLD.idempotency_key
       AND NEW.payload_hash = OLD.payload_hash
       AND NEW.issued_on = OLD.issued_on
       AND NEW.received_on IS NOT DISTINCT FROM OLD.received_on
       AND NEW.due_on IS NOT DISTINCT FROM OLD.due_on
       AND NEW.accounting_date = OLD.accounting_date
       AND NEW.currency_code = OLD.currency_code
       AND NEW.exchange_rate = OLD.exchange_rate
       AND NEW.description = OLD.description
       AND NEW.subtotal = OLD.subtotal
       AND NEW.tax_total = OLD.tax_total
       AND NEW.withholding_total = OLD.withholding_total
       AND NEW.total = OLD.total
       AND NEW.tax_details = OLD.tax_details
       AND NEW.created_by = OLD.created_by
       AND NEW.created_at = OLD.created_at
       AND NEW.submitted_by = OLD.submitted_by AND NEW.submitted_at = OLD.submitted_at
       AND NEW.posted_at IS NULL AND NEW.journal_entry_id IS NULL
       AND NEW.posting_idempotency_key IS NULL
       AND ((NEW.status = 'pending_approval' AND NEW.approved_by IS NULL AND NEW.approved_at IS NULL)
            OR (NEW.status = 'approved' AND NEW.approved_by IS NOT NULL AND NEW.approved_at IS NOT NULL)) THEN
        RETURN NEW;
    END IF;
    IF OLD.status = 'approved' AND NEW.status = 'posted'
       AND NEW.id = OLD.id
       AND NEW.company_id = OLD.company_id
       AND NEW.third_party_id = OLD.third_party_id
       AND NEW.control_account_id = OLD.control_account_id
       AND NEW.accounting_period_id = OLD.accounting_period_id
       AND NEW.document_type = OLD.document_type
       AND NEW.sequence_number = OLD.sequence_number
       AND NEW.document_number = OLD.document_number
       AND NEW.related_document_id IS NOT DISTINCT FROM OLD.related_document_id
       AND NEW.idempotency_key = OLD.idempotency_key
       AND NEW.payload_hash = OLD.payload_hash
       AND NEW.issued_on = OLD.issued_on
       AND NEW.received_on IS NOT DISTINCT FROM OLD.received_on
       AND NEW.due_on IS NOT DISTINCT FROM OLD.due_on
       AND NEW.accounting_date = OLD.accounting_date
       AND NEW.currency_code = OLD.currency_code
       AND NEW.exchange_rate = OLD.exchange_rate
       AND NEW.description = OLD.description
       AND NEW.subtotal = OLD.subtotal
       AND NEW.tax_total = OLD.tax_total
       AND NEW.withholding_total = OLD.withholding_total
       AND NEW.total = OLD.total
       AND NEW.tax_details = OLD.tax_details
       AND NEW.created_by = OLD.created_by
       AND NEW.created_at = OLD.created_at
       AND NEW.submitted_by = OLD.submitted_by AND NEW.submitted_at = OLD.submitted_at
       AND NEW.approved_by = OLD.approved_by AND NEW.approved_at = OLD.approved_at
       AND NEW.journal_entry_id IS NOT NULL AND NEW.posted_at IS NOT NULL
       AND length(trim(coalesce(NEW.posting_idempotency_key, ''))) BETWEEN 1 AND 100 THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'commercial documents are immutable outside their workflow';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER commercial_documents_protected
    BEFORE INSERT OR UPDATE OR DELETE ON commercial_documents
    FOR EACH ROW EXECUTE FUNCTION protect_commercial_document();

CREATE FUNCTION protect_commercial_document_lines() RETURNS trigger AS $$
DECLARE
    target_company_id UUID;
    target_document_id UUID;
    target_status TEXT;
BEGIN
    IF TG_OP IN ('DELETE', 'UPDATE') THEN
        target_company_id := OLD.company_id;
        target_document_id := OLD.document_id;
        SELECT status INTO target_status FROM commercial_documents
        WHERE company_id = target_company_id AND id = target_document_id FOR UPDATE;
        IF target_status IS DISTINCT FROM 'draft' THEN
            RAISE EXCEPTION 'commercial document lines are immutable after submission';
        END IF;
    END IF;
    IF TG_OP IN ('INSERT', 'UPDATE') THEN
        SELECT status INTO target_status FROM commercial_documents
        WHERE company_id = NEW.company_id AND id = NEW.document_id FOR UPDATE;
        IF target_status IS DISTINCT FROM 'draft' THEN
            RAISE EXCEPTION 'commercial document lines can only be changed on drafts';
        END IF;
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER commercial_document_lines_protected
    BEFORE INSERT OR UPDATE OR DELETE ON commercial_document_lines
    FOR EACH ROW EXECUTE FUNCTION protect_commercial_document_lines();