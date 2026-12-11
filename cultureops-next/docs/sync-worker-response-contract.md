# CultureOps Next — contrat de traitement des réponses du worker

Ce document prépare la sous-étape 4/5 du worker de synchronisation. Il ne constitue pas une preuve d'implémentation et ne modifie pas les pourcentages officiels.

## Invariant non négociable

Une réponse de transport ne peut jamais acquitter une opération par sa seule présence ou par un statut HTTP favorable. L'outbox ne passe à un état terminal que si le résultat est validé contre l'opération réclamée et si l'écriture locale est commitée sous le lease exact qui a autorisé l'envoi.

Le worker ne doit jamais reconstruire un payload canonique ni recalculer une identité d'opération à partir d'un objet de réponse non fiable.

## Préconditions avant envoi

1. La lecture FIFO a été commitée.
2. Le claim de l'opération FIFO a été commité dans une transaction distincte.
3. Le lease retourné correspond à l'identifiant de l'opération.
4. L'enveloppe est construite à partir des métadonnées versionnées et des octets canoniques épinglés à l'enqueue.
5. L'enveloppe passe `validate_for_dispatch` contre le document de capacités obtenu par l'adaptateur.
6. Le transport reste fourni par la plateforme ; le crate runtime ne dépend d'aucun client HTTP, SDK Android, SDK navigateur ou SDK Supabase.

Une opération legacy sans octets canoniques vérifiés, un protocole non supporté, un schéma absent, une taille excessive ou un digest incorrect ne doit pas être envoyé.

## Résultats et transitions locales

| Résultat du transport | Validation obligatoire | Transition locale |
|---|---|---|
| `Applied(receipt)` | scope, operation_id et payload_digest identiques à la demande ; date d'accusé non négative | `acknowledge_claimed` puis commit |
| `AlreadyApplied(receipt)` | mêmes contrôles stricts que `Applied` ; le reçu idempotent doit être celui de la même opération et du même digest | `acknowledge_claimed` puis commit |
| Conflit métier explicite | identifiant du conflit identique à l'opération réclamée ; scope fourni par le contexte local vérifié ; lease encore valide | `mark_conflict_claimed` puis commit |
| `PayloadMismatch` ou reçu malformé | aucune acceptation implicite | ne pas acquitter ; conserver l'opération pour diagnostic/reprise contrôlée |
| Erreur réseau, délai dépassé ou réponse inconnue | aucune preuve d'application durable | ne pas acquitter ; conserver l'état réclamé jusqu'à expiration/récupération du lease |
| Échec de transaction locale après réponse valide | le serveur peut avoir appliqué l'opération | ne pas simuler un commit ; conserver la possibilité de rejouer avec la même clé idempotente |

## Ordre de persistance

Pour une acceptation validée :
1. ouvrir une transaction locale sur le même `LocalStorageScope` ;
2. appeler `acknowledge_claimed` avec le lease exact et l'horodatage du reçu ;
3. commit ;
4. ne déclarer la livraison terminée qu'après le succès du commit.

Pour un conflit métier validé :
1. ouvrir une transaction locale sur le même scope ;
2. appeler `mark_conflict_claimed` avec le conflit et le lease exact ;
3. commit ;
4. ne déclarer le conflit enregistré qu'après le succès du commit.

Si le lease a expiré ou a été remplacé pendant l'appel réseau, l'adaptateur doit refuser la mutation. Une réponse tardive ne doit jamais écraser le propriétaire courant.

## Matrice TDD minimale

Les tests doivent être écrits avant l'implémentation de l'orchestrateur de réponse.

- Un reçu exact `Applied` est acquitté après commit.
- Un reçu exact `AlreadyApplied` est traité comme une réussite idempotente.
- Un reçu d'un autre scope n'acquitte rien.
- Un reçu d'un autre operation_id n'acquitte rien.
- Un reçu avec un digest différent n'acquitte rien.
- Un reçu avec un horodatage négatif n'acquitte rien.
- Un conflit portant un autre operation_id n'est pas enregistré.
- Une erreur de transport ne déclenche aucune mutation terminale.
- Un échec de commit local ne produit pas un résultat runtime « terminé ».
- Un lease expiré ou remplacé ne permet aucune mutation.
- Les opérations suivantes restent bloquées tant que la tête FIFO n'a pas reçu un résultat terminal durable.

## Frontière d'architecture

Le runtime orchestre les décisions et les transactions. Les adaptateurs fournissent :
- le document de capacités authentifié et sa stratégie de cache ;
- la construction de l'enveloppe depuis le contexte de session vérifié ;
- le transport et le décodage strict de la réponse ;
- le stockage local et l'horloge.

Le serveur reste responsable de l'authentification, de l'autorisation, de l'isolation du tenant, de l'idempotence atomique et de l'émission du reçu durable. Un document de capacités ne vaut jamais autorisation.

## Statut

- Contrats Core disponibles : `SyncTransportEnvelope`, `SyncCapabilityDocument`, `SyncApplyOutcome`, `SyncApplyReceipt`, `OfflineSyncQueuePort::acknowledge_claimed` et `mark_conflict_claimed`.
- Sous-étape 4/5 : **partiellement implémentée**. `validate_sync_apply_outcome` vérifie le scope, l'identifiant, le digest et l'horodatage ; `persist_sync_apply_outcome` persiste l'acquittement avec le lease exact et ne retourne une réussite qu'après commit. Tests de validation et de persistance ajoutés. Le transport de plateforme, le décodage strict de la réponse distante et l'orchestration d'envoi restent à intégrer.
- Sous-étape 5/5 : **non implémentée**.
- CI `CultureOps Rust Core` réussie sur le commit `066f0bfbba5b8e30b3dd5304e0d068ba3315faeb` : formatage, frontières, tests métier et Clippy. La validation de ce sous-ensemble ne termine pas la sous-étape 4/5 et ne modifie pas le 60 % interne.


## Mise à jour de validation — 11 décembre 2026

La récupération d'un acquittement dont la confirmation de commit local est ambiguë est maintenant intégrée à `run_one_sync_worker_invocation` et validée sur SQLite réel. Après l'erreur au commit d'acquittement, le runtime ouvre une transaction de lecture fraîche : une phase durable `Acknowledged` donne `RecoveredAcknowledgement` sans nouvel appel réseau ; `Pending`, `Conflicted` ou une ligne absente ne sont jamais promues en succès.

Preuves CI sur le commit `d928e0cf113c77580fa1aaf227eeac4af4d67caa` :

- `worker_recovers_only_durable_acknowledgement_after_commit_error_without_resending` — matrice de phases durables dans le runtime.
- `one_shot_dispatch_recovers_acknowledgement_after_sqlite_commit_confirmation_is_lost` — parcours complet worker/SQLite, relecture durable et absence de second envoi.
- Workflows `CultureOps Rust Core` et `CI` : succès.

La sous-étape de récupération du worker est couverte au niveau de l'orchestration Rust. Le transport concret, le décodage strict d'une réponse HTTP, le contrat serveur idempotent transactionnel et les ordonnanceurs de plateforme restent hors périmètre de cette validation. Aucun endpoint ou format réseau ne peut être considéré comme adopté à ce stade.


## Cartographie vérifiée du contrat Core vers le futur adaptateur

Inspection directe de `cultureops-core/src/sync.rs`, `sync_capabilities.rs` et de `cultureops-sync-runtime/src/lib.rs` sur la branche de travail.

### Contrat déjà typé côté Rust

| Élément | Modèle Rust existant | Contrôle runtime |
|---|---|---|
| Identité de l'opération | `SyncOperationId` | corrélation avec l'opération claimée |
| Périmètre | `LocalStorageScope` (utilisateur + organisation) | vérification du scope de l'opération et de l'organisation de l'enveloppe |
| Corps envoyé | `SyncTransportEnvelope` | octets canoniques épinglés, digest, protocole, schéma, taille et capacités |
| Capacités | `SyncCapabilityDocument` | document validé ; explicitement non assimilé à une autorisation |
| Succès | `SyncServerResponse::Applied` / `AlreadyApplied` avec `SyncApplyReceipt` | scope, operation_id, digest, révision serveur non nulle, date non négative |
| Conflit | `SyncServerConflict` | identifiant de l'opération vérifié avant persistance |
| Autres résultats | `Unauthorized`, `RetryableFailure`, `Rejected` | transitions typées, sans acquittement implicite |

Le port concret est actuellement `SyncTransportPort::send(&SyncTransportEnvelope) -> Result<SyncServerResponse, Error>`. Le worker one-shot orchestre déjà sélection FIFO, claim durable, préparation de l'enveloppe, appel du port et persistance du résultat. Son crate ne dépend que de `cultureops-core` ; SQLite n'est qu'une dépendance de développement/tests.

### Travail restant précisément localisé

Le contrat de domaine Core est typé, mais les éléments suivants ne sont pas encore fournis par un adaptateur réseau vérifié :

1. **Sérialisation wire versionnée** de l'enveloppe et du document de capacités, sans dépendre de la représentation mémoire Rust.
2. **Décodage HTTP strict** : statut HTTP + corps borné, JSON invalide, champs manquants/inconnus, types inattendus, codes d'erreur inconnus et incohérence entre statut et résultat.
3. **Authentification de session** : obtention du jeton depuis le contexte de session vérifié, transmission du Bearer token et comportement explicite sur expiration/révocation.
4. **Chargement des capacités** : endpoint et cache à durée définie à convenir ; les capacités ne doivent jamais être utilisées comme preuve d'autorisation.
5. **Adaptateur serveur** : opération métier réelle, contrainte unique `(user_id, organization_id, operation_id)`, comparaison du digest, reçu immuable et mutation métier atomique dans la même transaction.
6. **Tests de conformité réels** : connexions concurrentes, rejeu identique, digest différent, rollback, commit appliqué mais confirmation perdue, isolation entre utilisateurs et organisations.

### Règles de traduction à conserver

- `Applied` et `AlreadyApplied` doivent porter le reçu complet ; aucun statut HTTP seul ne vaut succès.
- Un conflit doit être lié à l'identifiant exact de l'opération soumise.
- Un refus d'authentification ne doit jamais être transformé en erreur transitoire générique.
- Un code distant inconnu ou une réponse tronquée/malformée doit rester non acquittant.
- Le digest transmis doit correspondre aux octets canoniques épinglés ; l'adaptateur ne doit pas reconstruire le payload métier ni le re-sérialiser pour le « réparer ».
- Les clés d'idempotence et reçus du flux BAL-JSON ne sont pas interchangeables avec ceux du worker.

### Ordre de réalisation retenu

1. Formaliser le wire contract versionné à partir des types Core existants et des décisions métier approuvées.
2. Écrire les tests de décodage strict avant le code de décodage.
3. Construire le transport HTTP sans ajouter de dépendance réseau au Core/runtime.
4. Implémenter l'adaptateur serveur avec transaction PostgreSQL réelle et contrainte unique.
5. Exécuter les tests de conformité avec base réelle et connexions indépendantes.
6. Seulement ensuite raccorder les ordonnanceurs Android et Web.

Aucun endpoint, chemin HTTP, JSON wire ou migration supplémentaire n'est présumé par cette cartographie.


## Vérification complémentaire — frontière d'identité et de tenant

Inspection ciblée des définitions `SyncApplyRequest`, `SyncTransportEnvelope`, `SyncApplyReceipt` et `IdempotentSyncApplyPort` dans le Core.

Constats vérifiés :

- `SyncApplyRequest::new` compare le scope de l'opération à `LocalStorageScope::from_context(&context)` avant de construire la demande. Le contexte applicatif porte donc l'identité utilisateur et l'organisation au niveau du Core.
- `SyncTransportEnvelope` expose et transporte explicitement `organization_id`, mais ne contient pas de champ `user_id`. C'est une séparation importante : l'identité utilisateur du contrat serveur ne doit pas être ajoutée comme une valeur déclarative fournie par le payload réseau.
- L'adaptateur HTTP devra obtenir le jeton d'une session authentifiée, et le serveur devra dériver l'utilisateur depuis ce jeton vérifié. L'organisation demandée dans l'enveloppe reste une cible à autoriser côté serveur ; elle ne prouve pas l'appartenance du demandeur.
- `SyncApplyReceipt` conserve le `LocalStorageScope` complet (utilisateur + organisation), alors que l'enveloppe réseau ne transporte que l'organisation. Le décodeur/adaptateur devra donc reconstruire le scope du reçu à partir de l'identité authentifiée côté serveur et de l'organisation autorisée, puis laisser la validation Core comparer ce scope au contexte local.
- Le port `IdempotentSyncApplyPort` exige que l'autorisation, la validation du scope, la déduplication, les écritures métier et l'insertion du reçu soient atomiques dans la transaction fournie. La clé durable prescrite reste `(user_id, organization_id, operation_id)`.

### Conséquence pour le wire contract

Le wire contract doit distinguer trois sources d'autorité : (1) utilisateur issu de la session vérifiée, (2) organisation cible issue de l'enveloppe et contrôlée par le serveur, (3) identité d'opération et digest issus des octets canoniques épinglés. Il ne faut ni ajouter un `user_id` de confiance dans le JSON client, ni accepter une organisation sur la seule base de sa présence dans l'enveloppe. Les tests d'intégration devront inclure un jeton utilisateur valide tentant de synchroniser vers une organisation dont il n'est pas membre, ainsi que deux utilisateurs distincts utilisant volontairement le même `operation_id`.


## Matrice de confiance et cas de conformité

Cette matrice traduit les types Core inspectés en responsabilités d'adaptateur. Elle ne fixe volontairement aucun nom de champ JSON, endpoint HTTP, code de statut ou migration.

| Élément | Source faisant autorité | Contrôle obligatoire | Échec sûr |
|---|---|---|---|
| Identité utilisateur | Session/JWT vérifié par le serveur | Résoudre le sujet authentifié côté serveur ; ignorer toute identité utilisateur déclarée par le client | Refus d'authentification/autorisation, jamais de reçu positif |
| Organisation | `organization_id` de l'enveloppe, comme cible non fiable | Vérifier l'appartenance et le droit `Synchronize` dans la transaction d'application | Aucun effet métier ni reçu |
| Opération | `operation_id` de l'enveloppe | Lier à l'utilisateur authentifié et à l'organisation autorisée par la clé composite | Pas de réutilisation inter-utilisateur |
| Contenu | Octets canoniques épinglés et `payload_digest` | Vérifier algorithme, canonicalisation, version/type et digest sur les octets exacts | Rejet typé, aucun write |
| Reçu | Résultat durable de la transaction serveur | Vérifier scope complet, operation ID, digest, révision non nulle et horodatage | Réponse non acquittante |

### Scénarios minimaux avant activation

1. Utilisateur A autorisé : nouvelle opération, mutation et reçu commités ensemble ; reçu scope = A + organisation cible.
2. Utilisateur A non membre : refus avant toute mutation ; aucun reçu créé.
3. Utilisateurs A et B utilisent le même `operation_id` dans la même organisation : deux clés distinctes, aucune lecture de reçu croisée.
4. Même utilisateur, organisation et operation ID, même digest : renvoyer le reçu initial sans rejouer la mutation.
5. Même clé composite, digest différent : `PayloadMismatch`, reçu initial immuable, aucune mutation additionnelle.
6. Deux connexions PostgreSQL concurrentes livrent la même clé : une seule mutation ; le perdant relit le reçu commité exact et renvoie le résultat de rejeu.
7. Transaction perdante observe un conflit d'unicité alors que le gagnant rollback : aucun `AlreadyApplied` fabriqué ; reprise bornée ou erreur non acquittante.
8. Mutation métier réussie mais insertion du reçu impossible, ou inversement : rollback des deux.
9. Commit serveur réussi mais réponse perdue : rejeu ultérieur renvoie le reçu durable initial sans seconde mutation.
10. Reçu avec mauvais utilisateur, organisation, operation ID ou digest : validation Core échoue et aucun acquittement local n'est persisté.

### Décisions encore ouvertes

- Modèle de transport et format/version du wire contract.
- Durée de conservation des reçus et politique de purge compatible avec la fenêtre de rejeu des clients.
- Catalogue des opérations métier synchronisables et règles de validation propres à chaque payload.
- Classification exhaustive des erreurs serveur et leur caractère terminal/réessayable.
- Stratégie PostgreSQL concrète pour la course sur la contrainte unique et la relecture du reçu après rollback concurrent.

Ces décisions doivent être résolues avant l'écriture du décodeur HTTP ou d'une migration. La matrice sert de base de revue et de critères d'acceptation, pas de spécification wire finalisée.


## Écart de preuve — tests BAL-JSON existants versus exigences du worker

