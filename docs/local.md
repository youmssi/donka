# Donka on your machine

[Français](local.fr.md)

Two commands run the whole of Donka on one computer: Studio, the Runtime and Fieldkit, connected,
with a language model on the machine or a paid API. It is for developers, experts and anyone
trying Donka; an installation for real data follows the [installation guide](install.md).

You need Git, the [GitHub CLI](https://cli.github.com), Docker with the Compose plugin (2.24 or
later) and about 10 GB of free disk space (15 GB with a local model). Studio's repository is
private: sign in once with `gh auth login`, with a GitHub account that can read it.

## 1. Get every repository

```bash
gh api -H 'Accept: application/vnd.github.raw' 'repos/youmssi/donka/contents/workspace/get.sh?ref=develop' | bash
```

It makes a `donka-workspace` folder with Studio (`donka`), the Runtime, the CLI, Fieldkit, the
documentation and `donka-scorecard`, on their `develop` branch. Run it again to bring them up to
date: a clean checkout moves forward, one with your changes is only fetched. `--with-forks` adds
the forks of the decision engine and of the editor; `bash get.sh <folder>` picks the folder.

## 2. Start Donka

```bash
cd donka-workspace && ./donka-local
```

The menu, in English or French (from your system's language), offers:

| Choice | What runs |
| --- | --- |
| The demo | Studio, the Runtime and Fieldkit, connected, with fictional data |
| Install from zero | A new installation, as a customer gets it, with Fieldkit's example form |
| Development services | PostgreSQL, SILO and Mailpit only, for `cargo run` and `pnpm dev` |
| See what runs, follow the logs, stop, delete, update | What their names say |

For the demo and the installation from zero, it then asks:

- **The images:** built from your workspace (the first build takes 15 to 30 minutes), or the
  published releases (Studio's image needs `docker login ghcr.io` with Donka's read token).
- **The language model that explains decisions:** none; **Ollama** on your machine, free and
  private, the model downloaded once (`qwen3:8b`, about 5 GB and 8 GB of memory, or the lighter
  `qwen3:4b`); or **a paid API**, Anthropic's Messages API (Claude) or any OpenAI-compatible one
  (OpenAI, Mistral, Groq, OpenRouter). Its key is typed without being shown and kept in
  `secrets/`.

When it ends it prints the addresses and, for a new installation, the one-time link to choose
the first administrator's password:

| Service | Address |
| --- | --- |
| Studio | http://localhost:8080 |
| Runtime (staging) | http://localhost:8090 |
| Fieldkit | http://localhost:8070 (form owners sign up at `/account`) |
| Mailpit (the emails Studio sends) | http://localhost:8025 |

In the demo, **Try the demo** on Studio's sign-in page signs you in without a password. Open
Fieldkit, answer the personal loan form (a national identity number ending in 7, 8 or 9 has
arrears at the fake credit bureau), and find the request in Studio under **Retail credit**, with
its decision in the decision log.

Fieldkit has its own database: at http://localhost:8070/account, create a form owner's account,
a workspace and a form in the visual editor, then read and export its responses. Its emails
(invitations, forgotten passwords) arrive in Mailpit.

## Without questions

Every choice is an option, for a script or CI:

```bash
./donka-local up --mode demo --images source --ai ollama --model qwen3:8b --yes
DONKA_EXPLAIN_API_KEY=… ./donka-local up --mode empty --ai api --api anthropic --yes
./donka-local status
./donka-local logs app
./donka-local stop      # data kept
./donka-local reset     # the installation and its data deleted; downloaded models kept
./donka-local update    # every repository brought up to date
```

## What it does

`donka-local` prepares the installation exactly as a customer does, with `donka-admin init`
(`--demo` for the demo) in `donka-workspace/.donka-local/install`, then adds
`docker-compose.override.yml` for Fieldkit, its PostgreSQL database (`fieldkit-db`, its password and session key in `secrets/`) and Ollama. In the demo, Studio writes Fieldkit's two
tokens at its first start (`DONKA_DEMO_FIELDKIT_DIR`): a staging Runtime token for the
retail-credit project and a decision-log token for the intake route, so nothing is copied by
hand. Everything listens on 127.0.0.1 only, with development defaults: never put real data in
it. With the published images, Fieldkit is wired only by a Studio release that includes DNK-108.
