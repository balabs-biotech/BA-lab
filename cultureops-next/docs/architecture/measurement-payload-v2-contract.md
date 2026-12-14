# Contrat BALM v2 — payload de mesure versionné

**Statut :** codec v2 implémenté et validé par CI sur la branche `cultureops-next/rust-first`. Son intégration aux consommateurs de stockage/runtime reste hors périmètre et nécessite une tranche séparée. Ce document ne modifie ni le codec BALM v1, ni les DTO, ni le transport, ni les schémas SQLite/Supabase.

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

**Validation CI :** commit `dfeb120b8a10eb1f773687d0099fbb66bdb3f9c3`. Le workflow Rust dédié a réussi le formatage, les frontières de dépendances, les tests métier et Clippy. Le workflow CI général associé a terminé avec succès sur ses 14 jobs, dont les tests Rust du workspace.

## 7. Portée, limites et prochaines portes

Le codec, le décodeur et le constructeur de `SyncOperation` v2 sont implémentés. Cette validation ne prouve pas encore qu'un consommateur SQLite, Android, Web ou serveur sait persister, recharger et router un `LaboratoryMeasurementRecord` v2.

Avant toute intégration de consommateur, il faudra :

1. Identifier le propriétaire du dispatch de payload et les consommateurs réels de `SyncOperation`.
2. Définir une adaptation additive qui route explicitement sur kind + schema version + canonicalization, sans interprétation implicite.
3. Ajouter des tests de contrat sur le consommateur choisi avant toute modification de production.
4. Préserver les opérations v1 déjà en file et refuser les combinaisons de métadonnées incohérentes.
5. Obtenir une validation CI dédiée avant d'envisager une activation runtime.

Restent hors périmètre sans autorisation explicite : changement de schéma SQLite, migration de lignes/outbox, DTO HTTP, transport serveur, Supabase, authentification, RLS et suppression de la façade Core historique. Aucun changement de ces éléments n'est inclus dans le codec v2.
