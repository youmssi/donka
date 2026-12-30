# Installer et exploiter Donka

[English](install.md)

Ce guide installe Donka sur un serveur avec Docker Compose et couvre son exploitation
courante : le test de fumée après chaque déploiement, les sauvegardes, les mises à jour et le
renouvellement des secrets.

Une installation sert une organisation. Elle fait tourner quatre conteneurs depuis les images
publiées de Donka :

| Service | Rôle | Port (hôte) |
| --- | --- | --- |
| `app` | Donka Studio : l'application web et son API | `8080` |
| `runtime` | Donka Runtime, qui sert l'environnement **staging** | `8090` |
| `postgres` | La base de données de Studio (PostgreSQL 18) | aucun |
| `mailpit` | Retient les e-mails sortants tant qu'aucun serveur de messagerie n'est configuré | `127.0.0.1:8025` |

Studio publie les versions dans le volume `releases`, que le Runtime de staging sert et
recharge quand un déploiement le modifie ; Studio relie le Runtime à son journal des décisions
au premier démarrage (le jeton est dans le volume `wiring`). Exposez Studio et le Runtime
derrière votre proxy inverse (TLS), pas directement. Pour construire Donka depuis les sources,
voir [CONTRIBUTING.md](../CONTRIBUTING.md). Pour tout essayer sur votre ordinateur en deux
commandes, démo et Fieldkit compris, voir [Donka sur votre machine](local.fr.md).

## 1. Installer

Il faut un serveur avec Docker Engine et le plugin Compose (2.24 ou plus récent), et un accès à
GitHub Container Registry. L'image de Studio est privée : connectez-vous avec le jeton de lecture
que Donka vous remet (voir *Images publiées* plus bas). Rien d'autre n'est installé sur le
serveur.

```bash
echo "$DONKA_REGISTRY_TOKEN" | docker login ghcr.io -u <votre utilisateur GitHub> --password-stdin
mkdir donka && cd donka
docker run --rm -it -u "$(id -u):$(id -g)" -v "$PWD:/install" -w /install \
  ghcr.io/youmssi/donka-studio:latest donka-admin init
docker compose up -d
```

1. `donka-admin init` pose ses questions, en français ou en anglais, chacune avec une valeur par
   défaut : la langue, l'adresse où l'on joint Studio, le premier administrateur, ce qu'est
   l'installation (production, staging ou démo), qui se connecte avec une seconde étape, où
   sont stockées les versions (le disque de ce serveur ou un stockage S3), le serveur de
   messagerie, le modèle de langage qui explique les décisions, le fichier de licence, l'accès
   à internet et, en staging et en démo, les mises à jour automatiques. Il montre un résumé
   avant d'écrire quoi que ce soit. Chaque réponse peut aussi être donnée en option
   (`--public-url`, `--admin-email`, `--role`…, voir `donka-admin --help`) ; avec `--yes`, ou
   sans terminal (sans `-it`), init ne pose aucune question et prend les valeurs par défaut.
   Le modèle de langage se règle avec `--explain anthropic|openai --explain-url <url>
   --explain-model <modèle>`, sa clé passée dans la variable `DONKA_EXPLAIN_API_KEY`
   (`docker run -e DONKA_EXPLAIN_API_KEY …`), jamais sur la ligne de commande. `openai` couvre
   toute API compatible OpenAI : OpenAI, Mistral, ou un Ollama sur votre propre serveur
   (`http://<hôte>:11434/v1/chat/completions`, clé au choix).
2. Il écrit, dans le dossier :

   | Fichier | Contenu |
   | --- | --- |
   | `donka.yaml` | Vos réponses. Aucun secret : il peut aller dans le contrôle de version |
   | `secrets/` | Un fichier par secret, monté en lecture seule sur `/run/secrets` dans les conteneurs |
   | `.env`, `runtime.env` | Les paramètres de Studio et du Runtime de staging, écrits depuis `donka.yaml` ; ils nomment les fichiers secrets (`*_FILE`), jamais une valeur |
   | `docker-compose.yml` | Les services |

   Init tire au hasard le mot de passe de la base et les clés du journal des décisions, de la
   seconde étape et de l'index des personnes. Les secrets que vous détenez (l'URL du serveur de
   messagerie, les clés du stockage, la clé du modèle de langage, la licence) sont demandés une
   fois et écrits dans `secrets/` sans être affichés. Le dossier n'est lisible que par vous.
   Relancer init ne change rien tant que `donka.yaml` existe, et un fichier secret n'est
   jamais écrasé. Sauvegardez `donka.yaml` et `secrets/` ensemble (section 3).
3. Récupérez le lien à usage unique pour choisir le mot de passe du premier administrateur ;
   c'est le seul secret jamais affiché :

   ```bash
   docker compose logs app | grep setup-password
   ```

4. Ouvrez le lien (port 8080) et choisissez le mot de passe. La connexion ouvre ensuite
   l'assistant de premier démarrage, en trois étapes : activer la connexion en deux étapes avec
   une application d'authentification (obligatoire : ce compte a tous les droits), nommer
   l'organisation (Studio l'affiche dans son en-tête, ses e-mails, les rapports d'accès et les
   exports d'audit ; les administrateurs la renomment ensuite dans **Paramètres**), et choisir
   les packs de départ, chacun devenant un projet dont vous êtes propriétaire. La liste *Pour
   commencer* suit. Tant qu'un administrateur n'a pas terminé l'assistant, la page des projets
   le lui demande. Lancez ensuite le test de fumée (section 2).

Les valeurs par défaut préparent un premier essai sur cette machine : http://localhost:8080 et
`admin@donka.local`. `--studio-version` et `--runtime-version` fixent d'autres versions
d'images ; `--registry` prend les images dans votre propre miroir de `ghcr.io/youmssi`.

**Qui peut atteindre Studio et le Runtime.** Par défaut, les deux ports ne sont publiés
que sur `127.0.0.1` : sur le serveur lui-même, derrière votre proxy inverse (TLS), par
lequel les personnes et vos autres systèmes doivent les atteindre. L'assistant demande
l'adresse de publication (`publish_address` dans `donka.yaml`, `--publish-address`) ;
une autre adresse, par exemple une carte réseau ou `0.0.0.0` pour toutes les interfaces,
s'écrit de la même façon. Les installations préparées avant cette question continuent
de publier sur toutes les interfaces, et une mise à niveau conserve ce comportement.
`donka-admin doctor` avertit quand un port est publié au-delà de ce serveur alors que
l'adresse publique de Studio est en HTTP simple.

**Versions signées.** `init` crée aussi la clé de signature des artefacts de
l'installation dans `secrets/artifact_signing_key` : Studio signe chaque version qu'il
publie, et le Runtime de préproduction la vérifie (sa moitié publique est dans
`runtime.env`). Pour chaque autre Runtime, réglez `ARTIFACT__PUBLIC_KEY` sur cette
moitié publique : le Runtime refuse alors une version non signée, altérée ou signée par
une autre clé, et continue de servir la dernière valide. Un Runtime sans la clé sert
comme avant et le dit au démarrage : mettez à niveau dans cet ordre, les clés du Runtime
d'abord, puis Studio signe. Pour faire tourner la clé sans interruption, lancez
`donka-admin rotate-signing-key`, redémarrez (`docker compose up -d`), republiez les
versions actives, puis supprimez `secrets/artifact_signing_key_previous` et relancez la
commande.

