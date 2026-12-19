INSERT INTO permissions (code, description) VALUES
    ('company.journal_entries.view', 'View journal entries and accounting books'),
    ('company.journal_entries.manage', 'Create, post, and reverse journal entries')
ON CONFLICT (code) DO NOTHING;

INSERT INTO role_permissions (organization_id, role_id, permission_code)
SELECT r.organization_id, r.id, p.code
FROM roles r
JOIN permissions p ON p.code = 'company.journal_entries.view'
WHERE r.code IN ('organization_owner', 'company_admin', 'accountant', 'assistant', 'auditor')
ON CONFLICT DO NOTHING;

INSERT INTO role_permissions (organization_id, role_id, permission_code)
SELECT r.organization_id, r.id, p.code
FROM roles r
JOIN permissions p ON p.code = 'company.journal_entries.manage'
WHERE r.code IN ('organization_owner', 'company_admin', 'accountant')
ON CONFLICT DO NOTHING;

CREATE TABLE journal_entries (
    id UUID PRIMARY KEY,
    organization_id UUID NOT NULL,
    company_id UUID NOT NULL,
    accounting_period_id UUID NOT NULL,
    entry_date DATE NOT NULL,
    reference TEXT,
    description TEXT NOT NULL CHECK (length(trim(description)) BETWEEN 1 AND 500),
    status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'posted', 'reversed')),
    idempotency_key TEXT NOT NULL CHECK (length(idempotency_key) BETWEEN 1 AND 100),
    payload_hash BYTEA NOT NULL CHECK (octet_length(payload_hash) = 32),
    reversal_of UUID,
    created_by UUID NOT NULL REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    posted_by UUID REFERENCES users(id),
    posted_at TIMESTAMPTZ,
    reversed_by UUID REFERENCES users(id),
    reversed_at TIMESTAMPTZ,
    FOREIGN KEY (organization_id, company_id) REFERENCES companies(organization_id, id),
    FOREIGN KEY (company_id, accounting_period_id) REFERENCES accounting_periods(company_id, id),
    FOREIGN KEY (company_id, reversal_of) REFERENCES journal_entries(company_id, id),
    UNIQUE (company_id, id),
    UNIQUE (company_id, idempotency_key),
    CHECK ((status = 'draft') = (posted_at IS NULL)),
    CHECK ((posted_at IS NULL) = (posted_by IS NULL)),
    CHECK ((status = 'reversed') = (reversed_at IS NOT NULL)),
    CHECK ((reversed_at IS NULL) = (reversed_by IS NULL)),
    CHECK (reversal_of IS NULL OR reversal_of <> id)
);

CREATE UNIQUE INDEX one_reversal_per_journal_entry
    ON journal_entries(company_id, reversal_of) WHERE reversal_of IS NOT NULL;
CREATE INDEX journal_entries_company_date_idx
    ON journal_entries(company_id, entry_date, id) WHERE status IN ('posted', 'reversed');
CREATE INDEX journal_entries_period_status_idx
    ON journal_entries(company_id, accounting_period_id, status);

CREATE TABLE journal_entry_lines (
    id UUID PRIMARY KEY,
    company_id UUID NOT NULL,
    journal_entry_id UUID NOT NULL,
    account_id UUID NOT NULL,
    line_number INTEGER NOT NULL CHECK (line_number BETWEEN 1 AND 200),
    description TEXT CHECK (description IS NULL OR length(trim(description)) BETWEEN 1 AND 500),
    debit NUMERIC(28, 8) NOT NULL DEFAULT 0,
    credit NUMERIC(28, 8) NOT NULL DEFAULT 0,
    FOREIGN KEY (company_id, journal_entry_id) REFERENCES journal_entries(company_id, id),
    FOREIGN KEY (company_id, account_id) REFERENCES chart_accounts(company_id, id),
    UNIQUE (company_id, journal_entry_id, line_number),
    CHECK ((debit > 0 AND credit = 0) OR (credit > 0 AND debit = 0))
);

CREATE INDEX journal_entry_lines_account_idx
    ON journal_entry_lines(company_id, account_id, journal_entry_id);

