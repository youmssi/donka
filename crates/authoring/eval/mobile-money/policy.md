# Wallet transfer limits

## Purpose

These limits protect wallet holders and meet the central bank's rules on electronic money. They are checked on every transfer.

## Data

The request gives `wallet.tier` (`basic`, `standard` or `premium`), `wallet.dailyTotal` (what the wallet already sent today, in GNF), `transfer.amount` (GNF) and `transfer.international` (true for a transfer abroad). The decision answers `allowed` (true or false) and `dailyLimit` (the wallet's daily limit in GNF).

## Daily limits

A basic wallet may send 500,000 GNF a day, a standard wallet 5,000,000 GNF and a premium wallet 20,000,000 GNF. A transfer is allowed only when what the wallet already sent today plus the transfer stays within its daily limit.

## Transfers abroad

Basic wallets may not send money abroad. Standard and premium wallets may, within the same daily limit, converted at the day's rate.

## Answer

The decision always answers the wallet's daily limit with whether the transfer is allowed.
