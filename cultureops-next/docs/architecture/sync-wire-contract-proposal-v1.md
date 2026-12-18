# Proposition de contrat HTTP/JSON Sync v1 — pour décision

**Statut :** proposition technique non approuvée, non normative.  
**Branche :** cultureops-next/rust-first.  
**Périmètre :** transport unitaire des opérations de synchronisation CultureOps Next.  
**Hors périmètre :** changement de schéma Supabase, migration, déploiement, authentification applicative nouvelle, transport batch et implémentation du serveur.

Ce document transforme les décisions encore ouvertes du dossier sync-wire-contract-draft.md en choix concrets à examiner. Il ne vaut pas approbation du propriétaire du produit et ne doit pas être utilisé pour coder un client interopérable avant validation.

## 1. Proposition synthétique

| Sujet | Proposition v1 | Motif |
|---|---|---|
| Transport | HTTPS uniquement | Confidentialité et intégrité du canal |
| API | REST, JSON UTF-8 | Interopérable Android, Web et backend |
| Capacités | GET /v1/sync/capabilities | Négociation avant livraison |
| Application | POST /v1/sync/operations | Une opération par requête, réponse non ambiguë |
| Version | Préfixe URL /v1 + protocol_version: 1 | Version de route et version de protocole explicites |
| Authentification | Authorization: Bearer session | Session vérifiée côté serveur ; aucun user_id dans le DTO |
| Organisation | organization_id dans l'enveloppe | Sélecteur de scope uniquement ; appartenance vérifiée |
| Identifiant idempotent | operation_id dans l'enveloppe | Réutilisé à l'identique à chaque retry |
| Digest | SHA-256, 64 caractères hexadécimaux minuscules | Lisible et compact ; décodage strict en 32 octets |
| Payload canonique | Base64 RFC 4648 standard avec padding | Préserve exactement les octets binaires |
| Temps | Unix epoch en secondes, entier signé | Correspond aux types Core actuels |
| Batch | Désactivé en v1 ; une opération par POST | Évite de figer prématurément l'atomicité de batch |
| Réponse | Objet JSON discriminé par kind | Mapping explicite vers les variantes métier Core |

## 2. Endpoints proposés

### GET /v1/sync/capabilities

- Requiert une session valide.
- Retourne la version du document de capacités, les versions de protocole, les schémas payload supportés, les couples digest/canonicalisation, les limites de taille et les fonctionnalités de réponse.
- Le document de capacités reste informatif : il ne confère aucun droit d'écriture.
- La première version annonce batch_supported: false et max_batch_operations: 1.
- Le client ne suppose jamais qu'un schéma ou une fonctionnalité existe si elle n'est pas annoncée.

### POST /v1/sync/operations

- Requiert HTTPS, une session valide et Content-Type: application/json.
- Transporte exactement une enveloppe.
- Le serveur dérive l'utilisateur de la session vérifiée. Le corps ne contient aucun identifiant utilisateur.
- organization_id est une portée demandée, jamais une preuve d'appartenance.
- La vérification membership/permission, la réservation idempotente, la mutation métier et l'enregistrement du reçu sont atomiques.
- Le corps canonique est décodé en octets avant recalcul du SHA-256 ; aucun parse/re-serialize du payload ne précède ce calcul.
- Aucun succès n'est envoyé avant confirmation du commit. Si le commit est ambigu, le résultat reste inconnu et le client rejoue la même opération et le même digest.

## 3. DTO proposés

### Requête SyncOperationRequestV1

| Champ | Type JSON | Règle |
|---|---|---|
| protocol_version | entier positif | Version annoncée et supportée |
| organization_id | chaîne | Identifiant opaque ; appartenance vérifiée côté serveur |
| operation_id | chaîne | Non vide ; stable entre les retries |
| payload_kind | chaîne | Type annoncé dans les capacités |
| payload_schema_version | entier positif | Version annoncée pour ce type |
| digest_algorithm | chaîne | sha256 en v1 |
| canonicalization | chaîne | Identifiant exact annoncé, par ex. bal-measurement-bin-v1 |
| expected_revision | entier non négatif ou null | Précondition optimiste ; null signifie aucune précondition |
| payload_digest | chaîne hexadécimale | SHA-256 des octets canoniques décodés |
| canonical_payload_base64 | chaîne Base64 | Octets canoniques exacts, padding standard requis |

Règles de décodage fermées : rejeter Base64 invalide/non canonique, digest de longueur incorrecte, champs requis absents, types incorrects, versions nulles, octets résiduels non autorisés et taille excédant les capacités. Ne jamais ignorer silencieusement un champ de sécurité inconnu.

Pour measurement schéma 1, le payload reste l'encodage binaire existant bal-measurement-bin-v1. Le transport ne crée pas une seconde canonicalisation et ne remplace pas le décodeur métier strict.

### Réponse SyncOperationResponseV1