**La démo.** `donka-admin init --demo` prépare la même installation avec un projet prêt à être
appelé. Au premier démarrage, Studio importe le pack *Crédit aux particuliers*, le publie et le
déploie en staging, et un faux bureau de crédit répond à son connecteur (service `demo-bureau`,
clé dans `secrets/connector_bureau_api_key`). Une fois le mot de passe du premier administrateur choisi, la liste
*Pour commencer* montre les étapes déjà faites ; créez un jeton Runtime dans **Environnements**
et appelez la décision :

```bash
curl -X POST http://localhost:8090/api/projects/retail-credit/evaluate/credit-application \
  -H 'content-type: application/json' -H "X-Access-Token: $TOKEN" \
  -d '{"context": {"applicant": {"nationalId": "CM-109", "age": 38, "employment": "public",
       "monthsInJob": 96, "monthlyIncome": 450000, "monthlyDebtPayments": 40000,
       "salaryDomiciled": true}, "loan": {"amount": 2500000, "termMonths": 36}}}'
```

Les réponses du faux bureau sont fictives et dépendent du dernier chiffre de `nationalId` : la
plupart sont sans incident, `7` et `8` ont des retards et `9` des retards graves (un refus). La
décision apparaît dans le journal des décisions de Studio. Une démo sert à un premier essai :
réinstallez sans `--demo` pour un usage réel.

**Changer un paramètre ensuite** se fait dans `donka.yaml`, puis on réécrit les fichiers et on
redémarre :

```yaml
# donka.yaml (extrait)
public_url: https://donka.banque.example # en HTTPS, les sessions utilisent des cookies sécurisés
administrator: vous@banque.example
role: production
second_step: privileged                  # none, privileged ou all
storage:
  kind: disk                             # ou s3, avec bucket, region et endpoint
mail:
  kind: smtp                             # mailpit retient tous les e-mails à la place
  from: Donka <donka@banque.example>     # l'URL, avec le mot de passe, dans secrets/smtp_url
```

```bash
docker run --rm -u "$(id -u):$(id -g)" -v "$PWD:/install" -w /install \
  ghcr.io/youmssi/donka-studio:<version installée> donka-admin init --config donka.yaml
docker compose up -d
```

`init --config` ne pose aucune question. Quand une réponse demande un secret absent de
`secrets/`, il s'arrête et nomme le fichier à écrire, par exemple `./secrets/smtp_url is
missing: write the SMTP URL there`. Écrivez-le (`printf '%s'
'smtp://user:pass@mail.banque.example:587?tls=required' > secrets/smtp_url`), puis relancez.
**Avant un usage réel**, définissez au moins l'adresse où l'on joint Studio et votre serveur de
messagerie.

Ne modifiez pas `.env` ni `runtime.env` : init les réécrit. Un paramètre que `donka.yaml` ne
contient pas (ceux de [.env.example](../.env.example), ou ceux du Runtime) va dans
`docker-compose.override.yml`, que Compose lit après `docker-compose.yml` et qu'init ne touche
jamais :

```yaml
# docker-compose.override.yml
services:
  app:
    environment:
      DONKA_TRUSTED_PROXIES: 172.16.0.0/12
```

**Secrets sous forme de fichiers.** Chaque paramètre secret `X` (URL de la base, URL de
messagerie, clés du stockage, clés du journal des décisions, de l'index des personnes et de la
seconde étape et leurs clés précédentes, clé du LLM) est donné par `X_FILE`, le chemin d'un
fichier qui contient la valeur : init les fait pointer vers `/run/secrets/`. Les sauts de ligne
finaux sont retirés. Définir les deux formes, ou un fichier que Studio ne peut pas lire, arrête
Studio au démarrage en nommant le paramètre. Les agents de coffre-fort (OpenBao, Vault,
Infisical) peuvent écrire les fichiers de `secrets/` à votre place. Sur Kubernetes, montez le
secret en volume et faites pointer `X_FILE` vers le fichier. Le Runtime accepte la même forme
pour ses secrets
([guide de configuration](https://github.com/youmssi/donka-runtime/blob/develop/docs/configuration.md)).

Derrière un proxy inverse, définissez aussi `DONKA_TRUSTED_PROXIES` avec son adresse (ou le
réseau Docker, par exemple `172.16.0.0/12`) : la connexion et la réinitialisation du mot de passe
sont limitées par adresse cliente, et sans ce paramètre tous les clients partagent celle du proxy.

Les administrateurs démarrent des projets à partir des packs de [packs/](../packs/README.md), que
l'image fournit dans `/srv/packs`. Pour proposer les vôtres, montez un dossier de packs et
indiquez-le dans `DONKA_PACKS_DIR` ; Studio ne démarre pas si l'un d'eux est invalide, et le nomme.

**Licence.** Donka envoie à chaque installation un fichier de licence qui nomme l'organisation,
les jours de validité et les modules inclus (explications, connecteurs, analyse, assistant de rédaction). Studio le
vérifie sans accès réseau, au démarrage puis chaque jour. Donnez son chemin quand init le
demande, ou copiez-le dans `secrets/licence.json`, mettez `licence: true` dans `donka.yaml` et
lancez `init --config donka.yaml`.

- **Sans fichier de licence**, Studio fonctionne en évaluation : tout marche, mais les releases
  ne peuvent pas aller en production.
- **À partir de trente jours avant la fin**, les administrateurs voient un avis.
- **Après le dernier jour**, ou si le fichier a été modifié ou émis pour une autre
  installation, Studio reste consultable et exportable mais refuse les nouvelles versions et
  releases, et dit pourquoi. Le journal nomme le fichier et la raison.
- **Les décisions ne sont jamais touchées :** le Runtime ne lit pas les licences et continue de
  servir les règles publiées.

Pour installer une nouvelle licence, remplacez `secrets/licence.json` et rechargez-le sans redémarrage :

```bash
docker compose kill -s HUP app
```

Un module que la licence n'inclut pas est masqué dans Studio, et ses actions sont refusées avec
un message qui le nomme.

**Modules.** Dans la limite de la licence, un opérateur désactive un module, ou le réactive, sur
le serveur ; le changement prend effet au redémarrage de Studio :

```bash
docker run --rm -u "$(id -u):$(id -g)" -v "$PWD:/install" -w /install \
  ghcr.io/youmssi/donka-studio:<installed version> donka-admin modules disable connectors
