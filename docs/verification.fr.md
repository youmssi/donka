# Vérification en agence

Quand un demandeur vient en agence, un chargé de clientèle vérifie ses pièces et les données du
système bancaire, et la version décide à nouveau sur les valeurs vérifiées (DNK-82). Les écarts
avec ce que le demandeur a déclaré en ligne sont conservés : au-delà d'un seuil, la demande part
en examen. Un filtrage passe d'abord ; une correspondance transmet la demande à la conformité
sans en informer le demandeur. Une dérogation demande un motif et, si le produit l'exige, une
seconde personne. Une fiche de pré-évaluation exporte le tout en PDF.

Studio n'appelle lui-même aucun service extérieur : le Runtime de l'environnement de la demande
évalue la recherche client, le filtrage et les valeurs vérifiées, avec les connecteurs et les
secrets qu'il détient ([ADR-014](adr/014-verification-through-the-runtime.md)).

## Mise en place

1. Donnez à Studio l'adresse de chaque Runtime, telle que Studio la joint :

   ```
   DONKA_RUNTIME_URL_STAGING=http://runtime-staging:8080
   DONKA_RUNTIME_URL_PRODUCTION=http://runtime:8080
   ```

   Sans elle, les demandes de cet environnement ne peuvent pas être vérifiées. Les installations
   Compose (`docker compose`, `donka-admin init`, `./donka-local`) pointent déjà Studio vers leur
   Runtime de préproduction, `http://runtime:8080`.

2. Dans le projet, ajoutez les décisions que la vérification utilise, et publiez une version qui
   les contient :

   - **Une recherche client** (facultative). Elle lit `customerNumber` et répond les champs connus
     du client, dans la forme des réponses du formulaire, par exemple
     `{ "applicant": { "monthlyIncome": 380000 } }`, ou `{ "found": false }`. Un nœud connecteur
     appelle le système bancaire ; OAuth2 et TLS mutuel sont pris en charge (DNK-63).
   - **Un filtrage** (facultatif). Il lit les valeurs vérifiées et répond `{ "hit": true }` quand
     le demandeur figure sur une liste de sanctions ou de personnes politiquement exposées, par
     le connecteur de la banque.

3. Sous **Demandes à suivre**, un propriétaire ouvre **Réglages de vérification**, choisit le
   produit (la décision du formulaire) et fixe les pièces demandées (obligatoires ou non, avec ou
   sans date d'expiration), l'écart qui envoie une demande en examen (10 % par défaut), si une
   dérogation demande une seconde personne, et les décisions de recherche et de filtrage.
   L'enregistrement émet le jeton avec lequel Studio appelle le Runtime : *Studio verification*,
   listé avec les jetons Runtime du projet. S'il est révoqué, enregistrer à nouveau les réglages
   en émet un autre.

## Vérifier une demande

Sur la demande, la carte **Vérification en agence** :

1. **Rechercher dans le système bancaire** : le numéro client remplit les champs que le système
   bancaire connaît. Un numéro qui ne trouve personne ne change rien.
2. **Pièces** : cochez chaque pièce reçue et donnez la date d'expiration quand elle en a une. Une
   pièce expirée compte comme manquante.
3. **Valeurs vérifiées** : chaque valeur déclarée, préremplie, avec la valeur déclarée dessous.
4. **Évaluer les valeurs vérifiées** : le filtrage passe, puis la version.
   - Une correspondance au filtrage : **Transmise à la conformité**. La version n'est pas
     interrogée, et seul un propriétaire peut y déroger. Le demandeur n'en est pas informé :
     Studio ne répond jamais à Fieldkit au sujet d'une demande.
   - Un nombre plus éloigné de la valeur déclarée que l'écart admis, une valeur différente, ou une
     pièce obligatoire manquante ou expirée : **À examiner**.
   - Sinon : **Conforme**.

   La demande passe *en vérification*, ce qui ouvre un dossier (le numéro de rappel est conservé).
5. **Dérogation** : le résultat retenu et pourquoi. Avec une seconde personne, elle attend qu'un
   autre membre la confirme.
6. **Fiche de pré-évaluation (PDF)** : les données déclarées et vérifiées, les écarts, le
   filtrage, le résultat par critère, les versions appliquées en ligne et en agence, les pièces
   et la dérogation.

Les lecteurs consultent une vérification ; les éditeurs et les propriétaires vérifient. Chaque
étape est inscrite au journal d'audit : `verification_settings.changed`,
`intake_customer.looked_up` (sans le numéro), `intake_documents.recorded`,
`intake_request.verified`, `intake_request.screening_hit`, `intake_request.overridden`,
`intake_override.confirmed`, `intake_sheet.exported`.

## Ce qui est conservé, et où

Ce qui a été vérifié (le numéro client, la réponse du système bancaire, les valeurs vérifiées,
les pièces, le filtrage, le résultat vérifié, les écarts et le motif de la dérogation) est scellé
avec les réponses de la demande, sous la clé du journal des décisions. Seuls l'état de la
vérification, qui a vérifié et qui a dérogé sont conservés en clair. La demande, vérification
comprise, suit la durée de conservation du journal des décisions. Le Runtime inscrit chaque
évaluation au journal des décisions sous la référence de la demande.

## API

Les routes sont décrites dans la version anglaise ([verification.md](verification.md#api)) et
dans la référence de l'API.
