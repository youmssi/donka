# Limites

[English](limits.md)

Ce qui limite Studio et le Runtime aujourd'hui, mesuré, et si chaque limite peut être relevée.
Chaque chiffre vient de [`scripts/measure-limits.sh`](../scripts/measure-limits.sh), que la CI
exécute sur l'installation de démonstration faite depuis les images, juste après le contrôle des
performances ([performance.fr.md](performance.fr.md)), sur le runner `ubuntu-latest` de GitHub
(4 vCPU, 16 Go). Le job affiche les résultats dans son journal et les garde dans `limits.json`, dans
son artefact `performance`. Les chiffres ci-dessous viennent des exécutions du 21 décembre 2026 sur
un AMD EPYC 7763 et un Intel Xeon 6975P-C ; quand les deux diffèrent, les deux sont donnés. Les limites de Fieldkit sont dans
[son propre dépôt](https://github.com/youmssi/fieldkit/blob/develop/docs/limits.md), et la précision
de l'assistant de rédaction par modèle dans [authoring-accuracy.fr.md](authoring-accuracy.fr.md).

Pour reproduire sur votre serveur, sur une installation de démonstration
(`DONKA_INSTALL_DIR=<dossier> scripts/check-install.sh <tag studio> <tag runtime> demo`, puis
`scripts/check-performance.sh <dossier>`) :

```bash
scripts/measure-limits.sh <dossier>
```

## Mesures

| Limite | Studio | Runtime |
| --- | --- | --- |
| Image, comme l'affiche `docker image ls` | 242 Mo | 189 Mo |
| Démarrage, de `docker compose start` à `/ready` | 0,9 à 1,1 s | 0,9 à 1,0 s |
| Mémoire au repos, après un démarrage | 21 Mio | 356 Mio, toutes les publications de staging chargées |
| Mémoire à 100 décisions par seconde | 113 Mio | 159 Mio |
| Mémoire après la charge maximale du contrôle des performances | 173 à 174 Mio | 2 475 à 3 393 Mio, gardés jusqu'au redémarrage |
| Latence et débit | [performance.fr.md](performance.fr.md) | [performance.fr.md](performance.fr.md) : p95 sous 10 ms à 100/s, 2 000 à 6 000 par seconde au plus |

PostgreSQL utilisait 247 à 295 Mio au repos et 328 Mio à 100 décisions par seconde.

**La plus grande décision.** Une table de décision « première règle » sur une entrée, dont l'entrée
ne correspond qu'à la dernière règle (le pire cas) : enregistrée dans Studio, publiée, déployée en
staging, puis appelée sur le Runtime à 20 par seconde pendant 10 s.

| Règles | Taille enregistrée | Simulateur de Studio, une requête | Du déploiement au service | p95 du Runtime | Mémoire du Runtime |
| --- | --- | --- | --- | --- | --- |
| 1 000 | 0,1 Mo | 11 ms | 4,6 s | 3,4 ms | 155 Mio |
| 10 000 | 1,1 Mo | 32 ms | 1,2 s | 8,6 ms | 161 Mio |
| 50 000 | 5,9 Mo | 171 ms | 2,6 s | 36,7 ms | 186 Mio |
| 100 000 | 11,9 Mo | 363 ms | 5,6 s | 87,2 ms | 242 Mio |

Aucune requête n'a échoué, quelle que soit la taille.

## Ce que signifie chaque limite, et si elle peut être relevée

- **Taille d'une décision.** La latence croît avec les règles qu'une requête parcourt : l'objectif
  de 20 ms au p95 tient à 10 000 règles dans une table (8,6 ms) et pas à 50 000 (36,7 ms), et une
  décision de 100 000 répond encore en moins de 0,1 s. Le plafond suivant est la limite de 16 Mo du
  corps des requêtes de Studio : la table de 100 000 règles fait 11,9 Mo. Les politiques réelles restent loin en dessous : la
  plus grande table des packs compte 11 règles. Une table plus grande peut
  être découpée par une première table qui oriente vers de plus petites ; la limite du corps est
  une constante de `apps/app/src/lib.rs` si une banque en a besoin.
- **Mémoire après une charge maximale.** Après quelques minutes au débit maximal du Runtime
  (environ 3 000 requêtes par seconde), il garde 2,5 à 3,4 Go jusqu'au redémarrage, contre
  160 Mio au débit visé. Le programme libère cette mémoire mais l'allocateur par défaut ne la rend
  pas au système. C'est améliorable : un allocateur qui rend la mémoire (mimalloc ou jemalloc) est
  le remède habituel, à mesurer avec ce script ; en attendant, donnez au conteneur du Runtime une
  limite de mémoire avec de la marge au-dessus de la charge visée, ou redémarrez-le après un test
  de charge.
- **Mémoire au repos et sous la charge visée.** Studio a besoin d'environ 120 Mio sous charge et le
  Runtime de moins de 200 Mio plus ses publications ; il y a peu à gagner.
- **Démarrage.** Environ une seconde pour chacun : redémarrages, mises à jour et montée en charge
  ne posent pas de problème.
- **Taille des images.** 242 Mo pour Studio (l'application web, l'API, `donka-admin` et ses outils)
  et 189 Mo pour le Runtime. Retirer les symboles de débogage gagnerait quelques dizaines de
  mégaoctets, sans effet sur le démarrage ni la mémoire.
- **Latence, débit et journal des décisions.** Mesurés et contrôlés dans
  [performance.fr.md](performance.fr.md). Le flux du journal suit au débit visé ; au-delà de la file
  du Runtime, des enregistrements sont abandonnés et comptés, jamais des décisions.