docker compose up -d app
```

`donka-admin modules` seul les liste ; `enable` les réactive. Le changement est écrit dans
`donka.yaml` (`modules: [explain, analysis]`, tous quand il est absent). Un module désactivé est
masqué et refusé comme un module hors licence, et ses données sont conservées : les décisions qui
appellent un connecteur restent lisibles, et reviennent quand il est réactivé. Studio inscrit
chaque changement au journal d'audit au démarrage qui l'applique ; **Paramètres** montre l'état
de chaque module.

PostgreSQL prend son mot de passe, `secrets/postgres_password`, à la création de ses données
(la section 5 explique comment le changer ensuite).

Le Runtime de staging envoie ses décisions au journal des décisions de Studio avec un jeton que
Studio crée à son premier démarrage, listé comme *Staging Runtime (installed)* parmi les jetons
du journal. Pour le remplacer, révoquez-le dans Studio, puis supprimez le fichier et
redémarrez ; Studio en crée un nouveau :

```bash
docker run --rm -v donka_wiring:/wiring alpine rm /wiring/staging-decision-log-token
docker compose restart app runtime
```

Le Runtime de staging lit ses paramètres dans `runtime.env`, qu'init écrit ; ajoutez-en d'autres
dans `docker-compose.override.yml` (sous `runtime:`). Ils sont décrits dans son
[guide de configuration](https://github.com/youmssi/donka-runtime/blob/develop/docs/configuration.md).
Un Runtime de production tourne en général sur une autre machine : Studio et ses Runtimes
partagent alors un stockage S3 (le vôtre, ou [SILO](https://github.com/pgsty/silo)) au lieu du
volume `releases`.

**Secrets des connecteurs.** Les nœuds connecteurs d'une décision nomment leurs secrets ; le
Runtime lit chaque valeur dans le fichier désigné par `DONKA_SECRET_<NOM>_FILE` (ou dans
`DONKA_SECRET_<NOM>`). Un service qui demande un jeton OAuth2 a besoin de son secret client ; un
service qui exige le TLS mutuel a besoin d'un certificat client, de sa clé et, pour une AC
privée, du bundle de l'AC. Listez les noms dans `donka.yaml`, écrivez chaque valeur dans
`secrets/connector_<nom>` (en minuscules), puis lancez `init --config donka.yaml` :

```yaml
# donka.yaml
connector_secrets:
  - BUREAU_API_KEY          # secrets/connector_bureau_api_key : une clé d'API dans un en-tête
  - CBS_CLIENT_SECRET       # identifiants client OAuth2
  - CBS_CLIENT_CERT         # TLS mutuel, PEM
  - CBS_CLIENT_KEY
  - CBS_CA
connector_hosts:            # où le Runtime peut envoyer chaque secret, et nulle part ailleurs
  BUREAU_API_KEY: [api.bureau.cm]
  CBS_CLIENT_SECRET: [cbs.bank.internal:8443, login.bank.internal]   # service et point de jeton
  CBS_CLIENT_CERT: [cbs.bank.internal:8443, login.bank.internal]
  CBS_CLIENT_KEY: [cbs.bank.internal:8443, login.bank.internal]
  CBS_CA: [cbs.bank.internal:8443, login.bank.internal]
connector_open_hosts:       # services appelés par des connecteurs sans secret
  - rates.beac.int
