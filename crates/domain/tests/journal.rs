use std::str::FromStr;

use accounting_domain::{DomainError, JournalEntryDraft, JournalEntryLine, JournalEntryStatus};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use uuid::Uuid;

fn amount(value: &str) -> Decimal {
    Decimal::from_str(value).unwrap()
}

fn line(account_id: Uuid, debit: &str, credit: &str) -> JournalEntryLine {
    JournalEntryLine::new(account_id, amount(debit), amount(credit)).unwrap()
}

fn draft(lines: Vec<JournalEntryLine>) -> Result<JournalEntryDraft, DomainError> {
    JournalEntryDraft::new(
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        NaiveDate::from_ymd_opt(2026, 1, 15).unwrap(),
        lines,
    )
}

#[test]
fn balanced_entry_sums_exact_decimal_amounts() {
    let entry = draft(vec![
        line(Uuid::new_v4(), "0.1", "0"),
        line(Uuid::new_v4(), "0.2", "0"),
        line(Uuid::new_v4(), "0", "0.3"),
    ])
    .unwrap();

    assert_eq!(entry.debit_total(), amount("0.3"));
    assert_eq!(entry.credit_total(), amount("0.3"));
}

#[test]
fn unbalanced_entry_is_rejected() {
    assert_eq!(
        draft(vec![
            line(Uuid::new_v4(), "10.00", "0"),
            line(Uuid::new_v4(), "0", "9.99"),
        ]),
        Err(DomainError::UnbalancedJournalEntry)
    );
}

#[test]
fn entry_requires_at_least_two_nonzero_lines() {
    assert_eq!(
        draft(vec![line(Uuid::new_v4(), "1", "0")]),
        Err(DomainError::InvalidJournalLines)
    );
    assert_eq!(draft(Vec::new()), Err(DomainError::InvalidJournalLines));
}

#[test]
fn a_line_must_have_exactly_one_positive_side() {
    assert_eq!(
        JournalEntryLine::new(Uuid::new_v4(), amount("1"), amount("1")),
        Err(DomainError::InvalidJournalLine)
    );
    assert_eq!(
        JournalEntryLine::new(Uuid::new_v4(), Decimal::ZERO, Decimal::ZERO),
        Err(DomainError::InvalidJournalLine)
    );
    assert_eq!(
        JournalEntryLine::new(Uuid::new_v4(), amount("-1"), Decimal::ZERO),
        Err(DomainError::InvalidAmount)
    );
}

#[test]
fn excessive_decimal_scale_is_rejected_without_rounding() {
    assert_eq!(
        JournalEntryLine::new(Uuid::new_v4(), amount("0.000000001"), Decimal::ZERO),
        Err(DomainError::InvalidAmount)
    );
}

#[test]
fn posted_entries_are_immutable_except_for_audited_reversal() {
    assert_eq!(
        JournalEntryStatus::Draft.transition_to(JournalEntryStatus::Posted),
        Ok(JournalEntryStatus::Posted)
    );
    assert_eq!(
        JournalEntryStatus::Posted.transition_to(JournalEntryStatus::Reversed),
        Ok(JournalEntryStatus::Reversed)
    );
    assert_eq!(
        JournalEntryStatus::Reversed.transition_to(JournalEntryStatus::Draft),
        Err(DomainError::InvalidJournalStatusTransition)
    );
}
