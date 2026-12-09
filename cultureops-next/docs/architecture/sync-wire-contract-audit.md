# Synchronisation — audit du contrat réseau

**Statut :** audit de l'état du code Next, sans décision de protocole ni changement de backend.  
**Branche observée :** `cultureops-next/rust-first`.

## Contrats déjà présents dans le domaine

Les types partagés sont définis dans `crates/cultureops-core/src/sync.rs` et `sync_capabilities.rs` :

- `SyncTransportEnvelope` porte la version de protocole, l'organisation, l'identifiant d'opération, le type et la version du payload, l'algorithme de digest, la canonicalisation, la révision attendue, le digest et les octets canoniques.
- `SyncCapabilityDocument` décrit les versions de protocole, les schémas de payload, les limites de taille/batch, les digests et les fonctionnalités de réponse.
- `SyncServerResponse` distingue Applied, AlreadyApplied, Conflict, Unauthorized, RetryableFailure et Rejected.
- `SyncApplyReceipt` lie le scope, l'identifiant d'opération, le digest, la révision serveur et l'horodatage d'acquittement.
- `validate_receipt_for` vérifie le scope, l'identifiant et le digest avant qu'un succès puisse acquitter l'outbox locale.

Ces éléments sont des contrats métier typés. Ils ne définissent pas à eux seuls une représentation HTTP ou JSON.

## Invariants à préserver dans tout futur transport

1. L'identifiant d'opération reste stable entre les tentatives et sert de clé d'idempotence.
2. Le serveur doit lier atomiquement l'identifiant d'opération au digest : une répétition identique peut être rejouée, un même identifiant avec un autre digest doit être refusé.
3. Un reçu n'est accepté que s'il correspond au scope, à l'opération et au digest soumis.
4. Une réponse d'autorisation ne doit jamais être convertie en succès ni en erreur transitoire.
5. Une erreur temporaire conserve l'opération en attente et peut fournir un délai minimal de reprise.
6. Les contrôles d'autorisation et la mutation métier doivent partager la garantie transactionnelle serveur ; RLS reste une défense obligatoire côté Supabase.
7. Le runtime Rust reste indépendant des SDK Android, navigateur et Supabase.

## Décisions réseau encore absentes

Le code de domaine inspecté ne fixe pas :

- les chemins HTTP, méthodes, paramètres et versions des endpoints ;
- le format JSON exact des enveloppes, capacités, reçus et erreurs ;
- la convention d'encodage des octets canoniques et des digests ;
- les noms et règles des en-têtes d'authentification, de corrélation et d'idempotence ;
- le mapping normatif entre statuts HTTP et variantes de `SyncServerResponse` ;
- l'implémentation serveur transactionnelle qui persiste les clés d'idempotence et les reçus.

Il serait incorrect d'inventer ces éléments dans un client HTTP et de le présenter comme compatible.

## Séquence d'implémentation

1. Approuver un contrat wire versionné, avec exemples JSON normatifs et mapping HTTP.
2. Écrire des fixtures partagées requête/réponse et des tests de compatibilité.
3. Implémenter l'adaptateur HTTP isolé du runtime, avec injection du client HTTP et des credentials vérifiés.
4. Implémenter l'application serveur idempotente et transactionnelle, avec RLS et tests d'isolation.
5. Exécuter les tests d'intégration sur un environnement Supabase approuvé avant de compter les jalons Supabase ou Sync.

**Effet sur la progression :** aucun jalon n'est ajouté par cet audit documentaire. Le contrat wire et le transport réel restent à livrer.
