# Performance

[English](performance.md)

Ce que le Runtime et le flux du journal des décisions tiennent, comment c'est mesuré, et comment
le mesurer sur vos propres serveurs. Les objectifs et la référence sont dans
[`performance.json`](performance.json) ; la CI vérifie chaque pull request par rapport à eux.

## Objectifs

| Mesure | Objectif |
| --- | --- |
| Charge de pointe | 100 décisions par seconde, 100 000 par jour |
| Latence du Runtime à 100/s, décision sans connecteur | p95 ≤ 20 ms, p99 ≤ 50 ms, aucune erreur |
| Flux du journal des décisions | chaque décision rendue à 100/s est dans le journal de Studio en moins de 5 s |
| Studio arrêté, dans la file du Runtime | aucune décision en échec, aucun enregistrement perdu |
| Studio arrêté, au-delà de la file | aucune décision en échec ; les enregistrements abandonnés sont comptés dans le journal du Runtime |
| Recherche et rejeu du journal dans Studio | p95 1 s et 2 s sur l'échantillon documenté |
| Régression | débit maximal Runtime inférieur de plus de 30 % à la dernière release du Runtime mesurée juste après sur la même machine (ou, quand la release ne peut pas être mesurée, à la référence du même modèle de processeur), ou p95 global Studio supérieur de plus de 20 % (au moins 10 ms) à sa référence, fait échouer la CI |

La latence est mesurée à partir du moment où chaque requête était prévue, pas de celui où elle
est partie : un Runtime lent ne peut pas masquer sa propre file d'attente.

## Résultats

Machine de référence : un runner GitHub `ubuntu-latest` (4 vCPU, 16 Go), avec Studio, le Runtime,
PostgreSQL et le générateur de charge sur la même machine, installés depuis les images publiées.
Exécution courte de la CI du 30 octobre 2026 : 15 s à 100/s après 3 s de chauffe, puis 10 s au
débit maximal avec 32 appelants simultanés. Les entrées sont les scénarios de test de chaque pack.

| Pack / décision | p50 à 100/s | p95 | p99 | Débit maximal | p95 au maximum |
| --- | --- | --- | --- | --- | --- |
| kyc-risk-rating / risk-rating | 2,2 ms | 2,8 ms | 3,1 ms | 3 747/s | 14,5 ms |
| mobile-money-limits / transaction-limits | 1,6 ms | 11,1 ms | 19,1 ms | 6 145/s | 9,2 ms |
| retail-credit / scorecard | 2,5 ms | 14,0 ms | 22,5 ms | 2 861/s | 18,9 ms |
| sme-treasury / evaluation | 2,3 ms | 12,7 ms | 21,1 ms | 2 932/s | 18,8 ms |
| retail-credit / credit-application, avec un bureau simulé | 2,6 ms | 4,5 ms | 16,1 ms | 2 042/s | 30,0 ms |

Aucune requête n'a échoué. Sur un runner partagé, la latence à 100/s varie d'une exécution à
l'autre (p99 de 3 à 20 ms pour la même décision), toujours bien en deçà de l'objectif : la CI la
compare donc aux objectifs, et ne compare à la référence que le débit maximal.

La CI courte mesure désormais le débit maximal dans **trois fenêtres distinctes de 10 secondes**,
chacune précédée de 3 secondes de chauffe et utilisant 32 appelants simultanés.
`maximum.throughput` est la médiane des trois débits ; tous les rapports restent dans l'artefact
`performance.json`. Toute erreur ou requête sans réponse dans une fenêtre fait échouer le contrôle.

La marge de débit est de **30 %**, dans `baseline.runtime.margin` ; la latence Studio conserve
les 20 % du champ `margin` de premier niveau. L'écart mesuré d'une exécution à l'autre sur un même
modèle de processeur est de 3 à 12 % d'écart-type relatif : un plancher à 20 % restait donc sous
deux écarts-types. Rejoué sur les 70 exécutions enregistrées sur un processeur profilé, 20 % en
faisait échouer quatre, chacune **sans aucune** erreur de requête, alors que 30 % est la plus
petite marge où les 70 passent (25 % en laisse une). Une erreur, une requête sans réponse ou un
nombre de fenêtres différent de trois fait toujours échouer le contrôle, quelle que soit la marge.