```

**Où les connecteurs peuvent appeler.** Le Runtime n'appelle que les hôtes de ces listes, et
n'envoie un secret qu'aux hôtes listés pour lui, quelle que soit l'URL écrite par l'auteur d'une
règle ; il ne suit jamais une redirection. Chaque secret de connecteur a besoin de ses hôtes :
`init` refuse un secret sans liste. Un hôte est un nom (tout port) ou `hôte:port`. Un secret
client OAuth2 va au point de jeton et au service : listez les deux. `init` écrit les listes pour
le Runtime dans `CONNECTORS__ALLOWED_HOSTS` et `CONNECTORS__HOSTS__<NOM>`. Un appel vers un hôte
non listé échoue, ou se replie, et sa trace nomme le paramètre à ajouter. La clé de la démo ne
va qu'à son faux bureau.

**Mettre à niveau une installation avec connecteurs.** Un Runtime de cette version refuse tout
appel de connecteur tant qu'il n'a pas les listes. Juste après `donka-admin upgrade` vers cette
version, ajoutez à `donka.yaml` `connector_hosts` pour chaque secret de `connector_secrets` (et
`connector_open_hosts` si besoin), puis lancez `donka-admin init --config donka.yaml` de cette
version et redémarrez le Runtime. Prévoyez la mise à niveau dans un créneau où les appels de
connecteurs en préproduction peuvent échouer quelques minutes.

Les paramètres de chaque méthode, et la façon dont les échecs sont signalés, sont dans le
[guide des connecteurs](https://github.com/youmssi/donka-runtime/blob/develop/docs/connectors.md)
du Runtime. Redémarrez le Runtime après avoir remplacé un certificat.

### Images publiées

Chaque version publie des images signées sur GitHub Container Registry, avec un SBOM et une
attestation de provenance : `ghcr.io/youmssi/donka-studio` (privée : Donka remet à chaque client
un jeton de lecture) et `ghcr.io/youmssi/donka-runtime` (publique). `edge` suit le développement,
pour la préproduction et les démonstrations seulement. Vérifiez une image avant de la lancer, avec
[cosign](https://docs.sigstore.dev/cosign/system_config/installation/) et la clé publique de
chaque dépôt : celle de Studio, `cosign.pub`, dans ce dépôt ; celle du Runtime dans
[donka-runtime](https://github.com/youmssi/donka-runtime/blob/main/cosign.pub), enregistrée ici
sous le nom `runtime-cosign.pub`. Aucun accès réseau à un journal de transparence n'est
nécessaire :

```bash
echo "$DONKA_REGISTRY_TOKEN" | docker login ghcr.io -u <votre utilisateur GitHub> --password-stdin
cosign verify --key cosign.pub --insecure-ignore-tlog ghcr.io/youmssi/donka-studio:1.5.0
cosign verify --key runtime-cosign.pub --insecure-ignore-tlog ghcr.io/youmssi/donka-runtime:1.5.0
docker buildx imagetools inspect ghcr.io/youmssi/donka-studio:1.5.0 --format '{{ json .SBOM }}'
```

### Versions candidates signées

Les versions candidates sont des préversions signées et distinctes, réservées à la préproduction
isolée. L'opérateur promeut d'abord le code Phase 1 validé vers `main`, avec la pull request de
promotion habituelle : GitHub n'expose le lancement manuel d'un workflow qu'après l'arrivée de son
fichier sur la branche par défaut. Lancez ensuite le workflow Runtime sur `develop`, puis Studio
sur `develop` avec cette version candidate du Runtime, puis le CLI sur `develop` ; chaque dépôt
utilise sa propre version `X.Y.Z-rc.N`. Le workflow Studio teste l'installation avec les condensats
exacts des images Studio et Runtime et les consigne dans son manifeste. Vérifiez une image par son
condensat avec le `cosign.pub` de son dépôt ; vérifiez le paquet CLI avec le `cosign.pub` du dépôt
CLI et le fichier `.sig` joint. Les versions candidates ne modifient ni `edge`, ni `latest`, ni les alias
des versions stables et ne sont pas des versions de production. Si un workflow échoue après la
création de son brouillon ou de son tag, corrigez la cause et utilisez le numéro `-rc.N` suivant ;
ne réutilisez jamais ce tag. Les versions immuables GitHub doivent être activées dans les trois
dépôts.

### Sans accès à Internet

Chaque version est aussi livrée en paquet hors ligne, `donka-<version>-offline.tar`, joint à la
version : Studio, la dernière version du Runtime et toutes les autres images que l'installation
lance (celles de la démonstration comprises), pour des serveurs linux/amd64. Son `SHA256SUMS` est
signé avec la même clé que les images. Copiez le paquet sur le serveur, puis vérifiez-le avec un
`cosign.pub` obtenu auprès de Donka, jamais celui du paquet ; `openssl` remplace cosign :

```bash
tar -xf donka-1.5.0-offline.tar && cd donka-1.5.0-offline
openssl dgst -sha256 -verify cosign.pub -signature <(base64 -d SHA256SUMS.sig) SHA256SUMS
sha256sum -c SHA256SUMS
docker load -i images.tar.gz
```

Installez ensuite comme à la section 1, sans connexion au registre, avec les versions qu'indique
le `README.txt` du paquet, `donka-admin init --offline` (Studio ne cherche alors jamais de
nouvelle version) et `docker compose up -d --pull never`. `images.txt` donne chaque image
avec le condensat du registre que couvre sa propre signature. La CI installe depuis un paquet,
toutes les images supprimées au préalable, à chaque changement.

**Cinq minutes.** Sur le runner `ubuntu-latest` de GitHub (4 vCPU, 16 Go), la machine de
référence, le téléchargement des images, `donka-admin init --demo` et `docker compose up`
mènent à une décision du Runtime enregistrée dans Studio en moins de cinq minutes. La CI le
mesure après chaque image publiée et échoue au-delà.

### Surveiller la population (DNK-57)

Un propriétaire de projet peut prendre un **instantané de stabilité** : la répartition des
décisions semaine par semaine, et l'écart de la population entre une période de référence et une
période récente. L'indice d'écart est celui que publient les équipes risque, appelé PSI sur un
score et CSI sur une entrée ; l'arithmétique est la même dans les deux cas. En dessous de
`DONKA_STABILITY_STABLE_BELOW` la population est lue comme stable, à partir de
`DONKA_STABILITY_SHIFTED_AT` comme ayant changé, 0,1 et 0,25 étant les valeurs publiées par
défaut. Un instantané conserve les seuils et le plancher de tranche avec lesquels il a été mesuré,
afin qu'une lecture faite des mois plus tard reste interprétable.

Les tranches comptant moins d'enregistrements que `DONKA_STABILITY_MINIMUM_BIN` sont masquées et
comptées plutôt qu'affichées : une tranche ne peut pas désigner une seule personne. Cinq est la
plus petite cellule usuelle en contrôle de divulgation ; une installation servant une population
restreinte devrait l'augmenter. Une tranche devenue vide est conservée : elle ne désigne personne
et constitue précisément l'écart qu'il faut voir. Une période comptant trop peu d'enregistrements
l'indique au lieu d'afficher un nombre qui se lirait comme « stable ».

Avec `DONKA_STABILITY_ALERTS=true`, une mesure passant dans une bande plus défavorable prévient
les propriétaires du projet par courriel, une seule fois, via la même file d'attente que les
courriels d'approbation : SMTP doit donc fonctionner. Le propriétaire n'est pas prévenu à nouveau
avant que la mesure ne se dégrade encore ; le silence ne signifie pas un retour à la normale. Les
alertes sont désactivées sauf si la variable est définie.

Un instantané ne contient que des effectifs, des parts et des indices — jamais une valeur
déchiffrée ni un identifiant d'enregistrement : il survit donc aux enregistrements qu'il a mesurés
et n'a pas besoin d'être purgé lorsque ceux-ci atteignent leur limite de conservation. La lecture
des enregistrements est journalisée une fois par période, et non une fois par enregistrement.

Ce qu'un instantané ne dit pas : un écart ne prouve pas qu'il y a un problème et ne mesure pas le
risque. Les refus passés n'ont pas d'historique de remboursement ; l'instantané mesure le volume
et la répartition, et signale que les personnes concernées ne sont plus celles sur lesquelles les
règles ont été calibrées.

### Les politiques qui prennent effet à une date (DNK-78)

Une banque publie une politique de crédit effective à un instant donné : les règles changent à
minuit le premier du mois, pas quand quelqu'un déploie. La demande de production accepte une
**date d'effet** facultative, et le second propriétaire approuve la version et sa date ensemble —
la date fait partie de ce qui est approuvé.

Studio publie l'artefact dès l'approbation, avec l'instant. Le Runtime le charge, continue de
servir ce qu'il détient déjà, et bascule au premier rafraîchissement après l'instant. **La
bascule n'a besoin de rien venant de Studio** : une panne ici, ou un stockage d'objets
injoignable, ne peut pas retarder la prise d'effet. Cela suppose aussi un Runtime au moins à la
version qui comprend la date ; un plus ancien applique la politique dès sa publication.

L'environnement affiche la version en attente, avec son instant et le fuseau dans lequel la date
a été écrite, et indique que c'est le Runtime qui bascule — donc si une politique ne prend pas
effet, regardez le Runtime et son horloge, pas Studio.

Une date déjà passée est refusée : la publier prendrait effet immédiatement, ce qui est un
déploiement et non une programmation. Jusqu'à l'instant, c'est la version précédente qui décide,
et un retour arrière ou une nouvelle demande se compare à celle-là.

Un propriétaire peut **annuler** une programmation depuis l'environnement. L'annulation publie à
nouveau la version en service sans date, ce que le Runtime lit pour abandonner celle qu'il
détenait ; quand rien n'est encore en service, l'artefact en attente est retiré.

La programmation, l'annulation et le passage de l'instant sont journalisés
(`release.scheduled`, `release.schedule_cancelled`, `release.schedule_applied`). Le dernier n'a
pas d'auteur : c'est l'horloge qui a agi, pas une personne.

### Les règles comme document (DNK-79)

Tout membre d'un projet peut exporter une version en **document de politique** : un PDF des
règles que porte cette version, depuis la liste des releases. Il est écrit dans la langue dans laquelle le lecteur
lit Studio — l'interface l'envoie, car la langue d'un compte n'est pas toujours celle que son
titulaire lit aujourd'hui — ou dans celle demandée par `?language=en` ou `?language=fr` ; un
client d'API qui n'en demande aucune obtient celle du compte. Il est enregistré sous
`policy-<version>.pdf`.

Le document indique la version, qui l'a créée, quand, et dans quels environnements elle est en
service — ou qu'elle ne l'est nulle part. Viennent ensuite les approbations qui l'ont libérée,
avec qui a demandé, qui a décidé, la justification qu'une version lisant une caractéristique
protégée doit porter (DNK-71) et le motif d'un refus. Chaque décision suit, avec le contrat
qu'une demande doit porter, ses règles, l'historique de ses versions jusqu'à celle que cette
version a figée, et le résultat de ses scénarios.

Les tables de décision sont écrites ligne par ligne, dans l'ordre où elles sont lues, avec leur
politique de correspondance ; les expressions sont écrites telles quelles. **Une partie d'une
décision qui n'est pas détaillée est nommée avec son type plutôt qu'omise**, pour qu'un lecteur
sache toujours qu'elle existe. Un document qui tairait une partie de la politique serait pire
qu'un document qui dit ce qu'il ne montre pas.

L'export est journalisé (`release.document_exported`) avec la version, les environnements où elle
était en service et la langue, et le document porte l'instant qui a été enregistré, pour qu'un
fichier retrouvé plus tard puisse être rattaché à l'export qui l'a produit.

### Procédures scannées, photos et tableaux (DNK-121)

L'assistant de rédaction tire les règles de la bibliothèque de documents du projet. Studio lit
lui-même un PDF avec du texte, un fichier Word, du Markdown et du texte brut. Les procédures d'une
banque sont souvent des scans, des photos de pages ou de longs tableaux, et Studio seul refuse un
fichier sans texte plutôt que de deviner. Deux lecteurs, tous deux facultatifs et tous deux sur vos
propres serveurs, prennent ces fichiers :

- **Docling** (`donka-admin init --document-reader`, ou le profil Compose `documents` et
  `DONKA_DOCUMENT_READER_URL`) : un lecteur de documents libre (IBM Research, Linux Foundation AI
  & Data) qui lit tous les formats avec sa propre reconnaissance de texte, en français et en
  anglais, et garde les tableaux en tableaux. Son image pèse environ 4,4 Go et n'est pas dans le
  paquet hors ligne : chargez-la depuis votre propre miroir et réglez `DONKA_DOCLING_IMAGE`.
  Docling répond avec le document entier ; Studio l'attend `DONKA_DOCUMENT_READER_TIMEOUT_SECONDS`
  (300) secondes et lit le fichier lui-même quand Docling échoue ou ne répond pas.
- **Un modèle de vision** (`DONKA_DOCUMENT_VISION_MODEL`, sur le service des explications) : pour
  un scan ou une photo qui n'a donné aucun texte, Studio envoie au modèle une page à la fois,
  60 pages au plus, et lui demande le texte de la page en Markdown, tableaux compris. Avec Ollama en
  local, `qwen2.5vl:7b` est un choix gratuit ; avec une API payante, le scan quitte votre réseau :
  choisissez-le en connaissance de cause.

Chaque version note qui l'a lue (Studio, Docling ou le modèle de vision) et combien de texte chaque
page a donné. Une page qui n'a presque rien donné est **signalée** : la bibliothèque indique combien
de pages vérifier et les nomme, car une règle tirée d'une page que personne n'a pu lire aurait l'air
aussi fondée que les autres. Docling ne dit pas à quel point sa reconnaissance est sûre : le
signalement se fonde sur le texte obtenu, pas sur un score de confiance. Les documents restent
scellés et audités comme avant ; l'audit nomme le lecteur et les pages signalées.

### Les réponses de l'assistant au fil de l'eau (DNK-119)

L'assistant affiche sa réponse à mesure que le modèle l'écrit : avec un modèle local sur un
processeur ordinaire, une réponse prend 30 à 60 secondes, et les premiers mots arrivent en une ou
deux secondes. Studio demande au modèle une réponse en flux (l'API Messages comme le protocole
compatible OpenAI le permettent) et la transmet en événements serveur, au format de flux de
messages de l'AI SDK (`POST /api/v1/projects/{id}/conversation/stream`). Il vérifie toujours la
réponse entière avant de la garder, et l'écran affiche alors la réponse gardée avec ses sources.
**Arrêter** ferme la connexion et Studio cesse d'interroger le modèle ; la question reste dans la
conversation.

Pendant qu'il travaille, l'assistant affiche ses étapes avec les secondes de chacune : lecture de
la décision, réflexion du modèle, rédaction de la réponse, puis vérification par Studio. La
réflexion d'un modèle qui raisonne (Qwen 3, DeepSeek R1, la réflexion étendue de Claude) est
transmise comme parties de raisonnement de l'AI SDK, à partir du champ `reasoning` ou
`reasoning_content` du protocole compatible OpenAI (Ollama, vLLM), de la réflexion de l'API
Messages, ou des balises `<think>` au début de la réponse. L'écran la montre ouverte pendant
qu'elle arrive et la replie quand la réponse commence ; elle n'est jamais gardée, auditée ni
vérifiée. Dans le champ de question, les flèches haut et bas reprennent les questions posées
pendant la session. La conversation défile d'elle-même : une question se place en haut, la réponse
est suivie pendant qu'elle s'écrit, et qui remonte garde sa place, avec un bouton pour revenir au
dernier message.

Un proxy inverse devant Studio doit transmettre les événements au fil de l'eau plutôt que garder
la réponse jusqu'à la fin. Studio envoie `X-Accel-Buffering: no`, que nginx respecte ; pour un
autre proxy, désactivez la mise en mémoire tampon des réponses sur ce chemin. Son délai de lecture
doit aussi dépasser `DONKA_EXPLAIN_TIMEOUT_SECONDS`, que Studio attend pour chaque morceau d'une
réponse en flux (et pour la totalité d'une réponse qui n'est pas en flux). Un modèle sur un
processeur plutôt qu'un GPU peut mettre plusieurs minutes à commencer : mettez 600.

## 2. Test de fumée après chaque déploiement

`scripts/smoke.sh` vérifie que Studio répond et joint sa base de données, que le moteur de
décision simule, et que le Runtime évalue une version publiée par ce Studio.

```bash
STUDIO_URL=http://localhost:8080 RUNTIME_URL=http://localhost:8090 \
DONKA_SMOKE_EMAIL=admin@donka.local DONKA_SMOKE_PASSWORD='...' \
scripts/smoke.sh
```

```
Studio http://localhost:8080
  ok    health
  ok    ready (database reachable)
  ok    version 1.4.0
  ok    simulate (95µs)
