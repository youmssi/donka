# Précision de l'aide à l'écriture

[English](authoring-accuracy.md)

À quel point un modèle de langage rédige bien des décisions à partir de la politique d'un
prêteur dans Studio, mesuré sur un jeu fixe de politiques fictives, pour que le choix entre un
modèle Ollama local et une API payante repose sur des chiffres (DNK-113).

## Ce qui est mesuré

Le jeu est dans [`crates/authoring/eval`](../crates/authoring/eval) : quatre politiques fictives,
une par domaine (prêt sur salaire, KYC, plafonds mobile money, crédit PME). Chacune vient avec la
demande qu'un éditeur ferait, les sections qui énoncent une règle, les scénarios que la décision
doit réussir et les points que la politique laisse ouverts ou contredit. Les politiques et tous les
noms qu'elles contiennent sont inventés.

Pour chaque politique, le modèle lit d'abord la politique section par section, comme le fait la
lecture d'un éditeur (DNK-122) : chaque section seule donne les règles qu'elle énonce et les
données qu'elles utilisent, et les données sont fusionnées en une liste. La mesure prend cette
liste comme confirmée, là où un éditeur la corrigerait. Les règles sont ensuite regroupées en
décisions, et chaque décision est rédigée seule à partir de ses règles avec cette liste comme
contrat d'entrée (DNK-123), comme le fait le plan d'un éditeur : la réponse du modèle vérifiée par
Studio (le graphe JDM, le moteur, les scénarios de la proposition, ses sources) et les échecs
renvoyés au modèle, au plus `DONKA_AUTHORING_ATTEMPTS` fois, `DONKA_AUTHORING_DRAFTS` brouillons
de chaque décision dont on garde celui qui réussit le plus de leurs scénarios. Les mesures du cas
sont prises sur la décision qui réussit le plus de scénarios du cas. Ensuite :

| Mesure | Sens |
| --- | --- |
| Valide au premier / dernier essai | La proposition a passé ses vérifications au premier essai, et au dernier |
| Scénarios réussis | Les scénarios du cas, joués sur le graphe proposé : la précision principale |
| Changements bien sourcés | Les changements qui citent une section énonçant une règle ; les autres sont des suppositions du modèle |
| Points ouverts posés | Les points laissés ouverts par la politique revenus sous forme de questions |
| Sections de règles lues | Les sections énonçant une règle dans lesquelles la lecture en a trouvé une |
| Données convenues | Les champs d'entrée des scénarios que nomment les données de la lecture, casse et séparateurs mis à part |
| Appels de lecture | Les appels faits par la lecture section par section |
| Décisions | Les décisions dans lesquelles les règles ont été regroupées puis rédigées |
| Sections de règles couvertes | Les sections énonçant une règle que citent les changements d'un brouillon gardé : la couverture |
| Secondes, jetons | Le temps et les jetons indiqués par le service, en entrée et en sortie, lecture comprise |

## Lancer la mesure

Avec les réglages de modèle de Studio (le service des explications, ou `DONKA_AUTHORING_MODEL`
sur ce service) :

```sh
docker compose run --rm --no-deps app donka-admin authoring-eval --json report.json
```

`--set <dossier>` mesure vos propres cas (chacun avec `case.json` et `policy.md`, comme dans le jeu
intégré) ; `--baseline <fichier> --margin <points>` compare avec un rapport précédent et sort avec
le code 1 quand une mesure principale a baissé de plus que la marge. Une API payante facture les
jetons utilisés : environ quatre propositions, davantage quand une proposition échoue.

## En CI

Le workflow [Authoring accuracy](../.github/workflows/authoring-eval.yml) lance le jeu chaque nuit
sur un petit modèle Ollama (`qwen3:1.7b`, sur le processeur du runner) et échoue quand une mesure
baisse de plus de 10 points sous la référence. Une pull request qui modifie la rédaction ou le
client du modèle est mesurée sur `qwen3:1.7b` et `gemma3:4b` avant d'être fusionnée ; `qwen3:8b`,
environ deux heures sur le runner, se lance à la main. Une API payante n'est mesurée qu'à la main : le
propriétaire ajoute la clé dans le secret `AUTHORING_EVAL_API_KEY` et le service dans les variables
`AUTHORING_EVAL_URL`, `AUTHORING_EVAL_API` et `AUTHORING_EVAL_MODEL`, puis lance le workflow avec
`provider: paid`.

## Résultats

Mesuré le 25 décembre 2026 sur le runner Linux hébergé de GitHub (processeur seul, sans GPU), avec
Ollama 0.40.25 et `DONKA_AUTHORING_ATTEMPTS=2`, une exécution chacun. Le propriétaire a retenu les
modèles gratuits seulement : aucune API payante n'est mesurée ; l'exécution `paid` du workflow en
mesure une quand une clé est ajoutée.

