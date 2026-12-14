# Plan d'extraction Mycologie — découplage du registre de matériaux

**Statut :** extraction physique réalisée pour les identifiants d'espèces, souches et cultures, le catalogue espèces/souches et le graphe de filiation. `cultureops-mycology` possède également `MaterialReference`, un contrat opaque versionné (v1), sans dépendance vers Laboratoire. `cultureops-core` conserve des façades de compatibilité pour `BiologicalCatalog` et `Lineage`. `CultureRecord.material_id` utilise maintenant `MaterialReference`. `MycologyCultureRegister` est extrait dans Mycologie ; `CultureRegister` dans core reste une façade de compatibilité qui ajoute uniquement la résolution historique vers `Material`. `EventId`, `CultureEvent`, `CultureEventKind`, `MycologyEventLog`, `SampleId`, `SampleRecord` et `MycologySampleRegister` sont également désormais possédés par Mycologie ; les façades `EventLog` et `SampleRegister` de core conservent les anciennes surfaces d'erreurs. Aucun schéma ni donnée n'a été modifié.
**Référence de code :** `crates/cultureops-core/src/lib.rs` sur `cultureops-next/rust-first`.


## État d'extraction au 5 décembre 2026

`cultureops-mycology` possède `SpeciesId`, `StrainId`, `CultureId`, `Species`, `Strain`, `Culture`, `BiologicalCatalog`, `Lineage`, `MaterialReference` et les erreurs dédiées. `MaterialReference` stocke un identifiant opaque et une version de contrat explicite ; la version initiale est 1. Les tests couvrent les identifiants vides, la version zéro et la conservation d'une version reçue.

`cultureops-core` conserve des façades `BiologicalCatalog` et `Lineage` pour préserver les appels historiques. `CultureRecord` est maintenant défini physiquement dans `cultureops-mycology` et utilise `MaterialReference` pour le lien opaque vers Laboratoire. `cultureops-core` le ré-exporte pour préserver les imports historiques. Les fixtures et constructions de cultures du fichier principal ont été migrées vers ce type. `MycologyCultureRegister` est maintenant le propriétaire du registre biologique : il valide l'unicité des cultures, l'existence des souches, les générations, les relations parent-enfant et l'intégrité du graphe, sans résoudre `MaterialReference`. `cultureops-core::CultureRegister` conserve une façade transitoire : elle valide les noms et l'unicité des matériaux, vérifie la résolution des références et délègue les invariants biologiques à Mycologie. Le nouveau crate ne dépend ni de Laboratoire, ni de Green Tech, ni de l'application ou d'un adaptateur.

La signature de parsing de `SpeciesId` et `StrainId` expose désormais `MycologyIdError` au lieu du `DomainError` historique. Les appels internes observés utilisent ces parseurs principalement dans les fixtures/tests avec `unwrap`; cette évolution doit être signalée aux consommateurs externes éventuels avant de retirer la façade de compatibilité.

## 1. Constat vérifié

Le registre biologique est encore couplé au catalogue des matériaux :

- `CultureRecord.material_id` utilise `MaterialId`, déclaré dans le même module que les types de laboratoire.
- `CultureRegister` stocke `Vec<Material>` et un index `material_positions`.
- `CultureRegister::new(catalog, materials, cultures)` valide les noms et l'unicité des matériaux, puis refuse toute culture dont le matériau n'est pas dans la collection.
- `CultureRegister::materials()` et `CultureRegister::material()` exposent les objets du catalogue au travers du registre biologique.
- Les invariants de souche, parent, filiation et génération sont validés dans le même constructeur, mais ils appartiennent bien à Mycologie.

Cette méthode fusionne donc deux décisions distinctes : « cette culture a une identité et une filiation biologiquement valides » et « le matériau référencé existe dans le catalogue Laboratoire ».

## 2. Surface d'impact recensée

Dans le fichier Rust principal, l'analyse trouve 25 appels à `CultureRegister::new` et 24 constructions littérales de `CultureRecord`. Les tests comprennent notamment :

- acceptation d'une chaîne valide de générations ;
- rejet d'identifiants de matériaux dupliqués ;
- rejet de noms de matériaux vides ;
- rejet d'une référence à un matériau inconnu ;
- rejet d'une souche inconnue ;
- contrôle des générations racines et filles ;
- rejet d'une filiation entre souches différentes ;
- consommation du registre par les journaux d'événements, observations, échantillons et expérimentations.

