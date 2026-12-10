# ADR-012: Fieldkit accounts on Better Auth

- **Status:** accepted
- **Date:** 2026-12-10
- **Story:** DNK-96
- **Amends:** [ADR-010](010-fieldkit-stands-alone.md), point 4, which said sessions and CSRF follow
  [ADR-007](007-sessions-on-our-own-pool.md)

## Context

DNK-96 gives Fieldkit form owners accounts: email and password, password reset by email, the
organisation's OpenID Connect provider, and workspaces with owners and editors who are invited,
change roles and are removed. Studio built its own small session layer in Rust (ADR-007). The
owner asks Fieldkit to reuse what exists before writing its own, and Fieldkit is TypeScript.

## Options considered

1. **Studio's model rewritten in TypeScript**: `postgres`, `@node-rs/argon2`, `openid-client`,
   `nodemailer`, with hashed session tokens and a CSRF header as ADR-007 has. About 600 lines of
   authentication code to maintain, the same behaviour as Studio.
2. **Better Auth**: an established library covering every part of the story (email and password,
   reset, generic OpenID Connect, organizations with roles and invitations, rate limits) and a
   Hono handler. Less code of ours, but its own session storage and defaults.

## Decision

Option 2, chosen by the owner. `fieldkit-server` serves Better Auth at `/api/auth/*` when
`FIELDKIT_DATABASE_URL` is set, with these settings:

- passwords: Argon2id through `@node-rs/argon2` instead of Better Auth's scrypt; 12 to 128
  characters, as in Studio;
- reset links and other verification tokens stored as hashes; a reset ends the account's other
  sessions;
- OpenID Connect through the generic OAuth plugin: discovery, verified ID tokens, PKCE, matched by
  subject; account linking by email is off, so another identity cannot take over an account;
- sign-in limited per client address, counted in PostgreSQL; the address is the one
  `fieldkit-server` works out from `FIELDKIT_TRUSTED_PROXIES`, never a header a client sends;
- workspaces are Better Auth organizations with two roles, `owner` (manages members) and `editor`;
- every workspace change is written to `fieldkit_audit` with who made it, by `fieldkit-server`
  around the library's handler.

## Consequences

- **Session tokens are stored as Better Auth stores them, not hashed** as ADR-007 requires for
  Studio: a copy of Fieldkit's database exposes live sessions until they expire (7 days). Backups
  of Fieldkit's database must be protected like its secrets. Revisit if Better Auth offers hashed
  session tokens.
- CSRF is checked by Better Auth from the request's `Origin` against `FIELDKIT_PUBLIC_URL`,
  with `SameSite=Lax` cookies, instead of ADR-007's `x-donka-csrf` header.
- A wrong password and an unknown email get the same answer; Better Auth also hashes a dummy
  password for an unknown email. Sign-up does say when an email is already taken.
- Better Auth creates and updates its own tables at start; upgrading it can add columns.
- Studio keeps ADR-007; the two products do not share accounts.
