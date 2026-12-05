# Plan d'extraction Laboratoire

## État au 5 décembre 2026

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
