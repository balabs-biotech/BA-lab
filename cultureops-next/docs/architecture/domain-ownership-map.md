# CultureOps — cartographie de propriété des domaines

**Statut :** inventaire architectural initial, à utiliser avant toute extraction de crate ou migration de données.  
**Périmètre :** types publics actuellement déclarés directement dans `cultureops-core/src/lib.rs`, plus modules séparés du même crate.  
**Règle :** cette cartographie attribue la responsabilité métier et distingue explicitement les types déjà extraits des types encore dans le crate historique.

## État physique des crates

- `cultureops-kernel` : créé, identifiants neutres et contexte de requête.
- `cultureops-mycology` : créé ; possède `SpeciesId`, `StrainId`, `CultureId`, `Species`, `Strain`, `Culture`, `CultureRecord`, `BiologicalCatalog`, `Lineage`, `MaterialReference` et leurs erreurs dédiées. `MaterialReference` est un contrat opaque versionné et est maintenant utilisé par `CultureRecord.material_id` dans core. `cultureops-core` conserve des façades de compatibilité pour `BiologicalCatalog` et `Lineage` et ré-exporte les types d'identité.
- `cultureops-green-tech` : créé ; modèle et contrats environnementaux extraits.
- `cultureops-laboratory` : créé ; possède `MeasurementSubject`, `MeasurementId`, `MeasurementRecord`, `MeasurementRegister`, `ProtocolId`, `ProtocolStep`, `ProtocolDefinition`, `ProtocolRegister`, `ExperimentId`, `ExperimentalUnitId`, `ExperimentalUnit`, `ExperimentRecord` et `ExperimentRegister`. Core conserve des façades de compatibilité ; la résolution croisée des références biologiques reste temporairement dans ces façades.
- `cultureops-core` : reste transitoire et contient encore la façade de compatibilité `CultureRegister`, les modules applicatifs et la majorité des autres modèles. Cette façade conserve le contrôle historique du catalogue des matériaux puis délègue les invariants biologiques à `MycologyCultureRegister`. `CultureRecord`, `MycologyCultureRegister`, `EventId`, `CultureEvent`, `CultureEventKind`, `MycologyEventLog`, `SampleId`, `SampleRecord` et `MycologySampleRegister` sont ré-exportés depuis Mycologie. `cultureops-core::EventLog` est une façade de compatibilité qui délègue la validation et le tri chronologique au journal Mycologie. `BiologicalCatalog` et `Lineage` n'y subsistent que comme façades de compatibilité déléguant au crate Mycologie.
- `cultureops-application` : créé ; possède les contrats de résolution des références biologiques et matériaux ainsi que leurs gardes unitaires et en lot. Il dépend uniquement du Kernel.
- `cultureops-application-adapters` : créé ; frontière de composition concrète. Il implémente `MaterialCatalogResolver` avec le registre Laboratoire et `BiologicalReferenceResolver` avec les registres Mycology pour les références Culture et Sample. Les autres compositions inter-domaines restent à construire.

## 1. Propriétaires métier

### Mycologie — identité et filiation biologique

Propriétaire des concepts biologiques et de leurs invariants :
- `CultureId`, `Species`, `Strain`, `BiologicalCatalog`
- `Culture`, `CultureRecord`, `MycologyCultureRegister`, `Lineage`, `EventId`, `CultureEvent`, `CultureEventKind`, `MycologyEventLog`, `SampleId`, `SampleRecord`, `MycologySampleRegister`, `MaterialReference` (contrat de référence vers un matériau possédé par Laboratoire). Le registre biologique valide les cultures, souches, générations et filiations sans résoudre les références matériaux. La résolution des références biologiques est assurée par l'adaptateur applicatif composé avec les registres Mycology.
- `CultureEventKind`, `CultureEvent`, `EventLog`
- `ObservationEventLink`, `ObservationEventLinkRegister` lorsqu'ils décrivent l'historique biologique d'une culture
- `EventSampleLink`, `EventSampleLinkRegister` lorsqu'ils relient un événement biologique à un échantillon biologique.

Mycologie est seule responsable de l'identité d'une souche, de l'identité d'une culture, de sa filiation, de ses générations et de ses règles biologiques. Aucun domaine ne doit réécrire ces attributs via une table partagée.

### Laboratoire — exécution, expérimentation et ressources physiques