CREATE FUNCTION protect_journal_entry() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'journal entries cannot be deleted';
    END IF;

    IF TG_OP = 'INSERT' THEN
        IF NEW.status <> 'draft' THEN
            RAISE EXCEPTION 'journal entries must be created as drafts';
        END IF;
        RETURN NEW;
    END IF;

    IF OLD.status = 'draft' AND NEW.status IN ('draft', 'posted')
       AND NEW.id = OLD.id
       AND NEW.organization_id = OLD.organization_id
       AND NEW.company_id = OLD.company_id
       AND NEW.accounting_period_id = OLD.accounting_period_id
       AND NEW.entry_date = OLD.entry_date
       AND NEW.reference IS NOT DISTINCT FROM OLD.reference
       AND NEW.description = OLD.description
       AND NEW.idempotency_key = OLD.idempotency_key
       AND NEW.payload_hash = OLD.payload_hash
       AND NEW.reversal_of IS NOT DISTINCT FROM OLD.reversal_of
       AND NEW.created_by = OLD.created_by
       AND NEW.created_at = OLD.created_at
       AND NEW.reversed_by IS NULL
       AND NEW.reversed_at IS NULL
       AND ((NEW.status = 'draft' AND NEW.posted_by IS NULL AND NEW.posted_at IS NULL)
            OR (NEW.status = 'posted' AND NEW.posted_by IS NOT NULL AND NEW.posted_at IS NOT NULL)) THEN
        IF NEW.status = 'posted' AND (
            SELECT count(*) < 2 OR coalesce(sum(debit), 0) <> coalesce(sum(credit), 0)
            FROM journal_entry_lines
            WHERE company_id = NEW.company_id AND journal_entry_id = NEW.id
        ) THEN
            RAISE EXCEPTION 'journal entry must have at least two balanced lines';
        END IF;
        RETURN NEW;
    END IF;

    IF OLD.status = 'posted' AND NEW.status = 'reversed'
       AND NEW.id = OLD.id
       AND NEW.organization_id = OLD.organization_id
       AND NEW.company_id = OLD.company_id
       AND NEW.accounting_period_id = OLD.accounting_period_id
       AND NEW.entry_date = OLD.entry_date
       AND NEW.reference IS NOT DISTINCT FROM OLD.reference
       AND NEW.description = OLD.description
       AND NEW.idempotency_key = OLD.idempotency_key
       AND NEW.payload_hash = OLD.payload_hash
       AND NEW.reversal_of IS NOT DISTINCT FROM OLD.reversal_of
       AND NEW.created_by = OLD.created_by
       AND NEW.created_at = OLD.created_at
       AND NEW.posted_by = OLD.posted_by
       AND NEW.posted_at = OLD.posted_at
       AND NEW.reversed_by IS NOT NULL
       AND NEW.reversed_at IS NOT NULL THEN
        RETURN NEW;
    END IF;

    RAISE EXCEPTION 'posted journal entries are immutable except for reversal';
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER journal_entries_protected
    BEFORE INSERT OR UPDATE OR DELETE ON journal_entries
    FOR EACH ROW EXECUTE FUNCTION protect_journal_entry();

CREATE FUNCTION protect_journal_entry_lines() RETURNS trigger AS $$
DECLARE
    target_company_id UUID;
    target_entry_id UUID;
    target_status TEXT;
BEGIN
    IF TG_OP = 'DELETE' OR TG_OP = 'UPDATE' THEN
        target_company_id := OLD.company_id;
        target_entry_id := OLD.journal_entry_id;
        SELECT status INTO target_status FROM journal_entries
        WHERE company_id = target_company_id AND id = target_entry_id FOR UPDATE;
        IF target_status IS DISTINCT FROM 'draft' THEN
            RAISE EXCEPTION 'posted journal entry lines are immutable';
        END IF;
    END IF;

    IF TG_OP = 'INSERT' OR TG_OP = 'UPDATE' THEN
        SELECT status INTO target_status FROM journal_entries
        WHERE company_id = NEW.company_id AND id = NEW.journal_entry_id FOR UPDATE;
        IF target_status IS DISTINCT FROM 'draft' THEN
            RAISE EXCEPTION 'lines can only be added to draft journal entries';
        END IF;
    END IF;

    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER journal_entry_lines_protected
    BEFORE INSERT OR UPDATE OR DELETE ON journal_entry_lines
    FOR EACH ROW EXECUTE FUNCTION protect_journal_entry_lines();