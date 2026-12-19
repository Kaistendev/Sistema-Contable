ALTER TABLE tax_rules DROP CONSTRAINT tax_rules_rate_check;
ALTER TABLE tax_rules
    ADD CONSTRAINT tax_rules_rate_range_check CHECK (rate >= 0 AND rate <= 1);

CREATE OR REPLACE FUNCTION protect_journal_entry() RETURNS trigger AS $$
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
       AND NEW.source_document_id IS NOT DISTINCT FROM OLD.source_document_id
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
       AND NEW.source_document_id IS NOT DISTINCT FROM OLD.source_document_id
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