Runtime http://localhost:8090
  ok    health
  ok    evaluate donka-smoke/smoke/double on staging
smoke: Studio and the Runtime are working
```

Le compte doit pouvoir créer des projets. L'évaluation utilise son propre projet,
`donka-smoke` : le premier passage le crée avec une petite décision et le déploie en staging ;
les passages suivants le réutilisent. Chaque passage crée un jeton Runtime et le révoque avant
de se terminer. Une vérification qui échoue affiche `FAIL` avec la raison et termine avec un
code non nul : le script peut donc conditionner un pipeline de déploiement.

| Variable | Défaut | Signification |
| --- | --- | --- |
| `STUDIO_URL`, `RUNTIME_URL` | obligatoire | Les adresses de Studio et du Runtime |
| `DONKA_SMOKE_EMAIL`, `DONKA_SMOKE_PASSWORD` | obligatoire | Le compte avec lequel le script se connecte |
| `DONKA_SMOKE_PROJECT` | `donka-smoke` | La clé du projet de test |
| `DONKA_SMOKE_ENVIRONMENT` | `staging` | L'environnement que sert le Runtime à `RUNTIME_URL` |
| `DONKA_SMOKE_WAIT_SECONDS` | `90` | Combien de temps attendre que le Runtime prenne un déploiement |

Pour vérifier un Runtime de production, définissez `DONKA_SMOKE_ENVIRONMENT=production`. Les
déploiements en production demandent une approbation : approuvez une fois la version du projet
de test dans Studio.

## 3. Sauvegarder

Sauvegardez trois choses, ensemble : la base de données, le volume des versions et le dossier
de l'installation (`donka.yaml`, `.env`, `runtime.env` et `secrets/`). Les fichiers comptent,
pas seulement les secrets : `runtime.env` contient la moitié publique de la clé de signature
des artefacts, et une restauration qui associe la base de la source aux paramètres d'une autre
installation ne peut pas vérifier ce que la source a publié.

```bash
mkdir -p backups
stamp=$(date +%Y%m%d-%H%M)

# La base : projets, décisions, versions, approbations, audit et journal des décisions
# (ses partitions mensuelles comprises).
docker compose exec -T postgres pg_dump -U donka -Fc donka > "backups/donka-$stamp.dump"

# Le volume des versions : ce que servent les Runtimes.
docker run --rm -v donka_releases:/releases:ro -v "$PWD/backups:/backups" alpine \
  tar -czf "/backups/releases-$stamp.tar.gz" -C /releases .
