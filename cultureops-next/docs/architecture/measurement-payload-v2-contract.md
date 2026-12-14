# Contrat BALM v2 — payload de mesure versionné

**Statut :** proposition normative additive, à valider avant implémentation. Ce document ne modifie ni le codec BALM v1, ni les DTO, ni le transport, ni les schémas SQLite/Supabase.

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
- Le codec v2 doit accepter et restituer la référence opaque et sa version sans effectuer de résolution biologique.
- Le stockage et le runtime ne doivent pas supposer qu'un payload `measurement` est v1 : ils doivent utiliser les métadonnées de version/canonicalisation déjà portées par l'opération. Leur adaptation est une tranche distincte, non incluse dans cette proposition.

## 6. Matrice minimale de tests avant implémentation

1. Vecteur binaire fixe couvrant les champs obligatoires, Culture, version 2, méthode présente et instrument absent.
2. Vecteur binaire fixe pour Sample et version 1, afin de prouver que la version du sujet est indépendante de celle du payload.
3. Round-trip exact : record → octets → record, avec égalité du sujet, de la référence et de sa version.
4. Deux records identiques sauf version du sujet : octets et digest différents.
5. Deux records identiques sauf type Culture/Sample : octets différents.
6. Conservation des octets UTF-8 exacts, des champs facultatifs et du signe de zéro.
7. Rejet de la version de sujet zéro, des tags inconnus, des UTF-8 invalides, des données tronquées et des octets surnuméraires.
8. Rejet explicite du marqueur v1 par le décodeur v2 et du marqueur v2 par le décodeur v1.
9. Vérification que les vecteurs et tests existants de v1 restent strictement inchangés.

## 7. Portée et portes de validation

Ce document fixe une proposition de format, pas une autorisation de modifier les consommateurs. Avant de coder, il faut valider le propriétaire du codec v2 et son raccordement au type générique `SyncOperation`. Ensuite, écrire les tests de contrat v2 en premier et obtenir une preuve CI rouge avant toute implémentation.

Restent hors périmètre : changement de schéma SQLite, migration de lignes/outbox, DTO HTTP, transport serveur, Supabase, authentification, RLS et suppression de la façade Core historique.
