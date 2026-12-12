# Plan d'extraction Laboratoire

## État au 5 décembre 2026

Le crate `cultureops-application` est désormais membre du workspace et dépend uniquement de `cultureops-kernel`. Il introduit un premier contrat de résolution biologique inter-domaines : `BiologicalReference`, `BiologicalReferenceResolver`, `ReferenceResolution` et `require_resolved_reference`. Six tests spécifient les références opaques, les versions, la résolution positive/négative et la propagation des erreurs. Aucun adaptateur concret n'est encore raccordé.

Le crate `cultureops-laboratory` est membre du workspace et dépend uniquement de `cultureops-kernel`.

### Déjà extrait
- `MeasurementSubjectKind` et `MeasurementSubject` : distinction Culture/Sample avec `VersionedReference` opaque versionnée.
- `MeasurementId`, `MeasurementRecord`, `MeasurementRegister`.
- Validation des identifiants, codes de variable et unité, valeurs finies, méthodes/instruments optionnels non vides, unicité des mesures.
- Consultation chronologique par sujet, avec stabilité de l'ordre d'insertion pour des horodatages identiques.
- Tests unitaires de validation et de tri dans le crate Laboratoire.

### Façade de compatibilité temporaire dans Core
- `MeasurementRecord` conserve l'ancienne API et l'ancien `ObservationTarget`, mais délègue maintenant les invariants numériques à `cultureops-laboratory::MeasurementRecord`.
- `MeasurementRegister` vérifie encore l'existence de la culture ou de l'échantillon via les registres Mycology, puis délègue unicité et tri chronologique au registre Laboratoire.
- Cette vérification de référence dans Core est transitoire. Elle ne doit pas devenir une dépendance du crate Laboratoire vers Mycology.

### Synchronisation : contrat à préserver
Le payload `bal-measurement-bin-v1` demeure dans Core et inchangé. Son format binaire, l'ordre des champs, les tags Culture/Sample, la représentation IEEE-754, les octets UTF-8 et le calcul SHA-256 ne doivent pas changer dans cette extraction. Toute évolution de représentation nécessite une nouvelle version de payload et une migration explicitement testée.

### Étapes suivantes
1. Introduire dans `cultureops-application` un port de résolution des références biologiques, sans dépendance Lab → Mycology.
2. Remplacer la validation Mycology dans la façade Core par l'orchestration Application.
3. Déplacer les liens d'évidence/mesure et les liens aux événements vers Application ou Laboratoire selon leur propriétaire réel, sans faire dépendre Laboratoire des identifiants Mycology.
4. Extraire les autres modèles de Laboratoire (matières, lots, stock, production, protocoles et exécutions) par groupes cohérents, en conservant les façades de compatibilité.
5. Après chaque extraction, vérifier les tests, le format de synchronisation et les frontières de dépendances.

Aucune migration de schéma Supabase, modification de données, auth ou RLS n'est incluse.
## Audit complémentaire des dépendances encore présentes dans Core

L'examen du code actuel montre que l'extraction des mesures est déjà plus avancée que la seule création du contrat `MeasurementSubject` :

- `MeasurementRecord` dans Core est une façade qui délègue la validation numérique à Laboratoire.
- `MeasurementRegister` dans Core délègue l'unicité et le tri chronologique à Laboratoire, mais vérifie encore les cibles à travers les registres Mycology.
- `MeasurementEventLinkRegister` et la fonction `target_matches_culture` réalisent une résolution croisée mesure ↔ événement biologique ↔ échantillon dans Core. Cette logique ne doit pas être déplacée telle quelle dans Laboratoire : elle orchestre au moins deux contextes et relève de la couche Application.
- `ExperimentalUnit`, `ExperimentRecord` et `ExperimentRegister` sont désormais définis canoniquement dans `cultureops-laboratory`. Core conserve des façades compatibles utilisant encore `ObservationTarget` de Mycology et effectue la résolution biologique historique ; cette vérification doit migrer vers Application.
- `ProtocolStep`, `ProtocolDefinition` et `ProtocolRegister` ont depuis été extraits dans `cultureops-laboratory`. Core conserve une façade de compatibilité, y compris son ancien `ProtocolId`, qui convertit vers l'identifiant Laboratoire. L'orchestration des expériences et leurs cibles biologiques restent dans Core.