Propriétaire des opérations physiques et de leur traçabilité :
- Matières et lots : `MaterialCategory`, `Material`, `MaterialId`, `MaterialLot`, `MaterialLotId`, `MaterialLotRegister`
- Stock : `StockMovementKind`, `StockMovement`, `StockLedger`, `StockReservationEventKind`, `StockReservationEvent`, `StockReservationRegister`, `StockAllocationEventKind`, `StockAllocationEvent`, `StockAllocationRegister`
- Production : `ProductionOperationId`, `ProductionOperationStatus`, `ProductionOperation`, `ProductionOperationEvent`, `ProductionOperationError`, `ProductionOperationRegister`, `ProductionOutputId`, `ProductionOutputRecord`, `ProductionInputLink`, `ProductionOutputError`, `ProductionLossId`, `ProductionLossRecord`, `ProductionLossRegister`, `ProductionYield`, `ProductionOutputRegister`
- Protocoles et expérimentation : `ProtocolId`, `ProtocolStep`, `ProtocolDefinition`, `ProtocolRegister`, `ExperimentalUnitId`, `ExperimentalUnit`, `ExperimentId`, `ExperimentRecord`, `ExperimentRegister`, `ExperimentOriginLink`, `ExperimentOriginLinkRegister`, `ExperimentEvidence`, `ExperimentEvidenceLink`, `ExperimentEvidenceLinkRegister`, `ExecutionEvidenceLink`, `ExecutionEvidenceLinkRegister`, `ProtocolStepStatus`, `ProtocolStepOutcome`, `ProtocolExecutionRegister`, `ProtocolStepOutcomeAmendment`, `ProtocolStepOutcomeAmendmentId`, `ProtocolStepOutcomeAmendmentRegister`, `ExperimentProgress`, `ExperimentStatus`, `ExperimentStatusEvent`, `ExperimentStatusEventId`, `ExperimentStatusRegister`
- Mesures et échantillons de laboratoire : `ObservationTarget`, `ObservationKind`, `ObservationRecord`, `ObservationRegister`, `ObservationId`, `MeasurementRecord`, `MeasurementRegister`, `MeasurementId`, `SampleId`, `SampleRecord`, `SampleRegister`, `MeasurementEventLink`, `MeasurementEventLinkRegister`.

Le laboratoire peut référencer une culture ou une souche avec un identifiant opaque et vérifier cette référence via un contrat Mycologie. Il ne devient pas propriétaire de la taxonomie ou de la filiation.

Les protocoles de culture spécialisés pourront être extraits en sous-module Mycologie si leurs invariants sont réellement biologiques. Les exécutions, opérateurs, équipements, mesures et preuves d'exécution restent sous responsabilité Laboratoire. Cette distinction devra être faite par les cas d'usage, pas uniquement par le nom « protocole ».

**Couplage actuel à corriger avant l'extraction Mycologie/Laboratoire :** `CultureRegister` reçoit aujourd'hui une collection de `Material` et vérifie directement l'existence de chaque `MaterialId`, tandis que `CultureRecord` conserve ce même identifiant. Or le registre de stock et les définitions de matières relèvent de Laboratoire. L'extraction ne doit pas faire dépendre Mycologie du crate Laboratoire : remplacer cette validation interne par une référence opaque versionnée et un contrat de résolution fourni par Laboratoire/Application. Les invariants biologiques de culture restent validés localement ; la disponibilité ou l'existence d'un matériau est une vérification inter-contexte distincte.

### Green Tech — terrain et intelligence environnementale

Propriétaire de :
- `EnvironmentalLocationId`, `EnvironmentalObservationId`
- `EnvironmentalProvider`, `EnvironmentalObservationKind`, `EnvironmentalQuality`
- `ExternalEnvironmentalObservation`, `EnvironmentalContextQuery`, `EnvironmentalQueryError`, `EnvironmentalContextProviderPort`
- à venir : sites/parcelles, séries de capteurs, données météo et agroclimatiques, sources publiques/OSINT environnementales, scènes satellite, géométries, indices dérivés, provenance et qualité.

**Interdiction de fusion sémantique :** une estimation NASA POWER, une lecture d'un capteur local, une observation manuelle et une valeur dérivée d'une scène Sentinel ne sont pas interchangeables. Green Tech conserve la source, le type, la période, la résolution, la méthode, la qualité et la date de collecte. Il ne réutilise pas le modèle `MeasurementRecord` du laboratoire pour masquer ces différences.

## 2. Capacités transversales — noyau commun

Ces types ne doivent pas devenir des propriétaires de règles métier :
- Contexte et transactions : `ApplicationContext`, `ApplicationContextError`, `ApplicationRequest`, `ApplicationHandler`, `ApplicationTransaction`, `ApplicationUnitOfWork`, `LocalStorageScope`, `LocalStorageUnitOfWork`
- Sécurité et identité : `SessionCredential`, `SessionAuthenticationPort`, `AuthenticatedSyncApplyError`, `ProtectedResourceKind`, `AuthorizationTarget`, `AuthorizationTargetError`, `ApplicationPermission`, `AuthorizationDenialReason`, `AuthorizationDecision`, `AuthorizationRequest`, `AuthorizationPort`, `ProtectedExecutionError`
- Synchronisation et transport : tous les types `Sync*`, `OfflineSyncQueuePort`, `IdempotentSyncApplyPort`
- Les erreurs génériques ne doivent pas contenir de règles métier propres à un domaine. Le `DomainError` actuel est à décomposer lors de l'extraction.