Inspection des tests versionnés `scripts/test-bal-json-authenticated-e2e.mjs` et `supabase/tests/bal-json-authenticated-boundary.test.sql`, ainsi que de la migration `20261130010157_bal_json_workspace_domain_guard.sql`.

### Garanties réellement couvertes par le précédent BAL-JSON

- Le test E2E utilise une stack Supabase locale jetable et refuse explicitement une URL hébergée.
- Il crée un utilisateur réel, ouvre une session Auth, crée une organisation et une adhésion owner, puis appelle l'Edge Function avec le JWT obtenu.
- Il vérifie le refus sans Bearer token (`401`), la première insertion, le rejeu identique avec conservation du même `event_id`, le même `record_id` avec payload modifié (`409`) et l'existence d'un seul événement, d'une seule observation et d'un seul reçu.
- Le test SQL de frontière exécute la RPC sous le rôle `authenticated` avec un sujet JWT valide mais sans adhésion ; il vérifie le refus et l'absence de reçu.
- La migration de garde réapplique les contrôles du domaine biologique et des références dans la RPC, et non uniquement dans l'Edge Function.

### Ce que ces tests ne prouvent pas pour le worker générique

- Ils ne simulent pas deux connexions concurrentes livrant simultanément la même clé.
- Ils ne testent pas deux utilisateurs distincts réutilisant le même identifiant d'opération.
- Ils ne simulent pas le rollback du gagnant pendant qu'un second appel attend sur la contrainte unique.
- Ils ne testent pas la perte de réponse après commit serveur ni la reprise du client sur le reçu durable.
- Ils ne valident pas le digest des octets canoniques du Core : BAL-JSON calcule le SHA-256 du JSON brut reçu.
- Ils ne valident pas la structure complète de `SyncApplyReceipt` ni les opérations métier génériques du worker.

### Décision de réutilisation

Le harness E2E local, le modèle d'authentification JWT, le test de non-appartenance et le principe `INSERT ... ON CONFLICT DO NOTHING` suivi d'une lecture du reçu sont des références réutilisables pour concevoir les tests du worker. Les fixtures, la table de reçus, la RPC et les types BAL-JSON ne doivent pas être réutilisés comme contrat du worker. La suite worker doit ajouter ses propres tests de concurrence à deux connexions, de portée utilisateur/organisation/opération, de rollback concurrent et de commit serveur dont la réponse est perdue.


## Registre de décisions bloquantes — 11 décembre 2026

Ce registre transforme les points ouverts en portes de validation vérifiables. Il ne tranche pas les choix métier ou de compatibilité à la place du propriétaire du produit. Tant qu'une ligne reste « ouverte », aucun décodeur HTTP, endpoint worker ou migration dédiée ne doit être présenté comme implémentation du contrat approuvé.

| ID | Décision à prendre | Minimum à documenter avant approbation | Preuve exigée après implémentation | État |
|---|---|---|---|---|
| WIRE-01 | Version et représentation réseau | Enveloppe, capacités, reçu et erreurs ; règles champs requis/inconnus ; limites de taille ; compatibilité des versions | Tests de sérialisation/désérialisation déterministes et fixtures versionnées | Ouverte |
| RET-01 | Rétention des reçus | Durée minimale, fenêtre maximale de rejeu client, purge, comportement d'une opération rejouée après expiration | Tests autour de la frontière de rétention ; aucune seconde mutation dans la fenêtre garantie | Ouverte |
| OPS-01 | Catalogue initial d'opérations | Identifiants de types, versions de payload, validations métier, autorisations et effet transactionnel de chaque opération | Un test positif et des tests de refus/rollback par opération | Ouverte |
| ERR-01 | Taxonomie des erreurs | Codes stables, statut de retry, caractère terminal, authentification expirée/révoquée, erreur inconnue et réponse malformée | Tests de mapping HTTP/Core ; aucune réponse inconnue ou ambiguë n'acquitte l'outbox | Ouverte |
| PG-01 | Algorithme d'idempotence PostgreSQL | Contrainte unique exacte, transaction d'autorisation + mutation + reçu, comportement du concurrent perdant, rollback et retry borné | Tests avec deux connexions réelles synchronisées, rollback du gagnant, commit confirmé perdu et vérification de l'état durable | Ouverte |

### Dépendances et ordre de fermeture

1. **OPS-01 et WIRE-01** doivent être définies ensemble : le contrat réseau ne peut pas être stable sans savoir quelles opérations et versions il transporte.
2. **ERR-01** doit couvrir les échecs du décodage et du transport, mais aussi les refus métier et les conflits d'idempotence ; un statut HTTP seul ne vaut jamais reçu valide.
3. **RET-01** doit être cohérente avec la politique de retry et la durée pendant laquelle un client peut rester hors ligne. Une purge ne doit pas rendre possible une seconde mutation pour une opération encore rejouable.
4. **PG-01** doit préserver la frontière de confiance : identité issue du JWT vérifié, organisation autorisée dans la transaction, clé composite utilisateur/organisation/opération, digest des octets canoniques exacts, mutation et reçu atomiques.
5. L'implémentation ne démarre qu'après revue des cinq décisions ; les tests de contrat et de décodage précèdent leur implémentation. Les tests serveur utilisent la stack Supabase locale isolée et des connexions PostgreSQL indépendantes.

### Critères de sortie du registre

Le registre est fermé uniquement lorsque chaque décision possède :
- une valeur ou règle normative explicite, sa version et sa justification ;
- les cas limites et le comportement d'échec sûr ;
- des fixtures ou scénarios de test traçables ;
- une approbation explicite avant création d'objets serveur ou migration.

Aucune valeur de rétention, aucun catalogue métier, aucun endpoint et aucun statut d'erreur n'est inventé dans cette mise à jour. Les cinq décisions restent ouvertes ; cette section est un outil de gouvernance et de préparation des tests, pas une spécification réseau finale.


## Inventaire métier préalable au catalogue OPS-01 — 11 décembre 2026

Inspection des contrats Rust présents dans les crates `cultureops-mycology`, `cultureops-laboratory` et `cultureops-green-tech`. Cet inventaire décrit des modèles existants et des candidats à la synchronisation ; il **n'approuve ni leur inclusion dans OPS-01, ni un format wire, ni une opération serveur**.

### Modèles observés

| Contexte propriétaire | Modèle / registre existant | Données et invariants déjà visibles dans le Core | Statut pour OPS-01 |
|---|---|---|---|
| Mycology | `CultureRecord` / `MycologyCultureRegister` | Identité, souche, référence matériau versionnée, parent, génération ; validation de l'unicité, de la souche et de la filiation | Candidat fort ; confirmer création seule ou mutations ultérieures |
| Mycology | `CultureEvent` / `MycologyEventLog` | Culture cible, type d'événement fermé, date, acteur facultatif ; unicité d'identifiant et existence de la culture | Candidat fort ; événement append-only à confirmer |
| Mycology | `SampleRecord` / `MycologySampleRegister` | Culture source, échantillon parent facultatif, date de prélèvement ; unicité, culture et parenté contrôlées | Candidat ; dépendances de création à préciser |
| Mycology | `ObservationRecord` / `MycologyObservationRegister` | Cible culture ou échantillon, catégorie, valeur, date, observateur facultatif ; cible et identifiants validés | Candidat ; règles de correction/suppression non établies |
| Mycology | Catalogue `Species` / `Strain` | Référentiel biologique et rattachement souche-espèce validés | Référentiel dépendant ; ne pas le traiter automatiquement comme opération utilisateur |
| Laboratory | `MeasurementRecord` / `MeasurementRegister` | Sujet culture/échantillon, code variable, valeur numérique finie, unité, date, méthode et instrument facultatifs ; identifiants uniques dans le registre | Candidat fort ; dépend de la résolution du sujet et des règles de correction |
| Green Tech | `ExternalEnvironmentalObservation` | Observation fournisseur, lieu, jeu de données, paramètre, valeur/unité, période observée, date de récupération, résolution, qualité, URL source | Candidat distinct ; preuve externe immuable, pas une mesure IoT ni un diagnostic |
| Green Tech | Requêtes environnementales exportées par `environmental_query` | Contrats de requête fournisseur distincts des observations reçues | À examiner séparément ; une requête externe n'est pas une mutation métier |

### Frontières et exclusions provisoires

- Les crates Mycology, Laboratory et Green Tech sont des contextes propriétaires distincts. Le fait qu'un enregistrement référence un autre contexte ne transfère pas la propriété de son identité.
- Les registres sont des validateurs/agrégats en mémoire ; leur présence ne prouve pas l'existence d'une commande persistante, d'un dépôt transactionnel ou d'une opération réseau.
- Les liens événement-échantillon et observation-événement existent dans le modèle Mycology. Leur synchronisation indépendante ou leur inclusion dans une mutation atomique doit être décidée avec le catalogue, pas déduite de leur seule existence.
- Les mesures de laboratoire attachées à une culture ou à un échantillon conservent une référence typée opaque. La résolution biologique appartient à la couche applicative, pas au crate Laboratory.
- Les observations Green Tech proviennent de fournisseurs et portent une provenance/qualité explicites. Elles ne doivent pas être fusionnées avec les mesures de laboratoire ni avec la télémétrie IoT.
- Aucun type d'opération, nom de commande, payload, règle de suppression, endpoint ou statut HTTP n'est fixé ici. Les champs privés et constructeurs validants du Core doivent guider une future projection versionnée, sans sérialiser directement les structures Rust.

### Décisions à prendre pour fermer OPS-01

1. Définir quelles familles sont réellement modifiables par l'utilisateur et synchronisables, versus référentiels ou données calculées/importées.
2. Pour chaque famille retenue, décider si l'unité atomique est un enregistrement, un événement append-only ou un agrégat avec ses liens.
3. Définir les règles de correction, d'archivage et de suppression, si elles existent ; ne pas les inventer à partir des seuls modèles immuables.
4. Définir les dépendances de création et leur ordre : catalogue/souche, culture, événement, échantillon, observation et mesure.
5. Définir les droits requis et les effets transactionnels pour chaque opération, puis produire les fixtures positives, refusées et rollback.

**Conclusion de l'inspection :** le Core fournit déjà des modèles validants pour les familles Mycology, Laboratory et Green Tech, mais pas encore un catalogue de commandes synchronisables. OPS-01 reste ouverte jusqu'à arbitrage métier explicite ; WIRE-01 ne doit pas figer de payload avant cet arbitrage.


## Qualification des candidats OPS-01 — invariants et autorité — 11 décembre 2026

Une seconde lecture des constructeurs, enums et registres précise les limites de l'inventaire précédent. Les points ci-dessous sont des constats sur le Core actuel, pas une décision de synchronisation.

### Matrice des invariants observables

| Modèle | Invariants déjà imposés par le Core | Ce que le Core ne définit pas |
|---|---|---|
| `CultureEvent` | Type fermé : Created, Transferred, Stored, StatusChanged, SampleCollected, NoteRecorded ; acteur facultatif mais non vide s'il est présent | Autorisation de l'acteur, immutabilité côté serveur, correction/annulation et ordre causal distribué |
| `SampleRecord` | Identité, culture source et parent facultatif ; le registre vérifie l'unicité et l'existence des références de filiation | Suppression, déplacement entre cultures, correction après création, atomicité avec l'événement SampleCollected |
| `ObservationRecord` | Cible typée Culture/Sample ; catégories Morphology, Color, Odor, ContaminationSuspected, Note, Other ; valeur non vide ; observateur facultatif non vide ; registre vérifie l'existence de la cible et l'unicité | Sémantique de révision, auteur authentifié, modération, suppression ou conservation historique |
| `MeasurementRecord` | Sujet opaque Culture/Sample avec référence versionnée ; code variable/unité non vides ; valeur finie ; métadonnées méthode/instrument facultatives ; identifiant unique dans le registre | Résolution de l'existence du sujet par Laboratory, catalogue d'unités, droits, révision et politique de correction |
| `BiologicalCatalog` | Référentiel espèces/souches validé et consulté par identifiant | Workflow de modification, gouvernance du référentiel, provenance d'une mise à jour ou autorité d'édition |
| `ExternalEnvironmentalObservation` | Fournisseur fermé (NASA POWER, Copernicus Sentinel-2, Earth Search AWS) ; type d'observation explicite ; qualité explicite ; valeur et période contrôlées ; provenance HTTPS | Import idempotent, rafraîchissement fournisseur, politique de rétention et autorité pour remplacer une observation |

### Classification provisoire pour la conception

- **Événements Mycology :** candidat naturel à un flux append-only, car le modèle expose un type d'événement et un horodatage mais aucun mutateur. Ce choix reste à confirmer : le Core seul ne prouve pas une politique de conservation immuable.
- **Échantillons, observations et mesures :** modèles construits par validation et exposés par getters ; aucun mutateur de registre n'apparaît dans les contrats inspectés. Une création append-only est envisageable, mais les corrections doivent rester bloquées tant qu'un modèle de révision n'existe pas.
- **Cultures :** le registre porte la validation de l'identité, de la souche, du matériau versionné et de la filiation. Il faut examiner précisément les champs de CultureRecord et le workflow de statut avant de définir une commande ; ne pas déduire un CRUD complet.
- **Catalogue biologique :** à traiter comme dépendance de référence tant qu'un workflow explicite de gestion du catalogue n'est pas identifié. Une synchronisation client de ses mutations n'est pas justifiée par le seul accès en lecture.
- **Green Tech :** l'observation externe est un objet de preuve importée, distinct d'une mesure laboratoire. La provenance fournisseur, la période d'observation et la date de récupération imposent de concevoir séparément l'import et la déduplication ; aucune commande de modification utilisateur n'est attestée.
- **Requêtes fournisseur :** leur contrat ne doit pas être confondu avec l'observation produite. Une requête est une intention de collecte ; l'observation est une donnée externe résultante.

### Ordre de dépendance à préserver dans les futurs tests

1. Référentiel espèce/souche disponible et validé avant l'enregistrement d'une culture.
2. Culture enregistrée avant événement, échantillon ou mesure qui la référence.
3. Échantillon enregistré avant observation ou mesure ciblant cet échantillon.
4. Observation et événement gardent leurs identités propres ; le Core actuel ne prouve pas qu'ils doivent être fusionnés dans une même mutation réseau.
5. Les observations environnementales externes restent indépendantes de ces dépendances Mycology/Laboratory, sauf lien métier explicite qui n'est pas défini dans les modèles examinés.

### Conséquence pour le protocole et la sécurité

Le payload futur ne doit pas accepter un `actor_id` ou un `observer_id` comme preuve d'identité. Ces champs sont des attributs métier facultatifs dans les modèles actuels ; l'identité de sécurité doit provenir du JWT vérifié côté serveur. Le serveur devra ensuite décider si l'acteur déclaré est autorisé, cohérent avec l'utilisateur authentifié ou remplacé par une attribution serveur.

La validation Core ne remplace pas l'autorisation serveur : les contrôles de référence, d'appartenance organisationnelle et d'écriture doivent être réexécutés dans la transaction autorisée. Le registre en mémoire ne constitue pas une preuve de cohérence concurrente entre deux clients.

**Résultat de cette qualification :** elle réduit les hypothèses dangereuses, mais ne ferme pas OPS-01. Restent à arbitrer explicitement les opérations retenues, leur sémantique append-only/révision, les permissions, les liens atomiques et la provenance des imports. WIRE-01, RET-01, ERR-01 et PG-01 restent également ouvertes.


## Qualification OPS-01 — frontière réelle du registre Mycology

Inspection complémentaire de `cultureops-mycology/src/lib.rs`, de l'adaptateur `cultureops-application-adapters/src/mycology_relationships.rs` et du use case générique `cultureops-application/src/biological_use_case.rs`.

### Registre des cultures

- `CultureRecord` est un agrégat de données public construit par struct literal : identifiant de culture, souche, référence opaque de matériel laboratoire, parent optionnel et génération.
- `MycologyCultureRegister::new(catalog, cultures)` valide un instantané complet : unicité des identifiants, existence de la souche dans le catalogue, génération racine égale à zéro, parent existant, même souche entre parent et enfant, génération enfant égale à parent + 1, absence de cycle et cohérence de lignée.
- Le registre expose les cultures et la recherche par identifiant, mais aucun mutateur ou commande métier de création, modification, transfert ou suppression n'a été trouvé dans ce crate.
- La référence de matériel reste volontairement opaque : le registre Mycology ne résout pas le catalogue ni le stock Laboratory.

### Services applicatifs observés