Le 20 novembre 2026, les références des Intel 8573C, AMD 9V74 et AMD 9V45 ont été reconstruites
comme la moyenne de toutes les exécutions CI enregistrées sur chaque modèle, car chacune reposait
sur une **seule** exécution : respectivement 7, 24 et 9 exécutions, issues des artefacts
`performance.json` conservés, dont aucune n'a connu d'erreur de requête. Ces observations uniques
étaient toutes supérieures à la moyenne de leur modèle — de 12 à 14 % pour le 8573C, qui ne
passait donc que 4 de ses 7 exécutions. L'écart mesuré d'une exécution à l'autre sur un même
modèle est de 5 à 12 % d'écart-type relatif : une seule exécution ne peut pas constituer une
référence. La référence de l'AMD 7763 est inchangée : sa moyenne sur sept exécutions reste à
3,2 % près de la moyenne des trente exécutions désormais enregistrées, ce qui vérifie la méthode
de façon indépendante.

**Depuis le 26 décembre 2026, le Runtime est comparé à sa dernière release sur la même machine.**
Après avoir mesuré le candidat, la CI remplace le Runtime de staging par la dernière image publiée
(`x.y.z` sur `ghcr.io/youmssi/donka-runtime`, ou `DONKA_PERFORMANCE_REFERENCE`), mesure les mêmes
décisions de la même façon, trois fenêtres chacune, puis remet le candidat. Chaque décision doit
atteindre au moins 70 % de la médiane de la release : la marge ne change pas, mais les deux mesures
partagent ce que la machine leur donne. Le 25 décembre 2026, le même Runtime a mesuré 7 026/s sur
un AMD EPYC 9V45 puis, à l'exécution suivante, environ 30 % sous son profil sur un AMD EPYC 9V74
dont les autres exécutions étaient normales : un même modèle de processeur ne rend pas deux
machines aussi rapides. Les chiffres de la release vont dans `reference` de `performance.json` et
dans la notice du contrôle. Quand la release ne peut pas être mesurée (le registre ne répond pas,
l'image ne se télécharge pas, elle ne sert pas ces releases, ou une fenêtre a une erreur), la CI
dit pourquoi et compare avec la référence par modèle ci-dessous. Le job image prend environ quatre
minutes de plus.

Une décision à plus de la marge sous la release est mesurée à nouveau sur le candidat, après la
release, et garde la plus rapide de ses deux médianes ; la première va dans `firstMaximum`. Sur le
commit de la release 0.4.0 (26 décembre 2026), les deux premières décisions mesurées ont atteint
68 % et 80 % de la release, puis les trois suivantes 99 à 105 %, sur un code mesuré entre 81 et
111 % lors des quatorze exécutions précédentes : la machine avait ralenti quelques minutes, pas le
Runtime. Un Runtime plus lent le reste quand on le mesure à nouveau, et une erreur dans l'une ou
l'autre fenêtre fait toujours échouer.

La référence de débit est tenue **par modèle de processeur**, comme pour Studio
([ADR-008](adr/008-hardware-matched-performance-baselines.md)) : GitHub attribue des processeurs
différents, et la même décision répond à environ 3 000/s sur l'un et 5 000/s sur un autre. Chaque
profil de `baseline.runtime.profiles` est la moyenne des exécutions CI de ce modèle, listées dans
`source.runs` ; une exécution n'est comparée qu'au profil de son modèle de processeur, de son
nombre de cœurs et de son architecture. Le 5 novembre 2026, un changement de documentation seule a
mesuré 3 020/s pour kyc-risk-rating sur un AMD EPYC 7763, face à l'ancienne référence unique de
3 800/s ; les sept exécutions propres à ce modèle allaient de 3 020 à 3 956/s. En CI, un processeur
sans profil fait échouer le contrôle après avoir enregistré ses résultats, d'où son profil est
tiré ; en local, le débit n'est alors pas comparé.

**Flux.** 1 500 décisions à 100/s : la dernière était dans le journal de Studio 1,1 s après la
fin de la charge.

**Studio arrêté.** 30 s à 100/s, Studio arrêté pendant 15 s au milieu :

| File du Runtime | Décisions en échec | p99 | Enregistrements perdus |
| --- | --- | --- | --- |
| 10 000 (par défaut) | 0 | 2,8 ms | 0 |
| 500 | 0 | 2,8 ms | 2 200 sur 3 000, comptés dans le journal du Runtime |

Le Runtime n'attend jamais Studio : quand sa file est pleine, il abandonne les nouveaux
enregistrements et journalise leur nombre (`"dropped"`, à chaque puissance de deux), de sorte que
les décisions gardent leur latence. Dimensionnez `DECISION_LOG__QUEUE_CAPACITY` pour la plus
longue indisponibilité de Studio que vous prévoyez : à 100/s, les 10 000 par défaut couvrent
100 secondes.

## PostgreSQL 17 et 18 comparés

Studio est passé de PostgreSQL 17 à 18 en décembre 2026 (DNK-104). Le passage a été mesuré deux
fois, et aucune fonctionnalité de PostgreSQL 18 n'a été adoptée sans qu'une mesure la justifie.

**Par Studio, en CI.** Le même passage court de Studio (100 000 enregistrements sur 60 mois,
3 000 requêtes par cas), sur le même modèle de processeur, avant et après le passage. Les
valeurs sont des p95 regroupés, en millisecondes. « 17 » est le profil du modèle dans
`docs/performance.json`, c'est-à-dire la moyenne de ses passages enregistrés. « 18 » est le
passage de la pull request qui a fait la migration.

| Cas | EPYC 9V74, 17 | EPYC 9V74, 18 | Xeon 8573C, 17 | Xeon 8573C, 18 |
| --- | --- | --- | --- | --- |
| Page la plus récente | 19,49 | 18,81 | 19,84 | 22,18 |
| Recherche par référence | 4,42 | 5,19 | 4,38 | 5,35 |
| Décision et date récente | 3,14 | 3,67 | 4,00 | 4,47 |
| Statut en échec | 36,99 | 36,28 | 34,19 | 36,15 |
| Rejeu | 5,25 | 4,78 | 4,93 | 5,77 |

Chaque écart reste dans les quelques millisecondes qui séparent deux machines d'exécution du
même modèle, et chaque passage respecte son profil. Le flux du journal des décisions a suivi dans
les deux versions, avec un retard de 0,6 à 1,1 seconde pour 1 500 décisions.

**Dans la base, sur une même machine.** `scripts/compare-postgres.sh` charge 1 000 000
d'enregistrements sur 60 partitions mensuelles dans un cluster jetable de chaque version majeure.
Il chronomètre les requêtes de recherche de Studio (médiane de 51 exécutions) et une purge de
rétention qui garde 36 mois. Cette purge supprime 24 mois entiers et la moitié du mois limite,
soit 400 000 enregistrements. Deux tours alternés ont été faits sur un Intel Xeon à 2,3 GHz avec
4 vCPU, avec les versions 17.12 et 18.7 ; les valeurs sont en millisecondes.

| Requête | 17, tour 1 | 18, tour 1 | 17, tour 2 | 18, tour 2 |
| --- | --- | --- | --- | --- |
| Comptage, tous les enregistrements | 38,1 | 34,7 | 32,8 | 33,9 |
| Page la plus récente | 3,9 | 3,7 | 2,9 | 2,8 |
| Comptage, statut en échec | 75,3 | 67,0 | 61,7 | 70,2 |
| Page du statut en échec | 4,1 | 3,4 | 3,2 | 3,2 |
| Recherche par référence | 3,5 | 2,7 | 2,6 | 3,6 |
| Purge de rétention | 405 | 365 | 864 | 421 |

Les deux versions échangent leur place d'un tour à l'autre : aucune n'est plus rapide de façon
mesurable. La seule purge lente, à 864 ms, vient d'un unique passage sur PostgreSQL 17. La purge
consiste surtout à supprimer des partitions entières, ce qui coûte autant dans les deux versions.

**Ce qui a été adopté.** Rien au-delà des réglages par défaut. Les lectures asynchrones de
PostgreSQL 18 (`io_method = worker`) et le parcours d'index B-tree avec saut (skip scan) sont
actifs par défaut et sont compris dans les chiffres ci-dessus. `uuidv7()`, les colonnes générées
virtuelles et la connexion OAuth ne répondent à aucun coût mesuré. Les identifiants
d'enregistrement sont envoyés par le Runtime, et la recherche la plus lente est le comptage exact
sur un statut, ce que ni l'une ni l'autre de ces fonctionnalités ne change. Avant la prochaine
version majeure (19, à partir de 19.2), lancez le script sur les deux versions, sur la même
machine, et consignez le résultat ici.

## Le mesurer vous-même

Sur un serveur de test, depuis un clone de ce dépôt : `scripts/check-install.sh` installe Donka
depuis les images avec la démo (son faux bureau compris), puis `scripts/check-performance.sh` la
charge. Utilisez un serveur dédié, pas votre installation de production.

```bash
DONKA_INSTALL_DIR=/opt/donka scripts/check-install.sh <tag studio> <tag runtime> demo
scripts/check-performance.sh /opt/donka full     # 60 s à 100/s, 3 x 30 s au maximum par décision
```

Les résultats vont dans `performance.json` à la racine du dépôt et sont vérifiés par rapport aux
objectifs. Pour charger une de vos propres décisions, `donka-admin load-test` dans l'image de
Studio fait la même mesure :

```bash
docker compose run --rm -e DONKA_RUNTIME_TOKEN=<jeton> -v "$PWD/inputs.json:/inputs.json:ro" app \
  donka-admin load-test --url http://runtime:8080/api/projects/<projet>/evaluate/<décision> \
  --inputs /inputs.json --rate 100 --seconds 60
```

`--rate` envoie selon un rythme fixe et donne la latence à cette charge ; `--concurrency <n>`
envoie aussi vite que le Runtime répond et donne le débit maximal. `inputs.json` est un tableau
JSON d'entrées, envoyées tour à tour.

## Recherche et rejeu dans Studio

La mesure de Studio passe **avant** la charge du Runtime et les tests de panne, sur la même
installation isolée construite à partir des images. Elle envoie des décisions synthétiques au
vrai flux `/api/v1/decision-log/records`, par lots de 1 000 au maximum : Studio les valide,
chiffre leurs données et crée les partitions mensuelles. Aucune insertion SQL directe ne
contourne ce chemin. Chaque contrôle crée un projet synthétique séparé : les décisions de
calibrage du Runtime arrivant en différé ne changent pas son volume. La sortie vient d'une évaluation réelle de la décision d'entrée du pack
KYC. Une décision sur dix est un échec synthétique pour vérifier le filtre par statut.

La CI courte insère **100 000 décisions sur 60 mois civils** ; `full` en insère **1 000 000**.
Les lignes sont réparties uniformément, le reste dans les mois récents. Les dates historiques
sont au milieu du mois pour rester dans la rétention de 1 825 jours, même en fin de mois ou
après un 29 février. Ce sont des
**échantillons**, pas une certification de capacité sur cinq ans et 180 millions de décisions :
ils ne reproduisent ni 100 000 décisions par jour ni la variété des tailles de données clients.
Une mesure sur tout le volume exige une machine et un jeu de données adaptés avant de pouvoir
annoncer cette capacité. `sample.studio` dans `performance.json` fixe les tailles, la période,
le nombre de requêtes et l'échauffement.

Chaque cas envoie désormais **trois séries de 1 000 requêtes mesurées**, après 50 échauffements
par série, dans les deux modes. Les 3 000 mesures sont réunies pour calculer p50/p95/p99 ;
aucune série n'est écartée ou choisie parce qu'elle est plus rapide. Les cas sont : première
page récente, recherche par référence, décision avec période récente, statut en échec et rejeu
de décisions réussies réparties entre partitions anciennes et récentes. La recherche comprend
la page et son **nombre total exact**, la transaction, le JSON et le transfert réseau ; ce
n'est pas seulement la durée d'un accès à l'index. Le rejeu comprend ouverture, déchiffrement,
chargement de la release enregistrée, évaluation et audit. Un statut HTTP réussi ne suffit pas :
les filtres doivent renvoyer les bonnes décisions et le rejeu doit rendre la même sortie.

`studio.search` (un rapport par filtre) et `studio.replay` contiennent p50/p95/p99, maximum,
nombre de requêtes et erreurs dans le même artefact et dans un avis Studio performance du contrôle CI. `studio.corpus` donne les totaux réels
avant et après insertion et le nombre de lignes par mois ; `studio.machine` précise le modèle
de processeur. L'artefact conserve chaque partition ; l'avis garde leur nombre et tous les
résumés de durée pour rester sous la limite GitHub de 4 096 caractères. Un avis Runtime performance
séparé conserve latence, débit, flux et pannes ; un contrôle refusé indique sa cause dans une annotation.
Chaque cas conserve aussi les résumés de ses séries dans `rounds`. Toute erreur, un p95 de
recherche supérieur à 1 000 ms ou de rejeu supérieur à 2 000 ms, globalement ou dans une série,
fait échouer le contrôle.

`baseline.studio` décrit l'échantillon et le volume réel, avec une entrée `profiles` pour
chaque modèle de processeur mesuré. Une comparaison exige le même modèle de processeur,
nombre de cœurs virtuels, architecture et version majeure de Node, ainsi que des réglages
d'échantillon et volumes identiques. La casse et les espaces supplémentaires du nom de
processeur sont ignorés ; les mises à jour mineures de Node restent comparables.
La **limite de 20 % sur p95 reste inchangée** pour chaque recherche et le rejeu, avec un plancher
de 10 ms (`margin_floor_ms`) : un cas échoue au-delà du plus grand de sa référence plus 20 % et de
sa référence plus 10 ms. Chaque profil est la moyenne des exécutions CI de son modèle de
processeur, listées dans `source.runs`, et non une seule exécution d'étalonnage. Deux exécutions
sans changement de code l'ont montré : le 4 novembre 2026, le rejeu a mesuré 6,13 ms pour un
profil de 4,36 ms tiré d'une seule exécution, et le 5 novembre la recherche des plus récents a
mesuré 20,17 ms pour un profil de 15,08 ms, alors que la même recherche prend 19 à 22 ms sur les
autres modèles. Quelques millisecondes varient de plus de 20 % entre deux instances de runner,
alors qu'un index perdu ou un parcours complet coûte des dizaines de millisecondes ou plus. Les
tableaux ci-dessous consignent les premières exécutions d'étalonnage ; les moyennes actuelles et
les exécutions qui les fondent sont dans `docs/performance.json`.
Le 11 décembre 2026, le profil Studio de l'Intel 8573C a été reconstruit à partir des 19 exécutions
enregistrées sur ce modèle : sa moyenne sur quatre exécutions reposait sur deux exécutions d'une
instance inhabituellement rapide, et deux exécutions ultérieures, sans changement du code de
recherche, échouaient face à elle de moins de 1,5 ms. Toutes les exécutions enregistrées passent
face à la nouvelle moyenne.
Le choix matériel est consigné dans [ADR-008](adr/008-hardware-matched-performance-baselines.md).

Chaque exécution CI exige un profil comparable : processeur inconnu, volume ou nombre de
requêtes différent, mesure manquante ou profil ambigu font échouer le contrôle après
l'enregistrement du résultat. Sans profil comparable, une exécution locale vérifie toujours
tous les objectifs absolus et indique explicitement l'absence de comparaison à une référence.
Le mode local `full` peut donc mesurer son volume supérieur sans le comparer à la référence
sur 100 000 décisions.

### Références par processeur, 30–31 octobre 2026

Quatre installations indépendantes depuis les images, sur GitHub `ubuntu-latest` (4 vCPU,
16 Go, x64, Node 22.23.4), contiennent chacune exactement **100 000 décisions dans 60 partitions
mensuelles**, dans un projet séparé initialement vide. Chaque cas mesure 3 000 requêtes en trois
séries de 1 000, après 50 échauffements par série. Les **60 000 requêtes mesurées réussissent**,
et chaque rejeu rend la sortie enregistrée. Les contrôles Runtime, flux et pannes passent aussi
sur les trois premières installations. La quatrième enregistre le résultat Studio complet puis
s'arrête au refus pour profil manquant : les contrôles Runtime suivants ne sont pas exécutés
dans cet essai.

| Cas, p95 global | AMD EPYC 7763 | AMD EPYC 9V74 | Intel Xeon Platinum 8573C | AMD EPYC 9V45 |
| --- | --- | --- | --- | --- |
| Page récente | 21,78 ms | 19,07 ms | 15,08 ms | 19,27 ms |
| Référence | 5,57 ms | 4,28 ms | 3,96 ms | 5,63 ms |
| Décision et période récente | 5,00 ms | 3,10 ms | 3,40 ms | 4,33 ms |
| Statut en échec | 39,64 ms | 35,54 ms | 23,30 ms | 40,87 ms |
| Rejeu | 6,06 ms | 4,36 ms | 4,24 ms | 5,37 ms |

Premières sources au commit `dbcf8f1` :

- [Exécution 1, EPYC 7763](https://github.com/youmssi/donka/actions/runs/41121411427/attempts/1).
- [Exécution 2, EPYC 9V74](https://github.com/youmssi/donka/actions/runs/41121411427/attempts/2).
- [Exécution 3, Xeon 8573C](https://github.com/youmssi/donka/actions/runs/41121411427/attempts/3).
- [Calibrage EPYC 9V45, commit `caaa056`](https://github.com/youmssi/donka/actions/runs/41183908484/attempts/1) : refus attendu pour profil manquant, après réussite des objectifs absolus Studio.

Chaque colonne fournit son propre profil dans `performance.json`, avec le p95 de l'ensemble
des trois séries de ce processeur. Les modèles de processeur ne sont pas moyennés ensemble.
L'insertion est exclue des durées de requête ; p50/p95/p99, maxima, séries, volumes et métadonnées
machine restent dans l'artefact et l'avis compact du contrôle. Les exécutions CI suivantes
comparent au profil enregistré correspondant au matériel attribué par GitHub.

Le premier essai sur 50 requêtes a vu son p95 de rejeu passer de
[8,47 ms](https://github.com/youmssi/donka/actions/runs/41084840154) à
[13,40 ms](https://github.com/youmssi/donka/actions/runs/41088061492/attempts/1), refusé par la
limite de 20 % malgré le respect de l'objectif absolu. Cela a conduit aux séries plus longues
et répétées. Même avec ces séries, une moyenne des trois premiers processeurs ferait dépasser
la moyenne commune de 21 à 31 % pour quatre cas sans changement de code. Les profils séparés
conservent la limite de 20 % sans prendre un autre modèle de processeur comme référence.
Un modèle identique ne fixe pas toutes les variations d'ordonnancement ou de charge de l'hôte ;
le profil mesuré et les objectifs absolus restent tous deux imposés.

Pour calibrer un nouveau modèle, examiner le rapport complet de la CI refusée : projet
initialement vide, volume et réglages attendus, trois séries, aucune erreur et tous les
objectifs absolus respectés. Ajouter le profil matériel mesuré et sa source dans
`performance.json` par le processus habituel de PR, puis le vérifier avec la CI. Ne pas
reprendre les valeurs d'un autre modèle ni relever un profil existant pour masquer une
régression. Le résultat est enregistré avant le refus pour profil manquant : aucun contrôle
ne doit être désactivé pour calibrer.

Le critère de publication DNK-66 reste ouvert tant que le site produit ne publie pas ces
résultats. Cet échantillon ne prouve pas la capacité sur tout le volume de rétention.

L'outil demande Node.js 22 ou ultérieur, sans paquet à installer. `check-performance.sh` fixe
ses variables `DONKA_PERFORMANCE_*` (listées dans `.env.example`) puis appelle
`scripts/studio-performance.mjs --disposable`. Cette option confirme l'**ajout de décisions
synthétiques** : ne jamais utiliser une base client. Chaque exécution émet puis révoque son
propre jeton de flux et ferme sa session. Les lignes restent dans l'installation jetable pour
inspection ; une nouvelle exécution signale le volume augmenté au lieu de le masquer.
