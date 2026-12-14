# Contrat BALM v2 — payload de mesure versionné

**Statut :** BALM v2 est le format canonique cible. Le codec v2, l'adaptateur SQLite v2 et leur persistance après réouverture sont implémentés et validés par CI. Le runtime de synchronisation est générique, mais ses scénarios de mesure historiques utilisent encore v1 et doivent être basculés vers v2. La suppression de v1 dépend de la vérification de l'absence de données/outbox déployées à préserver.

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
2. Le runtime générique doit être exercé par des scénarios v2 ; ses tests de mesure actuels qui construisent `cultureops_core::MeasurementRecord` et appellent `measurement_sync_operation_v1` sont des reliquats à migrer.
3. `SqliteLaboratoryMeasurementSyncQueue` devient l'unique façade typée de mesure. `SqliteMeasurementSyncQueue` et l'adaptateur Core v1 sont candidats à suppression après migration de leurs tests et consommateurs.
4. Le codec v1, son constructeur d'opération et les modèles/DTO de mesure dupliqués dans Core sont candidats à suppression si l'inventaire confirme qu'ils ne servent plus de façade publique ni de données déployées.
5. Aucun pont v1→v2 ne doit fabriquer une version de sujet manquante. Si une base installée contient des opérations v1, elles doivent être soit converties avec une source autoritative et un nouvel identifiant d'opération, soit explicitement purgées dans une procédure de remise à zéro acceptée. Pas de conversion silencieuse.
6. Une fois cet inventaire terminé, les tests de contrat devront prouver qu'il ne reste qu'un seul chemin canonique v2 et que les anciennes opérations v1 sont refusées ou traitées par une procédure de migration distincte.

**État de l'inventaire au moment de cette décision :** le runtime contient trois scénarios de mesure utilisant le constructeur v1 et `SqliteMeasurementSyncQueue` (claim, retry et transport/ack). Le runtime lui-même est générique sur le type de payload ; ces usages sont dans ses tests. L'adaptateur SQLite v1 et le codec v1 existent encore. La présence éventuelle d'outboxes v1 dans des installations réelles n'est pas établie par le dépôt ou la CI.

**Ordre d'exécution :** (a) convertir et valider les trois scénarios runtime en v2 ; (b) inventorier les autres usages de Core MeasurementRecord et du codec v1 sur la branche ; (c) retirer les façades/codec v1 devenus sans consommateur ; (d) ajouter un test de garde interdisant la réintroduction d'un producteur v1. Le retrait ne doit pas modifier le protocole de synchronisation réseau ou les schémas SQLite/Supabase sans revue séparée.
