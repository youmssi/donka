# Customer risk rating

## Purpose

Every new customer of Mobile Exemple receives a risk level when the account opens, so compliance knows how closely to follow it.

## Data

The request gives `customer.pep` (true when the customer is a politically exposed person), `customer.country` (two-letter country code of residence), `customer.monthlyTransactions` (expected monthly volume in GNF) and `customer.idVerified` (true when the identity document was checked). The decision answers `riskLevel`: `low`, `medium` or `high`.

## High risk

A politically exposed person is rated high. A customer residing in a high-risk country is rated high. The high-risk countries are IR, KP and MM; compliance updates this list.

## Medium risk

A customer whose expected monthly volume is above 50,000,000 GNF is rated medium, unless rated high. A customer whose identity document was not checked is rated medium, unless rated high.

## Low risk

Every other customer is rated low.
