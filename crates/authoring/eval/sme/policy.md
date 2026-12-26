# Business overdraft policy

## Purpose

This policy sets when a small or medium business may open an overdraft with Banque Exemple and how large it may be.

## Data

The request gives `business.yearsTrading`, `business.annualRevenue` (GNF), `business.overdueDays` (the most days any of its credit facilities is overdue) and `request.overdraft` (the overdraft asked for, in GNF). The decision answers `decision` (`approve`, `refer` or `decline`) and `maxOverdraft` (GNF).

## Repayment record

A business with a facility more than 30 days overdue is declined.

## Track record

A business trading for less than two years is referred to a credit officer, unless declined.

## Size of the overdraft

The overdraft may reach 10 % of annual revenue; the decision always answers that maximum. A request above it is referred, unless declined. A request within it, from a business with two years or more of trading and no facility overdue beyond 30 days, is approved.
