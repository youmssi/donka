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
liste comme confirmée, là où un éditeur la corrigerait, et le modèle rédige la décision avec elle
comme contrat d'entrée, comme un éditeur la recevrait : la politique découpée en sections, la réponse du modèle vérifiée par Studio (le graphe JDM, le moteur, les
scénarios de la proposition, ses sources) et les échecs renvoyés au modèle, au plus
`DONKA_AUTHORING_ATTEMPTS` fois. Ensuite :

| Mesure | Sens |
| --- | --- |
| Valide au premier / dernier essai | La proposition a passé ses vérifications au premier essai, et au dernier |
| Scénarios réussis | Les scénarios du cas, joués sur le graphe proposé : la précision principale |
| Changements bien sourcés | Les changements qui citent une section énonçant une règle ; les autres sont des suppositions du modèle |
| Points ouverts posés | Les points laissés ouverts par la politique revenus sous forme de questions |
| Sections de règles lues | Les sections énonçant une règle dans lesquelles la lecture en a trouvé une |
| Données convenues | Les champs d'entrée des scénarios que nomment les données de la lecture, casse et séparateurs mis à part |
| Appels de lecture | Les appels faits par la lecture section par section |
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
baisse de plus de 10 points sous la référence. Une API payante n'est mesurée qu'à la main : le
propriétaire ajoute la clé dans le secret `AUTHORING_EVAL_API_KEY` et le service dans les variables
`AUTHORING_EVAL_URL`, `AUTHORING_EVAL_API` et `AUTHORING_EVAL_MODEL`, puis lance le workflow avec
`provider: paid`.

## Résultats

Pas encore mesurés. L'outil, le jeu et la mesure de nuit sont en place (20 décembre 2026) ; les
premiers résultats, pour `qwen3:1.7b`, `qwen3:8b` et une API payante, seront publiés ici avec leur
date et la version des modèles dès qu'ils auront tourné. D'ici là, aucun chiffre de précision n'est
annoncé.
