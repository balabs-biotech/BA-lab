# Contrat BALM v2 — payload de mesure versionné

**Statut au 14 décembre 2026 :** BALM v2 est le seul modèle cible. Le codec, l'adaptateur SQLite et les scénarios de mesure du runtime sont désormais migrés vers `cultureops_laboratory::MeasurementRecord` / BALM v2. Le workflow Rust dédié du commit `f083e86ae72abfaa66e5ceed5e684da5d6ebfebe` a réussi ; la CI générale associée reste en cours sur un test navigateur de l'explorateur public. Des façades et adaptateurs v1 subsistent encore dans Core et SQLite ; ils ne doivent plus être utilisés pour de nouvelles opérations. Leur suppression nécessite l'inventaire des consommateurs et une décision explicite concernant les éventuelles outboxes v1 déjà déployées.

## 1. Décision de compatibilité

- Le type de payload reste `measurement`.
- La version de schéma v2 est `2`.
- L'identifiant de canonicalisation v2 est `bal-measurement-bin-v2`.
- Le marqueur binaire est `BALM 00 02` (octets `42 41 4c 4d 00 02`).
- Le codec `BALM 00 01`, son décodeur, ses vecteurs binaires et les opérations déjà persistées restent immuables.
- Un lecteur v2 ne doit pas interpréter un payload v1 comme v2, ni l'inverse. Le dispatch se fait par la version de schéma et l'identifiant de canonicalisation déclarés dans les métadonnées de l'opération.

Aucun mécanisme de conversion automatique v1 → v2 n'est défini. Le payload v1 ne contient pas de version de contrat du sujet ; une conversion ne peut donc pas inventer cette information. Toute conversion historique devra recevoir une version explicitement établie par une source autoritative, produire une nouvelle opération avec un nouvel identifiant et conserver l'opération source pour audit.

## 2. Modèle source

Le payload v2 encode le modèle canonique `cultureops_laboratory::MeasurementRecord` et son `MeasurementSubject` :

- identifiant de mesure ;
- type de sujet : Culture ou Sample ;
- référence opaque du sujet ;
- version de contrat de cette référence ;
- code de variable ;
- valeur numérique ;
- code d'unité ;
- horodatage de mesure ;
- code de méthode facultatif ;
- identifiant d'instrument facultatif.

La version du sujet provient de `MeasurementSubject::reference().contract_version()`. Elle ne doit pas être remplacée par la version du payload ni par une constante implicite.

## 3. Encodage binaire normatif

Tous les entiers sont big-endian. Les chaînes sont les octets UTF-8 exacts, sans normalisation Unicode, trimming, changement de casse ou conversion des fins de ligne.

Ordre exact des champs :

1. **Marqueur** : 6 octets `BALM 00 02`.
2. **Identifiant de mesure** : longueur u32 en octets, puis octets UTF-8.
3. **Type de sujet** : un octet ; `00` = Culture, `01` = Sample. Toute autre valeur est invalide.
4. **Référence du sujet** : longueur u32 en octets, puis octets UTF-8 exacts.
5. **Version du contrat du sujet** : entier u16 non signé, big-endian. La valeur zéro est invalide.
6. **Code de variable** : longueur u32, puis UTF-8.
7. **Valeur** : 8 octets correspondant exactement au motif IEEE-754 binary64, big-endian. Les valeurs non finies sont invalides ; le signe de zéro est conservé.
8. **Code d'unité** : longueur u32, puis UTF-8.
9. **Horodatage** : entier i64 signé, big-endian.
10. **Code de méthode** : tag de présence u8 ; `00` = absent ; `01` = présent, suivi d'une chaîne longueur u32 + UTF-8.
11. **Identifiant d'instrument** : même représentation facultative que le code de méthode.

Une longueur de chaîne supérieure à `u32::MAX` rend l'encodage invalide. Le décodeur rejette les longueurs tronquées, UTF-8 invalide, tags inconnus, version de référence nulle, valeur non finie, champs invalides selon le constructeur métier et octets surnuméraires. Il doit consommer exactement le payload.

