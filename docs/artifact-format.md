# Release artifact format

The release artifact is the contract between Donka Studio and Donka Runtime (ADR-001). Studio
writes it; the Runtime reads it. Changes are **additive only**, and the Runtime ships first when
the format changes.

## Layout

One zip per project and environment, stored at `<environment>/<project-key>` in the bucket (no
extension):

```
.config/project.json                               release metadata and the tokens it accepts
.config/contracts/person-score/input.schema.json   a decision's input contract, when it has one
person-score                                       a JDM decision graph, named by its key (no extension)
bureau/normalize                                   decisions in folders keep their path
```

An entry is named exactly by the decision key, so a decision node that calls `bureau/normalize`
and a client that evaluates `/api/projects/<project>/evaluate/bureau/normalize` both find it.

## Signature (DNK-87)

Studio signs each artifact with the installation's Ed25519 key. One additive entry carries it:

```
.config/signature.json   { "format": "donka-artifact/1", "keyId": "…", "digest": "…", "signature": "…" }
```

`digest` is the SHA-256 (hex) of the canonical content: every entry except
`.config/signature.json`, sorted by entry name, the name's bytes and the entry's bytes each
followed by one zero byte. `signature` is Ed25519 over those digest bytes (URL-safe base64).
`keyId` names the signing key (the first eight hex digits of its public key's SHA-256), so a
Runtime holding the current and previous public keys verifies through a rotation.

A Runtime given the keys refuses an artifact that is unsigned, altered, or signed by another
key, keeps serving the last valid one, and logs why. Without keys it serves as before and says
so at start, so existing installations upgrade in order. Runtimes that predate this entry skip
everything under `.config/` when loading decisions, as they already did.

## `.config/project.json`

Current version: **2**.

```json
{
  "version": "2",
  "project": { "id": "…", "key": "credit-pme", "name": "Crédit PME" },
  "release": { "id": "…", "version": "1.4.0", "name": "Q3 limits", "status": "published" },
  "environment": { "id": "…", "key": "production", "name": "Production" },
  "accessTokenHashes": [
    {
      "id": "…",
      "environment": "production",
      "algorithm": "sha256",
      "hash": "d4d813b79f07c455e68458c955824329d902dd5f8e7b0c250fb3f05b3f68c840"
    }
  ]
}
```

| Field | Since | Meaning |
|---|---|---|
| `version` | 1 | Format version, a string. |
| `project` | 1 | `id`, `key`, `name` of the project. |
| `release` | 1 | `id`, `version` (semantic), `name`, `status` of the release. |
| `environment` | 1 | `id`, `key` (`staging` or `production`), `name` of the environment deployed to. |
| `accessTokens` | 1 | Plain tokens. **Studio never writes them**; the Runtime still accepts them so older artifacts keep working. |
| `accessTokenHashes` | 2 | The tokens issued for this environment, as hashes. |

Each `accessTokenHashes` entry:

| Field | Meaning |
|---|---|
| `id` | The token's id in Studio, to tell tokens apart without revealing them. |
| `environment` | The environment the token was issued for. |
| `algorithm` | `sha256`, the only one today. An entry naming another algorithm never matches. |
| `hash` | Lowercase hex SHA-256 of the token's UTF-8 bytes. |

A release pulled by a CI pipeline outside an environment (`release:`, `commit:` or `main`,
[`rules-sync.md`](rules-sync.md)) has no `environment` and no `deployment`, and an empty
`accessTokenHashes`: a Runtime given it refuses every request, as no token is listed.

## Token rules

- A token is a long random secret: at least 32 random bytes, shown once when Studio issues it
  and never stored or written anywhere in plain form. Because it is random, an unsalted SHA-256
  is enough to keep it out of the artifact; the Runtime compares digests in constant time.
- A client sends the token in the `X-Access-Token` header.
- An artifact deployed to an environment accepts only entries whose `environment` equals its
  `environment.key`: a token issued for staging is refused by the production Runtime, even if
  its hash were listed there.
- A malformed entry is skipped (and logged) by the Runtime; it never invalidates the rest of the
  file.

Test vector: the token `dnk_test_token` hashes to
`d4d813b79f07c455e68458c955824329d902dd5f8e7b0c250fb3f05b3f68c840`. The Runtime checks it in its
tests; Studio checks it too once it issues tokens (DNK-14).

## Input contracts

Since DNK-37 (additive). A decision whose input node holds a JSON Schema has that schema written,
as a JSON object, at `.config/contracts/<decision key>/input.schema.json`. It is the same schema
the graph's input node carries, so the engine validates requests against exactly what the file
says; the file exists so that a form or a pipeline (Donka CLI, DNK-38) can read the contract of
a release without parsing graphs.

- Draft-07, the version the engine validates with. The root is always `"type": "object"`: the
  request's `context`.
- Presentation hints sit beside the standard keywords under `x-donka`, which validation ignores:
  `label` and `help` (`{ "en": …, "fr": … }`), `widget` (`"phone"` asks for a telephone number),
  `order`, `step`, and `pii: true` for personal data. Studio removes `pii` fields from what it
  sends to be explained. Readers ignore a hint they do not know, and Studio's field table keeps
  the hints it does not edit.
- Since DNK-103 (additive), the root's `x-donka.form.catalogue` lists the decision in the
  organisation's Fieldkit portal; a decision without one is not listed. Studio sets it in the
  contract's **Portal** tab, and it is published, and approved, with the release:

  ```json
  "x-donka": {
    "form": {
      "catalogue": {
        "section": { "en": "Individuals", "fr": "Particuliers" },
        "order": 1,
        "summary": { "en": "For salaried employees", "fr": "Pour les salariés" },
        "minutes": 3
      }
    }
  }
  ```

  Entries with the same `section` are grouped, smallest `order` first; `summary` and `minutes`
  (how long answering takes) are optional.
- Since DNK-102 (additive), a field's `x-donka.when` asks it only for some answers to an earlier
  field: `{ "field": "applicant.employment", "equals": "private" }`, or `"in": [ … ]` for
  several answers. Such a field is not in its object's `required`; the root's `allOf` holds one
  draft-07 `if`/`then` per conditional field instead, so the engine and every Runtime refuse a
  request that leaves it out while its condition holds, and accept one that leaves it out
  otherwise:

  ```json
  "allOf": [{
    "if": { "required": ["applicant"], "properties": { "applicant": {
      "required": ["employment"], "properties": { "employment": { "const": "private" } } } } },
    "then": { "required": ["loan"], "properties": { "loan": { "required": ["termMonths"] } } }
  }]
  ```

  A form shows the field only while its condition holds, and leaves out the answers of fields it
  hides. Adding or changing a condition is a breaking change (the field becomes required for
  some requests); removing one is compatible. Studio's field table writes both parts and reads
  back only an `allOf` it would write itself; any other `allOf` is edited as JSON.
- Since DNK-97 (additive), for forms built in Fieldkit's editor, which have no decision behind
  them:
  - a string field's `x-donka.widget: "long"` asks for several lines of text;
  - a multiple-choice field is an array of allowed values, labelled like a single choice, with
    `"minItems": 1` when an answer is required:

    ```json
    "channels": {
      "type": "array",
      "items": { "type": "string", "enum": ["phone", "email", "branch"] },
      "uniqueItems": true,
      "x-donka": { "label": { "en": "How can we reach you?", "fr": "Comment vous joindre ?" },
                   "options": { "phone": { "en": "Phone", "fr": "Téléphone" } } }
    }
    ```

  - the root's `x-donka.form.title` names the form, `x-donka.form.steps` groups its questions
    into pages (`[{ "title": { … }, "fields": ["channels", …] }]`), `x-donka.form.ending`
    (`{ "title": { … }, "text": { … } }`) is the screen shown with the reference once the answers
    are sent, and `x-donka.form.theme.primary` (`"#00529b"`) is the form's own colour.
  - Since DNK-101 (additive), the root's `x-donka.form.layout` is how Fieldkit shows the form:
    `"questions"` (one question per screen) or `"pages"` (the steps as pages of questions). Left
    out, Fieldkit shows one question per screen to the public and pages to a branch agent.

  A decision's contract may use them too; Studio's field table edits an array field as JSON.
- Since DNK-93 (additive), Studio's **Form** tab edits how Fieldkit presents a decision's form,
  saved with the draft so a rule change and its form are approved and released together:
  - `x-donka.form.steps` as above: each step names its questions; a step naming a field that is
    no longer in the contract is refused by Fieldkit, so Studio drops it when the field goes and
    keeps a renamed field on its step; questions on no step come in a last one;
  - a field's `x-donka.options`, a label per allowed value as above; a label goes with its value
    when the value is no longer allowed;
  - the root's `x-donka.form.result`, the one output field Fieldkit reads and the wording of each
    of its values. `outcome` is `favourable`, `review` or `unfavourable`; `text` and `documents`
    (documents to bring, one entry per document) are optional:

    ```json
    "result": {
      "field": "decision.outcome",
      "values": {
        "approve": { "outcome": "favourable",
                     "text": { "en": "You look eligible.", "fr": "Vous semblez éligible." },
                     "documents": [{ "en": "Payslip", "fr": "Bulletin de paie" }] },
        "decline": { "outcome": "unfavourable" }
      }
    }
    ```

    Nothing else the decision returns is shown to the applicant. A value with no wording is shown
    as `review` in neutral words, and a listed value without `text` gets the neutral wording of
    its outcome. The bank's name and colours are Fieldkit's own settings (DNK-100).
- Entries under `.config/` are not decisions: Runtimes skip them when loading, so older Runtimes
  read these artifacts unchanged.
- A Runtime refuses a request that breaks the contract with `400`; see the Runtime's
  `docs/contracts.md` for the answer's shape.
- Since zen-engine 2.1 (DNK-62), `null` in an optional field counts as the field left out, and a
  field declared `"format": "date"` or `"date-time"` reaches the rules as a date. A required
  field holding `null` is still refused.

## Connector nodes

A decision may call an outside service through a connector node (DNK-17): a JDM `customNode`
whose `content.kind` is `donka.connector`. The Runtime POSTs `body` to `url` and adds the JSON
answer to the node's output under `outputKey`; Studio answers with `mock` instead.

```json
{
  "id": "bureau", "name": "bureau", "type": "customNode", "position": { "x": 300, "y": 40 },
  "content": {
    "kind": "donka.connector",
    "config": {
      "preset": "bureau-score",
      "url": "https://api.bureau.example/v2/score",
      "auth": { "type": "header", "header": "X-Api-Key", "secret": "BUREAU_API_KEY" },
      "body": { "nationalId": "{{ applicant.nationalId }}" },
      "outputKey": "bureau",
      "timeoutMs": 3000,
      "retries": 1,
      "onError": "fallback",
      "fallback": { "score": null, "available": false },
      "mock": { "score": 712, "available": true }
    }
  }
}
```

| Field | Meaning |
|---|---|
| `preset` | `http` or `bureau-score`; informational. |
| `url` | `http://` or `https://`. |
| `auth` | `{ "type": "none" }`, `{ "type": "bearer", "secret" }`, `{ "type": "header", "header", "secret" }` or `{ "type": "oauth2", "tokenUrl", "clientId", "secret", "scopes" }` (OAuth2 client credentials, DNK-63). `secret` is a **name** (capital letters, digits, `_`, at most 64); the Runtime reads the value from `DONKA_SECRET_<NAME>` or the file `DONKA_SECRET_<NAME>_FILE` names. |
| `tls` | Optional, mutual TLS (DNK-63): `{ "certificate", "key", "ca" }`, the **names** of the secrets holding the client certificate, its key and an optional CA bundle (PEM). |
| `body` | Any JSON; string values may be templates over the node's input. |
| `outputKey` | Letters, digits and `_`. |
| `timeoutMs`, `retries` | Optional; capped by the Runtime (`CONNECTORS__*`). |
| `onError` | `fail` (default) or `fallback`, which answers `fallback` when the service fails. |
| `mock` | The answer in Studio's simulator and test scenarios; required to simulate. |

Unknown fields are refused, so a secret value cannot ride along in the node. The node's trace
holds the mode, outcome, attempts, status and an error code, never a secret or the answer.

## History

| Version | Change |
|---|---|
| 1 | Format inherited from the GoRules agent: plain `accessTokens`. |
| 2 | `accessTokenHashes`, per environment (DNK-13). `accessTokens` no longer written. |