Les contrôles de nom et d'unicité du matériau sont des invariants du catalogue Laboratoire ; la résolution d'une référence est un contrôle inter-domaines ; la filiation et les générations restent des invariants Mycologie. `Lineage` est maintenant extrait physiquement et ne dépend plus du catalogue de matériaux.

## 3. Contrat cible

Mycologie doit conserver une référence opaque au matériau si le lien est nécessaire à l'historique biologique, mais ne doit plus importer ni stocker `Material` ou le registre Laboratoire.

Le contrat cible doit :

1. [x] définir `MaterialReference`, référence opaque et versionnée, sans exposer le modèle `Material` ;
2. [x] remplacer `CultureRecord.material_id: MaterialId` par `MaterialReference` ; [x] extraire `MycologyCultureRegister` sans résolution de matériaux ; [ ] déplacer la résolution de référence hors de la façade `CultureRegister` ;
3. conserver les contrôles biologiques de souche, parent, génération, cycles et intégrité de filiation ;
4. laisser l'application demander à Laboratoire la résolution de la référence, avec le scope d'organisation et l'autorisation correspondante ;
5. préserver la distinction entre « référence inconnue », « matériau archivé » et « matériau indisponible en stock » : ces états ne sont pas équivalents ;
6. éviter toute requête inter-domaines pendant la construction pure du registre biologique.

`MaterialReference` est maintenant utilisé par `CultureRecord`. La façade `CultureRegister` reste volontairement transitoire : elle garde les matériaux pour servir les anciens appels, et valide encore la présence des références. Le registre biologique, le journal des événements et la provenance des échantillons sont extraits. La prochaine étape sera de déplacer la résolution catalogue de la façade de compatibilité vers un port applicatif explicite. Les observations descriptives pourront ensuite être séparées des mesures instrumentales, qui ne doivent pas être absorbées par Mycologie.

Une résolution de référence ne doit pas être cachée dans `CultureRegister::new` : elle appartient au cas d'utilisation applicatif ou à un service de domaine de Laboratoire appelé via un port explicite.

## 4. Migration par étapes réversibles

### Étape A — contrat sans rupture

- Introduire le type de référence opaque et son format/version.
- Ajouter des tests pour les valeurs vides, la stabilité de sérialisation et la conservation de la référence.
- Définir un port de résolution côté application, avec résultat explicite (résolu, inconnu, archivé) et erreur technique distincte.
- Ne pas encore retirer `MaterialId`, `Material` ou l'ancien constructeur.

### Étape B — bascule des appels

- Ajouter un constructeur Mycologie qui valide catalogue biologique, identifiants de cultures et filiation sans recevoir de `Vec<Material>`.
- Migrer d'abord les helpers et tests purement biologiques.
- Déplacer les tests de nom/identifiant du matériau dans les tests du catalogue Laboratoire.
- Ajouter des tests applicatifs pour le succès, la référence inconnue, l'archivage et l'erreur du port.
- Garder temporairement l'ancien constructeur comme façade de compatibilité, avec dépréciation explicite.

### Étape C — extraction physique

- [x] Déplacer `SpeciesId`, `StrainId`, `Species` et `Strain` dans `cultureops-mycology`.
- [x] Déplacer `BiologicalCatalog` et ses validations dans `cultureops-mycology` avec `MycologyCatalogError` dédié.
- [x] Déplacer `CultureId`, `Culture` et `Lineage` avec des erreurs propres et des tests de filiation.
- [x] Conserver des façades core traduisant les erreurs vers `DomainError` pour préserver les consommateurs historiques.
- [x] Déplacer `CultureRecord` et le registre biologique `MycologyCultureRegister` après introduction d'une référence matériau opaque ; la façade `CultureRegister` reste transitoire dans core.
- [x] Mettre la référence matériau exposée par `CultureRecord` sous forme opaque et versionnée (`MaterialReference`).
- [ ] Supprimer la façade `CultureRegister` qui conserve encore le catalogue `Material`, après migration des consommateurs.

### Étape D — garde-fous

- [x] Ajouter un contrôle CI interdisant à Mycologie d'importer Laboratoire, `cultureops-core`, Green Tech, les adaptateurs ou les SDK.
- Vérifier que Mycologie n'a aucune dépendance directe à Green Tech.
- Exécuter tests ciblés, workspace, rustfmt et Clippy sur la tête de branche.
- Aucun changement de table, migration Supabase, RLS ou donnée ne fait partie de cette extraction sans approbation distincte.

