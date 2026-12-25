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

Pour chaque politique, le modèle rédige une décision comme un éditeur la recevrait : la politique
découpée en sections, la réponse du modèle vérifiée par Studio (le graphe JDM, le moteur, les
scénarios de la proposition, ses sources) et les échecs renvoyés au modèle, au plus
`DONKA_AUTHORING_ATTEMPTS` fois. Ensuite :

| Mesure | Sens |
| --- | --- |
| Valide au premier / dernier essai | La proposition a passé ses vérifications au premier essai, et au dernier |
| Scénarios réussis | Les scénarios du cas, joués sur le graphe proposé : la précision principale |
| Changements bien sourcés | Les changements qui citent une section énonçant une règle ; les autres sont des suppositions du modèle |
| Points ouverts posés | Les points laissés ouverts par la politique revenus sous forme de questions |
| Secondes, jetons | Le temps et les jetons indiqués par le service, en entrée et en sortie |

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
baisse de plus de 10 points sous la référence. Une API payante n'est mesurée qu'à la main : le
propriétaire ajoute la clé dans le secret `AUTHORING_EVAL_API_KEY` et le service dans les variables
`AUTHORING_EVAL_URL`, `AUTHORING_EVAL_API` et `AUTHORING_EVAL_MODEL`, puis lance le workflow avec
`provider: paid`.

## Résultats

Pas encore mesurés. L'outil, le jeu et la mesure de nuit sont en place (20 décembre 2026) ; les
premiers résultats, pour `qwen3:1.7b`, `qwen3:8b` et une API payante, seront publiés ici avec leur
date et la version des modèles dès qu'ils auront tourné. D'ici là, aucun chiffre de précision n'est
annoncé.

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

Pas encore mesuré : le premier passage est en cours.

Les vérifications de Studio ne cherchent pas ce genre de texte : un rédacteur relit chaque
proposition avant qu'elle devienne un brouillon, et les sources de la proposition montrent de
quelle section vient chaque changement. Les appels eux-mêmes se suivent dans Langfuse, Arize
Phoenix ou OpenObserve ([model-traces.md](model-traces.md)).