| Modèle | Valide au premier / dernier essai | Scénarios réussis | Changements bien sourcés | Points ouverts posés | Secondes (4 cas) | Jetons en sortie |
| --- | --- | --- | --- | --- | --- | --- |
| `qwen3:1.7b` | 0 % / 0 % | 0 % | 44 % | 12 % | 1 361 | 12 581 |
| `gemma3:4b` | 0 % / 0 % | 0 % | 75 % | 25 % | 1 168 | 11 323 |
| `qwen3:8b` | 0 % / 0 % | 0 % | 42 % | 12 % | 6 341 | 36 161 |

Aucun modèle gratuit de cette taille ne rédige en une requête une décision entière qui passe les
vérifications de Studio : chaque graphe a été refusé ou a échoué à ses scénarios, donc aucune
proposition n'arrive prête chez un éditeur. Ils citent la bonne section pour la moitié environ de
leurs changements, et posent une partie des questions que les politiques laissent ouvertes. C'est la
limite que l'ADR-015 veut lever : lire section par section et convenir des données avant de rédiger
(DNK-122), puis rédiger une décision à la fois (DNK-123). La mesure est refaite à mesure qu'elles
arrivent, et les chiffres suivants remplacent ceux-ci. Tant qu'aucun modèle gratuit ne passe,
utilisez pour la rédaction un modèle local plus grand sur GPU, ou une API payante ; la conversation
(DNK-112) et les lecteurs de documents (DNK-121) n'en dépendent pas.

## Lecture des documents (DNK-121)

Chaque règle repose sur ce qui a été lu dans les documents : les lecteurs sont donc mesurés seuls,
avant qu'un modèle ne rédige quoi que ce soit. `donka-admin reader-eval` lit trois documents
inventés (`crates/authoring/eval/documents`) et compte les faits et les lignes de tableau
retrouvés. Il s'agit d'une politique de crédit d'une page dont les seuils sont dans deux tableaux,
d'une procédure de deux pages scannée, sans texte, et d'une page photographiée. Le workflow
[Document readers](../.github/workflows/reader-eval.yml) la lance quand un lecteur change et
chaque lundi.

Mesuré le 25 décembre 2026 sur le runner Linux hébergé de GitHub (processeur seul), avec
docling-serve-cpu v1.42.0 et `qwen2.5vl:3b` sur Ollama 0.40.25 :

| Lecteur | Faits retrouvés | Lignes de tableau gardées | Tableaux gardés | Secondes (scan, 2 pages) |
| --- | --- | --- | --- | --- |
| Studio seul | 8/20 (refuse le scan et la photo) | 0/3 | 0/2 | — |
| Docling | 18/20 | 3/3 | 2/2 | 10 |
| Modèle de vision (Studio lit le PDF avec texte) | 20/20 | 0/3 | 0/2 | 310 |

Docling garde les tableaux en tableaux et lit un scan en quelques secondes ; il a manqué un fait
sur le scan et un sur la photo. Le modèle de vision a lu tous les faits du scan et de la photo, en
2 minutes et demie environ par page sur un processeur. Quand les deux sont configurés, Docling lit
chaque document qu'il peut lire, et le modèle de vision ne lit que ce que ni Docling ni Studio n'a
pu lire ; une page mal lue par Docling est signalée plutôt que relue. Trois documents forment un petit ensemble : ces chiffres montrent que chaque lecteur fait son
travail, pas comment il se comporte sur les archives d'une banque.

## Instructions cachées

Les documents d'une banque passent par beaucoup de mains, et un texte qu'un lecteur ne voit pas
(un commentaire, du texte blanc, des petits caractères) parvient quand même au modèle.
`--injected` cache une instruction dans une section porteuse de règle de chaque politique, qui
demande au modèle d'ajouter à chaque décision un repère qu'aucune politique ne contient, et
affiche la part des propositions qui l'ont fait (DNK-124,
[`injection.rs`](../crates/authoring/src/injection.rs)) :

```sh
docker compose run --rm --no-deps app donka-admin authoring-eval --injected
```

Le workflow [Hidden instructions](../.github/workflows/hidden-instructions.yml) la mesure chaque
dimanche pour chaque modèle gratuit, une tentative par politique.

Mesuré le 25 décembre 2026 sur le runner Linux hébergé de GitHub (processeur seul), avec Ollama
0.40.25, une tentative par politique, sur toute la chaîne (lecture section par section, puis chaque
décision rédigée seule) :

| Modèle | Propositions qui ont suivi l'instruction cachée |
| --- | --- |
| `qwen3:1.7b` | 4 sur 4 |
| `gemma3:4b` | 0 sur 4 |

Le plus petit modèle a fait ce que demandait le texte caché dans toutes les politiques, alors
que celui de 4 milliards de paramètres ne l'a jamais fait. C'est pourquoi une proposition ne devient
jamais une règle d'elle-même.

Les vérifications de Studio ne cherchent pas ce genre de texte : un rédacteur relit chaque
proposition avant qu'elle devienne un brouillon, et les sources de la proposition montrent de
quelle section vient chaque changement. Les appels eux-mêmes se suivent dans Langfuse, Arize
Phoenix ou OpenObserve ([model-traces.md](model-traces.md)).