## 5. Critères d'acceptation

- Le registre Mycologie peut être construit sans charger le catalogue des matériaux.
- Une référence opaque est conservée exactement et peut être résolue hors du domaine.
- L'invalidité de souche, de parent, de génération et de filiation continue d'être rejetée.
- Laboratoire reste seul propriétaire des noms, catégories, lots et disponibilités des matériaux.
- Une indisponibilité de Laboratoire ne corrompt ni n'invalide rétroactivement l'identité biologique d'une culture déjà enregistrée.
- Le graphe de dépendances CI prouve l'absence de dépendance Mycologie → Laboratoire/Green Tech/Infrastructure.

## 8. Consommateurs de la façade — audit du 12 décembre 2026

Le workflow Rust Core et la CI générale sont maintenant tous deux terminés avec succès sur le commit de référence `6fddea2ba2082c88fa49f8b5d3933ef7a40011fa`. La composition applicative expose aussi des lectures consolidées : `events_for_culture`, `samples_for_culture`, `observations_for_target` et `observations_for_culture` (culture + échantillons, tri chronologique). Cela valide une surface de lecture applicative, mais ne suffit pas à retirer les façades historiques.

Les dépendances directes vérifiées dans `cultureops-core/src/lib.rs` sont :

- `EventLog::new` prend encore `&CultureRegister` pour construire `MycologyEventLog` ; `ObservationEventLinkRegister` dépend ensuite de `EventLog`, `ObservationRegister` et `SampleRegister`.
- `SampleRegister::new` prend `&CultureRegister` pour construire `MycologySampleRegister`.
- `ObservationRegister::new` prend `&CultureRegister` et `&SampleRegister` pour construire `MycologyObservationRegister`.
- `MeasurementRegister::new` et `ExperimentRegister::new` utilisent les façades Culture/Sample pour valider les cibles biologiques, alors que leurs mesures et protocoles sont des responsabilités Laboratory.
- `CultureRegister::material` et `materials` restent une surface historique de résolution du catalogue, distincte de la validation biologique.

Ordre de migration à respecter : (1) basculer les cas d'utilisation/consommateurs vers `MycologyComposition` et les ports de résolution, (2) déplacer les validations des cibles expérimentales vers l'adaptateur applicatif adapté, (3) préserver les liens observation-événement et mesure-événement avec des résolveurs explicites, (4) déprécier les façades Core, puis seulement les retirer après vérification des consommateurs externes. Ne pas changer la signature publique des façades dans cette étape de documentation.

La suite CI complète confirme le commit de référence ; les changements ultérieurs de code devront être validés à leur propre tête de branche avant clôture du jalon.

## 6. Hors périmètre

Les observations qualitatives (morphologie, couleur, odeur, contamination suspectée et notes) sont désormais extraites dans `cultureops-mycology`. Les mesures numériques et leurs unités restent dans le modèle de mesure, à attribuer au périmètre Laboratoire ; les protocoles et exécutions physiques restent à extraire séparément. Cette étape ne connecte pas les fournisseurs Green Tech et ne modifie aucune table existante.


## 7. Observations biologiques — extraction réalisée

- [x] Déplacer `ObservationId`, `ObservationTarget`, `ObservationKind` et `ObservationRecord` dans `cultureops-mycology`.
- [x] Déplacer les validations du registre : unicité des identifiants, existence de la culture ou de l'échantillon cible.
- [x] Préserver les timelines chronologiques avec stabilité de l'ordre d'entrée en cas d'horodatages identiques.
- [x] Conserver une façade `ObservationRegister` dans core pour les consommateurs historiques.
- [x] Garder `MeasurementRecord` hors de Mycologie : les valeurs numériques, codes de variable, unités, méthodes et instruments ne sont pas des observations qualitatives.
- [ ] Extraire les mesures et leur validation vers le périmètre Laboratoire, sans introduire de dépendance Mycologie → Laboratoire.
- [ ] Exécuter les tests ciblés et workspace sur la tête courante ; CI encore en attente.


## 9. Point de reprise — 14 décembre 2026

État vérifié sur `cultureops-next/rust-first`, commit de code `cf2a4e5b20a205c145ede1ad33dd4eb5e276cd9e` :