- `MycologyCrossDomainReferenceResolver` résout l'existence des cultures, échantillons, événements et observations et normalise leurs relations biologiques ; il ne crée ni ne modifie ces enregistrements et ne confère aucune autorisation.
- `execute_authorized_biological_use_case` fournit un cadre générique transactionnel : ouverture, autorisation, résolution de la référence biologique, exécution d'une closure, commit ; une erreur avant commit laisse la transaction non commitée. Ce n'est pas une commande Culture spécifique et son closure ne définit pas à elle seule un payload synchronisable.

### Conséquence pour le catalogue d'opérations

Le modèle actuel permet de définir des validations de cohérence d'un instantané Culture, mais ne permet pas d'affirmer qu'une commande métier de création ou de mise à jour existe déjà. Il manque encore une décision explicite sur le cas d'usage initial (création seulement ou cycle de vie plus large), les champs autorisés, l'identité de la souche, la référence de matériel, la politique de correction et l'effet transactionnel attendu.

**Qualification mise à jour :** une opération initiale « enregistrer une culture » est un candidat possible, mais elle ne doit pas être codée dans le wire contract avant approbation de son sens métier et de sa sémantique de correction. Ne pas transformer le constructeur de registre en API de mutation, ni supposer que l'absence de mutateur signifie une politique append-only approuvée.

OPS-01 reste ouverte ; WIRE-01, RET-01, ERR-01 et PG-01 restent ouvertes. Aucun type de payload réseau, endpoint, statut HTTP, migration ou commande n'a été ajouté par cette inspection.


## Qualification OPS-01 — registre de stock et chaîne de production Laboratory

Inspection des modèles `cultureops-laboratory` : lots, mouvements de stock, réservations, opérations de production, consommations, sorties, liens d'intrants et pertes.

### Stock physique

- `MaterialLot` est une réception de lot avec matériau, code fournisseur, date de réception, échéance facultative, quantité et unité. Le constructeur rejette les identifiants/codes/unités vides, quantités non positives ou non finies et échéances antérieures à la réception.
- `MaterialLotRegister` vérifie l'existence du matériau dans le catalogue et l'unicité des identifiants. Il s'agit d'un registre validé en mémoire, sans mutateur de réception ou de correction observé dans ce modèle.
- `StockMovement` est explicitement décrit comme un mouvement immuable : consommation, perte ou ajustement. Les consommations/pertes sont des deltas négatifs ; un ajustement exige un motif. `StockLedger` reconstruit les soldes à partir de la réception et des mouvements, contrôle les dates, l'unicité et l'interdiction d'un solde négatif.
- Les réservations sont représentées par des événements `Reserved` / `Released`, puis reconstruites en état actif. Elles contrôlent lot, quantité disponible et cohérence chronologique.

### Production et traçabilité

- `ProductionOperation` porte l'identité et les métadonnées de planification ; son historique est composé de `ProductionOperationEvent` avec statut, date, acteur facultatif et note facultative.
- `ProductionOperationRegister` valide l'unicité des opérations/événements, l'existence de l'opération, l'ordre temporel et les transitions autorisées entre Planned, Running, Suspended, Completed et Cancelled. Le modèle qualifie explicitement les événements de cycle de vie comme append-only.
- `ProductionConsumption` attribue chaque mouvement physique de consommation à une seule opération et allocation ; son registre vérifie que le mouvement est bien une consommation, que l'allocation et la réservation sont actives au bon moment, que le lot correspond et que les quantités restent dans les limites allouées.
- `ProductionOutput` relie une opération à un lot produit ; le registre vérifie l'état de l'opération, la date de production, l'unicité du lot et l'accord entre quantité/unité déclarées et lot physique.
- `ProductionInputLink` relie une consommation à un lot de sortie, avec contrôles de quantité, d'allocation, de réservation et de chronologie.
- `ProductionLoss` attribue une perte à une consommation et exige la réconciliation complète de la quantité consommée entre sorties et pertes. Les modèles d'amendement de protocole sont eux aussi explicitement append-only et conservent les résultats originaux.

### Candidats de synchronisation et limites

1. **Réception d'un lot** : candidat de création, mais l'atomicité attendue avec le mouvement initial de stock, les réservations éventuelles et les règles d'audit n'est pas définie.
2. **Mouvement de stock** : candidat append-only fortement étayé par le modèle. Il doit être validé avec le solde courant dans une transaction sérialisée/atomique côté serveur ; le calcul d'un registre en mémoire ne protège pas contre deux consommations concurrentes.
3. **Événement de réservation** : candidat append-only, mais la transition réservation/libération et la disponibilité doivent être appliquées atomiquement.
4. **Événement de production** : candidat append-only avec machine d'état explicite. La politique d'acteur reste métier et ne remplace jamais l'identité JWT.
5. **Consommation, sortie, lien d'intrant et perte** : éléments d'une chaîne de traçabilité interdépendante. Leur découpage en commandes réseau et leur ordre d'acceptation doivent préserver les invariants entre stock, allocation, réservation et généalogie.
6. **Correction** : ne pas réécrire les mouvements ou événements historiques. Le modèle fournit des amendements append-only pour les résultats d'exécution de protocole, mais cela ne constitue pas une politique générale de correction pour tous les objets Laboratory.

Les modèles examinés sont des constructeurs et validateurs d'instantanés/ledgers en mémoire. Ils ne prouvent ni persistance serveur, ni commandes applicatives dédiées, ni transaction PostgreSQL déjà implémentée pour ces opérations. Aucun adaptateur de synchronisation ne doit considérer ces registres comme une preuve de concurrence sûre.

**Décision proposée pour OPS-01 :** commencer par un vertical slice restreint et auditable (réception de lot + mouvement initial, ou mouvement isolé sur lot déjà connu) avant d'exposer la chaîne de production complète. Le choix dépend de la règle métier réelle de réception et de la façon dont les quantités sont saisies. Ne pas fixer ce choix sans approbation produit.

OPS-01 reste ouverte ; WIRE-01, RET-01, ERR-01 et PG-01 restent ouvertes. Aucun payload, endpoint, statut HTTP, migration ou commande réseau n'a été créé.

## Qualification OPS-01 — ports applicatifs Laboratory déjà définis

Inspection complémentaire de `cultureops-core/src/application_ports.rs`, des modules `cultureops-application` et des adaptateurs `cultureops-application-adapters`.

### Contrats de persistance présents dans le Core

- `ProductionOperationHistorySnapshot` regroupe une opération, ses événements et une révision. Son constructeur revalide l'historique via `ProductionOperationRegister`.
- `ProductionOperationHistoryPort` expose `load` et `append_event`. L'ajout est spécifié comme un compare-and-append atomique : la révision stockée doit égaler `expected_revision`, un seul événement est ajouté et la nouvelle révision est retournée. Une révision périmée ne doit rien écrire.
- `StockFulfillmentSnapshot` regroupe le ledger de stock/engagement et sa révision.
- `StockFulfillmentAppend` rassemble quatre flux append-only : mouvements, événements de réservation, événements d'allocation et liens de consommation. Un append vide est rejeté.
- `StockFulfillmentPort` expose `load` et `append`. L'adaptateur doit comparer la révision, valider le ledger complet résultant et écrire les quatre flux atomiquement ; une révision périmée ou un ledger invalide ne doit modifier aucun flux.

Ces ports ne sont donc pas de simples modèles de domaine : ils spécifient déjà des frontières de persistance et des garanties de concurrence attendues. Ils restent toutefois des interfaces abstraites. Leur documentation impose également à l'adaptateur de restreindre chaque lecture/écriture au contexte applicatif et de réexécuter l'autorisation et l'isolation organisationnelle.

### Orchestration et adaptateurs effectivement trouvés

- `cultureops-application` expose un `UseCaseUnitOfWork` générique, un port d'autorisation et un exécuteur transactionnel générique. Il ouvre la transaction, autorise, exécute la closure puis commit ; les échecs avant commit laissent la transaction non commitée.
- Le use case biologique ajoute la résolution d'une référence avant l'exécution. Il est orienté résolution biologique et ne constitue pas un use case de réception de lot, de mouvement de stock ou de production.
- `cultureops-application-adapters` contient actuellement les adaptateurs de résolution de références biologiques et de catalogue matériel. Aucun adaptateur concret pour `ProductionOperationHistoryPort` ou `StockFulfillmentPort` n'a été trouvé dans l'inventaire du crate.
- Aucun use case applicatif dédié n'a été identifié pour transformer les objets Laboratory (réception, mouvement, réservation, consommation, sortie, perte) en commandes métier transactionnelles utilisant ces ports.

### Conséquence pour OPS-01

La qualification précédente doit être précisée : les garanties de persistance et de concurrence sont déjà spécifiées au niveau des ports Core, mais leur implémentation concrète et leur orchestration métier restent à construire ou à localiser dans une autre couche.

1. **Historique de production** : le contrat compare-and-append fournit une base exploitable pour les événements de cycle de vie, sous réserve d'un adaptateur réellement transactionnel.
2. **Stock et fulfillment** : le contrat groupé est plus large qu'un simple append de mouvement ; il impose de valider ensemble les mouvements, réservations, allocations et liens de consommation.
3. **Réception de lot** : elle n'est pas couverte explicitement par `StockFulfillmentAppend`, dont les quatre collections ne comprennent pas de création de `MaterialLot`. Il ne faut donc pas prétendre que le port couvre déjà la réception physique.
4. **Production complète** : les ports actuels ne définissent pas à eux seuls la transaction qui lie consommation, sortie, intrants, pertes et lot produit. Le modèle métier et le port de stock doivent être reliés par un use case explicite avant de découper des opérations réseau.

**Décision de conception mise à jour :** ne pas créer un nouveau port générique de stock ou de production avant d'avoir vérifié l'utilisation des ports existants. La prochaine étape technique est de définir, après approbation produit, le premier use case concret qui les orchestre, puis un adaptateur persistant et ses tests de concurrence/rollback. La réception de lot reste un trou contractuel distinct à traiter explicitement.

OPS-01 reste ouverte ; WIRE-01, RET-01, ERR-01 et PG-01 restent ouvertes. Cette qualification documentaire n'ajoute ni endpoint, ni payload réseau, ni migration, ni adaptateur serveur.

## Qualification OPS-01 — niveau réel des implémentations et tests des ports Laboratory

Inspection ciblée des implémentations et tests dans `cultureops-core/src/application_ports.rs`, puis des exports des crates Application et Application Adapters.

### Ce qui est effectivement implémenté

- Un adaptateur mémoire de `MeasurementHistoryPort` est présent dans le module de tests de `application_ports.rs`. Il met en scène une transaction mémoire, des écritures staged jusqu'au commit, un contrôle de révision au commit, l'isolation par utilisateur + organisation, le rejet des doublons, l'abandon des écritures non commités et un scénario de deux transactions concurrentes où une seule gagne.
- Cette implémentation est strictement un banc de test interne au Core. Elle ne démontre ni persistance durable, ni adaptateur SQLite, IndexedDB ou PostgreSQL.
- Pour `ProductionOperationHistoryPort`, les tests visibles couvrent la construction/validation d'un snapshot et le rejet d'un événement lié à une autre opération. Ils n'instancient pas un port concret, ne testent pas `append_event`, le compare-and-append ou le rollback.
- Pour `StockFulfillmentPort`, le test dédié visible vérifie seulement le rejet d'un append vide. Aucun faux adaptateur ni scénario de commit, de révision périmée, d'atomicité multi-flux ou de concurrence n'est présent dans ce module.
- Le crate `cultureops-application-adapters` exporte les adaptateurs de résolution de références Mycology et de catalogue matériel. Son module public ne déclare pas d'adaptateur pour les deux ports Laboratory étudiés.
- Le crate `cultureops-application` exporte un exécuteur générique de use case et des services de résolution/relations ; aucun use case stock/production spécialisé n'est exposé par son `lib.rs`.

### Écart de preuve

Le port Measurement fournit un précédent utile pour la forme des tests de transaction mémoire, mais il ne faut pas extrapoler ses garanties à Stock ou Production. Les interfaces de ces deux ports expriment des garanties plus fortes que les tests actuellement visibles ne prouvent.

| Port | Contrat défini | Implémentation concrète trouvée | Preuve de test ciblée |
|---|---|---|---|
| MeasurementHistoryPort | Append avec révision | Adaptateur mémoire dans les tests Core seulement | Commit, rollback par drop, isolation, doublon, stale revision, course mémoire |
| ProductionOperationHistoryPort | Compare-and-append d'événement | Aucune dans les crates examinés | Snapshot valide et événement étranger rejeté seulement |
| StockFulfillmentPort | Append atomique de quatre flux et révision | Aucune dans les crates examinés | Append vide rejeté seulement |

**Conséquence de séquencement :** avant tout schéma réseau ou migration, construire les tests de contrat de ports pour Production et Stock, en reprenant le niveau de preuve du précédent Measurement sans copier son stockage mémoire comme solution de production. Ensuite seulement, implémenter un adaptateur durable et ses tests sur la base cible réelle. Le test mémoire ne remplacera pas les tests PostgreSQL à deux connexions indépendantes déjà exigés par PG-01.

OPS-01 reste ouverte ; WIRE-01, RET-01, ERR-01 et PG-01 restent ouvertes. Aucun comportement applicatif ou schéma persistant n'a été modifié par cette qualification.


## Qualification OPS-01 — invariants de domaine à préserver par les futurs tests de ports

Inspection complémentaire des sources Laboratory réellement consommées par le Core : `material_lot.rs`, `stock.rs`, `production.rs` et `stock_fulfillment.rs`. Cette passe précise les invariants qu'un adaptateur ne peut pas réduire à un simple contrôle de révision.

### Réception et identité des lots

- `MaterialLot` est une donnée de réception immuable dans le modèle observé : identifiant, matériau catalogue, code fournisseur, date de réception, échéance facultative, quantité et unité.
- Sa construction rejette les identifiants/code/unité vides, les quantités non positives ou non finies et une échéance antérieure à la réception.
- `MaterialLotRegister::new` vérifie l'existence du matériau et l'unicité de l'identifiant, mais le registre exposé ne fournit pas de commande d'ajout ou de correction.
- Le ledger de stock initialise le solde avec la quantité reçue du lot. Les mouvements doivent référencer un lot existant, ne pas précéder sa réception et ne peuvent pas faire passer le solde sous zéro.

**Conséquence :** le futur use case de réception doit traiter la création du lot et son effet sur le stock initial dans une même frontière métier cohérente. Le port `StockFulfillmentAppend` actuel ne transporte pas de `MaterialLot` : on ne peut pas réaliser une réception complète avec ce seul append sans contrat complémentaire ou orchestration explicitement définie.

### Réservations, allocations et consommation physique

Les invariants observés dans les registres sont cumulatifs :

1. Une réservation est unique, référence un lot existant et doit être créée après la réception du lot.
2. Une libération ne peut viser qu'une réservation active et doit conserver le même lot.
3. Une allocation doit référencer une réservation et une opération de production ; son cycle d'événements détermine si elle est encore active.
4. Un lien de fulfillment ne peut référencer qu'un mouvement de type consommation et une allocation existante.
5. La consommation doit intervenir après l'allocation, pendant que l'allocation et la réservation sont actives, sur le même lot, et ne peut dépasser la quantité allouée.
6. Un mouvement physique ne peut être lié qu'une fois ; le ledger vérifie en plus, à chaque point de changement, que les réservations actives restent couvertes par le stock disponible après prise en compte des consommations liées.

Le contrôle du ledger complet résultant est donc indispensable : valider chaque flux isolément ne suffit pas à garantir leur cohérence croisée.

### Cycle de vie des opérations de production

Le registre Laboratory reconstruit l'état courant à partir des événements append-only. Les transitions visibles autorisées sont :

- Planned → Running ou Cancelled ;
- Running → Suspended, Completed ou Cancelled ;
- Suspended → Running ou Cancelled.

Le snapshot Core réutilise cette validation en associant une opération, ses événements et une révision. Le test d'adaptateur devra donc vérifier que l'événement appendé est valide dans l'historique complet, et pas seulement que son identifiant est nouveau.

### Matrice minimale de tests à écrire avant un adaptateur durable

| Port / frontière | Cas positif | Cas de refus sans mutation |
|---|---|---|
| Production history | append d'un événement de transition valide et révision +1 | révision périmée, opération inconnue, événement dupliqué, transition interdite, révision épuisée |
| Stock fulfillment | append cohérent de mouvements + réservation/allocation/lien et révision +1 | révision périmée, mouvement dupliqué, lot inconnu, réservation inactive, allocation inactive, lot différent, surconsommation, couverture de stock insuffisante |
| Transaction commune | commit rend visibles toutes les écritures attendues | abandon/drop ou échec de validation ne rend visible aucun sous-ensemble |
| Concurrence | deux transactions parties de la même révision : une seule commit | la transaction perdante ne publie aucun flux et doit relire l'état gagnant |

