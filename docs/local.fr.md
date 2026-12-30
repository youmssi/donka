# Donka sur votre machine

[English](local.md)

Deux commandes lancent tout Donka sur un ordinateur : Studio, le Runtime et Fieldkit, connectés,
avec un modèle de langage sur la machine ou une API payante. C'est pour les développeurs, les
experts et quiconque essaie Donka ; une installation pour des données réelles suit le
[guide d'installation](install.fr.md).

Il faut Git, le [CLI GitHub](https://cli.github.com), Docker avec le plugin Compose (2.24 ou
plus) et environ 10 Go d'espace disque libre (15 Go avec un modèle local). Le dépôt de Studio est
privé : connectez-vous une fois avec `gh auth login`, avec un compte GitHub qui peut le lire.

## 1. Récupérer tous les dépôts

```bash
gh api -H 'Accept: application/vnd.github.raw' 'repos/youmssi/donka/contents/workspace/get.sh?ref=develop' | bash
```

Il crée un dossier `donka-workspace` avec Studio (`donka`), le Runtime, le CLI, Fieldkit, la
documentation et `donka-scorecard`, sur leur branche `develop`. Relancez-le pour les mettre à
jour : un dépôt propre avance, un dépôt avec vos modifications est seulement récupéré.
`--with-forks` ajoute les forks du moteur de décision et de l'éditeur ; `bash get.sh <dossier>`
choisit le dossier.

## 2. Lancer Donka

```bash
cd donka-workspace && ./donka-local
```

Le menu, en français ou en anglais (selon la langue du système), propose :

| Choix | Ce qui tourne |
| --- | --- |
| La démo | Studio, le Runtime et Fieldkit, connectés, avec des données fictives |
| Installer de zéro | Une nouvelle installation, comme un client la reçoit, avec le formulaire d'exemple de Fieldkit |
| Services de développement | PostgreSQL, SILO et Mailpit seulement, pour `cargo run` et `pnpm dev` |
| Voir ce qui tourne, suivre les journaux, arrêter, supprimer, mettre à jour | Ce que disent leurs noms |

Pour la démo et l'installation de zéro, il demande ensuite :

- **Les images :** construites depuis votre espace (la première fois prend 15 à 30 minutes), ou
  les versions publiées (l'image de Studio demande `docker login ghcr.io` avec le jeton de
  lecture fourni par Donka).
- **Le modèle de langage qui explique les décisions :** aucun ; **Ollama** sur votre machine,
  gratuit et privé, le modèle téléchargé une fois (`qwen3:8b`, environ 5 Go et 8 Go de mémoire,
  ou `qwen3:4b`, plus léger) ; ou **une API payante**, l'API Messages d'Anthropic (Claude) ou
  toute API compatible OpenAI (OpenAI, Mistral, Groq, OpenRouter). Sa clé se tape sans
  s'afficher et reste dans `secrets/`.

À la fin, il affiche les adresses et, pour une nouvelle installation, le lien à usage unique
pour choisir le mot de passe du premier administrateur :

| Service | Adresse |
| --- | --- |
| Studio | http://localhost:8080 |
| Runtime (staging) | http://localhost:8090 |
| Fieldkit | http://localhost:8070 (les propriétaires de formulaires s'inscrivent sur `/account`) |
| Mailpit (les e-mails envoyés par Studio) | http://localhost:8025 |

Dans la démo, **Essayer la démo** sur la page de connexion de Studio vous connecte sans mot de
passe. Ouvrez Fieldkit, répondez au formulaire de prêt personnel (un numéro d'identité finissant
par 7, 8 ou 9 a des retards au faux bureau de crédit), puis retrouvez la demande dans Studio sous
**Crédit aux particuliers**, avec sa décision dans le journal des décisions.

Fieldkit a sa propre base de données : sur http://localhost:8070/account, créez un compte de
propriétaire de formulaires, un espace de travail et un formulaire dans l'éditeur visuel, puis
lisez et exportez ses réponses. Ses e-mails (invitations, mot de passe oublié) arrivent dans
Mailpit.

## Sans questions

Chaque choix est une option, pour un script ou la CI :

```bash
./donka-local up --mode demo --images source --ai ollama --model qwen3:8b --yes
DONKA_EXPLAIN_API_KEY=… ./donka-local up --mode empty --ai api --api anthropic --yes
./donka-local status
./donka-local logs app
./donka-local stop      # données gardées
./donka-local reset     # installation et données supprimées ; modèles téléchargés gardés
./donka-local update    # tous les dépôts mis à jour
```

## Ce qu'il fait

`donka-local` prépare l'installation exactement comme un client, avec `donka-admin init`
(`--demo` pour la démo) dans `donka-workspace/.donka-local/install`, puis ajoute
`docker-compose.override.yml` pour Fieldkit, sa base de données PostgreSQL (`fieldkit-db`, son mot de passe et sa clé de session dans `secrets/`) et Ollama. Dans la démo, Studio écrit les deux jetons
de Fieldkit à son premier démarrage (`DONKA_DEMO_FIELDKIT_DIR`) : un jeton du Runtime de staging
pour le projet de crédit aux particuliers et un jeton du journal des décisions pour la route des
demandes, donc rien ne se copie à la main. Tout écoute seulement sur 127.0.0.1, avec des valeurs
de développement : n'y mettez jamais de données réelles. Avec les images publiées, Fieldkit n'est
relié que par une version de Studio qui inclut DNK-108.