Les ports d'application qui exposent des objets de production, stock, mesures ou observations doivent être déplacés vers le contexte propriétaire ou vers `cultureops-application` si, et seulement si, ils orchestrent plusieurs contextes. Le noyau ne doit pas connaître les modèles de production ou de Green Tech.

Le port `EnvironmentalContextReadPort` reste temporairement dans `cultureops-core` : il dépend de `ApplicationContext` et `ApplicationTransaction`. Il sera déplacé vers `cultureops-application` lors de la séparation de cette couche, sans être placé dans le crate de domaine Green Tech.

## 3. Relations autorisées entre domaines

- **Mycologie → Laboratoire :** références d'identité biologique fournies par Mycologie ; le laboratoire ne reçoit pas une copie modifiable du registre biologique.
- **Laboratoire → Mycologie :** demandes de validation/résolution d'identifiants via un port ou un contrat versionné.
- **Green Tech → autres domaines :** références explicites à un site ou à une observation, avec provenance et unité ; aucune écriture dans les registres biologiques ou de laboratoire.
- **Application → domaines :** composition des cas d'utilisation et des vues multi-domaines. L'application ne possède pas les règles métier.
- **Adaptateurs → domaines :** traduction des contrats. Aucun accès direct aux implémentations internes d'un autre domaine.

Aucune dépendance directe Mycologie ↔ Green Tech n'est autorisée. Un cas d'usage qui combine une culture et son environnement passe par `cultureops-application`, en conservant deux sources de vérité et deux autorisations distinctes.

## 4. Découpage physique cible

1. `cultureops-kernel` : primitives neutres, identité/sécurité et contrats de synchronisation.
2. `cultureops-mycology` : modèle biologique et services de mycologie.
3. `cultureops-laboratory` : production, stocks, équipements, mesures et expérimentation.
4. `cultureops-green-tech` : sites, environnement, OSINT environnemental et télédétection.
5. `cultureops-application` : orchestration, projections et contrats inter-domaines.
6. `cultureops-application-adapters` : adaptateurs de ports applicatifs, composés avec les domaines propriétaires ; aucune dépendance vers le stockage ou le réseau.
7. `cultureops-storage-sqlite`, `cultureops-storage-indexeddb`, `cultureops-backend-supabase` : adaptateurs d'infrastructure.

État effectif au 6 décembre 2026 : `cultureops-kernel`, `cultureops-mycology`, `cultureops-green-tech`, `cultureops-laboratory`, `cultureops-application` et `cultureops-application-adapters` sont membres du workspace. Application expose les ports de résolution biologiques et matériaux sans dépendre des domaines. Les adaptateurs concrets de catalogue matériaux et de références biologiques (Culture et Sample) sont dans `cultureops-application-adapters` et passent les validations Rust workspace, formatage, dépendances et Clippy. Ces adaptateurs vérifient l'existence des références ; l'autorisation reste une décision distincte du cas d'usage, car une référence opaque ne confère aucun droit. Le déplacement des orchestrations restantes depuis Core reste à faire.

Graphe de dépendances visé :

```text
                 cultureops-application
                   /       |       \
                  v        v        v
          mycology    laboratory   green-tech
                  \        |        /
                   v       v       v
                   cultureops-kernel
                           ^
                           |
              infrastructure adapters
```

Les domaines ne dépendent pas les uns des autres. Les adaptateurs applicatifs dépendent des contrats Application et des domaines propriétaires ; les adaptateurs d'infrastructure dépendent des contrats nécessaires, jamais l'inverse. Aucun domaine ne dépend de ces adaptateurs.

## 5. Garde-fous obligatoires avant extraction

- Ajouter des tests de contrat sur les références inter-domaines et les permissions.
- Ajouter un contrôle CI qui interdit les dépendances de crate non autorisées.
- Garder les tables et migrations de chaque domaine sous responsabilité unique ; aucune migration Supabase ou donnée sans approbation dédiée.
- Versionner les événements et payloads de synchronisation avant de déplacer leur propriétaire.
- Déplacer un ensemble cohérent de types, tests et invariants en une seule extraction réversible ; éviter les réécritures massives.
- Valider les dépendances avec `cargo tree`, les tests, Clippy et rustfmt en CI.
- Ne pas connecter les fournisseurs externes avant que le propriétaire Green Tech et ses contrats soient physiquement isolés.

## 6. État observé