## Ordre d'extraction corrigé

1. Créer `cultureops-application` avant de déplacer les validations qui traversent Mycology et Laboratoire.
2. Définir un port applicatif de résolution des références biologiques. Il accepte les références opaques typées par le contrat, et retourne une réponse de résolution sans exposer les structures internes Mycology au crate Laboratoire.
3. Déplacer vers Application la validation des mesures liées à des événements biologiques et la correspondance d'une unité expérimentale avec une culture ou un échantillon.
4. Extraire les modèles de procédure purement Laboratoire (fait pour les protocoles) puis identifier séparément les exécutions qui ne nécessitent pas de connaître le modèle Mycology.
5. Migrer les unités expérimentales Core vers les `MeasurementSubject` opaques du modèle Laboratoire, puis déplacer leur résolution biologique vers Application.
6. Garder le payload `bal-measurement-bin-v1` strictement inchangé. Toute modification des champs, tags, ordre, encodage ou digest exige un nouveau schéma versionné et des tests de compatibilité dédiés.

Cette séquence évite de créer une dépendance directe Laboratoire → Mycology sous couvert d'une extraction partielle. Elle évite également de faire de Core le propriétaire permanent des règles d'intégration.


## Application — prochaine tranche

Le port est volontairement abstrait et ne contient aucune dépendance vers Mycology. La prochaine tranche doit fournir un adaptateur applicatif qui consulte le propriétaire biologique, puis déplacer les contrôles de références croisés depuis Core vers un cas d'utilisation Application. Il faudra tester les réponses de référence périmée, accès refusé, propriétaire indisponible et incohérence de type/version avant de supprimer la façade historique.


## État de l'extraction des protocoles — 5 décembre 2026

Le modèle canonique de protocole est désormais dans `cultureops-laboratory` : `ProtocolId`, `ProtocolStep`, `ProtocolDefinition`, `ProtocolRegister` et `LaboratoryProtocolError`. Le registre garantit l'unicité du couple (identifiant, version) et permet une recherche exacte de révision. La définition reste immuable : une évolution crée une nouvelle version.

Core conserve des façades transitoires `ProtocolDefinition` et `ProtocolRegister` qui délèguent les règles au crate Laboratoire et traduisent les erreurs vers `DomainError`. L'identifiant Core historique est converti vers l'identifiant Laboratoire afin de préserver la signature existante de `ProtocolId::parse`. Cette compatibilité ne doit pas devenir le modèle canonique à long terme.

Validation CI du commit `1a1f51831a5774ddf1077d296301d25011b4ed36` : formatage, garde de frontières, tests du workspace et Clippy réussis. Le workspace a exécuté les suites avec 7 tests kernel, 317 core, 12 green-tech, 7 application, 14 mycology, 46 laboratory et 72 SQLite, tous réussis.

### Prochaines responsabilités à isoler
- Les exécutions de protocoles, leurs événements de statut, résultats et amendements : distinguer le dossier d'exécution Laboratoire des références vers les cultures/échantillons, qui doivent rester opaques côté Laboratoire.
- Les unités expérimentales et expériences : remplacer les dépendances directes à `ObservationTarget` par des références de sujet Laboratoire, puis confier la résolution biologique à Application.
- Les liens de mesure/événement et les liens d'évidence inter-domaines : orchestration Application, jamais une dépendance Lab → Mycology.


## État de l'extraction des expériences — 5 décembre 2026