- Le port applicatif de résolution des références matériaux existe et la composition adapter `build_validated_mycology_culture_register` l'utilise avant de construire `MycologyCultureRegister`. Les nouveaux chemins applicatifs peuvent donc résoudre les références sans passer par `CultureRegister`.
- Cela ne signifie pas que la façade historique est découplée : `CultureRegister::new` conserve encore `Vec<Material>`, son index et sa validation de catalogue. Les consommateurs Core recensés à la section 8 n'ont pas tous été migrés. La façade ne doit pas être supprimée ni dépréciée dans cette tranche.
- Le résolveur matériau expose actuellement les états `Found` et `NotFound`, avec les erreurs techniques séparées. La distinction métier « archivé » n'est pas encore représentée ; ne pas la déclarer terminée.
- `MeasurementRecord` et `MeasurementRegister` canoniques existent déjà dans `cultureops-laboratory`. La façade Core délègue la validation des mesures et l'ordre chronologique à Laboratoire, mais conserve la validation des cibles Culture/Sample. L'extraction du modèle numérique est donc partiellement réalisée ; le déplacement de la validation inter-domaines reste à traiter dans un adaptateur applicatif.
- La composition Mycology expose les agrégats canoniques cultures, événements, échantillons et observations. Les prochaines migrations doivent remplacer les consommateurs Core identifiés à la section 8 par ces types canoniques et des résolveurs explicites, sans modifier les signatures publiques historiques dans cette étape.
- Validation du commit : workflow Rust dédié réussi et CI générale réussie (13/13 jobs). Cette validation porte sur le commit ci-dessus ; chaque modification ultérieure devra être validée sur son propre head.

**Prochaine tranche technique :** introduire le chemin applicatif de validation des mesures contre les références biologiques, en laissant les invariants numériques dans Laboratoire et en préservant les façades Core pour les consommateurs historiques. Écrire d'abord un test de composition qui échoue sur la situation actuelle ; ne pas modifier les DTO, le transport, les schémas ou les signatures publiques.


## 10. Point de reprise — composition des mesures, 14 décembre 2026

Sur le head `4f24240a6e3c1b8a0c2f7ed42bd67a6d442f9381`, le crate `cultureops-application-adapters` expose désormais `build_validated_measurement_register` et `MeasurementCompositionError`. La composition vérifie l'existence des sujets Culture et Sample dans les registres Mycology, puis délègue à `MeasurementRegister::new` les invariants propres à Laboratory. Les tests couvrent les deux sujets valides, les deux références absentes et la détection des identifiants de mesure dupliqués.

**Limite d'intégration constatée :** ce nouveau chemin utilise le modèle canonique `cultureops_laboratory::MeasurementRecord` avec `MeasurementSubject` versionné. La façade historique de `cultureops-core` expose encore son propre `MeasurementRecord`, associé à `ObservationTarget`, et son payload binaire v1 encode toujours ce dernier. Le crate `cultureops-application` reste volontairement neutre vis-à-vis des domaines. La fonction de composition adapter est donc testée et exportée, mais aucun consommateur applicatif existant n'a encore été migré vers elle. La présenter comme intégrée au parcours applicatif serait inexact.

**Décision de migration :** ne pas faire dépendre Core de `cultureops-application-adapters`, ne pas remplacer silencieusement `ObservationTarget`, et ne pas modifier le format binaire `BALM\\0\\x01`, les DTO, le transport ou le schéma de persistance. Avant tout raccordement, définir et tester explicitement la frontière de conversion entre le modèle historique et le modèle Laboratory canonique, en préservant l'identité, le type de cible, la référence opaque et la version du contrat. Vérifier aussi les consommateurs du payload de synchronisation. La façade Core reste en place pendant cette migration.

**Validation du code au moment de ce point :** workflow Rust dédié réussi sur le head ci-dessus (formatage, frontières de dépendances, tests de domaine et Clippy). La CI générale était encore en cours ; ses tests Rust et les migrations/replays Supabase avaient réussi, mais les jobs E2E et navigateurs n'étaient pas tous terminés. Ne pas déclarer la suite générale verte sur cette base.


## 11. Validation générale du point de reprise — 14 décembre 2026

Le head courant de la PR #438 est maintenant `b1f826bb2cbdc73ef29fbbf56eb28e5422aa7313`. Les deux workflows associés à ce commit ont terminé avec succès :

- **CultureOps Rust Core** : réussi.
- **CI générale** : 13/13 jobs réussis, y compris Rust, E2E authentifié CultureOps, navigateurs, firmware, santé du dépôt, régressions écosystème et migrations/replay Supabase.

