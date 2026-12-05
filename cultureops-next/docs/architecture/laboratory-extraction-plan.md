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
- `ExperimentalUnit` et `ExperimentRecord` sont encore définis dans Core et utilisent directement `ObservationTarget` de Mycology. Ils ne sont donc pas encore isolés du modèle biologique.
- `ProtocolStep`, `ProtocolDefinition` et `ProtocolRegister` sont également encore dans Core. Leur modèle de procédure est candidat à une extraction Laboratoire, mais doit être séparé de l'orchestration des expériences et de leurs cibles biologiques.

## Ordre d'extraction corrigé

1. Créer `cultureops-application` avant de déplacer les validations qui traversent Mycology et Laboratoire.
2. Définir un port applicatif de résolution des références biologiques. Il accepte les références opaques typées par le contrat, et retourne une réponse de résolution sans exposer les structures internes Mycology au crate Laboratoire.
3. Déplacer vers Application la validation des mesures liées à des événements biologiques et la correspondance d'une unité expérimentale avec une culture ou un échantillon.
4. Extraire ensuite dans Laboratoire les procédures, protocoles et règles purement expérimentales qui ne nécessitent pas de connaître le modèle Mycology.
5. Remplacer progressivement les `ObservationTarget` importés de Mycology par des références de sujet possédées par Laboratoire, tout en conservant des façades Core temporaires.
6. Garder le payload `bal-measurement-bin-v1` strictement inchangé. Toute modification des champs, tags, ordre, encodage ou digest exige un nouveau schéma versionné et des tests de compatibilité dédiés.

Cette séquence évite de créer une dépendance directe Laboratoire → Mycology sous couvert d'une extraction partielle. Elle évite également de faire de Core le propriétaire permanent des règles d'intégration.


## Application — prochaine tranche

Le port est volontairement abstrait et ne contient aucune dépendance vers Mycology. La prochaine tranche doit fournir un adaptateur applicatif qui consulte le propriétaire biologique, puis déplacer les contrôles de références croisés depuis Core vers un cas d'utilisation Application. Il faudra tester les réponses de référence périmée, accès refusé, propriétaire indisponible et incohérence de type/version avant de supprimer la façade historique.