## 4. Métadonnées de synchronisation

Pour une nouvelle opération v2, les métadonnées attendues sont :

- `payload_kind = "measurement"`
- `schema_version = 2`
- `canonicalization = "bal-measurement-bin-v2"`
- `canonical_payload_bytes =` octets produits par le présent encodage
- `digest = SHA-256(canonical_payload_bytes)`

Le scope utilisateur/organisation reste dans l'enveloppe externe de synchronisation et n'est pas répété dans les octets canoniques. L'identifiant d'opération est fourni par l'appelant ; il n'est pas dérivé du digest.

## 5. Séparation des responsabilités

- Laboratory reste propriétaire de `MeasurementRecord`, de `MeasurementSubject` et de la validation des invariants numériques.
- Mycology ne reçoit pas de dépendance vers Laboratory.
- La résolution de l'existence d'une Culture ou d'un Sample reste dans la composition applicative.
- Le codec v2 accepte et restitue la référence opaque et sa version sans effectuer de résolution biologique.
- Le stockage et le runtime ne doivent pas supposer qu'un payload `measurement` est v1 : ils doivent utiliser les métadonnées de version/canonicalisation déjà portées par l'opération. Leur adaptation est une tranche distincte, non incluse dans cette implémentation.

## 6. Matrice de tests — état validé

Les tests suivants sont présents dans `cultureops-core/src/measurement_payload_v2_tests.rs` :

1. Vecteur binaire fixe couvrant les champs obligatoires, Culture, version de contrat 2, méthode présente et instrument absent.
2. Deux records identiques sauf version du sujet : octets différents et version encodée vérifiée.
3. Round-trip exact pour Culture, avec égalité du sujet et conservation de la version.
4. Round-trip exact pour Sample, version de contrat 3, méthode absente et instrument présent.
5. Conservation du signe de zéro IEEE-754.
6. Rejet de la version de sujet zéro, des tags inconnus, des données tronquées et des octets surnuméraires.
7. Rejet explicite du marqueur v1 par le décodeur v2.
8. Vérification des métadonnées de l'opération v2 : kind, version de schéma, canonicalisation, scope, octets canoniques et SHA-256.
9. Les tests et vecteurs v1 existants restent présents et inchangés dans le même module source historique.

**Validation CI :** commit de code `dfeb120b8a10eb1f773687d0099fbb66bdb3f9c3`. Le workflow Rust dédié a réussi le formatage, les frontières de dépendances, les tests métier et Clippy. Le workflow CI général associé a terminé avec succès sur ses 14 jobs.

## 7. Premier consommateur SQLite — analyse du 14 décembre 2026

Inspection du code de `cultureops-storage-sqlite/src/lib.rs` sur `cultureops-next/rust-first` :

- `SqliteMeasurementSyncQueue` implémente actuellement `OfflineSyncQueuePort<SqliteTransaction, cultureops_core::MeasurementRecord>`.
- Son chemin d'encodage/décodage délègue au stockage générique des opérations dont le payload est représenté par un identifiant de mesure.
- `SqliteSyncPayload for cultureops_core::MeasurementRecord` exige explicitement `payload_kind = measurement`, `schema_version = 1`, `canonicalization = bal-measurement-bin-v1` et des octets canoniques vérifiés.
- Le même adaptateur appelle exclusivement `canonical_measurement_v1` à l'écriture et `decode_measurement_v1` à la relecture.
- Le constructeur `measurement_sync_operation_v2` produit au contraire un `SyncOperation<cultureops_laboratory::MeasurementRecord>`.

**Conclusion :** l'adaptateur SQLite actuel ne peut ni accepter ni reconstruire une opération v2. Cette incompatibilité est explicite et sûre ; elle ne doit pas être contournée en supprimant le contrôle de version v1 ou en faisant passer le modèle Laboratory dans le type Core historique.