État après extractions initiales : le workspace contient `cultureops-kernel`, `cultureops-mycology`, `cultureops-green-tech`, `cultureops-core` et `cultureops-storage-sqlite`. Le modèle environnemental, le catalogue biologique espèces/souches et le contrat de sujet des mesures ont chacun un crate propriétaire. Le port de lecture transactionnel environnemental reste dans `cultureops-core` comme frontière applicative. `CultureRecord` et `CultureRegister` restent encore dans `cultureops-core` ; leur extraction Mycologie n'est pas achevée. La façade `BiologicalCatalog` dans core maintient la compatibilité historique et délègue les règles au crate Mycologie.


**Inventaire des fonctionnalités historiques Green Tech :** voir [`green-tech-legacy-inventory.md`](green-tech-legacy-inventory.md) pour les écrans, tables, fonctions Edge et un défaut d'intégration catalogue Sentinel-2 à traiter.

**Préparation de l'extraction Mycologie :** voir [`mycology-extraction-plan.md`](mycology-extraction-plan.md) pour le couplage `CultureRegister` ↔ `Material`, la surface de tests recensée et la migration par étapes sans modification de schéma.


**Extraction complémentaire — observations qualitatives :** `cultureops-mycology` possède maintenant les identifiants, cibles, catégories, enregistrements et validations des observations biologiques descriptives. `cultureops-core` ne conserve qu'une façade de compatibilité. Les mesures numériques et leurs unités restent hors de Mycologie et relèvent de Laboratoire. Le crate Laboratoire possède désormais `MeasurementSubject` (`Culture` ou `Sample`) qui encapsule un `VersionedReference` du Kernel ; il ne dépend donc pas des identifiants Mycology. La validation de l'existence d'une culture ou d'un échantillon doit être faite par un contrat inter-domaines orchestré par Application.


**Contrat de référence inter-domaines :** `cultureops-kernel` fournit `VersionedReference` (valeur opaque + version positive), sans résolution ni sémantique métier. Les contrats Mycology/Laboratoire/Green Tech donnent le sens à ces références dans leurs propres champs ; l'orchestration applicative en assure la résolution et l'autorisation.


**Frontière Application et adaptateurs biologiques :** `cultureops-application` possède `BiologicalReference` (type Culture/Sample + référence opaque versionnée), le port `BiologicalReferenceResolver`, le résultat de résolution et une garde qui distingue absence, indisponibilité, incompatibilité de contrat et refus d'autorisation. Le crate ne dépend d'aucun domaine. `cultureops-application-adapters` implémente ce port en consultant les registres Mycology propriétaires de Culture et Sample ; l'adaptateur ne duplique aucune règle biologique et ne modifie aucun registre.


**Extraction Laboratoire — étape protocoles :** le type valeur `ProtocolStep` est maintenant défini dans `cultureops-laboratory`. Core le réexporte temporairement pour préserver les imports historiques. La définition versionnée (`ProtocolDefinition`) et son registre restent encore dans Core : l'extraction du protocole n'est donc que partielle. Cette étape ne modifie ni les protocoles stockés ni les règles d'exécution.


**Protocoles Laboratoire — extraction complète du modèle :** `ProtocolId`, `ProtocolDefinition`, `ProtocolRegister` et `ProtocolStep` sont désormais définis dans `cultureops-laboratory`. Le crate possède ses propres erreurs de validation (identifiant, version, titre, étapes, unicité et recherche de version). Core conserve une façade de compatibilité qui traduit ces erreurs vers `DomainError` pour les appels historiques. Les versions restent immuables et le registre reste indexé par le couple (identifiant, version). Les expériences de Core consomment encore la façade : leur migration vers des références de protocole indépendantes est une étape distincte.


**Expériences — extraction canonique :** `cultureops-laboratory` possède maintenant les identifiants et modèles d'expériences/unités/registre. Les unités stockent `MeasurementSubject` (Culture/Sample) et non un identifiant Mycology. Le registre Laboratoire contrôle les invariants locaux et l'existence de la version de protocole, mais ne résout pas l'existence biologique. Core conserve des façades historiques qui convertissent `ObservationTarget` en référence opaque et valident temporairement la cible via Mycology. Cette dernière validation est une responsabilité de la couche Application à terme.


**Résolution applicative en lot — contrat ajouté :** `cultureops-application` expose `require_resolved_references`, qui valide une liste de références Culture/Sample via le port `BiologicalReferenceResolver`. Le résultat est tout-ou-rien : aucune liste partielle n'est renvoyée si une référence est absente, si l'adaptateur est indisponible, si le contrat diffère ou si l'autorisation est refusée. Le résolveur doit vérifier les droits dans le contexte de la transaction/use case ; une référence opaque ne constitue jamais une autorisation. Les tests ciblent l'ordre, le cas vide et la propagation des erreurs. La CI du commit d'implémentation est encore en attente.