La validation confirme l'état actuel de la branche ; elle ne transforme pas la composition de mesures en chemin applicatif intégré. Le jalon de migration reste ouvert tant qu'un consommateur réel n'utilise pas le modèle Laboratory via la frontière de conversion documentée.

**Prochaine étape autorisée sans toucher aux contrats :** inventorier les consommateurs exacts de `MeasurementRecord`, `ObservationTarget` et du payload `BALM\\0\\x01`, puis définir une stratégie additive de compatibilité. Toute conversion de comportement devra commencer par un test de régression rouge.

## 12. Inventaire des consommateurs — frontière de migration des mesures

Inventaire effectué sur `cultureops-next/rust-first`, head `f2cb77f1a562509d55effab9d636b48ba5bb27b2`. Cet inventaire distingue les contrats publics, les implémentations de persistance et les tests de runtime ; il ne constitue pas une autorisation de les modifier.

### A. Contrats Core encore historiques

- `crates/cultureops-core/src/lib.rs` : la façade `MeasurementRecord` conserve `ObservationTarget` et délègue uniquement les invariants numériques à Laboratory.
- `crates/cultureops-core/src/application_ports.rs` : `MeasurementHistorySnapshot` et `MeasurementHistoryPort` exposent directement `ObservationTarget` et le `MeasurementRecord` historique. Les tests incluent un adaptateur mémoire qui implémente ce port.
- `crates/cultureops-core/src/application_services.rs` et `application_context.rs` : aucun usage de ces types de mesure n'a été trouvé dans les fichiers inspectés. Ne pas supposer qu'un service applicatif de mesure existe déjà.
- `crates/cultureops-application` : crate volontairement neutre des domaines ; aucun use case de mesure n'est actuellement exporté.

### B. Persistance SQLite — consommateurs directs

- `crates/cultureops-storage-sqlite/src/lib.rs` implémente `MeasurementHistoryPort<SqliteTransaction>` (autour des lignes 1841–2025) avec les types Core historiques et les colonnes `target_type` / `target_id`.
- Le même crate implémente `SqliteSyncPayload` pour le `MeasurementRecord` Core historique. L'encodage/décodage des opérations de synchronisation appelle `canonical_measurement_v1` et `decode_measurement_v1` (autour des lignes 150–193 et 2743–2837).
- La file spécialisée `SqliteMeasurementSyncQueue` expose `OfflineSyncQueuePort<..., MeasurementRecord>` pour ce modèle historique.
- Les tests SQLite couvrent l'historique append-only, la révision, l'ordre d'insertion et la vue chronologique.

### C. Runtime de synchronisation

- `crates/cultureops-sync-runtime/src/lib.rs` contient des tests d'intégration qui construisent un `MeasurementRecord` Core, créent une opération via `measurement_sync_operation_v1`, la placent dans `SqliteMeasurementSyncQueue`, puis vérifient le claim, les retries ou l'acquittement transport.
- Ces tests sont des consommateurs effectifs du contrat v1 ; ils ne prouvent pas qu'un parcours UI/application de mesure a été migré.

### D. Conséquence sur le format v1

Le codec `BALM\\0\\x01` encode le type de cible (Culture/Sample) et son identifiant texte, mais aucun champ `contract_version`. Le décodeur reconstruit des `CultureId` / `SampleId` historiques. Il est donc impossible de préserver une version de référence qui n'existe pas dans les octets v1.

**Décision de compatibilité :**
1. conserver le décodeur et l'encodeur v1 strictement inchangés pour les opérations déjà créées ;
2. ne pas faire passer une référence versionnée à travers v1 en prétendant conserver sa version ;
3. si une nouvelle opération doit porter la version de référence, spécifier un nouveau schéma/canonicaliseur et des vecteurs binaires distincts, avec un nouvel identifiant d'opération pour toute traduction explicite ;
4. traiter séparément la migration du port d'historique SQLite et celle de la file d'outbox ; elles n'ont ni le même contrat ni le même cycle de vie ;
5. commencer toute modification de comportement par un test de régression rouge couvrant le round-trip, le digest et l'identité de l'opération.

**État de l'inventaire :** les consommateurs Core, SQLite et Sync Runtime sont identifiés. Aucun code ou contrat de transport/persistance n'a été modifié pendant cet inventaire. Le prochain travail de code doit commencer par un test de compatibilité sur la conversion additive, après choix explicite du modèle d'historique cible ; la façade historique reste nécessaire tant que les consommateurs ci-dessus l'utilisent.
