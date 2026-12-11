# Licence keys (DNK-77)

| File | What it is |
| --- | --- |
| `licence.pub` | Donka's public key, built into every delivered Studio. Its signing key never leaves Donka. Key id `51758199d4a8a758`, set on 11 December 2026; `scripts/check-licence-key.sh` refuses to release with the former placeholder or the development key. |
| `development.pub` | The development public key, trusted only by builds with the `development-licence-key` feature (local development and CI). |
| `development.key` | The development signing key, committed on purpose so CI and developers can issue test licences (`scripts/dev-licence.sh`). A delivered Studio never trusts it. |

To replace Donka's key: run `donka-licence keygen <dir>` on the machine that will issue licences,
keep `licence.key` offline, and commit `licence.pub` here.