```

Gardez une copie de `secrets/` dans votre coffre à secrets. **Sans la clé du journal des
décisions (`secrets/decision_log_key` et, après un renouvellement, ses clés précédentes), le
journal des décisions est illisible**, même depuis une sauvegarde. **Sans la clé de la seconde
étape (et ses clés précédentes), personne ayant une seconde étape de connexion ne peut se connecter** après une
restauration : conservez-la aussi avec les sauvegardes. **Sans la clé de l'index des personnes,
personne ne peut être retrouvé par ses identifiants** dans un journal restauré, tant qu'il n'a
pas été indexé de nouveau avec une nouvelle clé (ci-dessous).

Copiez les sauvegardes hors du serveur et testez une restauration régulièrement. Pour
restaurer, Studio arrêté :

```bash
docker compose stop app runtime
docker compose exec -T postgres pg_restore -U donka -d donka --clean --if-exists < backups/donka-<stamp>.dump
docker run --rm -v donka_releases:/releases -v "$PWD/backups:/backups" alpine \
  sh -c "rm -rf /releases/* && tar -xzf /backups/releases-<stamp>.tar.gz -C /releases"
docker compose up -d app runtime
```

Sur un serveur de remplacement, partez du dossier d'installation sauvegardé (avec ses
`secrets/`), laissez `docker compose up` créer des volumes vides, puis restaurez la base et
le volume des versions comme ci-dessus.

**Point de reprise et temps de reprise.** Avec une sauvegarde par jour, le pire cas perd les
décisions d'une journée : l'objectif de point de reprise est de **24 heures**, et chaque
enregistrement de la sauvegarde revient — dans la répétition de cette procédure par Donka,
aucun ne manquait. Visez un objectif de temps de reprise d'**une heure**, du début de la
restauration jusqu'au test de fumée (section 2) vert ; la part qu'il vous faut grandit avec
le journal des décisions. Donka répète toute la procédure sur une installation isolée avant
de la publier (`scripts/rehearse-restore.sh` : installation neuve, un pack transféré vers une
seconde installation, sauvegarde, restauration, connexion avec une seconde étape sur les
données restaurées, montée de version, version cassée qui se replie, deux Runtimes derrière
un répartiteur). Mesuré là, sur une installation de démonstration : sauvegarde 4 secondes,
Studio qui répond 24 secondes après le début de la restauration, le reste de l'heure en
contrôles. Répétez la vôtre une fois et écrivez vos chiffres à côté de ceux-ci : ce sont les
vôtres, pas ceux-ci, que votre direction vous demandera de tenir.

## 4. Mettre à jour

Studio prévient les administrateurs quand une nouvelle version est publiée : il interroge GitHub
une fois par jour, et jamais avec `DONKA_UPDATE_CHECK=false` (que pose `donka-admin init
--offline`). Lisez d'abord les notes de version ([releases](https://github.com/youmssi/donka/releases)), puis
laissez `donka-admin upgrade` faire le reste. Lancez-le avec l'image de la version **installée
aujourd'hui**, dans le dossier de l'installation, qui doit contenir la clé publique de Studio
sous le nom `cosign.pub` et celle du Runtime sous le nom `runtime-cosign.pub` (chacune tirée de
son dépôt) :

```bash
docker run --rm -u "$(id -u):$(id -g)" --group-add "$(stat -c %g /var/run/docker.sock)" \
  -v /var/run/docker.sock:/var/run/docker.sock -v "$PWD:/install" -w /install \
  -e DONKA_REGISTRY_USER -e DONKA_REGISTRY_TOKEN \
  ghcr.io/youmssi/donka-studio:1.5.0 donka-admin upgrade 1.6.0 --runtime-version 1.4.0
```

1. **Vérifier.** La nouvelle image de Studio est contrôlée avec `cosign.pub` et celle du
   Runtime avec `runtime-cosign.pub` avant toute utilisation ; une image qui ne se vérifie pas est refusée. `DONKA_REGISTRY_USER` et
   `DONKA_REGISTRY_TOKEN` contiennent le jeton de lecture que Donka vous remet pour l'image de
   Studio.
2. **Contrôler la compatibilité.** Chaque version indique depuis quelles versions installées
   elle met à jour et quel Runtime elle demande, dans un fichier que porte son image. Une
   installation qu'elle refuse reste telle quelle : passez d'abord par la version que nomment les
   notes, ou ajoutez `--runtime-version`.
3. **Sauvegarder** dans `backups/<heure>/` : la base (`donka.dump`), les volumes des versions
   publiées et du raccordement (`volumes.tar.gz`), `donka.yaml`, `secrets/`, `.env`,
   `runtime.env` et `docker-compose.yml`.
4. **Mettre à jour le Runtime, puis Studio** : les nouvelles versions vont dans `donka.yaml`,
   et les fichiers sont réécrits à partir de lui avec le `docker-compose.yml` de la nouvelle
   version (gardez vos propres changements dans `docker-compose.override.yml`). Après
   chacun, le test de fumée : Studio prêt (base joignable, migrations appliquées), les deux
   services sur les images vérifiées, le Runtime en bonne santé.
5. **Si un contrôle échoue**, les versions précédentes, la base, les volumes et les fichiers
   reviennent de la sauvegarde, et sont contrôlés de la même façon.

**Une nouvelle version majeure de PostgreSQL.** Quand le `docker-compose.yml` de la nouvelle
version nomme une version majeure plus récente de PostgreSQL (la base fournie est PostgreSQL 18),
la mise à jour déplace aussi la base : Studio s'arrête avant la sauvegarde, le nouveau PostgreSQL
démarre sur son propre volume (`donka_postgres_<majeure>`) et reçoit la sauvegarde, puis le
Runtime et Studio sont mis à jour comme ci-dessus. Le volume de la version précédente reste tel
quel : un contrôle qui échoue y revient. Une fois la nouvelle version éprouvée, supprimez-le avec
`docker volume rm donka_postgres_<ancienne majeure>`. Studio refuse de démarrer sur un PostgreSQL
antérieur à 18, et `donka-admin doctor` indique la version utilisée.

Chaque exécution écrit un rapport dans `upgrades/<heure>-<de>-to-<vers>.txt` (et `.json`), pour
votre registre des changements : versions, condensats des images, chaque étape et ce qui a
échoué. Le code de sortie donne le résultat : 0 mis à jour, 3 refusé (rien n'a changé), 4 revenu
en arrière, 5 la restauration a échoué aussi (le rapport et la sauvegarde disent où en sont les
choses). Lancez ensuite le test de fumée complet (section 2).

**À la main.** Sans `donka-admin upgrade` :

1. Quand une version change le format des artefacts ou l'API du Runtime, mettez d'abord le
   Runtime à jour.
2. Sauvegardez (section 3). Les migrations de la base ne vont que vers l'avant : le retour
   arrière, c'est la sauvegarde.
3. Indiquez les nouvelles versions dans `donka.yaml` (`images.studio`, et `images.runtime`
   quand les notes de version en nomment une), lancez `donka-admin init --config donka.yaml`
   avec l'image de la **nouvelle** version, vérifiez les images (*Images publiées*), puis
   récupérez-les et redémarrez :

   ```bash
   docker compose pull && docker compose up -d
   ```

   Studio applique les migrations en attente au démarrage (`DONKA_DB_MIGRATE=true`).
4. Vérifiez : `curl -s localhost:8080/api/v1/version`, puis le test de fumée (section 2).
5. Si le journal de Studio indique que des enregistrements ne sont pas encore indexés (après la
   mise à jour qui permet aux propriétaires de retrouver les décisions d'une personne, DNK-75),
   indexez-les ; la commande tourne à côté de Studio et peut être arrêtée puis relancée :

   ```bash
   docker compose exec app donka-app decision-log index-people
   ```

**Mises à jour sans surveillance** (installations de préproduction et de démonstration
seulement, désactivées par défaut). Préparez l'installation avec son rôle et une fenêtre
hebdomadaire, à l'heure du serveur :

```yaml
# donka.yaml, puis : donka-admin init --config donka.yaml
role: staging
auto_upgrade: Sun 02:00-04:00
```

L'assistant demande aussi la fenêtre (en options : `--role staging --auto-upgrade "Sun
02:00-04:00"`) ; elle active le service `auto-upgrade`.
Gardez `cosign.pub` et `runtime-cosign.pub` dans le dossier. Le service `auto-upgrade` regarde alors toutes
les cinq minutes. Une fois par fenêtre, il met à jour vers la dernière version de la même version
majeure, exactement comme `donka-admin upgrade` : vérifiée, sauvegardée, contrôlée, ramenée en
arrière en cas d'échec, consignée dans `upgrades/`. Une nouvelle version majeure est seulement
annoncée ; mettez-la à jour à la main. Une installation de production (le rôle par défaut) ne se
met jamais à jour seule : init refuse la fenêtre, et le service ne fait rien. `donka-admin
auto-upgrade --once` regarde une fois, maintenant. Le service pilote Docker, il tourne donc en
root, et ses sauvegardes et rapports appartiennent à root.