Ces cas constituent une matrice de critères, pas une preuve d'implémentation : aucun adaptateur concret n'a été ajouté dans cette tranche. Les tests de ports en mémoire, s'ils sont écrits, devront être explicitement étiquetés comme tests de contrat/fake ; ils ne remplaceront pas les tests d'intégration sur le moteur durable retenu.

### Limites conservées

- Le modèle `MaterialLotRegister` examiné est un validateur en mémoire, pas une preuve de persistance.
- Le port Stock actuel ne porte pas les lots reçus eux-mêmes.
- Les tests du port Production ne couvrent toujours pas l'append transactionnel.
- Les tests du port Stock ne couvrent toujours pas l'atomicité des quatre flux.
- Les corrections métier des réceptions, les annulations après consommation et la politique de correction des événements historiques ne sont pas décidées ici.

OPS-01 reste ouverte. Cette qualification ne fixe ni commande réseau, ni format JSON, ni endpoint, ni migration, ni règle de correction non présente dans le domaine.


## Qualification OPS-01 — séparation des tests du domaine et des tests du port

Une vérification des modules Core `stock_fulfillment.rs`, `production.rs` et `production_output.rs` affine le constat de couverture précédent. Il existe déjà une couverture métier substantielle du ledger et de la généalogie de production ; le manque concerne surtout la frontière transactionnelle des ports, et non l'absence de validation du domaine.

### Tests métier Stock déjà présents dans Core

Le module `stock_fulfillment.rs` contient notamment les tests suivants :

- `partial_consumption_reduces_allocation_and_reservation_commitments_once` : une consommation partielle réduit correctement les engagements d'allocation et de réservation.
- `one_physical_movement_cannot_fulfill_two_allocations` : un mouvement physique ne peut être lié deux fois.
- `loss_movement_cannot_be_linked_as_production_consumption` : une perte ne peut pas être présentée comme consommation de production.
- `integrated_ledger_rejects_unlinked_consumption_of_reserved_stock` : une consommation non liée ne peut pas contourner une réservation.
- `integrated_ledger_rejects_consumption_beyond_the_allocation_total` : le cumul consommé ne peut dépasser l'allocation.
- `integrated_fulfillment_can_consume_stock_held_by_its_reservation` : le lien de fulfillment permet de réconcilier une consommation avec la réservation qui la porte.
- `released_allocation_cannot_be_fulfilled_by_a_later_movement` : une allocation libérée ne peut être consommée ultérieurement.

Le module `production_output.rs` couvre également la traçabilité des pertes, la réconciliation des quantités consommées avec sorties et pertes, les unités incompatibles, les sorties partielles et les références de mouvements inconnues.

### Ce que ces tests prouvent — et ne prouvent pas

Ils prouvent des invariants des agrégats métier en mémoire : construction du ledger, validation croisée, calcul des engagements et généalogie. Ils ne prouvent pas :

- que `StockFulfillmentPort::append` persiste les quatre flux dans une transaction unique ;
- que `ProductionOperationHistoryPort::append_event` réalise un compare-and-append atomique ;
- qu'une révision périmée laisse le stockage durable inchangé ;
- que deux connexions concurrentes ne peuvent pas publier deux révisions gagnantes ;
- que l'autorisation et l'isolation par utilisateur/organisation sont réappliquées dans l'adaptateur.

**Correction de périmètre :** il serait inexact de dire que le domaine Stock/Production n'est pas testé. Le constat exact est que les tests métier existent, mais que les tests d'implémentation transactionnelle des deux ports restent absents dans les crates examinés.

### Ordre de travail révisé

1. Réutiliser les constructeurs et validations des agrégats Core existants ; ne pas réécrire leurs tests métier dans un fake de port.
2. Définir des tests de contrat transactionnel indépendants : révision, visibilité avant/après commit, abandon, atomicité multi-flux, scope et course concurrente.
3. Implémenter l'adaptateur durable seulement après confirmation du moteur et de la stratégie de persistance.
4. Réexécuter les mêmes scénarios contre l'adaptateur réel ; réserver les tests PostgreSQL à deux connexions indépendantes aux garanties serveur de PG-01.

Aucun test ni comportement n'a été modifié dans cette tranche documentaire. OPS-01, WIRE-01, RET-01, ERR-01 et PG-01 restent ouvertes.


## Préconditions exactes du port ProductionOperationHistory — revue du cycle de vie

Inspection directe de `cultureops-laboratory/src/production.rs` et de la façade Core `cultureops-core/src/production.rs`. Cette passe remplace les formulations générales par les contrôles effectivement codés dans le registre métier.

### Validation d'un historique complet

Pour un snapshot donné, `ProductionOperationRegister::new` vérifie :

- l'unicité de l'identifiant d'opération ;
- l'unicité des identifiants d'événements dans l'historique fourni ;
- l'existence de l'opération ciblée par chaque événement ;
- l'absence d'événement antérieur à la création de l'opération ;
- l'absence de régression temporelle dans la séquence des événements d'une même opération ;
- la validité de chaque transition à partir de l'état précédent, l'état initial étant `Planned`.

Les transitions actuellement autorisées sont exactement :

| État courant | État suivant autorisé |
|---|---|
| Planned | Running, Cancelled |
| Running | Suspended, Completed, Cancelled |
| Suspended | Running, Cancelled |
| Completed | Aucune transition définie |
| Cancelled | Aucune transition définie |

L'ordre des événements entre opérations distinctes n'est pas une contrainte de séquencement globale dans ce registre ; l'ordre et la monotonie temporelle sont contrôlés par opération.

### Séquence de test attendue pour append_event

Le port ne reçoit pas l'opération complète à l'append : il reçoit un événement et une révision attendue. Le scénario de conformité doit donc charger l'historique dans la transaction, ajouter l'événement au vecteur existant, reconstruire un `ProductionOperationHistorySnapshot` valide et ne publier le nouvel état qu'au commit.

| Scénario | Résultat attendu |
|---|---|
| Révision attendue égale, transition valide | Historique étendu, révision +1 |
| Révision attendue périmée | Conflit, aucun événement visible après commit |
| Identifiant d'événement déjà présent | Refus, historique inchangé |
| Événement pour une autre opération | Refus, historique inchangé |
| Horodatage antérieur à la création ou régression temporelle | Refus, historique inchangé |
| Transition non autorisée | Refus, historique inchangé |
| Révision égale à `u64::MAX` | Refus sans débordement ni mutation |
| Transaction abandonnée après append valide | Aucun événement publié |
| Deux transactions partent de la même révision | Un seul commit accepté ; l'autre est refusé sans écriture |

Le contrôle de révision et la reconstruction du snapshot doivent faire partie de la même unité transactionnelle. Valider le snapshot avant une écriture séparée, ou contrôler la révision hors transaction, laisserait une course entre validation et publication.

### Limite de preuve

La façade Core délègue la validation au registre Laboratory ; elle ne constitue pas un adaptateur de persistance. Les scénarios ci-dessus sont des critères de conformité pour un futur adaptateur et ne sont pas présentés comme des tests exécutés. Aucun moteur de stockage, stratégie de verrouillage, code d'erreur d'adaptateur ou comportement de correction d'historique n'est choisi ici.


## Préconditions exactes du port StockFulfillment — reconstruction du ledger complet

Inspection directe de `cultureops-core/src/stock_fulfillment.rs` et de `cultureops-core/src/application_ports.rs`. Le point structurant est que `StockFulfillmentLedger::new` ne valide pas quatre flux isolément : il reconstruit un agrégat à partir des quatre historiques **et** d'un `MaterialLotRegister`.

### Ordre réel de validation du domaine

La construction du ledger intégré exécute les étapes suivantes :

1. `StockLedger::new(movements, lots)` : chaque mouvement est vérifié contre le registre des lots et les règles de stock, dont la chronologie et l'absence de solde négatif.
2. `reservation_register_for_fulfillment(reservation_events, lots, stock)` : les références de lots sont résolues et les événements de réservation sont validés dans le contexte du stock reconstruit.
3. `StockAllocationRegister::new(allocation_events, reservations)` : les allocations sont contrôlées par rapport aux réservations.
4. `StockFulfillmentRegister::new(links, lots, stock, reservations, allocations)` : chaque lien doit viser un mouvement de consommation et une allocation valide, au bon lot et au bon moment ; les quantités consommées ne peuvent dépasser l'allocation.
5. `validate_reserved_stock_coverage(lots)` : le stock disponible doit couvrir les engagements réservés à chaque point de contrôle historique.

Il s'agit donc d'une validation croisée temporelle. Un append peut être individuellement bien formé dans son flux et néanmoins invalider l'agrégat complet.

### Dépendance catalogue à résoudre avant l'adaptateur

Le contrat `StockFulfillmentPort::append` reçoit le contexte, les quatre flux et la révision attendue, mais ne reçoit pas de `MaterialLotRegister`. Le snapshot expose le ledger validé, mais pas explicitement le registre de lots utilisé pour le construire.

Conséquence : un adaptateur durable ne peut pas reconstruire fidèlement le ledger à partir des seuls quatre flux, sauf s'il dispose d'une source autoritative, cohérente et scoped du catalogue des lots. Ce point doit être explicité dans la conception d'implémentation : provenance du catalogue, isolation utilisateur/organisation, cohérence de lecture avec la transaction et comportement lorsqu'un lot référencé n'est plus résolvable. Le registre des lots ne doit pas être silencieusement remplacé par un catalogue global ou par des données client non vérifiées.

Cette observation ne prouve pas qu'il manque un champ dans l'API publique : le catalogue peut être une dépendance interne de l'adaptateur. Elle identifie toutefois une précondition actuellement implicite du contrat de persistance. Il ne faut pas modifier la signature du port avant d'avoir décidé si les lots sont immuables et comment leur registre est chargé dans le même périmètre transactionnel.

### Matrice de conformité Stock à appliquer à un adaptateur réel

| Scénario | Résultat attendu |
|---|---|
| Append valide dans un seul flux | Nouveau ledger complet valide, révision +1 après commit |
| Append combinant mouvements, réservation, allocation et lien | Les quatre flux sont publiés ensemble ou aucun ne l'est |
| Révision périmée | Aucun des quatre flux ne change |
| Référence de lot absente du catalogue autoritatif | Refus, aucun flux publié |
| Mouvement qui rend le stock négatif | Refus, aucun flux publié |
| Réservation/allocation/lien incohérent | Refus du ledger reconstruit, aucun flux publié |
| Lien vers mouvement non consommé ou déjà lié | Refus, aucun flux publié |
| Consommation au-delà de l'allocation | Refus, aucun flux publié |
| Couverture des réservations insuffisante à un checkpoint | Refus, aucun flux publié |
| Transaction abandonnée après append valide | Aucun flux publié |
| Deux transactions partent de la même révision | Un seul commit accepté ; aucun mélange partiel des flux |

### Limite de preuve et décision différée

Aucun adaptateur durable du port Stock n'a été trouvé dans les crates d'application/adapters inspectées précédemment. Les critères ci-dessus ne sont donc pas des tests d'adaptateur exécutés. Le choix de stockage du catalogue de lots, son modèle de version et son verrouillage transactionnel restent ouverts ; aucune migration ni modification de signature n'est introduite par cette note.


## Résolution des lots — portée réelle des adaptateurs existants

Revue complémentaire de `cultureops-application-adapters/src/material_catalog.rs`, `cultureops-application-adapters/src/lib.rs` et `cultureops-laboratory/src/material_lot.rs`.

### Ce qui existe déjà

- `LaboratoryMaterialCatalogResolver` résout une `MaterialCatalogReference` opaque contre un `MaterialRegister`.
- Ce resolver valide l'identité d'un **matériau catalogue** (`MaterialId`), pas l'identité d'un lot physique (`MaterialLotId`).
- `MaterialLotRegister::new` construit un registre de lots à partir d'une liste de `MaterialLot` et d'un `MaterialRegister`, puis expose `lots()` et `lot(id)` en lecture seule.
- Les données d'un lot comprennent identifiant, matériau, code fournisseur, réception, péremption, quantité et unité. Les lots ne sont pas ajoutés par `StockFulfillmentAppend` ; les quatre flux d'append concernent mouvements, réservations, allocations et liens de consommation.
- Aucun `LaboratoryMaterialLotResolver` ni adaptateur durable `StockFulfillmentPort` n'est exporté par le crate `cultureops-application-adapters` actuellement inspecté.

### Conséquence architecturale

Le resolver de matériaux existant ne suffit pas à satisfaire la dépendance de `StockFulfillmentLedger::new` : confondre `MaterialId` et `MaterialLotId` serait une erreur de domaine. En revanche, il n'est pas nécessaire de modifier immédiatement `StockFulfillmentPort` : son adaptateur peut charger, dans la transaction et le scope autorisé, le `MaterialRegister` puis le `MaterialLotRegister` nécessaires à la reconstruction.

Cette voie n'est correcte que si les lots sont conservés comme données de référence autoritatives et si leur chargement est cohérent avec les flux reconstruits. La réception/création des lots relève d'un futur flux de commande distinct ; elle ne doit pas être glissée dans l'append des mouvements et réservations sans décision métier explicite.

### Décisions qui restent nécessaires avant l'implémentation