Aucun changement de code SQLite, de schéma, de données ou de transport n'a été effectué dans cette tranche.

## 8. Prochaine tranche proposée — contrat de stockage additif

Avant toute implémentation, il faut déterminer si le stockage générique existant peut conserver les métadonnées v2 sans changement de schéma et définir un adaptateur typé distinct pour `cultureops_laboratory::MeasurementRecord`. La tranche devra commencer par des tests de contrat démontrant :

1. persistance puis relecture d'une opération v2 avec octets canoniques et digest identiques ;
2. conservation de la version du sujet après fermeture/réouverture SQLite ;
3. rejet des métadonnées incohérentes et du croisement v1/v2 ;
4. absence de régression sur les opérations v1 existantes ;
5. absence de modification du schéma SQLite et du transport.

Si le stockage générique ne peut pas préserver ces garanties avec le schéma actuel, l'évolution de schéma devra être isolée et explicitement autorisée avant tout changement.

## 9. Portée et limites

Le codec, le décodeur et le constructeur de `SyncOperation` v2 sont implémentés et validés. Cela ne prouve pas encore qu'un consommateur SQLite, Android, Web ou serveur sait persister, recharger et router un `LaboratoryMeasurementRecord` v2.

Restent hors périmètre sans autorisation explicite : changement de schéma SQLite, migration de lignes/outbox, DTO HTTP, transport serveur, Supabase, authentification, RLS et suppression de la façade Core historique. Aucun changement de ces éléments n'est inclus dans le codec v2.

## SQLite outbox — preuve de compatibilité du stockage générique (14 décembre 2026)

L'inspection du code SQLite confirme que la persistance des métadonnées versionnées est déjà générique :

- La migration 6 ajoute `payload_kind`, `payload_schema_version`, `digest_algorithm`, `canonicalization` et `payload_digest` à `sync_outbox`.
- La migration 7 ajoute `canonical_payload BLOB`.
- Le schéma courant est version 12 ; aucune colonne supplémentaire n'est nécessaire pour représenter les métadonnées BALM v2.
- `decode_payload_metadata` reconstruit `SyncPayloadMetadata` depuis ces colonnes et vérifie à nouveau le digest SHA-256 lorsque les octets canoniques sont présents.
- Le port générique `OfflineSyncQueuePort<SqliteTransaction, String>` persiste et relit ces champs sans imposer une version métier.

La restriction se situe dans le type d'adaptateur : `SqliteMeasurementSyncQueue` est aujourd'hui défini pour le `MeasurementRecord` historique du Core. Son `SqliteSyncPayload` n'accepte que le schéma v1 et appelle exclusivement `canonical_measurement_v1` / `decode_measurement_v1`.

### Tranche additive proposée — non implémentée

Créer un adaptateur typé distinct pour `cultureops_laboratory::MeasurementRecord`, sans modifier l'adaptateur historique :