## 5. Renouveler les secrets

Prévoyez une courte fenêtre de maintenance pour les mots de passe : les services redémarrent.

**Mot de passe de la base**

```bash
new=$(openssl rand -hex 24)
docker compose exec postgres psql -U donka -c "ALTER USER donka PASSWORD '$new'"
printf '%s' "$new" > secrets/postgres_password
printf 'postgres://donka:%s@postgres:5432/donka' "$new" > secrets/database_url
docker compose up -d --force-recreate app
```

**Clés du stockage**, quand les versions vont dans un stockage S3 : changez la clé dans le
stockage, écrivez les nouvelles valeurs dans `secrets/storage_access_key_id` et
`secrets/storage_secret_access_key` (le Runtime de staging lit les mêmes fichiers ; changez les
clés `AWS_*` des autres Runtimes), puis redémarrez-les. Le volume `releases` n'a pas de clés.

**Identifiants du serveur de messagerie** : écrivez la nouvelle URL dans `secrets/smtp_url`,
puis `docker compose restart app`.

**Jetons Runtime, CI et journal des décisions** : ils se créent dans Studio. Créez un nouveau
jeton, donnez-le au système qui l'utilise, vérifiez que ce système fonctionne, puis révoquez
l'ancien. Chaque étape est dans le journal d'audit.

Studio lit ses clés dans `secrets/` ; leurs clés précédentes vont aussi dans des fichiers de ce
dossier. Avant le premier renouvellement, créez-les vides (`touch
secrets/decision_log_previous_keys secrets/second_step_previous_keys`) et nommez-les dans
`docker-compose.override.yml` :

```yaml
# docker-compose.override.yml
services:
  app:
    environment:
      DONKA_DECISION_LOG_PREVIOUS_KEYS_FILE: /run/secrets/decision_log_previous_keys
      DONKA_SECOND_STEP_PREVIOUS_KEYS_FILE: /run/secrets/second_step_previous_keys
```

**Clé du journal des décisions** : les enregistrements sont chiffrés avec la clé de
`secrets/decision_log_key`. Remplacez-la si elle a pu fuiter, si une personne qui la connaissait
part, ou si vous avez démarré avec une clé publique par défaut (le `docker-compose.yml` de la
construction depuis les sources en contient). Chaque
enregistrement indique la clé qui l'a chiffré, donc rien n'est perdu :

1. Générez une nouvelle clé : `openssl rand -base64 32`.
2. Déplacez la valeur actuelle dans `secrets/decision_log_previous_keys` (plusieurs clés sont
   séparées par des virgules) et écrivez la nouvelle clé dans `secrets/decision_log_key`.
   Ne supprimez pas l'ancienne valeur : les enregistrements chiffrés avec elle ne seraient plus
   lisibles.
3. `docker compose up -d --force-recreate app`. Studio chiffre les nouveaux enregistrements avec la nouvelle clé
   et lit toujours les anciens avec la précédente ; son journal liste les clés encore utilisées.
4. Rechiffrez les anciens enregistrements avec la nouvelle clé :

   ```bash
   docker compose exec app donka-app decision-log reseal
   ```

   La commande avance par lots de 500, chacun inscrit au journal d'audit du projet
   (*Décisions enregistrées rechiffrées*). Elle peut être arrêtée puis relancée : elle reprend
   avec les enregistrements restants. Si elle nomme une clé manquante, ajoutez d'abord cette clé
   à `secrets/decision_log_previous_keys`.
5. Quand elle indique qu'aucun enregistrement n'utilise plus l'ancienne clé, retirez-la de
   `secrets/decision_log_previous_keys` et redémarrez de nouveau Studio.

Les sauvegardes faites avant le rechiffrement contiennent encore des enregistrements chiffrés
avec l'ancienne clé : gardez l'ancienne clé avec ces sauvegardes, dans votre coffre à secrets,
jusqu'à leur expiration. Si la clé a fuité, restreignez aussi l'accès à la base et à ses
sauvegardes : la clé seule ne donne pas accès aux enregistrements.

**Clé de la seconde étape** : les secrets des applications d'authentification sont scellés avec
`secrets/second_step_key`. Pour la remplacer, déplacez la valeur actuelle dans
`secrets/second_step_previous_keys`, écrivez la nouvelle clé et lancez
`docker compose up -d --force-recreate app`.
Chaque secret est rescellé avec la nouvelle clé à la prochaine connexion de son titulaire ; gardez
l'ancienne clé jusqu'à ce que chacun se soit connecté une fois (ou qu'un administrateur ait
réinitialisé la seconde étape des autres).

**Clé de l'index des personnes** : les identifiants (numéro national, téléphone…) sont retrouvés
grâce à des empreintes calculées avec `secrets/person_index_key` ; il n'y a pas de clé
précédente. Pour la remplacer, écrivez la nouvelle clé, videz l'index et indexez de nouveau le journal,
Studio arrêté :

```bash
docker compose stop app
docker compose exec postgres psql -U donka -c "TRUNCATE decision_record_people; \
  UPDATE decision_record_people_backfill SET received_before = now(), after_evaluated_at = NULL, \
  after_id = NULL, finished_at = NULL"
docker compose up -d app
docker compose exec app donka-app decision-log index-people
```

**Mots de passe des personnes** : chacun change le sien avec *Mot de passe oublié ?* sur la
page de connexion.

**Connexion en deux étapes** : chacun peut l'activer dans *Compte*, avec n'importe quelle
application d'authentification (codes de six chiffres renouvelés toutes les 30 secondes).
`DONKA_MFA_REQUIRED=privileged` l'impose aux administrateurs et aux propriétaires de projet, `all`
à tout le monde ; ils la configurent juste après leur mot de passe à leur prochaine connexion. Une
personne qui a perdu son téléphone se connecte avec un de ses codes de secours ; s'il ne lui en
reste plus, un autre administrateur réinitialise sa seconde étape dans *Personnes*, puis elle la
configure à nouveau. Chaque changement est audité et la personne est prévenue par e-mail.

