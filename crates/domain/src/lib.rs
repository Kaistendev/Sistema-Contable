use std::collections::BTreeSet;

use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

pub type OrganizationId = Uuid;
pub type CompanyId = Uuid;
pub type UserId = Uuid;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanyPermission {
    View,
    ManageConfiguration,
    ManageMembers,
    ManageRoles,
    ManageChartOfAccounts,
    ViewJournalEntries,
    ManageJournalEntries,
    ManagePeriods,
    ClosePeriod,
    ReopenPeriod,
    ViewAudit,
}

#[derive(Clone, Debug)]
pub struct AccessScope {
    pub organization_id: OrganizationId,
    pub company_id: CompanyId,
    permissions: BTreeSet<CompanyPermission>,
}

impl AccessScope {
    pub fn new(
        organization_id: OrganizationId,
        company_id: CompanyId,
        permissions: impl IntoIterator<Item = CompanyPermission>,
    ) -> Self {
        Self {
            organization_id,
            company_id,
            permissions: permissions.into_iter().collect(),
        }
    }

    pub fn authorize(
        &self,
        organization_id: OrganizationId,
        company_id: CompanyId,
        permission: CompanyPermission,
    ) -> Result<(), DomainError> {
        if self.organization_id != organization_id || self.company_id != company_id {
            return Err(DomainError::AccessDenied);
        }

        if !self.permissions.contains(&permission) {
            return Err(DomainError::AccessDenied);
        }

        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DateRange {
    pub start: NaiveDate,
    pub end: NaiveDate,
}

impl DateRange {
    pub fn new(start: NaiveDate, end: NaiveDate) -> Result<Self, DomainError> {
        if start > end {
            return Err(DomainError::InvalidDateRange);
        }

        Ok(Self { start, end })
    }

    pub fn contains(self, other: Self) -> bool {
        self.start <= other.start && other.end <= self.end
    }

    pub fn overlaps(self, other: Self) -> bool {
        self.start <= other.end && other.start <= self.end
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AccountCode(String);

impl AccountCode {
    pub fn new(value: impl Into<String>) -> Result<Self, DomainError> {
        let value = value.into();
        let trimmed = value.trim();
        if trimmed.is_empty() || trimmed != value || value.chars().count() > 50 {
            return Err(DomainError::InvalidAccountCode);
        }

        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Error, Eq, PartialEq)]
pub enum DomainError {
    #[error("Access denied")]
    AccessDenied,
    #[error("Invalid date range")]
    InvalidDateRange,
    #[error("Period is outside its fiscal year")]
    PeriodOutsideFiscalYear,
    #[error("Periods overlap")]
    OverlappingPeriods,
    #[error("Account code is invalid")]
    InvalidAccountCode,
    #[error("Parent account belongs to another company")]
    CrossCompanyParent,
    #[error("Journal entry amount is invalid")]
    InvalidAmount,
    #[error("Journal entry line is invalid")]
    InvalidJournalLine,
    #[error("Journal entry must contain at least two lines")]
    InvalidJournalLines,
    #[error("Journal entry debits and credits do not balance")]
    UnbalancedJournalEntry,
    #[error("Journal entry status transition is invalid")]
    InvalidJournalStatusTransition,
}

const MAX_AMOUNT_SCALE: u32 = 8;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct JournalEntryLine {
    pub account_id: Uuid,
    pub debit: Decimal,
    pub credit: Decimal,
}

impl JournalEntryLine {
    pub fn new(account_id: Uuid, debit: Decimal, credit: Decimal) -> Result<Self, DomainError> {
        validate_amount(debit)?;
        validate_amount(credit)?;
        if (debit.is_zero() && credit.is_zero()) || (!debit.is_zero() && !credit.is_zero()) {
            return Err(DomainError::InvalidJournalLine);
        }

        Ok(Self {
            account_id,
            debit,
            credit,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct JournalEntryDraft {
    pub organization_id: OrganizationId,
    pub company_id: CompanyId,
    pub period_id: Uuid,
    pub entry_date: NaiveDate,
    pub lines: Vec<JournalEntryLine>,
    debit_total: Decimal,
    credit_total: Decimal,
}

impl JournalEntryDraft {
    pub fn new(
        organization_id: OrganizationId,
        company_id: CompanyId,
        period_id: Uuid,
        entry_date: NaiveDate,
        lines: Vec<JournalEntryLine>,
    ) -> Result<Self, DomainError> {
        if !(2..=200).contains(&lines.len()) {
            return Err(DomainError::InvalidJournalLines);
        }

        let mut debit_total = Decimal::ZERO;
        let mut credit_total = Decimal::ZERO;
        for line in &lines {
            debit_total = debit_total
                .checked_add(line.debit)
                .ok_or(DomainError::InvalidAmount)?;
            credit_total = credit_total
                .checked_add(line.credit)
                .ok_or(DomainError::InvalidAmount)?;
            validate_amount(debit_total)?;
            validate_amount(credit_total)?;
        }

        if debit_total != credit_total || debit_total.is_zero() {
            return Err(DomainError::UnbalancedJournalEntry);
        }

        Ok(Self {
            organization_id,
            company_id,
            period_id,
            entry_date,
            lines,
            debit_total,
            credit_total,
        })
    }

    pub fn debit_total(&self) -> Decimal {
        self.debit_total
    }

    pub fn credit_total(&self) -> Decimal {
        self.credit_total
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JournalEntryStatus {
    Draft,
    Posted,
    Reversed,
}

impl JournalEntryStatus {
    pub fn transition_to(self, next: Self) -> Result<Self, DomainError> {
        match (self, next) {
            (Self::Draft, Self::Draft | Self::Posted)
            | (Self::Posted, Self::Posted | Self::Reversed)
            | (Self::Reversed, Self::Reversed) => Ok(next),
            _ => Err(DomainError::InvalidJournalStatusTransition),
        }
    }
}

fn validate_amount(amount: Decimal) -> Result<(), DomainError> {
    if amount.is_sign_negative()
        || amount.normalize().scale() > MAX_AMOUNT_SCALE
        || amount.abs() >= Decimal::from_i128_with_scale(100_000_000_000_000_000_000, 0)
    {
        return Err(DomainError::InvalidAmount);
    }

    Ok(())
}

pub fn validate_period(
    fiscal_year: DateRange,
    period: DateRange,
    existing_periods: &[DateRange],
) -> Result<(), DomainError> {
    if !fiscal_year.contains(period) {
        return Err(DomainError::PeriodOutsideFiscalYear);
    }

    if existing_periods
        .iter()
        .copied()
        .any(|existing| existing.overlaps(period))
    {
        return Err(DomainError::OverlappingPeriods);
    }

    Ok(())
}

pub fn validate_parent_company(
    account_company_id: CompanyId,
    parent_company_id: Option<CompanyId>,
) -> Result<(), DomainError> {
    if parent_company_id.is_some_and(|parent| parent != account_company_id) {
        return Err(DomainError::CrossCompanyParent);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    #[test]
    fn access_scope_rejects_other_company_and_organization() {
        let organization_id = Uuid::new_v4();
        let company_id = Uuid::new_v4();
        let scope = AccessScope::new(organization_id, company_id, [CompanyPermission::View]);

        assert_eq!(
            scope.authorize(organization_id, Uuid::new_v4(), CompanyPermission::View),
            Err(DomainError::AccessDenied)
        );
        assert_eq!(
            scope.authorize(Uuid::new_v4(), company_id, CompanyPermission::View),
            Err(DomainError::AccessDenied)
        );
    }

    #[test]
    fn access_scope_rejects_missing_permission() {
        let organization_id = Uuid::new_v4();
        let company_id = Uuid::new_v4();
        let scope = AccessScope::new(organization_id, company_id, [CompanyPermission::View]);

        assert_eq!(
            scope.authorize(
                organization_id,
                company_id,
                CompanyPermission::ManageConfiguration
            ),
            Err(DomainError::AccessDenied)
        );
    }

    #[test]
    fn periods_must_be_contained_and_not_overlap() {
        let year = DateRange::new(date(2026, 1, 1), date(2026, 12, 31)).unwrap();
        let first = DateRange::new(date(2026, 1, 1), date(2026, 1, 31)).unwrap();
        let overlapping = DateRange::new(date(2026, 1, 31), date(2026, 2, 28)).unwrap();
        let outside = DateRange::new(date(2027, 1, 1), date(2027, 1, 31)).unwrap();

        assert_eq!(
            validate_period(year, outside, &[]),
            Err(DomainError::PeriodOutsideFiscalYear)
        );
        assert_eq!(
            validate_period(year, overlapping, &[first]),
            Err(DomainError::OverlappingPeriods)
        );
        assert_eq!(validate_period(year, first, &[]), Ok(()));
    }

    #[test]
    fn account_parent_must_be_in_the_same_company() {
        let company_id = Uuid::new_v4();
        assert_eq!(
            validate_parent_company(company_id, Some(Uuid::new_v4())),
            Err(DomainError::CrossCompanyParent)
        );
        assert_eq!(
            validate_parent_company(company_id, Some(company_id)),
            Ok(())
        );
        assert_eq!(validate_parent_company(company_id, None), Ok(()));
    }

    #[test]
    fn account_code_is_trimmed_and_non_empty() {
        assert!(AccountCode::new(" 1001 ").is_err());
        assert!(AccountCode::new("").is_err());
        assert_eq!(AccountCode::new("1001").unwrap().as_str(), "1001");
    }
}