1. Définir le port de lecture scoped du registre des lots (ou la dépendance équivalente de l'adaptateur) et sa frontière transactionnelle.
2. Décider si les données d'un lot sont immuables après réception ; si une correction est permise, définir son historique et son effet sur les ledgers déjà enregistrés.
3. Garantir que le catalogue matériau et le registre de lots sont lus sous le même utilisateur/organisation autorisés que les quatre flux.
4. Définir le comportement en cas de lot absent, matériau absent ou référence historique devenue invalide : refus explicite et aucune écriture partielle.

Aucun port, modèle de correction, migration ou table n'est ajouté dans cette tranche. Le constat est limité aux fichiers et exports examinés ; il ne prétend pas exclure toute implémentation située hors des crates inspectées.


## Qualification SQLite — stockage local scoped disponible, mais sans modèle typé de lots

Inspection de `cultureops-storage-sqlite/src/lib.rs` (schéma local v9) :

- `local_records` possède une clé primaire composite `(user_id, organization_id, record_type, record_id)` et stocke un `payload` opaque.
- `SqliteTransaction::put_record` insère sans écraser une clé existante ; `get_record` ne lit que dans la partition utilisateur + organisation portée par la transaction.
- `begin_local` ouvre une transaction SQLite `BEGIN IMMEDIATE` liée au `LocalStorageScope`. Le `Drop` de `SqliteTransaction` exécute `ROLLBACK` tant que `commit` n'a pas réussi.
- À l'inverse, les mesures ont déjà un stockage relationnel typé dédié : tables d'historique et d'enregistrements, révision, ordre d'ajout, contraintes de clés et port `MeasurementHistoryPort`.
- Aucun type, table, migration, encodeur/décodeur ou port dédié aux `MaterialLot` n'a été trouvé dans ce crate lors de cette inspection ; le terme `MaterialLot` n'y apparaît pas.

### Ce que ce précédent permet — et ne permet pas

Le stockage générique fournit une base transactionnelle et une partition locale robuste pour prototyper des enregistrements opaques. Il ne garantit pas à lui seul : validation de `MaterialLot`, reconstruction de `MaterialLotRegister`, cohérence avec `MaterialRegister`, ordre historique des réceptions/corrections, ni révision atomique des quatre flux de stock. Un payload opaque ne doit donc pas devenir la source de vérité implicite du ledger sans encodeur versionné, décodage strict et tests de reconstruction.

Le stockage relationnel des mesures est un précédent plus fort pour le modèle d'implémentation : tables scoped, révision et historique typé. Il reste toutefois un précédent de conception, pas une justification pour copier ses tables ou ses contraintes au stock.

### Décision technique affinée

Pour un premier adaptateur SQLite, le choix recommandé à instruire est un stockage relationnel typé des lots, scoped par `(user_id, organization_id)`, chargé dans la même transaction SQLite que les mouvements, réservations, allocations et liens. Le `MaterialRegister` et les lots doivent être reconstruits et validés avant toute écriture ; la révision du ledger doit couvrir l'ensemble cohérent des flux et des références lues. Les tables exactes, contraintes, révisions et règles de correction restent à concevoir avec des tests avant migration.

Le stockage `local_records` reste utilisable pour des données réellement opaques, mais il ne constitue pas le contrat de persistance métier des lots. Aucun changement de code ou migration n'est effectué dans cette qualification.


## Qualification de révision — portée de l'agrégat StockFulfillment

Relecture croisée de `cultureops-core/src/application_ports.rs` et de l'implémentation `MeasurementHistoryPort` dans `cultureops-storage-sqlite/src/lib.rs`.

### Portée que le contrat expose aujourd'hui

- `StockFulfillmentPort::load` et `append` reçoivent `ApplicationContext`, mais aucun identifiant de laboratoire, dépôt, emplacement ou agrégat supplémentaire.
- `StockFulfillmentSnapshot` porte un seul `revision: u64` pour le `StockFulfillmentLedger` complet.
- `StockFulfillmentAppend` regroupe les quatre flux append-only : mouvements, événements de réservation, événements d'allocation et liens de consommation.
- Le contrat exige que les quatre flux restent inchangés si la révision est périmée ou si le ledger reconstruit est invalide.

**Interprétation prudente :** avec la signature actuelle, l'unité de concurrence représentable est le ledger complet du couple utilisateur + organisation. Rien dans le port n'autorise à partitionner la révision par lot ou par laboratoire. Si BA Labs doit gérer plusieurs dépôts ou laboratoires indépendants dans une même organisation, il faudra décider si ce port représente volontairement un ledger organisationnel unique ou s'il manque une clé d'agrégat métier. Ne pas introduire cette clé par supposition.

### Précédent de révision SQLite

`MeasurementHistoryPort::append` montre un schéma éprouvé pour une histoire ciblée : lire la révision, comparer `expected_revision`, calculer `next_revision` avec `checked_add`, insérer les faits, puis mettre à jour la révision dans la même transaction. Le stockage SQLite démarre par `BEGIN IMMEDIATE`, ce qui sérialise les écrivains locaux. Cette implémentation est un précédent de mécanisme, pas une implémentation réutilisable telle quelle : le stock doit reconstruire et valider un agrégat composé de plusieurs flux et de son catalogue de lots.

### Contrat de transaction à tester pour le stock

1. `load` lit la révision et tous les flux sous le même scope et dans la même transaction ; le catalogue matériau et le registre des lots doivent être lus dans cette même vue cohérente.
2. `append` vérifie la révision de l'agrégat complet avant d'accepter les faits ; la révision absente correspond à l'état initial uniquement si cette convention est confirmée pour l'adaptateur.
3. L'adaptateur reconstruit les flux existants + changements, valide `MaterialRegister`, `MaterialLotRegister` et `StockFulfillmentLedger`, puis écrit tous les faits et avance la révision une seule fois.
4. Toute erreur avant commit — conflit de révision, référence absente, invariant de domaine, contrainte SQL — doit laisser les quatre flux et la révision inchangés.
5. Deux transactions concurrentes fondées sur la même révision ne peuvent toutes deux publier : une seule avance l'agrégat ; l'autre reçoit un conflit sans écriture partielle.
6. Un test de réouverture confirme que les quatre flux et la révision reconstruisent le même snapshot après redémarrage.

### Décision encore bloquante

Avant de fixer les clés SQL, confirmer l'unité métier du ledger : organisation entière ou sous-périmètre explicite (laboratoire/dépôt). Cette décision détermine la clé primaire de la révision, les index et les tests d'isolation. Aucune migration ni clé de partition additionnelle n'est créée dans cette tranche.


## Qualification des corrections de lots — préserver la base historique

Inspection de `cultureops-laboratory/src/material_lot.rs` et `stock.rs`.

### Constat vérifié dans le domaine

- `MaterialLot` est construit par `new` et expose ses champs par accesseurs ; aucune méthode de mutation, correction ou suppression n'est définie dans le fichier examiné.
- `MaterialLotRegister` valide l'unicité de l'identifiant et la référence au matériau, puis expose le registre en lecture seule.
- `StockLedger::balance` et `balance_at` partent tous deux de `MaterialLot.quantity()` puis additionnent les mouvements du lot. La quantité reçue est donc la base de tous les soldes, présents et historiques.
- `StockMovementKind::Adjustment` existe déjà. Il accepte un delta positif ou négatif, exige une raison non vide et passe par les validations chronologiques et de non-négativité du ledger.
- Les ajustements sont des mouvements de stock ; ils ne modifient pas les métadonnées du lot (code fournisseur, date de réception, péremption, matériau ou quantité reçue initiale).

### Règle de conservation proposée

1. Traiter l'identité du lot, son matériau, sa réception et sa quantité initiale comme un fait de réception immuable une fois référencé par des mouvements ou réservations.
2. Corriger un écart de quantité constaté après réception au moyen d'un mouvement `Adjustment` daté au moment réel de la constatation, avec motif explicite ; ne pas réécrire `MaterialLot.quantity()` et ne pas antidater artificiellement l'ajustement.
3. Ne jamais réutiliser un identifiant de lot pour représenter une autre réception ou un autre matériau.
4. Pour les erreurs de métadonnées (code fournisseur, péremption, unité, matériau), le domaine actuel ne fournit pas de journal de correction. Avant d'autoriser ces corrections, décider s'il faut un événement append-only dédié et définir comment les vues historiques restituent la valeur connue à chaque date.
5. Une correction de quantité initiale erronée à la réception est un cas distinct d'un écart d'inventaire ultérieur. Le modèle actuel ne permet pas de la représenter sans changer le fait initial ou introduire une sémantique dédiée ; ne pas détourner un ajustement ordinaire sans décision métier explicite.

### Cas de test à exiger avant persistance

- Une réception initiale reste inchangée après un ajustement ultérieur.
- Le solde avant la date de l'ajustement reste identique ; le solde à partir de sa date reflète le delta.
- Un ajustement sans motif, antérieur à la réception, non fini ou conduisant à un solde négatif est refusé.
- Une correction de code fournisseur ou de péremption ne peut pas écraser silencieusement les métadonnées utilisées par l'historique.
- Une correction d'erreur de saisie initiale n'est pas confondue avec un comptage physique ultérieur.

Aucune nouvelle API de correction, aucun événement de métadonnées et aucune migration ne sont ajoutés dans cette qualification. La règle proposée préserve les faits déjà représentés par le domaine sans prétendre résoudre les corrections de réception initiale.


## Qualification de l'archivage des lots — stabilité des références historiques

Inspection complémentaire de `cultureops-laboratory/src/material_lot.rs`, `stock.rs`, `core/src/application_ports.rs` et `storage-sqlite/src/lib.rs`.

### Constat vérifié

- `MaterialLotRegister` ne propose que la construction, l'énumération et la recherche par identifiant ; aucune opération d'archivage, de retrait ou de suppression n'est définie dans le domaine examiné.
- Les mouvements, réservations, allocations et liens de consommation utilisent l'identifiant stable du lot. La reconstruction de `StockLedger` et de `StockFulfillmentLedger` dépend de la résolution de cet identifiant dans le registre fourni.
- La suppression d'un lot encore référencé rendrait donc la reconstruction historique impossible ou invalide. Le modèle ne définit pas de stratégie de remplacement automatique.
- Le crate SQLite examiné ne possède pas de table typée ni d'adaptateur `MaterialLot` ; ses enregistrements génériques opaques ne prouvent pas une politique d'archivage ou de conservation référentielle pour les lots.

### Recommandation de conception

1. Distinguer l'état opérationnel « utilisable pour de nouvelles opérations » de l'existence historique du lot.
2. Préserver l'identité et les données nécessaires à la reconstruction tant qu'un mouvement, une réservation, une allocation ou un lien historique y fait référence.
3. Si le produit exige le retrait d'un lot, privilégier un état d'archivage/réservation d'inéligibilité pour les nouvelles opérations, sans effacer le fait de réception ni les références historiques.
4. Définir séparément le traitement des lots jamais utilisés : même dans ce cas, la suppression doit respecter la politique d'audit et les règles de synchronisation/réplication.
5. Ne pas confondre archivage, péremption et stock nul : un lot périmé peut rester nécessaire à l'historique, et un lot à solde nul peut conserver des liens de production.

### Contrats à tester lorsque la règle métier sera approuvée

- Un lot archivé reste résolvable pour reconstruire les historiques existants.
- Un lot archivé est refusé pour une nouvelle réservation ou allocation, sans invalider les engagements historiques déjà enregistrés.
- Les mouvements et liens antérieurs restent consultables après archivage.
- Une tentative de suppression d'un lot référencé est refusée ou convertie en archivage selon la règle métier retenue.
- L'isolation par utilisateur et organisation s'applique aussi à la lecture des lots archivés.

### Décisions encore ouvertes

Le domaine actuel ne définit ni statut d'archivage, ni commande de retrait, ni politique de purge. Le périmètre de rétention, la réversibilité de l'archivage et le traitement des lots non référencés doivent être décidés avant d'ajouter un champ, un événement, un port ou une migration. Aucun comportement ni schéma n'est inventé dans cette tranche.


## Qualification de l'ordre des mouvements — égalité des horodatages

Inspection de `StockLedger::new`, `balance_at` et du test `ledger_sorts_movements_chronologically_and_keeps_equal_time_order` dans `cultureops-laboratory/src/stock.rs`.

### Comportement actuellement établi

- Le ledger trie les mouvements avec `sort_by_key(occurred_at)` : l'ordre chronologique est appliqué par horodatage.
- Le tri utilisé est stable. Pour deux mouvements ayant le même `occurred_at`, leur ordre relatif d'entrée est conservé.
- Le test existant confirme ce contrat : deux mouvements au même instant restent dans l'ordre de la collection fournie.
- Le solde est recalculé mouvement par mouvement ; chaque étape intermédiaire doit rester non négative. Par conséquent, deux mouvements simultanés de signes opposés peuvent produire une validation différente selon leur ordre relatif, même si leur somme finale est identique.
- Les lectures historiques incluent tous les mouvements dont l'horodatage est inférieur ou égal à la date demandée.

### Conséquence pour la persistance

L'horodatage seul ne suffit pas à reconstruire nécessairement le même ledger. Un adaptateur durable doit préserver un ordre déterministe entre mouvements de même horodatage. Un ordre SQL implicite ou non spécifié ne constitue pas un contrat.

Avant d'implémenter l'adaptateur, choisir explicitement l'une de ces règles :
1. persister et restituer un numéro de séquence stable attribué à l'append ;
2. imposer un ordre métier déterministe par identifiant, ce qui changerait le contrat actuel et demanderait une décision de domaine ;
3. interdire les horodatages égaux pour un même lot, ce qui serait une contrainte nouvelle et potentiellement trop restrictive.

La première option préserve le comportement actuel le plus directement, à condition que l'ordre d'append soit attribué atomiquement et conservé lors des relectures et synchronisations.

### Tests de conformité à ajouter au futur adaptateur

- Deux mouvements d'un même lot au même horodatage sont relus dans leur ordre d'append exact.
- Fermer puis rouvrir la base reconstruit le même ordre et le même résultat de validation.
- Deux mouvements simultanés dont l'ordre change la validité ne sont pas réordonnés silencieusement par le stockage.
- La pagination, la synchronisation et la reconstruction d'un snapshot ne modifient pas l'ordre relatif des événements ex æquo.

Aucun champ de séquence, contrainte d'unicité temporelle ou changement du domaine n'est ajouté ici. La décision est laissée ouverte jusqu'à la conception du port et de l'adaptateur de stock.


## Comparaison des historiques du laboratoire — ordre append et horodatages égaux

Inspection croisée de `production.rs`, `status.rs`, `amendment.rs` et `execution.rs` dans `cultureops-laboratory`.

### Constat vérifié

- `ProductionOperationRegister` conserve le vecteur d'événements fourni. Il rejette une régression temporelle par opération, mais accepte deux événements consécutifs au même horodatage.
- `ExperimentStatusRegister` applique la même règle : horodatages non décroissants par expérience, égalité acceptée, et transitions validées dans l'ordre du vecteur fourni.
- Les méthodes de statut courant (`current_status` et `status`) prennent le dernier événement correspondant dans ce vecteur. L'ordre de restitution fait donc partie du résultat métier.
- `ProtocolStepOutcomeAmendmentRegister` valide la chaîne à partir des parents déjà rencontrés dans le vecteur : une correction peut partager l'horodatage de son parent, mais le parent doit être présent avant elle. `effective_status` retient le dernier amendement correspondant dans l'ordre du vecteur.
- `ProtocolExecutionRegister` expose les résultats enregistrés ; une vue de progression peut les ordonner par numéro d'étape, mais cela ne remplace pas l'ordre de la chaîne d'amendements.
- Contrairement au stock, ces registres ne trient pas globalement les événements par horodatage pendant leur construction. Ils valident l'ordre reçu et le conservent.

### Contrat commun à retenir pour les adaptateurs

Le temps métier et l'ordre de publication sont deux informations distinctes. Pour les flux append-only examinés, une date identique ne permet pas de déduire l'ordre des transitions ou des corrections. Le stockage doit restituer l'ordre d'append exact à l'intérieur de chaque flux, y compris après redémarrage, pagination et synchronisation.

Pour le stock, le tri chronologique stable doit également préserver l'ordre d'entrée parmi les événements ex æquo. Pour les cycles de production, d'expérience et d'amendement, le stockage ne doit pas réordonner les événements selon leur date ou leur identifiant avant reconstruction.

### Tests de conformité à exiger

1. Deux transitions valides du même objet au même horodatage sont relues dans l'ordre d'append et produisent le même état courant.
2. Une transition terminale suivie d'une transition qui serait autrement valide est rejetée dans le même ordre qu'en mémoire, même si les dates sont égales.
3. Un amendement et son parent peuvent partager la même date ; la relation parent-enfant et l'ordre d'append restent préservés.
4. Une lecture paginée puis recomposée donne exactement le vecteur initial, sans tri secondaire implicite.
5. Une reconstruction après fermeture/réouverture donne les mêmes résultats de validation et le même état courant.
6. Les tests couvrent séparément chaque flux : ordre global entre objets distincts n'est pas nécessairement une règle métier, alors que l'ordre relatif des événements d'un même objet l'est.

Aucune séquence SQL, colonne, clé ou migration n'est créée dans cette tranche. Le mécanisme physique de séquencement reste à définir dans le contrat du port durable, mais il devra préserver l'ordre observable par ces registres.


## Qualification du modèle SQLite de révision et de séquencement — précédent MeasurementHistory

Inspection du schéma de `measurement_histories` / `measurement_records`, de `begin_local`, de l'implémentation `MeasurementHistoryPort<SqliteTransaction>` et de ses tests dans `cultureops-storage-sqlite/src/lib.rs`.

### Mécanisme effectivement implémenté

- Chaque historique de mesures est partitionné par `user_id + organization_id + target_type + target_id`. La table parent stocke une révision entière non négative.
- Chaque enregistrement porte un `append_order` unique dans cette partition. L'adaptateur utilise la révision courante comme valeur d'append, puis incrémente la révision ; la lecture restitue les enregistrements par `append_order ASC`.
- L'identifiant de mesure est unique à la fois dans l'historique et dans le périmètre utilisateur/organisation.
- `begin_local` ouvre une transaction `BEGIN IMMEDIATE`. La connexion configure un délai d'attente de verrou de cinq secondes. Le verrou d'écriture SQLite est au niveau de la base, pas une réservation indépendante par historique ou par organisation.
- Dans la transaction, l'append vérifie le contexte, compare la révision attendue à la révision stockée (absence = zéro), vérifie l'identifiant, crée l'en-tête si nécessaire, insère la mesure avec l'ordre d'append, puis avance la révision par mise à jour conditionnelle.
- Le commit publie les changements ensemble. Le drop d'une transaction active déclenche un rollback.
- Le schéma garantit l'unicité de l'ordre d'append et des identifiants par les contraintes SQL ; il n'utilise pas l'horodatage métier pour ordonner les lignes.

### Preuves déjà présentes dans les tests

- Round-trip typé conservant l'ordre d'append même lorsque la seconde mesure a un horodatage métier antérieur à la première.
- Lecture chronologique distincte de la lecture dans l'ordre d'append.
- Refus d'une révision obsolète et d'un identifiant dupliqué sans mutation persistée.
- Rollback d'un append lorsque la transaction est abandonnée.
- Refus d'une première écriture avec révision attendue incorrecte sans création d'historique vide.
- Tests de verrou démontrant qu'un second `BEGIN IMMEDIATE` est bloqué tant que la transaction d'écriture est active, puis peut démarrer après commit ou drop.
- Test de commit échoué démontrant le rollback et la libération du verrou.

### Limites à ne pas extrapoler au stock

Ce précédent prouve un modèle concret pour un flux simple de mesures. Il ne prouve pas encore :
- la reconstruction et la validation atomiques d'un agrégat de stock composé de quatre flux ;
- la lecture cohérente du catalogue et des lots avec ces flux dans le même périmètre transactionnel ;
- la concurrence de deux commandes métier complètes sur le même agrégat de stock, avec vérification de la révision et reconstruction avant publication ;
- une isolation concurrente par organisation : SQLite sérialise les écrivains au niveau de la base ;
- le comportement multi-appareils ou la convergence d'une synchronisation distribuée.

### Contrat à reprendre pour les prochains adaptateurs locaux

Le modèle de mesures fournit un précédent crédible : révision d'agrégat, séquence d'append indépendante de la date métier, transaction immédiate, écriture conditionnelle et rollback global. Pour StockFulfillment, il faudra en plus reconstruire et valider les quatre flux ainsi que les références catalogue/lots avant de publier une seule nouvelle révision.

Tests spécifiques encore nécessaires pour StockFulfillment :
1. deux connexions ouvrent des transactions concurrentes ; le second écrivain ne peut pas lire/valider puis publier sur un état devenu obsolète ;
2. une seule commande basée sur une révision donnée est publiée ; l'autre relit le nouvel état et échoue avec conflit de révision ou est explicitement rejouée ;
3. les quatre flux et la révision restent inchangés si la validation d'un flux ou de l'agrégat échoue ;
4. l'ordre d'append est conservé séparément dans chaque flux, y compris pour les horodatages égaux ;
5. une fermeture/réouverture reconstruit le même ledger validé et la même révision.

Aucune table de stock, séquence SQL, stratégie de partition ou migration n'est créée ici. Le verrou SQLite global est une caractéristique du backend local actuel, pas une garantie à transposer telle quelle au backend PostgreSQL.


## Séparation des révisions locales et serveur — qualification du contrat de transport

Inspection croisée de `SyncTransportEnvelope`, `SyncApplyReceipt`, `SyncApplyRequest`, de `dispatch_claimed_delivery` et de `validate_sync_apply_outcome`.

### Ce que le code distingue déjà

- Les révisions des ports métier locaux (mesures, production, stock) sont des jetons de concurrence gérés par l'adaptateur de stockage. Elles protègent un historique ou un agrégat local précis.
- `SyncTransportEnvelope.expected_revision` est un champ optionnel `u64`, fourni explicitement à `from_apply_request`. Le constructeur ne le lit pas depuis un snapshot métier et ne le calcule pas depuis la révision SQLite.
- `SyncApplyReceipt.server_revision` est une valeur renvoyée par le serveur. Le runtime vérifie actuellement qu'elle est non nulle, mais ne la compare à aucune révision locale.
- Le reçu est lié à l'utilisateur/organisation, à l'opération et au digest. Il ne porte pas de type/identifiant d'agrégat métier dans sa structure actuelle.
- Le runtime reçoit une enveloppe déjà construite ; il vérifie ses capacités et son intégrité avant transport, puis valide le reçu et acquitte l'opération locale. Il ne synchronise pas automatiquement une révision d'agrégat locale avec `server_revision`.

### Conséquence

Il serait incorrect de traiter implicitement la révision SQLite comme la révision serveur, ou de copier systématiquement `snapshot.revision()` dans `expected_revision`. Les deux compteurs n'ont ni source, ni périmètre, ni garantie d'identité établis par le code actuel.

Le champ `expected_revision` constitue aujourd'hui un emplacement de contrat de transport, pas encore une preuve que le serveur applique un compare-and-swap sur un agrégat métier déterminé. Sans identité explicite de l'agrégat et définition de la portée de la révision, un serveur ne peut pas interpréter ce nombre de manière non ambiguë.

De même, `server_revision > 0` prouve seulement que le reçu contient une valeur non nulle. Le Core ne prouve pas qu'elle est monotone, qu'elle est globale à l'organisation, propre à un agrégat, ni qu'elle peut servir de base au prochain envoi.

### Décisions de contrat à prendre avant l'implémentation serveur

1. **Sémantique de `expected_revision`** : révision d'un agrégat serveur, jeton opaque, ou champ inutilisé/absent pour les opérations sans contrôle optimiste.
2. **Identité de la ressource** : si une révision est attendue, définir comment l'opération identifie sans ambiguïté l'agrégat concerné (type + identifiant stable ou référence équivalente dans un payload versionné).
3. **Origine de la valeur** : définir le stockage du dernier état serveur connu et la manière dont le client l'associe à une ressource ; ne pas la déduire du compteur SQLite.
4. **Conflit** : définir le résultat quand la révision attendue ne correspond plus, sans transformer ce cas en succès idempotent.
5. **Portée de `server_revision`** : préciser si elle est propre à une ressource, à un flux, ou à une organisation, et les règles de monotonie et de replay.
6. **Opérations en attente** : définir si plusieurs opérations sur la même ressource sont strictement FIFO et si la suivante doit être reconstruite/rebasée après l'application de la précédente. L'ordre FIFO de l'outbox ne suffit pas à définir le rebasage métier.

### Tests de conformité requis

- Une révision locale élevée ne doit pas être envoyée comme révision serveur par simple égalité numérique.
- Une opération sans base serveur connue doit suivre une règle explicite (absence de précondition ou rejet avant dispatch), jamais une valeur inventée.
- Une réponse avec révision serveur non nulle mais incohérente avec la ressource/portée déclarée doit être rejetée lorsque cette portée sera formalisée.
- Un conflit de révision serveur ne doit ni acquitter l'opération ni supprimer son payload local ; sa résolution doit rester explicite.
- Deux opérations FIFO touchant la même ressource doivent respecter la politique de base serveur décidée, y compris après crash et reprise.

Aucun champ, endpoint, identifiant d'agrégat, format JSON ou comportement serveur supplémentaire n'est inventé dans cette qualification. Ces décisions restent ouvertes avant toute implémentation PostgreSQL.


## FIFO globale de l'outbox et causalité des opérations — comportement SQLite actuel

Inspection du schéma `sync_outbox`, des requêtes `pending` / `pending_entries`, de `claim_delivery` et de `resolve_conflict`, ainsi que des tests de résolution de conflit.

### Ordre effectivement garanti

- Chaque ligne d'outbox reçoit un `sequence INTEGER PRIMARY KEY AUTOINCREMENT`. Les lectures de la file ordonnent les opérations par `sequence ASC`, dans le scope `user_id + organization_id`.
- Le scheduler travaille sur la première opération en attente de ce scope. Le claim SQL refuse également une opération s'il existe une opération en attente plus ancienne dans le même scope (hors opérations rejetées).
- Le claim vérifie aussi le lease, le compteur de tentatives et la date du dernier essai. Une tête FIFO dont le retry n'est pas encore échu bloque donc les opérations plus récentes.
- La condition SQL ne porte aucun identifiant d'agrégat métier : elle impose une FIFO globale par scope, et non une FIFO indépendante par ressource.
- Les états `acknowledged` et `conflicted` ne bloquent plus les opérations suivantes. Une ligne rejetée est également exclue de la file active.
- Une résolution `retry_with_replacement` insère une nouvelle ligne `pending` avec un nouvel identifiant. L'insertion et l'enregistrement de résolution sont protégés par un savepoint dans la transaction locale.
- Cette nouvelle ligne reçoit une nouvelle valeur de séquence : elle se place après les opérations déjà présentes, même si elle remplace conceptuellement une opération antérieure. Le test de résolution vérifie la réapparition du remplacement dans la file après réouverture ; il ne prouve pas la préservation d'une dépendance causale avec les opérations intermédiaires.

### Conséquence concrète

Exemple abstrait dans un même scope :
1. A modifie une ressource.
2. B modifie ensuite cette même ressource et attend derrière A.
3. A devient conflictuelle ; son état terminal débloque B.
4. La résolution de A crée A' avec un nouvel identifiant et une nouvelle séquence.
5. B peut donc être envoyée avant A'.

La FIFO est respectée selon l'ordre réel d'insertion, mais l'intention métier « A' doit précéder B » ne l'est pas nécessairement. Le code actuel ne sait pas identifier cette dépendance : les opérations génériques d'outbox n'exposent pas de clé de ressource ni de lien causal entre opérations.

### Ce que cela ne permet pas d'affirmer

- Que toutes les opérations successives d'un même agrégat sont rebasées après conflit.
- Qu'une opération de remplacement reprend automatiquement la position logique de l'opération conflictuelle.
- Que le serveur peut déduire les dépendances à partir des seuls identifiants d'opération ou des séquences SQLite.
- Que la FIFO globale est optimale pour plusieurs agrégats indépendants ; elle sérialise aussi des opérations sans lien métier.

### Décisions nécessaires avant une évolution

1. **Portée de l'ordre** : conserver une FIFO globale par scope, ou introduire une file/partition par ressource métier.
2. **Dépendances** : déterminer si une opération doit pouvoir déclarer une dépendance envers une opération antérieure ou une version de ressource.
3. **Résolution de conflit** : décider si le remplacement doit attendre les opérations déjà en file, les précéder, ou entraîner le rebasage explicite de ces opérations.
4. **Atomicité locale** : si l'ordre logique change, rendre atomiques la résolution, la création du remplacement et toute modification de dépendances.
5. **Contrat serveur** : ne pas déduire la causalité depuis `sequence`, qui est un ordre local d'insertion et n'est ni transmis dans l'enveloppe ni partagé entre appareils.

### Tests de conformité à ajouter avant toute modification de comportement

- A, puis B sur la même ressource : après conflit de A et création de A', vérifier l'ordre exact voulu entre B et A'.
- A et B sur deux ressources indépendantes : vérifier si la politique retenue autorise ou non leur progression indépendante.
- Crash après création du remplacement : à la reprise, retrouver une file et des dépendances cohérentes.
- Replay de la résolution : ne créer ni second remplacement ni second lien causal.
- Deux appareils créant des opérations sur la même ressource : vérifier que l'ordre serveur retenu ne dépend pas de séquences locales non comparables.

Aucun changement de code, champ de dépendance, identifiant d'agrégat ou migration n'est introduit par cette analyse. La politique actuelle est décrite, et la politique de causalité reste une décision produit/architecture ouverte.

## Identité et idempotence d'un remplacement après conflit

Inspection croisée de `SyncConflictResolution::retry_with_replacement`, de `SyncOperation`, de `SyncTransportEnvelope`, de `SyncApplyReceipt`, de `SqliteLocalStore::resolve_conflict` et des contraintes de `sync_outbox`.

### Garanties locales effectivement établies

- Le constructeur Core `retry_with_replacement` refuse que l'opération de remplacement réutilise l'identifiant de l'opération conflictuelle. Il vérifie également que les deux opérations appartiennent au même scope local utilisateur/organisation.
- La table `sync_outbox` impose l'unicité de `(user_id, organization_id, operation_id)`. Un identifiant de remplacement déjà présent dans le scope ne peut donc pas être inséré une seconde fois ; l'insertion échoue au lieu d'écraser l'opération existante.
- La résolution est enregistrée avec une clé primaire `(user_id, organization_id, conflicted_operation_id)`. L'insertion du remplacement et celle de la décision de résolution sont regroupées sous le même savepoint.
- Lors d'un replay, SQLite ne retourne `AlreadyResolved` que si le type de résolution, l'identifiant du remplacement, l'horodatage de résolution, le payload stocké et les métadonnées de payload correspondent à la décision déjà enregistrée. Une décision différente pour le même conflit est refusée.
- Pour les opérations versionnées transportées, l'enveloppe reprend les métadonnées épinglées et les octets canoniques ; le runtime recalcule SHA-256 sur ces octets avant dispatch. Le reçu attendu est lié au scope, à l'identifiant d'opération et au digest.
- Les opérations legacy non versionnées restent explicitement distinctes : elles ne disposent pas de métadonnées canoniques épinglées et ne peuvent pas être considérées comme offrant les mêmes garanties d'intégrité du payload au transport.

### Ce que l'identifiant et le digest garantiraient côté serveur

Le contrat Core prévoit une clé d'idempotence durable composée de `user_id + organization_id + operation_id`. Pour une clé déjà enregistrée :
- même digest : retourner le reçu d'origine sans réappliquer la mutation ;
- digest différent : retourner un résultat de mismatch sans mutation ;
- clé nouvelle : appliquer la mutation et enregistrer le reçu dans la même transaction.

La garantie dépend de l'implémentation serveur : contrainte d'unicité durable, arbitrage sûr des livraisons concurrentes et atomicité entre autorisation, validation du scope, déduplication, écriture métier et reçu. Un simple « lire le reçu puis écrire » hors transaction ne suffit pas. Si une livraison concurrente perd la course, elle doit relire le reçu effectivement commité et comparer son digest ; elle ne doit jamais fabriquer un résultat `AlreadyApplied`.

Un remplacement correctement créé avec un nouvel identifiant et un digest immuable constitue donc une nouvelle opération idempotente candidate. Le couple identifiant/digest ne suffit toutefois pas, à lui seul, à empêcher une mutation répétée : il faut que le serveur applique et mémorise atomiquement la clé d'idempotence.

### Limites et distinction avec BAL-JSON

- Le port `IdempotentSyncApplyPort` décrit ce contrat et le runtime valide les reçus, mais aucun adaptateur serveur générique de synchronisation n'est établi par cette inspection.
- Le précédent BAL-JSON démontre une autre déduplication transactionnelle, fondée sur `(organization_id, record_id)` et son propre digest du JSON reçu. Il ne prouve ni l'implémentation du worker générique, ni l'équivalence entre `record_id` et `operation_id`, ni la compatibilité de leurs formats.
- L'idempotence n'établit aucune dépendance causale entre le remplacement et les opérations déjà en file. Elle ne corrige donc pas le cas A / B / A' décrit dans la section FIFO précédente.
- Le digest prouve l'identité des octets canoniques transportés, pas à lui seul que ces octets représentent fidèlement l'objet métier en mémoire. La responsabilité de produire les octets canoniques correspondant exactement au payload demeure celle de l'appelant du constructeur versionné.

### Tests de conformité à exiger pour le serveur générique

1. Deux livraisons concurrentes de la même clé et du même digest ne produisent qu'une mutation et retournent le même reçu durable.
2. La même clé avec un digest différent est rejetée sans mutation supplémentaire.
3. Une panne après l'écriture métier mais avant la réponse réseau permet un replay qui retourne le reçu commité sans rejouer la mutation.
4. Une panne avant commit ne laisse ni mutation métier ni reçu partiel ; le replay peut alors appliquer l'opération une seule fois.
5. Un remplacement avec un nouvel identifiant est traité comme une nouvelle clé ; un replay de ce remplacement conserve exactement son digest et son reçu.
6. Une collision d'identifiant avec une autre opération locale ne remplace jamais le payload déjà enregistré.
7. Les tests distinguent explicitement les opérations versionnées des opérations legacy non versionnées.

Aucun endpoint, format wire, schéma serveur, migration ou nouvel identifiant n'est ajouté dans cette tranche. La déduplication locale de résolution est établie par le code ; l'idempotence métier serveur reste un contrat à implémenter et à tester.

## Réponse perdue après commit serveur — état du runtime et preuve manquante

Inspection de `dispatch_claimed_delivery_with_clock`, `run_one_sync_worker_invocation`, `SyncTransportPort` et du contrat de cycle de vie.

### Chemin actuellement implémenté

- Le claim FIFO et l'incrément de tentative sont commités avant le transport. Le lease porte sur l'identifiant de l'opération existante.
- Si `SyncTransportPort::send` retourne une erreur (dont timeout, coupure ou réponse impossible à décoder), le runtime retourne une erreur de transport. Il n'acquitte pas l'opération, ne la transforme pas en conflit et ne crée pas de remplacement.
- Le claim reste durable jusqu'à expiration de son lease. Après expiration, le scheduler peut revendiquer la même tête FIFO ; l'opération rechargée conserve son identifiant et ses métadonnées/octets canoniques persistés.
- Si le serveur a commité la mutation avant la perte de réponse, le nouvel envoi doit présenter la même clé idempotente (scope + operation_id) et le même digest. Le serveur générique doit alors retourner le reçu durable d'origine comme `AlreadyApplied`, sans réexécuter la mutation.
- Si le serveur n'avait pas commité la première tentative, le replay avec la même clé peut effectuer la mutation une seule fois et créer son reçu.
- Si une réponse valide arrive mais que le commit local d'acquittement est ambigu, le worker one-shot relit la phase SQLite dans une transaction fraîche. Une phase durable `Acknowledged` termine localement sans nouvel envoi ; une phase `Pending` repasse par l'ordonnanceur normal. Ce dernier cas dépend toujours de l'idempotence transactionnelle du serveur.

### Distinction des trois situations

| Situation | Connaissance du client | Traitement sûr |
|---|---|---|
| Erreur réseau / timeout / réponse perdue | Résultat serveur inconnu | Ne pas acquitter ; laisser expirer le lease ; rejouer la même opération et le même digest |
| Réponse `Applied` reçue, commit SQLite ambigu | Réponse serveur positive, commit local inconnu | Relire la phase durable ; ne conclure que si `Acknowledged` est effectivement présent |
| Réponse explicite `Conflict` valide | Conflit métier identifié | Persister le conflit sous le lease exact ; toute résolution ultérieure est une décision distincte |

Une réponse HTTP favorable ou une erreur de transport ne peut donc pas être convertie en succès implicite. Une réponse inconnue n'est pas un conflit métier et ne justifie pas un nouvel identifiant.

### Limites découvertes

- Aucun test de runtime repéré ne simule actuellement le scénario complet « le faux serveur commite une mutation, perd la réponse, puis retourne le reçu initial sur le replay ». Les tests présents couvrent la récupération du commit d'acquittement SQLite ambigu, mais pas cette frontière réseau + idempotence serveur.
- Aucun adaptateur serveur générique idempotent n'est implémenté. Le scénario dépend du futur contrat atomique PostgreSQL (clé unique scope/opération, digest comparé, mutation et reçu dans la même transaction).
- Le runtime retourne une erreur de transport au caller ; le caller/ordonnanceur de plateforme doit attendre l'expiration du lease et relancer la file. Il n'existe pas encore de boucle de worker de plateforme intégrée.
- Un `RetryableFailure` explicite est distinct d'une erreur de transport : le runtime retourne son code et son `retry_after_seconds` sans acquitter. L'appelant doit transmettre le délai serveur à la prochaine inspection/sélection du scheduler. Il ne faut pas confondre ce hint explicite avec une réponse perdue.
- Le contrat de rétention des reçus serveur reste ouvert. Le reçu doit être conservé au moins aussi longtemps qu'une opération cliente peut légitimement être rejouée ; sinon une ancienne clé pourrait être appliquée une seconde fois après purge.

### Tests manquants avant activation du chemin réseau

1. Faux serveur : commiter la mutation et le reçu, puis simuler une perte de réponse ; vérifier que le client n'acquitte pas et conserve la même identité.
2. Après expiration du lease, rejouer l'opération ; le serveur retourne le reçu initial `AlreadyApplied`, et le compteur de mutations métier reste à un.
3. Variante où le serveur n'a pas commité la première tentative : le replay applique une seule mutation et produit un reçu durable.
4. Reçu `AlreadyApplied` avec scope, operation_id ou digest différent : aucun acquittement local.
5. Réponse tardive après expiration/remplacement du lease : aucun outcome local ne peut être écrit par l'ancien owner.
6. Timeout ou erreur de décodage : aucun conflit, rejet permanent ou acquittement ne doit être inventé.
7. Réponse `RetryableFailure` avec hint inférieur/supérieur au backoff local : le scheduler conserve le maximum des deux délais sans raccourcir le backoff.
8. Rejeu après la frontière de rétention du reçu : définir et tester une politique qui interdit une seconde mutation pour toute durée de rejeu garantie.

Aucun code, test, endpoint, format wire ou schéma n'est modifié par cette tranche documentaire. Le chemin client de récupération du commit d'acquittement est déjà intégré et validé ; le replay après réponse réseau perdue reste un critère d'intégration serveur/client non démontré.

## Persistance du délai serveur après une réponse réessayable

Inspection du flux `RetryableFailure`, de `SyncQueueEntry::next_retry_at_with_minimum_delay`, de `decide_next_sync_delivery` et du schéma SQLite v9.

### Ce qui existe

- La réponse serveur expose `retry_after_seconds`; le runtime le retourne dans `SyncRuntimeApplyResult::RetryableFailure` sans acquitter ni terminer l'opération.
- Le scheduler accepte `server_minimum_delay_seconds` à chaque inspection et calcule le prochain instant éligible en prenant le maximum entre le backoff local et le délai serveur.
- Cette règle empêche un hint reçu et transmis au scheduler de raccourcir le backoff exponentiel local.
- Le schéma SQLite v9 conserve le compteur de tentatives, le dernier essai, le payload canonique et le lease. Il ne contient pas de champ de délai serveur ou de date `not_before` propre à l'opération.
- Le hint est donc une donnée de résultat/runtime, pas un état durable de l'outbox. Le contrat des ports ne montre pas de méthode qui l'enregistre dans SQLite.

### Risque de reprise

Si la plateforme conserve le hint uniquement en mémoire et que le processus s'arrête après la réponse `RetryableFailure`, le redémarrage recharge le backoff local et le lease, mais pas nécessairement le délai serveur. Une nouvelle inspection sans hint peut rendre la tête éligible avant l'échéance demandée par le serveur.

Ce risque ne signifie pas que le scheduler calcule mal le maximum : il signifie que son paramètre serveur est fourni de l'extérieur à chaque invocation et que sa persistance après crash n'est pas démontrée.

### Décision avant activation en production

Il faut choisir et documenter une source durable unique :

1. **État durable dans l'outbox** : enregistrer, sous le scope et l'identité de l'opération revendiquée, une échéance absolue serveur `retry_not_before` après validation du résultat réessayable. Le calcul depuis l'heure de réception doit être vérifié contre les timestamps négatifs et les dépassements ; la mise à jour doit être owner/lease-checked et atomique.
2. **Scheduler de plateforme durable** : démontrer qu'il persiste le hint associé à l'opération, le restaure après redémarrage et ne le mélange pas avec un autre scope ou une autre opération.

Ne pas choisir implicitement la seconde option : aucun adaptateur Android/Web durable n'est établi dans cette tranche. Si l'échéance est stockée, le scheduler doit continuer à prendre le maximum entre le backoff local, l'échéance serveur persistée et l'expiration du lease.

### Tests requis

- Réponse réessayable avec hint supérieur au backoff : aucune nouvelle livraison avant l'échéance serveur.
- Hint inférieur au backoff : le backoff local reste prioritaire.
- Fermeture/réouverture SQLite après persistance du hint : l'échéance serveur est restaurée sans perte.
- Crash après réception mais avant persistance du hint : définir une issue conservatrice ; ne pas prétendre que le délai est durable si le commit n'a pas été confirmé.
- Deux opérations ou scopes différents : un hint ne doit jamais retarder ou libérer la mauvaise opération.
- Overflow lors de la conversion durée → échéance : erreur explicite, sans wrap ni échéance raccourcie.
- Lease expiré et hint serveur encore actif : le scheduler attend le maximum des deux échéances.

Aucun champ, migration, méthode de port ou comportement de retry n'est ajouté ici. La tranche identifie une lacune de durabilité et fixe les preuves nécessaires avant toute évolution du schéma ou des workers de plateforme.

## Ancrage temporel du délai serveur et identité du lease

Une seconde limite apparaît à la lecture conjointe du Core et du runtime :

- `SyncServerRetryableFailure` expose un délai relatif `retry_after_seconds`.
- Le runtime le retourne dans `SyncRuntimeApplyResult::RetryableFailure`, sans le convertir en échéance absolue ni le persister.
- `SyncRuntimeTokenClaimRequest` accepte un `server_minimum_delay_seconds` fourni par l'appelant à chaque invocation. Ce paramètre est utilisé pour décider si la tête FIFO est éligible, mais n'est pas restauré depuis SQLite.
- `SyncQueueEntry::next_retry_at_with_minimum_delay` ajoute ce délai à `last_attempt_at`. Or `last_attempt_at` est écrit lors du claim, avant le transport réseau, et non au moment où la réponse réessayable est reçue.
- Le lease protège les mutations terminales et le claim exact ; aucun port n'enregistre aujourd'hui un résultat réessayable sous le token/lease courant.

### Conséquence temporelle

Si le serveur répond avec un délai de 60 secondes mais que la requête a déjà duré 20 secondes depuis le claim, le calcul actuel produit une échéance au plus tôt 40 secondes après la réponse (sous réserve du backoff local). Il ne garantit donc pas un délai complet de 60 secondes à partir de la réception du hint.

Le maximum avec le backoff local ne corrige pas ce décalage lorsque le hint serveur est supérieur au backoff mais que la durée de la requête a consommé une partie du délai.

### Contrat à décider avant implémentation

Le hint doit être converti en échéance absolue depuis l'heure de réception validée du résultat réessayable, par exemple `retry_not_before = response_received_at + retry_after_seconds`, avec addition contrôlée et horloge non négative. Cette échéance doit être liée au scope, à l'identifiant d'opération et au lease exact qui a produit la réponse.

La persistance doit vérifier que le lease est encore détenu par le même propriétaire et encore valide ; un worker ancien dont le lease a expiré ne doit pas pouvoir retarder une opération reprise par un autre worker. L'écriture de l'échéance et la libération/transition du lease doivent avoir une sémantique transactionnelle définie, sans effacer le délai en cas d'arrêt entre réception et commit.

La politique de scheduling devra prendre le maximum entre :
- le backoff local basé sur le compteur et l'heure du dernier essai ;
- l'échéance absolue serveur persistée ;
- l'expiration du lease encore actif.

### Tests d'acceptation supplémentaires

1. Réponse serveur reçue après une requête longue : le délai complet commence à l'heure de réception, pas au claim.
2. Réponse réessayable d'un lease expiré : le worker périmé ne peut ni écrire le délai ni modifier le lease du nouveau propriétaire.
3. Commit ambigu de la persistance du hint : relecture durable obligatoire ; aucun retry anticipé sur simple erreur de commit.
4. Redémarrage après commit : l'échéance absolue est restaurée pour la bonne opération et le bon scope.
5. Deux workers concurrents : seul le propriétaire du lease courant peut enregistrer le hint.
6. Addition heure + délai en dépassement : erreur explicite, aucune échéance raccourcie.
7. Hint serveur plus court que le backoff local : le backoff local reste prioritaire.

Cette tranche est une qualification documentaire. Elle ne change ni le calcul existant, ni le schéma SQLite, ni les signatures de ports.


## Réponse réessayable : conservation du lease et blocage FIFO

Inspection de `dispatch_claimed_delivery_with_clock`, `run_one_sync_worker_invocation`, du port `OfflineSyncQueuePort`, de `pending_entries` et de la requête SQLite `claim_delivery`.

### Comportement effectivement implémenté

- Sur `SyncServerResponse::RetryableFailure`, le runtime retourne `SyncRuntimeApplyResult::RetryableFailure` avec le code et le hint `retry_after_seconds`. Cette branche ne lance aucune transaction de persistance.
- Le résultat est ensuite enveloppé dans `SyncRuntimeWorkerOutcome::Delivered(result)`. Le worker one-shot termine donc son invocation avec le résultat, sans boucle de retry intégrée.
- Le lease a été commité avant le transport. Dans le chemin réessayable, aucune méthode du port n'est appelée pour l'effacer ou le remplacer.
- Le port expose des transitions lease-aware pour acquittement, conflit et rejet, mais aucune opération de libération du lease ni de programmation durable d'une échéance réessayable.
- SQLite conserve `claim_token` et `claim_expires_at`. La lecture FIFO restitue l'expiration du lease dans chaque entrée pending.
- Le scheduler examine uniquement la tête FIFO. Il calcule l'éligibilité à partir du maximum entre l'échéance de retry calculée et l'expiration du lease. Tant que l'une des deux est future, il retourne `WaitUntil`.
- La requête SQL de claim refuse une opération si un enregistrement pending antérieur existe dans le même scope utilisateur/organisation. Le lease n'est donc pas seulement une réservation de ligne : combiné à la FIFO globale, il peut retarder toutes les opérations suivantes de ce scope.

### Conséquence opérationnelle

Une réponse réessayable ne remet pas immédiatement la tête en circulation. Elle laisse le lease actif jusqu'à son expiration ; les autres workers ne peuvent pas réclamer cette même tête pendant cette période et les opérations plus récentes restent derrière elle.

Ce comportement est conservateur contre la double livraison concurrente, mais peut immobiliser inutilement la FIFO lorsque le délai serveur demandé est bien plus court que la durée restante du lease. À l'inverse, libérer le lease sans persister d'abord l'échéance serveur ouvrirait une fenêtre : un autre worker pourrait réclamer la tête et la renvoyer avant le délai minimal. Le backoff local ne constitue pas une preuve suffisante, puisque le hint serveur n'est pas durable et que son ancrage temporel actuel est déjà identifié comme incorrect.

### Contrat à retenir avant toute évolution

La transition souhaitable est une seule transaction atomique, sous le scope, l'opération et le lease exacts :

1. Vérifier que le lease est toujours détenu par le propriétaire présenté et n'a pas expiré au moment de la transition.
2. Calculer/valider l'échéance absolue serveur depuis l'heure de réception de la réponse, avec contrôle des timestamps négatifs et des dépassements.
3. Persister cette échéance sur l'opération exacte.
4. Effacer le token et l'expiration du lease, ou effectuer une transition équivalente vers un état pending différé, dans la même transaction.
5. Ne rendre l'opération réclamable qu'après cette échéance ; la requête FIFO de claim doit continuer à sélectionner la plus ancienne opération éligible et ne pas contourner la tête différée.
6. Si le commit est ambigu, relire l'état durable avant toute nouvelle livraison. Un worker dont le lease a expiré ne doit jamais écrire l'échéance ni effacer le lease d'un propriétaire plus récent.

Il faut également décider explicitement si une tête différée bloque toutes les opérations suivantes, comme aujourd'hui, ou si l'ordre FIFO doit être partitionné par ressource. La politique actuelle est une FIFO globale par scope ; libérer le lease ne change pas cette règle d'ordre.

### Qualification et tests requis

Il s'agit d'une lacune fonctionnelle du cycle de vie réessayable, pas d'une preuve de double livraison actuellement causée par le chemin observé : le lease actif empêche précisément la reprise immédiate. La contrepartie mesurable est le blocage de la FIFO jusqu'à expiration du lease. Aucune méthode de release ou transition atomique retry n'est implémentée dans le port inspecté.

Tests requis avant modification :
- réponse réessayable avec lease encore long : persistance de l'échéance puis libération atomique, sans nouvelle livraison avant l'échéance ;
- panne/rollback avant commit : le lease initial reste détenu et aucune échéance partielle n'est visible ;
- commit ambigu : relecture distinguant transition commitée et non commitée ;
- ancien propriétaire après expiration : impossible d'écrire l'échéance ou d'effacer le lease du nouveau propriétaire ;
- deux workers concurrents : un seul peut effectuer la transition de retry ;
- tête FIFO différée : vérifier explicitement si les opérations suivantes doivent rester bloquées ;
- hint plus court que le backoff local : le scheduler respecte le maximum des deux échéances ;
- redémarrage SQLite : restauration de l'échéance et du nouvel état sans hint en mémoire.

Aucun code, port, champ, migration ou comportement n'est modifié par cette tranche documentaire.


## Réponse Unauthorized : frontière session, autorisation et lease

Inspection de `SyncServerAuthorizationCode`, `SyncServerUnauthorized`, de `dispatch_claimed_delivery_with_clock`, de `run_one_sync_worker_invocation` et du fournisseur de token utilisé par le claim.

### Ce que le modèle distingue

Le Core expose trois codes d'autorisation :
- `SessionExpired` ;
- `ScopeForbidden` ;
- `ActionForbidden`.

La réponse transporte également `reauthentication_required`. Le constructeur accepte le code et ce booléen indépendamment ; aucune règle de cohérence entre eux n'est imposée par le type. Il ne faut donc pas déduire automatiquement qu'un code donné exige toujours une réauthentification, ni interpréter ce booléen comme preuve que le renouvellement a réussi.

### Comportement du runtime actuel

- La branche `Unauthorized` retourne `SyncRuntimeApplyResult::Unauthorized { code, reauthentication_required }`.
- Elle ne modifie pas la phase durable de l'opération, ne persiste pas de reçu et n'appelle aucune transition du port de queue.
- Le résultat remonte comme `SyncRuntimeWorkerOutcome::Delivered(result)`. Le worker one-shot ne rafraîchit pas de session et ne relance pas automatiquement le transport.
- Le lease durable posé avant le réseau reste en place jusqu'à son expiration. La tête pending demeure la tête FIFO ; les opérations plus récentes du même scope restent bloquées par la règle de claim FIFO.
- Le fournisseur passé à `claim_next_delivery_with_provider` génère un `SyncDeliveryOwnerToken`, c'est-à-dire l'identité du propriétaire du lease. Ce n'est pas le jeton Bearer de session.
- Le port de transport reçoit l'enveloppe de synchronisation ; aucun paramètre de session/authentification n'est passé explicitement à `run_one_sync_worker_invocation`. Le chargement et l'injection du jeton de session appartiennent donc à l'adaptateur de transport/plateforme, et ne sont pas démontrés par le runtime actuel.

### Reprise après renouvellement

Le contrat de plateforme à construire doit séparer deux identités et deux cycles de vie :

1. **Session d'authentification** : la plateforme interprète `reauthentication_required`, présente si nécessaire le parcours de connexion/renouvellement, puis vérifie qu'une session utilisable est effectivement disponible. Le booléen est un signal de décision, pas une confirmation de session.
2. **Lease de livraison** : il identifie une tentative de worker et ne doit pas être réutilisé comme jeton d'authentification. Le renouvellement de session ne prolonge pas implicitement le lease et ne réactive pas un ancien propriétaire.
3. **Nouvelle tentative** : après réauthentification réussie, la plateforme relance une invocation normale. La sélection FIFO et le claim durable doivent décider si la tête est réclamable. Si l'ancien lease est encore actif, le scheduler attend son expiration selon le comportement actuel ; si le lease a expiré, un nouveau worker obtient un nouveau propriétaire et un nouveau lease.
4. **Autorisations refusées** : `ScopeForbidden` et `ActionForbidden` ne doivent pas être traités comme une session expirée par défaut. Le runtime ne les classe toutefois pas en phase terminale et ne les retire pas de la file ; l'opération reste pending sous lease jusqu'à expiration. Une politique de pause/blocage explicite, avec action utilisateur ou administrative, reste à définir pour éviter des tentatives inutiles.

### Risques et décisions ouvertes

- Le runtime ne distingue pas encore une pause de file due à une session à renouveler d'une opération simplement en attente de la fin de son lease.
- Le booléen `reauthentication_required` peut être incohérent avec le code puisque le constructeur n'impose aucune relation ; le contrat de décodage/adaptateur doit décider s'il rejette, normalise ou transmet cette combinaison.
- Aucun mécanisme ne prouve qu'un nouveau jeton a été obtenu avant la prochaine invocation ; c'est une responsabilité de l'adaptateur.
- Il faut décider si `ScopeForbidden` / `ActionForbidden` provoquent une pause durable du scope, une notification sans retry, ou une autre transition. Ne pas les transformer en rejet permanent sans décision métier.
- Un renouvellement réussi ne doit jamais permettre à un worker dont le lease a expiré d'acquitter, de libérer ou de modifier l'opération revendiquée par un propriétaire plus récent.
- Une réponse `Unauthorized` n'est pas un reçu d'application et ne doit jamais être assimilée à un acquittement ; le test Core existant confirme qu'elle ne fournit aucun reçu.

### Tests d'acceptation requis pour l'adaptateur futur

- `SessionExpired` avec `reauthentication_required=true` : le worker retourne le signal, n'acquitte pas et ne renouvelle pas lui-même la session.
- Réauthentification annulée/échouée : aucune nouvelle requête réseau n'est envoyée ; l'opération reste pending et le lease suit son expiration normale.
- Réauthentification réussie avant expiration du lease : la nouvelle invocation ne peut pas reprendre le même claim vivant ; elle attend ou laisse le worker propriétaire poursuivre selon l'orchestration retenue.
- Réauthentification réussie après expiration : nouvelle invocation, nouveau propriétaire de lease, même opération FIFO et même identité d'opération/idempotence.
- Ancien worker répondant après expiration : ses mutations sous ancien lease échouent, même si la session de l'utilisateur a été renouvelée.
- `ScopeForbidden` et `ActionForbidden` : aucun rafraîchissement automatique de session n'est déclenché uniquement sur la base de ces codes ; la politique de pause est testée explicitement.
- Combinaisons code / `reauthentication_required` contradictoires : comportement du décodeur et de la plateforme déterministe et documenté.
- Aucun Bearer token ni secret de session n'est stocké dans l'outbox, le payload, le reçu ou le token propriétaire du lease.

Cette tranche qualifie la frontière d'architecture et ne modifie ni le runtime, ni les ports, ni SQLite, ni le protocole réseau. Elle ne démontre pas encore l'existence d'un adaptateur HTTP authentifié ni d'un flux de réauthentification Android/Web.

## Erreurs entre le claim durable et le transport

Inspection de `claim_next_delivery_with_provider`, `claim_selected_delivery`, `run_one_sync_worker_invocation`, `send_validated_envelope_with_clock`, du port `SyncTransportPort`, et de `SqliteLocalStore::claim_delivery`.

### Ordre réellement exécuté

1. Le worker lit les entrées pending dans une transaction de lecture et la commit.
2. Le scheduler sélectionne la tête FIFO éligible.
3. Le fournisseur génère le `SyncDeliveryOwnerToken`. Cet appel a lieu **avant** la transaction de claim ; il ne fournit pas un Bearer de session.
4. Le runtime construit le lease en mémoire, ouvre une transaction locale, appelle `claim_delivery`, puis commit cette transaction.
5. Seulement après le retour `Claimed`, le worker appelle `EnvelopeFactory`.
6. Le runtime vérifie ensuite scope, correspondance opération/lease, opération de l'enveloppe, digest, capacités et intégrité canonique. Il vérifie que le lease est vivant juste avant d'appeler `SyncTransportPort::send`.
7. Après un retour réseau normal, le runtime prend l'heure de persistance et traite le résultat. Si `send` retourne une erreur, le chemin sort immédiatement : aucune persistance de résultat ni libération de lease n'est exécutée.

SQLite conserve `claim_token` et `claim_expires_at` ensemble. Le claim met aussi à jour `attempt_count` et `last_attempt_at`. Le claim SQL n'est commité que par la transaction appelante ; le runtime ne commence jamais le transport avant ce commit.

### Classification des erreurs et état du lease

| Frontière | Transport appelé ? | Claim durable possible ? | État après l'erreur |
|---|---:|---:|---|
| Lecture / scheduling | Non | Non | Aucun nouveau lease |
| Fournisseur de token propriétaire | Non | Non | Le fournisseur échoue avant la transaction de claim |
| Construction du lease ou ouverture/exécution du claim | Non | Selon le stade | Pas d'envoi ; un échec de commit peut être ambigu |
| Préparation par `EnvelopeFactory` | Non | Oui, déjà commité | Lease actif jusqu'à expiration |
| Validation de l'enveloppe ou lease expiré avant envoi | Non | Oui, déjà commité | Lease conservé ; aucune requête envoyée |
| Erreur de `SyncTransportPort::send` | Appel commencé | Oui, déjà commité | Résultat réseau incertain ; lease conservé |
| Réponse serveur décodée | Oui | Oui, déjà commité | Le traitement dépend du type de réponse ; certaines réponses ne mutent pas la queue |

Le test `one_shot_worker_prepares_only_the_exact_fifo_operation_that_was_claimed` confirme déjà que l'échec de l'usine d'enveloppe intervient après les deux commits attendus (snapshot et claim), que seule la tête FIFO est préparée et que le transport n'est pas appelé. Il ne vérifie toutefois pas la récupération durable du lease après cet échec.

### Conséquences et limites

- **Échec du token provider** : il n'y a pas de claim créé par cette invocation, puisque l'appel du fournisseur précède `claim_selected_delivery`. Une erreur de token ne doit donc pas être traitée comme un échec d'envoi.
- **Échec de préparation ou de validation locale** : le lease a déjà été commité, mais aucun appel transport n'a commencé. Cela peut immobiliser la tête FIFO jusqu'à l'expiration du lease. La cause n'est pas nécessairement un payload invalide : l'usine peut échouer pour une configuration, une capacité ou une dépendance de plateforme. Il ne faut donc pas convertir toute erreur d'enveloppe en rejet métier permanent.
- **Erreur du transport** : le trait expose un type d'erreur générique sans indiquer si l'échec s'est produit avant l'émission, après émission, pendant le timeout ou pendant la lecture de réponse. Le runtime ne peut pas prouver que le serveur n'a rien reçu. Une libération immédiate pourrait permettre une redélivrance concurrente alors que la première requête a été appliquée côté serveur.
- **Échec de commit du claim** : le worker n'appelle pas le transport après l'erreur. Le résultat du commit peut néanmoins être ambigu ; le helper de récupération de claim existe séparément, mais `run_one_sync_worker_invocation` remonte actuellement l'erreur de claim sans effectuer lui-même cette récupération.
- **FIFO** : tant que la ligne pending conserve un lease vivant, elle reste la tête et les opérations suivantes du même scope restent bloquées par la règle SQL de claim.

### Contrat de récupération à définir avant modification

1. Ne jamais libérer un lease sur une erreur de transport générique : l'état de réception côté serveur est inconnu.
2. Conserver la même identité d'opération, le même payload/digest et la même clé d'idempotence lors d'un replay. La garantie effective exige toutefois une déduplication serveur durable ; elle n'est pas prouvée par le seul lease local.
3. Pour les erreurs démontrées comme pré-transport (échec d'usine ou validation locale), étudier une transition de libération explicite, conditionnée par le scope, l'opération, le propriétaire exact et la validité du lease, dans une transaction atomique. Cette possibilité n'existe pas dans le port actuel. Ne pas ajouter de release tant que la frontière « aucun envoi commencé » et les cas de commit ambigu ne sont pas couverts.
4. Pour un commit de claim ambigu, relire l'état durable dans une transaction fraîche avant de décider si le worker peut poursuivre ou si le scheduler doit attendre. Ne jamais envoyer sur la seule base d'un retour de commit incertain.
5. Préserver la FIFO globale actuelle : une récupération de lease ne doit ni contourner la tête ni permettre à un ancien propriétaire de modifier le lease d'un worker plus récent.

### Tests d'acceptation requis

- Échec du token provider : aucun claim commité, aucune préparation d'enveloppe, aucun appel transport.
- Échec de début/exécution de la transaction de claim : aucun appel transport ; état durable relu et qualifié.
- Commit de claim ambigu : récupération fraîche distinguant claim commité et non commité, sans envoi prématuré.
- Échec de `EnvelopeFactory` : aucun appel transport ; lease durable observé, expiration et blocage FIFO vérifiés.
- Erreur de validation (scope, opération, digest, capacité, intégrité ou lease expiré) : aucun appel transport ; aucune mutation terminale inventée.
- Erreur transport avant émission et erreur après émission/timeout : tant que le port ne distingue pas ces cas, les deux suivent la politique conservatrice de résultat inconnu.
- Réponse perdue après application serveur : replay avec même operation_id et digest ; le serveur retourne le reçu initial sans seconde mutation.
- Ancien worker après expiration : aucune libération ni mutation du lease du nouveau propriétaire.
- Redémarrage après erreur pré-transport : l'outbox restaure l'opération et l'expiration du lease ; la reprise attend l'échéance puis reprend la même tête FIFO.

Cette tranche est documentaire. Aucun code, test, port, champ SQLite, migration, endpoint ou format wire n'est modifié. Le comportement du chemin pré-transport et le caractère indéterminé de l'erreur transport sont identifiés ; aucune récupération anticipée du lease n'est implémentée.

## Récupération après commit ambigu du claim : mécanisme existant et branchement manquant

Inspection complémentaire de `recover_ambiguous_claim` et `decide_ambiguous_sync_claim_recovery` dans le runtime/Core, ainsi que des tests Core associés.

### Mécanisme déjà présent

Le dépôt contient déjà une récupération explicite en deux couches :

- `recover_ambiguous_claim` ouvre une transaction locale fraîche, relit les entrées pending du scope, commit cette lecture, puis retrouve l'opération exacte par son identifiant.
- `decide_ambiguous_sync_claim_recovery` interprète cette photographie durable en comparant le scope, l'identifiant, le compteur de tentatives observé avant le claim, le lease éventuellement persisté et l'heure de récupération.
- Le token propriétaire n'est pas exposé dans les snapshots. La récupération n'essaie donc pas de prouver que le lease visible appartient au worker courant : tout lease encore vivant bloque prudemment le dispatch.
- La fonction de récupération ne prend aucun transport et ne retourne jamais une permission d'envoi. Une décision de reprise impose de repasser par l'inspection FIFO et une nouvelle transaction de claim.

### Matrice exacte de décision

| État relu dans la transaction fraîche | Décision Core | Conséquence |
|---|---|---|
| Opération absente | `Pause` | Ne pas envoyer ; réconciliation nécessaire |
| Identifiant remplacé ou scope incohérent | `Pause` ou erreur de scope | Ne pas envoyer |
| Lease présent avec expiration strictement supérieure à `now` | `WaitUntil(expires_at)` | Attendre ; aucun envoi par le chemin de récupération |
| Lease présent mais expiré | `ReevaluateQueue` | Repasser par le scheduler FIFO normal |
| Aucun lease et compteur identique à celui du snapshot initial | `ReevaluateQueue` | Le claim n'est pas visible dans l'état relu ; réévaluer la file avant toute nouvelle tentative |
| Aucun lease et compteur différent du compteur initial | `Pause` | Métadonnées modifiées sans lease explicatif : ne pas deviner |

Le compteur initial doit être celui de l'entrée FIFO lue et commitée **avant** la tentative de claim. Le comparer à une valeur prise après l'erreur ferait perdre le signal permettant de distinguer une opération inchangée d'une tentative dont les métadonnées ont avancé.

### Ce que cela garantit — et ce que cela ne garantit pas

- Un lease durable vivant bloque même si le runtime ne connaît pas son propriétaire. C'est volontaire : la photographie ne révèle pas le token et ne permet pas de conclure que le claim est à soi.
- Un lease expiré ne déclenche pas un envoi immédiat. La décision est seulement `ReevaluateQueue` ; le scheduler normal vérifie encore la tête FIFO, le délai de retry calculé depuis `last_attempt_at` et les autres conditions de claim.
- L'absence de lease avec compteur inchangé ne donne pas davantage un droit d'envoi. Elle autorise seulement une nouvelle évaluation puis, si le scheduler le décide, une nouvelle tentative de claim atomique.
- Un état manquant, remplacé ou incohérent reste fermé par défaut. La récupération ne transforme pas un doute de persistance en succès.
- Si la transaction fraîche de récupération échoue elle-même (début, lecture ou commit), aucune décision n'est obtenue ; le worker doit s'arrêter et laisser une invocation ultérieure refaire une lecture fraîche.

### Intégration actuellement absente

Le helper est public et testé au niveau runtime/Core, mais `run_one_sync_worker_invocation` mappe actuellement toute erreur de `claim_next_delivery_with_provider` vers `SyncRuntimeWorkerError::Claim`. Il ne détecte pas spécifiquement `SyncRuntimeStorageStage::CommitClaim` pour déclencher `recover_ambiguous_claim`.

La récupération nécessite en outre des données que le chemin courant ne transporte pas jusqu'au gestionnaire d'erreur : l'identifiant de l'opération sélectionnée, le compteur de tentatives de la photographie initiale, ainsi que l'heure et la limite de lecture utilisées pour relire la file. Il faudra préserver ces valeurs avant la tentative de claim, sans les reconstruire depuis un état potentiellement déjà modifié.

Le branchement ne doit pas traiter de la même manière toutes les erreurs de claim : `BeginClaim` et `ClaimDelivery` ne sont pas une erreur de commit ambigu ; la récupération ciblée est justifiée par `CommitClaim`. Les erreurs de lecture initiale, de token provider, de construction du lease et les échecs de récupération doivent conserver leurs catégories et ne jamais déclencher le transport.

### Tests déjà présents et tests d'intégration encore nécessaires

Les tests Core existants couvrent déjà :
- lease vivant : `WaitUntil` ;
- opération inchangée sans lease : `ReevaluateQueue` ;
- lease expiré : `ReevaluateQueue` ;
- compteur avancé sans lease : `Pause` ;
- opération absente ou remplacée : `Pause` ;
- scope étranger et temps négatif : erreur.

À ajouter au niveau du worker/runtime avant tout branchement :
- erreur au commit du claim avec lease visible dans la lecture fraîche : retour d'attente, aucun appel transport ;
- erreur au commit avec état inchangé et sans lease : nouvelle évaluation FIFO, puis claim normal seulement ;
- erreur au commit avec compteur avancé sans lease : pause, aucun appel transport ;
- échec de la lecture de récupération : erreur de récupération, aucun appel transport ;
- expiration du lease pendant l'attente : nouvelle invocation, scheduler normal et nouveau claim propriétaire ;
- vérification que les opérations suivantes du scope restent bloquées jusqu'à résolution de la tête FIFO ;
- vérification que les erreurs avant `CommitClaim` ne sont pas requalifiées en commit ambigu.

Cette tranche est documentaire. Le helper existant n'est pas modifié ni intégré au worker dans ce commit ; aucun test n'est exécuté ici. La prochaine modification de comportement devra suivre TDD et vérifier le chemin complet avant d'être considérée comme un jalon.