1. Encoder le modèle Laboratory avec `canonical_measurement_v2` et exiger les métadonnées `measurement`, schéma 2, canonicalisation `bal-measurement-bin-v2`, octets canoniques vérifiés.
2. Stocker une clé de payload stable (l'identifiant de mesure) dans la colonne `payload`, comme l'adaptateur v1, et conserver les octets BALM v2 dans `canonical_payload`.
3. Au rechargement, exiger exactement le contrat v2, décoder avec `decode_measurement_v2`, puis vérifier que l'identifiant décodé correspond à la clé stockée.
4. Réutiliser les opérations génériques d'outbox pour pending, claims, tentatives, ack, conflits et rejets ; ne pas dupliquer la logique SQL.
5. Ajouter des tests d'intégration sur une vraie base temporaire : enqueue + commit + fermeture/réouverture + pending ; préservation du sujet versionné, du digest et des octets canoniques ; refus croisé v1/v2 ; idempotence et détection d'un operation ID réutilisé avec un payload différent.

Aucun changement de schéma, migration, transport réseau ou contrat Supabase n'est requis par cette approche. Le code n'est pas encore modifié : les tests RED doivent précéder toute implémentation de l'adaptateur.

## 10. Adaptateur SQLite BALM v2 — implémenté et validé (14 décembre 2026)

La tranche additive décrite ci-dessus est maintenant implémentée dans
`cultureops-storage-sqlite/src/lib.rs` :

- `SqliteLaboratoryMeasurementSyncQueue` implémente
  `OfflineSyncQueuePort<SqliteTransaction, cultureops_laboratory::MeasurementRecord>`.
- L'adaptateur encode et vérifie le payload via `canonical_measurement_v2`,
  exige le kind `measurement`, le schéma 2, la canonicalisation
  `bal-measurement-bin-v2` et des octets canoniques vérifiés.
- À la relecture, il décode avec `decode_measurement_v2` et vérifie que
  l'identifiant décodé correspond à la clé de payload stockée.
- Il réutilise l'outbox générique et ses opérations de pending, claims,
  tentatives, acquittements, conflits et rejets.
- L'adaptateur Core historique reste strictement v1 ; aucun assouplissement
  du décodeur v1 ni changement de schéma SQLite n'a été introduit.

Le test d'intégration
`sqlite_outbox_round_trips_laboratory_measurement_v2_after_reopening`
écrit une opération v2, commit, ferme puis rouvre SQLite et vérifie le
modèle reconstitué, le type de sujet Sample, la référence UTF-8
`sample:β`, sa version de contrat 3, les métadonnées v2, le digest
vérifié et les octets canoniques.

**Validation vérifiée sur le commit**
`f530e23818ab01cad75474f8e2015ce88c92de13` :

- Workflow Rust dédié : formatage, frontières de dépendances, tests métier
  et Clippy réussis.
- CI générale : 13/13 jobs réussis, y compris le workspace Rust, les
  migrations et leur rejeu Supabase, l'E2E authentifié Culture Ops
  (connexion, verrouillage UI, import, autorisation et idempotence),
  ainsi que les tests navigateur de l'écosystème et de l'explorateur 2D.

Cette validation couvre l'adaptateur SQLite v2 et le dépôt sur ce commit.
Elle ne signifie pas que le worker de synchronisation Android/Web ou un
transport serveur v2 est activé. Ces intégrations restent des étapes
distinctes ; aucun schéma, DTO, transport, Supabase, RLS, merge ou
déploiement n'a été modifié.

## 11. Décision d'architecture — convergence v2 uniquement (14 décembre 2026)

La cible de Culture Ops Next est un seul modèle de mesure canonique :
`cultureops_laboratory::MeasurementRecord`, transporté par BALM v2.

Conséquences :

1. Toute nouvelle création, persistance, relecture et synchronisation de mesure utilise BALM v2. Aucun nouveau producteur v1 ne doit être ajouté.
2. Le runtime générique est maintenant exercé par trois scénarios de mesure v2 (claim, retry et transport/ack), construits avec `cultureops_laboratory::MeasurementRecord` et `SqliteLaboratoryMeasurementSyncQueue`.
3. `SqliteLaboratoryMeasurementSyncQueue` est la façade typée cible. `SqliteMeasurementSyncQueue` et l'adaptateur Core v1 restent présents uniquement comme chemin historique à inventorier avant retrait.
4. Le codec v1, son constructeur d'opération et les modèles/DTO de mesure dupliqués dans Core sont candidats à suppression si l'inventaire confirme qu'ils ne servent plus de façade publique ni de données déployées.
5. Aucun pont v1→v2 ne doit fabriquer une version de sujet manquante. Si une base installée contient des opérations v1, elles doivent être soit converties avec une source autoritative et un nouvel identifiant d'opération, soit explicitement purgées dans une procédure de remise à zéro acceptée. Pas de conversion silencieuse.
6. Une fois cet inventaire terminé, les tests de contrat devront prouver qu'il ne reste qu'un seul chemin canonique v2 et que les anciennes opérations v1 sont refusées ou traitées par une procédure de migration distincte.

**État de l'inventaire après migration runtime :** les trois scénarios runtime de mesure sont désormais en v2. Les recherches sur le head `f083e86` montrent encore `measurement_sync_operation_v1`, `canonical_measurement_v1` et `decode_measurement_v1` dans `cultureops-core/src/measurement_payload.rs` et leurs tests de vecteurs historiques. `cultureops-storage-sqlite/src/lib.rs` contient encore l'implémentation `SqliteSyncPayload` v1, `SqliteMeasurementSyncQueue` et au moins un test d'intégration qui l'exerce. `cultureops-core/src/lib.rs` expose encore le modèle historique `MeasurementRecord`. Le runtime ne présente plus de référence directe à ces symboles. La présence éventuelle d'outboxes v1 dans des installations réelles n'est pas établie par le dépôt ou la CI.

**Ordre d'exécution :** (a) migration runtime v2 — terminée ; (b) inventorier les consommateurs du modèle Core historique, du codec v1 et de l'adaptateur SQLite v1 — en cours ; (c) déterminer si les tests v1 ne sont que des vecteurs de compatibilité ou prouvent un consommateur actif ; (d) retirer les façades/codec v1 devenus sans consommateur, après décision sur les outboxes installées ; (e) ajouter un test de garde interdisant la réintroduction d'un producteur v1. Le retrait ne doit pas modifier le protocole de synchronisation réseau ou les schémas SQLite/Supabase sans revue séparée.

**Validation de la migration runtime :** commit `f083e86ae72abfaa66e5ceed5e684da5d6ebfebe`. Le workflow Rust dédié (`49328965178`) a réussi formatage, frontières de dépendances, tests du workspace et Clippy. La CI générale (`49328965078`) a validé les jobs Rust Culture Ops, E2E authentifié, migrations/rejeu Supabase, secrets, repo health et autres contrôles ; au dernier relevé, le smoke test navigateur de l'explorateur 2D était encore en cours. Aucun résultat global final n'est donc déclaré.


## 12. État après migration des scénarios runtime (14 décembre 2026)

Les trois scénarios de mesure du crate `cultureops-sync-runtime` ont été migrés vers le modèle canonique Laboratory :

- scénario de claim et de restitution d'opération ;
- scénario de retry et de délai ;
- scénario de transport typé et d'acquittement.

Ils construisent désormais `cultureops_laboratory::MeasurementRecord`, utilisent `measurement_sync_operation_v2` et `SqliteLaboratoryMeasurementSyncQueue`, déclarent la capacité de schéma 2 et vérifient la canonicalisation `bal-measurement-bin-v2` ainsi que la conservation de la version de contrat du sujet. La dépendance vers `cultureops-laboratory` est ajoutée uniquement en dépendance de développement au runtime ; la frontière de dépendances de production reste inchangée.

Le commit de branche contrôlé est `f083e86ae72abfaa66e5ceed5e684da5d6ebfebe`. Le workflow Rust dédié est réussi. Dans la CI générale associée, les jobs Rust Culture Ops, E2E authentifié, migrations et rejeu Supabase, ainsi que les autres jobs terminés, sont réussis ; le job `explorer-2d-browser-smoke` était encore en cours au dernier contrôle. Cette suite de tests publics n'est pas une preuve de validation des interfaces Culture Ops.

### Conséquence sur l'inventaire

La phrase de la section 11 indiquant que les trois scénarios runtime utilisent encore v1 est dépassée par cette migration. Le runtime de mesure utilise maintenant v2. Les éléments v1 identifiés restent :

- le codec et le constructeur d'opération v1 dans `cultureops-core` ;
- `SqliteMeasurementSyncQueue` et son implémentation `SqliteSyncPayload for cultureops_core::MeasurementRecord` ;
- la façade de compatibilité `cultureops_core::MeasurementRecord` et son registre, qui conservent encore des tests et consommateurs internes Core.

La façade Core ne peut pas être supprimée par simple retrait du codec : elle porte aussi une validation de l'existence des sujets biologiques. La composition applicative `build_validated_measurement_register` existe, mais elle n'est pas encore la preuve que tous les consommateurs de la façade ont migré. La suppression doit donc être faite en tranches, en commençant par l'adaptateur de synchronisation v1 après inventaire complet de ses usages, puis par la façade Core lorsque ses responsabilités sont entièrement reprises dans les domaines et l'application.

Aucune donnée installée n'a été inspectée par cette CI. La présence ou l'absence d'opérations v1 dans des bases réelles reste inconnue. Aucun reset, purge ou migration de données n'est autorisé implicitement par cette décision.


## 12. Inventaire du contrat d'historique local — 14 décembre 2026

L'inspection du contrat applicatif et de l'adaptateur SQLite montre que le modèle Core historique reste un consommateur actif, distinct du codec de synchronisation v1 :

- `cultureops-core/src/application_ports.rs` définit `MeasurementHistorySnapshot` et `MeasurementHistoryPort` avec `cultureops_core::MeasurementRecord`.
- Le port expose `load_for_target` et `append` avec ce type ; ses tests incluent une implémentation mémoire.
- `cultureops-storage-sqlite/src/lib.rs` implémente ce port et reconstruit les mesures depuis les tables relationnelles `measurement_histories` et `measurement_records`.
- Le schéma SQLite actuel stocke `target_type` et `target_id`, mais aucune version de contrat du sujet. Le modèle Core historique reconstruit donc implicitement une référence de sujet de version courante/historique ; il ne peut pas représenter fidèlement toutes les références versionnées du modèle Laboratory.

### Conséquence

Il faut séparer le retrait du chemin de synchronisation BALM v1 de la migration du stockage d'historique local :

1. Le codec/opérateur v1 et `SqliteMeasurementSyncQueue` concernent l'ancien format de synchronisation.
2. `MeasurementHistoryPort` et ses tables constituent un contrat applicatif de persistance locale encore utilisé. Leur suppression ou leur remplacement par `cultureops_laboratory::MeasurementRecord` sans adaptation du stockage ferait perdre la version de contrat du sujet ou modifierait le comportement de l'historique.
3. Une migration complète de l'historique vers le modèle Laboratory nécessite de décider comment persister la version du sujet. Cela implique potentiellement une évolution du schéma SQLite et une stratégie pour les lignes existantes ; aucune de ces opérations n'est incluse ou autorisée dans cette tranche.

**Décision de travail :** ne pas supprimer la façade Core de mesure tant que le port d'historique et son stockage n'ont pas été migrés de manière versionnée. Maintenir BALM v2 comme seul chemin canonique des nouvelles opérations de synchronisation. L'existence d'anciennes opérations v1 dans les bases installées reste non vérifiée ; le retrait du lecteur historique attend donc une décision de migration ou de remise à zéro.

**CI :** la CI générale et le workflow Rust dédié du commit `75ef046d415d710bb0660c9a3150501ca2fb3858` ont tous deux terminé avec succès. Cette validation couvre le code et la documentation de ce commit ; elle ne constitue pas une preuve sur le contenu des bases SQLite déjà installées.


## 13. Contrat cible de l'historique : référence de sujet versionnée

L'analyse des implémentations confirme la perte de version à deux endroits précis :

- `cultureops-core::ObservationTarget` ne porte qu'un identifiant Culture ou Sample. La façade `cultureops_core::MeasurementRecord::new` le convertit en `MeasurementSubject::culture/sample`, sans version explicite.
- `SqliteLocalStore::append` persiste seulement `target_type` et `target_id`. `load_for_target` reconstruit ensuite une mesure avec le `ObservationTarget` fourni par l'appelant. Il n'existe donc aucun champ de version du sujet à relire depuis les lignes historiques.

Le problème ne se limite pas à remplacer un type Rust : le port applicatif `MeasurementHistoryPort`, son snapshot, son paramètre de chargement et sa clé de stockage sont tous construits autour de `ObservationTarget`. Une bascule vers `cultureops_laboratory::MeasurementRecord` doit faire porter la clé et le snapshot par `MeasurementSubject` (ou un type de référence versionnée équivalent), puis préserver le `contract_version` à l'aller comme au retour.

### Migration nécessaire, hors tranche actuelle

1. Introduire d'abord un test d'intégration rouge sur une mesure dont le sujet a une version explicite non courante (ex. version 2), persistée puis relue après réouverture SQLite.
2. Faire évoluer le contrat du port et du snapshot vers la référence versionnée, sans conserver une deuxième façade métier parallèle.
3. Concevoir une migration SQLite additive qui persiste la version du sujet. Définir séparément une politique explicite pour les lignes antérieures qui ne contiennent pas cette information : migration avec provenance/version autoritative, ou remise à zéro assumée. Ne pas attribuer silencieusement la version courante aux anciennes lignes.
4. Migrer les consommateurs et tests vers `cultureops_laboratory::MeasurementRecord`, puis supprimer la façade Core devenue inutile.
5. Retirer ensuite le producteur/lecteur de synchronisation BALM v1 si aucun autre consommateur ni donnée v1 à préserver ne subsiste.

**Limite de cette tranche :** aucun test de migration n'a été ajouté, car le test doit traverser un contrat et un schéma SQLite qui ne sont pas encore autorisés à changer. Aucun changement comportemental ni de schéma n'est inclus. La prochaine modification de code devra commencer par le test d'intégration rouge décrit ci-dessus, après autorisation de la migration du schéma local.


## 14. Inventaire des points d'entrée BALM v1 — 14 décembre 2026

L'inventaire du code confirme que le chemin v1 n'est pas limité à des tests historiques :

- `cultureops-core::measurement_sync_operation_v1` peut encore produire une opération v1 à partir de la façade Core.
- `SqliteSyncPayload for cultureops_core::MeasurementRecord` encode et décode encore le payload v1.
- `SqliteMeasurementSyncQueue` expose encore ce chemin via le port de file hors ligne.
- Le test d'intégration SQLite de synchronisation v1 utilise explicitement cette file.
- Le codec, le canonicaliseur et les vecteurs binaires v1 restent couverts par leurs tests de contrat.

En parallèle, le runtime de synchronisation des mesures et le nouvel adaptateur SQLite utilisent désormais le modèle Laboratory et BALM v2. Cela établit v2 comme chemin de production cible, mais ne prouve pas qu'aucune ancienne opération v1 ne subsiste dans les bases locales ou les files déjà constituées.

### Décision de retrait

Le producteur v1 et la file SQLite v1 sont des candidats au retrait, mais ils ne seront pas supprimés sur la seule base de l'absence de références dans le runtime courant. Avant suppression, il faut établir l'état des files locales persistées et la capacité de reprise des opérations déjà créées. À défaut d'une télémétrie fiable, la décision doit être explicite : drainer les opérations v1, les migrer avec une règle vérifiable, ou abandonner les files locales avec consentement et procédure de récupération.

Le décodeur et les vecteurs de canonicalisation v1 peuvent rester comme lecteur historique isolé jusqu'à la clôture de cette décision. Aucun nouveau flux runtime ne doit être ajouté sur v1. Aucune conversion silencieuse v1 vers v2 n'est autorisée : le sujet v1 n'ayant pas de version de contrat, une conversion ne peut inventer cette information.

**Conclusion :** BALM v2 est le seul contrat cible pour les nouvelles opérations de mesure. Le chemin v1 est un chemin de compatibilité à retirer après audit des données persistées, pas un second contrat à développer. Aucune modification de code ou de schéma n'est incluse dans cet inventaire.