La réponse est un objet JSON avec un discriminateur obligatoire kind. Valeurs proposées :

- applied et already_applied : receipt contenant organization_id, operation_id, payload_digest, server_revision et acknowledged_at.
- conflict : operation_id, code stable, current_revision nullable, conflict_reference nullable.
- unauthorized : code stable et reauthentication_required.
- retryable_failure : code stable, retry_after_seconds nullable et request_id nullable.
- rejected : code stable et field nullable.

Les valeurs de code JSON sont des chaînes stables en snake_case, non les noms Rust formatés par debug. Les messages humains éventuels sont auxiliaires ; aucun client ne prend une décision métier à partir d'un texte libre.

Le reçu wire ne transporte pas de user_id. L'adaptateur client reconstruit le LocalStorageScope attendu à partir de l'identité issue de la session authentifiée et de l'organization_id de l'opération ; il valide ensuite le reçu complet contre ce scope local, l'operation_id et le digest avant tout acquittement. Le serveur ne fait jamais confiance à un user_id fourni dans le corps.

## 4. Mapping HTTP proposé

Le statut et le corps doivent être cohérents. Le client vérifie les deux ; il ne déduit jamais un succès du statut seul.

| Variante Core | Statut proposé | Règle |
|---|---:|---|
| Applied | 200 | Reçu obligatoire et validable |
| AlreadyApplied | 200 | Reçu original, identique à celui enregistré initialement |
| Conflict | 409 | Conflit métier de révision ; pas de retry aveugle |
| Unauthorized / SessionExpired | 401 | reauthentication_required: true |
| Unauthorized / ScopeForbidden | 403 | Ne pas boucler sur le renouvellement de session |
| Unauthorized / ActionForbidden | 403 | Refus d'autorisation |
| RetryableFailure / RateLimited | 429 | Délai dans le corps et Retry-After delta-seconds si connu |
| RetryableFailure / TemporarilyUnavailable | 503 | Délai minimum facultatif |
| RetryableFailure / TransactionAborted | 503 | Seulement si rollback confirmé |
| Rejected / InvalidEnvelope | 400 | Requête invalide, inchangée non réessayable |
| Rejected / UnsupportedProtocolVersion | 426 | Client/protocole à mettre à niveau |
| Rejected / UnsupportedPayloadSchema | 422 | Schéma non pris en charge |
| Rejected / PayloadDigestMismatch | 422 | Intégrité invalide |
| Rejected / OperationIdPayloadMismatch | 409 | Clé idempotente réutilisée avec un autre digest |

Les erreurs de passerelle, timeout, rupture réseau, réponse vide ou corps illisible ne constituent pas une variante métier fiable. Le client les classe comme résultat inconnu/transitoire, garde l'opération durable et rejoue la même identité. Un statut 5xx ne prouve jamais le rollback.

**Point à trancher :** le Core actuel n'a pas de variante explicite UnknownOutcome. La proposition recommande d'ajouter cette distinction au contrat transport/adaptateur, sans la convertir en Rejected ni en Applied. Le statut HTTP d'une issue de commit ambigu doit être défini avec l'implémentation serveur.

## 5. En-têtes proposés

- Authorization: Bearer session : credential de session ; jamais journalisé.
- Content-Type: application/json et Accept: application/json.
- X-Request-Id : généré par le serveur pour la corrélation ; ne remplace pas le RequestId métier.
- Retry-After : delta-seconds uniquement ; même sémantique que retry_after_seconds.
- Pas d'en-tête Idempotency-Key séparé en v1 : operation_id dans le corps est l'identité canonique et doit être liée au digest dans la contrainte serveur.

Les tokens, corps canoniques, secrets et données personnelles ne doivent pas être écrits dans les logs. La télémétrie utilise un identifiant de corrélation et les identifiants d'opération selon une politique de confidentialité approuvée.

## 6. Exigences de sécurité et d'idempotence

1. L'utilisateur vient exclusivement de la session validée.
2. L'organisation est autorisée côté serveur à chaque écriture ; RLS reste activée comme défense en profondeur.
3. La clé unique durable reste (user_id, organization_id, operation_id).
4. La même clé et le même digest renvoient le reçu original sans seconde mutation.
5. La même clé et un digest différent produisent un rejet permanent sans modifier le reçu original.
6. L'autorisation, la réservation de clé, l'écriture métier et le reçu partagent une transaction.
7. Un reçu n'est accepté par le client que si scope, operation ID, digest, révision non nulle et timestamp non négatif sont valides.
8. Une réponse tardive ne peut pas acquitter une lease locale expirée.
9. Toute erreur de commit dont la durabilité est inconnue reste inconnue jusqu'à replay idempotent/réconciliation.
10. Les limites de taille sont contrôlées avant décodage Base64 et avant allocation mémoire non bornée.

## 7. Fixtures et tests exigés avant implémentation