Le modèle canonique des expériences est désormais dans `cultureops-laboratory` :
- `ExperimentId` et `ExperimentalUnitId` possèdent leurs identifiants de domaine.
- `ExperimentalUnit` conserve un `MeasurementSubject` (Culture/Sample) opaque et versionné, sans importer Mycology.
- `ExperimentRecord` valide titre, version de protocole, intervalle temporel, présence d'unités, numéro de répétition et unicité des répétitions par sujet.
- `ExperimentRegister` valide l'unicité des expériences et des unités, ainsi que l'existence de la révision exacte du protocole.
- Le registre Laboratoire ne vérifie volontairement pas l'existence réelle des cultures/échantillons : il ne possède ni ne résout leur identité.

Core conserve des façades transitoires pour ne pas casser l'API historique. Elles convertissent les anciens `ObservationTarget` vers `MeasurementSubject`, délèguent les invariants expérimentaux à Laboratoire et conservent temporairement la résolution des références biologiques via les registres Mycology. La suppression de cette résolution Core dépend de l'implémentation et des tests d'un adaptateur applicatif du port `BiologicalReferenceResolver`.

La suite de tests ciblée couvre l'identité, la référence de protocole exacte, les dates, les répétitions, l'unicité et le maintien de références biologiques opaques. La validation CI du nouveau commit est en attente ; aucun succès n'est revendiqué avant le résultat complet.

### Prochaine tranche
1. Implémenter le cas d'usage Application qui résout les références Culture/Sample à partir du port, y compris les cas NotFound, Unauthorized, Unavailable et ContractMismatch.
2. Migrer les liens d'origine et d'évidence d'expérience vers des contrats opaques, sans déplacer les règles biologiques dans Laboratoire.
3. Extraire séparément les modèles d'exécution de protocoles (étapes exécutées, statuts, résultats, amendements) après audit de leurs dépendances réelles.


## État de l'extraction des exécutions de protocoles — 5 décembre 2026

Une première tranche canonique est ajoutée dans `cultureops-laboratory/src/execution.rs` :
- `ProtocolStepExecutionId` et `ProtocolStepOutcome` sont des identifiants et enregistrements Laboratoire ;
- `ProtocolStepStatus` distingue Completed, Skipped et Blocked ;
- `ProtocolExecutionRegister` vérifie l'expérience, l'unité expérimentale, l'étape présente dans la révision exacte du protocole, l'unicité des identifiants d'exécution et l'unicité du couple unité/étape ;
- les sujets biologiques restent opaques : ce registre ne dépend pas de Mycology ;
- les amendements append-only, les calculs de progression et les liens d'évidence restent dans Core pour cette tranche et ne sont pas déclarés extraits.

Les tests de contrat couvrent les références d'expérience/unité, les étapes inconnues, les doublons et les champs acteur/note invalides. La validation du commit d'implémentation est encore en attente dans GitHub Actions. La prochaine étape est de faire de Core une façade de compatibilité qui délègue à ce modèle Laboratoire, puis d'extraire séparément les amendements et la progression.


### Mise à jour — délégation des exécutions de protocole

Core conserve désormais une façade de compatibilité pour `ProtocolStepOutcome` et `ProtocolExecutionRegister`, mais les validations canoniques sont déléguées au crate `cultureops-laboratory`. Les identifiants historiques Core sont convertis vers les identifiants Laboratoire ; les erreurs Laboratoire sont traduites vers les variantes `DomainError` existantes afin de préserver les appelants.

Le registre Laboratoire contrôle donc les références d'expérience, d'unité et de révision/étape de protocole. Le calcul de progression reste provisoirement dans la façade Core car il dépend du registre d'amendements, qui n'a pas encore été extrait. Les liens d'évidence restent également dans Core puisqu'ils rapprochent des enregistrements Laboratoire et Mycology et doivent migrer vers Application.

La suite de tests Core existante reste le garde-fou de compatibilité ; la validation CI de cette délégation est en cours.