## 6. Deux Runtimes ou plus, et un PostgreSQL à vous

**Les décisions n'ont pas besoin de Studio.** Un Runtime sert ses versions sans Studio et
envoie ses enregistrements quand Studio répond de nouveau : le trafic de décisions survit à
un redémarrage de Studio, à une montée de version ou à une restauration.

**Plus de Runtimes derrière un répartiteur.** Les décisions comptent d'ordinaire plus que
les écrans qui les gèrent. Faites tourner chaque Runtime supplémentaire comme le premier —
même `runtime.env`, mêmes versions (le volume partagé sur un serveur, le magasin S3 entre
serveurs), `ARTIFACT__PUBLIC_KEY` posé — et placez votre répartiteur devant, avec
`GET /api/health` comme contrôle de santé. Chaque Runtime sert les mêmes versions et accepte
les mêmes jetons ; un jeton émis par Studio les atteint avec le prochain artefact publié,
alors laissez un moment à un jeton neuf avant de le juger. Sur un seul serveur :

```yaml
# docker-compose.override.yml (extrait)
services:
  runtime2:
    image: ${DONKA_REGISTRY:-ghcr.io/youmssi}/donka-runtime:${DONKA_RUNTIME_VERSION}
    restart: unless-stopped
    env_file: [runtime.env]
    volumes:
      - releases:/var/lib/donka/releases:ro
      - wiring:/var/lib/donka/wiring:ro
      - ./secrets:/run/secrets:ro
  lb:
    image: nginx:alpine
    restart: unless-stopped
    ports: ["127.0.0.1:8091:80"]
    volumes:
      - ./lb-nginx.conf:/etc/nginx/conf.d/default.conf:ro
    depends_on: [runtime, runtime2]
```

avec `lb-nginx.conf` nommant les deux Runtimes comme son amont et transmettant l'en-tête du
jeton de l'appelant :

```nginx
upstream donka_runtime {
    least_conn;
    server runtime:8080;
    server runtime2:8080;
}
server {
    listen 80;
    location / {
        proxy_pass http://donka_runtime;
        proxy_set_header X-Access-Token $http_x_access_token;
        proxy_set_header Content-Type $content_type;
    }
}
```

Dans la répétition de la section 3, cette topologie a continué à répondre aux décisions avec
l'un des deux Runtimes arrêté, puis de nouveau avec Studio arrêté.

**Un PostgreSQL à vous.** Le service `postgres` livré est un défaut, pas une obligation :
`DATABASE_URL` peut nommer un PostgreSQL 18 que vous opérez — géré, ou répliqué quand le
point de reprise de la section 3 ne suffit pas (la bascule remplace alors la restauration, et
le point de reprise devient votre retard de réplication). Écrivez son URL dans
`secrets/database_url` (section 5), gardez le service livré à l'écart dans le fichier de
surcharge :

```yaml
# docker-compose.override.yml (extrait)
services:
  app:
    depends_on: !override
      mailpit:
        condition: service_started
  postgres:
    profiles: [bundled-db]
```

et confiez dès lors la sauvegarde de la base à votre plateforme ; le dossier et le volume
des versions restent dans la section 3. Que les données vivent dans la base de Donka ou la
vôtre ne change rien d'autre : les migrations s'appliquent au démarrage de Studio dans les
deux cas.

## Dépannage

Commencez par le docteur. Il vérifie, avec les paramètres de Studio et depuis le réseau de
Studio, ce dont Studio dépend : la base de données (et ses migrations), le stockage des versions
(il écrit un fichier de test puis le supprime), le serveur de messagerie (il se connecte et
s'authentifie, sans rien envoyer), la connexion des utilisateurs, le modèle de langage (il lui
demande un mot), la licence, les packs, et chaque service qu'appellent les connecteurs des
décisions en ligne (son nom se résout et son port répond ; rien n'est envoyé). Il fonctionne même
quand Studio ne démarre pas :

```bash
docker compose run --rm --no-deps app donka-admin doctor
```

```
  ok    settings        Studio accepts them
  ok    database        reachable, PostgreSQL 18, every migration applied
  ok    storage         file:///var/lib/donka/releases is writable
  FAIL  mail            cannot talk to the server: Connection refused (os error 111)
                        → check the SMTP URL (secrets/smtp_url, DONKA_SMTP_URL): host, port, …
  ok    sign-in         local accounts, a second step for administrators and project owners
  off   language model  explanations are off
  ok    licence         Microfinance SA, valid until 2027-10-31 (366 days left)
  ok    packs           3 offered
  ok    connectors      https://bureau.example/score is reachable
doctor: 1 check failed
```

Chaque ligne en échec dit pourquoi et, en dessous, quoi changer (le rapport est en anglais). Le
code de sortie vaut 0 quand tout fonctionne et 1 sinon : il peut conditionner un pipeline de
déploiement. Un Runtime de production sur un autre réseau peut joindre les connecteurs
autrement : ses journaux nomment chaque appel en échec.

**Pour le support de Donka**, produisez un paquet de support plutôt que de donner accès au
serveur :

```bash
docker run --rm -u "$(id -u):$(id -g)" --group-add "$(stat -c %g /var/run/docker.sock)" \
  -v /var/run/docker.sock:/var/run/docker.sock -v "$PWD:/install" -w /install \
  ghcr.io/youmssi/donka-studio:<installed version> donka-admin support-bundle
```

Il écrit `support-<heure>.tar.gz` dans le dossier, lisible par vous seul : les images et
conteneurs, `donka.yaml` et les fichiers que lit Compose, les noms des fichiers secrets, le
rapport du docteur, la dernière journée de journaux de chaque service (`--since 48` pour deux
jours) et les derniers rapports de mise à jour. Les valeurs des fichiers secrets, les mots de
passe dans les adresses, les jetons Donka, les autres paramètres secrets, les adresses e-mail et
les adresses IP publiques en sont retirés. Relisez-le avant de l'envoyer.

| Symptôme | Où regarder |
| --- | --- |
| Studio ne démarre pas | `docker compose logs app` : un paramètre manquant ou invalide est nommé, avec un exemple |
| `/api/v1/ready` répond 503 | PostgreSQL : `docker compose ps postgres`, puis `docker compose logs postgres` |
| Un déploiement reste *en attente* | `docker compose logs app` : le publicateur réessaie jusqu'à ce que le stockage des versions réponde |
| Le Runtime répond 404 pour un projet | Il sert un seul environnement (ici staging) ; vérifiez que la version y est en ligne, puis `docker compose logs runtime` |
| Le Runtime redémarre en boucle au premier démarrage | Il attend que Studio écrive son jeton du journal des décisions : `docker compose logs app \| grep decision-log` |
| Studio s'arrête sur `DONKA_PACKS_DIR` | Un pack de ce dossier est invalide : le message nomme le pack et la raison |
| « Le fichier de licence a été refusé » | `docker compose logs app \| grep licence` donne la raison : le fichier a été modifié, a été émis pour une autre installation, ou ne peut pas être lu à `DONKA_LICENCE_FILE` |
| Aucun e-mail | Mailpit (http://localhost:8025) tant que `DONKA_SMTP_URL` ne pointe pas vers votre serveur |