- Golden request/response fixtures partagées entre Rust, serveur et clients.
- SHA-256 connu, Base64 standard, payload binaire exact et vecteur bal-measurement-bin-v1.
- Base64 tronqué, padding invalide, digest hex invalide, digest mismatch, payload trop grand.
- Version protocole/schéma/canonicalisation inconnue.
- Reçu avec scope, operation ID, digest, révision ou timestamp invalide.
- Toutes les variantes de réponse et chaque correspondance statut/corps.
- Statut HTTP et discriminateur contradictoires ; corps vide, JSON invalide, champ obligatoire absent, variante inconnue.
- Session expirée, utilisateur interdit, organisation étrangère et permission révoquée en concurrence avec l'écriture.
- Replay concurrent même digest ; collision même clé/digest différent ; rollback avant commit ; commit appliqué mais confirmation perdue.
- Retry-After plus court que le backoff local (ignoré au profit du délai local) et plus long (respecté).
- Réponse tardive après expiration de lease.

## 8. Traçabilité exacte vers les types Rust existants

Cette section distingue les champs proposés des invariants déjà exposés par le Core. Elle évite de traiter une convention JSON suggérée comme un champ Rust déjà existant.

### Document de capacités

Le DTO wire devra pouvoir être validé vers SyncCapabilityDocument v1 et conserver au minimum :

| Champ de capacités | Type Core / contrainte |
|---|---|
| document_version | u16 ; actuellement la version comprise par le Core est 1 |
| supported_protocol_versions | liste de u16 non nuls, sans doublons |
| payload_schemas | liste de payload_kind et supported_versions ; type/version non vide/non nulle, sans doublons |
| batch_supported | booléen |
| max_batch_operations | usize strictement positif ; si batch_supported=false, exactement 1 |
| max_batch_encoded_bytes | usize strictement positif |
| max_operation_payload_bytes | usize strictement positif et inférieur ou égal à max_batch_encoded_bytes |
| digest_capabilities | couples exacts (algorithm, canonicalization), non vides et sans doublons |
| response_features | liste non vide de chaînes non vides, sans doublons |

La proposition v1 choisit de désactiver le batch, donc max_batch_operations=1. Les valeurs réelles des limites d'octets ne sont pas encore décidées : elles doivent être définies par capacité serveur et validées côté client, pas inventées par le codec.

### Codes métier existants

Les chaînes wire proposées doivent être stables et mapper exactement vers les variantes suivantes du Core :

| Type Core | Variantes à exposer |
|---|---|
| SyncServerConflictCode | concurrent_modification, deleted_remotely, permission_revoked |
| SyncServerAuthorizationCode | session_expired, scope_forbidden, action_forbidden |
| SyncServerTransientCode | temporarily_unavailable, rate_limited, transaction_aborted |
| SyncServerRejectionCode | unsupported_protocol_version, unsupported_payload_schema, invalid_envelope, payload_digest_mismatch, operation_id_payload_mismatch |
| SyncServerResponse | applied, already_applied, conflict, unauthorized, retryable_failure, rejected |

Ne pas créer de codes wire supplémentaires en les faisant passer pour des variantes Core existantes. Si un code tel que outcome_unknown est retenu pour le commit ambigu, il doit être spécifié comme extension transport séparée et associé à un changement explicite du contrat d'adaptation.

### Liaison du reçu au scope authentifié

Le reçu wire ne transporte pas de user_id. L'adaptateur client reconstruit le LocalStorageScope attendu à partir de l'identité issue de la session authentifiée et de l'organization_id de l'opération ; il valide ensuite le reçu complet contre ce scope local, l'operation_id et le digest avant tout acquittement. Le serveur ne fait jamais confiance à un user_id fourni dans le corps.

## 9. Décisions requérant approbation explicite

Aucun de ces choix ne doit être considéré comme décidé tant qu'ils ne sont pas validés :

1. REST HTTPS et les deux chemins d'endpoint proposés.
2. Base64 standard avec padding pour les octets et hexadécimal minuscule pour SHA-256.
3. POST unitaire uniquement en v1, sans batch.
4. Mapping HTTP proposé, notamment 409 pour la collision d'identifiant.
5. Ajout ou non d'une issue explicite UnknownOutcome dans le contrat transport.
6. Politique d'authentification de l'endpoint de capacités et limites de cache.
7. Format stable des codes d'erreur et politique de champs JSON inconnus.

## 10. Critère de passage à l'implémentation

Après approbation des décisions ci-dessus, créer les DTO dans une crate transport indépendante, ajouter les fixtures normatives et les tests de codec en échec d'abord, puis implémenter le codec. Le serveur transactionnel et les adaptateurs Android/Web restent des chantiers distincts.

Aucun schéma Supabase n'est modifié par cette proposition. Aucun endpoint, client HTTP ou adaptateur PostgreSQL n'est créé par ce document.
